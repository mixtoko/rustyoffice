//! Pictures, charts, tables and media put on a slide take the place of an empty content
//! placeholder, instead of covering the title and leaving its hint underneath.
use super::*;

/// How what is inserted fits in the placeholder.
#[derive(Clone, Copy)]
pub(in crate::ui) enum Fit {
    /// Whole and in proportion, no larger than its own size in points.
    Natural(f32, f32),
    /// As wide as it and this tall, from the top.
    Width(f32),
    /// All of it.
    Fill,
}
impl Fit {
    /// A picture of this size in pixels.
    pub fn pixels(w: u32, h: u32) -> Fit {
        Fit::Natural(w.max(1) as f32 * 0.75, h.max(1) as f32 * 0.75)
    }
}

/// The order that fills an empty placeholder that is not for text.
pub(super) fn asks_for(kind: &str) -> Option<Action> {
    Some(match kind {
        "pic" | "clipArt" => Action::Image,
        "chart" => Action::Dialog(crate::ui::dialog::Act::Open(crate::ui::dialog::Open::NewChart)),
        "tbl" => Action::TableMenu,
        "dgm" => Action::Shared(crate::ui::shared::Cmd::Diagram),
        "media" => Action::Impress(Op::Extra(OpX::InsertMedia)),
        _ => return None,
    })
}
/// A placeholder that shows its hint.
fn is_empty(f: &ShapeView) -> bool {
    f.placeholder.is_some() && !f.track.is_empty()
}
/// Those of the date, the footer and the slide number are not filled in by hand, and the empty one of
/// a picture or a chart waits for it.
fn is_text(f: &ShapeView) -> bool {
    f.text.is_some() && f.placeholder.as_deref().is_some_and(|k| !matches!(k, "dt" | "ftr" | "sldNum" | "hdr") && !(is_empty(f) && asks_for(k).is_some()))
}

/// One that takes an object.
pub(super) fn takes(f: &ShapeView) -> bool {
    let kind = f.placeholder.as_deref().unwrap_or_default();
    // A `body` can be a line under a picture: only when it is large.
    is_empty(f) && f.rotation == 0. && (matches!(kind, "obj" | "pic" | "tbl" | "chart" | "media" | "clipArt" | "dgm") || kind == "body" && f.bbox[3] > 150.)
}

/// The box with its centre on a point, without leaving the page if it fits in it.
pub(in crate::ui) fn centred([_, _, w, h]: [f32; 4], (x, y): (f32, f32), (pw, ph): (f32, f32)) -> [f32; 4] {
    let within = |p: f32, side: f32, page: f32| if side <= page { (p - side / 2.).clamp(0., page - side) } else { p - side / 2. };
    [within(x, w, pw), within(y, h, ph), w, h]
}

/// The box under a title at the top of the page that it would cover, smaller if it has to be.
fn below([x, y, w, h]: [f32; 4], [tx, ty, tw, th]: [f32; 4], (_, ph): (f32, f32)) -> Option<[f32; 4]> {
    let (top, bottom) = (ty + th, ph * 0.95);
    let covers = x < tx + tw && tx < x + w && y < top && ty < y + h;
    if !covers || top > ph * 0.45 {
        return None;
    }
    let k = ((bottom - top) / h).min(1.);
    Some([x + w * (1. - k) / 2., top + (bottom - top - h * k) / 2., w * k, h * k])
}

