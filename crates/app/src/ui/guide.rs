//! The guide of the program (F1): what people want to do, step by step, with the orders that do
//! it one key away. Its texts are in `i18n/guide/<lang>.txt`, packed by build.rs, and are only
//! unpacked while it is open. The names of menus, orders and options are not in them: they come
//! from the tables of the menus and of the translations.
use ooxml::light_sort::LightSort as _;
use super::dialog::{Act, Content, Control, Dialog};
use super::menus::{Go, Kind};
use super::shared::palette::{folded, stem};
use super::*;
use crate::component::Component;
use crate::lang::{self, Lang};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const TABS: u8 = 1;
const SEARCH: u8 = 2;
const LIST: u8 = 3;
/// The button of the first step; the rest follow.
const STEPS: u8 = 10;
const ROWS: usize = 15;
const PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/guide.z"));
/// The languages in `PACKED`, in order.
const LANGS: &[&str] = include!(concat!(env!("OUT_DIR"), "/guide_langs.rs"));
/// The programs, by the names of their topics in the file.
const KINDS: [(Kind, &str, Component); 4] = [(Kind::Writer, "writer", Component::Writer), (Kind::Calc, "calc", Component::Calc), (Kind::Impress, "impress", Component::Impress), (Kind::Draw, "draw", Component::Draw)];

struct Order {
    /// The menu that has it, and the order there.
    menu: Go,
    action: Action,
    /// As it is found: File > Print…
    path: String,
}
#[derive(Default)]
struct Step {
    text: String,
    order: Option<Order>,
}
struct Topic {
    title: String,
    /// Without accents nor capitals: the title, its other names and the steps.
    names: [String; 3],
    steps: Vec<Step>,
}
/// Shared between the dialog and the keys that reach it.
pub(super) struct Guide {
    /// The one of the open document, whose orders can be done, and the one that is shown.
    here: Option<usize>,
    kind: Cell<usize>,
    topics: RefCell<Vec<Topic>>,
    at: Cell<usize>,
    found: RefCell<Vec<usize>>,
    text: RefCell<Option<String>>,
    /// Another dialog waits under it.
    over: bool,
}
#[derive(Default)]
pub(super) struct State {
    open: Option<Rc<Guide>>,
    /// Program and topic it was left at: it opens there again.
    last: Option<(usize, usize)>,
}

