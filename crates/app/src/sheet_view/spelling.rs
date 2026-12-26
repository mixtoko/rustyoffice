//! Spelling in RustyCalc: only the text cells that are drawn, each distinct text checked
//! once and remembered. A frame spends at most a few milliseconds on new texts; what
//! does not fit is checked in the next frame, so scrolling never waits for it.
use crate::text::{Line, Run};
use crate::word_view::spelling::{default_lang, wavy, SharedStr, Verdict};
use ::spellcheck::FastBuildHasher;
use document::lang;
use render::Command;
use spreadsheet::shape_words::InShape;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Misspelled words of a text, as byte ranges.
pub type Marks = Arc<[(u32, u32)]>;
/// Longest cell text that is checked as you look at it (F7 checks them all).
const MAX_TEXT: usize = 4000;
const BUDGET: Duration = Duration::from_millis(4);

/// Underlined word in the last frame: its box on screen, cell and bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeenWord {
    pub bbox: [f32; 4],
    pub row: u32,
    pub col: u32,
    pub a: u32,
    pub b: u32,
}

#[derive(Default)]
pub struct SheetMisspellings {
    /// The application's checker; without it nothing is checked.
    pub rev: Option<SharedStr>,
    /// Language chosen for the workbook; by default, the app's default.
    pub lang: Option<String>,
    /// The one that the workbook seems to be in, if it is not that one.
    pub guess: Option<Arc<str>>,
    memo: RefCell<HashMap<u64, Marks, FastBuildHasher>>,
    /// Verdict of each word seen (true: unknown), so a new text only checks new words.
    words: RefCell<HashMap<u64, bool, FastBuildHasher>>,
    version: Cell<u64>,
    /// How many times what was seen has been forgotten.
    forgotten: Cell<u64>,
    /// Checking on in this frame (read once per frame).
    active: Cell<bool>,
    start: Cell<Option<Instant>>,
    is_missing: Cell<bool>,
    /// Some text was checked with a dictionary that is still loading.
    half: Cell<bool>,
    pub seen: RefCell<Vec<SeenWord>>,
    /// Those of the shapes, with the corners of each one.
    pub seen_in_shapes: RefCell<Vec<([(f32, f32); 4], InShape, String)>>,
}

fn fingerprint(s: &str) -> u64 {
    let mut h = ::spellcheck::FastHasher::default();
    s.hash(&mut h);
    h.finish()
}

fn fingerprint_in(s: &str, langs: &[(usize, u16)]) -> u64 {
    let mut h = ::spellcheck::FastHasher::default();
    (s, langs).hash(&mut h);
    h.finish()
}

