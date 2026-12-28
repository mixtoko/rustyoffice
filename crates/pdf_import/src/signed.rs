//! Signed PDFs (ISO 32000-2, 12.8): the signature fields of a file and the bytes each
//! signature covers; whether the updates appended after a signature changed what it signed;
//! and the incremental update that adds a new signature.
//!
//! Everything comes from untrusted files: the fields visited, the nesting, the size of the
//! signatures and the objects compared are bounded, and nothing panics. The cryptography is
//! not here (crate `signatures`): this module only knows the PDF.
use crate::file::{Entry, File};
use crate::object::{Dict, Lexer, Obj, Stream, Tok};
use crate::rebuilt::Places;
use crate::update::{self, Budget, Updates, Why};
use crate::write::{dict_of, name, Update};
use crate::{Document, Error};
use ooxml::light_sort::LightSort as _;
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[path = "signed_empty.rs"]
mod empty_fields;
pub use empty_fields::{empty, Empty};
use empty_fields::Target;

/// Largest signature (`/Contents`, decoded) read.
pub const MAX_CONTENTS: usize = 1 << 20;
/// Field dictionaries visited, at most, and how deep the field tree may go.
const MAX_VISITS: usize = 1 << 16;
/// Bytes read of a text.
const MAX_TEXT: usize = 4096;
const MAX_DEPTH: usize = 16;
/// The boxes added over a signed page take, together, no more than one part in these of what is
/// seen of it: eleven of 180 by 60 points in an A4 or a Letter.
const MOST_OF_PAGE: f64 = 4.;
const COVERED: &str = "the boxes of the signatures added take too much of a page";
/// Signature fields kept.
pub const MAX_FIELDS: usize = 64;
/// Objects compared between a signed revision and the file, at most.
const MAX_COMPARED: usize = 200_000;
/// Work comparing revisions, for all the signatures of a file: some for each value looked at.
const MAX_COMPARISON: u64 = 60_000_000;

/// A signature field and its signature dictionary, as they are in the file.
#[derive(Clone, Debug, Default)]
pub struct Field {
    /// Full name of the field (`/T` of it and its parents).
    pub name: String,
    /// The number of the signature dictionary, if it is an object of its own.
    pub object: Option<u32>,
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
    /// It says that nothing may be added to the document after it (`/P 1`).
    pub locks: bool,
    /// What makes this signature dictionary unusable, in English.
    pub problem: Option<String>,
}

/// The signature fields of a file.
#[derive(Debug, Default)]
pub struct Signed {
    pub fields: Vec<Field>,
    pub encrypted: bool,
}

/// Where `%PDF-` is: offsets of the file count from it when there is junk before it.
fn header(b: &[u8]) -> usize {
    b[..b.len().min(1024)].windows(5).position(|w| w == b"%PDF-").unwrap_or(0)
}

