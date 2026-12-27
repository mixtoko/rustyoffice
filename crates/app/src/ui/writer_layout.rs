//! Layout and structure in RustyWriter: the styles panel (F11), the navigator (F5),
//! floating objects and shapes, and the small dialogs they need.
use super::measures::{show as cm, CM};
use super::*;
use crate::word_view::ObjectView;
use document::edit::{Editor, Selection};

mod ruler;
pub(super) mod dialog;
pub(super) mod styles;
mod navigator;
mod objects;
pub(crate) use objects::angle_to;
mod page;
mod cover_ui;
mod crop_ui;
pub(super) mod paragraph_extra;
mod tables;
mod typography_ui;
mod index_ui;
mod references;
pub(super) mod contents_ui;
mod hyphen_ui;
mod table_tools;
mod float_table;
pub(super) mod table_look;
mod autotext;
mod drag_text;
mod table_size;
mod cell_ui;
mod named_ui;
mod screen_ui;
mod section_file;
mod section_key;
mod sections_ui;
mod frame_ui;
pub(super) mod outline_wrap;
mod groups_ui;
mod linked_ui;
pub(super) mod restyle;
#[cfg(test)]
mod linked_tests;
pub(super) mod changes_ui;
pub(super) mod check_ui;
pub(super) mod redact_ui;
mod protect_ui;
pub(super) mod load_styles;
#[cfg(test)]
mod changes_tests;
#[cfg(test)]
mod handling_tests;
#[cfg(test)]
mod charts_handling_tests;
#[cfg(test)]
mod turned_tests;
#[cfg(test)]
mod inside_tests;
#[cfg(test)]
mod multi_tests;
#[cfg(test)]
mod float_table_tests;
#[cfg(test)]
mod redact_tests;
pub(super) mod tools;
pub(super) mod more_tools;
#[cfg(test)]
mod protect_tests;
#[cfg(test)]
mod everyday_tests;
pub(super) mod direction;
pub(super) use typography_ui::MORE_FIELDS;
pub(super) use table_look::{kind_name, looks};
#[cfg(test)]
mod tests;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod gallery_tests;
#[cfg(test)]
mod ruler_tests;
#[cfg(test)]
mod tests_typography;
#[cfg(test)]
mod tools_tests;
#[cfg(test)]
mod untouched_tests;
#[cfg(test)]
mod references_tests;
#[cfg(test)]
mod style_names_tests;

