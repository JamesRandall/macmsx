import MsxKit
import Foundation

/// What agent tools and the debug adapter drive: an MSX of their own, or the app's.
public protocol AgentMachine: AnyObject {
    /// Uses the MSX between slices of emulation.
    func use<T>(_ body: @escaping (Msx) throws -> T) throws -> T
    /// One of the core's commands. (An app has files to look after, for some.)
    func command(_ name: String, _ a: [String: Any]) throws -> Any
    /// Runs on for up to so many emulated seconds, holding these keys.
    /// Returns why the debugger stopped it, if it did.
    func advance(seconds: Double, input: Keys?) throws -> [String: Any]?
    /// The MSX's its own to run, between calls. (An app can be paused.)
    func setRunning(_ running: Bool) throws
    var isRunning: Bool { get }
    /// Runs at its own speed for as long as `going` says (it’s asked many
    /// times a second), or until it’s stopped. Returns why the debugger did.
    func runOn(while going: () -> Bool) throws -> [String: Any]?
    /// Ends an `advance` early.
    func interrupt()
    /// Puts in a disc, tape, cartridge or program, as the user would, with the core's options for `open`.
    func open(_ path: String, _ options: [String: Any]) throws -> Any
}
extension AgentMachine {
    public func command(_ name: String, _ a: [String: Any]) throws -> Any { try use { try $0.command(name, a) } }
}

/// An MSX without a window, which only runs when asked.
public final class HeadlessMachine: AgentMachine, @unchecked Sendable {
    private let msx: Msx
    private let lock = NSRecursiveLock()

    public init(roms: Data) throws { msx = try Msx(roms: roms) }

    public func use<T>(_ body: @escaping (Msx) throws -> T) throws -> T {
        lock.lock(); defer { lock.unlock() }
        return try body(msx)
    }

    /// (From another thread, to stop a long run.)
    private var interrupted = false
    public func interrupt() { interrupted = true }

    public func advance(seconds: Double, input: Keys?) throws -> [String: Any]? {
        lock.lock(); defer { lock.unlock() }
        interrupted = false
        if let input { msx.input(input) }
        defer { if input != nil { msx.input(Keys()) } }
        let end = msx.now + UInt64(max(0, seconds) * msx.hz)
        var sound = [Int16](repeating: 0, count: 8192)
        while msx.now < end, !interrupted {
            let stop = msx.run(clocks: min(end - msx.now, msx.frameClocks))
            _ = msx.takeAudio(&sound)
            if stop == .debugger { return msx.object("stop_reason") }
        }
        return nil
    }

    public func runOn(while going: () -> Bool) throws -> [String: Any]? {
        var next = Date()
        while going() {
            if let why = try advance(seconds: 1 / 50.0, input: nil) { return why }
            next += 1 / 50.0
            let wait = next.timeIntervalSinceNow
            if wait > 0 { Thread.sleep(forTimeInterval: wait) } else if wait < -0.5 { next = Date() }
        }
        return nil
    }

    public func setRunning(_ running: Bool) throws {
        if running { throw MsxError("This MSX has no window, so it only runs while a tool runs it: use “run”.") }
    }
    public var isRunning: Bool { false }

    public func open(_ path: String, _ options: [String: Any]) throws -> Any {
        try use { try $0.command("open", options.merging(["path": path]) { _, p in p }) }
    }
}

public enum AgentPaths {
    #if os(Linux)
    /// The XDG data folder's.
    public static var supportDirectory: String {
        let data = ProcessInfo.processInfo.environment["XDG_DATA_HOME"].flatMap { $0.hasPrefix("/") ? $0 : nil } ?? NSHomeDirectory() + "/.local/share"
        return data + "/MacMSX"
    }
    #else
    public static var supportDirectory: String {
        NSHomeDirectory() + "/Library/Application Support/MacMSX"
    }
    #endif

    /// The ROMs, beside this program in the app, or in the source tree.
    public static func rom(_ name: String) -> URL? {
        let exe = (Bundle.main.executableURL ?? URL(fileURLWithPath: CommandLine.arguments[0])).resolvingSymlinksInPath()
        var places = [exe.deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Resources/roms/\(name)")]
        #if os(Linux)
        places.append(exe.deletingLastPathComponent().appendingPathComponent("share/roms/\(name)"))
        #endif
        var up = exe.deletingLastPathComponent()
        for _ in 0..<8 {
            places.append(up.appendingPathComponent("resources/roms/\(name)"))
            up.deleteLastPathComponent()
        }
        return places.first { FileManager.default.fileExists(atPath: $0.path) }
    }
}
