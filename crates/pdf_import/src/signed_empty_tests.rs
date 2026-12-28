use super::*;
use crate::hostile::assemble;

const PAGE: &str = "/MediaBox[0 0 600 800]";

/// A page with these objects from number 5 on; `fields` and `annots` are lists of references.
fn form(fields: &str, annots: &str, objs: &[&str]) -> Vec<u8> {
    let mut v = vec![
        format!("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[{fields}]>>>>"),
        format!("<</Type/Pages/Kids[3 0 R]/Count 1{PAGE}>>"),
        format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Annots[{annots}]>>"),
        "<</Length 8>>\nstream\n0 0 m S \nendstream".to_string(),
    ];
    v.extend(objs.iter().map(|s| s.to_string()));
    assemble(&v.into_iter().map(String::into_bytes).collect::<Vec<_>>(), "")
}
fn field(name: &str, more: &str) -> String {
    format!("<</Type/Annot/Subtype/Widget/FT/Sig/T({name})/Rect[60 80 240 160]/F 4/P 3 0 R{more}>>")
}
fn one(more: &str) -> Vec<u8> {
    form("5 0 R", "5 0 R", &[&field("firma", more)])
}
fn new(field: Option<u32>) -> New {
    New { sub_filter: "ETSI.CAdES.detached".into(), time: "D:20261228103000+01'00'".into(), reason: Some("Conforme".into()), reserve: 200, field, hash: "SHA256".into(), certificate: vec![1, 2, 3], ..Default::default() }
}
fn draw(w: f64, h: f64) -> Option<Drawing> {
    Some(Drawing { content: format!("0 0 {w} {h} re S"), picture: None })
}
fn sign_as(b: &[u8], n: &New, drawn: bool) -> Result<Vec<u8>, Error> {
    let look = Look { page: 0, place: [0.; 4], draw: &draw };
    prepare(b, None, n, drawn.then_some(&look))?.finish(&[0x30, 3, 1, 2, 3])
}
fn sign(b: &[u8], field: u32) -> Result<Vec<u8>, Error> {
    sign_as(b, &new(Some(field)), true)
}
fn all(b: &[u8]) -> Vec<Empty> {
    empty(b, None).unwrap()
}
fn dict(b: &[u8], n: u32) -> Dict {
    dict_of(&File::open(b.to_vec(), None).unwrap(), n).unwrap()
}
fn refused(b: &[u8]) -> String {
    let n = all(b)[0].object;
    match sign(b, n) {
        Err(Error::Unsupported(s)) => s,
        o => panic!("{:?}", o.map(|b| b.len())),
    }
}

#[test]
fn the_field_of_a_form_is_signed_where_it_is() {
    let b = one("/MK<</BC[0 0 0]>>/TU(Firme aqui)");
    let v = all(&b);
    assert_eq!(v, [Empty { object: 5, name: "firma".into(), page: Some(0), place: Some([0.1, 0.8, 0.4, 0.9]), ..Default::default() }]);
    let s = sign(&b, 5).unwrap();
    assert!(s.starts_with(&b) && all(&s).is_empty());
    let (was, is) = (dict(&b, 5), dict(&s, 5));
    assert!(same_except(&was, &is, &[b"V", b"AP"], &[]) && is.get(b"V").is_some());
    let f = File::open(s.clone(), None).unwrap();
    let Some(Obj::Dict(ap)) = is.get(b"AP") else { panic!() };
    let n = f.resolve(ap.get(b"N").unwrap()).clone();
    assert_eq!(n.as_stream().unwrap().dict.get(b"BBox"), crate::object::parse(b"[0 0 180 80]").as_ref());
    // The page and its fields are those there were.
    assert_eq!((dict(&b, 3), dict(&b, 1).get(b"Pages").cloned()), (dict(&s, 3), dict(&s, 1).get(b"Pages").cloned()));
    let signed = fields(&s, None).unwrap().fields;
    assert_eq!((signed.len(), signed[0].name.as_str(), &signed[0].problem), (1, "firma", &None));
    // Another one after it, in a box of its own, is what it seems to the first.
    let look = Look { page: 0, place: [0.5, 0.5, 0.8, 0.6], draw: &draw };
    let twice = prepare(&s, None, &new(None), Some(&look)).unwrap().finish(&[0x30, 3, 1, 2, 3]).unwrap();
    assert!(matches!(after(&twice, None, s.len()), After::Boxes(_)));
    // And what is signed is not signed again.
    assert!(matches!(sign(&s, 5), Err(Error::Unsupported(w)) if w == GONE));
}

