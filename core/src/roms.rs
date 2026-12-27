//! The ROMs in the machine: the free ones MacMSX comes with, or someone's
//! own, told apart by what's in them.

use crate::cart::{crc, sha1};
use crate::fdc::Wiring;
use crate::zip;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// The BIOS, and usually BASIC with it: 32K.
    Main,
    /// What's extra in an MSX2's: 16K, or 48K with a kanji driver.
    Sub,
    /// Kanji on the screen, from an MSX2+: 32K.
    Driver,
    Disk,
    Music,
    /// The shapes of kanji.
    Kanji,
    Unknown,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self { Kind::Main => "main", Kind::Sub => "sub", Kind::Driver => "driver", Kind::Disk => "disk", Kind::Music => "music", Kind::Kanji => "kanji", Kind::Unknown => "unknown" }
    }
    pub fn title(self) -> &'static str {
        match self { Kind::Main => "BIOS and BASIC", Kind::Sub => "sub-ROM", Kind::Driver => "kanji driver", Kind::Disk => "disc ROM", Kind::Music => "MSX-MUSIC", Kind::Kanji => "kanji", Kind::Unknown => "unknown" }
    }
}

pub const MACHINES: [&str; 3] = ["MSX1", "MSX2", "MSX2+"];

#[derive(Clone, PartialEq, Debug)]
pub struct Rom {
    pub kind: Kind,
    pub name: String,
    pub data: Vec<u8>,
    pub crc: u32,
    /// It's on the list.
    pub known: bool,
    /// Which MSX it's for (0 to 2), if it's a main or a sub-ROM: 3's a turbo R's.
    pub generation: u8,
    /// Where the disc ROM's controller is, if it's one that's here.
    pub wiring: Option<Wiring>,
}

/// From openMSX's descriptions of machines: the start of a file's SHA-1, what's in it and where, how its disc controller's wired or which MSX it's from, and whose it is.
static KNOWN: &str = include_str!("data/roms.txt");

