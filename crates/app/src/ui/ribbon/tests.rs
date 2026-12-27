//! What the tables of the ribbon say makes sense, and it does what it says.
use super::*;

const KINDS: [Kind; 4] = [Kind::Writer, Kind::Calc, Kind::Impress, Kind::Draw];

/// Every order that a list of the ribbon has, with its paths.
fn entries(v: &'static [Entry], f: &mut dyn FnMut(Result<Action, &'static str>)) {
    for e in v {
        match *e {
            Entry::Order(a) => f(Ok(a)),
            Entry::Bar | Entry::Named(..) | Entry::Rest(_) | Entry::All(_) => {}
            Entry::Inside(p) | Entry::Under(p) => f(Err(p)),
        }
    }
}
fn each(k: Kind, f: &mut dyn FnMut(&'static str, Result<Action, &'static str>, &'static str)) {
    for t in places::tabs(k) {
        for g in t.groups {
            let mut said = |r, s| f(t.name, r, s);
            if let Some(a) = g.corner {
                said(Ok(a), "");
            }
            for i in g.items {
                match *i {
                    Item::Big(_, s, a) | Item::Small(_, s, a) => said(Ok(a), s),
                    Item::BigList(_, s, v) | Item::SmallList(_, s, v) => entries(v, &mut |r| said(r, s)),
                    Item::Both(_, s, a, v) | Item::SmallBoth(_, s, a, v) => {
                        said(Ok(a), s);
                        entries(v, &mut |r| said(r, s));
                    }
                    Item::Two(a, b) => {
                        for m in a.iter().chain(b) {
                            match *m {
                                Mini::Icon(_, a) | Mini::Letter(a) | Mini::Combo(_, a) | Mini::Spare(_, a) => said(Ok(a), ""),
                                Mini::Named(_, s, a) => said(Ok(a), s),
                                Mini::List(_, s, v) => entries(v, &mut |r| said(r, s)),
                                Mini::Both(_, a, v) => {
                                    said(Ok(a), "");
                                    entries(v, &mut |r| said(r, ""));
                                }
                                Mini::Gap | Mini::Measure(..) => {}
                                Mini::Value(_, s, a) => said(Ok(a), s),
                            }
                        }
                    }
                    Item::Styles | Item::Gallery(..) | Item::Tables(..) | Item::Quick(_) => {}
                }
            }
        }
    }
}
/// The orders of the ribbon are of the menus, where their name, keys and state are, or at least
/// say what they do.
#[test]
fn orders_known() {
    let mut wrong = vec![];
    for k in KINDS {
        each(k, &mut |tab, r, name| match r {
            Ok(a) if name.is_empty() && menus::row_of(k, a).is_none() && access::tooltip(a).is_empty() => wrong.push(format!("{k:?} {tab}: {a:?} is not in the menus and has no name")),
            Err(p) if menus::sub_of(k, p).is_none() => wrong.push(format!("{k:?} {tab}: there is no submenu {p}")),
            _ => {}
        });
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
/// Every order of the menus is in some tab.
#[test]
fn every_order_has_a_place() {
    let mut out = vec![];
    for k in KINDS {
        for (i, j) in without_place(k) {
            let r = menus::row_at(k, i, j).row;
            out.push(format!("{k:?}, menu {}: {}", menus::title_in_spanish(k, i), if matches!(r, Row::Rest) { "what it adds at the end" } else { r.name().unwrap_or_default() }));
        }
    }
    assert!(out.is_empty(), "{} orders of the menus are only under «Más» in the ribbon. Give each a place in ui/menus/table/ribbon.rs:\n{}", out.len(), out.join("\n"));
}
/// The names of the tabs, the groups and the buttons are in every language.
#[test]
fn names_known() {
    let mut out = std::collections::BTreeSet::new();
    let mut say = |s: &'static str| {
        if !s.is_empty() && !["RustyOffice", "100%"].contains(&s) && !crate::lang::is_known(s) {
            out.insert(s);
        }
    };
    for t in KINDS.iter().flat_map(|k| places::tabs(*k)) {
        say(t.name);
        for g in t.groups {
            say(g.name);
            for i in g.items {
                match *i {
                    Item::Big(_, s, _) | Item::BigList(_, s, _) | Item::Both(_, s, ..) | Item::Small(_, s, _) | Item::SmallList(_, s, _) | Item::SmallBoth(_, s, ..) => say(s),
                    _ => {}
                }
            }
        }
    }
    assert!(out.is_empty(), "{out:?}");
}
/// Until then it is not lost: it is in «Más», in some tab that exists.
#[test]
fn nothing_lost() {
    for k in KINDS {
        for i in 1..menus::count(k) {
            let menu = menus::title_in_spanish(k, i);
            let tab = places::goes_to(k, menu);
            assert!(places::tabs(k).iter().any(|t| t.name == tab), "{k:?}: the menu {menu} goes to a tab {tab} that there is not");
        }
    }
}

fn writer() -> App {
    of(crate::component::Component::Writer)
}
fn of(c: crate::component::Component) -> App {
    in_test(true);
    let mut a = App::fresh(std::sync::Arc::new(|_| {}), false);
    a.suite.component = c;
    match c {
        crate::component::Component::Impress => a.new_presentation(),
        crate::component::Component::Calc => a.new_workbook(),
        _ => a.new_document(),
    }
    look(&mut a, 1280, 720);
    a
}
fn look(a: &mut App, w: usize, h: usize) {
    a.paint(&mut vec![0; w * h], w, h, 1.);
}
fn zone(a: &App, what: Action) -> Option<Rect> {
    a.areas.iter().rev().find(|z| z.1 == what).map(|z| z.0)
}
fn click(a: &mut App, what: Action, times: u32) {
    let c = zone(a, what).unwrap_or_else(|| panic!("{what:?} is not in view"));
    let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
    for i in 1..=times {
        a.press(x, y, Mods::default(), i);
        a.release(x, y);
    }
}
#[test]
fn buttons_do_and_show() {
    let mut a = writer();
    let on = |a: &mut App| a.appearance().is_some_and(|e| e.bold);
    assert!(!on(&mut a));
    click(&mut a, Action::Bold, 1);
    look(&mut a, 1280, 720);
    assert!(on(&mut a));
    // The menu of a button with its list.
    let list = a.areas.iter().find(|z| matches!(z.1, Action::Ribbon(Op::ListMenu(..)))).unwrap().1;
    click(&mut a, list, 1);
    assert!(a.menu.is_some(), "{list:?}");
}
/// A double click on a tab, or Ctrl+F1, folds it; then a tab shows its groups until something is done.
#[test]
fn folds() {
    let mut a = writer();
    let home = ribbon(Op::Tab(0));
    assert_eq!(a.format_height(), HEIGHT);
    click(&mut a, home, 2);
    look(&mut a, 1280, 720);
    assert_eq!(a.format_height(), 0.);
    assert!(zone(&a, Action::Bold).is_none());
    click(&mut a, home, 1);
    look(&mut a, 1280, 720);
    click(&mut a, Action::Bold, 1);
    look(&mut a, 1280, 720);
    assert!(a.appearance().unwrap().bold && zone(&a, Action::Bold).is_none());
    // Escape and a click away close it too.
    click(&mut a, home, 1);
    look(&mut a, 1280, 720);
    assert!(zone(&a, Action::Bold).is_some());
    a.key(Key::Esc, Mods::default(), None);
    look(&mut a, 1280, 720);
    assert!(zone(&a, Action::Bold).is_none());
    a.key(Key::F1, Mods { ctrl: true, ..Default::default() }, None);
    assert_eq!(a.format_height(), HEIGHT);
}
/// A window with no room folds it by itself, and a narrow one leaves groups as buttons that open.
#[test]
fn small_windows() {
    let mut a = writer();
    look(&mut a, 1000, 300);
    assert_eq!(a.format_height(), 0.);
    look(&mut a, 500, 700);
    assert_eq!(a.format_height(), HEIGHT);
    let g = a.areas.iter().find(|z| matches!(z.1, Action::Ribbon(Op::Group(_)))).unwrap().1;
    let before = a.areas.len();
    click(&mut a, g, 1);
    look(&mut a, 500, 700);
    assert!(a.areas.len() > before + 3 && a.areas.iter().all(|z| z.0[0] >= -1.), "{g:?}");
}
/// Going back to the menus, at once.
#[test]
fn chosen() {
    let mut a = writer();
    a.change_interface(false);
    look(&mut a, 1280, 720);
    assert!(!a.has_ribbon() && zone(&a, ribbon(Op::Tab(0))).is_none() && zone(&a, Action::Menus(Go::Top(1))).is_some());
    a.change_interface(true);
    look(&mut a, 1280, 720);
    assert!(zone(&a, ribbon(Op::Tab(0))).is_some());
}
#[test]
fn letters_of_the_keyboard() {
    let mut a = writer();
    let press = |a: &mut App, k: Key| {
        a.key(k, Mods::default(), None);
        look(a, 1280, 720);
    };
    // Alt alone shows them; with another key, or to change to another window, it does not.
    let alt = Mods { alt: true, ..Default::default() };
    a.modifiers(alt);
    a.key(Key::Left, alt, None);
    a.modifiers(Mods::default());
    assert!(!a.letters_shown());
    a.modifiers(alt);
    a.alt_forgotten();
    a.modifiers(Mods::default());
    assert!(!a.letters_shown());
    a.modifiers(alt);
    assert!(a.modifiers(Mods::default()));
    look(&mut a, 1280, 720);
    // «Inicio» and «Insertar» need two.
    press(&mut a, Key::Char('i'));
    press(&mut a, Key::Char('s'));
    assert_eq!(places::tabs(Kind::Writer)[a.ribbon_tab() as usize].name, "Insertar");
    // Now those of its buttons; Esc goes back to those of the tabs, and out.
    assert!(a.letters_shown());
    press(&mut a, Key::Esc);
    assert!(a.letters_shown());
    press(&mut a, Key::Esc);
    assert!(!a.letters_shown());
    // The arrows go from tab to tab, down to the buttons and back up.
    press(&mut a, Key::F10);
    press(&mut a, Key::Left);
    assert_eq!(a.access.pane, Some((access::Pane::Top, ribbon(Op::Tab(0)))));
    press(&mut a, Key::Enter);
    press(&mut a, Key::Down);
    assert_eq!(a.access.pane.map(|p| p.0), Some(access::Pane::Format));
    press(&mut a, Key::Down);
    press(&mut a, Key::Up);
    press(&mut a, Key::Up);
    assert_eq!(a.access.pane, Some((access::Pane::Top, ribbon(Op::Tab(0)))));
    press(&mut a, Key::Esc);
    assert!(a.access.pane.is_none());
}
/// No button that can be pressed is without a letter, in any tab.
#[test]
fn every_button_has_a_letter() {
    let mut a = writer();
    for t in 0..places::tabs(Kind::Writer).len() as u8 {
        if places::tabs(Kind::Writer)[t as usize].when != When::Always {
            continue;
        }
        a.make(ribbon(Op::Tab(t)));
        look(&mut a, 1280, 720);
        let l = a.ribbon.laid.take().unwrap();
        let top = TAB_HEIGHT + BAR_HEIGHT;
        let can: Vec<Rect> = l.buttons.iter().filter(|b| !b.name.is_empty()).map(|b| [b.c[0], b.c[1] + top, b.c[2], b.c[3]]).collect();
        a.ribbon.laid = Some(l);
        let tips = a.tips(true);
        for c in can {
            if a.areas.iter().any(|z| z.0 == c && z.1 != Action::MenuOff) {
                assert!(tips.iter().any(|t| t.0 == c), "tab {t}: {c:?}");
            }
        }
    }
}
#[test]
fn asked_once() {
    use crate::support::Piece;
    use crate::ui::help::Ay;
    let mut a = writer();
    in_test(false);
    (a.offer, a.warning) = (Some(false), true);
    look(&mut a, 1280, 720);
    let height = a.notice_height(1280.);
    assert!(height > 0. && a.offer == Some(true));
    // One thing at a time: the other banner is for another day.
    assert_eq!(a.areas.iter().filter(|z| matches!(z.1, Action::Help(Ay::Warning(_)))).count(), 3);
    a.make(Action::Help(Ay::Warning(Piece::Donate)));
    assert!(on() && a.offer.is_none());
    a.warning = false;
    look(&mut a, 1280, 720);
    assert!(a.has_ribbon() && a.notice_height(1280.) == 0.);
}
/// Each entry of the menus that are here in parts is in one of them, or has its own button.
#[test]
fn parts_have_everything() {
    use crate::component::Component;
    use parts::{part, Part};
    for (c, k) in [(Component::Writer, Kind::Writer), (Component::Calc, Kind::Calc)] {
        let mut a = of(c);
        let mut there = vec![];
        each(k, &mut |_, r, _| match r {
            Ok(a) => there.push(a),
            Err(p) => there.extend(menus::rows_in(k, p).into_iter().flatten().filter_map(|f| match f.row {
                Row::Do(_, a) | Row::Own(_, a) | Row::Always(_, _, a) => Some(a),
                _ => None,
            })),
        });
        for t in places::tabs(k) {
            for i in t.groups.iter().flat_map(|g| g.items) {
                if let Item::Both(_, _, _, v) | Item::SmallBoth(_, _, _, v) = i {
                    there.extend(v.iter().filter_map(|e| if let Entry::Named(_, a) = e { Some(*a) } else { None }));
                }
            }
        }
        for p in [Part::Margins, Part::Turned, Part::Paper, Part::Columns, Part::Fit] {
            a.make(part(p));
            if let Some(bar::List::Options(v)) = a.menu.take().map(|m| m.what) {
                there.extend(v.iter().filter_map(|c| c.order));
            }
        }
        // In a workbook only the page has parts.
        for m in parts::IN_PARTS.into_iter().take(if k == Kind::Calc { 1 } else { 9 }) {
            for c in a.entries_of(m).into_iter().filter(|c| c.order.is_some()) {
                let o = match c.order.unwrap() {
                    Action::Writer(writer::Extra::Columns(n)) => Action::WriterLayout(writer_layout::Am::Columns(n as u8)),
                    o => o,
                };
                assert!(there.contains(&o), "{k:?}: «{}» of {m:?} is in no button of the ribbon", c.text);
            }
        }
    }
}
#[test]
fn parts_do() {
    use crate::component::Component;
    use parts::{part, Part, Side};
    let mut a = writer();
    a.make(part(Part::Set(Side::Left, 720)));
    a.make(part(Part::Set(Side::After, 240)));
    assert_eq!((a.measure_text(Side::After), a.measure_text(Side::Before)), ("12 pt".into(), "0 pt".into()));
    a.make(part(Part::Measure(Side::After)));
    let Some(bar::List::Options(v)) = a.menu.take().map(|m| m.what) else { panic!() };
    assert_eq!(v.iter().filter(|c| c.text.starts_with("✓ ")).map(|c| c.order).collect::<Vec<_>>(), [Some(part(Part::Set(Side::After, 240)))]);
    // The designs and the size of the slides, at once.
    let mut a = of(Component::Impress);
    let before = a.slides().unwrap().sizes();
    a.make(part(Part::SlideSize(1)));
    assert!(a.dialog.is_none());
    let after = a.slides().unwrap().sizes();
    assert!(before != after && (after.0 / after.1 - 4. / 3.).abs() < 0.01, "{after:?}");
    a.make(part(Part::Design(2)));
    assert!(a.tabs[a.current].note.is_none(), "{:?}", a.tabs[a.current].note);
    assert!(a.appearance().is_some_and(|e| e.can.0));
    // The functions of a kind, in the assistant.
    let mut a = of(Component::Calc);
    a.make(part(Part::Functions(9)));
    assert!(a.dialog.is_some());
}
/// What each transition and each effect does is drawn.
#[test]
fn effects_drawn() {
    let mut a = writer();
    let paint = Paint { main: 0, accent: 1, pale: 2, paper: 3, given: None };
    for i in icons::TRANSITIONS.iter().chain(&icons::SHAPE_EFFECTS).chain(&icons::EMPHASIS) {
        let mut o = vec![];
        a.draw_icon(&mut o, i, (8., 8.), 16., &paint);
        assert!(!o.is_empty());
    }
    assert_eq!(icons::TRANSITIONS.len(), presentation::transition::KINDS.len());
    assert_eq!(icons::SHAPE_EFFECTS.len(), presentation::animation::EFFECTS.len());
    assert_eq!(icons::EMPHASIS.len(), presentation::animation::EMPHASIS.len());
}
/// The styles are shown with their letters.
#[test]
fn styles_look_like_themselves() {
    let mut a = writer();
    a.key(Key::Char('a'), Mods::default(), Some("a"));
    a.make(ribbon(Op::Tab(0)));
    look(&mut a, 1280, 720);
    let l = a.ribbon.looks.clone().expect("the styles are in view");
    assert!(l.2.len() >= 4 && l.2.iter().all(|l| l.is_some()));
    assert!(l.2[1].as_ref().unwrap().size > l.2[0].as_ref().unwrap().size, "a title is bigger than the text");
}
/// What is kept of the last frame is what would be drawn, whatever happens in between.
#[test]
fn kept_as_drawn() {
    let mut a = writer();
    let shot = |a: &mut App, e: f32| {
        let mut v = vec![0; 1280 * 720];
        a.paint(&mut v, 1280, 720, e);
        v
    };
    let steps: [&dyn Fn(&mut App); 7] = [
        &|a| _ = a.move_to(40., 90.),
        &|a| drop(a.make(Action::Bold)),
        &|a| drop(a.key(Key::Char('a'), Mods::default(), Some("a"))),
        &|a| drop(a.make(ribbon(Op::Tab(3)))),
        &|a| drop(a.make(parts::part(parts::Part::Margins))),
        &|a| a.menu = None,
        &|a| a.dark = !a.dark,
    ];
    for (i, f) in steps.iter().enumerate() {
        f(&mut a);
        for e in [1., 1.5] {
            shot(&mut a, e);
            let kept = shot(&mut a, e);
            assert!(a.ribbon.kept.is_some());
            a.ribbon.kept = None;
            assert!(kept == shot(&mut a, e), "step {i}, scale {e}");
        }
    }
}
/// What is chosen is what there is the next time, and it is not asked again.
#[test]
fn the_choice_is_there_after_starting_again() {
    let mut a = crate::settings::Settings::default();
    assert_eq!(super::offer::at_start(&a), (known(false, false), true));
    write(&mut a, true);
    assert_eq!(super::offer::at_start(&a), (known(true, false), false));
    a.set(FOLDED, "si");
    assert_eq!(super::offer::at_start(&a), (known(true, true), false));
    // Who went on with the menus was asked too.
    write(&mut a, false);
    a.set("cinta_ofrecida", "si");
    assert!(!super::offer::at_start(&a).1);
}
/// Writing in a header or a footer has its own tab, which leaves with it.
#[test]
fn the_header_brings_its_tab() {
    use parts::{part, Part};
    let mut a = writer();
    let shown = |a: &mut App| {
        look(a, 1366, 768);
        places::tabs(Kind::Writer)[a.ribbon_tab() as usize].name
    };
    a.make(ribbon(Op::Tab(1)));
    let before = shown(&mut a);
    a.make(part(Part::PageNumber(true)));
    assert_eq!(shown(&mut a), "Encabezado y pie");
    a.make(part(Part::Edge(false)));
    assert_eq!(shown(&mut a), "Encabezado y pie");
    a.make(Action::Writer(writer::Extra::ExitHeaderFooter));
    assert_eq!(shown(&mut a), before);
    // The number is at the foot of the page.
    let Some(View::Word(v)) = a.view() else { panic!() };
    assert!(!v.editing_story());
    let p = &v.pages[0];
    assert!(p.commands.iter().any(|c| matches!(c, Command::Text { y, .. } if *y > p.height * 0.8)));
    // «Página 1 de 1» too, and not in the middle of the text.
    let mut a = writer();
    a.make(part(Part::PageOf));
    assert_eq!(shown(&mut a), "Encabezado y pie");
    a.make(Action::Writer(writer::Extra::ExitHeaderFooter));
    // Asked for again, or the other way, it takes the place of the one there was.
    for k in [Part::PageNumber(true), Part::PageOf, Part::PageOf] {
        a.make(part(k));
        let Some(View::Word(v)) = a.view() else { panic!() };
        let s = v.current_selection().unwrap().1;
        let p = v.editor().unwrap().paragraph(s.p).unwrap();
        assert_eq!(p.chunks.iter().filter(|c| matches!(c.content, document::RunContent::PageNum | document::RunContent::PageCount)).count(), if k == Part::PageOf { 2 } else { 1 });
        a.make(Action::Writer(writer::Extra::ExitHeaderFooter));
    }
    let Some(View::Word(v)) = a.view() else { panic!() };
    let p = &v.pages[0];
    let at = |low: bool| p.commands.iter().filter(|c| matches!(c, Command::Text { y, .. } if (*y > p.height * 0.8) == low)).count();
    assert!(at(true) > 0 && at(false) == 0);
}
/// A list of the ribbon with only another one in it opens that one.
#[test]
fn a_list_of_one_list_opens_it() {
    let mut a = writer();
    a.make(ribbon(Op::Tab(1)));
    look(&mut a, 1366, 768);
    let mut opened = 0;
    for (g, set) in places::tabs(Kind::Writer)[1].groups.iter().enumerate() {
        for (i, _) in set.items.iter().enumerate().filter(|(_, x)| matches!(x, Item::BigList(..) | Item::SmallList(..))) {
            a.menu = None;
            a.make(ribbon(Op::ListMenu(1, g as u8, i as u8, 0)));
            let Some(m) = &a.menu else { continue };
            opened += 1;
            assert!(!matches!(&m.what, bar::List::Options(v) if v.len() == 1 && v[0].order.is_some_and(drops)), "{g} {i}");
        }
    }
    assert!(opened > 1);
}
/// The master has a tab while it is changed, and its menu opens where the pointer is.
#[test]
fn the_master_brings_its_tab() {
    let mut app = of(crate::component::Component::Impress);
    let a = &mut app;
    let shown = |a: &mut App| {
        look(a, 1366, 768);
        places::tabs(Kind::Impress)[a.ribbon_tab() as usize].name
    };
    a.make(ribbon(Op::Tab(7)));
    let before = shown(a);
    a.make(Action::Impress(impress::Op::Mode(2)));
    assert_eq!(shown(a), "Patrón");
    a.make(Action::Impress(impress::Op::Mode(0)));
    assert_eq!(shown(a), before);
}
/// One side of the paragraph is put and taken away; the others stay.
#[test]
fn borders_one_by_one() {
    use parts::{part, Part};
    let mut a = writer();
    let now = |a: &App| {
        let Some(View::Word(v)) = a.view() else { panic!() };
        let at = v.current_selection().unwrap().1.p;
        v.editor().unwrap().paragraph(at).unwrap().prop.borders.map(|b| b.is_some())
    };
    a.make(part(Part::Border(0)));
    a.make(part(Part::Border(1)));
    assert_eq!(now(&a), [true, false, true, false]);
    a.make(part(Part::Border(0)));
    assert_eq!(now(&a), [true, false, false, false]);
    a.make(part(Part::Border(5)));
    assert_eq!(now(&a), [true; 4]);
    a.make(Action::Undo);
    assert_eq!(now(&a), [true, false, false, false]);
    a.make(part(Part::Border(4)));
    assert_eq!(now(&a), [false; 4]);
}
/// In a table the borders are those of the chosen cells, or of the one with the cursor.
#[test]
fn borders_of_the_chosen_cells() {
    use document::edit::TablePart;
    use parts::{part, Part};
    let mut a = writer();
    a.make(Action::Table(2, 2));
    let now = |a: &App| {
        let Some(View::Word(v)) = a.view() else { panic!() };
        let e = v.editor().unwrap();
        let first = v.current_selection().unwrap().0.p;
        let t = e.select_cells(first, TablePart::Table).unwrap();
        let k = e.cell_block(t.0.p, t.1.p).unwrap();
        let v: Vec<String> = k.paragraphs().map(|p| e.cell_text(p).unwrap().borders.iter().zip("trbl".chars()).filter(|b| b.0.is_some()).map(|b| b.1).collect()).collect();
        v.join(" ")
    };
    assert_eq!(now(&a), "trbl trbl trbl trbl");
    // The cursor is in the first cell; its neighbours give up the line they share.
    a.make(part(Part::Border(4)));
    assert_eq!(now(&a), " trb rbl trbl");
    a.make(Action::WriterLayout(super::super::writer_layout::Am::Tool(super::super::writer_layout::tools::Tool::Select(TablePart::Table))));
    a.make(part(Part::Border(4)));
    assert_eq!(now(&a), "   ");
    a.make(part(Part::Border(5)));
    assert_eq!(now(&a), "tl tr bl rb");
    a.make(part(Part::Border(0)));
    assert_eq!(now(&a), "tl tr l r");
    a.make(part(Part::Border(7)));
    assert_eq!(now(&a), "trbl trbl trl trl");
    a.make(part(Part::Border(6)));
    assert_eq!(now(&a), "trbl trbl trbl trbl");
    // Text chosen inside of a cell keeps the borders of the paragraph.
    a.key(Key::Right, Mods::default(), None);
    for c in "word".chars() {
        a.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    a.key(Key::Left, Mods { shift: true, ..Mods::default() }, None);
    a.make(part(Part::Border(1)));
    assert_eq!(now(&a), "trbl trbl trbl trbl");
    // All of it is the cell.
    a.make(Action::All);
    a.make(part(Part::Border(4)));
    assert_eq!(now(&a).matches(' ').count(), 3);
    assert_ne!(now(&a), "trbl trbl trbl trbl");
}
/// The styles of a table are drawn in its tab, are put with a click and follow what is undone,
/// in the three kinds of document.
#[test]
fn table_styles_in_view() {
    use crate::component::Component;
    use parts::{part, Part};
    for k in [Component::Writer, Component::Calc, Component::Impress] {
        let mut a = of(k);
        match k {
            Component::Calc => {
                let cells = [(0, 0, "Zone"), (0, 1, "Sales"), (1, 0, "North"), (1, 1, "3")];
                a.edit(|e, v| e.write(&mut v.workbook, 0, cells.map(|(f, c, s)| (f, c, s.to_string())).into()));
                a.edit(|e, v| e.create_table(&mut v.workbook, 0, ::spreadsheet::Range { f0: 0, c0: 0, f1: 1, c1: 1 }, true, Some("TableStyleMedium2")));
            }
            Component::Impress => {
                a.prepare_slides().unwrap();
                let v = a.slides().unwrap();
                v.sel = vec![v.editor.as_mut().unwrap().insert_table(0, 3, 3).unwrap()];
            }
            _ => drop(a.make(Action::Table(3, 3))),
        }
        a.ribbon_changed();
        look(&mut a, 1366, 768);
        let kind = a.menus_kind();
        let tab = places::tabs(kind).iter().position(|t| t.name == "Diseño de tabla").unwrap();
        a.make(ribbon(Op::Tab(tab as u8)));
        look(&mut a, 1366, 768);
        let boxes = |a: &App| a.areas.iter().filter(|z| matches!(z.1, Action::Ribbon(Op::Part(Part::TableStyle(_))))).count();
        assert!(boxes(&a) > 4, "{kind:?}: {}", boxes(&a));
        assert!(!a.table_style_name(2).is_empty());
        assert!(a.table_part_on(0) && !a.table_part_on(1), "{kind:?}");
        a.make(part(Part::TableStyle(2)));
        look(&mut a, 1366, 768);
        assert_eq!(a.table_look_now().as_deref(), Some(&*a.table_style_name(2)), "{kind:?}");
        a.make(part(Part::TablePart(1)));
        look(&mut a, 1366, 768);
        assert!(a.table_part_on(1), "{kind:?}");
        a.make(Action::Undo);
        look(&mut a, 1366, 768);
        assert!(!a.table_part_on(1) && a.table_look_now().is_some_and(|s| s == a.table_style_name(2)), "{kind:?}");
        a.make(Action::Undo);
        look(&mut a, 1366, 768);
        assert!(a.table_look_now().is_none_or(|s| s != a.table_style_name(2)), "{kind:?}");
    }
}
