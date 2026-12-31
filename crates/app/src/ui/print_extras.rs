//! What a PDF takes from the document beyond its pages: the structure of a tagged PDF and
//! the form fields.
use super::super::paper::{Job, Origin};
use super::super::*;

/// The open text document has form fields.
pub(super) fn has_forms(p: &Tab) -> bool {
    matches!(&p.view, View::Word(v) if v.slides.is_none() && v.document().is_some_and(|d| d.forms))
}

/// The same without waiting for it to be ready to be edited.
pub(in crate::ui) fn goes_with_forms(p: &Tab) -> bool {
    has_forms(p) || matches!(&p.view, View::Word(v) if v.slides.is_none() && !v.is_editing()) && file_has_forms(&p.path)
}

impl App {
    /// Adds the structure and the fields to a PDF job. The text document is read for editing
    /// if it was not yet, and then its pages are the ones that go, so that both agree.
    pub(in crate::ui) fn pdf_extras(&mut self, t: &mut Job, tagged: bool, forms: bool) {
        let is_text = matches!(self.tabs.get(self.current).map(|p| &p.view), Some(View::Word(v)) if v.slides.is_none());
        let ui = crate::lang::lang().code();
        if is_text && !self.load_editing() {
            // A document that cannot be edited still has its text in reading order.
            if tagged {
                t.op.tags = Some(Arc::new(pdf::Structure::plain(ui)));
            }
            return;
        }
        self.as_printed();
        let Some(p) = self.tabs.get(self.current) else { return };
        match &p.view {
            View::Word(v) if v.slides.is_none() => {
                let Some(e) = v.editor() else { return };
                if matches!(t.origin, Origin::Pages(..)) {
                    t.origin = Origin::Pages(Arc::new(v.pages.clone()), vec![]);
                }
                let pages: &[Page] = match &t.origin {
                    Origin::Pages(p, _) => p.ready().unwrap_or(&[]),
                    Origin::Workbook { .. } => return,
                };
                if tagged {
                    let lang = document::lang::main_language(&e.doc).unwrap_or_else(|| ui.to_string());
                    t.op.tags = Some(Arc::new(pdf::tags::from_document(&e.doc, &lang)));
                }
                if forms && e.doc.forms {
                    t.op.forms = Arc::new(pdf::forms::from_fields(&e.all_forms(), pages));
                }
            }
            // Slides and sheets: their text in the order it is drawn.
            _ if tagged => t.op.tags = Some(Arc::new(pdf::Structure::plain(ui))),
            _ => {}
        }
    }
}

