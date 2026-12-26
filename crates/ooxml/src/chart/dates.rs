//! Categories that are dates: each one goes where its day is, and not one after another.
use super::{val, num, Chart, ErrorSize, Series};
use crate::format::{date, series as serial};
use crate::light_sort::{sort_positions, LightSort};
use crate::xml::Node;

/// The last day there is, the 31st of December of 9999.
const LAST: f64 = 2_958_465.;

/// What an axis of dates counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd)]
pub enum Span {
    Days,
    Months,
    Years,
}
impl Span {
    pub const ALL: [Span; 3] = [Span::Days, Span::Months, Span::Years];
    /// Its name in both formats.
    pub fn name(self) -> &'static str {
        ["days", "months", "years"][self as usize]
    }
    pub fn named(s: &str) -> Option<Span> {
        Span::ALL.into_iter().find(|u| u.name() == s)
    }
    /// Which day, month or year that date is in.
    pub fn place(self, v: f64) -> i64 {
        let day = v.clamp(0., LAST).floor() as i64;
        if self == Span::Days {
            return day;
        }
        let (y, m, ..) = date(day, false);
        if self == Span::Years { y } else { y * 12 + m as i64 - 1 }
    }
    /// The date `n` of these after another. A month that is shorter ends before.
    pub fn after(self, v: f64, n: i64) -> Option<f64> {
        let day = v.clamp(0., LAST).floor() as i64;
        let new = if self == Span::Days {
            day.checked_add(n)? as f64
        } else {
            let (y, m, d, _) = date(day, false);
            let k = (y * 12 + m as i64 - 1).checked_add(n.checked_mul(if self == Span::Years { 12 } else { 1 })?)?;
            let (y, m) = (k.div_euclid(12), k.rem_euclid(12) as u32 + 1);
            (28..=d.max(1)).rev().chain([d.clamp(1, 28)]).find_map(|d| serial(y, m, d, false))?
        };
        (0. ..=LAST).contains(&new).then_some(new)
    }
}

/// What the categories are taken for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum How {
    /// Dates if they are.
    #[default]
    Automatic,
    Texts,
    Dates,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Time {
    pub how: How,
    /// How much a category takes. `None`: what there is between the nearest dates.
    pub base: Option<Span>,
    /// What the step of the axis, and the small one, count.
    pub step: Option<Span>,
    pub minor: Option<Span>,
}

/// What the element of an axis says of it.
pub(super) fn time(a: &Node) -> Time {
    if !a.is("dateAx") && !a.is("catAx") {
        return Time::default();
    }
    let auto = a.child("auto").is_some_and(Node::active);
    let unit = |k: &str| val(a, k).and_then(Span::named);
    let how = match (a.is("dateAx"), auto) {
        (_, true) => How::Automatic,
        (true, _) => How::Dates,
        (false, _) => How::Texts,
    };
    if !a.is("dateAx") {
        return Time { how, ..Default::default() };
    }
    Time { how, base: unit("baseTimeUnit"), step: unit("majorTimeUnit").filter(|_| num(a, "majorUnit").is_some()), minor: unit("minorTimeUnit").filter(|_| num(a, "minorUnit").is_some()) }
}

/// The dates of some categories and how they are written, if they are numbers and the axis `a`
/// takes them for dates.
pub(super) fn of_categories(c: Option<&Node>, a: Option<&Node>) -> (Vec<Option<f64>>, String) {
    let read = || {
        let (c, a) = (c?, a?);
        let forced = a.is("dateAx");
        if !forced && time(a).how != How::Automatic || !forced && !a.is("catAx") {
            return None;
        }
        let code = &c.find("numCache").or_else(|| c.find("numLit"))?.child("formatCode").map_or("General".into(), |f| f.text.trim().to_string());
        if !forced && !of_days(code) {
            return None;
        }
        let v = super::numbers(c);
        v.iter().flatten().all(|d| (0. ..=LAST).contains(d)).then(|| (v, code.clone())).filter(|x| x.0.iter().any(Option::is_some))
    };
    read().unwrap_or_default()
}
/// Whether a format writes days, months or years, and not only the time.
pub fn of_days(code: &str) -> bool {
    let f = crate::format::Format::parse(code);
    f.is_date() && !f.is_time()
}

