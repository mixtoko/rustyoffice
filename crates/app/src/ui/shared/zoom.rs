//! Zoom: fit to the window, several pages, a typed percentage, and the last one remembered.
use super::*;
use crate::component::Component;
use crate::ui::dialog::{Content, Control, Dialog};
use crate::word_view::{Fit, MAX_COLUMNS};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Op {
    Menu,
    Set(Choice),
    /// Ask for the percentage.
    Ask,
    /// Pages in a row, without touching the zoom.
    Single,
}
/// A zoom that can be chosen and remembered.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Choice {
    Percent(u16),
    /// Width of the page, of the data or of the slide.
    Width,
    /// The whole page, data or slide.
    Whole,
    /// So many pages side by side.
    Pages(u8),
    /// What is selected, in a sheet.
    Selection,
}
/// Percentages of the menu.
const PRESETS: [u16; 6] = [50, 75, 100, 125, 150, 200];

impl Choice {
    fn text(self) -> String {
        match self {
            Choice::Percent(n) => n.to_string(),
            Choice::Width => "width".into(),
            Choice::Whole => "whole".into(),
            Choice::Pages(n) => format!("pages{n}"),
            Choice::Selection => String::new(),
        }
    }
    fn parse(s: &str) -> Option<Choice> {
        Some(match s {
            "width" => Choice::Width,
            "whole" => Choice::Whole,
            s => match s.strip_prefix("pages") {
                Some(n) => Choice::Pages(n.parse().ok().filter(|n| (2..=MAX_COLUMNS).contains(n))?),
                None => Choice::Percent(s.parse().ok().filter(|n| (25..=500).contains(n))?),
            },
        })
    }
}

/// The last zoom of each application, and the tabs that already have theirs.
#[derive(Default)]
pub(in crate::ui) struct State {
    last: Vec<(&'static str, Option<Choice>, bool)>,
    seen: Vec<u64>,
}
impl State {
    /// The document is whole: the sheets read after the first one take it too.
    pub fn loaded(&mut self, id: u64) {
        self.seen.retain(|i| *i != id);
    }
    /// The tab goes to another window. Returns whether it had its zoom.
    pub fn take(&mut self, id: u64) -> bool {
        let n = self.seen.len();
        self.loaded(id);
        self.seen.len() < n
    }
    pub fn put(&mut self, id: u64) {
        self.seen.push(id);
    }
    fn last(&mut self, key: &'static str) -> Option<Choice> {
        if let Some(x) = self.last.iter().find(|x| x.0 == key) {
            return x.1;
        }
        let c = crate::settings::current().value(key).and_then(Choice::parse);
        self.last.push((key, c, false));
        c
    }
    fn set(&mut self, key: &'static str, c: Choice) {
        if self.last(key) == Some(c) || c == Choice::Selection {
            return;
        }
        if let Some(x) = self.last.iter_mut().find(|x| x.0 == key) {
            (x.1, x.2) = (Some(c), true);
        }
    }
    /// Writes what changed. Only when the program ends: the wheel changes it many times.
    pub fn remember(&mut self) {
        let v: Vec<_> = self.last.iter_mut().filter_map(|x| Some((x.0, x.1?)).filter(|_| std::mem::take(&mut x.2))).collect();
        if !v.is_empty() {
            // Not being able to remember it is no reason to bother.
            let _ = crate::settings::change(|a| v.iter().for_each(|(k, c)| a.set(k, c.text())));
        }
    }
}
fn key(c: Component) -> &'static str {
    match c {
        Component::Calc => "zoom_calc",
        // Not `zoom_impress` and `zoom_draw`, where 100 was the size that fits the window.
        Component::Impress => "size_impress",
        Component::Draw => "size_draw",
        _ => "zoom_writer",
    }
}

