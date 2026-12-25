//! Sheets read from right to left: column A on the right. The sheet is laid out as always and
//! mirrored on screen; the mouse is mirrored back before it reaches the sheet.
use super::SheetView;
use layout::Page;
use crate::Rect;
use render::Command;

impl SheetView {
    /// The sheet on screen runs from right to left.
    pub fn rtl(&self) -> bool {
        self.workbook.sheets.get(self.idx).is_some_and(|h| h.rtl)
    }
    pub fn view_area(&self) -> Rect {
        self.area
    }
    /// The same place on the other side of the view.
    pub fn mirror_x(&self, x: f32) -> f32 {
        2. * self.area[0] + self.area[2] - x
    }
    /// Where a chart is seen in the window, and what a point of it measures. What is in it is not mirrored.
    pub fn chart_box(&self, at: spreadsheet::ChartAt) -> Option<(Rect, f32)> {
        let h = self.workbook.sheets.get(self.idx)?;
        let mut b = self.object_box(at.object)?;
        if h.rtl {
            b[0] = self.mirror_x(b[0] + b[2]);
        }
        let b = match (&h.objects.get(at.object)?.content, at.member) {
            (spreadsheet::Content::Chart(_), None) => b,
            (spreadsheet::Content::Group(v), Some(k)) => v.placed(b).nth(k)?.0,
            _ => return None,
        };
        Some((b, self.zoom() * 96. / 72.))
    }
    /// Where the note of a cell that is always in view goes: its corner by the cell, and whether it is
    /// the right one.
    pub fn note_corner(&self, (f, c): (u32, u32)) -> (f32, f32, bool) {
        let b = self.bbox(self.sheet().and_then(|h| h.merged_at(f, c)).unwrap_or(spreadsheet::Range::single(f, c)));
        let end = b[0] + b[2];
        if self.rtl() { (self.mirror_x(end) - 14., b[1] - 4., true) } else { (end + 14., b[1] - 4., false) }
    }
    /// The buttons drawn on the sheet, for the window, are where they are seen.
    pub(super) fn mirror_buttons(&mut self) {
        let m = 2. * self.area[0] + self.area[2];
        let rects = self.buttons.iter_mut().map(|b| &mut b.0).chain(self.outline_buttons.iter_mut().map(|b| &mut b.0));
        rects.for_each(|r| r[0] = m - r[0] - r[2]);
    }
    /// Where a rectangle of the sheet is seen.
    pub fn seen(&self, r: Rect) -> Rect {
        if self.rtl() { [self.mirror_x(r[0] + r[2]), r[1], r[2], r[3]] } else { r }
    }
}

/// A printed page of a right-to-left sheet: from the right margin.
pub(super) fn page(p: &mut Page, margin: (f32, f32)) {
    let area = [margin.0, 0., p.width - margin.0 - margin.1, 0.];
    commands(&mut p.commands, area);
    for l in &mut p.links {
        l.bbox[0] = 2. * area[0] + area[2] - l.bbox[0] - l.bbox[2];
    }
}

/// Mirrors what was drawn across the vertical axis of `area`; text keeps reading its way.
pub(super) fn commands(o: &mut [Command], area: Rect) {
    let m = 2. * area[0] + area[2];
    for c in o {
        match c {
            Command::Rect { x, w, .. } | Command::Overlay { x, w, .. } | Command::Image { x, w, .. } | Command::Clip { x, w, .. } => *x = m - *x - *w,
            Command::Line { x0, x1, .. } => (*x0, *x1) = (m - *x0, m - *x1),
            Command::Polygon { points, .. } => points.iter_mut().for_each(|p| p.0 = m - p.0),
            Command::Figure(f) => {
                f.transform(&|(x, y)| (m - x, y));
                // A picture changes its place, but is not seen in a mirror.
                if let Some(render::figure::Paint::Tiled(t)) = &mut f.fill {
                    t.unmirrored();
                }
                if let Some(render::figure::Paint::Image { m, .. }) = &mut f.fill {
                    *m = [-m[0], -m[1], m[2], m[3], m[4] + m[0], m[5] + m[1]];
                    if let [(c, true)] = &mut f.contours[..] {
                        if c.len() == 4 {
                            c.swap(0, 1);
                            c.swap(2, 3);
                        }
                    }
                }
            }
            Command::Text { x, size, shape, rotation, .. } => {
                // It starts where it used to end.
                let (sn, cs) = rotation.to_radians().sin_cos();
                let w = shape.width * *size;
                // Turned, what is mirrored is its middle, that is over the line it is written on.
                *x = m - (*x + cs * w) + sn * *size * 0.7;
            }
            Command::EndClip | Command::ScreenOnly(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mirrored_across_the_view() {
        let mut f = render::Fonts::default();
        let face = f.find("Carlito", false, false);
        let shape = f.shape_text(&face, "A");
        let w = shape.width * 10.;
        let mut o = vec![Command::Rect { x: 10., y: 0., w: 20., h: 5., color: 0 }, Command::Text { x: 10., y: 9., size: 10., color: 0, shape, rotation: 0. }, Command::Line { x0: 0., y0: 0., x1: 10., y1: 0., thickness: 1., color: 0, dash: render::Dash::Solid }];
        commands(&mut o, [0., 0., 100., 50.]);
        assert!(matches!(o[0], Command::Rect { x, .. } if x == 70.));
        assert!(matches!(o[1], Command::Text { x, .. } if (x - (90. - w)).abs() < 1e-3));
        assert!(matches!(o[2], Command::Line { x0, x1, .. } if x0 == 100. && x1 == 90.));
        // A picture with its own colours goes to the other side, but still reads from left to right.
        let grey = ooxml::picture::Look { tone: ooxml::picture::Tone::Grey, ..Default::default() };
        let mut o = [render::look::command([10., 5., 20., 8.], std::sync::Arc::new(vec![]), [0.; 4], grey.into())];
        commands(&mut o, [0., 0., 100., 50.]);
        let Command::Figure(f) = &o[0] else { panic!() };
        assert!(f.is_upright_picture() && matches!(&f.fill, Some(render::figure::Paint::Image { m, .. }) if *m == [20., 0., 0., 8., 70., 5.]), "{f:?}");
    }
    /// Twice is as it was, also turned: what is in a chart is not mirrored.
    #[test]
    fn a_turned_text_stays_at_its_height() {
        let mut f = render::Fonts::default();
        let face = f.find("Carlito", false, false);
        let shape = f.shape_text(&face, "some words");
        for rotation in [90., -90., 45.] {
            let mut o = vec![Command::Text { x: 10., y: 60., size: 10., color: 0, shape: shape.clone(), rotation }];
            let place = |o: &[Command]| if let Command::Text { x, y, .. } = &o[0] { (*x, *y) } else { panic!() };
            commands(&mut o, [0., 0., 100., 50.]);
            assert_eq!(place(&o).1, 60.);
            commands(&mut o, [0., 0., 100., 50.]);
            assert!((place(&o).0 - 10.).abs() < 1e-3);
        }
    }
}
