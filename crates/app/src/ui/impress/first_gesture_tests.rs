//! The first thing done after scrolling a slide seen from near, or the list of slides.
use super::*;
use crate::ui::first_gesture_tests::{gesture, moved, seen, HOWS};
use crate::ui::tests::Bench;

/// Zoomed in and scrolled, in a presentation and in a drawing: on a shape and out of it.
#[test]
fn in_a_slide() {
    let d = testdir::TempDir::new("gesture-slide");
    let mut bad = vec![];
    for ext in ["pptx", "odg"] {
        let mut e = Bench::new();
        if ext == "pptx" { e.app.new_presentation() } else { e.app.new_drawing() }
        e.wait();
        for x in [0.2, 0.6] {
            if let Some(v) = e.app.slides() {
                let (w, h) = v.sizes();
                let ed = v.editor.as_mut().unwrap();
                ed.insert_text_box(0, [w * x, h * 0.55, w * 0.2, h * 0.2]).unwrap();
                v.touched();
            }
            e.paint();
        }
        let path = d.join(format!("g.{ext}"));
        e.app.convert_to(&path).unwrap();
        let file = std::fs::read(&path).unwrap();
        for changed in [false, true] {
            for on in ["shape", "nothing"] {
                for how in HOWS {
                    let mut b = Bench::new();
                    b.open(&format!("g.{ext}"), &file);
                    if changed {
                        let _ = b.app.prepare_slides();
                        b.paint();
                    }
                    for _ in 0..4 {
                        b.app.make(Action::Zoom(1));
                        b.paint();
                    }
                    let [x, y, w, h] = b.app.slides().unwrap().position.canvas;
                    let middle = (x + w / 2., y + h / 2.);
                    b.app.move_to(middle.0, middle.1);
                    b.app.wheel(0., 160., Mods::default());
                    b.app.wheel(40., 0., Mods::default());
                    b.paint();
                    let v = b.app.slides().unwrap();
                    let near = |p: &(f32, f32)| (p.0 - middle.0).hypot(p.1 - middle.1);
                    let shapes = v.shapes().to_vec();
                    let (id, place) = shapes.iter().map(|f| (f.id, v.to_screen(Some(f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.)))).min_by(|a, b| near(&a.1).total_cmp(&near(&b.1))).unwrap();
                    let place = if on == "shape" { place } else { (x + w - 12., y + h - 12.) };
                    let before = seen(&mut b);
                    gesture(&mut b, how, place);
                    let m = moved(&before, &seen(&mut b));
                    let v = b.app.slides().unwrap();
                    println!("{ext} {changed} {on} {how} at {place:?}: moved {m} {id} {:?} {:?}", v.sel, v.text.as_ref().map(|t| t.shape));
                    if m > 1. {
                        bad.push(format!("{ext} {changed} {on} {how}: {m}"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The list of slides, scrolled: the one under the mouse is the one chosen.
#[test]
fn in_the_list_of_slides() {
    let mut e = Bench::new();
    e.app.new_presentation();
    e.wait();
    for _ in 0..29 {
        let v = e.app.slides().unwrap();
        let i = v.current;
        v.editor.as_mut().unwrap().duplicate(i).unwrap();
        v.touched();
    }
    let d = testdir::TempDir::new("gesture-list");
    let path = d.join("l.pptx");
    e.app.convert_to(&path).unwrap();
    let file = std::fs::read(&path).unwrap();
    for changed in [false, true] {
        for how in ["click", "double", "right", "shift", "drag"] {
            let mut b = Bench::new();
            b.open("l.pptx", &file);
            if changed {
                let _ = b.app.prepare_slides();
                b.paint();
            }
            let [x, y, w, h] = b.app.slides().unwrap().position.panel;
            let place = (x + w / 2., y + h / 2.);
            b.app.move_to(place.0, place.1);
            b.app.wheel(0., 900., Mods::default());
            b.paint();
            let v = b.app.slides().unwrap();
            let (off, step) = (v.scroll_off, v.position.step);
            assert!(off > 800.);
            let i = ((place.1 - y + off) / step) as usize;
            gesture(&mut b, how, place);
            let v = b.app.slides().unwrap();
            println!("{changed} {how}: {off} {} current {} of {i}", v.scroll_off, v.current);
            assert!((v.scroll_off - off).abs() < 1. && v.current.abs_diff(i) <= 1, "{changed} {how}: {off} {} {} {i}", v.scroll_off, v.current);
        }
    }
}
