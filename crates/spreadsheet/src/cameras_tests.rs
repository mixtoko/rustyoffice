use super::*;
use crate::edit::Axis2;

const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// Says which cells it is of, in place of drawing them.
fn paint(l: &Workbook) -> Painting<'_> {
    Box::new(|i, r, _| {
        let h = &l.sheets[i];
        let said: Vec<String> = h.in_range(r).map(|(_, c)| l.text(h, c).formatted.text.to_string()).collect();
        Some([EMPTY, format!("{}!{} {}", h.name, r.a1(), said.join(",")).as_bytes()].concat())
    })
}
fn told(b: &[u8]) -> String {
    String::from_utf8_lossy(&b[EMPTY.len().min(b.len())..]).into_owned()
}
fn open(b: Vec<u8>) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
/// `Uno` has the numbers of A1:C6, and `Dos` is empty.
fn book() -> (Workbook, Editor) {
    paint_with(paint);
    let mut q = crate::blank::template("Uno");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "Dos").unwrap();
    e.write(&mut l, 0, (0..6).flat_map(|f| (0..3).map(move |c| (f, c, (f * 10 + c).to_string()))).collect()).unwrap();
    (l, e)
}
/// What each camera says, and its picture in the file.
fn cameras(l: &Workbook) -> Vec<(usize, String, String)> {
    let mut v = vec![];
    for (i, h) in l.sheets.iter().enumerate() {
        for o in &h.objects {
            super::each(&o.content, &mut |p| if let Some(c) = &p.camera {
                v.push((i, c.source.clone(), told(&p.data)));
            });
        }
    }
    v
}
fn sources(l: &Workbook) -> Vec<String> {
    cameras(l).into_iter().map(|c| c.1).collect()
}
/// It is the same after saving and opening it.
fn saved(l: &Workbook, e: &mut Editor) -> (Workbook, Editor) {
    let (m, f) = open(e.bytes(l).unwrap());
    assert_eq!(sources(&m), sources(l));
    for (a, b) in l.sheets.iter().zip(&m.sheets) {
        let at = |h: &Sheet| h.objects.iter().map(|o| (bbox(h, &o.anchor).map(|v| v.round()), o.n)).collect::<Vec<_>>();
        assert_eq!(at(a), at(b));
    }
    (m, f)
}
/// A book with the three forms there are: that of Excel 2010 (twice), that of 2007 (only the VML) and the plain one.
fn of_excel() -> Vec<u8> {
    let (l, mut e) = book();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/worksheets/sheet2.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    q.set(part, s.replace("</worksheet>", &format!("<drawing xmlns:r=\"{REL}\" r:id=\"d\"/><legacyDrawing xmlns:r=\"{REL}\" r:id=\"v\"/></worksheet>")).into_bytes());
    let rels = |v: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{v}</Relationships>").into_bytes();
    q.set("xl/worksheets/_rels/sheet2.xml.rels", rels(&format!("<Relationship Id=\"v\" Type=\"{REL}/vmlDrawing\" Target=\"../drawings/v.vml\"/><Relationship Id=\"d\" Type=\"{REL}/drawing\" Target=\"../drawings/drawing1.xml\"/>")));
    let anchor = |row: u32, what: &str| format!("<xdr:twoCellAnchor editAs=\"oneCell\"><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{row}\" name=\"Picture {row}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/><a:extLst><a:ext uri=\"{EXTENSION}\"><a14:cameraTool {what}/></a:ext></a:extLst></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip xmlns:r=\"{REL}\" r:embed=\"p\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr bwMode=\"auto\"><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:twoCellAnchor>", row + 5);
    q.set("xl/drawings/drawing1.xml", format!("<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"><mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:a14=\"{A14}\" Requires=\"a14\">{}</mc:Choice><mc:Fallback/></mc:AlternateContent>{}</xdr:wsDr>", anchor(1, "cellRange=\"Uno!$A$1:$B$2\" spid=\"_x0000_s2049\""), anchor(10, &format!("xmlns:a14=\"{A14}\" cellRange=\"Uno!$B$3:$C$4\""))).into_bytes());
    q.set("xl/drawings/_rels/drawing1.xml.rels", rels(&format!("<Relationship Id=\"p\" Type=\"{REL}/image\" Target=\"../media/image1.png\"/>")));
    q.set("xl/media/image1.png", [EMPTY, b"old"].concat());
    let shape = |id: u32, row: u32, says: &str| format!("<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t75\"><v:imagedata o:relid=\"i\" o:title=\"\"/><x:ClientData ObjectType=\"Pict\"><x:SizeWithCells/><x:Anchor>1, 0, {row}, 0, 4, 0, {}, 0</x:Anchor>{says}</x:ClientData></v:shape>", row + 5);
    let shapes = [shape(2049, 1, "<x:FmlaPict>Uno!$A$1:$B$2</x:FmlaPict><x:Camera/>"), shape(2050, 20, "<x:FmlaPict>Uno!$A$5:$C$6</x:FmlaPict><x:Camera/>"), shape(2051, 30, "<x:CF>Pict</x:CF>")].concat();
    q.set("xl/drawings/v.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{shapes}</xml>").into_bytes());
    q.set("xl/drawings/_rels/v.vml.rels", rels(&format!("<Relationship Id=\"i\" Type=\"{REL}/image\" Target=\"../media/image1.png\"/>")));
    q.write().unwrap()
}

