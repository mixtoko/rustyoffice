//! Design > Slide Designs: a built-in design, one of the templates of the user or that of any
//! presentation, for all the slides or the chosen ones; and Design > Colours and Fonts: the
//! twelve colours and the two letters of the theme, from a set or by hand.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::picker;
use super::*;
use crate::templates::{self, Own};
use presentation::designs::{designed, Design, Figure, Sheet, DESIGNS};
use presentation::edit::THEMES;

const LIST: u8 = 1;
const FROM_FILE: u8 = 2;
const PICKED: u8 = 3;
const SET: u8 = 1;
const HEADING: u8 = 2;
const BODY: u8 = 3;
/// The first of the twelve colours.
const COLORS: u8 = 10;
const NAMES: [&str; 12] = ["Oscuro 1", "Claro 1", "Oscuro 2", "Claro 2", "Énfasis 1", "Énfasis 2", "Énfasis 3", "Énfasis 4", "Énfasis 5", "Énfasis 6", "Hipervínculo", "Hipervínculo visitado"];
/// Size of the sample of a design: its cover over one of its slides.
pub(in crate::ui) const SAMPLE: (f32, f32) = (240., 278.);

struct Designs {
    own: Vec<Own>,
    chosen: usize,
    /// Slides picked in the panel, when there are several.
    picked: Vec<usize>,
    only: bool,
}
struct Colors {
    set: usize,
    colors: [u32; 12],
    was: ([u32; 12], String, String),
    of: Of,
}
/// Whose they are.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    Slides,
    Text,
    Sheet,
}

/// The name of a built-in design.
pub(in crate::ui) fn design_name(k: usize) -> &'static str {
    DESIGNS.get(k).map_or("", |d| crate::lang::tr(d.name))
}

/// A slide of a design, with stand-ins for the text, in the box `c`.
pub(in crate::ui) fn sketch(o: &mut Vec<Command>, d: &Design, s: &Sheet, [x, y, w, h]: Rect, f: &mut Fonts, font: &str) {
    let at = |[a, b, c, e]: [i32; 4]| [x + a as f32 * w / 1000., y + b as f32 * h / 1000., c as f32 * w / 1000., e as f32 * h / 1000.];
    let back = d.color(s.back);
    o.push(Command::Clip { x, y, w, h });
    o.push(Command::Rect { x, y, w, h, color: back });
    for p in s.pieces {
        let [px, py, pw, ph] = at(p.1);
        let color = ooxml::theme::mix(back, d.color(p.2), p.3 as f64 / 100.);
        o.push(match p.0 {
            Figure::Rect => Command::Rect { x: px, y: py, w: pw, h: ph, color },
            Figure::Triangle => Command::Polygon { points: vec![(px, py), (px + pw, py + ph), (px, py + ph)], color },
            Figure::Ellipse => Command::Polygon {
                points: (0..40).map(|k| (k as f32 * std::f32::consts::TAU / 40.).sin_cos()).map(|(b, a)| (px + pw / 2. * (1. + a), py + ph / 2. * (1. + b))).collect(),
                color,
            },
        });
    }
    let cover = std::ptr::eq(s, &d.cover);
    let (t, b) = (at(s.title_box), at(s.text_box));
    let face = f.find(if d.heading.is_empty() { font } else { d.heading }, d.bold, false);
    let shape = f.shape_text(&face, crate::lang::tr("Título"));
    let size = w * if cover { 0.09 } else { 0.065 };
    let tx = if s.centered { t[0] + (t[2] - shape.width * size) / 2. } else { t[0] + w * 0.008 };
    // On the cover the title sits at the bottom of its box; in a slide, in the middle.
    let ty = if cover { t[1] + t[3] - size * 0.35 } else { t[1] + t[3] / 2. + size * 0.33 };
    o.push(Command::Text { x: tx, y: ty, size, color: d.color(s.title), shape, rotation: 0. });
    let ink = ooxml::theme::mix(back, d.color(s.text), 0.55);
    for (k, part) in if cover { &[0.4][..] } else { &[0.62, 0.5, 0.56][..] }.iter().enumerate() {
        let lw = b[2] * part;
        let lx = if s.centered { b[0] + (b[2] - lw) / 2. } else { b[0] + w * if cover { 0.008 } else { 0.04 } };
        let ly = b[1] + h * (0.05 + 0.1 * k as f32);
        if !cover {
            o.push(Command::Rect { x: b[0] + w * 0.01, y: ly, w: w * 0.014, h: w * 0.014, color: d.color(presentation::designs::Slot::Accent1) });
        }
        o.push(Command::Rect { x: lx, y: ly, w: lw, h: (h * 0.022).max(1.5), color: ink });
    }
    o.push(Command::EndClip);
}

