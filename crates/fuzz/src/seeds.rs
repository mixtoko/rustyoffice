//! Valid starting inputs for each target, made in code with the suite's own writers (or by
//! hand, as small as possible), plus the few small test files the repository already has.
//! Never the user's documents.
use crate::mutate::rezip;

/// The password of every encrypted seed.
pub const PASSWORD: &str = "fuzz";

fn z(parts: &[(&str, String)]) -> Vec<u8> {
    let v: Vec<(String, Vec<u8>)> = parts.iter().map(|(n, s)| (n.to_string(), s.clone().into_bytes())).collect();
    rezip(&v, true)
}

const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";

fn rels(v: &[(&str, &str, &str)]) -> String {
    let mut s = format!("{X}<Relationships xmlns=\"{PKG}\">");
    for (id, kind, target) in v {
        s += &format!("<Relationship Id=\"{id}\" Type=\"{R}/{kind}\" Target=\"{target}\"/>");
    }
    s + "</Relationships>"
}

fn types(over: &[(&str, &str)]) -> String {
    let mut s = format!("{X}<Types xmlns=\"{CT}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    for (p, t) in over {
        s += &format!("<Override PartName=\"/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.{t}\"/>");
    }
    s + "</Types>"
}

/// Photos taken with the camera on its side, with every kind of EXIF data and each way of storing them.
pub fn pictures() -> Vec<Vec<u8>> {
    use render::image_write;
    let px: Vec<u8> = (0..40 * 24 * 3u32).map(|i| (i % 120 * 2 + i / 120 * 3) as u8).collect();
    let rgb = image::ExtendedColorType::Rgb8;
    let exif = |o: u8| [&b"II\x2A\0\x08\0\0\0\x02\0\x00\x01\x03\0\x01\0\0\0\x28\0\0\0\x12\x01\x03\0\x01\0\0\0"[..], &[o, 0, 0, 0, 0, 0, 0, 0]].concat();
    let in_jpeg = |j: Vec<u8>, o: u8| [&j[..2], b"\xFF\xE1\0\x2E", b"Exif\0\0", &exif(o), &j[2..]].concat();
    // The length of the segment: itself, the mark and the data.
    assert_eq!(exif(1).len() + 8, 0x2E);
    let jpeg = image_write::jpeg(&px, 40, 24, rgb, 85).unwrap_or_default();
    let grey = image_write::jpeg(&px[..40 * 24], 40, 24, image::ExtendedColorType::L8, 85).unwrap_or_default();
    let mut png = image_write::png(&px, 40, 24, rgb).unwrap_or_default();
    // Its checksum is right, or the decoder would not go on.
    let mut c = [&b"eXIf"[..], &exif(8)].concat();
    let crc = !c.iter().fold(!0u32, |r, b| (0..8).fold(r ^ *b as u32, |r, _| (r >> 1) ^ if r & 1 == 1 { 0xEDB8_8320 } else { 0 }));
    c.splice(0..0, (exif(8).len() as u32).to_be_bytes());
    c.extend(crc.to_be_bytes());
    png.splice(33..33, c);
    let mut v: Vec<Vec<u8>> = (2..=8).map(|o| in_jpeg(jpeg.clone(), o)).collect();
    v.extend([in_jpeg(grey, 6), png, include_bytes!("../../render/tests/photo_on_its_side.jpg").to_vec()]);
    v
}

