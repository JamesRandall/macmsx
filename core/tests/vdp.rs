//! The video chips against actual ones: programs that ask them when things happen, and what three real machines
//! answered, from https://github.com/MBilderbeek/vdp-measurements. Say where that is in VDP_MEASUREMENTS.
//! How they're compared is its own `score_edges.py` and `score_irq.py`, over again.

use msx_core::session::Session;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

/// Runs one of its discs to its end, and gives back the files it made.
fn go(disc: &Path, machine: &str) -> BTreeMap<String, String> {
    let mut s = Session::new(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/roms/roms.zip")).unwrap()).unwrap();
    s.command("options", &json!({"rewind": false})).unwrap();
    s.command("set_machine", &json!({"machine": machine, "region": "europe", "fastDiscs": true})).unwrap();
    s.command("open", &json!({"path": disc.to_string_lossy()})).unwrap();
    for _ in 0..120 {
        let end = s.machine.board.now + 60 * msx_core::board::HZ;
        while s.machine.board.now < end {
            s.run(end - s.machine.board.now);
            s.machine.board.sound.output.clear();
        }
        if s.machine.ready() {
            break;
        }
    }
    let d = s.machine.board.fdc.drives[0].disc.clone().unwrap();
    let out: BTreeMap<String, String> = d.files().iter().filter(|f| f.name().ends_with(".TXT")).map(|f| (f.name().to_lowercase(), String::from_utf8_lossy(&d.read(f)).replace('\x1A', ""))).collect();
    assert!(!out.is_empty(), "{}: {}", disc.display(), s.machine.screen_text().join("\n"));
    out
}

/// At each moment it was asked, how many times it gave each answer.
fn rows(t: &str, n: usize) -> Vec<(f64, Vec<f64>)> {
    let mut m: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for l in t.lines() {
        let v: Vec<u32> = l.split_whitespace().map_while(|x| x.parse().ok()).collect();
        if v.len() > n && v[1..=n].iter().sum::<u32>() > 0 && l.split_whitespace().count() == n + 1 {
            m.insert(v[0], v[1..=n].to_vec());
        }
    }
    m.into_iter().map(|(e, c)| (e as f64, { let all: u32 = c.iter().sum(); c.iter().map(|x| *x as f64 / all as f64).collect() })).collect()
}
/// Where the usual answer changes, and from which to which.
fn edges(r: &[(f64, Vec<f64>)]) -> Vec<(f64, usize, usize)> {
    let most = |f: &[f64]| (0..3).rev().max_by(|a, b| f[*a].total_cmp(&f[*b])).unwrap();
    r.windows(2).filter_map(|w| {
        let (a, b) = (most(&w[0].1), most(&w[1].1));
        let (x1, x2) = (w[0].1[b], w[1].1[b]);
        (a != b).then(|| (w[0].0 + (w[1].0 - w[0].0) * if x1 != x2 { (0.5 - x1) / (x2 - x1) } else { 0.5 }, a, b))
    }).collect()
}
fn distance(real: &str, ours: &str, shift: bool) -> (f64, usize) {
    let (r, o) = (edges(&rows(real, 3)), edges(&rows(ours, 3)));
    let at = |s: f64| r.iter().map(|(p, a, b)| o.iter().filter(|x| (x.1, x.2) == (*a, *b)).map(|x| (x.0 - s - p).abs()).fold(3.0, f64::min)).sum::<f64>();
    (if shift { (-8..=8).map(|s| at(s as f64)).fold(f64::MAX, f64::min) } else { at(0.0) }, r.len())
}
/// From when it stops being seen, to when it's come as an interrupt before anybody looked.
fn pulse(t: &str) -> Option<f64> {
    let r: Vec<(f64, f64)> = rows(t, 4).into_iter().filter(|r| r.0 >= 25.0).map(|r| (r.0, r.1[2])).collect();
    let cross = |from: usize, rising: bool| (from..r.len().saturating_sub(1)).find(|i| if rising { r[*i].1 < 0.5 && r[i + 1].1 >= 0.5 } else { r[*i].1 >= 0.5 && r[i + 1].1 < 0.5 }).map(|i| (r[i].0 + (r[i + 1].0 - r[i].0) * (0.5 - r[i].1) / (r[i + 1].1 - r[i].1), i + 1));
    let (from, i) = cross(0, false)?;
    Some(cross(i, true)?.0 - from)
}

#[test]
fn flags_when_real_ones_have_them() {
    let Ok(root) = std::env::var("VDP_MEASUREMENTS") else { return };
    let root = Path::new(&root).join("vdp-status-race");
    let real = |p: String| std::fs::read(root.join(p)).ok().map(|b| String::from_utf8_lossy(&b).replace('\x1A', ""));
    let (mut total, mut count, mut wrong) = (0.0, 0, vec![]);
    for (machine, name, shift) in [("msx2", "hb-f700d", false), ("msx2+", "nms8250-v9958", true)] {
        for kind in ["race", "s5", "mode", "irq", "irqh", "irqh2"] {
            if std::env::var("ONLY").is_ok_and(|o| !o.split(',').any(|k| k == kind)) {
                continue;
            }
            for (f, ours) in go(&root.join("joint-fit/disks").join(kind), machine) {
                if let Ok(to) = std::env::var("KEEP") {
                    std::fs::write(Path::new(&to).join(format!("{name}-{f}")), &ours).unwrap();
                }
                let n = f.as_bytes();
                let flag = |c: u8| ["f", "fh", "vr"].get(c.wrapping_sub(b'0') as usize).copied().unwrap_or("");
                let part = |a: usize, b: usize| String::from_utf8_lossy(&n[a..b]).to_string();
                if kind.starts_with("irq") {
                    let screen = if n[1] == b'g' { "screen5" } else { "text" };
                    let Some(r) = real(format!("output-delay/{name}-{kind}-{screen}.txt")) else { continue };
                    let (Some(a), Some(b)) = (pulse(&ours), pulse(&r)) else { wrong.push(format!("{name} {f}: nothing to go by")); continue };
                    println!("{name:14} {kind:6} {f:14} {:+.1}", a - b);
                    if (a - b).abs() > 2.0 {
                        wrong.push(format!("{name} {kind} {f}: {:+.1}", a - b));
                    }
                    continue;
                }
                let r = match kind {
                    "race" => real(format!("flag-race/{name}-{}.txt", flag(n[5]))),
                    "s5" => real(format!("flag-positions/{name}-{}-screen5.txt", flag(n[3]))),
                    _ => real(format!("flag-positions/{name}-mode-{}-{}{}.txt", n[1] as char, part(2, 4), if n[4] == b'n' { String::new() } else { format!("-r18-{}", n[4] as char) })),
                };
                let Some(r) = r else { continue };
                let (d, n) = distance(&r, &ours, shift);
                println!("{name:14} {kind:6} {f:14} {d:5.1} over {n} edges");
                if d > n as f64 {
                    wrong.push(format!("{name} {kind} {f}: {d:.1} over {n} edges"));
                }
                total += d;
                count += n;
            }
        }
    }
    println!("{total:.1} of the processor's clocks out altogether, over {count} edges");
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
