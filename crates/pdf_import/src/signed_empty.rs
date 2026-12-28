//! The signature fields a form leaves to be signed: where they are, what whoever made the form
//! asks of the signature (`/Lock` and `/SV`, ISO 32000-2, 12.7.5.5), and whether that can be done.
use super::*;

/// Fields kept, at most, and annotations looked at to find where they are.
pub const MAX_EMPTY: usize = 200;
const MAX_ANNOTS: usize = 1 << 18;
/// The longest side of a box, in points: the largest page there is.
const MOST_SIDE: f64 = 14_400.;
/// Names and values read of what a field asks for.
const MAX_LIST: usize = 256;

pub const READ_ONLY: &str = "el campo de firma es de solo lectura";
pub const SEVERAL: &str = "el campo de firma tiene varios recuadros, y RustyOffice no sabe firmarlo";
pub const CERTIFIES: &str = "el campo de firma exige certificar el documento, y RustyOffice no sabe hacerlo";
pub const TIMESTAMP: &str = "el campo de firma exige un sello de tiempo, y RustyOffice no sabe ponerlo";
pub const OTHER_KIND: &str = "el campo de firma exige un tipo de firma que RustyOffice no sabe hacer";
pub const OTHER_CERTIFICATE: &str = "el campo de firma solo admite ciertos certificados, y no se puede asegurar que este sea uno de ellos";
pub const OTHER_REASON: &str = "el campo de firma exige otro motivo";
pub const GONE: &str = "ese campo de firma ya no está o ya está firmado";

/// A signature field without a signature.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Empty {
    /// The number of the field: names may be repeated.
    pub object: u32,
    /// Full name.
    pub name: String,
    /// The page its box is on, from zero.
    pub page: Option<usize>,
    /// The box in the page as it is seen, as in `Look`; `None` if nothing would be seen of it.
    pub place: Option<[f64; 4]>,
    /// If not empty, the reason to sign has to be one of these.
    pub reasons: Vec<String>,
    /// Why it cannot be signed.
    pub problem: Option<&'static str>,
}

/// What is needed to sign it.
pub(super) struct Target {
    pub said: Empty,
    /// The widget, which is the field itself or its only child.
    pub widget: u32,
    pub rect: [f64; 4],
    pub rotate: i64,
    lock: Option<Dict>,
    asks: Asks,
}

/// What the seed value of a field requires that depends on the signature.
#[derive(Default)]
struct Asks {
    /// Required or not: one of them is preferred.
    kinds: Vec<Vec<u8>>,
    kind: bool,
    hashes: Option<Vec<String>>,
    subjects: Option<Vec<Vec<u8>>>,
}

fn flags(f: &File, d: &Dict) -> i64 {
    d.get(b"Ff").and_then(|x| f.resolve(x).as_i64()).unwrap_or(0)
}
fn list(f: &File, d: &Dict, k: &[u8]) -> Vec<Obj> {
    let Some(x) = d.get(k).map(|x| f.resolve(x)) else { return vec![] };
    match x.as_array() {
        Some(a) => a.iter().take(MAX_LIST).map(|x| f.resolve(x).clone()).collect(),
        None => vec![x.clone()],
    }
}
fn word(o: &Obj) -> Option<&[u8]> {
    o.as_name().or(o.as_str())
}

