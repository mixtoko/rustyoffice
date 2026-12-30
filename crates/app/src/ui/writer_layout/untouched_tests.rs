//! Every dialog opened over a document with values it does not offer: accepting it as it is
//! changes nothing, and changing one thing leaves the rest.
use super::dialog::Value;
use super::tools_tests::{set, vw};
use super::*;
use crate::ui::dialog::{Act, Open};
use crate::ui::tests::Bench;

const DRAWING: &str = r#"<w:drawing><wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="2" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="margin"><wp:align>center</wp:align></wp:positionH><wp:positionV relativeFrom="page"><wp:align>bottom</wp:align></wp:positionV><wp:extent cx="1800000" cy="900000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapSquare wrapText="bothSides"/><wp:docPr id="7" name="Box"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1800000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:lin ang="0"/></a:gradFill><a:ln w="38100" cmpd="dbl"><a:solidFill><a:srgbClr val="00AA00"/></a:solidFill><a:prstDash val="lgDash"/></a:ln></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing>"#;

const PARAGRAPH: &str = r#"<w:p><w:pPr><w:pBdr><w:top w:val="wave" w:sz="6" w:space="1" w:color="FF0000"/><w:bottom w:val="triple" w:sz="18" w:space="4" w:color="0000FF"/></w:pBdr><w:shd w:val="pct25" w:color="FF0000" w:fill="FFFF00"/><w:tabs><w:tab w:val="left" w:leader="middleDot" w:pos="1440"/><w:tab w:val="num" w:pos="2000"/><w:tab w:val="right" w:leader="heavy" w:pos="5000"/></w:tabs><w:spacing w:before="123" w:beforeAutospacing="1" w:line="333" w:lineRule="exact"/><w:ind w:leftChars="100" w:left="211" w:hanging="117"/><w:jc w:val="distribute"/><w:textAlignment w:val="top"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Carlito" w:hAnsi="Carlito" w:cs="Arial"/><w:b/><w:strike/><w:color w:val="FF0000" w:themeColor="accent1"/><w:spacing w:val="13"/><w:w w:val="77"/><w:sz w:val="23"/><w:highlight w:val="darkCyan"/><w:u w:val="wavyDouble" w:color="00FF00"/><w:effect w:val="shimmer"/><w:em w:val="dot"/><w:vertAlign w:val="superscript"/></w:rPr><w:t>Texto con todo</w:t></w:r></w:p>"#;

const TABLE: &str = r#"<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="4321" w:type="dxa"/><w:jc w:val="end"/><w:tblInd w:w="77" w:type="dxa"/><w:tblBorders><w:top w:val="triple" w:sz="8" w:space="0" w:color="FF0000"/></w:tblBorders><w:tblCellMar><w:left w:w="33" w:type="dxa"/><w:right w:w="99" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2321"/></w:tblGrid><w:tr><w:trPr><w:cantSplit/><w:trHeight w:val="701" w:hRule="exact"/><w:tblHeader/></w:trPr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:shd w:val="pct25" w:color="FF0000" w:fill="FFFF00"/><w:tcMar><w:top w:w="41" w:type="dxa"/></w:tcMar><w:vAlign w:val="both"/></w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="2321" w:type="dxa"/></w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>"#;

const SECTION: &str = r#"<w:sectPr><w:footnotePr><w:numFmt w:val="chicago"/></w:footnotePr><w:pgSz w:w="11907" w:h="16839" w:code="9"/><w:pgMar w:top="-1417" w:right="1701" w:bottom="1417" w:left="1701" w:header="709" w:footer="708" w:gutter="13"/><w:pgBorders w:offsetFrom="page" w:display="firstPage" w:zOrder="back"><w:top w:val="apples" w:sz="24" w:space="24" w:color="FF0000"/><w:bottom w:val="thinThickSmallGap" w:sz="12" w:space="10" w:color="0000FF"/></w:pgBorders><w:lnNumType w:countBy="5" w:start="3" w:distance="133" w:restart="newSection"/><w:pgNumType w:fmt="numberInDash" w:start="7" w:chapStyle="1"/><w:cols w:num="2" w:sep="1" w:space="333" w:equalWidth="0"><w:col w:w="3000" w:space="333"/><w:col w:w="5172"/></w:cols><w:vAlign w:val="both"/><w:docGrid w:linePitch="360"/></w:sectPr>"#;

