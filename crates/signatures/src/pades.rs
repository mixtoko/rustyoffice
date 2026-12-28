//! Signatures of PDF files (PAdES, ISO 32000-2 12.8): checked as those of packages are, with
//! the same trust store and rules, and made as an incremental update with a CMS signature
//! (`ETSI.CAdES.detached`, SHA-256).
//!
//! What a signature covers is exactly the bytes of its `/ByteRange`, which must leave out only
//! the signature itself and end a revision of the file. Whatever was appended later is
//! compared with that revision (`pdf_import::signed::after`): other signatures and things
//! that leave the pages as they were are told apart from changes to what was signed.
use ooxml::light_sort::LightSort as _;
use crate::crypto::Hash;
use crate::dsig::{Checked, Problem, Reference};
use crate::pkcs12::Identity;
use crate::report::{Added, Report, Signature, Status};
use crate::trust::Store;
use crate::{cms, odf, Error};
pub use pdf_import::signed::{Drawing, Empty, Look, Picture};
use pdf_import::signed::{self, After, Field, Revisions};

/// Signatures of one file checked, at most.
pub const MAX_SIGNATURES: usize = 16;

/// Whether the bytes are a PDF: its header in the first kilobyte.
pub fn is_pdf(b: &[u8]) -> bool {
    b.starts_with(b"%PDF-") || !b.starts_with(b"PK") && pdf_import::is_pdf(b, true)
}

/// Whether a PDF may have signatures: a signature dictionary always has a `/ByteRange` in
/// plain text (it is filled in after the file is written). One pass over the bytes.
pub fn is_signed(b: &[u8]) -> bool {
    is_pdf(b) && has_mark(b)
}

/// What every signature dictionary has in plain text.
pub const MARK: &[u8] = b"/ByteRange";

/// Whether this piece of a PDF has the mark of a signature.
pub fn has_mark(piece: &[u8]) -> bool {
    memchr::memmem::find(piece, MARK).is_some()
}

/// `D:YYYYMMDDHHmmSSOHH'mm'`, every part after the year optional; UTC when there is no zone.
pub fn parse_date(s: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(s).ok()?;
    let s = s.strip_prefix("D:").unwrap_or(s);
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits < 4 || digits % 2 != 0 || digits > 14 {
        return None;
    }
    let n = |i: usize, d: i64| -> i64 { s.get(i..i + 2).filter(|_| i + 2 <= digits).and_then(|x| x.parse().ok()).unwrap_or(d) };
    let y: i64 = s[..4].parse().ok()?;
    let (mo, d, h, mi, se) = (n(4, 1), n(6, 1), n(8, 0), n(10, 0), n(12, 0));
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut t = crate::date::to_unix(y, mo, d, h, mi, se);
    let rest = &s[digits..];
    if let Some(sign @ ('+' | '-')) = rest.chars().next() {
        let z: Vec<i64> = rest[1..].split('\'').filter(|x| !x.is_empty()).take(2).filter_map(|x| x.parse().ok()).collect();
        let off = z.first().copied().unwrap_or(0).clamp(0, 23) * 3600 + z.get(1).copied().unwrap_or(0).clamp(0, 59) * 60;
        t -= if sign == '+' { off } else { -off };
    }
    Some(t)
}

/// `D:20261222103000+01'00'` for a time and the offset of local time.
pub fn date(now: i64, offset: i64) -> String {
    let (y, mo, d, h, mi, s) = crate::date::from_unix(now + offset);
    let (sign, o) = if offset < 0 { ('-', -offset) } else { ('+', offset) };
    format!("D:{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}{sign}{:02}'{:02}'", o / 3600, o % 3600 / 60)
}

/// The hash of the bytes a byte range covers.
fn covered(b: &[u8], h: Hash, a: usize, z: usize, end: usize) -> Vec<u8> {
    let mut x = h.hasher();
    x.update(&b[..a]);
    x.update(&b[z..end]);
    x.finish()
}

