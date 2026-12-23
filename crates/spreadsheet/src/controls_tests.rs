use super::*;
use ooxml::Package;

fn shape(id: u32, kind: &str, at: &str, more: &str, text: &str) -> String {
    format!("<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t201\" style='position:absolute'><v:textbox><div><font face=\"Tahoma\">{text}</font></div></v:textbox><x:ClientData ObjectType=\"{kind}\"><x:Anchor>{at}</x:Anchor>{more}</x:ClientData></v:shape>")
}
/// A workbook with those shapes over its first sheet. With `parts`, each has its `ctrlProp`.
fn book(shapes: &str, parts: &[(u32, &str)]) -> Package {
    let mut q = Package::from_bytes(crate::blank::template("Hoja1").write().unwrap()).unwrap();
    const S: &str = "xl/worksheets/sheet1.xml";
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let xml = String::from_utf8(q.part(S).unwrap()).unwrap();
    let list: String = parts.iter().map(|(id, _)| format!("<control shapeId=\"{id}\" r:id=\"c{id}\" name=\"n\"/>")).collect();
    let list = if list.is_empty() { list } else { format!("<controls>{list}</controls>") };
    q.set(S, xml.replace("</worksheet>", &format!("<legacyDrawing xmlns:r=\"{r}\" r:id=\"v\"/>{}</worksheet>", list.replace("r:id", &format!("xmlns:r=\"{r}\" r:id")))).into_bytes());
    let own: String = parts.iter().map(|(id, _)| format!("<Relationship Id=\"c{id}\" Type=\"{r}/ctrlProp\" Target=\"../ctrlProps/c{id}.xml\"/>")).collect();
    q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"v\" Type=\"{r}/vmlDrawing\" Target=\"../drawings/v.vml\"/>{own}</Relationships>").into_bytes());
    q.set("xl/drawings/v.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{shapes}</xml>").into_bytes());
    for (id, a) in parts {
        q.set(&format!("xl/ctrlProps/c{id}.xml"), format!("<formControlPr xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" {a}/>").into_bytes());
    }
    q
}
fn open(b: Vec<u8>) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
const BOX: &str = "1, 0, 2, 0, 3, 0, 3, 0";

#[test]
fn a_box_changes_its_cell() {
    let shapes = shape(1, "Checkbox", BOX, "<x:FmlaLink>$D$4</x:FmlaLink><x:Checked>1</x:Checked>", "Pagado<br>ya") + &shape(2, "Checkbox", BOX, "", "Suelta") + &shape(3, "Button", BOX, "<x:FmlaMacro>[0]!Borrar</x:FmlaMacro>", "Borrar");
    for parts in [&[][..], &[(1, "objectType=\"CheckBox\" checked=\"Checked\" fmlaLink=\"$D$4\""), (2, "objectType=\"CheckBox\"")]] {
        let (mut l, mut e) = open(book(&shapes, parts).write().unwrap());
        assert!(l.warnings.is_empty(), "{:?}", l.warnings);
        assert_eq!(l.sheets[0].controls.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Pagado\nya", "Suelta", "Borrar"]);
        // Its cell is empty: what the file says.
        assert_eq!((l.control_state(0, 0), l.control_state(0, 1)), (State::On, State::Off));
        assert!(e.press_control(&mut l, 0, 0).unwrap());
        let cell = |l: &Workbook| l.visible(&l.sheets[0], 3, 3);
        assert_eq!((l.control_state(0, 0), cell(&l).as_str()), (State::Off, "FALSO"));
        assert!(e.press_control(&mut l, 0, 1).unwrap());
        assert_eq!(l.control_state(0, 1), State::On);
        // A button does nothing, nor one that is not there.
        assert!(!e.press_control(&mut l, 0, 2).unwrap() && !e.press_control(&mut l, 0, 9).unwrap());
        let (m, _) = open(e.bytes(&l).unwrap());
        assert_eq!((m.control_state(0, 0), m.control_state(0, 1), m.sheets[0].controls[0].state, cell(&m).as_str()), (State::Off, State::On, State::Off, "FALSO"));
        assert_eq!(m.sheets[0].controls[0].text, "Pagado\nya");
        // The cell also changes the box.
        e.write(&mut l, 0, vec![(3, 3, "=1=1".into())]).unwrap();
        assert_eq!(l.control_state(0, 0), State::On);
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!((l.control_state(0, 1), l.control_state(0, 0)), (State::Off, State::Off));
        e.undo(&mut l, false).unwrap();
        assert_eq!((l.control_state(0, 0), cell(&l).as_str()), (State::On, ""));
        assert_eq!(open(e.bytes(&l).unwrap()).0.sheets[0].controls, l.sheets[0].controls);
    }
}
#[test]
fn options_and_lists() {
    let link = "<x:FmlaLink>Hoja1!$D$4</x:FmlaLink>";
    let shapes = shape(1, "Radio", BOX, link, "a") + &shape(2, "Radio", BOX, "", "b") + &shape(3, "Radio", "9, 0, 9, 0, 9, 9, 9, 9", "", "c") + &shape(4, "GBox", "8, 0, 8, 0, 12, 0, 12, 0", "", "") + &shape(5, "Drop", BOX, "<x:FmlaRange>$A$1:$A$3</x:FmlaRange><x:FmlaLink>$D$5</x:FmlaLink><x:Sel>1</x:Sel>", "");
    let (mut l, mut e) = open(book(&shapes, &[]).write().unwrap());
    e.write(&mut l, 0, vec![(0, 0, "uno".into()), (1, 0, "dos".into()), (2, 0, "tres".into()), (4, 3, "3".into())]).unwrap();
    assert!(e.press_control(&mut l, 0, 1).unwrap());
    let states = |l: &Workbook| [0, 1, 2].map(|k| l.control_state(0, k));
    assert_eq!((states(&l), l.visible(&l.sheets[0], 3, 3).as_str()), ([State::Off, State::On, State::Off], "2"));
    // The one of the box is of another group, without a cell.
    assert!(e.press_control(&mut l, 0, 2).unwrap());
    assert_eq!(states(&l), [State::Off, State::On, State::On]);
    let (m, _) = open(e.bytes(&l).unwrap());
    assert_eq!(states(&m), states(&l));
    let c = &l.sheets[0].controls[4];
    assert_eq!((l.control_choice(0, c), l.control_items(0, c, 1, 9)), (3, vec!["dos".to_string(), "tres".into()]));
}
#[test]
fn several_of_a_list() {
    let list = |more: &str| shape(1, "List", BOX, &format!("<x:FmlaRange>$A$1:$A$5</x:FmlaRange><x:FmlaLink>$D$5</x:FmlaLink><x:SelType>Multi</x:SelType>{more}"), "");
    for (more, parts) in [("<x:MultiSel>2,4</x:MultiSel>", &[][..]), ("", &[(1, "objectType=\"List\" fmlaRange=\"$A$1:$A$5\" selType=\"extended\" multiSel=\"4, 2\"")])] {
        let b = book(&list(more), parts).write().unwrap();
        let (mut l, mut e) = open(b.clone());
        let picked = |l: &Workbook| l.sheets[0].controls[0].picked.clone();
        assert_eq!(picked(&l), [2, 4]);
        // Nothing is written for having opened it.
        let part = |b: Vec<u8>, p: &str| Package::from_bytes(b).unwrap().part(p).unwrap();
        for p in ["xl/drawings/v.vml"].into_iter().chain((!parts.is_empty()).then_some("xl/ctrlProps/c1.xml")) {
            if parts.is_empty() || p != "xl/drawings/v.vml" {
                assert_eq!(part(e.bytes(&l).unwrap(), p), part(b.clone(), p));
            }
        }
        for (n, now) in [(5, vec![2, 4, 5]), (2, vec![4, 5]), (1, vec![1, 4, 5])] {
            assert!(e.pick_control(&mut l, 0, 0, n).unwrap());
            assert_eq!(picked(&l), now);
            assert_eq!(picked(&open(e.bytes(&l).unwrap()).0), now);
        }
        // Not those that are not there, nor its cell.
        assert!(!e.pick_control(&mut l, 0, 0, 6).unwrap() && !e.pick_control(&mut l, 0, 0, 0).unwrap() && !e.pick_control(&mut l, 0, 3, 1).unwrap());
        assert_eq!(l.visible(&l.sheets[0], 4, 3), "");
        for _ in 0..3 {
            e.undo(&mut l, false).unwrap();
        }
        assert_eq!(picked(&l), [2, 4]);
        for n in [2, 4] {
            e.pick_control(&mut l, 0, 0, n).unwrap();
        }
        assert!(picked(&open(e.bytes(&l).unwrap()).0).is_empty());
    }
    let odd = (0..200_000).map(|n| n.to_string()).collect::<Vec<_>>().join(",") + ",-1,x,99999999999";
    let (l, _) = open(book(&list(&format!("<x:MultiSel>{odd}</x:MultiSel>")), &[]).write().unwrap());
    assert_eq!(l.sheets[0].controls[0].picked.len(), ooxml::form_controls::MAX_PICKED);
}
#[test]
fn hostile_controls() {
    let odd = ["", "=", "$", "XFE1", "A1048577", "Nadie!A1", "'", "'!'!A1", "#REF!", "[1]Hoja1!A1", "http://a/b", "A1:XFD1048576", "a_name", "$D$4+1"];
    let at = ["-1, -2, -3, -4, -5, -6, -7, -8", "99999999999, 0, 99999999999, 0, 0, 0, 0, 0", "3, 0, 3, 0, 1, 0, 1, 0", BOX];
    for f in odd {
        for a in at {
            let more = format!("<x:FmlaLink>{f}</x:FmlaLink><x:FmlaRange>{f}</x:FmlaRange><x:Sel>-4</x:Sel><x:Val>99999999999</x:Val><x:Checked>7</x:Checked>");
            let shapes: String = ["Checkbox", "Radio", "List", "Scroll", "GBox", "Raro"].iter().zip(1..).map(|(k, i)| shape(i, k, a, &more, "&lt;b>")).collect();
            let (mut l, mut e) = open(book(&shapes, &[(1, "checked=\"?\" sel=\"-1\" fmlaLink=\"=\""), (9, "")]).write().unwrap());
            assert_eq!(l.sheets[0].controls.len(), 5);
            for k in 0..5 {
                let c = l.sheets[0].controls[k].clone();
                assert!(place(&l.sheets[0], &c).iter().all(|x| x.is_finite()));
                l.control_choice(0, &c);
                assert!(l.control_items(0, &c, u32::MAX, 5).len() + l.control_items(0, &c, 0, 5).len() <= 5);
                let _ = e.press_control(&mut l, 0, k);
            }
            open(e.bytes(&l).unwrap());
        }
    }
    // Neither too many, nor a drawing cut short.
    let many: String = (0..3000).map(|i| shape(i, if i % 2 == 0 { "Radio" } else { "GBox" }, BOX, "", "")).collect();
    assert_eq!(open(book(&many, &[]).write().unwrap()).0.sheets[0].controls.len(), ooxml::form_controls::MAX);
    let mut q = book(&many, &[]);
    q.set("xl/drawings/v.vml", b"<xml><v:shape".to_vec());
    let (l, mut e) = open(q.write().unwrap());
    assert!(l.sheets[0].controls.is_empty());
    e.bytes(&l).unwrap();
}
/// The copy of a sheet has its own controls: a click on one leaves the others as they were.
#[test]
fn a_copied_sheet_has_its_own() {
    for parts in [&[][..], &[(1, "objectType=\"CheckBox\"")]] {
        let (mut l, mut e) = open(book(&shape(1, "Checkbox", BOX, "", "Suelta"), parts).write().unwrap());
        let (to, _) = e.copy_sheet(&mut l, 0).unwrap();
        assert_eq!(to, 1);
        assert_eq!(l.sheets[1].controls.len(), 1);
        assert!(e.press_control(&mut l, 1, 0).unwrap());
        let (m, _) = open(e.bytes(&l).unwrap());
        assert_eq!([0, 1].map(|i| m.control_state(i, 0)), [State::Off, State::On], "{parts:?}");
    }
}