/// Width of the side panels.
pub(super) const PANEL_WIDTH: f32 = 260.;
const ROW_H: f32 = 24.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Am {
    Nothing,
    ViewMenu,
    /// Shows or hides the rulers.
    Rulers,
    /// A press on the ruler: the vertical one is `true`.
    Ruler(bool),
    /// The kind of tab stop that a click puts.
    RulerTab,
    /// Shows or hides spaces, tabs and ends of paragraph.
    Marks,
    CellEdges,
    /// Hides or shows the blank between the pages.
    Blank,
    Navigator,
    Styles,
    // Styles panel.
    Apply(u16),
    Modify(u16),
    /// The same for a style of the list of the bar, by its place there; with `true`, it takes the
    /// look of the selection.
    ShownStyle(u16, bool),
    Backspace(u16),
    NewStyle,
    Others,
    // Navigator.
    GoTo(u32),
    Collapse(u8),
    Chapter(bool),
    /// Its level: one up with `true`.
    ChapterLevel(bool),
    // Objects.
    WrapMenu,
    Wrap(u8),
    Rotate(bool),
    Size,
    /// Cropping a picture with the mouse.
    Crop,
    /// The same, saying how much.
    CropNumbers,
    Border,
    Fill,
    /// Shadow, glow and the rest of a shape.
    Effects,
    AltText,
    ObjectLink,
    ShapeText,
    DeleteObject,
    Duplicate,
    /// The text of the box goes on in another one, or no longer.
    LinkBox,
    UnlinkBox,
    ShapesMenu,
    /// A shape is drawn on the page.
    Draw(u8),
    // Tables.
    TableBefore(bool),
    Merge,
    Divide,
    CellsMenu,
    Cells(u8, u8),
    /// Any colour for the background of the cells: to choose it, and the one chosen.
    ShadeMenu,
    Shade(Option<u32>),
    Sort,
    TableToText,
    TextToTable,
    // Page.
    Columns(u8),
    PageColorMenu,
    PageColor(Option<u32>),
    More(more_tools::More),
    ColumnLine,
    EvenOdd,
    PageXOfY,
    PageNumbers,
    PageFormat,
    PageBorders,
    Watermark,
    TabStops,
    /// Restart the list at 1, go on from the previous one, or ask where to start.
    RestartList,
    ContinueList,
    StartList,
    Legend,
    FiguresIndex,
    // Typography.
    DropCap,
    Ruby,
    Hyphenation,
    ParagraphHyphenation,
    LineNumbering,
    ParagraphLineNumbers,
    Thesaurus,
    /// One of those in the menu of the right button.
    Synonym(u8),
    PictureWatermark,
    // Alphabetical index: an entry, or the index.
    IndexEntry,
    AlphabeticalIndex,
    HyphenOptions,
    // References, indexes and citations.
    ReferencesMenu,
    Reference,
    Contents,
    Citation,
    Sources,
    Bibliography,
    UpdateAll,
    // Table tools.
    TableFormula,
    UpdateFormulas,
    /// What is typed in the table is taken for numbers, or no longer is.
    TableNumbers,
    TableProps,
    /// Whole documents, pages turned for a selection, columns, note numbers and every shape.
    InsertDocument,
    /// The documents inside this one (`w:altChunk`) become its text.
    Dissolve,
    TurnPage,
    ColumnsDialog,
    NotesDialog,
    NoteLineDialog,
    NamedSections,
    /// The objects chosen in a group, or a group taken apart.
    Group,
    Ungroup,
    MoreShapes,
    AutoText,
    TableSize,
    /// The room between the edges of the cells and their text.
    CellMargins,
    /// The date of today, in the form chosen.
    Date,
    /// The user fields and the properties of the document.
    Named,
    /// Text that depends on the data.
    Condition,
    /// The code of the field at the cursor.
    FieldCode,
    /// The codes of all the fields in place of what they show.
    AllCodes,
    /// The text without pages, as wide as the window.
    WebView,
    TableBorders,
    /// The same width for the columns (true), or the same height for the rows.
    Distribute(bool),
    TableAutoFormat,
    SplitTable,
    JoinTables,
    FramePosition,
    Tool(tools::Tool),
    /// The list of tracked changes.
    Changes(changes_ui::ChangeOp),
    /// The accessibility check.
    Check(check_ui::CheckOp),
    /// Redaction.
    Redact(redact_ui::RedactOp),
    /// Protects the document, or lifts its protection.
    Protect,
    /// To the next part that may be changed of a document that is protected.
    NextZone,
    /// The selected paragraphs right to left (`true`) or left to right.
    Direction(bool),
    // Dialog.
    Focus(u8),
    Change(u8, i8),
    /// A line of a list.
    Row(u8, u32),
    /// The list of a field with one, or its palette, and the colour chosen.
    Pick(u8),
    Color(u8, Option<u32>),
    Accept,
    Cancel,
}

