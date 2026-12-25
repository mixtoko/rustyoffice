//! The cover: a first page with the title, the subtitle, the author and the date, laid out in one of a few
//! ways. It is a control as those of Word, which finds it as its own, and holds nothing but paragraphs.
use super::*;

/// The gallery that Word keeps the covers in.
const GALLERY: &str = "Cover Pages";
/// Said by a cover for which the header of the first page was hidden, to show it again without it.
const HID: &str = "header-hidden";
/// The ways to lay it out, by the name that is shown.
pub const COVERS: [&str; 5] = ["Sencilla", "Banda", "Lateral", "Entre líneas", "Titular"];
/// What it says: title, subtitle, author and date. Those that are empty are left out.
pub type CoverText = [String; 4];

/// How a line of the cover looks.
struct Line {
    /// Of the height of the text, in thousandths, that is left above.
    above: u32,
    /// In half points.
    size: u32,
    bold: bool,
    /// The colour of the theme, and how dark it is made.
    color: &'static str,
    side: &'static str,
    /// Its borders and what fills it.
    around: &'static str,
}
const NONE: &str = "";
const BAND: &str = "<w:pBdr><w:top @ w:sz=\"4\" w:space=\"14\"/><w:left @ w:sz=\"4\" w:space=\"10\"/><w:bottom @ w:sz=\"4\" w:space=\"14\"/><w:right @ w:sz=\"4\" w:space=\"10\"/></w:pBdr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"#\" w:themeFill=\"accent1\"/>";
const SIDE: &str = "<w:pBdr><w:left @ w:sz=\"96\" w:space=\"18\"/></w:pBdr>";
const OVER: &str = "<w:pBdr><w:top @ w:sz=\"24\" w:space=\"12\"/></w:pBdr>";
const UNDER: &str = "<w:pBdr><w:bottom @ w:sz=\"24\" w:space=\"12\"/></w:pBdr>";

fn lines(k: usize) -> [Line; 4] {
    let l = |above, size, bold, color, side, around| Line { above, size, bold, color, side, around };
    match k {
        1 => [l(250, 64, true, "background1", "left", BAND), l(0, 32, false, "background1", "left", BAND), l(300, 26, true, "text2", "left", NONE), l(0, 22, false, "text2", "left", NONE)],
        2 => [l(200, 72, true, "text2", "left", SIDE), l(0, 32, false, "accent1", "left", SIDE), l(0, 26, true, "text2", "left", SIDE), l(0, 22, false, "text2", "left", SIDE)],
        3 => [l(260, 60, false, "accent1", "center", OVER), l(0, 30, false, "text2", "center", UNDER), l(20, 26, false, "text2", "center", NONE), l(0, 22, false, "text2", "center", NONE)],
        4 => [l(0, 96, true, "accent1", "left", NONE), l(0, 36, false, "text2", "left", NONE), l(380, 28, true, "text2", "right", NONE), l(0, 24, false, "text2", "right", NONE)],
        _ => [l(300, 64, false, "text1", "center", NONE), l(0, 32, false, "text2", "center", NONE), l(280, 26, false, "text1", "center", NONE), l(0, 22, false, "text1", "center", NONE)],
    }
}

fn hid_the_header(cover: &Elem) -> bool {
    cover.child("sdtPr").and_then(|p| p.child("tag")?.attr("val")).as_deref() == Some(HID)
}