impl App {
    fn zoom_key(&self) -> Option<&'static str> {
        Some(key(match self.view()? {
            View::Word(_) => Component::Writer,
            View::Sheet(_) => Component::Calc,
            View::Slides(v) if v.is_drawing() => Component::Draw,
            View::Slides(_) => Component::Impress,
            _ => return None,
        }))
    }
    /// The zoom of the document in view, as a fraction.
    pub(in crate::ui) fn zoom_now(&self) -> Option<f32> {
        match self.view()? {
            View::Sheet(v) => Some(v.zoom()),
            View::Word(v) => Some(v.zoom),
            View::Slides(v) => Some(v.zoom()),
            _ => None,
        }
    }
    /// A document seen for the first time takes the last zoom used.
    pub(in crate::ui) fn first_zoom(&mut self) {
        let Some(p) = self.tabs.get(self.current) else { return };
        let id = p.id;
        if self.shared.zoom.seen.contains(&id) {
            return;
        }
        let Some(k) = self.zoom_key() else { return };
        let open: Vec<u64> = self.tabs.iter().map(|p| p.id).collect();
        self.shared.zoom.seen.retain(|i| open.contains(i));
        self.shared.zoom.seen.push(id);
        let Some(c) = self.shared.zoom.last(k) else { return };
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if !v.zoom_chosen() => match c {
                Choice::Width => v.fit_later(Fit::Width),
                Choice::Whole => v.fit_later(Fit::Page),
                Choice::Pages(n) => v.fit_later(Fit::Pages(n)),
                Choice::Percent(n) => v.set_zoom(n as f32 / 100.),
                Choice::Selection => {}
            },
            Some(View::Sheet(v)) => {
                if let Choice::Percent(n) = c {
                    v.default_zoom(n as f32 / 100.);
                }
            }
            Some(View::Slides(v)) if v.fits() => {
                if let Choice::Percent(n) = c {
                    v.set_zoom(n as f32 / 100.);
                }
            }
            _ => {}
        }
    }
    /// The user has changed the zoom: it is the one to remember.
    pub(in crate::ui) fn zoom_used(&mut self) {
        if self.is_reading() {
            return;
        }
        if let (Some(View::Slides(v)), Some(k)) = (self.view(), self.zoom_key()) {
            if v.fits() {
                return self.shared.zoom.set(k, Choice::Whole);
            }
        }
        if let (Some(k), Some(z)) = (self.zoom_key(), self.zoom_now()) {
            self.shared.zoom.set(k, Choice::Percent((z * 100.).round() as u16));
        }
    }
    pub(super) fn zoom_op(&mut self, o: Op) {
        match o {
            Op::Menu => self.zoom_menu(),
            Op::Set(c) => self.set_zoom(c),
            Op::Ask => {
                let now = self.zoom_now().map_or(100., |z| (z * 100.).round());
                self.open_dialog(Box::new(Ask), vec![(1, format!("{now}"))], 1);
            }
            Op::Single => {
                if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    v.set_columns(1);
                }
                self.zoom_used();
            }
        }
    }
    fn set_zoom(&mut self, c: Choice) {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => match c {
                // It is always as wide as the window; whole pages are seen in the other view.
                Choice::Width if v.is_web() => {}
                Choice::Pages(_) | Choice::Whole if v.is_web() => {
                    v.set_web(false);
                    v.as_on_screen(&mut self.fonts, 0.);
                    v.set_fit(if let Choice::Pages(n) = c { Fit::Pages(n) } else { Fit::Page });
                }
                Choice::Percent(n) => v.set_zoom(n as f32 / 100.),
                Choice::Width => v.set_fit(Fit::Width),
                Choice::Pages(n) => v.set_fit(Fit::Pages(n)),
                Choice::Whole | Choice::Selection => v.set_fit(Fit::Page),
            },
            Some(View::Sheet(v)) => match c {
                Choice::Percent(n) => v.set_zoom(n as f32 / 100.),
                c => v.fit(c == Choice::Selection, c == Choice::Width),
            },
            Some(View::Slides(v)) => match c {
                Choice::Percent(n) => v.set_zoom(n as f32 / 100.),
                Choice::Width => v.fit_width(),
                _ => v.fit_window(),
            },
            _ => return,
        }
        match (c, self.zoom_key()) {
            // What fits one sheet means nothing for the next one.
            (Choice::Width | Choice::Whole | Choice::Pages(_), Some(k @ "zoom_writer")) => self.shared.zoom.set(k, c),
            _ => self.zoom_used(),
        }
    }
    fn zoom_menu(&mut self) {
        let Some(now) = self.zoom_now() else { return };
        let set = |c| Action::Shared(Cmd::Zoom(Op::Set(c)));
        let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
        let mut v = match self.view() {
            Some(View::Word(w)) => {
                let (f, n) = (w.fitted(), w.columns());
                let mut v = vec![op(mark(f == Some(Fit::Width), "Ancho de página"), "", set(Choice::Width)), op(mark(f == Some(Fit::Page), "Página entera"), "", set(Choice::Whole)), rule()];
                v.push(op(mark(n == 1, "Una página"), "", Action::Shared(Cmd::Zoom(Op::Single))));
                for (k, s) in [(2, "Dos páginas"), (3, "Tres páginas"), (4, "Cuatro páginas")] {
                    v.push(op(mark(n == k, s), "", set(Choice::Pages(k as u8))));
                }
                v
            }
            Some(View::Sheet(_)) => vec![op(mark(false, "Ajustar a la selección"), "", set(Choice::Selection)), op(mark(false, "Ancho de los datos"), "", set(Choice::Width)), op(mark(false, "Todos los datos"), "", set(Choice::Whole))],
            Some(View::Slides(v)) => vec![op(mark(v.fits(), "Ajustar a la ventana"), "Ctrl+0", set(Choice::Whole)), op(mark(false, "Ajustar al ancho"), "", set(Choice::Width))],
            _ => return,
        };
        v.push(rule());
        let here = (now * 100.).round() as u16;
        v.extend(PRESETS.iter().map(|n| op(mark(*n == here, &crate::regional::percent(n)), "", set(Choice::Percent(*n)))));
        v.push(op(mark(!PRESETS.contains(&here), "Otro porcentaje…"), "", Action::Shared(Cmd::Zoom(Op::Ask))));
        let own = self.areas.iter().find(|z| z.1 == Action::Shared(Cmd::Zoom(Op::Menu))).map(|z| z.0);
        let (x, y) = own.map_or(self.menu_pos, |c| (c[0], c[1]));
        self.open_menu(x, y, v);
    }
}

