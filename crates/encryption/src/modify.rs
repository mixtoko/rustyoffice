//! «Password to modify» and «read-only recommended»: `w:writeProtection` in .docx, `fileSharing`
//! in .xlsx, `p:modifyVerifier` in .pptx and `ModifyPasswordInfo` in the settings of
//! OpenDocument files, as LibreOffice writes it.
//!
//! None of this encrypts anything: it is a request to the programs that open the file. The
//! password is kept as a salted hash repeated many times. What a file declares is not
//! trusted: rounds beyond Office's own limit, or an unknown hash, make a verifier that no
//! password satisfies, and the file can still be read and copied.
use crate::primitives::{base64_decode, base64_encode, random, Hash};
use crate::{xml, Error, Password, Result};
use ooxml::tree::{insert, Child, Elem, Tree};
use ooxml::{parts, Package};
use zeroize::Zeroizing;

/// The most rounds Office accepts ([MS-OI29500] 2.1.402).
const MAX_SPIN: u32 = 10_000_000;
/// What Office and LibreOffice write.
const SPIN: u32 = 100_000;
/// The hash LibreOffice writes with PBKDF2. A longer one would take more work for each block.
const PBKDF2_SIZE: usize = 16;
const MAX_SALT: usize = 1024;

/// How a password to modify is checked.
#[derive(Clone)]
pub enum Verifier {
    /// Hash of salt and password in UTF-16, and then of itself and the round number. In a Word
    /// document (`word`), the password may have gone through `word_digits` first.
    Spun { algorithm: Hash, salt: Vec<u8>, hash: Vec<u8>, spin: u32, word: bool },
    /// PBKDF2 with HMAC-SHA1 of the password in UTF-8: LibreOffice in OpenDocument files.
    Pbkdf2 { salt: Vec<u8>, hash: Vec<u8>, iterations: u32 },
    /// Excel's 16-bit hash.
    Short(u16),
    /// The password itself, as .doc and .ppt keep it.
    Plain(Password),
    /// Something that cannot be checked here: no password opens it.
    Unknown,
}

impl PartialEq for Verifier {
    fn eq(&self, o: &Verifier) -> bool {
        use Verifier::*;
        match (self, o) {
            (Spun { algorithm: a, salt: s, hash: h, spin: n, .. }, Spun { algorithm: a2, salt: s2, hash: h2, spin: n2, .. }) => (a, s, h, n) == (a2, s2, h2, n2),
            (Pbkdf2 { salt: s, hash: h, iterations: n }, Pbkdf2 { salt: s2, hash: h2, iterations: n2 }) => (s, h, n) == (s2, h2, n2),
            (Short(a), Short(b)) => a == b,
            (Plain(a), Plain(b)) => a.as_str() == b.as_str(),
            (Unknown, Unknown) => true,
            _ => false,
        }
    }
}

impl std::fmt::Debug for Verifier {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Verifier::Spun { .. } => "Spun(…)",
            Verifier::Pbkdf2 { .. } => "Pbkdf2(…)",
            Verifier::Short(_) => "Short(…)",
            Verifier::Plain(_) => "Plain(…)",
            Verifier::Unknown => "Unknown",
        })
    }
}

fn units(password: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(password.encode_utf16().flat_map(|c| c.to_le_bytes()).collect())
}

fn spun(algorithm: Hash, salt: &[u8], password: &[u8], spin: u32) -> crate::primitives::Secret {
    let mut h = algorithm.digest(&[salt, password]);
    for i in 0..spin {
        h = algorithm.digest(&[&h, &i.to_le_bytes()]);
    }
    h
}

/// Word hashes some passwords after turning them into eight hexadecimal digits
/// ([MS-OFFCRYPTO] 2.3.7.4 and the example of ECMA-376 part 4, 14.7.1).
fn word_digits(password: &str) -> Zeroizing<String> {
    let k = crate::legacy::xor_key(password);
    let [a, b] = k.0.to_be_bytes();
    let [c, d] = k.1.to_be_bytes();
    Zeroizing::new(format!("{d:02X}{c:02X}{b:02X}{a:02X}"))
}

