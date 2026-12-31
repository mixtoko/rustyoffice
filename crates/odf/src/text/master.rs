//! Master documents (`.odm`): a text with sections that are other files, its chapters. Here only
//! what the master says; the files are read, and put in their places, by who opens it.
use super::dom::{self, E, H};
use super::*;
use ooxml::tree::{Child, Elem, Tree};

const MIME: &[u8] = b"application/vnd.oasis.opendocument.text-master";
/// Around the number of a chapter, in the paragraph that is left in its place.
const MARK: [char; 2] = ['\u{F8E0}', '\u{F8E1}'];

/// A chapter of a master document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chapter {
    /// As it is written: from outside, and not to be trusted.
    pub href: String,
    /// Only a section of that file.
    pub part: bool,
}
/// Whether a file is a master document. The standard puts its kind in the first bytes, which are
/// enough; only an odd file, given whole, is opened to look for it.
pub fn is_master(b: &[u8]) -> bool {
    if b.starts_with(b"PK\x03\x04") && (b.get(30..38) != Some(b"mimetype") || b.get(8..10) != Some(&[0, 0])) {
        return ooxml::Package::from_bytes(b.to_vec()).is_ok_and(|mut q| q.part("mimetype").is_ok_and(|m| m.trim_ascii_start().starts_with(MIME)));
    }
    b.starts_with(b"PK\x03\x04") && b.get(30..38) == Some(b"mimetype") && b.get(28..30).is_some_and(|n| b.get(38 + u16::from_le_bytes([n[0], n[1]]) as usize..).is_some_and(|b| b.starts_with(MIME)))
}
/// The text of the paragraph that marks the place of a chapter.
pub fn chapter_mark(k: usize) -> String {
    format!("{}{k}{}", MARK[0], MARK[1])
}
/// Goes through the linked sections in order, without looking inside them.
fn linked(e: &mut E, f: &mut dyn FnMut(&mut E)) {
    for h in &mut e.h {
        if let H::E(x) = h {
            if x.is("text:section") && x.child("text:section-source").is_some() {
                f(x);
            } else {
                linked(x, f);
            }
        }
    }
}
/// The chapters of a master document, in order.
pub fn chapters(b: &[u8]) -> Result<Vec<Chapter>, String> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let mut root = dom::read(&q.part("content.xml").map_err(|e| e.to_string())?)?;
    let mut v = vec![];
    linked(&mut root, &mut |x| {
        if let Some(s) = x.child("text:section-source") {
            let a = |k: &str| s.attr(k).unwrap_or("").trim().to_string();
            v.push(Chapter { href: a("xlink:href"), part: !a("text:section-name").is_empty() });
        }
    });
    Ok(v)
}
/// The master as DOCX: a paragraph with `chapter_mark` for each chapter there is a file for, and
/// for the others what the master itself keeps of them.
pub fn master_to_docx(b: &[u8], found: &[bool]) -> ConvResult {
    let mut k = 0;
    let doc = odt_read::read_changed(b, &mut |root| {
        linked(root, &mut |x| {
            if found.get(k) == Some(&true) {
                *x = E { n: "text:p".into(), a: vec![], h: vec![H::T(chapter_mark(k))] };
            } else {
                x.h.retain(|h| !matches!(h, H::E(s) if s.is("text:section-source")));
            }
            k += 1;
        })
    })?;
    let bytes = docx_write::write(&doc)?;
    Ok(Converted { bytes, warnings: doc.warnings })
}

// ---------- Making and changing one ----------

/// What the body of a master has, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Chapter(Chapter),
    /// Text of its own, by how it begins.
    Text(String),
}
/// A piece of the new master: one it had, or another file by its address and the name of its section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Put {
    Old(usize),
    New { href: String, name: String },
}
const XLINK: &str = "http://www.w3.org/1999/xlink";
/// Before the content of a text, and not part of it.
const BEFORE: [&str; 13] = ["text:tracked-changes", "text:variable-decls", "text:sequence-decls", "text:user-field-decls", "text:dde-connection-decls", "text:alphabetical-index-auto-mark-file", "office:forms", "office:event-listeners", "table:calculation-settings", "table:content-validations", "table:label-ranges", "office:scripts", "text:page-sequence"];

