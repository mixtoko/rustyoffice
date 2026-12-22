use super::*;
use crate::merge::Data;
use ooxml::condition::{Op, Part};

fn text(e: &Editor) -> String {
    let d = &e.doc.field_data;
    let p = e.paragraph(e.start().p).unwrap();
    p.chunks.iter().map(|c| match &c.content {
        RunContent::Field(f) => f.value(d, "es-ES"),
        RunContent::Text(t) => t.clone(),
        _ => String::new(),
    }).collect()
}
fn end(e: &Editor) -> Selection {
    let p = e.start().p;
    let s = TextPos { p, i: e.len(p) };
    (s, s)
}
fn again(e: &mut Editor) -> Editor {
    Editor::new(e.bytes().unwrap()).unwrap()
}
fn field(n: &str) -> Vec<Part> {
    vec![Part::Field { instr: ooxml::word_fields::merge_instruction(n), text: format!("«{n}»") }]
}
fn t(s: &str) -> Vec<Part> {
    vec![Part::Text(s.into())]
}
fn data(v: &[&[&str]]) -> Data {
    Data::new_ones(v.iter().map(|r| r.iter().map(|s| s.to_string()).collect()))
}
fn letters(e: &mut Editor, d: &Data) -> Vec<String> {
    let rows: Vec<usize> = (0..d.rows()).collect();
    let b = e.merge_template().unwrap().generate(d, &rows, &mut |_| true).unwrap();
    let r = Editor::new(b).unwrap();
    let mut v = vec![];
    all_paragraphs(&r.doc, &mut |p| v.push(p.text()));
    v
}

#[test]
fn a_value_shown_in_several_places() {
    let mut e = Editor::blank();
    let s = end(&e);
    e.insert_named(s, Named::Field, "Nº de expediente", Some("E-12/3 «a» & \"b\"")).unwrap();
    e.write(end(&e), " / ", &[]).unwrap();
    e.insert_named(end(&e), Named::Property, "Cliente", Some("Ñandú")).unwrap();
    e.write(end(&e), " / ", &[]).unwrap();
    e.insert_named(end(&e), Named::Field, "nº DE expediente", None).unwrap();
    assert_eq!(text(&e), "E-12/3 «a» & \"b\" / Ñandú / E-12/3 «a» & \"b\"");
    assert!(e.insert_named(end(&e), Named::Field, "Otro", None).is_err());
    assert!(e.set_named(s, Named::Field, " \n", Some("x")).is_err());
    let mark = e.step_mark();
    e.set_named(s, Named::Field, "Nº de expediente", Some("E-13")).unwrap();
    assert_eq!(e.steps_since(mark), 1);
    e.set_named(s, Named::Property, "Cliente", Some("Cía")).unwrap();
    assert_eq!(text(&e), "E-13 / Cía / E-13");
    // What is saved as the result changes too, for other programs.
    let xml = String::from_utf8(e.tree.write()).unwrap();
    assert!(xml.matches(">E-13<").count() == 2 && xml.contains(">Cía<") && !xml.contains("E-12"), "{xml}");
    let mut r = again(&mut e);
    assert_eq!(text(&r), "E-13 / Cía / E-13");
    let c = r.custom_data();
    assert_eq!((c.properties.len(), c.variables), (1, vec![ooxml::custom::Variable::new("Nº de expediente", "E-13").unwrap()]));
    e.undo(false).unwrap();
    e.undo(false).unwrap();
    assert_eq!(text(&e), "E-12/3 «a» & \"b\" / Ñandú / E-12/3 «a» & \"b\"");
    e.undo(true).unwrap();
    assert_eq!(text(&again(&mut e)), "E-13 / Ñandú / E-13");
    // Removing the value leaves what the fields show.
    e.set_named(s, Named::Field, "Nº de expediente", None).unwrap();
    assert!(e.custom_data().variables.is_empty());
    assert_eq!(text(&again(&mut e)), "E-13 / Ñandú / E-13");
}

