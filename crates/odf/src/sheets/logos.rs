//! The picture of a header or a footer. Excel puts one in each zone (`&G`); LibreOffice has a
//! background for the whole header, whose size comes from its resolution.
use super::escaped;
use ooxml::header_pictures;
use ooxml::xml::Node;
use ooxml::Package;
use std::collections::HashMap;
use std::fmt::Write;

/// Different pictures that are read.
const MAX: usize = 200;
/// LibreOffice measures it in hundredths of a millimetre and draws it as if they were twips.
const LARGER: f64 = 2_540. / 1_440.;
/// Of a picture that does not say its resolution it takes the pixels as those of the printer.
const OF_PRINTER: f64 = 600.;
const ZONES: [&str; 3] = ["left", "center", "right"];

/// One of an ODS: its zone, its part in the XLSX and its size in points.
#[derive(Clone)]
pub struct Logo {
    pub zone: usize,
    pub target: String,
    pub size: (f64, f64),
}
/// By page layout, of the header and of the footer.
pub type Layouts = HashMap<String, [Option<Logo>; 2]>;

/// Those of the page layouts, and their bytes for the package.
pub fn read<'a>(layouts: impl Iterator<Item = (&'a String, &'a Node)>, q: &mut Package) -> (Layouts, Vec<(String, Vec<u8>)>) {
    let mut v = Layouts::new();
    let mut known: HashMap<String, Option<(String, (f64, f64))>> = HashMap::new();
    let mut files = vec![];
    for (name, d) in layouts {
        let mut one = |k: &str| -> Option<Logo> {
            let b = d.child(k)?.child("header-footer-properties")?.child("background-image")?;
            let path = b.attr("href").map(|h| h.trim_start_matches("./").to_string()).filter(|h| !h.is_empty())?;
            if !known.contains_key(&path) && known.len() < MAX {
                let bytes = q.part(&path).ok();
                if bytes.is_none() {
                    crate::outside::logo();
                }
                let found = bytes.and_then(|bytes| {
                    let size = seen(&bytes)?;
                    let ok = |v: f64| v > 0. && v <= header_pictures::MAX_SIDE as f64;
                    let ext = path.rsplit('.').next().filter(|e| matches!(*e, "png" | "jpeg" | "jpg" | "gif" | "bmp")).unwrap_or("png");
                    let target = format!("xl/media/logo{}.{ext}", known.len() + 1);
                    (ok(size.0) && ok(size.1)).then(|| {
                        files.push((target.clone(), bytes));
                        (target, size)
                    })
                });
                known.insert(path.clone(), found);
            }
            let (target, size) = known.get(&path)?.clone()?;
            let place = b.attr("position").unwrap_or("center");
            let zone = ZONES.iter().position(|z| *z != "center" && place.split_whitespace().any(|p| p == *z)).unwrap_or(1);
            Some(Logo { zone, target, size })
        };
        let pair = [one("header-style"), one("footer-style")];
        if pair.iter().any(Option::is_some) {
            v.insert(name.clone(), pair);
        }
    }
    (v, files)
}
/// A header with Excel's codes, with its picture in front of that zone.
pub fn with_logo(s: &str, zone: usize) -> String {
    let mut z: [String; 3] = Default::default();
    let mut k = 1;
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '&' {
            z[k].push(c);
            continue;
        }
        match it.next() {
            Some('L') => k = 0,
            Some('C') => k = 1,
            Some('R') => k = 2,
            Some(x) => z[k].extend(['&', x]),
            None => {}
        }
    }
    z[zone.min(2)].insert_str(0, "&G");
    ["&L", "&C", "&R"].iter().zip(&z).filter(|x| !x.1.is_empty()).map(|(c, t)| format!("{c}{t}")).collect()
}
/// The drawing of the XLSX and its relationships. `hf` is its `headerFooter`.
pub fn vml(pair: &[Option<Logo>; 2], hf: &str) -> (String, String) {
    let mut o = String::from("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><v:shapetype id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\" o:preferrelative=\"t\" path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\"><v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" aspectratio=\"t\"/></v:shapetype>");
    let mut rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (i, x) in pair.iter().enumerate() {
        let Some(x) = x else { continue };
        for (kind, on) in [true, hf.contains("differentOddEven=\"1\""), hf.contains("differentFirst=\"1\"")].iter().enumerate() {
            if *on {
                let p = kind * 6 + i * 3 + x.zone;
                let _ = write!(o, "<v:shape id=\"{}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t75\" style=\"position:absolute;margin-left:0;margin-top:0;width:{:.2}pt;height:{:.2}pt;z-index:{}\"><v:imagedata o:relid=\"rId{}\" o:title=\"\"/><o:lock v:ext=\"edit\" rotation=\"t\"/></v:shape>", header_pictures::name(p as u8), 1025 + p, x.size.0, x.size.1, p + 1, i + 1);
            }
        }
        let _ = write!(rels, "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{}\"/>", i + 1, escaped(x.target.rsplit('/').next().unwrap_or("")));
    }
    (o + "</xml>", rels + "</Relationships>")
}

