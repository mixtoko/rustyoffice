//! «Reemplazar fuente…»: a font of the presentation, or of the drawing, changed for another one in all of it.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::picker;

const FROM: u8 = 1;
const TO: u8 = 2;

struct SwapFont {
    used: Vec<String>,
    from: usize,
}

impl App {
    pub(super) fn open_swap_font(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        // The one where the cursor is, or the one of the text of the theme.
        let here = self.slides().map(|v| v.appearance().font.to_string());
        let found = self.slides().and_then(|v| {
            let i = v.current;
            let e = v.editor.as_mut()?;
            let body = e.colors_and_fonts(i).map(|c| c.2);
            Some((e.typefaces(), body))
        });
        let Some((used, body)) = found.filter(|f| !f.0.is_empty()) else { return self.notify("No hay ninguna fuente que cambiar") };
        let at = |n: &Option<String>| n.as_ref().and_then(|n| used.iter().position(|u| u.eq_ignore_ascii_case(n)));
        let from = at(&here).or_else(|| at(&body)).unwrap_or(0);
        let fields = vec![(TO, used[from].clone())];
        self.open_dialog(Box::new(SwapFont { used, from }), fields, TO);
    }
}
impl Content for SwapFont {
    fn title(&self) -> String {
        "Reemplazar fuente".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Reemplazar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(130., vec![vec![Control::Label(s.into())]]);
        vec![
            vec![tag("Fuente"), Control::Dropdown { id: FROM, width: 240., options: self.used.clone(), selected: self.from }],
            vec![tag("Reemplazar por"), Control::Combo { id: TO, width: 240., kind: picker::Kind::Font }],
            vec![Control::Muted("Cambia en todas las páginas, y también en sus patrones y en el tema.".into())],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(FROM, k) = a {
            self.from = (k as usize).min(self.used.len() - 1);
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let to: String = d.text(TO).trim().chars().filter(|c| !c.is_control()).take(100).collect();
        let from = &self.used[self.from];
        if to == *from {
            return Err("Elige una fuente distinta".into());
        }
        let done = app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.replace_typeface(from, &to));
        let n = done.ok_or_else(|| app.tabs.get_mut(app.current).and_then(|p| p.note.take()).unwrap_or_default())?;
        app.notify(trf!("Sitios cambiados: {}", n));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn a_font_for_another() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b.app.make(at_hand::at_hand(at_hand::AtHand::SwapFont));
        let d = b.app.dialog.as_mut().unwrap();
        let was = d.text(TO).to_string();
        d.set(TO, "Verdana");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        assert_eq!(e.colors_and_fonts(0).unwrap().2, "Verdana");
        assert!(!e.typefaces().contains(&was));
    }
}