struct Ask;
impl Content for Ask {
    fn limits(&self, _: u8) -> Option<(f64, f64)> {
        Some((25., 400.))
    }
    fn title(&self) -> String {
        "Zoom".into()
    }
    fn width(&self) -> f32 {
        300.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Porcentaje".into()), Control::TextField { id: 1, width: 90. }, Control::Label("%".into())]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let n = crate::ui::dialog::number(d.text(1).trim().trim_end_matches('%')).ok_or("Escribe un número")?;
        if !(25. ..=400.).contains(&n) {
            return Err("El zoom va del 25 al 400 %".into());
        }
        app.set_zoom(Choice::Percent(crate::ui::dialog::whole(n)? as u16));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn choices_as_text() {
        for c in [Choice::Percent(137), Choice::Width, Choice::Whole, Choice::Pages(3)] {
            assert_eq!(Choice::parse(&c.text()), Some(c));
        }
        for s in ["", "7", "9999", "pages1", "pages99", "x"] {
            assert_eq!(Choice::parse(s), None, "{s}");
        }
    }
    /// 100 % of a slide or of a drawing is its real size, whatever the window; Fit to Window is something else.
    #[test]
    fn a_hundred_is_the_real_size() {
        for new in [Action::Impress(crate::ui::impress::Op::NewPresentation), Action::New] {
            let mut b = Bench::new();
            if new == Action::New { b.app.new_drawing() } else { drop(b.app.make(new)) }
            b.paint();
            let k = |b: &mut Bench| b.app.slides().unwrap().position.k;
            let fit = k(&mut b);
            assert!((b.app.zoom_now().unwrap() - fit * 0.75).abs() < 1e-3);
            for (n, real) in [(100, 4. / 3.), (200, 8. / 3.), (50, 2. / 3.)] {
                b.app.make(Action::Shared(Cmd::Zoom(Op::Set(Choice::Percent(n)))));
                b.paint();
                assert!((k(&mut b) - real).abs() < 1e-3 && b.app.zoom_now() == Some(n as f32 / 100.), "{n}");
            }
            // The next one opens the same.
            b.app.make(Action::Impress(crate::ui::impress::Op::NewPresentation));
            b.paint();
            assert_eq!(b.app.zoom_now() == Some(0.5), new != Action::New);
            b.app.make(Action::Zoom(0));
            b.paint();
            assert!(b.app.slides().unwrap().fits());
        }
    }
    #[test]
    fn typed_and_from_the_menu() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.action(Action::Shared(Cmd::Zoom(Op::Menu)));
        b.action(Action::Shared(Cmd::Zoom(Op::Set(Choice::Pages(2)))));
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        assert_eq!((v.columns(), v.fitted()), (2, Some(Fit::Pages(2))));
        b.app.make(Action::Shared(Cmd::Zoom(Op::Ask)));
        b.paint();
        b.app.key(Key::Char('8'), Mods::default(), Some("8"));
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_some(), "8 % is too little");
        b.app.key(Key::Char('7'), Mods::default(), Some("7"));
        b.key(Key::Enter, false);
        assert_eq!(b.app.zoom_now(), Some(0.87));
        // The next document starts the same, and also a sheet with its own.
        b.app.make(Action::NewDocument);
        b.paint();
        assert_eq!(b.app.zoom_now(), Some(0.87));
        b.app.make(Action::New);
        b.paint();
        assert_eq!(b.app.zoom_now(), Some(1.));
    }
}
