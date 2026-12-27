import AppKit
import MsxAgent
import MsxKit
import SwiftUI
import UniformTypeIdentifiers

/// The MSX in the window: what the menus, toolbar, library and agents all
/// work.
@MainActor @Observable
final class Machine {
    static let shared = Machine()

    /// Something put in it: a tape, a disc or a cartridge.
    struct Media: Equatable {
        var url: URL
        /// Where changes to it go, if that's not where it came from.
        var file: URL
        @MainActor var title: String { GameLibrary.shared.title(for: url) }
    }

    @ObservationIgnored private(set) var host: EmulatorHost?
    /// How many times it's been switched on.
    private(set) var timesOn = 0
    private(set) var isOn = false
    /// What was last started.
    private(set) var program: URL?
    private(set) var tape: Media?
    private(set) var discs: [Media?] = [nil, nil]
    /// In its two slots, with what the core says of them.
    private(set) var cartridges: [Media?] = [nil, nil]
    private(set) var slots: [JSON?] = [nil, nil]
    /// How it's set up, as the core has it: which MSX, what it can do, and whose ROMs.
    private(set) var fitted: JSON = [:]
    /// The program's stopped for good, or it's lost.
    private(set) var crashed = false
    private(set) var hiddenLayers = 0
    private(set) var mutedVoices = 0
    /// The MSX has the Mac's mouse.
    var mouseCaptured = false
    /// The ROMs it was switched on with, by their files.
    private(set) var fittedROMs: [String] = []
    private(set) var isPAL = false
    private(set) var paused = false
    private(set) var fullSpeed = false
    /// Why the debugger stopped it, while it's stopped.
    private(set) var stopReason: String?
    private(set) var stopNumber = 0
    private(set) var recording: URL?
    @ObservationIgnored private var recorder: VideoRecorder?
    var error: String?
    /// A passing message over the picture.
    private(set) var notice: String?
    var showingTimeline = false
    private(set) var lights: Lights = []
    private(set) var hurrying = false
    private(set) var speed = 0.0
    /// Goes up when a tape or disc is changed, by anyone.
    private(set) var mediaNumber = 0
    @ObservationIgnored private var timer: Timer?
    @ObservationIgnored private var pausedByBackground = false
    @ObservationIgnored let debugger = DebuggerModel()

    nonisolated static let tapeTypes = ["cas", "tsx", "wav"], discTypes = ["dsk", "di1", "di2"], cartridgeTypes = ["rom", "mx1", "mx2"], programTypes = ["bas", "bin", "asm", "z80", "s", "gen"]
    nonisolated static let stateType = "macmsxstate"
    nonisolated static let mediaTypes = discTypes + tapeTypes + cartridgeTypes + programTypes + ["zip"]
    nonisolated static func canOpen(_ u: URL) -> Bool { (mediaTypes + [stateType]).contains(u.pathExtension.lowercased()) || isFolder(u) }
    nonisolated static func isFolder(_ u: URL) -> Bool { (try? u.resourceValues(forKeys: [.isDirectoryKey]))?.isDirectory == true && u.pathExtension != stateType }

    /// It has a BASIC, which tapes need too.
    var hasBasic: Bool { fitted["basic"] as? Bool ?? true }
    var hasDiscs: Bool { fitted["discs"] as? Bool ?? true }
    /// MSX1, MSX2 or MSX2+.
    var model: String { fitted["name"] as? String ?? "MSX" }
    /// It's a Japanese one, with their keyboard and their characters.
    var isJapanese: Bool { fitted["japanese"] as? Bool ?? false }

    var title: String { program.map { GameLibrary.shared.title(for: $0) } ?? "MacMSX" }

    // MARK: On and off

