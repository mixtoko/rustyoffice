//! Excel 2010 sparklines: they live in the sheet's extension list.
use ooxml::light_sort::LightSort as _;
use crate::{cell_ref, Workbook, Range, Kind};
use ooxml::theme::Color;
use ooxml::xml::Node;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Class {
    Line,
    Column,
    /// Win/loss: equal bars up or down.
    WinLoss,
}

/// What the sparklines of a group share.
#[derive(Clone, Debug)]
pub struct Group {
    pub class: Class,
    pub series: Color,
    pub negative: Option<Color>,
    pub bookmarks: Option<Color>,
    pub height: Option<Color>,
    pub low: Option<Color>,
    pub first: Option<Color>,
    pub last: Option<Color>,
    pub axis: Option<Color>,
    /// Line weight, in points.
    pub thickness: f32,
    /// Fixed minimum and maximum of the vertical axis.
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Sparkline {
    pub cell: (u32, u32),
    /// Sheet of the data; without it, the same sheet.
    pub sheet: Option<String>,
    pub data: Range,
    pub group: Arc<Group>,
}

const MAX: usize = 100_000;

/// Reads the `sparklineGroup`s of an extension.
pub fn read(n: &Node, color: &dyn Fn(&Node) -> Option<Color>) -> Vec<Sparkline> {
    let mut v = vec![];
    n.walk(&mut |g| {
        if !g.is("sparklineGroup") || v.len() >= MAX {
            return;
        }
        let on = |k: &str| g.attr(k).is_some_and(|x| x == "1" || x == "true");
        let c = |k: &str| g.child(k).and_then(color);
        let custom = |k: &str| g.attr(k).filter(|_| g.attr(&format!("{}AxisType", &k[6..].to_lowercase())) == Some("custom")).and_then(|x| x.parse().ok());
        let group = Arc::new(Group {
            class: match g.attr("type") {
                Some("column") => Class::Column,
                Some("stacked") => Class::WinLoss,
                _ => Class::Line,
            },
            series: c("colorSeries").unwrap_or(0x376092),
            negative: c("colorNegative").filter(|_| on("negative")),
            bookmarks: c("colorMarkers").filter(|_| on("markers")),
            height: c("colorHigh").filter(|_| on("high")),
            low: c("colorLow").filter(|_| on("low")),
            first: c("colorFirst").filter(|_| on("first")),
            last: c("colorLast").filter(|_| on("last")),
            axis: c("colorAxis").filter(|_| on("displayXAxis")),
            thickness: g.num::<f32>("lineWeight").unwrap_or(0.75).clamp(0.25, 6.),
            min: custom("manualMin"),
            max: custom("manualMax"),
        });
        let Some(list) = g.child("sparklines") else { return };
        for s in list.all_items("sparkline") {
            let (Some(f), Some(r)) = (s.child("f"), s.child("sqref")) else { continue };
            let Some(cell) = cell_ref(r.text.trim()) else { continue };
            let f = f.text.trim();
            let (sheet, range) = match f.rsplit_once('!') {
                Some((h, r)) => (Some(h.trim_matches('\'').replace("''", "'")), r),
                None => (None, f),
            };
            let Some(data) = Range::read(&range.replace('$', "")) else { continue };
            v.push(Sparkline { cell, sheet, data, group: group.clone() });
        }
    });
    v.light_sort_by_key(|m| m.cell);
    v
}

impl crate::Sheet {
    pub fn sparkline(&self, f: u32, c: u32) -> Option<&Sparkline> {
        let v = &self.sparklines;
        v.binary_search_by_key(&(f, c), |m| m.cell).ok().map(|i| &v[i])
    }
}

impl Sparkline {
    /// The values, in order; those that are not numbers, empty. At most 1000.
    pub fn values(&self, l: &Workbook, current: usize) -> Vec<Option<f64>> {
        let h = match &self.sheet {
            Some(n) => l.sheets.iter().find(|h| h.name.eq_ignore_ascii_case(n)),
            None => l.sheets.get(current),
        };
        let Some(h) = h else { return vec![] };
        let r = self.data;
        let row = r.f0 == r.f1;
        let n = if row { r.c1 - r.c0 + 1 } else { r.f1 - r.f0 + 1 }.min(1000);
        (0..n)
            .map(|i| {
                let (f, c) = if row { (r.f0, r.c0 + i) } else { (r.f0 + i, r.c0) };
                h.cell(f, c).filter(|x| x.kind == Kind::Num).map(|x| f64::from_bits(x.datum)).filter(|x| x.is_finite())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_groups() {
        let x = r#"<extLst><ext><x14:sparklineGroups><x14:sparklineGroup type="column" negative="1" displayXAxis="1"><x14:colorSeries rgb="FF376092"/><x14:colorNegative rgb="FFD00000"/><x14:colorAxis rgb="FF000000"/><x14:sparklines><x14:sparkline><xm:f>'Mi hoja'!A1:E1</xm:f><xm:sqref>F1</xm:sqref></x14:sparkline><x14:sparkline><xm:f>A2:E2</xm:f><xm:sqref>F2</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup><x14:sparklineGroup><x14:sparklines><x14:sparkline><xm:f>basura</xm:f><xm:sqref>F3</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst>"#;
        let n = Node::read(x.as_bytes()).unwrap();
        let v = read(&n, &|c| c.attr("rgb").and_then(ooxml::theme::hex));
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].cell, (0, 5));
        assert_eq!(v[0].sheet.as_deref(), Some("Mi hoja"));
        assert_eq!(v[1].data, Range::read("A2:E2").unwrap());
        assert_eq!(v[0].group.class, Class::Column);
        assert_eq!(v[0].group.negative, Some(0xD00000));
        assert!(v[0].group.axis.is_some() && v[0].group.bookmarks.is_none());
    }
}
