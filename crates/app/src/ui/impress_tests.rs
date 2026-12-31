use super::*;
use crate::ui::tests::Bench;

impl Bench {
    pub(in crate::ui) fn presentation() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b
    }
    fn vl(&mut self) -> &mut SlidesView {
        self.app.slides().expect("no es una presentación")
    }
    pub(in crate::ui) fn type_text(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            let k = match c {
                '\n' => Key::Enter,
                c => Key::Char(c.to_lowercase().next().unwrap()),
            };
            self.app.key(k, Mods::default(), Some(&t));
        }
        self.paint();
    }
    pub(super) fn press_key(&mut self, k: Key, ctrl: bool, shift: bool) -> Option<WindowCommand> {
        let t = if let Key::Char(c) = k { c.to_string() } else { String::new() };
        let r = self.app.key(k, Mods { ctrl, shift, alt: false }, Some(&t));
        self.paint();
        r
    }
    /// Centre of a shape on screen.
    fn center_of(&mut self, id: u32) -> (f32, f32) {
        let v = self.vl();
        let f = v.shape(id).expect("forma").clone();
        v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.))
    }
    pub(super) fn drags(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.app.move_to(a.0, a.1);
        self.app.press(a.0, a.1, Mods::default(), 1);
        for k in 1..=4 {
            let t = k as f32 / 4.;
            self.app.move_to(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            self.paint();
        }
        self.app.release(b.0, b.1);
        self.paint();
    }
    fn ids(&mut self) -> Vec<u32> {
        // The shapes become known when editing is prepared, with the first click.
        self.app.prepare_slides().unwrap();
        self.paint();
        self.vl().shapes().iter().map(|f| f.id).collect()
    }
    fn reread(&mut self) -> Editor {
        let b = self.app.tabs[self.app.current].bytes().unwrap();
        Editor::new(b).unwrap()
    }
}

#[test]
fn new_one_is_typed_and_saved() {
    let mut b = Bench::presentation();
    assert!(!b.app.tabs[0].is_modified());
    let title = b.ids()[0];
    let c = b.center_of(title);
    b.click(c.0, c.1);
    assert!(b.vl().text.is_some(), "un marcador vacío se escribe con un clic");
    b.type_text("Hola\nmundo");
    b.press_key(Key::Left, false, true);
    b.press_key(Key::Char('b'), true, false);
    b.press_key(Key::Esc, false, false);
    assert!(b.app.tabs[0].is_modified());
    // New slide with the content layout after the title slide, and duplicated.
    b.press_key(Key::Char('m'), true, false);
    assert_eq!((b.vl().num(), b.vl().current), (2, 1));
    b.press_key(Key::Char('d'), true, false);
    assert_eq!(b.vl().num(), 3);
    let mut e = b.reread();
    assert_eq!(e.num(), 3);
    let (_, f) = e.draw(0, &mut b.app.fonts).unwrap();
    let t = f.iter().find_map(|f| f.text.as_ref()).unwrap();
    assert_eq!(t.paragraphs.len(), 2);
    assert!(t.checkpoints.iter().any(|h| h.log == "mund" && !h.letter.bold) && t.checkpoints.iter().any(|h| h.log == "o" && h.letter.bold));
    // Undo steps back one at a time, and the changes mark goes away on saving.
    b.press_key(Key::Char('z'), true, false);
    assert_eq!(b.vl().num(), 2);
    b.vl().mark_saved();
    assert!(!b.app.tabs[0].is_modified());
}

#[test]
fn shapes_move_resize_copy_and_delete() {
    let mut b = Bench::presentation();
    b.app.make(Action::Impress(Op::Shape(0)));
    b.paint();
    let id = *b.vl().sel.first().expect("la forma nueva queda elegida");
    let c0 = b.vl().shape(id).unwrap().bbox;
    b.press_key(Key::Right, false, false);
    let c1 = b.vl().shape(id).unwrap().bbox;
    assert!((c1[0] - c0[0] - 72. / 25.4).abs() < 0.1 && c1[1] == c0[1]);
    // Dragging, at screen scale.
    let p = b.center_of(id);
    let k = b.vl().position.k;
    b.drags(p, (p.0 + 50., p.1 + 20.));
    let c2 = b.vl().shape(id).unwrap().bbox;
    assert!((c2[0] - c1[0] - 50. / k).abs() < 0.5 && (c2[1] - c1[1] - 20. / k).abs() < 0.5, "{c1:?} {c2:?}");
    // Bottom-right handle.
    let f = b.vl().shape(id).unwrap().clone();
    let handle = b.vl().handles(&f)[4];
    b.drags(handle, (handle.0 + 30., handle.1 + 10.));
    let c3 = b.vl().shape(id).unwrap().bbox;
    assert!((c3[2] - c2[2] - 30. / k).abs() < 0.5 && (c3[3] - c2[3] - 10. / k).abs() < 0.5 && c3[0] == c2[0]);
    // Copy and paste onto another slide.
    let Some(WindowCommand::Copy(s)) = b.press_key(Key::Char('c'), true, false) else { panic!("no copia") };
    b.press_key(Key::Char('m'), true, false);
    let before = b.ids().len();
    b.app.paste(&s);
    b.paint();
    assert_eq!(b.ids().len(), before + 1);
    let fresh = *b.vl().sel.first().unwrap();
    assert_eq!(b.vl().shape(fresh).unwrap().bbox, c3);
    // To the back, delete and undo.
    b.app.make(Action::Impress(Op::ToFront(false)));
    b.paint();
    assert_eq!(b.ids()[0], fresh);
    b.press_key(Key::Delete, false, false);
    assert_eq!(b.ids().len(), before);
    b.press_key(Key::Char('z'), true, false);
    assert_eq!(b.ids().len(), before + 1);
}

