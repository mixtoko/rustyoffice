use super::*;

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"";
fn editor(body: &str, protected: Option<&str>) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document {NS}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    if let Some(k) = protected {
        q.set("word/settings.xml", format!("<w:settings {NS}><w:documentProtection w:edit=\"{k}\" w:enforcement=\"1\"/></w:settings>").into_bytes());
        let r = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
        q.set("word/_rels/document.xml.rels", r.replace("</Relationships>", "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/></Relationships>").into_bytes());
    }
    Editor::from_package(q).unwrap()
}
fn text(e: &Editor) -> String {
    let mut v = vec![];
    all_paragraphs(&e.doc, &mut |p| v.push(p.logical()));
    v.join("|")
}
fn xml(e: &mut Editor) -> String {
    String::from_utf8(Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/document.xml").unwrap()).unwrap()
}
fn sdt(pr: &str, t: &str) -> String {
    format!("<w:sdt><w:sdtPr>{pr}</w:sdtPr><w:sdtContent><w:r><w:t>{t}</w:t></w:r></w:sdtContent></w:sdt>")
}
fn legacy(ff: &str, instr: &str, result: &str) -> String {
    let r = if result.is_empty() { String::new() } else { format!("<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>{result}</w:t></w:r>") };
    format!("<w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"campo\"/><w:enabled/>{ff}</w:ffData></w:fldChar></w:r><w:r><w:instrText> {instr} </w:instrText></w:r>{r}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>")
}
fn at(e: &Editor, i: u32) -> TextPos {
    TextPos { i, ..e.start() }
}
fn all_kinds() -> String {
    format!(
        "<w:p><w:r><w:t>A:</w:t></w:r>{}<w:r><w:t>B:</w:t></w:r>{}<w:r><w:t>C:</w:t></w:r>{}<w:r><w:t>D:</w:t></w:r>{}<w:r><w:t>.</w:t></w:r></w:p>",
        sdt("<w:alias w:val=\"nombre\"/><w:showingPlcHdr/><w:text/>", "aquí"),
        sdt("<w14:checkbox><w14:checked w14:val=\"0\"/><w14:checkedState w14:val=\"2611\" w14:font=\"X\"/></w14:checkbox>", "☐"),
        sdt("<w:dropDownList><w:listItem w:displayText=\"Uno\" w:value=\"1\"/><w:listItem w:displayText=\"Dos\" w:value=\"2\"/></w:dropDownList>", "Uno"),
        sdt("<w:date><w:dateFormat w:val=\"d/M/yyyy\"/><w:lid w:val=\"es-ES\"/></w:date>", "1/1/2000"),
    )
}

#[test]
fn fills_every_kind() {
    let mut e = editor(&all_kinds(), None);
    let before = text(&e);
    let mut f = e.next_form((e.start(), e.start()), false).unwrap();
    assert_eq!((f.name.as_str(), f.hint, &f.kind), ("nombre", true, &FormKind::Text));
    e.set_form(&f, FormValue::Text("Ana & Luis".into())).unwrap();
    f = e.next_form((f.start, f.end), false).unwrap();
    assert_eq!(f.kind, FormKind::Check(false));
    e.set_form(&f, FormValue::Check(true)).unwrap();
    assert_eq!(e.form_at(f.start).unwrap().kind, FormKind::Check(true));
    f = e.next_form((f.start, f.end), false).unwrap();
    assert!(matches!(&f.kind, FormKind::List { items, free: false } if items == &["Uno", "Dos"]));
    assert!(e.set_form(&f, FormValue::Item(9)).is_err());
    e.set_form(&f, FormValue::Item(1)).unwrap();
    f = e.next_form((f.start, f.end), false).unwrap();
    e.set_form(&f, FormValue::Date(20_808)).unwrap();
    assert_eq!(text(&e), "A:Ana & LuisB:☑C:DosD:21/12/2026.");
    // Round to the first, and back.
    let first = e.next_form((f.start, f.end), false).unwrap();
    assert_eq!(first.name, "nombre");
    assert_eq!(e.next_form((first.start, first.start), true).unwrap().id, f.id);
    let x = xml(&mut e);
    assert!(x.contains("w14:val=\"1\"") && x.contains("w:fullDate=\"2026-12-21T00:00:00Z\"") && x.contains("w:lastValue=\"2\"") && !x.contains("showingPlcHdr"), "{x}");
    for _ in 0..4 {
        e.undo(false).unwrap();
    }
    assert_eq!(text(&e), before);
}
#[test]
fn types_inside_a_field() {
    let mut e = editor(&all_kinds(), None);
    let f = e.next_form((e.start(), e.start()), false).unwrap();
    let mut s = e.write((f.start, f.start), "h", &[]).unwrap();
    for c in ["o", "l", "a"] {
        s = e.write(s, c, &[]).unwrap();
    }
    assert!(text(&e).starts_with("A:holaB:"));
    s = e.delete_forward(s.1, -1, false).unwrap();
    s = e.write((TextPos { i: s.1.i - 2, ..s.1 }, s.1), "é", &[]).unwrap();
    assert!(text(&e).starts_with("A:héB:"), "{}", text(&e));
    // Emptied, it asks again; emptied twice, it goes away.
    let f = e.form_at(s.1).unwrap();
    let s = e.delete((f.start, f.end)).unwrap();
    let f = e.form_at(s.0).unwrap();
    assert!(f.hint && text(&e).starts_with(&format!("A:{}B:", e.form_hint)), "{} {f:?}", text(&e));
    e.delete((f.start, f.end)).unwrap();
    assert!(text(&e).starts_with("A:B:"));
    // Nothing is typed inside a checkbox, but it is after it.
    let c = e.next_form((e.start(), e.start()), false).unwrap();
    e.write((c.end, c.end), "x", &[]).unwrap();
    assert!(text(&e).starts_with("A:B:☐xC:"));
    assert_eq!(e.form_at(c.start).unwrap().kind, FormKind::Check(false));
    let l = e.next_form((c.start, c.end), false).unwrap();
    assert!(e.write((TextPos { i: l.start.i + 1, ..l.start }, l.end), "x", &[]).is_err());
}
/// The letter of the box is not for the paragraph after it.
#[test]
fn a_box_keeps_its_letter() {
    for before in ["<w:r><w:rPr><w:b/></w:rPr><w:t>Sí</w:t></w:r>", ""] {
        let mut e = editor(&format!("<w:p>{before}</w:p>"), None);
        let end = TextPos { i: text(&e).len() as u32, ..e.start() };
        let s = e.insert_form((end, end), "", &FormKind::Check(false)).unwrap();
        let s = e.split((s.1, s.1)).unwrap();
        let s = e.write(s, "otro", &[]).unwrap();
        e.write((s.1, s.1), " más", &[]).unwrap();
        let x = xml(&mut e);
        assert_eq!(x.matches("w:ascii=\"MS Gothic\"").count(), 1, "{x}");
        assert_eq!(x.matches("<w:b/>").count() > 1, !before.is_empty(), "{x}");
    }
    // What else the box has is for its label.
    let one = "<w:sdt><w:sdtPr><w14:checkbox xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"/></w:sdtPr><w:sdtContent><w:r><w:rPr><w:rFonts w:ascii=\"MS Gothic\"/><w:sz w:val=\"40\"/></w:rPr><w:t>☐</w:t></w:r></w:sdtContent></w:sdt>";
    let mut e = editor(&format!("<w:p>{one}</w:p>"), None);
    let end = TextPos { i: text(&e).len() as u32, ..e.start() };
    e.write((end, end), " Sí", &[]).unwrap();
    let x = xml(&mut e);
    assert_eq!((x.matches("MS Gothic").count(), x.matches("w:val=\"40\"").count()), (1, 2), "{x}");
    // More of them, or of note marks, than anybody would put.
    for many in [one.repeat(30_000), "<w:r><w:footnoteReference w:id=\"1\"/></w:r>".repeat(30_000)] {
        let mut e = editor(&format!("<w:p>{many}</w:p>"), None);
        let end = TextPos { i: text(&e).len() as u32, ..e.start() };
        let s = e.split((end, end)).unwrap();
        e.write(s, "otro", &[]).unwrap();
        assert!(xml(&mut e).contains("otro"));
    }
}
/// After the space that is left behind a field, what is typed goes on in it; after other text, no.
#[test]
fn typing_at_the_end_of_the_line_of_a_field() {
    let body = format!("<w:p><w:r><w:t xml:space=\"preserve\">N: </w:t></w:r>{}<w:r><w:t xml:space=\"preserve\"> </w:t></w:r></w:p>", sdt("<w:id w:val=\"5\"/><w:text/>", "Ana"));
    let mut e = editor(&body, Some("forms"));
    let end = at(&e, text(&e).len() as u32);
    let s = e.write((end, end), "s", &[]).unwrap();
    assert_eq!(text(&e), "N: Anas ");
    e.write(s, "!", &[]).unwrap();
    assert_eq!(text(&e), "N: Anas! ");
    let mut e = editor(&body.replace("</w:sdt><w:r><w:t xml:space=\"preserve\"> ", "</w:sdt><w:r><w:t xml:space=\"preserve\"> x "), Some("forms"));
    let end = at(&e, text(&e).len() as u32);
    assert!(e.write((end, end), "s", &[]).is_err());
}
#[test]
fn old_fields() {
    let body = format!(
        "<w:p><w:r><w:t>N:</w:t></w:r>{}{}{}</w:p>",
        legacy("<w:textInput/>", "FORMTEXT", "\u{2002}\u{2002}\u{2002}\u{2002}\u{2002}"),
        legacy("<w:checkBox><w:sizeAuto/><w:default w:val=\"1\"/></w:checkBox>", "FORMCHECKBOX", ""),
        legacy("<w:ddList><w:listEntry w:val=\"rojo\"/><w:listEntry w:val=\"azul\"/></w:ddList>", "FORMDROPDOWN", "")
    );
    let mut e = editor(&body, Some("forms"));
    assert!(e.forms_only() && text(&e).ends_with("☒rojo"));
    let t = e.next_form((e.start(), e.start()), false).unwrap();
    assert!(t.hint && t.legacy);
    let s = e.write((t.start, t.start), "Ana", &[]).unwrap();
    e.write(s, "s", &[]).unwrap();
    let c = e.next_form((t.start, t.end), false).unwrap();
    e.set_form(&c, FormValue::Check(false)).unwrap();
    let l = e.next_form((c.start, c.end), false).unwrap();
    e.set_form(&l, FormValue::Item(1)).unwrap();
    assert_eq!(text(&e), "N:Anas☐azul");
    // The rest of the document cannot be touched in any way.
    let o = (at(&e, 0), at(&e, 0));
    let before = text(&e);
    assert!(e.write(o, "x", &[]).is_err() && e.split(o).is_err() && e.delete_forward(at(&e, 1), -1, false).is_err());
    assert!(e.delete((at(&e, 0), at(&e, 4))).is_err() && e.format_value((at(&e, 0), at(&e, 2)), &[CharFormat::Bold(true)]).is_err());
    assert!(e.paste_text(o, "x\ny").is_err());
    assert_eq!(text(&e), before);
    let x = xml(&mut e);
    assert!(x.contains("<w:checked w:val=\"0\"/>") && x.contains("<w:result w:val=\"1\"/>") && x.contains("<w:b/></w:rPr><w:t>Anas</w:t>"), "{x}");
    // Emptied, its wide spaces again.
    let t = e.form_at(t.start).unwrap();
    e.delete((t.start, t.end)).unwrap();
    assert!(e.form_at(t.start).unwrap().hint);
}
#[test]
fn around_paragraphs_and_cells() {
    let block = "<w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:t>uno</w:t></w:r><w:r><w:t>dos</w:t></w:r></w:p></w:sdtContent></w:sdt>";
    let cell = "<w:tbl><w:tr><w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent><w:tc><w:p><w:r><w:t>celda</w:t></w:r></w:p></w:tc></w:sdtContent></w:sdt></w:tr></w:tbl><w:p/>";
    let mut e = editor(&format!("{block}{cell}"), None);
    let f = e.next_form((e.start(), e.start()), false).unwrap();
    let f = if f.start == e.start() { f } else { e.next_form((f.start, f.start), true).unwrap() };
    e.set_form(&f, FormValue::Text("nuevo".into())).unwrap();
    let c = e.next_form((f.start, f.end), false).unwrap();
    e.write((c.start, c.end), "otra", &[]).unwrap();
    assert_eq!(text(&e), "nuevo|otra|");
    assert!(xml(&mut e).contains("<w:jc w:val=\"center\"/></w:pPr><w:r><w:t>nuevo</w:t></w:r></w:p>"));
    let f = e.form_at(f.start).unwrap();
    e.remove_form(&f).unwrap();
    assert_eq!(text(&e), "nuevo|otra|");
}
#[test]
fn a_table_of_contents_is_no_field() {
    let e = editor("<w:sdt><w:sdtPr><w:docPartObj/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>Índice</w:t></w:r></w:p></w:sdtContent></w:sdt>", None);
    assert!(!e.doc.forms && e.next_form((e.start(), e.start()), false).is_none());
}
#[test]
fn creates_and_changes() {
    let mut e = Editor::blank();
    e.form_hint = "Escribe".into();
    e.pick_hints = ["Elige".into(), "Un día".into()];
    let mut s = (e.start(), e.start());
    let list = FormKind::List { items: vec!["Sí".into(), " ".into(), "No & no".into(), "Sí".into()], free: false };
    for k in [FormKind::Text, FormKind::Check(true), list, FormKind::Date { picture: "dd/MM/yyyy".into(), language: "es-ES".into() }] {
        s = e.insert_form(s, "campo", &k).unwrap();
        let f = e.form_at(s.0).unwrap();
        // The label of a checkbox is typed after it.
        assert_eq!(s.0 == s.1, matches!(k, FormKind::Check(_)));
        if s.0 == s.1 {
            s = e.write(s, " Acepto ", &[]).unwrap();
        }
        assert_eq!((f.name.as_str(), std::mem::discriminant(&f.kind)), ("campo", std::mem::discriminant(&k)));
        let end = TextPos { i: e.len(s.1.p), ..s.1 };
        s = (end, end);
    }
    assert_eq!(text(&e), "Escribe ☒ Acepto Elige Un día ");
    let b = e.bytes().unwrap();
    let mut e = Editor::new(b).unwrap();
    let f = e.next_form((at(&e, 7), at(&e, 7)), false).unwrap();
    assert!(matches!(&f.kind, FormKind::Check(true)));
    let f = e.next_form((f.start, f.end), false).unwrap();
    assert!(matches!(&f.kind, FormKind::List { items, .. } if items == &["Sí", "No & no"]));
    e.change_form(&f, "otro", Some(&["a".into(), "b".into()])).unwrap();
    let f = e.form_at(f.start).unwrap();
    assert!(f.name == "otro" && matches!(&f.kind, FormKind::List { items, .. } if items == &["a", "b"]));
    let x = xml(&mut e);
    assert!(x.contains("mc:Ignorable=\"w14\"") && x.matches("xmlns:w14").count() >= 1);
}

#[test]
fn a_control_with_several_paragraphs_keeps_the_others() {
    let inner = "<w:sdt><w:sdtPr><w:lock w:val=\"contentLocked\"/></w:sdtPr><w:sdtContent><w:p><w:r><w:t>fijo</w:t></w:r></w:p></w:sdtContent></w:sdt>";
    let p = |t: &str| format!("<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>{t}</w:t></w:r></w:p>");
    let table = "<w:tbl><w:tr><w:tc><w:p><w:r><w:t>celda</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let body = format!("<w:sdt><w:sdtPr/><w:sdtContent>{}{}{inner}{table}</w:sdtContent></w:sdt>{}", p("uno"), p("dos"), p("fuera"));
    let mut e = editor(&body, Some("forms"));
    let all = |e: &Editor, i: usize| {
        let mut v = vec![];
        all_paragraphs(&e.doc, &mut |p| v.push((p.id, p.logical().len() as u32)));
        (TextPos { p: v[i].0, i: 0 }, TextPos { p: v[i].0, i: v[i].1 })
    };
    let first = all(&e, 0);
    // Written again whole, emptied, and written again: only that paragraph changes.
    e.write(first, "otro", &[]).unwrap();
    assert_eq!(text(&e), "otro|dos|fijo|celda|fuera");
    let first = all(&e, 0);
    e.delete(first).unwrap();
    assert_eq!(text(&e), "|dos|fijo|celda|fuera");
    let first = all(&e, 0);
    let s = e.write(first, "a", &[]).unwrap();
    e.write(s, "b", &[]).unwrap();
    assert_eq!(text(&e), "ab|dos|fijo|celda|fuera");
    assert!(xml(&mut e).contains("<w:rPr><w:b/></w:rPr><w:t>ab</w:t>"));
    // Neither the locked one nor what is outside can be changed, and a value for all of it either.
    for i in [2, 4] {
        let s = all(&e, i);
        assert!(e.write(s, "x", &[]).is_err() && e.delete(s).is_err(), "{i}");
    }
    let f = e.form_at(all(&e, 0).0).unwrap();
    assert!(e.set_form(&f, FormValue::Text("x".into())).is_err());
    assert_eq!(text(&e), "ab|dos|fijo|celda|fuera");
    // An empty paragraph outside, or in a locked control, stays empty.
    let mut e = editor(&format!("<w:p/>{}", inner.replace("<w:r><w:t>fijo</w:t></w:r>", "")), Some("forms"));
    for i in [0, 1] {
        let s = all(&e, i);
        assert!(e.write(s, "x", &[]).is_err());
    }
}
#[test]
fn a_locked_control_inside_the_text() {
    let inner = "<w:sdt><w:sdtPr><w:lock w:val=\"sdtContentLocked\"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>fijo</w:t></w:r></w:sdtContent></w:sdt>";
    let mut e = editor(&format!("<w:p><w:sdt><w:sdtPr/><w:sdtContent><w:r><w:t>antes</w:t></w:r>{inner}<w:r><w:t>luego</w:t></w:r></w:sdtContent></w:sdt></w:p>"), Some("forms"));
    e.delete((at(&e, 0), at(&e, 5))).unwrap();
    assert_eq!(text(&e), "fijoluego");
    e.write((at(&e, 4), at(&e, 9)), "x", &[]).unwrap();
    assert_eq!(text(&e), "fijox");
}
#[test]
fn next_one_among_many_and_together() {
    let one = |lock: &str, t: &str| sdt(&format!("{lock}<w:text/>"), t);
    let mut e = editor(&format!("<w:p>{}{}{}</w:p>", one("", "aa"), one("", "bb"), one("", "cc")), Some("forms"));
    let f = e.next_form((at(&e, 0), at(&e, 2)), false).unwrap();
    assert_eq!((f.start.i, f.end.i), (2, 4));
    let g = e.next_form((f.start, f.end), false).unwrap();
    assert_eq!(g.start.i, 4);
    // After typing, the cursor is at the end of the first, where the second begins.
    let s = e.write((at(&e, 0), at(&e, 2)), "xyz", &[]).unwrap();
    assert_eq!(e.next_form(s, false).unwrap().start.i, 3);
    const N: usize = 20_000;
    let lock = "<w:lock w:val=\"contentLocked\"/>";
    let many: String = (0..N).map(|i| format!("<w:p>{}</w:p>", one(if i == 0 || i == N - 1 { "" } else { lock }, "x"))).collect();
    let e = editor(&many, None);
    let t = testdir::CpuTimer::start();
    let f = e.next_form((e.start(), e.start()), false).unwrap();
    assert_eq!(f.start.p, e.final_().p);
    assert_eq!(e.next_form((f.start, f.end), true).unwrap().start, e.start());
    // One by one it would take minutes.
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
}

#[test]
fn every_field_for_a_pdf_form() {
    let e = editor(&all_kinds(), None);
    let mut v = e.all_forms();
    v.sort_by_key(|f| f.0.start.i);
    let kinds: Vec<(&str, &str)> = v.iter().map(|(f, t)| (f.name.as_str(), t.as_str())).collect();
    assert_eq!(kinds, [("nombre", "aquí"), ("", "☐"), ("", "Uno"), ("", "1/1/2000")]);
    assert!(v[0].0.hint && matches!(v[2].0.kind, FormKind::List { .. }));
    assert!(editor("<w:p><w:r><w:t>nada</w:t></w:r></w:p>", None).all_forms().is_empty());
}

/// A drawing in a list of values is a broken file for Word, and the prompt became the value.
#[test]
fn an_object_goes_next_to_a_field() {
    let list = FormKind::List { items: vec!["Sí".into(), "No".into()], free: false };
    for kind in [FormKind::Text, FormKind::Check(false), list, FormKind::Date { picture: "dd/MM/yyyy".into(), language: "es-ES".into() }] {
        for inside in [0, 1, 2] {
            let mut e = Editor::blank();
            let s = e.write((e.start(), e.start()), "A: ", &[]).unwrap();
            e.insert_form(s, "", &kind).unwrap();
            let f = e.next_form((e.start(), e.start()), false).unwrap();
            let i = [f.start.i, f.start.i + f.hint as u32, f.end.i][inside];
            let s = TextPos { i, ..f.start };
            let shape = objects::NewShape { kind: objects::ShapeKind::TextBox, width: 100., height: 50., text: "Marco".into(), fill: None, shape_outline: None, x: None, y: 0. };
            let end = e.insert_shape((s, s), &shape).unwrap().1;
            let x = xml(&mut e);
            let inside_form = x.split("<w:sdtContent>").skip(1).any(|c| c.split("</w:sdtContent>").next().unwrap().contains("<w:drawing"));
            assert!(!inside_form && x.contains("<w:drawing"), "{kind:?} {inside}: {x}");
            let now = e.next_form((e.start(), e.start()), false).unwrap();
            assert_eq!(now.hint, f.hint);
            let mut n = Editor::new(e.bytes().unwrap()).unwrap();
            let s = TextPos { i, p: n.next_form((n.start(), n.start()), false).unwrap().start.p };
            n.insert_note((s, s), false).unwrap();
            assert!(!xml(&mut n).split("<w:sdtContent>").skip(1).any(|c| c.split("</w:sdtContent>").next().unwrap().contains("footnoteReference")));
            // What is typed next goes after the drawing.
            e.write((end, end), "z", &[]).unwrap();
            let x = xml(&mut e);
            assert!(x.rfind(">z<") > x.rfind("</w:drawing>"), "{kind:?} {inside}: {x}");
        }
    }
}

#[test]
fn a_label_before_a_list() {
    let list = FormKind::List { items: vec!["Sí".into(), "No".into()], free: false };
    for before in ["", "A: "] {
        let mut e = Editor::blank();
        let s = e.write((e.start(), e.start()), before, &[]).unwrap();
        e.insert_form(s, "", &list).unwrap();
        let f = e.next_form((e.start(), e.start()), false).unwrap();
        e.write((f.start, f.start), "b", &[]).unwrap();
        let g = e.next_form((e.start(), e.start()), false).unwrap();
        assert!(g.hint && g.start.i == f.start.i + 1, "{}", text(&e));
        assert!(text(&e).starts_with(&format!("{before}b{}", e.pick_hints[0])), "{}", text(&e));
    }
}

/// A number, a date or capitals, as the old field asks for, when leaving it.
#[test]
fn an_old_field_gives_its_format_to_what_was_written() {
    let format = |kind: &str, picture: &str, typed: &str| {
        let ff = format!("<w:textInput><w:type w:val=\"{kind}\"/><w:format w:val=\"{picture}\"/></w:textInput>");
        let mut e = editor(&format!("<w:p>{}</w:p>", legacy(&ff, "FORMTEXT", typed)), Some("forms"));
        let s = (e.start(), at(&e, typed.len() as u32));
        let (f, t) = e.form_with_format(s)?;
        assert_eq!(e.form_with_format((s.1, s.1)), Some((f.clone(), t.clone())));
        e.set_form(&f, FormValue::Text(t)).unwrap();
        assert!(e.form_with_format((e.start(), e.start())).is_none(), "once");
        Some(text(&e))
    };
    let of = |s: &str| Some(s.to_string());
    ooxml::regional::with_regional(ooxml::regional::Regional::EsEs, || {
        assert_eq!(format("number", "#,##0.00", "1234,5"), of("1.234,50"));
        assert_eq!(format("number", "#.##0,00 €", "1234,5"), of("1.234,50 €"));
        assert_eq!(format("number", "0%", "21"), of("21%"));
        assert_eq!(format("number", "0.00", "nada"), None);
        assert_eq!(format("number", "", "5"), None);
        assert_eq!(format("date", "dd/MM/yyyy", "1/2/2026"), of("01/02/2026"));
        assert_eq!(format("date", "dd/MM/yyyy", "mañana"), None);
        assert_eq!(format("regular", "UPPERCASE", "ana"), of("ANA"));
        assert_eq!(format("regular", "Title case", "ana maría"), of("Ana María"));
    });
    ooxml::regional::with_regional(ooxml::regional::Regional::EnUs, || assert_eq!(format("number", "#,##0.00", "1234.5"), of("1,234.50")));
    // Only when it is being filled in.
    let ff = "<w:textInput><w:type w:val=\"number\"/><w:format w:val=\"0.00\"/></w:textInput>";
    let e = editor(&format!("<w:p>{}</w:p>", legacy(ff, "FORMTEXT", "5")), None);
    assert!(e.form_with_format((e.start(), e.start())).is_none());
}

/// A control that has not been filled in goes on so where it is pasted: its hint is not an answer.
#[test]
fn a_control_pasted_without_filling_in_keeps_its_hint() {
    for cut in [false, true] {
        let mut e = editor("<w:p><w:r><w:t>Pay: </w:t></w:r></w:p><w:p><w:r><w:t>End</w:t></w:r></w:p>", None);
        e.pick_hints = ["Choose".into(), "A day".into()];
        let list = FormKind::List { items: ["Cash", "Card"].map(String::from).to_vec(), free: false };
        let s = at(&e, 5);
        e.insert_form((s, s), "How", &list).unwrap();
        let first = e.start().p;
        let whole = (TextPos { p: first, i: 0 }, TextPos { p: first, i: e.len(first) });
        let c = e.copy(whole).unwrap();
        if cut {
            e.delete(whole).unwrap();
        }
        let z = e.final_();
        e.paste((z, z), &c).unwrap();
        let saved = e.bytes().unwrap();
        for mut e in [e, Editor::from_package(Package::from_bytes(saved).unwrap()).unwrap()] {
            assert_eq!(xml(&mut e).matches("<w:showingPlcHdr/>").count(), 2 - cut as usize, "{cut}");
        }
    }
}
