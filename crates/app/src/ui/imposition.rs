//! Which pages come out and how: ranges, notes pages, slide handouts and several pages per sheet.
use render::{Fonts, Command};
use layout::{PageLink, Page};

/// A4 portrait, in points.
pub const A4: (f32, f32) = (595.3, 841.9);

/// Pages of a range like "1-3, 5, 8-" (from 1), in the written order.
pub fn page_range(s: &str, total: usize) -> Result<Vec<usize>, String> {
    if total == 0 {
        return Err("no hay páginas".into());
    }
    let mut v = vec![];
    let num = |x: &str| x.trim().parse::<usize>().map_err(|_| trf!("«{}» no es un número de página", x.trim()));
    for part in s.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once(['-', '–']) {
            Some((a, b)) => (if a.trim().is_empty() { 1 } else { num(a)? }, if b.trim().is_empty() { total } else { num(b)? }),
            None => (num(part)?, num(part)?),
        };
        if a == 0 || b == 0 {
            return Err("las páginas empiezan en 1".into());
        }
        // Pages past the end are skipped, like LibreOffice does.
        if a > total && b > total {
            continue;
        }
        let (a, b) = (a.min(total.max(1)), b.min(total));
        if a <= b {
            v.extend(a - 1..b);
        } else {
            v.extend((b.max(1) - 1..a).rev());
        }
        if v.len() > 100_000 {
            break;
        }
    }
    if v.is_empty() {
        return Err(if total == 0 { "no hay páginas".into() } else { trf!("escribe páginas entre 1 y {}, como 1-3, 5", total) });
    }
    Ok(v)
}

/// What is printed from a presentation.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Content {
    #[default]
    Pages,
    /// Each slide with its notes below.
    Notes,
    /// Several slides per page: 3 (with lines to write on) or 6.
    Booklet(u8),
}
impl Content {
    pub fn per_page(self) -> usize {
        match self {
            Content::Booklet(n) => n.clamp(1, 9) as usize,
            _ => 1,
        }
    }
    /// Output pages for that many chosen ones.
    pub fn how_many(self, selected: usize) -> usize {
        selected.div_ceil(self.per_page())
    }
    /// Output page where chosen page number `i` ends up.
    pub fn place(self, i: usize) -> usize {
        i / self.per_page()
    }
}

/// Moves and scales a drawing order: new point = point · k + offset.
pub fn scale_cmd(o: &mut Command, k: f32, dx: f32, dy: f32) {
    let p = |x: &mut f32, y: &mut f32| (*x, *y) = (*x * k + dx, *y * k + dy);
    match o {
        Command::Rect { x, y, w, h, .. } | Command::Overlay { x, y, w, h, .. } | Command::Image { x, y, w, h, .. } | Command::Clip { x, y, w, h } => {
            p(x, y);
            (*w, *h) = (*w * k, *h * k);
        }
        Command::Line { x0, y0, x1, y1, thickness, .. } => {
            p(x0, y0);
            p(x1, y1);
            *thickness *= k;
        }
        Command::Polygon { points, .. } => points.iter_mut().for_each(|q| p(&mut q.0, &mut q.1)),
        Command::Figure(g) => {
            g.transform(&|q| (q.0 * k + dx, q.1 * k + dy));
            if let Some(t) = &mut g.stroke {
                t.thickness *= k;
            }
        }
        Command::Text { x, y, size, .. } => {
            p(x, y);
            *size *= k;
        }
        Command::EndClip => {}
    }
}

/// Puts a whole page, scaled, inside another.
pub fn put(target: &mut Page, p: &Page, k: f32, dx: f32, dy: f32) {
    target.commands.push(Command::Clip { x: dx, y: dy, w: p.width * k, h: p.height * k });
    target.commands.extend(p.commands.iter().cloned().map(|mut o| {
        scale_cmd(&mut o, k, dx, dy);
        o
    }));
    target.commands.push(Command::EndClip);
    let move_to = |e: &PageLink| PageLink { bbox: [e.bbox[0] * k + dx, e.bbox[1] * k + dy, e.bbox[2] * k, e.bbox[3] * k], target: e.target.clone() };
    target.links.extend(p.links.iter().map(move_to));
    target.comments.extend(p.comments.iter().map(move_to));
}

