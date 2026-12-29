//! Slide show settings between PPTX (`p:showPr` in `presProps.xml`, `p:custShowLst` in
//! `presentation.xml`) and ODP (`presentation:settings` and its `presentation:show`s): loop until
//! Esc, the first slide, whether timings are used, and the custom shows.
use super::dom::{xml_escape, El};
use super::guides::Ink;
use ooxml::xml::Node;
use std::fmt::Write;

/// Custom shows and slides per show kept, at most.
pub(super) const MAX_SHOWS: usize = 200;
const MAX_SLIDES: usize = 5000;
/// The longest pause between repetitions, in seconds.
const MAX_PAUSE: u32 = 3600;
/// What a kiosk waits if it does not say it, in milliseconds.
const RESTART: u32 = 300_000;
/// The extensions of PowerPoint with its laser and with the controls of its videos.
const LASER: &str = "{EC167BDD-8182-4AB7-AECC-EB403E3ABB37}";
const CONTROLS: &str = "{2FDB2607-1784-4EEB-B798-7EB5836EED8A}";
const P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
const RED: Ink = Ink::Exact(0xFF0000);

/// What only LibreOffice asks of a show: its attribute and how it is called in a PPTX.
const OF_ODF: [(&str, &str); 4] =
    [("presentation:stay-on-top", "top"), ("presentation:mouse-as-pen", "pen"), ("presentation:start-with-navigator", "navigator"), ("presentation:show-logo", "logo")];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Show {
    /// Starts again after the last slide, until Esc.
    pub looping: bool,
    /// Shown in a kiosk, where nobody can change the slide: after how many milliseconds without
    /// use it starts again.
    pub kiosk: Option<u32>,
    /// Seen in a window and not on the whole screen; never with a kiosk.
    pub window: bool,
    /// A click does not change the slide.
    pub no_click: bool,
    /// The pointer over the slides: nothing (while it moves), `always` or `never`.
    pub pointer: Option<&'static str>,
    /// Seconds before it starts again.
    pub pause: u32,
    /// Slides only change on click: their timings are not used.
    pub manual: bool,
    /// The narration of the slides is not heard.
    pub silent: bool,
    /// First slide shown (from 0), when it is not the first one.
    pub start: Option<usize>,
    /// Nothing is animated.
    pub still: bool,
    /// Which of `OF_ODF` it says.
    pub aside: [bool; OF_ODF.len()],
    /// Custom shows: name and slides (from 0), in their order.
    pub custom: Vec<(String, Vec<usize>)>,
    /// The laser pointer, when it is not red.
    pub laser: Option<Ink>,
    /// The videos have no controls when the pointer is over them.
    pub bare: bool,
    /// The custom show that is presented, if any.
    pub current: Option<usize>,
}

fn pointer(v: &str) -> Option<&'static str> {
    ["always", "never"].into_iter().find(|p| *p == v)
}

/// From `presentation.xml` (its slide relationship ids in order) and `presProps.xml`.
pub fn from_pptx(pres: &Node, rids: &[String], props: Option<&Node>) -> Show {
    let mut s = Show::default();
    let mut ids = vec![];
    for c in pres.child("custShowLst").into_iter().flat_map(|l| l.all_items("custShow")).take(MAX_SHOWS) {
        let slides = c.child("sldLst").into_iter().flat_map(|l| l.all_items("sld")).filter_map(|x| x.rel("id")).filter_map(|r| rids.iter().position(|x| x == r)).take(MAX_SLIDES).collect();
        s.custom.push((c.attr("name").unwrap_or("").to_string(), slides));
        ids.push(c.attr("id").map(str::to_string));
    }
    let Some(pr) = props.and_then(|p| p.child("showPr")) else { return s };
    s.kiosk = pr.child("kiosk").map(|k| k.num("restart").unwrap_or(RESTART));
    s.window = s.kiosk.is_none() && pr.child("browse").is_some();
    // It always begins again.
    s.looping = matches!(pr.attr("loop"), Some("1" | "true")) || s.kiosk.is_some();
    s.manual = matches!(pr.attr("useTimings"), Some("0" | "false"));
    s.silent = !matches!(pr.attr("showNarration"), Some("1" | "true"));
    let ext = pr.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(super::extras::URI))).and_then(|e| e.child("odf"));
    s.pause = ext.and_then(|e| e.num::<u32>("pause")).unwrap_or(0).min(MAX_PAUSE);
    s.still = matches!(pr.attr("showAnimation"), Some("0" | "false"));
    let asked = ext.and_then(|e| e.attr("asked")).unwrap_or("");
    s.aside = OF_ODF.map(|(_, n)| asked.split(' ').take(OF_ODF.len()).any(|x| x == n));
    s.no_click = ext.is_some_and(|e| e.attr("click") == Some("0"));
    s.pointer = ext.and_then(|e| e.attr("pointer")).and_then(pointer);
    let of = |uri: &str| pr.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(uri)));
    s.laser = of(LASER).and_then(|e| e.child("laserClr")).and_then(Ink::read).filter(|c| *c != RED);
    s.bare = of(CONTROLS).and_then(|e| e.child("showMediaCtrls")).is_some_and(|c| matches!(c.attr("val"), Some("0" | "false")));
    if let Some(r) = pr.child("sldRg") {
        s.start = r.num::<usize>("st").filter(|n| *n > 1 && *n <= rids.len()).map(|n| n - 1);
    }
    if let Some(c) = pr.child("custShow").and_then(|c| c.attr("id")) {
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
    for (k, (name, slides)) in s.custom.iter().enumerate() {
        let _ = write!(x, "<p:custShow name=\"{}\" id=\"{k}\"><p:sldLst>", xml_escape(name));
        for r in slides.iter().filter_map(|i| rids.get(*i)) {
            let _ = write!(x, "<p:sld r:id=\"{r}\"/>");
        }
        x += "</p:sldLst></p:custShow>";
    }
    x + "</p:custShowLst>"
}

