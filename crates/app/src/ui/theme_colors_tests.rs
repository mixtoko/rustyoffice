//! The colours of the theme in the drop-down of colours: what takes one follows the theme.
use super::impress::Op;
use super::tests::Bench;
use super::*;
use ooxml::theme::picked::{of_theme, plain};

const BLUE: u32 = 0x4472C4;
/// Another theme: only the first accent is not the usual one.
fn other() -> [u32; 12] {
    let mut c = ooxml::theme::Theme::default().colors;
    c[4] = 0x00A000;
    c
}

impl Bench {
    fn type_plain(&mut self, s: &str) {
        for c in s.chars() {
            self.app.key(Key::Char(c.to_lowercase().next().unwrap()), Mods::default(), Some(&c.to_string()));
        }
        self.paint();
    }
    /// A click on the first accent of the theme, `tone` percent lighter, in what `a` opens.
    fn pick_accent(&mut self, a: Action, tone: i8) -> u32 {
        self.action(a);
        self.pick_accent_open(tone)
    }
    fn pick_accent_open(&mut self, tone: i8) -> u32 {
        assert!(self.app.picker.open.is_some());
        let color = |a: &Action| match *a {
            Action::Color(_, c) | Action::Dialog(dialog::Act::Color(_, c)) | Action::WriterLayout(writer_layout::Am::PageColor(c)) | Action::Impress(Op::Outline(c)) => c,
            _ => None,
        };
        let (r, c) = self.app.areas.iter().find_map(|z| color(&z.1).filter(|c| of_theme(*c) == Some((4, tone))).map(|c| (z.0, c))).expect("offered");
        self.click(r[0] + 3., r[1] + 3.);
        assert!(self.app.picker.open.is_none());
        c
    }
    pub(in crate::ui) fn part(&mut self, name: &str) -> String {
        let b = self.app.tabs[self.app.current].bytes().unwrap();
        ooxml::Package::from_bytes(b).unwrap().part(name).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
    }
}

