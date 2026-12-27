//! 3½-inch discs, as images of their sectors (DSK), and the files MSX-DOS
//! and Disk BASIC keep on them: FAT12, as an early PC's.

pub const SECTOR: usize = 512;

#[derive(Clone, PartialEq, Debug)]
pub struct Disc {
    pub data: Vec<u8>,
    pub tracks: u8,
    pub sides: u8,
    pub sectors: u8,
    pub protected: bool,
    /// Counts up each time it's written to, so whoever keeps the file knows to.
    pub writes: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// As it's kept: eight characters and three, with spaces.
    pub raw: [u8; 11],
    pub attributes: u8,
    pub size: u32,
    pub cluster: u16,
    pub time: u16,
    pub date: u16,
    /// Where its entry is.
    entry: usize,
}
impl File {
    pub fn name(&self) -> String {
        let part = |b: &[u8]| b.iter().map(|c| crate::keys::shown(*c, false)).collect::<String>().trim_end().to_string();
        let (n, e) = (part(&self.raw[..8]), part(&self.raw[8..]));
        if e.is_empty() { n } else { format!("{n}.{e}") }
    }
    pub fn is_folder(&self) -> bool {
        self.attributes & 0x10 != 0
    }
    /// When it was written, as YYYY-MM-DD HH:MM, if it says.
    pub fn written(&self) -> Option<String> {
        let (d, t) = (self.date, self.time);
        (d != 0).then(|| format!("{}-{:02}-{:02} {:02}:{:02}", 1980 + (d >> 9), d >> 5 & 15, d & 31, t >> 11, t >> 5 & 63))
    }
}

/// How the parts of it are laid out.
struct Layout {
    cluster: usize,
    /// Where the tables, the folder and the files start, in sectors.
    fat: usize,
    fat_size: usize,
    fats: usize,
    folder: usize,
    entries: usize,
    files: usize,
    clusters: usize,
}

/// (Bytes, tracks, sides, sectors) that images come in.
const SIZES: [(usize, u8, u8, u8); 6] = [(737_280, 80, 2, 9), (655_360, 80, 2, 8), (368_640, 80, 1, 9), (327_680, 80, 1, 8), (184_320, 40, 1, 9), (163_840, 40, 1, 8)];

/// An MSX's name for a file, from a Mac's: up to eight letters and three.
pub fn short(name: &str) -> [u8; 11] {
    let (n, e) = name.rsplit_once('.').unwrap_or((name, ""));
    let mut out = [b' '; 11];
    let clean = |s: &str, n: usize| s.chars().filter(|c| *c != ' ' && *c != '.').map(|c| {
        let c = c.to_ascii_uppercase();
        if c.is_ascii_alphanumeric() || "$&#@!%'()-{}_^~`".contains(c) { c as u8 } else { crate::keys::code(c, false).filter(|c| *c >= 0x80).unwrap_or(b'_') }
    }).take(n).collect::<Vec<u8>>();
    let (n, e) = (clean(n, 8), clean(e, 3));
    out[..n.len()].copy_from_slice(&n);
    out[8..8 + e.len()].copy_from_slice(&e);
    out
}

/// Starts nothing: it says so, and goes back to BASIC, as an MSX does when what's in the drive has no system on it.
const BOOT: [u8; 1] = [0xC9];

impl Disc {
    pub fn is(d: &[u8]) -> bool {
        SIZES.iter().any(|s| s.0 == d.len()) && (matches!(d[0], 0xEB | 0xE9) || matches!(d[SECTOR], 0xF8..))
    }

