//! Any order of the program by its name (Shift+Esc, as in LibreOffice).
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ROWS: usize = 14;
/// Menus inside menus are followed this far.
const DEPTH: usize = 4;

pub(super) struct Item {
    /// As shown: name, menu it comes from and keys.
    text: String,
    /// Without accents nor capitals: name, and menu with name.
    name: String,
    all: String,
    order: Action,
}
/// Shared between the dialog and the keys that reach it.
#[derive(Default)]
pub(in crate::ui) struct Palette {
    items: Vec<Item>,
    at: Cell<usize>,
    text: RefCell<Option<String>>,
    found: RefCell<Vec<usize>>,
}

/// Lower case and without accents, to compare what is typed with a name.
pub(super) fn folded(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}
/// A name without check marks, arrows nor dots.
fn plain(s: &str) -> String {
    s.replace(['✓', '▾', '▸', '›'], "").trim().trim_end_matches('…').trim().to_string()
}
/// The start of a long word, which those of its family share.
fn stem(w: &str) -> &str {
    let n = w.chars().count();
    if n < 7 { w } else { w.char_indices().nth((n - 4).max(5)).map_or(w, |(i, _)| &w[..i]) }
}
/// How well a name fits; less is better.
fn rank(i: &Item, words: &[String]) -> Option<usize> {
    if !words.iter().all(|w| i.all.contains(w.as_str())) {
        // Another word of the same family: «numbering» for «number the headings».
        return words.iter().all(|w| i.all.split(' ').any(|p| p.starts_with(stem(w)))).then_some(5);
    }
    let first = words.first()?;
    let whole = words.join(" ");
    Some(if i.name == whole {
        0
    } else if i.name.starts_with(&whole) {
        1
    } else if i.name.split(' ').any(|p| p.starts_with(first.as_str())) && words.iter().all(|w| i.name.contains(w.as_str())) {
        2
    } else if words.iter().all(|w| i.name.contains(w.as_str())) {
        3
    } else {
        4
    })
}
impl Palette {
    fn find(&self, text: &str) {
        if self.text.borrow().as_deref() == Some(text) {
            return;
        }
        let words: Vec<String> = folded(text).split_whitespace().map(String::from).collect();
        let mut v: Vec<(usize, usize)> = match words.is_empty() {
            true => (0..self.items.len()).map(|i| (0, i)).collect(),
            false => self.items.iter().enumerate().filter_map(|(i, x)| Some((rank(x, &words)?, i))).collect(),
        };
        v.light_sort();
        *self.found.borrow_mut() = v.into_iter().map(|x| x.1).collect();
        *self.text.borrow_mut() = Some(text.into());
        self.at.set(0);
    }
    /// First row in view.
    fn from(&self) -> usize {
        let n = self.found.borrow().len();
        self.at.get().saturating_sub(ROWS / 2).min(n.saturating_sub(ROWS))
    }
    fn step(&self, d: i64) {
        let n = self.found.borrow().len() as i64;
        self.at.set((self.at.get() as i64 + d).clamp(0, (n - 1).max(0)) as usize);
    }
    fn chosen(&self) -> Option<Action> {
        let i = *self.found.borrow().get(self.at.get())?;
        Some(self.items[i].order)
    }
}