/// A text string (7.9.2.2): UTF-16BE or UTF-8 with their marks, else PDFDocEncoding (taken
/// as Latin-1, which it is for letters).
pub fn text(b: &[u8]) -> String {
    let b = &b[..b.len().min(MAX_TEXT)];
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

/// The permission `d` gives (`/P`) is none, or is not known.
fn forbids(f: &File, d: &Dict) -> bool {
    d.get(b"P").is_some_and(|p| !matches!(*f.resolve(p), Obj::Int(2 | 3)))
}

/// A `/Reference` that allows no changes: a certification or a lock of the fields (12.8.2.2
/// and 12.8.2.4) whose permission is 1.
fn locks(f: &File, o: &Obj) -> bool {
    let a = o.as_array().unwrap_or_default();
    // What is not looked at may be one.
    a.len() > MAX_FIELDS || a.iter().any(|r| {
        let r = f.resolve(r);
        let Some(r) = r.as_dict() else { return false };
        let Some(m) = r.get(b"TransformMethod") else { return false };
        matches!(f.resolve(m).as_name(), Some(b"DocMDP" | b"FieldMDP")) && r.get(b"TransformParams").is_some_and(|p| f.resolve(p).as_dict().is_some_and(|p| forbids(f, p)))
    })
}

/// Reads the signature dictionary whose entries start at `pos` of the file's data. `clear`: the
/// same dictionary with its strings decrypted, if the file is encrypted.
fn signature(f: &File, pos: usize, shift: usize, clear: Option<&Dict>, field: &mut Field) {
    let data = f.data();
    let Some(e) = entries(data, pos) else {
        field.problem = Some("the signature dictionary cannot be read".into());
        return;
    };
    // The keys that say what is signed and how may not be there twice.
    for k in [&b"Contents"[..], b"ByteRange", b"SubFilter", b"Filter", b"Type", b"M", b"Reference"] {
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
    field.locks |= res(b"Reference").is_some_and(|o| locks(f, &o));
    // What it says of itself is encrypted as the rest, but for the signature.
    let said = |k: &[u8]| match clear {
        Some(d) => d.get(k).map(|x| f.resolve(x).clone()),
        None => res(k),
    };
    let s = |k: &[u8]| said(k).and_then(|o| o.as_str().map(text));
    field.reason = s(b"Reason");
    field.location = s(b"Location");
    field.signer = s(b"Name");
    field.time = said(b"M").and_then(|o| o.as_str().map(|x| x[..x.len().min(64)].to_vec()));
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
pub fn fields(b: &[u8], password: Option<&str>) -> Result<Signed, Error> {
    let shift = header(b);
    let f = File::open(b.to_vec(), password)?;
    let mut out = Signed { encrypted: f.encrypted(), fields: vec![] };
    let cat = f.catalog();
    let Some(form) = cat.get(b"AcroForm").map(|a| f.resolve(a)) else { return Ok(out) };
    let Some(list) = form.as_dict().and_then(|d| d.get(b"Fields")) else { return Ok(out) };
    // (field, inherited to be a signature, name of the parent, depth)
    type Node = (Obj, bool, Rc<str>, usize);
    let mut stack: Vec<Node> = vec![];
    let mut seen: HashSet<u32> = HashSet::new();
    // Lists that are objects of their own: many fields may have the same.
    let mut lists: HashSet<u32> = HashSet::new();
    let mut push = |stack: &mut Vec<Node>, list: &Obj, sig: bool, name: Rc<str>, depth: usize| {
        if ref_num(Some(list)).is_some_and(|n| !lists.insert(n)) {
            return;
        }
        let a = f.resolve(list);
        let a = a.as_array().unwrap_or_default();
        let room = MAX_VISITS.saturating_sub(stack.len());
        stack.extend(a[..a.len().min(room)].iter().rev().filter(|x| matches!(x, Obj::Ref(..) | Obj::Dict(_))).map(|x| (x.clone(), sig, name.clone(), depth)));
    };
    push(&mut stack, list, false, "".into(), 0);
    let mut values: HashSet<u32> = HashSet::new();
    let mut visits = 0;
    while let Some((node, sig, parent, depth)) = stack.pop() {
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
        let sig = d.get(b"FT").map_or(sig, |x| f.resolve(x).as_name() == Some(b"Sig"));
        let part = d.get(b"T").and_then(|x| f.resolve(x).as_str().map(text)).unwrap_or_default();
        let name: Rc<str> = match (parent.is_empty(), part.is_empty()) {
            (true, _) => part.into(),
            (false, true) => parent,
            // Names this long are of nobody: they do not grow with the depth.
            (false, false) if parent.len() > 4096 => parent,
            (false, false) => format!("{parent}.{part}").into(),
        };
        if let Some(k) = d.get(b"Kids").filter(|_| depth < MAX_DEPTH) {
            push(&mut stack, k, sig, name.clone(), depth + 1);
        }
        if !sig {
            continue;
        }
        let Some(v) = d.get(b"V") else { continue };
        let mut field = Field { name: name.to_string(), ..Default::default() };
        // The field may say it too, for whoever signs it.
        field.locks = d.get(b"Lock").is_some_and(|x| f.resolve(x).as_dict().is_some_and(|l| forbids(&f, l)));
        match v {
            Obj::Ref(n, _) => {
                if !values.insert(*n) {
                    continue;
                }
                field.object = Some(*n);
                let clear = f.encrypted().then(|| f.get(*n)).flatten();
                match f.offset(*n).and_then(|off| object_body(f.data(), off, *n)) {
                    Some(p) => signature(&f, p, shift, clear.as_deref().and_then(Obj::as_dict), &mut field),
                    None if f.compressed(*n) => field.problem = Some("the signature dictionary is in an object stream".into()),
                    None => {
                        if f.get(*n).is_none() {
                            continue;
                        }
                        field.problem = Some("the signature dictionary cannot be found".into());
                    }
                }
            }
            Obj::Dict(clear) => {
                // Inside the field: found through the field's own entries.
                let at = match &node {
                    Obj::Ref(n, _) => f.offset(*n).and_then(|off| object_body(f.data(), off, *n)),
                    _ => None,
                };
                let inner = at.and_then(|p| entries(f.data(), p)).and_then(|e| e.into_iter().find(|x| x.0 == b"V").map(|x| x.2));
                match inner {
                    Some(p) => signature(&f, p, shift, f.encrypted().then_some(clear), &mut field),
                    None => field.problem = Some("the signature dictionary cannot be found".into()),
                }
            }
            _ => continue,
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
    /// Metadata or other things that do not change the pages were added.
    Other,
    /// Signatures with a box that is seen over a page: the numbers of their dictionaries. It is
    /// only what it seems if all of those signatures hold.
    Boxes(Vec<u32>),
    /// What was signed has changed (the text says what, in English), or it cannot be told.
    Changed(String),
}

impl After {
    fn rank(&self) -> u8 {
        match self {
            After::Nothing => 0,
            After::Signatures => 1,
            After::Other => 2,
            After::Boxes(_) => 3,
            After::Changed(_) => 4,
        }
    }
    fn join(&mut self, o: After) {
        if let (After::Boxes(a), After::Boxes(b)) = (&mut *self, &o) {
            a.extend(b);
            return;
        }
        if o.rank() > self.rank() {
            *self = o;
        }
    }
}

/// What a change is, or why it is not one that may be made (which ends the comparison).
type Verdict = Result<After, Why>;

fn no<T>(s: impl Into<String>) -> Result<T, Why> {
    Err(s.into())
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

/// The same value; a number may be written as an integer or as a real.
fn same(a: &Obj, b: &Obj) -> bool {
    match (a, b) {
        (Obj::Int(i), Obj::Real(r)) | (Obj::Real(r), Obj::Int(i)) => i.unsigned_abs() < 1 << 53 && *i as f64 == *r,
        (Obj::Array(x), Obj::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same(x, y)),
        (Obj::Dict(x), Obj::Dict(y)) => same_except(x, y, &[], &[]),
        _ => a == b,
    }
}

/// The same rectangle; some writers keep ten digits of the numbers they copy.
fn same_rect(a: &Obj, b: &Obj) -> bool {
    match (a, b) {
        (Obj::Array(x), Obj::Array(y)) if x.len() == 4 && y.len() == 4 => x.iter().zip(y).all(|(x, y)| match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 6e-10 * x.abs().max(y.abs()).max(1.),
            _ => same(x, y),
        }),
        _ => same(a, b),
    }
}

/// Equal but for the keys `skip`; `rects` are rectangles. No key may be there twice.
pub(crate) fn same_except(a: &Dict, b: &Dict, skip: &[&[u8]], rects: &[&[u8]]) -> bool {
    let kept = |d: &Dict| d.0.iter().filter(|(k, _)| !skip.contains(&k.as_slice())).count();
    kept(a) == kept(b)
        && a.0.iter().filter(|(k, _)| !skip.contains(&k.as_slice())).all(|(k, x)| {
            let Some(y) = b.get(k) else { return false };
            if rects.contains(&k.as_slice()) {
                same_rect(x, y)
            } else {
                same(x, y)
            }
        })
}

/// Pushes the object numbers `o` points to.
fn refs_of(o: &Obj, budget: &Budget, out: &mut Vec<u32>) -> Result<(), Why> {
    let mut stack = vec![o];
    while let Some(o) = stack.pop() {
        match o {
            Obj::Ref(n, _) => out.push(*n),
            Obj::Array(a) => {
                budget.spend(a.len())?;
                stack.extend(a.iter());
            }
            Obj::Dict(d) => {
                budget.spend(d.0.len())?;
                stack.extend(d.0.iter().map(|(_, v)| v));
            }
            Obj::Stream(s) => {
                budget.spend(s.dict.0.len())?;
                stack.extend(s.dict.0.iter().map(|(_, v)| v));
            }
            _ => {}
        }
    }
    Ok(())
}

const MANY: &str = "the signed revision has too many objects to compare";

/// The objects reachable from `starts`: those found and the numbers pointed at that are not
/// there.
#[derive(Default)]
struct Walk {
    seen: HashSet<u32>,
    missing: HashSet<u32>,
}

impl Walk {
    /// `next` pushes the objects to follow from each one.
    fn run(&mut self, f: &File, budget: &Budget, starts: Vec<u32>, next: &mut dyn FnMut(u32, &Obj, &mut Vec<u32>) -> Result<(), Why>) -> Result<(), Why> {
        let mut stack = starts;
        while let Some(n) = stack.pop() {
            budget.spend(1)?;
            if !self.seen.insert(n) {
                continue;
            }
            if self.seen.len() > MAX_COMPARED {
                return no(MANY);
            }
            let Some(o) = f.get(n) else {
                self.missing.insert(n);
                continue;
            };
            next(n, &o, &mut stack)?;
        }
        Ok(())
    }
}

/// What `o` draws or needs to be drawn. Only one thing is left out: the object a signature
/// says it is about (`/Data` of its `/Reference`, which for a certified document is the
/// catalog). It is told by its shape, an array of dictionaries, which is nothing a page can
/// draw whatever else the object claims to be.
fn drawn_refs(o: &Obj, budget: &Budget, out: &mut Vec<u32>) -> Result<(), Why> {
    let Some(d) = plain_dict(o).filter(|d| matches!(name_of(d, b"Type"), Some(b"Sig" | b"DocTimeStamp"))) else { return refs_of(o, budget, out) };
    for (k, v) in &d.0 {
        match v {
            Obj::Array(a) if k == b"Reference" => {
                for x in a {
                    match x {
                        Obj::Dict(r) if r.get(b"TransformMethod").is_some() => {
                            for (_, v) in r.0.iter().filter(|(k, _)| k != b"Data") {
                                refs_of(v, budget, out)?;
                            }
                        }
                        x => refs_of(x, budget, out)?,
                    }
                }
            }
            v => refs_of(v, budget, out)?,
        }
    }
    Ok(())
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

/// An annotation that is neither shown nor printed.
pub(crate) fn hidden(d: &Dict) -> bool {
    matches!(d.get(b"F"), Some(Obj::Int(f @ 0..=1023)) if f & 2 != 0)
}

/// The flags of an annotation that is always seen where its rectangle says: printed, read only
/// and locked. The others may hide it, or show it with another size.
fn plain_flags(d: &Dict) -> bool {
    const FLAGS: i64 = 4 | 64 | 128 | 512;
    d.get(b"F").is_none_or(|f| matches!(f, Obj::Int(f) if f & !FLAGS == 0))
}

/// A rectangle, from its bottom left corner to the top right one.
fn rect(f: &File, r: Option<&Obj>) -> Option<[f64; 4]> {
    let r = f.resolve(r?);
    let r = r.as_array().filter(|a| a.len() == 4)?;
    let mut n = [0.; 4];
    for (n, x) in n.iter_mut().zip(r) {
        *n = x.as_f64().filter(|x| x.is_finite())?;
    }
    Some([n[0].min(n[2]), n[1].min(n[3]), n[0].max(n[2]), n[1].max(n[3])])
}

fn area(r: [f64; 4]) -> f64 {
    (r[2] - r[0]) * (r[3] - r[1])
}

/// A rectangle with no area.
fn zero_area(r: Option<&Obj>) -> bool {
    let Some(v) = r.and_then(Obj::as_array) else { return false };
    let n: Vec<f64> = v.iter().filter_map(Obj::as_f64).collect();
    n.len() == 4 && v.len() == 4 && (n[2] == n[0] || n[3] == n[1])
}

/// A widget with only what does not draw: some readers paint the border and the background
/// (`/BS`, `/MK`) also around a rectangle without area.
fn bare(d: &Dict) -> bool {
    const KEYS: [&[u8]; 19] = [b"Type", b"Subtype", b"Rect", b"F", b"FT", b"Ff", b"T", b"TU", b"TM", b"V", b"P", b"Parent", b"AP", b"AS", b"M", b"NM", b"Border", b"Lock", b"SV"];
    let no_border = d.get(b"Border").is_none_or(|b| matches!(b, Obj::Array(a) if a.len() == 3 && a.iter().all(|x| x.as_f64() == Some(0.))));
    no_border && d.0.iter().all(|(k, _)| KEYS.contains(&k.as_slice()))
}

/// The fields above others, each looked at once.
struct Fields<'a> {
    f: &'a File,
    budget: &'a Budget,
    /// Whether what each says its children are is a signature.
    signature: RefCell<HashMap<u32, bool>>,
}

impl Fields<'_> {
    /// A field (or the widget of one) of signature type: its own `/FT` or the nearest above.
    fn signature(&self, d: &Dict) -> Result<bool, Why> {
        let own = |d: &Dict| d.get(b"FT").map(|t| self.f.resolve(t).as_name() == Some(b"Sig"));
        if let Some(r) = own(d) {
            return Ok(r);
        }
        let mut above = vec![];
        let mut next = d.get(b"Parent").cloned();
        let r = loop {
            self.budget.spend(1)?;
            let Some(Obj::Ref(p, _)) = next else { break false };
            if let Some(r) = self.signature.borrow().get(&p) {
                break *r;
            }
            // In a loop, or too deep: not a field of any type.
            if above.contains(&p) || above.len() > MAX_DEPTH {
                break false;
            }
            above.push(p);
            let o = self.f.get(p);
            let Some(d) = o.as_deref().and_then(plain_dict) else { break false };
            if let Some(r) = own(d) {
                break r;
            }
            next = d.get(b"Parent").cloned();
        };
        self.signature.borrow_mut().extend(above.into_iter().map(|p| (p, r)));
        Ok(r)
    }
}

/// What is known of the signed revision to judge the changes to it: what can be seen on its
/// pages, and the objects that have a role a signature may change.
struct Judge<'a> {
    old: &'a File,
    new: &'a File,
    budget: &'a Budget,
    /// Everything the pages draw or show: their content, resources, appearances, layers.
    drawn: HashSet<u32>,
    /// The pages, by the page tree.
    pages: HashSet<u32>,
    /// The annotations of the pages, and the fields they belong to.
    shown: HashSet<u32>,
    /// The object streams that objects of the signed revision are in.
    streams: HashSet<u32>,
    /// How many times the document points at each object: one with a role that may change
    /// must have no other.
    uses: HashMap<u32, u32>,
    /// The section (0 is the newest) that defines each changed object.
    updates: &'a Updates,
    old_xrefs: HashSet<usize>,
    root: Option<u32>,
    info: Option<u32>,
    form: Option<u32>,
    fields: Option<u32>,
    dss: Option<u32>,
    metadata: Option<u32>,
    /// The `/Annots` arrays of the pages that are objects of their own.
    annots: HashSet<u32>,
    /// Signature fields of the form that were not signed yet.
    unsigned: HashSet<u32>,
    /// The fields of the file as it is now.
    now: Fields<'a>,
    /// The boxes that are seen of the signatures added: the page each says and its area.
    boxes: RefCell<HashMap<u32, (u32, f64)>>,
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
        self.old.offset(n).is_some_and(|x| self.old_xrefs.contains(&x)) && !self.reached(n) && !self.streams.contains(&n) && !self.uses.contains_key(&n)
    }
    fn is_new(&self, n: u32) -> bool {
        !self.old.listed(n) && self.new.get(n).is_some()
    }
    /// An array that only grew: what it got is judged by `added`.
    fn grown(&self, a: &[Obj], b: &[Obj], added: &dyn Fn(&Self, &Obj) -> Verdict, what: &str) -> Verdict {
        self.budget.spend(b.len())?;
        if b.len() < a.len() || b[..a.len()] != a[..] {
            return no(format!("{what} lost or changed an entry"));
        }
        let mut r = After::Nothing;
        for x in &b[a.len()..] {
            r.join(added(self, x)?);
        }
        Ok(r)
    }
    /// An appearance (or none) that draws nothing whatever its place: a single stream without
    /// data nor resources. Some readers draw it even in a rectangle without area.
    fn blank(&self, f: &File, d: &Dict) -> bool {
        let Some(ap) = d.get(b"AP") else { return true };
        let ap = f.resolve(ap);
        let Some(ap) = plain_dict(&ap).filter(|x| x.0.len() == 1) else { return false };
        let Some(n) = ap.get(b"N") else { return false };
        let n = f.resolve(n);
        let Some(s) = n.as_stream() else { return false };
        s.raw.is_empty() && s.dict.0.iter().all(|(k, _)| matches!(k.as_slice(), b"Type" | b"Subtype" | b"FormType" | b"BBox" | b"Matrix" | b"Length"))
    }
    /// The number of the dictionary of a signature made in the same update as object `k`.
    fn made_with(&self, v: Option<&Obj>, k: u32) -> Option<u32> {
        let Some(Obj::Ref(s, _)) = v else { return None };
        let section = |n: &u32| self.updates.numbers.get(n).map(|x| x.0);
        let good = self.is_new(*s) && section(s).is_some() && section(s) == section(&k) && self.new.get(*s).as_deref().and_then(plain_dict).is_some_and(|d| matches!(name_of(d, b"Type"), Some(b"Sig" | b"DocTimeStamp")));
        good.then_some(*s)
    }
    /// Widget `k`, which is seen, is only what its rectangle says, on the page it says: it is kept
    /// to be measured with the others (`covered`).
    fn plain_box(&self, k: u32, d: &Dict) -> bool {
        let (Some(p), Some(r)) = (ref_num(d.get(b"P")).filter(|p| self.pages.contains(p)), rect(self.new, d.get(b"Rect"))) else { return false };
        self.boxes.borrow_mut().insert(k, (p, area(r)));
        plain_flags(d)
    }
    /// The boxes added take together a small part of what is seen of each page, and each is
    /// once in the list of its page and in no other: larger, or somewhere else, they would be
    /// another page over the signed one.
    fn covered(&self) -> Result<(), Why> {
        const NO: &str = "the box of a signature is not on the page it says";
        let boxes = self.boxes.borrow();
        if boxes.is_empty() {
            return Ok(());
        }
        let mut found = HashSet::new();
        for p in &self.pages {
            self.budget.spend(1)?;
            let page = self.new.get(*p);
            let Some(list) = page.as_deref().and_then(plain_dict).and_then(|d| d.get(b"Annots")) else { continue };
            let list = self.new.resolve(list);
            let list = list.as_array().unwrap_or_default();
            self.budget.spend(list.len())?;
            let mut taken = 0.;
            for (k, (at, area)) in list.iter().filter_map(|x| ref_num(Some(x))).filter_map(|k| Some((k, boxes.get(&k)?))) {
                if at != p || !found.insert(k) {
                    return no(NO);
                }
                taken += area;
            }
            // All of each box counts, also what is out of the page: nobody draws one there.
            if taken > 0. && !self.seen_area(*p)?.is_some_and(|a| taken * MOST_OF_PAGE <= a) {
                return no(COVERED);
            }
        }
        if found.len() < boxes.len() {
            return no(NO);
        }
        Ok(())
    }
    /// The area that is seen of a page of the signed revision: its `/CropBox` in its `/MediaBox`,
    /// its own or of the nodes above it.
    fn seen_area(&self, page: u32) -> Result<Option<f64>, Why> {
        let (mut media, mut crop) = (None, None);
        let mut next = Some(page);
        for _ in 0..64 {
            self.budget.spend(1)?;
            let Some(o) = next.and_then(|n| self.old.get(n)) else { break };
            let Some(d) = plain_dict(&o) else { break };
            for (k, found) in [(&b"MediaBox"[..], &mut media), (b"CropBox", &mut crop)] {
                if let (None, Some(x)) = (&found, d.get(k)) {
                    *found = Some(rect(self.old, Some(x)));
                }
            }
            next = ref_num(d.get(b"Parent"));
        }
        let Some(Some(m)) = media else { return Ok(None) };
        let Some(c) = crop.unwrap_or(Some(m)) else { return Ok(None) };
        let (w, h) = (m[2].min(c[2]) - m[0].max(c[0]), m[3].min(c[3]) - m[1].max(c[1]));
        Ok((w > 0. && h > 0.).then_some(w * h))
    }
    /// A widget added to a page: only one of a signature made in the same update, invisible or
    /// a box that takes a part of the page.
    fn widget(&self, x: &Obj) -> Verdict {
        const NO: &str = "an annotation was added that other readers may show over the page";
        self.budget.spend(1)?;
        let Some(k) = ref_num(Some(x)).filter(|k| self.is_new(*k)) else { return no(NO) };
        let o = self.new.get(k);
        let Some(d) = o.as_deref().and_then(plain_dict) else { return no(NO) };
        if name_of(d, b"Subtype") != Some(b"Widget") || !self.now.signature(d)? || self.acts(d)? {
            return no(NO);
        }
        let unseen = hidden(d) || zero_area(d.get(b"Rect")) && bare(d) && self.blank(self.new, d);
        if !unseen && !self.plain_box(k, d) {
            return no(NO);
        }
        let signed = match d.get(b"V") {
            Some(v) => self.made_with(Some(v), k),
            None => d.get(b"Parent").and_then(|p| self.made_with(self.new.resolve(p).as_dict().and_then(|p| p.get(b"V")), k)),
        };
        match signed {
            Some(_) if unseen => Ok(After::Signatures),
            Some(s) => Ok(After::Boxes(vec![s])),
            None => no(NO),
        }
    }
    /// It runs something (`/A`, `/AA`), itself or a field above it.
    fn acts(&self, d: &Dict) -> Result<bool, Why> {
        let own = |d: &Dict| d.get(b"A").is_some() || d.get(b"AA").is_some();
        if own(d) {
            return Ok(true);
        }
        let mut next = d.get(b"Parent").cloned();
        for _ in 0..MAX_DEPTH {
            self.budget.spend(1)?;
            let p = match next {
                None => return Ok(false),
                Some(Obj::Ref(p, _)) => self.new.get(p),
                Some(_) => return Ok(true),
            };
            let Some(d) = p.as_deref().and_then(plain_dict).filter(|d| !own(d)) else { return Ok(true) };
            next = d.get(b"Parent").cloned();
        }
        Ok(true)
    }
    /// A field added to the form: a new signature field, with its widget or widgets.
    fn field(&self, x: &Obj) -> Verdict {
        const NO: &str = "a field was added to the form that is not a signature";
        self.budget.spend(1)?;
        let Some(k) = ref_num(Some(x)).filter(|k| self.is_new(*k)) else { return no(NO) };
        let o = self.new.get(k);
        let Some(d) = o.as_deref().and_then(plain_dict) else { return no(NO) };
        if d.get(b"Subtype").is_some() || d.get(b"Rect").is_some() {
            return self.widget(x);
        }
        let Some(kids) = d.get(b"Kids") else { return no(NO) };
        let kids = self.new.resolve(kids);
        match kids.as_array() {
            Some(kids) if !kids.is_empty() && kids.len() <= MAX_FIELDS && self.now.signature(d)? && !self.acts(d)? => {
                let mut r = After::Nothing;
                for k in kids {
                    r.join(self.widget(k)?);
                }
                Ok(r)
            }
            _ => no(NO),
        }
    }
    /// A list, before and now (each a value or a reference, or missing), that only grew.
    fn list(&self, a: Option<&Obj>, b: Option<&Obj>, added: &dyn Fn(&Self, &Obj) -> Verdict, what: &str) -> Verdict {
        if a == b {
            // If it is an object of its own, it is judged when its number comes.
            return Ok(After::Nothing);
        }
        let empty = Obj::Array(vec![]);
        let (a, b) = (self.old.resolve(a.unwrap_or(&empty)), self.new.resolve(b.unwrap_or(&empty)));
        match (a.as_array(), b.as_array()) {
            (Some(a), Some(b)) => self.grown(a, b, added, what),
            _ => no(format!("{what} were replaced")),
        }
    }
    /// A form, before (`None`: there was none) and now.
    fn form(&self, od: Option<&Dict>, wd: &Dict) -> Verdict {
        const NO: &str = "the form was changed";
        if wd.get(b"SigFlags").is_some_and(|x| !matches!(x, Obj::Int(_))) {
            return no(NO);
        }
        let none = Dict::default();
        if !same_except(od.unwrap_or(&none), wd, &[b"Fields", b"SigFlags"], &[]) {
            return no(NO);
        }
        self.list(od.and_then(|d| d.get(b"Fields")), wd.get(b"Fields"), &|j, x| j.field(x), "the fields of the form")
    }
    /// The catalog of the document.
    fn catalog(&self, od: &Dict, wd: &Dict) -> Verdict {
        if !same_except(od, wd, &[b"AcroForm", b"DSS", b"Metadata", b"Extensions"], &[]) {
            return no("the document catalog was changed");
        }
        let mut r = After::Nothing;
        let (a, b) = (od.get(b"AcroForm"), wd.get(b"AcroForm"));
        if a != b {
            r.join(match (a, b) {
                (Some(Obj::Dict(a)), Some(Obj::Dict(b))) => self.form(Some(a), b)?,
                (None, Some(Obj::Dict(b))) => self.form(None, b)?,
                (None, Some(Obj::Ref(m, _))) if self.is_new(*m) => match self.new.get(*m).as_deref().and_then(plain_dict) {
                    Some(b) => self.form(None, b)?,
                    None => return no("the form was changed"),
                },
                _ => return no("the form was replaced"),
            });
        }
        let outside = |x: Option<&Obj>, ok: &dyn Fn(&Obj) -> bool| match x {
            Some(Obj::Ref(m, _)) if !self.reached(*m) => self.new.get(*m).is_some_and(|o| ok(&o)),
            _ => false,
        };
        if od.get(b"DSS") != wd.get(b"DSS") && !outside(wd.get(b"DSS"), &|o| plain_dict(o).is_some()) {
            return no("the security store points somewhere it should not");
        }
        if od.get(b"Metadata") != wd.get(b"Metadata") {
            if !outside(wd.get(b"Metadata"), &|o| o.as_stream().is_some() && is_type(o, b"Metadata")) {
                return no("the metadata points somewhere it should not");
            }
            r.join(After::Other);
        }
        Ok(r)
    }
    /// A page: only its annotations may grow, by signatures.
    fn page(&self, od: &Dict, w: &Obj) -> Verdict {
        const BOXES: [&[u8]; 5] = [b"MediaBox", b"CropBox", b"BleedBox", b"TrimBox", b"ArtBox"];
        let Some(wd) = plain_dict(w) else { return no("a page was replaced") };
        if name_of(wd, b"Type") != Some(b"Page") || !same_except(od, wd, &[b"Annots"], &BOXES) {
            return no("a page was changed");
        }
        self.list(od.get(b"Annots"), wd.get(b"Annots"), &|j, x| j.widget(x), "the annotations of a page")
    }
    /// A signature field of the form that is signed now: only its value may change, and get an
    /// appearance, which draws nothing if it has no area and is a box that is seen if it has.
    fn signed_field(&self, n: u32, od: &Dict, w: &Obj) -> Verdict {
        let Some(wd) = plain_dict(w) else { return no("a signature field was replaced") };
        let blank = zero_area(od.get(b"Rect")) && bare(od) && self.blank(self.old, od) && self.blank(self.new, wd);
        let Some(s) = self.made_with(wd.get(b"V"), n) else { return no("a signature field was changed") };
        let same = |keys: &[&[u8]]| same_except(od, wd, keys, &[b"Rect"]);
        if same(if blank { &[b"V", b"AP"] } else { &[b"V"] }) {
            Ok(After::Signatures)
        } else if !zero_area(od.get(b"Rect")) && !hidden(od) && same(&[b"V", b"AP", b"M"]) {
            Ok(After::Boxes(vec![s]))
        } else {
            no("a signature field was changed")
        }
    }
    /// Object `n` of the signed revision, `o`, now `w`.
    fn old(&self, n: u32, o: &Obj, w: &Obj) -> Verdict {
        if o == w {
            return Ok(After::Nothing);
        }
        if self.streams.contains(&n) {
            return no("an object stream of the signed revision was changed");
        }
        if self.old_xref(n) {
            // A cross-reference stream of the signed revision: read, never shown.
            return Ok(After::Nothing);
        }
        let od = plain_dict(o);
        if let Some(od) = od.filter(|_| self.unsigned.contains(&n) && !self.drawn.contains(&n)) {
            return self.signed_field(n, od, w);
        }
        if self.only(Some(n), n, 1) && self.annots.contains(&n) && !self.drawn.contains(&n) {
            return match (o, w) {
                (Obj::Array(a), Obj::Array(b)) => self.grown(a, b, &|j, x| j.widget(x), "the annotations of a page"),
                _ => no("the annotations of a page were replaced"),
            };
        }
        if self.reached(n) {
            return match od {
                Some(od) if self.pages.contains(&n) && name_of(od, b"Type") == Some(b"Page") => self.page(od, w),
                _ => no(format!("object {n}, which the pages show, was changed")),
            };
        }
        match (od, plain_dict(w)) {
            (Some(od), Some(wd)) if self.root == Some(n) => self.catalog(od, wd),
            (Some(od), Some(wd)) if self.only(self.form, n, 1) => self.form(Some(od), wd),
            (Some(_), Some(_)) if self.only(self.info, n, 0) => Ok(After::Other),
            (Some(_), Some(_)) if self.only(self.dss, n, 1) => Ok(After::Nothing),
            _ if self.only(self.metadata, n, 1) && w.as_stream().is_some() && is_type(w, b"Metadata") => Ok(After::Other),
            _ if self.only(self.fields, n, 1) => match (o, w) {
                (Obj::Array(a), Obj::Array(b)) => self.grown(a, b, &|j, x| j.field(x), "the fields of the form"),
                _ => no("the form was changed"),
            },
            _ => no(format!("object {n} changed")),
        }
    }
}

/// What the pages of a revision show, before following what each thing draws.
#[derive(Default)]
struct Shown {
    pages: HashSet<u32>,
    annots: HashSet<u32>,
    shown: HashSet<u32>,
    /// What the annotations draw.
    starts: Vec<u32>,
}

fn shown(f: &File, cat: &Dict, budget: &Budget) -> Result<Shown, Why> {
    let mut s = Shown::default();
    let mut nodes = HashSet::new();
    // Lists that are objects of their own: many nodes may have the same.
    let mut lists = HashSet::new();
    let mut climbed = HashSet::new();
    let mut stack: Vec<u32> = ref_num(cat.get(b"Pages")).into_iter().collect();
    while let Some(n) = stack.pop() {
        budget.spend(1)?;
        if !nodes.insert(n) {
            continue;
        }
        if nodes.len() > MAX_COMPARED {
            return no(MANY);
        }
        let Some(o) = f.get(n) else { continue };
        let Some(d) = plain_dict(&o) else { continue };
        if let Some(k) = d.get(b"Kids") {
            if ref_num(Some(k)).is_none_or(|l| lists.insert(l)) {
                refs_of(&f.resolve(k), budget, &mut stack)?;
            }
            continue;
        }
        s.pages.insert(n);
        let Some(list) = d.get(b"Annots") else { continue };
        if ref_num(Some(list)).is_some_and(|a| !s.annots.insert(a)) {
            continue;
        }
        let list = f.resolve(list);
        for x in list.as_array().unwrap_or_default() {
            budget.spend(1)?;
            // What the annotation draws, but for the field above it, which leads back here.
            let mut at = f.resolve(x);
            if let Obj::Ref(a, _) = x {
                s.shown.insert(*a);
                if !climbed.insert(*a) {
                    continue;
                }
            }
            while let Some(d) = at.as_dict() {
                for (_, v) in d.0.iter().filter(|(k, _)| !matches!(k.as_slice(), b"Parent" | b"P" | b"Kids")) {
                    refs_of(v, budget, &mut s.starts)?;
                }
                let Some(Obj::Ref(p, _)) = d.get(b"Parent") else { break };
                s.shown.insert(*p);
                if !climbed.insert(*p) {
                    break;
                }
                let Some(p) = f.get(*p) else { break };
                at = crate::file::Res::O(p);
            }
        }
    }
    Ok(s)
}

/// The signature fields of the form that are not signed.
fn unsigned(f: &File, list: Option<&Obj>, budget: &Budget) -> Result<HashSet<u32>, Why> {
    let types = Fields { f, budget, signature: Default::default() };
    let mut out = HashSet::new();
    let (mut seen, mut lists) = (HashSet::new(), HashSet::new());
    let mut stack = vec![];
    let mut push = |stack: &mut Vec<u32>, x: &Obj| -> Result<(), Why> {
        if ref_num(Some(x)).is_none_or(|l| lists.insert(l)) {
            let a = f.resolve(x);
            let a = a.as_array().unwrap_or_default();
            budget.spend(a.len())?;
            stack.extend(a.iter().filter_map(|x| ref_num(Some(x))));
        }
        Ok(())
    };
    if let Some(x) = list {
        push(&mut stack, x)?;
    }
    while let Some(n) = stack.pop() {
        budget.spend(1)?;
        if !seen.insert(n) {
            continue;
        }
        let Some(o) = f.get(n) else { continue };
        let Some(d) = plain_dict(&o) else { continue };
        match d.get(b"Kids") {
            Some(k) => push(&mut stack, k)?,
            None if d.get(b"V").is_none() && types.signature(d)? => {
                out.insert(n);
            }
            None => {}
        }
    }
    Ok(out)
}

/// A file with signatures whose later updates are looked at. The file is read once, and the
/// work for all its signatures together is bounded: past it, what cannot be told is a change.
pub struct Revisions<'a> {
    b: &'a [u8],
    password: Option<&'a str>,
    file: OnceCell<Option<File>>,
    /// The objects in it, listed or not.
    places: OnceCell<Result<Places, Why>>,
    /// The file as it is now would be the same without its cross-reference.
    agrees: OnceCell<Result<(), Why>>,
    budget: Budget,
}

/// What the file has after the revision that ends at `end`: see `Revisions::after`.
pub fn after(b: &[u8], password: Option<&str>, end: usize) -> After {
    Revisions::new(b, password).after(end)
}

impl<'a> Revisions<'a> {
    pub fn new(b: &'a [u8], password: Option<&'a str>) -> Revisions<'a> {
        Revisions { b, password, file: OnceCell::new(), places: OnceCell::new(), agrees: OnceCell::new(), budget: Budget::new(MAX_COMPARISON) }
    }

    /// What the file has after the revision that ends at `end` (where a signature's byte range
    /// ends): updates that only add signatures or harmless things, or changes to what was
    /// signed. Anything not known to be harmless is a change.
    pub fn after(&self, end: usize) -> After {
        self.compare(end).unwrap_or_else(After::Changed)
    }

    /// Opens a revision to be compared.
    fn open(&self, b: &[u8]) -> Result<File, Why> {
        self.budget.spend(b.len() / 64)?;
        let Ok(f) = File::open(b.to_vec(), self.password) else { return no("the file cannot be read") };
        if f.rebuilt {
            return no("the cross-reference of the file is broken");
        }
        // Only structure is decompressed here, which does not grow as images do.
        f.limit_inflated(b.len().saturating_mul(10).saturating_add(8 << 20));
        self.budget.spend(f.entries().len().saturating_mul(4))?;
        Ok(f)
    }

    fn compare(&self, end: usize) -> Verdict {
        let (b, budget) = (self.b, &self.budget);
        if end > b.len() {
            return no("the signature goes beyond the end of the file");
        }
        if end == b.len() {
            return Ok(After::Nothing);
        }
        let shift = header(b);
        if end <= shift {
            return no("the signature covers nothing");
        }
        let signed = &b[..end];
        let trimmed = signed.iter().rposition(|c| !crate::object::is_white(*c)).map_or(&signed[..0], |i| &signed[..=i]);
        if !trimmed.ends_with(b"%%EOF") {
            return no("the signature does not end at the end of a revision");
        }
        let old = &self.open(signed)?;
        // Whatever comes after may make a reader look for the objects by itself.
        let places = self.places.get_or_init(|| Places::find(&b[shift..], budget)).as_ref().map_err(Clone::clone)?;
        places.agree(old, budget)?;
        if b[end..].iter().all(|c| crate::object::is_white(*c)) {
            if b.len() - end > update::MAX_WHITE {
                return no("there is too much white space after the signature");
            }
            return Ok(After::Nothing);
        }
        let new = match self.file.get() {
            Some(f) => f,
            None => {
                let f = self.open(b).ok();
                self.file.get_or_init(|| f)
            }
        };
        let Some(new) = new else { return no("the file cannot be read") };
        let Some(&last) = old.chain.first() else { return no("the signed revision lacks a cross-reference") };
        let Some(k) = new.chain.iter().position(|x| *x == last).filter(|k| new.chain[*k..] == old.chain[..]) else { return no("what follows the signature is not an incremental update") };
        let later = &new.chain[..k];
        if later.is_empty() {
            return no("there is something after the signature that is not an update");
        }
        let updates = &update::read(new, end - shift, later, last, &old.trailer, budget)?;
        if updates.numbers.len() > MAX_COMPARED {
            return no("too many changes to compare");
        }
        self.agrees.get_or_init(|| places.agree(new, budget)).as_ref().map_err(Clone::clone)?;
        // Objects out of the size of the signed revision, which a larger one brings in.
        let size = |f: &File| f.trailer.get(b"Size").and_then(Obj::as_i64).unwrap_or(0);
        if size(new) > size(old) && old.entries().iter().any(|(n, e)| *n as i64 >= size(old) && !matches!(e, Entry::At(o) if *o == usize::MAX || old.chain.contains(o))) {
            return no("the signed revision has objects out of its size");
        }
        self.places(old, new, updates)?;
        self.sealed(old, new, updates)?;
        let mut r = self.judge(old, new, updates)?;
        if [old, new].iter().any(|f| f.exhausted.get() || f.lossy.get()) {
            return no("part of the file could not be read");
        }
        // Whatever the update has, there is one: it cannot end up as nothing.
        if r == After::Nothing || new.trailer.get(b"Info") != old.trailer.get(b"Info") {
            r.join(After::Other);
        }
        Ok(r)
    }

    /// The objects the updates do not define are where they were, and those they define have
    /// the generation they had.
    fn places(&self, old: &File, new: &File, updates: &Updates) -> Result<(), Why> {
        const NO: &str = "the cross-reference of the signed revision was changed";
        let (a, b) = (old.entries(), new.entries());
        self.budget.spend(b.len())?;
        if a.iter().any(|(n, e)| !updates.numbers.contains_key(n) && b.get(n) != Some(e)) || b.keys().any(|n| !updates.numbers.contains_key(n) && !a.contains_key(n)) {
            return no(NO);
        }
        let mut before: HashMap<u32, u32> = HashMap::new();
        for off in &old.chain {
            let mut count = 0;
            let t = old.rows(*off, usize::MAX, &mut |n, g, _| {
                count += 1;
                if updates.numbers.contains_key(&n) {
                    before.entry(n).or_insert(g);
                }
            });
            self.budget.spend(count)?;
            if t.is_none() {
                return no(NO);
            }
        }
        for (n, (_, g)) in &updates.numbers {
            let was = if old.listed(*n) { before.get(n).copied() } else { Some(0) };
            // What the object itself says: its cross-reference may say another thing.
            let own = match old.offset(*n) {
                Some(off) => generation(old.data(), off),
                None => Some(0),
            };
            if new.listed(*n) && (was != Some(*g) || own != Some(*g)) {
                return no(format!("object {n} has another generation"));
            }
        }
        Ok(())
    }

    /// What the updates of an encrypted file have is decrypted by everybody to the same: with the
    /// same key, and nothing in it is broken. What is broken is read here as well as can be.
    fn sealed(&self, old: &File, new: &File, updates: &Updates) -> Result<(), Why> {
        if !old.encrypted() && !new.encrypted() {
            return Ok(());
        }
        if old.encrypted() != new.encrypted() || old.trailer.get(b"ID") != new.trailer.get(b"ID") || !new.told() {
            return no("the encryption of the file was changed");
        }
        for n in updates.numbers.keys().filter(|n| new.listed(**n)) {
            self.budget.spend(4)?;
            // The cross-reference streams are not encrypted.
            if new.offset(*n).is_some_and(|o| new.chain.contains(&o)) {
                continue;
            }
            if !new.faithful(*n) || !new.whole_stream(*n) {
                return no(format!("object {n} is not well encrypted"));
            }
        }
        Ok(())
    }

    fn judge(&self, old: &File, new: &File, updates: &Updates) -> Verdict {
        let budget = &self.budget;
        let cat = old.catalog();
        let Shown { pages, annots, shown, mut starts } = shown(old, &cat, budget)?;
        // The object streams, and what they and the cross-references need to be read.
        let streams: HashSet<u32> = old.entries().values().filter_map(|e| if let Entry::In(s, _) = e { Some(*s) } else { None }).collect();
        let mut structure: Vec<u32> = streams.iter().copied().collect();
        for off in &old.chain {
            let d = old.trailer_of(*off as i64);
            if d.0.iter().enumerate().any(|(i, (k, _))| d.0.len() <= 32 && d.0[..i].iter().any(|x| x.0 == *k)) {
                return no("a trailer of the signed revision has the same key twice");
            }
            for (_, v) in d.0.iter().filter(|(k, _)| !matches!(k.as_slice(), b"Root" | b"Info")) {
                refs_of(v, budget, &mut structure)?;
            }
        }
        starts.extend(&structure);
        for k in [&b"Pages"[..], b"OCProperties"] {
            if let Some(x) = cat.get(k) {
                refs_of(x, budget, &mut starts)?;
            }
        }
        let mut drawn = Walk::default();
        drawn.run(old, budget, starts, &mut |n, o, out| match plain_dict(o) {
            // The annotations of a page are those above.
            Some(d) if pages.contains(&n) => d.0.iter().filter(|(k, _)| k != b"Annots").try_for_each(|(_, v)| refs_of(v, budget, out)),
            _ => drawn_refs(o, budget, out),
        })?;
        // The pages are there by the page tree, and judged as pages; being also something they
        // draw does not matter, since what may change in them is nothing that can be drawn.
        //
        // Everything the signed revision points to: how many times, and what it pointed at
        // before it existed.
        let mut all = Walk::default();
        let mut uses = HashMap::new();
        let mut starts = structure;
        for k in [&b"Root"[..], b"Info"] {
            if let Some(x) = old.trailer.get(k) {
                refs_of(x, budget, &mut starts)?;
            }
        }
        all.run(old, budget, starts, &mut |_, o, out| {
            let from = out.len();
            refs_of(o, budget, out)?;
            for n in &out[from..] {
                *uses.entry(*n).or_insert(0) += 1;
            }
            Ok(())
        })?;
        if all.missing.iter().chain(&drawn.missing).any(|n| old.listed(*n)) {
            return no("an object of the signed revision cannot be read");
        }
        let form = cat.get(b"AcroForm").map(|x| old.resolve(x));
        let fields = form.as_ref().and_then(|f| f.as_dict()).and_then(|f| f.get(b"Fields"));
        let j = Judge {
            old,
            new,
            budget,
            drawn: drawn.seen,
            pages,
            shown,
            streams,
            uses,
            updates,
            old_xrefs: old.chain.iter().copied().collect(),
            root: ref_num(old.trailer.get(b"Root")),
            info: ref_num(old.trailer.get(b"Info")),
            form: ref_num(cat.get(b"AcroForm")),
            fields: ref_num(fields),
            dss: ref_num(cat.get(b"DSS")),
            metadata: ref_num(cat.get(b"Metadata")),
            annots,
            unsigned: unsigned(old, fields, budget)?,
            now: Fields { f: new, budget, signature: Default::default() },
            boxes: Default::default(),
        };
        let size = old.trailer.get(b"Size").and_then(Obj::as_i64).unwrap_or(0).clamp(0, u32::MAX as i64) as u32;
        let new_xrefs: HashSet<usize> = new.chain.iter().copied().collect();
        let mut r = After::Nothing;
        let (mut added, mut starts) = (vec![], vec![]);
        for x in [new.trailer.get(b"Root"), new.trailer.get(b"Info")].into_iter().flatten() {
            refs_of(x, budget, &mut starts)?;
        }
        for &n in updates.numbers.keys() {
            budget.spend(1)?;
            let (o, w) = (old.get(n), new.get(n));
            if o.is_none() && old.listed(n) || w.is_none() && new.listed(n) {
                return no(format!("object {n} cannot be read"));
            }
            match (o, w) {
                (None, None) => {}
                (None, Some(_)) if n < size => return no(format!("object {n} was free and is used now")),
                (None, Some(_)) if all.missing.contains(&n) => return no(format!("object {n}, which the signed revision pointed at, is defined now")),
                (None, Some(w)) => {
                    let exempt = new.offset(n).is_some_and(|x| new_xrefs.contains(&x)) || matches!(*w, Obj::Null) || (w.as_stream().is_some() && is_type(&w, b"ObjStm"));
                    if !exempt {
                        added.push(n);
                    }
                }
                (Some(_), None) if j.old_xref(n) => {}
                (Some(_), None) => return no(format!("object {n} was removed")),
                (Some(o), Some(w)) => {
                    // A key that was twice in it: other readers may have taken the other one.
                    update::clear(&o, budget)?;
                    if let Some(off) = old.offset(n) {
                        update::plain(old, off, budget)?;
                    }
                    if o != w {
                        refs_of(&w, budget, &mut starts)?;
                    }
                    r.join(j.old(n, &o, &w)?);
                }
            }
        }
        j.covered()?;
        // New objects that nothing points to: not shown, but there. Only new objects are
        // followed: what they point to in the signed revision is as it was.
        if !added.is_empty() {
            let mut used = Walk::default();
            let starts: Vec<u32> = starts.into_iter().filter(|n| j.is_new(*n)).collect();
            used.run(new, budget, starts, &mut |n, o, out| if j.is_new(n) { refs_of(o, budget, out) } else { Ok(()) })?;
            if added.iter().any(|n| !used.seen.contains(n)) {
                r.join(After::Other);
            }
        }
        Ok(r)
    }
}

