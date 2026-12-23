//! The sections of a presentation as LibreOffice keeps them: the names of the slides of each one.
use super::dom::{xml_escape, El};
use super::model::Slide;
use std::collections::HashMap;
use std::fmt::Write as _;

const MAX: usize = 5000;

/// Where each section begins, from `loext:section-list`. LibreOffice names the slides that have no
/// name of their own in the language it is in ("Diapositiva 3"), and in the file they are `page3`.
pub fn read(pres: &El, names: &[Option<&str>], slides: &mut [Slide]) {
    // Ours says it in each slide.
    if slides.iter().any(|s| s.section.is_some()) {
        return;
    }
    let Some(list) = pres.child("loext:section-list") else { return };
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
    for s in list.all_items("loext:section").take(MAX) {
        let first = s.all_items("loext:section-slide").take(MAX).filter_map(|e| e.attr("loext:name")).filter_map(|n| at.get(n).copied().or_else(|| numbered(n))).min();
        if let Some(d) = first.and_then(|k| slides.get_mut(k)) {
            d.section = Some(s.attr("loext:name").unwrap_or("").chars().take(200).collect());
        }
    }
}
/// The list, with the name each slide has in the file.
pub fn write(slides: &[Slide], name: &dyn Fn(usize) -> String) -> String {
    let mut o = String::new();
    for (k, s) in slides.iter().enumerate() {
        if let Some(n) = &s.section {
            let _ = write!(o, "{}<loext:section loext:name=\"{}\" loext:identifier=\"{{5EC71011-0000-4000-8000-{:012X}}}\">", if o.is_empty() { "<loext:section-list>" } else { "</loext:section>" }, xml_escape(n), k + 1);
        }
        if !o.is_empty() {
            let _ = write!(o, "<loext:section-slide loext:name=\"{}\"/>", xml_escape(&name(k)));
        }
    }
    if !o.is_empty() {
        o += "</loext:section></loext:section-list>";
    }
    o
}
