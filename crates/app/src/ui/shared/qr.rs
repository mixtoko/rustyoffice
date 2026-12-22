//! QR codes, made here and put in the document as a picture.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use qrcodegen::{QrCode, QrCodeEcc, QrSegment};

const TEXT: u8 = 1;
const LEVEL: u8 = 2;
/// Pixels of each square: enough to print it large.
const SCALE: usize = 8;
/// White squares around it, which the readers need.
const BORDER: usize = 4;

/// The picture, in PNG.
fn picture(text: &str, level: usize) -> Result<Vec<u8>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Escribe el texto o la dirección del código".into());
    }
    let level = [QrCodeEcc::Low, QrCodeEcc::Medium, QrCodeEcc::Quartile, QrCodeEcc::High][level % 4];
    let mut segments = QrSegment::make_segments(text);
    if !text.is_ascii() {
        // Says that it is UTF-8: without it, some readers guess wrong.
        segments.insert(0, QrSegment::make_eci(26));
    }
    let q = QrCode::encode_segments(&segments, level).map_err(|_| "Es demasiado largo para un código QR")?;
    let n = q.size() as usize + 2 * BORDER;
    let side = (n * SCALE) as u32;
    let dark = |x: u32| x as i32 / SCALE as i32 - BORDER as i32;
    let i = image::GrayImage::from_fn(side, side, |x, y| image::Luma([if q.get_module(dark(x), dark(y)) { 0 } else { 255 }]));
    let mut v = vec![];
    i.write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(v)
}

struct Ask(usize);
impl Content for Ask {
    fn title(&self) -> String {
        "Código QR".into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Insertar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Label("Texto o dirección web".into())],
            vec![Control::Lines { id: TEXT, width: 406., rows: 4 }],
            vec![Control::Label("Resistencia a manchas y dobleces".into()), Control::Dropdown { id: LEVEL, width: 150., options: ["Baja (7 %)", "Media (15 %)", "Alta (25 %)", "Máxima (30 %)"].map(String::from).to_vec(), selected: self.0 }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(LEVEL, i) = a {
            self.0 = i as usize % 4;
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        app.shared.qr = Some(picture(d.text(TEXT), self.0)?);
        Ok(())
    }
}

impl App {
    pub(super) fn ask_qr(&mut self) {
        self.open_dialog(Box::new(Ask(1)), vec![(TEXT, String::new())], TEXT);
    }
    /// Once the dialog has closed, as any other picture that is pasted.
    pub(in crate::ui) fn put_qr(&mut self) {
        if let Some(b) = self.shared.qr.take() {
            if self.query.is_some() {
                self.close_search();
            }
            self.focus = None;
            self.paste_image(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn draws_it() {
        let i = image::load_from_memory(&picture("https://example.org", 1).unwrap()).unwrap().to_luma8();
        // Version 2 (25 squares) with its margin, and the corner that readers look for.
        assert_eq!(i.dimensions(), (33 * 8, 33 * 8));
        let at = |x: u32, y: u32| i.get_pixel(x * 8 + 4, y * 8 + 4).0[0];
        assert_eq!((at(3, 3), at(4, 4), at(5, 5), at(6, 6), at(10, 4), at(11, 4)), (255, 0, 255, 0, 0, 255));
        assert!(picture("  ", 1).is_err() && picture(&"x".repeat(5000), 0).is_err());
    }
    #[test]
    fn goes_into_the_document() {
        for kind in 0..3 {
            let mut b = Bench::new();
            match kind {
                0 => drop(b.app.make(Action::NewDocument)),
                1 => drop(b.app.make(Action::New)),
                _ => b.app.new_presentation(),
            }
            b.paint();
            b.app.make(Action::Shared(Cmd::Qr));
            b.paint();
            for c in "hola".chars() {
                b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
            }
            b.key(Key::Enter, true);
            assert!(b.app.dialog.is_none(), "{kind}: {:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
            assert!(b.app.tabs[0].is_modified(), "{kind}: {:?}", b.app.tabs[0].note);
        }
    }
}
