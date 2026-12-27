//! Orders on the objects of slides and drawings: format with numbers, crop, paragraphs, stacking,
//! copies, format painter, table cells, click actions and comments. Each group is in a module.
use super::object_pane::{object, ObjectCmd};
use super::*;
use super::curve_edit::CurveCmd;
use super::deck::DeckCmd;
use super::stroke::draw_snap::SnapCmd;

/// Pages of the object format dialog.
pub(in crate::ui) const PLACE: u8 = 0;
pub(in crate::ui) const FRAME: u8 = 1;
pub(in crate::ui) const PICTURE: u8 = 2;
pub(in crate::ui) const EFFECTS: u8 = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum OpO {
    /// Position, text box, picture and effects, opened at one of its pages.
    Format(u8),
    /// Crop the chosen picture with the mouse.
    Crop,
    Paragraph,
    /// Menus of bullets and numbers, and one from them.
    ListMenu,
    Sign(u8),
    Number(u8),
    NoList,
    /// One place up or down in the stack.
    Step(bool),
    DuplicateDialog,
    TableDialog(u8),
    Merge,
    Split,
    SplitDialog,
    /// Into the chosen group, to edit its shapes, and out of it.
    EnterGroup,
    LeaveGroup,
    /// The place and the size of what is chosen protected, or no longer.
    Protect,
    /// Same size for the rows (or columns) chosen.
    Even(bool),
    /// The height of the rows chosen, or the width of the columns, with numbers.
    LineSize(bool),
    /// The columns chosen as wide as what they say.
    FitColumns,
    ClickAction,
    NewComment,
    /// The list of all the comments.
    Comments,
    /// Something for a comment of the slide in view, by its place among them.
    Comment(super::comments::CommentCmd, u16),
    /// The chosen shapes in front of, or behind, the one clicked next.
    Beside(bool),
    /// Grid, guides and snapping (`draw_snap`).
    Snap(SnapCmd),
    /// Glue points of the chosen shapes: one where the menu was opened, or none.
    Glue(bool),
    /// Slides from elsewhere, masters, fields and albums (`deck`).
    Deck(super::deck::DeckCmd),
    /// Curves, their points and combining shapes (`curve_edit`).
    Curve(super::curve_edit::CurveCmd),
    /// The list of objects, and what is done with them from it (`object_pane`).
    Object(super::object_pane::ObjectCmd),
}
pub(in crate::ui) fn obj(o: OpO) -> Action {
    Action::Impress(Op::Extra(OpX::Obj(o)))
}
pub(super) fn help(o: OpO) -> &'static str {
    match o {
        OpO::Curve(c) => super::curve_edit::help(c),
        OpO::Paragraph => "Interlineado, espacios, sangrías, viñetas y numeración",
        _ => "",
    }
}
/// Points in the unit in use, as the dialogs show them.
pub(super) fn cm(pt: f32) -> String {
    super::super::measures::show(pt)
}
/// A number with two decimals at most.
pub(super) fn trim(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { crate::regional::decimal(s.into()) }
}