#[test]
fn in_a_text() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.type_plain("hola");
    b.app.make(Action::All);
    b.paint();
    let c = b.pick_accent(Action::MenuColor(false), 40);
    assert_eq!(b.app.appearance().unwrap().color, Some(plain(c)));
    b.pick_accent(Action::MenuColor(true), 0);
    let x = b.part("word/document.xml");
    assert!(x.contains(&format!("w:color w:val=\"{:06X}\" w:themeColor=\"accent1\" w:themeTint=\"99\"", plain(c))), "{x}");
    assert!(x.contains("w:themeFill=\"accent1\""), "{x}");
    assert!(b.app.picker_recent().is_empty(), "one of the theme is not kept as another colour");
    // The document changes its theme, and the letters with it.
    let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
    let s = v.selection().unwrap();
    v.with_editor_mut(|e| e.set_colors_and_fonts(s, "x", other(), "Carlito", "Carlito").unwrap()).unwrap();
    b.paint();
    let now = plain(ooxml::theme::Theme { colors: other(), ..Default::default() }.picked(4, 40));
    let d = b.app.tabs[b.app.current].bytes().unwrap();
    let mut b = Bench::new();
    b.open("a.docx", &d);
    b.app.prepare_word().unwrap();
    b.app.make(Action::All);
    let a = b.app.appearance().unwrap();
    assert_eq!((a.color, a.fill), (Some(now), Some(0x00A000)));
}
#[test]
fn in_the_pages_of_a_text() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.make(Action::WriterLayout(writer_layout::Am::PageColorMenu));
    b.paint();
    b.pick_accent_open(80);
    assert!(b.part("word/document.xml").contains("w:themeColor=\"accent1\" w:themeTint=\"33\""));
}
#[test]
fn in_a_slide() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::Shape(0)));
    b.paint();
    b.pick_accent(Action::MenuColor(true), 60);
    b.app.make(Action::Impress(Op::OutlineMenu));
    b.paint();
    b.pick_accent_open(-25);
    let x = b.part("ppt/slides/slide1.xml");
    assert!(x.contains("<a:schemeClr val=\"accent1\"><a:lumMod val=\"40000\"/><a:lumOff val=\"60000\"/></a:schemeClr>"), "{x}");
    assert!(x.contains("<a:schemeClr val=\"accent1\"><a:lumMod val=\"75000\"/></a:schemeClr>"), "{x}");
    let v = b.app.slides().unwrap();
    v.editor.as_mut().unwrap().set_colors_and_fonts("x", other(), "Carlito", "Carlito").unwrap();
    b.paint();
    b.app.make(Action::MenuColor(true));
    b.paint();
    // What the drop-down offers now is the new theme.
    let t = ooxml::theme::Theme { colors: other(), ..Default::default() };
    assert_eq!(b.app.picker.open.as_ref().unwrap().theme_offered().unwrap()[4], t.swatches()[4]);
}
#[test]
fn in_a_sheet() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    // A new one has the usual one, as in Excel.
    assert!(b.part("xl/theme/theme1.xml").contains("4472C4") && b.part("xl/styles.xml").contains("<scheme val=\"minor\"/>"));
    b.app.make(Action::MenuColor(true));
    b.app.make(Action::Color(true, Some(BLUE)));
    b.app.picker.open = None;
    let c = b.pick_accent(Action::MenuColor(true), 40);
    assert_eq!(b.app.appearance().unwrap().fill, Some(plain(c)));
    b.pick_accent(Action::MenuColor(false), 0);
    let x = b.part("xl/styles.xml");
    assert!(x.contains("theme=\"4\" tint=\"0.39997558519241921\"") || x.contains("theme=\"4\" tint=\"0.3999"), "{x}");
    assert!(x.contains("<color theme=\"4\"/>"), "{x}");
    assert!(b.part("xl/theme/theme1.xml").contains("accent1"));
    // And as Excel does with another theme.
    let d = b.app.tabs[b.app.current].bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(d).unwrap();
    let t = String::from_utf8(q.part("xl/theme/theme1.xml").unwrap().to_vec()).unwrap().replace("4472C4", "00A000");
    q.set("xl/theme/theme1.xml", t.into_bytes());
    let mut b = Bench::new();
    b.open("a.xlsx", &q.write().unwrap());
    let a = b.app.appearance().unwrap();
    assert_eq!((a.color, a.fill), (Some(0x00A000), Some(plain(ooxml::theme::Theme { colors: other(), ..Default::default() }.picked(4, 40)))));
}
/// What cannot follow the theme takes its colours as any other; Preferences have no document.
#[test]
fn where_it_cannot_be_followed() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::Master(super::impress::OpP::Colors)));
    b.paint();
    b.app.open_picker(picker::Kind::Color(true), picker::Target::Dialog(10), [10., 10., 50., 20.], "");
    assert!(b.app.picker.open.as_ref().unwrap().theme_offered().unwrap().iter().flatten().all(|c| of_theme(*c).is_none()));
    b.app.open_picker(picker::Kind::Color(true), picker::Target::Preference, [10., 10., 50., 20.], "");
    assert!(b.app.picker.open.as_ref().unwrap().theme_offered().is_none());
}
#[test]
fn each_has_a_name() {
    let t = ooxml::theme::Theme::default().swatches();
    assert_eq!(picker::theme_name(t[4][1]).unwrap(), "Énfasis 1, más claro 80 %");
    assert_eq!(picker::theme_name(t[0][5]).unwrap(), "Fondo 1, más oscuro 50 %");
    assert_eq!(picker::theme_name(BLUE), None);
}
/// Once saved as OpenDocument and read again they are still those of the theme.
#[test]
fn in_opendocument() {
    let color = "<loext:XX-complex-color loext:theme-type=\"accent1\" loext:color-type=\"theme\"><loext:transformation loext:type=\"lummod\" loext:value=\"6000\"/><loext:transformation loext:type=\"lumoff\" loext:value=\"4000\"/></loext:XX-complex-color>";
    let said = |b: &[u8], part: &str, what: &[&str]| {
        let x = String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(part).unwrap().to_vec()).unwrap();
        assert!(!x.contains('\u{1}'), "{x}");
        for w in what {
            assert!(x.contains(&color.replace("XX", w)), "{w}: {x}");
        }
        x
    };
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.type_plain("hola");
    b.app.make(Action::All);
    b.pick_accent(Action::MenuColor(false), 40);
    let o = odf::text::from_docx(&b.app.tabs[b.app.current].bytes().unwrap()).unwrap().bytes;
    said(&o, "content.xml", &["char"]);
    assert!(said(&o, "styles.xml", &[]).contains("<loext:color loext:name=\"accent1\" loext:color=\"#4472c4\"/>"));
    let x = said(&odf::text::to_docx(&o).unwrap().bytes, "word/document.xml", &[]);
    assert!(x.contains("w:themeColor=\"accent1\" w:themeTint=\"99\""), "{x}");

    let mut b = Bench::new();
    b.app.make(Action::New);
    b.type_plain("hola");
    b.key(Key::Enter, false);
    b.key(Key::Up, false);
    b.pick_accent(Action::MenuColor(false), 40);
    b.pick_accent(Action::MenuColor(true), 40);
    let o = odf::sheets::from_xlsx(&b.app.tabs[b.app.current].bytes().unwrap()).unwrap().bytes;
    said(&o, "content.xml", &["char", "background"]);
    assert!(said(&o, "styles.xml", &[]).contains("<loext:color loext:name=\"accent1\" loext:color=\"#4472c4\"/>"));
    let back = odf::sheets::to_xlsx(&o).unwrap().bytes;
    let x = said(&back, "xl/styles.xml", &[]);
    assert!(x.matches("theme=\"4\" tint=\"0.3999").count() >= 2, "{x}");
    assert!(said(&back, "xl/theme/theme1.xml", &[]).contains("4472C4"));

    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::Shape(0)));
    b.paint();
    b.pick_accent(Action::MenuColor(true), 40);
    b.app.make(Action::Impress(Op::OutlineMenu));
    b.paint();
    b.pick_accent_open(40);
    let o = odf::slides::from_pptx(&b.app.tabs[b.app.current].bytes().unwrap()).unwrap().bytes;
    said(&o, "content.xml", &["fill", "stroke"]);
    let x = said(&odf::slides::to_pptx(&o).unwrap().bytes, "ppt/slides/slide1.xml", &[]);
    assert_eq!(x.matches("<a:schemeClr val=\"accent1\"><a:lumMod val=\"60000\"/><a:lumOff val=\"40000\"/></a:schemeClr>").count(), 2, "{x}");
}
/// Copied to another document it follows the theme there; a web page only takes the colour that is seen.
#[test]
fn copied_to_another_document() {
    use crate::clip::{Memory, Offer, Source};
    let copy = |b: &mut Bench| {
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
        b.paint();
        Memory(Some(Offer::new(s, b.app.take_extra())))
    };
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.type_plain("hola");
    b.app.make(Action::All);
    b.paint();
    b.pick_accent(Action::MenuColor(false), 40);
    let mut c = copy(&mut b);
    if let Some(h) = c.html() {
        assert!(h.to_uppercase().contains("8FAADC"), "{h}");
    }
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.paste_from(&mut c);
    b.paint();
    let x = b.part("word/document.xml");
    assert!(x.contains("w:themeColor=\"accent1\" w:themeTint=\"99\""), "{x}");

    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::Shape(0)));
    b.paint();
    b.pick_accent(Action::MenuColor(true), 60);
    let mut c = copy(&mut b);
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.paint();
    b.app.paste_from(&mut c);
    b.paint();
    let x = b.part("ppt/slides/slide1.xml");
    assert!(x.contains("<a:schemeClr val=\"accent1\"><a:lumMod val=\"40000\"/><a:lumOff val=\"60000\"/></a:schemeClr>"), "{x}");
}
/// Format > Colours and fonts: everything of the workbook that is of the theme changes on the screen.
#[test]
fn a_whole_workbook() {
    use super::dialog::Act;
    use ::spreadsheet::{shapes::Shape, sparklines::Group, Range};
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.app.paste("City\tNorth\na\t5\nb\t3\nc\t4\n");
    let accent = ooxml::theme::Theme::default().picked(4, 0);
    let at = |s: &str| Range::read(s).unwrap();
    b.app.edit(|e, v| {
        e.insert_chart(&mut v.workbook, 0, at("A1:B4"), ooxml::chart::preset::COLUMNS)?;
        let mut s = Shape::new("rect");
        s.fill = Some(accent);
        e.insert_shape(&mut v.workbook, 0, [0., 300., 80., 40.], &s)?;
        e.insert_sparklines(&mut v.workbook, 0, at("C2"), (0, at("B2:B4")), &Group { class: ::spreadsheet::sparklines::Class::Column, series: accent, ..Default::default() })
    })
    .unwrap();
    b.paint();
    let open = |b: &mut Bench| {
        b.app.make(super::calc_more::order(super::calc_more::More::Theme));
        b.paint();
        assert!(b.app.dialog.is_some());
    };
    let was = b.pixels_of(BLUE);
    assert!(was > 3200, "{was}");
    // Accepted as it is, nothing changes.
    let saved = b.app.tabs[b.app.current].bytes().unwrap();
    open(&mut b);
    b.app.dialog_action(Act::Accept);
    b.paint();
    assert!(b.app.dialog.is_none() && b.app.tabs[b.app.current].bytes().unwrap() == saved);
    open(&mut b);
    b.app.dialog_action(Act::Choose(1, 3));
    b.app.dialog_action(Act::Color(14, Some(0x00A000)));
    b.app.dialog_action(Act::Accept);
    b.paint();
    assert!(b.app.dialog.is_none());
    assert_eq!((b.pixels_of(BLUE), b.pixels_of(0x00A000)), (0, was));
    let letters = presentation::edit::THEMES[2].3;
    assert_eq!(b.app.appearance().unwrap().font, letters);
    assert!(b.part("xl/theme/theme1.xml").contains("00A000") && b.part("xl/styles.xml").contains(letters));
    // One step, there and back.
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!((b.pixels_of(BLUE), b.pixels_of(0x00A000)), (was, 0));
    b.app.make(Action::Redo);
    b.paint();
    assert_eq!((b.pixels_of(BLUE), b.pixels_of(0x00A000)), (0, was));
    // A CSV is edited as any other workbook.
    let mut b = Bench::new();
    b.open("a.csv", b"a;b\n1;2\n");
    b.app.make(super::calc_more::order(super::calc_more::More::Theme));
    b.app.dialog_action(Act::Choose(1, 3));
    b.app.dialog_action(Act::Accept);
    assert_eq!(b.app.sheet_view().unwrap().workbook.styles.theme.colors, presentation::edit::THEMES[2].1);
}
