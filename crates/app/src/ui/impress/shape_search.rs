//! Every shape of the library by name: typing part of it leaves those that have it. The list has
//! the names; next to it, the drawing of the one chosen.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::stroke::draw_shapes;
use super::*;

pub(super) const SEARCH: u8 = 10;
const LIST: u8 = 11;
const ROWS: usize = 12;
const SAMPLE: f32 = 190.;

struct Shapes {
    chosen: usize,
    /// What was looked for when `chosen` was picked.
    searched: String,
    /// These ones get that shape, instead of drawing a new one.
    change: Vec<u32>,
}

/// Lower case and without accents, to look for a name.
fn plain(s: &str) -> String {
    s.to_lowercase()
        .chars()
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
/// Shapes whose name, or that of their group, has every word: group and place in it.
fn found(what: &str) -> Vec<(u8, u8)> {
    let words: Vec<String> = plain(what).split_whitespace().map(String::from).collect();
    let mut v = vec![];
    for (g, (group, shapes)) in draw_shapes::LIBRARY.iter().enumerate() {
        let group = plain(crate::lang::tr(group));
        for (k, (name, _)) in shapes.iter().enumerate() {
            let name = plain(crate::lang::tr(name));
            if words.iter().all(|w| name.contains(w.as_str()) || group.contains(w.as_str())) {
                v.push((g as u8, k as u8));
            }
        }
    }
    v
}

impl App {
    pub(super) fn open_shape_search(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        self.open_dialog(Box::new(Shapes { chosen: 0, searched: String::new(), change: vec![] }), vec![(SEARCH, String::new())], SEARCH);
    }
    /// The chosen shapes, or pictures, with another outline: what they have inside stays.
    pub(super) fn change_shape(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let change = self.affected();
        if change.is_empty() {
            return self.notify("Elige antes un objeto");
        }
        self.open_dialog(Box::new(Shapes { chosen: 0, searched: String::new(), change }), vec![(SEARCH, String::new())], SEARCH);
    }
    /// Puts a shape of the library in the middle of what is seen of the page.
    pub(super) fn insert_library_shape(&mut self, group: u8, k: u8) {
        let Some((name, geometry)) = draw_shapes::entry(group, k) else { return };
        self.with_slides(|v, _| {
            v.leave_text();
            let [x, y, w, h] = v.position.canvas;
            let (sw, sh) = v.sizes();
            let (cx, cy) = v.to_slide(x + w / 2., y + h / 2.);
            let (cx, cy) = (cx.clamp(0., sw), cy.clamp(0., sh));
            let (bw, bh) = (130., 100.);
            let id = v.editor.as_mut().ok_or("no se puede editar")?.insert_geometry(v.current, crate::lang::tr(name), geometry, [cx - bw / 2., cy - bh / 2., bw, bh])?;
            v.sel = vec![id];
            Ok(())
        });
    }
}

impl Shapes {
    /// A line has nothing inside: no other shape turns into one.
    fn found(&self, d: &Dialog) -> Vec<(u8, u8)> {
        let mut v = found(d.text(SEARCH));
        if !self.change.is_empty() {
            v.retain(|(g, k)| draw_shapes::entry(*g, *k).is_some_and(|e| e.1 != "line" && !e.1.contains("onnector")));
        }
        v
    }
}
impl Content for Shapes {
    fn title(&self) -> String {
        if self.change.is_empty() { "Formas" } else { "Cambiar la forma" }.into()
    }
    fn width(&self) -> f32 {
        580.
    }
    fn button(&self) -> Option<&'static str> {
        Some(if self.change.is_empty() { "Insertar" } else { "Cambiar" })
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let v = self.found(d);
        let chosen = if self.searched == d.text(SEARCH) { self.chosen.min(v.len().saturating_sub(1)) } else { 0 };
        let options = v.iter().filter_map(|(g, k)| Some(format!("{}\t{}", crate::lang::tr(draw_shapes::entry(*g, *k)?.0), crate::lang::tr(draw_shapes::LIBRARY[*g as usize].0)))).collect();
        let sample = v.get(chosen).and_then(|(g, k)| draw_shapes::entry(*g, *k)).map(|e| Control::Figure { prst: e.1, side: SAMPLE });
        let mut row = vec![Control::Column(350., vec![vec![Control::List { id: LIST, width: 340., rows: ROWS, options, selected: chosen }]])];
        row.extend(sample);
        vec![vec![Control::Label("Buscar".into()), Control::TextField { id: SEARCH, width: 260. }, Control::Muted(if v.len() == 1 { crate::lang::tr("1 forma").to_string() } else { trf!("{} formas", v.len()) })], row]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        if let Act::Choose(LIST, k) = a {
            (self.chosen, self.searched) = (k as usize, d.text(SEARCH).to_string());
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let v = self.found(d);
        let k = if self.searched == d.text(SEARCH) { self.chosen } else { 0 };
        let (g, k) = *v.get(k).ok_or("No hay ninguna forma con ese nombre")?;
        if !self.change.is_empty() {
            let prst = draw_shapes::entry(g, k).ok_or("No hay ninguna forma con ese nombre")?.1;
            let change = |v: &mut super::SlidesView, f: &mut render::Fonts| {
                v.editor.as_mut().ok_or("no se puede editar")?.change_outline(v.current, &self.change, prst)?;
                v.fit_again(&self.change, f)
            };
            return app.with_slides(change).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default());
        }
        app.start_placing(place_shape::Shape::Library(g, k));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::deck::{deck, DeckCmd};
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn every_shape_can_be_drawn_and_found() {
        for (g, k) in found("") {
            let (n, prst) = draw_shapes::entry(g, k).unwrap();
            assert!(render::geometry::preset(prst, &|_| None, 100., 80.).is_some(), "{n}");
        }
        assert!(found("").len() > 115, "{}", found("").len());
        assert!(found("zzz").is_empty());
        assert_eq!(plain("Árbol Ñu"), "arbol nu");
    }
    #[test]
    fn a_shape_is_looked_for_and_inserted() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.make(deck(DeckCmd::Shapes));
        b.paint();
        let name = crate::lang::tr("Corazón").to_string();
        b.app.dialog.as_mut().unwrap().set(SEARCH, &name);
        b.paint();
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        // Then it is drawn where it goes, or Enter puts it in the middle.
        b.key(Key::Enter, false);
        b.paint();
        let v = b.app.slides().unwrap();
        let id = v.sel[0];
        assert!(v.shape(id).is_some());
        b.app.make(Action::Undo);
        b.paint();
        assert!(b.app.slides().unwrap().shape(id).is_none());
    }
}
