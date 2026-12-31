//! The trees are read back with `accesskit_consumer`, the library the adapters use, so what is
//! checked here is what Orca, NVDA or VoiceOver would get.
use super::super::tests::Bench;
use super::*;
use accesskit_consumer::{NodeRef, Tree};

fn tree(b: &mut Bench) -> Tree {
    crate::a11y::set_on(true);
    b.paint();
    Tree::new(b.app.access_tree(), true)
}
fn find<'a>(n: NodeRef<'a>, f: &dyn Fn(&NodeRef) -> bool) -> Option<NodeRef<'a>> {
    if f(&n) {
        return Some(n);
    }
    n.children().find_map(|c| find(c, f))
}
fn every<'a>(n: NodeRef<'a>, v: &mut Vec<NodeRef<'a>>) {
    v.push(n);
    n.children().for_each(|c| every(c, v));
}
fn label(n: &NodeRef) -> String {
    n.label().unwrap_or_default()
}
fn type_text(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let k = if c == '\n' { Key::Enter } else { Key::Char(c.to_lowercase().next().unwrap_or(c)) };
        b.app.key(k, Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}
fn shift() -> Mods {
    Mods { shift: true, ..Default::default() }
}

#[test]
fn nothing_is_noted_while_no_reader_listens() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    crate::a11y::set_on(false);
    b.paint();
    assert_eq!(NOTES.with(|n| n.borrow().texts.len()), 0);
    crate::a11y::set_on(true);
    b.paint();
    assert!(NOTES.with(|n| n.borrow().texts.len()) > 5);
    crate::a11y::set_on(false);
}

#[test]
fn window_bars_and_toggles() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    let t = tree(&mut b);
    let s = t.state();
    let root = s.root();
    assert_eq!(root.role(), Role::Window);
    assert!(label(&root).contains("RustyOffice") || !label(&root).is_empty());
    let tabs = find(root, &|n| n.role() == Role::TabList).expect("tabs");
    let tab = tabs.children().find(|n| n.role() == Role::Tab).expect("a tab");
    assert!(tab.is_selected() == Some(true));
    let file = find(root, &|n| n.role() == Role::Button && label(n) == "Archivo").expect("Archivo");
    assert!(file.has_popup().is_some(), "it opens a menu");
    assert_eq!(file.filtered_parent(&|_| accesskit_consumer::FilterResult::Include).map(|p| p.role()), Some(Role::Toolbar));
    let bold = find(root, &|n| label(n).starts_with("Negrita")).expect("bold has its tooltip as name");
    assert_eq!(bold.toggled(), Some(Toggled::False));
    // The document has the focus, as editable text.
    let f = s.focus().expect("focus");
    assert_eq!(f.role(), Role::MultilineTextInput);
}

#[test]
fn writer_lines_cursor_and_words() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    type_text(&mut b, "Hola mundo\nSegunda línea");
    let t = tree(&mut b);
    let s = t.state();
    let doc = s.focus().expect("focus");
    assert_eq!(doc.role(), Role::MultilineTextInput);
    assert!(doc.supports_text_ranges());
    let text = doc.document_range().text();
    assert!(text.starts_with("Hola mundo\nSegunda línea"), "{text:?}");
    // The cursor: at the end of the second line, nothing selected.
    let sel = doc.data().text_selection().expect("cursor");
    assert_eq!(sel.anchor, sel.focus);
    let run = s.node_by_tree_local_id(sel.focus.node, TreeId::ROOT).expect("run");
    assert_eq!(run.value().as_deref(), Some("Segunda línea\n"));
    assert_eq!(sel.focus.character_index, "Segunda línea".chars().count());
    let range = doc.document_range();
    let start = range.start();
    assert_eq!(start.inner_node().data().word_starts(), &[0, 5]);
    // Paragraphs group the lines.
    assert_eq!(doc.children().filter(|n| n.role() == Role::Paragraph).count(), 2);
    // Moving the cursor moves the selection in the tree.
    b.app.key(Key::Home, Mods::default(), None);
    let t = tree(&mut b);
    let sel = t.state().focus().unwrap().data().text_selection().unwrap();
    assert_eq!(sel.focus.character_index, 0);
    // Selecting a word.
    b.app.key(Key::Right, shift(), None);
    b.app.key(Key::Right, shift(), None);
    let t = tree(&mut b);
    let f = t.state().focus().unwrap();
    assert_eq!(f.text_selection().unwrap().text(), "Se");
    // A heading style makes the paragraph a heading with its level.
    b.app.key(Key::Up, Mods::default(), None);
    b.action(Action::StylesMenu);
    b.action(Action::Style(1));
    let t = tree(&mut b);
    let doc = t.state().focus().unwrap();
    let h: Vec<_> = doc.children().filter(|n| n.role() == Role::Heading).collect();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].level(), Some(1));
    assert!(h[0].children().next().unwrap().value().unwrap_or_default().starts_with("Hola mundo"));
}

