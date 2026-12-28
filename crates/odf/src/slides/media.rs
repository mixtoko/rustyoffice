//! Video and sound clips between PPTX and ODP. Both keep a clip as a picture (its poster frame)
//! plus the media file: PowerPoint links it from the picture (`a:videoFile`/`a:audioFile` and
//! `p14:media`), LibreOffice puts a `draw:plugin` next to the `draw:image` in the frame.
use ooxml::xml::Node;

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    /// The media file, among the presentation's media.
    pub middle: usize,
    pub video: bool,
    pub play: Play,
    /// What only PowerPoint knows of it.
    pub more: Option<std::sync::Arc<More>>,
}
/// The part of a clip that plays, how it fades, its bookmarks and its subtitles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct More {
    /// What is left out at the start and at the end, in milliseconds.
    pub trim: (f64, f64),
    pub fade: (f64, f64),
    pub marks: Vec<(f64, String)>,
    pub tracks: Vec<Track>,
    /// The `uri` of the extension that the subtitles were in.
    pub uri: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Its file, among the presentation's media.
    pub middle: usize,
    pub label: String,
    pub lang: String,
}
/// Most bookmarks and subtitles of a clip, and the longest name of one.
const MOST: usize = 500;
const LONGEST: usize = 300;
/// A week: nothing plays for that long.
const LAST: f64 = 604_800_000.;
fn time(s: Option<&str>) -> f64 {
    s.and_then(|s| s.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).map_or(0., |v| (v.clamp(0., LAST) * 1000.).round() / 1000.)
}
/// `{8-4-4-4-12}`.
fn is_uri(s: &str) -> bool {
    s.len() == 38 && s.starts_with('{') && s.ends_with('}') && s[1..37].bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}