/// What one field's signature is worth. Into `boxes` go the later signatures drawn over a page,
/// which have to hold too.
fn check(b: &[u8], later: &Revisions, f: &Field, store: Option<&Store>, now: i64, boxes: &mut Vec<u32>) -> Signature {
    let mut c = Checked { time: f.time.as_deref().and_then(parse_date), ..Default::default() };
    c.description = match (&f.reason, &f.location) {
        (Some(r), Some(l)) if !l.trim().is_empty() => Some(format!("{r} ({l})")),
        (Some(r), _) => Some(r.clone()),
        (None, Some(l)) => Some(l.clone()),
        _ => None,
    };
    let reference = |p: Result<(), Problem>| (Reference { uri: "ByteRange".into(), kind: None, transforms: vec![], hash: Hash::Sha256, digest: vec![] }, p);
    let done = |c: Checked, f: &Field| {
        let mut s = Signature::from_checked(&c, vec![], store, now);
        if s.signer.trim().is_empty() {
            s.signer = f.signer.clone().unwrap_or_default();
        }
        s
    };
    if let Some(p) = &f.problem {
        c.problem = Some(p.clone());
        return done(c, f);
    }
    let sha1 = match f.sub_filter.as_slice() {
        b"adbe.pkcs7.detached" | b"ETSI.CAdES.detached" => false,
        b"adbe.pkcs7.sha1" => true,
        other => {
            c.value_ok = true;
            let what = if f.timestamp { "document timestamp".to_string() } else { format!("signature of type {}", String::from_utf8_lossy(&other[..other.len().min(40)])) };
            c.references.push(reference(Err(Problem::Unsupported(what))));
            return done(c, f);
        }
    };
    // [0 a z c]: from the start to the signature, and from after it to the end of a revision.
    let r = &f.byte_range;
    let valid_range = r.len() == 4 && r[0] == 0 && r.iter().all(|x| *x >= 0) && r[1] < r[2] && f.gap == Some((r[1] as usize, r[2] as usize)) && (r[2] as u64 + r[3] as u64) <= b.len() as u64;
    if !valid_range {
        c.problem = Some("the byte range does not leave out exactly the signature".into());
        return done(c, f);
    }
    let (a, z) = (r[1] as usize, r[2] as usize);
    let end = z + r[3] as usize;
    let sd = match cms::SignedData::parse(&f.contents) {
        Ok(s) => s,
        Err(Error::Unsupported(w)) => {
            c.value_ok = true;
            c.references.push(reference(Err(Problem::Unsupported(w))));
            return done(c, f);
        }
        Err(e) => {
            c.problem = Some(e.to_string());
            return done(c, f);
        }
    };
    c.certs = sd.certs.clone();
    // The digest the signature is over: of the bytes, or of the digest of the bytes inside it.
    let (digest, content_ok) = if sha1 {
        let inner = covered(b, Hash::Sha1, a, z, end);
        match &sd.content {
            Some(x) => (sd.hash.digest(x), *x == inner),
            None => {
                c.problem = Some("adbe.pkcs7.sha1 without the digest inside".into());
                return done(c, f);
            }
        }
    } else {
        if sd.content.is_some() {
            c.problem = Some("a detached signature with content inside".into());
            return done(c, f);
        }
        (covered(b, sd.hash, a, z, end), true)
    };
    let o = sd.check(&digest);
    c.signer = o.signer;
    c.value_ok = o.value_ok;
    c.weak = o.weak || sha1;
    c.problem = o.problem;
    if o.time.is_some() {
        c.time = o.time;
    }
    c.references.push(reference(match o.unsupported {
        Some(w) => Err(Problem::Unsupported(w)),
        None if o.digest_ok && content_ok => Ok(()),
        None => Err(Problem::Changed),
    }));
    let mut s = done(c, f);
    if s.status == Status::Valid {
        match later.after(end) {
            After::Nothing => {}
            _ if f.locks => {
                s.status = Status::Changed;
                s.detail = Some("the signature allows nothing to be added after it".into());
            }
            After::Signatures => s.added = Added::Signatures,
            After::Other => s.added = Added::Other,
            After::Boxes(v) => {
                s.added = Added::Boxes;
                *boxes = v;
            }
            After::Changed(why) => {
                s.status = Status::Changed;
                s.detail = Some(why);
            }
        }
    }
    s
}

/// Whether there is a signature dictionary in a PDF without signature fields: a `/ByteRange`
/// that leaves out exactly the hex string of a `/Contents`. The same words in the text of the
/// document, or a signed PDF attached to it, do not have their numbers in place.
fn lost(b: &[u8]) -> bool {
    memchr::memmem::find_iter(b, MARK).any(|i| {
        let digits = |s: &[u8]| std::str::from_utf8(s).ok().and_then(|s| s.parse::<usize>().ok());
        // Room for four numbers and more spaces than are left for them.
        let rest = &b[i + MARK.len()..b.len().min(i + MARK.len() + 256)];
        let Some(list) = rest.trim_ascii_start().strip_prefix(b"[") else { return false };
        let Some(n) = list.iter().position(|c| *c == b']') else { return false };
        let v: Vec<Option<usize>> = list[..n].split(u8::is_ascii_whitespace).filter(|x| !x.is_empty()).map(digits).collect();
        let [Some(0), Some(a), Some(z), Some(rest)] = v[..] else { return false };
        // The numbers count from the start of the file or, with something before it, from its header.
        let header = b[..b.len().min(1024)].windows(5).position(|w| w == b"%PDF-").unwrap_or(0);
        [0, header].iter().any(|h| {
            let Some(hex) = b.get(a.saturating_add(*h)..z.saturating_add(*h)) else { return false };
            let before = b[(a + h).saturating_sub(64)..a + h].trim_ascii_end();
            hex.len() > 2 && hex[0] == b'<' && hex[hex.len() - 1] == b'>' && hex[1..hex.len() - 1].iter().take(64).all(u8::is_ascii_hexdigit) && before.ends_with(b"/Contents") && z.checked_add(rest).is_some_and(|e| e <= b.len())
        })
    })
}