#[test]
fn letters_with_conditions() {
    let mut e = Editor::blank();
    let c = Condition { left: field("Sexo"), op: Op::Equal, right: t("M"), yes: t("Estimado \"Sr.\""), no: t("Estimada") };
    e.insert_condition(end(&e), &c).unwrap();
    assert_eq!(text(&e), "Estimado \"Sr.\"");
    e.write(end(&e), " ", &[]).unwrap();
    e.insert_merge_field(end(&e), "Nombre").unwrap();
    // One without its other text, and one whose text has a field and another condition.
    e.insert_condition(end(&e), &Condition { left: field("Edad"), op: Op::Less, right: t("18"), yes: t(" (menor)"), no: vec![] }).unwrap();
    let mut no = t(" vive en ");
    no.extend(field("Ciudad"));
    let inner = Condition { left: field("Ciudad"), op: Op::Equal, right: t("Cuenca"), yes: t(" es de aquí"), no };
    e.insert_condition(end(&e), &Condition { left: field("Ciudad"), op: Op::Equal, right: vec![], yes: t(" sin ciudad"), no: vec![Part::If(Box::new(inner))] }).unwrap();
    let d = data(&[&["Nombre", "Sexo", "Edad", "Ciudad"], &["Ana", "F", "20", "Cuenca"], &["Luis", "M", "9", ""], &["Eva", "F", "18", "Lugo"]]);
    let want = ["Estimada Ana es de aquí", "Estimado \"Sr.\" Luis (menor) sin ciudad", "Estimada Eva vive en Lugo"];
    assert_eq!(letters(&mut e, &d), want);
    let mut r = again(&mut e);
    assert_eq!(letters(&mut r, &d), want);
    let mut names = r.merge_template().unwrap().names();
    names.sort();
    assert_eq!(names, ["Ciudad", "Edad", "Nombre", "Sexo"]);
    // The preview gives the same.
    let views = r.merge_fields();
    assert_eq!(views.len(), 4);
    for (row, want) in want.iter().enumerate() {
        let changes: Vec<_> = views.iter().map(|v| (v.a, v.b, v.field.value_in(&d, row))).collect();
        assert_eq!(crate::merge::substitute(r.paragraph(r.start().p).unwrap(), &changes).text(), *want);
    }
    // It is found at the cursor, and changed there.
    let (s, had) = r.condition_at(r.start()).unwrap();
    assert_eq!(had, c);
    r.insert_condition(s, &Condition { yes: t("Don"), no: t("Doña"), ..had }).unwrap();
    assert_eq!(letters(&mut r, &d)[0], "Doña Ana es de aquí");
    r.undo(false).unwrap();
    assert_eq!(letters(&mut r, &d)[0], want[0]);
    assert!(r.insert_condition(s, &Condition { yes: vec![], no: vec![], ..c }).is_err());
}

#[test]
fn a_condition_that_shows_nothing_yet() {
    // As Word leaves it: without any text in its result.
    let run = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
    let instr = |s: &str| format!("<w:r><w:instrText xml:space=\"preserve\">{s}</w:instrText></w:r>");
    let x = format!(
        "<w:p><w:r><w:t>Hola</w:t></w:r>{b}{}{b}{}{s}<w:r><w:t>«N»</w:t></w:r>{f}{}{s}{f}<w:r><w:t>.</w:t></w:r></w:p>",
        instr(" IF "), instr(" MERGEFIELD N "), instr(" = \"1\" \" uno\" \"\" "), b = run("begin"), s = run("separate"), f = run("end")
    );
    let mut e = Editor::blank();
    let b = String::from_utf8(e.tree.write()).unwrap().replace("<w:body>", &format!("<w:body>{x}"));
    e.q.set(&e.part.clone(), b.into_bytes());
    let mut e = Editor::new(e.q.write().unwrap()).unwrap();
    assert_eq!(text(&e), "Hola.");
    let d = data(&[&["N"], &["1"], &["2"]]);
    let v = e.merge_fields();
    let shown = |row| crate::merge::substitute(e.paragraph(e.start().p).unwrap(), &[(v[0].a, v[0].b, v[0].field.value_in(&d, row))]).text();
    assert_eq!((v[0].a, v[0].b, shown(0), shown(1)), (4, 4, "Hola uno.".to_string(), "Hola.".to_string()));
    assert_eq!(letters(&mut e, &d)[..2], ["Hola uno.", ""]);
}

#[test]
fn a_condition_on_a_user_field() {
    let mut e = Editor::blank();
    let s = end(&e);
    e.set_named(s, Named::Field, "Tono", Some("1")).unwrap();
    let tone = vec![Part::Field { instr: " DOCVARIABLE Tono ".into(), text: String::new() }];
    e.insert_condition(s, &Condition { left: tone, op: Op::Equal, right: t("1"), yes: t("Hola"), no: vec![] }).unwrap();
    assert_eq!(text(&e), "Hola");
    e.set_named(s, Named::Field, "Tono", Some("2")).unwrap();
    assert_eq!(text(&e), "");
    e.set_named(s, Named::Field, "Tono", Some("1")).unwrap();
    assert_eq!(text(&e), "Hola");
    let d = data(&[&["N"], &["1"]]);
    assert_eq!(letters(&mut e, &d), ["Hola"]);
}
