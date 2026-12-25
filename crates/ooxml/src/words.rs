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
/// The five levels of text in the body of a new slide master, with the prefix `a`: each one is there to
/// be chosen and given its look, which the slides take. Slides do not show them.
pub fn body_levels() -> String {
    let texts = [word("Haga clic para cambiar el estilo del texto"), word("Segundo nivel"), word("Tercer nivel"), word("Cuarto nivel"), word("Quinto nivel")];
    let level = |n: usize| if n == 0 { String::new() } else { format!("<a:pPr lvl=\"{n}\"/>") };
    texts.iter().enumerate().map(|(n, t)| format!("<a:p>{}<a:r><a:rPr lang=\"es-ES\"/><a:t>{t}</a:t></a:r></a:p>", level(n))).collect()
}
/// The same for its title. It cannot be left empty: LibreOffice takes the letters of the titles of new
/// slides from what is written in it, and without a word they are of 18 points.
pub fn title_line() -> String {
    format!("<a:p><a:r><a:rPr lang=\"es-ES\"/><a:t>{}</a:t></a:r></a:p>", word("Haga clic para cambiar el estilo del título"))
}
/// The same with a number after it: «Imagen 3».
pub fn numbered(es: &'static str, n: impl std::fmt::Display) -> String {
    format!("{} {n}", word(es))
}
