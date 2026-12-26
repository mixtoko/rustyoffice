//! How the text is seen on the screen when it is not as on paper: with the codes of its fields, or
//! as wide as the window. It is never a change: there is nothing to undo or to save.
use super::*;
use crate::{Code, Codes, Screen, Section, Start};

/// Marks of an index, of a table of contents or of authorities: Word gives them as hidden text.
const HIDDEN_MARKS: [&str; 4] = ["XE", "TC", "TA", "RD"];
/// The most fields one inside another, and what is shown of a code.
const DEEP: usize = 20;
const LONGEST: usize = 1_000;
/// White space at each side of the text, and more with line numbers.
const SIDES: (f32, f32) = (18., 40.);

struct Open {
    code: String,
    result: bool,
    from: u32,
}
/// The fields that are open where one paragraph ends and the next one begins.
#[derive(Default)]
struct Scan {
    open: Vec<Open>,
    at: u32,
    found: Vec<Code>,
}
impl Scan {
    fn begin(&mut self, from: u32) {
        self.open.push(Open { code: String::new(), result: false, from });
    }
    fn end(&mut self) {
        let Some(o) = self.open.pop() else { return };
        match self.open.last_mut() {
            // In the result of another, it goes with it; in its code, it is part of it.
            Some(on) if on.result => {}
            Some(on) if on.code.len() < LONGEST => on.code.push_str(&braces(&o.code)),
            Some(_) => {}
            None => self.add(&o),
        }
    }
    fn add(&mut self, o: &Open) {
        let word = o.code.split_whitespace().next().unwrap_or("");
        if o.from == u32::MAX {
            self.found.push(Code { from: 0, until: self.at, text: "".into() });
        } else if o.from < self.at || !HIDDEN_MARKS.iter().any(|m| word.eq_ignore_ascii_case(m)) {
            self.found.push(Code { from: o.from, until: self.at, text: braces(&o.code).into() });
        }
    }
    fn go(&mut self, x: &Elem, ends: &HashMap<u32, u32>, deleted: bool) {
        for y in x.elems() {
            let before = self.at;
            if let Some(e) = ends.get(&y.id) {
                self.at = self.at.max(*e);
            }
            match y.local() {
                "pPr" | "rPr" | "txbxContent" => {}
                "del" | "moveFrom" => self.go(y, ends, true),
                "fldChar" if !deleted => match y.attr("fldCharType").as_deref() {
                    Some("begin") if self.open.len() < DEEP => self.begin(before),
                    Some("separate") => self.open.last_mut().into_iter().for_each(|o| o.result = true),
                    Some("end") => self.end(),
                    _ => {}
                },
                "instrText" if !deleted => {
                    if let Some(o) = self.open.last_mut().filter(|o| !o.result && o.code.len() < LONGEST) {
                        o.code.push_str(&y.text());
                    }
                }
                "fldSimple" if !deleted && self.open.len() < DEEP => {
                    self.begin(before);
                    if let Some(o) = self.open.last_mut() {
                        (o.code, o.result) = (y.attr("instr").unwrap_or_default(), true);
                    }
                    let depth = self.open.len();
                    self.go(y, ends, false);
                    self.open.truncate(depth);
                    self.end();
                }
                _ => self.go(y, ends, deleted),
            }
        }
    }
    /// The codes of a paragraph, and whether none of it is seen: it is all inside the result of a
    /// field of the ones before.
    fn paragraph(&mut self, x: &Elem, f: &[Font]) -> (Vec<Code>, bool) {
        let ends = runs(f).filter(|(_, x)| x.id != 0).map(|(a, x)| (x.id, a + x.len)).collect();
        self.at = 0;
        // Those from before show nothing here.
        self.open.iter_mut().for_each(|o| o.from = u32::MAX);
        self.go(x, &ends, false);
        self.at = len(f);
        let whole = self.open.first().is_some_and(|o| o.from == u32::MAX);
        if let Some(o) = (!whole).then(|| self.open.first().map(|o| Open { code: o.code.clone(), ..*o })).flatten() {
            self.add(&o);
        }
        (std::mem::take(&mut self.found), whole)
    }
}
fn braces(code: &str) -> String {
    let code: String = code.chars().take(LONGEST).map(|c| if c.is_control() { ' ' } else { c }).collect();
    format!("{{ {} }}", code.trim())
}
fn has_fields(x: &Elem) -> bool {
    let mut on = false;
    x.walk(&mut |y| on |= y.is("fldChar") || y.is("fldSimple"));
    on
}

