//! Video and sound on slides: PowerPoint keeps them as a picture (the poster frame) with a link to
//! the media part (`a:videoFile`/`a:audioFile` and `p14:media`). The editor leaves them as they
//! are; this finds them, so they can be marked and played, and inserts new ones the same way.
use super::stroke::{xf_of, Within, Xf};
use super::*;
use crate::animation::{self, Start};
use crate::animation_pane as pane;

/// Relationship from a clip's picture to its media part (PowerPoint 2010).
const MEDIA_REL: &str = "http://schemas.microsoft.com/office/2007/relationships/media";

const P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";

/// Largest media part handed to a player.
pub const MAX_MEDIA: u64 = 2 << 30;

#[derive(Clone, Debug, PartialEq)]
pub struct MediaClip {
    pub shape: u32,
    /// Place on the slide, in points.
    pub bbox: [f32; 4],
    /// Part with the media inside the package.
    pub part: String,
    pub video: bool,
    /// Degrees it is turned, clockwise.
    pub turn: f32,
}
/// What else the file says about how a clip plays: kept when it is saved, and followed in the show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaSound {
    /// From 0 to 1, as it is heard.
    pub volume: f32,
    pub mute: bool,
    /// At its end it goes back to the beginning.
    pub rewind: bool,
    /// The part that plays, in milliseconds.
    pub from: u32,
    pub to: Option<u32>,
    /// What is cut out at the end, when it is not known where that is.
    pub cut: u32,
    /// How long it takes to come and to go, in milliseconds.
    pub fade: (u32, u32),
}

/// What is left out of a clip and how it comes and goes, in milliseconds (`p14:trim`, `p14:fade`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MediaCut {
    /// What is left out at its beginning and at its end.
    pub start: u32,
    pub end: u32,
    pub fade: (u32, u32),
}
/// The two numbers of a `p14:trim` or a `p14:fade`.
fn two(e: &Elem, a: &str, b: &str) -> (u32, u32) {
    let ms = |k| e.attr(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.).clamp(0., 1e9) as u32;
    (ms(a), ms(b))
}
/// What the picture `shape` says is left out of its clip.
fn cut_of(root: &Elem, shape: u32) -> MediaCut {
    let mut c = MediaCut::default();
    for f in animation::every_shape(root).into_iter().filter(|f| f.is("pic") && f.id == shape) {
        f.child("nvPicPr").into_iter().for_each(|n| n.walk(&mut |e| {
            if e.is("trim") {
                (c.start, c.end) = two(e, "st", "end");
            } else if e.is("fade") {
                c.fade = two(e, "in", "out");
            }
        }));
    }
    c
}

/// When a clip starts in the show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaStart {
    /// A click on it: it is always possible, and the only way when nothing else is said.
    #[default]
    OnIt,
    /// By itself, when its slide comes in.
    Auto,
    /// Among the slide's effects.
    Effect(Start),
}
/// `numSld` of a sound that goes on until the show ends.
pub const ALL_SLIDES: u32 = 999;

/// How a clip plays in the show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaPlay {
    pub start: MediaStart,
    /// Again and again until it is stopped.
    pub looping: bool,
    /// Slides it plays on, with its own (1: it stops when the slide goes).
    pub slides: u32,
    /// It is not seen on the slide during the show.
    pub hide: bool,
}
impl Default for MediaPlay {
    fn default() -> Self {
        MediaPlay { start: MediaStart::OnIt, looping: false, slides: 1, hide: false }
    }
}

