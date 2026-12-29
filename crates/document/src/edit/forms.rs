//! Form fields: content controls (`w:sdt`) and the old fields with `w:ffData`. Finding them,
//! filling them in, typing inside the text ones, and creating the basic ones.
use super::comments::put_at;
use super::*;
use crate::compare::{controls, resolve::undelete};
use crate::fields::format_date;
use crate::merge::Case;

pub(super) const PROTECTED: &str = "el documento está protegido: solo se pueden rellenar sus campos";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
/// Order of the properties of a content control.
pub(crate) const SDT_ORDER: &[&str] = &["rPr", "alias", "tag", "id", "lock", "placeholder", "temporary", "showingPlcHdr", "dataBinding", "checkbox", "comboBox", "date", "dropDownList", "text", "richText"];
const MAX_ITEMS: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub enum FormKind {
    Text,
    /// Text with any format, that behaves like the rest of the document.
    Rich,
    Check(bool),
    /// With `free`, something that is not in the list can also be typed.
    List { items: Vec<String>, free: bool },
    /// Its picture, such as `dd/MM/yyyy`, and language.
    Date { picture: String, language: String },
}
#[derive(Clone, Debug, PartialEq)]
pub struct FormField {
    /// Element of the field.
    pub id: u32,
    pub name: String,
    pub kind: FormKind,
    /// Its text, or the part of it in one paragraph.
    pub start: TextPos,
    pub end: TextPos,
    /// It shows what to write in it, and not a value.
    pub hint: bool,
    pub locked: bool,
    /// One of the old ones, with fewer options.
    pub legacy: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum FormValue {
    Text(String),
    Check(bool),
    Item(usize),
    /// Days since 1970.
    Date(i64),
}

impl FormKind {
    /// Its text can be written by hand.
    pub fn typed(&self) -> bool {
        matches!(self, FormKind::Text | FormKind::Rich | FormKind::List { free: true, .. })
    }
}

pub(crate) fn on(e: Option<&Elem>, missing: bool) -> bool {
    e.map_or(missing, |x| !matches!(x.attr("val").as_deref(), Some("0" | "false" | "off")))
}
fn val(e: &Elem, k: &str) -> Option<String> {
    e.child(k)?.attr("val")
}
/// The visible text of an item.
fn item(x: &Elem) -> String {
    x.attr("displayText").filter(|s| !s.is_empty()).or_else(|| x.attr("value")).or_else(|| x.attr("val")).unwrap_or_default()
}
/// The glyph of a state of a checkbox, as it says or as Word does.
pub(crate) fn glyph(c: &Elem, checked: bool) -> String {
    let own = c.child(if checked { "checkedState" } else { "uncheckedState" }).and_then(|s| s.attr("val")).and_then(|v| u32::from_str_radix(&v, 16).ok()).and_then(char::from_u32).filter(|c| !c.is_control());
    own.unwrap_or(if checked { '☒' } else { '☐' }).to_string()
}
fn one_line(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(5000).collect()
}
/// Deletes every run and puts one in the place of the first.
fn only_run(e: &mut Elem, run: &mut Option<Elem>) {
    let mut i = 0;
    while i < e.children.len() {
        let gone = match &mut e.children[i] {
            Child::E(x) if x.is("r") => true,
            Child::E(x) if !matches!(x.local(), "pPr" | "sdtPr") => {
                only_run(x, run);
                matches!(x.local(), "hyperlink" | "ins" | "del" | "moveFrom" | "moveTo" | "smartTag") && x.elems().next().is_none()
            }
            _ => false,
        };
        if gone {
            match run.take() {
                Some(r) => e.children[i] = Child::E(r),
                None => {
                    e.children.remove(i);
                    continue;
                }
            }
        }
        i += 1;
    }
}

/// The value of a field, a control or the beginning of an old one, cannot be changed.
fn is_locked(e: &Elem) -> bool {
    match e.child("ffData") {
        Some(d) => !on(d.child("enabled"), true),
        None => matches!(e.child("sdtPr").and_then(|p| val(p, "lock")).as_deref(), Some("contentLocked" | "sdtContentLocked")),
    }
}
/// Its value can be put in the place of all it has: one paragraph at most, without other
/// fields, tables or text boxes, which would be lost.
fn is_simple(e: &Elem) -> bool {
    let (mut paragraphs, mut simple) = (0, true);
    if let Some(c) = e.child("sdtContent") {
        c.walk(&mut |x| {
            paragraphs += x.is("p") as usize;
            simple &= !matches!(x.local(), "sdt" | "ffData" | "tbl" | "txbxContent" | "altChunk");
        });
    }
    simple && paragraphs <= 1
}

/// A field that only holds a value (a text, a date, a list, a box) has no room for an object, which
/// goes next to it: the element, the place in it and the position in the text.
pub(super) fn beside_value(x: &Elem, f: &[Font], i: u32) -> Option<(Vec<usize>, usize, u32)> {
    let left = runs(f).find(|(a, y)| i > *a && i <= a + y.len).map_or(0, |y| y.1.form);
    let id = if left != 0 { left } else { runs(f).find(|(a, y)| *a <= i && i < a + y.len)?.1.form };
    let c = x.path(id).filter(|_| id != 0)?;
    let value = |c: &Elem| c.elems().any(|e| matches!(e.local(), "text" | "date" | "dropDownList" | "comboBox" | "checkbox"));
    x.at_path(&c)?.child("sdtPr").filter(|p| value(p))?;
    let (k, parent) = c.split_last()?;
    let end = || runs(f).filter(|(_, y)| y.form == id).map(|(a, y)| a + y.len).max().unwrap_or(i);
    Some((parent.to_vec(), k + (left != 0) as usize, if left != 0 { end() } else { i }))
}

impl Editor {
    /// Only the form fields can be changed.
    pub fn forms_only(&self) -> bool {
        self.forms_only
    }
    fn describe(&self, id: u32, start: TextPos, end: TextPos, text: &str) -> Option<FormField> {
        let e = self.root(id).find(id)?;
        let mut f = FormField { id, name: String::new(), kind: FormKind::Text, start, end, hint: false, locked: false, legacy: false };
        if e.is("fldChar") {
            let d = e.child("ffData")?;
            f.legacy = true;
            f.name = val(d, "name").unwrap_or_default();
            f.locked = is_locked(e);
            if let Some(c) = d.child("checkBox") {
                f.kind = FormKind::Check(c.child("checked").or(c.child("default")).is_some_and(|x| on(Some(x), false)));
            } else if let Some(l) = d.child("ddList") {
                f.kind = FormKind::List { items: l.elems().filter(|x| x.is("listEntry")).take(MAX_ITEMS).map(item).collect(), free: false };
            } else {
                // Five wide spaces are what Word shows in an empty one.
                f.hint = !text.is_empty() && text.chars().all(|c| c == '\u{2002}');
            }
            return Some(f);
        }
        f.kind = FormKind::Rich;
        let Some(p) = e.child("sdtPr") else { return Some(f) };
        f.name = val(p, "alias").or_else(|| val(p, "tag")).unwrap_or_default();
        f.hint = p.child("showingPlcHdr").is_some_and(|x| on(Some(x), true));
        f.locked = is_locked(e);
        if p.child("text").is_some() {
            f.kind = FormKind::Text;
        } else if let Some(c) = p.child("checkbox") {
            f.kind = FormKind::Check(c.child("checked").is_some_and(|x| on(Some(x), true)));
        } else if let Some(l) = p.child("dropDownList").or(p.child("comboBox")) {
            f.kind = FormKind::List { items: l.elems().filter(|x| x.is("listItem")).take(MAX_ITEMS).map(item).collect(), free: l.is("comboBox") };
        } else if let Some(d) = p.child("date") {
            f.kind = FormKind::Date { picture: val(d, "dateFormat").filter(|s| !s.is_empty()).unwrap_or_else(|| "dd/MM/yyyy".into()), language: val(d, "lid").unwrap_or_else(|| "es-ES".into()) };
        }
        Some(f)
    }
    /// The stretches of a paragraph in fields: field, beginning and end.
    fn form_spans(p: &Paragraph) -> Vec<(u32, u32, u32)> {
        let mut v: Vec<(u32, u32, u32)> = vec![];
        for (i, f) in runs(&p.fonts).filter(|(_, f)| f.form != 0 && !f.deleted) {
            match v.last_mut().filter(|x| x.0 == f.form && x.2 == i) {
                Some(x) => x.2 += f.len,
                None => v.push((f.form, i, i + f.len)),
            }
        }
        v
    }
    /// The stretches of every paragraph that are in fields.
    pub fn form_ranges(&self) -> HashMap<u32, Vec<(u32, u32)>> {
        let mut m = HashMap::new();
        all_paragraphs(&self.doc, &mut |p| {
            let v = Self::form_spans(p);
            if !v.is_empty() {
                m.insert(p.id, v.into_iter().map(|x| (x.1, x.2)).collect());
            }
        });
        m
    }
    /// Every form field, in no particular order, with its text: what a PDF form is made of.
    /// Only the first stretch of a field that spans several paragraphs.
    pub fn all_forms(&self) -> Vec<(FormField, String)> {
        if !self.doc.forms {
            return vec![];
        }
        let mut v = vec![];
        let mut seen = HashSet::new();
        all_paragraphs(&self.doc, &mut |p| {
            let spans = Self::form_spans(p);
            if spans.is_empty() {
                return;
            }
            let t = p.logical();
            for (id, a, b) in spans {
                if v.len() >= 5000 || !seen.insert(id) {
                    continue;
                }
                let text = t.get(a as usize..b as usize).unwrap_or("");
                if let Some(f) = self.describe(id, TextPos { p: p.id, i: a }, TextPos { p: p.id, i: b }, text) {
                    v.push((f, text.to_string()));
                }
            }
        });
        v
    }
    /// The field at a position, also at its edges.
    pub fn form_at(&self, s: TextPos) -> Option<FormField> {
        if !self.doc.forms {
            return None;
        }
        let p = self.paragraph(s.p)?;
        let v = Self::form_spans(p);
        let (id, a, b) = *v.iter().find(|x| x.1 <= s.i && s.i < x.2).or_else(|| v.iter().find(|x| x.2 == s.i))?;
        self.describe(id, TextPos { p: s.p, i: a }, TextPos { p: s.p, i: b }, p.logical().get(a as usize..b as usize)?)
    }
    /// The next field that can be filled in, or the previous one; after the last, the first.
    pub fn next_form(&self, sel: Selection, back: bool) -> Option<FormField> {
        if !self.doc.forms {
            return None;
        }
        let (s, end) = self.normalized(sel);
        let here = self.typing_form(s, s == end).map(|f| f.id);
        // Paragraph in order, beginning, end, field and paragraph.
        let mut v: Vec<(usize, u32, u32, u32, u32)> = vec![];
        all_paragraphs(&self.doc, &mut |p| {
            let Some(k) = self.order.get(&p.id) else { return };
            v.extend(Self::form_spans(p).into_iter().map(|(id, a, b)| (*k, a, b, id, p.id)));
        });
        v.light_sort();
        // Of each field, its first stretch.
        let mut seen = HashSet::new();
        v.retain(|x| seen.insert(x.3));
        let at = (*self.order.get(&s.p)?, s.i);
        let k = match (v.iter().position(|x| Some(x.3) == here), back) {
            (Some(k), false) => k + 1,
            (Some(k), true) => k + v.len() - 1,
            (None, false) => v.iter().position(|x| (x.0, x.1) >= at).unwrap_or(0),
            (None, true) => v.iter().rposition(|x| (x.0, x.1) < at).unwrap_or(v.len().max(1) - 1),
        };
        let n = v.len();
        // Finding a field in the document is slow: only the one that is given is looked at, and
        // the locked ones are gathered at once.
        let mut locked: Option<HashSet<u32>> = None;
        for j in 0..n {
            let (_, a, b, id, p) = v[if back { k + (n - 1) * j } else { k + j } % n];
            if locked.as_ref().is_some_and(|l| l.contains(&id)) {
                continue;
            }
            let t = self.paragraph(p)?.logical();
            match self.describe(id, TextPos { p, i: a }, TextPos { p, i: b }, t.get(a as usize..b as usize).unwrap_or("")) {
                Some(f) if !f.locked => return Some(f),
                _ => locked = locked.or_else(|| Some(self.locked_forms())),
            }
        }
        None
    }
    fn locked_forms(&self) -> HashSet<u32> {
        let mut v = HashSet::new();
        for r in std::iter::once(&self.tree.root).chain(self.others.iter().map(|o| &o.tree.root)) {
            r.walk(&mut |e| {
                if matches!(e.local(), "sdt" | "fldChar") && is_locked(e) {
                    v.insert(e.id);
                }
            });
        }
        v
    }
    fn fill(&mut self, sel: Selection, typed: bool, f: impl FnOnce(&mut Self) -> R<Selection>) -> R<Selection> {
        self.filling = true;
        let r = self.step(sel, typed, f);
        self.filling = false;
        r
    }
    /// What an empty field says: only some of them are written in.
    fn hint_of(&self, kind: &FormKind) -> &str {
        match kind {
            FormKind::List { free: false, .. } => &self.pick_hints[0],
            FormKind::Date { .. } => &self.pick_hints[1],
            _ => &self.form_hint,
        }
    }
    /// Gives a field its value.
    pub fn set_form(&mut self, f: &FormField, value: FormValue) -> R<Selection> {
        if f.locked {
            return Err("ese campo está bloqueado".into());
        }
        let sel = (f.start, f.end);
        let f = f.clone();
        self.fill(sel, false, |e| {
            let mut text = match (&value, &f.kind) {
                (FormValue::Text(s), _) => one_line(s),
                (FormValue::Item(i), FormKind::List { items, .. }) => items.get(*i).cloned().ok_or("esa opción no está en la lista")?,
                (FormValue::Date(d), FormKind::Date { picture, language }) => format_date(d * 86_400, picture, language),
                (FormValue::Check(_), FormKind::Check(_)) => String::new(),
                _ => return Err("ese campo es de otro tipo".into()),
            };
            if f.legacy {
                e.unrecorded |= e.doc.track_changes && !e.forms_only;
                return e.set_legacy(&f, &value, &text);
            }
            let hint = text.is_empty() && !matches!(value, FormValue::Check(_));
            if hint {
                text = e.hint_of(&f.kind).to_string();
            }
            let mut x = e.root(f.id).find(f.id).cloned().ok_or("no se encuentra el campo")?;
            if !f.hint && !is_simple(&x) {
                return Err("ese campo no se puede cambiar aquí".into());
            }
            let mut pr = match x.child("sdtPr") {
                Some(p) => p.clone(),
                None => e.e("sdtPr", &[]),
            };
            let was_hint = pr.child("showingPlcHdr").is_some();
            pr.remove("showingPlcHdr");
            // Its value was also kept in another part, which would win when opened.
            e.unlinked |= pr.remove("dataBinding");
            if hint {
                let m = e.e("showingPlcHdr", &[]);
                insert(&mut pr, m, SDT_ORDER);
            }
            let w = e.pre.clone();
            match &value {
                FormValue::Check(b) => {
                    let c = pr.child_mut("checkbox").ok_or("no se encuentra el campo")?;
                    let q = c.prefix().to_string();
                    text = glyph(c, *b);
                    let new = e.tree.new(&format!("{q}:checked"));
                    if c.child("checked").is_none() {
                        c.children.insert(0, Child::E(new));
                    }
                    if let Some(m) = c.child_mut("checked") {
                        m.set_attr(&format!("{q}:val"), if *b { "1" } else { "0" });
                    }
                }
                FormValue::Item(i) => {
                    if let Some(l) = pr.elems_mut().find(|x| matches!(x.local(), "dropDownList" | "comboBox")) {
                        let v = l.elems().filter(|x| x.is("listItem")).nth(*i).and_then(|x| x.attr("value")).unwrap_or_default();
                        l.set_attr(&format!("{w}:lastValue"), &v);
                    }
                }
                FormValue::Date(d) => {
                    if let Some(l) = pr.child_mut("date") {
                        l.set_attr(&format!("{w}:fullDate"), &format!("{}T00:00:00Z", format_date(d * 86_400, "yyyy-MM-dd", "en")));
                    }
                }
                FormValue::Text(_) => {}
            }
            // The format of what was there, or the one the control asks for.
            let mut rpr = None;
            let struck = |r: &Elem| r.child("delText").is_some();
            x.walk(&mut |r| {
                if r.is("r") && rpr.is_none() && !struck(r) {
                    rpr = Some(r.child("rPr").cloned());
                }
            });
            let mut rpr = rpr.flatten().map(|r| clean_rpr(&r));
            if was_hint {
                rpr = pr.child("rPr").cloned();
            }
            if hint {
                let mut r = rpr.unwrap_or_else(|| e.e("rPr", &[]));
                r.remove("color");
                let c = e.e("color", &[("val", "808080")]);
                insert(&mut r, c, R_ORDER);
                rpr = Some(r);
            }
            if e.doc.track_changes && !e.forms_only {
                let linked = std::mem::replace(&mut e.linked, false);
                let r = e.set_tracked(&f, x, pr, &text, rpr, hint);
                e.linked = linked || hint;
                return r;
            }
            let mut run = Some(e.run(&text, rpr.as_ref()));
            x.remove("sdtPr");
            x.children.insert(0, Child::E(pr));
            let mut c = x.child("sdtContent").cloned().unwrap_or_else(|| e.e("sdtContent", &[]));
            only_run(&mut c, &mut run);
            if let Some(r) = run {
                // There was nothing inside: it goes in its paragraph, if it has one.
                let mut p = None;
                c.walk(&mut |y| {
                    if y.is("p") && p.is_none() {
                        p = Some(y.id);
                    }
                });
                match p.and_then(|p| c.find_mut(p)) {
                    Some(p) => p.children.push(Child::E(r)),
                    None => c.children.push(Child::E(r)),
                }
            }
            x.remove("sdtContent");
            let at = x.children.iter().position(|h| matches!(h, Child::E(y) if y.is("sdtEndPr"))).unwrap_or(0) + 1;
            x.children.insert(at.min(x.children.len()), Child::E(c));
            let linked = std::mem::replace(&mut e.linked, false);
            let r = e.replace_elem(f.start.p, x);
            e.linked = linked || hint;
            r?;
            Ok((f.start, TextPos { i: f.start.i + text.len() as u32, ..f.start }))
        })
    }
    /// The same with the changes tracked: what it said is struck out, and the new value put after it.
    /// If it goes back to what was struck out, nothing has changed. `x` is the control, `pr` its
    /// new properties.
    fn set_tracked(&mut self, f: &FormField, mut x: Elem, pr: Elem, text: &str, rpr: Option<Elem>, hint: bool) -> R<Selection> {
        x.remove("sdtPr");
        x.children.insert(0, Child::E(pr));
        if f.hint {
            // Rejecting has to know that it was the hint.
            x.walk_mut(&mut |r| if r.is("r") { self.as_hint(r) });
        }
        let own = x.child("sdtPr").cloned().ok_or("no se encuentra el campo")?;
        let mut shown = text.len() as u32;
        self.replace_elem(f.start.p, x)?;
        let (pp, k, mut x) = self.place(f.start.p)?;
        let mut fresh = self.run(text, rpr.as_ref());
        if hint {
            self.as_hint(&mut fresh);
        }
        let fresh = self.as_inserted(vec![fresh]);
        let new = fresh.id;
        let holder = if x.find(f.id).is_some() { x.find_mut(f.id).and_then(|x| x.child_mut("sdtContent")) } else { Some(&mut x) };
        holder.ok_or("no se encuentra el campo")?.children.push(Child::E(fresh));
        // It is put first: a control that is left empty goes.
        let mut fonts = self.fonts(f.start.p);
        let mut at = f.end.i - self.strike_at(&mut x, &mut fonts, f.start.i, f.end.i);
        let holder = if x.find(f.id).is_some() { x.find_mut(f.id).and_then(|x| x.child_mut("sdtContent")) } else { Some(&mut x) };
        if let Some(c) = holder {
            let left: Vec<usize> = c.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(y) if !y.is("pPr"))).map(|x| x.0).collect();
            if let [d, n] = left[..] {
                let (mut said, mut back) = (String::new(), false);
                let same = matches!((&c.children[d], &c.children[n]), (Child::E(a), Child::E(b)) if a.is("del") && self.is_own(a) && b.id == new);
                if let Child::E(a) = &c.children[d] {
                    a.walk(&mut |t| if t.is("delText") { said += &t.text() });
                    // The hint of who made it may say something else.
                    back = said == text || hint && a.elems().all(|r| controls::is_hint(r, &own));
                }
                if same && back {
                    at -= said.len() as u32;
                    shown = said.len() as u32;
                    c.children.remove(n);
                    if let Child::E(a) = c.children.remove(d) {
                        let id = a.id;
                        c.children.splice(d..d, a.children.into_iter().map(|mut h| {
                            if let Child::E(r) = &mut h {
                                undelete(r);
                            }
                            h
                        }));
                        if let Some(x) = x.find_mut(f.id).filter(|_| hint) {
                            controls::settle(x, &controls::Swap::Hint(id));
                        }
                    }
                }
            }
        }
        self.set_paragraph(pp, k, x);
        let a = TextPos { i: at, ..f.start };
        Ok((a, TextPos { i: at + shown, ..a }))
    }
    fn as_hint(&mut self, r: &mut Elem) {
        self.rpr(r, &[]);
        let s = self.e("rStyle", &[("val", controls::HINT_STYLE)]);
        if let Some(q) = r.child_mut("rPr").filter(|q| q.child("rStyle").is_none()) {
            insert(q, s, R_ORDER);
        }
    }
    /// Puts an element in the place of the one with its identifier, in a paragraph or around it.
    fn replace_elem(&mut self, p: u32, new: Elem) -> R<()> {
        let (pp, i, mut x) = self.place(p)?;
        if let Some(old) = x.find_mut(new.id) {
            *old = new;
            self.set_paragraph(pp, i, x);
            return Ok(());
        }
        let root = self.root(new.id);
        let (parent, k) = (|| {
            let c = root.path(new.id)?;
            let (k, rest) = c.split_last()?;
            Some((root.at_path(rest)?.id, *k))
        })()
        .ok_or("no se encuentra el campo")?;
        self.touched.insert(p);
        self.subst(parent, k, 1, vec![Child::E(new)]);
        Ok(())
    }
    /// The field at a position, if it is an old one, and what was written in it with its format (a
    /// number, a date, capitals), which Word gives it when leaving it. Nothing if it is so already,
    /// or if it is not what the field asks for.
    pub fn form_with_format(&self, sel: Selection) -> Option<(FormField, String)> {
        if !self.forms_only {
            return None;
        }
        let f = self.typing_form(sel.0, sel.0 == sel.1).filter(|f| f.legacy && f.kind == FormKind::Text && !f.hint && !f.locked)?;
        let t = self.root(f.id).find(f.id)?.child("ffData")?.child("textInput")?;
        let format = val(t, "format").filter(|p| !p.is_empty() && p.len() <= 60)?;
        let kind = val(t, "type").unwrap_or_default();
        let text = self.logical(f.start.p).get(f.start.i as usize..f.end.i as usize)?.to_string();
        let new = match kind.as_str() {
            "number" => {
                let decimal = ooxml::regional::current().decimal;
                let v = ooxml::word_fields::parse_number_in(&text, decimal)?;
                // A percentage is written as it is read: `21` in `0%` is 21 %.
                let v = if text.contains('%') { v * 100. } else { v };
                crate::table_formula::format_number(v, Some(&format), decimal == ',')
            }
            "date" => {
                let picture = ooxml::word_fields::date_picture(&format);
                crate::fields::format_date(crate::merge::date_in(&text)?, &picture, ooxml::regional::current().code)
            }
            "" | "regular" => match format.to_lowercase().as_str() {
                "uppercase" => Case::Upper,
                "lowercase" => Case::Lowercase,
                "first capital" => Case::First,
                "title case" => Case::Words,
                _ => return None,
            }
            .of(&text),
            _ => return None,
        };
        (new != text).then_some((f, new))
    }
    fn set_legacy(&mut self, f: &FormField, value: &FormValue, text: &str) -> R<Selection> {
        let (pp, i, mut x) = self.place(f.start.p)?;
        let mark = x.find_mut(f.id).and_then(|c| c.child_mut("ffData")).ok_or("no se encuentra el campo")?;
        let mut end = f.end;
        match value {
            FormValue::Check(b) => {
                let new = self.e("checked", &[("val", if *b { "1" } else { "0" })]);
                let c = mark.child_mut("checkBox").ok_or("no se encuentra el campo")?;
                c.remove("checked");
                c.children.push(Child::E(new));
            }
            FormValue::Item(k) => {
                let new = self.e("result", &[("val", &k.to_string())]);
                let c = mark.child_mut("ddList").ok_or("no se encuentra el campo")?;
                c.remove("result");
                c.children.insert(0, Child::E(new));
                end.i = f.start.i + text.len() as u32;
            }
            _ => {
                let text = if text.is_empty() { "\u{2002}\u{2002}\u{2002}\u{2002}\u{2002}" } else { text };
                let fonts = self.fonts(f.start.p);
                let mut ids = runs(&fonts).filter(|(_, y)| y.form == f.id && y.id != 0).map(|(_, y)| y);
                let first = ids.next().ok_or("ese campo no se puede cambiar aquí")?;
                let rest: Vec<u32> = ids.map(|y| y.id).collect();
                if first.text {
                    if let Some(t) = x.find_mut(first.id) {
                        set_t(t, text);
                    }
                } else if let Some(t) = x.find_mut(first.id) {
                    // A tab or a break: it becomes the text.
                    let mut n = self.e("t", &[]);
                    set_t(&mut n, text);
                    *t = n;
                }
                rest.into_iter().for_each(|id| {
                    remove(&mut x, id);
                });
                end.i = f.start.i + text.len() as u32;
            }
        }
        self.set_paragraph(pp, i, x);
        Ok((f.start, end))
    }
    /// The field that takes what is typed at a position. Between two together, the text one.
    pub(super) fn typing_form(&self, s: TextPos, typing: bool) -> Option<FormField> {
        if !typing {
            return self.form_at(s);
        }
        let p = self.paragraph(s.p)?;
        let left = Self::form_spans(p).into_iter().find(|x| x.2 == s.i);
        let left = left.and_then(|(id, a, b)| self.describe(id, TextPos { p: s.p, i: a }, TextPos { p: s.p, i: b }, p.logical().get(a as usize..b as usize)?));
        left.filter(|f| f.kind.typed()).or_else(|| self.form_at(s))
    }
    /// Typing or deleting inside a field; `None` if it is not in one and goes on as always.
    pub(super) fn type_in_form(&mut self, sel: Selection, s: &str) -> Option<R<Selection>> {
        if !self.doc.forms && !self.forms_only {
            return None;
        }
        let (a, b) = self.normalized(sel);
        if self.forms_only && a == b && !s.is_empty() && self.len(a.p) == 0 {
            return Some(self.type_in_empty(a, s));
        }
        // A click at the end of the line goes after the space that a field leaves behind it.
        if self.forms_only && a == b && !s.is_empty() && self.typing_form(a, true).is_none() {
            let near = self.paragraph(a.p).and_then(|p| {
                let text = p.logical();
                let end = Self::form_spans(p).into_iter().map(|x| x.2).filter(|e| *e <= a.i).max()?;
                text.get(end as usize..a.i as usize)?.trim().is_empty().then_some(TextPos { p: a.p, i: end })
            });
            if let Some(f) = near.and_then(|n| self.typing_form(n, true)).filter(|f| f.kind.typed() && !f.locked) {
                return self.type_in_form((f.end, f.end), s);
            }
        }
        let f = self.typing_form(a, a == b).filter(|f| a.p == b.p && a.i >= f.start.i && b.i <= f.end.i);
        // At the beginning, what is typed goes before the field, unless it is the only place for it.
        let Some(f) = f.filter(|f| self.forms_only || a != b || a.i > f.start.i || f.hint || a.i == 0 && !f.kind.typed()) else {
            return self.forms_only.then(|| Err(PROTECTED.into()));
        };
        let whole = a.i == f.start.i && b.i == f.end.i;
        if !self.forms_only && s.is_empty() && whole && (f.hint || !matches!(f.kind, FormKind::Text | FormKind::Rich)) {
            // With nothing written in it, deleting it takes the field away.
            return Some(self.remove_form(&f));
        }
        if f.locked {
            return Some(Err("ese campo está bloqueado".into()));
        }
        if f.kind == FormKind::Rich && !self.forms_only && !f.hint {
            return None;
        }
        if !f.kind.typed() {
            if a == b && a == f.end && !self.forms_only {
                return Some(self.write_after(&f, s));
            }
            // Before a list or a date there is room for its label.
            if a == b && a == f.start && !self.forms_only && !s.is_empty() {
                return if a.i > 0 { None } else { self.write_before(&f, s) };
            }
            return Some(Err(if matches!(f.kind, FormKind::Check(_)) { "en una casilla no se escribe: púlsala" } else { "elige un valor de la lista" }.into()));
        }
        // As a tracked change it is like any other text.
        if self.doc.track_changes && !self.forms_only && !f.hint && !(whole && s.is_empty() && !f.legacy) {
            return None;
        }
        if f.hint || whole && (f.legacy || self.root(f.id).find(f.id).is_some_and(is_simple)) {
            let r = self.set_form(&f, FormValue::Text(s.into()));
            return Some(r.map(|r| if s.is_empty() { r } else { (r.1, r.1) }));
        }
        let s = one_line(s);
        Some(self.fill(sel, true, |e| {
            let fonts = e.fonts(a.p);
            let (pp, k, mut x) = e.place(a.p)?;
            let own = |f: &(u32, Font)| f.1.id != 0;
            // Where it is written: the text on the left if it is of the field, or the first one.
            let left = runs(&fonts).filter(own).find(|(i, y)| y.form == f.id && y.text && *i < a.i && a.i <= i + y.len);
            let target = left.or_else(|| runs(&fonts).filter(own).find(|(i, y)| y.form == f.id && y.text && *i <= a.i && a.i < i + y.len));
            if target.is_none() && !s.is_empty() {
                return Err("aquí no se puede escribir".into());
            }
            for (i, y) in runs(&fonts).filter(own) {
                let (d, h) = (a.i.max(i), b.i.min(i + y.len));
                let here = target.is_some_and(|t| t.1.id == y.id);
                if d >= h && !here {
                    continue;
                }
                if !here && d == i && h == i + y.len {
                    remove(&mut x, y.id);
                } else if let Some(t) = x.find_mut(y.id).filter(|_| y.text) {
                    let mut v = t.text();
                    let (d, h) = if d < h { ((d - i) as usize, (h - i) as usize) } else { ((a.i - i) as usize, (a.i - i) as usize) };
                    v.replace_range(d..h, if here { &s } else { "" });
                    set_t(t, &v);
                }
            }
            e.set_paragraph(pp, k, x);
            let d = TextPos { p: a.p, i: a.i + s.len() as u32 };
            Ok((d, d))
        }))
    }
    /// In a paragraph that was left empty, if it is inside a control with free text.
    fn type_in_empty(&mut self, a: TextPos, s: &str) -> R<Selection> {
        let root = self.root(a.p);
        let c = root.path(a.p).ok_or(PROTECTED)?;
        // The innermost control says whether it can be written in.
        let around = (0..c.len()).rev().filter_map(|n| root.at_path(&c[..n])).find(|e| e.is("sdt")).ok_or(PROTECTED)?;
        let free = around.child("sdtPr").is_none_or(|p| !p.elems().any(|x| !matches!(x.local(), "rPr" | "alias" | "tag" | "id" | "lock" | "placeholder" | "temporary" | "dataBinding" | "richText" | "color" | "appearance" | "label" | "tabIndex")));
        if is_locked(around) || !free {
            return Err(PROTECTED.into());
        }
        let s = one_line(s);
        self.fill((a, a), true, |e| {
            let (pp, k, mut x) = e.place(a.p)?;
            // The empty run that was left keeps the format.
            let mut t = None;
            x.walk(&mut |y| {
                if y.is("t") && t.is_none() {
                    t = Some(y.id);
                }
            });
            match t.and_then(|t| x.find_mut(t)) {
                Some(t) => set_t(t, &s),
                None => {
                    let format = x.child("pPr").and_then(|p| p.child("rPr")).map(clean_rpr);
                    let run = e.run(&s, format.as_ref());
                    x.children.push(Child::E(run));
                }
            }
            e.set_paragraph(pp, k, x);
            let d = TextPos { p: a.p, i: s.len() as u32 };
            Ok((d, d))
        })
    }
    /// Writes the tab that will be a drawing or another object. Returns where it is.
    pub(super) fn insert_mark(&mut self, x: &mut Elem, f: &[Font], i: u32) -> u32 {
        if let Some((parent, k, at)) = beside_value(x, f, i) {
            let run = self.run("\t", None);
            let run = self.new_in(x, &parent, run);
            if let Some(p) = x.at_path_mut(&parent) {
                p.children.insert(k, Child::E(run));
                return at;
            }
        }
        self.insert_at(x, f, i, "\t")
    }
    /// A run that goes in an element of a paragraph, as inserted if changes are tracked.
    fn new_in(&mut self, x: &Elem, parent: &[usize], run: Elem) -> Elem {
        let own = (1..=parent.len()).filter_map(|k| x.at_path(&parent[..k])).any(|p| p.is("ins") && self.is_own(p));
        if self.doc.track_changes && !own { self.as_inserted(vec![run]) } else { run }
    }
    /// Text before a field that begins its paragraph.
    fn write_before(&mut self, f: &FormField, s: &str) -> Option<R<Selection>> {
        let at = f.start;
        let (x, fonts) = (self.place(at.p).ok()?.2, self.fonts(at.p));
        let (parent, k, _) = beside_value(&x, &fonts, at.i)?;
        Some(self.step((at, at), true, |e| {
            let (pp, i, mut x) = e.place(at.p)?;
            let run = e.run(s, None);
            let run = e.new_in(&x, &parent, run);
            x.at_path_mut(&parent).ok_or("aquí no se puede escribir")?.children.insert(k, Child::E(run));
            e.set_paragraph(pp, i, x);
            let d = TextPos { i: at.i + s.len() as u32, ..at };
            Ok((d, d))
        }))
    }
    /// Text right after a field, outside it.
    fn write_after(&mut self, f: &FormField, s: &str) -> R<Selection> {
        let at = f.end;
        self.step((at, at), true, |e| {
            let (pp, k, mut x) = e.place(at.p)?;
            let outer = if f.legacy {
                fields(&x).iter().find(|c| c.begin == Some(f.id)).and_then(|c| c.end)
            } else {
                Some(f.id)
            };
            let c = outer.and_then(|id| x.path(id)).ok_or("aquí no se puede escribir")?;
            // An old field ends in a run of its own; a control is already an item of the paragraph.
            let cut = c.len() - f.legacy as usize;
            let (i, parent) = c[..cut].split_last().ok_or("aquí no se puede escribir")?;
            // The label of a box is as big as the box; the text of other fields may be a prompt in grey.
            let look = matches!(f.kind, FormKind::Check(_)).then(|| format_at(&x, &e.fonts(at.p), at.i)).flatten();
            let run = e.run(s, look.as_ref());
            let run = e.new_in(&x, parent, run);
            x.at_path_mut(parent).ok_or("aquí no se puede escribir")?.children.insert(i + 1, Child::E(run));
            e.set_paragraph(pp, k, x);
            let d = TextPos { p: at.p, i: at.i + s.len() as u32 };
            Ok((d, d))
        })
    }
    /// Takes a field away with what it holds. If it is around whole paragraphs, only its mark.
    pub fn remove_form(&mut self, f: &FormField) -> R<Selection> {
        let at = f.start;
        self.step((at, at), false, |e| {
            let (pp, k, mut x) = e.place(at.p)?;
            if f.legacy {
                let c = fields(&x).into_iter().find(|c| c.begin == Some(f.id) && c.end.is_some()).ok_or("ese campo no se puede borrar aquí")?;
                let ids: Vec<u32> = runs(&e.fonts(at.p)).filter(|(_, y)| y.form == f.id && y.id != 0).map(|x| x.1.id).chain(c.marks).collect();
                ids.into_iter().for_each(|id| {
                    remove(&mut x, id);
                });
                e.set_paragraph(pp, k, x);
            } else if e.doc.track_changes && f.end.i > f.start.i && x.find(f.id).is_some() {
                let mut fonts = e.fonts(at.p);
                e.strike_at(&mut x, &mut fonts, f.start.i, f.end.i);
                e.set_paragraph(pp, k, x);
            } else if x.find(f.id).is_some() {
                remove(&mut x, f.id);
                e.set_paragraph(pp, k, x);
            } else {
                let root = e.root(f.id);
                let c = root.path(f.id).ok_or("no se encuentra el campo")?;
                let (i, rest) = c.split_last().ok_or("no se encuentra el campo")?;
                let parent = root.at_path(rest).ok_or("no se encuentra el campo")?.id;
                let inside = root.find(f.id).and_then(|x| x.child("sdtContent")).map(|c| c.children.clone()).unwrap_or_default();
                e.pending.all = true;
                e.unrecorded |= e.doc.track_changes;
                e.subst(parent, *i, 1, inside);
            }
            Ok((at, at))
        })
    }
    /// A new field at the cursor.
    pub fn insert_form(&mut self, sel: Selection, name: &str, kind: &FormKind) -> R<Selection> {
        let at = self.normalized(sel).1;
        if self.form_at(at).is_some_and(|f| at.i > f.start.i && at.i < f.end.i) {
            return Err("ya hay un campo aquí".into());
        }
        let esc = |s: &str| ooxml::tree::escape(&one_line(s));
        let name = esc(&name.trim().chars().take(64).collect::<String>());
        let named = if name.is_empty() { String::new() } else { format!("<w:alias w:val=\"{name}\"/><w:tag w:val=\"{name}\"/>") };
        let id = self.annotation_id();
        let hint = "<w:showingPlcHdr/>";
        let own = match kind {
            FormKind::Text => format!("{hint}<w:text/>"),
            FormKind::Rich => hint.into(),
            FormKind::Check(b) => format!("<w14:checkbox xmlns:w14=\"{W14}\"><w14:checked w14:val=\"{}\"/><w14:checkedState w14:val=\"2612\" w14:font=\"MS Gothic\"/><w14:uncheckedState w14:val=\"2610\" w14:font=\"MS Gothic\"/></w14:checkbox>", *b as u8),
            FormKind::List { items, free } => {
                let n = if *free { "comboBox" } else { "dropDownList" };
                format!("{hint}<w:{n}>{}</w:{n}>", list_items(items))
            }
            FormKind::Date { picture, language } => format!("{hint}<w:date><w:dateFormat w:val=\"{}\"/><w:lid w:val=\"{}\"/><w:storeMappedDataAs w:val=\"dateTime\"/><w:calendar w:val=\"gregorian\"/></w:date>", esc(picture), esc(language)),
        };
        let content = match kind {
            FormKind::Check(b) => format!("<w:r><w:rPr><w:rFonts w:ascii=\"MS Gothic\" w:eastAsia=\"MS Gothic\" w:hAnsi=\"MS Gothic\" w:hint=\"eastAsia\"/></w:rPr><w:t>{}</w:t></w:r>", if *b { '☒' } else { '☐' }),
            _ => format!("<w:r><w:rPr><w:color w:val=\"808080\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", ooxml::tree::escape(self.hint_of(kind))),
        };
        let sdt = self.xml(&format!("<w:sdt><w:sdtPr>{named}<w:id w:val=\"{id}\"/>{own}</w:sdtPr><w:sdtContent>{content}</w:sdtContent></w:sdt>"));
        let check = matches!(kind, FormKind::Check(_));
        let hint_len = self.hint_of(kind).len() as u32;
        if check {
            self.declare_w14(at.p);
        }
        self.step((at, at), false, |e| {
            let (pp, k, mut x) = e.place(at.p)?;
            let mut f = e.fonts(at.p);
            let last = !runs(&f).any(|(i, y)| i + y.len > at.i && !y.deleted);
            let mut v = vec![sdt];
            if last && !check {
                // Somewhere to go on writing after the field.
                v.push(e.run(" ", None));
            }
            // In the middle of what is struck out it would go with it.
            let tracks = e.doc.track_changes;
            let struck = || point(&x, &f, at.i).is_some_and(|(c, _)| (1..c.len()).any(|k| x.at_path(&c[..k]).is_some_and(|y| changes::is_rev(y) && resolve::deletes(y))));
            if tracks || struck() {
                open_at(&mut x, &f, at.i);
                let mut sdt = v.swap_remove(0);
                let id = sdt.id;
                if let Some(c) = sdt.child_mut("sdtContent").filter(|_| tracks) {
                    e.wrap_inserted(c);
                }
                let i = e.put_outside(&mut x, &f, at.i, sdt, false);
                // The room after it.
                for r in v {
                    let r = if tracks { e.as_inserted(vec![r]) } else { r };
                    if let Some((k, c)) = x.path(id).and_then(|mut c| Some((c.pop()?, c))) {
                        if let Some(c) = x.at_path_mut(&c) {
                            c.children.insert(k + 1, Child::E(r));
                        }
                    }
                }
                e.set_paragraph(pp, k, x);
                let end = TextPos { i: i + if check { 3 } else { hint_len }, ..at };
                return Ok((if check { end } else { TextPos { i, ..at } }, end));
            }
            // Never inside a link nor another field: next to it.
            if let Some((c, m)) = border(&x, &f, at.i) {
                let (d, n) = split_apart(&mut e.tree, &mut x, &c, m).ok_or("aquí no cabe un campo")?;
                let d = x.at_path_mut(&d).ok_or("aquí no cabe un campo")?;
                v.into_iter().rev().for_each(|r| d.children.insert(n, Child::E(r)));
            } else {
                put_at(&mut e.tree, &mut x, &mut f, at.i, v);
            }
            e.set_paragraph(pp, k, x);
            // Nothing is written in a checkbox: what comes next is its label.
            let end = TextPos { i: at.i + if check { 3 } else { hint_len }, ..at };
            Ok((if check { end } else { at }, end))
        })
    }
    /// The options and the name of a content control.
    pub fn change_form(&mut self, f: &FormField, name: &str, items: Option<&[String]>) -> R<Selection> {
        if f.legacy {
            return Err("los campos antiguos se rellenan, pero no se cambian aquí".into());
        }
        let name = one_line(name.trim()).chars().take(64).collect::<String>();
        let id = f.id;
        self.step((f.start, f.start), false, |e| {
            e.unrecorded |= e.doc.track_changes;
            let mut x = e.root(id).find(id).cloned().ok_or("no se encuentra el campo")?;
            let alias = e.e("alias", &[("val", &name)]);
            let fresh = items.map(|v| e.xml(&format!("<w:x>{}</w:x>", list_items(v))));
            let empty = e.e("sdtPr", &[]);
            if x.child("sdtPr").is_none() {
                x.children.insert(0, Child::E(empty));
            }
            let pr = x.child_mut("sdtPr").ok_or("no se encuentra el campo")?;
            pr.remove("alias");
            if !name.is_empty() {
                insert(pr, alias, SDT_ORDER);
            }
            if let (Some(n), Some(l)) = (fresh, pr.elems_mut().find(|x| matches!(x.local(), "dropDownList" | "comboBox"))) {
                l.children = n.children;
            }
            e.replace_elem(f.start.p, x)?;
            Ok((f.start, f.end))
        })
    }
    /// The part of a paragraph declares the namespace of the checkboxes, and says that programs
    /// that do not know it can go without it.
    fn declare_w14(&mut self, p: u32) {
        let i = self.part_of_id(p);
        let root = match i {
            Some(i) => &mut self.others[i].tree.root,
            None => &mut self.tree.root,
        };
        ignorable(root, "w14", W14);
    }
}
fn list_items(v: &[String]) -> String {
    let mut seen = HashSet::new();
    v.iter()
        .map(|s| one_line(s.trim()).chars().take(255).collect::<String>())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .take(MAX_ITEMS)
        .map(|s| ooxml::tree::escape(&s))
        .map(|s| format!("<w:listItem w:displayText=\"{s}\" w:value=\"{s}\"/>"))
        .collect()
}

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;
