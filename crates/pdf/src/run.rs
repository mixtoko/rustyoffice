//! Lines that go on from one another, as a single stroke.
//!
//! What draws gives each stretch of a line on its own. Written that way, one through thousands of
//! points takes three times the room and a reader needs seconds to show it.
use crate::content::Content;
use render::{Color, Command};

/// A stroke does not go through more: what readers do with one grows faster than its length.
const MOST: usize = 500;

/// The stretches seen and not written yet.
#[derive(Default)]
pub(crate) struct Run {
    points: Vec<(f32, f32)>,
    pub color: Color,
    thickness: f32,
}
impl Run {
    /// Whether that command goes on from the last one.
    pub fn goes_on(&self, o: &Command) -> bool {
        matches!(o, Command::Line { x0, y0, thickness, color, dash, .. }
            if self.points.last() == Some(&(*x0, *y0)) && *color == self.color && *thickness == self.thickness && dash.rhythm().is_none())
    }
    /// Takes a line, and says whether it could: one with dashes is not for here. Those of before
    /// have to be written first, unless it goes on from them.
    pub fn take(&mut self, o: &Command) -> bool {
        let Command::Line { x0, y0, x1, y1, thickness, color, dash } = o else { return false };
        if dash.rhythm().is_some() {
            return false;
        }
        if self.points.is_empty() {
            self.points.push((*x0, *y0));
            (self.color, self.thickness) = (*color, *thickness);
        }
        self.points.push((*x1, *y1));
        true
    }
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    /// Writes them, with y downwards from `h`. The colour is already set.
    pub fn write(&mut self, s: &mut Content, h: f32) {
        s.digit(self.thickness.max(0.25));
        s.push_str(" w ");
        if let [a, b] = self.points[..] {
            s.digits(&[a.0, h - a.1]);
            s.push_str("m ");
            s.digits(&[b.0, h - b.1]);
            s.push_str("l S\n");
        } else {
            // Round, or thin points would stick out of the corners.
            s.push_str("1 j ");
            let mut from = 0;
            while from + 1 < self.points.len() {
                let to = (from + MOST).min(self.points.len() - 1);
                // The last stretch again, for the corner between the two pieces.
                crate::outline(s, &self.points[from.saturating_sub(1)..=to], h);
                s.push_str("S\n");
                from = to;
            }
            s.push_str("0 j\n");
        }
        self.points.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{create_with, Options};
    use layout::Page;
    use render::Dash;

    fn written(commands: Vec<Command>) -> String {
        let page = Page { width: 200., height: 200., commands, ..Default::default() };
        let (_, streams) = crate::tags_tests::read(&create_with(&[page], &Options::default(), &std::sync::atomic::AtomicBool::new(false)).unwrap());
        streams.into_iter().find(|s| s.contains(" w ")).unwrap_or_default()
    }
    fn line(a: (f32, f32), b: (f32, f32), thickness: f32, color: Color, dash: Dash) -> Command {
        Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color, dash }
    }
    fn strokes(s: &str) -> usize {
        s.split_whitespace().filter(|x| *x == "S").count()
    }

    #[test]
    fn a_line_through_many_points_is_one_stroke() {
        let at = |i: usize| (i as f32 * 0.4, if i % 2 == 0 { 10. } else { 90. + (i % 7) as f32 });
        let v: Vec<Command> = (0..400).map(|i| line(at(i), at(i + 1), 1.5, 0x336699, Dash::Solid)).collect();
        let s = written(v);
        assert_eq!((strokes(&s), s.matches(" l").count(), s.matches(" w ").count()), (1, 400, 1), "{s}");
        // Whatever comes after has its corners as always.
        assert!(s.contains("1 j ") && s.trim_end().ends_with("0 j"), "{s}");
    }
    #[test]
    fn a_very_long_one_is_cut_and_nothing_is_missing() {
        let at = |i: usize| ((i % 2 * 150) as f32, (i * 37 % 200) as f32);
        let v: Vec<Command> = (0..5000).map(|i| line(at(i), at(i + 1), 1., 0, Dash::Solid)).collect();
        let s = written(v);
        // Each piece starts with the last stretch of the one before.
        assert_eq!((strokes(&s), s.matches(" l").count()), (10, 5009));
    }
    #[test]
    fn only_what_goes_on_and_looks_the_same_is_joined() {
        let (a, b, c) = ((10., 10.), (50., 20.), (90., 10.));
        let first = line(a, b, 1., 7, Dash::Solid);
        let one = strokes(&written(vec![first.clone(), line(b, c, 1., 7, Dash::Solid)]));
        assert_eq!(one, 1);
        for other in [line(a, c, 1., 7, Dash::Solid), line(b, c, 2., 7, Dash::Solid), line(b, c, 1., 8, Dash::Solid), line(b, c, 1., 7, Dash::Dashed)] {
            let s = written(vec![first.clone(), other]);
            assert!(strokes(&s) == 2 && !s.contains(" j"), "{s}");
        }
        // With something in between, it goes under it.
        let s = written(vec![first.clone(), Command::Rect { x: 40., y: 10., w: 20., h: 20., color: 1 }, line(b, c, 1., 7, Dash::Solid)]);
        assert!(strokes(&s) == 2 && s.find("S").unwrap() < s.find("re f").unwrap(), "{s}");
        // Nor what is not a number.
        let bad = (f32::NAN, 5.);
        assert_eq!(strokes(&written(vec![line(a, bad, 1., 7, Dash::Solid), line(bad, c, 1., 7, Dash::Solid)])), 2);
    }
}