/// `p:showPr` for `presProps.xml` (empty if everything is as by default).
pub fn pptx_show_pr(s: &Show, n: usize) -> String {
    if !s.looping && s.pause == 0 && !s.manual && !s.silent && !s.no_click && !s.window && s.pointer.is_none() && !s.still && s.aside == Show::default().aside && s.start.is_none() && s.current.is_none() && s.laser.is_none() && !s.bare {
        return String::new();
    }
    let range = match (s.current.filter(|c| *c < s.custom.len()), s.start) {
        (Some(c), _) => format!("<p:custShow id=\"{c}\"/>"),
        (None, Some(k)) => format!("<p:sldRg st=\"{}\" end=\"{}\"/>", k + 1, n.max(k + 1)),
        _ => "<p:sldAll/>".into(),
    };
    let mut own = String::new();
    if s.pause > 0 {
        let _ = write!(own, " pause=\"{}\"", s.pause);
    }
    let asked: Vec<&str> = OF_ODF.iter().zip(s.aside).filter(|x| x.1).map(|x| x.0 .1).collect();
    if !asked.is_empty() {
        let _ = write!(own, " asked=\"{}\"", asked.join(" "));
    }
    if s.no_click {
        own += " click=\"0\"";
    }
    if let Some(p) = s.pointer {
        let _ = write!(own, " pointer=\"{p}\"");
    }
    let mut ext = String::new();
    if let Some(c) = s.laser {
        let _ = write!(ext, "<p:ext uri=\"{LASER}\"><p14:laserClr xmlns:p14=\"{P14}\">{}</p14:laserClr></p:ext>", c.xml());
    }
    if s.bare {
        let _ = write!(ext, "<p:ext uri=\"{CONTROLS}\"><p14:showMediaCtrls xmlns:p14=\"{P14}\" val=\"0\"/></p:ext>");
    }
    let ext = match (own.is_empty(), ext.is_empty()) {
        (true, true) => ext,
        (true, false) => format!("<p:extLst>{ext}</p:extLst>"),
        _ => super::extras::ext(&own).replacen("<p:extLst>", &format!("<p:extLst>{ext}"), 1),
    };
    format!("<p:showPr{}{}{}{}>{}{range}{ext}</p:showPr>", if s.looping { " loop=\"1\"" } else { "" }, if s.manual { " useTimings=\"0\"" } else { "" }, if s.silent { "" } else { " showNarration=\"1\"" }, if s.still { " showAnimation=\"0\"" } else { "" }, s.kiosk.map_or(if s.window { "<p:browse/>" } else { "<p:present/>" }.into(), |ms| format!("<p:kiosk restart=\"{ms}\"/>")))
}

