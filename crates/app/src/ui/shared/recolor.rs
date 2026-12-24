//! «Reemplazar colores…»: up to four colours of a picture of a slide or a drawing turned into others, seen as
//! they are chosen.
use super::image_map::{Board, BOARD};
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use ::image::RgbaImage;
use render::recolor::{self, Change, MOST};
use std::cell::RefCell;
use std::rc::Rc;

/// What each row has, by its place: the colour, how much it may differ, the one it turns into and the button that empties it.
const FROM: u8 = 10;
const TOLERANCE: u8 = 20;
const TO: u8 = 30;
const EMPTY: u8 = 40;
const USUAL: &str = "10";
/// Pixels of a side of what is seen in the dialog.
const SEEN: u32 = 1_040;

struct Recolor {
    slide: usize,
    id: u32,
    data: Vec<u8>,
    /// The picture as it was, with the pixels that are seen.
    small: RgbaImage,
    rows: [(Option<u32>, Option<u32>); MOST],
    board: Rc<RefCell<Board>>,
    shown: Vec<Change>,
}

impl App {
    pub(in crate::ui) fn recolor_choice() -> bar::Choice {
        op("Reemplazar colores…", "", Action::Shared(Cmd::Recolor))
    }
    pub(super) fn open_recolor(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let picture = |v: &mut crate::ui::impress::SlidesView| {
            let ([id], i) = (&v.sel[..], v.current) else { return None };
            let id = *id;
            let f = v.shape(id)?;
            let (size, clip) = ((f.bbox[2], f.bbox[3]), f.look.crop?);
            Some((i, id, v.editor.as_mut()?.image_data(i, id)?.0, clip, size))
        };
        let found = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Slides(v)) => picture(v),
            _ => None,
        };
        let Some((slide, id, data, clip, size)) = found else { return self.notify("Elige antes una imagen") };
        let Some(im) = render::image_read::decode(&data) else { return self.notify("Solo se cambian los colores de las imágenes de puntos, como las PNG o las JPEG") };
        let k = (SEEN as f32 / im.width().max(im.height()).max(1) as f32).min(1.);
        let [w, h] = [im.width(), im.height()].map(|n| ((n as f32 * k) as u32).max(1));
        let small = if k < 1. { render::image_write::resized(im, w, h) } else { im }.into_rgba8();
        let board = Rc::new(RefCell::new(Board::to_pick(data.clone(), clip, size)));
        self.shared.board = Some(board.clone());
        let fields = (0..MOST as u8).map(|k| (TOLERANCE + k, USUAL.to_string())).collect();
        self.open_dialog(Box::new(Recolor { slide, id, data, small, rows: [(None, Some(0xFFFFFF)); MOST], board, shown: vec![] }), fields, TOLERANCE);
    }
}

