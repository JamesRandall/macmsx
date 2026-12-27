import CMsx
import Foundation

public typealias JSON = [String: Any]

public struct MsxError: LocalizedError, Sendable {
    public let message: String
    public init(_ message: String) { self.message = message }
    public var errorDescription: String? { message }
}

public struct Picture: Sendable {
    /// 568 by 240, borders and all, or 480 when it's interlaced.
    public var width = 568, height = 240
    /// RGBA, a byte each.
    public var pixels = [UInt32](repeating: 0xFF00_0000, count: 568 * 240)
    public var number: UInt64 = 0
    /// As from a European one: a sixtieth and a fiftieth of a second are different.
    public var isPAL = false
    public init() {}
    /// Its shape on a television, whichever it is.
    public static let aspect = 568.0 / 480
    public var aspect: Double { Self.aspect }
    /// How many lines a television draws at a time.
    public var lines: Int { min(height, 240) }
}

/// What's in a joystick port.
public enum PortDevice: UInt8, CaseIterable, Sendable, Codable, Identifiable {
    case none, joystick, mouse
    public var id: Self { self }
    /// As the core calls it.
    public var word: String { ["none", "joystick", "mouse"][Int(rawValue)] }
    public var name: String { ["Nothing", "Joystick", "Mouse"][Int(rawValue)] }
}

/// What's held down: the keyboard's eleven rows of eight (a bit set is a key down); then what's in each of the two ports, its
/// buttons, and how far a mouse there has moved since it was last asked about.
public struct Keys: Sendable, Equatable {
    public var rows = [UInt8](repeating: 0, count: 12) + [1, 0, 0, 0, 1, 0, 0, 0]
    public init() {}
    public init(_ codes: some Sequence<UInt8>) { for c in codes { press(c) } }
    /// A key's code is its row times 16, and its bit; $B0 is the first port, and $C0 the second.
    public mutating func press(_ code: UInt8) {
        let row = switch code >> 4 { case 0xB: 13; case 0xC: 17; case let r: Int(r) }
        rows[row] |= 1 << (code & 7)
    }
    public func isDown(_ code: UInt8) -> Bool { var k = Keys(); k.press(code); return zip(rows, k.rows).enumerated().allSatisfy { i, r in i == 12 || i == 16 || r.0 & r.1 == r.1 } }
    public mutating func fit(_ d: PortDevice, port: Int) { rows[12 + port * 4] = d.rawValue }
    public mutating func move(port: Int, x: Int, y: Int) {
        rows[14 + port * 4] = UInt8(bitPattern: Int8(clamping: x))
        rows[15 + port * 4] = UInt8(bitPattern: Int8(clamping: y))
    }

    /// Every key's name and code, as the core has them.
    public static let named: [(name: String, code: UInt8)] = ((try? Msx.command("keys")) as? [JSON] ?? []).map { ($0["name"] as? String ?? "", UInt8($0["code"] as? Int ?? 0)) } + [("joy 2 b", 0xC5)]
    private static let byName = Dictionary(named.map { ($0.name.lowercased(), $0.code) }, uniquingKeysWith: { a, _ in a })
    public static func code(_ name: String) -> UInt8? { byName[name.lowercased()] }

    /// The key that types a character, and what's held with it: SHIFT, mostly.
    public struct Stroke: Sendable {
        public let code: UInt8, with: UInt8?
        public init(code: UInt8, with: UInt8? = nil) { (self.code, self.with) = (code, with) }
    }
    private static let characters: [[Character: Stroke]] = [false, true].map { japanese in
        let sets = (try? Msx.command("characters")) as? [String] ?? []
        let all = Array(Set((32..<127).map { Character(UnicodeScalar($0)) } + (sets.indices.contains(japanese ? 1 : 0) ? Array(sets[japanese ? 1 : 0]) : [])))
        var d: [Character: Stroke] = [:]
        for c in all {
            guard let s = ((try? Msx.command("character", ["text": String(c), "japanese": japanese])) as? [Any])?.first as? JSON, let code = s["code"] as? Int else { continue }
            d[c] = Stroke(code: UInt8(code), with: (s["with"] as? Int).map { UInt8($0) })
        }
        return d
    }
    /// The keys that type a character: not the same ones in Japan.
    public static func stroke(_ c: Character, japanese: Bool = false) -> Stroke? { characters[japanese ? 1 : 0][c] }
}

