//! Outline margin: group lines, +/− buttons and level buttons beside the headers.
//! Only the groups that touch the visible rows and columns are drawn.
use super::*;

/// What a margin button does: show up to a level, or fold or unfold one group by its summary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OutlineButton {
    Level(bool, u8),
    Group(bool, u32),
}

/// Size of one level in the margin.
fn step(z: f32) -> f32 {
    (15. * z.max(0.7)).round()
}

/// Width of the row margin and height of the column margin.
pub(super) fn margin(h: &Sheet, z: f32) -> (f32, f32) {
    let m = |n: u8| if n == 0 { 0. } else { step(z) * (n as f32 + 1.) + 2. };
    (m(h.outline.rows.maximum()), m(h.outline.columns.maximum()))
}

impl SheetView {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_outline(&mut self, h: &Sheet, g: &Geo, vf: [&Spans; 2], vc: [&Spans; 2], x_of: &dyn Fn(bool, f64) -> f32, y_of: &dyn Fn(bool, f64) -> f32, f: &mut Fonts, o: &mut Vec<Command>, t: &Theme) {
        self.outline_buttons.clear();
        let (mf, mc) = g.margin;
        if mf == 0. && mc == 0. {
            return;
        }
        let [ax, ay, aw, ah] = self.area;
        let (cw, ch) = g.header;
        let b = step(g.z);
        let px = 1. / self.e;
        let face = f.find("Carlito", false, false);
        let size = 11. * g.z.max(0.7);
        let mut button = |o: &mut Vec<Command>, c: Rect, s: &str, what: OutlineButton, buttons: &mut Vec<(Rect, OutlineButton)>| {
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
            o.extend(frame(c[0], c[1], c[2], c[3], px, t.muted));
            let shape = f.shape_text(&face, s);
            let an = shape.width * size;
            o.push(Command::Text { x: c[0] + (c[2] - an) / 2., y: c[1] + c[3] / 2. + face.x_height * size * 0.55, size, color: t.text, shape, rotation: 0. });
            buttons.push((c, what));
        };
        let mut buttons = vec![];
        for rows in [true, false] {
            let e = &h.outline;
            let max = e.axis(rows).maximum();
            if max == 0 {
                continue;
            }
            // Level buttons in the corner.
            for n in 1..=max + 1 {
                let k = (n - 1) as f32 * b + 2.;
                let c = if rows { [ax + k, ay + mc + (ch - mc - b) / 2. + 1., b - 3., b - 3.] } else { [ax + mf + (cw - mf - b) / 2. + 1., ay + k, b - 3., b - 3.] };
                button(o, c, &n.to_string(), OutlineButton::Level(rows, n), &mut buttons);
            }
            for k in [0, 1] {
                let fixed_layout = k == 0;
                let v = if rows { vf[k] } else { vc[k] };
                let (Some(first_line), Some(last)) = (v.first(), v.last()) else { continue };
                // The band of the margin for this zone.
                let area = if rows {
                    let (y, hh) = if fixed_layout { (ay + ch, g.fixed.1) } else { (ay + ch + g.fixed.1, ah - ch - g.fixed.1) };
                    [ax, y, mf, hh]
                } else {
                    let (x, w) = if fixed_layout { (ax + cw, g.fixed.0) } else { (ax + cw + g.fixed.0, aw - cw - g.fixed.0) };
                    [x, ay, w, mc]
                };
                o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
                let axis = if rows { &h.height } else { &h.width };
                let to_screen = |p: f64| if rows { y_of(fixed_layout, p) } else { x_of(fixed_layout, p) };
                // A summary just past the visible part still gets its button.
                let (from, until) = (first_line.0.saturating_sub(1), last.0 + 1);
                for n in 1..=max {
                    let center = (n - 1) as f32 * b + b / 2. + 2.;
                    for gr in e.axis(rows).groups(n, from, until) {
                        let (p0, p1) = (to_screen(axis.pos(gr.0)), to_screen(axis.pos(gr.1 + 1)));
                        let r = e.summary(rows, gr);
                        if p1 > p0 {
                            let (begin, end) = (p0 + 2., p1 - 2.);
                            if rows {
                                o.push(Command::Rect { x: ax + center, y: begin, w: px.max(1.), h: (end - begin).max(0.), color: t.muted });
                            } else {
                                o.push(Command::Rect { x: begin, y: ay + center, w: (end - begin).max(0.), h: px.max(1.), color: t.muted });
                            }
                        }
                        let Some(r) = r else { continue };
                        let (q0, q1) = (to_screen(axis.pos(r)), to_screen(axis.pos(r + 1)));
                        if q1 - q0 < 4. {
                            continue;
                        }
                        let middle = (q0 + q1) / 2.;
                        let side = (b - 4.).min(q1 - q0 - 2.);
                        let c = if rows { [ax + center - side / 2., middle - side / 2., side, side] } else { [middle - side / 2., ay + center - side / 2., side, side] };
                        if !inside(area, c[0] + c[2] / 2., c[1] + c[3] / 2.) {
                            continue;
                        }
                        let collapsed = e.collapsed(rows).contains(&r);
                        button(o, c, if collapsed { "+" } else { "−" }, OutlineButton::Group(rows, r), &mut buttons);
                    }
                }
                o.push(Command::EndClip);
            }
        }
        self.outline_buttons = buttons;
    }
}
