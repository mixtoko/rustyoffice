//! Formatting marks: ends of paragraph and of line, spaces, tabs and page breaks. They are only
//! drawn over the pages on screen: the layout, printing and the PDF know nothing about them.
use super::*;
use render::Dash;

const COLOR: u32 = 0x2A7AC0;

fn line(o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), thickness: f32) {
    o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color: COLOR, dash: Dash::Solid });
}
/// ¶, from `x` and on this baseline, for this font size.
fn pilcrow(o: &mut Vec<Command>, x: f32, base: f32, s: f32) {
    let (top, w) = (base - s * 0.62, s * 0.05);
    let (r, a, b) = (s * 0.17, x + s * 0.24, x + s * 0.38);
    // The bowl, to the left of the first stem.
    let points = (0..=10).map(|i| (i as f32 / 10. + 0.5) * std::f32::consts::PI).map(|t| (a + r * t.cos(), top + r - r * t.sin())).collect();
    o.push(Command::Polygon { points, color: COLOR });
    for x in [a, b] {
        line(o, (x, top), (x, base + s * 0.12), w);
    }
    line(o, (a, top + w / 2.), (b + w / 2., top + w / 2.), w);
}
fn arrow(o: &mut Vec<Command>, from: (f32, f32), to: (f32, f32), s: f32) {
    let h = s * 0.14 * (to.0 - from.0).signum();
    line(o, from, to, s * 0.05);
    line(o, (to.0 - h, to.1 - h.abs()), to, s * 0.05);
    line(o, (to.0 - h, to.1 + h.abs()), to, s * 0.05);
}

/// A sign in the lower corner of the boxes whose text does not fit in them, of the same size on screen
/// at any zoom.
pub(super) fn spills(g: &Page, k: f32, o: &mut Vec<Command>) {
    for b in g.objects.iter().filter(|b| b.spills) {
        let [x, y, w, h] = b.bbox;
        let s = (9. / k.max(0.01)).min(w / 2.).min(h.max(4.));
        let (right, low) = (x + w - s * 0.3, y + h - s * 0.2);
        let points = [(right - s, low - s * 0.7), (right, low - s * 0.7), (right - s / 2., low)];
        o.push(Command::Polygon { points: points.map(|p| b.seen(p.0, p.1)).to_vec(), color: 0xC9211E });
    }
}

/// Marks of the texts of a page between two heights of it.
pub(super) fn paint(g: &Page, seen: (f32, f32), o: &mut Vec<Command>) {
    for t in g.texts.iter().filter(|t| t.turn == 0 && (t.angle != layout::Angle::NONE || t.y <= seen.1 && t.y + t.h >= seen.0)) {
        let from = o.len();
        let s = t.size;
        let (base, end) = (t.y + t.h - s * 0.25, t.x + t.w);
        let middle = base - s * 0.24;
        for (i, c) in t.shape.text.char_indices() {
            let hard = c == '\u{a0}' || c == '\u{202f}';
            if c != ' ' && !hard {
                continue;
            }
            let (a, b) = (t.x + edit::x_of(t, i), t.x + edit::x_of(t, i + c.len_utf8()));
            // A justified space is wider than its glyph: the dot goes in the middle of what is seen.
            let b = if i + c.len_utf8() == t.shape.text.len() { b.max(end) } else { b };
            let (x, r) = ((a + b) / 2., s * 0.045);
            if hard {
                o.extend(render::frame(x - r * 1.5, base - s * 0.6, r * 3., r * 3., s * 0.035, COLOR));
            } else {
                o.push(Command::Rect { x: x - r, y: middle - r, w: r * 2., h: r * 2., color: COLOR });
            }
        }
        if t.source.brk {
            let x = end + if t.following == After::Paragraph { s * 0.8 } else { s * 0.2 };
            o.push(Command::Line { x0: x, y0: middle, x1: x + s * 8., y1: middle, thickness: s * 0.05, color: COLOR, dash: Dash::Dashed });
        }
        match t.following {
            After::Nothing => {}
            After::Tab => {
                let gap = (t.w * 0.15).min(s * 0.15);
                arrow(o, ((end - gap - s * 1.2).max(t.x + gap), middle), (end - gap, middle), s);
            }
            After::Paragraph => pilcrow(o, end + s * 0.05, base, s),
            After::Line if t.source.brk => {}
            After::Line => {
                let x = end + s * 0.6;
                line(o, (x, base - s * 0.55), (x, base - s * 0.15), s * 0.05);
                arrow(o, (x, base - s * 0.15), (end + s * 0.12, base - s * 0.15), s);
            }
        }
        if t.angle != layout::Angle::NONE {
            o[from..].iter_mut().for_each(|c| *c = t.over(c.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_text_shows() {
        let mut f = render::Fonts::default();
        let face = f.find("Carlito", false, false);
        let mut g = Page { width: 300., height: 300., ..Default::default() };
        let mut x = 0.;
        for (s, following, brk) in [("uno dos", After::Nothing, false), ("", After::Tab, false), ("\u{a0}", After::Line, false), ("", After::Paragraph, true)] {
            let shape = f.shape_text(&face, s);
            let w = if s.is_empty() { 20. } else { shape.width * 10. };
            g.texts.push(PageText { turn: 0, angle: layout::Angle::NONE, x, y: 10., w, h: 12., size: 10., shape, following, source: layout::SourcePos { brk, ..Default::default() } });
            x += w;
        }
        let mut o = vec![];
        paint(&g, (0., 300.), &mut o);
        let count = |f: &dyn Fn(&Command) -> bool| o.iter().filter(|c| f(c)).count();
        assert_eq!(count(&|c| matches!(c, Command::Rect { .. })), 1);
        assert_eq!(count(&|c| matches!(c, Command::Polygon { .. })), 1);
        assert_eq!(count(&|c| matches!(c, Command::Line { dash: Dash::Dashed, .. })), 1);
        // The box of the hard space, two arrows with the hook of one, and the stems.
        assert_eq!(count(&|c| matches!(c, Command::Line { dash: Dash::Solid, .. })), 4 + 3 + 4 + 3);
        // Off the screen nothing is drawn.
        o.clear();
        paint(&g, (100., 300.), &mut o);
        assert!(o.is_empty());
    }
}