impl App {
    pub(super) fn object_op(&mut self, o: OpO) -> Option<WindowCommand> {
        match o {
            OpO::Format(page) => self.open_object_format(page),
            OpO::Crop => self.start_crop(),
            OpO::Paragraph => self.open_paragraph(),
            OpO::ListMenu => self.list_menu(),
            OpO::Sign(k) => self.set_sign(k),
            OpO::Number(k) => self.set_number(k),
            OpO::NoList => self.paragraph_format(|_| ParaFormat::Bullet(0)),
            OpO::Step(up) => self.step_in_stack(up),
            OpO::DuplicateDialog => self.open_duplicate(),
            OpO::TableDialog(page) => self.open_table_format(page),
            OpO::Merge => self.merge_cells(),
            OpO::Split => self.split_cell(0, 0),
            OpO::SplitDialog => self.open_split(),
            OpO::Protect => self.protect_objects(),
            OpO::Even(rows) => self.even_lines(rows),
            OpO::LineSize(rows) => self.open_line_sizes(rows),
            OpO::FitColumns => self.fit_table_line(None),
            OpO::EnterGroup => self.group_order(true),
            OpO::LeaveGroup => self.group_order(false),
            OpO::ClickAction => self.open_click_action(),
            OpO::NewComment => self.open_comment(None),
            OpO::Comments => self.open_comments(),
            OpO::Comment(a, k) => self.comment_order(a, k as usize),
            OpO::Curve(c) => self.curve_cmd(c),
            OpO::Deck(c) => return self.deck_cmd(c),
            OpO::Beside(front) => self.pick_beside(front),
            OpO::Snap(c) => self.snap_cmd(c),
            OpO::Glue(add) => self.glue_points(add),
            OpO::Object(c) => self.object_pane_cmd(c),
        }
        None
    }
    /// Text orders (for `--script 'o:…'`).
    pub(super) fn object_order(&mut self, k: &str, a: &str) -> Option<OpO> {
        let n = || a.parse::<u8>().unwrap_or(0);
        Some(match k {
            "formato-objeto" => OpO::Format(n()),
            "recortar" => OpO::Crop,
            "parrafo" => OpO::Paragraph,
            "vinetas" => OpO::ListMenu,
            "comentarios" => OpO::Comments,
            "comentario" => OpO::NewComment,
            "curva" => OpO::Curve(CurveCmd::Pen(n())),
            "puntos" => OpO::Curve(CurveCmd::Points),
            "tipo-punto" => OpO::Curve(CurveCmd::Kind(n())),
            "en-curva" => OpO::Curve(CurveCmd::ToCurve),
            "menu-curvas" => OpO::Curve(CurveCmd::Menu),
            "fragmentar" => OpO::Curve(CurveCmd::Fragment),
            "disolvencia" => OpO::Curve(CurveCmd::Blend),
            "inclinar" => OpO::Curve(CurveCmd::Slant),
            "combinar-formas" => OpO::Curve(CurveCmd::Combine(n())),
            "resumen" => OpO::Deck(DeckCmd::Summary),
            "expandir" => OpO::Deck(DeckCmd::Expand),
            "patron-notas" => OpO::Deck(DeckCmd::NotesMaster),
            "patron-documentos" => OpO::Deck(DeckCmd::HandoutMaster),
            "campo" => OpO::Deck(DeckCmd::Field(n())),
            "formas" => OpO::Deck(DeckCmd::Shapes),
            "galeria" => OpO::Deck(DeckCmd::Gallery),
            "propiedades" => OpO::Deck(DeckCmd::Properties),
            "ir-a" => OpO::Deck(DeckCmd::GoTo),
            "patron-nuevo" => OpO::Deck(DeckCmd::NewMaster),
            "diseno-nuevo" => OpO::Deck(DeckCmd::NewLayout),
            "menu-marcadores" => OpO::Deck(DeckCmd::HolderMenu),
            "menu-patrones" => OpO::Deck(DeckCmd::MasterMenu),
            "rejilla" => OpO::Snap(SnapCmd::Grid),
            "guia" => OpO::Snap(SnapCmd::Add(a == "v")),
            "menu-guias" => OpO::Snap(SnapCmd::Menu),
            "duplicar" => OpO::DuplicateDialog,
            "delante-de" => OpO::Beside(true),
            "detras-de" => OpO::Beside(false),
            "posicion-guias" => OpO::Snap(SnapCmd::Places),
            "paso-rejilla" => OpO::Snap(SnapCmd::Step),
            "dividir-lineas" => OpO::Curve(CurveCmd::Apart),
            "conectar-lineas" => OpO::Curve(CurveCmd::Together),
            "proteger" => OpO::Protect,
            "accion" => OpO::ClickAction,
            "entrar-grupo" => OpO::EnterGroup,
            "salir-grupo" => OpO::LeaveGroup,
            "formato-tabla" => OpO::TableDialog(n()),
            "combinar-celdas" => OpO::Merge,
            "dividir-celda" => OpO::SplitDialog,
            _ => return None,
        })
    }
    /// Entries of the right-click menu of a shape.
    pub(super) fn shape_options(&self, id: u32) -> Vec<bar::Choice> {
        let Some(View::Slides(v)) = self.tabs.get(self.current).map(|p| &p.view) else { return vec![] };
        let Some(f) = v.shape(id) else { return vec![] };
        let mut o = super::group_edit::menu(v);
        if f.look.crop.is_some() && v.sel.len() == 1 {
            o.push(op("Recortar", "", obj(OpO::Crop)));
            o.push(op("Cambiar imagen…", "", super::deck::deck(DeckCmd::ChangePicture)));
            o.push(crate::ui::save_picture::entry());
            o.push(op("Formato de imagen…", "", Action::Dialog(crate::ui::dialog::Act::Open(crate::ui::dialog::Open::Picture))));
            o.push(op("Recortar a una forma…", "", object(ObjectCmd::ChangeShape)));
            o.push(App::image_map_choice());
            o.extend([App::cut_out_choice(), App::recolor_choice(), App::filter_choice()]);
        }
        if v.is_clip(id) {
            o.push(op("Reproducción del audio o vídeo…", "", Action::Impress(Op::Extra(OpX::MediaOptions))));
        }
        if v.text.is_some() {
            o.push(op("Párrafo…", "", obj(OpO::Paragraph)));
        }
        o.push(op("Posición, tamaño y efectos…", "F4", obj(OpO::Format(PLACE))));
        o.push(super::protect::entry(v));
        o.push(super::stroke::draw_names::entry());
        // The menu of a table is long enough.
        if !f.cells.is_empty() {
            return o;
        }
        if f.look.crop.is_none() {
            o.extend(super::stroke::draw_style::items(f.line, f.measure.is_some()));
        }
        if f.look.crop.is_none() && !f.line {
            o.push(op("Cambiar la forma…", "", object(ObjectCmd::ChangeShape)));
        }
        if v.sel.len() > 1 {
            o.push(op("Unir los textos en un cuadro", "", object(ObjectCmd::JoinTexts)));
        }
        if v.sel.len() == 1 && f.look.crop.is_none() && !f.group {
            o.push(crate::ui::shared::usual::entry());
        }
        o.push(op("Convertir en imagen", "", object(ObjectCmd::ToPicture)));
        if v.sel.len() < 2 && f.text.is_some() && f.track.is_empty() {
            o.push(op("Convertir en diagrama…", "", Action::Shared(crate::ui::shared::Cmd::ToDiagram)));
        }
        if v.sel.len() > 1 {
            o.push(op("Combinar formas…", "", super::curve_edit::curve(CurveCmd::CombineMenu)));
        } else if f.look.crop.is_none() {
            o.push(op("Editar puntos", "F8", super::curve_edit::curve(CurveCmd::Points)));
        }
        if v.is_drawing() && !f.line {
            o.push(op("Añadir un punto de adhesión aquí", "", obj(OpO::Glue(true))));
            if !f.glue.is_empty() {
                o.push(op("Quitar los puntos de adhesión", "", obj(OpO::Glue(false))));
            }
        }
        o.extend([op("Acción al hacer clic…", "", obj(OpO::ClickAction)), op("Comentario nuevo…", "Ctrl+Alt+C", obj(OpO::NewComment))]);
        o
    }
    /// Shortcuts of these orders. They come before the common ones of the window.
    pub(in crate::ui) fn object_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if self.dialog.is_some() || self.menu.is_some() || self.show.is_some() || self.focus.is_some() {
            return None;
        }
        let v = self.slides()?;
        if v.notes_field.is_some() || !matches!(v.extra.mode, Mode::Normal | Mode::NotesPage | Mode::Master) {
            return None;
        }
        if v.extra.crop.is_some() {
            if matches!(k, Key::Esc | Key::Enter) {
                v.extra.crop = None;
                return Some(None);
            }
            // Any other order goes on with what it does, without the crop.
            if !matches!(k, Key::Left | Key::Right | Key::Up | Key::Down) {
                v.extra.crop = None;
            }
        }
        if self.curve_key(k, m) {
            return Some(None);
        }
        let v = self.slides()?;
        let (some, text) = (!v.sel.is_empty() || v.text.is_some(), v.text.is_some());
        let master = v.in_master();
        let o = match k {
            Key::F4 if some && !m.ctrl && !m.alt && !m.shift => OpO::Format(PLACE),
            // While writing, it changes the case.
            Key::F3 if some && !text && m.shift && !m.ctrl && !m.alt => OpO::DuplicateDialog,
            Key::F3 if !text && !m.shift && !m.ctrl && !m.alt && v.chosen_group().is_some() => OpO::EnterGroup,
            Key::F3 if m.ctrl && !m.shift && !m.alt && v.in_group() => OpO::LeaveGroup,
            Key::Esc if v.extra.beside.is_some() => {
                v.extra.beside = None;
                return Some(None);
            }
            Key::Esc if !text && v.in_group() && v.tool().is_none() => OpO::LeaveGroup,
            Key::PageUp if some && !text && m.ctrl && m.shift => OpO::Step(true),
            Key::PageDown if some && !text && m.ctrl && m.shift => OpO::Step(false),
            Key::Char('c') if m.ctrl && m.alt && !m.shift && !master => OpO::NewComment,
            _ => return None,
        };
        Some(self.impress_op(Op::Extra(OpX::Obj(o))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_of_the_dialogs() {
        assert_eq!((cm(72.), cm(28.3465), trim(-0.001)), ("2,54".into(), "1".into(), "0".to_string()));
    }
}
