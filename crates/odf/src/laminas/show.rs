//! Slide show settings between PPTX (`p:showPr` in `presProps.xml`, `p:custShowLst` in
//! `presentation.xml`) and ODP (`presentation:settings` and its `presentation:show`s): loop until
//! Esc, the first slide, whether timings are used, and the custom shows.
use super::dom::{esc, El};
use ooxml::xml::Nodo;
use std::fmt::Write;

/// Custom shows and slides per show kept, at most.
const MAX_SHOWS: usize = 200;
const MAX_SLIDES: usize = 5000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Show {
    /// Starts again after the last slide, until Esc.
    pub looping: bool,
    /// Slides only change on click: their timings are not used.
    pub manual: bool,
    /// First slide shown (from 0), when it is not the first one.
    pub start: Option<usize>,
    /// Custom shows: name and slides (from 0), in their order.
    pub custom: Vec<(String, Vec<usize>)>,
    /// The custom show that is presented, if any.
    pub current: Option<usize>,
}

/// From `presentation.xml` (its slide relationship ids in order) and `presProps.xml`.
pub fn from_pptx(pres: &Nodo, rids: &[String], props: Option<&Nodo>) -> Show {
    let mut s = Show::default();
    let mut ids = vec![];
    for c in pres.hijo("custShowLst").into_iter().flat_map(|l| l.todos("custShow")).take(MAX_SHOWS) {
        let slides = c.hijo("sldLst").into_iter().flat_map(|l| l.todos("sld")).filter_map(|x| x.rel("id")).filter_map(|r| rids.iter().position(|x| x == r)).take(MAX_SLIDES).collect();
        s.custom.push((c.atr("name").unwrap_or("").to_string(), slides));
        ids.push(c.atr("id").map(str::to_string));
    }
    let Some(pr) = props.and_then(|p| p.hijo("showPr")) else { return s };
    s.looping = matches!(pr.atr("loop"), Some("1" | "true"));
    s.manual = matches!(pr.atr("useTimings"), Some("0" | "false"));
    if let Some(r) = pr.hijo("sldRg") {
        s.start = r.num::<usize>("st").filter(|n| *n > 1 && *n <= rids.len()).map(|n| n - 1);
    }
    if let Some(c) = pr.hijo("custShow").and_then(|c| c.atr("id")) {
        s.current = ids.iter().position(|i| i.as_deref() == Some(c));
    }
    s
}

/// `p:custShowLst` for `presentation.xml`, with each slide's relationship id.
pub fn pptx_custom_shows(s: &Show, rids: &[String]) -> String {
    if s.custom.is_empty() {
        return String::new();
    }
    let mut x = String::from("<p:custShowLst>");
    for (k, (nombre, slides)) in s.custom.iter().enumerate() {
        let _ = write!(x, "<p:custShow name=\"{}\" id=\"{k}\"><p:sldLst>", esc(nombre));
        for r in slides.iter().filter_map(|i| rids.get(*i)) {
            let _ = write!(x, "<p:sld r:id=\"{r}\"/>");
        }
        x += "</p:sldLst></p:custShow>";
    }
    x + "</p:custShowLst>"
}

/// `p:showPr` for `presProps.xml` (empty if everything is as by default).
pub fn pptx_show_pr(s: &Show, n: usize) -> String {
    if !s.looping && !s.manual && s.start.is_none() && s.current.is_none() {
        return String::new();
    }
    let rango = match (s.current.filter(|c| *c < s.custom.len()), s.start) {
        (Some(c), _) => format!("<p:custShow id=\"{c}\"/>"),
        (None, Some(k)) => format!("<p:sldRg st=\"{}\" end=\"{}\"/>", k + 1, n.max(k + 1)),
        _ => "<p:sldAll/>".into(),
    };
    format!("<p:showPr{}{} showNarration=\"1\"><p:present/>{rango}</p:showPr>", if s.looping { " loop=\"1\"" } else { "" }, if s.manual { " useTimings=\"0\"" } else { "" })
}

/// From `office:presentation`, whose pages are named `nombres` in order.
pub fn from_odp(pres: &El, nombres: &[Option<&str>]) -> Show {
    let mut s = Show::default();
    let Some(c) = pres.hijo("presentation:settings") else { return s };
    let pagina = |n: &str| nombres.iter().position(|x| *x == Some(n));
    s.looping = c.atr("presentation:endless") == Some("true");
    s.manual = c.atr("presentation:force-manual") == Some("true");
    s.start = c.atr("presentation:start-page").and_then(pagina).filter(|k| *k > 0);
    for x in c.todos("presentation:show").take(MAX_SHOWS) {
        let slides = x.atr("presentation:pages").unwrap_or("").split(',').filter_map(|n| pagina(n.trim())).take(MAX_SLIDES).collect();
        s.custom.push((x.atr("presentation:name").unwrap_or("").to_string(), slides));
    }
    s.current = c.atr("presentation:show").and_then(|n| s.custom.iter().position(|x| x.0 == n));
    s
}

/// `presentation:settings`, with each page named by `nombre`.
pub fn to_odp(s: &Show, nombre: &dyn Fn(usize) -> Option<String>) -> String {
    let mut a = String::from(" presentation:mouse-visible=\"true\"");
    if s.looping {
        a += " presentation:endless=\"true\" presentation:pause=\"PT0S\"";
    }
    if s.manual {
        a += " presentation:force-manual=\"true\"";
    }
    if let Some(n) = s.start.and_then(nombre) {
        let _ = write!(a, " presentation:start-page=\"{}\"", esc(&n));
    }
    if let Some((n, _)) = s.current.and_then(|c| s.custom.get(c)) {
        let _ = write!(a, " presentation:show=\"{}\"", esc(n));
    }
    if s.custom.is_empty() {
        return format!("<presentation:settings{a}/>");
    }
    let mut x = format!("<presentation:settings{a}>");
    for (n, slides) in &s.custom {
        let pages: Vec<String> = slides.iter().filter_map(|k| nombre(*k)).collect();
        let _ = write!(x, "<presentation:show presentation:name=\"{}\" presentation:pages=\"{}\"/>", esc(n), esc(&pages.join(",")));
    }
    x + "</presentation:settings>"
}

#[cfg(test)]
#[path = "show_tests.rs"]
mod tests;
