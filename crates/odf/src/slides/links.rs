//! What a click does: web pages, other slides and moves of the show, in texts and whole shapes.
//! The model has them as text: an address, `#slide:` and a position from zero, or `#show:` and
//! the name PowerPoint gives to the move. The text shown while the pointer is over it, if there is
//! one, goes after a `TIP`, and how the click is (`WAYS`), after a `WAY`.
use super::dom::{xml_escape, El};
use super::model::Pres;
use ooxml::xml::Node;

const TIP: char = '\u{1f}';
/// Most letters of that text.
const MAX_TIP: usize = 500;
const SLIDE: &str = "#slide:";
const SHOW: &str = "#show:";
const ACTION: &str = "#action?jump=";
/// Nothing, but for what goes with it: a sound.
const NOTHING: &str = "#none";
/// What only a PPTX can do: run a macro or a program, and show some of the slides (by its position).
const MACRO: &str = "#macro:";
const PROGRAM: &str = "#program:";
const CUSTOM: &str = "#custom:";
/// How ODF has them, that knows only the programs.
const DO: &str = "#action?do=";
const WAY: char = '\u{1e}';
/// The attributes of a link that say how the click is, when they are not as always, and a letter for each.
const WAYS: [(char, &str, &str); 3] = [('h', "highlightClick", "1"), ('n', "history", "0"), ('e', "endSnd", "1")];
/// Before the sound of the click: its place among the media.
const SOUND: char = 's';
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
    let link = link.split_once(WAY).map_or(link, |l| l.0);
    link.split_once(TIP).map_or((link, None), |(l, t)| (l, Some(t)))
}
fn with_tip(link: String, tip: Option<&str>) -> String {
    match tip.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => link + &format!("{TIP}{}", t.chars().filter(|c| *c != TIP).take(MAX_TIP).collect::<String>()),
        None => link,
    }
}
/// The sound of a click, among the media.
pub fn sound(link: &str) -> Option<usize> {
    link.split_once(WAY)?.1.split_once(SOUND)?.1.parse().ok()
}
/// Only where it leads, for what cannot say anything else.
pub fn address(link: &str) -> Option<String> {
    let to = split(link).0;
    (to != NOTHING).then(|| to.to_string())
}
fn has_way(link: &str, w: char) -> bool {
    link.split_once(WAY).is_some_and(|l| l.1.split(SOUND).next().is_some_and(|l| l.contains(w)))
}
fn with_ways(link: Option<String>, ways: String, sound: Option<usize>) -> Option<String> {
    let ways = ways + &sound.map_or(String::new(), |s| format!("{SOUND}{s}"));
    match link {
        l if ways.is_empty() => l,
        // Only a sound is something by itself.
        None if sound.is_none() => None,
        l => Some(format!("{}{WAY}{ways}", l.as_deref().unwrap_or(NOTHING))),
    }
}
fn on(v: &str) -> &str {
    match v {
        "true" => "1",
        "false" => "0",
        v => v,
    }
}
/// How a click is, from an `a:hlinkClick`, with its sound.
pub fn ways_from_pptx(link: Option<String>, h: &Node, sound: Option<usize>) -> Option<String> {
    with_ways(link, WAYS.iter().filter(|w| h.attr(w.1).is_some_and(|v| on(v) == w.2)).map(|w| w.0).collect(), sound)
}
/// The same in an element of an ODF; `sound` gives the place of the one with that address.
pub fn ways_from_odf(link: Option<String>, e: &El, sound: &mut dyn FnMut(&str) -> Option<usize>) -> Option<String> {
    let of = |e: &El| e.child("presentation:sound").and_then(|s| s.attr("xlink:href").map(String::from));
    let inside = || e.child("office:event-listeners").and_then(clicked);
    let l = if e.is("text:a") || e.is("draw:a") { None } else { inside() };
    let ways = l.unwrap_or(e).attr("ro:click").unwrap_or("");
    let href = l.and_then(of).or_else(|| e.attr("ro:sound").map(String::from));
    with_ways(link, WAYS.iter().filter(|w| ways.contains(w.0)).map(|w| w.0).collect(), href.and_then(|h| sound(&h)))
}
/// The attributes for them, after a space, and the address of the sound.
fn odf_ways(link: &str, media: &[String]) -> (String, Option<String>) {
    let ways: String = WAYS.iter().filter(|w| has_way(link, w.0)).map(|w| w.0).collect();
    let a = if ways.is_empty() { ways } else { format!(" ro:click=\"{ways}\"") };
    (a, sound(link).and_then(|s| media.get(s)).map(|m| super::media::href(m)))
}
/// Those of a link of a text, or of a shape of a drawing.
pub fn odf_text_ways(link: &str, media: &[String]) -> String {
    let (a, s) = odf_ways(link, media);
    a + &s.map_or(String::new(), |s| format!(" ro:sound=\"{}\"", xml_escape(&s)))
}
/// The position of a custom show by the `id` of its link, and the other way round it is that one.
pub fn custom_show(h: &Node, ids: &[Option<String>]) -> Option<String> {
    let a = h.attr("action")?;
    let id = a.strip_prefix("ppaction://customshow?id=")?.split('&').next()?;
    let k = ids.iter().position(|i| i.as_deref() == Some(id))?;
    Some(with_tip(format!("{CUSTOM}{k}{}", if a.contains("return=true") { "&return=true" } else { "" }), h.attr("tooltip")))
}
/// Whether it does something that other programs do not do from an ODF.
pub fn odd(link: &str) -> bool {
    [MACRO, PROGRAM, CUSTOM].iter().any(|p| link.starts_with(p))
}
/// The name of a macro, the path of a program or the number of a show, that go as they are to a file.
fn told(s: &str) -> bool {
    (1..=1000).contains(&s.len()) && !s.contains(|c: char| c.is_control() || matches!(c, '"' | '<' | '>'))
}
/// Every address of a sound of a link.
pub fn sounds<'a>(e: &'a El, depth: usize, o: &mut dyn FnMut(&'a str)) {
    let own = if e.is("presentation:event-listener") { e.child("presentation:sound").and_then(|s| s.attr("xlink:href")) } else { e.attr("ro:sound") };
    own.into_iter().for_each(&mut *o);
    if depth < 60 {
        e.elems().for_each(|x| sounds(x, depth + 1, o));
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
    if a.starts_with("ppaction://macro?name=") {
        let name = h.attr("action")?.trim().split_once('=')?.1;
        return told(name).then(|| format!("{MACRO}{name}"));
    }
    let (target, external) = rel(h.rel("id")?)?;
    if a.starts_with("ppaction://hlinksldjump") {
        return place(&target).filter(|_| !external).map(|k| format!("{SLIDE}{k}"));
    }
    if a.starts_with("ppaction://program") {
        return (external && told(&target)).then(|| format!("{PROGRAM}{target}"));
    }
    let known = a.is_empty() || a.starts_with("ppaction://hlinkfile") || a.starts_with("ppaction://hlinkpres");
    (external && known && (ooxml::is_safe_link(&target) || ooxml::is_file_link(&target))).then_some(target)
}
/// `a:hlinkClick` for a link; `rel` adds a relationship (type, target, external) and gives its id.
pub fn to_pptx(link: &str, slides: usize, rel: impl FnMut(&str, &str, bool) -> String) -> Option<String> {
    let (to, tip) = split(link);
    let mut x = bare_to_pptx(to, slides, rel)?;
    let ways = WAYS.iter().filter(|w| has_way(link, w.0)).map(|w| format!(" {}=\"{}\"", w.1, w.2));
    let more: String = tip.map(|t| format!(" tooltip=\"{}\"", xml_escape(t))).into_iter().chain(ways).collect();
    x.insert_str(x.len() - 2, &more);
    Some(x)
}
fn bare_to_pptx(link: &str, slides: usize, mut rel: impl FnMut(&str, &str, bool) -> String) -> Option<String> {
    if let Some(j) = jump(link) {
        return Some(format!("<a:hlinkClick r:id=\"\" action=\"ppaction://hlinkshowjump?jump={}\"/>", j.0));
    }
    if link == NOTHING {
        return Some("<a:hlinkClick r:id=\"\" action=\"ppaction://noaction\"/>".into());
    }
    if let Some(n) = link.strip_prefix(MACRO).filter(|n| told(n)) {
        return Some(format!("<a:hlinkClick r:id=\"\" action=\"ppaction://macro?name={}\"/>", xml_escape(n)));
    }
    if let Some(n) = link.strip_prefix(CUSTOM).filter(|n| told(n)) {
        return Some(format!("<a:hlinkClick r:id=\"\" action=\"ppaction://customshow?id={}\"/>", xml_escape(n)));
    }
    if let Some(n) = link.strip_prefix(PROGRAM).filter(|n| told(n)) {
        return Some(format!("<a:hlinkClick r:id=\"{}\" action=\"ppaction://program\"/>", rel("hyperlink", n, true)));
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
pub(crate) fn odf_file(file: &str) -> String {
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
    if link == NOTHING || odd(link) {
        return Some(format!("{DO}{}", link[1..].replace('%', "%25").replace(' ', "%20")));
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
pub fn odf_listener(link: Option<&String>, p: &Pres, media: &[String]) -> String {
    let Some(link) = link else { return String::new() };
    let tip = odf_tip(link, "ro:tooltip");
    let (ways, sound) = odf_ways(link, media);
    let sound = sound.map_or(String::new(), |s| format!("<presentation:sound xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"new\" xlink:actuate=\"onRequest\"/>", xml_escape(&s)));
    let one = |a: &str| {
        let end = if sound.is_empty() { "/>".into() } else { format!(">{sound}</presentation:event-listener>") };
        format!("<office:event-listeners><presentation:event-listener script:event-name=\"dom:click\"{tip}{ways} presentation:action=\"{a}{end}</office:event-listeners>")
    };
    match split(link).0 {
        NOTHING => return one("sound\""),
        l => {
            // Only one that was so: LibreOffice would run what PowerPoint asks about.
            if let Some(f) = l.strip_prefix(PROGRAM).filter(|_| p.from_odf) {
                return one(&format!("execute\" xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"new\" xlink:actuate=\"onRequest\"", xml_escape(&odf_file(f))));
            }
        }
    }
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
    if let Some(d) = name.strip_prefix(&DO[1..]) {
        let l = format!("#{d}");
        return (l == NOTHING || odd(&l) && l.split_once(':').is_some_and(|x| told(x.1))).then_some(l);
    }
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
fn clicked(l: &El) -> Option<&El> {
    l.all_items("presentation:event-listener").find(|l| l.attr("script:event-name").is_some_and(|n| n.ends_with("click")))
}
/// What a click on a shape does, from its event listeners.
pub fn from_listeners(e: &El, pages: &[String]) -> Option<String> {
    let l = clicked(e.child("office:event-listeners")?)?;
    let link = match l.attr("presentation:action")? {
        "show" => from_href(l.attr("xlink:href")?, pages),
        "execute" => {
            let f = super::media::unhref(l.attr("xlink:href")?);
            Some(f.strip_prefix("../").or_else(|| f.strip_prefix("file:///").filter(|f| f.as_bytes().get(1) == Some(&b':'))).or_else(|| f.strip_prefix("file://")).unwrap_or(&f)).filter(|f| told(f)).map(|f| format!("{PROGRAM}{f}"))
        }
        a => MOVES.iter().find(|m| m.1 == a).map(|m| format!("{SHOW}{}", m.0)),
    };
    link.map(|k| with_tip(k, l.attr("ro:tooltip")))
}
