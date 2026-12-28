//! Drawing over the slides during the show, with a pen or a highlighter. Strokes are kept in slide
//! points, so they stay in their place on any screen. Finished ones are part of the image of
//! the slide, and only the one being drawn is painted over it. When the show ends they can be
//! kept as shapes.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::ui::dialog::{Content, Control, Dialog};
use presentation::edit::InkStroke;

pub(in crate::ui) const COLORS: [(&str, u32); 6] = [("Rojo", 0xE03131), ("Azul", 0x1C6DD0), ("Verde", 0x2F9E44), ("Amarillo", 0xFFD43B), ("Negro", 0x000000), ("Blanco", 0xFFFFFF)];
const WIDTHS: [(&str, f32); 3] = [("Fino", 1.5), ("Medio", 3.), ("Grueso", 6.)];
/// The highlighter is this much wider than the pen.
const MARKER: f32 = 5.;
const MARKER_OPACITY: f32 = 0.4;
const MAX_POINTS: usize = 2000;
const MAX_STROKES: usize = 500;
/// How far from the line of a stroke the eraser still takes it, on the screen.
const REACH: f32 = 6.;
/// What is remembered of each slide to take it back.
const MAX_STEPS: usize = 2000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::ui) enum Tool {
    Pen,
    Marker,
    /// Takes away the strokes it goes over, whole.
    Eraser,
}
/// Orders of the pen, from its menu, keys or the console.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum PenCmd {
    /// Takes that tool, or leaves it if it was the one in use.
    Tool(Tool),
    Color(u8),
    Width(u8),
    /// Takes away the last stroke of the slide, or brings back the last one that was erased.
    Undo,
    /// Takes away all those of the slide.
    Clear,
}

/// What was done with the strokes of a slide.
enum Step {
    Drawn,
    /// The one that was there.
    Erased(usize, InkStroke),
}

#[derive(Default)]
pub(in crate::ui) struct Ink {
    pub tool: Option<Tool>,
    color: usize,
    /// Highlighters have their own colour.
    marker_color: Option<usize>,
    width: Option<usize>,
    /// By slide of the presentation.
    slides: HashMap<usize, Vec<InkStroke>>,
    /// The one being drawn: its slide, and whether it is on the console.
    now: Option<(usize, bool, InkStroke)>,
    steps: HashMap<usize, Vec<Step>>,
    /// The eraser is down: on the console or not, and where it was last.
    rubbing: Option<(bool, (f32, f32))>,
}
impl Ink {
    fn color_now(&self) -> usize {
        // A yellow highlighter, as usual.
        if self.tool == Some(Tool::Marker) { self.marker_color.unwrap_or(3) } else { self.color }
    }
    fn stroke(&self, at: (f32, f32)) -> InkStroke {
        let marker = self.tool == Some(Tool::Marker);
        let width = WIDTHS[self.width.unwrap_or(1)].1;
        InkStroke { points: vec![at], color: COLORS[self.color_now()].1, width: if marker { width * MARKER } else { width }, opacity: if marker { MARKER_OPACITY } else { 1. } }
    }
    pub fn on(&self, k: usize) -> &[InkStroke] {
        self.slides.get(&k).map_or(&[], |v| v)
    }
    /// Takes away what the eraser touches going from a place to another. Whether there was something.
    fn rub(&mut self, k: usize, from: (f32, f32), to: (f32, f32), reach: f32) -> bool {
        let Some(v) = self.slides.get_mut(&k) else { return false };
        let steps = self.steps.entry(k).or_default();
        let had = v.len();
        for i in (0..had).rev() {
            let t = &v[i];
            let near = reach + t.width / 2.;
            let ends = if t.points.len() == 1 { [t.points[0]; 2].to_vec() } else { vec![] };
            if t.points.windows(2).chain(ends.windows(2)).any(|p| apart((from, to), (p[0], p[1])) <= near) {
                steps.push(Step::Erased(i, v.remove(i)));
            }
        }
        steps.drain(..steps.len().saturating_sub(MAX_STEPS));
        v.len() < had
    }
    /// Something is being drawn.
    pub fn busy(&self) -> bool {
        self.now.is_some()
    }
    /// The stroke being drawn on the screen of the show or on the console.
    pub fn current(&self, console: bool) -> Option<&InkStroke> {
        self.now.as_ref().filter(|n| n.1 == console).map(|n| &n.2)
    }
    pub fn take(&mut self) -> Vec<(usize, Vec<InkStroke>)> {
        let mut v: Vec<_> = std::mem::take(&mut self.slides).into_iter().filter(|s| !s.1.is_empty()).collect();
        v.light_sort_by_key(|s| s.0);
        v
    }
}

