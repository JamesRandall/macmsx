import Foundation
import MsxKit
#if os(macOS)
import QuartzCore
#endif

/// Runs the MSX on its own thread. Everything else talks to it with
/// `send` and `ask`, whose closures run there between frames, and reads
/// what it publishes under a lock.
final class EmulatorHost: @unchecked Sendable {
    struct Published {
        var picture = Picture()
        var now: UInt64 = 0
        var lights: Lights = []
        /// The program's stopped for good, or it's lost.
        var crashed = false
        var printed: UInt64 = 0
        /// Of real time, lately.
        var speed = 0.0
        /// Hurrying: something's loading, or being typed.
        var hurrying = false
        /// Its clocks a second.
        var hz = 3_579_545.0
    }

    let audio = AudioOutput()
    private let condition = NSCondition()
    private var commands: [(Msx) -> Void] = []
    private var state = Published()
    private var stopping = false
    private var paused = false
    private var unlimited = false
    private var fastLoading = true
    private var input = Keys()
    private var agentInput: Keys?
    private var agentRun: (end: UInt64, done: (JSON?) -> Void)?
    private var recorder: VideoRecorder?
    /// Drives A and B's, then what the cartridges in slots 1 and 2 keep.
    private var files: [URL?] = [nil, nil, nil, nil]
    private var ended = false
    /// Why the debugger stopped it, until it goes on.
    private var stopped: JSON?

    /// Called on the emulation thread. The first has whether an agent was running it.
    var onStop: ((JSON, Bool) -> Void)?
    var onDiscSaved: ((URL, Error?) -> Void)?
    var onPrinted: (([UInt8]) -> Void)?

