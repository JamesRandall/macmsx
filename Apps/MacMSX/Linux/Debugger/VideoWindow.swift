import MsxKit
import CGtk
import Foundation

/// Video memory as it is now: whole pages of it, the shapes that characters
/// and sprites are made of, the sprites, and the colours.
@MainActor
enum VideoWindow {
    enum Tab: String, CaseIterable { case maps = "Pages", tiles = "Shapes", sprites = "Sprites", colours = "Colours" }
    private(set) static var subtitle = ""
    static func make() -> Window { make(.maps) }
    static func make(_ tab: Tab) -> Window { VideoView(tab).window }
}

@MainActor
private final class VideoView {
    struct Sprite: Equatable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, address: Int, palette: Int, visible: Bool }
    struct Info: Sendable { var mode = "", page: Int?, pages = 1, names = 0, patterns = 0, spritePatterns = 0, size = 0x4000, old = true, sprites: [Sprite] = [], colours: [Int] = [], raw: [Int] = [] }
    private var m: Machine { .shared }
    private var tab: VideoWindow.Tab { didSet { changed() } }
    private var info = Info(), address = 0, page: Int?, chosen = 0, size = (0, 0)
    private var selected: Int?, at: (x: Int, y: Int)?
    private let picture = DotView(), title = WindowTitle("Video Memory"), left = Stack(), right = Stack(), consoleOff = StatusPage(icon: "system-shutdown-symbolic", title: "The MSX’s off")
    private let facts = FactsView(), sprites = Table(), swatches: DrawingArea, one: DrawingArea, colourFacts = FactsView(), colourNote = Label("", style: "dim-label").xalign(0).wrap()
    private let pages = DropDown(["What’s showing"]), named = FactsView(), start = FactsView(), its = Button("The Characters’"), picker = gtk_color_dialog_button_new(gtk_color_dialog_new())!
    private lazy var pageLine = line("Page", pages)
    private var settingColour = false
    private(set) var window: Window!

    init(_ t: VideoWindow.Tab) {
        tab = t
        weak var me: VideoView?
        swatches = DrawingArea { c, w, h in me?.drawColours(c, w, h) }
        one = DrawingArea(height: 70) { c, w, h in if let me { c.paint(Paint(me.colour)); c.roundedRectangle(0, 0, w, h, radius: 8); c.fill() } }
        me = self
        picture.zoom = 2
        picture.over = { [unowned self] c, across, down in over(c, across, down) }
        left.add(ScrolledWindow(picture.area.align(horizontal: GTK_ALIGN_START, vertical: GTK_ALIGN_START).margin(16)), name: "picture").add(swatches.margin(20), name: "colours").expand()
        left.style("video-back")
        sides()
        let zooms = [0.5, 1, 2, 3, 4], zoom = DropDown(zooms.map { "\($0.formatted())×" }, selected: 2) { [unowned self] in picture.zoom = zooms[$0] }.tooltip("Zoom")
        let group = ToggleGroup(VideoWindow.Tab.allCases.map(\.rawValue), selected: VideoWindow.Tab.allCases.firstIndex(of: t)!) { [unowned self] in tab = VideoWindow.Tab.allCases[$0] }
        let copy = Button(icon: "edit-copy-symbolic") { [unowned self] in if let i = picture.image?.png { Clipboard.setPNG(i) } }.tooltip("Copy the picture")
        let both = Paned(.horizontal, start: left, end: right.size(width: 330), position: 690).resizes(start: true, end: false)
        let bar = HeaderBar(title: title).start(group).end(copy).end(zoom)
        window = toolWindow("Video Memory", 1040, 700, header: bar, Overlay(both) { consoleOff }.expand())
        window.minimumSize(width: 820, height: 480)
        window.keep(self)

        let motion = MotionController()
        motion.onMotion { [unowned self] x, y in at = picture.dot(x, y); say() }
        motion.onLeave { [unowned self] in at = nil; say() }
        picture.area.add(motion)
        picture.area.onClick { [unowned self] _, x, y in
            guard tab == .sprites, let d = picture.dot(x, y) else { return }
            selected = min(31, d.y / 16 * 16 + d.x / 16)
            sprites.select([selected!])
            picture.area.queueDraw()
        }
        swatches.onClick { [unowned self] _, x, y in
            if let (_, n) = places(Double(swatches.width)).first(where: { $0.0.contains(CGPoint(x: x, y: y)) }) { chosen = n; settle() }
        }
        window.track { [unowned self] in
            _ = m.timesOn
            (info, selected, address, page) = (Info(), nil, 0, nil)
            consoleOff.isVisible = !m.isOn
            picture.show(nil)
            say()
        }
        poll(both, { Machine.shared.paused ? 300 : 100 }, { [unowned self] in
            let (w, a) = what
            return { s in (w, a, Self.draw(s, w, a), Self.look(s)) }
        }) { [unowned self] (w: String, a: [String: Int], i: CGImage?, n: Info) in
            // (Something else may have been asked for since.)
            guard w == what.0, a == what.1 else { return }
            if tab != .colours { picture.show(i) }
            let old = info.sprites
            info = n
            if n.sprites != old { sprites.reload(count: n.sprites.count) }
            settle()
        }
        changed()
    }

    private var what: (String, [String: Int]) {
        switch tab {
        case .maps: ("map", page.map { ["page": $0] } ?? [:])
        case .tiles: ("tiles", ["address": address, "columns": 32, "rows": 32])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
    }
    nonisolated private static func draw(_ s: Msx, _ what: String, _ a: [String: Int]) -> CGImage? {
        s.picture(of: what, a).flatMap { CGImage.pixels($0.pixels, width: $0.width, height: $0.height, alpha: true) }
    }
    nonisolated private static func look(_ s: Msx) -> Info {
        let c = s.object("hardware")["chip"] as? JSON ?? [:], n = { (k: String) in c[k] as? Int ?? 0 }
        var i = Info(mode: c["mode"] as? String ?? "", page: c["page"] as? Int, names: n("names"), patterns: n("patterns"), spritePatterns: n("spritePatterns"), size: s.object("memories")["vram"] as? Int ?? 0x4000, old: c["name"] as? String == "TMS9918A")
        // (The later modes have pages of twice the size.)
        i.pages = i.page == nil ? 1 : i.size / ((c["screen"] as? Int ?? 5) > 6 ? 0x10000 : 0x8000)
        i.sprites = s.list("sprites").map { d in
            let n = { (k: String) in d[k] as? Int ?? 0 }
            return Sprite(id: n("number"), x: n("x"), y: n("y"), width: n("width"), height: n("height"), address: n("address"), palette: n("palette"), visible: d["visible"] as? Bool ?? false)
        }
        i.colours = (s.picture(of: "palette")?.pixels ?? []).map { Int($0 & 0xFF) << 16 | Int($0 & 0xFF00) | Int($0 >> 16 & 0xFF) }
        let hex = Array((s.object("peek", ["space": "palette", "address": 0, "length": 32])["hex"] as? String ?? "").filter(\.isHexDigit))
        let bytes = stride(from: 0, to: hex.count - 1, by: 2).map { Int(String(hex[$0..<$0 + 2]), radix: 16) ?? 0 }
        i.raw = stride(from: 0, to: bytes.count - 1, by: 2).map { bytes[$0] | bytes[$0 + 1] << 8 }
        return i
    }

    /// Another tab, or another thing in it.
    private func changed() {
        at = nil
        left.visible = tab == .colours ? "colours" : "picture"
        right.visible = tab.rawValue
        // Pages come with half dots, for the modes that have them.
        picture.shape = tab == .maps ? 0.5 : 1
        picture.show(nil)
        settle()
    }
    private func say() {
        title.subtitle = !m.isOn ? "" : at.map { p in
            switch tab {
            case .tiles: String(format: "$%05X", address + (p.y / 8 * 32 + p.x / 8) * 8)
            case .sprites: "Sprite \(p.y / 16 * 16 + p.x / 16)"
            default: info.page == nil ? "Character \(p.x / 16), \(p.y / 8)" : "\(p.x / 2), \(p.y)"
            }
        } ?? info.mode
        window?.title = title.subtitle.isEmpty ? "Video Memory" : "Video Memory: \(info.mode)"
    }
    /// Brings everything at the side up to date.
    private func settle() {
        say()
        picture.area.queueDraw()
        switch tab {
        case .maps:
            if let i = picture.image { size = (i.width, i.height) }
            named.show([Facts("The Page", [("Mode", info.mode), ("Size", "\(size.0) × \(size.1)"), info.page == nil ? ("Named from", String(format: "$%05X", info.names)) : nil])])
            pageLine.isVisible = info.page != nil
            if let shown = info.page { pages.setItems(["What’s showing, \(shown)"] + (0..<info.pages).map(String.init), selected: page.map { $0 + 1 } ?? 0) }
        case .tiles:
            start.show([Facts("Shapes", [("From", String(format: "$%05X", address))])])
            its.isVisible = info.page == nil
        case .sprites: break
        case .colours:
            let c = colour, (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255), k = info.raw.indices.contains(chosen) ? info.raw[chosen] : 0
            colourFacts.show([Facts("Colour \(chosen)", [("Red, green, blue", info.old ? "fixed" : "\(k >> 4 & 7), \(k >> 8 & 7), \(k & 7)"), info.old ? nil : ("As it’s kept", String(format: "$%03X", k))])])
            colourNote.text = info.old ? "The TMS9918A’s fifteen colours, and clear. They’re always these." : "One of the palette’s sixteen, each from 512. Screens 8 and up have colours of their own, that don’t come from here."
            gtk_widget_set_visible(cast(picker), info.old ? 0 : 1)
            var v = GdkRGBA(red: Float(r) / 255, green: Float(g) / 255, blue: Float(b) / 255, alpha: 1)
            settingColour = true
            if let now = gtk_color_dialog_button_get_rgba(cast(picker)), gdk_rgba_equal(now, &v) == 0 { gtk_color_dialog_button_set_rgba(cast(picker), &v) }
            settingColour = false
            swatches.queueDraw()
            one.queueDraw()
        }
    }

    /// The sprite that's chosen.
    private func over(_ c: Cairo, _ across: Double, _ down: Double) {
        guard tab == .sprites, let n = selected, let i = picture.image else { return }
        let (w, h) = (Double(i.width) / 16 * across, Double(i.height) / 2 * down)
        c.accent(); c.rectangle(Double(n % 16) * w + 1, Double(n / 16) * h + 1, w - 2, h - 2); c.stroke(width: 2)
    }
    private func look(at a: Int) { address = min(max(0, a), info.size - 0x2000); changed() }

    // MARK: Colours

    private var colour: Int { info.colours.indices.contains(chosen) ? info.colours[chosen] : 0 }
    private func places(_ w: Double) -> [(CGRect, Int)] {
        let each = min(110, (w - 42) / 8)
        return info.colours.indices.map { n in (CGRect(x: Double(n % 8) * (each + 6), y: Double(n / 8) * (each + 6), width: each, height: each), n) }
    }
    private func drawColours(_ c: Cairo, _ w: Double, _ h: Double) {
        for (r, n) in places(w) {
            c.paint(Paint(info.colours[n]))
            c.roundedRectangle(r.minX, r.minY, r.width, r.height, radius: 3)
            c.fill()
            if n == chosen { c.color(1, 1, 1); c.roundedRectangle(r.minX + 1.25, r.minY + 1.25, r.width - 2.5, r.height - 2.5, radius: 3); c.stroke(width: 2.5) }
        }
    }

    // MARK: The side

    private func line(_ n: String, _ w: Widget) -> Widget { Box(.horizontal, spacing: 8) { Label(n).xalign(0).expand(horizontal: true); w } }
    private func sides() {
        func note(_ s: String) -> Widget { Label(s, style: "dim-label").xalign(0).wrap() }
        func page(_ w: [Widget]) -> Widget { ScrolledWindow(Box(.vertical, spacing: 14) { w }.margin(16), horizontal: GTK_POLICY_NEVER) }
        func step(_ n: String, _ by: Int) -> Widget {
            line(n, Box(.horizontal) { Button(icon: "list-remove-symbolic") { [unowned self] in look(at: address - by) }.tooltip("Back"); Button(icon: "list-add-symbolic") { [unowned self] in look(at: address + by) }.tooltip("On") }.linked())
        }
        pages.object.onChange("selected") { [unowned self] in
            let n = pages.selected < 1 ? nil : pages.selected - 1
            if info.page != nil, n != self.page { self.page = n; changed() }
        }
        its.onClicked { [unowned self] in look(at: info.patterns & ~0x7FF) }
        right.add(page([named.box, pageLine, ChipsWindow.layers(), note("The whole of it, as it’s kept, without the scrolling. A program can have more pages than it’s showing, and draw on one while you look at another.")]), name: "Pages")
        right.add(page([start.box, step("2K", 0x800), step("A row", 256), its, Button("The Sprites’") { [unowned self] in look(at: info.spritePatterns & ~0x7FF) },
                        note("What characters and sprites are made of, eight dots by eight. There’s only on and off here: the colours are kept somewhere else.")]), name: "Shapes")
        let s = { [unowned self] (n: Int) in info.sprites.indices.contains(n) ? info.sprites[n] : Sprite(id: 0, x: 0, y: 0, width: 0, height: 0, address: 0, palette: 0, visible: false) }
        sprites.column("", width: 34) { "\(s($0).id)" }
        sprites.column("Where", width: 80) { "\(s($0).x), \(s($0).y)" + (s($0).visible ? "" : " –") }
        sprites.column("Size", width: 64) { "\(s($0).width)×\(s($0).height)" }
        sprites.column("At", width: 70, monospace: true) { String(format: "$%05X", s($0).address) }
        sprites.column("", expand: true) { "colour \(s($0).palette)" }
        sprites.onSelectionChanged { [unowned self] in if let n = $0.first { selected = n; picture.area.queueDraw() } }
        right.add(ScrolledWindow(sprites), name: "Sprites")
        GObjectRef(picker).onChange("rgba") { [unowned self] in
            guard !settingColour, let c = gtk_color_dialog_button_get_rgba(cast(picker))?.pointee else { return }
            let v = [c.blue, c.red, c.green].enumerated().reduce(0) { $0 | Int(($1.element * 7).rounded()) << ($1.offset * 4) }
            m.debugger.run("poke", ["space": "palette", "address": chosen * 2, "value": v, "size": 2])
        }
        right.add(page([one, colourFacts.box, Widget(cast(picker) as WidgetPointer).tooltip("Change it"), colourNote]), name: "Colours")
    }
}
