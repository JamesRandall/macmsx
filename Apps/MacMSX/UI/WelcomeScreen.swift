import MsxKit
import SwiftUI

/// The first thing MacMSX shows (unless Settings says otherwise): its
/// three parts, the MSX, the Game Library and the debugger, and things
/// worth trying. (After MacMSX’s sisters’.)
struct WelcomeScreen: View {
    static let title = "Welcome to MacMSX"
    @AppStorage(LaunchScreen.key, store: AppSettings.store) private var launch = LaunchScreen.preference
    @State private var library = GameLibrary.shared
    @State private var unseen = WhatsNew.unseen

    var body: some View {
        VStack(alignment: .leading, spacing: 26) {
            hero
            HStack(alignment: .top, spacing: 18) { consoleCard; gamesCard; debugCard }
                .fixedSize(horizontal: false, vertical: true)
            explore
            footer
        }
        .padding(.horizontal, 36).padding(.top, 30).padding(.bottom, 22)
        .frame(width: 1060)
        .background(HomeBackground())
        .preferredColorScheme(.dark)
        .dropDestination(for: URL.self) { urls, _ in
            guard let u = urls.first(where: Machine.canOpen) else { return false }
            go { Machine.shared.open(u) }
            return true
        }
    }

    private func go(_ action: () -> Void) {
        action()
        Windows.dismiss?(id: Windows.ID.welcome.rawValue)
    }

    // MARK: Hero

    private var hero: some View {
        HStack(alignment: .center, spacing: 32) {
            VStack(alignment: .leading, spacing: 12) {
                Text("Welcome to").font(.title2.weight(.medium)).foregroundStyle(.secondary)
                Text("MacMSX")
                    .font(.system(size: 64, weight: .heavy, design: .rounded))
                    .foregroundStyle(LinearGradient(colors: [.white, Color(white: 0.78)], startPoint: .top, endPoint: .bottom))
                Text("The home computer that a dozen makers agreed on, on your Mac. Plug in a cartridge, write some BASIC, or take the whole machine apart while it runs.")
                    .font(.title3).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: 470, alignment: .leading)
                KeyStripe().padding(.top, 4)
            }
            Spacer(minLength: 0)
            LiveScreen().frame(width: 352, height: 300)
        }
    }

    // MARK: The three parts

    private var consoleCard: some View {
        WelcomeCard(colour: Theme.cyan, symbol: "keyboard", title: "The MSX",
                    blurb: "An MSX1, MSX2 or MSX2+, with cartridges, discs, tapes, and every sound chip that mattered. Everything loads in seconds. Rewind when it goes wrong.") {
            CaseArt()
        } actions: {
            if let g = library.recent.first {
                Button { go { Machine.shared.open(g.url) } } label: {
                    Label("Play \(g.title)", systemImage: "play.fill").lineLimit(1).frame(maxWidth: .infinity)
                }
                .buttonStyle(.bordered).controlSize(.large)
                .help("The last thing you played, from the start")
            }
            Button { let m = Machine.shared; m.openFile(); if m.isOn { go {} } } label: { Label("Open a Cartridge or Disc…", systemImage: "opticaldisc").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
                .help("ROM, MX1, MX2, DSK, CAS, TSX or WAV, or a program: BAS, BIN or ASM")
            Button { go { Windows.open(.console) } } label: { Label("Switch On", systemImage: "power").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.cyan.mix(with: .black, by: 0.35)).controlSize(.large)
                .help("Straight to BASIC")
        }
    }

    private var gamesCard: some View {
        WelcomeCard(colour: Theme.coral, symbol: "books.vertical", title: "Game Library",
                    blurb: "Drag in your cartridges, discs and tapes, or a whole folder of them, and they’re sorted, named and ready. With new programs to try, and a Top 25 to look out in the loft.") {
            CoverFan()
        } actions: {
            Button { go { Windows.open(.library) } } label: { Label("Browse Games", systemImage: "gamecontroller").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.coral.mix(with: .black, by: 0.2)).controlSize(.large)
        }
    }

    private var debugCard: some View {
        WelcomeCard(colour: Theme.gold, symbol: "ladybug", title: "The Debugger",
                    blurb: "Step forwards, or backwards, through Z80 or BASIC. Watch memory, find the sprites in it, silence a voice, patch code as it runs, and see what’s eating the frame.") {
            CodeArt()
        } actions: {
            Button { go { Windows.open(.console); Windows.open(.basic) } } label: { Label("Edit BASIC", systemImage: "text.alignleft").frame(maxWidth: .infinity) }
                .buttonStyle(.bordered).controlSize(.large)
            Button { go { Windows.open(.console); Windows.open(.debugger) } } label: { Label("Open the Debugger", systemImage: "hammer").frame(maxWidth: .infinity) }
                .buttonStyle(.borderedProminent).tint(Theme.gold.mix(with: .black, by: 0.35)).controlSize(.large)
        }
    }

    // MARK: Explore

    private var explore: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Things to Try").font(.headline).foregroundStyle(.secondary)
            HStack(spacing: 12) {
                ExploreTile(symbol: "brain", colour: .purple, title: "Let an AI drive", detail: "Connect an agent with MCP") { Windows.open(.agentSetup) }
                ExploreTile(symbol: "sparkles.tv", colour: Theme.gold, title: "Night Ferry", detail: "What an MSX2 can do") { if let u = Included.all[0].url { go { Machine.shared.open(u) } } }
                ExploreTile(symbol: "memorychip", colour: Theme.cyan, title: "Your own MSX’s ROMs", detail: "Free ones are built in") { Windows.open(.roms) }
                ExploreTile(symbol: "gift", colour: Theme.coral, title: "What’s new in \(WhatsNew.version)", detail: "Everything in this version", badge: unseen ? "New" : nil) {
                    unseen = false
                    Windows.open(.whatsNew)
                }
            }
        }
    }

    private var footer: some View {
        HStack(spacing: 10) {
            Text("When MacMSX opens, show").foregroundStyle(.secondary)
            Picker("When MacMSX opens, show", selection: $launch) { ForEach(LaunchScreen.allCases) { Text($0.title).tag($0) } }.labelsHidden().fixedSize()
            Spacer()
            Text("Window ▸ Welcome to MacMSX brings this back.").font(.callout).foregroundStyle(.tertiary)
        }
    }
}

