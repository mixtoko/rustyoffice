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
    let mut f = e.next_form(e.start(), false).unwrap();
    assert_eq!((f.name.as_str(), f.hint, &f.kind), ("nombre", true, &FormKind::Text));
    e.set_form(&f, FormValue::Text("Ana & Luis".into())).unwrap();
    f = e.next_form(f.start, false).unwrap();
    assert_eq!(f.kind, FormKind::Check(false));
    e.set_form(&f, FormValue::Check(true)).unwrap();
    assert_eq!(e.form_at(f.start).unwrap().kind, FormKind::Check(true));
    f = e.next_form(f.start, false).unwrap();
    assert!(matches!(&f.kind, FormKind::List { items, free: false } if items == &["Uno", "Dos"]));
    assert!(e.set_form(&f, FormValue::Item(9)).is_err());
    e.set_form(&f, FormValue::Item(1)).unwrap();
    f = e.next_form(f.start, false).unwrap();
    e.set_form(&f, FormValue::Date(20_808)).unwrap();
    assert_eq!(text(&e), "A:Ana & LuisB:☑C:DosD:21/12/2026.");
    // Round to the first, and back.
    let first = e.next_form(f.start, false).unwrap();
    assert_eq!(first.name, "nombre");
    assert_eq!(e.next_form(first.start, true).unwrap().id, f.id);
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
    let f = e.next_form(e.start(), false).unwrap();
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
    let c = e.next_form(e.start(), false).unwrap();
    e.write((c.end, c.end), "x", &[]).unwrap();
    assert!(text(&e).starts_with("A:B:☐xC:"));
    assert_eq!(e.form_at(c.start).unwrap().kind, FormKind::Check(false));
    let l = e.next_form(c.start, false).unwrap();
    assert!(e.write((TextPos { i: l.start.i + 1, ..l.start }, l.end), "x", &[]).is_err());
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
    let t = e.next_form(e.start(), false).unwrap();
    assert!(t.hint && t.legacy);
    let s = e.write((t.start, t.start), "Ana", &[]).unwrap();
    e.write(s, "s", &[]).unwrap();
    let c = e.next_form(t.start, false).unwrap();
    e.set_form(&c, FormValue::Check(false)).unwrap();
    let l = e.next_form(c.start, false).unwrap();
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
fn other_protections_stay_closed() {
    let mut q = crate::blank::template();
    q.set("word/settings.xml", format!("<w:settings {NS}><w:documentProtection w:edit=\"readOnly\" w:enforcement=\"1\"/></w:settings>").into_bytes());
    let r = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    q.set("word/_rels/document.xml.rels", r.replace("</Relationships>", "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/></Relationships>").into_bytes());
    assert!(Editor::from_package(q).is_err());
}
#[test]
fn around_paragraphs_and_cells() {
    let block = "<w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent><w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:t>uno</w:t></w:r><w:r><w:t>dos</w:t></w:r></w:p></w:sdtContent></w:sdt>";
    let cell = "<w:tbl><w:tr><w:sdt><w:sdtPr><w:text/></w:sdtPr><w:sdtContent><w:tc><w:p><w:r><w:t>celda</w:t></w:r></w:p></w:tc></w:sdtContent></w:sdt></w:tr></w:tbl><w:p/>";
    let mut e = editor(&format!("{block}{cell}"), None);
    let f = e.next_form(e.start(), false).unwrap();
    let f = if f.start == e.start() { f } else { e.next_form(f.start, true).unwrap() };
    e.set_form(&f, FormValue::Text("nuevo".into())).unwrap();
    let c = e.next_form(f.start, false).unwrap();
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
    assert!(!e.doc.forms && e.next_form(e.start(), false).is_none());
}
#[test]
fn creates_and_changes() {
    let mut e = Editor::blank();
    e.form_hint = "Escribe".into();
    let mut s = (e.start(), e.start());
    let list = FormKind::List { items: vec!["Sí".into(), " ".into(), "No & no".into(), "Sí".into()], free: false };
    for k in [FormKind::Text, FormKind::Check(true), list, FormKind::Date { picture: "dd/MM/yyyy".into(), language: "es-ES".into() }] {
        s = e.insert_form(s, "campo", &k).unwrap();
        let f = e.form_at(s.0).unwrap();
        assert_eq!((f.name.as_str(), std::mem::discriminant(&f.kind)), ("campo", std::mem::discriminant(&k)));
        let end = TextPos { i: e.len(s.1.p), ..s.1 };
        s = (end, end);
    }
    assert_eq!(text(&e), "Escribe ☒ Escribe Escribe ");
    let b = e.bytes().unwrap();
    let mut e = Editor::new(b).unwrap();
    let f = e.next_form(at(&e, 7), false).unwrap();
    assert!(matches!(&f.kind, FormKind::Check(true)));
    let f = e.next_form(f.start, false).unwrap();
    assert!(matches!(&f.kind, FormKind::List { items, .. } if items == &["Sí", "No & no"]));
    e.change_form(&f, "otro", Some(&["a".into(), "b".into()])).unwrap();
    let f = e.form_at(f.start).unwrap();
    assert!(f.name == "otro" && matches!(&f.kind, FormKind::List { items, .. } if items == &["a", "b"]));
    let x = xml(&mut e);
    assert!(x.contains("mc:Ignorable=\"w14\"") && x.matches("xmlns:w14").count() >= 1);
}
