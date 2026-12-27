//! The looks that a shape or a picture of a slide is given at once: some in the ribbon, each drawn small, and
//! all of them in the list under it.
use super::*;
use crate::ui::impress::at_hand::{at_hand, AtHand};
use presentation::edit::quick_looks::{Extra, PICTURE_LOOKS, SHAPE_COLORS, SHAPE_LOOKS};

/// The looks of the pictures are after those of the shapes.
pub(in crate::ui) const PICTURES: u8 = 100;
/// Those in the ribbon, for the shapes and for the pictures.
const FIRST: [[u8; 8]; 2] = [[8, 1, 15, 22, 29, 36, 9, 10], [101, 102, 103, 105, 106, 108, 109, 110]];
/// The most that there are in view.
pub(super) const MOST: usize = 8;
/// The size of each one in the list, and how many side by side.
const CELL: [(f32, f32); 2] = [(52., 34.), (74., 56.)];
const ACROSS: [usize; 2] = [SHAPE_COLORS, 4];
const EDGE: f32 = 8.;

/// The colours of the theme, and what they were asked for.
#[derive(Default)]
pub(super) struct Colors {
    of: Option<(u64, Option<u64>)>,
    /// That of the text, the six accents and that of the paper.
    now: Option<[u32; 8]>,
}
fn number(pictures: bool) -> usize {
    if pictures { PICTURE_LOOKS.len() } else { SHAPE_LOOKS.len() * SHAPE_COLORS }
}
fn code(pictures: bool, k: usize) -> u8 {
    k as u8 + if pictures { PICTURES } else { 0 }
}
/// What one is called.
pub(in crate::ui) fn name(k: u8) -> String {
    if let Some(p) = k.checked_sub(PICTURES) {
        return PICTURE_LOOKS.get(p as usize).map_or(String::new(), |l| crate::lang::tr(l.name).to_string());
    }
    let (row, color) = (k as usize / SHAPE_COLORS, k as usize % SHAPE_COLORS);
    let Some(kind) = SHAPE_LOOKS.get(row) else { return String::new() };
    let kind = crate::lang::tr(kind);
    if color == 0 { format!("{kind} · {}", crate::lang::tr("Texto")) } else { format!("{kind} · {}", trf!("Énfasis {}", color)) }
}
pub(super) fn lay(v: &mut Vec<Button>, x: f32, n: u16, pictures: bool) -> f32 {
    let wide = if pictures { 66. } else { 52. };
    for i in 0..n {
        let c = [x + i as f32 * (wide + 4.), TOP + 9., wide, 50.];
        v.push(Button { c, look: Look::Quick(i), ..plain(at_hand(AtHand::Look(FIRST[pictures as usize][i as usize])), "") });
    }
    lay_more(v, x + n as f32 * (wide + 4.), at_hand(AtHand::Looks(pictures)), crate::lang::tr(if pictures { "Estilos de imagen" } else { "Estilos de forma" }))
}
fn mix(c: u32, with: u32, part: u32) -> u32 {
    [16, 8, 0].iter().map(|s| ((((c >> s) & 255) * part + ((with >> s) & 255) * (100 - part)) / 100) << s).sum()
}
/// A photo of a hill: with its outline, over the paper `behind`.
fn picture(o: &mut Vec<Command>, c: Rect, l: &presentation::edit::quick_looks::PictureLook, behind: u32) {
    let k = l.line.map_or(0., |x| (x.0 * 0.4).max(1.));
    let [x, y, w, h] = c;
    let shape = |g: f32| -> Vec<(f32, f32)> {
        let (x, y, w, h) = (x - g, y - g, w + 2. * g, h + 2. * g);
        let corner = |cx: f32, cy: f32, r: f32, a: f32| (0..=6).map(move |i| (a + i as f32 * 15.).to_radians().sin_cos()).map(move |(s, c)| (cx + r * c, cy + r * s));
        match l.outline.0 {
            "ellipse" => (0..40).map(|i| (i as f32 * 9f32).to_radians().sin_cos()).map(|(s, c)| (x + w / 2. + c * w / 2., y + h / 2. + s * h / 2.)).collect(),
            "roundRect" => {
                let r = 4. + g;
                corner(x + w - r, y + h - r, r, 0.).chain(corner(x + r, y + h - r, r, 90.)).chain(corner(x + r, y + r, r, 180.)).chain(corner(x + w - r, y + r, r, 270.)).collect()
            }
            "round2DiagRect" => {
                let r = 7. + g;
                corner(x + w - r, y + h - r, r, 0.).chain([(x, y + h)]).chain(corner(x + r, y + r, r, 180.)).chain([(x + w, y)]).collect()
            }
            _ => vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)],
        }
    };
    let moved = |g: f32, d: (f32, f32)| shape(g).into_iter().map(|p| (p.0 + d.0, p.1 + d.1)).collect::<Vec<_>>();
    if l.shadow.is_some() {
        for (g, part) in [(k + 1.5, 12), (k + 0.5, 26)] {
            o.push(Command::Polygon { points: moved(g, (1.5, 2.)), color: mix(0, behind, part) });
        }
    }
    if let Some((_, color)) = l.line {
        // White on white would not be seen.
        o.push(Command::Polygon { points: shape(k + 0.75), color: 0xB8BEC6 });
        o.push(Command::Polygon { points: shape(k), color });
    }
    let (sky, hill, sun) = (0x9CC7EA, 0x5B9A5B, 0xFFD966);
    let mut seen = |inset: f32, part: u32| {
        let edge = shape(-inset);
        o.push(Command::Polygon { points: edge.clone(), color: mix(sky, behind, part) });
        // The hill is what of the outline is under its slope.
        let slope = |px: f32| y + h * (0.72 - 0.28 * ((px - x) / w * std::f32::consts::PI).sin());
        let low: Vec<(f32, f32)> = edge.iter().map(|p| (p.0, p.1.max(slope(p.0)))).collect();
        let ground: Vec<(f32, f32)> = if edge.len() == 4 {
            let (a, b, bottom) = (x + inset, x + w - inset, y + h - inset);
            (0..=12).map(|i| a + (b - a) * i as f32 / 12.).map(|px| (px, slope(px))).chain([(b, bottom), (a, bottom)]).collect()
        } else {
            low
        };
        o.push(Command::Polygon { points: ground, color: mix(hill, behind, part) });
    };
    if let Extra::Soft(_) = l.extra {
        for (i, part) in [25, 50, 75, 100].into_iter().enumerate() {
            seen(i as f32 * 1.4, part);
        }
    } else {
        seen(0., 100);
    }
    let (sx, sy, r) = (x + w * 0.72, y + h * 0.27, h * 0.09);
    o.push(Command::Polygon { points: (0..12).map(|i| (i as f32 * 30f32).to_radians().sin_cos()).map(|(s, c)| (sx + r * c, sy + r * s)).collect(), color: sun });
    if l.extra == Extra::Mirror {
        for (i, part) in [45, 28, 12].into_iter().enumerate() {
            o.push(Command::Rect { x: x + 2., y: y + h + 1. + i as f32 * 2., w: w - 4., h: 2., color: mix(hill, behind, part) });
        }
    }
}

