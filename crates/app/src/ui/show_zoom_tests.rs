use super::*;
use crate::ui::tests::Bench;

const W: usize = 320;
const H: usize = 180;
const RED: u32 = 0xFF0000;

/// Four slides; the first has zooms to those of `to`, and the third is red.
fn show(to: &[usize], back: bool) -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    for _ in 0..3 {
        e.new_slide(Some(0), 0).unwrap();
    }
    let (w, h) = e.sizes();
    let id = e.insert_shape(2, 0, [0., 0., w, h]).unwrap();
    e.set_color(2, &[id], false, Some(RED)).unwrap();
    let png = render::image_write::fast_png(&[0, 200, 0, 255].repeat(4), 2, 2).unwrap();
    e.insert_zooms(0, &to.iter().map(|k| (*k, png.clone())).collect::<Vec<_>>(), back).unwrap();
    b.paint();
    b.app.key(Key::F5, Mods { ctrl: false, shift: false, alt: false }, Some(""));
    frame(&mut b);
    b
}
fn frame(b: &mut Bench) -> Vec<u32> {
    let mut px = vec![0u32; W * H];
    b.app.paint_show(&mut Canvas::new(&mut px, W, H), W, H, 1.);
    px
}
fn click(b: &mut Bench) {
    let (w, h) = b.app.show.as_ref().unwrap().size;
    assert!(b.app.link_click(w / 2., h / 2.).is_some(), "there is no zoom there");
}
fn end_step(b: &mut Bench) {
    frame(b);
    b.app.advance_step(60_000);
    frame(b);
}
fn seen(b: &Bench) -> usize {
    let p = b.app.show.as_ref().unwrap();
    p.order[p.i]
}
fn reds(px: &[u32]) -> usize {
    px.iter().filter(|p| **p & 0xFFFFFF == RED).count()
}
#[test]
fn it_comes_near_and_goes_back() {
    let mut b = show(&[2], true);
    click(&mut b);
    assert_eq!(seen(&b), 2);
    // It grows from the place of its picture.
    frame(&mut b);
    b.app.advance_step(400);
    let n = reds(&frame(&mut b));
    assert!(n > W * H / 9 && n < W * H, "{n}");
    end_step(&mut b);
    assert!(reds(&frame(&mut b)) > W * H * 9 / 10);
    b.app.move_show(1);
    assert_eq!(seen(&b), 0);
    end_step(&mut b);
    assert_eq!(reds(&frame(&mut b)), 0);
    // Then it goes on as usual.
    b.app.move_show(1);
    assert_eq!(seen(&b), 1);
}
#[test]
fn without_going_back_it_goes_on() {
    let mut b = show(&[2], false);
    click(&mut b);
    end_step(&mut b);
    b.app.move_show(1);
    assert_eq!(seen(&b), 3);
}
#[test]
fn what_is_left_some_other_way_is_over() {
    let mut b = show(&[2], true);
    click(&mut b);
    end_step(&mut b);
    b.app.go_to_slide_shown(1);
    b.app.move_show(1);
    assert_eq!(seen(&b), 2);
    assert!(b.app.show.as_ref().unwrap().extra.returns.is_empty() || { b.app.move_show(1); seen(&b) != 0 });
}
/// A slide that leads to itself, thousands of times.
#[test]
fn one_that_goes_round() {
    let mut b = show(&[0], true);
    for _ in 0..300 {
        click(&mut b);
        end_step(&mut b);
    }
    assert_eq!(b.app.show.as_ref().unwrap().extra.returns.len(), DEEPEST);
    for _ in 0..DEEPEST {
        b.app.move_show(1);
        end_step(&mut b);
        assert_eq!(seen(&b), 0);
    }
    b.app.move_show(1);
    assert_eq!(seen(&b), 1);
}
/// On a screen that is not of the shape of the slide, the black around it does not come with it.
#[test]
fn on_a_taller_screen() {
    let mut b = show(&[2], true);
    let tall = |b: &mut Bench| {
        let mut px = vec![0u32; W * W];
        b.app.paint_show(&mut Canvas::new(&mut px, W, W), W, W, 1.);
        px.chunks(W).skip(W / 2 - 60).take(120).flatten().filter(|p| **p & 0xFFFFFF == 0).count()
    };
    assert_eq!(tall(&mut b), 0);
    click(&mut b);
    assert_eq!(tall(&mut b), 0);
    for ms in [200, 300] {
        b.app.advance_step(ms);
        assert_eq!(tall(&mut b), 0, "{ms}");
    }
}