/// The background of a header (or footer) of an ODS, from the pictures of an XLSX: and
/// whether others are lost.
pub fn chosen<'a>(found: &'a [header_pictures::Found], texts: &super::header_footer::Texts, footer: bool) -> (Option<&'a header_pictures::Found>, bool) {
    let k = usize::from(footer);
    let kinds = [Some(&texts.usual), texts.even.as_ref(), texts.first.as_ref()];
    let mut shown = found.iter().filter(|x| {
        let (kind, foot, zone) = (x.0 as usize / 6, x.0 as usize / 3 % 2, x.0 as usize % 3);
        foot == k && kinds.get(kind).copied().flatten().is_some_and(|t| zone_text(&t[k], zone).contains("&G"))
    });
    let Some(first) = shown.next() else { return (None, false) };
    let lost = shown.any(|x| x.0 % 3 != first.0 % 3 || x.2 != first.2 || x.1 != first.1);
    (Some(first), lost)
}

/// Bytes of the copies that are written.
const MAX_COPIES: usize = 256 << 20;
/// Those already written: the same picture at another size is another file.
#[derive(Default)]
pub struct Copies {
    known: HashMap<(usize, [u32; 2]), Option<String>>,
    bytes: usize,
    /// Some did not fit.
    pub full: bool,
}
impl Copies {
    /// The name of the file of that picture, which goes to `files` if it was not there.
    pub fn name(&mut self, x: &header_pictures::Found, files: &mut Vec<(String, Vec<u8>)>) -> Option<String> {
        // Where it is tells which one it is: they are kept for as long as the file is written.
        let k = (std::sync::Arc::as_ptr(&x.2) as usize, [x.1 .0.to_bits(), x.1 .1.to_bits()]);
        if let Some(n) = self.known.get(&k) {
            return n.clone();
        }
        let fits = self.bytes.saturating_add(x.2.len()) <= MAX_COPIES;
        self.full |= !fits;
        let made = if fits { with_size(&x.2, x.1) } else { None };
        let name = made.map(|(b, ext)| {
            self.bytes += b.len();
            files.iter().find(|i| i.1 == b).map(|i| i.0.clone()).unwrap_or_else(|| {
                let n = format!("Pictures/imagen{}.{ext}", files.len() + 1);
                files.push((n.clone(), b));
                n
            })
        });
        self.known.insert(k, name.clone());
        name
    }
}
/// The text of a zone, with its codes.
fn zone_text(s: &str, zone: usize) -> String {
    let (mut o, mut k) = (String::new(), 1);
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '&' {
            continue;
        }
        match it.next() {
            Some('L') => k = 0,
            Some('C') => k = 1,
            Some('R') => k = 2,
            Some('G') if k == zone => o.push_str("&G"),
            _ => {}
        }
    }
    o
}
pub fn style(name: &str, zone: usize, footer: bool) -> String {
    format!("<style:background-image xlink:href=\"{}\" xlink:type=\"simple\" xlink:actuate=\"onLoad\" style:position=\"{} {}\" style:repeat=\"no-repeat\"/>", escaped(name), if footer { "bottom" } else { "top" }, ZONES[zone.min(2)])
}
/// The size at which LibreOffice draws it, in points.
fn seen(b: &[u8]) -> Option<(f64, f64)> {
    let (w, h, dx, dy) = crate::slides::dimensions(b)?;
    let jfif = b.get(6..11) == Some(b"JFIF\0") && matches!(b.get(13), Some(1 | 2));
    let (dx, dy) = if (dx, dy) == (96., 96.) && !jfif { (OF_PRINTER, OF_PRINTER) } else { (dx, dy) };
    Some((w as f64 / dx * 72. * LARGER, h as f64 / dy * 72. * LARGER))
}
/// The same picture saying the resolution at which it takes up that size, in points.
fn with_size(b: &[u8], size: (f32, f32)) -> Option<(Vec<u8>, &'static str)> {
    let (w, h, ..) = crate::slides::dimensions(b)?;
    let per_inch = (w as f64 * 72. * LARGER / size.0 as f64, h as f64 * 72. * LARGER / size.1 as f64);
    if b.starts_with(b"\x89PNG") {
        let metre = |v: f64| ((v / 0.0254).round() as u32).to_be_bytes();
        let mut c = [&b"pHYs"[..], &metre(per_inch.0), &metre(per_inch.1), &[1]].concat();
        let crc = !c.iter().fold(!0u32, |r, b| (0..8).fold(r ^ *b as u32, |r, _| (r >> 1) ^ if r & 1 == 1 { 0xEDB8_8320 } else { 0 }));
        c.splice(0..0, 9u32.to_be_bytes());
        c.extend(crc.to_be_bytes());
        // After the header, and without the one it had.
        let mut o = b.get(..33)?.to_vec();
        o.extend(c);
        let mut i = 33usize;
        while let Some(n) = b.get(i..i + 4) {
            let end = i.saturating_add(12).saturating_add(u32::from_be_bytes(n.try_into().ok()?) as usize).min(b.len());
            match b.get(i + 4..i + 8) {
                Some(b"pHYs") => {}
                Some(b"IDAT") | None => break,
                _ => o.extend(&b[i..end]),
            }
            i = end;
        }
        o.extend(b.get(i..)?);
        return Some((o, "png"));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let dots = |v: f64| (v.round().clamp(1., 65535.) as u16).to_be_bytes();
        let ([a0, a1], [b0, b1]) = (dots(per_inch.0), dots(per_inch.1));
        let mut o = b.to_vec();
        if b.get(2..4) == Some(&[0xFF, 0xE0]) && b.get(6..11) == Some(b"JFIF\0") && b.len() > 18 {
            o[13..18].copy_from_slice(&[1, a0, a1, b0, b1]);
        } else {
            o.splice(2..2, [0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 1, a0, a1, b0, b1, 0, 0]);
        }
        return Some((o, "jpeg"));
    }
    Some((b.to_vec(), if b.starts_with(b"BM") { "bmp" } else { "gif" }))
}

