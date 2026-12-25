//! The automatic colour of the text of ODF: black, or white over something dark. OOXML has nothing
//! like it, so what lies over a dark fill or a dark page takes white here. It goes to PPTX as the colours of the
//! system for a window and its text, which nobody else writes there, to be automatic again in ODF.
use super::model::*;
use std::collections::HashMap;

/// Pictures bigger than this are not looked at, and their text stays black.
const MAX_PIXELS: u64 = 24_000_000;
/// And of all the pictures of a presentation, this many pixels.
const ALL_PIXELS: u64 = 48_000_000;

/// The same measure as LibreOffice: how much light it gives, except for the blue its shapes are born with.
pub(crate) fn is_dark(rgb: u32) -> bool {
    is_dark_through(rgb, 1.)
}
/// What is seen through is as if it were over white, whatever there is behind.
fn is_dark_through(rgb: u32, alpha: f32) -> bool {
    let light = |n: u32| {
        let c = 1. - (1. - (rgb >> n & 0xFF) as f32 / 255.) * alpha;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    rgb != 0x729FCF && 0.2126 * light(16) + 0.7152 * light(8) + 0.0722 * light(0) < 0.3455
}

fn middle(v: impl Iterator<Item = u32>) -> Option<u32> {
    let (mut n, mut sum) = (0u64, [0u64; 3]);
    for c in v {
        n += 1;
        (0..3).for_each(|k| sum[k] += (c >> (16 - 8 * k) & 0xFF) as u64);
    }
    (n > 0).then(|| ((sum[0] / n) << 16 | (sum[1] / n) << 8 | sum[2] / n) as u32)
}

/// What is behind the text, whose pictures are only read if some text depends on them.
struct Ground<'a> {
    picture: &'a mut dyn FnMut(usize) -> Option<Vec<u8>>,
    seen: HashMap<usize, Option<bool>>,
    /// Pixels that may still be looked at.
    left: u64,
}
impl Ground<'_> {
    /// Whether a fill is dark. `None` if it does not hide what is behind it.
    fn of(&mut self, f: Option<&Fill>) -> Option<bool> {
        Some(is_dark(match f? {
            Fill::Nothing => return None,
            Fill::Solid(c) => return Some(is_dark_through(c.rgb, c.alpha)),
            // As LibreOffice, only the two ends.
            Fill::Gradient(g) => middle([g.stops.first(), g.stops.last()].into_iter().flatten().map(|s| s.1.rgb))?,
            Fill::Trama(h) => h.background.map_or(0xFFFFFF, |c| c.rgb),
            Fill::Image { middle: k, .. } => {
                let k = *k;
                if !self.seen.contains_key(&k) {
                    let v = (self.picture)(k).and_then(|b| of_picture(&b, &mut self.left)).map(is_dark);
                    self.seen.insert(k, v);
                }
                return self.seen[&k];
            }
        }))
    }
}

fn of_picture(b: &[u8], left: &mut u64) -> Option<u32> {
    let (w, h) = render::image_read::dimensions(b)?;
    let size = w as u64 * h as u64;
    if size > MAX_PIXELS.min(*left) {
        return None;
    }
    *left -= size;
    let i = render::image_read::decode(b)?.to_rgb8();
    let step = (i.pixels().len() / 10_000).max(1);
    middle(i.pixels().step_by(step).map(|p| (p.0[0] as u32) << 16 | (p.0[1] as u32) << 8 | p.0[2] as u32))
}

fn is_slot(c: &Class) -> bool {
    matches!(c, Class::Title | Class::CenteredTitle | Class::Subtitle | Class::Body | Class::Object)
}

/// Gives a colour to the text that says none. `own` is what a level of the master gives already:
/// whether it is white, and the colour behind its letters.
fn paint(b: &mut Body, dark: bool, own: &dyn Fn(u8) -> Option<(bool, Option<u32>)>) {
    for p in &mut b.paragraphs {
        let Some((is_white, behind)) = own(p.level) else { continue };
        let set = |c: &mut Char| {
            // What is right behind the letters counts before anything else. A link has its own colour.
            let white = c.fill.or(behind).map_or(dark, is_dark);
            if c.link.is_none() && white != is_white {
                c.color.get_or_insert(Color::automatic(white));
            }
        };
        for r in &mut p.runs {
            let (Run::Text(_, c) | Run::Break(c) | Run::Field(_, _, c) | Run::Equation(_, c)) = r;
            set(c);
        }
        set(&mut p.end);
    }
}
/// Text that takes nothing from a master.
fn alone(_: u8) -> Option<(bool, Option<u32>)> {
    Some((false, None))
}
fn silent(b: &Body) -> bool {
    b.paragraphs.iter().any(|p| p.runs.iter().any(|r| matches!(r, Run::Text(_, c) | Run::Break(c) | Run::Field(_, _, c) | Run::Equation(_, c) if c.color.is_none())))
}

