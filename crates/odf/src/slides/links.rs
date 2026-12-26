//! What a click does: web pages, other slides and moves of the show, in texts and whole shapes.
//! The model has them as text: an address, `#slide:` and a position from zero, or `#show:` and
//! the name PowerPoint gives to the move. The text shown while the pointer is over it, if there is
//! one, goes after a `TIP`.
use super::dom::{xml_escape, El};
use super::model::Pres;
use ooxml::xml::Node;

const TIP: char = '\u{1f}';
/// Most letters of that text.
const MAX_TIP: usize = 500;
const SLIDE: &str = "#slide:";
const SHOW: &str = "#show:";
const ACTION: &str = "#action?jump=";
/// Moves of the show in PPTX and in ODF.
const MOVES: [(&str, &str); 6] = [("nextslide", "next-page"), ("previousslide", "previous-page"), ("firstslide", "first-page"), ("lastslide", "last-page"), ("lastslideviewed", "last-visited-page"), ("endshow", "stop")];

fn jump(s: &str) -> Option<(&'static str, &'static str)> {
    let s = s.strip_prefix(SHOW)?;
    MOVES.iter().find(|m| m.0 == s).copied()
}
fn slide(s: &str) -> Option<usize> {
    s.strip_prefix(SLIDE)?.parse().ok()
}
/// Where a link leads and the text it shows.
fn split(link: &str) -> (&str, Option<&str>) {
    link.split_once(TIP).map_or((link, None), |(l, t)| (l, Some(t)))
}
fn with_tip(link: String, tip: Option<&str>) -> String {
    match tip.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => link + &format!("{TIP}{}", t.chars().filter(|c| *c != TIP).take(MAX_TIP).collect::<String>()),
        None => link,
    }
}
/// An `a:hlinkClick`; `rel` gives the target of a relationship and whether it is external, and
/// `place` the position of the slide in a part.
pub fn from_pptx(h: &Node, rel: impl Fn(&str) -> Option<(String, bool)>, place: impl Fn(&str) -> Option<usize>) -> Option<String> {
    bare_from_pptx(h, rel, place).map(|l| with_tip(l, h.attr("tooltip")))
}
fn bare_from_pptx(h: &Node, rel: impl Fn(&str) -> Option<(String, bool)>, place: impl Fn(&str) -> Option<usize>) -> Option<String> {
    let a = h.attr("action").unwrap_or("").trim().to_ascii_lowercase();
    if let Some(j) = a.strip_prefix("ppaction://hlinkshowjump?jump=") {
        return MOVES.iter().find(|m| m.0 == j).map(|m| format!("{SHOW}{}", m.0));
    }
    let (target, external) = rel(h.rel("id")?)?;
    if a.starts_with("ppaction://hlinksldjump") {
        return place(&target).filter(|_| !external).map(|k| format!("{SLIDE}{k}"));
    }
    let known = a.is_empty() || a.starts_with("ppaction://hlinkfile") || a.starts_with("ppaction://hlinkpres");
    (external && known && (ooxml::is_safe_link(&target) || ooxml::is_file_link(&target))).then_some(target)
}
/// `a:hlinkClick` for a link; `rel` adds a relationship (type, target, external) and gives its id.
pub fn to_pptx(link: &str, slides: usize, rel: impl FnMut(&str, &str, bool) -> String) -> Option<String> {
    let (link, tip) = split(link);
    let x = bare_to_pptx(link, slides, rel)?;
    Some(match tip {
        Some(t) => format!("{} tooltip=\"{}\"/>", x.trim_end_matches("/>"), xml_escape(t)),
        None => x,
    })
}
fn bare_to_pptx(link: &str, slides: usize, mut rel: impl FnMut(&str, &str, bool) -> String) -> Option<String> {
    if let Some(j) = jump(link) {
        return Some(format!("<a:hlinkClick r:id=\"\" action=\"ppaction://hlinkshowjump?jump={}\"/>", j.0));
    }
    if let Some(k) = slide(link) {
        return (k < slides).then(|| format!("<a:hlinkClick r:id=\"{}\" action=\"ppaction://hlinksldjump\"/>", rel("slide", &format!("../slides/slide{}.xml", k + 1), false)));
    }
    if ooxml::is_safe_link(link) {
        return Some(format!("<a:hlinkClick r:id=\"{}\"/>", rel("hyperlink", link, true)));
    }
    ooxml::is_file_link(link).then(|| format!("<a:hlinkClick r:id=\"{}\" action=\"ppaction://hlinkfile\"/>", rel("hyperlink", link, true)))
}
/// Whether it says the whole way to a file, not from the folder of the document.
fn whole(file: &str) -> bool {
    file.starts_with(['/', '\\']) || file.as_bytes().get(1) == Some(&b':') || file.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:"))
}
/// The address of a file in ODF, where the document counts as a folder: what is beside it is
/// one step up.
fn odf_file(file: &str) -> String {
    let f = file.trim().replace('\\', "/").replace(' ', "%20");
    match (whole(&f), f.as_bytes().get(1) == Some(&b':')) {
        (_, true) => format!("file:///{f}"),
        (true, _) if f.starts_with('/') => format!("file://{f}"),
        (true, _) => f,
        _ => format!("../{f}"),
    }
}

