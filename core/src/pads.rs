//! What's plugged into the two joystick ports.

use crate::board::HZ;
use crate::sync_fields;

pub const NOTHING: u8 = 0;
pub const JOYSTICK: u8 = 1;
pub const MOUSE: u8 = 2;
pub const PORTS: [&str; 3] = ["nothing", "joystick", "mouse"];

pub const UP: u8 = 1;
pub const DOWN: u8 = 2;
pub const LEFT: u8 = 4;
pub const RIGHT: u8 = 8;
pub const A: u8 = 16;
pub const B: u8 = 32;
/// In the order of the bits the machine sees them in.
pub const BUTTONS: [&str; 6] = ["up", "down", "left", "right", "a", "b"];

#[derive(Clone, Default)]
pub struct Port {
    pub kind: u8,
    pub buttons: u8,
    /// How far a mouse has gone since it was last asked, and what it said then.
    pub moved: (i16, i16),
    said: (u8, u8),
    /// Which of its four numbers is next.
    phase: u8,
    strobe: bool,
    asked: u64,
}
sync_fields!(Port { kind, buttons, moved, said, phase, strobe, asked });

impl Port {
    pub fn new(kind: u8) -> Port {
        Port { kind, ..Port::default() }
    }
    /// The program changes pin 8, which is how a mouse is asked for the next of its numbers.
    pub fn drive(&mut self, now: u64, high: bool) {
        if high == self.strobe {
            return;
        }
        self.strobe = high;
        if self.kind != MOUSE {
            return;
        }
        // (Left alone for a bit, it starts again.)
        if now > self.asked + HZ / 660 {
            self.phase = 3;
        }
        self.asked = now;
        // It says a number on each change, high halves when it goes high.
        self.phase = if high { if self.phase == 1 { 2 } else { 0 } } else { self.phase | 1 };
        if self.phase == 0 {
            // (Backwards: it's how far the picture would have to go to be under it.)
            let take = |v: &mut i16| {
                let n = (-*v).clamp(-127, 127);
                *v += n;
                n as i8 as u8
            };
            self.said = (take(&mut self.moved.0), take(&mut self.moved.1));
        }
    }
    /// The six lines it has, all high if nothing's pressed. `held` is what the program's holding pins 6 and 7 at.
    pub fn lines(&self, held: u8) -> u8 {
        let v = match self.kind {
            // (Pin 8 is what its buttons connect to.)
            JOYSTICK if !self.strobe => {
                let mut b = self.buttons;
                // (It can't go both ways at once.)
                if b & 3 == 3 {
                    b &= !3;
                }
                if b & 12 == 12 {
                    b &= !12;
                }
                !b & 0x3F
            }
            MOUSE => (match self.phase { 0 => self.said.0 >> 4, 1 => self.said.0 & 15, 2 => self.said.1 >> 4, _ => self.said.1 & 15 }) | !self.buttons & 0x30,
            _ => 0x3F,
        };
        v & (held << 4 | 15)
    }
}

/// Buttons' names as bits.
pub fn buttons(names: &[&str]) -> Result<u8, String> {
    names.iter().try_fold(0, |v, n| {
        let n = match n.to_ascii_lowercase().as_str() { "1" | "fire" | "trigger" | "left button" => "a", "2" | "right button" => "b", _ => n };
        BUTTONS.iter().position(|b| b.eq_ignore_ascii_case(n)).map(|i| v | 1 << i).ok_or(format!("“{n}” isn’t a button. They’re: {}.", BUTTONS.join(", ")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse() {
        let mut p = Port::new(MOUSE);
        p.moved = (-5, 0x12);
        p.buttons = A;
        let mut said = vec![];
        for (i, high) in [true, false, true, false, true, false].into_iter().enumerate() {
            p.drive(100_000 + i as u64 * 100, high);
            said.push(p.lines(3) & 15);
        }
        assert_eq!(said, [0, 5, 0xE, 0xE, 0, 0]);
        assert_eq!(p.lines(3) & 0x30, 0x20);
    }
}
