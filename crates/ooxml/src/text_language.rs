//! Language that new text is marked with. The application sets the one in its preferences.
use std::sync::{Arc, RwLock};

/// The one the built-in parts are written with.
const WRITTEN: &str = "es-ES";
static CURRENT: RwLock<Option<Arc<str>>> = RwLock::new(None);

/// `tag` is like `en-GB`; anything that is not a language tag is ignored.
pub fn set_text_language(tag: &str) {
    if (2..=35).contains(&tag.len()) && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = Some(tag.into());
    }
}
pub fn text_language() -> Arc<str> {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| WRITTEN.into())
}
/// A built-in part with its text marked in the current language.
pub fn in_text_language(part: String) -> String {
    let l = text_language();
    if &*l == WRITTEN {
        return part;
    }
    part.replace("lang=\"es-ES\"", &format!("lang=\"{l}\"")).replace("<w:lang w:val=\"es-ES\"", &format!("<w:lang w:val=\"{l}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_language_tags() {
        assert_eq!(&*text_language(), "es-ES");
        set_text_language("en-GB");
        for bad in ["", "e", "en\"/><x a=\"", "en GB"] {
            set_text_language(bad);
            assert_eq!(&*text_language(), "en-GB", "{bad}");
        }
        assert_eq!(in_text_language("<a:rPr lang=\"es-ES\"/><w:lang w:val=\"es-ES\" w:bidi=\"ar-SA\"/>".into()), "<a:rPr lang=\"en-GB\"/><w:lang w:val=\"en-GB\" w:bidi=\"ar-SA\"/>");
    }
}
