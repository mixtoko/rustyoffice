//! Word's frames: paragraphs with `w:framePr` go together in a box with a place of its own, and
//! the text goes round it. Letters and templates of old have their addresses in them.
use super::{Engine, Excluded, Frame as Boxes, locate_axis};
use crate::DrawList;
use document::typography::Frame;
use document::{Block, Paragraph, Section, Wrap, WrapSide};
use std::sync::Arc;

/// How many of the blocks, from the first one, are of the same frame.
pub(super) fn run_of(b: &[Block]) -> Option<(&Arc<Frame>, usize)> {
    let of = |b: &Block| if let Block::Paragraph(p) = b { p.prop.frame.clone() } else { None };
    let first = match b.first()? {
        Block::Paragraph(p) => p.prop.frame.as_ref()?,
        _ => return None,
    };
    Some((first, b.iter().take_while(|x| of(x).is_some_and(|f| f == *first)).count()))
}

impl Engine<'_> {
    /// A frame drawn, with its width and height.
    fn frame_box(&mut self, f: &Frame, b: &[Block], most: f32) -> (DrawList, f32, f32) {
        let mut w = f.width.unwrap_or(most).clamp(4., 4000.);
        let mut v = self.stack_up(b, w);
        if f.width.is_none() {
            // As wide as its text.
            let need = v.iter().map(|p| p.d.texts.iter().map(|t| t.x + t.w).fold(0f32, f32::max) - p.d.texts.iter().map(|t| t.x).fold(f32::MAX, f32::min).clamp(0., 4000.)).fold(0f32, f32::max);
            let indents = b.iter().map(|b| if let Block::Paragraph(p) = b { p.prop.left.max(0.) + p.prop.right.max(0.) } else { 0. }).fold(0f32, f32::max);
            let need = (need + indents + 0.5).clamp(4., w);
            if need < w {
                w = need;
                v = self.stack_up(b, w);
            }
        }
        let text: f32 = v.iter().map(|p| p.height).sum();
        let h = if f.exact { f.height.max(1.) } else { text.max(f.height) };
        let mut d = DrawList::default();
        let mut y = 0.;
        for p in v {
            if f.exact && y > 0. && y + p.height > h + 1. {
                break;
            }
            d.put(p.d, 0., y);
            y += p.height;
        }
        (d, w, h)
    }

    /// Lays out the frame `b` where it says, before the paragraph that comes next.
    pub(super) fn place_frame(&mut self, f: &Frame, b: &[Block]) {
        if let Some(Block::Paragraph(Paragraph { prop, .. })) = b.first() {
            if prop.page_break_before && !self.is_blank {
                self.new_page();
            }
        }
        self.says_page = false;
        let (mut d, mut w, mut h) = self.frame_box(f, b, self.col_width());
        if f.with_text() && !self.is_blank && self.y + h > self.background() && h < self.floor - self.ceiling {
            self.next_column();
            if std::mem::take(&mut self.says_page) {
                (d, w, h) = self.frame_box(f, b, self.col_width());
            }
        }
        let s = self.s();
        let at = Boxes {
            page: [0., 0., s.width, s.height],
            margin: [self.margins()[3], s.margin[0], s.width - s.margin[1] - s.margin[3], s.height - s.margin[0] - s.margin[2]],
            column: (self.x_col(), self.col_width()),
            paragraph: self.y,
            odd: true,
        };
        let (x, y) = locate_axis(f.h, f.v, (w, h), &at);
        // Never off the paper.
        let (x, y) = (x.clamp(-w / 2., s.width - w / 2.), y.min(s.height - h).max(0.));
        let k = f.distance;
        let g = self.page_idx();
        g.body.put(d, x, y);
        g.bottom = g.bottom.max(y + h);
        g.exclusions.push(Excluded { bbox: [x - k[0], y - k[1], w + 2. * k[0], h + 2. * k[1]], whole: f.fitting == Wrap::TopAndBottom, side: WrapSide::Both, contour: None });
        self.touch();
    }

    /// Takes the frames out of a header or a footer: they are drawn where they say, from the
    /// place of the text (`x`, and what `base` gives for the height above each one).
    pub(super) fn frames_apart(&mut self, z: &mut Vec<Block>, w: f32) -> Vec<(usize, Arc<Frame>, DrawList, f32, f32)> {
        let mut o = vec![];
        let mut i = 0;
        while i < z.len() {
            let Some((f, n)) = run_of(&z[i..]).map(|(f, n)| (f.clone(), n)) else {
                i += 1;
                continue;
            };
            let b: Vec<Block> = z.drain(i..i + n).collect();
            let (d, fw, fh) = self.frame_box(&f, &b, w);
            o.push((i, f, d, fw, fh));
        }
        o
    }
}
/// The place of a frame of a header or a footer, whose text starts at `y`.
pub(super) fn in_margin(f: &Frame, size: (f32, f32), s: &Section, left: f32, w: f32, y: f32) -> (f32, f32) {
    let at = Boxes { page: [0., 0., s.width, s.height], margin: [left, s.margin[0], w, s.height - s.margin[0] - s.margin[2]], column: (left, w), paragraph: y, odd: true };
    locate_axis(f.h, f.v, size, &at)
}
