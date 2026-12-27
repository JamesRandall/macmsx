//! The programs that come with it, and cartridges of each common kind made here.

use msx_core::board::HZ;
use msx_core::session::{unhex, Session};
use serde_json::{json, Value};
use std::collections::HashSet;

fn session() -> Session {
    Session::new(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/roms/roms.zip")).unwrap()).unwrap()
}
fn ask(s: &mut Session, name: &str, a: Value) -> Value {
    s.command(name, &a).unwrap_or_else(|e| panic!("{name}: {e}"))
}
/// Runs, and gives back the sound.
fn run(s: &mut Session, seconds: f64) -> Vec<i16> {
    let end = s.machine.board.now + (seconds * HZ as f64) as u64;
    let mut sound = vec![];
    while s.machine.board.now < end {
        s.run(end - s.machine.board.now);
        s.machine.take_audio(&mut sound);
    }
    sound
}

#[test]
fn included_programs() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/programs");
    let mut names: Vec<_> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.contains('.')).collect();
    names.sort();
    assert!(names.len() >= 5);
    for name in names {
        let basic = name.ends_with(".bas");
        for machine in ["msx1", "msx2", "msx2+"] {
            // (What's for a cartridge has to run on C-BIOS alone.)
            for system in if basic { vec!["basic"] } else { vec!["basic", "cbios"] } {
                if machine == "msx1" && (name.starts_with("Night") || name.starts_with("Kal")) {
                    continue;
                }
                let what = format!("{name} on {machine} with {system}");
                let mut s = session();
                ask(&mut s, "set_machine", json!({"machine": machine, "system": system}));
                ask(&mut s, "open", json!({"path": format!("{folder}/{name}")}));
                run(&mut s, 16.0);
                let state = s.machine.save_state();
                let sound = run(&mut s, 2.0);
                let picture = s.machine.board.vdp.frame.pixels.clone();
                assert!(!s.machine.crashed(), "{what} crashed");
                let colours = picture.iter().collect::<HashSet<_>>().len();
                assert!(colours >= if name.starts_with("Round") { 2 } else { 5 }, "{what}: {colours} colours");
                assert!(name.starts_with("Kal") || sound.iter().any(|v| v.abs() > 500), "{what} is silent");
                s.load_state(&state).unwrap();
                assert_eq!(run(&mut s, 2.0), sound, "{what}: its sound's different from a state");
                assert_eq!(s.machine.board.vdp.frame.pixels, picture, "{what}: its picture's different from a state");
            }
        }
    }
}

/// A cartridge that says which bank it has where, as it switches through them.
#[test]
fn mappers() {
    // Name, how big a bank is, how many, and what to write where for the bank at $8000.
    for (name, size, count, at) in [("konami", 0x2000, 16, 0x8000u16), ("konamiscc", 0x2000, 64, 0x9000), ("ascii8", 0x2000, 64, 0x7000), ("ascii16", 0x4000, 32, 0x7000), ("ascii8sram8", 0x2000, 16, 0x7000), ("neo8", 0x2000, 64, 0x7000), ("rtype", 0x4000, 24, 0x7000)] {
        let mut rom = vec![0xFF; size * count];
        for b in 0..count {
            rom[b * size + 0x100] = b as u8;
        }
        // (Page 2's in the same slot by hand: ENASLT, with whatever slot page 1's in.)
        let code = [0xF3, 0xDB, 0xA8, 0xE6, 0x0C, 0x4F, 0x07, 0x07, 0x47, 0xDB, 0xA8, 0xE6, 0xCF, 0xB0, 0xD3, 0xA8, 0x18, 0xFE];
        rom[..4].copy_from_slice(&[b'A', b'B', 0x10, 0x40]);
        rom[4..16].fill(0);
        rom[0x10..0x10 + code.len()].copy_from_slice(&code);
        if name == "rtype" {
            // (It has its last bank at the bottom, always.)
            let first = rom[..0x40].to_vec();
            rom[0x17 * size..0x17 * size + 0x40].copy_from_slice(&first);
        }
        let path = std::env::temp_dir().join(format!("macmsx-mapper-{name}-{}.rom", std::process::id()));
        std::fs::write(&path, &rom).unwrap();
        let mut s = session();
        let v = ask(&mut s, "open", json!({"path": path, "mapper": name}));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(v["mapper"], name);
        run(&mut s, 6.0);
        for bank in [3u8, 7, 1, if name == "rtype" { 22 } else { count as u8 - 1 }] {
            // A program pokes the mapper: LD A,bank / LD (at),A / LD A,($8100) / HALT-ish loop.
            let p = [0x3E, bank, 0x32, at as u8, (at >> 8) as u8, 0x3A, 0x00, 0x81, 0x32, 0x00, 0xC1, 0x18, 0xFE];
            assert!(s.write(0xC000, &p));
            ask(&mut s, "set_register", json!({"name": "pc", "value": 0xC000}));
            run(&mut s, 0.01);
            let got = unhex(ask(&mut s, "peek", json!({"address": 0xC100, "length": 1}))["hex"].as_str().unwrap()).unwrap()[0];
            assert_eq!(got, bank, "{name}");
        }
        if name == "ascii8sram8" {
            // Its memory's in the bank past the last, and is kept.
            let p = [0x3E, 0x10, 0x32, 0x00, 0x70, 0x3E, 0x5A, 0x32, 0x23, 0x81, 0x18, 0xFE];
            s.write(0xC000, &p);
            ask(&mut s, "set_register", json!({"name": "pc", "value": 0xC000}));
            run(&mut s, 0.01);
            let kept = s.machine.board.saved(0);
            assert_eq!((kept.len(), kept[0x123]), (0x2000, 0x5A));
            ask(&mut s, "power_cycle", json!({}));
            assert_eq!(s.machine.board.saved(0), kept);
        }
    }
}

/// BASIC reads the mouse, in either port.
#[test]
fn a_mouse_through_the_bios() {
    let mut s = session();
    for port in [1, 2] {
        ask(&mut s, "input", json!({"port": port, "kind": "mouse"}));
    }
    s.machine.type_text("10 A=PAD(12):X=X+PAD(13):Y=Y+PAD(14):A=PAD(16):U=U+PAD(17):V=V+PAD(18):GOTO 10\nRUN\n");
    run(&mut s, 12.0);
    for _ in 0..10 {
        ask(&mut s, "input", json!({"port": 1, "kind": "mouse", "x": 5, "y": -3}));
        ask(&mut s, "input", json!({"port": 2, "kind": "mouse", "x": -2, "y": 20}));
        run(&mut s, 0.1);
    }
    let v = ask(&mut s, "variables", json!({}));
    let get = |n: &str| v.as_array().unwrap().iter().find(|x| x["name"].as_str().unwrap().starts_with(n)).unwrap_or_else(|| panic!("{v}"))["value"].to_string();
    // (The included BASIC gives a byte, so -1's 255.)
    assert_eq!(["X", "Y", "U", "V"].map(get).map(|x| x.trim_matches('"').trim().parse::<i32>().unwrap() as u8 as i8), [50, -30, -20, 200u8 as i8]);
}