#[derive(Default)]
pub(super) struct WriterLayout {
    styles: Option<styles::Panel>,
    nav: Option<navigator::Nav>,
    changes: Option<changes_ui::Panel>,
    check: Option<check_ui::Panel>,
    redaction: redact_ui::State,
    pub(super) dialog: Option<dialog::Dialog>,
    /// What the menu of the right button offers for a word, and where it is.
    synonyms: Option<(document::edit::Selection, Vec<String>)>,
    object: Option<objects::Selected>,
    /// Whether an object can be turned: its tab, the version of the document, the object and the answer.
    turns: Option<((u64, u64, u32), bool)>,
    drag_obj: Option<objects::ObjectDrag>,
    crop: Option<crop_ui::Cropping>,
    /// The one that was pressed.
    pressed: Option<u32>,
    pen: Option<objects::Pen>,
    linking: Option<linked_ui::Linking>,
    autotext: Option<autotext::Entries>,
    column: Option<tables::Column>,
    /// Where a row or a column may be put, beside the mouse.
    gap: Option<crate::word_view::Gap>,
    table: Option<float_table::Held>,
    /// Formatting marks are shown; `None` until a document is seen.
    marks: Option<bool>,
    /// The edges of the cells without lines are hinted.
    cell_edges: Option<bool>,
    /// The blank between the pages is hidden.
    no_blank: Option<bool>,
    /// Tab and picture that a file being asked for will replace, or be written to.
    replacing: Option<(u64, u32)>,
    saving: Option<(u64, u32)>,
    /// The tab of the shape a dialog wants a picture for, and whether it has been asked for.
    area_picture: Option<(u64, bool)>,
    pub(super) ruler: ruler::Ruler,
}
const MARKS_KEY: &str = "marcas_de_formato";
const EDGES_KEY: &str = "limites_de_las_tablas";
const BLANK_KEY: &str = "ocultar_blanco_entre_paginas";
impl WriterLayout {
    pub(super) fn deselect(&mut self) {
        self.object = None;
    }
    pub(super) fn marks(&mut self) -> bool {
        *self.marks.get_or_insert_with(|| crate::settings::current().value(MARKS_KEY) == Some("si"))
    }
    pub(super) fn cell_edges(&mut self) -> bool {
        *self.cell_edges.get_or_insert_with(|| crate::settings::current().value(EDGES_KEY) != Some("no"))
    }
    pub(super) fn no_blank(&mut self) -> bool {
        *self.no_blank.get_or_insert_with(|| crate::settings::current().value(BLANK_KEY) == Some("si"))
    }
    /// What the files being chosen for a picture are for.
    pub(super) fn files_asked(&mut self) -> (&mut Option<(u64, u32)>, &mut Option<(u64, u32)>) {
        (&mut self.replacing, &mut self.saving)
    }
    fn toggle_cell_edges(&mut self) {
        let on = !self.cell_edges();
        self.cell_edges = Some(on);
        let _ = crate::settings::change(|a| a.set(EDGES_KEY, if on { "si" } else { "no" }));
    }
    /// One of the panels on the right is open; there is only room for one.
    pub(super) fn right_panel(&self) -> bool {
        self.styles.is_some() || self.changes.is_some() || self.check.is_some()
    }
    pub(super) fn close_right_panel(&mut self) {
        (self.styles, self.changes, self.check) = (None, None, None);
    }
    /// First row shown of the panel on the right.
    fn right_from(&mut self) -> Option<&mut usize> {
        self.styles.as_mut().map(|p| &mut p.from).or(self.changes.as_mut().map(|p| &mut p.from)).or(self.check.as_mut().map(|p| &mut p.from))
    }
    /// The panel that checks the accessibility, that takes the place of the others.
    pub(super) fn checks(&self) -> bool {
        self.check.is_some()
    }
    pub(super) fn leave_check(&mut self) {
        self.check = None;
    }
    fn toggle_marks(&mut self) {
        let on = !self.marks();
        self.marks = Some(on);
        // Not being able to remember it is no reason to bother.
        let _ = crate::settings::change(|a| a.set(MARKS_KEY, if on { "si" } else { "no" }));
    }
}

