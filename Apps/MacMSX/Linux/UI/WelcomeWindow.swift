import MsxKit
import CGtk
import Foundation

/// The first thing MacMSX shows (unless Preferences says otherwise): its
/// three parts, the MSX, the Game Library and the debugger, and things
/// worth trying.
@MainActor
enum WelcomeWindow {
    private static var m: Machine { .shared }
    private static func go(_ run: () -> Void) { run(); Windows.dismiss(.welcome) }
    private static func play(_ n: Int) { if let u = Included.all[n].url { m.open(u) } }

    static func make() -> Window {
        let hero = Box(.horizontal, spacing: 32) {
            Box(.vertical, spacing: 12) {
                Label("Welcome to", style: "title-2", "dim-label").xalign(0)
                Label(App.name, style: "hero").xalign(0)
                Label("The home computer that a dozen makers agreed on, on your computer. Plug in a cartridge, write some BASIC, or take the whole machine apart while it runs.", style: "title-4", "dim-label").xalign(0).wrap().maxWidthChars(48)
                KeyStripe.make().margin(top: 4)
            }.expand(horizontal: true).align(vertical: GTK_ALIGN_CENTER)
            LiveScreen.make().align(vertical: GTK_ALIGN_CENTER)
        }
        let cards = Box(.horizontal, spacing: 18) {
            card("first", "The MSX", "An MSX1, MSX2 or MSX2+, with cartridges, discs, tapes, and every sound chip that mattered. Everything loads in seconds. Rewind when it goes wrong.", Art.computer()) {
                if let g = GameLibrary.shared.recent.first { Button("Play \(g.title)") { go { m.open(g.url) } }.tooltip("The last thing you played, from the start") }
                Button("Open a Cartridge or Disc…") { m.openFile() }.tooltip("ROM, MX1, MX2, DSK, CAS, TSX or WAV, or a program: BAS, BIN or ASM")
                Button("Switch On") { go { Windows.open(.console) } }.style("first").tooltip("Straight to BASIC")
            }
            card("second", "Game Library", "Drag in your cartridges, discs and tapes, or a whole folder of them, and they’re sorted, named and ready. With new programs to try, and a Top 25 to look out in the loft.", Art.covers()) {
                Button("Browse Games") { go { Windows.open(.library) } }.style("second")
            }
            card("third", "The Debugger", "Step forwards, or backwards, through Z80 or BASIC. Watch memory, find the sprites in it, silence a voice, patch code as it runs, and see what’s eating the frame.", Art.code()) {
                Button("Edit BASIC") { go { Windows.open(.console); Windows.open(.basic) } }
                Button("Open the Debugger") { go { Windows.open(.console); Windows.open(.debugger) } }.style("third")
            }
        }.homogeneous()
        let explore = Box(.horizontal, spacing: 12) {
            tile("network-server-symbolic", "Let an AI drive", "Connect an agent with MCP") { Windows.open(.agentSetup) }
            tile("video-display-symbolic", "Night Ferry", "What an MSX2 can do") { go { play(0) } }
            tile("application-x-firmware-symbolic", "Your own MSX’s ROMs", "Free ones are built in") { Windows.open(.roms) }
            tile("starred-symbolic", "What’s new in \(WhatsNew.version)", "Everything in this version", new: WhatsNew.unseen) { Windows.open(.whatsNew) }
        }.homogeneous()
        let all = LaunchScreen.allCases
        let launch = DropDown(all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
        let footer = Box(.horizontal, spacing: 10) {
            Label("When \(App.name) opens, show", style: "dim-label")
            launch
            Spacer()
            Label("Menu ▸ Welcome to \(App.name) brings this back.", style: "dim-label")
        }
        let body = Box(.vertical, spacing: 24) { hero; cards; Label("Things to Try", style: "heading", "dim-label").xalign(0); explore; footer }.margin(top: 0, bottom: 22, start: 36, end: 36)
        let w = toolWindow("Welcome to \(App.name)", 1080, 960, header: HeaderBar(title: Label("")), ScrolledWindow(body, horizontal: GTK_POLICY_NEVER).expand())
        w.style("home")
        // (It's dark whatever the rest of the desktop is.)
        w.minimumSize(width: 900, height: 480)
        body.onDropFiles { u, _, _ in
            guard let f = u.first(where: Machine.canOpen) else { return false }
            go { m.open(f) }
            return true
        }
        // What's been chosen from here has gone in.
        let before = m.timesOn
        w.track { if m.timesOn != before { MainLoop.after(0) { w.close() } } }
        return w
    }

    private static func card(_ style: String, _ title: String, _ blurb: String, _ art: Widget, @WidgetList _ actions: () -> [Widget]) -> Widget {
        Box(.vertical, spacing: 12) {
            art.size(height: 132)
            Label(title, style: "title-2").xalign(0)
            Label(blurb, style: "dim-label").xalign(0).wrap().align(vertical: GTK_ALIGN_START).expand(vertical: true)
            Box(.vertical, spacing: 8, actions)
        }.style("home-card", style)
    }
    private static func tile(_ icon: String, _ title: String, _ detail: String, new: Bool = false, _ run: @escaping () -> Void) -> Widget {
        Button(child: Box(.horizontal, spacing: 12) {
            Icon(icon, size: 22)
            Box(.vertical, spacing: 2) { Label(title, style: "heading").xalign(0).ellipsize(); Label(detail, style: "caption", "dim-label").xalign(0).ellipsize() }.expand(horizontal: true)
            if new { Label("New", style: "new").align(vertical: GTK_ALIGN_CENTER) }
        }, run).style("explore")
    }
}

/// Some of its keys, in charcoal, with the ones that always stood out in colours of their own.
@MainActor
enum KeyStripe {
    static func make() -> Widget {
        let keys: [(String, Double, Paint)] = [("ESC", 32, Look.coral), ("CTRL", 38, Look.key), ("GRAPH", 44, Look.key), ("Q", 26, Look.key), ("W", 26, Look.key), ("E", 26, Look.key), ("SELECT", 46, Look.key), ("RETURN", 58, Look.key), ("◀", 28, Look.cyan), ("▲", 28, Look.cyan), ("▼", 28, Look.cyan), ("▶", 28, Look.cyan)], font = "Sans Bold 9px"
        return DrawingArea(width: Int32(keys.reduce(0) { $0 + $1.1 + 5 }), height: 26) { c, _, h in
            var x = 0.0
            for (name, w, p) in keys {
                c.roundedRectangle(x, 0, w, h, radius: 4)
                c.shade((0, 0), (0, h), [(Paint(min(1, p.r * 1.15), min(1, p.g * 1.15), min(1, p.b * 1.15)), 1), (p, 1)])
                c.roundedRectangle(x + 0.5, 0.5, w - 1, h - 1, radius: 4); c.color(1, 1, 1, 0.18); c.stroke()
                let m = c.measure(name, font: font)
                if p.r == Look.key.r { c.color(1, 1, 1, 0.9) } else { c.color(0, 0, 0, 0.75) }
                c.text(name, x: x + w / 2 - m.width / 2, y: h / 2 - m.height / 2, font: font)
                x += w + 5
            }
        }.align(horizontal: GTK_ALIGN_START).canTarget(false)
    }
}

/// An MSX2+, really running: the demo that comes with MacMSX, on a television.
@MainActor
enum LiveScreen {
    private final class Running { var host: EmulatorHost?, number: UInt64 = .max, image: PlatformImage? }
    static func make() -> Widget {
        let r = Running()
        let d = moving(352, 300, 50, while: { true }) { c, w, h, _ in
            c.roundedRectangle(0, 0, w, h, radius: 19)
            c.shade((0, 0), (0, h), [(Look.key, 1), (Look.coal, 1)])
            if let p = r.host?.published.picture, p.number != r.number, let i = p.image { (r.number, r.image) = (p.number, PlatformImage(i)) }
            let (x, y, across, down) = (11.0, 11.0, w - 22, h - 22)
            c.save()
            c.roundedRectangle(x, y, across, down, radius: 12); c.clip()
            c.color(0, 0, 0); c.rectangle(x, y, across, down); c.fill()
            if let i = r.image { c.image(i, x: x, y: y, width: across, height: down) }
            c.color(0, 0, 0, 0.28)
            for n in stride(from: 0.0, to: down, by: 2) { c.rectangle(x, y + n, across, 0.7) }
            c.fill()
            c.restore()
            c.roundedRectangle(x + 0.5, y + 0.5, across - 1, down - 1, radius: 12); c.color(1, 1, 1, 0.12); c.stroke()
        }
        d.onMap {
            guard r.host == nil, let u = Included.all[0].url, let c = try? AppSettings.makeMsx() else { return }
            _ = try? c.command("options", ["rewind": false])
            _ = try? c.command("open", ["path": u.path])
            let host = EmulatorHost(msx: c, sound: false)
            // (Past the BIOS's own beginning, so that there's something to see.)
            host.send { s in let end = s.now + UInt64(5 * s.hz); while s.now < end { _ = s.run(clocks: end - s.now) } }
            r.host = host
        }
        d.onUnmap { r.host?.shutDown(); r.host = nil }
        return d.accessibleLabel("An MSX running a demo of a ferry crossing by moonlight")
    }
}

@MainActor
private enum Art {
    private static func back(_ c: Cairo, _ w: Double, _ h: Double, _ a: (Paint, Double), _ b: (Paint, Double)) {
        c.roundedRectangle(0, 0, w, h, radius: 12)
        c.clip()
        c.rectangle(0, 0, w, h)
        c.shade((0, 0), (w, h), [a, b])
    }
    /// A computer all in one with its keyboard, and a cartridge in the top: our own, and nobody's in particular.
    static func computer() -> Widget {
        DrawingArea(width: 200, height: 132) { c, width, height in
            back(c, width, height, (Look.cyan, 0.5), (Look.coal, 0.6))
            c.translate(width * 0.06, height * 0.05)
            c.scale(0.88, 0.88)
            let w = 284.0, h = 88.0, x = (width - w) / 2, y = 33.0, grey = { (v: Double) in Paint(v, v, v) }
            @MainActor func box(_ bx: Double, _ by: Double, _ bw: Double, _ bh: Double, _ p: Paint, _ round: Double = 2, _ alpha: Double = 1) {
                c.color(p.r, p.g, p.b, alpha)
                if round > 0 { c.roundedRectangle(bx, by, bw, bh, radius: round) } else { c.rectangle(bx, by, bw, bh) }
                c.fill()
            }
            c.save()
            c.translate(x + w / 2, y + h + 2); c.scale((w + 12) / 2, 10)
            c.color(0, 0, 0, 0.45); c.circle(0, 0, radius: 1); c.fill()
            c.restore()
            // The cartridge, standing in its slot.
            box(x + 190, 10, 66, 32, grey(0.1), 3)
            box(x + 196, 14, 54, 17, Look.gold)
            box(x + 196, 25, 54, 3, Look.coral, 0)
            c.roundedRectangle(x, y, w, h, radius: 8)
            c.shade((x, y), (x, y + h), [(grey(0.27), 1), (grey(0.13), 1)])
            box(x + 184, y + 4, 78, 4, grey(0), 2, 0.7)
            for i in 0..<5 { box(x + 14 + Double(i) * 31, y + 14, 28, 7, Look.key) }
            for (i, p) in [Look.coral, Look.gold, Look.cyan].enumerated() { box(x + w - 28 + Double(i) * 6, y + 15, 4, 4, p) }
            box(x + 10, y + 26, w - 20, 56, grey(0), 4, 0.45)
            for row in 0..<4 { for k in 0..<15 { box(x + 14 + Double(k) * 12.4 + Double(row) * 2, y + 29 + Double(row) * 10.4, 11, 9, k == 0 && row < 1 ? Look.coral : grey(0.36)) } }
            box(x + 60, y + 71, 110, 8, grey(0.36))
            // The four that move the cursor, in a ring.
            let (cx, cy) = (x + w - 39, y + 54.0)
            for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] { box(cx + dx * 15 - 8, cy + dy * 14 - 6, 16, 12, Look.cyan, 3) }
        }.canTarget(false)
    }
    /// Some covers, fanned out: the user's own, or the Classics'.
    static func covers() -> Widget {
        let l = GameLibrary.shared, mine = l.games.filter { l.cover($0) != nil }.prefix(5)
        let all: [Cover.What] = mine.count >= 5 ? mine.map { .of($0) } : [7, 2, 0, 5, 8].map { .of(Classic.all[$0]) }
        return DrawingArea(width: 200, height: 132) { c, w, h in
            back(c, w, h, (Look.coral, 0.75), (Look.coal, 0.4))
            for i in [0, 4, 1, 3, 2] {
                let place = Double(i) - 2
                c.save()
                c.translate(w / 2 + place * 42, h / 2 + 56 + abs(place) * 7)
                cairo_rotate(c.context, place * 9 * .pi / 180)
                c.translate(-40, -100)
                c.color(0, 0, 0, 0.35); c.roundedRectangle(-2, 0, 84, 104, radius: 7); c.fill()
                c.roundedRectangle(0, 0, 80, 100, radius: 5)
                c.clip()
                Cover.draw(c, all[i], 80, 100)
                c.restore()
            }
        }.canTarget(false)
    }
    /// Code scrolling past a breakpoint.
    private static let lines = ["wait:   halt", "ld a, (next)", "out ($99), a", "ld a, 128 + 23", "out ($99), a", "ld hl, tune", "call music.play", "ld de, copy", "call vdp.do", "djnz wait", "ret"]
    static func code() -> Widget {
        moving(200, 132, 4, while: { true }) { c, w, h, t in
            back(c, w, h, (Look.gold, 0.32), (Look.coal, 0.2))
            for row in 0..<7 {
                let i = (Int(t / 0.8) + row) % lines.count, y = h / 2 + (Double(row) - 3.5) * 18, font = "Monospace 12px"
                if row == 3 { c.color(Look.cyan.r, Look.cyan.g, Look.cyan.b, 0.55); c.rectangle(0, y, w, 18); c.fill() }
                if i == 5 { c.color(1, 0.25, 0.25); c.circle(16, y + 9, radius: 4); c.fill() }
                c.color(1, 1, 1, 0.35); c.text(String(format: "%04X", 0x4012 + i * 3), x: 28, y: y + 1, font: font)
                if row == 3 { c.color(1, 1, 1) } else { c.color(1, 1, 1, 0.85) }
                c.text(lines[i], x: 72, y: y + 1, font: font)
            }
        }
    }
}
