//! Slicers over the sheet: a title and a button for each value.
use super::*;
use render::Shape as Glyphs;
use spreadsheet::slicer_styles::{lighten, SlicerStyle};
use spreadsheet::slicers::{Entry, Layout, Slicer};
use spreadsheet::styles::{Dxf, Styles};

/// What is known of the slicers in view, and how far each one is scrolled.
#[derive(Default)]
pub struct Slicers {
    /// By sheet and object: their buttons, until something changes.
    entries: HashMap<(usize, usize), Arc<Vec<Entry>>>,
    /// First row in view, by name.
    first: HashMap<String, usize>,
}
impl Slicers {
    pub fn changed(&mut self) {
        self.entries.clear();
    }
}

/// Colours of a style: of the frame, and background and letters of the buttons that are chosen
/// or not, with data or without.
pub(super) struct Look {
    pub accent: u32,
    pub back: u32,
    pub title: u32,
    /// Behind the title, if it is not as the rest.
    head: Option<u32>,
    /// The frame and the line under the title.
    pub line: u32,
    on: (u32, u32),
    off: (u32, u32),
    on_empty: (u32, u32),
    off_empty: (u32, u32),
    /// Edges of the buttons that are chosen and of the rest.
    edges: (u32, u32),
}
/// The built-in styles, `SlicerStyleLight1` to `6`, `Dark1` to `6` and `Other1` and `2`, and those of the workbook.
pub(super) fn look(style: Option<&str>, styles: &Styles) -> Look {
    let s = style.unwrap_or("SlicerStyleLight1");
    if let Some(own) = styles.slicer_styles.iter().find(|x| x.name == s) {
        return own_look(own);
    }
    let n = s.bytes().last().filter(u8::is_ascii_digit).map_or(1, |b| (b - b'0') as usize).clamp(1, 6);
    let accent = if s.contains("Other") { if n == 1 { 0x808080 } else { 0x404040 } } else { styles.theme.colors[3 + n] };
    let (dark, grey) = (0x202020, 0x959595);
    let l = Look { accent, back: 0xFFFFFF, title: dark, head: None, line: lighten(accent, 0.4), on: (accent, 0xFFFFFF), off: (0xFFFFFF, dark), on_empty: (lighten(accent, 0.85), grey), off_empty: (0xFFFFFF, grey), edges: (lighten(accent, 0.3), 0xCCCCCC) };
    if s.contains("Dark") {
        Look { off: (lighten(accent, 0.6), dark), on_empty: (lighten(accent, 0.35), 0xF2F2F2), off_empty: (lighten(accent, 0.85), grey), ..l }
    } else {
        Look { on: (lighten(accent, 0.6), dark), ..l }
    }
}
/// One of the workbook. What it does not say is white, with dark letters and grey edges.
fn own_look(s: &SlicerStyle) -> Look {
    let of = |d: &Option<Dxf>, letters: u32| d.as_ref().map_or((0xFFFFFF, letters), |d| (d.fill.unwrap_or(0xFFFFFF), d.color.unwrap_or(letters)));
    let edge = |d: &Option<Dxf>| d.as_ref()?.border.as_ref().and_then(|b| b.left.or(b.up).or(b.bottom).or(b.right)).map(|s| s.1);
    let (back, letters) = of(&s.whole, 0x202020);
    let on = of(&s.on, 0x202020);
    let header = s.header.as_ref();
    Look {
        accent: if on.0 == 0xFFFFFF { on.1 } else { on.0 },
        back,
        title: header.and_then(|h| h.color).unwrap_or(letters),
        head: header.and_then(|h| h.fill),
        line: edge(&s.whole).or(edge(&s.header)).unwrap_or(0xCCCCCC),
        on,
        off: of(&s.off, letters),
        on_empty: of(&s.on_empty, 0x959595),
        off_empty: of(&s.off_empty, 0x959595),
        edges: (edge(&s.on).unwrap_or(0xCCCCCC), edge(&s.off).unwrap_or(0xCCCCCC)),
    }
}
pub(super) fn frame_of(k: &Look, [x, y, w, h]: Rect) -> impl Iterator<Item = Command> {
    frame(x, y, w, h, 1., k.line).into_iter()
}
/// A line of text in the middle of that box, cut at its end; to the right side with `right`.
#[allow(clippy::too_many_arguments)]
pub(super) fn write(f: &mut Fonts, o: &mut Vec<Command>, t: &str, c: Rect, bold: bool, color: u32, size: f32, right: bool) {
    let size = size.min(c[3]);
    let face = f.find("Carlito", bold, false);
    // What fits is plenty of a long value.
    let t = t.char_indices().nth(200).map_or(t, |(i, _)| &t[..i]);
    let shape: Arc<Glyphs> = f.shape_text(&face, t);
    let long = shape.width * size;
    let wide = long > c[2];
    if wide {
        o.push(Command::Clip { x: c[0], y: c[1], w: c[2], h: c[3] });
    }
    let x = if right && !wide { c[0] + c[2] - long } else { c[0] };
    o.push(Command::Text { x, y: c[1] + c[3] / 2. + size * 0.33, size, color, shape, rotation: 0. });
    if wide {
        o.push(Command::EndClip);
    }
}
/// A funnel with a cross, to show everything again.
pub(super) fn funnel(o: &mut Vec<Command>, c: Rect, filtered: bool, z: f32) {
    let (body, cross) = if filtered { (0x505050, 0xC42B1C) } else { (0xC0C0C0, 0xC0C0C0) };
    let at = |a: f32, b: f32| (c[0] + a * z, c[1] + b * z);
    o.push(Command::Polygon { points: vec![at(2., 4.), at(15., 4.), at(10., 10.), at(10., 16.), at(7., 14.), at(7., 10.)], color: body });
    for (a, b) in [((12., 11.), (18., 17.)), ((18., 11.), (12., 17.))] {
        let (d, v) = (0.9, if a.0 < b.0 { -0.9 } else { 0.9 });
        o.push(Command::Polygon { points: vec![at(a.0 + d, a.1 + v), at(b.0 + d, b.1 + v), at(b.0 - d, b.1 - v), at(a.0 - d, a.1 - v)], color: cross });
    }
}
/// The part of a box inside of another one.
pub(crate) fn cut(c: Rect, by: Rect) -> Option<Rect> {
    let (x, y) = (c[0].max(by[0]), c[1].max(by[1]));
    let r = [x, y, (c[0] + c[2]).min(by[0] + by[2]) - x, (c[1] + c[3]).min(by[1] + by[3]) - y];
    (r[2] > 0. && r[3] > 0.).then_some(r)
}

