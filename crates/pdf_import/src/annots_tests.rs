use super::*;
use crate::hostile;
use crate::tests::{assemble, part, stream};
use crate::{to_odg, Options};

fn read(pdf: Vec<u8>) -> (String, Vec<String>) {
    let c = to_odg(pdf, None, &Options::default()).unwrap();
    (part(&c.odg, "content.xml"), c.warnings)
}
/// A page with some content, these annotations and objects from 6 on.
fn page(content: &str, extra: &str, annots: &[&str], more: &[Vec<u8>]) -> Vec<u8> {
    let mut o = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 600 800]>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/Resources<</Font<</F 5 0 R>>>>/Contents 4 0 R{extra}/Annots[{}]>>", annots.join(" ")).into_bytes(),
        stream("", content.as_bytes()),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
    ];
    o.extend(more.iter().cloned());
    assemble(&o, "/Root 1 0 R")
}
fn form(dict: &str, c: &str) -> Vec<u8> {
    stream(&format!("/Type/XObject/Subtype/Form{dict}"), c.as_bytes())
}

/// The box of a field that nobody has filled in or signed is seen if the field says how it is, and no other.
#[test]
fn the_box_of_an_empty_field_is_seen() {
    let boxes = |more: &str| {
        let (x, w) = read(page("0 0 0 rg 0 0 1 1 re f", "", &[&format!("<</Subtype/Widget/F 4/Rect[100 100 300 160]{more}>>")], &[]));
        assert!(w.is_empty() && !x.contains("<text:span"), "{more}: {w:?} {x}");
        (x.contains("#ddeeff"), x.contains("svg:stroke-color=\"#ff0000\""))
    };
    let mk = "/MK<</BC[1 0 0]/BG[.8667 .9333 1]>>";
    assert_eq!(boxes(&format!("/FT/Sig{mk}")), (true, true));
    assert_eq!(boxes("/FT/Sig/MK<</BC[1 0 0]>>"), (false, true));
    assert_eq!(boxes(&format!("/FT/Tx{mk}")), (true, true));
    assert_eq!(boxes("/FT/Sig"), (false, false));
    assert_eq!(boxes("/FT/Sig/MK<</BC[]>>"), (false, false));
    // Signed without being seen, a button, and one that says that it draws nothing.
    assert_eq!(boxes(&format!("/FT/Sig/V<</Type/Sig>>{mk}")), (false, false));
    assert_eq!(boxes(&format!("/FT/Btn{mk}")), (false, false));
    assert_eq!(boxes(&format!("/FT/Sig{mk}/AP<<>>")), (false, false));
}

/// Other programs take away how a list was drawn when they fill it in: it was seen with only the
/// chosen one, or with nothing if there were several.
#[test]
fn a_list_that_is_not_drawn_has_its_options() {
    for (v, marks) in [("/V(b)", 1), ("/V[(b)<FEFF0063>]", 2), ("", 0)] {
        let field = format!("<</Subtype/Widget/F 4/FT/Ch/Ff 2097152/Rect[100 100 300 160]/DA(/Helv 9 Tf 0 g)/Opt[[(a)(One)][(b)(Two)][(c)(Three)]]{v}>>");
        let (x, w) = read(page("0 0 0 rg 0 0 1 1 re f", "", &[&field], &[]));
        assert!(w.is_empty() && ["One", "Two", "Three"].iter().all(|t| x.contains(t)), "{v}: {w:?} {x}");
        // The band behind each of the chosen ones.
        assert_eq!(x.matches("svg:height=\"10.35pt\"").count(), marks, "{v}: {x}");
    }
}

