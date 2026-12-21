//! The look of a table over plain cells: titles, bands, total and rules of one color.
use crate::edit::{Editor, R};
use crate::stylize::{BorderSide, Restyle};
use crate::styles::Stroke;
use std::collections::HashMap;
use crate::{Range, TableStyleIntensity, Workbook};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub color: u32,
    pub intensity: TableStyleIntensity,
    pub titles: bool,
    /// The last row has the totals.
    pub total: bool,
    pub bands: bool,
    pub first_column: bool,
}

/// Mixes a color with white (`k` 1) or black (`k` -1).
pub fn tint(c: u32, k: f32) -> u32 {
    let to = if k > 0. { 255. } else { 0. };
    [16, 8, 0].into_iter().fold(0, |o, s| {
        let x = (c >> s & 0xFF) as f32;
        o << 8 | (x + (to - x) * k.abs()).round() as u32
    })
}
/// White or black, whichever is read better over a color.
pub fn over(c: u32) -> u32 {
    let l = 0.299 * (c >> 16 & 0xFF) as f32 + 0.587 * (c >> 8 & 0xFF) as f32 + 0.114 * (c & 0xFF) as f32;
    if l < 150. { 0xFFFFFF } else { 0 }
}

impl Look {
    /// Background, letters and bold of a cell of a table of `rows` rows.
    pub fn cell(&self, f: u32, c: u32, rows: u32) -> (Option<u32>, u32, bool) {
        let title = self.titles && f == 0;
        let total = self.total && f + 1 == rows;
        let band = self.bands && (f - (self.titles && f > 0) as u32) % 2 == 0;
        let bold = title || total || self.first_column && c == 0;
        let (fill, letters) = match self.intensity {
            TableStyleIntensity::Light if title || total => (None, tint(self.color, -0.35)),
            TableStyleIntensity::Light => (band.then(|| tint(self.color, 0.85)), 0),
            TableStyleIntensity::Media if title => (Some(self.color), over(self.color)),
            TableStyleIntensity::Media if total => (None, 0),
            TableStyleIntensity::Media => (band.then(|| tint(self.color, 0.8)), 0),
            TableStyleIntensity::Dark => {
                let x = if title || total { tint(self.color, -0.5) } else if band { tint(self.color, -0.2) } else { self.color };
                (Some(x), over(x))
            }
        };
        (fill, letters, bold)
    }
}

impl Editor {
    /// Gives a range the look of a table. Numbers, alignment and fonts stay as they are.
    pub fn autoformat(&mut self, l: &mut Workbook, i: usize, r: Range, look: &Look) -> R<()> {
        let rows = r.f1 - r.f0 + 1;
        let line = tint(look.color, if look.intensity == TableStyleIntensity::Dark { 0.5 } else { 0. });
        let dress = |f: u32, c: u32| {
            let (fill, letters, bold) = look.cell(f, c, rows);
            let mut v = vec![Restyle::Fill(fill), Restyle::Color((letters != 0).then_some(letters)), Restyle::Bold(bold)];
            let side = |on: bool, s: BorderSide, t: Stroke| Restyle::Border(s, on.then_some((t, line)));
            let title = look.titles && f == 0;
            let total = look.total && f + 1 == rows;
            v.push(side(f == 0 || total, BorderSide::Up, Stroke::Thin));
            v.push(side(f + 1 == rows || title, BorderSide::Down, Stroke::Thin));
            v
        };
        // There are few kinds of cells: each one is worked out once for every style it had.
        let mut known: HashMap<(u16, [bool; 5]), u16> = HashMap::new();
        let mut memo = Default::default();
        self.style_with(l, i, r, &mut |e, l, base, f, c| {
            let (f, c) = (f - r.f0, c - r.c0);
            let k = (base, [f == 0, f + 1 == rows, f % 2 == 0, f == 1, c == 0]);
            if let Some(s) = known.get(&k) {
                return Ok(*s);
            }
            let s = e.restyled(l, &mut memo, base, dress(f, c))?;
            known.insert(k, s);
            Ok(s)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    #[test]
    fn looks() {
        let (mut l, mut e) = workbook(&["a;b", "1;2", "3;4", "5;6", "9;12"]);
        let mut look = Look { color: 0x3A6EA5, intensity: TableStyleIntensity::Media, titles: true, total: true, bands: true, first_column: false };
        e.autoformat(&mut l, 0, Range::read("A1:B5").unwrap(), &look).unwrap();
        let fill = |l: &Workbook, f: u32| l.styles.style(l.sheets[0].style(f, 0)).fill;
        assert_eq!([0, 1, 2, 3, 4].map(|f| fill(&l, f).is_some()), [true, true, false, true, false]);
        let b = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(fill(&b, 0), Some(0x3A6EA5));
        // Another look leaves nothing of the first one, and each is one step.
        look = Look { intensity: TableStyleIntensity::Light, titles: false, total: false, bands: false, ..look };
        e.autoformat(&mut l, 0, Range::read("A1:B5").unwrap(), &look).unwrap();
        assert!((0..5).all(|f| fill(&l, f).is_none()));
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!(l.sheets[0].style(0, 0), 0);
    }
    #[test]
    #[ignore]
    fn timings() {
        let rows: Vec<String> = (0..100_000).map(|k| format!("{k};{};x;{};4", k * 7 % 1000, k * 13 % 977)).collect();
        let (mut l, mut e) = workbook(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        let r = Range::read("A1:E100000").unwrap();
        let clock = |name: &str, t: std::time::Instant| eprintln!("{name}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.);
        let t = std::time::Instant::now();
        e.autoformat(&mut l, 0, r, &Look { color: 0x3A6EA5, intensity: TableStyleIntensity::Media, titles: true, total: true, bands: true, first_column: false }).unwrap();
        clock("autoformat", t);
        let t = std::time::Instant::now();
        e.bytes(&l).unwrap();
        clock("save", t);
        use crate::analysis::{Analysis, Tails};
        let two = Range::read("A1:B100000").unwrap();
        for (name, r, a) in [
            ("regression", two, Analysis::Regression { y_first: false, intercept: true }),
            ("correlation", r, Analysis::Correlation),
            ("anova", two, Analysis::Anova),
            ("t", two, Analysis::TTest { kind: Tails::OtherVariance, difference: 0. }),
            ("histogram", two, Analysis::Histogram(None)),
        ] {
            let t = std::time::Instant::now();
            e.analyze(&mut l, 0, r, false, &a).unwrap();
            clock(name, t);
        }
        let t = std::time::Instant::now();
        let x = crate::consolidate::Consolidation { sources: vec![(0, two), (0, two)], left: true, ..Default::default() };
        let i = l.sheets.len() - 1;
        e.consolidate(&mut l, &x, (i, 0, 20)).unwrap();
        clock("consolidate", t);
        // A data table over a sum of everything, and typing afterwards.
        e.write(&mut l, 0, vec![(0, 7, "=SUM(A1:A100000)+I1".into()), (1, 6, "1".into()), (2, 6, "2".into())]).unwrap();
        let t = std::time::Instant::now();
        e.insert_data_table(&mut l, 0, Range::read("G1:H3").unwrap(), None, Some((0, 8))).unwrap();
        clock("data table", t);
        let t = std::time::Instant::now();
        e.write(&mut l, 0, vec![(5, 1, "9".into())]).unwrap();
        clock("typing", t);
        let t = std::time::Instant::now();
        e.save_scenario(&mut l, 0, "a", "", &[Range::read("A5").unwrap()]).unwrap();
        clock("scenario", t);
        let t = std::time::Instant::now();
        e.bytes(&l).unwrap();
        clock("save", t);
    }
}