impl Verifier {
    /// A new one for `password`, for OpenDocument or for the Office formats.
    pub fn new(password: &str, odf: bool) -> Result<Verifier> {
        let salt = random(16)?;
        Ok(if odf {
            let mut hash = vec![0u8; PBKDF2_SIZE];
            pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), &salt, SPIN, &mut hash);
            Verifier::Pbkdf2 { salt, hash, iterations: SPIN }
        } else {
            let hash = spun(Hash::Sha512, &salt, &units(password), SPIN).to_vec();
            Verifier::Spun { algorithm: Hash::Sha512, salt, hash, spin: SPIN, word: false }
        })
    }

    /// Whether it is the password.
    pub fn check(&self, password: &str) -> bool {
        if password.is_empty() {
            return false;
        }
        match self {
            Verifier::Spun { algorithm, salt, hash, spin, word } => {
                let right = |p: &str| spun(*algorithm, salt, &units(p), *spin)[..] == hash[..];
                right(password) || *word && right(&word_digits(password))
            }
            Verifier::Pbkdf2 { salt, hash, iterations } => {
                let mut h = Zeroizing::new([0u8; PBKDF2_SIZE]);
                pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password.as_bytes(), salt, *iterations, &mut h[..]);
                h[..] == hash[..]
            }
            Verifier::Short(h) => ooxml::key::legacy(password) == *h,
            Verifier::Plain(p) => p.as_str() == password,
            Verifier::Unknown => false,
        }
    }

    fn spun_from(algorithm: Option<&str>, salt: Option<Vec<u8>>, hash: Option<Vec<u8>>, spin: Option<&str>) -> Verifier {
        let algorithm = algorithm.and_then(|a| match a.trim() {
            // The numbers of `cryptAlgorithmSid`.
            "4" => Some(Hash::Sha1),
            "12" => Some(Hash::Sha256),
            "13" => Some(Hash::Sha384),
            "14" => Some(Hash::Sha512),
            n => Hash::from_office(n).ok(),
        });
        let spin = match spin {
            Some(s) => s.trim().parse().ok().filter(|n| *n <= MAX_SPIN),
            None => Some(0),
        };
        let salt = salt.unwrap_or_default();
        match (algorithm, hash, spin) {
            (Some(algorithm), Some(hash), Some(spin)) if hash.len() == algorithm.size() && salt.len() <= MAX_SALT => Verifier::Spun { algorithm, salt, hash, spin, word: false },
            _ => Verifier::Unknown,
        }
    }
}

/// What a file asks of who opens it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Modify {
    /// The author recommends opening it read-only.
    pub recommended: bool,
    /// It has a password to modify.
    pub verifier: Option<Verifier>,
}

impl Modify {
    pub fn any(&self) -> bool {
        self.recommended || self.verifier.is_some()
    }

    /// What a legacy file without encryption says.
    pub fn from_legacy(b: &[u8]) -> Modify {
        let m = binary::modify::read(b);
        let verifier = match (m.text, m.hash) {
            (Some(mut s), _) => Some(Verifier::Plain(Password::take(&mut s))),
            (None, h) => h.map(Verifier::Short),
        };
        Modify { recommended: m.recommended, verifier }
    }

    /// What an OpenDocument file without encryption says, a package or a flat file.
    pub fn from_odf(b: &[u8]) -> Modify {
        if b.starts_with(b"PK") {
            return Package::from_shared(std::sync::Arc::new(b.to_vec())).map(|mut q| read(&mut q)).unwrap_or_default();
        }
        let text = String::from_utf8_lossy(b);
        let settings = text.find("<office:settings").and_then(|a| text[a..].find("</office:settings>").map(|n| &text[a..a + n]));
        settings.map(read_settings).unwrap_or_default()
    }

