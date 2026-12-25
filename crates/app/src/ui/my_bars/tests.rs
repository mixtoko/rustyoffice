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
    assert_eq!(menu(&a).first().map(|x| x.1), Some(Some(bars(Op::Open))));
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
    a.make(bars(Op::Open));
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
    a.make(bars(Op::Open));
    look(&mut a, 1280);
    a.dialog_action(Act::Button(10));
    a.dialog_action(Act::Accept);
    assert!(mine().is_none());
}
#[test]
fn the_dialog_changes_the_other_programs() {
    put(All::default());
    let mut a = app(Component::Writer, false);
    a.make(bars(Op::Open));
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
