//! Any order of the program by its name (Shift+Esc, as in LibreOffice).
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::my_bars::other_names::Whose;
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
    /// What other programs call it (`my_bars::other_names`), written the same way.
    others: Vec<String>,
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
pub(in crate::ui) fn folded(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'ą' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'ę' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' | 'ć' => 'c',
            'ñ' | 'ń' => 'n',
            'ł' => 'l',
            'ś' => 's',
            'ź' | 'ż' => 'z',
            c => c,
        })
        .collect()
}
/// A name without check marks, arrows nor dots.
fn plain(s: &str) -> String {
    s.replace(['✓', '▾', '▸', '›'], "").trim().trim_end_matches('…').trim().to_string()
}
/// The start of a long word, which those of its family share.
pub(in crate::ui) fn stem(w: &str) -> &str {
    let n = w.chars().count();
    if n < 7 { w } else { w.char_indices().nth((n - 4).max(5)).map_or(w, |(i, _)| &w[..i]) }
}
/// How well an order fits, by its name or by another one it has; less is better.
fn rank(i: &Item, words: &[String]) -> Option<usize> {
    let whole = words.join(" ");
    let other = i.others.iter().map(|n| n.strip_prefix('!').unwrap_or(n)).filter_map(|n| match n {
        n if n == whole => Some(1),
        n if n.starts_with(&whole) => Some(3),
        n if words.iter().all(|w| n.split(' ').any(|p| p.starts_with(w.as_str()))) => Some(5),
        _ => None,
    });
    other.chain(own_rank(i, words)).min()
}
fn own_rank(i: &Item, words: &[String]) -> Option<usize> {
    if !words.iter().all(|w| i.all.contains(w.as_str())) {
        // Another word of the same family: «numbering» for «number the headings».
        return words.iter().all(|w| i.all.split(' ').any(|p| p.starts_with(stem(w)))).then_some(8);
    }
    let first = words.first()?;
    let whole = words.join(" ");
    Some(if i.name == whole {
        0
    } else if i.name.starts_with(&whole) {
        2
    } else if i.name.split([' ', '(']).any(|p| p.starts_with(first.as_str())) && words.iter().all(|w| i.name.contains(w.as_str())) {
        4
    } else if words.iter().all(|w| i.name.contains(w.as_str())) {
        6
    } else {
        7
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
            false => self.items.iter().enumerate().filter_map(|(i, x)| Some((rank(x, &words)? + 1, i))).collect(),
        };
        // The one that people mean with that name, though another order is called just so.
        let meant = format!("!{}", words.join(" "));
        v.iter_mut().filter(|x| self.items[x.1].others.contains(&meant)).for_each(|x| x.0 = 0);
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
    crate::ui::menus::opens_menu(a)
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
        for i in 0..self.menus_count() {
            let name = plain(self.menus_title(i));
            self.orders_of(Action::Menus(crate::ui::menus::Go::Top(i)), &name, 0, &mut v);
        }
        let bars: Vec<Action> = self.areas.iter().map(|z| z.1).chain(self.hidden.iter().map(|h| h.0)).collect();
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
        // In no bar: they are in the menu of a link and of an object.
        if matches!(self.view(), Some(View::Word(w)) if w.is_editing()) {
            let of = |s: &str, a: Action| (crate::lang::tr(s).to_string(), String::new(), a);
            v.push(of("Quitar hipervínculo", Action::Writer(crate::ui::writer::Extra::RemoveLink)));
            v.push(of("Duplicar", Action::WriterLayout(crate::ui::writer_layout::Am::Duplicate)));
        }
        let loose = self.loose_orders();
        v.extend(loose.iter().map(|x| (crate::lang::tr(x.0).to_string(), String::new(), x.2)));
        (self.menu_pos, self.menu) = (pos, menu);
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = note;
        }
        let mut seen: Vec<Action> = vec![];
        let mut out: Vec<Item> = vec![];
        for (name, from, order) in v {
            if name.is_empty() || order == Action::Shared(Cmd::Palette) {
                continue;
            }
            if let Some(i) = seen.iter().position(|a| *a == order) {
                // Found by what its button says too.
                out[i].all.push(' ');
                out[i].all.push_str(&folded(&name));
                continue;
            }
            seen.push(order);
            let keys = crate::lang::shortcut(loose.iter().find(|x| x.2 == order).map_or(self.keys_of(order), |x| x.1)).into_owned();
            let shown = if from.is_empty() { name.clone() } else { format!("{name}   ({from})") };
            out.push(Item { text: format!("{shown}\t{keys}"), all: folded(&format!("{from} {name}")), name: folded(&name), others: vec![], order });
        }
        let kind = self.menus_kind();
        let others = crate::ui::my_bars::other_names::others(kind);
        for known in crate::ui::my_bars::catalog(kind) {
            let others = others.iter().find(|o| o.0 == Whose::Order(known.order)).map(|o| o.1.clone()).unwrap_or_default();
            match out.iter_mut().find(|i| crate::ui::menus::whole(i.order) == known.order) {
                Some(i) => i.others.extend(others),
                // One that only the ribbon has.
                None => {
                    let (name, from) = (plain(known.title()), crate::ui::menus::named(known.menu));
                    let keys = crate::lang::shortcut(self.keys_of(known.order)).into_owned();
                    out.push(Item { text: format!("{name}   ({from})\t{keys}"), all: folded(&format!("{from} {name}")), name: folded(&name), others, order: known.order });
                }
            }
        }
        for (whose, names) in others {
            if let Whose::Named(n) = whose {
                out.iter_mut().filter(|i| i.name == n).for_each(|i| i.others.extend(names.iter().cloned()));
            }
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
        // That of the colour of a cell is a panel, which took what was typed next.
        self.picker.open = None;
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
        self.forget_palette();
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
    /// Its dialog had the other reference: once closed, the keys are for whichever is open now.
    fn forget_palette(&mut self) {
        if self.shared.palette.as_ref().is_some_and(|p| Rc::strong_count(p) < 2) {
            self.shared.palette = None;
        }
    }
    pub(super) fn palette_wheel(&mut self, dy: f64) -> bool {
        self.forget_palette();
        let Some(p) = &self.shared.palette else { return false };
        let n = self.wheel.rows(("palette", 0), dy, 3);
        if n != 0 {
            p.step(n);
        }
        true
    }
    /// What was chosen in the palette, once its dialog is gone.
    pub(in crate::ui) fn run_chosen(&mut self) -> Option<WindowCommand> {
        let a = self.shared.chosen.take()?;
        self.shared.palette = None;
        // A menu opens where the palette was.
        self.menu_pos = ((self.content[0] + (self.content[2] - 620.) / 2.).max(0.), self.whole()[1] + 8.);
        self.open_without_button(a)
    }
}

struct Ask(Rc<Palette>);
impl Content for Ask {
    fn list_name(&self, id: u8) -> &'static str {
        if id == 2 { "Órdenes" } else { "" }
    }
    /// Not before something is typed or chosen: what it opens with is its box.
    fn follows(&self, d: &Dialog) -> Option<u8> {
        (d.focus == 1 && (!d.text(1).is_empty() || self.0.at.get() > 0)).then_some(2)
    }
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
        let item = |s: &str| Item { text: s.into(), all: folded(s), name: folded(s), others: vec![], order: Action::Save };
        let words = |s: &str| s.split(' ').map(folded).collect::<Vec<_>>();
        assert_eq!(rank(&item("Numerar los títulos"), &words("numeración títulos")), Some(8));
        assert_eq!(rank(&item("Numerar los títulos"), &words("numerar")), Some(2));
        assert_eq!(rank(&item("Nueva hoja"), &words("numeración")), None);
    }
    /// The size of the letters of a drawing, whose button does not fit in the bar.
    #[test]
    fn a_menu_whose_button_is_hidden_opens() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.paint();
        b.app.make(Action::Impress(crate::ui::impress::Op::TextBox));
        b.paint();
        assert!(!b.app.areas.iter().any(|z| z.1 == Action::MenuSize), "it is hidden");
        b.app.shared.chosen = Some(Action::MenuSize);
        b.app.run_chosen();
        b.paint();
        assert!(b.app.areas.iter().any(|z| matches!(z.1, Action::Picker(crate::ui::picker::Op::Row(_)))));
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
    /// In a table there are orders that open a panel of colours: looking for them does not leave it open.
    #[test]
    fn what_is_typed_in_a_table_goes_to_the_box() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.paste_from(&mut crate::clip::Memory(Some(crate::clip::Offer::new("a\tb".into(), Some(std::sync::Arc::new(crate::clip::Ready(crate::clip::HTML, std::sync::Arc::new(b"<table><tr><td>a</td><td>b</td></tr></table>".to_vec()))))))));
        b.key(Key::Up, false);
        b.paint();
        b.app.key(Key::Esc, SHIFT, None);
        assert!(b.app.picker.open.is_none());
        b.paint();
        write(&mut b, "quitar tabla");
        assert_eq!(b.app.shared.palette.as_ref().unwrap().chosen(), Some(Action::RemoveTable));
    }
    /// An order goes before the menu that it is in.
    #[test]
    fn an_order_goes_before_a_menu() {
        for asked in ["tabla de datos", "operaciones múltiples"] {
            let mut b = Bench::new();
            b.app.make(Action::New);
            b.app.key(Key::Esc, SHIFT, None);
            b.paint();
            write(&mut b, asked);
            b.key(Key::Enter, false);
            b.paint();
            assert!(b.app.menu.is_none(), "{asked}");
            assert_eq!(b.app.dialog.as_ref().expect(asked).title_text(), "Tabla de datos");
        }
    }
    /// The order and the box of its dialog have the same name, and the one it had before still finds it.
    #[test]
    fn the_first_page_is_called_the_same_everywhere() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        let p = Palette { items: b.app.every_order(), ..Default::default() };
        let order = Action::Writer(crate::ui::writer::Extra::DifferentFirst);
        assert_eq!(p.items.iter().find(|i| i.order == order).unwrap().text.split("   (").next(), Some("Primera página diferente"));
        for asked in ["primera página diferente", "primera página distinta"] {
            p.find(asked);
            assert_eq!(p.chosen(), Some(order), "{asked}");
        }
    }
    /// By what Excel, Word or LibreOffice call it, with our name and its menu in the list.
    #[test]
    fn finds_by_the_name_of_other_programs() {
        for l in crate::lang::Lang::ALL {
            crate::lang::set_global(l);
            for new in [Action::New, Action::NewDocument, Action::Impress(crate::ui::impress::Op::NewPresentation)] {
                let mut b = Bench::new();
                b.app.make(new);
                b.paint();
                let p = Palette { items: b.app.every_order(), ..Default::default() };
                let mut bad = vec![];
                for i in &p.items {
                    for n in &i.others {
                        p.find(n.trim_start_matches('!'));
                        let first: Vec<&Item> = p.found.borrow().iter().take(5).map(|i| &p.items[*i]).collect();
                        if !first.iter().any(|x| x.order == i.order) {
                            bad.push(format!("{n}: {} not among {:?}", i.name, first.iter().map(|x| &x.name).collect::<Vec<_>>()));
                        }
                    }
                }
                assert!(bad.is_empty(), "{l:?} {new:?}\n{}", bad.join("\n"));
            }
        }
        crate::lang::set_global(crate::lang::Lang::Es);
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.key(Key::Esc, SHIFT, None);
        b.paint();
        write(&mut b, "Autoajustar");
        let p = b.app.shared.palette.clone().unwrap();
        assert!(p.items[p.found.borrow()[0]].text.starts_with("Ancho óptimo   (Columnas)"), "{}", p.items[p.found.borrow()[0]].text);
    }
    /// The orders of a new document of a program, as tests/asked_orders.txt calls it.
    fn orders_in(program: &str) -> (menus::Kind, Palette) {
        let mut b = Bench::new();
        match program {
            "writer" => drop(b.app.make(Action::NewDocument)),
            "calc" => drop(b.app.make(Action::New)),
            "impress" => drop(b.app.make(Action::Impress(crate::ui::impress::Op::NewPresentation))),
            "draw" => b.app.new_drawing(),
            _ => panic!("{program}"),
        }
        b.paint();
        (b.app.menus_kind(), Palette { items: b.app.every_order(), ..Default::default() })
    }
    /// What people that come from Office or LibreOffice look for, and what has to be the first one:
    /// `tests/asked_orders.txt`. With `ASKED=1` it writes what comes out for each.
    #[test]
    fn what_is_asked_for_comes_first() {
        let list = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/asked_orders.txt")).unwrap();
        let speak = |lang: &str| crate::lang::set_global(crate::lang::Lang::ALL.into_iter().find(|l| l.code() == lang).unwrap());
        let key = |kind: menus::Kind, a: Action| crate::ui::my_bars::other_names::key_of(kind, a).unwrap_or_else(|| format!("{a:?}"));
        let (mut bad, mut n) = (vec![], 0);
        let mut sections: Vec<(&str, &str, Vec<(&str, &str)>)> = vec![];
        for l in list.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            match l.strip_prefix('=') {
                Some(s) => {
                    let (lang, program) = s.split_once(' ').unwrap();
                    sections.push((lang, program, vec![]));
                }
                None => sections.last_mut().unwrap().2.push(l.split_once('\t').unwrap_or((l, ""))),
            }
        }
        for (lang, program, rows) in sections.iter().filter(|s| s.1 != "all") {
            speak(lang);
            let (kind, p) = orders_in(program);
            for (name, wanted) in rows {
                n += 1;
                p.find(name);
                let found = p.found.borrow();
                let first = found.first().map_or("-".to_string(), |i| key(kind, p.items[*i].order));
                if std::env::var_os("ASKED").is_some() {
                    eprintln!("{kind:?}\t{name}\t{first}\t{}", found.iter().take(3).map(|i| p.items[*i].text.split('\t').next().unwrap().to_string()).collect::<Vec<_>>().join(" / "));
                } else if !wanted.split('|').any(|w| w == first) {
                    bad.push(format!("{kind:?} {name}: {first} and not {wanted}"));
                }
            }
            // A name says nothing of a program that it is not under. RustyImpress and RustyDraw share
            // most of their orders: what finds one of them in one finds something in the other.
            let sister = match *program {
                "impress" => "draw",
                "draw" => "impress",
                _ => "",
            };
            let of = |program: &str| sections.iter().filter(|s| s.0 == *lang && s.1 == program).flat_map(|s| &s.2).copied().collect::<Vec<_>>();
            let shared = of(sister).into_iter().filter(|(_, wanted)| p.items.iter().any(|i| key(kind, i.order) == *wanted));
            for (name, _) in of("all").into_iter().chain(shared).filter(|x| !rows.iter().any(|r| r.0 == x.0)) {
                p.find(name);
                if p.found.borrow().is_empty() {
                    bad.push(format!("{kind:?} {name}: nothing, and it is asked for in the others"));
                }
            }
        }
        crate::lang::set_global(crate::lang::Lang::Es);
        assert!(n > 0 && bad.is_empty(), "{} of {n} names of tests/asked_orders.txt give something else first:\n{}", bad.len(), bad.join("\n"));
    }
    /// The digital signature of a saved file goes before signing by hand, which is still there.
    #[test]
    fn to_sign_is_to_sign_digitally() {
        for (lang, word) in [("es", "firmar"), ("en", "sign"), ("de", "unterschreiben"), ("fr", "signer"), ("it", "firmare")] {
            crate::lang::set_global(crate::lang::Lang::ALL.into_iter().find(|l| l.code() == lang).unwrap());
            for (new, name) in [(Action::NewDocument, "a.docx"), (Action::New, "a.xlsx")] {
                let mut b = Bench::new();
                b.app.make(new);
                b.app.tabs[0].path = name.into();
                b.paint();
                let p = Palette { items: b.app.every_order(), ..Default::default() };
                p.find(word);
                let found: Vec<Action> = p.found.borrow().iter().map(|i| p.items[*i].order).collect();
                assert_eq!(found[0], Action::Signing(crate::ui::signing::Op::Sign), "{lang} {name}");
                assert!(found.iter().any(|a| matches!(a, Action::Shared(Cmd::Pencil(_)))), "{lang} {name}");
            }
        }
        crate::lang::set_global(crate::lang::Lang::Es);
    }
    #[test]
    fn every_application_has_its_own() {
        for (new, has, has_not) in [
            (Action::New, vec!["insertar celdas", "volver a calcular", "inmovilizar la primera fila", "filtro", "sumar", "zoom", "imprimir", "propiedades"], "nota al pie"),
            (Action::NewDocument, vec!["referencia cruzada", "bibliografia", "actualizar indices y referencias", "numeracion de las notas", "texto automatico", "documento", "reglas", "dos paginas", "nota al pie", "negrita", "ortografia", "indice alfabetico"], "filtro"),
            (Action::Impress(crate::ui::impress::Op::NewPresentation), vec!["mas formas", "campo", "rejilla y guias", "presentacion", "negrita", "clasificador"], "nota al pie"),
        ] {
            let mut b = Bench::new();
            b.app.make(new);
            b.paint();
            let (tabs, changed) = (b.app.tabs.len(), b.app.tabs[0].is_modified());
            let v = b.app.every_order();
            for h in has {
                assert!(v.iter().any(|i| i.all.contains(h)), "{h} in {new:?}: {:?}", v.iter().map(|i| &i.name).collect::<Vec<_>>());
            }
            assert!(!v.iter().any(|i| i.name == has_not), "{has_not}");
            assert!(v.len() > 60, "{}", v.len());
            // Looking for them does nothing.
            assert!(b.app.menu.is_none() && b.app.dialog.is_none() && b.app.prompt.is_none() && b.app.common.dialog.is_none());
            assert_eq!((b.app.tabs.len(), b.app.tabs[0].is_modified()), (tabs, changed));
        }
    }
}
