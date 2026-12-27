//! Files with a password, in greys and for an archive, read back by poppler and Ghostscript
//! where they are installed.
use super::options_tests::{create_now, pages, tool};
use super::*;
use encryption::Password;
use lock::{Keys, Permissions, Print};

fn password(s: &str) -> Password {
    Password::take(&mut s.to_string())
}
fn full(page_list: &[Page], op: &Options) -> Vec<u8> {
    create_with(page_list, op, &AtomicBool::new(false)).unwrap()
}
fn has(b: &[u8], s: &[u8]) -> bool {
    b.windows(s.len()).any(|w| w == s)
}
/// Pages with a bit of everything: fonts, a picture, a gradient, a link and a note.
fn rich() -> (Vec<Page>, Options) {
    let mut v = pages(2);
    let mut jpg = vec![];
    image::RgbImage::from_fn(40, 40, |x, y| image::Rgb([x as u8 * 6, y as u8 * 6, 200])).write_to(&mut Cursor::new(&mut jpg), image::ImageFormat::Jpeg).unwrap();
    v[0].commands.push(Command::Image { x: 10., y: 60., w: 100., h: 100., data: Arc::new(jpg), clip: [0.; 4] });
    v[0].commands.push(Command::Rect { x: 0., y: 200., w: 50., h: 50., color: 0xFF0000 });
    v[0].commands.push(Command::Figure(Box::new(Figure { contours: vec![(vec![(10., 300.), (90., 300.), (90., 350.)], true)], fill: Some(Paint::Linear { a: (10., 300.), b: (90., 300.), stops: vec![(0., 0xFF0000, 1.), (1., 0x0000FF, 1.)] }), ..Default::default() })));
    v[0].links.push(layout::PageLink { turn: 0., bbox: [10., 10., 50., 20.], target: "https://example.org/a".into() });
    let op = Options {
        title: "Informe".into(),
        author: "Ana".into(),
        keywords: "uno, dos".into(),
        created: Some(1_000_000_000),
        bookmarks: vec![Bookmark { title: "Secreto".into(), level: 1, page: 1, y: 10. }],
        notes: vec![Note { page: 0, bbox: [10., 10., 50., 20.], author: String::new(), text: "Nota".into() }],
        ..Default::default()
    };
    (v, op)
}

#[test]
fn encrypted_file_opens_only_with_its_password() {
    let (v, mut op) = rich();
    let may = Permissions { print: Print::No, modify: false, annotate: false, copy: true };
    op.lock = Some(Arc::new(Keys::new(Some(&password("abre")), Some(&password("manda")), may).unwrap()));
    // An archive cannot be encrypted: the password is what counts.
    op.archive = true;
    let b = full(&v, &op);
    let title: Vec<u8> = "Informe".encode_utf16().flat_map(|u| format!("{u:04X}").into_bytes()).collect();
    assert!(!has(&b, &title) && !has(&b, b"example.org") && !has(&b, b"RustyOffice") && !has(&b, b"pdfaid"));
    assert!(has(&b, b"/V 5/R 6") && has(&b, b"/ID[<"));
    // What is inside comes back with the key: the title, among the strings.
    let t = String::from_utf8_lossy(&b).into_owned();
    let i = t.find("/Title <").unwrap() + 8;
    let h = &t[i..i + t[i..].find('>').unwrap()];
    let sealed: Vec<u8> = (0..h.len()).step_by(2).map(|j| u8::from_str_radix(&h[j..j + 2], 16).unwrap()).collect();
    assert!(op.lock.as_ref().unwrap().unseal(&sealed).unwrap().starts_with(&[0xFE, 0xFF, 0]));

    if let Some(s) = tool("pdfinfo", &b, &["-upw", "abre"]) {
        assert!(s.contains("Informe") && s.contains("AES-256") && s.contains("print:no") && s.contains("copy:yes") && s.contains("change:no"), "{s}");
        let s = tool("pdfinfo", &b, &["-opw", "manda"]).unwrap();
        assert!(s.contains("Pages:"), "{s}");
        let s = tool("pdfinfo", &b, &["-upw", "otra"]).unwrap();
        assert!(s.contains("Incorrect password"), "{s}");
    }
    if let Some(s) = tool("pdftotext", &b, &["-enc", "UTF-8", "-upw", "abre"]) {
        assert!(s.contains("Página 1") && s.contains("Página 2"), "{s}");
    }
    if let Some(s) = tool("gs", &b, &["-q", "-dBATCH", "-dNOPAUSE", "-dPDFSTOPONERROR", "-sDEVICE=nullpage", "-sPDFPassword=abre"]) {
        assert!(!s.to_lowercase().contains("error"), "{s}");
    }
}

#[test]
fn two_files_never_share_anything() {
    let (v, mut op) = rich();
    let mut make = || {
        op.lock = Some(Arc::new(Keys::new(Some(&password("a")), None, Permissions::ALL).unwrap()));
        full(&v, &op)
    };
    assert_ne!(make(), make());
}

