//! Pictures, videos and sounds that a document only names: they are in the web or in another file, and
//! nothing here reads them. To go through a conversion like any other, with its place, its size and its
//! look, each one goes as a file that says which one it is; in the package that comes out, the file
//! goes away and its place names the address again.
use crate::allowance;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::sync::LazyLock;

/// Different addresses in one document, and how long each one.
const MAX: usize = 20_000;
const MAX_LENGTH: usize = 4096;
/// After the address of a picture that should be inside of the package and is not.
const MISSING: &str = ooxml::outside::MISSING;

/// Said of the background of the header of a sheet.
const LOGO: &str = "La imagen enlazada de un encabezado o pie de página se pierde al guardar.";
/// For that background, if it could not be read.
pub(crate) fn logo() {
    allowance::say(LOGO);
}
/// Said of an object that is in another file.
const OBJECT: &str = "Los objetos enlazados a otro archivo se quedan en su imagen: al guardar se pierde a qué archivo apuntan.";
/// Said of a picture that the document has and also names.
const BOTH: &str = "OpenDocument no guarda la dirección de las imágenes que también están dentro del documento.";

/// For the `xlink:href` of an object that could not be read.
pub(crate) fn object(href: Option<&str>) {
    if href.is_some_and(is_out) {
        allowance::say(OBJECT);
    }
}
/// For an object of OOXML with an external relationship.
pub(crate) fn object_link(external: bool) {
    if external {
        allowance::say(OBJECT);
    }
}
/// For an `a:blip` by its two relationships.
pub(crate) fn both(embed: Option<&str>, link: Option<&str>) {
    if [embed, link].iter().all(|i| i.is_some_and(|i| !i.is_empty())) {
        allowance::say(BOTH);
    }
}

/// A PNG of a metre by a metre, only with its beginning: it has a size, that a crop needs, and nobody
/// can make another picture of it. Then, a number that no file knows.
static START: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut b = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        b.extend((data.len() as u32).to_be_bytes());
        let body = [kind, data].concat();
        b.extend(&body);
        b.extend(crc(&body).to_be_bytes());
    };
    let side = 1000u32.to_be_bytes();
    chunk(b"IHDR", &[&side[..], &side, &[8, 0, 0, 0, 0]].concat());
    chunk(b"pHYs", &[&side[..], &side, &[1]].concat());
    use std::hash::{BuildHasher, Hasher};
    for _ in 0..2 {
        b.extend(std::collections::hash_map::RandomState::new().build_hasher().finish().to_be_bytes());
    }
    b
});
fn crc(b: &[u8]) -> u32 {
    !b.iter().fold(!0, |c: u32, x| (0..8).fold(c ^ *x as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }))
}

/// What goes in the place of an address, and its number.
pub(crate) type Stand = (usize, Vec<u8>);
fn stand(target: String) -> Option<Stand> {
    let i = allowance::linked(target, MAX)?;
    Some((i, [&START[..], &(i as u32).to_be_bytes()].concat()))
}
fn number(b: &[u8]) -> Option<usize> {
    Some(u32::from_be_bytes(b.strip_prefix(&START[..])?.try_into().ok()?) as usize)
}
/// Whether it is one of them.
pub(crate) fn is(b: &[u8]) -> bool {
    number(b).is_some()
}
fn well_said(h: &str) -> bool {
    !h.is_empty() && h.len() <= MAX_LENGTH && !h.starts_with(['#', '?']) && !h.chars().any(char::is_control) && !h.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:"))
}
/// Whether an `xlink:href` is of something outside of the package, not of a part that is missing.
pub(crate) fn is_out(href: &str) -> bool {
    let h = href.trim();
    h.contains(':') || h.starts_with(['/', '\\']) || h.starts_with("../")
}
/// For the `xlink:href` of something that is not in the package.
pub(crate) fn of_odf(href: &str) -> Option<Stand> {
    let h = href.trim();
    let h = h.strip_prefix("./").unwrap_or(h);
    if !well_said(h) {
        return None;
    }
    // The package counts as a folder: what is beside it is one step up. A flat one is not a folder.
    stand(match h.strip_prefix("../") {
        Some(f) if !allowance::is_flat() => f.into(),
        Some(_) => h.into(),
        None if h.starts_with(['/', '\\']) || h.contains(':') => h.into(),
        None if allowance::is_flat() => h.into(),
        None => format!("{h}{MISSING}"),
    })
}
/// For the target of an external relationship.
pub(crate) fn of_ooxml(target: &str) -> Option<Stand> {
    let t = target.trim();
    well_said(t).then(|| stand(t.into()))?
}
/// The way back of `of_odf`.
fn to_odf(target: &str) -> String {
    if let Some(inside) = target.strip_suffix(MISSING) {
        return inside.into();
    }
    if target.contains('\\') || !target.starts_with('/') && !target.split('/').next().is_some_and(|s| s.len() > 2 && s.ends_with(':')) {
        return crate::slides::links::odf_file(target);
    }
    target.replace(' ', "%20")
}

