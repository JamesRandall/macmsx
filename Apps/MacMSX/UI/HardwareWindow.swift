import MsxKit
import SwiftUI

/// Which MSX it is, and what's plugged into it.
struct HardwareView: View {
    @State private var s = AppSettings.shared
    @State private var machine = Machine.shared

    var body: some View {
        let _ = s.romsNumber
        Form {
            Section {
                Picker(selection: change($s.model)) { Text("MSX1").tag("msx1"); Text("MSX2").tag("msx2"); Text("MSX2+").tag("msx2+") } label: { Text("Which MSX"); Text("Each runs what was made for the ones before it, so an MSX2+ runs nearly everything. A few of the first games are happier on an MSX1.") }.pickerStyle(.segmented)
                Picker(selection: change($s.region)) { Text("Whichever its ROMs are").tag("auto"); Text("International, 60 Hz").tag("international"); Text("Europe, 50 Hz").tag("europe"); Text("Japan, 60 Hz").tag("japan") } label: { Text("Sold in"); Text("A Japanese one has kana, and other places for some of its keys.") }
                Picker(selection: change($s.ram)) { ForEach([16, 32, 64, 128, 256, 512, 1024, 2048, 4096], id: \.self) { Text($0 < 1024 ? "\($0)K" : "\($0 / 1024)M").tag($0) } } label: { Text("Memory"); Text("Over 64K is through a memory mapper, which MSX2 programs ask for.") }
                Toggle(isOn: change($s.music)) { Text("MSX-MUSIC"); Text("Nine voices of FM sound, that many later games play instead of the plain ones.") }
                Picker("Disc drives", selection: change($s.drives)) { Text("None").tag(0); Text("One").tag(1); Text("Two").tag(2) }
            } header: { Text("Inside") } footer: { Text("Any change here switches the MSX off and on again.").foregroundStyle(.secondary) }
            Section {
                Picker(selection: change($s.system)) { Text("Automatic").tag("auto"); Text("The free BASIC").tag("basic"); Text("C-BIOS alone").tag("cbios") } label: { Text("BIOS"); Text(system) }
                LabeledContent { Button("ROMs…") { Windows.open(.roms) } } label: { Text("Your own ROMs"); Text(ROMs.shared.used.isEmpty ? "None added" : ROMs.shared.used.flatMap(\.roms).map(\.name).joined(separator: ", ")).lineLimit(2) }
            } header: { Text("Its ROMs") }
        }
        .formStyle(.grouped).frame(width: 560).fixedSize(horizontal: false, vertical: true)
    }
    private var system: String {
        switch s.system {
        case "basic": "Comes with MacMSX, and does cartridges, discs, tapes and BASIC."
        case "cbios": "Comes with MacMSX. It runs cartridges and starts MSX-DOS discs, and has no BASIC or tapes."
        default: "Your own, if you’ve added one for this MSX, or else the free BASIC."
        }
    }

    private func change<T>(_ b: Binding<T>) -> Binding<T> { Binding(get: { b.wrappedValue }, set: { b.wrappedValue = $0; Machine.shared.hardwareChanged() }) }
}
