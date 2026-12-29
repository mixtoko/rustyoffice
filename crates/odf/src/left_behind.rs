//! What an ODT or an ODP has and neither Office nor this program do: it is looked for as it is read, so
//! that it can be said.

/// An element of a file: its name and its attributes.
pub(crate) type Seen<'a> = (&'a str, &'a dyn Fn(&str) -> Option<&'a str>);

pub(crate) const MACRO: &str = "Los campos que ejecutan una macro se quedan solo con su texto.";
pub(crate) const DDE: &str = "Los enlaces DDE se quedan con su último contenido.";
pub(crate) const PAGES: &str = "Los marcos que enseñan una página web u otro archivo no se convierten.";
pub(crate) const FILMS: &str = "De los vídeos y los sonidos de un texto solo queda su imagen, si tienen una.";

/// What is said of an element of a text.
pub(crate) fn in_text((name, _): Seen) -> Option<&'static str> {
    Some(match name {
        "text:execute-macro" => MACRO,
        "text:dde-connection" => DDE,
        "draw:floating-frame" => PAGES,
        "draw:plugin" | "draw:applet" => FILMS,
        _ => return None,
    })
}

/// Of one of a slide.
pub(crate) fn in_slides((name, attr): Seen) -> Option<&'static str> {
    Some(match name {
        "draw:floating-frame" => PAGES,
        "draw:enhanced-geometry" if attr("draw:extrusion") == Some("true") => "las formas con volumen (extrusión) de LibreOffice quedan planas",
        "script:event-listener" => "lo que ejecuta una macro al pulsarlo deja de hacerlo",
        // What an object does when it is clicked and only LibreOffice knows.
        "presentation:event-listener" if matches!(attr("presentation:action"), Some("fade-out" | "hide" | "move" | "verb")) => "las formas que se ocultan o se mueven al pulsarlas dejan de hacerlo",
        _ => return None,
    })
}
