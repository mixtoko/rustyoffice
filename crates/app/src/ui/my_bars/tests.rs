//! What is changed is done, kept and found again, and nobody is left without the way back.
use super::*;
use crate::component::Component;

const LINK: Action = Action::Writer(writer::Extra::Link);

fn app(c: Component, with_ribbon: bool) -> App {
    ribbon::in_test(with_ribbon);
    let mut a = App::fresh(Arc::new(|_| {}), false);
    a.suite.component = c;
    match c {
        Component::Impress => a.new_presentation(),
        Component::Calc => a.new_workbook(),
        _ => a.new_document(),
    }
    look(&mut a, 1280);
    a
}
fn look(a: &mut App, w: usize) {
    a.paint(&mut vec![0; w * 720], w, 720, 1.);
}
/// The orders of the quick access bar as it is seen.
fn quick(a: &App) -> Vec<Option<usize>> {
    a.my_bars.places.iter().filter(|p| p.3.is_some()).map(|p| p.3).collect()
}
fn middle(c: Rect) -> (f32, f32) {
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
fn right_on(a: &mut App, c: Rect) {
    let (x, y) = middle(c);
    a.right_click(x, y);
}
fn menu(a: &App) -> Vec<(String, Option<Action>)> {
    match a.menu.as_ref().map(|m| &m.what) {
        Some(bar::List::Options(v)) => v.iter().map(|c| (c.text.clone(), c.order)).collect(),
        _ => vec![],
    }
}
fn written(k: Kind) -> Option<Vec<String>> {
    mine().and_then(|m| m.all.of[k as usize].quick.clone())
}

/// The names in the files of the users. One that is not found any more has to say in `RENAMED`
/// which one it is now. With `NEW_ORDER_NAMES=1` the list is written again, with the new ones.
#[test]
fn the_names_are_the_same() {
    const LIST: &str = include_str!("../../../tests/order_names.txt");
    if std::env::var_os("NEW_ORDER_NAMES").is_some() {
        let mut v: Vec<String> = LIST.lines().map(String::from).collect();
        v.extend(KINDS.iter().flat_map(|k| catalog(*k).iter().map(move |x| format!("{k:?} {}", x.key))));
        v.sort();
        v.dedup();
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/order_names.txt"), v.join("\n") + "\n").unwrap();
        return;
    }
    let lost: Vec<&str> = LIST.lines().filter(|l| {
        let (k, name) = l.split_once(' ').unwrap();
        let k = KINDS.into_iter().find(|x| format!("{x:?}") == k).unwrap();
        by_key(k, name).is_none() && !orders::is_gone(name)
    }).collect();
    assert!(LIST.lines().count() > 1000);
    assert!(lost.is_empty(), "{} orders are no longer found by the name that the bars of the users have. Say in RENAMED (ui/my_bars/orders.rs) which one each is now, or that there is none:\n{}", lost.len(), lost.join("\n"));
}
#[test]
fn each_has_a_name_and_only_one() {
    for k in KINDS {
        let v = catalog(k);
        for (i, x) in v.iter().enumerate() {
            assert!(!x.title().is_empty(), "{k:?} {}", x.key);
            assert!(x.key.len() < 200 && !x.key.contains(char::is_control) && x.key.trim() == x.key && x.key != file::LINE, "{}", x.key);
            assert!(!v[..i].iter().any(|y| y.key == x.key), "{k:?} {}", x.key);
            assert_eq!(by_order(k, x.order), Some(i), "{}", x.key);
        }
        assert!(quick::FACTORY.iter().all(|a| by_order(k, *a).is_some()));
        assert!(v.iter().filter(|x| !x.icon.is_empty()).count() > 80);
    }
}
#[test]
fn what_is_not_known_stays() {
    let t = "# RustyOffice bars\n[writer]\nquick=Save\nquick=|\nquick=Tomorrow(3)\nlater=x\n[calc]\nquick=-\n[another]\nq=1\n";
    let mut all = All::parse(t);
    assert_eq!(all.text(), t);
    assert_eq!(all.of[1].quick, Some(vec![]));
    // It is not seen, and changing another thing does not lose it.
    assert_eq!(tidy(Kind::Writer, all.of[0].quick.as_deref().unwrap()), [by_order(Kind::Writer, Action::Save)]);
    all.of[0].quick.as_mut().unwrap().push("Undo".into());
    assert!(All::parse(&all.text()).text().contains("quick=Tomorrow(3)\nquick=Undo\nlater=x\n"));
}
#[test]
fn a_broken_file_does_no_harm() {
    let many = "quick=Save\n".repeat(5000);
    for t in ["", "[", "quick=Save", "[writer]\nquick", "[writer]\nquick=\n=\n==\n[]\n[]]", "\0\u{feff}[writer]\n\u{1b}quick=Save", &format!("[writer]\n{many}"), &format!("[writer]\nquick={}", "á".repeat(9000))] {
        let all = All::parse(t);
        assert!(all.of.iter().all(|b| b.quick.as_ref().is_none_or(|v| v.len() <= file::MOST)));
        assert_eq!(All::parse(&all.text()), all, "{:?}", &t[..t.len().min(40)]);
        put(all);
        for ribbon in [false, true] {
            look(&mut app(Component::Writer, ribbon), 700);
        }
    }
}
#[test]
fn the_right_button_adds_and_takes_out() {
    put(All::default());
    for with_ribbon in [false, true] {
        put(All::default());
        let mut a = app(Component::Writer, with_ribbon);
        let k = Kind::Writer;
        assert_eq!(quick(&a).len(), if with_ribbon { 3 } else { 0 });
        // In a menu.
        a.make(Action::Menus(menus::Go::Top(1)));
        look(&mut a, 1280);
        let find = by_order(k, Action::Find).unwrap();
        let c = a.areas.iter().rfind(|z| z.1 == Action::Find).unwrap().0;
        right_on(&mut a, c);
        assert_eq!(menu(&a)[0], ("Añadir a la barra de acceso rápido".to_string(), Some(bars(Op::Add(find as u16)))));
        a.make(bars(Op::Add(find as u16)));
        assert!(a.menu.is_none());
        look(&mut a, 1280);
        assert_eq!(written(k).unwrap(), ["Save", "Undo", "Redo", "Find"]);
        assert_eq!(quick(&a).len(), 4);
        // On its button, there or where it was, it says the contrary.
        let c = a.my_bars.places[3].0;
        right_on(&mut a, c);
        assert_eq!(menu(&a)[0].1, Some(bars(Op::Remove(find as u16))));
        // Also on one that cannot be done now: there is nothing to undo.
        a.menu = None;
        let c = a.my_bars.places[1].0;
        assert_eq!(a.area(middle(c).0, middle(c).1), Some(Action::MenuOff));
        right_on(&mut a, c);
        assert_eq!(menu(&a)[0].1, Some(bars(Op::Remove(by_order(k, Action::Undo).unwrap() as u16))));
        a.make(bars(Op::Remove(find as u16)));
        assert_eq!(written(k).unwrap(), ["Save", "Undo", "Redo"]);
        a.make(bars(Op::Factory));
        assert!(mine().is_none(), "as from the factory, nothing is kept");
    }
}
#[test]
fn the_right_button_on_the_ribbon() {
    put(All::default());
    let mut a = app(Component::Writer, true);
    let bold = by_order(Kind::Writer, Action::Bold).unwrap();
    let c = a.areas.iter().rfind(|z| z.1 == Action::Bold).unwrap().0;
    right_on(&mut a, c);
    assert_eq!(menu(&a)[0].1, Some(bars(Op::Add(bold as u16))));
    // On a tab there is no order, but there is the way to the dialog.
    a.menu = None;
    right_on(&mut a, [300., TAB_HEIGHT + 4., 4., 4.]);
    assert_eq!(menu(&a).first().map(|x| x.1), Some(Some(bars(Op::Open(Which::Ribbon)))));
}
/// On a style of the ribbon, what is done with it goes first.
#[test]
fn the_right_button_on_a_style() {
    put(All::default());
    let mut a = app(Component::Writer, true);
    let c = a.areas.iter().find(|z| matches!(z.1, Action::Style(1))).unwrap().0;
    right_on(&mut a, c);
    let m = menu(&a);
    assert_eq!([0, 1].map(|i| m[i].1), [false, true].map(|u| Some(Action::WriterLayout(crate::ui::writer_layout::Am::ShownStyle(1, u)))));
    a.menu = None;
    a.make(m[0].1.unwrap());
    assert!(a.dialog.is_some());
}
/// A menu opens under the button that was pressed, although the same order is in another place.
#[test]
fn the_menu_goes_with_its_button() {
    let mut all = All::default();
    let k = Kind::Writer;
    all.of[0].quick = Some(vec![catalog(k)[by_order(k, Action::FontsMenu).unwrap()].key.clone(), catalog(k)[by_order(k, Action::LineSpacingMenu).unwrap()].key.clone()]);
    put(all);
    let mut a = app(Component::Writer, true);
    let places: Vec<Rect> = a.areas.iter().filter(|z| z.1 == Action::LineSpacingMenu).map(|z| z.0).collect();
    assert_eq!(places.len(), 2);
    for c in places {
        let (x, y) = middle(c);
        a.press(x, y, Mods::default(), 1);
        a.release(x, y);
        let m = a.menu.take().unwrap();
        assert_eq!((m.x, m.y), (c[0], c[1] + c[3] + 1.));
        look(&mut a, 1280);
    }
}
/// The tabs of the documents always have room, and what does not fit is in the list.
#[test]
fn in_a_narrow_window() {
    let k = Kind::Calc;
    let mut all = All::default();
    all.of[1].quick = Some(catalog(k).iter().take(60).map(|x| x.key.clone()).collect());
    put(all);
    for with_ribbon in [false, true] {
        let mut a = app(Component::Calc, with_ribbon);
        for w in [320, 500, 800, 1280, 3000] {
            look(&mut a, w);
            let end = a.my_bars.places.last().unwrap().0;
            assert!(end[0] + end[2] <= w as f32 * 0.5, "{w}");
            let tab = a.areas.iter().find(|z| matches!(z.1, Action::Tab(_))).unwrap().0;
            assert!(tab[0] >= end[0] + end[2] && tab[2] > 60., "{w}: {tab:?}");
            let seen = quick(&a).len();
            a.make(bars(Op::Menu));
            let list = menu(&a);
            assert!(list.iter().filter(|x| x.1.is_some()).count() >= 60 - seen);
            assert_eq!(list.last().unwrap().1, Some(bars(Op::Factory)));
            a.menu = None;
        }
    }
}
/// An order that cannot be done now is off, as in its menu.
#[test]
fn off_as_in_its_menu() {
    let k = Kind::Writer;
    let mut all = All::default();
    let own = |a: Action| catalog(k)[by_order(k, a).unwrap()].key.clone();
    all.of[0].quick = Some(vec![own(Action::Copy), own(Action::Bold), own(LINK)]);
    put(all);
    let mut a = app(Component::Writer, false);
    let state = |a: &App, i: usize| a.my_bars.places[i].1;
    assert_eq!((state(&a, 1), state(&a, 2)), (Action::Bold, LINK));
    a.make(Action::Bold);
    look(&mut a, 1280);
    let mut now = a.appearance();
    assert_eq!(a.order_state(Action::Bold, menus::row_of(k, Action::Bold), a.my_bars.states.iter().find(|s| s.0 == Action::Bold).map(|s| s.1), &mut now).0, Some(true));
}

// ---------- The dialog ----------

fn text(a: &mut App, s: &str) {
    for c in s.chars() {
        a.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
#[test]
fn the_dialog_with_the_keyboard() {
    put(All::default());
    let k = Kind::Writer;
    let mut a = app(Component::Writer, false);
    a.make(bars(Op::Open(Which::Quick)));
    look(&mut a, 1280);
    assert!(a.dialog.is_some());
    text(&mut a, "hipervinculo");
    look(&mut a, 1280);
    // Enter adds what was found, and the keyboard stays there.
    a.key(Key::Enter, Mods::default(), None);
    look(&mut a, 1280);
    assert!(a.dialog.is_some());
    assert!(written(k).is_none(), "only when it is accepted");
    use crate::ui::dialog::Act;
    a.dialog_action(Act::Button(7));
    a.dialog_action(Act::Button(9));
    a.dialog_action(Act::Button(9));
    a.dialog_action(Act::Button(6));
    look(&mut a, 1280);
    a.dialog_action(Act::Accept);
    assert!(a.dialog.is_none());
    let v = written(k).unwrap();
    assert_eq!(v.len(), 5, "{v:?}");
    assert_eq!((&v[..2], v[3].as_str(), v[4].as_str()), (&["Save".to_string(), "Undo".to_string()][..], file::LINE, "Redo"));
    // And back.
    a.make(bars(Op::Open(Which::Quick)));
    look(&mut a, 1280);
    a.dialog_action(Act::Button(10));
    a.dialog_action(Act::Accept);
    assert!(mine().is_none());
}
#[test]
fn the_dialog_changes_the_other_programs() {
    put(All::default());
    let mut a = app(Component::Writer, false);
    a.make(bars(Op::Open(Which::Quick)));
    look(&mut a, 1280);
    use crate::ui::dialog::Act;
    a.dialog_action(Act::Choose(2, 1));
    look(&mut a, 1280);
    a.dialog_action(Act::Choose(4, 0));
    for _ in 0..5 {
        a.dialog_action(Act::Button(6));
        look(&mut a, 1280);
    }
    a.dialog_action(Act::Accept);
    assert_eq!((written(Kind::Writer), written(Kind::Calc)), (None, Some(vec![])));
}

// ---------- The format bar ----------

const ALL_APPS: [Component; 4] = [Component::Writer, Component::Calc, Component::Impress, Component::Draw];

fn drawing_too(c: Component, with_ribbon: bool) -> App {
    let mut a = app(c, with_ribbon);
    if c == Component::Draw {
        a.new_drawing();
        look(&mut a, 3000);
    }
    a
}
/// The orders of the format bar as it is painted, whatever its window. The button of a colour is its
/// list: its other half is not apart.
fn format_bar(a: &mut App) -> Vec<Action> {
    look(a, 3000);
    a.areas.iter().filter(|z| z.0[1] >= TAB_HEIGHT + BAR_HEIGHT && z.0[1] < TAB_HEIGHT + BAR_HEIGHT + bar::FORMAT_BAR_HEIGHT - 5. && !matches!(z.1, Action::LastColor(_))).map(|z| z.1).collect()
}
/// The dialog knows the buttons that there are, in their order.
#[test]
fn the_format_bar_is_the_one_painted() {
    put(All::default());
    for (c, k) in ALL_APPS.into_iter().zip(KINDS) {
        let mut a = drawing_too(c, false);
        let seen = format_bar(&mut a);
        assert!(seen.len() > 15, "{k:?}");
        let table: Vec<Action> = format::factory(k).iter().flatten().copied().collect();
        let mut from = 0;
        for x in &seen {
            let Some(i) = table[from..].iter().position(|y| y == x) else { panic!("{k:?}: {x:?} is not in the table, or not in its place") };
            from += i + 1;
        }
        // Those that are only there with something chosen.
        let more: Vec<&Action> = table.iter().filter(|x| !seen.contains(x)).collect();
        assert!(more.len() <= if k == Kind::Calc { 8 } else { 3 }, "{k:?} {more:?}");
        for x in &table {
            assert!(!format::label(*x).is_empty(), "{k:?} {x:?}");
        }
    }
}
#[test]
fn the_format_bar_in_another_order() {
    let k = Kind::Writer;
    let mut all = All::parse("[writer]\nbar=Bold\nbar=+Writer(Link)\nbar=|\nbar=+Tomorrow\nbar=Undo\nbar-without=Italic\n");
    put(all.clone());
    let mut a = app(Component::Writer, false);
    let v = format_bar(&mut a);
    // What the list does not say goes after the one it follows in the bar.
    let at = |x: Action| v.iter().position(|y| *y == x);
    assert_eq!((at(Action::Bold), at(Action::Underline)), (Some(0), Some(1)));
    assert!(at(LINK) > at(Action::Underline) && at(LINK) < at(Action::Undo));
    assert_eq!(at(Action::Italic), None);
    assert!(at(Action::Redo) > at(Action::Undo));
    // Its name, for a screen reader.
    let c = a.areas.iter().find(|z| z.1 == LINK).unwrap().0;
    assert!(!a.ribbon_name(LINK, c).unwrap().is_empty());
    // As a whole, for the dialog; and what is not known goes on being there.
    let whole = format::whole(k, &all.of[0]);
    assert!(whole.contains(&"+Writer(Link)".to_string()) && !whole.contains(&"Italic".to_string()));
    all.of[0].bar = Some(whole);
    put(all);
    assert_eq!(format_bar(&mut a).len(), v.len());
}
/// Narrow, what does not fit is in the menu at its end, also what was put in it, with its name.
#[test]
fn the_format_bar_in_a_narrow_window() {
    let k = Kind::Calc;
    let mut all = All::default();
    let mut v = format::whole(k, &all.of[1]);
    v.extend(catalog(k).iter().take(12).map(|x| format::added(&x.key)));
    all.of[1].bar = Some(v);
    put(all);
    let mut a = app(Component::Calc, false);
    look(&mut a, 700);
    a.make(Action::HiddenButtons);
    let m = menu(&a);
    assert!(m.len() > 12 && m.iter().all(|x| x.1.is_none() || x.0.trim().chars().count() > 1), "{m:?}");
}
#[test]
fn the_menu_of_the_format_bar() {
    put(All::default());
    let mut a = app(Component::Writer, false);
    let c = a.areas.iter().find(|z| z.1 == Action::Bold).unwrap().0;
    right_on(&mut a, c);
    let bold = by_order(Kind::Writer, Action::Bold).unwrap() as u16;
    let m = menu(&a);
    assert_eq!((m[0].1, m.last().unwrap().1), (Some(bars(Op::Add(bold))), Some(bars(Op::Open(Which::Format)))));
    // An order that was put in it goes from the same menu.
    put(All::parse("[writer]\nbar=+Writer(Link)\n"));
    a.bars_changed();
    a.menu = None;
    look(&mut a, 1280);
    let c = a.areas.iter().find(|z| z.1 == LINK).unwrap().0;
    right_on(&mut a, c);
    let name = menus::named(catalog(Kind::Writer)[by_order(Kind::Writer, LINK).unwrap()].name);
    let out = menu(&a).into_iter().find(|x| x.0 == format!("✓ {name}")).unwrap().1.unwrap();
    a.make(out);
    assert!(!format_bar(&mut a).contains(&LINK));
}

// ---------- The ribbon ----------

fn names(k: Kind) -> Vec<&'static str> {
    tabs(k).iter().map(|t| menus::named(t.name)).collect()
}
#[test]
fn the_ribbon_as_one_wants() {
    put(All::default());
    // Those of the program, one by one: their address can be another in each part of the program.
    let (now, usual) = (tabs(Kind::Writer), places::tabs(Kind::Writer));
    assert!(now.len() == usual.len() && now.iter().zip(usual).all(|(a, b)| a.name == b.name && a.groups.len() == b.groups.len()));
    put(All::parse("[writer]\nribbon-without=Insertar\nribbon-without=cinta::Inicio/Portapapeles\ntab=Mis cosas\ngroup=propio::Mis cosas/Uno\norder=Writer(Link)\norder=>Formato/Texto\norder=Tomorrow\ngroup=cinta::Inicio/Dos\norder=Print\ngroup=Tomorrow/Tres\norder=Save\n"));
    let k = Kind::Writer;
    let v = names(k);
    assert!(v.contains(&"Mis cosas") && !v.contains(&"Insertar"));
    // Before the ones that come and go.
    let own = v.iter().position(|n| *n == "Mis cosas").unwrap();
    assert!(tabs(k)[..own].iter().all(|t| t.when == ribbon::When::Always) && tabs(k)[own + 1].when != ribbon::When::Always);
    let home = &tabs(k)[0];
    assert!(!home.groups.iter().any(|g| g.name == "Portapapeles") && home.groups.last().unwrap().name == "propio::Dos");
    assert_eq!(tabs(k)[own].groups[0].items.len(), 2);
    let mut a = app(Component::Writer, true);
    a.make(Action::Ribbon(ribbon::Op::Tab(own as u8)));
    look(&mut a, 1280);
    assert!(a.areas.iter().any(|z| z.1 == LINK));
    // The submenu opens with what it has.
    let list = a.areas.iter().find(|z| matches!(z.1, Action::Ribbon(ribbon::Op::ListMenu(..)))).unwrap().1;
    a.make(list);
    assert!(menu(&a).iter().any(|x| x.1 == Some(Action::Bold)));
    // Every width, and every language with long names.
    for w in [320, 600, 900] {
        look(&mut a, w);
    }
}
#[test]
fn nobody_is_left_without_a_ribbon() {
    for (c, k) in ALL_APPS.into_iter().zip(KINDS) {
        let part = ["writer", "calc", "impress", "draw"][k as usize];
        let all: String = places::tabs(k).iter().map(|t| format!("ribbon-without={}\n", t.name)).collect();
        put(All::parse(&format!("[{part}]\n{all}")));
        assert_eq!(tabs(k).len(), 1);
        assert_eq!(tabs(k)[0].when, ribbon::When::Always);
        let mut a = drawing_too(c, true);
        look(&mut a, 900);
        // And there is a way to the dialog.
        a.make(Action::Menus(menus::Go::Top(0)));
        assert!(menu(&a).iter().any(|x| x.1 == Some(bars(Op::Open(Which::Quick)))));
    }
}
/// The names of the tabs and the groups say which one it is.
#[test]
fn names_of_the_ribbon_are_unique() {
    for k in KINDS {
        let mut v: Vec<String> = vec![];
        for t in places::tabs(k) {
            v.push(t.name.into());
            assert!(!t.name.contains('/'));
            v.extend(t.groups.iter().map(|g| own::group_key(t.name, g.name)));
        }
        let n = v.len();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), n, "{k:?}");
    }
}
#[test]
fn the_dialog_makes_a_tab() {
    use crate::ui::dialog::Act;
    put(All::default());
    let mut a = app(Component::Writer, true);
    a.make(bars(Op::Open(Which::Ribbon)));
    look(&mut a, 1280);
    a.dialog_action(Act::Button(13));
    look(&mut a, 1280);
    a.key(Key::Char('a'), Mods { ctrl: true, ..Mods::default() }, None);
    text(&mut a, "Mía/x");
    look(&mut a, 1280);
    // With a tab chosen, an order makes its group; the name of the tab goes with it.
    a.dialog_action(Act::Button(5));
    look(&mut a, 1280);
    // The first tab that comes, out; and all of them cannot be.
    a.dialog_action(Act::Choose(4, 0));
    a.dialog_action(Act::Button(12));
    look(&mut a, 1280);
    a.dialog_action(Act::Accept);
    assert!(a.dialog.is_none());
    let v = names(Kind::Writer);
    assert!(v.contains(&"Míax") && !v.contains(&"Inicio"), "{v:?}");
    let m = mine().unwrap();
    assert_eq!((m.all.of[0].groups.len(), m.all.of[0].groups[0].orders.len()), (1, 1));
    // Emptying it puts it back.
    a.make(bars(Op::Open(Which::Ribbon)));
    look(&mut a, 1280);
    a.dialog_action(Act::Button(10));
    a.dialog_action(Act::Accept);
    assert!(mine().is_none());
}
#[test]
fn the_dialog_changes_the_format_bar() {
    use crate::ui::dialog::Act;
    put(All::parse("[draw]\nbar=+Tomorrow\nbar-without=Yesterday\n"));
    for app_place in 0..4u16 {
        let mut a = app(Component::Writer, false);
        a.make(bars(Op::Open(Which::Format)));
        a.dialog_action(Act::Choose(2, app_place));
        look(&mut a, 1280);
        a.dialog_action(Act::Choose(4, 1));
        a.dialog_action(Act::Button(8));
        a.dialog_action(Act::Button(9));
        a.dialog_action(Act::Choose(4, 0));
        a.dialog_action(Act::Button(6));
        look(&mut a, 1280);
        a.dialog_action(Act::Accept);
    }
    let all = mine().unwrap().all.clone();
    for (b, k) in all.of.iter().zip(KINDS) {
        let first = format::name(format::factory(k)[0].unwrap());
        assert!(!b.bar.as_ref().unwrap().contains(&first) && b.bar_without.as_ref().unwrap().contains(&first), "{k:?}");
    }
    assert!(all.of[3].bar.as_ref().unwrap().contains(&"+Tomorrow".into()) && all.of[3].bar_without.as_ref().unwrap().contains(&"Yesterday".into()));
}

