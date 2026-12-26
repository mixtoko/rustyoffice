use super::super::super::tests::Bench;
use super::*;
use crate::settings::Settings;

const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false };
const ALL_THREE: Mods = Mods { ctrl: true, shift: true, alt: true };

fn new(a: Action) -> Bench {
    let mut b = Bench::new();
    b.action(a);
    b.paint();
    b
}
fn texts() -> Bench {
    let mut b = new(Action::NewDocument);
    typed(&mut b, "hola");
    b
}
fn typed(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}
fn item(k: menus::Kind, a: Action) -> Item {
    items(k, Set::Usual).into_iter().find(|i| i.order == Some(a)).unwrap_or_else(|| panic!("{a:?}"))
}
fn press(b: &mut Bench, k: Key, m: Mods) -> Option<WindowCommand> {
    let r = b.app.key(k, m, None);
    b.paint();
    r
}
fn bold(b: &mut Bench) -> bool {
    b.app.appearance().unwrap().bold
}
/// The list as it is after being saved and read.
fn again(l: &List) -> List {
    let mut s = Settings::default();
    l.write(&mut s);
    List::read(&Settings::parse(&s.text()))
}

#[test]
fn every_order_can_be_told_from_the_others() {
    let mut seen: Vec<(String, Action)> = vec![];
    for k in [menus::Kind::Writer, menus::Kind::Calc, menus::Kind::Impress, menus::Kind::Draw] {
        let v = items(k, Set::Usual);
        assert!(v.len() > 100, "{k:?} {}", v.len());
        for i in v {
            assert!(!i.name.is_empty() && i.order.is_some() != (i.same.is_some() && i.order.is_none()), "{i:?}");
            let Some(a) = i.order else { continue };
            let s = format!("{a:?}");
            assert!(s.len() < 400 && !s.contains('\n'), "{s}");
            if let Some(x) = seen.iter().find(|x| x.0 == s) {
                assert!(x.1 == a, "{s}");
            }
            seen.push((s, a));
        }
    }
    for (at, keys, a) in SAME {
        assert!(COMMON.iter().any(|e| (e.0, e.1, e.2) == (*at, *keys, ELSEWHERE)), "{keys} {a:?}");
    }
}
#[test]
fn combinations_are_written_as_they_are_read() {
    for t in [COMMON, SPANISH, SPANISH_LIBREOFFICE, LIBREOFFICE, ENGLISH, FRENCH, GERMAN, TABLES] {
        for e in t {
            let (k, m) = parse(e.1).unwrap_or_else(|| panic!("{}", e.1));
            assert_eq!(write(k, m).as_deref(), Some(e.1));
        }
    }
    for bad in ["", "+", "Ctrl", "Ctrl+", "Ctrl+Nada", "Hiper+A", "Ctrl+Ctrl"] {
        assert!(!matches!(parse(bad), Some((_, m)) if m != Mods::default()), "{bad}");
    }
}
#[test]
fn another_key_for_bold_and_none_for_the_old_one() {
    let mut b = texts();
    let mut l = List::default();
    let i = item(menus::Kind::Writer, Action::Bold);
    assert_eq!((i.at, l.keys(&i, Set::Usual)), (All, vec!["Ctrl+N", "Ctrl+B"]));
    l.give(&i, "Ctrl+Mayús+Alt+X", Set::Usual);
    l.take(&i, "Ctrl+N", Set::Usual);
    assert_eq!(l.keys(&i, Set::Usual), ["Ctrl+Mayús+Alt+X", "Ctrl+B"]);
    let l = again(&l);
    assert_eq!(l.keys(&i, Set::Usual), ["Ctrl+Mayús+Alt+X", "Ctrl+B"]);
    b.app.set_own_keys(l.clone());
    b.app.make(Action::All);
    press(&mut b, Key::Char('n'), CTRL);
    assert!(!bold(&mut b));
    press(&mut b, Key::Char('x'), ALL_THREE);
    assert!(bold(&mut b));
    // What the menus say is what happens.
    assert_eq!(b.app.shown_keys(Some(Action::Bold), "Ctrl+B"), "Ctrl+Mayús+Alt+X");
    // It works in the other programs as well.
    let mut c = new(Action::New);
    c.app.set_own_keys(l.clone());
    press(&mut c, Key::Char('x'), ALL_THREE);
    assert!(bold(&mut c));
    // Back to the usual ones.
    let mut l = l;
    l.restore(&i, Set::Usual);
    assert!(l.list.is_empty());
    b.app.set_own_keys(l);
    press(&mut b, Key::Char('n'), CTRL);
    assert!(!bold(&mut b));
}
#[test]
fn a_taken_combination_changes_hands_only_where_it_should() {
    let mut l = List::default();
    let quote = item(menus::Kind::Writer, Action::ClearFormat);
    let undo = item(menus::Kind::Writer, Action::Undo);
    // «Ctrl+D» fills down in sheets and duplicates in slides.
    l.give(&quote, "Ctrl+D", Set::Usual);
    assert_eq!(l.given(Writer, "Ctrl+D", Set::Usual).map(|e| e.2), Some(Action::ClearFormat));
    assert_eq!(l.given(Sheet, "Ctrl+D", Set::Usual).map(|e| e.2), Some(calc_cells::order(CellsOp::Fill(Side::Down))));
    // One for all takes it everywhere.
    l.give(&undo, "Ctrl+D", Set::Usual);
    assert!(PLACES.iter().all(|p| l.given(*p, "Ctrl+D", Set::Usual).is_some_and(|e| e.2 == Action::Undo)));
    assert_eq!(l.list.len(), 1);
    assert_eq!(l.keys(&quote, Set::Usual), ["Ctrl+M", "Ctrl+Mayús+M", "Ctrl+Espacio"]);
    // Giving it back leaves nothing written.
    let double = item(menus::Kind::Writer, DOUBLE);
    l.restore(&double, Set::Usual);
    assert!(l.list.is_empty() && l.keys(&undo, Set::Usual) == ["Ctrl+Z"]);
    // The one it has already is not written again.
    l.give(&undo, "Ctrl+Z", Set::Usual);
    assert!(l.list.is_empty());
}
#[test]
fn keys_that_other_parts_see_to() {
    let mut b = new(Action::New);
    let i = items(menus::Kind::Calc, Set::Usual).into_iter().find(|i| i.name == "Fecha de hoy").unwrap();
    let mut l = List::default();
    l.give(&i, "Ctrl+Mayús+Alt+F", Set::Usual);
    let sheet = item(menus::Kind::Calc, Action::NewSheet);
    assert_eq!(l.keys(&sheet, Set::Usual), ["Mayús+F11"]);
    l.take(&sheet, "Mayús+F11", Set::Usual);
    l.give(&sheet, "F8", Set::Usual);
    let l = again(&l);
    assert_eq!(l.list.len(), 3);
    b.app.set_own_keys(l);
    press(&mut b, Key::Char('f'), ALL_THREE);
    press(&mut b, Key::Enter, Mods::default());
    let sheets = |b: &Bench| match b.app.view() {
        Some(View::Sheet(v)) => (v.workbook.sheets.len(), v.workbook.visible(&v.workbook.sheets[0], 0, 0)),
        _ => panic!(),
    };
    let (n, date) = sheets(&b);
    assert!(!date.is_empty());
    press(&mut b, Key::F11, Mods { shift: true, ..Mods::default() });
    assert_eq!(sheets(&b).0, n);
    press(&mut b, Key::F8, Mods::default());
    assert_eq!(sheets(&b).0, n + 1);
    assert_eq!(b.app.shown_keys(Some(Action::NewSheet), "Mayús+F11"), "F8");
}
#[test]
fn an_order_without_keys_gets_them() {
    let mut b = texts();
    let break_ = item(menus::Kind::Writer, Action::Writer(Extra::Track));
    let count = items(menus::Kind::Writer, Set::Usual).into_iter().find(|i| i.name == "Contar palabras…").unwrap();
    assert_eq!((count.at, break_.at), (Writer, Writer));
    let mut l = List::default();
    l.give(&count, "F2", Set::Usual);
    b.app.set_own_keys(again(&l));
    press(&mut b, Key::F2, Mods::default());
    assert!(b.app.dialog.is_some() || b.app.writer.dialog.is_some());
}
#[test]
fn text_fields_keep_their_keys() {
    let mut b = texts();
    let mut l = List::default();
    l.give(&item(menus::Kind::Writer, Action::Bold), "Ctrl+V", Set::Usual);
    l.give(&item(menus::Kind::Writer, Action::Undo), "Ctrl+P", Set::Usual);
    b.app.set_own_keys(l);
    b.app.make(Action::Find);
    typed(&mut b, "a");
    assert_eq!(press(&mut b, Key::Char('v'), CTRL), Some(WindowCommand::Paste));
    // This one is no longer for printing, here either.
    press(&mut b, Key::Char('p'), CTRL);
    assert!(b.app.imp.dialog.is_none());
    press(&mut b, Key::Esc, Mods::default());
    b.app.make(Action::All);
    press(&mut b, Key::Char('v'), CTRL);
    assert!(bold(&mut b));
}
#[test]
fn broken_settings_do_no_harm() {
    let s = Settings::parse(
        "atajo_001=textos|Ctrl+Mayús+Alt+X|Bold\natajo_002=\natajo_003=|||\natajo_004=textos|A|Bold\natajo_005=textos|Ctrl+Ñandú|Bold\natajo_006=luna|Ctrl+J|Bold\natajo_007=textos|Ctrl+J|DelFuturo(3)\natajo_008=hojas|Ctrl+M|=nada:F99\natajo_009=todo|Ctrl+||-\natajo_010=textos|Mayús+Espacio|-\natajo_011=textos|ñ\natajo_012=textos|Ctrl+é|Italic\n",
    );
    let l = List::read(&s);
    assert_eq!(l.list.iter().map(|x| (x.entry.1, x.entry.2)).collect::<Vec<_>>(), [("Ctrl+Mayús+Alt+X", Action::Bold), ("Ctrl+É", Action::Italic), ("Ctrl+|", Action::Keys(Do::Nothing))]);
    // What another version wrote is still there after a change.
    let mut s = s;
    l.write(&mut s);
    assert!(s.text().contains("DelFuturo(3)"));
    assert_eq!(again(&l).list.len(), 3);
    // Too many, or none that makes sense.
    let many: String = (0..900).map(|i| format!("atajo_{i}=todo|Ctrl+F{}|Bold\n", 2 + i % 11)).collect();
    assert!(List::read(&Settings::parse(&many)).list.len() <= MOST);
    let mut b = texts();
    b.app.set_own_keys(l);
    typed(&mut b, "a");
    // Without anything of its own, the settings have nothing of this.
    let mut s = Settings::parse("nombre=Ana\natajo_1=x\n");
    List::default().write(&mut s);
    assert_eq!(s.text().lines().count(), 2);
}
#[test]
fn from_the_dialog() {
    let mut b = texts();
    b.app.make(Action::Keys(Do::Help));
    b.paint();
    b.key(Key::Enter, false);
    typed(&mut b, "tachado");
    let button = |b: &mut Bench, id| b.action(Action::Dialog(Act::Button(id)));
    let said = |b: &Bench| {
        let d = b.app.dialog.as_ref().unwrap();
        d.content().rows(d).into_iter().flatten().filter_map(|c| if let Control::Muted(s) = c { Some(s) } else { None }).collect::<String>()
    };
    button(&mut b, 7);
    // Alone it cannot be; the next one can, and somebody has it.
    press(&mut b, Key::Char('q'), Mods::default());
    assert!(said(&b).contains("Ctrl"), "{}", said(&b));
    button(&mut b, 7);
    press(&mut b, Key::Char('k'), CTRL);
    assert!(said(&b).contains("Cursiva"), "{}", said(&b));
    button(&mut b, 8);
    // Not yet: until it is accepted.
    assert_eq!(b.app.keys_of(Action::Strike), "Ctrl+5");
    b.key(Key::Enter, false);
    if b.app.dialog.is_some() {
        b.action(Action::Dialog(Act::Accept));
    }
    assert!(b.app.dialog.is_none());
    assert_eq!(b.app.keys_of(Action::Strike), "Ctrl+K");
    b.app.make(Action::All);
    press(&mut b, Key::Char('k'), CTRL);
    let look = b.app.appearance().unwrap();
    assert!(look.strike && !look.italic);
    // Pressed and accepted, without the button in between.
    b.app.make(Action::Keys(Do::Change));
    b.paint();
    typed(&mut b, "tachado");
    button(&mut b, 7);
    press(&mut b, Key::Char('8'), CTRL);
    b.action(Action::Dialog(Act::Accept));
    assert!(b.app.shortcuts().any(|e| e.1 == "Ctrl+8" && e.2 == Action::Strike));
    // All as they were.
    b.app.make(Action::Keys(Do::Change));
    b.paint();
    button(&mut b, 9);
    b.action(Action::Dialog(Act::Accept));
    assert_eq!((b.app.keys_of(Action::Strike), b.app.keys_of(Action::Italic)), ("Ctrl+5", "Ctrl+K"));
}
