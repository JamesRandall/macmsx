import MsxKit
import SwiftUI

// The ROMs window: a drop zone that finds an MSX's ROMs in whatever lands on it, what it found, and which are used.
// (After MacAmiga's.)

/// Adding ROMs, and what came of it.
@MainActor @Observable
final class ROMAdder {
    static let shared = ROMAdder()
    private(set) var report: ROMs.Report?
    private(set) var adding = false
    private(set) var times = 0

    @discardableResult
    func add(_ urls: [URL]) async -> ROMs.Report {
        adding = true
        let r = await ROMs.shared.add(urls)
        (adding, report) = (false, r)
        times += 1
        return r
    }
    func choose() async {
        let p = NSOpenPanel()
        (p.canChooseDirectories, p.canChooseFiles, p.allowsMultipleSelection, p.prompt) = (true, true, true, "Add")
        p.message = "Choose an MSX’s ROMs, folders of them, or ZIPs"
        if p.runModal() == .OK { await add(p.urls) }
    }
    func clear() { report = nil }
}

/// Drop ROM files, folders or ZIPs here (or choose them).
struct ROMDropZone: View {
    @State private var adder = ROMAdder.shared
    @State private var targeted = false
    var body: some View {
        HStack(spacing: 16) {
            Image(systemName: adder.adding ? "magnifyingglass" : "memorychip").font(.system(size: 34, weight: .thin)).frame(width: 44)
                .foregroundStyle(targeted ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                .symbolEffect(.bounce, value: adder.times)
            VStack(alignment: .leading, spacing: 4) {
                Text(adder.adding ? "Looking for ROMs…" : targeted ? "Drop to add" : "Drop your own MSX’s ROMs here").font(.headline)
                Text("The BIOS, the sub-ROM, a disc ROM, MSX-MUSIC, kanji: as files, a folder of them, or a ZIP. MacMSX knows them by what’s in them, whatever they’re called, and puts each where it goes.")
                    .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
            Button("Choose…") { Task { await adder.choose() } }.controlSize(.large)
        }
        .padding(20)
        .background(RoundedRectangle(cornerRadius: 18, style: .continuous).fill(targeted ? AnyShapeStyle(.tint.opacity(0.16)) : AnyShapeStyle(Color.primary.opacity(0.04))))
        .overlay(RoundedRectangle(cornerRadius: 18, style: .continuous).strokeBorder(style: StrokeStyle(lineWidth: targeted ? 2.5 : 1.5, dash: [9, 7])).foregroundStyle(targeted ? AnyShapeStyle(.tint) : AnyShapeStyle(Color.secondary.opacity(0.55))))
        .contentShape(Rectangle())
        .animation(.easeOut(duration: 0.15), value: targeted)
        .dropDestination(for: URL.self) { u, _ in Task { await adder.add(u) }; return true } isTargeted: { targeted = $0 }
        .accessibilityElement(children: .contain).accessibilityLabel("Drop MSX ROMs here")
    }
}

/// What the last lot had in it: ROMs, and anything that wasn't one, with the reason.
struct ROMResults: View {
    @State private var adder = ROMAdder.shared
    var body: some View {
        if let r = adder.report {
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(r.summary).font(.subheadline.weight(.semibold))
                    Spacer()
                    Button { withAnimation { adder.clear() } } label: { Image(systemName: "xmark.circle.fill") }.buttonStyle(.borderless).foregroundStyle(.secondary).help("Dismiss")
                }
                ForEach(r.found) { f in
                    ForEach(f.roms) { m in line("\(m.name): \(m.title)", (f.had ? "Already in your ROMs. " : "Added, from \(f.origin). ") + m.unlocks) { ROMTrust(known: m.known) } }
                }
                ForEach(r.rejected) { x in line(x.name, x.why) { Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange) } }
            }
            .padding(14).background(Color.primary.opacity(0.07), in: RoundedRectangle(cornerRadius: 14, style: .continuous))
        }
    }
    private func line(_ a: String, _ b: String, @ViewBuilder _ icon: () -> some View) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            icon()
            VStack(alignment: .leading, spacing: 1) {
                Text(a).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                Text(b).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}

/// A dump that's known to be good, or one that only looks right.
struct ROMTrust: View {
    let known: Bool
    var body: some View {
        Image(systemName: known ? "checkmark.seal.fill" : "questionmark.circle.fill").foregroundStyle(known ? Color.green : .blue)
            .help(known ? "A known good dump" : "It’s laid out as one, but it isn’t a dump MacMSX knows")
    }
}

struct ROMsWindow: View {
    @State private var machine = Machine.shared
    @State private var settings = AppSettings.shared
    @State private var adder = ROMAdder.shared
    @State private var error: String?