/// Reads `/SV`. What it requires and cannot be read is refused, as it cannot be met.
fn asked(f: &File, d: &Dict, e: &mut Empty) -> Asks {
    let mut a = Asks::default();
    let Some(sv) = d.get(b"SV").map(|x| f.resolve(x)) else { return a };
    let Some(sv) = sv.as_dict() else {
        if *sv != Obj::Null {
            e.problem.get_or_insert(OTHER_KIND);
        }
        return a;
    };
    // What is there: a null is the same as nothing.
    let there = |d: &Dict, k: &[u8]| d.get(k).map(|x| f.resolve(x).clone()).filter(|x| *x != Obj::Null);
    let strange = |d: &Dict| there(d, b"Ff").is_some_and(|x| x.as_i64().is_none());
    // A list with something in it, and nothing that is read.
    let unread = |k: &[u8], read: fn(&Obj) -> bool| there(sv, k).is_some() && Some(list(f, sv, k)).is_some_and(|v| !v.is_empty() && !v.iter().any(read));
    let words = |x: &Obj| word(x).is_some();
    let ff = flags(f, sv);
    let must = |bit: i64| ff >> (bit - 1) & 1 == 1;
    let name = |k: &[u8]| sv.get(k).and_then(|x| word(&f.resolve(x)).map(<[u8]>::to_vec));
    let mut no = |why: &'static str| _ = e.problem.get_or_insert(why);
    if strange(sv) || must(1) && there(sv, b"Filter").is_some() && name(b"Filter").is_none_or(|n| n != b"Adobe.PPKLite") {
        no(OTHER_KIND);
    }
    a.kinds = list(f, sv, b"SubFilter").iter().filter_map(|x| word(x).map(<[u8]>::to_vec)).collect();
    a.kind = must(2) && !a.kinds.is_empty();
    if must(2) && unread(b"SubFilter", words) || must(7) && unread(b"DigestMethod", words) {
        no(OTHER_KIND);
    }
    // The version of what is asked for: one that is not known asks for something not known.
    if must(3) && there(sv, b"V").is_some_and(|x| x.as_f64().is_none_or(|v| v > 3.)) {
        no(OTHER_KIND);
    }
    // A legal attestation, the revocation data, the lock of the document and how the box looks.
    let is = |k: &[u8]| match there(sv, k) {
        Some(Obj::Bool(b)) => b,
        Some(Obj::Name(n)) => n != b"false",
        x => x.is_some(),
    };
    if must(5) && sv.get(b"LegalAttestation").is_some() || must(6) && is(b"AddRevInfo") || must(8) && is(b"LockDocument") || must(9) && sv.get(b"AppearanceFilter").is_some() {
        no(OTHER_KIND);
    }
    if must(7) {
        let v: Vec<String> = list(f, sv, b"DigestMethod").iter().filter_map(|x| word(x).map(|w| text(w).replace('-', "").to_ascii_uppercase())).collect();
        a.hashes = Some(v).filter(|v| !v.is_empty());
    }
    match there(sv, b"MDP") {
        Some(Obj::Dict(m)) if there(&m, b"P").is_none_or(|p| p.as_i64() == Some(0)) => {}
        Some(_) => no(CERTIFIES),
        None => {}
    }
    match there(sv, b"TimeStamp") {
        Some(Obj::Dict(t)) if !strange(&t) && flags(f, &t) & 1 == 0 => {}
        Some(_) => no(TIMESTAMP),
        None => {}
    }
    let cert = there(sv, b"Cert");
    if cert.as_ref().is_some_and(|c| !matches!(c, Obj::Dict(_))) {
        no(OTHER_CERTIFICATE);
    }
    if let Some(Obj::Dict(c)) = cert {
        let ff = flags(f, &c);
        if ff & !1 != 0 || strange(&c) {
            no(OTHER_CERTIFICATE);
        }
        if ff & 1 != 0 {
            a.subjects = Some(list(f, &c, b"Subject").iter().filter_map(|x| x.as_str().map(<[u8]>::to_vec)).collect());
        }
    }
    if must(4) {
        if unread(b"Reasons", |x| x.as_str().is_some()) {
            no(OTHER_REASON);
        }
        let said = list(f, sv, b"Reasons");
        e.reasons = said.iter().filter_map(|x| x.as_str().map(text)).filter(|s| !s.trim().is_empty()).collect();
    }
    a
}

/// `/Reasons` may say, with only a dot, that there is to be no reason.
fn no_reason(v: &[String]) -> bool {
    matches!(v, [one] if one == ".")
}

/// The fields of a form that are still to be signed, in its order.
pub fn empty(b: &[u8], password: Option<&str>) -> Result<Vec<Empty>, Error> {
    let doc = Document::open(b.to_vec(), password)?;
    Ok(targets(&doc, None).into_iter().map(|t| t.said).collect())
}

