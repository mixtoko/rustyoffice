//! The text close round a shape or round what is seen of a picture, and not round its box.
use document::edit::{Editor, Figured, Selection, Wrapper};

/// Wraps the text close to an object, along its outline.
pub(super) fn close(e: &mut Editor, s: Selection, id: u32) -> Result<Selection, String> {
    if e.object_info(id).is_some_and(|i| i.wrapper == Wrapper::Inline) {
        // It has a place of its own first.
        return e.as_one(|e| {
            let s = e.wrap(s, id, Wrapper::Narrow)?;
            follow(e, s, id)
        });
    }
    follow(e, s, id)
}
fn follow(e: &mut Editor, s: Selection, id: u32) -> Result<Selection, String> {
    let corners = match e.figured(id) {
        Some(Figured::Shape(g, (w, h))) => render::silhouette::of_geometry(&g, w, h),
        Some(Figured::Picture(b, clip)) => render::silhouette::of_picture(&b, clip),
        None => None,
    };
    // An object with a document inside only has its box.
    match corners {
        None => e.wrap(s, id, Wrapper::Narrow),
        some => e.wrap_round(s, id, some),
    }
}
/// Changes what a picture shows. If the text goes close round it, it goes round what is seen now.
pub(in crate::ui) fn repainted(e: &mut Editor, s: Selection, id: u32, f: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>) -> Result<Selection, String> {
    if e.object_info(id).is_none_or(|i| i.wrapper != Wrapper::Narrow) {
        return f(e, s);
    }
    e.as_one(|e| {
        let s = f(e, s)?;
        let Some(Figured::Picture(b, clip)) = e.figured(id) else { return Ok(s) };
        e.wrap_round(s, id, render::silhouette::of_picture(&b, clip))
    })
}

#[cfg(test)]
mod tests {
    use super::super::tools_tests::{bench, vw};
    use super::super::*;
    use document::edit::{NewShape, ShapeKind};

    fn narrow(b: &mut Bench) -> u32 {
        let id = b.app.refreshed_selection().expect("chosen").id;
        b.app.writer_layout_cmd(Am::Wrap(2));
        b.paint();
        id
    }
    fn chosen(b: &mut Bench) {
        let c = vw(b).object_places()[0];
        b.click(c[0] + c[2] / 2., c[1] + c[3] / 2.);
    }
    use super::super::super::tests::Bench;

    #[test]
    fn a_shape_gives_its_outline_and_a_picture_what_is_seen_of_it() {
        let mut b = bench("uno dos");
        let f = NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF), shape_outline: None, text: String::new(), width: 100., height: 60., x: Some(100.), y: 40. };
        b.app.edit_word(|e, s| e.insert_shape(s, &f));
        b.paint();
        chosen(&mut b);
        let id = narrow(&mut b);
        let of = |b: &mut Bench, id: u32| vw(b).editor().unwrap().contour(id);
        let c = of(&mut b, id).expect("an outline");
        assert!((8..=80).contains(&c.points.len()) && c.points.iter().all(|p| ((p[0] - 0.5).hypot(p[1] - 0.5) - 0.5).abs() < 0.02), "{c:?}");
        // One step to undo, and choosing it again changes nothing.
        b.app.writer_layout_cmd(Am::Wrap(2));
        b.app.make(Action::Undo);
        assert_eq!(of(&mut b, id), None);

        // Seen in its left half: turned to the right, in its upper one.
        let png = render::image_write::png_of(&image::RgbaImage::from_fn(80, 80, |x, _| image::Rgba([200, 0, 0, if x < 40 { 255 } else { 0 }])).into()).unwrap();
        let mut b = bench("uno dos");
        b.app.edit_word(|e, s| e.insert_image(s, png, "png", 80, 80));
        b.paint();
        chosen(&mut b);
        let id = narrow(&mut b);
        let ends = |b: &mut Bench| {
            let c = of(b, id).expect("an outline").points;
            [0, 1].map(|k| (c.iter().map(|p| (p[k] * 100.).round() as i32).min().unwrap(), c.iter().map(|p| (p[k] * 100.).round() as i32).max().unwrap()))
        };
        assert_eq!(ends(&mut b), [(0, 50), (0, 100)]);
        b.app.writer_layout_cmd(Am::Rotate(true));
        assert_eq!(ends(&mut b), [(0, 100), (0, 50)]);
        b.app.make(Action::Undo);
        assert_eq!(ends(&mut b), [(0, 50), (0, 100)]);
    }
}