#[cfg(test)]
mod tests {
    use super::super::tests::workbook;
    use super::super::{from_xlsx, to_xlsx};
    use super::*;
    use spreadsheet::logos::{place, Logo as Drawn};
    use std::sync::Arc;

    fn png() -> Vec<u8> {
        render::image_write::png(&[90; 40 * 20 * 3], 40, 20, image::ExtendedColorType::Rgb8).unwrap()
    }
    fn jpeg() -> Vec<u8> {
        render::image_write::jpeg(&[90; 40 * 20 * 3], 40, 20, image::ExtendedColorType::Rgb8, 85).unwrap()
    }
    fn xlsx(odd: (&str, &str), first: Option<(&str, &str)>, v: Vec<(u8, Vec<u8>, (f32, f32))>) -> Vec<u8> {
        let b = spreadsheet::blank::template("Hoja1").write().unwrap();
        let (mut l, mut e) = (workbook(&b), spreadsheet::edit::Editor::new(b, false).unwrap());
        let two = |p: (&str, &str)| (p.0.to_string(), p.1.to_string());
        e.headers_with_logos(&mut l, 0, two(odd), None, first.map(two), v.into_iter().map(|(p, b, size)| (p, Drawn { data: Arc::new(b), size })).collect()).unwrap();
        e.bytes(&l).unwrap()
    }

