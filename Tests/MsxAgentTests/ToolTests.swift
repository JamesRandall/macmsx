import Foundation
import MsxKit
import Testing
@testable import MsxAgent

private let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

private func tools() throws -> MsxTools {
    MsxTools(machine: try HeadlessMachine(roms: try Data(contentsOf: root.appendingPathComponent("resources/roms/roms.zip"))))
}
private func text(_ r: [String: Any]) -> String {
    (r["content"] as? [[String: Any]] ?? []).compactMap { $0["text"] as? String }.joined()
}

@Test func everyToolHasAGoodSchema() throws {
    let l = try tools().toolList
    #expect(Set(l.map { $0["name"] as! String }).count == l.count)
    #expect(JSONSerialization.isValidJSONObject(l))
    for t in l {
        let s = t["inputSchema"] as! [String: Any], p = s["properties"] as! [String: Any]
        for r in s["required"] as! [String] { #expect(p[r] != nil, "\(t["name"]!) requires \(r)") }
    }
}

@Test func debugsAProgram() throws {
    let t = try tools()
    #expect(text(t.call("run", ["seconds": 2])).contains("frame"))
    let code = "main: ld b, 0\nloop: inc b\n jr loop"
    #expect(t.call("assemble", ["address": "$C800", "source": code, "write": true])["isError"] == nil)
    _ = t.call("add_symbol", ["name": "loop", "address": 0xC802])
    _ = t.call("set_register", ["name": "pc", "value": "$C800"])
    _ = t.call("add_breakpoint", ["address": "loop", "condition": "b == 9"])
    #expect(text(t.call("continue", [:])).contains("Reached loop"))
    #expect(text(t.call("evaluate", ["expression": "b"])).contains("\"value\" : 9") || text(t.call("evaluate", ["expression": "b"])).contains("$0009"))
    #expect(text(t.call("disassemble", ["count": 1])).contains("inc"))
    #expect(t.call("step_back", ["count": 2])["isError"] == nil)
    #expect(text(t.call("evaluate", ["expression": "b"])).contains("8"))
    let shot = (t.call("screenshot", [:])["content"] as! [[String: Any]])[0]
    #expect(Data(base64Encoded: shot["data"] as! String)!.starts(with: [0x89, 0x50, 0x4E, 0x47]))
}

@Test func typesAndWritesBASIC() throws {
    let t = try tools()
    _ = t.call("run", ["seconds": 6])
    #expect(text(t.call("type_text", ["text": "PRINT 6*7\n"])).split(separator: "\n").contains { $0.trimmingCharacters(in: .whitespaces) == "42" })
    #expect(t.call("set_listing", ["text": "10 SC=99\n20 PRINT \"Over\":GOTO 20", "run": true])["isError"] == nil)
    _ = t.call("run", ["seconds": 6])
    #expect(text(t.call("read_screen", [:])).contains("Over"))
    #expect(text(t.call("basic_listing", [:])).contains("20 PRINT \"Over\":GOTO 20"))
    #expect(text(t.call("basic_variables", [:])).contains("\"SC\""))
    #expect(t.call("press_keys", ["keys": ["ctrl", "stop"]])["isError"] == nil)
}

@Test func mistakesAreExplained() throws {
    let t = try tools()
    for (n, a) in [("nope", [:]), ("press_keys", ["keys": ["fire"]]), ("open", [:]), ("open", ["path": "/nowhere.dsk"]), ("evaluate", ["expression": "1 +"])] as [(String, [String: Any])] {
        let r = t.call(n, a)
        #expect(r["isError"] as? Bool == true && !text(r).isEmpty, "\(n)")
    }
}

@Test func saysWhatCBIOSCannotDo() throws {
    let t = try tools(), program = root.appendingPathComponent("resources/programs/Round.bas").path
    _ = t.call("set_machine", ["system": "cbios"])
    let r = t.call("open", ["path": program])
    #expect(r["isError"] as? Bool == true && text(r).contains("BASIC"), "\(text(r))")
    #expect(t.call("open", ["path": root.appendingPathComponent("resources/programs/Gannet.asm").path])["isError"] == nil)
}
