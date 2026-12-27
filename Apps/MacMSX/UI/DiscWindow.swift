import MsxKit
import SwiftUI

/// What's on the discs: files to look at, copy out, and add.
struct DiscWindow: View {
    struct File: Identifiable, Hashable {
        var name: String, kind: String, size: Int, written: Date?, readOnly: Bool, id: Int
    }
    @State private var machine = Machine.shared
    @State private var drive = 0
    @State private var files: [File] = []
    @State private var info: JSON = [:]
    @State private var selection: Set<Int> = []
    @State private var error: String?
    @State private var reading: (name: String, text: String)?

    private var chosen: [File] { files.filter { selection.contains($0.id) } }

    var body: some View {
        Group {
            if machine.discs[drive] == nil {
                ContentUnavailableView {
                    Label("Drive \(Machine.drive(drive))’s empty", systemImage: "opticaldiscdrive")
                } description: { Text(machine.isOn ? "Drag a disc image here, or a folder to use as one, or start with a new disc." : "Switch the MSX on first.") } actions: {
                    Button("Put In a Disc…") { machine.insertDisc(drive) }
                    Button("New Disc…") { machine.newDisc(drive) }
                }.disabled(!machine.isOn)
            } else {
                VStack(spacing: 0) {
                    Table(files, selection: $selection) {
                        TableColumn("Name") { f in Label(f.name, systemImage: icon(f)) }.width(min: 140, ideal: 190)
                        TableColumn("Kind") { f in Text(f.kind).foregroundStyle(.secondary) }.width(min: 70, ideal: 90)
                        TableColumn("Bytes") { f in Text("\(f.size)").monospacedDigit().foregroundStyle(.secondary) }.width(60)
                        TableColumn("Written") { f in Text(f.written.map { $0.formatted(date: .abbreviated, time: .shortened) } ?? "").foregroundStyle(.secondary) }.width(min: 90, ideal: 140)
                    }
                    .contextMenu(forSelectionType: Int.self) { ids in
                        if let f = files.first(where: { ids.contains($0.id) }) {
                            Button("Run on the MSX") { run(f) }.disabled(command(f) == nil)
                            Button("Read It") { read(f) }
                            Button("Copy to the Mac…") { extract(f) }
                            Divider()
                            Button("Delete", role: .destructive) { delete(f) }
                        }
                    } primaryAction: { ids in if let f = files.first(where: { ids.contains($0.id) }) { read(f) } }
                    .overlay { if files.isEmpty { ContentUnavailableView("No files", systemImage: "doc", description: Text("Drag files here to put them on it. (Some games’ discs have none, and start by themselves.)")) } }
                    Divider()
                    HStack {
                        Text([(info["size"] as? Int).map { "\($0 / 1024)K" }, (info["free"] as? Int).map { "\($0 / 1024)K free" }, "\(info["tracks"] ?? 0) tracks, \(info["sides"] ?? 0) side\(info["sides"] as? Int == 1 ? "" : "s")"].compactMap(\.self).joined(separator: " · ")).foregroundStyle(.secondary)
                        Spacer()
                        if machine.discs[drive].map({ Machine.isFolder($0.url) }) == true { Text("A folder of the Mac’s, which isn’t written to").foregroundStyle(.secondary) }
                        Toggle("Write-protected", isOn: Binding(get: { info["protected"] as? Bool ?? false }, set: { ask("protect", ["on": $0]) })).disabled(machine.discs[drive].map { Machine.isFolder($0.url) } ?? true)
                    }.font(.callout).padding(10)
                }
            }
        }
        .frame(minWidth: 620, minHeight: 380)
        .navigationTitle("Discs")
        .navigationSubtitle([machine.discs[drive]?.title, (info["label"] as? String).flatMap { $0.isEmpty ? nil : $0 }.map { "“\($0)”" }].compactMap(\.self).joined(separator: " · "))
        .toolbar {
            ToolbarItem(placement: .principal) { Picker("Drive", selection: $drive) { Text("Drive A").tag(0); Text("Drive B").tag(1) }.pickerStyle(.segmented) }
            ToolbarItemGroup {
                Button { if let f = chosen.first { run(f) } } label: { Label("Run", systemImage: "play") }.disabled(chosen.count != 1 || chosen.first.flatMap(command) == nil).help("Run this file on the MSX")
                Button { for f in chosen { extract(f) } } label: { Label("Copy to the Mac…", systemImage: "square.and.arrow.up") }.disabled(chosen.isEmpty).help("Save a copy of this file")
                Button { machine.ejectDisc(drive) } label: { Label("Eject", systemImage: "eject") }.disabled(machine.discs[drive] == nil).help("Take the disc out")
            }
        }
        .overlay { if machine.isOn, !machine.hasDiscs { NeedsROMs(what: "There’s no disc drive", why: AppSettings.shared.drives == 0 ? "Give it one in Machine ▸ The Machine." : "There’s no disc ROM that suits. Choose the free BASIC, or add your own MSX’s ROMs.") } }
        .dropDestination(for: URL.self) { u, _ in return drop(u) }
        .sheet(isPresented: Binding(get: { reading != nil }, set: { if !$0 { reading = nil } })) { TextSheet(title: reading?.name ?? "", text: reading?.text ?? "") }
        .alert("Discs", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) { Button("OK") {} } message: { Text(error ?? "") }
        .task(id: "\(machine.mediaNumber) \(drive) \(machine.isOn)") { await load() }
    }

