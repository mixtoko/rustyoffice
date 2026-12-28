use super::*;
use crate::write::write;
use crate::tests::assemble;

// Without a password.
fn fields(b: &[u8]) -> Result<Signed, Error> {
    super::fields(b, None)
}
fn after(b: &[u8], end: usize) -> After {
    super::after(b, None, end)
}
fn unseen(b: &[u8]) -> Vec<Unseen> {
    super::unseen(b, None).unwrap_or_default()
}
fn prepare(b: &[u8], n: &New) -> Result<Prepared, Error> {
    super::prepare(b, None, n, None)
}

fn base() -> Vec<u8> {
    let objs = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R>>".to_vec(),
        b"<</Length 8>>\nstream\n0 0 m S \nendstream".to_vec(),
        b"<</Title(t)>>".to_vec(),
    ];
    assemble(&objs, "/Root 1 0 R/Info 5 0 R")
}

fn new() -> New {
    New { sub_filter: "ETSI.CAdES.detached".into(), time: "D:20261222103000+01'00'".into(), reason: Some("Prueba ñ".into()), signer: Some("Yo".into()), reserve: 200, hash: "SHA256".into(), ..Default::default() }
}

/// Signed with a fake signature: what this module does not check.
fn sign(b: &[u8]) -> Vec<u8> {
    let p = prepare(b, &new()).unwrap();
    let [a, z] = p.ranges();
    assert!(a.ends_with(b"/Contents") && z.starts_with(b">>"));
    p.finish(&[0x30, 0x03, 1, 2, 3]).unwrap()
}