fn has(d: &[u8], w: &[u8]) -> bool {
    d.windows(w.len()).any(|x| x == w)
}
fn word(d: &[u8], at: usize) -> u16 {
    d.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

impl Rom {
    fn new(kind: Kind, name: String, d: &[u8], known: bool) -> Rom {
        let generation = match kind { Kind::Main => d[0x2D].min(3), Kind::Sub => 1, _ => 0 };
        Rom { kind, name, crc: crc(d), data: d.to_vec(), known, generation, wiring: if kind == Kind::Disk { wiring(d) } else { None } }
    }
    pub fn has_basic(&self) -> bool {
        self.kind == Kind::Main && has(&self.data, b"Syntax error")
    }
    /// It was sold in Japan: other characters, and a keyboard to match.
    pub fn japanese(&self) -> bool {
        self.kind == Kind::Main && self.data[0x2B] & 15 == 0
    }
    pub fn japanese_keys(&self) -> bool {
        self.kind == Kind::Main && self.data[0x2C] & 15 == 0
    }
    pub fn pal(&self) -> bool {
        self.kind == Kind::Main && self.data[0x2B] & 0x80 != 0
    }
    pub fn region(&self) -> Region {
        if self.japanese() { Region::Japan } else if self.pal() { Region::Europe } else { Region::World }
    }
    /// What having it does for you.
    pub fn unlocks(&self) -> String {
        match self.kind {
            Kind::Main if self.generation > 2 => "It’s a turbo R’s, which MacMSX isn’t.".into(),
            Kind::Main if self.name.starts_with("zerobas") => format!("A free BIOS and BASIC for an {}, written afresh. Most things run, but not what depends on Microsoft’s own code.", MACHINES[self.generation as usize]),
            Kind::Main if self.name.contains("C-BIOS") => format!("A free BIOS for an {}. It runs cartridges and starts MSX-DOS, but has no BASIC or tapes.", MACHINES[self.generation as usize]),
            Kind::Main => format!("Makes MacMSX a real {}{}: tapes, discs and BASIC programs run as they did on one.", MACHINES[self.generation as usize], if self.has_basic() { ", with Microsoft’s BASIC" } else { "" }),
            Kind::Sub => format!("The other half of an {}’s BIOS: it goes with a main ROM of the same sort.", MACHINES[self.generation.min(2) as usize]),
            Kind::Driver => "Kanji on the screen in BASIC, on an MSX2+: CALL KANJI.".into(),
            Kind::Disk if self.name.starts_with("zerobas") => "Discs, with a free Disk BASIC.".into(),
            Kind::Disk if self.name.contains("C-BIOS") => "Discs with MSX-DOS on, and those that start by themselves.".into(),
            Kind::Disk if self.wiring.is_some() => "Discs: Microsoft’s Disk BASIC, and starting MSX-DOS.".into(),
            Kind::Disk => "It’s for a disc controller that MacMSX doesn’t have, so the one that’s included is used instead.".into(),
            Kind::Music => "CALL MUSIC in BASIC, and FM sound in the games that ask for it by name.".into(),
            Kind::Kanji => "The shapes of kanji, for the programs that draw them.".into(),
            Kind::Unknown => String::new(),
        }
    }
}

/// Where a disc ROM expects its controller to be, by the addresses it uses most.
fn wiring(d: &[u8]) -> Option<Wiring> {
    let mut n = [0; 128];
    for w in d.windows(2).filter(|w| w[1] == 0x7F && w[0] >= 0x80) {
        n[w[0] as usize - 128] += 1;
    }
    let sum = |a: usize, b: usize| (a..=b).map(|i| n[i - 128]).sum::<i32>();
    let (national, philips, other) = (sum(0xB8, 0xBF).max(sum(0x80, 0x87)), sum(0xF8, 0xFF), sum(0xF0, 0xF7).max(sum(0xC0, 0xCF)));
    if national + philips < 6 || other > national.max(philips) {
        return None;
    }
    if national > philips {
        return Some(Wiring::National);
    }
    // (All three registers after the data one are used by Philips's; none is by the other chip's, whose data's where theirs is.)
    if n[0x7D] > 0 && n[0x7F] > 0 { Some(Wiring::Philips) } else if n[0x7C] == 0 && n[0x7A] > 0 && n[0x7B] > 0 { Some(Wiring::Toshiba) } else { None }
}

/// What's in a file: from the list, or failing that from how it's laid out. One machine's whole firmware can have several.
pub fn identify(d: &[u8]) -> Vec<Rom> {
    let h: String = if d.len() <= 4 << 20 && d.len() >= 0x2000 { sha1(d)[..8].iter().map(|b| format!("{b:02x}")).collect() } else { return vec![] };
    let mut out: Vec<Rom> = vec![];
    for l in KNOWN.lines().filter(|l| l.starts_with(&h)) {
        let w: Vec<&str> = l.splitn(6, ' ').collect();
        let kind = match w[1] { "main" => Kind::Main, "sub" => Kind::Sub, "driver" => Kind::Driver, "disk" => Kind::Disk, "music" => Kind::Music, _ => Kind::Kanji };
        let (at, n) = (usize::from_str_radix(w[2], 16).unwrap_or(0), usize::from_str_radix(w[3], 16).unwrap_or(0));
        let part = if n == 0 { d } else { d.get(at..at + n).unwrap_or(d) };
        if kind == Kind::Main && part.len() < 0x8000 {
            continue;
        }
        let mut r = Rom::new(kind, w[5].into(), part, true);
        if kind == Kind::Disk {
            r.wiring = match w[4] { "National" => Some(Wiring::National), "Philips" | "Sony" => Some(Wiring::Philips), "TC8566AF" => Some(Wiring::Toshiba), _ => None };
        }
        if kind == Kind::Sub {
            // (Which can't be told from what's in it.)
            r.generation = w[4].parse().unwrap_or(1);
        }
        out.push(r);
    }
    if !out.is_empty() {
        return out;
    }
    // (The free ones have their own name in them somewhere: they change too often to list.)
    let free = |d: &[u8]| has(d, b"C-BIOS") || has(d, b"zerobas");
    let one = |kind, name: &str, d: &[u8]| {
        let mut r = Rom::new(kind, name.into(), d, false);
        if kind == Kind::Main && free(d) {
            r.name = if r.has_basic() { "zerobas" } else { "C-BIOS" }.into();
        }
        vec![r]
    };
    let main = |d: &[u8]| d.len() >= 0x8000 && d[0] == 0xF3 && d[0x2D] < 4 && d[0x18] == 0xC3 && d[0x20] == 0xC3 && d[0x9C] == 0xC3 && word(d, 6) & 0xFF00 != 0 && d[6] == 0x98;
    let music = has(d, b"APRLOPLL") || has(d, b"PAC2OPLL");
    let disk = |d: &[u8]| d.len() == 0x4000 && d.starts_with(b"AB") && d[0x10] == 0xC3 && d[0x13] == 0xC3 && d[0x16] == 0xC3;
    match d.len() {
        0x4000 | 0x8000 | 0x1_0000 if music && !d.starts_with(&[0xF3]) => one(Kind::Music, "MSX-MUSIC", d),
        0x4000 if disk(d) => one(Kind::Disk, "A disc ROM", d),
        // (Some dumps of them are of twice what's there.)
        0x8000 if d.starts_with(b"AB") && disk(&d[..0x4000]) && wiring(&d[..0x4000]).is_some() => one(Kind::Disk, "A disc ROM", &d[..0x4000]),
        0x4000 | 0xC000 if d.starts_with(b"CD") => one(Kind::Sub, "A sub-ROM", d),
        0x8000 | 0xC000 | 0x1_0000 if main(d) => {
            let mut l = one(Kind::Main, if d[0x2D] == 0 { "An MSX1’s BIOS" } else if d[0x2D] == 1 { "An MSX2’s BIOS" } else { "An MSX2+’s BIOS" }, &d[..0x8000]);
            // (And some have the sub-ROM after it.)
            if d.get(0x8000..0x8002) == Some(b"CD") {
                l.extend(one(Kind::Sub, "A sub-ROM", &d[0x8000..0xC000]));
            }
            l
        }
        // A font: punctuation has few dots to it, and what's common has many. (There are 64 in each 2K, of 16 dots by 16.)
        0x2_0000 | 0x4_0000 if {
            let dots = |i: usize| d[i * 0x800..][..0x800].iter().map(|b| b.count_ones()).sum::<u32>();
            (50..3500).contains(&dots(1)) && (16..48).all(|i| (3000..7500).contains(&dots(i)))
        } => one(Kind::Kanji, "A kanji font", d),
        _ => vec![],
    }
}

/// Where a machine was sold: its characters and keyboard, and whether its picture's at 50 Hz or 60.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Region {
    #[default]
    World,
    Europe,
    Japan,
}
pub const REGIONS: [(&str, Region, &str); 3] = [("international", Region::World, "International, 60 Hz"), ("europe", Region::Europe, "Europe, 50 Hz"), ("japan", Region::Japan, "Japan, 60 Hz")];
impl Region {
    pub fn name(self) -> &'static str {
        REGIONS.iter().find(|r| r.1 == self).unwrap().0
    }
}

