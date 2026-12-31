import MsxKit
import CGtk
import Foundation

/// Everything inside: the picture and what changes on its way down, the
/// sound, and what's in each slot.
@MainActor
enum ChipsWindow {
    enum Tab: String, CaseIterable { case raster = "Raster", sound = "Sound", slots = "Slots", everything = "The Rest" }
    private static var m: Machine { .shared }
    private static var d: DebuggerModel { m.debugger }

    static func make() -> Window { make(.raster) }
    static func make(_ tab: Tab) -> Window {
        let tabs = Tabs([(Tab.raster.rawValue, RasterView().widget), (Tab.sound.rawValue, sound()), (Tab.slots.rawValue, slots()), (Tab.everything.rawValue, everything())], selected: Tab.allCases.firstIndex(of: tab)!)
        let title = WindowTitle("Hardware")
        let w = toolWindow("Hardware", 1040, 700, header: HeaderBar(title: title).start(tabs.group), tabs.stack)
        w.minimumSize(width: 820, height: 480)
        w.track { title.subtitle = m.isOn ? m.paused ? "Paused" : "Running" : "The MSX’s off"; tabs.stack.isEnabled = m.isOn }
        d.watchers += 1
        d.wantsHardware += 1
        d.refresh()
        w.onDestroy { d.watchers -= 1; d.wantsHardware -= 1 }
        return w
    }

    /// The hardware, whenever there's more of it.
    private static func follow(_ w: Widget, _ show: @escaping @MainActor (JSON) -> Void) { w.track { _ = d.hardwareNumber; show(d.hardware) } }
    private static func page(_ w: Widget) -> Widget { ScrolledWindow(w.margin(20)) }

    /// The debugger's, at its side.
    static func little() -> Widget {
        let a = FactsView(), b = FactsView()
        let box = Box(.vertical, spacing: 16) {
            Button("All the Hardware…").action("app.chips").align(horizontal: GTK_ALIGN_START)
            a.box
            Box(.vertical, spacing: 5) { Label("Sound", style: "heading").xalign(0); voices(compact: true) }
            b.box
        }
        follow(box) { a.show(picture($0)); b.show(interrupts($0)) }
        box.onMap { d.wantsHardware += 1; d.refresh() }
        box.onUnmap { d.wantsHardware -= 1 }
        return ScrolledWindow(box.margin(14), horizontal: GTK_POLICY_NEVER)
    }
    private static func everything() -> Widget {
        let all = [FactsView(), FactsView(), FactsView()], b = Box(.horizontal, spacing: 40) { all.map { $0.box.align(vertical: GTK_ALIGN_START) } }.homogeneous()
        follow(b) { all[0].show(picture($0)); all[1].show(registers($0)); all[2].show(interrupts($0) + rest($0)) }
        return page(b)
    }

    // MARK: Facts