impl SlidesView {
    /// The empty placeholder that takes an object: the one selected or the first one; dropped on
    /// a point, only what is there.
    pub(in crate::ui) fn object_place(&self, at: Option<(f32, f32)>) -> Option<(u32, [f32; 4])> {
        if self.in_master() || self.in_group() {
            return None;
        }
        let v = self.shapes();
        if let Some((x, y)) = at {
            return v.iter().rev().filter(|f| takes(f)).find(|f| inside(f.bbox, x, y)).map(|f| (f.id, f.bbox));
        }
        v.iter().filter(|f| takes(f)).find(|f| self.sel.contains(&f.id)).or_else(|| {
            // One made for objects before the text next to it.
            let mut all = v.iter().filter(|f| takes(f));
            all.clone().find(|f| f.placeholder.as_deref() != Some("body")).or_else(|| all.next())
        }).map(|f| (f.id, f.bbox))
    }
    /// Inserts what `put` makes, in an empty placeholder if there is one, as one step to undo, and selects it.
    pub(in crate::ui) fn insert_object(&mut self, f: &mut Fonts, fit: Fit, put: impl FnOnce(&mut Editor, usize, &mut Fonts) -> Result<u32, String>) -> Result<u32, String> {
        self.insert_object_at(f, fit, None, put)
    }
    /// The same, centred on a point of the slide if it is given.
    pub(in crate::ui) fn insert_object_at(&mut self, f: &mut Fonts, fit: Fit, at: Option<(f32, f32)>, put: impl FnOnce(&mut Editor, usize, &mut Fonts) -> Result<u32, String>) -> Result<u32, String> {
        self.leave_text();
        self.ensure(f);
        let (place, i) = (self.object_place(at), self.current);
        let page = self.sizes();
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        let id = put_in_place(e, f, (i, page), place, (fit, at), put)?;
        self.sel = vec![id];
        Ok(id)
    }
    /// Pastes shapes and chooses them. A picture alone takes the place of an empty placeholder, as an inserted one.
    pub(in crate::ui) fn paste_in_place(&mut self, f: &mut Fonts, paste: impl FnOnce(&mut Editor, usize) -> Result<Vec<u32>, String>) -> Result<(), String> {
        self.leave_text();
        self.ensure(f);
        let (place, i) = (self.object_place(None), self.current);
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        self.sel = e.group(|e| {
            let ids = paste(e, i)?;
            if let (Some((old, [x, y, w, h])), &[id]) = (place, &ids[..]) {
                let shown = if e.loose_picture(i, id) { e.draw(i, f)?.1.into_iter().find(|s| s.id == id) } else { None };
                if let Some(s) = shown {
                    let ([_, _, a, b], (sin, cos)) = (s.bbox, s.rotation.to_radians().sin_cos());
                    let (sin, cos) = (sin.abs(), cos.abs());
                    let k = (w / (a * cos + b * sin).max(0.01)).min(h / (a * sin + b * cos).max(0.01)).min(1.);
                    // One that is not to be moved stays over it.
                    if e.set_boxes(i, &[(id, [x + (w - a * k) / 2., y + (h - b * k) / 2., a * k, b * k])]).is_ok() {
                        e.take_out(i, &[old])?;
                    }
                }
            }
            Ok(ids)
        })?;
        Ok(())
    }
    /// Inserts what `put` makes in slide `i` while the user goes on with something else, there or in another
    /// one: what is chosen and the text being typed stay as they are.
    pub(in crate::ui) fn insert_apart(&mut self, f: &mut Fonts, i: usize, fit: Fit, put: impl FnOnce(&mut Editor, usize, &mut Fonts) -> Result<u32, String>) -> Result<u32, String> {
        let page = self.size_of(i);
        let mut used = if i == self.current { self.sel.clone() } else { vec![] };
        used.extend(self.text.as_ref().map(|t| t.shape));
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        // In the slide, and not in a group of it that was entered meanwhile.
        let groups = e.inside_of().filter(|d| d.0 == i).map_or(vec![], |d| d.1.to_vec());
        if !groups.is_empty() {
            e.leave_groups();
        }
        let r = e.draw(i, f).and_then(|(_, shapes)| {
            let place = shapes.iter().find(|s| takes(s) && !used.contains(&s.id)).map(|s| (s.id, s.bbox));
            put_in_place(e, f, (i, page), place, (fit, None), put)
        });
        for g in groups {
            e.enter_group(i, g)?;
        }
        r
    }
}
/// Puts an object in slide `i`, in the place of an empty placeholder if there is one, as one step to undo.
fn put_in_place(e: &mut Editor, f: &mut Fonts, (i, page): (usize, (f32, f32)), place: Option<(u32, [f32; 4])>, (fit, at): (Fit, Option<(f32, f32)>), put: impl FnOnce(&mut Editor, usize, &mut Fonts) -> Result<u32, String>) -> Result<u32, String> {
    e.group(|e| {
        let id = put(e, i, f)?;
        let Some((old, [x, y, w, h])) = place else {
            if at.is_none() && matches!(fit, Fit::Natural(..)) {
                return Ok(id);
            }
            let shapes = e.draw(i, f)?.1;
            let c = shapes.iter().find(|s| s.id == id).map(|s| s.bbox).ok_or("no se puede editar")?;
            let to = match at {
                Some(at) => Some(centred(c, at, page)),
                None => shapes.iter().find(|s| s.placeholder.as_deref() == Some("title")).and_then(|t| below(c, t.bbox, page)),
            };
            if let Some(c) = to {
                e.set_boxes(i, &[(id, c)])?;
            }
            return Ok(id);
        };
        let c = match fit {
            Fit::Natural(a, b) => {
                let k = (w / a).min(h / b).min(1.);
                [x + (w - a * k) / 2., y + (h - b * k) / 2., a * k, b * k]
            }
            Fit::Width(h) => [x, y, w, h],
            Fit::Fill => [x, y, w, h],
        };
        e.set_boxes(i, &[(id, c)])?;
        e.take_out(i, &[old])?;
        Ok(id)
    })
}