/// The last word of how an action is written in the code: `Menu` in `Lists(Menu)`.
fn opens_menu(a: Action) -> bool {
    if matches!(a, Action::RecentMenu(_) | Action::FontsMenu | Action::StylesMenu | Action::FilterMenu(_) | Action::TableMenu) {
        return false;
    }
    let s = format!("{a:?}");
    let s = s.trim_end_matches(')').rsplit('(').next().unwrap_or("");
    s.ends_with("Menu") || matches!(s, "MenuShow" | "Tools")
}
/// The menus of the bars, in case they are not in view.
fn roots() -> [(Action, &'static str); 18] {
    use crate::ui::impress::{Op, OpP, OpX};
    use crate::ui::writer::Extra;
    [
        (Action::FileMenu, "Archivo"),
        (Action::Spell(spelling::Oo::Tools), "Herramientas"),
        (Action::WriterLayout(writer_layout::Am::ViewMenu), "Ver"),
        (Action::Shared(Cmd::ViewMenu), "Ver"),
        (Action::Dialog(Act::DataMenu), "Datos"),
        (crate::ui::calc_cells::order(crate::ui::calc_cells::CellsOp::Menu), "Celdas"),
        (Action::InsertMenu, "Insertar"),
        (Action::Writer(Extra::ReviewMenu), "Revisar"),
        (Action::Help(help::Ay::Menu), "Ayuda"),
        (Action::Impress(Op::ViewMenu), "Ver"),
        (Action::Impress(Op::InsertMenu), "Insertar"),
        (Action::Impress(Op::ArrangeMenu), "Organizar"),
        (Action::Impress(Op::LayoutMenu), "Diseño"),
        (Action::Impress(Op::TransitionMenu), "Transición"),
        (Action::Impress(Op::AnimationMenu), "Animación"),
        (Action::Impress(Op::Extra(OpX::MenuShow)), "Presentar"),
        (Action::Impress(Op::Master(OpP::BackgroundMenu)), "Fondo"),
        (Action::Impress(Op::Master(OpP::ThemeMenu)), "Tema"),
    ]
}

impl App {
    /// Keys that open the palette wherever nothing else is asking for them.
    pub(super) fn palette_key(&mut self, k: Key, m: Mods) -> bool {
        k == Key::Esc && m.shift && !m.ctrl && !m.alt && !self.modal()
    }
    pub(super) fn open_palette(&mut self) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let p = Rc::new(Palette { items: self.every_order(), ..Default::default() });
        self.shared.palette = Some(p.clone());
        self.open_free_dialog(Box::new(Ask(p)), vec![(1, String::new())], 1);
    }
    /// The orders of the bars, their menus and the shortcuts, each once.
    fn every_order(&mut self) -> Vec<Item> {
        let (pos, note, menu) = (self.menu_pos, self.tabs.get(self.current).and_then(|p| p.note.clone()), self.menu.take());
        let mut v: Vec<(String, String, Action)> = vec![];
        let word = matches!(self.view(), Some(View::Word(_)));
        let slides = matches!(self.view(), Some(View::Slides(_)));
        let any = matches!(self.view(), Some(View::Sheet(_) | View::Word(_) | View::Slides(_)));
        for (a, name) in roots() {
            let here = match a {
                Action::WriterLayout(_) | Action::InsertMenu | Action::Writer(_) => word,
                Action::Dialog(_) => matches!(self.view(), Some(View::Sheet(_))),
                Action::Shared(_) => any && !word && !slides,
                Action::Impress(_) => slides,
                _ => true,
            };
            if here {
                self.orders_of(a, &crate::lang::tr(name), 0, &mut v);
            }
        }
        let bars: Vec<Action> = self.areas.iter().map(|z| z.1).collect();
        for a in bars {
            let name = crate::lang::tr(crate::ui::access::tooltip(a)).to_string();
            if name.is_empty() || matches!(a, Action::Close(_) | Action::Next(_) | Action::CloseSearch | Action::ScrollSheetTabs(_)) {
                continue;
            }
            if opens_menu(a) {
                self.orders_of(a, &name, 0, &mut v);
            }
            v.push((name, String::new(), a));
        }
        v.extend(self.table_orders().into_iter().map(|(n, a)| (n, String::new(), a)));
        (self.menu_pos, self.menu) = (pos, menu);
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = note;
        }
        let mut seen: Vec<Action> = vec![];
        let mut out = vec![];
        for (name, from, order) in v {
            if name.is_empty() || seen.contains(&order) || order == Action::Shared(Cmd::Palette) {
                continue;
            }
            seen.push(order);
            let keys = crate::lang::shortcut(self.keys_of(order)).into_owned();
            let shown = if from.is_empty() { name.clone() } else { format!("{name}   ({from})") };
            out.push(Item { text: format!("{shown}\t{keys}"), all: folded(&format!("{from} {name}")), name: folded(&name), order });
        }
        out
    }
    /// What a menu has, with the menus inside it.
    fn orders_of(&mut self, a: Action, from: &str, depth: usize, v: &mut Vec<(String, String, Action)>) {
        // The size and margins of the page need the document open to edit, which may take long.
        if a == Action::PageMenu && matches!(self.view(), Some(View::Word(w)) if !w.is_editing()) {
            return;
        }
        let n = self.areas.len();
        if !self.areas.iter().any(|z| z.1 == a) {
            self.areas.push(([0.; 4], a));
        }
        self.menu = None;
        self.make(a);
        self.areas.truncate(n);
        let Some(bar::Menu { what: bar::List::Options(ops), .. }) = self.menu.take() else { return };
        for o in ops {
            let Some(b) = o.order else { continue };
            // The names of styles and fonts are not orders.
            if bar::is_document_cmd(Some(b)) || v.iter().any(|x| x.2 == b) {
                continue;
            }
            let name = plain(&crate::lang::tr(&o.text));
            v.push((name.clone(), from.into(), b));
            if depth < DEPTH && opens_menu(b) {
                self.orders_of(b, &name, depth + 1, v);
            }
        }
    }
    /// Up and Down move in the list while typing.
    pub(super) fn palette_list_key(&mut self, k: Key) -> bool {
        if self.dialog.is_none() {
            self.shared.palette = None;
        }
        let Some(p) = &self.shared.palette else { return false };
        match k {
            Key::Up => p.step(-1),
            Key::Down => p.step(1),
            Key::PageUp => p.step(-(ROWS as i64)),
            Key::PageDown => p.step(ROWS as i64),
            _ => return false,
        }
        true
    }
    pub(super) fn palette_wheel(&mut self, dy: f64) -> bool {
        let Some(p) = self.shared.palette.as_ref().filter(|_| self.dialog.is_some()) else { return false };
        p.step(dy.signum() as i64 * 3);
        true
    }
    /// What was chosen in the palette, once its dialog is gone.
    pub(in crate::ui) fn run_chosen(&mut self) -> Option<WindowCommand> {
        let a = self.shared.chosen.take()?;
        self.shared.palette = None;
        // A menu opens where the palette was.
        self.menu_pos = ((self.content[0] + (self.content[2] - 620.) / 2.).max(0.), self.content[1] + 8.);
        self.make(a)
    }
}

