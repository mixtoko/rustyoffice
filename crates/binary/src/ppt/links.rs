//! What a click does and the comments of a slide (`ExHyperlinkContainer`, `InteractiveInfo`,
//! `Comment10Container`).
use super::{child, children};
use crate::reading::{i32_, u16_, u32_, utf16};
use crate::write::xml_escape;
use std::collections::HashMap;
use std::fmt::Write as _;

const MAX_COMMENTS: usize = 2000;
/// Longest address and longest comment.
const MAX_ADDRESS: usize = 4000;
const MAX_TEXT: usize = 20_000;

/// An `InteractiveInfoAtom`: the link it uses, what it does and where it jumps.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Click {
    id: u32,
    action: u8,
    jump: u8,
}
/// Of the container of a click; that of passing the mouse over (instance 1) is not taken.
pub(super) fn click(i: u16, d: &[u8]) -> Option<Click> {
    let a = child(d, 0x0FF3).filter(|a| i == 0 && a.len() >= 11)?;
    // Only what counts for its action: two that do the same are the same.
    let action = a[8];
    let c = Click { id: if action == 4 { u32_(a, 4) } else { 0 }, action, jump: if action == 3 { a[10] } else { 0 } };
    matches!(action, 1..=4 | 7).then_some(c)
}

fn text(d: &[u8], most: usize) -> String {
    let s = utf16(&d[..d.len().min(2 * most) & !1]);
    s.split('\0').next().unwrap_or("").to_string()
}
fn string(b: &[u8], instance: u16, most: usize) -> String {
    children(b).find(|r| r.1 == 0x0FBA && r.0 == instance).map(|r| text(r.2, most)).unwrap_or_default()
}

/// Address and place inside it of each link of the document.
pub(super) fn addresses(document: &[u8]) -> HashMap<u32, (String, String)> {
    let list = child(document, 0x0409).map(children).into_iter().flatten();
    list.filter(|r| r.1 == 0x0FD7).filter_map(|r| Some((u32_(child(r.2, 0x0FD3)?, 0), (string(r.2, 1, MAX_ADDRESS), string(r.2, 3, MAX_ADDRESS))))).collect()
}