/// The same with what it takes to sign them, or only the one asked for.
pub(super) fn targets(doc: &Document, only: Option<u32>) -> Vec<Target> {
    let f = &doc.file;
    let cat = f.catalog();
    let Some(form) = cat.get(b"AcroForm").map(|a| f.resolve(a)) else { return vec![] };
    let Some(fields) = form.as_dict().and_then(|d| d.get(b"Fields")) else { return vec![] };
    // (field, inherited to be a signature, name of the parent, depth)
    type Node = (u32, bool, Rc<str>, usize);
    let (mut seen, mut lists): (HashSet<u32>, HashSet<u32>) = Default::default();
    let mut stack: Vec<Node> = vec![];
    let mut out: Vec<Target> = vec![];
    let refs = |lists: &mut HashSet<u32>, x: &Obj, room: usize| -> Vec<u32> {
        if ref_num(Some(x)).is_some_and(|n| !lists.insert(n)) {
            return vec![];
        }
        let a = f.resolve(x);
        a.as_array().unwrap_or_default().iter().take(room).filter_map(|x| ref_num(Some(x))).collect()
    };
    stack.extend(refs(&mut lists, fields, MAX_VISITS).into_iter().rev().map(|n| (n, false, "".into(), 0)));
    let mut visits = 0;
    while let Some((n, sig, parent, depth)) = stack.pop() {
        visits += 1;
        if visits > MAX_VISITS || out.len() >= MAX_EMPTY {
            break;
        }
        if !seen.insert(n) {
            continue;
        }
        let Some(o) = f.get(n) else { continue };
        let Some(d) = plain_dict(&o) else { continue };
        let sig = d.get(b"FT").map_or(sig, |x| f.resolve(x).as_name() == Some(b"Sig"));
        // What is under one that is signed is signed too.
        if d.get(b"V").is_some_and(|v| *f.resolve(v) != Obj::Null) {
            continue;
        }
        let part = d.get(b"T").and_then(|x| f.resolve(x).as_str().map(text)).unwrap_or_default();
        let name: Rc<str> = match (parent.is_empty(), part.is_empty()) {
            (true, _) => part.into(),
            (false, true) => parent,
            (false, false) if parent.len() > 4096 => parent,
            (false, false) => format!("{parent}.{part}").into(),
        };
        let mut e = Empty { object: n, name: name.to_string(), ..Default::default() };
        let mut widget = n;
        if let Some(k) = d.get(b"Kids") {
            let kids = refs(&mut lists, k, MAX_VISITS.saturating_sub(stack.len()));
            // Those without a name of their own are not fields, but the boxes of this one.
            let boxes = |k: &&u32| f.get(**k).is_some_and(|o| plain_dict(&o).is_some_and(|d| d.get(b"T").is_none() && d.get(b"Kids").is_none()));
            if !sig || kids.first().is_none_or(|k| !boxes(&k)) {
                if depth < MAX_DEPTH {
                    stack.extend(kids.into_iter().rev().map(|k| (k, sig, name.clone(), depth + 1)));
                }
                continue;
            }
            widget = kids[0];
            if kids.len() > 1 {
                e.problem = Some(SEVERAL);
            }
            if f.get(widget).is_some_and(|o| plain_dict(&o).is_some_and(|d| d.get(b"V").is_some())) {
                continue;
            }
            seen.extend(&kids);
        }
        if !sig || only.is_some_and(|k| k != n) {
            continue;
        }
        if flags(f, d) & 1 != 0 {
            e.problem.get_or_insert(READ_ONLY);
        }
        let asks = asked(f, d, &mut e);
        let lock = d.get(b"Lock").and_then(|x| f.resolve(x).as_dict().cloned());
        out.push(Target { said: e, widget, rect: [0.; 4], rotate: 0, lock, asks });
    }
    place(doc, &mut out);
    out
}

