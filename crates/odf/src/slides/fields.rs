//! Fields inside the footer of a slide. ODF declares footers as plain text
//! (`presentation:footer-decl`), so what they are made of goes in an attribute of its own,
//! `ro:fields`, that other programs skip: runs apart by U+001F, each with a letter first (`t` a
//! text, `n` the slide's name, `f` the file's name and its part, `a` the author).
use super::dom::xml_escape;
use super::model::{Body, Char, Class, Field, Kind, Pres, Run, Shape, FILE_PARTS};
use std::collections::HashSet;

const APART: char = '\u{1f}';
/// XML has no U+001F: a private character stands for it.
const WRITTEN: char = '\u{e01f}';
const MAX_RUNS: usize = 200;
/// Letters of a name taken from a title, and pages that may have the same one.
const MAX_NAME: usize = 200;
const MAX_SAME: usize = 100;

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
            Run::Equation(e, _) => format!("t{}", super::equations::said(e)),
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

/// LibreOffice shows in the field of the slide's title the name of its page. The slides without a
/// name of their own where that field is seen get that of their title; `ro:title` tells it apart.
/// With sections all of them get one: LibreOffice finds the slides of each by their names, and one
/// without is only found by a LibreOffice in the same language.
pub fn name_by_title(p: &mut Pres) {
    let masters: Vec<bool> = p.masters.iter().map(|m| shows_name(&m.shapes)).collect();
    let mut used: HashSet<String> = p.slides.iter().filter_map(|l| l.name.clone()).collect();
    let sections = p.slides.iter().any(|l| l.section.is_some());
    for (k, l) in p.slides.iter_mut().enumerate() {
        let own = l.name.as_ref().is_some_and(|n| !super::read_odp::is_auto_name(n));
        if own || !(sections || shows_name(&l.shapes) || l.show_master_shapes && masters.get(l.master) == Some(&true)) {
            continue;
        }
        let title = l.shapes.iter().filter(|f| !f.empty && f.placeholder.is_some_and(|m| matches!(m.class, Class::Title | Class::CenteredTitle))).find_map(|f| f.text.as_ref());
        let words: Vec<String> = title.into_iter().flat_map(|t| &t.paragraphs).flat_map(|p| p.text().split_whitespace().map(String::from).collect::<Vec<_>>()).collect();
        let mut title: String = words.join(" ").chars().take(MAX_NAME).collect();
        if sections && (title.is_empty() || super::read_odp::is_auto_name(&title)) {
            title = format!("Slide {}", k + 1);
        }
        if title.is_empty() || super::read_odp::is_auto_name(&title) {
            continue;
        }
        // Links find a page by its name, so there cannot be two with the same.
        let Some(name) = std::iter::once(title.clone()).chain((2..MAX_SAME).map(|k| format!("{title} ({k})"))).find(|n| !used.contains(n)) else { continue };
        used.insert(name.clone());
        (l.name, l.titled) = (Some(name), true);
    }
}
fn shows_name(v: &[Shape]) -> bool {
    let has = |b: &Body| b.paragraphs.iter().flat_map(|p| &p.runs).any(|r| matches!(r, Run::Field(Field::PageName, ..)));
    // A footer is declared as text.
    v.iter().filter(|f| f.placeholder.is_none_or(|m| m.class != Class::Footer)).any(|f| {
        f.text.as_ref().is_some_and(|t| has(t))
            || match &f.kind {
                Kind::Group(v) => shows_name(v),
                Kind::Table(t) => t.rows.iter().flat_map(|r| &r.1).any(|c| has(&c.body)),
                _ => false,
            }
    })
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
