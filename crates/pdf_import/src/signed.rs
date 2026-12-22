//! Signed PDFs (ISO 32000-2, 12.8): the signature fields of a file and the bytes each
//! signature covers; whether the updates appended after a signature changed what it signed;
//! and the incremental update that adds a new signature.
//!
//! Everything comes from untrusted files: the fields visited, the nesting, the size of the
//! signatures and the objects compared are bounded, and nothing panics. The cryptography is
//! not here (crate `signatures`): this module only knows the PDF.
use crate::file::File;
use crate::object::{Dict, Lexer, Obj, Tok};
use crate::Error;
use std::collections::{BTreeMap, HashSet};

/// Largest signature (`/Contents`, decoded) read.
pub const MAX_CONTENTS: usize = 1 << 20;
/// Field dictionaries visited, at most, and how deep the field tree may go.
const MAX_VISITS: usize = 4096;
const MAX_DEPTH: usize = 16;
/// Signature fields kept.
pub const MAX_FIELDS: usize = 64;
/// Objects compared between a signed revision and the file, at most.
const MAX_COMPARED: usize = 200_000;

/// A signature field and its signature dictionary, as they are in the file.
#[derive(Clone, Debug, Default)]
pub struct Field {
    /// Full name of the field (`/T` of it and its parents).
    pub name: String,
    pub filter: Vec<u8>,
    pub sub_filter: Vec<u8>,
    pub byte_range: Vec<i64>,
    /// The signature (`/Contents`), with the padding zeros it was reserved with.
    pub contents: Vec<u8>,
    /// Where the hex string of `/Contents` is, from `<` to just past `>`, in the file.
    pub gap: Option<(usize, usize)>,
    /// `/M`, as written (`D:20261222103000+01'00'`).
    pub time: Option<Vec<u8>>,
    pub reason: Option<String>,
    pub location: Option<String>,
    /// `/Name`: who signed, as the signer's program wrote it.
    pub signer: Option<String>,
    /// A document timestamp (`/Type /DocTimeStamp`), not a signature.
    pub timestamp: bool,
    /// What makes this signature dictionary unusable, in English.
    pub problem: Option<String>,
}

/// The signature fields of a file.
#[derive(Debug, Default)]
pub struct Signed {
    pub fields: Vec<Field>,
    /// The file is encrypted: what its dictionaries say cannot be trusted to be read right.
    pub encrypted: bool,
}

/// Where `%PDF-` is: offsets of the file count from it when there is junk before it.
fn header(b: &[u8]) -> usize {
    b[..b.len().min(1024)].windows(5).position(|w| w == b"%PDF-").unwrap_or(0)
}

/// A text string (7.9.2.2): UTF-16BE or UTF-8 with their marks, else PDFDocEncoding (taken
/// as Latin-1, which it is for letters).
pub fn text(b: &[u8]) -> String {
    let b = &b[..b.len().min(4096)];
    if let Some(u) = b.strip_prefix(&[0xFE, 0xFF]) {
        let v: Vec<u16> = u.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&v);
    }
    if let Some(u) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(u).into_owned();
    }
    b.iter().map(|&c| c as char).collect()
}

/// The entries of the dictionary that starts at `pos` (after white space), each with where
/// its value starts and ends. `None` if there is no dictionary there.
fn entries(data: &[u8], pos: usize) -> Option<Vec<(Vec<u8>, Obj, usize, usize)>> {
    let mut l = Lexer::new(data, pos);
    if l.token()? != Tok::DictStart {
        return None;
    }
    let mut v = vec![];
    loop {
        match l.token()? {
            Tok::DictEnd => return Some(v),
            Tok::Obj(Obj::Name(k)) => {
                l.skip_white();
                let start = l.pos;
                let t = l.token()?;
                let o = l.object_from(t, 1)?;
                if v.len() >= 4096 {
                    return None;
                }
                v.push((k, o, start, l.pos));
            }
            _ => return None,
        }
    }
}

/// Past `N G obj` at `off`, checking it is object `n`.
fn object_body(data: &[u8], off: usize, n: u32) -> Option<usize> {
    let mut l = Lexer::new(data, off);
    match (l.token(), l.token(), l.token()) {
        (Some(Tok::Obj(Obj::Int(num))), Some(Tok::Obj(Obj::Int(_))), Some(Tok::Keyword(k))) if num == n as i64 && k == b"obj" => Some(l.pos),
        _ => None,
    }
}

/// Reads the signature dictionary whose entries start at `pos` of the file's data.
fn signature(f: &File, pos: usize, shift: usize, field: &mut Field) {
    let data = f.data();
    let Some(e) = entries(data, pos) else {
        field.problem = Some("the signature dictionary cannot be read".into());
        return;
    };
    // The keys that say what is signed and how may not be there twice.
    for k in [&b"Contents"[..], b"ByteRange", b"SubFilter", b"Filter", b"Type", b"M"] {
        if e.iter().filter(|x| x.0 == k).count() > 1 {
            field.problem = Some(format!("{} appears twice in the signature dictionary", String::from_utf8_lossy(k)));
            return;
        }
    }
    let get = |k: &[u8]| e.iter().find(|x| x.0 == k);
    let res = |k: &[u8]| get(k).map(|x| f.resolve(&x.1).clone());
    field.filter = res(b"Filter").and_then(|o| o.as_name().map(<[u8]>::to_vec)).unwrap_or_default();
    field.sub_filter = res(b"SubFilter").and_then(|o| o.as_name().map(<[u8]>::to_vec)).unwrap_or_default();
    field.timestamp = res(b"Type").is_some_and(|o| o.as_name() == Some(b"DocTimeStamp"));
    // Direct, as the signature covers the very bytes of the dictionary.
    field.byte_range = match get(b"ByteRange").map(|x| &x.1) {
        Some(Obj::Array(a)) if a.len() <= 64 => a.iter().map(|x| x.as_i64().unwrap_or(-1)).collect(),
        _ => vec![],
    };
    let s = |k: &[u8]| res(k).and_then(|o| o.as_str().map(text));
    field.reason = s(b"Reason");
    field.location = s(b"Location");
    field.signer = s(b"Name");
    field.time = res(b"M").and_then(|o| o.as_str().map(|x| x[..x.len().min(64)].to_vec()));
    match get(b"Contents") {
        Some((_, Obj::Str(c), a, z)) if data.get(*a) == Some(&b'<') && data.get(z - 1) == Some(&b'>') => {
            if c.len() > MAX_CONTENTS {
                field.problem = Some("the signature is too large".into());
                return;
            }
            // Only hex digits: what the lexer would skip silently is not part of a signature.
            if !data[a + 1..z - 1].iter().all(u8::is_ascii_hexdigit) {
                field.problem = Some("the signature is not a plain hex string".into());
                return;
            }
            field.contents = c.clone();
            field.gap = Some((a + shift, z + shift));
        }
        Some(_) => field.problem = Some("the signature is not a hex string".into()),
        None => field.problem = Some("the signature is missing".into()),
    }
}