impl App {
    /// The sample of a design in its dialog; past the last one, an empty sheet.
    pub(in crate::ui) fn paint_design(&mut self, o: &mut Vec<Command>, k: usize, [x, y, w, h]: Rect, t: &Theme) {
        let each = (h - 8.) / 2.;
        for (i, top) in [y, y + each + 8.].into_iter().enumerate() {
            let c = [x, top, w, each];
            match DESIGNS.get(k) {
                Some(d) => sketch(o, d, if i == 0 { &d.cover } else { &d.slide }, c, &mut self.fonts, crate::settings::DEFAULT_FONT),
                None => o.push(Command::Rect { x, y: top, w, h: each, color: 0xFFFFFF }),
            }
            o.extend(render::frame(x, top, w, each, 1., t.line));
        }
    }
    pub(super) fn open_designs(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let picked = if v.in_master() { vec![] } else { v.picked() };
        let picked = if picked.len() > 1 { picked } else { vec![] };
        let own = templates::user_templates().into_iter().filter(|t| t.kind == templates::Kind::Impress).collect();
        self.open_dialog(Box::new(Designs { own, chosen: 0, only: !picked.is_empty(), picked }), vec![], LIST);
    }
    /// A built-in design at once: for the slides picked, if they are several, or for all.
    pub(in crate::ui) fn use_design(&mut self, k: usize) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let picked = if v.in_master() { vec![] } else { v.picked() };
        let from = Editor::from_package(designed(k, &crate::settings::current().font()));
        if let Err(e) = self.put_design(from, (picked.len() > 1).then_some(&picked[..])) {
            self.notify(trf!("No se ha aplicado el diseño: {}", e));
        }
    }
    /// A slide of a design in the ribbon.
    pub(in crate::ui) fn paint_design_slide(&mut self, o: &mut Vec<Command>, k: usize, c: Rect) {
        if let Some(d) = DESIGNS.get(k) {
            sketch(o, d, &d.slide, c, &mut self.fonts, crate::settings::DEFAULT_FONT);
        }
    }
    /// The design of a presentation, for these slides or for all.
    fn put_design(&mut self, from: Result<Editor, String>, only: Option<&[usize]>) -> Result<(), String> {
        let mut from = from?;
        let done = self.with_slides(|v, _| {
            v.exit_master();
            v.leave_text();
            v.sel.clear();
            v.editor.as_mut().ok_or("no se puede editar")?.apply_design(&mut from, only)
        });
        done.ok_or_else(|| self.tabs.get(self.current).and_then(|p| p.note.clone()).unwrap_or_default())?;
        self.say_what_was_left();
        Ok(())
    }
    /// The file asked for from the dialog.
    pub(super) fn design_from(&mut self, path: &Path) {
        let only = self.slides().and_then(|v| v.extra.design_only.take());
        if let Err(e) = self.put_design(read(path), only.as_deref()) {
            self.notify(trf!("No se ha aplicado el diseño: {}", e));
        }
    }
    pub(super) fn open_colors(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let now = self.slides().and_then(|v| {
            let i = v.current;
            v.editor.as_mut()?.colors_and_fonts(i)
        });
        let Some(now) = now else { return self.notify("la presentación no tiene tema") };
        self.ask_colors(now, Of::Slides);
    }
    pub(in crate::ui) fn open_word_colors(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let now = self.vw_layout().and_then(|v| v.with_editor_mut(|e| e.colors_and_fonts()));
        if let Some(now) = now {
            self.ask_colors(now, Of::Text);
        }
    }
    /// Those of the workbook.
    pub(in crate::ui) fn open_sheet_colors(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let (View::Sheet(v), Some(e)) = (&p.view, &mut p.editor) else { return };
        let now = e.colors_and_fonts(&v.workbook);
        self.ask_colors(now, Of::Sheet);
    }
    fn ask_colors(&mut self, now: ([u32; 12], String, String), of: Of) {
        let set = THEMES.iter().position(|t| t.1 == now.0 && t.2 == now.1 && t.3 == now.2).map_or(0, |k| k + 1);
        let fields = vec![(HEADING, now.1.clone()), (BODY, now.2.clone())];
        self.open_dialog(Box::new(Colors { set, colors: now.0, was: now, of }), fields, SET);
    }
}
fn read(path: &Path) -> Result<Editor, String> {
    let r = catch_unwind(AssertUnwindSafe(|| crate::formats::read(path).and_then(|x| Editor::new(x.0)))).unwrap_or_else(|_| Err("no se ha podido leer".into()));
    r.map_err(|e| e.strip_prefix(crate::formats::FOREIGN).unwrap_or(&e).to_string())
}