/// Whose BIOS to use.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum System {
    /// Somebody's own, if there's one that suits, or else the included one that has BASIC.
    #[default]
    Auto,
    Basic,
    Cbios,
}
pub const SYSTEMS: [(&str, System); 3] = [("auto", System::Auto), ("basic", System::Basic), ("cbios", System::Cbios)];
impl System {
    pub fn name(self) -> &'static str {
        SYSTEMS.iter().find(|s| s.1 == self).unwrap().0
    }
}

/// The set in a machine.
#[derive(Clone, Default)]
pub struct Set {
    pub main: Option<Arc<Rom>>,
    /// What the included ones put on the screen as they start.
    pub logo: Option<Arc<Vec<u8>>>,
    pub sub: Option<Arc<Rom>>,
    pub driver: Option<Arc<Rom>>,
    pub disk: Option<Arc<Rom>>,
    pub music: Option<Arc<Rom>>,
    pub kanji: Option<Arc<Rom>>,
    /// The main one is somebody's own.
    pub own: bool,
}
impl Set {
    pub fn all(&self) -> impl Iterator<Item = &Arc<Rom>> {
        [&self.main, &self.sub, &self.driver, &self.disk, &self.music, &self.kanji].into_iter().flatten()
    }
    pub fn marks(&self) -> [u32; 6] {
        [&self.main, &self.sub, &self.driver, &self.disk, &self.music, &self.kanji].map(|r| r.as_ref().map_or(0, |r| r.crc))
    }
    pub fn has_basic(&self) -> bool {
        self.main.as_ref().is_some_and(|m| m.has_basic())
    }
    pub fn japanese(&self) -> bool {
        self.main.as_ref().is_some_and(|m| m.japanese())
    }
}

/// All there is to choose from.
#[derive(Clone, Default)]
pub struct Library {
    included: Vec<(String, Arc<Rom>)>,
    logos: Vec<(String, Arc<Vec<u8>>)>,
    pub own: Vec<Arc<Rom>>,
}

