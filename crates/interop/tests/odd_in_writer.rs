//! Unusual texts in every place of a document where somebody writes or brings something: what is taken can be saved
//! as DOCX and as ODT, and is read again.
use document::edit::forms::{FormKind, FormValue};
use document::edit::*;
use document::merge::{Data, Template};
use document::*;

type Act = fn(&mut Editor, Selection, &str) -> Result<(), String>;

fn shape(kind: ShapeKind, text: &str) -> NewShape {
    NewShape { kind, fill: Some(0xFFCC00), shape_outline: None, text: text.into(), width: 120., height: 60., x: Some(200.), y: 10. }
}
fn drawing(e: &Editor) -> Result<u32, String> {
    let mut v = None;
    all_paragraphs(&e.doc, &mut |q| {
        let mut i = 0;
        for t in &q.chunks {
            if let RunContent::Object(_) = &t.content {
                v = v.or(e.object_at(TextPos { p: q.id, i }));
            }
            i += t.content.len() as u32;
        }
    });
    v.ok_or_else(|| "no drawing".into())
}
fn whole(e: &Editor, s: Selection) -> Selection {
    (TextPos { i: 0, ..s.1 }, TextPos { i: e.len(s.1.p), ..s.1 })
}
fn zones(t: &str) -> HeaderText {
    HeaderText { zones: [t.into(), String::new(), t.into()], more: false }
}
fn chart(t: &str) -> Result<(ooxml::chart::Chart, Vec<u8>), String> {
    let mut g = ooxml::chart::preset::sample(0, &[t, "b", "c"], &["a", t, "c", "d"], &Default::default());
    g.title = Some(t.into());
    let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).map_err(|e| e.to_string())?;
    Ok((g, b))
}
fn escaped(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

const PLACES: &[(&str, Act)] = &[
    ("typed", |e, s, t| e.write(s, t, &[]).map(drop)),
    ("pasted", |e, s, t| e.paste_text(s, t).map(drop)),
    ("pasted page", |e, s, t| {
        let t = escaped(t);
        e.paste_html(s, &format!("<h1>{t}</h1><p title=\"{t}\">{t}<b>{t}</b> <a href=\"https://e.org/{t}\">{t}</a></p><ul><li>{t}</ul><table><tr><td>{t}<td>b</table><pre>{t}</pre>")).map(drop)
    }),
    ("pasted page as it is", |e, s, t| {
        let t = t.chars().filter(|c| *c != '\0').collect::<String>();
        e.paste_html_as(s, &format!("<p>{t}</p>{t}<table><tr><td>{t}"), true).map(drop)
    }),
    ("with changes", |e, s, t| {
        e.doc.track_changes = true;
        let s = e.write(s, t, &[])?;
        let s = e.write(whole(e, s), "b", &[])?;
        e.write(s, t, &[]).map(drop)
    }),
    ("table", |e, s, t| {
        let s = e.insert_table(s, 2, 2)?;
        let s = e.write(s, t, &[])?;
        let s = e.adjacent_cell(s.1, 1)?;
        e.paste_text(s, t).map(drop)
    }),
    ("text to table", |e, s, t| {
        let s = e.write(s, &format!("{t};b"), &[])?;
        e.text_to_table(whole(e, s), ";", false).map(drop)
    }),
    ("header", |e, s, t| {
        let s = e.set_header_text(s, false, &zones(t))?;
        e.set_header_text(s, true, &zones(t)).map(drop)
    }),
    ("footnote", |e, s, t| {
        let n = e.insert_note(s, false)?;
        e.write(n, t, &[]).map(drop)
    }),
    ("endnote", |e, s, t| {
        let n = e.insert_note(s, true)?;
        e.paste_text(n, t).map(drop)
    }),
    ("signs of notes", |e, s, t| {
        let s = e.insert_note(s, false)?;
        e.set_note_signs(s, false, &[t.into(), ")".into()]).map(drop)
    }),
    ("comment", |e, s, t| {
        let s = e.set_comment(whole(e, s), t)?;
        let s = e.reply(s, 0, t)?;
        e.edit_comment(s, 0, &format!("b{t}")).map(drop)
    }),
    ("shape", |e, s, t| {
        let s = e.insert_shape(s, &shape(ShapeKind::Ellipse, t))?;
        let id = drawing(e)?;
        let s = e.set_shape_text(s, id, &format!("{t}b"))?;
        let s = e.describe_object(s, id, Some(t), t)?;
        e.rename_object(s, id, t).map(drop)
    }),
    ("text box", |e, s, t| e.insert_shape(s, &shape(ShapeKind::TextBox, t)).map(drop)),
    ("wordart", |e, s, t| e.insert_fontwork(s, &NewFontwork { preset: "textWave1".into(), text: t.into(), fill: (1, 2), outline: None, shadow: false, size: 36., width: 200., height: 80., x: None, y: 0. }).map(drop)),
    ("watermark", |e, s, t| e.watermark(s, Some(&Watermark { text: t.into(), font: t.into(), color: 1, opacity: 0.5, diagonal: true })).map(drop)),
    ("chart", |e, s, t| {
        let (g, b) = chart(t)?;
        e.insert_chart(s, &g, b).map(drop)
    }),
    ("equation", |e, s, t| e.insert_equation(s, &equations::syntax::read(&t.chars().take(300).collect::<String>())).map(drop)),
    ("link", |e, s, t| {
        let s = e.set_link(s, "https://e.org/", t)?;
        e.write((s.1, s.1), t, &[]).map(drop)
    }),
    ("where a link goes", |e, s, t| e.set_link(s, &format!("https://e.org/{t}"), "b").map(drop)),
    ("file link", |e, s, t| e.set_file_link(s, t, t).map(drop)),
    ("bookmark", |e, s, t| {
        let s = e.set_bookmark(s, t)?;
        e.set_link(s, &format!("#{t}"), "b").map(drop)
    }),
    ("style", |e, s, t| {
        let (s, id) = e.new_style(s, t, false)?;
        let s = e.paragraphs_with(s, &ParaFormat::Style(id))?;
        let (s, id) = e.new_style(s, &format!("{t}b"), true)?;
        e.char_style(whole(e, s), Some(&id)).map(drop)
    }),
    ("font", |e, s, t| e.format_value(whole(e, s), &[CharFormat::Font(t.into())]).map(drop)),
    ("upper case", |e, s, t| {
        let s = e.write(s, t, &[])?;
        e.letter_case(whole(e, s), Some(LetterCase::Upper)).map(drop)
    }),
    ("caption", |e, s, t| {
        let s = e.insert_caption(s, t, t)?;
        e.insert_table_of_figures((s.1, s.1), t, t, &|_| Some(1)).map(drop)
    }),
    ("contents", |e, s, t| {
        let s = e.write(s, t, &[])?;
        let k = e.styles().into_iter().find(|x| x.0.to_lowercase().contains("heading")).ok_or("no heading")?.0;
        let s = e.paragraphs_with(s, &ParaFormat::Style(k))?;
        let end = e.end_of(s.1.p);
        let s = e.split((end, end))?;
        e.put_toc(s, &TocOptions { title: t.into(), ..Default::default() }, &|_| Some(2)).map(drop)
    }),
    ("index", |e, s, t| {
        let s = e.insert_index_entry(s, t, t)?;
        let s = e.split(s)?;
        e.insert_alphabetical_index(s, t, true, &|_| Some(2)).map(drop)
    }),
    ("bibliography", |e, s, t| {
        let mut x = Source { tag: "a".into(), kind: "Book".into(), title: t.into(), year: t.into(), container: t.into(), ..Default::default() };
        ooxml::bibliography::set_authors(&mut x, t);
        let s = e.set_source(s, &x)?;
        let s = e.insert_citation(s, &Citation { items: vec![("a".into(), t.into())] })?;
        let s = e.split((s.1, s.1))?;
        e.insert_bibliography(s, t).map(drop)
    }),
    ("named section", |e, s, t| e.insert_named_section(s, &NamedSection { name: t.into(), ..Default::default() }).map(drop)),
    ("form", |e, s, t| {
        let s = e.insert_form(s, t, &FormKind::Text)?;
        let f = e.form_at(s.0).ok_or("no form")?;
        e.set_form(&f, FormValue::Text(t.into())).map(drop)
    }),
    ("form list", |e, s, t| {
        let s = e.insert_form(s, t, &FormKind::List { items: vec!["a".into(), t.into()], free: true })?;
        let f = e.form_at(s.0).ok_or("no form")?;
        e.set_form(&f, FormValue::Item(1)).map(drop)
    }),
    ("form date", |e, s, t| {
        let s = e.insert_form(s, "a", &FormKind::Date { picture: t.into(), language: "es-ES".into() })?;
        let f = e.form_at(s.0).ok_or("no form")?;
        e.set_form(&f, FormValue::Date(20_808)).map(drop)
    }),
    ("date", |e, s, t| e.insert_date(s, t, "es-ES", true).map(drop)),
    ("own field", |e, s, t| {
        let s = e.insert_named(s, Named::Field, "a", Some(t))?;
        e.insert_named((s.1, s.1), Named::Property, "b", Some(t)).map(drop)
    }),
    ("name of an own field", |e, s, t| e.insert_named(s, Named::Field, t, Some("b")).map(drop)),
    ("merge field", |e, s, t| e.insert_merge_field(s, t).map(drop)),
    ("merged", |e, s, t| {
        let s = e.insert_merge_field(s, "a")?;
        e.write((s.1, s.1), t, &[])?;
        let b = std::mem::replace(e, Editor::blank()).bytes()?;
        let d = Data::new_ones([vec!["a".to_string()], vec![t.to_string()], vec![format!("{t}{t}")]]);
        let rows: Vec<usize> = (0..d.rows()).collect();
        *e = Editor::new(Template::from_docx(b)?.generate(&d, &rows, &mut |_| true)?)?;
        Ok(())
    }),
    ("replaced", |e, s, t| e.replace("text", t, None, s).map(drop)),
    ("searched", |e, s, t| {
        let s = e.write(s, t, &[])?;
        e.replace(t, &format!("{t}b"), None, s).map(drop)
    }),
    ("over the letters", |e, s, t| {
        let s = whole(e, s);
        e.set_ruby(s, Some(RubySettings { text: t.into(), each: false, align: Default::default(), size: 6. })).map(drop)
    }),
    ("envelope", |e, s, t| e.insert_envelope(s, &document::mailings::Envelope { width: 623.6, height: 311.8, to: t.into(), from: t.into(), to_pos: (300., 150.), from_pos: (30., 30.) }).map(drop)),
    ("cover", |e, s, t| e.put_cover(s, 1, &[t, t, t, t].map(String::from)).map(drop)),
    ("theme", |e, s, t| e.set_colors_and_fonts(s, t, [0; 12], t, t).map(drop)),
    ("signature line", |e, s, t| e.insert_signature_line(s, &ooxml::signature_line::SignatureLine { name: t.into(), title: t.into(), email: t.into(), instructions: t.into(), ..Default::default() }).map(drop)),
    ("diagram", |e, s, t| {
        use ooxml::diagram::{from_lines, Diagram, Kind};
        let (d, size) = (Diagram { kind: Kind::ALL[0], items: from_lines(&format!("a\n{t}")) }, e.diagram_room(s));
        let drawn = d.lay_out(size, 14., &mut interop::width);
        e.put_diagram(s, None, &d, &drawn, size).map(drop)
    }),
    ("formula of a table", |e, s, t| {
        let s = e.insert_table(s, 2, 2)?;
        e.insert_table_formula(s, t, Some(t)).map(drop)
    }),
    ("from Markdown", |e, _, t| {
        *e = Editor::new(plain::to_docx(format!("# {t}\n\n{t}\n\n- {t}\n\n| {t} | b |\n|---|---|\n| 1 | {t} |\n\n```\n{t}\n```\n[{t}](https://e.org/{t})").as_bytes(), plain::Format::Markdown)?.0)?;
        Ok(())
    }),
    ("from a text", |e, _, t| {
        *e = Editor::new(plain::to_docx(t.as_bytes(), plain::Format::Text)?.0)?;
        Ok(())
    }),
    ("from a page", |e, _, t| {
        *e = Editor::new(plain::to_docx(format!("<title>{t}</title><h1>{t}</h1><p>{t}<table><tr><td>{t}</table>").as_bytes(), plain::Format::Html)?.0)?;
        Ok(())
    }),
];

/// What is read in it, without what no letter draws, and with one space for each blank.
fn seen(d: &Document) -> String {
    let mut o = String::new();
    all_paragraphs(d, &mut |p| {
        o.extend(p.logical().chars().filter(|c| *c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')));
        o.push('\n');
    });
    o
}
fn same(a: &str, b: &str, what: &str) -> Result<(), String> {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.lines().filter(|l| !l.trim().is_empty()).collect(), b.lines().filter(|l| !l.trim().is_empty()).collect());
    let cut = |t: Option<&&str>| t.map(|t| t.chars().take(40).collect::<String>());
    match (0..a.len().max(b.len())).find(|i| a.get(*i) != b.get(*i)) {
        Some(i) => Err(format!("{what} says {:?}, and not {:?}", cut(b.get(i)), cut(a.get(i)))),
        None => Ok(()),
    }
}
/// Something more is written, and it is saved.
fn again(b: Vec<u8>, what: &str) -> Result<(String, Vec<u8>), String> {
    let mut e = Editor::new(b).map_err(|m| format!("{what} not read: {m}"))?;
    let t = seen(&e.doc);
    let s = e.start();
    e.write((s, s), "z", &[]).map_err(|m| format!("{what} not written in: {m}"))?;
    Ok((t, e.bytes().map_err(|m| format!("{what} not saved again: {m}"))?))
}
fn round(mut e: Editor) -> Result<(), String> {
    let was = seen(&e.doc);
    for f in [plain::Format::Text, plain::Format::Markdown, plain::Format::Html] {
        plain::from_document(&e.doc, f, None, "a");
    }
    rtf::rtf(&e.doc);
    let b = e.bytes().map_err(|m| format!("not saved: {m}"))?;
    let o = odf::text::from_docx(&b).map_err(|m| format!("not saved as ODT: {m}"))?.bytes;
    let (t, b) = again(b, "DOCX")?;
    same(&was, &t, "DOCX")?;
    odf::text::from_docx(&b).map_err(|m| format!("not saved as ODT later: {m}"))?;
    let (t, b) = again(odf::text::to_docx(&o).map_err(|m| format!("ODT not read: {m}"))?.bytes, "ODT")?;
    same(&was, &t, "ODT")?;
    odf::text::from_docx(&b).map(drop).map_err(|m| format!("not saved as ODT again: {m}"))
}

fn all_right(every: bool) {
    interop::each_odd_text(every, PLACES.iter().map(|p| p.0), &|k, t| {
        let mut e = Editor::blank();
        let s = e.start();
        let s = e.write((s, s), "Some text", &[]).unwrap();
        // What is refused at once has not been written: nothing is lost later.
        let taken = PLACES[k].1(&mut e, s, t).is_ok();
        (taken, round(e))
    });
}

#[test]
fn everywhere_in_a_document() {
    all_right(false);
}
#[test]
#[ignore = "slow"]
fn everywhere_with_the_longest_ones() {
    all_right(true);
}
