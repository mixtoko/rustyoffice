//! .ppt made with LibreOffice from a hand-written PPTX (`tests/fixtures/generate.py`): it is translated
//! and what `presentation` shows is checked.
use ooxml::Package;
use std::io::Read;

const MIXED: &[u8] = include_bytes!("fixtures/mixed.ppt");

fn part(bytes: &[u8], n: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn presentation_kind() {
    assert_eq!(binary::kind(MIXED), Some(binary::Kind::Presentation));
}

#[test]
fn slides_text_shapes_and_images() {
    let c = binary::ppt::to_pptx(MIXED).expect("se traduce");
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let mut q = Package::from_bytes(c.bytes.clone()).unwrap();
    let mut f = render::Fonts::default();
    let p = presentation::read(&mut q, &mut f, &mut |_| {}).expect("presentacion lo lee");
    assert_eq!(p.pages.len(), 3);
    assert!((p.pages[0].width - 720.).abs() < 1., "{}", p.pages[0].width);
    let t: Vec<String> = p.pages.iter().map(|g| g.text()).collect();
    assert!(t[0].contains("Presentación de prueba"), "{}", t[0]);
    assert!(t[0].contains("Primer punto con negrita y cursiva"));
    assert!(t[1].contains("Caja azul") && t[1].contains("Elipse"));
    assert!(t[2].contains("Última diapositiva: año, ñandú, €"));
    assert_eq!(p.notes[0], "Notas de la primera diapositiva");
    assert_eq!(p.notes[1], "");
    assert_eq!(p.notes[2], "Notas finales");
    // Formatting: 44-point bold blue title, bullets, colour, font and underline.
    let s1 = part(&c.bytes, "ppt/slides/slide1.xml");
    assert!(s1.contains(r#"sz="4400" b="1" i="0"><a:solidFill><a:srgbClr val="1F497D"/>"#), "{s1}");
    assert!(s1.contains(r#"<a:buChar char="•"/>"#));
    assert!(s1.contains(r#"<a:srgbClr val="FF0000"/>"#));
    // LibreOffice stores Liberation Mono as its Windows equivalent.
    assert!(s1.contains(r#"u="sng""#) && s1.contains(r#"typeface="Courier New""#));
    assert!(s1.contains(r#"algn="ctr""#) && s1.contains(r#"algn="r""#));
    // Filled rectangle with a border, ellipse and image in place (914400 EMU = 1 inch).
    let s2 = part(&c.bytes, "ppt/slides/slide2.xml");
    assert!(s2.contains(r#"<a:off x="914400" y="914400"/><a:ext cx="2743200" cy="1371600"/>"#), "{s2}");
    assert!(s2.contains(r#"<a:srgbClr val="4F81BD"/>"#) && s2.contains(r#"prst="ellipse""#));
    assert!(s2.contains("<p:pic>") && s2.contains(r#"<a:off x="914400" y="3657600"/>"#));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&c.bytes)).unwrap();
    assert!(z.by_name("ppt/media/imagen1.png").is_ok_and(|f| f.size() > 50));
}

/// Corrupted variants: no panics or hangs, and whatever comes out is readable by `presentation`.
#[test]
fn broken_files() {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let t = std::time::Instant::now();
    let n: usize = std::env::var("RUSTYOFFICE_CORRUPT_ITERS").ok().and_then(|n| n.parse().ok()).unwrap_or(3000);
    let mut read_count = 0;
    for k in 0..n {
        let mut b = MIXED.to_vec();
        for _ in 0..1 + random() % 12 {
            // Almost everything interesting is in the PowerPoint Document stream, at the start.
            let i = (random() as usize) % if k % 2 == 0 { 20_000.min(b.len()) } else { b.len() };
            b[i] = match random() % 4 {
                0 => 0xFF,
                1 => 0,
                _ => random() as u8,
            };
        }
        if k % 10 == 0 {
            b.truncate((random() as usize) % b.len());
        }
        let _ = binary::kind(&b);
        if let Ok(c) = binary::ppt::to_pptx(&b) {
            if k % 4 == 0 {
                let mut q = Package::from_bytes(c.bytes).unwrap();
                let mut f = render::Fonts::default();
                if presentation::read(&mut q, &mut f, &mut |_| {}).is_ok() {
                    read_count += 1;
                }
            }
        }
    }
    assert!(read_count > 50, "{read_count}");
    assert!(t.elapsed().as_secs() < 60);
}