impl Library {
    /// The ones that come with it, in a ZIP: `basic/` is zerobas and `cbios/` is C-BIOS.
    pub fn new(d: &[u8]) -> Result<Library, String> {
        let mut l = Library::default();
        for (n, d) in zip::files(d)? {
            let base = n.rsplit('/').next().unwrap_or("");
            let maker = if n.starts_with("basic/") { "zerobas" } else { "C-BIOS" };
            let kind = match base {
                b if b.starts_with("cbios_main") => Kind::Main,
                b if b.starts_with("cbios_sub") => Kind::Sub,
                "cbios_disk.rom" => Kind::Disk,
                "cbios_music.rom" => Kind::Music,
                "cbios_kanji.rom" => Kind::Kanji,
                "cbios_kanji_driver.rom" => Kind::Driver,
                b if b.starts_with("cbios_logo") => {
                    l.logos.push((n, Arc::new(d)));
                    continue;
                }
                _ => continue,
            };
            let mut r = Rom::new(kind, format!("{maker}{}", match kind { Kind::Main => "", Kind::Sub => "’s sub-ROM", Kind::Disk => "’s disc ROM", Kind::Music => "’s MSX-MUSIC", Kind::Kanji => "’s kanji, from Shinonome", _ => "’s kanji driver" }), &d, true);
            if kind == Kind::Disk {
                r.wiring = Some(Wiring::National);
            }
            if kind == Kind::Sub {
                r.generation = if base.contains('+') { 2 } else { 1 };
            }
            l.included.push((n, Arc::new(r)));
        }
        if l.included.iter().filter(|r| r.1.kind == Kind::Main).count() < 6 {
            return Err("The ROMs that come with MacMSX aren’t all there.".into());
        }
        Ok(l)
    }

    /// Chooses the ones for a machine.
    pub fn fit(&self, generation: u8, region: Option<Region>, system: System) -> Set {
        let mine = |k: Kind| self.own.iter().filter(move |r| r.kind == k);
        let mut set = Set::default();
        if system == System::Auto {
            // (An MSX2's BIOS is in two halves, and one's no good without the other.)
            let sub = mine(Kind::Sub).min_by_key(|s| (s.generation != generation, !s.known));
            let main = mine(Kind::Main).filter(|m| m.generation == generation && (generation == 0 || sub.is_some())).min_by_key(|m| (region.is_some_and(|r| r != m.region()), !m.known));
            if let Some(m) = main {
                // The sub-ROM that's from the same machine, if it's there.
                let sub = mine(Kind::Sub).find(|s| s.known && m.known && s.name == m.name).or(sub);
                (set.main, set.own) = (Some(m.clone()), true);
                set.sub = sub.filter(|_| generation > 0).cloned();
                set.driver = mine(Kind::Driver).next().filter(|_| generation == 2 && set.sub.as_ref().is_some_and(|s| s.data.len() == 0x4000)).cloned();
            }
        }
        let folder = if system == System::Cbios { "cbios" } else { "basic" };
        let which = ["1", "2", "2+"][generation as usize];
        let get = |n: String| self.included.iter().find(|r| r.0 == n).map(|r| r.1.clone());
        if set.main.is_none() {
            let r = match region.unwrap_or_default() { Region::World => "", Region::Europe => "_eu", Region::Japan => "_jp" };
            set.main = get(format!("{folder}/cbios_main_msx{which}{r}.rom"));
            set.logo = self.logos.iter().find(|l| l.0 == format!("{folder}/cbios_logo_msx{which}.rom")).map(|l| l.1.clone());
            set.sub = get(format!("{folder}/cbios_sub_msx{which}.rom"));
            set.driver = get("basic/cbios_kanji_driver.rom".into()).filter(|_| generation == 2 && folder == "basic");
        }
        // (With somebody's BIOS, their other ROMs; and the ones that are included for whatever they haven't got. Theirs need a real BIOS, but these don't mind.)
        let own = |k: Kind| mine(k).filter(|r| set.own && (k != Kind::Disk || r.wiring.is_some())).min_by_key(|r| (!r.known, set.main.as_ref().is_some_and(|m| m.name != r.name))).cloned();
        set.disk = own(Kind::Disk).or_else(|| get(format!("{folder}/cbios_disk.rom")));
        set.music = own(Kind::Music).or_else(|| get(format!("{folder}/cbios_music.rom")));
        set.kanji = mine(Kind::Kanji).next().cloned().or_else(|| get("basic/cbios_kanji.rom".into()));
        set
    }