impl App {
    pub(super) fn vw_layout(&mut self) -> Option<&mut WordView> {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.slides.is_none() => Some(v),
            _ => None,
        }
    }
    pub(super) fn is_word_layout(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.slides.is_none())
    }
    fn layout_tab(&self) -> u64 {
        self.tabs.get(self.current).map_or(0, |p| p.id)
    }

    /// Before laying out the window: the side panels take their room from the document.
    pub(super) fn reserve_layout(&mut self) {
        if self.is_reading() {
            return;
        }
        if !self.is_word_layout() {
            // Of these panels, the others only have the one that checks, and sheets that of their changes.
            if self.writer_layout.check.is_some() && self.can_be_checked() && self.content[2] > PANEL_WIDTH + 200. {
                self.content[2] -= PANEL_WIDTH;
            }
            return self.reserve_changes();
        }
        let c = &mut self.content;
        if self.writer_layout.nav.is_some() && c[2] > PANEL_WIDTH + 200. {
            c[0] += PANEL_WIDTH;
            c[2] -= PANEL_WIDTH;
        }
        if self.writer_layout.right_panel() && c[2] > PANEL_WIDTH + 200. {
            c[2] -= PANEL_WIDTH;
        }
        self.reserve_objects_pane();
        self.reserve_ruler();
    }
    /// Box of a side panel (`right_side` is the styles one).
    fn panel_box(&self, right_side: bool, ah: f32) -> Rect {
        let c = self.whole();
        let height = (ah - FOOTER_HEIGHT - c[1]).max(1.);
        if right_side { [c[0] + c[2] + SCROLLBAR_WIDTH, c[1], PANEL_WIDTH, height] } else { [0., c[1], PANEL_WIDTH, height] }
    }
    pub(super) fn paint_layout(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        if !self.is_word_layout() {
            self.writer_layout.object = None;
            if self.writer_layout.check.is_some() && self.can_be_checked() && self.content[2] + SCROLLBAR_WIDTH < aw - 1. {
                self.paint_accessibility(o, self.panel_box(true, ah), t);
            }
            return self.paint_changes_panel(o, aw, ah, t);
        }
        self.paint_object(o, t);
        self.paint_column(o, t);
        self.paint_table_gap(o, t);
        self.paint_table_handle(o, t);
        self.paint_ruler(o, aw, t);
        if self.writer_layout.nav.is_some() && self.content[0] >= PANEL_WIDTH {
            self.paint_nav(o, self.panel_box(false, ah), t);
        }
        if self.writer_layout.right_panel() && self.content[0] + self.content[2] + SCROLLBAR_WIDTH < aw - 1. {
            let c = self.panel_box(true, ah);
            if self.writer_layout.changes.is_some() {
                self.paint_changes(o, c, t);
            } else if self.writer_layout.check.is_some() {
                self.paint_accessibility(o, c, t);
            } else {
                self.paint_styles(o, c, t);
            }
        }
        self.paint_objects_pane(o, aw, ah, t);
    }
    /// Header of a side panel, with its close button.
    fn panel_header(&mut self, o: &mut Vec<Command>, c: Rect, title: &str, close: Am, t: &Theme) {
        self.side_header(o, c, title, Action::WriterLayout(Am::Nothing), Action::WriterLayout(close), t);
    }
    pub(super) fn side_header(&mut self, o: &mut Vec<Command>, c: Rect, title: &str, nothing: Action, close: Action, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.bar });
        let border = if c[0] > 0. { c[0] } else { c[0] + c[2] - 1. / self.e };
        o.push(Command::Rect { x: border, y: c[1], w: 1. / self.e, h: c[3], color: t.line });
        self.areas.push((c, nothing));
        self.label(o, title, c[0] + 12., c[1] + 16., SIZE, t.text, false);
        let q = [c[0] + c[2] - 28., c[1] + 5., 22., 22.];
        if inside(q, self.mouse.0, self.mouse.1) {
            o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
        }
        Self::cross(o, q[0] + 11., q[1] + 11., 4., t.muted);
        self.areas.push((q, close));
    }

    pub(super) fn writer_layout_cmd(&mut self, a: Am) -> Option<WindowCommand> {
        match a {
            Am::Nothing => {}
            Am::ViewMenu => {
                let c = self.areas.iter().find(|z| z.1 == Action::WriterLayout(Am::ViewMenu)).map(|z| z.0).unwrap_or([self.menu_pos.0, self.menu_pos.1, 0., 0.]);
                self.menu_pos = (c[0], c[1] + c[3] + 1.);
                let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
                let mut v = vec![op(mark(self.writer_layout.nav.is_some(), "Navegador"), "F5", Action::WriterLayout(Am::Navigator)), op(mark(self.writer_layout.styles.is_some(), "Estilos"), "F11", Action::WriterLayout(Am::Styles)), op(mark(self.writer_layout.marks(), "Marcas de formato"), "Ctrl+F10", Action::WriterLayout(Am::Marks)), op(mark(self.writer_layout.cell_edges(), "Límites de las tablas"), "", Action::WriterLayout(Am::CellEdges)), op(mark(self.writer_layout.no_blank(), "Ocultar el blanco entre páginas"), "", Action::WriterLayout(Am::Blank)), op(mark(self.writer_layout.ruler.on(), "Reglas"), "Ctrl+Mayús+R", Action::WriterLayout(Am::Rulers))];
                v.extend(self.screen_entries());
                v.extend(self.view_tools());
                v.extend(self.pane_entries());
                v.push(rule());
                v.extend(self.view_options());
                self.open_menu(self.menu_pos.0, self.menu_pos.1, v);
            }
            Am::Navigator => self.toggle_nav(),
            Am::Styles => self.toggle_styles(),
            Am::Marks => self.writer_layout.toggle_marks(),
            Am::CellEdges => self.writer_layout.toggle_cell_edges(),
            Am::Blank => self.toggle_blank(),
            Am::Rulers => self.writer_layout.ruler.toggle(),
            Am::Ruler(vertical) => self.ruler_press(vertical),
            Am::RulerTab => self.writer_layout.ruler.next_kind(),
            Am::ShownStyle(i, update) => self.shown_style(i as usize, update),
            Am::Apply(_) | Am::Modify(_) | Am::Backspace(_) | Am::NewStyle | Am::Others => self.styles_cmd(a),
            Am::GoTo(_) | Am::Collapse(_) | Am::Chapter(_) | Am::ChapterLevel(_) => self.nav_cmd(a),
            Am::Focus(_) | Am::Change(..) | Am::Row(..) | Am::Pick(_) | Am::Color(..) | Am::Accept | Am::Cancel => self.dialog_cmd(a),
            Am::TableBefore(_) | Am::Merge | Am::Divide | Am::CellsMenu | Am::Cells(..) | Am::ShadeMenu | Am::Shade(_) | Am::Sort | Am::TableToText | Am::TextToTable => self.layout_table_cmd(a),
            Am::Columns(_) | Am::PageColorMenu | Am::PageColor(_) | Am::ColumnLine | Am::EvenOdd | Am::PageXOfY | Am::PageNumbers | Am::PageFormat | Am::PageBorders | Am::Watermark => self.layout_page_cmd(a),
            Am::TabStops => self.open_para_form(2),
            Am::RestartList | Am::ContinueList | Am::StartList => self.list_cmd(a),
            Am::Legend | Am::FiguresIndex => self.caption_dialog(a == Am::FiguresIndex),
            Am::IndexEntry | Am::AlphabeticalIndex => self.index_dialog(a == Am::AlphabeticalIndex),
            Am::ReferencesMenu | Am::Reference | Am::Contents | Am::Citation | Am::Sources | Am::Bibliography | Am::UpdateAll => self.reference_cmd(a),
            Am::HyphenOptions => self.hyphen_options_dialog(),
            Am::Tool(t) => return self.tool_cmd(t),
            Am::More(m) => self.more_cmd(m),
            Am::Changes(c) => self.changes_cmd(c),
            Am::Check(c) => return self.check_cmd(c),
            Am::Redact(r) => return self.redact_cmd(r),
            Am::Protect => self.protect_dialog(),
            Am::NextZone => self.next_zone(),
            Am::FramePosition => self.frame_position_dialog(),
            Am::InsertDocument | Am::Dissolve | Am::TurnPage | Am::ColumnsDialog | Am::NotesDialog | Am::NoteLineDialog | Am::NamedSections | Am::MoreShapes => return self.sections_cmd(a),
            Am::Group | Am::Ungroup => self.group_cmd(a == Am::Group),
            Am::LinkBox | Am::UnlinkBox => self.link_cmd(a == Am::LinkBox),
            Am::AutoText => self.autotext_cmd(),
            Am::CellMargins => self.cell_margins_dialog(),
            Am::Date => self.date_dialog(),
            Am::Named => self.named_dialog(),
            Am::Condition => self.condition_dialog(),
            Am::FieldCode => self.field_code_dialog(),
            Am::AllCodes | Am::WebView => self.screen_cmd(a == Am::WebView),
            Am::Direction(rtl) => self.paragraph_direction(rtl),
            Am::TableSize | Am::TableBorders | Am::Distribute(_) => self.table_size_cmd(a),
            Am::TableFormula | Am::UpdateFormulas | Am::TableNumbers | Am::TableProps | Am::TableAutoFormat | Am::SplitTable | Am::JoinTables => self.table_tool_cmd(a),
            Am::DropCap | Am::Ruby | Am::Hyphenation | Am::ParagraphHyphenation | Am::LineNumbering | Am::ParagraphLineNumbers | Am::Thesaurus | Am::Synonym(_) | Am::PictureWatermark => self.typography_order(a),
            _ => self.object_cmd(a),
        }
        None
    }
    /// Keys for the panels, the dialog and the chosen object. `Some` if they were theirs.
    pub(super) fn layout_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        if self.writer_layout.dialog.is_some() {
            return Some(self.layout_dialog_key(k, m, text));
        }
        if !self.is_word_layout() {
            return None;
        }
        if self.special_character_key(k, m) {
            return Some(None);
        }
        match k {
            Key::F11 if !m.shift => self.toggle_styles(),
            Key::F7 if m.ctrl => self.typography_order(Am::Thesaurus),
            Key::Delete | Key::Backspace if self.object_selected() => self.object_cmd(Am::DeleteObject),
            Key::Left | Key::Right | Key::Up | Key::Down if !m.ctrl && self.nudge_chosen(k, m) => {}
            Key::Left | Key::Right | Key::Up | Key::Down if !m.ctrl && self.nudge_table(k, m) => {}
            Key::Esc | Key::Enter if self.leave_crop() => {}
            Key::Esc if self.leave_table() => {}
            // In a cell, as from its text: to the next cell.
            Key::Tab if !m.ctrl && !m.alt && self.leave_for_cell() => return None,
            Key::Tab if !m.ctrl && !m.alt && self.object_selected() => self.next_object(m.shift),
            Key::Enter | Key::F2 if m == Mods::default() && self.object_selected() && self.write_in_chosen(None) => {}
            _ if self.object_selected() && self.key_document(k, m) == Some(keys::DOUBLE) => self.object_cmd(Am::Duplicate),
            Key::Esc if self.writer_layout.drag_obj.take().is_some() => self.dnd = Drag::No,
            Key::Esc if self.writer_layout.ruler.dragging() => self.ruler_cancel(),
            Key::Esc if self.links_box() => self.writer_layout.linking = None,
            Key::Esc | Key::Enter if self.draws_shape() => self.leave_pen(k == Key::Enter),
            Key::Esc if self.object_selected() => self.writer_layout.object = None,
            // What else is open is closed first.
            Key::Esc if m == Mods::default() && self.query.is_none() && self.brush.is_none() && self.leave_shape() => {}
            Key::Backspace | Key::Delete if self.vw_layout().is_some_and(|v| v.in_hollow_shape()) => {}
            _ => {
                let types = matches!(k, Key::Char(_)) && !m.ctrl && text.is_some_and(|t| t.chars().any(|c| !c.is_control()));
                if types && self.object_selected() && self.query.is_none() {
                    self.enter_chosen(None);
                }
                // Typing goes back to the text.
                if !m.ctrl {
                    self.writer_layout.object = None;
                }
                return None;
            }
        }
        Some(None)
    }
    /// The wheel over a side panel moves its list.
    pub(super) fn layout_wheel(&mut self, dy: f64) -> bool {
        if self.form_wheel(dy) {
            return true;
        }
        if let Some(d) = &mut self.writer_layout.dialog {
            self.wheel.moved_at = Some(self.mouse);
            d.scroll(self.wheel.rows(("layout", 0), dy, 3));
            return true;
        }
        let (x, y) = self.mouse;
        let height = self.whole()[1] + self.whole()[3] + 200.;
        if !self.is_word_layout() {
            let over = self.can_be_checked() && inside(self.panel_box(true, height), x, y);
            let Some(p) = self.writer_layout.check.as_mut().filter(|_| over) else { return self.changes_wheel(dy) };
            p.from = (p.from as i64 + self.wheel.rows(("check", 0), dy, 3)).max(0) as usize;
            return true;
        }
        if self.writer_layout.nav.is_some() && inside(self.panel_box(false, height), x, y) && self.content[0] >= PANEL_WIDTH {
            if let Some(p) = &mut self.writer_layout.nav {
                p.from = (p.from as i64 + self.wheel.rows(("outline", 0), dy, 3)).max(0) as usize;
            }
            return true;
        }
        if self.writer_layout.right_panel() && inside(self.panel_box(true, height), x, y) {
            let n = self.wheel.rows(("side", 0), dy, 3);
            if let Some(from) = self.writer_layout.right_from() {
                *from = (*from as i64 + n).max(0) as usize;
            }
            return true;
        }
        self.objects_pane_wheel(dy)
    }
    pub(super) fn paste_layout(&mut self, s: &str) -> bool {
        let Some(d) = &mut self.writer_layout.dialog else { return false };
        d.paste(s);
        true
    }
    /// The whole layout made in another thread is ready.
    pub(super) fn layout_ready(&mut self, id: u64) {
        if let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) {
            let View::Word(v) = &mut p.view else { return };
            if v.receive_background(&mut self.fonts) {
                // Those from before have just been freed: tens of MB in a long document.
                crate::platform::release_memory();
                if self.query.is_some() && self.tabs.get(self.current).is_some_and(|p| p.id == id) {
                    self.find_again_here();
                }
            }
        }
    }
    /// Before any input. In a long document, what is typed only lays out what can be seen and the
    /// rest comes from another thread; whatever is not `typing` may need all the pages.
    pub(super) fn layout_before(&mut self, typing: bool) {
        let em = &self.sender;
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let View::Word(v) = &mut p.view else { return };
        let id = p.id;
        v.wake_with(|| {
            let em = em.clone();
            move || em(Event::WriterLayout(id))
        });
        if !typing && v.finish_with(Some(&mut self.fonts)) {
            crate::platform::release_memory();
            if self.query.is_some() {
                self.find_again_here();
            }
        }
    }
    /// The keys used while typing, that never wait for the whole document.
    pub(super) fn is_typing(&self, k: Key, m: Mods) -> bool {
        // The next object may be in a page that is not laid out yet.
        if k == Key::Tab && self.object_selected() {
            return false;
        }
        let plain = matches!(k, Key::Enter | Key::Backspace | Key::Delete | Key::Tab | Key::Left | Key::Right | Key::Up | Key::Down) || matches!(k, Key::Char(_)) && !m.ctrl;
        let near = !m.ctrl && matches!(k, Key::PageDown | Key::PageUp) && matches!(self.view(), Some(View::Word(v)) if v.next_pages_ready());
        // Ctrl+Home and Ctrl+End see to it themselves (`prepare_edge`), unless they do something else here.
        let edge = m.ctrl && matches!(k, Key::Home | Key::End) && !self.is_own_key(k, m);
        self.focus.is_none() && !m.alt && (plain || near || edge || m.ctrl && matches!(k, Key::Char('z' | 'y' | 's' | 'b' | 'i' | 'u')))
    }
    /// A change that may touch the whole document: the visible pages at once, the rest after.
    pub(in crate::ui) fn edit_in_background(&mut self, op: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>) -> bool {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return false;
        }
        let Some(p) = self.tabs.get_mut(self.current) else { return false };
        let View::Word(v) = &mut p.view else { return false };
        match v.edit_background(&mut self.fonts, op) {
            Ok(()) => {
                v.refresh_styles();
                p.note = None;
                true
            }
            Err(e) => {
                p.note = Some(e);
                false
            }
        }
    }
}

fn number(s: &str) -> Option<f32> {
    s.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
}