    static func part(_ h: JSON, _ k: String) -> JSON { h[k] as? JSON ?? [:] }
    static func names(_ v: Any?) -> String { let l = v as? [String] ?? []; return l.isEmpty ? "none" : l.joined(separator: ", ") }
    static func yes(_ v: Any?) -> Bool { v as? Bool ?? false }
    static func picture(_ h: JSON) -> [Facts?] {
        let p = part(h, "picture"), c = part(h, "chip"), s = part(c, "status"), o = part(c, "port"), k = part(c, "command")
        let pair = { (v: Any?, by: String) in (v as? [Int] ?? []).map(String.init).joined(separator: by) }, at = { (k: String) in (c[k] as? Int).map { String(format: "$%05X", $0) } ?? "none" }
        let mode = c["spriteMode"] as? Int ?? 0, page = c["page"] as? Int
        return [Facts("The Picture", [("Line, dot", "\(p["line"] ?? 0) of \(p["lines"] ?? 0), \(p["dot"] ?? 0)"), ("Frame", "\(p["frame"] ?? 0)"), ("Pictures a second", (p["refresh"] as? Double ?? 0).formatted(.number.precision(.fractionLength(2))))]),
                Facts(c["name"] as? String ?? "The Video Chip", [
                    ("Mode", "\(c["mode"] as? String ?? ""), or \(c["kind"] as? String ?? "")"),
                    ("Size", "\(c["across"] ?? 0) × \(c["lines"] ?? 0)\(yes(c["interlaced"]) ? ", interlaced" : "")"),
                    ("Showing", yes(c["on"]) ? "yes" : "nothing"),
                    page.map { ("Page", "\($0)") },
                    page == nil ? ("Names from", at("names")) : nil, page == nil ? ("Their patterns from", at("patterns")) : nil, page == nil ? ("Their colours from", at("colours")) : nil,
                    ("Sprites", mode > 0 ? "mode \(mode), \(pair(c["spriteSize"], " × "))\(yes(c["spritesDoubled"]) ? ", doubled" : "")" : "none"),
                    mode > 0 ? ("From, and patterns from", "\(at("sprites")), \(at("spritePatterns"))") : nil,
                    ("Scrolled, and moved", "\(pair(c["scroll"], ", ")); \(pair(c["moved"], ", "))"),
                    yes(c["yjk"]) ? ("Colours are", yes(c["yjkWithPalette"]) ? "YJK, and the palette" : "YJK") : nil,
                    ("It’s seen", names([("frame", "the end of the picture"), ("overflow", "too many sprites"), ("collision", "a collision")].filter { yes(s[$0.0]) }.map(\.1))),
                    ("The port’s at", String(format: "$%05X", o["address"] as? Int ?? 0))]),
                k.isEmpty ? nil : Facts("Its Commands", [(yes(k["running"]) ? "Doing" : "The last", k["name"] as? String ?? ""), ("From, to", "\(pair(k["from"], ", ")) → \(pair(k["to"], ", "))"), ("Size", pair(k["size"], " × "))])]
    }
    /// Every register, as it was last written.
    static func registers(_ h: JSON) -> [Facts?] {
        [Facts("Its Registers", (part(h, "chip")["registers"] as? [JSON] ?? []).map { r in ("\(r["register"] as? Int ?? 0)  \(r["name"] as? String ?? "")", String(format: "$%02X", r["value"] as? Int ?? 0)) })]
    }
    static func interrupts(_ h: JSON) -> [Facts?] {
        let i = part(h, "interrupts")
        return [Facts("Interrupts", [("The processor", "\(yes(i["on"]) ? "listening" : "not listening"), mode \(i["mode"] ?? 0)")]
                      + (i["list"] as? [JSON] ?? []).map { i in (i["what"] as? String ?? "", "\(yes(i["enabled"]) ? "on" : "off")\(yes(i["asking"]) ? ", waiting" : "")") }),
                Facts("The Ports", (h["pads"] as? [JSON] ?? []).enumerated().map { n, p in ("\(n + 1), \(["joystick": "a joystick", "mouse": "a mouse"][p["kind"] as? String ?? ""] ?? "nothing")", names(p["buttons"])) })]
    }
    /// The clock, the discs' controller, and what the 8255 works.
    static func rest(_ h: JSON) -> [Facts?] {
        let p = part(h, "ppi")
        return [Facts("The Rest", [("The keyboard’s asked for row", "\(p["row"] ?? 0)"), ("CAPS", yes(p["caps"]) ? "lit" : "out"), ("The tape’s motor", yes(p["motor"]) ? "on" : "off"), (part(h, "clock")["time"] as? String).map { ("The clock", $0) }]),
                Facts("Discs", [("Controller", h["controller"] as? String ?? "none"), ("Doing", h["controllerDoing"] as? String ?? "")]
                      + (h["drives"] as? [JSON] ?? []).map { d in ("Drive \(d["name"] as? String ?? "")", !yes(d["disc"]) ? "empty" : "track \(d["track"] ?? 0)\(yes(d["motor"]) ? ", turning" : "")") })]
    }

    // MARK: Switches

