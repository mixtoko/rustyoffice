use super::*;
use crate::ui::tests::Bench;

fn hold(t: Tool) -> Action {
    order(PencilCmd::Hold(t))
}
/// Drags by points from the corner of what is seen of the document.
fn drag(b: &mut Bench, path: &[(f32, f32)]) {
    let c = b.app.content;
    let at = |p: (f32, f32)| (c[0] + c[2] / 2. + p.0, c[1] + 150. + p.1);
    let (x, y) = at(path[0]);
    b.app.move_to(x, y);
    b.app.press(x, y, Mods::default(), 1);
    for p in path {
        let (x, y) = at(*p);
        b.app.move_to(x, y);
    }
    b.paint();
    let (x, y) = at(*path.last().unwrap());
    b.app.release(x, y);
    b.paint();
}
const MARK: [(f32, f32); 3] = [(0., 0.), (40., 30.), (80., 0.)];
/// The box of each line there is, from the first one.
fn lines(b: &mut Bench) -> Vec<[f32; 4]> {
    let tab = b.app.tabs[b.app.current].id;
    let leaf = b.app.sheet_view().map_or(0, |v| v.idx);
    let v = b.app.lines_drawn(Paper { tab, leaf });
    v.into_iter().map(|r| Stroke { points: r.lines.concat(), color: 0, width: 1., opacity: 1. }.bbox()).collect()
}
fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.5)
}

