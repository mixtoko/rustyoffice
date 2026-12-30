//! Form fields: Word's content controls and its old fields, and their equivalents in the ODT of
//! LibreOffice (`loext:content-control` and `field:fieldmark`).
use std::borrow::Cow;
use super::dom::E;
use super::model::{each_block, Block, Doc, PropC, Form, FormKind, Ins};
use super::dom::xml_escape;
use super::word_kept::{put_from, WordKept, CONTROL};
use std::fmt::Write as _;

const MAX_ITEMS: usize = 2000;
/// Any other field, and where LibreOffice has its instruction.
const OTHER: &str = "UNHANDLED";
const CODE: &str = "vnd.oasis.opendocument.field.code";
/// That one is locked, which LibreOffice does not know: it lets it go.
const LOCKED: &str = "ro:locked";
const TYPE: &str = "vnd.oasis.opendocument.field.";

fn on(e: Option<&E>, k: &str) -> bool {
    e.is_some_and(|x| !matches!(x.attr(k), Some("0" | "false" | "off")))
}
fn val<'a>(e: &'a E, n: &str) -> Option<&'a str> {
    e.child(n)?.attr("w:val")
}
fn list<'a>(v: impl Iterator<Item = (Option<&'a str>, Option<&'a str>)>) -> Vec<(String, String)> {
    v.filter_map(|(t, v)| Some((t.or(v)?.to_string(), v.or(t)?.to_string()))).take(MAX_ITEMS).collect()
}

// ---------- DOCX ----------