public struct Lights: OptionSet, Sendable, Hashable {
    public let rawValue: UInt32
    public init(rawValue: UInt32) { self.rawValue = rawValue }
    public static let caps = Lights(rawValue: 1), kana = Lights(rawValue: 2), tape = Lights(rawValue: 4), recording = Lights(rawValue: 8)
    public static let driveA = Lights(rawValue: 16), driveB = Lights(rawValue: 32), writing = Lights(rawValue: 64), typing = Lights(rawValue: 128), loading = Lights(rawValue: 256)
}

/// A kind of cartridge.
public struct Mapper: Sendable, Identifiable {
    public let id: String, title: String
    public static let all: [Mapper] = ((try? Msx.command("mappers")) as? [JSON] ?? []).map { Mapper(id: $0["name"] as? String ?? "", title: $0["title"] as? String ?? "") }
}

/// An MSX: the Rust core's session. Not thread-safe: use it from one thread at a time.
public final class Msx: @unchecked Sendable {
    public enum Stop: Int32 { case ran, frame, debugger }
    public static let soundRate = Double(MSX_SOUND_RATE)
    public static let thumbnailSize = (width: Int(MSX_THUMB_WIDTH), height: Int(MSX_THUMB_HEIGHT))

    private let s: OpaquePointer

    /// From the ZIP of free ROMs that comes with it.
    public init(roms: Data) throws {
        var error: UnsafeMutablePointer<CChar>?
        let made = roms.withUnsafeBytes { msx_new($0.bindMemory(to: UInt8.self).baseAddress, $0.count, &error) }
        guard let made else { throw MsxError(Self.take(error) ?? "The MSX couldn’t start.") }
        s = made
    }

    deinit { msx_free(s) }

    private static func take(_ p: UnsafeMutablePointer<CChar>?) -> String? {
        guard let p else { return nil }
        defer { msx_string_free(p) }
        return String(cString: p)
    }

    public func run(clocks: UInt64) -> Stop { Stop(rawValue: msx_run(s, clocks)) ?? .ran }
    public var now: UInt64 { msx_now(s) }
    /// Its clocks a second, and in a frame, which depends on what the program's chosen.
    public var hz: Double { msx_hz(s) }
    public var refreshRate: Double { msx_refresh_rate(s) }
    public var frameClocks: UInt64 { UInt64((hz / refreshRate).rounded()) }
    /// The program's stopped for good, or it's running where there's nothing.
    public var isCrashed: Bool { msx_crashed(s) }

    public func picture() -> Picture {
        var p = Picture(), w: UInt32 = 0, h: UInt32 = 0
        guard let px = msx_frame(s, &w, &h, &p.number), w > 0, h > 0 else { return p }
        (p.width, p.height, p.isPAL) = (Int(w), Int(h), refreshRate < 55)
        p.pixels = Array(UnsafeBufferPointer(start: px, count: p.width * p.height))
        return p
    }

    /// Video memory as a picture: "tiles", "map", "sprites", "sprite", "palette" or "screen".
    public func picture(of what: String, _ arguments: JSON = [:]) -> (width: Int, height: Int, pixels: [UInt32])? {
        guard let json = try? JSONSerialization.data(withJSONObject: arguments) else { return nil }
        var w: UInt32 = 0, h: UInt32 = 0, n = 0
        guard let p = msx_picture(s, what, String(decoding: json, as: UTF8.self), &w, &h, &n) else { return nil }
        defer { msx_bytes_free(p, n) }
        let px = [UInt32](unsafeUninitializedCapacity: n / 4) { b, count in
            memcpy(b.baseAddress!, p, n / 4 * 4)
            count = n / 4
        }
        return (Int(w), Int(h), px)
    }

    /// 48 kHz, left and right.
    public func takeAudio(_ buffer: inout [Int16]) -> Int {
        buffer.withUnsafeMutableBufferPointer { msx_audio(s, $0.baseAddress, $0.count) }
    }

    public func input(_ k: Keys) { msx_keys(s, k.rows) }
    public var lights: Lights { Lights(rawValue: msx_lights(s)) }
    /// Changes when a disc's written to, in drive 0 or 1; 2 and 3 are the cartridges' memories.
    public func writes(_ which: Int) -> UInt32 { msx_writes(s, UInt32(which)) }
    public var printed: UInt64 { msx_printed(s) }
    public var screenText: String { Self.take(msx_screen_text(s)) ?? "" }

    // MARK: Commands

