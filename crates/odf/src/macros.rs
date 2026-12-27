//! The macros of an OpenDocument file: its `Basic/`, `Dialogs/` and `Scripts/` folders and what in
//! `content.xml` ties them to the document. They are never run nor understood: when a file is saved in
//! its own kind they are copied as they were, byte by byte.
use ooxml::light_sort::LightSort as _;
use crate::{ConvResult, Converted};
use ooxml::xml::{escape, unescape};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Seek, Write};

/// What is said when a file that has them is opened, or saved in another kind of file.
pub const NOTICE: &str = "Las macros no se ejecutan, y solo se conservan al guardar en el mismo formato de OpenDocument.";
/// They could not be copied.
pub const LOST: &str = "Las macros no se han podido conservar.";

const FOLDERS: [&str; 3] = ["Basic/", "Dialogs/", "Scripts/"];
const MAX_ENTRIES: usize = 2_000;
/// Of all of them, without compression.
const MAX_BYTES: u64 = 64 << 20;
/// Of the parts that are read whole.
pub(crate) const MAX_XML: u64 = 512 << 20;
pub(crate) const MAX_MANIFEST: u64 = 16 << 20;
/// Of what ties the macros to the document, as it is written: each one with the namespaces it uses.
const MAX_LISTENERS: usize = 16 << 20;
/// Namespaces that a document declares, and the longest: LibreOffice, some forty.
const MAX_SPACES: usize = 200;
const MAX_SPACE: usize = 300;

/// Whether a part, by its name in any case, is a macro or a dialog. LibreOffice leaves empty lists
/// of them in files that never had any.
pub fn is_macro(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let list = n.rsplit('/').next().is_some_and(|f| matches!(f, "" | "script-lc.xml" | "script-lb.xml" | "dialog-lc.xml" | "dialog-lb.xml"));
    !list && FOLDERS.iter().any(|f| n.starts_with(&f.to_ascii_lowercase()))
}

/// Whether a package has macros. One with a password says it too, unless it goes whole inside
/// another: see `is_sealed`.
pub fn any(file: impl Read + Seek + Send) -> bool {
    let file: Box<dyn ooxml::Font> = Box::new(file);
    ooxml::Archive::new(file).is_ok_and(|z| (0..z.len()).any(|i| z.name_for_index(i).is_some_and(|n| n.is_ok_and(|n| is_macro(&n)))))
}

/// Whether the names of a package cannot be seen without its password.
pub fn is_sealed(b: &[u8]) -> bool {
    ooxml::archive(b).is_ok_and(|mut z| z.by_name("encrypted-package").is_ok())
}