#[test]
fn as_excel_writes_them() {
    let b = of_excel();
    let (mut l, mut e) = open(b.clone());
    let all = ["Uno!$A$1:$B$2", "Uno!$B$3:$C$4", "Uno!$A$5:$C$6"];
    assert_eq!(cameras(&l), all.map(|s| (1, s.to_string(), "old".to_string())));
    assert!(l.sheets[1].old_cameras && l.sheets[1].warnings.is_empty(), "{:?}", l.sheets[1].warnings);
    assert_eq!(l.seen_by(1, &Camera { source: all[1].into() }), Some((0, Range { f0: 2, c0: 1, f1: 3, c1: 2 })));
    // Without a change, neither its drawings nor its pictures are others.
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let mut was = Package::from_bytes(b).unwrap();
    for p in ["xl/drawings/drawing1.xml", "xl/drawings/v.vml"] {
        assert_eq!(q.part(p).unwrap(), was.part(p).unwrap());
    }
    // The last one is moved: then each is said once, and all are where they were.
    let places = |l: &Workbook| l.sheets[1].objects.iter().map(|o| bbox(&l.sheets[1], &o.anchor)).collect::<Vec<_>>();
    let was = places(&l);
    e.move_object(&mut l, 1, 2, [10., 500., 100., 50.]).unwrap();
    assert_eq!((places(&l)[0], places(&l)[1], places(&l)[2]), (was[0], was[1], [10., 500., 100., 50.]));
    let (m, _) = saved(&l, &mut e);
    assert!(!m.sheets[1].old_cameras);
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let vml = String::from_utf8(q.part("xl/drawings/v.vml").unwrap()).unwrap();
    assert!(!vml.contains("s2049") && !vml.contains("s2050") && vml.contains("s2051"));
    let d = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    assert!(!d.contains("AlternateContent") && !d.contains("spid") && d.matches("cameraTool").count() == 3, "{d}");
    // And undone, they are as they came.
    e.undo(&mut l, false).unwrap();
    assert_eq!(places(&l), was);
    saved(&l, &mut e);
    e.remove_object(&mut l, 1, 0).unwrap();
    assert_eq!(sources(&saved(&l, &mut e).0), all[1..]);
}