/// The signature fields of a PDF and their signature dictionaries.
pub fn fields(b: &[u8]) -> Result<Signed, Error> {
    let shift = header(b);
    let f = File::open(b.to_vec(), None)?;
    let mut out = Signed { encrypted: f.encrypted(), fields: vec![] };
    let cat = f.catalog();
    let Some(form) = cat.get(b"AcroForm").map(|a| f.resolve(a).clone()) else { return Ok(out) };
    let Some(list) = form.as_dict().and_then(|d| d.get(b"Fields")).map(|x| f.resolve(x).clone()) else { return Ok(out) };
    let Some(list) = list.as_array() else { return Ok(out) };
    // (field, inherited type, name of the parent, depth)
    let mut stack: Vec<(Obj, Option<Vec<u8>>, String, usize)> = list.iter().rev().map(|o| (o.clone(), None, String::new(), 0)).collect();
    let mut seen: HashSet<u32> = HashSet::new();
    let mut values: HashSet<u32> = HashSet::new();
    let mut visits = 0;
    while let Some((node, ft, parent, depth)) = stack.pop() {
        visits += 1;
        if visits > MAX_VISITS || out.fields.len() >= MAX_FIELDS {
            break;
        }
        if let Obj::Ref(n, _) = node {
            if !seen.insert(n) {
                continue;
            }
        }
        let o = f.resolve(&node);
        let Some(d) = o.as_dict() else { continue };
        let ft = d.get(b"FT").and_then(|x| f.resolve(x).as_name().map(<[u8]>::to_vec)).or(ft);
        let part = d.get(b"T").and_then(|x| f.resolve(x).as_str().map(text)).unwrap_or_default();
        let name = match (parent.is_empty(), part.is_empty()) {
            (true, _) => part,
            (false, true) => parent,
            (false, false) => format!("{parent}.{part}"),
        };
        if let Some(Obj::Array(kids)) = d.get(b"Kids").map(|k| f.resolve(k).clone()) {
            if depth < MAX_DEPTH {
                for k in kids.iter().rev().take(MAX_VISITS) {
                    stack.push((k.clone(), ft.clone(), name.clone(), depth + 1));
                }
            }
        }
        if ft.as_deref() != Some(b"Sig") {
            continue;
        }
        let Some(v) = d.get(b"V") else { continue };
        let mut field = Field { name, ..Default::default() };
        match v {
            Obj::Ref(n, _) => {
                if !values.insert(*n) {
                    continue;
                }
                match f.offset(*n).and_then(|off| object_body(f.data(), off, *n)) {
                    Some(p) => signature(&f, p, shift, &mut field),
                    None if f.compressed(*n) => field.problem = Some("the signature dictionary is in an object stream".into()),
                    None => {
                        if f.get(*n).is_none() {
                            continue;
                        }
                        field.problem = Some("the signature dictionary cannot be found".into());
                    }
                }
            }
            Obj::Dict(_) => {
                // Inside the field: found through the field's own entries.
                let at = match &node {
                    Obj::Ref(n, _) => f.offset(*n).and_then(|off| object_body(f.data(), off, *n)),
                    _ => None,
                };
                let inner = at.and_then(|p| entries(f.data(), p)).and_then(|e| e.into_iter().find(|x| x.0 == b"V").map(|x| x.2));
                match inner {
                    Some(p) => signature(&f, p, shift, &mut field),
                    None => field.problem = Some("the signature dictionary cannot be found".into()),
                }
            }
            _ => continue,
        }
        if out.encrypted && field.problem.is_none() {
            field.problem = Some("encrypted PDF".into());
        }
        out.fields.push(field);
    }
    Ok(out)
}

/// What the updates after a signed revision did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    /// Nothing comes after it: the signature covers the whole file.
    Nothing,
    /// Only other signatures (their fields, widgets and the form) were added.
    Signatures,
    /// Annotations, metadata or other things that do not change the pages were added.
    Other,
    /// What was signed has changed (the text says what, in English), or it cannot be told.
    Changed(String),
}

impl After {
    fn rank(&self) -> u8 {
        match self {
            After::Nothing => 0,
            After::Signatures => 1,
            After::Other => 2,
            After::Changed(_) => 3,
        }
    }
    fn join(&mut self, o: After) {
        if o.rank() > self.rank() {
            *self = o;
        }
    }
}

fn changed(s: impl Into<String>) -> After {
    After::Changed(s.into())
}

fn name_of<'a>(d: &'a Dict, k: &[u8]) -> Option<&'a [u8]> {
    d.get(k).and_then(Obj::as_name)
}

fn ref_num(o: Option<&Obj>) -> Option<u32> {
    match o {
        Some(Obj::Ref(n, _)) => Some(*n),
        _ => None,
    }
}

/// The same, but for numbers written with another precision (some writers round what they
/// copy to fewer decimals): a ten-thousandth of a point cannot be seen.
fn similar(a: &Obj, b: &Obj) -> bool {
    match (a, b) {
        (Obj::Int(_) | Obj::Real(_), Obj::Int(_) | Obj::Real(_)) => match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-4,
            _ => false,
        },
        (Obj::Array(x), Obj::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| similar(x, y)),
        (Obj::Dict(x), Obj::Dict(y)) => same_except(x, y, &[]),
        _ => a == b,
    }
}

/// Equal but for these keys.
fn same_except(a: &Dict, b: &Dict, keys: &[&[u8]]) -> bool {
    let keep = |d: &Dict| -> Vec<(Vec<u8>, Obj)> {
        let mut v: Vec<(Vec<u8>, Obj)> = d.0.iter().filter(|(k, _)| !keys.contains(&k.as_slice())).cloned().collect();
        v.sort_by(|x, y| x.0.cmp(&y.0));
        v
    };
    let (a, b) = (keep(a), keep(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x.0 == y.0 && similar(&x.1, &y.1))
}

/// A field (or the widget of one) of signature type: its own `/FT` or its parent's.
fn signature_field(f: &File, d: &Dict) -> bool {
    let mut d = d.clone();
    for _ in 0..MAX_DEPTH {
        if let Some(t) = d.get(b"FT").map(|x| f.resolve(x).clone()) {
            return t.as_name() == Some(b"Sig");
        }
        match d.get(b"Parent").map(|p| f.resolve(p).clone()) {
            Some(Obj::Dict(p)) => d = p,
            _ => return false,
        }
    }
    false
}

/// Pushes the object numbers `o` points to.
fn refs_of(o: &Obj, out: &mut Vec<u32>) {
    let mut stack = vec![o];
    while let Some(o) = stack.pop() {
        match o {
            Obj::Ref(n, _) => out.push(*n),
            Obj::Array(a) => stack.extend(a.iter()),
            Obj::Dict(d) => stack.extend(d.0.iter().map(|(_, v)| v)),
            Obj::Stream(s) => stack.extend(s.dict.0.iter().map(|(_, v)| v)),
            _ => {}
        }
    }
}

/// The objects reachable from `starts`: those found and the numbers pointed at that are not
/// there. `false`: too many to tell.
struct Walk {
    seen: HashSet<u32>,
    missing: HashSet<u32>,
}

impl Walk {
    fn new() -> Walk {
        Walk { seen: HashSet::new(), missing: HashSet::new() }
    }
    /// `next` pushes the objects to follow from each one.
    fn run(&mut self, f: &File, starts: Vec<u32>, next: &mut dyn FnMut(u32, &Obj, &mut Vec<u32>)) -> bool {
        let mut stack = starts;
        while let Some(n) = stack.pop() {
            if !self.seen.insert(n) {
                continue;
            }
            if self.seen.len() > MAX_COMPARED {
                return false;
            }
            let Some(o) = f.get(n) else {
                self.missing.insert(n);
                continue;
            };
            next(n, &o, &mut stack);
        }
        true
    }
}

/// What `o` draws or needs to be drawn. Only one thing is left out: the object a signature
/// says it is about (`/Data` of its `/Reference`, which for a certified document is the
/// catalog). It is told by its shape, an array of dictionaries, which is nothing a page can
/// draw whatever else the object claims to be.
fn drawn_refs(o: &Obj, out: &mut Vec<u32>) {
    let Some(d) = plain_dict(o).filter(|d| matches!(name_of(d, b"Type"), Some(b"Sig" | b"DocTimeStamp"))) else { return refs_of(o, out) };
    for (k, v) in &d.0 {
        match v {
            Obj::Array(a) if k == b"Reference" => {
                for x in a {
                    match x {
                        Obj::Dict(r) if r.get(b"TransformMethod").is_some() => r.0.iter().filter(|(k, _)| k != b"Data").for_each(|(_, v)| refs_of(v, out)),
                        x => refs_of(x, out),
                    }
                }
            }
            v => refs_of(v, out),
        }
    }
}

fn is_type(o: &Obj, t: &[u8]) -> bool {
    o.as_dict().and_then(|d| name_of(d, b"Type")) == Some(t)
}

/// A dictionary that is not the dictionary of a stream.
fn plain_dict(o: &Obj) -> Option<&Dict> {
    match o {
        Obj::Dict(d) => Some(d),
        _ => None,
    }
}

/// An annotation that is neither shown nor printed: hidden, or not viewed as long as it is not
/// for printing nor turned on by the pointer.
fn hidden(d: &Dict) -> bool {
    let f = d.get(b"F").and_then(Obj::as_i64).unwrap_or(0);
    f & 2 != 0 || (f & 32 != 0 && f & (4 | 256) == 0)
}

/// A rectangle with no area.
fn zero_area(r: Option<&Obj>) -> bool {
    let Some(v) = r.and_then(Obj::as_array) else { return false };
    let n: Vec<f64> = v.iter().filter_map(Obj::as_f64).collect();
    n.len() == 4 && v.len() == 4 && ((n[2] - n[0]).abs() < 1e-6 || (n[3] - n[1]).abs() < 1e-6)
}

/// What is known of the signed revision to judge the changes to it: what can be seen on its
/// pages, and the objects that have a role a signature may change.
struct Judge<'a> {
    old: &'a File,
    new: &'a File,
    /// Everything the pages draw or show: their content, resources, appearances, layers.
    drawn: HashSet<u32>,
    /// The pages, by the page tree.
    pages: HashSet<u32>,
    /// The annotations of the pages, and the fields they belong to.
    shown: HashSet<u32>,
    /// How many times the document points at each object: one with a role that may change
    /// must have no other.
    uses: std::collections::HashMap<u32, u32>,
    /// The section (index in the chain of the file) that defines each changed object.
    section: std::collections::HashMap<u32, usize>,
    old_xrefs: HashSet<usize>,
    root: Option<u32>,
    info: Option<u32>,
    form: Option<u32>,
    fields: Option<u32>,
    dss: Option<u32>,
    metadata: Option<u32>,
    struct_root: Option<u32>,
    struct_top: Option<u32>,
    parent_tree: Option<u32>,
    /// The `/Annots` arrays of the pages that are objects of their own.
    annots: HashSet<u32>,
    /// Signature fields of the form that were not signed yet.
    unsigned: HashSet<u32>,
}