/// From `office:presentation`, whose pages are named `names` in order. `ours`: saved by RustyOffice.
pub fn from_odp(pres: &El, names: &[Option<&str>], ours: bool) -> Show {
    let mut s = Show::default();
    let Some(c) = pres.child("presentation:settings") else { return s };
    let page = |n: &str| names.iter().position(|x| *x == Some(n));
    s.looping = c.attr("presentation:endless") == Some("true");
    s.kiosk = c.attr("ro:kiosk").and_then(|v| v.parse().ok()).filter(|_| s.looping);
    s.window = s.kiosk.is_none() && c.attr("presentation:full-screen") == Some("false");
    s.pause = c.attr("presentation:pause").and_then(super::read_odp::duration_ms).map_or(0, |ms| ms.div_ceil(1000).min(MAX_PAUSE));
    s.manual = c.attr("presentation:force-manual") == Some("true");
    s.silent = c.attr("ro:narration") == Some("false");
    s.still = c.attr("presentation:animations") == Some("disabled");
    s.aside = OF_ODF.map(|(a, _)| c.attr(a) == Some("true"));
    s.no_click = c.attr("presentation:transition-on-click") == Some("disabled");
    // LibreOffice says `false`, as it does by default, of one that hides when it is still. Ours
    // said `true` of that same one before there was a choice.
    let always = c.attr("presentation:mouse-visible") == Some("true") && !ours;
    s.pointer = c.attr("ro:pointer").and_then(pointer).or(always.then_some("always"));
    s.laser = Ink::of_attr(c.attr("ro:laser")).filter(|c| *c != RED);
    s.bare = c.attr("ro:media-controls") == Some("false");
    s.start = c.attr("presentation:start-page").and_then(page).filter(|k| *k > 0);
    for x in c.all_items("presentation:show").take(MAX_SHOWS) {
        let slides = x.attr("presentation:pages").unwrap_or("").split(',').filter_map(|n| page(n.trim())).take(MAX_SLIDES).collect();
        s.custom.push((x.attr("presentation:name").unwrap_or("").to_string(), slides));
    }
    s.current = c.attr("presentation:show").and_then(|n| s.custom.iter().position(|x| x.0 == n));
    s
}

/// `presentation:settings`, with each page named by `name`.
pub fn to_odp(s: &Show, name: &dyn Fn(usize) -> Option<String>) -> String {
    let mut a = format!(" presentation:mouse-visible=\"{}\"", s.pointer == Some("always"));
    if let Some(p) = s.pointer {
        let _ = write!(a, " ro:pointer=\"{p}\"");
    }
    a += &s.laser.map_or(String::new(), |c| c.attr("ro:laser"));
    if s.bare {
        a += " ro:media-controls=\"false\"";
    }
    if s.no_click {
        a += " presentation:transition-on-click=\"disabled\"";
    }
    if s.still {
        a += " presentation:animations=\"disabled\"";
    }
    for ((n, _), _) in OF_ODF.iter().zip(s.aside).filter(|x| x.1) {
        let _ = write!(a, " {n}=\"true\"");
    }
    if s.silent {
        a += " ro:narration=\"false\"";
    }
    if s.looping {
        a += " presentation:endless=\"true\"";
    }
    if let Some(ms) = s.kiosk {
        let _ = write!(a, " ro:kiosk=\"{ms}\"");
    }
    if s.looping || s.pause > 0 {
        // As LibreOffice writes it.
        let _ = write!(a, " presentation:pause=\"PT{:02}H{:02}M{:02}S\"", s.pause / 3600, s.pause / 60 % 60, s.pause % 60);
    }
    if s.window {
        a += " presentation:full-screen=\"false\"";
    }
    if s.manual {
        a += " presentation:force-manual=\"true\"";
    }
    if let Some(n) = s.start.and_then(name) {
        let _ = write!(a, " presentation:start-page=\"{}\"", xml_escape(&n));
    }
    if let Some((n, _)) = s.current.and_then(|c| s.custom.get(c)) {
        let _ = write!(a, " presentation:show=\"{}\"", xml_escape(n));
    }
    if s.custom.is_empty() {
        return format!("<presentation:settings{a}/>");
    }
    let mut x = format!("<presentation:settings{a}>");
    for (n, slides) in &s.custom {
        let pages: Vec<String> = slides.iter().filter_map(|k| name(*k)).collect();
        let _ = write!(x, "<presentation:show presentation:name=\"{}\" presentation:pages=\"{}\"/>", xml_escape(n), xml_escape(&pages.join(",")));
    }
    x + "</presentation:settings>"
}

#[cfg(test)]
#[path = "show_tests.rs"]
mod tests;