/// The `a:hlinkClick` of a click. `slides` has the position of each slide by its identifier, and `rel`
/// adds a relationship (type and target) and gives its number. `Err` if it does what is not kept.
pub(super) fn xml(c: Click, links: &HashMap<u32, (String, String)>, slides: &HashMap<u32, usize>, rel: &mut dyn FnMut(&'static str, String) -> usize) -> Result<String, ()> {
    let jump = |name: &str| format!("<a:hlinkClick r:id=\"\" action=\"ppaction://hlinkshowjump?jump={name}\"/>");
    if c.action == 3 {
        return ["nextslide", "previousslide", "firstslide", "lastslide", "lastslideviewed", "endshow"].get((c.jump as usize).wrapping_sub(1)).map(|j| jump(j)).ok_or(());
    }
    let (address, place) = links.get(&c.id).filter(|_| c.action == 4).ok_or(())?;
    // As LibreOffice writes the moves of a show.
    if let Some(j) = address.strip_prefix("#action?jump=") {
        return ["nextslide", "previousslide", "firstslide", "lastslide", "lastslideviewed", "endshow"].iter().find(|k| **k == j).map(|j| jump(j)).ok_or(());
    }
    if address.is_empty() {
        // `identifier,number,title`.
        let mut n = place.split(',').map(|t| t.trim().parse::<u32>().ok());
        let (id, number) = (n.next().flatten(), n.next().flatten());
        let k = id.and_then(|i| slides.get(&i).copied()).or(number.and_then(|n| (n as usize).checked_sub(1))).filter(|k| *k < slides.len()).ok_or(())?;
        return Ok(format!("<a:hlinkClick r:id=\"rId{}\" action=\"ppaction://hlinksldjump\"/>", rel("slide", format!("../slides/slide{}.xml", k + 1))));
    }
    let whole = if place.is_empty() || address.contains('#') { address.clone() } else { format!("{address}#{place}") };
    if ooxml::is_safe_link(&whole) {
        return Ok(format!("<a:hlinkClick r:id=\"rId{}\"/>", rel("hyperlink", whole)));
    }
    if ooxml::is_file_link(address) {
        return Ok(format!("<a:hlinkClick r:id=\"rId{}\" action=\"ppaction://hlinkfile\"/>", rel("hyperlink", address.clone())));
    }
    Err(())
}

#[derive(Default)]
pub(crate) struct Comment {
    author: String,
    initials: String,
    text: String,
    date: String,
    at: (i32, i32),
}
/// From what PowerPoint 2002 and later add to a slide.
pub(super) fn comments(tags: &[u8]) -> Vec<Comment> {
    let one = |d: &[u8]| {
        let a = child(d, 0x2EE1).unwrap_or(&[]);
        let n = |k: usize| u16_(a, 4 + 2 * k);
        // Year, month, day of the week, day, hour, minute and second.
        let date = if (1..=12).contains(&n(1)) && (1..=31).contains(&n(3)) && n(0) <= 9999 && n(4) < 24 && n(5) < 60 && n(6) < 60 {
            format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", n(0), n(1), n(3), n(4), n(5), n(6))
        } else {
            String::new()
        };
        Comment { author: string(d, 0, 200), text: string(d, 1, MAX_TEXT).replace('\r', "\n"), initials: string(d, 2, 20), date, at: (i32_(a, 20).clamp(0, 100_000), i32_(a, 24).clamp(0, 100_000)) }
    };
    children(tags).filter(|r| r.1 == 0x2EE0).take(MAX_COMMENTS).map(|r| one(r.2)).collect()
}
/// Whether a slide has an animation: something inside the main sequence of its nodes of time.
pub(super) fn is_animated(tags: &[u8]) -> bool {
    child(tags, 0xF144).is_some_and(|root| children(root).any(|r| r.1 == 0xF144 && child(r.2, 0xF144).is_some()))
}

pub(super) const NS: &str = "xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
/// Name, initials and how many comments of each author, and their place by name.
#[derive(Default)]
pub(super) struct Authors {
    pub list: Vec<(String, String, usize)>,
    places: HashMap<String, usize>,
}
pub(super) fn comments_xml(header: &str, v: &[Comment], who: &mut Authors) -> String {
    let mut x = format!("{header}<p:cmLst {NS}>");
    for c in v {
        let k = *who.places.entry(c.author.clone()).or_insert(who.list.len());
        if k == who.list.len() {
            who.list.push((c.author.clone(), c.initials.clone(), 0));
        }
        who.list[k].2 += 1;
        let date = if c.date.is_empty() { String::new() } else { format!(" dt=\"{}\"", c.date) };
        let _ = write!(x, "<p:cm authorId=\"{k}\"{date} idx=\"{}\"><p:pos x=\"{}\" y=\"{}\"/><p:text>", who.list[k].2, c.at.0, c.at.1);
        xml_escape(&mut x, &c.text);
        x.push_str("</p:text></p:cm>");
    }
    x + "</p:cmLst>"
}
pub(super) fn authors_xml(header: &str, who: &Authors) -> String {
    let mut x = format!("{header}<p:cmAuthorLst {NS}>");
    for (k, (name, initials, last)) in who.list.iter().enumerate() {
        let _ = write!(x, "<p:cmAuthor id=\"{k}\" name=\"");
        xml_escape(&mut x, name);
        x.push_str("\" initials=\"");
        xml_escape(&mut x, initials);
        let _ = write!(x, "\" lastIdx=\"{last}\" clrIdx=\"{k}\"/>");
    }
    x + "</p:cmAuthorLst>"
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(instance: u16, kind: u16, d: &[u8]) -> Vec<u8> {
        let mut v = (instance << 4 | if matches!(kind, 0x0FF2 | 0x0FD7 | 0x0409 | 0x2EE0 | 0xF144) { 15 } else { 0 }).to_le_bytes().to_vec();
        v.extend(kind.to_le_bytes());
        v.extend((d.len() as u32).to_le_bytes());
        v.extend(d);
        v
    }
    fn wide(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }
    fn action(id: u32, action: u8, jump: u8) -> Vec<u8> {
        let mut a = vec![0; 16];
        a[4..8].copy_from_slice(&id.to_le_bytes());
        (a[8], a[10]) = (action, jump);
        record(0, 0x0FF3, &a)
    }
    #[test]
    fn links_to_the_web_to_slides_and_moves() {
        let link = |id: u32, i: u16, t: &str| record(0, 0x0FD7, &[record(0, 0x0FD3, &id.to_le_bytes()), record(i, 0x0FBA, &wide(t))].concat());
        let all = record(0, 0x0409, &[link(1, 1, "https://example.com/"), link(2, 3, "300,2,Title"), link(3, 1, "javascript:x()"), link(4, 1, "#action?jump=endshow")].concat());
        let links = addresses(&all);
        let mut rels = vec![];
        let mut go = |d: Vec<u8>| xml(click(0, &d).unwrap(), &links, &[(299, 0), (300, 1)].into(), &mut |k, t| { rels.push((k, t)); rels.len() });
        assert_eq!(go(action(1, 4, 0)).unwrap(), "<a:hlinkClick r:id=\"rId1\"/>");
        assert!(go(action(2, 4, 0)).unwrap().contains("rId2\" action=\"ppaction://hlinksldjump\""));
        assert!(go(action(4, 4, 0)).unwrap().contains("jump=endshow"));
        assert!(go(action(0, 3, 1)).unwrap().contains("jump=nextslide"));
        // Macros, addresses that are not safe and links that are not there.
        assert!(go(action(0, 1, 0)).is_err() && go(action(3, 4, 0)).is_err() && go(action(9, 4, 0)).is_err());
        assert_eq!(rels, [("hyperlink", "https://example.com/".to_string()), ("slide", "../slides/slide2.xml".to_string())]);
        assert_eq!((click(0, &action(1, 4, 7)), click(0, &action(5, 3, 1))), (click(0, &action(1, 4, 0)), click(0, &action(0, 3, 1))));
        assert_eq!((click(0, &action(0, 0, 0)), click(1, &action(1, 4, 0)), click(0, &[1, 2])), (None, None, None));
    }
    #[test]
    fn comments_with_their_author_and_date() {
        let mut a = vec![0; 28];
        for (k, v) in [2026u16, 12, 3, 23, 9, 5, 7].iter().enumerate() {
            a[4 + 2 * k..6 + 2 * k].copy_from_slice(&v.to_le_bytes());
        }
        a[20] = 10;
        let c = record(0, 0x2EE0, &[record(0, 0x0FBA, &wide("Ann & Co")), record(1, 0x0FBA, &wide("Look")), record(2, 0x0FBA, &wide("A")), record(0, 0x2EE1, &a)].concat());
        let v = comments(&[c.clone(), record(0, 0x2EE0, &[])].concat());
        let mut who = Authors::default();
        let x = comments_xml("", &v, &mut who);
        assert!(x.contains("<p:cm authorId=\"0\" dt=\"2026-12-23T09:05:07\" idx=\"1\"><p:pos x=\"10\" y=\"0\"/><p:text>Look</p:text>"), "{x}");
        assert!(authors_xml("", &who).contains("name=\"Ann &amp; Co\" initials=\"A\" lastIdx=\"1\"") && v.len() == 2);
    }
    #[test]
    fn an_empty_sequence_is_no_animation() {
        let node = |d: &[u8]| record(0, 0xF144, d);
        assert!(!is_animated(&node(&node(&[]))) && is_animated(&node(&node(&node(&[])))) && !is_animated(&[]));
    }
}