fn name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(LONGEST).collect()
}
impl More {
    fn some(self) -> Option<std::sync::Arc<More>> {
        (self != More::default()).then(|| self.into())
    }
    /// By the `p14:media` of a picture's `p:nvPr`; `file` finds a relationship among the media.
    pub fn of_nvpr(nvpr: &Node, file: &mut dyn FnMut(&str) -> Option<usize>) -> Option<std::sync::Arc<More>> {
        let m = nvpr.find("media")?;
        let two = |n: &str, a: &str, b: &str| m.child(n).map_or((0., 0.), |x| (time(x.attr(a)), time(x.attr(b))));
        let mut o = More { trim: two("trim", "st", "end"), fade: two("fade", "in", "out"), ..Default::default() };
        for b in m.child("bmkLst").into_iter().flat_map(|l| l.all_items("bmk")).take(MOST) {
            o.marks.push((time(b.attr("time")), name(b.attr("name").unwrap_or_default())));
        }
        m.walk(&mut |t| {
            if let Some(u) = t.attr("uri").filter(|u| t.is("ext") && t.child("tracksInfo").is_some() && is_uri(u)) {
                o.uri = u.to_string();
            }
            if t.is("track") && o.tracks.len() < MOST {
                if let Some(middle) = t.rel("embed").and_then(&mut *file) {
                    o.tracks.push(Track { middle, label: name(t.attr("label").unwrap_or_default()), lang: name(t.attr("lang").unwrap_or_default()) });
                }
            }
        });
        o.some()
    }
    /// By the parameters of a `draw:plugin`; `file` finds an address among the media.
    pub fn from_odp(plugin: &super::dom::El, file: &mut dyn FnMut(&str) -> Option<usize>) -> Option<std::sync::Arc<More>> {
        let mut o = More::default();
        for x in plugin.all_items("draw:param").take(3 * MOST) {
            let v = x.attr("draw:value").unwrap_or_default();
            let two = || v.split_once(' ').map_or((0., 0.), |(a, b)| (time(Some(a)), time(Some(b))));
            match x.attr("draw:name") {
                Some(TRIM) => o.trim = two(),
                Some(FADE) => o.fade = two(),
                Some(BOOKMARK) if o.marks.len() < MOST => {
                    let (at, n) = v.split_once(' ').unwrap_or((v, ""));
                    o.marks.push((time(Some(at)), name(n)));
                }
                Some(SUBTITLES_IN) if is_uri(v) => o.uri = v.to_string(),
                Some(SUBTITLES) if o.tracks.len() < MOST => {
                    // Its address, which has no spaces, its language and what it is called.
                    let mut p = v.splitn(3, ' ');
                    let (Some(h), lang, label) = (p.next(), p.next().unwrap_or_default(), p.next().unwrap_or_default()) else { continue };
                    if let Some(middle) = file(h) {
                        o.tracks.push(Track { middle, label: name(label), lang: name(lang) });
                    }
                }
                _ => {}
            }
        }
        o.some()
    }
    /// What goes in the `p14:media`; `rel` gives the relationship of a file of subtitles.
    fn pptx(&self, rel: &mut dyn FnMut(usize) -> String) -> String {
        use std::fmt::Write;
        let e = super::dom::xml_escape;
        let mut o = String::new();
        if self.trim != (0., 0.) {
            let _ = write!(o, "<p14:trim st=\"{}\" end=\"{}\"/>", self.trim.0, self.trim.1);
        }
        if self.fade != (0., 0.) {
            let _ = write!(o, "<p14:fade in=\"{}\" out=\"{}\"/>", self.fade.0, self.fade.1);
        }
        if !self.marks.is_empty() {
            o += "<p14:bmkLst>";
            for (at, n) in &self.marks {
                let _ = write!(o, "<p14:bmk name=\"{}\" time=\"{at}\"/>", e(n));
            }
            o += "</p14:bmkLst>";
        }
        if !self.tracks.is_empty() {
            let _ = write!(o, "<p14:extLst><p:ext uri=\"{}\"><p173:tracksInfo xmlns:p173=\"{P173}\" displayLoc=\"media\"><p173:trackLst>", if self.uri.is_empty() { TRACKS_EXT } else { &self.uri });
            for (k, t) in self.tracks.iter().enumerate() {
                let _ = write!(o, "<p173:track id=\"{{6D3A2E10-5C1B-4B7E-9F00-{:012X}}}\" label=\"{}\" lang=\"{}\" r:embed=\"{}\"/>", k + 1, e(&t.label), e(&t.lang), rel(t.middle));
            }
            o += "</p173:trackLst></p173:tracksInfo></p:ext></p14:extLst>";
        }
        o
    }
    /// The parameters that say it in a `draw:plugin`, with the address of each medium.
    fn odp(&self, address: &dyn Fn(usize) -> Option<String>) -> String {
        let mut o = String::new();
        let mut put = |n: &str, v: String| o += &format!("<draw:param draw:name=\"{n}\" draw:value=\"{}\"/>", super::dom::xml_escape(&v));
        for (n, (a, b)) in [(TRIM, self.trim), (FADE, self.fade)] {
            if (a, b) != (0., 0.) {
                put(n, format!("{a} {b}"));
            }
        }
        self.marks.iter().for_each(|(at, n)| put(BOOKMARK, format!("{at} {n}")));
        if !self.uri.is_empty() {
            put(SUBTITLES_IN, self.uri.clone());
        }
        for t in &self.tracks {
            if let Some(a) = address(t.middle) {
                put(SUBTITLES, format!("{a} {} {}", t.lang.replace(' ', "-"), t.label));
            }
        }
        o
    }
}
/// How a clip plays, besides when it starts (that is an effect).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    pub looping: bool,
    pub mute: bool,
    /// Slides it goes on for, with its own.
    pub slides: u32,
    /// Not seen on the slide during the show.
    pub hide: bool,
    /// In decibels, from the usual volume.
    pub volume: i32,
    /// It is the narration of its slide.
    pub narration: bool,
}
impl Default for Play {
    fn default() -> Self {
        Play { looping: false, mute: false, slides: 1, hide: false, volume: 0, narration: false }
    }
}
/// PowerPoint's usual volume, in thousandths of a per cent.
const VOLUME: f64 = 80_000.;
/// Parameters of `draw:plugin` for what ODF has no name for; other programs leave them alone.
const SLIDES: &str = "org.rustyoffice.Slides";
const HIDE: &str = "org.rustyoffice.HideInShow";
const NARRATION: &str = "org.rustyoffice.Narration";
const TRIM: &str = "org.rustyoffice.Trim";
const FADE: &str = "org.rustyoffice.Fade";
const BOOKMARK: &str = "org.rustyoffice.Bookmark";
const SUBTITLES: &str = "org.rustyoffice.Subtitles";
const SUBTITLES_IN: &str = "org.rustyoffice.SubtitlesIn";

