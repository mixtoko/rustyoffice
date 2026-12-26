//! Colours of the theme as they are picked: a `Color` whose top byte says which one of the theme it
//! is and how much lighter or darker, over the colour as it is seen. A file written with one says it
//! by its name, so that it changes with the theme. What is read from a file has that byte at 0.
use super::{tint, to_hsl, Color, Theme, COLOR_NAMES};
use crate::xml::Node;

/// How much lighter (or darker, below 0) a colour of the theme can be, in percent.
const TONES: [i8; 20] = [0, 5, 10, 15, 25, 35, 40, 50, 60, 75, 80, 90, -5, -10, -15, -25, -35, -50, -75, -90];
/// The columns of the picker, by their place in `Theme::colors`: Office starts with the background.
pub const COLUMNS: [usize; 10] = [1, 0, 3, 2, 4, 5, 6, 7, 8, 9];

/// The colour itself, without what it is of the theme.
pub fn plain(c: Color) -> Color {
    c & 0xFF_FFFF
}
/// Its place in `Theme::colors` and how much lighter or darker it is, if it was picked from the theme.
pub fn of_theme(c: Color) -> Option<(usize, i8)> {
    let k = (c >> 24).checked_sub(1)? as usize;
    (k / TONES.len() < COLOR_NAMES.len()).then(|| (k / TONES.len(), TONES[k % TONES.len()]))
}

/// The top byte of colour `slot` in one of the `TONES`.
fn mark(slot: usize, tone: i8) -> Color {
    let k = TONES.iter().position(|t| *t == tone).unwrap_or(0);
    ((1 + slot * TONES.len() + k) as u32) << 24
}

impl Theme {
    /// Colour `slot` of the theme, `tone` percent lighter or darker (one of `TONES`).
    pub fn picked(&self, slot: usize, tone: i8) -> Color {
        let slot = slot.min(COLOR_NAMES.len() - 1);
        mark(slot, tone) | tint(self.colors[slot], tone as f64 / 100.)
    }
    /// What the picker offers: each colour of `COLUMNS` and its five tones, those of Office, which
    /// depend on how light it is.
    pub fn swatches(&self) -> [[Color; 6]; 10] {
        COLUMNS.map(|slot| {
            let l = to_hsl(self.colors[slot]).2;
            let tones = match l {
                l if l <= 0. => [50, 35, 25, 15, 5],
                l if l < 0.2 => [90, 75, 50, 25, 10],
                l if l <= 0.8 => [80, 60, 40, -25, -50],
                l if l < 1. => [-10, -25, -50, -75, -90],
                _ => [-5, -15, -25, -35, -50],
            };
            let mut v = [self.picked(slot, 0); 6];
            v[1..].iter_mut().zip(tones).for_each(|(c, t)| *c = self.picked(slot, t));
            v
        })
    }
    /// The same colour in this theme, if it is one of the theme.
    pub fn again(&self, c: Color) -> Color {
        of_theme(c).map_or(c, |(slot, tone)| self.picked(slot, tone))
    }
}

