//! Strict check of a saved document (OOXML, OpenDocument or EPUB): what our own readers forgive
//! and other programs do not. An attribute repeated in one tag, a prefix nobody declared or a
//! relationship to a part that is not there are enough for the file not to open elsewhere.
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// One start tag, with its attributes unescaped and the namespace of each.
pub struct Tag<'a> {
    pub ns: &'a str,
    pub name: &'a str,
    /// Namespace (empty without a prefix), local name, value.
    pub attrs: Vec<(&'a str, &'a str, String)>,
    /// The namespaces its `mc:Ignorable` or, in an `mc:Choice`, its `Requires` name.
    pub named: Vec<&'a str>,
}
/// What there is in an XML document, in order.
pub enum Event<'a, 'b> {
    Open(&'b Tag<'a>),
    /// Text, unescaped.
    Text(String),
    Close,
}
impl Tag<'_> {
    /// The value of an attribute, by local name.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.1 == name).map(|a| a.2.as_str())
    }
}

/// Reads a whole XML document as a strict parser would and calls `each` for every start tag.
/// The error says what is wrong and around where.
pub fn xml(s: &str, each: &mut dyn FnMut(&Tag)) -> Result<(), String> {
    events(s, &mut |e| {
        if let Event::Open(t) = e {
            each(t)
        }
    })
}

