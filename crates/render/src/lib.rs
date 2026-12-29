//! Draw commands, fonts, CPU painting and charts. It knows nothing about the window.
// Windows and macOS have no fontconfig. On Linux it is only compiled for its tests.
#[cfg(any(test, not(all(unix, not(target_os = "macos")))))]
mod catalog;
#[cfg(any(test, not(all(unix, not(target_os = "macos")))))]
mod font_cache;
#[cfg(any(test, clip_check, not(all(unix, not(target_os = "macos")))))]
mod font_registry;
pub mod adjust;
pub mod bidi;
mod featured;
pub mod effects;
pub mod figure;
pub mod fonts;
pub mod fontwork;
pub mod geometry;
pub mod gif;
pub mod metafile;
pub mod svg;
pub mod tiles;
pub mod charts;
pub mod canvas;
pub mod clear;
pub mod cut_out;
pub mod image_read;
pub mod ink;
pub mod image_write;
mod jpeg_turn;
pub mod letter_look;
pub mod lighter;
pub mod look;
pub mod orientation;
pub mod pattern;
pub mod presets;
pub mod filters;
pub mod recolor;
pub mod silhouette;
pub mod sprite;

pub use letter_look::LetterLook;
pub use figure::{Figure, LineCap, LineJoin, Paint, Stroke};
/// Windows and macOS: on Linux fontconfig has its own cache.
#[cfg(not(all(unix, not(target_os = "macos"))))]
pub use catalog::remember_in as remember_fonts_in;
pub use fonts::{families, let_go_of_installed, Face, Glyph, Shape, Fonts};
pub use canvas::{image_size, Painter};
pub use pixels::{blur, film, red, Canvas, Dash};
pub use ooxml::theme::Color;
use std::sync::Arc;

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
    /// `clip`: left, top, right and bottom fractions. One with other colours is a `Figure`:
    /// see `look::command`.
    Image { x: f32, y: f32, w: f32, h: f32, data: Arc<Vec<u8>>, clip: [f32; 4] },
    Clip { x: f32, y: f32, w: f32, h: f32 },
    EndClip,
    /// Start (true) and end (false) of what is seen on screen but not on paper: see `for_paper`.
    ScreenOnly(bool),
}

/// What of some commands goes on paper: without what is only for the screen.
pub fn for_paper(cmds: &mut Vec<Command>) {
    let mut hidden = false;
    cmds.retain(|c| match c {
        Command::ScreenOnly(on) => {
            hidden = *on;
            false
        }
        _ => !hidden,
    });
}

pub fn frame(x: f32, y: f32, w: f32, h: f32, thickness: f32, color: Color) -> [Command; 4] {
    let l = |x0, y0, x1, y1| Command::Line { x0, y0, x1, y1, thickness, color, dash: Dash::Solid };
    [l(x, y, x + w, y), l(x, y + h, x + w, y + h), l(x, y, x, y + h), l(x + w, y, x + w, y + h)]
}

/// Moves what a command draws.
pub fn translate(o: &mut Command, dx: f32, dy: f32) {
    match o {
        Command::Rect { x, y, .. }
        | Command::Overlay { x, y, .. }
        | Command::Text { x, y, .. }
        | Command::Image { x, y, .. }
        | Command::Clip { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        Command::Line { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *x1 += dx;
            *y0 += dy;
            *y1 += dy;
        }
        Command::Polygon { points, .. } => points.iter_mut().for_each(|p| {
            p.0 += dx;
            p.1 += dy;
        }),
        Command::Figure(g) => g.transform(&|p| (p.0 + dx, p.1 + dy)),
        Command::EndClip | Command::ScreenOnly(_) => {}
    }
}

/// Most characters of the text in a box for what cannot be drawn.
const MAX_STUB: usize = 200;

/// Box for what cannot be drawn.
pub fn stub(o: &mut Vec<Command>, f: &mut Fonts, x: f32, y: f32, w: f32, h: f32, text: &str) {
    o.push(Command::Rect { x, y, w, h, color: 0xF2F2F2 });
    o.extend(frame(x, y, w, h, 1., 0xB0B0B0));
    let size = 12f32.min(h * 0.6).max(1.);
    let face = f.find("Carlito", false, false);
    // The text comes from the file (a name, a format): what fits in the box is plenty.
    let text = text.char_indices().nth(MAX_STUB).map_or(text, |(i, _)| &text[..i]);
    let whole = f.shape_text(&face, text).width;
    let room = (w - 4.).max(1.);
    // One that does not fit in a line goes in several, with smaller letters if they have to be.
    let split = |size: f32| if whole * size <= room { vec![text] } else { lines(text, (text.chars().count() as f32 * room / (whole * size)) as usize) };
    let size = [size, 10., 8., 6.].into_iter().filter(|s| *s <= size).find(|s| split(*s).len() as f32 * s * 1.2 <= h).unwrap_or(size.min(6.));
    let mut v = split(size);
    v.truncate(((h / (size * 1.2)) as usize).max(1));
    o.push(Command::Clip { x, y, w, h });
    let top = y + h / 2. - (v.len() - 1) as f32 * size * 0.6;
    for (i, line) in v.into_iter().enumerate() {
        let shape = f.shape_text(&face, line);
        let an = shape.width * size;
        o.push(Command::Text { x: x + ((w - an) / 2.).max(2.), y: top + i as f32 * size * 1.2 + size * 0.35, size, color: 0x606060, shape, rotation: 0. });
    }
    o.push(Command::EndClip);
}

/// A text in pieces of up to so many letters, that end where a word or a folder does if there is one near.
fn lines(mut s: &str, most: usize) -> Vec<&str> {
    let mut v = vec![];
    while let Some((end, _)) = s.char_indices().nth(most.max(1)) {
        let near = s[..end].rfind([' ', '/']).map(|i| i + 1).filter(|i| *i * 2 > end).unwrap_or(end);
        v.push(s[..near].trim_end());
        s = s[near..].trim_start();
    }
    if !s.is_empty() || v.is_empty() {
        v.push(s);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stub_text_is_cut() {
        let mut o = vec![];
        stub(&mut o, &mut Fonts::default(), 0., 0., 100., 50., &"é".repeat(100_000));
        let n = o.iter().find_map(|c| match c {
            Command::Text { shape, .. } => Some(shape.glyphs.len()),
            _ => None,
        });
        assert!(n.is_some_and(|n| n <= MAX_STUB), "{n:?}");
    }
    #[test]
    fn stub_text_in_lines() {
        let said = |text: &str, w: f32| {
            let mut o = vec![];
            stub(&mut o, &mut Fonts::default(), 0., 0., w, 60., text);
            o.iter().filter(|c| matches!(c, Command::Text { y, .. } if (0. ..60.).contains(y))).count()
        };
        let address = "Picture: https://example.invalid/some/photo.png";
        assert_eq!((said("Picture", 100.), said(address, 1000.)), (1, 1));
        assert!((2..8).contains(&said(address, 80.)));
        assert_eq!(lines("one two/three", 9), ["one two/", "three"]);
        assert_eq!(lines("éééé", 0), ["é", "é", "é", "é"]);
        assert_eq!(lines("", 3), [""]);
    }
}
