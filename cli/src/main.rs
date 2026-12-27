//! macmsx-cli: an MSX without a window.

use msx_core::board::HZ;
use msx_core::keys::{self, NO_KEYS};
use msx_core::machine::Stop;
use msx_core::session::{lone_command, Session};
use msx_core::{place, png};
use serde_json::{json, Value};
use std::path::Path;
use std::process::exit;

const HELP: &str = "\
macmsx-cli: an MSX without a window.

  macmsx-cli run [FILE] [options]     Run a cartridge (rom, mx1, mx2), disc (dsk, or a folder), tape (cas, tsx, wav), BASIC (bas),
                                      machine code (bin), Z80 source (asm) or a save state, or a ZIP of one
      --machine NAME        msx1, msx2 or msx2+ (msx2+)
      --region NAME         auto, or where it was sold: america, europe, japan…
      --system NAME         auto, basic (the included BASIC), cbios (C-BIOS alone) or own
      --ram K               64 to 4096 (512)
      --drives N            0, 1 or 2 (2)
      --rom FILE            Use your own ROM: a BIOS, sub-ROM, disc ROM, MSX-MUSIC or Kanji. Repeatable
      --no-music            Without MSX-MUSIC
      --mapper NAME         What’s in the cartridge, if it can’t tell: “macmsx-cli mappers” lists them
      --slot2 FILE          Another cartridge, in slot 2 (or “scc”: Konami’s Sound Cartridge)
      --drive2 FILE         Another disc, in drive B
      --command TEXT        What to type to start a tape or disc, if not what it says itself
      --seconds N           Emulated seconds to run (10)
      --type TEXT           Type this when it’s ready (\\n for RETURN)
      --press AT:KEY[+KEY][:FOR]   Hold keys at a time, for so many seconds (0.1). Repeatable. Joysticks are “joy 1 up”, “joy 1 a”…
      --screenshot FILE     Write the last frame, as a PNG
      --text                Print what’s on the screen at the end
      --picture WHAT FILE   Write video memory as a PNG: tiles, map, screen, sprites or palette
      --wav FILE            Write the sound
      --state FILE          Write a save state at the end
      --from FILE           Start from a save state
      --ram-file FILE       What the cartridge keeps: read first, if it’s there, and written at the end
      --symbols FILE        Names for addresses
      --log ADDRESS=TEXT    A log point: prints TEXT, with its {expressions}, each time ADDRESS runs
      --do NAME[=JSON]      Any of the debugger’s commands, at the end: registers, hardware, disassemble… Repeatable
      --status              Print where it’s got to at the end
  macmsx-cli info FILE                What’s in a cartridge, on a disc or tape, or in a program
  macmsx-cli extract DISC FILE TO     Copy a file off a disc (add --text for BASIC as text)
  macmsx-cli add DISC FILE            Copy a file onto a disc
  macmsx-cli list FILE                A BASIC program as text
  macmsx-cli assemble FILE.asm OUT    Assemble a program, to a cartridge or to something for BLOAD
  macmsx-cli rom FILE                 What a ROM is, and what it unlocks
  macmsx-cli mappers                  The kinds of cartridge it knows
  macmsx-cli bench [FILE] [SECONDS]   How fast it runs";

fn fail<T>(e: impl std::fmt::Display) -> T {
    eprintln!("macmsx-cli: {e}");
    exit(1)
}
fn command(s: &mut Session, name: &str, a: Value) -> Value {
    s.command(name, &a).unwrap_or_else(fail)
}
fn show(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap());
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let alone = |name: &str, x: Value| show(&lone_command(name, &x).unwrap_or_else(fail));
    let arg = |i: usize| a.get(i).map(|s| s.as_str()).unwrap_or_else(|| { println!("{HELP}"); exit(2) });
    match arg(0) {
        "run" => run(&a[1..], None),
        "bench" => run(&a[1..2.min(a.len())], Some(a.get(2).and_then(|s| s.parse().ok()).unwrap_or(60.0))),
        "info" => alone("look", json!({"path": arg(1)})),
        "rom" => alone("rom", json!({"path": arg(1)})),
        "mappers" => alone("mappers", Value::Null),
        "extract" => alone("extract", json!({"path": arg(1), "file": arg(2), "to": arg(3), "text": a.iter().any(|x| x == "--text")})),
        "add" => alone("add", json!({"path": arg(1), "from": arg(2)})),
        "list" => println!("{}", lone_command("look", &json!({"path": arg(1)})).unwrap_or_else(fail)["text"].as_str().unwrap_or("That isn’t a BASIC program.")),
        "assemble" => println!("{} bytes", lone_command("build", &json!({"path": arg(1), "to": arg(2)})).unwrap_or_else(fail)["size"]),
        "help" | "--help" | "-h" => println!("{HELP}"),
        c => fail(format!("There’s no “{c}” command. Try “macmsx-cli help”.")),
    }
}