/// The package that a conversion made, with the addresses in the place of what stood for them.
pub(crate) fn settle(b: Vec<u8>) -> Result<Vec<u8>, String> {
    let links = allowance::links();
    if links.is_empty() || !b.starts_with(b"PK") {
        return Ok(b);
    }
    let bad = |e: &dyn std::fmt::Display| format!("No se pudo empaquetar: {e}");
    let mut z = ooxml::archive(&b).map_err(|e| bad(&e))?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| Some(z.name_for_index(i)?.ok()?.to_string())).collect();
    let mut found: HashMap<String, &str> = HashMap::new();
    let size = START.len() as u64 + 4;
    for n in names.iter().filter(|n| n.contains('/')) {
        let mut v = vec![];
        let e = z.by_name(n).map_err(|e| bad(&e))?;
        if e.size() == size && e.take(size).read_to_end(&mut v).is_ok() {
            if let Some(l) = number(&v).and_then(|i| links.get(i)) {
                found.insert(n.clone(), l);
            }
        }
    }
    if found.is_empty() {
        drop(z);
        return Ok(b);
    }
    let mut text = |n: &str| -> Result<Option<String>, String> {
        let Ok(mut e) = z.by_name(n) else { return Ok(None) };
        let mut s = String::new();
        e.read_to_string(&mut s).map_err(|e| bad(&e))?;
        Ok(Some(s))
    };
    let mut new: HashMap<String, String> = HashMap::new();
    if names.iter().any(|n| n == "content.xml") {
        for n in ["content.xml", "styles.xml", "META-INF/manifest.xml"] {
            let Some(x) = text(n)? else { continue };
            new.insert(n.into(), if n.starts_with("META") { without_entries(&x, &found) } else { renamed(&x, &found, &names) });
        }
    } else {
        for n in names.iter().filter(|n| n.ends_with(".rels")) {
            let Some(x) = text(n)? else { continue };
            let part = n.replacen("_rels/", "", 1);
            let part = part.trim_end_matches(".rels");
            let (rels, ids) = external(&x, part.rsplit_once('/').map_or("", |p| p.0), &found);
            if ids.is_empty() {
                continue;
            }
            new.insert(n.clone(), rels);
            if let Some(x) = text(part)? {
                new.insert(part.into(), as_links(&x, &ids));
            }
        }
    }
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(b.len())));
    let mut z = ooxml::archive(&b).map_err(|e| bad(&e))?;
    for i in 0..z.len() {
        let e = z.by_index_raw(i).map_err(|e| bad(&e))?;
        let n = e.name().map_err(|e| bad(&e))?.to_string();
        if found.contains_key(&n) {
            continue;
        }
        match new.remove(&n) {
            Some(x) => {
                let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
                w.start_file(&n, o).map_err(|e| bad(&e))?;
                w.write_all(x.as_bytes()).map_err(|e| bad(&e))?;
            }
            None => w.raw_copy_file(e).map_err(|e| bad(&e))?,
        }
    }
    Ok(w.finish().map_err(|e| bad(&e))?.into_inner())
}
/// A part of OOXML where these relationships are no longer of something inside.
fn as_links(x: &str, ids: &HashSet<String>) -> String {
    let mut o = String::with_capacity(x.len());
    let mut rest = x;
    while let Some((a, b)) = rest.split_once(" r:embed=\"") {
        o.push_str(a);
        o.push_str(if b.split('"').next().is_some_and(|i| ids.contains(i)) { " r:link=\"" } else { " r:embed=\"" });
        rest = b;
    }
    o + rest
}
/// Each address of the package, in a part of an ODF.
fn renamed(x: &str, found: &HashMap<String, &str>, names: &[String]) -> String {
    let names: HashSet<&str> = names.iter().map(|n| &**n).collect();
    let mut o = String::with_capacity(x.len());
    let mut rest = x;
    const HREF: &str = "xlink:href=\"";
    while let Some((a, b)) = rest.split_once(HREF) {
        let (h, _) = b.split_once('"').unwrap_or((b, ""));
        o.push_str(a);
        o.push_str(HREF);
        match found.get(h.strip_prefix("./").unwrap_or(h)) {
            Some(l) => {
                let mut to = to_odf(l);
                // One that is not there cannot take the name of another that now is.
                while names.contains(&*to) && !found.contains_key(&to) {
                    let (folder, file) = to.rsplit_once('/').unwrap_or(("Pictures", &to));
                    to = format!("{folder}/missing-{file}");
                }
                o.push_str(&ooxml::tree::escape(&to));
            }
            None => o.push_str(h),
        }
        rest = &b[h.len()..];
    }
    o + rest
}
fn without_entries(x: &str, found: &HashMap<String, &str>) -> String {
    let mut o = String::with_capacity(x.len());
    let mut rest = x;
    while let Some(i) = rest.find("<manifest:file-entry ") {
        let end = rest[i..].find('>').map_or(rest.len(), |e| i + e + 1);
        let name = rest[i..end].split_once("full-path=\"").and_then(|x| x.1.split('"').next());
        o.push_str(&rest[..if name.is_some_and(|n| found.contains_key(n)) { i } else { end }]);
        rest = &rest[end..];
    }
    o + rest
}
/// The relationships of a part in `folder`, with the addresses, and which ones have them.
fn external(x: &str, folder: &str, found: &HashMap<String, &str>) -> (String, HashSet<String>) {
    let (mut o, mut ids) = (String::with_capacity(x.len()), HashSet::new());
    let mut rest = x;
    while let Some(i) = rest.find("<Relationship ") {
        let end = rest[i..].find('>').map_or(rest.len(), |e| i + e + 1);
        let r = &rest[i..end];
        let attr = |k: &str| r.split_once(&format!(" {k}=\"")).and_then(|x| x.1.split('"').next());
        let to = attr("Target").filter(|_| attr("TargetMode").is_none()).and_then(|t| Some((t, found.get(&ooxml::resolve(folder, t))?)));
        o.push_str(&rest[..i]);
        match (to, attr("Id")) {
            (Some((t, l)), Some(id)) => {
                o.push_str(&r.replacen(&format!(" Target=\"{t}\""), &format!(" Target=\"{}\" TargetMode=\"External\"", ooxml::tree::escape(l)), 1));
                ids.insert(id.to_string());
            }
            _ => o.push_str(r),
        }
        rest = &rest[end..];
    }
    (o + rest, ids)
}

#[cfg(test)]
#[path = "outside_tests.rs"]
mod tests;
