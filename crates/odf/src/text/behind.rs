//! The pictures behind paragraphs, tables and cells. Word has none and they are not seen here, but
//! they go through the DOCX as one more file of it, and back to where they were in an ODT.
use super::dom::{xml_escape, E};
use super::model::Doc;
use std::fmt::Write;
use std::hash::{Hash, Hasher};

/// What says it among what is kept (`kept`): the picture, how it is placed and the colour that was under it.
pub const ATTR: &str = "ro:behind";
/// How those pictures are called in the DOCX.
const NAME: &str = "behind-";
const PLACED: [&str; 4] = ["style:repeat", "style:position", "style:filter-name", "draw:opacity"];
/// Most pictures of a document that go this way, and what all of them take.
pub const MOST: usize = 500;
const MAX_BYTES: usize = 64 << 20;

/// The element of a style that has one, if it has.
pub fn of(style: &E) -> Option<(&E, &E)> {
    let props = match style.attr("style:family")? {
        "paragraph" => "style:paragraph-properties",
        "table" => "style:table-properties",
        "table-cell" => "style:table-cell-properties",
        _ => return None,
    };
    let p = style.child(props)?;
    Some((p, p.child("style:background-image")?))
}
/// How the picture `m` of the document is called in the DOCX, where it is going to be. `None` if there are too many.
pub fn name(d: &mut Doc, m: usize) -> Option<String> {
    let (own, data) = d.media.get(m)?;
    let all: usize = d.behind.iter().filter_map(|b| d.media.get(b.1)).map(|m| m.1.len()).sum();
    if d.behind.len() >= MOST || all + data.len() > MAX_BYTES {
        return None;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    let name = format!("{NAME}{:016x}.{}", h.finish(), own.rsplit_once('.').map_or("png", |x| x.1));
    if !d.behind.iter().any(|b| b.0 == name) {
        d.behind.push((name.clone(), m));
    }
    Some(name)
}
/// What is kept of one: the picture, called `name`, and how it is.
pub fn keep(name: &str, props: &E, image: &E) -> String {
    let mut o = name.to_string();
    for k in PLACED {
        let _ = write!(o, "|{}", image.attr(k).filter(|v| v.len() < 60 && !v.contains('|')).unwrap_or(""));
    }
    let _ = write!(o, "|{}", under(props.attr("fo:background-color").and_then(super::odt_read::hex).as_deref()));
    o
}
fn under(color: Option<&str>) -> String {
    color.unwrap_or("").to_ascii_uppercase()
}
/// Whether a part of the DOCX is one of them, and how it is called.
pub fn is(part: &str) -> Option<&str> {
    part.strip_prefix("word/media/").filter(|n| n.starts_with(NAME))
}
/// Takes it out of the attributes that are going to be written: the picture and the element without it.
/// With another colour somebody has painted it since, and what they did would not be seen under a picture.
pub fn take(d: &Doc, attrs: &mut String, color: Option<Option<&str>>) -> Option<(usize, String)> {
    let v = super::kept::take(attrs, ATTR)?;
    let v = ooxml::xml::unescape(v.as_bytes()).into_owned();
    let mut v = v.split('|');
    let name = v.next()?;
    let m = d.behind.iter().find(|b| b.0 == name)?.1;
    let mut o = String::from(" xlink:type=\"simple\" xlink:actuate=\"onLoad\"");
    for k in PLACED {
        if let Some(x) = v.next().filter(|x| !x.is_empty()) {
            let _ = write!(o, " {k}=\"{}\"", xml_escape(x));
        }
    }
    let was = v.next().unwrap_or("");
    color.is_none_or(|c| under(c) == was).then_some((m, o))
}