/// The same, with the text and the end tags.
pub fn events(s: &str, each: &mut dyn FnMut(Event)) -> Result<(), String> {
    let around = |at: usize| {
        let mut a = at.min(s.len());
        while !s.is_char_boundary(a) {
            a -= 1;
        }
        s[a..].chars().take(120).collect::<String>()
    };
    if let Some(c) = s.chars().find(|c| matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')) {
        return Err(format!("character {:?}, that XML does not allow", c));
    }
    let mut open: Vec<(&str, usize)> = vec![];
    // Prefixes in force, the last one first when looking; each element remembers how many there were.
    let mut scope: Vec<(&str, &str)> = vec![("xml", XML_NS), ("", "")];
    let (mut at, mut roots) = (if s.starts_with('\u{feff}') { 3 } else { 0 }, 0);
    let begin = at;
    while at < s.len() {
        let rest = &s[at..];
        let Some(next) = rest.find('<') else {
            if !open.is_empty() || !rest.trim().is_empty() {
                return Err(format!("text after the end: {}", around(at)));
            }
            break;
        };
        let text = &rest[..next];
        if open.is_empty() && !text.trim().is_empty() {
            return Err(format!("text outside the root: {}", around(at)));
        }
        if text.contains("]]>") {
            return Err(format!("]]> in the text: {}", around(at)));
        }
        let text = unescape(text).map_err(|e| format!("{e}: {}", around(at)))?;
        if !open.is_empty() && !text.is_empty() {
            each(Event::Text(text));
        }
        at += next;
        let rest = &s[at..];
        let skip = |mark: &str, close: &str| rest[mark.len()..].find(close).map(|i| mark.len() + i + close.len()).ok_or_else(|| format!("not closed: {}", around(at)));
        if rest.starts_with("<?") {
            if rest.starts_with("<?xml ") && at != begin {
                return Err("the XML declaration is not at the start".into());
            }
            at += skip("<?", "?>")?;
            continue;
        }
        if rest.starts_with("<!--") {
            let n = skip("<!--", "-->")?;
            if rest[4..n - 3].contains("--") {
                return Err(format!("-- inside a comment: {}", around(at)));
            }
            at += n;
            continue;
        }
        if rest.starts_with("<![CDATA[") && !open.is_empty() {
            let n = skip("<![CDATA[", "]]>")?;
            each(Event::Text(rest[9..n - 3].to_string()));
            at += n;
            continue;
        }
        if rest.starts_with("<!DOCTYPE") && roots == 0 {
            at += skip("<!DOCTYPE", ">")?;
            continue;
        }
        if let Some(r) = rest.strip_prefix("</") {
            let end = r.find('>').ok_or_else(|| format!("not closed: {}", around(at)))?;
            let name = r[..end].trim_end();
            match open.pop() {
                Some((n, k)) if n == name => scope.truncate(k),
                x => return Err(format!("</{name}> closes {:?}", x.map(|x| x.0))),
            }
            each(Event::Close);
            at += end + 3;
            continue;
        }
        if open.is_empty() {
            roots += 1;
            if roots > 1 {
                return Err(format!("a second root: {}", around(at)));
            }
        }
        // A start tag.
        let b = rest.as_bytes();
        let name_end = |i: usize| (i..b.len()).find(|&j| matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'>' | b'=' | b'"' | b'\'' | b'<')).unwrap_or(b.len());
        let blanks = |i: usize| (i..b.len()).find(|&j| !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r')).unwrap_or(b.len());
        let name = &rest[1..name_end(1)];
        good_name(name).map_err(|e| format!("{e}: {}", around(at)))?;
        let (mut i, mut raw, mut empty) = (1 + name.len(), vec![], false);
        loop {
            let j = blanks(i);
            match b.get(j) {
                Some(b'>') => {
                    i = j + 1;
                    break;
                }
                Some(b'/') if b.get(j + 1) == Some(&b'>') => {
                    (i, empty) = (j + 2, true);
                    break;
                }
                None => return Err(format!("not closed: {}", around(at))),
                Some(_) if j == i => return Err(format!("no space before an attribute: {}", around(at))),
                Some(_) => {}
            }
            let e = name_end(j);
            let key = &rest[j..e];
            good_name(key).map_err(|x| format!("{x}: {}", around(at)))?;
            let eq = blanks(e);
            let q = blanks(eq + 1);
            if b.get(eq) != Some(&b'=') || !matches!(b.get(q), Some(b'"' | b'\'')) {
                return Err(format!("attribute {key} without a quoted value: {}", around(at)));
            }
            let len = rest[q + 1..].find(b[q] as char).ok_or_else(|| format!("value not closed: {}", around(at)))?;
            let v = &rest[q + 1..q + 1 + len];
            if v.contains('<') {
                return Err(format!("< in the value of {key}: {}", around(at)));
            }
            raw.push((key, v));
            i = q + len + 2;
        }
        let before = scope.len();
        for (k, v) in &raw {
            if let Some(p) = k.strip_prefix("xmlns:") {
                if v.is_empty() {
                    return Err(format!("{k} without a value: {}", around(at)));
                }
                scope.push((p, v));
            } else if *k == "xmlns" {
                scope.push(("", v));
            }
        }
        let of = |p: &str| scope.iter().rev().find(|x| x.0 == p).map(|x| x.1).ok_or_else(|| format!("prefix {p} is not declared: {}", around(at)));
        let (p, local) = name.split_once(':').unwrap_or(("", name));
        let mut tag = Tag { ns: of(p)?, name: local, attrs: Vec::with_capacity(raw.len()), named: vec![] };
        let mut keys = HashSet::new();
        for (k, v) in &raw {
            if !keys.insert(*k) {
                return Err(format!("attribute {k} repeated: {}", around(at)));
            }
            if *k == "xmlns" || k.starts_with("xmlns:") {
                continue;
            }
            let (ns, n) = match k.split_once(':') {
                Some((p, n)) => (of(p)?, n),
                None => ("", *k),
            };
            if !ns.is_empty() && tag.attrs.iter().any(|a| a.0 == ns && a.1 == n) {
                return Err(format!("attribute {k} repeated with another prefix: {}", around(at)));
            }
            let v = unescape(v).map_err(|e| format!("{e}: {}", around(at)))?;
            // Word and PowerPoint call the file damaged if one of these is not declared.
            if ns == MC_NS && matches!(n, "Ignorable" | "MustUnderstand") || n == "Requires" && tag.ns == MC_NS {
                for p in v.split_whitespace() {
                    tag.named.push(of(p)?);
                }
            }
            if let Some(p) = value_prefix(ns, n, &v) {
                of(p)?;
            }
            tag.attrs.push((ns, n, v));
        }
        each(Event::Open(&tag));
        if empty {
            each(Event::Close);
            scope.truncate(before);
        } else {
            open.push((name, before));
        }
        at += i;
    }
    match (open.pop(), roots) {
        (Some((n, _)), _) => Err(format!("<{n}> is never closed")),
        (None, 0) => Err("no root".into()),
        _ => Ok(()),
    }
}