/// A stroke at scale `s` from the corner `(ox, oy)`.
pub(in crate::ui) fn figure(t: &InkStroke, s: f32, ox: f32, oy: f32) -> Command {
    let mut points: Vec<(f32, f32)> = t.points.iter().map(|p| (ox + p.0 * s, oy + p.1 * s)).collect();
    if points.len() == 1 {
        points.push((points[0].0 + 0.1, points[0].1));
    }
    Command::Figure(Box::new(render::Figure { contours: vec![(points, false)], fill: None, stroke: Some(render::Stroke { thickness: t.width * s, color: t.color, alpha: t.opacity, dash: render::Dash::Solid, cap: Default::default(), join: Default::default() }) }))
}
/// The distance between two straight lines.
pub(in crate::ui) fn apart(a: ((f32, f32), (f32, f32)), b: ((f32, f32), (f32, f32))) -> f32 {
    let side = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    if side(a.0, a.1, b.0) * side(a.0, a.1, b.1) < 0. && side(b.0, b.1, a.0) * side(b.0, b.1, a.1) < 0. {
        return 0.;
    }
    let far = |r: (f32, f32), (p, q): ((f32, f32), (f32, f32))| {
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let l = dx * dx + dy * dy;
        let t = if l > 0. { (((r.0 - p.0) * dx + (r.1 - p.1) * dy) / l).clamp(0., 1.) } else { 0. };
        (r.0 - p.0 - t * dx).hypot(r.1 - p.1 - t * dy)
    };
    far(a.0, b).min(far(a.1, b)).min(far(b.0, a)).min(far(b.1, a))
}
/// Scale and corner of a page of `pw`×`ph` in the middle of a screen.
fn place(pw: f32, ph: f32, w: f32, h: f32) -> (f32, f32, f32) {
    let s = (w / pw.max(1.)).min(h / ph.max(1.));
    (s, (w - pw * s) / 2., (h - ph * s) / 2.)
}