fn opened(body: &str) -> Bench {
    let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/styles.xml").unwrap().to_vec()).unwrap();
    q.set("word/styles.xml", x.replace("</w:styles>", "<w:style w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"Annex\"><w:name w:val=\"annex 1\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/></w:style></w:styles>").into_bytes());
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let (a, z) = (x.find("<w:body>").unwrap() + 8, x.find("</w:body>").unwrap());
    q.set("word/document.xml", format!("{}{body}{SECTION}{}", &x[..a], &x[z..]).into_bytes());
    let mut b = Bench::new();
    b.open("odd.docx", &q.write().unwrap());
    let r = b.app.prepare_word();
    assert!(r.is_ok(), "{r:?}");
    b.paint();
    b
}
fn xml(b: &mut Bench) -> String {
    let v = vw(b).with_editor_mut(|e| e.bytes().unwrap()).unwrap();
    String::from_utf8(ooxml::Package::from_bytes(v).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap()
}
fn choose_object(b: &mut Bench) {
    let r = vw(b).pages[0].objects[0].bbox;
    let r = vw(b).to_screen(0, r);
    assert!(b.app.object_menu(r[0] + r[2] / 2., r[1] + r[3] / 2.));
    b.app.menu = None;
}
/// The tags of one that are not in the other, whatever the order of their attributes.
fn only(a: &str, b: &str) -> Vec<String> {
    let tags = |s: &str| {
        let one = |t: &str| {
            let v: Vec<&str> = t.trim_end_matches(['>', '/']).split('"').collect();
            let mut v: Vec<String> = v.chunks(2).map(|c| c.join("\"").trim().to_string()).collect();
            v.sort();
            v.join(" ")
        };
        s.split_inclusive('>').map(one).collect::<Vec<_>>()
    };
    let mut there = tags(b);
    tags(a).into_iter().filter(|t| there.iter().position(|x| x == t).map(|i| there.remove(i)).is_none()).collect()
}
fn accept(b: &mut Bench) {
    if b.app.dialog.is_some() {
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    } else {
        b.app.writer_layout_cmd(Am::Accept);
        assert!(b.app.writer_layout.dialog.is_none(), "{:?}", b.app.writer_layout.dialog.as_ref().and_then(|d| d.error.clone()));
    }
    b.wait();
}
fn with_object() -> Bench {
    let mut b = opened(&format!("<w:p><w:r>{DRAWING}</w:r></w:p>"));
    choose_object(&mut b);
    b
}
/// Opens a form, changes it and says what the document loses and gains.
fn changed(b: &mut Bench, am: Am, f: impl FnOnce(&mut Bench)) -> (String, String) {
    let was = xml(b);
    b.app.writer_layout_cmd(am);
    b.paint();
    f(b);
    accept(b);
    let now = xml(b);
    (only(&was, &now).concat(), only(&now, &was).concat())
}
fn pick(b: &mut Bench, i: u8, k: u16) {
    b.app.form_act(Act::Choose(i, k));
}

#[test]
fn accepting_as_it_is_changes_nothing() {
    let page = [Am::PageFormat, Am::PageBorders, Am::ColumnsDialog, Am::NotesDialog, Am::NoteLineDialog, Am::LineNumbering, Am::HyphenOptions];
    let table = [Am::TableProps, Am::TableSize];
    let object = [Am::FramePosition, Am::Size, Am::Border, Am::Fill, Am::Effects, Am::AltText, Am::ObjectLink];
    let all = page.iter().map(|a| (PARAGRAPH, *a)).chain(table.iter().map(|a| (TABLE, *a))).chain(object.iter().map(|a| ("", *a)));
    for (body, am) in all {
        let mut b = if body.is_empty() { with_object() } else { opened(body) };
        let r = changed(&mut b, am, |b| assert!(b.app.writer_layout.dialog.is_some() || b.app.dialog.is_some(), "{am:?}: {:?}", b.app.tabs[0].note));
        assert_eq!(r, Default::default(), "{am:?}");
    }
    for page in 0..4 {
        let mut b = opened(PARAGRAPH);
        let was = xml(&mut b);
        b.app.open_para_form(page);
        b.paint();
        accept(&mut b);
        assert_eq!(xml(&mut b), was, "{page}");
    }
    let mut b = opened(PARAGRAPH);
    b.key(Key::Char('a'), true);
    let was = xml(&mut b);
    b.app.make(Action::Dialog(Act::Open(Open::Letters)));
    b.paint();
    accept(&mut b);
    assert_eq!(only(&was, &xml(&mut b)), Vec::<String>::new());
}

#[test]
fn a_change_of_the_page_leaves_the_rest() {
    let mut b = opened(PARAGRAPH);
    let (lost, new) = changed(&mut b, Am::PageFormat, |b| {
        // The format of its numbers is not one of the usual ones, and it is shown.
        let d = b.app.writer_layout.dialog.as_ref().unwrap();
        assert!(matches!(&d.fields[10].1, Value::Choose(k, v) if v[*k] == "- 1 -, - 2 -, - 3 -"));
        set(b, 6, "2");
    });
    assert!(lost.contains("w:left=\"1701") && !lost.contains("pgSz") && !lost.contains("pgNumType") && !lost.contains("vAlign"), "{lost}");
    assert!(new.contains("w:left=\"1134") && new.contains("w:top=\"-1417"), "{new}");
    // An exact margin goes on being one.
    let (_, new) = changed(&mut b, Am::PageFormat, |b| set(b, 4, "2"));
    assert!(new.contains("w:top=\"-1134"), "{new}");
    let (lost, new) = changed(&mut b, Am::PageFormat, |b| pick(b, 10, 1));
    assert!(lost.contains("numberInDash") && new.contains("lowerRoman") && new.contains("chapStyle"), "{lost} {new}");
}

#[test]
fn page_borders_side_by_side() {
    let mut b = opened(PARAGRAPH);
    // Only the colour: each side keeps its line, its width and how far it is.
    let (lost, new) = changed(&mut b, Am::PageBorders, |b| drop(b.app.writer_layout_cmd(Am::Color(2, Some(0x00AA00)))));
    assert!(!lost.contains("pgBorders") && new.contains("sz=\"24") && new.contains("sz=\"12") && new.contains("space=\"10") && new.matches("00AA00").count() == 2 && new.contains("apples") && new.contains("thinThickSmallGap"), "{lost} {new}");
    // One more side and one less.
    let (lost, new) = changed(&mut b, Am::PageBorders, |b| {
        b.app.form_act(Act::Toggle(9));
        b.app.form_act(Act::Toggle(8));
    });
    assert!(lost.contains("w:bottom") && !lost.contains("w:top") && new.contains("w:left") && !new.contains("w:right"), "{lost} {new}");
    assert!(xml(&mut b).contains("offsetFrom=\"page\""));
    let (_, new) = changed(&mut b, Am::PageBorders, |b| pick(b, 5, 0));
    assert!(new.contains("offsetFrom=\"text"), "{new}");
    let (lost, _) = changed(&mut b, Am::PageBorders, |b| assert!(b.app.form_act(Act::Toggle(0))));
    assert!(lost.contains("pgBorders") && !xml(&mut b).contains("pgBorders"));
}

/// In a dialog of the slides: a choice of a list, by its place in the dialog, or what is written.
fn act(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}
fn write(b: &mut Bench, id: u8, s: &str) {
    b.app.dialog.as_mut().unwrap().set(id, s);
}

#[test]
fn line_and_fill_of_a_shape() {
    let mut b = with_object();
    let (lost, new) = changed(&mut b, Am::Border, |b| write(b, 12, "2"));
    // The same dashes and the same double line.
    assert!(lost.contains("w=\"38100") && new.contains("w=\"25400") && new.contains("cmpd=\"dbl") && !lost.contains("Dash") && !lost.contains("00AA00"), "{lost} {new}");
    let k = presentation::edit::DASHES.iter().position(|d| d.1 == "dashDot").unwrap() as u16;
    let (lost, new) = changed(&mut b, Am::Border, |b| act(b, Act::Choose(14, k)));
    assert!(lost.contains("lgDash") && new.contains("\"dashDot") && !lost.contains("a:ln"), "{lost} {new}");
    // The gradient is there, and one of its colours is changed.
    let (lost, new) = changed(&mut b, Am::Fill, |b| {
        assert_eq!(b.app.dialog.as_ref().unwrap().text(23), "0");
        act(b, Act::Color(40, Some(0x123456)));
    });
    assert!(lost.contains("FF0000") && new.contains("123456") && !lost.contains("0000FF") && !lost.contains("00AA00"), "{lost} {new}");
    let (lost, new) = changed(&mut b, Am::Fill, |b| {
        act(b, Act::Choose(20, 1));
        act(b, Act::Color(11, Some(0x654321)));
        write(b, 13, "25");
    });
    assert!(lost.contains("gradFill") && new.contains("654321") && new.contains("alpha val=\"75000"), "{lost} {new}");
    // One step each.
    b.app.make(Action::Undo);
    assert!(xml(&mut b).contains("123456"));
}

/// A dash with lengths of its own, asked for, drawn, saved and there again.
#[test]
fn a_dash_of_its_own() {
    let mut b = with_object();
    let own = presentation::edit::DASHES.len() as u16;
    let (_, new) = changed(&mut b, Am::Border, |b| {
        act(b, Act::Choose(14, own));
        write(b, 21, "6");
        write(b, 22, "2,5");
    });
    assert!(new.contains("a:custDash") && new.contains("d=\"600000") && new.contains("sp=\"250000"), "{new}");
    b.paint();
    let drawn = vw(&mut b).pages[0].commands.iter().any(|c| matches!(c, render::Command::Figure(g) if g.stroke.is_some_and(|s| s.dash == render::Dash::Own(600, 250))));
    assert!(drawn);
    let (lost, new) = changed(&mut b, Am::Border, |b| {
        let d = b.app.dialog.as_ref().unwrap();
        assert_eq!((d.text(21), d.text(22)), ("6", "2,5"));
    });
    assert_eq!((lost, new), Default::default());
    let (lost, new) = changed(&mut b, Am::Border, |b| act(b, Act::Choose(14, 0)));
    assert!(lost.contains("custDash") && !new.contains("custDash"), "{lost} {new}");
}
#[test]
fn a_pattern_a_picture_and_the_effects_of_a_shape() {
    let mut b = with_object();
    // Its kinds are those of its files: without hatches, the fourth is a pattern.
    let (_, new) = changed(&mut b, Am::Fill, |b| act(b, Act::Choose(20, 3)));
    assert!(new.contains("a:pattFill prst="), "{new}");
    // The dialog asks for the picture, and goes on when it comes.
    let d = testdir::TempDir::new("shape-picture");
    let file = d.path().join("fill.png");
    std::fs::write(&file, render::image_write::fast_png(&[90; 64], 4, 4).unwrap()).unwrap();
    let (lost, new) = changed(&mut b, Am::Fill, |b| {
        act(b, Act::Choose(20, 4));
        act(b, Act::Button(34));
        let Some(WindowCommand::Image(id)) = b.app.ask_sound() else { panic!("asks for a picture") };
        assert!(b.app.ask_sound().is_none());
        b.app.handle_event(crate::ui::Event::Image(id, file));
        assert!(b.app.dialog.is_some());
        act(b, Act::Choose(31, 2));
    });
    assert!(lost.contains("pattFill") && new.contains("a:blip r:embed=") && new.contains("a:tile"), "{lost} {new}");
    let (lost, new) = changed(&mut b, Am::Effects, |b| {
        act(b, Act::Toggle(40));
        act(b, Act::Toggle(48));
        write(b, 50, "12");
    });
    assert!(lost.is_empty() && new.contains("a:outerShdw") && new.contains("a:glow rad=\"152400"), "{lost} {new}");
    // They are drawn, and what is drawn does not lose them.
    let art = vw(&mut b).pages[0].commands.iter().filter(|c| matches!(c, render::Command::Figure(g) if matches!(g.fill, Some(render::Paint::Image { .. } | render::Paint::Tiled(_))))).count();
    assert!(art >= 2, "{art}");
    let (lost, new) = changed(&mut b, Am::Effects, |b| act(b, Act::Toggle(40)));
    assert!(lost.contains("outerShdw") && !lost.contains("a:glow") && new.is_empty(), "{lost} {new}");
    // Written, opened and as it was.
    let bytes = vw(&mut b).with_editor_mut(|e| e.bytes().unwrap()).unwrap();
    let mut b = Bench::new();
    b.open("again.docx", &bytes);
    b.app.prepare_word().unwrap();
    b.paint();
    choose_object(&mut b);
    b.app.writer_layout_cmd(Am::Fill);
    b.paint();
    assert_eq!(changed_nothing(&mut b), "");
}
fn changed_nothing(b: &mut Bench) -> String {
    let was = xml(b);
    accept(b);
    let now = xml(b);
    only(&was, &now).concat() + &only(&now, &was).concat()
}

#[test]
fn a_frame_to_one_side_or_at_a_distance() {
    let mut b = with_object();
    let (lost, new) = changed(&mut b, Am::FramePosition, |b| pick(b, 9, 3));
    assert!(lost.contains("center") && new.contains("right<") && !lost.contains("bottom"), "{lost} {new}");
    // Typing a distance is enough.
    let (lost, new) = changed(&mut b, Am::FramePosition, |b| {
        b.app.focus_form(1);
        b.app.layout_dialog_key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
        b.app.layout_dialog_key(Key::Char('2'), Mods::default(), Some("2"));
        assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().selected(9), 0);
    });
    assert!(lost.contains("wp:align") && new.contains("posOffset") && new.contains("720000"), "{lost} {new}");
}

