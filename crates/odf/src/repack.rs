//! A package written again with some of its parts changed, and the others as they were, byte by byte.
use ooxml::light_sort::LightSort as _;
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

const MANIFEST: &str = "META-INF/manifest.xml";
/// Of one part that is read whole.
const MAX_PART: u64 = 512 << 20;

/// A part, by its name as it is written.
pub fn part(b: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let bad = |e: &dyn std::fmt::Display| e.to_string();
    let mut z = ooxml::archive(b).map_err(|e| bad(&e))?;
    let mut v = vec![];
    z.by_name(name).map_err(|e| bad(&e))?.take(MAX_PART + 1).read_to_end(&mut v).map_err(|e| bad(&e))?;
    if v.len() as u64 > MAX_PART { Err("El archivo es demasiado grande.".into()) } else { Ok(v) }
}
/// `changes`: the new content of a part, that may not be there yet, or `None` to take it out. The
/// kind of document goes first and without compressing. The manifest says the parts that come and go,
/// new ones with their type, and `kind` if the document is of another one.
/// A signature is of the package as it was: it goes away.
pub fn repack(b: &[u8], changes: Vec<(String, &str, Option<Vec<u8>>)>, kind: Option<&str>) -> Result<Vec<u8>, String> {
    let bad = |e: &dyn std::fmt::Display| format!("No se pudo empaquetar: {e}");
    let mut z = ooxml::archive(b).map_err(|e| bad(&e))?;
    let mut manifest = ooxml::tree::Tree::read(&part(b, MANIFEST)?).map_err(|e| bad(&e))?;
    for (n, media, new) in &changes {
        let named = |e: &ooxml::tree::Elem| e.is("file-entry") && e.attr("full-path").as_deref() == Some(n);
        let had = manifest.root.elems().any(named);
        if new.is_none() {
            manifest.root.children.retain(|h| !matches!(h, ooxml::tree::Child::E(e) if named(e)));
        } else if !had {
            let mut e = manifest.new("manifest:file-entry");
            e.set_attr("manifest:full-path", n);
            e.set_attr("manifest:media-type", media);
            manifest.root.children.push(ooxml::tree::Child::E(e));
        }
    }
    if let Some(k) = kind {
        for e in manifest.root.elems_mut().filter(|e| e.is("file-entry") && e.attr("full-path").as_deref() == Some("/")) {
            e.set_attr("manifest:media-type", k);
        }
    }
    let mut new: HashMap<String, Option<Vec<u8>>> = changes.into_iter().map(|(n, _, b)| (n, b)).collect();
    new.insert(MANIFEST.into(), Some(manifest.write()));
    let own = match kind {
        Some(k) => k.as_bytes().to_vec(),
        None => part(b, "mimetype")?,
    };
    new.insert("mimetype".into(), None);
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(b.len() + (1 << 16))));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let op = stored.compression_method(zip::CompressionMethod::Deflated);
    w.start_file("mimetype", stored).and_then(|()| Ok(w.write_all(&own)?)).map_err(|e| bad(&e))?;
    let put = |w: &mut zip::ZipWriter<Cursor<Vec<u8>>>, n: &str, b: &[u8]| w.start_file(n, op).and_then(|()| Ok(w.write_all(b)?)).map_err(|e| bad(&e));
    for i in 0..z.len() {
        let Some(n) = z.name_for_index(i).and_then(|n| Some(n.ok()?.to_string())) else { continue };
        if n.starts_with("META-INF/") && n.ends_with("signatures.xml") {
            continue;
        }
        match new.get_mut(&n) {
            // Once each.
            Some(c) => {
                if let Some(c) = c.take() {
                    put(&mut w, &n, &c)?;
                }
            }
            None => w.raw_copy_file(z.by_index_raw(i).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?,
        }
    }
    let mut rest: Vec<(String, Vec<u8>)> = new.into_iter().filter_map(|(n, b)| Some((n, b?))).collect();
    rest.light_sort();
    for (n, b) in rest {
        put(&mut w, &n, &b)?;
    }
    Ok(w.finish().map_err(|e| bad(&e))?.into_inner())
}