// ---------- Shortcuts, and the file to take somewhere else ----------

/// Every order of a bar can have a shortcut, but those that open a menu.
#[test]
fn shortcuts_for_the_orders_of_the_ribbon() {
    let mut a = app(Component::Writer, true);
    let (_, _, order) = only_in_ribbon(Kind::Writer).next().unwrap();
    assert!(a.has_keys_of(Kind::Writer, order));
    let line = format!("textos|Ctrl+Mayús+Alt+F9|{order:?}");
    a.keys_from_lines(&[line.clone(), "textos|Esc|-".into(), "textos|Ctrl+Alt+Mayús+F8|Tomorrow".into()]);
    let v = a.keys_as_lines();
    assert!(v[0] == line && v.len() == 3, "{v:?}");
    // The one for Esc is kept, and does nothing.
    assert!(!a.is_own_key(Key::Esc, Mods::default()) && a.is_own_key(Key::F9, Mods { ctrl: true, shift: true, alt: true }));
}
#[test]
fn the_right_button_gives_a_shortcut() {
    use crate::ui::dialog::Act;
    put(All::default());
    let mut a = app(Component::Writer, true);
    let i = by_order(Kind::Writer, LINK).unwrap() as u16;
    a.make(bars(Op::Keys(i)));
    look(&mut a, 1280);
    a.dialog_action(Act::Button(7));
    a.key(Key::F9, Mods { ctrl: true, shift: true, alt: true }, None);
    look(&mut a, 1280);
    a.dialog_action(Act::Accept);
    assert_eq!(a.keys_as_lines(), ["textos|Ctrl+Mayús+Alt+F9|Writer(Link)"]);
}
#[test]
fn the_file_goes_and_comes_back() {
    use crate::ui::dialog::Act;
    let d = testdir::TempDir::new("my-bars");
    let to = d.join("mine.rustybars");
    let text = "[writer]\nquick=Bold\nbar=Bold\ntab=Mía\ngroup=propio::Mía/Una\norder=Print\n";
    put(All::parse(text));
    let mut a = app(Component::Writer, true);
    a.keys_from_lines(&["textos|Ctrl+Mayús+Alt+F9|Writer(Link)".into()]);
    a.make(bars(Op::Open(Which::Quick)));
    look(&mut a, 1280);
    let Some(WindowCommand::SaveAs { id, purpose, .. }) = a.make(Action::Dialog(Act::Button(17))) else { panic!("asks for a name") };
    a.handle_event(purpose.answer(id, Some(to.clone())));
    a.dialog_action(Act::Cancel);
    // Somewhere else, where there is nothing of it.
    put(All::parse("[calc]\nquick=Save\n"));
    a.keys_from_lines(&[]);
    a.make(bars(Op::Open(Which::Quick)));
    let read = |a: &mut App, p: &Path| {
        let Some(WindowCommand::Files(id, what)) = a.make(Action::Dialog(Act::Button(16))) else { panic!("asks for a file") };
        a.handle_event(Event::Files(id, what, vec![p.to_path_buf()]));
        look(a, 1280);
    };
    read(&mut a, &to);
    // Nothing changes until it is accepted.
    assert!(a.keys_as_lines().is_empty() && mine().unwrap().all.of[1].quick.is_some());
    // And the shortcuts are said one by one, with those that go.
    let (v, strange) = a.keys_that_change(&["textos|Ctrl+Mayús+Alt+F9|Writer(Link)".into(), "todo|Ctrl+Mayús+Alt+F8|Tomorrow".into()]);
    assert!(v.len() == 1 && v[0].contains("F9") && strange == 1, "{v:?}");
    a.dialog_action(Act::Accept);
    let m = mine().unwrap();
    assert!(m.all.keys.is_none() && m.all.of[1].quick.is_none());
    assert_eq!((m.all.of[0].quick.clone(), &m.all.of[0].tabs[..], m.all.of[0].groups[0].orders.len()), (Some(vec!["Bold".to_string()]), &["Mía".to_string()][..], 1));
    assert_eq!(a.keys_as_lines(), ["textos|Ctrl+Mayús+Alt+F9|Writer(Link)"]);
    // What is not one of these changes nothing.
    a.make(bars(Op::Open(Which::Quick)));
    for (i, b) in [&b"hola"[..], b"\xff\xfe\0", b"", &[b'a'; 300 << 10]].iter().enumerate() {
        let p = d.join(format!("bad{i}"));
        std::fs::write(&p, b).unwrap();
        assert!(All::import(&p).is_err());
        read(&mut a, &p);
    }
    assert!(All::import(&d.join("none")).is_err() && All::import(&d).is_err());
    a.dialog_action(Act::Accept);
    assert_eq!(mine().unwrap().all, m.all);
}
/// A file made to be too much, or to break it.
#[test]
fn a_hostile_file() {
    let mut t = String::from("# RustyOffice bars\n[keys]\n");
    (0..3000).for_each(|i| t.push_str(&format!("todo|Ctrl+Mayús+F{}|Save\n", i % 13)));
    t.push_str("[writer]\ngroup=\norder=Print\ngroup=/\ntab=\u{202e}\ntab=//\n");
    (0..400).for_each(|i| t.push_str(&format!("tab=T{i}\nribbon-without=X{i}\ngroup=propio::T{i}/G\n")));
    (0..400).for_each(|_| t.push_str("order=Print\nquick=Bold\nbar=+Print\n"));
    let (all, left_out) = All::parse_counting(&t);
    // Of 400 of each: tabs, groups, and the orders of the two bars. Those of the groups that did not fit are kept, as not known.
    assert_eq!(left_out, (400 - file::MOST_TABS) + (400 - file::MOST_GROUPS) + 2 * (400 - file::MOST));
    assert!(all.unknown() >= 400);
    let b = &all.of[0];
    assert!(b.tabs.len() <= file::MOST_TABS && b.groups.len() <= file::MOST_GROUPS && b.quick.as_ref().unwrap().len() <= file::MOST);
    // The orders after a group that is not there are not of another.
    assert!(b.groups.iter().all(|g| g.orders.is_empty()));
    let lines = all.keys.clone().unwrap();
    let mut all = all;
    all.keys = None;
    put(all);
    let mut a = app(Component::Writer, true);
    a.keys_from_lines(&lines);
    assert!(a.keys_as_lines().len() <= 300);
    for w in [320, 900] {
        look(&mut a, w);
    }
    a.make(bars(Op::Open(Which::Ribbon)));
    look(&mut a, 900);
}
