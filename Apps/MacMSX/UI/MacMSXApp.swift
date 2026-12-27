import MsxKit
import SwiftUI

@main
struct MacMSXApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
    @State private var machine = Machine.shared
    private let first = LaunchScreen.atLaunch

    var body: some Scene {
        Window(WelcomeScreen.title, id: "welcome") { WelcomeScreen().modifier(WindowActions()) }
            .windowResizability(.contentSize).windowStyle(.hiddenTitleBar)
            .defaultLaunchBehavior(first == .welcome ? .presented : .suppressed).restorationBehavior(.disabled)
            .windowBackgroundDragBehavior(.enabled)
        Window("MacMSX", id: "console") { ConsoleWindow().modifier(WindowActions()) }
            .defaultSize(width: 960, height: 780)
            .defaultLaunchBehavior(first == .console ? .presented : .suppressed).restorationBehavior(.disabled)
            .commands { MachineCommands(machine: machine) }
        Window("Game Library", id: "library") { GameLibraryView().modifier(WindowActions()) }
            .defaultSize(width: 980, height: 700).defaultLaunchBehavior(first == .library ? .presented : .suppressed).restorationBehavior(.disabled)
        Window("Debugger", id: "debugger") { DebuggerWindow() }.tool(1120, 780)
        Window("Video Memory", id: "video") { VideoView() }.tool(960, 620)
        Window("Inside", id: "chips") { ChipsWindow() }.tool(1000, 660)
        Window("BASIC", id: "basic") { BasicWindow() }.tool(860, 600)
        Window("Tape Recorder", id: "tape") { TapeWindow() }.tool(470, 640)
        Window("Discs", id: "disc") { DiscWindow() }.tool(720, 480)
        Window("Print Centre", id: "printer") { PrintCentreWindow() }.tool(760, 720)
        Window("The Machine", id: "hardware") { HardwareView() }.windowResizability(.contentSize).tool(540, 600)
        Window("ROMs", id: "roms") { ROMsWindow() }.tool(640, 700)
        Window("Connect an AI Agent", id: "mcp-setup") { MCPSetupView() }.windowResizability(.contentSize).tool(600, 500)
        Window("Activity Log", id: "mcp-log") { AgentLogView() }.tool(820, 520)
        Window("What’s New", id: "whats-new") { WhatsNewView() }.tool(520, 560)
        Settings { SettingsView() }
    }
}

private extension Scene {
    /// A window opened when it's wanted.
    func tool(_ w: CGFloat, _ h: CGFloat) -> some Scene {
        defaultSize(width: w, height: h).defaultLaunchBehavior(.suppressed).restorationBehavior(.disabled).commandsRemoved()
    }
}

/// Lets the rest of the app open windows.
struct WindowActions: ViewModifier {
    @Environment(\.openWindow) private var open
    @Environment(\.dismissWindow) private var dismiss
    func body(content: Content) -> some View {
        content.onAppear { Windows.adopt(open, dismiss) }
    }
}

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private static var waiting: [URL] = []
    private static var isReady = false

    func applicationDidFinishLaunching(_ n: Notification) {
        NSApp.setActivationPolicy(.regular)
        NSWindow.allowsAutomaticWindowTabbing = false
        _ = Updates.shared
        WelcomeReturn.start()
        AppAgent.shared.start()
        // SwiftUI can leave out the first window when something else is in front.
        Task {
            try? await Task.sleep(for: .milliseconds(800))
            if !NSApp.windows.contains(where: { $0.isVisible && $0.styleMask.contains(.titled) }) { Self.openFirst() }
        }
        if WhatsNew.shouldShowOnLaunch() { Task { try? await Task.sleep(for: .milliseconds(500)); Windows.open(.whatsNew) } }
        if AppSettings.isSelfTest, ProcessInfo.processInfo.environment["MACMSX_AGENT_SOCKET"] == nil { SelfTest.start() }
    }
    func application(_ a: NSApplication, open urls: [URL]) {
        Self.waiting = urls
        if Self.isReady { Self.ready() }
    }
    /// Windows can be opened now.
    static func ready() {
        isReady = true
        let u = waiting
        waiting = []
        guard let f = u.first(where: Machine.canOpen) else { return }
        Task {
            Machine.shared.open(f)
            Windows.dismiss?(id: Windows.ID.welcome.rawValue)
        }
    }
    func applicationShouldHandleReopen(_ s: NSApplication, hasVisibleWindows v: Bool) -> Bool {
        if !v { Self.openFirst() }
        return !v
    }
    private static func openFirst() {
        Windows.open(LaunchScreen.preference == .library ? .library : LaunchScreen.preference == .console ? .console : .welcome)
    }
    func applicationWillTerminate(_ n: Notification) { Machine.shared.switchOff() }
}

struct MachineCommands: Commands {
    @Bindable var machine: Machine
    @State private var settings = AppSettings.shared
    @Environment(\.openWindow) private var open
    @Environment(\.dismissWindow) private var dismiss

