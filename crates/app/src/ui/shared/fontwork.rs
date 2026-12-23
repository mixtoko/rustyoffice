//! Insert > Fontwork: the gallery of styles of bent text, in presentations, drawings, text
//! documents and sheets.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use render::fontwork::GALLERY;

const STYLE: u8 = 1;
const TEXT: u8 = 2;

/// Names of the styles of `GALLERY`, in its order.
const NAMES: [&str; GALLERY.len()] = [
    "Plano",
    "Arco",
    "Sonrisa",
    "Círculo",
    "Botón",
    "Arco relleno",
    "Onda",
    "Onda inversa",
    "Doble onda",
    "Inflado",
    "Desinflado",
    "Curva hacia arriba",
    "Lata",
    "Triángulo",
    "Galón",
    "Octógono",
    "Fuga a la derecha",
    "Inclinado hacia arriba",
    "Cascada",
    "Desinflado e inflado",
];

struct Gallery(usize);
impl Content for Gallery {
    fn title(&self) -> String {
        "Galería de Fontwork".into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Insertar")
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let names = NAMES.iter().map(|n| crate::lang::tr(n).to_string()).collect();
        vec![
            vec![Control::Label("Elige un estilo".into())],
            vec![Control::List { id: STYLE, width: 210., rows: 9, options: names, selected: self.0 }, Control::Fontwork(self.0 as u8, d.text(TEXT).chars().take(80).collect())],
            vec![Control::Label("Texto".into()), Control::TextField { id: TEXT, width: 440. }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(STYLE, i) = a {
            self.0 = (i as usize).min(GALLERY.len() - 1);
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        app.put_fontwork(self.0, d.text(TEXT))
    }
}

impl App {
    pub(super) fn ask_fontwork(&mut self) {
        self.open_dialog(Box::new(Gallery(0)), vec![(TEXT, crate::lang::tr("Fontwork").to_string())], TEXT);
    }
    /// The style drawn in a dialog, with its name, in a box of `c`.
    pub(in crate::ui) fn paint_fontwork_sample(&mut self, o: &mut Vec<Command>, k: u8, text: &str, c: Rect, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        let s = GALLERY[(k as usize).min(GALLERY.len() - 1)];
        let text = if text.trim().is_empty() { crate::lang::tr("Fontwork") } else { text };
        // Along a path the letters are outside of the box.
        let (w, h) = (c[2] - 32., c[3] - 32.);
        let (w, h) = if matches!(s.preset, "textArchUp" | "textArchDown") { (w * 0.8, h * 0.65) } else { size(s.preset, (w, h), h * 0.6) };
        o.extend(render::fontwork::sample(&mut self.fonts, &s, text, [c[0] + (c[2] - w) / 2., c[1] + (c[3] - h) / 2., w, h]));
    }
    /// Puts a new fontwork shape in the document in view.
    fn put_fontwork(&mut self, k: usize, text: &str) -> Result<(), String> {
        let s = GALLERY[k.min(GALLERY.len() - 1)];
        let text = if text.trim().is_empty() { crate::lang::tr("Fontwork").to_string() } else { text.to_string() };
        if self.slides().is_some() {
            let id = self.with_slides(|v, _| {
                let (w, h) = v.sizes();
                let i = v.current;
                v.leave_text();
                let (sw, sh) = size(s.preset, (w * 0.6, h * 0.3), h * 0.5);
                let id = v.editor.as_mut().ok_or("no se puede editar")?.insert_fontwork(i, &s, &text, [(w - sw) / 2., h * 0.45 - sh / 2., sw, sh])?;
                v.sel = vec![id];
                Ok(id)
            });
            return id.map(|_| ()).ok_or_else(String::new);
        }
        if self.sheet_view().is_some() {
            return self.sheet_fontwork(&s, &text);
        }
        self.word_fontwork(&s, &text)
    }
    /// In a sheet: over the cells, from the active one.
    fn sheet_fontwork(&mut self, s: &render::fontwork::Style, text: &str) -> Result<(), String> {
        use ::spreadsheet::shapes::{Shadow, Shape, Warp};
        let (Some((i, _, (f, c))), Some(h)) = (self.active(), self.sheet_view().and_then(|v| v.sheet())) else { return Err("Aquí no se puede insertar Fontwork".into()) };
        let (x, y) = (h.width.pos(c) + 8., h.height.pos(f) + 8.);
        let (w, high) = size(s.preset, (300., 120.), 180.);
        let warp = Warp {
            fill: Some(s.fill),
            outline: s.outline.map(|c| (c, 1.)),
            shadow: s.shadow.then_some(Shadow { color: 0, alpha: 0.4, offset: (3.77, 3.77) }),
            font: Some("Liberation Sans".into()),
            ..Warp::new(s.preset)
        };
        let shape = Shape { text: text.into(), fill: None, border: None, color: s.fill.0, bold: true, size: letter_size(s.preset, text, w, high), warp: Some(warp), ..Shape::new("rect") };
        let px = |v: f32| v as f64 / 0.75;
        // Along a path the letters are outside of the box: they would be cut in the first rows.
        let out = if matches!(s.preset, "textArchUp" | "textCircle" | "textButton") { px(shape.size) } else { 0. };
        let (x, y) = (x + if s.preset == "textArchUp" { 0. } else { out }, y + out);
        let n = self.dialog_edit(|e, v| e.insert_shape(&mut v.workbook, i, [x, y, px(w), px(high)], &shape))?;
        if let Some(v) = self.sheet_view() {
            v.reveal_object(n);
            v.selected = Some(n);
        }
        Ok(())
    }
    /// In a text document: a WordArt next to the cursor.
    fn word_fontwork(&mut self, s: &render::fontwork::Style, text: &str) -> Result<(), String> {
        let at = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.slides.is_none() => v.cursor_point(),
            _ => return Err("Aquí no se puede insertar Fontwork".into()),
        };
        let (x, y) = at.map_or((None, 0.), |p| (Some(p.0), p.1));
        let (width, height) = size(s.preset, (300., 120.), 180.);
        let f = document::edit::NewFontwork { preset: s.preset.into(), text: text.into(), fill: s.fill, outline: s.outline, shadow: s.shadow, size: letter_size(s.preset, text, width, height), width, height, x, y };
        self.edit_word(|e, sel| e.insert_fontwork(sel, &f));
        Ok(())
    }
}

/// How large a new one is: a circle has the same width as height.
fn size(preset: &str, wide: (f32, f32), side: f32) -> (f32, f32) {
    if matches!(preset, "textCircle" | "textButton") { (side, side) } else { wide }
}
/// Along a path the letters keep their size: as large as the path is long. Between two paths
/// they are stretched, and the size only matters for the gaps between lines.
fn letter_size(preset: &str, text: &str, w: f32, h: f32) -> f32 {
    let length = match preset {
        "textArchUp" | "textArchDown" | "textButton" => std::f32::consts::FRAC_PI_4 * (w + h),
        "textCircle" => std::f32::consts::FRAC_PI_2 * (w + h) * 0.8,
        _ => return 36.,
    };
    (length / (text.chars().count().max(1) as f32 * 0.62)).min(h * 0.5).clamp(8., 200.)
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn every_style_has_a_name() {
        assert_eq!(NAMES.len(), GALLERY.len());
    }
    #[test]
    fn goes_into_a_presentation() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.make(Action::Shared(Cmd::Fontwork));
        b.paint();
        assert!(b.app.dialog.is_some());
        b.app.dialog_action(Act::Choose(STYLE, 6));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        assert!(b.app.tabs[0].is_modified());
        let v = b.app.slides().unwrap();
        let id = v.sel[0];
        let fontwork = v.shapes().iter().find(|f| f.id == id).and_then(|f| f.fontwork.clone());
        assert_eq!(fontwork.map(|w| w.0), Some("textWave1".to_string()));
    }
    #[test]
    fn a_circle_is_round() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.make(Action::Shared(Cmd::Fontwork));
        b.paint();
        // The arrows choose the style from the text, that is typed as before.
        for _ in 0..3 {
            b.key(Key::Down, false);
            b.paint();
        }
        "Vuelta".chars().for_each(|c| { b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string())); });
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        let v = b.app.slides().unwrap();
        let f = v.shapes().iter().find(|f| f.id == v.sel[0]).cloned().unwrap();
        assert_eq!((f.fontwork.map(|w| w.0).as_deref(), f.bbox[2]), (Some("textCircle"), f.bbox[3]));
    }
    #[test]
    fn goes_into_a_sheet() {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.paint();
        b.app.make(Action::Shared(Cmd::Fontwork));
        b.paint();
        b.app.dialog_action(Act::Choose(STYLE, 1));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        assert!(b.app.tabs[0].is_modified());
        b.paint();
        assert_eq!(b.app.sheet_view().unwrap().selected, Some(0));
        let h = b.app.sheet_view().unwrap().sheet().unwrap();
        let ::spreadsheet::Content::Shape(s) = &h.objects[0].content else { panic!() };
        assert_eq!(s.warp.as_ref().map(|w| (w.preset.as_str(), w.fill)), Some(("textArchUp", Some(GALLERY[1].fill))));
    }
    #[test]
    fn goes_into_a_text_document() {
        let mut b = Bench::new();
        drop(b.app.make(Action::NewDocument));
        b.paint();
        b.app.make(Action::Shared(Cmd::Fontwork));
        b.paint();
        b.app.dialog_action(Act::Choose(STYLE, 1));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        assert!(b.app.tabs[0].is_modified());
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let d = v.document().unwrap();
        let mut warps = vec![];
        document::paragraphs(&d.sections[0].blocks, &mut |p| {
            for r in &p.chunks {
                if let document::RunContent::Object(o) = &r.content {
                    if let document::Drawing::Art(a) = &o.drawing {
                        warps.extend(a.warp.as_ref().map(|w| w.preset.clone()));
                    }
                }
            }
        });
        assert_eq!(warps, ["textArchUp"]);
    }
}