impl Play {
    fn of_node(m: &Node) -> Play {
        let c = m.child("cTn");
        let yes = |k: &str| matches!(m.attr(k), Some("1" | "true"));
        Play {
            looping: c.and_then(|c| c.attr("repeatCount")).is_some_and(|r| r == "indefinite" || r.parse::<u32>().is_ok_and(|n| n > 1000)),
            mute: yes("mute"),
            slides: m.num::<u32>("numSld").unwrap_or(1).clamp(1, 999),
            hide: matches!(m.attr("showWhenStopped"), Some("0" | "false")),
            volume: m.num::<f64>("vol").map_or(0, |v| if v > 0. { (20. * (v / VOLUME).log10()).round().clamp(-40., 2.) as i32 } else { -40 }),
            narration: false,
        }
    }
    /// By the parameters of a `draw:plugin`.
    pub fn from_odp(plugin: &super::dom::El) -> Play {
        let mut p = Play::default();
        for x in plugin.all_items("draw:param").take(100) {
            let v = x.attr("draw:value").unwrap_or_default();
            match x.attr("draw:name") {
                Some("Loop") => p.looping = v == "true",
                Some("Mute") => p.mute = v == "true",
                Some("VolumeDB") => p.volume = v.parse::<i32>().unwrap_or(0).clamp(-40, 2),
                Some(SLIDES) => p.slides = v.parse::<u32>().unwrap_or(1).clamp(1, 999),
                Some(HIDE) => p.hide = v == "true",
                Some(NARRATION) => p.narration = v == "true",
                _ => {}
            }
        }
        p
    }
}
/// How the clips of a slide play, by the `cNvPr` id of each one.
pub fn plays(sld: &Node) -> std::collections::HashMap<u32, Play> {
    let mut m = std::collections::HashMap::new();
    if let Some(t) = sld.child("timing") {
        t.walk(&mut |x| {
            let Some(e) = x.child("cMediaNode").filter(|_| m.len() < 2000) else { return };
            if let Some(s) = e.path(&["tgtEl", "spTgt"]).and_then(|s| s.num::<u32>("spid")) {
                m.entry(s).or_insert_with(|| Play { narration: matches!(x.attr("isNarration"), Some("1" | "true")), ..Play::of_node(e) });
            }
        });
    }
    m
}
/// Tells the clips among some shapes how they play.
pub fn set_plays(v: &mut [super::model::Shape], m: &std::collections::HashMap<u32, Play>) {
    for f in v {
        if let super::model::Kind::Group(h) = &mut f.kind {
            set_plays(h, m);
        }
        if let (Some(c), Some(p)) = (&mut f.clip, f.id.and_then(|i| m.get(&i))) {
            c.play = *p;
        }
    }
}
/// The node of a slide's timing that says how a clip plays.
pub fn pptx_node(c: &Clip, spid: u32, id: u32) -> String {
    let p = &c.play;
    let k = if c.video { "video" } else { "audio" };
    let vol = (VOLUME * 10f64.powf(p.volume as f64 / 20.)).round().clamp(0., 100_000.);
    let mut a = format!(" vol=\"{}\"", if p.volume <= -40 { 0. } else { vol });
    if p.mute {
        a += " mute=\"1\"";
    }
    if p.slides > 1 {
        a += &format!(" numSld=\"{}\"", p.slides);
    }
    if p.hide {
        a += " showWhenStopped=\"0\"";
    }
    let again = if p.looping { " repeatCount=\"indefinite\"" } else { "" };
    let end = if c.video { "" } else { "<p:endCondLst><p:cond evt=\"onStopAudio\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:endCondLst>" };
    let narration = if p.narration && !c.video { " isNarration=\"1\"" } else { "" };
    format!("<p:{k}{narration}><p:cMediaNode{a}><p:cTn id=\"{id}\"{again} fill=\"hold\" display=\"0\"><p:stCondLst><p:cond delay=\"indefinite\"/></p:stCondLst>{end}</p:cTn><p:tgtEl><p:spTgt spid=\"{spid}\"/></p:tgtEl></p:cMediaNode></p:{k}>")
}