/// The prefix that begins the value of an attribute of OpenDocument, if it has one: LibreOffice
/// does not calculate a formula whose prefix is not declared.
fn value_prefix<'a>(ns: &str, name: &str, value: &'a str) -> Option<&'a str> {
    let known: &[&str] = match name {
        "formula" | "condition" | "expression" | "value" => &["of", "ooow", "oooc", "msoxl"],
        "control-implementation" | "language" | "event-name" => &["ooo", "dom", "script"],
        "name" if ns.ends_with(":config:1.0") => &["ooo"],
        "class" if ns.ends_with(":chart:1.0") => &["chart", "chartooo", "loext"],
        _ => return None,
    };
    let odf = ns.starts_with("urn:oasis:names:tc:opendocument:") || ns.starts_with("urn:org:documentfoundation:");
    value.split_once(':').map(|x| x.0).filter(|p| odf && known.contains(p))
}

fn good_name(n: &str) -> Result<(), String> {
    let ok = |p: &str| p.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_') && p.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '·'));
    let good = match n.split_once(':') {
        Some((a, b)) => ok(a) && ok(b),
        None => ok(n),
    };
    good.then_some(()).ok_or_else(|| format!("bad name {n:?}"))
}

fn unescape(s: &str) -> Result<String, String> {
    let (mut o, mut r) = (String::with_capacity(s.len()), s);
    while let Some(i) = r.find('&') {
        o += &r[..i];
        let end = r[i..].find(';').ok_or("& alone")? + i;
        let e = &r[i + 1..end];
        o.push(match e {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let n = match e.strip_prefix("#x") {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => e.strip_prefix('#').and_then(|d| d.parse().ok()),
                };
                n.and_then(char::from_u32).filter(|c| !matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')).ok_or_else(|| format!("&{e}; is not a character"))?
            }
        });
        r = &r[end + 1..];
    }
    Ok(o + r)
}

/// Every part of a ZIP, in the order they are in, inflated.
pub fn parts(b: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    // The reader of the archive keeps one of two entries with the same name: they are counted apart.
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|e| format!("not a ZIP: {e}"))?;
    let declared = b.windows(4).rposition(|w| w == b"PK\x05\x06").and_then(|i| Some(u16::from_le_bytes(b.get(i + 10..i + 12)?.try_into().ok()?) as usize));
    if declared.is_some_and(|n| n != z.len() && n != 0xffff) {
        return Err(format!("the ZIP says it has {} entries and has {}: a name is repeated", declared.unwrap_or(0), z.len()));
    }
    let mut v = vec![];
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        let n = f.name().map_err(|e| e.to_string())?.to_string();
        let mut d = vec![];
        f.read_to_end(&mut d).map_err(|e| format!("{n}: {e}"))?;
        // Who believes its size does not read it.
        if f.size() != d.len() as u64 {
            return Err(format!("{n}: says it has {} bytes and has {}", f.size(), d.len()));
        }
        v.push((n, d));
    }
    Ok(v)
}

/// Everything wrong in a saved document; empty if other programs have nothing to complain about.
pub fn problems(b: &[u8]) -> Vec<String> {
    let v = match parts(b) {
        Ok(v) => v,
        Err(e) => return vec![e],
    };
    let mut bad = vec![];
    let mut names = HashSet::new();
    for (n, _) in &v {
        if !names.insert(n.to_lowercase()) {
            bad.push(format!("{n}: the name is twice in the ZIP"));
        }
    }
    if v.iter().any(|p| p.0 == "[Content_Types].xml") {
        ooxml(&v, &mut bad);
    } else if v.iter().any(|p| p.0 == "mimetype") {
        opendocument(b, &v, &mut bad);
    } else {
        bad.push("neither OOXML, OpenDocument nor EPUB".into());
    }
    bad
}

/// Panics with what is wrong, if there is something. `what` says which document it is.
#[track_caller]
pub fn check(what: &str, b: &[u8]) {
    let v = problems(b);
    assert!(v.is_empty(), "{what}: other programs may not open it\n  {}", v.join("\n  "));
}

/// Reads one part strictly, if it is XML; what is wrong with it goes to `bad`.
fn each_tag(n: &str, d: &[u8], bad: &mut Vec<String>, f: &mut dyn FnMut(&Tag)) {
    match std::str::from_utf8(d) {
        Ok(s) => {
            if let Err(e) = xml(s, f) {
                bad.push(format!("{n}: {e}"));
            }
        }
        Err(_) => bad.push(format!("{n}: not UTF-8")),
    }
}

