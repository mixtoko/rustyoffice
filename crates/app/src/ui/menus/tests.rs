use super::super::tests::Bench;
use super::*;
use crate::lang::{set_global, Lang};

fn bench(make: fn(&mut App)) -> Bench {
    let mut b = Bench::new();
    make(&mut b.app);
    b.wait();
    b
}
const APPS: [fn(&mut App); 4] = [App::new_document, App::new_workbook, App::new_presentation, App::new_drawing];

/// The letters of a bar are all different, and each is in the title it opens.
#[test]
fn letters() {
    for l in Lang::ALL {
        set_global(l);
        for k in KINDS {
            let v = table::bar(k);
            for (i, t) in v.iter().enumerate() {
                assert!(t.0.text().to_lowercase().contains(t.0.letter()), "{l:?} {k:?}: {} {}", t.0.text(), t.0.letter());
                assert!(v[..i].iter().all(|u| u.0.letter() != t.0.letter()), "{l:?} {k:?}: {} {}", t.0.text(), t.0.letter());
            }
        }
    }
    set_global(Lang::Es);
}

impl App {
    /// The menu of the bar that has an order, itself or in one inside it.
    pub(in crate::ui) fn menu_with(&mut self, a: Action) -> Option<Go> {
        let tops: Vec<Go> = (0..self.menus_count()).map(Go::Top).collect();
        let subs: Vec<Go> = tops.iter().flat_map(|g| self.entries_of(Action::Menus(*g))).filter_map(|c| if let Some(Action::Menus(g @ Go::Sub(..))) = c.order { Some(g) } else { None }).collect();
        tops.into_iter().chain(subs).find(|g| self.entries_of(Action::Menus(*g)).iter().any(|c| c.order == Some(a) && !c.off))
    }
}
/// In English every word of the menus has a capital, but the small ones. In the other languages
/// that is only the first, but in German and in names.
#[test]
fn the_same_capitals_in_all_the_menus() {
    const SMALL: &str = " a an the and or nor of in on at to for from by with as into per vs via not than ";
    set_global(Lang::En);
    // These say what they do.
    let examples = ["Sentence case", "tOGGLE cASE"];
    let mut wrong = vec![];
    for make in APPS {
        let mut b = bench(make);
        let mut left: Vec<Go> = (0..b.app.menus_count()).map(Go::Top).collect();
        while let Some(g) = left.pop() {
            for c in b.app.entries_of(Action::Menus(g)) {
                if let Some(Action::Menus(g @ Go::Sub(..))) = c.order {
                    left.push(g);
                }
                let t = crate::lang::tr(&c.text).trim().to_string();
                let small = |w: &str| SMALL.contains(&format!(" {w} "));
                if t.split([' ', '/']).skip(1).any(|w| w.starts_with(|c: char| c.is_ascii_lowercase()) && !small(w)) && !wrong.contains(&t) && !examples.contains(&&*t) {
                    wrong.push(t);
                }
            }
        }
    }
    set_global(Lang::Es);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// RustyOffice makes the four kinds of document at the top of the menu, whatever is open; each
/// program alone, only its own.
#[test]
fn new_ones_go_first() {
    use crate::component::Component::*;
    use crate::ui::impress::{Op, OpD};
    let new = [Action::New, Action::NewDocument, Action::Impress(Op::NewPresentation), Action::Impress(Op::Drawing(OpD::New))];
    for (make, alone) in APPS.into_iter().zip([Writer, Calc, Impress, Draw]) {
        for c in [Office, alone] {
            let mut b = Bench::new();
            b.app.suite.component = c;
            make(&mut b.app);
            b.wait();
            let v: Vec<Action> = b.app.entries_of(Action::Menus(Go::Top(0))).iter().filter_map(|c| c.order).collect();
            if c == Office {
                assert_eq!(v[..4], new, "{alone:?}");
            } else {
                assert_eq!(v[0], Action::NewCustom, "{alone:?}");
            }
            assert_eq!(v.iter().filter(|a| new.contains(a)).count(), if c == Office { 4 } else { 0 }, "{alone:?}");
        }
    }
}
/// What changes a picture is off without one chosen, in the four programs.
#[test]
fn a_picture_is_needed() {
    use super::super::dialog::{Act, Open};
    let order = Action::Dialog(Act::Open(Open::Picture));
    let mut png = std::io::Cursor::new(vec![]);
    ::image::RgbImage::from_pixel(60, 60, ::image::Rgb([200, 10, 10])).write_to(&mut png, ::image::ImageFormat::Png).unwrap();
    for make in APPS {
        let mut b = bench(make);
        let k = b.app.menus_kind();
        b.paint();
        assert_eq!(b.app.menu_with(order), None, "{k:?}: nothing chosen");
        b.app.paste_image(png.get_ref().clone());
        b.paint();
        if k == Kind::Calc {
            b.app.sheet_view().unwrap().selected = Some(0);
        }
        if k == Kind::Writer {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            let c = v.to_screen(0, v.pages[0].objects[0].bbox);
            assert!(b.app.press_layout(c[0] + c[2] / 2., c[1] + c[3] / 2., 1, Mods::default()));
        }
        assert!(b.app.menu_with(order).is_some(), "{k:?}: a picture is chosen");
    }
}
/// All that can be reached from an order that opens a menu, with its name.
fn reach(b: &mut Bench, a: Action, depth: usize, v: &mut Vec<(String, Action, bool)>) {
    for c in b.app.entries_of(a) {
        let Some(o) = c.order else { continue };
        if super::bar::is_document_cmd(Some(o)) || v.iter().any(|x| x.1 == o && !(x.2 && !c.off)) {
            continue;
        }
        v.push((c.text.clone(), o, c.off));
        if depth < 4 && opens_menu(o) && !c.off {
            reach(b, o, depth + 1, v);
        }
    }
}
/// Whatever the old menus of the bars had is in the new ones, and can be done when it could.
#[test]
fn nothing_is_lost() {
    use crate::ui::impress::{Op, OpX};
    use crate::ui::writer::Extra;
    let cells = super::calc_cells::order(super::calc_cells::CellsOp::Menu);
    let always = [Action::FileMenu, Action::Spell(spelling::Oo::Tools), Action::Help(help::Ay::Menu)];
    let writer: &[Action] = &[Action::WriterLayout(writer_layout::Am::ViewMenu), Action::InsertMenu, Action::Writer(Extra::ReviewMenu)];
    let calc: &[Action] = &[Action::Shared(shared::Cmd::ViewMenu), Action::Dialog(dialog::Act::DataMenu), cells];
    let slides: &[Action] = &[Action::Impress(Op::ViewMenu), Action::Impress(Op::InsertMenu), Action::Impress(Op::ArrangeMenu), Action::Impress(Op::LayoutMenu), Action::Impress(Op::TransitionMenu), Action::Impress(Op::AnimationMenu), Action::Impress(Op::Extra(OpX::MenuShow))];
    let in_table = |a: &mut App| {
        a.new_document();
        a.make(Action::Table(2, 2));
    };
    let mut lost = vec![];
    for (what, mut b, old) in [
        ("empty", Bench::new(), &[][..]),
        ("writer", bench(App::new_document), writer),
        ("table", bench(in_table), writer),
        ("calc", bench(App::new_workbook), calc),
        ("impress", bench(App::new_presentation), slides),
        ("draw", bench(App::new_drawing), &slides[2..4]),
    ] {
        b.paint();
        let mut before = vec![];
        for a in always.iter().chain(old) {
            reach(&mut b, *a, 0, &mut before);
        }
        let mut now = vec![];
        for i in 0..b.app.menus_count() {
            reach(&mut b, Action::Menus(Go::Top(i)), 0, &mut now);
        }
        // What stays in the bars is there.
        now.extend(b.app.areas.iter().map(|z| (String::new(), z.1, false)));
        for (s, a, off) in before {
            if !now.iter().any(|x| same(x.1, a) && (off || !x.2)) && !placed(b.app.menus_kind(), a) {
                lost.push(format!("{what}: {s} {a:?}"));
            }
        }
        assert!(now.len() > 12, "{what}: {}", now.len());
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}
/// The rows of the tables that are never found where the table says: a name badly placed.
#[test]
fn rows_have_a_source() {
    let slides = |a: &mut App| {
        a.new_presentation();
        a.make(Action::All);
    };
    let drawing = |a: &mut App| {
        a.new_drawing();
        a.make(Action::Impress(super::impress::Op::TextBox));
        a.key(Key::Char('h'), Mods::default(), Some("h"));
        a.make(Action::All);
    };
    // With the cursor in a pivot table.
    let pivot = |a: &mut App| {
        a.new_workbook();
        a.edit(|e, v| {
            let l = &mut v.workbook;
            e.write(l, 0, ["Zona", "Norte", "Sur"].iter().enumerate().map(|(f, t)| (f as u32, 5, t.to_string())).chain(["Importe", "1", "2"].iter().enumerate().map(|(f, t)| (f as u32, 6, t.to_string()))).collect())?;
            let mut d = ::spreadsheet::pivot::Definition::fresh(0, ::spreadsheet::Range::read("F1:G3").unwrap());
            d.rows = vec![0];
            d.values = vec![::spreadsheet::pivot::Data::new(1, ::spreadsheet::pivot::Function::Sum)];
            e.create_pivot(l, &d, ::spreadsheet::Target::Cell(0, 0, 0))?;
            v.go_to_cell(1, 0);
            Ok(())
        })
        .unwrap();
    };
    let mut bad = vec![];
    for (k, make) in [(Kind::Writer, vec![App::new_document as fn(&mut App), |a| { a.new_document(); a.edit_word(|e, s| e.put_cover(s, 0, &["T", "", "", ""].map(String::from))); a.make(Action::Table(2, 2)); }]), (Kind::Calc, vec![App::new_workbook, pivot]), (Kind::Impress, vec![App::new_presentation, slides]), (Kind::Draw, vec![App::new_drawing, drawing])] {
        let mut benches: Vec<Bench> = make.into_iter().map(bench).collect();
        assert!(benches.iter().all(|b| b.app.menus_kind() == k));
        for t in table::bar(k) {
            let mut lists = vec![(t.1, t.2)];
            lists.extend(t.1.iter().filter_map(|r| if let Sub(_, v, s) = *r { Some((v, s)) } else { None }));
            for (rows, from) in lists {
                let pool: Vec<Action> = benches.iter_mut().flat_map(|b| from.iter().flat_map(|s| b.app.menus_source(*s)).collect::<Vec<_>>()).filter_map(|c| c.order).collect();
                for r in rows {
                    if let Do(s, a) = *r {
                        if !pool.iter().any(|b| same(*b, a)) {
                            bad.push(format!("{k:?} {}: {s} {a:?}", t.0.text()));
                        }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

fn titles(b: &Bench) -> Vec<Go> {
    b.app.areas.iter().filter_map(|z| if let Action::Menus(g) = z.1 { Some(g) } else { None }).collect()
}
fn at(b: &Bench, a: Action) -> (f32, f32) {
    let c = b.app.areas.iter().rev().find(|z| z.1 == a).unwrap_or_else(|| panic!("{a:?}")).0;
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
/// In a narrow window what does not fit is in the «»», and works from there.
#[test]
fn narrow() {
    for l in Lang::ALL {
        set_global(l);
        for make in APPS {
            let mut b = bench(make);
            for w in [1280, 800, 700, 480, 320] {
                let mut px = vec![0; w * 600];
                b.app.menu = None;
                b.app.paint(&mut px, w, 600, 1.);
                let seen = titles(&b);
                let n = b.app.menus_count();
                assert!(b.app.areas.iter().filter(|z| matches!(z.1, Action::Menus(_))).all(|z| z.0[0] + z.0[2] <= w as f32), "{l:?} {w}");
                if w == 1280 {
                    assert_eq!(seen.len(), n as usize, "{l:?}: all fit");
                    continue;
                }
                let hidden: Vec<Go> = (0..n).map(Go::Top).filter(|g| !seen.contains(g)).collect();
                assert_eq!(seen.contains(&Go::More), !hidden.is_empty());
                if hidden.is_empty() {
                    continue;
                }
                b.app.make(Action::Menus(Go::More));
                let Some(Open { what: List::Options(v), .. }) = &b.app.menu else { panic!() };
                assert_eq!(v.iter().filter_map(|c| c.order).collect::<Vec<_>>(), hidden.iter().map(|g| Action::Menus(*g)).collect::<Vec<_>>());
                b.app.paint(&mut px, w, 600, 1.);
                let last = Action::Menus(Go::Top(n - 1));
                let (x, y) = at(&b, last);
                b.app.move_to(x, y);
                b.app.press(x, y, Mods::default(), 1);
                b.app.paint(&mut px, w, 600, 1.);
                assert!(b.app.menu.as_ref().is_some_and(|m| m.up.is_some()), "{l:?} {w}");
                at(&b, Action::Help(help::Ay::About));
            }
        }
    }
    set_global(Lang::Es);
}
#[test]
fn with_the_mouse() {
    let mut b = bench(App::new_document);
    b.paint();
    let top = |i| Action::Menus(Go::Top(i));
    b.action(top(0));
    let open = |b: &Bench| b.app.menu.as_ref().and_then(|m| m.root().top);
    assert_eq!(open(&b), Some(Go::Top(0)));
    // Over another title, it opens; back to its own title and clicking, it closes.
    let (x, y) = at(&b, top(3));
    assert!(b.app.move_to(x, y).0);
    b.paint();
    assert_eq!(open(&b), Some(Go::Top(3)));
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    b.paint();
    assert!(b.app.menu.is_none());
    // An entry with a menu inside opens it without a click, and the first one stays.
    b.action(top(6));
    let sub = b.app.areas.iter().find_map(|z| if let Action::Menus(Go::Sub(..)) = z.1 { Some(z.1) } else { None }).unwrap();
    let (x, y) = at(&b, sub);
    b.app.move_to(x, y);
    b.paint();
    assert_eq!(b.app.menu_levels.len(), 2);
    let inside = b.app.menu_levels[1].1;
    let first = b.app.menu_levels[0].1;
    // Towards it across the entries between, it stays open.
    b.app.move_to(x + 20., y + 30.);
    b.paint();
    assert_eq!(b.app.menu_levels.len(), 2);
    b.app.move_to(inside[0] + 20., inside[1] + inside[3] - 14.);
    b.paint();
    assert_eq!(b.app.menu_levels.len(), 2);
    // At the end of the first menu, it closes, and the first is still there.
    b.app.move_to(x, first[1] + first[3] - 14.);
    b.paint();
    assert_eq!((b.app.menu_levels.len(), open(&b)), (1, Some(Go::Top(6))));
    // Outside, everything closes.
    b.click(700., 500.);
    assert!(b.app.menu.is_none());
}
/// Check marks, and what cannot be done now.
#[test]
fn state_of_the_entries() {
    let mut b = bench(App::new_document);
    let mark = |b: &mut Bench, a: Action| {
        let mut v = vec![];
        for i in 0..b.app.menus_count() {
            reach(b, Action::Menus(Go::Top(i)), 0, &mut v);
        }
        v.into_iter().find(|x| x.1 == a).map(|x| (x.0.starts_with('✓'), x.2)).unwrap()
    };
    assert_eq!(mark(&mut b, Action::Undo), (false, true));
    assert_eq!(mark(&mut b, Action::Bold), (false, false));
    b.app.key(Key::Char('a'), Mods::default(), Some("a"));
    b.key(Key::Char('n'), true);
    assert_eq!(mark(&mut b, Action::Undo), (false, false));
    assert_eq!(mark(&mut b, Action::Bold), (true, false));
}
/// The names of the tables in every language: painting one, which looks it up again, leaves it
/// as it is, and those with a context have their translation.
#[test]
fn names() {
    fn all(v: &[Row], o: &mut Vec<&'static str>) {
        for r in v {
            match *r {
                Do(s, _) | Own(s, _) | Always(s, ..) => o.push(s),
                Sub(s, v, _) => {
                    o.push(s);
                    all(v, o);
                }
                _ => {}
            }
        }
    }
    let mut v = vec![];
    for t in KINDS.iter().flat_map(|k| table::bar(*k)) {
        v.push(t.0 .0);
        all(t.1, &mut v);
    }
    v.retain(|s| !s.is_empty());
    let mut bad = vec![];
    for l in Lang::ALL {
        set_global(l);
        for s in &v {
            let t = named(s);
            if crate::lang::tr(t) != t || t.contains("::") {
                bad.push(format!("{l:?}: {s}: {t} -> {}", crate::lang::tr(t)));
            }
        }
    }
    set_global(Lang::Es);
    bad.sort();
    bad.dedup();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// Find and View were missing in presentations and drawings: their orders are there and work.
#[test]
fn find_and_view_in_slides_and_drawings() {
    for drawing in [false, true] {
        let mut b = Bench::new();
        if drawing {
            b.app.new_drawing();
        } else {
            b.app.new_presentation();
        }
        b.paint();
        for a in [Action::Find, Action::Zoom(1), Action::Zoom(-1), Action::Zoom(0)] {
            assert!(b.app.menu_with(a).is_some(), "{a:?}, drawing: {drawing}");
        }
        b.app.make(Action::Impress(super::impress::Op::TextBox));
        for c in "Un gato".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.key(Key::Esc, false);
        b.key(Key::Esc, false);
        b.app.make(Action::Find);
        for c in "GATO".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
        let matches = |b: &mut Bench| b.app.slides().unwrap().extra.matches.len();
        assert_eq!(matches(&mut b), 1, "drawing: {drawing}");
        b.app.make(Action::ReplaceField);
        for c in "perro".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.make(Action::Replace(true));
        b.paint();
        assert_eq!(matches(&mut b), 0);
    }
}