/// Finds the page of each box: the one that has it, whatever the box says.
fn place(doc: &Document, v: &mut [Target]) {
    let f = &doc.file;
    let mut left: HashMap<u32, usize> = v.iter().enumerate().map(|(i, t)| (t.widget, i)).collect();
    let mut looked = 0;
    let mut lists = HashSet::new();
    for (i, page) in doc.pages.iter().enumerate() {
        if left.is_empty() || looked > MAX_ANNOTS {
            return;
        }
        looked += 1;
        let Some((n, _)) = page.at else { continue };
        let o = f.get(n);
        let Some(a) = o.as_deref().and_then(plain_dict).and_then(|d| d.get(b"Annots")) else { continue };
        if ref_num(Some(a)).is_some_and(|n| !lists.insert(n)) {
            continue;
        }
        let a = f.resolve(a);
        for k in a.as_array().unwrap_or_default().iter().take(MAX_ANNOTS).filter_map(|x| ref_num(Some(x))) {
            looked += 1;
            let Some(t) = left.remove(&k).and_then(|i| v.get_mut(i)) else { continue };
            t.said.page = Some(i);
            let o = f.get(k);
            let Some(d) = o.as_deref().and_then(plain_dict) else { continue };
            // Hidden, not on the screen, or only for a program that knows what it is.
            let flags = d.get(b"F").and_then(|x| f.resolve(x).as_i64()).unwrap_or(0);
            let Some(r) = rect(f, d.get(b"Rect")).filter(|_| flags & (1 | 2 | 32) == 0) else { continue };
            (t.rect, t.rotate) = (r, page.rotate);
            t.said.place = seen_at(r, page.bbox, page.rotate);
        }
    }
}

/// Where a rectangle is in the page as it is seen, if it is one something can be read in.
fn seen_at(r: [f64; 4], [x0, y0, x1, y1]: [f64; 4], rotate: i64) -> Option<[f64; 4]> {
    let fits = |a: f64, b: f64| (LEAST_SIDE..=MOST_SIDE).contains(&(b - a));
    if !fits(r[0], r[2]) || !fits(r[1], r[3]) {
        return None;
    }
    let [a, b, c, d] = [r[0].max(x0), r[1].max(y0), r[2].min(x1), r[3].min(y1)];
    if c - a < LEAST_SIDE || d - b < LEAST_SIDE {
        return None;
    }
    let (w, h) = (x1 - x0, y1 - y0);
    let p = match rotate {
        90 => [(b - y0) / h, (a - x0) / w, (d - y0) / h, (c - x0) / w],
        180 => [(x1 - c) / w, (b - y0) / h, (x1 - a) / w, (d - y0) / h],
        270 => [(y1 - d) / h, (x1 - c) / w, (y1 - b) / h, (x1 - a) / w],
        _ => [(a - x0) / w, (y1 - d) / h, (c - x0) / w, (y1 - b) / h],
    };
    Some(p.map(|v| v.clamp(0., 1.)))
}

/// Whether `name` is one of those a lock names: a field is locked with all that is under it.
/// So it is taken to be if there are more names, or longer, than are read.
fn locked(f: &File, l: &Dict, name: &str) -> bool {
    let v = l.get(b"Fields").map(|x| f.resolve(x));
    let v = v.as_ref().and_then(|x| x.as_array()).unwrap_or_default();
    let cut = name.len() > MAX_TEXT || v.len() > MAX_VISITS || v.iter().any(|x| f.resolve(x).as_str().is_some_and(|s| s.len() > MAX_TEXT));
    let named = || v.iter().filter_map(|x| f.resolve(x).as_str().map(text)).any(|x| name.strip_prefix(x.as_str()).is_some_and(|r| r.is_empty() || r.starts_with('.')));
    match l.get(b"Action").and_then(|a| f.resolve(a).as_name().map(<[u8]>::to_vec)).as_deref() {
        Some(b"All") => true,
        Some(b"Include") => cut || named(),
        Some(b"Exclude") => cut || !named(),
        _ => false,
    }
}

/// Whether a signature that is there locks the field `name` (`FieldMDP`).
pub(super) fn locked_by(f: &File, signed: &[Field], name: &str) -> bool {
    // As many as are read: there may be more. One written inside its field, or that cannot be read, may lock it too.
    signed.len() >= MAX_FIELDS || signed.iter().any(|s| {
        let o = s.object.and_then(|n| f.get(n));
        let Some(d) = o.as_ref().and_then(|o| plain_dict(o)) else { return true };
        let many = d.get(b"Reference").is_some_and(|x| f.resolve(x).as_array().is_some_and(|a| a.len() > MAX_LIST));
        many || list(f, d, b"Reference").iter().filter_map(Obj::as_dict).any(|r| {
            let says = r.get(b"TransformMethod").is_some_and(|m| f.resolve(m).as_name() == Some(b"FieldMDP"));
            says && r.get(b"TransformParams").is_some_and(|p| f.resolve(p).as_dict().is_some_and(|p| locked(f, p, name)))
        })
    })
}

