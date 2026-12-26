//! The buttons in the middle of an empty placeholder: a table, a chart, a picture… that take its place.
use super::*;
use crate::ui::ribbon::icons::{self, Icon, Paint};

/// What an empty content placeholder offers.
const ALL: [(Icon, &str, &str); 5] = [
    (icons::TABLE, "tbl", "Insertar una tabla"),
    (icons::CHART, "chart", "Insertar un gráfico"),
    (icons::DIAGRAM, "dgm", "Insertar un diagrama"),
    (icons::PICTURE, "pic", "Insertar una imagen"),
    (icons::MEDIA, "media", "Insertar audio o vídeo"),
];
const SIDE: f32 = 34.;
const STEP: f32 = 40.;

pub(super) fn help(k: u8) -> &'static str {
    ALL.get(k as usize).map_or("", |x| x.2)
}

impl SlidesView {
    /// Each button on the screen, with its placeholder and which of `ALL` it is.
    fn holder_icons(&self) -> Vec<([f32; 4], u32, u8)> {
        let mut v = vec![];
        if self.in_master() || self.in_group() || !matches!(self.gesture, Gesture::Nothing) {
            return v;
        }
        let shapes = self.asking();
        let written = self.text.as_ref().map(|t| t.shape);
        for (n, f) in shapes.iter().enumerate().filter(|(_, f)| placing::takes(f) && Some(f.id) != written) {
            let kind = f.placeholder.as_deref().unwrap_or_default();
            let which: Vec<u8> = (0..ALL.len() as u8).filter(|k| ALL[*k as usize].1 == kind || matches!(kind, "obj" | "body")).collect();
            let (x, y) = self.to_screen(None, (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
            let (w, h) = (f.bbox[2] * self.position.k, f.bbox[3] * self.position.k);
            let across = which.len().min((w / STEP) as usize);
            if across == 0 {
                continue;
            }
            let down = which.len().div_ceil(across);
            // Not over the prompt, which is at the top.
            if which.len() > 1 && (down as f32 * STEP) > h * 0.6 || STEP > h {
                continue;
            }
            // Something put over the middle of it hides them.
            let c = (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.);
            if shapes[n + 1..].iter().any(|g| inside(g.bbox, c.0, c.1)) {
                continue;
            }
            for (i, k) in which.iter().enumerate() {
                let row = i / across;
                let there = (which.len() - row * across).min(across) as f32;
                let left = x - there * STEP / 2. + (i % across) as f32 * STEP + (STEP - SIDE) / 2.;
                let top = y - down as f32 * STEP / 2. + row as f32 * STEP + (STEP - SIDE) / 2.;
                v.push(([left, top, SIDE, SIDE], f.id, *k));
            }
        }
        v
    }
}

impl App {
    pub(super) fn paint_holder_icons(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if self.tabs.get(self.current).is_some_and(|p| p.modify.locked) {
            return;
        }
        let Some(v) = self.slides() else { return };
        let icons = v.holder_icons();
        if icons.is_empty() {
            return;
        }
        let area = v.position.canvas;
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        for (c, id, k) in icons {
            let (cx, cy) = (c[0] + SIDE / 2., c[1] + SIDE / 2.);
            // Whole or nothing: what is scrolled out is not pressed.
            if !inside(area, c[0], c[1]) || !inside(area, c[0] + SIDE, c[1] + SIDE) {
                continue;
            }
            let over = inside(c, self.mouse.0, self.mouse.1);
            // On paper of its own, that is seen over any background of the slide.
            o.push(Command::Overlay { x: c[0], y: c[1], w: SIDE, h: SIDE, color: 0xFFFFFF, alpha: if over { 1. } else { 0.75 } });
            o.extend(render::frame(c[0], c[1], SIDE, SIDE, 1., if over { t.accent } else { 0xB8BEC6 }));
            self.draw_icon(o, ALL[k as usize].0, (cx, cy), 22., &Paint { main: 0x5A6370, accent: 0x2B7CD3, pale: 0x9AA3AE, paper: 0xFFFFFF, given: None });
            let a = Action::Impress(Op::Extra(OpX::Holder(id, k)));
            self.areas.push((c, a));
            if over {
                self.help = Some((help(k), c[0], c[1] + SIDE + 4.));
            }
        }
        o.push(Command::EndClip);
    }
    /// One of those buttons: what is inserted takes the place of that placeholder.
    pub(super) fn fill_holder(&mut self, id: u32, k: u8) -> Option<WindowCommand> {
        let kind = ALL.get(k as usize)?.1;
        // What opens a list has it under the button.
        let a = Action::Impress(Op::Extra(OpX::Holder(id, k)));
        if let Some(c) = self.areas.iter().rev().find(|z| z.1 == a).map(|z| z.0) {
            self.menu_pos = (c[0], c[1] + c[3] + 1.);
        }
        let there = self.slides().filter(|v| v.editor.is_none()).and_then(|v| v.asking().iter().find(|f| f.id == id)).map(|f| (f.placeholder.clone(), f.bbox));
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
        // Only read, it goes by its place.
        let id = match there {
            Some((kind, c)) => {
                v.ensure(fonts);
                v.shapes().iter().find(|f| f.placeholder == kind && (0..4).all(|k| (f.bbox[k] - c[k]).abs() < 0.5))?.id
            }
            None => id,
        };
        // Made ready between being painted and pressed, it is another shape.
        if !v.shape(id).is_some_and(placing::takes) {
            return None;
        }
        v.leave_text();
        v.sel = vec![id];
        self.make(placing::asks_for(kind)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn icons(b: &mut Bench) -> Vec<([f32; 4], u32, u8)> {
        b.paint();
        b.app.slides().unwrap().holder_icons()
    }
    #[test]
    fn an_empty_place_offers_what_goes_in_it() {
        let mut b = Bench::new();
        b.app.new_presentation();
        assert!(icons(&mut b).is_empty(), "a title and a subtitle are of text");
        let k = b.app.slides().unwrap().editor.as_ref().unwrap().layouts().iter().position(|n| n.contains("Dos")).unwrap();
        b.app.impress_op(Op::New(k as u8));
        let v = icons(&mut b);
        assert_eq!(v.len(), 10);
        // The table asked for in the second one goes there.
        let (c, id, _) = v[5];
        let place = b.app.slides().unwrap().shape(id).unwrap().bbox;
        b.app.press(c[0] + 5., c[1] + 5., Mods::default(), 1);
        assert!(b.app.menu.is_some());
        b.app.menu = None;
        b.app.make(Action::Table(2, 2));
        assert_eq!(icons(&mut b).len(), 5);
        let t = b.app.slides().unwrap().shapes().iter().find(|f| !f.cells.is_empty()).unwrap().bbox;
        assert!((t[0] - place[0]).abs() < 0.1 && (t[2] - place[2]).abs() < 0.1);
        // While something is written in the other one they are out of the way.
        let id = icons(&mut b)[0].1;
        b.app.slides().unwrap().write_to(id, None, BodyPos::default());
        assert!(icons(&mut b).is_empty());
    }
    /// They are there in a file that has only been read; the first one pressed makes it ready to change.
    #[test]
    fn in_a_file_just_opened() {
        let tmp = testdir::TempDir::new("holders");
        let p = tmp.join("a.pptx");
        let mut e = ::presentation::edit::Editor::blank();
        let k = e.layouts().iter().position(|n| n.contains("Dos")).unwrap();
        e.new_slide(None, k).unwrap();
        std::fs::write(&p, e.bytes().unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.open(p);
        b.wait();
        let at = (0..2).find(|i| {
            b.app.slides().unwrap().current = *i;
            !icons(&mut b).is_empty()
        });
        assert!(at.is_some());
        assert!(b.app.slides().unwrap().editor.is_none());
        let v = icons(&mut b);
        assert_eq!(v.len(), 10);
        let c = v[5].0;
        b.app.press(c[0] + 5., c[1] + 5., Mods::default(), 1);
        assert!(b.app.menu.is_some());
        b.app.menu = None;
        b.app.make(Action::Table(2, 2));
        assert_eq!(icons(&mut b).len(), 5);
        let t = b.app.slides().unwrap().shapes().iter().find(|f| !f.cells.is_empty()).unwrap().bbox;
        let near = b.app.slides().unwrap().to_screen(None, (t[0] + t[2] / 2., 0.)).0;
        assert!((near - (v[5].0[0] + v[9].0[0] + SIDE) / 2.).abs() < STEP * 2., "in the second one");
    }
}