/// Copied shapes: some with a picture, and charts with their workbooks.
pub fn clipboard() -> Vec<Vec<u8>> {
    use ooxml::chart::{carry, preset};
    use presentation::edit::{ClippedChart, Editor};
    let mut v = vec![];
    for k in 0..preset::COUNT {
        let g = preset::sample(k, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        if let Ok((xml, book)) = carry::detached(None, &g, &Default::default()) {
            let mut b = ClippedChart { xml, book, size: (300., 200.), description: Some("x".into()) }.bytes();
            if k % 3 == 0 {
                let mut g = g;
                ooxml::chart::link::name_book(&mut g, "a b.xlsx", "x");
                ClippedChart::add_link(&mut b, "file:///a%20b.xlsx", &ooxml::chart::link::part(None, &g, &Default::default()));
            }
            v.push(b);
        }
    }
    v.push(b"<html xmlns:x='urn:schemas-microsoft-com:office:excel'><head><meta name=ProgId content=Excel.Sheet><style><!--table {mso-x:'\\,';} @page{margin:1in} td, th {font-size:11.0pt; font-family:Calibri; color:windowtext; text-align:general;} .xl65 {font-weight:700; background:yellow; border:.5pt solid windowtext;} td.xl66,.xl67 {border-top:none; border-left:1.0pt dashed red; text-align:right; color:#c00!important;} /* x */ tr.r{background:#ddd}--></style></head><body><table width=192><col width=64 span=2><col style='width:48pt'><!--StartFragment--><tr><td class=xl65 rowspan=2>a</td><td class='xl66 xl67'>1,5</td><td colspan=2>b</td></tr><tr class=r><td class=xl67 style='color:lime;border:2px double'>c</td><td><table><tr><td>d</table></td></tr><!--EndFragment--></table></body></html>".to_vec());
    v.push(b"<style>body{font:italic bold 12pt/1.5 Arial, serif;color:rgb(51, 51, 51)} h2,p.c{text-align:center;font-size:18pt} .b{font-weight:600;background-color:rgba(255,255,0,.5)} div p{color:red} a:hover{x:y}</style><h2>a</h2><p class=c>b <span class='b x' style='font-family:Georgia'>c</span></p><div align=right class=c><p>d<p>e<ul class=b><li>f<li class=c>g</ul></div><table border=1><tr><th class=c>h<td width=50%>i</table>".to_vec());
    let mut e = Editor::blank();
    let picture = pictures().swap_remove(0);
    if let (Ok(a), Ok(b)) = (e.insert_shape(0, 0, [10., 10., 90., 50.]), e.insert_image(0, picture, "jpg", 40, 24)) {
        let c = e.copy(0, &[(a, [10., 10., 90., 50.]), (b, [0., 0., 40., 24.])]).and_then(|c| e.clip_bytes(0, &c));
        v.extend(c);
        // A group with a chart, and the same as a sheet gives it.
        let g = preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let chart = carry::detached(None, &g, &Default::default());
        let group = chart.map_err(|e| e.to_string()).and_then(|(_, book)| {
            let k = e.insert_chart(0, &g, book, &mut Default::default())?;
            let k = e.group_shapes(0, &[(a, [10., 10., 90., 50.]), (k, [100., 80., 300., 200.])])?;
            let c = e.copy(0, &[(k, [10., 10., 390., 270.])])?;
            e.clip_bytes(0, &c)
        });
        if let Ok(b) = group {
            if let Some(s) = presentation::edit::Editor::clip_as_drawing(&b).ok().and_then(|q| odf::slides::to_sheet::for_sheet(&q).ok()) {
                let charts = s.references.into_iter().filter_map(|(id, r)| if let odf::slides::to_sheet::Reference::Chart(xml, book) = r { Some((id, xml, book)) } else { None }).collect();
                v.extend(presentation::edit::SheetShape { xml: s.xml, pictures: vec![], links: vec![], charts, size: (390., 270.) }.bytes(None));
            }
            v.push(b);
        }
    }
    v
}

/// Metafiles: one with EMF+ records, and an EMF and a WMF with a record of every kind.
pub fn metafiles() -> Vec<Vec<u8>> {
    // Small numbers mean something wherever they fall: coordinates, counts, objects, places of
    // a bitmap inside the record.
    const N: [u32; 12] = [1, 10, 90, 2, 60, 40, 3, 0, 5, 30, 1, 80];
    let words = |k: u32, n: u32| (0..n).flat_map(move |i| N[((i * 5 + k) % 12) as usize].to_le_bytes()).collect::<Vec<u8>>();
    let dib = |b: &mut Vec<u8>| {
        [40u32, 2, 2, 24 << 16 | 1, 0, 0, 0, 0, 0, 0].iter().for_each(|v| b.extend_from_slice(&v.to_le_bytes()));
        b.extend_from_slice(&[0, 0, 255, 255, 0, 0, 0, 0, 0, 255, 0, 9, 9, 9, 0, 0]);
    };
    let mut emf = vec![];
    for v in [1u32, 108, 0, 0, 100, 100, 0, 0, 2646, 2646, 0x464D_4520, 0x10000, 0, 0, 1, 0, 0, 0, 960, 960, 254, 254, 0, 0, 0, 0, 0] {
        emf.extend_from_slice(&v.to_le_bytes());
    }
    for k in (2..=122u32).filter(|k| *k != 14 && *k != 70) {
        let mut d = words(k, 26);
        let mut set = |at: usize, v: u32| d[at - 8..at - 4].copy_from_slice(&v.to_le_bytes());
        // The bitmaps of the records that have one go after the rest.
        match k {
            76..=79 | 114 | 116 => [(40, 0xCC_0020), (84, 112), (92, 152)].iter().for_each(|(a, v)| set(*a, *v)),
            80 | 81 => [(48, 112), (56, 152), (68, 0xCC_0020)].iter().for_each(|(a, v)| set(*a, *v)),
            93 | 94 => [(16, 112), (24, 152)].iter().for_each(|(a, v)| set(*a, *v)),
            _ => {}
        }
        dib(&mut d);
        emf.extend_from_slice(&k.to_le_bytes());
        emf.extend_from_slice(&(8 + d.len() as u32).to_le_bytes());
        emf.extend_from_slice(&d);
    }
    let mut wmf: Vec<u8> = [0xCDD7u16, 0x9AC6, 0, 0, 0, 100, 100, 96, 0, 0, 0, 1, 9, 0x300, 0, 0, 10, 0, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
    for f in [
        0x20Bu16, 0x20C, 0x2FA, 0x2FB, 0x2FC, 0x142, 0x6FF, 0x12D, 0x1E, 0x102, 0x104, 0x12E, 0x201, 0x209, 0x20F, 0x410, 0x213, 0x214, 0x416, 0x12C, 0x228, 0x12B, 0x418, 0x41B, 0x61C, 0x817, 0x81A, 0x830, 0x324,
        0x325, 0x538, 0x41F, 0x61D, 0x521, 0xA32, 0xF43, 0xB41, 0x940, 0xD33, 0x127, 0x1F0, 0x1F9, 0xF7,
    ] {
        let mut d: Vec<u8> = words(f as u32, 11).chunks(4).flat_map(|c| [c[0], 0]).collect();
        match f {
            0x142 => d.truncate(4),
            0x940 => d.truncate(16),
            0xD33 => d.truncate(18),
            0xB41 => d.truncate(20),
            _ => {}
        }
        dib(&mut d);
        wmf.extend_from_slice(&(3 + d.len() as u32 / 2).to_le_bytes());
        wmf.extend_from_slice(&f.to_le_bytes());
        wmf.extend_from_slice(&d);
    }
    vec![include_bytes!("../seeds/plus.emf").to_vec(), emf, wmf]
}

pub fn svg() -> Vec<Vec<u8>> {
    vec![
        include_bytes!("../seeds/shapes.svg").to_vec(),
        include_bytes!("../seeds/paths.svg").to_vec(),
        br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100"><style>.t{font-family:Liberation Serif;font-size:1.2em}</style><text class="t" x="100" y="20" text-anchor="middle" text-decoration="underline">Solar <tspan font-weight="bold" font-style="italic" fill="red" dy="-.3em">wind</tspan> and<tspan x="100" dy="1.5em" xml:space="preserve">  two  </tspan></text><text transform="rotate(-90 20 50) scale(2)" x="20 30" y="50" font-size="50%" fill="none" stroke="blue" opacity=".5">Up</text></svg>"##.to_vec(),
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-5 -5 10 10"><g transform="rotate(45)"><g transform="scale(2 .5)"><rect x="-1" y="-1" width="2" height="2" style="fill:red;stroke:#000;stroke-width:.1"/></g></g><circle r="3" fill="none" stroke="blue"/></svg>"#.to_vec(),
        br#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd"><svg:svg xmlns:svg="http://www.w3.org/2000/svg" width="3in" height="2cm"><svg:path d="M0 0 A1 1 0 0 0 0 0 a0 0 0 1 1 5 5"/><svg:polygon points="1 2 3"/></svg:svg>"#.to_vec(),
    ]
}

pub fn plain() -> Vec<Vec<u8>> {
    let mut windows = b"a\xF1o\r\n\x80 5\t\r\n".to_vec();
    windows.extend(b"x\x0cy");
    vec![
        format!("<html>{}<table><caption>a<b>b</caption><tr><td>1</table>", "<table id=a><caption></table>".repeat(40)).into_bytes(),
        format!("<r><d a='{}'><b/>{}</d><d/></r>", "x".repeat(3000), "<i/>".repeat(60)).into_bytes(),
        b"<?xml version='1.0' encoding='UTF-8'?><!DOCTYPE shop SYSTEM 'x.dtd'><shop xmlns:x='u' x:a='1'><day date='2026-03-05'><sale id='007'><item>T &amp; c</item><price cur='EUR'>1.5</price><paid>true</paid></sale><sale id='008'><item><![CDATA[<b>]]></item><tag>a</tag><tag>b</tag></sale></day><!-- c --><day date='2026-03-06'><sale id='009'><at>2026-03-06T10:30:00</at></sale></day></shop>".to_vec(),
        b"<html><table><tr><td>a</table><table id='t'><caption>c <b>d</b></caption><tr><th>e<th colspan=2>f<tr><td rowspan=2>01/02/2026<td>1,5<td sdval='2.5'>x<tr><td><table id='t'><tr><td>g</table></table></html>".to_vec(),
        // Cells copied from a spreadsheet: their looks are in a style sheet, by class.
        b"<html xmlns:x='urn:schemas-microsoft-com:office:excel'><head><style><!--table {mso-displayed-decimal-separator:'\\,';} .xl65 {border:.5pt solid windowtext; background:#D9E1F2; mso-pattern:black none; font-weight:700; text-align:center;} td {padding-top:1px; font-size:11.0pt; font-family:Calibri, sans-serif;} --></style></head><body><table border=0 width=192 style='border-collapse:collapse;width:144pt'><col width=64 span=2 style='width:48pt'><col width=1e9><!--StartFragment--><tr height=20><td class=xl65 height=20 width=64>a</td><td class=xl65 colspan=2>b</td></tr><tr><td rowspan=2 align=right x:num>1,5</td><td>c</td></tr><tr><td class='xl65 x'>d</td></tr><!--EndFragment--></table></body></html>".to_vec(),
        windows,
        b"\xFF\xFEh\0o\0\n\0".to_vec(),
        "Fecha;Importe;IVA;Hora\n01/02/2026;1.234,50 \u{20ac};21%;8:30\n2026-02-03;-5;\"a;\"\"b\"\"\n\";10:15:20\n".into(),
        "0001  Ana    20261231   1.234,50-\n0002  Eva    20260105      (7,25)\n0003         2026-02-14T08:30Z   007\n".into(),
        b"---\ntitle: x\n---\n# One\n\nTwo\n===\n\ntext *a **b*** ~~c~~ `d` [e](f \"g\") [h][i] ![j](k.png) <u>l</u> $m$ &amp; https://x.es [^1]\n\n- a\n  1. b\n\n     c\n- [x] d\n\n> q\n> > r\n\n```rust\nfn\n```\n\n    code\n\n| a | b |\n|:-:|--:|\n| 1 | 2 \\| 3 |\n\n***\n<div>\nx\n</div>\n\n[i]: https://y.es\n[^1]: note\n".to_vec(),
        b"<!DOCTYPE html><html><head><meta charset='iso-8859-1'><style>p{}</style></head><body><h1 class=a>T</h1><p style='text-align:center;font-weight:bold'>a <b>b<i>c</b></i> <a href='d.html'>d</a><br>e<img src=x><ruby>f<rp>(</rp><rt style=font-size:5pt>g</rt>h<rt>i</ruby></p><ul><li>f<ol start=3><li>g</ol></ul><blockquote><pre><code class=language-c>h &lt; i\n</code></pre></blockquote><table><caption>j</caption><tr><th colspan=2>k<tr><td rowspan=2>l<td><p>m<p>n<tr><td><table><tr><td>o</table></table><script>if(a<b){}</script><dl><dt>p<dd>q</dl><p>s <math display='block'><semantics><mfrac><mi>a</mi><msqrt><mn>2</mn></msqrt></mfrac><annotation encoding='StarMath 5.0'>a over sqrt 2</annotation></semantics></math> t<math><mi>u</math><hr><!-- r --><p>v <!--[if gte msEquation 12]><m:oMath><m:f><m:num><i><m:r>w</m:r></i></m:num><m:den><m:r><m:rPr><m:sty m:val=\"p\"/></m:rPr>&#945;</m:r></m:den></m:f></m:oMath><![endif]--><![if !msEquation]><span><![if !vml]><img src=y>w<![endif]></span><![endif]> x <nobr aria-hidden=true>y</nobr><span class=MJX_Assistive_MathML><math><mi>y</mi></math></span></p></body></html>".to_vec(),
    ]
}

/// A small plain DOCX, to encrypt.
fn plain_docx() -> Vec<u8> {
    z(&[
        ("[Content_Types].xml", types(&[("word/document.xml", "wordprocessingml.document.main+xml")])),
        ("_rels/.rels", rels(&[("rId1", "officeDocument", "word/document.xml")])),
        ("word/document.xml", format!("{X}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p><w:r><w:t>secreto</w:t></w:r></w:p></w:body></w:document>")),
    ])
}

/// A small plain ODT, to encrypt.
fn plain_odt() -> Vec<u8> {
    let o = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"";
    z(&[
        ("mimetype", "application/vnd.oasis.opendocument.text".into()),
        ("content.xml", format!("{X}<office:document-content {o} office:version=\"1.3\"><office:body><office:text><text:p>secreto</text:p></office:text></office:body></office:document-content>")),
        ("styles.xml", format!("{X}<office:document-styles {o} office:version=\"1.3\"/>")),
        ("Thumbnails/thumbnail.png", "png".into()),
        (
            "META-INF/manifest.xml",
            format!("{X}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>"),
        ),
    ])
}

/// Encrypted files with the work factors turned down, so that each input costs little, and a
/// Standard-encrypted file from LibreOffice (its 50,000 rounds are fixed by the format).
pub fn encryption() -> Vec<Vec<u8>> {
    use encryption::{odf, office};
    let mut v = vec![];
    if let Ok(b) = office::encrypt_with_spin(&plain_docx(), PASSWORD, 3) {
        v.push(b);
    }
    if let Ok(b) = odf::encrypt_with_cost(&plain_odt(), PASSWORD, odf::Scheme::PerEntry, 3, (1, 8, 1)) {
        v.push(b);
    }
    if let Ok(b) = odf::encrypt_with_cost(&plain_odt(), PASSWORD, odf::Scheme::WholePackage, 3, (1, 8, 1)) {
        v.push(b);
    }
    v.push(include_bytes!("../../encryption/tests/fixtures/standard_libreoffice.docx").to_vec());
    v.extend(legacy_encrypted());
    // Not encrypted: password to modify.
    macro_rules! modify {
        ($($n:literal),*) => { $(v.push(include_bytes!(concat!("../../encryption/tests/fixtures/modify/password.", $n)).to_vec());)* };
    }
    modify!("docx", "xlsx", "pptx", "odt", "ods", "xls");
    v
}

/// The legacy test files with each kind of encryption they can have.
fn legacy_encrypted() -> Vec<Vec<u8>> {
    use encryption::legacy::writer::{protect, Scheme};
    let doc: &[u8] = include_bytes!("../../binary/tests/fixtures/mixed.doc");
    let xls: &[u8] = include_bytes!("../../binary/tests/fixtures/mixed.xls");
    let ppt: &[u8] = include_bytes!("../../binary/tests/fixtures/mixed.ppt");
    let mut v = vec![];
    for scheme in [Scheme::Xor, Scheme::Binary, Scheme::Api(128)] {
        v.extend([doc, xls, ppt].into_iter().filter_map(|b| protect(b, scheme, PASSWORD)));
    }
    v.extend(encryption::legacy::writer::ppt_to_modify(ppt, PASSWORD));
    v
}

/// Two slides with nearly the same things, that come in with Morph.
fn morph() -> Option<Vec<u8>> {
    use presentation::edit::{BodyPos, Editor};
    use presentation::transition::{By, Direction, Kind, Transition};
    let mut e = Editor::blank();
    let start = BodyPos::default();
    let boxes = [0, 1, 2, 3].map(|k| [40. + 150. * k as f32, 200., 120., 80.]);
    let ids: Vec<u32> = boxes.iter().enumerate().filter_map(|(k, b)| e.insert_shape(0, k, *b).ok()).collect();
    for (k, id) in ids.iter().enumerate().take(2) {
        e.write(0, *id, 0, start, start, ["some words", "words of others"][k], &[]).ok()?;
    }
    let i = e.duplicate(0).ok()?;
    let now: Vec<(u32, [f32; 4])> = e.draw(i, &mut render::Fonts::default()).ok()?.1.iter().filter(|f| f.placeholder.is_none()).map(|f| (f.id, f.bbox)).collect();
    let moved: Vec<(u32, [f32; 4])> = now.iter().map(|(id, b)| (*id, [b[1], b[0] / 2., b[3] * 2., b[2]])).collect();
    e.set_boxes(i, &moved).ok()?;
    e.rotate_shapes(i, &[(moved.first()?.0, moved[0].1, 40.)]).ok()?;
    e.flip_shapes(i, &[moved.last()?.0], true).ok()?;
    e.set_transition(i, Transition { kind: Kind::Morph(By::Word), dir: Direction::Left, ms: 2000 }).ok()?;
    e.bytes().ok()
}
/// Every animation effect the editor writes, with starts, delays, lengths and transitions, as
/// PPTX and as ODP, plus the test files of `odf`.
pub fn slides() -> Vec<Vec<u8>> {
    use presentation::anim::options::{Options, Repeat, TextBy};
    use presentation::animation::{Effect, Start};
    use presentation::edit::Editor;
    use presentation::transition::{Direction, Kind, Transition};
    let mut v = vec![];
    let mut e = Editor::blank();
    let effects = [
        (Effect::Appear, false),
        (Effect::Fade, false),
        (Effect::FlyIn(Direction::Left), false),
        (Effect::Wipe(Direction::Up), false),
        (Effect::Zoom, false),
        (Effect::Pulse, false),
        (Effect::Rotate, false),
        (Effect::MotionPath(250, -100), false),
        (Effect::Fade, true),
        (Effect::Wipe(Direction::Down), true),
        (Effect::Path(1), false),
    ];
    use presentation::anim::presets as p;
    let more = p::IN_OUTS.iter().map(|x| p::first_choice(p::in_out(x.0, 0)));
    let more = more.flat_map(|x| [(x, false), (x, true)]).chain(p::EMPHASES.iter().map(|x| (p::first_choice(p::emphasis(x.0, 0)), false)));
    for (k, (ef, output)) in effects.into_iter().chain(more).enumerate() {
        if let Ok(id) = e.insert_shape(0, k % 5, [20. + (k % 5) as f32 * 95., 60. + (k / 5 % 4) as f32 * 120., 80., 60.]) {
            let _ = e.set_effect(0, &[id], Some((ef, output)));
        }
    }
    let _ = e.set_animation_start(0, 2, Start::WithPrevious);
    let _ = e.set_animation_start(0, 3, Start::AfterPrevious);
    let _ = e.set_animation_timing(0, 4, 500, Some(1500));
    let options = |repeat, text| Options { repeat, text, gap: 20, smooth_end: true, ..Default::default() };
    let _ = e.set_animation_options(0, 1, &options(Repeat::UntilClick, TextBy::Letter));
    let _ = e.set_animation_options(0, 5, &options(Repeat::Times(2500), TextBy::Word));
    let mut wav = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x08\0\0\0".to_vec();
    wav.extend([128; 8]);
    let _ = e.set_animation_sound(0, 1, Some((wav.clone(), "a.wav".into())));
    let _ = e.set_transition_sound(&[0], Some((wav, "b.wav".into())));
    let _ = e.set_transition(0, Transition { kind: Kind::Push, dir: Direction::Up, ms: 700 });
    if let Ok(i) = e.new_slide(Some(0), 1) {
        let _ = e.set_transition(i, Transition { kind: Kind::Dissolve, dir: Direction::Left, ms: 300 });
        if let Ok(id) = e.insert_text_box(i, [10., 10., 200., 50.]) {
            let _ = e.set_effect(i, &[id], Some((Effect::FlyIn(Direction::Down), false)));
        }
    }
    // Equations among letters, on their own and turned.
    if let Ok(i) = e.new_slide(Some(0), 1) {
        let f = presentation::equation::read_syntax("{-b +- sqrt{b^2 - 4 a c}} over {2 a} = sum from{i=1} to{n} matrix{x_i # 1 ## 0 # y}");
        let start = presentation::edit::BodyPos::default();
        if let Ok(id) = e.insert_text_box(i, [10., 10., 400., 50.]) {
            if let Ok((body, at)) = e.write(i, id, 0, start, start, "Area ", &[]) {
                let _ = e.insert_equation(i, id, body, at, at, &f, &[]);
                let _ = e.write(i, id, body, start, start, "The ", &[]);
            }
            let _ = e.rotate_shapes(i, &[(id, [10., 10., 400., 50.], 30.)]);
        }
        let _ = e.insert_equation_box(i, &f, &mut render::Fonts::default());
    }
    // A group in a group, turned and flipped.
    if let Ok(i) = e.new_slide(Some(0), 1) {
        let boxes = [[100., 100., 80., 40.], [260., 180., 60., 90.], [400., 90., 50., 50.]];
        let ids: Vec<u32> = boxes.iter().filter_map(|b| e.insert_shape(i, 0, *b).ok()).collect();
        if let [a, b, c] = ids[..] {
            if let Ok(g) = e.group_shapes(i, &[(a, boxes[0]), (b, boxes[1])]) {
                let _ = e.rotate_shapes(i, &[(g, [100., 100., 220., 170.], 30.)]);
                if let Ok(g) = e.group_shapes(i, &[(g, [100., 100., 220., 170.]), (c, boxes[2])]) {
                    let _ = e.flip_shapes(i, &[g], true);
                }
            }
        }
    }
    if let Ok(pptx) = e.bytes() {
        if let Ok(odp) = odf::slides::from_pptx(&pptx) {
            v.push(odp.bytes);
        }
        v.push(pptx);
    }
    let own = masters().expect("the seed of the masters of notes and handouts");
    v.push(odf::slides::from_pptx(&own).expect("and as ODP").bytes);
    v.push(own);
    // A drawing with a font inside, as ODG and as PPTX.
    use pdf_import::hostile::{embedded_font, squares, EMBEDDED};
    if let Ok(c) = pdf_import::to_odg(embedded_font(&squares(12), "FontFile2", "", EMBEDDED), None, &Default::default()) {
        if let Ok(p) = odf::slides::to_pptx(&c.odg) {
            v.push(p.bytes);
        }
        v.push(c.odg);
    }
    v.extend(pdf_import::hostile::drawings(16).into_iter().map(|d| d.1));
    v.extend(fontwork_slides());
    let own = point_only();
    v.extend(own.iter().filter_map(|b| odf::slides::from_pptx(b).ok()).map(|c| c.bytes));
    v.extend(own);
    v.extend(conversations());
    v.push(include_bytes!("../../odf/tests/fixtures/slides.odp").to_vec());
    v.push(include_bytes!("../../odf/tests/fixtures/slides.pptx").to_vec());
    v.extend(morph());
    v
}

/// Comments with answers in a slide and in its copy: as they are written here, in ODP, and with
/// identifiers that are repeated or of nobody.
fn conversations() -> Vec<Vec<u8>> {
    let more = |b: Vec<u8>, changes: &[(&str, &dyn Fn(String) -> String)]| {
        let mut q = ooxml::Package::from_bytes(b).ok()?;
        for (part, f) in changes {
            let s = q.part(part).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
            q.set(part, f(s).into_bytes());
        }
        q.write().ok()
    };
    let authors = "<p188:authorLst xmlns:p188=\"http://schemas.microsoft.com/office/powerpoint/2018/8/main\"/>";
    let b = presentation::edit::Editor::blank().bytes().ok().and_then(|b| {
        more(b, &[
            ("ppt/authors.xml", &|_| authors.into()),
            ("ppt/_rels/presentation.xml.rels", &|s| s.replace("</Relationships>", "<Relationship Id=\"rId90\" Type=\"http://schemas.microsoft.com/office/2018/10/relationships/authors\" Target=\"authors.xml\"/></Relationships>")),
            ("[Content_Types].xml", &|s| s.replace("</Types>", "<Override PartName=\"/ppt/authors.xml\" ContentType=\"application/vnd.ms-powerpoint.authors+xml\"/></Types>")),
        ])
    });
    let Some(mut e) = b.and_then(|b| presentation::edit::Editor::new(b).ok()) else { return vec![] };
    let _ = e.add_comment(0, "Eva <&>", "One\nand two", (20., 30.));
    let _ = (e.reply_comment(0, 0, "Ana", "Yes"), e.reply_comment(0, 0, "", "No"), e.resolve_comment(0, 0, true));
    let _ = (e.add_comment(0, "Ana", "Another", (0., 0.)), e.duplicate(0));
    let Ok(pptx) = e.bytes() else { return vec![] };
    let Some(part) = ooxml::Package::from_bytes(pptx.clone()).ok().and_then(|q| q.names().find(|n| n.starts_with("ppt/comments/")).map(String::from)) else { return vec![] };
    let id = |s: &str, k: usize| s.split(" id=\"").nth(k).and_then(|x| x.split('"').next()).unwrap_or("").to_string();
    let same = more(pptx.clone(), &[(&part, &|s| s.replace(&id(&s, 2), &id(&s, 1)))]);
    let nobody = more(pptx.clone(), &[(&part, &|s| s.replace("authorId=\"{", "authorId=\"{0"))]);
    let odp = odf::slides::from_pptx(&pptx).ok().map(|c| c.bytes);
    odp.into_iter().chain([pptx]).chain(same).chain(nobody).collect()
}

/// Named cell styles, cell formats based on them, a split window, frozen panes; as XLSX and
/// as ODS (through the suite's own writer), plus the test file of `binary`.
pub fn sheets() -> Vec<Vec<u8>> {
    let m = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let styles = format!(
        "{X}<styleSheet xmlns=\"{m}\"><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"0.00%\"/></numFmts>\
<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"15\"/><color theme=\"3\"/><name val=\"Calibri\"/></font></fonts>\
<fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFC6EFCE\"/></patternFill></fill></fills>\
<borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border><border><bottom style=\"thick\"><color theme=\"4\"/></bottom></border></borders>\
<cellStyleXfs count=\"3\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"1\" applyFont=\"1\" applyBorder=\"1\"/><xf numFmtId=\"0\" fontId=\"0\" fillId=\"2\" borderId=\"0\" applyFill=\"1\"/></cellStyleXfs>\
<cellXfs count=\"4\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"1\" xfId=\"1\"/><xf numFmtId=\"164\" fontId=\"0\" fillId=\"2\" borderId=\"0\" xfId=\"2\" applyNumberFormat=\"1\"><alignment horizontal=\"center\" wrapText=\"1\" textRotation=\"45\" indent=\"2\"/></xf><xf numFmtId=\"14\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyProtection=\"1\"><protection locked=\"0\" hidden=\"1\"/></xf></cellXfs>\
<cellStyles count=\"3\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/><cellStyle name=\"Heading 1\" xfId=\"1\" builtinId=\"16\"/><cellStyle name=\"Mi estilo\" xfId=\"2\" customBuiltin=\"1\"/></cellStyles>\
<dxfs count=\"1\"><dxf><font><color rgb=\"FF9C0006\"/></font></dxf></dxfs></styleSheet>"
    );
    let cells = "<sheetData><row r=\"1\"><c r=\"A1\" s=\"1\" t=\"s\"><v>0</v></c><c r=\"B1\" s=\"2\"><v>0.25</v></c><c r=\"C1\" s=\"3\"><v>45000</v></c></row><row r=\"2\" ht=\"30\" customHeight=\"1\"><c r=\"A2\" t=\"s\"><v>1</v></c><c r=\"B2\" s=\"2\"><f>B1*2</f><v>0.5</v></c></row><row r=\"40\"><c r=\"Z40\" s=\"1\"><v>7</v></c></row></sheetData>";
    let sheet = |view: &str| format!("{X}<worksheet xmlns=\"{m}\" xmlns:r=\"{R}\"><dimension ref=\"A1:Z40\"/><sheetViews>{view}</sheetViews><sheetFormatPr defaultRowHeight=\"15\"/><cols><col min=\"1\" max=\"2\" width=\"18\" customWidth=\"1\"/></cols>{cells}<mergeCells count=\"1\"><mergeCell ref=\"C2:D3\"/></mergeCells></worksheet>");
    let split = "<sheetView tabSelected=\"1\" workbookViewId=\"0\"><pane xSplit=\"2400\" ySplit=\"1800\" topLeftCell=\"C5\" activePane=\"bottomRight\" state=\"split\"/><selection pane=\"topRight\"/><selection pane=\"bottomLeft\"/><selection pane=\"bottomRight\" activeCell=\"D6\" sqref=\"D6\"/></sheetView>";
    let frozen = "<sheetView workbookViewId=\"0\" zoomScale=\"150\"><pane xSplit=\"1\" ySplit=\"2\" topLeftCell=\"B3\" activePane=\"bottomRight\" state=\"frozen\"/></sheetView>";
    let only_rows = "<sheetView workbookViewId=\"0\"><pane ySplit=\"900\" topLeftCell=\"A4\" activePane=\"bottomLeft\" state=\"split\"/></sheetView>";
    let xlsx = z(&[
        (
            "[Content_Types].xml",
            types(&[
                ("xl/workbook.xml", "spreadsheetml.sheet.main+xml"),
                ("xl/worksheets/sheet1.xml", "spreadsheetml.worksheet+xml"),
                ("xl/worksheets/sheet2.xml", "spreadsheetml.worksheet+xml"),
                ("xl/worksheets/sheet3.xml", "spreadsheetml.worksheet+xml"),
                ("xl/styles.xml", "spreadsheetml.styles+xml"),
                ("xl/sharedStrings.xml", "spreadsheetml.sharedStrings+xml"),
            ]),
        ),
        ("_rels/.rels", rels(&[("rId1", "officeDocument", "xl/workbook.xml")])),
        ("xl/workbook.xml", format!("{X}<workbook xmlns=\"{m}\" xmlns:r=\"{R}\"><bookViews><workbookView activeTab=\"0\"/></bookViews><sheets><sheet name=\"Dividida\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Fija\" sheetId=\"2\" r:id=\"rId2\"/><sheet name=\"Filas\" sheetId=\"3\" r:id=\"rId3\"/></sheets></workbook>")),
        (
            "xl/_rels/workbook.xml.rels",
            rels(&[("rId1", "worksheet", "worksheets/sheet1.xml"), ("rId2", "worksheet", "worksheets/sheet2.xml"), ("rId3", "worksheet", "worksheets/sheet3.xml"), ("rId4", "styles", "styles.xml"), ("rId5", "sharedStrings", "sharedStrings.xml")]),
        ),
        ("xl/worksheets/sheet1.xml", sheet(split)),
        ("xl/worksheets/sheet2.xml", sheet(frozen)),
        ("xl/worksheets/sheet3.xml", sheet(only_rows)),
        ("xl/styles.xml", styles),
        ("xl/sharedStrings.xml", format!("{X}<sst xmlns=\"{m}\" count=\"2\" uniqueCount=\"2\"><si><t>Título</t></si><si><r><rPr><b/></rPr><t>rico</t></r></si></sst>")),
    ]);
    let mut v = vec![];
    if let Ok(ods) = odf::sheets::from_xlsx(&xlsx) {
        v.push(ods.bytes);
    }
    v.extend(only_of_excel(&xlsx));
    v.push(xlsx);
    v.extend(arrays());
    v.extend(tables());
    v.extend(odd_workbooks());
    v.extend(circles());
    v.extend(repeated_rows());
    v.extend(slicers());
    v.extend(cameras());
    v.extend(tracked());
    v.extend(threads());
    v.extend(grouped());
    v.extend(timeline());
    v.extend(links());
    v.extend(lists());
    v.extend(controls());
    v.extend(pivot_groups());
    v.extend(pivot_values());
    v.push(include_bytes!("../../binary/tests/fixtures/mixed.xlsx").to_vec());
    v.extend(of_libreoffice());
    v
}
/// The same workbook with what only Excel says, that its ODS keeps, and that ODS.
fn only_of_excel(b: &[u8]) -> Vec<Vec<u8>> {
    let make = || {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).ok()?;
        let changes: [(&str, &[(&str, &str)]); 3] = [
            (
                "xl/worksheets/sheet1.xml",
                &[
                    ("<dimension", "<sheetPr codeName=\"H\"><tabColor theme=\"4\" tint=\"0.4\"/></sheetPr><dimension"),
                    ("<mergeCells", "<protectedRanges><protectedRange sqref=\"A1\" name=\"P\"/></protectedRanges><autoFilter ref=\"A1:C9\"><filterColumn colId=\"0\" hiddenButton=\"1\"><filters><dateGroupItem year=\"2024\" dateTimeGrouping=\"year\"/></filters></filterColumn><filterColumn colId=\"1\"><iconFilter iconSet=\"3Arrows\" iconId=\"0\"/></filterColumn><sortState ref=\"A2:C9\"><sortCondition ref=\"B2:B9\"/></sortState></autoFilter><mergeCells"),
                    ("</worksheet>", "<conditionalFormatting sqref=\"A1:A9\"><cfRule type=\"colorScale\" priority=\"1\"><colorScale><cfvo type=\"min\"/><cfvo type=\"max\"/><color theme=\"5\"/><color rgb=\"FF00FF00\"/></colorScale></cfRule></conditionalFormatting><headerFooter scaleWithDoc=\"0\"><oddHeader>&amp;C&amp;O&amp;K04+040a</oddHeader></headerFooter><ignoredErrors><ignoredError sqref=\"A1\" evalError=\"1\"/></ignoredErrors></worksheet>"),
                ],
            ),
            ("xl/workbook.xml", &[("<bookViews>", "<fileSharing readOnlyRecommended=\"1\"/><workbookPr codeName=\"L\"/><bookViews>"), ("</workbook>", "<definedNames><definedName name=\"M\" function=\"1\" description=\"d\">1</definedName></definedNames><calcPr refMode=\"R1C1\"/></workbook>")]),
            (
                "xl/styles.xml",
                &[
                    ("<name val=\"Calibri\"/></font><font>", "<name val=\"Calibri\"/><family val=\"2\"/><scheme val=\"minor\"/></font><font>"),
                    ("patternType=\"solid\"><fgColor rgb=\"FFC6EFCE\"/>", "patternType=\"darkUp\"><fgColor theme=\"4\"/><bgColor rgb=\"FFC6EFCE\"/>"),
                    ("</styleSheet>", "<tableStyles count=\"1\" defaultTableStyle=\"T\"><tableStyle name=\"T\" count=\"1\"><tableStyleElement type=\"wholeTable\" dxfId=\"0\"/></tableStyle></tableStyles></styleSheet>"),
                ],
            ),
        ];
        for (n, all) in changes {
            let mut x = String::from_utf8(q.part(n).ok()?).ok()?;
            for (from, to) in all {
                debug_assert!(x.contains(from), "{from}");
                x = x.replacen(from, to, 1);
            }
            q.set(n, x.into_bytes());
        }
        q.write().ok()
    };
    let Some(xlsx) = make() else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).ok().map(|o| o.bytes);
    ods.into_iter().chain([xlsx]).collect()
}
/// Three sheets as LibreOffice writes them, with every attribute there is, also the false ones; and
/// the same with all of them selected.
fn of_libreoffice() -> Vec<Vec<u8>> {
    let one = include_bytes!("../fixtures/libreoffice_sheets.xlsx").to_vec();
    let mut q = ooxml::Package::from_bytes(one.clone()).expect("the workbook of LibreOffice is read");
    for n in 1..=3 {
        let part = format!("xl/worksheets/sheet{n}.xml");
        let x = String::from_utf8(q.part(&part).expect("it has three sheets")).expect("in UTF-8");
        q.set(&part, x.replace("tabSelected=\"false\"", "tabSelected=\"true\"").into_bytes());
    }
    vec![one, q.write().expect("it is written again")]
}

/// Formulas that fill their neighbours, others over a fixed range, and references to them.
fn arrays() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, Range, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let cells = [(0, 0, "3"), (1, 0, "1"), (2, 0, "2"), (0, 2, "=SEQUENCE(4,2)"), (0, 5, "=C1#*2"), (0, 8, "=SUM(F1#)+@A1:A3"), (6, 0, "=A1:A3+C1:C3"), (6, 2, "={1,2;3,4}")];
    let _ = e.write(&mut l, 0, cells.iter().map(|c| (c.0, c.1, c.2.to_string())).collect());
    let _ = e.write_array(&mut l, 0, Range { f0: 10, c0: 0, f1: 12, c1: 1 }, "=A1:A3*2");
    let Ok(xlsx) = e.bytes(&l) else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).map(|o| o.bytes);
    ods.into_iter().chain([xlsx]).collect()
}

/// Tables: styled, with a totals row and a filter, structured references of every form in their
/// cells and outside, and names that need escaping.
fn tables() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, Range, TableSettings, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let t = [["Mes", "Luz", "A [b] #c"], ["ene", "3", "1"], ["feb", "5", "2"], ["mar", "4", "6"]];
    let cells = |at: u32| t.iter().enumerate().flat_map(move |(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32 + at, t.to_string()))).collect::<Vec<_>>();
    let _ = e.write(&mut l, 0, cells(0));
    let _ = e.write(&mut l, 0, cells(6));
    for (c, style) in [(0, Some("TableStyleMedium2")), (6, Some("TableStyleDark5"))] {
        let _ = e.create_table(&mut l, 0, Range { f0: 0, c0: c, f1: 3, c1: c + 2 }, true, style);
    }
    let names = l.table_names();
    let Some(n) = names.first() else { return vec![] };
    let formulas = [
        (1, 3, "=[@Luz]*2".to_string()),
        (10, 0, format!("=SUM({n}[Luz])")),
        (11, 0, format!("=SUM({n}[[#Data],[Mes]:[Luz]])+COUNTA({n}[#Headers])")),
        (12, 0, format!("=SUM({n}[#All])+SUM({n}[[#Totals],[Luz]])")),
        (13, 0, format!("=SUM({n}[A '[b'] '#c])")),
        (14, 0, format!("=SUBTOTAL(109,{n}[Luz])+ROWS({n})")),
    ];
    let _ = e.write(&mut l, 0, formulas.into_iter().collect());
    if let Some(s) = l.sheets[0].tables.first().map(TableSettings::of) {
        let _ = e.set_table(&mut l, 0, 0, &TableSettings { totals: true, banded_columns: true, first_column: true, ..s });
    }
    let _ = e.filter_table_values(&mut l, 0, 1, 7, Some(vec!["3".into(), "4".into()]));
    let Ok(xlsx) = e.bytes(&l) else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).map(|o| o.bytes);
    ods.into_iter().chain([xlsx]).collect()
}