    pub fn open(d: &[u8]) -> Result<Disc, String> {
        if d.is_empty() || d.len() % SECTOR != 0 || d.len() > 1_474_560 {
            return Err("That isn’t an image of an MSX disc: they’re up to 720K, in sectors of 512 bytes.".into());
        }
        let word = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]) as usize;
        let total = d.len() / SECTOR;
        // What its first sector says, if that's likely; or its table's first byte; or its size.
        let (sectors, sides) = (word(0x18), word(0x1A));
        let shape = if matches!(sectors, 8 | 9) && matches!(sides, 1 | 2) && total % (sectors * sides) == 0 && (40..=84).contains(&(total / sectors / sides)) {
            ((total / sectors / sides) as u8, sides as u8, sectors as u8)
        } else if let Some(m) = d.get(SECTOR).filter(|m| **m >= 0xF8 && matches!(total, 320 | 360 | 640 | 720 | 1280 | 1440)) {
            let (sides, sectors) = (1 + (m & 1), if m & 2 == 0 { 9 } else { 8 });
            let tracks = total / sides as usize / sectors;
            if matches!(tracks, 40 | 80) { (tracks as u8, sides, sectors as u8) } else { Self::by_size(d.len()) }
        } else {
            Self::by_size(d.len())
        };
        Ok(Disc { data: d.to_vec(), tracks: shape.0, sides: shape.1, sectors: shape.2, protected: false, writes: 0 })
    }
    fn by_size(n: usize) -> (u8, u8, u8) {
        if let Some(s) = SIZES.iter().find(|s| n <= s.0 && n > s.0 - s.0 / 8) {
            return (s.1, s.2, s.3);
        }
        (n.div_ceil(18 * SECTOR).min(84) as u8, 2, 9)
    }

    /// A new one, ready for files: 720K, or 360K on one side.
    pub fn blank(sides: u8) -> Disc {
        let mut d = Disc { data: vec![0; 80 * sides as usize * 9 * SECTOR], tracks: 80, sides, sectors: 9, protected: false, writes: 0 };
        let two = sides == 2;
        let b = &mut d.data;
        b[..3].copy_from_slice(&[0xEB, 0xFE, 0x90]);
        b[3..11].copy_from_slice(b"MacMSX  ");
        let total = (80 * sides as usize * 9) as u16;
        for (at, v) in [(0x0B, 512u16), (0x0D, 2 | 1 << 8), (0x10, 2 | 112 << 8), (0x13, total), (0x16, if two { 3 } else { 2 }), (0x18, 9), (0x1A, sides as u16), (0x1C, 0)] {
            b[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
        // (Of the three that share these bytes, that wrote over the one before.)
        (b[0x0D], b[0x0E], b[0x0F], b[0x10], b[0x11], b[0x12]) = (2, 1, 0, 2, 112, 0);
        b[0x15] = if two { 0xF9 } else { 0xF8 };
        // An MSX calls $C01E in it to start it.
        b[0x1E..0x1E + BOOT.len()].copy_from_slice(&BOOT);
        let l = d.layout().unwrap();
        for i in 0..l.fats {
            let at = (l.fat + i * l.fat_size) * SECTOR;
            d.data[at..at + 3].copy_from_slice(&[if two { 0xF9 } else { 0xF8 }, 0xFF, 0xFF]);
        }
        d
    }

    fn offset(&self, track: u8, side: u8, sector: u8) -> Option<usize> {
        if track >= self.tracks || side >= self.sides || sector == 0 || sector > self.sectors {
            return None;
        }
        let n = (track as usize * self.sides as usize + side as usize) * self.sectors as usize + sector as usize - 1;
        ((n + 1) * SECTOR <= self.data.len()).then_some(n * SECTOR)
    }
    pub fn sector(&self, track: u8, side: u8, sector: u8) -> Option<&[u8]> {
        self.offset(track, side, sector).map(|at| &self.data[at..at + SECTOR])
    }
    pub fn put(&mut self, track: u8, side: u8, sector: u8, d: &[u8]) -> bool {
        let Some(at) = self.offset(track, side, sector) else { return false };
        self.data[at..at + d.len().min(SECTOR)].copy_from_slice(&d[..d.len().min(SECTOR)]);
        self.writes += 1;
        true
    }

    // MARK: Files

    fn layout(&self) -> Option<Layout> {
        let d = &self.data;
        let word = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]) as usize;
        let total = d.len() / SECTOR;
        // (Some have nothing in their first sector but a program, and go by the first byte of their table.)
        let says = word(0x0B) == SECTOR && matches!(d[0x0D], 1 | 2 | 4 | 8) && matches!(d[0x10], 1 | 2) && (1..=9).contains(&word(0x16)) && (1..=512).contains(&word(0x11)) && word(0x0E) == 1;
        let (cluster, fats, entries, fat_size) = if says {
            (d[0x0D] as usize, d[0x10] as usize, word(0x11), word(0x16))
        } else {
            match *d.get(SECTOR)? {
                0xF8 => (2, 2, 112, 2),
                0xF9 => (2, 2, 112, 3),
                0xFA => (2, 2, 112, 1),
                0xFB => (2, 2, 112, 2),
                0xFC => (1, 2, 64, 2),
                0xFD => (2, 2, 112, 2),
                0xFE => (1, 2, 64, 1),
                0xFF => (2, 2, 112, 1),
                _ => return None,
            }
        };
        let folder = 1 + fats * fat_size;
        let files = folder + entries.div_ceil(16);
        if files >= total {
            return None;
        }
        let clusters = ((total - files) / cluster).min(fat_size * SECTOR * 2 / 3 - 2);
        Some(Layout { cluster, fat: 1, fat_size, fats, folder, entries, files, clusters })
    }
    pub fn has_files(&self) -> bool {
        self.layout().is_some()
    }
    fn next(&self, l: &Layout, c: u16) -> u16 {
        let at = l.fat * SECTOR + c as usize * 3 / 2;
        let v = u16::from_le_bytes([self.data[at], self.data[at + 1]]);
        if c & 1 == 0 { v & 0xFFF } else { v >> 4 }
    }
    fn link(&mut self, l: &Layout, c: u16, to: u16) {
        for i in 0..l.fats {
            let at = (l.fat + i * l.fat_size) * SECTOR + c as usize * 3 / 2;
            let v = u16::from_le_bytes([self.data[at], self.data[at + 1]]);
            let v = if c & 1 == 0 { v & 0xF000 | to } else { v & 0xF | to << 4 };
            self.data[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    fn there(&self, l: &Layout, c: u16) -> bool {
        (2..l.clusters + 2).contains(&(c as usize))
    }
    fn chain(&self, l: &Layout, first: u16) -> Vec<u16> {
        let mut out = vec![];
        let mut c = first;
        while self.there(l, c) && out.len() < l.clusters {
            out.push(c);
            c = self.next(l, c);
        }
        out
    }
    fn at(l: &Layout, c: u16) -> usize {
        (l.files + (c as usize - 2) * l.cluster) * SECTOR
    }
    fn entries(&self, places: impl Iterator<Item = usize>) -> Vec<File> {
        let d = &self.data;
        let mut out = vec![];
        for at in places {
            let e = &d[at..at + 32];
            match e[0] {
                0 => break,
                0xE5 => continue,
                _ => {}
            }
            let word = |i: usize| u16::from_le_bytes([e[i], e[i + 1]]);
            out.push(File { raw: e[..11].try_into().unwrap(), attributes: e[11], time: word(22), date: word(24), cluster: word(26), size: u32::from_le_bytes([e[28], e[29], e[30], e[31]]), entry: at });
        }
        out
    }
    /// What's in the main folder, without its label.
    pub fn files(&self) -> Vec<File> {
        let Some(l) = self.layout() else { return vec![] };
        self.entries((0..l.entries).map(|i| l.folder * SECTOR + i * 32)).into_iter().filter(|f| f.attributes & 8 == 0).collect()
    }
    /// And in another one, which MSX-DOS 2 has.
    pub fn folder(&self, f: &File) -> Vec<File> {
        let Some(l) = self.layout() else { return vec![] };
        let places = self.chain(&l, f.cluster).into_iter().flat_map(|c| (0..l.cluster * 16).map(move |i| (c, i))).map(|(c, i)| Self::at(&l, c) + i * 32).collect::<Vec<_>>();
        self.entries(places.into_iter()).into_iter().filter(|f| f.attributes & 8 == 0 && f.raw[0] != b'.').collect()
    }
    /// What it's called, if it is.
    pub fn label(&self) -> String {
        let Some(l) = self.layout() else { return String::new() };
        self.entries((0..l.entries).map(|i| l.folder * SECTOR + i * 32)).iter().find(|f| f.attributes & 8 != 0).map_or(String::new(), |f| f.raw.iter().map(|c| *c as char).collect::<String>().trim().into())
    }
    pub fn find(&self, name: &str) -> Option<File> {
        if let Some((folder, rest)) = name.split_once(['/', '\\']) {
            let f = self.find(folder).filter(|f| f.is_folder())?;
            let want = short(rest);
            return self.folder(&f).into_iter().find(|f| f.raw == want);
        }
        let want = short(name);
        self.files().into_iter().find(|f| f.raw.map(|c| c.to_ascii_uppercase()) == want || f.name().eq_ignore_ascii_case(name))
    }
    pub fn read(&self, f: &File) -> Vec<u8> {
        let Some(l) = self.layout() else { return vec![] };
        let mut out: Vec<u8> = self.chain(&l, f.cluster).iter().flat_map(|c| self.data[Self::at(&l, *c)..].iter().take(l.cluster * SECTOR)).copied().collect();
        out.truncate(f.size as usize);
        out
    }
    /// Bytes to spare.
    pub fn free(&self) -> usize {
        self.layout().map_or(0, |l| (2..l.clusters + 2).filter(|c| self.next(&l, *c as u16) == 0).count() * l.cluster * SECTOR)
    }
    pub fn delete(&mut self, f: &File) {
        let Some(l) = self.layout() else { return };
        for c in self.chain(&l, f.cluster) {
            self.link(&l, c, 0);
        }
        self.data[f.entry] = 0xE5;
        self.writes += 1;
    }
    /// Puts a file in the main folder, in place of any that has its name.
    pub fn write(&mut self, name: &str, d: &[u8], stamp: (u16, u16)) -> Result<(), String> {
        let l = self.layout().ok_or("That disc hasn’t been formatted for files.")?;
        if let Some(old) = self.find(name) {
            if old.is_folder() {
                return Err(format!("“{name}” is a folder on that disc."));
            }
            self.delete(&old);
        }
        let size = l.cluster * SECTOR;
        let free: Vec<u16> = (2..l.clusters as u16 + 2).filter(|c| self.next(&l, *c) == 0).take(d.len().div_ceil(size)).collect();
        if free.len() * size < d.len() {
            return Err(format!("There isn’t room on the disc for “{name}”: it’s {}K, and there’s {}K free.", d.len().div_ceil(1024), self.free() / 1024));
        }
        let entry = (0..l.entries).map(|i| l.folder * SECTOR + i * 32).find(|a| matches!(self.data[*a], 0 | 0xE5)).ok_or("There’s no room for another name on that disc.")?;
        for (i, c) in free.iter().enumerate() {
            let part = &d[i * size..d.len().min((i + 1) * size)];
            let at = Self::at(&l, *c);
            self.data[at..at + size].fill(0);
            self.data[at..at + part.len()].copy_from_slice(part);
            self.link(&l, *c, free.get(i + 1).copied().unwrap_or(0xFFF));
        }
        let e = &mut self.data[entry..entry + 32];
        e.fill(0);
        e[..11].copy_from_slice(&short(name));
        e[22..24].copy_from_slice(&stamp.1.to_le_bytes());
        e[24..26].copy_from_slice(&stamp.0.to_le_bytes());
        e[26..28].copy_from_slice(&free.first().copied().unwrap_or(0).to_le_bytes());
        e[28..32].copy_from_slice(&(d.len() as u32).to_le_bytes());
        self.writes += 1;
        Ok(())
    }

    /// A disc of what's in a folder on the Mac: the files, that is, and not what's in folders inside it.
    pub fn of_folder(p: &std::path::Path) -> Result<Disc, String> {
        let mut d = Disc::blank(2);
        let mut l: Vec<_> = std::fs::read_dir(p).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).filter(|e| e.path().is_file() && !e.file_name().to_string_lossy().starts_with('.')).collect();
        // (MSX-DOS's own files have to come first.)
        l.sort_by_key(|e| (!e.file_name().eq_ignore_ascii_case("MSXDOS.SYS"), e.file_name()));
        for e in l {
            let name = e.file_name().to_string_lossy().into_owned();
            // (Two long names can come to the same short one.)
            let mut to = String::from_utf8_lossy(&short(&name)).into_owned();
            to = format!("{}.{}", to[..8].trim_end(), to[8..].trim_end());
            for n in 2..100 {
                if d.find(&to).is_none() {
                    break;
                }
                let (a, b) = to.rsplit_once('.').unwrap_or((&to, ""));
                let a: String = a.split('~').next().unwrap_or("").chars().take(6).collect();
                to = format!("{a}~{n}.{b}");
            }
            d.write(&to, &std::fs::read(e.path()).map_err(|e| e.to_string())?, stamp(e.metadata().ok().and_then(|m| m.modified().ok())))?;
        }
        d.writes = 0;
        Ok(d)
    }
}

/// A date and a time, as they're kept.
pub fn stamp(t: Option<std::time::SystemTime>) -> (u16, u16) {
    let Some(s) = t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).and_then(|s| s.checked_sub(EPOCH)) else { return (0x21, 0) };
    let mut c = crate::clock::Clock::default();
    c.set(s);
    let t = c.time;
    ((t[6] as u16) << 9 | (t[5] as u16) << 5 | t[4] as u16, (t[2] as u16) << 11 | (t[1] as u16) << 5 | t[0] as u16 / 2)
}
/// The start of 1980, in seconds from the start of 1970.
pub const EPOCH: u64 = 315_532_800;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_files() {
        for sides in [1, 2] {
            let mut d = Disc::blank(sides);
            assert_eq!(d.free(), if sides == 2 { 713 * 1024 } else { 354 * 1024 });
            assert!(Disc::is(&d.data) && d.files().is_empty());
            let long: Vec<u8> = (0..30_000u32).map(|i| (i * 7 >> 3) as u8).collect();
            d.write("Autoexec.bas", b"hello", (0x21, 0)).unwrap();
            d.write("long file name.data", &long, (0x21, 0)).unwrap();
            d.write("empty", b"", (0x21, 0)).unwrap();
            let names: Vec<String> = d.files().iter().map(|f| f.name()).collect();
            assert_eq!(names, ["AUTOEXEC.BAS", "LONGFILE.DAT", "EMPTY"]);
            assert_eq!(d.read(&d.find("longfile.dat").unwrap()), long);
            let free = d.free();
            d.write("AUTOEXEC.BAS", b"again", (0x21, 0)).unwrap();
            assert_eq!((d.free(), d.files().len(), d.read(&d.find("autoexec.bas").unwrap())), (free, 3, b"again".to_vec()));
            for f in d.files() {
                d.delete(&f);
            }
            assert_eq!((d.free(), d.files().len()), (Disc::blank(sides).free(), 0));
            assert!(d.write("big", &vec![1; 800 * 1024], (0, 0)).unwrap_err().contains("room"));
            let again = Disc::open(&d.data).unwrap();
            assert_eq!((again.tracks, again.sides, again.sectors), (80, sides, 9));
        }
        assert_eq!(stamp(Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(EPOCH + 86400 * 31 + 3661))), (1 | 2 << 5, 1 << 11 | 1 << 5));
    }
}
