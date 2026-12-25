//! Language that new text is marked with. The application sets the one in its preferences.
use std::sync::{Arc, RwLock};

/// The one the built-in parts are written with.
const WRITTEN: &str = "es-ES";
static CURRENT: RwLock<Option<Arc<str>>> = RwLock::new(None);

/// `tag` is like `en-GB`; anything that is not a language tag is ignored.
pub fn set_text_language(tag: &str) {
    if is_tag(tag) {
        *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(tag.into());
    }
}
fn is_tag(tag: &str) -> bool {
    (2..=35).contains(&tag.len()) && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
pub fn text_language() -> Arc<str> {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| WRITTEN.into())
}
/// A built-in part with its text marked in the current language.
pub fn in_text_language(part: String) -> String {
    marked(part, &text_language())
}
fn marked(part: String, l: &str) -> String {
    if l == WRITTEN {
        return part;
    }
    part.replace("lang=\"es-ES\"", &format!("lang=\"{l}\"")).replace("<w:lang w:val=\"es-ES\"", &format!("<w:lang w:val=\"{l}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Without setting it: the other tests, at the same time, write text in the one there is.
    #[test]
    fn only_language_tags() {
        assert_eq!(&*text_language(), "es-ES");
        assert!(is_tag("en-GB"));
        for bad in ["", "e", "en\"/><x a=\"", "en GB"] {
            assert!(!is_tag(bad), "{bad}");
        }
        assert_eq!(marked("<a:rPr lang=\"es-ES\"/><w:lang w:val=\"es-ES\" w:bidi=\"ar-SA\"/>".into(), "en-GB"), "<a:rPr lang=\"en-GB\"/><w:lang w:val=\"en-GB\" w:bidi=\"ar-SA\"/>");
    }
}