// MARK: - Pieces

private struct WelcomeCard<Art: View, Actions: View>: View {
    let colour: Color
    let symbol: String
    var fallback: String?
    let title: String
    let blurb: String
    @ViewBuilder var art: Art
    @ViewBuilder var actions: Actions
    @State private var hovering = false

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            art.frame(height: 132).frame(maxWidth: .infinity).clipShape(RoundedRectangle(cornerRadius: 12))
            HStack(spacing: 8) {
                Image(systemName: NSImage(systemSymbolName: symbol, accessibilityDescription: nil) == nil ? fallback ?? "square" : symbol).foregroundStyle(colour)
                Text(title).font(.title2.weight(.bold))
            }
            Text(blurb).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            VStack(spacing: 8) { actions }
        }
        .padding(16)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background { RoundedRectangle(cornerRadius: 18).fill(.white.opacity(hovering ? 0.085 : 0.055)) }
        .overlay {
            RoundedRectangle(cornerRadius: 18)
                .strokeBorder(LinearGradient(colors: [colour.opacity(hovering ? 0.9 : 0.45), .white.opacity(0.06)], startPoint: .top, endPoint: .bottom), lineWidth: 1.5)
        }
        .shadow(color: colour.opacity(hovering ? 0.35 : 0), radius: 22)
        .scaleEffect(hovering ? 1.012 : 1)
        .animation(.snappy(duration: 0.2), value: hovering)
        .onHover { hovering = $0 }
    }
}

private struct ExploreTile: View {
    let symbol: String, colour: Color, title: String, detail: String
    var badge: String?
    let action: () -> Void
    @State private var hovering = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol).font(.title2).foregroundStyle(colour).frame(width: 30)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.callout.weight(.semibold)).lineLimit(1)
                    Text(detail).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                }
                Spacer(minLength: 0)
                if let badge { Text(badge).font(.caption.weight(.bold)).padding(.horizontal, 7).padding(.vertical, 3).background(colour, in: Capsule()) }
            }
            .padding(12)
            .frame(maxWidth: .infinity)
            .background(.white.opacity(hovering ? 0.09 : 0.05), in: RoundedRectangle(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(colour.opacity(hovering ? 0.7 : 0), lineWidth: 1.5) }
            .contentShape(RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .onHover { hovering = $0 }
        .animation(.snappy(duration: 0.15), value: hovering)
    }
}

private struct HomeBackground: View {
    var body: some View {
        ZStack {
            Theme.coal
            RadialGradient(colors: [Theme.cyan.opacity(0.17), .clear], center: UnitPoint(x: 0.05, y: 0), startRadius: 0, endRadius: 520)
            RadialGradient(colors: [Theme.coral.opacity(0.2), .clear], center: UnitPoint(x: 1, y: 0.15), startRadius: 0, endRadius: 560)
            RadialGradient(colors: [Theme.gold.opacity(0.08), .clear], center: UnitPoint(x: 0.5, y: 1.1), startRadius: 0, endRadius: 600)
        }
        .ignoresSafeArea()
    }
}

