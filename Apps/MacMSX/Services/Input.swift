import AppKit
import Carbon.HIToolbox
import MsxKit
import GameController

extension PadButton {
    func isPressed(_ g: GCExtendedGamepad) -> Bool {
        switch self {
        case .a: g.buttonA.isPressed
        case .b: g.buttonB.isPressed
        case .x: g.buttonX.isPressed
        case .y: g.buttonY.isPressed
        case .leftShoulder: g.leftShoulder.isPressed
        case .rightShoulder: g.rightShoulder.isPressed
        case .leftTrigger: g.leftTrigger.isPressed
        case .rightTrigger: g.rightTrigger.isPressed
        case .menu: g.buttonMenu.isPressed
        case .options: g.buttonOptions?.isPressed == true
        }
    }
}

extension MacKey {
    static func name(_ code: UInt16) -> String {
        let named: [Int: String] = [
            kVK_UpArrow: "↑", kVK_DownArrow: "↓", kVK_LeftArrow: "←", kVK_RightArrow: "→", kVK_Return: "Return", kVK_Space: "Space", kVK_Tab: "Tab",
            kVK_Delete: "Delete", kVK_Escape: "Esc", kVK_Shift: "Shift", kVK_RightShift: "Right Shift", kVK_Control: "Control", kVK_Option: "Option",
            kVK_RightOption: "Right Option", kVK_ANSI_KeypadEnter: "Enter", kVK_Home: "Home", kVK_End: "End", kVK_PageUp: "Page Up", kVK_PageDown: "Page Down",
        ]
        if let n = named[Int(code)] { return n }
        guard let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(),
              let p = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData) else { return "Key \(code)" }
        let data = Unmanaged<CFData>.fromOpaque(p).takeUnretainedValue() as Data
        var dead: UInt32 = 0, n = 0, chars = [UniChar](repeating: 0, count: 4)
        data.withUnsafeBytes {
            _ = UCKeyTranslate($0.bindMemory(to: UCKeyboardLayout.self).baseAddress!, code, UInt16(kUCKeyActionDisplay), 0, UInt32(LMGetKbdType()),
                               OptionBits(kUCKeyTranslateNoDeadKeysBit), &dead, 4, &n, &chars)
        }
        let s = String(utf16CodeUnits: chars, count: n).uppercased()
        return s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Key \(code)" : s
    }
}

/// The keyboard and the Mac's game controllers, as the MSX's keyboard and
/// whatever's in its two ports.
@MainActor
final class InputCenter {
    static let shared = InputCenter()
    /// A key, and which of SHIFT and CODE go with it, if that's not up to the user.
    private struct Held { var code: UInt8, with: Set<UInt8>? = nil }
    private var held: [UInt16: Held] = [:]
    private var order: [UInt16] = []
    private var modifiers: NSEvent.ModifierFlags = []
    /// The mouse's buttons.
    private var buttons: Set<Int> = []
    private weak var host: EmulatorHost?
    private(set) var controllers: [GCController] = []
    /// What's down, for the tests.
    private(set) var pressed = Keys()

    private let shift = Keys.code("shift")!, control = Keys.code("ctrl")!, graph = Keys.code("graph")!, code = Keys.code("code")!, caps = Keys.code("caps")!

    private init() {
        for n in [Notification.Name.GCControllerDidConnect, .GCControllerDidDisconnect] {
            NotificationCenter.default.addObserver(forName: n, object: nil, queue: .main) { _ in MainActor.assumeIsolated { InputCenter.shared.refresh() } }
        }
        refresh()
    }

    func attach(_ h: EmulatorHost?) { host = h; update() }

    private func refresh() {
        controllers = GCController.controllers().filter { $0.extendedGamepad != nil }
        for c in controllers {
            c.extendedGamepad?.valueChangedHandler = { _, _ in MainActor.assumeIsolated { InputCenter.shared.update() } }
        }
        update()
    }

    /// What a key would press.
    private func translate(_ code: UInt16, _ characters: String?, _ plain: String?, _ m: NSEvent.ModifierFlags) -> Held? {
        let s = AppSettings.shared
        if s.keyboardJoystick, m.isDisjoint(with: [.control, .option]), let j = JoystickKey.allCases.first(where: { s.joystickKeys[$0.rawValue] == code }) { return joystick(j.rawValue, player: 0).map { Held(code: $0) } }
        if let k = MacKey.same[code] { return Held(code: k) }
        if s.keyboardMode == .positions { return MacKey.positions[code].map { Held(code: $0) } }
        let japanese = Machine.shared.isJapanese
        // With CTRL or GRAPH it's the key that matters, not what it types.
        if !m.isDisjoint(with: [.control, .option]) { return plain?.lowercased().first.flatMap { Keys.stroke($0, japanese: japanese) }.map { Held(code: $0.code) } }
        // (CAPS is the MSX's own business.)
        let typed = m.contains(.capsLock) && !m.contains(.shift) ? characters?.lowercased() : characters
        guard let c = typed?.first ?? plain?.first, let k = Keys.stroke(c, japanese: japanese) else { return MacKey.positions[code].map { Held(code: $0) } }
        return Held(code: k.code, with: k.with.map { [$0] } ?? [])
    }
    /// A way or a button, of the port that a player's in.
    private func joystick(_ way: String, player: Int) -> UInt8? { Keys.code("joy \(port(player) + 1) \(way)") }
    private func port(_ player: Int) -> Int { (player == 0) == AppSettings.shared.swapJoysticks ? 1 : 0 }