/// Rows that repeat, with gaps, texts, formulas and a table over them: they share their cells.
fn repeated_rows() -> Vec<Vec<u8>> {
    let o = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"";
    let number = "<table:table-cell office:value-type=\"float\" office:value=\"7\"/>";
    let cells = format!("{number}<table:table-cell table:number-columns-repeated=\"3\"/><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell>");
    let row = |n: u32, c: &str| format!("<table:table-row table:number-rows-repeated=\"{n}\">{c}</table:table-row>");
    let formula = format!("{number}<table:table-cell table:formula=\"of:=SUM([.$A$1:.$A$99])\" office:value-type=\"float\" office:value=\"1\"/>");
    let content = format!("{X}<office:document-content {o} office:version=\"1.3\"><office:body><office:spreadsheet><table:table table:name=\"H\">{}{}{}{}</table:table><table:database-ranges><table:database-range table:name=\"T\" table:target-range-address=\"H.A9:H.E30\"/></table:database-ranges></office:spreadsheet></office:body></office:document-content>", row(40, &cells), row(1, number), row(300, &cells), row(20, &formula));
    let ods = z(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet".into()), ("content.xml", content)]);
    let xlsx = odf::sheets::to_xlsx(&ods).map(|x| x.bytes);
    // Whole rows of the same, a thousand times: 4 kB that took half a gigabyte.
    let wide = row(3, "<table:table-cell office:value-type=\"string\" table:number-columns-repeated=\"404040\"><text:p>a</text:p></table:table-cell>").repeat(1000);
    let content = format!("{X}<office:document-content {o} office:version=\"1.3\"><office:body><office:spreadsheet><table:table table:name=\"H\">{wide}</table:table></office:spreadsheet></office:body></office:document-content>");
    let wide = z(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet".into()), ("content.xml", content)]);
    std::iter::once(ods).chain(xlsx).chain([wide]).collect()
}
/// Formulas that depend on themselves, to be repeated, computed by hand and by themselves; they
/// have no result, so they are computed on opening. As XLSX and ODS.
fn circles() -> Vec<Vec<u8>> {
    let f = |c: &str, t: &str| format!("<c r=\"{c}\"><f>{t}</f></c>");
    // A pair, one on its own, a text that grows, one between two circles and what depends on them.
    let rows = [
        ["A1-B2".to_string(), "B1/10".into(), "C1+1".into(), "D1&amp;\"x\"".into()],
        ["B1*0.1".into(), "C1+B1".into(), "(A2+D2)/2".into(), "C2/2".into()],
        ["SUM(A1:D2)".into(), "IF(C3&gt;5,B3,C3)".into(), "B3+1".into(), "LEN(D1)".into()],
    ];
    let cells: String = rows.iter().enumerate().map(|(i, r)| format!("<row r=\"{0}\">{1}</row>", i + 1, r.iter().zip(["B", "C", "D", "E"]).map(|(t, c)| f(&format!("{c}{}", i + 1), t)).collect::<String>())).collect();
    let cells = cells.replacen("<row r=\"1\">", "<row r=\"1\"><c r=\"A1\"><v>1000</v></c>", 1);
    let mut v = vec![];
    for calc in ["iterate=\"1\"", "calcMode=\"manual\" iterate=\"1\" iterateCount=\"32767\" iterateDelta=\"0\""] {
        let mut q = spreadsheet::blank::template("Uno");
        for (part, from, to) in [("xl/worksheets/sheet1.xml", "<sheetData/>", format!("<sheetData>{cells}</sheetData>")), ("xl/workbook.xml", "</sheets>", format!("</sheets><calcPr {calc}/>"))] {
            let Ok(s) = q.part(part) else { return vec![] };
            q.set(part, String::from_utf8_lossy(&s).replace(from, &to).into_bytes());
        }
        let Ok(x) = q.write() else { continue };
        v.push(x);
        let o = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\"";
        let own = [["[.A1]-[.B2]", "[.B1]/10", "[.C1]+1"], ["[.B1]*0.1", "([.A2]+[.D2])/2", "[.C2]/2"]];
        let rows: String = own.iter().enumerate().map(|(i, r)| {
            let first = if i == 0 { "<table:table-cell office:value-type=\"float\" office:value=\"1000\"/>" } else { "<table:table-cell/>" };
            format!("<table:table-row>{first}{}</table:table-row>", r.iter().map(|t| format!("<table:table-cell table:formula=\"of:={t}\"/>")).collect::<String>())
        }).collect();
        let steps = if calc.contains("32767") { "table:steps=\"32767\" table:maximum-difference=\"0\"" } else { "" };
        v.push(z(&[
            ("mimetype", "application/vnd.oasis.opendocument.spreadsheet".into()),
            ("content.xml", format!("{X}<office:document-content {o} office:version=\"1.3\"><office:body><office:spreadsheet><table:calculation-settings><table:iteration table:status=\"enable\" {steps}/></table:calculation-settings><table:table table:name=\"H\">{rows}</table:table></office:spreadsheet></office:body></office:document-content>")),
            ("settings.xml", format!("{X}<office:document-settings {o}><office:settings><config:config-item-set config:name=\"ooo:configuration-settings\"><config:config-item config:name=\"AutoCalculate\" config:type=\"boolean\">false</config:config-item></config:config-item-set></office:settings></office:document-settings>")),
        ]));
    }
    // Many columns of formulas, and a chain that reads them all.
    let first: String = (1..200u32).map(|c| f(&format!("{}1", spreadsheet::letters(c)), "1+1")).collect();
    let chain: String = (2..60).map(|r| format!("<row r=\"{r}\">{}</row>", f(&format!("A{r}"), &format!("SUM(1:1)+A{}", if r == 59 { 2 } else { r + 1 })))).collect();
    let mut q = spreadsheet::blank::template("Uno");
    for (part, from, to) in [("xl/worksheets/sheet1.xml", "<sheetData/>", format!("<sheetData><row r=\"1\">{first}</row>{chain}</sheetData>")), ("xl/workbook.xml", "</sheets>", "</sheets><calcPr iterate=\"1\"/>".into())] {
        let Ok(s) = q.part(part) else { return v };
        q.set(part, String::from_utf8_lossy(&s).replace(from, &to).into_bytes());
    }
    v.extend(q.write().ok());
    v
}

#[cfg(test)]
mod circle_tests {
    #[test]
    fn they_are_repeated_when_opened() {
        let v = super::circles();
        assert_eq!(v.len(), 5);
        for b in v.into_iter().take(4) {
            let ods = String::from_utf8_lossy(&b[..100.min(b.len())]).contains("opendocument");
            let x = if ods { odf::sheets::to_xlsx(&b).unwrap().bytes } else { b };
            let l = spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(x).unwrap(), &mut |_| {}).unwrap();
            assert!(l.calculation.iterate);
            let n = l.visible(&l.sheets[0], 0, 1);
            assert!(n.starts_with("909"), "{n}");
        }
    }
}
/// Workbooks that once hung or stopped the program: an ODS with sheets, columns of a table and
/// ranges that repeat their name, one of these written backwards; and an XLSX with the same sheet
/// twice in the list and turned letters taller than a row.
fn odd_workbooks() -> Vec<Vec<u8>> {
    let o = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"";
    let cell = "<table:table-cell office:value-type=\"string\" table:number-columns-repeated=\"40\"><text:p>a</text:p></table:table-cell>";
    let sheet = format!("<table:table table:name=\"H\"><table:table-row table:number-rows-repeated=\"3\">{cell}</table:table-row></table:table>");
    let ranges: String = ["H.A1:H.AN3", "H.C3:H.A1", "H_2.A1:H_2.B2"].iter().map(|a| format!("<table:database-range table:name=\"Tabla_x\" table:target-range-address=\"{a}\" table:display-filter-buttons=\"true\"/>")).collect();
    let ods = z(&[
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet".into()),
        ("content.xml", format!("{X}<office:document-content {o} office:version=\"1.3\"><office:body><office:spreadsheet>{}<table:database-ranges>{ranges}</table:database-ranges></office:spreadsheet></office:body></office:document-content>", sheet.repeat(3))),
    ]);
    let mut q = spreadsheet::blank::template("Uno");
    for (part, from, to) in [
        ("xl/styles.xml", "<sz val=\"11\"/>", "<sz val=\"409\"/>"),
        ("xl/styles.xml", "borderId=\"0\" xfId=\"0\"/>", "borderId=\"0\" xfId=\"0\"><alignment textRotation=\"90\"/></xf>"),
        ("xl/worksheets/sheet1.xml", "<sheetData/>", "<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>alto</t></is></c></row></sheetData>"),
        ("xl/workbook.xml", "</sheets>", "<sheet name=\"Dos\" sheetId=\"2\" r:id=\"rId1\"/></sheets>"),
    ] {
        let Ok(s) = q.part(part) else { return vec![] };
        q.set(part, String::from_utf8_lossy(&s).replace(from, to).into_bytes());
    }
    std::iter::once(ods).chain(q.write().ok()).collect()
}

/// A slide with Fontwork of several bends, one with its handles moved, as PPTX and ODP.
fn fontwork_slides() -> Vec<Vec<u8>> {
    use render::fontwork::{defaults, GALLERY};
    let mut e = presentation::edit::Editor::blank();
    for (k, s) in GALLERY.iter().enumerate() {
        let at = [10. + (k % 5) as f32 * 140., 10. + (k / 5) as f32 * 120., 130., 100.];
        let Ok(id) = e.insert_fontwork(0, s, if k % 2 == 0 { "Hola" } else { "Dos ñ" }, at) else { continue };
        if k % 3 == 0 {
            let adj: Vec<_> = defaults(s.preset).into_iter().map(|(n, v)| (n, v * 0.7)).collect();
            let _ = e.set_warp(0, id, Some(s.preset), &adj);
        }
    }
    let Ok(pptx) = e.bytes() else { return vec![] };
    let odp = odf::slides::from_pptx(&pptx).map(|o| o.bytes);
    odp.into_iter().chain([pptx]).collect()
}

/// Two tables of contents: one with entries made by hand, and that of a chapter.
fn contents() -> Option<Vec<u8>> {
    use document::edit::{TocOptions, TocScope};
    use ooxml::toc_entry::{Entries, Part};
    let mut e = document::edit::Editor::blank();
    let at = e.start();
    e.paste_html((at, at), "<h1>One</h1><p>a</p><h2>One ñ</h2><h1>Two</h1><h2>Two b</h2><p>c</p>").ok()?;
    let entries = Entries::new(vec![vec![Part::Number, Part::Say(" - ".into()), Part::Text, Part::Tab, Part::Page], vec![Part::Stop(567), Part::Text]]);
    for o in [TocOptions { entries, ..Default::default() }, TocOptions { scope: TocScope::Chapter, ..Default::default() }] {
        let at = e.final_();
        e.put_toc_of((at, at), None, &o, &|p| Some(p as usize)).ok()?;
    }
    e.bytes().ok()
}

/// A presentation whose notes and handouts have a header each.
fn masters() -> Option<Vec<u8>> {
    let mut e = presentation::edit::Editor::blank();
    let mut x = e.notes_page();
    (x.header, x.number) = ("Notes".into(), true);
    x.handout = Some(Box::new(presentation::Edges { header: "Handouts".into(), footer: "ñ".into(), date: Some(presentation::edit::FooterDate::Auto(1)), number: false }));
    e.set_notes_page(&x).ok()?;
    e.bytes().ok()
}

/// A text with WordArt of several bends, as DOCX.
fn fontwork_text() -> Option<Vec<u8>> {
    let mut e = document::edit::Editor::blank();
    for (k, s) in render::fontwork::GALLERY.iter().enumerate().step_by(4) {
        let at = e.start();
        let f = document::edit::NewFontwork { preset: s.preset.into(), text: "Hola ñ".into(), fill: s.fill, outline: s.outline, shadow: s.shadow, size: 36., width: 200., height: 80., x: (k % 8 == 0).then_some(60.), y: 90. * k as f32 / 4. };
        e.insert_fontwork((at, at), &f).ok()?;
    }
    e.bytes().ok()
}

/// A pivot table and the chart that follows it.
fn pivot_chart() -> Option<Vec<u8>> {
    use spreadsheet::{edit::Editor, pivot::{Data, Definition, Function}, Range, Target, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).ok()?;
    let mut e = Editor::from_package(q).ok()?;
    let rows = [["Zona", "Ventas"], ["Norte", "10"], ["Sur", "20"], ["Norte", "5"]];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).ok()?;
    let d = Definition { rows: vec![0], values: vec![Data::new(1, Function::Sum)], ..Definition::fresh(0, Range { f0: 0, c0: 0, f1: 3, c1: 1 }) };
    let (k, _) = e.create_pivot(&mut l, &d, Target::Cell(0, 0, 4)).ok()?;
    e.insert_pivot_chart(&mut l, 0, k, 0).ok()?;
    e.bytes(&l).ok()
}

/// Live pictures of cells: of another sheet, of themselves, of what a name says and of nothing, as they are written here and as
/// Excel does, twice and with a VML drawing.
fn cameras() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, Workbook};
    let mut q = spreadsheet::blank::template("One");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let _ = e.write(&mut l, 0, (0..4).flat_map(|f| (0..3).map(move |c| (f, c, (f * c).to_string()))).collect());
    let _ = e.add_sheet(&mut l, 0);
    let _ = e.define_name(&mut l, None, "seen", None, "=One!$A$1:$B$2");
    for (i, at, source) in [(0, (6, 0), "A1:F12"), (1, (0, 0), "One!A1:C4"), (1, (6, 0), "seen")] {
        let _ = e.insert_camera(&mut l, i, at, source);
    }
    let Ok(new) = e.bytes(&l) else { return vec![] };
    let old = ooxml::Package::from_bytes(new.clone()).ok().and_then(|mut q| {
        let part = "xl/drawings/drawing2.xml";
        let s = String::from_utf8(q.part(part).ok()?).ok()?;
        let (a, z) = (s.find("<xdr:oneCellAnchor").or(s.find("<xdr:twoCellAnchor"))?, s.find("<xdr:clientData/>")?);
        let end = z + s[z..].find("Anchor>")? + 7;
        let one = s[a..end].replace("cellRange", "spid=\"_x0000_s1025\" cellRange");
        let pair = format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\">{one}</mc:Choice><mc:Fallback/></mc:AlternateContent>");
        q.set(part, format!("{}{pair}{}", &s[..a], &s[end..]).into_bytes());
        let sheet = "xl/worksheets/sheet2.xml";
        let s = String::from_utf8(q.part(sheet).ok()?).ok()?;
        q.set(sheet, s.replace("</worksheet>", &format!("<legacyDrawing xmlns:r=\"{R}\" r:id=\"v\"/></worksheet>")).into_bytes());
        let list = "xl/worksheets/_rels/sheet2.xml.rels";
        let s = String::from_utf8(q.part(list).ok()?).ok()?;
        q.set(list, s.replace("</Relationships>", &format!("<Relationship Id=\"v\" Type=\"{R}/vmlDrawing\" Target=\"../drawings/v.vml\"/></Relationships>")).into_bytes());
        let shape = |id: u32| format!("<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t75\" filled=\"t\" stroked=\"t\"><v:imagedata o:relid=\"i\"/><x:ClientData ObjectType=\"Pict\"><x:SizeWithCells/><x:Anchor>1, 2, 3, 4, 5, 6, 7, 8</x:Anchor><x:FmlaPict>One!$A$1:$C$4</x:FmlaPict><x:Camera/></x:ClientData></v:shape>");
        q.set("xl/drawings/v.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{}{}</xml>", shape(1025), shape(1026)).into_bytes());
        q.write().ok()
    });
    std::iter::once(new).chain(old).collect()
}

/// A table and a pivot table of it, with a chart, a filter and slicers of both.
fn slicers() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, pivot, Of, Range, Target, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let t = [["Zona", "Fruta", "Uds"], ["Sur", "Uva", "3"], ["Norte", "Pera", "1"], ["Sur", "Pera", "4"], ["Este", "", "6"]];
    let _ = e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect());
    let range = Range { f0: 0, c0: 0, f1: 4, c1: 2 };
    let mut d = pivot::Definition::fresh(0, range);
    (d.rows, d.values) = (vec![0], vec![pivot::Data::new(2, pivot::Function::Sum)]);
    let _ = e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5));
    let _ = e.insert_pivot_chart(&mut l, 0, 0, 0);
    let _ = e.create_table(&mut l, 0, range, true, None);
    let _ = e.insert_slicers(&mut l, &Of::Table { sheet: 0, table: 0, columns: vec![0, 1] });
    let _ = e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0, 1] });
    for o in 1..5 {
        let _ = e.choose_slicer(&mut l, 0, o, 1, false);
    }
    e.bytes(&l).into_iter().collect()
}

/// Shapes and a picture in a group, and others that follow the cells or not, as XLSX and ODS.
fn grouped() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, objects_many::Hold, shapes::Shape, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    for (k, kind) in ["rect", "ellipse", "rightArrow", "rect", "ellipse"].iter().enumerate() {
        let at = k as f64 * 40.;
        let _ = e.insert_shape(&mut l, 0, [10. + at, 90. - at / 2., 70., 40.], &Shape { text: format!("{k}"), ..Shape::new(kind) });
    }
    let _ = e.insert_image(&mut l, 0, (3, 3), pictures().swap_remove(0), "jpg", (40, 24));
    let _ = (e.hold_items(&mut l, 0, &[3], Hold::Moves), e.hold_items(&mut l, 0, &[4], Hold::Nothing));
    let _ = e.group_items(&mut l, 0, &[0, 1, 5]);
    let Ok(x) = e.bytes(&l) else { return vec![] };
    odf::sheets::from_xlsx(&x).map(|o| o.bytes).into_iter().chain([x]).collect()
}

/// Pivot tables with dates, numbers and texts in groups, with slicers of them.
fn pivot_groups() -> Vec<Vec<u8>> {
    use ooxml::groups::Unit;
    use spreadsheet::{edit::Editor, pivot, Of, Range, Target, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let t = [["Zona", "Fecha", "Uds"], ["Sur", "2025-11-05", "3"], ["Norte", "", "1"], ["Oeste", "2026-04-01", "14"]];
    let _ = e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect());
    let mut d = pivot::Definition::fresh(0, Range { f0: 0, c0: 0, f1: 3, c1: 2 });
    (d.rows, d.columns, d.values) = (vec![1], vec![2], vec![pivot::Data::new(2, pivot::Function::Sum)]);
    let mut by_hand = d.clone();
    let _ = d.group_dates(&l, 1, &[Unit::Months, Unit::Quarters, Unit::Years].into(), None, None, 1.);
    let _ = d.group_numbers(&l, 2, Some(2.), Some(12.), 5.);
    let _ = e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5));
    let _ = e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![1, 4] });
    let _ = e.choose_slicer(&mut l, 0, 0, 1, false);
    by_hand.extra.push(pivot::Extra { name: "Lado".into(), base: 0, by: pivot::By::Names([("sur".to_string(), "Abajo".to_string())].into()) });
    (by_hand.rows, by_hand.columns) = (vec![3, 0], vec![]);
    let _ = e.create_pivot(&mut l, &by_hand, Target::NewSheet);
    e.bytes(&l).into_iter().collect()
}

/// Values as parts of others, sorted by them and only the biggest ones.
fn pivot_values() -> Vec<Vec<u8>> {
    use spreadsheet::pivot::{self, Data, Function, Order, Show, Top};
    use spreadsheet::{edit::Editor, Range, Target, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let t = [["Zona", "Fruta", "Uds"], ["Sur", "Uva", "3"], ["Norte", "Kiwi", "1"], ["Oeste", "Uva", "14"], ["Sur", "Kiwi", "=1/0"]];
    let _ = e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect());
    let mut d = pivot::Definition::fresh(0, Range { f0: 0, c0: 0, f1: 4, c1: 2 });
    (d.rows, d.columns) = (vec![0], vec![1]);
    d.values = [Show::Plain, Show::OfTotal, Show::OfRow, Show::OfColumn].map(|show| Data { show, ..Data::new(2, Function::Sum) }).into();
    d.order = [(0, Order { descending: true, by: Some(0) }), (1, Order { descending: true, by: None })].into();
    d.top = [(0, Top { count: 2, smallest: false, by: 1 }), (1, Top { count: 1, smallest: true, by: 0 })].into();
    let _ = e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5));
    // A second one with calculated fields.
    let cv = ooxml::regional::current();
    let made = d.set_calculated(&l, None, "IVA", "=Uds*2", cv).and_then(|k| d.set_calculated(&l, None, "Con IVA", "=Uds/IVA+IF(IVA>1,1,0)", cv).map(|n| [k, n]));
    d.values.extend(made.into_iter().flatten().map(|k| Data::new(k, Function::Sum)));
    let _ = e.create_pivot(&mut l, &d, Target::Cell(0, 12, 5));
    // And another in compact form, one of its fields in outline.
    d = pivot::Definition::fresh(0, d.origin);
    (d.rows, d.values) = (vec![0, 1], vec![Data::new(2, Function::Sum), Data::new(2, Function::Count)]);
    d.form = pivot::Form { shape: pivot::Shape::Compact, repeat: true, blank: true, ..d.form };
    d.set_form(1, pivot::Form { shape: pivot::Shape::Outline, top: false, ..d.form });
    d.captions.rows = Some("Filas".into());
    d.style.paint = Some(("Propio".into(), 0x336699));
    let _ = e.create_pivot(&mut l, &d, Target::Cell(0, 20, 5));
    // The names of the values between the fields of the rows, and what somebody called the others.
    d.place_values(true, 1);
    d.names.insert(0, "Sitio".into());
    d.item_names.insert(1, [("uva".to_string(), "Uva blanca".to_string())].into());
    d.by_hand.insert(0, vec!["sur".into(), "norte".into(), "oeste".into()]);
    d.subtotals.insert(0, vec![Function::Average, Function::Max]);
    let _ = e.create_pivot(&mut l, &d, Target::Cell(0, 40, 5));
    let Ok(xlsx) = e.bytes(&l) else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).map(|o| o.bytes);
    // The same value thousands of times.
    let many = ooxml::Package::from_bytes(xlsx.clone()).ok().and_then(|mut q| {
        const PART: &str = "xl/pivotTables/pivotTable1.xml";
        let x = String::from_utf8(q.part(PART).ok()?).ok()?;
        let from = x.find("<dataField ")?;
        let one = &x[from..=from + x[from..].find('>')?];
        q.set(PART, x.replacen(one, &one.repeat(20_000), 1).into_bytes());
        q.write().ok()
    });
    ods.into_iter().chain([xlsx]).chain(many).collect()
}