    static let layerNames = ["Background", "Sprites"]
    /// The background and the sprites, to take away and put back.
    static func layers() -> Widget {
        Box(.vertical, spacing: 5) {
            Label("Layers", style: "heading").xalign(0)
            Box(.horizontal, spacing: 5) {
                for (i, n) in layerNames.enumerated() {
                    let l = Label(n, style: "caption-heading"), b = Button(child: l) { m.hide(layers: m.hiddenLayers ^ 1 << i) }
                    b.track { let off = m.hiddenLayers >> i & 1 == 1; l.setStyle("off", off); b.tooltip(off ? "Draw \(n) again" : "Don’t draw \(n)") }
                }
            }
        }
    }

    /// Every voice there is, to look at and to silence.
    static func voices(compact: Bool) -> Widget {
        let row = Box(.horizontal, spacing: compact ? 1 : 4).homogeneous()
        var bars: [(area: DrawingArea, label: Label, button: Button)] = [], levels: [(level: Double, muted: Bool, voice: Int)] = [], names: [String] = []
        follow(row) { h in
            let l = part(h, "sound")["voices"] as? [JSON] ?? [], new = l.map { $0["name"] as? String ?? "" }
            levels = l.map { v in (min(1, max(0, Double(v["level"] as? Int ?? 0) / 1023)), yes(v["muted"]), v["voice"] as? Int ?? 0) }
            if new != names {
                names = new
                row.removeAll()
                bars = new.enumerated().map { i, name in
                    let n = levels[i].voice
                    let area = DrawingArea(width: compact ? 8 : 30, height: compact ? 40 : 120) { c, w, h in
                        guard levels.indices.contains(i) else { return }
                        c.color(0.5, 0.5, 0.5, 0.2); c.roundedRectangle(0, 0, w, h, radius: 4); c.fill()
                        let up = h * levels[i].level
                        if up > 0 { c.paint(levels[i].muted || n > 21 ? Paint(0.5, 0.5, 0.5) : n < 3 ? Look.cyan : n < 8 ? Look.coral : Look.gold); c.roundedRectangle(0, h - up, w, up, radius: min(4, up / 2)); c.fill() }
                    }
                    let short = String(name.last.map { $0.isNumber || n < 3 ? $0 : name.first! } ?? " ")
                    let label = Label(compact ? short : name, style: "caption-heading")
                    let b = Button(child: Box(.vertical, spacing: 3) { area; label }) { m.mute(voices: levels.reduce(0) { $0 | ($1.muted ? 1 << $1.voice : 0) } ^ 1 << n) }.style("flat", "voice").tooltip(name)
                    row.append(b)
                    return (area, label, b)
                }
            }
            for (i, b) in bars.enumerated() { b.area.queueDraw(); b.label.setStyle("off", levels[i].muted); b.button.accessibleLabel(names[i] + (levels[i].muted ? ", silenced" : "")) }
        }
        return Box(.vertical, spacing: 6) { Label(compact ? "Click a voice to silence it." : "The PSG’s three, with the noise they share; a Konami cartridge’s five; MSX-MUSIC’s nine, or six and five drums; and the clicks and the tape. Click one to silence it.", style: "caption", "dim-label").xalign(0).wrap(); row }
    }

    // MARK: Sound, and the slots

    private static func sound() -> Widget {
        let table = WordTable(), all = FactsView()
        let b = Box(.vertical, spacing: 18) {
            voices(compact: false)
            Box(.horizontal, spacing: 40) { table.grid.align(vertical: GTK_ALIGN_START); all.box.size(width: 260).align(vertical: GTK_ALIGN_START) }
        }
        follow(b) { h in
            let s = part(h, "sound"), what = ["square": "a square wave", "noise": "noise", "both": "a square wave and noise", "wave": "its own wave", "drum": "a drum"]
            table.show([["Voice", "Now", "Playing", "Pitch", "Level"]] + (s["voices"] as? [JSON] ?? []).map { v in
                let kind = v["kind"] as? String ?? "", on = v["phase"] as? String == "on", hz = v["hz"] as? Double ?? 0
                return [v["name"] as? String ?? "", on ? "on" : "off", (what[kind] ?? kind) + (yes(v["envelope"]) ? ", shaped" : ""), hz > 0 && on ? "\(Int(hz)) Hz" : "", "\(((v["level"] as? Double ?? 0) / 10.23).formatted(.number.precision(.fractionLength(0))))%"]
            })
            all.show([Facts("All Together", [("SCC", yes(s["scc"]) ? "plugged in" : "not there"), ("MSX-MUSIC", yes(s["fm"]) ? yes(s["drums"]) ? "there, with drums" : "there" : "not there"),
                                             ("The PSG’s registers", (s["psg"] as? [Int] ?? []).map { String(format: "%02X", $0) }.joined(separator: " "))])])
        }
        return page(b)
    }

