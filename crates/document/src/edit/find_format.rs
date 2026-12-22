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
/// The look replaced text gets: that of the letters, and the style of their paragraph.
pub(super) struct Look {
    letters: Vec<CharFormat>,
    style: Option<String>,
}
impl Look {
    pub(super) fn is_empty(&self) -> bool {
        self.letters.is_empty() && self.style.is_none()
    }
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
    /// With nothing written to look for, every stretch with the format: to be left as it is, or
    /// replaced. A picture or a field is not text to replace.
    pub(super) fn whole_stretches(&self, p: u32, t: &str, by: &str) -> Vec<(usize, usize, String)> {
        if self.format.empty() {
            return vec![];
        }
        let v = self.paragraph(p).map(|p| stretches(p, &self.format)).unwrap_or_default();
        let v = v.into_iter().map(|(a, b)| (a as usize, b as usize, by.to_string()));
        v.filter(|x| by.is_empty() || t.get(x.0..x.1).is_some_and(|t| !t.contains('\u{fffc}'))).collect()
    }
    /// What `new_format` changes; none if it asks for nothing.
    pub(super) fn new_look(&mut self) -> R<Look> {
        let f = self.new_format.clone();
        let mut v = vec![];
        v.extend(f.font.map(CharFormat::Font));
        v.extend(f.size.map(CharFormat::Size));
        v.extend(f.bold.map(CharFormat::Bold));
        v.extend(f.italic.map(CharFormat::Italic));
        v.extend(f.underline.map(CharFormat::Underline));
        v.extend(f.strike.map(CharFormat::Strike));
        v.extend(f.color.map(|c| CharFormat::Color(Some(c))));
        let style = f.style.map(|s| self.style_id(&s)).transpose()?;
        Ok(Look { letters: v, style })
    }
    /// Gives some stretches of a paragraph, in order, the new look.
    pub(super) fn put_look(&mut self, x: &mut Elem, f: &mut Vec<Font>, places: &[(usize, usize, String)], look: &Look) {
        if let Some(s) = look.style.as_ref().filter(|s| x.child("pPr").and_then(|p| p.child("pStyle")).and_then(|k| k.attr("val")).as_ref() != Some(*s)) {
            self.put_style(x, s);
        }
        if look.letters.is_empty() {
            return;
        }
        for (a, b, _) in places {
            isolate(&mut self.tree, x, f, *a as u32);
            isolate(&mut self.tree, x, f, *b as u32);
        }
        let mut done = HashSet::new();
        let mut k = 0;
        for (begin, g) in runs(f) {
            while places.get(k).is_some_and(|q| q.1 as u32 <= begin) {
                k += 1;
            }
            let Some(q) = places.get(k) else { break };
            if g.id == 0 || begin < q.0 as u32 || begin + g.len > q.1 as u32 {
                continue;
            }
            let Some(c) = path(x, g.id) else { continue };
            let Some(r) = x.at_path_mut(&c[..c.len() - 1]).filter(|r| done.insert(r.id)) else { continue };
            self.rpr(r, &[]);
            if let Some(k) = r.child_mut("rPr") {
                self.character(k, &look.letters);
            }
        }
    }
    /// The paragraph style wins: out with whatever was covering it.
    pub(super) fn put_style(&mut self, x: &mut Elem, style: &str) {
        if x.child("pPr").is_none() {
            let q = self.e("pPr", &[]);
            x.children.insert(0, Child::E(q));
        }
        let k = self.e("pStyle", &[("val", style)]);
        if let Some(q) = x.child_mut("pPr") {
            for n in ["pStyle", "numPr", "spacing", "ind", "jc", "outlineLvl", "rPr"] {
                q.remove(n);
            }
            insert(q, k, PPR_ORDER);
        }
        for r in x.elems_mut().filter(|r| r.is("r")) {
            if let Some(k) = r.child_mut("rPr") {
                for n in ["rFonts", "sz", "szCs", "color", "b", "bCs"] {
                    k.remove(n);
                }
            }
        }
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
    #[test]
    fn replaces_the_look() {
        let mut e = Editor::blank();
        let s = e.start();
        e.write((s, s), "un gato y otro gato", &[]).unwrap();
        let s = (e.start(), e.start());
        let p = s.0.p;
        let bold = Format { bold: Some(true), ..Default::default() };
        // Only the look, everywhere; then only one.
        e.new_format = Format { color: Some(0xC00000), size: Some(20.), ..bold.clone() };
        assert_eq!(e.replace("gato", "", None, s).unwrap().0, 2);
        assert_eq!(e.logical(p), "un gato y otro gato");
        assert_eq!(e.format_ranges(&e.new_format.clone())[&p], [(3, 7), (15, 19)]);
        e.new_format = Format { italic: Some(true), ..Default::default() };
        let (n, z) = e.replace("gato", "", Some(TextPos { p, i: 15 }), s).unwrap();
        assert_eq!((n, z.1.i), (1, 19));
        assert_eq!(e.format_ranges(&e.new_format.clone())[&p], [(15, 19)]);
        // Nothing written to look for: what is bold, and its text too.
        e.format = Format { italic: Some(false), ..bold.clone() };
        e.new_format = Format { bold: Some(false), ..Default::default() };
        assert_eq!(e.replace("", "perro", None, s).unwrap().0, 1);
        assert_eq!(e.logical(p), "un perro y otro gato");
        assert_eq!(e.format_ranges(&bold)[&p], [(16, 20)]);
        // A style goes to the paragraph, and all of it is one step.
        e.format = Format::default();
        e.new_format = Format { style: Some("+heading 1".into()), underline: Some(true), ..Default::default() };
        e.replace("otro", "", None, s).unwrap();
        assert!(e.paragraph(p).unwrap().prop.outline.is_some());
        e.undo(false).unwrap();
        assert!(e.paragraph(p).unwrap().prop.outline.is_none());
        // Recording changes, the new text comes with it.
        e.doc.track_changes = true;
        e.new_format = Format { italic: Some(true), ..Default::default() };
        e.replace("perro", "pez", None, s).unwrap();
        e.resolve_all_changes(s, true).unwrap();
        assert_eq!((e.logical(p).as_str(), &e.format_ranges(&e.new_format.clone())[&p][..]), ("un pez y otro gato", &[(3, 6), (14, 18)][..]));
    }
}
