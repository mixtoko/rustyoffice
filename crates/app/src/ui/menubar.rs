//! The menu bar of the Mac, at the top of the screen. An entry does what its keys do, and those
//! come from the same table as everywhere else (`keys`), so there is nothing here to keep in step.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::*;
use crate::component::Component;
use std::ffi::CStr;

/// What an entry of ours asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Order(pub u8);
#[derive(Debug, PartialEq)]
pub enum Item {
    Rule,
    Order { text: String, order: Order, keys: Option<(char, usize)> },
    /// Seen to by the system.
    System { text: String, selector: &'static CStr, keys: Option<(char, usize)> },
    /// The list of recent documents.
    Recent { text: String },
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Plain,
    Window,
    Help,
}
#[derive(Debug, PartialEq)]
pub struct Menu {
    pub title: String,
    pub role: Role,
    pub items: Vec<Item>,
}

const SHIFT: usize = 1 << 17;
const CONTROL: usize = 1 << 18;
const OPTION: usize = 1 << 19;
const COMMAND: usize = 1 << 20;

const ABOUT: Order = Order(1);
const PREFERENCES: Order = Order(2);
const QUIT: Order = Order(3);
const OPEN: Order = Order(4);
const CLOSE: Order = Order(5);
const EXPORT: Order = Order(6);
const SHORTCUTS: Order = Order(7);
/// From here on, `KEYED[order - FIRST]`.
const FIRST: u8 = 20;
/// Entries that are a combination of the table. The second is for when it has none.
const KEYED: [(Action, &str); 12] = [
    (Action::NewCustom, "Ctrl+Mayús+N"),
    (Action::Save, "Ctrl+S"),
    (Action::SaveAs, "Ctrl+Mayús+S"),
    (Action::Print, "Ctrl+P"),
    (Action::Undo, "Ctrl+Z"),
    (Action::Redo, "Ctrl+Mayús+Z"),
    (Action::Cut, "Ctrl+X"),
    (Action::Copy, "Ctrl+C"),
    (Action::Paste, "Ctrl+V"),
    (Action::PasteValues, "Ctrl+Mayús+V"),
    (Action::All, "Ctrl+A"),
    (Action::Find, "Ctrl+F"),
];

/// A combination of the table that is a character, as the keyboard would send it.
fn pressed(s: &str) -> Option<(Key, Mods)> {
    let mut p: Vec<&str> = s.split('+').collect();
    let mut key = p.pop()?.chars();
    let c = key.next()?;
    let m = Mods { ctrl: p.contains(&"Ctrl"), shift: p.contains(&"Mayús"), alt: p.contains(&"Alt") };
    key.next().is_none().then_some((Key::Char(c.to_lowercase().next()?), m))
}
/// The same for a menu of the system: its character, and which keys go with it.
fn equivalent(s: &str) -> Option<(char, usize)> {
    let (Key::Char(c), m) = pressed(s)? else { return None };
    let mask = [(m.ctrl, COMMAND), (m.shift, SHIFT), (m.alt, OPTION)].into_iter().filter(|x| x.0).map(|x| x.1).sum();
    Some((c, mask))
}

/// The bar of an app, whole or as the launcher has it; `keys` says the combination of each entry
/// of `KEYED`.
fn menus(c: Component, editor: bool, keys: impl Fn(usize) -> &'static str) -> Vec<Menu> {
    let tr = |s: &str| crate::lang::tr(s).to_string();
    let order = |s: &str, order: Order, k: &str| Item::Order { text: tr(s), order, keys: equivalent(k) };
    let keyed = |s: &str, a: Action| {
        let i = KEYED.iter().position(|k| k.0 == a).unwrap_or(0);
        order(s, Order(FIRST + i as u8), keys(i))
    };
    let system = |text: String, selector: &'static CStr, keys: Option<(char, usize)>| Item::System { text, selector, keys };
    let name = c.name();
    let mut app = vec![];
    if editor {
        app.extend([order("Acerca de RustyOffice…", ABOUT, ""), Item::Rule, Item::Order { text: tr("Preferencias…"), order: PREFERENCES, keys: Some((',', COMMAND)) }, Item::Rule]);
    }
    app.extend([
        system(trf!("Ocultar {}", name), c"hide:", Some(('h', COMMAND))),
        system(tr("Ocultar los demás"), c"hideOtherApplications:", Some(('h', COMMAND | OPTION))),
        system(tr("Mostrar todo"), c"unhideAllApplications:", None),
        Item::Rule,
        Item::Order { text: trf!("Salir de {}", name), order: QUIT, keys: Some(('q', COMMAND)) },
    ]);
    let mut file = vec![];
    if editor {
        file.push(keyed("Nuevo", Action::NewCustom));
    }
    file.extend([Item::Order { text: tr("Abrir…"), order: OPEN, keys: Some(('o', COMMAND)) }, Item::Recent { text: tr("Abrir reciente") }, Item::Rule, Item::Order { text: tr("Cerrar"), order: CLOSE, keys: Some(('w', COMMAND)) }]);
    if editor {
        file.extend([keyed("Guardar", Action::Save), keyed("Guardar como…", Action::SaveAs), Item::Rule, order("Exportar a PDF…", EXPORT, ""), keyed("Imprimir…", Action::Print)]);
    }
    let menu = |title: &str, role, items| Menu { title: tr(title), role, items };
    // The system shows its own name on the first one.
    let mut v = vec![Menu { title: name.to_string(), role: Role::Plain, items: app }, menu("Archivo", Role::Plain, file)];
    if editor {
        v.push(menu(
            "Editar",
            Role::Plain,
            vec![
                keyed("Deshacer", Action::Undo),
                keyed("Rehacer", Action::Redo),
                Item::Rule,
                keyed("Cortar", Action::Cut),
                keyed("Copiar", Action::Copy),
                keyed("Pegar", Action::Paste),
                keyed("Pegar sin formato", Action::PasteValues),
                keyed("Seleccionar todo", Action::All),
                Item::Rule,
                keyed("Buscar", Action::Find),
            ],
        ));
    }
    v.push(menu("Ver", Role::Plain, vec![system(tr("Pantalla completa"), c"toggleFullScreen:", Some(('f', COMMAND | CONTROL)))]));
    v.push(menu(
        "Ventana",
        Role::Window,
        vec![system(tr("Minimizar"), c"performMiniaturize:", Some(('m', COMMAND))), system(tr("Zoom"), c"performZoom:", None), Item::Rule, system(tr("Traer todo al frente"), c"arrangeInFront:", None)],
    ));
    if editor {
        v.push(menu("Ayuda", Role::Help, vec![order("Atajos de teclado…", SHORTCUTS, "")]));
    }
    v
}
/// With the usual combinations: the launcher's, and what the tests build.
pub fn basic(c: Component) -> Vec<Menu> {
    menus(c, c != Component::Office, |i| KEYED[i].1)
}
/// The message of the system that does the same in one of its own text fields.
pub fn standard(o: Order) -> Option<&'static CStr> {
    match KEYED.get(usize::from(o.0.checked_sub(FIRST)?))?.0 {
        Action::Undo => Some(c"undo:"),
        Action::Redo => Some(c"redo:"),
        Action::Cut => Some(c"cut:"),
        Action::Copy => Some(c"copy:"),
        Action::Paste | Action::PasteValues => Some(c"paste:"),
        Action::All => Some(c"selectAll:"),
        _ => None,
    }
}
/// What the few entries of the launcher do, or of any window without documents.
pub fn basic_order<P: crate::window::Screen>(p: &mut P, o: Order) -> Option<WindowCommand> {
    let ctrl = Mods { ctrl: true, ..Default::default() };
    match o {
        QUIT => p.quit(),
        OPEN => p.key(Key::Char('o'), ctrl, None),
        CLOSE => p.key(Key::Char('w'), ctrl, None),
        _ => None,
    }
}

