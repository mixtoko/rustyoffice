//! Text to Columns of a fixed width: where each line is cut, over the first ones. A click puts a cut,
//! which is dragged to move it, and a double click takes it away; with the keyboard, the space bar and
//! the arrows with Shift.
use super::*;
use std::collections::BTreeSet;

/// The lines that are seen.
pub(super) const LINES: usize = 6;
/// The letters of each one that are seen.
const SEEN: u32 = 62;
const LETTER: f32 = 8.;
const ROW: f32 = 18.;
const RULER: f32 = 20.;
/// The most letters a cell has.
const LONGEST: u32 = 32_767;
const MOST: usize = 255;

/// What is done to the cuts; their dialog gets it in `touch`. The places are of the letters that are seen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum CutOp {
    /// Somewhere in it, still to be known.
    Here,
    /// The mouse, and whether it is the second click.
    Press(i16, bool),
    Drag(i16),
    Release,
    /// The caret, that many letters.
    Step(i16),
    /// The caret, with the cut where it is.
    Carry(i16),
    /// To the cut before or after.
    Jump(bool),
    Toggle,
    Remove,
    Scroll(i8),
}

pub(super) const HEIGHT: f32 = RULER + LINES as f32 * ROW + 4.;
pub(super) const WIDTH: f32 = SEEN as f32 * LETTER + 9.;

#[derive(Clone, Default)]
pub(in crate::ui) struct Cuts {
    pub id: u8,
    lines: Vec<Vec<char>>,
    at: BTreeSet<u32>,
    caret: u32,
    /// The first letter that is seen.
    first: u32,
    /// How many letters the longest line has.
    long: u32,
    /// The cut held with the mouse.
    held: Option<u32>,
}
impl Cuts {
    /// Over those texts, cut where all of them have a gap.
    pub fn new(id: u8, texts: &[String]) -> Cuts {
        let lines: Vec<Vec<char>> = texts.iter().map(|t| t.chars().take(2000).map(|c| if c.is_control() { ' ' } else { c }).collect()).collect();
        let long = lines.iter().map(|l| l.len()).max().unwrap_or(0) as u32;
        let gap = |p: usize| lines.iter().all(|l| l.get(p - 1).is_none_or(|c| *c == ' ')) && lines.iter().any(|l| l.get(p).is_some_and(|c| *c != ' ')) && lines.iter().any(|l| l[..p.min(l.len())].iter().any(|c| *c != ' '));
        let at: BTreeSet<u32> = (1..long as usize).filter(|p| gap(*p)).map(|p| p as u32).take(MOST).collect();
        let caret = at.first().copied().unwrap_or(0);
        Cuts { id, lines: lines.into_iter().take(LINES).collect(), at, caret, long, ..Default::default() }.seen()
    }
    pub fn places(&self) -> Vec<u32> {
        self.at.iter().copied().collect()
    }
    /// As they are typed: «5; 12; 20».
    pub fn text(&self) -> String {
        self.at.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("; ")
    }
    pub fn read(&mut self, s: &str) {
        self.at = s.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).filter(|p| (1..LONGEST).contains(p)).take(MOST).collect();
    }
    /// How far the caret goes: there may be longer lines below, but not much to see there.
    fn last(&self) -> u32 {
        self.long.max(self.at.last().map_or(0, |p| p + 1)).max(1)
    }
    fn put(&mut self, p: u32) {
        if p > 0 && self.at.len() < MOST {
            self.at.insert(p);
        }
    }
    /// Takes the cut that is in `from` to `to`, unless there is one there.
    fn carry(&mut self, from: u32, to: u32) -> bool {
        let can = to > 0 && !self.at.contains(&to) && self.at.remove(&from);
        if can {
            self.at.insert(to);
        }
        can
    }
    /// With the caret in sight.
    fn seen(mut self) -> Cuts {
        self.follow();
        self
    }
    fn follow(&mut self) {
        self.first = self.first.min(self.caret.saturating_sub(1)).max((self.caret + 2).saturating_sub(SEEN));
    }
    pub fn touch(&mut self, a: CutOp) {
        let last = self.last();
        let place = |k: i16| (self.first as i64 + k as i64).clamp(0, last as i64) as u32;
        let to = |by: i16| (self.caret as i64 + by as i64).clamp(0, last as i64) as u32;
        match a {
            CutOp::Here => return,
            CutOp::Press(k, twice) => {
                let p = place(k);
                self.caret = p;
                if twice {
                    self.at.remove(&p);
                } else {
                    self.put(p);
                }
                self.held = self.at.contains(&p).then_some(p);
            }
            CutOp::Drag(k) => {
                let p = place(k);
                if self.held.is_some_and(|h| h != p && self.carry(h, p)) {
                    (self.held, self.caret) = (Some(p), p);
                }
            }
            CutOp::Release => self.held = None,
            CutOp::Step(by) => self.caret = to(by),
            CutOp::Carry(by) => {
                let p = to(by);
                if self.carry(self.caret, p) {
                    self.caret = p;
                }
            }
            CutOp::Jump(on) => {
                let next = if on { self.at.range(self.caret + 1..).next() } else { self.at.range(..self.caret).next_back() };
                self.caret = next.copied().unwrap_or(if on { last } else { 0 });
            }
            CutOp::Toggle if self.at.remove(&self.caret) => {}
            CutOp::Toggle => self.put(self.caret),
            CutOp::Remove => _ = self.at.remove(&self.caret),
            CutOp::Scroll(by) => {
                self.first = (self.first as i64 + by as i64 * 4).clamp(0, (last + 2).saturating_sub(SEEN) as i64) as u32;
                return;
            }
        }
        self.follow();
    }
}