impl Editor {
    /// The codes of the fields are seen in place of what they show.
    pub fn see_codes(&mut self, on: bool) {
        if on != self.doc.screen.as_ref().is_some_and(|s| s.codes.is_some()) {
            let mut s = self.doc.screen.as_deref().cloned().unwrap_or_default();
            s.codes = on.then(Codes::default);
            self.see(s);
        }
    }
    /// The text goes one line after another as wide as this, in points, without pages.
    pub fn see_as_web(&mut self, width: Option<f32>) {
        if width != self.doc.screen.as_ref().and_then(|s| s.width) {
            let mut s = self.doc.screen.as_deref().cloned().unwrap_or_default();
            s.width = width;
            self.see(s);
        }
    }
    fn see(&mut self, s: Screen) {
        self.doc.screen = (s.codes.is_some() || s.width.is_some()).then(|| s.into());
        self.refresh_screen(None);
        self.change = Change::All;
    }
    /// After reading the text again: all of it, or only a paragraph.
    pub(super) fn refresh_screen(&mut self, only: Option<u32>) {
        let Some(mut s) = self.doc.screen.take() else { return };
        // The thread that lays out the rest may have it too.
        let x = std::sync::Arc::make_mut(&mut s);
        x.sections = without_pages(&self.doc, x.width);
        if let Some(c) = &mut x.codes {
            if !only.is_some_and(|p| self.codes_in(p, c)) {
                *c = self.all_codes();
            }
        }
        self.doc.screen = Some(s);
    }
    /// Those of a paragraph, if nothing of it goes on in others.
    fn codes_in(&self, p: u32, c: &mut Codes) -> bool {
        if c.spanning.contains(&p) {
            return false;
        }
        let Ok((_, _, x)) = self.place(p) else { return false };
        let mut z = Scan::default();
        let (v, _) = z.paragraph(&x, &self.fonts(p));
        if v.is_empty() {
            c.of.remove(&p);
        } else {
            c.of.insert(p, v);
        }
        z.open.is_empty()
    }
    fn all_codes(&self) -> Codes {
        fn go(e: &Editor, x: &Elem, z: &mut Scan, c: &mut Codes) {
            for y in x.elems() {
                if !y.is("p") {
                    go(e, y, z, c);
                    continue;
                }
                let before = !z.open.is_empty();
                if before || has_fields(y) {
                    let (v, whole) = z.paragraph(y, &e.fonts(y.id));
                    if before || !z.open.is_empty() {
                        c.spanning.insert(y.id);
                    }
                    if whole {
                        c.hidden.insert(y.id);
                    } else if !v.is_empty() {
                        c.of.insert(y.id, v);
                    }
                }
                // What is written in its shapes.
                go(e, y, &mut Scan::default(), c);
            }
        }
        let mut c = Codes::default();
        go(self, &self.tree.root, &mut Scan::default(), &mut c);
        for o in &self.others {
            go(self, &o.tree.root, &mut Scan::default(), &mut c);
        }
        c
    }
}
fn without_pages(d: &Document, width: Option<f32>) -> Vec<Section> {
    width.map_or(vec![], |w| d.sections.iter().map(|s| web(s, w)).collect())
}
impl Document {
    /// The same without an editor, for the sections there are now.
    pub fn as_web(&mut self, width: f32) {
        self.screen = Some(Screen { codes: None, width: Some(width), sections: without_pages(self, Some(width)) }.into());
    }
}
/// The look of a section without pages. What is laid out is cut every so often, to make again only
/// a part of it when something changes; the cuts are not seen.
fn web(s: &Section, width: f32) -> Section {
    let left = if s.line_numbers.is_some() { SIDES.1 } else { SIDES.0 };
    Section {
        start: Start::Continuous,
        width: width.max(left + 80.),
        height: (s.height - s.margin[0] - s.margin[2]).max(400.),
        margin: [0., SIDES.0, 0., left],
        page_num_start: s.page_num_start,
        page_num_format: s.page_num_format.clone(),
        rtl: s.rtl,
        line_numbers: s.line_numbers,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::edit_tests::editor_with as editor;
    use super::*;

    fn mark(k: &str) -> String {
        format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>")
    }
    fn code(t: &str) -> String {
        format!("<w:r><w:instrText xml:space=\"preserve\">{t}</w:instrText></w:r>")
    }
    fn text(t: &str) -> String {
        format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>")
    }
    fn seen(e: &Editor) -> Vec<Vec<(u32, u32, String)>> {
        e.ids.iter().map(|p| e.doc.codes(*p).iter().map(|c| (c.from, c.until, c.text.to_string())).collect()).collect()
    }
    fn hidden(e: &Editor) -> Vec<bool> {
        e.doc.sections[0].blocks.iter().map(|b| e.doc.is_unseen(b)).collect()
    }

    #[test]
    fn codes_of_a_paragraph() {
        let [b, s, x] = ["begin", "separate", "end"].map(mark);
        let nested = format!("{b}{}{b}{}{s}{}{x}{}{s}{}{x}", code(" IF "), code(" PAGE "), text("9"), code(" = 1 "), text("yes"));
        let body = format!("<w:p>{}{b}{}{s}{}{x}{}</w:p><w:p>{nested}<w:fldSimple w:instr=\" TITLE \">{}</w:fldSimple></w:p><w:p>{}{b}{}{x}{b}{}{x}</w:p>", text("a "), code(" REF x "), text("one"), text(" b"), text("old"), text("c"), code(" XE \"w\" "), code(" SET k 1 "));
        let mut e = editor(&body);
        let bytes = e.bytes().unwrap();
        e.see_codes(true);
        let v = seen(&e);
        assert_eq!(v[0], [(2, 5, "{ REF x }".to_string())]);
        assert_eq!(v[1].iter().map(|c| &*c.2).collect::<Vec<_>>(), ["{ IF { PAGE } = 1 }", "{ TITLE }"]);
        assert_eq!(v[2], [(1, 1, "{ SET k 1 }".to_string())]);
        // Typed before one, only that paragraph is read again; undone, it is back.
        let at = TextPos { p: e.ids[0], i: 1 };
        e.write((at, at), "zz", &[]).unwrap();
        assert_eq!(seen(&e)[0], [(4, 7, "{ REF x }".to_string())]);
        assert_eq!(seen(&e)[1..], v[1..]);
        e.undo(false).unwrap();
        assert_eq!(seen(&e), v);
        // It is not a change, and nothing is left of it.
        e.see_codes(false);
        assert!(e.doc.screen.is_none() && e.bytes().unwrap() == bytes);
    }
    #[test]
    fn a_field_of_several_paragraphs() {
        let [b, s, x] = ["begin", "separate", "end"].map(mark);
        let body = format!("<w:p>{b}{}{s}{b}{}{s}{}{x}</w:p><w:p>{}</w:p><w:p>{}{x}{}</w:p><w:p>{}</w:p>", code(" TOC \\o "), code(" PAGEREF a "), text("One 1"), text("Two 2"), text("Three 3"), text(" after"), text("end"));
        let mut e = editor(&body);
        e.see_codes(true);
        assert_eq!(hidden(&e), [false, true, false, false]);
        let v = seen(&e);
        assert_eq!((&v[0][..], &v[2][..]), (&[(0, 5, "{ TOC \\o }".to_string())][..], &[(0, 7, String::new())][..]));
        // A change in one of them does not lose the others.
        let at = TextPos { p: e.ids[2], i: 10 };
        e.write((at, at), "z", &[]).unwrap();
        assert_eq!((seen(&e), hidden(&e)), (v, vec![false, true, false, false]));
    }
}
