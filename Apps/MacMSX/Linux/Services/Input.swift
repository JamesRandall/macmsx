import MsxKit
import CGtk
import CSDL3
import Foundation
import Observation

/// The keyboard and the computer's game controllers (through SDL), as the
/// MSX's keyboard and whatever's in its two ports.
@MainActor @Observable
final class InputCenter {
    static let shared = InputCenter()
    struct Modifiers: OptionSet {
        let rawValue: Int
        static let shift = Modifiers(rawValue: 1), control = Modifiers(rawValue: 2), graph = Modifiers(rawValue: 4), code = Modifiers(rawValue: 8)
    }
    /// A key, and which of SHIFT and CODE go with it, if that's not up to the user.
    private struct Held { var code: UInt8, with: Set<UInt8>? = nil, graph = true }
    @ObservationIgnored private var held: [UInt16: Held] = [:]
    @ObservationIgnored private var order: [UInt16] = []
    @ObservationIgnored private var modifiers: Modifiers = []
    /// Caps Lock's down; and the MSX's own is too, for a moment.
    @ObservationIgnored private var capsDown = false
    @ObservationIgnored private var capsTap = false
    /// The mouse's buttons.
    @ObservationIgnored private var buttons: Set<Int> = []
    @ObservationIgnored private weak var host: EmulatorHost?
    @ObservationIgnored private var pads: [(id: SDL_JoystickID, pad: OpaquePointer)] = []
    /// What the controllers call themselves.
    private(set) var names: [String] = []
    /// What's down, for the tests.
    @ObservationIgnored private(set) var pressed = Keys()

    private let shift = Keys.code("shift")!
    private let control = Keys.code("ctrl")!
    private let graph = Keys.code("graph")!
    private let code = Keys.code("code")!
    private let caps = Keys.code("caps")!

    private init() {
        guard SDL.controllers else { return }
        // SDL's events, looked for often enough for a controller.
        g_timeout_add(8, { _ in MainActor.assumeIsolated { InputCenter.shared.look() }; return 1 }, nil)
    }

    private func look() {
        var e = SDL_Event(), changed = false
        while SDL_PollEvent(&e) {
            switch SDL_EventType(rawValue: e.type) {
            case SDL_EVENT_GAMEPAD_ADDED:
                if let p = SDL_OpenGamepad(e.gdevice.which) { pads.append((e.gdevice.which, p)) }
                refresh()
            case SDL_EVENT_GAMEPAD_REMOVED:
                if let i = pads.firstIndex(where: { $0.id == e.gdevice.which }) { SDL_CloseGamepad(pads.remove(at: i).pad) }
                refresh()
            case SDL_EVENT_GAMEPAD_AXIS_MOTION, SDL_EVENT_GAMEPAD_BUTTON_DOWN, SDL_EVENT_GAMEPAD_BUTTON_UP: changed = true
            default: break
            }
        }
        if changed { update() }
    }
    private func refresh() {
        names = pads.map { SDL_GetGamepadName($0.pad).map { String(cString: $0) } ?? "Controller" }
        update()
    }

    func attach(_ h: EmulatorHost?) { host = h; update() }

    // MARK: The keyboard

