//! Personal data taken out of a package of either kind on saving, as LibreOffice and Office do:
//! who wrote it and who saved it last, the names (and, if wanted, the dates) of comments and tracked
//! changes, accounts, and paths of folders. Each person becomes `Author1`, `Author2`… all over the
//! file, so that who says what is still known. Everything else stays byte for byte. What is
//! written in the document itself (a signature, a field with the name) is not touched, nor pictures, the
//! dates of the file, the properties of the user, the printer, or the paths of links and of the data of a merge.
use crate::xml::unescape;
use crate::Package;
use std::collections::BTreeMap;

/// The date that LibreOffice gives to what cannot go without one.
const NO_DATE: &str = "1970-01-01T00:00:00";
/// Documents inside others, and versions.
const DEPTH: usize = 2;

/// Whether the file itself asks for it on every saving, and then whether with the dates too.
pub fn asked(q: &mut Package) -> Option<bool> {
    let on = |v: Option<&str>| !matches!(v, Some("0" | "false" | "off"));
    let mut root = |p: &str| q.exists(p).then(|| q.xml(p).ok()).flatten();
    if let Some(n) = root("word/settings.xml") {
        let has = |k: &str| n.child(k).is_some_and(|x| on(x.attr("val")));
        return has("removePersonalInformation").then(|| has("removeDateAndTime"));
    }
    let set = match root("xl/workbook.xml") {
        Some(n) => n.child("workbookPr").and_then(|x| x.attr("filterPrivacy")).map(str::to_string),
        None => root("ppt/presentation.xml")?.attr("removePersonalInfoOnSave").map(str::to_string),
    };
    set.filter(|v| on(Some(v))).map(|_| false)
}

/// Takes them out. `dates`: those of comments and changes too. If a part cannot be read, its name.
pub fn remove(b: Vec<u8>, dates: bool) -> Result<Vec<u8>, String> {
    let mut who = Names { dates, ..Default::default() };
    Ok(inside(&b, &mut who, DEPTH)?.unwrap_or(b))
}
/// `None`: there is nothing to take out.
fn inside(b: &[u8], who: &mut Names, depth: usize) -> Result<Option<Vec<u8>>, String> {
    let mut q = Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let names: Vec<String> = q.names().map(str::to_string).collect();
    let mut changed = false;
    for n in names {
        let low = n.to_ascii_lowercase();
        let new = if low.ends_with(".xml") || low.ends_with(".rels") {
            let part = q.shared(&n).map_err(|e| format!("{n}: {e}"))?;
            if !WORTH.iter().any(|w| memchr::memmem::find(&part, w.as_bytes()).is_some()) {
                continue;
            }
            let x = std::str::from_utf8(&part).map_err(|_| n.clone())?;
            rewritten(x, who).ok_or_else(|| n.clone())?.map(String::into_bytes)
        } else if depth > 0 && (low.starts_with("versions/") || low.rsplit_once('.').is_some_and(|e| matches!(e.1, "docx" | "docm" | "xlsx" | "xlsm" | "pptx" | "pptm" | "odt" | "ods" | "odp" | "odg"))) {
            // One that cannot be read (with a password, say) is not known to have any.
            let part = q.part(&n).map_err(|e| format!("{n}: {e}"))?;
            if !part.starts_with(b"PK") {
                continue;
            }
            inside(&part, who, depth - 1)?
        } else {
            None
        };
        if let Some(new) = new {
            q.set(&n, new);
            changed = true;
        }
    }
    if !changed {
        return Ok(None);
    }
    q.write().map(Some).map_err(|e| e.to_string())
}

/// A part with none of these has nothing to look at.
const WORTH: [&str; 13] = ["uthor", "reator", "lastModifiedBy", "document-meta", "extended-properties", "personList", "ThreadedComments", "dateUtc", "userName", "userInfo", "absPath", "attachedTemplate", "cmLst"];

#[derive(Default)]
struct Names {
    known: BTreeMap<String, usize>,
    dates: bool,
}
impl Names {
    /// The name that goes in place of that one, as it is in the file. `None`: it stays.
    fn of(&mut self, raw: &str) -> Option<String> {
        let name = unescape(raw.as_bytes());
        let name = name.trim();
        // Nobody, one already taken out, and the mark that Excel puts in the notes of a thread.
        if name.is_empty() || name.starts_with("tc={") || name.strip_prefix("Author").is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        let n = self.known.len() + 1;
        Some(format!("Author{}", self.known.entry(name.to_string()).or_insert(n)))
    }
}