/// A link of a cell to a file, as ODF says it, if it is one.
pub fn file_to_odf(link: &str) -> Option<String> {
    (!ooxml::is_safe_link(link) && ooxml::is_file_link(link)).then(|| odf_file(link))
}
/// And back. What has no step up is something inside the document: it stays as it is.
pub fn file_from_odf(href: &str) -> &str {
    href.strip_prefix("../").filter(|f| ooxml::is_file_link(f)).unwrap_or(href)
}
/// The address that a link of a text has in an ODF.
pub(crate) fn text_href(to: &str) -> String {
    file_to_odf(to).unwrap_or_else(|| to.to_string())
}

/// Name of a page in the file.
pub fn page_name(p: &Pres, k: usize) -> Option<String> {
    p.slides.get(k).map(|l| l.name.clone().unwrap_or_else(|| format!("page{}", k + 1)))
}
/// The address of a text link.
pub fn odf_href(link: &str, p: &Pres) -> Option<String> {
    let link = split(link).0;
    if let Some(k) = slide(link) {
        return Some(format!("#{}", page_name(p, k)?));
    }
    // As LibreOffice writes the moves of a show in a text.
    if let Some(j) = jump(link) {
        return Some(format!("{ACTION}{}", j.0));
    }
    if ooxml::is_safe_link(link) {
        return Some(link.to_string());
    }
    ooxml::is_file_link(link).then(|| odf_file(link))
}
/// Its text while the pointer is over it, as an attribute after a space: `office:title` in a
/// link, and one of our own where ODF has no place for it.
pub fn odf_tip(link: &str, name: &str) -> String {
    split(link).1.map_or(String::new(), |t| format!(" {name}=\"{}\"", xml_escape(t)))
}
/// The address of a link of ODF with its text.
pub fn from_a(e: &El, pages: &[String]) -> Option<String> {
    from_href(e.attr("xlink:href")?, pages).map(|l| with_tip(l, e.attr("office:title")))
}
/// What goes inside a shape that is clicked.
pub fn odf_listener(link: Option<&String>, p: &Pres) -> String {
    let Some(link) = link else { return String::new() };
    let tip = odf_tip(link, "ro:tooltip");
    let one = |a: &str| format!("<office:event-listeners><presentation:event-listener script:event-name=\"dom:click\"{tip} presentation:action=\"{a}/></office:event-listeners>");
    if let Some(j) = jump(split(link).0) {
        return one(&format!("{}\"", j.1));
    }
    odf_href(link, p).map_or(String::new(), |h| one(&format!("show\" xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onRequest\"", xml_escape(&h))))
}
/// An address of an ODF: a page of the document by its name, or a safe one of the web.
pub fn from_href(h: &str, pages: &[String]) -> Option<String> {
    let Some(name) = h.strip_prefix('#') else {
        if ooxml::is_safe_link(h) {
            return Some(h.to_string());
        }
        // Without a step up it would be something inside the document.
        let f = if whole(h) { h } else { h.strip_prefix("../")? };
        return ooxml::is_file_link(f).then(|| f.to_string());
    };
    if let Some((_, j)) = h.split_once(ACTION) {
        return MOVES.iter().find(|m| m.0 == j).map(|m| format!("{SHOW}{}", m.0));
    }
    let name = super::media::unhref(name);
    // LibreOffice adds the kind of target to some.
    let name = name.strip_suffix("|page").unwrap_or(&name);
    if let Some(k) = pages.iter().position(|p| p == name) {
        return Some(format!("{SLIDE}{k}"));
    }
    // A page without a name of its own is called after its number, in the language of the program.
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let n: usize = name[word.len()..].parse().ok()?;
    ((1..=pages.len()).contains(&n) && word.chars().filter(|c| *c == ' ').count() <= 1 && !word.trim().is_empty()).then(|| format!("{SLIDE}{}", n - 1))
}
/// What a click on a shape does, from its event listeners.
pub fn from_listeners(e: &El, pages: &[String]) -> Option<String> {
    let l = e.child("office:event-listeners")?.all_items("presentation:event-listener").find(|l| l.attr("script:event-name").is_some_and(|n| n.ends_with("click")))?;
    let link = match l.attr("presentation:action")? {
        "show" => from_href(l.attr("xlink:href")?, pages),
        a => MOVES.iter().find(|m| m.1 == a).map(|m| format!("{SHOW}{}", m.0)),
    };
    link.map(|k| with_tip(k, l.attr("ro:tooltip")))
}
