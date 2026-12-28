//! The name that a file says of itself, in the fields of its text or of its slides: it is the one it is
//! saved with, also in a copy, and the open document goes on with its own.
use super::*;

/// What a text was told of where it is, to tell it again.
pub(super) struct Was(Option<std::sync::Arc<str>>);

/// Tells a document that it is in `path` while it is written there.
pub(super) fn lend(p: &mut Tab, path: &Path) -> Was {
    let path = crate::mcp::shown(path).to_string_lossy().into_owned();
    match &mut p.view {
        View::Word(v) => Was(v.editor_mut().and_then(|e| e.doc.field_data.path.replace(path.into()))),
        View::Slides(v) => {
            if let Some(e) = v.editor.as_mut() {
                e.set_path(Some(&path));
            }
            Was(None)
        }
        _ => Was(None),
    }
}
pub(super) fn give_back(p: &mut Tab, was: Was) {
    if let View::Word(v) = &mut p.view {
        if let Some(e) = v.editor_mut() {
            e.doc.field_data.path = was.0;
        }
        return;
    }
    super::impress::names::tell(p);
}

#[cfg(test)]
#[path = "saved_name_tests.rs"]
mod tests;
