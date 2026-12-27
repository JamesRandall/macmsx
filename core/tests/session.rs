//! Everything an app or an agent can ask of it, on the ROMs it comes with.

use msx_core::session::{hex, lone_command, unhex, Session};
use serde_json::{json, Value};
use std::path::PathBuf;

fn session() -> Session {
    Session::new(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/roms/roms.zip")).unwrap()).unwrap()
}
fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("macmsx-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn ask(s: &mut Session, name: &str, a: Value) -> Value {
    s.command(name, &a).unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn run(s: &mut Session, seconds: f64) -> bool {
    let end = s.machine.board.now + (seconds * msx_core::board::HZ as f64) as u64;
    while s.machine.board.now < end {
        let stop = s.run(end - s.machine.board.now);
        s.machine.board.sound.output.clear();
        if stop == msx_core::machine::Stop::Debugger {
            return true;
        }
    }
    false
}
/// Runs until there's nothing left to type and BASIC's waiting again.
fn settle(s: &mut Session) -> String {
    for _ in 0..600 {
        run(s, 0.25);
        if !s.machine.is_typing() && s.machine.ready() {
            break;
        }
    }
    screen(s)
}
fn screen(s: &mut Session) -> String {
    ask(s, "screen_text", json!({}))["text"].as_str().unwrap().to_string()
}
const SQUARES: &str = "10 FOR I%=1 TO 5\n20 A(I%)=I%*I%:PRINT A(I%);\n30 NEXT\n40 B$=\"KEPT\":PRINT B$\n";

#[test]
fn basic_is_what_basic_makes() {
    // What's typed should come to the same bytes as what's made from its text.
    let mut s = session();
    let lines = "10 PRINT \"HELLO\";A1%:GOTO 100\n20 IF A=1 THEN 30 ELSE PRINT &HFF+&O17+&B101:GOSUB 4000\n30 REM print this\n40 DATA 1,\"a:b\",TO:READ A$\n50 X=1.5+40000+123456789+.001:POKE 1000,255:'it's\n60 CIRCLE(128,96),50:A$=LEFT$(B$,2)+MID$(C$,1)+INKEY$\n70 FOR I=1 TO 10 STEP -1:NEXT I\n80 ON X GOTO 10,20,30:PRINT TAB(5);USING\"##\";7\n90 A%=32767:B!=1.5!:C#=2#:LIST 10-20\n100 DEFINT A-Z:DEFFNA(X)=X^2 MOD 3\\2:IFERL=10THENRESUME NEXT\n";
    s.machine.type_text("\u{4}");
    settle(&mut s);
    s.machine.type_text(lines);
    settle(&mut s);
    let made = unhex(lone_command("tokenise", &json!({"text": lines})).unwrap()["hex"].as_str().unwrap()).unwrap();
    let there = unhex(ask(&mut s, "peek", json!({"address": 0x8001, "length": made.len()}))["hex"].as_str().unwrap()).unwrap();
    let listed = |b: &[u8]| msx_core::basic::list(b, false).iter().map(|l| (l.at, l.text.clone())).collect::<Vec<_>>();
    assert_eq!(listed(&there), listed(&made));
    assert_eq!(hex(&there), hex(&made));
}

#[test]
fn programs_and_variables() {
    let mut s = session();
    assert_eq!(ask(&mut s, "set_listing", json!({"text": SQUARES, "run": true}))["lines"], 4);
    let t = settle(&mut s);
    assert!(t.contains(" 1  4  9  16  25 KEPT"), "{t}");
    let v = ask(&mut s, "variables", json!({}));
    let of = |n: &str| v.as_array().unwrap().iter().find(|v| v["name"] == n).unwrap_or_else(|| panic!("no {n}: {v}"))["value"].clone();
    assert_eq!((of("I%"), of("B$"), of("A(10)")), (json!("6"), json!("\"KEPT\""), json!("0, 1, 4, 9, 16, 25, 0, 0, 0, 0, 0")));
    let l = ask(&mut s, "listing", json!({}));
    assert_eq!(l["lines"].as_array().unwrap().iter().map(|l| format!("{} {}\n", l["number"], l["text"].as_str().unwrap())).collect::<String>(), SQUARES);
    // And its lines can be stopped at, and stepped through.
    ask(&mut s, "add_breakpoint", json!({"kind": "basic", "address": 20, "condition": "basicline == 20"}));
    s.machine.type_text("RUN\n");
    assert!(run(&mut s, 5.0));
    assert_eq!(ask(&mut s, "stop_reason", json!({}))["text"], "Reached line 20");
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    ask(&mut s, "step", json!({"kind": "basic"}));
    assert!(run(&mut s, 5.0));
    assert_eq!(ask(&mut s, "status", json!({}))["basicLine"], 30);
}

#[test]
fn opens_things() {
    let d = folder("open");
    let at = |n: &str| d.join(n).to_string_lossy().into_owned();
    let mut s = session();
    // BASIC as text, and as SAVE has it.
    std::fs::write(at("a.bas"), SQUARES).unwrap();
    let a = ask(&mut s, "open", json!({"path": at("a.bas")}));
    assert_eq!((&a["kind"], &a["lines"]), (&json!("basic"), &json!(4)));
    assert!(settle(&mut s).contains("25 KEPT"));
    // On a new disc, and off it again.
    ask(&mut s, "disc", json!({"do": "blank"}));
    ask(&mut s, "disc", json!({"do": "add", "from": at("a.bas")}));
    s.machine.type_text("NEW\nLOAD\"A.BAS\"\nRUN\n");
    let t = settle(&mut s);
    assert!(t.contains("25 KEPT"), "{t}");
    s.machine.type_text("SAVE\"B.BAS\",A\nBSAVE\"C.BIN\",&HC000,&HC010\n");
    settle(&mut s);
    ask(&mut s, "disc", json!({"do": "save", "path": at("a.dsk")}));
    let l = lone_command("look", &json!({"path": at("a.dsk")})).unwrap();
    assert_eq!(l["files"].as_array().unwrap().iter().map(|f| format!("{} {}", f["name"].as_str().unwrap(), f["kind"].as_str().unwrap())).collect::<Vec<_>>(), ["A.BAS BASIC", "B.BAS BASIC, as text", "C.BIN machine code"]);
    assert_eq!(ask(&mut s, "disc", json!({"do": "extract", "file": "a.bas", "text": true}))["text"], SQUARES);
    // It runs what's on it, if it wouldn't start itself.
    let a = ask(&mut s, "open", json!({"path": at("a.dsk")}));
    assert_eq!(a["start"], "RUN\"A.BAS\"");
    let t = settle(&mut s);
    assert!(t.contains("25 KEPT"), "{t}");
    // One that does start itself.
    std::fs::write(at("autoexec.bas"), "10 PRINT \"BY ITSELF\"\n").unwrap();
    lone_command("add", &json!({"path": at("a.dsk"), "from": at("autoexec.bas")})).unwrap();
    ask(&mut s, "open", json!({"path": at("a.dsk")}));
    let t = settle(&mut s);
    assert!(t.contains("BY ITSELF"), "{t}");
    // A folder as a disc.
    std::fs::create_dir(at("folder")).unwrap();
    std::fs::write(at("folder/a program with a long name.bas"), SQUARES).unwrap();
    let a = ask(&mut s, "open", json!({"path": at("folder")}));
    assert_eq!(a["files"][0]["name"], "APROGRAM.BAS");
    // A tape.
    ask(&mut s, "tape", json!({"do": "record"}));
    ask(&mut s, "set_listing", json!({"text": SQUARES, "restart": true}));
    ask(&mut s, "tape", json!({"do": "record"}));
    s.machine.type_text("CSAVE\"SQ\"\n");
    settle(&mut s);
    ask(&mut s, "tape", json!({"do": "finish", "path": at("a.cas")}));
    let a = ask(&mut s, "open", json!({"path": at("a.cas")}));
    assert_eq!((&a["files"][0]["name"], &a["files"][0]["kind"]), (&json!("SQ"), &json!("BASIC")));
    let t = settle(&mut s);
    assert!(t.contains("25 KEPT"), "{t}");
    // Machine code, from its source.
    std::fs::write(at("m.asm"), " org $c000\nstart: ld hl,text\nloop: ld a,(hl)\n or a\n ret z\n call CHPUT\n inc hl\n jr loop\ntext: db \"FROM SOURCE\",0\n").unwrap();
    let a = ask(&mut s, "open", json!({"path": at("m.asm")}));
    assert_eq!((&a["kind"], &a["entry"]), (&json!("source"), &json!(0xC000)));
    let t = settle(&mut s);
    assert!(t.contains("FROM SOURCE"), "{t}");
    lone_command("build", &json!({"path": at("m.asm"), "to": at("m.bin")})).unwrap();
    ask(&mut s, "open", json!({"path": at("m.bin")}));
    let t = settle(&mut s);
    assert!(t.contains("FROM SOURCE"), "{t}");
    // And a cartridge, on C-BIOS, which has nothing else.
    ask(&mut s, "set_machine", json!({"system": "cbios"}));
    assert!(s.command("open", &json!({"path": at("a.bas")})).unwrap_err().contains("C-BIOS"));
    std::fs::write(at("c.asm"), " org $4000\n db \"AB\"\n dw start\n ds 12\nstart: call INIT32\n ld hl,text\nloop: ld a,(hl)\n or a\nhere: jr z,here\n call CHPUT\n inc hl\n jr loop\ntext: db \"CARTRIDGE\",0\n").unwrap();
    ask(&mut s, "open", json!({"path": at("c.asm"), "stopAtStart": true}));
    assert!(run(&mut s, 20.0));
    let r = ask(&mut s, "status", json!({}));
    assert_eq!(r["place"], "start", "{r}");
    run(&mut s, 1.0);
    assert!(screen(&mut s).contains("CARTRIDGE"));
    assert!(s.command("open", &json!({"path": at("nothing.xyz")})).is_err());
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn debugs() {
    let d = folder("debug");
    let p = d.join("c.asm");
    std::fs::write(&p, " org $4000\n db \"AB\"\n dw start\n ds 12\nstart:\n call INIT32\n ei\nagain:\n call count\n jr again\ncount:\n ld hl,$c000\n inc (hl)\n ld a,(hl)\n out (VDP_DATA),a\n ret\n").unwrap();
    let mut s = session();
    ask(&mut s, "open", json!({"path": p.to_string_lossy()}));
    run(&mut s, 5.0);
    let b = ask(&mut s, "add_breakpoint", json!({"address": "count", "condition": "b[$c000] == 7"}));
    assert_eq!((&b["place"], &b["line"]), (&json!("count"), &json!(12)));
    assert!(run(&mut s, 5.0));
    assert_eq!(hex(&s.machine.board.ram[0xC000 ^ 0xC000..][..1]), "07");
    let stack = ask(&mut s, "call_stack", json!({}));
    assert_eq!((&stack[0]["name"], &stack[1]["name"]), (&json!("count"), &json!("again")));
    // Into, over, back, and out.
    let at = |s: &mut Session| ask(s, "registers", json!({}))["pc"].as_u64().unwrap();
    let from = at(&mut s);
    for k in ["into", "over"] {
        ask(&mut s, "step", json!({"kind": k}));
        assert!(run(&mut s, 1.0));
    }
    assert_eq!(ask(&mut s, "evaluate", json!({"expression": "hl"}))["value"], 0xC000);
    ask(&mut s, "back", json!({"count": 2}));
    assert_eq!(at(&mut s), from);
    ask(&mut s, "step", json!({"kind": "out"}));
    assert!(run(&mut s, 1.0));
    assert_eq!(ask(&mut s, "status", json!({}))["place"], "again+$3");
    // Backwards to the same place, 256 counts earlier it was the same too.
    let now = s.machine.board.now;
    let r = ask(&mut s, "reverse_continue", json!({}));
    assert!(r["reason"]["text"].as_str().unwrap().contains("count") && s.machine.board.now < now);
    // Watching memory, ports, lines and interrupts.
    ask(&mut s, "delete_breakpoint", json!({"all": true}));
    for (b, says) in [(json!({"kind": "write", "address": "$c000"}), "wrote"), (json!({"kind": "out", "address": "VDP_DATA"}), "sent"), (json!({"kind": "scanline", "line": 100}), "line 100"), (json!({"kind": "interrupt", "source": "frame"}), "end of the picture")] {
        ask(&mut s, "add_breakpoint", b);
        assert!(run(&mut s, 1.0), "{says}");
        let t = ask(&mut s, "stop_reason", json!({}))["text"].as_str().unwrap().to_string();
        assert!(t.contains(says), "{t}");
        ask(&mut s, "delete_breakpoint", json!({"all": true}));
    }
    // Every memory can be looked at and changed.
    let sizes = ask(&mut s, "memories", json!({}));
    for n in msx_core::session::SPACES {
        let size = sizes[n].as_u64().unwrap();
        if size > 0 && n != "registers" {
            ask(&mut s, "poke", json!({"space": n, "address": 0x4001 % size, "value": 0x55}));
            assert_eq!(ask(&mut s, "peek", json!({"space": n, "address": 0x4001 % size, "length": 1}))["hex"], "55", "{n}");
        }
    }
    let t = ask(&mut s, "disassemble", json!({"address": "count", "before": 2, "count": 8}));
    let l: Vec<&str> = t.as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()).collect();
    assert_eq!(l[..4], ["call count", "jr again", "ld hl,$C000", "inc (hl)"]);
    for w in ["screen", "map", "tiles", "sprites", "sprite", "palette"] {
        let (w, h, px) = msx_core::inspect::picture(&s.machine, w, &json!({})).unwrap();
        assert_eq!(w * h, px.len());
    }
    for n in ["hardware", "sprites", "machine", "trace", "profile", "timeline", "breakpoints", "source_files", "picture_log"] {
        ask(&mut s, n, json!({}));
    }
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn states_and_snapshots() {
    let mut s = session();
    ask(&mut s, "set_listing", json!({"text": SQUARES}));
    ask(&mut s, "keep", json!({"name": "before"}));
    let state = s.machine.save_state();
    s.machine.type_text("RUN\n");
    let a = settle(&mut s);
    let one = s.machine.save_state();
    // The same again from there, to the byte.
    s.load_state(&state).unwrap();
    s.machine.type_text("RUN\n");
    assert_eq!(settle(&mut s), a);
    assert!(s.machine.save_state() == one);
    // Into another machine altogether, and back to it as it was.
    ask(&mut s, "set_machine", json!({"machine": "msx1", "ram": 64, "drives": 0}));
    assert!(s.load_state(&state).is_err());
    ask(&mut s, "restore", json!({"name": "before"}));
    assert_eq!(ask(&mut s, "machine", json!({}))["machine"], "msx2+");
    s.machine.type_text("RUN\n");
    settle(&mut s);
    assert!(s.machine.save_state() == one);
    // Rewinding, and on again.
    let then = s.machine.board.now;
    run(&mut s, 3.0);
    ask(&mut s, "go_to", json!({"at": then}));
    assert!(s.machine.board.now >= then && s.machine.board.now < then + 100);
    assert!(s.load_state(&state[..state.len() / 2]).is_err() && s.load_state(b"nonsense").is_err());
}

#[test]
fn plays_from_a_state_as_it_would_have() {
    // Everything that's going on when it's saved, on a disc and a tape: it has to come to the same thing.
    let d = folder("deterministic");
    let p = d.join("a.bas");
    std::fs::write(&p, "10 PLAY\"O4L16CDEFGAB\",\"O2L8CCGG\"\n20 SCREEN 5:LINE(0,0)-(RND(1)*255,211),RND(1)*15,BF:SCREEN 1\n30 PRINT TIME\n40 GOTO 10\n").unwrap();
    let mut s = session();
    ask(&mut s, "open", json!({"path": p.to_string_lossy()}));
    run(&mut s, 2.3);
    let state = s.machine.save_state();
    let ends = |s: &mut Session| {
        run(s, 2.0);
        s.machine.save_state()
    };
    let one = ends(&mut s);
    s.load_state(&state).unwrap();
    assert!(ends(&mut s) == one);
    std::fs::remove_dir_all(&d).unwrap();
}
