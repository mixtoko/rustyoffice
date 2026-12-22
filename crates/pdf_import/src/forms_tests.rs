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
    let out = fill(&b, None, &[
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
    let twice = fill(&out, None, &[(id("agree"), Value::On(true))], &none).unwrap();
    assert!(twice.starts_with(&out));
    assert_eq!(field(&read(&twice, None).unwrap(), "Your name").value, text_of("Grace (Hopper) \\ ñ"));
}

#[test]
fn fields_without_appearance_get_one() {
    let b = others("");
    let form = read(&b, None).unwrap();
    let id = |l| field(&form, l).id;
    let out = fill(&b, None, &[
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
    assert!(fill(&b, None, &[(id, text_of("Ωμέγα"))], &none).is_err());
    let shapes = |s: &str, _: crate::field_look::Face| Some((0.5 * s.chars().count() as f64, "0 0 m 0.4 0 l 0.4 0.7 l h\n".to_string()));
    let out = fill(&b, None, &[(id, text_of("Ωμέγα"))], &shapes).unwrap();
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
        assert!(fill(&b, None, &[(id, v.clone())], &none).is_err(), "{id} {v:?}");
    }
    // A table that had to be guessed.
    let at = b.windows(4).rposition(|w| w == b"xref").unwrap();
    assert!(fill(&b[..at - 5], None, &[(id("secret"), text_of("x"))], &none).is_err());
    // A field with something that is not understood.
    let odd = String::from_utf8_lossy(&b).replace("/T(secret)/FT/Tx/Ff 8192", "/T(secret)/FT/Tx/Ff +-8192").into_bytes();
    let form = read(&odd, None).unwrap();
    let before = form.fields.iter().find(|f| f.label == "secret").map(|f| f.id);
    assert!(before.is_none_or(|id| fill(&odd, None, &[(id, text_of("x"))], &none).is_err()));
}

#[test]
fn the_other_description_of_a_form_goes_when_it_is_filled_in() {
    let b = others("/XFA(<xdp/>)");
    let form = read(&b, None).unwrap();
    assert!(form.xfa);
    let out = fill(&b, None, &[(field(&form, "secret").id, text_of("x"))], &none).unwrap();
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
        let _ = fill(&b, None, &[(x.id, Value::On(true))], &none);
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
    let out = fill(b, None, &changes, &none).unwrap();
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
            let out = fill(&b, None, &[(field(&form, "Your name").id, text_of("Grace")), (field(&form, "notes").id, text_of("two"))], &none).unwrap();
            crate::write::check_kept(&b, &out, None).unwrap();
            let again = fill(&out, None, &[(field(&form, "country").id, Value::Chosen(vec![0]))], &none).unwrap();
            crate::write::check_kept(&out, &again, None).unwrap();
        }
    }
    // A number so high that no other fits after it.
    let mut b = hostile::form();
    let at = b.windows(9).rposition(|w| w == b"startxref").unwrap();
    let x = b.len();
    let prev = String::from_utf8_lossy(&b[at + 9..]).split_whitespace().next().unwrap().to_string();
    b.extend_from_slice(format!("xref\n4294967295 1\n0000000000 65535 f \ntrailer\n<</Size 30/Root 1 0 R/Prev {prev}>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    let id = read(&b, None).unwrap().fields[0].id;
    assert!(fill(&b, None, &[(id, text_of("x"))], &none).is_err());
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
    let out = fill(&open, None, &[(id, text_of("Grace"))], &none).unwrap();
    assert!(out.starts_with(&open));
    crate::write::check_kept(&open, &out, None).unwrap();
    // The table of the new file with another annotation in the place of a good one.
    let f = File::open(b.clone(), None).unwrap();
    let mut up = Update::new(&b, &f).unwrap();
    up.objs.insert(17, (0, b"<</Type/Annot/Subtype/Ink/Rect[0 0 1 1]>>".to_vec()));
    let (changed, _) = up.finish("x").unwrap();
    assert!(crate::write::check_kept(&b, &changed, None).unwrap_err().contains("object 17"));
}

/// A form with a signature's data where it may be: what is never encrypted.
fn signed_inside() -> Vec<u8> {
    let b = String::from_utf8_lossy(&hostile::form()).replace("/MaxLen 40", "/Old<</ByteRange[0 1 2 3]/Contents<616263>/Name(x)>>/MaxLen 40");
    // The table is guessed: it is only read to protect it.
    b.into_bytes()
}
fn tail_of(b: &[u8], out: &[u8]) -> Vec<u8> {
    assert!(out.starts_with(b));
    out[b.len()..].to_vec()
}
fn has(b: &[u8], s: &[u8]) -> bool {
    b.windows(s.len()).any(|w| w == s)
}

#[test]
fn encrypted_forms_are_filled_in() {
    for way in hostile::WAYS {
        for passwords in [["", "owner"], ["user ñ", "owner"]] {
            let b = hostile::protected(&signed_inside(), way, passwords, !(1 << 5));
            let what = format!("{} {passwords:?}", way.0);
            if !passwords[0].is_empty() {
                for p in [None, Some("other")] {
                    assert!(matches!(read(&b, p), Err(Error::Password { .. })) && matches!(fill(&b, p, &[], &none), Err(Error::Password { .. })), "{what}");
                }
            }
            // Bit 9 is still there, but revision 2 does not know it: only the owner.
            for user in [true, false] {
                let password = Some(passwords[!user as usize]).filter(|p| !p.is_empty());
                let form = read(&b, password).unwrap();
                assert_eq!(form.fields.len(), 5, "{what}");
                // Without a password it opens, and nobody asks for the owner's.
                let owner = !user && !passwords[0].is_empty();
                let id = |l| field(&form, l).id;
                let changes = [(id("Your name"), text_of("Grace Hopper")), (id("notes"), text_of("Ελλάδα")), (id("country"), Value::Chosen(vec![0]))];
                let shapes = |s: &str, _: crate::field_look::Face| Some((0.5 * s.chars().count() as f64, "0 0 m 0.4 0 l 0.4 0.7 l h\n".to_string()));
                if way.1 == 2 && !owner {
                    assert!(form.forbidden && fill(&b, password, &changes, &shapes).is_err(), "{what}");
                    continue;
                }
                assert!(!form.forbidden, "{what}");
                let out = fill(&b, password, &changes, &shapes).unwrap_or_else(|e| panic!("{what}: {e}"));
                crate::write::check_kept(&b, &out, password).unwrap_or_else(|e| panic!("{what}: {e}"));
                // Nothing goes as it is, neither texts nor how they look.
                let tail = tail_of(&b, &out);
                for s in [&b"Grace"[..], b"4772616365", b"Tx BMC", b"FEFF0395", b"0.4 0.7 l"] {
                    assert!(!has(&tail, s), "{what}: {}", String::from_utf8_lossy(s));
                }
                // But the signature.
                assert!(has(&tail, b"<616263>") && !has(&tail, b"<78>"), "{what}: {}", String::from_utf8_lossy(&tail));
                assert!(has(&tail, b"/Encrypt ") && has(&tail, b"<30313233343536373839616263646566> <30313233343536373839616263646566>"), "{what}");
                // The other password opens it too.
                for p in passwords {
                    let v: Vec<_> = read(&out, Some(p)).unwrap().fields.into_iter().map(|f| f.value).collect();
                    assert_eq!(v, [text_of("Grace Hopper"), Value::On(true), Value::Chosen(vec![1]), Value::Chosen(vec![0]), text_of("Ελλάδα")], "{what}");
                }
                let c = crate::to_odg(out.clone(), password, &Default::default()).unwrap();
                let xml = part(&c.odg, "content.xml");
                assert!(xml.contains("Grace Hopper") && xml.contains("Spain") && xml.contains("Some words to mark here") && !xml.contains("Lovelace"), "{what}: {xml}");
                // Filled in the same again: not a byte of it goes the same with AES.
                let twice = fill(&out, password, &changes, &shapes).unwrap();
                crate::write::check_kept(&out, &twice, password).unwrap();
                if way.2 != encryption::pdf_read::Method::Rc4 {
                    let other = tail_of(&b, &fill(&b, password, &changes, &shapes).unwrap());
                    let streams = |t: &[u8]| t.windows(9).enumerate().filter(|(_, w)| w == b">>stream\n").map(|(i, _)| t[i + 9..(i + 25).min(t.len())].to_vec()).collect::<Vec<_>>();
                    let (a, b) = (streams(&tail), streams(&other));
                    // The last one is the table, when it is a stream.
                    assert!(a.len() >= 3 && a.iter().take(3).all(|x| !b.contains(x)), "{what}");
                }
            }
        }
    }
}

#[test]
fn permissions_are_kept() {
    for way in hostile::WAYS {
        let b = hostile::protected(&hostile::form(), way, ["", "owner"], !(1 << 5 | 1 << 8));
        let form = read(&b, None).unwrap();
        assert!(form.forbidden && form.fields.len() == 5, "{}", way.0);
        let e = fill(&b, None, &[(form.fields[0].id, text_of("x"))], &none).unwrap_err();
        assert!(e.to_string().contains("permisos"), "{e}");
        // Whoever has the owner's may, when it is asked for.
        let b = hostile::protected(&hostile::form(), way, ["user", "owner"], !(1 << 5 | 1 << 8));
        assert!(fill(&b, Some("user"), &[(form.fields[0].id, text_of("x"))], &none).is_err());
        fill(&b, Some("owner"), &[(form.fields[0].id, text_of("x"))], &none).unwrap();
    }
}

#[test]
fn encryption_that_is_not_understood_is_not_written() {
    let aes = hostile::WAYS[3];
    let good = hostile::protected(&hostile::form(), aes, ["", "owner"], -4);
    let go = |b: &[u8]| {
        let form = read(b, None).ok()?;
        fill(b, None, &[(form.fields.first()?.id, text_of("x"))], &none).ok()
    };
    assert!(go(&good).is_some());
    // The same length, so that the table is still good.
    let with = |b: &[u8], a: &str, c: &str| {
        assert!(a.len() == c.len() && has(b, a.as_bytes()), "{a}");
        let at = b.windows(a.len()).position(|w| w == a.as_bytes()).unwrap();
        [&b[..at], c.as_bytes(), &b[at + a.len()..]].concat()
    };
    // Versions, methods and permissions that are not there, or do not go together.
    let rc4 = hostile::protected(&hostile::form(), hostile::WAYS[2], ["", "owner"], -4);
    let old = hostile::protected(&hostile::form(), hostile::WAYS[1], ["", "owner"], -4);
    for b in [with(&good, "/V 4/", "/V 5/"), with(&rc4, "/CFM/V2/", "/CFM/V9/"), with(&old, "/V 2/", "/V 3/"), with(&good, "/P -4/", "/X -4/"), with(&good, "/StrF/StdCF", "/StrF/Other")] {
        assert!(go(&b).is_none());
    }
    // A text that is cut: writing the field again would lose the rest.
    let at = good.windows(5).position(|w| w == b"/TU <").unwrap();
    let end = at + good[at..].iter().position(|c| *c == b'>').unwrap();
    let mut cut = good.clone();
    cut[end - 2..end].fill(b' ');
    let form = read(&cut, None).unwrap();
    assert!(fill(&cut, None, &[(form.fields[0].id, text_of("x"))], &none).is_err());
    assert!(fill(&cut, None, &[(form.fields[4].id, text_of("x"))], &none).is_ok());
    // The object that says how it is encrypted, also as a field.
    let encrypt = String::from_utf8_lossy(&good);
    let n: u32 = encrypt[encrypt.rfind("/Encrypt ").unwrap() + 9..].split(' ').next().unwrap().parse().unwrap();
    let odd = with(&hostile::form(), "7 0 R 10 0 R 13 0 R 15 0 R]/DA", &format!("7 0 R 10 0 R 13 0 R {n} 0 R]/DA"));
    let b = hostile::protected(&odd, aes, ["", "owner"], -4);
    let f = File::open(b.clone(), None).unwrap();
    assert!(f.is_encrypt(n) && !f.faithful(n) && f.seal(&Obj::Null, n, 0).is_err());
    if let Ok(form) = read(&b, None) {
        assert!(form.fields.iter().filter(|x| x.id == n).all(|x| fill(&b, None, &[(x.id, text_of("x"))], &none).is_err()));
    }
    // Without `/ID` the key is made without it, and one of its own would change the key.
    let at = old.windows(4).rposition(|w| w == b"/ID[").unwrap();
    let mut b = old.clone();
    b[at..at + 3].copy_from_slice(b"/IX");
    assert!(go(&b).is_none());
    let r6 = hostile::protected(&hostile::form(), hostile::WAYS[6], ["", "owner"], -4);
    let out = go(&with(&r6, "/ID[", "/IX[")).unwrap();
    assert!(!has(&out[r6.len()..], b"/ID") && has(&out[r6.len()..], b"/Encrypt "));
    // Said to be encrypted, and there is nothing that says how: nothing is written in the clear.
    let at = good.windows(9).rposition(|w| w == b"/Encrypt ").unwrap();
    let mut b = good.clone();
    b[at + 9..at + 11].copy_from_slice(b"99");
    assert!(go(&b).is_none());
    let form = read(&hostile::form(), None).unwrap();
    let plain = hostile::form();
    let b = with(&plain, "/Root 1 0 R", "/Encrypt 9 ");
    assert!(fill(&b, None, &[(form.fields[0].id, text_of("x"))], &none).is_err());
}

/// What is written without going through the encryption does not get out.
#[test]
fn nothing_goes_unencrypted_by_mistake() {
    let b = hostile::protected(&hostile::form(), hostile::WAYS[6], ["", "owner"], -4);
    let f = File::open(b.clone(), None).unwrap();
    let mut up = Update::new(&b, &f).unwrap();
    up.add_sealed(&Obj::Str(b"a".to_vec())).unwrap();
    up.objs.insert(5, (0, b"(b)".to_vec()));
    assert!(up.finish("x").is_err());
}

/// Another program opens them, with either password (if it is installed).
#[test]
fn other_programs_open_what_is_filled_in() {
    let run = |program: &str, args: &[&std::ffi::OsStr]| std::process::Command::new(program).args(args).output().ok();
    let d = testdir::TempDir::new("pdf-formulario-cifrado");
    let (p, before) = (d.path().join("a.pdf"), d.path().join("before.pdf"));
    let mut opened = std::collections::BTreeSet::new();
    for way in hostile::WAYS {
        for passwords in [["", "owner"], ["user", "owner"]] {
            let b = hostile::protected(&hostile::form(), way, passwords, -4);
            let password = Some(passwords[0]).filter(|p| !p.is_empty());
            let id = read(&b, password).unwrap().fields[0].id;
            std::fs::write(&before, &b).unwrap();
            std::fs::write(&p, fill(&b, password, &[(id, text_of("Grace Hopper"))], &none).unwrap()).unwrap();
            if let Ok(keep) = std::env::var("KEEP_FORMS") {
                std::fs::copy(&p, format!("{keep}/{}-{}.pdf", way.0.replace([' ', ','], "_"), passwords[0])).unwrap();
            }
            for (k, word) in passwords.iter().enumerate().filter(|x| !x.1.is_empty()) {
                let flag = ["-upw", "-opw"][k];
                if let Some(o) = run("pdftotext", &[flag.as_ref(), word.as_ref(), p.as_ref(), "-".as_ref()]) {
                    let (text, err) = (String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned());
                    assert!(o.status.success() && text.contains("Grace Hopper") && text.contains("Some words to mark here") && err.is_empty(), "{} {word}: {text} {err}", way.0);
                }
                // Ghostscript does not know all the ways: only what it opened before has to open after.
                let gs = |p: &std::path::Path| run("gs", &["-q".as_ref(), "-dSAFER".as_ref(), "-dNOPAUSE".as_ref(), "-dBATCH".as_ref(), "-sDEVICE=txtwrite".as_ref(), "-sOutputFile=-".as_ref(), format!("-sPDFPassword={word}").as_ref(), p.as_ref()]).map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
                let all = |t: &str| t.contains("Some words to mark here");
                if gs(&before).is_some_and(|t| all(&t)) {
                    let text = gs(&p).unwrap();
                    assert!(text.contains("Grace Hopper") && all(&text), "{} {word}: {text}", way.0);
                    opened.insert(way.0);
                }
                if let Some(o) = run("qpdf", &["--check".as_ref(), format!("--password={word}").as_ref(), p.as_ref()]) {
                    assert!(o.status.success(), "{} {word}: {}", way.0, String::from_utf8_lossy(&o.stderr));
                }
            }
        }
    }
    println!("Ghostscript opened {opened:?}");
}

/// Protected by LibreOffice with a password for the permissions, with RC4 of 128 bits, that
/// opens without one, and with AES-256 and another password to open it.
#[test]
fn protected_forms_of_libreoffice() {
    for (b, password) in [(&include_bytes!("../tests/fixtures/libreoffice-form-rc4.pdf")[..], None), (include_bytes!("../tests/fixtures/libreoffice-form-aes.pdf"), Some("clave"))] {
        let form = read(b, password).unwrap();
        assert!(!form.forbidden, "{form:?}");
        let out = fill(b, password, &[(field(&form, "nombre").id, text_of("Grace Hopper")), (field(&form, "acepto").id, Value::On(true))], &none).unwrap();
        crate::write::check_kept(b, &out, password).unwrap();
        for password in [password, Some("jefe")] {
            let after = read(&out, password).unwrap();
            assert_eq!((field(&after, "nombre").value, field(&after, "acepto").value), (text_of("Grace Hopper"), Value::On(true)));
        }
        let d = testdir::TempDir::new("pdf-formulario-libreoffice");
        let p = d.path().join("a.pdf");
        std::fs::write(&p, &out).unwrap();
        if let Ok(o) = std::process::Command::new("pdftotext").args(["-opw", "jefe"]).arg(&p).arg("-").output() {
            assert!(o.status.success() && String::from_utf8_lossy(&o.stdout).contains("Grace Hopper"), "{o:?}");
        }
    }
    // Here the permissions do not let it.
    let b = include_bytes!("../tests/fixtures/libreoffice-form-locked.pdf");
    let form = read(b, None).unwrap();
    assert!(form.forbidden && fill(b, None, &[(field(&form, "nombre").id, text_of("x"))], &none).is_err());
}
