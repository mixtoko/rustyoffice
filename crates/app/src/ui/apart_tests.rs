use super::super::tests::Bench;
use super::*;
use ::spreadsheet::{cell_ref, Range};
use dialog::{Act, Open};

const ROWS: u32 = 3000;
/// A sheet with enough rows for its changes to be made in another thread.
fn big() -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::New);
    let t: String = (0..ROWS).map(|i| format!("{}\tn{}\ta;{i}\n", i * 7 % 3001, i % 10)).collect();
    b.app.paste(&t);
    b.wait();
    b
}
fn text(b: &mut Bench, a1: &str) -> String {
    let (f, c) = cell_ref(a1).unwrap();
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.sheet().unwrap(), f, c)
}
fn choose(b: &mut Bench, a1: &str) {
    b.app.sheet_view().unwrap().choose(Range::read(a1).unwrap());
}
fn can(b: &Bench) -> (bool, bool) {
    b.app.tabs[0].editor.as_ref().unwrap().can()
}
fn working(b: &Bench) -> bool {
    b.app.dialog.as_ref().is_some_and(|d| d.is_working())
}

#[test]
fn sorted_elsewhere_and_undone_at_once() {
    let mut b = big();
    choose(&mut b, "A1");
    b.app.make(Action::Sort(true));
    assert!(working(&b) && b.app.is_loading());
    // It can be seen, and copied in case of a crash, but neither changed nor saved.
    b.paint();
    assert_eq!(text(&mut b, "A2"), "7");
    assert!(b.app.tabs[0].is_modified() && b.app.tabs[0].bytes().is_ok());
    assert!(b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "x".into())])).is_none());
    b.app.make(Action::Undo);
    b.wait();
    assert!(b.app.dialog.is_none());
    assert_eq!((text(&mut b, "A1"), text(&mut b, "C1").starts_with("a;")), ("3000".into(), true));
    b.key(Key::Char('z'), true);
    assert_eq!((text(&mut b, "A1"), text(&mut b, "A2"), can(&b)), ("0".into(), "7".into(), (true, true)));
    b.key(Key::Char('y'), true);
    assert_eq!(text(&mut b, "A1"), "3000");
}

#[test]
fn cancelled_leaves_what_there_was() {
    let mut b = big();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 5, "undone".into())])).unwrap();
    b.key(Key::Char('z'), true);
    let before = can(&b);
    assert_eq!(before, (true, true));
    choose(&mut b, "C1:C3000");
    b.app.dialog_action(Act::Open(Open::Columns));
    b.app.dialog_action(Act::Accept);
    assert!(working(&b));
    b.key(Key::Esc, false);
    b.wait();
    // Back to where it was asked for, as it was.
    assert!(!working(&b) && b.app.dialog.is_some());
    assert_eq!((text(&mut b, "C2"), text(&mut b, "D2"), can(&b)), ("a;1".into(), String::new(), before));
    b.app.dialog_action(Act::Accept);
    b.wait();
    assert!(b.app.dialog.is_none());
    assert_eq!((text(&mut b, "C2"), text(&mut b, "D2")), ("a".into(), "1".into()));
    b.key(Key::Char('z'), true);
    assert_eq!((text(&mut b, "C2"), text(&mut b, "D2")), ("a;1".into(), String::new()));
}

#[test]
fn what_cannot_be_done_goes_back_to_its_dialog() {
    let mut b = big();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(5, 0, String::new())])).unwrap();
    b.app.edit(|e, v| e.merge(&mut v.workbook, 0, Range::read("A5:A6").unwrap())).unwrap_or_else(|| panic!("{:?}", b.app.tabs[0].note));
    choose(&mut b, "A1:C3000");
    b.app.dialog_action(Act::Open(Open::Sort));
    b.app.dialog_action(Act::Accept);
    b.wait();
    let d = b.app.dialog.as_ref().unwrap();
    assert!(!d.is_working() && d.note.as_ref().unwrap().contains("combinadas"), "{:?}", d.note);
}