/// Some of its keys, in charcoal, with the ones that always stood out in colours of their own.
struct KeyStripe: View {
    var body: some View {
        HStack(spacing: 5) {
            key("ESC", 32, Theme.coral); key("CTRL", 38); key("GRAPH", 44); key("Q", 26); key("W", 26); key("E", 26); key("SELECT", 46); key("RETURN", 58)
            ForEach(["chevron.left", "chevron.up", "chevron.down", "chevron.right"], id: \.self) { n in cap(Image(systemName: n).font(.system(size: 11, weight: .heavy)), 28, Theme.cyan) }
        }.accessibilityHidden(true)
    }
    private func key(_ t: String, _ w: Double, _ c: Color = Theme.key) -> some View { cap(Text(t).font(.system(size: 9, weight: .bold)), w, c) }
    private func cap(_ t: some View, _ w: Double, _ c: Color) -> some View {
        t.foregroundStyle(c == Theme.key ? .white.opacity(0.9) : .black.opacity(0.75)).frame(width: w, height: 26)
            .background(c.gradient, in: RoundedRectangle(cornerRadius: 4))
            .overlay(alignment: .top) { RoundedRectangle(cornerRadius: 4).strokeBorder(.white.opacity(0.18)) }
    }
}

/// A computer all in one with its keyboard, and a cartridge in the top: our own, and nobody's in particular.
private struct CaseArt: View {
    var body: some View {
        ZStack {
            LinearGradient(colors: [Theme.cyan.opacity(0.5), Theme.coal.opacity(0.6)], startPoint: .topLeading, endPoint: .bottomTrailing)
            Canvas { g, size in
                g.translateBy(x: size.width * 0.06, y: size.height * 0.05)
                g.scaleBy(x: 0.88, y: 0.88)
                let w = 284.0, h = 88.0, x = (size.width - w) / 2, y = 33.0
                func box(_ r: CGRect, _ c: Color, _ round: Double = 2) { g.fill(Path(roundedRect: r, cornerRadius: round), with: .color(c)) }
                g.fill(Path(ellipseIn: CGRect(x: x - 6, y: y + h - 8, width: w + 12, height: 20)), with: .color(.black.opacity(0.45)))
                // The cartridge, standing in its slot.
                box(CGRect(x: x + 190, y: 10, width: 66, height: 32), Color(white: 0.1), 3)
                box(CGRect(x: x + 196, y: 14, width: 54, height: 17), Theme.gold, 2)
                box(CGRect(x: x + 196, y: 25, width: 54, height: 3), Theme.coral, 0)
                g.fill(Path(roundedRect: CGRect(x: x, y: y, width: w, height: h), cornerRadius: 8), with: .linearGradient(Gradient(colors: [Color(white: 0.27), Color(white: 0.13)]), startPoint: CGPoint(x: x, y: y), endPoint: CGPoint(x: x, y: y + h)))
                box(CGRect(x: x + 184, y: y + 4, width: 78, height: 4), .black.opacity(0.7), 2)
                for i in 0..<5 { box(CGRect(x: x + 14 + Double(i) * 31, y: y + 14, width: 28, height: 7), Theme.key) }
                for (i, c) in [Theme.coral, Theme.gold, Theme.cyan].enumerated() { box(CGRect(x: x + w - 28 + Double(i) * 6, y: y + 15, width: 4, height: 4), c) }
                box(CGRect(x: x + 10, y: y + 26, width: w - 20, height: 56), .black.opacity(0.45), 4)
                for row in 0..<4 {
                    for k in 0..<15 {
                        let odd = k == 0 && row < 1
                        box(CGRect(x: x + 14 + Double(k) * 12.4 + Double(row) * 2, y: y + 29 + Double(row) * 10.4, width: 11, height: 9), odd ? Theme.coral : Color(white: 0.36))
                    }
                }
                box(CGRect(x: x + 60, y: y + 71, width: 110, height: 8), Color(white: 0.36))
                // The four that move the cursor, in a ring.
                let (cx, cy) = (x + w - 39, y + 54.0)
                for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] { box(CGRect(x: cx + dx * 15 - 8, y: cy + dy * 14 - 6, width: 16, height: 12), Theme.cyan, 3) }
            }
        }.accessibilityHidden(true)
    }
}

/// Some covers, fanned out: the user's own, or the Classics'.
private struct CoverFan: View {
    @State private var library = GameLibrary.shared
    var body: some View {
        ZStack {
            LinearGradient(colors: [Theme.coral.opacity(0.75), Theme.coal.opacity(0.4)], startPoint: .topLeading, endPoint: .bottomTrailing)
            let mine = library.games.filter { library.cover($0) != nil }.prefix(5)
            ForEach(0..<5) { i in
                let place = Double(i) - 2
                Group {
                    if mine.count >= 5 { CoverView(game: mine[i]) } else { DrawnCover(classic: Classic.all[[7, 2, 0, 5, 8][i]]) }
                }
                .frame(width: 80, height: 100)
                .clipShape(RoundedRectangle(cornerRadius: 5))
                .shadow(color: .black.opacity(0.5), radius: 6, y: 3)
                .rotationEffect(.degrees(place * 9), anchor: .bottom)
                .offset(x: place * 42, y: abs(place) * 7 + 6)
                .zIndex(-abs(place))
            }
        }
        .accessibilityHidden(true)
    }
}

