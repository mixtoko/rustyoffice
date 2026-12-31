//! The dialog that changes the shortcuts: an order is looked for by its name, and given other keys.
use super::custom::{items, refused, text, Item, List, MOST, PLACES};
use super::*;
use crate::ui::menus::Kind;
use crate::ui::shared::palette::folded;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const SEARCH: u8 = 1;
const APP: u8 = 2;
const ORDERS: u8 = 3;
const KEYS: u8 = 4;
const REMOVE: u8 = 5;
const RESTORE: u8 = 6;
const PRESS: u8 = 7;
const GIVE: u8 = 8;
const ALL_BACK: u8 = 9;
const APPS: [(Kind, &str); 4] = [(Kind::Writer, "RustyWriter"), (Kind::Calc, "RustyCalc"), (Kind::Impress, "RustyImpress"), (Kind::Draw, "RustyDraw")];
const WIDTH: f32 = 588.;

/// What the keyboard says to the open dialog.
#[derive(Default)]
pub(super) struct Waiting {
    /// The next combination is for it.
    on: Cell<bool>,
    got: Cell<Option<(Key, Mods)>>,
}
struct Change {
    waiting: Rc<Waiting>,
    own: List,
    set: Set,
    app: usize,
    /// The orders of `app`, and what they are looked for by.
    items: Vec<(Item, String)>,
    /// Those with the text that is typed, and which text that was.
    found: RefCell<(String, Vec<usize>)>,
    at: Cell<usize>,
    key: usize,
}