    var body: some View {
        let _ = settings.romsNumber
        VStack(alignment: .leading, spacing: 14) {
            ROMDropZone()
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    ROMResults()
                    if !ROMs.shared.all.isEmpty {
                        Text("Yours").font(.headline).padding(.top, 4)
                        ForEach(ROMs.shared.all) { card($0) }
                    }
                    Text("What the MSX Starts With").font(.headline).padding(.top, 4)
                    Picker("What the MSX starts with", selection: $settings.system) { Text("Automatic").tag("auto"); Text("The Free BASIC").tag("basic"); Text("C-BIOS Alone").tag("cbios") }.pickerStyle(.segmented).labelsHidden()
                    Text(about).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    ForEach(advice, id: \.self) { a in Label(a, systemImage: "puzzlepiece").font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true) }
                    if machine.isOn { inside }
                }.frame(maxWidth: .infinity, alignment: .leading)
            }
            HStack(alignment: .firstTextBaseline) {
                Text("ROMs you add are copied into MacMSX’s own folder. They belong to Microsoft and to the makers of each MSX, so MacMSX can’t supply them.").font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                Spacer()
                Button("Show in Finder") { NSWorkspace.shared.open(ROMs.shared.folder) }.buttonStyle(.link)
            }
        }
        .padding(20)
        .frame(minWidth: 560, minHeight: 560)
        .safeAreaInset(edge: .bottom, spacing: 0) { restartBar }
        .animation(.snappy(duration: 0.25), value: adder.times)
        .alert("That didn’t work", isPresented: Binding(get: { error != nil }, set: { if !$0 { error = nil } })) {} message: { Text(error ?? "") }
    }
    private var about: String {
        switch settings.system {
        case "basic": "The BIOS, BASIC and disc ROM that come with MacMSX, whatever you’ve added. They’re free ones, written afresh: cartridges, discs, tapes and BASIC all work, but not every program that leans on Microsoft’s own code."
        case "cbios": "C-BIOS, just as its authors made it. It runs cartridges on every kind of MSX, and starts discs with MSX-DOS on. It has no BASIC, so tapes, BASIC programs and most other discs won’t work until you change this."
        default: "Your own ROMs, for each kind of MSX that you’ve added a BIOS for; and for the others the free ones that come with MacMSX."
        }
    }
    private var advice: [String] { machine.isOn ? machine.fitted["advice"] as? [String] ?? [] : [] }

    private static func capital(_ s: String) -> String { s.prefix(1).uppercased() + s.dropFirst() }
    /// What the MSX that's on has, and what each is for.
    private var inside: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("In the \(machine.model) Now").font(.headline).padding(.top, 4)
            ForEach(Array((machine.fitted["roms"] as? [JSON] ?? []).enumerated()), id: \.offset) { _, r in
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Image(systemName: r["bundled"] as? Bool == true ? "gift" : "person.crop.circle.badge.checkmark").foregroundStyle(.secondary).frame(width: 18)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(Self.capital(r["title"] as? String ?? "") + ": \(r["name"] as? String ?? "")").font(.callout.weight(.medium))
                        Text(r["unlocks"] as? String ?? "").font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
        }
    }

    /// The MSX goes on with the ROMs it was switched on with until it's told otherwise.
    @ViewBuilder private var restartBar: some View {
        if machine.wantsNewROMs || machine.isOn && machine.fitted["system"] as? String != settings.system {
            HStack(spacing: 12) {
                Image(systemName: "exclamationmark.arrow.circlepath").font(.title2).foregroundStyle(.orange)
                VStack(alignment: .leading, spacing: 2) {
                    Text("The MSX’s still running its old ROMs").font(.headline)
                    Text("Restarting is as switching off and on. Discs stay in their drives.").font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                Button("Restart") { machine.hardwareChanged() }.buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
            }
            .padding(.horizontal, 20).padding(.vertical, 12)
            .background(.bar).overlay(alignment: .top) { Divider() }
        }
    }

    private func card(_ f: ROMs.File) -> some View {
        let on = !settings.unusedROMs.contains(f.id)
        return HStack(alignment: .top, spacing: 12) {
            Toggle("Use it", isOn: Binding(get: { on }, set: { ROMs.shared.use(f, $0) })).labelsHidden().help(on ? "Don’t use it" : "Use it")
            VStack(alignment: .leading, spacing: 6) {
                ForEach(f.roms) { r in
                    VStack(alignment: .leading, spacing: 2) {
                        HStack(spacing: 6) { Text("\(r.name): \(r.title)").font(.body.weight(.medium)); ROMTrust(known: r.known).font(.caption) }
                        Text(r.unlocks).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                }
                Text(f.id).font(.caption2).foregroundStyle(.tertiary)
            }
            Spacer(minLength: 0)
            Button { remove(f) } label: { Image(systemName: "trash") }.buttonStyle(.borderless).help("Remove (MacMSX’s copy goes to the Trash)")
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(on ? AnyShapeStyle(.tint.opacity(0.12)) : AnyShapeStyle(Color.primary.opacity(0.04)), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
    }
    private func remove(_ f: ROMs.File) { do { try ROMs.shared.remove(f) } catch { self.error = error.localizedDescription } }
}