    /// Switches it on, if it isn't.
    @discardableResult
    func switchOn() -> EmulatorHost? {
        if let host { return host }
        do {
            let s = AppSettings.shared
            let msx = try AppSettings.makeMsx()
            try msx.command("options", s.options)
            fitted = try msx.command("set_machine", s.machine) as? JSON ?? [:]
            let h = EmulatorHost(msx: msx)
            h.onStop = { r, agent in Task { @MainActor in Machine.shared.stopped(r, byAgent: agent) } }
            h.onDiscSaved = { u, e in Task { @MainActor in if let e { Machine.shared.error = "“\(u.lastPathComponent)” couldn’t be saved: \(e.localizedDescription)" } else { Machine.shared.mediaNumber += 1 } } }
            h.onPrinted = { b in Task { @MainActor in PrintCentre.shared.print(b) } }
            h.setFastLoading(s.fastLoading)
            fittedROMs = ROMs.shared.used.map(\.id)
            host = h
            isOn = true
            timesOn += 1
            paused = false
            stopReason = nil
            applyVolume()
            InputCenter.shared.attach(h)
            timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in MainActor.assumeIsolated { Machine.shared.tick() } }
            AppAgent.shared.start()
            return h
        } catch {
            self.error = error.localizedDescription
            return nil
        }
    }

    /// The window's closed. (What it was doing is lost, as on an MSX: states are only saved when asked.)
    func switchOff() {
        guard let h = host else { return }
        if recording != nil { toggleRecording() }
        h.shutDown()
        timer?.invalidate()
        host = nil
        InputCenter.shared.attach(nil)
        (isOn, program, tape, discs, cartridges, slots, stopReason, notice, lights, crashed) = (false, nil, nil, [nil, nil], [nil, nil], [nil, nil], nil, nil, [], false)
        (hiddenLayers, mutedVoices) = (0, 0)
    }

    func optionsChanged() {
        let o = AppSettings.shared.options
        host?.send { _ = try? $0.command("options", o) }
        host?.setFastLoading(AppSettings.shared.fastLoading)
        InputCenter.shared.update()
    }
    /// Different hardware: it starts again.
    func hardwareChanged() {
        guard let h = host else { return }
        let m = AppSettings.shared.machine
        self.do { fitted = try h.ask { try $0.command("set_machine", m) as? JSON ?? [:] } }
        fittedROMs = ROMs.shared.used.map(\.id)
        program = nil
        resume()
        debugger.changed()
    }
    /// The ROMs that would be in it if it were switched on now aren't the ones that are.
    var wantsNewROMs: Bool { isOn && fittedROMs != ROMs.shared.used.map(\.id) }
    func applyVolume() {
        let s = AppSettings.shared
        host?.audio.setVolume(s.muted ? 0 : Float(s.volume))
    }

    func hide(layers: Int) { hiddenLayers = layers; host?.send { _ = try? $0.command("options", ["hiddenLayers": layers]) } }
    func mute(voices: Int) { mutedVoices = voices; host?.send { _ = try? $0.command("options", ["mutedVoices": voices]) }; debugger.changed() }

    private func tick() {
        guard let p = host?.published else { return }
        let l = paused ? [] : p.lights.subtracting([.loading])
        if lights != l { lights = l }
        if hurrying != (p.hurrying && !paused) { hurrying = p.hurrying && !paused }
        if isPAL != p.picture.isPAL { isPAL = p.picture.isPAL }
        if crashed != p.crashed { crashed = p.crashed }
        let v = paused ? 0 : (p.speed * 20).rounded() / 20
        if speed != v { speed = v }
    }

    private func `do`(_ body: () throws -> Void) {
        do { try body() } catch { self.error = error.localizedDescription }
    }

    func say(_ s: String) {
        notice = s
        Task { try? await Task.sleep(for: .seconds(1.8)); if notice == s { notice = nil } }
    }

    // MARK: Tapes, discs, cartridges and programs

    /// Opens a file, as a double-click or a drop does.
    func open(_ u: URL) {
        Windows.open(.console)
        self.do {
            if u.pathExtension.lowercased() == Self.stateType { try loadState(u); return }
            _ = try start(u)
        }
    }

    /// Assembles it, and stops at its first instruction.
    func debug(_ u: URL) {
        Windows.open(.console)
        self.do { _ = try start(u, more: ["stopAtStart": true]) }
        Windows.open(.debugger)
    }

    /// Discs that can't be written where they are have a copy that can.
    private func workingFile(_ u: URL, _ look: JSON) -> URL {
        guard look["kind"] as? String == "disc", !Self.isFolder(u) else { return u }
        if u.pathExtension.lowercased() != "zip", FileManager.default.isWritableFile(atPath: u.path), !u.path.hasPrefix(Bundle.main.bundlePath) { return u }
        return AppSettings.folder("Discs").appendingPathComponent(u.deletingPathExtension().lastPathComponent + ".dsk")
    }
    /// Where what a cartridge keeps is kept.
    private func saveFile(_ c: JSON) -> URL { AppSettings.folder("Saves").appendingPathComponent("\((c["name"] as? String ?? "Cartridge").replacingOccurrences(of: "/", with: "-")) \(c["id"] as? String ?? "").sav") }

    /// Puts a file in and (unless told not to) starts it. Says what it was.
    @discardableResult
    func start(_ u: URL, run: Bool = true, drive: Int = 0, slot: Int = 1, more: JSON = [:]) throws -> Any {
        let e = u.pathExtension.lowercased()
        guard e != Self.stateType else { try loadState(u); return ["kind": "state", "name": u.lastPathComponent] }
        guard FileManager.default.isReadableFile(atPath: u.path) else { throw MsxError("“\(u.lastPathComponent)” can’t be read.") }
        // (Whatever's wrong with it is said before anything's disturbed. Source is looked at when it's assembled.)
        let look = try Msx.command("look", ["path": u.path].merging(more.filter { $0.key == "member" || $0.key == "mapper" }) { a, _ in a }) as? JSON ?? [:]
        guard let h = switchOn() else { throw MsxError(error ?? "The MSX couldn’t start.") }
        let file = workingFile(u, look)
        let from = file != u && FileManager.default.fileExists(atPath: file.path) ? file : u
        let hardware = run ? AppSettings.shared.machine : nil, options = AppSettings.shared.options
        var a = more.merging(["path": from.path, "start": run, "drive": Self.drive(drive), "slot": slot]) { x, _ in x }
        if let id = look["id"] as? String, a["mapper"] == nil, let m = AppSettings.shared.mappers[id] { a["mapper"] = m }
        // (What's saved to a folder that's standing in for a disc has nowhere to go.)
        if Self.isFolder(u) { a["protected"] = true }
        // (An editor has its breakpoints to set first, so it's paused before it can run at all.)
        let held = more["paused"] as? Bool ?? false
        let saves = { [self] (c: JSON) in saveFile(c) }
        let r = try h.ask { s -> JSON in
            try s.command("options", options)
            // (A state can have changed everything. This does nothing if one hasn't.)
            if let hardware { try s.command("set_machine", hardware) }
            let r = try s.command("open", a) as? JSON ?? [:]
            if held { h.isPaused = true }
            if r["kind"] as? String == "disc" { h.setFile(drive, Self.isFolder(u) ? nil : file) }
            Self.fit(s, h, saves)
            return r
        }
        let kind = r["kind"] as? String ?? ""
        switch kind {
        case "tape": tape = Media(url: u, file: u)
        case "disc":
            discs[drive] = Media(url: u, file: file)
            // The first time a disc's used, it's kept as it was, in case what's written to it is regretted.
            if file == u, !Self.isFolder(u) {
                let b = AppSettings.folder("Original Discs").appendingPathComponent(u.lastPathComponent)
                if !FileManager.default.fileExists(atPath: b.path) { try? FileManager.default.copyItem(at: u, to: b) }
            }
        default: break
        }
        lookInside()
        if (r["slot"] as? Int).map({ slots[$0 - 1] != nil }) == true, let n = r["slot"] as? Int { cartridges[n - 1] = Media(url: u, file: u) }
        if run {
            program = u
            GameLibrary.shared.played(u, kind: kind)
            if held { sync() } else { resume() }
        }
        AppSettings.shared.remember(u)
        NSDocumentController.shared.noteNewRecentDocumentURL(u)
        mediaNumber += 1
        debugger.changed()
        return r
    }
    /// Gives cartridges that keep things what they last kept, on the emulation thread before they've run.
    nonisolated private static func fit(_ s: Msx, _ h: EmulatorHost, _ file: (JSON) -> URL) {
        for (n, c) in (s.object("status")["cartridges"] as? [Any] ?? []).enumerated() {
            guard let c = c as? JSON, c["battery"] as? Bool == true else { h.setFile(2 + n, nil); continue }
            let u = file(c)
            if s.ram(slot: n).allSatisfy({ $0 == 0 || $0 == 0xFF }), let d = try? Data(contentsOf: u) { s.loadRAM(slot: n, d) }
            h.setFile(2 + n, u)
        }
    }
    /// What the core has in now: starting one thing can take out another.
    private func lookInside() {
        guard let s = try? host?.ask({ Box($0.object("status")) }).value else { return }
        fitted = s["machine"] as? JSON ?? [:]
        slots = (s["cartridges"] as? [Any] ?? []).map { $0 as? JSON }
        for n in 0..<2 where slots.count > n && slots[n] == nil { cartridges[n] = nil }
        for (n, there) in (s["discs"] as? [Bool] ?? []).enumerated() where !there { discs[n] = nil }
        if (s["tape"] as? JSON)?["tape"] as? Bool == false { tape = nil }
    }

    /// Puts something in without starting it, for the next side or the save disc.
    func insert(_ u: URL, drive: Int = 0, slot: Int = 1) {
        Windows.open(.console)
        self.do { _ = try start(u, run: false, drive: drive, slot: slot); say("Put in \(GameLibrary.shared.title(for: u))") }
    }

    private func choose(_ types: [String], _ message: String) -> URL? {
        let p = NSOpenPanel()
        p.allowedContentTypes = types.compactMap { UTType(filenameExtension: $0) }
        p.message = message
        return p.runModal() == .OK ? p.url : nil
    }
    func openFile() { if let u = choose(Self.mediaTypes + [Self.stateType], "Choose a cartridge, disc, tape or program") { open(u) } }
    func insertTape() { if let u = choose(Self.tapeTypes + ["zip"], "Choose the tape to put in") { insert(u) } }
    nonisolated static func drive(_ n: Int) -> String { n == 0 ? "A" : "B" }
    func insertDisc(_ drive: Int) { if let u = choose(Self.discTypes + ["zip"], "Choose the disc for drive \(Self.drive(drive))") { insert(u, drive: drive) } }

    /// The other sides of a game that has several, beside this one.
    func otherSides(_ m: Media?) -> [URL] {
        guard let u = m?.url else { return [] }
        let name = { (u: URL) in u.deletingPathExtension().lastPathComponent.replacingOccurrences(of: #"(side|tape|part|disc|disk) ?([a-d]|\d)\b"#, with: "#", options: [.regularExpression, .caseInsensitive]) }
        guard name(u).contains("#") else { return [] }
        let l = (try? FileManager.default.contentsOfDirectory(at: u.deletingLastPathComponent(), includingPropertiesForKeys: nil)) ?? []
        return l.filter { $0.pathExtension.lowercased() == u.pathExtension.lowercased() && name($0) == name(u) }.sorted { $0.path < $1.path }
    }

    /// Works the tape deck: play, stop, rewind, seek…
    func deck(_ what: String, _ a: JSON = [:]) {
        guard let h = switchOn() else { return }
        self.do {
            _ = try h.ask { try $0.command("tape", a.merging(["do": what]) { x, _ in x }) }
            if what == "eject" || what == "record" { tape = nil }
            mediaNumber += 1
        }
    }
    /// What's been recorded becomes a tape in a file.
    func saveRecording() {
        let p = NSSavePanel()
        p.allowedContentTypes = [UTType(filenameExtension: "tsx")].compactMap(\.self)
        p.nameFieldStringValue = "My Tape.tsx"
        guard p.runModal() == .OK, let u = p.url else { return }
        deck("finish", ["path": u.path])
        if error == nil { tape = Media(url: u, file: u) }
    }

    func ejectDisc(_ drive: Int) {
        guard let h = host else { return }
        self.do {
            _ = try h.ask { s in _ = try s.command("disc", ["drive": Self.drive(drive), "do": "eject"]); h.setFile(drive, nil) }
            discs[drive] = nil
            mediaNumber += 1
        }
    }
    /// A new, formatted disc, in a file. What sort goes by its name.
    func newDisc(_ drive: Int) {
        let p = NSSavePanel()
        p.allowedContentTypes = [UTType(filenameExtension: "dsk")].compactMap(\.self)
        p.nameFieldStringValue = "My Disc.dsk"
        p.message = "Where the new disc’s kept. It’s formatted, and holds 720K."
        guard p.runModal() == .OK, let u = p.url else { return }
        self.do {
            try Msx.command("new_disc", ["path": u.path, "format": "720"])
            _ = try start(u, run: false, drive: drive)
            say("A new disc’s in drive \(Self.drive(drive))")
        }
    }

    func insertCartridge(_ slot: Int = 1) {
        guard let u = choose(Self.cartridgeTypes + ["zip"], slot == 1 ? "Choose the cartridge to plug in" : "Choose the cartridge for the second slot") else { return }
        if slot == 1 { return open(u) }
        Windows.open(.console)
        // (The second one's for what goes with a game, so whatever's in the first starts again with it.)
        self.do { _ = try start(u, run: false, slot: slot); say("Plugged in \(GameLibrary.shared.title(for: u))"); powerCycle() }
    }
    /// (The MSX is switched off to pull one out, as it ought to be.)
    func ejectCartridge(_ slot: Int = 1) { cartridge(slot, ["do": "eject"]) }
    /// Konami's Sound Cartridge, that games on disc use for its sound and its memory.
    func plugInSoundCartridge() { cartridge(2, ["do": "sound"]) }
    private func cartridge(_ slot: Int, _ a: JSON) {
        guard let h = host else { return }
        self.do {
            let saves = { [self] (c: JSON) in saveFile(c) }
            _ = try h.ask { s in _ = try s.command("cartridge", a.merging(["slot": slot]) { x, _ in x }); Self.fit(s, h, saves) }
            if a["do"] as? String == "eject" { cartridges[slot - 1] = nil; if slot == 1 { program = nil } }
            lookInside()
            mediaNumber += 1
            resume()
        }
    }
    /// What kind of cartridge it is, for one that MacMSX has got wrong: remembered for the next time. Nothing's MacMSX's own idea.
    func setMapper(_ slot: Int, _ mapper: String?) {
        guard let id = slots[slot - 1]?["id"] as? String, let u = cartridges[slot - 1]?.url else { return }
        AppSettings.shared.mappers[id] = mapper
        self.do { _ = try start(u, run: slot == 1, slot: slot); if slot == 2 { powerCycle() } }
    }
    /// Gives the Mac its mouse back.
    func releaseMouse() {
        func free(_ v: NSView) { (v as? ScreenMTKView)?.isCaptured = false; v.subviews.forEach(free) }
        for w in NSApp.windows { w.contentView.map(free) }
        InputCenter.shared.releaseKeys()
    }
    func reset() { host?.send { _ = try? $0.command("reset") }; resume(); say("Reset") }
    func powerCycle() { let o = AppSettings.shared.options; host?.send { _ = try? $0.command("options", o); _ = try? $0.command("power_cycle") }; resume(); say("Off and on again") }

    // MARK: Text

    /// Types what's on the clipboard.
    func paste() {
        guard let s = NSPasteboard.general.string(forType: .string), !s.isEmpty else { return }
        type(s)
    }
    func type(_ s: String) { host?.send { _ = try? $0.command("type", ["text": s]) } }
    func stopTyping() { host?.send { _ = try? $0.command("stop_typing") } }
    /// Copies the words on the screen.
    func copyText() {
        guard let h = host, let t = try? h.ask({ $0.object("screen_text")["text"] as? String ?? "" }) else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(t, forType: .string)
        say("Copied the text")
    }

    // MARK: Running

    func togglePause() { if paused { resume() } else { pause() } }
    func pause() { host?.isPaused = true; paused = true; debugger.changed() }
    func resume() {
        paused = false
        stopReason = nil
        host?.isPaused = false
        debugger.changed()
    }
    func toggleSpeed() { fullSpeed.toggle(); host?.isUnlimited = fullSpeed }
    /// Debuggers attached from outside, which show where it stopped themselves.
    @ObservationIgnored var debuggers = 0
    private func stopped(_ r: JSON, byAgent: Bool) {
        paused = true
        stopReason = r["text"] as? String ?? "Stopped"
        stopNumber += 1
        debugger.changed(follow: true)
        if r["kind"] as? String == "breakpoint", !byAgent, debuggers == 0 { Windows.open(.debugger) }
    }
    /// It was stopped or set going by someone else (an agent).
    func sync() {
        lookInside()
        paused = host?.isPaused ?? false
        if !paused { stopReason = nil }
        mediaNumber += 1
        debugger.changed(follow: paused)
    }

    func background(_ away: Bool) {
        guard AppSettings.shared.pauseInBackground, isOn else { return }
        if away, !paused { pausedByBackground = true; pause() } else if !away, pausedByBackground { pausedByBackground = false; resume() }
    }

    func rewind(_ seconds: Double) {
        guard let h = host else { return }
        self.do { _ = try h.ask { try $0.command("rewind", ["seconds": seconds]) }; say("Back \(Int(seconds)) second\(seconds == 1 ? "" : "s")"); debugger.changed(follow: true) }
    }

    // MARK: States

    private static func key(_ u: URL?) -> String { u?.deletingPathExtension().lastPathComponent ?? "BASIC" }
    private func stateFolder(_ key: String) -> URL { AppSettings.folder("States/\(key)") }
    private func saveState(_ u: URL) throws {
        guard let h = host else { return }
        let state = try h.ask { $0.saveState() }
        let info: JSON = ["program": program?.path ?? "", "tape": tape?.url.path ?? "", "discs": discs.map { $0?.url.path ?? "" }, "cartridges": cartridges.map { $0?.url.path ?? "" }, "machine": try h.ask { Self.setup($0) }, "title": title, "date": Date().timeIntervalSince1970,
                                   "picture": h.published.picture.television?.png?.base64EncodedString() ?? "", "state": state.count]
        // A line of JSON about it, then the state.
        var d = try JSONSerialization.data(withJSONObject: info)
        d.append(0x0A)
        d.append(try (state as NSData).compressed(using: .lz4) as Data)
        try d.write(to: u, options: .atomic)
    }

    private func loadState(_ u: URL) throws {
        var d = try Data(contentsOf: u)
        guard d.first == UInt8(ascii: "{"), let nl = d.firstIndex(of: 0x0A) else { throw MsxError("That isn’t a MacMSX state.") }
        let info = try JSONSerialization.jsonObject(with: d[..<nl]) as? JSON ?? [:]
        d = try (Data(d[(nl + 1)...]) as NSData).decompressed(using: .lz4) as Data
        guard let h = switchOn() else { return }
        // The same sort of machine, for now, and what was in it, if that isn't in already.
        if let m = info["machine"] as? JSON { _ = try h.ask { try $0.command("set_machine", m) } }
        let put = { [self] (p: String?, now: URL?, drive: Int, slot: Int) throws in
            guard let p, !p.isEmpty, p != now?.path else { return }
            guard FileManager.default.fileExists(atPath: p) else { throw MsxError("This state needs “\((p as NSString).lastPathComponent)”, which isn’t where it was.") }
            _ = try start(URL(fileURLWithPath: p), run: false, drive: drive, slot: slot)
        }
        for (i, p) in (info["cartridges"] as? [String] ?? []).prefix(2).enumerated() { if p.isEmpty { if slots[i] != nil { ejectCartridge(i + 1) } } else { try put(p, cartridges[i]?.url, 0, i + 1) } }
        try put(info["tape"] as? String, tape?.url, 0, 1)
        for (i, p) in (info["discs"] as? [String] ?? []).prefix(2).enumerated() { try put(p, discs[i]?.url, i, 1) }
        let state = d
        try h.ask { try $0.loadState(state) }
        if let p = info["program"] as? String { program = p.isEmpty ? nil : URL(fileURLWithPath: p) }
        lookInside()
        mediaNumber += 1
        debugger.changed(follow: true)
    }
    /// What the core has to be told to be the same machine again.
    nonisolated private static func setup(_ s: Msx) -> JSON { s.object("machine").filter { ["machine", "region", "system", "ram", "drives", "music"].contains($0.key) } }

    func quickURL(_ slot: Int) -> URL { stateFolder(Self.key(program)).appendingPathComponent("Quick \(slot).\(Self.stateType)") }
    func quickSave(_ slot: Int = 1) { self.do { try saveState(quickURL(slot)); say("Saved\(slot > 1 ? " in slot \(slot)" : "")") } }
    func quickLoad(_ slot: Int = 1) {
        guard FileManager.default.fileExists(atPath: quickURL(slot).path) else { return say("Nothing’s been saved\(slot > 1 ? " in slot \(slot)" : "") yet") }
        self.do { try loadState(quickURL(slot)); say("Loaded") }
    }
    func saveStateAs() {
        guard host != nil else { return }
        let p = NSSavePanel()
        p.allowedContentTypes = [UTType(filenameExtension: Self.stateType)].compactMap(\.self)
        p.nameFieldStringValue = "\(title).\(Self.stateType)"
        guard p.runModal() == .OK, let u = p.url else { return }
        self.do { try saveState(u) }
    }
    func loadStateFrom() { if let u = choose([Self.stateType], "Choose a state") { open(u) } }

    // MARK: Pictures and movies

    private func newFile(_ kind: String, _ ext: String) -> URL {
        let f = Date.now.formatted(.iso8601.year().month().day().time(includingFractionalSeconds: false).timeSeparator(.omitted)).replacingOccurrences(of: "T", with: " at ")
        let folder = AppSettings.isSelfTest ? AppSettings.folder : URL.picturesDirectory.appendingPathComponent("MacMSX")
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return folder.appendingPathComponent("\(title.replacingOccurrences(of: "/", with: "-")) \(kind) \(f).\(ext)")
    }
    func screenshot() {
        guard let png = host?.published.picture.television?.png else { return }
        let u = newFile("Screenshot", "png")
        self.do { try png.write(to: u); say("Saved to Pictures ▸ MacMSX") }
    }
    func copyScreenshot() {
        guard let i = host?.published.picture.television else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([NSImage(cgImage: i, size: .zero)])
        say("Copied")
    }
    func toggleRecording() {
        if let r = recorder {
            host?.setRecorder(nil)
            (recorder, recording) = (nil, nil)
            Task { do { try await r.finish(); say("Saved to Pictures ▸ MacMSX") } catch { self.error = error.localizedDescription } }
        } else {
            self.do {
                guard let p = host?.published else { return }
                let r = try VideoRecorder(url: newFile("Movie", "mp4"), hz: p.hz)
                (recorder, recording) = (r, r.url)
                host?.setRecorder(r)
            }
        }
    }
}

/// The app's windows, opened from anywhere.
@MainActor
enum Windows {
    enum ID: String, CaseIterable {
        case welcome, console, library, tape, disc, hardware, roms, printer, basic, debugger, video, chips, agentSetup = "mcp-setup", agentLog = "mcp-log", whatsNew = "whats-new"
    }
    static var action: OpenWindowAction?
    static var dismiss: DismissWindowAction?
    static func adopt(_ open: OpenWindowAction, _ dismiss: DismissWindowAction) {
        let first = action == nil
        (action, self.dismiss) = (open, dismiss)
        if first { Task { AppDelegate.ready() } }
    }
    static func open(_ id: ID) {
        action?(id: id.rawValue)
        NSApp.activate()
    }
}
