//! The dialog: at the left all the orders, to look for one by its name; at the right, what the bar
//! has, in its order, or the tabs and groups of the ribbon.
use super::format::{added, factory, label, Piece};
use super::own::{group_key, tab_key};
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
const WHICH: u8 = 11;
const SHOW: u8 = 12;
const NEW_TAB: u8 = 13;
const NEW_GROUP: u8 = 14;
const NAME: u8 = 15;
const IMPORT: u8 = 16;
const EXPORT: u8 = 17;
const KEYS: u8 = 18;
const APPS: [&str; 4] = ["RustyWriter", "RustyCalc", "RustyImpress", "RustyDraw"];
const BARS: [&str; 3] = ["Barra de acceso rápido", "Barra de formato", "Cinta"];
const LEFT: f32 = 310.;
const RIGHT: f32 = 270.;
/// What the longest of the buttons needs, in any language.
const MIDDLE: f32 = 158.;

struct Bars {
    all: All,
    /// The place of the program in `KINDS`.
    app: usize,
    which: Which,
    /// What each of its orders is looked for by, and after them the buttons that only the format
    /// bar has.
    said: Vec<String>,
    /// Those with the text that is typed, and which text that was.
    found: RefCell<(String, Vec<usize>)>,
    at: Cell<usize>,
    /// The chosen line of the right.
    have: usize,
    /// Files are asked for from a document.
    files: bool,
    /// What the file that was read changes, in words, and its shortcuts one by one.
    read: Vec<String>,
    keys: Vec<String>,
    key: usize,
}
/// What a line of the right is.
#[derive(Clone, PartialEq, Debug)]
enum At {
    /// Of a bar: its place in the list.
    Piece(usize),
    /// Of the ribbon as it comes: its name in the file.
    Tab(&'static str),
    Group(&'static str, &'static str),
    /// Those of the user, by their place.
    OwnTab(usize),
    OwnGroup(usize),
    Order(usize, usize),
}

impl App {
    pub(super) fn open_my_bars(&mut self, which: Which) {
        // Whatever is being typed in a cell is done first.
        if !self.confirm_cell(0, 0) {
            return;
        }
        let kind = self.menus_kind();
        let kind = if has_bars(kind) { kind } else { Kind::of(self.suite.component).unwrap_or(Kind::Writer) };
        let mut b = Bars { all: self.bars_now(), app: 0, which, said: vec![], found: Default::default(), at: Cell::new(0), have: 0, files: !self.tabs.is_empty(), read: vec![], keys: vec![], key: 0 };
        b.of(KINDS.iter().position(|k| *k == kind).unwrap_or(0), which);
        self.open_free_dialog(Box::new(b), vec![(SEARCH, String::new()), (NAME, String::new())], SEARCH);
    }
}
fn title(k: Kind, i: usize) -> &'static str {
    catalog(k)[i].title().trim_end_matches(['…', ' '])
}
/// An order in the format bar as it comes, if it has it.
fn button_of(k: Kind, i: usize) -> Option<String> {
    factory(k).iter().flatten().find(|a| menus::whole(**a) == catalog(k)[i].order).map(|a| format::name(*a))
}
impl Bars {
    fn kind(&self) -> Kind {
        KINDS[self.app]
    }
    fn now(&self) -> &file::Bars {
        &self.all.of[self.app]
    }
    fn change(&mut self) -> &mut file::Bars {
        &mut self.all.of[self.app]
    }
    fn of(&mut self, app: usize, which: Which) {
        (self.app, self.which) = (app.min(KINDS.len() - 1), which);
        let k = self.kind();
        self.said = catalog(k).iter().map(|x| folded(&format!("{} {}", menus::named(x.menu), x.title()))).collect();
        if which == Which::Format {
            // Without a name, one could not be found: it is not told apart by the others.
            self.said.extend(factory(k).iter().map(|a| a.filter(|a| by_order(k, *a).is_none()).map_or(String::new(), |a| folded(label(a)))));
        }
        self.found = RefCell::new(("\n".into(), vec![]));
        self.at.set(0);
        // The last piece, to go on after it; of the ribbon, the first tab.
        self.have = if which == Which::Ribbon { 0 } else { usize::MAX };
    }
    fn find(&self, text: &str) {
        if self.found.borrow().0 == text {
            return;
        }
        let words: Vec<String> = folded(text).split_whitespace().map(String::from).collect();
        let v = self.said.iter().enumerate().filter(|(_, s)| !s.is_empty() && words.iter().all(|w| s.contains(w.as_str()))).map(|x| x.0).collect();
        *self.found.borrow_mut() = (text.to_string(), v);
        self.at.set(0);
    }
    /// How the order at this place of the left is written in the bar.
    fn written(&self, i: usize) -> String {
        let k = self.kind();
        let Some(x) = catalog(k).get(i) else {
            return factory(k)[i - catalog(k).len()].map(format::name).unwrap_or_default();
        };
        match self.which {
            Which::Format => button_of(k, i).unwrap_or_else(|| added(&x.key)),
            _ => x.key.clone(),
        }
    }
    /// What a bar has, as it is written.
    fn list(&self) -> Vec<String> {
        match self.which {
            Which::Quick => self.now().quick.clone().unwrap_or_else(|| factory_quick(self.kind())),
            Which::Format => format::whole(self.kind(), self.now()),
            Which::Ribbon => vec![],
        }
    }
    fn set_list(&mut self, v: Vec<String>) {
        let k = self.kind();
        match self.which {
            Which::Quick => self.change().quick = Some(v),
            Which::Format => {
                // Those that are not in the list, on purpose.
                let out = factory(k).iter().flatten().map(|a| format::name(*a)).filter(|n| !v.contains(n)).collect();
                let b = self.change();
                let (mut v, mut out): (Vec<String>, Vec<String>) = (v, out);
                v.extend(format::unknown(k, b.bar.as_deref().unwrap_or_default()).cloned());
                out.extend(format::unknown(k, b.bar_without.as_deref().unwrap_or_default()).cloned());
                (b.bar, b.bar_without) = (Some(v), Some(out));
            }
            Which::Ribbon => {}
        }
    }
    fn is_factory(&self) -> bool {
        let b = self.now();
        match self.which {
            Which::Quick => b.quick.is_none(),
            Which::Format => b.bar.is_none() && b.bar_without.as_ref().is_none_or(|v| v.is_empty()),
            Which::Ribbon => b.without.is_empty() && b.tabs.is_empty() && b.groups.is_empty(),
        }
    }
    /// The lines of the right: what each is and how it is called.
    fn lines(&self) -> Vec<(At, String)> {
        let k = self.kind();
        let line = || "──────────".to_string();
        let list = self.list();
        match self.which {
            Which::Quick => list.iter().enumerate().filter_map(|(n, x)| Some((At::Piece(n), if x == file::LINE { line() } else { title(k, by_key(k, x)?).into() }))).collect(),
            Which::Format => list.iter().enumerate().filter_map(|(n, x)| Some((At::Piece(n), match format::pieces(k, std::slice::from_ref(x)).pop()? {
                Piece::Line => line(),
                Piece::Added(i) => title(k, i).into(),
                Piece::Button(s) => label(factory(k).iter().flatten().find(|a| format::name(**a) == s).copied()?).into(),
            }))).collect(),
            Which::Ribbon => self.ribbon_lines(),
        }
    }
    fn ribbon_lines(&self) -> Vec<(At, String)> {
        let (k, b) = (self.kind(), self.now());
        let mark = |key: &str| if b.without.iter().any(|x| x == key) { bar::NO_MARK } else { "✓ " };
        let mut v = vec![];
        let own_groups = |tab: &str, v: &mut Vec<(At, String)>| {
            for (g, x) in b.groups.iter().enumerate().filter(|x| x.1.tab == tab) {
                v.push((At::OwnGroup(g), format!("      ✓ {}", x.name)));
                v.extend(x.orders.iter().enumerate().filter_map(|(i, o)| Some((At::Order(g, i), format!("                {}", title(k, by_key(k, o)?))))));
            }
        };
        let own_tabs = |v: &mut Vec<(At, String)>| {
            for (i, n) in b.tabs.iter().enumerate() {
                let key = tab_key(n);
                v.push((At::OwnTab(i), format!("{}{n}", mark(&key))));
                own_groups(&key, v);
            }
        };
        let mut placed = false;
        for t in places::tabs(k) {
            if t.when != ribbon::When::Always && !placed {
                placed = true;
                own_tabs(&mut v);
            }
            v.push((At::Tab(t.name), format!("{}{}", mark(t.name), menus::named(t.name))));
            v.extend(t.groups.iter().map(|g| (At::Group(t.name, g.name), format!("      {}{}", mark(&group_key(t.name, g.name)), menus::named(g.name)))));
            own_groups(t.name, &mut v);
        }
        if !placed {
            own_tabs(&mut v);
        }
        v
    }
    /// The chosen line, and what it is.
    fn chosen(&self, lines: &[(At, String)]) -> Option<(usize, At)> {
        let i = self.have.min(lines.len().checked_sub(1)?);
        Some((i, lines[i].0.clone()))
    }
    /// The keyboard goes to this one, which may have changed its place.
    fn go_to(&mut self, d: &mut Dialog, at: At) {
        if let Some(i) = self.lines().iter().position(|l| l.0 == at) {
            self.have = i;
            d.list_from(HAVE, i.saturating_sub(6));
        }
        self.name(d);
    }
    /// The name of the chosen one, to change it.
    fn name(&self, d: &mut Dialog) {
        if self.which == Which::Ribbon {
            let b = self.now();
            d.set(NAME, match self.chosen(&self.lines()) {
                Some((_, At::OwnTab(i))) => &b.tabs[i],
                Some((_, At::OwnGroup(i))) => &b.groups[i].name,
                _ => "",
            });
        }
    }
    /// The tab that a line is in, as it is written.
    fn tab_of(&self, at: &At) -> String {
        let b = self.now();
        match at {
            At::Tab(t) | At::Group(t, _) => t.to_string(),
            At::OwnTab(i) => tab_key(&b.tabs[*i]),
            At::OwnGroup(g) | At::Order(g, _) => b.groups[*g].tab.clone(),
            At::Piece(_) => String::new(),
        }
    }
    fn new_group(&mut self, tab: String) -> Option<usize> {
        let base = crate::lang::tr("Grupo nuevo");
        let b = self.change();
        if b.groups.len() >= file::MOST_GROUPS {
            return None;
        }
        let name = free(base, |n| b.groups.iter().any(|g| g.tab == tab && g.name == n));
        b.groups.push(file::Group { tab, name, orders: vec![] });
        Some(b.groups.len() - 1)
    }
    fn add(&mut self, d: &mut Dialog, i: usize) {
        let lines = self.lines();
        let at = self.chosen(&lines);
        let x = self.written(i);
        if self.which != Which::Ribbon {
            let mut v = self.list();
            if let Some(n) = v.iter().position(|y| *y == x) {
                return self.go_to(d, At::Piece(n));
            }
            if v.len() >= file::MOST {
                return d.note = Some("No caben más órdenes".into());
            }
            // After the chosen one.
            let place = match at {
                Some((_, At::Piece(n))) => n + 1,
                _ => v.len(),
            };
            v.insert(place, x);
            self.set_list(v);
            return self.go_to(d, At::Piece(place));
        }
        let Some((_, at)) = at else { return };
        let (g, place) = match at {
            At::OwnGroup(g) => (Some(g), usize::MAX),
            At::Order(g, i) => (Some(g), i + 1),
            // To a group of the user in that tab: the ones that come cannot be changed.
            at => {
                let tab = self.tab_of(&at);
                let old = self.now().groups.iter().position(|g| g.tab == tab);
                (old.or_else(|| self.new_group(tab)), usize::MAX)
            }
        };
        let Some(g) = g else { return d.note = Some("No caben más grupos".into()) };
        let v = &mut self.change().groups[g].orders;
        if let Some(i) = v.iter().position(|y| *y == x) {
            return self.go_to(d, At::Order(g, i));
        }
        if v.len() >= file::MOST_IN_GROUP {
            return d.note = Some("No caben más órdenes".into());
        }
        let place = place.min(v.len());
        v.insert(place, x);
        self.go_to(d, At::Order(g, place));
    }
    fn remove(&mut self, at: At) {
        match at {
            At::Piece(n) => {
                let mut v = self.list();
                v.remove(n);
                self.set_list(v);
            }
            At::Order(g, i) => drop(self.change().groups[g].orders.remove(i)),
            At::OwnGroup(g) => drop(self.change().groups.remove(g)),
            At::OwnTab(i) => {
                let b = self.change();
                let key = tab_key(&b.tabs.remove(i));
                b.groups.retain(|g| g.tab != key);
                b.without.retain(|x| *x != key);
            }
            At::Tab(_) | At::Group(..) => {}
        }
        self.have = self.have.min(self.lines().len().saturating_sub(1));
    }
    /// Where the chosen one would go, before or after its neighbour.
    fn neighbour(&self, lines: &[(At, String)], later: bool) -> Option<At> {
        let (i, at) = self.chosen(lines)?;
        // Over those that are seen: what is not known stays where it is.
        let alike = |x: &At| match (&at, x) {
            (At::Piece(_), At::Piece(_)) | (At::OwnTab(_), At::OwnTab(_)) => true,
            (At::Order(g, _), At::Order(h, _)) => g == h,
            (At::OwnGroup(g), At::OwnGroup(h)) => self.now().groups[*g].tab == self.now().groups[*h].tab,
            _ => false,
        };
        if later { lines[i + 1..].iter().find(|l| alike(&l.0)) } else { lines[..i].iter().rev().find(|l| alike(&l.0)) }.map(|l| l.0.clone())
    }
    fn swap(&mut self, a: &At, b: &At) {
        match (a, b) {
            (At::Piece(a), At::Piece(b)) => {
                let mut v = self.list();
                v.swap(*a, *b);
                self.set_list(v);
            }
            (At::Order(g, a), At::Order(_, b)) => self.change().groups[*g].orders.swap(*a, *b),
            (At::OwnGroup(a), At::OwnGroup(b)) => self.change().groups.swap(*a, *b),
            (At::OwnTab(a), At::OwnTab(b)) => self.change().tabs.swap(*a, *b),
            _ => {}
        }
    }
    /// The name in the file of what can be hidden.
    fn hideable(&self, at: &At) -> Option<String> {
        match at {
            At::Tab(t) => Some(t.to_string()),
            At::Group(t, g) => Some(group_key(t, g)),
            At::OwnTab(i) => Some(tab_key(&self.now().tabs[*i])),
            _ => None,
        }
    }
    fn is_hidden(&self, key: &str) -> bool {
        self.now().without.iter().any(|x| x == key)
    }
    fn show_or_hide(&mut self, d: &mut Dialog, key: String) {
        let k = self.kind();
        let b = self.change();
        if let Some(i) = b.without.iter().position(|x| *x == key) {
            b.without.remove(i);
            return;
        }
        b.without.push(key);
        if !own::some_left(k, b) {
            b.without.pop();
            d.note = Some("Tiene que quedar alguna pestaña".into());
        }
    }
}
/// `base`, or with a number if it is taken.
fn free(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let name = |n: usize| if n == 1 { base.to_string() } else { format!("{base} {n}") };
    (1..).map(name).find(|s| !taken(s)).unwrap_or_default()
}
impl Content for Bars {
    fn list_name(&self, id: u8) -> &'static str {
        match id {
            SEARCH => "Buscar",
            ORDERS => "Órdenes",
            HAVE => "Contenido",
            KEYS => "Atajos de teclado",
            _ => "",
        }
    }
    fn title(&self) -> String {
        "Personalizar las barras".into()
    }
    fn width(&self) -> f32 {
        LEFT + RIGHT + MIDDLE + 56.
    }
    fn enter(&self, d: &Dialog) -> Option<u8> {
        (matches!(d.focus, SEARCH | ORDERS) && !self.found.borrow().1.is_empty()).then_some(ADD)
    }
    fn mark(&self, id: u8) -> Option<Act> {
        (id == HAVE && self.which == Which::Ribbon).then_some(Act::Button(SHOW))
    }
    fn example(&self, id: u8) -> Option<String> {
        (id == SEARCH).then(|| crate::lang::tr("Buscar una orden…").into())
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        self.find(d.text(SEARCH));
        let k = self.kind();
        let lines = self.lines();
        let list = self.list();
        let chosen = self.chosen(&lines);
        let at = chosen.as_ref().map(|c| &c.1);
        let found = self.found.borrow();
        let has = |i: usize| self.which != Which::Ribbon && list.contains(&self.written(i));
        let options = found.1.iter().map(|i| {
            let (name, menu) = match catalog(k).get(*i) {
                Some(x) => (title(k, *i), menus::named(x.menu)),
                None => (factory(k)[*i - catalog(k).len()].map_or("", label), crate::lang::tr("Barra de formato")),
            };
            let menu = if menu.is_empty() { String::new() } else { format!("   ({menu})") };
            format!("{name}{menu}\t{}", if has(*i) { "✓" } else { "" })
        }).collect::<Vec<_>>();
        let button = |id, s: &str, can: bool| vec![if can { Control::Button { id, text: s.into() } } else { Control::Idle(s.into()) }];
        let order = found.1.get(self.at.get());
        let mut middle = vec![
            vec![Control::Label(String::new())],
            button(ADD, "Añadir", order.is_some_and(|i| !has(*i))),
            button(REMOVE, "Quitar", at.is_some_and(|a| !matches!(a, At::Tab(_) | At::Group(..)))),
            button(EARLIER, "Hacia arriba", self.neighbour(&lines, false).is_some()),
            button(LATER, "Hacia abajo", self.neighbour(&lines, true).is_some()),
        ];
        let mut right = vec![vec![Control::Label(BARS[self.which as usize].into())]];
        let have = lines.iter().map(|l| l.1.clone()).collect::<Vec<_>>();
        let selected = chosen.as_ref().map_or(0, |c| c.0);
        if self.which == Which::Ribbon {
            let key = at.and_then(|a| self.hideable(a));
            let hidden = key.as_ref().is_some_and(|k| self.is_hidden(k));
            middle.extend([
                button(SHOW, if hidden { "Mostrar" } else { "Ocultar" }, key.is_some()),
                button(NEW_TAB, "Pestaña nueva", self.now().tabs.len() < file::MOST_TABS),
                button(NEW_GROUP, "Grupo nuevo", at.is_some() && self.now().groups.len() < file::MOST_GROUPS),
            ]);
            right.push(vec![Control::List { id: HAVE, width: RIGHT, rows: 11, options: have, selected }]);
            right.push(if matches!(at, Some(At::OwnTab(_) | At::OwnGroup(_))) {
                vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: RIGHT - 70. }]
            } else {
                vec![Control::Muted("Con ✓, lo que se ve.".into())]
            });
        } else {
            middle.push(button(LINE, "Separador", at.is_some() && list.len() < file::MOST));
            right.push(vec![Control::List { id: HAVE, width: RIGHT, rows: 13, options: have, selected }]);
        }
        middle.push(button(FACTORY, "Como de fábrica", !self.is_factory()));
        let mut v = vec![
            vec![
                Control::Dropdown { id: WHICH, width: 200., options: BARS.map(String::from).into(), selected: self.which as usize },
                Control::Label("Programa".into()),
                Control::Dropdown { id: APP, width: 150., options: APPS.map(String::from).into(), selected: self.app },
            ],
            vec![
                Control::Column(LEFT + 8., vec![vec![Control::Label("Órdenes".into())], vec![Control::TextField { id: SEARCH, width: LEFT }], vec![Control::List { id: ORDERS, width: LEFT, rows: 12, options, selected: self.at.get() }]]),
                Control::Column(MIDDLE, middle),
                Control::Column(RIGHT + 8., right),
            ],
            [button(IMPORT, "Importar…", self.files), button(EXPORT, "Exportar…", self.files)].into_iter().flatten().collect(),
        ];
        v.extend(self.read.iter().map(|s| vec![Control::Muted(s.clone())]));
        if !self.keys.is_empty() {
            v.push(vec![Control::List { id: KEYS, width: LEFT + MIDDLE + RIGHT, rows: self.keys.len().min(4), options: self.keys.clone(), selected: self.key }]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        self.find(d.text(SEARCH));
        let lines = self.lines();
        let at = self.chosen(&lines).map(|c| c.1);
        match a {
            Act::Choose(APP, i) => self.of(i as usize, self.which),
            Act::Choose(WHICH, i) => self.of(self.app, [Which::Quick, Which::Format, Which::Ribbon][i as usize % 3]),
            Act::Choose(ORDERS, i) => return self.at.set((i as usize).min(self.found.borrow().1.len().saturating_sub(1))),
            Act::Choose(HAVE, i) => self.have = i as usize,
            Act::Choose(KEYS, i) => return self.key = i as usize,
            Act::Button(ADD) => {
                let i = self.found.borrow().1.get(self.at.get()).copied();
                if let Some(i) = i {
                    self.add(d, i);
                }
                return;
            }
            Act::Button(LINE) => {
                let (mut v, Some(At::Piece(n))) = (self.list(), at) else { return };
                v.insert(n + 1, file::LINE.into());
                self.set_list(v);
                return self.go_to(d, At::Piece(n + 1));
            }
            Act::Button(REMOVE) => at.into_iter().for_each(|at| self.remove(at)),
            Act::Button(EARLIER | LATER) => {
                if let Some((at, to)) = at.zip(self.neighbour(&lines, a == Act::Button(LATER))) {
                    self.swap(&at, &to);
                    self.go_to(d, to);
                }
                return;
            }
            Act::Button(SHOW) => {
                if let Some(key) = at.and_then(|a| self.hideable(&a)) {
                    self.show_or_hide(d, key);
                }
            }
            Act::Button(NEW_TAB) => {
                let base = crate::lang::tr("Pestaña nueva");
                let b = self.change();
                let name = free(base, |n| b.tabs.iter().any(|t| t == n));
                b.tabs.push(name);
                let i = b.tabs.len() - 1;
                self.go_to(d, At::OwnTab(i));
                d.focus = NAME;
                return;
            }
            Act::Button(NEW_GROUP) => {
                let Some(at) = at else { return };
                let tab = self.tab_of(&at);
                if let Some(g) = self.new_group(tab) {
                    self.go_to(d, At::OwnGroup(g));
                    d.focus = NAME;
                }
                return;
            }
            Act::Button(IMPORT) => return app.ask_dialog_file(),
            Act::Button(EXPORT) => {
                let mut all = self.all.clone();
                all.keys.get_or_insert_with(|| app.keys_as_lines());
                let Some(p) = app.tabs.get(app.current) else { return };
                app.shared.files.object = Some((p.id, all.text().into_bytes()));
                app.my_bars.save_as = true;
                return;
            }
            Act::Button(FACTORY) => {
                let which = self.which;
                let b = self.change();
                match which {
                    Which::Quick => b.quick = None,
                    Which::Format => (b.bar, b.bar_without) = (None, Some(vec![])),
                    Which::Ribbon => (b.without, b.tabs, b.groups) = Default::default(),
                }
                self.of(self.app, which);
            }
            _ => return,
        }
        self.name(d);
    }
    /// The name of a tab or of a group of the user, while it is a good one.
    fn on_typed(&mut self, _: &mut App, d: &mut Dialog, id: u8) {
        if id != NAME {
            return;
        }
        let Some((_, at)) = self.chosen(&self.lines()) else { return };
        let Some(name) = file::clean_name(d.text(NAME)) else { return };
        let b = self.change();
        match at {
            At::OwnTab(i) if !b.tabs.contains(&name) => {
                let (old, new) = (tab_key(&b.tabs[i]), tab_key(&name));
                b.tabs[i] = name;
                b.groups.iter_mut().filter(|g| g.tab == old).for_each(|g| g.tab.clone_from(&new));
                b.without.iter_mut().filter(|x| **x == old).for_each(|x| x.clone_from(&new));
            }
            At::OwnGroup(i) => {
                let tab = b.groups[i].tab.clone();
                if !b.groups.iter().any(|g| g.tab == tab && g.name == name) {
                    b.groups[i].name = name;
                }
            }
            _ => {}
        }
    }
    /// The file to import: it is seen here, and nothing changes until it is accepted.
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(p) = x.downcast::<PathBuf>() else { return };
        let (mut all, out) = match All::import(&p) {
            Ok(x) => x,
            Err(e) => return d.note = Some(e),
        };
        // A file that says nothing of the buttons has none out, whatever there is here.
        for b in &mut all.of {
            b.bar_without.get_or_insert_default();
        }
        let same = |a: &file::Bars, b: &file::Bars| {
            let whole = |x: &file::Bars| {
                let mut x = x.clone();
                x.bar_without.get_or_insert_default();
                x
            };
            whole(a) == whole(b)
        };
        let programs: Vec<&str> = (0..APPS.len()).filter(|i| !same(&all.of[*i], &self.all.of[*i])).map(|i| APPS[i]).collect();
        let (keys, strange) = all.keys.as_ref().map_or_else(Default::default, |v| app.keys_that_change(v));
        self.read = vec![if programs.is_empty() && keys.is_empty() {
            crate::lang::tr("El archivo no cambia nada").to_string()
        } else {
            let mut v = programs.join(", ");
            if !keys.is_empty() {
                v.push_str(if v.is_empty() { "" } else { ", " });
                v.push_str(&crate::lang::tr("Atajos de teclado").to_lowercase());
            }
            trf!("Al aceptar cambia: {}", v)
        }];
        match all.unknown() + strange {
            0 => {}
            n => self.read.push(trf!("De otra versión, se guarda sin usarse: {}", n)),
        }
        if out > 0 {
            self.read.push(trf!("Líneas que no caben y se quedan fuera: {}", out));
        }
        (self.keys, self.all) = (keys, all);
        self.of(self.app, self.which);
        self.name(d);
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        app.set_bars(std::mem::take(&mut self.all));
        Ok(())
    }
}
