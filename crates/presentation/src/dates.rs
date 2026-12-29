//! What automatic dates and times show here.

/// What a kind of field shows now, in a language (without one, that of new texts); `None` if it is
/// neither a date nor a time.
pub(crate) fn shown(kind: &str, language: Option<&str>) -> Option<String> {
    ooxml::shown_dates::shown(kind, &[language, Some(&crate::text_language())])
}
