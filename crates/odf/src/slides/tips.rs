//! How big the arrowheads of ODF are: as many centimetres as it says, and not one of the three sizes of
//! OOXML. It goes along with the shape while its line and its heads stay the same.
use super::dom::El;
use super::extras::TIPS;
use super::model::*;
use super::write_odp::{cm, head_name};
use super::read_odp::length;

/// `width of the line;head;head`, each head as `size in OOXML, width, length, centred`, or nothing if
/// they are as they would be. `marker` finds the drawing of a head by its name.
pub(super) fn from_odf<'a>(prop: impl Fn(&str) -> Option<&'a str>, marker: impl Fn(&str) -> Option<&'a El>, l: &Line) -> Option<String> {
    let mut o = l.width.to_string();
    let mut any = false;
    for (k, head, size) in [("start", l.begin, l.heads[0][0]), ("end", l.end, l.heads[1][0])] {
        o.push(';');
        let Some(head) = head else { continue };
        let name = prop(&format!("draw:marker-{k}"))?;
        let usual = l.width.max(MIN_HEADED) * TIMES[(size + 1).clamp(0, 2) as usize];
        let width = prop(&format!("draw:marker-{k}-width")).and_then(length).filter(|w| (1..=25_400_000).contains(w)).unwrap_or(usual);
        let view: Vec<f64> = marker(name).and_then(|m| m.attr("svg:viewBox")).map(|v| v.split_whitespace().filter_map(|v| v.parse().ok()).collect()).unwrap_or_default();
        let times = match view[..] {
            [_, _, w, h] if w > 0. && h > 0. => (h / w).clamp(0.05, 20.),
            _ => 1.5,
        };
        let centered = prop(&format!("draw:marker-{k}-center")) == Some("true");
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