    #[test]
    fn there_and_back() {
        let x = xlsx(("&L&GCasa &P&Rfin", "&C&G"), None, vec![(0, png(), (72., 30.)), (4, jpeg(), (100., 50.))]);
        let o = from_xlsx(&x).unwrap();
        assert!(o.warnings.is_empty(), "{:?}", o.warnings);
        let s = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("styles.xml").unwrap()).unwrap();
        assert!(s.contains("style:position=\"top left\"") && s.contains("style:position=\"bottom center\""), "{s}");
        let l = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
        let p = &l.sheets[0].print;
        assert_eq!((p.header.as_str(), p.footer.as_str()), ("&L&GCasa &P&Rfin", "&C&G"));
        let near = |k: u8, w: f32, h: f32| p.logos.get(k).is_some_and(|x| (x.size.0 - w).abs() < 1.5 && (x.size.1 - h).abs() < 1.5);
        assert!(near(0, 72., 30.) && near(4, 100., 50.), "{:?}", p.logos.list.iter().map(|x| (x.0, x.1.size)).collect::<Vec<_>>());
        // The pixels are the same, and again the same file.
        assert_eq!(render::image_read::decode(&p.logos.get(0).unwrap().data).unwrap().into_rgb8().into_raw(), [90; 40 * 20 * 3]);
    }
    #[test]
    fn more_than_one_is_told() {
        let v = |b: Vec<u8>| vec![(0, png(), (40., 20.)), (place(2, false, 1), b, (40., 20.))];
        let o = from_xlsx(&xlsx(("&L&G", ""), Some(("&C&GPortada", "")), v(jpeg()))).unwrap();
        assert!(o.warnings.iter().any(|a| a.contains("imagen")), "{:?}", o.warnings);
        let l = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
        // The background is of all the pages.
        assert_eq!(l.sheets[0].print.logos.list.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 12]);
        assert_eq!(l.sheets[0].print.first.as_ref().unwrap().0, "&L&G&CPortada");
    }
    /// A picture that compresses to nothing, named by many sheets, is in memory once.
    #[test]
    fn the_same_in_many_sheets() {
        const N: usize = 300;
        let b = xlsx(("&L&G", ""), None, vec![(0, png(), (72., 30.))]);
        let mut q = Package::from_bytes(b).unwrap();
        let text = |q: &mut Package, p: &str| String::from_utf8(q.part(p).unwrap()).unwrap();
        let names: Vec<String> = q.names().map(String::from).collect();
        let media = names.iter().find(|n| n.starts_with("xl/media/")).unwrap().clone();
        let vml = names.iter().find(|n| n.to_lowercase().ends_with(".vml")).unwrap().clone();
        let mut big = png();
        big.resize(20 << 20, 0);
        q.set(&media, big);
        let sheet = text(&mut q, "xl/worksheets/sheet1.xml");
        let rels = text(&mut q, "xl/worksheets/_rels/sheet1.xml.rels");
        let drawing = text(&mut q, &vml);
        let drawing_rels = text(&mut q, &ooxml::parts::rels_path(&vml));
        let (mut list, mut wb, mut kinds) = (String::new(), String::new(), String::new());
        for i in 2..=N {
            q.set(&format!("xl/worksheets/sheet{i}.xml"), sheet.clone().into_bytes());
            // Each one with its drawing, at a size of its own.
            let own = format!("xl/drawings/own{i}.vml");
            q.set(&own, drawing.replace("72pt", &format!("{}pt", 72 + i)).replace("72.00pt", &format!("{}pt", 72 + i)).into_bytes());
            q.set(&ooxml::parts::rels_path(&own), drawing_rels.clone().into_bytes());
            // As the relationship writes it: those of the package are in lower case.
            let end = rels.find(".vml").unwrap() + 4;
            let name = &rels[rels[..end].rfind('/').unwrap() + 1..end];
            q.set(&format!("xl/worksheets/_rels/sheet{i}.xml.rels"), rels.replace(name, &format!("own{i}.vml")).into_bytes());
            let _ = write!(list, "<sheet name=\"H{i}\" sheetId=\"{}\" r:id=\"own{i}\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"/>", i + 50);
            let _ = write!(wb, "<Relationship Id=\"own{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>");
            let _ = write!(kinds, "<Override PartName=\"/xl/worksheets/sheet{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>");
        }
        for (p, end, more) in [("xl/workbook.xml", "</sheets>", list), ("xl/_rels/workbook.xml.rels", "</Relationships>", wb), ("[Content_Types].xml", "</Types>", kinds)] {
            let s = text(&mut q, p).replace(end, &(more + end));
            q.set(p, s.into_bytes());
        }
        let b = q.write().unwrap();
        assert!(b.len() < 2 << 20, "{}", b.len());
        let l = workbook(&b);
        let first = l.sheets[0].print.logos.get(0).unwrap().data.clone();
        assert!(l.sheets.len() == N && first.len() == 20 << 20);
        assert!(l.sheets.iter().all(|h| h.print.logos.get(0).is_some_and(|x| Arc::ptr_eq(&x.data, &first))));
        drop(l);
        // In an ODS each size is a file: only those that fit, and it is said.
        let o = from_xlsx(&b).unwrap();
        assert!(o.warnings.iter().any(|a| a.contains("ocupan demasiado")), "{:?}", o.warnings);
        let n = Package::from_bytes(o.bytes).unwrap().names().filter(|n| n.starts_with("pictures/") || n.starts_with("Pictures/")).count();
        assert!((2..=12).contains(&n), "{n}");
    }
    #[test]
    fn odd_pictures() {
        // Cut anywhere, neither panics.
        for b in [png(), jpeg()] {
            for n in 0..b.len() {
                let _ = with_size(&b[..n], (10., 10.));
            }
            let (b, _) = with_size(&with_size(&b, (10., 10.)).unwrap().0, (72., 72.)).unwrap();
            assert!(seen(&b).is_some_and(|d| (d.0 - 72.).abs() < 1.5 && (d.1 - 72.).abs() < 1.5));
        }
        // Without a resolution it is small, as in LibreOffice.
        assert_eq!(seen(&png()).map(|d| d.0.round()), Some(8.));
        assert_eq!(with_logo("a&Rb && &P", 2), "&Ca&R&Gb && &P");
        assert_eq!(with_logo("", 0), "&L&G");
    }
}
