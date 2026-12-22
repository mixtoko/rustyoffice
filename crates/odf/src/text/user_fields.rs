//! What a document keeps under a name (user fields, properties of its own) and the text that
//! depends on a condition, between Word and OpenDocument.
use super::dom::{xml_escape, E};
use super::model::{Doc, Field, Ins, MergeSource};
use ooxml::condition::{self, Condition, Mark};
use ooxml::custom::{self, Kind, Property};
use std::collections::BTreeMap;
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
        "ADDIN" => Field::OdfCondition(Box::new(condition::kept(instr)?)),
        "DOCVARIABLE" | "DOCPROPERTY" => {
            let n = custom::name(&ooxml::word_fields::words(&condition::without_nested(instr)).into_iter().nth(1).filter(|n| !n.starts_with('\\'))?);
            if n.is_empty() {
                return None;
            }
            if kind == "DOCVARIABLE" { Field::Variable(n) } else { Field::Property(n) }
        }
        _ => return None,
    })
}
/// The simple instruction of one of these fields.
pub(super) fn instruction(f: &Field) -> Option<String> {
    let quoted = |n: &str| n.replace('\\', "\\\\").replace('"', "\\\"");
    Some(match f {
        Field::Variable(n) => format!(" DOCVARIABLE \"{}\" ", quoted(n)),
        Field::Property(n) => format!(" DOCPROPERTY \"{}\" ", quoted(n)),
        Field::OdfCondition(c) => condition::keep(c),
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
    let v: String = d.variables.iter().map(|(n, v)| format!("<w:docVar w:name=\"{}\" w:val=\"{}\"/>", xml_escape(n), xml_escape(v))).collect();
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
pub(super) fn source_names(m: &MergeSource) -> (String, String) {
    let file = m.url.rsplit(['/', '\\']).next().unwrap_or("");
    let base = file.rsplit_once('.').map_or(file, |x| x.0).replace("%20", " ");
    let base = if base.is_empty() { "Datos".to_string() } else { base };
    // A text file has no sheets: its table is the file.
    let table = if m.sheet.is_empty() { base.clone() } else { m.sheet.clone() };
    (base, table)
}
/// The user fields declared below an element and the properties of `office:meta`.
pub(super) fn read_declared(content: &E, meta: &E, d: &mut Doc) {
    if let Some(x) = content.path(&["office:body", "office:text", "text:user-field-decls"]) {
        for f in x.children("text:user-field-decl").take(custom::MAX) {
            let n = custom::name(f.attr("text:name").unwrap_or_default());
            let v = ["office:string-value", "office:value", "office:boolean-value", "office:date-value", "office:time-value"].iter().find_map(|k| f.attr(k)).unwrap_or_default();
            if !n.is_empty() && !d.variables.iter().any(|x| x.0 == n) {
                d.variables.push((n, v.chars().take(custom::MAX_VALUE).collect()));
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
        "text:user-field-get" | "text:user-field-input" => Field::Variable(name()?),
        "text:user-defined" => Field::Property(name()?),
        "text:conditional-text" => {
            let at = |k: &str| x.attr(k).unwrap_or_default().to_string();
            let odf = [at("text:condition"), at("text:string-value-if-true"), at("text:string-value-if-false")];
            if odf[0].is_empty() || odf.iter().map(String::len).sum::<usize>() > condition::MAX_INSTRUCTION / 3 {
                return None;
            }
            let user = |n: &str| d.variables.iter().any(|v| v.0 == n);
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
pub(super) struct Used(BTreeMap<String, String>);
impl Used {
    /// The name as it is declared: Word does not look at the case.
    fn declared(&mut self, n: &str, text: &str, d: &Doc) -> String {
        let k = n.to_lowercase();
        if let Some(v) = d.variables.iter().find(|v| v.0.to_lowercase() == k) {
            return v.0.clone();
        }
        if let Some(v) = self.0.keys().find(|v| v.to_lowercase() == k) {
            return v.clone();
        }
        self.0.insert(n.into(), text.into());
        n.into()
    }
    /// `text:user-field-decls`, if there is any.
    pub fn declarations(&self, d: &Doc) -> String {
        if self.0.is_empty() && d.variables.is_empty() {
            return String::new();
        }
        let mut o = String::from("<text:user-field-decls>");
        for (n, v) in d.variables.iter().map(|v| (&v.0, &v.1)).chain(&self.0) {
            // Whole numbers can be used in the formulas of LibreOffice; others would change how they look.
            let value = if v.parse::<i32>().is_ok_and(|n| n.to_string() == *v) { format!("office:value-type=\"float\" office:value=\"{v}\"") } else { format!("office:value-type=\"string\" office:string-value=\"{}\"", xml_escape(v)) };
            let _ = write!(o, "<text:user-field-decl {value} text:name=\"{}\"/>", xml_escape(n));
        }
        o + "</text:user-field-decls>"
    }
    /// One of these fields as it goes in the text. `None` if OpenDocument does not have it.
    pub fn odf(&mut self, f: &Field, text: &str, d: &Doc) -> Option<String> {
        let t = xml_escape(text);
        Some(match f {
            Field::Variable(n) => format!("<text:user-field-get text:name=\"{}\">{t}</text:user-field-get>", xml_escape(&self.declared(n, text, d))),
            Field::Property(n) => {
                let k = n.to_lowercase();
                let known = d.properties.iter().find(|p| p.name.to_lowercase() == k);
                // LibreOffice shows nothing for one it does not find, unless its text is fixed.
                let fixed = if known.is_none() { " text:fixed=\"true\"" } else { "" };
                format!("<text:user-defined text:name=\"{}\"{fixed}>{t}</text:user-defined>", xml_escape(known.map_or(n, |p| &p.name)))
            }
            Field::If(_) | Field::OdfCondition(_) => {
                let [c, yes, no] = match f {
                    Field::If(c) => {
                        let (base, table) = source_names(&d.merge_source.clone().unwrap_or_default());
                        c.each_field(&mut |i| {
                            if let Some(Field::Variable(n)) = word_field(i) {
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
