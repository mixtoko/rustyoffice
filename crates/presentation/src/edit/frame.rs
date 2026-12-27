//! Place of the shapes with numbers and how the text sits in them: margins, columns, wrapping,
//! anchor and what happens when it does not fit.
use super::*;
use crate::{Fit, ShapeView, TextFrame, Way, text::SCALES};

pub(super) const BODY_ORDER: &[&str] = &["prstTxWarp", "noAutofit", "normAutofit", "spAutoFit", "scene3d", "sp3d", "flatTx", "extLst"];
const FITS: [&str; 3] = ["noAutofit", "normAutofit", "spAutoFit"];
/// Largest place and size of a shape, in points (56 inches, as in PowerPoint).
pub const MAX_SIDE: f32 = 4032.;

/// What to change of a `TextFrame`; `None` leaves it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameChange {
    pub insets: [Option<f32>; 4],
    pub fit: Option<Fit>,
    pub wrap: Option<bool>,
    pub anchor: Option<u8>,
    pub centered: Option<bool>,
    pub way: Option<Way>,
    pub columns: Option<u8>,
    pub gap: Option<f32>,
}
impl FrameChange {
    /// What changes from `a` to `b`.
    pub fn between(a: &TextFrame, b: &TextFrame) -> FrameChange {
        let far = |x: f32, y: f32| (x - y).abs() > 0.01;
        FrameChange {
            insets: std::array::from_fn(|k| far(a.insets[k], b.insets[k]).then_some(b.insets[k])),
            fit: (a.fit != b.fit).then_some(b.fit),
            wrap: (a.wrap != b.wrap).then_some(b.wrap),
            anchor: (a.anchor != b.anchor).then_some(b.anchor),
            centered: (a.centered != b.centered).then_some(b.centered),
            way: (a.way != b.way).then_some(b.way),
            columns: (a.columns != b.columns).then_some(b.columns),
            gap: far(a.gap, b.gap).then_some(b.gap),
        }
    }
}

fn set_fit(a: &mut Tree, b: &mut Elem, pa: &str, fit: Fit, scale: Option<(f32, f32)>) {
    for k in FITS {
        b.remove(k);
    }
    let mut e = a.new(&format!("{pa}:{}", FITS[fit as usize]));
    if let Some((s, l)) = scale.filter(|s| s.0 < 1.) {
        e.set_attr("fontScale", &((s * 100_000.).round() as i64).to_string());
        e.set_attr("lnSpcReduction", &((l * 100_000.).round() as i64).to_string());
    }
    insert(b, e, BODY_ORDER);
}

/// Columns and rows of a table as wide and tall as its new box asks. `drawn` is how tall each row
/// was seen, that may be more than what it says; a table that is only moved keeps what it says.
pub(super) fn scale_table(f: &mut Elem, [_, _, w, h]: [f32; 4], drawn: &[f32]) {
    let Some(tbl) = more::table_mut(f) else { return };
    let scale = |v: Vec<&mut Elem>, k: &str, size: f32| {
        let old: Vec<f32> = v.iter().map(|e| more::num(Some(e), k)).collect();
        let sum: f32 = old.iter().sum();
        if sum <= 0. || size <= 0. || (sum - size).abs() < 0.05 {
            return;
        }
        for (e, x) in v.into_iter().zip(old) {
            e.set_attr(k, &emu((x * size / sum).max(1.)));
        }
    };
    if let Some(g) = tbl.child_mut("tblGrid") {
        scale(g.elems_mut().filter(|c| c.is("gridCol")).collect(), "w", w);
    }
    let mut rows: Vec<&mut Elem> = tbl.elems_mut().filter(|c| c.is("tr")).collect();
    if rows.len() == drawn.len() {
        if (drawn.iter().sum::<f32>() - h).abs() < 0.05 {
            return;
        }
        rows.iter_mut().zip(drawn).for_each(|(r, d)| r.set_attr("h", &emu(*d)));
    }
    scale(rows, "h", h);
}