#[test]
fn each_of_several_is_signed_and_the_first_signature_holds() {
    let b = form("5 0 R 7 0 R", "5 0 R 6 0 R", &[&field("uno", ""), "<</Type/Annot/Subtype/Widget/Parent 7 0 R/T(dos)/Rect[300 80 480 160]>>", "<</T(partes)/FT/Sig/Kids[6 0 R]>>"]);
    let v = all(&b);
    assert_eq!(v.iter().map(|e| (e.object, e.name.as_str())).collect::<Vec<_>>(), [(5, "uno"), (6, "partes.dos")]);
    for (a, z) in [(5, 6), (6, 5)] {
        let first = sign(&b, a).unwrap();
        assert_eq!(all(&first).iter().map(|e| e.object).collect::<Vec<_>>(), [z]);
        let both = sign(&first, z).unwrap();
        assert!(matches!(after(&both, None, first.len()), After::Boxes(_)));
        assert!(all(&both).is_empty() && fields(&both, None).unwrap().fields.len() == 2);
    }
}

/// The value goes in the field and the drawing in its box, when they are two objects.
#[test]
fn a_field_apart_from_its_box() {
    let kid = "<</Type/Annot/Subtype/Widget/Parent 5 0 R/Rect[60 80 240 160]/P 3 0 R>>";
    let b = form("5 0 R", "6 0 R", &["<</FT/Sig/T(firma)/Kids[6 0 R]>>", kid]);
    assert_eq!(all(&b)[0].place, Some([0.1, 0.8, 0.4, 0.9]));
    let s = sign(&b, 5).unwrap();
    assert!(dict(&s, 5).get(b"V").is_some() && dict(&s, 6).get(b"V").is_none() && dict(&s, 6).get(b"AP").is_some());
    assert_eq!(fields(&s, None).unwrap().fields.len(), 1);
    // Two boxes for one signature.
    let b = form("5 0 R", "6 0 R 7 0 R", &["<</FT/Sig/T(firma)/Kids[6 0 R 7 0 R]>>", kid, kid]);
    assert_eq!(refused(&b), SEVERAL);
}

/// Where it is said to be is where a new box with that place would go.
#[test]
fn boxes_on_turned_pages() {
    for degrees in [0, 90, 180, 270] {
        let page = [100., 100., 500., 700.];
        let place = [0.5, 0.75, 0.9, 0.85];
        let objs = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            format!("<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 600 800]/CropBox[100 100 500 700]/Rotate {degrees}>>"),
            "<</Type/Page/Parent 2 0 R>>".into(),
        ];
        let b = assemble(&objs.map(String::into_bytes), "");
        let look = Look { page: 0, place, draw: &draw };
        let s = prepare(&b, None, &new(None), Some(&look)).unwrap().finish(&[0x30, 3, 1, 2, 3]).unwrap();
        let f = File::open(s, None).unwrap();
        let w = dict_of(&f, 4).unwrap();
        let r = rect(&f, w.get(b"Rect")).unwrap();
        let p = seen_at(r, page, degrees).unwrap();
        assert!(p.iter().zip(place).all(|(a, b)| (a - b).abs() < 1e-3), "{degrees}: {p:?}");
    }
}

#[test]
fn a_box_that_is_not_seen_only_gets_its_value() {
    for (from, to) in [("[60 80 240 160]", "[0 0 0 0]"), ("[60 80 240 160]", "[9000 9000 9100 9100]"), ("[60 80 240 160]", "[-99999999999 -99999999999 99999999999 99999999999]"), ("[60 80 240 160]", "[1 2]"), ("/F 4", "/F 2"), ("/F 4", "/F 36")] {
        let b = form("5 0 R", "5 0 R", &[&field("firma", "").replace(from, to)]);
        assert_eq!(all(&b)[0].place, None, "{to}");
        let s = sign(&b, 5).unwrap();
        assert!(dict(&s, 5).get(b"AP").is_none() && fields(&s, None).unwrap().fields.len() == 1, "{to}");
        let again = sign_as(&s, &new(None), false).unwrap();
        assert_eq!(after(&again, None, s.len()), After::Signatures);
    }
    // On no page, whatever it says.
    let b = form("5 0 R", "", &[&field("firma", "").replace("/P 3 0 R", "/P 77 0 R")]);
    assert_eq!((all(&b)[0].page, all(&b)[0].place), (None, None));
    assert!(sign(&b, 5).is_ok());
}