impl Judge<'_> {
    /// `n` has a role, and nothing but the `times` references that give it that role.
    fn only(&self, role: Option<u32>, n: u32, times: u32) -> bool {
        role == Some(n) && self.uses.get(&n).copied().unwrap_or(0) <= times
    }
    fn reached(&self, n: u32) -> bool {
        self.drawn.contains(&n) || self.shown.contains(&n) || self.annots.contains(&n) || self.pages.contains(&n)
    }
    /// A cross-reference stream of the signed revision that nothing else uses.
    fn old_xref(&self, n: u32) -> bool {
        self.old.offset(n).is_some_and(|x| self.old_xrefs.contains(&x)) && !self.reached(n) && self.uses.get(&n).is_none()
    }
    fn is_new(&self, n: u32) -> bool {
        self.old.get(n).is_none() && self.new.get(n).is_some()
    }
    /// An array that only grew: what it got is judged by `added`.
    fn grown(&self, a: &[Obj], b: &[Obj], added: &dyn Fn(&Judge, &Obj) -> After, what: &str) -> After {
        if b.len() < a.len() || b[..a.len()] != a[..] {
            return changed(format!("{what} lost or changed an entry"));
        }
        let mut r = After::Nothing;
        for x in &b[a.len()..] {
            r.join(added(self, x));
        }
        r
    }
    /// A widget added to a page: only an invisible one of a signature made in the same update.
    fn widget(&self, x: &Obj) -> After {
        let no = || changed("an annotation was added that other readers may show over the page");
        let Obj::Ref(k, _) = x else { return no() };
        if !self.is_new(*k) {
            return no();
        }
        let Some(o) = self.new.get(*k) else { return no() };
        let Some(d) = plain_dict(&o) else { return no() };
        if name_of(d, b"Subtype") != Some(b"Widget") || !signature_field(self.new, d) || !(hidden(d) || zero_area(d.get(b"Rect"))) || self.acts(d) {
            return no();
        }
        let v = match d.get(b"V") {
            Some(v) => Some(v.clone()),
            None => d.get(b"Parent").and_then(|p| self.new.resolve(p).as_dict().and_then(|p| p.get(b"V")).cloned()),
        };
        match v {
            Some(Obj::Ref(s, _)) if self.is_new(s) && self.section.get(&s) == self.section.get(k) => {
                let sig = self.new.get(s);
                if sig.as_deref().and_then(plain_dict).is_some_and(|d| matches!(name_of(d, b"Type"), Some(b"Sig" | b"DocTimeStamp"))) {
                    After::Signatures
                } else {
                    no()
                }
            }
            _ => no(),
        }
    }
    /// It runs something (`/A`, `/AA`), itself or a field above it.
    fn acts(&self, d: &Dict) -> bool {
        let mut d = d.clone();
        for _ in 0..MAX_DEPTH {
            if d.get(b"A").is_some() || d.get(b"AA").is_some() {
                return true;
            }
            match d.get(b"Parent").map(|p| self.new.resolve(p).clone()) {
                None => return false,
                Some(Obj::Dict(p)) => d = p,
                Some(_) => return true,
            }
        }
        true
    }
    /// A field added to the form: a new signature field, with its widget or widgets.
    fn field(&self, x: &Obj) -> After {
        let no = || changed("a field was added to the form that is not a signature");
        let Obj::Ref(k, _) = x else { return no() };
        if !self.is_new(*k) {
            return no();
        }
        let Some(o) = self.new.get(*k) else { return no() };
        let Some(d) = plain_dict(&o) else { return no() };
        if d.get(b"Subtype").is_some() || d.get(b"Rect").is_some() {
            return self.widget(x);
        }
        match d.get(b"Kids").map(|k| self.new.resolve(k).clone()) {
            Some(Obj::Array(kids)) if !kids.is_empty() && kids.len() <= MAX_FIELDS && signature_field(self.new, d) && !self.acts(d) => {
                let mut r = After::Nothing;
                for k in &kids {
                    r.join(self.widget(k));
                }
                r
            }
            _ => no(),
        }
    }
    /// A structure element for a signature widget.
    fn element(&self, x: &Obj) -> After {
        match x {
            Obj::Ref(k, _) if self.is_new(*k) => match self.new.get(*k).as_deref().and_then(plain_dict) {
                Some(d) if name_of(d, b"Type") == Some(b"StructElem") && name_of(d, b"S") == Some(b"Form") => After::Nothing,
                _ => changed("the structure got something that is not a signature"),
            },
            _ => changed("the structure got something that is not a signature"),
        }
    }
    /// A form, before (`None`: there was none) and now.
    fn form(&self, od: Option<&Dict>, wd: &Dict) -> After {
        let resolve = |f: &File, d: &Dict| -> Option<Vec<Obj>> {
            match d.get(b"Fields").map(|x| f.resolve(x).clone()) {
                None => Some(vec![]),
                Some(Obj::Array(a)) => Some(a),
                _ => None,
            }
        };
        if wd.get(b"SigFlags").is_some_and(|x| x.as_i64().is_none()) {
            return changed("the form was changed");
        }
        let a = match od {
            Some(od) => {
                if !same_except(od, wd, &[b"Fields", b"SigFlags"]) {
                    return changed("the form was changed");
                }
                if od.get(b"Fields") == wd.get(b"Fields") {
                    return After::Nothing;
                }
                resolve(self.old, od)
            }
            None => {
                if wd.0.iter().any(|(k, _)| !matches!(k.as_slice(), b"Fields" | b"SigFlags")) {
                    return changed("a form was added that is not only for signatures");
                }
                Some(vec![])
            }
        };
        match (a, resolve(self.new, wd)) {
            (Some(a), Some(b)) => self.grown(&a, &b, &|j, x| j.field(x), "the form"),
            _ => changed("the form was changed"),
        }
    }
    /// The catalog of the document.
    fn catalog(&self, od: &Dict, wd: &Dict) -> After {
        if !same_except(od, wd, &[b"AcroForm", b"DSS", b"Metadata", b"Extensions"]) {
            return changed("the document catalog was changed");
        }
        let mut r = After::Nothing;
        let (a, b) = (od.get(b"AcroForm"), wd.get(b"AcroForm"));
        if a != b {
            r.join(match (a, b) {
                (Some(Obj::Dict(a)), Some(Obj::Dict(b))) => self.form(Some(a), b),
                (None, Some(Obj::Dict(b))) => self.form(None, b),
                (None, Some(Obj::Ref(m, _))) if self.is_new(*m) => match self.new.get(*m).as_deref().and_then(plain_dict) {
                    Some(b) => self.form(None, b),
                    None => changed("the form was changed"),
                },
                _ => changed("the form was replaced"),
            });
        }
        let outside = |x: Option<&Obj>, ok: &dyn Fn(&Obj) -> bool| match x {
            Some(Obj::Ref(m, _)) if !self.reached(*m) => self.new.get(*m).is_some_and(|o| ok(&o)),
            _ => false,
        };
        if od.get(b"DSS") != wd.get(b"DSS") && !outside(wd.get(b"DSS"), &|o| plain_dict(o).is_some()) {
            r.join(changed("the security store points somewhere it should not"));
        }
        if od.get(b"Metadata") != wd.get(b"Metadata") {
            r.join(if outside(wd.get(b"Metadata"), &|o| o.as_stream().is_some() && is_type(o, b"Metadata")) { After::Other } else { changed("the metadata points somewhere it should not") });
        }
        r
    }
    /// A page: only its annotations may grow, by signatures, and its tab order change.
    fn page(&self, od: &Dict, w: &Obj) -> After {
        let Some(wd) = plain_dict(w) else { return changed("a page was replaced") };
        if name_of(wd, b"Type") != Some(b"Page") || !same_except(od, wd, &[b"Annots", b"Tabs"]) || wd.get(b"Tabs").is_some_and(|t| !matches!(t.as_name(), Some(b"R" | b"C" | b"S" | b"A" | b"W"))) {
            return changed("a page was changed");
        }
        let (a, b) = (od.get(b"Annots"), wd.get(b"Annots"));
        if a == b {
            return After::Nothing;
        }
        let list = |f: &File, x: Option<&Obj>| -> Option<Vec<Obj>> {
            match x.map(|x| f.resolve(x).clone()) {
                None => Some(vec![]),
                Some(Obj::Array(a)) => Some(a),
                _ => None,
            }
        };
        match (list(self.old, a), list(self.new, b)) {
            (Some(a), Some(b)) if b.len() <= a.len() + MAX_FIELDS => self.grown(&a, &b, &|j, x| j.widget(x), "the annotations of a page"),
            _ => changed("the annotations of a page were replaced"),
        }
    }
    /// A signature field of the form that is signed now: only its value (and the appearance,
    /// if it has no area) may change.
    fn signed_field(&self, n: u32, od: &Dict, w: &Obj) -> After {
        let Some(wd) = plain_dict(w) else { return changed("a signature field was replaced") };
        let keys: &[&[u8]] = if zero_area(od.get(b"Rect")) { &[b"V", b"AP"] } else { &[b"V"] };
        if !same_except(od, wd, keys) {
            return changed("a signature field was changed");
        }
        match wd.get(b"V") {
            Some(Obj::Ref(s, _)) if self.is_new(*s) && self.section.get(s) == self.section.get(&n) && self.new.get(*s).as_deref().and_then(plain_dict).is_some_and(|d| name_of(d, b"Type") == Some(b"Sig")) => After::Signatures,
            _ => changed("a signature field was changed"),
        }
    }
    /// Object `n` of the signed revision, `o`, now `w`.
    fn old(&self, n: u32, o: &Obj, w: &Obj) -> After {
        if o == w {
            return After::Nothing;
        }
        if self.old_xref(n) {
            // A cross-reference stream of the signed revision: read, never shown.
            return After::Nothing;
        }
        let od = plain_dict(o);
        if let Some(od) = od.filter(|_| self.unsigned.contains(&n) && !self.drawn.contains(&n)) {
            return self.signed_field(n, od, w);
        }
        if self.only(Some(n), n, 1) && self.annots.contains(&n) && !self.drawn.contains(&n) {
            return match (o, w) {
                (Obj::Array(a), Obj::Array(b)) if b.len() <= a.len() + MAX_FIELDS => self.grown(a, b, &|j, x| j.widget(x), "the annotations of a page"),
                _ => changed("the annotations of a page were replaced"),
            };
        }
        if self.reached(n) {
            return match od {
                Some(od) if self.pages.contains(&n) && name_of(od, b"Type") == Some(b"Page") => self.page(od, w),
                _ => changed(format!("object {n}, which the pages show, was changed")),
            };
        }
        let is = |x: Option<u32>| x == Some(n);
        let wd = plain_dict(w);
        match (od, wd) {
            (Some(od), Some(wd)) if is(self.root) => self.catalog(od, wd),
            (Some(od), Some(wd)) if self.only(self.form, n, 1) => self.form(Some(od), wd),
            (Some(_), Some(_)) if self.only(self.info, n, 0) => After::Other,
            (Some(_), Some(_)) if self.only(self.dss, n, 1) => After::Nothing,
            (Some(od), Some(wd)) if is(self.struct_root) => {
                if !same_except(od, wd, &[b"ParentTreeNextKey", b"K"]) || wd.get(b"ParentTreeNextKey").is_some_and(|k| k.as_i64().is_none()) {
                    return changed("the structure was changed");
                }
                match (od.get(b"K"), wd.get(b"K")) {
                    (a, b) if a == b => After::Nothing,
                    (Some(Obj::Array(a)), Some(Obj::Array(b))) => self.grown(a, b, &|j, x| j.element(x), "the structure"),
                    _ => changed("the structure was changed"),
                }
            }
            (Some(od), Some(wd)) if is(self.struct_top) => {
                if !same_except(od, wd, &[b"K"]) {
                    return changed("the structure was changed");
                }
                let a = match od.get(b"K") {
                    Some(Obj::Array(a)) => a.clone(),
                    Some(x) => vec![x.clone()],
                    None => vec![],
                };
                match wd.get(b"K") {
                    Some(Obj::Array(b)) => self.grown(&a, b, &|j, x| j.element(x), "the structure"),
                    _ => changed("the structure was changed"),
                }
            }
            (Some(od), Some(wd)) if is(self.parent_tree) => match (od.get(b"Nums"), wd.get(b"Nums")) {
                (Some(Obj::Array(a)), Some(Obj::Array(b))) if same_except(od, wd, &[b"Nums"]) && (b.len() - a.len().min(b.len())) % 2 == 0 => {
                    let mut r = self.grown(a, b, &|j, x| if x.as_i64().is_some() { After::Nothing } else { j.element(x) }, "the structure");
                    if b.iter().skip(a.len()).step_by(2).any(|k| k.as_i64().is_none()) {
                        r.join(changed("the structure was changed"));
                    }
                    r
                }
                _ => changed("the structure was changed"),
            },
            _ if self.only(self.metadata, n, 1) && w.as_stream().is_some() && is_type(w, b"Metadata") => After::Other,
            (_, _) if self.only(self.fields, n, 1) => match (o, w) {
                (Obj::Array(a), Obj::Array(b)) => self.grown(a, b, &|j, x| j.field(x), "the form"),
                _ => changed("the form was changed"),
            },
            _ => changed(format!("object {n} changed")),
        }
    }
}