impl Editor {
    /// Remembers how tall the rows of the tables were seen. Those that only have merged cells
    /// share what the others leave.
    pub(super) fn keep_rows(&mut self, i: usize, v: &[ShapeView]) {
        let Some(sid) = self.d(i).map(|d| d.sid) else { return };
        for t in v.iter().filter(|t| !t.cells.is_empty()) {
            let n = t.cells.iter().map(|c| c.row + c.rows).max().unwrap_or(0);
            let mut rows = vec![0.; n];
            t.cells.iter().filter(|c| c.rows == 1).for_each(|c| rows[c.row] = c.bbox[3]);
            for c in t.cells.iter().filter(|c| c.rows > 1) {
                let own = &mut rows[c.row..c.row + c.rows];
                let unknown = own.iter().filter(|h| **h == 0.).count();
                let rest = (c.bbox[3] - own.iter().sum::<f32>()).max(0.) / unknown.max(1) as f32;
                own.iter_mut().filter(|h| **h == 0.).for_each(|h| *h = rest);
            }
            self.drawn_rows.insert((sid, t.id), rows);
        }
    }
    /// Changes how the text sits in these shapes.
    pub fn set_text_frame(&mut self, i: usize, ids: &[u32], c: FrameChange) -> R<()> {
        if c == FrameChange::default() {
            return Ok(());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let mut n = 0;
            for id in ids {
                if !Self::shape_mut(&mut x.0, *id)?.is("sp") {
                    continue;
                }
                let body = Self::body(&mut x.0, *id, 0)?;
                let Some(mut tx) = x.0.root.find(body).cloned() else { continue };
                let pa = prefix(&mut x.0.root, A, "a");
                if tx.child("bodyPr").is_none() {
                    let b = x.0.new(&format!("{pa}:bodyPr"));
                    tx.children.insert(0, Child::E(b));
                }
                let b = tx.child_mut("bodyPr").expect("bodyPr");
                for (k, v) in ["lIns", "tIns", "rIns", "bIns"].into_iter().zip(c.insets) {
                    if let Some(v) = v {
                        b.set_attr(k, &emu(v.clamp(0., MAX_SIDE)));
                    }
                }
                if let Some(w) = c.wrap {
                    b.set_attr("wrap", if w { "square" } else { "none" });
                }
                if let Some(k) = c.anchor {
                    b.set_attr("anchor", ["t", "ctr", "b"][k as usize % 3]);
                }
                if let Some(on) = c.centered {
                    b.set_attr("anchorCtr", if on { "1" } else { "0" });
                }
                if let Some(k) = c.way {
                    b.set_attr("vert", ["horz", "vert", "vert270", "wordArtVert"][k as usize]);
                }
                if let Some(k) = c.columns {
                    b.set_attr("numCol", &k.clamp(1, 16).to_string());
                }
                if let Some(v) = c.gap {
                    b.set_attr("spcCol", &emu(v.clamp(0., MAX_SIDE)));
                }
                if let Some(f) = c.fit {
                    set_fit(&mut x.0, b, &pa, f, None);
                }
                if let Some(t) = x.0.root.find_mut(body) {
                    *t = tx;
                }
                n += 1;
            }
            if n == 0 { Err("elige antes una forma con texto".into()) } else { Ok(()) }
        })
    }
    /// Whether these shapes keep their proportions when resized.
    pub fn set_keep_ratio(&mut self, i: usize, ids: &[u32], on: bool) -> R<()> {
        self.put_locks(i, ids, &[("noChangeAspect", on)])
    }
    /// After writing in a shape: makes it as tall as its text, or its letters smaller, if that
    /// is how it is set. It belongs to the change just made. True if anything moved.
    pub fn refit(&mut self, i: usize, id: u32, f: &mut Fonts) -> R<bool> {
        if self.done.is_empty() {
            return Ok(false);
        }
        let (_, mut v) = self.draw_shape(i, id, f)?;
        let Some(t) = v.text.take().filter(|t| t.body != 0) else { return Ok(false) };
        match t.frame.fit {
            Fit::Grow if v.rotation == 0. && t.height > 1. => {
                let Some(b) = t.grown(v.bbox) else { return Ok(false) };
                let x = self.touch(i)?;
                let pa = prefix(&mut x.0.root, A, "a");
                let mut s = Self::shape_mut(&mut x.0, id)?.clone();
                set_xfrm(&mut x.0, &mut s, b, &pa);
                *Self::shape_mut(&mut x.0, id)? = s;
                stroke::reconnect(&mut x.0);
                Ok(true)
            }
            Fit::Shrink => {
                let far = |k: usize, t: &crate::TextView| (SCALES[k].0 - t.scale).abs() + (SCALES[k].1 - t.reduction).abs() / 10.;
                let now = (0..SCALES.len()).min_by(|a, b| far(*a, &t).total_cmp(&far(*b, &t))).unwrap_or(0);
                let mut k = now;
                // If the size asked for is not the one drawn, it did not fit either.
                let fits = |t: &crate::TextView, k: usize| t.height <= t.bbox[3] + 0.5 && t.scale > SCALES[k].0 - 0.038;
                let mut last = t;
                // Drawn smaller already, but the document does not say so yet.
                let mut written = false;
                // Down while it does not fit; otherwise up while it still would.
                if !fits(&last, k) {
                    while !fits(&last, k) && k + 1 < SCALES.len() {
                        k += 1;
                        last = self.at_scale(i, id, k, f)?;
                    }
                } else {
                    while k > 0 {
                        written |= k == now;
                        last = self.at_scale(i, id, k - 1, f)?;
                        if !fits(&last, k - 1) {
                            self.at_scale(i, id, k, f)?;
                            break;
                        }
                        k -= 1;
                    }
                }
                Ok(k != now || written)
            }
            _ => Ok(false),
        }
    }
    fn at_scale(&mut self, i: usize, id: u32, k: usize, f: &mut Fonts) -> R<crate::TextView> {
        let x = self.touch(i)?;
        let pa = prefix(&mut x.0.root, A, "a");
        let body = Self::body(&mut x.0, id, 0)?;
        if let Some(mut b) = x.0.root.find(body).and_then(|t| t.child("bodyPr")).cloned() {
            set_fit(&mut x.0, &mut b, &pa, Fit::Shrink, Some(SCALES[k]));
            if let Some(d) = x.0.root.find_mut(body).and_then(|t| t.child_mut("bodyPr")) {
                *d = b;
            }
        }
        self.draw_shape(i, id, f)?.1.text.ok_or_else(|| "el texto ya no está".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Spacing;

    fn xml(e: &mut Editor) -> String {
        String::from_utf8(e.xml(0).unwrap().0.write()).unwrap()
    }
    fn text(e: &mut Editor, f: &mut Fonts, id: u32) -> crate::TextView {
        e.draw(0, f).unwrap().1.into_iter().find(|s| s.id == id).unwrap().text.unwrap()
    }

    #[test]
    fn text_frame_goes_and_comes_back() {
        let (mut e, mut f) = (Editor::blank(), Fonts::default());
        let id = e.insert_text_box(0, [100., 100., 300., 60.]).unwrap();
        let was = text(&mut e, &mut f, id).frame;
        assert_eq!((was.fit, was.wrap, was.columns), (Fit::Grow, true, 1));
        let want = TextFrame { insets: [10., 20., 30., 40.], fit: Fit::Shrink, wrap: false, anchor: 2, centered: true, way: Way::Up, columns: 3, gap: 12. };
        let steps = e.done.len();
        e.set_text_frame(0, &[id], FrameChange::between(&was, &want)).unwrap();
        assert_eq!(e.done.len(), steps + 1);
        assert_eq!(text(&mut e, &mut f, id).frame, want);
        let b = e.bytes().unwrap();
        let mut e2 = Editor::new(b).unwrap();
        let id2 = e2.draw(0, &mut f).unwrap().1.last().unwrap().id;
        assert_eq!(text(&mut e2, &mut f, id2).frame, want);
        e.undo(false);
        assert_eq!(text(&mut e, &mut f, id).frame, was);
        // Nothing changed is not a step.
        let n = e.done.len();
        e.set_text_frame(0, &[id], FrameChange::between(&was, &was)).unwrap();
        assert_eq!(e.done.len(), n);
    }
    /// A box PowerPoint fitted to a font that is not here keeps its size when typing, and its lines are
    /// where they are painted.
    #[test]
    fn a_missing_font_does_not_make_boxes_grow() {
        let (mut e, mut f) = (Editor::blank(), Fonts::default());
        let was = 5. * 18. * 1.212 + 7.2;
        let id = e.insert_text_box(0, [100., 100., 300., was]).unwrap();
        let body = text(&mut e, &mut f, id).body;
        let font = [TextFormat::Font("Nothing Like It".into()), TextFormat::Size(18.)];
        e.write(0, id, body, BodyPos::default(), BodyPos::default(), "one\ntwo\nthree\nfour\nfive", &font).unwrap();
        let t = text(&mut e, &mut f, id);
        let own = f.find("Nothing Like It", false, false).line(false);
        assert!((t.height - 5. * 18. * (own.0 + own.1) - 7.2).abs() < 0.1 && t.height < was + 0.1, "{}", t.height);
        e.refit(0, id, &mut f).unwrap();
        // The same places when typing and when showing or printing the slide.
        let tops: Vec<f32> = text(&mut e, &mut f, id).checkpoints.iter().map(|h| h.y + own.0 * 18.).collect();
        let bases: Vec<f32> = e.page(0, &mut f).unwrap().commands.iter().filter_map(|c| if let render::Command::Text { y, .. } = c { Some(*y) } else { None }).collect();
        assert_eq!(bases.len(), 5);
        assert!(tops.iter().zip(&bases).all(|(a, b)| (a - b).abs() < 0.1), "{tops:?} {bases:?}");
    }
    /// All the columns count: the letters get smaller only when what is left over does not fit in the last one.
    #[test]
    fn columns_are_filled_before_the_letters_shrink() {
        let (mut e, mut f) = (Editor::blank(), Fonts::default());
        let id = e.insert_text_box(0, [100., 100., 400., 100.]).unwrap();
        let body = text(&mut e, &mut f, id).body;
        let was = text(&mut e, &mut f, id).frame;
        e.set_text_frame(0, &[id], FrameChange::between(&was, &TextFrame { fit: Fit::Shrink, columns: 2, gap: 20., ..was })).unwrap();
        let lines = |n: usize| (0..n).map(|k| format!("line {k}")).collect::<Vec<_>>().join("\n");
        e.write(0, id, body, BodyPos::default(), BodyPos::default(), &lines(8), &[]).unwrap();
        e.refit(0, id, &mut f).unwrap();
        let t = text(&mut e, &mut f, id);
        assert_eq!(t.scale, 1.);
        let in_second = |t: &crate::TextView| {
            let v: std::collections::BTreeSet<usize> = t.checkpoints.iter().filter(|h| h.x > 300.).map(|h| h.para).collect();
            v.len()
        };
        assert_eq!(in_second(&t), 4);
        // More than both can hold: smaller, and the second one still in use.
        let end = e.text_end(0, body);
        e.write(0, id, body, end, end, &format!("\n{}", lines(5)), &[]).unwrap();
        e.refit(0, id, &mut f).unwrap();
        let t = text(&mut e, &mut f, id);
        assert!(t.scale < 1. && t.scale > 0.6 && in_second(&t) >= 5, "{} {}", t.scale, in_second(&t));
        assert!(t.checkpoints.iter().all(|h| h.y + h.h < 201.));
        // A box that grows is as high as its columns, and no more.
        let was = t.frame;
        e.set_text_frame(0, &[id], FrameChange::between(&was, &TextFrame { fit: Fit::Grow, ..was })).unwrap();
        e.refit(0, id, &mut f).unwrap();
        let t = text(&mut e, &mut f, id);
        assert!(t.height < 7. * 18. * 1.3 + 7.2 && in_second(&t) == 6, "{} {}", t.height, in_second(&t));
    }
    #[test]
    fn grows_and_shrinks_with_its_text() {
        let (mut e, mut f) = (Editor::blank(), Fonts::default());
        let id = e.insert_text_box(0, [100., 100., 200., 30.]).unwrap();
        let body = text(&mut e, &mut f, id).body;
        e.write(0, id, body, BodyPos::default(), BodyPos::default(), "uno\ndos\ntres\ncuatro", &[]).unwrap();
        assert!(e.refit(0, id, &mut f).unwrap());
        assert!(!e.refit(0, id, &mut f).unwrap(), "it already fits");
        let h = |e: &mut Editor, f: &mut Fonts| e.draw(0, f).unwrap().1.iter().find(|s| s.id == id).unwrap().bbox[3];
        assert!(h(&mut e, &mut f) > 80.);
        // The growth and the typing are one step.
        e.undo(false);
        assert!((h(&mut e, &mut f) - 30.).abs() < 0.1);
        e.undo(true);
        // Smaller letters instead.
        let was = text(&mut e, &mut f, id).frame;
        e.set_boxes(0, &[(id, [100., 100., 200., 60.])]).unwrap();
        e.set_text_frame(0, &[id], FrameChange::between(&was, &TextFrame { fit: Fit::Shrink, ..was })).unwrap();
        assert!(e.refit(0, id, &mut f).unwrap());
        let t = text(&mut e, &mut f, id);
        assert!(t.scale < 1. && t.height <= 60.5, "{} {}", t.scale, t.height);
        assert!(xml(&mut e).contains("lnSpcReduction=\"20000\""));
        // With less text the letters recover their size.
        let end = e.text_end(0, t.body);
        e.delete_text(0, id, t.body, BodyPos { p: 0, i: 3 }, end).unwrap();
        assert!(e.refit(0, id, &mut f).unwrap());
        assert_eq!(text(&mut e, &mut f, id).scale, 1.);
    }
    /// Turned text grows across: it was the height that changed, and its words were broken.
    #[test]
    fn a_box_of_turned_text_grows_in_width() {
        for (way, side) in [(Way::Down, 1.), (Way::Up, 0.)] {
            let (mut e, mut f) = (Editor::blank(), Fonts::default());
            let id = e.insert_text_box(0, [100., 100., 40., 150.]).unwrap();
            let was = text(&mut e, &mut f, id);
            e.set_text_frame(0, &[id], FrameChange::between(&was.frame, &TextFrame { way, ..was.frame })).unwrap();
            e.write(0, id, was.body, BodyPos::default(), BodyPos::default(), "uno\ndos\ntres\ncuatro", &[]).unwrap();
            assert!(e.refit(0, id, &mut f).unwrap());
            assert!(!e.refit(0, id, &mut f).unwrap(), "it already fits");
            let b = e.draw(0, &mut f).unwrap().1.iter().find(|s| s.id == id).unwrap().bbox;
            assert!(b[2] > 80. && (b[1], b[3]) == (100., 150.), "{b:?}");
            // The first line stays where it was.
            assert!((b[0] + b[2] * side - 100. - 40. * side).abs() < 0.1, "{b:?}");
        }
    }
    #[test]
    fn what_should_fit_and_does_not_say_how_is_drawn_smaller() {
        let (mut e, mut f) = (Editor::blank(), Fonts::default());
        let id = e.insert_text_box(0, [100., 100., 200., 60.]).unwrap();
        let body = text(&mut e, &mut f, id).body;
        e.write(0, id, body, BodyPos::default(), BodyPos::default(), "uno\ndos\ntres\ncuatro", &[]).unwrap();
        let was = text(&mut e, &mut f, id).frame;
        e.set_text_frame(0, &[id], FrameChange::between(&was, &TextFrame { fit: Fit::Shrink, ..was })).unwrap();
        assert!(!xml(&mut e).contains("fontScale"));
        let t = text(&mut e, &mut f, id);
        assert!(t.scale < 1. && t.height <= 60.5, "{} {}", t.scale, t.height);
        // Its fonts are still the ones asked for, but it is drawn in whole points, as in LibreOffice.
        assert_eq!(t.paragraphs[0].letter.size, 18.);
        assert_eq!(t.checkpoints[0].size.fract(), 0.);
    }
    #[test]
    fn a_table_is_as_tall_as_its_rows() {
        let mut e = Editor::blank();
        let mut f = Fonts::default();
        let id = e.insert_table(0, 3, 2).unwrap();
        // Its frame says more than its rows, as LibreOffice writes it.
        let x = e.touch(0).unwrap();
        let s = Editor::shape_mut(&mut x.0, id).unwrap();
        s.child_mut("xfrm").unwrap().child_mut("ext").unwrap().set_attr("cy", &emu(500.));
        let heights = |e: &mut Editor| -> Vec<f32> {
            let x = e.touch(0).unwrap();
            more::table_mut(Editor::shape_mut(&mut x.0, id).unwrap()).unwrap().elems().filter(|r| r.is("tr")).map(|r| more::num(Some(r), "h")).collect()
        };
        let near = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1);
        let was = heights(&mut e);
        let tall: f32 = was.iter().sum();
        let mut b = e.draw_shape(0, id, &mut f).unwrap().1.bbox;
        assert!((b[3] - tall).abs() < 0.1, "{b:?} {tall}");
        b[0] += 10.;
        e.set_boxes(0, &[(id, b)]).unwrap();
        assert!(near(&heights(&mut e), &was), "moving it leaves its rows");
        // A row that grows with its text does not make the others grow when it is moved.
        let v = e.draw_shape(0, id, &mut f).unwrap().1;
        e.write(0, id, v.cells[0].text.body, Default::default(), Default::default(), "a\nb\nc\nd", &[]).unwrap();
        for _ in 0..3 {
            let mut c = e.draw_shape(0, id, &mut f).unwrap().1.bbox;
            assert!(c[3] > b[3] + 20., "{c:?}");
            c[1] += 5.;
            e.set_boxes(0, &[(id, c)]).unwrap();
            assert!(near(&heights(&mut e), &was));
        }
        // Made twice as tall, each row is.
        let mut c = e.draw_shape(0, id, &mut f).unwrap().1.bbox;
        c[3] *= 2.;
        e.set_boxes(0, &[(id, c)]).unwrap();
        let now = heights(&mut e);
        assert!((now.iter().sum::<f32>() - c[3]).abs() < 0.2 && (now[1] - 2. * was[1]).abs() < 0.2, "{now:?}");
        assert!((e.draw_shape(0, id, &mut f).unwrap().1.bbox[3] - c[3]).abs() < 0.2);
    }
    #[test]
    fn a_table_takes_the_size_of_its_box() {
        let (mut e, mut f) = (Editor::blank(), Fonts::default());
        let id = e.insert_table(0, 2, 2).unwrap();
        e.set_boxes(0, &[(id, [50., 60., 400., 100.])]).unwrap();
        let s = xml(&mut e);
        assert_eq!(s.matches(&format!("<a:gridCol w=\"{}\"/>", emu(200.))).count(), 2, "{s}");
        assert_eq!(s.matches(&format!("<a:tr h=\"{}\">", emu(50.))).count(), 2, "{s}");
        let v = e.draw(0, &mut f).unwrap().1;
        let c = &v.iter().find(|s| s.id == id).unwrap().cells;
        assert!((c[3].bbox[0] - 250.).abs() < 0.1 && (c[3].bbox[1] - 110.).abs() < 0.1);
        // Moving it leaves its columns alone.
        e.set_boxes(0, &[(id, [70., 60., 400., 100.])]).unwrap();
        assert!(xml(&mut e).contains(&format!("<a:gridCol w=\"{}\"/>", emu(200.))));
    }
    #[test]
    fn spacing_indents_signs_and_baseline() {
        let (mut e, mut f) = (Editor::blank(), Fonts::default());
        let id = e.insert_text_box(0, [100., 100., 300., 60.]).unwrap();
        let body = text(&mut e, &mut f, id).body;
        e.write(0, id, body, BodyPos::default(), BodyPos::default(), "uno\ndos", &[]).unwrap();
        e.paragraphs(0, id, body, 0, 1, ParaFormat::Spacing { line: Some(Spacing::Lines(1.5)), before: Some(Spacing::Points(6.)), after: None }, &[]).unwrap();
        e.paragraphs(0, id, body, 0, 0, ParaFormat::Sign('✓'), &[(0, 0)]).unwrap();
        e.paragraphs(0, id, body, 0, 0, ParaFormat::Indent { left: Some(40.), first: Some(-20.) }, &[]).unwrap();
        e.paragraphs(0, id, body, 1, 1, ParaFormat::Number("romanLcPeriod", 4), &[(0, 0)]).unwrap();
        e.format_value(0, id, body, BodyPos { p: 1, i: 0 }, BodyPos { p: 1, i: 3 }, &TextFormat::Baseline(30)).unwrap();
        let t = text(&mut e, &mut f, id);
        let (p, q) = (&t.paragraphs[0], &t.paragraphs[1]);
        assert_eq!((p.line, p.before, p.after), (Spacing::Lines(1.5), Spacing::Points(6.), Spacing::Lines(0.)));
        assert_eq!((p.sign.as_str(), p.left, p.indent, p.bullet), ("✓", 40., -20., 1));
        assert_eq!((q.sign.as_str(), q.start, q.bullet, q.letter.rise), ("romanLcPeriod", 4, 2, 30));
        // Another sign keeps the indents.
        e.paragraphs(0, id, body, 0, 0, ParaFormat::Sign('–'), &[(0, 1)]).unwrap();
        assert_eq!(text(&mut e, &mut f, id).paragraphs[0].left, 40.);
        e.format_value(0, id, body, BodyPos { p: 1, i: 0 }, BodyPos { p: 1, i: 3 }, &TextFormat::Baseline(0)).unwrap();
        assert!(!xml(&mut e).contains("baseline"));
    }
}
