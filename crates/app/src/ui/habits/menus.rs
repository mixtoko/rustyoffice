//! What the right button offers besides what each part has: the text fields, and the common orders
//! that LibreOffice has at hand in its menus.
use super::*;
use crate::ui::paste_look::{self, Look};
use crate::ui::dialog::{Act, Open};
use crate::ui::impress::{DeckCmd, Op as Im, OpD, OpO, OpX, SnapCmd};
use ::spreadsheet::paste::{Paste, Special};

/// What is pasted without asking anything else, and whether it is turned.
const PASTES: [(&str, Paste, bool); 6] = [("Solo valores", Paste::Values, false), ("Valores y formatos", Paste::ValuesFormats, false), ("Fórmulas, sin formatos", Paste::Formulas, false), ("Solo formatos", Paste::Formats, false), ("Trasponer", Paste::All, true), ("Pegar vínculo", Paste::All, false)];
/// The one that leaves formulas to what was copied.
const LINK: usize = 5;

fn object(o: OpO) -> Action {
    Action::Impress(Im::Extra(OpX::Obj(o)))
}
fn deck(c: DeckCmd) -> Action {
    object(OpO::Deck(c))
}
/// Cut, copy, paste and select all, with the keys the field already knows.
pub(in crate::ui) fn of_a_field(selected: bool) -> Vec<bar::Choice> {
    vec![
        op("Cortar", "Ctrl+X", habit(Habit::FieldKey('x'))).only_if(selected),
        op("Copiar", "Ctrl+C", habit(Habit::FieldKey('c'))).only_if(selected),
        op("Pegar", "Ctrl+V", habit(Habit::FieldKey('v'))),
        rule(),
        op("Seleccionar todo", "Ctrl+A", habit(Habit::FieldKey('a'))),
    ]
}

impl App {
    /// The right button on a text field.
    pub(in crate::ui) fn field_context(&mut self, x: f32, y: f32) -> bool {
        let Some(Action::TextField(f)) = self.area(x, y).filter(|_| self.prompt.is_none()) else { return false };
        // The box of the search is one as a whole.
        if !self.drawn_fields.iter().any(|d| d.0 == f) {
            return false;
        }
        let before = self.field(f).map(|c| c.clone());
        self.menu = None;
        self.press(x, y, Mods::default(), 1);
        self.release(x, y);
        let Some(c) = self.field(f) else { return true };
        // On what is selected, it stays so.
        if let Some(b) = before.filter(|b| b.text == c.text && b.range().0 < b.range().1 && (b.range().0..=b.range().1).contains(&c.cur)) {
            *c = b;
        }
        let selected = !c.selected().is_empty();
        self.open_menu(x, y, of_a_field(selected));
        true
    }
    /// What was copied in this workbook can be pasted in part.
    fn copied_cells(&self) -> Option<&::spreadsheet::edit::Clipboard> {
        let id = self.tabs.get(self.current)?.id;
        self.internal.as_ref().filter(|c| c.0 == id && !c.1.cut).map(|c| &c.1)
    }
    pub(super) fn pastes_menu(&mut self) {
        let v = PASTES.iter().enumerate().map(|(i, p)| op(p.0, "", habit(Habit::PasteOnly(i as u8)))).chain([op("Como imagen", "", crate::ui::calc_handy::handy(crate::ui::calc_handy::Handy::PastePicture)), op(dialog::LINKED_PICTURE, "", Action::Dialog(Act::Open(Open::PasteCamera))), rule(), op("Pegado especial…", "Ctrl+Mayús+V", Action::PasteValues)]).collect();
        self.open_menu(self.menu_pos.0, self.menu_pos.1, v);
    }
    pub(in crate::ui) fn paste_only(&mut self, i: u8) {
        let Some(c) = self.copied_cells().cloned() else { return self.notify("Copia antes unas celdas de este libro") };
        let Some((_, what, transpose)) = PASTES.get(i as usize).copied() else { return };
        if self.several() {
            return self.notify("Esto no se puede hacer con varios rangos a la vez");
        }
        let Some((sheet, r, _)) = self.active() else { return };
        let p = Special { what, operation: ::spreadsheet::paste::Operation::Nothing, transpose, skip_blanks: false, link: i as usize == LINK, shift: None };
        self.edit_apart(c.num_cells().saturating_mul(5), move |e, l| e.paste_special(l, sheet, r, &c, p), |app, r| {
            if let Some(v) = app.sheet_view() {
                v.choose_pasted(r);
            }
        });
    }
    /// After «Paste» in the menu of the cells.
    pub(in crate::ui) fn paste_entries(&self) -> Vec<bar::Choice> {
        match self.copied_cells() {
            Some(_) => vec![op(PASTES[0].0, "", habit(Habit::PasteOnly(0))), op("Pegar solo ▸", "", habit(Habit::PastesMenu))],
            None => vec![op(paste_look::name(Look::Source), "", Action::PasteAs(Look::Source)), op(paste_look::name(Look::Here), "", Action::PasteAs(Look::Here)), op("Pegado especial…", "Ctrl+Mayús+V", Action::PasteValues)],
        }
    }
    /// In the menu of the cells, what is asked of their data.
    pub(in crate::ui) fn cell_entries() -> [bar::Choice; 4] {
        let open = |o| Action::Dialog(Act::Open(o));
        [op("Elegir de la lista", "Alt+Abajo", habit(Habit::CellList)), op("Formato condicional…", "", open(Open::Conditional)), op("Validación de datos…", "", open(Open::Validation)), op("Gestionar nombres…", "Ctrl+F3", open(Open::Names))]
    }
    pub(super) fn duplicate_sheet(&mut self) {
        let Some(i) = self.sheet_view().map(|v| v.idx) else { return };
        if let Err(e) = dialog::data::place_sheet(self, i, i + 1, true) {
            self.notify(e);
        }
    }

