//! Presenter console: the current and next slides, the speaker notes, a timer, the clock and
//! every slide in a strip to jump to. With two screens it fills the main window while the show
//! has its own; with one, C switches between it and the show. Slides are drawn once per change;
//! the only thing that changes by itself is the clock, at most once a second.
use super::slides::ShowCmd;
use super::impress::{Map, Op};
use super::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const BACKGROUND: u32 = 0x16191D;
const PANEL: u32 = 0x22262B;
const TEXT: u32 = 0xE6E9ED;
const MUTED: u32 = crate::DARK.muted;
const ACCENT: u32 = crate::DARK.accent;
const TOP_HEIGHT: f32 = 56.;
const BUTTONS_HEIGHT: f32 = 46.;
/// Thumbnails kept at most, beyond those in sight.
const MAX_THUMBNAILS: usize = 400;

pub(super) struct Console {
    /// Shown in the main window instead of the show (only with one screen).
    pub(super) visible: bool,
    /// Notes text size.
    pub(super) size: f32,
    start: Instant,
    is_paused: Option<Instant>,
    /// Scroll of the thumbnail strip and of the notes, in logical pixels.
    scroll_off: f32,
    pub(super) notes_scroll: f32,
    /// Strip thumbnails by (slide, version), all of one size.
    thumbnails: HashMap<(usize, u64), Map>,
    mini_px: (usize, usize),
    /// Current slide as shown, and the next one: (slide, clicks, version, w, h).
    pub(super) current: Option<((usize, usize, u64, usize, usize), Map)>,
    next: Option<((usize, usize, u64, usize, usize), Map)>,
    /// Where the strip and the notes were last drawn, for the wheel.
    pub(super) strip: Rect,
    pub(super) notes: Rect,
    /// Where the slide in view was last drawn, to draw on it.
    pub(super) slide: Rect,
    /// Position in the show last scrolled into view.
    seen: usize,
    /// Position in the show whose notes are in view.
    noted: usize,
}

impl Console {
    pub(super) fn fresh() -> Console {
        Console {
            visible: false,
            size: 20.,
            start: Instant::now(),
            is_paused: None,
            scroll_off: 0.,
            notes_scroll: 0.,
            thumbnails: HashMap::new(),
            mini_px: (0, 0),
            current: None,
            next: None,
            strip: [0.; 4],
            notes: [0.; 4],
            slide: [0.; 4],
            seen: usize::MAX,
            noted: usize::MAX,
        }
    }
    pub(super) fn elapsed(&self) -> Duration {
        self.is_paused.unwrap_or_else(Instant::now).saturating_duration_since(self.start)
    }
    pub(super) fn pause(&mut self) {
        match self.is_paused.take() {
            Some(t) => self.start += t.elapsed(),
            None => self.is_paused = Some(Instant::now()),
        }
    }
    /// What was drawn on the slide has changed.
    pub(super) fn forget_slide(&mut self) {
        self.current = None;
    }
    pub(super) fn is_paused(&self) -> bool {
        self.is_paused.is_some()
    }
    pub(super) fn reset(&mut self) {
        let now = Instant::now();
        self.start = now;
        if self.is_paused.is_some() {
            self.is_paused = Some(now);
        }
    }
    pub(super) fn letter(&mut self, d: i8) {
        self.size = (self.size + d as f32 * 2.).clamp(10., 60.);
    }
    /// Next time the timer or the clock shows another second.
    pub(super) fn next_tick(&self, now: Instant) -> Instant {
        let ms = if self.is_paused.is_some() {
            let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
            1000 - s.subsec_millis()
        } else {
            1000 - self.elapsed().subsec_millis()
        };
        now + Duration::from_millis(ms.max(5) as u64)
    }
    pub(super) fn scroll(&mut self, in_strip: bool, dy: f32) {
        if in_strip {
            self.scroll_off = (self.scroll_off + dy).max(0.);
        } else {
            self.notes_scroll = (self.notes_scroll + dy).max(0.);
        }
    }
}