/// A pivot table filtered by the timeline of its dates, and a slicer with a style of its own.
fn timeline() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, pivot, slicers::Settings, Of, Range, Target, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let t = [["Zona", "Fecha", "Uds"], ["Sur", "2025-11-05", "3"], ["Norte", "2026-01-31", "1"], ["Sur", "2026-04-01", "4"]];
    let _ = e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect());
    let mut d = pivot::Definition::fresh(0, Range { f0: 0, c0: 0, f1: 3, c1: 2 });
    (d.rows, d.values) = (vec![0], vec![pivot::Data::new(2, pivot::Function::Sum)]);
    let _ = e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5));
    let _ = e.insert_timelines(&mut l, 0, 0, &[1]);
    let _ = e.choose_span(&mut l, 0, 0, Some((46_023, 46_053)), false);
    let _ = e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0] });
    if let Some(s) = l.slicer(0, 1).map(|s| Settings::of(s)) {
        let _ = e.paint_slicer(&mut l, 0, 1, &s, "Estilo", 0x7030A0);
    }
    e.bytes(&l).into_iter().collect()
}

/// Comments with answers: as they are written here, in ODS, and with identifiers that are repeated, in a
/// circle or of nobody.
fn threads() -> Vec<Vec<u8>> {
    use spreadsheet::edit::Editor;
    use spreadsheet::threads::Talk;
    let mut q = spreadsheet::blank::template("Uno");
    let Ok(mut l) = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    for (cell, author, what) in [
        ((1, 1), "Eva <&>", Talk::New("One\nand two".into())),
        ((1, 1), "Ana", Talk::Reply("Yes".into())),
        ((1, 1), "", Talk::Reply("No".into())),
        ((1, 1), "Ana", Talk::Done(true)),
        ((4, 0), "Ana", Talk::New("Another".into())),
        ((4, 0), "Eva <&>", Talk::Reply("Its answer".into())),
    ] {
        let _ = e.talk(&mut l, 0, cell, author, what);
    }
    let Ok(xlsx) = e.bytes(&l) else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).ok().map(|c| c.bytes);
    let wrong = |f: &dyn Fn(String) -> String| {
        let mut q = ooxml::Package::from_bytes(xlsx.clone()).ok()?;
        let part = q.names().find(|n| n.starts_with("xl/threadedComments/"))?.to_string();
        let s = f(String::from_utf8(q.part(&part).ok()?).ok()?);
        q.set(&part, s.into_bytes());
        q.write().ok()
    };
    let id = |s: &str, k: usize| s.split(" id=\"").nth(k).and_then(|x| x.split('"').next()).unwrap_or("").to_string();
    let same = wrong(&|s| s.replace(&id(&s, 2), &id(&s, 1)));
    let circle = wrong(&|s| s.replacen(&format!(" id=\"{}\"", id(&s, 1)), &format!(" id=\"{}\" parentId=\"{}\"", id(&s, 1), id(&s, 2)), 1));
    let nobody = wrong(&|s| s.replace("parentId=\"{", "parentId=\"{0").replace("personId=\"{", "personId=\"{0"));
    ods.into_iter().chain([xlsx.clone()]).chain(same).chain(circle).chain(nobody).collect()
}
/// Tracked changes of each kind: in XLSX, in ODS, and in ODS as another program writes them.
fn tracked() -> Vec<Vec<u8>> {
    use spreadsheet::edit::{Axis2, Editor};
    use spreadsheet::{Range, Workbook};
    let mut q = spreadsheet::blank::template("Uno");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let _ = e.write(&mut l, 0, (0..8).flat_map(|f| (0..5).map(move |c| (f, c, if c == 4 { format!("=SUM(A{0}:D{0})", f + 1) } else { format!("{}", f * 10 + c) }))).collect());
    let _ = e.add_sheet(&mut l, 0);
    let _ = e.write(&mut l, 1, vec![(0, 0, "=Uno!A5*2".into()), (1, 1, "dos".into())]);
    e.sign_as("Eva <&>");
    let _ = e.record_changes(&mut l, true);
    let _ = e.write(&mut l, 0, vec![(0, 0, "x".into()), (1, 1, "=B1+1".into()), (1, 1, "7".into())]);
    let _ = (e.insert(&mut l, 0, Axis2::Rows, 2, 3), e.insert(&mut l, 0, Axis2::Rows, 3, -1), e.insert(&mut l, 0, Axis2::Columns, 1, -1), e.insert(&mut l, 0, Axis2::Rows, 5, -2));
    let clip = Editor::copy(&l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 1 }, String::new(), true);
    let _ = e.paste(&mut l, 0, Range::single(4, 1), &clip, false);
    let _ = (e.add_sheet(&mut l, 1), e.remove_sheet(&mut l, 1));
    let Ok(xlsx) = e.bytes(&l) else { return vec![] };
    let ods = spreadsheet::for_ods(&xlsx).ok().flatten().and_then(|b| odf::sheets::from_xlsx(&b).ok()).map(|c| c.bytes);
    let other = ods.clone().and_then(|b| {
        let mut q = ooxml::Package::from_bytes(b).ok()?;
        q.delete("RustyOffice/changes.xml");
        q.write().ok()
    });
    let hostile = hostile_changes(&xlsx, other.as_deref().unwrap_or_default());
    ods.into_iter().chain(other).chain([xlsx]).chain(hostile).collect()
}
/// Changes that ask for much more than they are: spaces, arrays, lines said more than once, deletions
/// inside deletions and as large as a sheet, and sheets.
fn hostile_changes(xlsx: &[u8], ods: &[u8]) -> Vec<Vec<u8>> {
    let info = "<office:change-info><dc:creator>Eva</dc:creator><dc:date>2026-05-04T10:00:00</dc:date></office:change-info>";
    let deleted = |k: usize, kind: &str, inside: &str| format!("<table:deletion table:id=\"ct{k}\" table:type=\"{kind}\" table:position=\"0\" table:table=\"0\">{info}<table:deletions>{inside}</table:deletions></table:deletion>");
    let nested = |k: usize| if k > 1 { format!("<table:change-deletion table:id=\"ct{}\"/>", k - 1) } else { String::new() };
    let spaces = "<text:p><text:s text:c=\"32767\"/></text:p>".repeat(20_000);
    let of_ods = [
        format!("<table:insertion table:id=\"ct1\" table:type=\"row\" table:position=\"1\" table:table=\"0\"><office:change-info>{spaces}</office:change-info></table:insertion>"),
        format!("<table:cell-content-change table:id=\"ct1\"><table:cell-address table:column=\"0\" table:row=\"0\" table:table=\"0\"/>{info}<table:previous><table:change-track-table-cell office:value-type=\"string\">{spaces}</table:change-track-table-cell></table:previous></table:cell-content-change>"),
        format!("<table:insertion table:id=\"ct1\" table:type=\"table\" table:position=\"0\" table:count=\"2\">{info}</table:insertion><table:rejection table:id=\"ct2\">{info}</table:rejection>"),
        (1..=300).map(|k| deleted(k, "table", "")).collect(),
        (1..=300).map(|k| deleted(k, "row", &nested(k))).collect(),
    ];
    // In the part of its own, that says the lines and the cells as they are kept.
    let own = |n: usize, one: &dyn Fn(usize) -> String| (1..=n).map(one).collect::<String>();
    let of_xlsx = [
        own(2_000, &|k| format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"cell\" at=\"0.{k}.0\" fill=\"1000 1000\"><f>A1</f></c>")),
        own(1, &|_| format!("<c i=\"1\" a=\"0\" t=\"\" k=\"in\" x=\"r\" h=\"0\" v=\"{}\"/><c i=\"2\" a=\"0\" t=\"\" k=\"out\" x=\"r\" h=\"0\" at=\"3\" tie=\"0\" n=\"200000\"/>", "0@2+200000 ".repeat(5_000).trim_end())),
        own(5_000, &|k| format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"out\" x=\"r\" h=\"0\" at=\"7\" tie=\"{k}\" n=\"1000000\"/>")),
        own(300, &|k| format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"out\" x=\"r\" h=\"0\" at=\"{}\" tie=\"0\" n=\"1000000\"/>", if k == 300 { "7".into() } else { format!("5@{}", k + 1) })),
    ];
    // Cells and moves in turns.
    let turns = own(6_000, &|k| if k % 2 == 1 { format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"cell\" at=\"0.{k}.9\" y=\"n\"><v>1</v></c>") } else { format!("<c i=\"{k}\" a=\"0\" t=\"\" k=\"move\" from=\"0;{k}+1;20+1;\" to=\"0;{k}+1;22+1;\"/>") });
    let within = |b: &[u8], part: &str, f: &dyn Fn(String) -> Option<String>| {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).ok()?;
        let s = f(String::from_utf8(q.part(part).ok()?).ok()?)?;
        q.set(part, s.into_bytes());
        q.write().ok()
    };
    let ods = of_ods.iter().filter_map(|x| {
        within(ods, "content.xml", &|s| {
            let (a, rest) = s.split_once("<table:tracked-changes")?;
            Some(format!("{a}<table:tracked-changes>{x}{}", rest.get(rest.find("</table:tracked-changes>")?..)?))
        })
    });
    let xlsx = of_xlsx.iter().chain([&turns]).filter_map(|x| {
        within(xlsx, "customXml/item1.xml", &|s| {
            // With numbers for all of them; the authors stay.
            let (first, rest) = s.split_once(" next=\"")?;
            let s = format!("{first} next=\"900000{}", &rest[rest.find('"')?..]);
            let (a, b) = (s.rfind("</author>")? + 9, s.rfind("</track>")?);
            Some(format!("{}{x}{}", &s[..a], &s[b..]))
        })
    });
    ods.chain(xlsx).collect()
}
/// Check boxes, options, lists and bars over the cells: XLSX and ODS.
pub fn controls() -> Vec<Vec<u8>> {
    let mut q = spreadsheet::blank::template("Hoja1");
    let Some(s) = q.part("xl/worksheets/sheet1.xml").ok().and_then(|b| String::from_utf8(b).ok()) else { return vec![] };
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    q.set("xl/worksheets/sheet1.xml", s.replace("</worksheet>", &format!("<legacyDrawing xmlns:r=\"{r}\" r:id=\"v\"/><controls xmlns:r=\"{r}\"><control shapeId=\"0\" r:id=\"c\"/></controls></worksheet>")).into_bytes());
    q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"v\" Type=\"{r}/vmlDrawing\" Target=\"../drawings/v.vml\"/><Relationship Id=\"c\" Type=\"{r}/ctrlProp\" Target=\"../ctrlProps/c.xml\"/></Relationships>").into_bytes());
    q.set("xl/ctrlProps/c.xml", b"<formControlPr xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" objectType=\"CheckBox\" checked=\"Checked\" fmlaLink=\"$D$4\"/>".to_vec());
    let shapes: String = ["Checkbox", "Radio", "Radio", "GBox", "Drop", "List", "Spin", "Scroll", "Button", "Label"].iter().enumerate().map(|(i, k)| format!("<v:shape id=\"_x0000_s{i}\"><v:textbox><div>{k}<br></div></v:textbox><x:ClientData ObjectType=\"{k}\"><x:Anchor>1, 2, {i}, 3, 3, 4, {}, 5</x:Anchor><x:FmlaLink>Hoja1!$D${}</x:FmlaLink><x:FmlaRange>$A$1:$A$3</x:FmlaRange><x:Sel>2</x:Sel><x:Checked>1</x:Checked><x:Val>3</x:Val><x:Max>9</x:Max></x:ClientData></v:shape>", i + 1, i + 1)).collect();
    q.set("xl/drawings/v.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{shapes}</xml>").into_bytes());
    let Ok(xlsx) = q.write() else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).ok().map(|c| c.bytes);
    ods.into_iter().chain([xlsx]).collect()
}
/// Drop-down lists that a formula gives: XLSX and ODS.
pub fn lists() -> Vec<Vec<u8>> {
    use spreadsheet::validation::{Class, Validation};
    use spreadsheet::{edit::Editor, Range, Workbook};
    let mut q = spreadsheet::blank::template("Hoja1");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let _ = e.write(&mut l, 0, ["C1:C3", "2", "x", "3"].iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).collect());
    let formulas = ["INDIRECT(A1)", "OFFSET($A$1,0,0,COUNTA($A:$A),1)", "IF(A1=\"x\",$A$1:$A$3,D1:E1)", "SORT(UNIQUE($A$1:$A$9))", "SEQUENCE(A2,A4)", "A1:A3*2"];
    for (k, f) in formulas.iter().enumerate() {
        let k = k as u32;
        let _ = e.validate(&mut l, 0, Range { f0: k * 2, f1: k * 2 + 1, c0: 3, c1: 3 }, Some(Validation { class: Class::List, f1: f.to_string(), dropdown: true, ..Default::default() }));
    }
    let Ok(xlsx) = e.bytes(&l) else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).ok().map(|c| c.bytes);
    ods.into_iter().chain([xlsx]).collect()
}
/// Formulas that read other workbooks, with what is kept of them, brought cells, and pictures in the headers:
/// XLSX and ODS.
pub fn links() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, Workbook};
    let mut q = spreadsheet::blank::template("Hoja1");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return vec![] };
    let Ok(mut e) = Editor::from_package(q) else { return vec![] };
    let mut other = l.clone();
    let write = |e: &mut Editor, l: &mut Workbook, v: &[&str]| e.write(l, 0, v.iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).collect());
    if let Ok(mut e) = Editor::from_package(spreadsheet::blank::template("Hoja1")) {
        let _ = write(&mut e, &mut other, &["5", "dos  &", "=1/0", "TRUE"]);
    }
    let _ = write(&mut e, &mut l, &["='/d/[o t.xlsx]Hoja1'!A1*2", "=COUNTA('/d/[o t.xlsx]Hoja1'!A1:C9)", "=[b.ods]H!B2", "='/d/[o t.xlsx]Hoja1'!A3", "='/d/[o t.xlsx]Hoja1'!A2"]);
    if let Ok(t) = l.asked_of(0).take(&other) {
        let _ = e.update_books(&mut l, vec![(0, None, t)]);
    }
    if let Some(b) = render::image_write::png(&[90; 4 * 2 * 3], 4, 2, image::ExtendedColorType::Rgb8) {
        let logo = |w| spreadsheet::logos::Logo { data: b.clone().into(), size: (w, w / 2.) };
        let _ = e.headers_with_logos(&mut l, 0, ("&L&G Casa".into(), "&P&R&G".into()), None, None, vec![(0, logo(40.)), (5, logo(20.))]);
    }
    // And cells brought from a page and from an XML, that can be read again.
    use spreadsheet::brought::{extract, Which};
    if let Ok(t) = extract(b"<table id=t><tr><td>1</td><td>b</td></tr></table>", &Which::Table(1)) {
        for (i, (from, which)) in [("file:///d/a%20b.html", Which::Id("t".into())), ("https://x.invalid/?a=1&b", Which::Table(2)), ("../c.xml", Which::Rows("/a/b".into()))].iter().enumerate() {
            let _ = e.put_brought(&mut l, 0, (10 + 3 * i as u32, 1), &t, Some((*from, which)));
        }
    }
    let Ok(xlsx) = e.bytes(&l) else { return vec![] };
    let ods = odf::sheets::from_xlsx(&xlsx).ok().map(|c| c.bytes);
    ods.into_iter().chain([xlsx]).collect()
}

/// Charts with volume of each kind and body, some of them in a group, in XLSX and in ODS.
fn solid_charts() -> Option<Vec<Vec<u8>>> {
    use ooxml::chart::{preset, Body, Grouping};
    use spreadsheet::{edit::Editor, Range, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).ok()?;
    let mut e = Editor::from_package(q).ok()?;
    let t = [["Mes", "Luz", "Agua"], ["ene", "3", "1"], ["feb", "-5", "2"], ["mar", "4", "6"]];
    e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).ok()?;
    for (i, (body, _)) in Body::ALL.into_iter().enumerate() {
        let n = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 2 }, 0).ok()?;
        let spreadsheet::Content::Chart(g) = l.sheets[0].objects.get(n)?.content.clone() else { return None };
        let mut g = (*g).clone();
        g.set_solid(true);
        preset::set_kind(&mut g, [preset::COLUMNS, preset::BARS, preset::LINES, preset::AREAS][i % 4]);
        let q = &mut g.groups[0];
        (q.tilt, q.angle, q.grouping) = (Some(i as f32 * 30. - 60.), i as f32 * 70., [Grouping::No, Grouping::Yes, Grouping::Pct][i / 2]);
        let s = q.solid.as_mut()?;
        (s.body, s.deep, s.square, s.perspective, s.height) = (body, i % 2 == 0, i % 3 == 0, i as u32 * 45, (i > 3).then_some(80));
        e.set_chart(&mut l, 0, n, &g).ok()?;
    }
    e.group_items(&mut l, 0, &[0, 1, 2]).ok()?;
    let xlsx = e.bytes(&l).ok()?;
    let ods = odf::sheets::from_xlsx(&xlsx).ok()?.bytes;
    Some(vec![xlsx, ods])
}