/// The element of a colour in DrawingML, with `more` (its `alpha`) inside. `pre` is the prefix,
/// with its colon.
pub fn dml(pre: &str, c: Color, more: &str) -> String {
    const NAMES: [&str; 4] = ["tx1", "bg1", "tx2", "bg2"];
    let Some((slot, tone)) = of_theme(c) else {
        let c = plain(c);
        return if more.is_empty() { format!("<{pre}srgbClr val=\"{c:06X}\"/>") } else { format!("<{pre}srgbClr val=\"{c:06X}\">{more}</{pre}srgbClr>") };
    };
    let n = NAMES.get(slot).unwrap_or(&COLOR_NAMES[slot]);
    let mut o = String::new();
    if tone != 0 {
        o = format!("<{pre}lumMod val=\"{}\"/>", (100 - tone.unsigned_abs() as u32) * 1000);
    }
    if tone > 0 {
        o += &format!("<{pre}lumOff val=\"{}\"/>", tone as u32 * 1000);
    }
    o += more;
    if o.is_empty() { format!("<{pre}schemeClr val=\"{n}\"/>") } else { format!("<{pre}schemeClr val=\"{n}\">{o}</{pre}schemeClr>") }
}
/// The attributes of a colour in a workbook.
pub fn sml(c: Color) -> Vec<(&'static str, String)> {
    let Some((slot, tone)) = of_theme(c) else { return vec![("rgb", format!("FF{:06X}", plain(c)))] };
    // The light ones go first there.
    let mut v = vec![("theme", if slot < 4 { slot ^ 1 } else { slot }.to_string())];
    if tone != 0 {
        // As Excel keeps it, so that it knows its own tones.
        v.push(("tint", ((tone as f64 / 100. * 32_767.).trunc() / 32_767.).to_string()));
    }
    v
}
/// The same as text, with a space before each.
pub fn sml_text(c: Color) -> String {
    sml(c).iter().map(|(k, v)| format!(" {k}=\"{v}\"")).collect()
}
/// What the colour is of the theme in WordprocessingML: the name, the tint and the shade.
pub fn wml(c: Color) -> Option<(&'static str, Option<String>, Option<String>)> {
    const NAMES: [&str; 4] = ["text1", "background1", "text2", "background2"];
    let (slot, tone) = of_theme(c)?;
    let n = match slot {
        10 => "hyperlink",
        11 => "followedHyperlink",
        _ => NAMES.get(slot).copied().unwrap_or(COLOR_NAMES[slot]),
    };
    let k = format!("{:02X}", ((100 - tone.unsigned_abs() as i32) as f64 * 255. / 100.).round() as u8);
    Some((n, (tone > 0).then(|| k.clone()), (tone < 0).then_some(k)))
}
/// What an element of WordprocessingML takes from the theme with these attributes, if it is in one
/// of the tones that are offered: the top byte, to put over the colour as it is seen.
pub fn from_wml(name: &str, lighter: Option<&str>, darker: Option<&str>) -> Option<Color> {
    let byte = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| 100 - (v as f64 / 2.55).round() as i8);
    let tone = match (lighter, darker) {
        (Some(l), _) => byte(l)?,
        (_, Some(d)) => -byte(d)?,
        _ => 0,
    };
    let slot = (0..COLOR_NAMES.len()).find(|s| wml(mark(*s, 0)).is_some_and(|w| w.0 == name) || COLOR_NAMES[*s] == name && *s > 3)?;
    TONES.contains(&tone).then(|| mark(slot, tone))
}
/// The same with the colour inside an element of DrawingML.
pub fn from_dml(n: &Node) -> Option<Color> {
    let c = n.child("schemeClr")?;
    let val = c.attr("val")?;
    let slot = ["tx1", "bg1", "tx2", "bg2"].iter().position(|x| *x == val).or_else(|| (4..COLOR_NAMES.len()).find(|k| COLOR_NAMES[*k] == val))?;
    let (mut keeps, mut adds) = (100_000i32, 0i32);
    for x in &c.children {
        match &*x.name {
            "lumMod" => keeps = x.num("val")?,
            "lumOff" => adds = x.num("val")?,
            "alpha" => {}
            _ => return None,
        }
    }
    known(slot, if adds == 0 { keeps.saturating_sub(100_000) } else if keeps.saturating_add(adds) == 100_000 { adds } else { return None } as f64 / 1000.)
}
/// The same with an element of a workbook.
pub fn from_sml(n: &Node) -> Option<Color> {
    let i: usize = n.num("theme")?;
    known(if i < 4 { i ^ 1 } else { i }, n.num::<f64>("tint").unwrap_or(0.) * 100.)
}
/// The top byte of a colour with the nearest of the tones, if it is one of them.
pub fn known(slot: usize, tone: f64) -> Option<Color> {
    let k = TONES.iter().position(|t| (*t as f64 - tone).abs() < 0.02)?;
    (slot < COLOR_NAMES.len()).then(|| mark(slot, TONES[k]))
}
/// A colour of the theme with the `themeTint` or the `themeShade` of WordprocessingML.
pub fn vary(c: Color, lighter: Option<&str>, darker: Option<&str>) -> Color {
    let k = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v as f64 / 255.);
    match (lighter.and_then(k), darker.and_then(k)) {
        (Some(k), _) => tint(c, 1. - k),
        (_, Some(k)) => tint(c, k - 1.),
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: [Color; 12] = [0xF0F0F0, 0x101820, 0xFFFFFF, 0x1F3864, 0xFFC000, 0x44546A, 0xE7E6E6, 0x00FF00, 0x7F7F7F, 0x800000, 0x0563C1, 0x954F72];

    #[test]
    fn numbers_that_do_not_fit() {
        for (a, b) in [(i32::MIN, 0), (i32::MAX, 1), (i32::MIN, -1), (100_000, i32::MAX)] {
            let n = Node::read(format!("<a><schemeClr val=\"accent1\"><lumMod val=\"{a}\"/><lumOff val=\"{b}\"/></schemeClr></a>").as_bytes()).unwrap();
            assert_eq!(from_dml(&n), None);
        }
    }
    /// Each format says the same colour, as its reader sees it.
    #[test]
    fn what_is_written_is_what_was_seen() {
        for t in [Theme::default(), Theme { colors: DARK, ..Theme::default() }] {
            let close = |a: Color, b: Color| [16, 8, 0].iter().all(|d| (a >> d & 255).abs_diff(b >> d & 255) <= 1);
            for slot in 0..12 {
                for tone in TONES {
                    let c = t.picked(slot, tone);
                    assert_eq!(of_theme(c), Some((slot, tone)));
                    let x = Node::read(format!("<a:solidFill>{}</a:solidFill>", dml("a:", c, "")).as_bytes()).unwrap();
                    assert!(close(t.color_dml(&x).unwrap(), plain(c)), "{slot} {tone}: {:06X} {c:08X}", t.color_dml(&x).unwrap());
                    assert_eq!(from_dml(&x).map(|m| m | plain(c)), Some(c), "{slot} {tone}");
                    let (n, a, b) = wml(c).unwrap();
                    assert_eq!(from_wml(n, a.as_deref(), b.as_deref()).map(|m| m | plain(c)), Some(c));
                    assert!(close(vary(t.by_name(n).unwrap(), a.as_deref(), b.as_deref()), plain(c)), "{slot} {tone} {n}");
                    let v = sml(c);
                    assert_eq!(from_sml(&Node::read(format!("<color{}/>", sml_text(c)).as_bytes()).unwrap()).map(|m| m | plain(c)), Some(c), "{slot} {tone}");
                    let k = v.get(1).map_or(0., |x| x.1.parse().unwrap());
                    assert!(close(t.by_index(v[0].1.parse().unwrap(), k).unwrap(), plain(c)), "{slot} {tone} {v:?}");
                }
            }
        }
    }
    /// The names, the numbers and the colours that Office writes.
    #[test]
    fn as_office_says_them() {
        let t = Theme::default();
        let c = t.picked(4, 80);
        assert_eq!(dml("a:", c, "<a:alpha val=\"5\"/>"), "<a:schemeClr val=\"accent1\"><a:lumMod val=\"20000\"/><a:lumOff val=\"80000\"/><a:alpha val=\"5\"/></a:schemeClr>");
        assert_eq!((sml_text(c), wml(c)), (" theme=\"4\" tint=\"0.7999816888943144\"".into(), Some(("accent1", Some("33".into()), None))));
        assert_eq!((plain(c), sml_text(t.picked(1, -35)), wml(t.picked(0, 50)).unwrap().1.unwrap()), (0xDAE3F3, " theme=\"0\" tint=\"-0.3499862666707358\"".into(), "80".into()));
        assert_eq!((dml("a:", t.picked(3, 0), ""), dml("", t.picked(5, -25), "")), ("<a:schemeClr val=\"bg2\"/>".into(), "<schemeClr val=\"accent2\"><lumMod val=\"75000\"/></schemeClr>".into()));
        assert_eq!((dml("a:", 0x12AB, ""), sml_text(0x12AB), wml(0x12AB), of_theme(0xFF00_0000)), ("<a:srgbClr val=\"0012AB\"/>".into(), " rgb=\"FF0012AB\"".into(), None, None));
        // What Word writes beside them: 8496B0, that rounds in another place, and ADB9CA.
        assert_eq!((vary(0x44546A, Some("99"), None), vary(0x44546A, Some("66"), None)), (0x8497B0, 0xADB9CA));
    }
    #[test]
    fn the_tones_offered_depend_on_the_light() {
        let v = Theme::default().swatches();
        let tones = |k: usize| v[k].map(|c| of_theme(c).unwrap().1);
        assert_eq!((tones(0), tones(1), tones(2)), ([0, -5, -15, -25, -35, -50], [0, 50, 35, 25, 15, 5], [0, -10, -25, -50, -75, -90]));
        assert_eq!((tones(3), v[0].map(plain)), ([0, 80, 60, 40, -25, -50], [0xFFFFFF, 0xF2F2F2, 0xD9D9D9, 0xBFBFBF, 0xA6A6A6, 0x808080]));
        let other = Theme { colors: DARK, ..Theme::default() };
        assert_eq!(other.again(v[4][0]), other.picked(4, 0));
        assert_eq!(other.again(0x123456), 0x123456);
    }
}
