import Foundation
import MsxKit

/// The user's own ROMs: files that MacMSX keeps a copy of, which the core knows by what's in them.
@MainActor
final class ROMs {
    static let shared = ROMs()
    struct ROM: Identifiable, Equatable, Sendable {
        /// The core's name for what it is: main, sub, driver, disk, music or kanji.
        let kind: String, title: String, name: String, known: Bool, unlocks: String, machine: String?
        var id: String { kind + name }
        init(_ j: JSON) {
            kind = j["kind"] as? String ?? ""; title = j["title"] as? String ?? ""; name = j["name"] as? String ?? ""
            known = j["known"] as? Bool ?? false; unlocks = j["unlocks"] as? String ?? ""; machine = j["machine"] as? String
        }
    }
    /// One of the user's, which can have several in it.
    struct File: Identifiable, Equatable {
        let url: URL, roms: [ROM]
        var id: String { url.lastPathComponent }
    }
    struct Report {
        struct Found: Identifiable { let id = UUID(); let roms: [ROM], origin: String, had: Bool }
        struct Rejected: Identifiable { let id = UUID(); let name: String, why: String }
        var found: [Found] = [], rejected: [Rejected] = []
        var summary: String {
            let new = found.filter { !$0.had }.count
            return new == 0 ? (found.isEmpty ? "No ROMs there" : "Nothing new there") : new == 1 ? "Added a ROM" : "Added \(new) ROMs"
        }
    }

    var folder: URL { AppSettings.folder("ROMs") }
    private(set) var all: [File] = []

    init() { look() }
    func look() {
        all = ((try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []).sorted { $0.path < $1.path }.compactMap { u in
            guard let r = try? Msx.command("rom", ["path": u.path]) as? JSON, r["valid"] as? Bool == true else { return nil }
            return File(url: u, roms: (r["roms"] as? [JSON] ?? []).map(ROM.init))
        }
    }
    /// Those that haven't been turned off.
    var used: [File] { all.filter { !AppSettings.shared.unusedROMs.contains($0.id) } }

    func add(_ urls: [URL]) async -> Report {
        let (paths, to) = (urls.map(\.path), folder.path)
        let r = await Task.detached(priority: .userInitiated) { Result { Handed(try Msx.command("add_roms", ["paths": paths, "folder": to]) as? JSON ?? [:]) } }.value
        look()
        AppSettings.shared.romsNumber += 1
        switch r {
        case .failure(let e): return Report(rejected: [.init(name: "ROMs", why: e.localizedDescription)])
        case .success(let b):
            let list = { (n: String) in b.value[n] as? [JSON] ?? [] }
            return Report(found: list("found").map { .init(roms: ($0["roms"] as? [JSON] ?? []).map(ROM.init), origin: $0["origin"] as? String ?? "", had: $0["had"] as? Bool ?? false) },
                          rejected: list("rejected").map { .init(name: $0["name"] as? String ?? "", why: $0["why"] as? String ?? "") })
        }
    }
    func use(_ f: File, _ on: Bool) {
        let s = AppSettings.shared
        s.unusedROMs.removeAll { $0 == f.id }
        if !on { s.unusedROMs.append(f.id) }
        s.romsNumber += 1
    }
    func remove(_ f: File) throws {
        try Platform.trash(f.url)
        use(f, true)
        look()
    }
}

/// JSON, handed from another thread.
struct Handed<T>: @unchecked Sendable { let value: T; init(_ v: T) { value = v } }
#if os(macOS)
typealias Box = Handed
#endif
