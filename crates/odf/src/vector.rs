//! SVG pictures in what is saved. In memory a picture that has an SVG is only the SVG; in the file
//! it goes with a PNG of it, for the programs that do not show SVG, as LibreOffice and Office do.
use ooxml::Package;
use render::Fonts;
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

/// Most pictures that get a PNG: each has to be painted.
const MAX: usize = 200;

fn png(svg: &[u8], f: &mut Option<Fonts>) -> Option<Vec<u8>> {
    render::metafile::fallback(svg, f.get_or_insert_with(Default::default))
}
fn is_svg_name(n: &str) -> bool {
    n.to_ascii_lowercase().ends_with(".svg")
}

/// Adds to an ODF file the PNG of each SVG in `Pictures`. The file as it was if it has none.
pub fn with_png(odf: Vec<u8>) -> Vec<u8> {
    add(&odf).unwrap_or(odf)
}
fn add(odf: &[u8]) -> Option<Vec<u8>> {
    let mut z = ooxml::archive(odf).ok()?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| Some(z.name_for_index(i)?.ok()?.to_string())).filter(|n| n.starts_with("Pictures/") && is_svg_name(n)).take(MAX).collect();
    if names.is_empty() {
        return None;
    }
    let mut read = |n: &str| {
        let mut v = vec![];
        z.by_name(n).ok()?.take(1 << 30).read_to_end(&mut v).ok()?;
        // One that is cut is worse than none.
        (v.len() < 1 << 30).then_some(v)
    };
    let mut f = None;
    let new: Vec<(String, Vec<u8>)> = names.iter().filter_map(|n| Some((n.clone(), png(&read(n)?, &mut f)?))).collect();
    let mut changed = vec![];
    for part in ["content.xml", "styles.xml"] {
        let s = String::from_utf8(read(part)?).ok()?;
        changed.push((part, second_image(&s, &new)));
    }
    let list: String = new.iter().map(|(n, _)| format!("<manifest:file-entry manifest:full-path=\"{n}.png\" manifest:media-type=\"image/png\"/>")).collect();
    let manifest = String::from_utf8(read("META-INF/manifest.xml")?).ok()?;
    let end = manifest.rfind("</manifest:manifest>")?;
    changed.push(("META-INF/manifest.xml", format!("{}{list}{}", &manifest[..end], &manifest[end..])));

    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(odf.len() + (1 << 16))));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(3));
    for i in 0..z.len() {
        let e = z.by_index_raw(i).ok()?;
        match changed.iter().find(|c| e.name().is_ok_and(|n| n == c.0)) {
            Some((n, s)) => {
                w.start_file(*n, o).ok()?;
                w.write_all(s.as_bytes()).ok()?;
            }
            None => w.raw_copy_file(e).ok()?,
        }
    }
    for (n, b) in &new {
        w.start_file(format!("{n}.png"), zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).ok()?;
        w.write_all(b).ok()?;
    }
    Some(w.finish().ok()?.into_inner())
}
/// After each `draw:image` of an SVG, another one with its PNG.
fn second_image(s: &str, new: &[(String, Vec<u8>)]) -> String {
    const TAG: &str = "<draw:image ";
    let mut o = String::with_capacity(s.len() + 200);
    let mut rest = s;
    while let Some(i) = rest.find(TAG) {
        let (before, tag) = rest.split_at(i);
        o.push_str(before);
        let Some(end) = tag.find('>') else {
            rest = tag;
            break;
        };
        let empty = tag[..end].ends_with('/');
        let whole = if empty { end + 1 } else { tag.find("</draw:image>").map_or(end + 1, |f| f + 13) };
        o.push_str(&tag[..whole]);
        if let Some((n, _)) = new.iter().find(|(n, _)| tag[..end].contains(&format!("xlink:href=\"{n}\""))) {
            o.push_str(&tag[..whole].replacen(n, &format!("{n}.png"), 1));
        }
        rest = &tag[whole..];
    }
    o + rest
}

