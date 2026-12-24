//! Pies whose smallest slices go apart: in a second pie, or in a bar.
use super::{num, val, Series, MAX_POINTS};
use crate::xml::Node;
use std::fmt::Write;

/// Which points go apart.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Apart {
    /// The last third of them.
    #[default]
    Automatic,
    /// So many of the last ones.
    Last(usize),
    /// Those with less than that percentage, or that value.
    Percent(f64),
    Value(f64),
    /// These.
    Points(Vec<usize>),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    /// A bar instead of a pie.
    pub bar: bool,
    pub apart: Apart,
    /// Size of the second one, as a percentage of the first.
    pub size: u32,
    /// From one to the other.
    pub lines: bool,
}
impl Default for Split {
    fn default() -> Self {
        Split { bar: false, apart: Apart::Automatic, size: 75, lines: true }
    }
}
impl Split {
    pub fn read(g: &Node) -> Split {
        let at = num(g, "splitPos");
        let apart = match val(g, "splitType") {
            Some("pos") => Apart::Last(at.unwrap_or(2.).clamp(0., MAX_POINTS as f64) as usize),
            Some("percent") => Apart::Percent(at.unwrap_or(10.)),
            Some("val") => Apart::Value(at.unwrap_or(0.)),
            Some("cust") => {
                let mut v: Vec<usize> = g.child("custSplit").into_iter().flat_map(|c| c.all_items("secondPiePt")).filter_map(|p| p.num::<usize>("val")).filter(|i| *i < MAX_POINTS).take(1_000).collect();
                crate::light_sort::LightSort::light_sort(&mut v[..]);
                Apart::Points(v)
            }
            // Without a kind, the number says how many.
            _ => at.map_or(Apart::Automatic, |n| Apart::Last(n.clamp(0., MAX_POINTS as f64) as usize)),
        };
        Split { bar: val(g, "ofPieType") == Some("bar"), apart, size: num(g, "secondPieSize").unwrap_or(75.).clamp(5., 200.) as u32, lines: g.child("serLines").is_some() }
    }
    /// Whether each point goes apart.
    pub fn of(&self, s: &Series) -> Vec<bool> {
        self.among(&s.values)
    }
    pub fn among(&self, values: &[Option<f64>]) -> Vec<bool> {
        let n = values.len();
        let last = |k: usize| (0..n).map(|i| i + k >= n).collect();
        let size = |i: usize| values[i].unwrap_or(0.).abs();
        match &self.apart {
            Apart::Automatic => last(n.div_ceil(3)),
            Apart::Last(k) => last(*k),
            Apart::Percent(p) => {
                let all: f64 = (0..n).map(size).sum();
                (0..n).map(|i| size(i) < all * p / 100.).collect()
            }
            Apart::Value(v) => (0..n).map(|i| size(i) < *v).collect(),
            Apart::Points(v) => (0..n).map(|i| v.binary_search(&i).is_ok()).collect(),
        }
    }
    /// In a few words, with the room between them, for the formats that only know how many go apart.
    pub fn told(&self, gap: u32) -> String {
        let (kind, at) = match &self.apart {
            Apart::Automatic => ("auto", String::new()),
            Apart::Last(k) => ("pos", k.to_string()),
            Apart::Percent(p) => ("percent", p.to_string()),
            Apart::Value(v) => ("val", v.to_string()),
            Apart::Points(v) => ("cust", v.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")),
        };
        format!("{kind};{at};{};{gap};{}", self.size, self.lines as u8)
    }
    /// What `told` said, and the room.
    pub fn heard(s: &str, bar: bool) -> Option<(Split, u32)> {
        let v: Vec<&str> = s.split(';').collect();
        let [kind, at, size, gap, lines] = v[..] else { return None };
        let n = || at.parse::<f64>().ok().filter(|v| v.is_finite());
        let apart = match kind {
            "auto" => Apart::Automatic,
            "pos" => Apart::Last(at.parse().ok().filter(|k| *k <= MAX_POINTS)?),
            "percent" => Apart::Percent(n()?),
            "val" => Apart::Value(n()?),
            "cust" => {
                let mut v: Vec<usize> = at.split(',').take(1_000).filter_map(|i| i.parse().ok()).filter(|i| *i < MAX_POINTS).collect();
                crate::light_sort::LightSort::light_sort(&mut v[..]);
                Apart::Points(v)
            }
            _ => return None,
        };
        Some((Split { bar, apart, size: size.parse::<u32>().ok()?.clamp(5, 200), lines: lines == "1" }, gap.parse::<u32>().ok()?.min(500)))
    }
    /// What goes after the series.
    pub fn part(&self, gap: u32) -> String {
        let mut o = format!("<c:gapWidth val=\"{gap}\"/>");
        let (kind, at) = match &self.apart {
            Apart::Automatic => ("auto", None),
            Apart::Last(k) => ("pos", Some(*k as f64)),
            Apart::Percent(p) => ("percent", Some(*p)),
            Apart::Value(v) => ("val", Some(*v)),
            Apart::Points(_) => ("cust", None),
        };
        let _ = write!(o, "<c:splitType val=\"{kind}\"/>");
        if let Some(v) = at {
            let _ = write!(o, "<c:splitPos val=\"{v}\"/>");
        }
        if let Apart::Points(v) = &self.apart {
            o += "<c:custSplit>";
            v.iter().for_each(|i| {
                let _ = write!(o, "<c:secondPiePt val=\"{i}\"/>");
            });
            o += "</c:custSplit>";
        }
        let _ = write!(o, "<c:secondPieSize val=\"{}\"/>", self.size.clamp(5, 200));
        if self.lines {
            o += "<c:serLines><c:spPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"7F7F7F\"/></a:solidFill></a:ln></c:spPr></c:serLines>";
        }
        o
    }
}
