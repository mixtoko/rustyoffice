//! What anyone who comes from another office suite does without thinking.
use super::tests::Bench;
use super::*;

const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };
const CTRL: Mods = Mods { ctrl: true, ..NONE };

fn key(b: &mut Bench, k: Key, m: Mods) {
    b.app.key(k, m, None);
    b.paint();
}
fn new(a: Action, s: &str) -> Bench {
    let mut b = Bench::new();
    b.action(a);
    typed(&mut b, s);
    b
}
fn typed(b: &mut Bench, s: &str) {
    for (i, t) in s.split('\t').enumerate() {
        if i > 0 {
            key(b, Key::Tab, NONE);
        }
        b.type_text(t);
    }
}
fn word(b: &mut Bench) -> &mut WordView {
    let i = b.app.current;
    let View::Word(v) = &mut b.app.tabs[i].view else { panic!() };
    v
}
/// The runs of a part, and whether they are bold.
fn runs(b: &mut Bench, name: &str) -> Vec<(String, bool)> {
    let d = b.app.tabs[b.app.current].bytes().unwrap();
    let x = String::from_utf8(::ooxml::Package::from_bytes(d).unwrap().part(name).unwrap()).unwrap();
    let text = |r: &str| Some(r.split_once(":t")?.1.split_once('>')?.1.split_once('<')?.0.to_string());
    x.split(":r>").filter_map(|r| Some((text(r)?, r.contains(" b=\"1\"") || r.contains("<w:b w:val=\"1\"/>")))).collect()
}
fn bold(b: &mut Bench, name: &str) -> String {
    runs(b, name).into_iter().filter(|c| c.1).map(|c| c.0).collect()
}
fn proposed(b: &mut Bench) -> String {
    let Some(WindowCommand::SaveAs { name, .. }) = b.app.make(Action::SaveAs) else { panic!() };
    name
}