impl App {
    /// Ctrl+Enter, as in Impress: the next text of the slide or, after the last one, a new slide.
    pub(super) fn next_text(&mut self) {
        if self.prepare_slides().is_err() {
            return;
        }
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(f);
        let texts: Vec<u32> = v.shapes().iter().filter(|f| is_text(f)).map(|f| f.id).collect();
        let now = v.text.as_ref().map(|t| t.shape).or(v.sel.last().copied());
        let next = match now {
            Some(id) => texts.iter().position(|t| *t == id).and_then(|k| texts.get(k + 1)),
            None => texts.first(),
        };
        match next.copied() {
            Some(id) => self.type_in(id),
            None if v.in_master() => {}
            None => {
                let d = self.next_layout();
                self.impress_op(Op::New(d));
            }
        }
    }
    /// Starts typing at the end of a shape, or in the first cell of a table.
    pub(in crate::ui) fn type_in(&mut self, id: u32) {
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(f);
        v.leave_text();
        let i = v.current;
        let Some(tv) = v.shape(id).and_then(|f| f.text.clone().or_else(|| f.cells.first().map(|c| c.text.clone()))) else { return };
        let end = v.editor.as_mut().map(|e| e.text_end(i, tv.body)).unwrap_or_default();
        v.write_to(id, None, end);
    }
    /// Typing with nothing selected goes to the first empty text of the slide, if there is one.
    pub(super) fn type_in_empty(&mut self) -> bool {
        if self.prepare_slides().is_err() {
            return false;
        }
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        v.ensure(f);
        let Some(id) = v.shapes().iter().find(|f| is_empty(f) && is_text(f)).map(|f| f.id).filter(|_| !v.in_master()) else { return false };
        v.panel_focus = false;
        self.type_in(id);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn deck() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.impress_op(Op::New(1));
        b.paint();
        b
    }
    fn key(b: &mut Bench, k: Key, ctrl: bool, shift: bool) {
        b.app.key(k, Mods { ctrl, shift, alt: false }, None);
        b.paint();
    }
    fn write(b: &mut Bench, s: &str) {
        s.chars().for_each(|c| drop(b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()))));
        b.paint();
    }
    fn v(b: &mut Bench) -> &mut SlidesView {
        b.app.slides().unwrap()
    }
    fn said(b: &mut Bench) -> Vec<String> {
        v(b).shapes().iter().map(|f| f.text.iter().chain(f.cells.iter().map(|c| &c.text)).flat_map(|t| &t.checkpoints).map(|h| h.log.to_string()).collect::<Vec<_>>().join("|")).collect()
    }

    #[test]
    fn a_click_on_the_place_of_a_picture_asks_for_it() {
        let mut b = deck();
        let k = v(&mut b).editor.as_ref().unwrap().layouts().iter().position(|n| n.contains("Imagen con texto")).unwrap();
        b.app.impress_op(Op::New(k as u8));
        b.paint();
        let w = v(&mut b);
        let f = w.shapes().iter().find(|f| f.placeholder.as_deref() == Some("pic")).unwrap().clone();
        let s = w.position;
        let c = (s.ox + (f.bbox[0] + f.bbox[2] / 2.) * s.k, s.oy + (f.bbox[1] + f.bbox[3] / 2.) * s.k);
        assert!(matches!(b.app.press(c.0, c.1, Mods::default(), 1), Some(WindowCommand::Image(_))));
        assert!(v(&mut b).text.is_none() && v(&mut b).sel == [f.id], "it is not written in");
    }
    /// Ctrl+Enter writes in the text beside a picture, and the picture goes to its own place.
    #[test]
    fn the_place_of_a_picture_is_not_written_in() {
        let mut b = deck();
        let k = v(&mut b).editor.as_ref().unwrap().layouts().iter().position(|n| n.contains("Imagen con texto")).unwrap();
        b.app.impress_op(Op::New(k as u8));
        b.paint();
        let pic = v(&mut b).shapes().iter().find(|f| f.placeholder.as_deref() == Some("pic")).unwrap().id;
        assert_eq!(v(&mut b).object_place(None).map(|p| p.0), Some(pic));
        key(&mut b, Key::Enter, true, false);
        key(&mut b, Key::Enter, true, false);
        let w = v(&mut b).text.as_ref().unwrap().shape;
        assert_eq!(v(&mut b).shape(w).unwrap().placeholder.as_deref(), Some("body"));
        let slides = v(&mut b).editor.as_ref().unwrap().num();
        key(&mut b, Key::Enter, true, false);
        assert_eq!(v(&mut b).editor.as_ref().unwrap().num(), slides + 1);
    }
    #[test]
    fn objects_take_the_empty_placeholder() {
        let mut b = deck();
        let place = v(&mut b).shapes()[1].bbox;
        b.app.make(Action::Table(3, 2));
        b.paint();
        let f = v(&mut b).shapes().last().unwrap().clone();
        assert_eq!(v(&mut b).shapes().len(), 2, "the title and the table");
        assert!((f.bbox[0] - place[0]).abs() < 0.1 && (f.bbox[2] - place[2]).abs() < 0.1 && (f.bbox[1] - place[1]).abs() < 0.1, "{:?} {place:?}", f.bbox);
        // What is typed goes to its first cell.
        write(&mut b, "Zona");
        key(&mut b, Key::Tab, false, false);
        write(&mut b, "Total");
        let s = said(&mut b);
        assert!(s[1].contains("Zona") && s[1].contains("Total"), "{s:?}");
        // A word of a cell is found again from where it is drawn, as spelling needs.
        let f = &mut b.app.fonts;
        let Some(View::Slides(w)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
        let page = w.edited_page(f).unwrap();
        let q = page.texts.iter().position(|t| t.shape.text.contains("Total")).unwrap();
        let word = crate::word_view::spelling::Misspelling { a: (q, 0), b: (q, 5), word: "Total".into(), lang: "es-ES".into(), repeated: false };
        let (id, body, from, to) = w.locate(&word, f).expect("in the cell");
        let cell = &w.shape(id).unwrap().cells[1];
        assert_eq!((cell.text.body, from.i, to.i), (body, 0, 5));
        // Without an empty one, in the middle as always.
        key(&mut b, Key::Esc, false, false);
        b.app.with_slides(|v, f| v.insert_object(f, Fit::Fill, |e, i, _| e.insert_shape(i, 0, [10., 20., 30., 40.]))).unwrap();
        b.paint();
        assert_eq!(v(&mut b).shapes().last().unwrap().bbox, [10., 20., 30., 40.]);
        // One step to undo.
        let mut b = deck();
        b.app.with_slides(|v, f| v.insert_object(f, Fit::Natural(400., 10.), |e, i, _| e.insert_shape(i, 0, [0., 0., 30., 40.]))).unwrap();
        b.paint();
        let c = v(&mut b).shapes()[1].bbox;
        assert_eq!([c[2], c[3]], [400., 10.]);
        key(&mut b, Key::Char('z'), true, false);
        assert_eq!(v(&mut b).shapes()[1].bbox, place);
        assert_eq!(v(&mut b).shapes().len(), 2);
    }
    #[test]
    fn a_pasted_picture_takes_the_empty_placeholder() {
        let picture = |c: u8| render::image_write::fast_png(&[c; 40 * 20 * 4], 40, 20).unwrap();
        let copy = |b: &mut Bench| {
            let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
            crate::clip::Offer::new(s, b.app.take_extra())
        };
        let new_slide = |b: &mut Bench| {
            b.app.impress_op(Op::New(1));
            b.paint();
        };
        let boxes = |b: &mut Bench| v(b).shapes().iter().map(|s| (s.placeholder.clone(), s.bbox)).collect::<Vec<_>>();
        let middle = |c: [f32; 4]| (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        let near = |a: [f32; 4], b: [f32; 4]| (middle(a).0 - middle(b).0).abs() < 0.1 && (middle(a).1 - middle(b).1).abs() < 0.1;
        let mut b = deck();
        new_slide(&mut b);
        b.app.with_slides(|v, f| v.insert_object(f, Fit::pixels(400, 200), |e, i, _| e.insert_image(i, picture(9), "png", 400, 200))).unwrap();
        b.paint();
        let inserted = boxes(&mut b);
        let o = copy(&mut b);
        let paste = |b: &mut Bench, o: &std::sync::Arc<crate::clip::Offer>| {
            let text = o.text.clone();
            if !b.app.paste_shapes_from(Some(&text), &mut crate::clip::Memory(Some(o.clone()))) {
                b.app.paste(&text);
            }
            b.paint();
        };
        // From this presentation and from another one, the same as inserted.
        for own in [true, false] {
            new_slide(&mut b);
            if !own {
                v(&mut b).clip = None;
            }
            let was = boxes(&mut b);
            paste(&mut b, &o);
            assert_eq!(boxes(&mut b), inserted, "own: {own}");
            let w = v(&mut b);
            assert_eq!(w.sel, [w.shapes()[1].id]);
            // With nothing empty left it goes aside, where it is seen.
            paste(&mut b, &o);
            let now = boxes(&mut b);
            assert!(now.len() == 3 && now[1] == inserted[1] && now[2].1 != now[1].1, "{now:?}");
            for _ in 0..2 {
                key(&mut b, Key::Char('z'), true, false);
            }
            assert_eq!(boxes(&mut b), was, "a step each");
            // The same while writing in the empty one.
            let shape = v(&mut b).shapes()[1].id;
            let at = presentation::edit::BodyPos::default();
            v(&mut b).text = Some(InText { shape, body: 0, cur: at, anchor: at, pending: vec![], x: None });
            paste(&mut b, &o);
            assert_eq!(boxes(&mut b), inserted, "written, own: {own}");
            key(&mut b, Key::Char('z'), true, false);
        }
        assert!(["[1 forma]", "[12 shapes]"].iter().all(|s| super::super::clip::only_shapes(s)));
        assert!(["[1]", "[forma 1]", "1 forma", "[1 forma] y más", ""].iter().all(|s| !super::super::clip::only_shapes(s)));
        // Turned a quarter, it still fits; with something else, everything stays as it was copied.
        new_slide(&mut b);
        let place = boxes(&mut b)[1].1;
        let mut from = Editor::blank();
        let id = from.insert_image(0, picture(5), "png", 1600, 400).unwrap();
        from.rotate_shapes(0, &[(id, [0.; 4], 90.)]).unwrap();
        let other = from.insert_shape(0, 0, [5., 5., 20., 20.]).unwrap();
        let bbox = |e: &mut Editor, id| e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().bbox;
        let (pb, ob) = (bbox(&mut from, id), bbox(&mut from, other));
        let both = from.copy(0, &[(id, pb), (other, ob)]).unwrap();
        b.app.with_slides(|v, f| v.paste_in_place(f, |e, i| e.paste(i, &both)));
        b.paint();
        assert_eq!(boxes(&mut b).len(), 4);
        key(&mut b, Key::Char('z'), true, false);
        let alone = from.copy(0, &[(id, pb)]).unwrap();
        b.app.with_slides(|v, f| v.paste_in_place(f, |e, i| e.paste(i, &alone)));
        b.paint();
        let now = boxes(&mut b);
        assert!(now.len() == 2 && near(now[1].1, place) && now[1].1[2] <= place[3] + 0.1 && now[1].1[2] > now[1].1[3] * 3.9, "{now:?} {place:?}");
        // A loose shape does not take it.
        new_slide(&mut b);
        let shape = from.copy(0, &[(other, ob)]).unwrap();
        b.app.with_slides(|v, f| v.paste_in_place(f, |e, i| e.paste(i, &shape)));
        b.paint();
        assert_eq!(boxes(&mut b).len(), 3);
    }
    #[test]
    fn a_chart_does_not_cover_the_title() {
        let mut b = deck();
        // The first layout with a title and nothing else.
        let count = v(&mut b).editor.as_ref().unwrap().layouts().len();
        let only_title = (0..count).any(|k| {
            b.app.impress_op(Op::New(k as u8));
            b.paint();
            v(&mut b).shapes().iter().map(|f| f.placeholder.as_deref()).eq([Some("title")])
        });
        assert!(only_title);
        let title = v(&mut b).shapes()[0].bbox;
        b.app.make(Action::Dialog(super::super::super::dialog::Act::Open(super::super::super::dialog::Open::NewChart)));
        b.paint();
        key(&mut b, Key::Enter, false, false);
        assert!(b.app.dialog.is_none());
        let c = v(&mut b).shapes().last().unwrap().bbox;
        let page = v(&mut b).sizes();
        assert!(c[1] >= title[1] + title[3] - 0.1 && c[1] + c[3] <= page.1 && c[3] > page.1 * 0.4, "{c:?} {title:?}");
        // And it goes to ODP with nothing behind, as it is seen.
        let odp = odf::slides::from_pptx(&b.app.tabs[0].bytes().unwrap()).unwrap();
        let object = String::from_utf8(ooxml::Package::from_bytes(odp.bytes).unwrap().part("Chart 1/content.xml").unwrap()).unwrap();
        assert!(object.contains(r#"<style:style style:name="ch1" style:family="chart"><style:graphic-properties draw:fill="none" draw:stroke="none"/>"#), "{object}");
    }
    #[test]
    fn the_lists_of_fonts_sizes_and_colours_open() {
        let mut b = deck();
        let id = v(&mut b).shapes()[0].id;
        b.app.type_in(id);
        write(&mut b, "Metas");
        key(&mut b, Key::Esc, false, false);
        for a in [Action::FontsMenu, Action::MenuColor(false), Action::MenuColor(true), Action::MenuSize] {
            b.app.make(a);
            assert!(b.app.picker.open.is_some(), "{a:?}");
            if a != Action::MenuSize {
                b.app.key(Key::Esc, Mods::default(), None);
            }
        }
        write(&mut b, "72");
        key(&mut b, Key::Enter, false, false);
        assert_eq!(v(&mut b).appearance().size, 72.);
    }
    /// In the panel, Enter makes a slide and what is typed next is its title.
    #[test]
    fn a_slide_made_in_the_panel_is_written_too() {
        let mut b = deck();
        v(&mut b).panel_focus = true;
        key(&mut b, Key::Enter, false, false);
        write(&mut b, "Uno");
        key(&mut b, Key::Enter, true, false);
        write(&mut b, "Dos");
        assert_eq!(v(&mut b).num(), 3);
        assert_eq!(said(&mut b), ["Uno", "Dos"]);
    }
    #[test]
    fn a_slide_is_written_from_the_keyboard() {
        let mut b = deck();
        v(&mut b).sel.clear();
        write(&mut b, "Metas");
        key(&mut b, Key::Enter, true, false);
        write(&mut b, "uno");
        key(&mut b, Key::Enter, false, true);
        write(&mut b, "dos");
        let s = said(&mut b);
        assert!(s[0].contains("Metas") && s[1].contains("uno") && s[1].contains("dos"), "{s:?}");
        let paragraphs = v(&mut b).shapes()[1].text.as_ref().unwrap().paragraphs.len();
        assert_eq!(paragraphs, 1, "Shift+Enter only breaks the line");
        // After the last text, a slide more; and the pages turn even while writing.
        let n = v(&mut b).num();
        key(&mut b, Key::Enter, true, false);
        assert_eq!((v(&mut b).num(), v(&mut b).current), (n + 1, 2));
        write(&mut b, "x");
        key(&mut b, Key::PageUp, false, false);
        assert_eq!(v(&mut b).current, 1);
        assert!(v(&mut b).text.is_none() && v(&mut b).sel.is_empty());
    }
}
