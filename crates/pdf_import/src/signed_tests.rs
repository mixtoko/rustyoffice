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
    out.extend_from_slice(format!("trailer\n<</Size {size}/Root 1 0 R/Prev {prev}>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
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
    // A comment added to the page: added, not changed.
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
    assert_eq!(after(&x, e), After::Other);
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
