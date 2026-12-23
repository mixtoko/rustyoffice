//! Names that the built-in parts give to layouts, placeholders and new objects: other programs
//! show them, so they are written in the language of the interface. The application says how.
use std::sync::RwLock;

/// Those that are not shown anywhere in the interface too, for its tables to have them.
pub const NAMES: [&str; 6] = ["Subtítulo", "Contenido izquierdo", "Contenido derecho", "Imagen de la diapositiva", "Título y contenido", "Grupo"];

static TRANSLATE: RwLock<Option<fn(&str) -> String>> = RwLock::new(None);

pub fn set_own_names(translate: fn(&str) -> String) {
    *TRANSLATE.write().unwrap_or_else(|e| e.into_inner()) = Some(translate);
}
/// A name of ours, written in Spanish in the code, ready for an attribute.
pub fn own_name(name: &str) -> String {
    let f = *TRANSLATE.read().unwrap_or_else(|e| e.into_inner());
    crate::tree::escape(&f.map_or_else(|| name.to_string(), |f| f(name)))
}
