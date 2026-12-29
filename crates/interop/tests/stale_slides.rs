//! What a presentation works out (the number of a slide, how many there are, what it is called, where its
//! links, its zooms and its shows go, and the values of a chart, that are also in its workbook) after
//! any edit: it is what is there to be said, what is saved says it too, and undoing leaves it as it was.
use ooxml::chart::data;
use presentation::edit::*;
use presentation::{ClickAction, ShapeView};
use render::Fonts;

type R = Result<(), String>;
type Edit = (&'static str, fn(&mut Editor) -> R);

use interop::PNG as TINY;

fn views(e: &mut Editor, i: usize) -> Vec<ShapeView> {
    e.draw(i, &mut Fonts::default()).unwrap().1
}
fn written(e: &mut Editor, i: usize, at: [f32; 4], t: &str) -> Result<u32, String> {
    let id = e.insert_text_box(i, at)?;
    let body = views(e, i).iter().find(|s| s.id == id).and_then(|s| s.text.as_ref()).ok_or("no text")?.body;
    e.write(i, id, body, BodyPos::default(), BodyPos::default(), t, &[])?;
    Ok(id)
}
/// The words of a slide, as they are seen.
fn words(e: &mut Editor, i: usize) -> Vec<String> {
    e.draw(i, &mut Fonts::default()).unwrap().0.text().split_whitespace().map(String::from).collect()
}
/// What goes after a mark in a slide.
fn after(v: &[String], mark: &str) -> Vec<String> {
    v.iter().filter_map(|w| w.strip_prefix(mark).map(String::from)).collect()
}
/// Which slide it is, however it is called now.
fn who(e: &mut Editor, i: usize) -> Option<String> {
    let v = words(e, i);
    after(&v, "me:").into_iter().next()
}
fn place(e: &mut Editor, name: &str) -> Result<usize, String> {
    (0..e.num()).find(|i| who(e, *i).as_deref() == Some(name)).ok_or_else(|| format!("no {name}"))
}

/// Five slides that say who they are and what is worked out, with links to one another.
fn base(s: char) -> Editor {
    let mut e = Editor::blank();
    e.set_path(Some("/x/Talk.pptx"));
    e.set_author("Ada");
    for i in 0..5 {
        if i > 0 {
            e.new_slide(Some(i - 1), 1).unwrap();
        }
        e.set_slide_title(i, &format!("Title{i}")).unwrap();
        written(&mut e, i, [20., 480., 100., 20.], &format!("me:{s}{i}")).unwrap();
        let id = e.insert_text_box(i, [100., 440., 500., 30.]).unwrap();
        let mut body = 0;
        let mut z = BodyPos::default();
        for (mark, f) in [("n:", TextField::Number), (" of:", TextField::Count), (" t:", TextField::Title), (" f:", TextField::File), (" a:", TextField::Author)] {
            (body, z) = e.write(i, id, body, z, z, mark, &[]).unwrap();
            (body, z) = e.insert_field(i, id, body, z, z, f, &[]).unwrap();
        }
    }
    for i in 0..5 {
        for k in (0..5).filter(|k| *k != i) {
            let id = written(&mut e, i, [20. + 90. * k as f32, 400., 80., 20.], &format!("to:{s}{k}")).unwrap();
            e.set_click_action(i, &[id], Some(&ClickAction::Slide(k))).unwrap();
        }
    }
    let g = ooxml::chart::preset::sample(0, &["one", "two", "three"], &["a", "b", "c", "d"], &Default::default());
    let b = data::book(&data::table(&g).rows).unwrap();
    e.insert_chart(2, &g, b, &mut Fonts::default()).unwrap();
    e.add_section(0, "First", "Rest").unwrap();
    e.add_section(3, "Second", "Rest").unwrap();
    e.insert_zooms(1, &[(3, TINY.to_vec())], true).unwrap();
    e.insert_section_zooms(0, &[(3, TINY.to_vec())], true).unwrap();
    e.set_show_settings(&ShowSettings { range: ShowRange::Custom(0), custom: vec![CustomShow { name: "Short".into(), slides: vec![4, 1, 3] }], ..Default::default() }).unwrap();
    e
}

const EDITS: &[Edit] = &[
    ("the first one to the end", |e| e.move_slides(&[0], e.num()).map(drop)),
    ("the last one first", |e| e.move_slides(&[e.num() - 1], 0).map(drop)),
    ("one moved", |e| { let k = place(e, "S3")?; e.move_slide(k, 1) }),
    ("two moved", |e| { let v = [place(e, "S1")?, place(e, "S4")?]; e.move_slides(&v, 0).map(drop) }),
    ("one deleted", |e| { let k = place(e, "S1")?; e.delete_slide(k) }),
    ("the one with links deleted", |e| { let k = place(e, "S3")?; e.delete_slide(k) }),
    ("two deleted", |e| { let v = [place(e, "S0")?, place(e, "S4")?]; e.delete_slides(&v) }),
    ("one copied", |e| { let k = place(e, "S2")?; e.duplicate_slides(&[k]).map(drop) }),
    ("two copied", |e| { let v = [place(e, "S1")?, place(e, "S3")?]; e.duplicate_slides(&v).map(drop) }),
    ("a new one first", |e| e.new_slide(None, 0).map(drop)),
    ("a new one in the middle", |e| e.new_slide(Some(e.num() / 2), 1).map(drop)),
    ("another title", |e| { let k = place(e, "S2")?; e.set_slide_title(k, "Changed") }),
    ("a name", |e| { let k = place(e, "S4")?; e.poner_nombre_pagina(k, "Named") }),
    ("another file", |e| { e.set_path(Some("/y/Other.pptx")); Ok(()) }),
    ("another author", |e| { e.set_author("Grace"); Ok(()) }),
    ("sections moved", |e| { let k = place(e, "S3")?; e.move_section(k, true).map(drop) }),
    ("a section less", |e| { let k = place(e, "S3")?; let k = e.section_of(k).start; e.remove_section(k) }),
    ("those of another", |e| {
        let mut other = base('X');
        e.import_slides(&mut other, &[1, 3], 1, false).map(drop)
    }),
    ("one of another, without the one its zoom goes to", |e| {
        let mut other = base('X');
        e.import_slides(&mut other, &[1], 2, true).map(drop)
    }),
    ("a chart changed", |e| {
        let all: Vec<(usize, u32)> = charts(e);
        let (i, id) = *all.last().ok_or("no chart")?;
        let g = e.chart(i, id, &mut Fonts::default()).ok_or("no chart")?.0;
        let mut t = data::table(&g);
        t.rows[1][1] = data::Value::Number(1234.);
        let mut g = g;
        data::apply(&mut g, &t, data::SHEET);
        let b = data::book(&t.rows).map_err(|e| e.to_string())?;
        e.set_chart(i, id, &g, Some(b), &mut Fonts::default())
    }),
    ("undone", |e| { e.undo(false); Ok(()) }),
    ("done again", |e| { e.undo(true); Ok(()) }),
];

fn charts(e: &mut Editor) -> Vec<(usize, u32)> {
    let mut v = vec![];
    for i in 0..e.num() {
        let ids: Vec<u32> = views(e, i).iter().map(|s| s.id).collect();
        v.extend(ids.into_iter().filter(|id| e.is_chart(i, *id)).map(|id| (i, id)));
    }
    v
}
fn title(e: &mut Editor, i: usize) -> String {
    let body = views(e, i).iter().find(|s| s.placeholder.as_ref().is_some_and(|p| format!("{p:?}").to_lowercase().contains("title"))).and_then(|s| s.text.as_ref()).map(|t| t.body);
    body.map(|b| e.logical(i, b, 0)).unwrap_or_default()
}
/// What is not true of what the slides show.
fn untrue(e: &mut Editor, file: &str, author: &str, copied: bool) -> Vec<String> {
    let mut o = vec![];
    let all: Vec<Option<String>> = (0..e.num()).map(|i| who(e, i)).collect();
    for i in 0..all.len() {
        let Some(me) = all[i].clone() else { continue };
        let v = words(e, i);
        let title = e.nombre_pagina(i).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| title(e, i));
        for (mark, wanted) in [("n:", (i + 1).to_string()), ("of:", all.len().to_string()), ("t:", title), ("f:", file.into()), ("a:", author.into())] {
            let said = after(&v, mark);
            if said != [wanted.clone()] {
                o.push(format!("{me} says {mark}{said:?}, not {wanted}"));
            }
        }
        for s in views(e, i) {
            let Some(b) = &s.text else { continue };
            let t = e.logical(i, b.body, 0);
            let Some(to) = t.strip_prefix("to:") else { continue };
            let goes = match e.click_action(i, s.id) {
                Some(ClickAction::Slide(k)) => all.get(k).cloned().flatten(),
                _ => None,
            };
            let there = all.iter().flatten().any(|x| x == to);
            // A copy of the one it went to is another one.
            if goes.as_deref() != Some(to).filter(|_| there) && !(copied && goes.is_none()) {
                o.push(format!("{me} goes to {goes:?}, not {to}"));
            }
        }
        for z in e.zooms(i) {
            let to = all[z.slides.start].clone();
            if me.ends_with('1') && to != Some(me.replace('1', "3")) {
                o.push(format!("the zoom of {me} goes to {to:?}"));
            }
        }
    }
    for c in &e.show_settings().custom {
        let v: Vec<String> = c.slides.iter().map(|k| all.get(*k).cloned().flatten().unwrap_or("?".into())).collect();
        let there: Vec<&str> = ["S4", "S1", "S3"].into_iter().filter(|s| v.iter().any(|x| x == s)).collect();
        if v != there {
            o.push(format!("the show is {v:?}"));
        }
    }
    for (i, id) in charts(e) {
        let Some((g, Some(b))) = e.chart(i, id, &mut Fonts::default()) else {
            o.push(format!("a chart without its workbook in {i}"));
            continue;
        };
        if data::book(&data::table(&g).rows).unwrap() != b {
            o.push(format!("the chart in {i} does not say what its workbook says"));
        }
    }
    o
}
/// What the saved file has written in the fields of its slides, which is all that PowerPoint shows of some.
fn saved(b: &[u8]) -> Vec<Vec<(String, String)>> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let p = q.primary().unwrap();
    let (x, rels) = (q.xml(&p).unwrap(), q.relationships(&p));
    let parts: Vec<String> = x.child("sldIdLst").into_iter().flat_map(|l| l.all_items("sldId")).map(|s| rels[s.rel("id").unwrap()].target.clone()).collect();
    parts.iter().map(|p| {
        let mut v = vec![];
        q.xml(p).unwrap().walk(&mut |f| if f.is("fld") {
            v.push((f.attr("type").unwrap().to_string(), f.child("t").map_or(String::new(), |t| t.text.clone())));
        });
        v
    }).collect()
}
fn stale(e: &mut Editor, b: &[u8]) -> Vec<String> {
    let mut o = vec![];
    for (i, v) in saved(b).into_iter().enumerate() {
        let w = words(e, i);
        for (kind, mark) in [("slidecount", "of:"), ("slidename", "t:"), ("file3", "f:"), ("author", "a:")] {
            let had: Vec<String> = v.iter().filter(|x| x.0 == kind).map(|x| x.1.clone()).collect();
            if had != after(&w, mark) {
                o.push(format!("slide {} has {kind} {had:?} saved and shows {:?}", i + 1, after(&w, mark)));
            }
        }
    }
    o
}
/// All that is seen of it, and where it goes.
fn seen(e: &mut Editor) -> Vec<String> {
    let mut o = vec![];
    for i in 0..e.num() {
        let w = words(e, i).join(" ");
        // A zoom whose section is gone is saved as a picture with a link.
        let ids: Vec<u32> = views(e, i).iter().filter(|s| s.text.is_some()).map(|s| s.id).collect();
        let links: Vec<_> = ids.into_iter().filter_map(|id| e.click_action(i, id)).collect();
        o.push(format!("{i}: {w} {links:?} {:?}", e.zooms(i).iter().map(|z| z.slides.clone()).collect::<Vec<_>>()));
    }
    let shows = e.show_settings().custom.into_iter().map(|c| c.slides).collect::<Vec<_>>();
    o.push(format!("{:?} {shows:?}", e.sections()));
    o
}