/// `back`: what is behind all of them. `levels`: how the placeholders of the master were before.
fn shapes(v: &mut [Shape], back: &[Option<Fill>], levels: Option<&Levels>, g: &mut Ground, depth: u8) {
    for f in v {
        if let Kind::Group(v) = &mut f.kind {
            if depth < 30 {
                shapes(v, back, None, g, depth + 1);
            }
            continue;
        }
        if let Kind::Table(t) = &mut f.kind {
            for c in t.rows.iter_mut().flat_map(|r| &mut r.1) {
                if silent(&c.body) {
                    let dark = g.of(c.fill.as_ref()).unwrap_or(false);
                    paint(&mut c.body, dark, &alone);
                }
            }
            continue;
        }
        let Some(t) = f.text.as_mut().filter(|t| silent(t)) else { continue };
        let slot = f.placeholder.map(|p| p.class).filter(is_slot);
        if slot.is_some() && levels.is_none() {
            continue;
        }
        let dark = g.of(f.fill.as_ref().filter(|_| super::extras::get(&f.extras, super::extras::CURVED).is_none())).or_else(|| back.iter().find_map(|b| g.of(b.as_ref()))).unwrap_or(false);
        match (slot, levels) {
            // It takes the colour of the master, unless here it is over something else.
            (Some(c), Some(l)) => paint(t, dark, &|level| match c {
                Class::Title | Class::CenteredTitle => l.title,
                Class::Subtitle => l.subtitle,
                _ => l.body.get(level as usize).copied().flatten(),
            }),
            _ => paint(t, dark, &alone),
        }
    }
}

/// The levels of a master whose text is automatic: whether it is white and what is behind its letters.
#[derive(Default)]
struct Levels {
    title: Option<(bool, Option<u32>)>,
    subtitle: Option<(bool, Option<u32>)>,
    body: Vec<Option<(bool, Option<u32>)>>,
}

pub fn settle(p: &mut Pres, picture: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
    let paths: Vec<String> = p.media.iter().map(|m| m.origin.clone()).collect();
    let mut read = |k: usize| paths.get(k).and_then(|h| picture(h));
    let g = &mut Ground { picture: &mut read, seen: HashMap::new(), left: ALL_PIXELS };
    // The masters nobody uses are left as they are: their pictures would be read for nothing.
    let used: std::collections::HashSet<usize> = p.slides.iter().map(|s| s.master).collect();
    let mut levels: HashMap<usize, Levels> = HashMap::new();
    for (k, m) in p.masters.iter_mut().enumerate().filter(|m| used.contains(&m.0)) {
        let back = [m.background.clone()];
        let slots: Vec<(Class, Option<Fill>)> = m.shapes.iter().filter_map(|f| Some((f.placeholder.map(|p| p.class).filter(is_slot)?, f.fill.clone()))).collect();
        // What a level does not say would be taken from the ordinary text.
        let usual = m.other.end.color.is_some();
        let mut of = |c: &[Class], l: &mut Level| {
            if l.end.color.is_some() {
                return None;
            }
            let own = slots.iter().find(|s| c.contains(&s.0)).and_then(|s| g.of(s.1.as_ref()));
            let dark = l.end.fill.map(is_dark).or(own).or_else(|| g.of(back[0].as_ref())).unwrap_or(false);
            if dark || usual {
                l.end.color = Some(Color::automatic(dark));
            }
            Some((dark, l.end.fill))
        };
        let l = Levels {
            title: of(&[Class::Title, Class::CenteredTitle], &mut m.title),
            subtitle: of(&[Class::Subtitle], &mut m.subtitle),
            body: m.body.iter_mut().map(|b| of(&[Class::Body, Class::Object], b)).collect(),
        };
        shapes(&mut m.shapes, &back, None, g, 0);
        levels.insert(k, l);
    }
    for s in &mut p.slides {
        let master = p.masters.get(s.master).and_then(|m| m.background.clone());
        let back = if s.background.is_some() { vec![s.background.clone(), master] } else { vec![master] };
        shapes(&mut s.shapes, &back, levels.get(&s.master), g, 0);
    }
}