/// Scale and position so a page fits centred in a box.
pub fn fit(p: (f32, f32), c: [f32; 4]) -> (f32, f32, f32) {
    let k = (c[2] / p.0.max(1.)).min(c[3] / p.1.max(1.)).max(0.);
    (k, c[0] + (c[2] - p.0 * k) / 2., c[1] + (c[3] - p.1 * k) / 2.)
}

/// Output page `i` for the `selected` slides.
pub fn output(font: &[Page], notes: &[String], selected: &[usize], c: Content, i: usize, f: &mut Fonts) -> Option<Page> {
    let n = c.per_page();
    let chunk: Vec<&Page> = selected.iter().skip(i * n).take(n).filter_map(|j| font.get(*j)).collect();
    if chunk.is_empty() {
        return None;
    }
    if c == Content::Pages {
        return Some(chunk[0].clone());
    }
    let (w, h) = A4;
    let mut p = Page { width: w, height: h, ..Default::default() };
    let frame = |p: &mut Page, k: f32, x: f32, y: f32, d: &Page| p.commands.extend(render::frame(x, y, d.width * k, d.height * k, 0.5, 0x808080));
    match c {
        Content::Notes => {
            let d = chunk[0];
            let (k, x, _) = fit((d.width, d.height), [54., 54., w - 108., h * 0.42]);
            put(&mut p, d, k, x, 54.);
            frame(&mut p, k, x, 54., d);
            let text = notes.get(selected[i]).map(String::as_str).unwrap_or("").trim();
            if !text.is_empty() {
                let face = f.find("Carlito", false, false);
                let tr = [crate::text::Run { text: text.chars().take(20_000).collect(), face, size: 12., color: 0x202020, underline: false, strike: false, rise: 0. }];
                let top = 54. + d.height * k + 28.;
                let ls = crate::text::compose(&tr, Some(w - 108.), h - top - 54., f);
                let mut yy = top;
                for l in ls {
                    if yy + l.height() > h - 40. {
                        break;
                    }
                    l.paint(&tr, 54., yy + l.asc, &mut p.commands);
                    yy += l.height();
                }
            }
        }
        Content::Booklet(_) => {
            // Three: one column with lines beside to write on. Six: two columns.
            let (cols, rows) = if n <= 3 { (1, n) } else { (2, n.div_ceil(2)) };
            let (x0, y0, aw, ah) = (40., 48., w - 80., h - 96.);
            let (cw, ch) = (if cols == 1 { aw * 0.5 } else { aw / 2. }, ah / rows as f32);
            for (j, d) in chunk.iter().enumerate() {
                let (cx, cy) = (x0 + (j % cols) as f32 * cw, y0 + (j / cols) as f32 * ch);
                let (k, x, y) = fit((d.width, d.height), [cx + 8., cy + 8., cw - 16., ch - 16.]);
                put(&mut p, d, k, x, y);
                frame(&mut p, k, x, y, d);
                if cols == 1 {
                    let mut ly = y + 18.;
                    while ly < y + d.height * k {
                        p.commands.push(Command::Line { x0: x0 + aw * 0.55, y0: ly, x1: x0 + aw, y1: ly, thickness: 0.5, color: 0xA0A0A0, dash: render::Dash::Solid });
                        ly += 22.;
                    }
                }
            }
        }
        Content::Pages => {}
    }
    Some(p)
}

