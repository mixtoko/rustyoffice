//! The fields that say something of the document itself: what is seen, what is saved and what is saved
//! as ODT say the same, and one that is locked goes on saying what it said.
use document::edit::Editor;
use document::{all_paragraphs, RunContent};

fn simple(instr: &str, more: &str, was: &str) -> String {
    format!("<w:fldSimple w:instr=\" {instr} \"{more}><w:r><w:t>{was}</w:t></w:r></w:fldSimple>")
}
fn marked(instr: &str, more: &str, was: &str) -> String {
    let m = |k: &str, more: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"{more}/></w:r>");
    format!("{}<w:r><w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r>{}<w:r><w:t>{was}</w:t></w:r>{}", m("begin", more), m("separate", ""), m("end", ""))
}
fn with(body: &str) -> Editor {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let part = q.primary().unwrap();
    let x = String::from_utf8(q.part(&part).unwrap().to_vec()).unwrap();
    let (a, b) = (x.find("<w:body>").unwrap() + 8, x.find("<w:sectPr").unwrap());
    q.set(&part, format!("{}{body}{}", &x[..a], &x[b..]).into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
fn text(b: &[u8]) -> String {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let part = q.primary().unwrap();
    String::from_utf8(q.part(&part).unwrap().to_vec()).unwrap()
}
/// What its fields show.
fn shown(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    all_paragraphs(&e.doc, &mut |p| v.extend(p.chunks.iter().filter_map(|c| if let RunContent::Field(f) = &c.content { Some(f.value(&e.doc.field_data, "en-GB")) } else { None })));
    v
}

#[test]
fn the_title_that_is_seen_is_the_one_saved() {
    let p = |t: &str| format!("<w:p>{t}</w:p>");
    let mut e = with(&(p(&simple("TITLE", "", "OLDTITLE")) + &p(&marked("FILENAME \\* Upper", "", "OLD.DOCX")) + &p(&marked("AUTHOR", "", "Somebody")) + &p(&simple("TITLE", " w:fldLock=\"1\"", "KEPT"))));
    e.doc.field_data.title = "New one".into();
    e.doc.field_data.author = "Nobody".into();
    e.doc.field_data.path = Some("/tmp/letter.docx".into());
    let was = shown(&e);
    assert_eq!(was, ["New one", "LETTER.DOCX", "Nobody", "KEPT"]);
    for b in [e.held_bytes().unwrap(), e.held().unwrap().bytes().unwrap(), e.bytes().unwrap()] {
        let x = text(&b);
        assert!(x.contains(">New one<") && x.contains(">LETTER.DOCX<") && x.contains(">KEPT<") && !x.contains("OLD"), "{x}");
        // Nobody asked to write a name.
        assert!(x.contains(">Somebody<"));
    }
    // It is not a change of the document.
    assert!(e.undo(false).is_none());
    let s = (e.start(), e.start());
    e.update_all(s, &|_| None).unwrap();
    assert!(text(&e.bytes().unwrap()).contains(">Nobody<"));
    assert_eq!(e.update_all(s, &|_| None).unwrap().1.fields, 0);
    e.undo(false);
    assert!(text(&e.bytes().unwrap()).contains(">Somebody<"));
}

#[test]
fn a_locked_date_does_not_change() {
    for f in [simple, marked] {
        let mut e = with(&format!("<w:p>{}</w:p><w:p>{}</w:p>", f("DATE \\@ &quot;yyyy&quot;", " w:fldLock=\"true\"", "1999"), f("DATE \\@ &quot;yyyy&quot;", "", "1999")));
        let now = shown(&e);
        assert!(now[0] == "1999" && now[1] != "1999", "{now:?}");
        let s = (e.start(), e.start());
        e.update_all(s, &|_| None).unwrap();
        let b = e.bytes().unwrap();
        assert_eq!(text(&b).matches(">1999<").count(), 1);
        let o = odf::text::from_docx(&b).unwrap();
        let mut q = ooxml::Package::from_bytes(o.bytes.clone()).unwrap();
        let x = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
        // As text: LibreOffice says the day of today for a fixed one without its value.
        assert!(x.contains("<field:fieldmark-separator/>1999<field:fieldmark-end/>"), "{x}");
        let again = Editor::new(odf::text::to_docx(&o.bytes).unwrap().bytes).unwrap();
        let t = shown(&again);
        assert!(t[0] == "1999" && t[1] != "1999", "{t:?}");
    }
}

/// An index says the title that its heading shows, and how many pages there are is brought up to date.
#[test]
fn a_field_in_a_heading_is_in_the_index() {
    let mut e = with(&format!("<w:p><w:pPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:r><w:t xml:space=\"preserve\">About </w:t></w:r>{}</w:p><w:p>{}</w:p><w:p/>", simple("TITLE", "", "OLDTITLE"), simple("NUMPAGES", "", "77")));
    e.doc.field_data.title = "New one".into();
    e.lend_page_labels(vec!["1".into(), "2".into(), "3".into()]);
    let end = e.final_();
    e.insert_toc((end, end), &|_| Some(1)).unwrap();
    let s = (e.start(), e.start());
    e.update_all(s, &|_| Some(1)).unwrap();
    let mut t = vec![];
    all_paragraphs(&e.doc, &mut |p| t.push(p.text()));
    assert!(t.iter().any(|t| t.contains("About New one")), "{t:?}");
    let x = text(&e.bytes().unwrap());
    assert!(x.contains(">3<") && !x.contains(">77<"), "{x}");
}

/// The captions of cells and boxes count with the rest, and what refers to them from a note, a cell or a
/// box says the same as in the text.
#[test]
fn captions_and_references_anywhere() {
    let caption = |n: u32, name: &str, t: &str| format!("<w:p><w:bookmarkStart w:id=\"{n}\" w:name=\"_Ref{n}\"/><w:r><w:t xml:space=\"preserve\">Figure </w:t></w:r>{}<w:bookmarkEnd w:id=\"{n}\"/><w:r><w:t>: {t}</w:t></w:r></w:p>", simple("SEQ Figure \\* ARABIC", name, &n.to_string()));
    let refer = |n: u32| marked(&format!("REF _Ref{n} \\h"), "", &format!("Figure {n}"));
    let cell = |x: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/></w:tcPr>{x}</w:tc></w:tr></w:tbl>");
    let boxed = |x: &str| format!("<w:p><w:r><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\"><v:shape style=\"position:absolute;width:200pt;height:80pt\"><v:textbox><w:txbxContent>{x}</w:txbxContent></v:textbox></v:shape></w:pict></w:r></w:p>");
    let mut e = with(&(caption(1, "", "one") + &cell(&caption(2, "", "two")) + &boxed(&caption(3, "", "three")) + &caption(4, "", "four") + &format!("<w:p>{} {} {}</w:p>", refer(2), refer(3), refer(4)) + &cell(&format!("<w:p>{}</w:p>", refer(4))) + &boxed(&format!("<w:p>{}</w:p>", refer(4))) + "<w:p><w:r><w:t>End</w:t></w:r></w:p>"));
    let say = |e: &Editor| { let mut v = vec![]; all_paragraphs(&e.doc, &mut |p| v.push(p.text())); v };
    let first = say(&e);
    let a = e.start();
    e.delete((a, document::edit::TextPos { i: e.len(a.p), ..a })).unwrap();
    let after = ["", "Figure 1: two", "", "Figure 2: three", "Figure 3: four", "Figure 1Figure 2Figure 3", "Figure 3", "", "Figure 3", "End"];
    assert_eq!(say(&e), after);
    assert_eq!(e.update_all((a, a), &|_| None).unwrap().1.fields, 0);
    let o = odf::text::from_docx(&e.bytes().unwrap()).unwrap();
    assert_eq!(say(&Editor::new(odf::text::to_docx(&o.bytes).unwrap().bytes).unwrap()), after);
    e.undo(false);
    assert_eq!(say(&e), first);
}