    /// Which slot each part of what the processor sees is from, and what's plugged in.
    private static func slots() -> Widget {
        struct Bank: Equatable { var from: Int, size: Int, slot: String, what: String, text: String }
        var banks: [Bank] = []
        let seen = Box(.vertical, spacing: 8), facts = FactsView()
        let b = Box(.horizontal, spacing: 40) {
            Box(.vertical, spacing: 8) { Label("What the Processor Sees", style: "heading").xalign(0); seen }.size(width: 460)
            facts.box.size(width: 300)
        }
        follow(b) { h in
            let m = part(h, "slots"), new = (m["banks"] as? [JSON] ?? []).map { Bank(from: $0["from"] as? Int ?? 0, size: $0["size"] as? Int ?? 0x2000, slot: $0["slot"] as? String ?? "", what: $0["what"] as? String ?? "", text: $0["text"] as? String ?? "") }
            if new != banks {
                banks = new
                seen.removeAll()
                for b in new {
                    seen.append(Box(.horizontal, spacing: 10) {
                        Label(String(format: "$%04X–%04X", b.from, b.from + b.size - 1), style: "mono", "dim-label")
                        Label("slot \(b.slot)", style: "dim-label").xalign(0).expand(horizontal: true)
                        Label(b.what)
                        Label(b.text, style: "mono", "heading")
                    }.style("bank", b.what.contains("artridge") ? "cartridge" : b.what.contains("emory") ? "memory" : "rom-bank"))
                }
            }
            facts.show((h["cartridges"] as? [Any] ?? []).enumerated().map { n, c in
                guard let c = c as? JSON else { return Facts("Slot \(n + 1)", [("Empty", "")]) }
                return Facts("Slot \(n + 1)", [("Cartridge", c["name"] as? String ?? ""), ("Mapper", c["type"] as? String ?? ""), ("Size", "\((c["size"] as? Int ?? 0) / 1024)K"),
                                              (c["banks"] as? [Int]).flatMap { $0.isEmpty ? nil : ("Its registers", $0.map { String(format: "%02X", $0) }.joined(separator: " ")) }])
            } + [Facts("Registers", [("Port $A8", String(format: "$%02X", m["primary"] as? Int ?? 0)), yes(m["expanded"]) ? ("$FFFF, in slot 3", String(format: "$%02X", m["secondary"] as? Int ?? 0)) : nil,
                                      ("The memory mapper", (m["mapper"] as? [Int] ?? []).map(String.init).joined(separator: ", "))])])
        }
        return page(b)
    }
}

/// What a write to the picture's chip changes.
private enum WriteKind: String, CaseIterable {
    case colour = "Colours", scroll = "Scrolling", mode = "Modes and tables", command = "Commands", memory = "Memory", other = "The rest"
    init(_ r: Int) {
        self = switch r {
        case 0x41, 7, 12, 16: .colour
        case 18, 23, 26, 27: .scroll
        case 0...6, 8...11, 25: .mode
        case 32...46: .command
        case 0x40: .memory
        default: .other
        }
    }
    var paint: Paint { switch self { case .colour: Paint(1, 0.85, 0.1); case .scroll: Ink.cyan; case .mode: Paint(0.3, 0.85, 0.4); case .command: Ink.pink; case .memory: Paint(1, 0.6, 0.1); case .other: Paint(1, 1, 1) } }
}