/// The generation an object at `off` says it has.
fn generation(data: &[u8], off: usize) -> Option<u32> {
    let mut l = Lexer::new(data, off);
    match (l.token(), l.token()) {
        (Some(Tok::Obj(Obj::Int(_))), Some(Tok::Obj(Obj::Int(g)))) => u32::try_from(g).ok(),
        _ => None,
    }
}

/// What other readers show or do with a PDF that is not drawn when it is opened here as a
/// drawing: signing it signs those too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unseen {
    /// Pages or annotations beyond those that are read: there may be anything in them.
    NotRead,
    /// Annotations with an appearance of their own, drawn over the pages; not the boxes of a
    /// form that show, for sure, what their field says (`forms::agreed`).
    Annotations,
    /// Optional content (layers).
    Layers,
    /// An XFA form, which some readers draw instead of the pages.
    Xfa,
    /// Actions (JavaScript among them) run on opening the document or a page.
    Actions,
    /// Objects no cross-reference lists, or replaced ones, which are seen if the
    /// cross-reference is lost.
    Leftovers,
}

/// What is in the PDF that is not drawn here (see `Unseen`), in that order, each once.
pub fn unseen(b: &[u8], password: Option<&str>) -> Result<Vec<Unseen>, Error> {
    unseen_besides(b, password, &[])
}