#[test]
fn paragraph_lines_and_leaders_that_are_not_all_the_same() {
    use crate::ui::dialog::paragraph as pa;
    let mut b = opened(PARAGRAPH);
    let act = |b: &mut Bench, a: Act| {
        b.app.dialog_action(a);
        b.paint();
    };
    let was = xml(&mut b);
    b.app.open_para_form(3);
    b.paint();
    act(&mut b, Act::Color(pa::COLOR, Some(0x00AA00)));
    accept(&mut b);
    let now = xml(&mut b);
    let new = only(&now, &was).concat();
    assert!(new.contains("sz=\"18") && new.contains("sz=\"6") && new.contains("w:val=\"triple") && new.contains("w:val=\"wave"), "{new}");
    // The first stop is given another alignment: its high dots stay.
    b.app.open_para_form(2);
    b.paint();
    act(&mut b, Act::Choose(pa::KIND, 2));
    act(&mut b, Act::Button(pa::ADD));
    accept(&mut b);
    let new = only(&xml(&mut b), &now).concat();
    assert!(new.contains("middleDot") && new.contains("w:val=\"right") && new.contains("1440"), "{new}");
}

#[test]
fn a_gradient_behind_a_paragraph() {
    use crate::ui::dialog::paragraph as pa;
    let mut b = opened("<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p/>");
    let was = xml(&mut b);
    let open = |b: &mut Bench, v: &[Act]| {
        b.app.open_para_form(3);
        b.paint();
        for a in v {
            b.app.dialog_action(*a);
            b.paint();
        }
    };
    open(&mut b, &[Act::Color(pa::FILL, Some(0xFF0000)), Act::Choose(pa::SHADE, 2), Act::Color(pa::SECOND, Some(0x0000FF))]);
    accept(&mut b);
    let now = xml(&mut b);
    let new = only(&now, &was).concat();
    assert!(new.contains("fill=\"800080") && new.contains("ro:gradient=\"linear 0 0:FF0000 1:0000FF"), "{new}");
    // Nothing is touched: nothing changes.
    open(&mut b, &[]);
    accept(&mut b);
    assert_eq!(xml(&mut b), now);
    // Another shape keeps the colours; and one colour alone is its first one.
    open(&mut b, &[Act::Choose(pa::SHADE, 4)]);
    accept(&mut b);
    assert!(only(&xml(&mut b), &now).concat().contains("round 0.5,0.5 0:FF0000 1:0000FF"));
    open(&mut b, &[Act::Choose(pa::SHADE, 0)]);
    accept(&mut b);
    let new = only(&xml(&mut b), &was).concat();
    assert!(new.contains("fill=\"FF0000") && !new.contains("gradient"), "{new}");
    for _ in 0..3 {
        b.app.make(Action::Undo);
    }
    let left = only(&xml(&mut b), &was);
    assert!(left.iter().all(|t| t.trim_start().starts_with("<w:document ")), "{left:?}");
}

