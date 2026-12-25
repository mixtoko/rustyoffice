//! The dialog: at the left all the orders, to look for one by its name; at the right, those of the
//! bar, in their order.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::shared::palette::folded;
use std::cell::{Cell, RefCell};

const SEARCH: u8 = 1;
const APP: u8 = 2;
const ORDERS: u8 = 3;
const HAVE: u8 = 4;
const ADD: u8 = 5;
const REMOVE: u8 = 6;
const EARLIER: u8 = 7;
const LATER: u8 = 8;
const LINE: u8 = 9;
const FACTORY: u8 = 10;
const APPS: [&str; 4] = ["RustyWriter", "RustyCalc", "RustyImpress", "RustyDraw"];
const LEFT: f32 = 320.;
const RIGHT: f32 = 250.;
/// What the longest of the buttons needs, in any language.
const MIDDLE: f32 = 158.;

struct Bars {
    all: All,
    /// The place of the program in `KINDS`.
    app: usize,
    /// What each of its orders is looked for by.
    said: Vec<String>,
    /// Those with the text that is typed, and which text that was.
    found: RefCell<(String, Vec<usize>)>,
    at: Cell<usize>,
    /// The chosen one of the bar, among those that are seen.
    have: usize,
}

impl App {
    pub(super) fn open_my_bars(&mut self) {
        // Whatever is being typed in a cell is done first.
        if !self.confirm_cell(0, 0) {
            return;
        }
        let kind = self.menus_kind();
        let kind = if has_bars(kind) { kind } else { Kind::of(self.suite.component).unwrap_or(Kind::Writer) };
        let mut b = Bars { all: self.bars_now(), app: 0, said: vec![], found: Default::default(), at: Cell::new(0), have: usize::MAX };
        b.of(KINDS.iter().position(|k| *k == kind).unwrap_or(0));
        self.open_free_dialog(Box::new(b), vec![(SEARCH, String::new())], SEARCH);
    }
}
fn title(k: Kind, i: usize) -> &'static str {
    catalog(k)[i].title().trim_end_matches(['…', ' '])
}
impl Bars {
    fn kind(&self) -> Kind {
        KINDS[self.app]
    }
    fn of(&mut self, app: usize) {
        self.app = app.min(KINDS.len() - 1);
        self.said = catalog(self.kind()).iter().map(|x| folded(&format!("{} {}", menus::named(x.menu), x.title()))).collect();
        self.found = RefCell::new((String::new(), (0..self.said.len()).collect()));
        self.at.set(0);
        self.have = usize::MAX;
    }
    fn find(&self, text: &str) {
        if self.found.borrow().0 == text {
            return;
        }
        let words: Vec<String> = folded(text).split_whitespace().map(String::from).collect();
        let v = self.said.iter().enumerate().filter(|(_, s)| words.iter().all(|w| s.contains(w.as_str()))).map(|x| x.0).collect();
        *self.found.borrow_mut() = (text.to_string(), v);
        self.at.set(0);
    }
    /// The orders of the bar as they are written.
    fn list(&self) -> Vec<String> {
        self.all.of[self.app].quick.clone().unwrap_or_else(|| factory_quick(self.kind()))
    }
    fn list_mut(&mut self) -> &mut Vec<String> {
        let k = self.kind();
        self.all.of[self.app].quick.get_or_insert_with(|| factory_quick(k))
    }
    fn is_factory(&self) -> bool {
        self.all.of[self.app].quick.is_none()
    }
    /// Those that are seen: their place in the list, and what they are.
    fn seen(&self) -> Vec<(usize, Option<usize>)> {
        let k = self.kind();
        self.list().iter().enumerate().filter_map(|(n, x)| if x == file::LINE { Some((n, None)) } else { Some((n, Some(by_key(k, x)?))) }).collect()
    }
    fn chosen(&self, seen: &[(usize, Option<usize>)]) -> Option<usize> {
        seen.len().checked_sub(1).map(|last| self.have.min(last))
    }
    /// Puts one after the chosen one, and chooses it.
    fn put(&mut self, x: String) {
        let seen = self.seen();
        let at = self.chosen(&seen);
        let place = at.map_or(0, |i| seen[i].0 + 1);
        self.list_mut().insert(place, x);
        self.have = at.map_or(0, |i| i + 1);
    }
}
impl Content for Bars {
    fn title(&self) -> String {
        "Personalizar las barras".into()
    }
    fn width(&self) -> f32 {
        LEFT + RIGHT + MIDDLE + 56.
    }
    fn enter(&self, d: &Dialog) -> Option<u8> {
        (matches!(d.focus, SEARCH | ORDERS) && !self.found.borrow().1.is_empty()).then_some(ADD)
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        self.find(d.text(SEARCH));
        let k = self.kind();
        let seen = self.seen();
        let at = self.chosen(&seen);
        let found = self.found.borrow();
        let options = found.1.iter().map(|i| {
            let menu = catalog(k)[*i].menu;
            let menu = if menu.is_empty() { String::new() } else { format!("   ({})", menus::named(menu)) };
            format!("{}{menu}\t{}", title(k, *i), if seen.iter().any(|s| s.1 == Some(*i)) { "✓" } else { "" })
        }).collect::<Vec<_>>();
        let have = seen.iter().map(|s| s.1.map_or("──────────".into(), |i| title(k, i).to_string())).collect::<Vec<_>>();
        let button = |id, s: &str, can: bool| vec![if can { Control::Button { id, text: s.into() } } else { Control::Idle(s.into()) }];
        let room = self.list().len() < file::MOST;
        let order = found.1.get(self.at.get());
        vec![
            vec![Control::Label("Programa".into()), Control::Dropdown { id: APP, width: 176., options: APPS.map(String::from).into(), selected: self.app }],
            vec![
                Control::Column(LEFT + 8., vec![vec![Control::Label("Órdenes".into())], vec![Control::TextField { id: SEARCH, width: LEFT }], vec![Control::List { id: ORDERS, width: LEFT, rows: 12, options, selected: self.at.get() }]]),
                Control::Column(MIDDLE, vec![
                    vec![Control::Label(String::new())],
                    button(ADD, "Añadir", room && order.is_some_and(|i| !seen.iter().any(|s| s.1 == Some(*i)))),
                    button(REMOVE, "Quitar", at.is_some()),
                    button(EARLIER, "Hacia arriba", at.is_some_and(|i| i > 0)),
                    button(LATER, "Hacia abajo", at.is_some_and(|i| i + 1 < seen.len())),
                    button(LINE, "Separador", room && at.is_some()),
                    button(FACTORY, "Como de fábrica", !self.is_factory()),
                ]),
                Control::Column(RIGHT + 8., vec![vec![Control::Label("Barra de acceso rápido".into())], vec![Control::List { id: HAVE, width: RIGHT, rows: 13, options: have, selected: at.unwrap_or(0) }]]),
            ],
        ]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        self.find(d.text(SEARCH));
        let k = self.kind();
        let seen = self.seen();
        let at = self.chosen(&seen);
        match a {
            Act::Choose(APP, i) => {
                self.of(i as usize);
                self.find(d.text(SEARCH));
            }
            Act::Choose(ORDERS, i) => self.at.set((i as usize).min(self.found.borrow().1.len().saturating_sub(1))),
            Act::Choose(HAVE, i) => self.have = i as usize,
            Act::Button(ADD) => {
                let Some(i) = self.found.borrow().1.get(self.at.get()).copied() else { return };
                if let Some(n) = seen.iter().position(|s| s.1 == Some(i)) {
                    self.have = n;
                } else if self.list().len() < file::MOST {
                    self.put(catalog(k)[i].key.clone());
                } else {
                    d.note = Some("No caben más órdenes en la barra".into());
                }
            }
            Act::Button(LINE) if at.is_some() && self.list().len() < file::MOST => self.put(file::LINE.into()),
            Act::Button(REMOVE) => {
                if let Some(i) = at {
                    self.list_mut().remove(seen[i].0);
                    self.have = i.min(seen.len().saturating_sub(2));
                }
            }
            Act::Button(EARLIER | LATER) => {
                let to = |i: usize| if a == Act::Button(LATER) { Some(i + 1).filter(|n| *n < seen.len()) } else { i.checked_sub(1) };
                if let Some((i, n)) = at.and_then(|i| Some((i, to(i)?))) {
                    self.list_mut().swap(seen[i].0, seen[n].0);
                    self.have = n;
                }
            }
            Act::Button(FACTORY) => {
                self.all.of[self.app].quick = None;
                self.have = usize::MAX;
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        app.set_bars(std::mem::take(&mut self.all));
        Ok(())
    }
}
