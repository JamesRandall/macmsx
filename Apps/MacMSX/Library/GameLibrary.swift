import AppKit
import MsxKit
import SwiftUI

/// A disc, tape, cartridge or program of the user's own.
struct Game: Identifiable, Codable, Equatable {
    var id = UUID()
    var path: String
    var title: String
    /// What it is: tape, disc, cartridge, state, basic, binary or source.
    var kind = ""
    var added = Date()
    var lastPlayed: Date?
    var url: URL { URL(fileURLWithPath: path) }
    var exists: Bool { FileManager.default.fileExists(atPath: path) }
    var classic: Classic? { Classic.matching(title: title) }
    var kindName: String {
        switch kind {
        case "tape": "Tape"
        case "disc": "Disc"
        case "cartridge": "Cartridge"
        case "basic": "BASIC"
        case "binary", "source": "Machine code"
        default: ""
        }
    }
}

/// A program that comes with MacMSX.
struct Included: Identifiable {
    let file: String, title: String, detail: String, about: String, hue: Double
    var id: String { file }
    var url: URL? { AppSettings.resource("programs/\(file)") }
    static let all: [Included] = [
        .init(file: "NightFerry.asm", title: "Night Ferry", detail: "Demo · MSX2", about: "A crossing by moonlight: what the V9938 does when it’s changed on its way down the picture, with FM music if there is any. Open it in the debugger to see how.", hue: 0.62),
        .init(file: "Gannet.asm", title: "Gannet", detail: "Game · MSX1", about: "Dive for fish and get them home to the chick, before the weather or the skuas get you. The cursor keys and space, or a joystick.", hue: 0.55),
        .init(file: "Carillon.asm", title: "Carillon", detail: "Music · SCC", about: "Eight bells rung in every order there’s time for, on a Konami cartridge’s own sound chip.", hue: 0.1),
        .init(file: "Kaleidoscope.bas", title: "Kaleidoscope", detail: "Drawing · BASIC, MSX2", about: "Patterns that are the same all the way round, and never the same twice.", hue: 0.9),
        .init(file: "Round.bas", title: "Round", detail: "Music · BASIC", about: "Three voices, one after another, singing Frère Jacques with PLAY.", hue: 0.35),
    ]
}

/// The user's games. It only knows about files they've shown it: nothing's
/// downloaded.
@MainActor @Observable
final class GameLibrary {
    static let shared = GameLibrary()
    private(set) var games: [Game] = []
    private(set) var adding = false
    @ObservationIgnored private let file = AppSettings.folder.appendingPathComponent("Library.json")
    @ObservationIgnored private let covers = AppSettings.folder("Covers")
    @ObservationIgnored private var coverCache: [UUID: NSImage] = [:]

    init() {
        if let d = try? Data(contentsOf: file), let g = try? JSONDecoder().decode([Game].self, from: d) { games = g }
    }
    private func save() { try? JSONEncoder().encode(games).write(to: file, options: .atomic) }

