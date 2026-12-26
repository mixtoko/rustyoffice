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
    // The size of the cells twice, and something written in them.
    assert_eq!(im.dimensions(), (258, 82));
    assert!(im.pixels().filter(|p| p.0[1] > 200 && p.0[0] < 60).count() > 50);
}

/// A sheet with that many rows and columns of numbers, 2 pixels each row and 10 each column, and a picture of each of
/// those cells, one over the other in column `at`; with `scale`, a colour scale in all of them.
fn crowded((rows, cols): (u32, u32), scale: bool, at: u32, sources: &[String]) -> (Workbook, Editor) {
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.insert_camera(&mut l, 0, (0, 0), "A1").unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/drawings/drawing1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    let a = s.find("<xdr:oneCellAnchor").or(s.find("<xdr:twoCellAnchor")).unwrap();
    let z = s.rfind("Anchor>").unwrap() + 7;
    let all: String = sources.iter().enumerate().map(|(k, c)| s[a..z].replace("cellRange=\"$A$1\"", &format!("cellRange=\"{c}\"")).replace("id=\"2\"", &format!("id=\"{}\"", k + 2))).collect();
    assert!(all.contains(&sources[0]) && all.contains("<xdr:col>0<"));
    let all = all.replace("<xdr:col>0<", &format!("<xdr:col>{at}<"));
    q.set(part, format!("{}{all}{}", &s[..a], &s[z..]).into_bytes());
    let part = "xl/worksheets/sheet1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    let name = |c: u32| Range::single(0, c).a1().trim_end_matches('1').to_string();
    let names: Vec<String> = (0..cols).map(name).collect();
    let mut o = String::from("<cols><col min=\"1\" max=\"16384\" width=\"0.9\" customWidth=\"1\"/></cols><sheetData>");
    for f in 1..=rows {
        o.push_str(&format!("<row r=\"{f}\" ht=\"1.5\" customHeight=\"1\">"));
        names.iter().enumerate().for_each(|(c, n)| o.push_str(&format!("<c r=\"{n}{f}\"><v>{}</v></c>", (f as usize * 7 + c) % 100)));
        o.push_str("</row>");
    }
    o.push_str("</sheetData>");
    if scale {
        o.push_str(&format!("<conditionalFormatting sqref=\"A1:{}{rows}\"><cfRule type=\"colorScale\" priority=\"1\"><colorScale><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FFFFFFFF\"/><color rgb=\"FF63BE7B\"/></colorScale></cfRule></conditionalFormatting>", names[cols as usize - 1]));
    }
    assert!(s.contains("<sheetData></sheetData>"), "{s}");
    q.set(part, s.replace("<sheetData></sheetData>", &o).into_bytes());
    let mut q = ooxml::Package::from_bytes(q.write().unwrap()).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    assert_eq!(l.sheets[0].objects.len(), sources.len());
    (l, Editor::from_package(q).unwrap())
}
/// Each one of other cells.
fn blocks(n: u32, rows: u32, cols: u32) -> Vec<String> {
    let last = Range::single(0, cols - 1).a1();
    (0..n).map(|k| format!("$A${}:${}${}", k + 1, last.trim_end_matches('1'), k + rows)).collect()
}
/// Draws until nothing is left for another frame, with none that takes more than `most`. Returns how many it took and
/// the last one.
fn frames(v: &mut SheetView, most: usize) -> (usize, Vec<Command>) {
    let h = v.sheet().unwrap();
    for n in 1.. {
        v.partial = false;
        let p = v.on_paper(&h, Range { f0: 0, c0: 0, f1: 40, c1: 210 }, (None, None), 1., &mut Fonts::default()).commands;
        // One is always made, with those that it shows.
        assert!(v.cameras.now.drawn <= 2 * MOST_NOW + most && n < 100, "{} in frame {n}", v.cameras.now.drawn);
        if !v.partial {
            return (n, p);
        }
    }
    unreachable!()
}
/// Many that take long: each frame does some, all of them are seen in the end, and there is a last one if they are
/// too many.
#[test]
fn many_are_drawn_little_by_little() {
    let (l, _) = crowded((420, 40), true, 200, &blocks(20, 400, 40));
    let mut v = SheetView::fresh(l);
    let (n, _) = frames(&mut v, 30_000);
    assert!(n > 2 && v.cameras.times == 20, "{n} frames, {}", v.cameras.times);
    assert!(v.cameras.shots.values().all(|s| s.2.is_some()));
    assert!(v.cameras.left() > 0);
    // Nothing has changed: nothing is drawn again.
    assert_eq!((frames(&mut v, 30_000).0, v.cameras.now.drawn, v.cameras.times), (1, 0, 20));
    // In another part of the sheet there is time again, and what was there is kept.
    frames(&mut v, 30_000);
    assert_eq!((v.cameras.drawn, v.cameras.times), (0, 20));
    // With a scale it cannot be told whether they look the same.
    v.after_edit(&["H".into()]);
    frames(&mut v, 30_000);
    assert_eq!(v.cameras.times, 40);
    // In other colours they are pictures, which are made little by little too.
    let grey = |v: &mut SheetView| {
        for o in &mut Arc::make_mut(&mut v.workbook.sheets[0]).objects {
            let Content::Image(p) = &mut o.content else { continue };
            p.look.tone = ooxml::picture::Tone::Grey;
        }
        v.after_edit(&["H".into()]);
    };
    grey(&mut v);
    frames(&mut v, 30_000);
    assert!(v.cameras.shots.values().all(|s| s.2.as_ref().is_some_and(|s| s.still.as_ref().is_some_and(|s| s.is_some()))));
    // Those that show others, and many more than can be.
    for (rows, at, sources) in [((60, 20), 0, blocks(40, 20, 10)), ((3100, 40), 200, blocks(60, 3000, 40))] {
        let (l, _) = crowded(rows, true, at, &sources);
        let mut v = SheetView::fresh(l);
        frames(&mut v, 160_000);
        assert!(v.cameras.drawn <= MOST_CELLS + 60 * 1000, "{}", v.cameras.drawn);
        grey(&mut v);
        frames(&mut v, 160_000);
        assert!(v.cameras.drawn <= MOST_CELLS + 60 * 1000, "{}", v.cameras.drawn);
    }
}
/// The picture for others of the largest that can be is not large, and the sheet it is of is not copied.
#[test]
fn the_largest() {
    paint_for_others();
    let (l, mut e) = crowded((3000, 40), false, 200, &["$A$1:$AN$3000".to_string()]);
    let mut v = SheetView::fresh(l.clone());
    frames(&mut v, 160_000);
    assert!(Arc::ptr_eq(&v.workbook.sheets[0], &l.sheets[0]));
    let mut m = l.clone();
    e.write(&mut m, 0, vec![(0, 0, "5".into())]).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&m).unwrap()).unwrap();
    let part = q.names().find(|n| n.contains("media")).unwrap().to_string();
    let im = image::load_from_memory(&q.part(&part).unwrap()).unwrap();
    assert!(im.height() == 2000 && im.width() < 2000, "{}x{}", im.width(), im.height());
    // One of more cells than can be drawn: the picture of the file.
    let (l, _) = crowded((6000, 60), false, 200, &["$A$1:$BH$6000".to_string()]);
    let mut v = SheetView::fresh(l);
    frames(&mut v, 0);
    assert!(v.cameras.times == 0 && v.cameras.drawn < 10_000 && v.cameras.shots.values().all(|s| s.2.is_none()), "{}", v.cameras.drawn);
}
fn cost<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let (start, clock) = (testdir::CpuTimer::start(), std::time::Instant::now());
    let t = f();
    println!("{what}: {:?} of processor, {:?}", start.elapsed(), clock.elapsed());
    t
}
#[test]
#[ignore = "measures"]
fn what_they_cost() {
    paint_for_others();
    let show = |v: &mut SheetView| cost("  frame", || {
        let h = v.sheet().unwrap();
        v.on_paper(&h, Range { f0: 0, c0: 0, f1: 40, c1: 210 }, (None, None), 1., &mut Fonts::default()).commands.len()
    });
    let frames = std::env::var("FRAMES").is_ok();
    let type_in = |l: &mut Workbook, e: &mut Editor, v: &mut SheetView| {
        cost("  typing", || e.write(l, 0, vec![(0, 0, "5".into())]).unwrap());
        cost("  the view", || {
            v.workbook = l.clone();
            v.after_edit(&["H".into()]);
        });
    };
    if let Ok(name) = std::env::var("BOOK") {
        use spreadsheet::rules::{Definition, NewRule, RuleSource};
        let q = |b| ooxml::Package::from_bytes(b).unwrap();
        let mut p = q(std::fs::read(name).unwrap());
        let mut l = Workbook::from_package(&mut p, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(p).unwrap();
        let all = Range { f0: 0, c0: 0, f1: l.sheets[0].used.0 - 1, c1: l.sheets[0].used.1 - 1 };
        println!("{} cells", l.sheets[0].num_cells());
        for ruled in [false, true] {
            if ruled {
                let d = Definition { kind: "colorScale".into(), colors: vec![0xF8696B, 0x63BE7B], ..Default::default() };
                e.conditional(&mut l, 0, vec![NewRule { ranges: vec![all], source: RuleSource::New(d, None) }]).unwrap();
            }
            for more in [0, 1, 9, 40] {
                for k in 0..more {
                    e.insert_camera(&mut l, 0, (2 * k, 12), &format!("A{}:J{}", k + 1, k + 30)).unwrap();
                }
                println!("rule: {ruled}, {} pictures", l.sheets[0].objects.len());
                let mut v = SheetView::fresh(l.clone());
                show(&mut v);
                for _ in 0..2 {
                    type_in(&mut l, &mut e, &mut v);
                    show(&mut v);
                }
                let mut f = e.fork().unwrap();
                cost("  saving", || f.bytes(&l).unwrap().len());
                println!("  some left: {}", f.cameras_behind()());
            }
        }
        return;
    }
    let only = std::env::var("ONLY").unwrap_or_default();
    for (what, size, scale, at, sources) in [
        ("the largest", (6000, 100), false, 200, vec!["$A$1:$CV$6000".to_string()]),
        ("20 large", (3100, 40), true, 200, blocks(20, 3000, 40)),
        ("500 large", (3500, 40), false, 200, blocks(500, 3000, 40)),
        ("50 of a report", (200, 12), true, 200, blocks(50, 25, 12)),
        ("a million rows", (1_000_000, 1), true, 200, blocks(1, 100, 1)),
        ("a million rows, 20", (1_000_000, 1), true, 200, blocks(20, 100, 1)),
        ("inside of others", (600, 40), true, 0, blocks(500, 20, 10)),
    ] {
        if !what.contains(&only) {
            continue;
        }
        println!("{what}");
        let (mut l, mut e) = crowded(size, scale, at, &sources);
        let mut v = SheetView::fresh(l.clone());
        show(&mut v);
        show(&mut v);
        type_in(&mut l, &mut e, &mut v);
        show(&mut v);
        let mut f = e.fork().unwrap();
        if !frames {
            cost("  saving", || f.bytes(&l).unwrap().len());
        }
        if size.0 < 10_000 && !frames {
            cost("  removing the cells", || e.insert(&mut l, 0, spreadsheet::edit::Axis2::Rows, 0, -(size.0 as i64)).unwrap());
        }
        // Stretched, they are seen as pictures.
        let mut k = 0;
        for o in &mut Arc::make_mut(&mut v.workbook.sheets[0]).objects {
            if let Content::Image(p) = &mut o.content {
                p.look.tone = ooxml::picture::Tone::Grey;
                k += 1;
            }
        }
        v.after_edit(&["H".into()]);
        println!("  {k} in grey");
        show(&mut v);
    }
}