/// `../media/a.png` seen from the folder `ppt/slides`, as a path from the root.
fn resolve(dir: &str, target: &str) -> String {
    let mut v: Vec<&str> = if target.starts_with('/') { vec![] } else { dir.split('/').filter(|x| !x.is_empty()).collect() };
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            p => v.push(p),
        }
    }
    v.join("/")
}

/// How the content type of a part ends (or begins, if it ends in `/`), by the kind of the
/// relationships that point to it.
const TYPES: [(&str, &str); 30] = [
    ("chart", "drawingml.chart+xml"),
    ("chartStyle", ".chartstyle+xml"),
    ("chartColorStyle", ".chartcolorstyle+xml"),
    ("chartUserShapes", ".chartshapes+xml"),
    ("diagramData", ".diagramData+xml"),
    ("diagramLayout", ".diagramLayout+xml"),
    ("diagramQuickStyle", ".diagramStyle+xml"),
    ("diagramColors", ".diagramColors+xml"),
    ("diagramDrawing", ".diagramDrawing+xml"),
    ("theme", ".theme+xml"),
    ("themeOverride", ".themeOverride+xml"),
    ("slide", "presentationml.slide+xml"),
    ("slideLayout", ".slideLayout+xml"),
    ("slideMaster", ".slideMaster+xml"),
    ("notesSlide", ".notesSlide+xml"),
    ("notesMaster", ".notesMaster+xml"),
    ("tableStyles", ".tableStyles+xml"),
    ("comments", "comments+xml"),
    ("worksheet", ".worksheet+xml"),
    ("chartsheet", ".chartsheet+xml"),
    ("sharedStrings", ".sharedStrings+xml"),
    ("table", ".table+xml"),
    ("pivotTable", ".pivotTable+xml"),
    ("drawing", ".drawing+xml"),
    ("vmlDrawing", ".vmlDrawing"),
    ("styles", ".styles+xml"),
    ("numbering", ".numbering+xml"),
    ("footnotes", ".footnotes+xml"),
    ("endnotes", ".endnotes+xml"),
    ("image", "image/"),
];