/// It said it was the style of the paragraph.
#[test]
fn the_box_of_the_cell_styles_says_whose_they_are() {
    let mut b = Bench::new();
    b.action(Action::New);
    crate::a11y::set_on(true);
    b.app.paint(&mut vec![0; 1400 * 700], 1400, 700, 1.);
    let t = Tree::new(b.app.access_tree(), true);
    let state = t.state();
    let mut v = vec![];
    every(state.root(), &mut v);
    let names: Vec<String> = v.iter().map(label).filter(|n| n.starts_with("Estilo")).collect();
    assert_eq!(names, ["Estilo de la celda: Predeterminado"]);
}

#[test]
fn calc_announces_the_active_cell() {
    let mut b = Bench::new();
    b.action(Action::New);
    type_text(&mut b, "=1+2\n");
    b.app.key(Key::Up, Mods::default(), None);
    let t = tree(&mut b);
    let s = t.state();
    let cell = s.focus().expect("focus");
    assert_eq!(cell.role(), Role::Cell);
    assert_eq!(label(&cell), "A1");
    assert_eq!(cell.value().as_deref(), Some("3"));
    assert!(cell.description().unwrap_or_default().contains("=1+2"));
    let grid = cell.parent().expect("grid");
    assert_eq!(grid.role(), Role::Grid);
    assert!(!label(&grid).is_empty(), "the sheet name");
    let before = cell.id();
    b.app.key(Key::Right, Mods::default(), None);
    let t = tree(&mut b);
    let cell = t.state().focus().unwrap();
    assert_eq!(label(&cell), "B1");
    assert_ne!(cell.id(), before, "a new focus, which the reader announces");
    // Buttons that show only a symbol or a value are told by what they do.
    let mut all = vec![];
    every(t.state().root(), &mut all);
    let names: Vec<String> = all.iter().filter(|n| n.role() == Role::Button).map(label).collect();
    assert!(names.iter().any(|n| n == "Insertar hoja"), "{names:?}");
    assert!(names.iter().any(|n| n == "Cuadro de nombre: B1"), "{names:?}");
    assert!(!names.iter().any(|n| n == "+" || n == "−"), "{names:?}");
    assert!(names.iter().any(|n| n == "Letra más pequeña") && names.iter().any(|n| n == "Letra más grande"), "{names:?}");
}

#[test]
fn impress_slide_and_shape() {
    let mut b = Bench::new();
    b.app.new_presentation();
    let t = tree(&mut b);
    let f = t.state().focus().expect("focus");
    assert!(label(&f).starts_with("Diapositiva 1 de 1"), "{}", label(&f));
    // Click the title placeholder: it is selected and named.
    let r = b.app.slides().unwrap().access_slide().rect;
    b.click(r[0] + r[2] / 2., r[1] + r[3] * 0.3);
    let t = tree(&mut b);
    let f = t.state().focus().expect("focus");
    assert!(f.is_selected() == Some(true), "{:?} {}", f.role(), label(&f));
    assert!(!label(&f).is_empty());
    assert!(label(&f.parent().unwrap()).starts_with("Diapositiva 1 de 1"));
}

