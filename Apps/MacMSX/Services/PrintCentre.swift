import Foundation
import MsxKit
import Observation

/// Everything the MSX has printed, on paper.
@MainActor @Observable
final class PrintCentre {
    static let shared = PrintCentre()
    private(set) var bytes: [UInt8] = []
    private(set) var pages = Printout([])
    var settings = PrintSettings() { didSet { lay() } }
    @ObservationIgnored private var laying = false
    /// The MSX's own characters, by their Unicode.
    @ObservationIgnored let font: [UInt32: [UInt8]] = {
        guard let s = try? AppSettings.makeMsx(), let sets = try? Msx.command("characters") as? [String], let names = sets.first else { return [:] }
        // (The BIOS says where they are, at $0004.)
        let at = s.peek(4, 2), d = s.peek(UInt32(at[0]) | UInt32(at[1]) << 8, 2048)
        var f: [UInt32: [UInt8]] = [:]
        for (code, c) in names.unicodeScalars.enumerated() where f[c.value] == nil && code < 256 { f[c.value] = Array(d[(code * 8)..<(code * 8 + 8)]) }
        return f
    }()

    func print(_ b: [UInt8]) {
        bytes += b
        bytes.removeFirst(max(0, bytes.count - 4_000_000))
        guard !laying else { return }
        laying = true
        Task { try? await Task.sleep(for: .milliseconds(120)); laying = false; lay() }
    }
    private func lay() { pages = Printout(bytes, settings: settings) }
    func clear() { bytes = []; lay() }

    var pdf: Data { pages.pdf(font: font, title: "Printed by MacMSX") }
    func exportPDF() {
        Platform.save(as: "Printout.pdf") { [self] u in
            do { try pdf.write(to: u) } catch { Machine.shared.error = error.localizedDescription }
        }
    }
}
