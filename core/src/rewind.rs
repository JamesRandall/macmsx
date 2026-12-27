//! The last minute: snapshots that share the memory that didn't change,
//! and what was pressed between them. The machine is deterministic,
//! so replaying from a snapshot reaches any instruction exactly.

use crate::board::HZ;
use crate::disc::Disc;
use crate::keys::Keys;
use crate::machine::Machine;
use crate::tape::Tape;
use std::collections::VecDeque;
use std::sync::Arc;

const PAGE: usize = 4096;

pub struct Snapshot {
    pub at: u64,
    pages: Vec<Arc<[u8]>>,
    // What isn't in a state.
    discs: [Option<Arc<Disc>>; 2],
    tape: Option<Arc<Tape>>,
    /// Something from outside changed the machine here: what came before doesn't lead to it.
    edited: bool,
    /// A small picture: 80 x 60, RGBA.
    pub thumbnail: Vec<u32>,
}

/// Which keys and buttons are down, as the host set them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Input {
    pub at: u64,
    pub keys: Keys,
}

pub struct Rewinder {
    pub snapshots: VecDeque<Snapshot>,
    inputs: VecDeque<Input>,
    pub interval: u64,
    pub keep: usize,
    pub enabled: bool,
}

impl Default for Rewinder {
    fn default() -> Self {
        Rewinder { snapshots: VecDeque::new(), inputs: VecDeque::new(), interval: HZ / 2, keep: 120, enabled: true }
    }
}

pub const THUMB: (usize, usize) = (80, 60);
/// A frame and a bit: replaying at least this much draws the whole of the picture.
const FRAME: u64 = 228 * 320;

impl Rewinder {
    pub fn reset(&mut self) {
        self.snapshots.clear();
        self.inputs.clear();
    }

    pub fn capture_if_due(&mut self, c: &mut Machine) {
        let due = self.snapshots.back().is_none_or(|s| c.board.now >= s.at + self.interval);
        if self.enabled && due {
            self.capture(c, false);
        }
    }

    /// Takes a snapshot now: also needed, as `edited`, after anything from outside that isn't an input.
    pub fn capture(&mut self, c: &mut Machine, edited: bool) {
        if !self.enabled {
            return;
        }
        let state = c.save_state();
        let last = self.snapshots.back();
        let pages = state
            .chunks(PAGE)
            .enumerate()
            .map(|(i, p)| match last.and_then(|l| l.pages.get(i)) {
                Some(old) if **old == *p => old.clone(),
                _ => p.into(),
            })
            .collect();
        let f = &c.board.vdp.frame;
        let (w, h) = THUMB;
        let thumbnail = (0..w * h).map(|i| f.pixels.get(i / w * f.height / h * f.width + i % w * f.width / w).copied().unwrap_or(0xFF00_0000)).collect();
        let d = &c.board.fdc.drives;
        self.snapshots.push_back(Snapshot { at: c.board.now, pages, discs: [d[0].disc.clone(), d[1].disc.clone()], tape: c.board.tape.tape.clone(), edited, thumbnail });
        while self.snapshots.len() > self.keep {
            self.snapshots.pop_front();
            let first = self.snapshots[0].at;
            while self.inputs.front().is_some_and(|i| i.at < first) {
                self.inputs.pop_front();
            }
        }
    }

    /// Sets what's pressed, remembering when.
    pub fn input(&mut self, c: &mut Machine, keys: Keys) {
        // (A mouse that's moved is news even if it's by as much as last time.)
        if c.keys() == keys && [14, 15, 18, 19].iter().all(|i| keys[*i] == 0) {
            return;
        }
        c.input(keys);
        if self.enabled {
            self.inputs.push_back(Input { at: c.board.now, keys });
        }
    }

    /// The oldest moment there is to go back to.
    pub fn oldest(&self) -> Option<u64> {
        self.snapshots.front().map(|s| s.at)
    }

    fn restore(&self, c: &mut Machine, i: usize) {
        let s = &self.snapshots[i];
        let bytes = s.pages.iter().map(|p| &p[..]).collect::<Vec<_>>().concat();
        for n in 0..2 {
            c.board.fdc.drives[n].disc = s.discs[n].clone();
        }
        c.board.tape.tape = s.tape.clone();
        let _ = c.load_state(&bytes);
    }

    /// The snapshot to start from to be somewhere before `at`.
    pub fn before(&self, at: u64) -> Option<usize> {
        self.snapshots.iter().rposition(|s| s.at < at)
    }

    /// Restores a snapshot and replays from it, an instruction at a time,
    /// until `done` says so (it's asked before each).
    pub fn replay(&self, c: &mut Machine, from: usize, mut done: impl FnMut(&mut Machine) -> bool) {
        self.restore(c, from);
        let start = self.snapshots[from].at;
        let mut inputs = self.inputs.iter().filter(|i| i.at >= start).peekable();
        let mut edits = (from + 1..self.snapshots.len()).filter(|&i| self.snapshots[i].edited).peekable();
        c.board.seen.clear();
        loop {
            while let Some(i) = edits.next_if(|&i| self.snapshots[i].at <= c.board.now) {
                self.restore(c, i);
            }
            while let Some(i) = inputs.next_if(|i| i.at <= c.board.now) {
                c.input(i.keys);
            }
            if done(c) {
                break;
            }
            c.step();
        }
        c.settle();
        c.board.sound.output.clear();
        c.board.seen.clear();
        c.board.vdp.frame_ready = false;
    }

    /// Goes to a moment in the past, exactly. What came after stays until
    /// the machine runs on: see `truncate`.
    pub fn go_to(&self, c: &mut Machine, at: u64) -> bool {
        // (From far enough back that the picture's all there, if that can be.)
        let i = self.snapshots.iter().rposition(|s| s.at + FRAME <= at).or_else(|| self.snapshots.iter().position(|s| s.at <= at));
        if let Some(i) = i {
            self.replay(c, i, |c| c.board.now >= at);
            c.compose();
        }
        i.is_some()
    }

    /// Forgets what was to come: the past has changed.
    pub fn truncate(&mut self, now: u64) {
        while self.snapshots.back().is_some_and(|s| s.at > now) {
            self.snapshots.pop_back();
        }
        while self.inputs.back().is_some_and(|i| i.at > now) {
            self.inputs.pop_back();
        }
    }

    /// Memory used, counting shared pages once.
    pub fn bytes(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        self.snapshots.iter().flat_map(|s| &s.pages).filter(|p| seen.insert(p.as_ptr())).map(|p| p.len()).sum()
    }
}