impl App {
    /// The colours for the samples, only when some are in view and something may have changed.
    pub(super) fn ask_look_colors(&mut self, l: &Laid) {
        if l.buttons.iter().any(|b| matches!(b.look, Look::Quick(_))) {
            self.quick_colors();
        }
    }
    fn quick_colors(&mut self) {
        let of = Some((self.tabs.get(self.current).map_or(0, |p| p.id), self.ribbon.version));
        if self.ribbon.quick.of == of && self.ribbon.quick.now.is_some() {
            return;
        }
        let now = self.slides().and_then(|v| {
            let i = v.current;
            Some(v.editor.as_mut()?.colors_and_fonts(i)?.0)
        });
        self.ribbon.quick = Colors { of, now: now.map(|c| [c[0], c[4], c[5], c[6], c[7], c[8], c[9], c[1]]) };
    }
    /// Look `k` as it is, in a box of its own.
    pub(super) fn paint_look_sample(&mut self, o: &mut Vec<Command>, k: u8, c: Rect, t: &Theme) {
        let colors = self.ribbon.quick.now.unwrap_or([0x000000, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000, 0x5B9BD5, 0x70AD47, 0xFFFFFF]);
        let paper = colors[7];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: paper });
        if let Some(l) = k.checked_sub(PICTURES).and_then(|p| PICTURE_LOOKS.get(p as usize)) {
            let (dx, dy) = (9., if l.extra == Extra::Mirror { 7. } else { 9. });
            return picture(o, [c[0] + dx, c[1] + dy, c[2] - 2. * dx, c[3] - 18.], l, paper);
        }
        let (row, one) = (k as usize / SHAPE_COLORS, colors[k as usize % SHAPE_COLORS]);
        let black = k as usize % SHAPE_COLORS == 0;
        let h = (c[3] - 14.).min(22.);
        let [x, y, w, h] = [c[0] + 7., c[1] + (c[3] - h) / 2., c[2] - 14., h];
        let light = mix(one, 0xFFFFFF, if black { 10 } else { 20 });
        let top = mix(one, 0xFFFFFF, if black { 65 } else { 80 });
        let low = if black { one } else { mix(one, 0, 75) };
        let (fill, line, letter) = match row {
            0 => (paper, Some((1.5, one)), colors[0]),
            1 => (one, Some((1., mix(one, 0, 75))), paper),
            2 => (light, Some((1., one)), colors[0]),
            3 => (one, Some((1.5, paper)), paper),
            _ => (one, None, paper),
        };
        if row == 3 || row == 5 {
            for (g, part) in [(2.5, 12), (1.5, 28)] {
                o.push(Command::Rect { x: x - g + 0.5, y: y - g + 1.5, w: w + 2. * g - 1., h: h + 2. * g - 0.5, color: mix(0, paper, part) });
            }
        }
        if row >= 4 {
            let n = 8;
            for i in 0..n {
                o.push(Command::Rect { x, y: y + h * i as f32 / n as f32, w, h: h / n as f32 + 0.2, color: mix(low, top, i as u32 * 100 / (n as u32 - 1)) });
            }
        } else {
            o.push(Command::Rect { x, y, w, h, color: fill });
        }
        if let Some((g, color)) = line {
            o.extend(render::frame(x, y, w, h, g, color));
        }
        let _ = t;
        self.raw_label(o, "Abc", x + w / 2., y + h / 2., 11., letter, true);
    }
    /// The list with all of them.
    pub(in crate::ui) fn quick_frame(&self, pictures: bool, (x, y): (f32, f32), (aw, ah): (f32, f32)) -> Rect {
        let ((cw, ch), across) = (CELL[pictures as usize], ACROSS[pictures as usize]);
        let (w, h) = (across as f32 * cw + 2. * EDGE, number(pictures).div_ceil(across) as f32 * ch + 2. * EDGE);
        [x.min(aw - w - 4.).max(2.), y.min(ah - h - 4.).max(2.), w, h]
    }
    pub(in crate::ui) fn paint_quick_list(&mut self, o: &mut Vec<Command>, pictures: bool, which: Option<usize>, c: Rect, t: &Theme) {
        self.quick_colors();
        let ((cw, ch), across) = (CELL[pictures as usize], ACROSS[pictures as usize]);
        self.areas.push((c, Action::MenuOff));
        for k in 0..number(pictures) {
            let q = [c[0] + EDGE + (k % across) as f32 * cw, c[1] + EDGE + (k / across) as f32 * ch, cw, ch];
            self.paint_look_sample(o, code(pictures, k), [q[0] + 2., q[1] + 2., q[2] - 4., q[3] - 4.], t);
            let over = inside(q, self.mouse.0, self.mouse.1);
            if over || which == Some(k) {
                o.extend(render::frame(q[0], q[1], q[2], q[3], 1.5, t.accent));
            }
            self.areas.push((q, at_hand(AtHand::Look(code(pictures, k)))));
        }
    }
    /// The arrows in that list, and the one chosen with Enter.
    pub(in crate::ui) fn quick_key(&mut self, pictures: bool, k: Key) -> Option<Action> {
        let (n, across) = (number(pictures), ACROSS[pictures as usize]);
        let m = self.menu.as_mut()?;
        m.which = match (m.which, k) {
            (Some(i), Key::Enter) => return Some(at_hand(AtHand::Look(code(pictures, i)))),
            (None, Key::Down | Key::Right | Key::Home) => Some(0),
            (None, Key::Up | Key::Left | Key::End) => Some(n - 1),
            (Some(i), Key::Left) => Some(i.saturating_sub(1)),
            (Some(i), Key::Right) => Some((i + 1).min(n - 1)),
            (Some(i), Key::Up) => Some(i.checked_sub(across).unwrap_or(i)),
            (Some(i), Key::Down) => Some(if i + across < n { i + across } else { i }),
            (w, _) => w,
        };
        None
    }
}