fn ooxml(v: &[(String, Vec<u8>)], bad: &mut Vec<String>) {
    let has: HashSet<String> = v.iter().map(|p| p.0.to_lowercase()).collect();
    let (mut defaults, mut overrides) = (HashMap::new(), HashMap::new());
    let mut rels: HashMap<String, HashSet<String>> = HashMap::new();
    let mut uses: Vec<(&str, HashSet<String>)> = vec![];
    // What each relationship points to, the last piece of its type and whose it is.
    let mut kinds: Vec<(String, String, String)> = vec![];
    let mut drawn: Vec<(&str, String)> = vec![];
    for (n, d) in v {
        if n == "[Content_Types].xml" {
            let mut twice = vec![];
            let mut lists = 0;
            each_tag(n, d, bad, &mut |t| {
                let (k, map) = match t.name {
                    // One inside another: what it says counts for nobody.
                    "Types" => {
                        lists += 1;
                        if lists == 2 {
                            twice.push("[Content_Types].xml: more than one list of types".into());
                        }
                        return;
                    }
                    "Default" => (t.get("Extension"), &mut defaults),
                    "Override" => (t.get("PartName"), &mut overrides),
                    _ => return,
                };
                let k = k.unwrap_or_default().to_lowercase();
                if map.insert(k.clone(), t.get("ContentType").unwrap_or_default().to_string()).is_some() {
                    twice.push(format!("[Content_Types].xml: {k} is there twice"));
                }
            });
            bad.append(&mut twice);
        } else if n.ends_with(".rels") {
            let (dir, file) = n.rsplit_once('/').unwrap_or(("", n));
            let dir = dir.strip_suffix("_rels").unwrap_or(dir);
            let owner = format!("{dir}{}", file.trim_end_matches(".rels"));
            if !owner.is_empty() && !has.contains(&owner.to_lowercase()) {
                bad.push(format!("{n}: relationships of a part that is not there"));
            }
            let (mut ids, mut more, mut lists) = (HashSet::new(), vec![], 0);
            each_tag(n, d, bad, &mut |t| {
                lists += usize::from(t.name == "Relationships");
                if lists == 2 && t.name == "Relationships" {
                    more.push(format!("{n}: a list of relationships inside another"));
                }
                if t.name != "Relationship" {
                    return;
                }
                let (id, target) = (t.get("Id").unwrap_or_default(), t.get("Target").unwrap_or_default());
                if !ids.insert(id.to_string()) {
                    more.push(format!("{n}: {id} is there twice"));
                }
                if t.get("Type").unwrap_or_default().is_empty() {
                    more.push(format!("{n}: {id} has no type"));
                }
                if t.get("TargetMode") != Some("External") {
                    // The place inside the part does not count.
                    let to = resolve(dir, target.split('#').next().unwrap_or(""));
                    if !has.contains(&to.to_lowercase()) && !(target.starts_with('#')) {
                        more.push(format!("{n}: {id} points to {target}, that is not there"));
                    }
                    kinds.push((to, t.get("Type").unwrap_or_default().rsplit('/').next().unwrap_or_default().to_string(), owner.clone()));
                }
            });
            bad.append(&mut more);
            rels.insert(owner, ids);
        } else if n.ends_with(".xml") || n.ends_with(".vml") {
            let mut ids = HashSet::new();
            each_tag(n, d, bad, &mut |t| {
                ids.extend(t.attrs.iter().filter(|a| a.0 == REL_NS && !a.2.is_empty()).map(|a| a.2.clone()));
                if t.name == "dataModelExt" {
                    drawn.extend(t.get("relId").map(|i| (n.as_str(), i.to_string())));
                }
            });
            uses.push((n, ids));
        }
    }
    let none = HashSet::new();
    for (n, ids) in uses {
        let there = rels.get(n).unwrap_or(&none);
        for id in ids.iter().filter(|i| !there.contains(*i)) {
            bad.push(format!("{n}: uses the relationship {id}, that it does not have"));
        }
    }
    // The finished drawing of a SmartArt: its data says the relationship that who shows them has.
    for (n, id) in drawn {
        let mut of = kinds.iter().filter(|k| k.0.eq_ignore_ascii_case(n)).filter_map(|k| rels.get(&k.2)).peekable();
        if of.peek().is_some() && !of.any(|ids| ids.contains(&id)) {
            bad.push(format!("{n}: its drawing is the relationship {id}, that nobody who shows it has"));
        }
    }
    let type_of = |n: &str| {
        let ext = n.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default();
        overrides.get(&format!("/{}", n.to_lowercase())).or_else(|| defaults.get(&ext))
    };
    let mut said = HashSet::new();
    for (n, kind, _) in &kinds {
        let (Some(t), Some((_, wanted))) = (type_of(n), TYPES.iter().find(|x| x.0 == kind)) else { continue };
        let (t, w) = (t.to_lowercase(), wanted.to_lowercase());
        if !(if w.ends_with('/') { t.starts_with(&w) } else { t.ends_with(&w) }) && said.insert((n, kind)) {
            bad.push(format!("{n}: it is used as {kind} and its content type is {t}"));
        }
    }
    for (n, _) in v.iter().filter(|p| p.0 != "[Content_Types].xml" && !p.0.ends_with('/')) {
        match type_of(n) {
            None => bad.push(format!("{n}: no content type")),
            // An entry with the part and without what it holds.
            Some(t) if t.trim().is_empty() => bad.push(format!("{n}: its content type is empty")),
            // The general type says nothing: the part is there and nobody knows what it is.
            Some(t) if t == "application/xml" && !n.starts_with("customXml/") => bad.push(format!("{n}: its content type is just XML")),
            _ => {}
        }
    }
    for n in overrides.keys().filter(|n| !has.contains(n.trim_start_matches('/'))) {
        bad.push(format!("[Content_Types].xml: {n} is not there"));
    }
}

