//! Text boxes whose text goes on in others, there and back.
use super::tests::{odt, well_formed};
use super::*;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn boxed(name: &str, next: &str, text: &str) -> String {
    let next = if next.is_empty() { String::new() } else { format!(" draw:chain-next-name=\"{next}\"") };
    format!("<text:p><draw:frame draw:name=\"{name}\" text:anchor-type=\"paragraph\" svg:width=\"3cm\" svg:height=\"2cm\"><draw:text-box{next}>{text}</draw:text-box></draw:frame></text:p>")
}
fn docx(body: &str) -> String {
    let r = to_docx(&odt("", "", body, "")).unwrap();
    well_formed(&r.bytes);
    part(&r.bytes, "word/document.xml")
}
/// The numbers and places in it.
fn links(x: &str) -> Vec<String> {
    let mut v = vec![];
    for (i, _) in x.match_indices("<wps:txbx id=").chain(x.match_indices("<wps:linkedTxbx ")) {
        v.push((i, x[i..].split(['/', '>']).next().unwrap().replace('"', "")));
    }
    v.sort();
    v.into_iter().map(|x| x.1).collect()
}

#[test]
fn chains_there_and_back() {
    let body = format!("{}{}{}{}", boxed("C", "", ""), boxed("A", "B", "<text:p>all the text</text:p>"), boxed("B", "C", "<text:p/>"), boxed("D", "", "<text:p>alone</text:p>"));
    let b = to_docx(&odt("", "", &body, "")).unwrap().bytes;
    let x = part(&b, "word/document.xml");
    assert_eq!(links(&x), ["<wps:linkedTxbx id=1 seq=2", "<wps:txbx id=1", "<wps:linkedTxbx id=1 seq=1"]);
    let r = from_docx(&b).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let x = part(&r.bytes, "content.xml");
    assert_eq!(x.matches("draw:chain-next-name").count(), 2, "{x}");
    let i = x.find("draw:name=\"Enlazado1-1\"").unwrap();
    assert!(x[i..].split("</draw:frame>").next().unwrap().contains("draw:chain-next-name=\"Enlazado1-2\"") && x[i..].split("</draw:frame>").next().unwrap().contains("all the text"));
    // And again the same.
    assert_eq!(links(&part(&to_docx(&r.bytes).unwrap().bytes, "word/document.xml")).len(), 3);
}

#[test]
fn chains_that_make_no_sense() {
    let t = "<text:p>text</text:p>";
    // In a circle, to itself, and to one that is not there.
    assert!(links(&docx(&format!("{}{}", boxed("A", "B", ""), boxed("B", "A", "")))).is_empty());
    assert!(links(&docx(&format!("{}{}", boxed("A", "A", t), boxed("B", "Z", t)))).is_empty());
    // Two to the same one: the first counts. A circle further on ends there.
    assert_eq!(links(&docx(&format!("{}{}{}", boxed("A", "C", t), boxed("B", "C", t), boxed("C", "", "")))), ["<wps:txbx id=1", "<wps:linkedTxbx id=1 seq=1"]);
    assert_eq!(links(&docx(&format!("{}{}{}", boxed("A", "B", t), boxed("B", "C", ""), boxed("C", "B", "")))).len(), 3);
    // One with a text of its own keeps it.
    let x = docx(&format!("{}{}", boxed("A", "B", t), boxed("B", "", "<text:p>other</text:p>")));
    assert!(links(&x).is_empty() && x.contains("other"));
}

#[test]
fn the_highest_place() {
    let b = to_docx(&odt("", "", &format!("{}{}", boxed("A", "B", "<text:p>text</text:p>"), boxed("B", "", "")), "")).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains("seq=\"1\""));
    q.set("word/document.xml", x.replace("seq=\"1\"", "seq=\"4294967295\"").into_bytes());
    let x = part(&from_docx(&q.write().unwrap()).unwrap().bytes, "content.xml");
    assert!(x.contains("draw:chain-next-name=\"Enlazado1-4294967296\"") && x.contains("draw:name=\"Enlazado1-4294967296\""), "{x}");
}

#[test]
fn thousands_of_boxes() {
    let time = |n: usize| {
        let body: String = (0..n).map(|i| boxed(&format!("F{i}"), &format!("F{}", i + 1), if i == 0 { "<text:p>x</text:p>" } else { "" })).collect();
        let o = odt("", "", &body, "");
        let t = testdir::CpuTimer::start();
        let b = to_docx(&o).unwrap().bytes;
        let r = from_docx(&b).unwrap().bytes;
        assert_eq!(part(&r, "content.xml").matches("draw:chain-next-name").count(), n - 1);
        t.elapsed().as_secs_f64()
    };
    time(100);
    let (a, b) = (time(500), time(4000));
    assert!(b < 30. * a + 0.5, "{a} {b}");
}