struct Attr<'a> {
    name: &'a str,
    value: &'a str,
    /// From the space before it to its last quote.
    all: (usize, usize),
}
fn local(n: &str) -> &str {
    n.rsplit(':').next().unwrap_or(n)
}
/// Name and attributes of the start tag `x[a..end]`.
fn tag(x: &str, a: usize, end: usize) -> Option<(&str, Vec<Attr<'_>>)> {
    let b = x.as_bytes();
    let stop = |i: usize| i >= end - 1 || b[i] == b'/';
    let mut i = a + 1;
    while !stop(i) && !b[i].is_ascii_whitespace() {
        i += 1;
    }
    let (name, mut attrs) = (&x[a + 1..i], vec![]);
    loop {
        let from = i;
        while !stop(i) && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if stop(i) {
            return Some((name, attrs));
        }
        let eq = i + memchr::memchr(b'=', &b[i..end])?;
        let mut q = eq + 1;
        while b.get(q)?.is_ascii_whitespace() {
            q += 1;
        }
        let quote = *b.get(q).filter(|c| matches!(c, b'"' | b'\''))?;
        let close = q + 1 + memchr::memchr(quote, &b[q + 1..end])?;
        attrs.push(Attr { name: x[i..eq].trim_end(), value: &x[q + 1..close], all: (from, close + 1) });
        i = close + 1;
    }
}
/// Where the start tag at `a` ends: a `>` may be inside a value.
fn end_of_tag(b: &[u8], a: usize) -> Option<usize> {
    let mut i = a + 1;
    loop {
        i += memchr::memchr3(b'>', b'"', b'\'', b.get(i..)?)?;
        if b[i] == b'>' {
            return Some(i + 1);
        }
        i += 1 + memchr::memchr(b[i], &b[i + 1..])? + 1;
    }
}

enum Do {
    Nothing,
    /// Takes the element out, with all it has.
    Drop,
    /// What it has, by this.
    Text(String),
    /// These attributes by other values, or out.
    Attrs(Vec<(usize, Option<String>)>),
}
/// What a part is, by its root.
#[derive(Clone, Copy, PartialEq)]
enum Root {
    Core,
    App,
    Meta,
    Odf,
    Word,
    Notes,
    Threads,
    People,
    SlideAuthors,
    SlideComments,
    Workbook,
    Revisions,
    Track,
    Rels,
}
fn root_of(name: &str, attrs: &[Attr]) -> Option<Root> {
    let ns = |s: &str| attrs.iter().any(|a| a.name.starts_with("xmlns") && a.value.contains(s));
    Some(match local(name) {
        "coreProperties" => Root::Core,
        "Properties" if ns("extended") => Root::App,
        "document-meta" => Root::Meta,
        "Relationships" => Root::Rels,
        "ThreadedComments" => Root::Threads,
        "personList" => Root::People,
        "cmAuthorLst" | "authorLst" => Root::SlideAuthors,
        "cmLst" => Root::SlideComments,
        "track" if ns("urn:rustyoffice:changes") => Root::Track,
        "workbook" => Root::Workbook,
        "headers" | "users" if ns("spreadsheetml") => Root::Revisions,
        _ if ns("wordprocessingml") || ns("/office/word/") => Root::Word,
        "comments" => Root::Notes,
        _ if ns("urn:oasis:names:tc:opendocument") => Root::Odf,
        _ => return None,
    })
}

