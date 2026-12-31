import MsxKit
import CGtk
import Foundation

/// What's on the discs: files to look at, copy out, and add.
@MainActor
final class DiscWindow {
    private struct File: Sendable, Equatable { var name: String, kind: String, size: Int, written: Date?, readOnly: Bool }
    private struct Info: Sendable { var size: Int?, free: Int?, tracks = 0, sides = 0, protected = false, label = "" }
    private var m: Machine { .shared }
    private var drive = 0, files: [File] = [], info = Info()

    private let table = Table(), title = WindowTitle("Discs"), views = Stack(), line = Label("", style: "dim-label").xalign(0).ellipsize(), none = StatusPage(title: "No files").compact()
    private let empty = StatusPage(icon: "media-floppy-symbolic", title: "Drive A’s empty")
    private let run = Button(icon: "media-playback-start-symbolic").tooltip("Run this file on the MSX"), copy = Button(icon: "document-save-symbolic").tooltip("Save a copy of this file"), eject = Button(icon: "media-eject-symbolic").tooltip("Take the disc out")
    private let folder = Label("A folder of the computer’s, which isn’t written to", style: "dim-label")
    private lazy var protected = CheckButton("Write-protected") { [unowned self] in if $0 != info.protected { _ = ask("protect", ["on": $0]) } }

    static func make() -> Window {
        let d = DiscWindow(), w = d.window()
        w.keep(d)
        return w
    }
    private var letter: String { Machine.drive(drive) }
    private var isFolder: Bool { m.discs[drive].map { Machine.isFolder($0.url) } ?? false }
    private var chosen: [File] { table.selectedRows.sorted().filter(files.indices.contains).map { files[$0] } }

    private func window() -> Window {
        table.column("Name", expand: true) { [unowned self] in files[$0].name }
        table.column("Kind", width: 130) { [unowned self] in files[$0].kind }
        table.column("Bytes", width: 80, alignRight: true) { [unowned self] in "\(files[$0].size)" }
        table.column("Written", width: 200) { [unowned self] in files[$0].written.map { $0.formatted(date: .abbreviated, time: .shortened) } ?? "" }
        table.onSelectionChanged { [unowned self] _ in buttons() }
        table.onActivate { [unowned self] in read(files[$0]) }
        table.onContextClick { [unowned self] x, y in
            guard let f = chosen.first else { return }
            var items: [(String, (@MainActor () -> Void)?)] = [("Read It", { self.read(f) }), ("Copy to the Computer…", { self.extract(f) }), ("", nil), ("Delete", { _ = self.ask("delete", ["file": f.name]) })]
            if command(f) != nil { items.insert(("Run on the MSX", { self.run(f) }), at: 0) }
            contextMenu(table, x, y, items)
        }
        let put = Box(.horizontal, spacing: 8) {
            Button("Put In a Disc…") { [unowned self] in m.insertDisc(drive) }.style("pill")
            Button("New Disc…") { [unowned self] in m.newDisc(drive) }.style("pill")
        }.align(horizontal: GTK_ALIGN_CENTER)
        adw_status_page_set_child(empty.opaque, put.widget)
        views.add(empty, name: "empty").add(Box(.vertical) {
            Overlay(ScrolledWindow(table).expand()) { none }
            Separator()
            Box(.horizontal, spacing: 12) { line.expand(horizontal: true); folder; protected }.margin(10)
        }, name: "files")
        run.onClicked { [unowned self] in if let f = chosen.first { run(f) } }
        copy.onClicked { [unowned self] in extract(chosen) }
        eject.onClicked { [unowned self] in m.ejectDisc(drive) }
        let which = ToggleGroup(["Drive A", "Drive B"]) { [unowned self] in drive = $0; load() }
        let needs = needsROMs("There’s no disc drive", AppSettings.shared.drives == 0 ? "Give it one in Machine ▸ The Machine." : "There’s no disc ROM that suits. Choose the free BASIC, or add your own MSX’s ROMs.") { [unowned self] in m.isOn && !m.hasDiscs }
        let w = toolWindow("Discs", 800, 500, header: HeaderBar(title: title).start(which).end(eject).end(copy).end(run), Overlay(views) { needs })
        w.minimumSize(width: 640, height: 400)
        w.track { [unowned self] in
            _ = (m.mediaNumber, m.isOn, m.discs)
            load()
        }
        views.onDropFiles { [unowned self] u, _, _ in drop(u) }
        return w
    }
    private func buttons() {
        let n = chosen.count
        run.isEnabled = n == 1 && command(chosen[0]) != nil
        copy.isEnabled = n > 0
        eject.isEnabled = m.discs[drive] != nil
    }