    /// "SD_Snatcher (Japan) (1990) (Disk 1 of 3)" is SD Snatcher (Disk 1 of 3).
    nonisolated static func tidy(_ name: String) -> String {
        var s = name.replacingOccurrences(of: "_", with: " ")
        let disc = s.range(of: #"\((disc|disk|side|tape|part) ?([a-d]|\d+)\b[^)]*\)"#, options: [.regularExpression, .caseInsensitive]).map { String(s[$0]) }
        s = s.replacingOccurrences(of: #"\s*[\(\[][^\)\]]*[\)\]]"#, with: "", options: .regularExpression)
        // "Legend, The" is The Legend.
        s = s.replacingOccurrences(of: #"^(.*), (The|A|An)\b(.*)$"#, with: "$2 $1$3", options: .regularExpression)
        if s == s.lowercased(), !s.contains(" ") { s = s.replacingOccurrences(of: "-", with: " ") }
        if s == s.lowercased() { s = s.capitalized }
        s = s.trimmingCharacters(in: .whitespaces)
        return (s.isEmpty ? name : s) + (disc.map { " " + $0 } ?? "")
    }

    nonisolated private static func read(_ u: URL) -> Game? {
        guard let d = try? Msx.command("look", ["path": u.path]) as? JSON else { return nil }
        return Game(path: u.path, title: tidy(u.deletingPathExtension().lastPathComponent), kind: d["kind"] as? String ?? "")
    }

    nonisolated private static func files(in urls: [URL]) -> [URL] {
        var found: [URL] = []
        for u in urls {
            var dir: ObjCBool = false
            guard FileManager.default.fileExists(atPath: u.path, isDirectory: &dir) else { continue }
            if dir.boolValue {
                let e = FileManager.default.enumerator(at: u, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles, .skipsPackageDescendants])
                // (In a folder, source is likely to be part of something bigger.)
                while let f = e?.nextObject() as? URL { if !["asm", "z80", "s", "gen"].contains(f.pathExtension.lowercased()) { found.append(f) } }
            } else { found.append(u) }
        }
        return found.filter { Machine.mediaTypes.contains($0.pathExtension.lowercased()) }
    }

    /// Adds files, or everything in folders.
    func add(_ urls: [URL]) async -> Int {
        adding = true
        defer { adding = false }
        let known = Set(games.map(\.path))
        let new = await Task.detached { Self.files(in: urls).filter { !known.contains($0.path) }.compactMap(Self.read) }.value
        games += new
        games.sort { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
        save()
        return new.count
    }

    func remove(_ g: Game) { games.removeAll { $0.id == g.id }; setCover(g, nil); save() }
    func rename(_ g: Game, _ title: String) { change(g.id) { $0.title = title } }
    private func change(_ id: UUID, _ f: (inout Game) -> Void) {
        guard let i = games.firstIndex(where: { $0.id == id }) else { return }
        f(&games[i])
        save()
    }

    func played(_ u: URL, kind: String) {
        // (Nor is a folder that was opened as a disc one to put on the shelf.)
        guard !Machine.isFolder(u) else { return }
        // (What comes with the app has its own shelf.)
        guard !Included.all.contains(where: { $0.url == u }) else { return }
        if !games.contains(where: { $0.path == u.path }) {
            games.append(Game(path: u.path, title: Self.tidy(u.deletingPathExtension().lastPathComponent), kind: kind))
            games.sort { $0.title.localizedStandardCompare($1.title) == .orderedAscending }
        }
        if let g = games.first(where: { $0.path == u.path }) { change(g.id) { $0.lastPlayed = .now } }
    }
    func title(for u: URL) -> String { games.first { $0.path == u.path }?.title ?? Self.tidy(u.deletingPathExtension().lastPathComponent) }
    func owned(_ c: Classic) -> Game? { games.first { $0.classic?.id == c.id && $0.exists } }
    var recent: [Game] { games.filter { $0.lastPlayed != nil && $0.exists }.sorted { $0.lastPlayed! > $1.lastPlayed! } }

    // MARK: Covers

    private func coverURL(_ g: Game) -> URL { covers.appendingPathComponent("\(g.id).png") }
    /// Their own picture, or one beside the file with its name (or "cover").
    func cover(_ g: Game) -> NSImage? {
        if let c = coverCache[g.id] { return c }
        let folder = g.url.deletingLastPathComponent(), name = g.url.deletingPathExtension().lastPathComponent
        let places = [coverURL(g)] + ["png", "jpg", "jpeg"].flatMap { [folder.appendingPathComponent("\(name).\($0)"), folder.appendingPathComponent("cover.\($0)")] }
        guard let i = places.lazy.compactMap({ NSImage(contentsOf: $0) }).first else { return nil }
        coverCache[g.id] = i
        return i
    }
    func setCover(_ g: Game, _ i: NSImage?) {
        coverCache[g.id] = i
        if let i, let t = i.tiffRepresentation, let png = NSBitmapImageRep(data: t)?.representation(using: .png, properties: [:]) { try? png.write(to: coverURL(g)) } else { try? FileManager.default.removeItem(at: coverURL(g)) }
        games = games
    }
}