/// The texts in Spanish, which also say what the steps do, and in the language asked for.
fn texts(l: Lang) -> Option<(String, Option<String>)> {
    let all = lang::inflate(PACKED)?;
    let of = |code: &str| all.split('\0').nth(LANGS.iter().position(|c| *c == code)?).map(String::from);
    Some((of("es")?, if l == Lang::Es { None } else { of(l.code()) }))
}
/// A text of the interface, without what menus and labels add to it.
fn word(key: &str) -> String {
    if let Some(n) = key.strip_prefix('=') {
        return ::spreadsheet::catalog::by_en_name(n).map_or(n, |f| f.name()).to_string();
    }
    let s = match key.split_once("::") {
        Some((context, s)) => lang::trc(context, s).to_string(),
        // Some have the room of the check mark before them.
        None => match lang::tr(key) {
            s if s == key => lang::tr(&format!("     {key}")).to_string(),
            s => s.to_string(),
        },
    };
    s.trim().trim_end_matches(['…', ':', ' ']).to_string()
}
fn quoted(key: &str) -> String {
    let s = word(key);
    if key.starts_with('=') || key.starts_with("nivel::") {
        return s;
    }
    match lang::lang() {
        Lang::De | Lang::Pl => format!("„{s}{}", if lang::lang() == Lang::De { '“' } else { '”' }),
        Lang::En | Lang::Nl => format!("“{s}”"),
        Lang::Fr => format!("«\u{a0}{s}\u{a0}»"),
        _ => format!("«{s}»"),
    }
}
/// What is between braces.
fn keys(s: &str) -> impl Iterator<Item = &str> {
    s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0)
}
/// A sentence with the texts of the interface that the Spanish one names, in its order or,
/// with `{2}`, in another.
fn filled(s: &str, spanish: &str, f: fn(&str) -> String) -> String {
    let keys: Vec<&str> = keys(spanish).collect();
    let mut o = String::with_capacity(s.len() + 16);
    let mut n = 0;
    for (i, p) in s.split('{').enumerate() {
        match p.split_once('}').filter(|_| i > 0) {
            Some((k, rest)) => {
                let which = k.parse::<usize>().map_or(n, |k| k.wrapping_sub(1));
                o.push_str(&keys.get(which).map(|k| f(k)).unwrap_or_default());
                o.push_str(rest);
                n += 1;
            }
            None => o.push_str(p),
        }
    }
    o
}
/// The topics of a program, in the language of the interface.
fn topics(kind: usize, (spanish, own): &(String, Option<String>)) -> Vec<Topic> {
    let (kind, name, _) = KINDS[kind];
    let mut own = own.as_deref().map(str::lines);
    let mut on = false;
    let mut v: Vec<Topic> = vec![];
    for l in spanish.lines() {
        let (es, path) = l.split_once('\t').unwrap_or((l, ""));
        // A step that is only an order has no text to translate.
        let s = if es.is_empty() { "" } else { own.as_mut().and_then(|o| o.next()).unwrap_or(es) };
        if let Some(k) = es.strip_prefix("= ") {
            on = k.split(' ').any(|k| k == name);
        } else if !on {
        } else if let Some(s) = s.strip_prefix("* ") {
            let (title, others) = s.split_once(" | ").unwrap_or((s, ""));
            let names = [folded(title), folded(&filled(others, es, word)), String::new()];
            v.push(Topic { title: title.into(), names, steps: vec![] });
        } else if let Some(t) = v.last_mut() {
            let order = super::menus::find(kind, path).map(|(menu, action, path)| Order { menu, action, path });
            let text = filled(s, es, quoted);
            t.names[2] += &folded(&format!("{text} {} ", order.as_ref().map_or("", |o| &o.path)));
            t.steps.push(Step { text, order });
        }
    }
    v
}
/// How well a topic fits what is looked for; less is better.
fn rank(t: &Topic, words: &[String]) -> Option<usize> {
    let [title, others, steps] = &t.names;
    let named = |w: &String| title.contains(w.as_str()) || others.contains(w.as_str());
    let family = |w: &String| [title, others].iter().any(|s| s.split([' ', ',']).any(|p| p.starts_with(stem(w))));
    if words.iter().all(|w| title.split(' ').any(|p| p.starts_with(w.as_str()))) {
        Some(0)
    } else if words.iter().all(named) {
        Some(1)
    } else if words.iter().all(|w| named(w) || family(w)) {
        Some(2)
    } else {
        words.iter().all(|w| named(w) || family(w) || steps.contains(w.as_str())).then_some(3)
    }
}
impl Guide {
    fn show(&self, kind: usize) {
        self.kind.set(kind);
        *self.topics.borrow_mut() = texts(lang::lang()).map(|t| topics(kind, &t)).unwrap_or_default();
        *self.text.borrow_mut() = None;
        self.at.set(0);
    }
    fn look_for(&self, text: &str) {
        if self.text.borrow().as_deref() == Some(text) {
            return;
        }
        let words: Vec<String> = folded(text).split_whitespace().map(String::from).collect();
        let mut v: Vec<(usize, usize)> = self.topics.borrow().iter().enumerate().filter_map(|(i, t)| Some((rank(t, &words)?, i))).collect();
        v.light_sort();
        *self.found.borrow_mut() = v.into_iter().map(|x| x.1).collect();
        // The same text for the first time is the one it was left with.
        if self.text.replace(Some(text.into())).is_some() {
            self.at.set(0);
        }
    }
    fn move_to(&self, i: i64) {
        self.at.set(i.clamp(0, (self.found.borrow().len() as i64 - 1).max(0)) as usize);
    }
    fn chosen(&self) -> Option<usize> {
        self.found.borrow().get(self.at.get()).copied()
    }
    /// The number of the first step of the topic with an order.
    fn first_button(&self) -> Option<u8> {
        let i = self.topics.borrow().get(self.chosen()?)?.steps.iter().position(|s| s.order.is_some())?;
        Some(STEPS + i as u8)
    }
}

