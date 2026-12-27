//! RustyImpress: slide properties (name, size, first number, what is seen of the master) and going
//! to a slide by its number or name.
use super::super::dialog::docked::narrow_rows;
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::measures::{self, show as cm};
use super::*;

const PT_CM: f32 = 72. / 2.54;
/// Sizes offered, in points, landscape.
const SIZES: [(&str, f32, f32); 6] = [("Pantalla 16:9", 960., 540.), ("Pantalla 4:3", 720., 540.), ("Pantalla 16:10", 720., 450.), ("A4", 297. * PT_CM / 10., 210. * PT_CM / 10.), ("A3", 420. * PT_CM / 10., 297. * PT_CM / 10.), ("Carta", 792., 612.)];

const NAME: u8 = 10;
const SIZE: u8 = 11;
const ORIENTATION: u8 = 12;
const WIDTH: u8 = 13;
const HEIGHT: u8 = 14;
const FIT: u8 = 15;
const FIRST: u8 = 16;
const MASTER_SHAPES: u8 = 17;

const SLIDE: u8 = 20;

fn error(app: &App) -> String {
    app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default()
}

type Sizes = Vec<(&'static str, f32, f32)>;
/// Those of the slides or, in a drawing, those of the paper, as in its page dialog.
fn sizes_of(drawing: bool) -> Sizes {
    match drawing {
        true => stroke::draw_page::SIZES.iter().map(|s| (s.0, s.2 * PT_CM / 10., s.1 * PT_CM / 10.)).collect(),
        false => SIZES.to_vec(),
    }
}
/// Which of those offered it is, or how many there are.
fn offered(sizes: &Sizes, drawing: bool, (w, h): (f32, f32)) -> usize {
    let (a, b) = (w.max(h), w.min(h));
    // The same screen comes in several sizes: PowerPoint also has a smaller 16:9.
    sizes.iter().position(|s| if !drawing && s.0.starts_with("Pantalla") { (a / b - s.1 / s.2).abs() < 0.005 } else { (s.1 - a).abs() < 2. && (s.2 - b).abs() < 2. }).unwrap_or(sizes.len())
}

impl App {
    /// The size the slides have, by its place among those offered, and the names of these.
    pub(in crate::ui) fn slide_sizes(&self) -> (usize, Vec<&'static str>) {
        let (drawing, now) = match self.view() {
            Some(View::Slides(v)) => (v.is_drawing(), Some(v.sizes())),
            _ => (false, None),
        };
        let sizes = sizes_of(drawing);
        (now.map_or(sizes.len(), |s| offered(&sizes, drawing, s)), sizes.iter().map(|s| s.0).collect())
    }
    /// One of those, with what the slides have fitted to it.
    pub(in crate::ui) fn put_slide_size(&mut self, k: usize) {
        self.open_slide_properties();
        for a in [Act::Choose(SIZE, k as u16), Act::Accept] {
            if self.dialog.is_some() {
                self.dialog_action(a);
            }
        }
    }
    pub(super) fn open_slide_properties(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        if v.in_master() {
            return self.notify("Esto se hace en las diapositivas: cierra antes la vista de patrón");
        }
        // The sorter and the outline have slides picked, not only one in view.
        let picked = v.picked();
        let i = v.current;
        let (w, h) = v.sizes();
        let drawing = v.is_drawing();
        let sizes = sizes_of(drawing);
        let Some(e) = v.editor.as_mut() else { return };
        let size = offered(&sizes, drawing, (w, h));
        let name = e.nombre_pagina(i).unwrap_or_default();
        let on = e.shows_master(i);
        let d = Properties { sizes, drawing, before: (w, h), size, landscape: w >= h, was: (size, w >= h), fit: true, master: (on, on), i, picked };
        let first = e.first_number().to_string();
        self.open_dialog(Box::new(d), vec![(NAME, name), (WIDTH, cm(w)), (HEIGHT, cm(h)), (FIRST, first)], NAME);
    }
    pub(super) fn open_go_to_slide(&mut self) {
        let Some(v) = self.slides() else { return };
        let n = if v.in_master() { 1 } else { v.current + 1 };
        self.open_dialog(Box::new(GoTo), vec![(SLIDE, n.to_string())], SLIDE);
    }
}

struct Properties {
    sizes: Sizes,
    drawing: bool,
    before: (f32, f32),
    /// Index in `sizes`, or its length for a custom size.
    size: usize,
    landscape: bool,
    /// The two before as the dialog opened.
    was: (usize, bool),
    fit: bool,
    /// Whether what the master has is seen, before and now.
    master: (bool, bool),
    i: usize,
    picked: Vec<usize>,
}
impl Properties {
    fn size(&self, d: &Dialog) -> Result<(f32, f32), String> {
        let Some(s) = self.sizes.get(self.size) else {
            let n = |id, was, what| measures::kept(d.text(id), was).ok_or_else(|| trf!("{}: escribe un número", crate::lang::tr(what)));
            return Ok((n(WIDTH, self.before.0, "Ancho")?, n(HEIGHT, self.before.1, "Alto")?));
        };
        Ok(if self.landscape { (s.1, s.2) } else { (s.2, s.1) })
    }
    fn new_size(&self, d: &Dialog) -> Result<Option<(f32, f32)>, String> {
        if self.size < self.sizes.len() && self.was == (self.size, self.landscape) {
            return Ok(None);
        }
        let s = self.size(d)?;
        // What the fields show is rounded.
        let same = (s.0 - self.before.0).abs() < 2. && (s.1 - self.before.1).abs() < 2.;
        Ok((!same).then_some(s))
    }
}
impl Content for Properties {
    fn title(&self) -> String {
        "Propiedades de la diapositiva".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    /// Those of a page of a drawing.
    fn brief(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let mut v = self.rows(d);
        v.truncate(4);
        v.remove(1);
        narrow_rows(v)
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let mut sizes: Vec<String> = self.sizes.iter().map(|s| s.0.to_string()).collect();
        sizes.push("Personalizado".into());
        let mut v = vec![vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: 300. }], vec![Control::Checkbox { id: MASTER_SHAPES, text: "Mostrar los objetos del patrón".into(), on: self.master.1 }], vec![Control::Label("Tamaño".into()), Control::Dropdown { id: SIZE, width: 180., options: sizes, selected: self.size }]];
        v.push(if self.size < self.sizes.len() {
            vec![Control::Label("Orientación".into()), Control::Dropdown { id: ORIENTATION, width: 180., options: vec!["Vertical".into(), "Horizontal".into()], selected: self.landscape as usize }]
        } else {
            vec![Control::Label(units::label("Ancho (cm)")), Control::TextField { id: WIDTH, width: 80. }, Control::Label(units::label("Alto (cm)")), Control::TextField { id: HEIGHT, width: 80. }]
        });
        if self.new_size(d).is_ok_and(|s| s.is_some()) {
            v.push(vec![Control::Checkbox { id: FIT, text: "Ajustar el contenido al tamaño nuevo".into(), on: self.fit }]);
        }
        v.push(vec![Control::Label("Número de la primera diapositiva".into()), Control::TextField { id: FIRST, width: 60. }]);
        v.push(vec![Control::Muted("El tamaño y la numeración son de toda la presentación.".into())]);
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(SIZE, k) => self.size = (k as usize).min(self.sizes.len()),
            Act::Choose(ORIENTATION, k) => self.landscape = k == 1,
            Act::Toggle(FIT) => self.fit = !self.fit,
            Act::Toggle(MASTER_SHAPES) => self.master.1 = !self.master.1,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let size = self.new_size(d)?;
        let first = d.text(FIRST).trim().parse::<i64>().map_err(|_| "el número va de 0 a 9999".to_string())?;
        let name = d.text(NAME).to_string();
        let (i, fit, drawing, (before, master)) = (self.i, self.fit, self.drawing, self.master);
        let picked = std::mem::take(&mut self.picked);
        let r = app.with_slides(|v, _| {
            v.leave_text();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.all_or_nothing(|e| {
                e.poner_nombre_pagina(i, &name)?;
                if before != master {
                    picked.iter().try_for_each(|k| e.show_master(*k, master))?;
                }
                e.set_first_number(first)?;
                match size {
                    // Each page of a drawing has its size, and what it has stays where it is.
                    Some((w, h)) if drawing && e.num() > 1 => e.set_page_size(&[i], w, h),
                    Some((w, h)) => e.set_slide_size(w, h, fit && !drawing),
                    None => Ok(()),
                }
            })
        });
        if r.is_none() {
            return Err(error(app));
        }
        if size.is_some() {
            app.make(Action::Zoom(0));
        }
        Ok(())
    }
}