#[test]
fn table_borders_start_from_those_of_the_cell() {
    let mut b = opened(TABLE);
    b.app.writer_layout_cmd(Am::TableBorders);
    b.paint();
    let d = b.app.writer_layout.dialog.as_ref().unwrap();
    assert!(matches!(d.fields[3].1, Value::Color(Some(0xFF0000))));
    assert!(matches!(&d.fields[1].1, Value::Choose(1, _)));
}

#[test]
fn the_size_in_percent_and_its_turn() {
    let mut b = with_object();
    let (_, new) = changed(&mut b, Am::Size, |b| {
        let d = b.app.writer_layout.dialog.as_ref().unwrap();
        // A shape has no size of its own to compare with.
        assert_eq!((d.fields.len(), d.text(3)), (4, "0".into()));
        set(b, 3, "30");
    });
    assert!(new.contains("rot=\"1800000") && !new.contains("<wp:extent "), "{new}");
    let (_, new) = changed(&mut b, Am::Size, |b| assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().text(3), "30"));
    assert_eq!(new, "");
}

#[test]
fn the_page_of_all_the_sections_or_from_here() {
    let section = |w: u32, h: u32, top: u32| format!("<w:sectPr><w:pgSz w:w=\"{w}\" w:h=\"{h}\"/><w:pgMar w:top=\"{top}\" w:right=\"1000\" w:bottom=\"1000\" w:left=\"1000\" w:header=\"700\" w:footer=\"700\" w:gutter=\"0\"/></w:sectPr>");
    let one = |t: &str, s: String| format!("<w:p><w:pPr>{s}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let body = format!("{}{}<w:p><w:r><w:t>last</w:t></w:r></w:p>", one("first", section(11906, 16838, 1100)), one("lying", section(16838, 11906, 1200)));
    let mut b = opened(&body);
    // Only the margin that is changed, in all.
    let (_, new) = changed(&mut b, Am::PageFormat, |b| {
        set(b, 6, "3");
        pick(b, 15, 1);
    });
    assert_eq!(new.matches("w:left=\"1701 ").count(), 2, "{new}");
    assert!(new.contains("w:top=\"1100 ") && new.contains("w:top=\"1200 ") && !new.contains("pgSz"), "{new}");
    // From the cursor on: a section starts there.
    let sections = |b: &mut Bench| vw(b).with_editor(|e| e.doc.sections.iter().map(|s| (s.width.round(), s.height.round())).collect::<Vec<_>>()).unwrap();
    let was = sections(&mut b);
    b.app.key(Key::Right, Mods::default(), None);
    b.app.key(Key::Right, Mods::default(), None);
    changed(&mut b, Am::PageFormat, |b| {
        pick(b, 0, 2);
        pick(b, 15, 2);
    });
    let now = sections(&mut b);
    assert_eq!((now.len(), now[0], now[1], &now[2..]), (4, was[0], (420., 595.), &was[1..]));
    b.app.make(Action::Undo);
    assert_eq!(sections(&mut b), was);
    // As this one, all of them.
    changed(&mut b, Am::PageFormat, |b| pick(b, 15, 1));
    assert!(sections(&mut b).iter().all(|s| *s == was[0]));
}

#[test]
fn a_contents_with_other_styles() {
    let body = "<w:p><w:pPr><w:pStyle w:val=\"Annex\"/></w:pPr><w:r><w:t>uno</w:t></w:r></w:p><w:p><w:r><w:t>dos</w:t></w:r></w:p>";
    let mut b = opened(body);
    let names = vw(&mut b).with_editor_mut(|e| e.styles_to_list()).unwrap();
    let k = names.iter().position(|n| n.0.eq_ignore_ascii_case("annex 1")).unwrap_or_else(|| panic!("{names:?}"));
    let (_, new) = changed(&mut b, Am::Contents, |b| {
        pick(b, 6, k as u16 + 1);
        let t = b.app.writer_layout.dialog.as_ref().unwrap().text(5);
        assert_eq!(t, format!("{}: 1", names[k].1));
        set(b, 5, &t.replace(": 1", ": 2"));
    });
    assert!(new.contains(&format!("{},2", names[k].0)) || xml(&mut b).contains(&format!("{},2", names[k].0)), "{new}");
    b.app.writer_layout_cmd(Am::Contents);
    set(&mut b, 5, "nada: 1");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
}

/// What is out of what can be typed does not keep the rest from being changed.
#[test]
fn a_value_out_of_its_range_stays() {
    const WILD: &str = "<w:sectPr><w:footnotePr><w:numStart w:val=\"0\"/></w:footnotePr><w:pgSz w:w=\"11907\" w:h=\"16839\"/><w:pgMar w:top=\"1000\" w:right=\"1000\" w:bottom=\"1000\" w:left=\"1000\" w:header=\"709\" w:footer=\"40000\" w:gutter=\"0\"/><w:pgBorders w:offsetFrom=\"page\"><w:top w:val=\"apples\" w:sz=\"160\" w:space=\"24\" w:color=\"FF0000\"/></w:pgBorders></w:sectPr>";
    let picture = DRAWING.replace("<a:ln w=\"", "<a:ln w=\"9");
    let mut b = opened(&format!("<w:p><w:pPr><w:spacing w:line=\"4800\" w:lineRule=\"auto\"/>{WILD}</w:pPr><w:r><w:rPr><w:spacing w:val=\"6000\"/></w:rPr><w:t>uno</w:t></w:r></w:p><w:p><w:r>{picture}</w:r></w:p>"));
    let (gone, new) = changed(&mut b, Am::PageBorders, |b| drop(b.app.writer_layout_cmd(Am::Color(2, Some(0x00FF00)))));
    assert!(new.contains("00FF00") && new.contains("w:sz=\"160"), "{gone} / {new}");
    let (_, new) = changed(&mut b, Am::PageFormat, |b| set(b, 11, "4"));
    assert!(new.contains("w:start=\"4") && !new.contains("pgMar"), "{new}");
    let was = xml(&mut b);
    b.app.open_para_form(0);
    b.app.dialog.as_mut().unwrap().set(2, "1");
    accept(&mut b);
    let new = only(&xml(&mut b), &was).join(" ");
    assert!(!new.contains("w:line="), "{new}");
}

/// A hanging indent goes in from where the paragraph starts, as in Word; what a file says is not changed.
#[test]
fn a_hanging_indent_stays_in_the_margins() {
    let mut b = opened("<w:p><w:r><w:t>uno</w:t></w:r></w:p>");
    let hang = |b: &mut Bench| {
        b.app.open_para_form(0);
        b.app.dialog_action(Act::Choose(22, 2));
        accept(b);
        xml(b)
    };
    let x = hang(&mut b);
    assert!(x.contains("w:left=\"567\" w:hanging=\"567\"") || x.contains("w:hanging=\"567\" w:left=\"567\""), "{x}");
    // Again with nothing changed, and with one that comes out of the margin.
    assert_eq!(hang(&mut b), x);
    for ind in ["<w:ind w:hanging=\"567\"/>", "<w:ind w:left=\"720\" w:hanging=\"360\"/>"] {
        let mut b = opened(&format!("<w:p><w:pPr>{ind}</w:pPr><w:r><w:t>uno</w:t></w:r></w:p>"));
        let was = xml(&mut b);
        assert_eq!(hang(&mut b), was);
    }
    // What there was before it counts from the first line.
    let mut b = opened("<w:p><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>");
    assert_eq!(b.app.measure_text(crate::ui::ribbon::parts::Side::Left), crate::ui::ribbon::parts::Side::Left.shown(18.));
    b.app.open_para_form(0);
    b.app.dialog_action(Act::Choose(22, 0));
    accept(&mut b);
    assert!(xml(&mut b).contains("w:left=\"360\"") && !xml(&mut b).contains("w:hanging=\"3"), "{}", xml(&mut b));
}

/// The button of the rows of the titles puts them and takes them away.
#[test]
fn the_rows_of_the_titles_from_the_ribbon() {
    use crate::ui::ribbon::parts::{part, Part};
    let mut b = opened(&TABLE.replace("<w:tblHeader/>", ""));
    let p = vw(&mut b).pages[0].texts.iter().find(|t| &*t.shape.text == "a").unwrap().source.p;
    vw(&mut b).cursor_at(document::edit::TextPos { p, i: 0 });
    for on in [true, false] {
        b.app.make(part(Part::HeaderRows));
        assert_eq!(xml(&mut b).contains("tblHeader"), on);
    }
    // Marked alone, one further down would not repeat: it is said, and nothing changes.
    let text = |b: &mut Bench, t: &str| vw(b).pages[0].texts.iter().find(|x| &*x.shape.text == t).unwrap().source.p;
    let table = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>uno</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>dos</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>";
    let mut b = opened(table);
    for (at, many) in [("dos", 0), ("uno", 1), ("dos", 2)] {
        let p = text(&mut b, at);
        vw(&mut b).cursor_at(document::edit::TextPos { p, i: 0 });
        b.app.make(part(Part::HeaderRows));
        assert_eq!(xml(&mut b).matches("<w:tblHeader").count(), many, "{at}");
        assert_eq!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("primera fila")), many == 0, "{at}");
    }
}

