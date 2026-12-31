import CGtk
import Foundation
import MsxKit

/// Which MSX it is, and what's plugged into it.
@MainActor
enum HardwareWindow {
    private static var s: AppSettings { .shared }
    private static var m: Machine { .shared }

    static func make() -> Window { toolWindow("The Machine", 600, 720, page()) }

    /// (It's a page of Preferences too.)
    static func page() -> Widget {
        let changed = { m.hardwareChanged() }
        let system = SettingsWindow.pick("BIOS", "", [("auto", "Automatic"), ("basic", "The free BASIC"), ("cbios", "C-BIOS alone")], \.system, changed)
        system.track {
            system.subtitle = switch s.system {
            case "basic": "Comes with MacMSX, and does cartridges, discs, tapes and BASIC."
            case "cbios": "Comes with MacMSX. It runs cartridges and starts MSX-DOS discs, and has no BASIC or tapes."
            default: "Your own, if you’ve added one for this MSX, or else the free BASIC."
            }
        }
        let own = ActionRow("Your own ROMs", subtitle: "").subtitleLines(2).suffix(Button("ROMs…") { Windows.open(.roms) }.align(vertical: GTK_ALIGN_CENTER))
        own.track { _ = s.romsNumber; own.subtitle = ROMs.shared.used.isEmpty ? "None added" : ROMs.shared.used.flatMap(\.roms).map(\.name).joined(separator: ", ") }
        return PreferencesPage {
            PreferencesGroup(title: "Inside", description: "Any change here switches the MSX off and on again.") {
                SettingsWindow.pick("Which MSX", "Each runs what was made for the ones before it, so an MSX2+ runs nearly everything. A few of the first games are happier on an MSX1.", [("msx1", "MSX1"), ("msx2", "MSX2"), ("msx2+", "MSX2+")], \.model, changed)
                SettingsWindow.pick("Sold in", "A Japanese one has kana, and other places for some of its keys.", [("auto", "Whichever its ROMs are"), ("international", "International, 60 Hz"), ("europe", "Europe, 50 Hz"), ("japan", "Japan, 60 Hz")], \.region, changed)
                SettingsWindow.pick("Memory", "Over 64K is through a memory mapper, which MSX2 programs ask for.", [16, 32, 64, 128, 256, 512, 1024, 2048, 4096].map { ($0, $0 < 1024 ? "\($0)K" : "\($0 / 1024)M") }, \.ram, changed)
                SettingsWindow.toggle("MSX-MUSIC", "Nine voices of FM sound, that many later games play instead of the plain ones.", \.music, changed)
                SettingsWindow.pick("Disc drives", nil, [(0, "None"), (1, "One"), (2, "Two")], \.drives, changed)
            }
            PreferencesGroup(title: "Its ROMs") { system; own }
        }
    }
}
