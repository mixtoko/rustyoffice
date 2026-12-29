//! The fonts that go in an EPUB: those the document is seen with here, whole and as they are, if
//! their owner lets them.
use document::epub::{BookFont, EpubOptions};
use document::Document;
use render::Fonts;

/// The largest one: those of Chinese or Japanese take more than the rest of the book.
const MAX_ONE: usize = 6 << 20;
/// All of them.
const MAX_ALL: usize = 24 << 20;

/// The document as a book, and what there is to say of it.
pub(super) fn epub(d: &Document, op: &EpubOptions) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut fonts = Fonts::default();
    let mut fonts = fonts.of_document(d.fonts.as_ref());
    let mut left = MAX_ALL;
    // What goes already: a font with no bold is asked for twice.
    let mut seen: Vec<u64> = vec![];
    let mut out = std::collections::BTreeSet::new();
    let b = document::epub::write_with(d, op, &mut |name, bold, italic| {
        let face = fonts.find(name, bold, italic);
        // One that takes the place of another nobody has is not what the document asked for.
        if face.unknown {
            return None;
        }
        let file = if carried_and_closed(d, name) && fonts.exact(name).is_none() { None } else { face.file(MAX_ONE) };
        let Some((data, weights)) = file.filter(|f| f.0.len() <= left || seen.contains(&face.key)) else {
            out.insert(name.trim().to_string());
            return None;
        };
        if !seen.contains(&face.key) {
            seen.push(face.key);
            left -= data.len();
        }
        let (b, i) = face.bold_italic();
        Some(BookFont { data, bold: b && !face.fake_bold, italic: i && !face.fake_italic, weights })
    })?;
    let told = (!out.is_empty()).then(|| trf!("Fuentes que no van en el libro, porque no lo permiten o por su tamaño: {}", out.into_iter().collect::<Vec<_>>().join(", ")));
    Ok((b, document::epub::losses(d).into_iter().chain(told).collect()))
}

/// Whether the document carries a font that its owner does not let go in others: what is drawn
/// here is written again, and does not say so.
fn carried_and_closed(d: &Document, name: &str) -> bool {
    let Some(f) = d.fonts.as_ref().and_then(|t| t.of(&name.trim().to_lowercase())) else { return false };
    let mut left = MAX_ALL;
    f.carried.iter().flatten().any(|c| c.bytes(fontfile::MAX_FONT, &mut left).is_none_or(|b| !fontfile::may_be_carried(&b)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use document::{Block, Paragraph, PropC, Run, RunContent, Section};

    #[test]
    fn a_book_has_the_fonts_it_is_seen_with() {
        let run = |t: &str, font: &str, bold: bool| Run { prop: std::sync::Arc::new(PropC { font: font.into(), bold, ..Default::default() }), content: RunContent::Text(t.into()) };
        let mut d = Document::default();
        let chunks = vec![run("Uno ", "Calibri", false), run("dos ", "Calibri", true), run("tres ", "Carlito", false), run("cuatro", "No Such Font 77", false), run(" ", "Arial", false)];
        d.sections.push(Section { blocks: vec![Block::Paragraph(Paragraph { chunks, ..Default::default() })], ..Default::default() });
        let (b, told) = epub(&d, &EpubOptions::default()).unwrap();
        assert!(told.is_empty(), "{told:?}");
        testdir::package::check("a book with fonts", &b);
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let css = String::from_utf8(q.part("EPUB/style.css").unwrap()).unwrap();
        // The same font by another name is there once, and the one nobody has or needs is not.
        assert_eq!(css.matches("@font-face").count(), 3, "{css}");
        assert!(css.contains("'Calibri'; font-weight: bold") && css.contains("'Carlito'; font-weight: normal"), "{css}");
        assert!(q.exists("EPUB/fonts/font2.ttf") && !q.exists("EPUB/fonts/font3.ttf"));
        let f = q.part("EPUB/fonts/font1.ttf").unwrap();
        assert!(Fonts::embedded(f, "x", false, false, None).is_some_and(|f| f.has('ñ')));
    }
}
