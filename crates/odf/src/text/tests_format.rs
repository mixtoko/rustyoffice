//! Format of letters and lists through ODT.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::{CharFormat, Editor, TextPos};
use document::Underline;

#[test]
fn all_the_character_formats() {
    let v = [
        vec![CharFormat::Position(1)],
        vec![CharFormat::Position(-1)],
        vec![CharFormat::SmallCaps(true)],
        vec![CharFormat::Caps(true)],
        vec![CharFormat::Spacing(2.)],
        vec![CharFormat::Size(20.), CharFormat::Raise(4.)],
        vec![CharFormat::Strike(true)],
        vec![CharFormat::DoubleStrike(true)],
        vec![CharFormat::UnderlineKind(Some(Underline::Wave), Some(0xFF0000))],
        vec![CharFormat::UnderlineKind(Some(Underline::Double), None)],
        vec![CharFormat::UnderlineKind(Some(Underline::Thick), Some(0x00FF00))],
        vec![CharFormat::UnderlineKind(Some(Underline::Points), None)],
        vec![CharFormat::UnderlineKind(Some(Underline::Dashed), None)],
    ];
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for (i, _) in v.iter().enumerate() {
        s = e.write(s, &format!("texto {i}"), &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let look = |e: &Editor| {
        let mut p = e.start().p;
        let mut o = vec![];
        for _ in 0..v.len() {
            let c = &e.paragraph(p).unwrap().chunks[0].prop;
            o.push((c.position, c.small_caps, c.caps, c.char_spacing, c.raise, c.strike, c.double_strike, c.underline, c.underline_color));
            p = e.neighbor(p, 1).unwrap();
        }
        o
    };
    let mut p = e.start().p;
    for f in &v {
        e.format_value((TextPos { p, i: 0 }, TextPos { p, i: e.len(p) }), f).unwrap();
        p = e.neighbor(p, 1).unwrap();
    }
    let before = look(&e);
    assert!(before.iter().enumerate().all(|(i, x)| before.iter().position(|y| x == y) == Some(i)), "all different");
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let back = Editor::new(to_docx(&o.bytes).unwrap().bytes).unwrap();
    assert_eq!(look(&back), before);
}

fn marks(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        document::paragraphs(&s.blocks, &mut |p| v.push(p.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default()));
    }
    v
}

#[test]
fn lists_and_numbered_headings() {
    use document::edit::{chapter_library, number_library, ParaFormat};
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for t in ["Uno", "Dos", "primero", "segundo", "dentro", "Tres"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let at = |e: &Editor, n: usize| {
        let mut p = e.start().p;
        for _ in 0..n {
            p = e.neighbor(p, 1).unwrap();
        }
        (TextPos { p, i: 0 }, TextPos { p, i: 0 })
    };
    for (n, name) in [(0, "Título 1"), (1, "Título 2"), (5, "Título 1")] {
        let k = e.styles().into_iter().find(|s| s.1 == name).unwrap().0;
        e.paragraphs_with(at(&e, n), &ParaFormat::Style(k)).unwrap();
    }
    e.set_chapters(at(&e, 0), Some(&chapter_library("Capítulo")[0])).unwrap();
    let mut l = number_library()[1].clone();
    l[1].text = "%1.%2 -".into();
    e.set_list((at(&e, 2).0, at(&e, 4).0), &l).unwrap();
    e.paragraphs_with(at(&e, 4), &ParaFormat::Level(1)).unwrap();
    let before = marks(&e);
    assert_eq!(before, ["1", "1.1", "1)", "2)", "2.a -", "2", ""]);
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let st = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("styles.xml").unwrap().to_vec()).unwrap();
    assert!(st.contains("<text:outline-style style:name=\"Outline\"><text:outline-level-style text:level=\"1\" style:num-prefix=\"\" style:num-suffix=\"\" style:num-format=\"1\">"), "{st}");
    let mut back = Editor::new(to_docx(&o.bytes).unwrap().bytes).unwrap();
    assert_eq!(marks(&back), before);
    // Still the numbering of the headings, to change it or take it away.
    assert_eq!(back.chapters().unwrap()[..3], chapter_library("Capítulo")[0][..3]);
    back.set_chapters(at(&back, 0), None).unwrap();
    assert_eq!(marks(&back), ["", "", "1)", "2)", "2.a -", "", ""]);
}

#[test]
fn everything_in_the_paragraph_dialog() {
    use document::edit::{DropCapSettings, ParaChange, ParaFormat};
    use document::{Align, BorderStyle, LineRule, PropP, Side, TabStop};
    let side = |style, thickness, color, space| Some(Side { style, thickness, color, space });
    let plain = PropP::default();
    let v = [
        PropP { left: 36., right: 18., first_line: -18., ..plain.clone() },
        PropP { left: -20., first_line: 24., before: 6., after: 12., contextual: true, ..plain.clone() },
        PropP { line_spacing: LineRule::Exact(14.), align: Align::Justified, ..plain.clone() },
        PropP { line_spacing: LineRule::AtLeast(20.), align: Align::Right, ..plain.clone() },
        PropP { line_spacing: LineRule::Multiple(1.5), align: Align::Center, ..plain.clone() },
        PropP { keep_next: true, keep_lines: true, page_break_before: true, widow_control: false, ..plain.clone() },
        PropP { no_hyphenation: true, outline: Some(3), ..plain.clone() },
        PropP { borders: [side(BorderStyle::Simple, 0.5, 0xFF0000, 4.), None, side(BorderStyle::Double, 3., 0, 4.), None], background: Some(0xFFEE00), ..plain.clone() },
        PropP { borders: [side(BorderStyle::Points, 1., 0x00FF00, 2.), side(BorderStyle::Dashed, 1.5, 0, 2.), side(BorderStyle::Simple, 1., 0, 2.), side(BorderStyle::Simple, 6., 0, 2.)], ..plain.clone() },
        PropP {
            tabs: vec![
                TabStop { pos: 50., kind: Align::Left, decimal: false, leader: None },
                TabStop { pos: 100., kind: Align::Center, decimal: false, leader: Some('-') },
                TabStop { pos: 150., kind: Align::Right, decimal: false, leader: Some('.') },
                TabStop { pos: 200., kind: Align::Left, decimal: true, leader: Some('_') },
            ],
            ..plain.clone()
        },
    ];
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for i in 0..=v.len() {
        s = e.write(s, &format!("Texto {i}"), &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let mut p = e.start().p;
    for to in &v {
        let at = TextPos { p, i: 0 };
        let now = e.paragraph(p).unwrap().prop.clone();
        let c = ParaChange::between(&now, &PropP { style: now.style.clone(), ..to.clone() });
        e.paragraphs_with((at, at), &ParaFormat::Change(Box::new(c))).unwrap();
        p = e.neighbor(p, 1).unwrap();
    }
    let cap = DropCapSettings { lines: 3, letters: 2, distance: 6. };
    let at = TextPos { p, i: 0 };
    e.paragraph_format((at, at), &ParaChange { after: Some(9.), ..Default::default() }, Some(Some(cap))).unwrap();
    let look = |e: &Editor, tag: &str| {
        let mut p = e.start().p;
        for (i, to) in v.iter().enumerate() {
            let q = &e.paragraph(p).unwrap().prop;
            let near = |a: f32, b: f32| (a - b).abs() < 0.3;
            assert!(near(q.left, to.left) && near(q.right, to.right) && near(q.first_line, to.first_line) && near(q.before, to.before) && near(q.after, to.after), "{tag} {i}: {q:?}");
            let same_line = match (q.line_spacing, to.line_spacing) {
                (LineRule::Multiple(a), LineRule::Multiple(b)) => near(a, b),
                (LineRule::Exact(a), LineRule::Exact(b)) | (LineRule::AtLeast(a), LineRule::AtLeast(b)) => near(a, b),
                _ => false,
            };
            assert!(same_line, "{tag} {i}: {q:?}");
            let marks = |q: &PropP| (q.align, q.contextual, q.keep_next, q.keep_lines, q.page_break_before, q.widow_control, q.no_hyphenation, q.outline, q.background);
            assert_eq!(marks(q), marks(to), "{tag} {i}");
            for (a, b) in q.borders.iter().zip(&to.borders) {
                let same = match (a, b) {
                    (Some(a), Some(b)) => a.style == b.style && a.color == b.color && near(a.thickness, b.thickness) && near(a.space, b.space),
                    (a, b) => a.is_none() && b.is_none(),
                };
                assert!(same, "{tag} {i}: {a:?} {b:?}");
            }
            assert_eq!(q.tabs.len(), to.tabs.len(), "{tag} {i}");
            assert!(q.tabs.iter().zip(&to.tabs).all(|(a, b)| near(a.pos, b.pos) && a.kind == b.kind && a.decimal == b.decimal && a.leader == b.leader), "{tag} {i}: {:?}", q.tabs);
            p = e.neighbor(p, 1).unwrap();
        }
        let c = e.drop_cap_at(p).unwrap();
        assert!((c.lines, c.letters) == (3, 2) && (c.distance - 6.).abs() < 0.3, "{tag}: {c:?}");
    };
    look(&e, "changed");
    let docx = e.bytes().unwrap();
    look(&Editor::new(docx.clone()).unwrap(), "docx");
    let o = from_docx(&docx).unwrap();
    well_formed(&o.bytes);
    look(&Editor::new(to_docx(&o.bytes).unwrap().bytes).unwrap(), "odt");
}

/// LibreOffice shows the item whose number is said, not the text of the result; and in a page that
/// a table fills, the paragraph after it must not open another one.
#[test]
fn what_libreoffice_looks_at_in_rtf() {
    use document::edit::forms::{FormKind, FormValue};
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    let kind = FormKind::List { items: vec!["One".into(), "Two".into()], free: false };
    let s = e.insert_form((s, s), "list", &kind).unwrap();
    let f = e.form_at(s.0).unwrap();
    let s = e.set_form(&f, FormValue::Item(1)).unwrap();
    let v = document::mailings::Envelope { width: 623.6, height: 311.8, to: "To".into(), from: "From".into(), to_pos: (300., 150.), from_pos: (30., 30.) };
    e.insert_envelope(s, &v).unwrap();
    let r = String::from_utf8(super::to_rtf(&e.bytes().unwrap(), &mut |_, _| None).unwrap().bytes).unwrap();
    assert!(r.contains("\\ffres1\\") && r.contains("\\ffdefres1{\\*\\ffl One}{\\*\\ffl Two}"), "{r}");
    let last = &r[..r.find("\n\\sect\n").expect("a section")];
    let last = &last[last.rfind("\\pard").unwrap()..];
    assert!(last.contains("\\sl-20\\slmult0") && last.contains("\\fs2"), "{last}");
}

/// The border of a frame is in the style LibreOffice gives to all of them, and the color of a row
/// is not in its cells.
#[test]
fn frames_with_the_style_of_all_and_colored_rows() {
    let styles = r##"<style:style style:name="Frame" style:family="graphic"><style:graphic-properties fo:padding="0.15cm" fo:border="0.5pt solid #000000" fo:background-color="#eeeeee"/></style:style>"##;
    let autos = r##"<style:style style:name="fr1" style:family="graphic" style:parent-style-name="Frame"><style:graphic-properties style:horizontal-pos="right"/></style:style>
        <style:style style:name="fr2" style:family="graphic" style:parent-style-name="Frame"><style:graphic-properties fo:border="none" fo:background-color="transparent"/></style:style>
        <style:style style:name="F" style:family="table-row"><style:table-row-properties fo:background-color="#ddddff"/></style:style>
        <style:style style:name="C" style:family="table-cell"><style:table-cell-properties fo:background-color="#ff0000"/></style:style>"##;
    let frame = |s: &str| format!(r#"<text:p><draw:frame draw:style-name="{s}" text:anchor-type="paragraph" svg:width="5cm"><draw:text-box fo:min-height="1cm"><text:p>Aviso</text:p></draw:text-box></draw:frame>x</text:p>"#);
    let cell = |s: &str| format!("<table:table-cell{s}><text:p>a</text:p></table:table-cell>");
    let table = format!(r#"<table:table><table:table-column table:number-columns-repeated="2"/><table:table-row table:style-name="F">{}{}</table:table-row><table:table-row>{}{}</table:table-row></table:table>"#, cell(""), cell(r#" table:style-name="C""#), cell(""), cell(""));
    let docx = to_docx(&super::tests::odt(styles, autos, &(frame("fr1") + &frame("fr2") + &table), "")).unwrap().bytes;
    let e = Editor::new(docx).unwrap();
    let (mut boxes, mut cells) = (vec![], vec![]);
    for b in &e.doc.sections[0].blocks {
        match b {
            document::Block::Table(t) => cells.extend(t.rows.iter().flat_map(|r| &r.cells).map(|c| c.background)),
            document::Block::Paragraph(p) => boxes.extend(p.chunks.iter().filter_map(|c| match &c.content {
                document::RunContent::Object(o) => {
                    let mut d = &o.drawing;
                    while let document::Drawing::Grows(inside) = d {
                        d = inside;
                    }
                    match d {
                        document::Drawing::Rect { background, border, .. } => Some((border.is_some(), *background)),
                        d => panic!("{d:?}"),
                    }
                }
                _ => None,
            })),
        }
    }
    assert_eq!(cells, [Some(0xDDDDFF), Some(0xFF0000), None, None]);
    assert_eq!(boxes, [(true, Some(0xEEEEEE)), (false, None)]);
}

/// The lines of a text saved here end in LibreOffice where they did: not measured for the printer,
/// unless the text asked for it.
#[test]
fn letters_are_not_measured_for_the_printer() {
    let of = |b: &[u8]| {
        let s = String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("settings.xml").unwrap().to_vec()).unwrap();
        assert_eq!(s.matches("PrinterIndependentLayout").count(), 1, "{s}");
        s.split("\"PrinterIndependentLayout\" config:type=\"string\">").nth(1).unwrap().split('<').next().unwrap().to_string()
    };
    let text = odt("", "", "<text:p>a</text:p>", "");
    for (said, wanted) in [(None, "high-resolution"), (Some("high-resolution"), "high-resolution"), (Some("disabled"), "disabled")] {
        let mut q = ooxml::Package::from_bytes(text.clone()).unwrap();
        let said = said.map(|s| format!("<config:config-item config:name=\"PrinterIndependentLayout\" config:type=\"string\">{s}</config:config-item>")).unwrap_or_default();
        q.set("settings.xml", format!("<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\"><office:settings><config:config-item-set config:name=\"ooo:configuration-settings\"><config:config-item config:name=\"TabOverflow\" config:type=\"boolean\">true</config:config-item>{said}</config:config-item-set></office:settings></office:document-settings>").into_bytes());
        let mut b = q.write().unwrap();
        for _ in 0..2 {
            b = from_docx(&to_docx(&b).unwrap().bytes).unwrap().bytes;
            assert_eq!(of(&b), wanted);
        }
    }
}
