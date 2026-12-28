//! Personal data taken out of a package of either kind on saving, as LibreOffice and Office do:
//! who wrote it and who saved it last, the names (and, if wanted, the dates) of comments and tracked
//! changes, accounts, and paths of folders. Each person becomes `Author1`, `Author2`… all over the
//! file, so that who says what is still known. The notes of the tracked changes of
//! an ODT, that are not seen here, go whole. Everything else stays byte for byte. What is
//! written in the document itself (a signature, a field with the name) is not touched, nor pictures, the
//! dates of the file, the properties of the user, the printer, or the paths of links and of the data of a merge. That there are any is told.
use crate::xml::unescape;
use crate::Package;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The date that LibreOffice gives to what cannot go without one.
const NO_DATE: &str = "1970-01-01T00:00:00";
const NO_DATE_Z: &str = "1970-01-01T00:00:00Z";
/// Documents inside others, and versions.
const DEPTH: usize = 2;
/// What may be decompressed in each look, all together at each depth: the deepest first, and the file itself last.
const MOST: [u64; DEPTH + 1] = [32 << 20, 128 << 20, 1 << 30];
/// Letters of the comments of scenarios looked at, once for each name, and what each time that one is there counts
/// for: further on they stay, and so do the longest ones.
const MOST_LOOKS: usize = 1 << 28;
const EACH_LOOK: usize = 64;
const MOST_COMMENT: usize = 64 << 10;
/// Where the root of a part is looked for.
const HEAD: usize = 64 << 10;
/// Attributes of an element, and elements one inside another: with more it is not a document, but takes much more memory than the file.
const MOST_ATTRS: usize = 1000;
const MOST_NESTED: usize = 10_000;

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

/// The people of a document and what they are called instead. The same one for all the looks of a
/// saving, or two of them would end up being one.
#[derive(Default)]
pub struct People {
    known: BTreeMap<String, usize>,
    /// The last number that has been given, or that was already in the file.
    last: usize,
    /// Those whose name just goes: the author, who saved it last.
    gone: BTreeSet<String>,
    dates: bool,
    looks: usize,
    /// What has been decompressed at each depth in this look, of use or not.
    read: [u64; DEPTH + 1],
    /// A part of the file itself could not be looked at, or a document inside: they keep what they have.
    pub failed: bool,
    pub unseen: bool,
    /// The file itself names files of this computer: they stay, as without them its links would lead nowhere.
    pub paths: bool,
}
impl People {
    /// `dates`: those of comments and changes go too.
    pub fn new(dates: bool) -> People {
        People { dates, ..Default::default() }
    }
    /// The file without them. `None`: there was nothing to take out.
    pub fn remove(&mut self, b: &Arc<Vec<u8>>) -> Option<Vec<u8>> {
        self.read = Default::default();
        let r = self.reserve(b, DEPTH).and_then(|()| {
            self.read = Default::default();
            self.inside(b, DEPTH)
        });
        self.failed |= r.is_none();
        r.flatten()
    }
    fn open(&mut self, b: &Arc<Vec<u8>>, depth: usize) -> Option<(Package, Vec<String>)> {
        if self.read[depth] >= MOST[depth] {
            return None;
        }
        let mut q = Package::from_shared(b.clone()).ok()?;
        // In order, or the numbers would be others each time; those that say whose it is, first.
        let core = self.reading(&mut q, depth, crate::properties::core_path).map(|c| c.to_ascii_lowercase());
        let mut names: Vec<String> = q.names().map(str::to_string).collect();
        names.sort_by_cached_key(|n| (Some(n) != core.as_ref() && n != "meta.xml", n.clone()));
        names.retain(|n| Some(n) == core.as_ref() || [".xml", ".rels", ".psmdcp"].iter().any(|e| n.ends_with(e)) || may_be_document(n));
        Some((q, names))
    }
    /// Reads something within what is left at that depth. All of it counts, also if it was for nothing.
    fn reading<T>(&mut self, q: &mut Package, depth: usize, f: impl FnOnce(&mut Package) -> T) -> T {
        q.limit(MOST[depth].saturating_sub(self.read[depth]));
        let before = q.left();
        let r = f(q);
        self.read[depth] += before - q.left();
        r
    }
    fn part(&mut self, q: &mut Package, n: &str, depth: usize) -> Option<Arc<Vec<u8>>> {
        if self.read[depth] >= MOST[depth] {
            return None;
        }
        if may_be_document(n) {
            // One that would not fit once open is not read at all, nor those that are too deep.
            let most = MOST[depth.checked_sub(1)?];
            let mut left = usize::MAX;
            return self.reading(q, depth, |q| if q.fits(n, most) { q.small_part(n, most as usize, &mut left) } else { None }).map(Arc::new);
        }
        let r = self.reading(q, depth, |q| q.shared(n));
        if matches!(r, Err(crate::Error::Large)) && depth < DEPTH {
            // One inside that does not fit: no more of them are looked at.
            self.read[depth] = MOST[depth];
        }
        r.ok()
    }
    /// The numbers that the file already has, which nobody else can get.
    fn reserve(&mut self, b: &Arc<Vec<u8>>, depth: usize) -> Option<()> {
        let (mut q, names) = self.open(b, depth)?;
        for n in names {
            let Some(part) = self.part(&mut q, &n, depth) else { continue };
            if may_be_document(&n) {
                if let Some(d) = depth.checked_sub(1).filter(|_| part.starts_with(b"PK")) {
                    self.reserve(&part, d);
                }
            } else if let Some(Ok(x)) = known(&part, &n).map(|k| k.2) {
                self.last = self.last.max(highest(&x));
            }
        }
        Some(())
    }
    /// `None`: it is not a package. `Some(None)`: there is nothing to take out.
    fn inside(&mut self, b: &Arc<Vec<u8>>, depth: usize) -> Option<Option<Vec<u8>>> {
        let (mut q, names) = self.open(b, depth)?;
        let mut changed = false;
        if q.exists("xl/workbook.bin") {
            // An .xlsb: the names are in parts that are not XML.
            self.cannot(depth);
        }
        for n in names {
            let part = self.part(&mut q, &n, depth);
            if depth == DEPTH && !self.paths {
                self.paths = part.as_ref().is_some_and(|p| names_files(&n, p));
            }
            let new = if may_be_document(&n) {
                match (part.filter(|p| p.starts_with(b"PK")), depth.checked_sub(1)) {
                    (Some(p), Some(d)) => match self.inside(&p, d) {
                        Some(new) => new,
                        None => {
                            self.unseen = true;
                            None
                        }
                    },
                    // With a password, of an older kind, too deep or too big.
                    _ => {
                        self.unseen = true;
                        None
                    }
                }
            } else {
                match part {
                    Some(p) => known(&p, &n).and_then(|(root, wide, x)| {
                        let new = x.ok().and_then(|x| rewritten(&x, root, self));
                        if new.is_none() {
                            self.cannot(depth);
                        }
                        new.flatten().map(|x| wide.map_or_else(|| x.clone().into_bytes(), |w| w.bytes(&x)))
                    }),
                    None => {
                        self.cannot(depth);
                        None
                    }
                }
            };
            if let Some(new) = new {
                q.set(&n, new);
                changed = true;
            }
        }
        if !changed {
            return Some(None);
        }
        q.write().ok().map(Some)
    }
    /// Something of the file itself, or of a document inside, could not be looked at.
    fn cannot(&mut self, depth: usize) {
        *if depth == DEPTH { &mut self.failed } else { &mut self.unseen } = true;
    }
    /// The name that goes in place of that one, as it is in the file. `None`: it stays.
    fn of(&mut self, raw: &str) -> Option<String> {
        // Nobody, one already taken out, and the mark that Excel puts in the notes of a thread.
        let t = raw.trim();
        if t.is_empty() || t.starts_with("tc={") || t == "Author" || number(t).is_some() {
            return None;
        }
        let name = unescape(raw.as_bytes()).trim().to_string();
        let n = *self.known.entry(name).or_insert_with(|| {
            self.last += 1;
            self.last
        });
        Some(format!("Author{n}"))
    }
    fn goes(&mut self, raw: &str) {
        let name = unescape(raw.as_bytes());
        if (1..1000).contains(&name.trim().len()) && self.gone.len() < 1000 {
            self.gone.insert(name.trim().to_string());
        }
    }
    /// A comment that the program starts («Created by Ana on…») and somebody may have gone on with, with
    /// other names for the people: only whole names, and nothing else of what it says. `None`: it stays. Those of
    /// a single letter stay too, as it may be a word, and are told.
    fn renamed_in(&mut self, raw: &str) -> Option<String> {
        let names = self.known.len() + self.gone.len();
        if names == 0 || raw.is_empty() {
            return None;
        }
        let mut looks = self.looks.saturating_add(names.saturating_mul(raw.len() + EACH_LOOK));
        if looks > MOST_LOOKS || raw.len() > MOST_COMMENT {
            self.failed = true;
            return None;
        }
        let mut found = vec![];
        // One longer than the comment is not in it, and it may be as long as the file.
        for n in self.known.keys().chain(&self.gone).filter(|n| n.len() <= raw.len()) {
            let short = n.chars().nth(1).is_none();
            let in_text = n.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let quoted = in_text.contains(['"', '\'']).then(|| in_text.replace('"', "&quot;").replace('\'', "&apos;"));
            for t in [Some(in_text), quoted].into_iter().flatten() {
                let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
                for a in memchr::memmem::find_iter(raw.as_bytes(), t.as_bytes()) {
                    looks += EACH_LOOK;
                    if looks > MOST_LOOKS {
                        (self.looks, self.failed) = (looks, true);
                        return None;
                    }
                    // Nor what is the name of a character, as in `&amp;`.
                    let (before, b) = (&raw[..a], a + t.len());
                    if !word(before.chars().next_back()) && !word(raw[b..].chars().next()) && !before.ends_with('&') && !before.ends_with("&#") {
                        found.push((a, b, short));
                    }
                }
            }
        }
        self.looks = looks;
        // The longest first, of those that start at the same place.
        found.sort_by_key(|(a, b, _)| (*a, std::cmp::Reverse(*b)));
        let (mut o, mut done) = (String::new(), 0);
        for (a, b, short) in found {
            if short {
                self.failed |= a >= done;
                continue;
            }
            if let Some(new) = (a >= done).then(|| self.of(&raw[a..b])).flatten() {
                o.push_str(&raw[done..a]);
                o.push_str(&new);
                done = b;
            }
        }
        (done > 0).then(|| o + &raw[done..])
    }
}
/// Whether a part has the whole path of a file: of a link, of another workbook or of data brought from it.
fn names_files(n: &str, b: &[u8]) -> bool {
    let has = |t: &str| memchr::memmem::find(b, t.as_bytes()).is_some();
    match n {
        "content.xml" => has("xlink:href=\"file:"),
        "xl/connections.xml" => has("url=\"file:"),
        // The linked charts of a document.
        _ if n.ends_with("/content.xml") => has(" ro:chartLink=\"file:"),
        // The linked sections of a text.
        "word/document.xml" => has(" ro:sectionFile=\"file:"),
        _ if n.ends_with(".rels") && has("\"External\"") => {
            let t = String::from_utf8_lossy(b);
            t.split('<').filter(|e| e.contains("\"External\"")).filter_map(|e| Some(e.split_once(" Target=\"")?.1)).any(|t| {
                let drive = t.as_bytes().get(1) == Some(&b':') && t.as_bytes()[0].is_ascii_alphabetic();
                drive || t.starts_with(['/', '\\']) || t.get(..5).is_some_and(|f| f.eq_ignore_ascii_case("file:"))
            })
        }
        _ => false,
    }
}
/// The number of `Author7`.
fn number(t: &str) -> Option<usize> {
    let n = t.strip_prefix("Author").filter(|n| (1..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))?;
    n.parse().ok()
}
/// The highest one that is a whole value or text.
fn highest(x: &str) -> usize {
    let b = x.as_bytes();
    let edge = |c: Option<&u8>| c.is_some_and(|c| matches!(c, b'"' | b'\'' | b'>' | b'<') || c.is_ascii_whitespace());
    memchr::memmem::find_iter(b, "Author")
        .filter_map(|i| {
            let n = b[i + 6..].iter().take(10).take_while(|c| c.is_ascii_digit()).count();
            (i > 0 && edge(b.get(i - 1)) && edge(b.get(i + 6 + n))).then(|| number(&x[i..i + 6 + n])).flatten()
        })
        .max()
        .unwrap_or(0)
}
/// A document inside: those of Office, the versions of an OpenDocument file, and its objects that are not of its own kind.
fn may_be_document(n: &str) -> bool {
    if n.ends_with(".xml") || n.ends_with(".rels") {
        return false;
    }
    let ext = n.rsplit_once('.').map_or("", |e| e.1);
    n.starts_with("versions/") && n.len() > 9
        || n.contains("/embeddings/")
        || n.starts_with("object ") && !n.contains(['/', '.'])
        || matches!(ext, "docx" | "docm" | "dotx" | "xlsx" | "xlsm" | "xlsb" | "xltx" | "pptx" | "pptm" | "ppsx" | "potx" | "odt" | "ods" | "odp" | "odg" | "doc" | "xls" | "ppt")
}