fn body(t: &mut Elem) -> Option<&mut Elem> {
    t.child_mut("body")?.child_mut("text")
}
fn is_link(e: &Elem) -> bool {
    &*e.name == "text:section" && e.child("section-source").is_some()
}
/// The pieces of the children of the body: the first one is what goes before all of them.
fn cut(v: Vec<Child>) -> (Vec<Child>, Vec<Vec<Child>>) {
    let (mut before, mut pieces, mut own) = (vec![], Vec::<Vec<Child>>::new(), false);
    for h in v {
        match &h {
            Child::E(e) if is_link(e) => {
                pieces.push(vec![h]);
                own = false;
            }
            Child::E(e) if pieces.is_empty() && BEFORE.contains(&&*e.name) => before.push(h),
            // An empty paragraph goes with the chapter it follows.
            Child::E(e) if !own && !pieces.is_empty() && &*e.name == "text:p" && e.children.is_empty() => pieces.last_mut().expect("there is one").push(h),
            Child::T(_) => pieces.last_mut().unwrap_or(&mut before).push(h),
            _ if own => pieces.last_mut().expect("there is one").push(h),
            _ => {
                pieces.push(vec![h]);
                own = true;
            }
        }
    }
    (before, pieces)
}
fn content(b: &[u8]) -> Result<Tree, String> {
    Tree::read(&crate::repack::part(b, "content.xml")?).map_err(|e| e.to_string())
}
/// How an element of the body begins, as it is read: its paragraphs and its tabs are apart, and how an
/// index is made is not text.
fn beginning(e: &Elem, o: &mut String) {
    if o.len() >= 200 || e.name.ends_with("-source") {
        return;
    }
    if matches!(&*e.name, "text:p" | "text:h" | "text:tab" | "text:s" | "text:line-break") {
        o.push(' ');
    }
    for h in &e.children {
        match h {
            Child::T(t) => o.push_str(&ooxml::xml::unescape(t.as_bytes())),
            Child::E(e) => beginning(e, o),
        }
    }
}
/// What a master has.
pub fn pieces(b: &[u8]) -> Result<Vec<Piece>, String> {
    let mut t = content(b)?;
    let v = body(&mut t.root).map(|b| std::mem::take(&mut b.children)).ok_or("El documento no tiene texto.")?;
    let of = |v: &Vec<Child>| {
        if let Some(s) = v.iter().find_map(|h| if let Child::E(e) = h { e.child("section-source").filter(|_| is_link(e)) } else { None }) {
            let a = |k: &str| s.attr(k).unwrap_or_default().trim().to_string();
            return Piece::Chapter(Chapter { href: a("href"), part: !a("section-name").is_empty() });
        }
        let mut text = String::new();
        for h in v {
            if let Child::E(e) = h {
                beginning(e, &mut text);
                text.push(' ');
            }
        }
        Piece::Text(text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect())
    };
    Ok(cut(v).1.iter().map(of).collect())
}
/// A master, or a text that becomes one, with these pieces in this order. The rest is as it was.
pub fn arranged(b: &[u8], new: &[Put]) -> Result<Vec<u8>, String> {
    let mut t = content(b)?;
    let mut names = std::collections::HashSet::new();
    t.root.walk(&mut |e| {
        if &*e.name == "text:section" {
            names.extend(e.attr("name"));
        }
    });
    if t.root.attr("xmlns:xlink").is_none() {
        t.root.set_attr("xmlns:xlink", XLINK);
    }
    let old = body(&mut t.root).map(|b| std::mem::take(&mut b.children)).ok_or("El documento no tiene texto.")?;
    let (mut all, pieces) = cut(old);
    let mut pieces: Vec<Option<Vec<Child>>> = pieces.into_iter().map(Some).collect();
    for p in new {
        match p {
            Put::Old(i) => all.extend(pieces.get_mut(*i).and_then(Option::take).ok_or("El documento maestro ha cambiado.")?),
            Put::New { href, name } => {
                let one = (1..).map(|n| if n == 1 { name.clone() } else { format!("{name} ({n})") }).find(|n| !names.contains(n)).unwrap_or_default();
                let mut s = t.new("text:section");
                s.set_attr("text:name", &one);
                s.set_attr("text:protected", "true");
                let mut source = t.new("text:section-source");
                for (k, v) in [("xlink:type", "simple"), ("xlink:href", href), ("text:filter-name", "writer8")] {
                    source.set_attr(k, v);
                }
                s.children.push(Child::E(source));
                all.push(Child::E(s));
                names.insert(one);
            }
        }
    }
    if !all.iter().any(|h| matches!(h, Child::E(e) if !BEFORE.contains(&&*e.name))) {
        all.push(Child::E(t.new("text:p")));
    }
    if let Some(b) = body(&mut t.root) {
        b.children = all;
        b.set_attr("text:global", "true");
    }
    crate::repack::repack(b, vec![("content.xml".into(), "text/xml", Some(t.write()))], Some(&String::from_utf8_lossy(MIME)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(body: &str) -> Vec<u8> {
        let mut q = ooxml::Package::from_bytes(super::super::tests::odt("", "", body, "")).unwrap();
        q.set("META-INF/manifest.xml", b"<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/></manifest:manifest>".to_vec());
        q.write().unwrap()
    }
    fn master(body: &str) -> Vec<u8> {
        let mut q = ooxml::Package::from_bytes(text(body)).unwrap();
        q.set("mimetype", MIME.to_vec());
        let parts: Vec<(String, Vec<u8>)> = std::iter::once("mimetype".to_string()).chain(q.names().filter(|n| *n != "mimetype").map(String::from).collect::<Vec<_>>()).map(|n| (n.replace("meta-inf", "META-INF"), q.part(&n).unwrap())).collect();
        zip(parts, true).unwrap()
    }
    #[test]
    fn chapters_and_their_places() {
        let s = |href: &str, more: &str, text: &str| format!("<text:section text:name=\"{href}\" text:protected=\"true\"><text:section-source xlink:href=\"{href}\"{more}/>{text}</text:section>");
        let body = format!("<text:p>Title</text:p>{}<text:p>between</text:p>{}{}", s("../a.odt", "", "<text:p>old</text:p>"), s("../b.odt", "", "<text:p>kept</text:p>"), s("../c.odt", " text:section-name=\"X\"", ""));
        let b = master(&body);
        assert!(is_master(&b) && !is_master(&super::super::tests::odt("", "", &body, "")) && !is_master(b"PK\x03\x04"));
        assert_eq!(crate::kind(&b), Some(crate::Kind::Text));
        let v = chapters(&b).unwrap();
        assert_eq!(v.iter().map(|c| (c.href.as_str(), c.part)).collect::<Vec<_>>(), [("../a.odt", false), ("../b.odt", false), ("../c.odt", true)]);
        let r = master_to_docx(&b, &[true, false, false]).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let x = String::from_utf8(ooxml::Package::from_bytes(r.bytes).unwrap().part("word/document.xml").unwrap()).unwrap();
        assert!(x.contains(&chapter_mark(0)) && !x.contains("old") && x.contains("kept") && x.contains("between"), "{x}");
    }
    /// Its paragraphs are not run together, and the names of the entries of an index are not text.
    #[test]
    fn its_own_text_is_told_as_it_is_read() {
        let index = "<text:table-of-content><text:table-of-content-source><text:index-title-template>Index</text:index-title-template></text:table-of-content-source><text:index-body><text:index-title><text:p>Index</text:p></text:index-title><text:p><text:a>One<text:tab/>3</text:a></text:p><text:p>Two</text:p></text:index-body></text:table-of-content>";
        let b = master(&format!("<text:p>The <text:span>water</text:span> cycle</text:p>{index}"));
        assert_eq!(pieces(&b).unwrap(), [Piece::Text("The water cycle Index One 3 Two".into())]);
    }
    #[test]
    fn arranged_and_made() {
        let s = |n: &str| format!("<text:section text:name=\"{n}\"><text:section-source xlink:href=\"../{n}.odt\"/></text:section>");
        let b = master(&format!("<text:sequence-decls/><text:p>Title</text:p><text:p/>{}<text:p/>{}<text:p>between &amp; <text:span>more</text:span></text:p>", s("a"), s("b")));
        let c = |h: &str| Piece::Chapter(Chapter { href: format!("../{h}.odt"), part: false });
        let own = |t: &str| Piece::Text(t.into());
        assert_eq!(pieces(&b).unwrap(), [own("Title"), c("a"), c("b"), own("between & more")]);
        let new = |h: &str| Put::New { href: format!("../{h}.odt"), name: "b".into() };
        let r = arranged(&b, &[new("x"), Put::Old(2), Put::Old(0), Put::Old(1), new("<&\"")]).unwrap();
        assert!(is_master(&r));
        assert_eq!(pieces(&r).unwrap(), [c("x"), c("b"), own("Title"), c("a"), c("<&\"")]);
        let x = String::from_utf8(ooxml::Package::from_bytes(r.clone()).unwrap().part("content.xml").unwrap()).unwrap();
        assert!(x.contains("<office:text text:global=\"true\"><text:sequence-decls/><text:section text:name=\"b (2)\"") && x.contains("text:name=\"b (3)\"") && !x.contains("between"), "{x}");
        // The same twice, or one there is not.
        assert!(arranged(&b, &[Put::Old(0), Put::Old(0)]).is_err() && arranged(&b, &[Put::Old(9)]).is_err());
        // From a text, and with nothing left.
        let r = arranged(&text("<text:p>x</text:p>"), &[]).unwrap();
        assert!(is_master(&r) && pieces(&r).unwrap().len() == 1);
    }
}
