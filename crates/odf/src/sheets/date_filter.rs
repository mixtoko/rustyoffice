//! Filters by date. ODF has neither years or months that are shown nor «this month»: they are
//! written as from one day to another.
use ooxml::xml::Node;

const PARTS: [&str; 6] = ["year", "month", "day", "hour", "minute", "second"];

fn serial(y: i64, m: u32, f1904: bool) -> f64 {
    let (y, m) = if m > 12 { (y + 1, m - 12) } else { (y, m) };
    (super::days(y, m, 1) + if f1904 { 24_107 } else { 25_569 }) as f64
}
/// From where to where a `dateGroupItem` goes, the end not included.
fn stretch(n: &Node, f1904: bool) -> Option<(f64, f64)> {
    let level = PARTS.iter().position(|p| n.attr("dateTimeGrouping") == Some(p))?;
    let of = |i: usize, min: u32, max: u32| if i > level { Some(min) } else { n.num::<u32>(PARTS[i]).filter(|v| (min..=max).contains(v)) };
    let (y, m, d) = (of(0, 0, 9999)? as i64, of(1, 1, 12)?, of(2, 1, 31)?);
    let t = of(3, 0, 23)? * 3600 + of(4, 0, 59)? * 60 + of(5, 0, 59)?;
    let first = serial(y, m, f1904);
    let start = first + (d - 1) as f64 + t as f64 / 86400.;
    // Times are rounded to the second, and a number does not say them exactly.
    let half = 0.5 / 86400.;
    Some(match level {
        0 => (start, serial(y + 1, 1, f1904)),
        1 => (start, serial(y, m + 1, f1904)),
        2 => (start, start + 1.),
        l => (start - half, start + [3600., 60., 1.][l - 3] / 86400. - half),
    })
}
/// The dates of a `filters` element, those in a row together.
pub fn stretches(f: &Node, f1904: bool) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = f.all_items("dateGroupItem").take(20_000).filter_map(|n| stretch(n, f1904)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut o: Vec<(f64, f64)> = vec![];
    for (a, b) in v {
        match o.last_mut() {
            Some(x) if a <= x.1 => x.1 = x.1.max(b),
            _ => o.push((a, b)),
        }
    }
    o
}
/// The conditions of a `dynamicFilter`, as operator and value: as of when it was applied. `None`:
/// the months or quarters of any year.
pub fn quick(n: &Node) -> Option<Vec<(&'static str, f64)>> {
    let limit = |k| n.num::<f64>(k).filter(|v| v.is_finite());
    Some(match n.attr("type")? {
        "aboveAverage" => vec![(">", limit("val")?)],
        "belowAverage" => vec![("<", limit("val")?)],
        _ => vec![(">=", limit("val")?), ("<", limit("maxVal")?)],
    })
}
/// What is said of a filter that other programs do not see the same; `kept`: it comes back as it was.
pub fn warning(a: &Node, kept: bool) -> Option<&'static str> {
    if a.all_items("filterColumn").any(|c| c.child("iconFilter").is_some()) {
        return Some(match kept {
            true => "Los filtros por icono se guardan, pero otros programas no los enseñan: las filas siguen ocultas.",
            false => "Los filtros por icono no se guardan en ODS: las filas siguen ocultas.",
        });
    }
    let mut v = a.all_items("filterColumn").filter_map(|c| c.child("dynamicFilter")).peekable();
    v.peek()?;
    let lost = v.any(|n| quick(n).is_none());
    if kept {
        return Some(match lost {
            true => "Los filtros por un mes o un trimestre de cualquier año se guardan, pero otros programas no los enseñan: las filas siguen ocultas.",
            false => "Los filtros como «este mes» o «por encima de la media» se guardan, pero otros programas los enseñan con las fechas o la media de ahora.",
        });
    }
    Some(match lost {
        true => "Los filtros por un mes o un trimestre de cualquier año no se guardan en ODS: las filas siguen ocultas.",
        false => "Los filtros como «este mes» o «por encima de la media» se guardan en ODS con las fechas o la media de ahora.",
    })
}