/// Three paragraphs that are not alike, all of them chosen; the dialog shows the first or the last.
fn unalike(last: usize) -> Bench {
    let looks = [
        r#"<w:pBdr><w:top w:val="double" w:sz="12" w:space="3" w:color="FF0000"/></w:pBdr><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="5000"/></w:tabs><w:ind w:left="1134" w:hanging="567"/>"#,
        r#"<w:pBdr><w:left w:val="dashed" w:sz="6" w:space="7" w:color="0000FF"/></w:pBdr><w:tabs><w:tab w:val="center" w:pos="3000"/></w:tabs>"#,
        r#"<w:pBdr><w:bottom w:val="single" w:sz="24" w:space="1" w:color="00AA00"/></w:pBdr><w:ind w:left="283"/>"#,
    ];
    let body: String = (0..3).map(|k| format!("<w:p><w:pPr>{}</w:pPr><w:r><w:t>text</w:t></w:r></w:p>", looks[(k + last + 1) % 3])).collect();
    let mut b = opened(&body);
    b.key(Key::Char('a'), true);
    b.paint();
    b
}
/// What is changed of several paragraphs is that, and the rest of each one stays.
#[test]
fn several_paragraphs_that_are_not_alike() {
    use crate::ui::dialog::paragraph as pa;
    use crate::ui::ribbon::parts::{part, Part};
    let change = |last: usize, page: usize, f: &dyn Fn(&mut Bench)| {
        let mut b = unalike(last);
        let was = xml(&mut b);
        b.app.open_para_form(page);
        b.paint();
        f(&mut b);
        accept(&mut b);
        let now = xml(&mut b);
        b.app.make(Action::Undo);
        assert_eq!(xml(&mut b), was);
        (only(&was, &now).concat(), only(&now, &was).concat(), now)
    };
    for last in 0..3 {
        // A line on the right side goes to all of them, over none of theirs.
        let (lost, _, now) = change(last, 3, &|b| act(b, Act::Toggle(pa::SIDE + 1)));
        assert!(!lost.contains("w:val") && now.matches("<w:right ").count() == 3 && !now.contains("nil"), "{last}: {lost} {now}");
        // Another tab stop.
        let (lost, new, _) = change(last, 2, &|b| {
            write(b, pa::STOP, "10");
            act(b, Act::Button(pa::ADD));
        });
        assert!(lost.is_empty() && new.matches("w:pos=\"5669").count() == 3, "{last}: {lost} {new}");
        // Where they start, the one that hangs too: its other lines go in with it.
        let (_, _, now) = change(last, 0, &|b| write(b, pa::LEFT, "1,5"));
        let left = |v: &str| now.matches(&format!("w:left=\"{v}\"")).count();
        assert_eq!((left("850"), left("1417"), now.matches("w:hanging=\"567").count()), (2, 1, 1), "{last}: {now}");
    }
    // The one that is shown loses its line and its stop, and the others keep theirs.
    let (lost, _, _) = change(0, 3, &|b| {
        let of = |b: &Bench| (0..4).find(|k| b.app.dialog.as_ref().is_some_and(|d| d.told.iter().any(|t| t.id == pa::SIDE + k && format!("{:?}", t.now).contains("true"))));
        let k = of(b).unwrap();
        act(b, Act::Toggle(pa::SIDE + k));
    });
    assert_eq!(lost.matches("w:space").count(), 1, "{lost}");
    // The button of a side, too.
    let mut b = unalike(1);
    let was = xml(&mut b);
    b.app.make(part(Part::Border(3)));
    let now = xml(&mut b);
    let lost = only(&was, &now).concat();
    assert!(lost.matches("w:space").count() <= 1, "{lost}");
}

