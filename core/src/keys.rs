//! The keyboard, and the MSX's own character codes.

/// Each key as its row (high digit) and bit (low), by what's on it outside Japan; then the joysticks.
pub const KEYS: [(&str, u8); 99] = [
    ("0", 0x00), ("1", 0x01), ("2", 0x02), ("3", 0x03), ("4", 0x04), ("5", 0x05), ("6", 0x06), ("7", 0x07),
    ("8", 0x10), ("9", 0x11), ("-", 0x12), ("=", 0x13), ("\\", 0x14), ("[", 0x15), ("]", 0x16), (";", 0x17),
    ("'", 0x20), ("`", 0x21), (",", 0x22), (".", 0x23), ("/", 0x24), ("dead key", 0x25), ("a", 0x26), ("b", 0x27),
    ("c", 0x30), ("d", 0x31), ("e", 0x32), ("f", 0x33), ("g", 0x34), ("h", 0x35), ("i", 0x36), ("j", 0x37),
    ("k", 0x40), ("l", 0x41), ("m", 0x42), ("n", 0x43), ("o", 0x44), ("p", 0x45), ("q", 0x46), ("r", 0x47),
    ("s", 0x50), ("t", 0x51), ("u", 0x52), ("v", 0x53), ("w", 0x54), ("x", 0x55), ("y", 0x56), ("z", 0x57),
    ("shift", 0x60), ("ctrl", 0x61), ("graph", 0x62), ("caps", 0x63), ("code", 0x64), ("f1", 0x65), ("f2", 0x66), ("f3", 0x67),
    ("f4", 0x70), ("f5", 0x71), ("esc", 0x72), ("tab", 0x73), ("stop", 0x74), ("bs", 0x75), ("select", 0x76), ("return", 0x77),
    ("space", 0x80), ("home", 0x81), ("ins", 0x82), ("del", 0x83), ("left", 0x84), ("up", 0x85), ("down", 0x86), ("right", 0x87),
    ("num *", 0x90), ("num +", 0x91), ("num /", 0x92), ("num 0", 0x93), ("num 1", 0x94), ("num 2", 0x95), ("num 3", 0x96), ("num 4", 0x97),
    ("num 5", 0xA0), ("num 6", 0xA1), ("num 7", 0xA2), ("num 8", 0xA3), ("num 9", 0xA4), ("num -", 0xA5), ("num ,", 0xA6), ("num .", 0xA7),
    ("joy 1 up", 0xB0), ("joy 1 down", 0xB1), ("joy 1 left", 0xB2), ("joy 1 right", 0xB3), ("joy 1 a", 0xB4), ("joy 1 b", 0xB5),
    ("joy 2 up", 0xC0), ("joy 2 down", 0xC1), ("joy 2 left", 0xC2), ("joy 2 right", 0xC3), ("joy 2 a", 0xC4),
];
const JOY_2_B: u8 = 0xC5;

/// What's pressed and plugged in: the keyboard's eleven rows (a bit set is a key down) and one spare; then for each
/// joystick port what's in it, its buttons, and how far a mouse there has moved.
pub type Keys = [u8; 20];
pub const NO_KEYS: Keys = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, crate::pads::JOYSTICK, 0, 0, 0, crate::pads::JOYSTICK, 0, 0, 0];

/// Presses a key, by its code, among the rest.
pub fn press(k: &mut Keys, code: u8, down: bool) {
    let i = match code >> 4 { 0xB => 13, 0xC => 17, r => r as usize };
    if down { k[i] |= 1 << (code & 7) } else { k[i] &= !(1 << (code & 7)) }
}

