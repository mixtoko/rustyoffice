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
                                Mini::Icon(_, a) | Mini::Letter(a) | Mini::Combo(_, a) => said(Ok(a), ""),
                                Mini::List(_, s, v) => entries(v, &mut |r| said(r, s)),
                                Mini::Gap => {}
                            }
                        }
                    }
                    Item::Styles | Item::Gallery(..) => {}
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
        if !s.is_empty() && s != "RustyOffice" && !crate::lang::is_known(s) {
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
    in_test(true);
    let mut a = App::fresh(std::sync::Arc::new(|_| {}), false);
    a.suite.component = crate::component::Component::Writer;
    a.new_document();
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