/// hh:mm:ss.
pub(super) fn clock(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
/// Hours and minutes of the local time.
fn local_time() -> (i32, i32) {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    // The time zone's offset, on any system.
    let s = (t + ooxml::local_utc_offset(t)).rem_euclid(86_400);
    ((s / 3600) as i32, (s / 60 % 60) as i32)
}

/// Where a page of `pw`×`ph` fits inside a box, centred.
fn fit(c: Rect, pw: f32, ph: f32) -> Rect {
    let k = (c[2] / pw.max(1.)).min(c[3] / ph.max(1.)).max(0.);
    let (w, h) = (pw * k, ph * k);
    [(c[0] + (c[2] - w) / 2.).round(), (c[1] + (c[3] - h) / 2.).round(), w.round(), h.round()]
}

impl App {
    /// Paints the presenter console over the whole canvas.
    pub(super) fn paint_console(&mut self, l: &mut Canvas, w: usize, h: usize, e: f32) -> bool {
        let t = &DARK;
        let (aw, ah) = (w as f32 / e, h as f32 / e);
        l.rect(0., 0., w as f32, h as f32, BACKGROUND);
        let Some(p) = self.show.as_ref() else { return false };
        let (i, click, n, screen, separate) = (p.i, p.click, p.order.len(), p.screen, p.separate);
        let k = p.order.get(i).copied();
        let next = p.order.get(i + 1).copied();
        let (is_paused, elapsed) = (p.console.is_paused(), p.console.elapsed());
        let notes_size = p.console.size;
        let pen = p.extra.ink.tool.is_some_and(|t| t != super::slides::ink::Tool::Eraser);
        let laser = p.laser;
        let typed = p.number.clone();
        let Some((sw, sh)) = self.show_size() else { return false };
        // The notes of another slide begin at their first line.
        if let Some(p) = self.show.as_mut().filter(|p| p.console.noted != i) {
            (p.console.noted, p.console.notes_scroll) = (i, 0.);
        }
        let steps = k.map_or(0, |k| self.show_steps(k));
        let mut o = vec![];

        // Top: where we are, the timer and the clock.
        o.push(Command::Rect { x: 0., y: 0., w: aw, h: TOP_HEIGHT, color: PANEL });
        let place = match (k, screen) {
            (None, _) => "Fin de la presentación".to_string(),
            (Some(_), Some(0)) => trf!("Diapositiva {} de {} · pantalla negra", i + 1, n),
            (Some(_), Some(_)) => trf!("Diapositiva {} de {} · pantalla blanca", i + 1, n),
            (Some(_), None) if steps > 0 => trf!("Diapositiva {} de {} · clic {} de {}", i + 1, n, click, steps),
            (Some(_), None) => trf!("Diapositiva {} de {}", i + 1, n),
        };
        // The number being typed to jump to its slide.
        let place = if typed.is_empty() { place } else { trf!("Ir a la diapositiva {}", typed) };
        self.clipped(&mut o, &place, 16., TOP_HEIGHT / 2., (aw * 0.33).max(40.), 18., TEXT);
        let stopwatch = clock(elapsed);
        let cw = self.width(&stopwatch, 30., false);
        let cx = aw / 2. - cw / 2. - 60.;
        self.label(&mut o, &stopwatch, cx, TOP_HEIGHT / 2., 30., if is_paused { 0xE8C46A } else { TEXT }, false);
        let mut bx = cx + cw + 14.;
        bx += self.button(&mut o, if is_paused { "Seguir" } else { "Pausa" }, bx, 12., 32., Action::Impress(Op::SlideShow(ShowCmd::Pause)), t) + 4.;
        self.button(&mut o, "Reiniciar", bx, 12., 32., Action::Impress(Op::SlideShow(ShowCmd::Restart)), t);
        let (hh, mm) = local_time();
        let time = format!("{hh:02}:{mm:02}");
        let hw = self.width(&time, 24., false);
        self.label(&mut o, &time, aw - hw - 18., TOP_HEIGHT / 2., 24., MUTED, false);

        // Bottom: the strip of slides, and the buttons above it.
        let strip_height = (ah * 0.17).clamp(80., 150.);
        let strip = [0., ah - strip_height, aw, strip_height];
        let buttons_y = strip[1] - BUTTONS_HEIGHT;
        o.push(Command::Rect { x: 0., y: buttons_y, w: aw, h: BUTTONS_HEIGHT + strip_height, color: PANEL });
        o.push(Command::Rect { x: 0., y: strip[1], w: aw, h: 1., color: t.line });
        let mut x = 12.;
        let black = screen == Some(0);
        let mut v: Vec<(&str, ShowCmd)> = vec![("◀  Anterior", ShowCmd::Previous), ("Siguiente  ▶", ShowCmd::Next), (if black { "Volver de negro" } else { "Pantalla negra" }, ShowCmd::Black), (if pen { "✓ Pluma" } else { "Pluma" }, ShowCmd::Pen(super::slides::ink::PenCmd::Tool(super::slides::ink::Tool::Pen))), (if laser { "✓ Láser" } else { "Láser" }, ShowCmd::Laser), ("A−", ShowCmd::Char(-1)), ("A+", ShowCmd::Char(1))];
        v.push(if separate { ("Cambiar pantallas", ShowCmd::Change) } else { ("Ver la presentación (C)", ShowCmd::Console) });
        v.push(("Terminar", ShowCmd::Finish));
        for (s, m) in v {
            x += self.button(&mut o, s, x, buttons_y + 7., 32., Action::Impress(Op::SlideShow(m)), t) + 6.;
        }

        // Middle: the current slide, the next one and the notes.
        let middle = [16., TOP_HEIGHT + 30., aw - 32., (buttons_y - TOP_HEIGHT - 46.).max(10.)];
        let left = [middle[0], middle[1], (middle[2] * 0.6).round(), middle[3]];
        let right_x = left[0] + left[2] + 24.;
        let right = [right_x, middle[1], (middle[0] + middle[2] - right_x).max(10.), middle[3]];
        let current_box = fit(left, sw, sh);
        let next_height = (right[3] * 0.42).max(10.);
        let (nw, nh) = next.and_then(|k| Some(self.show_view()?.size_of(k))).unwrap_or((sw, sh));
        let next_box = fit([right[0], right[1], right[2], next_height], nw, nh);
        let next_box = [right[0], next_box[1], next_box[2], next_box[3]];
        self.label(&mut o, "Actual", current_box[0], middle[1] - 14., 14., MUTED, false);
        self.label(&mut o, if next.is_some() { "Siguiente" } else { "Siguiente: fin de la presentación" }, next_box[0], middle[1] - 14., 14., MUTED, false);
        let notes_y = next_box[1] + next_box[3] + 34.;
        let notes = [right[0], notes_y, right[2], (right[1] + right[3] - notes_y).max(0.)];
        self.label(&mut o, "Notas", notes[0], notes_y - 14., 14., MUTED, false);
        self.painter.paint(l, &o, e, 0., 0.);
        o.clear();

        // Slide images, drawn again only when they change.
        let px = |c: Rect| ((c[2] * e).round().max(1.) as usize, (c[3] * e).round().max(1.) as usize);
        if let Some(k) = k {
            let show = self.show_view().map_or(0, |v| v.show(k));
            let (wp, hp) = px(current_box);
            let key = (k, click, show, wp, hp);
            let filmed = self.console_film(k, key);
            if !filmed && self.show.as_ref().and_then(|p| p.console.current.as_ref()).is_none_or(|c| c.0 != key) {
                let mut m = self.show_page(k, click).map(|g| Map::from_page(&g, wp, hp, 0xFFFFFF, &mut self.painter));
                if let Some(m) = &mut m {
                    self.ink_on_map(k, m);
                }
                if let (Some(p), Some(m)) = (self.show.as_mut(), m) {
                    p.console.current = Some((key, m));
                }
            }
            if let Some((_, m)) = self.show.as_ref().and_then(|p| p.console.current.as_ref()) {
                l.dump((current_box[0] * e).round() as i32, (current_box[1] * e).round() as i32, m.w, m.h, &m.px);
            }
            if let Some(p) = self.show.as_mut() {
                p.console.slide = current_box;
            }
            if let Some(p) = self.show.as_ref().filter(|_| filmed) {
                o.extend(p.extra.ink.on(k).iter().map(|t| super::slides::ink::figure(t, current_box[2] / sw.max(1.), current_box[0], current_box[1])));
            }
            if let Some(t) = self.show.as_ref().and_then(|p| p.extra.ink.current(true)) {
                o.push(super::slides::ink::figure(t, current_box[2] / sw.max(1.), current_box[0], current_box[1]));
            }
            if filmed {
                self.console_film_bar(l, current_box, (sw, sh), e);
            }
            if screen.is_some() {
                l.overlay(current_box[0] * e, current_box[1] * e, current_box[2] * e, current_box[3] * e, screen.unwrap_or(0), 0.75);
            }
        }
        match next {
            Some(k2) => {
                let show = self.show_view().map_or(0, |v| v.show(k2));
                let (wp, hp) = px(next_box);
                let key = (k2, 0, show, wp, hp);
                if self.show.as_ref().and_then(|p| p.console.next.as_ref()).is_none_or(|c| c.0 != key) {
                    let f = &mut self.fonts;
                    let id = self.show.as_ref().map_or(0, |p| p.tab_id());
                    let g = match self.tabs.iter_mut().find(|x| x.id == id).map(|p| &mut p.view) {
                        Some(View::Slides(v)) => v.page(k2, f),
                        _ => None,
                    };
                    let m = g.map(|g| Map::from_page(&g, wp, hp, 0xFFFFFF, &mut self.painter));
                    if let (Some(p), Some(m)) = (self.show.as_mut(), m) {
                        p.console.next = Some((key, m));
                    }
                }
                if let Some((_, m)) = self.show.as_ref().and_then(|p| p.console.next.as_ref()) {
                    l.dump((next_box[0] * e).round() as i32, (next_box[1] * e).round() as i32, m.w, m.h, &m.px);
                }
            }
            None => l.rect(next_box[0] * e, next_box[1] * e, next_box[2] * e, next_box[3] * e, 0),
        }
        for c in [current_box, next_box] {
            o.extend(render::frame(c[0] - 1., c[1] - 1., c[2] + 2., c[3] + 2., 1., t.line));
        }

        // Speaker notes, wrapped to the column, at the chosen size.
        let text = k.and_then(|k| self.show_view().map(|v| v.rich_notes_of(k))).filter(|n| !n.text.trim().is_empty());
        o.push(Command::Rect { x: notes[0], y: notes[1], w: notes[2], h: notes[3], color: PANEL });
        let rich = text.map(|n| super::impress::rich::layout(&mut self.fonts, &n, "Carlito", (notes[2] - 24.).max(20.), notes_size));
        let (step, rows) = rich.as_ref().map_or((notes_size, 0), |r| (r.step, r.len()));
        let fit = ((notes[3] - 16.) / step).floor().max(0.);
        let excess = (rows as f32 - fit).max(0.) * step;
        let scroll_off = self.show.as_ref().map_or(0., |p| p.console.notes_scroll).min(excess);
        if let Some(p) = self.show.as_mut() {
            p.console.notes_scroll = scroll_off;
            p.console.notes = notes;
        }
        o.push(Command::Clip { x: notes[0], y: notes[1], w: notes[2], h: notes[3] });
        match &rich {
            None => _ = self.label(&mut o, "Esta diapositiva no tiene notas", notes[0] + 12., notes[1] + 22., 15., MUTED, false),
            Some(r) => {
                let first = (scroll_off / step).floor() as usize;
                let last = (first + (notes[3] / step).ceil() as usize + 2).min(rows);
                r.paint(&mut o, notes[0] + 12., notes[1] + 10. - scroll_off, TEXT, first..last);
            }
        }
        o.push(Command::EndClip);
        // Notes that go on beyond their box say so.
        if excess > 0. && notes[3] > 0. {
            let bar = (notes[3] * notes[3] / (notes[3] + excess)).max(24.).min(notes[3]);
            o.push(Command::Rect { x: notes[0] + notes[2] - 5., y: notes[1] + (notes[3] - bar) * scroll_off / excess, w: 4., h: bar, color: MUTED });
        }
        self.painter.paint(l, &o, e, 0., 0.);
        o.clear();

        // The strip: every slide of the show, numbered, the current one marked.
        self.console_strip(l, &mut o, strip, e);
        self.painter.paint(l, &o, e, 0., 0.);
        true
    }
    fn console_strip(&mut self, l: &mut Canvas, o: &mut Vec<Command>, strip: Rect, e: f32) {
        let Some(p) = self.show.as_ref() else { return };
        let (order, i) = (p.order.clone(), p.i);
        // Cells like the first slide, whichever is shown.
        let Some((sw, sh)) = order.first().copied().and_then(|k| Some(self.show_view()?.size_of(k))) else { return };
        let mh = (strip[3] - 34.).max(10.);
        let mw = (mh * sw / sh.max(1.)).round();
        let step = mw + 14.;
        let total = 14. + order.len() as f32 * step;
        let (wp, hp) = ((mw * e).round().max(1.) as usize, (mh * e).round().max(1.) as usize);
        let Some(p) = self.show.as_mut() else { return };
        let c = &mut p.console;
        c.strip = strip;
        if c.mini_px != (wp, hp) {
            c.thumbnails.clear();
            c.mini_px = (wp, hp);
        }
        // The current slide scrolls into view when it changes.
        if c.seen != i {
            c.seen = i;
            let x = 14. + i as f32 * step;
            if x < c.scroll_off {
                c.scroll_off = x - 14.;
            } else if x + step > c.scroll_off + strip[2] {
                c.scroll_off = x + step - strip[2] + 14.;
            }
        }
        c.scroll_off = c.scroll_off.min((total - strip[2]).max(0.)).max(0.);
        let scroll_off = c.scroll_off;
        let first_line = ((scroll_off - 14.) / step).floor().max(0.) as usize;
        l.push_clip(strip[0] * e, strip[1] * e, strip[2] * e, strip[3] * e);
        for (n, k) in order.iter().enumerate().skip(first_line) {
            let x = strip[0] + 14. + n as f32 * step - scroll_off;
            if x > strip[0] + strip[2] {
                break;
            }
            let y = strip[1] + 8.;
            let show = self.show_view().map_or(0, |v| v.show(*k));
            let size = self.show_view().map_or((sw, sh), |v| v.size_of(*k));
            let [tx, ty, tw, th] = super::impress::page_sizes::within([x, y, mw, mh], size);
            let any = self.show.as_ref().is_some_and(|p| p.console.thumbnails.contains_key(&(*k, show)));
            if !any {
                let f = &mut self.fonts;
                let id = self.show.as_ref().map_or(0, |p| p.tab_id());
                let g = match self.tabs.iter_mut().find(|x| x.id == id).map(|p| &mut p.view) {
                    Some(View::Slides(v)) => v.page(*k, f),
                    _ => None,
                };
                if let (Some(g), Some(_)) = (g, self.show.as_ref()) {
                    let (wp, hp) = ((tw * e).round().max(1.) as usize, (th * e).round().max(1.) as usize);
                    let m = Map::from_page(&g, wp, hp, 0xFFFFFF, &mut self.painter);
                    if let Some(p) = self.show.as_mut() {
                        if p.console.thumbnails.len() > MAX_THUMBNAILS {
                            p.console.thumbnails.clear();
                        }
                        p.console.thumbnails.insert((*k, show), m);
                    }
                }
            }
            if n == i {
                l.rect((x - 3.) * e, (y - 3.) * e, (mw + 6.) * e, (mh + 6.) * e, ACCENT);
            }
            if let Some(m) = self.show.as_ref().and_then(|p| p.console.thumbnails.get(&(*k, show))) {
                l.dump((tx * e).round() as i32, (ty * e).round() as i32, m.w, m.h, &m.px);
            }
            let c = [x, y, mw, mh + 22.];
            self.areas.push((c, Action::Impress(Op::SlideShow(ShowCmd::GoTo(n as u32)))));
            self.label(o, &(k + 1).to_string(), x + mw / 2., y + mh + 13., 13., if n == i { ACCENT } else { MUTED }, true);
        }
        l.pop_clip();
    }
    /// A click in the console: its buttons and thumbnails.
    pub(super) fn console_click(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        self.mouse = (x, y);
        if self.ink_press(x, y, true) {
            return None;
        }
        if let Some(Action::Impress(o @ Op::SlideShow(_))) = self.area(x, y) {
            return self.show_op(o);
        }
        // On the slide in view, the same as on the show: its clips, its buttons or the next step.
        let (x, y) = self.console_to_show(x, y)?;
        self.show_click(x, y)
    }
    /// Where a point of the slide in the console is in the show. Not while the show asks something.
    pub(super) fn console_to_show(&mut self, x: f32, y: f32) -> Option<(f32, f32)> {
        let p = self.show.as_ref()?;
        let (c, (w, h)) = (p.console.slide, p.size);
        if !inside(c, x, y) || w <= 0. || p.asks() {
            return None;
        }
        let k = *p.order.get(p.i)?;
        let (sw, sh) = self.show_view()?.size_of(k);
        let s = (w / sw.max(1.)).min(h / sh.max(1.));
        Some(((w - sw * s) / 2. + (x - c[0]) / c[2] * sw * s, (h - sh * s) / 2. + (y - c[1]) / c[3] * sh * s))
    }
    /// The wheel in the console: the strip or the notes scroll; elsewhere it moves the show.
    pub(super) fn console_wheel(&mut self, dy: f64) {
        let (x, y) = self.mouse;
        let Some(p) = self.show.as_mut() else { return };
        let c = &mut p.console;
        if inside(c.strip, x, y) {
            c.scroll(true, dy as f32);
        } else if inside(c.notes, x, y) {
            c.scroll(false, dy as f32);
        } else {
            self.show_wheel(dy);
        }
    }
}

#[cfg(test)]
#[path = "console_tests.rs"]
mod tests;