/// The shadow is that of a box: with no line it brings one, and it goes away with the last.
#[test]
fn a_shadow_has_a_box() {
    use crate::ui::dialog::paragraph as pa;
    let mut b = opened("<w:p><w:r><w:t>a</w:t></w:r></w:p>");
    let mut form = |acts: &[Act]| {
        b.app.open_para_form(3);
        b.paint();
        for a in acts {
            act(&mut b, *a);
        }
        accept(&mut b);
        xml(&mut b)
    };
    let x = form(&[Act::Toggle(pa::BOX_SHADOW)]);
    assert_eq!((x.matches("w:shadow=\"1\"").count(), x.matches("w:val=\"single\"").count()), (4, 4), "{x}");
    let x = form(&[Act::Toggle(pa::SIDE), Act::Toggle(pa::SIDE + 1), Act::Toggle(pa::SIDE + 2)]);
    assert_eq!(x.matches("w:shadow=\"1\"").count(), 1, "{x}");
    let x = form(&[Act::Toggle(pa::SIDE + 3), Act::Toggle(pa::SIDE)]);
    assert!(x.contains("<w:top ") && !x.contains("w:shadow=\"1\""), "{x}");
}

const CELLS: &str = r#"<w:tbl><w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:trPr><w:trHeight w:val="600" w:hRule="atLeast"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcMar><w:left w:w="300" w:type="dxa"/></w:tcMar></w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p/></w:tc></w:tr><w:tr><w:trPr><w:trHeight w:val="900" w:hRule="exact"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:tcMar><w:top w:w="100" w:type="dxa"/><w:start w:w="60" w:type="dxa"/></w:tcMar></w:tcPr><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>"#;

