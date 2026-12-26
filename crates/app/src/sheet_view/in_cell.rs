//! What a cell shows instead of its value: a checkbox, or a picture that is its content. And the backgrounds that
//! are not of one colour.
use super::*;
use spreadsheet::styles::{Fancy, Style};
use render::{Figure, Paint};

/// Side of the box in letters of its font, and what is left around it.
const SIDE: f32 = 0.95;
const AIR: f32 = 2.;

/// Where the box of a checkbox goes in its cell.
fn place_of_box(e: &Style, size: f32, b: Rect, z: f32, rtl: bool) -> Rect {
    let air = AIR * z;
    let s = (size * SIDE).min(b[2] - air).min(b[3] - air).max(1.);
    let side = match e.h {
        HAlign::Left => -1,
        HAlign::Right => 1,
        _ => 0,
    } * if rtl { -1 } else { 1 };
    let x = match side {
        -1 => b[0] + air + e.indent as f32 * 9. * z,
        1 => b[0] + b[2] - air - e.indent as f32 * 9. * z - s,
        _ => b[0] + (b[2] - s) / 2.,
    };
    let y = match e.v {
        VAlign::Top => b[1] + air,
        VAlign::Center => b[1] + (b[3] - s) / 2.,
        VAlign::Bottom => b[1] + b[3] - air - s,
    };
    [x, y, s, s]
}
fn draw_box(o: &mut Vec<Command>, [x, y, s, _]: Rect, color: u32, on: bool, px: f32) {
    let line = (s * 0.09).max(px);
    if on {
        o.push(Command::Rect { x, y, w: s, h: s, color });
        // White over dark, and the other way round.
        let light = (color >> 16 & 255) * 3 + (color >> 8 & 255) * 6 + (color & 255) > 1600;
        let tick = |a: (f32, f32), b: (f32, f32)| Command::Line { x0: x + a.0 * s, y0: y + a.1 * s, x1: x + b.0 * s, y1: y + b.1 * s, thickness: (s * 0.13).max(px), color: if light { 0 } else { 0xFFFFFF }, dash: Dash::Solid };
        o.extend([tick((0.2, 0.52), (0.43, 0.74)), tick((0.4, 0.74), (0.8, 0.28))]);
    } else {
        o.push(Command::Rect { x, y, w: s, h: s, color: 0xFFFFFF });
        for (x, y, w, h) in [(x, y, s, line), (x, y + s - line, s, line), (x, y, line, s), (x + s - line, y, line, s)] {
            o.push(Command::Rect { x, y, w, h, color });
        }
    }
}

impl SheetView {
    /// Draws the cell if it shows something else than its value.
    pub(super) fn in_cell(&self, h: &Sheet, c: &Cell, b: Rect, z: f32, color: Option<u32>, o: &mut Vec<Command>) -> bool {
        let l = &self.workbook;
        if h.show_formulas && c.formula {
            return false;
        }
        if c.kind == Kind::Error {
            let Some(p) = l.cell_picture(c) else { return false };
            let Some((w, high)) = render::canvas::image_size(&p.data).map(|s| (s.0 as f32, s.1 as f32)).filter(|s| s.0 > 0. && s.1 > 0.) else { return false };
            let air = 1. / self.e;
            let (bw, bh) = (b[2] - 3. * air, b[3] - 3. * air);
            if bw > 0. && bh > 0. {
                let k = (bw / w).min(bh / high);
                let (w, high) = (w * k, high * k);
                o.push(Command::Image { x: b[0] + air + (bw - w) / 2., y: b[1] + air + (bh - high) / 2., w, h: high, data: p.data.clone(), clip: [0.; 4] });
            }
            return true;
        }
        let e = l.styles.style(c.style);
        let Some(on) = e.checkbox.then(|| l.is_ticked(c)) else { return false };
        let fu = l.styles.font(e);
        let r = place_of_box(e, fu.size * 96. / 72. * z, b, z, h.rtl);
        let k = o.len();
        draw_box(o, r, color.or(fu.color).unwrap_or(0), on, 1. / self.e);
        if h.rtl {
            // The tick itself is not turned over.
            mirror::commands(&mut o[k..], r);
        }
        true
    }
    /// The checkbox under a point that can be ticked with a click: not one with a formula.
    pub fn checkbox_at(&self, x: f32, y: f32) -> Option<(u32, u32)> {
        if !self.workbook.styles.any_checkbox() || !self.over_cells(x, y) {
            return None;
        }
        let h = self.sheet()?;
        let (Some(f), Some(c)) = self.place(x, y)? else { return None };
        let r = h.merged_at(f, c).unwrap_or(Range::single(f, c));
        self.workbook.checkbox(self.idx, r.f0, r.c0)?;
        let cell = h.cell(r.f0, r.c0).filter(|c| !c.formula)?;
        let e = self.workbook.styles.style(cell.style);
        let z = self.geo(&h).z;
        let [bx, by, w, high] = place_of_box(e, self.workbook.styles.font(e).size * 96. / 72. * z, self.bbox_in(r, self.pane_at(x, y)), z, h.rtl);
        let near = 2.;
        inside([bx - near, by - near, w + 2. * near, high + 2. * near], x, y).then_some((r.f0, r.c0))
    }
}

