//! OpenDocument (ODT, ODS and ODP): in-memory conversion to and from the Office formats.
//!
//! The engines (`document`, `spreadsheet`, `presentation`) only understand OOXML. On open, an ODF file is
//! translated to its Office equivalent without touching the disk; on save as ODF, it is translated back.
//! Whatever cannot be translated, or is approximated, is reported in `warnings`.
mod allowance;
mod chart;
pub mod macros;
mod names;
pub mod objects;
mod outside;
pub mod sheets;
pub mod slides;
mod sound;
mod image_map;
mod left_behind;
pub mod repack;
pub mod text;
mod theme_color;
pub mod unknown;
pub mod vector;
pub mod versions;

pub use ooxml::CUT;

/// Result of a conversion.
#[derive(Debug, Default)]
pub struct Converted {
    /// The converted file, whole (a ZIP).
    pub bytes: Vec<u8>,
    /// What could not be translated or was approximated, in short sentences for the user.
    pub warnings: Vec<String>,
}
pub type ConvResult = Result<Converted, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Sheet,
    Presentation,
    /// OpenDocument Drawing (ODG): pages of free shapes, read with the presentation translator.
    Drawing,
}

/// Kind of a packaged ODF file from its contents (the `mimetype` entry), or `None` if it is not one.
pub fn kind(b: &[u8]) -> Option<Kind> {
    // The standard requires `mimetype` as the first entry, uncompressed: the name sits at byte 30.
    let saved = b.get(8..10) == Some(&[0, 0]);
    let m = if b.starts_with(b"PK\x03\x04") && saved && b.get(30..38) == Some(b"mimetype") {
        let extra = u16::from_le_bytes([b[28], b[29]]) as usize;
        let begin = 38 + extra;
        b.get(begin..(begin + 80).min(b.len())).map(|s| String::from_utf8_lossy(s).into_owned())
    } else {
        None
    };
    let m = match m {
        Some(m) => m,
        None => {
            let mut q = ooxml::Package::from_bytes(b.to_vec()).ok()?;
            String::from_utf8(q.part("mimetype").ok()?).ok()?
        }
    };
    let m = m.trim_start();
    for (p, t) in [
        ("application/vnd.oasis.opendocument.text", Kind::Text),
        ("application/vnd.oasis.opendocument.spreadsheet", Kind::Sheet),
        ("application/vnd.oasis.opendocument.presentation", Kind::Presentation),
        ("application/vnd.oasis.opendocument.graphics", Kind::Drawing),
    ] {
        // Templates too: `…text-template`, etc.
        if m.starts_with(p) {
            return Some(t);
        }
    }
    None
}

#[cfg(test)]
mod signature_line_tests;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kind_by_content() {
        let mut q = ooxml::Package::new(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet")]);
        assert_eq!(kind(&q.write().unwrap()), Some(Kind::Sheet));
        let mut q = ooxml::Package::new(&[("[Content_Types].xml", "<Types/>")]);
        assert_eq!(kind(&q.write().unwrap()), None);
        assert_eq!(kind(b"no es un zip"), None);
        let mut q = ooxml::Package::new(&[("mimetype", "application/vnd.oasis.opendocument.graphics-template")]);
        assert_eq!(kind(&q.write().unwrap()), Some(Kind::Drawing));
    }
}

/// A part of one as a percentage, with the hundredths that OpenDocument allows. LibreOffice rounds them.
pub(crate) fn percent(part: f64) -> f64 {
    (part * 10_000.).round() / 100.
}

/// A picture of a white pixel and a dark one.
#[cfg(test)]
pub(crate) fn two_pixels() -> Vec<u8> {
    render::image_write::fast_png(&[255, 255, 255, 255, 9, 9, 9, 255], 2, 1).unwrap()
}
/// The opacity of the first pixel of each picture of a file, from less to more.
#[cfg(test)]
pub(crate) fn first_pixels(file: &[u8]) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(file.to_vec()).unwrap();
    let mut v: Vec<u8> = q.names().filter(|n| n.ends_with(".png") && !n.starts_with("Thumbnails")).map(String::from).collect::<Vec<_>>().into_iter().map(|n| render::image_read::decode(&q.part(&n).unwrap()).unwrap().into_rgba8().get_pixel(0, 0).0[3]).collect();
    v.sort();
    v
}
