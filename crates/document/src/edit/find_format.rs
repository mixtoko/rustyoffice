//! Which stretches of the text have a format.
use super::*;
use search::{covers, join, Format, Letters};

/// The stretches of a paragraph with that format, in positions of its logical text.
fn stretches(p: &Paragraph, f: &Format) -> Vec<(u32, u32)> {
    let mut v = vec![];
    if f.style.as_ref().is_some_and(|s| *s != p.prop.style) {
        return v;
    }
    let mut at = 0;
    for t in &p.chunks {
        let n = if let RunContent::Text(s) = &t.content { s.len() as u32 } else { 1 };
        let c = &t.prop;
        if f.fits(&Letters { font: &c.font, size: c.size, bold: c.bold, italic: c.italic, underline: c.underline.is_some(), strike: c.strike || c.double_strike, color: c.color }) {
            join(&mut v, at, at + n);
        }
        at += n;
    }
    v
}
impl Editor {
    /// The stretches of each paragraph of the document with that format.
    pub fn format_ranges(&self, f: &Format) -> HashMap<u32, Vec<(u32, u32)>> {
        let mut m = HashMap::new();
        all_paragraphs(&self.doc, &mut |p| {
            let v = stretches(p, f);
            if !v.is_empty() {
                m.insert(p.id, v);
            }
        });
        m
    }
    /// Leaves only the places to replace that have the format being looked for.
    pub(super) fn keep_format(&self, p: u32, v: &mut Vec<(usize, usize, String)>) {
        if self.format.empty() {
            return;
        }
        let ok = self.paragraph(p).map(|p| stretches(p, &self.format)).unwrap_or_default();
        v.retain(|x| covers(&ok, x.0 as u32, x.1 as u32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_and_replaces_by_format() {
        let mut e = Editor::blank();
        let s = e.start();
        let (_, s) = e.write((s, s), "gato ", &[]).unwrap();
        let (_, s) = e.write((s, s), "gato", &[CharFormat::Bold(true)]).unwrap();
        e.write((s, s), " gato", &[CharFormat::Bold(false)]).unwrap();
        let bold = Format { bold: Some(true), ..Default::default() };
        let p = e.start().p;
        assert_eq!(e.format_ranges(&bold).get(&p), Some(&vec![(5, 9)]));
        assert!(e.format_ranges(&Format { style: Some("Otro".into()), ..Default::default() }).is_empty());
        e.format = bold;
        let s = e.start();
        let (n, _) = e.replace("gato", "perro", None, (s, s)).unwrap();
        assert_eq!((n, e.logical(p).as_str()), (1, "gato perro gato"));
    }
}