#[test]
fn greys_have_no_colour() {
    let (v, mut op) = rich();
    op.grey = true;
    let l = create_now(&v, &op);
    assert!(l.all_items().iter().all(|o| !o.contains("DeviceRGB")));
    let b = full(&v, &op);
    if let Some(s) = tool("gs", &b, &["-q", "-dBATCH", "-dNOPAUSE", "-sDEVICE=inkcov", "-o", "-"]) {
        for l in s.lines().filter(|l| l.contains("CMYK")) {
            assert!(l.trim().starts_with("0.00000  0.00000  0.00000"), "{l}");
        }
    }
}

#[test]
fn archive_says_so_and_carries_what_it_needs() {
    let (v, mut op) = rich();
    op.archive = true;
    let l = create_now(&v, &op);
    let catalog = l.catalog();
    assert!(catalog.contains("/Metadata ") && catalog.contains("/OutputIntents["));
    let all = l.all_items();
    let xmp = all.iter().find(|o| o.contains("/Subtype/XML")).unwrap();
    assert!(xmp.contains("<pdfaid:part>2</pdfaid:part>") && xmp.contains("Informe") && xmp.contains("uno, dos") && !xmp.contains("/Filter"));
    // Every annotation is printed, and the notes have a drawing.
    let page = all.iter().find(|o| o.contains("/Subtype/Link")).unwrap();
    assert!(page.contains("/F 4/Rect") && page.contains("/F 28/AP<</N "));
    let b = full(&v, &op);
    assert!(has(&b, b"/ID[<"));
    if let Some(s) = tool("pdfinfo", &b, &[]) {
        assert!(s.contains("PDF/A") || s.contains("Metadata Stream:  yes") || s.contains("Metadata Stream: yes"), "{s}");
    }
    if let Some(s) = tool("gs", &b, &["-q", "-dBATCH", "-dNOPAUSE", "-dPDFSTOPONERROR", "-dPDFSTOPONWARNING", "-sDEVICE=nullpage"]) {
        assert!(!s.to_lowercase().contains("error") && !s.to_lowercase().contains("warning"), "{s}");
    }
}

/// `RUSTYOFFICE_PDF_OUT=dir cargo test -p pdf write_samples -- --ignored`: for other checkers.
#[test]
#[ignore]
fn write_samples() {
    let Some(d) = std::env::var_os("RUSTYOFFICE_PDF_OUT").map(std::path::PathBuf::from) else { return };
    let (v, mut op) = rich();
    op.archive = true;
    std::fs::write(d.join("archive.pdf"), full(&v, &op)).unwrap();
    op.lock = Some(Arc::new(Keys::new(Some(&password("abre")), Some(&password("manda")), Permissions::ALL).unwrap()));
    std::fs::write(d.join("locked.pdf"), full(&v, &op)).unwrap();
}

/// A metafile is drawn the same with a password and in an archive, and without colours in greys.
#[test]
fn metafiles_in_every_kind_of_file() {
    let emf = Arc::new(include_bytes!("../../fuzz/seeds/plus.emf").to_vec());
    let mut v = pages(1);
    v[0].commands = vec![Command::Image { x: 10., y: 60., w: 280., h: 200., data: emf, clip: [0.; 4] }];
    let dir = testdir::TempDir::new("pdf-metafile");
    let show = |op: &Options, args: &[&str]| -> Option<Vec<[u8; 3]>> {
        let b = full(&v, op);
        assert!(!has(&b, b"/Subtype/Image/Width 280"), "as vectors");
        let f = dir.join("x.pdf");
        std::fs::write(&f, &b).unwrap();
        let o = std::process::Command::new("pdftoppm").args(["-r", "72"]).args(args).arg(&f).output().ok()?;
        assert!(o.status.success() && o.stderr.is_empty(), "{}", String::from_utf8_lossy(&o.stderr));
        Some(o.stdout[o.stdout.len() - 300 * 400 * 3..].chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
    };
    let Some(plain) = show(&Options::default(), &[]) else { return };
    let coloured = |v: &[[u8; 3]]| v.iter().filter(|c| c[0].abs_diff(c[1]) > 6 || c[1].abs_diff(c[2]) > 6).count();
    let drawn = |v: &[[u8; 3]]| v.iter().filter(|c| c[1] < 235 || c[0] < 235).count();
    assert!(coloured(&plain) > 1000);
    let grey = show(&Options { grey: true, ..Default::default() }, &[]).unwrap();
    assert_eq!(coloured(&grey), 0);
    assert!(drawn(&grey) > 1000);
    let keys = Keys::new(Some(&password("abre")), None, Permissions { print: Print::No, modify: false, annotate: false, copy: true }).unwrap();
    assert!(show(&Options { lock: Some(Arc::new(keys)), ..Default::default() }, &["-upw", "abre"]).unwrap() == plain);
    let op = Options { archive: true, ..Default::default() };
    assert!(show(&op, &[]).unwrap() == plain);
    // The fonts of its texts are inside, as an archive needs.
    if let Some(s) = tool("pdffonts", &full(&v, &op), &[]) {
        assert!(s.lines().count() > 2 && s.lines().skip(2).all(|l| l.contains(" yes ")), "{s}");
    }
}
