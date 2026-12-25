//! The styles and the colours of the chosen chart in the ribbon, each one drawn.
use super::*;
use ooxml::chart::{looks, AxisLine};
use ooxml::theme::Color;

/// The colours of the document of the chosen chart, and which style and which palette it has.
pub(in crate::ui) struct Dress {
    pub accents: Vec<Color>,
    pub style: Option<usize>,
    pub palette: Option<usize>,
}
pub(super) const STYLES: Action = Action::Ribbon(Op::Chart(dialog::OfChart::Styles));
pub(super) const PALETTES: Action = Action::Ribbon(Op::Chart(dialog::OfChart::Palettes));

/// Room for `n` styles, or for twice as many palettes, one over another.
pub(super) fn lay(v: &mut Vec<Button>, x: f32, n: u16, menu: Action) -> f32 {
    use dialog::OfChart::{Palette, Style};
    let name = crate::lang::tr(if menu == STYLES { "Estilos de gráfico" } else { "Colores del gráfico" });
    let wide = if menu == STYLES { 70. } else { 58. };
    if menu == STYLES {
        for i in 0..n.min(looks::STYLES.len() as u16) {
            let c = [x + i as f32 * (wide + 3.), TOP + (BIG - 58.) / 2., wide, 58.];
            v.push(Button { c, look: Look::ChartStyle(i), ..plain(ribbon(Op::Chart(Style(i as u8))), crate::lang::tr(looks::STYLES[i as usize])) });
        }
    } else {
        for i in 0..(n * 2).min(looks::PALETTES.len() as u16) {
            let c = [x + (i % n) as f32 * (wide + 3.), TOP + 3. + (i / n) as f32 * 35., wide, 31.];
            v.push(Button { c, look: Look::ChartColors(i), ..plain(ribbon(Op::Chart(Palette(i as u8))), crate::lang::tr(looks::PALETTES[i as usize])) });
        }
    }
    lay_more(v, x + n as f32 * (wide + 3.), menu, name)
}
/// What a style does, in small: the background, the lines and some columns.
pub(super) fn sketch(o: &mut Vec<Command>, s: &looks::Style, colors: &[Color; 6], [x, y, w, h]: Rect) {
    let mut fill = |[x, y, w, h]: Rect, color| o.push(Command::Rect { x, y, w, h, color });
    let paper = if let AxisLine::Color(c) = s.area.fill { c } else { 0xFFFFFF };
    fill([x, y, w, h], paper);
    let plot = [x + 9., y + 11., w - 15., h - 19.];
    if let AxisLine::Color(c) = s.wall.fill {
        fill(plot, c);
    }
    // Its title and the texts of its axes.
    fill([x + w * 0.3, y + 5., w * 0.4, 2.], s.letters);
    for k in 0..3 {
        fill([x + 4., plot[1] + plot[3] * k as f32 / 3., 3., 1.], s.letters);
        fill([plot[0] + plot[2] * (0.1 + k as f32 / 3.), y + h - 5., plot[2] * 0.16, 1.5], s.letters);
    }
    if let Some(c) = s.grid[0] {
        (0..3).for_each(|k| fill([plot[0], plot[1] + plot[3] * k as f32 / 3., plot[2], 1.], c));
    }
    if let Some(c) = s.grid[1] {
        (0..4).for_each(|k| fill([plot[0] + plot[2] * k as f32 / 3., plot[1], 1., plot[3]], c));
    }
    for (k, tall) in [[0.55, 0.8], [0.9, 0.45], [0.7, 0.62]].iter().enumerate() {
        for (j, t) in tall.iter().enumerate() {
            let high = plot[3] * t;
            fill([plot[0] + plot[2] * (0.06 + k as f32 / 3. + j as f32 * 0.115), plot[1] + plot[3] - high, plot[2] * 0.105, high], colors[j]);
        }
    }
    fill([plot[0], plot[1] + plot[3], plot[2], 1.], s.letters);
}
pub(super) fn stripes(o: &mut Vec<Command>, colors: &[Color; 6], [x, y, w, h]: Rect) {
    let each = (w - 8.) / 6.;
    for (i, color) in colors.iter().enumerate() {
        o.push(Command::Rect { x: x + 4. + i as f32 * each, y: y + 6., w: each, h: h - 12., color: *color });
    }
}
impl App {
    pub(super) fn paint_chart_look(&self, o: &mut Vec<Command>, l: Look, c: Rect) {
        let d = self.ribbon.dress.as_ref();
        let accents = d.map_or(&[][..], |d| &d.accents);
        match l {
            Look::ChartStyle(i) => {
                let worn = d.and_then(|d| d.palette).unwrap_or(0);
                sketch(o, &looks::style(i as usize, accents), &looks::palette(worn, accents), c);
            }
            Look::ChartColors(i) => stripes(o, &looks::palette(i as usize, accents), c),
            _ => {}
        }
    }
}
