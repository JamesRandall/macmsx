import Foundation
import Observation

/// Adding ROMs, and what came of it.
@MainActor @Observable
final class ROMAdder {
    static let shared = ROMAdder()
    private(set) var report: ROMs.Report?
    private(set) var adding = false
    private(set) var times = 0

    @discardableResult
    func add(_ urls: [URL]) async -> ROMs.Report {
        adding = true
        let r = await ROMs.shared.add(urls)
        (adding, report) = (false, r)
        times += 1
        return r
    }
    func clear() { report = nil }
}
