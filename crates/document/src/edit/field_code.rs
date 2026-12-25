//! The code of a field, to see it and to change it by hand (Alt+F9 in Word).
use super::references::{field_text, instruction, result_span};
use super::*;
use crate::fields::FieldData;

/// What is read of a code is as much as this.
const MAX_CODE: usize = 1_800;

/// A field of a paragraph: which one it is there, its code, and what it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldCode {
    pub p: u32,
    pub nth: usize,
    pub code: String,
    pub shows: String,
    /// It has others inside, or goes on in other paragraphs: it is only seen.
    pub fixed: bool,
}

fn fixed(x: &Elem, c: &Field) -> bool {
    let inner = c.inside.iter().filter_map(|i| x.find(*i)).filter(|y| y.is("fldSimple") || y.is("fldChar") && y.attr("fldCharType").as_deref() == Some("begin")).count();
    c.begin.is_none() || c.end.is_none() || inner != 1
}

impl Editor {
    /// The field at the cursor, or the first one of what is selected.
    pub fn field_code(&self, sel: Selection) -> Option<FieldCode> {
        let (a, b) = self.normalized(sel);
        let (_, _, x) = self.place(a.p).ok()?;
        let f = self.fonts(a.p);
        let end = if a.p == b.p { b.i } else { u32::MAX };
        // At the edge of two, the one that starts there.
        let found = fields(&x).into_iter().enumerate().filter_map(|(n, c)| {
            let (from, until) = result_span(&f, &c)?;
            (from <= end && until >= a.i).then_some((n, c, from, until))
        });
        let (nth, c, ..) = found.min_by_key(|k| (k.3 == a.i && k.2 < a.i, k.2))?;
        let mut shows = String::new();
        field_text(&x, &c, &mut shows);
        let code = instruction(&x, &c).trim().to_string();
        let fixed = fixed(&x, &c) || code.is_empty() || code.len() > MAX_CODE;
        Some(FieldCode { p: a.p, nth, code, shows, fixed })
    }
    /// Writes the code of a field again, and what it shows with it if that is known here.
    pub fn set_field_code(&mut self, sel: Selection, at: &FieldCode, code: &str, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        let code: String = code.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let code = code.trim();
        let code = code.strip_prefix('{').and_then(|c| c.strip_suffix('}')).unwrap_or(code).trim();
        if code.is_empty() {
            return Err("escribe el código del campo".into());
        }
        if code.len() > MAX_CODE {
            return Err("el texto es demasiado largo".into());
        }
        if code == at.code {
            return Ok(sel);
        }
        let new = format!(" {code} ");
        self.step(sel, false, |e| {
            let (pp, k, mut x) = e.place(at.p)?;
            let v = fields(&x);
            let c = v.get(at.nth).filter(|c| instruction(&x, c).trim() == at.code && !fixed(&x, c)).ok_or("aquí no hay ningún campo")?;
            let mut first = true;
            if c.simple {
                let f = c.begin.and_then(|id| x.find_mut(id)).ok_or("aquí no hay ningún campo")?;
                let name = match f.prefix() {
                    "" => "instr".to_string(),
                    pre => format!("{pre}:instr"),
                };
                f.set_attr(&name, &new);
            } else {
                for id in &c.marks {
                    if let Some(t) = x.find_mut(*id).filter(|t| t.is("instrText")) {
                        t.set_text(if first { &new } else { "" });
                        t.set_attr("xml:space", "preserve");
                        first = false;
                    }
                }
            }
            e.set_paragraph(pp, k, x);
            let d = FieldData { custom: e.custom_data().into(), ..e.doc.field_data.clone() };
            let lang = e.language_at(TextPos { p: at.p, i: 0 }).unwrap_or_default();
            let mut nth = 0;
            e.refresh_fields(at.p, &mut 0, &mut |e, i| {
                nth += 1;
                if nth != at.nth + 1 {
                    return None;
                }
                let live = crate::fields::parse(i).map(|kind| crate::fields::Field { kind, cached: at.shows.clone(), case: crate::fields::case_of(i) });
                live.map(|f| f.value(&d, &lang)).or_else(|| e.reference_now(at.p, i, page))
            })?;
            Ok(sel)
        })
        .map(|s| self.valid(s))
    }
}

#[cfg(test)]
mod tests {
    use super::super::edit_tests::editor_with as editor;
    use super::*;

    fn xml(e: &mut Editor) -> String {
        let b = e.bytes().unwrap();
        String::from_utf8(Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap()
    }
    fn sel(p: u32, i: u32) -> Selection {
        (TextPos { p, i }, TextPos { p, i })
    }

    /// Both ways of writing a field, seen, changed, saved and undone.
    #[test]
    fn a_code_is_changed() {
        let complex = "<w:p><w:r><w:t>a </w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> DATE </w:instrText></w:r><w:r><w:instrText>\\@ \"yyyy\" </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>2020</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r><w:fldSimple w:instr=\" TITLE \"><w:r><w:t>old</w:t></w:r></w:fldSimple></w:p>";
        let mut e = editor(complex);
        let p = e.start().p;
        let c = e.field_code(sel(p, 2)).unwrap();
        assert_eq!((c.code.as_str(), c.nth, c.fixed), ("DATE \\@ \"yyyy\"", 0, false));
        assert!(e.field_code(sel(p, 0)).is_none());
        let before = xml(&mut e);
        // The same code changes nothing.
        e.set_field_code(sel(p, 2), &c, "DATE \\@ \"yyyy\"", &|_| None).unwrap();
        assert_eq!(xml(&mut e), before);
        assert!(e.set_field_code(sel(p, 2), &c, " {} ", &|_| None).is_err());
        e.set_field_code(sel(p, 2), &c, "{ DATE \\@ \"MM\" }", &|_| None).unwrap();
        assert!(xml(&mut e).contains("> DATE \\@ &quot;MM&quot; </w:instrText>"), "{}", xml(&mut e));
        assert!(!xml(&mut e).contains("2020"));
        let end = e.len(p);
        let t = e.field_code(sel(p, end)).unwrap();
        assert_eq!((t.code.as_str(), t.nth), ("TITLE", 1));
        e.set_field_code(sel(p, end), &t, "AUTHOR", &|_| None).unwrap();
        assert!(xml(&mut e).contains("w:instr=\" AUTHOR \""), "{}", xml(&mut e));
        // One that has changed since it was seen is left alone.
        assert!(e.set_field_code(sel(p, end), &t, "SUBJECT", &|_| None).is_err());
        e.undo(false);
        e.undo(false);
        assert_eq!(xml(&mut e), before);
    }
    /// One with others inside is only seen.
    #[test]
    fn a_nested_one_is_only_seen() {
        let mark = |k: &str| format!("<w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r>");
        let code = |t: &str| format!("<w:r><w:instrText xml:space=\"preserve\">{t}</w:instrText></w:r>");
        let text = |t: &str| format!("<w:r><w:t>{t}</w:t></w:r>");
        let e = editor(&["<w:p>", &mark("begin"), &code(" IF "), &mark("begin"), &code(" PAGE "), &mark("separate"), &text("1"), &mark("end"), &code(" = 1 \"a\" \"b\" "), &mark("separate"), &text("a"), &mark("end"), "</w:p>"].concat());
        let p = e.start().p;
        assert!(e.field_code(sel(p, 1)).unwrap().fixed);
    }
}
