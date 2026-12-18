//! Draw commands, fonts, CPU painting and charts. It knows nothing about the window.
// Windows and macOS have no fontconfig. On Linux it is only compiled for its tests.
#[cfg(any(test, not(all(unix, not(target_os = "macos")))))]
mod catalog;
pub mod figure;
pub mod fonts;
pub mod geometry;
pub mod charts;
pub mod canvas;

pub use figure::{Figure, Paint, Stroke};
pub use fonts::{Face, Shape, Fonts};
pub use canvas::{image_size, Canvas, Painter};
pub use ooxml::theme::Color;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dash {
    Solid,
    Points,
    Dashed,
}

#[derive(Clone, Debug)]
pub enum Command {
    Rect { x: f32, y: f32, w: f32, h: f32, color: Color },
    /// Like `Rect`, blended with what is underneath (0 to 1).
    Overlay { x: f32, y: f32, w: f32, h: f32, color: Color, alpha: f32 },
    Line { x0: f32, y0: f32, x1: f32, y1: f32, thickness: f32, color: Color, dash: Dash },
    Polygon { points: Vec<(f32, f32)>, color: Color },
    Figure(Box<Figure>),
    /// `y` is the baseline. `rotation` in degrees, counter-clockwise.
    Text { x: f32, y: f32, size: f32, color: Color, shape: Arc<Shape>, rotation: f32 },
    /// `clip`: left, top, right and bottom fractions.
    Image { x: f32, y: f32, w: f32, h: f32, data: Arc<Vec<u8>>, clip: [f32; 4] },
    Clip { x: f32, y: f32, w: f32, h: f32 },
    EndClip,
}

pub fn frame(x: f32, y: f32, w: f32, h: f32, thickness: f32, color: Color) -> [Command; 4] {
    let l = |x0, y0, x1, y1| Command::Line { x0, y0, x1, y1, thickness, color, dash: Dash::Solid };
    [l(x, y, x + w, y), l(x, y + h, x + w, y + h), l(x, y, x, y + h), l(x + w, y, x + w, y + h)]
}

/// Box for what cannot be drawn.
pub fn stub(o: &mut Vec<Command>, f: &mut Fonts, x: f32, y: f32, w: f32, h: f32, text: &str) {
    o.push(Command::Rect { x, y, w, h, color: 0xF2F2F2 });
    o.extend(frame(x, y, w, h, 1., 0xB0B0B0));
    let size = 12f32.min(h * 0.6).max(1.);
    let face = f.find("Carlito", false, false);
    let shape = f.shape_text(&face, text);
    let an = shape.width * size;
    o.push(Command::Clip { x, y, w, h });
    o.push(Command::Text { x: x + ((w - an) / 2.).max(2.), y: y + h / 2. + size * 0.35, size, color: 0x606060, shape, rotation: 0. });
    o.push(Command::EndClip);
}