struct Ask(Rc<Palette>);
impl Content for Ask {
    fn title(&self) -> String {
        "Buscar una orden".into()
    }
    fn width(&self) -> f32 {
        620.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Ejecutar")
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        self.0.find(d.text(1));
        let found = self.0.found.borrow();
        let from = self.0.from();
        let options: Vec<String> = found.iter().skip(from).take(ROWS).map(|i| self.0.items[*i].text.clone()).collect();
        let mut v = vec![vec![Control::TextField { id: 1, width: 588. }]];
        v.push(vec![Control::List { id: 2, width: 588., rows: ROWS, options, selected: self.0.at.get() - from.min(self.0.at.get()) }]);
        if found.is_empty() {
            v.push(vec![Control::Muted("Ninguna orden se llama así".into())]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        if let Act::Choose(2, i) = a {
            self.0.at.set(self.0.from() + i as usize);
            if self.accept(app, d).is_ok() {
                d.close = true;
            }
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.0.find(d.text(1));
        app.shared.chosen = Some(self.0.chosen().ok_or("Ninguna orden se llama así")?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;
    const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    #[test]
    fn a_word_of_the_same_family_finds_it() {
        let item = |s: &str| Item { text: s.into(), all: folded(s), name: folded(s), order: Action::Save };
        let words = |s: &str| s.split(' ').map(folded).collect::<Vec<_>>();
        assert_eq!(rank(&item("Numerar los títulos"), &words("numeración títulos")), Some(5));
        assert_eq!(rank(&item("Numerar los títulos"), &words("numerar")), Some(1));
        assert_eq!(rank(&item("Nueva hoja"), &words("numeración")), None);
    }
    #[test]
    fn finds_and_runs() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "hola");
        b.app.key(Key::Esc, SHIFT, None);
        b.paint();
        // Without accents, and the words in any order.
        write(&mut b, "pagina salto");
        assert_eq!(b.app.shared.palette.as_ref().unwrap().chosen(), Some(Action::PageBreak));
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        assert_eq!(v.pages.len(), 2);
        // A menu opens in view, below the bars.
        b.app.key(Key::Esc, SHIFT, None);
        b.paint();
        write(&mut b, "configurar pagina");
        b.key(Key::Enter, false);
        assert!(b.app.menu.take().is_some_and(|m| m.y > b.app.content[1]));
        // One that needs the window, with the mouse.
        b.app.key(Key::Esc, SHIFT, None);
        b.paint();
        write(&mut b, "guardar como");
        assert!(matches!(b.action(Action::Dialog(Act::Choose(2, 0))), Some(WindowCommand::SaveAs { .. })));
        assert!(b.app.dialog.is_none());
    }
    #[test]
    fn every_application_has_its_own() {
        for (new, has, has_not) in [
            (Action::New, vec!["insertar celdas", "volver a calcular", "inmovilizar la primera fila", "filtro", "sumar", "zoom", "imprimir", "propiedades"], "nota al pie"),
            (Action::NewDocument, vec!["referencia cruzada", "bibliografia", "actualizar indices y referencias", "numeracion de las notas", "texto automatico", "documento", "reglas", "dos paginas", "nota al pie", "negrita", "ortografia", "indice alfabetico"], "filtro"),
            (Action::Impress(crate::ui::impress::Op::NewPresentation), vec!["mas formas", "campo", "rejilla y guias", "presentar", "negrita", "clasificador"], "nota al pie"),
        ] {
            let mut b = Bench::new();
            b.app.make(new);
            b.paint();
            let (tabs, changed) = (b.app.tabs.len(), b.app.tabs[0].is_modified());
            let v = b.app.every_order();
            for h in has {
                assert!(v.iter().any(|i| i.name.contains(h)), "{h} in {new:?}: {:?}", v.iter().map(|i| &i.name).collect::<Vec<_>>());
            }
            assert!(!v.iter().any(|i| i.name == has_not), "{has_not}");
            assert!(v.len() > 60, "{}", v.len());
            // Looking for them does nothing.
            assert!(b.app.menu.is_none() && b.app.dialog.is_none() && b.app.prompt.is_none() && b.app.common.dialog.is_none());
            assert_eq!((b.app.tabs.len(), b.app.tabs[0].is_modified()), (tabs, changed));
        }
    }
}