    /// The same for a file of another kind. `password` is the one that opens it, if known: a
    /// hash cannot be turned into another. `None`: it cannot be kept.
    pub fn converted(&self, to: Format, password: Option<&str>) -> Result<Option<Modify>> {
        let fits = match (&self.verifier, to) {
            // Only Word documents are tried with the digits: made again if the password is known.
            (Some(Verifier::Spun { word: true, .. }), Format::Sheet | Format::Slides | Format::Odf) => password.is_none(),
            (None, _) | (Some(Verifier::Spun { .. } | Verifier::Unknown), _) => true,
            (Some(Verifier::Pbkdf2 { .. }), Format::Odf) | (Some(Verifier::Short(_)), Format::Sheet) => true,
            _ => false,
        };
        if fits {
            return Ok(Some(self.clone()));
        }
        let password = match (&self.verifier, password) {
            (Some(Verifier::Plain(p)), _) => p.as_str(),
            (_, Some(p)) => p,
            _ => return Ok(None),
        };
        Ok(Some(Modify { verifier: Some(Verifier::new(password, to == Format::Odf)?), ..self.clone() }))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Text,
    Sheet,
    Slides,
    Odf,
}

const RELATIONSHIP_WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";
const RELATIONSHIP_SLIDES: &str = "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml";
const CUSTOM: &str = "docProps/custom.xml";
const MARK: &str = "_MarkAsFinal";
/// PowerPoint's «always open read-only» ([MS-PPTX] 2.2.17).
const P1710: &str = "http://schemas.microsoft.com/office/powerpoint/2017/10/main";
const P1710_URI: &str = "{1BD7E111-0CB8-44D6-8891-C1BB2F81B7CC}";

fn err(e: ooxml::Error) -> Error {
    Error::Damaged(e.to_string())
}

/// Where it is in a package.
struct Place {
    format: Format,
    main: String,
    /// The part, if the package has it.
    part: Option<String>,
}

fn place(q: &mut Package) -> Option<Place> {
    if q.exists("mimetype") && !q.exists("[Content_Types].xml") {
        return Some(Place { format: Format::Odf, main: String::new(), part: q.exists("settings.xml").then(|| "settings.xml".to_string()) });
    }
    let main = q.primary().ok()?;
    let rels = q.relationships(&main);
    let named = |q: &Package, k: &str| rels.values().find(|r| r.kind == k && !r.external && q.exists(&r.target)).map(|r| r.target.clone());
    // By the folder every writer uses and, if not, by what only each one has.
    let format = if main.starts_with("word/") || named(q, "fontTable").is_some() {
        Format::Text
    } else if main.starts_with("xl/") || named(q, "worksheet").is_some() {
        Format::Sheet
    } else if main.starts_with("ppt/") || named(q, "slideMaster").is_some() {
        Format::Slides
    } else {
        return None;
    };
    let part = if format == Format::Text { named(q, "settings") } else { Some(main.clone()) };
    Some(Place { format, main, part })
}

fn text_of(q: &mut Package, part: &str) -> Option<String> {
    let b = q.part(part).ok()?;
    match b.get(..2) {
        // UTF-16: as the tree writes it.
        Some([0xFF, 0xFE] | [0xFE, 0xFF]) => String::from_utf8(Tree::read(&b).ok()?.write()).ok(),
        _ => Some(String::from_utf8_lossy(&b).into_owned()),
    }
}

fn is_true(s: Option<&str>) -> bool {
    matches!(s.map(str::trim), Some("1" | "true" | "on"))
}

/// What a plain package says (OOXML or OpenDocument). Only small parts are read.
pub fn read(q: &mut Package) -> Modify {
    let Some(p) = place(q) else { return Modify::default() };
    let mut m = Modify::default();
    let text = p.part.as_deref().and_then(|n| text_of(q, n)).unwrap_or_default();
    match p.format {
        Format::Odf => return read_settings(&text),
        Format::Text => {
            if let Some(t) = quick_tag(&text, "writeProtection") {
                m.recommended = is_true(t.get("recommended"));
                let hash = t.get("hash").or(t.get("hashValue"));
                if hash.is_some_and(|h| !h.trim().is_empty()) {
                    let salt = t.get("salt").or(t.get("saltValue"));
                    m.verifier = Some(Verifier::spun_from(t.get("cryptAlgorithmSid").or(t.get("algorithmName")), salt.and_then(base64_decode), hash.and_then(base64_decode), t.get("cryptSpinCount").or(t.get("spinCount"))));
                    if let Some(Verifier::Spun { word, .. }) = &mut m.verifier {
                        *word = true;
                    }
                }
            }
        }
        Format::Sheet => {
            if let Some(t) = quick_tag(&text, "fileSharing") {
                m.recommended = is_true(t.get("readOnlyRecommended"));
                let short = t.get("reservationPassword").and_then(|h| u16::from_str_radix(h.trim(), 16).ok()).filter(|h| *h != 0);
                m.verifier = match t.get("hashValue").filter(|h| !h.trim().is_empty()) {
                    Some(h) => Some(Verifier::spun_from(t.get("algorithmName"), t.get("saltValue").and_then(base64_decode), base64_decode(h), t.get("spinCount"))),
                    None => short.map(Verifier::Short),
                };
            }
        }
        Format::Slides => {
            if let Some(t) = quick_tag(&text, "modifyVerifier") {
                let hash = t.get("hashData").or(t.get("hashValue"));
                let salt = t.get("saltData").or(t.get("saltValue"));
                m.verifier = Some(Verifier::spun_from(t.get("cryptAlgorithmSid").or(t.get("algorithmName")), salt.and_then(base64_decode), hash.and_then(base64_decode), t.get("spinCount").or(t.get("spinValue"))));
            }
            if let Some(t) = pres_props(q, &p.main).and_then(|n| text_of(q, &n)) {
                m.recommended = quick_tag(&t, "readonlyRecommended").is_some_and(|t| is_true(t.get("val").or(Some("1"))));
            }
        }
    }
    m.recommended |= is_final(q);
    m
}

fn quick_tag<'a>(text: &'a str, name: &str) -> Option<xml::Tag<'a>> {
    // Almost no file has it: the quick look first.
    text.contains(name).then(|| xml::tags(text).find(|t| t.name == name && !t.closing)).flatten()
}

