use super::*;

const CM: &str = "<p188:cm id=\"{D1111111-1111-1111-1111-111111111111}\" authorId=\"{C1}\" created=\"2026-01-01T10:00:00.000\"><p188:pos x=\"127000\" y=\"254000\"/><p188:replyLst><p188:reply id=\"{D2}\" authorId=\"{C2}\" created=\"2026-01-02T10:00:00.000\"><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr b=\"1\"/><a:t>An &amp; answer</a:t></a:r></a:p><a:p><a:r><a:t>of two</a:t></a:r></a:p></p188:txBody></p188:reply></p188:replyLst><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Change it</a:t></a:r></a:p></p188:txBody></p188:cm>";
const TIED: &str = "<p188:cm id=\"{E1}\" authorId=\"{C1}\" status=\"resolved\" created=\"2026-01-01T10:00:00.000\"><ac:deMkLst xmlns:ac=\"http://schemas.microsoft.com/office/drawing/2013/main/command\"><pc:docMk xmlns:pc=\"http://schemas.microsoft.com/office/powerpoint/2013/main/command\"/><pc:sldMk xmlns:pc=\"http://schemas.microsoft.com/office/powerpoint/2013/main/command\" cId=\"7\" sldId=\"256\"/><ac:spMk id=\"2\" creationId=\"{F1}\"/></ac:deMkLst><p188:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Of a shape</a:t></a:r></a:p></p188:txBody></p188:cm>";

fn deck(cms: &str) -> Vec<u8> {
    let mut e = Editor::blank();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let mut add = |part: &str, before: &str, what: String| {
        let s = String::from_utf8(q.part(part).unwrap()).unwrap();
        q.set(part, s.replace(before, &format!("{what}{before}")).into_bytes());
    };
    add("ppt/slides/_rels/slide1.xml.rels", "</Relationships>", format!("<Relationship Id=\"rId90\" Type=\"{REL_COMMENTS}\" Target=\"../comments/modernComment_100_0.xml\"/>"));
    add("ppt/_rels/presentation.xml.rels", "</Relationships>", format!("<Relationship Id=\"rId90\" Type=\"{REL_AUTHORS}\" Target=\"authors.xml\"/>"));
    add("[Content_Types].xml", "</Types>", format!("<Override PartName=\"/ppt/authors.xml\" ContentType=\"{CT_AUTHORS}\"/><Override PartName=\"/ppt/comments/modernComment_100_0.xml\" ContentType=\"{CT_COMMENTS}\"/>"));
    q.set("ppt/authors.xml", format!("<p188:authorLst xmlns:p188=\"{NS_NEWER}\"><p188:author id=\"{{C1}}\" name=\"Ana\" initials=\"A\" userId=\"S::ana\" providerId=\"AD\"/><p188:author id=\"{{C2}}\" name=\"Eva\" initials=\"E\" userId=\"eva\" providerId=\"None\"/></p188:authorLst>").into_bytes());
    q.set("ppt/comments/modernComment_100_0.xml", format!("<p188:cmLst xmlns:a=\"{ANS}\" xmlns:p188=\"{NS_NEWER}\">{cms}</p188:cmLst>").into_bytes());
    q.write().unwrap()
}
fn say(e: &mut Editor, i: usize) -> Vec<String> {
    e.comments(i).iter().map(|c| format!("{}{}{}: {}", if c.reply { "> " } else { "" }, if c.done { "ok " } else { "" }, c.author, c.text)).collect()
}
/// Saved and opened again: it says the same, and nothing is wrong in it.
fn again(e: &mut Editor) -> Editor {
    let b = e.bytes().unwrap();
    let bad = testdir::package::problems(&b);
    assert!(bad.is_empty(), "{bad:?}");
    let mut r = Editor::new(b).unwrap();
    for i in 0..e.num() {
        assert_eq!(say(e, i), say(&mut r, i));
        assert_eq!(e.comments(i).iter().map(|c| c.at).collect::<Vec<_>>(), r.comments(i).iter().map(|c| c.at).collect::<Vec<_>>());
    }
    r
}
fn part(e: &mut Editor, n: &str) -> String {
    String::from_utf8(e.q.part(n).unwrap()).unwrap()
}
const PART: &str = "ppt/comments/modernComment_100_0.xml";

