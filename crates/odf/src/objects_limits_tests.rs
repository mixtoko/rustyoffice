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

/// The copies of a sheet have the same object: in a package it is there once, and as small as it is.
#[test]
fn an_object_of_many_sheets_is_there_once() {
    const LARGE: usize = 1 << 20;
    let b = ods();
    let x = text_of(&b, "content.xml");
    let (i, j) = (x.find("<table:table ").unwrap(), x.find("</table:table>").unwrap() + 14);
    let all: String = (0..30).map(|n| x[i..j].replace("Uno", &format!("H{n}")).replace("./Object 2", &format!("./Object {}", 2 + n))).collect();
    let mut b = with(&b, "content.xml", format!("{}{all}{}", &x[..i], &x[j..]).into_bytes());
    // LibreOffice writes one for each sheet, although they are the same.
    for n in 0..30 {
        b = with(&b, &format!("Object {}", 2 + n), vec![7; LARGE]);
    }
    let c = crate::sheets::to_xlsx(&b).unwrap().bytes;
    testdir::package::check("ODS of many sheets with an object", &c);
    assert_eq!((parts(&c, "xl/embeddings/").len(), taken(&c, ".bin")), (2, LARGE));
    assert!(c.len() < LARGE / 4, "{}", c.len());
    let mut q = package(&c);
    for n in 1..=30 {
        let rels = q.relationships(&format!("xl/worksheets/sheet{n}.xml"));
        assert_eq!(rels.values().filter(|r| r.target.starts_with("xl/embeddings/")).count(), 2);
    }
}
/// An XLSX of many sheets, each with an object, all with the same picture.
fn book(sheets: usize, objects: usize, picture: Option<Vec<u8>>) -> Vec<u8> {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let mut v: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"/>".into()),
        ("_rels/.rels".into(), format!("<Relationships xmlns=\"{P}\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
    ];
    let (mut names, mut rels) = (String::new(), String::new());
    for i in 1..=sheets {
        names += &format!("<sheet name=\"H{i}\" sheetId=\"{i}\" r:id=\"rId{i}\"/>");
        rels += &format!("<Relationship Id=\"rId{i}\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>");
        let list: String = (0..objects).map(|k| format!("<oleObject progId=\"Equation.3\" shapeId=\"{}\" r:id=\"rId2\"><objectPr r:id=\"rId3\"><anchor><from><col>1</col><colOff>0</colOff><row>{k}</row><rowOff>0</rowOff></from><to><col>4</col><colOff>0</colOff><row>{}</row><rowOff>0</rowOff></to></anchor></objectPr></oleObject>", 1025 + k, k + 7)).collect();
        v.push((format!("xl/worksheets/sheet{i}.xml"), format!("<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\"><sheetData/><oleObjects>{list}</oleObjects></worksheet>")));
        v.push((format!("xl/worksheets/_rels/sheet{i}.xml.rels"), format!("<Relationships xmlns=\"{P}\"><Relationship Id=\"rId2\" Type=\"{R}/oleObject\" Target=\"../embeddings/oleObject1.bin\"/><Relationship Id=\"rId3\" Type=\"{R}/image\" Target=\"../media/image1.emf\"/></Relationships>")));
    }
    v.push(("xl/workbook.xml".into(), format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets>{names}</sheets></workbook>")));
    v.push(("xl/_rels/workbook.xml.rels".into(), format!("<Relationships xmlns=\"{P}\">{rels}</Relationships>")));
    v.push(("xl/embeddings/oleObject1.bin".into(), "cosas raras".into()));
    let v: Vec<(&str, &str)> = v.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect();
    let mut q = Package::new(&v);
    if let Some(p) = picture {
        q.set("xl/media/image1.emf", p);
    }
    q.write().unwrap()
}
#[test]
fn a_picture_of_many_sheets_leaves_room_for_the_rest() {
    // All together, more than what may be read of a package.
    let c = crate::sheets::from_xlsx(&book(60, 1, Some(vec![0; 40 << 20]))).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let x = text_of(&c.bytes, "content.xml");
    assert_eq!((x.matches("<draw:object-ole ").count(), x.matches("<draw:image ").count(), x.matches("<table:table ").count()), (60, 60, 60));
    assert_eq!(package(&c.bytes).names().filter(|n| n.starts_with("pictures/")).count(), 1);
    // One that is not there is said.
    assert_eq!(crate::sheets::from_xlsx(&book(1, 1, None)).unwrap().warnings, [UNSEEN]);
}
#[test]
fn more_than_what_is_read_again_is_said() {
    let png = Some(b"\x89PNG\r\n\x1a\n".to_vec());
    for (n, all) in [(1_000, true), (1_100, false)] {
        let c = crate::sheets::from_xlsx(&book(1, n, png.clone())).unwrap();
        let back = crate::sheets::to_xlsx(&c.bytes).unwrap();
        // Those that are not there have been said when they were left out.
        assert!(c.warnings.is_empty() == all && back.warnings.is_empty(), "{n}: {:?} {:?}", c.warnings, back.warnings);
        let read = text_of(&back.bytes, "xl/worksheets/sheet1.xml").matches("<mc:Choice ").count();
        assert_eq!(read == n, all, "{read} of {n}");
    }
}
/// In an ODS in a single file, what an object has is written in it.
#[test]
fn an_object_inside_of_a_flat_sheet_is_said() {
    let x = text_of(&ods(), "content.xml").replace("document-content", "document").replace("<draw:object-ole xlink:href=\"./Object 2\"/>", "<draw:object-ole><office:binary-data>AAAA</office:binary-data></draw:object-ole>");
    let x = x.replacen("<office:document ", &format!("<office:document office:mimetype=\"{TYPE}.spreadsheet\" "), 1).replace("<draw:object xlink:href=\"./Object 1\"/><draw:image xlink:href=\"./ObjectReplacements/Object 1\"/>", "<draw:text-box/>");
    let c = crate::sheets::to_xlsx(x.as_bytes()).unwrap();
    assert_eq!(c.warnings, [UNSEEN]);
}