/// Two bytes to a letter.
#[derive(Clone, Copy)]
struct Wide {
    big: bool,
    mark: bool,
}
impl Wide {
    fn bytes(self, x: &str) -> Vec<u8> {
        let mark = self.mark.then_some(0xFEFF);
        mark.into_iter().chain(x.encode_utf16()).flat_map(|c| if self.big { c.to_be_bytes() } else { c.to_le_bytes() }).collect()
    }
    /// The text, and whether all of it could be read.
    fn text(self, b: &[u8]) -> (String, bool) {
        let l = b.chunks_exact(2).skip(self.mark as usize).map(|c| if self.big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) });
        let mut exact = b.len() % 2 == 0;
        let x = char::decode_utf16(l).map(|c| {
            c.unwrap_or_else(|_| {
                exact = false;
                '\u{FFFD}'
            })
        });
        let x = x.collect();
        (x, exact)
    }
}
/// What a part is and its text, which is an error if it cannot be read. `None`: there is nothing of anybody in it.
#[allow(clippy::type_complexity)]
fn known<'a>(b: &'a [u8], name: &str) -> Option<(Root, Option<Wide>, Result<Cow<'a, str>, ()>)> {
    let wide = match b {
        [0xFF, 0xFE, ..] => Some(Wide { big: false, mark: true }),
        [0xFE, 0xFF, ..] => Some(Wide { big: true, mark: true }),
        [b'<', 0, ..] => Some(Wide { big: false, mark: false }),
        [0, b'<', ..] => Some(Wide { big: true, mark: false }),
        _ => None,
    };
    // The root first: of the parts of others nothing more is looked at.
    let head = &b[..b.len().min(HEAD)];
    let first = wide.map_or_else(|| String::from_utf8_lossy(head), |w| w.text(head).0.into());
    let root = match first_tag(&first) {
        Some((n, a)) => root_of(n, &a)?,
        // LibreOffice leaves some empty.
        None if name.starts_with("customxml/") || memchr::memchr(b'<', b).is_none() => return None,
        None => return Some((Root::Custom, wide, Err(()))),
    };
    // What others keep in there is theirs, whatever it is called.
    if name.starts_with("customxml/") && !matches!(root, Root::Track | Root::Library) {
        return None;
    }
    let seen = match wide {
        Some(w) => {
            let (x, exact) = w.text(b);
            exact.then_some(Cow::Owned(x))
        }
        None => std::str::from_utf8(b).ok().map(Cow::Borrowed),
    };
    let marks = root.marks();
    let all = seen.as_ref().map_or(b, |x| x.as_bytes());
    if !marks.is_empty() && (wide.is_none() || seen.is_some()) && !marks.iter().any(|w| memchr::memmem::find(all, w.as_bytes()).is_some()) {
        return None;
    }
    Some((root, wide, seen.ok_or(())))
}
/// The root, past what may go before it.
fn first_tag(x: &str) -> Option<(&str, Vec<Attr<'_>>)> {
    let mut i = 0;
    loop {
        i += memchr::memchr(b'<', &x.as_bytes()[i..])?;
        let rest = &x[i..];
        i += match rest.as_bytes().get(1)? {
            b'?' => rest.find("?>")?,
            b'!' if rest.starts_with("<!--") => rest.find("-->")?,
            b'!' => rest.find('>')?,
            _ => return tag(x, i, end_of_tag(x.as_bytes(), i)?),
        };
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
        if attrs.len() == MOST_ATTRS {
            return None;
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
    /// The one that it is in, of those that are held.
    DropHeld,
    /// What it has, by this.
    Text(String),
    /// These attributes by other values, or out.
    Attrs(Vec<(usize, Option<String>)>),
}
/// What a part is, by its root.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Root {
    Core,
    App,
    /// The properties of the user: only those that the mail program and the labels of Office leave there.
    Custom,
    Meta,
    Odf,
    /// The list of versions of an OpenDocument file.
    Versions,
    Word,
    Notes,
    Threads,
    People,
    /// What has to be done, in the comments of any of them.
    Tasks,
    SlideAuthors,
    SlideComments,
    /// Who changed what in a presentation of several.
    SlideChanges,
    SlideRevisions,
    Workbook,
    Sheet,
    Pivot,
    Revisions,
    Track,
    /// The properties of a SharePoint library.
    Library,
    Rels,
}
impl Root {
    /// A part with none of these has nothing to look at. Empty: always.
    fn marks(self) -> &'static [&'static str] {
        match self {
            Root::Word => &["uthor", "presenceInfo", "dateUtc", "userName", "userId"],
            Root::Odf => &["annotation", "change-info", "scenario", "person-id"],
            Root::Sheet => &["scenario"],
            Root::Rels => &["attachedTemplate"],
            _ => &[],
        }
    }
}
fn root_of(name: &str, attrs: &[Attr]) -> Option<Root> {
    // Its own namespace: others may be declared there too.
    let prefix = name.rsplit_once(':').map_or("", |p| p.0);
    let own = attrs.iter().find(|a| a.name.strip_prefix("xmlns").is_some_and(|p| p.strip_prefix(':').unwrap_or(p) == prefix)).map_or("", |a| a.value);
    let ns = |s: &str| own.contains(s);
    let (sheet, slides) = (ns("spreadsheetml"), ns("presentationml") || ns("office/powerpoint"));
    Some(match local(name) {
        "coreProperties" if ns("core-properties") => Root::Core,
        "Properties" if ns("extended") => Root::App,
        "Properties" if ns("custom") => Root::Custom,
        "document-meta" if ns("opendocument") => Root::Meta,
        "version-list" if ns("versions-list") || ns("opendocument") => Root::Versions,
        "Relationships" if ns("package") => Root::Rels,
        "ThreadedComments" if sheet => Root::Threads,
        "personList" if sheet => Root::People,
        "Tasks" if ns("office/tasks") => Root::Tasks,
        "cmAuthorLst" | "authorLst" if slides => Root::SlideAuthors,
        "cmLst" if slides => Root::SlideComments,
        "chgInfo" if slides => Root::SlideChanges,
        "revInfo" if slides => Root::SlideRevisions,
        "track" if ns("urn:rustyoffice:changes") => Root::Track,
        "properties" if ns("office/2006/metadata/properties") => Root::Library,
        "workbook" if sheet => Root::Workbook,
        "worksheet" | "chartsheet" if sheet => Root::Sheet,
        "pivotCacheDefinition" if sheet => Root::Pivot,
        "headers" | "users" | "revisions" if sheet => Root::Revisions,
        "comments" if sheet => Root::Notes,
        _ if ns("wordprocessingml") || ns("office/word/") => Root::Word,
        _ if ns("opendocument") && ns("office") => Root::Odf,
        _ => return None,
    })
}
/// Properties that Office and SharePoint write by themselves among those of the user, with the name or the address of somebody.
fn of_office(name: &str) -> bool {
    const SURE: [&str; 4] = ["_AuthorEmail", "_AuthorEmailDisplayName", "SharedWithUsers", "LastSharedByUser"];
    // Those of the other columns are of the user, as the columns are.
    let shown = name.strip_prefix("display_urn:schemas-microsoft-com:office:office#").is_some_and(|c| matches!(c, "Author" | "Editor" | "SharedWithUsers"));
    shown || SURE.contains(&name) || name.starts_with("MSIP_Label_") && name.ends_with("_Owner")
}
/// What has the element of a name, up to its first child. Something odd there is somebody too.
fn leaf(text: &str) -> &str {
    let t = text.split('<').next().unwrap_or("");
    if t.trim().is_empty() && !text.is_empty() && !text[t.len()..].starts_with("</") { "?" } else { t }
}