/// A name that stays inside the folder of the document wherever it is written.
pub(crate) fn is_safe(n: &str) -> bool {
    let path = n.strip_suffix('/').unwrap_or(n);
    n.len() <= 1_000 && !n.contains(|c: char| c.is_control() || matches!(c, '\\' | ':')) && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

/// `to`, just written, with the macros of `from`, the file it comes from. An error if they are too
/// many or something in them is not as it should be: then `to` goes without any.
pub fn carry(from: impl Read + Seek + Send, to: &[u8]) -> ConvResult {
    add(from, to).map(|bytes| Converted { bytes, warnings: vec![] }).ok_or_else(|| LOST.into())
}
fn add(from: impl Read + Seek + Send, to: &[u8]) -> Option<Vec<u8>> {
    let from: Box<dyn ooxml::Font> = Box::new(from);
    let mut a = ooxml::Archive::new(from).ok()?;
    let mut z = ooxml::archive(to).ok()?;
    let name = |z: &ooxml::Archive, i: usize| z.name_for_index(i).and_then(|n| Some(n.ok()?.to_string()));
    // Which ones go, all of them or none.
    let (mut which, mut names, mut total) = (vec![], HashSet::new(), 0u64);
    for i in 0..a.len() {
        let Some(n) = name(&a, i).filter(|n| FOLDERS.iter().any(|f| n.starts_with(f))) else { continue };
        let e = a.by_index_raw(i).ok()?;
        total = total.saturating_add(e.size().max(e.compressed_size()));
        let known = matches!(e.compression(), zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated);
        if !known || e.encrypted() || !is_safe(&n) || !names.insert(n) || names.len() > MAX_ENTRIES || total > MAX_BYTES {
            return None;
        }
        which.push(i);
    }
    let old = String::from_utf8(part(&mut a, "META-INF/manifest.xml", MAX_MANIFEST)?).ok()?;
    let manifest = String::from_utf8(part(&mut z, "META-INF/manifest.xml", MAX_MANIFEST)?).ok()?;
    let end = manifest.rfind("</manifest:manifest>")?;
    let manifest = format!("{}{}{}", &manifest[..end], entries(&old, &names, &FOLDERS), &manifest[end..]);
    let content = part(&mut a, "content.xml", MAX_XML)
        .zip(part(&mut z, "content.xml", MAX_XML))
        .map(|(old, new)| tie(std::str::from_utf8(&old).ok()?, std::str::from_utf8(&new).ok()?));
    let content = match content {
        Some(c) => c?,
        None => None,
    };
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(to.len() + (1 << 16))));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(3));
    for i in 0..z.len() {
        let changed = match name(&z, i)?.as_str() {
            "META-INF/manifest.xml" => Some(("META-INF/manifest.xml", &manifest)),
            "content.xml" => content.as_ref().map(|c| ("content.xml", c)),
            n if names.contains(n) => return None,
            _ => None,
        };
        match changed {
            Some((n, s)) => {
                w.start_file(n, o).ok()?;
                w.write_all(s.as_bytes()).ok()?;
            }
            None => w.raw_copy_file(z.by_index_raw(i).ok()?).ok()?,
        }
    }
    for i in which {
        w.raw_copy_file(a.by_index_raw(i).ok()?).ok()?;
    }
    Some(w.finish().ok()?.into_inner())
}
pub(crate) fn part(z: &mut ooxml::Archive, n: &str, max: u64) -> Option<Vec<u8>> {
    let mut v = vec![];
    z.by_name(n).ok()?.take(max + 1).read_to_end(&mut v).ok()?;
    (v.len() as u64 <= max).then_some(v)
}

/// What a manifest says there is: the path of each thing and its type.
pub(crate) fn listed(manifest: &str) -> impl Iterator<Item = (String, String)> + '_ {
    Tags::new(manifest).filter(|t| t.opens && t.name.ends_with("file-entry")).map(|t| {
        let prefix = t.name.strip_suffix("file-entry").unwrap_or("");
        let get = |k: &str| t.attr(&format!("{prefix}{k}")).unwrap_or_default().into_owned();
        (get("full-path"), get("media-type"))
    })
}
/// The lines of the manifest for these parts, with the type the old one gave them, and for what is in
/// those `folders`.
pub(crate) fn entries(old: &str, names: &HashSet<String>, folders: &[&str]) -> String {
    let mut types: Vec<(String, String)> = vec![];
    let mut seen = HashSet::new();
    for (path, kind) in listed(old) {
        // The folders have a line too, without being a part.
        let ours = names.contains(&path) || path.ends_with('/') && folders.iter().any(|f| path.starts_with(f)) && is_safe(&path);
        if ours && seen.len() < 2 * MAX_ENTRIES && seen.insert(path.clone()) {
            types.push((path, kind));
        }
    }
    let mut rest: Vec<&String> = names.iter().filter(|n| !n.ends_with('/') && !seen.contains(*n)).collect();
    rest.light_sort();
    types.extend(rest.into_iter().map(|n| (n.clone(), String::new())));
    types.iter().map(|(p, t)| format!("<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{}\"/>", escape(p), escape(t))).collect()
}

