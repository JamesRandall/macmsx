import MsxKit
import SwiftUI

/// Video memory as it is now: whole pages of it, the shapes that characters
/// and sprites are made of, the sprites, and the colours.
struct VideoView: View {
    enum Tab: String, CaseIterable, Identifiable { case maps = "Pages", tiles = "Shapes", sprites = "Sprites", colours = "Colours"; var id: Self { self } }
    struct Drawn: Sendable { var image: CGImage?, width = 0, height = 0 }
    struct Sprite: Identifiable, Sendable { var id: Int, x: Int, y: Int, width: Int, height: Int, address: Int, palette: Int, visible: Bool }
    struct Info: Sendable { var ready = false, mode = "", page: Int?, pages = 1, names = 0, patterns = 0, spritePatterns = 0, size = 0x4000, big = false, old = true, sprites: [Sprite] = [], colours: [Int] = [], raw: [Int] = [] }
    @State private var machine = Machine.shared
    @State private var tab: Tab
    @State private var drawn = Drawn()
    @State private var info = Info()
    @State private var address = 0
    @State private var page: Int?
    @State private var zoom = 2.0
    @State private var selected: Int?
    @State private var chosen = 0
    @State private var at: CGPoint?
    /// The machine it last showed.
    @MainActor private(set) static weak var answered: EmulatorHost?
    init(tab: Tab = .maps) { _tab = State(initialValue: tab) }

    private var what: (String, [String: any Sendable]) {
        switch tab {
        case .maps: ("map", page.map { ["page": $0] } ?? [:])
        case .tiles: ("tiles", ["address": address, "columns": 32, "rows": 32])
        case .sprites: ("sprites", [:])
        case .colours: ("palette", [:])
        }
    }

    var body: some View {
        HSplitView {
            Group { if tab == .colours { colours } else { picture } }
                .frame(minWidth: 460, maxWidth: .infinity, minHeight: 420, maxHeight: .infinity).background(Color(white: 0.12))
            side.frame(minWidth: 290, idealWidth: 310, maxWidth: 380)
        }
        .navigationTitle("Video Memory")
        .navigationSubtitle(subtitle)
        .toolbar {
            ToolbarItem(placement: .principal) { Picker("Show", selection: $tab) { ForEach(Tab.allCases) { Text($0.rawValue).tag($0) } }.pickerStyle(.segmented) }
            ToolbarItem { Picker("Zoom", selection: $zoom) { ForEach([0.5, 1, 2, 3, 4], id: \.self) { Text("\($0.formatted())×").tag($0) } } }
            ToolbarItem { Button { copy() } label: { Label("Copy", systemImage: "doc.on.doc") }.help("Copy the picture") }
        }
        .onChange(of: machine.timesOn) { (drawn, info, selected, address, page) = (Drawn(), Info(), nil, 0, nil) }
        .task(id: "\(machine.timesOn) \(tab) \(address) \(page ?? -1)") {
            while !Task.isCancelled {
                let (w, a) = what
                let h = machine.host
                if let r = try? await h?.answer({ s in (Self.draw(s, w, a), Self.look(s)) }) {
                    if Task.isCancelled { return }
                    Self.answered = h
                    (drawn, info) = r
                }
                try? await Task.sleep(for: .milliseconds(machine.paused ? 300 : 100))
            }
        }
        .overlay { if !machine.isOn { ContentUnavailableView("The MSX’s off", systemImage: "power") } }
    }