/// Code scrolling past a breakpoint.
private struct CodeArt: View {
    static let code = ["wait:   halt", "ld a, (next)", "out ($99), a", "ld a, 128 + 23", "out ($99), a", "ld hl, tune", "call music.play", "ld de, copy", "call vdp.do", "djnz wait", "ret"]
    var body: some View {
        TimelineView(.periodic(from: .now, by: 0.8)) { c in
            let n = Int(c.date.timeIntervalSinceReferenceDate / 0.8)
            ZStack(alignment: .leading) {
                LinearGradient(colors: [Theme.gold.opacity(0.32), Theme.coal.opacity(0.2)], startPoint: .topLeading, endPoint: .bottomTrailing)
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(0..<7) { row in
                        let i = (n + row) % Self.code.count
                        HStack(spacing: 8) {
                            Circle().fill(i == 5 ? Color.red : .clear).frame(width: 8, height: 8)
                            Text(String(format: "%04X", 0x4012 + i * 3)).foregroundStyle(.white.opacity(0.35))
                            Text(Self.code[i]).foregroundStyle(row == 3 ? Color.white : .white.opacity(0.85))
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 12)
                        .background(row == 3 ? Theme.cyan.opacity(0.55) : .clear)
                    }
                }
                .font(.system(size: 11.5, weight: .medium, design: .monospaced))
            }
        }
        .accessibilityHidden(true)
    }
}

/// An MSX2+, really running: the demo that comes with MacMSX, on a television.
struct LiveScreen: View {
    @State private var host: EmulatorHost?

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 50)) { _ in
            if let i = host?.published.picture.image {
                Image(decorative: i, scale: 1).resizable().interpolation(.medium)
            } else { Color.black }
        }
        .overlay {
            Canvas { g, size in
                var y = 0.0
                while y < size.height { g.fill(Path(CGRect(x: 0, y: y, width: size.width, height: 0.7)), with: .color(.black.opacity(0.28))); y += 2 }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(.white.opacity(0.12), lineWidth: 1) }
        .padding(11)
        .background(RoundedRectangle(cornerRadius: 19).fill(LinearGradient(colors: [Theme.key, Theme.coal], startPoint: .top, endPoint: .bottom)).shadow(color: .black.opacity(0.6), radius: 18, y: 8))
        .shadow(color: Theme.cyan.opacity(0.3), radius: 30)
        .accessibilityElement()
        .accessibilityLabel("An MSX running a demo of a ferry crossing by moonlight")
        .onAppear {
            guard host == nil, let u = Included.all[0].url, let c = try? AppSettings.makeMsx() else { return }
            _ = try? c.command("options", ["rewind": false])
            _ = try? c.command("open", ["path": u.path])
            let h = EmulatorHost(msx: c, sound: false)
            // (Past the BIOS's own beginning, so that there's something to see.)
            h.send { s in let end = s.now + UInt64(5 * s.hz); while s.now < end { _ = s.run(clocks: end - s.now) } }
            host = h
        }
        .onDisappear { host?.shutDown(); host = nil }
    }
}

/// What MacMSX shows when it opens.
enum LaunchScreen: String, CaseIterable, Identifiable {
    case welcome, console, library
    var id: String { rawValue }
    static let key = "launchScreen"
    var title: String {
        switch self {
        case .welcome: "The Welcome Screen"
        case .console: "The MSX"
        case .library: "The Game Library"
        }
    }
    static var preference: LaunchScreen { AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome }
    nonisolated static let atLaunch: LaunchScreen = AppSettings.store.string(forKey: key).flatMap(LaunchScreen.init) ?? .welcome
}

/// With the welcome screen as the opening screen, MacMSX's a place to
/// come back to: closing the last other window brings it back, and closing
/// that quits.
@MainActor
enum WelcomeReturn {
    static func start() {
        NotificationCenter.default.addObserver(forName: NSWindow.willCloseNotification, object: nil, queue: .main) { note in
            let title = (note.object as? NSWindow)?.title
            MainActor.assumeIsolated {
                guard LaunchScreen.preference == .welcome, !AppSettings.isSelfTest else { return }
                Task { @MainActor in
                    try? await Task.sleep(for: .milliseconds(400))
                    guard !NSApp.windows.contains(where: { $0.isVisible && !($0 is NSPanel) && $0.styleMask.contains(.titled) }) else { return }
                    if title == WelcomeScreen.title { NSApp.terminate(nil) } else { Windows.open(.welcome) }
                }
            }
        }
    }
}
