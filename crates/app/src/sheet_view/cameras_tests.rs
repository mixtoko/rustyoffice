use super::*;
use spreadsheet::edit::Editor;

fn book() -> (Workbook, Editor) {
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "Alfa".into()), (1, 1, "Beta".into()), (9, 0, "lejos".into())]).unwrap();
    (l, e)
}
fn page(v: &mut SheetView) -> Vec<Command> {
    let h = v.sheet().unwrap();
    v.on_paper(&h, Range { f0: 0, c0: 0, f1: 40, c1: 20 }, (None, None), 1., &mut Fonts::default()).commands
}
/// Where each text of that many letters is, and its size.
fn texts(v: &[Command], letters: usize) -> Vec<(i32, i32, i32)> {
    v.iter().filter_map(|c| if let Command::Text { x, y, size, shape, .. } = c { (shape.glyphs.len() == letters).then_some((x.round() as i32, y.round() as i32, (size * 10.).round() as i32)) } else { None }).collect()
}

#[test]
fn shows_its_cells_and_only_when_they_change() {
    let (mut l, mut e) = book();
    let k = e.insert_camera(&mut l, 0, (4, 4), "A1:B2").unwrap();
    let mut v = SheetView::fresh(l.clone());
    let cell = texts(&page(&mut v), 4);
    // Each word in its cell and in the picture, 4 columns to the right and 4 rows below.
    assert_eq!(cell.len(), 4, "{cell:?}");
    assert_eq!((cell[2].0 - cell[0].0, cell[2].1 - cell[0].1, cell[2].2), (256, 80, cell[0].2));
    page(&mut v);
    assert_eq!(v.cameras.times, 1);
    // Something else changes.
    e.write(&mut l, 0, vec![(9, 0, "mas lejos".into())]).unwrap();
    v.workbook = l.clone();
    v.after_edit(&["H".into()]);
    page(&mut v);
    assert_eq!(v.cameras.times, 1);
    e.write(&mut l, 0, vec![(0, 0, "Gamma".into())]).unwrap();
    v.workbook = l.clone();
    v.after_edit(&["H".into()]);
    assert_eq!((texts(&page(&mut v), 5).len(), v.cameras.times), (2, 2));
    // Twice as big, so are its letters; stretched to one side only, it is a picture.
    e.move_object(&mut l, 0, k, [256., 80., 256., 80.]).unwrap();
    v.workbook = l.clone();
    v.after_edit(&["H".into()]);
    let g = texts(&page(&mut v), 5);
    assert!((g[1].2 - 2 * g[0].2).abs() <= 1, "{g:?}");
    e.move_object(&mut l, 0, k, [256., 80., 256., 40.]).unwrap();
    v.workbook = l;
    v.after_edit(&["H".into()]);
    let p = page(&mut v);
    assert_eq!(texts(&p, 5).len(), 1);
    assert!(p.iter().any(|c| matches!(c, Command::Image { data, .. } if data.len() > 200)));
}

/// One that shows itself, two that show each other, and many inside of many: it ends, and soon.
#[test]
fn pictures_of_themselves() {
    let (mut l, mut e) = book();
    e.insert_camera(&mut l, 0, (4, 4), "A1:J20").unwrap();
    let mut v = SheetView::fresh(l.clone());
    let p = page(&mut v);
    assert!(p.iter().any(|c| matches!(c, Command::Rect { color: BLANK, .. })));
    assert_eq!((v.cameras.times, texts(&p, 4).len()), (1, 4));
    for f in 0..12 {
        e.insert_camera(&mut l, 0, (f, 3), &format!("A1:J{}", 21 + f)).unwrap();
    }
    let start = testdir::CpuTimer::start();
    let mut v = SheetView::fresh(l);
    page(&mut v);
    assert!(v.cameras.drawn < 2 * MOST_CELLS);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

/// What has no cells any more is seen as it was the last time.
#[test]
fn without_cells() {
    paint_for_others();
    let (mut l, mut e) = book();
    e.insert_camera(&mut l, 0, (4, 4), "A1:B2").unwrap();
    e.insert(&mut l, 0, spreadsheet::edit::Axis2::Rows, 0, -2).unwrap();
    let mut v = SheetView::fresh(l.clone());
    let p = page(&mut v);
    let Some(Command::Image { data, .. }) = p.iter().find(|c| matches!(c, Command::Image { .. })) else { panic!() };
    let im = image::load_from_memory(data).unwrap().to_luma_alpha8();
    // The size of the cells three times, and something written in them.
    assert_eq!(im.dimensions(), (387, 123));
    assert!(im.pixels().filter(|p| p.0[1] > 200 && p.0[0] < 60).count() > 100);
}