#[test]
fn menus_from_the_keyboard() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    b.app.key(Key::F10, Mods::default(), None);
    let t = tree(&mut b);
    let s = t.state();
    let f = s.focus().expect("focus");
    assert!(matches!(f.role(), Role::MenuItem | Role::MenuItemCheckBox));
    assert_eq!(f.parent().map(|p| p.role()), Some(Role::Menu));
    let first = label(&f);
    b.app.key(Key::Down, Mods::default(), None);
    let t = tree(&mut b);
    let f = t.state().focus().unwrap();
    assert_ne!(label(&f), first);
    // Entries tell their shortcut.
    let mut v = vec![];
    every(t.state().root(), &mut v);
    assert!(v.iter().any(|n| n.data().keyboard_shortcut() == Some("Ctrl+S") || n.data().keyboard_shortcut() == Some("Ctrl+O")));
    b.app.key(Key::Esc, Mods::default(), None);
    let t = tree(&mut b);
    assert_eq!(t.state().focus().unwrap().role(), Role::MultilineTextInput);
}

#[test]
fn dialogs_fields_and_tab() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.make(Action::Dialog(dialog::Act::Open(dialog::Open::Format)));
    let t = tree(&mut b);
    let s = t.state();
    let d = find(s.root(), &|n| n.role() == Role::Dialog).expect("dialog");
    assert!(d.is_modal());
    assert!(!label(&d).is_empty());
    let f = s.focus().expect("focus");
    assert!(f.is_descendant_of(&d), "the focus is in the dialog: {:?} {}", f.role(), label(&f));
    let first = f.id();
    b.app.key(Key::Tab, Mods::default(), None);
    let t = tree(&mut b);
    let f = t.state().focus().unwrap();
    assert_ne!(f.id(), first, "Tab moves the focus");
    let mut v = vec![];
    every(t.state().root(), &mut v);
    assert!(v.iter().any(|n| n.role() == Role::Button && label(n) == "Cancelar"));
    b.app.key(Key::Esc, Mods::default(), None);
    let t = tree(&mut b);
    assert!(find(t.state().root(), &|n| n.role() == Role::Dialog).is_none());
}

#[test]
fn passwords_are_never_told() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    type_text(&mut b, "x");
    let Some(WindowCommand::SaveAs { id, purpose, .. }) = b.app.make(Action::Password(password::Op::SaveAs)) else { panic!("save as") };
    let tmp = testdir::TempDir::new("a11y");
    let path = tmp.join("a11y.docx");
    b.app.handle_event(purpose.answer(id, Some(path)));
    assert!(b.app.dialog.is_some());
    // A frame first, as the window always draws one: it lays out the dialog's fields.
    b.paint();
    type_text(&mut b, "secreto");
    let t = tree(&mut b);
    let mut v = vec![];
    every(t.state().root(), &mut v);
    let p: Vec<String> = v.iter().filter(|n| n.role() == Role::PasswordInput).map(|n| n.value().unwrap_or_default()).collect();
    assert_eq!(p, ["•••••••", "", "", ""], "every field, the first one typed in");
    assert!(v.iter().all(|n| !n.value().unwrap_or_default().contains("secreto") && !label(n).contains("secreto")));
    b.app.key(Key::Esc, Mods::default(), None);
}

#[test]
fn f6_goes_round_the_bars() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    b.app.key(Key::F6, Mods::default(), None);
    let t = tree(&mut b);
    assert_eq!(t.state().focus().unwrap().role(), Role::Tab);
    b.app.key(Key::F6, Mods::default(), None);
    let t = tree(&mut b);
    let f = t.state().focus().unwrap();
    assert_eq!(label(&f), "Archivo");
    // The keyboard's button is outlined in the picture.
    assert!(matches!(b.app.access.pane, Some((Pane::Top, Action::Menus(menus::Go::Top(0))))));
    b.app.key(Key::Right, Mods::default(), None);
    let t = tree(&mut b);
    assert_eq!(label(&t.state().focus().unwrap()), "Editar");
    b.app.key(Key::Left, Mods::default(), None);
    b.app.key(Key::Enter, Mods::default(), None);
    let t = tree(&mut b);
    assert_eq!(t.state().focus().unwrap().parent().map(|p| p.role()), Some(Role::Menu));
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(b.app.access.pane.is_some(), "back on its button");
    b.app.key(Key::Esc, Mods::default(), None);
    let t = tree(&mut b);
    assert_eq!(t.state().focus().unwrap().role(), Role::MultilineTextInput);
    // Shift+F6 goes backwards: the status bar first.
    b.app.key(Key::F6, shift(), None);
    assert!(matches!(b.app.access.pane, Some((Pane::Footer, _))), "{:?}", b.app.access.pane);
    b.app.key(Key::F6, Mods { ctrl: true, ..Default::default() }, None);
    assert!(b.app.access.pane.is_none());
}

