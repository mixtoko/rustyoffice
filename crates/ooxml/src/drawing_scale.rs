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

/// Where the length goes in what is written on its line.
pub const LENGTH: char = '\u{2063}';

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

/// The letters of the length of a dimension line, as an ODF has them. A shape carries them in its `figures`
/// attribute, `size how rrggbb background font`: small letters in the colour of the line if it has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeasureLetters {
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub struck: bool,
    pub capitals: bool,
    pub outline: bool,
    pub shadow: bool,
    /// Black if it does not say it.
    pub color: Option<u32>,
    pub background: Option<u32>,
    pub font: String,
}
impl MeasureLetters {
    /// Those of a dimension line that says nothing of them.
    pub const SIZE: f32 = 10.;
    pub const FONT: &str = "Carlito";
    pub fn usual(color: u32) -> MeasureLetters {
        MeasureLetters { size: MeasureLetters::SIZE, color: Some(color), font: MeasureLetters::FONT.into(), ..Default::default() }
    }
    pub fn read(s: &str) -> Option<MeasureLetters> {
        let mut v = s.splitn(5, ' ');
        let size = v.next()?.parse::<f32>().ok().filter(|s| (1. ..=4000.).contains(s))?;
        let how = v.next()?;
        let mut color = || v.next().map(|c| u32::from_str_radix(c, 16).ok().filter(|c| *c <= 0xffffff));
        let (color, background) = (color()?, color()?);
        let font = v.next().filter(|f| f.len() <= 120 && !f.contains(char::is_control)).unwrap_or("").to_string();
        let has = |c| how.contains(c);
        Some(MeasureLetters { size, bold: has('b'), italic: has('i'), underlined: has('u'), struck: has('s'), capitals: has('c'), outline: has('o'), shadow: has('h'), color, background, font })
    }
    pub fn written(&self) -> String {
        let how: String = [(self.bold, 'b'), (self.italic, 'i'), (self.underlined, 'u'), (self.struck, 's'), (self.capitals, 'c'), (self.outline, 'o'), (self.shadow, 'h')].iter().filter(|h| h.0).map(|h| h.1).collect();
        let color = |c: Option<u32>| c.map_or("-".into(), |c| format!("{c:06x}"));
        format!("{} {} {} {} {}", self.size, if how.is_empty() { "-" } else { &how }, color(self.color), color(self.background), self.font)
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
        // Its letters.
        for l in [MeasureLetters::usual(0xcc0000), MeasureLetters { size: 18.5, bold: true, capitals: true, background: Some(0xffff66), font: "Noto Sans CJK SC".into(), ..Default::default() }] {
            assert_eq!(MeasureLetters::read(&l.written()), Some(l));
        }
        for bad in ["", "18", "NaN - - - A", "0 - - - A", "9999 b - - A", "18 b"] {
            assert_eq!(MeasureLetters::read(bad), None, "{bad}");
        }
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