#[test]
fn what_the_form_asks_for_is_done_or_said() {
    for (sv, why) in [
        ("/Ff 1/Filter/Other.Handler", OTHER_KIND),
        ("/Ff 2/SubFilter[/adbe.x509.rsa_sha1]", OTHER_KIND),
        ("/Ff 4/V 4", OTHER_KIND),
        ("/Ff 16/LegalAttestation[(x)]", OTHER_KIND),
        ("/Ff 32/AddRevInfo true", OTHER_KIND),
        ("/Ff 64/DigestMethod[(SHA512)(RIPEMD160)]", OTHER_KIND),
        ("/Ff 128/LockDocument/true", OTHER_KIND),
        ("/Ff 256/AppearanceFilter(Sello)", OTHER_KIND),
        ("/Ff 8/Reasons[(Apruebo)(Recibido)]", OTHER_REASON),
        ("/Ff 8/Reasons[(.)]", OTHER_REASON),
        ("/MDP<</P 2>>", CERTIFIES),
        ("/TimeStamp<</URL(http://example.org)/Ff 1>>", TIMESTAMP),
        ("/Cert<</Ff 1/Subject[<0909>]>>", OTHER_CERTIFICATE),
        ("/Cert<</Ff 2/Issuer[<0909>]>>", OTHER_CERTIFICATE),
    ] {
        assert_eq!(refused(&one(&format!("/SV<</Type/SV{sv}>>"))), why, "{sv}");
    }
    assert_eq!(refused(&one("/Ff 1")), READ_ONLY);
    let sub = |b: &[u8]| String::from_utf8(fields(&sign(b, 5).unwrap(), None).unwrap().fields[0].sub_filter.clone()).unwrap();
    for (sv, kind) in [
        // Only wishes, and what is met.
        ("/Filter/Other.Handler/DigestMethod[(SHA512)]/AddRevInfo true/Reasons[(Apruebo)]", "ETSI.CAdES.detached"),
        ("/Ff 3/Filter/Adobe.PPKLite/SubFilter[/adbe.pkcs7.detached/ETSI.CAdES.detached]", "ETSI.CAdES.detached"),
        ("/Ff 2/SubFilter[/adbe.pkcs7.sha1/adbe.pkcs7.detached]", "adbe.pkcs7.detached"),
        ("/Ff 104/DigestMethod[(SHA-256)]/Reasons[(Apruebo)(Conforme)]/AddRevInfo false/MDP<</P 0>>", "ETSI.CAdES.detached"),
        ("/TimeStamp<</URL(http://example.org)>>/Cert<</Ff 1/Subject[<09><010203>]>>", "ETSI.CAdES.detached"),
    ] {
        assert_eq!(sub(&one(&format!("/SV<<{sv}>>"))), kind, "{sv}");
    }
    let e = &all(&one("/SV<</Ff 8/Reasons[(Apruebo)(Recibido)]>>"))[0];
    assert!(e.reasons == ["Apruebo", "Recibido"] && e.allows(" Apruebo ") && !e.allows("") && e.choice().is_some());
    let e = &all(&one("/SV<</Ff 8/Reasons[(.)]>>"))[0];
    assert!(e.allows(" ") && !e.allows("Apruebo") && e.choice().is_none());
}

