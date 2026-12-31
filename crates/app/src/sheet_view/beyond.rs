//! What is printed out of its cells: the comments that are always shown, beside theirs, and the text
//! that comes out of a shape.
use super::*;

/// Most comments printed in their place on a sheet, and shapes looked at to find out if their text comes out.
const MAX_NOTES: usize = 10_000;
const MAX_SHAPES: usize = 2000;
/// Size of the letters of a comment, height of its lines, how wide it is as a rule and when it is long, in
/// pixels at the size of the sheet.
const LETTER: f32 = 13.;
const LINE: f64 = 18.;
const WIDTH: f32 = 200.;
const LONG: (usize, f32) = (20, 420.);
/// What a line may be out of its shape without counting: the room under its letters.
const SPARE: f64 = 2.;

/// A comment beside its cell. Its box is in pixels of the sheet, with columns as wide as they are printed.
pub(super) struct Note {
    pub place: [f64; 4],
    lines: Vec<String>,
}
/// What is out of the cells and the shapes of a sheet.
#[derive(Default)]
pub(super) struct Beyond {
    pub notes: Vec<Note>,
    /// The object, and the box of the text that comes out of it.
    pub texts: Vec<(usize, [f64; 4])>,
}
impl Beyond {
    pub fn boxes(&self) -> impl Iterator<Item = [f64; 4]> + '_ {
        self.notes.iter().map(|n| n.place).chain(self.texts.iter().map(|t| t.1))
    }
    pub fn of(&self, object: usize) -> Option<[f64; 4]> {
        self.texts.binary_search_by_key(&object, |t| t.0).ok().map(|k| self.texts[k].1)
    }
}
/// Those of the sheet that a view for paper has, that does not change.
#[derive(Default)]
pub(super) struct Found(RefCell<Option<(usize, f64, Arc<Beyond>)>>);
impl Found {
    fn get(&self, idx: usize, wider: f64) -> Option<Arc<Beyond>> {
        self.0.borrow().as_ref().filter(|x| x.0 == idx && x.1 == wider).map(|x| x.2.clone())
    }
}

/// The box around what some letters take, `None` if there are none.
fn letters_box(o: &[Command]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    for c in o {
        let Command::Text { x, y, size, shape, rotation, .. } = c else { continue };
        if shape.text.trim().is_empty() {
            continue;
        }
        let (sin, cos) = rotation.to_radians().sin_cos();
        let w = shape.width * size;
        for (along, up) in [(0., 0.75), (w, 0.75), (0., -0.2), (w, -0.2)] {
            let up = up * size;
            let p = (x + along * cos - up * sin, y - along * sin - up * cos);
            let e = b.get_or_insert([p.0, p.1, p.0, p.1]);
            *e = [e[0].min(p.0), e[1].min(p.1), e[2].max(p.0), e[3].max(p.1)];
        }
    }
    b
}

