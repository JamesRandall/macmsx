#if os(macOS)
import Carbon.HIToolbox
#endif
import Foundation
import MsxKit

// (The keys' own names, kVK_ and so on, are Carbon's. Linux/Services/KeyCodes.swift has the same ones.)

/// How the Mac's keys become the MSX's.
enum KeyboardMode: String, CaseIterable, Identifiable {
    /// What's typed is what the Mac's keys say, whichever keys the MSX needed for it.
    case characters
    /// Each key's the one in the same place on an MSX.
    case positions
    var id: Self { self }
    var name: String { self == .characters ? "What the \(Platform.computer)’s keys say" : "Where they are on an MSX" }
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
}