/// What the file has after the revision that ends at `end` (where a signature's byte range
/// ends): updates that only add signatures or harmless things, or changes to what was signed.
/// Anything not known to be harmless is a change.
pub fn after(b: &[u8], end: usize) -> After {
    if end > b.len() {
        return changed("the signature goes beyond the end of the file");
    }
    if b[end..].iter().all(|c| crate::object::is_white(*c)) {
        return After::Nothing;
    }
    let shift = header(b);
    if end <= shift {
        return changed("the signature covers nothing");
    }
    let signed = &b[..end];
    let trimmed = signed.iter().rposition(|c| !crate::object::is_white(*c)).map_or(&signed[..0], |i| &signed[..=i]);
    if !trimmed.ends_with(b"%%EOF") {
        return changed("the signature does not end at the end of a revision");
    }
    let Ok(old) = File::open(signed.to_vec(), None) else { return changed("the signed revision cannot be read") };
    let Ok(mut new) = File::open(b.to_vec(), None) else { return changed("the file cannot be read") };
    if old.rebuilt || new.rebuilt {
        return changed("the cross-reference of the file is broken");
    }
    let Some(&last) = old.chain.first() else { return changed("the signed revision lacks a cross-reference") };
    let Some(k) = new.chain.iter().position(|x| *x == last).filter(|k| new.chain[*k..] == old.chain[..]) else { return changed("what follows the signature is not an incremental update") };
    if new.trailer.get(b"Root") != old.trailer.get(b"Root") || new.trailer.get(b"Encrypt") != old.trailer.get(b"Encrypt") {
        return changed("the document catalog was replaced");
    }
    let later: Vec<usize> = new.chain[..k].to_vec();
    if later.is_empty() {
        // Bytes no cross-reference points to: readers do not see them, but they are there.
        return After::Other;
    }
    let mut numbers: Vec<u32> = vec![];
    let mut section = std::collections::HashMap::new();
    for (i, off) in later.iter().enumerate() {
        let Some(v) = new.section_numbers(*off) else { return changed("an update cannot be read") };
        for n in &v {
            // The newest section that has a number defines it.
            section.entry(*n).or_insert(i);
        }
        numbers.extend(v);
        if numbers.len() > MAX_COMPARED {
            return changed("too many changes to compare");
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    let size = old.trailer.get(b"Size").and_then(Obj::as_i64).unwrap_or(0).clamp(0, u32::MAX as i64) as u32;
    let cat = old.catalog();
    const MANY: &str = "the signed revision has too many objects to compare";
    // The pages, their annotations and the fields above these.
    let (mut pages, mut nodes, mut annots, mut shown) = (HashSet::new(), HashSet::new(), HashSet::new(), HashSet::new());
    let mut starts = vec![];
    for k in [&b"Pages"[..], b"OCProperties"] {
        if let Some(x) = cat.get(k) {
            refs_of(x, &mut starts);
        }
    }
    let mut stack: Vec<u32> = ref_num(cat.get(b"Pages")).into_iter().collect();
    while let Some(n) = stack.pop() {
        if !nodes.insert(n) {
            continue;
        }
        if nodes.len() > MAX_COMPARED {
            return changed(MANY);
        }
        let Some(o) = old.get(n) else { continue };
        let Some(d) = plain_dict(&o) else { continue };
        if let Some(k) = d.get(b"Kids") {
            refs_of(&old.resolve(k), &mut stack);
            continue;
        }
        pages.insert(n);
        let Some(list) = d.get(b"Annots") else { continue };
        if let Obj::Ref(a, _) = list {
            annots.insert(*a);
        }
        for x in old.resolve(list).as_array().unwrap_or_default() {
            if let Obj::Ref(a, _) = x {
                shown.insert(*a);
            }
            if shown.len() > MAX_COMPARED {
                return changed(MANY);
            }
            // What the annotation draws, but for the field above it, which leads back here.
            let mut d = old.resolve(x).as_dict().cloned().unwrap_or_default();
            for _ in 0..=MAX_DEPTH {
                d.0.iter().filter(|(k, _)| !matches!(k.as_slice(), b"Parent" | b"P" | b"Kids")).for_each(|(_, v)| refs_of(v, &mut starts));
                let Some(Obj::Ref(p, _)) = d.get(b"Parent") else { break };
                shown.insert(*p);
                d = old.resolve(&Obj::Ref(*p, 0)).as_dict().cloned().unwrap_or_default();
            }
        }
    }
    let mut seen = Walk::new();
    let ok = seen.run(&old, starts, &mut |n, o, out| match plain_dict(o) {
        // The annotations of a page are those above.
        Some(d) if pages.contains(&n) => d.0.iter().filter(|(k, _)| k != b"Annots").for_each(|(_, v)| refs_of(v, out)),
        _ => drawn_refs(o, out),
    });
    // The pages are there by the page tree, and judged as pages; being also something they
    // draw does not matter, since what may change in them is nothing that can be drawn.
    if !ok {
        return changed(MANY);
    }
    // Everything the signed revision points to: how many times, and what it pointed at before
    // it existed.
    let mut all = Walk::new();
    let mut uses = std::collections::HashMap::new();
    let mut starts = vec![];
    for k in [&b"Root"[..], b"Info"] {
        if let Some(x) = old.trailer.get(k) {
            refs_of(x, &mut starts);
        }
    }
    let ok = all.run(&old, starts, &mut |_, o, out| {
        let from = out.len();
        refs_of(o, out);
        for n in &out[from..] {
            *uses.entry(*n).or_insert(0) += 1;
        }
    });
    if !ok {
        return changed(MANY);
    }
    // The signature fields not signed yet.
    let mut unsigned = HashSet::new();
    let form = cat.get(b"AcroForm").map(|x| old.resolve(x).clone());
    let fields_obj = form.as_ref().and_then(|f| f.as_dict()).and_then(|f| f.get(b"Fields")).cloned();
    let mut stack: Vec<(Obj, usize)> = match fields_obj.as_ref().map(|x| old.resolve(x).clone()) {
        Some(Obj::Array(a)) => a.into_iter().map(|x| (x, 0)).collect(),
        _ => vec![],
    };
    let mut visits = 0;
    while let Some((x, depth)) = stack.pop() {
        visits += 1;
        if visits > MAX_VISITS || depth > MAX_DEPTH {
            break;
        }
        let Obj::Ref(n, _) = x else { continue };
        let Some(o) = old.get(n) else { continue };
        let Some(d) = plain_dict(&o) else { continue };
        if let Some(Obj::Array(kids)) = d.get(b"Kids").map(|k| old.resolve(k).clone()) {
            stack.extend(kids.into_iter().map(|x| (x, depth + 1)));
        }
        if signature_field(&old, d) && d.get(b"V").is_none() && d.get(b"Kids").is_none() {
            unsigned.insert(n);
        }
    }
    let st = cat.get(b"StructTreeRoot").map(|s| old.resolve(s).clone());
    let st = st.as_ref().and_then(|s| plain_dict(s));
    let j = Judge {
        old: &old,
        new: &new,
        drawn: seen.seen,
        pages,
        shown,
        uses,
        section,
        old_xrefs: old.chain.iter().copied().collect(),
        root: ref_num(old.trailer.get(b"Root")),
        info: ref_num(old.trailer.get(b"Info")),
        form: ref_num(cat.get(b"AcroForm")),
        fields: ref_num(fields_obj.as_ref()),
        dss: ref_num(cat.get(b"DSS")),
        metadata: ref_num(cat.get(b"Metadata")),
        struct_root: ref_num(cat.get(b"StructTreeRoot")),
        struct_top: st.and_then(|s| ref_num(s.get(b"K"))),
        parent_tree: st.and_then(|s| ref_num(s.get(b"ParentTree"))),
        annots,
        unsigned,
    };
    // Whatever the update has, there is one: it cannot end up as nothing.
    let mut r = After::Nothing;
    if new.trailer.get(b"Info") != old.trailer.get(b"Info") {
        r = After::Other;
    }
    let new_xrefs: HashSet<usize> = new.chain.iter().copied().collect();
    let mut added = vec![];
    let mut starts = vec![];
    for x in [new.trailer.get(b"Root"), new.trailer.get(b"Info")].into_iter().flatten() {
        refs_of(x, &mut starts);
    }
    for n in numbers {
        let (o, w) = (old.get(n), new.get(n));
        let v = match (o, w) {
            (None, None) if new.offset(n).is_none() && !new.compressed(n) => After::Nothing,
            // Not read here, but perhaps by others.
            (None, None) if all.missing.contains(&n) => changed(format!("object {n}, which the signed revision pointed at, is defined now")),
            (None, None) => After::Other,
            (None, Some(_)) if n < size && n > 0 => changed(format!("object {n} was free and is used now")),
            (None, Some(_)) if all.missing.contains(&n) => changed(format!("object {n}, which the signed revision pointed at, is defined now")),
            (None, Some(w)) => {
                let exempt = new.offset(n).is_some_and(|x| new_xrefs.contains(&x)) || matches!(*w, Obj::Null) || (w.as_stream().is_some() && is_type(&w, b"ObjStm"));
                if !exempt {
                    added.push(n);
                }
                After::Nothing
            }
            (Some(_), None) if j.old_xref(n) => After::Nothing,
            (Some(_), None) => changed(format!("object {n} was removed")),
            (Some(o), Some(w)) => {
                if o != w {
                    refs_of(&w, &mut starts);
                }
                j.old(n, &o, &w)
            }
        };
        r.join(v);
        if matches!(r, After::Changed(_)) {
            return r;
        }
    }
    // New objects that nothing points to: not shown, but there.
    if !added.is_empty() {
        let mut used = Walk::new();
        let starts: Vec<u32> = starts.into_iter().filter(|n| j.is_new(*n)).collect();
        let ok = used.run(&new, starts, &mut |n, o, out| {
            if j.is_new(n) {
                refs_of(o, out);
            }
        });
        // Only new objects are followed: what they point to in the signed revision is as it was.
        if !ok || added.iter().any(|n| !used.seen.contains(n)) {
            r.join(After::Other);
        }
    }
    if r == After::Nothing {
        r = After::Other;
    }
    r
}

/// What other readers show or do with a PDF that is not drawn when it is opened here as a
/// drawing: signing it signs those too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unseen {
    /// Annotations with an appearance of their own, drawn over the pages.
    Annotations,
    /// Optional content (layers).
    Layers,
    /// An XFA form, which some readers draw instead of the pages.
    Xfa,
    /// Actions (JavaScript among them) run on opening the document or a page.
    Actions,
}

/// What is in the PDF that is not drawn here (see `Unseen`), in that order, each once.
pub fn unseen(b: &[u8]) -> Vec<Unseen> {
    let Ok(f) = File::open(b.to_vec(), None) else { return vec![] };
    let cat = f.catalog();
    let mut found = HashSet::new();
    if cat.get(b"OCProperties").is_some() {
        found.insert(Unseen::Layers);
    }
    let names = cat.get(b"Names").map(|x| f.resolve(x).clone());
    if cat.get(b"OpenAction").is_some() || cat.get(b"AA").is_some() || names.as_ref().and_then(Obj::as_dict).is_some_and(|d| d.get(b"JavaScript").is_some()) {
        found.insert(Unseen::Actions);
    }
    if cat.get(b"AcroForm").map(|x| f.resolve(x).clone()).as_ref().and_then(Obj::as_dict).is_some_and(|d| d.get(b"XFA").is_some()) {
        found.insert(Unseen::Xfa);
    }
    let mut stack: Vec<Obj> = cat.get(b"Pages").cloned().into_iter().collect();
    let mut seen = HashSet::new();
    while let Some(x) = stack.pop() {
        if seen.len() > MAX_COMPARED {
            break;
        }
        if let Obj::Ref(n, _) = x {
            if !seen.insert(n) {
                continue;
            }
        }
        let x = f.resolve(&x).clone();
        let Some(d) = x.as_dict() else { continue };
        if let Some(Obj::Array(k)) = d.get(b"Kids").map(|k| f.resolve(k).clone()) {
            stack.extend(k);
            continue;
        }
        if d.get(b"AA").is_some() {
            found.insert(Unseen::Actions);
        }
        let Some(Obj::Array(annots)) = d.get(b"Annots").map(|a| f.resolve(a).clone()) else { continue };
        for a in annots.iter().take(MAX_COMPARED) {
            let a = f.resolve(a).clone();
            let Some(a) = a.as_dict() else { continue };
            // Some readers draw their own when there is no /AP: only links and the windows of
            // comments have nothing to show.
            let plain = a.get(b"AP").is_none() && matches!(name_of(a, b"Subtype"), Some(b"Link" | b"Popup"));
            if !plain && !hidden(a) && !zero_area(a.get(b"Rect")) {
                found.insert(Unseen::Annotations);
            }
            if a.get(b"AA").is_some() {
                found.insert(Unseen::Actions);
            }
        }
    }
    [Unseen::Annotations, Unseen::Layers, Unseen::Xfa, Unseen::Actions].into_iter().filter(|u| found.contains(u)).collect()
}

/// What a new signature dictionary says, besides the signature itself.
#[derive(Clone, Debug, Default)]
pub struct New {
    pub sub_filter: String,
    /// `/M`: `D:20261222103000+01'00'`.
    pub time: String,
    pub reason: Option<String>,
    pub signer: Option<String>,
    /// Bytes reserved for the signature.
    pub reserve: usize,
}

/// A PDF with a signature dictionary whose `/Contents` is still zeros.
pub struct Prepared {
    pub bytes: Vec<u8>,
    /// The hex string of `/Contents`, `<` to past `>`.
    pub hex: (usize, usize),
}

impl Prepared {
    /// The two pieces the signature covers.
    pub fn ranges(&self) -> [&[u8]; 2] {
        [&self.bytes[..self.hex.0], &self.bytes[self.hex.1..]]
    }
    /// Puts the signature in its place.
    pub fn finish(mut self, signature: &[u8]) -> Result<Vec<u8>, Error> {
        let room = self.hex.1 - self.hex.0 - 2;
        if signature.len() * 2 > room {
            return Err(Error::Unsupported("the signature does not fit in the space reserved for it".into()));
        }
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        for (i, c) in signature.iter().enumerate() {
            self.bytes[self.hex.0 + 1 + 2 * i] = HEX[(c >> 4) as usize];
            self.bytes[self.hex.0 + 2 + 2 * i] = HEX[(c & 15) as usize];
        }
        Ok(self.bytes)
    }
}

/// Writes an object as PDF syntax. Streams are not rewritten here.
fn write(o: &Obj, out: &mut Vec<u8>) -> Result<(), Error> {
    use std::io::Write as _;
    match o {
        Obj::Null => out.extend_from_slice(b"null"),
        Obj::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Obj::Int(i) => {
            let _ = write!(out, "{i}");
        }
        Obj::Real(r) => {
            let _ = write!(out, "{}", if r.is_finite() { *r } else { 0. });
        }
        Obj::Str(s) => {
            out.push(b'<');
            for c in s {
                let _ = write!(out, "{c:02X}");
            }
            out.push(b'>');
        }
        Obj::Name(n) => name(n, out),
        Obj::Array(a) => {
            out.push(b'[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                write(x, out)?;
            }
            out.push(b']');
        }
        Obj::Dict(d) => dict(d, out)?,
        Obj::Stream(_) => return Err(Error::Unsupported("a stream would have to be rewritten".into())),
        Obj::Ref(n, g) => {
            let _ = write!(out, "{n} {g} R");
        }
    }
    Ok(())
}

fn name(n: &[u8], out: &mut Vec<u8>) {
    out.push(b'/');
    for &c in n {
        if (0x21..0x7F).contains(&c) && !crate::object::is_delim(c) && c != b'#' {
            out.push(c);
        } else {
            out.extend_from_slice(format!("#{c:02X}").as_bytes());
        }
    }
}

fn dict(d: &Dict, out: &mut Vec<u8>) -> Result<(), Error> {
    out.extend_from_slice(b"<<");
    for (k, v) in &d.0 {
        name(k, out);
        out.push(b' ');
        write(v, out)?;
    }
    out.extend_from_slice(b">>");
    Ok(())
}

/// A text string: as it is if it is plain ASCII, else UTF-16BE.
fn text_string(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_control()).take(500).collect();
    if s.is_ascii() {
        let mut o = b"(".to_vec();
        for c in s.bytes() {
            if matches!(c, b'(' | b')' | b'\\') {
                o.push(b'\\');
            }
            o.push(c);
        }
        o.push(b')');
        return o;
    }
    let mut o = b"<FEFF".to_vec();
    for u in s.encode_utf16() {
        o.extend_from_slice(format!("{u:04X}").as_bytes());
    }
    o.push(b'>');
    o
}