impl App {
    pub(super) fn open_change_keys(&mut self) {
        self.open_change_keys_at(None);
    }
    /// The same, with an order already chosen and ready for its keys.
    pub(in crate::ui) fn open_keys_of(&mut self, k: Kind, a: Action) {
        self.open_change_keys_at(Some((k, a)));
    }
    fn open_change_keys_at(&mut self, order: Option<(Kind, Action)>) {
        let kind = order.map_or(self.menus_kind(), |o| o.0);
        let kind = if matches!(kind, Kind::Empty | Kind::Viewer) { Kind::of(self.suite.component).unwrap_or(Kind::Writer) } else { kind };
        let waiting = Rc::new(Waiting::default());
        *self.own_keys.dialog.borrow_mut() = Rc::downgrade(&waiting);
        let own = List::clone(&self.own_keys());
        let mut c = Change { waiting, own, set: self.key_set(), app: 0, items: vec![], found: Default::default(), at: Cell::new(0), key: 0 };
        c.of(APPS.iter().position(|a| a.0 == kind).unwrap_or(0));
        let at = order.and_then(|(_, a)| c.items.iter().position(|i| i.0.order == Some(a)));
        c.at.set(at.unwrap_or(0));
        self.open_free_dialog(Box::new(c), vec![(SEARCH, String::new())], if at.is_some() { PRESS } else { SEARCH });
        if let (Some(d), Some(at)) = (&mut self.dialog, at) {
            d.list_from(ORDERS, at.saturating_sub(5));
        }
    }
    /// Keys for the dialog: the combination it waits for, and the list while its name is typed.
    pub(super) fn change_key(&mut self, k: Key, m: Mods) -> bool {
        let Some(w) = self.own_keys.dialog.borrow().upgrade() else { return false };
        let Some(d) = self.dialog.as_ref().filter(|_| self.menu.is_none()) else { return false };
        if w.on.get() {
            if k != Key::Esc {
                w.got.set(Some((k, m)));
            }
            w.on.set(false);
            return true;
        }
        if d.focus == SEARCH && matches!(k, Key::Up | Key::Down) {
            let at = d.choice(ORDERS);
            let to = if k == Key::Up { at.saturating_sub(1) } else { at + 1 };
            self.dialog_action(Act::Choose(ORDERS, to as u16));
            if let Some(d) = &mut self.dialog {
                d.focus = SEARCH;
            }
            return true;
        }
        false
    }
}
impl Change {
    fn of(&mut self, app: usize) {
        self.app = app.min(APPS.len() - 1);
        self.items = items(APPS[self.app].0, self.set)
            .into_iter()
            .map(|i| {
                let s = folded(&format!("{} {}", name(i.menu), name(i.name)));
                (i, s)
            })
            .collect();
        self.found = RefCell::new((String::new(), (0..self.items.len()).collect()));
        self.key = 0;
        self.waiting.got.set(None);
        self.at.set(0);
    }
    fn find(&self, text: &str) {
        if self.found.borrow().0 == text {
            return;
        }
        let words: Vec<String> = folded(text).split_whitespace().map(String::from).collect();
        let v = self.items.iter().enumerate().filter(|(_, i)| words.iter().all(|w| i.1.contains(w.as_str()))).map(|x| x.0).collect();
        *self.found.borrow_mut() = (text.to_string(), v);
        self.at.set(0);
    }
    fn chosen(&self) -> Option<Item> {
        let i = *self.found.borrow().1.get(self.at.get())?;
        Some(self.items[i].0)
    }
    fn keys(&self, i: &Item) -> Vec<&'static str> {
        self.own.keys(i, self.set)
    }
    /// The combination that was pressed, or why it is not one.
    fn pressed(&self) -> Option<Result<&'static str, &'static str>> {
        let (k, m) = self.waiting.got.get()?;
        Some(match refused(k, m) {
            Some(e) => Err(e),
            None => text(k, m).ok_or("Esa tecla no puede ser un atajo"),
        })
    }
    /// Who has a combination now, other than the chosen order.
    fn taken(&self, i: &Item, keys: &str) -> Vec<String> {
        let mut v: Vec<String> = vec![];
        for p in PLACES.into_iter().filter(|p| i.places().any(|x| x == *p)) {
            if let Some(e) = self.own.given(p, keys, self.set).filter(|e| !i.has(e)) {
                let s = name(e.3);
                if !v.contains(&s) {
                    v.push(s);
                }
            }
        }
        v
    }
}
impl Content for Change {
    fn list_name(&self, id: u8) -> &'static str {
        match id {
            SEARCH => "Buscar",
            ORDERS => "Órdenes",
            KEYS => "Atajos de teclado",
            _ => "",
        }
    }
    fn title(&self) -> String {
        "Cambiar los atajos de teclado".into()
    }
    fn width(&self) -> f32 {
        WIDTH + 32.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        self.find(d.text(SEARCH));
        let shown = |k: &str| crate::lang::shortcut(k).into_owned();
        let options = self.found.borrow().1.iter().map(|i| {
            let i = &self.items[*i].0;
            let menu = if i.menu.is_empty() { String::new() } else { format!("   ({})", name(i.menu)) };
            format!("{}{menu}\t{}", name(i.name), self.keys(i).into_iter().map(shown).collect::<Vec<_>>().join(", "))
        }).collect();
        let button = |id, s: &str| Control::Button { id, text: s.into() };
        let mut v = vec![
            vec![Control::TextField { id: SEARCH, width: 400. }, Control::Dropdown { id: APP, width: 176., options: APPS.iter().map(|a| a.1.to_string()).collect(), selected: self.app }],
            vec![Control::List { id: ORDERS, width: WIDTH, rows: 12, options, selected: self.at.get() }],
        ];
        let Some(i) = self.chosen() else {
            v.push(vec![Control::Muted("Ninguna orden se llama así".into())]);
            v.push(vec![button(ALL_BACK, "Todos como de fábrica")]);
            return v;
        };
        let keys: Vec<String> = self.keys(&i).into_iter().map(shown).collect();
        let selected = self.key.min(keys.len().saturating_sub(1));
        v.push(vec![
            Control::List { id: KEYS, width: 190., rows: 3, options: keys, selected },
            Control::Column(386., vec![vec![button(PRESS, "Pulsar otro atajo"), button(REMOVE, "Quitar")], vec![button(RESTORE, "Como de fábrica")]]),
        ]);
        let said = if self.waiting.on.get() {
            crate::lang::tr("Pulsa la combinación, o Esc para dejarlo").to_string()
        } else {
            match self.pressed() {
                None => String::new(),
                Some(Err(e)) => crate::lang::tr(e).to_string(),
                Some(Ok(k)) => {
                    let who = self.taken(&i, k);
                    match who.is_empty() {
                        true => trf!("{}: está libre", shown(k)),
                        false => trf!("{}: ahora es de «{}», que se quedará sin él", shown(k), who.join("», «")),
                    }
                }
            }
        };
        let mut last = vec![Control::Muted(said)];
        if !self.waiting.on.get() && matches!(self.pressed(), Some(Ok(_))) {
            last.insert(0, button(GIVE, "Asignar"));
        }
        v.push(last);
        v.push(vec![button(ALL_BACK, "Todos como de fábrica")]);
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        self.find(d.text(SEARCH));
        self.waiting.on.set(false);
        let item = self.chosen();
        match (a, item) {
            (Act::Choose(APP, i), _) => {
                self.of(i as usize);
                self.find(d.text(SEARCH));
            }
            (Act::Choose(ORDERS, i), _) => {
                self.at.set((i as usize).min(self.found.borrow().1.len().saturating_sub(1)));
                self.key = 0;
                self.waiting.got.set(None);
            }
            (Act::Choose(KEYS, i), _) => self.key = i as usize,
            (Act::Button(PRESS), _) => {
                self.waiting.got.set(None);
                self.waiting.on.set(true);
            }
            (Act::Button(GIVE), Some(i)) => {
                if let Some(Ok(k)) = self.pressed() {
                    if self.own.list.len() >= MOST {
                        d.note = Some("No caben más atajos propios".into());
                        return;
                    }
                    self.own.give(&i, k, self.set);
                    self.key = self.keys(&i).iter().position(|x| *x == k).unwrap_or(0);
                    self.waiting.got.set(None);
                    d.focus = PRESS;
                }
            }
            (Act::Button(REMOVE), Some(i)) => {
                let v = self.keys(&i);
                let Some(k) = v.get(self.key.min(v.len().saturating_sub(1))) else { return };
                if matches!(parse(k), Some((Key::Enter | Key::Char(' ') | Key::Esc, Mods { ctrl: false, .. }))) {
                    d.note = Some("Ese atajo no se puede quitar".into());
                    return;
                }
                self.own.take(&i, k, self.set);
                self.key = 0;
            }
            (Act::Button(RESTORE), Some(i)) => {
                self.own.restore(&i, self.set);
                self.key = 0;
            }
            (Act::Button(ALL_BACK), _) => {
                self.own = List::default();
                self.key = 0;
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        // The one that was pressed and says whose it is was meant for the order.
        self.touch(app, d, Act::Button(GIVE));
        app.set_own_keys(std::mem::take(&mut self.own));
        Ok(())
    }
}
