//! What is cut in a sheet, a slide or a drawing comes back as it was, in the same file, in another
//! that is open and in another window.
use super::tests::Bench;
use super::*;
use crate::clip::{self, Memory, Offer, Source};
use ::spreadsheet::objects_many::Item;

fn png(c: u8) -> Vec<u8> {
    clip::encode_png(&image::RgbaImage::from_pixel(40, 20, image::Rgba([c, 2, 3, 255]))).unwrap()
}
fn take(b: &mut Bench, a: Action) -> Memory {
    let Some(WindowCommand::Copy(s)) = b.app.make(a) else { panic!("nothing copied: {:?}", b.app.tabs[b.app.current].note) };
    b.paint();
    Memory(Some(Offer::new(s, b.app.take_extra())))
}
fn sheet_of(b: &mut Bench) -> &mut SheetView {
    b.app.sheet_view().unwrap()
}
/// The pictures: their crop, description, size and whether the data is that one.
fn pictures(b: &mut Bench) -> Vec<([f32; 4], String, [i32; 2], usize)> {
    b.paint();
    let h = sheet_of(b).sheet().unwrap();
    h.objects
        .iter()
        .filter_map(|o| match &o.content {
            ::spreadsheet::Content::Image(p) => {
                let c = ::spreadsheet::objects::bbox(&h, &o.anchor);
                Some((p.crop, p.description.clone(), [c[2] as i32, c[3] as i32], p.data.len()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn pictures_of_a_sheet() {
    for several in [false, true] {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.app.edit(|e, v| {
            for (k, c) in [(0, 9), (1, 200)] {
                e.insert_image(&mut v.workbook, 0, (3 + 10 * k, 1), png(c), "png", (40, 20))?;
                let new = ::spreadsheet::Picture { crop: [0.25, 0., 0., 0.], description: format!("number {k}"), ..::spreadsheet::edit::Editor::picture(&v.workbook, 0, k as usize).unwrap().clone() };
                e.set_picture(&mut v.workbook, 0, k as usize, &new)?;
                e.move_object(&mut v.workbook, 0, k as usize, [100., 60. + 150. * k as f64, 90., 77.])?;
            }
            Ok(())
        });
        let was = pictures(&mut b);
        assert_eq!((was.len(), was[0].2, was[0].1.as_str()), (2, [90, 77], "number 0"));
        let picks = if several { vec![Item::Object(0), Item::Object(1)] } else { vec![Item::Object(1)] };
        let taken = was[2 - picks.len()..].to_vec();
        sheet_of(&mut b).pick(picks);
        let mut m = take(&mut b, Action::Cut);
        assert_eq!(pictures(&mut b).len(), 2 - taken.len());
        assert!(m.image().is_some());
        b.app.paste_from(&mut m);
        assert_eq!(pictures(&mut b), was);
        b.app.new_workbook();
        b.app.paste_from(&mut m);
        assert_eq!(pictures(&mut b), taken);
        // In another window, those of several are a group.
        let mut o = Bench::new();
        o.app.new_workbook();
        o.app.paste_from(&mut m);
        if several {
            assert_eq!(sheet_of(&mut o).sheet().unwrap().objects.len(), 1);
        } else {
            assert_eq!(pictures(&mut o), taken);
        }
        // And in a document or a slide it is one thing.
        for new in [App::new_presentation as fn(&mut App), App::new_drawing] {
            let mut o = Bench::new();
            new(&mut o.app);
            o.paint();
            let before = o.app.slides().unwrap().shapes().len();
            o.app.paste_from(&mut m);
            o.paint();
            assert!(o.app.slides().unwrap().shapes().len() > before);
        }
        let mut o = Bench::new();
        o.app.make(Action::NewDocument);
        o.app.paste_from(&mut m);
        o.paint();
        let Some(View::Word(v)) = o.app.view() else { panic!() };
        assert_eq!(v.pages[0].objects.len(), 1);
    }
}

#[test]
fn shapes_of_a_slide_and_of_a_drawing() {
    for new in [App::new_presentation as fn(&mut App), App::new_drawing] {
        let mut b = Bench::new();
        new(&mut b.app);
        b.wait();
        b.paint();
        b.app.prepare_slides().unwrap();
        let i = b.app.slides().unwrap().current;
        b.app.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no editor")?;
            for c in [9, 200] {
                e.insert_image(i, png(c), "png", 40, 20)?;
            }
            e.insert_shape(i, 3, [50., 50., 90., 40.])?;
            Ok(())
        });
        b.paint();
        let seen = |b: &mut Bench| {
            b.paint();
            let i = b.app.slides().unwrap().current;
            let mut v: Vec<String> = vec![];
            let ids: Vec<(u32, [f32; 4], f32)> = b.app.slides().unwrap().shapes().iter().map(|s| (s.id, s.bbox, s.rotation)).collect();
            for (id, bbox, turn) in ids {
                let e = b.app.slides().unwrap().editor.as_mut().unwrap();
                v.push(format!("{:?} {turn} {:?}", bbox.map(f32::round), e.image_data(i, id).map(|d| d.0.len())));
            }
            v
        };
        let was = seen(&mut b);
        let chosen: Vec<u32> = b.app.slides().unwrap().shapes().iter().map(|s| s.id).rev().take(3).collect();
        let n = was.len();
        b.app.slides().unwrap().sel = chosen;
        let mut m = take(&mut b, Action::Cut);
        assert_eq!(seen(&mut b).len(), n - 3);
        b.app.paste_from(&mut m);
        let sorted = |mut v: Vec<String>| {
            v.sort();
            v
        };
        assert_eq!(sorted(seen(&mut b)), sorted(was.clone()));
        let mut o = Bench::new();
        new(&mut o.app);
        o.wait();
        o.paint();
        o.app.paste_from(&mut m);
        let now = seen(&mut o);
        assert_eq!(sorted(now[now.len() - 3..].to_vec()), sorted(was[n - 3..].to_vec()));
    }
}

/// Nothing goes, and it is said.
fn stays(b: &mut Bench, n: impl Fn(&mut Bench) -> usize) {
    let was = n(b);
    b.app.tabs[b.app.current].note = None;
    assert!(b.app.make(Action::Cut).is_none() && b.app.take_extra().is_none());
    b.paint();
    assert_eq!(n(b), was);
    assert!(b.app.tabs[b.app.current].note.is_some());
}
#[test]
fn what_cannot_be_taken_from_a_sheet_is_not_cut() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.app.edit(|e, v| {
        e.insert_image(&mut v.workbook, 0, (3, 1), png(9), "png", (40, 20))?;
        e.insert_image(&mut v.workbook, 0, (13, 1), png(99), "png", (40, 20))?;
        Arc::make_mut(&mut v.workbook.sheets[0]).objects[1].content = ::spreadsheet::Content::Other("?".into());
        Ok(())
    });
    b.paint();
    for picks in [vec![Item::Object(0), Item::Object(1)], vec![Item::Object(1)]] {
        sheet_of(&mut b).pick(picks);
        stays(&mut b, |b| sheet_of(b).sheet().unwrap().objects.len());
    }
}
#[test]
fn what_cannot_be_taken_from_a_slide_is_not_cut() {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.wait();
    b.paint();
    b.app.prepare_slides().unwrap();
    let i = b.app.slides().unwrap().current;
    b.app.with_slides(|v, _| v.editor.as_mut().ok_or("no editor")?.insert_image(i, png(9), "png", 40, 20).map(|_| ()));
    b.paint();
    let v = b.app.slides().unwrap();
    // One of them is not on the slide by itself.
    v.sel = v.shapes().iter().map(|s| s.id).chain([999_999]).collect();
    stays(&mut b, |b| b.app.slides().unwrap().shapes().len());
}
/// Too much for the other windows is not too much for this document.
#[test]
fn a_lot_of_a_slide_is_cut_too() {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.wait();
    b.paint();
    b.app.prepare_slides().unwrap();
    let i = b.app.slides().unwrap().current;
    b.app.with_slides(|v, _| {
        for c in [9, 200] {
            let mut p = png(c);
            p.resize(33 << 20, c);
            v.editor.as_mut().ok_or("no editor")?.insert_image(i, p, "png", 40, 20)?;
        }
        Ok(())
    });
    b.paint();
    let v = b.app.slides().unwrap();
    v.sel = v.shapes().iter().map(|s| s.id).collect();
    let n = v.sel.len();
    let mut m = take(&mut b, Action::Cut);
    assert!(b.app.slides().unwrap().shapes().is_empty() && b.app.tabs[b.app.current].note.is_some());
    b.app.paste_from(&mut m);
    b.paint();
    assert_eq!(b.app.slides().unwrap().shapes().len(), n);
}
