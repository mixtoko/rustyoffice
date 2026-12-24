//! The scale of a drawing (1:100, for example) and the unit its dimension lines are read in.
//! PPTX keeps it in our extension of `p:presentation` (`1:100 m`) and ODG in its settings.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    Mm,
    #[default]
    Cm,
    M,
    Km,
    Inch,
    Foot,
}
impl Unit {
    pub const ALL: [Unit; 6] = [Unit::Mm, Unit::Cm, Unit::M, Unit::Km, Unit::Inch, Unit::Foot];
    pub fn name(self) -> &'static str {
        ["mm", "cm", "m", "km", "in", "ft"][self as usize]
    }
    /// Also with the name that the ODF standard gives to the inch: LibreOffice writes `in`, and only understands that one.
    pub fn read(s: &str) -> Option<Unit> {
        let s = if s == "inch" { "in" } else { s };
        Unit::ALL.into_iter().find(|u| u.name() == s)
    }
    /// Points in one.
    fn points(self) -> f64 {
        72. / 25.4 * [1., 10., 1000., 1e6, 25.4, 304.8][self as usize]
    }
}

/// `paper` on the page is `real` of what is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    pub paper: u32,
    pub real: u32,
    pub unit: Unit,
}
impl Default for Scale {
    fn default() -> Scale {
        Scale { paper: 1, real: 1, unit: Unit::Cm }
    }
}
impl Scale {
    pub const MAX: u32 = 1_000_000;
    pub fn new(paper: u32, real: u32, unit: Unit) -> Option<Scale> {
        let ok = 1..=Scale::MAX;
        (ok.contains(&paper) && ok.contains(&real)).then_some(Scale { paper, real, unit })
    }
    pub fn read(s: &str) -> Option<Scale> {
        let (r, u) = s.split_once(' ').unwrap_or((s, "cm"));
        let (a, b) = r.split_once(':')?;
        Scale::new(a.trim().parse().ok()?, b.trim().parse().ok()?, Unit::read(u.trim())?)
    }
    pub fn written(self) -> String {
        format!("{}:{} {}", self.paper, self.real, self.unit.name())
    }
    /// What a length on the page stands for, in the unit.
    pub fn value(self, points: f32) -> f64 {
        points as f64 / self.unit.points() * self.real as f64 / self.paper as f64
    }
    /// The length on the page of what measures `value` in the unit.
    pub fn on_paper(self, value: f64) -> f32 {
        (value * self.unit.points() * self.paper as f64 / self.real as f64) as f32
    }
    /// The figures of a length, without zeros at the end of its decimals, as LibreOffice.
    pub fn figures(self, points: f32, look: &MeasureLook) -> String {
        let d = look.decimals.min(MeasureLook::MOST_DECIMALS);
        let p = 10f64.powi(i32::from(d));
        // The half goes up, also one that is a little less for having been in other units.
        let v = format!("{:.*}", d as usize, (self.of(look).value(points) * p * (1. + 1e-6) + 0.5).floor() / p);
        if v.contains('.') { v.trim_end_matches('0').trim_end_matches('.').to_string() } else { v }
    }
    /// The same as it is read, with a comma but in English.
    pub fn label(self, points: f32, look: &MeasureLook) -> String {
        let s = self.of(look);
        let mut v = self.figures(points, look);
        if look.show_unit {
            v = format!("{v} {}", s.unit.name());
        }
        if super::text_language().starts_with("en") { v } else { v.replace('.', ",") }
    }
}

impl Scale {
    /// The scale in the unit of a dimension line.
    pub fn of(self, look: &MeasureLook) -> Scale {
        Scale { unit: look.unit.unwrap_or(self.unit), ..self }
    }
}