#[test]
fn a_filled_form_and_the_marks_on_it_are_seen() {
    let (x, w) = read(hostile::form());
    assert!(x.contains(">Ada Lovelace<") && x.contains(">Portugal<") && x.contains("#0000ff"), "{x}");
    // The label and what is written beside it are two texts.
    assert!(x.contains(">Name:</text:span></text:p>"), "{x}");
    // The box and its cross, and the options: one ticked and one not.
    assert_eq!(x.matches("svg:width=\"13pt\" svg:height=\"13pt\"").count(), 3, "{x}");
    // The marker is below the words it marks, which are one text.
    let marker = x.find("svg:x=\"72pt\" svg:y=\"230pt\" svg:width=\"36pt\"").expect("no marker");
    assert!(marker < x.find("Some words to mark here").unwrap(), "{x}");
    assert!(x.contains("draw:fill-color=\"#ffff00\"") && !x.contains("draw:fill-color=\"#ffff00\" draw:opacity"));
    // The ones without an appearance: a drawing by hand, and a circle seen through.
    assert!(x.contains("draw:fill-color=\"#00ff00\" draw:opacity=\"50%\""), "{x}");
    assert!(x.contains("svg:stroke-color=\"#ff0000\" svg:stroke-width=\"2pt\""), "{x}");
    // What the reviewer wrote is a comment.
    assert_eq!(x.matches("<office:annotation ").count(), 1);
    assert!(x.contains("<dc:creator>Ada</dc:creator><dc:date>2026-12-22T10:30:00</dc:date><text:p>Check</text:p><text:p>this</text:p>"), "{x}");
    // And the editor reads all of it.
    let c = to_odg(hostile::form(), None, &Options::default()).unwrap();
    let p = odf::slides::to_pptx(&c.odg).unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(part(&p.bytes, "ppt/comments/comment1.xml").contains("Check"));
    let _ = w;
}

#[test]
fn an_appearance_fills_its_rectangle() {
    // Twice as wide, moved, and turned by its matrix.
    let a = "<</Subtype/Stamp/Rect[100 100 300 200]/AP<</N 6 0 R>>>>";
    let (x, w) = read(page("", "", &[a], &[form("/BBox[10 10 110 110]", "1 0 0 rg 10 10 100 100 re f")]));
    assert!(x.contains("svg:x=\"100pt\" svg:y=\"600pt\" svg:width=\"200pt\" svg:height=\"100pt\""), "{x}");
    assert!(w.is_empty(), "{w:?}");
    let (x, _) = read(page("", "", &[a], &[form("/BBox[0 0 100 50]/Matrix[0 1 -1 0 0 0]", "1 0 0 rg 0 0 50 50 re f")]));
    assert!(x.contains("svg:x=\"100pt\" svg:y=\"650pt\" svg:width=\"200pt\" svg:height=\"50pt\""), "{x}");
    // On a turned page, one that stays upright.
    let a = "<</Subtype/Stamp/F 16/Rect[100 100 150 120]/AP<</N 6 0 R>>>>";
    let (x, _) = read(page("", "/Rotate 90", &[a], &[form("/BBox[0 0 50 20]", "1 0 0 rg 0 0 50 20 re f")]));
    assert!(x.contains("svg:x=\"120pt\" svg:y=\"100pt\" svg:width=\"50pt\" svg:height=\"20pt\""), "{x}");
}