/// Each of the orders does the same as when the sheet is small, and says the same.
#[test]
fn every_order_ends() {
    let mut b = big();
    choose(&mut b, "A1:C3000");
    b.app.dialog_action(Act::Open(Open::Duplicates));
    for k in [0, 2] {
        b.app.dialog_action(Act::Toggle(20 + k));
    }
    b.app.dialog_action(Act::Accept);
    b.wait();
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("Quitadas 2990 filas repetidas"));
    assert_eq!((text(&mut b, "B10"), text(&mut b, "B11")), ("n9".into(), String::new()));
    b.key(Key::Char('z'), true);
    // Copied and pasted beside, twice.
    choose(&mut b, "A1:C3000");
    let Some(WindowCommand::Copy(s)) = b.app.copy_sheet(false) else { panic!() };
    for to in ["E1", "I1"] {
        choose(&mut b, to);
        b.app.paste(&s);
        b.wait();
        assert_eq!(b.app.sheet_view().unwrap().selection().unwrap().0.f1, ROWS - 1);
    }
    assert_eq!((text(&mut b, "E2"), text(&mut b, "K3000")), ("7".into(), "a;2999".into()));
    // Cut: only once.
    let Some(WindowCommand::Copy(s)) = b.app.copy_sheet(true) else { panic!() };
    choose(&mut b, "M1");
    b.app.paste(&s);
    b.wait();
    assert_eq!((text(&mut b, "I2"), text(&mut b, "M2"), b.app.internal.is_none()), (String::new(), "7".into(), true));
    // Replaced, with what was found again.
    b.app.query = Some(TextField::new("a;"));
    b.app.replacement = Some(TextField::new("b;"));
    b.app.find_again();
    b.wait();
    b.app.replace(true);
    b.wait();
    assert_eq!((text(&mut b, "C2"), text(&mut b, "O3000")), ("b;1".into(), "b;2999".into()));
    assert!(b.app.tabs[0].note.as_ref().unwrap().contains("9000"), "{:?}", b.app.tabs[0].note);
    b.app.close_search();
    b.app.fill_in(Range::read("A1:A1").unwrap(), Range::read("A1:A3000").unwrap());
    b.wait();
    assert_eq!(text(&mut b, "A3000"), "0");
}

/// What computes the workbook many times, or makes another sheet, leaves the window alive.
#[test]
fn looked_for_elsewhere() {
    let mut b = big();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 5, "=SUM(A1:A3000)+E1*2".into()), (0, 4, "1".into())])).unwrap();
    let before = can(&b);
    choose(&mut b, "F1");
    for cancelled in [true, false] {
        b.app.open_goal_seek();
        let Some(crate::ui::data::Panel::GoalSeek(p)) = &mut b.app.data.panel else { panic!() };
        (p.fields[1], p.fields[2]) = (TextField::new("5000000"), TextField::new("E1"));
        b.app.accept_goal_seek();
        assert!(working(&b));
        if cancelled {
            b.key(Key::Esc, false);
        }
        b.wait();
        let Some(crate::ui::data::Panel::GoalSeek(p)) = &b.app.data.panel else { panic!() };
        assert!(p.shows_one() != cancelled && !working(&b));
        // Nothing has changed until it is accepted.
        assert_eq!((text(&mut b, "E1"), can(&b)), ("1".into(), before));
        if cancelled {
            b.app.data.panel = None;
        }
    }
    b.app.accept_goal_seek();
    assert_eq!(text(&mut b, "F1"), "5000000");
    choose(&mut b, "A1:A3000");
    b.app.statistics();
    assert!(working(&b));
    b.wait();
    let v = b.app.sheet_view().unwrap();
    assert_eq!((v.workbook.sheets.len(), v.idx), (2, 1));
}

/// Nothing waits for what is being done, and what there was is what is asked about.
#[test]
fn closed_meanwhile() {
    let mut b = big();
    choose(&mut b, "A1");
    b.app.make(Action::Sort(true));
    assert!(b.app.quit().is_none());
    assert!(b.app.prompt.is_some() && !b.app.is_loading() && b.app.dialog.is_none());
    assert_eq!(text(&mut b, "A2"), "7");
    b.app.prompt = None;
    b.app.make(Action::Sort(true));
    b.app.close(0);
    assert!(b.app.tabs.is_empty() && b.app.dialog.is_none());
    while let Ok(e) = b.rx.recv_timeout(Duration::from_millis(50)) {
        b.app.handle_event(e);
    }
}

