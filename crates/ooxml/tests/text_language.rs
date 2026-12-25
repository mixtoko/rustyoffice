//! Apart from the others: the language is one for the whole process.
use ooxml::{in_text_language, set_text_language, text_language};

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