impl Editor {
    /// The control of the cover, among the children of the body.
    fn cover(&self) -> Option<(usize, &Elem)> {
        let body = self.tree.root.child("body")?;
        body.children.iter().enumerate().find_map(|(i, h)| {
            let Child::E(x) = h else { return None };
            let g = x.is("sdt").then(|| x.child("sdtPr")?.child("docPartObj")?.child("docPartGallery")?.attr("val")).flatten();
            (g.as_deref() == Some(GALLERY)).then_some((i, x))
        })
    }
    pub fn has_cover(&self) -> bool {
        self.cover().is_some()
    }
    /// What the cover says. Which line is which is only known when none is missing: otherwise, just
    /// the title.
    pub fn cover_text(&self) -> Option<CoverText> {
        let (_, x) = self.cover()?;
        let shown = self.shown();
        let mut v = vec![];
        x.walk(&mut |p| if p.is("p") { v.extend(shown.get(&p.id).map(|p| p.text().trim().to_string()).filter(|t| !t.is_empty())) });
        let whole = v.len() == 4;
        let mut v = v.into_iter();
        Some(std::array::from_fn(|k| if whole || k == 0 { v.next().unwrap_or_default() } else { String::new() }))
    }
    /// Puts a cover before everything else, in the place of the one that there was. The headers and
    /// footers of the document are not seen in it.
    pub fn put_cover(&mut self, sel: Selection, k: usize, text: &CoverText) -> R<Selection> {
        if text.iter().all(|t| t.trim().is_empty()) {
            return Err("escribe al menos el título".into());
        }
        let theme = self.theme();
        let body = self.tree.root.child("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let first = self.first_section();
        let with_stories = self.doc.sections.first().is_some_and(|s| !s.title_page && (s.headers[0].is_some() || s.footers[0].is_some()));
        let high = self.doc.sections.first().map_or(700., |s| (s.height - s.margin[0] - s.margin[2]).clamp(100., 5000.));
        let v = self.cover_lines(k, text, high, &theme);
        let hid = with_stories || self.cover().is_some_and(|c| hid_the_header(c.1));
        self.as_one(|e| {
            if with_stories {
                e.title_page((first, first), true)?;
            }
            e.step(sel, false, |e| {
                let mut v = v;
                if e.doc.track_changes {
                    e.mark_pasted(&mut v, false);
                }
                let mut x = e.index_control(GALLERY, v);
                if let Some(pr) = x.child_mut("sdtPr").filter(|_| hid) {
                    pr.children.insert(0, Child::E(e.e("tag", &[("val", HID)])));
                }
                let (i, n) = e.cover().map_or((0, 0), |c| (c.0, 1));
                if n > 0 && e.doc.track_changes {
                    e.put_struck(body, i, n, vec![x]);
                } else {
                    e.subst(body, i, n, vec![Child::E(x)]);
                }
                Ok(sel)
            })
            .map(|s| e.valid(s))
        })
    }
    /// Takes the cover away, with what has been written in it.
    pub fn remove_cover(&mut self, sel: Selection) -> R<Selection> {
        let body = self.tree.root.child("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let Some((i, x)) = self.cover() else { return Err("el documento no tiene portada".into()) };
        let mut inside = 0;
        x.walk(&mut |y| inside += usize::from(y.is("p") && self.order.contains_key(&y.id)));
        let alone = inside >= self.ids.len();
        let said = |v: &crate::Story| v.as_ref().is_some_and(|v| { let mut some = false; crate::paragraphs(v, &mut |p| some |= !p.text().trim().is_empty()); some });
        // What was written since for the first page stays there.
        let shown_again = !self.doc.track_changes && hid_the_header(x) && self.doc.sections.first().is_some_and(|s| !said(&s.headers[1]) && !said(&s.footers[1]));
        self.as_one(|e| {
            let s = e.step(sel, false, |e| {
                if e.doc.track_changes {
                    e.put_struck(body, i, 1, vec![]);
                } else {
                    let rest = if alone { vec![Child::E(e.e("p", &[]))] } else { vec![] };
                    e.subst(body, i, 1, rest);
                }
                Ok(sel)
            })?;
            if shown_again {
                let first = e.first_section();
                e.title_page((first, first), false)?;
            }
            Ok(e.valid(s))
        })
    }
    fn cover_lines(&mut self, k: usize, text: &CoverText, high: f32, theme: &ooxml::theme::Theme) -> Vec<Elem> {
        let hex = |c: &str| format!("{:06X}", theme.by_name(c).unwrap_or(0));
        let themed = self.q.relationships(&self.part).values().any(|r| r.kind == "theme");
        let line = format!("w:val=\"single\" w:color=\"{}\" w:themeColor=\"accent1\"", hex("accent1"));
        // What is left above a line that is missing goes to the next one.
        let (mut above, mut out) = (0, vec![]);
        for (i, (l, t)) in lines(k).into_iter().zip(text).enumerate() {
            above += l.above;
            let t: String = t.trim().chars().filter(|c| !c.is_control()).take(500).collect();
            if t.is_empty() {
                continue;
            }
            let around = l.around.replace('@', &line).replace('#', &hex("accent1"));
            // In twips, and with some room for a title of several lines.
            let before = (above as f32 / 1000. * high * 20.) as u32;
            let (font, bold) = (if i < 2 { "major" } else { "minor" }, if l.bold { "<w:b/><w:bCs/>" } else { "" });
            let name = if i < 2 { &theme.major } else { &theme.minor };
            let name = ooxml::tree::escape(name);
            // Without a theme, as those of LibreOffice, it goes in the letters of the document.
            let letters = if themed { format!("<w:rFonts w:ascii=\"{name}\" w:hAnsi=\"{name}\" w:asciiTheme=\"{font}HAnsi\" w:hAnsiTheme=\"{font}HAnsi\"/>") } else { String::new() };
            // Its borders are outside of the text: they are kept within the margins.
            let (left, right) = if l.around == BAND { (210, 210) } else if l.around == SIDE { (600, 0) } else { (0, 0) };
            let x = self.xml(&format!(
                "<w:p><w:pPr>{around}<w:spacing w:before=\"{before}\" w:after=\"{}\" w:line=\"240\" w:lineRule=\"auto\"/><w:ind w:left=\"{left}\" w:right=\"{right}\" w:firstLine=\"0\"/><w:jc w:val=\"{}\"/></w:pPr><w:r><w:rPr>{letters}{bold}<w:color w:val=\"{}\" w:themeColor=\"{}\"/><w:sz w:val=\"{}\"/><w:szCs w:val=\"{}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                if around.is_empty() { 120 } else { 0 }, l.side, hex(l.color), l.color, l.size, l.size, ooxml::tree::escape(&t)
            ));
            out.push(x);
            above = 0;
        }
        out.push(self.xml("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr><w:r><w:br w:type=\"page\"/></w:r></w:p>"));
        out
    }
    /// A page with nothing between what is before the cursor and what is after.
    pub fn blank_page(&mut self, sel: Selection) -> R<Selection> {
        self.as_one(|e| {
            let s = e.page_break(sel)?;
            e.page_break(s)
        })
    }
}

#[cfg(test)]
#[path = "cover_tests.rs"]
mod tests;