impl App {
    pub(super) fn open_guide(&mut self) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let here = KINDS.iter().position(|k| k.0 == self.menus_kind());
        let own = here.or_else(|| KINDS.iter().position(|k| k.2 == self.suite.component));
        let last = self.shared.guide.last.filter(|l| own.is_none_or(|k| k == l.0));
        let g = Guide { here, kind: Cell::new(0), topics: Default::default(), at: Cell::new(0), found: Default::default(), text: Default::default(), over: self.dialog.is_some() };
        g.show(last.map(|l| l.0).or(own).unwrap_or(0));
        g.at.set(last.map_or(0, |l| l.1));
        let g = Rc::new(g);
        self.shared.guide.open = Some(g.clone());
        let fields = vec![(SEARCH, String::new())];
        if let Some(d) = self.dialog.take() {
            self.dialog = Some(d.under(Box::new(Reader(g)), fields, SEARCH));
        } else {
            self.open_free_dialog(Box::new(Reader(g)), fields, SEARCH);
        }
    }
    /// F1, and the keys that go from what is looked for to the topics and to their steps.
    pub(super) fn guide_key(&mut self, k: Key, m: Mods) -> bool {
        let Some(g) = self.shared.guide.open.clone() else {
            // Over a dialog too: that is where help is needed.
            let own = self.dialog.is_some() && self.menu.is_none() && self.prompt.is_none();
            if k == Key::F1 && m == Mods::default() && own {
                self.open_guide();
                return true;
            }
            return false;
        };
        // This one and that of the state: its dialog is gone, whatever closed it.
        let gone = Rc::strong_count(&g) < 3;
        let Some(d) = self.dialog.as_mut().filter(|_| !gone) else {
            self.shared.guide.open = None;
            return false;
        };
        let (at, page) = (g.at.get() as i64, ROWS as i64 - 1);
        let to = match k {
            Key::F1 => {
                d.focus = SEARCH;
                return true;
            }
            Key::Enter if d.focus < STEPS => {
                if let Some(b) = g.first_button() {
                    d.focus = b;
                }
                return true;
            }
            Key::Up | Key::Down if d.focus >= STEPS => {
                // From one step to the next.
                d.step(if k == Key::Up { -1 } else { 1 }, STEPS);
                return true;
            }
            _ if d.focus != SEARCH && d.focus != LIST => return false,
            Key::Up if at == 0 && d.focus == LIST => {
                d.focus = SEARCH;
                return true;
            }
            // From the text, the first time only goes to the list.
            Key::Down if d.focus == SEARCH && at == 0 => 0,
            Key::Up => at - 1,
            Key::Down => at + 1,
            Key::PageUp => at - page,
            Key::PageDown => at + page,
            Key::Char(_) | Key::Backspace if d.focus == LIST && !m.ctrl && !m.alt => {
                // Goes on looking.
                d.focus = SEARCH;
                return false;
            }
            _ => return false,
        };
        g.move_to(to);
        d.focus = LIST;
        true
    }
    /// Only where it was is remembered.
    fn guide_closed(&mut self, g: &Guide) {
        // The place in the whole list, not in what was found.
        self.shared.guide = State { open: None, last: g.chosen().map(|i| (g.kind.get(), i)) };
    }
}

struct Reader(Rc<Guide>);
impl Content for Reader {
    fn title(&self) -> String {
        "Guía de uso".into()
    }
    fn width(&self) -> f32 {
        770.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let g = &self.0;
        g.look_for(d.text(SEARCH));
        let (all, found) = (g.topics.borrow(), g.found.borrow());
        let mut steps = vec![];
        match g.chosen().and_then(|i| all.get(i)) {
            Some(t) => {
                steps.push(vec![Control::Label(t.title.clone())]);
                for (i, s) in t.steps.iter().enumerate() {
                    let button = s.order.as_ref().map(|o| Control::Button { id: STEPS + i as u8, text: o.path.clone() });
                    let n = format!("{}.", i + 1);
                    if s.text.is_empty() {
                        steps.push([Control::Label(n)].into_iter().chain(button).collect());
                    } else {
                        steps.push(vec![Control::Text(format!("{n} {}", s.text))]);
                        steps.extend(button.map(|b| vec![b]));
                    }
                }
            }
            None => steps.push(vec![Control::Muted("No hay ningún tema con esas palabras".into())]),
        }
        let options = found.iter().filter_map(|i| all.get(*i)).map(|t| t.title.clone()).collect();
        vec![
            vec![Control::Tabs { id: TABS, options: KINDS.iter().map(|k| k.2.name()).collect(), selected: g.kind.get() }],
            vec![Control::Label("Buscar".into()), Control::TextField { id: SEARCH, width: 300. }],
            vec![Control::List { id: LIST, width: 330., rows: ROWS, options, selected: g.at.get() }, Control::Column(400., steps)],
        ]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let g = &self.0;
        match a {
            Act::Choose(TABS, k) => {
                g.show((k as usize).min(KINDS.len() - 1));
            }
            Act::Choose(LIST, i) => g.move_to(i as i64),
            Act::Button(b) if b >= STEPS => {
                let order = g.chosen().and_then(|i| g.topics.borrow().get(i)?.steps.get((b - STEPS) as usize)?.order.as_ref().map(|o| (o.menu, o.action)));
                let Some((menu, action)) = order else { return };
                if g.over {
                    d.note = Some("Cierra antes el cuadro que hay debajo".into());
                } else if g.here != Some(g.kind.get()) {
                    d.note = Some(trf!("Abre antes un documento de {}", KINDS[g.kind.get()].2.name()));
                } else if let Some(a) = app.ready(menu, action) {
                    app.guide_closed(g);
                    app.shared.chosen = Some(a);
                    d.close = true;
                } else {
                    d.note = Some("Ahora no se puede: haz antes lo que dicen los pasos".into());
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        app.guide_closed(&self.0);
    }
}

#[cfg(test)]
mod tests;