/// Checks the signatures of a PDF. `store`: the roots to trust (`trust::system()`).
pub fn verify(b: &[u8], store: Option<&Store>, now: i64) -> Report {
    verify_with(b, None, store, now)
}

/// The same for a PDF with a password.
pub fn verify_with(b: &[u8], password: Option<&str>, store: Option<&Store>, now: i64) -> Report {
    let mut r = Report { pdf: true, ..Default::default() };
    let s = match signed::fields(b, password) {
        Ok(s) => s,
        Err(e) => {
            r.problem = Some(e.to_string());
            return r;
        }
    };
    let mut fields = s.fields;
    // In the order they were made.
    oldest_first(&mut fields);
    if fields.len() > MAX_SIGNATURES {
        r.skipped = fields.len() - MAX_SIGNATURES;
        fields.truncate(MAX_SIGNATURES);
    }
    let later = Revisions::new(b, password);
    let mut boxes = vec![vec![]; fields.len()];
    r.signatures = fields.iter().zip(&mut boxes).map(|(f, v)| check(b, &later, f, store, now, v)).collect();
    // From the last one, whose own boxes are none: a box of a signature that does not hold is
    // only something drawn over what was signed.
    for i in (0..fields.len()).rev() {
        let holds = |n: &u32| fields.iter().zip(&r.signatures).skip(i + 1).any(|(f, s)| f.object == Some(*n) && s.status == Status::Valid);
        if !boxes[i].iter().all(holds) {
            let s = &mut r.signatures[i];
            (s.status, s.added) = (Status::Changed, Added::Nothing);
            s.detail = Some("a box was drawn over a page by a signature that is not valid".into());
        }
    }
    r.removed = fields.is_empty() && lost(b);
    r
}

/// What other readers show of a PDF that is not drawn here (`pdf_import::signed::unseen`). The
/// boxes of its signatures are, if they hold.
pub fn unseen(b: &[u8], password: Option<&str>, now: i64) -> Result<Vec<signed::Unseen>, Error> {
    let mut hold = vec![];
    if is_signed(b) {
        // In the order they are checked in.
        let mut fields = signed::fields(b, password).map(|s| s.fields).unwrap_or_default();
        oldest_first(&mut fields);
        let r = verify_with(b, password, None, now);
        hold.extend(fields.iter().zip(&r.signatures).filter(|(_, s)| s.status == Status::Valid).filter_map(|(f, _)| f.object));
    }
    signed::unseen_besides(b, password, &hold).map_err(|e| Error::Malformed(e.to_string()))
}

fn oldest_first(fields: &mut [Field]) {
    fields.light_sort_by_key(|f| f.byte_range.get(2).zip(f.byte_range.get(3)).map_or(i64::MAX, |(z, c)| z.saturating_add(*c)));
}

/// Bytes reserved for a signature by `id`: its certificates, its value and room to spare.
fn reserve(id: &Identity) -> usize {
    let certs: usize = id.cert.der.len() + id.chain.iter().take(cms::MAX_CERTS).map(|c| c.der.len()).sum::<usize>();
    (certs + id.key.public().bits() / 4 + 4096).next_multiple_of(1024)
}

/// Adds a signature by `id` to a PDF: an incremental update, so that what was there (other
/// signatures included) stays as it was.
pub fn sign(b: &[u8], id: &Identity, o: &odf::Options) -> Result<Vec<u8>, Error> {
    sign_with(b, None, id, o, None)
}

/// The same for a PDF with a password, which goes on being encrypted, or with a box of the
/// signature that is seen on a page.
pub fn sign_with(b: &[u8], password: Option<&str>, id: &Identity, o: &odf::Options, look: Option<&Look>) -> Result<Vec<u8>, Error> {
    sign_field(b, password, id, o, look, None)
}

/// The same in a field of the form that was waiting to be signed (`signed::Empty::object`): in its
/// box, whatever place `look` says. A field with a box that is not given a drawing stays empty to
/// the eye.
pub fn sign_field(b: &[u8], password: Option<&str>, id: &Identity, o: &odf::Options, look: Option<&Look>, field: Option<u32>) -> Result<Vec<u8>, Error> {
    let fail = |e: pdf_import::Error| match e {
        pdf_import::Error::Unsupported(s) => Error::Unsupported(s),
        e => Error::Malformed(e.to_string()),
    };
    let h = id.key.scheme().hash();
    let n = signed::New {
        sub_filter: "ETSI.CAdES.detached".into(),
        time: date(o.now, o.utc_offset),
        reason: o.description.clone(),
        signer: Some(id.cert.subject.display()),
        reserve: reserve(id),
        field,
        hash: h.name().into(),
        certificate: id.cert.der.clone(),
    };
    let p = signed::prepare(b, password, &n, look).map_err(fail)?;
    let mut x = h.hasher();
    for r in p.ranges() {
        x.update(r);
    }
    let sig = cms::sign(&x.finish(), id, o.now)?;
    p.finish(&sig).map_err(fail)
}

#[cfg(test)]
#[path = "pades_tests.rs"]
mod tests;