impl SheetView {
    /// The comments of a sheet that are printed in their place and the texts that come out of its shapes, with
    /// the columns that much wider.
    pub(super) fn beyond(&self, h: &Arc<Sheet>, wider: f64, f: &mut Fonts) -> Arc<Beyond> {
        if let Some(b) = self.found.get(self.idx, wider) {
            return b;
        }
        let b = Arc::new(Beyond { notes: self.notes_in_place(h, wider, f), texts: self.texts_out(h, wider, f) });
        if self.paper {
            *self.found.0.borrow_mut() = Some((self.idx, wider, b.clone()));
        }
        b
    }
    fn notes_in_place(&self, h: &Sheet, wider: f64, f: &mut Fonts) -> Vec<Note> {
        if !h.print.notes_in_place {
            return vec![];
        }
        let face = f.find("Carlito", false, false);
        let shown = h.visible_notes.iter().filter(|p| h.height.size(p.0) > 0. && h.width.size(p.1) > 0.).take(MAX_NOTES);
        shown.filter_map(|p| {
            let text = self.comment_of(h, *p)?.trim_end().replace('\r', "").replace('\t', "    ");
            let mut starts = crate::ui::wrap_text(f, &face, &text, WIDTH, LETTER);
            if starts.len() > LONG.0 {
                starts = crate::ui::wrap_text(f, &face, &text, LONG.1, LETTER);
            }
            let ends = starts.iter().skip(1).copied().chain([text.len()]);
            let lines: Vec<String> = starts.iter().zip(ends).map(|(a, b)| text[*a..b].trim_end().to_string()).collect();
            let w = lines.iter().map(|l| f.width(&face, l) * LETTER).fold(0f32, f32::max) as f64 + 16.;
            let r = h.merged_at(p.0, p.1).unwrap_or(Range::single(p.0, p.1));
            let (x, y) = (h.width.pos(r.c1 + 1) + 14. / wider, (h.height.pos(r.f0) - 4.).max(0.));
            Some(Note { place: [x, y, w / wider, lines.len() as f64 * LINE + 10.], lines })
        })
        .collect()
    }
    /// The texts that do not fit in their shape and go on out of it. Excel cuts them unless told otherwise.
    fn texts_out(&self, h: &Sheet, wider: f64, f: &mut Fonts) -> Vec<(usize, [f64; 4])> {
        let mut left = MAX_SHAPES;
        let mut v = vec![];
        for (i, o) in h.objects.iter().enumerate().filter(|o| !o.1.hidden) {
            if !matches!(o.content, Content::Shape(_) | Content::Group(_)) {
                continue;
            }
            let ((a, b), (c, d)) = (ends(o.anchor, h, false, wider), ends(o.anchor, h, true, 1.));
            let pt = shapes::PT as f64;
            let whole = [0., 0., ((b - a) * wider / pt) as f32, ((d - c) / pt) as f32];
            let mut out: Option<[f32; 4]> = None;
            let mut look = |s: &spreadsheet::shapes::Shape, [x, y, w, t]: Rect| {
                if left == 0 || w <= 0. || t <= 0. || !shapes::may_come_out(s) {
                    return;
                }
                left -= 1;
                let linked = self.workbook.with_its_cell(self.idx, s);
                let Some(q) = shapes::letters_at(linked.as_ref().unwrap_or(s), (w, t), &self.workbook.styles.theme, f).and_then(|o| letters_box(&o)) else { return };
                let q = [q[0] + x, q[1] + y, q[2] + x, q[3] + y];
                out = Some(out.map_or(q, |e| [e[0].min(q[0]), e[1].min(q[1]), e[2].max(q[2]), e[3].max(q[3])]));
            };
            match &o.content {
                Content::Shape(s) => look(s, whole),
                Content::Group(g) => g.placed(whole).for_each(|(b, c)| if let Content::Shape(s) = &*c { look(s, b) }),
                _ => {}
            }
            let Some(q) = out.map(|q| q.map(|v| v as f64 * pt)) else { continue };
            let (mut x0, mut x1) = (a + q[0] / wider, a + q[2] / wider);
            if h.rtl {
                // It is turned over in its place.
                (x0, x1) = (a + b - x1, a + b - x0);
            }
            let (y0, y1) = (c + q[1], c + q[3]);
            let ((sx0, sx1), (sy0, sy1)) = seen_ends(o, h, wider);
            if x0 < sx0 - SPARE || y0 < sy0 - SPARE || x1 > sx1 + SPARE || y1 > sy1 + SPARE {
                v.push((i, [x0, y0, x1 - x0, y1 - y0]));
            }
        }
        v
    }
    /// The comments that are over the cells between `edges`, where they are printed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_notes(&self, h: &Sheet, beyond: &Beyond, xd: &dyn Fn(f64) -> f32, yd: &dyn Fn(f64) -> f32, edges: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        if beyond.notes.is_empty() {
            return;
        }
        let face = f.find("Carlito", false, false);
        let gap = 14. * z;
        for n in &beyond.notes {
            let [x, y, w, t] = n.place;
            let b = [xd(x), yd(y), xd(x + w) - xd(x), yd(y + t) - yd(y)];
            if b[0] > edges[2] || b[1] > edges[3] || b[0] + b[2] < edges[0] || b[1] + b[3] < edges[1] {
                continue;
            }
            // From the corner of its cell.
            o.push(Command::Line { x0: b[0] - gap, y0: b[1] + 4. * z, x1: b[0], y1: b[1] + 8. * z, thickness: z, color: 0x404040, dash: Dash::Solid });
            let from = o.len();
            o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: 0xFFFFE1 });
            o.extend(frame(b[0], b[1], b[2], b[3], z, 0x808080));
            for (i, l) in n.lines.iter().enumerate().filter(|l| !l.1.is_empty()) {
                let y = b[1] + (18. + i as f32 * LINE as f32) * z;
                o.push(Command::Text { x: b[0] + 8. * z, y, size: LETTER * z, color: 0, shape: f.shape_text(&face, l), rotation: 0. });
            }
            if h.rtl {
                // The page is turned over later, and what they say is read as always.
                mirror::commands(&mut o[from..], b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use layout::Page;
    use spreadsheet::edit::Editor;
    use spreadsheet::pages::{PageLook, PageSize};

    fn book(cells: Vec<(u32, u32, String)>) -> (Workbook, Editor) {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, cells).unwrap();
        (l, e)
    }
    fn pages(l: &Workbook) -> Vec<Page> {
        SheetView::pages_with(l.clone(), true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None).0
    }
    fn texts(p: &Page) -> Vec<(String, f32, f32)> {
        p.commands.iter().filter_map(|c| if let Command::Text { x, y, shape, .. } = c { Some((shape.text.to_string(), *x, *y)) } else { None }).collect()
    }
    fn read(x: Vec<u8>) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(x).unwrap(), &mut |_| {}).unwrap()
    }
    const SIZE: PageSize = PageSize { fit: None, scale: 1., rows: None, cols: None };

    /// Only those that are shown, only if the sheet asks for it, beside their cell and in pages of their own if they are after the last one.
    #[test]
    fn shown_comments_are_printed_in_their_place() {
        let (mut l, mut e) = book(vec![(0, 0, "one".into())]);
        for (at, text, show) in [((1, 1), "seen", true), ((3, 1), "hidden", false), ((80, 1), "far", true)] {
            e.set_comment(&mut l, 0, at, Some(text.into())).unwrap();
            e.show_comment(&mut l, 0, at, show).unwrap();
        }
        let said = |l: &Workbook| pages(l).iter().map(|p| texts(p).into_iter().map(|t| t.0).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(said(&l), [["one"]]);
        e.set_pages(&mut l, 0, SIZE, PageLook { notes_in_place: true, ..Default::default() }).unwrap();
        assert_eq!(said(&l), [vec!["one", "seen"], vec!["far"]]);
        // At the right of its cell, that ends after two columns.
        let p = pages(&l);
        let m = l.sheets[0].print.margin;
        let t = &texts(&p[0])[1];
        assert!(t.1 > m[0] + 2. * 51.5 && t.1 < m[0] + 2. * 51.6 + 20. && t.2 > m[2] + 15. && t.2 < m[2] + 32., "{t:?}");
        // In a sheet from right to left, at the other side, and it is read as always.
        let mut r = l.clone();
        Arc::make_mut(&mut r.sheets[0]).rtl = true;
        let p = pages(&r);
        assert!(texts(&p[0])[1].1 < p[0].width - m[1] - 2. * 51.5);
        // Saved in both formats. A file says one thing or the other.
        let x = e.bytes(&l).unwrap();
        let ods = |x: &[u8]| odf::sheets::from_xlsx(x).unwrap().bytes;
        let back = |o: &[u8]| read(odf::sheets::to_xlsx(o).unwrap().bytes);
        for l in [read(x.clone()), back(&ods(&x))] {
            assert!(l.sheets[0].print.notes_in_place && !l.sheets[0].print.comments);
            assert_eq!(said(&l), [vec!["one", "seen"], vec!["far"]]);
        }
        for look in [PageLook::default(), PageLook { comments: true, ..Default::default() }, PageLook { comments: true, notes_in_place: true, ..Default::default() }] {
            e.set_pages(&mut l, 0, SIZE, look).unwrap();
            let x = e.bytes(&l).unwrap();
            for l in [&l, &read(x.clone()), &back(&ods(&x))] {
                assert_eq!((l.sheets[0].print.comments, l.sheets[0].print.notes_in_place), (look.comments, false));
            }
        }
    }

    /// What comes out of a shape, after the last row or in the next page, is printed; what Excel cuts is cut.
    #[test]
    fn the_text_that_comes_out_of_a_shape_is_printed() {
        let lines: Vec<String> = (1..=12).map(|i| format!("line{i}")).collect();
        let printed = |row: u32, over: &str| {
            let (mut l, mut e) = book(vec![(0, 0, "x".into())]);
            let y = row as f64 * 20.;
            e.insert_shape(&mut l, 0, [70., y, 200., 60.], &spreadsheet::shapes::Shape { text: lines.join("\n"), size: 11., ..spreadsheet::shapes::Shape::new("rect") }).unwrap();
            let x = e.bytes(&l).unwrap();
            let mut q = ooxml::Package::from_bytes(x).unwrap();
            let part = "xl/drawings/drawing1.xml";
            let d = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap();
            assert!(d.contains("vertOverflow=\"clip\""));
            q.set(part, d.replace("vertOverflow=\"clip\"", &format!("vertOverflow=\"{over}\"")).replace("anchor=\"ctr\"", "anchor=\"t\"").into_bytes());
            let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            // Those whose line is inside of the clip of the page.
            pages(&l).iter().map(|p| {
                let clip = p.commands.iter().find_map(|c| if let Command::Clip { y, h, .. } = c { Some((*y, y + h)) } else { None }).unwrap();
                texts(p).into_iter().filter(|t| t.0.starts_with("line") && t.2 > clip.0 + 5. && t.2 < clip.1).count()
            }).collect::<Vec<_>>()
        };
        assert_eq!(printed(2, "overflow"), [12]);
        assert!(printed(2, "clip")[0] < 6);
        // Where the page ends, the rest goes on in the next one.
        let v = printed(44, "overflow");
        assert!(v.len() == 2 && v[0] > 0 && v[1] > 0 && v.iter().sum::<usize>() >= 11, "{v:?}");
    }

    /// The same with one of a group, with what the group is moved and scaled.
    #[test]
    fn the_text_that_comes_out_of_a_shape_of_a_group_is_printed() {
        let (mut l, mut e) = book(vec![(0, 0, "x".into())]);
        let shape = |text: &str| spreadsheet::shapes::Shape { text: text.into(), size: 11., ..spreadsheet::shapes::Shape::new("rect") };
        let lines: Vec<String> = (1..=12).map(|i| format!("line{i}")).collect();
        let a = e.insert_shape(&mut l, 0, [70., 800., 200., 60.], &shape(&lines.join("\n"))).unwrap();
        let b = e.insert_shape(&mut l, 0, [300., 800., 100., 60.], &shape("beside")).unwrap();
        e.group_items(&mut l, 0, &[a, b]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let part = "xl/drawings/drawing1.xml";
        let d = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap();
        assert!(d.contains("grpSp") && d.contains("vertOverflow=\"clip\""));
        let mut printed = |over: &str| {
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            q.set(part, d.replace("vertOverflow=\"clip\"", &format!("vertOverflow=\"{over}\"")).replace("anchor=\"ctr\"", "anchor=\"t\"").into_bytes());
            let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            assert!(l.sheets[0].objects.iter().any(|o| matches!(o.content, Content::Group(_))));
            pages(&l).iter().map(|p| {
                let clip = p.commands.iter().find_map(|c| if let Command::Clip { y, h, .. } = c { Some((*y, y + h)) } else { None }).unwrap();
                texts(p).into_iter().filter(|t| t.0.starts_with("line") && t.2 > clip.0 + 5. && t.2 < clip.1).count()
            }).sum::<usize>()
        };
        let whole = printed("overflow");
        assert!(whole >= 11, "{whole}");
        assert!(printed("clip") < 6);
    }
}