#[test]
fn they_follow_their_cells() {
    let (mut l, mut e) = open(of_excel());
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    assert_eq!(sources(&l), ["Uno!$A$3:$B$4", "Uno!$B$5:$C$6", "Uno!$A$7:$C$8"]);
    e.insert(&mut l, 0, Axis2::Columns, 1, 1).unwrap();
    assert_eq!(sources(&l), ["Uno!$A$3:$C$4", "Uno!$C$5:$D$6", "Uno!$A$7:$D$8"]);
    e.rename(&mut l, 0, "Con espacio").unwrap();
    assert_eq!(sources(&l)[0], "'Con espacio'!$A$3:$C$4");
    let (m, _) = saved(&l, &mut e);
    assert_eq!(cameras(&m)[0].2, "Con espacio!A3:C4 0,1,10,11");
    // The rows of the first one go: it keeps what was seen.
    e.insert(&mut l, 0, Axis2::Rows, 1, -3).unwrap();
    let gone = ("'Con espacio'!#REF!".to_string(), "Con espacio!A3:C4 0,1,10,11".to_string());
    let first = |l: &Workbook| cameras(l).into_iter().next().map(|c| (c.1, c.2)).unwrap();
    assert_eq!(first(&l), gone);
    assert_eq!(first(&saved(&l, &mut e).0), gone);
    assert_eq!(sources(&l)[1], "'Con espacio'!$C$2:$D$3");
    e.undo(&mut l, false).unwrap();
    assert_eq!(sources(&l)[0], "'Con espacio'!$A$3:$C$4");
    // And the whole sheet.
    e.remove_sheet(&mut l, 0).unwrap();
    assert!(cameras(&l).iter().all(|c| c.1.contains("#REF!") && c.2.starts_with("Con espacio!")), "{:?}", cameras(&l));
    saved(&l, &mut e);
    e.undo(&mut l, false).unwrap();
    assert_eq!(sources(&saved(&l, &mut e).0)[0], "'Con espacio'!$A$3:$C$4");
}

