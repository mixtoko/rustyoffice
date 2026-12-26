//! Where the titles of a chart are written, for who writes over them.
use super::{Area, Ink, D};
use crate::{Color, Face, Fonts};
use ooxml::chart::Chart;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Chart,
    X,
    Y,
    /// The second axis of values.
    Y2,
}
impl Which {
    pub fn text(self, g: &Chart) -> &str {
        match self {
            Which::Chart => g.shown_title(),
            Which::X => g.x.title.as_deref(),
            Which::Y => g.y.title.as_deref(),
            Which::Y2 => g.y2.title.as_deref(),
        }
        .unwrap_or_default()
    }
    /// Without text there is none.
    pub fn set(self, g: &mut Chart, s: &str) {
        let s = Some(s.trim()).filter(|s| !s.is_empty()).map(String::from);
        match self {
            Which::Chart => (g.title, g.title_ref, g.no_title) = (s.clone(), None, s.is_none()),
            Which::X => g.x.title = s,
            Which::Y => g.y.title = s,
            Which::Y2 => g.y2.title = s,
        }
    }
}

/// A title as it is drawn, from the corner of the chart.
#[derive(Clone, Debug)]
pub struct TitleAt {
    pub which: Which,
    pub area: [f32; 4],
    /// Written upwards.
    pub up: bool,
    pub face: Arc<Face>,
    pub size: f32,
    pub color: Color,
}

/// All those a chart of that size shows, where a point measures `unit`.
pub fn titles(g: &Chart, size: (f32, f32), unit: f32, f: &mut Fonts) -> Vec<TitleAt> {
    titles_under(g, size, unit, 0., f)
}
/// The same, with that room at the top, as `draw_under`.
pub fn titles_under(g: &Chart, (w, h): (f32, f32), unit: f32, room: f32, f: &mut Fonts) -> Vec<TitleAt> {
    super::make(g, [0., 0., w, h], unit, room, false, f).titles
}

impl D<'_> {
    /// One more, written there; that of the chart has several lines.
    fn title_at(&mut self, which: Which, a: Area, up: bool, ink: &Ink) {
        if let Some(t) = self.titles.iter_mut().find(|t| t.which == which) {
            let (x, y) = (t.area[0].min(a.x), t.area[1].min(a.y));
            t.area = [x, y, (t.area[0] + t.area[2]).max(a.x + a.w) - x, (t.area[1] + t.area[3]).max(a.y + a.h) - y];
        } else {
            self.titles.push(TitleAt { which, area: [a.x, a.y, a.w, a.h], up, face: ink.face.clone(), size: ink.t, color: ink.color });
        }
    }
    /// A title with its middle at `x` and its letters on `y`.
    pub(super) fn title(&mut self, which: Which, s: &str, x: f32, y: f32, ink: &Ink) {
        let w = self.width(s, ink);
        self.title_at(which, Area { x: x - w / 2., y: y - ink.t, w, h: ink.t * 1.3 }, false, ink);
        self.text(s, x, y, ink, 0.5);
    }
    /// The same going up.
    pub(super) fn title_up(&mut self, which: Which, s: &str, x: f32, y: f32, ink: &Ink) {
        let w = self.width(s, ink);
        self.title_at(which, Area { x: x - ink.t, y: y - w / 2., w: ink.t * 1.3, h: w }, true, ink);
        self.vertical(s, x, y, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::chart::{Axis, Group, Kind, Series, Solid};

    #[test]
    fn each_title_is_where_it_is_drawn() {
        let axis = |t: &str| Axis { title: Some(t.into()), ..Default::default() };
        let s = Series { values: vec![Some(1.), Some(2.)], ..Default::default() };
        let mut g = Chart { title: Some("One\nTwo".into()), x: axis("across"), y: axis("up"), y2: axis("other"), groups: vec![Group { series: vec![s.clone()], ..Default::default() }, Group { kind: Kind::Lines, secondary: true, series: vec![s], ..Default::default() }], ..Default::default() };
        let mut f = Fonts::default();
        let v = titles(&g, (400., 300.), 1., &mut f);
        let at = |v: &[TitleAt], w: Which| v.iter().find(|t| t.which == w).unwrap_or_else(|| panic!("{w:?}")).area;
        assert_eq!(v.len(), 4);
        let (t, x, y, y2) = (at(&v, Which::Chart), at(&v, Which::X), at(&v, Which::Y), at(&v, Which::Y2));
        assert!(t[1] < 20. && t[3] > 30. && x[1] > 270. && y[0] < 20. && y2[0] > 370., "{v:?}");
        assert!(v.iter().all(|t| t.up == matches!(t.which, Which::Y | Which::Y2)), "{v:?}");
        // With volume too.
        g.groups.truncate(1);
        g.groups[0].solid = Some(Solid::default());
        let v = titles(&g, (400., 300.), 1., &mut f);
        assert!(v.len() == 3 && at(&v, Which::Y)[0] < 20. && at(&v, Which::X)[1] > 270., "{v:?}");
        // What is written in one, and what is taken away.
        for w in [Which::Chart, Which::X, Which::Y, Which::Y2] {
            w.set(&mut g, " new ");
            assert_eq!(w.text(&g), "new");
            w.set(&mut g, "  ");
            assert_eq!(w.text(&g), "");
        }
        assert!(titles(&g, (400., 300.), 1., &mut f).is_empty());
    }
}
