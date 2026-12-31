//! RustyImpress: presentations with their thumbnails, the slide being edited and its notes.
//! What was read on opening is shown as is; the editor is created on the first change and from
//! then on each changed slide is redrawn on its own, never the whole presentation.
use super::*;
use presentation::edit::{Editor, ParaFormat, TextFormat, BodyPos, Clip, SHAPES};
use presentation::transition::{Direction, Kind, Transition, KINDS};
use presentation::ShapeView;
use std::collections::HashMap;

mod spelling;
pub(super) mod access;
mod animation_pane;
mod effect_options;
mod motion_path;
pub(super) mod pen_tool;
mod transition_options;
pub(super) mod at_hand;
mod sections;
mod sorter;
pub(super) mod tone;
pub(super) mod deck;
pub(super) mod previews;
pub(super) mod object_pane;
pub(super) mod side_panel;
mod object_styles;
pub(super) mod page_files;
mod zoom_dialog;
pub(super) mod pdf_form;
mod shape_search;
pub(super) mod redact;
mod slide_page;
pub(super) mod rich;
pub(super) mod notes_text;
mod notes_master;
pub(in crate::ui) mod early_editor;
pub(super) mod names;
pub(super) use stroke::draw_shapes::preview as preview_shape;
mod extra;
mod show_settings;
pub(super) mod film_dialog;
pub(super) mod versus;
mod outline;
mod notes_page;
pub(super) mod page_sizes;
pub(super) mod media_view;
pub(super) mod media_file;
pub(super) mod clip_files;
pub(super) mod media_insert;
mod media_options;
pub(super) mod placing;
mod undo;
pub(super) mod wrap;
pub(crate) use media_insert::EXTENSIONS as MEDIA_EXTENSIONS;
pub(super) mod designs;
pub(super) mod more;
mod master;
mod footer;
pub(super) mod paint;
mod prompts;
mod holder_icons;
pub(super) mod layout_menu;
mod hit;
mod mouse;
mod svg;
pub(super) mod stroke;
mod swap_font;
pub(super) mod clip;
pub(super) mod paste_special;
pub(super) mod objects;
mod object_format;
mod crop;
pub(super) mod paragraph;
mod arrange;
pub(super) mod letter_format;
mod cells;
mod cells_clip;
mod table_lines;
mod prose_clip;
mod equations;
pub(super) mod action;
mod comments;
pub(super) mod place_shape;
/// Dialogs of what is chosen with the mouse, for the tests that go through them all: of a clip, between two
/// shapes, and leaning.
#[cfg(test)]
pub(super) const OUT_OF_MENUS: [Action; 3] =
    [Action::Impress(Op::Extra(extra::OpX::MediaOptions)), Action::Impress(Op::Extra(extra::OpX::Obj(objects::OpO::Curve(curve_edit::CurveCmd::Blend)))), Action::Impress(Op::Extra(extra::OpX::Obj(objects::OpO::Curve(curve_edit::CurveCmd::Slant))))];
#[cfg(test)]
mod many_tests;
mod curve_edit;
mod shape_tools;
mod art_drawings;
mod art_gallery;
mod drag_cache;
pub(super) mod dropper;
mod group_edit;
pub(super) mod units;
mod beside;
mod fontwork;
pub(super) mod transform;
mod protect;
use objects::obj;
pub(super) use stroke::LIBRARY as SHAPE_LIBRARY;
pub(super) use stroke::{drawing_file_menu, Drawing, OpD};
pub(super) use designs::design_name;
pub(super) use more::{entrance_names, Mode};
pub(super) use master::OpP;
pub(super) use extra::OpX;
pub(super) use objects::OpO;
pub(super) use curve_edit::CurveCmd;
pub(super) use deck::DeckCmd;
pub(super) use sections::SectionCmd;
pub(super) use place_shape::TEXT_BOX;
pub(super) use stroke::draw_shapes::frame as gallery_frame;
pub(super) use stroke::draw_snap::SnapCmd;
pub(super) use stroke::draw_image;
pub(super) use stroke::{view_items, DrawCmd};

/// Commands specific to presentations.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    NewPresentation,
    NewSlideMenu,
    InsertMenu,
    ArrangeMenu,
    TransitionMenu,
    OutlineMenu,
    /// New slide with that layout from the master.
    New(u8),
    Duplicate,
    DeleteSlide,
    Hide,
    TextBox,
    Shape(u8),
    ToFront(bool),
    DeleteShapes,
    Outline(Option<u32>),
    Transition(u8),
    TransitionAll,
    /// A click on the notes while not typing in them.
    Notes,
    /// Slideshow and presenter console.
    SlideShow(super::slides::ShowCmd),
    AnimationMenu,
    /// Entrance or exit effect from `EFFECTS`, or removing it.
    Effect(u8, bool),
    Group,
    Ungroup,
    /// Turns the chosen shapes, in degrees.
    Rotate(i16),
    LayoutMenu,
    /// Another layout for the slide in view.
    Layout(u8),
    ViewMenu,
    /// Normal view, slide sorter or master.
    Mode(u8),
    /// The slides in their colours, in greys or in black and white: only how they are seen.
    Tone(tone::Tone),
    /// Table rows and columns: above, below, remove row; left, right, remove column.
    Table(u8),
    ExportPng,
    /// Drawing tools (RustyDraw), also usable on slides.
    Drawing(OpD),
    /// Master view, backgrounds and designs.
    Master(OpP),
    /// Animation pane, show settings, outline and notes page views, media.
    Extra(OpX),
}
/// Name in the "»" menu of a bar of the buttons whose help says more than that.
/// All the buttons of the format bar of the slides, or of the drawings; `None` is a separator.
pub(super) fn bar_buttons(drawing: bool) -> Vec<Option<Action>> {
    if drawing { stroke::bar_buttons() } else { paint::bar_buttons() }
}
pub(super) fn hidden_name(a: Action) -> Option<&'static str> {
    if a == Action::Image {
        return Some("Imagen");
    }
    let Action::Impress(o) = a else { return None };
    if let Op::Drawing(d) = o {
        return stroke::hidden_name(d).or(Some(op_help(o)));
    }
    if o == Op::Extra(OpX::Obj(OpO::ListMenu)) {
        return Some("Lista");
    }
    Some(master::TAIL_MENUS.iter().find(|x| x.1 == o).map_or(op_help(o), |x| x.0))
}
pub(super) fn op_help(o: Op) -> &'static str {
    match o {
        Op::NewSlideMenu => "Diapositiva nueva",
        Op::InsertMenu => "Insertar cuadro de texto, imagen, forma o tabla",
        Op::ArrangeMenu => "Traer al frente o enviar al fondo, agrupar, girar, voltear y alinear",
        Op::TransitionMenu => "Transición al llegar a esta diapositiva",
        Op::OutlineMenu => "Color del contorno",
        Op::AnimationMenu => "Efecto de entrada o salida de lo elegido",
        Op::LayoutMenu => "Diseño de esta diapositiva",
        Op::ViewMenu => "Normal, clasificador de diapositivas, patrón y zoom",
        Op::Drawing(d) => stroke::help(d),
        Op::Master(p) => master::help(p),
        Op::Extra(x) => extra::help(x),
        _ => "",
    }
}

/// How much bigger a page is on a screen where it fits. A size rounded to whole pixels, as
/// 16:9 on 1366×768, leaves no edge of the background.
pub(super) fn scale_to_fit((pw, ph): (f32, f32), w: usize, h: usize) -> f32 {
    let (kw, kh) = (w as f32 / pw, h as f32 / ph);
    let k = kw.min(kh);
    if w as f32 - pw * k < 1. && h as f32 - ph * k < 1. { kw.max(kh) } else { k }
}
/// Image already drawn.
pub(super) struct Map {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}
impl Map {
    /// Draws a whole page at `w`×`h` points.
    pub(super) fn from_page(page_idx: &Page, w: usize, h: usize, background: u32, painter: &mut Painter) -> Map {
        let (w, h) = (w.clamp(1, 8000), h.clamp(1, 8000));
        let mut px = vec![background; w * h];
        let mut l = Canvas::new(&mut px, w, h);
        let k = scale_to_fit((page_idx.width.max(1.), page_idx.height.max(1.)), w, h);
        let (x, y) = (((w as f32 - page_idx.width * k) / 2.).round(), ((h as f32 - page_idx.height * k) / 2.).round());
        l.push_clip(x, y, page_idx.width * k, page_idx.height * k);
        painter.paint(&mut l, &page_idx.commands, k, x, y);
        Map { w, h, px }
    }
}

impl SlidesView {
    /// The thumbnail of a page, which is made again if it lacks something.
    fn keep_thumbnail(&mut self, key: u64, p: &Page, (w, h): (usize, usize), painter: &mut Painter) {
        painter.unfinished = false;
        let seen = self.toned(&p.commands, (p.width, p.height)).map(|commands| Page { width: p.width, height: p.height, commands, ..Default::default() });
        let mut m = Map::from_page(seen.as_ref().unwrap_or(p), w, h, 0xFFFFFF, painter);
        if self.extra.tone != tone::Tone::Color {
            render::canvas::greyscale(&mut m.px);
        }
        self.thumbnails.insert(key, m);
        if painter.unfinished {
            self.unfinished.push(key);
        }
    }
    pub(super) fn finish_thumbnails(&mut self) {
        for k in std::mem::take(&mut self.unfinished) {
            self.thumbnails.remove(&k);
        }
    }
}