const P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
const P173: &str = "http://schemas.microsoft.com/office/powerpoint/2017/3/main";
/// For subtitles that do not say which one they were in.
const TRACKS_EXT: &str = "{6D3A2E10-5C1B-4B7E-9F00-000000000000}";
const REL_TRACK: &str = "http://schemas.microsoft.com/office/2017/06/relationships/track";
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
/// What goes into a clip picture's `p:nvPr`, with the relationships of the link and the media; `rel` gives that
/// of another of the media, by its type.
pub fn pptx_nvpr(c: &Clip, link: &str, media: &str, rel: &mut dyn FnMut(usize, &str) -> String) -> String {
    let more = c.more.as_ref().map_or(String::new(), |m| m.pptx(&mut |i| rel(i, REL_TRACK)));
    let more = if more.is_empty() { "/>".into() } else { format!(">{more}</p14:media>") };
    let k = if c.video { "videoFile" } else { "audioFile" };
    let narration = if c.play.narration { "<p:ext uri=\"{42D2F446-02D8-4167-A562-619A0277C38B}\"><p15:isNarration xmlns:p15=\"http://schemas.microsoft.com/office/powerpoint/2012/main\" val=\"1\"/></p:ext>" } else { "" };
    format!("<a:{k} r:link=\"{link}\"/><p:extLst><p:ext uri=\"{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}\"><p14:media xmlns:p14=\"{P14}\" r:embed=\"{media}\"{more}</p:ext>{narration}</p:extLst>")
}
/// Click on the picture plays it in PowerPoint.
pub const PPTX_CLICK: &str = "<a:hlinkClick r:id=\"\" action=\"ppaction://media\"/>";

