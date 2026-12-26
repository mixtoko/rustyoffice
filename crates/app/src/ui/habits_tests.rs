use super::habits::{Habit, USUAL_SUMS};
use super::tests::Bench;
use super::*;
use ::document::edit::TextPos;
use ::spreadsheet::Range;

const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };
const CTRL: Mods = Mods { ctrl: true, ..NONE };
const SHIFT: Mods = Mods { shift: true, ..NONE };
const ALT: Mods = Mods { alt: true, ..NONE };
const BOTH: Mods = Mods { ctrl: true, shift: true, alt: false };

fn press(b: &mut Bench, k: Key, m: Mods) -> Option<WindowCommand> {
    let r = b.app.key(k, m, None);
    b.paint();
    r
}
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let k = match c {
            '\n' => Key::Enter,
            '\t' => Key::Tab,
            c => Key::Char(c.to_lowercase().next().unwrap()),
        };
        b.app.key(k, NONE, Some(&c.to_string()));
    }
    b.paint();
}
fn writer(s: &str) -> Bench {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    write(&mut b, s);
    b
}
fn sheet(s: &str) -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, s);
    b
}
fn view(b: &Bench) -> &SheetView {
    let Some(View::Sheet(v)) = b.app.view() else { panic!() };
    v
}
fn go(b: &mut Bench, f: u32, c: u32) {
    b.app.sheet_view().unwrap().go_to_cell(f, c);
    b.paint();
}
fn text(b: &mut Bench) -> String {
    b.app.make(Action::All);
    match b.app.make(Action::Copy) {
        Some(WindowCommand::Copy(s)) => s,
        x => panic!("{x:?}"),
    }
}
fn chosen(b: &mut Bench) -> String {
    match b.app.make(Action::Copy) {
        Some(WindowCommand::Copy(s)) => s,
        _ => String::new(),
    }
}
/// Clicks what has this order.
fn at(b: &Bench, a: Action) -> (f32, f32) {
    let z = b.app.areas.iter().rev().find(|z| z.1 == a).unwrap_or_else(|| panic!("no {a:?}")).0;
    (z[0] + z[2] / 2., z[1] + z[3] / 2.)
}
fn menu(b: &Bench) -> Vec<String> {
    match b.app.menu.as_ref().map(|m| &m.what) {
        Some(bar::List::Options(v)) => v.iter().map(|c| c.text.to_string()).collect(),
        _ => vec![],
    }
}