/// How a style looks: a title and a button of each kind, without texts.
pub fn sample(style: Option<&str>, styles: &Styles, columns: usize, [x, y, w, h]: Rect) -> Vec<Command> {
    let k = look(style, styles);
    let mut o = vec![Command::Rect { x, y, w, h, color: k.back }];
    if let Some(color) = k.head {
        o.push(Command::Rect { x, y, w, h: 28., color });
    }
    o.extend(frame_of(&k, [x, y, w, h]));
    let bar = |o: &mut Vec<Command>, c: Rect, color: u32, thick: f32| o.push(Command::Rect { x: c[0] + 8., y: c[1] + c[3] / 2. - thick / 2., w: (c[2] * 0.55).max(4.), h: thick, color });
    bar(&mut o, [x, y, w, 28.], k.title, 3.);
    o.push(Command::Rect { x: x + 6., y: y + 28., w: w - 12., h: 1., color: k.line });
    let columns = columns.clamp(1, 5);
    let (bw, bh) = ((w - 12. - 2. * (columns - 1) as f32) / columns as f32, 22.);
    let rows = ((h - 38.) / (bh + 2.)) as usize;
    let kinds = [(k.on, true), (k.off, false), (k.on, true), (k.off, false), (k.on_empty, true), (k.off_empty, false)];
    for n in 0..rows * columns {
        let ((back, color), on) = kinds[n * kinds.len() / (rows * columns)];
        let c = [x + 6. + (n % columns) as f32 * (bw + 2.), y + 34. + (n / columns) as f32 * (bh + 2.), bw, bh];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: back });
        o.extend(frame(c[0], c[1], c[2], c[3], 1., if on { k.edges.0 } else { k.edges.1 }));
        bar(&mut o, c, color, 2.);
    }
    o
}