/// The same, knowing the numbers of the signatures that hold: their boxes are what they signed,
/// and are drawn here.
pub fn unseen_besides(b: &[u8], password: Option<&str>, hold: &[u32]) -> Result<Vec<Unseen>, Error> {
    let mut doc = crate::Document { file: File::open(b.to_vec(), password)?, pages: vec![], pages_cut: false };
    doc.collect_pages();
    let f = &doc.file;
    let cat = f.catalog();
    let mut found = HashSet::new();
    if doc.pages_cut {
        found.insert(Unseen::NotRead);
    }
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
    // Nodes, lists and annotations, each looked at once as what it is: the same object can be several things.
    let mut seen = HashSet::new();
    let mut first = |what: u8, x: &Obj| ref_num(Some(x)).is_none_or(|n| seen.insert((what, n)));
    const NODE: u8 = 0;
    const KIDS: u8 = 1;
    const LIST: u8 = 2;
    const NOTE: u8 = 3;
    let mut visits = 0;
    // The boxes of the form that show what their field says, once one is found.
    let agreed = OnceCell::new();
    while let Some(x) = stack.pop() {
        visits += 1;
        if visits > MAX_COMPARED {
            found.insert(Unseen::NotRead);
            break;
        }
        if !first(NODE, &x) {
            continue;
        }
        let x = f.resolve(&x);
        let Some(d) = x.as_dict() else { continue };
        // A node may say that it is a page and have both: what a reader does with it is not known.
        if let Some(k) = d.get(b"Kids").filter(|k| first(KIDS, k)) {
            let k = f.resolve(k);
            let k = k.as_array().unwrap_or_default();
            if k.len() > MAX_COMPARED {
                found.insert(Unseen::NotRead);
            }
            stack.extend(k.iter().take(MAX_COMPARED).cloned());
        }
        if d.get(b"AA").is_some() {
            found.insert(Unseen::Actions);
        }
        let Some(annots) = d.get(b"Annots").filter(|a| first(LIST, a)) else { continue };
        let annots = f.resolve(annots);
        let annots = annots.as_array().unwrap_or_default();
        // All of them count together, or many pages with a long list each would take forever.
        visits += annots.len();
        if visits > MAX_COMPARED {
            found.insert(Unseen::NotRead);
        }
        for a in annots.iter().take(MAX_COMPARED) {
            if !first(NOTE, a) {
                continue;
            }
            let n = ref_num(Some(a));
            let a = f.resolve(a);
            let Some(a) = a.as_dict() else { continue };
            // Some readers draw their own when there is no /AP: only links and the windows of
            // comments have nothing to show.
            let plain = a.get(b"AP").is_none() && matches!(name_of(a, b"Subtype"), Some(b"Link" | b"Popup"));
            let told = || name_of(a, b"Subtype") == Some(b"Widget") && n.is_some_and(|n| agreed.get_or_init(|| crate::forms::agreed(b)).contains(&n));
            let ours = || {
                let of = |d: &Dict| ref_num(d.get(b"V"));
                let v = of(a).or_else(|| a.get(b"Parent").and_then(|p| f.resolve(p).as_dict().and_then(of)));
                let look = a.get(b"AP").and_then(|x| f.resolve(x).as_dict().and_then(|x| x.get(b"N")).map(|n| f.resolve(n).as_stream().is_some()));
                name_of(a, b"Subtype") == Some(b"Widget") && plain_flags(a) && look == Some(true) && v.is_some_and(|v| hold.contains(&v))
            };
            if !plain && !hidden(a) && !zero_area(a.get(b"Rect")) && !found.contains(&Unseen::Annotations) && !told() && !ours() {
                found.insert(Unseen::Annotations);
            }
            if a.get(b"AA").is_some() {
                found.insert(Unseen::Actions);
            }
        }
    }
    let budget = Budget::new(MAX_COMPARISON);
    if Places::find(f.data(), &budget).and_then(|p| p.agree(f, &budget)).is_err() {
        found.insert(Unseen::Leftovers);
    }
    Ok([Unseen::NotRead, Unseen::Annotations, Unseen::Layers, Unseen::Xfa, Unseen::Actions, Unseen::Leftovers].into_iter().filter(|u| found.contains(u)).collect())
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
    /// Sign this field of the form (`Empty::object`), in its box and where it is, instead of a
    /// new one. Of a `Look` only its drawing counts then.
    pub field: Option<u32>,
    /// The hash (`SHA256`) and the certificate (DER) it is going to be signed with, as a field may
    /// admit only some.
    pub hash: String,
    pub certificate: Vec<u8>,
}