/// A sheet with a chart of each kind, and a text and a slide with one of them, in ODF and in Office.
pub fn charts() -> Vec<Vec<u8>> {
    use spreadsheet::{edit::Editor, Range, Workbook};
    let mut v = vec![];
    let mut q = spreadsheet::blank::template("Datos");
    let Ok(mut l) = Workbook::from_package(&mut q, &mut |_| {}) else { return v };
    let Ok(mut e) = Editor::from_package(q) else { return v };
    let t = [["Mes", "Luz", "Agua"], ["ene", "3", "1"], ["feb", "5", "2"], ["mar", "4", "6"]];
    let _ = e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect());
    for kind in 0..ooxml::chart::preset::COUNT {
        let _ = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 2 }, kind);
    }
    if let Some(spreadsheet::Content::Chart(g)) = l.sheets[0].objects.first().map(|o| o.content.clone()) {
        // The first one with everything that is less common.
        use ooxml::chart::{Bit, Labels, Step, Trend, TrendKind, Units};
        let mut g = (*g).clone();
        ooxml::chart::preset::set_kind(&mut g, ooxml::chart::preset::LINES);
        g.table = Some(Default::default());
        g.y.units = Some(Units { by: 1000., shown: true, text: Some("k".into()) });
        for q in &mut g.groups {
            (q.drops, q.spans, q.candles, q.step) = (true, true, true, Step::CenterX);
            for s in &mut q.series {
                s.levels = vec![vec!["T1".into(), String::new(), "T2".into()]];
                s.refs[1] = Some("Datos!$A$2:$B$4".into());
                s.trends.push(Trend::new(TrendKind::Mean));
                (s.labels.cells, s.label_ref) = (true, Some("Datos!$C$2:$C$4".into()));
                s.point_labels = vec![(1, Some(Labels { text: vec![Bit::Text("a\nb ".into()), Bit::Value, Bit::Percent, Bit::Cell], value: true, ..Default::default() }))];
            }
        }
        let _ = e.set_chart(&mut l, 0, 0, &g);
        // The other pies, and dates.
        use ooxml::chart::{Apart, How, Split};
        for (k, apart) in [Apart::Percent(30.), Apart::Points(vec![0, 2])].into_iter().enumerate() {
            let mut g = g.clone();
            ooxml::chart::preset::set_kind(&mut g, ooxml::chart::preset::PIE);
            g.groups.iter_mut().for_each(|q| q.split = Some(Split { bar: k == 1, apart: apart.clone(), ..Default::default() }));
            let _ = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 1 }, 0).map(|n| e.set_chart(&mut l, 0, n, &g));
        }
        let mut g = g.clone();
        (g.x.time.how, g.x.step) = (How::Dates, Some(2.));
        for s in g.series_mut() {
            (s.levels, s.refs[1]) = (vec![], Some("Datos!$B$2:$B$4".into()));
        }
        let _ = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 3, c1: 1 }, 0).map(|n| e.set_chart(&mut l, 0, n, &g));
    }
    let Ok(xlsx) = e.bytes(&l) else { return v };
    let Ok(ods) = odf::sheets::from_xlsx(&xlsx) else { return v };
    v.extend(greedy_charts(&xlsx));
    v.extend(solid_charts().expect("the seeds of the charts with volume"));
    v.extend(modern_charts().expect("the seeds of the charts of Office 2016"));
    v.extend(newer_charts().expect("the seeds of the charts as they are inserted here"));
    v.extend(turned_groups().expect("the seeds of the turned groups"));
    v.extend(sheet_equations().expect("the seeds of the equations of a sheet"));
    let object = ooxml::Package::from_bytes(ods.bytes.clone()).ok().and_then(|mut q| q.part("Chart 1/content.xml").ok()).and_then(|b| String::from_utf8(b.to_vec()).ok()).unwrap_or_default();
    v.extend([xlsx, ods.bytes]);
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.3\"";
    let frame = "<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"6cm\"><draw:object xlink:href=\"./Object 1\"/></draw:frame>";
    for (kind, body) in [("text", format!("<office:text><text:p>uno{frame}</text:p></office:text>")), ("presentation", format!("<office:presentation><draw:page draw:name=\"a\">{frame}</draw:page></office:presentation>"))] {
        let b = z(&[
            ("mimetype", format!("application/vnd.oasis.opendocument.{kind}")),
            ("content.xml", format!("{X}<office:document-content {ns}><office:body>{body}</office:body></office:document-content>")),
            // Once with the ranges of a sheet, without one: only its own data are left.
            ("Object 1/content.xml", object.clone()),
        ]);
        let office = if kind == "text" { odf::text::to_docx(&b) } else { odf::slides::to_pptx(&b) };
        v.extend(office.map(|c| c.bytes));
        v.push(b);
    }
    v.push(include_bytes!("../../odf/tests/fixtures/pivots.ods").to_vec());
    v.push(include_bytes!("../../odf/tests/fixtures/pivots.xlsx").to_vec());
    v.push(pivot_chart().expect("the seed of the pivot chart"));
    let text = fontwork_text().expect("the seed of WordArt");
    v.extend(odf::text::from_docx(&text).map(|c| c.bytes));
    v.push(text);
    v.extend(tables());
    v.push(include_bytes!("../../odf/tests/fixtures/shapes.odt").to_vec());
    v.push(include_bytes!("../../odf/tests/fixtures/shapes.docx").to_vec());
    v.extend(sections().into_iter().chain(frames()).filter_map(|b| odf::text::from_docx(&b).ok()).map(|c| c.bytes));
    v.extend(macros());
    v.push(master());
    v.extend(with_versions());
    let boxes = linked_boxes().expect("the seed of the linked boxes");
    v.extend(odf::text::from_docx(&boxes).map(|c| c.bytes));
    v.push(boxes);
    v.push(object_that_lacks_another());
    v.extend(word_only().and_then(|b| odf::text::from_docx(&b).ok()).map(|c| c.bytes));
    v.extend(point_only().and_then(|b| odf::slides::from_pptx(&b).ok()).map(|c| c.bytes));
    v
}
/// A text and a slide with a surface and one of each kind of Office 2016, as they are inserted here, and both in ODF.
pub fn newer_charts() -> Option<Vec<Vec<u8>>> {
    use ooxml::chart::{data, modern, preset};
    let (mut text, mut slide) = (document::edit::Editor::blank(), presentation::edit::Editor::blank());
    for k in std::iter::once(preset::SURFACE).chain((0..modern::COUNT).map(|k| preset::COUNT + k)) {
        let g = preset::sample(k, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let book = data::book(&data::table(&g).rows).ok()?;
        let at = text.start();
        text.insert_chart((at, at), &g, book.clone()).ok()?;
        slide.insert_chart(0, &g, book, &mut Default::default()).ok()?;
    }
    let (text, slide) = (text.bytes().ok()?, slide.bytes().ok()?);
    Some(vec![odf::text::from_docx(&text).ok()?.bytes, odf::slides::from_pptx(&slide).ok()?.bytes, text, slide])
}
/// Shapes in a turned group that is in another one, in a sheet of each kind.
pub fn turned_groups() -> Option<Vec<Vec<u8>>> {
    use spreadsheet::{edit::Editor, shapes::Shape, Workbook};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).ok()?;
    let mut e = Editor::from_package(q).ok()?;
    for (k, kind) in ["rect", "line", "ellipse"].iter().enumerate() {
        let k = k as f64;
        e.insert_shape(&mut l, 0, [100. + 60. * k, 100. + 30. * k, 50., 24.], &Shape { text: "a".into(), ..Shape::new(kind) }).ok()?;
    }
    for turn in [30., 100.] {
        let k = e.group_items(&mut l, 0, &[0, 1]).ok()?;
        e.turn_shape(&mut l, 0, k, turn).ok()?;
    }
    let b = e.bytes(&l).ok()?;
    Some(vec![odf::sheets::from_xlsx(&b).ok()?.bytes, b])
}
/// Shapes with equations, one of them in a group, in a sheet and in a copy of it.
pub fn sheet_equations() -> Option<Vec<Vec<u8>>> {
    use ooxml::text_edit::{self, BodyPos};
    use spreadsheet::{edit::Editor, equations::body_of, shapes::Shape, Workbook};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).ok()?;
    let mut e = Editor::from_package(q).ok()?;
    for (k, f) in ["{a + b} over 2", "sum from{i=1} to{n} matrix{x_i # 1 ## 0 # y}", "sqrt %alpha"].iter().enumerate() {
        let s = Shape { text: "See".repeat(k), ..Shape::new("rect") };
        // On its own in ODF it is an object.
        let s = if k == 0 { Shape { fill: None, border: None, ..s } } else { s };
        let mut t = body_of(&s);
        let mut x = t.root.clone();
        let pre = text_edit::pre(&x);
        let zero = BodyPos::default();
        presentation::edit::insert_in(&mut t, &mut x, zero, zero, &presentation::equation::read_syntax(f), &[], &pre);
        e.insert_written(&mut l, 0, [100. + 90. * k as f64, 100., 80., 50.], &s, &x).ok()?;
    }
    e.group_items(&mut l, 0, &[1, 2]).ok()?;
    e.copy_sheet(&mut l, 0).ok()?;
    let b = e.bytes(&l).ok()?;
    Some(vec![odf::sheets::from_xlsx(&b).ok()?.bytes, b])
}
/// A sheet with a chart whose parts point at themselves and at each other many times, in a ring and in a fan: a copy
/// of the sheet has each one once.
pub fn knotted_drawings() -> Option<Vec<Vec<u8>>> {
    use spreadsheet::{edit::Editor, Range, Workbook};
    let mut q = spreadsheet::blank::template("Data");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).ok()?;
    let mut e = Editor::from_package(q).ok()?;
    e.write(&mut l, 0, (0..3).map(|f| (f, 0, (f + 1).to_string())).collect()).ok()?;
    e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 2, c1: 0 }, 0).ok()?;
    let b = e.bytes(&l).ok()?;
    let knot = |links: &[(&str, &str)]| {
        let mut q = ooxml::Package::from_bytes(b.clone()).ok()?;
        for (from, to) in links {
            let rels = ooxml::parts::rels_path(from);
            let t = q.part(&rels).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_else(|| "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".into());
            let more: String = (0..20).map(|k| format!("<Relationship Id=\"k{k}\" Type=\"{R}/{}\" Target=\"/{to}\"/>", if to.contains("chart") { "chart" } else { "drawing" })).collect();
            q.set(&rels, t.replace("</Relationships>", &format!("{more}</Relationships>")).into_bytes());
            if !q.exists(to) {
                q.set(to, b"<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"/>".to_vec());
            }
        }
        q.write().ok()
    };
    let (d, c) = ("xl/drawings/drawing1.xml", "xl/charts/chart1.xml");
    let more = ["xl/drawings/drawing2.xml", "xl/drawings/drawing3.xml", "xl/drawings/drawing4.xml"];
    Some(vec![knot(&[(d, d), (c, c)])?, knot(&[(d, c), (c, d)])?, knot(&[(d, more[0]), (more[0], more[1]), (more[1], more[2]), (more[2], c)])?])
}
/// The charts of Office 2016: a sheet with one of each kind, a text and a slide with one, and all of them in ODF.
pub fn modern_charts() -> Option<Vec<Vec<u8>>> {
    use ooxml::chart::{carry, modern, preset};
    use spreadsheet::{edit::Editor, objects::CHARTS, Range, Workbook};
    let mut q = spreadsheet::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).ok()?;
    let mut e = Editor::from_package(q).ok()?;
    let t = [["Rama", "Hoja", "Luz", "Agua"], ["a", "a1", "3", "1"], ["", "a2", "-5", "2"], ["b", "b1", "4", "6"], ["", "b2", "40", "7"]];
    e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).ok()?;
    for k in 0..modern::COUNT {
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 4, c1: 2 + k as u32 % 2 }, CHARTS.len() + k).ok()?;
    }
    let xlsx = e.bytes(&l).ok()?;
    // As Excel leaves them, with hidden names in place of the ranges and no copy of the data, and two
    // frames that show the same one.
    let mut z = crate::mutate::unzip(&xlsx)?;
    testdir::charts::like_excel(&mut z);
    let d = z.iter_mut().find(|p| p.0 == "xl/drawings/drawing1.xml")?;
    let s = String::from_utf8(std::mem::take(&mut d.1)).ok()?;
    let (i, j) = (s.find("<xdr:oneCellAnchor")?, s.find("</xdr:oneCellAnchor>")? + "</xdr:oneCellAnchor>".len());
    d.1 = format!("{}{}{}", &s[..j], &s[i..j], &s[j..]).into_bytes();
    let excel = rezip(&z, true);
    let mut v = vec![odf::sheets::from_xlsx(&xlsx).ok()?.bytes, xlsx, excel];
    // In a text and in a slide, where nobody inserts them here: the usual one that they have is changed.
    let mut g = preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let (_, book) = carry::detached(None, &g, &Default::default()).ok()?;
    let mut text = document::edit::Editor::blank();
    let at = text.start();
    text.insert_chart((at, at), &g, book.clone()).ok()?;
    let mut slide = presentation::edit::Editor::blank();
    slide.insert_chart(0, &g, book, &mut Default::default()).ok()?;
    preset::set_kind(&mut g, preset::COUNT);
    let (kind, part) = (g.modern.clone()?, modern::write(&g));
    for (b, frame, around) in [(text.bytes().ok()?, "w:drawing", true), (slide.bytes().ok()?, "p:graphicFrame", false)] {
        let mut z = crate::mutate::unzip(&b)?;
        let old = z.iter().map(|p| p.0.clone()).find(|n| n.contains("/charts/chart") && n.ends_with(".xml"))?;
        let name = old.replace("charts/chart", "charts/chartex");
        for (n, b) in &mut z {
            if *n == old {
                (*n, *b) = (name.clone(), part.clone().into_bytes());
                continue;
            } else if n.contains("charts/_rels/") {
                *n = n.replace("_rels/chart", "_rels/chartex");
                continue;
            } else if !(n.ends_with(".xml") || n.ends_with(".rels")) {
                continue;
            }
            let mut s = String::from_utf8(std::mem::take(b)).ok()?;
            s = s.replace("charts/chart", "charts/chartex").replace("application/vnd.openxmlformats-officedocument.drawingml.chart+xml", modern::CONTENT_TYPE);
            if n.ends_with(".rels") {
                s = s.replace("http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\"", &format!("{}\"", modern::RELATIONSHIP));
            } else if let Some((i, j)) = s.find("<c:chart ").and_then(|c| Some((s[..c].rfind(&format!("<{frame}"))?, c + s[c..].find(&format!("</{frame}>"))? + frame.len() + 3))) {
                let own = s[i..j].replace("<c:chart ", "<cx:chart ").replace("xmlns:c=", "xmlns:cx=").replace(ooxml::chart::write::NAMESPACE, modern::NAMESPACE);
                let new = if around {
                    format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:cx1=\"{}\" Requires=\"cx1\">{own}</mc:Choice><mc:Fallback><w:t>no</w:t></mc:Fallback></mc:AlternateContent>", modern::needs(&kind).1)
                } else {
                    modern::alternate(&kind, "p", &own, (100, 100))
                };
                s.replace_range(i..j, &new);
            }
            *b = s.into_bytes();
        }
        // And one that is not known, a map, with a picture for whoever cannot draw it.
        let mut map = z.clone();
        for (_, b) in map.iter_mut().filter(|p| p.0 == name) {
            *b = part.replacen("layoutId=\"waterfall\"", "layoutId=\"regionMap\"", 1).into_bytes();
        }
        v.push(rezip(&map, true));
        let b = rezip(&z, true);
        v.push(if around { odf::text::from_docx(&b) } else { odf::slides::from_pptx(&b) }.ok()?.bytes);
        v.push(b);
    }
    Some(v)
}
/// Charts of a few KB that ask for much more: long names in many labels, caches that say to be long,
/// and rows with several levels repeated. Not so much that each round takes seconds: the limits have
/// tests of their own. `book`: an XLSX with charts, of which the first is changed.
fn greedy_charts(book: &[u8]) -> Vec<Vec<u8>> {
    let c = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    let c15 = "http://schemas.microsoft.com/office/drawing/2012/chart";
    let part = |body: String| format!("{X}<c:chartSpace xmlns:c=\"{c}\" xmlns:c15=\"{c15}\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><c:chart><c:plotArea><c:barChart>{body}</c:barChart></c:plotArea></c:chart></c:chartSpace>");
    let fields = "<a:fld id=\"{0}\" type=\"SERIESNAME\"><a:t>x</a:t></a:fld>".repeat(50);
    let labels: String = (0..200).map(|i| format!("<c:dLbl><c:idx val=\"{i}\"/><c:tx><c:rich><a:p>{fields}</a:p></c:rich></c:tx><c:showVal val=\"1\"/></c:dLbl>")).collect();
    let points: String = (0..200).map(|i| format!("<c:pt idx=\"{i}\"><c:v>1</c:v></c:pt>")).collect();
    let names = part(format!("<c:ser><c:tx><c:v>{}</c:v></c:tx><c:dLbls>{labels}</c:dLbls><c:val><c:numLit><c:ptCount val=\"200\"/>{points}</c:numLit></c:val></c:ser>", "N".repeat(20_000)));
    let level = "<c:lvl><c:pt idx=\"9999\"><c:v>a</c:v></c:pt></c:lvl>".repeat(6);
    let long = part(format!("<c:ser><c:cat><c:multiLvlStrRef><c:f>Datos!$A$1:$F$2</c:f><c:multiLvlStrCache><c:ptCount val=\"10000\"/>{level}</c:multiLvlStrCache></c:multiLvlStrRef></c:cat><c:val><c:numLit><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt></c:numLit></c:val><c:extLst><c:ext uri=\"{{02D57815-91ED-43cb-92C2-25804820EDAC}}\"><c15:datalabelsRange><c15:f>Datos!$A$1</c15:f><c15:dlblRangeCache><c:ptCount val=\"10000\"/></c15:dlblRangeCache></c15:datalabelsRange></c:ext></c:extLst></c:ser>").repeat(10));
    let mut v = vec![];
    for x in [names, long] {
        let mut z = crate::mutate::unzip(book).unwrap_or_default();
        if let Some(p) = z.iter_mut().find(|p| p.0.starts_with("xl/charts/chart")) {
            p.1 = x.into_bytes();
            v.push(rezip(&z, true));
        }
    }
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:chart=\"urn:oasis:names:tc:opendocument:xmlns:chart:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.3\"";
    let levels = "<text:list-item><text:p>g</text:p></text:list-item>".repeat(6);
    let series = "<chart:series chart:values-cell-range-address=\"local-table.$B$1:.$B$600\"/>".repeat(10);
    v.push(z(&[
        ("mimetype", "application/vnd.oasis.opendocument.spreadsheet".into()),
        ("content.xml", format!("{X}<office:document-content {ns}><office:body><office:spreadsheet><table:table table:name=\"H\"><table:table-row><table:table-cell><draw:frame svg:width=\"8cm\" svg:height=\"5cm\"><draw:object xlink:href=\"./Object 1\"/></draw:frame></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>")),
        ("Object 1/content.xml", format!("{X}<office:document-content {ns}><office:body><office:chart><chart:chart chart:class=\"chart:bar\"><chart:plot-area><chart:axis chart:dimension=\"x\"><chart:categories table:cell-range-address=\"local-table.$A$1:.$A$600\"/></chart:axis><chart:axis chart:dimension=\"y\"/>{series}</chart:plot-area><table:table table:name=\"local-table\"><table:table-rows><table:table-row table:number-rows-repeated=\"600\"><table:table-cell office:value-type=\"string\"><text:p>g</text:p><text:list>{levels}</text:list></table:table-cell><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>")),
    ]));
    v
}
/// An ODP with an object that calls another, which is not there: it is kept as it is.
fn object_that_lacks_another() -> Vec<u8> {
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
    let content = format!("{X}<office:document-content {ns} office:version=\"1.3\"><office:body><office:presentation><draw:page draw:name=\"a\"><draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"6cm\"><draw:object xlink:href=\"./Object 1\"/></draw:frame></draw:page></office:presentation></office:body></office:document-content>");
    z(&[("mimetype", "application/vnd.oasis.opendocument.presentation".into()), ("content.xml", content.clone()), ("Object 1/content.xml", content)])
}

/// A text with an area of each kind over a picture, and a version of itself inside.
fn with_versions() -> Option<Vec<u8>> {
    use odf::versions::{change, Change, Version};
    use ooxml::image_map::{Area, ImageMap, Zone};
    let mut e = document::edit::Editor::blank();
    let at = e.start();
    e.insert_image((at, at), pictures().swap_remove(0), "jpg", 40, 24).ok()?;
    let id = e.object_at(at)?;
    let zones = [Zone::Rect([0.1, 0.1, 0.3, 0.3]), Zone::Circle([0.6, 0.5, 0.2]), Zone::Polygon(vec![[0.1, 0.9], [0.9, 0.9], [0.5, 0.6]])];
    e.set_image_map((at, at), id, &ImageMap(zones.into_iter().map(|z| Area::new(z, "https://example.org/")).collect())).ok()?;
    let b = odf::text::from_docx(&e.bytes().ok()?).ok()?.bytes;
    change(&b, &Change::Add(Version { comment: "c".into(), date: "2026-01-31T10:20:30".into(), ..Default::default() })).ok()
}
/// A master document, with chapters in the text, in a list and inside another section.
fn master() -> Vec<u8> {
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
    let s = |n: &str, more: &str| format!("<text:section text:name=\"{n}\" text:protected=\"true\"><text:section-source xlink:href=\"../{n}.odt\"{more}/><text:p>old {n}</text:p></text:section>");
    let body = format!("<text:p>Title<text:ruby><text:ruby-base>a<text:a xlink:href=\"x\">b</text:a></text:ruby-base><text:ruby-text>c</text:ruby-text></text:ruby><text:ruby><text:ruby-base>d</text:ruby-base><text:ruby-text>e</text:ruby-text></text:ruby></text:p>{}<text:section text:name=\"in\"><text:p>x</text:p>{}</text:section><text:list><text:list-item><text:p>1</text:p>{}</text:list-item></text:list>{}", s("a", ""), s("b", ""), s("c", " text:section-name=\"X\""), s("d%20e", ""));
    z(&[
        ("mimetype", "application/vnd.oasis.opendocument.text-master".into()),
        ("content.xml", format!("{X}<office:document-content {ns} office:version=\"1.3\"><office:body><office:text text:global=\"true\">{body}</office:text></office:body></office:document-content>")),
    ])
}
/// Four text boxes, the text of the first one going on in the next two.
fn linked_boxes() -> Option<Vec<u8>> {
    use document::edit::{Editor, NewShape, ShapeKind, TextPos};
    let mut e = Editor::blank();
    let mut v = vec![];
    for i in 0..4 {
        let text = if i == 0 { "one two three four\nfive six seven\neight".into() } else { String::new() };
        let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: None, text, width: 60., height: 20., x: None, y: 0. };
        let at = e.start();
        let s = e.insert_shape((at, at), &f).ok()?;
        v.push(e.object_at(TextPos { p: s.0.p, i: s.0.i.checked_sub(1)? })?);
        let at = e.start();
        e.split((at, at)).ok()?;
    }
    let at = e.start();
    e.link_boxes((at, at), v[0], v[1]).ok()?;
    e.link_boxes((at, at), v[1], v[2]).ok()?;
    e.bytes().ok()
}

