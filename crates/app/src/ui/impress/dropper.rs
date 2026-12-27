//! The eyedropper: the next click on the slide takes the colour there, for what the list of colours
//! was open for: letters, area, outline, a field of the panel or of a dialog, which is put away
//! meanwhile. Beside the mouse it shows the colour it would take.
use super::super::dialog::Dialog;
use super::super::picker::{color_text, Target};
use super::*;

/// What takes the colour, of what is chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum DropTo {
    Letters,
    Fill,
    Outline,
}
/// Most points of the slide drawn to look at: two for each of its own, in the usual sizes.
const MOST: f32 = 4e6;
pub(in crate::ui) struct Dropper {
    target: Target,
    fill: bool,
    tab: u64,
    slide: usize,
    /// The slide as it is seen, without what is marked over it, and its points for each of the slide.
    seen: Map,
    k: f32,
    dialog: Option<Dialog>,
}

impl App {
    pub(super) fn dropper_cmd(&mut self, to: DropTo) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        if self.affected().is_empty() {
            return self.notify("Elige antes un objeto");
        }
        let (target, fill) = match to {
            DropTo::Letters => (Target::Command, false),
            DropTo::Fill => (Target::Command, true),
            DropTo::Outline => (Target::Outline, true),
        };
        self.start_dropper(target, fill);
    }
    /// Whether the list of colours for that offers it.
    pub(in crate::ui) fn can_drop(&self, target: Target) -> bool {
        let Some(View::Slides(v)) = self.view() else { return false };
        matches!(v.extra.mode, Mode::Normal | Mode::Master)
            && match target {
                Target::Command | Target::Outline => !v.sel.is_empty() || v.text.is_some(),
                Target::Side(..) => true,
                Target::Dialog(_) => self.dialog.is_some(),
                _ => false,
            }
    }
    pub(in crate::ui) fn start_dropper(&mut self, target: Target, fill: bool) {
        self.picker.open = None;
        self.menu = None;
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return };
        let Some((v, f)) = self.slides_view() else { return };
        v.ensure(f);
        let ((w, h), slide) = (v.sizes(), v.current);
        let Some(page) = v.sheet.as_ref().map(|s| s.page.clone()) else { return };
        let k = (MOST / (w * h).max(1.)).sqrt().min(2.);
        let size = |x: f32| ((x * k).ceil() as usize).clamp(1, 1 << 16);
        let seen = Map::from_page(&page, size(w), size(h), 0xFFFFFF, &mut self.painter);
        let dialog = if matches!(target, Target::Dialog(_)) { self.dialog.take() } else { None };
        self.dropper = Some(Box::new(Dropper { target, fill, tab, slide, seen, k, dialog }));
        self.notify("Pulsa en la diapositiva el color que quieres; Esc para dejarlo");
        self.mark();
    }
    /// The colour under a point of the window.
    fn color_under(&self, (x, y): (f32, f32)) -> Option<u32> {
        let d = self.dropper.as_ref()?;
        let Some(View::Slides(v)) = self.view() else { return None };
        if !inside(v.position.canvas, x, y) || v.current != d.slide {
            return None;
        }
        let (sx, sy) = v.to_slide(x, y);
        let (px, py) = ((sx * d.k).floor(), (sy * d.k).floor());
        if px < 0. || py < 0. || px >= d.seen.w as f32 || py >= d.seen.h as f32 {
            return None;
        }
        d.seen.px.get(py as usize * d.seen.w + px as usize).map(|c| c & 0xFFFFFF)
    }
    /// It is waiting for a click. What took the place of its slide ends it.
    pub(in crate::ui) fn is_dropping(&mut self) -> bool {
        let Some(d) = &self.dropper else { return false };
        let here = self.tabs.get(self.current).is_some_and(|p| p.id == d.tab);
        if !here || self.prompt.is_some() || self.dialog.is_some() || self.slides().is_none() {
            self.dropper = None;
        }
        self.dropper.is_some()
    }
    /// A click with it: on the slide, the colour; anywhere else, it is left.
    pub(in crate::ui) fn dropper_press(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        self.mouse = (x, y);
        let c = self.color_under((x, y));
        let d = *self.dropper.take()?;
        if d.dialog.is_some() {
            self.dialog = d.dialog;
        }
        self.mark();
        self.take_color(d.target, d.fill, c?)
    }
    /// Any key leaves it, but Enter and the space bar, which take the colour under the mouse.
    pub(in crate::ui) fn dropper_key(&mut self, k: Key) -> Option<WindowCommand> {
        match k {
            Key::Enter | Key::Char(' ') => self.dropper_press(self.mouse.0, self.mouse.1),
            _ => self.dropper_press(-1., -1.),
        }
    }
    pub(in crate::ui) fn paint_dropper(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        if !self.is_dropping() {
            return;
        }
        let Some(c) = self.color_under(self.mouse) else { return };
        let (w, h) = (86., 64.);
        let beside = |at: f32, size: f32, all: f32| if at + 18. + size > all { at - 18. - size } else { at + 18. };
        let (x, y) = (beside(self.mouse.0, w, aw), beside(self.mouse.1, h, ah));
        o.push(Command::Rect { x, y, w, h, color: t.bar });
        o.push(Command::Rect { x: x + 4., y: y + 4., w: w - 8., h: h - 28., color: c });
        o.extend(render::frame(x + 4., y + 4., w - 8., h - 28., 1., t.line));
        o.extend(render::frame(x, y, w, h, 1., t.line));
        self.raw_label(o, &color_text(c), x + w / 2., y + h - 12., 13., t.text, true);
    }
}

#[cfg(test)]
#[path = "dropper_tests.rs"]
mod tests;