fn wrong_after(b: &[u8], name: &str, edits: &[&Edit]) -> Vec<String> {
    let mut e = Editor::new(b.to_vec()).unwrap();
    e.set_path(Some("/x/Talk.pptx"));
    e.set_author("Ada");
    let first = seen(&mut e);
    let (mut file, mut author, mut undoes) = ("Talk.pptx", "Ada", false);
    for (n, f) in edits {
        let _ = f(&mut e);
        match *n {
            "another file" => file = "Other.pptx",
            "another author" => author = "Grace",
            "undone" | "done again" => undoes = true,
            _ => {}
        }
    }
    let copied = edits.iter().any(|x| x.0.contains("copied") || x.0.contains("of another"));
    let mut bad = vec![];
    let mut say = |when: &str, v: Vec<String>| bad.extend(v.into_iter().take(4).map(|x| format!("{name}: {when}{x}")));
    say("", untrue(&mut e, file, author, copied));
    let now = seen(&mut e);
    let b = e.bytes().unwrap();
    say("saved, ", stale(&mut e, &b));
    let differs = |a: &[String], b: &[String]| if a == b { vec![] } else { vec![a.iter().zip(b).find(|(a, b)| a != b).map_or("other slides".to_string(), |(a, b)| format!("{a}\n    not {b}"))] };
    let mut again = Editor::new(b.clone()).unwrap();
    again.set_path(Some("/x/".to_string() + file).as_deref());
    again.set_author(author);
    say("opened again, ", differs(&seen(&mut again), &now));
    let o = odf::slides::from_pptx(&b).unwrap();
    let b = odf::slides::to_pptx(&o.bytes).unwrap().bytes;
    let mut odp = Editor::new(b).unwrap();
    odp.set_path(Some("/x/".to_string() + file).as_deref());
    odp.set_author(author);
    say("as ODP, ", untrue(&mut odp, file, author, copied));
    if !undoes {
        while e.undo(false) {}
        e.set_path(Some("/x/Talk.pptx"));
        e.set_author("Ada");
        say("undone, ", differs(&seen(&mut e), &first));
        while e.undo(true) {}
        e.set_path(Some("/x/".to_string() + file).as_deref());
        e.set_author(author);
        say("done again, ", differs(&seen(&mut e), &now));
        let b = e.bytes().unwrap();
        say("done again and saved, ", stale(&mut e, &b));
    }
    bad
}

#[test]
fn what_is_worked_out_is_right_after_any_edit() {
    let b = base('S').bytes().unwrap();
    let bad: Vec<String> = EDITS.iter().flat_map(|x| wrong_after(&b, x.0, &[x])).collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// The same after several, at random: `STALE=500` for more of them.
#[test]
fn and_after_several() {
    let b = base('S').bytes().unwrap();
    let n: u64 = std::env::var("STALE").ok().and_then(|n| n.parse().ok()).unwrap_or(12);
    let mut bad = vec![];
    for k in 0..n {
        let mut x = k.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |m: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 20) as usize % m
        };
        let v: Vec<&Edit> = (0..2 + next(4)).map(|_| &EDITS[next(EDITS.len())]).collect();
        let name = v.iter().map(|x| x.0).collect::<Vec<_>>().join(" + ");
        bad.extend(wrong_after(&b, &format!("{k}: {name}"), &v));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