/// The cells chosen have other margins and their rows other heights: only what is typed goes to them.
#[test]
fn several_cells_that_are_not_alike() {
    let chosen = || {
        let mut b = opened(CELLS);
        b.app.key(Key::Home, Mods { ctrl: true, shift: false, alt: false }, None);
        b.app.key(Key::Down, Mods { ctrl: false, shift: true, alt: false }, None);
        b.paint();
        b
    };
    for am in [Am::CellMargins, Am::TableSize] {
        let mut b = chosen();
        assert_eq!(changed(&mut b, am, |_| {}), Default::default(), "{am:?}");
    }
    let (lost, new) = changed(&mut chosen(), Am::CellMargins, |b| set(b, 1, "0,5"));
    assert!(lost.is_empty() && new.matches("w:bottom").count() == 4 && !new.contains("w:left") && !new.contains("w:top"), "{lost} {new}");
    // One side of all the table: the others of each cell stay.
    let (lost, new) = changed(&mut opened(CELLS), Am::CellMargins, |b| set(b, 1, "0,5"));
    assert!(lost.is_empty() && new.contains("w:tblCellMar") && new.matches("w:bottom").count() == 1, "{lost} {new}");
    let (_, new) = changed(&mut opened(CELLS), Am::CellMargins, |b| set(b, 2, "0,5"));
    assert!(new.matches("w:left").count() == 1, "{new}");
    // The width of the column leaves the height of the rows.
    let (lost, _) = changed(&mut chosen(), Am::TableSize, |b| set(b, 0, "3"));
    assert!(lost.contains("w:gridCol") && !lost.contains("w:trHeight"), "{lost}");
}