/// Where the parts of a slicer that can be clicked are on screen.
pub struct Spots {
    pub buttons: Vec<(Rect, usize)>,
    /// To show everything, if something is hidden.
    pub clear: Option<Rect>,
    /// Halves of the scroll bar, above and below its handle.
    pub up: Option<Rect>,
    pub down: Option<Rect>,
}

struct Placed {
    layout: Layout,
    first: usize,
    entries: Arc<Vec<Entry>>,
}

impl SheetView {
    fn placed(&mut self, i: usize, s: &Slicer, [_, _, w, h]: Rect, z: f32) -> Placed {
        let entries = match self.slicers.entries.get(&(self.idx, i)) {
            Some(e) => e.clone(),
            None => {
                let e = self.workbook.slicer_entries(s).0;
                self.slicers.entries.insert((self.idx, i), e.clone());
                e
            }
        };
        let layout = s.layout((w / z) as f64, (h / z) as f64, entries.len());
        let first = self.slicers.first.get(&s.name).copied().unwrap_or(s.first / layout.columns).min(layout.last());
        Placed { layout, first, entries }
    }
    /// Handle of its scroll bar, if there is more than fits.
    fn slicer_bar(p: &Placed, [x, y, w, h]: Rect, z: f32) -> Option<(Rect, Rect)> {
        let l = &p.layout;
        if l.total <= l.rows {
            return None;
        }
        let (top, tall) = (y + (l.header as f32 + 6.) * z, (h - (l.header as f32 + 12.) * z).max(1.));
        let track = [x + w - 14. * z, top, 9. * z, tall];
        let size = (tall * l.rows as f32 / l.total as f32).max(12. * z).min(tall);
        let at = (tall - size) * p.first as f32 / l.last().max(1) as f32;
        Some((track, [track[0], top + at, track[2], size]))
    }
    /// The button that shows everything again.
    pub(super) fn slicer_clear([x, y, w, _]: Rect, z: f32) -> Rect {
        [x + w - 26. * z, y + 4. * z, 21. * z, 20. * z]
    }
    pub(super) fn draw_slicer(&mut self, i: usize, s: &Slicer, b: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        if s.time.is_some() {
            return self.draw_timeline(i, s, b, z, f, o);
        }
        let p = self.placed(i, s, b, z);
        let k = look(s.style.as_deref(), &self.workbook.styles);
        let [x, y, w, h] = b;
        o.push(Command::Rect { x, y, w, h, color: k.back });
        let head = p.layout.header as f32 * z;
        if let Some(color) = k.head.filter(|_| s.show_caption) {
            o.push(Command::Rect { x, y, w, h: head.min(h), color });
        }
        o.extend(frame_of(&k, b));
        o.push(Command::Clip { x, y, w, h });
        let text = |f: &mut Fonts, o: &mut Vec<Command>, t: &str, c: Rect, bold: bool, color: u32| write(f, o, t, c, bold, color, 14.67 * z, false);
        if s.show_caption {
            text(f, o, &s.caption, [x + 8. * z, y, w - 38. * z, head], true, k.title);
            o.push(Command::Rect { x: x + 6. * z, y: y + head, w: w - 12. * z, h: 1f32.max(z), color: k.line });
            funnel(o, Self::slicer_clear(b, z), p.entries.iter().any(|e| !e.selected), z);
        }
        let l = &p.layout;
        for n in (p.first * l.columns..p.entries.len().min((p.first + l.rows) * l.columns)).take(2000) {
            let Some(c) = l.place(n, p.first) else { continue };
            let c = [x + c[0] as f32 * z, y + c[1] as f32 * z, c[2] as f32 * z, c[3] as f32 * z];
            if c[1] > y + h {
                break;
            }
            let e = &p.entries[n];
            let (back, color) = match (e.selected, e.data) {
                (true, true) => k.on,
                (false, true) => k.off,
                (true, false) => k.on_empty,
                (false, false) => k.off_empty,
            };
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: back });
            o.extend(frame(c[0], c[1], c[2], c[3], 1., if e.selected { k.edges.0 } else { k.edges.1 }));
            let blank = spreadsheet::labels::label("(vacío)");
            text(f, o, if e.text.is_empty() { blank } else { &e.text }, [c[0] + 6. * z, c[1], c[2] - 8. * z, c[3]], false, color);
        }
        if let Some((track, handle)) = Self::slicer_bar(&p, b, z) {
            for (c, color) in [(track, 0xEFEFEF), (handle, 0xA6A6A6)] {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color });
            }
        }
        o.push(Command::EndClip);
    }
    /// The slicers in view, or the timelines: where each one is, and the part that is seen.
    pub(super) fn slicers_seen(&self, time: bool) -> Vec<(usize, Arc<Slicer>, Rect, Rect)> {
        let Some(h) = self.sheet() else { return vec![] };
        let body = self.body();
        self.bboxes
            .iter()
            .filter_map(|Placed(b, i, pane, _)| match &h.objects.get(*i)?.content {
                Content::Slicer(s) if s.time.is_some() == time => Some((*i, s.clone(), *b, cut(cut(*b, *pane)?, body)?)),
                _ => None,
            })
            .collect()
    }
    /// The slicers in view and what can be clicked of each one, where it is seen.
    pub fn slicer_spots(&mut self) -> Vec<(usize, Spots)> {
        let list = self.slicers_seen(false);
        let Some(z) = self.sheet().filter(|_| !list.is_empty()).map(|h| self.geo(&h).z) else { return vec![] };
        list.into_iter()
            .map(|(i, s, b, seen)| {
                let p = self.placed(i, &s, b, z);
                let l = &p.layout;
                let buttons = (p.first * l.columns..p.entries.len().min((p.first + l.rows) * l.columns))
                    .take(2000)
                    .filter_map(|n| {
                        let c = l.place(n, p.first)?;
                        Some((cut([b[0] + c[0] as f32 * z, b[1] + c[1] as f32 * z, c[2] as f32 * z, c[3] as f32 * z], seen).map(|c| self.seen(c))?, n))
                    })
                    .collect();
                let clear = (s.show_caption && p.entries.iter().any(|e| !e.selected)).then(|| Self::slicer_clear(b, z)).and_then(|c| cut(c, seen));
                let bar = Self::slicer_bar(&p, b, z);
                let up = bar.and_then(|(t, h)| cut([t[0], t[1], t[2], h[1] - t[1]], seen));
                let down = bar.and_then(|(t, h)| cut([t[0], h[1] + h[3], t[2], t[1] + t[3] - h[1] - h[3]], seen));
                let at = |c: Option<Rect>| c.map(|c| self.seen(c));
                (i, Spots { buttons, clear: at(clear), up: at(up), down: at(down) })
            })
            .collect()
    }
    /// Moves the buttons of a slicer some rows, or a whole view. `false` if there is no more.
    pub fn scroll_slicer(&mut self, i: usize, rows: isize, page: bool) -> bool {
        let Some((s, b, h)) = self.workbook.slicer(self.idx, i).cloned().zip(self.object_box(i)).zip(self.sheet()).map(|((s, b), h)| (s, b, h)) else { return false };
        if s.time.is_some() {
            self.scroll_timeline(i, rows, page);
            return true;
        }
        let z = self.geo(&h).z;
        let p = self.placed(i, &s, b, z);
        let step = if page { rows * p.layout.rows as isize } else { rows };
        let first = p.first.saturating_add_signed(step).min(p.layout.last());
        self.slicers.first.insert(s.name.clone(), first);
        first != p.first
    }
    /// The slicer under the mouse, if there is more of it than fits, or the timeline.
    pub fn slicer_under(&mut self, x: f32, y: f32) -> Option<usize> {
        let i = self.object_at(x, y)?;
        let s = self.workbook.slicer(self.idx, i)?.clone();
        let (b, h) = (self.object_box(i)?, self.sheet()?);
        let z = self.geo(&h).z;
        if s.time.is_some() {
            return Some(i);
        }
        let l = self.placed(i, &s, b, z).layout;
        (l.total > l.rows).then_some(i)
    }
}