#[test]
fn made_here() {
    let (mut l, mut e) = book();
    assert!(e.insert_camera(&mut l, 0, (0, 5), "nothing").is_err() && e.insert_camera(&mut l, 0, (0, 5), "A1:ZZ9000").is_err());
    let k = e.insert_camera(&mut l, 0, (0, 5), "=a1:b2").unwrap();
    assert_eq!(cameras(&l), [(0, "$A$1:$B$2".to_string(), "Uno!A1:B2 0,1,10,11".to_string())]);
    assert_eq!(bbox(&l.sheets[0], &l.sheets[0].objects[k].anchor), [320., 0., 128., 40.]);
    // The picture of the file is of the cells as they are when saving, and there is only one.
    e.write(&mut l, 0, vec![(0, 0, "99".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    assert_eq!(cameras(&open(b.clone()).0)[0].2, "Uno!A1:B2 99,1,10,11");
    assert_eq!(Package::from_bytes(b).unwrap().names().filter(|n| n.contains("media")).count(), 1);
    // In the other sheet, of this one.
    e.insert_camera(&mut l, 1, (0, 0), "Uno!A:A").unwrap();
    assert_eq!((sources(&l)[1].as_str(), cameras(&l)[1].2.as_str()), ("'Uno'!$A$1:$A$1048576", "Uno!A1:A6 99,10,20,30,40,50"));
    // Twice as big, it goes on so with other cells.
    e.move_object(&mut l, 0, k, [320., 0., 256., 80.]).unwrap();
    e.set_camera(&mut l, 0, k, "Uno!C1:C3").unwrap();
    assert_eq!((sources(&l)[0].as_str(), bbox(&l.sheets[0], &l.sheets[0].objects[k].anchor)), ("$C$1:$C$3", [320., 0., 128., 120.]));
    saved(&l, &mut e);
    for _ in 0..5 {
        e.undo(&mut l, false).unwrap();
    }
    assert!(!l.has_cameras());
}

/// A name with a formula: the picture that is looked up.
#[test]
fn a_name_may_say_which_cells() {
    let (mut l, mut e) = book();
    e.write(&mut l, 0, vec![(0, 5, "2".into())]).unwrap();
    e.define_name(&mut l, None, "shown", None, "=OFFSET(Uno!$A$1;Uno!$F$1;0;2;2)").unwrap();
    e.insert_camera(&mut l, 1, (0, 0), "shown").unwrap();
    assert_eq!(cameras(&l)[0].1, "shown");
    assert_eq!(cameras(&l)[0].2, "Uno!A3:B4 20,21,30,31");
    e.write(&mut l, 0, vec![(0, 5, "4".into())]).unwrap();
    assert_eq!(cameras(&saved(&l, &mut e).0)[0].2, "Uno!A5:B6 40,41,50,51");
}

/// A name with another name: the pictures of its cells go on, also those of a group, and after saving.
#[test]
fn a_name_that_changes() {
    let (mut l, mut e) = book();
    e.define_name(&mut l, None, "shown", None, "=Uno!$A$1:$B$2").unwrap();
    e.define_name(&mut l, None, "shown", Some(1), "=Uno!$C$3").unwrap();
    for (i, source) in [(0, "Shown"), (0, "OFFSET(shown;1;0)"), (0, "$A$1"), (1, "shown")] {
        e.insert_camera(&mut l, i, (8, 0), &source.replace(';', ",")).unwrap();
    }
    let all = |l: &Workbook| cameras(l).into_iter().map(|c| c.1).collect::<Vec<_>>();
    let was = all(&l);
    // Only its cells change: nothing else.
    e.define_name(&mut l, Some(("shown", None)), "shown", None, "=Uno!$A$2:$B$3").unwrap();
    assert_eq!(all(&l), was);
    e.define_name(&mut l, Some(("shown", None)), "Visto", None, "=Uno!$A$2:$B$3").unwrap();
    // The one of the sheet Dos is of that sheet, with the name it had.
    assert_eq!(all(&l), ["Visto", "OFFSET(Visto,1,0)", "$A$1", "shown"]);
    let (m, _) = saved(&l, &mut e);
    assert_eq!(cameras(&m).iter().map(|c| c.2.clone()).collect::<Vec<_>>()[0], "Uno!A2:B3 10,11,20,21");
    e.define_name(&mut l, Some(("shown", Some(1))), "otro", Some(1), "=Uno!$C$3").unwrap();
    assert_eq!(all(&l)[3], "otro");
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!(all(&l), was);
    assert_eq!(all(&saved(&l, &mut e).0), was);
    e.undo(&mut l, true);
    assert_eq!(all(&l)[0], "Visto");
}
#[test]
fn copied() {
    use crate::objects_many::Item;
    let (mut l, mut e) = book();
    e.insert_camera(&mut l, 0, (0, 5), "A1:B2").unwrap();
    let v = e.copy_items(&l, 0, &[Item::Object(0)]);
    e.paste_items(&mut l, 1, (0., 0.), &v, true, "x").unwrap();
    e.paste_items(&mut l, 0, (0., 200.), &v, true, "x").unwrap();
    // For another workbook it is a picture.
    e.paste_items(&mut l, 0, (0., 300.), &v, false, "x").unwrap();
    assert_eq!(cameras(&l).iter().map(|c| (c.0, c.1.as_str())).collect::<Vec<_>>(), [(0, "$A$1:$B$2"), (0, "$A$1:$B$2"), (1, "'Uno'!$A$1:$B$2")]);
    assert_eq!(l.sheets[0].objects.len(), 3);
    saved(&l, &mut e);
    e.copy_sheet(&mut l, 0).unwrap();
    assert_eq!(sources(&l)[2], "$A$1:$B$2");
    saved(&l, &mut e);
}

#[test]
fn the_look_of_some_cells() {
    let (mut l, mut e) = book();
    let r = Range { f0: 1, c0: 1, f1: 2, c1: 2 };
    let was = l.look_of_cells(0, r, &mut 1000);
    assert!(was.is_some() && was == l.look_of_cells(0, r, &mut 1000));
    e.write(&mut l, 0, vec![(5, 0, "far".into())]).unwrap();
    assert_eq!(l.look_of_cells(0, r, &mut 1000), was);
    e.write(&mut l, 0, vec![(1, 1, "near".into())]).unwrap();
    assert_ne!(l.look_of_cells(0, r, &mut 1000), was);
    e.undo(&mut l, false).unwrap();
    assert_eq!(l.look_of_cells(0, r, &mut 1000), was);
    e.height(&mut l, 0, 1, 1, 40.).unwrap();
    assert_ne!(l.look_of_cells(0, r, &mut 1000), was);
    // With something over them it cannot be told.
    e.insert_camera(&mut l, 0, (1, 1), "Dos!A1").unwrap();
    assert_eq!(l.look_of_cells(0, r, &mut 1000), None);
}

#[test]
fn what_is_not_right_does_no_harm() {
    let b = of_excel();
    for (from, to) in [("Uno!$A$1:$B$2", ""), ("Uno!$A$1:$B$2", "((("), ("Uno!$A$1:$B$2", "$A$1:$XFD$1048576"), ("r:embed=\"p\"", "r:embed=\"none\""), ("xdr:from>", "xdr:other>"), ("Requires=\"a14\"", "")] {
        let mut q = Package::from_bytes(b.clone()).unwrap();
        for p in ["xl/drawings/drawing1.xml", "xl/drawings/v.vml"] {
            let s = String::from_utf8(q.part(p).unwrap()).unwrap().replace(from, to);
            q.set(p, s.into_bytes());
        }
        let (mut l, mut e) = open(q.write().unwrap());
        e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "1".into())]).unwrap();
        open(e.bytes(&l).unwrap());
    }
}

