//! The check box of the panels.
use super::*;

impl App {
    /// Check box.
    pub(super) fn paint_check(&self, o: &mut Vec<Command>, q: Rect, on: bool, t: &Theme) {
        super::access::check(q, on, false);
        o.push(Command::Rect { x: q[0], y: q[1], w: 14., h: 14., color: if on { t.accent } else { t.field } });
        o.extend(render::frame(q[0], q[1], 14., 14., 1., if on { t.accent } else { t.muted }));
        if on {
            for (a, b) in [((3., 7.), (6., 10.)), ((6., 10.), (11., 4.))] {
                o.push(Command::Line { x0: q[0] + a.0, y0: q[1] + a.1, x1: q[0] + b.0, y1: q[1] + b.1, thickness: 1.6, color: 0xFFFFFF, dash: render::Dash::Solid });
            }
        }
    }
}
