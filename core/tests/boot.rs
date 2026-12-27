//! The machine from cold, with each set of ROMs it comes with.

use msx_core::disc::Disc;
use msx_core::machine::{Machine, Setup};
use msx_core::roms::{Library, Region, System};
use msx_core::tape::Tape;
use std::sync::Arc;

fn library() -> Library {
    Library::new(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/roms/roms.zip")).unwrap()).unwrap()
}
fn run(m: &mut Machine, seconds: f64) {
    let end = m.board.now + (seconds * msx_core::board::HZ as f64) as u64;
    while m.board.now < end {
        m.run(end);
        m.board.sound.output.clear();
    }
}
/// A picture of it, to look at, if there's somewhere to put one.
fn show(m: &mut Machine, name: &str) {
    if let Ok(p) = std::env::var("SHOTS") {
        m.compose();
        let f = &m.board.vdp.frame;
        std::fs::write(format!("{p}/{name}.png"), msx_core::png::encode(&f.pixels, f.width, 1, if f.height > 300 { 1 } else { 2 })).unwrap();
    }
}

#[test]
fn basic_on_everything() {
    for generation in 0..3u8 {
        for (i, region) in [Region::World, Region::Europe, Region::Japan].into_iter().enumerate() {
            for drives in [0, 2] {
                let mut m = Machine::new(library(), Setup { generation, region: Some(region), drives, ..Setup::default() });
                m.type_text("\u{4}PRINT 6*7;\"!\"\n");
                let mut t = 0;
                while m.is_typing() && t < 40 {
                    run(&mut m, 0.5);
                    t += 1;
                }
                run(&mut m, 1.0);
                let text = m.screen_text().join("\n");
                show(&mut m, &format!("basic{generation}{i}{drives}"));
                assert!(text.contains(" 42 !"), "{generation} {region:?} {drives}: {text}\n{:04X}", m.cpu.pc);
                assert_eq!(m.board.vdp.lines(), if region == Region::Europe { 313 } else { 262 });
            }
        }
    }
}

#[test]
fn cbios_on_everything() {
    for generation in 0..3u8 {
        let mut m = Machine::new(library(), Setup { generation, system: System::Cbios, ..Setup::default() });
        run(&mut m, 6.0);
        show(&mut m, &format!("cbios{generation}"));
        assert!(!m.crashed());
    }
}

/// Types some lines, waiting for each to be done.
fn say(m: &mut Machine, lines: &[&str]) {
    for l in lines {
        m.type_text(&format!("\u{4}{l}\n"));
    }
    m.type_text("\u{4}");
    for _ in 0..1200 {
        run(m, 0.5);
        if !m.is_typing() {
            return;
        }
    }
    panic!("It never finished:\n{}", m.screen_text().join("\n"));
}
const PROGRAM: [&str; 4] = ["10 FOR I=1 TO 3", "20 PRINT I*I;", "30 NEXT", "40 PRINT \"KEPT\""];

#[test]
fn keeps_programs() {
    for generation in 0..3u8 {
        let mut m = Machine::new(library(), Setup { generation, ..Setup::default() });
        m.insert_disc(0, Some(Arc::new(Disc::blank(2))));
        m.power_cycle();
        say(&mut m, &[&format!("{}\nPRINT", PROGRAM.join("\n"))]);
        say(&mut m, &["SAVE \"SQUARES.BAS\"", "SAVE \"TEXT.ASC\",A", "NEW", "CLS", "FILES", "LOAD \"SQUARES.BAS\"", "RUN"]);
        show(&mut m, &format!("disc{generation}"));
        let text = m.screen_text().join("\n");
        assert!(text.contains(" 1  4  9 KEPT") && text.contains("SQUARES"), "{text}");
        let d = m.board.fdc.drives[0].disc.clone().unwrap();
        let names: Vec<String> = d.files().iter().map(|f| f.name()).collect();
        assert_eq!(names, ["SQUARES.BAS", "TEXT.ASC"]);
        assert_eq!(d.read(&d.find("SQUARES.BAS").unwrap())[0], 0xFF);
        assert!(d.read(&d.find("TEXT.ASC").unwrap()).starts_with(b"10 FOR I=1 TO 3\r\n20 PRINT"));

        // On tape, and back again.
        m.board.tape.record(true);
        say(&mut m, &["CSAVE \"SQUARE\""]);
        let saved = m.board.tape.finish_recording().unwrap();
        let t = Tape::open(&saved).unwrap();
        assert_eq!(t.files().iter().map(|f| (f.kind, f.name.trim().to_string())).collect::<Vec<_>>(), [(0xD3, "SQUARE".into())], "{:?}", &saved[..32]);
        m.insert_tape(Some(Arc::new(t)));
        say(&mut m, &["NEW", "CLS", "CLOAD", "RUN"]);
        show(&mut m, &format!("tape{generation}"));
        let text = m.screen_text().join("\n");
        assert!(text.contains(" 1  4  9 KEPT"), "{text}");
    }
}