/// OpenDocument has none: they go as the pictures they have.
#[test]
fn for_formats_without_them() {
    let (b, said) = crate::for_ods_and(&of_excel()).unwrap();
    assert_eq!(said, [STILL]);
    let (l, _) = open(b.unwrap());
    let pictures = l.sheets[1].objects.iter().filter(|o| matches!(&o.content, Content::Image(p) if p.camera.is_none() && told(&p.data) == "old")).count();
    assert_eq!((pictures, l.has_cameras()), (3, false));
}

/// `n` cameras in `Dos`, one over the other, of cells with a rule in `Uno`: they are painted in each save.
fn many(n: u32) -> (Workbook, Editor) {
    let (mut l, mut e) = book();
    e.insert_camera(&mut l, 1, (0, 0), "Uno!A1:B2").unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/worksheets/sheet1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    q.set(part, s.replace("</sheetData>", "</sheetData><conditionalFormatting sqref=\"A1:C6\"><cfRule type=\"expression\" priority=\"1\"><formula>A1&gt;500</formula></cfRule></conditionalFormatting>").into_bytes());
    let part = "xl/drawings/drawing1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    let (a, z) = (s.find("<xdr:oneCellAnchor").or(s.find("<xdr:twoCellAnchor")).unwrap(), s.rfind("Anchor>").unwrap() + 7);
    let one = |k: u32| s[a..z].replace("$A$1:$B$2", &format!("$A$1:$B${}", k + 2));
    q.set(part, format!("{}{}{}", &s[..a], (0..n).map(one).collect::<String>(), &s[z..]).into_bytes());
    let (l, e) = open(q.write().unwrap());
    assert_eq!((l.sheets[1].objects.len(), l.sheets[0].conditional.len()), (n as usize, 1));
    (l, e)
}
/// The same picture is of all of them at first. Each save paints those it can, and says if some are left.
#[test]
fn a_save_does_not_paint_without_end() {
    for (n, done) in [(20, 20), (200, MOST_SAVED / EACH - 1)] {
        let (mut l, mut e) = many(n);
        e.write(&mut l, 0, vec![(0, 0, "99".into())]).unwrap();
        let now = |l: &Workbook| cameras(l).iter().filter(|c| c.2.contains(" 99,")).count();
        let (m, _) = saved(&l, &mut e);
        assert!(now(&m) == n as usize || now(&m).abs_diff(done) < 3, "{} of {n}", now(&m));
        assert_eq!(e.cameras_behind()(), now(&m) < n as usize);
        // The same when their cells go.
        e.insert(&mut l, 0, Axis2::Rows, 0, -300).unwrap();
        assert!(now(&l) == n as usize || now(&l).abs_diff(done) < 3, "{} of {n}", now(&l));
        let m = saved(&l, &mut e).0;
        assert!(cameras(&m).iter().all(|c| c.1.contains("#REF!")) && now(&m) == now(&l));
        assert!(!e.cameras_behind()());
    }
}
/// Another picture goes in the place of the one there was, if it is only of one.
#[test]
fn painted_in_its_place() {
    let (mut l, mut e) = many(3);
    let parts = |e: &mut Editor, l: &Workbook| {
        let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        let mut v: Vec<String> = q.names().filter(|n| n.contains("media")).map(String::from).collect();
        v.sort();
        (v, q.part("xl/drawings/drawing1.xml").unwrap())
    };
    e.write(&mut l, 0, vec![(0, 0, "99".into())]).unwrap();
    let was = parts(&mut e, &l);
    assert_eq!(was.0.len(), 3);
    e.write(&mut l, 0, vec![(0, 0, "88".into())]).unwrap();
    assert!(parts(&mut e, &l) == was);
    assert!(cameras(&saved(&l, &mut e).0).iter().all(|c| c.2.contains(" 88,")));
}
/// Those of thousands of hidden rows are looked at as quickly as the rest.
#[test]
fn hidden_rows_do_not_count() {
    let (mut l, _) = book();
    let r = Range { f0: 0, c0: 0, f1: 999_999, c1: 9 };
    let cost = |l: &Workbook| {
        let mut left = 100_000_000;
        l.pay_for_cells(0, r, &mut left).then_some(100_000_000 - left)
    };
    assert_eq!(cost(&l), None);
    Arc::make_mut(&mut l.sheets[0]).height.set(5, 999_989, 0.);
    assert_eq!(cost(&l), Some(EACH + 15 * 10 / 4 + 18));
    let mut left = 100;
    assert!(!l.pay_for_cells(0, r, &mut left) && left == 0);
}

