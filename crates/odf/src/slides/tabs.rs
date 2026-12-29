//! What fills the tabs of ODF, and what their decimals are aligned at. OOXML has neither in a drawing: they
//! go in an extension of the paragraph, each with the place of its stop, while it stays there.
use super::dom::{xml_escape, El};
use super::extras::URI;
use super::model::{Emu, Paragraph, MAX_TABS};
use super::read_odp::length;
use ooxml::xml::Node;
use std::fmt::Write as _;

/// How far a tab goes when nothing says it, in PowerPoint and in LibreOffice.
pub(super) const OF_POWERPOINT: Emu = 914_400;
pub(super) const OF_LIBREOFFICE: Emu = 450_000;
/// Those that make sense: a tab of nothing would not be one.
pub(super) const DISTANCES: std::ops::RangeInclusive<Emu> = 12_700..=51_206_400;

fn one(v: Option<&str>) -> Option<char> {
    let mut c = v?.chars();
    c.next().filter(|x| c.next().is_none() && !x.is_control() && *x != '\u{FFFE}' && *x != '\u{FFFF}')
}
/// Two letters for each stop of a `style:tab-stops`, if there is something to say.
pub(super) fn from_odf(l: &El) -> Option<Box<str>> {
    let mut o = String::new();
    for t in l.all_items("style:tab-stop").take(MAX_TABS).filter(|t| t.attr("style:position").and_then(length).is_some()) {
        o.push(match (one(t.attr("style:leader-text")), t.attr("style:leader-style")) {
            (_, Some("none")) => ' ',
            (Some(c), _) => c,
            (None, None) => ' ',
            (None, Some("dotted")) => '.',
            (None, Some(_)) => '_',
        });
        o.push(one(t.attr("style:char")).filter(|c| *c != ',').unwrap_or(' '));
    }
    (!o.trim().is_empty()).then(|| o.into())
}
/// The attribute of the extension, after a space.
pub(super) fn to_pptx(p: &Paragraph) -> String {
    let (Some(tabs), Some(f)) = (&p.tabs, &p.fills) else { return String::new() };
    let mut o = String::new();
    let mut f = f.chars();
    for (at, _) in tabs {
        let (Some(a), Some(b)) = (f.next(), f.next()) else { break };
        if (a, b) != (' ', ' ') {
            let _ = write!(o, "{} {a}{b}", (*at).clamp(0, 51_206_400));
        }
    }
    if o.is_empty() { o } else { format!(" tabs=\"{}\"", xml_escape(&o)) }
}
/// From an `a:pPr`, for the stops that are still in their place.
pub(super) fn from_pptx(p: &Node) -> Option<Box<str>> {
    let l = p.child("tabLst")?;
    let v = p.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(URI))?.child("odf")?.attr("tabs")?;
    let mut said: Vec<(Emu, char, char)> = vec![];
    let mut c = v.chars();
    loop {
        let n: String = c.by_ref().take_while(|c| *c != ' ').take(12).collect();
        let (Ok(n), Some(a), Some(b)) = (n.parse(), c.next(), c.next()) else { break };
        said.push((n, a, b));
        if said.len() >= MAX_TABS {
            break;
        }
    }
    let mut o = String::new();
    for t in l.all_items("tab").take(MAX_TABS).filter_map(|t| t.num::<Emu>("pos")) {
        let (a, b) = said.iter().find(|s| s.0 == t).map_or((' ', ' '), |s| (s.1, s.2));
        o.extend([a, b]);
    }
    (!o.trim().is_empty()).then(|| o.into())
}