/// A text and a sheet with macros, called by the document, by a sheet and by a shape.
fn macros() -> Vec<Vec<u8>> {
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:script=\"urn:oasis:names:tc:opendocument:xmlns:script:1.0\" xmlns:dom=\"http://www.w3.org/2001/xml-events\" office:version=\"1.3\"";
    let on = |e: &str| format!("<office:event-listeners><script:event-listener script:language=\"ooo:script\" script:event-name=\"dom:{e}\" xlink:href=\"vnd.sun.star.script:Standard.M.Main?language=Basic&amp;location=document\" xlink:type=\"simple\"/></office:event-listeners>");
    let shape = format!("<draw:rect draw:name=\"R\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"3cm\" svg:height=\"2cm\"><svg:title>t</svg:title>{}</draw:rect>", on("click"));
    let sheet = format!("<office:spreadsheet><table:table table:name=\"A &amp; B\">{}<table:shapes>{shape}</table:shapes><table:table-row><table:table-cell office:value-type=\"string\"><text:p>x</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet>", on("select"));
    let module = "<!DOCTYPE script:module PUBLIC \"-//OpenOffice.org//DTD OfficeDocument 1.0//EN\" \"module.dtd\"><script:module xmlns:script=\"http://openoffice.org/2000/script\" script:name=\"M\" script:language=\"StarBasic\">Sub Main&#10;End Sub</script:module>";
    [("text", format!("<office:text><text:p>x{shape}</text:p></office:text>")), ("spreadsheet", sheet)]
        .map(|(kind, body)| {
            let kind = format!("application/vnd.oasis.opendocument.{kind}");
            let entry = |p: &str, t: &str| format!("<manifest:file-entry manifest:full-path=\"{p}\" manifest:media-type=\"{t}\"/>");
            let list = [entry("/", &kind), entry("content.xml", "text/xml"), entry("Basic/Standard/M.xml", "text/xml"), entry("Scripts/python/a.py", "")].concat();
            z(&[
                ("mimetype", kind),
                ("content.xml", format!("{X}<office:document-content {ns}><office:scripts>{}</office:scripts><office:body>{body}</office:body></office:document-content>", on("load"))),
                ("Basic/Standard/M.xml", format!("{X}{module}")),
                ("Scripts/python/a.py", "print()".into()),
                ("META-INF/manifest.xml", format!("{X}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\">{list}</manifest:manifest>")),
            ])
        })
        .into()
}

/// Frames of Word (of several paragraphs, as wide as their text, of the bottom of the page), user
/// fields with the type and the format they have in OpenDocument, a condition and the name of a
/// page style.
fn frames() -> Option<Vec<u8>> {
    let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().ok()?).ok()?;
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:ro=\"urn:rustyoffice:odf\"";
    let p = |frame: &str, t: &str| format!("<w:p><w:pPr>{frame}</w:pPr>{t}</w:p>");
    let r = |t: &str| format!("<w:r><w:t>{t}</w:t></w:r>");
    let a = "<w:framePr w:w=\"3600\" w:hSpace=\"180\" w:wrap=\"around\" w:vAnchor=\"page\" w:hAnchor=\"page\" w:x=\"7000\" w:y=\"1500\"/>";
    let b = "<w:framePr w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"margin\" w:xAlign=\"right\" w:y=\"1\"/>";
    let c = "<w:framePr w:w=\"7920\" w:h=\"1980\" w:hRule=\"exact\" w:vSpace=\"60\" w:wrap=\"notBeside\" w:hAnchor=\"page\" w:xAlign=\"center\" w:yAlign=\"bottom\"/>";
    let field = "<w:fldSimple w:instr=\" DOCVARIABLE &quot;Total&quot; \" ro:format=\"#,##0.00 [$€-C0A]\"><w:r><w:t>1.234,50 €</w:t></w:r></w:fldSimple><w:fldSimple w:instr=\"IF 1 = 1 &quot;sí&quot; &quot;no&quot;\"><w:r><w:t>sí</w:t></w:r></w:fldSimple>";
    let body = [p(a, &r("Sra. Pérez")), p(a, &r("Calle Mayor 1")), p("", &(r("Texto que va alrededor") + field)), p(b, &r("7")), p(c, &r("Sobre")), p("", &r("Fin"))].concat();
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}<w:sectPr ro:page=\"Apaisada\"><w:pgSz w:w=\"16838\" w:h=\"11906\"/></w:sectPr></w:body></w:document>").into_bytes());
    q.set("word/settings.xml", format!("<w:settings {ns}><w:docVars><w:docVar w:name=\"Total\" w:val=\"1.234,50 €\" ro:type=\"currency\" ro:currency=\"EUR\" ro:value=\"1234.5\"/></w:docVars></w:settings>").into_bytes());
    q.write().ok()
}

/// Named sections (hidden, protected, one in another), notes that start again on each page and a
/// group of shapes.
fn sections() -> Option<Vec<u8>> {
    use document::edit::{Editor, NewShape, NoteNumbering, ShapeKind, TextPos};
    use document::{NamedSection, NoteRestart};
    let mut e = Editor::blank();
    let s = e.start();
    e.write((s, s), "uno\ndos\ntres\ncuatro\ncinco", &[]).ok()?;
    let ids = std::iter::successors(Some(e.start().p), |p| e.neighbor(*p, 1)).take(5).collect::<Vec<_>>();
    let at = |k: usize| TextPos { p: ids[k.min(ids.len() - 1)], i: 0 };
    let named = |name: &str, hidden, protected| NamedSection { name: name.into(), hidden, protected, ..Default::default() };
    e.insert_note((at(0), at(0)), false).ok()?;
    e.insert_note((at(1), at(1)), false).ok()?;
    e.set_note_numbering((at(0), at(0)), false, &NoteNumbering { restart: NoteRestart::Page, ..Default::default() }).ok()?;
    let mut items = vec![];
    for (i, x) in [100., 200.].into_iter().enumerate() {
        let f = NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF0000), shape_outline: None, text: "a".into(), width: 60., height: 30., x: Some(x), y: 10. };
        e.insert_shape((at(4), at(4)), &f).ok()?;
        items.push((e.object_at(at(4))?, [x, 80. + 40. * i as f32, 60., 30.]));
    }
    e.group_objects((at(4), at(4)), &items, at(4).p, 70.).ok()?;
    e.insert_named_section((at(1), at(3)), &named("Fuera", false, false)).ok()?;
    e.insert_named_section((at(2), at(2)), &NamedSection { key: Some(document::SectionKey::new("a")), ..named("Fija", false, true) }).ok()?;
    e.insert_named_section((at(3), at(3)), &named("Oculta", true, false)).ok()?;
    e.bytes().ok()
}

/// Fields of every kind (complex, simple, nested, form fields), drop caps in a paragraph and in
/// a style, line numbering in two sections, a font inside; plus the test file of `binary`.
pub fn docx() -> Vec<Vec<u8>> {
    let w = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    let field = |instr: &str, shown: &str| format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    let mut body = String::new();
    body += "<w:p><w:pPr><w:framePr w:dropCap=\"drop\" w:lines=\"3\" w:hSpace=\"120\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/></w:pPr><w:r><w:rPr><w:sz w:val=\"96\"/></w:rPr><w:t>E</w:t></w:r></w:p>";
    body += "<w:p><w:r><w:t xml:space=\"preserve\">ra una vez un texto largo que ocupa varias líneas para que la letra capital caiga a su lado y se numeren las líneas. </w:t></w:r></w:p>";
    body += "<w:p><w:pPr><w:pStyle w:val=\"Capital\"/></w:pPr><w:r><w:t>M</w:t></w:r></w:p><w:p><w:r><w:t>argen.</w:t></w:r></w:p>";
    body += "<w:p><w:pPr><w:framePr w:dropCap=\"margin\" w:lines=\"2\"/><w:suppressLineNumbers/></w:pPr><w:r><w:t>Z</w:t></w:r></w:p><w:p><w:r><w:t>o</w:t></w:r></w:p>";
    let table = |place: &str, t: &str| format!("<w:tbl><w:tblPr>{place}</w:tblPr><w:tblGrid><w:gridCol w:w=\"1500\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:tc></w:tr></w:tbl>");
    body += &table("<w:tblpPr w:leftFromText=\"141\" w:topFromText=\"60\" w:vertAnchor=\"text\" w:horzAnchor=\"margin\" w:tblpX=\"-300\" w:tblpY=\"200\"/><w:tblOverlap w:val=\"never\"/>", "a");
    body += &table("<w:tblpPr w:vertAnchor=\"page\" w:horzAnchor=\"page\" w:tblpXSpec=\"right\" w:tblpYSpec=\"bottom\"/>", "b");
    body += "<w:p><w:r><w:t>Alrededor de las dos.</w:t></w:r></w:p>";
    let mut p = String::from("<w:p>");
    for (a, over, base) in [("distributeSpace", "ab", "<w:r><w:t>c</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>d</w:t></w:r>"), ("right", "a long guide", "<w:ins w:id=\"9\" w:author=\"a\"><w:r><w:t>e</w:t></w:r></w:ins>")] {
        p += &format!("<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val=\"{a}\"/><w:hps w:val=\"10\"/><w:hpsRaise w:val=\"18\"/></w:rubyPr><w:rt><w:r><w:t>{over}</w:t></w:r></w:rt><w:rubyBase>{base}</w:rubyBase></w:ruby></w:r>");
    }
    for (i, s) in [
        ("PAGE", "1"),
        ("NUMPAGES", "3"),
        ("SECTIONPAGES", "1"),
        ("DATE \\@ \"dd/MM/yyyy HH:mm\"", "01/01/2000"),
        ("SAVEDATE \\@ \"yyyy\"", "1999"),
        ("CREATEDATE", "x"),
        ("TIME", "12:00"),
        ("FILENAME \\p", "a.docx"),
        ("AUTHOR", "yo"),
        ("TITLE \\* Upper", "t"),
        ("NUMWORDS", "10"),
        ("PAGE \\* roman", "i"),
        ("PAGE \\* ALPHABETIC", "A"),
        ("SEQ Figura \\* ARABIC", "1"),
        ("SEQ Figura \\r 7", "7"),
        ("REF _Ref1 \\h", "ref"),
        ("PAGEREF _Ref1 \\h", "1"),
        ("MERGEFIELD Nombre", "«Nombre»"),
        ("IF 1 = 1 \"sí\" \"no\"", "sí"),
        ("= 2 * 3 \\# \"0.00\"", "6"),
        ("HYPERLINK \"http://example.com\"", "enlace"),
        ("TOC \\o \"1-3\"", "índice"),
        ("STYLEREF \"Heading 1\"", "h"),
        ("DOCPROPERTY Company", "c"),
        ("SYMBOL 65", "A"),
        ("QUOTE \"hola\"", "hola"),
    ] {
        p += &field(i, s);
        p += "<w:r><w:t xml:space=\"preserve\"> </w:t></w:r>";
    }
    p += "<w:fldSimple w:instr=\" NUMPAGES \"><w:r><w:t>3</w:t></w:r></w:fldSimple>";
    p += "<w:fldSimple w:instr=\"MERGEFIELD Ciudad \\* MERGEFORMAT\"><w:r><w:t>«Ciudad»</w:t></w:r></w:fldSimple>";
    // Nested: a field inside the instruction of another.
    p += "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>IF </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r><w:r><w:instrText> = 1 \"uno\" \"otro\"</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>uno</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    // Form fields.
    p += "<w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"Texto1\"/><w:enabled/><w:textInput><w:default w:val=\"escriba\"/><w:maxLength w:val=\"20\"/></w:textInput></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMTEXT </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>escriba</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    p += "<w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"Casilla\"/><w:checkBox><w:size w:val=\"20\"/><w:default w:val=\"1\"/></w:checkBox></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMCHECKBOX </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    p += "<w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"Lista\"/><w:ddList><w:result w:val=\"1\"/><w:listEntry w:val=\"a\"/><w:listEntry w:val=\"b\"/></w:ddList></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMDROPDOWN </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    p += "<w:bookmarkStart w:id=\"0\" w:name=\"_Ref1\"/><w:r><w:t>marcado</w:t></w:r><w:bookmarkEnd w:id=\"0\"/></w:p>";
    body += &p;
    body += "<w:p><w:pPr><w:sectPr><w:lnNumType w:countBy=\"2\" w:start=\"5\" w:restart=\"newPage\" w:distance=\"360\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\"/><w:cols w:num=\"2\" w:space=\"720\"/></w:sectPr></w:pPr></w:p>";
    body += "<w:p><w:r><w:t>Segunda sección.</w:t></w:r></w:p>";
    // Letters with features of the font, transparent and turned; the last line of a justified one.
    body += "<w:p xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w:pPr><w:snapToGrid w:val=\"0\"/><w:jc w:val=\"distribute\"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"Redondos:onum&amp;-liga\"/><w14:textFill><w14:solidFill><w14:srgbClr w14:val=\"FF0000\"><w14:alpha w14:val=\"60000\"/></w14:srgbClr></w14:solidFill></w14:textFill><w14:ligatures w14:val=\"all\"/><w14:numForm w14:val=\"oldStyle\"/><w14:stylisticSets><w14:styleSet w14:id=\"3\"/></w14:stylisticSets></w:rPr><w:t xml:space=\"preserve\">Oficina 12 </w:t></w:r><w:r><w:rPr><w:u w:val=\"single\"/><w:eastAsianLayout w:vert=\"1\" w:vertCompress=\"1\"/></w:rPr><w:t>girado</w:t></w:r></w:p>";
    body += "<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rId2\"/><w:lnNumType w:countBy=\"1\" w:restart=\"continuous\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\"/><w:pgNumType w:fmt=\"upperRoman\" w:start=\"4\"/><w:docGrid w:type=\"lines\" w:linePitch=\"360\"/></w:sectPr>";
    let styles = format!(
        "{X}<w:styles {w}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Cuadros\" w:hAnsi=\"Redondos\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Capital\"><w:name w:val=\"Capital\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:framePr w:dropCap=\"drop\" w:lines=\"4\" w:hSpace=\"0\" w:wrap=\"around\"/></w:pPr><w:rPr><w:color w:val=\"C00000\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr></w:style></w:styles>"
    );
    let header = format!("{X}<w:hdr {w}><w:p>{}<w:r><w:t xml:space=\"preserve\"> / </w:t></w:r>{}</w:p></w:hdr>", field("PAGE", "1"), field("NUMPAGES", "1"));
    let settings = format!("{X}<w:settings {w}><w:updateFields w:val=\"true\"/></w:settings>");
    let (key, font) = ooxml::font_table::obfuscated(&pdf_import::hostile::squares(12));
    let fonts = format!("{X}<w:fonts {w}><w:font w:name=\"Cuadros\"><w:family w:val=\"swiss\"/><w:embedRegular r:id=\"rId1\" w:fontKey=\"{key}\"/><w:embedBold r:id=\"rId1\" w:fontKey=\"{key}\"/></w:font><w:font w:name=\"Redondos\"><w:altName w:val=\"Cuadros\"/><w:family w:val=\"roman\"/><w:pitch w:val=\"variable\"/></w:font></w:fonts>");
    let docx = z(&[
        (
            "[Content_Types].xml",
            types(&[
                ("word/document.xml", "wordprocessingml.document.main+xml"),
                ("word/styles.xml", "wordprocessingml.styles+xml"),
                ("word/header1.xml", "wordprocessingml.header+xml"),
                ("word/settings.xml", "wordprocessingml.settings+xml"),
                ("word/fontTable.xml", "wordprocessingml.fontTable+xml"),
            ]),
        ),
        ("_rels/.rels", rels(&[("rId1", "officeDocument", "word/document.xml")])),
        ("word/_rels/document.xml.rels", rels(&[("rId1", "styles", "styles.xml"), ("rId2", "header", "header1.xml"), ("rId3", "settings", "settings.xml"), ("rId4", "fontTable", "fontTable.xml")])),
        ("word/_rels/fontTable.xml.rels", rels(&[("rId1", "font", "fonts/font1.odttf")])),
        ("word/fontTable.xml", fonts),
        ("word/document.xml", format!("{X}<w:document {w}><w:body>{body}</w:body></w:document>")),
        ("word/styles.xml", styles),
        ("word/header1.xml", header),
        ("word/settings.xml", settings),
    ]);
    let mut q = ooxml::Package::from_bytes(docx).expect("the seed of the fields");
    q.set("word/fonts/font1.odttf", font);
    let docx = q.write().expect("the seed of the fields");
    let sections = sections().expect("the seed of the named sections");
    let foreign = foreign().expect("the seed of what other programs leave");
    vec![page_numbers().expect("the seed of the numbers of the pages"), foreign, word_only().expect("the seed of what only a DOCX says"), zones().expect("the seed of the protected document"), sections, linked_boxes().expect("the seed of the linked boxes"), frames().expect("the seed of the frames"), docx, contents().expect("the seed of the tables of contents"), fontwork_text().expect("the seed of WordArt"), include_bytes!("../../binary/tests/fixtures/mixed.docx").to_vec(), include_bytes!("../../odf/tests/fixtures/shapes.docx").to_vec()]
}

/// The number of the page where it is known late: in a long paragraph, in rows inside a cell, joined and whole,
/// in turned text, in notes that wait for the next pages and in a box, on pages of a few lines.
fn page_numbers() -> Option<Vec<u8>> {
    let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().ok()?).ok()?;
    let field = |f: &str| format!("<w:fldSimple w:instr=\" {f} \"><w:r><w:t>1</w:t></w:r></w:fldSimple><w:r><w:t xml:space=\"preserve\"> hoja </w:t></w:r>");
    let text = |n: usize| (0..n).map(|i| field(["PAGE", "PAGE \\* roman", "PAGE \\* ArabicDash"][i % 3])).collect::<String>();
    let p = |n: usize| format!("<w:p>{}</w:p>", text(n));
    let row = |whole: bool, cells: &[(&str, String)]| {
        let cells: String = cells.iter().map(|(say, t)| format!("<w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/>{say}</w:tcPr>{t}</w:tc>")).collect();
        format!("<w:tr><w:trPr>{}</w:trPr>{cells}</w:tr>", if whole { "<w:cantSplit/>" } else { "" })
    };
    let table = |rows: String| format!("<w:tbl><w:tblPr><w:tblW w:w=\"4000\" w:type=\"dxa\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>{rows}</w:tbl>");
    let joined: String = (0..5).map(|i| row(i % 2 == 0, &[(if i == 0 { "<w:vMerge w:val=\"restart\"/>" } else { "<w:vMerge/>" }, if i == 0 { p(4) } else { "<w:p/>".into() }), ("", p(3))])).collect();
    let inner = table(joined + &row(true, &[("<w:textDirection w:val=\"btLr\"/>", p(1)), ("", p(9))]));
    let deeper = table(row(false, &[("", format!("{inner}{}", p(1))), ("", p(20))]));
    let shape = format!("<w:p><w:r><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\"><v:rect style=\"width:150pt;height:60pt\"><v:textbox><w:txbxContent>{}{}</w:txbxContent></v:textbox></v:rect></w:pict></w:r></w:p>", p(3), table(row(false, &[("", p(1)), ("", p(1))])));
    let marks: String = (1..5).map(|i| format!("<w:r><w:footnoteReference w:id=\"{i}\"/></w:r>")).collect();
    let notes: String = (1..5).map(|i| format!("<w:footnote w:id=\"{i}\">{}{}</w:footnote>", p(12), if i == 2 { deeper.clone() + "<w:p/>" } else { String::new() })).collect();
    let body = format!("{}{}<w:p>{}{marks}</w:p>{shape}{}", p(60), table(row(false, &[("", format!("{deeper}{}", p(2))), ("", p(5))])), text(2), p(2));
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    let page = "<w:sectPr><w:pgSz w:w=\"7000\" w:h=\"4000\"/><w:pgMar w:top=\"600\" w:right=\"600\" w:bottom=\"600\" w:left=\"600\" w:header=\"200\" w:footer=\"200\"/><w:pgNumType w:start=\"7\"/></w:sectPr>";
    q.set("word/document.xml", format!("{X}<w:document {ns}><w:body>{body}{page}</w:body></w:document>").into_bytes());
    q.set("word/footnotes.xml", format!("{X}<w:footnotes {ns}>{notes}</w:footnotes>").into_bytes());
    let mut change = |n: &str, from: &str, to: &str| {
        let x = String::from_utf8(q.part(n).ok()?).ok()?;
        q.set(n, x.replacen(from, to, 1).into_bytes());
        Some(())
    };
    change("word/_rels/document.xml.rels", "</Relationships>", "<Relationship Id=\"rId88\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes\" Target=\"footnotes.xml\"/></Relationships>")?;
    change("[Content_Types].xml", "</Types>", "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/></Types>")?;
    q.write().ok()
}

/// What only a PPTX says and its ODP carries along: letters, lines, effects, clicks, places and settings.
fn point_only() -> Option<Vec<u8>> {
    let mut q = ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().ok()?).ok()?;
    let stops = "<a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst><a:lin ang=\"0\" scaled=\"0\"/>";
    let shape = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"90\" name=\"F\"><a:hlinkClick r:id=\"rId77\" action=\"ppaction://program\" highlightClick=\"1\"/><a:hlinkHover r:id=\"\" action=\"ppaction://macro?name=m\"/></p:cNvPr><p:cNvSpPr><a:spLocks noTextEdit=\"1\"/></p:cNvSpPr><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val=\"accent1\"><a:shade val=\"50000\"/></a:schemeClr></a:solidFill><a:ln w=\"50000\" cmpd=\"tri\"><a:gradFill>{stops}</a:gradFill><a:headEnd type=\"triangle\" w=\"lg\" len=\"sm\"/></a:ln><a:effectLst><a:innerShdw blurRad=\"63500\"><a:srgbClr val=\"000000\"/></a:innerShdw></a:effectLst><a:sp3d prstMaterial=\"metal\"><a:bevelT w=\"63500\"/></a:sp3d></p:spPr><p:txBody><a:bodyPr vertOverflow=\"clip\"/><a:lstStyle/><a:p><a:pPr algn=\"dist\" fontAlgn=\"ctr\"><a:buAutoNum type=\"hebrew2Minus\"/></a:pPr><a:r><a:rPr kern=\"1200\" altLang=\"en-US\"><a:gradFill>{stops}</a:gradFill><a:sym typeface=\"Wingdings\"/><a:hlinkMouseOver r:id=\"\" action=\"ppaction://hlinkshowjump?jump=nextslide\"/></a:rPr><a:t>a</a:t></a:r><a:fld id=\"{{0C1E7B52-6D0A-4B7E-9C5B-3A0D6E2F9B14}}\" type=\"footer\"><a:rPr/><a:t>b</a:t></a:fld></a:p></p:txBody></p:sp>");
    let mut change = |n: &str, from: &str, to: &str| {
        let x = String::from_utf8(q.part(n).ok()?).ok()?;
        q.set(n, x.replacen(from, to, 1).into_bytes());
        Some(())
    };
    change("ppt/slides/slide1.xml", "</p:spTree>", &format!("{shape}</p:spTree>"))?;
    change("ppt/slides/_rels/slide1.xml.rels", "</Relationships>", "<Relationship Id=\"rId77\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"calc\" TargetMode=\"External\"/></Relationships>")?;
    change("ppt/presentation.xml", "<p:presentation ", "<p:presentation showSpecialPlsOnTitleSld=\"0\" ")?;
    change("ppt/slideMasters/slideMaster1.xml", "<p:txStyles>", "<p:hf hdr=\"0\"/><p:txStyles>")?;
    q.write().ok()
}