    nonisolated private static func draw(_ s: Msx, _ what: String, _ a: [String: any Sendable]) -> Drawn {
        guard let p = s.picture(of: what, a) else { return Drawn() }
        return Drawn(image: CGImage.pixels(p.pixels, width: p.width, height: p.height, alpha: true), width: p.width, height: p.height)
    }
    nonisolated private static func look(_ s: Msx) -> Info {
        let c = s.object("hardware")["chip"] as? JSON ?? [:], n = { (k: String) in c[k] as? Int ?? 0 }
        var i = Info(ready: true, mode: c["mode"] as? String ?? "", page: c["page"] as? Int, names: n("names"), patterns: n("patterns"), spritePatterns: n("spritePatterns"), size: s.object("memories")["vram"] as? Int ?? 0x4000, big: (c["spriteSize"] as? [Int])?.first == 16, old: c["name"] as? String == "TMS9918A")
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

    private var subtitle: String {
        guard machine.isOn else { return "" }
        guard let p = at, tab != .colours else { return info.mode }
        let (x, y) = (Int(p.x), Int(p.y))
        switch tab {
        case .tiles:
            return String(format: "$%05X", address + (y / 8 * 32 + x / 8) * 8)
        case .maps: return info.page == nil ? "Character \(x / 8), \(y / 8)" : "\(x), \(y)"
        case .sprites: return "Sprite \(y / 16 * 16 + x / 16)"
        default: return "\(x), \(y)"
        }
    }

    /// Pages come with half dots, for the modes that have them.
    private var across: Double { tab == .maps ? 0.5 : 1 }
    private var picture: some View {
        ScrollView([.horizontal, .vertical]) {
            ZStack(alignment: .topLeading) {
                if let i = drawn.image { Image(decorative: i, scale: 1).resizable().interpolation(.none).frame(width: Double(drawn.width) * across * zoom, height: Double(drawn.height) * zoom) }
                if tab == .sprites, let n = selected {
                    let (w, h) = (Double(drawn.width) / 16 * zoom, Double(drawn.height) / 2 * zoom)
                    Rectangle().strokeBorder(.tint, lineWidth: 2).frame(width: w, height: h).offset(x: Double(n % 16) * w, y: Double(n / 16) * h)
                }
            }
            .background(Color(white: 0.2))
            .contentShape(Rectangle())
            .onContinuousHover { if case .active(let p) = $0 { at = CGPoint(x: p.x / zoom, y: p.y / zoom) } else { at = nil } }
            .onTapGesture { p in
                if tab == .sprites, drawn.width > 0 { selected = min(31, Int(p.y / zoom) / 16 * 16 + Int(p.x / zoom) / 16) }
            }
            .clipped()
            .padding(16)
        }.defaultScrollAnchor(.topLeading)
    }

    private var colours: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 6), count: 8), spacing: 6) {
            ForEach(Array(info.colours.enumerated()), id: \.offset) { n, c in
                RoundedRectangle(cornerRadius: 3).fill(colour(c)).aspectRatio(1, contentMode: .fit)
                    .overlay { if n == chosen { RoundedRectangle(cornerRadius: 3).strokeBorder(.white, lineWidth: 2.5) } }
                    .onTapGesture { chosen = n }.accessibilityLabel("Colour \(n)")
            }
        }.padding(20)
    }

    @ViewBuilder private var side: some View {
        switch tab {
        case .maps:
            Form {
                Section {
                    LabeledContent("Mode", value: info.mode)
                    LabeledContent("Size", value: "\(drawn.width) × \(drawn.height)")
                    if let shown = info.page {
                        Picker("Page", selection: $page) { Text("What’s showing, \(shown)").tag(Int?.none); ForEach(0..<info.pages, id: \.self) { Text("\($0)").tag(Int?.some($0)) } }
                    } else {
                        LabeledContent("Named from", value: String(format: "$%05X", info.names))
                    }
                }
                Section { LayerSwitches() } footer: { Text("The whole of it, as it’s kept, without the scrolling. A program can have more pages than it’s showing, and draw on one while you look at another.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .tiles:
            Form {
                Section {
                    LabeledContent("From", value: String(format: "$%05X", address))
                    Stepper("2K", value: $address, in: 0...info.size - 0x2000, step: 0x800)
                    Stepper("A row", value: $address, in: 0...info.size - 0x2000, step: 256)
                    if info.page == nil { Button("The Characters’") { address = info.patterns & ~0x7FF } }
                    Button("The Sprites’") { address = min(info.spritePatterns & ~0x7FF, info.size - 0x2000) }
                }
                Section { Text("What characters and sprites are made of, eight dots by eight. There’s only on and off here: the colours are kept somewhere else.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        case .sprites:
            Table(info.sprites, selection: $selected) {
                TableColumn("") { s in Text("\(s.id)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(26)
                TableColumn("Where") { s in Text("\(s.x), \(s.y)").foregroundStyle(s.visible ? .primary : .tertiary) }.width(80)
                TableColumn("Size") { s in Text("\(s.width)×\(s.height)") }.width(42)
                TableColumn("At") { s in Text(String(format: "$%05X", s.address)).monospaced() }.width(52)
                TableColumn("") { s in Text("colour \(s.palette)") }.width(60)
            }.monospacedDigit()
        case .colours:
            Form {
                Section("Colour \(chosen)") {
                    let c = info.colours.indices.contains(chosen) ? info.colours[chosen] : 0, k = info.raw.indices.contains(chosen) ? info.raw[chosen] : 0
                    RoundedRectangle(cornerRadius: 8).fill(colour(c)).frame(height: 70)
                    LabeledContent("Red, green, blue", value: info.old ? "fixed" : "\(k >> 4 & 7), \(k >> 8 & 7), \(k & 7)")
                    if !info.old {
                        LabeledContent("As it’s kept", value: String(format: "$%03X", k))
                        ColorPicker("Change it", selection: Binding(get: { colour(c) }, set: { change($0) }), supportsOpacity: false)
                    }
                }
                Section { Text(info.old ? "The TMS9918A’s fifteen colours, and clear. They’re always these." : "One of the palette’s sixteen, each from 512. Screens 8 and up have colours of their own, that don’t come from here.").foregroundStyle(.secondary) }
            }.formStyle(.grouped)
        }
    }

    private func change(_ c: Color) {
        guard let n = NSColor(c).usingColorSpace(.sRGB) else { return }
        let v = [n.blueComponent, n.redComponent, n.greenComponent].enumerated().reduce(0) { $0 | Int(($1.element * 7).rounded()) << ($1.offset * 4) }
        machine.debugger.run("poke", ["space": "palette", "address": chosen * 2, "value": v, "size": 2])
    }
    private func copy() {
        guard let i = drawn.image else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: i, size: .zero)])
    }
}

func colour(_ rgb: Int) -> Color { Color(red: Double(rgb >> 16 & 255) / 255, green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255) }
