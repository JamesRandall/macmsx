import CGtk
import Foundation
import MsxKit

/// The ROMs window: a drop zone that finds an MSX's ROMs in whatever lands on
/// it, what it found, and which are used.
@MainActor
enum ROMsWindow {
    private static var m: Machine { .shared }
    private static var s: AppSettings { .shared }
    private static var adder: ROMAdder { .shared }

    static func make() -> Window {
        let w = toolWindow("ROMs", 640, 700, page())
        w.minimumSize(width: 560, height: 560)
        return w
    }

    /// (It's a page of Preferences too.)
    static func page() -> Widget {
        let found = Box(.vertical, spacing: 10), own = Box(.vertical, spacing: 10), inside = Box(.vertical, spacing: 8), advice = Box(.vertical, spacing: 6)
        fill(found) { results() }
        fill(own) { _ = s.romsNumber; return ROMs.shared.all.isEmpty ? [] : [heading("Yours")] + ROMs.shared.all.map(card) }
        fill(advice) { (m.isOn ? m.fitted["advice"] as? [String] ?? [] : []).map { line("application-x-addon-symbolic", nil, $0) } }
        fill(inside) { m.isOn ? [heading("In the \(m.model) Now")] + (m.fitted["roms"] as? [JSON] ?? []).map { r in
            line(r["bundled"] as? Bool == true ? "package-x-generic-symbolic" : "avatar-default-symbolic", capital(r["title"] as? String ?? "") + ": \(r["name"] as? String ?? "")", r["unlocks"] as? String ?? "")
        } : [] }
        let systems = ["auto", "basic", "cbios"]
        let which = ToggleGroup(["Automatic", "The Free BASIC", "C-BIOS Alone"], selected: systems.firstIndex(of: s.system) ?? 0) { if s.system != systems[$0] { s.system = systems[$0] } }.homogeneous().accessibleLabel("What the MSX starts with")
        which.track { let i = systems.firstIndex(of: s.system) ?? 0; if which.selected != i { which.selected = i } }
        let about = Label("", style: "dim-label").wrap().xalign(0)
        about.track {
            about.text = switch s.system {
            case "basic": "The BIOS, BASIC and disc ROM that come with MacMSX, whatever you’ve added. They’re free ones, written afresh: cartridges, discs, tapes and BASIC all work, but not every program that leans on Microsoft’s own code."
            case "cbios": "C-BIOS, just as its authors made it. It runs cartridges on every kind of MSX, and starts discs with MSX-DOS on. It has no BASIC, so tapes, BASIC programs and most other discs won’t work until you change this."
            default: "Your own ROMs, for each kind of MSX that you’ve added a BIOS for; and for the others the free ones that come with MacMSX."
            }
        }
        let list = Box(.vertical, spacing: 10) { found; own; heading("What the MSX Starts With"); which; about; advice; inside }.margin(horizontal: 20)
        return Box(.vertical, spacing: 14) {
            zone().margin(top: 20, start: 20, end: 20)
            ScrolledWindow(list).expand()
            Box(.horizontal, spacing: 12) {
                Label("ROMs you add are copied into MacMSX’s own folder. They belong to Microsoft and to the makers of each MSX, so MacMSX can’t supply them.", style: "caption", "dim-label").wrap().xalign(0).expand(horizontal: true)
                Button("Show in Files") { Platform.open(ROMs.shared.folder) }.style("flat").align(vertical: GTK_ALIGN_CENTER)
            }.margin(top: 0, bottom: 14, start: 20, end: 20)
            restart()
        }
    }

    /// Fills a box, and again when what it's about changes.
    private static func fill(_ b: Box, _ with: @escaping () -> [Widget]) {
        var now: [Widget] = []
        b.track {
            let new = with()
            now.forEach(b.remove)
            now = new
            now.forEach { b.append($0) }
            b.isVisible = !now.isEmpty
        }
    }
    private static func heading(_ t: String) -> Widget { Label(t, style: "heading").xalign(0).margin(top: 4) }
    private static func capital(_ s: String) -> String { s.prefix(1).uppercased() + s.dropFirst() }
    private static func line(_ icon: String, _ a: String?, _ b: String, _ kind: String = "dim-label", _ help: String? = nil) -> Widget {
        let i = Icon(icon).style(kind).align(vertical: GTK_ALIGN_START).margin(top: 2)
        if let help { i.tooltip(help) }
        return Box(.horizontal, spacing: 10) {
            i
            Box(.vertical, spacing: 1) {
                if let a { Label(a).wrap().xalign(0) }
                Label(b, style: a == nil ? "dim-label" : "caption", "dim-label").wrap().xalign(0)
            }.expand(horizontal: true)
        }
    }

