//! What a file made to take everything can take, and what is said of what does not fit.
use super::*;

/// The size once unpacked of the parts whose name ends so.
fn taken(b: &[u8], end: &str) -> usize {
    let mut q = package(b);
    let names: Vec<String> = q.names().filter(|n| n.ends_with(end)).map(String::from).collect();
    names.iter().map(|n| q.part(n).unwrap().len()).sum()
}
fn sized(n: usize, w: usize, picture: usize) -> String {
    format!("<draw:frame svg:width=\"{w}pt\" svg:height=\"40pt\" text:anchor-type=\"as-char\"><draw:object xlink:href=\"./Object {n}\"/><draw:image xlink:href=\"./ObjectReplacements/Object {picture}\"/></draw:frame>")
}
fn with(b: &[u8], n: &str, new: Vec<u8>) -> Vec<u8> {
    let mut q = package(b);
    q.set(n, new);
    q.write().unwrap()
}
/// A body with those frames: in a text, in a paragraph.
fn body(kind: &str, frames: &str) -> String {
    if kind == "text" { format!("<text:p>{frames}</text:p>") } else { frames.into() }
}

#[test]
fn one_metafile_of_many_sizes_is_there_once() {
    const LARGE: usize = 3 << 20;
    let svm = [b"VCLMTF".to_vec(), vec![0; LARGE]].concat();
    for (kind, office, back, dir) in PAIRS {
        let all: String = (0..50).map(|i| sized(1, 40 + i, 1)).collect();
        let b = several(kind, &[("spreadsheet", sheet())], "", &body(kind, &all));
        let b = with(&b, "ObjectReplacements/Object 1", svm.clone());
        let c = office(&b).unwrap().bytes;
        assert!(taken(&c, ".svm") < 2 * LARGE, "{kind}: {}", taken(&c, ".svm"));
        let r = back(&c).unwrap().bytes;
        assert_eq!(text_of(&r, "content.xml").matches("<draw:object ").count(), 50, "{kind}");
        assert_eq!(taken(&r, ".svm"), svm.len(), "{kind}");

        // The same picture for 60 different objects.
        let objects: Vec<(&str, String)> = (0..60).map(|i| ("spreadsheet", sheet().replace("dentro", &format!("n{i}")))).collect();
        let all: String = (0..60).map(|i| sized(i + 1, 40, 1)).collect();
        let b = with(&several(kind, &objects, "", &body(kind, &all)), "ObjectReplacements/Object 1", svm.clone());
        let c = office(&b).unwrap().bytes;
        assert!(taken(&c, ".svm") <= MAX_COPIES + 2 * LARGE, "{kind}: {}", taken(&c, ".svm"));
        assert_eq!(parts(&c, &format!("{dir}/embeddings/")).len(), 60, "{kind}");
        // Each one says what it is of.
        let mut q = package(&c);
        let media: Vec<String> = q.names().filter(|n| n.contains("/media/")).map(String::from).collect();
        let of: HashSet<u128> = media.iter().filter_map(|n| Some(stand_in::of(&q.part(n).unwrap())?.content)).collect();
        assert_eq!(of.len(), 60, "{kind}");
    }
}

#[test]
fn what_is_already_of_odf_counts_too() {
    for (kind, office, back, _) in PAIRS {
        let objects: Vec<(&str, String)> = (0..6).map(|i| ("spreadsheet", sheet().replace("dentro", &format!("{i}{}", " ".repeat(300_000))))).collect();
        let all: String = (0..6).map(|i| sized(i + 1, 40, i + 1)).collect();
        let c = office(&several(kind, &objects, "", &body(kind, &all))).unwrap().bytes;
        let work = Work::begin();
        LEFT.with_borrow_mut(|l| l.as_mut().unwrap().bytes = 1_000_000);
        let r = back(&c).unwrap().bytes;
        let x = text_of(&r, "content.xml");
        assert_eq!((x.matches("<draw:object ").count(), x.matches("<draw:object-ole ").count()), (3, 3), "{kind}");
        assert_eq!(work.lost(), [AS_IT_WAS], "{kind}");
    }
}