#[test]
fn answer_change_resolve_and_delete() {
    let mut e = Editor::new(deck(&format!("{CM}{TIED}"))).unwrap();
    assert_eq!(say(&mut e, 0), ["Ana: Change it", "> Eva: An & answer\nof two", "ok Ana: Of a shape"]);
    let c = e.comments(0);
    assert!((c[0].at, c[0].tied, c[2].tied) == ((10., 20.), false, true));
    // Next to the answers, from any of them.
    assert_eq!(e.reply_comment(0, 1, " Luis Gil ", "Done <now>\n").unwrap(), 2);
    assert_eq!(e.add_comment(0, "Eva", "Another", (5., 6.)).unwrap(), 4);
    e.edit_comment(0, 1, "An & answer\nof three\nlines").unwrap();
    e.resolve_comment(0, 0, true).unwrap();
    e.resolve_comment(0, 3, false).unwrap();
    e.move_comment(0, 0, (30., 40.)).unwrap();
    assert!(e.move_comment(0, 3, (1., 1.)).is_err() && e.resolve_comment(0, 1, true).is_err());
    let mut r = again(&mut e);
    assert_eq!(say(&mut r, 0), ["ok Ana: Change it", "> Eva: An & answer\nof three\nlines", "> Luis Gil: Done <now>", "Ana: Of a shape", "Eva: Another"]);
    let x = part(&mut r, PART);
    // What did not change is as it was, and each thing in its place.
    assert!(x.contains("<a:rPr b=\"1\"/><a:t>An &amp; answer</a:t>") && x.contains("creationId=\"{F1}\"") && !x.contains("of two"), "{x}");
    assert!(x.contains("<p188:pos x=\"381000\" y=\"508000\"/><p188:replyLst>") && x.contains("</pc:sldMkLst><p188:pos x=\"63500\" y=\"76200\"/><p188:txBody>"), "{x}");
    let who = part(&mut r, "ppt/authors.xml");
    assert_eq!((who.matches("<p188:author ").count(), who.matches("name=\"Eva\"").count()), (3, 1), "{who}");
    // The slide says which are its comments.
    assert!(part(&mut r, "ppt/slides/slide1.xml").contains("commentRel"));
    // Each thing is undone alone.
    e.undo(false);
    e.undo(false);
    assert!(e.comments(0)[3].done);
    // One goes with its answers, and without any the part goes.
    r.delete_comment(0, 1).unwrap();
    assert_eq!(r.comments(0).len(), 4);
    r.delete_comment(0, 0).unwrap();
    assert_eq!(say(&mut r, 0), ["Ana: Of a shape", "Eva: Another"]);
    let mut r = again(&mut r);
    r.delete_comment(0, 0).unwrap();
    r.delete_comment(0, 0).unwrap();
    let mut r = again(&mut r);
    assert!(!r.q.exists(PART) && !part(&mut r, "ppt/slides/slide1.xml").contains("commentRel"));
    // The presentation still has them: a new one is of the same kind.
    r.add_comment(0, "Eva", "First", (0., 0.)).unwrap();
    assert!(again(&mut r).comments(0)[0].newer);
}
/// Saving does not change what is being edited: the second time it is all there too.
#[test]
fn saved_twice() {
    let mut e = Editor::new(deck(&format!("{CM}{TIED}"))).unwrap();
    e.reply_comment(0, 0, "Luis", "One more").unwrap();
    again(&mut e);
    e.delete_comment(0, 1).unwrap();
    e.edit_comment(0, 1, "Another thing").unwrap();
    again(&mut e);
    e.delete_comment(0, 0).unwrap();
    let mut r = again(&mut e);
    assert_eq!(say(&mut r, 0), ["ok Ana: Of a shape"]);
    e.undo(false);
    let mut r = again(&mut e);
    assert_eq!(say(&mut r, 0), ["Ana: Change it", "> Luis: Another thing", "ok Ana: Of a shape"]);
    assert!(part(&mut r, PART).contains("{D1111111-1111-1111-1111-111111111111}"));
}
#[test]
fn copies_of_a_slide() {
    let mut e = Editor::new(deck(&format!("{CM}{TIED}"))).unwrap();
    e.reply_comment(0, 0, "Eva", "Before").unwrap();
    let k = e.duplicate(0).unwrap();
    e.delete_comment(k, 1).unwrap();
    e.reply_comment(k, 0, "Eva", "In the copy").unwrap();
    let mut r = again(&mut e);
    assert_eq!(say(&mut r, 0), ["Ana: Change it", "> Eva: An & answer\nof two", "> Eva: Before", "ok Ana: Of a shape"]);
    assert_eq!(say(&mut r, 1), ["Ana: Change it", "> Eva: Before", "> Eva: In the copy", "ok Ana: Of a shape"]);
    // With names and a slide of its own.
    let p = r.q.names().find(|n| n.starts_with("ppt/comments/") && !n.eq_ignore_ascii_case(PART)).unwrap().to_string();
    let (a, b) = (part(&mut r, PART), part(&mut r, &p));
    let ids = |s: &str| s.split(" id=\"{").skip(1).map(|x| x[..x.find('"').unwrap()].to_string()).collect::<HashSet<String>>();
    assert!(ids(&a).len() >= 4 && ids(&a).is_disjoint(&ids(&b)), "{a}\n{b}");
    assert!(a.contains("sldId=\"256\"") && !b.contains("sldId=\"256\""), "{b}");
    // In another presentation, with its authors.
    let mut other = Editor::blank();
    other.import_slides(&mut r, &[1], 1, false).unwrap();
    let mut o = again(&mut other);
    assert_eq!(say(&mut o, 1), say(&mut r, 1));
    // Copied without changes too, and the slide goes with its part.
    let mut e = Editor::new(deck(CM)).unwrap();
    e.duplicate(0).unwrap();
    let mut r = again(&mut e);
    r.delete_slide(0).unwrap();
    let mut r = again(&mut r);
    assert_eq!((r.comments(0).len(), r.q.names().filter(|n| n.starts_with("ppt/comments/")).count()), (2, 1));
}
#[test]
fn the_same_names_and_nobody() {
    // The same identifier for all, an author that is not there and answers without a text.
    let cm = CM.replace("{D2}", "{D1111111-1111-1111-1111-111111111111}").replace("{C2}", "{C9}");
    let mut e = Editor::new(deck(&format!("{cm}{cm}<p188:cm/>"))).unwrap();
    assert_eq!(e.comments(0).len(), 5);
    e.reply_comment(0, 4, "", "x").unwrap();
    e.edit_comment(0, 3, "y").unwrap();
    let mut r = again(&mut e);
    assert_eq!(say(&mut r, 0), ["Ana: Change it", "> : An & answer\nof two", "Ana: Change it", "> : y", ": ", "> ?: x"]);
    let x = part(&mut r, PART);
    assert_eq!(x.matches("{D1111111-1111-1111-1111-111111111111}").count(), 1, "{x}");
    // More answers than are read are all still there.
    let many = CM.replace("</p188:replyLst>", &format!("{}</p188:replyLst>", "<p188:reply id=\"{Z}\" authorId=\"{C2}\" created=\"\"/>".repeat(1_200)));
    let mut e = Editor::new(deck(&format!("{many}{TIED}"))).unwrap();
    assert_eq!(e.comments(0).len(), MAX_COMMENTS);
    assert!(e.reply_comment(0, 0, "Eva", "x").is_err());
    e.edit_comment(0, 0, "y").unwrap();
    let mut r = Editor::new(e.bytes().unwrap()).unwrap();
    let x = part(&mut r, PART);
    assert_eq!((x.matches("<p188:reply ").count(), x.matches("<p188:cm ").count()), (1_201, 2));
}
#[test]
fn the_classic_ones_stay_as_they_are() {
    let mut e = Editor::blank();
    e.add_comment(0, "Ana", "Classic", (1., 1.)).unwrap();
    assert!(e.reply_comment(0, 0, "Eva", "x").is_err() && e.resolve_comment(0, 0, true).is_err());
    let mut r = again(&mut e);
    assert!(r.q.exists("ppt/comments/comment1.xml") && !r.q.exists("ppt/authors.xml") && !r.comments(0)[0].newer);
}