#[test]
fn old_keys_cut_copy_and_paste() {
    let mut b = writer("uno dos");
    press(&mut b, Key::Left, BOTH);
    assert_eq!(press(&mut b, Key::Insert, CTRL), Some(WindowCommand::Copy("dos".into())));
    assert_eq!(press(&mut b, Key::Insert, SHIFT), Some(WindowCommand::Paste));
    press(&mut b, Key::Delete, SHIFT);
    assert_eq!(text(&mut b), "uno ");
    press(&mut b, Key::Backspace, ALT);
    assert_eq!(text(&mut b), "uno dos");
    // Insert alone changes nothing yet.
    press(&mut b, Key::Insert, NONE);
    assert_eq!(text(&mut b), "uno dos");
    let n = b.app.tabs.len();
    let mut e = sheet("");
    press(&mut e, Key::F4, CTRL);
    assert_eq!((n, e.app.tabs.len()), (1, 0));
}
#[test]
fn f8_selects_with_the_arrows() {
    let mut b = writer("uno dos");
    press(&mut b, Key::F8, NONE);
    assert!(b.app.extends());
    press(&mut b, Key::Left, NONE);
    press(&mut b, Key::Left, NONE);
    assert_eq!(chosen(&mut b), "os");
    // Its sign ends it, and Esc too.
    let (x, y) = at(&b, Action::Habit(Habit::Extend));
    b.click(x, y);
    assert!(!b.app.extends());
    press(&mut b, Key::F8, NONE);
    press(&mut b, Key::Esc, NONE);
    press(&mut b, Key::Left, NONE);
    assert_eq!(chosen(&mut b), "");
    // In a sheet, and with the mouse.
    let mut b = sheet("");
    press(&mut b, Key::F8, NONE);
    press(&mut b, Key::Down, NONE);
    press(&mut b, Key::Right, NONE);
    assert_eq!(view(&b).selection().unwrap().0, Range { f0: 0, c0: 0, f1: 1, c1: 1 });
    let c = view(&b).bbox(Range::single(4, 2));
    b.click(c[0] + 5., c[1] + 5.);
    assert_eq!(view(&b).selection().unwrap().0, Range { f0: 0, c0: 0, f1: 4, c1: 2 });
    write(&mut b, "x\n");
    assert!(!b.app.extends());
}
#[test]
fn search_again_with_the_box_closed() {
    let mut b = writer("sol luna sol luna sol");
    b.app.make(Action::Find);
    write(&mut b, "luna");
    press(&mut b, Key::Esc, NONE);
    assert!(b.app.query.is_none());
    let k = Mods { ctrl: true, shift: true, alt: false };
    press(&mut b, Key::Char('f'), k);
    assert!(b.app.query.is_some() && b.app.focus.is_none());
    assert_eq!(chosen(&mut b), "luna");
}
#[test]
fn sentences_codes_and_characters() {
    let mut b = writer("Una frase. Otra más larga. Fin");
    press(&mut b, Key::Home, NONE);
    press(&mut b, Key::Delete, BOTH);
    assert_eq!(text(&mut b), "Otra más larga. Fin");
    press(&mut b, Key::End, CTRL);
    press(&mut b, Key::Backspace, BOTH);
    assert_eq!(text(&mut b), "Otra más larga. ");
    press(&mut b, Key::Char('z'), CTRL);
    assert_eq!(text(&mut b), "Otra más larga. Fin");
    press(&mut b, Key::End, CTRL);
    write(&mut b, " 20ac");
    press(&mut b, Key::Char('x'), ALT);
    assert_eq!(text(&mut b), "Otra más larga. Fin €");
    // One step back gives the code.
    press(&mut b, Key::Char('z'), CTRL);
    assert_eq!(text(&mut b), "Otra más larga. Fin 20ac");
    press(&mut b, Key::End, CTRL);
    press(&mut b, Key::Char(' '), Mods { shift: true, alt: true, ctrl: false });
    press(&mut b, Key::Char('/'), BOTH);
    assert!(text(&mut b).ends_with("20ac\u{202F}\u{200B}"));
}
#[test]
fn pages_and_their_edges() {
    let mut b = writer("uno");
    b.app.make(Action::PageBreak);
    write(&mut b, "dos");
    press(&mut b, Key::PageUp, ALT);
    write(&mut b, "A");
    press(&mut b, Key::PageDown, ALT);
    write(&mut b, "B");
    let t = text(&mut b);
    assert!(t.contains("Auno") && t.contains("Bdos"), "{t:?}");
    // There is no header: it is said, and nothing is changed.
    press(&mut b, Key::Home, CTRL);
    press(&mut b, Key::PageUp, CTRL);
    let story = |b: &Bench| matches!(b.app.view(), Some(View::Word(v)) if v.editing_story());
    assert!(!story(&b) && b.app.tabs[0].note.is_some());
    let m = b.app.content;
    b.app.press(m[0] + m[2] / 2., m[1] + 40., NONE, 1);
    b.app.release(m[0] + m[2] / 2., m[1] + 40.);
    b.app.press(m[0] + m[2] / 2., m[1] + 40., NONE, 2);
    b.app.release(m[0] + m[2] / 2., m[1] + 40.);
    assert!(story(&b));
    press(&mut b, Key::PageUp, CTRL);
    assert!(!story(&b));
    press(&mut b, Key::PageUp, CTRL);
    assert!(story(&b));
}
#[test]
fn moves_and_related_cells_of_a_sheet() {
    let mut b = sheet("1\t2\t=A1+B1\n");
    go(&mut b, 3, 0);
    press(&mut b, Key::End, SHIFT);
    assert_eq!(view(&b).selection().unwrap().0, Range { f0: 3, c0: 0, f1: 3, c1: 2 });
    press(&mut b, Key::Backspace, SHIFT);
    assert_eq!(view(&b).selection().unwrap().0, Range::single(3, 0));
    go(&mut b, 0, 2);
    press(&mut b, Key::Char('['), CTRL);
    let mut both = view(&b).selections().to_vec();
    both.sort_by_key(|r| r.c0);
    assert_eq!(both, [Range::single(0, 0), Range::single(0, 1)]);
    go(&mut b, 0, 1);
    press(&mut b, Key::Char(']'), CTRL);
    assert_eq!(view(&b).selections(), [Range::single(0, 2)]);
    // The formula of above, as it is.
    go(&mut b, 1, 2);
    press(&mut b, Key::Char('\''), CTRL);
    write(&mut b, "\n");
    let v = view(&b);
    assert_eq!((v.workbook.edit_text(&v.sheet().unwrap(), 1, 2), v.workbook.visible(&v.sheet().unwrap(), 1, 2)), ("=A1+B1".into(), "3".into()));
    // Ctrl+Backspace changes nothing, and comes back to the cell.
    go(&mut b, 0, 0);
    b.app.sheet_view().unwrap().shift(0., 9000.);
    press(&mut b, Key::Backspace, CTRL);
    assert!(!b.app.is_editing());
    let (c, z) = (view(&b).bbox(Range::single(0, 0)), b.app.content);
    assert!(c[1] >= z[1] && c[1] < z[1] + z[3]);
    press(&mut b, Key::PageDown, ALT);
    assert!(view(&b).selection().unwrap().1 .1 > 3);
    press(&mut b, Key::PageUp, ALT);
    assert_eq!(view(&b).selection().unwrap().1, (0, 0));
}
#[test]
fn f12_groups_whole_rows_at_once() {
    let mut b = sheet("1\n2\n3\n4\n");
    go(&mut b, 1, 0);
    press(&mut b, Key::Char(' '), SHIFT);
    press(&mut b, Key::F12, NONE);
    assert!(b.app.menu.is_none() && !view(&b).sheet().unwrap().outline.rows.empty());
    press(&mut b, Key::F12, CTRL);
    assert!(view(&b).sheet().unwrap().outline.rows.empty());
    // A cell: rows or columns.
    go(&mut b, 1, 0);
    press(&mut b, Key::F12, NONE);
    assert_eq!(menu(&b).len(), 2);
}
#[test]
fn status_bar_of_a_text() {
    let mut b = writer("uno dos");
    use super::writer_layout::{tools::Tool, Am};
    for t in [Tool::GoToPage, Tool::WordCount, Tool::LanguageMenu] {
        let (x, y) = at(&b, Action::WriterLayout(Am::Tool(t)));
        b.click(x, y);
        b.paint();
        assert!((b.app.modal() || b.app.layout_dialog_open()) || b.app.menu.is_some(), "{t:?}");
        press(&mut b, Key::Esc, NONE);
        assert!(!(b.app.modal() || b.app.layout_dialog_open()) && b.app.menu.is_none(), "{t:?}");
    }
    let (x, y) = at(&b, Action::Zoom(1));
    b.app.right_click(x, y);
    assert!(b.app.menu.is_some());
}
#[test]
fn status_bar_of_a_sheet() {
    let mut b = sheet("1\n2\n6\nx\n");
    b.app.sheet_view().unwrap().choose(Range { f0: 0, c0: 0, f1: 3, c1: 0 });
    b.paint();
    assert_eq!(view(&b).summary(USUAL_SUMS).unwrap(), "Promedio: 3    Recuento: 4    Suma: 9");
    assert_eq!(view(&b).summary(0b11100).unwrap(), "Números: 3    Mínimo: 1    Máximo: 6");
    assert_eq!(view(&b).summary(0), None);
    // Only what is seen.
    b.app.edit(|e, v| e.show_rows(&mut v.workbook, 0, true, &[(1, 1)], false)).unwrap();
    assert_eq!(view(&b).summary(USUAL_SUMS).unwrap(), "Promedio: 3,5    Recuento: 3    Suma: 7");
    b.app.make(Action::Undo);
    // The right button chooses them.
    let f = b.app.habits.footer;
    b.app.right_click(f.2 + 5., f.0 + 10.);
    assert_eq!(menu(&b).len(), 6);
    assert!(menu(&b)[5].starts_with('✓') && !menu(&b)[4].starts_with('✓'));
    b.app.menu = None;
    // Where there is no tab: a menu, and a sheet with two clicks.
    let x = f.1 + 30.;
    b.app.right_click(x, f.0 + 10.);
    assert_eq!(menu(&b).len(), 2);
    b.app.menu = None;
    b.app.press(x, f.0 + 10., NONE, 2);
    b.app.release(x, f.0 + 10.);
    b.paint();
    assert_eq!(view(&b).workbook.sheets.len(), 2);
    let (x, y) = at(&b, Action::NewSheet);
    b.app.right_click(x, y);
    assert_eq!(menu(&b).len(), 2);
    assert!(menu(&b)[1].starts_with('✓'));
}
#[test]
fn slides_from_the_keyboard() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    press(&mut b, Key::Char('m'), CTRL);
    press(&mut b, Key::Char('m'), CTRL);
    assert_eq!(b.app.slides().unwrap().current, 2);
    let k = Mods { shift: true, alt: true, ctrl: false };
    press(&mut b, Key::PageUp, k);
    assert_eq!(b.app.slides().unwrap().current, 1);
    press(&mut b, Key::Home, k);
    assert_eq!(b.app.slides().unwrap().current, 0);
    press(&mut b, Key::End, k);
    assert_eq!(b.app.slides().unwrap().current, 2);
    // Nothing chosen: Ctrl+Shift++ is still the zoom.
    let z = b.app.zoom_now().unwrap();
    press(&mut b, Key::Char('+'), BOTH);
    assert!(b.app.zoom_now().unwrap() > z);
}
#[test]
fn fields_have_a_menu() {
    let mut b = writer("sol");
    b.app.make(Action::Find);
    write(&mut b, "luna");
    let (x, y) = at(&b, Action::TextField(FieldId::Search));
    b.app.right_click(x, y);
    assert_eq!(menu(&b).len(), 5);
    b.app.menu_choice(None, Action::Habit(Habit::FieldKey('a')));
    b.app.menu = None;
    b.app.right_click(x, y);
    // What was selected stays, under the mouse or not.
    let r = b.app.make(Action::Habit(Habit::FieldKey('c')));
    assert!(matches!(r, Some(WindowCommand::Copy(_))), "{r:?}");
    // A cell being typed.
    let mut b = sheet("hola");
    let (x, y) = at(&b, Action::TextField(FieldId::Cell));
    b.app.right_click(x, y);
    b.paint();
    assert!(b.app.is_editing() && menu(&b).iter().any(|s| s == "Pegar"));
    b.app.menu = None;
    b.app.make(Action::Habit(Habit::FieldKey('a')));
    b.app.make(Action::Habit(Habit::FieldKey('x')));
    write(&mut b, "ya\n");
    let v = view(&b);
    assert_eq!(v.workbook.visible(&v.sheet().unwrap(), 0, 0), "ya");
}
#[test]
fn part_of_what_was_copied() {
    let mut b = sheet("1\t2\t=A1+B1\n");
    b.app.sheet_view().unwrap().choose(Range { f0: 0, c0: 0, f1: 0, c1: 2 });
    let c = view(&b).bbox(Range::single(4, 1));
    let has = |b: &Bench, s: &str| menu(b).iter().any(|x| x == s);
    b.app.right_click(c[0] + 5., c[1] + 5.);
    assert!(has(&b, "Pegado especial…") && !has(&b, "Pegar solo ▸") && has(&b, "Elegir de la lista"));
    b.app.menu = None;
    b.app.sheet_view().unwrap().choose(Range { f0: 0, c0: 0, f1: 0, c1: 2 });
    b.app.make(Action::Copy);
    b.app.right_click(c[0] + 5., c[1] + 5.);
    assert!(has(&b, "Pegar solo ▸"));
    b.app.menu = None;
    b.app.make(Action::Habit(Habit::PasteOnly(4)));
    let seen = |b: &Bench, f, c| {
        let v = view(b);
        v.workbook.visible(&v.sheet().unwrap(), f, c)
    };
    assert_eq!((seen(&b, 4, 1), seen(&b, 5, 1)), ("1".into(), "2".into()));
    b.app.make(Action::Undo);
    assert_eq!(seen(&b, 5, 1), "");
    // The values, without the formula.
    b.app.sheet_view().unwrap().choose(Range { f0: 0, c0: 0, f1: 0, c1: 2 });
    b.app.make(Action::Copy);
    go(&mut b, 7, 0);
    b.app.make(Action::Habit(Habit::PasteOnly(0)));
    let v = view(&b);
    assert_eq!(v.workbook.edit_text(&v.sheet().unwrap(), 7, 2), "3");
    // And the sheet, twice.
    b.app.make(Action::Habit(Habit::DuplicateSheet));
    assert_eq!((view(&b).workbook.sheets.len(), seen(&b, 7, 2)), (2, "3".into()));
}
#[test]
fn to_a_note_and_back() {
    let mut b = writer("uno");
    b.app.make(Action::Writer(writer::Extra::Note(false)));
    write(&mut b, "nota");
    let here = |b: &Bench| {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let s = v.current_selection().unwrap().1;
        v.editor().unwrap().in_body(s.p)
    };
    assert!(!here(&b));
    let has = |b: &Bench, s: &str| b.app.text_entries().iter().any(|x| x.text == s);
    assert!(has(&b, "Volver a la llamada de la nota"));
    b.app.make(Action::Habit(Habit::Note));
    b.paint();
    assert!(here(&b) && has(&b, "Ir al texto de la nota"));
    // Two clicks on the mark, and on its number at the foot.
    for body in [false, true] {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let e = v.editor().unwrap();
        let (i, t) = v.pages.iter().enumerate().find_map(|(i, p)| p.texts.iter().find(|t| t.source.p != 0 && if body { e.own_mark(TextPos { p: t.source.p, i: t.source.begin }) } else { t.source.fixed && e.in_body(t.source.p) }).map(|t| (i, t))).unwrap();
        let c = v.to_screen(i, [t.x, t.y, t.w, t.h]);
        let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        b.app.press(x, y, NONE, 1);
        b.app.release(x, y);
        b.app.press(x, y, NONE, 2);
        b.app.release(x, y);
        b.paint();
        assert_eq!(here(&b), body);
    }
    // What is typed goes after the number and its space.
    b.app.make(Action::Habit(Habit::Note));
    b.paint();
    write(&mut b, "X");
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let s = v.current_selection().unwrap().1;
    assert!(v.editor().unwrap().logical(s.p).ends_with(" Xnota"));
}
#[test]
fn the_panel_and_the_outline_have_menus() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    let p = b.app.slides().unwrap().position.panel;
    b.app.right_click(p[0] + p[2] / 2., p[1] + p[3] - 5.);
    assert_eq!(menu(&b)[1], "Pegar");
    b.app.menu = None;
    b.app.make(Action::Impress(impress::Op::Mode(3)));
    b.paint();
    write(&mut b, "Uno\nDos");
    // «Dos» goes under «Uno».
    b.app.make(Action::Habit(Habit::OutlineLevel(false)));
    assert_eq!(b.app.slides().unwrap().num(), 1);
    b.app.make(Action::Habit(Habit::OutlineLevel(true)));
    assert_eq!(b.app.slides().unwrap().num(), 2);
}