/// A cheap identifier for a file that had none (`/ID`): not secret, only different.
fn identifier(b: &[u8], salt: &str) -> String {
    let mut h: [u64; 2] = [0xcbf29ce484222325, 0x84222325cbf29ce4];
    let head = &b[..b.len().min(1 << 20)];
    let tail = &b[b.len().saturating_sub(1 << 20)..];
    for (i, part) in [head, tail, salt.as_bytes(), &(b.len() as u64).to_le_bytes()].iter().enumerate() {
        for &c in *part {
            for (j, x) in h.iter_mut().enumerate() {
                *x ^= c as u64 ^ (i + j) as u64;
                *x = x.wrapping_mul(0x100000001b3);
            }
        }
    }
    format!("{:016X}{:016X}", h[0], h[1])
}

/// Objects of the update: number, generation and the bytes between `obj` and `endobj`.
type Objects = BTreeMap<u32, (u16, Vec<u8>)>;

fn put(objs: &mut Objects, n: u32, g: u16, o: &Obj) -> Result<(), Error> {
    let mut v = vec![];
    write(o, &mut v)?;
    objs.insert(n, (g, v));
    Ok(())
}

/// The dictionary of an object, to change it.
fn dict_of(f: &File, n: u32) -> Result<Dict, Error> {
    match f.get(n).as_deref() {
        Some(Obj::Dict(d)) => Ok(d.clone()),
        Some(Obj::Stream(_)) => Err(Error::Unsupported("a stream would have to be rewritten".into())),
        _ => Err(Error::Damaged("an object of the document is missing".into())),
    }
}