/// One start or end tag of an XML text.
#[derive(Clone, Copy)]
struct Tag<'a> {
    name: &'a str,
    /// From the `<` to after the `>`.
    from: usize,
    to: usize,
    /// It starts an element, that may end here too.
    opens: bool,
    closes: bool,
    text: &'a str,
}
impl<'a> Tag<'a> {
    fn attributes(&self) -> impl Iterator<Item = (&'a str, &'a str)> {
        let mut s = &self.text[1 + self.name.len()..];
        std::iter::from_fn(move || {
            let (k, r) = s.split_once('=')?;
            let r = r.trim_start();
            let q = r.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let (v, r) = r[1..].split_once(q)?;
            s = r;
            Some((k.trim(), v))
        })
    }
    fn attr(&self, n: &str) -> Option<Cow<'a, str>> {
        self.attributes().find(|a| a.0 == n).map(|a| unescape(a.1.as_bytes()))
    }
}
/// The tags of an XML text that has already been read by others, where they are.
struct Tags<'a> {
    x: &'a str,
    at: usize,
}
impl<'a> Tags<'a> {
    fn new(x: &'a str) -> Tags<'a> {
        Tags { x, at: 0 }
    }
}
impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;
    fn next(&mut self) -> Option<Tag<'a>> {
        let b = self.x.as_bytes();
        loop {
            let from = self.at + memchr::memchr(b'<', &b[self.at..])?;
            let after = |end: &str| self.x[from..].find(end).map(|k| from + k + end.len());
            let rest = &b[from..];
            if rest.starts_with(b"<!--") {
                self.at = after("-->")?;
            } else if rest.starts_with(b"<![CDATA[") {
                self.at = after("]]>")?;
            } else if rest.starts_with(b"<?") {
                self.at = after("?>")?;
            } else {
                // A `>` between quotes ends nothing.
                let mut quote = 0;
                let len = rest.iter().position(|c| match *c {
                    b'>' if quote == 0 => true,
                    c @ (b'"' | b'\'') => {
                        quote = if quote == 0 { c } else if quote == c { 0 } else { quote };
                        false
                    }
                    _ => false,
                })? + 1;
                self.at = from + len;
                let text = &self.x[from..self.at];
                let end = text.starts_with("</");
                let name = text[if end { 2 } else { 1 }..].split(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/')).next().unwrap_or("");
                return Some(Tag { name, from, to: self.at, opens: !end, closes: end || text.ends_with("/>"), text });
            }
        }
    }
}