/// What to do with an element: `up` are the names of those it is in, and `text` what follows its tag.
fn what(root: Root, up: &[&str], name: &str, attrs: &[Attr], text: &str, who: &mut Names) -> Do {
    let n = local(name);
    let leaf = || text.split('<').next().unwrap_or("");
    let parent = up.last().copied().unwrap_or("");
    let mut v: Vec<(usize, Option<String>)> = vec![];
    // An attribute that says who, and the account that goes with it.
    let person = |v: &mut Vec<(usize, Option<String>)>, who: &mut Names, key: &str| {
        let Some(i) = attrs.iter().position(|a| local(a.name) == key) else { return };
        let new = who.of(attrs[i].value).unwrap_or_else(|| attrs[i].value.to_string());
        for (k, a) in attrs.iter().enumerate() {
            let to = match local(a.name) {
                "initials" if !a.value.is_empty() => new.replace("Author", "A"),
                "userId" => new.clone(),
                "providerId" => "None".into(),
                _ if k == i => new.clone(),
                _ => continue,
            };
            if to != a.value {
                v.push((k, Some(to)));
            }
        }
    };
    let dates = who.dates;
    let set = |v: &mut Vec<(usize, Option<String>)>, key: &str, to: Option<&str>| {
        let those = attrs.iter().enumerate().filter(|(_, a)| dates && local(a.name) == key && Some(a.value) != to);
        v.extend(those.map(|(i, _)| (i, to.map(str::to_string))));
    };
    match root {
        Root::Core if up.len() == 1 && matches!(n, "creator" | "lastModifiedBy" | "lastPrinted") => return Do::Drop,
        Root::App if up.len() == 1 && matches!(n, "Manager" | "Company" | "TotalTime") => return Do::Drop,
        Root::App if up.len() == 1 && n == "Template" => {
            let t = leaf();
            return match file_name(t) {
                Some(f) => Do::Text(f.into()),
                None => Do::Nothing,
            };
        }
        Root::Meta if parent == "meta" && matches!(n, "initial-creator" | "creator" | "printed-by" | "print-date" | "editing-duration" | "template") => return Do::Drop,
        Root::Odf | Root::Meta => match (parent, n) {
            ("annotation" | "change-info", "creator") => return who.of(leaf()).map_or(Do::Nothing, Do::Text),
            ("annotation" | "change-info", "date") if dates && leaf() != NO_DATE => return Do::Text(NO_DATE.into()),
            ("annotation", "creator-initials" | "sender-initials") if !leaf().trim().is_empty() => return Do::Drop,
            ("version-list", "version-entry") => person(&mut v, who, "creator"),
            _ => {}
        },
        Root::Word if n == "presenceInfo" => return Do::Drop,
        Root::Word if n == "commentExtensible" => set(&mut v, "dateUtc", None),
        Root::Word if attrs.iter().any(|a| local(a.name) == "author") => {
            person(&mut v, who, "author");
            set(&mut v, "date", None);
        }
        Root::Notes if n == "author" && parent == "authors" => return who.of(leaf()).map_or(Do::Nothing, Do::Text),
        Root::Track if n == "author" && up.len() == 1 => return who.of(leaf()).map_or(Do::Nothing, Do::Text),
        Root::Track if n == "c" && parent == "track" => set(&mut v, "t", Some(NO_DATE)),
        Root::Threads if n == "threadedComment" => set(&mut v, "dT", None),
        Root::People if n == "person" => person(&mut v, who, "displayName"),
        Root::SlideAuthors if matches!(n, "cmAuthor" | "author") => person(&mut v, who, "name"),
        Root::SlideAuthors if n == "ext" && up.len() == 3 && text.split(&format!("</{name}>")).next().is_some_and(|t| t.contains("presenceInfo")) => return Do::Drop,
        Root::SlideComments if n == "cm" || n == "reply" => {
            set(&mut v, "dt", None);
            set(&mut v, "created", Some(NO_DATE));
        }
        Root::Workbook if n == "fileSharing" => person(&mut v, who, "userName"),
        // The folder where it was, that has the name of whoever uses the computer.
        Root::Workbook if n == "AlternateContent" && up.len() == 1 && text.split(&format!("</{name}>")).next().is_some_and(|t| t.contains("absPath")) => return Do::Drop,
        Root::Workbook if n == "absPath" => return Do::Drop,
        Root::Revisions => {
            person(&mut v, who, if n == "header" { "userName" } else { "name" });
            set(&mut v, "dateTime", Some(NO_DATE));
        }
        Root::Rels if n == "Relationship" && attrs.iter().any(|a| a.name == "Type" && a.value.ends_with("/attachedTemplate")) => {
            if let Some((i, f)) = attrs.iter().enumerate().find(|a| a.1.name == "Target").and_then(|(i, a)| Some((i, file_name(a.value)?))) {
                v.push((i, Some(f.into())));
            }
        }
        _ => {}
    }
    if v.is_empty() { Do::Nothing } else { Do::Attrs(v) }
}
/// The name of the file, if there is a folder before it.
fn file_name(path: &str) -> Option<&str> {
    let i = path.rfind(['/', '\\']).map(|i| i + 1).max(path.rfind("%5C").map(|i| i + 3))?;
    Some(&path[i..])
}