/// Adds `item` to the array at key `k` of `d`: in the array object it points to (rewritten),
/// or in `d` itself (which the caller rewrites).
fn append(f: &File, objs: &mut Objects, d: &mut Dict, k: &[u8], item: Obj) -> Result<(), Error> {
    match d.get(k).cloned() {
        Some(Obj::Ref(n, g)) => {
            let mut a = match f.get(n).as_deref() {
                Some(Obj::Array(a)) => a.clone(),
                _ => return Err(Error::Damaged("a list of the document is missing".into())),
            };
            a.push(item);
            put(objs, n, g, &Obj::Array(a))
        }
        Some(Obj::Array(mut a)) => {
            a.push(item);
            d.insert(k, Obj::Array(a));
            Ok(())
        }
        _ => {
            d.insert(k, Obj::Array(vec![item]));
            Ok(())
        }
    }
}

/// The first page, by reference.
fn first_page(f: &File, cat: &Dict) -> Result<(u32, u16), Error> {
    let mut node = cat.get(b"Pages").cloned();
    for _ in 0..64 {
        let Some(Obj::Ref(n, g)) = node else { break };
        let d = dict_of(f, n)?;
        match d.get(b"Kids").map(|k| f.resolve(k).clone()) {
            Some(Obj::Array(k)) if name_of(&d, b"Type") != Some(b"Page") => node = k.first().cloned(),
            _ => return Ok((n, g)),
        }
    }
    Err(Error::Damaged("no tiene páginas".into()))
}