/// Pictures of an Office file that only have an SVG get a PNG, which is what Office asks for.
pub fn blips_with_png(q: &mut Package) {
    if !q.names().any(is_svg_name) {
        return;
    }
    let parts: Vec<String> = q.names().filter(|n| n.ends_with(".xml") && !n.contains("_rels/")).map(String::from).collect();
    let (mut f, mut done) = (None, BTreeMap::<String, Option<String>>::new());
    for part in parts {
        let svg: Vec<(String, String)> = q.relationships(&part).into_iter().filter(|(_, r)| !r.external && r.kind == "image" && is_svg_name(&r.target)).map(|(i, r)| (i, r.target)).collect();
        if svg.is_empty() {
            continue;
        }
        let Some(mut s) = q.part(&part).ok().and_then(|b| String::from_utf8(b).ok()) else { continue };
        for (id, target) in svg {
            if !s.contains(&format!("<a:blip r:embed=\"{id}\"")) || done.len() >= MAX {
                continue;
            }
            let path = done.entry(target.clone()).or_insert_with(|| {
                let b = png(&q.part(&target).ok()?, &mut f)?;
                let n = format!("{target}.png");
                q.set(&n, b);
                ooxml::parts::add_type(q, &n, "image/png").ok()?;
                Some(n)
            });
            let Some(path) = path else { continue };
            let Ok(new) = ooxml::parts::add_relationship(q, &part, path, "image") else { continue };
            s = both(&s, &id, &new);
        }
        q.set(&part, s.into_bytes());
    }
}
/// The blips of `svg` show `png` and carry the SVG besides.
fn both(s: &str, svg: &str, png: &str) -> String {
    let find = format!("<a:blip r:embed=\"{svg}\"");
    let ext = ooxml::parts::svg_extension(svg);
    let mut o = String::with_capacity(s.len() + 400);
    let mut rest = s;
    while let Some(i) = rest.find(&find) {
        o.push_str(&rest[..i]);
        rest = &rest[i + find.len()..];
        o += &format!("<a:blip r:embed=\"{png}\"");
        let Some(end) = rest.find('>') else { break };
        if rest[..end].ends_with('/') {
            o += &format!("{}>{ext}</a:blip>", &rest[..end - 1]);
            rest = &rest[end + 1..];
        } else if let Some(c) = rest.find("</a:blip>") {
            o += &rest[..c];
            if !rest[..c].contains("<a:extLst") {
                o += &ext;
            }
            rest = &rest[c..];
        }
    }
    o + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#f00"/></svg>"##;
    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3""#;

    /// A file with an SVG and an old PNG of it that is not an image.
    fn file(kind: &str, body: &str) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(vec![]));
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let content = format!("<?xml version=\"1.0\"?><office:document-content {NS}><office:body>{body}</office:body></office:document-content>");
        for (n, s) in [("mimetype", format!("application/vnd.oasis.opendocument.{kind}")), ("content.xml", content), ("styles.xml", format!("<office:document-styles {NS}/>")), ("Pictures/a.svg", SVG.into()), ("Pictures/a.png", "old".into())] {
            w.start_file(n, o).unwrap();
            w.write_all(s.as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }
    fn all() -> [(Vec<u8>, Kind); 3] {
        let frame = r#"<draw:frame text:anchor-type="as-char" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/a.svg"/><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#;
        [
            (file("text", &format!("<office:text><text:p>{frame}</text:p></office:text>")), Kind::Text),
            (file("spreadsheet", &format!("<office:spreadsheet><table:table table:name=\"H\"><table:shapes>{frame}</table:shapes><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet>")), Kind::Sheet),
            (file("presentation", &format!("<office:presentation><draw:page draw:name=\"A\">{frame}</draw:page></office:presentation>")), Kind::Presentation),
        ]
    }
    fn to(b: &[u8], k: Kind) -> Vec<u8> {
        match k {
            Kind::Text => crate::text::to_docx(b),
            Kind::Sheet => crate::sheets::to_xlsx(b),
            _ => crate::slides::to_pptx(b),
        }
        .unwrap()
        .bytes
    }
    fn back(b: &[u8], k: Kind) -> Vec<u8> {
        with_png(match k {
            Kind::Text => crate::text::from_docx(b),
            Kind::Sheet => crate::sheets::from_xlsx(b),
            _ => crate::slides::from_pptx(b),
        }
        .unwrap()
        .bytes)
    }
    fn media(b: &[u8]) -> Vec<Vec<u8>> {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let mut n: Vec<String> = q.names().filter(|n| n.contains("media/") || n.starts_with("pictures/")).map(String::from).collect();
        n.sort();
        n.iter().map(|n| q.part(n).unwrap()).collect()
    }
    fn check(b: &[u8]) {
        let m = media(b);
        assert!(matches!(&m[..], [a, b] if a == SVG.as_bytes() && b.starts_with(b"\x89PNG")), "{} {:?}", m.len(), Package::from_bytes(b.to_vec()).unwrap().names().collect::<Vec<_>>());
    }

    #[test]
    fn the_svg_stays_and_goes_with_a_png() {
        for (b, k) in all() {
            // Only the SVG, which is what is shown.
            let x = to(&b, k);
            assert_eq!(media(&x), [SVG.as_bytes()], "{k:?}");
            let o = back(&x, k);
            check(&o);
            assert_eq!(crate::kind(&o), Some(k));
            let mut q = Package::from_bytes(o.clone()).unwrap();
            let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
            assert_eq!((c.matches(".svg\"").count(), c.matches(".svg.png\"").count()), (1, 1), "{c}");
            assert_eq!(media(&to(&o, k)), [SVG.as_bytes()]);

            // As an Office file: the PNG in the blip and the SVG besides.
            let mut q = Package::from_bytes(x).unwrap();
            blips_with_png(&mut q);
            let x = q.write().unwrap();
            check(&x);
            check(&back(&x, k));
        }
    }
    #[test]
    fn nothing_to_do() {
        assert_eq!(with_png(b"no zip".to_vec()), b"no zip");
        let b = file("text", "<office:text/>");
        // Without a manifest there is nothing to complete.
        assert_eq!(with_png(b.clone()), b);
    }
}
