//! The axis of dates: where each point goes and which dates are written.
use super::MAX_MARKS;
use ooxml::chart::{Chart, Span};
use ooxml::format::Format;

/// Steps between the dates that are written, the first that has room for them.
const STEPS: [(i64, Span); 20] = [
    (1, Span::Days),
    (2, Span::Days),
    (3, Span::Days),
    (7, Span::Days),
    (14, Span::Days),
    (1, Span::Months),
    (2, Span::Months),
    (3, Span::Months),
    (4, Span::Months),
    (6, Span::Months),
    (1, Span::Years),
    (2, Span::Years),
    (5, Span::Years),
    (10, Span::Years),
    (20, Span::Years),
    (50, Span::Years),
    (100, Span::Years),
    (200, Span::Years),
    (500, Span::Years),
    (1_000, Span::Years),
];

/// Marks that are made.
const MOST: usize = MAX_MARKS * 10;

pub(super) struct Dates {
    /// What each place is: a day, a month or a year.
    base: Span,
    first: i64,
    /// How many there are, from the first one to the last one.
    pub count: f64,
    /// That of each point.
    pub at: Vec<f64>,
    pub days: Vec<f64>,
    start: f64,
    format: Format,
    own_step: Option<(i64, Span)>,
    minor: Option<(i64, Span)>,
}
impl Dates {
    /// The points have to be in order.
    pub fn new(g: &Chart) -> Option<Dates> {
        let s = g.dates()?;
        let days: Vec<f64> = s.dates.iter().map(|d| d.unwrap_or(0.)).collect();
        let nearest = days.windows(2).map(|w| w[1].floor() - w[0].floor()).filter(|d| *d > 0.).fold(f64::MAX, f64::min);
        let usual = match nearest {
            n if n == f64::MAX || n < 28. => Span::Days,
            n if n < 365. => Span::Months,
            _ => Span::Years,
        };
        let t = &g.x.time;
        let base = t.base.unwrap_or(usual);
        let start = g.x.min.unwrap_or(*days.first()?);
        let (first, last) = (base.place(start), base.place(g.x.max.unwrap_or(*days.last()?)));
        let step = |n: Option<f64>, u: Option<Span>| n.map(|n| ((n.round() as i64).clamp(1, 1_000_000), u.unwrap_or(Span::Days))).map(|(n, u)| if u < base { (1, base) } else { (n, u) });
        let code = g.x.format.as_deref().filter(|f| !f.eq_ignore_ascii_case("general")).unwrap_or(&s.date_format);
        Some(Dates {
            base,
            first,
            count: (last - first).max(0) as f64 + 1.,
            at: days.iter().map(|d| (base.place(*d) - first) as f64).collect(),
            days,
            start,
            format: Format::parse(code),
            own_step: step(g.x.step, t.step),
            minor: step(g.x.minor_step, t.minor),
        })
    }
    pub fn place(&self, day: f64) -> f64 {
        (self.base.place(day) - self.first) as f64
    }
    fn text(&self, day: f64) -> String {
        self.format.number(day, false).text.trim().to_string()
    }
    /// Some of the texts there may be, to know how much they take.
    pub fn some(&self) -> Vec<String> {
        let every = (self.days.len() / 24).max(1);
        self.days.iter().step_by(every).chain(self.days.last()).map(|d| self.text(*d)).collect()
    }
    /// The step whose texts, that need `room` places, do not run into each other.
    pub fn step(&self, room: f64) -> (i64, Span) {
        let long = |(n, u): (i64, Span)| {
            let days = [1., 30.4, 365.25];
            n as f64 * days[u as usize] / days[self.base as usize]
        };
        // A mark each day for thirty years would only reach the first ones.
        let own = self.own_step.filter(|s| self.count / long(*s) <= MOST as f64);
        own.unwrap_or_else(|| STEPS.into_iter().filter(|s| s.1 >= self.base).find(|s| long(*s) >= room).unwrap_or(STEPS[STEPS.len() - 1]))
    }
    /// The places of the dates at each step, and those dates.
    fn every(&self, (n, u): (i64, Span)) -> Vec<(f64, f64)> {
        let mut v = vec![];
        for k in 0..=MOST as i64 {
            let Some(d) = u.after(self.start, k * n) else { break };
            let at = self.place(d);
            if at >= self.count {
                break;
            }
            v.push((at, d));
        }
        v
    }
    pub fn marks(&self, step: (i64, Span)) -> Vec<(f64, String)> {
        self.every(step).into_iter().map(|(at, d)| (at, self.text(d))).collect()
    }
    pub fn minor(&self) -> Vec<f64> {
        let v = self.minor.map_or(vec![], |s| self.every(s));
        if v.len() > MOST { vec![] } else { v.into_iter().map(|x| x.0).collect() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::chart::{Group, Series};

    /// The marks of a long axis reach its end, also if the file wants one for each day.
    #[test]
    fn marks_reach_the_end() {
        let s = Series { values: vec![Some(1.); 2], dates: vec![Some(36_526.), Some(47_484.)], date_format: "dd/mm/yyyy".into(), ..Default::default() };
        let mut g = Chart { groups: vec![Group { series: vec![s], ..Default::default() }], ..Default::default() };
        (g.x.time.base, g.x.step, g.x.time.step, g.x.minor_step) = (Some(Span::Days), Some(1.), Some(Span::Days), Some(1.));
        let d = Dates::new(&g).unwrap();
        let last = d.marks(d.step(900.)).last().unwrap().0;
        assert!(last > d.count * 0.8, "{last} of {}", d.count);
        assert!(d.minor().is_empty());
        // A step that fits is that of the file.
        g.x.step = Some(100.);
        assert_eq!(Dates::new(&g).unwrap().step(900.), (100, Span::Days));
    }
}