/// `Some(None)`: it stays as it is. `None`: it is broken.
fn rewritten(x: &str, who: &mut Names) -> Option<Option<String>> {
    let b = x.as_bytes();
    let mut o = String::new();
    // What is already in `o`, and where the reading goes.
    let (mut done, mut i) = (0, 0);
    let mut up: Vec<&str> = vec![];
    let mut root = None;
    // Up to where it is taken out: how many were open around it.
    let mut out: Option<(usize, usize)> = None;
    while let Some(k) = memchr::memchr(b'<', &b[i..]) {
        let a = i + k;
        let rest = &x[a..];
        let past = |s: &str| rest.find(s).map(|k| a + k + s.len());
        i = if rest.starts_with("<!--") {
            past("-->")?
        } else if rest.starts_with("<![CDATA[") {
            past("]]>")?
        } else if rest.starts_with("<?") {
            past("?>")?
        } else if rest.starts_with("<!") {
            past(">")?
        } else if rest.starts_with("</") {
            let end = past(">")?;
            if up.pop()? != local(x[a + 2..end - 1].trim_end()) {
                return None;
            }
            if let Some((_, to_tag)) = out.filter(|t| t.0 == up.len()) {
                // `to_tag` is 1 when the tags themselves stay.
                done = if to_tag == 1 { a } else { end };
                out = None;
            }
            end
        } else {
            let end = end_of_tag(b, a)?;
            let (name, attrs) = tag(x, a, end)?;
            let empty = b[end - 2] == b'/';
            if up.is_empty() && root.is_none() {
                root = Some(root_of(name, &attrs));
            }
            let Some(kind) = root? else { return Some(None) };
            if out.is_none() {
                match what(kind, &up, name, &attrs, if empty { "" } else { &x[end..] }, who) {
                    Do::Nothing => {}
                    Do::Drop => {
                        o.push_str(&x[done..a]);
                        done = end;
                        out = (!empty).then_some((up.len(), 0));
                    }
                    Do::Text(t) => {
                        o.push_str(&x[done..end]);
                        o.push_str(&t);
                        done = end;
                        out = (!empty).then_some((up.len(), 1));
                    }
                    Do::Attrs(mut v) => {
                        v.sort_by_key(|x| x.0);
                        for (k, new) in v {
                            let at = &attrs[k];
                            o.push_str(&x[done..at.all.0]);
                            if let Some(new) = new {
                                o.push_str(&format!(" {}=\"{new}\"", at.name));
                            }
                            done = at.all.1;
                        }
                    }
                }
            }
            if !empty {
                up.push(local(name));
            }
            end
        };
    }
    if out.is_some() || !up.is_empty() {
        return None;
    }
    if done == 0 {
        return Some(None);
    }
    o.push_str(&x[done..]);
    Some(Some(o))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(x: &str, dates: bool) -> String {
        let mut who = Names { dates, ..Default::default() };
        let o = rewritten(x, &mut who).expect("well formed").unwrap_or(x.into());
        assert_eq!(rewritten(&o, &mut Names { dates, ..Default::default() }).unwrap(), None, "again, nothing: {o}");
        o
    }
    const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";

    #[test]
    fn each_kind_of_part() {
        let x = format!("<w:document {W}><w:ins w:id='1' w:author=\"Ana &gt; Co\" w:date=\"2026-01-02T03:04:05Z\"><w:t>Ana &amp; b</w:t></w:ins><w:del w:author='Luis' w:initials=\"LP\"/><w:ins w:author=\"Ana &gt; Co\"/></w:document>");
        assert_eq!(one(&x, true), format!("<w:document {W}><w:ins w:id='1' w:author=\"Author1\"><w:t>Ana &amp; b</w:t></w:ins><w:del w:author=\"Author2\" w:initials=\"A2\"/><w:ins w:author=\"Author1\"/></w:document>"));
        assert!(one(&x, false).contains("w:date=\"2026"));
        let core = "<?xml version=\"1.0\"?><!-- <a> --><cp:coreProperties xmlns:cp=\"c\"><dc:title>T</dc:title><dc:creator>Ana</dc:creator><cp:lastModifiedBy/><dcterms:created>x</dcterms:created></cp:coreProperties>";
        assert_eq!(one(core, true), "<?xml version=\"1.0\"?><!-- <a> --><cp:coreProperties xmlns:cp=\"c\"><dc:title>T</dc:title><dcterms:created>x</dcterms:created></cp:coreProperties>");
        let app = "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Template>C:\\Users\\ana\\Carta.dotx</Template><Company>ACME</Company><Pages>2</Pages></Properties>";
        assert_eq!(one(app, true).split_once('>').unwrap().1, "<Template>Carta.dotx</Template><Pages>2</Pages></Properties>");
        let notes = "<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors><author>Ana</author><author>tc={1-2}</author><author/></authors><commentList/></comments>";
        assert_eq!(one(notes, true), notes.replace(">Ana<", ">Author1<"));
        let persons = "<personList xmlns=\"x\"><person displayName=\"Ana\" id=\"{1}\" userId=\"S::ana@x::1\" providerId=\"AD\"/></personList>";
        assert_eq!(one(persons, true), "<personList xmlns=\"x\"><person displayName=\"Author1\" id=\"{1}\" userId=\"Author1\" providerId=\"None\"/></personList>");
        let slides = "<p:cmAuthorLst xmlns:p=\"p\"><p:cmAuthor id=\"0\" name=\"Ana P\" initials=\"AP\"><p:extLst><p:ext uri=\"{1}\"><p15:presenceInfo userId=\"a@x\"/></p:ext><p:ext uri=\"{2}\"/></p:extLst></p:cmAuthor></p:cmAuthorLst>";
        assert_eq!(one(slides, true), "<p:cmAuthorLst xmlns:p=\"p\"><p:cmAuthor id=\"0\" name=\"Author1\" initials=\"A1\"><p:extLst><p:ext uri=\"{2}\"/></p:extLst></p:cmAuthor></p:cmAuthorLst>");
        let book = "<workbook xmlns:mc=\"m\"><fileSharing userName=\"Ana\" readOnlyRecommended=\"1\"/><mc:AlternateContent><mc:Choice Requires=\"x15\"><x15ac:absPath url=\"C:\\Users\\ana\\\"/></mc:Choice></mc:AlternateContent><sheets/></workbook>";
        assert_eq!(one(book, true), "<workbook xmlns:mc=\"m\"><fileSharing userName=\"Author1\" readOnlyRecommended=\"1\"/><sheets/></workbook>");
        let rels = "<Relationships><Relationship Id=\"r1\" Type=\"http://x/attachedTemplate\" Target=\"file:///C:\\Users\\ana\\N.dotm\" TargetMode=\"External\"/><Relationship Id=\"r2\" Type=\"http://x/image\" Target=\"media/a.png\"/></Relationships>";
        assert_eq!(one(rels, true), rels.replace("file:///C:\\Users\\ana\\", ""));
        let odt = "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"><office:annotation><dc:creator>Ana</dc:creator><dc:date>2026-01-01T00:00:00</dc:date><meta:creator-initials>AP</meta:creator-initials><text:p>Ana</text:p></office:annotation><text:p><text:creator>Ana</text:creator></text:p></office:document-content>";
        assert_eq!(one(odt, true), odt.replacen(">Ana<", ">Author1<", 1).replace("2026-01-01T00:00:00", NO_DATE).replace("<meta:creator-initials>AP</meta:creator-initials>", ""));
        // One of somebody else is not touched, whatever it says.
        let own = "<mine author=\"Ana\"><creator>Ana</creator></mine>";
        assert_eq!(one(own, true), own);
    }
    #[test]
    fn broken_ones_are_told() {
        for x in ["<w:p", "<a><b></a", "</a>", "<a x=\"1></a>", "<!-- ", "<a x></a>"] {
            let x = format!("<w:document {W}>{x}");
            assert!(rewritten(&x, &mut Names::default()).is_none(), "{x}");
        }
    }
    #[test]
    fn a_whole_file() {
        let core = "<cp:coreProperties><dc:creator>Ana</dc:creator></cp:coreProperties>";
        let inner = Package::new(&[("docProps/core.xml", core)]).write().unwrap();
        let mut q = Package::new(&[("docProps/core.xml", core), ("word/settings.xml", "<w:settings><w:removePersonalInformation/><w:removeDateAndTime w:val=\"0\"/></w:settings>")]);
        q.set("word/embeddings/a.docx", inner);
        let b = q.write().unwrap();
        assert_eq!(asked(&mut Package::from_bytes(b.clone()).unwrap()), Some(false));
        let b = remove(b, true).unwrap();
        let mut q = Package::from_bytes(b.clone()).unwrap();
        assert_eq!(q.part("docProps/core.xml").unwrap(), b"<cp:coreProperties></cp:coreProperties>");
        let mut inner = Package::from_bytes(q.part("word/embeddings/a.docx").unwrap()).unwrap();
        assert_eq!(inner.part("docProps/core.xml").unwrap(), b"<cp:coreProperties></cp:coreProperties>");
        // Without anything to take out, the same bytes.
        assert_eq!(remove(b.clone(), true).unwrap(), b);
    }
}