/// The field in a `w:sdt`, unless it is one that Word fills in by itself (an index, a picture).
pub fn from_sdt(x: &E) -> Option<Form> {
    let p = x.child("w:sdtPr")?;
    if p.elems().any(|h| matches!(h.n.as_str(), "w:docPartObj" | "w:docPartList" | "w:picture" | "w:equation" | "w:citation" | "w:bibliography" | "w15:repeatingSection" | "w15:repeatingSectionItem")) {
        return None;
    }
    let items = |l: &E| list(l.children("w:listItem").map(|i| (i.attr("w:displayText"), i.attr("w:value"))));
    let kind = if let Some(c) = p.child("w14:checkbox") {
        FormKind::Check(c.child("w14:checked").is_some_and(|x| !matches!(x.attr("w14:val"), Some("0" | "false" | "off"))))
    } else if let Some(l) = p.child("w:dropDownList") {
        FormKind::List { items: items(l), free: false, chosen: None }
    } else if let Some(l) = p.child("w:comboBox") {
        FormKind::List { items: items(l), free: true, chosen: None }
    } else if let Some(d) = p.child("w:date") {
        FormKind::Date { format: val(d, "w:dateFormat").unwrap_or("").into(), lang: val(d, "w:lid").unwrap_or("").into(), day: d.attr("w:fullDate").unwrap_or("").into() }
    } else if p.child("w:text").is_some() {
        FormKind::Text
    } else {
        FormKind::Rich
    };
    Some(Form { name: val(p, "w:alias").unwrap_or("").into(), tag: val(p, "w:tag").unwrap_or("").into(), lock: val(p, "w:lock").unwrap_or("").into(), hint: on(p.child("w:showingPlcHdr"), "w:val"), kind, word: WordKept::from_word(&CONTROL, p), ..Default::default() })
}
/// The field in `ins[i]` becomes one of those that ODF does not have, with what it shows.
pub fn as_other(ins: &mut Vec<Ins>, i: usize, instr: String) {
    let Some(Ins::Field { text, pc, .. }) = ins.get(i) else { return };
    let shown = Ins::Text { t: text.as_str().into(), style: None, pc: pc.clone() };
    if whole_field(ins, i) {
        ins[i] = shown;
        return;
    }
    let form = Form { kind: FormKind::Field(instr), old: true, ..Default::default() };
    ins.splice(i..=i, [Ins::FormStart(Box::new(form)), shown, Ins::FormEnd]);
}
/// The field in the `w:ffData` of an old one.
pub fn from_ffdata(x: &E) -> Option<Form> {
    let name = val(x, "w:name").unwrap_or("").to_string();
    let (mut first, mut max, mut format) = (String::new(), None, Default::default());
    let kind = if let Some(c) = x.child("w:checkBox") {
        FormKind::Check(on(c.child("w:checked").or(c.child("w:default")), "w:val"))
    } else if let Some(l) = x.child("w:ddList") {
        let chosen = val(l, "w:result").or(val(l, "w:default")).and_then(|n| n.parse().ok()).unwrap_or(0);
        FormKind::List { items: list(l.children("w:listEntry").map(|i| (i.attr("w:val"), None))), free: false, chosen: Some(chosen) }
    } else {
        let t = x.child("w:textInput")?;
        first = val(t, "w:default").unwrap_or("").into();
        max = val(t, "w:maxLength").and_then(|v| v.parse().ok()).filter(|v| *v > 0);
        format = [val(t, "w:type"), val(t, "w:format")].map(|v| v.unwrap_or("").to_string());
        FormKind::Text
    };
    Some(Form { name, kind, old: true, first, max, format, help: val(x, "w:helpText").unwrap_or("").into(), ..Default::default() })
}
/// A field that ODF does not have, with its instruction.
pub fn other(instr: &str) -> Option<Form> {
    let i = instr.trim();
    let fits = !i.is_empty() && i.len() < ooxml::condition::MAX_INSTRUCTION && ooxml::condition::unmarked(i) == i;
    fits.then(|| Form { kind: FormKind::Field(i.into()), old: true, ..Default::default() })
}
/// One that stays as it is, if `w:fldLock` says so.
pub fn locked(f: Form, lock: Option<&str>) -> Form {
    if is_locked(lock) { Form { lock: "field".into(), ..f } } else { f }
}
pub fn is_locked(lock: Option<&str>) -> bool {
    lock.is_some_and(|l| !matches!(l, "0" | "false" | "off"))
}
/// Puts in the fields of each section what `say` gives for them, but in those that are locked.
pub fn say_in_sections(d: &mut Doc, say: super::InSection) {
    for (i, s) in d.sections.iter_mut().enumerate() {
        let (h, f) = (&mut s.page.header, &mut s.page.footer);
        for b in [Some(&mut s.blocks), h.normal.as_mut(), h.first_line.as_mut(), h.even_pages.as_mut(), f.normal.as_mut(), f.first_line.as_mut(), f.even_pages.as_mut()].into_iter().flatten() {
            each_block(b, true, &mut |b, _| if let Block::P(p) = b { say_in(&mut p.ins, i, say) }, &|_| false);
        }
    }
}
fn say_in(ins: &mut Vec<Ins>, section: usize, say: super::InSection) {
    let mut k = 0;
    while k < ins.len() {
        let new = match &ins[k] {
            Ins::FormStart(f) if f.lock.is_empty() => if let FormKind::Field(x) = &f.kind { say(section, x) } else { None },
            _ => None,
        };
        k += 1;
        let Some(mut new) = new else { continue };
        // With the letters that it had, if there were any.
        let end = k + ins[k..].iter().position(|i| matches!(i, Ins::FormEnd | Ins::FormStart(_))).unwrap_or(0);
        if !ins[k..end].iter().any(|i| matches!(i, Ins::Text { t, .. } if !t.is_empty())) {
            ins.insert(k, Ins::Text { t: new, style: None, pc: PropC::default() });
            continue;
        }
        for i in &mut ins[k..end] {
            if let Ins::Text { t, .. } = i {
                if !t.is_empty() {
                    *t = std::mem::take(&mut new);
                }
            }
        }
    }
}
/// If the field in `ins[at]` is all that there is in one of those, which says more than it.
pub fn whole_field(ins: &[Ins], at: usize) -> bool {
    at > 0 && matches!(&ins[at - 1], Ins::FormStart(f) if matches!(f.kind, FormKind::Field(_))) && matches!(ins.get(at + 1), Some(Ins::FormEnd))
}
/// What goes before the content, and after it.
pub fn docx(f: &Form) -> (String, &'static str) {
    if let FormKind::Field(i) = &f.kind {
        let lock = if f.lock == "field" { " w:fldLock=\"1\"" } else { "" };
        let begin = format!("<w:r><w:fldChar w:fldCharType=\"begin\"{lock}/></w:r><w:r><w:instrText xml:space=\"preserve\"> {} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>", xml_escape(i));
        return (begin, "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    }
    if f.old {
        let (data, instr) = match &f.kind {
            FormKind::Check(b) => (format!("<w:checkBox><w:sizeAuto/><w:default w:val=\"0\"/><w:checked w:val=\"{}\"/></w:checkBox>", *b as u8), "FORMCHECKBOX"),
            FormKind::List { items, chosen, .. } => {
                let v: String = items.iter().map(|i| format!("<w:listEntry w:val=\"{}\"/>", xml_escape(&i.0))).collect();
                (format!("<w:ddList><w:result w:val=\"{}\"/>{v}</w:ddList>", chosen.unwrap_or(0)), "FORMDROPDOWN")
            }
            _ => {
                let mut v = String::new();
                if !f.format[0].is_empty() {
                    let _ = write!(v, "<w:type w:val=\"{}\"/>", xml_escape(&f.format[0]));
                }
                if !f.first.is_empty() {
                    let _ = write!(v, "<w:default w:val=\"{}\"/>", xml_escape(&f.first));
                }
                if let Some(n) = f.max {
                    let _ = write!(v, "<w:maxLength w:val=\"{n}\"/>");
                }
                if !f.format[1].is_empty() {
                    let _ = write!(v, "<w:format w:val=\"{}\"/>", xml_escape(&f.format[1]));
                }
                (format!("<w:textInput>{v}</w:textInput>"), "FORMTEXT")
            }
        };
        let help = if f.help.is_empty() { String::new() } else { format!("<w:helpText w:type=\"text\" w:val=\"{}\"/>", xml_escape(&f.help)) };
        let begin = format!("<w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"{}\"/><w:enabled/><w:calcOnExit w:val=\"0\"/>{help}{data}</w:ffData></w:fldChar></w:r><w:r><w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r>", xml_escape(&f.name));
        let text = matches!(f.kind, FormKind::Text);
        return (begin + if text { "<w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>" } else { "" }, "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
    }
    let mut o = String::from("<w:sdt><w:sdtPr>");
    let start = o.len();
    for (n, v) in [("alias", &f.name), ("tag", &f.tag), ("lock", &f.lock)] {
        if !v.is_empty() {
            let _ = write!(o, "<w:{n} w:val=\"{}\"/>", xml_escape(v));
        }
    }
    if f.hint {
        o.push_str("<w:showingPlcHdr/>");
    }
    match &f.kind {
        FormKind::Rich | FormKind::Field(_) => {}
        FormKind::Text => o.push_str("<w:text/>"),
        FormKind::Check(b) => {
            let _ = write!(o, "<w14:checkbox><w14:checked w14:val=\"{}\"/><w14:checkedState w14:val=\"2612\" w14:font=\"MS Gothic\"/><w14:uncheckedState w14:val=\"2610\" w14:font=\"MS Gothic\"/></w14:checkbox>", *b as u8);
        }
        FormKind::List { items, free, .. } => {
            let e = if *free { "comboBox" } else { "dropDownList" };
            let _ = write!(o, "<w:{e}>");
            for (t, v) in items {
                let _ = write!(o, "<w:listItem w:displayText=\"{}\" w:value=\"{}\"/>", xml_escape(t), xml_escape(v));
            }
            let _ = write!(o, "</w:{e}>");
        }
        FormKind::Date { format, lang, day } => {
            o.push_str("<w:date");
            if !day.is_empty() {
                let _ = write!(o, " w:fullDate=\"{}\"", xml_escape(day));
            }
            o.push('>');
            for (n, v) in [("dateFormat", format), ("lid", lang)] {
                if !v.is_empty() {
                    let _ = write!(o, "<w:{n} w:val=\"{}\"/>", xml_escape(v));
                }
            }
            o.push_str("<w:storeMappedDataAs w:val=\"dateTime\"/><w:calendar w:val=\"gregorian\"/></w:date>");
        }
    }
    put_from(&f.word, &CONTROL, start, &mut o);
    if let (FormKind::Check(b), false) = (&f.kind, f.word.is_empty()) {
        checked_now(&mut o, start, *b);
    }
    (o + "</w:sdtPr><w:sdtContent>", "</w:sdtContent></w:sdt>")
}

/// The box that was kept with its own signs says whether it was checked then, and not now.
fn checked_now(o: &mut String, start: usize, b: bool) {
    let Some(at) = o[start..].find("<w14:checkbox").map(|i| start + i).and_then(|i| Some(i + o[i..].find('>')? + 1)) else { return };
    let old = o[at..].find("<w14:checked ").map(|i| at + i).and_then(|i| Some(i..i + o[i..].find("/>")? + 2));
    o.replace_range(old.unwrap_or(at..at), &format!("<w14:checked w14:val=\"{}\"/>", b as u8));
}

// ---------- ODT ----------

/// The field in a `loext:content-control`.
pub fn from_control(x: &E) -> Option<Form> {
    let a = |k: &str| x.attr(k).unwrap_or("").to_string();
    let is = |k: &str| x.attr(k) == Some("true");
    if is("loext:picture") {
        return None;
    }
    let kind = if is("loext:checkbox") {
        FormKind::Check(is("loext:checked"))
    } else if is("loext:dropdown") || is("loext:combobox") {
        FormKind::List { items: list(x.children("loext:list-item").map(|i| (i.attr("loext:display-text"), i.attr("loext:value")))), free: is("loext:combobox"), chosen: None }
    } else if is("loext:date") {
        FormKind::Date { format: a("loext:date-format"), lang: a("loext:date-rfc-language-tag"), day: a("loext:current-date") }
    } else if is("loext:plain-text") {
        FormKind::Text
    } else {
        FormKind::Rich
    };
    Some(Form { name: a("loext:alias"), tag: a("loext:tag"), lock: a("loext:lock"), hint: is("loext:showing-place-holder"), kind, word: super::word_kept::control_from_odf(x), ..Default::default() })
}
/// The field in a `field:fieldmark` or in where one starts.
pub fn from_mark(x: &E) -> Option<Form> {
    let params = || x.children("field:param").filter_map(|p| Some((p.attr("field:name")?, p.attr("field:value").unwrap_or(""))));
    let one = |k: &str| params().find(|p| p.0 == k).map(|p| p.1);
    let kind = match x.attr("field:type")?.strip_prefix(TYPE)? {
        OTHER => return other(one(CODE)?).map(|f| locked(f, one(LOCKED))),
        "FORMTEXT" => FormKind::Text,
        "FORMCHECKBOX" => FormKind::Check(one("Checkbox_Checked") == Some("true")),
        "FORMDROPDOWN" => FormKind::List {
            items: list(params().filter(|p| p.0 == "Dropdown_ListEntry").map(|p| (Some(p.1), None))),
            free: false,
            chosen: Some(one("Dropdown_Selected").and_then(|n| n.parse().ok()).unwrap_or(0)),
        },
        _ => return None,
    };
    let text = |k: &str| one(k).unwrap_or("").chars().take(4000).collect();
    Some(Form { name: x.attr("text:name").unwrap_or("").into(), kind, old: true, first: text("Content"), format: [text("Type"), text("Format")], help: text("Help"), max: one("MaxLength").and_then(|v| v.parse().ok()).filter(|v| *v > 0), ..Default::default() })
}
/// A `text:placeholder` as a control that shows its hint until it is filled in. Its text is not
/// printed (`ooxml::word_fields::PLACEHOLDER_TAG`).
pub fn placeholder(x: &E) -> Form {
    Form { name: x.attr("text:description").unwrap_or("").into(), tag: ooxml::word_fields::PLACEHOLDER_TAG.into(), hint: true, kind: FormKind::Text, ..Default::default() }
}
pub fn is_placeholder(f: &Form) -> bool {
    f.hint && f.tag == ooxml::word_fields::PLACEHOLDER_TAG
}
pub fn odt(f: &Form) -> (String, &'static str) {
    if is_placeholder(f) {
        let d = if f.name.is_empty() { String::new() } else { format!(" text:description=\"{}\"", xml_escape(&f.name)) };
        return (format!("<text:placeholder text:placeholder-type=\"text\"{d}>"), "</text:placeholder>");
    }
    if f.old {
        let name = xml_escape(&f.name);
        let mark = |kind: &str, v: &[(&str, &str)]| {
            let p: String = v.iter().map(|(n, v)| format!("<field:param field:name=\"{n}\" field:value=\"{}\"/>", xml_escape(v))).collect();
            (format!("<field:fieldmark text:name=\"{name}\" field:type=\"{TYPE}{kind}\">{p}</field:fieldmark>"), "")
        };
        let max = f.max.map(|n| n.to_string()).unwrap_or_default();
        let more: Vec<(&str, &str)> = [("Content", f.first.as_str()), ("Help", f.help.as_str()), ("MaxLength", max.as_str()), ("Type", f.format[0].as_str()), ("Format", f.format[1].as_str())].into_iter().filter(|p| !p.1.is_empty()).collect();
        return match &f.kind {
            FormKind::Check(b) => mark("FORMCHECKBOX", &[&[("Checkbox_Checked", if *b { "true" } else { "false" })], &more[..]].concat()),
            FormKind::List { items, chosen, .. } => {
                let n = chosen.unwrap_or(0).to_string();
                let mut v: Vec<(&str, &str)> = items.iter().map(|i| ("Dropdown_ListEntry", i.0.as_str())).collect();
                v.push(("Dropdown_Selected", &n));
                v.extend(&more);
                mark("FORMDROPDOWN", &v)
            }
            FormKind::Field(i) => (format!("<field:fieldmark-start text:name=\"{name}\" field:type=\"{TYPE}{OTHER}\"><field:param field:name=\"{CODE}\" field:value=\"{}\"/>{}</field:fieldmark-start><field:fieldmark-separator/>", xml_escape(i), if f.lock == "field" { format!("<field:param field:name=\"{LOCKED}\" field:value=\"true\"/>") } else { String::new() }), "<field:fieldmark-end/>"),
            _ => {
                let p: String = more.iter().map(|(n, v)| format!("<field:param field:name=\"{n}\" field:value=\"{}\"/>", xml_escape(v))).collect();
                (format!("<field:fieldmark-start text:name=\"{name}\" field:type=\"{TYPE}FORMTEXT\">{p}</field:fieldmark-start><field:fieldmark-separator/>"), "<field:fieldmark-end/>")
            }
        };
    }
    let mut o = String::from("<loext:content-control");
    let mut attr = |k: &str, v: &str| {
        if !v.is_empty() {
            let _ = write!(o, " loext:{k}=\"{}\"", xml_escape(v));
        }
    };
    if f.hint {
        attr("showing-place-holder", "true");
    }
    let mut inside = String::new();
    match &f.kind {
        FormKind::Rich | FormKind::Field(_) => {}
        FormKind::Text => attr("plain-text", "true"),
        FormKind::Check(b) => {
            attr("checkbox", "true");
            attr("checked", if *b { "true" } else { "false" });
            attr("checked-state", "\u{2612}");
            attr("unchecked-state", "\u{2610}");
        }
        FormKind::List { items, free, .. } => {
            attr(if *free { "combobox" } else { "dropdown" }, "true");
            for (t, v) in items {
                let _ = write!(inside, "<loext:list-item loext:display-text=\"{}\" loext:value=\"{}\"/>", xml_escape(t), xml_escape(v));
            }
        }
        FormKind::Date { format, lang, day } => {
            attr("date", "true");
            attr("date-format", format);
            attr("date-rfc-language-tag", lang);
            attr("current-date", day);
        }
    }
    attr("alias", &f.name);
    attr("tag", &f.tag);
    attr("lock", &f.lock);
    super::word_kept::control_to_odf(&f.word, &mut o);
    (format!("{o}>{inside}"), "</loext:content-control>")
}

/// Closes what is open in the right order, whatever the order in which it is asked for: what is
/// written always has to be well formed.
#[derive(Default)]
pub struct Open(Vec<Cow<'static, str>>);
impl Open {
    pub fn add(&mut self, end: impl Into<Cow<'static, str>>) {
        self.0.push(end.into());
    }
    pub fn close(&mut self, o: &mut String, end: &str) {
        if let Some(k) = self.0.iter().rposition(|e| *e == end) {
            self.0.drain(k..).rev().for_each(|e| o.push_str(&e));
        }
    }
    pub fn close_all(&mut self, o: &mut String) {
        self.0.drain(..).rev().for_each(|e| o.push_str(&e));
    }
    /// The one that ends a field: a link is not.
    pub fn close_form(&mut self, o: &mut String, link: &str) {
        if let Some(e) = self.0.iter().rev().find(|e| **e != link).cloned() {
            self.close(o, &e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::odt as file;
    use crate::text::{from_docx, to_docx};
    use document::edit::forms::{FormKind, FormValue};
    use document::edit::Editor;

    fn fields(e: &Editor) -> Vec<(String, FormKind, String, bool)> {
        let mut v = vec![];
        let mut at = e.start();
        while let Some(f) = e.next_form((at, at), false).filter(|_| v.len() < 20) {
            let t = e.logical(f.start.p).get(f.start.i as usize..f.end.i as usize).unwrap().to_string();
            at = f.end;
            if v.first().is_some_and(|x: &(String, FormKind, String, bool)| x.0 == f.name) {
                break;
            }
            v.push((f.name.clone(), f.kind, t, f.legacy));
        }
        v
    }
    const BODY: &str = r#"<text:p xmlns:field="urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0">N <field:fieldmark-start text:name="a" field:type="vnd.oasis.opendocument.field.FORMTEXT"/><field:fieldmark-separator/>Ana<field:fieldmark-end/>, <field:fieldmark text:name="b" field:type="vnd.oasis.opendocument.field.FORMCHECKBOX"><field:param field:name="Checkbox_Checked" field:value="true"/></field:fieldmark> <field:fieldmark text:name="c" field:type="vnd.oasis.opendocument.field.FORMDROPDOWN"><field:param field:name="Dropdown_ListEntry" field:value="rojo"/><field:param field:name="Dropdown_ListEntry" field:value="azul"/><field:param field:name="Dropdown_Selected" field:value="1"/></field:fieldmark> <loext:content-control loext:plain-text="true" loext:alias="d">texto <text:a xlink:href="https://a.org/">con enlace</text:a></loext:content-control> <loext:content-control loext:date="true" loext:date-format="dd/MM/yyyy" loext:date-rfc-language-tag="es-ES" loext:alias="e">01/02/2026</loext:content-control> <loext:content-control loext:dropdown="true" loext:alias="f"><loext:list-item loext:display-text="Uno" loext:value="1"/><loext:list-item loext:display-text="Dos" loext:value="2"/>Uno</loext:content-control> <loext:content-control loext:checkbox="true" loext:alias="g">☐</loext:content-control> fin</text:p>"#;

    #[test]
    fn odt_there_and_back() {
        let docx = to_docx(&file("", "", BODY, "")).unwrap().bytes;
        let mut e = Editor::new(docx).unwrap();
        let v = fields(&e);
        assert_eq!(v.iter().map(|x| x.0.as_str()).collect::<String>(), "abcdefg", "{v:?}");
        assert_eq!((v[0].2.as_str(), &v[1].1, v[2].2.as_str(), v[2].3), ("Ana", &FormKind::Check(true), "azul", true));
        assert_eq!((v[3].2.as_str(), v[5].2.as_str(), &v[6].1), ("texto con enlace", "Uno", &FormKind::Check(false)));
        // Filled in here and saved as ODT, it is still a form.
        for (name, value) in [("a", FormValue::Text("Eva".into())), ("b", FormValue::Check(false)), ("c", FormValue::Item(0)), ("e", FormValue::Date(20_808)), ("f", FormValue::Item(1)), ("g", FormValue::Check(true))] {
            let mut at = e.start();
            let f = loop {
                let f = e.next_form((at, at), false).unwrap();
                if f.name == name {
                    break f;
                }
                at = f.end;
            };
            e.set_form(&f, value).unwrap();
        }
        let before = fields(&e);
        assert_eq!((before[0].2.as_str(), before[2].2.as_str(), before[4].2.as_str(), before[5].2.as_str(), before[6].2.as_str()), ("Eva", "rojo", "21/12/2026", "Dos", "☒"));
        let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
        let after = Editor::new(to_docx(&odt).unwrap().bytes).unwrap();
        assert_eq!(fields(&after), before);
        assert_eq!(after.logical(after.start().p), e.logical(e.start().p));
    }
    #[test]
    fn crossed_or_cut_is_still_well_formed() {
        for body in [
            r#"<text:p xmlns:f="urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0"><text:a xlink:href="https://a.org/">x<f:fieldmark-start f:type="vnd.oasis.opendocument.field.FORMTEXT"/>y</text:a>z<f:fieldmark-end/><f:fieldmark-end/></text:p>"#,
            r#"<text:p xmlns:f="urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0">a<f:fieldmark-start f:type="vnd.oasis.opendocument.field.FORMTEXT"/>b</text:p><text:p>c<f:fieldmark-end xmlns:f="urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0"/></text:p>"#,
        ] {
            let docx = to_docx(&file("", "", body, "")).unwrap().bytes;
            Editor::new(docx.clone()).unwrap();
            to_docx(&from_docx(&docx).unwrap().bytes).unwrap();
        }
    }
}
