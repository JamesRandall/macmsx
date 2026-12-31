import MsxKit
import CGtk
import Foundation

@MainActor
enum SettingsWindow {
    private static var s: AppSettings { .shared }
    private static var m: Machine { .shared }
    private(set) static var open: Dialog?

    static func show() {
        if open != nil { return }
        let pages = ViewStack().add(general(), name: "general", title: "General", icon: "preferences-system-symbolic").add(picture(), name: "picture", title: "Picture & Sound", icon: "video-display-symbolic")
            .add(keyboard(), name: "keyboard", title: "Keyboard", icon: "input-keyboard-symbolic").add(controllers(), name: "controllers", title: "Controllers", icon: "input-gaming-symbolic")
            .add(HardwareWindow.page(), name: "hardware", title: "Machine", icon: "computer-symbolic").add(ROMsWindow.page(), name: "roms", title: "ROMs", icon: "application-x-firmware-symbolic")
        self.pages = pages
        let tabs = pages.switcher()
        // (Names under the pictures: beside them, there isn't room for them all in a small window's.)
        adw_view_switcher_set_policy(OpaquePointer(tabs.widget), ADW_VIEW_SWITCHER_POLICY_NARROW)
        let d = Dialog(title: "Preferences", content: ToolbarView(content: pages).top(HeaderBar(title: tabs)), width: 900, height: 680)
        open = d
        d.onClosed { open = nil }
        // (In a window that's too narrow for its tabs, it has one of its own.)
        d.present(over: Ask.parent.flatMap { $0.width >= 920 ? $0 : nil })
    }
    /// For the self-test, which looks at each.
    private(set) static var pages: ViewStack?
    static let names = ["general", "picture", "keyboard", "controllers", "hardware", "roms"]

    /// A switch for a setting, that follows it wherever it's changed.
    static func toggle(_ title: String, _ about: String? = nil, _ path: ReferenceWritableKeyPath<AppSettings, Bool>, _ then: @escaping () -> Void = {}) -> SwitchRow {
        let r = SwitchRow(title, subtitle: about, isOn: s[keyPath: path]) { if s[keyPath: path] != $0 { s[keyPath: path] = $0; then() } }
        r.track { r.isOn = s[keyPath: path] }
        return r
    }
    static func pick<T: Equatable>(_ title: String, _ about: String? = nil, _ all: [(T, String)], _ path: ReferenceWritableKeyPath<AppSettings, T>, _ then: @escaping () -> Void = {}) -> ComboRow {
        let r = ComboRow(title, subtitle: about, items: all.map(\.1), selected: all.firstIndex { $0.0 == s[keyPath: path] } ?? 0) { if s[keyPath: path] != all[$0].0 { s[keyPath: path] = all[$0].0; then() } }
        linux_preferences_combo_row_full_labels(cast(r.widget))
        r.track { r.selected = all.firstIndex { $0.0 == s[keyPath: path] } ?? 0 }
        return r
    }

    private static func general() -> Widget {
        let all = LaunchScreen.allCases
        return PreferencesPage {
            PreferencesGroup {
                ComboRow("When \(App.name) opens, show", items: all.map(\.title), selected: all.firstIndex(of: LaunchScreen.preference) ?? 0) { AppSettings.store.set(all[$0].rawValue, forKey: LaunchScreen.key) }
                Updates.row()
            }
            PreferencesGroup(title: "Loading") {
                toggle("Load at full speed", "Tapes and discs, in seconds. Turn it off to wait as long as everybody used to.", \.fastLoading) { m.optionsChanged() }
            }
            PreferencesGroup(title: "Running") {
                toggle("Rewind", "Keeps the last minute, to go back to and for the debugger’s backwards steps.", \.rewindEnabled) { m.optionsChanged() }
                toggle("Pause when \(App.name)’s in the background", nil, \.pauseInBackground)
            }
            PreferencesGroup(title: "AI Agents") {
                toggle("Let agents attach", "Programs on this computer, run by you, can work the MSX with MCP. Changes when \(App.name) next opens.", \.servesAgents)
            }
            PreferencesGroup {
                ActionRow("Original discs", subtitle: "What’s saved to a disc goes into its file. A copy’s kept here of how each was at first.").suffix(Button("Show in Files") { Platform.reveal(AppSettings.folder("Original Discs")) }.align(vertical: GTK_ALIGN_CENTER))
            }
        }
    }

    private static func picture() -> Widget {
        let volume = Scale(value: s.volume, range: 0...1, step: 0.05) { s.volume = $0; m.applyVolume() }.drawValue(false).size(width: 240).accessibleLabel("Volume")
        return PreferencesPage {
            PreferencesGroup(title: "Picture") {
                pick("Style", nil, DisplayStyle.allCases.map { ($0, $0.name) }, \.displayStyle)
                toggle("Green screen", "As on a monochrome monitor of the time.", \.greenScreen)
            }
            PreferencesGroup(title: "Sound") {
                ActionRow("Volume").suffix(volume)
                toggle("Mute", nil, \.muted) { m.applyVolume() }
                toggle("Hear tapes load", nil, \.tapeSound) { m.optionsChanged() }
            }
        }
    }