#[test]
fn locks_go_in_the_signature_and_are_kept() {
    let more = |lock: &str| form("5 0 R 6 0 R", "5 0 R 6 0 R", &[&field("uno", &format!("/Lock<</Type/SigFieldLock{lock}>>")), &field("dos", "").replace("[60 80 240 160]", "[300 80 480 160]")]);
    for (lock, goes_on) in [("/Action/All", false), ("/Action/Include/Fields[(tres)(dos)]", false), ("/Action/Include/Fields[(do)]", true), ("/Action/Exclude/Fields[(dos)]", true), ("/Action/Exclude/Fields[]", false), ("/Action/Include/Fields[(uno)]/P 2", true)] {
        let s = sign(&more(lock), 5).unwrap();
        let sig = fields(&s, None).unwrap().fields[0].object.unwrap();
        let mut said = vec![];
        crate::write::write(dict(&s, sig).get(b"Reference").unwrap(), &mut said).unwrap();
        let said = String::from_utf8(said).unwrap();
        assert!(said.contains("/FieldMDP") && said.contains("/Data 1 0 R"), "{said}");
        let next = sign(&s, 6);
        assert_eq!(next.is_ok(), goes_on, "{lock}");
        assert!(goes_on || matches!(next, Err(Error::Unsupported(w)) if w == LOCKED));
    }
    // Nothing may be added after it.
    let s = sign(&more("/Action/Include/Fields[(uno)]/P 1"), 5).unwrap();
    assert!(fields(&s, None).unwrap().fields[0].locks && sign(&s, 6).is_err() && sign_as(&s, &new(None), false).is_err());
    assert_eq!(refused(&more("/Action/Whatever")), OTHER_KIND);
}

#[test]
fn hostile_forms_are_bounded() {
    // Loops, and children that are their parents.
    let b = form("5 0 R 5 0 R 6 0 R", "5 0 R 5 0 R", &["<</FT/Sig/T(a)/Kids[6 0 R 5 0 R 5 0 R]>>", "<</T(b)/Kids[5 0 R 6 0 R]/Parent 5 0 R>>"]);
    assert!(all(&b).is_empty());
    // Thousands of fields.
    let objs: Vec<String> = (0..5000).map(|i| field(&format!("f{i}"), "")).collect();
    let refs: String = (5..5005).map(|i| format!("{i} 0 R ")).collect();
    let b = form(&refs, &refs, &objs.iter().map(String::as_str).collect::<Vec<_>>());
    let v = all(&b);
    assert_eq!(v.len(), MAX_EMPTY);
    assert_eq!(fields(&sign(&b, 5).unwrap(), None).unwrap().fields.len(), 1);
    // What it asks for makes no sense.
    for more in ["/SV 5 0 R/Lock 99 0 R", "/SV<</Ff -1/Reasons 5 0 R/Cert 5 0 R/SubFilter<<>>/MDP[]>>", "/V null", "/Lock<</Action/Include/Fields 5 0 R>>", "/SV<</Ff 99999999999999999999/V(x)>>"] {
        let b = one(more);
        assert_eq!(all(&b).len(), 1, "{more}");
        let _ = sign(&b, 5);
    }
    // Not references, not there, signed above.
    assert!(all(&form("<</FT/Sig/T(a)>> 99 0 R 3 5 0 R", "", &["<</FT/Sig/V 6 0 R/Kids[7 0 R]>>", "<</Type/Sig>>", "<</T(x)/Parent 5 0 R>>"])).is_empty());
}

#[test]
fn a_form_that_is_encrypted_is_signed_in_its_field() {
    use crate::hostile::{protected, WAYS};
    for way in WAYS {
        let b = protected(&one("/Lock<</Action/Include/Fields[(firma)]>>"), way, ["clave", "jefe"], -4);
        let pw = Some("clave");
        assert_eq!(empty(&b, pw).unwrap()[0].name, "firma", "{}", way.0);
        let look = Look { page: 0, place: [0.; 4], draw: &draw };
        let s = prepare(&b, pw, &new(Some(5)), Some(&look)).unwrap().finish(&[0x30, 3, 1, 2, 3]).unwrap();
        let v = fields(&s, pw).unwrap().fields;
        assert!(v.len() == 1 && v[0].name == "firma" && v[0].problem.is_none() && empty(&s, pw).unwrap().is_empty(), "{}", way.0);
        // What it locks is not in the clear.
        let from = &s[b.len()..];
        assert!(!from.windows(10).any(|w| w == b"6669726D61"), "{}", way.0);
        crate::write::check_signed(&b, &s, pw).unwrap();
    }
}
/// `160.` goes as `160`: nothing changes, and that is not a change.
#[test]
fn numbers_written_in_another_way_are_the_same() {
    let b = one("/Lock<</Action/All/Odd[160. -2. [3. /F 4.5]]>>");
    let s = sign(&b, 5).unwrap();
    crate::write::check_signed(&b, &s, None).unwrap();
    // Another number is.
    let i = s.windows(4).rposition(|w| w == b"/F 4").unwrap() + 3;
    let mut other = s;
    other[i] = b'7';
    assert!(crate::write::check_signed(&b, &other, None).is_err());
}