/// What to do with an element: `up` are the names of those it is in, `text` what follows its tag, and
/// `held` whether it is inside of one that only has to go because of this one.
fn what(root: Root, up: &[&str], name: &str, attrs: &[Attr], text: &str, held: bool, who: &mut People) -> Do {
    let n = local(name);
    let parent = up.last().map_or("", |p| local(p));
    let value = |key: &str| attrs.iter().find(|a| local(a.name) == key).map(|a| a.value);
    let mut v: Vec<(usize, Option<String>)> = vec![];
    // An attribute that says who, and the account that goes with it.
    let person = |v: &mut Vec<(usize, Option<String>)>, who: &mut People, key: &str| {
        let Some(old) = value(key).filter(|t| !t.trim().is_empty()).or(value("userId")).or(value("user-id")) else { return };
        let new = who.of(old).unwrap_or_else(|| old.to_string());
        for (k, a) in attrs.iter().enumerate() {
            let to = match local(a.name) {
                "initials" if !a.value.is_empty() => new.replace("Author", "A"),
                "userId" | "user-id" => new.clone(),
                "providerId" | "userProvider" | "provider-id" => "None".into(),
                x if x == key && !a.value.trim().is_empty() => new.clone(),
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
    let text_of = |who: &mut People| who.of(leaf(text)).map_or(Do::Nothing, Do::Text);
    match root {
        Root::Core if up.len() == 1 && matches!(n, "creator" | "lastModifiedBy" | "lastPrinted") => {
            if n != "lastPrinted" {
                who.goes(leaf(text));
            }
            return Do::Drop;
        }
        Root::App if up.len() == 1 && matches!(n, "Manager" | "Company" | "TotalTime") => return Do::Drop,
        Root::App if up.len() == 1 && n == "Template" => return file_name(leaf(text)).map_or(Do::Nothing, |f| Do::Text(f.into())),
        Root::Custom if n == "property" && value("name").is_some_and(of_office) => return Do::Drop,
        Root::Meta if n == "user-defined" && value("name").is_some_and(|v| of_office(v) || matches!(v, "Company" | "Manager")) => return Do::Drop,
        Root::Meta if parent == "meta" && matches!(n, "initial-creator" | "creator" | "printed-by" | "print-date" | "editing-duration" | "template") => {
            if matches!(n, "initial-creator" | "creator" | "printed-by") {
                who.goes(leaf(text));
            }
            return Do::Drop;
        }
        Root::Versions if n == "version-entry" => person(&mut v, who, "creator"),
        Root::Odf | Root::Meta => match (parent, n) {
            ("annotation" | "change-info", "creator") => return text_of(who),
            ("annotation" | "change-info", "date") if dates && !matches!(leaf(text).trim(), "" | NO_DATE) => return Do::Text(NO_DATE.into()),
            // The threads of LibreOffice.
            ("persons", "person") => person(&mut v, who, "display-name"),
            (_, "threaded-comment" | "reply") => set(&mut v, "date-time", None),
            ("annotation", "creator-initials" | "sender-initials") if !leaf(text).trim().is_empty() => return Do::Drop,
            // What each one said in a thread, that here is all in one note: `Thread::as_note`.
            ("annotation", "p") => {
                if let Some((name, date)) = leaf(text).strip_suffix("):").and_then(|t| t.rsplit_once(" (")).filter(|t| is_minute(t.1)) {
                    let new = who.of(name);
                    if new.is_some() || dates {
                        let name = new.unwrap_or_else(|| name.into());
                        return Do::Text(if dates { format!("{name}:") } else { format!("{name} ({date}):") });
                    }
                }
            }
            // The note of a change in a text goes: it is not seen here, so nobody would know that it is still there.
            ("change-info", "p" | "list") if up.iter().any(|u| local(u) == "changed-region") => return Do::Drop,
            (_, "scenario") => {
                let i = attrs.iter().position(|a| local(a.name) == "comment");
                v.extend(i.and_then(|i| Some((i, Some(who.renamed_in(attrs[i].value)?)))));
            }
            _ => {}
        },
        Root::Word if n == "presenceInfo" => return Do::Drop,
        Root::Word if n == "commentExtensible" => set(&mut v, "dateUtc", None),
        Root::Word if n == "reactionInfo" => set(&mut v, "dateUtc", Some(NO_DATE_Z)),
        Root::Word if value("userName").is_some() || n == "user" => person(&mut v, who, "userName"),
        Root::Word if value("author").is_some() => {
            person(&mut v, who, "author");
            set(&mut v, "date", None);
            set(&mut v, "dateUtc", None);
            // As in an ODT.
            v.extend(attrs.iter().position(|a| a.name == "ro:note").map(|i| (i, None)));
        }
        Root::Notes if n == "author" && parent == "authors" => return text_of(who),
        Root::Track if n == "author" && up.len() == 1 => return text_of(who),
        Root::Track if n == "c" && parent == "track" => set(&mut v, "t", Some(NO_DATE)),
        Root::Threads if n == "threadedComment" => set(&mut v, "dT", None),
        Root::People if n == "person" => person(&mut v, who, "displayName"),
        // The other people in it are in columns of the library, that somebody made and the document may show.
        Root::Library if n == "LastSharedByUser" || n == "DisplayName" && up.len() > 1 && local(up[up.len() - 2]) == "SharedWithUsers" => return text_of(who),
        Root::Tasks | Root::Threads | Root::SlideComments if value("userName").is_some() || value("userId").is_some() => person(&mut v, who, "userName"),
        Root::Tasks | Root::Threads if n == "Event" => set(&mut v, "time", Some(NO_DATE_Z)),
        Root::SlideAuthors if n == "presenceInfo" => return if held { Do::DropHeld } else { Do::Drop },
        Root::SlideAuthors if matches!(n, "cmAuthor" | "author") => person(&mut v, who, "name"),
        Root::SlideComments => {
            if matches!(n, "cm" | "reply") {
                set(&mut v, "dt", None);
                set(&mut v, "created", Some(NO_DATE));
            }
            // Of reactions and tasks.
            if matches!(n, "instance" | "event") {
                set(&mut v, "time", Some(NO_DATE_Z));
            }
        }
        Root::SlideChanges if n == "chgData" => {
            person(&mut v, who, "name");
            set(&mut v, "dt", Some(NO_DATE_Z));
        }
        Root::SlideRevisions if n == "client" => set(&mut v, "dt", Some(NO_DATE_Z)),
        Root::Workbook if n == "fileSharing" => person(&mut v, who, "userName"),
        // The view that each one has of a shared workbook: «Name - Personal View».
        Root::Workbook if n == "customWorkbookView" && value("personalView").is_some_and(|p| matches!(p, "1" | "true")) => {
            if let Some(i) = attrs.iter().position(|a| a.name == "name") {
                let (name, rest) = attrs[i].value.rfind(" - ").map_or((attrs[i].value, ""), |k| attrs[i].value.split_at(k));
                if let Some(new) = who.of(name) {
                    v.push((i, Some(new + rest)));
                }
            }
        }
        // The folder where it was, that has the name of whoever uses the computer.
        Root::Workbook if n == "absPath" => return if held { Do::DropHeld } else { Do::Drop },
        Root::Sheet if n == "scenario" => {
            person(&mut v, who, "user");
            let i = attrs.iter().position(|a| a.name == "comment");
            v.extend(i.and_then(|i| Some((i, Some(who.renamed_in(attrs[i].value)?)))));
        }
        Root::Pivot if up.is_empty() => person(&mut v, who, "refreshedBy"),
        Root::Revisions => match n {
            "header" => {
                person(&mut v, who, "userName");
                set(&mut v, "dateTime", Some(NO_DATE));
            }
            "userInfo" => {
                person(&mut v, who, "name");
                set(&mut v, "dateTime", Some(NO_DATE));
            }
            "rcmt" => person(&mut v, who, "author"),
            _ => {}
        },
        Root::Rels if n == "Relationship" && value("Type").is_some_and(|t| t.ends_with("/attachedTemplate")) => {
            if let Some((i, f)) = attrs.iter().enumerate().find(|a| a.1.name == "Target").and_then(|(i, a)| Some((i, file_name(a.value)?))) {
                v.push((i, Some(f.into())));
            }
        }
        _ => {}
    }
    if v.is_empty() { Do::Nothing } else { Do::Attrs(v) }
}
/// Whether an element goes whole if a certain one is found inside.
fn holds(root: Root, depth: usize, n: &str) -> bool {
    match root {
        Root::Workbook => depth == 1 && n == "AlternateContent",
        Root::SlideAuthors => depth == 3 && n == "ext",
        _ => false,
    }
}
/// `2026-01-31 09:30`.
fn is_minute(t: &str) -> bool {
    t.len() == 16 && t.bytes().zip(*b"0000-00-00 00:00").all(|(b, k)| if k == b'0' { b.is_ascii_digit() } else { b == k })
}
/// The name of the file, if there is a folder before it.
fn file_name(path: &str) -> Option<&str> {
    let i = path.rfind(['/', '\\']).map(|i| i + 1).max(path.rfind("%5C").map(|i| i + 3))?;
    Some(&path[i..])
}

/// `Some(None)`: it stays as it is. `None`: it is broken.
fn rewritten(x: &str, kind: Root, who: &mut People) -> Option<Option<String>> {
    let b = x.as_bytes();
    let mut o = String::new();
    // What is already in `o`, and where the reading goes.
    let (mut done, mut i) = (0, 0);
    let mut up: Vec<&str> = vec![];
    // Up to where it is taken out: how many were open around it, and whether its tags stay.
    let mut out: Option<(usize, bool)> = None;
    // One that may have to go: how many were open around it, where it starts, and `o` and `done` then.
    let mut held: Option<(usize, usize, usize, usize)> = None;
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
            if up.pop()? != x[a + 2..end - 1].trim_end() {
                return None;
            }
            if let Some((_, tags)) = out.filter(|t| t.0 == up.len()) {
                done = if tags { a } else { end };
                out = None;
            }
            held = held.filter(|h| h.0 != up.len());
            end
        } else {
            let end = end_of_tag(b, a)?;
            let (name, attrs) = tag(x, a, end)?;
            let empty = b[end - 2] == b'/';
            if out.is_none() {
                if !empty && held.is_none() && holds(kind, up.len(), local(name)) {
                    held = Some((up.len(), a, o.len(), done));
                }
                match what(kind, &up, name, &attrs, if empty { "" } else { &x[end..] }, held.is_some(), who) {
                    Do::Nothing => {}
                    Do::Drop => {
                        o.push_str(&x[done..a]);
                        done = end;
                        out = (!empty).then_some((up.len(), false));
                    }
                    Do::DropHeld => {
                        let (depth, start, len, before) = held.take()?;
                        o.truncate(len);
                        o.push_str(&x[before..start]);
                        out = Some((depth, false));
                    }
                    Do::Text(t) => {
                        o.push_str(&x[done..end]);
                        o.push_str(&t);
                        done = end;
                        out = (!empty).then_some((up.len(), true));
                    }
                    Do::Attrs(mut v) => {
                        v.sort_by_key(|x| x.0);
                        for (k, new) in v {
                            let at = &attrs[k];
                            o.push_str(&x[done..at.all.0]);
                            if let Some(new) = new {
                                o.push_str(&format!(" {}=\"{}\"", at.name, new.replace('"', "&quot;")));
                            }
                            done = at.all.1;
                        }
                    }
                }
            }
            if !empty {
                if up.len() == MOST_NESTED {
                    return None;
                }
                up.push(name);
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

    fn go(x: &str, dates: bool) -> Option<Option<String>> {
        let Some((root, _, Ok(x))) = known(x.as_bytes(), "a.xml") else { return Some(None) };
        rewritten(&x, root, &mut People::new(dates))
    }
    fn one(x: &str, dates: bool) -> String {
        let o = go(x, dates).expect("well formed").unwrap_or(x.into());
        assert_eq!(go(&o, dates).unwrap(), None, "again, nothing: {o}");
        o
    }
    const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";

    #[test]
    fn paths_that_stay_are_told() {
        let rel = |t: &str, mode: &str| format!("<Relationships><Relationship Id=\"a\" Type=\"t\" Target=\"{t}\"{mode}/></Relationships>");
        let outside = " TargetMode=\"External\"";
        for t in ["file:///home/ana/x", "FILE:///x", "C:\\Users\\ana\\x", "\\\\server\\x", "/home/ana/x"] {
            assert!(names_files("a/_rels/b.xml.rels", rel(t, outside).as_bytes()), "{t}");
        }
        for (t, m) in [("/xl/a.xml", ""), ("x.xlsx", outside), ("https://a.b/file:", outside), ("mailto:x", outside), ("", outside), ("ñ", outside)] {
            assert!(!names_files("a/_rels/b.xml.rels", rel(t, m).as_bytes()), "{t}");
        }
        assert!(names_files("xl/connections.xml", b"<webPr url=\"file:///a\"/>") && !names_files("xl/connections.xml", b"<webPr url=\"https://a\"/>"));
        assert!(names_files("Object 1/content.xml", b"<chart:chart ro:chartLink=\"file:///a.xlsx - -\"/>"));
        assert!(names_files("content.xml", b"<a xlink:href=\"file:///a\"/>") && !names_files("content.xml", b"<p>file:///a</p>"));
    }
    #[test]
    fn each_kind_of_part() {
        let x = format!("<w:document {W}><w:ins w:id='1' w:author=\"Ana &gt; Co\" w:date=\"2026-01-02T03:04:05Z\"><w:t>Ana &amp; b</w:t></w:ins><w:del w:author='Luis' w:initials=\"LP\"/><w:ins w:author=\"Ana &gt; Co\"/></w:document>");
        assert_eq!(one(&x, true), format!("<w:document {W}><w:ins w:id='1' w:author=\"Author1\"><w:t>Ana &amp; b</w:t></w:ins><w:del w:author=\"Author2\" w:initials=\"A2\"/><w:ins w:author=\"Author1\"/></w:document>"));
        assert!(one(&x, false).contains("w:date=\"2026"));
        let core = "<?xml version=\"1.0\"?><!-- <a> --><cp:coreProperties xmlns:cp=\"http://x/core-properties\"><dc:title>T</dc:title><dc:creator>Ana</dc:creator><cp:lastModifiedBy/><dcterms:created>x</dcterms:created></cp:coreProperties>";
        assert_eq!(one(core, true), "<?xml version=\"1.0\"?><!-- <a> --><cp:coreProperties xmlns:cp=\"http://x/core-properties\"><dc:title>T</dc:title><dcterms:created>x</dcterms:created></cp:coreProperties>");
        let app = "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Template>C:\\Users\\ana\\Carta.dotx</Template><Company>ACME</Company><Pages>2</Pages></Properties>";
        assert_eq!(one(app, true).split_once('>').unwrap().1, "<Template>Carta.dotx</Template><Pages>2</Pages></Properties>");
        let notes = "<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors><author>Ana</author><author>tc={1-2}</author><author/></authors><commentList/></comments>";
        assert_eq!(one(notes, true), notes.replace(">Ana<", ">Author1<"));
        let persons = "<personList xmlns=\"http://x/spreadsheetml/x\"><person displayName=\"Ana\" id=\"{1}\" userId=\"S::ana@x::1\" providerId=\"AD\"/></personList>";
        assert_eq!(one(persons, true), "<personList xmlns=\"http://x/spreadsheetml/x\"><person displayName=\"Author1\" id=\"{1}\" userId=\"Author1\" providerId=\"None\"/></personList>");
        let slides = "<p:cmAuthorLst xmlns:p=\"http://x/presentationml/x\"><p:cmAuthor id=\"0\" name=\"Ana P\" initials=\"AP\"><p:extLst><p:ext uri=\"{1}\"><p15:presenceInfo userId=\"a@x\"/></p:ext><p:ext uri=\"{2}\"/></p:extLst></p:cmAuthor></p:cmAuthorLst>";
        assert_eq!(one(slides, true), "<p:cmAuthorLst xmlns:p=\"http://x/presentationml/x\"><p:cmAuthor id=\"0\" name=\"Author1\" initials=\"A1\"><p:extLst><p:ext uri=\"{2}\"/></p:extLst></p:cmAuthor></p:cmAuthorLst>");
        let book = "<workbook xmlns=\"http://x/spreadsheetml/x\"><fileSharing userName=\"Ana\" readOnlyRecommended=\"1\"/><mc:AlternateContent><mc:Choice Requires=\"x15\"><x15ac:absPath url=\"C:\\Users\\ana\\\"/></mc:Choice></mc:AlternateContent><sheets/></workbook>";
        assert_eq!(one(book, true), "<workbook xmlns=\"http://x/spreadsheetml/x\"><fileSharing userName=\"Author1\" readOnlyRecommended=\"1\"/><sheets/></workbook>");
        let rels = "<Relationships xmlns=\"http://x/package/x\"><Relationship Id=\"r1\" Type=\"http://x/attachedTemplate\" Target=\"file:///C:\\Users\\ana\\N.dotm\" TargetMode=\"External\"/><Relationship Id=\"r2\" Type=\"http://x/image\" Target=\"media/a.png\"/></Relationships>";
        assert_eq!(one(rels, true), rels.replace("file:///C:\\Users\\ana\\", ""));
        let odt = "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"><office:annotation><dc:creator>Ana</dc:creator><dc:date>2026-01-01T00:00:00</dc:date><meta:creator-initials>AP</meta:creator-initials><text:p>Ana</text:p></office:annotation><text:p><text:creator>Ana</text:creator></text:p></office:document-content>";
        assert_eq!(one(odt, true), odt.replacen(">Ana<", ">Author1<", 1).replace("2026-01-01T00:00:00", NO_DATE).replace("<meta:creator-initials>AP</meta:creator-initials>", ""));
        // A thread kept in one note.
        let thread = "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"><office:annotation><dc:creator>Ana</dc:creator><text:p>Ana (2026-01-01 11:00):</text:p><text:p>Eva (hoy):</text:p><text:p>Eva &amp; co (2026-01-02 11:00):</text:p></office:annotation></office:document-content>";
        let named = thread.replace("Ana<", "Author1<").replace("Ana (", "Author1 (").replace("Eva &amp; co", "Author2");
        assert_eq!(one(thread, false), named);
        assert_eq!(one(thread, true), named.replace(" (2026-01-01 11:00)", "").replace(" (2026-01-02 11:00)", ""));
        // And as LibreOffice has it.
        let thread = "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"><office:annotation><dc:creator>Ana</dc:creator><loext:threaded-comment loext:id=\"{1}\" loext:date-time=\"2026-01-01T10:00:00\" loext:person-id=\"{2}\"><loext:text>Hola</loext:text><loext:reply loext:id=\"{3}\" loext:date-time=\"2026-01-01T10:00:00\" loext:person-id=\"{2}\"><loext:text>x</loext:text></loext:reply></loext:threaded-comment></office:annotation><loext:persons><loext:person loext:person-id=\"{2}\" loext:display-name=\"Ana\" loext:user-id=\"ana@x\" loext:provider-id=\"AD\"/></loext:persons></office:document-content>";
        let named = thread.replace(">Ana<", ">Author1<").replace("\"Ana\"", "\"Author1\"").replace("ana@x", "Author1").replace("\"AD\"", "\"None\"");
        assert_eq!(one(thread, false), named);
        assert_eq!(one(thread, true), named.replace(" loext:date-time=\"2026-01-01T10:00:00\"", ""));
        // One of somebody else is not touched, whatever it says.
        let own = "<mine author=\"Ana\"><creator>Ana</creator></mine>";
        assert_eq!(one(own, true), own);
    }
    #[test]
    fn broken_ones_are_told() {
        for x in ["<w:p", "<a><b></a", "</a>", "<a x=\"1></a>", "<!-- ", "<a x></a>"] {
            let x = format!("<w:document {W}>{x}");
            assert!(go(&format!("{x} author"), true).is_none(), "{x}");
        }
    }
    const CORE: &str = "<cp:coreProperties xmlns:cp=\"http://x/core-properties\"><dc:creator>Zutana Gil</dc:creator></cp:coreProperties>";
    const X: &str = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";

    fn package(parts: &[(&str, &str)]) -> Arc<Vec<u8>> {
        Arc::new(Package::new(parts).write().unwrap())
    }
    fn all(b: &[u8]) -> String {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let mut n: Vec<String> = q.names().map(str::to_string).collect();
        n.sort();
        n.iter().map(|n| format!("{n}: {}\n", String::from_utf8_lossy(&q.part(n).unwrap()).replace('\0', ""))).collect()
    }
    #[test]
    fn every_part_with_somebody() {
        let odf = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"";
        for (n, x) in [
            ("ppt/changesInfos/changesInfo1.xml", "<pc:chgInfo xmlns:pc=\"http://schemas.microsoft.com/office/powerpoint/2013/main/command\"><pc:docChgLst><pc:chgData name=\"Zutana Gil\" userId=\"zutana@x\" providerId=\"AD\"/><pc:sldChg><pc:chgData name=\"Zutana Gil\" userId=\"zutana@x\" dt=\"2026-05-01T10:00:00.1\"/></pc:sldChg></pc:docChgLst></pc:chgInfo>".to_string()),
            ("ppt/revisionInfo.xml", "<p1510:revInfo xmlns:p1510=\"http://schemas.microsoft.com/office/powerpoint/2015/10/main\"><p1510:revLst><p1510:client id=\"{1}\" dt=\"2026-05-01T10:00:00\"/></p1510:revLst></p1510:revInfo>".into()),
            ("ppt/comments/modernComment_1.xml", "<p188:cmLst xmlns:p188=\"http://schemas.microsoft.com/office/powerpoint/2018/8/main\"><p188:cm authorId=\"{1}\" created=\"2026-05-01T10:00:00\"><r:rxn><r:instance time=\"2026-05-01T10:00:00\" authorId=\"{1}\"/></r:rxn></p188:cm></p188:cmLst>".into()),
            ("ppt/authors.xml", "<p188:authorLst xmlns:p188=\"http://schemas.microsoft.com/office/powerpoint/2018/8/main\"><p188:author id=\"{1}\" name=\"Zutana Gil\" initials=\"ZG\" userId=\"S::zutana@x\" providerId=\"AD\"/></p188:authorLst>".into()),
            ("word/commentsExtensible.xml", "<w16cex:commentsExtensible xmlns:w16cex=\"http://schemas.microsoft.com/office/word/2018/wordml/cex\"><w16cex:commentExtensible w16cex:dateUtc=\"2026-05-01T10:00:00Z\"><cr:reaction><cr:reactionInfo dateUtc=\"2026-05-01T10:00:00Z\"><cr:user userId=\"S::zutana@x\" userProvider=\"AD\" userName=\"Zutana Gil\"/></cr:reactionInfo></cr:reaction></w16cex:commentExtensible></w16cex:commentsExtensible>".into()),
            ("word/documenttasks/documenttasks1.xml", "<t:Tasks xmlns:t=\"http://schemas.microsoft.com/office/tasks/2019/documenttasks\"><t:Task><t:History><t:Event time=\"2026-05-01T10:00:00Z\"><t:Attribution userId=\"S::zutana@x\" userName=\"Zutana Gil\" userProvider=\"AD\"/></t:Event></t:History></t:Task></t:Tasks>".into()),
            ("word/document.xml", format!("<w:document {W}><w:ins w:author=\"Zutana Gil\" w:date=\"2026-05-01T10:00:00Z\" w16du:dateUtc=\"2026-05-01T09:00:00Z\"/></w:document>")),
            ("docProps/custom.xml", "<Properties xmlns=\"http://x/custom-properties\"><property name=\"_AuthorEmail\"><vt:lpwstr>zutana@x</vt:lpwstr></property><property name=\"SharedWithUsers\"><vt:lpwstr>7;#Zutana Gil</vt:lpwstr></property><property name=\"display_urn:schemas-microsoft-com:office:office#Author\"><vt:lpwstr>Zutana Gil</vt:lpwstr></property><property name=\"display_urn:schemas-microsoft-com:office:office#Editor\"><vt:lpwstr>Zutana Gil</vt:lpwstr></property><property name=\"display_urn:schemas-microsoft-com:office:office#SharedWithUsers\"><vt:lpwstr>Zutana Gil</vt:lpwstr></property><property name=\"display_urn:schemas-microsoft-com:office:office#Aprobador\"><vt:lpwstr>Fulano</vt:lpwstr></property><property name=\"_EmailSubject\"><vt:lpwstr>Asunto</vt:lpwstr></property><property name=\"Cliente\"><vt:lpwstr>ACME</vt:lpwstr></property></Properties>".into()),
            ("customXml/item2.xml", "<p:properties xmlns:p=\"http://schemas.microsoft.com/office/2006/metadata/properties\"><documentManagement><SharedWithUsers><UserInfo><DisplayName>Zutana Gil</DisplayName></UserInfo></SharedWithUsers><LastSharedByUser>Zutana Gil</LastSharedByUser></documentManagement></p:properties>".into()),
            ("VersionList.xml", "<VL:version-list xmlns:VL=\"http://openoffice.org/2001/versions-list\"><VL:version-entry VL:title=\"Version1\" VL:creator=\"Zutana Gil\"/></VL:version-list>".into()),
            ("content.xml", format!("<office:document-content {odf}><table:scenario table:comment=\"Creado por Zutana Gil\"/><office:annotation><dc:creator><![CDATA[Zutana Gil]]></dc:creator></office:annotation></office:document-content>")),
            ("xl/pivotCache/pivotCacheDefinition1.xml", format!("<pivotCacheDefinition {X} refreshedBy=\"Zutana Gil\" refreshedDate=\"46000\"/>")),
            ("xl/worksheets/sheet1.xml", format!("<worksheet {X}><scenarios><scenario name=\"Mejor\" user=\"Zutana Gil\" comment=\"Creado por Zutana Gil\"/></scenarios></worksheet>")),
            ("xl/revisions/revisionLog1.xml", format!("<revisions {X}><rcmt cell=\"A1\" author=\"Zutana Gil\"/></revisions>")),
            ("xl/revisions/revisionHeaders.xml", format!("<headers {X}><header userName=\"Zutana Gil\" dateTime=\"2026-05-01T10:00:00\"/></headers>")),
            ("xl/revisions/userNames.xml", format!("<users {X}><userInfo name=\"Zutana Gil\" dateTime=\"2026-05-01T10:00:00\"/></users>")),
            ("xl/workbook.xml", format!("<workbook {X}><customWorkbookViews><customWorkbookView name=\"Zutana Gil - Vista personalizada\" personalView=\"1\"/><customWorkbookView name=\"Imprimir\"/></customWorkbookViews></workbook>")),
        ] {
            // The properties are not where they usually are, but where the package says.
            let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"r\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"/package/services/metadata/core-properties/a1.psmdcp\"/></Relationships>";
            let b = package(&[("_rels/.rels", rels), ("package/services/metadata/core-properties/a1.psmdcp", CORE), (n, &x)]);
            assert!(all(&b).contains(&x), "{n}");
            let mut who = People::new(true);
            let o = Arc::new(who.remove(&b).expect(n));
            let t = all(&o);
            assert!(!who.failed && !who.unseen && !t.to_lowercase().contains("zutana") && !t.contains("2026-05"), "{n}: {t}");
            assert!(["ACME", "Cliente", "Asunto", "#Aprobador", "Fulano", "Imprimir", "Mejor", "Version1"].iter().all(|k| x.contains(k) == t.contains(k)), "{t}");
            // Again, by somebody that knows nothing: it is as it was.
            assert!(People::new(true).remove(&o).is_none(), "{n}");
        }
    }
    #[test]
    fn nobody_becomes_another() {
        let part = |names: &[&str]| format!("<w:document {W}>{}</w:document>", names.iter().map(|n| format!("<w:ins w:author=\"{n}\"/>")).collect::<String>());
        let b = package(&[("word/document.xml", &part(&["Ana", "Author3"])), ("word/a.xml", &part(&["Luis"])), ("word/b.xml", &part(&["Eva"]))]);
        let t = all(&People::new(true).remove(&b).unwrap());
        // In the order of the names of the parts, after those that there were.
        assert!(t.contains("a.xml: ") && t.contains(&part(&["Author4"])) && t.contains(&part(&["Author5"])) && t.contains(&part(&["Author6", "Author3"])), "{t}");
        for _ in 0..8 {
            assert_eq!(all(&People::new(true).remove(&b).unwrap()), t);
        }
        // Those of a document inside count too, and two looks of the same saving agree.
        let inner = package(&[("word/document.xml", &part(&["Author9"]))]);
        let mut q = Package::new(&[("word/document.xml", &part(&["Ana"]))]);
        q.set("word/embeddings/a.docx", inner.to_vec());
        let mut who = People::new(true);
        assert!(all(&who.remove(&Arc::new(q.write().unwrap())).unwrap()).contains("\"Author10\""));
        let t = all(&who.remove(&package(&[("word/document.xml", &part(&["Eva", "Ana"]))])).unwrap());
        assert!(t.contains(&part(&["Author11", "Author10"])), "{t}");
    }
    #[test]
    fn parts_of_others() {
        // In letters of another kind, or called as ours: theirs, and nobody is held back by them.
        let mine = "<comments><authors><author>Cervantes</author></authors></comments>";
        let mut q = Package::new(&[("docProps/core.xml", CORE), ("customXml/item1.xml", mine), ("customXml/item3.xml", &format!("<comments {X}><authors><author>Cervantes</author></authors></comments>"))]);
        q.set("customXml/item2.xml", b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><a author=\"Jos\xE9\"/>".to_vec());
        let mut who = People::new(true);
        let t = all(&who.remove(&Arc::new(q.write().unwrap())).unwrap());
        assert!(!who.failed && !t.contains("Zutana") && t.matches("Cervantes").count() == 2 && t.contains("Jos"), "{t}");
        // One of ours that cannot be read is told, and the others are cleaned all the same.
        q.set("word/comments.xml", format!("<w:comments {W}><w:comment w:author=\"Jos").bytes().chain([0xE9]).chain(*b"\"/></w:comments>").collect());
        let mut who = People::new(true);
        assert!(!all(&who.remove(&Arc::new(q.write().unwrap())).unwrap()).contains("Zutana") && who.failed);
        // In two bytes it goes back as it came.
        for wide in [Wide { big: false, mark: true }, Wide { big: true, mark: true }, Wide { big: false, mark: false }] {
            let x = format!("<w:comments {W}><w:comment w:author=\"José\"/></w:comments>");
            let mut q = Package::new(&[]);
            q.set("word/comments.xml", wide.bytes(&x));
            let mut q = Package::from_bytes(People::new(true).remove(&Arc::new(q.write().unwrap())).unwrap()).unwrap();
            assert_eq!(q.part("word/comments.xml").unwrap(), wide.bytes(&x.replace("José", "Author1")));
        }
    }
    #[test]
    fn what_cannot_be_looked_at_is_told() {
        for (n, b) in [("word/embeddings/oleObject1.bin", &b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"[..]), ("word/embeddings/a.docx", b"\xD0\xCF\x11\xE0"), ("Object 1", b"\xD0\xCF\x11\xE0"), ("xl/embeddings/a.xls", b"\xD0\xCF"), ("word/embeddings/b.docx", b"PK\x03\x04 broken")] {
            let mut q = Package::new(&[("docProps/core.xml", CORE)]);
            q.set(n, b.to_vec());
            let mut who = People::new(true);
            assert!(!all(&who.remove(&Arc::new(q.write().unwrap())).unwrap()).contains("Zutana"));
            assert!(who.unseen && !who.failed, "{n}");
        }
    }
    /// In an .xlsb the comments are not XML.
    #[test]
    fn binary_workbooks_are_told() {
        let mut q = Package::new(&[("docProps/core.xml", CORE)]);
        q.set("xl/workbook.bin", vec![1]);
        q.set("xl/comments1.bin", b"Zutana Gil".to_vec());
        let b = q.write().unwrap();
        let mut who = People::new(true);
        assert!(!all(&who.remove(&Arc::new(b.clone())).unwrap()).contains("creator") && who.failed && !who.unseen);
        let mut q = Package::new(&[("docProps/core.xml", CORE)]);
        q.set("xl/embeddings/e0.xlsb", b);
        let mut who = People::new(true);
        assert!(who.remove(&Arc::new(q.write().unwrap())).is_some() && !who.failed && who.unseen);
    }
    /// One bigger than what may be read of it is not even read.
    #[test]
    fn huge_documents_inside_are_not_read() {
        let mut q = Package::new(&[("docProps/core.xml", CORE)]);
        let huge = [&b"PK"[..], &vec![b'P'; MOST[DEPTH - 1] as usize]].concat();
        (0..2).for_each(|i| q.set(&format!("word/embeddings/{i}.docx"), huge.clone()));
        let b = Arc::new(q.write().unwrap());
        let before = crate::READ.get();
        let mut who = People::new(true);
        assert!(who.remove(&b).is_some() && who.unseen && !who.failed);
        assert!(crate::READ.get() - before < 1 << 20, "{}", crate::READ.get() - before);
    }
    /// Many small ones with a lot inside: there is one limit for all of them.
    #[test]
    fn documents_inside_share_a_limit() {
        let mut inner = Package::new(&[]);
        inner.set("word/document.xml", format!("<w:document {W}><!--author{}--></w:document>", " ".repeat(40 << 20)).into_bytes());
        let inner = inner.write().unwrap();
        let mut q = Package::new(&[("docProps/core.xml", CORE)]);
        for i in 0..40 {
            q.set(&format!("word/embeddings/{i}.docx"), inner.clone());
        }
        let b = Arc::new(q.write().unwrap());
        let mut who = People::new(true);
        assert!(!all(&who.remove(&b).unwrap()).contains("Zutana") && who.unseen);
        assert!(who.read[DEPTH - 1] <= MOST[DEPTH - 1], "{:?}", who.read);
    }
    /// They do not fit: what was read for nothing counts, and no more of them are looked at.
    #[test]
    fn documents_inside_that_do_not_fit_are_read_once() {
        let mut heavy = Package::new(&[]);
        heavy.set("word/document.xml", vec![b' '; (MOST[0] + (1 << 20)) as usize]);
        let heavy = heavy.write().unwrap();
        let mut inner = Package::new(&[]);
        (0..4).for_each(|i| inner.set(&format!("word/embeddings/{i}.docx"), heavy.clone()));
        let inner = inner.write().unwrap();
        let mut q = Package::new(&[("docProps/core.xml", CORE)]);
        (0..6).for_each(|i| q.set(&format!("word/embeddings/{i}.docx"), inner.clone()));
        let b = Arc::new(q.write().unwrap());
        let mut who = People::new(true);
        let before = crate::READ.get();
        let o = who.remove(&b).unwrap();
        let read = crate::READ.get() - before;
        assert!(who.unseen && !who.failed && !all(&o).contains("Zutana"));
        // Once for the numbers and another one to take them out.
        assert!(read < 2 * MOST[0] + (8 << 20), "{} MB", read >> 20);
        // Nor what says where the properties are.
        let mut heavy = Package::new(&[]);
        heavy.set("_rels/.rels", vec![b' '; (MOST[1] + (1 << 20)) as usize]);
        let heavy = heavy.write().unwrap();
        let mut q = Package::new(&[("docProps/core.xml", CORE)]);
        (0..4).for_each(|i| q.set(&format!("word/embeddings/{i}.docx"), heavy.clone()));
        let b = Arc::new(q.write().unwrap());
        let before = crate::READ.get();
        assert!(People::new(true).remove(&b).is_some());
        let read = crate::READ.get() - before;
        assert!(read < 2 * MOST[1] + (8 << 20), "{} MB", read >> 20);
    }
    /// What somebody wrote stays: only whole names are others.
    #[test]
    fn comments_of_scenarios_are_kept() {
        let sheet = |user: &str, c: &str| format!("<worksheet {X}><scenarios><scenario user=\"{user}\" comment=\"{c}\"/></scenarios></worksheet>");
        let long = format!("Creado por Admin&#10;{}", "más ".repeat(3000));
        for (user, was, now) in [
            ("Admin", "Administración propone subir un 2 %", None),
            ("Ana", "Analizar con proveedores: Anabel, Susana, _Ana", None),
            ("Ana", "Creado por Ana el 3/5&#10;Ana: &quot;subir&quot; (Ana)", Some("Creado por Author1 el 3/5&#10;Author1: &quot;subir&quot; (Author1)")),
            ("Admin", &long, Some(&long.replace("Admin", "Author1"))),
            ("Ñu &amp; Co", "De Ñu &amp; Co, no de Ñu", Some("De Author1, no de Ñu")),
            ("amp", "a &amp; b, amp", Some("a &amp; b, Author1")),
            ("O'Hara", "de O&apos;Hara y O'Hara", Some("de Author1 y Author1")),
        ] {
            assert_eq!(one(&sheet(user, was), true), sheet("Author1", now.unwrap_or(was)));
        }
        // One of a letter may be a word: it stays and is told, unless it is of a longer name or is not there.
        for (was, told) in [("A favor", true), ("de A.", true), ("Ana, B &amp; b", false), ("de A Gil", false)] {
            let mut who = People::new(true);
            who.of("A Gil");
            let o = rewritten(&sheet("A", was), Root::Sheet, &mut who).unwrap().unwrap();
            assert!(who.failed == told && o.contains(&format!("comment=\"{}\"", was.replace("A Gil", "Author1"))), "{was}: {o}");
        }
        // The longest of the names that are there.
        let x = format!("<worksheet {X}><scenario user=\"Ana\"/><scenario user=\"Ana Gil\" comment=\"Ana Gil y Ana\"/></worksheet>");
        assert!(one(&x, true).contains("comment=\"Author2 y Author1\""));
        // The author is not elsewhere, and gets a number.
        let b = package(&[("docProps/core.xml", CORE), ("xl/worksheets/sheet1.xml", &sheet("", "Creado por Zutana Gil, Zutanas"))]);
        assert!(all(&People::new(true).remove(&b).unwrap()).contains(&sheet("", "Creado por Author1, Zutanas")));
        // Too many to look at them all: they stay, and it is told.
        let mut who = People { looks: MOST_LOOKS, ..People::new(true) };
        let x = sheet("Ana", "de Ana");
        assert!(rewritten(&x, Root::Sheet, &mut who).unwrap().unwrap().contains("\"de Ana\"") && who.failed);
    }
    /// The same name many times: neither a huge comment nor many of them take much.
    #[test]
    fn comments_full_of_names() {
        let sheet = |c: &str, n: usize| format!("<worksheet {X}><scenarios><scenario user=\"an\"/>{}</scenarios></worksheet>", format!("<scenario comment=\"{c}\"/>").repeat(n));
        let mut who = People::new(true);
        let x = sheet(&"an ".repeat(MOST_COMMENT / 3 + 1), 1);
        assert!(rewritten(&x, Root::Sheet, &mut who).unwrap().unwrap().contains("\"an an") && who.failed && who.looks == 0);
        // Those that fit are changed, up to a limit that counts each time.
        let (each, n) = (MOST_COMMENT / 3, 250);
        let mut who = People::new(true);
        let o = rewritten(&sheet(&"an ".repeat(each), n), Root::Sheet, &mut who).unwrap().unwrap();
        let changed = o.matches("Author1 Author1").count() / (each / 2);
        assert!(who.failed && changed > 0 && changed <= MOST_LOOKS / (each * EACH_LOOK) && changed < n, "{changed}");
    }
    /// A name as long as the file is not gone through again for each comment.
    #[test]
    fn a_huge_name_costs_once() {
        let x = format!("<worksheet {X}><scenarios><scenario user=\"{}\"/>{}</scenarios></worksheet>", "a".repeat(20 << 20), "<scenario comment=\"de Ana\"/>".repeat(3000));
        let mut who = People::new(true);
        let t = testdir::CpuTimer::start();
        let o = rewritten(&x, Root::Sheet, &mut who).unwrap().unwrap();
        assert!(!who.failed && o.len() < 1 << 20 && o.matches("de Ana").count() == 3000);
        assert!(t.elapsed().as_secs_f64() < 3.0, "{:?}", t.elapsed());
    }
    /// The columns of a library are of the user, and the document may show them.
    #[test]
    fn columns_with_people_are_kept() {
        let x = "<p:properties xmlns:p=\"http://schemas.microsoft.com/office/2006/metadata/properties\"><documentManagement><Aprobador><UserInfo><DisplayName>Ana</DisplayName></UserInfo></Aprobador>@</documentManagement></p:properties>";
        let shared = |n: &str| x.replace('@', &format!("<SharedWithUsers><UserInfo><DisplayName>{n}</DisplayName><AccountId>7</AccountId></UserInfo></SharedWithUsers>"));
        assert_eq!(one(&shared("Ana"), true), shared("Author1"));
        assert_eq!(one(&x.replace('@', ""), true), x.replace('@', ""));
    }
    #[test]
    fn an_empty_date_stays_so() {
        for d in ["<dc:date/>", "<dc:date></dc:date>"] {
            let x = format!("<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\"><office:annotation>{d}<text:p>a</text:p></office:annotation></office:document-content>");
            assert_eq!(one(&x, true), x);
        }
    }
    /// The root is looked for only at the start, and elements have a limit.
    #[test]
    fn odd_roots() {
        let far = format!("<!--{}--><w:document {W}/>", " ".repeat(HEAD));
        assert!(matches!(known(far.as_bytes(), "word/document.xml"), Some((_, _, Err(())))) && known(far.as_bytes(), "customxml/item1.xml").is_none());
        let many = format!("<worksheet {X}{}/>", (0..1000).map(|i| format!(" xmlns:n{i}=\"u\"")).collect::<String>());
        for x in [&many, "<worksheet", "<?xml version=\"1.0\"?>", "a < b"] {
            assert!(matches!(known(x.as_bytes(), "xl/worksheets/sheet1.xml"), Some((_, _, Err(())))), "{x}");
            assert!(known(x.as_bytes(), "customxml/item1.xml").is_none());
            let mut who = People::new(true);
            who.remove(&package(&[("xl/worksheets/sheet1.xml", x)]));
            assert!(who.failed);
        }
        for x in ["", " \n", "text"] {
            let mut who = People::new(true);
            assert!(who.remove(&package(&[("Configurations2/accelerator/current.xml", x), ("customXml/item1.xml", &many)])).is_none() && !who.failed);
        }
        assert!(go(&format!("<w:document {W}><w:p author=\"\"{}/></w:document>", " a=\"\"".repeat(MOST_ATTRS)), true).is_none());
        // Letters of two bytes cut in the middle.
        for n in 0..4 {
            let x = format!("<w:document {W}>{}{}<w:ins w:author=\"Ana\"/></w:document>", " ".repeat(n), "ñ€😀".repeat(HEAD / 4));
            assert!(one(&x, true).contains("Author1"));
            let w = Wide { big: false, mark: true }.bytes(&x);
            assert!(matches!(known(&w, "word/document.xml"), Some((Root::Word, Some(_), Ok(y))) if y == x));
        }
    }
    #[test]
    fn many_containers_are_not_read_again_and_again() {
        let t = testdir::CpuTimer::start();
        // Closed as another one, so it is broken; and well closed, nested and in a row.
        let n = 40_000;
        for x in [
            format!("<workbook {X}>{}</workbook>", "<a:AlternateContent></b:AlternateContent>".repeat(n)),
            format!("<workbook {X}>{}</workbook>", "<a:AlternateContent>".repeat(n)),
            format!("<workbook {X}>{}</workbook>", "<a:AlternateContent><absPath/></a:AlternateContent>".repeat(n)),
            format!("<workbook {X}>{}{}</workbook>", "<a:AlternateContent>".repeat(n), "</a:AlternateContent>".repeat(n)),
            format!("<p:cmAuthorLst xmlns:p=\"http://x/presentationml/x\"><p:cmAuthor><p:extLst>{}</p:extLst></p:cmAuthor></p:cmAuthorLst>", "<p:ext></q:ext>".repeat(n)),
            format!("<worksheet {X}>{}</worksheet>", (0..n).map(|i| format!("<scenario user=\"u{i}\" comment=\"c{i}\"/>")).collect::<String>()),
            format!("<comments {X}><authors>{}</authors></comments>", "<author>  <!-- -->".repeat(n)),
        ] {
            let _ = go(&x, true);
        }
        assert!(t.elapsed().as_secs_f32() < 5., "{:?}", t.elapsed());
    }
    #[test]
    fn a_whole_file() {
        let inner = Package::new(&[("docProps/core.xml", CORE)]).write().unwrap();
        let mut q = Package::new(&[("docProps/core.xml", CORE), ("word/settings.xml", "<w:settings><w:removePersonalInformation/><w:removeDateAndTime w:val=\"0\"/></w:settings>")]);
        q.set("word/embeddings/a.docx", inner);
        let b = q.write().unwrap();
        assert_eq!(asked(&mut Package::from_bytes(b.clone()).unwrap()), Some(false));
        let b = Arc::new(People::new(true).remove(&Arc::new(b)).unwrap());
        let mut q = Package::from_shared(b.clone()).unwrap();
        let clean = CORE.replace("<dc:creator>Zutana Gil</dc:creator>", "");
        assert_eq!(q.part("docProps/core.xml").unwrap(), clean.as_bytes());
        let mut inner = Package::from_bytes(q.part("word/embeddings/a.docx").unwrap()).unwrap();
        assert_eq!(inner.part("docProps/core.xml").unwrap(), clean.as_bytes());
        assert!(People::new(true).remove(&b).is_none(), "without anything to take out, nothing");
    }
}