    /// What's missing, or can't be used, in plain words: for whoever added some and wonders.
    pub fn advice(&self, generation: u8) -> Vec<String> {
        let mine = |k: Kind| self.own.iter().filter(move |r| r.kind == k);
        let mut out = vec![];
        for g in 1..3u8 {
            if mine(Kind::Main).any(|m| m.generation == g) && mine(Kind::Sub).next().is_none() {
                out.push(format!("Your {} BIOS needs its sub-ROM too, so the included one’s used until you add it.", MACHINES[g as usize]));
            }
        }
        if mine(Kind::Sub).next().is_some() && !mine(Kind::Main).any(|m| m.generation > 0 && m.generation < 3) {
            out.push("There’s a sub-ROM, but no MSX2’s main BIOS for it to go with yet.".into());
        }
        if let Some(m) = mine(Kind::Main).find(|m| m.generation < 3).filter(|_| !mine(Kind::Main).any(|m| m.generation == generation)) {
            out.push(format!("Your BIOS is for an {}: choose that as the machine to use it.", MACHINES[m.generation as usize]));
        }
        if mine(Kind::Disk).next().is_some() && !mine(Kind::Main).any(|m| m.generation < 3) {
            out.push("There’s a disc ROM, but it needs a real BIOS with BASIC to work with, so the included one’s used until you add one.".into());
        }
        out
    }
}

pub struct Found {
    pub roms: Vec<Rom>,
    pub origin: String,
    /// Its file in the folder.
    pub file: String,
    pub had: bool,
}
#[derive(Default)]
pub struct Report {
    pub found: Vec<Found>,
    pub rejected: Vec<(String, String)>,
}

/// A name in the folder that isn't taken.
fn free(folder: &Path, name: &str) -> PathBuf {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, "rom"));
    let clean = |s: &str| s.chars().map(|c| if matches!(c, '/' | ':' | '\\') || c.is_control() { '-' } else { c }).collect::<String>();
    let (stem, ext) = (clean(stem.trim_start_matches('.')), clean(ext));
    (1..).map(|n| folder.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") })).find(|p| !p.exists()).unwrap()
}

/// Why something that was added by itself isn't any use.
fn why(d: &[u8]) -> String {
    if d.starts_with(b"AB") {
        "It’s a cartridge, not one of the machine’s own ROMs: open it to play it.".into()
    } else if crate::disc::Disc::is(d) {
        "It’s a disc, not a ROM: open it to use it.".into()
    } else if d.len() % 0x2000 != 0 || d.is_empty() {
        "It isn’t the size of an MSX’s ROM.".into()
    } else {
        "It isn’t a ROM MacMSX knows.".into()
    }
}

