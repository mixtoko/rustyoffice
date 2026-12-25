//! The colour behind a header or a footer. Word has none: it goes as a rectangle behind the text
//! (`odt_read::page_fill`), and in an ODT it is again what it was, if nobody has touched it.
use super::model::*;
use crate::slides::model::{Fill, Kind, PT};

const COLOR: &str = " fo:background-color=\"#";
const PARTS: [[&str; 2]; 2] = [["<style:header-style", "</style:header-style>"], ["<style:footer-style", "</style:footer-style>"]];

/// Where the colour of the header (`k` 0) or of the footer is written in a layout, if it has one.
fn place(xml: &str, k: usize) -> Option<std::ops::Range<usize>> {
    let from = xml.find(PARTS[k][0])?;
    let part = &xml[from..from + xml[from..].find(PARTS[k][1])?];
    let a = part.find(COLOR)?;
    let to = a + COLOR.len() + part[a + COLOR.len()..].find('"')? + 1;
    Some(from + a..from + to)
}
/// How tall it is, if it is the rectangle of a header or footer with that colour, where it is put.
fn height(i: &Ins, p: &Page, k: usize, color: u32) -> Option<f32> {
    let Ins::Figure(f) = i else { return None };
    let (a, s) = (f.anchor.as_ref()?, &f.shape);
    let near = |a: f32, b: f32| (a - b).abs() < 0.3;
    let (w, h) = ((s.bbox.w as f64 / PT) as f32, (s.bbox.h as f64 / PT) as f32);
    let edge = if k == 0 { near(a.y, p.header_dist) } else { near(a.y + h, p.height - p.footer_dist) };
    let plain = f.texts.is_empty() && s.line.as_ref().is_none_or(|l| l.color.is_none() && l.width == 0) && s.text.is_none() && s.click.is_none() && s.bbox.rot == 0. && matches!(&s.kind, Kind::Geom { prst, .. } if prst == "rect");
    let here = a.fitting == Wrap::Behind && a.rel_h == RelH::Page && a.rel_v == RelV::Page && a.h_align.is_none() && a.v_align.is_none();
    let it = plain && here && edge && near(a.x, p.margin[3] + p.gutter) && near(w, p.width - p.margin[1] - p.margin[3] - p.gutter) && matches!(&s.fill, Some(Fill::Solid(c)) if c.rgb == color && c.alpha == 1.);
    it.then_some(h)
}
/// The fill of the page, which goes as a rectangle behind the text in all of its headers (`odt_read::page_fill`), and
/// whether it goes up to the edges of the paper. It goes out of `p`, with the header that was made only for it.
pub fn take_page_fill(p: &mut Page) -> Option<(crate::slides::model::Shape, bool)> {
    fn found(b: &[Block]) -> Option<&Figure> {
        let Some(Block::P(q)) = b.iter().find(|b| matches!(b, Block::P(_))) else { return None };
        if let Some(Ins::Figure(f)) = q.ins.first() { Some(f) } else { None }
    }
    let sets = |p: &Page| [p.header.normal.clone(), p.header.even_pages.clone(), p.header.first_line.clone()];
    let f = found(p.header.normal.as_deref()?)?.clone();
    if !sets(p).iter().flatten().all(|b| found(b).is_some_and(|x| x.shape.fill == f.shape.fill && x.shape.bbox == f.shape.bbox)) {
        return None;
    }
    let (a, s) = (f.anchor.as_ref()?, &f.shape);
    let plain = f.texts.is_empty() && s.line.as_ref().is_none_or(|l| l.color.is_none() && l.width == 0) && s.text.is_none() && s.click.is_none() && s.bbox.rot == 0. && matches!(&s.kind, Kind::Geom { prst, .. } if prst == "rect");
    let here = a.fitting == Wrap::Behind && a.rel_h == RelH::Page && a.rel_v == RelV::Page && a.h_align.is_none() && a.v_align.is_none();
    if !plain || !here || !matches!(s.fill, Some(Fill::Gradient(_) | Fill::Image { .. } | Fill::Trama(_))) {
        return None;
    }
    let mut own = p.clone();
    let set = &mut own.header;
    for b in [&mut set.normal, &mut set.even_pages, &mut set.first_line] {
        let Some(blocks) = b else { continue };
        if let Some(Block::P(q)) = blocks.iter_mut().find(|b| matches!(b, Block::P(_))) {
            q.ins.remove(0);
        }
        // The paragraph that was made to hold it.
        if matches!(blocks.as_slice(), [Block::P(q)] if q.ins.is_empty() && matches!(q.pp.line_spacing, Some(LineRule::Exact(h)) if h <= 1.)) {
            *b = None;
        }
    }
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    let (w, h) = ((s.bbox.w as f64 / PT) as f32, (s.bbox.h as f64 / PT) as f32);
    let is = |e: [f32; 4]| near(a.x, e[3]) && near(a.y, e[0]) && near(w, own.width - e[1] - e[3]) && near(h, own.height - e[0] - e[2]);
    let any = |c: &HeaderSet| c.normal.is_some() || c.first_line.as_ref().is_some_and(|b| !b.is_empty());
    let m = own.margin;
    let inside = [if any(&own.header) { own.header_dist.min(m[0]) } else { m[0] }, m[1], if any(&own.footer) { own.footer_dist.min(m[2]) } else { m[2] }, m[3] + own.gutter];
    let whole = is([0.; 4]);
    if !whole && !is(inside) {
        return None;
    }
    *p = own;
    Some((f.shape, whole))
}
/// The number of the colour at `r`.
fn number(xml: &str, r: &std::ops::Range<usize>) -> Option<u32> {
    u32::from_str_radix(&xml[r.start + COLOR.len()..r.end - 1], 16).ok()
}
/// How tall the one of the header and that of the footer are now.
pub fn heights(xml: &str, p: &Page) -> [Option<f32>; 2] {
    [0, 1].map(|k| {
        let color = number(xml, &place(xml, k)?)?;
        let set = if k == 0 { &p.header } else { &p.footer };
        let blocks = [&set.normal, &set.even_pages, &set.first_line].into_iter().flatten().flatten();
        blocks.filter_map(|b| if let Block::P(q) = b { Some(q) } else { None }).flat_map(|q| &q.ins).find_map(|i| height(i, p, k, color))
    })
}
/// The layout of the page as it was, with the colours that are still there, which go out of `p`.
pub fn give_back(mut xml: String, tall: [Option<f32>; 2], p: &mut Page) -> String {
    for k in [0, 1] {
        let Some(r) = place(&xml, k) else { continue };
        let color = xml[r.start + COLOR.len()..r.end - 1].to_string();
        let number = number(&xml, &r);
        let is_it = |x: &Ins| height(x, p, k, number?).zip(tall[k]).filter(|(a, b)| (a - b).abs() < 0.3);
        let set = if k == 0 { &p.header } else { &p.footer };
        let found = [&set.normal, &set.even_pages, &set.first_line].map(|b| {
            b.as_ref().map(|b| {
                b.iter().enumerate().find_map(|(i, b)| {
                    let Block::P(q) = b else { return None };
                    Some((i, q.ins.iter().position(|x| is_it(x).is_some())?))
                })
            })
        });
        // In all of its pages, or it is not of the style any more.
        if found.iter().flatten().any(Option::is_none) || found.iter().all(Option::is_none) {
            // One like that of the page was not drawn.
            if !p.background.as_ref().is_some_and(|b| b.eq_ignore_ascii_case(&color)) {
                xml.replace_range(r, "");
            }
            continue;
        }
        let set = if k == 0 { &mut p.header } else { &mut p.footer };
        for (b, at) in [&mut set.normal, &mut set.even_pages, &mut set.first_line].into_iter().zip(found) {
            if let (Some(b), Some(Some((i, j)))) = (b, at) {
                if let Block::P(q) = &mut b[i] {
                    q.ins.remove(j);
                }
            }
        }
        xml.insert_str(r.end, &format!(" draw:fill=\"solid\" draw:fill-color=\"#{color}\""));
    }
    xml
}