#[test]
fn in_a_text() {
    let mut b = Bench::new();
    b.app.new_document();
    b.paint();
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    b.paint();
    b.app.make(hold(Tool::Pencil));
    b.app.make(order(PencilCmd::Color(1)));
    drag(&mut b, &MARK);
    let v = lines(&mut b);
    assert_eq!(v.len(), 1);
    let k = b.app.vw_layout().unwrap().scale();
    assert!((v[0][2] * k - 80.).abs() < 1.5 && (v[0][3] * k - 30.).abs() < 1.5, "{v:?} {k}");
    // Where it was drawn.
    let c = b.app.content;
    let at = b.app.vw_layout().unwrap().to_screen(0, v[0]);
    assert!((at[0] - c[0] - c[2] / 2.).abs() < 1.5 && (at[1] - c[1] - 150.).abs() < 1.5, "{at:?} {c:?}");
    // It stays in the hand, and each one is a step.
    b.app.make(hold(Tool::Marker));
    drag(&mut b, &[(-60., 60.), (60., 60.)]);
    assert_eq!(lines(&mut b).len(), 2);
    b.app.make(Action::Undo);
    assert_eq!(lines(&mut b).len(), 1);
    b.app.make(Action::Redo);
    // The eraser takes the ones it goes over whole, in one step.
    b.app.make(hold(Tool::Eraser));
    drag(&mut b, &[(-90., -40.), (-80., -40.)]);
    assert_eq!(lines(&mut b).len(), 2);
    drag(&mut b, &[(40., 10.), (40., 90.)]);
    assert_eq!(lines(&mut b).len(), 0);
    b.app.make(Action::Undo);
    assert_eq!(lines(&mut b).len(), 2);
    // Esc leaves it, and then the mouse chooses.
    assert!(b.app.draws_by_hand());
    b.key(Key::Esc, false);
    assert!(!b.app.draws_by_hand());
    drag(&mut b, &MARK);
    assert_eq!(lines(&mut b).len(), 2);
}
#[test]
fn in_a_sheet_also_from_right_to_left() {
    for rtl in [false, true] {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        b.paint();
        if rtl {
            b.app.edit(|e, v| e.right_to_left(&mut v.workbook, 0, true));
            b.paint();
        }
        b.app.make(hold(Tool::Pencil));
        b.app.make(order(PencilCmd::Width(2)));
        // It goes down to the right.
        drag(&mut b, &[(0., 0.), (50., 10.), (80., 40.)]);
        let v = lines(&mut b);
        assert_eq!(v.len(), 1);
        let k = b.app.paper_scale();
        assert!(near(v[0].map(|x| x * k), [v[0][0] * k, v[0][1] * k, 80., 40.]), "{v:?}");
        // Under the start of it, there is nothing; over its end, it is.
        b.app.make(hold(Tool::Eraser));
        drag(&mut b, &[(0., 40.), (10., 40.)]);
        assert_eq!(lines(&mut b).len(), 1, "{rtl}");
        drag(&mut b, &[(80., 50.), (80., 30.)]);
        assert_eq!(lines(&mut b).len(), 0, "{rtl}");
        b.app.make(Action::Undo);
        assert_eq!(lines(&mut b).len(), 1);
        b.app.make(Action::Undo);
        assert_eq!(lines(&mut b).len(), 0);
    }
}
#[test]
fn it_is_there_after_saving_in_every_format() {
    let text = {
        let mut b = Bench::new();
        b.app.new_document();
        b.paint();
        b.app.make(hold(Tool::Marker));
        drag(&mut b, &MARK);
        b.app.vw_layout().unwrap().with_editor_mut(|e| e.bytes()).unwrap().unwrap()
    };
    let back = odf::text::to_docx(&odf::text::from_docx(&text).unwrap().bytes).unwrap().bytes;
    for (k, bytes) in [text, back].into_iter().enumerate() {
        let d = document::edit::Editor::new(bytes).unwrap().doc;
        let page = layout::layout(&d, &mut render::Fonts::default()).remove(0);
        assert_eq!(page.objects.len(), 1, "{k}");
        let p = d.sections[0].blocks.iter().find_map(|b| if let document::Block::Paragraph(p) = b { Some(p) } else { None }).unwrap();
        let o = p.chunks.iter().find_map(|c| if let document::RunContent::Object(o) = &c.content { Some(o.clone()) } else { None }).unwrap();
        let document::Drawing::Art(a) = &o.drawing else { panic!("{k}: {:?}", o.drawing) };
        let l = a.line.as_ref().unwrap();
        assert!(a.fill.is_none() && a.geometry.is("custGeom") && l.color == COLORS[4].1 && (l.thickness - MARKER).abs() < 0.1, "{k}: {l:?}");
    }
    let sheet = {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        b.paint();
        b.app.make(hold(Tool::Marker));
        drag(&mut b, &MARK);
        let p = &mut b.app.tabs[0];
        let View::Sheet(v) = &p.view else { panic!() };
        p.editor.as_mut().unwrap().bytes(&v.workbook).unwrap()
    };
    let back = odf::sheets::to_xlsx(&odf::sheets::from_xlsx(&sheet).unwrap().bytes).unwrap().bytes;
    for (k, bytes) in [sheet, back].into_iter().enumerate() {
        let d = testdir::TempDir::new("by-hand");
        let path = d.path().join("a.xlsx");
        std::fs::write(&path, bytes).unwrap();
        let w = ::spreadsheet::Workbook::open(&path, &mut |_| {}).unwrap();
        let ::spreadsheet::Content::Shape(s) = &w.sheets[0].objects[0].content else { panic!("{k}") };
        assert!(s.fill.is_none() && s.border == Some(COLORS[4].1) && (s.opacity.1 - OPACITY).abs() < 0.02 && (s.width * 0.75 - MARKER).abs() < 0.1, "{k}: {s:?}");
        assert!(matches!(s.outline, ::spreadsheet::shapes::Outline::Custom(_)), "{k}");
    }
}
#[test]
fn not_where_it_would_be_lost() {
    let mut b = Bench::new();
    b.app.new_workbook();
        b.wait();
    b.paint();
    b.app.edit(|e, v| e.protect(&mut v.workbook, 0, true));
    b.app.make(hold(Tool::Pencil));
    assert!(!b.app.draws_by_hand());
}