/// An incremental update with these objects.
fn update(b: &[u8], objs: &[(u32, &str)]) -> Vec<u8> {
    let f = File::open(b.to_vec(), None).unwrap();
    let prev = f.chain[0];
    let size = f.trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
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
    let info = match f.trailer.get(b"Info") {
        Some(Obj::Ref(i, g)) => format!("/Info {i} {g} R"),
        _ => String::new(),
    };
    out.extend_from_slice(format!("trailer\n<</Size {size}/Root 1 0 R{info}/Prev {prev}>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    out
}

fn end(f: &Field) -> usize {
    (f.byte_range[2] + f.byte_range[3]) as usize
}

#[test]
fn a_signature_is_added_and_read_back() {
    let b = sign(&base());
    let s = fields(&b).unwrap();
    assert_eq!(s.fields.len(), 1);
    let f = &s.fields[0];
    assert!(f.problem.is_none(), "{:?}", f.problem);
    assert_eq!(f.name, "Signature1");
    assert_eq!(f.sub_filter, b"ETSI.CAdES.detached");
    assert_eq!(f.reason.as_deref(), Some("Prueba ñ"));
    assert_eq!(f.signer.as_deref(), Some("Yo"));
    assert_eq!(f.time.as_deref(), Some(&b"D:20261222103000+01'00'"[..]));
    let (a, z) = f.gap.unwrap();
    assert_eq!(f.byte_range, vec![0, a as i64, z as i64, (b.len() - z) as i64]);
    assert_eq!(&f.contents[..5], &[0x30, 0x03, 1, 2, 3]);
    assert_eq!(f.contents.len(), 200);
    assert_eq!(end(f), b.len());
    assert_eq!(after(&b, end(f)), After::Nothing);
    // Still a document that reads.
    let d = crate::Document::open(b.clone(), None).unwrap();
    assert_eq!(d.page_count(), 1);
}

#[test]
fn a_second_signature_keeps_the_first() {
    let once = sign(&base());
    let twice = sign(&once);
    assert!(twice.starts_with(&once));
    let s = fields(&twice).unwrap();
    assert_eq!(s.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Signature1", "Signature2"]);
    assert_eq!(after(&twice, end(&s.fields[0])), After::Signatures);
    assert_eq!(after(&twice, end(&s.fields[1])), After::Nothing);
}

#[test]
fn changes_after_signing_are_told_apart() {
    let b = sign(&base());
    let e = b.len();
    // The page content replaced.
    let x = update(&b, &[(4, "<</Length 8>>\nstream\n9 9 m S \nendstream")]);
    assert!(matches!(after(&x, e), After::Changed(_)), "{:?}", after(&x, e));
    // The page given other resources.
    let x = update(&b, &[(3, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Rotate 90>>")]);
    assert!(matches!(after(&x, e), After::Changed(_)));
    // A comment added to the page: other readers show it over the page, so it is a change.
    let f = File::open(b.clone(), None).unwrap();
    let size = f.trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
    let page = f.get(3).unwrap();
    let annots = page.as_dict().unwrap().get(b"Annots").cloned().unwrap();
    let Obj::Array(mut a) = annots else { panic!() };
    a.push(Obj::Ref(size, 0));
    let mut v = vec![];
    write(&Obj::Array(a), &mut v).unwrap();
    let page = format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Annots{}>>", String::from_utf8_lossy(&v));
    let note = "<</Type/Annot/Subtype/Text/Rect[0 0 10 10]/Contents(hola)>>";
    let x = update(&b, &[(3, page.as_str()), (size, note)]);
    assert!(matches!(after(&x, e), After::Changed(_)));
    // The information dictionary changed: added.
    let x = update(&b, &[(5, "<</Title(otro)>>")]);
    assert_eq!(after(&x, e), After::Other);
    // An object removed (freed in an update).
    let mut x = b.clone();
    let f = File::open(b.clone(), None).unwrap();
    let at = x.len();
    x.extend_from_slice(format!("xref\n4 1\n0000000000 00001 f \ntrailer\n<</Size {size}/Root 1 0 R/Prev {}>>\nstartxref\n{at}\n%%EOF\n", f.chain[0]).as_bytes());
    assert!(matches!(after(&x, e), After::Changed(_)));
    // Junk after the signature that is not an update: some readers look for objects in it.
    let mut x = b.clone();
    x.extend_from_slice(b"4 0 obj\n<</Length 8>>\nstream\n9 9 m S \nendstream\nendobj\n");
    assert!(is_changed(after(&x, e)));
    x.extend_from_slice(b"startxref\n99999999\n%%EOF\n");
    assert!(matches!(after(&x, e), After::Changed(_)));
    // White space after it is nothing.
    let mut x = b.clone();
    x.extend_from_slice(b"\r\n\n");
    assert_eq!(after(&x, e), After::Nothing);
    // A signature that does not end a revision.
    assert!(matches!(after(&b, e - 10), After::Changed(_)));
}

#[test]
fn broken_signature_dictionaries_say_so() {
    let b = sign(&base());
    let f = &fields(&b).unwrap().fields[0];
    let (a, _) = f.gap.unwrap();
    // A second /Contents.
    let mut x = b.clone();
    let i = x.windows(10).rposition(|w| w == b"/ByteRange").unwrap();
    x[i..i + 10].copy_from_slice(b"/Contents ");
    let g = fields(&x).unwrap();
    assert!(g.fields[0].problem.is_some());
    // Something other than hex digits in the signature.
    let mut x = b.clone();
    x[a + 20] = b' ';
    assert!(fields(&x).unwrap().fields[0].problem.is_some());
    // Unsigned documents have no fields, and broken ones do not panic.
    assert!(fields(&base()).unwrap().fields.is_empty());
    for cut in [10, 100, b.len() / 2, b.len() - 5] {
        let _ = fields(&b[..cut]);
        let _ = after(&b[..cut], cut / 2);
    }
    assert!(matches!(after(&b, b.len() + 1), After::Changed(_)));
}

/// A PDF whose cross-reference is a stream.
fn with_xref_stream() -> Vec<u8> {
    let objs = ["<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[]>>>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>", "<</Type/Page/Parent 2 0 R/Annots[]>>"];
    let mut b = b"%PDF-1.7\n".to_vec();
    let mut offs = vec![];
    for (i, o) in objs.iter().enumerate() {
        offs.push(b.len());
        b.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let x = b.len();
    let mut rows = vec![0u8, 0, 0, 0, 0, 0xff, 0xff];
    for o in offs.iter().chain([&x]) {
        rows.push(1);
        rows.extend_from_slice(&(*o as u32).to_be_bytes());
        rows.extend_from_slice(&[0, 0]);
    }
    b.extend_from_slice(format!("4 0 obj\n<</Type/XRef/Size 5/W[1 4 2]/Root 1 0 R/Length {}>>stream\n", rows.len()).as_bytes());
    b.extend_from_slice(&rows);
    b.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{x}\n%%EOF\n").as_bytes());
    b
}

#[test]
fn files_with_cross_reference_streams_get_one_too() {
    let b = with_xref_stream();
    assert!(crate::Document::open(b.clone(), None).is_ok());
    let s = sign(&b);
    let f = File::open(s.clone(), None).unwrap();
    assert!(!f.rebuilt);
    let x = f.chain[0];
    assert!(!s[x..].starts_with(b"xref"));
    let g = fields(&s).unwrap();
    assert_eq!(g.fields.len(), 1, "{:?}", g);
    assert_eq!(after(&s, end(&g.fields[0])), After::Nothing);
    let t = sign(&s);
    let g = fields(&t).unwrap();
    assert_eq!(after(&t, end(&g.fields[0])), After::Signatures);
}

/// A document of the suite, through its PDF exporter: tagged and PDF/A.
fn suite_pdf(archive: bool, tagged: bool) -> Vec<u8> {
    let (docx, _) = document::plain::to_docx(b"Hola\n\nmundo", document::plain::Format::from_extension("txt").unwrap()).unwrap();
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    let d = document::Document::from_package(&mut q).unwrap();
    let mut f = render::Fonts::default();
    let pages = layout::layout(&d, &mut f);
    let mut op = pdf::Options::with_title("t");
    op.archive = archive;
    if tagged {
        op.tags = Some(std::sync::Arc::new(pdf::tags::from_document(&d, "es-ES")));
    }
    pdf::create_with(&pages, &op, &std::sync::atomic::AtomicBool::new(false)).unwrap()
}

#[test]
fn tagged_and_archive_exports_stay_so() {
    let b = suite_pdf(true, true);
    let s = sign(&b);
    let f = File::open(s.clone(), None).unwrap();
    let cat = f.catalog();
    assert!(cat.get(b"Metadata").is_some() && cat.get(b"MarkInfo").is_some());
    // The widget is in the structure tree, as a form field.
    let root = f.resolve(cat.get(b"StructTreeRoot").unwrap()).as_dict().cloned().unwrap();
    let tree = f.resolve(root.get(b"ParentTree").unwrap()).as_dict().cloned().unwrap();
    let nums = tree.get(b"Nums").unwrap().as_array().unwrap().to_vec();
    let key = nums[nums.len() - 2].as_i64().unwrap();
    assert_eq!(root.get(b"ParentTreeNextKey").and_then(Obj::as_i64), Some(key + 1));
    let elem = f.resolve(&nums[nums.len() - 1]).as_dict().cloned().unwrap();
    assert_eq!(elem.get(b"S").and_then(Obj::as_name), Some(&b"Form"[..]));
    let g = fields(&s).unwrap();
    assert_eq!(g.fields.len(), 1);
    let (n, _) = Document::open(s.clone(), None).unwrap().pages[0].at.unwrap();
    let p = dict_of(&f, n).unwrap();
    assert_eq!(p.get(b"Tabs").and_then(Obj::as_name), Some(&b"S"[..]));
    let w = f.resolve(&p.get(b"Annots").unwrap().as_array().unwrap().last().cloned().unwrap()).as_dict().cloned().unwrap();
    assert_eq!(w.get(b"StructParent").and_then(Obj::as_i64), Some(key));
    assert_eq!(w.get(b"F").and_then(Obj::as_i64), Some(132));
    // A second signature is only an added signature for the first.
    let t = sign(&s);
    let g = fields(&t).unwrap();
    assert_eq!(after(&t, end(&g.fields[0])), After::Signatures);
    // Plain exports too.
    let p = sign(&suite_pdf(false, false));
    assert_eq!(fields(&p).unwrap().fields.len(), 1);
    assert!(crate::Document::open(p, None).is_ok());
}

#[test]
fn text_strings() {
    assert_eq!(text(b"\xFE\xFF\x00h\x00\xF1"), "hñ");
    assert_eq!(text(b"\xEF\xBB\xBFh\xC3\xB1"), "hñ");
    assert_eq!(text(b"h\xF1"), "hñ");
    assert_eq!(text_string("a(b)\\"), b"(a\\(b\\)\\\\)".to_vec());
    assert_eq!(text_string("ñ"), b"<FEFF00F1>".to_vec());
}

/// The signed revision of a document made of these objects (1 is the catalog, 3 the page),
/// and `after` for an update made on it by `change`, which gets the signed file and its `/Size`.
fn tampered(objs: &[&str], trailer: &str, change: &dyn Fn(&[u8], u32) -> Vec<(u32, String)>) -> After {
    let base = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), trailer);
    assert!(crate::Document::open(base.clone(), None).is_ok());
    let b = sign(&base);
    let size = File::open(b.clone(), None).unwrap().trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
    let c = change(&b, size);
    let x = update(&b, &c.iter().map(|(n, s)| (*n, s.as_str())).collect::<Vec<_>>());
    after(&x, b.len())
}

const CATALOG: &str = "<</Type/Catalog/Pages 2 0 R>>";
const PAGES: &str = "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>";
const PAGE: &str = "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R>>";
const RESOURCES: &str = "<</Font<</F1 7 0 R>>>>";
const FONT: &str = "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>";
const PAY: &str = "(Pago: 100 EUR)";

fn content(dict: &str, text: &str) -> String {
    let data = format!("BT /F1 12 Tf 72 700 Td {text} Tj ET");
    format!("<<{dict}/Length {}>>\nstream\n{data}\nendstream", data.len())
}

/// The content says 900 now.
fn nine_hundred(_: &[u8], _: u32, dict: &str) -> Vec<(u32, String)> {
    vec![(4, content(dict, "(Pago: 900 EUR)"))]
}

/// The page of the signed file with these annotations after the ones it has.
fn page_with(b: &[u8], extra: &[String], keep: bool) -> String {
    let f = File::open(b.to_vec(), None).unwrap();
    let page = f.get(3).unwrap();
    let mut d = page.as_dict().unwrap().clone();
    let mut a = match d.get(b"Annots").map(|x| f.resolve(x).clone()) {
        Some(Obj::Array(a)) if keep => a,
        _ => vec![],
    };
    for e in extra {
        a.push(Obj::Ref(e.parse().unwrap(), 0));
    }
    d.insert(b"Annots", Obj::Array(a));
    let mut v = vec![];
    write(&Obj::Dict(d), &mut v).unwrap();
    String::from_utf8(v).unwrap()
}

fn is_changed(a: After) -> bool {
    matches!(a, After::Changed(_))
}

#[test]
fn objects_dressed_as_harmless_ones_are_still_what_the_page_shows() {
    let c100 = |dict: &str| content(dict, PAY);
    // v0, v1: the content stream says it is a cross-reference stream, or a security store.
    for dict in ["/Type/XRef", "/Type/DSS"] {
        let a = tampered(&[CATALOG, PAGES, PAGE, &c100(dict), "<<>>", RESOURCES, FONT], "/Root 1 0 R", &|b, s| nine_hundred(b, s, dict));
        assert!(is_changed(a.clone()), "{dict}: {a:?}");
    }
    // v2: the resources say they are a structure element, and the font changes.
    let a = tampered(&[CATALOG, PAGES, PAGE, &c100(""), "<<>>", "<</Type/StructElem/Font<</F1 7 0 R>>>>", FONT], "/Root 1 0 R", &|_, s| {
        vec![(6, format!("<</Type/StructElem/Font<</F1 {s} 0 R>>>>")), (s, "<</Type/Font/Subtype/Type1/BaseFont/Courier>>".into())]
    });
    assert!(is_changed(a.clone()), "v2: {a:?}");
    // v3: the security store of the catalog is the content.
    let a = tampered(&["<</Type/Catalog/Pages 2 0 R/DSS 4 0 R>>", PAGES, PAGE, &c100(""), "<<>>", RESOURCES, FONT], "/Root 1 0 R", &|b, s| nine_hundred(b, s, ""));
    assert!(is_changed(a.clone()), "v3: {a:?}");
    // v4: the form is the resources of the page.
    let a = tampered(&["<</Type/Catalog/Pages 2 0 R/AcroForm 6 0 R>>", PAGES, PAGE, &c100(""), "<<>>", RESOURCES, FONT], "/Root 1 0 R", &|b, s| {
        let f = File::open(b.to_vec(), None).unwrap();
        let mut d = f.get(6).unwrap().as_dict().unwrap().clone();
        d.insert(b"Font", Obj::Dict(Dict(vec![(b"F1".to_vec(), Obj::Ref(s, 0))])));
        let mut v = vec![];
        write(&Obj::Dict(d), &mut v).unwrap();
        vec![(6, String::from_utf8(v).unwrap()), (s, "<</Type/Font/Subtype/Type1/BaseFont/Courier>>".into())]
    });
    assert!(is_changed(a.clone()), "v4: {a:?}");
    // v5: the information dictionary of the trailer is the content.
    let a = tampered(&[CATALOG, PAGES, PAGE, &c100(""), "<<>>", RESOURCES, FONT], "/Root 1 0 R/Info 4 0 R", &|b, s| nine_hundred(b, s, ""));
    assert!(is_changed(a.clone()), "v5: {a:?}");
    // v6: the content says it is the metadata, and the catalog says so too.
    let a = tampered(&["<</Type/Catalog/Pages 2 0 R/Metadata 4 0 R>>", PAGES, PAGE, &c100("/Type/Metadata/Subtype/XML"), "<<>>", RESOURCES, FONT], "/Root 1 0 R", &|b, s| nine_hundred(b, s, "/Type/Metadata/Subtype/XML"));
    assert!(is_changed(a.clone()), "v6: {a:?}");
    // v7: the font says it is a signature field without a signature, even in the form.
    for cat in [CATALOG, "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[7 0 R]>>>>"] {
        let a = tampered(&[cat, PAGES, PAGE, &c100(""), "<<>>", RESOURCES, "<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FT/Sig>>"], "/Root 1 0 R", &|_, _| {
            vec![(7, "<</Type/Font/Subtype/Type1/BaseFont/Courier/FT/Sig/V 5 0 R>>".into())]
        });
        assert!(is_changed(a.clone()), "v7 {cat}: {a:?}");
    }
    // v8: the page points at an object that did not exist, defined after signing.
    let a = tampered(&[CATALOG, PAGES, "<</Type/Page/Parent 2 0 R/Contents[4 0 R 99 0 R]/Resources 6 0 R>>", &c100(""), "<<>>", RESOURCES, FONT], "/Root 1 0 R", &|_, _| {
        vec![(99, content("", "(Pago: 900 EUR)"))]
    });
    assert!(is_changed(a.clone()), "v8: {a:?}");
}

#[test]
fn annotations_added_or_removed_after_signing_are_changes() {
    let page = "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>";
    let stamp = "<</Type/Annot/Subtype/Stamp/Rect[300 600 500 650]/Name/Void/Contents(ANULADO)>>";
    let c = content("", PAY);
    let objs = [CATALOG, PAGES, page, &c, "<<>>", RESOURCES, FONT, stamp];
    let free_text = "<</Type/Annot/Subtype/FreeText/Rect[60 690 300 720]/DA(/Helv 12 Tf 0 g)/Contents(Pago: 900 EUR)>>";
    // v9: a FreeText over the amount, in the direct list of annotations.
    let a = tampered(&objs, "/Root 1 0 R", &|b, s| vec![(3, page_with(b, &[s.to_string()], true)), (s, free_text.into())]);
    assert!(is_changed(a.clone()), "v9: {a:?}");
    // v10: the stamp removed.
    let a = tampered(&objs, "/Root 1 0 R", &|b, _| vec![(3, page_with(b, &[], false))]);
    assert!(is_changed(a.clone()), "v10: {a:?}");
    // v11: a signature widget that is visible.
    let a = tampered(&objs, "/Root 1 0 R", &|b, s| {
        vec![
            (3, page_with(b, &[s.to_string()], true)),
            (s, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x)/Rect[60 690 300 720]/F 4/V {} 0 R/AP<</N {} 0 R>>>>", s + 1, s + 2)),
            (s + 1, "<</Type/Sig/Filter/Adobe.PPKLite/Contents<00>/ByteRange[0 0 0 0]>>".into()),
            (s + 2, content("/Type/XObject/Subtype/Form/BBox[0 0 240 30]", "(Pago: 900 EUR)")),
        ]
    });
    assert!(is_changed(a.clone()), "v11: {a:?}");
    // The same widget, invisible: another signature.
    let a = tampered(&objs, "/Root 1 0 R", &|b, s| {
        vec![
            (3, page_with(b, &[s.to_string()], true)),
            (s, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x)/Rect[0 0 0 0]/F 132/V {} 0 R>>", s + 1)),
            (s + 1, "<</Type/Sig/Filter/Adobe.PPKLite/Contents<00>/ByteRange[0 0 0 0]>>".into()),
        ]
    });
    assert_eq!(a, After::Signatures);
    // v12: objects nothing points to: not shown, but there.
    let a = tampered(&objs, "/Root 1 0 R", &|_, s| vec![(s, content("", "(Pago: 900 EUR)"))]);
    assert_eq!(a, After::Other);
    // The form changed in a way other readers use.
    let a = tampered(&["<</Type/Catalog/Pages 2 0 R/AcroForm 9 0 R>>", PAGES, page, &c, "<<>>", RESOURCES, FONT, stamp, "<</Fields[]>>"], "/Root 1 0 R", &|b, _| {
        let f = File::open(b.to_vec(), None).unwrap();
        let mut d = f.get(9).unwrap().as_dict().unwrap().clone();
        d.insert(b"NeedAppearances", Obj::Bool(true));
        let mut v = vec![];
        write(&Obj::Dict(d), &mut v).unwrap();
        vec![(9, String::from_utf8(v).unwrap())]
    });
    assert!(is_changed(a.clone()), "form: {a:?}");
}

#[test]
fn signing_after_a_signature_keeps_it_whatever_the_document_is() {
    let c = content("", PAY);
    for objs in [
        vec![CATALOG, PAGES, PAGE, &c, "<<>>", RESOURCES, FONT],
        vec!["<</Type/Catalog/Pages 2 0 R/AcroForm 8 0 R>>", PAGES, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots 9 0 R>>", &c, "<<>>", RESOURCES, FONT, "<</Fields 10 0 R/SigFlags 1>>", "[]", "[]"],
    ] {
        let base = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R/Info 5 0 R");
        let once = sign(&base);
        let twice = sign(&once);
        let thrice = sign(&twice);
        let g = fields(&thrice).unwrap();
        assert_eq!(g.fields.len(), 3);
        assert_eq!(after(&thrice, end(&g.fields[0])), After::Signatures);
        assert_eq!(after(&thrice, end(&g.fields[1])), After::Signatures);
        // The information dictionary changed too: something else added.
        let x = update(&thrice, &[(5, "<</Title(otro)>>")]);
        assert_eq!(after(&x, end(&g.fields[0])), After::Other);
    }
}

#[test]
fn a_form_that_the_page_also_draws_is_not_signed_again() {
    let c = content("", PAY);
    let objs = ["<</Type/Catalog/Pages 2 0 R/AcroForm 6 0 R>>", PAGES, PAGE, &c, "<<>>", RESOURCES, FONT];
    let base = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R");
    let once = sign(&base);
    assert!(matches!(prepare(&once, &new()), Err(Error::Unsupported(_))));
}

#[test]
fn what_is_not_drawn_here_is_told_before_signing() {
    assert!(unseen(&base()).is_empty());
    // Our own invisible signature is not something to tell.
    assert!(unseen(&sign(&base())).is_empty());
    let c = content("", PAY);
    let stamp = "<</Type/Annot/Subtype/Stamp/Rect[300 600 500 650]/AP<</N 9 0 R>>>>";
    let objs = ["<</Type/Catalog/Pages 2 0 R/OpenAction<</S/JavaScript/JS(app.alert(1))>>/OCProperties<</OCGs[]/D<<>>>>/AcroForm<</Fields[]/XFA 10 0 R>>>>", PAGES, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>", &c, "<<>>", RESOURCES, FONT, stamp, "<</Type/XObject/Subtype/Form/BBox[0 0 200 50]/Length 0>>\nstream\n\nendstream", "<</Length 0>>\nstream\n\nendstream"];
    let b = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R");
    assert_eq!(unseen(&b), [Unseen::Annotations, Unseen::Layers, Unseen::Xfa, Unseen::Actions]);
    assert!(unseen(b"%PDF-1.7 junk").is_empty());
}

/// Whatever is beyond what is read here, or said in a way that others may read as a page, is told.
#[test]
fn what_padding_hides_is_told_before_signing() {
    let c = content("", PAY);
    let (stamp, form) = ("<</Type/Annot/Subtype/Stamp/Rect[300 600 500 650]/AP<</N 9 0 R>>>>", "<</Type/XObject/Subtype/Form/BBox[0 0 1 1]/Length 0>>stream\n\nendstream");
    let other = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>";
    let made = |pages: &str, page: &str, more: &str| assemble(&[CATALOG, pages, page, &c, "<<>>", RESOURCES, FONT, stamp, form, more].map(|o| o.as_bytes().to_vec()), "/Root 1 0 R");
    let annots = |a: &str| format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[{a}]>>");
    let kids = |k: &str| format!("<</Type/Pages/MediaBox[0 0 600 800]/Count 1/Kids[{k}]>>");
    let null = |n: usize| "null ".repeat(n);
    // Before and after the padding.
    for k in [format!("10 0 R 3 0 R {}", null(20_000)), format!("3 0 R {} 10 0 R", null(20_000)), format!("{} 3 0 R", null(200_001))] {
        let b = made(&kids(&k), PAGE, other);
        assert!(unseen(&b).contains(&Unseen::NotRead), "{}", &k[..20]);
    }
    assert!(unseen(&made(PAGES, &annots(&format!("{} 8 0 R", null(200_000))), "null")).contains(&Unseen::NotRead));
    // A page that also has children, and one that was looked at before as an annotation of another.
    let both = annots("8 0 R").replace("/Annots", "/Kids[]/Annots");
    assert_eq!(unseen(&made(PAGES, &both, "null")), [Unseen::Annotations]);
    assert_eq!(unseen(&made(&kids("3 0 R 10 0 R"), &annots("10 0 R").replace("/Annots", "/Rect[0 0 0 0]/Annots"), &other.replace("/Annots", "/Rect[0 0 0 0]/Annots"))), [Unseen::Annotations]);
    // Those that are read keep their order.
    let d = crate::Document::open(made(&kids(&format!("3 0 R 10 0 R {}", null(20_000))), PAGE, &other.replace("600 800", "300 400")), None).unwrap();
    assert_eq!((d.page_count(), d.page_size(0), d.page_size(1), d.pages_cut), (2, Some((600., 800.)), Some((300., 400.)), true));
}

#[test]
fn an_object_with_two_roles_gets_no_exemption() {
    let c = content("", PAY);
    let mut bad = vec![];
    let mut check = |what: &'static str, a: After| {
        if !is_changed(a.clone()) {
            bad.push((what, a));
        }
    };
    let courier = "<</Type/Font/Subtype/Type1/BaseFont/Courier>>";
    // The resources say they are a signature, and their font is the information dictionary.
    check("signature resources", tampered(&[CATALOG, PAGES, PAGE, &c, "<<>>", "<</Type/Sig/Font<</F1 7 0 R>>>>", FONT], "/Root 1 0 R/Info 7 0 R", &|_, _| vec![(7, courier.into())]));
    check("signature reference", tampered(&[CATALOG, PAGES, PAGE, &c, "<<>>", "<</Type/Sig/Font 8 0 R>>", FONT, "<</Type/Sig/Reference 7 0 R>>"], "/Root 1 0 R/Info 7 0 R", &|_, _| vec![(7, courier.into())]));
    // An unsigned signature field that is also the list of images of the page.
    let field = "<</FT/Sig/T(a)/Rect[0 0 0 0]>>";
    check("field as images", tampered(&["<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[8 0 R]>>>>", PAGES, PAGE, &c, "<<>>", "<</Font<</F1 7 0 R>>/XObject 8 0 R>>", FONT, field], "/Root 1 0 R", &|_, s| {
        vec![
            (8, format!("<</FT/Sig/T(a)/Rect[0 0 0 0]/V {s} 0 R/AP {} 0 R>>", s + 1)),
            (s, "<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]>>".into()),
            (s + 1, content("/Type/XObject/Subtype/Form/BBox[0 0 240 30]", "(Pago: 900 EUR)")),
        ]
    }));
    // The tab order of a page that is also its list of colour spaces.
    let page = "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Tabs/DeviceGray>>";
    check("tabs as colour", tampered(&[CATALOG, PAGES, page, &c, "<<>>", "<</Font<</F1 7 0 R>>/ColorSpace 3 0 R>>", FONT], "/Root 1 0 R", &|b, _| vec![(3, page_with(b, &[], true).replace("DeviceGray", "DeviceRGB"))]));
    // The action run on opening is also the security store, or the information.
    let js = "<</S/JavaScript/JS(app.alert\\(1\\))>>";
    check("action as store", tampered(&["<</Type/Catalog/Pages 2 0 R/OpenAction 8 0 R/DSS 8 0 R>>", PAGES, PAGE, &c, "<<>>", RESOURCES, FONT, "<<>>"], "/Root 1 0 R", &|_, _| vec![(8, js.into())]));
    check("names as information", tampered(&["<</Type/Catalog/Pages 2 0 R/Names 8 0 R>>", PAGES, PAGE, &c, "<<>>", RESOURCES, FONT, "<<>>"], "/Root 1 0 R/Info 8 0 R", &|_, _| vec![(8, format!("<</JavaScript<</Names[(a){js}]>>>>"))]));
    // Widgets that are not seen on the screen but are printed, or that run something.
    let sig = "<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]>>";
    for (what, more) in [("printed", "/Rect[60 690 300 720]/F 36"), ("toggled", "/Rect[60 690 300 720]/F 288"), ("not viewed", "/Rect[60 690 300 720]/F 32"), ("with actions", "/Rect[0 0 0 0]/F 132/AA<</PO<</S/JavaScript/JS(1)>>>>")] {
        check(what, tampered(&[CATALOG, PAGES, PAGE, &c, "<<>>", RESOURCES, FONT], "/Root 1 0 R", &|b, s| {
            vec![(3, page_with(b, &[s.to_string()], true)), (s, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x){more}/V {} 0 R>>", s + 1)), (s + 1, sig.into())]
        }));
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn certified_documents_and_security_stores_are_not_changes() {
    // A certifying signature refers to the catalog: another signature is still one more.
    let c = content("", PAY);
    let certified = "<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]/Reference[<</Type/SigRef/TransformMethod/DocMDP/Data 1 0 R>>]>>";
    let widget = "<</Type/Annot/Subtype/Widget/FT/Sig/T(c)/Rect[0 0 0 0]/F 132/P 3 0 R/V 9 0 R>>";
    let objs = ["<</Type/Catalog/Pages 2 0 R/Perms<</DocMDP 9 0 R>>/AcroForm<</Fields[8 0 R]/SigFlags 3>>>>", PAGES, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>", &c, "<<>>", RESOURCES, FONT, widget, certified];
    let base = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R");
    let b = sign(&base);
    assert_eq!(after(&b, base.len()), After::Signatures);
    // The certificates and revocation lists other programs add: nothing shown, but added.
    let cat = File::open(b.clone(), None).unwrap().catalog();
    let mut cat = cat.clone();
    let size = File::open(b.clone(), None).unwrap().trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
    cat.insert(b"DSS", Obj::Ref(size, 0));
    let mut v = vec![];
    write(&Obj::Dict(cat), &mut v).unwrap();
    let x = update(&b, &[(1, std::str::from_utf8(&v).unwrap()), (size, "<</Certs[]>>")]);
    assert_eq!(after(&x, b.len()), After::Other);
    // An empty field that was there gets its signature.
    let objs = ["<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[8 0 R]/SigFlags 1>>>>", PAGES, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>", &c, "<<>>", RESOURCES, FONT, "<</Type/Annot/Subtype/Widget/FT/Sig/T(c)/Rect[60 600 300 700]/P 3 0 R>>"];
    let sig = |s: u32| vec![(8, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(c)/Rect[60 600 300 700]/P 3 0 R/V {s} 0 R>>")), (s, "<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]>>".to_string())];
    assert_eq!(tampered(&objs, "/Root 1 0 R", &|_, s| sig(s)), After::Signatures);
}

/// An update written by hand: objects with the generation of their header and that of the
/// cross-reference, more entries for it, and the trailer (given the size and the offset of the
/// cross-reference before).
fn by_hand(b: &[u8], objs: &[(u32, u32, u32, String)], more: &str, trailer: &dyn Fn(u32, usize) -> String) -> Vec<u8> {
    let f = File::open(b.to_vec(), None).unwrap();
    let size = f.trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
    let size = objs.iter().map(|o| o.0 + 1).max().unwrap_or(0).max(size);
    let mut out = b.to_vec();
    let mut rows = String::new();
    for (n, g, x, s) in objs {
        rows.push_str(&format!("{n} 1\n{:010} {x:05} n \n", out.len()));
        out.extend_from_slice(format!("{n} {g} obj\n{s}\nendobj\n").as_bytes());
    }
    let x = out.len();
    out.extend_from_slice(format!("xref\n{rows}{more}trailer\n{}\nstartxref\n{x}\n%%EOF\n", trailer(size, f.chain[0])).as_bytes());
    out
}
fn plain_trailer(size: u32, prev: usize) -> String {
    format!("<</Size {size}/Root 1 0 R/Info 5 0 R/Prev {prev}>>")
}
/// The objects of an innocent document, and it signed.
fn innocent() -> Vec<u8> {
    let c = content("", PAY);
    let objs = [CATALOG, PAGES, PAGE, &c, "<<>>", RESOURCES, FONT];
    sign(&assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R/Info 5 0 R"))
}
/// Object `n` as it is now.
fn now(b: &[u8], n: u32) -> String {
    let mut v = vec![];
    write(&File::open(b.to_vec(), None).unwrap().get(n).unwrap(), &mut v).unwrap();
    String::from_utf8(v).unwrap()
}

#[test]
fn numbers_are_compared_as_they_are() {
    // A glyph drawn by the font with its matrix made so small that it is not seen.
    let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595.275590551181 842]/Contents 4 0 R/Resources<</Font<</F1<</Type/Font/Subtype/Type3/FontMatrix[0.0001 0 0 0.0001 0 0]>>>>>>>>";
    let c = content("", PAY);
    let objs = [CATALOG, PAGES, page, &c, "<<>>", RESOURCES, FONT];
    let with = |from: &'static str, to: &'static str| tampered(&objs, "/Root 1 0 R", &move |b, _| {
        let p = now(b, 3);
        assert!(p.contains(from), "{p}");
        vec![(3, p.replacen(from, to, 1))]
    });
    assert!(is_changed(with("0.0001", "0.00000001")));
    assert!(is_changed(with("0.0001", "0.00010000001")));
    // The same number written otherwise, and the ten digits some writers keep of a page box.
    assert_eq!(with("842", "842.0"), After::Other);
    assert_eq!(with("595.275590551181", "595.2755906"), After::Other);
    assert!(is_changed(with("595.275590551181", "595.27559")));
}

#[test]
fn repeated_keys_are_changes() {
    let b = innocent();
    let widget = |more: &str| format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x){more}/V 51 0 R>>");
    let sig = "<</Type/Sig/Filter/Adobe.PPKLite/Contents<00>/ByteRange[0 0 0 0]>>".to_string();
    let page = page_with(&b, &["50".into()], true);
    let try_it = |page: &str, w: String, sig: &str, trailer: &dyn Fn(u32, usize) -> String| after(&by_hand(&b, &[(3, 0, 0, page.into()), (50, 0, 0, w), (51, 0, 0, sig.into())], "", trailer), b.len());
    let fine = widget("/Rect[0 0 0 0]/F 132");
    assert_eq!(try_it(&page, fine.clone(), &sig, &plain_trailer), After::Signatures);
    let twice = page.replacen("/Type", "/Annots[]/Type", 1);
    assert!(is_changed(try_it(&twice, fine.clone(), &sig, &plain_trailer)));
    for w in ["/Rect[60 690 300 720]/Rect[0 0 0 0]/F 132", "/Rect[60 690 300 720]/F 4/F 2", "/Rect[0 0 0 0]/F 132/MK<</R 0/R 90>>", "/Rect[0 0 0 0]/F 132/#52ect[0 0 9 9]"] {
        assert!(is_changed(try_it(&page, widget(w), &sig, &plain_trailer)), "{w}");
    }
    assert!(is_changed(try_it(&page, fine.clone(), &sig.replace("<</Type", "<</M(a)/M(b)/Type"), &plain_trailer)));
    // With more keys than are searched one by one.
    let many: String = (0..40).map(|i| format!("/K{i} {i}")).collect();
    assert_eq!(try_it(&page, fine.clone(), &sig.replace(">>", &format!("{many}>>")), &plain_trailer), After::Signatures);
    assert!(is_changed(try_it(&page, fine.clone(), &sig.replace(">>", &format!("{many}/K7 8>>")), &plain_trailer)));
    // Two catalogs in the trailer, also among many keys.
    for more in ["", &many] {
        assert!(is_changed(try_it(&page, fine.clone(), &sig, &|s, p| plain_trailer(s, p).replacen("<<", &format!("<<{more}/Root 50 0 R"), 1))));
    }
    // The trailer that was signed had another catalog, for others.
    let c = content("", PAY);
    let objs = [CATALOG, PAGES, PAGE, &c, "<<>>", RESOURCES, FONT];
    let two = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 5 0 R/Info 5 0 R/Root 1 0 R");
    assert!(is_changed(after(&update(&two, &[(5, "<</Title(a)>>")]), two.len())));
    // A page that already had a key twice: this reader and others saw different things.
    let c = content("", PAY);
    let two = "<</Type/Page/Parent 2 0 R/Contents 5 0 R/Contents 4 0 R/Resources 6 0 R>>";
    let a = tampered(&[CATALOG, PAGES, two, &c, "<<>>", RESOURCES, FONT], "/Root 1 0 R", &|b, _| vec![(3, page_with(b, &[], true))]);
    assert!(is_changed(a.clone()), "{a:?}");
}

#[test]
fn a_widget_without_area_draws_nothing_either() {
    let b = innocent();
    let page = page_with(&b, &["50".into()], true);
    let empty = "<</Type/XObject/Subtype/Form/BBox[0 0 0 0]/Length 0>>\nstream\n\nendstream";
    let full = content("/Type/XObject/Subtype/Form/BBox[0 0 400 60]", "(Pago: 900 EUR)");
    let resources = empty.replace("/BBox", "/Resources 6 0 R/BBox");
    let external = empty.replace("/BBox", "/F(a.txt)/BBox");
    let go = |rect: &str, f: u32, ap: &str, n: &str| {
        let w = format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x)/Rect[{rect}]/F {f}/V 51 0 R{ap}>>");
        after(&update(&b, &[(3, &page), (50, &w), (51, "<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]>>"), (52, n)]), b.len())
    };
    assert_eq!(go("60 690 60 690", 132, "/AP<</N 52 0 R>>", empty), After::Signatures);
    // Nothing points at the last object.
    assert_eq!(go("60 690 60 690", 132, "", "<<>>"), After::Other);
    assert_eq!(go("60 690 90 720", 2, "/AP<</N 52 0 R>>", &full), After::Signatures);
    for (rect, f, ap, n) in [
        ("60 690 60 690", 132, "/AP<</N 52 0 R>>", full.as_str()),
        ("60 690 60 690", 132, "/AP<</N 52 0 R>>", &resources),
        ("60 690 60 690", 132, "/AP<</N 52 0 R>>", &external),
        ("60 690 60 690", 132, "/AP<</N<</On 52 0 R>>>>/AS/On", empty),
        ("60 690 60 690", 132, "/AP<</N 52 0 R/D 4 0 R>>", empty),
        ("60 690 60.0000001 690.0000001", 132, "/AP<</N 52 0 R>>", empty),
        // Not viewed: some readers do.
        ("60 690 90 720", 32, "/AP<</N 52 0 R>>", empty),
    ] {
        assert!(is_changed(go(rect, f, ap, n)), "{rect} {f} {ap} {n}");
    }
    // A border is drawn around it by some.
    for more in ["/BS<</W 200>>/MK<</BC[1 0 0]>>", "/MK<</CA(900)>>", "/C[1 0 0]"] {
        assert!(is_changed(go("100 400 500 400", 132, more, "<<>>")), "{more}");
    }
    // The same for a field that was there.
    let c = content("", PAY);
    let objs = ["<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[8 0 R]/SigFlags 1>>>>", PAGES, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>", &c, "<<>>", RESOURCES, FONT, "<</Type/Annot/Subtype/Widget/FT/Sig/T(c)/Rect[60 690 60 690]/P 3 0 R>>"];
    for (n, ok) in [(empty, true), (full.as_str(), false)] {
        let a = tampered(&objs, "/Root 1 0 R", &|_, s| vec![(8, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(c)/Rect[60 690 60 690]/P 3 0 R/V {s} 0 R/AP<</N {} 0 R>>>>", s + 1)), (s, "<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]>>".into()), (s + 1, n.into())]);
        assert_eq!(a == After::Signatures, ok, "{a:?}");
        assert_eq!(is_changed(a), !ok);
    }
}

#[test]
fn another_generation_is_another_object() {
    let b = innocent();
    let same = "<<>>".to_string();
    let go = |n: u32, g: u32, x: u32| after(&by_hand(&b, &[(n, g, x, same.clone())], "", &plain_trailer), b.len());
    assert_eq!(go(5, 0, 0), After::Other);
    assert_eq!(go(50, 0, 0), After::Other);
    for (n, g, x) in [(5, 1, 0), (5, 0, 1), (5, 1, 1), (50, 1, 1), (50, 0, 1), (50, 1, 0)] {
        assert!(is_changed(go(n, g, x)), "{n} {g} {x}");
    }
}

#[test]
fn updates_with_two_readings_are_changes() {
    let b = innocent();
    let info = [(5, 0, 0, "<</Title(a)>>".to_string())];
    let go = |more: &str, t: &dyn Fn(u32, usize) -> String| after(&by_hand(&b, &info, more, t), b.len());
    assert_eq!(go("", &plain_trailer), After::Other);
    // Two cross-references in one update, even when they say the same.
    let old = File::open(b.clone(), None).unwrap().chain[0];
    assert!(is_changed(go("", &|s, p| plain_trailer(s, p).replace(">>", &format!("/XRefStm {old}>>")))));
    // The same number twice in a section.
    let at = b.len();
    assert!(is_changed(go(&format!("5 1\n{at:010} 00000 n \n"), &plain_trailer)));
    assert!(is_changed(go("5 1\n0000000000 00000 f \n", &plain_trailer)));
    assert!(is_changed(go("6 0\n", &plain_trailer)));
    // Fewer objects than there were, or an object out of the size.
    assert!(is_changed(go("", &|s, p| plain_trailer(s - 1, p))));
    assert!(is_changed(after(&by_hand(&b, &[(50, 0, 0, "<<>>".into())], "", &|_, p| plain_trailer(50, p)), b.len())));
    // Another catalog, or another table before.
    assert!(is_changed(go("", &|s, p| plain_trailer(s, p).replace("/Root 1 0", "/Root 1 1"))));
    assert!(is_changed(go("", &|s, p| plain_trailer(s, p - 1))));
    // An object no cross-reference points at, or one that is not there.
    let mut x = b.clone();
    x.extend_from_slice(content("", "(Pago: 900 EUR)").replacen("<<", "4 0 obj\n<<", 1).as_bytes());
    x.extend_from_slice(b"\nendobj\n");
    let f = File::open(b.clone(), None).unwrap();
    let hidden = |x: &[u8]| {
        let mut x = x.to_vec();
        let at = x.len();
        x.extend_from_slice(b"5 0 obj\n<<>>\nendobj\n");
        let t = x.len();
        let size = f.trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
        x.extend_from_slice(format!("xref\n5 1\n{at:010} 00000 n \ntrailer\n{}\nstartxref\n{t}\n%%EOF\n", plain_trailer(size, f.chain[0])).as_bytes());
        after(&x, b.len())
    };
    assert_eq!(hidden(&b), After::Other);
    assert!(is_changed(hidden(&x)));
    assert!(is_changed(hidden(&[&b[..], b"% 4 0 obj\n"].concat())));
    assert_eq!(hidden(&[&b[..], b"% a comment\n"].concat()), After::Other);
    assert!(is_changed(go(&format!("60 1\n{:010} 00000 n \n", at + 1), &|_, p| plain_trailer(61, p))));
}

#[test]
fn an_object_that_cannot_be_read_is_a_change() {
    let b = innocent();
    for s in ["<</Title(a)", "<</Title>>", "<</Title(a)/N 1-2>>", "<</Title<4x>>>", "<</Length 90>>\nstream\n\nendstream", "", "[1 2"] {
        assert!(is_changed(after(&update(&b, &[(5, s)]), b.len())), "{s}");
        assert!(is_changed(after(&update(&b, &[(50, s)]), b.len())), "new {s}");
    }
    // One of the signed revision that is lost here, but perhaps not in other readers.
    let c = content("", PAY);
    let page = "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Metadata 8 0 R>>";
    let a = tampered(&[CATALOG, PAGES, page, &c, "<<>>", RESOURCES, FONT, "endobj"], "/Root 1 0 R/Info 5 0 R", &|_, _| vec![(5, "<</Title(a)>>".into())]);
    assert!(is_changed(a), "unreadable");
}

#[test]
fn the_objects_the_file_is_read_with_do_not_change() {
    // The information of the document is what an object stream is decompressed with, and the
    // metadata is the object stream the font is in.
    let font = format!("7 0 {FONT}");
    for stream in [format!("<</Type/ObjStm/N 1/First 4/DecodeParms 5 0 R/Length {}>>\nstream\n{font}\nendstream", font.len()), format!("<</Type/Metadata/N 1/First 4/Length {}>>\nstream\n{font}\nendstream", font.len())] {
        let c = content("", PAY);
        let objs = ["<</Type/Catalog/Pages 2 0 R/Metadata 8 0 R>>", PAGES, PAGE, &c, "<<>>", RESOURCES];
        let mut b = b"%PDF-1.7\n".to_vec();
        let mut rows: Vec<[u8; 6]> = vec![[0; 6]];
        let put = |b: &mut Vec<u8>, rows: &mut Vec<[u8; 6]>, n: usize, o: &str| {
            rows.resize(rows.len().max(n + 1), [0; 6]);
            let [a, x, y, z] = (b.len() as u32).to_be_bytes();
            rows[n] = [1, a, x, y, z, 0];
            b.extend_from_slice(format!("{n} 0 obj\n{o}\nendobj\n").as_bytes());
        };
        for (i, o) in objs.iter().enumerate() {
            put(&mut b, &mut rows, i + 1, o);
        }
        put(&mut b, &mut rows, 8, &stream);
        rows[7] = [2, 0, 0, 0, 8, 0];
        let x = b.len();
        let [a0, a1, a2, a3] = (x as u32).to_be_bytes();
        rows.push([1, a0, a1, a2, a3, 0]);
        b.extend_from_slice(format!("9 0 obj\n<</Type/XRef/Size 10/W[1 4 1]/Root 1 0 R/Info 5 0 R/Length {}>>\nstream\n", rows.len() * 6).as_bytes());
        b.extend_from_slice(&rows.concat());
        b.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{x}\n%%EOF\n").as_bytes());
        let b = sign(&b);
        assert!(File::open(b.clone(), None).unwrap().get(7).is_some());
        let go = |n: u32, o: &str| after(&by_hand(&b, &[(n, 0, 0, o.into())], "", &plain_trailer), b.len());
        assert!(is_changed(go(5, "<</Predictor 12>>")) == stream.contains("Decode"));
        let courier = "7 0 <</Type/Font/Subtype/Type1/BaseFont/Courier>>";
        assert!(is_changed(go(8, &format!("<</Type/Metadata/N 1/First 4/Length {}>>\nstream\n{courier}\nendstream", courier.len()))));
        // Signing it again is still one more signature.
        assert_eq!(after(&sign(&b), b.len()), After::Signatures);
    }
}

#[test]
fn the_structure_is_part_of_what_was_signed() {
    let b = sign(&suite_pdf(false, true));
    let f = File::open(b.clone(), None).unwrap();
    let Some(Obj::Ref(n, _)) = f.catalog().get(b"StructTreeRoot").cloned() else { panic!() };
    let size = f.trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
    let mut d = f.get(n).unwrap().as_dict().unwrap().clone();
    let next = d.get(b"ParentTreeNextKey").and_then(Obj::as_i64).unwrap();
    d.insert(b"ParentTreeNextKey", Obj::Int(next + 1));
    let mut v = vec![];
    write(&Obj::Dict(d), &mut v).unwrap();
    let Some(Obj::Ref(root, _)) = f.trailer.get(b"Root") else { panic!() };
    let info = match f.trailer.get(b"Info") {
        Some(Obj::Ref(i, _)) => format!("/Info {i} 0 R"),
        _ => String::new(),
    };
    let x = by_hand(&b, &[(n, 0, 0, String::from_utf8(v).unwrap())], "", &|s, p| format!("<</Size {}/Root {root} 0 R{info}/Prev {p}>>", s.max(size)));
    assert!(is_changed(after(&x, b.len())));
    // The second widget leaves the structure and the page order alone.
    let t = sign(&b);
    let g = File::open(t, None).unwrap();
    assert_eq!(g.get(n), f.get(n));
}

#[test]
fn a_signature_may_forbid_whatever_comes_later() {
    let c = content("", PAY);
    let widget = "<</Type/Annot/Subtype/Widget/FT/Sig/T(c)/Rect[0 0 0 0]/F 132/P 3 0 R/V 9 0 R>>";
    let go = |more: &str, lock: &str| {
        let sig = format!("<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]{more}>>");
        let w = widget.replace("/T(c)", &format!("/T(c){lock}"));
        let objs = ["<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[8 0 R]/SigFlags 3>>>>", PAGES, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[8 0 R]>>", &c, "<<>>", RESOURCES, FONT, &w, &sig];
        let b = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R");
        let locks = fields(&b).unwrap().fields[0].locks;
        assert_eq!(prepare(&b, &new()).is_err(), locks);
        locks
    };
    let reference = |method: &str, p: &str| format!("/Reference[<</Type/SigRef/TransformMethod/{method}/TransformParams<</Type/TransformParams{p}/V/1.2>>>>]");
    for (m, p, locks) in [("DocMDP", "/P 1", true), ("DocMDP", "/P 2", false), ("DocMDP", "/P 3", false), ("DocMDP", "", false), ("DocMDP", "/P(1)", true), ("FieldMDP", "/P 1/Action/All", true), ("FieldMDP", "/Action/All", false), ("UR3", "/P 1", false)] {
        assert_eq!(go(&reference(m, p), ""), locks, "{m} {p}");
    }
    assert!(go("", "/Lock<</Type/SigFieldLock/Action/All/P 1>>"));
    assert!(!go("", "/Lock<</Type/SigFieldLock/Action/All>>"));
}

/// A document of these objects, its page and more, and what comes after it.
fn bomb(page: &str, form: &str, more: &[String]) -> Vec<u8> {
    let c = content("", PAY);
    let cat = format!("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[{form}]>>>>");
    let mut objs: Vec<Vec<u8>> = [&cat, PAGES, page, &c, "<<>>", RESOURCES, FONT].iter().map(|o| o.as_bytes().to_vec()).collect();
    objs.extend(more.iter().map(|o| o.as_bytes().to_vec()));
    assemble(&objs, "/Root 1 0 R/Info 5 0 R")
}

#[test]
fn small_files_do_not_take_long() {
    let page = |a: &str| format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots {a}>>");
    let time = |what: &str, b: Vec<u8>| {
        let t = testdir::CpuTimer::start();
        let _ = fields(&b);
        let _ = unseen(&b);
        if let Ok(p) = prepare(&b, &new()) {
            let once = p.finish(&[0x30]).unwrap();
            let x = update(&once, &[(5, "<</Title(a)>>")]);
            let r = Revisions::new(&x, None);
            for _ in 0..16 {
                let _ = r.after(once.len());
            }
            let _ = prepare(&once, &new());
        }
        let t = t.elapsed();
        assert!(t.as_secs_f32() < 5., "{what}: {t:?}, {} bytes", b.len());
    };
    // The same annotation many times, below a chain of large fields.
    let filler = "/T(a)/X[".to_string() + &"6 0 R ".repeat(1000) + "]";
    let chain: Vec<String> = (0..17).map(|i| format!("<<{filler}/Parent {} 0 R>>", 9 + i)).collect();
    time("annotations", bomb(&page(&format!("[{}]", "8 0 R ".repeat(80_000))), "8 0 R", &chain));
    // Many fields below them.
    let kids: Vec<String> = (0..4000).map(|_| "<</Parent 8 0 R>>".to_string()).collect();
    let list: String = (0..4000).map(|i| format!("{} 0 R ", 25 + i)).collect();
    time("fields", bomb(&page("[]"), &list, &[chain, kids].concat()));
    // One list for many pages, and for many fields.
    let list = format!("[{}]", "5 0 R ".repeat(60_000));
    let nodes: Vec<String> = (0..3000).map(|_| "<</FT/Sig/Kids 8 0 R/T(aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)>>".into()).collect();
    let refs: String = (0..3000).map(|i| format!("{} 0 R ", 9 + i)).collect();
    time("lists", bomb(&page("8 0 R"), &refs, &[vec![list.clone()], nodes].concat()));
    let pages: Vec<String> = (0..3000).map(|_| page("8 0 R")).collect();
    let b = bomb(&page("8 0 R"), "", &[vec![list], pages].concat());
    let b = String::from_utf8_lossy(&b).replace("/Kids[3 0 R]/Count 1", &format!("/Kids[3 0 R]/Count 1/Nope[{}]", &refs[..60])).into_bytes();
    let _ = after(&b, b.len() / 2);
    let more: Vec<String> = (0..3000).map(|_| page("8 0 R")).collect();
    let mut objs: Vec<Vec<u8>> = vec![CATALOG.into(), format!("<</Type/Pages/Kids[3 0 R {refs}]/Count 3001/MediaBox[0 0 612 792]>>").into(), page("8 0 R").into(), content("", PAY).into(), "<<>>".into(), RESOURCES.into(), FONT.into(), format!("[{}]", "5 0 R ".repeat(60_000)).into()];
    objs.extend(more.iter().map(|o| o.as_bytes().to_vec()));
    time("pages", assemble(&objs, "/Root 1 0 R/Info 5 0 R"));
}

#[test]
fn past_the_work_allowed_it_is_a_change() {
    let b = innocent();
    let x = update(&b, &[(5, "<</Title(a)>>")]);
    let r = Revisions { b: &x, password: None, file: OnceCell::new(), places: OnceCell::new(), agrees: OnceCell::new(), budget: Budget::new(50) };
    assert!(is_changed(r.after(b.len())));
    // And it is shared by all the signatures of the file.
    let r = Revisions::new(&x, None);
    assert_eq!(r.after(b.len()), After::Other);
    let once = MAX_COMPARISON - r.budget.left();
    assert_eq!(r.after(b.len()), After::Other);
    assert!(MAX_COMPARISON - r.budget.left() > once);
}

#[test]
fn a_large_document_with_all_its_signatures_is_within_the_work_allowed() {
    let links: Vec<String> = (0..6000).map(|i| format!("<</Type/Annot/Subtype/Link/Rect[0 0 {i} 10]/Border[0 0 0]/P 3 0 R/A<</S/URI/URI(http://example.org/{i})>>>>")).collect();
    let refs: String = (0..links.len()).map(|i| format!("{} 0 R ", 8 + i)).collect();
    let mut b = bomb(&format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources 6 0 R/Annots[{refs}]>>"), "", &links);
    let ends: Vec<usize> = (0..16)
        .map(|_| {
            b = sign(&b);
            b.len()
        })
        .collect();
    let r = Revisions::new(&b, None);
    let t = testdir::CpuTimer::start();
    assert!(ends[..15].iter().all(|e| r.after(*e) == After::Signatures));
    println!("16 signatures, {} bytes: {:?}, {} of the work left", b.len(), t.elapsed(), r.budget.left() as f64 / MAX_COMPARISON as f64);
    assert!(r.budget.left() > MAX_COMPARISON / 4 * 3);
}


#[test]
fn numbers_too_large_for_other_readers_are_changes() {
    let b = innocent();
    let page = page_with(&b, &["50".into()], true);
    let seen = content("/Type/XObject/Subtype/Form/BBox[0 0 400 60]", "(Pago: 900 EUR)");
    let go = |f: &str, more: &str| {
        let w = format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x)/Rect[60 690 460 750]/F {f}/V 51 0 R/AP<</N 52 0 R>>>>");
        after(&update(&b, &[(3, &page), (50, &w), (51, &format!("<</Type/Sig/Contents<00>/ByteRange[0 0 0 0]{more}>>")), (52, &seen)]), b.len())
    };
    assert_eq!(go("2", ""), After::Signatures);
    assert_eq!(go("2", "/X[2147483647 -2147483648]"), After::Signatures);
    for f in ["4294967298", "2147483650", "-4294967294", "1026", "-2", "2.0", "99999999999999999999999998"] {
        assert!(is_changed(go(f, "")), "{f}");
    }
    for more in ["/X 2147483648", "/X[[4294967298]]", "/X<</Y -2147483649>>", "/X[99999999999999999999]"] {
        assert!(is_changed(go("2", more)), "{more}");
    }
}

/// An innocent document with `more` between its objects and its cross-reference, signed.
fn with_decoy(more: &str) -> Vec<u8> {
    let c = content("", PAY);
    let objs = [CATALOG, PAGES, PAGE, &c, "<<>>", RESOURCES, FONT];
    let mut b = b"%PDF-1.7\n".to_vec();
    let mut rows = "0000000000 65535 f \n".to_string();
    for (i, o) in objs.iter().enumerate() {
        rows.push_str(&format!("{:010} 00000 n \n", b.len()));
        b.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    b.extend_from_slice(more.as_bytes());
    let x = b.len();
    b.extend_from_slice(format!("xref\n0 8\n{rows}trailer\n<</Size 8/Root 1 0 R/Info 5 0 R>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    sign(&b)
}

#[test]
fn objects_that_nothing_lists_are_not_what_was_signed() {
    let fake = content("", "(Pago: 900 EUR)");
    let other = |b: &[u8]| {
        let mut all = vec![after(&[b, b"\n"].concat(), b.len()), after(&[b, &[b' '; 5000][..]].concat(), b.len()), after(&update(b, &[(5, "<</Title(a)>>")]), b.len())];
        if let Ok(p) = prepare(b, &new()) {
            all.push(after(&p.bytes, b.len()));
        }
        all
    };
    // Without anything hidden: some white space is nothing, and much is not.
    let b = with_decoy("% nothing\n");
    assert_eq!(after(&[&b[..], &[b' '; 32]].concat(), b.len()), After::Nothing);
    assert!(is_changed(after(&[&b[..], &[b' '; 33]].concat(), b.len())));
    assert_eq!(other(&b)[2..], [After::Other, After::Signatures]);
    assert!(unseen(&b).is_empty());
    for more in [
        format!("4 0 obj\n{fake}\nendobj\n"),
        format!("4 1 obj\n{fake}\nendobj\n"),
        format!("4\0 0\x0c obj{fake}\nendobj\n"),
        format!("4 % a\n0 obj\n{fake}\nendobj\n"),
        format!("4 0 % a\nobj\n{fake}\nendobj\n"),
        format!("4 0obj\n{fake}\nendobj\n"),
        format!("+4 +0 obj\n{fake}\nendobj\n"),
        format!("endobj4 0 obj\n{fake}\nendobj\n"),
        format!("4{}0 obj\n{fake}\nendobj\n", " ".repeat(400)),
        format!("70 0 obj\n{fake}\nendobj\n"),
        "70 0 obj\n<</Type/ObjStm/N 1/First 4/Length 6>>\nstream\n4 0 <<>>\nendstream\nendobj\n".into(),
        "trailer\n<</Root 70 0 R>>\n".into(),
        "trailer % a\n<</Size 8/Root 5 0 R/Root 1 0 R>>\n".into(),
    ] {
        let b = with_decoy(&more);
        // The signature is of the whole file, whatever is in it.
        assert_eq!(after(&b, b.len()), After::Nothing);
        assert!(other(&b).into_iter().all(is_changed), "{more}");
        assert_eq!(unseen(&b), [Unseen::Leftovers], "{more}");
        assert!(prepare(&b, &new()).is_err(), "{more}");
    }
    // The words in the text are nothing.
    for more in ["% an object, 3 objects and one obj5\n", "% a trailer\n"] {
        assert_eq!(other(&with_decoy(more))[2..], [After::Other, After::Signatures], "{more}");
    }
}

#[test]
fn updates_before_the_signature_are_what_it_signs() {
    // Objects replaced before signing: the last one is the one there is.
    let c = content("", "(Pago: 90 EUR)");
    let objs = [CATALOG, PAGES, PAGE, &c, "<<>>", RESOURCES, FONT];
    let base = assemble(&objs.iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R/Info 5 0 R");
    let b = update(&base, &[(4, &content("", PAY)), (5, "<</Title(a)>>")]);
    let b = sign(&update(&b, &[(5, "<</Title(b)>>")]));
    assert_eq!(after(&[&b[..], b"\n"].concat(), b.len()), After::Nothing);
    assert_eq!(after(&update(&b, &[(5, "<</Title(c)>>")]), b.len()), After::Other);
    assert_eq!(after(&sign(&b), b.len()), After::Signatures);
    // Listed in the first section and taken out later: it comes back if they are lost.
    let f = File::open(base.clone(), None).unwrap();
    let mut x = base.clone();
    let at = x.len();
    x.extend_from_slice(format!("xref\n7 1\n0000000000 00001 f \ntrailer\n<</Size 8/Root 1 0 R/Prev {}>>\nstartxref\n{at}\n%%EOF\n", f.chain[0]).as_bytes());
    let b = sign(&x);
    assert!(is_changed(after(&[&b[..], b"\n"].concat(), b.len())));
}

/// An update with one object stream of these objects, and its cross-reference stream `me`.
fn packed(b: &[u8], stream: u32, me: u32, objs: &[(u32, &str)], xref: &str, w: [usize; 3]) -> Vec<u8> {
    let prev = File::open(b.to_vec(), None).map(|f| f.chain[0]).ok();
    let (mut index, mut data) = (String::new(), String::new());
    for (n, o) in objs {
        index.push_str(&format!("{n} {} ", data.len()));
        data.push_str(o);
        data.push(' ');
    }
    let mut out = b.to_vec();
    let mut rows: Vec<(u32, [u64; 3])> = objs.iter().enumerate().map(|(k, (n, _))| (*n, [2, stream as u64, k as u64])).collect();
    rows.push((stream, [1, out.len() as u64, 0]));
    out.extend_from_slice(format!("{stream} 0 obj\n<</Type/ObjStm/N {}/First {}/Length {}>>\nstream\n{index}{data}\nendstream\nendobj\n", objs.len(), index.len(), index.len() + data.len()).as_bytes());
    let x = out.len();
    rows.push((me, [1, x as u64, 0]));
    rows.sort_unstable();
    let numbers: String = rows.iter().map(|r| format!("{} 1 ", r.0)).collect();
    let data: Vec<u8> = rows.iter().flat_map(|r| (0..3).flat_map(|i| r.1[i].to_be_bytes()[8 - w[i]..].to_vec()).collect::<Vec<_>>()).collect();
    let prev = prev.map(|p| format!("/Prev {p}")).unwrap_or_default();
    out.extend_from_slice(format!("{me} 0 obj\n<</Type/XRef/Size {}/W[{} {} {}]/Index[{numbers}]/Root 1 0 R/Info 5 0 R{prev}{xref}/Length {}>>\nstream\n", me + 1, w[0], w[1], w[2], data.len()).as_bytes());
    out.extend_from_slice(&data);
    out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{x}\n%%EOF\n").as_bytes());
    out
}

#[test]
fn objects_in_streams_are_compared_too() {
    let direct = [CATALOG, PAGES, PAGE, &content("", PAY), "<<>>", RESOURCES, FONT].iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>();
    let base = assemble(&direct, "/Root 1 0 R/Info 5 0 R");
    let whole = |b: &[u8]| after(&[b, b"\n"].concat(), b.len());
    // Objects moved to a stream, and replaced by those of another: the last ones are taken.
    let one = packed(&base, 8, 9, &[(6, RESOURCES), (7, FONT)], "", [1, 4, 2]);
    let courier = "<</Type/Font/Subtype/Type1/BaseFont/Courier>>";
    let two = packed(&one, 10, 11, &[(7, courier)], "", [1, 4, 2]);
    for b in [&one, &two] {
        let b = sign(b);
        assert_eq!(whole(&b), After::Nothing);
        assert_eq!(after(&update(&b, &[(5, "<</Title(c)>>")]), b.len()), After::Other);
        assert_eq!(after(&sign(&b), b.len()), After::Signatures);
        assert!(unseen(&b).is_empty());
    }
    // This reader takes the same when it has to look for them.
    let mut lost = two.clone();
    lost.extend_from_slice(&[b' '; 5000]);
    let f = File::open(lost, None).unwrap();
    assert!(f.rebuilt);
    let font = f.get(7).unwrap();
    assert_eq!(font.as_dict().unwrap().get(b"BaseFont").and_then(Obj::as_name), Some(&b"Courier"[..]));
    // An object more in the stream than the cross-reference says, before and after signing.
    let i = one.windows(6).position(|w| w == b"/N 2/F").unwrap();
    let mut x = one.clone();
    x[i + 3] = b'1';
    assert_eq!(whole(&sign(&x)), After::Changed("without its cross-reference the file would be another".into()));
    // One of them said to be the content of the page.
    let head = b"stream\n6 0 7 ";
    let i = one.windows(head.len()).position(|w| w == head).unwrap() + head.len();
    let mut x = one.clone();
    x[i - 2] = b'4';
    assert!(is_changed(whole(&sign(&x))));
    // A cross-reference stream others would not read.
    let b = sign(&one);
    let size = File::open(b.clone(), None).unwrap().trailer.get(b"Size").and_then(Obj::as_i64).unwrap() as u32;
    let go = |xref: &str, w: [usize; 3]| after(&packed(&b, size, size + 1, &[(5, "<</Title(c)>>")], xref, w), b.len());
    assert_eq!(go("", [1, 4, 2]), After::Other);
    assert_eq!(go("", [1, 3, 1]), After::Other);
    for w in [[8, 4, 1], [4, 4, 2], [2, 4, 2], [1, 8, 2], [1, 4, 8]] {
        assert!(is_changed(go("", w)), "{w:?}");
    }
    for x in ["/Filter null", "/DecodeParms null", "/Filter[null]", "/DecodeParms[null]"] {
        assert!(is_changed(go(x, [1, 4, 2])), "{x}");
    }
}

#[test]
fn the_end_of_an_update_is_as_everybody_writes_it() {
    let b = innocent();
    let x = update(&b, &[(5, "<</Title(a)>>")]);
    let s = String::from_utf8_lossy(&x[b.len()..]).into_owned();
    let i = s.rfind("startxref").unwrap();
    let at = s[i..].split_whitespace().nth(1).unwrap().to_string();
    let go = |tail: &str| after(&[&b[..], s[..i].as_bytes(), tail.replace('@', &at).as_bytes()].concat(), b.len());
    for ok in ["startxref\n@\n%%EOF", "startxref\r\n@\r\n%%EOF\r\n", "startxref\r@\r%%EOF\r"] {
        assert_eq!(go(ok), After::Other, "{ok:?}");
    }
    for bad in [
        "startxref %a\n@\n%%EOF\n", "startxref\x0c\0@\n%%EOF\n", "startxref\n+@\n%%EOF\n", "startxref @\n%%EOF\n", "startxref\n\n@\n%%EOF\n", "startxref\n@ \n%%EOF\n", "startxref\n@\n\n%%EOF\n",
        "startxref\n@.0\n%%EOF\n", "startxref\n@\n%%EOF \n", "startxref\n@\n%%EOF\n\n", "startxref\n@\n%%EOF%\n", "startxref\n@\n", "startxref\n@\n%%EOF\n%%EOF\n", "startxref\n@\n% a\n%%EOF\n",
    ] {
        assert!(is_changed(go(bad)), "{bad:?}");
    }
    // Sizes and numbers other readers do not take.
    let size = |n: u32, size: u32| after(&by_hand(&b, &[(n, 0, 0, "<<>>".into())], "", &|_, p| plain_trailer(size, p)), b.len());
    assert_eq!(size(8_388_607, 8_388_608), After::Other);
    for (n, s) in [(5, 2_000_000_000), (5, 2_147_483_647), (5, 8_388_609), (99_999_999, 100_000_000), (8_388_608, 8_388_609)] {
        assert!(is_changed(size(n, s)), "{n} {s}");
    }
    assert!(is_changed(after(&by_hand(&b, &[(5, 0, 0, "<<>>".into())], "2147483648 1\n0000000000 00000 f \n", &plain_trailer), b.len())));
}

#[test]
fn a_larger_size_does_not_bring_objects_in() {
    // Object 7, the font, is out of the size of what is signed.
    let c = content("", PAY);
    let base = assemble(&[CATALOG, PAGES, PAGE, &c, "<<>>", RESOURCES, FONT].iter().map(|o| o.as_bytes().to_vec()).collect::<Vec<_>>(), "/Root 1 0 R/Info 5 0 R");
    let small = String::from_utf8_lossy(&base).replace("/Size 8", "/Size 7");
    let b: Vec<u8> = [&base[..15], &small.as_bytes()[small.len() - (base.len() - 15)..]].concat();
    assert!(b.windows(7).any(|w| w == b"/Size 7"));
    let info = [(5, 0, 0, "<</Title(a)>>".to_string())];
    let go = |size: u32| after(&by_hand(&b, &info, "", &|_, p| plain_trailer(size, p)), b.len());
    assert_eq!(go(7), After::Other);
    assert!(is_changed(go(8)));
}

/// A table with more objects than its `/Size` says: signing takes none of their numbers, and
/// what was signed so is good, also after signing once more.
#[test]
fn a_short_size_does_not_hide_objects() {
    for (stream, size) in [(false, 1), (false, 3), (true, 1), (true, 3)] {
        let b = crate::hostile::short_size(&base(), size, stream);
        let once = sign(&b);
        crate::write::check_kept(&b, &once, None).unwrap();
        let s = fields(&once).unwrap();
        assert!(s.fields[0].problem.is_none(), "{:?}", s.fields[0].problem);
        assert_eq!(after(&once, end(&s.fields[0])), After::Nothing);
        let twice = sign(&once);
        crate::write::check_kept(&once, &twice, None).unwrap();
        let s = fields(&twice).unwrap();
        assert_eq!(after(&twice, end(&s.fields[0])), After::Signatures);
        assert_eq!(after(&twice, end(&s.fields[1])), After::Nothing);
    }
}

fn drawing(w: f64, h: f64) -> Option<Drawing> {
    let picture = Picture { width: 2, height: 1, rgb: vec![255, 0, 0, 0, 0, 255], alpha: Some(vec![255, 128]) };
    Some(Drawing { content: format!("0 0 1 RG 0.5 0.5 {} {} re S q 10 0 0 10 1 1 cm /Im0 Do Q", w - 1., h - 1.), picture: Some(picture) })
}
fn boxed(b: &[u8], password: Option<&str>, page: usize, place: [f64; 4]) -> Result<Vec<u8>, Error> {
    super::prepare(b, password, &new(), Some(&Look { page, place, draw: &drawing }))?.finish(&[0x30, 3, 1, 2, 3])
}
const PLACE: [f64; 4] = [0.5, 0.75, 0.9, 0.85];

/// Two pages, the second one turned.
fn turned(degrees: i64) -> Vec<u8> {
    let objs = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        format!("<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2/MediaBox[0 0 600 800]/CropBox[100 100 500 700]/Rotate {degrees}>>").into_bytes(),
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R/Rotate 0>>".to_vec(),
        b"<</Length 8>>\nstream\n0 0 m S \nendstream".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R>>".to_vec(),
    ];
    assemble(&objs, "/Root 1 0 R")
}

#[test]
fn the_box_of_a_signature_is_where_it_was_drawn() {
    for (degrees, rect) in [(0, [300., 190., 460., 250.]), (90, [400., 400., 440., 640.]), (180, [140., 550., 300., 610.]), (270, [160., 160., 200., 400.])] {
        let b = boxed(&turned(degrees), None, 1, PLACE).unwrap();
        let f = File::open(b.clone(), None).unwrap();
        assert!(dict_of(&f, 3).unwrap().get(b"Annots").is_none());
        let page = dict_of(&f, 5).unwrap();
        let w = f.resolve(&page.get(b"Annots").unwrap().as_array().unwrap()[0]).as_dict().cloned().unwrap();
        let got: Vec<f64> = w.get(b"Rect").unwrap().as_array().unwrap().iter().filter_map(Obj::as_f64).collect();
        assert_eq!(got, rect, "{degrees}");
        // As every reader places it (12.5.5): the corner drawn first is at the bottom left of the
        // page as it is seen.
        let ap = f.resolve(w.get(b"AP").unwrap().as_dict().unwrap().get(b"N").unwrap()).as_stream().cloned().unwrap();
        let n = |k: &[u8]| ap.dict.get(k).unwrap().as_array().unwrap().iter().filter_map(Obj::as_f64).collect::<Vec<_>>();
        let (m, bbox) = (n(b"Matrix"), n(b"BBox"));
        let at = |x: f64, y: f64| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        let (o, z) = (at(0., 0.), at(bbox[2], bbox[3]));
        assert_eq!((o.0.min(z.0), o.1.min(z.1)), (0., 0.), "{degrees}");
        assert_eq!((o.0.max(z.0), o.1.max(z.1)), (rect[2] - rect[0], rect[3] - rect[1]), "{degrees}");
        let corner = (rect[0] + o.0, rect[1] + o.1);
        let want = match degrees { 90 => (rect[2], rect[1]), 180 => (rect[2], rect[3]), 270 => (rect[0], rect[3]), _ => (rect[0], rect[1]) };
        assert_eq!(corner, want, "{degrees}");
        assert_eq!(fields(&b).unwrap().fields.len(), 1);
    }
    // Out of the page, too small or on a page that is not there.
    for (page, place) in [(0, [0.5, 0.5, 1.2, 0.6]), (0, [0.5, 0.5, 0.501, 0.6]), (0, [0.6, 0.5, 0.5, 0.6]), (2, PLACE), (0, [f64::NAN, 0., 1., 1.])] {
        assert!(boxed(&base(), None, page, place).is_err(), "{place:?}");
    }
}

#[test]
fn a_box_over_a_signed_page_is_told() {
    let once = boxed(&base(), None, 0, PLACE).unwrap();
    let twice = boxed(&once, None, 0, [0.1, 0.75, 0.4, 0.85]).unwrap();
    let object = |b: &[u8], i: usize| fields(b).unwrap().fields[i].object.unwrap();
    let After::Boxes(v) = after(&twice, once.len()) else { panic!("{:?}", after(&twice, once.len())) };
    assert!(!v.is_empty() && v.iter().all(|n| *n == object(&twice, 1)));
    // An invisible one after it is one more signature.
    assert_eq!(after(&sign(&once), once.len()), After::Signatures);
    // Most of the page: it is another page over the one signed.
    assert!(matches!(boxed(&once, None, 0, [0., 0., 1., 0.5]), Err(Error::Unsupported(s)) if s == TOO_MUCH));
    assert!(boxed(&base(), None, 0, [0., 0., 1., 0.5]).is_ok());
    // Nor little by little: the first signature sees all of them.
    let mut b = once.clone();
    for y in [0., 0.05, 0.1, 0.15] {
        b = boxed(&b, None, 0, [0., y, 1., y + 0.05]).unwrap();
    }
    assert!(boxed(&b, None, 0, [0.5, 0.2, 0.9, 0.25]).is_ok());
    assert!(matches!(boxed(&b, None, 0, [0., 0.2, 1., 0.27]), Err(Error::Unsupported(s)) if s == TOO_MUCH));
    assert!(boxed(&boxed(&b, None, 0, [0., 0.2, 1., 0.24]).unwrap(), None, 0, [0., 0.5, 0.5, 0.512]).is_ok());
    // What is drawn over without a signature, or on another page than it says, is a change.
    let s = String::from_utf8_lossy(&twice[once.len()..]).into_owned();
    let widget = s.split("\nendobj\n").find(|o| o.contains("/Widget")).unwrap();
    let k: u32 = widget.trim_start().split(' ').next().unwrap().parse().unwrap();
    let body = widget.split_once(" obj\n").unwrap().1;
    let sig = object(&twice, 1);
    let others = |body: &str, sig: &str| {
        let f = File::open(twice.clone(), None).unwrap();
        let own = |n: u32| {
            let mut v = vec![];
            write(&Obj::Dict(dict_of(&f, n).unwrap()), &mut v).unwrap();
            String::from_utf8(v).unwrap()
        };
        let (page, cat) = (own(3), own(1));
        update(&once, &[(1, &cat), (3, &page), (k, body), (k + 1, sig), (k + 2, "<</Type/XObject/Subtype/Form/BBox[0 0 1 1]/Length 0>>\nstream\n\nendstream")])
    };
    let good = "<</Type/Sig/Contents<00>/ByteRange[0 1 2 3]>>";
    assert_eq!(after(&others(body, good), once.len()), After::Boxes(vec![sig, sig]));
    assert!(is_changed(after(&others(body, "<<>>"), once.len())));
    for (from, to) in [("/V ", "/W "), ("/P 3 0 R", "/P 2 0 R"), ("/P 3 0 R", ""), ("/FT /Sig", "/FT /Tx"), ("/Rect [", "/Rect [-900 -900 "), ("/F 132", "/F 132/AA<<>>")] {
        assert!(body.contains(from), "{from} in {body}");
        let x = others(&body.replace(from, to), good);
        assert!(is_changed(after(&x, once.len())), "{to}: {:?}", after(&x, once.len()));
    }
}

#[test]
fn a_field_left_to_be_signed_is_signed_with_a_box() {
    let form = |v: &str| format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(here)/Rect[100 100 300 150]/F 4/P 3 0 R{v}>>");
    let objs = ["<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R]/SigFlags 3>>>>".to_string(), "<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".into(), "<</Type/Page/Parent 2 0 R/Annots[4 0 R]>>".into(), form("")];
    let once = sign(&assemble(&objs.map(String::into_bytes), "/Root 1 0 R"));
    let n = File::open(once.clone(), None).unwrap().entries().keys().max().unwrap() + 1;
    let look = "<</Type/XObject/Subtype/Form/BBox[0 0 1 1]/Length 0>>\nstream\n\nendstream";
    let filled = |more: &str| update(&once, &[(4, &form(&format!("/V {n} 0 R/AP<</N {} 0 R>>{more}", n + 1))), (n, "<</Type/Sig/Contents<00>/ByteRange[0 1 2 3]>>"), (n + 1, look)]);
    assert_eq!(after(&filled(""), once.len()), After::Boxes(vec![n]));
    assert!(is_changed(after(&filled("/AA<<>>"), once.len())));
}

#[test]
fn encrypted_files_are_signed_without_a_word_in_the_clear() {
    use crate::hostile::{protected, WAYS};
    for way in WAYS {
        let b = protected(&base(), way, ["clave", "jefe"], -4);
        assert!(super::prepare(&b, None, &new(), None).is_err() && super::prepare(&b, Some("otra"), &new(), None).is_err());
        let pw = Some("clave");
        let once = boxed(&b, pw, 0, PLACE).unwrap_or_else(|e| panic!("{}: {e}", way.0));
        assert!(once.starts_with(&b), "{}", way.0);
        let twice = super::prepare(&once, pw, &new(), None).unwrap().finish(&[0x30, 3, 1, 2, 3]).unwrap();
        let s = super::fields(&twice, pw).unwrap();
        assert!(s.encrypted && s.fields.len() == 2);
        for f in &s.fields {
            assert!(f.problem.is_none(), "{:?}", f.problem);
            assert_eq!((f.reason.as_deref(), f.signer.as_deref()), (Some("Prueba ñ"), Some("Yo")), "{}", way.0);
            assert_eq!(f.time.as_deref(), Some(&b"D:20261222103000+01'00'"[..]));
            assert_eq!(&f.contents[..5], &[0x30, 3, 1, 2, 3]);
        }
        assert_eq!(super::after(&twice, pw, once.len()), After::Signatures, "{}", way.0);
        crate::write::check_signed(&b, &twice, pw).unwrap();
        // Neither the names, nor the date, nor what is drawn.
        for word in [&b"D:2026"[..], b"443A32303236", b"Signature1", b"5369676E6174757265", b" re S", b"0050007200750065"] {
            assert!(!twice.windows(word.len()).any(|w| w == word), "{}: {}", way.0, String::from_utf8_lossy(word));
        }
        // Nothing after it but with the same key, and whole.
        let f = File::open(once.clone(), pw).unwrap();
        let (prev, size) = (f.chain[0], f.trailer.get(b"Size").and_then(Obj::as_i64).unwrap());
        let mut enc = vec![];
        write(f.trailer.get(b"Encrypt").unwrap(), &mut enc).unwrap();
        let enc = String::from_utf8(enc).unwrap();
        let more = |id: &str| {
            let mut x = once.clone();
            let at = x.len();
            x.extend_from_slice(format!("{size} 0 obj\n<</A(12345)>>\nendobj\n").as_bytes());
            let t = x.len();
            x.extend_from_slice(format!("xref\n{size} 1\n{at:010} 00000 n \ntrailer\n<</Size {}/Root 1 0 R/Encrypt {enc}/ID[{id}]/Prev {prev}>>\nstartxref\n{t}\n%%EOF\n", size + 1).as_bytes());
            super::after(&x, pw, once.len())
        };
        let id = format!("<{0}><{0}>", "30313233343536373839616263646566");
        let aes = !way.0.contains("RC4");
        assert_eq!(is_changed(more(&id)), aes, "{}: {:?}", way.0, more(&id));
        assert!(is_changed(more("<00><00>")), "{}", way.0);
        // Its permissions: without the one to change the form, only its owner signs it.
        let b = protected(&base(), way, ["clave", "jefe"], -4 & !(1 << 3));
        assert!(matches!(super::prepare(&b, pw, &new(), None), Err(Error::Unsupported(s)) if s == FORBIDDEN));
        assert!(super::prepare(&b, Some("jefe"), &new(), None).is_ok(), "{}", way.0);
        // Also when no password is needed to open it.
        let b = protected(&base(), way, ["", "jefe"], -4 & !(1 << 3));
        assert!(super::prepare(&b, Some("otra"), &new(), None).is_err(), "{}", way.0);
        assert!(super::prepare(&b, Some("jefe"), &new(), None).is_ok(), "{}", way.0);
    }
}

#[test]
fn broken_encrypted_files_are_not_signed_nor_stop_anything() {
    use crate::hostile::{protected, WAYS};
    for way in WAYS {
        let b = protected(&base(), way, ["", "jefe"], -4);
        let s = boxed(&b, None, 0, PLACE).unwrap();
        for i in (b.len()..s.len()).step_by(37) {
            let mut x = s.clone();
            x[i] ^= 0x15;
            let _ = (fields(&x), after(&x, b.len()), boxed(&x, None, 0, PLACE));
            let _ = boxed(&s[..i], None, 0, PLACE);
        }
    }
}

/// The document `once`, which is signed, with one more update: widgets of new signatures, each with
/// its rectangle, the page it says and its flags, put where `lists` says (page, widgets).
fn covered(once: &[u8], widgets: &[(&str, u32, &str)], lists: &[(u32, &[usize])]) -> Vec<u8> {
    let f = File::open(once.to_vec(), None).unwrap();
    let first = f.entries().keys().max().unwrap() + 1;
    let own = |n: u32, change: &dyn Fn(&mut Dict)| {
        let mut d = dict_of(&f, n).unwrap();
        change(&mut d);
        let mut v = vec![];
        write(&Obj::Dict(d), &mut v).unwrap();
        (n, String::from_utf8(v).unwrap())
    };
    let more = |d: &mut Dict, k: &[u8], of: &[usize]| {
        let mut a = d.get(k).and_then(Obj::as_array).unwrap_or_default().to_vec();
        a.extend(of.iter().map(|i| Obj::Ref(first + 2 * *i as u32, 0)));
        d.insert(k, Obj::Array(a));
    };
    let all: Vec<usize> = (0..widgets.len()).collect();
    let mut objs = vec![own(1, &|d| {
        let Some(Obj::Dict(mut form)) = d.get(b"AcroForm").cloned() else { panic!() };
        more(&mut form, b"Fields", &all);
        d.insert(b"AcroForm", Obj::Dict(form));
    })];
    objs.extend(lists.iter().map(|(p, of)| own(*p, &|d| more(d, b"Annots", of))));
    let look = first + 2 * widgets.len() as u32;
    for (i, (rect, page, flags)) in widgets.iter().enumerate() {
        let n = first + 2 * i as u32;
        objs.push((n, format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(x{i})/V {} 0 R/P {page} 0 R/Rect[{rect}]{flags}/AP<</N {look} 0 R>>>>", n + 1)));
        objs.push((n + 1, "<</Type/Sig/Contents<00>/ByteRange[0 1 2 3]>>".into()));
    }
    objs.push((look, "<</Type/XObject/Subtype/Form/BBox[0 0 1 1]/Length 0>>\nstream\n\nendstream".into()));
    update(once, &objs.iter().map(|(n, s)| (*n, s.as_str())).collect::<Vec<_>>())
}

/// Two pages of these boxes, and signed.
fn pages(first: &str, second: &str) -> Vec<u8> {
    let page = |b: &str| format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R{b}>>").into_bytes();
    let objs = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2/MediaBox[0 0 612 792]>>".to_vec(),
        page(first),
        b"<</Length 8>>\nstream\n0 0 m S \nendstream".to_vec(),
        page(second),
    ];
    sign(&assemble(&objs, "/Root 1 0 R"))
}

/// The other half of it is in `boxes_that_are_what_they_seem`.
#[test]
fn boxes_do_not_cover_a_signed_page_together() {
    let once = pages("", "");
    // The four quarters of the page.
    let quarters = ["0 0 306 396", "306 0 612 396", "0 396 306 792", "306 396 612 792"];
    let x = covered(&once, &quarters.map(|r| (r, 3, "/F 132")), &[(3, &[0, 1, 2, 3])]);
    assert!(is_changed(after(&x, once.len())));
    // One after another, or one field with four widgets.
    let mut b = once.clone();
    for r in quarters {
        b = covered(&b, &[(r, 3, "/F 132")], &[(3, &[0])]);
    }
    assert!(is_changed(after(&b, once.len())));
    let f = File::open(once.clone(), None).unwrap();
    let n = f.entries().keys().max().unwrap() + 1;
    let kid = |r: &str| format!("<</Type/Annot/Subtype/Widget/Parent {n} 0 R/P 3 0 R/Rect[{r}]/F 132/AP<</N {} 0 R>>>>", n + 6);
    let own = |n: u32| {
        let mut v = vec![];
        write(&Obj::Dict(dict_of(&f, n).unwrap()), &mut v).unwrap();
        String::from_utf8(v).unwrap()
    };
    let kids: Vec<String> = (1..5).map(|i| format!("{} 0 R", n + i)).collect();
    let mut objs = vec![
        (1, own(1)),
        (3, own(3)),
        (n, format!("<</FT/Sig/T(x)/V {} 0 R/Kids[{}]>>", n + 5, kids.join(" "))),
        (n + 5, "<</Type/Sig/Contents<00>/ByteRange[0 1 2 3]>>".into()),
        (n + 6, "<</Type/XObject/Subtype/Form/BBox[0 0 1 1]/Length 0>>\nstream\n\nendstream".into()),
    ];
    // At the end of the lists, as it has to be.
    for ((_, s), (list, new)) in objs.iter_mut().zip([("/Fields [", format!(" {n} 0 R")), ("/Annots [", format!(" {}", kids.join(" ")))]) {
        let at = s.find(list).unwrap();
        s.insert_str(at + s[at..].find(']').unwrap(), &new);
    }
    objs.extend(quarters.iter().enumerate().map(|(i, r)| (n + 1 + i as u32, kid(r))));
    let all = update(&once, &objs.iter().map(|(n, s)| (*n, s.as_str())).collect::<Vec<_>>());
    let why = after(&all, once.len());
    assert!(matches!(&why, After::Changed(w) if w == COVERED), "{why:?}");
}

#[test]
fn a_box_is_measured_on_what_is_seen_of_the_page() {
    let once = pages("/MediaBox[0 0 10000 10000]/CropBox[0 0 600 800]", "");
    let x = covered(&once, &[("0 0 600 800", 3, "/F 132")], &[(3, &[0])]);
    assert!(is_changed(after(&x, once.len())));
}

#[test]
fn a_box_is_only_on_the_page_it_says() {
    let once = pages("", "/MediaBox[0 0 300 400]");
    // It is small on the first page, and it is all of the second one.
    for lists in [&[(3, &[0usize][..]), (5, &[0])][..], &[(5, &[0])], &[(3, &[0, 0])]] {
        let x = covered(&once, &[("0 0 300 400", 3, "/F 132")], lists);
        assert!(is_changed(after(&x, once.len())), "{lists:?}");
    }
}

#[test]
fn a_box_takes_what_its_rectangle_says() {
    let once = pages("", "");
    // Not turned or not scaled with the page, only sometimes seen, or flags that are not plain.
    for flags in ["/F 140", "/F 148", "/F 164", "/F 388", "/F 5", "/F 4100", "/F 132.0", "/F(x)", "/F 3 0 R"] {
        let x = covered(&once, &[("100 100 280 160", 3, flags)], &[(3, &[0])]);
        assert!(is_changed(after(&x, once.len())), "{flags}");
    }
}

#[test]
fn boxes_that_are_what_they_seem() {
    // Eleven people sign the same A4 page.
    let once = pages("/MediaBox[0 0 595 842]", "/MediaBox[0 0 10000 10000]/CropBox[0 0 600 800]");
    let mut b = once.clone();
    for i in 0..11 {
        let (x, y) = (20 + 190 * (i % 3), 20 + 70 * (i / 3));
        b = covered(&b, &[(&format!("{x} {y} {} {}", x + 180, y + 60), 3, "/F 132")], &[(3, &[0])]);
        assert!(matches!(after(&b, once.len()), After::Boxes(_)), "{i}: {:?}", after(&b, once.len()));
    }
    for flags in ["", "/F 0", "/F 4", "/F 68", "/F 132", "/F 196", "/F 644"] {
        let x = covered(&once, &[("100 100 280 160", 5, flags)], &[(5, &[0])]);
        assert!(matches!(after(&x, once.len()), After::Boxes(_)), "{flags}: {:?}", after(&x, once.len()));
    }
}