#[test]
fn context_menu_from_the_keyboard() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.key(Key::F10, shift(), None);
    let t = tree(&mut b);
    let f = t.state().focus().unwrap();
    assert_eq!(f.parent().map(|p| p.role()), Some(Role::Menu));
    b.key(Key::Esc, false);
    b.app.key(Key::ContextMenu, Mods::default(), None);
    assert!(b.app.menu.as_ref().is_some_and(|m| m.which.is_some()));
}

#[test]
fn a_reader_can_press_buttons_and_hears_notices() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    type_text(&mut b, "texto");
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    let t = tree(&mut b);
    let bold = find(t.state().root(), &|n| label(n).starts_with("Negrita")).unwrap().id();
    let (node, _) = t.state().locate_node(bold).unwrap();
    b.app.access_action(ActionRequest { action: Ax::Click, target_tree: TreeId::ROOT, target_node: node, data: None });
    let t = tree(&mut b);
    let bold = find(t.state().root(), &|n| label(n).starts_with("Negrita")).unwrap();
    assert_eq!(bold.toggled(), Some(Toggled::True));
    b.app.notify("Guardado");
    let t = tree(&mut b);
    let n = find(t.state().root(), &|n| n.role() == Role::Status && label(n) == "Guardado").expect("live status");
    assert_eq!(n.live(), Live::Polite);
}

#[test]
fn text_fields_take_values() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    type_text(&mut b, "uno dos uno");
    b.app.key(Key::Char('f'), Mods { ctrl: true, ..Default::default() }, None);
    let t = tree(&mut b);
    let f = t.state().focus().expect("focus");
    assert_eq!(f.role(), Role::SearchInput);
    let (node, _) = t.state().locate_node(f.id()).unwrap();
    b.app.access_action(ActionRequest { action: Ax::SetValue, target_tree: TreeId::ROOT, target_node: node, data: Some(ActionData::Value("uno".into())) });
    let t = tree(&mut b);
    assert_eq!(t.state().focus().unwrap().value().as_deref(), Some("uno"));
}

/// The guide of F1: the search has the focus, and the sentences of the steps are read as well as their buttons.
#[test]
fn the_guide_is_read() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.key(Key::F1, Mods::default(), None);
    let t = tree(&mut b);
    let s = t.state();
    assert!(matches!(s.focus().expect("focus").role(), Role::TextInput | Role::SearchInput), "{:?}", s.focus().unwrap().role());
    let mut v = vec![];
    every(s.root(), &mut v);
    let said: Vec<String> = v.iter().map(|n| if label(n).is_empty() { n.value().unwrap_or_default() } else { label(n) }).collect();
    for w in ["Guía de uso", "Abrir y guardar", "Archivo > Abrir…", "3. Para cambiarle el nombre"] {
        assert!(said.iter().any(|x| x.starts_with(w)), "{w}: {said:?}");
    }
    crate::a11y::set_on(false);
}

/// The strip that offers the ribbon the first time, and the one of the donations.
#[test]
fn the_strips_are_read() {
    for offer in [true, false] {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        b.app.offer = offer.then_some(false);
        (b.app.warning, b.app.donate) = (true, crate::support::link(crate::support::DONATE_URL));
        let band = if offer { &crate::ui::offer::BAND } else { &crate::support::DONATIONS };
        let t = tree(&mut b);
        let mut v = vec![];
        every(t.state().root(), &mut v);
        for s in [band.main, band.link, "Cerrar"] {
            assert!(v.iter().any(|n| n.role() == Role::Button && label(n) == s), "{s}");
        }
        assert!(v.iter().any(|n| n.value().is_some_and(|s| s.starts_with(band.lines[0]))));
    }
    crate::a11y::set_on(false);
}

