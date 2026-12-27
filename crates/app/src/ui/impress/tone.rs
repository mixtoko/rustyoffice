//! The slides as they would be in greys or in black and white, without changing them.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(in crate::ui) enum Tone {
    #[default]
    Color,
    Grey,
    BlackWhite,
}

impl SlidesView {
    /// The commands of a page of that size in black and white, if they are seen so: greys are made of the
    /// pixels, and the pictures are left for that too.
    pub(super) fn toned(&self, c: &[Command], page: (f32, f32)) -> Option<Vec<Command>> {
        (self.extra.tone == Tone::BlackWhite).then(|| {
            let mut v = c.to_vec();
            render::ink::black_and_white(&mut v, page);
            v
        })
    }
    pub(super) fn paint_toned(&self, l: &mut Canvas, painter: &mut Painter, c: &[Command], (k, x, y): (f32, f32, f32)) {
        let v = self.toned(c, self.sizes());
        painter.paint(l, v.as_deref().unwrap_or(c), k, x, y);
    }
}
impl App {
    pub(in crate::ui) fn slides_tone(&self) -> Option<Tone> {
        if let Some(View::Slides(v)) = self.view() { Some(v.extra.tone) } else { None }
    }
    pub(super) fn see_in(&mut self, t: Tone) {
        let Some(v) = self.slides() else { return };
        if std::mem::replace(&mut v.extra.tone, t) != t {
            v.thumbnails.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn a_slide_in_greys_and_in_black_and_white() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.wait();
        b.paint();
        let v = b.app.slides().unwrap();
        v.extra.tone = Tone::BlackWhite;
        let c = [Command::Rect { x: 10., y: 10., w: 100., h: 100., color: 0xFF0000 }];
        let ours = v.toned(&c, (720., 540.)).unwrap();
        assert!(matches!(ours[0], Command::Rect { color: 0xFFFFFF, .. }) && ours.len() > 1);
        v.extra.tone = Tone::Color;
        assert!(v.toned(&c, (720., 540.)).is_none());
        // Of the pixels of the slide, none has a colour; and the document has not changed.
        let before = b.app.tabs[b.app.current].editor.as_ref().map(|e| e.version());
        for t in [Tone::Grey, Tone::BlackWhite] {
            b.app.make(Action::Impress(Op::Tone(t)));
            b.paint();
            assert_eq!(b.app.slides_tone(), Some(t));
            let v = b.app.slides().unwrap();
            assert!(!v.thumbnails.is_empty());
            assert!(v.thumbnails.values().all(|m| m.px.iter().all(|p| p & 255 == p >> 8 & 255 && p & 255 == p >> 16 & 255)));
        }
        assert_eq!(before, b.app.tabs[b.app.current].editor.as_ref().map(|e| e.version()));
    }
}
