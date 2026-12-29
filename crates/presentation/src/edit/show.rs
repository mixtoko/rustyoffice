//! Slide show settings: loop until Esc, where the show starts, whether slides go on by their
//! timings, and custom shows (named lists of slides). They live in `presProps.xml` (`p:showPr`)
//! and `presentation.xml` (`p:custShowLst`); slides are kept by their `sldId`, so moving or
//! deleting slides keeps the lists right, and a deleted slide leaves the lists it was in.
use super::*;
use std::fmt::Write;

/// At most this many custom shows, and slides in each.
const MAX_SHOWS: usize = 200;
/// The longest pause between repetitions, in seconds.
pub const MAX_PAUSE: u32 = 3600;
/// What a kiosk waits if it does not say it, in milliseconds, and the longest wait.
pub const KIOSK_RESTART: u32 = 300_000;
pub const MAX_RESTART: u32 = 24 * 3_600_000;

/// Which slides a show presents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowRange {
    #[default]
    All,
    /// From this slide (from 0) to the end.
    From(usize),
    /// The custom show at this position.
    Custom(usize),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomShow {
    pub name: String,
    /// Slides (from 0), in the order they are shown.
    pub slides: Vec<usize>,
}
/// When the mouse pointer is seen over the slides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    /// While it moves.
    #[default]
    Moving,
    Always,
    Never,
}
impl Pointer {
    pub const ALL: [Pointer; 3] = [Pointer::Moving, Pointer::Always, Pointer::Never];
    fn name(self) -> &'static str {
        ["moving", "always", "never"][self as usize]
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShowSettings {
    /// Starts again after the last slide, until Esc.
    pub looping: bool,
    /// Seconds of black screen before it starts again.
    pub pause: u32,
    /// Slides go on by themselves after their time, if they have one.
    pub use_timings: bool,
    /// The narration of the slides is heard.
    pub narration: bool,
    /// In a kiosk nobody can change the slide but with its links: after how many milliseconds
    /// without use it goes back to the first one.
    pub kiosk: Option<u32>,
    /// Seen in the window of the program and not on the whole screen; never with a kiosk.
    pub window: bool,
    /// A click on the slide goes on; without it, only keys, buttons and links do.
    pub by_click: bool,
    pub pointer: Pointer,
    pub range: ShowRange,
    pub custom: Vec<CustomShow>,
}
impl Default for ShowSettings {
    fn default() -> Self {
        ShowSettings { looping: false, pause: 0, use_timings: true, narration: true, kiosk: None, window: false, by_click: true, pointer: Pointer::Moving, range: ShowRange::All, custom: vec![] }
    }
}

/// As kept in the editor's state: slides by `sldId`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Stored {
    looping: bool,
    pause: u32,
    use_timings: bool,
    /// The narration is not heard.
    silent: bool,
    kiosk: Option<u32>,
    window: bool,
    no_click: bool,
    pointer: Pointer,
    from: Option<u32>,
    current: Option<usize>,
    /// Name, slides and identifier: links and buttons lead to a custom show by it.
    custom: Vec<(String, Vec<u32>, u32)>,
}

/// An identifier that no custom show has: after the last one, or the first there is.
fn free_id(used: impl Iterator<Item = u32>) -> u32 {
    let used: HashSet<u32> = used.filter(|n| *n < u32::MAX).collect();
    let next = used.iter().max().map_or(0, |n| n + 1);
    if next < u32::MAX { next } else { (0..).find(|n| !used.contains(n)).unwrap_or(0) }
}