/// The box of a signature, which is seen on a page.
pub struct Look<'a> {
    /// The page, from zero.
    pub page: usize,
    /// Left, top, right and bottom of the box in the page as it is seen, from 0 to 1.
    pub place: [f64; 4],
    /// Draws it, given its width and its height in points.
    pub draw: &'a dyn Fn(f64, f64) -> Option<Drawing>,
}

/// What is in a box.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    /// Operators of a PDF, in points from the bottom left corner. The picture is `/Im0`, of side 1.
    pub content: String,
    pub picture: Option<Picture>,
}

#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Three bytes each pixel, row by row from the top.
    pub rgb: Vec<u8>,
    /// How opaque each pixel is, if not all of them are.
    pub alpha: Option<Vec<u8>>,
}

/// The sides of a box, in points: at least, so that something is read in it.
pub const LEAST_SIDE: f64 = 8.;

/// Why a PDF that is well written is not signed.
pub const FORBIDDEN: &str = "los permisos del PDF no dejan firmarlo";
pub const LOCKED: &str = "firmarlo cambiaría lo que cubren las firmas anteriores";
pub const TOO_MUCH: &str = "el recuadro, junto con los de las otras firmas, taparía más de un cuarto de una página ya firmada: hazlo más pequeño, ponlo en otra página o firma sin él";

