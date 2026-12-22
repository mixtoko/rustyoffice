use super::*;
use crate::tests::assemble;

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
    New { sub_filter: "ETSI.CAdES.detached".into(), time: "D:20261222103000+01'00'".into(), reason: Some("Prueba ñ".into()), signer: Some("Yo".into()), reserve: 200 }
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
    // Junk after the signature that is not an update: added, and with a wrong end, changed.
    let mut x = b.clone();
    x.extend_from_slice(b"4 0 obj\n<</Length 8>>\nstream\n9 9 m S \nendstream\nendobj\n");
    assert_eq!(after(&x, e), After::Other);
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
    let (n, _) = first_page(&f, &cat).unwrap();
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
    for (what, more) in [("printed", "/Rect[60 690 300 720]/F 36"), ("toggled", "/Rect[60 690 300 720]/F 288"), ("with actions", "/Rect[0 0 0 0]/F 132/AA<</PO<</S/JavaScript/JS(1)>>>>")] {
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
