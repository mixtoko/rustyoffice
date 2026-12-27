//! Zoom of a slide (Insert > Slide Zoom…): pictures of other slides that lead to them in the show, and
//! their pictures made again.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::deck::{parse_range, write_range};
use super::previews::{picture, Grid, Previews};
use super::*;
use presentation::edit::Editor;
use std::rc::Rc;

const RANGE: u8 = 1;
const LIST: u8 = 2;
const BACK: u8 = 3;
/// Most of them put at once, and different slides whose picture is made again.
const MOST: usize = 60;
const MOST_AGAIN: usize = 500;
/// How wide their pictures are, in pixels.
const WIDE: u32 = 960;

struct ZoomDialog {
    from: Rc<Previews>,
    titles: Vec<String>,
    /// The slide they go in.
    at: usize,
    last: usize,
    back: bool,
}

/// The picture of a slide, for a zoom. The zooms in it are the pictures they have: nothing goes round.
fn seen(e: &mut Editor, i: usize, f: &mut Fonts, painter: &mut Painter) -> Option<Vec<u8>> {
    let (w, h) = e.size_of(i);
    let high = (WIDE as f32 * h / w.max(1.)).round().clamp(1., WIDE as f32 * 4.) as u32;
    picture(e, i, (WIDE, high), f, painter)
}

impl App {
    pub(super) fn open_zoom_dialog(&mut self) {
        let sender = self.sender.clone();
        let Some(v) = self.slides() else { return };
        if v.in_master() || v.num() < 2 {
            return self.notify("Hace falta otra diapositiva a la que ir");
        }
        v.leave_text();
        let at = v.current;
        let copy = v.editor.as_mut().ok_or_else(|| "no se puede editar".to_string()).and_then(|e| Editor::new(e.bytes()?));
        let mut from = match copy {
            Ok(e) => e,
            Err(e) => return self.notify(e),
        };
        let titles = (0..from.num()).map(|i| from.title(i)).collect();
        let from = Rc::new(Previews::new(from, sender));
        self.open_dialog(Box::new(ZoomDialog { from, titles, at, last: 0, back: true }), vec![(RANGE, String::new())], RANGE);
    }
    /// The pictures of all the zooms as their slides are now.
    pub(super) fn renew_zooms(&mut self) {
        let n = self.with_slides(|v, f| {
            v.leave_text();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let mut painter = Painter::default();
            // One for each slide, however many zooms lead to it.
            let mut made: std::collections::HashMap<usize, Option<Vec<u8>>> = Default::default();
            e.group(|e| {
                let mut n = 0;
                for i in 0..e.num() {
                    n += e.renew_zooms(i, &mut |e, k| {
                        if made.len() >= MOST_AGAIN && !made.contains_key(&k) {
                            return None;
                        }
                        made.entry(k).or_insert_with(|| seen(e, k, f, &mut painter)).clone()
                    })?;
                }
                Ok(n)
            })
        });
        match n {
            Some(0) => self.notify("No hay ningún zoom que actualizar"),
            Some(n) => self.notify(trf!("Zooms actualizados: {}", n)),
            None => {}
        }
    }
}
impl Content for ZoomDialog {
    fn title(&self) -> String {
        "Zoom de diapositiva".into()
    }
    fn width(&self) -> f32 {
        652.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Insertar")
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let n = self.titles.len();
        let picked = parse_range(d.text(RANGE), n).unwrap_or_default();
        let names = self.titles.iter().enumerate().map(|(k, t)| format!("{}. {}", k + 1, if t.is_empty() { crate::lang::tr("Sin título") } else { t })).collect();
        let marked = (0..n).map(|k| picked.contains(&k)).collect();
        vec![
            vec![Control::Slides(Grid { id: LIST, size: (620., 340.), names, selected: self.last, marked, previews: self.from.clone() })],
            vec![Control::Label("Diapositivas".into()), Control::TextField { id: RANGE, width: 220. }, Control::Muted(trf!("{} de {}", picked.len(), n))],
            vec![Control::Checkbox { id: BACK, text: "Volver aquí después de cada una".into(), on: self.back }],
        ]
    }
    fn mark(&self, id: u8) -> Option<Act> {
        (id == LIST).then_some(Act::Choose(LIST, self.last as u16))
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            // The arrows only go along them: the space key marks.
            Act::Choose(LIST, k) if d.by_key => self.last = k as usize,
            Act::Choose(LIST, k) => {
                self.last = k as usize;
                let mut v = parse_range(d.text(RANGE), self.titles.len()).unwrap_or_default();
                if v.contains(&self.last) {
                    v.retain(|x| *x != self.last);
                } else {
                    v.push(self.last);
                }
                d.set(RANGE, &write_range(&v));
            }
            Act::Toggle(BACK) => self.back = !self.back,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let v = parse_range(d.text(RANGE), self.titles.len()).ok_or_else(|| trf!("Escribe números del 1 al {}, como «1-3, 5»", self.titles.len()))?;
        if v.is_empty() {
            return Err("Elige alguna diapositiva".into());
        }
        if v.contains(&self.at) {
            return Err("Elige otra: el zoom va en esta diapositiva".into());
        }
        if v.len() > MOST {
            return Err(trf!("Son demasiadas: como mucho, {}", MOST));
        }
        let (at, back) = (self.at, self.back);
        app.with_slides(|s, f| {
            let e = s.editor.as_mut().ok_or("no se puede editar")?;
            let mut painter = Painter::default();
            let all = v.iter().map(|k| Ok((*k, seen(e, *k, f, &mut painter).ok_or("no se ha podido hacer")?))).collect::<Result<Vec<_>, String>>()?;
            s.sel = e.insert_zooms(at, &all, back)?;
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
#[path = "zoom_dialog_tests.rs"]
mod tests;