/// All that may be said of why one is not, in the words of the interface.
pub const REASONS: [&str; 11] = {
    use empty_fields::*;
    [FORBIDDEN, LOCKED, TOO_MUCH, READ_ONLY, SEVERAL, CERTIFIES, TIMESTAMP, OTHER_KIND, OTHER_CERTIFICATE, OTHER_REASON, GONE]
};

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

/// The bytes of a text string: as it is if it is plain ASCII, else UTF-16BE with its mark.
fn text_bytes(s: &str) -> Vec<u8> {
    let s: String = s.chars().filter(|c| !c.is_control()).take(500).collect();
    if s.is_ascii() {
        return s.into_bytes();
    }
    [0xFE, 0xFF].into_iter().chain(s.encode_utf16().flat_map(u16::to_be_bytes)).collect()
}

/// The same, written: between parentheses if it is plain ASCII, else in hexadecimal.
fn text_string(s: &str) -> Vec<u8> {
    let b = text_bytes(s);
    let mut o = vec![];
    if b.is_ascii() {
        o.push(b'(');
        for c in b {
            if matches!(c, b'(' | b')' | b'\\') {
                o.push(b'\\');
            }
            o.push(c);
        }
        o.push(b')');
    } else {
        o.push(b'<');
        for c in b {
            o.extend_from_slice(format!("{c:02X}").as_bytes());
        }
        o.push(b'>');
    }
    o
}