#[test]
fn thumbnails_reorder_and_hide() {
    let mut b = Bench::presentation();
    for _ in 0..2 {
        b.press_key(Key::Char('m'), true, false);
    }
    // Each one is labelled by its title.
    for i in 0..3 {
        b.vl().go_to(i).unwrap();
        b.paint();
        let id = b.ids()[0];
        let c = b.center_of(id);
        b.click(c.0, c.1);
        b.type_text(&format!("t{i}"));
        b.press_key(Key::Esc, false, false);
    }
    let s = b.vl().position;
    let mini = |i: usize| (s.panel[0] + 60., s.panel[1] + 10. + i as f32 * s.step + s.mini.1 / 2.);
    // The third one, right at the top.
    let (a, z) = (mini(2), (mini(0).0, s.panel[1] + 6.));
    b.drags(a, z);
    assert_eq!(b.vl().current, 0);
    let mut e = b.reread();
    let title = |e: &mut Editor, i: usize, f: &mut Fonts| e.draw(i, f).unwrap().1.iter().find_map(|x| x.text.as_ref().map(|t| t.checkpoints[0].log.clone())).unwrap();
    let f = &mut b.app.fonts;
    assert_eq!([title(&mut e, 0, f), title(&mut e, 1, f), title(&mut e, 2, f)], ["t2", "t0", "t1"]);
    b.app.make(Action::Impress(Op::Hide));
    assert!(b.vl().hidden(0));
    b.app.make(Action::Impress(Op::DeleteSlide));
    assert_eq!(b.vl().num(), 2);
}

#[test]
fn notes_are_typed_below() {
    let mut b = Bench::presentation();
    let n = b.vl().position.notes;
    b.click(n[0] + 40., n[1] + 20.);
    assert!(b.vl().notes_field.is_some());
    b.type_text("Recordar");
    b.press_key(Key::Enter, false, false);
    b.type_text("la cifra");
    b.press_key(Key::Esc, false, false);
    assert_eq!(b.vl().notes_of(0), "Recordar\nla cifra");
    let mut e = b.reread();
    assert_eq!(e.notes(0), "Recordar\nla cifra");
    // A new slide while they are written, which keeps them.
    let slides = b.vl().num();
    b.click(n[0] + 40., n[1] + 20.);
    b.press_key(Key::Char('m'), true, false);
    assert_eq!((b.vl().num(), b.vl().current, b.vl().notes_of(0)), (slides + 1, 1, "Recordar\nla cifra".into()));
    b.action(Action::Undo);
    // They can be hidden to gain space.
    b.action(Action::Notes);
    assert!(b.vl().position.notes[3] < 1.);
}

#[test]
fn text_with_bullets_and_levels() {
    let mut b = Bench::presentation();
    b.press_key(Key::Char('m'), true, false);
    let body = b.ids()[1];
    let c = b.center_of(body);
    // Above the buttons of an empty placeholder.
    b.click(c.0, c.1 - 60.);
    b.type_text("uno\ndos");
    b.press_key(Key::Home, false, false);
    b.press_key(Key::Tab, false, false);
    let tv = b.vl().shape(body).unwrap().text.clone().unwrap();
    assert_eq!((tv.paragraphs[0].level, tv.paragraphs[1].level), (0, 1));
    b.press_key(Key::Tab, false, true);
    let tv = b.vl().shape(body).unwrap().text.clone().unwrap();
    assert_eq!(tv.paragraphs[1].level, 0);
    b.app.make(Action::HAlign(1));
    let tv = b.vl().shape(body).unwrap().text.clone().unwrap();
    assert_eq!(tv.paragraphs[1].align, 1);
}