/// Points of a pattern in its picture, in each direction.
const POINTS: f32 = 64.;
type Known = Vec<((&'static str, u32, u32), std::sync::Arc<Vec<u8>>)>;
/// The pictures of the last patterns drawn: the same ones always, so that they are read once.
fn pattern(kind: &'static str, front: u32, back: u32) -> Option<std::sync::Arc<Vec<u8>>> {
    const KEPT: usize = 64;
    thread_local! {
        static MADE: RefCell<Known> = const { RefCell::new(vec![]) };
    }
    let k = (kind, front, back);
    MADE.with_borrow_mut(|v| {
        if let Some(x) = v.iter().find(|x| x.0 == k) {
            return Some(x.1.clone());
        }
        let p = render::pattern::picture(kind, front, Some(back))?;
        if v.len() >= KEPT {
            v.remove(0);
        }
        v.push((k, p.clone()));
        Some(p)
    })
}
/// Paints a cell with a pattern or a gradient. `sheet` is where its first cell begins: the pattern goes on from a
/// cell to the next one. `false` if it is too small to be seen.
pub fn paint_fancy(o: &mut Vec<Command>, f: &Fancy, [x, y, w, h]: Rect, z: f32, sheet: (f32, f32)) -> bool {
    if w <= 0. || h <= 0. {
        return true;
    }
    let fill = match f {
        Fancy::Pattern { kind, front, back } => {
            let side = POINTS * z;
            let count = |len: f32| (len / side).ceil() + 1.;
            if z < 0.4 || count(w) * count(h) > 4_000. {
                return false;
            }
            let Some(data) = pattern(kind, *front, *back) else { return false };
            let first = |p: f32, from: f32| p - (p - from).rem_euclid(side);
            Paint::Tiled(Box::new(render::tiles::Tiled { data, clip: [0.; 4], m: [side, 0., 0., side, first(x, sheet.0), first(y, sheet.1)], count: [count(w) as u32, count(h) as u32], flips: [None; 2], alpha: 1., look: Default::default() }))
        }
        Fancy::Gradient { degrees, from, stops } => {
            let stops: Vec<_> = stops.iter().map(|s| (s.0, s.1, 1.)).collect();
            match from {
                Some(focus) => Paint::Rectangular { m: [w, 0., 0., h, x, y], focus: *focus, stops },
                None => {
                    let (sn, cs) = degrees.to_radians().sin_cos();
                    // From corner to corner, however it leans.
                    let half = (w * cs.abs() + h * sn.abs()) / 2.;
                    let (cx, cy) = (x + w / 2., y + h / 2.);
                    Paint::Linear { a: (cx - cs * half, cy - sn * half), b: (cx + cs * half, cy + sn * half), stops }
                }
            }
        }
    };
    let corners = vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    o.push(Command::Figure(Box::new(Figure { contours: vec![(corners, true)], fill: Some(fill), stroke: None })));
    true
}