/// How a dimension line says its length. A shape carries it in its `measure` attribute: `1` for
/// the usual one, or `decimals unit shown place distance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureLook {
    pub decimals: u8,
    /// That of the drawing if there is none.
    pub unit: Option<Unit>,
    pub show_unit: bool,
    pub place: MeasurePlace,
    /// How far the line is from the points it measures, in points: to the left of the way from
    /// the first to the second.
    pub distance: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeasurePlace {
    #[default]
    Above,
    /// On the line, which is broken for it.
    Middle,
    Below,
}
impl MeasurePlace {
    pub const ALL: [MeasurePlace; 3] = [MeasurePlace::Above, MeasurePlace::Middle, MeasurePlace::Below];
}
impl Default for MeasureLook {
    fn default() -> Self {
        MeasureLook { decimals: 2, unit: None, show_unit: true, place: MeasurePlace::Above, distance: 0. }
    }
}
impl MeasureLook {
    pub const MOST_DECIMALS: u8 = 6;
    /// The farthest a line can be from what it measures.
    pub const FARTHEST: f32 = 2000.;
    pub fn read(s: &str) -> MeasureLook {
        let mut look = MeasureLook::default();
        let v: Vec<&str> = s.split_whitespace().take(5).collect();
        let [decimals, unit, shown, place, distance] = v[..] else { return look };
        look.decimals = decimals.parse().unwrap_or(2).min(MeasureLook::MOST_DECIMALS);
        look.unit = Unit::read(unit);
        look.show_unit = shown != "0";
        look.place = place.parse::<usize>().ok().and_then(|k| MeasurePlace::ALL.get(k).copied()).unwrap_or_default();
        look.distance = distance.parse::<f32>().ok().filter(|d| d.is_finite()).unwrap_or(0.).clamp(-MeasureLook::FARTHEST, MeasureLook::FARTHEST);
        look
    }
    pub fn written(&self) -> String {
        if *self == MeasureLook::default() {
            return "1".into();
        }
        format!("{} {} {} {} {}", self.decimals, self.unit.map_or("-", Unit::name), self.show_unit as u8, self.place as u8, (self.distance * 1000.).round() / 1000.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scales_are_read_and_written() {
        let s = Scale::new(1, 100, Unit::M).unwrap();
        assert_eq!((s.written().as_str(), Scale::read("1:100 m")), ("1:100 m", Some(s)));
        assert!((s.value(72. / 2.54 * 5.) - 5.).abs() < 1e-4);
        assert!((s.on_paper(5.) - 72. / 2.54 * 5.).abs() < 1e-3);
        assert!((Scale::read("1:12 ft").unwrap().value(72.) - 1.).abs() < 1e-6);
        for bad in ["", "1", "0:1 m", "1:0 m", "1:2 yd", "9999999999:1 m", "-1:2 cm"] {
            assert_eq!(Scale::read(bad), None, "{bad}");
        }
        assert_eq!(Unit::read("inch"), Some(Unit::Inch));
        // How a dimension line says it.
        let l = MeasureLook { decimals: 0, unit: Some(Unit::Mm), show_unit: false, place: MeasurePlace::Below, distance: -28.35 };
        assert_eq!((MeasureLook::read(&l.written()), l.written().as_str()), (l, "0 mm 0 2 -28.35"));
        assert_eq!((MeasureLook::default().written().as_str(), MeasureLook::read("1")), ("1", MeasureLook::default()));
        assert_eq!(MeasureLook::read("99 yd x 9 NaN"), MeasureLook { decimals: 6, ..Default::default() });
        assert_eq!(MeasureLook::read("2 - 1 0 1e30").distance, MeasureLook::FARTHEST);
        assert_eq!(Scale::default().label(72., &l), "25");
        // Ten and a half centimetres.
        let cm = |d: u8, points: f32| Scale::default().figures(points, &MeasureLook { decimals: d, ..MeasureLook::default() });
        let v = [2, 0, 1, 3].map(|d| cm(d, 297.638));
        assert_eq!(v, ["10.5", "11", "10.5", "10.5"]);
        assert_eq!([cm(2, 283.465), cm(0, 283.465), cm(2, 0.)], ["10", "10", "0"]);
    }
}
