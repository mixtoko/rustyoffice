//! The dialogs that have cells in them, when references are of numbers.
use super::dialog::{Act, Open};
use super::tests::Bench;
use super::*;
use ::spreadsheet::{r1c1, Range};

struct Numbers;
impl Numbers {
    fn on() -> Numbers {
        r1c1::set_for_thread(Some(true));
        Numbers
    }
}
impl Drop for Numbers {
    fn drop(&mut self) {
        r1c1::set_for_thread(None);
    }
}
fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn book() -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, (0..6).flat_map(|f| (0..3).map(move |c| (f, c, if f == 0 { format!("T{c}") } else { (f * 3 + c).to_string() }))).collect())).unwrap();
    b.app.sheet_view().unwrap().choose(r("A1:C6"));
    b.paint();
    b
}
fn fields(b: &Bench) -> Vec<String> {
    let mut v: Vec<_> = b.app.dialog.as_ref().unwrap().fields.iter().map(|(k, f)| (*k, f.text.clone())).collect();
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}
fn accept(b: &mut Bench) {
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
}

/// None of them shows letters for the cells that are chosen, and what they show is what they read.
#[test]
fn every_dialog_shows_numbers() {
    let _on = Numbers::on();
    let letters = |t: &str| {
        let up = t.replace('$', "");
        up.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
            let n = w.chars().take_while(|c| c.is_ascii_uppercase()).count();
            (1..=2).contains(&n) && n < w.len() && w[n..].bytes().all(|b| b.is_ascii_digit()) && !w.starts_with(['R', 'C', 'T'])
        })
    };
    type Way = fn(&mut App);
    let all: [(&str, Way); 13] = [
        ("table", |a| a.open_new_table()),
        ("camera", |a| a.open_camera()),
        ("consolidate", |a| a.open_consolidate()),
        ("scenarios", |a| a.open_scenarios()),
        ("data table", |a| a.open_data_table()),
        ("solver", |a| a.open_solver()),
        ("analysis", |a| a.open_analysis()),
        ("forecast", |a| a.open_forecast()),
        ("look", |a| a.open_autoformat()),
        ("rule", |a| a.open_rule(0, 0)),
        ("names", |a| a.dialog_action(Act::Open(Open::Names))),
        ("editable", |a| a.dialog_action(Act::Open(Open::AllowedRanges))),
        ("sparklines", |a| a.open_sparklines(false)),
    ];
    for (name, open) in all {
        let mut b = book();
        open(&mut b.app);
        b.paint();
        assert!(b.app.dialog.is_some(), "{name} does not open");
        let v = fields(&b);
        assert!(!v.iter().any(|t| letters(t)), "{name}: {v:?}");
    }
}

#[test]
fn what_is_shown_is_read() {
    let _on = Numbers::on();
    let mut b = book();
    b.app.open_new_table();
    assert!(fields(&b).contains(&"R1C1:R6C3".to_string()), "{:?}", fields(&b));
    b.paint();
    accept(&mut b);
    assert_eq!(b.app.sheet_view().unwrap().workbook.sheets[0].tables[0].range, r("A1:C6"));
    // A rule whose formula is of the first cell.
    let mut b = book();
    b.app.sheet_view().unwrap().choose(r("B2:B6"));
    b.app.open_rule(0, 0);
    b.paint();
    let d = b.app.dialog.as_mut().unwrap();
    assert!(d.fields.values().any(|f| f.text == "R2C2:R6C2"));
    let id = |d: &super::dialog::Dialog, t: &str| *d.fields.iter().find(|f| f.1.text == t).unwrap().0;
    let range = id(d, "R2C2:R6C2");
    d.set(range + 1, "=RC[-1]");
    d.set(range + 2, "=R1C1+5");
    d.set(range, "R3C2:R6C2");
    accept(&mut b);
    let c = b.app.sheet_view().unwrap().workbook.sheets[0].conditional.clone();
    assert_eq!((c[0].ranges.clone(), c[0].def.formulas.clone()), (vec![r("B3:B6")], vec!["A3".to_string(), "$A$1+5".to_string()]));
    // Names: absolute.
    let mut b = book();
    b.app.dialog_action(Act::Open(Open::Names));
    assert!(fields(&b).iter().any(|t| t.ends_with("!R1C1:R6C3")), "{:?}", fields(&b));
    let d = b.app.dialog.as_mut().unwrap();
    let name = *d.fields.iter().find(|f| f.1.text.is_empty()).unwrap().0;
    d.set(name, "datos");
    d.is_typed(name);
    b.key(Key::Enter, false);
    let l = &b.app.sheet_view().unwrap().workbook;
    assert!(l.names.iter().any(|n| n.name == "datos" && n.formula.ends_with("!$A$1:$C$6")), "{:?}", l.names);
}

/// The data of a chart, and those of each series.
#[test]
fn the_data_of_a_chart() {
    let _on = Numbers::on();
    let mut b = book();
    let k = b.app.edit(|e, v| e.insert_chart(&mut v.workbook, 0, r("A1:C6"), ooxml::chart::preset::COLUMNS)).unwrap();
    b.app.sheet_view().unwrap().selected = Some(k);
    b.app.open_chart();
    assert!(b.app.dialog.is_some(), "{:?}", b.app.tabs[0].note);
    b.app.dialog_action(Act::Choose(1, 1));
    b.paint();
    let v = fields(&b);
    assert!(v.contains(&"R1C1:R6C3".to_string()) && !v.iter().any(|t| t.contains("A1") || t.contains("B2")), "{v:?}");
    let d = b.app.dialog.as_mut().unwrap();
    let id = *d.fields.iter().find(|f| f.1.text == "R1C1:R6C3").unwrap().0;
    d.set(id, "R1C1:R4C2");
    d.is_typed(id);
    accept(&mut b);
    let l = &b.app.sheet_view().unwrap().workbook;
    let refs: Vec<_> = l.sheets[0].charts().flat_map(|c| c.1.series().map(|s| s.refs[2].clone().unwrap()).collect::<Vec<_>>()).collect();
    assert_eq!(refs, ["'Hoja1'!$A$2:$A$4", "'Hoja1'!$B$2:$B$4"]);
}