#[test]
fn letters_inside_a_word_change_all_of_it() {
    let mut b = new(Action::NewDocument, "uno bonito dos");
    for _ in 0..7 {
        key(&mut b, Key::Left, NONE);
    }
    b.app.make(Action::Bold);
    b.paint();
    assert!(word(&mut b).appearance().bold);
    b.type_text("X");
    assert_eq!(bold(&mut b, "word/document.xml"), "bonXito");
    // At its end it is for what comes next.
    let mut b = new(Action::NewDocument, "uno");
    b.app.make(Action::Bold);
    b.type_text("X");
    assert_eq!(bold(&mut b, "word/document.xml"), "X");
}
#[test]
fn letters_inside_a_word_of_a_slide_change_all_of_it() {
    let mut b = Bench::presentation();
    b.type_text("uno bonito");
    key(&mut b, Key::Left, NONE);
    key(&mut b, Key::Left, NONE);
    b.app.make(Action::Bold);
    b.paint();
    assert_eq!(bold(&mut b, "ppt/slides/slide1.xml"), "bonito");
}
#[test]
fn the_button_of_a_colour_puts_the_last_one() {
    let mut b = new(Action::New, "1\n");
    let of = |b: &mut Bench| b.app.appearance().map(|a| (a.color, a.fill)).unwrap();
    b.app.make(Action::LastColor(true));
    assert_eq!(of(&mut b).1, Some(0xFFFF00));
    b.app.make(Action::LastColor(false));
    assert_eq!(of(&mut b).0, Some(0xFF0000));
    b.app.make(Action::Color(true, Some(0x00B050)));
    b.app.make(Action::Color(true, None));
    b.app.make(Action::LastColor(true));
    assert_eq!(of(&mut b).1, None);
    b.app.make(Action::Color(true, Some(0x00B050)));
    key(&mut b, Key::Down, NONE);
    b.app.make(Action::LastColor(true));
    assert_eq!(of(&mut b).1, Some(0x00B050));
}
#[test]
fn an_arrow_ends_a_formula_that_is_being_typed() {
    let mut b = new(Action::New, "5\n");
    b.type_text("=A1*2");
    key(&mut b, Key::Right, NONE);
    let Some(View::Sheet(v)) = b.app.view() else { panic!() };
    assert!(b.app.tabs[0].cell.is_none());
    assert_eq!(v.workbook.visible(&v.sheet().unwrap(), 1, 0), "10");
    assert_eq!(v.selection().unwrap().1, (1, 1));
    // After a sign it still points at the cells.
    b.type_text("=A1+");
    key(&mut b, Key::Up, NONE);
    assert!(b.app.tabs[0].cell.as_ref().unwrap().field.text.ends_with("+B1"));
}
#[test]
fn the_search_opens_with_what_is_selected_or_was_looked_for() {
    let mut b = new(Action::NewDocument, "casa mesa casa silla");
    b.app.make(Action::Find);
    b.type_text("mesa");
    key(&mut b, Key::Esc, NONE);
    key(&mut b, Key::End, CTRL);
    let end = word(&mut b).current_selection();
    b.app.make(Action::Find);
    assert_eq!(b.app.query.as_ref().unwrap().text, "mesa");
    assert_eq!(b.app.query.as_ref().unwrap().selected(), "mesa", "typing replaces it");
    key(&mut b, Key::Esc, NONE);
    assert_eq!(word(&mut b).current_selection(), end, "looking at it moves nothing");
    b.app.make(Action::Find);
    key(&mut b, Key::Enter, NONE);
    assert_eq!(word(&mut b).copy(), "mesa");
    key(&mut b, Key::Esc, NONE);
    // The second "casa".
    key(&mut b, Key::Home, CTRL);
    for _ in 0..10 {
        key(&mut b, Key::Right, NONE);
    }
    for _ in 0..4 {
        key(&mut b, Key::Right, Mods { shift: true, ..NONE });
    }
    b.app.make(Action::Find);
    assert_eq!(b.app.query.as_ref().unwrap().text, "casa");
    assert_eq!((word(&mut b).which, word(&mut b).matches.len()), (1, 2));
}
#[test]
fn a_new_document_is_offered_with_its_first_words() {
    let mut b = new(Action::NewDocument, "\nActa: 3/4\nmás");
    assert_eq!(proposed(&mut b), "Acta 3 4.docx");
    let mut b = Bench::presentation();
    assert!(proposed(&mut b).starts_with("Presentación 1."));
    b.type_text("Ventas de abril");
    assert_eq!(proposed(&mut b), "Ventas de abril.pptx");
    let mut b = new(Action::NewDocument, "");
    assert_eq!(proposed(&mut b), "Documento 1.docx");
}
#[test]
fn a_list_has_no_space_between_its_lines() {
    let mut b = new(Action::NewDocument, "antes\n");
    b.app.make(Action::ListText(false));
    b.type_text("uno\ndos\n\ndespués");
    let d = b.app.tabs[0].bytes().unwrap();
    let mut z = ::ooxml::Package::from_bytes(d).unwrap();
    let mut part = |n: &str| String::from_utf8(z.part(n).unwrap()).unwrap();
    let x = part("word/document.xml");
    let of = |t: &str| x.split("<w:p>").chain(x.split("<w:p ")).find(|p| p.contains(&format!(">{t}<"))).unwrap_or_else(|| panic!("{t}: {x}")).to_string();
    assert!(of("uno").contains("w:val=\"ListParagraph\"") && of("dos").contains("w:val=\"ListParagraph\""), "{x}");
    assert!(!of("antes").contains("ListParagraph") && !of("después").contains("ListParagraph"), "{x}");
    let s = part("word/styles.xml");
    let s = s.split("<w:style ").find(|s| s.contains("\"List Paragraph\"")).unwrap().to_string();
    assert!(s.contains("contextualSpacing"), "{s}");
    // Undone, everything is as it was.
    for _ in 0..40 {
        b.app.make(Action::Undo);
    }
    let d = b.app.tabs[0].bytes().unwrap();
    let s = String::from_utf8(::ooxml::Package::from_bytes(d).unwrap().part("word/styles.xml").unwrap()).unwrap();
    assert!(!s.contains("List Paragraph"));
}
#[test]
fn a_formula_offers_the_names_of_the_workbook() {
    let mut b = new(Action::New, "5\n");
    b.app.edit(|e, v| e.define_name(&mut v.workbook, None, "Ventas_2024", None, "$A$1")).unwrap();
    b.type_text("=2*ven");
    assert_eq!(b.app.suggested()[0], "Ventas_2024");
    key(&mut b, Key::Tab, NONE);
    assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=2*Ventas_2024");
    // Whole, there is nothing to choose and Enter ends the formula.
    key(&mut b, Key::Enter, NONE);
    let Some(View::Sheet(v)) = b.app.view() else { panic!() };
    assert_eq!(v.workbook.visible(&v.sheet().unwrap(), 1, 0), "10");
}
#[test]
fn enter_and_backspace_at_a_table() {
    let mut b = new(Action::NewDocument, "");
    b.app.edit_word(|e, s| e.insert_table(s, 3, 2));
    typed(&mut b, "a\tb\tc\td\te\tf");
    let rows = |b: &mut Bench| {
        let d = b.app.tabs[0].bytes().unwrap();
        let x = String::from_utf8(::ooxml::Package::from_bytes(d).unwrap().part("word/document.xml").unwrap()).unwrap();
        (x.matches("<w:tr>").count(), x.matches("<w:tc>").count(), x.split("<w:t>").skip(1).map(|t| t.split('<').next().unwrap()).collect::<String>(), x.find("<w:p>").or(x.find("<w:p ")) < x.find("<w:tbl>"))
    };
    let part = |b: &mut Bench, at: usize, part| {
        key(b, Key::Home, CTRL);
        for _ in 0..at {
            key(b, Key::Tab, NONE);
        }
        b.app.edit_word(move |e, s| e.select_cells(s.1.p, part));
    };
    use ::document::edit::TablePart;
    part(&mut b, 2, TablePart::Row);
    key(&mut b, Key::Delete, NONE);
    assert_eq!(rows(&mut b).2, "abef", "Delete empties");
    assert_eq!(rows(&mut b).0, 3);
    part(&mut b, 2, TablePart::Row);
    key(&mut b, Key::Backspace, NONE);
    assert_eq!(rows(&mut b).0, 2);
    part(&mut b, 1, TablePart::Column);
    key(&mut b, Key::Backspace, NONE);
    let r = rows(&mut b);
    assert_eq!((r.1, r.2.as_str(), r.3), (2, "ae", false));
    // At its start, Enter makes room over it; then it is any other.
    key(&mut b, Key::Home, CTRL);
    key(&mut b, Key::Enter, NONE);
    b.type_text("sobre");
    let r = rows(&mut b);
    assert_eq!((r.1, r.2.as_str(), r.3), (2, "sobreae", true));
    key(&mut b, Key::Down, NONE);
    b.app.edit_word(|e, s| e.select_cells(s.1.p, TablePart::Table));
    key(&mut b, Key::Backspace, NONE);
    let r = rows(&mut b);
    assert_eq!((r.0, r.2.as_str()), (0, "sobre"));
}
#[test]
fn duplicates_of_a_column_take_whole_rows_away() {
    let mut b = new(Action::New, "zona\tn\nsur\t1\neste\t2\nsur\t3\n");
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A2:A4").unwrap());
    b.app.dialog_action(dialog::Act::Open(dialog::Open::Duplicates));
    b.paint();
    key(&mut b, Key::Enter, NONE);
    let Some(View::Sheet(v)) = b.app.view() else { panic!() };
    let h = v.sheet().unwrap();
    let seen: Vec<String> = (0..4).map(|f| v.workbook.visible(&h, f, 0) + &v.workbook.visible(&h, f, 1)).collect();
    assert_eq!(seen, ["zonan", "sur1", "este2", ""]);
}
#[test]
fn a_click_beside_a_table_chooses_its_rows_and_columns() {
    let mut b = new(Action::NewDocument, "");
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    typed(&mut b, "a\tb\tc\td");
    let v = word(&mut b);
    let g = v.pages[0].tables[0].clone();
    let (c, side) = (v.to_screen(0, g.bbox), g.borders[1]);
    b.click(c[0] + c[2] * 0.75, c[1] - 4.);
    assert_eq!(word(&mut b).copy(), "b\nd");
    b.click(c[0] - 5., c[1] + c[3] * 0.75);
    assert_eq!(word(&mut b).copy(), "c\td");
    // Two clicks on the edge of the first column, that has little in it.
    let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
    for n in [1, 2] {
        b.app.press(x, y, NONE, n);
        b.app.release(x, y);
    }
    b.paint();
    let g = &word(&mut b).pages[0].tables[0];
    assert!(g.borders[1] < side / 2. && (g.borders[2] - g.borders[1] - side).abs() < 1., "{:?}", g.borders);
}
/// They are looked at with each frame.
#[test]
fn thousands_of_chosen_cells_are_painted_at_once() {
    let mut b = new(Action::NewDocument, "");
    b.app.edit_word(|e, s| e.insert_table(s, 100, 30));
    b.app.edit_word(|e, s| {
        let all = e.select_cells(s.1.p, ::document::edit::TablePart::Table)?;
        e.format_value(all, &[document::edit::CharFormat::Size(3.)])
    });
    b.paint();
    let v = word(&mut b);
    let (n, times) = (v.pages[0].tables[0].cells.len(), 50);
    let c = v.chosen_for_tests().unwrap();
    let t = testdir::CpuTimer::start();
    let mut painted = 0;
    for _ in 0..times {
        painted = v.painted_for_tests(&c);
    }
    let t = t.elapsed() / times;
    println!("{n} cells, {painted} boxes: {t:?}");
    assert!(n > 2000 && painted == n, "{n} {painted}");
    assert!(t.as_secs_f32() < 0.02, "{t:?}");
}
#[test]
fn delete_row_takes_all_the_chosen_ones() {
    let mut b = new(Action::NewDocument, "");
    b.app.edit_word(|e, s| e.insert_table(s, 3, 3));
    typed(&mut b, "a\tb\tc\td\te\tf\tg\th\ti");
    let left = |b: &mut Bench| {
        b.paint();
        let v = word(b);
        let mut ids: Vec<u32> = v.pages[0].texts.iter().map(|t| t.source.p).collect();
        ids.dedup();
        let e = v.editor().unwrap();
        ids.into_iter().filter(|p| e.in_table(*p)).map(|p| e.logical(p)).collect::<String>()
    };
    let choose = |b: &mut Bench, n: usize, k: Key| {
        key(b, Key::Home, CTRL);
        for _ in 0..n {
            key(b, k, Mods { shift: true, ..NONE });
        }
    };
    choose(&mut b, 1, Key::Down);
    b.app.make(Action::TableCells(false, true));
    assert_eq!(left(&mut b), "ghi");
    b.app.make(Action::Undo);
    choose(&mut b, 2, Key::Right);
    b.app.make(Action::TableCells(true, true));
    assert_eq!(left(&mut b), "cfi");
}
#[test]
fn a_percentage_has_the_decimals_it_needs() {
    for (n, seen) in [("0,5", "50%"), ("0,125", "12,5%"), ("0,1234", "12,34%"), ("1/3", "33,33%"), ("-2", "-200%")] {
        let n = if n == "1/3" { "=1/3" } else { n };
        let mut b = new(Action::New, &format!("{n}\n"));
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A1").unwrap());
        b.action(Action::Format(5));
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        let c = h.in_range(::spreadsheet::Range::read("A1").unwrap()).next().unwrap().1;
        assert_eq!(v.workbook.text(&h, c).formatted.text.replace(['\u{a0}', ' '], ""), seen, "{n}");
    }
    // The one of the list says two.
    let mut b = new(Action::New, "0,5\n");
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A1").unwrap());
    b.app.make(Action::Format(sheet::TWO_DECIMALS));
    let v = b.app.sheet_view().unwrap();
    let h = v.sheet().unwrap();
    assert_eq!(v.workbook.visible(&h, 0, 0), "50,00%");
}
#[test]
fn a_cell_of_a_table_begins_with_a_capital() {
    let mut b = new(Action::NewDocument, "");
    b.app.spell.autocorrect = true;
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    typed(&mut b, "norte\tkg y más\tsur\t");
    let text = |b: &mut Bench| {
        let v = word(b);
        let mut ids: Vec<u32> = v.pages[0].texts.iter().map(|t| t.source.p).collect();
        ids.dedup();
        let e = v.editor().unwrap();
        ids.into_iter().filter(|p| e.in_table(*p)).map(|p| e.logical(p)).collect::<Vec<_>>()
    };
    assert_eq!(text(&mut b), ["Norte", "Kg y más", "Sur", ""]);
    // Only what has just been typed.
    b.app.edit_word(|e, s| e.write(s, "este", &[]));
    key(&mut b, Key::Home, CTRL);
    for _ in 0..3 {
        key(&mut b, Key::Tab, NONE);
    }
    key(&mut b, Key::Tab, Mods { shift: true, ..NONE });
    assert_eq!(text(&mut b)[3], "este");
}
