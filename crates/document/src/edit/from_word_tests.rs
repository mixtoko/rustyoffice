//! What Word writes has names that others have too, and is not to be taken for them.
use super::*;
use crate::compare::resolve;
use crate::edit_tests::editor_with;

const NS: &str = "xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"";
/// Where a freeform begins, `a:moveTo`, has the name of the mark of moved text.
const PATH: &str = "<a:pathLst><a:path w=\"100\" h=\"100\"><a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo><a:lnTo><a:pt x=\"100\" y=\"100\"/></a:lnTo><a:close/></a:path></a:pathLst>";

fn drawn(kind: &str, inside: &str) -> String {
    format!("<w:r><w:drawing><wp:inline {NS}><wp:extent cx=\"900000\" cy=\"900000\"/><wp:docPr id=\"7\" name=\"F\"/><a:graphic><a:graphicData uri=\"{kind}\">{inside}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r>")
}
fn freeform() -> String {
    let uri = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";
    drawn(uri, &format!("<wps:wsp xmlns:wps=\"{uri}\"><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:custGeom><a:avLst/>{PATH}</a:custGeom></wps:spPr><wps:bodyPr/></wps:wsp>"))
}
fn whole(e: &mut Editor) -> bool {
    let b = e.bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap().contains(PATH)
}
fn all(e: &Editor) -> Selection {
    (e.start(), e.final_())
}

#[test]
fn a_freeform_that_is_cut_and_pasted_keeps_its_line() {
    let mut e = editor_with(&format!("<w:p><w:r><w:t>uno</w:t></w:r>{}<w:r><w:t>dos</w:t></w:r></w:p><w:p/>", freeform()));
    assert!(whole(&mut e));
    let p = e.start().p;
    let c = (TextPos { p, i: 2 }, TextPos { p, i: 5 });
    let copied = e.copy(c).unwrap();
    e.delete(c).unwrap();
    assert!(!whole(&mut e));
    let f = e.final_();
    e.paste((f, f), &copied).unwrap();
    assert!(whole(&mut e));
}
#[test]
fn accepting_or_rejecting_leaves_a_freeform_as_it_was() {
    let mark = "w:id=\"1\" w:author=\"A\" w:date=\"2026-01-01T00:00:00Z\"";
    let mut e = editor_with(&format!("<w:p>{}<w:r><w:t>a</w:t></w:r></w:p>", freeform()));
    assert!(!resolve::has_changes(&e.tree.root));
    let s = all(&e);
    let _ = e.resolve_all_changes(s, true);
    assert!(whole(&mut e));
    for accept in [true, false] {
        for change in ["ins", "del"] {
            // Of the text beside it, and of the freeform itself when it stays.
            let mut e = editor_with(&format!("<w:p>{}<w:{change} {mark}><w:r><w:t>nuevo</w:t></w:r></w:{change}></w:p>", freeform()).replace("<w:t>nuevo</w:t></w:r></w:del>", "<w:delText>nuevo</w:delText></w:r></w:del>"));
            let s = all(&e);
            e.resolve_all_changes(s, accept).unwrap();
            assert!(whole(&mut e), "{change} {accept}");
            let mut e = editor_with(&format!("<w:p><w:{change} {mark}>{}</w:{change}><w:r><w:t>b</w:t></w:r></w:p>", freeform()));
            let s = all(&e);
            e.resolve_all_changes(s, accept).unwrap();
            assert_eq!(whole(&mut e), (change == "ins") == accept, "{change} {accept}");
        }
    }
}
/// Struck out, the text of a drawing goes on having the name it has in a drawing.
#[test]
fn the_text_of_a_drawing_is_not_the_one_of_the_paragraph() {
    let uri = "http://schemas.openxmlformats.org/drawingml/2006/lockedCanvas";
    let inside = "<a:txSp><a:txBody><a:bodyPr/><a:p><a:r><a:t>dentro</a:t></a:r></a:p></a:txBody></a:txSp>";
    let d = drawn(uri, &format!("<lc:lockedCanvas xmlns:lc=\"{uri}\"><a:nvGrpSpPr/><a:grpSpPr/><a:sp>{inside}</a:sp></lc:lockedCanvas>"));
    let mut e = editor_with(&format!("<w:p><w:r><w:t>uno</w:t></w:r>{d}<w:r><w:t>dos</w:t></w:r></w:p>"));
    e.doc.track_changes = true;
    let s = all(&e);
    e.delete(s).unwrap();
    let b = e.bytes().unwrap();
    let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
    assert!(x.contains("<w:delText>uno") && x.contains(inside), "{x}");
}
/// The micro of `10 μm` is a letter of the Symbol font, and it was read as `10 mm`: replacing an `m`
/// took it away. It is saved as it was.
#[test]
fn the_letters_of_symbol_are_greek() {
    let own = "<w:sym w:font=\"Symbol\" w:char=\"F06D\"/>";
    let mut e = editor_with(&format!("<w:p><w:r><w:t xml:space=\"preserve\">10 </w:t></w:r><w:r>{own}</w:r><w:r><w:t>m fin</w:t></w:r></w:p>"));
    let p = e.start().p;
    assert_eq!(e.logical(p), "10 μm fin");
    // What is changed beside it leaves it alone.
    let (from, to) = (TextPos { p, i: 5 }, TextPos { p, i: 6 });
    e.write((from, to), "g", &[]).unwrap();
    assert_eq!(e.logical(p), "10 μg fin");
    let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains(own), "{x}");
}