    // ---------- Text documents ----------

    /// The orders of the text at the cursor: its note, its changes and its styles.
    pub(in crate::ui) fn text_entries(&self) -> Vec<bar::Choice> {
        let Some(View::Word(v)) = self.view() else { return vec![] };
        let (Some(s), Some(e)) = (v.current_selection(), v.editor()) else { return vec![] };
        let mut o = vec![];
        if e.toc_at(s.1.p).is_some() {
            o.push(op("Actualizar índices y referencias", "F9", Action::WriterLayout(Am::UpdateAll)));
        }
        if e.note_text(s.1, true).is_some() {
            o.push(op("Ir al texto de la nota", "", habit(Habit::Note)));
        } else if e.note_reference(s.1.p).is_some() {
            o.push(op("Volver a la llamada de la nota", "Esc", habit(Habit::Note)));
        }
        if e.change_at(s.1) {
            o.extend([op("Siguiente cambio", "", Action::Writer(Extra::NextChange(1))), op("Cambio anterior", "", Action::Writer(Extra::NextChange(-1)))]);
        }
        o.extend([op("Estilos ▸", "", habit(Habit::Styles)), op("Formato de página…", "", Action::WriterLayout(Am::PageFormat))]);
        o
    }
    /// From the mark of a note to its text, and back.
    pub(super) fn go_to_note(&mut self) {
        let Some(v) = self.prepared_word() else { return };
        let to = v.current_selection().and_then(|s| {
            let e = v.editor()?;
            e.note_text(s.1, true).or_else(|| e.note_reference(s.1.p))
        });
        if let Some(s) = to {
            v.go_to_pos((s, s));
        }
    }
    /// A double click on the number of a note, in the text or in the note itself.
    pub(in crate::ui) fn double_click_note(&mut self, x: f32, y: f32) -> bool {
        let Some(v) = self.vw_layout() else { return false };
        let Some(at) = v.piece_at(x, y) else { return false };
        let Some(e) = v.editor() else { return false };
        let to = e.note_text(at, false).or_else(|| e.own_mark(at).then(|| e.note_reference(at.p)).flatten());
        let Some(s) = to else { return false };
        v.go_to_pos((s, s));
        true
    }

    // ---------- Slides ----------

    /// For the empty part of the panel of slides.
    pub(in crate::ui) fn empty_panel_menu(drawing: bool) -> Vec<bar::Choice> {
        let new = if drawing { op("Página nueva", "Ctrl+M", Action::Impress(Im::Drawing(OpD::NewPage))) } else { op("Diapositiva nueva", "Ctrl+M", Action::Impress(Im::NewSlideMenu)) };
        vec![new, op("Pegar", "Ctrl+V", Action::Paste)]
    }
    /// One place up or down, for a slide of the panel.
    pub(in crate::ui) fn move_entries() -> [bar::Choice; 2] {
        [op("Subir un puesto", "Mayús+Alt+RePág", deck(DeckCmd::MoveOne(true))), op("Bajar un puesto", "Mayús+Alt+AvPág", deck(DeckCmd::MoveOne(false)))]
    }
    /// What a chosen shape of a slide has besides its own.
    pub(in crate::ui) fn shape_entries(writing: bool) -> Vec<bar::Choice> {
        let mut o = vec![op("Organizar ▸", "", Action::Impress(Im::ArrangeMenu)), op("Duplicar", "Ctrl+D", habit(Habit::FieldKey('d')))];
        if writing {
            o.extend([op("Viñetas y numeración…", "", object(OpO::ListMenu)), op("Quitar formato", "", Action::ClearFormat)]);
        }
        o
    }
    /// For the background of a slide.
    pub(in crate::ui) fn background_entries() -> [bar::Choice; 2] {
        [op("Fondo…", "", Action::Impress(Im::Master(crate::ui::impress::OpP::BackgroundMenu))), op("Rejilla y guías…", "", object(OpO::Snap(SnapCmd::Menu)))]
    }
    /// The outline had no menu.
    pub(in crate::ui) fn outline_menu() -> Vec<bar::Choice> {
        let mut v: Vec<bar::Choice> = vec![op("Cortar", "Ctrl+X", Action::Cut), op("Copiar", "Ctrl+C", Action::Copy), op("Pegar", "Ctrl+V", Action::Paste), rule()];
        v.extend([op("Subir un nivel", "Mayús+Tab", habit(Habit::OutlineLevel(true))), op("Bajar un nivel", "Tab", habit(Habit::OutlineLevel(false))), rule(), op("Diapositiva nueva", "Ctrl+M", Action::Impress(Im::NewSlideMenu)), op("Normal", "", Action::Impress(Im::Mode(0)))]);
        v
    }
}
