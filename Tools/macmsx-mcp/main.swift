import Foundation
import MsxAgent
import MsxKit

let help = """
macmsx-mcp: MacMSX for AI agents (MCP) and editors (DAP), over standard input and output.

  macmsx-mcp --attach        Drive the MSX in the MacMSX window (the app must be open)
  macmsx-mcp                 Drive an MSX of its own, without a window
  macmsx-mcp --dap           Be a debug adapter, for VS Code and other editors
  macmsx-mcp --dap --attach  …debugging in the MacMSX window
"""

let arguments = Array(CommandLine.arguments.dropFirst())
func fail(_ s: String) -> Never { FileHandle.standardError.write(Data((s + "\n").utf8)); exit(1) }

if arguments.contains("--help") || arguments.contains("-h") {
    print(help)
} else if arguments.contains("--attach"), arguments.contains("--dap") {
    do { try DAPRelay.run() } catch { fail(error.localizedDescription) }
} else if arguments.contains("--attach") {
    MCPServer(tools: AppConnection(), instructions: agentInstructions).run()
} else {
    do {
        let machine = try HeadlessMachine(roms: AgentPaths.rom("roms.zip").flatMap { try? Data(contentsOf: $0) } ?? { fail("Can’t find the MSX’s ROMs.") }())
        _ = try machine.advance(seconds: 3, input: nil)
        if arguments.contains("--dap") {
            DAPServer(machine: machine).run()
        } else {
            MCPServer(tools: MsxTools(machine: machine), instructions: agentInstructions).run()
        }
    } catch { fail(error.localizedDescription) }
}