/// Adds `item` to the array at key `k` of `d`: in the array object it points to (rewritten),
/// or in `d` itself (which the caller rewrites).
fn append(f: &File, up: &mut Update, d: &mut Dict, k: &[u8], item: Obj) -> Result<(), Error> {
    match d.get(k).cloned() {
        Some(Obj::Ref(n, g)) => {
            let mut a = match f.get(n).as_deref() {
                Some(Obj::Array(a)) => a.clone(),
                _ => return Err(Error::Damaged("a list of the document is missing".into())),
            };
            a.push(item);
            up.set(n, g, &Obj::Array(a))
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

/// Something written here as PDF.
fn made(s: &str) -> Result<Obj, Error> {
    crate::object::parse(s.as_bytes()).ok_or_else(|| Error::Damaged("the signature".into()))
}

/// Puts the widget in the structure tree of a tagged PDF (PDF/UA): a `Form` element with the
/// widget, its `/StructParent` and the entry of the parent tree. `None` (untagged, or a tree
/// this does not know how to extend): the widget goes without it.
fn tag(f: &File, up: &mut Update, cat: &Dict, widget: u32, (page, page_gen): (u32, u16), elem: u32, alt: &str) -> Result<Option<i64>, Error> {
    let Some(Obj::Ref(sn, sg)) = cat.get(b"StructTreeRoot").cloned() else { return Ok(None) };
    let mut root = dict_of(f, sn)?;
    let Some(Obj::Ref(pn, pg)) = root.get(b"ParentTree").cloned() else { return Ok(None) };
    let mut tree = dict_of(f, pn)?;
    let Some(Obj::Array(mut nums)) = tree.get(b"Nums").cloned() else { return Ok(None) };
    let used = nums.iter().step_by(2).filter_map(Obj::as_i64).max().map_or(0, |m| m.saturating_add(1));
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
            up.set(dn, dg, &Obj::Dict(d))?;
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
    up.set(pn, pg, &Obj::Dict(tree))?;
    root.insert(b"ParentTreeNextKey", Obj::Int(key.saturating_add(1)));
    up.set(sn, sg, &Obj::Dict(root))?;
    let (pa, pg) = parent;
    let mut s = made(&format!("<</Type/StructElem/S/Form/P {pa} {pg} R/Pg {page} {page_gen} R/K<</Type/OBJR/Obj {widget} 0 R/Pg {page} {page_gen} R>>>>"))?;
    if let Obj::Dict(d) = &mut s {
        d.insert(b"Alt", Obj::Str(text_bytes(alt)));
    }
    up.set(elem, 0, &s)?;
    Ok(Some(key))
}

/// A stream with its data compressed, unless it is short.
fn packed(dict: &str, data: &[u8]) -> Result<Obj, Error> {
    use std::io::Write as _;
    let Obj::Dict(mut dict) = made(dict)? else { return Err(Error::Damaged("the signature".into())) };
    let raw = if data.len() < 64 {
        data.to_vec()
    } else {
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        let r = z.write_all(data).and_then(|()| z.finish()).map_err(|_| Error::TooLarge)?;
        dict.insert(b"Filter", Obj::Name(b"FlateDecode".to_vec()));
        r
    };
    dict.insert(b"Length", Obj::Int(raw.len() as i64));
    Ok(Obj::Stream(Rc::new(Stream { dict, raw })))
}

/// The appearance of the box, with its picture, and its rectangle in the space of the page.
fn drawn(up: &mut Update, ap: u32, bbox: [f64; 4], rotate: i64, look: &Look) -> Result<[f64; 4], Error> {
    let [x0, y0, x1, y1] = bbox;
    let (pw, ph) = if rotate % 180 == 0 { (x1 - x0, y1 - y0) } else { (y1 - y0, x1 - x0) };
    let [l, t, r, b] = look.place;
    if !look.place.iter().all(|v| (0. ..=1.).contains(v)) || (r - l) * pw < LEAST_SIDE || (b - t) * ph < LEAST_SIDE {
        return Err(Error::Unsupported("the box of the signature is too small, or out of the page".into()));
    }
    // Two decimals, so that all the numbers say the same.
    let round = |v: f64| (v * 100.).round() / 100.;
    let (l, t, r, b) = (l * pw, t * ph, r * pw, b * ph);
    let (w, h) = (round(r - l), round(b - t));
    let at = match rotate {
        90 => [x0 + t, y0 + l, x0 + b, y0 + r],
        180 => [x1 - r, y0 + t, x1 - l, y0 + b],
        270 => [x1 - b, y1 - r, x1 - t, y1 - l],
        _ => [x0 + l, y1 - b, x0 + r, y1 - t],
    }
    .map(round);
    appearance(up, ap, (w, h), rotate, look)?;
    Ok(at)
}

/// The same for a box whose sides, as it is seen, are known.
fn appearance(up: &mut Update, ap: u32, (w, h): (f64, f64), rotate: i64, look: &Look) -> Result<(), Error> {
    // Upright as the page is seen.
    let matrix = match rotate {
        90 => format!("0 1 -1 0 {h} 0"),
        180 => format!("-1 0 0 -1 {w} {h}"),
        270 => format!("0 -1 1 0 0 {w}"),
        _ => "1 0 0 1 0 0".into(),
    };
    let d = (look.draw)(w, h).ok_or_else(|| Error::Unsupported("the box of the signature cannot be drawn".into()))?;
    let mut resources = String::new();
    if let Some(p) = &d.picture {
        let n = p.width as usize * p.height as usize;
        if n == 0 || p.rgb.len() != 3 * n || p.alpha.as_ref().is_some_and(|a| a.len() != n) {
            return Err(Error::Damaged("the picture of the signature".into()));
        }
        let head = format!("/Type/XObject/Subtype/Image/Width {}/Height {}/BitsPerComponent 8", p.width, p.height);
        let mask = match &p.alpha {
            Some(a) => format!("/SMask {} 0 R", up.add_sealed(&packed(&format!("<<{head}/ColorSpace/DeviceGray>>"), a)?)?),
            None => String::new(),
        };
        let im = up.add_sealed(&packed(&format!("<<{head}/ColorSpace/DeviceRGB{mask}>>"), &p.rgb)?)?;
        resources = format!("/XObject<</Im0 {im} 0 R>>");
    }
    up.set(ap, 0, &packed(&format!("<</Type/XObject/Subtype/Form/BBox[0 0 {w} {h}]/Matrix[{matrix}]/Resources<<{resources}>>>>"), d.content.as_bytes())?)
}

/// Signs a field that was waiting for it: it gets its value and what is seen in its box, and
/// nothing else of it changes. Whether something is seen.
fn fill(f: &File, up: &mut Update, t: &Target, (sig, ap): (u32, u32), look: Option<&Look>) -> Result<bool, Error> {
    let generation = |n: u32| f.offset(n).and_then(|o| generation(f.data(), o)).and_then(|g| u16::try_from(g).ok()).unwrap_or(0);
    let look = look.filter(|_| t.said.place.is_some());
    let mut d = dict_of(f, t.widget)?;
    match look {
        Some(l) => {
            let round = |v: f64| (v * 100.).round() / 100.;
            let (a, b) = (round(t.rect[2] - t.rect[0]), round(t.rect[3] - t.rect[1]));
            appearance(up, ap, if t.rotate % 180 == 0 { (a, b) } else { (b, a) }, t.rotate, l)?;
            d.insert(b"AP", made(&format!("<</N {ap} 0 R>>"))?);
        }
        // Nothing else has been added yet.
        None => up.next = ap,
    }
    let v = Obj::Ref(sig, 0);
    if t.widget == t.said.object {
        d.insert(b"V", v);
    } else {
        let mut field = dict_of(f, t.said.object)?;
        field.insert(b"V", v);
        up.set(t.said.object, generation(t.said.object), &Obj::Dict(field))?;
    }
    up.set(t.widget, generation(t.widget), &Obj::Dict(d))?;
    Ok(look.is_some())
}

/// The PDF in `b` with an incremental update that adds a signature field signed by a signature
/// that is still to be made: hash `Prepared::ranges` and give the result to `Prepared::finish`.
/// The field is a box on a page if it has a `look`, or one the form had (`New::field`). What is added to an encrypted file is
/// encrypted as the rest: nothing of it is written in the clear.
pub fn prepare(b: &[u8], password: Option<&str>, n: &New, look: Option<&Look>) -> Result<Prepared, Error> {
    if !b.starts_with(b"%PDF-") {
        return Err(Error::Unsupported("hay datos antes del principio del PDF".into()));
    }
    let doc = Document::open(b.to_vec(), password)?;
    let f = &doc.file;
    if !f.may_sign() {
        return Err(Error::Unsupported(FORBIDDEN.into()));
    }
    let mut up = Update::new(b, f)?;
    let (size, (rn, rg)) = (up.next, up.root);
    // A field that is there needs no other.
    let (widget, sig, ap) = if n.field.is_some() { (size, size, size + 1) } else { (size, size + 1, size + 2) };
    up.next = ap + 1;
    let mut cat = dict_of(f, rn)?;
    // The form: its own object, inside the catalog, or new.
    let mut form_ref = None;
    let mut form = match cat.get(b"AcroForm").cloned() {
        Some(Obj::Ref(an, ag)) => {
            form_ref = Some((an, ag));
            dict_of(f, an)?
        }
        Some(Obj::Dict(d)) => d,
        _ => Dict::default(),
    };
    let signed = fields(b, password)?.fields;
    let target = match n.field {
        Some(k) => Some(empty_fields::targets(&doc, Some(k)).pop().ok_or_else(|| Error::Unsupported(empty_fields::GONE.into()))?),
        None => None,
    };
    let mut kind = n.sub_filter.clone();
    let mut reference = None;
    let seen_box;
    if let Some(t) = &target {
        kind = t.kind(n)?;
        if empty_fields::locked_by(f, &signed, &t.said.name) {
            return Err(Error::Unsupported(LOCKED.into()));
        }
        reference = t.reference((rn, rg), f)?;
        seen_box = fill(f, &mut up, t, (sig, ap), look)?;
        let flags = form.get(b"SigFlags").and_then(Obj::as_i64).unwrap_or(0);
        if flags & 3 != 3 {
            form.insert(b"SigFlags", Obj::Int(flags | 3));
            match form_ref {
                Some((an, ag)) => up.set(an, ag, &Obj::Dict(form))?,
                None => {
                    cat.insert(b"AcroForm", Obj::Dict(form));
                    up.set(rn, rg, &Obj::Dict(cat))?;
                }
            }
        }
    } else {
        seen_box = look.is_some();
        let taken: HashSet<String> = match form.get(b"Fields").map(|x| f.resolve(x).clone()) {
            Some(Obj::Array(a)) => a.iter().take(MAX_VISITS).filter_map(|x| f.resolve(x).as_dict().and_then(|d| d.get(b"T")).map(|t| text(f.resolve(t).as_str().unwrap_or_default()))).collect(),
            _ => HashSet::new(),
        };
        let field_name = (1..).map(|i| format!("Signature{i}")).find(|s| !taken.contains(s)).unwrap_or_default();
        append(f, &mut up, &mut form, b"Fields", Obj::Ref(widget, 0))?;
        let flags = form.get(b"SigFlags").and_then(Obj::as_i64).unwrap_or(0);
        form.insert(b"SigFlags", Obj::Int(flags | 3));
        match form_ref {
            Some((an, ag)) => up.set(an, ag, &Obj::Dict(form))?,
            None => cat.insert(b"AcroForm", Obj::Dict(form)),
        }
        let place = look.map_or(0, |l| l.page);
        let on = doc.pages.get(place).ok_or_else(|| Error::Unsupported("the page of the signature is not there".into()))?;
        let (pn, pg) = on.at.ok_or_else(|| Error::Damaged("no tiene páginas".into()))?;
        let mut page = dict_of(f, pn)?;
        append(f, &mut up, &mut page, b"Annots", Obj::Ref(widget, 0))?;
        let alt = match n.signer.as_deref().filter(|_| look.is_some()) {
            Some(who) => format!("Digital signature: {who}"),
            None => "Digital signature".into(),
        };
        // The structure is something earlier signatures cover: only the first widget goes in it.
        let elem = (signed.is_empty() && cat.get(b"StructTreeRoot").is_some()).then(|| {
            up.next += 1;
            up.next - 1
        });
        let key = match elem {
            Some(e) => tag(f, &mut up, &cat, widget, (pn, pg), e, &alt)?,
            None => None,
        };
        if key.is_some() {
            page.insert(b"Tabs", Obj::Name(b"S".to_vec()));
        } else if let Some(e) = elem {
            // Not used after all: a free number would be a hole, so it is an empty object.
            up.set(e, 0, &Obj::Null)?;
        }
        up.set(pn, pg, &Obj::Dict(page))?;
        up.set(rn, rg, &Obj::Dict(cat))?;
        let rect = match look {
            Some(l) => drawn(&mut up, ap, on.bbox, on.rotate, l)?,
            None => {
                up.set(ap, 0, &packed("<</Type/XObject/Subtype/Form/BBox[0 0 0 0]>>", b"")?)?;
                [0.; 4]
            }
        };
        let Obj::Dict(mut w) = made(&format!("<</Type/Annot/Subtype/Widget/FT/Sig/V {sig} 0 R/F 132/P {pn} {pg} R/AP<</N {ap} 0 R>>>>"))? else { return Err(Error::Damaged("the signature".into())) };
        w.insert(b"T", Obj::Str(text_bytes(&field_name)));
        w.insert(b"TU", Obj::Str(text_bytes(&alt)));
        w.insert(b"Rect", Obj::Array(rect.iter().map(|v| if v.fract() == 0. { Obj::Int(*v as i64) } else { Obj::Real(*v) }).collect()));
        if let Some(k) = key {
            w.insert(b"StructParent", Obj::Int(k));
        }
        up.set(widget, 0, &Obj::Dict(w))?;
    }
    // The signature dictionary: written by hand, so that the place of the signature is known.
    // Its strings are encrypted as any other, but for the signature itself.
    let string = |s: &str| -> Result<Vec<u8>, Error> {
        if !f.encrypted() {
            return Ok(text_string(s));
        }
        let mut v = vec![];
        crate::write::write(&f.seal(&Obj::Str(text_bytes(s)), sig, 0)?, &mut v)?;
        Ok(v)
    };
    let mut s = b"<</Type/Sig/Filter/Adobe.PPKLite/SubFilter".to_vec();
    name(kind.as_bytes(), &mut s);
    s.extend_from_slice(b"/M");
    s.extend_from_slice(&string(&n.time)?);
    if let Some(x) = n.signer.as_deref().filter(|x| !x.trim().is_empty()) {
        s.extend_from_slice(b"/Name");
        s.extend_from_slice(&string(x)?);
    }
    if let Some(x) = n.reason.as_deref().filter(|x| !x.trim().is_empty()) {
        s.extend_from_slice(b"/Reason");
        s.extend_from_slice(&string(x)?);
    }
    if let Some(r) = reference {
        s.extend_from_slice(b"/Reference");
        crate::write::write(&if f.encrypted() { f.seal(&r, sig, 0)? } else { r }, &mut s)?;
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
    up.set_written(sig, 0, s);
    let (mut out, offsets) = up.finish(&n.time)?;
    // Past `N 0 obj` and its line end.
    let sig_at = offsets.get(&sig).map_or(0, |o| o.0) + format!("{sig} 0 obj\n").len();
    let (range_pos, hex_pos) = (sig_at + range_at, sig_at + hex_at);
    let hex = (hex_pos, hex_pos + 2 + 2 * n.reserve.max(64));
    let numbers = format!("{} {} {}", hex.0, hex.1, out.len() - hex.1);
    if numbers.len() > WIDTH {
        return Err(Error::TooLarge);
    }
    out[range_pos..range_pos + numbers.len()].copy_from_slice(numbers.as_bytes());
    // Earlier signatures must see this update as one more signature, and nothing else: a
    // document whose form is also something the pages draw, for one, cannot be signed so.
    let expected = if seen_box { After::Boxes(vec![sig]) } else { After::Signatures };
    let seen = |a: After| match a {
        // Once from the page and again from the form.
        After::Boxes(mut v) => {
            v.dedup();
            After::Boxes(v)
        }
        a => a,
    };
    if signed.iter().any(|f| f.locks) {
        return Err(Error::Unsupported(LOCKED.into()));
    }
    if !signed.is_empty() {
        match seen(after(&out, password, b.len())) {
            a if a == expected => {}
            After::Changed(w) if w == COVERED => return Err(Error::Unsupported(TOO_MUCH.into())),
            _ => return Err(Error::Unsupported(LOCKED.into())),
        }
    }
    // Each earlier signature sees all the boxes added after it: together they may be too much.
    if seen_box && signed.len() > 1 {
        let mut ends: Vec<usize> = signed.iter().filter_map(|f| usize::try_from(f.byte_range.get(2)?.checked_add(*f.byte_range.get(3)?)?).ok()).filter(|e| *e < b.len()).collect();
        ends.light_sort();
        let (was, is) = (Revisions::new(b, password), Revisions::new(&out, password));
        for end in ends {
            match (was.after(end), is.after(end)) {
                // It did not hold before either.
                (After::Changed(_), _) => {}
                (_, After::Changed(w)) => return Err(Error::Unsupported(if w == COVERED { TOO_MUCH } else { LOCKED }.into())),
                _ => {}
            }
        }
    }
    Ok(Prepared { bytes: out, hex })
}

#[cfg(test)]
#[path = "signed_tests.rs"]
mod tests;