impl Target {
    /// Whether what is about to be signed is what the field asks for; how it has to be signed.
    pub fn kind(&self, n: &New) -> Result<String, Error> {
        let no = |s: &str| Err(Error::Unsupported(s.into()));
        if let Some(p) = self.said.problem {
            return no(p);
        }
        let a = &self.asks;
        if a.hashes.as_ref().is_some_and(|v| !v.iter().any(|h| *h == n.hash)) {
            return no(OTHER_KIND);
        }
        if a.subjects.as_ref().is_some_and(|v| !v.contains(&n.certificate)) {
            return no(OTHER_CERTIFICATE);
        }
        if !self.said.allows(n.reason.as_deref().unwrap_or_default()) {
            return no(OTHER_REASON);
        }
        // The same signature is good for both.
        let has = |k: &[u8]| a.kinds.iter().any(|x| x == k);
        match n.sub_filter.as_str() {
            k if a.kinds.is_empty() || has(k.as_bytes()) => Ok(k.into()),
            _ if has(b"adbe.pkcs7.detached") => Ok("adbe.pkcs7.detached".into()),
            _ if a.kind => no(OTHER_KIND),
            k => Ok(k.into()),
        }
    }
    /// What the signature says to lock the fields the form wants locked, for its `/Reference`.
    pub fn reference(&self, root: (u32, u16), f: &File) -> Result<Option<Obj>, Error> {
        let Some(l) = &self.lock else { return Ok(None) };
        let action = l.get(b"Action").and_then(|a| f.resolve(a).as_name().map(<[u8]>::to_vec)).unwrap_or_default();
        let mut p = Dict::default();
        p.insert(b"Type", Obj::Name(b"TransformParams".to_vec()));
        p.insert(b"V", Obj::Name(b"1.2".to_vec()));
        p.insert(b"Action", Obj::Name(action.clone()));
        match action.as_slice() {
            b"All" => {}
            b"Include" | b"Exclude" => {
                let v = l.get(b"Fields").map(|x| f.resolve(x).clone());
                let Some(Obj::Array(v)) = v.filter(|v| v.as_array().is_some_and(|v| v.len() <= MAX_VISITS)) else { return Err(Error::Unsupported(OTHER_KIND.into())) };
                p.insert(b"Fields", Obj::Array(v.iter().map(|x| f.resolve(x).clone()).filter(|x| x.as_str().is_some()).collect()));
            }
            _ => return Err(Error::Unsupported(OTHER_KIND.into())),
        }
        if let Some(x) = l.get(b"P").and_then(|x| f.resolve(x).as_i64()) {
            p.insert(b"P", Obj::Int(x));
        }
        let mut r = Dict::default();
        r.insert(b"Type", Obj::Name(b"SigRef".to_vec()));
        r.insert(b"TransformMethod", Obj::Name(b"FieldMDP".to_vec()));
        r.insert(b"Data", Obj::Ref(root.0, root.1));
        r.insert(b"TransformParams", Obj::Dict(p));
        Ok(Some(Obj::Array(vec![Obj::Dict(r)])))
    }
}

impl Empty {
    /// Whether it may be signed for that reason (none if it is empty).
    pub fn allows(&self, reason: &str) -> bool {
        let r = reason.trim();
        if no_reason(&self.reasons) {
            return r.is_empty();
        }
        self.reasons.is_empty() || self.reasons.iter().any(|x| x.trim() == r)
    }
    /// The reasons to choose from; `None` if it has to be none.
    pub fn choice(&self) -> Option<&[String]> {
        (!no_reason(&self.reasons)).then_some(&self.reasons)
    }
}

#[cfg(test)]
#[path = "signed_empty_tests.rs"]
mod tests;