/// Puts the widget in the structure tree of a tagged PDF (PDF/UA): a `Form` element with the
/// widget, its `/StructParent` and the entry of the parent tree. `None` (untagged, or a tree
/// this does not know how to extend): the widget goes without it.
fn tag(f: &File, objs: &mut Objects, cat: &Dict, widget: u32, (page, page_gen): (u32, u16), elem: u32) -> Result<Option<i64>, Error> {
    let Some(Obj::Ref(sn, sg)) = cat.get(b"StructTreeRoot").cloned() else { return Ok(None) };
    let mut root = dict_of(f, sn)?;
    let Some(Obj::Ref(pn, pg)) = root.get(b"ParentTree").cloned() else { return Ok(None) };
    let mut tree = dict_of(f, pn)?;
    let Some(Obj::Array(mut nums)) = tree.get(b"Nums").cloned() else { return Ok(None) };
    let used = nums.iter().step_by(2).filter_map(Obj::as_i64).max().map_or(0, |m| m + 1);
    let key = root.get(b"ParentTreeNextKey").and_then(Obj::as_i64).unwrap_or(0).max(used);
    let e = Obj::Ref(elem, 0);
    let parent = match root.get(b"K").cloned() {
        Some(Obj::Ref(dn, dg)) => {
            let mut d = dict_of(f, dn)?;
            let mut k = match d.get(b"K").cloned() {
                Some(Obj::Array(a)) => a,
                Some(x) => vec![x],
                None => vec![],
            };
            k.push(e.clone());
            d.insert(b"K", Obj::Array(k));
            put(objs, dn, dg, &Obj::Dict(d))?;
            (dn, dg)
        }
        Some(Obj::Array(mut a)) => {
            a.push(e.clone());
            root.insert(b"K", Obj::Array(a));
            (sn, sg)
        }
        _ => return Ok(None),
    };
    nums.push(Obj::Int(key));
    nums.push(e);
    tree.insert(b"Nums", Obj::Array(nums));
    put(objs, pn, pg, &Obj::Dict(tree))?;
    root.insert(b"ParentTreeNextKey", Obj::Int(key + 1));
    put(objs, sn, sg, &Obj::Dict(root))?;
    let (pa, pg) = parent;
    let s = format!("<</Type/StructElem/S/Form/P {pa} {pg} R/Pg {page} {page_gen} R/K<</Type/OBJR/Obj {widget} 0 R/Pg {page} {page_gen} R>>/Alt(Digital signature)>>");
    objs.insert(elem, (0, s.into_bytes()));
    Ok(Some(key))
}