/// A manifest that says the same thing many times, and frames of what is not there.
#[test]
fn what_is_said_many_times_is_looked_at_once() {
    for (kind, office, _, dir) in PAIRS {
        let b = several(kind, &[("text", content("<office:text><text:p>dentro</text:p></office:text>"))], "", &body(kind, &(sized(1, 40, 1) + &sized(7, 40, 7).repeat(3000))));
        let m = text_of(&b, "META-INF/manifest.xml");
        let mut entries: String = (0..30_000).map(|i| format!("<manifest:file-entry manifest:full-path=\"Object 1/x{i:09}{}/\" manifest:media-type=\"a\"/>", "y".repeat(60))).collect();
        entries += &"<manifest:file-entry manifest:full-path=\"Object 1/content.xml\" manifest:media-type=\"text/xml\"/>".repeat(30_000);
        let b = with(&b, "META-INF/manifest.xml", m.replacen("<manifest:file-entry", &(entries + "<manifest:file-entry"), 1).into_bytes());
        let t = testdir::CpuTimer::start();
        let c = office(&b).unwrap().bytes;
        assert!(t.elapsed().as_secs() < 5, "{kind}: {:?}", t.elapsed());
        assert_eq!(parts(&c, &format!("{dir}/embeddings/")).len(), 1, "{kind}");
    }
}

#[test]
fn what_is_lost_inside_is_said_of_the_document() {
    for (kind, office, back, dir) in PAIRS {
        let c = office(&outer(kind, &[])).unwrap().bytes;
        let of_office = for_office(&Arc::new(c.clone())).unwrap();
        assert!(of_office.warnings.is_empty(), "{kind}: {:?}", of_office.warnings);
        let part = format!("{dir}/embeddings/oleobject1.xlsx");
        let inside = package(&of_office.bytes).part(&part).unwrap();
        let macros = with(&inside, "xl/vbaProject.bin", b"\xD0\xCF\x11\xE0".to_vec());
        let r = back(&with(&of_office.bytes, &part, macros)).unwrap();
        assert_eq!(r.warnings, [MACROS], "{kind}");
        // To the other family too, and what cannot be translated.
        let part = format!("{dir}/embeddings/oleobject1.ods");
        let inside = package(&c).part(&part).unwrap();
        let macros = with(&inside, "Basic/Standard/Module1.xml", b"<a/>".to_vec());
        assert_eq!(for_office(&Arc::new(with(&c, &part, macros))).unwrap().warnings, [MACROS], "{kind}");
        let broken = with(&inside, "content.xml", b"<roto".to_vec());
        assert_eq!(for_office(&Arc::new(with(&c, &part, broken))).unwrap().warnings, [AS_IT_WAS], "{kind}");
        // One that Office put there is of Office already.
        let mut q = package(&c);
        let rels = q.names().find(|n| n.ends_with(".rels") && package(&c).part(n).is_ok_and(|b| String::from_utf8_lossy(&b).contains("oleObject1.ods"))).unwrap().to_string();
        let t = String::from_utf8(q.part(&rels).unwrap()).unwrap().replace("oleObject1.ods", "Hoja1.ods");
        q.set(&rels, t.into_bytes());
        let b = q.part(&part).unwrap();
        q.set(&format!("{dir}/embeddings/Hoja1.ods"), b);
        q.delete(&part);
        assert!(for_office(&Arc::new(q.write().unwrap())).is_none(), "{kind}");
    }
}

/// In a sheet, the same as in the others.
#[test]
fn one_metafile_of_a_sheet_is_there_once() {
    let b = ods();
    let x = text_of(&b, "content.xml");
    let (i, j) = (x.find("<draw:frame").unwrap(), x.find("</draw:frame>").unwrap() + 13);
    let all: String = (0..50).map(|n| x[i..j].replace("svg:width=\"6cm\"", &format!("svg:width=\"{}pt\"", 60 + n)).replace(" table:end-cell-address=\"Uno.D6\" table:end-x=\"1cm\" table:end-y=\"0.2cm\"", "")).collect();
    let svm = [b"VCLMTF".to_vec(), vec![0; 3 << 20]].concat();
    let b = with(&with(&b, "content.xml", format!("{}{all}{}", &x[..i], &x[j..]).into_bytes()), "ObjectReplacements/Object 1", svm.clone());
    let c = crate::sheets::to_xlsx(&b).unwrap().bytes;
    assert_eq!(taken(&c, ".svm"), svm.len() + stand_in::mark(&stand_in::Key::new(0, (1., 1.))).len());
    let r = crate::sheets::from_xlsx(&c).unwrap().bytes;
    assert_eq!((text_of(&r, "content.xml").matches("<draw:object ").count(), taken(&r, ".svm")), (50, svm.len()));
}