fn run(a: &[String], bench: Option<f64>) {
    let (mut file, mut seconds, mut setup, mut open) = (None, bench.unwrap_or(10.0), json!({}), json!({}));
    let (mut shot, mut wav, mut state, mut from, mut ram, mut symbols) = (None, None, None, None, None, None);
    let (mut presses, mut logs, mut pictures, mut does, mut status, mut text) = (vec![], vec![], vec![], vec![], false, false);
    let (mut roms, mut typed, mut second, mut other) = (vec![], None, None, None);
    let mut it = a.iter();
    while let Some(x) = it.next() {
        let mut next = || it.next().cloned().unwrap_or_else(|| fail(format!("{x} needs something after it.")));
        match x.as_str() {
            "--machine" | "--region" | "--system" => setup[&x[2..]] = next().into(),
            "--ram" | "--drives" => setup[&x[2..]] = next().parse::<u64>().unwrap_or_else(fail).into(),
            "--mapper" | "--command" => open[&x[2..]] = next().into(),
            "--rom" => roms.push(next()),
            "--no-music" => setup["music"] = false.into(),
            "--slot2" => second = Some(next()),
            "--drive2" => other = Some(next()),
            "--type" => typed = Some(next().replace("\\n", "\n")),
            "--text" => text = true,
            "--seconds" => seconds = next().parse().unwrap_or_else(fail),
            "--screenshot" => shot = Some(next()),
            "--picture" => pictures.push((next(), next())),
            "--wav" => wav = Some(next()),
            "--state" => state = Some(next()),
            "--from" => from = Some(next()),
            "--ram-file" => ram = Some(next()),
            "--symbols" => symbols = Some(next()),
            "--log" => logs.push(next()),
            "--do" => does.push(next()),
            "--status" => status = true,
            "--press" => {
                let n = next();
                let w: Vec<&str> = n.split(':').collect();
                let at: f64 = w[0].parse().unwrap_or_else(fail);
                let held: Vec<u8> = w.get(1).unwrap_or(&"").split('+').map(|k| keys::named(k).unwrap_or_else(|| fail(format!("There’s no “{k}” key.")))).collect();
                presses.push((at, at + w.get(2).map_or(0.1, |s| s.parse().unwrap_or_else(fail)), held));
            }
            o if o.starts_with("--") => fail(format!("There’s no {o} option.")),
            f => file = Some(f.to_string()),
        }
    }
    let mut s = Session::new(include_bytes!("../../resources/roms/roms.zip")).unwrap_or_else(fail);
    s.rewind.enabled = false;
    if !roms.is_empty() {
        setup["roms"] = roms.into();
    }
    command(&mut s, "set_machine", setup);
    if let Some(f) = second {
        if f == "scc" { command(&mut s, "cartridge", json!({"do": "sound", "slot": 2})) } else { command(&mut s, "open", json!({"path": f, "slot": 2, "start": false})) };
    }
    if let Some(f) = other {
        command(&mut s, "open", json!({"path": f, "drive": 2, "start": false}));
    }
    if let Some(f) = file {
        open["path"] = f.into();
        command(&mut s, "open", open);
    }
    if let Some(p) = ram.as_ref().filter(|p| Path::new(p).exists()) {
        command(&mut s, "load_ram", json!({"path": p}));
    }
    if let Some(t) = typed {
        command(&mut s, "type", json!({"text": t}));
    }
    if let Some(f) = from {
        s.load_state(&std::fs::read(f).unwrap_or_else(fail)).unwrap_or_else(fail);
    }
    if let Some(f) = symbols {
        command(&mut s, "load_symbols", json!({"path": f}));
    }
    for l in logs {
        let (at, text) = l.split_once('=').unwrap_or_else(|| fail("A log point is ADDRESS=TEXT."));
        command(&mut s, "add_breakpoint", json!({"address": at, "log": text}));
    }
    let hz = HZ as f64;
    let begin = s.machine.board.now;
    let end = begin + (seconds * hz) as u64;
    let start = std::time::Instant::now();
    let (mut sound, mut logged) = (Vec::new(), 0);
    while s.machine.board.now < end {
        let t = (s.machine.board.now - begin) as f64 / hz;
        let mut held = NO_KEYS;
        presses.iter().filter(|p| t >= p.0 && t < p.1).flat_map(|p| &p.2).for_each(|k| keys::press(&mut held, *k, true));
        s.input(held);
        let stop = s.run(end - s.machine.board.now);
        s.machine.take_audio(&mut sound);
        if wav.is_none() {
            sound.clear();
        }
        for l in s.debug.log.iter().filter(|l| l.number > logged) {
            println!("{:10.4}  {}", l.at as f64 / hz, l.text);
        }
        logged = s.debug.log_total;
        if stop == Stop::Debugger {
            break;
        }
        if s.machine.crashed() {
            eprintln!("The program’s crashed, at {}.", place::text(s.machine.pc()));
            break;
        }
    }
    if bench.is_some() {
        let took = start.elapsed().as_secs_f64();
        println!("{seconds:.0} emulated seconds in {took:.2}: {:.1} times a real one’s speed.", seconds / took);
    }
    if let Some(p) = shot {
        let f = &s.machine.board.vdp.frame;
        std::fs::write(p, png::encode(&f.pixels, f.width, 2, if f.height > 300 { 2 } else { 4 })).unwrap_or_else(fail);
    }
    for (what, p) in pictures {
        command(&mut s, "save_picture", json!({"what": what, "path": p}));
    }
    if let Some(p) = wav {
        let n = sound.len() as u32 * 2;
        let mut o = b"RIFF".to_vec();
        o.extend((n + 36).to_le_bytes());
        o.extend(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
        o.extend(48_000u32.to_le_bytes());
        o.extend(192_000u32.to_le_bytes());
        o.extend(b"\x04\0\x10\0data");
        o.extend(n.to_le_bytes());
        o.extend(sound.iter().flat_map(|v: &i16| v.to_le_bytes()));
        std::fs::write(p, o).unwrap_or_else(fail);
    }
    if let Some(p) = state {
        std::fs::write(p, s.machine.save_state()).unwrap_or_else(fail);
    }
    if let Some(p) = ram {
        command(&mut s, "save_ram", json!({"path": p}));
    }
    for d in does {
        let (name, a) = d.split_once('=').unwrap_or((&d, "null"));
        show(&command(&mut s, name, serde_json::from_str(a).unwrap_or_else(fail)));
    }
    if text {
        println!("{}", s.machine.screen_text().join("\n"));
    }
    if status {
        show(&command(&mut s, "status", Value::Null));
    }
}