/// The last frame, with a dot wherever a register was written.
@MainActor
private final class RasterView {
    struct Write: Equatable, Sendable { var line: Int, dot: Int, x: Int, y: Int, register: Int, name: String, value: Int }
    struct Shot: Sendable { var image: CGImage?, width: Int, lines: Int, writes: [Write], total: Int }
    private var writes: [Write] = [], width = 568, lines = 240, selected: Int?, strength = 1.0
    private let picture = DotView(), table = Table(), total = Label("", style: "caption", "dim-label").xalign(0).wrap()
    private(set) var widget: Widget!

    init() {
        picture.area.expand()
        picture.over = { [unowned self] c, x, y in
            guard let i = picture.image else { return }
            let (across, down) = (Double(i.width) * x, Double(i.height) * y)
            for (i, w) in writes.enumerated() where (0..<lines).contains(w.y) {
                // (Those at the sides are between the lines.)
                c.paint(WriteKind(w.register).paint, strength)
                c.circle(min(max(0, Double(w.x) * across / Double(max(1, width))), across), (Double(w.y) + 0.5) * down / Double(lines), radius: i == selected ? 6 : 2.5)
                c.fill()
            }
        }
        let key = WrapBox(spacing: 12)
        for k in WriteKind.allCases {
            key.append(Box(.horizontal, spacing: 5) { DrawingArea(width: 9, height: 9) { c, _, _ in c.color(0, 0, 0, 0.4); c.circle(4.5, 4.5, radius: 4.5); c.fill(); c.paint(k.paint); c.circle(4.5, 4.5, radius: 3.7); c.fill() }.align(vertical: GTK_ALIGN_CENTER); Label(k.rawValue, style: "caption") })
        }
        let dots = Scale(value: 1, range: 0...1, step: 0.05) { [unowned self] in strength = $0; picture.area.queueDraw() }.drawValue(false).size(width: 130).tooltip("Dots")
        table.column("Line, dot", width: 90) { [unowned self] in "\(writes[$0].line), \(writes[$0].dot)" }
        table.column("Register", expand: true) { [unowned self] in writes[$0].name }
        table.column("Value", width: 60, monospace: true) { [unowned self] in String(format: "$%02X", writes[$0].value) }
        table.onSelectionChanged { [unowned self] in selected = $0.first; picture.area.queueDraw() }
        let left = Box(.vertical) { picture.area.style("screen"); Box(.horizontal, spacing: 12) { key.expand(horizontal: true); dots }.margin(10) }
        let right = Box(.vertical) { Box(.vertical, spacing: 10) { ChipsWindow.layers(); total }.margin(12); ScrolledWindow(table).expand() }.size(width: 310)
        widget = Paned(.horizontal, start: left, end: right, position: 670).resizes(start: true, end: false).keep(self)
        poll(widget, { 200 }, { { s in
            let l = s.object("picture_log", ["max": 3000]), p = s.picture()
            let w = (l["changes"] as? [JSON] ?? []).map { w in Write(line: w["line"] as? Int ?? 0, dot: w["dot"] as? Int ?? 0, x: w["x"] as? Int ?? 0, y: w["y"] as? Int ?? 0, register: w["register"] as? Int ?? 0, name: w["name"] as? String ?? "", value: w["value"] as? Int ?? 0) }
            return Shot(image: p.image, width: p.width, lines: p.lines, writes: w, total: l["total"] as? Int ?? w.count)
        } }) { [unowned self] (s: Shot) in
            total.text = "\(s.total) writes to the video chip last frame"
            (width, lines) = (s.width, s.lines)
            if let i = s.image { let shape = Picture.aspect * Double(i.height) / Double(i.width); if picture.shape != shape { picture.shape = shape } }
            if s.writes != writes { writes = s.writes; table.reload(count: writes.count) }
            picture.show(s.image)
        }
        widget.onUnmap { Machine.shared.host?.send { _ = try? $0.command("options", ["logPicture": false]) } }
    }
}