/// What only a DOCX says and its ODT carries along: fields that ODF lacks, tabs to a side of the page, places in
/// parts of it, controls around a paragraph, borders and lines of its own.
fn word_only() -> Option<Vec<u8>> {
    let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().ok()?).ok()?;
    let field = |i: &str| format!("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>{i}</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>");
    let body = [
        field("ADVANCE \\u 6"),
        "<w:bookmarkStart w:id=\"7\" w:name=\"m\"/><w:p><w:pPr><w:mirrorIndents/><w:pBdr><w:top w:val=\"wave\" w:sz=\"6\" w:space=\"1\" w:color=\"FF0000\"/></w:pBdr></w:pPr><w:r><w:rPr><w:effect w:val=\"shimmer\"/><w:snapToGrid w:val=\"0\"/></w:rPr><w:t>a</w:t><w:sym w:font=\"Wingdings\" w:char=\"F04A\"/><w:ptab w:relativeTo=\"margin\" w:alignment=\"right\" w:leader=\"dot\"/><w:br w:clear=\"all\"/></w:r></w:p><w:bookmarkEnd w:id=\"7\"/>".into(),
        "<w:p><w:r><w:drawing><wp:anchor xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:wp14=\"http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"1\" behindDoc=\"0\" locked=\"1\" layoutInCell=\"0\" allowOverlap=\"0\"><wp:simplePos x=\"0\" y=\"0\"/><mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"wp14\"><wp:positionH relativeFrom=\"page\"><wp14:pctPosHOffset>20000</wp14:pctPosHOffset></wp:positionH></mc:Choice><mc:Fallback><wp:positionH relativeFrom=\"page\"><wp:posOffset>1524000</wp:posOffset></wp:positionH></mc:Fallback></mc:AlternateContent><wp:positionV relativeFrom=\"page\"><wp:posOffset>9</wp:posOffset></wp:positionV><wp:extent cx=\"900000\" cy=\"900000\"/><wp:wrapNone/><wp:docPr id=\"5\" name=\"s\" title=\"t\"/><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic><wp14:sizeRelH relativeFrom=\"margin\"><wp14:pctWidth>50000</wp14:pctWidth></wp14:sizeRelH></wp:anchor></w:drawing></w:r></w:p>".into(),
        "<w:sdt><w:sdtPr><w:alias w:val=\"n\"/><w:temporary/><w:text w:multiLine=\"1\"/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>c</w:t></w:r></w:p></w:sdtContent></w:sdt>".into(),
        "<w:tbl><w:tblPr><w:tblCaption w:val=\"T\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:trPr><w:hidden/><w:jc w:val=\"right\"/></w:trPr><w:tc><w:tcPr><w:tcBorders><w:tl2br w:val=\"single\" w:sz=\"4\"/></w:tcBorders><w:noWrap/></w:tcPr><w:p/></w:tc></w:tr></w:tbl>".into(),
    ]
    .concat();
    let x = String::from_utf8(q.part("word/document.xml").ok()?).ok()?;
    let at = x.find("<w:sectPr").or_else(|| x.find("</w:body>"))?;
    q.set("word/document.xml", format!("{}{body}{}", &x[..at], &x[at..]).into_bytes());
    q.write().ok()
}

/// Protected, with parts that everybody may change: in a line, of whole paragraphs, in a cell, one inside another.
fn zones() -> Option<Vec<u8>> {
    let mut e = document::edit::Editor::blank();
    let at = (e.start(), e.start());
    e.protect(at, ooxml::protection::Allows::Nothing, "").ok()?;
    let mut q = ooxml::Package::from_bytes(e.bytes().ok()?).ok()?;
    let from = |id: u32, who: &str| format!("<w:permStart w:id=\"{id}\" {who}/>");
    let all = "w:edGrp=\"everyone\"";
    let run = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
    let to = |id: u32| format!("<w:permEnd w:id=\"{id}\"/>");
    let body = format!(
        "<w:p>{}{}{}{}{}{}{}{}</w:p>{}<w:p>{}</w:p><w:p><w:pPr><w:jc w:val=\"right\"/></w:pPr>{}</w:p>{}<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:p>{}{}{}</w:p></w:tc></w:tr></w:tbl><w:p>{}{}{}</w:p>",
        run("a "), from(1, all), run("b "), from(2, all), run("c"), to(2), to(1), run(" d"),
        from(3, all), run("e"), run("f"), to(3),
        from(4, all), run("g"), to(4),
        from(5, "w:ed=\"someone\" w:colFirst=\"0\" w:colLast=\"1\""), run("h"), to(5),
    );
    let x = String::from_utf8(q.part("word/document.xml").ok()?).ok()?;
    let at = x.find("<w:sectPr").or_else(|| x.find("</w:body>"))?;
    q.set("word/document.xml", format!("{}{body}{}", &x[..at], &x[at..]).into_bytes());
    q.write().ok()
}

/// The old drawings, the border of letters and embedded content of each kind, one with more inside.
fn foreign() -> Option<Vec<u8>> {
    let pict = |x: &str| format!("<w:p><w:r><w:pict>{x}</w:pict></w:r></w:p>");
    let mut body = pict("<v:shapetype id=\"t\" coordsize=\"21600,21600\" adj=\"5400\" path=\"m@0,l@1,21600,21600,0xe\"><v:formulas><v:f eqn=\"val #0\"/><v:f eqn=\"sum width 0 #0\"/></v:formulas></v:shapetype><v:shape type=\"#t\" style=\"width:80pt;height:40pt;rotation:30;flip:x\" fillcolor=\"red\"/>");
    body += &pict("<v:line from=\"0,0\" to=\"50pt,20pt\" strokeweight=\"2pt\"><v:stroke dashstyle=\"dash\" endarrow=\"block\"/></v:line>");
    body += &pict("<v:polyline points=\"0,40pt,40pt,0,80pt,40pt\" filled=\"t\"/>");
    body += &pict("<v:group style=\"width:100pt;height:50pt\" coordsize=\"200,100\"><v:oval style=\"left:100;top:50;width:100;height:50\"/><v:roundrect style=\"width:50;height:50\" arcsize=\"0.3\"><v:textbox><w:txbxContent><w:p/></w:txbxContent></v:textbox></v:roundrect></v:group>");
    body += "<w:p><w:r><w:rPr><w:bdr w:val=\"double\" w:sz=\"8\" w:space=\"1\" w:color=\"FF0000\"/><w:u w:val=\"words\"/></w:rPr><w:t>a b</w:t></w:r></w:p>";
    let parts = ["a.html", "a.rtf", "a.txt", "a.docx"];
    for i in 0..parts.len() {
        body += &format!("<w:altChunk r:id=\"c{i}\"/>");
    }
    let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().ok()?).ok()?;
    let mut change = |part: &str, before: &str, what: String| {
        let x = String::from_utf8(q.part(part).ok()?).ok()?;
        x.contains(before).then(|| q.set(part, x.replacen(before, &(what + before), 1).into_bytes()))
    };
    change("[Content_Types].xml", "</Types>", "<Default Extension=\"html\" ContentType=\"text/html\"/><Default Extension=\"rtf\" ContentType=\"application/rtf\"/><Default Extension=\"txt\" ContentType=\"text/plain\"/><Default Extension=\"docx\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document\"/>".into())?;
    let rel = |(i, n): (usize, &&str)| format!("<Relationship Id=\"c{i}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/aFChunk\" Target=\"{n}\"/>");
    change("word/_rels/document.xml.rels", "</Relationships>", parts.iter().enumerate().map(rel).collect())?;
    let x = String::from_utf8(q.part("word/document.xml").ok()?).ok()?;
    let at = x.find("<w:sectPr").or_else(|| x.find("</w:body>"))?;
    let x = format!("{}{body}{}", &x[..at], &x[at..]).replacen("<w:document ", "<w:document xmlns:v=\"urn:schemas-microsoft-com:vml\" ", 1);
    q.set("word/document.xml", x.into_bytes());
    q.set("word/a.html", b"<p>a <b>b</b></p><table><tr><td>c</td></tr></table>".to_vec());
    q.set("word/a.rtf", b"{\\rtf1 a\\par {\\i b}}".to_vec());
    q.set("word/a.txt", b"a\nb".to_vec());
    // Each of them is there many times, and they say much in few bytes.
    q.set("word/b.txt", b"a\n".repeat(500));
    q.set("word/b.html", [b"<html>".to_vec(), b"<p>a".repeat(200)].concat());
    let again: String = ["d0", "d1", "c3"].iter().map(|c| format!("<w:altChunk r:id=\"{c}\"/>")).collect::<String>().repeat(5);
    for (part, before, what) in [
        ("word/_rels/document.xml.rels", "</Relationships>", ["b.txt", "b.html"].iter().enumerate().map(|(i, n)| rel((i, n)).replace("\"c", "\"d")).collect::<String>()),
        ("word/document.xml", "<w:sectPr", again),
    ] {
        let x = String::from_utf8(q.part(part).ok()?).ok()?;
        q.set(part, x.contains(before).then(|| x.replacen(before, &(what + before), 1))?.into_bytes());
    }
    // It has itself inside.
    let inner = q.write().ok()?;
    let mut q = ooxml::Package::from_bytes(inner.clone()).ok()?;
    q.set("word/a.docx", inner);
    q.write().ok()
}

/// The legacy test files of `binary` (made with LibreOffice from hand-written documents), and
/// the same with a password.
/// Documents with others inside, and the containers of OLE they may come in.
pub fn embedded() -> Vec<Vec<u8>> {
    use ooxml::embedded::by_ext;
    let mut v = vec![];
    let mut q = spreadsheet::blank::template("Datos");
    let (Ok(xlsx), Ok(docx)) = (q.write(), document::edit::Editor::blank().bytes()) else { return v };
    let Ok(odt) = odf::text::from_docx(&docx).map(|c| c.bytes) else { return v };
    let native = {
        let mut r = vec![2, 0];
        r.extend(b"nota.txt\0C:\\nota.txt\0\0\0\x03\0\x03\0\0\0C:\0\x04\0\0\0hola");
        let mut b = (r.len() as u32).to_le_bytes().to_vec();
        b.extend(r);
        b
    };
    let ole = [("Package", xlsx.clone()), ("EmbeddedOdf", odt.clone()), ("\u{1}Ole10Native", native), ("CONTENTS", b"%PDF-1.4 nada".to_vec())].map(|(n, b)| crate::cfb::write(&[("\u{1}CompObj".into(), vec![0; 40]), (n.into(), b)]));
    let png = z(&[("x", String::new())]);
    let inside = [(xlsx, "xlsx"), (odt, "odt"), (ole[2].clone(), "docx")];
    let mut e = document::edit::Editor::blank();
    let mut s = (e.start(), e.start());
    for (b, ext) in &inside {
        let Some(f) = by_ext(ext) else { continue };
        if let Ok(n) = e.insert_embedded(s, b.clone(), &f, png.clone(), (120., 60.)) {
            s = n;
        }
    }
    v.extend(e.bytes());
    let mut e = presentation::edit::Editor::blank();
    for (b, ext) in &inside {
        let Some(f) = by_ext(ext) else { continue };
        let _ = e.insert_embedded(0, b.clone(), &f, png.clone(), (120., 60.));
    }
    v.extend(e.bytes());
    let mut q = spreadsheet::blank::template("Datos");
    if let (Ok(mut l), Ok(mut e)) = (spreadsheet::Workbook::from_package(&mut q, &mut |_| {}), spreadsheet::edit::Editor::from_package(q)) {
        for (i, (b, ext)) in inside.iter().enumerate() {
            let Some(f) = by_ext(ext) else { continue };
            let _ = e.insert_embedded(&mut l, 0, [20., 80. * i as f64, 120., 60.], b.clone(), f.prog, png.clone());
        }
        if let Ok(b) = e.bytes(&l) {
            v.extend(odf::sheets::from_xlsx(&b).map(|c| c.bytes));
            v.push(b);
        }
    }
    // The same in ODF: a text, a presentation and a drawing.
    let odf: Vec<_> = v.iter().flat_map(|b| [odf::text::from_docx(b), odf::slides::from_pptx(b), odf::slides::from_pptx_drawing(b)]).flatten().map(|c| c.bytes).collect();
    v.extend(odf);
    v.extend(ole);
    v
}

pub fn binary() -> Vec<Vec<u8>> {
    let mut v = vec![
        include_bytes!("../../binary/tests/fixtures/mixed.doc").to_vec(),
        include_bytes!("../../binary/tests/fixtures/mixed.xls").to_vec(),
        include_bytes!("../../binary/tests/fixtures/objects.xls").to_vec(),
        include_bytes!("../../binary/tests/fixtures/mixed.ppt").to_vec(),
        include_bytes!("../../binary/tests/fixtures/mixed.rtf").to_vec(),
        include_bytes!("../../binary/tests/fixtures/floating.doc").to_vec(),
        include_bytes!("../../binary/tests/fixtures/objects.ppt").to_vec(),
        include_bytes!("../../binary/tests/fixtures/mixed.xlsb").to_vec(),
        include_bytes!("../../binary/tests/fixtures/metafile.xls").to_vec(),
        include_bytes!("../../binary/tests/fixtures/placed.doc").to_vec(),
        b"{\\rtf1 {\\field{\\*\\fldinst{EQ \\\\* jc2 \\\\* \"Font:A\" \\\\* hps10 \\\\o\\\\ad(\\\\s\\\\up 9(a),b)}}{\\fldrslt }}\\par}".to_vec(),
        b"{\\rtf1 a\\par\\trowd\\tdfrmtxtLeft141\\tdfrmtxtTop60\\tpvpara\\tphmrg\\tposx-300\\tposnegx-300\\tposy200\\tabsnoovrlp1\\cellx1500\\intbl b\\cell\\row\\trowd\\tpvpg\\tphpg\\tposxr\\tposyb\\cellx1500\\intbl c\\cell\\row\\pard d\\par}".to_vec(),
    ];
    v.extend(legacy_encrypted());
    v
}

/// The password of the encrypted LibreOffice PDF among the seeds.
pub const PDF_PASSWORD: &str = "clave";