/// Letters that do not say their colour are faded in the one of their style.
#[test]
fn letters_are_faded_in_the_colour_they_have() {
    use crate::ui::dialog::letters::SEEN_THROUGH;
    let mut b = opened(r#"<w:p><w:r><w:rPr><w:color w:val="FF0000"/></w:rPr><w:t>red</w:t></w:r></w:p><w:p><w:r><w:t>plain</w:t></w:r></w:p>"#);
    b.key(Key::Char('a'), true);
    b.app.make(Action::Dialog(Act::Open(Open::Letters)));
    b.paint();
    write(&mut b, SEEN_THROUGH, "40");
    accept(&mut b);
    let x = xml(&mut b);
    let plain = x[..x.find(">plain<").unwrap()].rsplit("<w:r>").next().unwrap();
    assert!(x.contains("w14:val=\"FF0000\"") && plain.contains("w14:val=\"tx1\"") && !plain.contains("FF0000"), "{x}");
}

/// Putting the same thing again is nothing to undo.
#[test]
fn the_same_again_is_not_a_step() {
    let mut b = opened("<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p>");
    let line = |b: &mut Bench| {
        b.app.writer_layout_cmd(Am::LineNumbering);
        b.paint();
        accept(b);
        xml(b)
    };
    let was = xml(&mut b);
    let one = line(&mut b);
    assert!(one != was && line(&mut b) == one);
    b.app.make(Action::Undo);
    assert_eq!(xml(&mut b), was);
}
