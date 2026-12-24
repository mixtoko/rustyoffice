//! How a reader shows the document when it opens it, and the text across every page.
use crate::{n, options};
use std::fmt::Write;

/// What is seen beside the pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    /// The bookmarks, if there are any.
    #[default]
    Automatic,
    Nothing,
    Bookmarks,
    Thumbnails,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Zoom {
    /// As the reader likes.
    #[default]
    Reader,
    Page,
    Width,
    Percent(u16),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrangement {
    #[default]
    Reader,
    Single,
    Continuous,
    /// Two pages side by side; as in a book, with the first one alone.
    Facing,
    Book,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub panel: Panel,
    /// The page it opens at, from 0.
    pub page: usize,
    pub zoom: Zoom,
    pub arrangement: Arrangement,
    pub full_screen: bool,
    /// The window of the reader without its menu or its tools.
    pub no_menu: bool,
    pub no_tools: bool,
    /// It is called as its file, not by the title of the document.
    pub file_name: bool,
}

/// How a page comes in when the document is shown in full screen. The angles are the way it moves:
/// 0 to the right, 90 up, 180 to the left and 270 down. PDF only has up and to the left for `Wipe`:
/// what pushes or covers that way becomes one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Split { vertical: bool, inwards: bool },
    Blinds { vertical: bool },
    Box { inwards: bool },
    Wipe(u16),
    Dissolve,
    Glitter(u16),
    Push(u16),
    Cover(u16),
    Uncover(u16),
    Fade,
}
/// What a page does in full screen: how it comes in and in how many seconds, and after how many it
/// leaves by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PageShow {
    pub entry: Option<(Entry, f32)>,
    pub after: Option<f32>,
}
impl PageShow {
    /// For the dictionary of the page.
    pub(crate) fn text(&self) -> String {
        let mut s = String::new();
        if let Some((e, secs)) = self.entry {
            let across = |v: bool| if v { "V" } else { "H" };
            let way = |i: bool| if i { "I" } else { "O" };
            let how = match e {
                Entry::Split { vertical, inwards } => format!("Split/Dm/{}/M/{}", across(vertical), way(inwards)),
                Entry::Blinds { vertical } => format!("Blinds/Dm/{}", across(vertical)),
                Entry::Box { inwards } => format!("Box/M/{}", way(inwards)),
                Entry::Wipe(d) => format!("Wipe/Di {d}"),
                Entry::Dissolve => "Dissolve".into(),
                Entry::Glitter(d) => format!("Glitter/Di {d}"),
                Entry::Push(d @ (90 | 180)) | Entry::Cover(d @ (90 | 180)) | Entry::Uncover(d @ (90 | 180)) => format!("Wipe/Di {d}"),
                Entry::Push(d) => format!("Push/Di {d}"),
                Entry::Cover(d) => format!("Cover/Di {d}"),
                Entry::Uncover(d) => format!("Uncover/Di {d}"),
                Entry::Fade => "Fade".into(),
            };
            let _ = write!(s, "/Trans<</Type/Trans/D {}/S/{how}>>", n(secs.clamp(0., 60.)));
        }
        if let Some(t) = self.after {
            let _ = write!(s, "/Dur {}", n(t.clamp(0., 86_400.)));
        }
        s
    }
}

impl View {
    /// What goes in the catalogue. `pages`: object and height of each one.
    pub(crate) fn catalog(&self, bookmarks: bool, tagged: bool, pages: &[(usize, f32)]) -> String {
        let panel = match self.panel {
            Panel::Automatic | Panel::Bookmarks if bookmarks => Some("UseOutlines"),
            Panel::Automatic => None,
            Panel::Nothing | Panel::Bookmarks => Some("UseNone"),
            Panel::Thumbnails => Some("UseThumbs"),
        };
        let mut s = match panel {
            _ if self.full_screen => "/PageMode/FullScreen".to_string(),
            Some(p) => format!("/PageMode/{p}"),
            None => String::new(),
        };
        s += match self.arrangement {
            Arrangement::Reader => "",
            Arrangement::Single => "/PageLayout/SinglePage",
            Arrangement::Continuous => "/PageLayout/OneColumn",
            Arrangement::Facing => "/PageLayout/TwoColumnLeft",
            Arrangement::Book => "/PageLayout/TwoColumnRight",
        };
        if let Some((id, height)) = pages.get(self.page.min(pages.len().saturating_sub(1))).filter(|_| self.page > 0 || self.zoom != Zoom::Reader) {
            let _ = match self.zoom {
                Zoom::Reader => write!(s, "/OpenAction[{id} 0 R/XYZ null {} null]", n(*height)),
                Zoom::Page => write!(s, "/OpenAction[{id} 0 R/Fit]"),
                Zoom::Width => write!(s, "/OpenAction[{id} 0 R/FitH {}]", n(*height)),
                Zoom::Percent(k) => write!(s, "/OpenAction[{id} 0 R/XYZ null {} {}]", n(*height), n(k.clamp(5, 6400) as f32 / 100.)),
            };
        }
        // The panel seen on leaving the full screen.
        let after = panel.filter(|_| self.full_screen).map_or(String::new(), |p| format!("/NonFullScreenPageMode/{p}"));
        // An accessible one has to show its title.
        let title = !self.file_name || tagged;
        let bars = [(self.no_menu, "/HideMenubar true"), (self.no_tools, "/HideToolbar true")].map(|(on, t)| if on { t } else { "" }).concat();
        let _ = write!(s, "/ViewerPreferences<</DisplayDocTitle {title}{bars}{after}>>");
        s
    }
}

/// How dark the text across the pages is.
const DARK: f32 = 0.25;
impl crate::State<'_> {
    /// The text across a page, over what it has.
    pub(crate) fn watermark(&mut self, s: &mut crate::Content, letters: &mut crate::Letters, overlays: &mut std::collections::BTreeMap<u32, f32>, (w, h): (f32, f32)) {
        let op: &options::Options = self.op;
        let Some(shape) = op.watermark.as_deref().filter(|f| f.width > 0. && w > 0. && h > 0.) else { return };
        let size = (w.hypot(h) * 0.7 / shape.width).min(w.min(h) * 0.25);
        let angle = h.atan2(w);
        let (sn, cs) = angle.sin_cos();
        let (px, py) = (-shape.width * size / 2., size * 0.33);
        let at = (w / 2. + px * cs + py * sn, h / 2. + px * sn - py * cs);
        let k = (DARK * 100.) as u32;
        overlays.insert(k, DARK);
        let tagged = self.op.tags.is_some();
        let _ = write!(s, "{}q /V{k} gs .4 g .4 G\n", if tagged { "/Artifact BMC\n" } else { "" });
        self.text(s, letters, at, size, shape, angle.to_degrees());
        s.push_str(if tagged { "\nQ\nEMC\n" } else { "\nQ\n" });
    }
}
