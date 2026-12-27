//! Comments on slides: `office:annotation` and the comments part of PPTX.
use super::dom::{xml_escape, El};
use super::model::Emu;
use ooxml::xml::Node;
use ooxml::light_sort::LightSort as _;
use std::fmt::Write as _;

const MAX: usize = 2000;
const MAX_TEXT: usize = 20_000;
/// EMU in each unit of the position of a comment in PPTX (576 to the inch).
const UNIT: f64 = 914_400. / 576.;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    pub author: String,
    pub initials: String,
    pub date: String,
    pub text: String,
    pub at: (Emu, Emu),
    /// Its conversation is over.
    pub resolved: bool,
    /// It answers the last one before it that does not. OpenDocument has no way to say it.
    pub answer: bool,
}
/// What says it here.
const ANSWER: &str = "ro:answer";
/// How PowerPoint 2013 says which one a classic comment answers.
const THREADS: (&str, &str) = ("{C676402C-5697-4E1C-873F-D02D1690AC5C}", "http://schemas.microsoft.com/office/powerpoint/2012/main");
/// The place in a classic list of the one that each comment answers, or its own.
fn answered(all: &[&Node]) -> Vec<usize> {
    let name = |n: &Node| Some((n.attr("authorId")?.to_string(), n.attr("idx")?.to_string()));
    let mut places = std::collections::HashMap::new();
    for (k, c) in all.iter().enumerate() {
        if let Some(n) = name(c) {
            places.entry(n).or_insert(k);
        }
    }
    let parent = |c: &Node| {
        let info = c.child("extLst")?.all_items("ext").find_map(|e| e.child("threadingInfo"))?;
        places.get(&name(info.child("parentCm")?)?).copied()
    };
    let up: Vec<usize> = all.iter().enumerate().map(|(k, c)| parent(c).unwrap_or(k)).collect();
    // What goes round in circles answers nobody.
    (0..up.len()).map(|k| std::iter::successors(Some(k), |k| Some(up[*k])).take(8).find(|k| up[*k] == *k).unwrap_or(k)).collect()
}
/// Id, name and initials of each author.
pub type Authors = Vec<(String, String, String)>;

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}
pub fn authors(n: &Node) -> Authors {
    n.children.iter().take(10_000).filter_map(|a| Some((a.attr("id")?.into(), a.attr("name").unwrap_or_default().into(), a.attr("initials").unwrap_or_default().into()))).collect()
}
/// The comments of a part: the classic ones, or the conversations of newer programs, which
/// become one comment after another.
pub fn from_pptx(n: &Node, who: &Authors) -> Vec<Comment> {
    // The classic ones have nowhere to say it.
    let own = |c: &Node| c.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(super::extras::URI))).and_then(|e| e.child("odf")).is_some_and(|e| e.attr("resolved") == Some("1"));
    // The newer ones are dated in universal time, and measure in EMU.
    let one = |c: &Node, newer: bool| {
        let a = who.iter().find(|a| Some(a.0.as_str()) == c.attr("authorId"));
        let text = match c.child("text") {
            Some(t) => t.text.clone(),
            None => {
                let ps = c.child("txBody").into_iter().flat_map(|t| t.all_items("p"));
                ps.map(|p| p.all_items("r").filter_map(|r| r.child("t")).map(|t| t.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")
            }
        };
        let pos = |k: &str| (c.child("pos").and_then(|p| p.num::<f64>(k)).filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., if newer { 1e5 * UNIT } else { 1e5 }) * if newer { 1. } else { UNIT }) as Emu;
        let date = cut(c.attr("dt").or(c.attr("created")).unwrap_or_default(), 40);
        Comment { author: a.map_or(String::new(), |a| cut(&a.1, 200)), initials: a.map_or(String::new(), |a| cut(&a.2, 20)), date: if newer { ooxml::when::to_local(&date) } else { date }, text: cut(&text, MAX_TEXT), at: (pos("x"), pos("y")), resolved: matches!(c.attr("status"), Some("resolved" | "closed")) || own(c), answer: false }
    };
    let all: Vec<&Node> = n.all_items("cm").take(MAX).collect();
    if all.iter().all(|c| c.attr("id").is_none()) {
        // Each answer goes after the one it is for.
        let first = answered(&all);
        let mut order: Vec<usize> = (0..all.len()).collect();
        order.light_sort_by_key(|k| (first[*k], first[*k] != *k, *k));
        return order.into_iter().map(|k| Comment { answer: first[k] != k, ..one(all[k], false) }).collect();
    }
    let mut v = vec![];
    for c in all {
        let newer = c.attr("id").is_some();
        let mut first = one(c, newer);
        // That of a text is measured from its object.
        if ["deMkLst", "txMkLst", "tcMkLst", "tblMkLst"].iter().any(|n| c.child(n).is_some()) {
            first.at = (0, 0);
        }
        let (resolved, at) = (first.resolved, first.at);
        v.push(first);
        // An answer has no state of its own, and is where the first one.
        v.extend(c.child("replyLst").into_iter().flat_map(|l| l.all_items("reply")).take(MAX).map(|r| Comment { resolved, at, answer: true, ..one(r, true) }));
    }
    v.truncate(MAX);
    v
}
pub fn to_odf(v: &[Comment]) -> String {
    let mut o = String::new();
    for c in v {
        let cm = |v: Emu| format!("{:.3}cm", v as f64 / 360_000.);
        let answer = if c.answer { format!(" {ANSWER}=\"true\"") } else { String::new() };
        let _ = write!(o, "<office:annotation svg:x=\"{}\" svg:y=\"{}\"{}{answer}><dc:creator>{}</dc:creator>", cm(c.at.0), cm(c.at.1), if c.resolved { " loext:resolved=\"true\"" } else { "" }, xml_escape(&c.author));
        if !c.date.is_empty() {
            let _ = write!(o, "<dc:date>{}</dc:date>", xml_escape(&c.date));
        }
        if !c.initials.is_empty() {
            let _ = write!(o, "<meta:creator-initials>{}</meta:creator-initials>", xml_escape(&c.initials));
        }
        for p in c.text.split('\n') {
            let _ = write!(o, "<text:p>{}</text:p>", xml_escape(p));
        }
        o += "</office:annotation>";
    }
    o
}
pub fn from_odf(page: &El) -> Vec<Comment> {
    // LibreOffice puts them in a namespace of its own.
    let mut v: Vec<Comment> = page.elems()
        .filter(|e| matches!(&*e.n, "office:annotation" | "officeooo:annotation"))
        .take(MAX)
        .map(|a| {
            let one = |k: &str| a.child(k).map(|e| e.text().trim().to_string()).unwrap_or_default();
            let at = |k: &str| a.attr(k).and_then(super::read_odp::length).unwrap_or(0).clamp(0, 51_206_400);
            let mut text = vec![];
            lines(a, &mut text, 0);
            let author = cut(&one("dc:creator"), 200);
            let initials = ["meta:creator-initials", "loext:sender-initials"].map(one).into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| author.split_whitespace().filter_map(|w| w.chars().next()).take(3).collect());
            Comment { initials: cut(&initials, 20), date: cut(&one("dc:date"), 40), text: cut(&text.join("\n"), MAX_TEXT), at: (at("svg:x"), at("svg:y")), author, resolved: a.attr("loext:resolved") == Some("true"), answer: a.attr(ANSWER) == Some("true") }
        })
        .collect();
    // The first one has nobody to answer.
    if let Some(c) = v.first_mut() {
        c.answer = false;
    }
    v
}
fn lines(e: &El, o: &mut Vec<String>, depth: usize) {
    if depth > 10 {
        return;
    }
    for c in e.elems().take(1000) {
        match &*c.n {
            "text:p" | "text:h" => o.push(c.text()),
            "text:list" | "text:list-item" => lines(c, o, depth + 1),
            _ => {}
        }
    }
}
/// The authors part of a presentation and the comments part of each slide that has some.
pub fn to_pptx<'a>(slides: impl Iterator<Item = &'a [Comment]>) -> (String, Vec<Option<String>>) {
    const NS: &str = "xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
    const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let mut who: Vec<(&str, &str, usize)> = vec![];
    let mut parts = vec![];
    for v in slides {
        if v.is_empty() {
            parts.push(None);
            continue;
        }
        let mut x = format!("{HEADER}<p:cmLst {NS}>");
        // The one that the answers after it are for.
        let mut first = None;
        for c in v {
            let k = who.iter().position(|w| w.0 == c.author).unwrap_or_else(|| {
                who.push((&c.author, &c.initials, 0));
                who.len() - 1
            });
            who[k].2 += 1;
            let date = if c.date.is_empty() { String::new() } else { format!(" dt=\"{}\"", xml_escape(&c.date)) };
            let at = |v: Emu| (v as f64 / UNIT).round() as i64;
            let mut ext = if c.resolved { super::extras::ext(" resolved=\"1\"") } else { String::new() };
            match first.filter(|_| c.answer) {
                Some((k, idx)) => {
                    let of = format!("<p:ext uri=\"{}\"><p15:threadingInfo xmlns:p15=\"{}\"><p15:parentCm authorId=\"{k}\" idx=\"{idx}\"/></p15:threadingInfo></p:ext>", THREADS.0, THREADS.1);
                    ext = if ext.is_empty() { format!("<p:extLst>{of}</p:extLst>") } else { ext.replacen("<p:extLst>", &format!("<p:extLst>{of}"), 1) };
                }
                None => first = Some((k, who[k].2)),
            }
            let _ = write!(x, "<p:cm authorId=\"{k}\"{date} idx=\"{}\"><p:pos x=\"{}\" y=\"{}\"/><p:text>{}</p:text>{}</p:cm>", who[k].2, at(c.at.0), at(c.at.1), xml_escape(&c.text), ext);
        }
        parts.push(Some(x + "</p:cmLst>"));
    }
    let mut a = String::new();
    for (k, (name, initials, last)) in who.iter().enumerate() {
        let _ = write!(a, "<p:cmAuthor id=\"{k}\" name=\"{}\" initials=\"{}\" lastIdx=\"{last}\" clrIdx=\"{k}\"/>", xml_escape(name), xml_escape(initials));
    }
    (if a.is_empty() { a } else { format!("{HEADER}<p:cmAuthorLst {NS}>{a}</p:cmAuthorLst>") }, parts)
}