    private static func command(_ s: OpaquePointer?, _ name: String, _ arguments: JSON) throws -> Any {
        let json = try JSONSerialization.data(withJSONObject: arguments)
        let reply = take(msx_command(s, name, String(decoding: json, as: UTF8.self))) ?? "{}"
        let r = try JSONSerialization.jsonObject(with: Data(reply.utf8)) as? JSON ?? [:]
        if let e = r["error"] as? String { throw MsxError(e) }
        return r["ok"] ?? NSNull()
    }

    @discardableResult
    public func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try Self.command(s, name, arguments) }
    public func object(_ name: String, _ arguments: JSON = [:]) -> JSON { (try? command(name, arguments)) as? JSON ?? [:] }
    public func list(_ name: String, _ arguments: JSON = [:]) -> [JSON] { (try? command(name, arguments)) as? [JSON] ?? [] }
    /// The few commands that don't need a machine: "look", "build", "new_disc", "extract", "add", "rom", "add_roms", "keys", "characters"…
    @discardableResult
    public static func command(_ name: String, _ arguments: JSON = [:]) throws -> Any { try command(nil, name, arguments) }

    /// Memory as the processor sees it, or at a place of its own, without setting anything off.
    public func peek(_ address: UInt32, _ count: Int) -> [UInt8] {
        var b = [UInt8](repeating: 0, count: count)
        msx_peek(s, address, &b, count)
        return b
    }
    @discardableResult
    public func poke(_ address: UInt32, _ bytes: [UInt8]) -> Bool { msx_poke(s, address, bytes, bytes.count) }

    /// Somewhere in memory as people write it. (The core's `place` is the same.)
    public static func hex(_ v: Any?) -> String {
        let n = UInt32(truncatingIfNeeded: (v as? NSNumber)?.int64Value ?? 0)
        guard n >> 27 == 1 else { return String(format: "$%04X", n) }
        let p = n & 0xFF_FFFF, at = (n >> 24 & 7) << 13 | p & 0x1FFF
        switch p {
        case ..<0x80_0000: return String(format: "%@%02X:%04X", p < 0x40_0000 ? "A" : "B", (p & 0x3F_FFFF) >> 13, at)
        case ..<0xC0_0000:
            let bank = (p - 0x80_0000) >> 14
            return bank == 3 - at >> 14 ? String(format: "$%04X", at) : String(format: "M%02X:%04X", bank, at)
        case ..<0xC1_0000: return String(format: "BIOS:%04X", at)
        case ..<0xC2_0000: return String(format: "SUB:%04X", at)
        case ..<0xC3_0000: return String(format: "DISK:%04X", at)
        case ..<0xC4_0000: return String(format: "FM:%04X", at)
        case ..<0xD0_0000: return String(format: "KANJI:%05X", p - 0xC4_0000)
        case ..<0xE0_0000: return String(format: "S%@%X:%04X", p < 0xD8_0000 ? "A" : "B", (p & 0x7_FFFF) >> 13, at)
        case ..<0xF0_0000: return String(format: "VRAM:%05X", p - 0xE0_0000)
        case 0xF1_0000...: return String(format: "port $%02X", p & 0xFF)
        default: return String(format: "$%04X", at)
        }
    }

    // MARK: States, and what's kept

    private func data(_ get: (UnsafeMutablePointer<Int>) -> UnsafeMutablePointer<UInt8>?) -> Data {
        var n = 0
        guard let p = get(&n) else { return Data() }
        defer { msx_bytes_free(p, n) }
        return Data(bytes: p, count: n)
    }
    public func saveState() -> Data { data { msx_save_state(s, $0) } }
    public func loadState(_ d: Data) throws {
        let e = d.withUnsafeBytes { msx_load_state(s, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
        if let e = Self.take(e) { throw MsxError(e) }
    }
    /// What the cartridge in a slot, 0 or 1, has kept: empty if nothing has been.
    public func ram(slot: Int) -> Data { data { msx_ram(s, UInt32(slot), $0) } }
    @discardableResult
    public func loadRAM(slot: Int, _ d: Data) -> Bool {
        d.withUnsafeBytes { msx_load_ram(s, UInt32(slot), $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
    }

    public func thumbnail(_ index: Int) -> (at: UInt64, pixels: [UInt32]) {
        var p = [UInt32](repeating: 0, count: Self.thumbnailSize.width * Self.thumbnailSize.height)
        return (msx_thumbnail(s, index, &p), p)
    }
}