#[test]
fn what_is_hidden_is_not_shown_and_what_is_not_known_is_told() {
    let red = || form("/BBox[0 0 50 20]", "1 0 0 rg 0 0 50 20 re f");
    for (a, shown, told) in [
        ("<</Subtype/Stamp/F 2/Rect[0 0 50 20]/AP<</N 6 0 R>>>>", false, None),
        ("<</Subtype/Stamp/F 32/Rect[0 0 50 20]/AP<</N 6 0 R>>>>", false, None),
        ("<</Subtype/New/F 1/Rect[0 0 50 20]/AP<</N 6 0 R>>>>", false, None),
        ("<</Subtype/New/Rect[0 0 50 20]/AP<</N 6 0 R>>>>", true, None),
        ("<</Subtype/New/Rect[0 0 50 20]>>", false, Some(UNKNOWN)),
        ("<</Subtype/Link/Rect[0 0 50 20]/A<</S/URI/URI(http://a.b)>>>>", false, Some(LINKS)),
        ("<</Subtype/FileAttachment/Rect[0 0 50 20]/AP<</N 6 0 R>>>>", true, Some(ATTACHED)),
        // A box not ticked, whose state has nothing to draw.
        ("<</Subtype/Widget/FT/Btn/AS/Off/Rect[0 0 50 20]/AP<</N<</Yes 6 0 R>>>>>>", false, None),
        ("<</Subtype/Widget/FT/Tx/Rect[0 0 50 20]/AP<</N 60 0 R>>>>", false, None),
    ] {
        let (x, w) = read(page("", "", &[a], &[red()]));
        assert_eq!(x.contains("#ff0000"), shown, "{a}");
        assert_eq!(w, told.map(String::from).into_iter().collect::<Vec<_>>(), "{a}");
    }
}

#[test]
fn a_marker_over_a_picture_lets_it_be_seen() {
    let a = "<</Subtype/Highlight/C[1 1 0]/Rect[100 100 200 120]/QuadPoints[100 120 200 120 100 100 200 100]>>";
    let (x, _) = read(page("0 0 0 rg 90 90 200 100 re f", "", &[a], &[]));
    assert!(x.contains("draw:fill-color=\"#ffff00\" draw:opacity=\"40%\""), "{x}");
}

#[test]
fn texts_and_dates() {
    assert_eq!(text(b"a\x80\xa0\xe1\x92", 9), "a•€á™");
    assert_eq!(text(b"\xFE\xFF\x00\x1b\x00e\x00s\x00\x1b\x00a\xD8\x3D\xDE\x00\xD8\x00", 9), "a😀\u{fffd}");
    assert_eq!(text(b"\xEF\xBB\xBF\xC3\xB1", 9), "ñ");
    assert_eq!(text(b"abcdef", 3), "abc");
    // A language without an end is not looked for further than the text would be.
    assert_eq!(text(&[&b"\xFE\xFF\x00\x1b"[..], &[0, b'a'].repeat(1000)].concat(), 9), "");
    assert_eq!(date("D:2026"), "2026-01-01T00:00:00");
    assert_eq!(date("D:20261222103059Z"), "2026-12-22T10:30:59");
    for bad in ["D:202", "", "D:20261322", "ñññ", "D:2026122230"] {
        assert_eq!(date(bad), "", "{bad:?}");
    }
}

#[test]
fn a_note_is_a_comment_at_the_corner_that_is_seen() {
    // Icons of several sizes, one with its own drawing; and a page that is turned, where the icon stays upright.
    let notes = [
        "<</Subtype/Text/Rect[100 684 116 700]/Contents(one)>>",
        "<</Subtype/Text/F 4/Rect[100 676 124 700]/Contents(two)/AP<</N 6 0 R>>>>",
        "<</Subtype/Square/Rect[100 600 200 700]/Contents(three)>>",
    ];
    for (turn, seen) in [(0, ["100pt 100pt"; 3]), (90, ["700pt 100pt", "700pt 100pt", "600pt 100pt"]), (180, ["500pt 700pt", "500pt 700pt", "400pt 600pt"]), (270, ["100pt 500pt", "100pt 500pt", "100pt 400pt"])] {
        let (x, _) = read(page("", &format!("/Rotate {turn}"), &notes, &[form("/BBox[0 0 24 24]", "1 0 0 rg 0 0 24 24 re f")]));
        let at: Vec<String> = x.split("<office:annotation svg:x=\"").skip(1).map(|s| s[..s.find("\">").unwrap()].replace("\" svg:y=\"", " ")).collect();
        assert_eq!(at, seen, "{turn}");
        // Its icon is not left on the page as a drawing.
        assert!(!x.contains("#ff0000"), "{x}");
    }
}