    private func load() async {
        let d = drive
        guard let h = machine.host, let v = try? await h.answer({ s in Box(s.object("disc", ["drive": Machine.drive(d)])) }).value else { (files, info) = ([], [:]); return }
        info = v
        files = (v["files"] as? [JSON] ?? []).enumerated().map { i, f in
            File(name: f["name"] as? String ?? "", kind: f["kind"] as? String ?? "", size: f["size"] as? Int ?? 0, written: (f["written"] as? String).flatMap(Self.date), readOnly: f["readOnly"] as? Bool ?? false, id: i)
        }
        selection = selection.filter { s in files.contains { $0.id == s } }
    }
    @discardableResult
    private func ask(_ what: String, _ a: JSON = [:]) -> Any? {
        do {
            guard let h = machine.host else { return nil }
            let d = drive
            let r = try h.ask { try $0.command("disc", a.merging(["do": what, "drive": Machine.drive(d)]) { x, _ in x }) }
            Task { await load() }
            return r
        } catch { self.error = error.localizedDescription; return nil }
    }
    private static let format: DateFormatter = { let f = DateFormatter(); f.locale = Locale(identifier: "en_US_POSIX"); f.dateFormat = "yyyy-MM-dd HH:mm"; return f }()
    private static func date(_ s: String) -> Date? { format.date(from: String(s.prefix(16))) }
    private func ending(_ f: File) -> String { (f.name as NSString).pathExtension.lowercased() }
    private func icon(_ f: File) -> String { ["bas": "chevron.left.forwardslash.chevron.right", "bin": "cpu", "com": "terminal", "txt": "text.alignleft", "doc": "text.alignleft"][ending(f)] ?? (f.kind == "folder" ? "folder" : "doc") }
    /// What starts it, in BASIC, if anything does.
    private func command(_ f: File) -> String? {
        guard machine.hasBasic else { return nil }
        let n = "\(Machine.drive(drive)):\(f.name)"
        return switch ending(f) { case "bas": "RUN\"\(n)\"\n"; case "bin": "BLOAD\"\(n)\",R\n"; default: nil }
    }
    private func run(_ f: File) {
        guard let c = command(f) else { return }
        machine.type(c)
        Windows.open(.console)
    }
    private func read(_ f: File) {
        if let r = ask("extract", ["file": f.name, "text": true]) as? JSON { reading = (f.name, r["text"] as? String ?? "") }
    }
    private func extract(_ f: File) {
        let p = NSSavePanel()
        p.nameFieldStringValue = f.name
        guard p.runModal() == .OK, let u = p.url else { return }
        ask("extract", ["file": f.name, "to": u.path])
    }
    private func delete(_ f: File) { ask("delete", ["file": f.name]) }
    private func drop(_ urls: [URL]) -> Bool {
        for u in urls {
            if Machine.discTypes.contains(u.pathExtension.lowercased()) || Machine.isFolder(u) { machine.insert(u, drive: drive) } else if machine.discs[drive] != nil {
                ask("add", ["from": u.path])
            } else { return false }
        }
        return true
    }
}

struct TextSheet: View {
    let title: String, text: String
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title).font(.title3.bold())
            ScrollView { Text(text).font(.system(size: 12, design: .monospaced)).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading).padding(8) }
                .background(Color(nsColor: .textBackgroundColor)).clipShape(RoundedRectangle(cornerRadius: 6))
            HStack {
                Button("Copy") { NSPasteboard.general.clearContents(); NSPasteboard.general.setString(text, forType: .string) }
                Spacer()
                Button("Done") { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }.padding(18).frame(width: 640, height: 480)
    }
}