/// What is printed of a presentation.
pub(super) struct Slides {
    pub pages: Vec<Page>,
    pub notes: Vec<presentation::Notes>,
    pub notes_page: presentation::NotesPage,
    pub topics: Vec<super::Topic>,
    /// Which of them is the slide in view.
    pub current: usize,
    /// Which slide each one is, if some are left out.
    pub numbers: Vec<usize>,
    /// What each one does in a PDF seen in full screen.
    pub shows: Vec<pdf::PageShow>,
}
/// How the slides come in and leave by themselves, with the transitions a PDF has. The ones it has
/// not are the most alike.
pub(in crate::ui) fn shows(v: &mut crate::ui::impress::SlidesView, slides: &[usize]) -> Vec<pdf::PageShow> {
    use pdf::Entry;
    use presentation::transition::{Direction, Kind};
    if v.is_drawing() {
        return vec![];
    }
    let of = |v: &mut crate::ui::impress::SlidesView, i: usize| {
        let t = v.transition(i);
        let angle = match t.dir {
            Direction::Right => 0,
            Direction::Up => 90,
            Direction::Left => 180,
            Direction::Down => 270,
        };
        let vertical = matches!(t.dir, Direction::Left | Direction::Right);
        let entry = match t.kind {
            Kind::Nothing => None,
            Kind::Fade | Kind::Black | Kind::Random | Kind::Morph(_) => Some(Entry::Fade),
            Kind::Push => Some(Entry::Push(angle)),
            Kind::Wipe => Some(Entry::Wipe(angle)),
            Kind::Cover => Some(Entry::Cover(angle)),
            Kind::Uncover => Some(Entry::Uncover(angle)),
            Kind::Split => Some(Entry::Split { vertical, inwards: matches!(t.dir, Direction::Left | Direction::Up) }),
            Kind::Dissolve | Kind::Checker => Some(Entry::Dissolve),
            Kind::Zoom => Some(Entry::Box { inwards: t.dir == Direction::Right }),
            Kind::Shape | Kind::Diamond | Kind::Plus | Kind::News => Some(Entry::Box { inwards: false }),
            Kind::Wedge | Kind::Wheel(_) => Some(Entry::Split { vertical: true, inwards: false }),
            Kind::Blinds | Kind::Comb | Kind::Bars => Some(Entry::Blinds { vertical }),
            Kind::Strips => Some(Entry::Glitter(315)),
        };
        let after = v.advance(i).map(|ms| ms as f32 / 1000.);
        pdf::PageShow { entry: entry.filter(|_| t.ms > 0).map(|e| (e, t.ms as f32 / 1000.)), after }
    };
    let shows: Vec<_> = slides.iter().map(|i| of(v, *i)).collect();
    if shows.iter().all(|s| *s == Default::default()) { vec![] } else { shows }
}
/// A strip under each slide with its name and when it is printed. The slide is not touched: the
/// page is taller, so it goes well with any size of paper and any number per sheet.
fn put_captions(v: &mut crate::ui::impress::SlidesView, pages: &mut [Page], shown: &[usize], f: &mut Fonts) {
    let picture = format!("{} HH:mm", ooxml::regional::current().short_date.replace('m', "M"));
    let now = document::fields::now_as(&picture, "");
    let face = f.find("Carlito", false, false);
    let now = f.shape_text(&face, &now);
    for (p, &i) in pages.iter_mut().zip(shown) {
        let own = v.editor.as_mut().and_then(|e| e.nombre_pagina(i));
        let name = own.unwrap_or_else(|| trf!("Diapositiva {}", i + 1));
        let (y, size) = (p.height, (p.width.min(p.height) / 45.).max(6.));
        let tall = size * 2.;
        let edge = size * 0.6;
        // What hangs below the slide does not reach the strip.
        p.commands.push(Command::Rect { x: 0., y, w: p.width, h: tall, color: 0xFFFFFF });
        let at = |x: f32, shape| Command::Text { x, y: y + size * 1.35, size, color: 0x404040, shape, rotation: 0. };
        let right = p.width - edge - now.width * size;
        p.commands.push(at(right, now.clone()));
        // Long names stop before the date.
        p.commands.push(Command::Clip { x: 0., y, w: (right - edge).max(0.), h: tall });
        p.commands.push(at(edge, f.shape_text(&face, &name)));
        p.commands.push(Command::EndClip);
        p.height += tall;
    }
}
/// The comments of those slides in their pages, each at the point of its mark (so of no height), where the notes of a PDF go. `true` if there are any.
pub(in crate::ui) fn with_comments(v: &mut crate::ui::impress::SlidesView, pages: &mut [layout::Page], shown: &[usize]) -> bool {
    for (p, i) in pages.iter_mut().zip(shown) {
        p.balloons.extend(v.comments_of(*i).iter().enumerate().map(|(k, c)| layout::Balloon { x: c.at.0, y: c.at.1, h: 0., comment: k, data: Arc::new(document::Comment { author: c.author.clone(), date: c.date.clone(), text: c.text.clone(), ..Default::default() }) }));
    }
    pages.iter().any(|p| !p.balloons.is_empty())
}
/// The name in a PDF of a page that others lead to, by its position.
pub(in crate::ui) fn page_target(i: usize) -> String {
    format!("#page:{i}")
}
/// Whether some of those pages lead to others.
pub(in crate::ui) fn leads_to_slides(p: &Page) -> bool {
    p.links.iter().any(|l| l.target.starts_with('#'))
}
/// What leads to another slide says in which of those pages it is. Nothing leads to those left out.
pub(in crate::ui) fn link_slides(v: &mut crate::ui::impress::SlidesView, pages: &mut [Page], shown: &[usize]) {
    let Some(e) = v.editor.as_mut() else { return };
    let last = pages.len().saturating_sub(1);
    for (at, p) in pages.iter_mut().enumerate() {
        for l in p.links.iter_mut().filter(|l| l.target.starts_with('#')) {
            let to = match e.action_at(&l.target) {
                Some(presentation::ClickAction::Slide(k)) => shown.iter().position(|i| *i == k),
                Some(presentation::ClickAction::Jump(j)) => match presentation::JUMPS.get(j).map(|j| j.0) {
                    Some("nextslide") => (at < last).then_some(at + 1),
                    Some("previousslide") => at.checked_sub(1),
                    Some("firstslide") => Some(0),
                    Some("lastslide") => Some(last),
                    _ => None,
                },
                _ => None,
            };
            if let Some(k) = to {
                l.target = page_target(k).into();
            }
        }
    }
}
/// The slides that are printed, with the hidden ones or without them, and with their caption.
pub(super) fn slides(v: &mut crate::ui::impress::SlidesView, hidden: bool, caption: bool, paper: bool, f: &mut Fonts) -> Slides {
    let shown = if hidden { (0..v.num()).collect() } else { v.shown() };
    let notes = shown.iter().map(|&i| v.rich_notes_of(i)).collect();
    let mut notes_page = v.notes_page();
    let mut pages = v.pages_of(&shown, paper, f);
    link_slides(v, &mut pages, &shown);
    with_comments(v, &mut pages, &shown);
    let topics = if v.is_drawing() { vec![] } else { v.topics(&pages, &shown) };
    if caption {
        put_captions(v, &mut pages, &shown, f);
    }
    let current = shown.iter().position(|&i| i >= v.current).unwrap_or(shown.len().saturating_sub(1));
    let shows = shows(v, &shown);
    let numbers = if shown.len() < v.num() { shown } else { vec![] };
    notes_page.numbers.clone_from(&numbers);
    Slides { pages, notes, notes_page, topics, current, numbers, shows }
}
impl App {
    /// The hidden slides or the captions were asked for, or left out: what the dialog has, again.
    pub(super) fn reread_slides(&mut self) {
        let Some(d) = self.imp.dialog.as_mut() else { return };
        let Some(View::Slides(v)) = self.tabs.iter_mut().find(|p| p.id == d.tab).map(|p| &mut p.view) else { return };
        let s = slides(v, d.hidden, d.caption, d.mode == super::print::Mode::Print, &mut self.fonts);
        (d.font, d.notes, d.topics, d.current) = (Some(Arc::new(s.pages) as super::imposition::Pages), Arc::new(s.notes), Arc::new(s.topics), s.current);
        (d.numbers, d.notes_page, d.shows) = (s.numbers, s.notes_page, s.shows);
        d.redo();
    }
}