/// A key by its name, forgivingly.
pub fn named(n: &str) -> Option<u8> {
    let l = n.trim().to_lowercase();
    let l = match l.as_str() {
        "" if n == " " => "space",
        "" if n.contains('\n') => "return",
        "joy 2 b" | "joystick 2 b" => return Some(JOY_2_B),
        "spacebar" => "space",
        "enter" | "ret" => "return",
        "control" => "ctrl",
        "backspace" => "bs",
        "delete" => "del",
        "insert" => "ins",
        "escape" => "esc",
        "caps lock" | "capslock" => "caps",
        "kana" => "code",
        "alt" => "graph",
        "cls" | "clr" | "clr/home" => "home",
        "left shift" | "right shift" | "lshift" | "rshift" => "shift",
        "sel" => "select",
        "break" => "stop",
        "cursor up" | "arrow up" => "up",
        "cursor down" | "arrow down" => "down",
        "cursor left" | "arrow left" => "left",
        "cursor right" | "arrow right" => "right",
        "joy up" | "joystick up" => "joy 1 up",
        "joy down" | "joystick down" => "joy 1 down",
        "joy left" | "joystick left" => "joy 1 left",
        "joy right" | "joystick right" => "joy 1 right",
        "joy a" | "joystick a" | "fire" | "joy fire" | "joy 1 fire" => "joy 1 a",
        "joy b" | "joystick b" => "joy 1 b",
        "joy 2 fire" => "joy 2 a",
        s => s,
    };
    KEYS.iter().find(|k| k.0 == l).map(|k| k.1)
}
/// What a key's called, by its code.
pub fn name(code: u8) -> &'static str {
    if code == JOY_2_B { "joy 2 b" } else { KEYS.iter().find(|k| k.1 == code).map_or("", |k| k.0) }
}

pub const SHIFT: u8 = 0x60;
pub const CTRL: u8 = 0x61;
pub const GRAPH: u8 = 0x62;
pub const CODE: u8 = 0x64;

/// What's on the first 22 keys (from 0 to `/`) and the one after, alone and with SHIFT.
const TOPS: [(&str, &str); 2] = [("0123456789-=\\[];'`,./", ")!@#$%^&*(_+|{}:\"~<>?"), ("0123456789-^¥@[;:],./_", "\0!\"#$%&'()=~|`{+*}<>?_")];

/// The key that types a character, and whichever to hold with it, on a keyboard from Japan or not.
pub fn for_character(c: char, japanese: bool) -> Option<(u8, Option<u8>)> {
    let c = match c { '“' | '”' => '"', '‘' | '’' => '\'', '–' | '—' => '-', '\\' if japanese => '¥', c => c };
    let plain = |s: &str| named(s).map(|k| (k, None));
    match c {
        '\n' | '\r' => return plain("return"),
        ' ' | '\u{a0}' => return plain("space"),
        '\t' => return plain("tab"),
        '\u{8}' => return plain("bs"),
        '\u{7f}' => return plain("del"),
        '\u{1b}' => return plain("esc"),
        '\u{3}' => return Some((named("stop")?, Some(CTRL))),
        'a'..='z' => {
            let n = 22 + c as u8 - b'a';
            return Some(((n & 0xF8) << 1 | n & 7, None));
        }
        'A'..='Z' => return for_character(c.to_ascii_lowercase(), japanese).map(|k| (k.0, Some(SHIFT))),
        _ => {}
    }
    let t = TOPS[japanese as usize];
    let at = |i: usize| (i as u8 & 0xF8) << 1 | i as u8 & 7;
    if let Some(i) = t.0.chars().position(|x| x == c) {
        return Some((at(i), None));
    }
    if let Some(i) = t.1.chars().position(|x| x == c) {
        return Some((at(i), Some(SHIFT)));
    }
    // Letters with accents, and a few signs, which are with CODE outside Japan.
    const WITH_CODE: &str = "δƒ¢\0\0ÿαßτç∈Θ\0∅ωũĳσåªº\0äùìïîöüãíæĩõµñóπâôëûéòêèáà";
    if !japanese {
        if let Some(i) = WITH_CODE.chars().position(|x| x == c) {
            return Some((at(i), Some(CODE)));
        }
    }
    None
}

// Every character, as near as Unicode has it. (The first 32 are printed as a 1, then the code and 64 more.)
const WORLD: &str = concat!(
    "\0☺☻♥♦♣♠•◘○◙♂♀♪♫☼┿┴┬┤├┼│─┌┐└┘╳╱╲╂", " !\"#$%&'()*+,-./0123456789:;<=>?", "@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_", "`abcdefghijklmnopqrstuvwxyz{|}~⌂",
    "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒ", "áíóúñÑªº¿⌐¬½¼¡«»ÃãĨĩÕõŨũĲĳ¾∽◇‰¶§", "▂▚▆🮂▬🮅▎▞▊🮇🮊🮙🮘🭭🭯🭬🭮🮚🮛▘▗▝▖🮖Δ‡ω█▄▌▐▀", "αßΓπΣσµτΦΘΩδ∞∅∈∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}",
);
const JAPAN: &str = concat!(
    "\0月火水木金土日年円時分秒百千万π┴┬┤├┼│─┌┐└┘╳大中小", " !\"#$%&'()*+,-./0123456789:;<=>?", "@ABCDEFGHIJKLMNOPQRSTUVWXYZ[¥]^_", "`abcdefghijklmnopqrstuvwxyz{|}~\u{7f}",
    "♠♥♣♦○●をぁぃぅぇぉゃゅょっ\u{2003}あいうえおかきくけこさしすせそ", "\u{a0}。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソ", "タチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン゛゜", "たちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわん\u{2003}█",
);