impl App {
    fn menubar_keys(&self, i: usize) -> &'static str {
        let (a, usual) = KEYED[i];
        match self.keys_of(a) {
            "" => usual,
            k => k,
        }
    }
    pub(crate) fn menubar(&self) -> Vec<Menu> {
        menus(self.suite.component, true, |i| self.menubar_keys(i))
    }
    /// Changes when the bar has to be made again: another language or another set of shortcuts.
    pub(crate) fn menubar_stamp(&self) -> (u8, bool) {
        (crate::lang::lang() as u8, self.libreoffice_keys())
    }
    pub(crate) fn menubar_order(&mut self, o: Order) -> Option<WindowCommand> {
        if let Some(i) = o.0.checked_sub(FIRST).map(usize::from).filter(|i| *i < KEYED.len()) {
            let (k, m) = pressed(self.menubar_keys(i))?;
            return self.key(k, m, None);
        }
        let a = match o {
            ABOUT => Action::Help(help::Ay::About),
            PREFERENCES => Action::Common(common::Op::Preferences),
            EXPORT => Action::ExportPdf,
            SHORTCUTS => Action::Keys(keys::Do::Help),
            OPEN => Action::Open,
            _ => return basic_order(self, o),
        };
        // With a dialog in front, what is behind waits, as with the menus of the window.
        if self.modal() { None } else { self.make(a) }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::lang::{set_global, Lang};

    fn find(v: &[Menu], s: &str) -> (Order, Option<(char, usize)>) {
        v.iter().flat_map(|m| &m.items).find_map(|i| match i {
            Item::Order { text, order, keys } if text == s => Some((*order, *keys)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no «{s}»"))
    }

    #[test]
    fn entries_have_the_keys_of_the_table() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        let v = b.app.menubar();
        assert_eq!(v.iter().map(|m| m.title.as_str()).collect::<Vec<_>>()[1..], ["Archivo", "Editar", "Ver", "Ventana", "Ayuda"]);
        // In Spanish Ctrl+N is bold.
        assert_eq!(find(&v, "Nuevo").1, Some(('n', COMMAND | SHIFT)));
        assert_eq!(find(&v, "Guardar").1, Some(('s', COMMAND)));
        set_global(Lang::En);
        assert_eq!(find(&b.app.menubar(), "New").1, Some(('n', COMMAND)));
        set_global(Lang::Es);
        let before = b.app.menubar_stamp();
        b.app.libre_keys.set(Some(true));
        assert_ne!(before, b.app.menubar_stamp());
        assert_eq!(find(&b.app.menubar(), "Seleccionar todo").1, Some(('e', COMMAND)));
        // No combination twice, nor one of the system's.
        for c in crate::component::ALL {
            let v = basic(c);
            let mut keys: Vec<_> = v.iter().flat_map(|m| &m.items).filter_map(|i| match i {
                Item::Order { keys, .. } | Item::System { keys, .. } => *keys,
                _ => None,
            }).collect();
            let n = keys.len();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), n);
        }
    }
    #[test]
    fn entries_do_what_the_keys_do() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        for c in "hola".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        let v = b.app.menubar();
        let run = |b: &mut Bench, s: &str| b.app.menubar_order(find(&v, s).0);
        run(&mut b, "Seleccionar todo");
        assert_eq!(run(&mut b, "Copiar"), Some(WindowCommand::Copy("hola".into())));
        assert_eq!(run(&mut b, "Pegar"), Some(WindowCommand::Paste));
        assert_eq!(run(&mut b, "Abrir…"), Some(WindowCommand::Dialog));
        run(&mut b, "Preferencias…");
        assert!(b.app.common.dialog.is_some());
        // Behind the dialog nothing moves.
        assert_eq!(run(&mut b, "Exportar a PDF…"), None);
        assert!(b.app.imp.dialog.is_none());
        b.key(Key::Esc, false);
        // Quitting with changes asks.
        assert_eq!(run(&mut b, "Salir de RustyOffice"), None);
        assert!(b.app.prompt.is_some());
    }
    #[test]
    fn combinations() {
        assert_eq!(pressed("Ctrl+Mayús+S"), Some((Key::Char('s'), Mods { ctrl: true, shift: true, alt: false })));
        assert_eq!(equivalent("Ctrl+Alt+K"), Some(('k', COMMAND | OPTION)));
        assert_eq!(equivalent(""), None);
        assert_eq!(equivalent("F5"), None);
    }
}
