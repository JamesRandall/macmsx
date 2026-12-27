import AppKit
import Carbon.HIToolbox
import MsxKit
import GameController

/// How the Mac's keys become the MSX's.
enum KeyboardMode: String, CaseIterable, Identifiable {
    /// What's typed is what the Mac's keys say, whichever keys the MSX needed for it.
    case characters
    /// Each key's the one in the same place on an MSX.
    case positions
    var id: Self { self }
    var name: String { self == .characters ? "What the Mac’s keys say" : "Where they are on an MSX" }
}

/// The joystick on the keyboard.
enum JoystickKey: String, CaseIterable, Identifiable {
    case up, down, left, right, a, b
    var id: Self { self }
    var name: String { switch self { case .a: "Button A"; case .b: "Button B"; default: rawValue.capitalized } }
    static let standard: [String: UInt16] = [
        "up": UInt16(kVK_UpArrow), "down": UInt16(kVK_DownArrow), "left": UInt16(kVK_LeftArrow), "right": UInt16(kVK_RightArrow), "a": UInt16(kVK_Space), "b": UInt16(kVK_ANSI_M),
    ]
}

/// What a game controller's stick and D-pad do.
enum PadDirections: String, CaseIterable, Identifiable {
    case joystick, cursors
    var id: Self { self }
    var name: String { self == .joystick ? "The joystick" : "The cursor keys" }
}

enum PadButton: String, CaseIterable, Identifiable {
    case a, b, x, y, leftShoulder, rightShoulder, leftTrigger, rightTrigger, menu, options
    var id: Self { self }
    var name: String {
        switch self {
        case .a: "A, or Cross"
        case .b: "B, or Circle"
        case .x: "X, or Square"
        case .y: "Y, or Triangle"
        case .leftShoulder: "Left shoulder"
        case .rightShoulder: "Right shoulder"
        case .leftTrigger: "Left trigger"
        case .rightTrigger: "Right trigger"
        case .menu: "Menu"
        case .options: "Options"
        }
    }
    /// (The joystick's buttons are of whichever port the player's is in.)
    static let standard = ["a": "joystick a", "b": "joystick b", "x": "space", "y": "return", "rightTrigger": "joystick a", "leftTrigger": "joystick b", "leftShoulder": "f1", "rightShoulder": "f2", "menu": "space", "options": "esc"]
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

enum MacKey {
    /// Keys that are the same in both modes.
    private static let always: [Int: String] = [
        kVK_UpArrow: "up", kVK_DownArrow: "down", kVK_LeftArrow: "left", kVK_RightArrow: "right", kVK_Return: "return", kVK_ANSI_KeypadEnter: "return",
        kVK_Delete: "bs", kVK_ForwardDelete: "del", kVK_Home: "home", kVK_Escape: "esc", kVK_Tab: "tab", kVK_Space: "space", kVK_End: "stop", kVK_PageUp: "select", kVK_PageDown: "ins",
        kVK_F1: "f1", kVK_F2: "f2", kVK_F3: "f3", kVK_F4: "f4", kVK_F5: "f5", kVK_F6: "select", kVK_F7: "stop", kVK_F8: "ins", kVK_F9: "dead key", kVK_Help: "ins",
        kVK_ANSI_Keypad0: "num 0", kVK_ANSI_Keypad1: "num 1", kVK_ANSI_Keypad2: "num 2", kVK_ANSI_Keypad3: "num 3", kVK_ANSI_Keypad4: "num 4", kVK_ANSI_Keypad5: "num 5", kVK_ANSI_Keypad6: "num 6",
        kVK_ANSI_Keypad7: "num 7", kVK_ANSI_Keypad8: "num 8", kVK_ANSI_Keypad9: "num 9", kVK_ANSI_KeypadPlus: "num +", kVK_ANSI_KeypadMinus: "num -", kVK_ANSI_KeypadMultiply: "num *", kVK_ANSI_KeypadDivide: "num /", kVK_ANSI_KeypadDecimal: "num .",
    ]
    private static let placed: [Int: String] = [
        kVK_ANSI_1: "1", kVK_ANSI_2: "2", kVK_ANSI_3: "3", kVK_ANSI_4: "4", kVK_ANSI_5: "5", kVK_ANSI_6: "6", kVK_ANSI_7: "7", kVK_ANSI_8: "8", kVK_ANSI_9: "9", kVK_ANSI_0: "0",
        kVK_ANSI_Minus: "-", kVK_ANSI_Equal: "=", kVK_ANSI_Q: "q", kVK_ANSI_W: "w", kVK_ANSI_E: "e", kVK_ANSI_R: "r", kVK_ANSI_T: "t", kVK_ANSI_Y: "y", kVK_ANSI_U: "u",
        kVK_ANSI_I: "i", kVK_ANSI_O: "o", kVK_ANSI_P: "p", kVK_ANSI_LeftBracket: "[", kVK_ANSI_RightBracket: "]", kVK_ANSI_A: "a", kVK_ANSI_S: "s", kVK_ANSI_D: "d",
        kVK_ANSI_F: "f", kVK_ANSI_G: "g", kVK_ANSI_H: "h", kVK_ANSI_J: "j", kVK_ANSI_K: "k", kVK_ANSI_L: "l", kVK_ANSI_Semicolon: ";", kVK_ANSI_Quote: "'",
        kVK_ANSI_Backslash: "\\", kVK_ANSI_Z: "z", kVK_ANSI_X: "x", kVK_ANSI_C: "c", kVK_ANSI_V: "v", kVK_ANSI_B: "b", kVK_ANSI_N: "n", kVK_ANSI_M: "m",
        kVK_ANSI_Comma: ",", kVK_ANSI_Period: ".", kVK_ANSI_Slash: "/", kVK_ANSI_Grave: "`", kVK_ISO_Section: "`",
    ]
    static let same = coded(always), positions = coded(always.merging(placed) { a, _ in a })
    private static func coded(_ m: [Int: String]) -> [UInt16: UInt8] { Dictionary(uniqueKeysWithValues: m.compactMap { k, n in Keys.code(n).map { (UInt16(k), $0) } }) }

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