    @discardableResult
    func keyDown(_ code: UInt16, characters: String?, plain: String?, modifiers m: NSEvent.ModifierFlags = []) -> Bool {
        if held[code] != nil { return true }
        guard let h = translate(code, characters, plain, m) else { return false }
        held[code] = h
        order.append(code)
        update()
        return true
    }
    func keyUp(_ code: UInt16) {
        held[code] = nil
        order.removeAll { $0 == code }
        update()
    }
    func flags(_ code: UInt16, _ m: NSEvent.ModifierFlags) {
        // (The Mac's Caps Lock says when it goes on and when it goes off; the MSX's is a key like the rest.)
        if m.contains(.capsLock) != modifiers.contains(.capsLock) {
            capsUntil = .now + .milliseconds(80)
            Task { try? await Task.sleep(for: .milliseconds(90)); update() }
        }
        modifiers = m
        update()
    }
    private var capsUntil = ContinuousClock.now
    func releaseKeys() { held.removeAll(); order.removeAll(); modifiers = modifiers.intersection(.capsLock); buttons = []; update() }

    func update() {
        var k = Keys()
        let s = AppSettings.shared, mouse = s.mousePort - 1
        if mouse >= 0 { k.fit(.mouse, port: mouse) }
        for h in held.values { k.press(h.code) }
        // The last key typed has the say about SHIFT.
        let forced = order.reversed().lazy.compactMap { self.held[$0]?.with }.first
        if forced?.contains(shift) ?? modifiers.contains(.shift) { k.press(shift) }
        if forced?.contains(code) == true { k.press(code) }
        if modifiers.contains(.control) { k.press(control) }
        // The left Option's GRAPH, and the right one CODE, or kana in Japan.
        if modifiers.contains(.option) { k.press(modifiers.rawValue & 0x60 == 0x40 ? code : graph) }
        if ContinuousClock.now < capsUntil { k.press(caps) }
        for (i, c) in controllers.prefix(2).enumerated() { if let g = c.extendedGamepad { read(g, player: i, &k) } }
        if mouse >= 0 { for (b, n) in ["a", "b"].enumerated() where buttons.contains(b) { k.press(Keys.code("joy \(mouse + 1) \(n)")!) } }
        pressed = k
        host?.setInput(k)
    }

    // MARK: The mouse

    func mouse(_ button: Int, down: Bool) { if down { buttons.insert(button) } else { buttons.remove(button) }; update() }
    /// What's left over from a dot, as an MSX's mouse counts bigger ones than the Mac's.
    private var over = (x: 0.0, y: 0.0)
    func mouseMoved(dx: Double, dy: Double) {
        let mouse = AppSettings.shared.mousePort - 1
        guard mouse >= 0 else { return }
        over = (over.x + dx / 2, over.y + dy / 2)
        let (x, y) = (over.x.rounded(.towardZero), over.y.rounded(.towardZero))
        over = (over.x - x, over.y - y)
        var k = pressed
        k.move(port: mouse, x: Int(x), y: Int(y))
        host?.setInput(k)
    }

    // MARK: Controllers

    private func read(_ g: GCExtendedGamepad, player: Int, _ k: inout Keys) {
        let s = AppSettings.shared, stick = g.leftThumbstick
        let on = [g.dpad.up.isPressed || stick.yAxis.value > 0.5, g.dpad.down.isPressed || stick.yAxis.value < -0.5,
                  g.dpad.left.isPressed || stick.xAxis.value < -0.5, g.dpad.right.isPressed || stick.xAxis.value > 0.5]
        let ways = ["up", "down", "left", "right"]
        func press(_ n: String) {
            if n.hasPrefix("joystick ") { if let c = joystick(String(n.dropFirst(9)), player: player) { k.press(c) } } else if let c = Keys.code(n) { k.press(c) }
        }
        let cursors = player == 0 && s.padDirections == .cursors
        for (o, w) in zip(on, ways) where o { press(cursors ? w : "joystick " + w) }
        for b in PadButton.allCases where b.isPressed(g) { if let n = s.padButtons[b.rawValue] { press(n) } }
    }
}