/// What covers the window under a dialog is not told as one more control of it.
#[test]
fn a_backdrop_is_not_a_control() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.make(Action::Common(super::super::common::Op::Preferences));
    let t = tree(&mut b);
    let mut all = vec![];
    every(t.state().root(), &mut all);
    let tabs = all.iter().filter(|n| n.role() == Role::Tab && label(n) == "General").count();
    assert_eq!(tabs, 1);
    // Nothing that can be pressed is called as all the texts together.
    let long: Vec<String> = all.iter().filter(|n| matches!(n.role(), Role::Tab | Role::CheckBox | Role::Button)).map(label).filter(|l| l.contains("Escritura") && l.contains("Aceptar")).collect();
    assert!(long.is_empty(), "{long:?}");
}

/// Every control of the cell format has the name that is seen next to it, and not that of a list
/// at its side.
#[test]
fn controls_of_the_cell_format_have_their_names() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.make(Action::Dialog(dialog::Act::Open(dialog::Open::Format)));
    let names = |b: &mut Bench| {
        let t = tree(b);
        let mut v = vec![];
        let s = t.state();
        every(find(s.root(), &|n| n.role() == Role::Dialog).expect("dialog"), &mut v);
        v.iter().filter(|n| matches!(n.role(), Role::TextInput | Role::ComboBox | Role::ListBox | Role::CheckBox)).map(|n| format!("{:?} {}", n.role(), label(n))).collect::<Vec<_>>()
    };
    for category in 0..11u16 {
        b.app.make(Action::Dialog(dialog::Act::Choose(10, category)));
        let v = names(&mut b);
        assert_eq!(v[0], "ListBox Categoría", "{category}");
        let first = ["", "TextInput Decimales", "TextInput Decimales", "TextInput Decimales", "ListBox Tipo", "ListBox Tipo", "TextInput Decimales", "ListBox Tipo", "TextInput Decimales", "", "TextInput Código"][category as usize];
        assert_eq!(v.get(1).map_or("", String::as_str), first, "{category}");
        assert!(category != 10 || v[2] == "ListBox Los que usa el libro y los más usados", "{v:?}");
    }
    for (tab, some) in [(1u16, "TextInput Girar (grados, de -90 a 90)"), (2, "TextInput Tamaño"), (3, "ComboBox Línea: Fino"), (4, "ComboBox Relleno: Un solo color"), (5, "CheckBox Ocultar la fórmula")] {
        b.app.make(Action::Dialog(dialog::Act::Choose(0, tab)));
        let v = names(&mut b);
        assert!(v.iter().any(|x| x == some) && v.iter().all(|x| x.contains(' ') && !x.ends_with(' ')), "{v:?}");
    }
}
/// Every field of a dialog has a name of its own: never an option of the list beside it, nor what another
/// control has now.
#[test]
fn fields_are_not_named_as_an_option() {
    use dialog::Open::*;
    let mut b = Bench::new();
    b.action(Action::New);
    let fields = |b: &mut Bench| {
        let t = tree(b);
        let mut v = vec![];
        every(t.state().root(), &mut v);
        v.iter().filter(|n| matches!(n.role(), Role::TextInput | Role::ComboBox | Role::PasswordInput)).map(label).collect::<Vec<_>>()
    };
    b.app.make(Action::Dialog(dialog::Act::Open(Format)));
    b.app.make(Action::Dialog(dialog::Act::Choose(10, 10)));
    let v = fields(&mut b);
    assert!(v.iter().any(|n| n == "Código") && !v.iter().any(|n| n == "Fecha"), "{v:?}");
    b.app.key(Key::Esc, Mods::default(), None);
    b.app.make(Action::Dialog(dialog::Act::Open(NewConditional)));
    let v = fields(&mut b);
    assert!(v.iter().filter(|n| n.starts_with("Valor")).count() == 2, "{v:?}");
    b.app.key(Key::Esc, Mods::default(), None);
    for o in [Borders, NewConditional, Validation, NewChart, Link, Series, Sort, Protect(Some(0)), Protect(None), Names, Standard(0), SheetPrint, SheetPaper, NewCellStyle] {
        b.app.make(Action::Dialog(dialog::Act::Open(o)));
        let v = fields(&mut b);
        assert!(!v.iter().any(|n| n.is_empty() || n == "Campo de texto"), "{v:?}");
        b.app.key(Key::Esc, Mods::default(), None);
    }
    // Those of a panel, also the ones without the keyboard.
    b.app.make(Action::Data(data::DataAction::GoalSeek));
    let v = fields(&mut b);
    assert!(["Celda con la fórmula", "Valor buscado", "Celda variable"].iter().all(|x| v.iter().any(|n| n == x)), "{v:?}");
}

