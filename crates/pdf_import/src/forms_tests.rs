use super::*;
use crate::hostile;
use crate::tests::{assemble, part};

fn none(_: &str, _: crate::field_look::Face) -> Option<(f64, String)> {
    None
}
fn text_of(s: &str) -> Value {
    Value::Text(s.into())
}
/// The drawing made of a file, as text, and what is told about it.
fn drawn(b: &[u8]) -> (String, Vec<String>) {
    let c = crate::to_odg(b.to_vec(), None, &Default::default()).unwrap();
    (part(&c.odg, "content.xml"), c.warnings)
}
fn field(form: &Form, label: &str) -> Field {
    form.fields.iter().find(|f| f.label == label).unwrap_or_else(|| panic!("{label}: {form:?}")).clone()
}

/// Fields of the kinds the other form does not have, without appearances.
fn others(more: &str) -> Vec<u8> {
    let w = |r: &str, more: &str| format!("<</Type/Annot/Subtype/Widget/F 4/Rect[{r}]{more}>>").into_bytes();
    assemble(&[
        format!("<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R]/DA(/Helv 0 Tf 0 g){more}>>>>").into_bytes(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Annots[5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R]>>".to_vec(),
        b"<</T(person)/FT/Tx/MaxLen 8/Ff 16777216/Kids[5 0 R]>>".to_vec(),
        w("50 700 210 720", "/Parent 4 0 R/T(code)/MK<</BC[0]>>"),
        w("50 660 64 674", "/T(box)/FT/Btn/MK<</BC[0]/CA(8)>>"),
        w("50 500 200 560", "/T(colours)/FT/Ch/Ff 2097152/Opt[(red)(green)(blue)(black)(white)(grey)]/V(red)"),
        w("50 450 200 470", "/T(secret)/FT/Tx/Ff 8192"),
        w("50 400 200 420", "/T(fixed)/FT/Tx/Ff 1/V(stays)"),
        w("50 350 200 370", "/T(file)/FT/Tx/Ff 1048576/V(/etc/passwd)"),
        w("300 300 320 400", "/T(turned)/FT/Tx/MK<</R 90>>/Q 1/DA(/TiBo 12 Tf 1 0 0 rg)"),
        w("50 250 200 270", "/T(go)/FT/Btn/Ff 65536/A<</S/URI/URI(http://example.com)>>"),
    ], "/Root 1 0 R")
}

#[test]
fn the_fields_of_a_form_are_read() {
    let form = read(&hostile::form(), None).unwrap();
    assert!(form.scripts && !form.signed && !form.xfa && form.skipped == 0, "{form:?}");
    let v: Vec<_> = form.fields.iter().map(|f| (f.label.as_str(), f.value.clone())).collect();
    assert_eq!(v, [("Your name", text_of("Ada Lovelace")), ("agree", Value::On(true)), ("size", Value::Chosen(vec![1])), ("country", Value::Chosen(vec![1])), ("notes", text_of("A long €"))]);
    assert_eq!(field(&form, "country").kind, Kind::List { options: vec!["Spain".into(), "Portugal".into(), "France".into()], free: false, several: false });
    assert_eq!(field(&form, "size").kind, Kind::Radio { options: vec!["A".into(), "B".into()], none: false });

    let form = read(&others(""), None).unwrap();
    assert_eq!(form.fields.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(), ["person.code", "box", "colours", "secret", "fixed", "turned"]);
    // The one that asks for a file; the button is nothing to fill in.
    assert_eq!(form.skipped, 1);
    assert_eq!(field(&form, "person.code").kind, Kind::Text { lines: false, password: false, most: Some(8), comb: true });
    assert!(field(&form, "fixed").read_only);
}

#[test]
fn a_form_is_filled_in_after_the_file() {
    let b = hostile::form();
    let form = read(&b, None).unwrap();
    let id = |l| field(&form, l).id;
    let out = fill(&b, &[
        (id("Your name"), text_of("Grace (Hopper) \\ ñ")),
        (id("agree"), Value::On(false)),
        (id("size"), Value::Chosen(vec![0])),
        (id("country"), Value::Chosen(vec![0])),
        (id("notes"), text_of("one\ntwo")),
    ], &none).unwrap();
    assert!(out.starts_with(&b));
    let after = read(&out, None).unwrap();
    let v: Vec<_> = after.fields.iter().map(|f| f.value.clone()).collect();
    assert_eq!(v, [text_of("Grace (Hopper) \\ ñ"), Value::On(false), Value::Chosen(vec![0]), Value::Chosen(vec![0]), text_of("one\ntwo")]);
    let (xml, warnings) = drawn(&out);
    for s in ["Grace (Hopper) \\ ñ", "Spain", "one", "two", "Some words to mark here"] {
        assert!(xml.contains(s), "{s}: {xml}");
    }
    assert!(!xml.contains("Ada Lovelace") && !xml.contains("Portugal"));
    assert!(warnings.is_empty(), "{warnings:?}");
    // What a script does is kept, and what the button looked like too.
    let tail = String::from_utf8_lossy(&out[b.len()..]).into_owned();
    assert!(tail.contains("/JavaScript") && tail.contains("/Yes 8 0 R/Off 9 0 R"), "{tail}");
    // Again over the result: one more update, and the rest as it was.
    let twice = fill(&out, &[(id("agree"), Value::On(true))], &none).unwrap();
    assert!(twice.starts_with(&out));
    assert_eq!(field(&read(&twice, None).unwrap(), "Your name").value, text_of("Grace (Hopper) \\ ñ"));
}

#[test]
fn fields_without_appearance_get_one() {
    let b = others("");
    let form = read(&b, None).unwrap();
    let id = |l| field(&form, l).id;
    let out = fill(&b, &[
        (id("person.code"), text_of("AB12")),
        (id("box"), Value::On(true)),
        (id("colours"), Value::Chosen(vec![4, 1])),
        (id("secret"), text_of("hush")),
        (id("turned"), text_of("side")),
    ], &none).unwrap();
    let (xml, warnings) = drawn(&out);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(xml.contains("white") && xml.contains("****") && !xml.contains("hush") && xml.contains("side"), "{xml}");
    // Those that look are not made: only the text of the field says it.
    let tail = String::from_utf8_lossy(&out[b.len()..]).into_owned();
    assert!(tail.contains("/BaseFont /Times-Bold") && tail.contains("/Matrix [0 1 -1 0 20 0]"), "{tail}");
    assert_eq!(field(&read(&out, None).unwrap(), "colours").value, Value::Chosen(vec![1, 4]));
}

#[test]
fn what_no_font_has_is_drawn_with_shapes() {
    let b = others("");
    let id = field(&read(&b, None).unwrap(), "turned").id;
    assert!(fill(&b, &[(id, text_of("Ωμέγα"))], &none).is_err());
    let shapes = |s: &str, _: crate::field_look::Face| Some((0.5 * s.chars().count() as f64, "0 0 m 0.4 0 l 0.4 0.7 l h\n".to_string()));
    let out = fill(&b, &[(id, text_of("Ωμέγα"))], &shapes).unwrap();
    assert_eq!(field(&read(&out, None).unwrap(), "turned").value, text_of("Ωμέγα"));
    assert!(String::from_utf8_lossy(&out[b.len()..]).contains("0.4 0.7 l h"));
}

#[test]
fn what_cannot_be_filled_in_is_refused() {
    let b = others("");
    let form = read(&b, None).unwrap();
    let id = |l| field(&form, l).id;
    for (id, v) in [
        (id("fixed"), text_of("x")),
        (id("person.code"), text_of("123456789")),
        (id("box"), text_of("Yes")),
        (id("colours"), Value::Chosen(vec![6])),
        (id("colours"), text_of("pink")),
        (id("secret"), text_of("a\nb")),
        (10, text_of("/etc/shadow")),
        (99, text_of("x")),
    ] {
        assert!(fill(&b, &[(id, v.clone())], &none).is_err(), "{id} {v:?}");
    }
    // A table that had to be guessed.
    let at = b.windows(4).rposition(|w| w == b"xref").unwrap();
    assert!(fill(&b[..at - 5], &[(id("secret"), text_of("x"))], &none).is_err());
    // A field with something that is not understood.
    let odd = String::from_utf8_lossy(&b).replace("/T(secret)/FT/Tx/Ff 8192", "/T(secret)/FT/Tx/Ff +-8192").into_bytes();
    let form = read(&odd, None).unwrap();
    let before = form.fields.iter().find(|f| f.label == "secret").map(|f| f.id);
    assert!(before.is_none_or(|id| fill(&odd, &[(id, text_of("x"))], &none).is_err()));
}

#[test]
fn the_other_description_of_a_form_goes_when_it_is_filled_in() {
    let b = others("/XFA(<xdp/>)");
    let form = read(&b, None).unwrap();
    assert!(form.xfa);
    let out = fill(&b, &[(field(&form, "secret").id, text_of("x"))], &none).unwrap();
    assert!(!read(&out, None).unwrap().xfa);
}

#[test]
fn a_filled_field_without_appearance_is_seen() {
    let (xml, warnings) = drawn(&hostile::form());
    assert!(xml.contains("A long €") && warnings.is_empty(), "{warnings:?} {xml}");
}

#[test]
fn fields_that_lead_to_themselves_end() {
    let b = hostile::tangled_annotations(3, 30);
    let form = read(&b, None).unwrap();
    for x in &form.fields {
        let _ = fill(&b, &[(x.id, Value::On(true))], &none);
    }
}

#[test]
fn a_form_of_libreoffice() {
    let b = include_bytes!("../tests/fixtures/libreoffice-form.pdf");
    // It leaves the appearances empty: the values are seen all the same.
    assert!(drawn(b).0.contains("Ada"));
    let form = read(b, None).unwrap();
    let changes: Vec<_> = form.fields.iter().map(|f| (f.id, match &f.kind {
        Kind::Text { .. } => text_of("Grace ñ"),
        Kind::Check => Value::On(true),
        Kind::Radio { options, .. } | Kind::List { options, .. } => Value::Chosen(vec![options.len() - 1]),
    })).collect();
    let out = fill(b, &changes, &none).unwrap();
    let after = read(&out, None).unwrap();
    assert_eq!(after.fields.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(), ["nombre", "notas", "acepto", "talla", "lista", "varios", "clave"]);
    assert!(after.fields.iter().zip(&changes).all(|(f, c)| f.value == c.1));
    let (xml, _) = drawn(&out);
    assert!(xml.matches("Grace ñ").count() == 2 && xml.contains("*******") && xml.contains("dos"), "{xml}");
}

/// A table with more objects than its `/Size` says: the new ones do not take their numbers.
#[test]
fn a_short_size_does_not_hide_objects() {
    for stream in [false, true] {
        for size in [1, 5, 9] {
            let b = hostile::short_size(&hostile::form(), size, stream);
            let form = read(&b, None).unwrap();
            assert!(form.fields.len() == 5, "{form:?}");
            let out = fill(&b, &[(field(&form, "Your name").id, text_of("Grace")), (field(&form, "notes").id, text_of("two"))], &none).unwrap();
            crate::write::check_kept(&b, &out).unwrap();
            let again = fill(&out, &[(field(&form, "country").id, Value::Chosen(vec![0]))], &none).unwrap();
            crate::write::check_kept(&out, &again).unwrap();
        }
    }
    // A number so high that no other fits after it.
    let mut b = hostile::form();
    let at = b.windows(9).rposition(|w| w == b"startxref").unwrap();
    let x = b.len();
    let prev = String::from_utf8_lossy(&b[at + 9..]).split_whitespace().next().unwrap().to_string();
    b.extend_from_slice(format!("xref\n4294967295 1\n0000000000 65535 f \ntrailer\n<</Size 30/Root 1 0 R/Prev {prev}>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    let id = read(&b, None).unwrap().fields[0].id;
    assert!(fill(&b, &[(id, text_of("x"))], &none).is_err());
}

/// A string without its end, in an object that is not touched: it takes in what is added after
/// the file, but none of its bytes change. What does change is still told.
#[test]
fn a_string_without_end_is_not_a_change() {
    let b = hostile::form();
    let at = b.windows(12).position(|w| w == b"Check\nthis)/").unwrap();
    let mut open = b.clone();
    open[at + 10] = b' ';
    let id = field(&read(&open, None).unwrap(), "Your name").id;
    let out = fill(&open, &[(id, text_of("Grace"))], &none).unwrap();
    assert!(out.starts_with(&open));
    crate::write::check_kept(&open, &out).unwrap();
    // The table of the new file with another annotation in the place of a good one.
    let f = File::open(b.clone(), None).unwrap();
    let mut up = Update::new(&b, &f).unwrap();
    up.objs.insert(17, (0, b"<</Type/Annot/Subtype/Ink/Rect[0 0 1 1]>>".to_vec()));
    let (changed, _) = up.finish("x").unwrap();
    assert!(crate::write::check_kept(&b, &changed).unwrap_err().contains("object 17"));
}