/// Place of each page on a sheet holding `n` pages, as fractions of the sheet.
/// With two, the sheet is turned and they go side by side, as CUPS does.
pub fn dispatch(n: u8) -> Vec<[f32; 4]> {
    match n {
        2 => vec![[0., 0., 0.5, 1.], [0.5, 0., 0.5, 1.]],
        4 => vec![[0., 0., 0.5, 0.5], [0.5, 0., 0.5, 0.5], [0., 0.5, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]],
        _ => vec![[0., 0., 1., 1.]],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals() {
        assert_eq!(page_range("1-3, 5", 10).unwrap(), [0, 1, 2, 4]);
        assert_eq!(page_range(" 8- ", 10).unwrap(), [7, 8, 9]);
        assert_eq!(page_range("-2;10", 10).unwrap(), [0, 1, 9]);
        assert_eq!(page_range("3-1", 10).unwrap(), [2, 1, 0]);
        assert_eq!(page_range("2-99", 4).unwrap(), [1, 2, 3]);
        assert!(page_range("0", 4).is_err());
        assert!(page_range("a-b", 4).is_err());
        assert!(page_range("  ", 4).is_err());
        assert!(page_range("9", 4).unwrap_err().contains("entre 1 y 4"));
        assert_eq!(page_range("1-", 0).unwrap_err(), "no hay páginas");
    }

    fn slide(n: u32) -> Page {
        let mut p = Page { width: 720., height: 405., ..Default::default() };
        p.commands.push(Command::Rect { x: 10., y: 10., w: 100., h: 50., color: n });
        p.links.push(PageLink { bbox: [0., 0., 720., 405.], target: "https://a.b".into() });
        p
    }

    #[test]
    fn notes_and_handouts() {
        let d: Vec<Page> = (0..7).map(slide).collect();
        let notes: Vec<String> = (0..7).map(|i| format!("Nota {i} ").repeat(40)).collect();
        let mut f = Fonts::default();
        let selected: Vec<usize> = (0..7).collect();
        assert_eq!(output(&d, &notes, &selected, Content::Pages, 2, &mut f).unwrap().commands.len(), 1);
        let p = output(&d, &notes, &selected, Content::Notes, 3, &mut f).unwrap();
        assert_eq!((p.width, p.height), A4);
        // The slide fits on top, whole and scaled, with its link in place.
        let Some(Command::Rect { w, color: 3, .. }) = p.commands.iter().find(|o| matches!(o, Command::Rect { .. })) else { panic!() };
        assert!((w - 100. * (A4.0 - 108.) / 720.).abs() < 0.1);
        assert!((p.links[0].bbox[2] - (A4.0 - 108.)).abs() < 0.1);
        let texts = p.commands.iter().filter(|o| matches!(o, Command::Text { .. })).count();
        assert!(texts > 3, "las notas van debajo, en varias líneas");
        // Six per page: 7 give 2 pages, the second with a single slide.
        let c = Content::Booklet(6);
        assert_eq!((c.how_many(7), c.place(6)), (2, 1));
        let p = output(&d, &notes, &selected, c, 1, &mut f).unwrap();
        assert_eq!(p.commands.iter().filter(|o| matches!(o, Command::Rect { .. })).count(), 1);
        assert!(output(&d, &notes, &selected, c, 2, &mut f).is_none());
        // Three per page come with lines to write on.
        let p = output(&d, &notes, &selected, Content::Booklet(3), 0, &mut f).unwrap();
        assert!(p.commands.iter().filter(|o| matches!(o, Command::Line { thickness, .. } if *thickness == 0.5)).count() > 12);
    }

    #[test]
    fn scales_everything() {
        let mut g = render::Figure { contours: vec![(vec![(1., 1.), (2., 2.)], false)], stroke: Some(render::Stroke { thickness: 2., color: 0, alpha: 1., dash: render::Dash::Solid }), ..Default::default() };
        let mut o = Command::Figure(Box::new(g.clone()));
        scale_cmd(&mut o, 0.5, 10., 20.);
        g.transform(&|q| (q.0 * 0.5 + 10., q.1 * 0.5 + 20.));
        let Command::Figure(h) = o else { panic!() };
        assert_eq!(h.contours, g.contours);
        assert_eq!(h.stroke.unwrap().thickness, 1.);
        assert_eq!(fit((200., 100.), [0., 0., 100., 100.]), (0.5, 0., 25.));
    }
}