pub(super) fn key(k: Key, m: Mods) -> Option<CutOp> {
    Some(match k {
        Key::Left | Key::Right if m.ctrl => CutOp::Jump(k == Key::Right),
        Key::Left if m.shift => CutOp::Carry(-1),
        Key::Right if m.shift => CutOp::Carry(1),
        Key::Left => CutOp::Step(-1),
        Key::Right => CutOp::Step(1),
        Key::Home => CutOp::Step(i16::MIN),
        Key::End => CutOp::Step(i16::MAX),
        Key::Char(' ') if !m.ctrl && !m.alt => CutOp::Toggle,
        Key::Delete | Key::Backspace => CutOp::Remove,
        _ => return None,
    })
}

impl App {
    fn cut_op(&mut self, a: CutOp) {
        if let Some(id) = self.dialog.as_ref().and_then(|d| d.order.iter().find(|x| x.1 == Kind::Cuts)).map(|x| x.0) {
            self.dialog_action(Act::Cuts(id, a));
        }
    }
    /// The gap between letters nearest to that point.
    fn cut_at(&self, x: f32) -> Option<i16> {
        let d = self.dialog.as_ref()?;
        let id = d.order.iter().find(|x| x.1 == Kind::Cuts)?.0;
        Some(((x - d.bboxes.get(&id)?[0] - 4.) / LETTER).round() as i16)
    }
    pub(in crate::ui) fn cuts_press(&mut self, a: Option<Action>, x: f32, times: u32) -> bool {
        if !matches!(a, Some(Action::Dialog(Act::Cuts(..)))) || self.menu.is_some() {
            return false;
        }
        let Some(k) = self.cut_at(x) else { return false };
        self.cut_op(CutOp::Press(k, times == 2));
        true
    }
    pub(in crate::ui) fn cuts_drag(&mut self, x: f32) {
        if let Some(k) = self.cut_at(x) {
            self.cut_op(CutOp::Drag(k));
        }
    }
    pub(in crate::ui) fn cuts_release(&mut self) {
        self.cut_op(CutOp::Release);
    }
    pub(super) fn paint_cuts(&mut self, o: &mut Vec<Command>, d: &mut Dialog, g: &Cuts, x: f32, y: f32, t: &Theme) {
        let c = [x, y, WIDTH, HEIGHT];
        o.push(Command::Rect { x, y, w: c[2], h: c[3], color: t.field });
        o.push(Command::Rect { x, y, w: c[2], h: RULER, color: t.bar });
        let (x0, bottom) = (x + 4., y + HEIGHT);
        let across = |p: u32| x0 + (p - g.first) as f32 * LETTER;
        for p in g.first..=g.first + SEEN {
            let long = if p % 10 == 0 { 8. } else if p % 5 == 0 { 5. } else { 2. };
            o.push(Command::Rect { x: across(p), y: y + RULER - long, w: 1., h: long, color: t.muted });
            if p % 10 == 0 && p > 0 && p + 2 < g.first + SEEN {
                self.raw_label(o, &p.to_string(), across(p) + 3., y + 7., 10., t.muted, false);
            }
        }
        // Each letter in its place, whatever its width: what is cut is what is seen.
        let face = self.fonts.find("Courier New", false, false);
        let size = 13.;
        for (i, l) in g.lines.iter().enumerate() {
            let base = y + RULER + 2. + (i as f32 + 0.5) * ROW + face.x_height * size * 0.62;
            for (k, s) in l.iter().enumerate().skip(g.first as usize).take(SEEN as usize).filter(|x| !x.1.is_whitespace()) {
                let shape = self.fonts.shape_text(&face, s.encode_utf8(&mut [0; 4]));
                let gap = (LETTER - shape.width * size) / 2.;
                o.push(Command::Text { x: across(k as u32) + gap, y: base, size, color: t.text, shape, rotation: 0. });
            }
        }
        let seen = |p: &u32| (g.first..=g.first + SEEN).contains(p);
        for p in g.at.iter().copied().filter(seen) {
            o.push(Command::Rect { x: across(p) - 0.5, y: y + 4., w: 1.5, h: bottom - y - 4., color: t.accent });
            o.push(Command::Rect { x: across(p) - 3., y: y + 2., w: 7., h: 7., color: t.accent });
        }
        let on = d.focus == g.id;
        if on && seen(&g.caret) {
            o.extend(render::frame(across(g.caret) - 4.5, y + 0.5, 10., RULER - 2., 1.5, t.text));
        }
        o.extend(render::frame(x, y, c[2], c[3], if on { 1.5 } else { 1. }, if on { t.accent } else { t.line }));
        self.areas.push((c, Action::Dialog(Act::Cuts(g.id, CutOp::Here))));
        d.order.push((g.id, Kind::Cuts, 0, 0));
        d.bboxes.insert(g.id, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cuts(v: &[&str]) -> Cuts {
        Cuts::new(9, &v.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn proposed_where_all_have_a_gap() {
        assert_eq!(cuts(&["Ana   12  x", "Berta  3  yy", "Eva   104"]).places(), [6, 10]);
        assert_eq!(cuts(&["  ab", "  cd"]).places(), [0; 0]);
        assert_eq!(cuts(&["abc", ""]).places(), [0; 0]);
        assert_eq!(cuts(&[]).places(), [0; 0]);
    }
    #[test]
    fn put_moved_and_taken_away() {
        let mut g = cuts(&["abcdefghij"]);
        g.touch(CutOp::Press(3, false));
        g.touch(CutOp::Drag(5));
        g.touch(CutOp::Release);
        g.touch(CutOp::Drag(8));
        assert_eq!(g.places(), [5]);
        g.touch(CutOp::Press(2, false));
        // Over another one it does not go, but it can go past it.
        g.touch(CutOp::Drag(5));
        assert_eq!(g.places(), [2, 5]);
        g.touch(CutOp::Drag(7));
        assert_eq!(g.text(), "5; 7");
        g.touch(CutOp::Release);
        g.touch(CutOp::Press(7, false));
        g.touch(CutOp::Press(7, true));
        assert_eq!(g.places(), [5]);
        // At the ends there is nothing to cut.
        g.touch(CutOp::Press(-40, false));
        assert_eq!((g.places(), g.caret), (vec![5], 0));
        for a in [CutOp::Jump(true), CutOp::Carry(1), CutOp::Carry(1)] {
            g.touch(a);
        }
        assert_eq!((g.places(), g.caret), (vec![7], 7));
        g.touch(CutOp::Remove);
        g.touch(CutOp::Step(i16::MAX));
        g.touch(CutOp::Step(-1));
        g.touch(CutOp::Toggle);
        assert_eq!(g.places(), [9]);
        g.touch(CutOp::Toggle);
        assert!(g.places().is_empty());
        g.read("12, 0 3;3 99999 x4");
        assert_eq!(g.places(), [3, 4, 12]);
    }
    #[test]
    fn a_long_line_goes_along() {
        let mut g = cuts(&[&"a".repeat(5000)]);
        g.touch(CutOp::Step(i16::MAX));
        assert!(g.first + SEEN > g.caret && g.caret == 2000);
        g.touch(CutOp::Press(4, false));
        assert_eq!(g.places(), [g.first + 4]);
        g.touch(CutOp::Step(i16::MIN));
        assert_eq!((g.first, g.caret), (0, 0));
        g.touch(CutOp::Scroll(-3));
        assert_eq!(g.first, 0);
    }
}