    /// What a key would press.
    private func translate(_ code: UInt16, _ characters: String?, _ plain: String?, _ m: Modifiers) -> Held? {
        let s = AppSettings.shared
        if s.keyboardJoystick, m.isDisjoint(with: [.control, .graph, .code]), let j = JoystickKey.allCases.first(where: { s.joystickKeys[$0.rawValue] == code }) { return joystick(j.rawValue, player: 0).map { Held(code: $0) } }
        if let k = MacKey.same[code] { return Held(code: k) }
        if s.keyboardMode == .positions { return MacKey.positions[code].map { Held(code: $0) } }
        let japanese = Machine.shared.isJapanese
        if !m.isDisjoint(with: [.control, .graph, .code]) {
            // (AltGr's for some of the symbols on many keyboards, so those are typed.)
            if m == .graph || m == [.graph, .shift], let c = characters?.first, c.isASCII, c != plain?.first, c.lowercased() != plain?.lowercased(), let k = Keys.stroke(c, japanese: japanese) {
                return Held(code: k.code, with: k.with.map { [$0] } ?? [], graph: false)
            }
            // With CTRL or GRAPH it's the key that matters, not what it types.
            return plain?.lowercased().first.flatMap { Keys.stroke($0, japanese: japanese) }.map { Held(code: $0.code) }
        }
        guard let c = characters?.first ?? plain?.first, let k = Keys.stroke(c, japanese: japanese) else { return MacKey.positions[code].map { Held(code: $0) } }
        return Held(code: k.code, with: k.with.map { [$0] } ?? [])
    }
    /// A way or a button, of the port that a player's in.
    private func joystick(_ way: String, player: Int) -> UInt8? { Keys.code("joy \(port(player) + 1) \(way)") }
    private func port(_ player: Int) -> Int { (player == 0) == AppSettings.shared.swapJoysticks ? 1 : 0 }