/// What tells apart the things that a macro can hang from: their kind and their name.
type Key = (&'static str, String);
fn key(t: &Tag) -> Option<Key> {
    let (kind, attribute) = match t.name.split_once(':')? {
        ("form", _) => ("form", "form:name"),
        ("draw", _) => ("draw", "draw:name"),
        ("table", "table") => ("table", "table:name"),
        _ => return None,
    };
    t.attr(attribute).filter(|n| !n.is_empty()).map(|n| (kind, n.into_owned()))
}

/// What in a `content.xml` calls the macros.
#[derive(Default)]
struct Ties {
    /// `office:scripts`, with what happens to the whole document.
    whole: Option<String>,
    /// The `office:event-listeners` of each control, shape and sheet.
    each: HashMap<Key, String>,
}
fn ties(x: &str) -> Option<Ties> {
    let mut o = Ties::default();
    let mut spaces: Vec<(&str, &str)> = vec![];
    // Open elements: which one each is, and whether that name has already gone by.
    let mut open: Vec<Option<Key>> = vec![];
    let (mut seen, mut left) = (HashSet::new(), MAX_LISTENERS);
    let mut all = Tags::new(x);
    while let Some(t) = all.next() {
        if !t.opens {
            open.pop();
            continue;
        }
        if open.is_empty() && spaces.is_empty() {
            spaces = t.attributes().filter_map(|(k, v)| Some((k.strip_prefix("xmlns:")?, v))).filter(|(k, v)| k.len() + v.len() <= MAX_SPACE).take(MAX_SPACES).collect();
        }
        let whole = t.name == "office:scripts" && open.len() == 1;
        if whole || t.name == "office:event-listeners" {
            let mut end = t;
            let mut depth = usize::from(!t.closes);
            while depth > 0 {
                end = all.next()?;
                depth = if end.closes && !end.opens { depth - 1 } else { depth + usize::from(end.opens && !end.closes) };
            }
            if t.closes {
                continue;
            }
            let inside = &x[t.to..end.from];
            if !whole && !inside.contains("<script:event-listener") {
                continue;
            }
            left.checked_sub(inside.len())?;
            let text = declared(&x[t.from..end.to], t.name, &spaces)?;
            left = left.checked_sub(text.len())?;
            if whole {
                o.whole = Some(text);
            } else if let Some(Some(k)) = open.last() {
                o.each.insert(k.clone(), text);
            }
            continue;
        }
        let k = key(&t);
        // Of two with the same name it is not known which is which.
        let k = k.filter(|k| seen.insert(k.clone()) || {
            o.each.remove(k);
            false
        });
        if !t.closes {
            open.push(k);
        }
    }
    Some(o)
}
/// An element with the namespaces it uses from those of its document, so that it can go to another.
/// `None` if it is not an element on its own.
fn declared(x: &str, name: &str, spaces: &[(&str, &str)]) -> Option<String> {
    let used: String = spaces.iter().filter(|(p, _)| x.contains(&format!("{p}:")) && !x.contains(&format!("xmlns:{p}="))).map(|(p, u)| format!(" xmlns:{p}=\"{}\"", escape(&unescape(u.as_bytes())))).collect();
    let i = 1 + name.len();
    let o = format!("{}{used}{}", &x[..i], &x[i..]);
    let read = ooxml::tree::Tree::read(o.as_bytes()).ok()?;
    read.is_well_formed().then_some(o)
}

/// The new `content.xml` with what called the macros in the old one, or nothing if nothing did.
/// `None` if one of them is not as it should be.
fn tie(old: &str, new: &str) -> Option<Option<String>> {
    let mut t = ties(old)?;
    if t.whole.is_none() && t.each.is_empty() {
        return Some(None);
    }
    let mut o = String::with_capacity(new.len() + 4_096);
    let mut at = 0;
    let mut depth = 0usize;
    // What goes in an open element, after its title and its properties, and how deep it is.
    let mut waiting: Vec<(usize, String)> = vec![];
    let first = |n: &str| matches!(n, "form:properties" | "svg:title" | "svg:desc" | "table:title" | "table:desc");
    for g in Tags::new(new) {
        let inside = if g.opens { depth } else { depth.checked_sub(1)? + 1 };
        if waiting.last().is_some_and(|w| w.0 == inside) && !(g.opens && first(g.name)) {
            let (_, x) = waiting.pop()?;
            // It already has its own.
            if g.name != "office:event-listeners" {
                o.push_str(&new[at..g.from]);
                o.push_str(&x);
                at = g.from;
            }
        }
        if !g.opens {
            depth -= 1;
            continue;
        }
        if g.name == "office:scripts" && depth == 1 {
            if let Some(x) = t.whole.take().filter(|_| g.closes) {
                o.push_str(&new[at..g.from]);
                o.push_str(&x);
                at = g.to;
            }
        } else if depth == 1 {
            // It goes before anything else.
            if let Some(x) = t.whole.take() {
                o.push_str(&new[at..g.from]);
                o.push_str(&x);
                at = g.from;
            }
        }
        if let Some(x) = key(&g).and_then(|k| t.each.remove(&k)) {
            if g.closes {
                o.push_str(new[at..g.to].strip_suffix("/>")?);
                o.push_str(&format!(">{x}</{}>", g.name));
                at = g.to;
            } else {
                waiting.push((depth + 1, x));
            }
        }
        depth += usize::from(!g.closes);
    }
    o.push_str(&new[at..]);
    Some(Some(o))
}

#[cfg(test)]
mod tests;