fn opendocument(b: &[u8], v: &[(String, Vec<u8>)], bad: &mut Vec<String>) {
    // It goes first and not compressed, so that it can be read without opening the ZIP.
    if v[0].0 != "mimetype" || b.get(8..10) != Some(&[0, 0]) {
        bad.push("mimetype is not the first entry, or it is compressed".into());
    }
    let has: HashSet<&str> = v.iter().map(|p| p.0.as_str()).collect();
    let epub = v.iter().any(|p| p.0 == "mimetype" && p.1 == b"application/epub+zip");
    let mut listed = HashSet::new();
    for (n, d) in v {
        let markup = [".xml", ".rdf", ".opf", ".ncx", ".xhtml"].iter().any(|e| n.ends_with(e));
        if !markup {
            continue;
        }
        let dir = n.rsplit_once('/').map_or("", |x| x.0);
        let mut more = vec![];
        each_tag(n, d, bad, &mut |t| {
            if n == "META-INF/manifest.xml" && t.name == "file-entry" {
                let p = t.get("full-path").unwrap_or_default().to_string();
                if !p.ends_with('/') && !has.contains(p.as_str()) {
                    more.push(format!("{n}: {p} is not there"));
                }
                if !listed.insert(p.clone()) {
                    more.push(format!("{n}: {p} is there twice"));
                }
            }
            let Some(to) = t.attrs.iter().find(|a| a.1 == "href" || epub && a.1 == "src").map(|a| a.2.as_str()) else { return };
            let to = to.split('#').next().unwrap_or("");
            if to.is_empty() {
                return;
            }
            // Only what is said to be in this file: `Pictures/`, `./Object 1`, or anything in a book.
            let inside = epub && !to.contains(':') || to.starts_with("Pictures/") || to.starts_with("Media/") || to.starts_with("Object") || to.starts_with("./");
            let to = resolve(dir, to);
            if inside && !has.contains(to.as_str()) && !has.contains(format!("{to}/content.xml").as_str()) {
                more.push(format!("{n}: {to} is not there"));
            }
        });
        bad.append(&mut more);
    }
    if epub {
        return;
    }
    for n in has.iter().filter(|n| !n.ends_with('/') && **n != "mimetype" && !n.starts_with("META-INF/") && !listed.contains(**n)) {
        bad.push(format!("{n}: not in the manifest"));
    }
    if !listed.contains("/") {
        bad.push("the manifest does not say what the document is".into());
    }
    styles(v, bad);
}

