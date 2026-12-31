import Foundation
import MsxKit
import Observation

/// What Settings remembers.
@MainActor @Observable
final class AppSettings {
    static let shared = AppSettings()
    /// Self-tests keep their settings (and files) apart from the user's.
    nonisolated static let selfTestFolder: URL? = ProcessInfo.processInfo.environment["MACMSX_SELFTEST"].map { URL(fileURLWithPath: $0) }
    nonisolated static var isSelfTest: Bool { selfTestFolder != nil }
    nonisolated(unsafe) static let store: UserDefaults = {
        #if os(Linux)
        guard isSelfTest else { return KeptDefaults(suiteName: nil)! }
        #else
        guard isSelfTest else { return .standard }
        #endif
        let d = UserDefaults(suiteName: "com.accidentalfish.macmsx.selftest")!
        d.removePersistentDomain(forName: "com.accidentalfish.macmsx.selftest")
        return d
    }()
    /// Application Support/MacMSX.
    nonisolated static let folder: URL = {
        let base = selfTestFolder?.appendingPathComponent("Support")
            ?? URL.applicationSupportDirectory.appendingPathComponent("MacMSX")
        try? FileManager.default.createDirectory(at: base, withIntermediateDirectories: true)
        return base
    }()
    nonisolated static func folder(_ name: String) -> URL {
        let u = folder.appendingPathComponent(name)
        try? FileManager.default.createDirectory(at: u, withIntermediateDirectories: true)
        return u
    }

    private static func get<T>(_ key: String, _ or: T) -> T { store.object(forKey: key) as? T ?? or }
    private static func set(_ key: String, _ v: Any?) { store.set(v, forKey: key) }

    // Picture and sound
    var displayStyle = DisplayStyle(rawValue: get("displayStyle", "")) ?? .crt { didSet { Self.set("displayStyle", displayStyle.rawValue) } }
    /// The picture in shades of green, as on a monitor of the time.
    var greenScreen = get("greenScreen", false) { didSet { Self.set("greenScreen", greenScreen) } }
    var volume = get("volume", 0.7) { didSet { Self.set("volume", volume) } }
    var muted = get("muted", false) { didSet { Self.set("muted", muted) } }
    var tapeSound = get("tapeSound", true) { didSet { Self.set("tapeSound", tapeSound) } }

    // Running
    /// Tapes and discs load as fast as the Mac can manage.
    var fastLoading = get("fastLoading", true) { didSet { Self.set("fastLoading", fastLoading) } }
    var rewindEnabled = get("rewind", true) { didSet { Self.set("rewind", rewindEnabled) } }
    var pauseInBackground = get("pauseInBackground", false) { didSet { Self.set("pauseInBackground", pauseInBackground) } }
    var servesAgents = get("servesAgents", true) { didSet { Self.set("servesAgents", servesAgents) } }
    var recent: [String] = get("recent", []) { didSet { Self.set("recent", recent) } }

    // The hardware
    /// "msx1", "msx2" or "msx2+"
    var model = get("model", "msx2+") { didSet { Self.set("model", model) } }
    /// Where it was sold: "auto" goes by its ROMs.
    var region = get("region", "auto") { didSet { Self.set("region", region) } }
    /// Whose BIOS: "auto" is your own if you have one that suits, "basic" the free one with BASIC, and "cbios" C-BIOS alone.
    var system = get("system", "auto") { didSet { Self.set("system", system) } }
    /// K.
    var ram = get("ram", 512) { didSet { Self.set("ram", ram) } }
    var drives = get("drives", 2) { didSet { Self.set("drives", drives) } }
    /// It has MSX-MUSIC's FM sound.
    var music = get("music", true) { didSet { Self.set("music", music) } }
    /// Files in the ROMs folder that aren't to be used.
    var unusedROMs: [String] = get("unusedROMs", []) { didSet { Self.set("unusedROMs", unusedROMs) } }
    /// Goes up when ROMs are added or removed.
    var romsNumber = 0
    /// For cartridges that MacMSX can't tell by itself: what they are, by what's in them.
    var mappers: [String: String] = get("mappers", [:]) { didSet { Self.set("mappers", mappers) } }

    // The keyboard and joysticks
    var keyboardMode = KeyboardMode(rawValue: get("keyboardMode", "")) ?? .characters { didSet { Self.set("keyboardMode", keyboardMode.rawValue) } }
    /// The keyboard's joystick keys are the joystick.
    var keyboardJoystick = get("keyboardJoystick", false) { didSet { Self.set("keyboardJoystick", keyboardJoystick) } }
    /// The first player's joystick is in port 2. (Nearly every game wants it in 1.)
    var swapJoysticks = get("swapJoysticks", false) { didSet { Self.set("swapJoysticks", swapJoysticks) } }
    /// Which port the Mac's mouse is in, 1 or 2, or 0 for neither.
    var mousePort = get("mousePort", 0) { didSet { Self.set("mousePort", mousePort) } }
    var joystickKeys: [String: UInt16] = (get("joystickKeys", [String: Int]()) as [String: Int]).mapValues { UInt16($0) }.merging(JoystickKey.standard) { a, _ in a } {
        didSet { Self.set("joystickKeys", joystickKeys.mapValues { Int($0) }) }
    }
    var padDirections = PadDirections(rawValue: get("padDirections", "")) ?? .joystick { didSet { Self.set("padDirections", padDirections.rawValue) } }
    /// What a game controller's buttons press, by the MSX's names for its keys.
    var padButtons: [String: String] = get("padButtons", PadButton.standard) { didSet { Self.set("padButtons", padButtons) } }

    func remember(_ u: URL) {
        recent = Array(([u.path] + recent.filter { $0 != u.path }).prefix(12))
    }

    // MARK: ROMs

    /// In the app, or the source tree's when run with `swift run`.
    nonisolated static func resource(_ name: String) -> URL? {
        #if os(Linux)
        return Files.shared(name, source: "resources/" + name)
        #else
        if let u = Bundle.main.resourceURL?.appendingPathComponent(name), FileManager.default.fileExists(atPath: u.path) { return u }
        let u = URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../resources/\(name)").standardized
        return FileManager.default.fileExists(atPath: u.path) ? u : nil
        #endif
    }
    nonisolated static func makeMsx() throws -> Msx {
        guard let f = resource("roms/roms.zip").flatMap({ try? Data(contentsOf: $0) }) else { throw MsxError("The MSX’s ROMs are missing from the app: please reinstall MacMSX.") }
        return try Msx(roms: f)
    }

    /// As the core's set_machine takes it.
    var machine: JSON {
        ["machine": model, "region": region, "system": system, "ram": ram, "drives": drives, "music": music, "fastDiscs": fastLoading, "roms": ROMs.shared.used.map(\.url.path)]
    }
    var options: JSON {
        // (The clock's told the time as the Mac has it, where it is.)
        let now = Date(), today = now.timeIntervalSince1970 + Double(TimeZone.current.secondsFromGMT(for: now)) - 315_532_800
        return ["tapeSound": tapeSound, "rewind": rewindEnabled, "today": Int(today)]
    }
}

enum DisplayStyle: String, CaseIterable, Identifiable {
    case sharp, smooth, crt
    var id: Self { self }
    var name: String {
        switch self {
        case .sharp: "Sharp Pixels"
        case .smooth: "Smooth"
        case .crt: "CRT"
        }
    }
}