    private func load() {
        let d = drive
        title.subtitle = m.discs[d]?.title ?? ""
        views.visible = m.discs[d] == nil ? "empty" : "files"
        empty.title = "Drive \(letter)’s empty"
        empty.detail = m.isOn ? "Drag a disc image here, or a folder to use as one, or start with a new disc." : "Switch the MSX on first."
        empty.isEnabled = m.isOn
        Task { @MainActor in
            let r = try? await m.host?.answer { s -> ([File], Info) in
                let v = s.object("disc", ["drive": Machine.drive(d)])
                return ((v["files"] as? [JSON] ?? []).map {
                    File(name: $0["name"] as? String ?? "", kind: $0["kind"] as? String ?? "", size: $0["size"] as? Int ?? 0, written: ($0["written"] as? String).flatMap(Self.date), readOnly: $0["readOnly"] as? Bool ?? false)
                }, Info(size: v["size"] as? Int, free: v["free"] as? Int, tracks: v["tracks"] as? Int ?? 0, sides: v["sides"] as? Int ?? 0, protected: v["protected"] as? Bool ?? false, label: v["label"] as? String ?? ""))
            }
            guard d == drive else { return }
            let old = files
            (files, info) = r ?? ([], Info())
            if files != old { table.reload(count: files.count) }
            none.isVisible = files.isEmpty
            none.detail = "Drag files here to put them on it. (Some games’ discs have none, and start by themselves.)"
            title.subtitle = [m.discs[d]?.title, info.label.isEmpty ? nil : "“\(info.label)”"].compactMap(\.self).joined(separator: " · ")
            line.text = [info.size.map { "\($0 / 1024)K" }, info.free.map { "\($0 / 1024)K free" }, "\(info.tracks) tracks, \(info.sides) side\(info.sides == 1 ? "" : "s")"].compactMap(\.self).joined(separator: " · ")
            protected.isOn = info.protected
            protected.isEnabled = m.discs[d] != nil && !isFolder
            folder.isVisible = isFolder
            buttons()
        }
    }
    private func ask(_ what: String, _ a: JSON = [:]) -> Any? {
        do {
            guard let h = m.host else { return nil }
            let d = drive
            let r = try h.ask { try $0.command("disc", a.merging(["do": what, "drive": Machine.drive(d)]) { x, _ in x }) }
            load()
            return r
        } catch { Ask.tell("Discs", error.localizedDescription); load(); return nil }
    }
    nonisolated(unsafe) private static let format: DateFormatter = { let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd HH:mm"; return f }()
    private nonisolated static func date(_ s: String) -> Date? { format.date(from: String(s.prefix(16))) }
    /// What starts it, in BASIC, if anything does.
    private func command(_ f: File) -> String? {
        guard m.hasBasic else { return nil }
        let n = "\(letter):\(f.name)"
        return switch (f.name as NSString).pathExtension.lowercased() { case "bas": "RUN\"\(n)\"\n"; case "bin": "BLOAD\"\(n)\",R\n"; default: nil }
    }
    private func run(_ f: File) {
        guard let c = command(f) else { return }
        m.type(c)
        Windows.open(.console)
    }
    private func read(_ f: File) { if let r = ask("extract", ["file": f.name, "text": true]) as? JSON { TextDialog.show(f.name, r["text"] as? String ?? "", over: Windows.existing(.disc)) } }
    private func extract(_ f: File) { Platform.save(as: f.name) { [self] u in _ = ask("extract", ["file": f.name, "to": u.path]) } }
    /// One after another.
    private func extract(_ l: [File]) {
        guard let f = l.first else { return }
        FileDialogs.save(FileKind(), suggestedName: f.name, title: nil) { [self] u in
            if let u { _ = ask("extract", ["file": f.name, "to": u.path]) }
            extract(Array(l.dropFirst()))
        }
    }
    private func drop(_ urls: [URL]) -> Bool {
        for u in urls {
            if Machine.discTypes.contains(u.pathExtension.lowercased()) || Machine.isFolder(u) { m.insert(u, drive: drive) } else if m.discs[drive] != nil {
                _ = ask("add", ["from": u.path])
            } else { return false }
        }
        return true
    }
}

/// A file, to read.
@MainActor
enum TextDialog {
    static func show(_ title: String, _ text: String, over w: Window?) {
        let t = TextView(text: text, monospace: true).margins(10), copy = Button("Copy") { Clipboard.setText(text) }
        let d = Dialog(title: title, content: ToolbarView(content: ScrolledWindow(t).expand().style("view")).top(HeaderBar().start(copy)), width: 640, height: 480)
        d.present(over: w)
    }
}
