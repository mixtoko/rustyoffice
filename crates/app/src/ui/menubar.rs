//! The menu bar of the Mac, at the top of the screen. Its menus are those of the window
//! (`menus`), with what the system expects added. An entry with keys does what its keys do, and
//! those come from the same table as everywhere else (`keys`), so there is nothing here to keep
//! in step.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::menus::{named, outline, Entry, Kind};
use super::*;
use crate::component::Component;
use std::ffi::CStr;

/// What an entry of ours asks for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Order(pub u16);
#[derive(Debug, PartialEq)]
pub enum Item {
    Rule,
    Order { text: String, order: Order, keys: Option<(char, usize)> },
    /// Seen to by the system.
    System { text: String, selector: &'static CStr, keys: Option<(char, usize)> },
    /// The list of recent documents.
    Recent { text: String },
    /// A menu inside this one.
    Sub { text: String, items: Vec<Item> },
}
/// What the bar depends on: the language, the set of shortcuts, those of the user and the kind of
/// document.
pub type Stamp = (u8, u8, u32, u8);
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
/// From here on, `KEYED[order - FIRST]`.
const FIRST: u16 = 20;
/// And from this times one plus the kind of document, the place in its `outline`.
const TABLE: u16 = 1024;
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

/// The entries of a menu of the window. `n` counts the orders of its bar so far.
fn entries(k: Kind, v: Vec<Entry>, n: &mut u16, keys: &impl Fn(Action, &'static str) -> &'static str) -> Vec<Item> {
    let mut o = vec![];
    for e in v {
        match e {
            Entry::Line => o.push(Item::Rule),
            Entry::Sub(s, v) => o.push(Item::Sub { text: named(s).to_string(), items: entries(k, v, n, keys) }),
            Entry::Order(s, a) => {
                *n += 1;
                let (order, keys) = match a {
                    // They are in the menu of the app.
                    Action::Help(help::Ay::About) | Action::Common(common::Op::Preferences) => continue,
                    Action::Open => (OPEN, equivalent(keys(a, "Ctrl+O"))),
                    Action::CloseCurrent => (CLOSE, equivalent(keys(a, "Ctrl+W"))),
                    Action::ExportPdf => (EXPORT, None),
                    _ => match KEYED.iter().position(|x| x.0 == a) {
                        Some(i) => (Order(FIRST + i as u16), equivalent(keys(a, KEYED[i].1))),
                        None => (Order(TABLE * (1 + k as u16) + *n - 1), None),
                    },
                };
                o.push(Item::Order { text: named(s).to_string(), order, keys });
                if a == Action::Open {
                    o.push(Item::Recent { text: crate::lang::tr("Abrir reciente").to_string() });
                }
            }
        }
    }
    while matches!(o.last(), Some(Item::Rule)) {
        o.pop();
    }
    o
}
/// The order at a place of the bar of a kind of document.
fn placed(o: Order) -> Option<(Kind, Action)> {
    fn walk(v: &[Entry], n: &mut u16) -> Option<Action> {
        v.iter().find_map(|e| match e {
            Entry::Line => None,
            Entry::Sub(_, v) => walk(v, n),
            Entry::Order(_, a) => {
                let here = *n == 0;
                *n = n.wrapping_sub(1);
                here.then_some(*a)
            }
        })
    }
    let k = *super::menus::KINDS.get(usize::from((o.0 / TABLE).checked_sub(1)?))?;
    let mut n = o.0 % TABLE;
    outline(k).iter().find_map(|(_, v)| walk(v, &mut n)).map(|a| (k, a))
}

/// The bar of an app, whole or as the launcher has it; `keys` says the combination of an order
/// that usually has this one.
fn menus(c: Component, kind: Option<Kind>, keys: impl Fn(Action, &'static str) -> &'static str) -> Vec<Menu> {
    let editor = kind.is_some();
    let tr = |s: &str| crate::lang::tr(s).to_string();
    let order = |s: &str, order: Order, k: &str| Item::Order { text: tr(s), order, keys: equivalent(k) };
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
    let menu = |title: String, role, items| Menu { title, role, items };
    // The system shows its own name on the first one.
    let mut v = vec![menu(name.to_string(), Role::Plain, app)];
    let full = system(tr("Pantalla completa"), c"toggleFullScreen:", Some(('f', COMMAND | CONTROL)));
    let window = menu(
        tr("Ventana"),
        Role::Window,
        vec![system(tr("Minimizar"), c"performMiniaturize:", Some(('m', COMMAND))), system(tr("Zoom"), c"performZoom:", None), Item::Rule, system(tr("Traer todo al frente"), c"arrangeInFront:", None)],
    );
    let Some(k) = kind else {
        let file = vec![Item::Order { text: tr("Abrir…"), order: OPEN, keys: Some(('o', COMMAND)) }, Item::Recent { text: tr("Abrir reciente") }, Item::Rule, Item::Order { text: tr("Cerrar"), order: CLOSE, keys: Some(('w', COMMAND)) }];
        v.extend([menu(tr("Archivo"), Role::Plain, file), menu(tr("Ver"), Role::Plain, vec![full]), window]);
        return v;
    };
    let mut n = 0;
    let (view, help, ours) = (tr("Ver"), tr("Ayuda"), tr("Ventana"));
    let (mut full, mut window) = (Some(full), Some(window));
    for (title, rows) in outline(k) {
        let mut items = entries(k, rows, &mut n, &keys);
        if title == view {
            if !items.is_empty() {
                items.push(Item::Rule);
            }
            items.extend(full.take());
        }
        if title == ours {
            // The system adds the open windows itself.
            if let Some(mut w) = window.take() {
                w.items.push(Item::Rule);
                w.items.extend(items);
                v.push(w);
            }
            continue;
        }
        let last = title == help;
        v.push(menu(title.to_string(), if last { Role::Help } else { Role::Plain }, items));
    }
    v
}
/// With the usual combinations: the launcher's, and what the tests build.
pub fn basic(c: Component) -> Vec<Menu> {
    menus(c, Kind::of(c), |_, usual| usual)
}
/// The message of the system that does the same in one of its own text fields.
pub fn standard(o: Order) -> Option<&'static CStr> {
    match KEYED.get(usize::from(o.0.checked_sub(FIRST)?))?.0 {
        Action::Undo => Some(c"undo:"),
        Action::Redo => Some(c"redo:"),
        Action::Cut => Some(c"cut:"),
        Action::Copy => Some(c"copy:"),
        Action::Paste | Action::PasteValues | Action::PasteAs(_) => Some(c"paste:"),
        Action::All => Some(c"selectAll:"),
        _ => None,
    }
}
/// What the few entries of the launcher do, or of any window without documents.
pub fn basic_order<P: crate::window::Screen>(p: &mut P, o: Order) -> Option<WindowCommand> {
    let ctrl = Mods { ctrl: true, ..Default::default() };
    match o {
        QUIT => Some(WindowCommand::Leave),
        OPEN => p.key(Key::Char('o'), ctrl, None),
        CLOSE => p.key(Key::Char('w'), ctrl, None),
        _ => None,
    }
}

impl App {
    fn menubar_keys(&self, a: Action, usual: &'static str) -> &'static str {
        self.shown_keys(Some(a), usual)
    }
    pub(crate) fn menubar(&self) -> Vec<Menu> {
        menus(self.suite.component, Some(self.menus_kind()), |a, usual| self.menubar_keys(a, usual))
    }
    /// Changes when the bar has to be made again: another language, another set
    /// of shortcuts or another kind of document.
    pub(crate) fn menubar_stamp(&self) -> Stamp {
        (crate::lang::lang() as u8, self.key_set() as u8, self.own_keys.version(), self.menus_kind() as u8)
    }
    pub(crate) fn menubar_order(&mut self, o: Order) -> Option<WindowCommand> {
        if let Some(i) = o.0.checked_sub(FIRST).map(usize::from).filter(|i| *i < KEYED.len()) {
            let (a, usual) = KEYED[i];
            return match pressed(self.menubar_keys(a, usual)) {
                Some((k, m)) => self.key(k, m, None),
                // The user took its keys away, or gave it one that is not a character.
                None if self.modal() => None,
                None => self.make(a),
            };
        }
        if let Some((k, a)) = placed(o) {
            // The bar may be that of a tab that is no longer in front.
            return if self.modal() || k != self.menus_kind() { None } else { self.order_now(a) };
        }
        let a = match o {
            ABOUT => Action::Help(help::Ay::About),
            PREFERENCES => Action::Common(common::Op::Preferences),
            EXPORT => Action::ExportPdf,
            OPEN => Action::Open,
            CLOSE if !self.tabs.is_empty() => Action::CloseCurrent,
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
        fn inside(v: &[Item], s: &str) -> Option<(Order, Option<(char, usize)>)> {
            v.iter().find_map(|i| match i {
                Item::Order { text, order, keys } if text == s => Some((*order, *keys)),
                Item::Sub { items, .. } => inside(items, s),
                _ => None,
            })
        }
        v.iter().find_map(|m| inside(&m.items, s)).unwrap_or_else(|| panic!("no «{s}»"))
    }

    #[test]
    fn entries_have_the_keys_of_the_table() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        let v = b.app.menubar();
        assert_eq!(v.iter().map(|m| m.title.as_str()).collect::<Vec<_>>()[1..], ["Archivo", "Editar", "Ver", "Insertar", "Formato", "Tabla", "Herramientas", "Ventana", "Ayuda"]);
        // In Spanish Ctrl+N is bold.
        assert_eq!(find(&v, "Nuevo").1, Some(('n', COMMAND | SHIFT)));
        assert_eq!(find(&v, "Guardar").1, Some(('s', COMMAND)));
        set_global(Lang::En);
        assert_eq!(find(&b.app.menubar(), "New").1, Some(('n', COMMAND)));
        set_global(Lang::Es);
        let before = b.app.menubar_stamp();
        b.app.key_set.set(Some(keys::Set::LibreOffice));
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
        assert_eq!(b.app.menubar_order(EXPORT), None);
        assert!(b.app.imp.dialog.is_none());
        b.key(Key::Esc, false);
        // Quitting with changes asks.
        assert_eq!(run(&mut b, "Salir de RustyOffice"), Some(WindowCommand::Leave));
        assert_eq!(b.app.quit(), None);
        assert!(b.app.prompt.is_some());
    }
    /// Every entry has its own number, which gives its order back; what cannot be done is not.
    #[test]
    fn entries_of_the_window() {
        fn orders(v: &[Item], o: &mut Vec<Order>) {
            for i in v {
                match i {
                    Item::Order { order, .. } => o.push(*order),
                    Item::Sub { items, .. } => orders(items, o),
                    _ => {}
                }
            }
        }
        for k in super::super::menus::KINDS {
            let mut o = vec![];
            menus(Component::Writer, Some(k), |_, usual| usual).iter().for_each(|m| orders(&m.items, &mut o));
            o.retain(|o| o.0 >= TABLE);
            assert!(k == Kind::Viewer || k == Kind::Empty || o.len() > 40, "{k:?}: {}", o.len());
            let actions: Vec<_> = o.iter().map(|o| placed(*o).unwrap_or_else(|| panic!("{o:?}"))).collect();
            assert!(actions.iter().all(|a| a.0 == k));
            o.sort_unstable_by_key(|o| o.0);
            o.dedup();
            assert_eq!(o.len(), actions.len());
        }
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        let v = b.app.menubar();
        // Outside a table there is no row to remove.
        let row = find(&v, "Eliminar fila").0;
        assert_eq!(placed(row), Some((Kind::Writer, Action::TableCells(false, true))));
        assert_eq!(b.app.menubar_order(row), None);
        b.app.menubar_order(find(&v, "Atajos de teclado…").0);
        assert!(b.app.modal());
        // For another kind of document it does nothing.
        b.key(Key::Esc, false);
        b.action(Action::New);
        b.app.menubar_order(find(&v, "Atajos de teclado…").0);
        assert!(!b.app.modal());
    }
    #[test]
    fn combinations() {
        assert_eq!(pressed("Ctrl+Mayús+S"), Some((Key::Char('s'), Mods { ctrl: true, shift: true, alt: false })));
        assert_eq!(equivalent("Ctrl+Alt+K"), Some(('k', COMMAND | OPTION)));
        assert_eq!(equivalent(""), None);
        assert_eq!(equivalent("F5"), None);
    }
}