impl App {
    /// Paints the finished strokes of slide `k` on its image.
    pub(in crate::ui) fn ink_on_map(&mut self, k: usize, m: &mut Map) {
        let Some((pw, ph)) = self.show.as_ref().is_some_and(|p| !p.extra.ink.on(k).is_empty()).then(|| self.show_view().map(|v| v.size_of(k))).flatten() else { return };
        let (s, ox, oy) = place(pw, ph, m.w as f32, m.h as f32);
        let Some(p) = self.show.as_ref() else { return };
        let o: Vec<Command> = p.extra.ink.on(k).iter().map(|t| figure(t, s, ox, oy)).collect();
        let (w, h) = (m.w, m.h);
        self.painter.paint(&mut Canvas::new(&mut m.px, w, h), &o, 1., 0., 0.);
    }
    /// Over the slide: the stroke being drawn, and the others while something moves under them.
    pub(super) fn ink_overlay(&mut self, o: &mut Vec<Command>) {
        let Some(p) = self.show.as_ref().filter(|p| p.extra.ink.busy() || p.step.is_some() || p.filmed()) else { return };
        let (tw, th) = p.size;
        let Some((pw, ph)) = self.show_size() else { return };
        let (s, ox, oy) = place(pw, ph, tw, th);
        let Some(p) = self.show.as_ref() else { return };
        let over = match &p.step {
            Some(s) => matches!(s.run, Run::Effects { .. }),
            // The image of the slide has them, but not when a video plays under them.
            None => p.filmed(),
        };
        if let Some(k) = p.order.get(p.i).filter(|_| over) {
            o.extend(p.extra.ink.on(*k).iter().map(|t| figure(t, s, ox, oy)));
        }
        o.extend(p.extra.ink.current(false).map(|t| figure(t, s, ox, oy)));
    }
    /// The slide point under one of the screen, or of the slide in the console.
    fn ink_point(&mut self, x: f32, y: f32, console: bool) -> Option<(f32, f32)> {
        self.ink_place(x, y, console).map(|p| p.0)
    }
    /// The same, with its scale.
    fn ink_place(&mut self, x: f32, y: f32, console: bool) -> Option<((f32, f32), f32)> {
        let (pw, ph) = self.show_size()?;
        let p = self.show.as_ref()?;
        let b = if console { p.console.slide } else { [0., 0., p.size.0, p.size.1] };
        let (s, ox, oy) = place(pw, ph, b[2], b[3]);
        (s > 0.).then(|| (((x - b[0] - ox) / s, (y - b[1] - oy) / s), s))
    }
    /// A press with the pen starts a stroke. Whether it did.
    pub(in crate::ui) fn ink_press(&mut self, x: f32, y: f32, console: bool) -> bool {
        let Some(p) = self.show.as_ref() else { return false };
        if p.extra.ink.tool.is_none() || p.menu.is_some() || p.screen.is_some() || p.extra.question.is_some() {
            return false;
        }
        if console && !inside(p.console.slide, x, y) {
            return false;
        }
        let eraser = p.extra.ink.tool == Some(Tool::Eraser);
        let Some(k) = p.order.get(p.i).copied() else { return false };
        let Some(at) = self.ink_point(x, y, console) else { return false };
        if eraser {
            if let Some(p) = self.show.as_mut() {
                p.extra.ink.rubbing = Some((console, at));
            }
            self.rub_to(x, y);
            return true;
        }
        let Some(p) = self.show.as_mut() else { return false };
        let ink = &mut p.extra.ink;
        if ink.on(k).len() < MAX_STROKES {
            ink.now = Some((k, console, ink.stroke(at)));
        }
        true
    }
    /// The pointer over the console with the pen taken.
    pub(super) fn pen_cursor(&self, x: f32, y: f32) -> Cursor {
        let pen = self.show.as_ref().is_some_and(|p| p.extra.ink.tool.is_some() && inside(p.console.slide, x, y));
        if pen { Cursor::Crosshair } else { Cursor::Arrow }
    }
    /// The eraser goes on to there. Whether it took something away.
    fn rub_to(&mut self, x: f32, y: f32) -> bool {
        let Some((console, from)) = self.show.as_ref().and_then(|p| p.extra.ink.rubbing) else { return false };
        let Some((to, s)) = self.ink_place(x, y, console) else { return false };
        let Some(p) = self.show.as_mut() else { return false };
        let Some(k) = p.order.get(p.i).copied() else { return false };
        p.extra.ink.rubbing = Some((console, to));
        let gone = p.extra.ink.rub(k, from, to, REACH / s);
        if gone {
            self.ink_changed();
        }
        gone
    }
    /// The pointer moved while drawing. Whether to paint.
    pub(in crate::ui) fn ink_move(&mut self, x: f32, y: f32) -> bool {
        if self.show.as_ref().is_some_and(|p| p.extra.ink.rubbing.is_some()) {
            return self.rub_to(x, y);
        }
        let Some(console) = self.show.as_ref().and_then(|p| p.extra.ink.now.as_ref()).map(|n| n.1) else { return false };
        let Some(at) = self.ink_point(x, y, console) else { return false };
        let Some((_, _, t)) = self.show.as_mut().and_then(|p| p.extra.ink.now.as_mut()) else { return false };
        let last = t.points.last().copied().unwrap_or(at);
        if (last.0 - at.0).hypot(last.1 - at.1) < 0.7 || t.points.len() >= MAX_POINTS {
            return false;
        }
        t.points.push(at);
        true
    }
    /// The button was released: the stroke is finished. Whether there was one.
    pub(in crate::ui) fn ink_release(&mut self) -> bool {
        let Some(p) = self.show.as_mut() else { return false };
        if p.extra.ink.rubbing.take().is_some() {
            return true;
        }
        let Some((k, _, t)) = p.extra.ink.now.take() else { return false };
        p.extra.ink.slides.entry(k).or_default().push(t);
        p.extra.ink.steps.entry(k).or_default().push(Step::Drawn);
        self.ink_changed();
        true
    }
    /// The images of the slide are made again.
    fn ink_changed(&mut self) {
        if let Some(p) = self.show.as_mut() {
            p.frame = None;
            p.console.forget_slide();
        }
    }
    pub(in crate::ui) fn pen_cmd(&mut self, c: PenCmd) {
        let Some(p) = self.show.as_mut() else { return };
        let k = p.order.get(p.i).copied();
        let ink = &mut p.extra.ink;
        match c {
            PenCmd::Tool(t) => {
                ink.tool = if ink.tool == Some(t) { None } else { Some(t) };
                (ink.now, ink.rubbing) = (None, None);
                p.laser = false;
            }
            PenCmd::Color(c) => {
                let c = (c as usize).min(COLORS.len() - 1);
                match ink.tool {
                    Some(Tool::Marker) => ink.marker_color = Some(c),
                    _ => {
                        ink.color = c;
                        ink.tool = Some(Tool::Pen);
                    }
                }
            }
            PenCmd::Width(w) => {
                ink.width = Some((w as usize).min(WIDTHS.len() - 1));
                ink.tool = ink.tool.filter(|t| *t != Tool::Eraser).or(Some(Tool::Pen));
            }
            PenCmd::Undo | PenCmd::Clear => {
                let Some((k, v)) = k.and_then(|k| Some((k, ink.slides.get_mut(&k)?))) else { return };
                let steps = ink.steps.entry(k).or_default();
                if c == PenCmd::Clear {
                    v.clear();
                    steps.clear();
                } else {
                    match steps.pop() {
                        Some(Step::Erased(i, t)) => v.insert(i.min(v.len()), t),
                        _ => drop(v.pop()),
                    }
                }
                self.ink_changed();
            }
        }
    }
    /// The Pen submenu.
    pub(super) fn pen_items(&self) -> Vec<(String, Option<ShowCmd>)> {
        let Some(p) = self.show.as_ref() else { return vec![] };
        let ink = &p.extra.ink;
        let item = |on: bool, s: &str, c: PenCmd| (format!("{}{}", if on { "✓ " } else { "" }, crate::lang::tr(s)), Some(ShowCmd::Pen(c)));
        let line = || (String::new(), None);
        let mut v = vec![item(ink.tool == Some(Tool::Pen), "Pluma (Ctrl+P)", PenCmd::Tool(Tool::Pen)), item(ink.tool == Some(Tool::Marker), "Marcador (Ctrl+I)", PenCmd::Tool(Tool::Marker)), item(ink.tool == Some(Tool::Eraser), "Goma de borrar (Ctrl+E)", PenCmd::Tool(Tool::Eraser)), line()];
        v.extend(COLORS.iter().enumerate().map(|(k, c)| item(ink.color_now() == k, c.0, PenCmd::Color(k as u8))));
        v.push(line());
        v.extend(WIDTHS.iter().enumerate().map(|(k, c)| item(ink.width.unwrap_or(1) == k, c.0, PenCmd::Width(k as u8))));
        v.push(line());
        v.extend([item(false, "Deshacer el último trazo (Ctrl+Z)", PenCmd::Undo), item(false, "Borrar los trazos (E)", PenCmd::Clear)]);
        v
    }
    /// After the show: whether what was drawn stays in the slides.
    pub(super) fn ask_to_keep_ink(&mut self, tab: u64, strokes: Vec<(usize, Vec<InkStroke>)>) {
        let Some(i) = self.tabs.iter().position(|t| t.id == tab) else { return };
        if strokes.is_empty() || self.tabs[i].modify.locked {
            return;
        }
        self.choose(i);
        // Files that cannot be changed have nothing to ask.
        if self.prepare_slides().is_ok() {
            self.open_dialog(Box::new(KeepInk { strokes }), vec![], 0);
        }
    }
}

struct KeepInk {
    strokes: Vec<(usize, Vec<InkStroke>)>,
}
impl Content for KeepInk {
    fn title(&self) -> String {
        "¿Conservar lo dibujado?".into()
    }
    fn width(&self) -> f32 {
        460.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let n = self.strokes.len();
        let s = if n == 1 { crate::lang::tr("Has dibujado en una diapositiva durante la presentación.").to_string() } else { trf!("Has dibujado en {} diapositivas durante la presentación.", n) };
        vec![vec![Control::Label(s)], vec![Control::Muted("Los trazos se quedan como líneas que se pueden cambiar.".into())]]
    }
    fn button(&self) -> Option<&'static str> {
        Some("Conservar")
    }
    fn cancel_button(&self) -> &'static str {
        "Descartar"
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.insert_ink(&self.strokes)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
#[path = "show_ink_tests.rs"]
mod tests;