/// What was typed goes to all of the selection, and with it is one step.
#[test]
fn typed_in_many_cells() {
    for (typed, last) in [("=A1*2", ""), ("same", "same")] {
        let mut b = big();
        let last = if typed == "same" { last.to_string() } else { (text(&mut b, "A3000").parse::<u32>().unwrap() * 2).to_string() };
        choose(&mut b, "E1:E3000");
        for c in typed.chars() {
            b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
        }
        b.key(Key::Enter, true);
        assert!(working(&b), "{typed}");
        b.wait();
        assert!(b.app.dialog.is_none());
        assert_eq!((text(&mut b, "E3000"), b.app.active().unwrap().1), (last.clone(), Range::read("E1:E3000").unwrap()));
        b.key(Key::Char('z'), true);
        assert_eq!((text(&mut b, "E1"), text(&mut b, "E3000"), text(&mut b, "A2")), (String::new(), String::new(), "7".into()));
        b.key(Key::Char('y'), true);
        assert_eq!(text(&mut b, "E3000"), last);
    }
    // Cancelled, only the cell that was typed has it.
    let mut b = big();
    choose(&mut b, "E1:E3000");
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    b.key(Key::Enter, true);
    b.key(Key::Esc, false);
    b.wait();
    assert_eq!((text(&mut b, "E1"), text(&mut b, "E2")), ("x".into(), String::new()));
    b.key(Key::Char('z'), true);
    assert_eq!((text(&mut b, "E1"), text(&mut b, "A2")), (String::new(), "7".into()));
}
/// What is done to all of a big selection goes there too, and is one step.
#[test]
fn orders_on_a_big_selection() {
    let mut b = big();
    let bold = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().style(2999, 1);
    choose(&mut b, "A1:C3000");
    let plain = bold(&mut b);
    b.app.make(Action::Bold);
    assert!(working(&b));
    b.wait();
    assert_ne!(bold(&mut b), plain);
    b.key(Key::Char('z'), true);
    assert_eq!(bold(&mut b), plain);
    b.app.make(Action::Backspace);
    assert!(working(&b));
    b.wait();
    assert_eq!(text(&mut b, "C3000"), "");
    b.key(Key::Char('z'), true);
    assert_eq!(text(&mut b, "C3000"), "a;2999");
    b.app.make(Action::MergeNow(false));
    assert!(working(&b));
    b.wait();
    assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().merged.len(), 1);
    b.key(Key::Char('z'), true);
    assert_eq!((b.app.sheet_view().unwrap().sheet().unwrap().merged.len(), text(&mut b, "C3000")), (0, "a;2999".into()));
    choose(&mut b, "A1:A1048576");
    b.app.make(Action::Columns(-1));
    assert!(working(&b));
    b.wait();
    assert_eq!(text(&mut b, "A3000"), "n9");
    b.key(Key::Char('z'), true);
    assert_eq!(text(&mut b, "B3000"), "n9");
}

/// How long the window stops with a million rows, when a change begins and when it is back.
#[test]
#[ignore = "takes long: it is only to measure"]
fn time_of_the_window() {
    let file = testdir::shared_file("a-million.csv");
    let t: String = (0..1_000_000u64).map(|i| format!("{};n{};{};{}\n", i * 7919 % 1_000_003, i % 997, i, i % 7)).collect();
    std::fs::write(&file, t).unwrap();
    let mut b = Bench::new();
    b.app.open(file.clone());
    b.wait();
    assert!(b.app.load_editing(), "{:?}", b.app.tabs[0].note);
    choose(&mut b, "A1");
    assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().used.0, 1_000_000);
    let time = |b: &mut Bench, what: &str, make: &dyn Fn(&mut Bench)| {
        let t = std::time::Instant::now();
        make(b);
        let began = t.elapsed();
        let mut back = Duration::ZERO;
        while b.app.apart.job.is_some() {
            let e = b.rx.recv_timeout(Duration::from_secs(60)).unwrap();
            let t = std::time::Instant::now();
            b.app.handle_event(e);
            back = back.max(t.elapsed());
        }
        let t = std::time::Instant::now();
        b.paint();
        println!("{what}: begins {began:?}, back {back:?}, painted {:?}, {:?}", t.elapsed(), b.app.tabs[0].note);
    };
    time(&mut b, "sort", &|b| _ = b.app.make(Action::Sort(true)));
    time(&mut b, "sort again", &|b| _ = b.app.make(Action::Sort(false)));
    for typed in ["word", "=A1*2"] {
        choose(&mut b, "F1:F1000000");
        for c in typed.chars() {
            b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
        }
        time(&mut b, typed, &|b| _ = b.key(Key::Enter, true));
        time(&mut b, "undo", &|b| _ = b.app.make(Action::Undo));
    }
    choose(&mut b, "A1:D1000000");
    time(&mut b, "bold", &|b| _ = b.app.make(Action::Bold));
    time(&mut b, "delete", &|b| _ = b.app.make(Action::Backspace));
    std::fs::remove_file(file).unwrap();
}