    /// Drop ROM files, folders or ZIPs here (or choose them).
    private static func zone() -> Widget {
        let title = Label("", style: "heading").xalign(0), icon = Icon("application-x-firmware-symbolic", size: 40)
        // (GTK's file chooser takes files or a folder, but not either.)
        let choose = Box(.vertical, spacing: 6) {
            Button("Choose…") { Platform.chooseSeveral([], "Choose an MSX’s ROMs, or ZIPs") { add($0) } }
            Button("Folder…") { FileDialogs.chooseFolder(title: "Choose a folder of an MSX’s ROMs") { if let u = $0 { add([u]) } } }
        }.align(vertical: GTK_ALIGN_CENTER)
        let all = Box(.horizontal, spacing: 16) {
            icon
            Box(.vertical, spacing: 4) {
                title
                Label("The BIOS, the sub-ROM, a disc ROM, MSX-MUSIC, kanji: as files, a folder of them, or a ZIP. MacMSX knows them by what’s in them, whatever they’re called, and puts each where it goes.", style: "caption", "dim-label").wrap().xalign(0)
            }.expand(horizontal: true).align(vertical: GTK_ALIGN_CENTER)
            choose
        }.style("zone").accessibleLabel("Drop MSX ROMs here")
        all.track {
            title.text = adder.adding ? "Looking for ROMs…" : "Drop your own MSX’s ROMs here"
            icon.name = adder.adding ? "system-search-symbolic" : "application-x-firmware-symbolic"
        }
        all.onDropFiles { u, _, _ in add(u); return true }
        return all
    }
    private static func add(_ u: [URL]) { Task { await adder.add(u) } }

    /// What the last lot had in it: ROMs, and anything that wasn't one, with the reason.
    private static func results() -> [Widget] {
        guard let r = adder.report else { return [] }
        let b = Box(.vertical, spacing: 8).style("found")
        b.append(Box(.horizontal) {
            Label(r.summary, style: "heading").xalign(0).expand(horizontal: true)
            Button(icon: "window-close-symbolic") { adder.clear() }.style("flat", "circular").tooltip("Dismiss")
        })
        for f in r.found { for m in f.roms { b.append(line(trust(m.known).0, "\(m.name): \(m.title)", (f.had ? "Already in your ROMs. " : "Added, from \(f.origin). ") + m.unlocks, trust(m.known).1, trust(m.known).2)) } }
        for x in r.rejected { b.append(line("dialog-warning-symbolic", x.name, x.why, "warning")) }
        return [b]
    }
    /// A dump that's known to be good, or one that only looks right.
    private static func trust(_ known: Bool) -> (String, String, String) {
        known ? ("object-select-symbolic", "known", "A known good dump") : ("dialog-question-symbolic", "unknown", "It’s laid out as one, but it isn’t a dump MacMSX knows")
    }

    private static func card(_ f: ROMs.File) -> Widget {
        let on = !s.unusedROMs.contains(f.id)
        let use = CheckButton("", isOn: on) { ROMs.shared.use(f, $0) }.tooltip(on ? "Don’t use it" : "Use it").accessibleLabel("Use it").align(vertical: GTK_ALIGN_START)
        let bin = Button(icon: "user-trash-symbolic") { do { try ROMs.shared.remove(f) } catch { Ask.tell("That didn’t work", error.localizedDescription) } }.style("flat").tooltip("Remove (MacMSX’s copy goes to the Trash)").align(vertical: GTK_ALIGN_START)
        let c = Box(.horizontal, spacing: 12) {
            use
            Box(.vertical, spacing: 6) {
                for r in f.roms { line(trust(r.known).0, "\(r.name): \(r.title)", r.unlocks, trust(r.known).1, trust(r.known).2) }
                Label(f.id, style: "caption", "dim-label").xalign(0).ellipsize()
            }.expand(horizontal: true)
            bin
        }.style("rom")
        c.setStyle("used", on)
        return c
    }

    /// The MSX goes on with the ROMs it was switched on with until it's told otherwise.
    private static func restart() -> Widget {
        let b = Box(.horizontal, spacing: 12) {
            Icon("view-refresh-symbolic", size: 24).style("warning")
            Box(.vertical, spacing: 2) {
                Label("The MSX’s still running its old ROMs", style: "heading").xalign(0)
                Label("Restarting is as switching off and on. Discs stay in their drives.", style: "dim-label").wrap().xalign(0)
            }.expand(horizontal: true)
            Button("Restart") { m.hardwareChanged() }.style("suggested-action").align(vertical: GTK_ALIGN_CENTER)
        }.style("restart")
        b.track { _ = s.romsNumber; b.isVisible = m.wantsNewROMs || m.isOn && m.fitted["system"] as? String != s.system }
        return b
    }
}
