//! Unusual texts in every place of a presentation and of a drawing where somebody writes: what is taken can be saved
//! as PPTX, ODP and ODG, and is read again.
use presentation::edit::*;
use presentation::ClickAction;
use render::Fonts;

type Act = fn(&mut Editor, &str) -> Result<(), String>;

const BOX: [f32; 4] = [100., 100., 200., 100.];
const P0: BodyPos = BodyPos { p: 0, i: 0 };

fn body(e: &mut Editor, id: u32) -> Result<u32, String> {
    let (_, v) = e.draw(0, &mut Fonts::default())?;
    v.iter().find(|s| s.id == id).and_then(|s| s.text.as_ref()).map(|t| t.body).ok_or_else(|| "no text".into())
}
fn text(e: &mut Editor, t: &str) -> Result<(u32, u32), String> {
    let id = e.insert_text_box(0, BOX)?;
    let b = body(e, id)?;
    Ok((id, e.write(0, id, b, P0, P0, t, &[])?.0))
}
fn chart(e: &mut Editor, t: &str) -> Result<(), String> {
    let mut g = ooxml::chart::preset::sample(0, &[t, "b", "c"], &["a", t, "c", "d"], &Default::default());
    g.title = Some(t.into());
    let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).map_err(|e| e.to_string())?;
    e.insert_chart(0, &g, b, &mut Fonts::default()).map(drop)
}

