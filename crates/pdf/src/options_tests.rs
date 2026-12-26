//! Bookmarks, links, notes, metadata and images, checked by reading the PDF.
use super::*;
use layout::PageLink;

/// Minimal reader: each object by its number, according to the table at the end.
pub struct ParsedPdf {
    b: Vec<u8>,
    positions: Vec<usize>,
}
impl ParsedPdf {
    fn new(b: Vec<u8>) -> ParsedPdf {
        let t = String::from_utf8_lossy(&b).into_owned();
        let x: usize = t.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        let table = String::from_utf8_lossy(&b[x..]).into_owned();
        let positions: Vec<usize> = table.lines().skip(3).take_while(|l| l.ends_with("n ")).map(|l| l[..10].parse().unwrap()).collect();
        for (i, s) in positions.iter().enumerate() {
            assert!(b[*s..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objeto {}", i + 1);
        }
        ParsedPdf { b, positions }
    }
    fn obj(&self, id: usize) -> String {
        let s = self.positions[id - 1];
        let t = &self.b[s..];
        let end = t.windows(6).position(|w| w == b"endobj").unwrap();
        String::from_utf8_lossy(&t[..end]).into_owned()
    }
    /// Number that follows a key: `/First 12 0 R` gives 12.
    fn ref_after(o: &str, k: &str) -> Option<usize> {
        let i = o.find(&format!("{k} "))? + k.len() + 1;
        o[i..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    }
    pub fn all_items(&self) -> Vec<String> {
        (1..=self.positions.len()).map(|i| self.obj(i)).collect()
    }
    pub fn catalog(&self) -> String {
        self.all_items().into_iter().find(|o| o.contains("/Type/Catalog")).unwrap()
    }
}
/// Text of a `<FEFF…>` string.
fn text(o: &str, k: &str) -> String {
    let i = o.find(&format!("{k} <FEFF")).unwrap() + k.len() + 6;
    let h = &o[i..i + o[i..].find('>').unwrap()];
    let u: Vec<u16> = (0..h.len()).step_by(4).map(|j| u16::from_str_radix(&h[j..j + 4], 16).unwrap()).collect();
    String::from_utf16(&u).unwrap()
}

pub fn pages(n: usize) -> Vec<Page> {
    let mut f = render::Fonts::default();
    let c = f.find("Carlito", false, false);
    (0..n)
        .map(|i| {
            let mut p = Page { width: 300., height: 400., ..Default::default() };
            p.commands.push(Command::Text { x: 20., y: 40., size: 12., color: 0, shape: f.shape_text(&c, &format!("Página {}", i + 1)), rotation: 0. });
            p
        })
        .collect()
}
pub fn create_now(p: &[Page], op: &Options) -> ParsedPdf {
    ParsedPdf::new(create_with(p, op, &AtomicBool::new(false)).unwrap())
}
/// Passes the PDF to a poppler or qpdf program, if installed.
pub fn tool(name: &str, b: &[u8], args: &[&str]) -> Option<String> {
    let tmp = testdir::TempDir::new("pdf-tool");
    let d = tmp.join(format!("{name}.pdf"));
    std::fs::write(&d, b).unwrap();
    let r = std::process::Command::new(name).args(args).arg(&d).args(if name == "pdftotext" { &["-"][..] } else { &[] }).env("LC_ALL", "C").output().ok();
    let _ = std::fs::remove_file(&d);
    r.map(|o| String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

#[test]
fn metadata() {
    let op = Options { title: "Informe".into(), author: "Ana Pérez".into(), subject: "Cuentas".into(), ..Default::default() };
    let l = create_now(&pages(1), &op);
    let info = l.all_items().into_iter().find(|o| o.contains("/Producer")).unwrap();
    assert_eq!([text(&info, "/Title"), text(&info, "/Author"), text(&info, "/Subject")], ["Informe", "Ana Pérez", "Cuentas"]);
    // Without an author the key is not written.
    let l = create_now(&pages(1), &Options::with_title("x"));
    assert!(!l.all_items().iter().any(|o| o.contains("/Author")));
    if let Some(s) = tool("pdfinfo", &create_with(&pages(1), &op, &AtomicBool::new(false)).unwrap(), &[]) {
        assert!(s.contains("Author:") && s.contains("Subject:") && s.contains("Cuentas"), "{s}");
    }
}

#[test]
fn how_it_opens() {
    let bookmarks = vec![Bookmark { title: "Uno".into(), level: 1, page: 0, y: 0. }];
    let cat = |view: View, with: bool| create_now(&pages(3), &Options { view, bookmarks: if with { bookmarks.clone() } else { vec![] }, ..Default::default() }).catalog();
    let plain = cat(View::default(), false);
    assert!(!plain.contains("/PageMode") && !plain.contains("/OpenAction") && !plain.contains("/PageLayout"), "{plain}");
    let v = View { panel: Panel::Thumbnails, page: 2, zoom: Zoom::Percent(150), arrangement: Arrangement::Book, ..Default::default() };
    let c = cat(v, true);
    assert!(c.contains("/PageMode/UseThumbs") && c.contains("/PageLayout/TwoColumnRight") && c.contains(" 1.5]") && c.contains("/OpenAction["), "{c}");
    // On leaving the full screen, the bookmarks; without any, nothing beside the pages.
    let full = View { panel: Panel::Bookmarks, full_screen: true, zoom: Zoom::Page, ..Default::default() };
    assert!(cat(full, true).contains("/NonFullScreenPageMode/UseOutlines") && cat(full, true).contains("/PageMode/FullScreen"));
    assert!(cat(full, false).contains("/NonFullScreenPageMode/UseNone") && cat(full, false).contains("/Fit]"));
    // The window of the reader.
    assert!(plain.contains("/DisplayDocTitle true>>"), "{plain}");
    let c = cat(View { no_menu: true, no_tools: true, file_name: true, ..Default::default() }, false);
    assert!(c.contains("/DisplayDocTitle false/HideMenubar true/HideToolbar true>>"), "{c}");
    // A page that is not there is the last one.
    assert!(cat(View { page: 99, ..Default::default() }, false).contains("/OpenAction["));
}

/// It goes over each page, seen through, and is no part of the text of a tagged PDF.
#[test]
fn watermark() {
    let mut f = render::Fonts::default();
    let face = f.find("Carlito", true, false);
    let mark = Some(f.shape_text(&face, "Borrador"));
    for tagged in [false, true] {
        let tags = tagged.then(|| std::sync::Arc::new(crate::Structure::plain("es")));
        let op = Options { watermark: mark.clone(), tags, ..Default::default() };
        let b = create_with(&pages(2), &op, &AtomicBool::new(false)).unwrap();
        if let Some(s) = tool("pdftotext", &b, &[]) {
            assert_eq!(s.split_whitespace().collect::<String>().matches("Borrador").count(), 2, "{s}");
        }
        if let Some(s) = tool("qpdf", &b, &["--check"]) {
            assert!(!s.contains("rror"), "{s}");
        }
        assert!(String::from_utf8_lossy(&b).contains("/V25<</ca 0.25/CA 0.25>>"));
    }
}

#[test]
fn how_pages_come_in() {
    let ways = [
        (Entry::Split { vertical: true, inwards: false }, "/S/Split/Dm/V/M/O"),
        (Entry::Blinds { vertical: false }, "/S/Blinds/Dm/H"),
        (Entry::Box { inwards: true }, "/S/Box/M/I"),
        (Entry::Wipe(180), "/S/Wipe/Di 180"),
        (Entry::Dissolve, "/S/Dissolve"),
        (Entry::Glitter(315), "/S/Glitter/Di 315"),
        (Entry::Push(270), "/S/Push/Di 270"),
        // PDF does not have these.
        (Entry::Push(90), "/S/Wipe/Di 90"),
        (Entry::Cover(90), "/S/Wipe/Di 90"),
        (Entry::Uncover(180), "/S/Wipe/Di 180"),
        (Entry::Cover(0), "/S/Cover/Di 0"),
        (Entry::Uncover(270), "/S/Uncover/Di 270"),
        (Entry::Fade, "/S/Fade"),
    ];
    let show: Vec<PageShow> = ways.iter().map(|w| PageShow { entry: Some((w.0, 0.5)), after: None }).chain([PageShow { entry: None, after: Some(12.) }, PageShow::default()]).collect();
    // One page more than there are ways.
    let b = create_with(&pages(16), &Options { show, ..Default::default() }, &AtomicBool::new(false)).unwrap();
    let t = String::from_utf8_lossy(&b).into_owned();
    for (_, w) in ways {
        let times = ways.iter().filter(|x| x.1 == w).count();
        assert_eq!(t.matches(&format!("/Trans<</Type/Trans/D 0.5{w}>>")).count() + t.matches(&format!("/Trans<</Type/Trans/D .5{w}>>")).count(), times, "{w}");
    }
    assert!(t.matches("/Dur 12").count() == 1 && t.matches("/Trans<<").count() == 13);
    if let Some(s) = tool("qpdf", &b, &["--check"]) {
        assert!(!s.contains("rror"), "{s}");
    }
}

#[test]
fn nested_bookmarks() {
    let m = |t: &str, level, page| Bookmark { title: t.into(), level, page, y: 50. };
    let op = Options { bookmarks: vec![m("Uno", 1, 0), m("Uno.a", 2, 0), m("Uno.b", 3, 1), m("Dos", 1, 2), m("Fuera", 1, 9), m(" ", 1, 0)], ..Default::default() };
    let l = create_now(&pages(3), &op);
    let cat = l.catalog();
    assert!(cat.contains("/PageMode/UseOutlines"));
    let root = l.obj(ParsedPdf::ref_after(&cat, "/Outlines").unwrap());
    // Two at the first level; those pointing outside or without a title are left out.
    assert!(root.contains("/Count 2"), "{root}");
    let one = l.obj(ParsedPdf::ref_after(&root, "/First").unwrap());
    assert_eq!(text(&one, "/Title"), "Uno");
    let two = l.obj(ParsedPdf::ref_after(&one, "/Next").unwrap());
    assert_eq!(text(&two, "/Title"), "Dos");
    assert!(!two.contains("/Next") && !two.contains("/First"));
    let a = l.obj(ParsedPdf::ref_after(&one, "/First").unwrap());
    assert_eq!(text(&a, "/Title"), "Uno.a");
    let b = l.obj(ParsedPdf::ref_after(&a, "/First").unwrap());
    assert_eq!(text(&b, "/Title"), "Uno.b");
    // Leads to the second page, 50 points below the top edge.
    let page_idx2: usize = b.split("/Dest[").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(l.obj(page_idx2).contains("/Type/Page/"));
    assert!(b.contains("/XYZ null 350 null"), "{b}");
    // Without bookmarks, no outline.
    assert!(!create_now(&pages(1), &Options::default()).catalog().contains("/Outlines"));
    if let Some(s) = tool("qpdf", &create_with(&pages(3), &op, &AtomicBool::new(false)).unwrap(), &["--check"]) {
        assert!(s.contains("No syntax or stream encoding errors"), "{s}");
    }
}

#[test]
fn internal_external_links_and_notes() {
    let mut p = pages(2);
    let e = |d: &str, x: f32| PageLink { turn: 0., bbox: [x, 100., 50., 12.], target: d.into() };
    p[0].links = vec![e("https://ejemplo.org/a b", 10.), e("#_Toc1", 70.), e("#sin_sitio", 130.), e("file:///etc/passwd", 190.)];
    let mut op = Options { notes: vec![Note { page: 1, bbox: [10., 100., 50., 12.], author: "Ana".into(), text: "revisar esto".into() }], ..Default::default() };
    op.targets.insert("#_Toc1".into(), (1, 200.));
    let l = create_now(&p, &op);
    let t = l.all_items().join("\n");
    assert_eq!(t.matches("/Subtype/Link").count(), 2, "solo la web y el salto que existe");
    assert!(t.contains("/URI(https://ejemplo.org/a%20b)"));
    let pages: Vec<String> = l.all_items().into_iter().filter(|o| o.contains("/Type/Page/")).collect();
    let id2 = (1..=l.positions.len()).find(|i| l.obj(*i) == pages[1]).unwrap();
    assert!(t.contains(&format!("/Dest[{id2} 0 R/XYZ null 200 null]")), "{t}");
    let note = pages[1].split("/Subtype/Text").nth(1).unwrap();
    assert_eq!((text(note, "/T").as_str(), text(note, "/Contents").as_str()), ("Ana", "revisar esto"));
    // No links or notes.
    let l = create_now(&p, &Options { links: false, notes: vec![], ..op.clone() });
    let t = l.all_items().join("\n");
    assert!(!t.contains("/Subtype/Link") && !t.contains("/Subtype/Text"));
    if let Some(s) = tool("pdftotext", &create_with(&p, &op, &AtomicBool::new(false)).unwrap(), &["-enc", "UTF-8", "-f", "2", "-l", "2"]) {
        assert!(s.contains("Página 2") && !s.contains("Página 1"), "{s}");
    }
}

#[test]
fn jpeg_images_and_resolution() {
    let mut png = vec![];
    let im = image::RgbaImage::from_fn(1000, 1000, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255]));
    im.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut jpg = vec![];
    image::DynamicImage::ImageRgba8(im).into_rgb8().write_to(&mut Cursor::new(&mut jpg), image::ImageFormat::Jpeg).unwrap();
    let page_idx = |d: &Vec<u8>| {
        let mut p = Page { width: 300., height: 300., ..Default::default() };
        // One inch per side.
        p.commands.push(Command::Image { x: 0., y: 0., w: 72., h: 72., data: Arc::new(d.clone()), clip: [0.; 4] });
        p
    };
    let show = |d: &Vec<u8>, images: Images| {
        let l = create_now(&[page_idx(d)], &Options { images, ..Default::default() });
        let o = l.all_items().into_iter().find(|o| o.contains("/Subtype/Image")).unwrap();
        (ParsedPdf::ref_after(&o, "/Width").unwrap(), o.contains("/DCTDecode"), l.b.len())
    };
    let sin = Images::default();
    assert_eq!(show(&png, sin).0, 300, "a 300 ppp como siempre");
    assert_eq!(show(&png, Images { dpi: 150, ..sin }).0, 150);
    let j = Images { quality: Quality::Jpeg(80), dpi: 150 };
    let (w, dct, weight) = show(&png, j);
    assert!(w == 150 && dct);
    assert!(weight < show(&png, Images { dpi: 150, ..sin }).2);
    // The lossless JPEG passes through untouched; as JPEG at 150 dpi it is downscaled.
    assert_eq!(show(&jpg, sin).0, 1000);
    let (w, dct, _) = show(&jpg, j);
    assert!(w == 150 && dct);
    // If it is already small, it is not recompressed.
    assert_eq!(show(&jpg, Images { quality: Quality::Jpeg(80), dpi: 1200 }).0, 1000);
}

/// A huge picture of few bytes, with a thousand looks: it is not read a thousand times.
#[test]
fn too_many_looks_of_a_picture() {
    use ooxml::picture::{Look, Tone};
    let huge = Arc::new(render::image_write::png(&vec![90; 8000 * 8000], 8000, 8000, image::ExtendedColorType::L8).unwrap());
    let small = Arc::new(render::image_write::png(&[200, 100, 50].repeat(16), 4, 4, image::ExtendedColorType::Rgb8).unwrap());
    let mut p = Page { width: 300., height: 300., ..Default::default() };
    for i in 1..=1000 {
        p.commands.push(render::look::command([0., 0., 20., 20.], huge.clone(), [0.; 4], Look { bright: i as f32 / 1000., ..Look::default() }.into()));
    }
    let grey = Look { tone: Tone::Grey, ..Look::default() };
    p.commands.push(render::look::command([50., 50., 20., 20.], small, [0.25, 0., 0., 0.], grey.into()));
    let l = create_now(&[p], &Options::default());
    let v: Vec<String> = l.all_items().into_iter().filter(|o| o.contains("/Subtype/Image")).collect();
    // Nine with their look, the rest as the file is, and the other one.
    assert_eq!(v.len(), 11);
    assert_eq!(v.iter().filter(|o| ParsedPdf::ref_after(o, "/Width") == Some(3)).count(), 1, "without what is cropped");
}

/// A link of a turned text is only on it, and not on all of the box around it.
#[test]
fn links_of_turned_text() {
    let mut p = pages(1);
    p[0].links = vec![PageLink { turn: 90., bbox: [80., 100., 60., 20.], target: "https://example.org/".into() }];
    let l = create_now(&p, &Options::default());
    let t = l.all_items().join("\n");
    let h = p[0].height;
    let [top, bottom] = [80., 140.].map(|y| (h - y).round());
    let numbers = |k: &str| -> Vec<f32> { t.split(&format!("{k}[")).nth(1).unwrap().split(']').next().unwrap().split(' ').map(|v| v.parse::<f32>().unwrap().round()).collect() };
    assert_eq!(numbers("/Rect"), [100., bottom, 120., top]);
    // Where the text begins is at the top right.
    assert_eq!(numbers("/QuadPoints"), [120., top, 120., bottom, 100., top, 100., bottom]);
}
