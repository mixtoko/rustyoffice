//! Video and sound clips between PPTX and ODP. Both keep a clip as a picture (its poster frame)
//! plus the media file: PowerPoint links it from the picture (`a:videoFile`/`a:audioFile` and
//! `p14:media`), LibreOffice puts a `draw:plugin` next to the `draw:image` in the frame.
use ooxml::xml::Node;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    /// The media file, among the presentation's media.
    pub middle: usize,
    pub video: bool,
}

const P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
pub const REL_MEDIA: &str = "http://schemas.microsoft.com/office/2007/relationships/media";

/// Relationship ids of the media in a picture's `p:nvPr`, and whether it is a video.
pub fn pptx_ids(nvpr: &Node) -> Option<(Vec<String>, bool)> {
    let link = nvpr.children.iter().find(|h| matches!(&*h.name, "videoFile" | "audioFile" | "quickTimeFile"));
    let mut ids: Vec<String> = vec![];
    if let Some(m) = nvpr.find("media") {
        ids.extend(m.rel("embed").map(String::from));
    }
    ids.extend(link.and_then(|e| e.rel("link")).map(String::from));
    if ids.is_empty() {
        return None;
    }
    Some((ids, link.is_none_or(|e| !e.is("audioFile"))))
}
/// What goes into a clip picture's `p:nvPr`, with the relationships of the link and the media.
pub fn pptx_nvpr(c: &Clip, link: &str, media: &str) -> String {
    let k = if c.video { "videoFile" } else { "audioFile" };
    format!("<a:{k} r:link=\"{link}\"/><p:extLst><p:ext uri=\"{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}\"><p14:media xmlns:p14=\"{P14}\" r:embed=\"{media}\"/></p:ext></p:extLst>")
}
/// Click on the picture plays it in PowerPoint.
pub const PPTX_CLICK: &str = "<a:hlinkClick r:id=\"\" action=\"ppaction://media\"/>";

/// The `draw:plugin` LibreOffice writes for a clip.
pub fn odp_plugin(href: &str) -> String {
    format!(
        "<draw:plugin xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\" draw:mime-type=\"application/vnd.sun.star.media\"><draw:param draw:name=\"Loop\" draw:value=\"false\"/><draw:param draw:name=\"Mute\" draw:value=\"false\"/><draw:param draw:name=\"VolumeDB\" draw:value=\"0\"/><draw:param draw:name=\"Zoom\" draw:value=\"fit\"/></draw:plugin>",
        super::dom::xml_escape(href)
    )
}
/// Whether a media file is a video, by its extension.
pub fn is_video(ext: &str) -> bool {
    !matches!(ext, "mp3" | "wav" | "m4a" | "aac" | "ogg" | "oga" | "flac" | "wma" | "mid" | "midi" | "aif" | "aiff" | "opus")
}
/// Media type of a video or sound file.
pub fn mime(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "mpg" | "mpeg" => "video/mpeg",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mkv" => "video/x-matroska",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "flac" => "audio/flac",
        "wma" => "audio/x-ms-wma",
        "mid" | "midi" => "audio/midi",
        "aif" | "aiff" => "audio/aiff",
        _ => return None,
    })
}

/// Where a sound goes in an ODP. LibreOffice shows its file name, so it keeps the one it had, but
/// it does not find the ones whose address has to escape something.
pub fn sound_path(k: usize, name: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .take(100)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') => c,
            _ => '_',
        })
        .collect();
    let name = name.trim_start_matches('.');
    let ext = if name.to_ascii_lowercase().ends_with(".wav") { "" } else { ".wav" };
    format!("Media/{k}/{}{ext}", if name.is_empty() { "sound" } else { name })
}
/// The address of a sound inside the file.
pub fn href(path: &str) -> String {
    format!("vnd.sun.star.Package:{path}")
}
/// The path an address says (`%20` is a space).
pub fn unhref(h: &str) -> String {
    let inside = "vnd.sun.star.package:";
    let h = h.get(..inside.len()).filter(|p| p.eq_ignore_ascii_case(inside)).map_or(h, |p| &h[p.len()..]);
    let b = h.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let two = b.get(i + 1..i + 3).and_then(|x| std::str::from_utf8(x).ok()).and_then(|x| u8::from_str_radix(x, 16).ok());
        match two.filter(|_| b[i] == b'%') {
            Some(c) => {
                v.push(c);
                i += 3;
            }
            None => {
                v.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&v).into_owned()
}
/// The file name an address ends with.
pub fn file_name(h: &str) -> String {
    unhref(h).rsplit(['/', '\\']).next().unwrap_or_default().chars().take(200).collect()
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