/// PDF: the ones LibreOffice exported for the import tests (one encrypted with
/// [`PDF_PASSWORD`]), one written by hand without compression, with an object of each kind
/// the importer reads, so that mutations land on them, and the importer's hostile files.
pub fn pdf() -> Vec<Vec<u8>> {
    let content = "q 1 0 0 rg 10 10 100 50 re f Q 0 0 1 RG 2 w [4 2] 0 d 10 100 m 50 150 90 150 130 100 c S \
        BT /F1 12 Tf 1 0 0 1 20 700 Tm (Hello) Tj [(W) 80 (orld)] TJ T* (more) ' ET \
        BT /F2 10 Tf 20 680 Td <0001> Tj ET q 50 0 0 50 200 600 cm /Im1 Do Q q /Fm1 Do Q \
        q 0 0 100 100 re W n /Sh sh Q BI /W 2 /H 2 /BPC 8 /CS /G ID abcd EI";
    let objects: Vec<String> = vec![
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".into(),
        "<</Type/Page/Parent 2 0 R/Rotate 90/Contents 4 0 R/Resources<</Font<</F1 5 0 R/F2 6 0 R>>/XObject<</Im1 7 0 R/Fm1 8 0 R>>/Shading<</Sh 9 0 R>>>>>>".into(),
        format!("<</Length {}>>stream\n{content}\nendstream", content.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica-Bold/Encoding<</Differences[65/Agrave]>>/FirstChar 32/LastChar 34/Widths[278 278 355]>>".into(),
        "<</Type/Font/Subtype/Type0/BaseFont/ABCDEF+Times-Italic/Encoding/Identity-H/ToUnicode 10 0 R/DescendantFonts[<</Subtype/CIDFontType2/W[0[500 600]]>>]>>".into(),
        "<</Type/XObject/Subtype/Image/Width 2/Height 2/BitsPerComponent 8/ColorSpace[/Indexed/DeviceRGB 1<FF0000 0000FF>]/Length 4>>stream\n\x00\x01\x01\x00\nendstream".into(),
        "<</Type/XObject/Subtype/Form/BBox[0 0 100 100]/Matrix[1 0 0 1 5 5]/Length 18>>stream\n0 0 50 50 re 0 g f\nendstream".into(),
        "<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 1 0]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>>>".into(),
        "<</Length 104>>stream\n1 begincodespacerange <0000><FFFF> endcodespacerange 2 beginbfchar <0000><0041> <0001><0042> endbfchar\nendstream".into(),
    ];
    let mut f = b"%PDF-1.4\n".to_vec();
    let mut at = vec![];
    for (i, o) in objects.iter().enumerate() {
        at.push(f.len());
        f.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let x = f.len();
    f.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for a in at {
        f.extend_from_slice(format!("{a:010} 00000 n \n").as_bytes());
    }
    f.extend_from_slice(format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF\n", objects.len() + 1).as_bytes());
    // And the files that once exhausted the reader, so that mutations start next to its limits.
    let mut v = vec![
        f,
        include_bytes!("../../pdf_import/tests/fixtures/libreoffice-draw.pdf").to_vec(),
        include_bytes!("../../pdf_import/tests/fixtures/libreoffice-writer.pdf").to_vec(),
        include_bytes!("../../pdf_import/tests/fixtures/libreoffice-password.pdf").to_vec(),
    ];
    v.extend(pdf_import::hostile::all());
    // Those of `all` open without a password.
    v.extend([3, 7].map(|k| pdf_import::hostile::protected(&pdf_import::hostile::form(), pdf_import::hostile::WAYS[k], [PDF_PASSWORD, "owner"], -4)));
    v
}

/// The password of the test .p12 files of the `signatures` crate.
pub const P12_PASSWORD: &str = "prueba";

macro_rules! signature_data {
    ($n:literal) => {
        include_bytes!(concat!("../../signatures/tests/data/", $n))
    };
}

/// The test root of those files, as the only trusted one.
pub fn signature_roots() -> signatures::trust::Store {
    signatures::trust::Store::from_pem(&String::from_utf8_lossy(signature_data!("root.pem")), "test")
}

/// A small ODT to sign.
pub fn signature_document() -> Vec<u8> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    z.start_file("mimetype", stored).unwrap();
    z.write_all(b"application/vnd.oasis.opendocument.text").unwrap();
    z.start_file("content.xml", stored).unwrap();
    z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"><office:body><office:text/></office:body></office:document-content>"#).unwrap();
    z.start_file("META-INF/manifest.xml", stored).unwrap();
    z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#).unwrap();
    z.finish().unwrap().into_inner()
}

/// A PDF with fields to be signed: with a box, apart from it, and with what they ask for.
fn form_to_sign() -> Vec<u8> {
    let objs = [
        "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 5 0 R 7 0 R]/SigFlags 1>>>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 600 800]/Rotate 90>>",
        "<</Type/Page/Parent 2 0 R/Annots[4 0 R 6 0 R 7 0 R]>>",
        "<</Type/Annot/Subtype/Widget/FT/Sig/T(one)/Rect[60 80 240 160]/F 4/P 3 0 R/SV<</Ff 74/SubFilter[/adbe.pkcs7.detached]/Reasons[(Yes)(No)]/DigestMethod[(SHA256)]>>>>",
        "<</FT/Sig/T(two)/Kids[6 0 R]/Lock<</Type/SigFieldLock/Action/Include/Fields[(two)]/P 2>>>>",
        "<</Type/Annot/Subtype/Widget/Parent 5 0 R/Rect[300 80 480 160]/F 4/P 3 0 R>>",
        "<</Type/Annot/Subtype/Widget/FT/Sig/T(three)/Rect[0 0 0 0]/P 3 0 R/SV<</Cert<</Ff 1/Subject[<00>]>>/MDP<</P 0>>/TimeStamp<</Ff 0>>>>>>",
    ];
    pdf_import::hostile::assemble(&objs.map(|s| s.as_bytes().to_vec()), "")
}

/// Signed ODF and OOXML packages (signed here with the test keys, and one laid out by
/// LibreOffice), and the test .p12 files of every kind.
pub fn signatures() -> Vec<Vec<u8>> {
    let now = signatures::date::now();
    let o = signatures::odf::Options { now, description: Some("seed".into()), ..Default::default() };
    let id = signatures::pkcs12::open(signature_data!("user-aes.p12"), P12_PASSWORD).expect("test .p12");
    let ec = signatures::pkcs12::open(signature_data!("ec.p12"), P12_PASSWORD).expect("test .p12");
    let odt = signatures::sign(&signature_document(), &id, &o).expect("sign");
    let twice = signatures::sign(&odt, &ec, &o).expect("sign");
    let docx = {
        let mut q = ooxml::Package::new(&[
            ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#),
            ("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
            ("word/document.xml", r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body/></w:document>"#),
        ]);
        signatures::sign(&q.write().expect("zip"), &id, &o).expect("sign")
    };
    let broken = broken_signatures(&odt);
    let mut v = vec![
        odt,
        twice,
        docx,
        signature_data!("libreoffice-xmlsec1.odt").to_vec(),
        form_to_sign(),
        signature_data!("user-aes.p12").to_vec(),
        signature_data!("user-legacy.p12").to_vec(),
        signature_data!("user-3des-rc2.p12").to_vec(),
        signature_data!("user-pbmac1.p12").to_vec(),
        signature_data!("ec.p12").to_vec(),
        signature_data!("openssl-detached.pdf").to_vec(),
        signature_data!("openssl-ec.pdf").to_vec(),
        signature_data!("openssl-sha1.pdf").to_vec(),
        signature_data!("poppler-cades.pdf").to_vec(),
        signature_data!("poppler-pkcs7.pdf").to_vec(),
    ];
    v.extend(broken);
    v.push(declared_size(signature_data!("libreoffice-xmlsec1.odt").to_vec()));
    v.extend(signed_pdfs(&id, &ec, &o));
    v
}

/// PDFs signed here, once and twice, and with what an attacker would change: the byte range, a
/// signature cut short, an update after it.
fn signed_pdfs(id: &signatures::pkcs12::Identity, ec: &signatures::pkcs12::Identity, o: &signatures::odf::Options) -> Vec<Vec<u8>> {
    let once = signatures::sign(signature_data!("poppler-libreoffice.pdf"), id, o).expect("sign");
    let twice = signatures::sign(&once, ec, o).expect("sign");
    let replace = |b: &[u8], from: &[u8], to: &[u8]| -> Vec<u8> {
        let at = b.windows(from.len()).rposition(|w| w == from).expect("seed");
        [&b[..at], to, &b[at + from.len()..]].concat()
    };
    let range = replace(&once, b"/ByteRange[0 ", b"/ByteRange[1 ");
    let short = replace(&once, b"/Contents<30", b"/Contents<3)");
    let mut after = twice.clone();
    after.extend_from_slice(b"1 0 obj\n<< >>\nendobj\n");
    let mut v = vec![once, twice, range, short, after];
    v.extend(tampered_pdfs(id, o));
    v
}

/// A PDF of these objects, numbered from 1.
fn assembled(objs: &[String], trailer: &str) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n".to_vec();
    let mut offs = vec![];
    for (i, o) in objs.iter().enumerate() {
        offs.push(b.len());
        b.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let x = b.len();
    b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        b.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    b.extend_from_slice(format!("trailer\n<</Size {}{trailer}>>\nstartxref\n{x}\n%%EOF\n", objs.len() + 1).as_bytes());
    b
}

/// `b` with an incremental update of these objects (classic cross-reference).
fn updated(b: &[u8], objs: &[(u32, String)]) -> Vec<u8> {
    let number = |key: &[u8]| -> u32 {
        let at = b.windows(key.len()).rposition(|w| w == key).expect("seed") + key.len();
        b[at..].iter().skip_while(|c| c.is_ascii_whitespace()).take_while(|c| c.is_ascii_digit()).fold(0, |n, c| n * 10 + (c - b'0') as u32)
    };
    let (size, prev) = (number(b"/Size"), number(b"startxref"));
    let size = objs.iter().map(|o| o.0 + 1).max().unwrap_or(0).max(size);
    let mut out = b.to_vec();
    let mut offs = vec![];
    for (n, s) in objs {
        offs.push((*n, out.len()));
        out.extend_from_slice(format!("{n} 0 obj\n{s}\nendobj\n").as_bytes());
    }
    let x = out.len();
    out.extend_from_slice(b"xref\n");
    for (n, o) in offs {
        out.extend_from_slice(format!("{n} 1\n{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<</Size {size}/Root 1 0 R/Prev {prev}>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    out
}

/// Signed PDFs changed afterwards in ways dressed as harmless: content that says it is a
/// cross-reference stream, the security store or the metadata; the information dictionary
/// pointing at the content; a reference that pointed nowhere; annotations added or removed.
fn tampered_pdfs(id: &signatures::pkcs12::Identity, o: &signatures::odf::Options) -> Vec<Vec<u8>> {
    let content = |dict: &str, amount: &str| {
        let data = format!("BT /F1 12 Tf 72 700 Td (Pago: {amount} EUR) Tj ET");
        format!("<<{dict}/Length {}>>\nstream\n{data}\nendstream", data.len())
    };
    let doc = |catalog: &str, page: &str, dict: &str, trailer: &str| {
        let objs = [
            catalog.to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".into(),
            page.to_string(),
            content(dict, "100"),
            "<</Title(t)>>".into(),
            "<</Font<</F1 7 0 R>>>>".into(),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
            "<</Type/Annot/Subtype/Stamp/Rect[300 600 500 650]/Contents(ANULADO)>>".into(),
        ];
        signatures::sign(&assembled(&objs, trailer), id, o).expect("sign")
    };
    let (cat, page) = ("<</Type/Catalog/Pages 2 0 R>>", "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>");
    let mut v = vec![];
    for (catalog, dict, trailer) in [
        (cat, "/Type/XRef", "/Root 1 0 R"),
        (cat, "/Type/DSS", "/Root 1 0 R"),
        ("<</Type/Catalog/Pages 2 0 R/DSS 4 0 R>>", "", "/Root 1 0 R"),
        (cat, "", "/Root 1 0 R/Info 4 0 R"),
        ("<</Type/Catalog/Pages 2 0 R/Metadata 4 0 R>>", "/Type/Metadata/Subtype/XML", "/Root 1 0 R"),
    ] {
        let b = doc(catalog, page, dict, trailer);
        v.push(updated(&b, &[(4, content(dict, "900"))]));
    }
    // A content stream that pointed nowhere, defined after signing.
    let b = doc(cat, "<</Type/Page/Parent 2 0 R/Contents[4 0 R 99 0 R]/Resources 6 0 R>>", "", "/Root 1 0 R");
    v.push(updated(&b, &[(99, content("", "900"))]));
    // Another content that no cross-reference lists, for readers that look for it.
    let hidden = [assembled(&["<</Type/Catalog/Pages 2 0 R>>".into(), "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".into(), "<</Type/Page/Parent 2 0 R/Contents 4 0 R>>".into(), content("", "100")], "/Root 1 0 R"), format!("4 0 obj\n{}\nendobj\n", content("", "900")).into_bytes()].concat();
    let hidden = updated(&hidden, &[(5, "<</Title(t)>>".into())]);
    let hidden = signatures::sign(&hidden, id, o).expect("sign");
    v.push([&hidden[..], &[b' '; 5000]].concat());
    v.push([&hidden[..], b"\n"].concat());
    v.push(updated(&hidden, &[(5, "<</Title(u)>>".into())]));
    // A FreeText added over the amount, the stamp removed, a visible signature widget, an
    // invisible one, and an object nothing points to.
    let b = doc(cat, page, "", "/Root 1 0 R");
    let free = "<</Type/Annot/Subtype/FreeText/Rect[60 690 300 720]/DA(/Helv 12 Tf 0 g)/Contents(Pago: 900 EUR)>>";
    let page_with = |annots: &str| format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[{annots}]>>");
    v.push(updated(&b, &[(3, page_with("8 0 R 9 0 R 50 0 R")), (50, free.into())]));
    v.push(updated(&b, &[(3, page_with("9 0 R"))]));
    for (rect, f) in [("60 690 300 720", 4), ("0 0 0 0", 132)] {
        v.push(updated(&b, &[
            (3, page_with("8 0 R 9 0 R 50 0 R")),
            (50, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x)/Rect[{rect}]/F {f}/V 51 0 R/AP<</N 52 0 R>>>>")),
            (51, "<</Type/Sig/Filter/Adobe.PPKLite/Contents<00>/ByteRange[0 0 0 0]>>".into()),
            (52, content("/Type/XObject/Subtype/Form/BBox[0 0 240 30]", "900")),
        ]));
    }
    v.push(updated(&b, &[(50, content("", "900"))]));
    // Objects with a second role that is drawn or run, and the one that may change.
    let courier = "<</Type/Font/Subtype/Type1/BaseFont/Courier>>";
    let b = doc(cat, page, "", "/Root 1 0 R/Info 7 0 R");
    v.push(updated(&b, &[(7, courier.into())]));
    let b = doc("<</Type/Catalog/Pages 2 0 R/AcroForm 6 0 R>>", page, "", "/Root 1 0 R");
    v.push(updated(&b, &[(6, "<</Font<</F1 50 0 R>>/Fields[9 0 R]/SigFlags 3>>".into()), (50, courier.into())]));
    let b = doc("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[7 0 R]>>>>", page, "", "/Root 1 0 R");
    v.push(updated(&b, &[(7, "<</Type/Font/Subtype/Type1/BaseFont/Courier/FT/Sig>>".into())]));
    let b = doc("<</Type/Catalog/Pages 2 0 R/OpenAction 5 0 R/DSS 5 0 R>>", page, "", "/Root 1 0 R");
    v.push(updated(&b, &[(5, "<</S/JavaScript/JS(1)>>".into())]));
    v.extend(ambiguous_pdfs(&doc(cat, page, "", "/Root 1 0 R"), &content("/Type/XObject/Subtype/Form/BBox[0 0 400 60]", "900"), &page_with("8 0 R 9 0 R 50 0 R")));
    v.extend(heavy_pdfs(id, o));
    v
}

/// Updates of a signed PDF that two readers may take for different things: numbers that are
/// almost the same, keys, numbers and cross-references that are there twice, another
/// generation, a widget without area with something to draw, a signature that is taken out.
fn ambiguous_pdfs(b: &[u8], drawn: &str, page: &str) -> Vec<Vec<u8>> {
    let sig = "<</Type/Sig/Filter/Adobe.PPKLite/Contents<00>/ByteRange[0 0 0 0]>>";
    let widget = |more: &str| updated(b, &[(3, page.into()), (50, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x){more}/V 51 0 R/AP<</N 52 0 R>>>>")), (51, sig.into()), (52, drawn.into())]);
    let change = |x: Vec<u8>, from: &str, to: &str| -> Vec<u8> {
        let at = x.windows(from.len()).rposition(|w| w == from.as_bytes()).expect("seed");
        [&x[..at], to.as_bytes(), &x[at + from.len()..]].concat()
    };
    let same = updated(b, &[(5, "<</Title(t)>>".into())]);
    vec![
        widget("/Rect[60 690 60 690]/F 132"),
        widget("/Rect[60 690 300 720]/F 32"),
        widget("/Rect[60 690 300 720]/F 4294967298"),
        widget("/Rect[60 690 300 720]/Rect[0 0 0 0]/F 4/F 132"),
        updated(b, &[(3, page.replacen("/Contents", "/MediaBox[0 0 612.00000001 792]/Annots[]/Contents", 1))]),
        updated(b, &[(1, "<</Type/Catalog/Pages 2 0 R>>".into()), (4, drawn.into())]),
        change(same.clone(), "5 0 obj", "5 1 obj"),
        change(same.clone(), "00000 n", "00001 n"),
        change(same.clone(), "/Root 1 0 R", "/Root 9 0 R/Root 1 0 R"),
        change(same.clone(), "/Prev", "/XRefStm 99/Prev"),
        change(same.clone(), "/Size 1", "/Size  "),
        change(same.clone(), "xref\n5 1\n", "xref\n5 0\n5 1\n"),
        updated(b, &[(5, "<</Title(t)>>".into()), (5, "<</Title(u)>>".into())]),
        updated(b, &[(5, "<</Title(t)".into())]),
        change(same.clone(), "startxref\n", "startxref %a\n"),
        change(same.clone(), "/Size 1", "/Size 200000000"),
        [b, &[b' '; 5000][..]].concat(),
        same,
    ]
}

/// Signed PDFs small in bytes with much to follow: an annotation many times below a chain of
/// large fields, many fields below them, and one list for many pages and fields.
fn heavy_pdfs(id: &signatures::pkcs12::Identity, o: &signatures::odf::Options) -> Vec<Vec<u8>> {
    let doc = |form: &str, annots: &str, more: Vec<String>| {
        let mut objs = vec![
            format!("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[{form}]>>>>"),
            "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_string(),
            format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Annots {annots}>>"),
            "<</Length 0>>\nstream\n\nendstream".into(),
            "<</Title(t)>>".into(),
        ];
        objs.extend(more);
        let b = signatures::sign(&assembled(&objs, "/Root 1 0 R/Info 5 0 R"), id, o).expect("sign");
        updated(&b, &[(5, "<</Title(u)>>".into())])
    };
    let numbers = |from: usize, n: usize| (0..n).map(|i| format!("{} 0 R ", from + i)).collect::<String>();
    let chain: Vec<String> = (0..17).map(|i| format!("<</T(a)/X[{}]/Parent {} 0 R>>", "5 0 R ".repeat(500), 7 + i)).collect();
    let fields: Vec<String> = (0..1000).map(|_| "<</Parent 6 0 R>>".to_string()).collect();
    let list = format!("[{}]", "5 0 R ".repeat(8000));
    let nodes: Vec<String> = (0..1000).map(|_| "<</FT/Sig/T(aaaaaaaa)/Kids 6 0 R>>".to_string()).collect();
    vec![
        doc("", &format!("[{}]", "6 0 R ".repeat(8000)), chain.clone()),
        doc(&numbers(23, 1000), "[]", [chain, fields].concat()),
        doc(&numbers(7, 1000), "6 0 R", [vec![list], nodes].concat()),
    ]
}

/// A package that declares 352 MB for its content, which is 4 KB.
fn declared_size(mut b: Vec<u8>) -> Vec<u8> {
    let entry = b.windows(4).enumerate().filter(|x| x.1 == b"PK\x01\x02" && b[x.0..].get(46..57) == Some(b"content.xml")).map(|x| x.0).next();
    b[entry.expect("content.xml in the seed") + 27] = 0x16;
    b
}

/// Signatures with what once made the reader panic: a non-ASCII encoding name, a certificate
/// time and a date zone with a multibyte character.
fn broken_signatures(odt: &[u8]) -> Vec<Vec<u8>> {
    const PART: &str = "META-INF/documentsignatures.xml";
    let with = |f: &dyn Fn(&str) -> String| -> Vec<u8> {
        let mut q = ooxml::Package::from_bytes(odt.to_vec()).expect("seed");
        let x = String::from_utf8(q.part(PART).expect("seed")).expect("seed");
        q.set(PART, f(&x).into_bytes());
        q.write().expect("seed")
    };
    let encoding = with(&|x| x.replacen("encoding=\"UTF-8\"", "encoding=\u{e9}", 1));
    let zone = with(&|x| {
        let i = x.find("<dc:date").and_then(|i| x[i..].find('>').map(|j| i + j + 1)).expect("seed");
        let j = i + x[i..].find('<').expect("seed");
        format!("{}2026-12-22T10:00:00+0\u{e9}00{}", &x[..i], &x[j..])
    });
    let time = with(&|x| {
        let i = x.find("<X509Certificate>").expect("seed") + "<X509Certificate>".len();
        let j = i + x[i..].find('<').expect("seed");
        let mut der = signatures::base64::decode(&x[i..j]).expect("seed");
        // The first UTCTime: its year, two digits, becomes a two-byte character.
        if let Some(k) = der.windows(2).position(|w| w == [0x17, 0x0d]) {
            der[k + 2..k + 4].copy_from_slice("\u{e9}".as_bytes());
        }
        format!("{}{}{}", &x[..i], signatures::base64::encode(&der), &x[j..])
    });
    // A long namespace and xml attribute in scope of every element of the signature.
    let long = with(&|x| x.replacen("<Signature ", &format!("<Signature xmlns:l=\"{0}\" xml:lang=\"{0}\" ", "u".repeat(64 << 10)), 1));
    let v = vec![encoding, zone, time, long];
    let original = with(&|x| x.to_string());
    assert!(v.iter().all(|b| *b != original), "every seed changes the signature");
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture whose address names nothing goes on as it was: nobody has lost it.
    #[test]
    fn a_picture_without_a_name() {
        let o = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
        for name in ["Pictures/", "Pictures/a.png", "Pictures//a.png"] {
            let odt = z(&[
                ("mimetype", "application/vnd.oasis.opendocument.text".into()),
                ("content.xml", format!("{X}<office:document-content {o} office:version=\"1.3\"><office:body><office:text><text:p><draw:frame text:anchor-type=\"as-char\" svg:width=\"3cm\" svg:height=\"2cm\"><draw:image xlink:href=\"{name}\"/></draw:frame></text:p></office:text></office:body></office:document-content>")),
            ]);
            assert!(crate::targets::Runner::default().run(crate::targets::Target::from_name("odf").unwrap(), &odt), "{name}");
            let again = odf::text::from_docx(&odf::text::to_docx(&odt).unwrap().bytes).unwrap().bytes;
            let content = ooxml::Package::from_bytes(again).unwrap().part("content.xml").unwrap();
            assert!(String::from_utf8(content).unwrap().contains(&format!("xlink:href=\"{name}\"")), "{name}");
        }
    }
    /// The writers give up quietly on what they cannot do: each seed has what it is for.
    #[test]
    fn seeds_have_what_they_are_for() {
        let has = |b: &[u8], what: &str| crate::mutate::unzip(b).unwrap_or_default().iter().any(|(_, v)| v.windows(what.len()).any(|w| w == what.as_bytes()));
        let t = tables();
        assert_eq!(t.len(), 2);
        assert!(has(&t[0], "database-range") && has(&t[1], "totalsRowCount=\"1\"") && has(&t[1], "[#Totals]") && has(&t[1], "<filterColumn"));
        let f = fontwork_slides();
        assert_eq!(f.len(), 2);
        assert!(has(&f[0], "fontwork-") && has(&f[1], "prstTxWarp") && has(&f[1], "<a:gd"));
        assert!(has(&fontwork_text().unwrap(), "prstTxWarp"));
        let p = odf::slides::from_pptx(&point_only().unwrap()).unwrap().bytes;
        assert!(["ro:ppt=", "ro:click=", "innerShdw", "hebrew2Minus", "&lt;p:hf"].iter().all(|x| has(&p, x)));
        let w = odf::text::from_docx(&word_only().unwrap()).unwrap().bytes;
        assert!(["ro:word", "fieldmark-start", "content-control", "loext:clear", "posh="].iter().all(|x| has(&w, x)));
        let o = odd_workbooks();
        assert_eq!(o.len(), 2);
        assert!(has(&o[1], "409") && has(&o[1], "textRotation") && has(&o[1], "Dos"));
        assert!(has(&pivot_chart().unwrap(), "pivotSource"));
        let m = modern_charts().unwrap();
        assert_eq!(m.len(), 9);
        // Everybody reads them: ODF as the chart that they look like, the rest as what they are.
        assert!(has(&m[0], "ro:modern") && has(&m[1], "layoutId=\"waterfall\""));
        assert!(has(&m[2], "_xlchart.v1.0") && [&m[3], &m[6]].iter().all(|b| has(b, "regionMap")));
        assert!(["odt", "odp"].iter().zip([&m[4], &m[7]]).all(|(_, b)| has(b, "chart:series") && has(b, "Aumento")));
        assert!(m.iter().all(|b| testdir::package::problems(b).is_empty()), "{:?}", m.iter().map(|b| testdir::package::problems(b)).collect::<Vec<_>>());
        let open = |k: usize| ooxml::Package::from_bytes(m[k].clone()).unwrap();
        let (mut text, mut slide) = (document::edit::Editor::from_package(open(5)).unwrap(), presentation::edit::Editor::from_package(open(8)).unwrap());
        let kinds = [(0..60).find_map(|i| text.chart(i)).unwrap().0.modern, (0..60).find_map(|i| slide.chart(0, i, &mut Default::default())).unwrap().0.modern];
        assert!(kinds.iter().all(|k| matches!(k, Some(ooxml::chart::Modern::Waterfall { .. }))), "{kinds:?}");
        let n = newer_charts().unwrap();
        assert!(n[..2].iter().all(|b| has(b, "ro:modern") && has(b, "ro:surface")) && n[2..].iter().all(|b| has(b, "<cx:chart") && has(b, "surface3DChart")));
        let sizes: Vec<usize> = n.iter().map(|b| b.len()).collect();
        assert!(sizes.iter().all(|n| *n < 1 << 18), "{sizes:?}");
        let g = turned_groups().unwrap();
        assert!(has(&g[0], "<draw:g") && has(&g[1], "rot=\"1800000\"") && has(&g[1], "rot=\"6000000\""));
        let [text, sheet] = &macros()[..] else { panic!("two files with macros") };
        let text = odf::macros::carry(std::io::Cursor::new(text), &odf::text::from_docx(&odf::text::to_docx(text).unwrap().bytes).unwrap().bytes).unwrap().bytes;
        let sheet = odf::macros::carry(std::io::Cursor::new(sheet), &odf::sheets::from_xlsx(&odf::sheets::to_xlsx(sheet).unwrap().bytes).unwrap().bytes).unwrap().bytes;
        assert!(has(&text, "dom:load") && has(&text, "dom:click") && has(&text, "Sub Main"));
        assert!(has(&sheet, "dom:load") && has(&sheet, "dom:select") && has(&sheet, "print()"));
    }
}