    /// Otherwise macOS slows it right down when its windows are covered and it's making no sound: and an agent may be using it.
    private let activity = ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "The MSX’s on")

    init(msx: Msx, sound: Bool = true) {
        let t = Thread { [self] in loop(msx) }
        t.name = "MacMSX MSX"
        t.stackSize = 4 << 20
        t.qualityOfService = .userInteractive
        t.start()
        if sound, !AppSettings.isSelfTest { audio.start() }
    }

    // MARK: From other threads

    var published: Published { condition.lock(); defer { condition.unlock() }; return state }

    /// Says whether it'll be done: it won't once it's been switched off.
    @discardableResult func send(_ body: @escaping (Msx) -> Void) -> Bool {
        condition.lock()
        defer { condition.unlock() }
        guard !ended else { return false }
        commands.append(body)
        condition.signal()
        return true
    }
    private static let off = MsxError("The MSX has been switched off.")
    /// Waits for the answer: not from the emulation thread.
    func ask<T>(_ body: @escaping (Msx) throws -> T) throws -> T {
        let done = DispatchSemaphore(value: 0)
        var r: Result<T, Error>!
        guard send({ s in r = Result { try body(s) }; done.signal() }) else { throw Self.off }
        done.wait()
        return try r.get()
    }
    func answer<T: Sendable>(_ body: @escaping @Sendable (Msx) throws -> T) async throws -> T {
        try await withCheckedThrowingContinuation { c in
            if !send({ s in c.resume(with: Result { try body(s) }) }) { c.resume(throwing: Self.off) }
        }
    }

    var isPaused: Bool {
        get { condition.lock(); defer { condition.unlock() }; return paused }
        set { condition.lock(); paused = newValue; if !newValue { stopped = nil }; condition.signal(); condition.unlock() }
    }
    /// Whether it's stopped, and why if the debugger did it.
    var stop: (Bool, JSON?) { condition.lock(); defer { condition.unlock() }; return (paused, stopped) }
    var isUnlimited: Bool {
        get { condition.lock(); defer { condition.unlock() }; return unlimited }
        set { condition.lock(); unlimited = newValue; condition.unlock() }
    }
    /// Tapes and discs load as fast as the Mac can manage.
    func setFastLoading(_ on: Bool) { condition.lock(); fastLoading = on; condition.unlock() }
    func setInput(_ k: Keys) {
        condition.lock()
        // (What a mouse has moved since the last frame adds up.)
        var k = k
        for p in 0..<2 where k.rows[12 + p * 4] == PortDevice.mouse.rawValue {
            let sum = { (i: Int) in Int(Int8(bitPattern: k.rows[i])) + Int(Int8(bitPattern: self.input.rows[i])) }
            k.move(port: p, x: sum(14 + p * 4), y: sum(15 + p * 4))
        }
        input = k
        condition.unlock()
    }
    func setRecorder(_ r: VideoRecorder?) { condition.lock(); recorder = r; condition.unlock() }
    /// Where each drive's disc is kept (and for 2 and 3 what a cartridge has saved): what's written to it is written there. (On the emulation thread, with the disc.)
    func setFile(_ drive: Int, _ u: URL?) { condition.lock(); files[drive] = u; condition.unlock() }

    func shutDown() {
        condition.lock()
        stopping = true
        condition.signal()
        while !ended { condition.wait() }
        condition.unlock()
        audio.stop()
        ProcessInfo.processInfo.endActivity(activity)
    }

    /// Runs for an agent: for so long, with its keys, whether or not it was paused; then as before.
    func advance(seconds: Double, input: Keys?) -> JSON? {
        let done = DispatchSemaphore(value: 0)
        var why: JSON?
        let sent = send { [self] s in
            condition.lock()
            agentInput = input
            agentRun = (s.now + UInt64(seconds * s.hz), { why = $0; done.signal() })
            condition.unlock()
        }
        if sent { done.wait() }
        return why
    }

    private func finishAgentRun(_ why: JSON?) {
        condition.lock()
        let r = agentRun
        agentRun = nil
        agentInput = nil
        condition.unlock()
        r?.done(why)
    }

    // MARK: The emulation thread

    private func loop(_ s: Msx) {
        var sound = [Int16](repeating: 0, count: 16384)
        var writes = (0..<4).map { s.writes($0) }, writtenAt = [0.0, 0.0, 0.0, 0.0], savedAt = 0.0, unsaved = [false, false, false, false]
        var printed: UInt64 = 0
        var pressed = Keys()
        var due = CACurrentMediaTime(), last = s.now, shownAt = 0.0, hurryUntil = 0.0
        var measured = (wall: due, cycles: last)
        publish(s, fresh: true)
        while true {
            condition.lock()
            while commands.isEmpty, !stopping, paused, agentRun == nil {
                condition.unlock()
                // (What's been written is safe even if it's never resumed.)
                save(s, &unsaved)
                condition.lock()
                if commands.isEmpty, !stopping, paused, agentRun == nil { condition.wait() }
                due = CACurrentMediaTime()
            }
            let todo = commands
            commands.removeAll()
            let (stop, still) = (stopping, paused && agentRun == nil)
            condition.unlock()
            for c in todo {
                // (A disc that's changed is saved before anything can take it out.)
                noteWrites(s, &writes, &writtenAt, &unsaved)
                if unsaved.contains(true) { save(s, &unsaved) }
                c(s)
                // (A different disc isn't a changed one.)
                for d in 0..<4 { writes[d] = s.writes(d) }
            }
            if stop {
                noteWrites(s, &writes, &writtenAt, &unsaved)
                save(s, &unsaved)
                // Whoever asked while it was finishing gets an answer; and after that, nobody can ask.
                while true {
                    condition.lock()
                    let late = commands
                    commands.removeAll()
                    if late.isEmpty { ended = true; condition.broadcast() }
                    condition.unlock()
                    if late.isEmpty { break }
                    for c in late { c(s) }
                }
                finishAgentRun(nil)
                return
            }
            if still {
                if !todo.isEmpty { publish(s, fresh: true) }
                continue
            }
            if !todo.isEmpty { condition.lock(); let again = !commands.isEmpty; condition.unlock(); if again { continue } }

            condition.lock()
            let want = agentInput ?? input, run = agentRun, recorder = self.recorder, (limitless, hurryLoading) = (unlimited, fastLoading)
            condition.unlock()
            // SHIFT goes down a frame before the key it's for, or the MSX might look between the two. It comes up a frame before a key that's not to have it, too.
            if (want.rows[6] ^ pressed.rows[6]) & 1 != 0, want.rows[6] & 1 != 0 || zip(want.rows[..<12], pressed.rows[..<12]).contains(where: { $0 & ~$1 != 0 }) { pressed.rows[6] ^= 1 } else { pressed = want }
            // (How far a mouse has moved only counts once.)
            condition.lock()
            for p in 0..<2 where input.rows[12 + p * 4] == PortDevice.mouse.rawValue { input.move(port: p, x: 0, y: 0) }
            condition.unlock()
            s.input(pressed)

            // (A state that's been loaded, or a rewind, is a jump: not time to be waited for.)
            measured.cycles = measured.cycles &+ (s.now &- last)
            last = s.now
            let before = s.now, hz = s.hz
            var budget = s.frameClocks
            if let run { budget = min(budget, run.end > before ? run.end - before : 1) }
            let why = s.run(clocks: budget)

            let t = CACurrentMediaTime()
            let lights = s.lights
            if lights.contains(.typing) || hurryLoading && lights.contains(.loading) { hurryUntil = t + 0.05 }
            // (Not while a key's held: a tap would last long enough there to repeat.)
            let noKeys = pressed.rows[..<12].allSatisfy { $0 == 0 }
            let hurrying = t < hurryUntil && recorder == nil && noKeys
            let fast = limitless || hurrying

            let n = s.takeAudio(&sound)
            if n > 0 {
                sound.withUnsafeBufferPointer { b in
                    let b = UnsafeBufferPointer(rebasing: b[0..<n])
                    if !fast { audio.push(b) }
                    recorder?.add(sound: b)
                }
            }
            // (Flat out, there's no need to show every frame.)
            let show = why != .ran && (!fast || t - shownAt > 1 / 60.0) || why == .debugger
            if show { shownAt = t }
            publish(s, fresh: show, lights: lights, hurrying: hurrying)
            if why == .frame, let recorder { recorder.add(s.picture(), at: s.now) }

            noteWrites(s, &writes, &writtenAt, &unsaved)
            // A moment after it's stopped changing. (Some cartridges' memory never does: then every few seconds.)
            if (0..<4).contains(where: { unsaved[$0] && t - writtenAt[$0] > 1 }) || unsaved.contains(true) && t - savedAt > 5 { savedAt = t; save(s, &unsaved) }
            if s.printed != printed {
                let r = s.object("printer", ["since": s.printed < printed ? 0 : printed])
                printed = s.printed
                onPrinted?(Array((r["text"] as? String ?? "").utf8))
            }

            if why == .debugger {
                let reason = s.object("stop_reason")
                condition.lock(); paused = true; stopped = reason; let agent = agentRun != nil; condition.unlock()
                if agent { finishAgentRun(reason) }
                onStop?(reason, agent)
                continue
            }
            if let run, s.now >= run.end { finishAgentRun(nil) }

            // Keeping time: by the clock, leaning on how much sound is waiting.
            if t - measured.wall > 0.5 {
                let speed = Double(s.now &- measured.cycles) / hz / (t - measured.wall)
                condition.lock(); state.speed = speed; condition.unlock()
                measured = (t, s.now)
            }
            if fast { due = t; last = s.now; continue }
            var step = Double(s.now &- last) / hz
            last = s.now
            if audio.started { step *= 1 + min(0.01, max(-0.01, (audio.waiting - 0.07) * 0.2)) }
            due += step
            let wait = due - CACurrentMediaTime()
            if wait > 0.0005 { Thread.sleep(forTimeInterval: wait) } else if wait < -0.25 { due = CACurrentMediaTime() }
        }
    }

    private func noteWrites(_ s: Msx, _ writes: inout [UInt32], _ at: inout [Double], _ unsaved: inout [Bool]) {
        for d in 0..<4 {
            let w = s.writes(d)
            if w != writes[d] { at[d] = CACurrentMediaTime(); unsaved[d] = true }
            writes[d] = w
        }
    }
    private func save(_ s: Msx, _ unsaved: inout [Bool]) {
        for d in 0..<4 where unsaved[d] {
            unsaved[d] = false
            save(s, d)
        }
    }
    private func save(_ s: Msx, _ d: Int) {
        condition.lock(); let u = files[d]; condition.unlock()
        guard let u else { return }
        let r = Result {
            if d > 1 { try s.ram(slot: d - 2).write(to: u, options: .atomic) } else { _ = try s.command("disc", ["drive": Machine.drive(d), "do": "save", "path": u.path]) }
        }
        if case .failure(let e) = r { onDiscSaved?(u, e) } else { onDiscSaved?(u, nil) }
    }

    // MARK: What agents do to discs

    /// Where the discs were kept when each snapshot was taken. (Only used on the emulation thread.)
    private var filesThen: [String: [URL?]] = [:]
    /// A drive as the core has it, from 0.
    static func drive(_ v: Any?) -> Int { ["B", "B:", "2"].contains("\(v ?? "")".uppercased()) ? 1 : 0 }
    /// What's been written to a disc in the last moment, before something else goes in. (On the emulation thread.)
    func keep(_ s: Msx, _ d: Int) { if s.writes(d) > 0 { save(s, d) } }
    /// A command from an agent, or the Discs window. If it leaves something else in a drive, the file that was there isn't its to write to:
    /// that's somebody's disc. Says which drives those were.
    func command(_ name: String, _ a: [String: Any]) throws -> (result: Any, gone: [Int]) {
        try ask { [self] s in
            let now = { condition.lock(); defer { condition.unlock() }; return files }(), snapshot = a["name"] as? String ?? "snapshot"
            var gone: [Int] = switch (name, a["do"] as? String) {
            case ("disc", "eject"), ("disc", "blank"): [Self.drive(a["drive"])]
            case ("cartridge", "eject"): [(a["slot"] as? Int ?? 1) == 2 ? 3 : 2]
            case ("cartridge", "sound"): [(a["slot"] as? Int ?? 1) == 2 ? 3 : 2]
            // (The discs are put back as they were, which may not be the ones that are in.)
            case ("restore", _): filesThen[snapshot].map { then in now.indices.filter { d in then[d] != now[d] } } ?? []
            default: []
            }
            gone = gone.filter { now.indices.contains($0) && now[$0] != nil }
            for d in gone { keep(s, d) }
            let r = try s.command(name, a)
            if name == "keep" { filesThen[snapshot] = now }
            // (What's put on a disc or taken off it from here isn't noticed as the MSX's own writing is.)
            if name == "disc", ["add", "delete"].contains(a["do"] as? String ?? "") { save(s, Self.drive(a["drive"])) }
            for d in gone { setFile(d, nil) }
            return (r, gone)
        }
    }

    private func publish(_ s: Msx, fresh: Bool, lights: Lights? = nil, hurrying: Bool = false) {
        let p = fresh ? s.picture() : nil
        condition.lock(); defer { condition.unlock() }
        if let p { state.picture = p }
        state.now = s.now
        state.hz = s.hz
        if let lights { state.lights = lights }
        state.crashed = s.isCrashed
        state.printed = s.printed
        state.hurrying = hurrying
    }
}
