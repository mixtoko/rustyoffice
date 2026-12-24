//! What a document keeps under a name (user fields, properties of its own) and the text that
//! depends on a condition, between Word and OpenDocument.
use super::dom::{xml_escape, E, H};
use super::model::{Doc, Field, Ins};
use ooxml::condition::{self, Condition, Mark};
use ooxml::custom::{self, Kind, Property, Variable};
use ooxml::xml::Node;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

// ---------- Word ----------

/// The field of an instruction whose nested fields go between marks (`ooxml::condition`).
pub(super) fn word_field(instr: &str) -> Option<Field> {
    let kind = instr.split_whitespace().next()?.to_ascii_uppercase();
    Some(match kind.as_str() {
        "IF" => {
            let c = condition::parse(instr)?;
            // One that always gives the same is only text.
            let mut any = false;
            c.each_field(&mut |i| any |= i.split_whitespace().next().is_some_and(|k| ["MERGEFIELD", "DOCVARIABLE", "DOCPROPERTY"].iter().any(|x| k.eq_ignore_ascii_case(x))));
            if !any {
                return None;
            }
            Field::If(Box::new(c))
        }
        "ADDIN" if instr.contains("OdfField") => Field::Odf(Box::new(super::odf_fields::OdfField::from_word(instr)?)),
        "ADDIN" => Field::OdfCondition(Box::new(condition::kept(instr)?)),
        "DOCVARIABLE" | "DOCPROPERTY" => {
            let w = ooxml::word_fields::words(&condition::without_nested(instr));
            let n = custom::name(w.get(1).filter(|n| !n.starts_with('\\'))?);
            // OpenDocument would show the value without Word's picture.
            if n.is_empty() || kind == "DOCVARIABLE" && with_picture(&w) {
                return None;
            }
            if kind == "DOCVARIABLE" { Field::Variable(n, None) } else { Field::Property(n, None) }
        }
        _ => return None,
    })
}
/// Whether an instruction says how to write a number or a date.
pub(super) fn with_picture(words: &[String]) -> bool {
    words.iter().skip(2).any(|w| w.starts_with("\\#") || w.starts_with("\\@"))
}
/// The simple instruction of one of these fields.
pub(super) fn instruction(f: &Field) -> Option<String> {
    let quoted = |n: &str| n.replace('\\', "\\\\").replace('"', "\\\"");
    Some(match f {
        Field::Variable(n, _) => format!(" DOCVARIABLE \"{}\" ", quoted(n)),
        Field::Property(n, _) => format!(" DOCPROPERTY \"{}\" ", quoted(n)),
        Field::OdfCondition(c) => condition::keep(c),
        Field::Odf(f) => f.word(),
        _ => return None,
    })
}
/// The contents of the runs of a condition that shows `text`.
pub(super) fn condition_runs(c: &Condition, text: &str) -> Vec<String> {
    let mark = |k: &str| format!("<w:fldChar w:fldCharType=\"{k}\"/>");
    c.marks(text)
        .into_iter()
        .map(|m| match m {
            Mark::Begin => mark("begin"),
            Mark::Separate => mark("separate"),
            Mark::End => mark("end"),
            Mark::Instruction(s) => format!("<w:instrText xml:space=\"preserve\">{}</w:instrText>", xml_escape(&s)),
            Mark::Text(s) => format!("<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(&s)),
        })
        .collect()
}
/// `w:docVars` of the settings.
pub(super) fn doc_vars(d: &Doc) -> String {
    if d.variables.is_empty() {
        return String::new();
    }
    let v: String = d
        .variables
        .iter()
        .map(|v| {
            // To be there if it is saved as an ODT again.
            let typed = v.typed.as_ref().map(|t| format!(" ro:type=\"{}\" ro:currency=\"{}\" ro:value=\"{}\"", t.kind, xml_escape(&t.currency), xml_escape(&t.value))).unwrap_or_default();
            format!("<w:docVar w:name=\"{}\" w:val=\"{}\"{typed}/>", xml_escape(&v.name), xml_escape(&v.value))
        })
        .collect();
    format!("<w:docVars>{v}</w:docVars>")
}
/// What is shown by some pieces of text, fields included.
pub(super) fn shown(v: &[Ins]) -> String {
    v.iter()
        .filter_map(|i| match i {
            Ins::Text { t, .. } | Ins::Field { text: t, .. } => Some(t.as_str()),
            Ins::Tab { .. } => Some("\t"),
            _ => None,
        })
        .collect()
}
/// Whether OpenDocument has a way to say this condition.
pub(super) fn fits_odf(c: &Condition) -> bool {
    c.to_odf("a", "b").is_some()
}

// ---------- OpenDocument ----------

/// The name of a database and of its table, as they go before the ones of the columns.
pub(super) fn source_names(d: &Doc) -> (String, String) {
    let Some(m) = &d.merge_source else {
        return d.merge_database.as_ref().map_or_else(|| ("Datos".into(), "Datos".into()), |b| (b[0].clone(), b[1].clone()));
    };
    let file = m.url.rsplit(['/', '\\']).next().unwrap_or("");
    let base = file.rsplit_once('.').map_or(file, |x| x.0).replace("%20", " ");
    let base = if base.is_empty() { "Datos".to_string() } else { base };
    // A text file has no sheets: its table is the file.
    let table = if m.sheet.is_empty() { base.clone() } else { m.sheet.clone() };
    (base, table)
}
/// A variable that is not text shows what its first field does.
pub(super) fn first_shown(d: &mut Doc, f: &Field, text: &str) {
    if let (Field::Variable(n, _), false) = (f, text.trim().is_empty()) {
        if let Some(v) = d.variables.iter_mut().find(|v| v.name == *n) {
            if v.typed.as_ref().is_some_and(|t| t.value == v.value) {
                v.value = Variable::new(n, text).map(|x| x.value).unwrap_or_default();
            }
        }
    }
}
/// The attribute with a value of a type.
fn value_name(kind: &str) -> &'static str {
    match kind {
        "float" | "percentage" | "currency" => "office:value",
        "boolean" => "office:boolean-value",
        "date" => "office:date-value",
        "time" => "office:time-value",
        _ => "office:string-value",
    }
}
/// What LibreOffice calls a format Excel does not have.
pub(super) const BOOLEAN: &str = "BOOLEAN";
/// Excel's code for a data style; `find` gives those it takes parts from.
pub(super) fn number_code<'a>(e: &'a E, find: &dyn Fn(&str) -> Option<&'a E>) -> Option<String> {
    if e.is("number:boolean-style") {
        return Some(BOOLEAN.into());
    }
    let name = |e: &E| e.attr("style:name").unwrap_or_default().to_string();
    let mut v = HashMap::from([(name(e), node(e, 0))]);
    for m in e.children("style:map").take(3) {
        if let Some(x) = m.attr("style:apply-style-name").and_then(find) {
            v.insert(name(x), node(x, 0));
        }
    }
    crate::sheets::numbers::code(&name(e), &v).filter(|c| c.len() <= 1000)
}
fn node(e: &E, depth: usize) -> Node {
    let mut n = Node::default();
    n.name = e.n.rsplit(':').next().unwrap_or_default().into();
    n.text = e.h.iter().filter_map(|h| if let H::T(t) = h { Some(t.as_str()) } else { None }).collect();
    for (k, v) in &e.a {
        n.set_attr(k, v);
    }
    if depth < 5 {
        n.children = e.elems().take(100).map(|x| node(x, depth + 1)).collect();
    }
    n
}
/// The user fields declared below an element and the properties of `office:meta`.
pub(super) fn read_declared(content: &E, meta: &E, d: &mut Doc) {
    if let Some(x) = content.path(&["office:body", "office:text", "text:user-field-decls"]) {
        for f in x.children("text:user-field-decl").take(custom::MAX) {
            let kind = f.attr("office:value-type").unwrap_or_default();
            let value = f.attr(value_name(kind)).or_else(|| ["office:string-value", "office:value", "office:boolean-value", "office:date-value", "office:time-value"].iter().find_map(|k| f.attr(k)));
            let Some(v) = Variable::new(f.attr("text:name").unwrap_or_default(), value.unwrap_or_default()) else { continue };
            if !d.variables.iter().any(|x| x.name == v.name) {
                let value = v.value.clone();
                d.variables.push(v.of_type(kind, f.attr("office:currency").unwrap_or_default(), &value));
            }
        }
    }
    d.properties = meta
        .children("meta:user-defined")
        .filter_map(|p| {
            let kind = match p.attr("meta:value-type") {
                Some("float") => Kind::Number,
                Some("boolean") => Kind::YesNo,
                Some("date") => Kind::Date,
                _ => Kind::Text,
            };
            Property::new(p.attr("meta:name")?, kind, &p.text())
        })
        .take(custom::MAX)
        .collect();
}
/// The field of an element, if it is one of these.
pub(super) fn odf_field(x: &E, d: &Doc, table: Option<&str>) -> Option<Field> {
    let name = || Some(custom::name(x.attr("text:name")?)).filter(|n| !n.is_empty());
    Some(match x.n.as_str() {
        "text:user-field-get" if x.attr("text:display") == Some("formula") => return None,
        "text:user-field-get" | "text:user-field-input" => Field::Variable(name()?, None),
        "text:user-defined" => Field::Property(name()?, None),
        "text:conditional-text" => {
            let at = |k: &str| x.attr(k).unwrap_or_default().to_string();
            let odf = [at("text:condition"), at("text:string-value-if-true"), at("text:string-value-if-false")];
            if odf[0].is_empty() || odf.iter().map(String::len).sum::<usize>() > condition::MAX_INSTRUCTION / 3 {
                return None;
            }
            let user = |n: &str| d.variables.iter().any(|v| v.name == n);
            match Condition::from_odf(&odf[0], &odf[1], &odf[2], table, &user) {
                Some(c) => Field::If(Box::new(c)),
                None => Field::OdfCondition(Box::new(odf)),
            }
        }
        _ => return None,
    })
}
/// The user fields that a text uses, with what each one shows, to declare them all.
#[derive(Default)]
pub(super) struct Used {
    /// Those the document has not got a value for.
    more: BTreeMap<String, String>,
    /// The name each one is declared with, by the name in lower case.
    names: HashMap<String, String>,
    /// Of the properties, their places.
    properties: HashMap<String, usize>,
    ready: bool,
}
impl Used {
    /// The name as it is declared: Word does not look at the case.
    fn declared(&mut self, n: &str, text: &str, d: &Doc) -> String {
        self.prepare(d);
        let more = &mut self.more;
        let name = self.names.entry(n.to_lowercase()).or_insert_with(|| {
            more.insert(n.into(), text.into());
            n.into()
        });
        name.clone()
    }
    fn prepare(&mut self, d: &Doc) {
        if !std::mem::replace(&mut self.ready, true) {
            for v in &d.variables {
                self.names.entry(v.name.to_lowercase()).or_insert_with(|| v.name.clone());
            }
            for (i, p) in d.properties.iter().enumerate() {
                self.properties.entry(p.name.to_lowercase()).or_insert(i);
            }
        }
    }
    /// `text:user-field-decls`, if there is any.
    pub fn declarations(&self, d: &Doc) -> String {
        if self.more.is_empty() && d.variables.is_empty() {
            return String::new();
        }
        let mut o = String::from("<text:user-field-decls>");
        for (n, v, typed) in d.variables.iter().map(|v| (&v.name, &v.value, v.typed.as_ref())).chain(self.more.iter().map(|(n, v)| (n, v, None))) {
            // Whole numbers can be used in the formulas of LibreOffice; others would change how they look.
            let value = if let Some(t) = typed {
                let currency = if t.currency.is_empty() { String::new() } else { format!(" office:currency=\"{}\"", xml_escape(&t.currency)) };
                format!("office:value-type=\"{}\"{currency} {}=\"{}\"", t.kind, value_name(&t.kind), xml_escape(&t.value))
            } else if v.parse::<i32>().is_ok_and(|n| n.to_string() == *v) { format!("office:value-type=\"float\" office:value=\"{v}\"") } else { format!("office:value-type=\"string\" office:string-value=\"{}\"", xml_escape(v)) };
            let _ = write!(o, "<text:user-field-decl {value} text:name=\"{}\"/>", xml_escape(n));
        }
        o + "</text:user-field-decls>"
    }
    /// One of these fields as it goes in the text. `None` if OpenDocument does not have it.
    pub fn odf(&mut self, f: &Field, text: &str, style: Option<&str>, d: &Doc) -> Option<String> {
        let t = xml_escape(text);
        // The format of a value that is there no more says nothing.
        let style = |on: bool| style.filter(|_| on).map(|s| format!(" style:data-style-name=\"{s}\"")).unwrap_or_default();
        Some(match f {
            Field::Variable(n, _) => {
                let n = self.declared(n, text, d);
                let typed = d.variables.iter().any(|v| v.typed.is_some() && v.name == n);
                format!("<text:user-field-get text:name=\"{}\"{}>{t}</text:user-field-get>", xml_escape(&n), style(typed))
            }
            Field::Property(n, _) => {
                self.prepare(d);
                let known = self.properties.get(&n.to_lowercase()).map(|i| &d.properties[*i]);
                // LibreOffice shows nothing for one it does not find, unless its text is fixed.
                let fixed = if known.is_none() { " text:fixed=\"true\"" } else { "" };
                format!("<text:user-defined text:name=\"{}\"{fixed}{}>{t}</text:user-defined>", xml_escape(known.map_or(n, |p| &p.name)), style(known.is_some()))
            }
            Field::If(_) | Field::OdfCondition(_) => {
                let [c, yes, no] = match f {
                    Field::If(c) => {
                        let (base, table) = source_names(d);
                        c.each_field(&mut |i| {
                            if let Some(Field::Variable(n, _)) = word_field(i) {
                                self.declared(&n, "", d);
                            }
                        });
                        c.to_odf(&base, &table)?
                    }
                    Field::OdfCondition(c) => (**c).clone(),
                    _ => return None,
                };
                format!("<text:conditional-text text:condition=\"{}\" text:string-value-if-true=\"{}\" text:string-value-if-false=\"{}\">{t}</text:conditional-text>", xml_escape(&c), xml_escape(&yes), xml_escape(&no))
            }
            _ => return None,
        })
    }
}
/// `meta:user-defined` of the properties.
pub(super) fn odf_properties(d: &Doc) -> String {
    d.properties
        .iter()
        .map(|p| {
            let kind = match p.kind {
                Kind::Text => "",
                Kind::Number => " meta:value-type=\"float\"",
                Kind::YesNo => " meta:value-type=\"boolean\"",
                Kind::Date => " meta:value-type=\"date\"",
            };
            format!("<meta:user-defined meta:name=\"{}\"{kind}>{}</meta:user-defined>", xml_escape(&p.name), xml_escape(p.value.trim_end_matches('Z')))
        })
        .collect()
}