impl Series {
    /// Leaves only these points, in this order.
    pub fn arrange(&mut self, order: &[usize]) {
        fn pick<T: Clone + Default>(v: &mut Vec<T>, order: &[usize]) {
            if !v.is_empty() {
                *v = order.iter().map(|i| v.get(*i).cloned().unwrap_or_default()).collect();
            }
        }
        pick(&mut self.values, order);
        pick(&mut self.categories, order);
        pick(&mut self.dates, order);
        pick(&mut self.label_cells, order);
        self.levels.iter_mut().for_each(|l| pick(l, order));
        pick(&mut self.xs, order);
        pick(&mut self.sizes, order);
        for e in &mut self.errors {
            if let ErrorSize::Custom(a, b) = &mut e.size {
                // Only one is that of all of them.
                [a, b].into_iter().filter(|v| v.len() > 1).for_each(|v| pick(v, order));
            }
        }
        // The new number of each point.
        let mut places = vec![None; order.iter().max().map_or(0, |m| m + 1)];
        order.iter().enumerate().for_each(|(new, old)| places[*old] = Some(new));
        fn renumber<T>(v: &mut Vec<(usize, T)>, places: &[Option<usize>]) {
            *v = std::mem::take(v).into_iter().filter_map(|(i, x)| Some(((*places.get(i)?)?, x))).collect();
            v.light_sort_by_key(|p| p.0);
        }
        renumber(&mut self.point_colors, &places);
        renumber(&mut self.point_explosion, &places);
        renumber(&mut self.point_labels, &places);
        self.hollow_points = self.hollow_points.iter().filter_map(|p| *places.get(*p)?).collect();
        self.hollow_points.light_sort();
    }
}

impl Chart {
    /// The dates of its categories, if the axis goes by them.
    pub fn dates(&self) -> Option<&Series> {
        let on_axes = self.groups.iter().all(|q| !q.kind.is_round() && !q.kind.is_xy() && !matches!(q.kind, super::Kind::Radar { .. }));
        if self.x.time.how == How::Texts || !on_axes {
            return None;
        }
        // Those of the first series are those of all of them.
        self.series().find(|s| !s.categories.is_empty() || !s.dates.is_empty()).filter(|s| s.dates.iter().any(Option::is_some))
    }
    /// The same chart with its points from the first date to the last one, as Office draws it
    /// however its cells are, and without those that have none. `None`: it already is so.
    pub fn by_date(&self) -> Option<Chart> {
        let order = self.date_order()?;
        let dates = &self.dates()?.dates;
        let sorted: Vec<Option<f64>> = order.iter().map(|i| dates[*i]).collect();
        let mut g = self.clone();
        for s in g.series_mut() {
            s.arrange(&order);
            s.dates = sorted.clone();
        }
        Some(g)
    }
    /// Which point goes in each place in `by_date`.
    pub fn date_order(&self) -> Option<Vec<usize>> {
        let dates = &self.dates()?.dates;
        if dates.iter().all(Option::is_some) && dates.windows(2).all(|w| w[0] <= w[1]) && self.series().all(|s| s.values.len() <= dates.len()) {
            return None;
        }
        let mut order: Vec<usize> = (0..dates.len()).filter(|i| dates[*i].is_some()).collect();
        // Those of the same day stay as they come.
        sort_positions(&mut order, &mut |a, b| dates[a].unwrap_or(0.).total_cmp(&dates[b].unwrap_or(0.)).then(a.cmp(&b)));
        Some(order)
    }
}
