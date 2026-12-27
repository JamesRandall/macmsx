# MacMSX: MSX debugger

Debug Z80 programs from VS Code, running in [MacMSX](../../README.md)'s window.

Open an `.asm` file and press F5: MacMSX assembles it, with its includes, and starts it. Or with a configuration like this in `launch.json`:

```json
{ "type": "macmsx", "request": "launch", "name": "Run", "program": "${workspaceFolder}/main.asm" }
```

To debug something built by another assembler, make `program` the ROM, disc or BLOAD file and `symbols` its symbol file (a `.sym`, SDCC's `.noi` or `.map`, or lines of `name equ address`). `"request": "attach"` joins whatever's running in the window.

There are breakpoints on lines, labels, instructions and data, with conditions, counts and log messages; stepping back and running backwards, over the last minute; registers (which you can change), slots and banks, BASIC's variables, memory and disassembly. What the program prints (`LPRINT`) is in the Debug Console.

To install it from here: `npx @vscode/vsce package` in this folder, then *Install from VSIX…* in VS Code.