    var body: some Commands {
        // (The menus are there even when no window is.)
        let _ = Windows.adopt(open, dismiss)
        CommandGroup(replacing: .appInfo) {
            Button("About MacMSX") { AboutPanel.show() }
            Button("Check for Updates…") { Updates.shared.check() }.disabled(!Updates.shared.isAvailable)
        }
        CommandGroup(replacing: .newItem) {
            Button("Open…") { machine.openFile() }.keyboardShortcut("o")
            Menu("Open Recent") {
                RecentItems(machine: machine)
                Divider()
                Button("Clear Menu") { settings.recent = [] }.disabled(settings.recent.isEmpty)
            }
            Button("Game Library") { Windows.open(.library) }.keyboardShortcut("l")
            Divider()
            Button("Put In a Tape…") { machine.insertTape() }.keyboardShortcut("t").disabled(!machine.isOn || !machine.hasBasic)
            Button("Put a Disc in Drive A…") { machine.insertDisc(0) }.disabled(!machine.isOn || !machine.hasDiscs)
            Button("Put a Disc in Drive B…") { machine.insertDisc(1) }.disabled(!machine.isOn || !machine.hasDiscs || settings.drives < 2)
            Menu("Cartridges") { CartridgeItems(machine: machine) }
            Button("New Disc…") { machine.newDisc(0) }.keyboardShortcut("n", modifiers: [.command, .shift]).disabled(!machine.isOn || !machine.hasDiscs)
            Menu("Eject") {
                Button("Tape") { machine.deck("eject") }.disabled(machine.tape == nil)
                Button("Drive A") { machine.ejectDisc(0) }.disabled(machine.discs[0] == nil)
                Button("Drive B") { machine.ejectDisc(1) }.disabled(machine.discs[1] == nil)
                Button("Slot 1") { machine.ejectCartridge(1) }.disabled(machine.slots[0] == nil)
                Button("Slot 2") { machine.ejectCartridge(2) }.disabled(machine.slots[1] == nil)
            }.disabled(!machine.isOn)
        }
        CommandGroup(replacing: .saveItem) {
            Button("Quick Save") { machine.quickSave() }.keyboardShortcut("s").disabled(!machine.isOn)
            Button("Quick Load") { machine.quickLoad() }.keyboardShortcut("s", modifiers: [.command, .option]).disabled(!machine.isOn)
            Menu("States") { StateItems(machine: machine) }.disabled(!machine.isOn)
            Divider()
            Button("Save Screenshot") { machine.screenshot() }.keyboardShortcut("s", modifiers: [.command, .shift]).disabled(!machine.isOn)
            Button("Copy Screenshot") { machine.copyScreenshot() }.keyboardShortcut("c", modifiers: [.command, .shift]).disabled(!machine.isOn)
            Button(machine.recording == nil ? "Record Movie" : "Stop Recording") { machine.toggleRecording() }.keyboardShortcut("r", modifiers: [.command, .shift]).disabled(!machine.isOn)
        }
        CommandGroup(replacing: .pasteboard) {
            Button("Cut") { NSApp.sendAction(#selector(NSText.cut(_:)), to: nil, from: nil) }.keyboardShortcut("x")
            // (On the MSX's window: the words on the screen, and typing.)
            Button("Copy") { NSApp.sendAction(#selector(NSText.copy(_:)), to: nil, from: nil) }.keyboardShortcut("c")
            Button("Paste") { NSApp.sendAction(#selector(NSText.paste(_:)), to: nil, from: nil) }.keyboardShortcut("v")
            Button("Select All") { NSApp.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: nil) }.keyboardShortcut("a")
            Divider()
            Button("Stop Typing") { machine.stopTyping() }.disabled(!machine.isOn)
        }
        CommandGroup(before: .toolbar) {
            DisplayItems()
            Divider()
            Button("Actual Size") { size(1) }.keyboardShortcut("1").disabled(!machine.isOn)
            Button("Double Size") { size(2) }.keyboardShortcut("2").disabled(!machine.isOn)
            Button("Triple Size") { size(3) }.keyboardShortcut("3").disabled(!machine.isOn)
            Divider()
        }
        CommandMenu("Machine") {
            Button(machine.paused ? "Resume" : "Pause") { machine.togglePause() }.keyboardShortcut("p").disabled(!machine.isOn)
            Toggle("Full Speed", isOn: Binding(get: { machine.fullSpeed }, set: { _ in machine.toggleSpeed() })).keyboardShortcut("f", modifiers: [.command, .shift]).disabled(!machine.isOn)
            Divider()
            Button("Back 5 Seconds") { machine.rewind(5) }.keyboardShortcut("[").disabled(!machine.isOn || !settings.rewindEnabled)
            Button("Rewind…") { Windows.open(.console); machine.showingTimeline = true }.keyboardShortcut("[", modifiers: [.command, .option]).disabled(!machine.isOn || !settings.rewindEnabled)
            Divider()
            Button("Reset") { machine.reset() }.keyboardShortcut("r").disabled(!machine.isOn)
            Button("Power Cycle") { machine.powerCycle() }.keyboardShortcut("r", modifiers: [.command, .option]).disabled(!machine.isOn)
            Divider()
            Button("Tape Recorder") { Windows.open(.tape) }.keyboardShortcut("t", modifiers: [.command, .option])
            Button("Discs") { Windows.open(.disc) }.keyboardShortcut("d", modifiers: [.command, .option])
            Button("Print Centre") { Windows.open(.printer) }.keyboardShortcut("p", modifiers: [.command, .option])
            Button("The Machine…") { Windows.open(.hardware) }.keyboardShortcut("h", modifiers: [.command, .shift])
            Button("ROMs") { Windows.open(.roms) }
            Divider()
            Toggle("Joystick on the Keyboard", isOn: Binding(get: { settings.keyboardJoystick }, set: { settings.keyboardJoystick = $0; InputCenter.shared.releaseKeys() })).keyboardShortcut("j")
            Toggle("Joystick in Port 2", isOn: Binding(get: { settings.swapJoysticks }, set: { settings.swapJoysticks = $0; InputCenter.shared.releaseKeys() })).keyboardShortcut("j", modifiers: [.command, .shift])
            Picker("Mouse", selection: Binding(get: { settings.mousePort }, set: { settings.mousePort = $0; machine.releaseMouse() })) { Text("Not Plugged In").tag(0); Text("In Port 1").tag(1); Text("In Port 2").tag(2) }
            Button("Release the Mouse") { machine.releaseMouse() }.keyboardShortcut("m", modifiers: [.command, .control]).disabled(!machine.mouseCaptured)
            Divider()
            Toggle("Load at Full Speed", isOn: Binding(get: { settings.fastLoading }, set: { settings.fastLoading = $0; machine.optionsChanged() }))
            Toggle("Mute", isOn: Binding(get: { settings.muted }, set: { settings.muted = $0; machine.applyVolume() })).keyboardShortcut("m", modifiers: [.command, .option])
        }
        CommandMenu("Debug") {
            Button("Debugger") { Windows.open(.debugger) }.keyboardShortcut("d").disabled(!machine.isOn)
            if machine.hasBasic { Button("BASIC") { Windows.open(.basic) }.keyboardShortcut("b").disabled(!machine.isOn) }
            Button("Inside the Machine") { Windows.open(.chips) }.keyboardShortcut("i", modifiers: [.command, .shift]).disabled(!machine.isOn)
            Button("Video Memory") { Windows.open(.video) }.keyboardShortcut("d", modifiers: [.command, .shift]).disabled(!machine.isOn)
            Divider()
            // (Their keys only work in the Debugger’s window. Here they’d be taken from the MSX, which has function keys of its own.)
            Group {
                Button("Step Over") { machine.debugger.step("over") }
                Button("Step Into") { machine.debugger.step("into") }
                Button("Step Out") { machine.debugger.step("out") }
                Button("Next Frame") { machine.debugger.step("frame") }
                Divider()
                Button("Step Back") { machine.debugger.goBack("back") }
                Button("Run Backwards to Breakpoint") { machine.debugger.goBack("reverse_continue") }
                Divider()
                Button("Load Symbols…") { machine.debugger.loadSymbols() }
            }.disabled(!machine.isOn)
        }
        CommandMenu("MCP") {
            Button("Connect an AI Agent…") { Windows.open(.agentSetup) }
            Button("Activity Log") { Windows.open(.agentLog) }
        }
        CommandGroup(replacing: .help) {
            Button("What’s New in MacMSX") { Windows.open(.whatsNew) }
        }
    }

    /// The window at so many times its lines.
    private func size(_ n: CGFloat) {
        guard let w = NSApp.windows.first(where: { $0.identifier?.rawValue.hasPrefix("console") == true }), let v = w.contentView else { return }
        let extra = v.frame.height - w.contentLayoutRect.height
        let h = 240 * n
        w.setContentSize(NSSize(width: (h * Picture.aspect).rounded(), height: h + extra))
    }
}

@MainActor
enum AboutPanel {
    static func show() {
        let centred = NSMutableParagraphStyle()
        centred.alignment = .center
        let a: [NSAttributedString.Key: Any] = [.font: NSFont.systemFont(ofSize: NSFont.smallSystemFontSize), .paragraphStyle: centred, .foregroundColor: NSColor.secondaryLabelColor]
        let t = NSMutableAttributedString(string: "An MSX, MSX2 and MSX2+ emulator, free under the GPL.\n\nIt comes with C-BIOS, and with zerobas’s free BASIC and\ndisc ROM. There’s nothing of Microsoft’s or ASCII’s in it,\nnor any connection with them or with any maker.\nThanks to everyone who worked out how the machines\nreally behave, and wrote it down.\n\n", attributes: a)
        t.append(NSAttributedString(string: "jamesdrandall.com", attributes: a.merging([.link: URL(string: "https://jamesdrandall.com")!]) { $1 }))
        NSApp.orderFrontStandardAboutPanel(options: [.credits: t])
        NSApp.activate()
    }
}
