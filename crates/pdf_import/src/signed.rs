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

/// Equal but for these keys.
fn same_except(a: &Dict, b: &Dict, keys: &[&[u8]]) -> bool {
    let keep = |d: &Dict| -> Vec<(Vec<u8>, Obj)> {
        let mut v: Vec<(Vec<u8>, Obj)> = d.0.iter().filter(|(k, _)| !keys.contains(&k.as_slice())).cloned().collect();
        v.sort_by(|x, y| x.0.cmp(&y.0));
        v
    };
    keep(a) == keep(b)
}

/// What the old revision tells about its objects, to judge the changes to them.
struct Old {
    root: Option<u32>,
    info: Option<u32>,
    form: Option<u32>,
    dss: Option<u32>,
    parent_tree: Option<u32>,
    size: u32,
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

/// A new object, not in the signed revision.
fn judge_new(f: &File, o: &Obj) -> After {
    let Some(d) = o.as_dict() else { return After::Nothing };
    let annotation = name_of(d, b"Type") == Some(b"Annot") || (d.get(b"Subtype").is_some() && d.get(b"Rect").is_some());
    let field = d.get(b"FT").is_some() || d.get(b"Parent").is_some() && annotation;
    match name_of(d, b"Type") {
        Some(b"Sig" | b"DocTimeStamp") => return After::Signatures,
        Some(b"Page" | b"Pages" | b"Catalog") => return changed("a page or the document was replaced"),
        _ => {}
    }
    if annotation || field {
        return if signature_field(f, d) { After::Signatures } else { After::Other };
    }
    After::Nothing
}

/// Object `n`, `o` in the signed revision and `w` now.
fn judge(old: &Old, new: &File, n: u32, o: &Obj, w: &Obj) -> After {
    if o == w {
        return After::Nothing;
    }
    let (Some(od), Some(wd)) = (o.as_dict(), w.as_dict()) else {
        // An array only grown, by annotations or fields: what was added is judged.
        if let (Obj::Array(a), Obj::Array(b)) = (o, w) {
            if b.len() > a.len() && b[..a.len()] == a[..] {
                let mut r = After::Nothing;
                for x in &b[a.len()..] {
                    let x = new.resolve(x);
                    let j = match x.as_dict() {
                        Some(_) => judge_new(new, &x),
                        None => changed("an array got something that is not an annotation"),
                    };
                    let j = if j == After::Nothing { changed("an array got something that is not an annotation") } else { j };
                    r.join(j);
                }
                return r;
            }
        }
        return changed(format!("object {n} changed"));
    };
    let is_stream = |x: &Obj| matches!(x, Obj::Stream(_));
    match name_of(od, b"Type") {
        Some(b"XRef") => return After::Nothing,
        Some(b"ObjStm") => return changed("an object stream of the signed revision was replaced"),
        Some(b"Metadata") => return After::Other,
        Some(b"Sig" | b"DocTimeStamp") => return changed("a signature was replaced"),
        Some(b"DSS") => return After::Nothing,
        Some(b"StructTreeRoot" | b"StructElem") if !is_stream(w) => return After::Nothing,
        Some(b"Page") if !is_stream(w) => {
            return if name_of(wd, b"Type") == Some(b"Page") && same_except(od, wd, &[b"Annots", b"Tabs"]) { After::Nothing } else { changed("a page was changed") };
        }
        _ => {}
    }
    if Some(n) == old.root {
        if is_stream(w) {
            return changed("the catalog was replaced");
        }
        if same_except(od, wd, &[b"AcroForm", b"DSS"]) {
            return After::Nothing;
        }
        return if same_except(od, wd, &[b"AcroForm", b"DSS", b"Metadata"]) { After::Other } else { changed("the catalog was changed") };
    }
    if Some(n) == old.form {
        return if od.get(b"NeedAppearances") == wd.get(b"NeedAppearances") { After::Nothing } else { After::Other };
    }
    if Some(n) == old.info {
        return After::Other;
    }
    if Some(n) == old.dss || Some(n) == old.parent_tree {
        return After::Nothing;
    }
    // A signature field that had no signature yet, and is signed now.
    if od.get(b"V").is_none() && signature_field(new, od) && signature_field(new, wd) {
        return After::Signatures;
    }
    changed(format!("object {n} changed"))
}

/// What the file has after the revision that ends at `end` (where a signature's byte range
/// ends): updates that only add signatures or harmless things, or changes to what was signed.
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
    let Some(k) = new.chain.iter().position(|x| *x == last) else { return changed("what follows the signature is not an incremental update") };
    if new.trailer.get(b"Root") != old.trailer.get(b"Root") || new.trailer.get(b"Encrypt") != old.trailer.get(b"Encrypt") {
        return changed("the document catalog was replaced");
    }
    let later: Vec<usize> = new.chain[..k].to_vec();
    if later.is_empty() {
        // Bytes no cross-reference points to: readers do not see them, but they are there.
        return After::Other;
    }
    let mut numbers: Vec<u32> = vec![];
    for off in later {
        let Some(v) = new.section_numbers(off) else { return changed("an update cannot be read") };
        numbers.extend(v);
        if numbers.len() > MAX_COMPARED {
            return changed("too many changes to compare");
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    let cat = old.catalog();
    let st = cat.get(b"StructTreeRoot").map(|s| old.resolve(s).clone());
    let info = Old {
        root: ref_num(old.trailer.get(b"Root")),
        info: ref_num(old.trailer.get(b"Info")),
        form: ref_num(cat.get(b"AcroForm")),
        dss: ref_num(cat.get(b"DSS")),
        parent_tree: st.as_ref().and_then(|s| s.as_dict()).and_then(|s| ref_num(s.get(b"ParentTree"))),
        size: old.trailer.get(b"Size").and_then(Obj::as_i64).unwrap_or(0).clamp(0, u32::MAX as i64) as u32,
    };
    let mut r = After::Nothing;
    for n in numbers {
        let (o, w) = (old.get(n), new.get(n));
        let j = match (o, w) {
            (None, None) => After::Nothing,
            (None, Some(w)) if n < info.size && n > 0 => {
                // A number the signed revision had free: whatever pointed at it now finds something.
                let _ = w;
                changed(format!("object {n} was free and is used now"))
            }
            (None, Some(w)) => judge_new(&new, &w),
            (Some(o), None) => match o.as_dict().and_then(|d| name_of(d, b"Type")) {
                Some(b"XRef") => After::Nothing,
                _ => changed(format!("object {n} was removed")),
            },
            (Some(o), Some(w)) => judge(&info, &new, n, &o, &w),
        };
        r.join(j);
        if matches!(r, After::Changed(_)) {
            break;
        }
    }
    r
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
    Ok(Prepared { bytes: out, hex })
}

#[cfg(test)]
#[path = "signed_tests.rs"]
mod tests;