/// In OpenDocument, what uses a style that is not there is shown without it, and nobody says so.
fn styles(v: &[(String, Vec<u8>)], bad: &mut Vec<String>) {
    let mut dirs: Vec<&str> = v.iter().filter_map(|p| p.0.strip_suffix("content.xml")).collect();
    dirs.dedup();
    for dir in dirs {
        // The automatic ones of each part are only seen from it; the rest are in styles.xml.
        let (mut common, mut own): (HashSet<(String, String)>, [HashSet<(String, String)>; 2]) = Default::default();
        let mut used: [HashSet<(String, String, String)>; 2] = Default::default();
        for (i, part) in ["styles.xml", "content.xml"].iter().enumerate() {
            let Some((n, d)) = v.iter().find(|p| p.0 == format!("{dir}{part}")) else { continue };
            let (mut seen, mut more) = (HashSet::new(), vec![]);
            each_tag(n, d, &mut vec![], &mut |t| {
                let family = match (t.name, t.get("family")) {
                    ("style", Some(f)) => f,
                    ("default-style", _) => return,
                    ("list-style", _) => "list",
                    ("master-page", _) => "master",
                    ("page-layout", _) => "page-layout",
                    ("gradient" | "hatch" | "fill-image" | "marker" | "stroke-dash" | "opacity" | "linearGradient" | "radialGradient", _) => t.name,
                    (x, _) if t.ns.contains(":datastyle:") && x.ends_with("-style") => "data",
                    _ => "",
                };
                if let (false, Some(name)) = (family.is_empty(), t.get("name")) {
                    let k = (family.to_string(), name.to_string());
                    // The same name in the automatic styles of a part hides the common one.
                    if !seen.insert(k.clone()) {
                        more.push(format!("{n}: two {family} styles called {name}"));
                    }
                    if i == 0 {
                        common.insert(k.clone());
                    }
                    own[i].insert(k);
                }
                for (ns, a, v) in t.attrs.iter().filter(|a| !a.2.is_empty()) {
                    let family = match (a.as_ref(), t.name) {
                        ("data-style-name", _) => "data",
                        ("list-style-name", _) => "list",
                        ("master-page-name", _) => "master",
                        ("page-layout-name", _) => "page-layout",
                        ("marker-start" | "marker-end", _) => "marker",
                        ("stroke-dash", _) => "stroke-dash",
                        ("fill-gradient-name", _) => "gradient",
                        ("fill-hatch-name", _) => "hatch",
                        ("fill-image-name", _) => "fill-image",
                        ("opacity-name", _) => "opacity",
                        ("text-style-name", _) if ns.contains(":drawing:") => "paragraph",
                        ("next-style-name", "master-page") => "master",
                        ("marker-style-name", _) => "text",
                        ("parent-style-name" | "next-style-name", _) => t.get("family").unwrap_or_default(),
                        ("style-name", "p" | "h") => "paragraph",
                        ("style-name", "span" | "a") if ns.contains(":text:") => "text",
                        ("style-name", "list") => "list",
                        ("style-name", "table") => "table",
                        ("style-name", "table-row") => "table-row",
                        ("style-name", "table-column") => "table-column",
                        ("style-name" | "default-cell-style-name", "table-cell" | "covered-table-cell" | "table-column" | "table-row") => "table-cell",
                        ("style-name", "section") => "section",
                        ("style-name", "page") => "drawing-page",
                        _ => continue,
                    };
                    used[i].insert((family.to_string(), v.clone(), t.name.to_string()));
                }
            });
            bad.append(&mut more);
        }
        for i in 0..2 {
            for (f, s, by) in &used[i] {
                let k = (f.clone(), s.clone());
                // A shape may take a graphic or a presentation style: both are looked up.
                // That of the notes of a sheet is LibreOffice's own (`odf::sheets::notes`).
                let of_notes = f == "graphic" && s == "Note" && by == "style";
                if !of_notes && !common.contains(&k) && !own[i].contains(&k) {
                    bad.push(format!("{dir}{}: <{by}> uses the {f} style {s}, that is not there", ["styles.xml", "content.xml"][i]));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn read(s: &str) -> Result<(), String> {
        xml(s, &mut |_| {})
    }
    fn zipped(v: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        for (n, d) in v {
            w.start_file(*n, zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).unwrap();
            w.write_all(d.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn good_xml_passes() {
        for s in [
            "<a/>",
            "\u{feff}<?xml version=\"1.0\"?>\n<!-- x --><a b='1' c = \"&lt;&#xe9;\"><b>&amp;</b><![CDATA[<]]></a>\n",
            "<x:a xmlns:x=\"u\"><b xmlns=\"v\" x:c=\"\" c=\"\"/></x:a>",
            "<t:c xmlns:t=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:of=\"u\" t:formula=\"of:=1\"><t:c t:formula=\"a:b\"/></t:c>",
        ] {
            assert_eq!(read(s), Ok(()), "{s}");
        }
    }

    #[test]
    fn bad_xml_does_not() {
        for (s, why) in [
            ("<a b=\"1\" b=\"2\"/>", "repeated"),
            ("<a xmlns:x=\"u\" xmlns:y=\"u\" x:b=\"\" y:b=\"\"/>", "another prefix"),
            ("<x:a/>", "not declared"),
            ("<a x:b=\"\"/>", "not declared"),
            ("<t:c xmlns:t=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" t:formula=\"ooow:sum\"/>", "ooow is not declared"),
            ("<a><b xmlns:x=\"u\"/><x:c/></a>", "not declared"),
            ("<a b=\"1\"c=\"2\"/>", "no space"),
            ("<a b=\"<\"/>", "< in the value"),
            ("<a>&nbsp;</a>", "not a character"),
            ("<a>a & b</a>", "& alone"),
            ("<a>\u{1}</a>", "does not allow"),
            ("<a>&#1;</a>", "not a character"),
            ("<a><b></a></b>", "closes"),
            ("<a>", "never closed"),
            ("<a/><b/>", "second root"),
            ("", "no root"),
            ("<a b/>", "without a quoted value"),
            ("<a xmlns:m=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" m:Ignorable=\"w14\"/>", "w14 is not declared"),
        ] {
            assert!(read(s).is_err_and(|e| e.contains(why)), "{s}: {:?}", read(s));
        }
    }

    #[test]
    fn a_part_has_the_size_it_says() {
        let mut b = zipped(&[("a.xml", "<a/>")]);
        assert_eq!(parts(&b).unwrap().len(), 1);
        let i = b.windows(4).position(|w| w == b"PK\x01\x02").unwrap() + 24;
        b[i..i + 4].copy_from_slice(&0x6900_0000u32.to_le_bytes());
        assert!(parts(&b).is_err_and(|e| e.contains("a.xml: ")), "{:?}", parts(&b));
    }

    #[test]
    fn packages_are_checked() {
        let types = "<Types><Default Extension=\"rels\" ContentType=\"r\"/><Override PartName=\"/a.xml\" ContentType=\"t\"/></Types>";
        let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let good = zipped(&[("[Content_Types].xml", types), ("_rels/.rels", "<R><Relationship Id=\"r1\" Type=\"t\" Target=\"a.xml\"/></R>"), ("a.xml", "<a/>")]);
        assert_eq!(problems(&good), Vec::<String>::new());
        let body = format!("<a xmlns:r=\"{r}\" r:id=\"r7\"/>");
        let v = problems(&zipped(&[("[Content_Types].xml", types), ("_rels/.rels", "<R><Relationship Id=\"r1\" Type=\"t\" Target=\"b.xml\"/></R>"), ("a.xml", &body), ("c.png", "")]));
        assert_eq!(v.len(), 3, "{v:?}");
        assert!(v[0].contains("b.xml") && v[1].contains("r7") && v[2].contains("c.png"), "{v:?}");
        let rels = "<R><Relationship Id=\"r1\" Type=\"http://x/theme\" Target=\"a.xml\"/></R>";
        let v = problems(&zipped(&[("[Content_Types].xml", types), ("_rels/.rels", rels), ("a.xml", "<a/>")]));
        assert!(v.len() == 1 && v[0].contains("used as theme"), "{v:?}");
        let rels = "<Relationships><Relationships><Relationship Id=\"r1\" Type=\"t\" Target=\"a.xml\"/></Relationships></Relationships>";
        let v = problems(&zipped(&[("[Content_Types].xml", types), ("_rels/.rels", rels), ("a.xml", "<a/>")]));
        assert!(v.len() == 1 && v[0].contains("inside another"), "{v:?}");
        let v = problems(&zipped(&[("[Content_Types].xml", &format!("<Types>{types}</Types>")), ("a.xml", "<a/>")]));
        assert!(v.len() == 1 && v[0].contains("more than one list"), "{v:?}");
        let untyped = types.replace("ContentType=\"t\"", "ContencType=\"t\"");
        let v = problems(&zipped(&[("[Content_Types].xml", &untyped), ("_rels/.rels", "<R><Relationship Id=\"r1\" Type=\"t\" Target=\"a.xml\"/></R>"), ("a.xml", "<a/>")]));
        assert!(v.len() == 1 && v[0].contains("is empty"), "{v:?}");
        // The data of a SmartArt: its own relationships, and that of its drawing in who shows it.
        let art = |data: &str| problems(&zipped(&[("[Content_Types].xml", types), ("_rels/.rels", "<R><Relationship Id=\"r1\" Type=\"t\" Target=\"a.xml\"/></R>"), ("a.xml", "<a/>"), ("d/_rels/data2.xml.rels", "<R/>"), ("d/data2.xml", data), ("_rels/a.xml.rels", "<R><Relationship Id=\"r5\" Type=\"t/diagramData\" Target=\"d/data2.xml\"/></R>")])).into_iter().filter(|p| p.contains("relationship")).collect::<Vec<_>>();
        assert_eq!(art("<d><dataModelExt relId=\"r5\"/></d>"), Vec::<String>::new());
        let v = art(&format!("<d xmlns:r=\"{r}\"><blip r:embed=\"r2\"/><dataModelExt relId=\"r6\"/></d>"));
        assert!(v.len() == 2 && v[0].contains("r2") && v[1].contains("r6"), "{v:?}");
        let manifest = "<m><file-entry full-path=\"/\"/><file-entry full-path=\"content.xml\"/><file-entry full-path=\"no.xml\"/></m>";
        let v = problems(&zipped(&[("mimetype", "x"), ("content.xml", "<a><p style-name=\"P9\"/></a>"), ("extra.png", ""), ("META-INF/manifest.xml", manifest)]));
        assert_eq!(v.len(), 3, "{v:?}");
        assert!(v[0].contains("no.xml") && v[1].contains("extra.png") && v[2].contains("P9"), "{v:?}");
    }
}