/// The `draw:plugin` LibreOffice writes for a clip.
pub fn odp_plugin(href: &str, c: &Clip, address: &dyn Fn(usize) -> Option<String>) -> String {
    let p = &c.play;
    let mut more = c.more.as_ref().map_or(String::new(), |m| m.odp(address));
    if p.slides > 1 {
        more += &format!("<draw:param draw:name=\"{SLIDES}\" draw:value=\"{}\"/>", p.slides);
    }
    if p.hide {
        more += &format!("<draw:param draw:name=\"{HIDE}\" draw:value=\"true\"/>");
    }
    if p.narration {
        more += &format!("<draw:param draw:name=\"{NARRATION}\" draw:value=\"true\"/>");
    }
    format!(
        "<draw:plugin xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\" draw:mime-type=\"application/vnd.sun.star.media\"><draw:param draw:name=\"Loop\" draw:value=\"{}\"/><draw:param draw:name=\"Mute\" draw:value=\"{}\"/><draw:param draw:name=\"VolumeDB\" draw:value=\"{}\"/><draw:param draw:name=\"Zoom\" draw:value=\"fit\"/>{more}</draw:plugin>",
        super::dom::xml_escape(href),
        p.looping,
        p.mute,
        p.volume
    )
}
/// The card of a clip that comes without a frame, for a box of that size: a strip of film or a dark
/// ground, with the mark that the program puts over it. A name for it, and what makes its PNG.
pub fn card(w: i64, h: i64, video: bool) -> (String, impl FnOnce() -> Option<Vec<u8>>) {
    // Of a few shapes only, however many clips there are.
    let ratio = (h.max(1) as f64 / w.max(1) as f64).clamp(0.1, 2.);
    let high = (CARD as f64 * ratio / 16.).round().max(1.) as usize * 16;
    (format!("card {high} {video}"), move || card_png(high, video))
}
/// How wide a card is, in pixels.
const CARD: usize = 480;
fn card_png(high: usize, video: bool) -> Option<Vec<u8>> {
    const WIDE: usize = CARD;
    let r = WIDE.min(high) as f64 * 0.18;
    let (t, strip) = (r * 0.45, if video { high / 10 } else { 0 });
    let mut px = Vec::with_capacity(WIDE * high * 4);
    for y in 0..high {
        for x in 0..WIDE {
            let (dx, dy) = (x as f64 + 0.5 - WIDE as f64 / 2., y as f64 + 0.5 - high as f64 / 2.);
            let white = if video {
                (-t * 0.7..t).contains(&dx) && dy.abs() <= (t - dx) / 1.7
            } else {
                (-t..-t * 0.4).contains(&dx) && dy.abs() <= t * 0.4 || (-t * 0.4..t * 0.5).contains(&dx) && dy.abs() <= t * 0.4 + (dx + t * 0.4) / 1.5
            };
            let edge = y.min(high - 1 - y);
            let hole = (strip / 4..strip * 3 / 4).contains(&edge) && (7..23).contains(&(x % 30));
            let c = match () {
                _ if white => 0xFF,
                _ if dx.hypot(dy) <= r => 0x20,
                _ if edge >= strip => 0x2B,
                _ if hole => 0x6E,
                _ => 0x14,
            };
            px.extend([c, c, c, 0xFF]);
        }
    }
    render::image_write::fast_png(&px, WIDE as u32, high as u32)
}
/// Whether a media file is a video, by its extension.
pub fn is_video(ext: &str) -> bool {
    !matches!(ext, "mp3" | "wav" | "m4a" | "aac" | "ogg" | "oga" | "flac" | "wma" | "mid" | "midi" | "aif" | "aiff" | "opus")
}
/// The extension of a clip that is outside of the document, or one of its class if its address has none.
pub fn kind_of(address: &str, video: bool) -> &'static str {
    let name = address.split(['?', '#']).next().unwrap_or("").rsplit(['/', '\\']).next().unwrap_or("");
    let ext = name.rsplit_once('.').map_or(String::new(), |e| e.1.to_ascii_lowercase());
    const ALL: [&str; 23] = ["mp4", "m4v", "mov", "avi", "wmv", "mpg", "mpeg", "webm", "ogv", "mkv", "mp3", "wav", "m4a", "aac", "ogg", "oga", "flac", "wma", "mid", "midi", "aif", "aiff", "opus"];
    ALL.iter().find(|e| **e == ext).copied().unwrap_or(if video { "mp4" } else { "mp3" })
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
        "vtt" => "text/vtt",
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
/// Whether a part of the file may be a sound.
pub fn is_sound_path(n: &str) -> bool {
    mime(n.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str()).is_some_and(|m| m.starts_with("audio/"))
}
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

/// When each click came while a slide was recorded (`p14:showEvtLst`), in milliseconds.
const EVENTS: &str = "{E180D4A7-C9FB-4DFB-919C-405C955672EB}";
const MAX_CLICKS: usize = 2000;
pub fn clicks(sld: &Node) -> Vec<u32> {
    let mut v = vec![];
    if let Some(l) = sld.child("extLst") {
        l.walk(&mut |e| {
            if e.is("triggerEvt") && e.attr("type") == Some("onNext") && v.len() < MAX_CLICKS {
                v.extend(e.num::<u32>("time"));
            }
        });
    }
    v
}
pub fn clicks_ext(v: &[u32]) -> String {
    if v.is_empty() {
        return String::new();
    }
    let list: String = v.iter().map(|t| format!("<p14:triggerEvt type=\"onNext\" time=\"{t}\" objId=\"1\"/>")).collect();
    format!("<p:extLst><p:ext uri=\"{EVENTS}\"><p14:showEvtLst xmlns:p14=\"{P14}\">{list}</p14:showEvtLst></p:ext></p:extLst>")
}
/// The same in an ODP, which has no name for it.
pub fn clicks_odp(v: &[u32]) -> String {
    if v.is_empty() {
        return String::new();
    }
    format!(" ro:clicks=\"{}\"", v.iter().map(u32::to_string).collect::<Vec<_>>().join(" "))
}
pub fn clicks_from_odp(s: &str) -> Vec<u32> {
    s.split_ascii_whitespace().take(MAX_CLICKS).filter_map(|t| t.parse().ok()).collect()
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