#[test]
fn presents_with_transitions_and_returns() {
    let mut b = Bench::new();
    b.app.new_document();
    let page_idx = |n: usize| layout::Page { width: 400., height: 300., commands: vec![Command::Rect { x: 0., y: 0., w: 400., h: 300., color: n as u32 + 1 }], ..Default::default() };
    let tr = Transition { kind: Kind::Push, dir: Direction::Left, ms: 60_000 };
    b.app.set_slides(0, presentation::Presentation { scale: Default::default(), margins: Default::default(), pages: (0..4).map(page_idx).collect(), hidden_items: vec![false, true, false, false], notes: vec!["una nota".into(); 4], notes_page: Default::default(), sections: vec![], comments: vec![], warnings: vec![], transitions: vec![tr; 4], advances: vec![], unfilled: vec![], clips: vec![], says: Default::default() });
    b.paint();
    assert_eq!(b.press_key(Key::F5, false, false), Some(WindowCommand::Fullscreen(true)));
    // Skips the hidden one and, after the last, warns before exiting.
    b.press_key(Key::Right, false, false);
    assert!(b.app.animating());
    b.app.advance_step(60_000);
    b.paint();
    assert!(!b.app.animating());
    b.press_key(Key::Right, false, false);
    assert_eq!(b.press_key(Key::Right, false, false), None);
    b.press_key(Key::Left, false, false);
    assert_eq!(b.press_key(Key::Esc, false, false), Some(WindowCommand::Fullscreen(false)));
    assert_eq!(b.vl().current, 3);
}

#[test]
fn every_transition_kind_blends_in_bounds() {
    let m0 = Map { w: 8, h: 4, px: vec![0x0000FF; 32] };
    let m1 = Map { w: 8, h: 4, px: vec![0xFF0000; 32] };
    for (tp, _) in KINDS {
        for dir in [Direction::Left, Direction::Right, Direction::Up, Direction::Down] {
            for k in [0., 0.5, 1.] {
                let mut px = vec![0u32; 32];
                let mut l = Canvas::new(&mut px, 8, 4);
                super::slides::frame(&mut l, &m0, &m1, &Transition { kind: tp, dir, ms: 100 }, k);
                if k == 1. {
                    assert!(px.iter().all(|c| *c & 0xFFFFFF == 0xFF0000), "{tp:?} {dir:?}");
                }
            }
        }
    }
}

#[test]
fn opens_edits_saves_and_asks_on_close() {
    let data = Editor::blank().bytes().unwrap();
    let tmp = testdir::TempDir::new("impress-save");
    let p = tmp.join("deck.pptx");
    std::fs::write(&p, &data).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert!(matches!(b.app.view(), Some(View::Slides(_))));
    // Opening it changes nothing.
    assert!(!b.app.tabs[0].is_modified());
    let id = b.ids()[0];
    let c = b.center_of(id);
    b.click(c.0, c.1);
    b.type_text("Guardado");
    assert!(b.app.tabs[0].is_modified());
    b.press_key(Key::Char('s'), true, false);
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    let mut e = Editor::new(std::fs::read(&p).unwrap()).unwrap();
    let (_, f) = e.draw(0, &mut b.app.fonts).unwrap();
    assert!(f.iter().any(|f| f.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|h| h.log == "Guardado"))));
    // Closing with changes asks first.
    b.type_text("!");
    b.press_key(Key::Char('w'), true, false);
    assert!(b.app.prompt.is_some());
    std::fs::remove_file(p).unwrap();
}

#[test]
fn new_one_is_saved_as_pptx() {
    let mut b = Bench::presentation();
    let Some(WindowCommand::SaveAs { name: suggested, pdf: false, .. }) = b.press_key(Key::Char('s'), true, false) else { panic!("no pide dónde") };
    assert!(suggested.ends_with(".pptx"), "{suggested}");
    let tmp = testdir::TempDir::new("impress-new");
    let path = tmp.join("new.pptx");
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Save(id, Some(path.clone())));
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    assert!(presentation::open(&path, &mut b.app.fonts, &mut |_| {}).is_ok_and(|p| p.pages.len() == 1));
    std::fs::remove_file(path).unwrap();
}