/// What shows only a sign, a sample or what it has now says what it is, and a row says if it is the chosen one.
#[test]
fn signs_lists_and_rows_say_what_they_are() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    type_text(&mut b, "Hola");
    let told = |b: &mut Bench| {
        let t = tree(b);
        let mut v = vec![];
        every(t.state().root(), &mut v);
        v.iter().map(|n| (n.role(), label(n), n.toggled(), n.is_selected())).collect::<Vec<_>>()
    };
    let has = |v: &[(Role, String, Option<Toggled>, Option<bool>)], r: Role, s: &str| v.iter().any(|x| x.0 == r && x.1 == s);
    b.action(Action::Find);
    let v = told(&mut b);
    for s in ["Todos los resultados", "Buscar y reemplazar", "Distinguir mayúsculas (Alt+C)", "Buscar por formato y estilo (Alt+F)"] {
        assert!(has(&v, Role::Button, s), "{s}: {v:?}");
    }
    b.action(Action::CloseSearch);
    // Preferences: its tabs, and what is chosen from a list with what it is for.
    b.app.make(Action::Common(common::Op::Preferences));
    let v = told(&mut b);
    assert_eq!(v.iter().filter(|x| x.0 == Role::Tab && x.3 == Some(true)).count(), 2, "that of the document and its own: {v:?}");
    assert!(v.iter().any(|x| x.0 == Role::ComboBox && x.1.contains(": ")), "{v:?}");
    b.key(Key::Esc, false);
    // The rows of printing have the keyboard, and say what they have.
    b.app.make(Action::Print);
    b.wait();
    let t = tree(&mut b);
    let f = t.state().focus().expect("focus");
    assert!(f.role() == Role::Group && !label(&f).is_empty(), "{:?} {}", f.role(), label(&f));
    let v = told(&mut b);
    assert!(v.iter().any(|x| x.0 == Role::RadioButton && x.2 == Some(Toggled::True)) && has(&v, Role::Button, "Copias: Más"), "{v:?}");
    crate::a11y::set_on(false);
}
/// In the list of signs for a slide, the tick is a sign as any other.
#[test]
fn a_tick_to_put_has_a_name() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.wait();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(super::super::impress::Op::Extra(super::super::impress::OpX::Obj(super::super::impress::OpO::ListMenu))));
    let t = tree(&mut b);
    let mut v = vec![];
    every(t.state().root(), &mut v);
    let v: Vec<String> = v.iter().filter(|n| matches!(n.role(), Role::MenuItem | Role::MenuItemCheckBox)).map(label).collect();
    assert!(v.len() > 5 && v.iter().any(|s| s == "✓") && v.iter().all(|s| !s.is_empty()), "{v:?}");
    crate::a11y::set_on(false);
}

/// The panels beside the document are one more stop of F6: the arrows go through them, Enter does what is there and Esc goes back.
#[test]
fn f6_goes_into_the_panels() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    type_text(&mut b, "Uno");
    b.app.make(Action::WriterLayout(writer_layout::Am::Styles));
    b.paint();
    let panel = |b: &Bench| matches!(b.app.access.pane, Some((Pane::Panel, _)));
    for _ in 0..6 {
        if !panel(&b) {
            b.key(Key::F6, false);
        }
    }
    assert!(panel(&b));
    let on = |b: &mut Bench| {
        let t = tree(b);
        let f = t.state().focus().expect("focus");
        (f.role(), label(&f))
    };
    let title = crate::lang::style_name("Título 1", false);
    for _ in 0..30 {
        if on(&mut b).1 == title {
            break;
        }
        // Those that nothing uses are folded.
        let folded = on(&mut b).1.starts_with('▸');
        b.key(if folded { Key::Enter } else { Key::Down }, false);
    }
    assert_eq!(on(&mut b), (Role::ListBoxOption, title));
    let edge = b.app.areas.iter().find(|z| Some(z.1) == b.app.access.pane.map(|p| p.1)).unwrap().0;
    assert!(edge[2] > 60.);
    b.key(Key::Enter, false);
    b.paint();
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    assert_eq!(v.heading_levels().len(), 1, "it is a heading now");
    b.key(Key::Esc, false);
    assert!(b.app.access.pane.is_none());
    crate::a11y::set_on(false);
}