fn table(japanese: bool) -> &'static [char; 256] {
    static T: std::sync::OnceLock<[[char; 256]; 2]> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| [WORLD, JAPAN].map(|s| {
        let mut t = ['?'; 256];
        t.iter_mut().zip(s.chars()).for_each(|(t, c)| *t = c);
        t
    }));
    &t[japanese as usize]
}

/// A character on the screen.
pub fn shown(code: u8, japanese: bool) -> char {
    match table(japanese)[code as usize] { '\0' => ' ', c => c }
}

/// The MSX's code for one: below 32 is a picture, not something to do.
pub fn code(c: char, japanese: bool) -> Option<u8> {
    let c = match c { '“' | '”' => '"', '‘' | '’' => '\'', '–' | '—' => '-', '\\' if japanese => '¥', '◊' => '◇', '…' | '\0' => return None, c => c };
    if (' '..='~').contains(&c) && c != '\\' {
        return Some(c as u8);
    }
    table(japanese).iter().position(|x| *x == c).map(|i| i as u8)
}

/// What to print to have some text: pictures take two bytes each.
pub fn bytes(s: &str, japanese: bool) -> Vec<u8> {
    let mut out = vec![];
    // (Voiced kana are two characters: the letter, and its mark.)
    for c in s.chars().flat_map(|c| voiced(c).filter(|_| japanese).unwrap_or([c, '\0'])).filter(|c| *c != '\0') {
        match c {
            '\n' => out.push(13),
            '\t' | '\r' | '\u{8}' | '\u{1b}' | '\u{3}' => out.push(c as u8),
            _ => match code(c, japanese) {
                Some(n @ 0..32) => out.extend([1, n + 64]),
                Some(n) => out.push(n),
                None => out.push(b'?'),
            },
        }
    }
    out
}
fn voiced(c: char) -> Option<[char; 2]> {
    let n = c as u32;
    let base = if (0x30A0..0x3100).contains(&n) { n - 0x60 } else { n };
    let back = |b: u32| char::from_u32(b + n - base).unwrap();
    match base {
        0x304C..=0x3062 if base % 2 == 0 => Some([back(base - 1), '゛']),
        0x3065 | 0x3067 | 0x3069 => Some([back(base - 1), '゛']),
        0x3070..=0x307D if base % 3 == 1 => Some([back(base - 1), '゛']),
        0x3070..=0x307D if base % 3 == 2 => Some([back(base - 2), '゜']),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters() {
        assert_eq!((WORLD.chars().count(), JAPAN.chars().count()), (256, 256));
        for (j, s) in [(false, "Hello, £5 é ÷ α █"), (true, "カタカナ ひらがな ¥100 月")] {
            let b = bytes(s, j);
            let mut back = String::new();
            let mut i = 0;
            while i < b.len() {
                if b[i] == 1 {
                    i += 1;
                    back.push(shown(b[i] - 64, j));
                } else {
                    back.push(shown(b[i], j));
                }
                i += 1;
            }
            assert_eq!(back, s.replace('が', "か゛"));
        }
    }

    #[test]
    fn keys() {
        for (c, j, want) in [
            ('a', false, "a"), ('b', false, "b"), ('c', false, "c"), ('j', false, "j"), ('k', false, "k"), ('r', false, "r"), ('s', false, "s"), ('z', false, "z"),
            ('0', false, "0"), ('8', false, "8"), ('=', false, "="), (';', false, ";"), ('/', false, "/"), ('^', true, "="), (':', true, "'"), ('é', false, "u"), ('à', false, "z"), ('ß', false, "7"),
        ] {
            let k = for_character(c, j).unwrap();
            assert_eq!(name(k.0), want, "{c}");
        }
        assert_eq!(for_character('"', false), Some((0x20, Some(SHIFT))));
        assert_eq!(for_character('"', true), Some((0x02, Some(SHIFT))));
        assert_eq!((named("Escape"), named(" "), named("joy 2 b")), (Some(0x72), Some(0x80), Some(0xC5)));
        assert!(KEYS.iter().all(|k| named(k.0) == Some(k.1)));
    }
}