/// The version of a `Sheet` that was not drawn again after a change: no slide has it.
const LATE: u64 = u64::MAX;
/// The slide being edited, drawn with its shapes recorded.
pub(super) struct Sheet {
    i: usize,
    show: u64,
    page: Arc<Page>,
    shapes: Vec<ShapeView>,
}
/// Typing in a shape.
#[derive(Clone, Debug)]
pub(super) struct InText {
    pub shape: u32,
    pub body: u32,
    pub cur: BodyPos,
    pub anchor: BodyPos,
    /// Format for whatever is typed next.
    pub pending: Vec<TextFormat>,
    /// Column aimed for when going up and down.
    pub x: Option<f32>,
}
impl InText {
    pub(super) fn range(&self) -> (BodyPos, BodyPos) {
        (self.cur.min(self.anchor), self.cur.max(self.anchor))
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Gesture {
    #[default]
    Nothing,
    /// Moving the selected shapes: from where and by how much, in slide points.
    /// `write`: if released without moving, typing starts in that shape.
    Move { from: (f32, f32), d: (f32, f32), shift: bool, write: Option<u32> },
    /// Resizing through a handle; `flip`, when it is past the opposite side.
    Size { id: u32, handle: u8, bbox0: [f32; 4], bbox: [f32; 4], from: (f32, f32), shift: bool, flip: (bool, bool) },
    /// Selecting with a marquee.
    Frame { from: (f32, f32), until: (f32, f32) },
    Text,
    /// Moving a thumbnail somewhere else.
    Mini { de: usize, a: usize, moved: bool },
    /// Moving the section that begins at a slide to where another one begins.
    Section { i: usize, a: usize, moved: bool },
    /// Turning a shape by its handle: angle before and now.
    Rotate { id: u32, g0: f32, g: f32, shift: bool },
    /// Drawing a new shape or line with a tool, from one corner (or end) to the other.
    Create { from: (f32, f32), until: (f32, f32) },
    /// Drawing a freehand line.
    Freehand { points: Vec<(f32, f32)> },
    /// Moving end `k` (0 start, 1 end) of a line.
    Endpoint { id: u32, k: u8, other: (f32, f32), point: (f32, f32) },
    /// Cropping a picture with one of its handles, or moving it behind its frame.
    Crop { id: u32, handle: u8, from: (f32, f32), before: [f32; 4], crop: [f32; 4] },
    /// Moving the mark of a comment, or opening it.
    Comment { k: usize, from: (f32, f32), d: (f32, f32) },
    /// Moving a guide, or taking a new one (`None`) from a ruler.
    Guide { k: Option<usize>, vertical: bool, at: f32 },
    /// Drawing a curve or changing its points.
    Curve(curve_edit::Grab),
    /// Moving adjust handle `k` of a fontwork shape, now at `to` (slide points).
    Warp { id: u32, k: u8, to: (f32, f32) },
    /// Resizing several shapes by the box around them.
    SizeAll { handle: u8, box0: [f32; 4], bbox: [f32; 4], from: (f32, f32) },
    /// Turning several shapes about the centre of the box around them.
    TurnAll { box0: [f32; 4], g: f32 },
    /// Making what is chosen lean, by the middle of a side.
    Slant { handle: u8, box0: [f32; 4], from: (f32, f32), s: presentation::edit::Slant },
    /// Moving the line after a column or a row of a table.
    Line(table_lines::TableLine),
}
/// Where each thing ended up in the last drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct TextPos {
    pub panel: Rect,
    pub canvas: Rect,
    pub notes: Rect,
    pub ox: f32,
    pub oy: f32,
    pub k: f32,
    pub mini: (f32, f32),
    pub step: f32,
}

pub struct SlidesView {
    read_cells: Vec<Arc<Page>>,
    read_says: presentation::Says,
    hidden_items: Vec<bool>,
    read_sections: Vec<(usize, String)>,
    read_scale: ooxml::drawing_scale::Scale,
    read_margins: [f32; 4],
    notes: Vec<presentation::Notes>,
    read_notes_page: presentation::NotesPage,
    read_comments: Vec<Arc<Vec<presentation::edit::Comment>>>,
    transitions: Vec<Transition>,
    /// Slides whose empty placeholders are not said yet: only the editor knows them.
    unfilled: Vec<(usize, Vec<ShapeView>)>,
    /// Video and sound of the slides, as read: until it is edited.
    read_clips: Vec<(usize, Vec<presentation::edit::MediaClip>)>,
    advances: Vec<Option<u32>>,
    pub(super) editor: Option<Editor>,
    pub(super) read_only: Option<String>,
    /// Pages of changed slides, by version.
    finished: HashMap<u64, Arc<Page>>,
    pub current: usize,
    sheet: Option<Sheet>,
    pub(super) sel: Vec<u32>,
    /// Where `shape` found the last one.
    last_shape: std::cell::Cell<usize>,
    pub(super) text: Option<InText>,
    pub(super) gesture: Gesture,
    pub(super) scroll_off: f32,
    thumbnails: HashMap<u64, Map>,
    /// Those with an object that is still being painted.
    unfinished: Vec<u64>,
    thumbs_width: (usize, usize),
    /// Notes being typed.
    pub(super) notes_field: Option<TextField>,
    /// Notes of the slide in view, already read.
    shown_notes: Option<(usize, presentation::Notes)>,
    pub(super) position: TextPos,
    clip: Option<Clip>,
    pub(super) panel_focus: bool,
    pub(super) without_notes: bool,
    /// Unknown words of each slide.
    pub misspellings: crate::word_view::spelling::Misspellings,
    pub(super) extra: more::Extra,
    /// Drawing mode (RustyDraw): tools, grid and zoom. `None` for presentations.
    pub(super) drawing: Option<Box<Drawing>>,
}

impl SlidesView {
    pub fn from_read(p: presentation::Presentation) -> SlidesView {
        SlidesView {
            read_cells: p.pages.into_iter().map(Arc::new).collect(),
            read_says: p.says,
            hidden_items: p.hidden_items,
            read_sections: p.sections,
            read_scale: p.scale,
            read_margins: p.margins,
            notes: p.notes,
            read_notes_page: p.notes_page,
            read_comments: p.comments,
            transitions: p.transitions,
            unfilled: p.unfilled,
            read_clips: p.clips,
            advances: p.advances,
            editor: None,
            read_only: None,
            finished: HashMap::new(),
            current: 0,
            sheet: None,
            sel: vec![],
            last_shape: Default::default(),
            text: None,
            gesture: Gesture::Nothing,
            scroll_off: 0.,
            thumbnails: HashMap::new(),
            unfinished: vec![],
            thumbs_width: (0, 0),
            notes_field: None,
            shown_notes: None,
            position: TextPos::default(),
            clip: None,
            panel_focus: false,
            without_notes: false,
            misspellings: Default::default(),
            extra: more::Extra::default(),
            drawing: None,
        }
    }
    pub fn fresh(e: Editor) -> SlidesView {
        let mut v = Self::from_read(presentation::Presentation { scale: Default::default(), margins: Default::default(), pages: vec![], hidden_items: vec![], sections: vec![], notes: vec![], notes_page: Default::default(), comments: vec![], warnings: vec![], transitions: vec![], advances: vec![], unfilled: vec![], clips: vec![], says: Default::default() });
        v.editor = Some(e);
        v
    }
    pub(super) fn leave_editing(&mut self) {
        // Without the pages as they were read, the editor is what is drawn.
        if self.editor.is_some() && !self.read_cells.is_empty() {
            (self.editor, self.sheet, self.text, self.notes_field) = (None, None, None, None);
            self.sel.clear();
        }
    }
    pub fn num(&self) -> usize {
        self.editor.as_ref().map_or(self.read_cells.len(), |e| e.num())
    }
    pub(super) fn show(&self, i: usize) -> u64 {
        self.editor.as_ref().map_or(i as u64 + 1, |e| e.version(i))
    }
    pub fn hidden(&mut self, i: usize) -> bool {
        match &mut self.editor {
            Some(e) => e.hidden(i),
            None => self.hidden_items.get(i).copied().unwrap_or(false),
        }
    }
    pub fn transition(&mut self, i: usize) -> Transition {
        match &mut self.editor {
            Some(e) => e.transition(i),
            None => self.transitions.get(i).copied().unwrap_or_default(),
        }
    }
    /// Milliseconds after which a slide goes on by itself, if it does.
    pub fn advance(&mut self, i: usize) -> Option<u32> {
        match &mut self.editor {
            Some(e) => e.advance(i),
            None => self.advances.get(i).copied().flatten(),
        }
    }
    /// Title of a slide, if it can be read.
    pub(super) fn title(&mut self, i: usize) -> String {
        self.editor.as_mut().map(|e| e.title(i)).unwrap_or_default()
    }
    /// Title and texts of each slide that is printed, to print the outline. Before editing, what
    /// is on the page.
    pub(super) fn topics(&mut self, pages: &[Page], shown: &[usize]) -> Vec<imposition::Topic> {
        (0..pages.len())
            .map(|i| match &mut self.editor {
                Some(e) => {
                    let o = e.outline(shown.get(i).copied().unwrap_or(i));
                    (o.title.unwrap_or_default(), o.body.unwrap_or_default())
                }
                None => {
                    let text = pages[i].text();
                    let mut l = text.lines().filter(|l| !l.trim().is_empty()).map(String::from);
                    (l.next().unwrap_or_default(), l.map(|l| (0, l)).collect())
                }
            })
            .collect()
    }
    /// The page of a slide, for thumbnails, presenting or exporting.
    pub(super) fn page(&mut self, i: usize, f: &mut Fonts) -> Option<Arc<Page>> {
        if i >= self.num() {
            return None;
        }
        let show = self.show(i);
        if show >= 1 && show as usize <= self.read_cells.len() {
            return self.read_cells.get(show as usize - 1).cloned();
        }
        // Fontwork being typed in is flat only where it is typed: here, always bent.
        let flat = self.editor.as_ref().and_then(|e| e.flat());
        if let Some(h) = self.sheet.as_ref().filter(|h| h.i == i && h.show == show && flat.is_none()) {
            return Some(h.page.clone());
        }
        if let Some(p) = self.finished.get(&show) {
            return Some(p.clone());
        }
        let e = self.editor.as_mut()?;
        e.set_flat(None);
        let r = catch_unwind(AssertUnwindSafe(|| e.draw(i, f)));
        e.set_flat(flat);
        let p = Arc::new(r.ok()?.ok()?.0);
        self.store_done(show, p.clone());
        Some(p)
    }
    fn store_done(&mut self, show: u64, p: Arc<Page>) {
        if show as usize <= self.read_cells.len() {
            return;
        }
        // Anything from versions that no longer exist is forgotten every now and then.
        if self.finished.len() > self.num() + 64 {
            let alive: std::collections::HashSet<u64> = self.editor.as_ref().map(|e| e.versions().into_iter().collect()).unwrap_or_default();
            self.finished.retain(|v, _| alive.contains(v));
        }
        self.finished.insert(show, p);
    }
    /// The pages for the PDF and for printing: those of the slides in `shown`. Those of a drawing
    /// carry the layers that are printed, not those that are seen. `paper`: they go to a printer.
    pub fn every(&mut self, paper: bool, f: &mut Fonts) -> Vec<Page> {
        let shown = self.shown();
        self.pages_of(&shown, paper, f)
    }
    pub(super) fn pages_of(&mut self, slides: &[usize], paper: bool, f: &mut Fonts) -> Vec<Page> {
        let drawing = self.is_drawing();
        slides.iter().copied().filter_map(|i| self.editor.as_mut().filter(|_| drawing || paper).and_then(|e| e.printed(i, paper, f)).or_else(|| self.page(i, f).map(|p| (*p).clone()))).collect()
    }
    /// The slides that are printed: hidden ones are left out, as LibreOffice does, unless all
    /// of them are hidden.
    pub fn shown(&mut self) -> Vec<usize> {
        let v: Vec<usize> = (0..self.num()).filter(|&i| !self.hidden(i)).collect();
        if v.is_empty() { (0..self.num()).collect() } else { v }
    }
    /// Draws the current slide for editing if it has changed.
    pub(super) fn ensure(&mut self, f: &mut Fonts) {
        let n = self.num();
        self.clamp_scroll();
        self.check_group();
        self.sync_fontwork(f);
        let Some(e) = &mut self.editor else {
            self.sheet = None;
            return;
        };
        let (i, show) = (self.current, e.version(self.current));
        if self.sheet.as_ref().is_some_and(|h| h.i == i && h.show == show) || n == 0 {
            return;
        }
        let r = catch_unwind(AssertUnwindSafe(|| e.draw(i, f)));
        self.sheet = match r {
            Ok(Ok((p, shapes))) => {
                let p = Arc::new(p);
                if self.editor.as_ref().is_some_and(|e| e.flat().is_none()) {
                    self.store_done(show, p.clone());
                }
                Some(Sheet { i, show, page: p, shapes })
            }
            _ => None,
        };
        let h = self.sheet.as_ref();
        if !self.sel.is_empty() {
            let there: std::collections::HashSet<u32> = h.iter().flat_map(|h| h.shapes.iter().map(|f| f.id)).collect();
            self.sel.retain(|id| there.contains(id));
        }
        // In a table, the cell has to be there still.
        let valid = |f: &ShapeView, t: &InText| if f.cells.is_empty() { f.text.is_some() } else { f.cells.iter().any(|c| c.text.body == t.body) };
        if self.text.as_ref().is_some_and(|t| h.is_none_or(|h| !h.shapes.iter().any(|f| f.id == t.shape && valid(f, t)))) {
            self.text = None;
        }
    }
    pub(super) fn shapes(&self) -> &[ShapeView] {
        self.sheet.as_ref().map_or(&[], |h| &h.shapes)
    }
    pub(super) fn shape(&self, id: u32) -> Option<&ShapeView> {
        // Those chosen are asked for one after another, and they are usually in the order of the slide.
        let v = self.shapes();
        let from = self.last_shape.get().min(v.len());
        let at = (from..v.len()).chain(0..from).find(|i| v[*i].id == id)?;
        self.last_shape.set(at);
        Some(&v[at])
    }
    /// Lays out a single shape again after typing in it.
    fn relayout(&mut self, id: u32, f: &mut Fonts) {
        #[cfg(test)]
        many_tests::ALONE.set(many_tests::ALONE.get() + 1);
        // The title may be said in others.
        if self.editor.as_ref().is_some_and(|e| e.title_is_said()) && self.shape(id).is_some_and(|s| matches!(s.placeholder.as_deref(), Some("title" | "ctrTitle"))) {
            self.sheet = None;
            return self.ensure(f);
        }
        let (Some(e), Some(h)) = (&mut self.editor, &mut self.sheet) else { return };
        let show = e.version(h.i);
        let Some(k) = h.shapes.iter().position(|x| x.id == id) else { return };
        let Ok((o, mut fv, texts)) = e.draw_shape_and_texts(h.i, id, f) else { return };
        let (a, b) = h.shapes[k].commands;
        let p = Arc::make_mut(&mut h.page);
        if b > p.commands.len() || a > b {
            self.sheet = None;
            return;
        }
        let n = o.len();
        p.commands.splice(a..b, o);
        spelling::replace_texts(p, &h.shapes[k], texts);
        let d = n as isize - (b - a) as isize;
        fv.commands = (a, a + n);
        h.shapes[k] = fv;
        for x in h.shapes.iter_mut().skip(k + 1) {
            x.commands = ((x.commands.0 as isize + d) as usize, (x.commands.1 as isize + d) as usize);
        }
        // With other changes still to be drawn, that shape alone is not all there is to see.
        if h.show == LATE {
            return;
        }
        h.show = show;
        let p = h.page.clone();
        if self.editor.as_ref().is_some_and(|e| e.flat().is_none()) {
            self.store_done(show, p);
        }
    }
    /// Lays out again some shapes whose text changed, and makes them fit. If they are many, the whole
    /// slide once: each one by itself goes over all of it.
    fn relayout_all(&mut self, ids: &[u32], f: &mut Fonts) {
        const FEW: usize = 8;
        if ids.len() <= FEW {
            for id in ids {
                self.relayout(*id, f);
                self.refit(*id, f);
            }
            return;
        }
        self.sheet = None;
        self.ensure(f);
        let set = |t: &presentation::TextView, b: [f32; 4]| match t.frame.fit {
            presentation::Fit::None => true,
            presentation::Fit::Grow => t.grown(b).is_none(),
            presentation::Fit::Shrink => false,
        };
        let i = self.current;
        for id in ids {
            if self.shape(*id).and_then(|s| Some(set(s.text.as_ref()?, s.bbox))).unwrap_or(true) {
                continue;
            }
            if let Some(e) = &mut self.editor {
                let _ = e.refit(i, *id, f);
            }
        }
        self.ensure(f);
    }
    /// After its text changed: the shape as tall as it, or its letters smaller, if it is set so.
    fn refit(&mut self, id: u32, f: &mut Fonts) {
        if self.shape(id).and_then(|s| s.text.as_ref()).is_none_or(|t| t.frame.fit == presentation::Fit::None) {
            return;
        }
        let i = self.current;
        if self.editor.as_mut().is_some_and(|e| e.refit(i, id, f).unwrap_or(false)) {
            self.relayout(id, f);
        }
    }
    /// The same with several, as part of the change just made to them.
    fn fit_again(&mut self, ids: &[u32], f: &mut Fonts) -> Result<(), String> {
        let i = self.current;
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        ids.iter().try_for_each(|id| e.refit(i, *id, f).map(|_| ()))
    }
    pub fn is_modified(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.is_modified()) || self.notes_field.as_ref().is_some_and(|c| self.shown_notes.as_ref().is_none_or(|n| n.1.text != c.text))
    }
    pub fn mark_saved(&mut self) {
        if let Some(e) = &mut self.editor {
            e.mark_saved();
        }
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, String> {
        self.leave_notes()?;
        self.leave_text();
        let e = self.editor.as_mut().ok_or("no hay cambios")?;
        catch_unwind(AssertUnwindSafe(|| e.bytes())).unwrap_or_else(|_| Err("hay algo en la presentación que no se puede guardar".into()))
    }
    /// The same with what is being typed, whose text box or notes stay open as they were.
    pub(super) fn bytes_while_typing(&mut self) -> Result<Vec<u8>, String> {
        self.sync_notes();
        let e = self.editor.as_mut().ok_or("no hay cambios")?;
        catch_unwind(AssertUnwindSafe(|| e.bytes())).unwrap_or_else(|_| Err("hay algo en la presentación que no se puede guardar".into()))
    }
    /// The same for a copy of what cannot be saved.
    pub(super) fn copy_bytes(&mut self) -> Result<Vec<u8>, String> {
        self.sync_notes();
        self.editor.as_mut().ok_or("no hay cambios")?.copy_bytes()
    }
    /// The same to save: what comes after is another step to undo, and the cursor stays where it was.
    pub(super) fn bytes_to_save(&mut self) -> Result<Vec<u8>, String> {
        self.sync_notes();
        if let Some(e) = &mut self.editor {
            e.close_group();
        }
        self.bytes_while_typing()
    }
    pub(super) fn leave_text(&mut self) {
        self.text = None;
        if let Some(e) = &mut self.editor {
            e.close_group();
        }
    }
    /// Another slide in view.
    pub(super) fn go_to(&mut self, i: usize) -> Result<(), String> {
        let i = i.min(self.num().saturating_sub(1));
        if i != self.current {
            self.leave_notes()?;
            self.leave_text();
            self.sel.clear();
            self.shown_notes = None;
            // The points of a curve are of the slide where they were put.
            if let Some(p) = &mut self.extra.curves.pen {
                p.restart();
            }
        }
        self.current = i;
        self.show_thumbnail();
        Ok(())
    }
    /// Scrolls the panel to the thumbnail of the slide in view.
    pub(super) fn show_thumbnail(&mut self) {
        let (i, s) = (self.current, self.position);
        if s.step > 0. {
            self.place_heads();
            // Of one in a folded section, the heading.
            let (i, step) = self.closed(i).map_or((i, s.step), |v| (v.start, 0.));
            let (top, y) = (self.mini_top(i), self.mini_y(i));
            if top < self.scroll_off {
                self.scroll_off = top - 10.;
            } else if y + step > self.scroll_off + s.panel[3] {
                self.scroll_off = y + step - s.panel[3] + 4.;
            }
            self.scroll_off = self.scroll_off.max(0.);
        }
    }
    /// After any change in the editor.
    /// All the slides, though they are the same.
    pub(super) fn drawn_again(&mut self) {
        self.sheet = None;
        self.read_cells.clear();
        self.finished.clear();
        self.thumbnails.clear();
        self.touched();
    }
    fn touched(&mut self) {
        self.shown_notes = None;
        if self.notes_field.is_some() {
            // The format bar says how they look.
            self.rich_notes_of(self.current);
        }
        self.clamp_scroll();
    }
    /// Format of the selection, for the bar.
    pub(super) fn appearance(&self) -> bar::Appearance {
        let mut a = bar::Appearance { font: "Calibri".into(), size: 18., ..Default::default() };
        a.can = self.editor.as_ref().map_or((false, false), |e| e.can());
        if let Some(c) = &self.notes_field {
            return self.notes_appearance(c, a);
        }
        let ids: Vec<u32> = match &self.text {
            Some(t) => vec![t.shape],
            None => self.sel.clone(),
        };
        let Some(f) = ids.first().and_then(|id| self.shape(*id)) else { return a };
        let tv = if self.text.is_some() { self.current_text_view() } else { f.text.as_ref().or(f.cells.first().map(|c| &c.text)) };
        let Some(tv) = tv else { return a };
        let (p, letter) = match &self.text {
            Some(t) => {
                let (d, _) = t.range();
                let h = tv.checkpoints.iter().filter(|h| h.para == d.p && h.begin < h.end.max(h.begin + 1)).find(|h| h.begin <= d.i.saturating_sub(1).max(h.begin) && d.i.saturating_sub(1) < h.end.max(h.begin + 1));
                let letter = h.map(|h| h.letter.clone()).or_else(|| tv.paragraphs.get(d.p).map(|p| p.letter.clone()));
                (d.p, letter)
            }
            None => (0, tv.checkpoints.first().map(|h| h.letter.clone()).or_else(|| tv.paragraphs.first().map(|p| p.letter.clone()))),
        };
        if let Some(l) = letter {
            a.position = l.rise.signum();
            (a.font, a.size, a.bold, a.italic, a.underline, a.strike, a.color) = (l.font, l.size, l.bold, l.italic, l.underline, l.strike, Some(l.color));
        }
        if let Some(t) = &self.text {
            for x in &t.pending {
                match x {
                    TextFormat::Bold(b) => a.bold = *b,
                    TextFormat::Italic(b) => a.italic = *b,
                    TextFormat::Underline(b) => a.underline = *b,
                    TextFormat::Strike(b) => a.strike = *b,
                    TextFormat::Size(x) => a.size = *x,
                    TextFormat::Font(n) => a.font = n.clone(),
                    TextFormat::Color(c) => a.color = *c,
                    TextFormat::Baseline(b) => a.position = b.signum(),
                    TextFormat::UnderlineKind(u, _) => a.underline = u.is_some(),
                    TextFormat::DoubleStrike => a.strike = true,
                    _ => {}
                }
            }
        }
        if let Some(q) = tv.paragraphs.get(p) {
            // The buttons of the direction are for those who write from right to left.
            let either = q.rtl || tv.checkpoints.iter().any(|h| h.para == p && h.shape.rtl);
            (a.align, a.list, a.rtl) = (q.align, q.bullet, either.then_some(q.rtl));
        }
        a
    }
    /// Paragraphs of the span with their level and bullet, to change them.
    fn paragraphs_of(&self, id: u32) -> (usize, usize, Vec<(usize, u8)>) {
        let tv = match &self.text {
            Some(t) if t.shape == id => self.tv_of(id, t.body),
            _ => self.shape(id).and_then(|f| f.text.as_ref()),
        };
        let Some(tv) = tv else { return (0, 0, vec![]) };
        let (a, b) = match &self.text {
            Some(t) if t.shape == id => {
                let (d, h) = t.range();
                (d.p, h.p)
            }
            _ => (0, tv.paragraphs.len().saturating_sub(1)),
        };
        let v = (a..=b).map(|p| tv.paragraphs.get(p).map_or((0, 0), |x| (x.level, x.bullet))).collect();
        (a, b, v)
    }
}

/// A layout as it is shown: those of the presentations made here have a name in each language, and
/// with several masters theirs goes before it. The file keeps its own. The names that others gave
/// theirs stay as they are, and not only those that are no text of the interface.
fn layout_name(n: &str) -> String {
    let shown = |s: &str| if presentation::template::is_layout(s) { crate::lang::tr(s).to_string() } else { s.into() };
    match n.rsplit_once(" · ") {
        Some((master, layout)) => format!("{master} · {}", shown(layout)),
        None => shown(n),
    }
}

impl App {
    pub fn new_presentation(&mut self) {
        let n = (1..).find(|n| !self.tabs.iter().any(|p| p.title == trf!("Presentación {}", n))).unwrap_or(1);
        self.begin(crate::templates::Kind::Impress, trf!("Presentación {}", n), |a, title| a.add_tab(title, View::Slides(Box::new(SlidesView::fresh(Editor::blank())))));
    }
    pub(super) fn set_slides(&mut self, i: usize, p: presentation::Presentation) {
        let Some(t) = self.tabs.get_mut(i) else { return };
        t.reloading = false;
        let (current, drawing) = match &mut t.view {
            View::Slides(v) => (v.current, v.drawing.take()),
            _ => (0, None),
        };
        let mut v = SlidesView::from_read(p);
        v.current = current.min(v.num().saturating_sub(1));
        v.set_drawing(drawing.or_else(|| stroke::is_drawing(&t.path).then(Box::default)));
        t.view = View::Slides(Box::new(v));
    }
    pub(super) fn slides(&mut self) -> Option<&mut SlidesView> {
        match &mut self.tabs.get_mut(self.current)?.view {
            View::Slides(v) => Some(v),
            _ => None,
        }
    }
    /// Prepares editing: the file is read again, and it has to be the one in view.
    pub(super) fn prepare_slides(&mut self) -> Result<(), String> {
        self.check_lock()?;
        self.load_slides()
    }
    /// The same for what only reads: also in a presentation opened read-only.
    pub(super) fn load_slides(&mut self) -> Result<(), String> {
        let p = self.tabs.get_mut(self.current).ok_or("no hay nada abierto")?;
        let View::Slides(v) = &mut p.view else { return Err("no es una presentación".into()) };
        if v.editor.is_some() {
            return Ok(());
        }
        if p.is_loading {
            return Err("Espera a que termine de leerse para editar".into());
        }
        if let Some(e) = &v.read_only {
            return Err(e.clone());
        }
        if p.warnings.iter().any(|a| a == odf::CUT) {
            return Err("El archivo no se ha podido leer entero: no se edita para no estropearlo".into());
        }
        // ODP is edited through its in-memory PPTX translation, as when it was read.
        let Some(b) = crate::formats::read_unchanged(&p.path, p.stamp) else {
            self.reload();
            return Err("El archivo ha cambiado: se vuelve a leer".into());
        };
        let r = b.and_then(|b| catch_unwind(AssertUnwindSafe(|| Editor::new(b))).unwrap_or_else(|_| Err("tiene algo que no se sabe cambiar".into())));
        match r {
            Ok(e) => {
                early_editor::edit_with(p, e);
                Ok(())
            }
            Err(e) => {
                let e = trf!("No se puede editar: {}", e);
                v.read_only = Some(e.clone());
                Err(e)
            }
        }
    }
    /// Changes the current presentation and shows the failure, if any.
    pub(super) fn with_slides<T>(&mut self, f: impl FnOnce(&mut SlidesView, &mut Fonts) -> Result<T, String>) -> Option<T> {
        let mut out = None;
        self.with_slides_boxed(Box::new(|v, fonts| {
            out = Some(f(v, fonts)?);
            Ok(())
        }));
        out
    }
    /// One copy of the code for the many changes there are.
    #[allow(clippy::type_complexity)]
    fn with_slides_boxed(&mut self, f: Box<dyn FnOnce(&mut SlidesView, &mut Fonts) -> Result<(), String> + '_>) -> Option<()> {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        let p = self.tabs.get_mut(self.current)?;
        let View::Slides(v) = &mut p.view else { return None };
        v.note_place(true);
        // Two changes may come before the window is painted, as with two keys pressed fast.
        if let (Some(e), Some(h)) = (&v.editor, &mut v.sheet) {
            if h.show != e.version(h.i) {
                h.show = LATE;
            }
        }
        let r = catch_unwind(AssertUnwindSafe(|| f(v, &mut self.fonts))).unwrap_or_else(|_| Err("no se ha podido hacer".into()));
        v.note_place(false);
        v.touched();
        match r {
            Ok(x) => {
                p.note = None;
                if let Some(s) = v.editor.as_mut().and_then(|e| e.swapped_fonts()) {
                    let told = trf!("la fuente {} del PDF no trae «{}»: esa línea se escribe con {}, que se le parece", s.from, s.lacking, s.to);
                    // The note goes with the next key: it also stays in the list.
                    if !p.warnings.contains(&told) {
                        p.warnings.push(told.clone());
                    }
                    p.note = Some(told);
                }
                Some(x)
            }
            Err(e) => {
                p.note = Some(e);
                None
            }
        }
    }
    /// Changes the text being typed in and lays out only that shape again.
    pub(super) fn in_text(&mut self, op: impl FnOnce(&mut Editor, usize, &InText) -> Result<(u32, BodyPos), String>) {
        self.with_slides(|v, f| {
            let t = v.text.clone().ok_or("no se está escribiendo")?;
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let (body, pos) = op(e, i, &t)?;
            if let Some(x) = &mut v.text {
                (x.body, x.cur, x.anchor, x.x) = (body, pos, pos, None);
                // What was pending is now in the text, and whatever follows inherits it.
                x.pending.clear();
            }
            v.relayout(t.shape, f);
            v.refit(t.shape, f);
            Ok(())
        });
    }
    /// Shapes a change affects: the one with the text, or the selected ones.
    pub(super) fn affected(&mut self) -> Vec<u32> {
        let Some(v) = self.slides() else { return vec![] };
        match &v.text {
            Some(t) => vec![t.shape],
            None => v.sel.clone(),
        }
    }
    /// Character format: on the selected text or on all the text of the selected shapes.
    fn text_format(&mut self, x: TextFormat) {
        self.text_formats(vec![x]);
    }
    /// Several formats of the same letters, as one step to undo.
    pub(super) fn text_formats(&mut self, xs: Vec<TextFormat>) {
        if xs.is_empty() {
            return;
        }
        let empty = self.slides().is_some_and(|v| v.text.as_ref().is_some_and(|t| t.cur == t.anchor) && v.chosen_cells().is_none());
        // In the middle of a word it is for the whole of it.
        let word = self.slides().filter(|_| empty).and_then(|v| {
            let (t, i) = (v.text.as_ref()?, v.current);
            let (a, b) = ::ooxml::word_ends::inside_word(&v.editor.as_mut()?.logical(i, t.body, t.cur.p), t.cur.i)?;
            Some((BodyPos { i: a, ..t.cur }, BodyPos { i: b, ..t.cur }))
        });
        if empty && word.is_none() {
            if let Some(t) = self.slides().and_then(|v| v.text.as_mut()) {
                for x in &xs {
                    t.pending.retain(|p| std::mem::discriminant(p) != std::mem::discriminant(x));
                    t.pending.push(x.clone());
                }
            }
            // In an empty paragraph, also for its end mark.
            let empty_para = self.slides().and_then(|v| {
                let t = v.text.as_ref()?;
                let e = v.editor.as_mut()?;
                Some(e.long(v.current, t.body).get(t.cur.p).copied() == Some(0))
            });
            if empty_para != Some(true) {
                return;
            }
        }
        let ids = self.affected();
        self.with_slides(|v, f| {
            let i = v.current;
            let t = v.text.clone();
            let tables: Vec<_> = ids.iter().map(|id| v.table_bodies(*id)).collect();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let mut changed = vec![];
            e.at_once(|e| {
                for (id, table) in ids.iter().zip(&tables) {
                    // In a table, all of the cells chosen.
                    if let Some(bodies) = table {
                        for b in bodies {
                            let end = e.text_end(i, *b);
                            e.format_values(i, *id, *b, BodyPos::default(), end, &xs)?;
                        }
                        changed.push((*id, 0));
                        continue;
                    }
                    let f0 = v.sheet.as_ref().and_then(|h| h.shapes.iter().find(|f| f.id == *id));
                    // In a table cell, the cell's own body.
                    let body = match (&t, f0.and_then(|f| f.text.as_ref())) {
                        (Some(t), _) if t.shape == *id => t.body,
                        (_, Some(tv)) => tv.body,
                        _ => continue,
                    };
                    let (a, b) = match &t {
                        Some(t) => word.unwrap_or(t.range()),
                        None => (BodyPos::default(), e.text_end(i, body)),
                    };
                    // Hollow or faded letters say their colour: each shape keeps its own.
                    let own = f0.filter(|_| ids.len() > 1 && !xs.iter().any(|x| matches!(x, TextFormat::Color(_)))).and_then(|f| f.text.as_ref()).and_then(arrange::first_letter).map(|l| l.color);
                    let xs = xs.iter().map(|x| match (x, own) {
                        (TextFormat::Opacity(v, _), Some(c)) => TextFormat::Opacity(*v, c),
                        (TextFormat::Outline(on, _), Some(c)) => TextFormat::Outline(*on, c),
                        _ => x.clone(),
                    });
                    let c = e.format_values(i, *id, body, a, b, &xs.collect::<Vec<_>>())?;
                    changed.push((*id, c));
                }
                Ok(())
            })?;
            for (id, c) in &changed {
                if let Some(t) = v.text.as_mut().filter(|t| t.shape == *id && *c != 0) {
                    t.body = *c;
                }
            }
            v.relayout_all(&changed.iter().map(|x| x.0).collect::<Vec<_>>(), f);
            Ok(())
        });
    }
    pub(super) fn paragraph_format(&mut self, x: impl Fn(&[(usize, u8)]) -> ParaFormat) {
        self.paragraph_formats(|act, _| vec![x(act)]);
    }
    /// Several changes of the same paragraphs, as one step to undo. `x` is told the level and the list of those of
    /// each shape, and the colour of their letters when there are several shapes.
    fn paragraph_formats(&mut self, x: impl Fn(&[(usize, u8)], Option<u32>) -> Vec<ParaFormat>) {
        if self.sheet_view().is_some() {
            self.shape_paragraphs(|now| x(now, None));
            return;
        }
        let ids = self.affected();
        self.with_slides(|v, f| {
            let i = v.current;
            let mut data: Vec<(u32, u32, usize, usize, Vec<(usize, u8)>)> = ids
                .iter()
                .filter(|id| v.table_bodies(**id).is_none())
                .filter_map(|id| {
                    let body = match &v.text {
                        Some(t) if t.shape == *id => t.body,
                        _ => v.shape(*id)?.text.as_ref()?.body,
                    };
                    let (a, b, act) = v.paragraphs_of(*id);
                    Some((*id, body, a, b, act))
                })
                .collect();
            for id in &ids {
                let cells = v.table_bodies(*id).into_iter().flatten();
                data.extend(cells.filter_map(|b| v.tv_of(*id, b).map(|t| (*id, b, 0, t.paragraphs.len().saturating_sub(1), t.paragraphs.iter().map(|p| (p.level, p.bullet)).collect()))));
            }
            let room: Vec<_> = data
                .iter()
                .map(|(id, body, a, b, _)| v.tv_of(*id, *body).map_or((vec![], None), |t| (paragraph::room_for_numbers(t, *a, *b), t.paragraphs.get(*a).map(|p| p.letter.color))))
                .collect();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let mut changed = vec![];
            e.at_once(|e| {
                for ((id, body, a, b, act), (room, letters)) in data.iter().zip(&room) {
                    let mut c = *body;
                    let all = x(act, *letters);
                    let widen = all.iter().any(|f| matches!(f, ParaFormat::Number(..) | ParaFormat::Bullet(2))) && !all.iter().any(|f| matches!(f, ParaFormat::Indent { .. }));
                    for f in all {
                        c = e.paragraphs(i, *id, c, *a, *b, f, act)?;
                    }
                    for (p, f) in room.iter().filter(|_| widen) {
                        c = e.paragraphs(i, *id, c, *p, *p, f.clone(), &act[(p - a).min(act.len())..])?;
                    }
                    changed.push((*id, *body, c));
                }
                Ok(())
            })?;
            for (id, body, c) in &changed {
                if let Some(t) = v.text.as_mut().filter(|t| t.shape == *id && t.body == *body) {
                    t.body = *c;
                }
            }
            let mut ids: Vec<u32> = changed.iter().map(|x| x.0).collect();
            ids.dedup();
            v.relayout_all(&ids, f);
            Ok(())
        });
    }
    /// Opens a menu of its own below its button.
    fn menu_op(&mut self, o: Op, v: Vec<bar::Choice>) {
        let c = self.areas.iter().find(|z| z.1 == Action::Impress(o)).map(|z| z.0);
        let (x, y) = c.map_or(self.mouse, |c| (c[0], c[1] + c[3] + 1.));
        self.menu_pos = (x, y);
        self.open_menu(x, y, v);
    }
    fn new_slide_options(&mut self) -> Vec<bar::Choice> {
        self.draw_layouts();
        let names = self.slides().and_then(|v| v.editor.as_ref()).map(|e| e.layouts()).unwrap_or_default();
        let mut v: Vec<bar::Choice> = names.into_iter().take(40).enumerate().map(|(k, n)| op(crate::lang::own(&layout_name(&n)), "", Action::Impress(Op::New(k as u8)))).collect();
        v.extend(deck::slide_menu());
        v
    }
    pub(super) fn impress_op(&mut self, o: Op) -> Option<WindowCommand> {
        if o == Op::NewPresentation {
            self.new_presentation();
            return None;
        }
        if o == Op::Drawing(OpD::New) {
            self.new_drawing();
            return None;
        }
        if let Op::SlideShow(_) = o {
            return self.show_op(o);
        }
        if let (Op::Extra(OpX::Obj(x)), Some(View::Sheet(_))) = (o, self.view()) {
            return self.sheet_paragraph_op(x);
        }
        self.slides()?;
        if self.outside_master(o) {
            return None;
        }
        if let Op::Master(p) = o {
            return self.master_op(p);
        }
        if let Op::Extra(x) = o {
            return self.op_extra(x);
        }
        if o == Op::ExportPng {
            self.open_image_dialog(false);
            return None;
        }
        if self.extra_op(o) {
            return None;
        }
        match o {
            Op::NewPresentation => {}
            Op::NewSlideMenu => {
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return None;
                }
                let v = self.new_slide_options();
                self.menu_op(o, v);
            }
            Op::InsertMenu => {
                let mut v = vec![op("Cuadro de texto", "", place_shape::draw(place_shape::TEXT_BOX)), op("Imagen…", "", Action::Image), op("Galería…", "", deck::deck(deck::DeckCmd::Gallery)), op("Audio o vídeo…", "", Action::Impress(Op::Extra(OpX::InsertMedia))), op("Tabla…", "", Action::TableMenu), super::dialog::new_chart(), op("Campo…", "", deck::deck(deck::DeckCmd::FieldMenu)), op("Encabezado y pie de página…", "", Action::Impress(Op::Master(OpP::Footer))), rule()];
                v.splice(6..6, comments::menu());
                v.insert(2, op("Código QR…", "", Action::Shared(super::shared::Cmd::Qr)));
                v.insert(1, op("Fontwork…", "", Action::Shared(super::shared::Cmd::Fontwork)));
                v.insert(2, op("Diagrama…", "", Action::Shared(super::shared::Cmd::Diagram)));
                v.extend(curve_edit::PENS.iter().enumerate().map(|(k, n)| op(*n, "", curve_edit::curve(curve_edit::CurveCmd::Pen(k as u8)))));
                v.extend(SHAPES.iter().enumerate().map(|(k, f)| op(f.0, "", place_shape::draw(k as u8))));
                v.push(op("Más formas…", "", deck::deck(deck::DeckCmd::Shapes)));
                self.menu_op(o, v);
            }
            Op::ArrangeMenu => {
                let n = self.affected().len();
                let (groups, within) = self.slides().map_or((false, false), |v| (v.sel.iter().any(|id| v.shape(*id).is_some_and(|f| f.group)), v.editor.as_ref().is_some_and(|e| e.inside_of().is_some())));
                let v = vec![
                    op("Traer al frente", "", Action::Impress(Op::ToFront(true))),
                    op("Adelante un puesto", "Ctrl+Mayús+RePág", obj(OpO::Step(true))),
                    op("Atrás un puesto", "Ctrl+Mayús+AvPág", obj(OpO::Step(false))),
                    op("Enviar al fondo", "", Action::Impress(Op::ToFront(false))),
                    op("Delante de un objeto…", "", obj(OpO::Beside(true))),
                    op("Detrás de un objeto…", "", obj(OpO::Beside(false))),
                    op("Invertir el orden", "", Action::Impress(Op::Drawing(OpD::Tool(stroke::draw_cmds::DrawCmd::Reverse)))),
                    op("Panel de propiedades", "Ctrl+F5", object_pane::object(object_pane::ObjectCmd::Properties)),
                    op("Panel de objetos", "Alt+F10", object_pane::object(object_pane::ObjectCmd::Pane)),
                    rule(),
                    op("Posición, tamaño y efectos…", "F4", obj(OpO::Format(objects::PLACE))),
                    op("Recortar imagen", "", obj(OpO::Crop)),
                    op("Copiar formato", "", Action::Letters(letters::Op::Brush)),
                    op("Estilo de objeto…", "", object_pane::object(object_pane::ObjectCmd::Style)),
                    op("Guardar como estilo…", "", object_pane::object(object_pane::ObjectCmd::NewStyle)),
                    op("Duplicar…", "Mayús+F3", obj(OpO::DuplicateDialog)),
                    op("Acción al hacer clic…", "", obj(OpO::ClickAction)),
                    rule(),
                    op("Agrupar", "", Action::Impress(Op::Group)),
                    op("Desagrupar", "", Action::Impress(Op::Ungroup)),
                    op("Entrar en el grupo", "F3", obj(OpO::EnterGroup)),
                    op("Salir del grupo", "Ctrl+F3", obj(OpO::LeaveGroup)),
                    rule(),
                    op("Girar 90° a la derecha", "", Action::Impress(Op::Rotate(90))),
                    op("Girar 90° a la izquierda", "", Action::Impress(Op::Rotate(-90))),
                    op("Voltear horizontalmente", "", Action::Impress(Op::Drawing(OpD::Flip(true)))),
                    op("Voltear verticalmente", "", Action::Impress(Op::Drawing(OpD::Flip(false)))),
                    op("Inclinar…", "", curve_edit::curve(curve_edit::CurveCmd::Slant)),
                    op("Alinear y distribuir…", "", Action::Impress(Op::Drawing(OpD::AlignMenu))),
                    op("Curvas y puntos…", "", curve_edit::curve(curve_edit::CurveCmd::Menu)),
                    op("Cambiar la forma…", "", object_pane::object(object_pane::ObjectCmd::ChangeShape)),
                    op("Unir los textos en un cuadro", "", object_pane::object(object_pane::ObjectCmd::JoinTexts)),
                    op("Convertir en imagen", "", object_pane::object(object_pane::ObjectCmd::ToPicture)),
                    op("Convertir en diagrama…", "", Action::Shared(super::shared::Cmd::ToDiagram)),
                    super::shared::usual::entry(),
                    rule(),
                    op("Eliminar", "Supr", Action::Impress(Op::DeleteShapes)),
                ];
                // Each one with what it needs chosen.
                let can = |a: Option<Action>| match a {
                    Some(Action::Impress(Op::Group)) => n > 1,
                    Some(Action::Impress(Op::Ungroup)) => groups,
                    Some(Action::Shared(super::shared::Cmd::ToDiagram | super::shared::Cmd::UsualShape)) => n == 1 && !groups,
                    Some(a) if a == obj(OpO::EnterGroup) => groups,
                    Some(a) if a == obj(OpO::LeaveGroup) => within,
                    Some(a) if a == curve_edit::curve(curve_edit::CurveCmd::Menu) => true,
                    _ => n > 0,
                };
                let v = v.into_iter().map(|c| { let on = can(c.order); c.only_if(on) }).collect();
                self.menu_op(o, v);
            }
            Op::OutlineMenu => {
                let a = Action::Impress(o);
                let at = self.areas.iter().find(|z| z.1 == a).map_or([self.menu_pos.0, self.menu_pos.1, 120., 0.], |z| z.0);
                self.open_picker(picker::Kind::Color(true), picker::Target::Outline, at, "");
            }
            Op::TransitionMenu => {
                let current = self.slides().map(|v| {
                    let i = v.current;
                    v.transition(i).kind.index()
                });
                let mut v: Vec<bar::Choice> = KINDS.iter().enumerate().map(|(k, (_, n))| op(format!("{}{}", if current == Some(k) { "✓ " } else { "     " }, crate::lang::tr(n)), "", Action::Impress(Op::Transition(k as u8)))).collect();
                v.extend([rule(), op("Opciones de la transición…", "", Action::Impress(Op::Extra(OpX::TransitionOptions))), op("Aplicar a todas", "", Action::Impress(Op::TransitionAll))]);
                v.extend(self.advance_options());
                self.menu_op(o, v);
            }
            Op::New(k) => {
                self.with_slides(|v, _| {
                    v.leave_notes()?;
                    v.leave_text();
                    let i = v.editor.as_mut().ok_or("no se puede editar")?.new_slide(Some(v.current), k as usize)?;
                    v.go_to(i)
                });
            }
            Op::Duplicate => {
                self.with_slides(|v, _| {
                    v.leave_notes()?;
                    v.extra.curves.pen = None;
                    let p = v.picked();
                    let c = v.editor.as_mut().ok_or("no se puede editar")?.duplicate_slides(&p)?;
                    v.extra.picked = if c.len() > 1 { c.clone() } else { vec![] };
                    v.go_to(c.first().copied().unwrap_or(v.current))
                });
            }
            Op::DeleteSlide => {
                self.with_slides(|v, _| {
                    v.leave_notes()?;
                    v.leave_text();
                    let p = v.picked();
                    v.editor.as_mut().ok_or("no se puede editar")?.delete_slides(&p)?;
                    v.sel.clear();
                    v.extra.picked.clear();
                    let i = p[0].min(v.num().saturating_sub(1));
                    v.current = usize::MAX;
                    v.go_to(i)
                });
            }
            Op::Hide => {
                self.with_slides(|v, _| {
                    let p = v.picked();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let all = p.iter().all(|i| e.hidden(*i));
                    e.hide_slides(&p, !all)
                });
            }
            Op::TextBox | Op::Shape(_) => {
                self.with_slides(|v, _| {
                    let (w, h) = v.sizes();
                    let i = v.current;
                    v.leave_text();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let id = match o {
                        Op::TextBox => e.insert_text_box(i, [w * 0.3, h * 0.42, w * 0.4, h * 0.1])?,
                        Op::Shape(k) => e.insert_shape(i, k as usize, [w * 0.375, h * 0.35, w * 0.25, h * 0.3])?,
                        _ => return Ok(()),
                    };
                    v.sel = vec![id];
                    // In a text box, typing starts right away.
                    if o == Op::TextBox {
                        v.text = Some(InText { shape: id, body: 0, cur: BodyPos::default(), anchor: BodyPos::default(), pending: vec![], x: None });
                    }
                    Ok(())
                });
                // The body of the new box is known when it is drawn.
                let fonts = &mut self.fonts;
                if let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    v.ensure(fonts);
                    if let Some(t) = v.text.clone() {
                        let c = v.shape(t.shape).and_then(|f| f.text.as_ref()).map_or(0, |x| x.body);
                        if let Some(x) = &mut v.text {
                            x.body = c;
                        }
                    }
                }
            }
            Op::ToFront(front) => {
                let ids = self.affected();
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.z_order(v.current, &ids, front));
            }
            Op::DeleteShapes => {
                let ids = self.affected();
                self.with_slides(|v, _| {
                    v.leave_text();
                    v.editor.as_mut().ok_or("no se puede editar")?.delete_shapes(v.current, &ids)?;
                    v.sel.clear();
                    Ok(())
                });
            }
            Op::Outline(c) => {
                let ids = self.affected();
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_color(v.current, &ids, true, c));
            }
            Op::Transition(k) => {
                self.with_slides(|v, _| {
                    let kind = kind_of(k);
                    let t = Transition { kind, dir: kind.directions().first().map_or(Direction::Left, |d| d.0), ms: transition_options::length(kind) };
                    let slides = v.picked();
                    v.editor.as_mut().ok_or("no se puede editar")?.group(|e| slides.iter().try_for_each(|i| e.set_transition(*i, t)))
                });
            }
            Op::TransitionAll => {
                self.with_slides(|v, _| {
                    v.editor.as_mut().ok_or("no se puede editar")?.transition_to_all(v.current)
                });
            }
            Op::Notes => self.start_notes(),
            Op::Drawing(d) => return self.drawing_op(d),
            _ => {}
        }
        None
    }
    /// Common commands (format, copy, undo…) in a presentation.
    pub(super) fn slides_cmd(&mut self, a: Action) -> Option<WindowCommand> {
        if let Some(r) = self.outline_cmd(a) {
            return r;
        }
        let notes = self.slides().is_some_and(|v| v.notes_field.is_some());
        if notes {
            if self.format_notes(a) {
                return None;
            }
            let v = self.slides()?;
            let c = v.notes_field.as_mut()?;
            match a {
                Action::Copy | Action::Cut => {
                    let s = c.selected().to_string();
                    if a == Action::Cut {
                        c.insert("");
                        v.sync_notes();
                    }
                    return (!s.is_empty()).then_some(WindowCommand::Copy(s));
                }
                Action::All => {
                    c.all();
                    return None;
                }
                Action::Undo | Action::Redo => {}
                _ => return None,
            }
        }
        match a {
            Action::Undo | Action::Redo => {
                self.undo_slides(a == Action::Redo);
            }
            Action::Copy | Action::Cut => return self.copy_slides(a == Action::Cut),
            Action::All if self.slides().is_some_and(|v| v.on_slides()) => {
                let v = self.slides()?;
                v.extra.picked = (0..v.num()).collect();
            }
            Action::All => {
                // Just opened, there is no editor yet.
                if let Err(e) = self.load_slides() {
                    self.notify(e);
                    return None;
                }
                let f = &mut self.fonts;
                let v = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    Some(View::Slides(v)) => v,
                    _ => return None,
                };
                v.ensure(f);
                match &mut v.text {
                    Some(t) => {
                        let end = v.editor.as_mut().map(|e| e.text_end(v.current, t.body)).unwrap_or_default();
                        (t.anchor, t.cur) = (BodyPos::default(), end);
                    }
                    None => v.sel = v.shapes().iter().map(|f| f.id).collect(),
                }
            }
            Action::Image => {
                if let Err(e) = self.prepare_slides() {
                    self.notify(e);
                    return None;
                }
                self.slides()?.extra.change_picture = None;
                // What was asked for before and given up.
                if let Some(v) = self.slides() {
                    (v.extra.fill_ask, v.extra.fill_picture, v.extra.background_image, v.extra.change_picture) = (None, vec![], false, None);
                }
                return Some(WindowCommand::Image(self.tabs[self.current].id));
            }
            Action::Table(f, c) => {
                self.table_on_slide(f as usize, c as usize);
            }
            Action::Color(true, c) if self.fill_cells(c) => {}
            Action::Color(true, c) => {
                let ids = self.affected();
                self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_color(v.current, &ids, false, c));
            }
            Action::Backspace => return self.impress_op(Op::DeleteShapes),
            Action::HAlign(_) | Action::Indent(_) | Action::ListText(_) | Action::LineRule(_) => self.paragraph_formats(|now, _| paragraph::paragraph_asked(a, now).into_iter().collect()),
            Action::Size(d) if self.grow_slide_letters(d) => {}
            _ => {
                let x = self.slides().map(|v| v.appearance())?;
                let f = match a {
                    Action::Bold => TextFormat::Bold(!x.bold),
                    Action::Italic => TextFormat::Italic(!x.italic),
                    Action::Underline => TextFormat::Underline(!x.underline),
                    Action::Strike => TextFormat::Strike(!x.strike),
                    Action::ClearFormat => TextFormat::Clear,
                    Action::Size(d) => TextFormat::Size(super::sheet::other_size(x.size, d)),
                    Action::SetSize(i) => TextFormat::Size(i as f32 / 10.),
                    Action::Font(f) => TextFormat::Font(f.into()),
                    Action::Color(false, c) => TextFormat::Color(c),
                    _ => return None,
                };
                self.text_format(f);
            }
        }
        None
    }
    fn copy_slides(&mut self, cut: bool) -> Option<WindowCommand> {
        let marked = self.copies_marks();
        let r = self.copy_what_is_chosen(cut);
        if marked && r.is_some() {
            self.copied_marks();
        }
        r
    }
    fn copy_what_is_chosen(&mut self, cut: bool) -> Option<WindowCommand> {
        let f = &mut self.fonts;
        let v = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Slides(v)) => v,
            _ => return None,
        };
        v.ensure(f);
        if v.chosen_cells().is_some() {
            return self.copy_cells(cut);
        }
        if let Some(t) = v.text.clone() {
            let (a, b) = t.range();
            if a == b {
                return None;
            }
            let clip = v.editor.as_mut()?.copy_text(v.current, t.body, a, b).ok()?;
            let s = clip.text.clone();
            self.copied_text = Some(Box::new(clip));
            self.offer_prose(t.body, a, b);
            if cut {
                self.in_text(|e, i, t| e.delete_text(i, t.shape, t.body, a, b));
            }
            return Some(WindowCommand::Copy(s));
        }
        let bboxes: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.shape(*id).map(|f| (*id, f.bbox))).collect();
        if bboxes.is_empty() {
            let o = self.copy_slide_picture();
            // Cut from the list of slides, they go.
            if cut && o.is_some() && self.slides().is_some_and(|v| v.panel_focus || v.extra.mode == more::Mode::Sorter) {
                self.impress_op(Op::DeleteSlide);
            }
            return o;
        }
        let (i, chosen) = (v.current, v.sel.len());
        let r = v.editor.as_mut()?.copy(i, &bboxes);
        match r {
            Ok(r) => {
                // What goes to the system clipboard also serves to recognise it when pasting.
                let s = if !r.text.is_empty() { r.text.clone() } else if bboxes.len() == 1 { crate::lang::tr("[1 forma]").to_string() } else { trf!("[{} formas]", bboxes.len()) };
                let ids: Vec<u32> = bboxes.iter().map(|b| b.0).collect();
                self.outgoing = self.shapes_out(&r, &ids);
                // A table is one in the other programs too.
                let table = if let [id] = ids[..] { self.slides().and_then(|v| v.cells_out(id, None)) } else { None };
                let s = match table {
                    Some((text, html)) => {
                        let html = Arc::new(crate::clip::Ready(crate::clip::HTML, Arc::new(html.into_bytes()))) as Arc<dyn crate::clip::Render>;
                        self.outgoing = Some(match self.outgoing.take() {
                            Some(o) => Arc::new(crate::clip::Both(html, o)),
                            None => html,
                        });
                        if text.trim().is_empty() { s } else { text }
                    }
                    None => s,
                };
                // What cannot be taken is not cut.
                if cut && r.len() < chosen {
                    self.outgoing = None;
                    self.notify("Algunos objetos no se pueden copiar");
                    return None;
                }
                // The others would only have a picture of them.
                let only_here = !self.outgoing.as_ref().is_some_and(|o| o.formats().contains(&crate::clip::SHAPES));
                let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return None };
                v.clip = Some(r);
                if cut {
                    self.impress_op(Op::DeleteShapes);
                }
                if let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    if let Some(r) = &mut v.clip {
                        r.text = s.clone();
                    }
                }
                if only_here {
                    self.notify("Ocupa demasiado: solo se puede pegar entero en este documento");
                }
                Some(WindowCommand::Copy(s))
            }
            Err(e) => {
                self.notify(e);
                None
            }
        }
    }
    /// Whether that is what was copied from the text of a slide.
    pub(super) fn own_slide_text(&self, s: &str) -> bool {
        let clean = |s: &str| s.replace("\r\n", "\n").trim_end().to_string();
        self.copied_text.as_ref().is_some_and(|c| clean(&c.text) == clean(s))
    }
    pub(super) fn paste_slides(&mut self, s: &str, plain: bool) {
        if self.in_outline() {
            return self.outline_paste(s);
        }
        let s = s.replace("\r\n", "\n");
        let Some(v) = self.slides() else { return };
        if let Some(c) = &mut v.notes_field {
            c.insert(&s);
            v.sync_notes();
            return;
        }
        // What goes to the system clipboard also serves to recognise it when pasting.
        let own = self.copied_text.clone().filter(|_| !plain && self.own_slide_text(&s));
        if own.is_none() && self.paste_over_cells(&s) {
            return;
        }
        let keep = self.keeps_look();
        if own.is_some() {
            self.pasting.took = Some(super::paste_look::Took::Themed);
        }
        let Some(v) = self.slides() else { return };
        // Shapes that say nothing go in the slide also from inside a text.
        let shapes = v.clip.as_ref().is_some_and(|r| r.text.trim_end() == s.trim_end() && clip::only_shapes(&s));
        if v.text.is_some() && !shapes {
            if let Some(c) = own {
                self.in_text(|e, i, t| {
                    let (a, b) = t.range();
                    e.paste_text(i, t.shape, t.body, a, b, &c, keep)
                });
                return;
            }
            let s2 = s.clone();
            self.in_text(|e, i, t| {
                let (a, b) = t.range();
                e.write(i, t.shape, t.body, a, b, &s2, &t.pending)
            });
            return;
        }
        let custom = v.clip.clone().filter(|r| r.text.trim_end() == s.trim_end());
        match custom {
            Some(r) => {
                self.with_slides(|v, f| v.paste_in_place(f, |e, i| e.paste(i, &r)));
            }
            None if !s.trim().is_empty() => {
                self.impress_op(Op::TextBox);
                let s2 = s.clone();
                self.in_text(|e, i, t| match &own {
                    Some(c) => e.paste_text(i, t.shape, t.body, t.cur, t.cur, c, keep),
                    None => e.write(i, t.shape, t.body, t.cur, t.cur, &s2, &[]),
                });
            }
            None => {}
        }
    }
    pub(super) fn slides_image(&mut self, id: u64, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        if self.change_picture_from(&path) || self.picture_fill_from(&path) || self.background_image_from(&path) {
            return;
        }
        self.insert_picture_file(&path, None);
    }
    /// The picture of a file, or the shapes of an SVG: loose, or as one with a name.
    fn insert_picture_file(&mut self, path: &Path, whole: Option<String>) {
        if stroke::draw_svg::is_svg(path) {
            return self.put_svg(stroke::draw_svg::read(path), None, whole);
        }
        match super::pictures::plain_image(path) {
            Ok((b, w, h, ext)) => {
                self.with_slides(|v, f| v.insert_object(f, placing::Fit::pixels(w, h), |e, i, _| e.insert_image(i, b, ext, w, h)));
            }
            Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
        }
    }
    /// Right-click menu over the presentation.
    pub(super) fn slides_menu(&mut self, x: f32, y: f32) {
        if self.mode_menu(x, y).is_some() {
            return;
        }
        if self.curve_menu(x, y) {
            return;
        }
        if self.comment_menu(x, y) {
            return;
        }
        if self.is_current_drawing() {
            return self.drawing_menu(x, y);
        }
        if inside(self.slides().map_or([0.; 4], |v| v.position.canvas), x, y) {
            if let Err(e) = self.prepare_slides() {
                self.notify(e);
            }
        }
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(f);
        let s = v.position;
        let master = v.in_master();
        let mut o = vec![];
        if inside(s.panel, x, y) {
            if let Some(of) = Self::section_options(v, x, y) {
                o = of;
            } else if let Some(i) = v.thumb_at(x, y) {
                let _ = v.go_to(i);
                v.panel_focus = true;
                let hidden = v.hidden(i);
                let [up, down] = App::move_entries();
                o.extend([op("Diapositiva nueva", "Ctrl+M", Action::Impress(Op::NewSlideMenu)), op("Duplicar", "Ctrl+D", Action::Impress(Op::Duplicate)), op("Eliminar", "Supr", Action::Impress(Op::DeleteSlide)), op("Cortar", "Ctrl+X", Action::Cut), op("Copiar", "Ctrl+C", Action::Copy), op("Pegar", "Ctrl+V", Action::Paste), op("Pegar con el diseño de aquí", "Ctrl+Mayús+V", Action::PasteValues), op("Diseño…", "", Action::Impress(Op::LayoutMenu)), op("Restablecer la diapositiva", "", deck::deck(deck::DeckCmd::Reset)), op(if hidden { "Mostrar" } else { "Ocultar" }, "", Action::Impress(Op::Hide)), up, down, op("Mover al principio", "", deck::deck(deck::DeckCmd::MoveTo(true))), op("Mover al final", "", deck::deck(deck::DeckCmd::MoveTo(false))), op("Ir a la diapositiva…", "", deck::deck(deck::DeckCmd::GoTo)), op("Añadir una sección…", "", sections::section(sections::SectionCmd::Add)), rule(), op("Propiedades de la diapositiva…", "", deck::deck(deck::DeckCmd::Properties)), op("Transición…", "", Action::Impress(Op::TransitionMenu)), op("Presentar desde aquí", "Mayús+F5", Action::PresentHere)]);
            } else {
                v.panel_focus = true;
                o = App::empty_panel_menu(false);
            }
        } else {
            v.panel_focus = false;
            let (sx, sy) = v.to_slide(x, y);
            match v.shape_at(sx, sy) {
                Some(id) => {
                    if !v.sel.contains(&id) && v.text.as_ref().is_none_or(|t| t.shape != id) {
                        v.leave_text();
                        v.sel = vec![id];
                    }
                    let group = v.shape(id).is_some_and(|f| f.group);
                    let cell = v.menu_on_cell(id, sx, sy);
                    let multiline = v.sel.len() > 1;
                    let writing = v.text.is_some();
                    o.extend([op("Cortar", "Ctrl+X", Action::Cut), op("Copiar", "Ctrl+C", Action::Copy), op("Pegar", "Ctrl+V", Action::Paste), rule()]);
                    if cell {
                        o.extend(self.table_options());
                        o.extend(self.cell_menu());
                        o.push(rule());
                    }
                    o.extend(App::shape_entries(writing));
                    if writing {
                        o.push(op("Sinónimos…", "Ctrl+F7", Action::WriterLayout(super::writer_layout::Am::Thesaurus)));
                    }
                    o.extend(self.shape_options(id));
                    if multiline {
                        o.push(op("Agrupar", "", Action::Impress(Op::Group)));
                    } else if group {
                        o.push(op("Desagrupar", "", Action::Impress(Op::Ungroup)));
                    }
                    o.extend([op("Animación…", "", Action::Impress(Op::AnimationMenu)), op("Eliminar", "Supr", Action::Impress(Op::DeleteShapes))]);
                }
                None => {
                    v.leave_text();
                    v.sel.clear();
                    o.extend(group_edit::menu(v));
                    let [background, grid] = App::background_entries();
                    o.extend([op("Pegar", "Ctrl+V", Action::Paste), op("Seleccionar todo", "Ctrl+A", Action::All), rule(), op("Diapositiva nueva", "Ctrl+M", Action::Impress(Op::NewSlideMenu)), op("Diseño…", "", Action::Impress(Op::LayoutMenu)), background, op("Propiedades de la diapositiva…", "", deck::deck(deck::DeckCmd::Properties)), grid, op("Transición…", "", Action::Impress(Op::TransitionMenu)), op("Exportar diapositiva como imagen…", "", Action::Impress(Op::ExportPng)), rule(), op("Presentar desde el principio", "F5", Action::Present), op("Presentar desde aquí", "Mayús+F5", Action::PresentHere)]);
                }
            }
        }
        if !o.is_empty() {
            if self.chosen_chart() {
                let links = self.chart_link_choices();
                o.splice(0..0, [super::dialog::edit_chart(), super::save_picture::chart_entry()].into_iter().chain(links));
            }
            o.splice(0..0, self.diagram_choice());
            o.splice(0..0, self.object_choices());
            o.extend(self.slide_link_menu());
            if master {
                o = App::for_master(o);
            }
            self.menu_pos = (x, y);
            self.open_menu(x, y, o);
        }
    }
    /// Starts typing the notes of the slide in view.
    fn start_notes(&mut self) {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        let (x, y) = self.mouse;
        let f = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.leave_text();
        v.sel.clear();
        let i = v.current;
        let s = v.notes_of(i);
        let n = v.position.notes;
        let k = paint::notes_byte_at(v, n, x, y, f);
        let mut c = TextField::new(&s);
        c.set(k, false);
        // What is typed from here is told from what was typed in other notes.
        v.extra.notes_seen = (c.clone(), None);
        v.notes_field = Some(c);
    }
}

fn kind_of(k: u8) -> Kind {
    KINDS[k as usize % KINDS.len()].0
}

#[cfg(test)]
#[path = "impress_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "impress/pdf_text_tests.rs"]
mod pdf_text_tests;
#[cfg(test)]
#[path = "drawing_tests.rs"]
mod drawing_tests;
#[cfg(test)]
#[path = "draw_tests.rs"]
mod draw_tests;
#[cfg(test)]
#[path = "master_tests.rs"]
mod master_tests;
#[cfg(test)]
#[path = "impress/first_gesture_tests.rs"]
mod first_gesture_tests;
#[cfg(test)]
#[path = "impress/find_tests.rs"]
mod find_tests;
#[cfg(test)]
#[path = "impress/dialog_values_tests.rs"]
mod dialog_values_tests;
