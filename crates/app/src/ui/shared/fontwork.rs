//! Insert > Fontwork: the gallery of styles of bent text, in presentations, drawings and text
//! documents.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use render::fontwork::GALLERY;

const STYLE: u8 = 1;
const TEXT: u8 = 2;

/// Names of the styles of `GALLERY`, in its order.
const NAMES: [&str; GALLERY.len()] = [
    "Sencillo",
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
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let names = NAMES.iter().map(|n| crate::lang::tr(n).to_string()).collect();
        vec![
            vec![Control::Label("Elige un estilo".into())],
            vec![Control::List { id: STYLE, width: 210., rows: 9, options: names, selected: self.0 }, Control::Fontwork(self.0 as u8)],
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
    pub(in crate::ui) fn paint_fontwork_sample(&mut self, o: &mut Vec<Command>, k: u8, c: Rect, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        let s = GALLERY[(k as usize).min(GALLERY.len() - 1)];
        o.extend(render::fontwork::sample(&mut self.fonts, &s, "Fontwork", [c[0] + 16., c[1] + 16., c[2] - 32., c[3] - 32.]));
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
                let id = v.editor.as_mut().ok_or("no se puede editar")?.insert_fontwork(i, &s, &text, [w * 0.2, h * 0.3, w * 0.6, h * 0.3])?;
                v.sel = vec![id];
                Ok(id)
            });
            return id.map(|_| ()).ok_or_else(String::new);
        }
        self.word_fontwork(&s, &text)
    }
    fn word_fontwork(&mut self, _s: &render::fontwork::Style, _text: &str) -> Result<(), String> {
        Err("Aquí no se puede insertar Fontwork".into())
    }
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
}