/// The PDF in `b` with an incremental update that adds an invisible signature field signed by
/// a signature that is still to be made: hash `Prepared::ranges` and give the result to
/// `Prepared::finish`.
pub fn prepare(b: &[u8], n: &New) -> Result<Prepared, Error> {
    use std::io::Write as _;
    if !b.starts_with(b"%PDF-") {
        return Err(Error::Unsupported("hay datos antes del principio del PDF".into()));
    }
    let f = File::open(b.to_vec(), None)?;
    if f.encrypted() {
        return Err(Error::Unsupported("un PDF cifrado no se puede firmar todavía".into()));
    }
    if f.rebuilt {
        return Err(Error::Damaged("la tabla de referencias cruzadas está rota".into()));
    }
    let prev = *f.chain.first().ok_or_else(|| Error::Damaged("no hay tabla de referencias cruzadas".into()))?;
    let size = f.trailer.get(b"Size").and_then(Obj::as_i64).filter(|s| (1..(1 << 30)).contains(s)).ok_or_else(|| Error::Damaged("falta /Size".into()))? as u32;
    let Some(Obj::Ref(rn, rg)) = f.trailer.get(b"Root").cloned() else { return Err(Error::Damaged("falta el catálogo del documento".into())) };
    let stream_xref = {
        let mut l = Lexer::new(b, prev);
        l.skip_white();
        !b[l.pos..].starts_with(b"xref")
    };
    let mut objs = Objects::new();
    let (widget, sig, ap) = (size, size + 1, size + 2);
    let mut next = size + 3;
    let mut cat = dict_of(&f, rn)?;
    // The form: its own object, inside the catalog, or new.
    let mut form_ref = None;
    let mut form = match cat.get(b"AcroForm").cloned() {
        Some(Obj::Ref(an, ag)) => {
            form_ref = Some((an, ag));
            dict_of(&f, an)?
        }
        Some(Obj::Dict(d)) => d,
        _ => Dict::default(),
    };
    let taken: HashSet<String> = match form.get(b"Fields").map(|x| f.resolve(x).clone()) {
        Some(Obj::Array(a)) => a.iter().take(MAX_VISITS).filter_map(|x| f.resolve(x).as_dict().and_then(|d| d.get(b"T")).map(|t| text(f.resolve(t).as_str().unwrap_or_default()))).collect(),
        _ => HashSet::new(),
    };
    let field_name = (1..).map(|i| format!("Signature{i}")).find(|s| !taken.contains(s)).unwrap_or_default();
    append(&f, &mut objs, &mut form, b"Fields", Obj::Ref(widget, 0))?;
    let flags = form.get(b"SigFlags").and_then(Obj::as_i64).unwrap_or(0);
    form.insert(b"SigFlags", Obj::Int(flags | 3));
    match form_ref {
        Some((an, ag)) => put(&mut objs, an, ag, &Obj::Dict(form))?,
        None => cat.insert(b"AcroForm", Obj::Dict(form)),
    }
    let (pn, pg) = first_page(&f, &cat)?;
    let mut page = dict_of(&f, pn)?;
    append(&f, &mut objs, &mut page, b"Annots", Obj::Ref(widget, 0))?;
    let elem = cat.get(b"StructTreeRoot").is_some().then(|| {
        next += 1;
        next - 1
    });
    let key = match elem {
        Some(e) => tag(&f, &mut objs, &cat, widget, (pn, pg), e)?,
        None => None,
    };
    if key.is_some() {
        page.insert(b"Tabs", Obj::Name(b"S".to_vec()));
    } else if let Some(e) = elem {
        // Not used after all: a free number would be a hole, so it is an empty object.
        objs.insert(e, (0, b"null".to_vec()));
    }
    put(&mut objs, pn, pg, &Obj::Dict(page))?;
    put(&mut objs, rn, rg, &Obj::Dict(cat))?;
    let mut w = format!("<</Type/Annot/Subtype/Widget/FT/Sig/T{}/TU(Digital signature)/V {sig} 0 R/Rect[0 0 0 0]/F 132/P {pn} {pg} R/AP<</N {ap} 0 R>>", String::from_utf8_lossy(&text_string(&field_name)));
    if let Some(k) = key {
        let _ = std::fmt::Write::write_fmt(&mut w, format_args!("/StructParent {k}"));
    }
    w.push_str(">>");
    objs.insert(widget, (0, w.into_bytes()));
    objs.insert(ap, (0, b"<</Type/XObject/Subtype/Form/BBox[0 0 0 0]/Length 0>>stream\n\nendstream".to_vec()));
    // The signature dictionary: written last so that its place is known.
    let mut s = b"<</Type/Sig/Filter/Adobe.PPKLite/SubFilter".to_vec();
    name(n.sub_filter.as_bytes(), &mut s);
    s.extend_from_slice(b"/M");
    s.extend_from_slice(&text_string(&n.time));
    if let Some(x) = n.signer.as_deref().filter(|x| !x.trim().is_empty()) {
        s.extend_from_slice(b"/Name");
        s.extend_from_slice(&text_string(x));
    }
    if let Some(x) = n.reason.as_deref().filter(|x| !x.trim().is_empty()) {
        s.extend_from_slice(b"/Reason");
        s.extend_from_slice(&text_string(x));
    }
    const WIDTH: usize = 32;
    s.extend_from_slice(b"/ByteRange[0 ");
    let range_at = s.len();
    s.extend_from_slice(&[b' '; WIDTH]);
    s.extend_from_slice(b"]/Contents");
    let hex_at = s.len();
    s.push(b'<');
    s.resize(s.len() + 2 * n.reserve.max(64), b'0');
    s.push(b'>');
    s.extend_from_slice(b">>");
    objs.insert(sig, (0, s));
    let mut out = b.to_vec();
    if !out.ends_with(b"\n") && !out.ends_with(b"\r") {
        out.push(b'\n');
    }
    let mut offsets: BTreeMap<u32, (usize, u16)> = BTreeMap::new();
    let (mut range_pos, mut hex_pos) = (0, 0);
    for (num, (g, body)) in &objs {
        offsets.insert(*num, (out.len(), *g));
        let _ = write!(out, "{num} {g} obj\n");
        if *num == sig {
            range_pos = out.len() + range_at;
            hex_pos = out.len() + hex_at;
        }
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let id = match f.trailer.get(b"ID").map(|x| f.resolve(x).clone()) {
        Some(Obj::Array(a)) if a.len() == 2 && a.iter().all(|x| x.as_str().is_some()) => {
            let mut v = vec![];
            write(&Obj::Array(a), &mut v)?;
            String::from_utf8_lossy(&v).into_owned()
        }
        _ => {
            let x = identifier(b, &n.time);
            format!("[<{x}><{x}>]")
        }
    };
    let info = match f.trailer.get(b"Info") {
        Some(Obj::Ref(i, g)) => format!("/Info {i} {g} R"),
        _ => String::new(),
    };
    let xref_at = out.len();
    if stream_xref && xref_at > u32::MAX as usize {
        // The cross-reference stream has room for 4-byte offsets.
        return Err(Error::TooLarge);
    }
    if stream_xref {
        let me = next;
        next += 1;
        offsets.insert(me, (xref_at, 0));
        let (mut rows, mut index) = (vec![], String::new());
        let nums: Vec<u32> = offsets.keys().copied().collect();
        let mut i = 0;
        while i < nums.len() {
            let mut j = i;
            while j + 1 < nums.len() && nums[j + 1] == nums[j] + 1 {
                j += 1;
            }
            let _ = std::fmt::Write::write_fmt(&mut index, format_args!("{} {} ", nums[i], j - i + 1));
            for k in &nums[i..=j] {
                let (o, g) = offsets[k];
                rows.push(1u8);
                rows.extend_from_slice(&(o as u32).to_be_bytes());
                rows.extend_from_slice(&g.to_be_bytes());
            }
            i = j + 1;
        }
        let _ = write!(out, "{me} 0 obj\n<</Type/XRef/Size {next}/W[1 4 2]/Index[{}]/Root {rn} {rg} R{info}/ID{id}/Prev {prev}/Length {}>>stream\n", index.trim_end(), rows.len());
        out.extend_from_slice(&rows);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    } else {
        out.extend_from_slice(b"xref\n");
        let nums: Vec<u32> = offsets.keys().copied().collect();
        let mut i = 0;
        while i < nums.len() {
            let mut j = i;
            while j + 1 < nums.len() && nums[j + 1] == nums[j] + 1 {
                j += 1;
            }
            let _ = write!(out, "{} {}\n", nums[i], j - i + 1);
            for k in &nums[i..=j] {
                let (o, g) = offsets[k];
                let _ = write!(out, "{o:010} {g:05} n \n");
            }
            i = j + 1;
        }
        let _ = write!(out, "trailer\n<</Size {next}/Root {rn} {rg} R{info}/ID{id}/Prev {prev}>>\n");
    }
    let _ = write!(out, "startxref\n{xref_at}\n%%EOF\n");
    let hex = (hex_pos, hex_pos + 2 + 2 * n.reserve.max(64));
    let numbers = format!("{} {} {}", hex.0, hex.1, out.len() - hex.1);
    if numbers.len() > WIDTH {
        return Err(Error::TooLarge);
    }
    out[range_pos..range_pos + numbers.len()].copy_from_slice(numbers.as_bytes());
    // Earlier signatures must see this update as one more signature, and nothing else: a
    // document whose form is also something the pages draw, for one, cannot be signed so.
    if fields(b).is_ok_and(|s| !s.fields.is_empty()) && matches!(after(&out, b.len()), After::Changed(_) | After::Other) {
        return Err(Error::Unsupported("firmarlo cambiaría lo que cubren las firmas anteriores".into()));
    }
    Ok(Prepared { bytes: out, hex })
}

#[cfg(test)]
#[path = "signed_tests.rs"]
mod tests;
