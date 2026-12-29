//! The sections of a presentation as LibreOffice keeps them: the names of the slides of each one.
use super::dom::{xml_escape, El};
use super::model::Slide;
use std::collections::HashMap;
use std::fmt::Write as _;

const MAX: usize = 5000;
pub const MAX_NAME: usize = 200;

/// Where each section begins, from `loext:section-list`. LibreOffice names the slides that have no
/// name of their own in the language it is in ("Diapositiva 3"), and in the file they are `page3`.
/// Those without slides are returned.
pub fn read(pres: &El, names: &[Option<&str>], slides: &mut [Slide]) -> Vec<(usize, String)> {
    let mut empty = vec![];
    let Some(list) = pres.child("loext:section-list") else { return empty };
    // Ours says it in each slide.
    let said = slides.iter().any(|s| s.section.is_some());
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (k, n) in names.iter().enumerate() {
        if let Some(n) = n {
            at.entry(n).or_insert(k);
        }
    }
    let numbered = |n: &str| {
        let k = n.rsplit(' ').next()?.parse::<usize>().ok()?.checked_sub(1)?;
        names.get(k)?.is_none_or(super::read_odp::is_auto_name).then_some(k)
    };
    let mut waiting = 0;
    for s in list.all_items("loext:section").take(MAX) {
        let title = || s.attr("loext:name").unwrap_or("").chars().take(MAX_NAME).collect::<String>();
        if s.child("loext:section-slide").is_none() {
            empty.push((slides.len(), title()));
            continue;
        }
        let first = s.all_items("loext:section-slide").take(MAX).filter_map(|e| e.attr("loext:name")).filter_map(|n| at.get(n).copied().or_else(|| numbered(n))).min();
        let Some(k) = first.filter(|k| *k < slides.len()) else { continue };
        empty[waiting..].iter_mut().for_each(|e| e.0 = k);
        waiting = empty.len();
        if !said {
            slides[k].section = Some(title());
        }
    }
    empty
}
/// The list, with the name each slide has in the file.
pub fn write(slides: &[Slide], empty: &[(usize, String)], name: &dyn Fn(usize) -> String) -> String {
    let mut o = String::new();
    let mut open = false;
    let begin = |o: &mut String, of: u32, n: &str, k: usize| {
        let _ = write!(o, "<loext:section loext:name=\"{}\" loext:identifier=\"{{5EC71011-0000-4000-{of}-{:012X}}}\"", xml_escape(n), k + 1);
    };
    let mut left = empty.iter().enumerate().peekable();
    for k in 0..=slides.len() {
        while let Some((i, (_, n))) = left.next_if(|e| e.1 .0 <= k || k == slides.len()) {
            if std::mem::take(&mut open) {
                o += "</loext:section>";
            }
            begin(&mut o, 8001, n, i);
            o += "/>";
        }
        let Some(s) = slides.get(k) else { break };
        if let Some(n) = &s.section {
            if std::mem::replace(&mut open, true) {
                o += "</loext:section>";
            }
            begin(&mut o, 8000, n, k);
            o += ">";
        }
        if open {
            let _ = write!(o, "<loext:section-slide loext:name=\"{}\"/>", xml_escape(&name(k)));
        }
    }
    if open {
        o += "</loext:section>";
    }
    if o.is_empty() { o } else { format!("<loext:section-list>{o}</loext:section-list>") }
}