/// How the clip `spid` (a `cNvPr` id) plays.
fn play_of(root: &Elem, spid: &str) -> MediaPlay {
    let start = match pane::plays(root, spid) {
        None => MediaStart::OnIt,
        // The first effect plays by itself unless it waits for a click.
        Some((0, s)) if s != Start::Click => MediaStart::Auto,
        Some((_, s)) => MediaStart::Effect(s),
    };
    let list = root.child("timing").and_then(|t| t.child("tnLst")).and_then(|l| l.child("par")).and_then(animation::children_of);
    let node = list.and_then(|l| l.elems().find(|e| animation::clip_of(e).as_deref() == Some(spid))).and_then(|e| e.child("cMediaNode"));
    let Some(m) = node else { return MediaPlay { start, ..Default::default() } };
    MediaPlay {
        start,
        looping: m.child("cTn").and_then(|c| c.attr("repeatCount")).is_some_and(|r| r == "indefinite" || r.parse::<u32>().is_ok_and(|n| n > 1000)),
        slides: m.attr("numSld").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, ALL_SLIDES),
        hide: m.attr("showWhenStopped").is_some_and(|v| matches!(v.as_str(), "0" | "false")),
    }
}
/// Writes how the clip `spid` plays, changing only what is different.
pub(super) fn set_play(a: &mut Tree, spid: &str, video: bool, p: &MediaPlay, length: u32) -> R<()> {
    let was = play_of(&a.root, spid);
    if was == *p {
        return Ok(());
    }
    let pre = a.root.prefix().to_string();
    if a.root.child_mut("timing").and_then(animation::root_list).is_none() {
        if a.root.child("timing").is_some_and(|t| t.child("tnLst").is_some()) {
            return Err("esta diapositiva tiene animaciones que aquí no se saben cambiar".into());
        }
        a.root.remove("timing");
        let t = a.from_text(&format!("<{pre}:timing><{pre}:tnLst><{pre}:par><{pre}:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><{pre}:childTnLst/></{pre}:cTn></{pre}:par></{pre}:tnLst></{pre}:timing>"));
        ooxml::tree::insert(&mut a.root, t, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    }
    // The node first: without it, a list left without effects would go.
    let n = animation::first_free_id(&a.root)?;
    let has = a.root.child_mut("timing").and_then(animation::root_list).is_some_and(|l| l.elems().any(|e| animation::clip_of(e).as_deref() == Some(spid)));
    if !has {
        let (k, s) = (if video { "video" } else { "audio" }, ooxml::tree::escape(spid));
        // A sound can be told to stop.
        let end = if video { String::new() } else { format!("<{pre}:endCondLst><{pre}:cond evt=\"onStopAudio\" delay=\"0\"><{pre}:tgtEl><{pre}:sldTgt/></{pre}:tgtEl></{pre}:cond></{pre}:endCondLst>") };
        let e = a.from_text(&format!("<{pre}:{k}><{pre}:cMediaNode vol=\"80000\"><{pre}:cTn id=\"{n}\" fill=\"hold\" display=\"0\"><{pre}:stCondLst><{pre}:cond delay=\"indefinite\"/></{pre}:stCondLst>{end}</{pre}:cTn><{pre}:tgtEl><{pre}:spTgt spid=\"{s}\"/></{pre}:tgtEl></{pre}:cMediaNode></{pre}:{k}>"));
        a.root.child_mut("timing").and_then(animation::root_list).ok_or("no se puede")?.children.push(Child::E(e));
    }
    let l = a.root.child_mut("timing").and_then(animation::root_list).ok_or("no se puede")?;
    let m = l.elems_mut().find(|e| animation::clip_of(e).as_deref() == Some(spid)).and_then(|e| e.child_mut("cMediaNode")).ok_or("no se puede")?;
    if p.slides != was.slides {
        match p.slides {
            0 | 1 => m.remove_attr("numSld"),
            n => m.set_attr("numSld", &n.min(ALL_SLIDES).to_string()),
        }
    }
    if p.hide != was.hide {
        if p.hide { m.set_attr("showWhenStopped", "0") } else { m.remove_attr("showWhenStopped") }
    }
    if p.looping != was.looping {
        let c = m.child_mut("cTn").ok_or("no se puede")?;
        if p.looping { c.set_attr("repeatCount", "indefinite") } else { c.remove_attr("repeatCount") }
    }
    if p.start == was.start {
        return Ok(());
    }
    pane::set_plays(a, spid, match p.start {
        MediaStart::OnIt => None,
        MediaStart::Auto => Some((Start::AfterPrevious, true)),
        MediaStart::Effect(s) => Some((s, false)),
    }, length)
}

/// What is left to play of a clip that lasts so much.
fn played(length: u32, c: &MediaCut) -> u32 {
    length.saturating_sub(c.start).saturating_sub(c.end).max(1)
}
/// Whether a picture is that of a video.
pub(super) fn is_video(f: &Elem) -> bool {
    f.child("nvPicPr").and_then(|n| n.child("nvPr")).is_some_and(|n| n.child("videoFile").or_else(|| n.child("quickTimeFile")).is_some())
}
/// Whether a picture has the link to its clip that PowerPoint 2010 brought.
fn has_media(f: &Elem) -> bool {
    f.child("nvPicPr").and_then(|n| n.child("nvPr")).and_then(|n| n.child("extLst")).is_some_and(|l| l.elems().any(|e| e.child("media").is_some()))
}
/// Writes in the picture of a clip what is different; `rel` is the clip, for a picture without that link.
fn write_cut(a: &mut Tree, shape: u32, was: &MediaCut, c: &MediaCut, rel: Option<&str>) -> R<()> {
    let p = a.root.prefix().to_string();
    let ext = rel.map(|r| {
        let r = ooxml::tree::escape(r);
        a.from_text(&format!("<{p}:ext uri=\"{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}\"><p14:media xmlns:p14=\"{P14}\" xmlns:r=\"{RNS}\" r:embed=\"{r}\"/></{p}:ext>"))
    });
    let mut news = [a.new("p14:trim"), a.new("p14:fade")].map(Some);
    let mut list = Some(a.new(&format!("{p}:extLst")));
    let (mut ext, mut done) = (ext, false);
    a.root.walk_mut(&mut |f| {
        if done || !f.is("pic") || f.id != shape {
            return;
        }
        let Some(nv) = f.child_mut("nvPicPr").and_then(|n| n.child_mut("nvPr")) else { return };
        if let Some(x) = ext.take() {
            if nv.child("extLst").is_none() {
                nv.children.extend(list.take().map(Child::E));
            }
            if let Some(l) = nv.child_mut("extLst") {
                l.children.push(Child::E(x));
            }
        }
        let Some(m) = nv.child_mut("extLst").and_then(|l| l.elems_mut().find_map(|e| e.child_mut("media"))) else { return };
        done = true;
        let own = m.name[..m.name.len() - m.local().len()].to_string();
        let all = [("trim", ["st", "end"], [(was.start, c.start), (was.end, c.end)]), ("fade", ["in", "out"], [(was.fade.0, c.fade.0), (was.fade.1, c.fade.1)])];
        for (new, (tag, names, values)) in news.iter_mut().zip(all) {
            if values.iter().all(|v| v.0 == v.1) {
                continue;
            }
            if values.iter().all(|v| v.1 == 0) {
                m.remove(tag);
                continue;
            }
            if m.child(tag).is_none() {
                let Some(mut e) = new.take() else { continue };
                e.name = format!("{own}{tag}").into();
                ooxml::tree::insert(m, e, &["trim", "fade", "bmkLst", "extLst"]);
            }
            let Some(e) = m.child_mut(tag) else { continue };
            for (name, (old, new)) in names.into_iter().zip(values) {
                if old != new {
                    if new == 0 { e.remove_attr(name) } else { e.set_attr(name, &new.to_string()) }
                }
            }
        }
    });
    if done { Ok(()) } else { Err("no se puede".into()) }
}

/// `cNvPr` ids of the clips among some shapes, also inside groups.
pub(super) fn clip_ids(t: &Elem, shapes: &[u32]) -> std::collections::BTreeSet<String> {
    let of = |f: &Elem| {
        let nv = f.child("nvPicPr")?;
        nv.child("nvPr")?.elems().any(|e| matches!(e.local(), "videoFile" | "audioFile" | "quickTimeFile")).then_some(())?;
        nv.child("cNvPr")?.attr("id")
    };
    let mut o = std::collections::BTreeSet::new();
    t.elems().filter(|f| shapes.contains(&f.id)).for_each(|f| f.walk(&mut |e| o.extend(e.is("pic").then(|| of(e)).flatten())));
    o
}

/// The pictures of a slide and where each one is seen, also those inside groups.
fn pictures(t: &Elem) -> Vec<(&Elem, Xf)> {
    fn go<'a>(t: &'a Elem, groups: &mut Vec<Within>, v: &mut Vec<(&'a Elem, Xf)>) {
        for f in t.elems() {
            if f.is("pic") {
                v.push((f, groups.iter().rfold(xf_of(f).unwrap_or_default(), |g, w| w.shows(g))));
            } else if f.is("grpSp") {
                groups.push(Within::of(f));
                go(f, groups, v);
                groups.pop();
            }
        }
    }
    let mut v = vec![];
    go(t, &mut vec![], &mut v);
    v
}

/// The clips that a slide says it has, whose media is said to be inside the file.
fn clips_of(root: &Elem, rels: &Relationships) -> Vec<MediaClip> {
    let Some(t) = tree_of(root) else { return vec![] };
    let mut v = vec![];
    for (f, g) in pictures(t) {
        let Some(nv) = f.child("nvPicPr").and_then(|n| n.child("nvPr")) else { continue };
        let video = nv.child("videoFile").is_some() || nv.child("quickTimeFile").is_some();
        let link = nv.elems().find(|e| e.is("videoFile") || e.is("audioFile") || e.is("quickTimeFile"));
        // `p14:media` (in the extension list) points at the media part; the older link too.
        let mut ids = vec![];
        nv.walk(&mut |e| {
            if let Some(r) = e.attr("embed").filter(|_| e.is("media")) {
                ids.push(r);
            }
        });
        if let Some(r) = link.and_then(|e| e.attr("link")) {
            ids.push(r);
        }
        if link.is_none() && ids.is_empty() {
            continue;
        }
        let Some(part) = ids.iter().filter_map(|r| rels.get(r)).find(|r| !r.external).map(|r| r.target.clone()) else { continue };
        v.push(MediaClip { shape: f.id, bbox: [g.x, g.y, g.w, g.h], part, video: video || link.is_none(), turn: g.rot });
    }
    v
}
/// The clips of a slide that is only read, to mark them.
pub(crate) fn read_clips(q: &mut Package, part: &str, rels: &Relationships) -> Vec<MediaClip> {
    if !rels.values().any(|r| !r.external && matches!(&*r.kind, "video" | "audio" | "media")) {
        return vec![];
    }
    let Some(x) = q.part(part).ok().and_then(|b| Tree::read(&b).ok()) else { return vec![] };
    let mut v = clips_of(&x.root, rels);
    v.retain(|c| q.exists(&c.part));
    v
}

impl Editor {
    /// Video and sound clips of a slide (only those whose media is inside the file).
    pub fn media(&mut self, i: usize) -> Vec<MediaClip> {
        let Ok(rels) = self.rels(i) else { return vec![] };
        let Ok(x) = self.xml(i) else { return vec![] };
        let mut v = clips_of(&x.0.root, &rels);
        // Only parts inside the file: a link out of the package (or to nothing) is never a clip.
        v.retain(|c| self.q.exists(&c.part));
        v
    }
    /// Inserts a clip centred on slide `i`: the media part (`ext` and `mime` already checked by
    /// the caller), its poster picture (PNG) and the picture shape linking both, `size` points
    /// big at most. Undone in one step.
    pub fn insert_media(&mut self, i: usize, media: Vec<u8>, ext: &str, mime: &str, name: &str, poster: Vec<u8>, size: (f32, f32)) -> R<u32> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let video = mime.starts_with("video/");
        let mp = self.free_part("ppt/media", "media", ext);
        self.q.set(&mp, media);
        self.added.push((mp.clone(), mime.to_string()));
        let pp = self.free_part("ppt/media", "imagen", "png");
        self.q.set(&pp, poster);
        self.added.push((pp.clone(), "image/png".into()));
        let (sw, sh) = self.size_of(i);
        let k = (sw * 0.6 / size.0.max(1.)).min(sh * 0.6 / size.1.max(1.)).min(1.);
        let (cw, ch) = (size.0 * k, size.1 * k);
        let xf = super::xfrm_xml([(sw - cw) / 2., (sh - ch) / 2., cw, ch]);
        let name = ooxml::tree::escape(&name.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
        self.load(i)?;
        self.group(|e| {
            let dir = super::dir_of(&part).to_string();
            let (link, embed, img) = e.make(None, |e| {
                let r = &mut e.touch(i)?.1;
                let link = add_rel(r, &dir, if video { "video" } else { "audio" }, &mp, false);
                let embed = add_rel(r, &dir, MEDIA_REL, &mp, false);
                let img = add_rel(r, &dir, "image", &pp, false);
                Ok((link, embed, img))
            })?;
            e.put(i, |p, a, r, n| {
                let xf = xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:"));
                let k = if video { "videoFile" } else { "audioFile" };
                format!("<{p}:pic><{p}:nvPicPr><{p}:cNvPr id=\"{n}\" name=\"{name}\"><{a}:hlinkClick {r}:id=\"\" action=\"ppaction://media\"/></{p}:cNvPr><{p}:cNvPicPr><{a}:picLocks noChangeAspect=\"1\"/></{p}:cNvPicPr><{p}:nvPr><{a}:{k} {r}:link=\"{link}\"/><{p}:extLst><{p}:ext uri=\"{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}\"><p14:media xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" {r}:embed=\"{embed}\"/></{p}:ext></{p}:extLst></{p}:nvPr></{p}:nvPicPr><{p}:blipFill><{a}:blip {r}:embed=\"{img}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch></{p}:blipFill><{p}:spPr>{xf}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom></{p}:spPr></{p}:pic>")
            })
        })
    }
    /// The part of slide `i`: what it is known by wherever it goes.
    pub fn slide_part(&self, i: usize) -> Option<&str> {
        self.d(i).map(|d| &*d.part)
    }
    /// How the clip `shape` of slide `i` plays in the show.
    pub fn media_play(&mut self, i: usize, shape: u32) -> MediaPlay {
        let Ok(x) = self.xml(i) else { return Default::default() };
        let root = &x.0.root;
        animation::own_ids(root, &[shape]).first().map(|s| play_of(root, s)).unwrap_or_default()
    }
    /// How loud clip `shape` is, which part of it plays, and what it does at its end.
    pub fn media_sound(&mut self, i: usize, shape: u32) -> MediaSound {
        let mut o = MediaSound { volume: 1., mute: false, rewind: false, from: 0, to: None, cut: 0, fade: (0, 0) };
        let Ok(x) = self.xml(i) else { return o };
        let root = &x.0.root;
        let Some(id) = animation::own_ids(root, &[shape]).into_iter().next() else { return o };
        let list = root.child("timing").and_then(|t| t.child("tnLst")).and_then(|l| l.child("par")).and_then(animation::children_of);
        if let Some(m) = list.and_then(|l| l.elems().find(|e| animation::clip_of(e).as_deref() == Some(&*id))).and_then(|e| e.child("cMediaNode")) {
            // 80 % is what PowerPoint calls its loudest.
            let v = m.attr("vol").and_then(|v| v.strip_suffix('%').map_or_else(|| v.parse::<f32>().ok(), |p| p.parse::<f32>().ok().map(|p| p * 1000.)));
            o.volume = v.filter(|v| v.is_finite()).map_or(1., |v| (v / 80_000.).clamp(0., 1.));
            o.mute = m.attr("mute").is_some_and(|v| matches!(v.as_str(), "1" | "true"));
            o.rewind = m.child("cTn").and_then(|c| c.attr("fill")).is_some_and(|f| f == "remove");
        }
        let cut = cut_of(root, shape);
        (o.from, o.fade) = (cut.start, cut.fade);
        // What is cut at the end is counted from there.
        if cut.end > 0 {
            o.to = self.media_length(i, shape).map(|n| n.saturating_sub(cut.end)).filter(|t| *t > cut.start);
        }
        if o.to.is_none() {
            o.cut = cut.end;
        }
        o
    }
    pub fn set_media_play(&mut self, i: usize, shape: u32, p: &MediaPlay) -> R<()> {
        let clip = self.media(i).into_iter().find(|c| c.shape == shape).ok_or("elige un vídeo o un sonido")?;
        if self.media_play(i, shape) == *p {
            return Ok(());
        }
        // What comes after it waits this long.
        let cut = self.media_cut(i, shape);
        let length = self.media_length(i, shape).map_or(1, |n| played(n, &cut));
        self.make(None, |e| {
            let a = &mut e.touch(i)?.0;
            let id = animation::own_ids(&a.root, &[shape]).into_iter().next().ok_or("elige un vídeo o un sonido")?;
            set_play(a, &id, clip.video, p, length)
        })
    }
    /// How long the clip `shape` lasts, all of it, in milliseconds. Not every kind of file says it.
    pub fn media_length(&mut self, i: usize, shape: u32) -> Option<u32> {
        let part = self.media(i).into_iter().find(|c| c.shape == shape)?.part;
        super::media_length::of(&self.media_bytes(&part)?)
    }
    /// What is left out of the clip `shape`, and how it comes and goes.
    pub fn media_cut(&mut self, i: usize, shape: u32) -> MediaCut {
        self.xml(i).map(|x| cut_of(&x.0.root, shape)).unwrap_or_default()
    }
    /// Changes it. What is as it was is not written again: others are more exact than a millisecond.
    pub fn set_media_cut(&mut self, i: usize, shape: u32, c: &MediaCut) -> R<()> {
        const NONE: &str = "elige un vídeo o un sonido";
        let clip = self.media(i).into_iter().find(|c| c.shape == shape).ok_or(NONE)?;
        let was = self.media_cut(i, shape);
        if was == *c {
            return Ok(());
        }
        let length = self.media_length(i, shape).filter(|_| (was.start, was.end) != (c.start, c.end)).map(|n| played(n, c));
        let dir = super::dir_of(&self.d(i).ok_or("no existe esa diapositiva")?.part).to_string();
        self.make(None, |e| {
            let (a, rels) = e.touch(i)?;
            let mut rel = None;
            if !animation::every_shape(&a.root).into_iter().filter(|f| f.is("pic") && f.id == shape).any(has_media) {
                // Only the older link: what says this goes in the newer one.
                rel = Some(add_rel(rels, &dir, MEDIA_REL, &clip.part, false));
            }
            write_cut(a, shape, &was, c, rel.as_deref())?;
            let Some(ms) = length else { return Ok(()) };
            // What comes after it waits for the part that plays.
            let id = animation::own_ids(&a.root, &[shape]).into_iter().next();
            a.root.walk_mut(&mut |x| {
                if x.is("cmd") && x.attr("cmd").is_some_and(|c| c.starts_with("playFrom")) {
                    let Some(b) = x.child_mut("cBhvr") else { return };
                    if b.child("tgtEl").and_then(|t| t.child("spTgt")).and_then(|t| t.attr("spid")) != id {
                        return;
                    }
                    if let Some(t) = b.child_mut("cTn").filter(|t| t.attr("dur").is_some_and(|d| d.parse::<u32>().is_ok())) {
                        t.set_attr("dur", &ms.to_string());
                    }
                }
            });
            Ok(())
        })
    }
    /// The bytes of a media part, if it is not too big.
    pub fn media_bytes(&mut self, part: &str) -> Option<Vec<u8>> {
        self.q.part(part).ok().filter(|b| (b.len() as u64) <= MAX_MEDIA)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserted_clips_are_found_saved_and_undone() {
        let mut e = Editor::blank();
        let video = b"\x00\x00\x00\x18ftypmp42 a video".to_vec();
        let id = e.insert_media(0, video.clone(), "mp4", "video/mp4", "viaje <1>.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (640., 360.)).unwrap();
        e.insert_media(0, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", "song.mp3", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        let c = e.media(0);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].shape, c[0].video, c[1].video), (id, true, false));
        assert!(c[0].bbox[2] > 0. && c[0].bbox[2] <= e.sizes().0 * 0.6 + 0.5);
        // Saved and read again: the media is inside, with its type.
        let b = e.bytes().unwrap();
        let mut f = Editor::new(b.clone()).unwrap();
        let c = f.media(0);
        assert_eq!(c.len(), 2);
        assert_eq!(f.media_bytes(&c[0].part).unwrap(), video);
        let mut q = Package::from_bytes(b).unwrap();
        let ct = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
        assert!(ct.contains("video/mp4") && ct.contains("audio/mpeg"), "{ct}");
        // One undo per clip.
        e.undo(false);
        assert_eq!(e.media(0).len(), 1);
    }

    fn slide(e: &mut Editor) -> String {
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap()
    }

    #[test]
    fn how_a_clip_plays() {
        use crate::animation::{Call, Effect};
        let mut e = Editor::blank();
        let song = e.insert_media(0, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", "song.mp3", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        let shape = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
        assert_eq!(e.media_play(0, song), MediaPlay::default());
        e.set_effect(0, &[shape], Some((Effect::Fade, false))).unwrap();
        let all = MediaPlay { start: MediaStart::Auto, looping: true, slides: ALL_SLIDES, hide: true };
        e.set_media_play(0, song, &all).unwrap();
        let after = MediaPlay { start: MediaStart::Effect(Start::AfterPrevious), ..Default::default() };
        e.set_media_play(0, film, &after).unwrap();
        let mut f = Editor::new(e.bytes().unwrap()).unwrap();
        let c = f.media(0);
        assert_eq!((f.media_play(0, c[0].shape), f.media_play(0, c[1].shape)), (all, after));
        // By itself first, then the click with its effect and the film after it.
        let s = f.effects(0);
        assert_eq!(s.iter().map(|c| c.iter().map(|a| a.effect).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec![Effect::Media(Call::Play)], vec![Effect::Fade, Effect::Media(Call::Play)]]);
        assert_eq!((s[0][0].start, s[1][1].ini_ms), (Start::AfterPrevious, 500));
        assert!(animation::visible(&s, c[1].shape, 0), "a clip is seen before it plays");
        let x = slide(&mut f);
        assert!(x.contains("numSld=\"999\"") && x.contains("showWhenStopped=\"0\"") && x.contains("repeatCount=\"indefinite\"") && x.contains("onStopAudio"), "{x}");
        assert!(x.contains("evt=\"onBegin\"") && x.contains("cmd=\"playFrom(0.0)\""), "{x}");
        // Every node has its own number.
        let ids: Vec<&str> = x.split("<p:cTn id=\"").skip(1).filter_map(|t| t.split('"').next()).collect();
        assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), ids.len(), "{x}");
        // Another start moves it; the rest stays.
        let click = MediaPlay { start: MediaStart::Effect(Start::Click), ..all };
        f.set_media_play(0, c[0].shape, &click).unwrap();
        assert_eq!((f.media_play(0, c[0].shape), f.effects(0).len()), (click, 2));
        f.set_media_play(0, c[0].shape, &MediaPlay::default()).unwrap();
        assert_eq!((f.media_play(0, c[0].shape), f.effects(0).len()), (MediaPlay::default(), 1));
        f.undo(false);
        assert_eq!(f.media_play(0, c[0].shape), click);
        // Nothing is left of a clip that goes.
        let ids: Vec<u32> = c.iter().map(|c| c.shape).collect();
        f.delete_shapes(0, &ids).unwrap();
        let x = slide(&mut f);
        assert!(!x.contains("cMediaNode") && !x.contains("p:cmd") && x.contains("presetID=\"10\""), "{x}");
    }

    #[test]
    fn what_others_say_of_a_clip_is_kept() {
        let mut e = Editor::blank();
        let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        e.set_media_play(0, film, &MediaPlay { looping: true, ..Default::default() }).unwrap();
        // Muted, full screen and with its volume, as PowerPoint writes it.
        e.touch(0).unwrap().0.root.walk_mut(&mut |x| {
            if x.is("video") {
                x.set_attr("fullScrn", "1");
            }
            if x.is("cMediaNode") {
                x.set_attr("mute", "1");
                x.set_attr("vol", "35000");
            }
        });
        e.set_media_play(0, film, &MediaPlay { start: MediaStart::Auto, looping: false, slides: 1, hide: true }).unwrap();
        let x = slide(&mut e);
        assert_eq!(e.media_sound(0, film), MediaSound { volume: 0.4375, mute: true, rewind: false, from: 0, to: None, cut: 0, fade: (0, 0) });
        assert!(x.contains("fullScrn=\"1\"") && x.contains("mute=\"1\"") && x.contains("vol=\"35000\"") && !x.contains("repeatCount"), "{x}");
        // Not a clip, or not there.
        assert!(e.set_media_play(0, 9999, &MediaPlay::default()).is_err());
    }
    #[test]
    fn a_turned_clip_that_is_cut_and_rewinds() {
        let mut e = Editor::blank();
        let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        let plain = MediaSound { volume: 1., mute: false, rewind: false, from: 0, to: None, cut: 0, fade: (0, 0) };
        assert_eq!((e.media(0)[0].turn, e.media_sound(0, film), e.media_sound(0, 999)), (0., plain, plain));
        e.set_media_play(0, film, &MediaPlay { looping: true, ..Default::default() }).unwrap();
        e.touch(0).unwrap().0.root.walk_mut(&mut |x| {
            if x.is("pic") {
                let xf = x.child_mut("spPr").and_then(|s| s.child_mut("xfrm")).unwrap();
                xf.set_attr("rot", "-5400000");
            }
            if x.is("cMediaNode") {
                x.set_attr("vol", "40%");
                x.child_mut("cTn").unwrap().set_attr("fill", "remove");
            }
            if x.is("media") {
                let mut t = Elem::new(9_000, "p14:trim");
                t.set_attr("st", "1500.5");
                t.set_attr("end", "nonsense");
                x.children.push(Child::E(t));
            }
        });
        assert_eq!(e.media(0)[0].turn, 270.);
        assert_eq!(e.media_sound(0, film), MediaSound { volume: 0.5, rewind: true, from: 1500, ..plain });
    }

    #[test]
    fn a_clip_that_comes_and_goes_little_by_little() {
        let mut e = Editor::blank();
        let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        let mut put = |tag: &str, a: [(&str, &str); 2]| {
            e.touch(0).unwrap().0.root.walk_mut(&mut |x| {
                if x.is("media") {
                    let mut t = Elem::new(9_000, tag);
                    a.iter().for_each(|(k, v)| t.set_attr(k, v));
                    x.children.push(Child::E(t));
                }
            });
            e.media_sound(0, film)
        };
        let plain = MediaSound { volume: 1., mute: false, rewind: false, from: 0, to: None, cut: 0, fade: (0, 0) };
        assert_eq!(put("p14:fade", [("in", "750"), ("out", "x")]), MediaSound { fade: (750, 0), ..plain });
        // How long this one is cannot be known here: what is cut out at its end is told.
        assert_eq!(put("p14:trim", [("st", "100"), ("end", "2000")]), MediaSound { fade: (750, 0), from: 100, cut: 2000, ..plain });
        // Nothing endless nor backwards.
        let x = put("p14:fade", [("in", "-5"), ("out", "1e99")]);
        assert!(x.fade.0 == 0 && x.fade.1 <= 1_000_000_000);
    }
    /// So many milliseconds of silence, at 8 kHz and 8 bits.
    fn silence(ms: usize) -> Vec<u8> {
        let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data".to_vec();
        w.extend((ms as u32 * 8).to_le_bytes());
        w.extend(vec![128; ms * 8]);
        w
    }
    #[test]
    fn what_is_left_out_is_written() {
        let mut e = Editor::blank();
        let song = e.insert_media(0, silence(4000), "wav", "audio/wav", "a.wav", b"\x89PNG\r\n\x1a\n".to_vec(), (60., 60.)).unwrap();
        e.set_media_play(0, song, &MediaPlay { start: MediaStart::Auto, ..Default::default() }).unwrap();
        assert_eq!((e.media_length(0, song), e.media_cut(0, song)), (Some(4000), MediaCut::default()));
        let steps = e.undo_steps();
        e.set_media_cut(0, song, &MediaCut::default()).unwrap();
        assert_eq!(e.undo_steps(), steps, "nothing to do");
        let c = MediaCut { start: 500, end: 1000, fade: (300, 0) };
        e.set_media_cut(0, song, &c).unwrap();
        let mut f = Editor::new(e.bytes().unwrap()).unwrap();
        let clip = f.media(0)[0].shape;
        assert_eq!((f.media_cut(0, clip), f.media_sound(0, clip).to), (c, Some(3000)));
        let x = slide(&mut f);
        // What comes after it waits for what is left.
        assert!(x.contains("<p14:trim st=\"500\" end=\"1000\"/><p14:fade in=\"300\"/>") && x.contains("dur=\"2500\""), "{x}");
        f.set_media_cut(0, clip, &MediaCut::default()).unwrap();
        let x = slide(&mut f);
        assert!(!x.contains("p14:trim") && !x.contains("p14:fade") && x.contains("dur=\"4000\""), "{x}");
        f.undo(false);
        assert_eq!(f.media_cut(0, clip), c);
        assert!(f.set_media_cut(0, 9999, &c).is_err());
    }
    #[test]
    fn what_is_not_changed_of_the_cut_is_as_it_was() {
        let mut e = Editor::blank();
        let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
        e.touch(0).unwrap().0.root.walk_mut(&mut |x| {
            if x.is("media") {
                for (k, (tag, a, v)) in [("p14:trim", "st", "1500.5"), ("p14:bmkLst", "x", "1")].into_iter().enumerate() {
                    let mut t = Elem::new(9_000 + k as u32, tag);
                    t.set_attr(a, v);
                    x.children.push(Child::E(t));
                }
            }
        });
        e.set_media_cut(0, film, &MediaCut { start: 1500, end: 20, fade: (0, 40) }).unwrap();
        let x = slide(&mut e);
        assert!(x.contains("<p14:trim st=\"1500.5\" end=\"20\"/><p14:fade out=\"40\"/><p14:bmkLst x=\"1\"/>"), "{x}");
    }
    /// A clip with only the link of PowerPoint 2007, inside a group.
    #[test]
    fn an_old_clip_is_cut_too() {
        for with_list in [false, true] {
            let mut e = Editor::blank();
            let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (200., 120.)).unwrap();
            let s = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
            e.group_shapes(0, &[(s, [10., 10., 50., 50.]), (film, [300., 100., 160., 90.])]).unwrap();
            e.touch(0).unwrap().0.root.walk_mut(&mut |x| {
                if x.is("nvPr") && x.child("videoFile").is_some() {
                    if with_list { x.child_mut("extLst").unwrap().children.clear() } else { x.remove("extLst"); }
                }
            });
            let c = MediaCut { start: 0, end: 700, fade: (0, 0) };
            e.set_media_cut(0, film, &c).unwrap();
            let mut f = Editor::new(e.bytes().unwrap()).unwrap();
            let clip = f.media(0);
            assert_eq!((clip.len(), f.media_cut(0, clip[0].shape)), (1, c));
            let x = slide(&mut f);
            assert_eq!((x.matches("p14:media ").count(), x.matches("<p14:trim end=\"700\"/>").count()), (1, 1), "{x}");
        }
    }
    #[test]
    fn those_inside_groups_are_where_they_are_seen() {
        let mut e = Editor::blank();
        let film = e.insert_media(0, b"\x00\x00\x00\x18ftypmp42 a video".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (160., 90.)).unwrap();
        let boxes = |e: &mut Editor, id: u32| {
            let v = e.draw_every(0, &mut crate::Fonts::default()).unwrap().1;
            v.iter().find(|f| f.id == id).map(|f| (f.bbox, f.rotation)).unwrap()
        };
        let a = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
        e.set_boxes(0, &[(film, [300., 100., 160., 90.])]).unwrap();
        e.rotate_shapes(0, &[(film, [300., 100., 160., 90.], 30.)]).unwrap();
        let inner = e.group_shapes(0, &[(a, [10., 10., 50., 50.]), (film, [300., 100., 160., 90.])]).unwrap();
        let b = e.insert_shape(0, 0, [500., 300., 50., 50.]).unwrap();
        let (at, _) = boxes(&mut e, inner);
        let outer = e.group_shapes(0, &[(inner, at), (b, [500., 300., 50., 50.])]).unwrap();
        for step in 0..3 {
            let (at, _) = boxes(&mut e, outer);
            match step {
                0 => {}
                1 => e.set_boxes(0, &[(outer, [at[0] + 20., at[1], at[2] * 0.5, at[3] * 0.5])]).unwrap(),
                _ => e.rotate_shapes(0, &[(outer, at, 90.)]).unwrap(),
            }
            let c = e.media(0);
            let (seen, turn) = boxes(&mut e, film);
            assert!(c.len() == 1 && c[0].shape == film, "{step}");
            assert!(c[0].bbox.iter().zip(seen).all(|(a, b)| (a - b).abs() < 0.1) && (c[0].turn - turn).abs() < 0.1, "{step}: {:?} {seen:?} {turn}", c[0]);
        }
    }
    /// It starts when it did, as loud and as many times: only the other effects of what is grouped go.
    #[test]
    fn a_clip_plays_the_same_once_grouped() {
        for start in [MediaStart::Auto, MediaStart::Effect(crate::animation::Start::Click), MediaStart::OnIt] {
            let mut e = Editor::blank();
            let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (160., 90.)).unwrap();
            let s = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
            e.set_effect(0, &[film], Some((crate::animation::Effect::Fade, false))).unwrap();
            e.set_effect(0, &[s], Some((crate::animation::Effect::Appear, false))).unwrap();
            let how = MediaPlay { start, looping: true, hide: true, ..Default::default() };
            e.set_media_play(0, film, &how).unwrap();
            e.touch(0).unwrap().0.root.walk_mut(&mut |x| if x.is("cMediaNode") { x.set_attr("vol", "40000") });
            let (sound, orders) = (e.media_sound(0, film), e.effects(0).concat().into_iter().filter(|a| matches!(a.effect, crate::animation::Effect::Media(_))).count());
            let g = e.group_shapes(0, &[(s, [10., 10., 50., 50.]), (film, [300., 100., 160., 90.])]).unwrap();
            let b = e.bytes().unwrap();
            testdir::package::check("a clip in a group", &b);
            let mut again = Editor::new(b).unwrap();
            for e in [&mut e, &mut again] {
                let c = e.media(0).remove(0).shape;
                assert_eq!((e.media_play(0, c), e.media_sound(0, c)), (how, sound), "{start:?}");
                let left = e.effects(0).concat();
                assert!(left.len() == orders && left.iter().all(|a| a.id == c), "{start:?} {left:?}");
            }
            e.ungroup(0, g).unwrap();
            assert_eq!((e.media_play(0, film), e.media_sound(0, film)), (how, sound), "{start:?}");
        }
    }
    #[test]
    fn another_poster_leaves_a_video_with_its_shape() {
        let mut e = Editor::blank();
        let film = e.insert_media(0, b"\0\0\0\x18ftypmp42".to_vec(), "mp4", "video/mp4", "a.mp4", b"\x89PNG\r\n\x1a\n".to_vec(), (90., 160.)).unwrap();
        let was = e.media(0)[0].bbox;
        e.change_image(0, film, b"\x89PNG\r\n\x1a\n2".to_vec(), "png", (400, 100)).unwrap();
        assert_eq!(e.media(0)[0].bbox, was);
        assert_eq!(e.image_data(0, film).unwrap().0, b"\x89PNG\r\n\x1a\n2");
        e.undo(false);
        assert_eq!(e.image_data(0, film).unwrap().0, b"\x89PNG\r\n\x1a\n");
    }
}
#[cfg(test)]
#[path = "media_kept_tests.rs"]
mod kept_tests;
