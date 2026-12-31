# MacMSX

An MSX, MSX2 and MSX2+ for your Mac, or for Linux: a native app in Swift for each (SwiftUI and Metal, or GTK 4 and libadwaita), around an emulator in Rust.

![The welcome screen](docs/welcome.jpg)

- **The machine.** An MSX1, MSX2 or MSX2+, at 50 or 60 Hz, international or Japanese. The Z80 with the MSX's extra wait; the TMS9918A, V9938 and V9958 with every screen mode, both sorts of sprite, the command engine, scrolling, YJK, interlace and line interrupts; the PSG, MSX-MUSIC, and Konami's SCC and SCC+; slots, and up to 4M of mapped memory; the clock chip; two joysticks, or a mouse; a printer.
- **Cartridges, discs, tapes and the rest.** ROM, MX1 and MX2 with 26 kinds of mapper, which it tells apart by itself (and you can say, if it's wrong); DSK, or a folder of files as a disc; CAS, TSX and WAV; BASIC as text or tokens; BLOAD files; Z80 source; or a ZIP of one. They start themselves, and load in seconds. Record to new tapes; what's saved to a disc or a cartridge is kept, and the disc window copies files in and out.
- **The Game Library.** Your own games, five programs written for MacMSX, and a list of 25 classics to look out. No commercial games are included.
- **Rewind**, save states, screenshots and movies.
- **The debugger.** Goes forwards and backwards, through Z80, your source or BASIC. Breakpoints on code, memory, ports, interrupts, crashes, lines of the picture and lines of BASIC, with conditions and log messages; a profiler and a trace; every memory there is; what was written to the video chip and where on the picture; voices you can silence.
- **BASIC.** Edit the program in the MSX in a window of its own, and watch its variables.
- **Agents and editors.** An MCP server and a debug adapter, for the MSX in the window or a hidden one.

![The included demo, Night Ferry](docs/console.jpg)

![The debugger](docs/debugger.png)

## ROMs

The BIOSes, BASIC and disc ROMs of real MSXs belong to Microsoft and to their makers, so they aren't here. MacMSX comes with free ones instead, exactly as they're distributed:

- **[C-BIOS](https://cbios.github.io/)** 0.36, which runs cartridges on all three generations, and starts discs that have MSX-DOS on.
- **[zerobas](https://github.com/andete/zerobas)**, a BASIC and Disk BASIC written afresh on top of C-BIOS, with tapes, discs, `CALL MUSIC` and kanji. This is what MacMSX uses unless told otherwise.

**If you have your own MSX's ROMs**, drop them on *Machine ▸ ROMs*: files with any names, a folder of them, or a ZIP. MacMSX knows the main BIOS, the sub-ROM, disc ROMs, MSX-MUSIC, the kanji driver and the kanji font by what's in them, puts each where it goes, and says what it's for. They're used in place of the free ones for whichever MSX they came from. You can turn each off, and go back to the free BASIC or to C-BIOS alone. `macmsx-cli` takes them with `--rom`, agents with `set_machine`, and the browser's build with the same command.

With C-BIOS alone there's no BASIC or tape, and MacMSX says so when something needs them.

## Building

It needs macOS 26, Xcode 26 or later and Rust.

```sh
scripts/build-app.sh          # build/MacMSX.app
DEV=1 scripts/build-app.sh    # quicker to build, a little slower to run
scripts/build-wasm.sh         # the core for browsers, build/wasm/msx.wasm
```

If the build says `actool isn't working`, run `xcodebuild -runFirstLaunch` once. Until then the app has a plain icon, not a layered one.

### On Linux

MacMSX is a GNOME app on Linux, with the same core, library, debugger and agent tools. Releases have a `.deb` for Ubuntu and Debian (26.04's libraries or later) and a `.tar.xz` with an installer for others, for Intel and Arm. To build it you need Swift 6.2, Rust, GTK 4 and libadwaita:

```sh
scripts/linux-deps.sh           # what it builds against
scripts/install-linux.sh        # builds it, and installs it in ~/.local
```

Shortcuts use Alt where this page has ⌘, as Ctrl is the MSX's. [docs/linux.md](docs/linux.md) has the rest.

## Keys

Type as you always do; or, in Settings, have each key where it was on an MSX. GRAPH is the left Option, and CODE (or kana) the right. STOP is End or F7, SELECT is Page Up or F6, and INS is Page Down or F8. ⌘J makes the cursor keys, Space and M a joystick; game controllers just work. ⌘V types what's on the clipboard, and ⌘C copies the words on the screen.

On Linux, CTRL is Ctrl, GRAPH is right Alt, CODE is right Ctrl, and left Alt does what ⌘ does here.

## Agents, and VS Code

```sh
claude mcp add macmsx -- /Applications/MacMSX.app/Contents/MacOS/macmsx-mcp --attach
```

*MCP ▸ Connect an AI Agent…* has this with the right path. Without `--attach`, the server has a hidden MSX of its own. The VS Code extension is in [Tools/vscode](Tools/vscode).

## What's where

| | |
|---|---|
| `core` | The emulator, debugger, assembler and file formats. No clocks, threads or windows: the same input always gives the same result |
| `ffi`, `Apps/MsxKit` | The core for C, and that for Swift |
| `cli` | `macmsx-cli`, for scripts: runs things, takes pictures, lists BASIC, looks in cartridges, tapes and discs |
| `Apps/MacMSX` | The app; its Linux interface is in `Linux/` |
| `Apps/System` | The libraries it uses on Linux |
| `Tools/MsxAgent`, `Tools/macmsx-mcp` | The MCP server and debug adapter |
| `resources/programs` | The included programs |
| `resources/roms` | The free ROMs |

## Testing

```sh
cargo test --release --workspace
swift test
Tests/scripts/agents.py mcp .build/debug/macmsx-mcp $PWD/resources/programs/Gannet.asm    # and dap
MACMSX_SELFTEST=/tmp/test build/MacMSX.app/Contents/MacOS/MacMSX    # results.txt, and a picture of each window
Tests/scripts/wasm.mjs ../website    # the browser's build, with the website's own loader
```

Some of the tests are other people's, and say how well it's doing:

- ZEXALL, which is included: all 67 of its tests pass.
- [SingleStepTests' Z80 tests](https://github.com/SingleStepTests/z80): all 1,604,000 pass, with their timing. `SST_Z80` says where they are.
- [Measurements of real video chips' flags](https://github.com/MBilderbeek/vdp-measurements) which `VDP_MEASUREMENTS` says where to find: when each changes on two real machines, to a fraction of a clock. MacMSX has 70 edges to match, and is 1 of the processor's clocks out on average. Our own limit's an average of one clock in each measurement, and **15 of the 41 go over it, by up to 3 clocks an edge, so this test fails when it's given them**. The ten measurements of interrupts are within 1.5 clocks.

## What it doesn't do yet

- **With the free BASIC**, programs that jump into the middle of Microsoft's code, or poke about in its workings, may not run.
- **Drives** are as National, Philips and Sony, or Toshiba wired them. A disc ROM for another kind of controller is recognised, and the included one used instead. Discs with copy protection need more than a DSK file keeps.
- **Without a BASIC**, MacMSX doesn't start a tape's machine code by itself.
- **Not here:** the turbo R, MSX-AUDIO, the Moonsound, MIDI, RS-232, networking, hard discs, light pens and paddles. A folder that's used as a disc isn't written to.
- **The printer** prints text. Its graphics and control codes are ignored.
- States can't be swapped with other emulators.

## Licensing

This project is publicly distributed under the GNU General Public License, version 3 or later.

James Randall, as copyright holder, retains the right to distribute and license his original code under alternative terms, including incorporation into proprietary commercial products published under the Playable Things brand.

Third-party components remain subject to their respective licences. This statement does not alter the rights granted to recipients under the GNU General Public License.

The lists of cartridges and ROMs in `core/src/data` are from openMSX, under the GPL, and aren't covered by the statement above: see [Licences](Licences).

GPL 3. C-BIOS and zerobas are under the two-clause BSD licence, and what MacMSX knows about particular cartridges and ROMs is from openMSX, under the GPL: see [Licences](Licences).