/// While an order is looked for, what is told is the one that would be done, and with the arrows the next one.
#[test]
fn the_order_that_is_found_is_told() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    b.app.make(Action::Shared(shared::Cmd::Palette));
    let on = |b: &mut Bench| {
        let t = tree(b);
        let f = t.state().focus().expect("focus");
        (f.role(), label(&f))
    };
    assert_eq!(on(&mut b).0, Role::TextInput, "first, its box");
    type_text(&mut b, "salto de pagina");
    let first = on(&mut b);
    assert!(first.0 == Role::ListBoxOption && first.1.contains("Salto de página"), "{first:?}");
    type_text(&mut b, " ");
    b.key(Key::Backspace, false);
    for _ in 0..9 {
        b.key(Key::Backspace, false);
    }
    let one = on(&mut b);
    b.key(Key::Down, false);
    let two = on(&mut b);
    assert!(one.0 == Role::ListBoxOption && two.0 == Role::ListBoxOption && one.1 != two.1, "{one:?} {two:?}");
    b.key(Key::Up, false);
    assert_eq!(on(&mut b), one);
    crate::a11y::set_on(false);
}
/// The fields of a panel are in its round: one types in them, and goes on with Tab, F6 or Esc.
#[test]
fn f6_goes_into_the_fields_of_the_panels() {
    let mut b = Bench::new();
    b.action(Action::NewDocument);
    type_text(&mut b, "uno dos uno");
    b.app.make(Action::Find);
    b.app.make(Action::ReplaceField);
    b.key(Key::F6, false);
    assert!(b.app.focus.is_none(), "it left the field");
    for _ in 0..8 {
        if !matches!(b.app.access.pane, Some((Pane::Panel, _))) {
            b.key(Key::F6, false);
        }
    }
    let on = |b: &mut Bench| {
        let t = tree(b);
        label(&t.state().focus().expect("focus"))
    };
    assert_eq!((on(&mut b).as_str(), b.app.focus), ("Buscar", Some(FieldId::Search)));
    type_text(&mut b, "uno");
    assert_eq!(b.app.query.as_ref().unwrap().text, "uno");
    let mut names = vec![];
    while names.len() < 30 && b.app.focus != Some(FieldId::ReplaceField) {
        b.key(Key::Tab, false);
        names.push(on(&mut b));
    }
    assert!(names.iter().any(|n| n == "Buscar y reemplazar") && names.last().unwrap() == "Reemplazar por", "{names:?}");
    type_text(&mut b, "tres");
    assert_eq!(b.app.replacement.as_ref().unwrap().text, "tres");
    b.key(Key::Tab, false);
    b.key(Key::Tab, false);
    assert_eq!((on(&mut b).as_str(), b.app.focus), ("Reemplazar todo", None));
    b.key(Key::Enter, false);
    b.app.key(Key::Tab, shift(), None);
    b.app.key(Key::Tab, shift(), None);
    assert_eq!(b.app.focus, Some(FieldId::ReplaceField));
    // On from the field, and what is typed next is for the document.
    b.key(Key::F6, false);
    assert!(b.app.focus.is_none() && !matches!(b.app.access.pane, Some((Pane::Panel, _))));
    b.app.access.pane = None;
    type_text(&mut b, "!");
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let s: String = v.pages.iter().flat_map(|p| &p.texts).map(|t| t.shape.text.to_string()).collect();
    assert!(s.contains("tres dos tres") && s.contains('!'), "{s}");
    crate::a11y::set_on(false);
}