/// Reads in another thread whether the file of a text has form fields, without preparing it to be edited.
pub(super) fn look_for_forms(path: PathBuf, em: EventSender, stamp: u64) {
    std::thread::spawn(move || {
        let found = catch_unwind(AssertUnwindSafe(|| file_has_forms(&path))).unwrap_or(false);
        if found {
            em(Event::Printer(super::Warning::Forms(stamp, true)));
        }
    });
}
pub(super) fn file_has_forms(path: &Path) -> bool {
    let kind = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    match &*kind {
        "docx" | "docm" | "dotx" | "dotm" => {
            let Ok(mut q) = ooxml::Package::open(path) else { return false };
            let Ok(part) = q.primary() else { return false };
            q.part(&part).is_ok_and(|b| form_markers(&b))
        }
        "odt" | "ott" => std::fs::read(path).ok().and_then(|b| odf::repack::part(&b, "content.xml").ok()).is_some_and(|b| odf_form_markers(&b)),
        "fodt" => std::fs::read(path).is_ok_and(|b| odf_form_markers(&b)),
        "rtf" => std::fs::read(path).is_ok_and(|b| has_any(&b, &[b"\\formfield"])),
        _ => false,
    }
}
fn has_any(b: &[u8], marks: &[&[u8]]) -> bool {
    marks.iter().any(|m| memchr::memmem::find(b, m).is_some())
}
/// The same in a text of OpenDocument: content controls of those kinds, the old fields and the places to fill in.
fn odf_form_markers(b: &[u8]) -> bool {
    has_any(b, &[b":checkbox=\"true\"", b":dropdown=\"true\"", b":combobox=\"true\"", b":date=\"true\"", b":plain-text=\"true\"", b"<field:fieldmark", b"<text:placeholder "])
}
/// What only form fields have: old fields' data, or content controls of a kind that is filled in.
pub(super) fn form_markers(b: &[u8]) -> bool {
    has_any(b, &[b"ffData>", b"checkbox>", b"dropDownList>", b"comboBox>", b":date ", b":text/>"])
}

impl super::Dialog {
    /// The fields were found after opening: the option appears, on.
    pub(super) fn offer_forms(&mut self) {
        if self.panes.first().is_some_and(|p| p.1.contains(&super::Row::Forms)) {
            return;
        }
        self.forms = true;
        let row = self.rows.get(self.focus).copied();
        if let Some(p) = self.panes.first_mut() {
            let at = p.1.iter().position(|r| *r == super::Row::Tagged).map_or(p.1.len(), |i| i + 1);
            p.1.insert(at, super::Row::Forms);
        }
        if self.pane == 0 {
            self.rows = self.panes[0].1.clone();
            self.focus = row.and_then(|r| self.rows.iter().position(|x| *x == r)).unwrap_or(0);
        }
    }
}