    private static func keyboard() -> Widget {
        let mode = pick("Keys go by", nil, KeyboardMode.allCases.map { ($0, $0.name) }, \.keyboardMode) { InputCenter.shared.releaseKeys() }
        // (Under the row, not in it, where it leaves no room for the choice.)
        let how = Label("", style: "caption", "dim-label").wrap().xalign(0).margin(top: 8, start: 12, end: 12)
        how.track { how.text = s.keyboardMode == .characters ? "Type as you always do: every symbol comes out as it’s marked on your computer." : "Best for games with keys side by side. A Japanese MSX has some symbols elsewhere." }
        return PreferencesPage {
            PreferencesGroup(description: "GRAPH is the right Alt, and CODE (or kana) the right Ctrl. STOP is End or F7, SELECT is Page Up or F6, INS is Page Down, Insert or F8, BS is Backspace, and DEL is Delete. CTRL and STOP together stop a BASIC program. \(App.name)’s own shortcuts are with left Alt.") { mode; how }
            PreferencesGroup(title: "Joystick on the Keyboard") {
                toggle("These keys are the joystick", "The joystick button in the toolbar does this too.", \.keyboardJoystick) { InputCenter.shared.releaseKeys() }
                pick("The joystick’s in", nil, [(false, "Port 1, for nearly every game"), (true, "Port 2")], \.swapJoysticks) { InputCenter.shared.releaseKeys() }
                for k in JoystickKey.allCases { KeyRow.make(k.name, { s.joystickKeys[k.rawValue] ?? 0 }) { s.joystickKeys[k.rawValue] = $0 } }
                pick("The computer’s mouse is", "Click the picture to give it to the MSX, and press Ctrl and Alt together to take it back.", [(0, "Not plugged in"), (1, "Port 1"), (2, "Port 2")], \.mousePort) { m.releaseMouse(); InputCenter.shared.update() }
            }.headerSuffix(Button("Restore Defaults") { s.joystickKeys = JoystickKey.standard }.style("flat"))
        }
    }

    private static func controllers() -> Widget {
        let connected = ActionRow("Connected")
        connected.track { let n = InputCenter.shared.names; connected.subtitle = n.isEmpty ? "None" : n.joined(separator: ", ") }
        let keys = [("", "Nothing")] + ["a", "b", "up", "down", "left", "right"].map { ("joystick \($0)", "Joystick: \($0.count == 1 ? $0.uppercased() : $0)") } + Keys.named.filter { !$0.name.hasPrefix("joy") }.map { ($0.name, $0.name == "code" ? "CODE, or kana" : $0.name.uppercased()) }
        return PreferencesPage {
            PreferencesGroup(description: "Any controller that works with your computer works here. The first is the first player’s, in port 1 unless you’ve swapped them, and a second is in the other.") {
                connected
                pick("The stick and D-pad are", nil, PadDirections.allCases.map { ($0, $0.name) }, \.padDirections)
            }
            PreferencesGroup(title: "Buttons") { PadButton.allCases.map { b in
                    let r = ComboRow(b.name, items: keys.map(\.1), selected: keys.firstIndex { $0.0 == s.padButtons[b.rawValue] ?? "" } ?? 0) { if s.padButtons[b.rawValue] ?? "" != keys[$0].0 { s.padButtons[b.rawValue] = keys[$0].0 } }
                    r.track { r.selected = keys.firstIndex { $0.0 == s.padButtons[b.rawValue] ?? "" } ?? 0 }
                    return r
                } }.headerSuffix(Button("Restore Defaults") { s.padButtons = PadButton.standard; s.padDirections = .joystick }.style("flat"))
        }
    }
}

/// Which key does something, to change.
@MainActor
enum KeyRow {
    static func make(_ name: String, _ key: @escaping () -> UInt16, _ set: @escaping (UInt16) -> Void) -> Widget {
        let b = Button().align(vertical: GTK_ALIGN_CENTER).size(width: 130)
        var waiting = false
        func label() { b.label = waiting ? "Press a key…" : MacKey.name(key()) }
        b.track { label() }
        b.onClicked { waiting = true; b.grabFocus(); label() }
        let keys = KeyController()
        keys.phase(GTK_PHASE_CAPTURE)
        keys.onPressed { _, code, _ in
            guard waiting, let k = PCKeys.macCode(code) else { return false }
            waiting = false
            // (Esc leaves it as it was. Left Alt's for shortcuts, and Shift and Ctrl are the MSX's.)
            if ![53, 54, 55, 56, 57, 58, 59, 60, 62].contains(k) { set(k) }
            label()
            return true
        }
        b.add(keys)
        let focus = FocusController()
        focus.onLeave { waiting = false; label() }
        b.add(focus)
        return ActionRow(name).suffix(b)
    }
}