impl SheetMisspellings {
    /// The language of the letter `i` of a text, unless one was chosen for all. `langs` says where each
    /// one ends, in order.
    fn own_language(&self, i: usize, langs: &[(usize, u16)]) -> Option<u16> {
        langs.get(langs.partition_point(|l| l.0 <= i)).map(|l| l.1).filter(|_| self.lang.is_none())
    }
    /// The dictionary for the letter `i` of a text with several languages.
    pub fn code_at(&self, i: usize, langs: &[(usize, u16)]) -> String {
        self.own_language(i, langs).and_then(lang::name).map_or_else(|| self.code(), |l| l.to_string())
    }
    fn usual(&self) -> Arc<str> {
        self.guess.clone().unwrap_or_else(default_lang)
    }
    pub fn suppose(&mut self, guess: &Option<Arc<str>>) {
        if self.guess != *guess {
            self.guess.clone_from(guess);
            self.forget();
        }
    }
    pub fn code(&self) -> String {
        self.lang.clone().unwrap_or_else(|| self.usual().to_string())
    }
    /// Before a frame: notices dictionaries that arrived and words ignored or added.
    pub fn start(&self) {
        self.start.set(None);
        self.is_missing.set(false);
        self.half.set(false);
        self.seen.borrow_mut().clear();
        self.seen_in_shapes.borrow_mut().clear();
        let Some(r) = &self.rev else {
            self.active.set(false);
            return;
        };
        let Ok(mut r) = r.lock() else { return };
        r.collect();
        self.active.set(r.active);
        self.sync_version(r.version);
    }
    /// Words ignored or added, or checking turned on or off: forget what was seen.
    fn sync_version(&self, version: u64) {
        if version != self.version.get() {
            self.version.set(version);
            self.forget();
        }
    }
    /// It changes when what was found may be another thing.
    pub fn version(&self) -> u64 {
        // Off, there is nothing.
        if self.active.get() { self.forgotten.get() } else { u64::MAX - 1 }
    }
    /// Some text was left for the next frame.
    pub fn is_missing(&self) -> bool {
        self.is_missing.get()
    }
    /// What was found in this frame may not be all.
    pub fn unfinished(&self) -> bool {
        self.is_missing.get() || self.half.get()
    }
    pub fn forget(&self) {
        self.forgotten.set(self.forgotten.get() + 1);
        self.memo.borrow_mut().clear();
        self.words.borrow_mut().clear();
    }
    /// Whether the time of this frame is over: the rest is for the next one.
    pub fn is_late(&self) -> bool {
        let t0 = self.start.get().unwrap_or_else(Instant::now);
        self.start.set(Some(t0));
        let late = t0.elapsed() > BUDGET;
        if late {
            self.is_missing.set(true);
        }
        late
    }
    /// The word of a shape at a point, before mirroring the sheet.
    pub fn in_shape_at(&self, p: (f32, f32)) -> Option<(InShape, String)> {
        self.seen_in_shapes.borrow().iter().rev().find(|s| super::shapes::in_corners(&s.0, p)).map(|s| (s.1, s.2.clone()))
    }
    /// Misspelled words of a cell's text, if it was checked already or there is time.
    pub fn marks(&self, s: &str) -> Option<Marks> {
        self.marks_in(s, &[])
    }
    /// The same with the language of each stretch, by where it ends (none: all in the usual one).
    pub fn marks_in(&self, s: &str, langs: &[(usize, u16)]) -> Option<Marks> {
        if !self.active.get() || s.len() > MAX_TEXT || !s.chars().any(char::is_alphabetic) {
            return None;
        }
        let h = if langs.is_empty() { fingerprint(s) } else { fingerprint_in(s, langs) };
        if let Some(m) = self.memo.borrow().get(&h) {
            return (!m.is_empty()).then(|| m.clone());
        }
        if self.is_late() {
            return None;
        }
        let (m, full) = self.check_in(s, langs)?;
        let mut memo = self.memo.borrow_mut();
        if memo.len() > 100_000 {
            memo.clear();
        }
        // A dictionary still loading: try again when it arrives.
        if full {
            memo.insert(h, m.clone());
        } else {
            self.half.set(true);
        }
        (!m.is_empty()).then_some(m)
    }
    /// Checks a text now, whatever the time. False if a dictionary is still loading.
    pub fn check(&self, s: &str) -> Option<(Marks, bool)> {
        self.check_in(s, &[])
    }
    pub fn check_in(&self, s: &str, langs: &[(usize, u16)]) -> Option<(Marks, bool)> {
        let rev = self.rev.as_ref()?;
        let mut r = rev.lock().ok()?;
        self.sync_version(r.version);
        let default;
        let code = match &self.lang {
            Some(s) => s.as_str(),
            None => {
                default = self.usual();
                &*default
            }
        };
        let mut views = self.words.borrow_mut();
        if views.len() > 200_000 {
            views.clear();
        }
        let mut v = vec![];
        let mut full = true;
        for (a, b) in ::spellcheck::words_of(s, r.extra) {
            let w = &s[a..b];
            let own = self.own_language(a, langs);
            if own == Some(lang::NO_PROOFING) {
                continue;
            }
            let own = own.and_then(|n| Some((n, lang::name(n)?)));
            let h = own.as_ref().map_or_else(|| fingerprint(w), |o| fingerprint_in(w, &[(0, o.0)]));
            let code = own.as_ref().map_or(code, |o| &*o.1);
            let bad = match views.get(&h) {
                Some(&m) => m,
                None => match r.inspect(code, w) {
                    Verdict::Pending => {
                        full = false;
                        false
                    }
                    x => *views.entry(h).or_insert(x == Verdict::Wrong),
                },
            };
            // Alone in the cell, as the heading of a month, nobody writes its full stop; and those that a series fills are right.
            let filled = || ooxml::regional::current().months_short.iter().any(|m| m.trim_end_matches('.').eq_ignore_ascii_case(s));
            let alone = bad && (a, b) == (0, s.len()) && (filled() || ::spellcheck::abbreviated(&format!("{s}."), (a, b), code));
            if bad && !alone && !::spellcheck::abbreviated(s, (a, b), code) {
                v.push((a as u32, b as u32));
            }
        }
        Some((v.into(), full))
    }
}

/// Underlines the misspelled words of a cell drawn as `ls` (lines of `runs`, whose texts
/// joined are the cell's text). `x0` and `bases` are where each line was drawn.
#[allow(clippy::too_many_arguments)]
pub fn underline_misspelled(er: &SheetMisspellings, m: &Marks, ls: &[Line], runs: &[Run], positions: &[(f32, f32)], (cell, mirrored): ((u32, u32), bool), px: f32, o: &mut Vec<Command>) {
    // Where each run starts in the cell's text, and where its next piece is.
    let mut begin = Vec::with_capacity(runs.len());
    let mut n = 0;
    for t in runs {
        begin.push(n);
        n += t.text.len();
    }
    let mut van: Vec<usize> = vec![0; runs.len()];
    for (l, &(x, base)) in ls.iter().zip(positions) {
        for (k, px0, shape) in l.logical() {
            let Some(t) = runs.get(k) else { continue };
            let s: &str = &shape.text;
            // Line breaks are not drawn: skip them to find the piece in its run.
            let mut i = van[k];
            while i < t.text.len() && !t.text[i..].starts_with(s) {
                i += t.text[i..].chars().next().map_or(1, char::len_utf8);
            }
            if i >= t.text.len() && !s.is_empty() {
                return;
            }
            van[k] = i + s.len();
            let (a0, a1) = (begin[k] + i, begin[k] + i + s.len());
            for &(a, b) in m.iter() {
                let (a, b) = (a as usize, b as usize);
                let (lo, hi) = (a.max(a0), b.min(a1));
                if lo >= hi {
                    continue;
                }
                let (xa, xb) = (x + px0 + shape.x_of(lo - a0) * t.size, x + px0 + shape.x_of(hi - a0) * t.size);
                let (xa, xb) = (xa.min(xb), xa.max(xb));
                // As the words of the line in a sheet that is mirrored afterwards.
                let (xa, xb) = if mirrored { (2. * x + l.width - xb, 2. * x + l.width - xa) } else { (xa, xb) };
                o.push(wavy(xa, xb, base + t.size * 0.16, px));
                er.seen.borrow_mut().push(SeenWord { bbox: [xa, base - t.size, xb - xa, t.size * 1.3], row: cell.0, col: cell.1, a: a as u32, b: b as u32 });
            }
        }
    }
}