/// The picture that a camera shows may be in a file outside: it is one all the same, before and after that
/// file is read.
#[test]
fn with_its_picture_outside() {
    let mut q = Package::from_bytes(of_excel()).unwrap();
    let d = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    q.set("xl/drawings/drawing1.xml", d.replace("r:embed=", "r:link=").into_bytes());
    let rels = "xl/drawings/_rels/drawing1.xml.rels";
    let r = String::from_utf8(q.part(rels).unwrap()).unwrap();
    q.set(rels, r.replace("Target=\"../media/image1.png\"", "Target=\"file:///p.png\" TargetMode=\"External\"").into_bytes());
    let (mut l, mut e) = open(q.write().unwrap());
    let all = ["Uno!$A$1:$B$2", "Uno!$B$3:$C$4", "Uno!$A$5:$C$6"];
    assert_eq!(sources(&l), all);
    assert_eq!(e.linked_names(), ["file:///p.png"]);
    let read = std::sync::Arc::new([EMPTY, b"outside"].concat());
    e.show_linked(&mut l, std::sync::Arc::new([("file:///p.png".to_string(), read)].into_iter().collect())).unwrap();
    assert_eq!(cameras(&l).iter().map(|c| (&*c.1, &*c.2)).collect::<Vec<_>>(), [(all[0], "outside"), (all[1], "outside"), (all[2], "old")]);
    saved(&l, &mut e);
}