impl Editor {
    fn sid_of_rid(&self, rid: &str) -> Option<u32> {
        self.state.slides.iter().find(|d| d.rid == rid).map(|d| d.sid)
    }
    /// The presentation's properties part, if it has one.
    fn props_part(&self) -> Option<String> {
        list_rels(&self.pres_rels, dir_of(&self.pres_part)).into_values().find(|r| r.kind == "presProps").map(|r| r.target)
    }
    /// The settings as the file has them.
    fn stored_from_file(&mut self) -> Stored {
        let rp = self.pres.root.namespace(RNS).unwrap_or("r".into());
        let mut s = Stored { use_timings: true, ..Default::default() };
        let mut ids = vec![];
        for c in self.pres.root.child("custShowLst").into_iter().flat_map(|l| l.elems()).filter(|e| e.is("custShow")).take(MAX_SHOWS) {
            let slides = c.child("sldLst").into_iter().flat_map(|l| l.elems()).filter_map(|x| x.attr(&format!("{rp}:id"))).filter_map(|r| self.sid_of_rid(&r)).take(MAX_SLIDES).collect();
            s.custom.push((c.attr("name").unwrap_or_default(), slides, u32::MAX));
            ids.push(c.attr("id"));
        }
        for (k, id) in ids.iter().enumerate() {
            let id = id.as_deref().and_then(|v| v.trim().parse().ok()).filter(|n| *n < u32::MAX && s.custom.iter().all(|c| c.2 != *n));
            s.custom[k].2 = id.unwrap_or(u32::MAX);
        }
        for k in 0..s.custom.len() {
            if s.custom[k].2 == u32::MAX {
                s.custom[k].2 = free_id(s.custom.iter().map(|c| c.2));
            }
        }
        let Some(x) = self.props_part().and_then(|p| self.q.xml(&p).ok()) else { return s };
        let Some(pr) = x.child("showPr") else { return s };
        s.kiosk = pr.child("kiosk").map(|k| k.num("restart").unwrap_or(KIOSK_RESTART));
        s.window = s.kiosk.is_none() && pr.child("browse").is_some();
        // A kiosk always begins again.
        s.looping = matches!(pr.attr("loop"), Some("1" | "true")) || s.kiosk.is_some();
        // PPTX has no place for it: an extension of ours.
        let ext = pr.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(page::ODF_URI))).and_then(|e| e.child("odf"));
        s.pause = ext.and_then(|e| e.num::<u32>("pause")).unwrap_or(0).min(MAX_PAUSE);
        s.no_click = ext.is_some_and(|e| e.attr("click") == Some("0"));
        s.pointer = ext.and_then(|e| e.attr("pointer")).and_then(|v| Pointer::ALL.into_iter().find(|p| p.name() == v)).unwrap_or_default();
        s.use_timings = !matches!(pr.attr("useTimings"), Some("0" | "false"));
        // Without it, it is not heard: so says the schema.
        s.silent = !matches!(pr.attr("showNarration"), Some("1" | "true"));
        if let Some(r) = pr.child("sldRg") {
            s.from = r.num::<usize>("st").filter(|n| *n > 1).and_then(|n| self.state.slides.get(n - 1)).map(|d| d.sid);
        }
        if let Some(c) = pr.child("custShow").and_then(|c| c.attr("id")) {
            s.current = ids.iter().position(|i| i.as_deref() == Some(c));
        }
        s
    }
    /// The numbers of the custom shows that another presentation has with the same name.
    pub(super) fn shows_shared(&mut self, other: &mut Editor) -> Vec<String> {
        let there = other.stored().custom;
        self.stored().custom.iter().filter(|c| there.iter().any(|t| t.2 == c.2 && t.0 == c.0)).map(|c| c.2.to_string()).collect()
    }
    fn stored(&mut self) -> Stored {
        match &self.state.show {
            Some(s) => (**s).clone(),
            // Read once: saving rewrites the package, and undoing must go back to the original.
            None => match &self.show_file {
                Some(s) => s.clone(),
                None => {
                    let s = self.stored_from_file();
                    self.show_file = Some(s.clone());
                    s
                }
            },
        }
    }
    /// Of the settings of the show, whether it goes with its timings, with its narration and in a loop, without looking for the slides
    /// of the custom shows.
    pub fn show_ticks(&mut self) -> [bool; 3] {
        let of = |s: &Stored| [s.use_timings, !s.silent, s.looping];
        match (&self.state.show, &self.show_file) {
            (Some(s), _) => of(s),
            (None, Some(s)) => of(s),
            _ => of(&self.stored()),
        }
    }
    pub fn show_settings(&mut self) -> ShowSettings {
        let s = self.stored();
        let pos = |sid: &u32| self.state.slides.iter().position(|d| d.sid == *sid);
        let custom: Vec<CustomShow> = s.custom.iter().map(|(n, v, _)| CustomShow { name: n.clone(), slides: v.iter().filter_map(pos).collect() }).collect();
        let range = match (s.current.filter(|c| *c < custom.len()), s.from.and_then(|f| pos(&f))) {
            (Some(c), _) => ShowRange::Custom(c),
            (None, Some(k)) if k > 0 => ShowRange::From(k),
            _ => ShowRange::All,
        };
        ShowSettings { looping: s.looping, pause: s.pause, use_timings: s.use_timings, narration: !s.silent, kiosk: s.kiosk, window: s.window, by_click: !s.no_click, pointer: s.pointer, range, custom }
    }
    pub fn set_show_settings(&mut self, x: &ShowSettings) -> R<()> {
        let there = self.stored().custom;
        let sid = |k: &usize| self.state.slides.get(*k).map(|d| d.sid);
        let mut custom: Vec<(String, Vec<u32>, u32)> = x.custom.iter().take(MAX_SHOWS).map(|c| (c.name.trim().to_string(), c.slides.iter().filter_map(sid).collect(), u32::MAX)).collect();
        if custom.iter().any(|c| c.0.is_empty()) {
            return Err("cada presentación personalizada necesita un nombre".into());
        }
        // Each one keeps its identifier: by its name, or by its place if it is the name that changed.
        let taken = |v: &[(String, Vec<u32>, u32)], id: u32| v.iter().any(|c| c.2 == id);
        for k in 0..custom.len() {
            let same = there.iter().find(|c| c.0.trim() == custom[k].0 && !taken(&custom, c.2)).map(|c| c.2);
            custom[k].2 = same.unwrap_or(u32::MAX);
        }
        for k in 0..custom.len() {
            if custom[k].2 == u32::MAX {
                let here = there.get(k).filter(|c| there.len() == custom.len() && !taken(&custom, c.2)).map(|c| c.2);
                custom[k].2 = here.unwrap_or_else(|| free_id(there.iter().chain(&custom).map(|c| c.2)));
            }
        }
        let (from, current) = match x.range {
            ShowRange::All => (None, None),
            ShowRange::From(k) => (sid(&k).filter(|_| k > 0), None),
            ShowRange::Custom(c) => (None, Some(c).filter(|c| *c < custom.len())),
        };
        let s = Stored { looping: x.looping || x.kiosk.is_some(), kiosk: x.kiosk.map(|k| k.min(MAX_RESTART)), window: x.window && x.kiosk.is_none(), pause: x.pause.min(MAX_PAUSE), use_timings: x.use_timings, silent: !x.narration, no_click: !x.by_click, pointer: x.pointer, from, current, custom };
        if s == self.stored() {
            return Ok(());
        }
        self.make(None, |ed| {
            ed.state.show = Some(Arc::new(s));
            Ok(())
        })
    }
    /// What has just been recorded is for being played: with its times and its voice. It is said in the file also
    /// when it was already so, because PowerPoint takes a file that says nothing for one without narration.
    pub(super) fn play_recorded(&mut self) -> R<()> {
        let s = Stored { use_timings: true, silent: false, ..self.stored() };
        self.make(None, |ed| {
            ed.state.show = Some(Arc::new(s));
            Ok(())
        })
    }
    /// On saving: the custom shows only name slides that are still there, and changed settings
    /// are written. `pres` and `pres_rels` are the copies being written.
    pub(super) fn write_show(&mut self, pres: &mut Tree, pres_rels: &mut Tree, new_ct: &mut Vec<(String, String)>, written: &mut Vec<String>) -> R<()> {
        let pp = pres.root.prefix().to_string();
        let rp = pres.root.namespace(RNS).unwrap_or_else(|| prefix(&mut pres.root, RNS, "r"));
        let Some(s) = self.state.show.clone() else {
            // Unchanged: only references to deleted slides go, or PowerPoint repairs the file.
            let alive: HashSet<String> = self.state.slides.iter().map(|d| d.rid.clone()).collect();
            let attr = format!("{rp}:id");
            if let Some(l) = pres.root.child_mut("custShowLst") {
                for c in l.elems_mut() {
                    if let Some(sl) = c.child_mut("sldLst") {
                        sl.children.retain(|h| !matches!(h, Child::E(e) if e.attr(&attr).is_some_and(|r| !alive.contains(&r))));
                    }
                }
            }
            return Ok(());
        };
        // The custom shows, written again.
        pres.root.remove("custShowLst");
        if !s.custom.is_empty() {
            let mut x = format!("<{pp}:custShowLst>");
            for (n, v, k) in &s.custom {
                let _ = write!(x, "<{pp}:custShow name=\"{}\" id=\"{k}\"><{pp}:sldLst>", ooxml::tree::escape(n));
                for d in v.iter().filter_map(|sid| self.state.slides.iter().find(|d| d.sid == *sid)) {
                    let _ = write!(x, "<{pp}:sld {rp}:id=\"{}\"/>", d.rid);
                }
                let _ = write!(x, "</{pp}:sldLst></{pp}:custShow>");
            }
            x += &format!("</{pp}:custShowLst>");
            let e = pres.from_text(&x);
            insert(&mut pres.root, e, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
        }
        // `p:showPr` in the presentation's properties.
        let part = match self.props_part() {
            Some(p) => p,
            None => {
                let p = self.saved_part("", "ppt", "presProps", "xml");
                add_rel(pres_rels, dir_of(&self.pres_part), "presProps", &p, false);
                new_ct.push((p.clone(), "application/vnd.openxmlformats-officedocument.presentationml.presProps+xml".into()));
                p
            }
        };
        let mut a = match self.q.part(&part).ok().and_then(|b| Tree::read(&b).ok()) {
            Some(a) => a,
            None => Tree::read(format!("<p:presentationPr {NS}/>").as_bytes()).map_err(err)?,
        };
        let p = a.root.prefix().to_string();
        let mut pr = a.root.child("showPr").cloned().unwrap_or_else(|| a.new(&format!("{p}:showPr")));
        a.root.remove("showPr");
        match s.looping {
            true => pr.set_attr("loop", "1"),
            false => pr.remove_attr("loop"),
        }
        match s.use_timings {
            true => pr.remove_attr("useTimings"),
            false => pr.set_attr("useTimings", "0"),
        }
        match s.silent {
            true => pr.remove_attr("showNarration"),
            false => pr.set_attr("showNarration", "1"),
        }
        let mut ext = pr.child("extLst").cloned();
        pr.remove("extLst");
        if let Some(l) = &mut ext {
            l.children.retain(|h| !matches!(h, Child::E(e) if e.attr("uri").as_deref() == Some(page::ODF_URI)));
        }
        let mut own = String::new();
        if s.pause > 0 {
            let _ = write!(own, " pause=\"{}\"", s.pause);
        }
        if s.no_click {
            own += " click=\"0\"";
        }
        if s.pointer != Pointer::Moving {
            let _ = write!(own, " pointer=\"{}\"", s.pointer.name());
        }
        if !own.is_empty() {
            let l = ext.get_or_insert_with(|| a.new(&format!("{p}:extLst")));
            l.children.push(Child::E(a.from_text(&format!("<{p}:ext uri=\"{0}\"><ro:odf xmlns:ro=\"{0}\"{own}/></{p}:ext>", page::ODF_URI))));
        }
        if let Some(l) = ext.filter(|l| l.elems().next().is_some()) {
            pr.children.push(Child::E(l));
        }
        let now = pr.child("kiosk").map(|k| k.attr("restart").and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(KIOSK_RESTART));
        if now != s.kiosk || s.window != (now.is_none() && pr.child("browse").is_some()) {
            for k in ["present", "browse", "kiosk"] {
                pr.remove(k);
            }
            let k = a.from_text(&s.kiosk.map_or(format!("<{p}:{}/>", if s.window { "browse" } else { "present" }), |ms| format!("<{p}:kiosk restart=\"{ms}\"/>")));
            insert(&mut pr, k, &["present", "browse", "kiosk", "sldAll", "sldRg", "custShow", "penClr", "extLst"]);
        }
        pr.children.retain(|h| !matches!(h, Child::E(e) if e.is("sldAll") || e.is("sldRg") || e.is("custShow")));
        let pos = |sid: u32| self.state.slides.iter().position(|d| d.sid == sid);
        let range = match (s.current.and_then(|c| s.custom.get(c)).map(|c| c.2), s.from.and_then(pos)) {
            (Some(c), _) => format!("<{p}:custShow id=\"{c}\"/>"),
            (None, Some(k)) => format!("<{p}:sldRg st=\"{}\" end=\"{}\"/>", k + 1, self.num().max(k + 1)),
            _ => format!("<{p}:sldAll/>"),
        };
        let r = a.from_text(&range);
        insert(&mut pr, r, &["present", "browse", "kiosk", "sldAll", "sldRg", "custShow", "penClr", "extLst"]);
        insert(&mut a.root, pr, &["htmlPubPr", "webPr", "prnPr", "showPr", "clrMru", "extLst"]);
        put(&mut self.q, written, &part, a.write());
        Ok(())
    }
}

#[cfg(test)]
mod tests;
