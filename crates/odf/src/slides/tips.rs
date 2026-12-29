//! How big the arrowheads of ODF are: as many centimetres as it says, and not one of the three sizes of
//! OOXML. It goes along with the shape while its line and its heads stay the same.
use super::dom::El;
use super::extras::{DASHES, TIPS};
use super::model::*;
use super::write_odp::{cm, head_name};
use super::read_odp::{dash_of, length};

#[derive(Default)]
pub(super) struct HeadSaid<'a> {
    pub name: Option<&'a str>,
    pub width: Option<&'a str>,
    pub center: Option<&'a str>,
}
/// What some styles say of a line, looked for in one go: there are many attributes, and a deck has
/// thousands of shapes.
#[derive(Default)]
pub(super) struct LineSaid<'a> {
    pub stroke: Option<&'a str>,
    pub opacity: Option<&'a str>,
    pub color: Option<&'a str>,
    pub width: Option<&'a str>,
    pub dash: Option<&'a str>,
    pub cap: Option<&'a str>,
    pub join: Option<&'a str>,
    /// At the start and at the end.
    pub heads: [HeadSaid<'a>; 2],
}
impl<'a> LineSaid<'a> {
    /// The nearest style goes first.
    pub fn of(styles: &[&'a El]) -> LineSaid<'a> {
        let mut o = LineSaid::default();
        for p in styles.iter().flat_map(|e| e.elems().filter(|p| matches!(&*p.n, "style:graphic-properties" | "loext:graphic-properties"))) {
            for (n, v) in &p.a {
                let [start, end] = &mut o.heads;
                let to = match &**n {
                    "draw:stroke" => &mut o.stroke,
                    "svg:stroke-opacity" => &mut o.opacity,
                    "svg:stroke-color" => &mut o.color,
                    "svg:stroke-width" => &mut o.width,
                    "draw:stroke-dash" => &mut o.dash,
                    "svg:stroke-linecap" => &mut o.cap,
                    "draw:stroke-linejoin" => &mut o.join,
                    "draw:marker-start" => &mut start.name,
                    "draw:marker-start-width" => &mut start.width,
                    "draw:marker-start-center" => &mut start.center,
                    "draw:marker-end" => &mut end.name,
                    "draw:marker-end-width" => &mut end.width,
                    "draw:marker-end-center" => &mut end.center,
                    _ => continue,
                };
                to.get_or_insert(v);
            }
        }
        o
    }
}
/// `width of the line;head;head`, each head as `size in OOXML, width, length, centred`, or nothing if
/// they are as they would be. `marker` finds the drawing of a head by its name.
pub(super) fn from_odf<'a>(said: &LineSaid<'a>, marker: impl Fn(&str) -> Option<&'a El>, l: &Line) -> Option<String> {
    let mut o = l.width.to_string();
    let mut any = false;
    for (said, head, size) in [(&said.heads[0], l.begin, l.heads[0][0]), (&said.heads[1], l.end, l.heads[1][0])] {
        o.push(';');
        let Some(head) = head else { continue };
        let name = said.name?;
        let usual = l.width.max(MIN_HEADED) * TIMES[(size + 1).clamp(0, 2) as usize];
        let width = said.width.and_then(length).filter(|w| (1..=25_400_000).contains(w)).unwrap_or(usual);
        let mut view = marker(name).and_then(|m| m.attr("svg:viewBox")).unwrap_or("").split_whitespace().skip(2).map(|v| v.parse::<f64>());
        let times = match (view.next(), view.next()) {
            (Some(Ok(w)), Some(Ok(h))) if w > 0. && h > 0. => (h / w).clamp(0.05, 20.),
            _ => 1.5,
        };
        let centered = said.center == Some("true");
        let round = matches!(head, ArrowHead::Oval | ArrowHead::Diamond);
        any |= (width - usual).abs() * 20 > usual || (times - 1.).abs() > 0.05 || centered != round;
        o += &format!("{size} {width} {} {}", (width as f64 * times).round(), centered as u8);
    }
    any.then_some(o)
}
/// Puts it among the attributes of the shape.
/// `used` are the heads that have to be defined, and whether as LibreOffice has them.
pub(super) fn to_odf(s: &mut String, f: &Shape, used: &mut Vec<(ArrowHead, bool)>) {
    let (Some(v), Some(l)) = (super::extras::get(&f.extras, TIPS), &f.line) else { return };
    let mut parts = v.split(';');
    if parts.next().and_then(|w| w.parse::<Emu>().ok()).is_none_or(|w| (w - l.width).abs() > 200) {
        return;
    }
    for ((k, head, size), v) in [("start", l.begin, l.heads[0][0]), ("end", l.end, l.heads[1][0])].into_iter().zip(parts) {
        let v: Vec<Emu> = v.split(' ').filter_map(|v| v.parse().ok()).collect();
        if let ([c, w, len, centered], Some(head)) = (&v[..], head) {
            if *c == size as Emu && (1..=25_400_000).contains(w) {
                super::letters::put(s, &format!("draw:marker-{k}-width"), &cm(*w));
                super::letters::put(s, &format!("draw:marker-{k}-center"), if *centered == 1 { "true" } else { "false" });
                // Longer than wide: with the drawing of LibreOffice.
                if *len > *w + *w / 5 {
                    if !used.contains(&(head, true)) {
                        used.push((head, true));
                    }
                    super::letters::put(s, &format!("draw:marker-{k}"), head_name(head, true));
                }
            }
        }
    }
}

const DASH: [&str; 6] = ["draw:style", "draw:dots1", "draw:dots1-length", "draw:dots2", "draw:dots2-length", "draw:distance"];
fn dash_def(v: &str) -> Option<String> {
    let v: Vec<&str> = v.split(';').collect();
    if v.len() != DASH.len() || v.iter().any(|v| v.len() > 20 || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.%".contains(&b))) {
        return None;
    }
    Some(DASH.iter().zip(v).filter(|x| !x.1.is_empty()).map(|(k, v)| format!(" {k}=\"{v}\"")).collect())
}
/// The dashes of a `draw:stroke-dash`, if what is written of `kind` is not the same.
pub(super) fn dashes_from_odf(e: &El, kind: DashStyle) -> Option<String> {
    let v = DASH.map(|k| e.attr(k).unwrap_or("").trim()).join(";");
    let def = dash_def(&v)?;
    let same = |k: &&str| super::write_odp::dash_def(kind).contains(&format!(" {k}=\"{}\"", e.attr(k).unwrap_or("")));
    (!def.is_empty() && !DASH.iter().filter(|k| e.attr(k).is_some()).all(|k| same(&k))).then_some(v)
}
/// Puts them among the attributes of the shape while its line has the dashes that they gave. `used` are those to define.
pub(super) fn dashes_to_odf(s: &mut String, f: &Shape, used: &mut Vec<String>) {
    let (Some(v), Some(l)) = (super::extras::get(&f.extras, DASHES), &f.line) else { return };
    let Some(def) = dash_def(v) else { return };
    let said: Vec<&str> = v.split(';').collect();
    let attr = |k: &str| DASH.iter().position(|d| *d == k).map(|i| said[i]).filter(|v| !v.is_empty());
    if l.color.is_none() || dash_of(&attr, l.width) != l.dash {
        return;
    }
    let n = used.iter().position(|u| *u == def).unwrap_or_else(|| {
        used.push(def);
        used.len() - 1
    });
    super::letters::put(s, "draw:stroke-dash", &format!("Rayas{}", n + 1));
}
