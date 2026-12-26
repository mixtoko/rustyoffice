//! The protection of a document outside DOCX. ODT has only that of forms and one that opens it to be
//! read, and none of them with a password: the rest goes in an item that other programs pass over.
use super::dom::xml_escape;
use super::model::Doc;
use ooxml::protection::{Allows, Protection};

const FORMS: &str = "ProtectForm";
const READ: &str = "LoadReadonly";
/// The attributes of `w:documentProtection`, one after another.
const WHOLE: &str = "WordProtection";

pub(super) fn to_odt(d: &Doc) -> String {
    let Some(p) = &d.protection else { return String::new() };
    let is = |n: &str, kind: &str, v: &str| format!("<config:config-item config:name=\"{n}\" config:type=\"{kind}\">{}</config:config-item>", xml_escape(v));
    let plain = match p.allows {
        Allows::Forms => is(FORMS, "boolean", "true"),
        Allows::Nothing => is(READ, "boolean", "true"),
        Allows::Comments | Allows::Tracked => String::new(),
    };
    if !plain.is_empty() && !p.has_password() {
        return plain;
    }
    let v: Vec<String> = p.attributes().iter().map(|(k, v)| format!("{k}={v}")).collect();
    plain + &is(WHOLE, "string", &v.join("|"))
}
pub(super) fn from_odt(item: &dyn Fn(&str) -> Option<String>) -> Option<Protection> {
    if let Some(w) = item(WHOLE) {
        let v: Vec<(&str, &str)> = w.split('|').filter_map(|x| x.split_once('=')).take(20).collect();
        if let Some(p) = Protection::read(&|k| v.iter().find(|x| x.0 == k).map(|x| x.1)) {
            return Some(p);
        }
    }
    let on = |n: &str| item(n).is_some_and(|v| v.trim() == "true");
    [(FORMS, Allows::Forms), (READ, Allows::Nothing)].into_iter().find(|x| on(x.0)).map(|x| Protection::new(x.1, ""))
}
pub(super) fn to_rtf(d: &Doc) -> &'static str {
    match d.protection.as_ref().map(|p| p.allows) {
        None => "",
        Some(Allows::Forms) => "\\formprot",
        Some(Allows::Nothing) => "\\readprot\\enforceprot1\\protlevel3",
        Some(Allows::Comments) => "\\annotprot\\enforceprot1\\protlevel1",
        Some(Allows::Tracked) => "\\revprot\\enforceprot1\\protlevel0",
    }
}
/// What an RTF leaves out of it.
pub(super) fn said_in_rtf(d: &mut Doc) {
    if d.protection.as_ref().is_some_and(|p| p.has_password()) {
        d.warn("En RTF la protección del documento va sin su contraseña: cualquiera puede quitarla.");
    }
}