impl Recolor {
    fn changes(&self, d: &Dialog) -> Result<Vec<Change>, String> {
        let rows = self.rows.iter().zip(TOLERANCE..).filter_map(|((from, to), id)| from.map(|f| (f, *to, id)));
        rows.map(|(from, to, id)| {
            let t = d.text(id).trim().trim_end_matches('%').trim().parse::<u8>().ok().filter(|t| *t <= 100);
            Ok(Change { from, tolerance: t.ok_or("La tolerancia va de 0 a 100")?, to })
        })
        .collect()
    }
    /// The picture of the dialog as it will be.
    fn show(&mut self, d: &Dialog) {
        let Ok(c) = self.changes(d) else { return };
        if c == self.shown {
            return;
        }
        let mut im = self.small.clone();
        recolor::apply(&mut im, &c);
        if let Some(b) = render::image_write::fast_png(&im, im.width(), im.height()) {
            self.board.borrow_mut().data = Arc::new(b);
            self.shown = c;
        }
    }
    /// The colour of a place of the picture, as it was.
    fn color_at(&self, [x, y]: [f32; 2]) -> Option<u32> {
        let at = |v: f32, n: u32| ((v.clamp(0., 1.) * n as f32) as u32).min(n - 1);
        let p = self.small.get_pixel(at(x, self.small.width()), at(y, self.small.height())).0;
        (p[3] > 0).then(|| u32::from_be_bytes([0, p[0], p[1], p[2]]))
    }
}
impl Content for Recolor {
    fn title(&self) -> String {
        "Reemplazar colores".into()
    }
    fn width(&self) -> f32 {
        552.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Reemplazar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Board(self.board.clone())], vec![Control::Muted("Pulsa en la imagen el color que quieres cambiar. Sin color nuevo, queda transparente.".into())]];
        let used = self.rows.iter().rposition(|r| r.0.is_some()).map_or(0, |k| k + 1);
        for (k, (from, to)) in self.rows.iter().enumerate().take(used + 1) {
            let id = k as u8;
            let mut row = vec![Control::Label(trf!("Color {}", k + 1)), Control::Color { id: FROM + id, color: *from }];
            if from.is_some() {
                row.extend([Control::Label("Tolerancia (%)".into()), Control::TextField { id: TOLERANCE + id, width: 44. }, Control::Label("Nuevo".into()), Control::Color { id: TO + id, color: *to }, Control::Button { id: EMPTY + id, text: "Quitar".into() }]);
            }
            v.push(row);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Color(id, c) if (FROM..FROM + MOST as u8).contains(&id) => self.rows[(id - FROM) as usize].0 = c,
            Act::Color(id, c) if (TO..TO + MOST as u8).contains(&id) => self.rows[(id - TO) as usize].1 = c,
            Act::Button(id) if (EMPTY..EMPTY + MOST as u8).contains(&id) => self.rows[(id - EMPTY) as usize].0 = None,
            Act::Button(BOARD) => {
                let at = self.board.borrow_mut().picked.take();
                if let Some(at) = at {
                    match self.color_at(at) {
                        // The last one gives way when there is no room for more.
                        Some(c) if self.rows.iter().all(|r| r.0 != Some(c)) => {
                            let k = self.rows.iter().position(|r| r.0.is_none()).unwrap_or(MOST - 1);
                            self.rows[k].0 = Some(c);
                        }
                        Some(_) => {}
                        None => app.notify("Ahí la imagen es transparente"),
                    }
                }
            }
            _ => {}
        }
        self.show(d);
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        app.shared.board = None;
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let c = self.changes(d)?;
        if c.is_empty() {
            return Err("Elige antes algún color de la imagen".into());
        }
        let (b, ext) = recolor::replace(&self.data, &c)?.ok_or("La imagen no tiene esos colores")?;
        let (i, id) = (self.slide, self.id);
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.recolor_image(i, id, b, ext));
        app.shared.board = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn a_color_taken_from_the_picture_turns_into_another() {
        let mut b = Bench::new();
        b.app.new_presentation();
        // Blue on the left, red on the right.
        let im = RgbaImage::from_fn(200, 100, |x, _| ::image::Rgba(if x < 100 { [0, 0, 200, 255] } else { [200, 0, 0, 255] }));
        let png = render::image_write::png_of(&im.into()).unwrap();
        let View::Slides(v) = &mut b.app.tabs[0].view else { panic!() };
        let e = v.editor.as_mut().unwrap();
        let id = e.insert_image(0, png, "png", 200, 100).unwrap();
        v.sel = vec![id];
        b.paint();
        let before = b.app.slides().unwrap().shape(id).unwrap().bbox;
        b.app.make(Action::Shared(Cmd::Recolor));
        b.paint();
        assert!(b.app.dialog.is_some());
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_some(), "without colours there is nothing to do");
        let c = b.app.shared.board.as_ref().unwrap().borrow().place;
        let (x, y) = (c[0] + c[2] * 0.75, c[1] + c[3] / 2.);
        b.app.press(x, y, Mods::default(), 1);
        b.app.release(x, y);
        b.paint();
        b.app.dialog_action(Act::Color(TO, None));
        let seen = |d: &[u8]| {
            let im = render::image_read::decode(d).unwrap().into_rgba8();
            (im.get_pixel(im.width() / 4, 50).0, im.get_pixel(im.width() * 3 / 4, 50).0)
        };
        let done = ([0, 0, 200, 255], [0; 4]);
        assert_eq!(seen(&b.app.shared.board.as_ref().unwrap().borrow().data), done);
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none() && b.app.shared.board.is_none());
        let v = b.app.slides().unwrap();
        assert_eq!(seen(&v.editor.as_mut().unwrap().image_data(0, id).unwrap().0), done);
        assert_eq!(v.shape(id).unwrap().bbox, before);
        b.app.make(Action::Undo);
        let old = b.app.slides().unwrap().editor.as_mut().unwrap().image_data(0, id).unwrap().0;
        assert_eq!(seen(&old), ([0, 0, 200, 255], [200, 0, 0, 255]));
    }
}