fn pres_props(q: &mut Package, main: &str) -> Option<String> {
    let r = q.relationships(main).into_values().find(|r| r.kind == "presProps" && !r.external)?;
    q.exists(&r.target).then_some(r.target)
}

/// «Mark as final» of Office: opened read-only until told otherwise.
fn is_final(q: &mut Package) -> bool {
    if !q.exists(CUSTOM) || !text_of(q, CUSTOM).is_some_and(|t| t.contains(MARK)) {
        return false;
    }
    q.xml(CUSTOM).is_ok_and(|x| x.all_items("property").any(|p| p.attr("name") == Some(MARK) && is_true(p.all_items("bool").next().map(|b| b.text.as_str()))))
}

fn unmark_final(q: &mut Package) -> Result<()> {
    parts::edit(q, CUSTOM, |a| {
        for p in a.root.elems_mut().filter(|p| p.attr("name").as_deref() == Some(MARK)) {
            p.elems_mut().for_each(|b| b.set_text("false"));
        }
        Ok(())
    })
    .map_err(err)
}

/// The items of the settings of an OpenDocument file, read in one pass.
fn read_settings(text: &str) -> Modify {
    let mut m = Modify::default();
    if !text.contains("LoadReadonly") && !text.contains("ModifyPassword") {
        return m;
    }
    let (mut inside, mut name): (bool, Option<(String, usize)>) = (false, None);
    let mut values: Vec<(String, String)> = vec![];
    for t in xml::tags(text) {
        match (t.name, t.closing) {
            ("config-item-set", false) => inside = !t.empty && t.get("name") == Some("ModifyPasswordInfo"),
            ("config-item-set", true) => inside = false,
            ("config-item", false) => name = t.get("name").filter(|_| !t.empty).map(|n| (n.to_string(), t.span.1)),
            ("config-item", true) => {
                let Some((n, at)) = name.take() else { continue };
                let v = text[at..t.span.0].trim();
                match n.as_str() {
                    _ if inside && values.len() < 16 => values.push((n, v.to_string())),
                    "LoadReadonly" => m.recommended = v == "true",
                    "ModifyPasswordHash" => {
                        // Zero is none; Excel's hash comes from an old workbook.
                        if let Some(h) = v.parse::<i64>().ok().filter(|h| *h != 0) {
                            m.verifier.get_or_insert(u16::try_from(h).map_or(Verifier::Unknown, Verifier::Short));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !values.is_empty() {
        let v = |n: &str| values.iter().find(|x| x.0 == n).map(|x| x.1.as_str());
        let (salt, hash) = (v("salt").and_then(base64_decode), v("hash").and_then(base64_decode));
        m.verifier = Some(if v("algorithm-name") == Some("PBKDF2") {
            match (salt, hash, v("iteration-count").and_then(|n| n.parse().ok())) {
                (Some(salt), Some(hash), Some(iterations)) if (1..=MAX_SPIN).contains(&iterations) && hash.len() == PBKDF2_SIZE && (1..=MAX_SALT).contains(&salt.len()) => Verifier::Pbkdf2 { salt, hash, iterations },
                _ => Verifier::Unknown,
            }
        } else {
            // LibreOffice Calc leaves the count out when it saves an .xlsx as .ods: it is the one
            // that both it and Office use.
            let rounds = SPIN.to_string();
            Verifier::spun_from(v("algorithm-name"), salt, hash, v("iteration-count").or(Some(&rounds)))
        });
    }
    m
}

fn name_of(h: Hash) -> &'static str {
    match h {
        Hash::Sha1 => "SHA-1",
        Hash::Sha256 => "SHA-256",
        Hash::Sha384 => "SHA-384",
        Hash::Sha512 => "SHA-512",
    }
}
fn sid(h: Hash) -> &'static str {
    match h {
        Hash::Sha1 => "4",
        Hash::Sha256 => "12",
        Hash::Sha384 => "13",
        Hash::Sha512 => "14",
    }
}

/// Makes a plain package say what `wanted` does, converted to its format; `password` is the
/// one that opens it, if known. Returns the package and what it says: without its verifier if
/// it could not be converted.
pub fn apply(b: Vec<u8>, wanted: &Modify, password: Option<&str>) -> Result<(Vec<u8>, Modify)> {
    let b = std::sync::Arc::new(b);
    let to = Package::from_shared(b.clone()).ok().and_then(|mut q| place(&mut q)).map(|p| p.format).ok_or_else(|| Error::Unsupported("package".into()))?;
    let m = wanted.converted(to, password)?.unwrap_or(Modify { recommended: wanted.recommended, verifier: None });
    let b = std::sync::Arc::try_unwrap(b).unwrap_or_else(|b| (*b).clone());
    Ok((write(b, &m)?, m))
}

/// What a plain package says is now `wanted` (converted to its format): the same bytes if it
/// already did, or the package with only the parts that hold it rewritten.
pub fn write(b: Vec<u8>, wanted: &Modify) -> Result<Vec<u8>> {
    let b = std::sync::Arc::new(b);
    let mut q = Package::from_shared(b.clone()).map_err(err)?;
    let now = read(&mut q);
    if now == *wanted {
        drop(q);
        return Ok(std::sync::Arc::try_unwrap(b).unwrap_or_else(|b| (*b).clone()));
    }
    let p = place(&mut q).ok_or_else(|| Error::Unsupported("package".into()))?;
    let same = now.verifier == wanted.verifier;
    match p.format {
        Format::Odf => write_settings(&mut q, &p, wanted, same)?,
        Format::Text => {
            let part = match p.part {
                Some(n) => n,
                None => {
                    let n = "word/settings.xml";
                    let x = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"/>"#;
                    parts::add_part(&mut q, &p.main, n, x.to_vec(), "settings", RELATIONSHIP_WORD).map_err(err)?;
                    n.to_string()
                }
            };
            parts::edit(&mut q, &part, |a| {
                let x = own(a, "writeProtection", &["writeProtection"]);
                let pre = if x.prefix().is_empty() { String::new() } else { format!("{}:", x.prefix()) };
                let set = |x: &mut Elem, n: &str, v: &str| x.set_attr(&format!("{pre}{n}"), v);
                x.remove_attr("recommended");
                if wanted.recommended {
                    set(x, "recommended", "1");
                }
                if !same {
                    for n in ["cryptProviderType", "cryptAlgorithmClass", "cryptAlgorithmType", "cryptAlgorithmSid", "cryptSpinCount", "cryptProvider", "algIdExt", "algIdExtSource", "cryptProviderTypeExt", "cryptProviderTypeExtSource", "hash", "salt", "algorithmName", "hashValue", "saltValue", "spinCount"] {
                        x.remove_attr(n);
                    }
                    if let Some(Verifier::Spun { algorithm, salt, hash, spin, .. }) = &wanted.verifier {
                        for (n, v) in [("cryptProviderType", "rsaAES"), ("cryptAlgorithmClass", "hash"), ("cryptAlgorithmType", "typeAny"), ("cryptAlgorithmSid", sid(*algorithm)), ("cryptSpinCount", &spin.to_string()), ("hash", &base64_encode(hash)), ("salt", &base64_encode(salt))] {
                            set(x, n, v);
                        }
                    }
                }
                if !wanted.any() {
                    a.root.remove("writeProtection");
                }
                Ok(())
            })
            .map_err(err)?;
        }
        Format::Sheet => parts::edit(&mut q, &p.main, |a| {
            let x = own(a, "fileSharing", &["fileVersion", "fileSharing"]);
            x.remove_attr("readOnlyRecommended");
            if wanted.recommended {
                x.set_attr("readOnlyRecommended", "1");
            }
            if !same {
                for n in ["reservationPassword", "algorithmName", "hashValue", "saltValue", "spinCount"] {
                    x.remove_attr(n);
                }
                match &wanted.verifier {
                    Some(Verifier::Spun { algorithm, salt, hash, spin, .. }) => {
                        for (n, v) in [("algorithmName", name_of(*algorithm)), ("hashValue", &base64_encode(hash)), ("saltValue", &base64_encode(salt)), ("spinCount", &spin.to_string())] {
                            x.set_attr(n, v);
                        }
                    }
                    Some(Verifier::Short(h)) => x.set_attr("reservationPassword", &format!("{h:04X}")),
                    _ => {}
                }
            }
            if !wanted.any() {
                a.root.remove("fileSharing");
            }
            Ok(())
        })
        .map_err(err)?,
        Format::Slides => {
            if !same {
                parts::edit(&mut q, &p.main, |a| {
                    a.root.remove("modifyVerifier");
                    if let Some(Verifier::Spun { algorithm, salt, hash, spin, .. }) = &wanted.verifier {
                        // Only the extensions go after it.
                        let mut x = element(a, "modifyVerifier");
                        for (n, v) in [("cryptProviderType", "rsaAES"), ("cryptAlgorithmClass", "hash"), ("cryptAlgorithmType", "typeAny"), ("cryptAlgorithmSid", sid(*algorithm)), ("spinCount", &spin.to_string()), ("saltData", &base64_encode(salt)), ("hashData", &base64_encode(hash))] {
                            x.set_attr(n, v);
                        }
                        let at = a.root.children.iter().position(|c| matches!(c, Child::E(e) if e.is("extLst"))).unwrap_or(a.root.children.len());
                        a.root.children.insert(at, Child::E(x));
                    }
                    Ok(())
                })
                .map_err(err)?;
            }
            if now.recommended != wanted.recommended {
                recommend_slides(&mut q, &p.main, wanted.recommended)?;
            }
        }
    }
    if p.format != Format::Odf && !wanted.recommended && is_final(&mut q) {
        unmark_final(&mut q)?;
    }
    q.write().map_err(err)
}

/// A new element with the prefix of the root.
fn element(a: &mut Tree, name: &str) -> Elem {
    let pre = a.root.prefix().to_string();
    a.new(&if pre.is_empty() { name.to_string() } else { format!("{pre}:{name}") })
}

/// The child of the root with this name, made where `order` says if there is none.
fn own<'a>(a: &'a mut Tree, name: &str, order: &[&str]) -> &'a mut Elem {
    if a.root.child(name).is_none() {
        let x = element(a, name);
        insert(&mut a.root, x, order);
    }
    a.root.child_mut(name).expect("just made")
}

fn recommend_slides(q: &mut Package, main: &str, on: bool) -> Result<()> {
    let part = match pres_props(q, main) {
        Some(n) => n,
        None if !on => return Ok(()),
        None => {
            let n = "ppt/presProps.xml";
            let x = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentationPr xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#;
            parts::add_part(q, main, n, x.to_vec(), "presProps", RELATIONSHIP_SLIDES).map_err(err)?;
            n.to_string()
        }
    };
    parts::edit(q, &part, |a| {
        let mut empty = false;
        if let Some(l) = a.root.child_mut("extLst") {
            l.children.retain(|c| !matches!(c, Child::E(e) if e.child("readonlyRecommended").is_some()));
            empty = l.elems().next().is_none();
        }
        if on {
            if a.root.child("extLst").is_none() {
                let x = element(a, "extLst");
                a.root.children.push(Child::E(x));
            }
            let mut e = element(a, "ext");
            e.set_attr("uri", P1710_URI);
            let mut r = a.new("p1710:readonlyRecommended");
            r.set_attr("xmlns:p1710", P1710);
            r.set_attr("val", "1");
            e.children.push(Child::E(r));
            if let Some(l) = a.root.child_mut("extLst") {
                l.children.push(Child::E(e));
            }
        } else if empty {
            a.root.remove("extLst");
        }
        Ok(())
    })
    .map_err(err)
}

const CONFIG_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:config:1.0";
const SETTINGS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.3\"><office:settings/></office:document-settings>";

fn write_settings(q: &mut Package, p: &Place, wanted: &Modify, same: bool) -> Result<()> {
    if p.part.is_none() {
        q.set("settings.xml", SETTINGS.as_bytes().to_vec());
        parts::edit(q, "META-INF/manifest.xml", |a| {
            let pre = a.root.prefix().to_string();
            let mut e = element(a, "file-entry");
            for (n, v) in [("full-path", "settings.xml"), ("media-type", "text/xml")] {
                e.set_attr(&if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") }, v);
            }
            a.root.children.push(Child::E(e));
            Ok(())
        })
        .map_err(err)?;
    }
    parts::edit(q, "settings.xml", |a| {
        let bad = || ooxml::Error::Corrupt("settings.xml".into());
        let config = a.root.namespace(CONFIG_NS).unwrap_or_else(|| {
            a.root.set_attr("xmlns:config", CONFIG_NS);
            "config".into()
        });
        let make = |a: &mut Tree, kind: &str, name: &str| {
            let mut e = a.new(&format!("{config}:{kind}"));
            e.set_attr(&format!("{config}:name"), name);
            e
        };
        let named = |e: &Elem, n: &str| e.attr("name").as_deref() == Some(n);
        const SET: &str = "ooo:configuration-settings";
        if a.root.child("settings").is_none() {
            let x = element(a, "settings");
            a.root.children.push(Child::E(x));
        }
        if !a.root.child("settings").is_some_and(|s| s.elems().any(|e| named(e, SET))) {
            let x = make(a, "config-item-set", SET);
            a.root.child_mut("settings").ok_or_else(bad)?.children.push(Child::E(x));
        }
        let mut fresh = vec![];
        let item = |a: &mut Tree, name: &str, kind: &str, v: &str| {
            let mut e = make(a, "config-item", name);
            e.set_attr(&format!("{config}:type"), kind);
            e.set_text(v);
            e
        };
        fresh.push(item(a, "LoadReadonly", "boolean", if wanted.recommended { "true" } else { "false" }));
        if !same {
            let values = match &wanted.verifier {
                Some(Verifier::Pbkdf2 { salt, hash, iterations }) => Some(("PBKDF2", salt, hash, *iterations, "base64Binary")),
                // LibreOffice takes these as text, as it does from the Office formats.
                Some(Verifier::Spun { algorithm, salt, hash, spin, .. }) => Some((name_of(*algorithm), salt, hash, *spin, "string")),
                _ => None,
            };
            if let Some((name, salt, hash, n, kind)) = values {
                let mut x = make(a, "config-item-set", "ModifyPasswordInfo");
                for e in [item(a, "algorithm-name", "string", name), item(a, "salt", kind, &base64_encode(salt)), item(a, "iteration-count", "int", &n.to_string()), item(a, "hash", kind, &base64_encode(hash))] {
                    x.children.push(Child::E(e));
                }
                fresh.push(x);
            }
        }
        let set = a.root.child_mut("settings").ok_or_else(bad)?.elems_mut().find(|e| named(e, SET)).ok_or_else(bad)?;
        set.children.retain(|c| !matches!(c, Child::E(e) if named(e, "LoadReadonly") || !same && (named(e, "ModifyPasswordInfo") || named(e, "ModifyPasswordHash"))));
        set.children.extend(fresh.into_iter().map(Child::E));
        Ok(())
    })
    .map_err(err)
}

#[cfg(test)]
mod tests;