const BOTH: &[(&str, Act)] = &[
    ("typed", |e, t| text(e, t).map(drop)),
    ("over other letters", |e, t| {
        let (id, b) = text(e, "Some text")?;
        let z = e.text_end(0, b);
        let (b, _) = e.write(0, id, b, P0, z, t, &[TextFormat::Bold(true)])?;
        e.write(0, id, b, P0, P0, t, &[TextFormat::Font(t.into())]).map(drop)
    }),
    ("copied", |e, t| {
        let (id, b) = text(e, t)?;
        let z = e.text_end(0, b);
        let c = e.copy_text(0, b, P0, z)?;
        e.paste_text(0, id, b, z, z, &c, true).map(drop)
    }),
    ("upper case", |e, t| {
        let (id, b) = text(e, t)?;
        let z = e.text_end(0, b);
        e.letter_case(0, id, b, P0, z, document::edit::LetterCase::Upper).map(drop)
    }),
    ("replaced", |e, t| {
        text(e, "Some text")?;
        let h = e.find("text", false);
        e.replace(&h, t).map(drop)
    }),
    ("searched", |e, t| {
        text(e, t)?;
        let h = e.find(t, false);
        e.replace(&h, &format!("{t}b")).map(drop)
    }),
    ("bullet", |e, t| {
        let (id, b) = text(e, "Some text")?;
        e.paragraphs(0, id, b, 0, 0, ParaFormat::Sign(t.chars().next().unwrap_or('a')), &[]).map(drop)
    }),
    ("table", |e, t| {
        let c = |t: &str| NewCell { text: t.into(), align: "l", ..Default::default() };
        let id = e.insert_cells(0, &[vec![c(t), c("b")], vec![c("c"), c(t)]])?;
        let texts = e.cell_texts(0, id);
        e.write_cells(0, id, &texts.keys().map(|k| (*k, t)).collect())
    }),
    ("chart", chart),
    ("wordart", |e, t| e.insert_fontwork(0, &render::fontwork::GALLERY[3], t, BOX).map(drop)),
    ("comment", |e, t| {
        let k = e.add_comment(0, t, t, (30., 30.))?;
        e.reply_comment(0, k, t, t)?;
        e.edit_comment(0, k, &format!("b{t}"))
    }),
    ("labels", |e, t| {
        let (id, _) = text(e, "a")?;
        e.set_labels(0, id, &[t, t, t].map(String::from))
    }),
    ("link", |e, t| {
        let (id, b) = text(e, "Some text")?;
        let to = ClickAction::Web(format!("https://e.org/{t}"));
        e.link_and_tip(0, id, b, P0, BodyPos { p: 0, i: 4 }, Some(&to), Some(t))?;
        e.set_click_action_and_tip(0, &[id], Some(&to), Some(t))
    }),
    ("link to a file", |e, t| {
        let (id, _) = text(e, "Some text")?;
        e.set_click_action(0, &[id], Some(&ClickAction::File(t.into())))
    }),
    ("theme", |e, t| e.set_colors_and_fonts(t, [0; 12], t, t)),
    ("name of a master", |e, t| {
        e.ensure_masters();
        e.rename_master(MASTER, t)
    }),
    ("diagram", |e, t| {
        use ooxml::diagram::{from_lines, Diagram, Kind};
        e.put_diagram(0, None, &Diagram { kind: Kind::ALL[0], items: from_lines(&format!("a\n{t}")) }, BOX, 20., &mut Fonts::default(), None).map(drop)
    }),
    ("picture", |e, t| {
        let id = e.insert_image(0, interop::PNG.to_vec(), "png", 20, 20)?;
        e.set_labels(0, id, &[t, t, t].map(String::from))
    }),
];
const SLIDES: &[(&str, Act)] = &[
    ("titles", |e, t| {
        let (_, v) = e.draw(0, &mut Fonts::default())?;
        for id in v.iter().filter(|s| s.placeholder.is_some() && s.text.is_some()).map(|s| s.id).collect::<Vec<_>>() {
            let b = body(e, id)?;
            e.write(0, id, b, P0, P0, t, &[])?;
        }
        e.set_slide_title(0, t)
    }),
    ("notes", |e, t| {
        e.set_notes(0, t)?;
        e.type_notes(0, &format!("b{t}"))
    }),
    ("footer", |e, t| e.set_footer(&[0], &Footer { date: Some(FooterDate::Fixed(t.into())), number: true, text: Some(t.into()) }, false)),
    ("section", |e, t| {
        e.add_section(0, t, t)?;
        e.rename_section(0, &format!("b{t}"))
    }),
    ("sound", |e, t| e.set_transition_sound(&[0], Some((interop::wav(), format!("{t}.wav"))))),
    ("video", |e, t| e.insert_media(0, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", t, interop::PNG.to_vec(), (200., 120.)).map(drop)),
    ("custom show", |e, t| {
        let was = e.show_settings();
        e.set_show_settings(&ShowSettings { range: ShowRange::Custom(0), custom: vec![CustomShow { name: t.into(), slides: vec![0] }], ..was })
    }),
    ("summary", |e, t| {
        e.set_slide_title(0, "a")?;
        e.summary(&[0], t).map(drop)
    }),
];
const DRAWING: &[(&str, Act)] = &[
    ("layer", |e, t| {
        let (id, _) = text(e, "a")?;
        let mut l = e.layers();
        l.push(Layer { name: t.into(), visible: true, printable: true, locked: false, says: Default::default() });
        e.poner_capas(l)?;
        e.poner_capa(0, &[id], Some(t))
    }),
    ("page", |e, t| e.poner_nombre_pagina(0, t)),
    ("object style", |e, t| {
        let (id, _) = text(e, "a")?;
        let look = e.pick_look(0, id, None, None, None)?;
        e.set_object_style(t, 0, id, &look)?;
        e.put_object_style(0, &[id], Some(t))
    }),
];

/// Every text of the slides, without what no letter draws.
fn seen(e: &mut Editor) -> Vec<String> {
    let mut o = vec![];
    for i in 0..e.num() {
        for (slide, id) in e.bodies_in_order(i).into_iter().map(|b| (i, b.1)).collect::<Vec<_>>() {
            for l in e.lines_of(slide, id).unwrap_or_default() {
                let l: String = l.chars().filter(|c| *c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')).collect();
                if !l.trim().is_empty() {
                    o.push(l);
                }
            }
        }
        o.push(format!("notes {}", e.notes(i).chars().filter(|c| *c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}')).collect::<String>().trim_end()));
    }
    o
}
fn same(a: &[String], b: &[String], what: &str) -> Result<(), String> {
    let cut = |t: Option<&String>| t.map(|t| t.chars().take(40).collect::<String>());
    match (0..a.len().max(b.len())).find(|i| a.get(*i) != b.get(*i)) {
        Some(i) => Err(format!("{what} says {:?}, and not {:?}", cut(b.get(i)), cut(a.get(i)))),
        None => Ok(()),
    }
}
/// Something more is written, and it is saved.
fn again(b: Vec<u8>, what: &str) -> Result<(Vec<String>, Vec<u8>), String> {
    let mut e = Editor::new(b).map_err(|m| format!("{what} not read: {m}"))?;
    let t = seen(&mut e);
    text(&mut e, "z").map_err(|m| format!("{what} not written in: {m}"))?;
    Ok((t, e.bytes().map_err(|m| format!("{what} not saved again: {m}"))?))
}
fn round(mut e: Editor, drawing: bool) -> Result<(), String> {
    let (what, odf) = if drawing { ("ODG", odf::slides::from_pptx_drawing as fn(&[u8]) -> odf::ConvResult) } else { ("ODP", odf::slides::from_pptx as fn(&[u8]) -> odf::ConvResult) };
    let was = seen(&mut e);
    let b = e.bytes().map_err(|m| format!("not saved: {m}"))?;
    let o = odf(&b).map_err(|m| format!("not saved as {what}: {m}"))?.bytes;
    let (t, b) = again(b, "PPTX")?;
    same(&was, &t, "PPTX")?;
    odf(&b).map_err(|m| format!("not saved as {what} later: {m}"))?;
    let (t, b) = again(odf::slides::to_pptx(&o).map_err(|m| format!("{what} not read: {m}"))?.bytes, what)?;
    same(&was, &t, what)?;
    odf(&b).map(drop).map_err(|m| format!("not saved as {what} again: {m}"))
}
fn all_right(more: &[(&'static str, Act)], drawing: bool, every: bool) {
    let places: Vec<(&'static str, Act)> = BOTH.iter().chain(more).copied().collect();
    interop::each_odd_text(every, places.iter().map(|p| p.0), &|k, t| {
        let mut e = if drawing { Editor::blank_drawing() } else { Editor::blank() };
        let taken = places[k].1(&mut e, t).is_ok();
        (taken, round(e, drawing))
    });
}

#[test]
fn everywhere_in_a_presentation() {
    all_right(SLIDES, false, false);
}
#[test]
fn everywhere_in_a_drawing() {
    all_right(DRAWING, true, false);
}
#[test]
#[ignore = "slow"]
fn everywhere_with_the_longest_ones() {
    all_right(SLIDES, false, true);
    all_right(DRAWING, true, true);
}
/// A name of a typeface as long as a page was written in each paragraph, and the file was too big to be opened.
#[test]
fn a_typeface_with_an_endless_name() {
    let mut e = Editor::blank();
    let id = e.insert_text_box(0, BOX).unwrap();
    let b = body(&mut e, id).unwrap();
    e.write(0, id, b, P0, P0, &"a\n".repeat(3000), &[TextFormat::Font("x".repeat(200_000))]).unwrap();
    assert!(e.bytes().unwrap().len() < 200_000);
}
/// In an ODP there were only the first ten thousand lines of a text, and nothing said it.
#[test]
fn a_text_with_many_lines() {
    let mut e = Editor::blank();
    text(&mut e, &"a\n".repeat(12_000)).unwrap();
    round(e, false).unwrap();
}