/// Blank deck whose first slide shows the title on the first click and fades in the subtitle on the second.
fn animated() -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let s = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let effect = |n: u32, id: u32, preset: u32| format!(r#"<p:par><p:cTn id="{n}" fill="hold"><p:childTnLst><p:par><p:cTn id="{}" presetID="{preset}" presetClass="entr" nodeType="clickEffect"><p:childTnLst><p:set><p:cBhvr><p:cTn id="{}" dur="1"/><p:tgtEl><p:spTgt spid="{id}"/></p:tgtEl><p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val="visible"/></p:to></p:set>{}</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>"#, n + 1, n + 2, if preset == 10 { format!(r#"<p:animEffect transition="in" filter="fade"><p:cBhvr><p:cTn id="{}" dur="500"/><p:tgtEl><p:spTgt spid="{id}"/></p:tgtEl></p:cBhvr></p:animEffect>"#, n + 9) } else { String::new() });
    let timing = format!(r#"<p:timing><p:tnLst><p:par><p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst><p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst>{}{}</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>"#, effect(3, 2, 1), effect(6, 3, 10));
    let s = s.replace("</p:sld>", &format!("{timing}</p:sld>"));
    q.set("ppt/slides/slide1.xml", s.into_bytes());
    q.write().unwrap()
}

#[test]
fn entrances_in_click_order_when_presenting() {
    let tmp = testdir::TempDir::new("impress-anim");
    let path = tmp.join("anim.pptx");
    std::fs::write(&path, animated()).unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    // Placeholders with text, so that there is something to hide.
    for i in 0..2 {
        let id = b.ids()[i];
        let c = b.center_of(id);
        b.click(c.0, c.1);
        b.type_text("algo");
        b.press_key(Key::Esc, false, false);
    }
    b.press_key(Key::Char('m'), true, false);
    b.vl().go_to(0).unwrap();
    assert_eq!(b.press_key(Key::F5, false, false), Some(WindowCommand::Fullscreen(true)));
    let n = |b: &mut Bench, c: usize| b.app.show_page(0, c).unwrap().commands.len();
    assert_eq!(b.app.show_steps(0), 2);
    assert!(n(&mut b, 0) < n(&mut b, 1) && n(&mut b, 1) < n(&mut b, 2));
    // Two clicks stay on the first slide; the second one fades.
    b.press_key(Key::Right, false, false);
    assert!(!b.app.animating());
    b.press_key(Key::Right, false, false);
    assert!(b.app.animating());
    assert_eq!(b.app.show.as_ref().map(|p| (p.i, p.click)), Some((0, 2)));
    b.press_key(Key::Right, false, false);
    assert_eq!(b.app.show.as_ref().map(|p| (p.i, p.click)), Some((1, 0)));
    // Going back shows the first slide complete.
    b.press_key(Key::Left, false, false);
    assert_eq!(b.app.show.as_ref().map(|p| (p.i, p.click)), Some((0, 2)));
    // Deleting the title drops its effect, so PowerPoint does not see a damaged file.
    b.press_key(Key::Esc, false, false);
    let id = b.ids()[0];
    b.vl().sel = vec![id];
    b.press_key(Key::Delete, false, false);
    let mut e = b.reread();
    assert_eq!(e.effects(0).len(), 1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn odp_is_edited_and_saved_as_odp() {
    let odp = odf::slides::from_pptx(&Editor::blank().bytes().unwrap()).unwrap().bytes;
    let tmp = testdir::TempDir::new("impress-odp");
    let path = tmp.join("deck.odp");
    std::fs::write(&path, odp).unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    let id = b.ids()[0];
    let c = b.center_of(id);
    b.click(c.0, c.1);
    b.type_text("Desde ODP");
    b.press_key(Key::Char('s'), true, false);
    assert!(!b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    // Still OpenDocument on disk, with the new text.
    let (pptx, _) = crate::formats::read(&path).unwrap();
    assert!(crate::formats::odf(&path).is_some());
    let mut e = Editor::new(pptx).unwrap();
    let (_, f) = e.draw(0, &mut b.app.fonts).unwrap();
    assert!(f.iter().any(|f| f.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|h| h.log.contains("ODP")))));
    std::fs::remove_file(path).unwrap();
}

/// Closed with only its title slide, the next one was another title.
#[test]
fn after_the_title_of_an_odp_goes_one_with_contents() {
    let dir = testdir::TempDir::new("impress-odp-next");
    let path = dir.join("deck.odp");
    std::fs::write(&path, odf::slides::from_pptx(&Editor::blank().bytes().unwrap()).unwrap().bytes).unwrap();
    let mut b = Bench::new();
    b.app.open(path);
    b.wait();
    b.press_key(Key::Char('m'), true, false);
    let v = b.vl();
    assert_eq!((v.num(), v.current), (2, 1));
    let e = v.editor.as_mut().unwrap();
    let k = e.layout_of(1).unwrap();
    assert_eq!(e.layouts()[k], "Título y objetos · Título y objetos");
}

/// A new presentation with three slides, the second one with notes, shown from the first.
fn in_show() -> Bench {
    let mut b = Bench::presentation();
    b.press_key(Key::Char('m'), true, false);
    b.press_key(Key::Char('m'), true, false);
    b.vl().editor.as_mut().unwrap().set_notes(1, "Recordar la cifra de ventas").unwrap();
    b.vl().go_to(0).unwrap();
    assert_eq!(b.press_key(Key::F5, false, false), Some(WindowCommand::Fullscreen(true)));
    b
}
fn pos(b: &Bench) -> Option<usize> {
    b.app.show.as_ref().map(|p| p.i)
}

#[test]
fn show_is_driven_by_keys_menu_and_number() {
    use super::slides::MENU_ROW_H;
    let mut b = in_show();
    // Black screen: the next key brings the slide back without moving.
    b.press_key(Key::Char('b'), false, false);
    assert_eq!(b.app.show.as_ref().unwrap().screen, Some(0));
    b.press_key(Key::Right, false, false);
    assert_eq!((pos(&b), b.app.show.as_ref().unwrap().screen), (Some(0), None));
    b.press_key(Key::Char('w'), false, false);
    assert_eq!(b.app.show.as_ref().unwrap().screen, Some(0xFFFFFF));
    b.press_key(Key::Char('w'), false, false);
    assert_eq!(b.app.show.as_ref().unwrap().screen, None);
    // A number and Enter jump to that slide; Home and End go to the ends.
    b.press_key(Key::Char('3'), false, false);
    assert_eq!(b.app.show.as_ref().unwrap().number, "3");
    b.press_key(Key::Enter, false, false);
    assert_eq!(pos(&b), Some(2));
    b.press_key(Key::Home, false, false);
    assert_eq!(pos(&b), Some(0));
    b.press_key(Key::End, false, false);
    assert_eq!(pos(&b), Some(2));
    // The right button opens a menu; its second item goes back.
    b.app.right_click(100., 100.);
    b.paint();
    assert!(b.app.show.as_ref().unwrap().menu.is_some());
    b.click(140., 100. + 4. + MENU_ROW_H * 1.5);
    assert_eq!(pos(&b), Some(1));
    assert!(b.app.show.as_ref().unwrap().menu.is_none());
    // "Go to slide" opens the list beside it, and a slide of it is chosen.
    b.app.right_click(100., 100.);
    b.click(140., 100. + 4. + MENU_ROW_H * 2.5);
    assert!(b.app.show.as_ref().unwrap().menu.is_some(), "the list stays open");
    b.click(100. + 270. + 40., 100. + 2. * MENU_ROW_H + 4. + MENU_ROW_H * 0.5);
    assert_eq!(pos(&b), Some(0));
    // A click advances; the laser pointer hides the system one.
    b.click(400., 300.);
    assert_eq!(pos(&b), Some(1));
    b.press_key(Key::Char('l'), false, false);
    assert!(b.app.cursor_hidden());
    // With PowerPoint's keys too: Ctrl+A is the arrow again, also after the pen.
    b.press_key(Key::Char('a'), true, false);
    assert!(!b.app.cursor_hidden());
    b.press_key(Key::Char('p'), true, false);
    b.press_key(Key::Char('l'), true, false);
    assert!(b.app.cursor_hidden() && b.app.show.as_ref().unwrap().extra.ink.tool.is_none());
    assert_eq!(b.press_key(Key::Esc, false, false), Some(WindowCommand::Fullscreen(false)));
    assert_eq!(b.vl().current, 1, "the editor stays on the last slide shown");
}

#[test]
fn presenter_console_has_clock_notes_and_thumbnails() {
    use super::slides::ShowCmd;
    use std::time::{Duration, Instant};
    let mut b = in_show();
    assert!(b.app.next_tick().is_some_and(|t| t <= Instant::now() + super::slides::CURSOR_IDLE), "only to hide the pointer");
    b.press_key(Key::Char('c'), false, false);
    assert!(b.app.show.as_ref().unwrap().console.visible);
    // While it is visible the clock ticks, at most once a second.
    let t = b.app.next_tick().unwrap();
    assert!(t <= Instant::now() + Duration::from_millis(1001), "{t:?}");
    // Its thumbnails jump to their slide.
    let z = b.app.areas.iter().find(|z| z.1 == Action::Impress(Op::SlideShow(ShowCmd::GoTo(1)))).map(|z| z.0).expect("thumbnail of slide 2");
    b.click(z[0] + z[2] / 2., z[1] + 10.);
    assert_eq!(pos(&b), Some(1));
    // Buttons: next, and the notes text size.
    let size = b.app.show.as_ref().unwrap().console.size;
    let z = b.app.areas.iter().find(|z| z.1 == Action::Impress(Op::SlideShow(ShowCmd::Char(1)))).map(|z| z.0).unwrap();
    b.click(z[0] + 4., z[1] + 4.);
    assert!(b.app.show.as_ref().unwrap().console.size > size);
    b.app.wheel(0., 120., Mods::default());
    // The timer stops while paused and starts again from zero.
    b.app.show_cmd(ShowCmd::Pause);
    let a = b.app.show.as_ref().unwrap().console.elapsed();
    std::thread::sleep(Duration::from_millis(15));
    assert_eq!(b.app.show.as_ref().unwrap().console.elapsed(), a);
    b.app.show_cmd(ShowCmd::Restart);
    assert_eq!(b.app.show.as_ref().unwrap().console.elapsed(), Duration::ZERO);
    b.app.show_cmd(ShowCmd::Pause);
    // Back to the show: no clock any more, and the pointer hides when still.
    b.press_key(Key::Char('c'), false, false);
    b.app.show.as_mut().unwrap().moved_at = Instant::now() - super::slides::CURSOR_IDLE;
    assert!(b.app.cursor_hidden() && b.app.next_tick().is_none());
    // With its own window, the show is drawn there and this one is the console.
    b.app.separate_show(true);
    let mut px = vec![0u32; 320 * 200];
    b.app.paint_separate(&mut px, 320, 200, 1.);
    assert!(px.iter().any(|p| *p == 0xFFFFFF), "the slide is drawn in the other window");
    b.paint();
    assert!(b.app.areas.iter().any(|z| z.1 == Action::Impress(Op::SlideShow(ShowCmd::Change))));
    assert!(!b.app.cursor_hidden() || b.app.show.as_ref().unwrap().separate);
}

#[test]
fn shapes_fly_wipe_or_zoom_in_and_out() {
    use presentation::animation::Effect;
    use presentation::transition::Direction;
    let mut b = Bench::presentation();
    b.app.make(Action::Impress(Op::Shape(0)));
    b.paint();
    let id = b.vl().sel[0];
    let e = b.vl().editor.as_mut().unwrap();
    e.set_effect(0, &[id], Some((Effect::FlyIn(Direction::Down), false))).unwrap();
    e.set_effect(0, &[id], Some((Effect::Zoom, true))).unwrap();
    assert_eq!(e.effects(0).len(), 2);
    b.press_key(Key::F5, false, false);
    assert_eq!(b.app.show_steps(0), 2);
    let n = |b: &mut Bench, c: usize| b.app.show_page(0, c).unwrap().commands.len();
    assert!(n(&mut b, 0) < n(&mut b, 1) && n(&mut b, 2) == n(&mut b, 0), "in after the first click, out after the second");
    b.press_key(Key::Right, false, false);
    assert!(b.app.animating(), "it flies in");
    for _ in 0..3 {
        b.paint();
    }
    b.app.advance_step(520);
    b.paint();
    assert!(!b.app.animating());
    b.press_key(Key::Right, false, false);
    assert!(b.app.animating(), "it zooms out");
    b.press_key(Key::Esc, false, false);
    // Removing the effects leaves the slide without timing.
    let e = b.vl().editor.as_mut().unwrap();
    e.set_effect(0, &[id], None).unwrap();
    assert!(e.effects(0).is_empty());
}

#[test]
fn zoom_sorter_master_and_other_layout() {
    let mut b = Bench::presentation();
    b.ids();
    let fit = b.vl().zoom();
    // Ctrl++ zooms in; the wheel then scrolls the slide instead of changing it.
    b.press_key(Key::Char('+'), true, false);
    b.press_key(Key::Char('+'), true, false);
    assert!(b.vl().zoom() > fit * 1.1);
    let l = b.vl().position.canvas;
    b.app.move_to(l[0] + l[2] / 2., l[1] + l[3] / 2.);
    b.app.wheel(0., 40., Mods::default());
    b.paint();
    assert!(b.vl().extra.scroll_off.1 > 0., "scrolls the zoomed slide");
    b.press_key(Key::Char('0'), true, false);
    assert_eq!((b.vl().zoom(), b.vl().extra.scroll_off), (fit, (0., 0.)));
    // Sorter: the third slide dragged to the front, and back with a double click.
    for _ in 0..2 {
        b.press_key(Key::Char('m'), true, false);
    }
    let vers: Vec<u64> = (0..3).map(|i| b.vl().show(i)).collect();
    b.app.make(Action::Impress(Op::Mode(1)));
    b.paint();
    assert_eq!(b.vl().extra.mode, Mode::Sorter);
    let r = b.vl().extra.grid;
    let center = |i: usize| (r.x0 + (i % r.n) as f32 * r.cw + r.cw / 2., r.y0 + (i / r.n) as f32 * r.rh + r.th / 2.);
    assert_eq!(b.vl().grid_thumb_at(center(2).0, center(2).1), Some(2));
    b.drags(center(2), (r.x0 + 2., center(0).1));
    assert_eq!(b.vl().current, 0);
    assert_eq!(b.vl().show(0), vers[2], "the third is now first");
    b.app.move_to(center(1).0, center(1).1);
    b.app.press(center(1).0, center(1).1, Mods::default(), 2);
    b.app.release(center(1).0, center(1).1);
    b.paint();
    assert_eq!((b.vl().extra.mode, b.vl().current), (Mode::Normal, 1));
    // Master view: the layout of the slide in view, then the next one; Esc stays there.
    b.app.make(Action::Impress(Op::Mode(2)));
    b.paint();
    assert_eq!(b.vl().extra.mode, Mode::Master);
    let k = b.vl().current;
    assert!(k >= presentation::edit::MASTER);
    b.press_key(Key::Down, false, false);
    assert_ne!(b.vl().current, k);
    b.press_key(Key::Esc, false, false);
    assert_eq!(b.vl().extra.mode, Mode::Master);
    b.app.make(Action::Impress(Op::Mode(0)));
    b.paint();
    assert_eq!((b.vl().extra.mode, b.vl().current), (Mode::Normal, 1));
    // Another layout for the slide in view.
    b.vl().go_to(0).unwrap();
    let n = b.vl().editor.as_ref().unwrap().layouts().len();
    let before = b.vl().editor.as_mut().unwrap().layout_of(0);
    let other = (0..n).find(|k| Some(*k) != before).unwrap();
    b.app.make(Action::Impress(Op::Layout(other as u8)));
    assert_eq!(b.vl().editor.as_mut().unwrap().layout_of(0), Some(other));
    assert!(b.reread().num() == 3);
}

#[test]
fn tab_in_a_title_is_a_tab() {
    let mut b = Bench::presentation();
    b.ids();
    let id = b.vl().shapes().iter().find(|f| matches!(f.placeholder.as_deref(), Some("title" | "ctrTitle"))).unwrap().id;
    b.vl().write_to(id, None, Default::default());
    b.type_text("One");
    b.press_key(Key::Enter, false, false);
    b.press_key(Key::Tab, false, false);
    b.type_text("Two");
    b.paint();
    let tv = b.vl().current_text_view().unwrap().clone();
    assert!(tv.paragraphs.iter().all(|p| p.level == 0), "{:?}", tv.paragraphs);
    let i = b.vl().current;
    assert_eq!(b.vl().editor.as_mut().unwrap().logical(i, tv.body, 1), "\tTwo");
}

#[test]
fn table_cells_are_typed() {
    let mut b = Bench::presentation();
    b.ids();
    b.app.make(Action::Table(2, 2));
    b.paint();
    let t = *b.vl().sel.first().unwrap();
    let cell = |b: &mut Bench, k: usize| {
        let c = b.vl().shape(t).unwrap().cells[k].bbox;
        b.vl().to_screen(None, (c[0] + c[2] / 2., c[1] + c[3] / 2.))
    };
    // A click on the chosen table writes in the cell under it.
    let p = cell(&mut b, 1);
    b.click(p.0, p.1);
    assert_eq!(b.vl().current_cell(), Some((0, 1)));
    b.type_text("b");
    b.press_key(Key::Tab, false, false);
    assert_eq!(b.vl().current_cell(), Some((1, 0)));
    b.type_text("c");
    b.press_key(Key::Tab, false, true);
    assert_eq!(b.vl().current_cell(), Some((0, 1)), "Shift+Tab goes back");
    // Tab in the last cell adds a row.
    let p = cell(&mut b, 3);
    b.click(p.0, p.1);
    b.type_text("d");
    b.press_key(Key::Tab, false, false);
    assert_eq!(b.vl().current_cell(), Some((2, 0)));
    b.type_text("e");
    b.app.make(Action::Impress(Op::Table(4)));
    b.paint();
    assert_eq!(b.vl().shape(t).unwrap().cells.len(), 9);
    assert_eq!(b.vl().current_cell(), Some((2, 0)), "it goes on where it was");
    // The new, empty column goes again.
    let p = cell(&mut b, 1);
    b.app.right_click(p.0, p.1);
    b.app.menu = None;
    b.app.make(Action::Impress(Op::Table(5)));
    b.paint();
    assert_eq!(b.vl().shape(t).unwrap().cells.len(), 6);
    let mut e = b.reread();
    let (_, f) = e.draw(0, &mut b.app.fonts).unwrap();
    let texts: Vec<String> = f.iter().find(|x| !x.cells.is_empty()).unwrap().cells.iter().map(|c| c.text.checkpoints.iter().map(|h| h.log.clone()).collect()).collect();
    assert_eq!(texts, ["", "b", "c", "d", "e", ""]);
}

#[test]
fn rotate_group_animate_and_export() {
    let mut b = Bench::presentation();
    b.ids();
    b.app.make(Action::Impress(Op::Shape(0)));
    b.paint();
    let a = *b.vl().sel.first().unwrap();
    // The handle above the shape turns it; square angles hold.
    let f = b.vl().shape(a).unwrap().clone();
    let g = b.vl().rotation_handle(&f).expect("rotation handle");
    let c = b.center_of(a);
    b.drags(g, (c.0 + 120., c.1 + 2.));
    assert!((b.vl().shape(a).unwrap().rotation - 90.).abs() < 0.5, "{}", b.vl().shape(a).unwrap().rotation);
    b.app.make(Action::Impress(Op::Rotate(-90)));
    b.paint();
    assert!(b.vl().shape(a).unwrap().rotation.abs() < 0.01);
    // Two shapes grouped and ungrouped.
    b.app.make(Action::Impress(Op::Shape(1)));
    b.paint();
    let z = *b.vl().sel.first().unwrap();
    b.vl().sel = vec![a, z];
    let before = b.ids().len();
    b.app.make(Action::Impress(Op::Group));
    b.paint();
    assert_eq!(b.ids().len(), before - 1);
    b.app.make(Action::Impress(Op::Ungroup));
    b.paint();
    assert_eq!(b.ids().len(), before);
    // An entrance and an exit, shown as numbered marks while editing.
    let ids = b.vl().sel.clone();
    b.vl().sel = vec![ids[0]];
    b.app.make(Action::Impress(Op::Effect(2, false)));
    b.vl().sel = vec![ids[1]];
    b.app.make(Action::Impress(Op::Effect(4, true)));
    b.paint();
    assert_eq!(b.vl().visible_effects(), [(ids[0], 0, false), (ids[1], 1, true)]);
    b.app.make(Action::Impress(Op::Effect(more::REMOVE, false)));
    assert_eq!(b.vl().visible_effects().len(), 1);
    // The slide as a PNG.
    let Some(WindowCommand::SaveAs { name, .. }) = b.export_png(false) else { panic!("asks where") };
    assert!(name.ends_with("-1.png"), "{name}");
    let tmp = testdir::TempDir::new("impress-png");
    let path = tmp.join("slide.png");
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Save(id, Some(path.clone())));
    let (w, h) = image::image_dimensions(&path).unwrap();
    assert_eq!((w, h), (1920, 1080));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn find_by_format() {
    let mut b = Bench::presentation();
    let id = b.ids()[0];
    let c = b.center_of(id);
    b.click(c.0, c.1);
    b.type_text("Un ");
    b.app.make(Action::Bold);
    b.type_text("gato y otro");
    b.app.make(Action::Bold);
    b.type_text(" gato");
    b.press_key(Key::Esc, false, false);
    b.press_key(Key::Esc, false, false);
    b.app.shared.format = search::Format { bold: Some(true), ..Default::default() };
    for (what, n) in [("gato", 1), ("", 1), ("Un", 0), ("o y o", 1)] {
        b.app.query = Some(crate::text_field::TextField::new(what));
        b.app.find_again();
        let v: Vec<_> = b.vl().extra.matches.iter().map(|m| (m.from.i, m.until.i)).collect();
        assert_eq!(v.len(), n, "{what}: {v:?}");
        if what.is_empty() {
            assert_eq!(v, [(3, 14)]);
        }
    }
}

#[test]
fn find_and_replace_in_all_slides() {
    let mut b = Bench::presentation();
    for i in 0..2 {
        if i > 0 {
            b.press_key(Key::Char('m'), true, false);
        }
        let id = b.ids()[0];
        let c = b.center_of(id);
        b.click(c.0, c.1);
        b.type_text("Un gato");
        b.press_key(Key::Esc, false, false);
        b.press_key(Key::Esc, false, false);
    }
    b.vl().go_to(0).unwrap();
    b.press_key(Key::Char('f'), true, false);
    for c in "GATO".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
    assert_eq!(b.vl().extra.matches.len(), 2);
    assert!(b.vl().text.as_ref().is_some_and(|t| t.anchor != t.cur), "the result is selected");
    b.press_key(Key::F3, false, false);
    assert_eq!((b.vl().extra.which, b.vl().current), (0, 0));
    b.press_key(Key::F3, false, false);
    assert_eq!((b.vl().extra.which, b.vl().current), (1, 1));
    b.app.make(Action::ReplaceField);
    for c in "perro".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.make(Action::Replace(true));
    b.paint();
    assert!(b.vl().extra.matches.is_empty());
    let mut e = b.reread();
    assert_eq!(e.find("Un perro", true).len(), 2);
}

/// One without slides is opened, exported and converted with a blank one, and it is not changed.
#[test]
fn a_presentation_without_slides() {
    let d = testdir::TempDir::new("no-slides");
    let mut q = ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
    for (part, a, b) in [("ppt/presentation.xml", "<p:sldIdLst>", "</p:sldIdLst>"), ("ppt/_rels/presentation.xml.rels", "<Relationship Id=\"rId2\"", "/>")] {
        let x = String::from_utf8(q.part(part).unwrap()).unwrap();
        let i = x.find(a).unwrap();
        let end = i + x[i..].find(b).unwrap() + b.len();
        q.set(part, format!("{}{}", &x[..i], &x[end..]).into_bytes());
    }
    let (p, bytes) = (d.join("none.pptx"), q.write().unwrap());
    std::fs::write(&p, &bytes).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert!(!b.app.tabs[0].is_modified());
    // It has the places of its layout, and it is shown.
    assert_eq!((b.ids().len(), b.vl().num()), (2, 1));
    b.press_key(Key::F5, false, false);
    assert!(b.app.show.is_some());
    b.press_key(Key::Esc, false, false);
    assert!(b.app.show.is_none() && !b.app.tabs[0].is_modified());
    for to in ["a.pdf", "a.odp", "a.pptx"] {
        crate::convert(&p, &d.join(to), to.ends_with("pdf")).unwrap();
    }
    assert!(crate::formats::read(&d.join("a.odp")).is_ok());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
    // Damaged, it is still an error.
    q.set("ppt/presentation.xml", b"<p:presentation".to_vec());
    std::fs::write(&p, q.write().unwrap()).unwrap();
    assert!(crate::convert(&p, &d.join("b.pdf"), true).is_err());
}