struct GoTo;
impl Content for GoTo {
    fn title(&self) -> String {
        "Ir a la diapositiva".into()
    }
    fn width(&self) -> f32 {
        380.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Número o nombre".into()), Control::TextField { id: SLIDE, width: 180. }]]
    }
    fn button(&self) -> Option<&'static str> {
        Some("Ir")
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let s = d.text(SLIDE).trim().to_string();
        // The numbers are those of the slides, not of the masters.
        if app.slides().is_some_and(|v| v.in_master()) {
            app.impress_op(Op::Mode(0));
        }
        let v = app.slides().ok_or("no se puede editar")?;
        let n = v.num();
        let k = match s.parse::<usize>() {
            Ok(k) => (1..=n).contains(&k).then(|| k - 1),
            Err(_) => {
                let s = s.to_lowercase();
                let mut has = |k: usize, title: bool| {
                    let name = if title { v.title(k) } else { v.editor.as_mut().and_then(|e| e.nombre_pagina(k)).unwrap_or_default() };
                    name.to_lowercase().contains(&s)
                };
                // First by the name given to them, then by what is written on them.
                [false, true].into_iter().filter(|_| !s.is_empty()).find_map(|t| (0..n).find(|k| has(*k, t)))
            }
        };
        let k = k.ok_or("no existe esa diapositiva")?;
        v.leave_text();
        v.go_to(k)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "slide_page_tests.rs"]
mod tests;
