//! Columns, bars, lines and areas with volume: how they are seen and what they look like.
use super::*;
use std::fmt::Write;

/// The body of a column.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Body {
    #[default]
    Box,
    Cylinder,
    Cone,
    /// It would end in its tip at the greatest value of all.
    ConeToMax,
    Pyramid,
    PyramidToMax,
}
impl Body {
    pub const ALL: [(Body, &'static str); 6] = [
        (Body::Box, "box"),
        (Body::Cylinder, "cylinder"),
        (Body::Cone, "cone"),
        (Body::ConeToMax, "coneToMax"),
        (Body::Pyramid, "pyramid"),
        (Body::PyramidToMax, "pyramidToMax"),
    ];
    pub fn name(self) -> &'static str {
        Body::ALL.iter().find(|b| b.0 == self).map_or("box", |b| b.1)
    }
    pub fn named(s: &str) -> Option<Body> {
        Body::ALL.iter().find(|b| b.1 == s).map(|b| b.0)
    }
}

/// A chart with volume. From where it is seen is in its group: `tilt` and `angle`.
#[derive(Debug, Clone, PartialEq)]
pub struct Solid {
    pub body: Body,
    /// Space between the rows, as a percentage of what each of them takes.
    pub gap_depth: u32,
    /// Each series in its own row, one behind another.
    pub deep: bool,
    /// The front is not turned: only what is behind moves.
    pub square: bool,
    /// Twice the degrees that are seen.
    pub perspective: u32,
    /// Height and depth, as percentages of the width; without a height, whatever there is room for.
    pub height: Option<u32>,
    pub depth: u32,
    /// The walls and the floor.
    pub wall: Look,
    pub floor: Look,
}
impl Default for Solid {
    fn default() -> Self {
        Solid { body: Body::Box, gap_depth: 150, deep: false, square: true, perspective: 30, height: None, depth: 100, wall: Look::default(), floor: Look::default() }
    }
}
impl Solid {
    /// The kinds that have volume, besides pies and surfaces.
    pub fn fits(k: Kind) -> bool {
        matches!(k, Kind::Bars { .. } | Kind::Lines | Kind::Area)
    }
    /// How a new one is seen: its tilt and its turn.
    pub const SEEN: (f32, f32) = (15., 20.);
    /// Of a group of a file; `c` is the whole chart.
    pub(super) fn read(c: &Node, h: &Node, theme: &Theme) -> Solid {
        let v = c.child("view3D");
        let n = |k: &str, from: f64, to: f64| v.and_then(|v| num(v, k)).filter(|n| n.is_finite()).map(|n| n.clamp(from, to) as u32);
        let wall = |k: &str| c.child(k).map(|w| look(w.child("spPr"), theme));
        Solid {
            body: val(h, "shape").and_then(Body::named).unwrap_or_default(),
            gap_depth: num(h, "gapDepth").unwrap_or(150.).clamp(0., 500.) as u32,
            deep: !matches!(val(h, "grouping"), Some("clustered" | "stacked" | "percentStacked")) && (h.is("line3DChart") || val(h, "grouping") == Some("standard")),
            square: v.is_none_or(|v| on(v, "rAngAx")),
            perspective: n("perspective", 0., 240.).unwrap_or(30),
            height: n("hPercent", 5., 500.),
            depth: n("depthPercent", 20., 2000.).unwrap_or(100),
            wall: wall("backWall").or_else(|| wall("sideWall")).unwrap_or_default(),
            floor: wall("floor").unwrap_or_default(),
        }
    }
    /// The tilt and the turn that the file says.
    pub(super) fn seen(c: &Node) -> (f32, f32) {
        let n = |k: &str, usual: f32| c.child("view3D").and_then(|v| num(v, k)).filter(|n| n.is_finite()).map_or(usual, |n| n as f32);
        (n("rotX", Solid::SEEN.0).clamp(-90., 90.), n("rotY", Solid::SEEN.1).rem_euclid(360.))
    }
    pub(super) fn view(&self, q: &Group) -> String {
        let mut o = format!("<c:view3D><c:rotX val=\"{}\"/>", q.tilt.unwrap_or(Solid::SEEN.0).round() as i32);
        let _ = self.height.map(|h| write!(o, "<c:hPercent val=\"{h}\"/>"));
        let _ = write!(o, "<c:rotY val=\"{}\"/><c:depthPercent val=\"{}\"/><c:rAngAx val=\"{}\"/>", q.angle.rem_euclid(360.).round() as u32 % 360, self.depth, self.square as u8);
        if !self.square || self.perspective != 30 {
            let _ = write!(o, "<c:perspective val=\"{}\"/>", self.perspective);
        }
        o + "</c:view3D>"
    }
    /// The floor and the walls, if they say something.
    pub(super) fn walls(&self) -> String {
        let one = |k: &str, l: &Look| if *l == Look::default() { String::new() } else { format!("<c:{k}><c:thickness val=\"0\"/>{}</c:{k}>", write::look(l)) };
        one("floor", &self.floor) + &one("sideWall", &self.wall) + &one("backWall", &self.wall)
    }
    /// What a group has after its gap.
    pub(super) fn part(&self, q: &Group) -> String {
        let mut o = if self.gap_depth != 150 || self.deep { format!("<c:gapDepth val=\"{}\"/>", self.gap_depth) } else { String::new() };
        if matches!(q.kind, Kind::Bars { .. }) {
            let _ = write!(o, "<c:shape val=\"{}\"/>", self.body.name());
        }
        o
    }
}
impl Chart {
    /// Whether it is drawn with volume, or may be.
    pub fn is_solid(&self) -> bool {
        self.groups.iter().any(|q| q.solid.is_some() || q.is_cake())
    }
    pub fn can_be_solid(&self) -> bool {
        let first = self.groups.first().map(|q| q.kind);
        self.modern.is_none() && self.table.is_none() && first.is_some_and(|k| self.groups.iter().all(|q| q.kind == k && !q.secondary && q.split.is_none()) && (Solid::fits(k) || k == Kind::Circular { stub: false }))
    }
    /// Gives it volume, or takes it away. What it already had stays.
    pub fn set_solid(&mut self, on: bool) {
        if on == self.is_solid() || on && !self.can_be_solid() {
            return;
        }
        for q in &mut self.groups {
            if q.kind.is_round() {
                // A cake turns as a whole, as the first slice of a pie does.
                q.tilt = on.then_some(30.);
                q.counterclockwise &= !on;
                continue;
            }
            q.solid = on.then(|| Solid { deep: q.kind == Kind::Lines || q.kind == Kind::Area && q.grouping == Grouping::No, ..Default::default() });
            (q.tilt, q.angle) = if on { (Some(Solid::SEEN.0), Solid::SEEN.1) } else { (None, 0.) };
            if !on {
                q.series.iter_mut().for_each(|s| s.body = None);
            }
        }
    }
}
