//! Fields inside the footer of a slide. ODF declares footers as plain text
//! (`presentation:footer-decl`), so what they are made of goes in an attribute of its own,
//! `ro:fields`, that other programs skip: runs apart by U+001F, each with a letter first (`t` a
//! text, `n` the slide's name, `f` the file's name and its part, `a` the author).
use super::dom::xml_escape;
use super::model::{Body, Char, Field, Run, FILE_PARTS};

const APART: char = '\u{1f}';
/// XML has no U+001F: a private character stands for it.
const WRITTEN: char = '\u{e01f}';
const MAX_RUNS: usize = 200;

/// The attribute of a footer, or nothing if it is all text.
pub fn attr(b: &Body) -> String {
    let runs: Vec<&Run> = b.paragraphs.iter().flat_map(|p| &p.runs).collect();
    if !runs.iter().any(|r| matches!(r, Run::Field(Field::PageName | Field::File(_) | Field::Author, ..))) {
        return String::new();
    }
    let v: Vec<String> = runs
        .iter()
        .take(MAX_RUNS)
        .map(|r| match r {
            Run::Text(s, _) => format!("t{s}"),
            Run::Break(_) => "t ".into(),
            Run::Field(Field::PageName, s, _) => format!("n{s}"),
            Run::Field(Field::File(k), s, _) => format!("f{k}{s}"),
            Run::Field(Field::Author, s, _) => format!("a{s}"),
            Run::Field(_, s, _) => format!("t{s}"),
        })
        .collect();
    format!(" ro:fields=\"{}\"", xml_escape(&v.join(&WRITTEN.to_string())))
}

/// The runs of a footer from its attribute. If its text says something else (another program
/// changed it), the text is what counts.
pub fn read(s: &str, text: &str, c: &Char) -> Vec<Run> {
    let mut v = vec![];
    let mut said = String::new();
    for r in s.split([WRITTEN, APART]).take(MAX_RUNS) {
        let mut l = r.chars();
        let (kind, rest) = (l.next(), l.as_str());
        let run = match kind {
            Some('n') => Run::Field(Field::PageName, rest.into(), c.clone()),
            Some('a') => Run::Field(Field::Author, rest.into(), c.clone()),
            Some('f') => {
                let part = rest.chars().next().and_then(|d| d.to_digit(10)).map_or(3, |d| d as usize);
                Run::Field(Field::File(part.min(FILE_PARTS.len() - 1)), rest.get(1..).unwrap_or("").into(), c.clone())
            }
            Some(_) => Run::Text(r.get(1..).unwrap_or("").into(), c.clone()),
            None => continue,
        };
        if let Run::Text(t, _) | Run::Field(_, t, _) = &run {
            said += t;
        }
        v.push(run);
    }
    if said.trim() == text.trim() {
        v
    } else {
        vec![Run::Text(text.into(), c.clone())]
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::Paragraph;
    use super::*;

    #[test]
    fn a_footer_with_fields() {
        let c = Char::default();
        let runs = vec![Run::Text("A & ".into(), c.clone()), Run::Field(Field::PageName, "Intro".into(), c.clone()), Run::Field(Field::File(3), "x.odp".into(), c.clone()), Run::Field(Field::Author, "Ada".into(), c.clone())];
        let b = Body { paragraphs: vec![Paragraph { runs: runs.clone(), ..Default::default() }], ..Default::default() };
        let a = attr(&b);
        assert!(a.contains("A &amp; "), "{a}");
        let s = a.trim_start_matches(" ro:fields=\"").trim_end_matches('"').replace("&amp;", "&");
        assert_eq!(read(&s, "A & Introx.odpAda", &c), runs);
        assert_eq!(read(&s, "Other", &c), [Run::Text("Other".into(), c.clone())]);
        for s in ["", "f", "fé", "é", "f9x", "\u{1f}\u{1f}"] {
            read(s, "", &c);
        }
        assert!(attr(&Body::default()).is_empty());
    }
}