impl Content for Designs {
    fn title(&self) -> String {
        "Diseños de diapositiva".into()
    }
    fn width(&self) -> f32 {
        490.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Aplicar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = DESIGNS.iter().map(|d| crate::lang::tr(d.name).to_string()).chain(self.own.iter().map(|t| crate::lang::own(&t.name))).collect();
        let mut v = vec![vec![Control::List { id: LIST, width: 210., rows: 12, options, selected: self.chosen }, Control::Design(self.chosen.min(DESIGNS.len()) as u8)]];
        if !self.picked.is_empty() {
            v.push(vec![Control::Checkbox { id: PICKED, text: trf!("Solo en las {} diapositivas elegidas", self.picked.len()), on: self.only }]);
        }
        v.push(vec![Control::Button { id: FROM_FILE, text: "De otra presentación…".into() }]);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, k) => self.chosen = (k as usize).min(DESIGNS.len() + self.own.len() - 1),
            Act::Toggle(PICKED) => self.only = !self.only,
            Act::Button(FROM_FILE) => {
                d.close = true;
                let only = self.only.then(|| self.picked.clone());
                if let Some(v) = app.slides() {
                    v.extra.design_file = Some(only);
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let from = match self.chosen.checked_sub(DESIGNS.len()) {
            None => Editor::from_package(designed(self.chosen, &crate::settings::current().font())),
            Some(k) => read(&self.own.get(k).ok_or("no existe ese diseño")?.path),
        };
        app.put_design(from, self.only.then_some(&self.picked[..]))
    }
}
impl Content for Colors {
    fn follows_theme(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        "Colores y fuentes".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str, w: f32| Control::Column(w, vec![vec![Control::Label(s.into())]]);
        let options = std::iter::once("Personalizado").chain(THEMES.iter().map(|t| t.0)).map(|s| crate::lang::tr(s).to_string()).collect();
        let mut v = vec![vec![tag("Conjunto", 150.), Control::Dropdown { id: SET, width: 220., options, selected: self.set }]];
        for k in 0..6 {
            let one = |k: usize| [tag(NAMES[k], 150.), Control::Color { id: COLORS + k as u8, color: Some(self.colors[k]) }];
            v.push(one(k).into_iter().chain(one(k + 6)).collect());
        }
        v.push(vec![tag("Fuente de los títulos", 150.), Control::Combo { id: HEADING, width: 240., kind: picker::Kind::Font }]);
        v.push(vec![tag("Fuente del texto", 150.), Control::Combo { id: BODY, width: 240., kind: picker::Kind::Font }]);
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(SET, k) => {
                self.set = k as usize % (THEMES.len() + 1);
                let (colors, heading, body) = match self.set.checked_sub(1) {
                    Some(k) => (THEMES[k].1, THEMES[k].2.to_string(), THEMES[k].3.to_string()),
                    None => self.was.clone(),
                };
                self.colors = colors;
                d.set(HEADING, &heading);
                d.set(BODY, &body);
            }
            Act::Color(id, Some(c)) if (COLORS..COLORS + 12).contains(&id) => {
                self.colors[(id - COLORS) as usize] = c;
                self.set = 0;
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let font = |id: u8| -> Result<String, String> {
            let s: String = d.text(id).trim().chars().filter(|c| !c.is_control()).take(100).collect();
            if s.is_empty() { Err("Escribe el nombre de una fuente".into()) } else { Ok(s) }
        };
        let (heading, body) = (font(HEADING)?, font(BODY)?);
        if (self.colors, &heading, &body) == (self.was.0, &self.was.1, &self.was.2) {
            return Ok(());
        }
        let name = self.set.checked_sub(1).map_or("Personalizado", |k| THEMES[k].0);
        let colors = self.colors;
        match self.of {
            Of::Slides => {}
            Of::Text => {
                app.edit_word(|e, s| e.set_colors_and_fonts(s, name, colors, &heading, &body));
                return Ok(());
            }
            Of::Sheet => {
                app.edit(|e, v| e.set_colors_and_fonts(&mut v.workbook, name, colors, &heading, &body));
                return Ok(());
            }
        }
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_colors_and_fonts(name, colors, &heading, &body)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
#[path = "designs_tests.rs"]
mod tests;