/// Finds ROMs among files, folders and ZIPs, and copies them into `folder`. A BIOS and BASIC in two halves are put together.
pub fn add(paths: &[String], folder: &Path) -> Result<Report, String> {
    let mut r = Report::default();
    // (Its name, where it was, what's in it, and whether it was given by itself.)
    type File = (String, String, Vec<u8>, bool);
    let mut all: Vec<File> = vec![];
    fn walk(p: &Path, depth: u32, all: &mut Vec<File>, r: &mut Report) {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if p.is_dir() {
            let mut l: Vec<PathBuf> = std::fs::read_dir(p).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default();
            l.sort();
            for x in l.into_iter().filter(|x| !x.is_symlink() && !x.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))) {
                if all.len() < 5000 && (depth < 4 || !x.is_dir()) {
                    walk(&x, depth + 1, all, r);
                }
            }
            return;
        }
        if depth > 0 && std::fs::metadata(p).is_ok_and(|m| m.len() > 16 << 20) {
            return;
        }
        match std::fs::read(p) {
            Ok(d) if zip::is(&d) => match zip::files(&d) {
                Ok(l) => all.extend(l.into_iter().map(|f| (f.0.rsplit('/').next().unwrap_or("").to_string(), format!("{name}: {}", f.0), f.1, false))),
                Err(e) => r.rejected.push((name, e)),
            },
            Ok(d) => all.push((name.clone(), name, d, depth == 0)),
            Err(e) if depth == 0 => r.rejected.push((name, format!("It can’t be read: {e}."))),
            Err(_) => {}
        }
    }
    for p in paths {
        walk(Path::new(p), 0, &mut all, &mut r);
    }
    // The BIOS's 16K and BASIC's, from two chips.
    let first = all.iter().find(|f| f.2.len() == 0x4000 && f.2[0] == 0xF3 && f.2[0x18] == 0xC3).cloned();
    let second = all.iter().find(|f| f.2.len() == 0x4000 && !f.2.starts_with(b"AB") && !f.2.starts_with(b"CD") && has(&f.2, b"Syntax error")).cloned();
    if let (Some(a), Some(b)) = (first, second) {
        let d = [&a.2[..], &b.2].concat();
        if !identify(&d).is_empty() {
            all.retain(|f| f.2 != a.2 && f.2 != b.2);
            all.push((a.0, format!("{} and {}", a.1, b.1), d, false));
        }
    }
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let mut there: Vec<(String, u32)> = std::fs::read_dir(folder).map(|d| d.filter_map(|e| e.ok()).filter_map(|e| Some((e.file_name().to_string_lossy().into_owned(), crc(&std::fs::read(e.path()).ok()?)))).collect()).unwrap_or_default();
    for (name, origin, d, alone) in all {
        let roms = identify(&d);
        let sum = crc(&d);
        if roms.is_empty() {
            if alone {
                r.rejected.push((origin, why(&d)));
            }
            continue;
        }
        if let Some((file, _)) = there.iter().find(|t| t.1 == sum) {
            if !r.found.iter().any(|f| f.file == *file) {
                r.found.push(Found { roms, origin, file: file.clone(), had: true });
            }
            continue;
        }
        let to = free(folder, &name);
        std::fs::write(&to, &d).map_err(|e| format!("“{name}” couldn’t be copied: {e}."))?;
        let file = to.file_name().unwrap().to_string_lossy().into_owned();
        there.push((file.clone(), sum));
        r.found.push(Found { roms, origin, file, had: false });
    }
    Ok(r)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn included() -> Vec<u8> {
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../resources/roms/roms.zip")).unwrap()
    }

    #[test]
    fn told_apart() {
        let l = Library::new(&included()).unwrap();
        for (n, r) in &l.included {
            let i = identify(&r.data);
            assert_eq!(i.first().map(|i| i.kind), Some(r.kind).filter(|k| *k != Kind::Driver), "{n}");
            assert!(r.kind != Kind::Disk || i[0].wiring == Some(Wiring::National));
        }
        let basic = l.fit(1, None, System::Auto);
        assert!(basic.has_basic() && !basic.own && basic.sub.is_some() && !basic.japanese());
        let c = l.fit(2, Some(Region::Japan), System::Cbios);
        assert!(!c.has_basic() && c.japanese() && c.main.unwrap().generation == 2);
    }

    #[test]
    fn halves_and_pairs() {
        // Real ones can't be here, so these are the included ones as if they were somebody's.
        let l = Library::new(&included()).unwrap();
        let all = l.clone();
        let get = |n: &str| all.included.iter().find(|r| r.0 == n).unwrap().1.data.clone();
        let to = std::env::temp_dir().join(format!("macmsx-roms-{}", std::process::id()));
        let (from, folder) = (to.join("from"), to.join("to"));
        std::fs::create_dir_all(&from).unwrap();
        let main = get("basic/cbios_main_msx1_eu.rom");
        std::fs::write(from.join("bios.bin"), &main[..0x4000]).unwrap();
        std::fs::write(from.join("basic.bin"), &main[0x4000..]).unwrap();
        std::fs::write(from.join("game.rom"), [b"AB".as_slice(), &[0; 0x3FFE]].concat()).unwrap();
        std::fs::write(from.join("msx2.rom"), get("basic/cbios_main_msx2.rom")).unwrap();
        let r = add(&[from.to_string_lossy().into()], &folder).unwrap();
        assert_eq!(r.found.iter().map(|f| f.roms[0].kind).collect::<Vec<_>>(), [Kind::Main, Kind::Main]);
        let again = add(&[from.join("game.rom").to_string_lossy().into(), from.join("msx2.rom").to_string_lossy().into()], &folder).unwrap();
        assert!(again.found[0].had && again.rejected[0].1.contains("cartridge"));
        let mut l = l;
        l.own = r.found.iter().flat_map(|f| f.roms.clone()).map(Arc::new).collect();
        assert!(l.fit(0, None, System::Auto).own && !l.fit(1, None, System::Auto).own);
        assert!(l.advice(0).iter().any(|a| a.contains("sub-ROM")));
        l.own.push(Arc::new(identify(&get("basic/cbios_sub_msx2.rom")).remove(0)));
        assert!(l.fit(1, None, System::Auto).own && l.advice(0).is_empty());
        std::fs::remove_dir_all(&to).unwrap();
    }
}
