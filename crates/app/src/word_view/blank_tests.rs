use super::*;

/// Three pages of four things, and another in the lower margin of the second one.
fn view() -> WordView {
    let line = |y: f32| layout::PageObject { bbox: [50., y, 100., 10.], source: Default::default(), floating: false, turn: 0., of_story: false, spills: false };
    let page = |more: &[f32]| Page {
        width: 200.,
        height: 300.,
        margin: [50.; 4],
        objects: [50., 100., 150., 200.].iter().chain(more).map(|y| line(*y)).collect(),
        ..Default::default()
    };
    let mut v = WordView::fresh(vec![page(&[]), page(&[245.]), page(&[])]);
    v.area = [0., 0., 600., 400.];
    v.no_blank = true;
    v.follow_blank();
    v
}

#[test]
fn only_the_margins_go() {
    let mut v = view();
    assert_eq!(v.blank.bands, [(41., 259.), (41., 264.), (41., 259.)]);
    let k = v.k() as f64;
    // The corner of each page is over what is seen of it.
    assert!((v.starts(1) - v.top(1) - 41. * k).abs() < 0.01);
    assert!((v.starts(1) - v.starts(0) - 218. * k - GAP).abs() < 0.01);
    // What is at a place of the window is what is painted there.
    v.go_to_page(1);
    for i in 0..3 {
        let (x, y) = v.origin(i);
        let at = v.in_page(x + 60. * v.k(), y + 103. * v.k()).unwrap();
        assert!(at.0 == i && (at.2 - 103.).abs() < 0.1, "{i} {at:?}");
    }
    // With several in a row the blank is seen, and then not.
    v.set_columns(2);
    assert!(!v.blank.is_hidden() && v.starts(1) == v.top(1));
    v.set_columns(1);
    assert!(v.blank.is_hidden());
    v.no_blank = false;
    v.follow_blank();
    assert_eq!((v.blank.is_hidden(), v.cap.clone()), (false, vec![0., 300., 600., 900.]));
}
#[test]
fn what_is_in_the_middle_stays() {
    let mut v = view();
    v.no_blank = false;
    v.follow_blank();
    v.scroll_to(true, 500.);
    let here = |v: &WordView| {
        let (i, _, y) = v.in_page(300., 200.).unwrap();
        (i, y.round())
    };
    let was = here(&v);
    v.no_blank = true;
    v.held = true;
    v.follow_blank();
    assert!(!v.blank.is_hidden());
    v.held = false;
    v.follow_blank();
    assert_eq!((v.blank.is_hidden(), here(&v)), (true, was));
    v.no_blank = false;
    v.follow_blank();
    assert_eq!(here(&v), was);
}
#[test]
fn the_other_pane_too() {
    let mut v = view();
    v.toggle_split();
    v.in_other(|v| {
        v.area = [0., 200., 600., 200.];
        v.follow_blank();
        assert!(v.blank.is_hidden());
        v.set_columns(2);
        assert!(!v.blank.is_hidden());
    });
    assert!(v.blank.is_hidden());
    v.no_blank = false;
    v.follow_blank();
    assert_eq!(v.in_other(|v| v.blank.on), Some(true));
    v.in_other(|v| v.follow_blank());
    assert_eq!(v.in_other(|v| v.blank.on), Some(false));
}
#[test]
fn the_place_of_the_double_click() {
    let mut v = view();
    v.area[3] = 700.;
    for hidden in [true, false] {
        v.no_blank = hidden;
        v.follow_blank();
        v.scroll_to(true, 0.);
        let x = v.origin(1).0 + 40.;
        let y = (v.starts(1) - v.y) as f32;
        assert!(v.on_blank(x, y - 2.), "{hidden}");
        assert!(v.on_blank(x, 5.));
        assert!(!v.on_blank(x, y + 30.) && !v.on_blank(x, y - 40.) && !v.on_blank(1., y - 2.));
    }
    v.set_columns(2);
    assert!(!v.on_blank(v.origin(0).0 + 5., 5.));
}
