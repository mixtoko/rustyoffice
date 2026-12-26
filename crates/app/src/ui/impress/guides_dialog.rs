//! The guides in figures: a list of all of them, to put one at a place, move it there or take it away.
use super::super::super::dialog::{Act, Content, Control, Dialog};
use super::super::super::measures::{self, label, show};
use super::*;

const LIST: u8 = 10;
const WAY: u8 = 11;
const PLACE: u8 = 12;
const ADD: u8 = 13;
const CHANGE: u8 = 14;
const DROP: u8 = 15;

struct Guides {
    list: Vec<Guide>,
    chosen: Option<usize>,
    vertical: bool,
    /// Of the page.
    size: (f32, f32),
}
impl App {
    pub(super) fn open_guides(&mut self) {
        let Some(v) = self.slides() else { return };
        let mut g = Guides { list: v.guides(), chosen: None, vertical: true, size: v.sizes() };
        g.sort(None);
        self.open_dialog(Box::new(g), vec![(PLACE, String::new())], PLACE);
    }
}
impl Guides {
    /// In order: the vertical ones from the left, then the others from the top. `on` goes on chosen.
    fn sort(&mut self, on: Option<Guide>) {
        self.list.sort_by(|a, b| b.vertical.cmp(&a.vertical).then(a.at.total_cmp(&b.at)));
        self.chosen = on.and_then(|g| self.list.iter().position(|x| *x == g));
    }
    fn typed(&self, d: &Dialog) -> Result<Guide, String> {
        let most = if self.vertical { self.size.0 } else { self.size.1 };
        let at = match self.chosen.and_then(|k| self.list.get(k)) {
            Some(g) if g.vertical == self.vertical && d.text(PLACE).trim() == show(g.at) => g.at,
            _ => measures::between(d.text(PLACE), 0. ..=most)?,
        };
        Ok(Guide { vertical: self.vertical, at })
    }
    fn there(&self, g: Guide) -> bool {
        self.list.iter().any(|x| x.vertical == g.vertical && (x.at - g.at).abs() < 0.05)
    }
    fn add(&mut self, d: &mut Dialog) -> Result<(), String> {
        let g = self.typed(d)?;
        if !self.there(g) {
            self.list.push(g);
        }
        // The next one is another.
        self.sort(None);
        d.set(PLACE, "");
        Ok(())
    }
    fn change(&mut self, k: usize, d: &mut Dialog) -> Result<(), String> {
        let g = self.typed(d)?;
        self.list[k] = g;
        self.sort(Some(g));
        d.set(PLACE, &show(g.at));
        Ok(())
    }
}
impl Content for Guides {
    fn title(&self) -> String {
        "Guías".into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let way = |v: bool| crate::lang::tr(if v { "Vertical" } else { "Horizontal" });
        let mut v = vec![];
        if self.list.is_empty() {
            v.push(vec![Control::Muted("Todavía no hay ninguna: escribe dónde va y pulsa «Añadir».".into())]);
        } else {
            let options = self.list.iter().map(|g| format!("{}: {} {}", way(g.vertical), show(g.at), measures::name())).collect();
            v.push(vec![Control::List { id: LIST, width: 408., rows: 6, options, selected: self.chosen.unwrap_or(usize::MAX) }]);
        }
        v.push(vec![Control::Label(label("Posición (cm)").into()), Control::TextField { id: PLACE, width: 90. }, Control::Dropdown { id: WAY, width: 150., options: vec!["Vertical".into(), "Horizontal".into()], selected: !self.vertical as usize }]);
        let one = self.chosen.is_some();
        let button = |id, text: &str, on: bool| if on { Control::Button { id, text: text.into() } } else { Control::Idle(text.into()) };
        v.push(vec![button(ADD, "Añadir", true), button(CHANGE, "Cambiar", one), button(DROP, "Quitar", one)]);
        v.push(vec![Control::Muted("Se mide desde la izquierda o desde arriba de la página".into())]);
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let r = match (a, self.chosen) {
            (Act::Choose(LIST, k), _) => {
                if let Some(g) = self.list.get(k as usize) {
                    (self.chosen, self.vertical) = (Some(k as usize), g.vertical);
                    d.set(PLACE, &show(g.at));
                }
                Ok(())
            }
            (Act::Choose(WAY, k), _) => {
                self.vertical = k == 0;
                Ok(())
            }
            (Act::Button(ADD), _) => self.add(d),
            (Act::Button(CHANGE), Some(k)) => self.change(k, d),
            (Act::Button(DROP), Some(k)) => {
                self.list.remove(k);
                self.chosen = None;
                d.set(PLACE, "");
                Ok(())
            }
            _ => return,
        };
        d.note = r.err();
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        // One typed and left there is put too.
        if !d.text(PLACE).trim().is_empty() {
            match self.chosen {
                Some(k) => self.change(k, d)?,
                None => self.add(d)?,
            }
        }
        let Some(v) = app.slides() else { return Ok(()) };
        let mut before = Guides { list: v.guides(), chosen: None, vertical: true, size: self.size };
        before.sort(None);
        if before.list != self.list {
            v.extra.snaps.hide_guides = false;
            app.put_guides(self.list.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn guides_go_where_it_is_typed() {
        for drawing in [false, true] {
            let mut b = Bench::new();
            if drawing { b.app.new_drawing() } else { b.app.new_presentation() }
            b.paint();
            let open = |b: &mut Bench| {
                b.app.make(order(SnapCmd::Places));
                b.paint();
            };
            let set = |b: &mut Bench, t: &str| b.app.dialog.as_mut().unwrap().set(PLACE, t);
            let now = |b: &mut Bench| b.app.slides().unwrap().guides().iter().map(|g| (g.vertical, (g.at / PT_CM * 100.).round() / 100.)).collect::<Vec<_>>();
            open(&mut b);
            set(&mut b, "3,5");
            b.app.dialog_action(Act::Button(ADD));
            b.app.dialog_action(Act::Choose(WAY, 1));
            set(&mut b, "20 mm");
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none());
            assert_eq!(now(&mut b), [(true, 3.5), (false, 2.)]);
            // One is moved, and the other goes.
            open(&mut b);
            b.app.dialog_action(Act::Choose(LIST, 0));
            assert_eq!(b.app.dialog.as_ref().unwrap().text(PLACE), "3,5");
            set(&mut b, "900");
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "out of the page");
            set(&mut b, "4");
            b.app.dialog_action(Act::Button(CHANGE));
            b.app.dialog_action(Act::Choose(LIST, 1));
            b.app.dialog_action(Act::Button(DROP));
            b.app.dialog_action(Act::Accept);
            assert_eq!(now(&mut b), [(true, 4.)]);
            b.app.make(Action::Undo);
            assert_eq!(now(&mut b).len(), 2);
            // Nothing changed, nothing to undo.
            open(&mut b);
            b.app.dialog_action(Act::Accept);
            b.app.make(Action::Undo);
            assert_eq!(now(&mut b), []);
        }
    }
}
