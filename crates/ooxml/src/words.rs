//! The words the program writes into documents (the names of new objects, of layouts, of
//! authors without one) in the language of the interface, which is the program's to know.
use std::sync::OnceLock;

type Translate = fn(&'static str) -> &'static str;
static TRANSLATE: OnceLock<Translate> = OnceLock::new();

/// What gives each word in the language of the interface; until then they stay in Spanish.
pub fn set_words(f: Translate) {
    let _ = TRANSLATE.set(f);
}
/// A Spanish word of the program as it goes into a document, also in an attribute: no language
/// has marks of XML in them.
pub fn word(es: &'static str) -> &'static str {
    TRANSLATE.get().map_or(es, |f| f(es))
}
/// The same with a number after it: «Imagen 3».
pub fn numbered(es: &'static str, n: impl std::fmt::Display) -> String {
    format!("{} {n}", word(es))
}