    @discardableResult
    func keyDown(_ code: UInt16, characters: String?, plain: String?, modifiers m: Modifiers = []) -> Bool {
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
    /// Which of the MSX's own shifts a key is. (Left Alt's for the app's shortcuts, so GRAPH's the right one, and CODE the right Ctrl.)
    private static func shift(_ code: UInt16) -> Modifiers? {
        switch Int(code) {
        case kVK_Shift, kVK_RightShift: .shift
        case kVK_Control: .control
        case kVK_RightOption: .graph
        case kVK_RightControl: .code
        default: nil
        }
    }
    @ObservationIgnored private var leftAlt = false
    /// A key as GTK has it. Says whether it was the MSX's.
    func press(value: UInt32, hardware: UInt32, state: GdkModifierType) -> Bool {
        guard let code = PCKeys.macCode(hardware) else { return false }
        if let m = Self.shift(code) {
            // (Ctrl and Alt together let the mouse go.)
            if m == .control, leftAlt { ConsoleWindow.captured = false }
            modifiers.insert(m)
            update()
            return true
        }
        let down = { (m: GdkModifierType) in state.rawValue & m.rawValue != 0 }
        switch Int(code) {
        case kVK_CapsLock:
            // (It's a key like the rest on an MSX, with a light of its own.)
            guard !capsDown else { return true }
            (capsDown, capsTap) = (true, true)
            update()
            Task { try? await Task.sleep(for: .milliseconds(90)); capsTap = false; update() }
            return true
        case kVK_Option:
            leftAlt = true
            if modifiers.contains(.control) { ConsoleWindow.captured = false }
            return false
        case kVK_Command, kVK_RightCommand: return false
        default: break
        }
        if leftAlt || down(GDK_SUPER_MASK) { return false }
        // (Should one have come up where it wasn't heard.)
        if !down(GDK_SHIFT_MASK) { modifiers.remove(.shift) }
        if !down(GDK_CONTROL_MASK) { modifiers.subtract([.control, .code]) }
        var typed = Self.character(value)
        // (CAPS is the MSX's own business.)
        if down(GDK_LOCK_MASK), let t = typed, t.first?.isLetter == true { typed = down(GDK_SHIFT_MASK) ? t.uppercased() : t.lowercased() }
        return keyDown(code, characters: typed, plain: PCKeys.plain(hardware), modifiers: modifiers)
    }
    func release(hardware: UInt32) {
        guard let code = PCKeys.macCode(hardware) else { return }
        if let m = Self.shift(code) { modifiers.remove(m); update(); return }
        switch Int(code) {
        case kVK_CapsLock: capsDown = false
        case kVK_Option: leftAlt = false
        default: keyUp(code)
        }
    }
    static func character(_ value: UInt32) -> String? {
        UnicodeScalar(gdk_keyval_to_unicode(value)).flatMap { $0.value >= 32 ? String(Character($0)) : nil }
    }
    func releaseKeys() { held.removeAll(); order.removeAll(); (modifiers, buttons, leftAlt, capsDown) = ([], [], false, false); update() }

    // MARK: All of it

    func update() {
        var k = Keys()
        let s = AppSettings.shared, mouse = s.mousePort - 1
        if mouse >= 0 { k.fit(.mouse, port: mouse) }
        for h in held.values { k.press(h.code) }
        // The last key typed has the say about SHIFT.
        let last = order.reversed().lazy.compactMap { self.held[$0] }.first { $0.with != nil }
        if last?.with?.contains(shift) ?? modifiers.contains(.shift) { k.press(shift) }
        if last?.with?.contains(code) == true || modifiers.contains(.code) { k.press(code) }
        if modifiers.contains(.control) { k.press(control) }
        if modifiers.contains(.graph), last?.graph ?? true { k.press(graph) }
        if capsTap { k.press(caps) }
        for (i, c) in pads.prefix(2).enumerated() { read(c.pad, player: i, &k) }
        if mouse >= 0 { for (b, n) in ["a", "b"].enumerated() where buttons.contains(b) { k.press(Keys.code("joy \(mouse + 1) \(n)")!) } }
        pressed = k
        host?.setInput(k)
    }

    // MARK: The mouse

    func mouse(_ button: Int, down: Bool) { if down { buttons.insert(button) } else { buttons.remove(button) }; update() }
    /// What's left over from a dot, as an MSX's mouse counts bigger ones than the computer's.
    @ObservationIgnored private var over = (x: 0.0, y: 0.0)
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

    private func axis(_ p: OpaquePointer, _ a: SDL_GamepadAxis) -> Double { Double(SDL_GetGamepadAxis(p, a)) / 32767 }
    private func read(_ p: OpaquePointer, player: Int, _ k: inout Keys) {
        let s = AppSettings.shared, x = axis(p, SDL_GAMEPAD_AXIS_LEFTX), y = axis(p, SDL_GAMEPAD_AXIS_LEFTY)
        let on = [SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_DPAD_UP) || y < -0.5, SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_DPAD_DOWN) || y > 0.5,
                  SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_DPAD_LEFT) || x < -0.5, SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_DPAD_RIGHT) || x > 0.5]
        let ways = ["up", "down", "left", "right"]
        func press(_ n: String) {
            if n.hasPrefix("joystick ") { if let c = joystick(String(n.dropFirst(9)), player: player) { k.press(c) } } else if let c = Keys.code(n) { k.press(c) }
        }
        let cursors = player == 0 && s.padDirections == .cursors
        for (o, w) in zip(on, ways) where o { press(cursors ? w : "joystick " + w) }
        for b in PadButton.allCases where b.isPressed(p) { if let n = s.padButtons[b.rawValue] { press(n) } }
    }
}

extension PadButton {
    /// By where they are, and not what they're called.
    func isPressed(_ p: OpaquePointer) -> Bool {
        switch self {
        case .a: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_SOUTH)
        case .b: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_EAST)
        case .x: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_WEST)
        case .y: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_NORTH)
        case .leftShoulder: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_LEFT_SHOULDER)
        case .rightShoulder: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER)
        case .leftTrigger: SDL_GetGamepadAxis(p, SDL_GAMEPAD_AXIS_LEFT_TRIGGER) > 8000
        case .rightTrigger: SDL_GetGamepadAxis(p, SDL_GAMEPAD_AXIS_RIGHT_TRIGGER) > 8000
        case .menu: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_START)
        case .options: SDL_GetGamepadButton(p, SDL_GAMEPAD_BUTTON_BACK)
        }
    }
}

extension PCKeys {
    /// What a key types by itself.
    @MainActor static func plain(_ hardware: UInt32) -> String? {
        var v: guint = 0
        guard gdk_display_translate_key(gdk_display_get_default(), hardware, GdkModifierType(rawValue: 0), 0, &v, nil, nil, nil) != 0 else { return nil }
        return InputCenter.character(v)
    }
}
