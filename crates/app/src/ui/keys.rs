//! Keyboard shortcuts: one table says what each combination does, what the menus and tooltips
//! show and what Help > Keyboard shortcuts lists. Each interface language has those of
//! LibreOffice; in Spanish, the ones people already use here can be kept or changed for them.
//!
//! What is not in the table (or says `Elsewhere`) is still handled by each part of the program.
use super::*;
use super::dialog::{Act, Content, Control, Dialog, Open};
use super::writer::Extra;
use super::writer_layout::{tools::Tool, Am};
use super::calc_cells::CellsOp;
use super::habits::{habit, Habit};
use super::impress::object_pane::ObjectCmd;
use super::impress::{CurveCmd, DeckCmd, DrawCmd, Op as Im, OpD, OpO, OpX, SnapCmd};
use ::spreadsheet::cells::Side;
use crate::lang::Lang;

mod change;
mod custom;
pub(super) use custom::{Own, State};

/// Setting with the choice of shortcuts: `libreoffice`, `microsoft` or nothing.
pub(super) const KEY: &str = "atajos";
/// Whose shortcuts they are.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum Set {
    /// In Spanish, the ones people already use here; in the other languages, those of LibreOffice.
    #[default]
    Usual,
    LibreOffice,
    /// Those of LibreOffice, but where Microsoft Office does something else with the key.
    Microsoft,
}
impl Set {
    pub const ALL: [Set; 3] = [Set::Usual, Set::LibreOffice, Set::Microsoft];
    pub fn of(a: &crate::settings::Settings) -> Set {
        match a.value(KEY) {
            Some("libreoffice") => Set::LibreOffice,
            Some("microsoft") => Set::Microsoft,
            _ => Set::Usual,
        }
    }
    pub fn write(self, a: &mut crate::settings::Settings) {
        match self {
            Set::Usual => a.remove(KEY),
            Set::LibreOffice => a.set(KEY, "libreoffice"),
            Set::Microsoft => a.set(KEY, "microsoft"),
        }
    }
    /// As the preferences say it. Never translated.
    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Set::Usual if l == Lang::Es => "RustyOffice",
            Set::Usual | Set::LibreOffice => "LibreOffice",
            Set::Microsoft => "Microsoft Office",
        }
    }
    /// The ones that are different in a language.
    pub fn offered(l: Lang) -> &'static [Set] {
        if l == Lang::Es { &Set::ALL } else { &[Set::Usual, Set::Microsoft] }
    }
}

/// What has no action of its own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Do {
    Replace,
    /// Heading of this level, or with 0 the normal text.
    Heading(u8),
    RemoveList,
    /// The list of shortcuts.
    Help,
    /// The dialog that changes them.
    Change,
    /// In the user's own: the key does what this one of `COMMON` does, or nothing at all.
    Same(u16),
    Nothing,
    /// Of the cells that were copied, their values.
    Values,
}
/// Where a shortcut works.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum At {
    All,
    Writer,
    Sheet,
    Slides,
    /// Where letters have every format (see `App::has_letters_menu`).
    Letters,
}
use At::*;
#[derive(Clone, Copy)]
struct Entry(At, &'static str, Action, &'static str);
/// The key does something, but another part of the program sees to it.
const ELSEWHERE: Action = Action::Bar(false);

const LEFT: Action = Action::HAlign(0);
const CENTER: Action = Action::HAlign(1);
const RIGHT: Action = Action::HAlign(2);
const JUSTIFY: Action = Action::HAlign(3);
const REPLACE: Action = Action::Keys(Do::Replace);
const SUPER: Action = Action::Letters(letters::Op::Position(1));
const SUB: Action = Action::Letters(letters::Op::Position(-1));
pub(super) const DOUBLE: Action = Action::Letters(letters::Op::DoubleUnderline);
/// Copies and pastes the format without the brush.
pub(super) const COPY_LOOK: Action = Action::Letters(letters::Op::CopyLook);
const PASTE_LOOK: Action = Action::Letters(letters::Op::PasteLook);
const SEARCH: Action = Action::Shared(shared::Cmd::Palette);
const SMALL_CAPS: Action = Action::Letters(letters::Op::SmallCaps);
const fn heading(n: u8) -> Action {
    Action::Keys(Do::Heading(n))
}

/// Those that people bring from other suites: each only where the language leaves its key free,
/// so that none takes a key from LibreOffice's.
const OBJECTS_PANE: Action = Action::ObjectsPane(super::objects_pane::Pane::Toggle);
pub(super) const TABLE: Action = Action::Data(data::DataAction::Tool(data_tools::Tool::Table(0)));
const FLASH: Action = calc_more::order(calc_more::More::FlashFill);
const TABLES: &[Entry] = &[
    Entry(Sheet, "Ctrl+T", TABLE, "Tabla"),
    Entry(Sheet, "Ctrl+L", TABLE, "Tabla"),
    Entry(Sheet, "Ctrl+Alt+T", TABLE, "Tabla"),
    Entry(Sheet, "Ctrl+Alt+E", FLASH, "Relleno rápido"),
    Entry(Sheet, "Mayús+F2", Action::Dialog(Act::Open(Open::Note)), "Nota"),
    Entry(Sheet, "Ctrl+Mayús+F2", Action::Dialog(Act::Open(Open::Thread)), "Comentario"),
    Entry(Sheet, "Mayús+F3", Action::Dialog(Act::Open(Open::FunctionWizard)), "Asistente de funciones"),
    Entry(Sheet, "Ctrl+Mayús+F3", calc_more::order(calc_more::More::Titles), "Crear nombres con los títulos"),
    Entry(Sheet, "Ctrl+Alt+F5", Action::Data(data::DataAction::RefreshAll(false)), "Actualizar todo"),
    Entry(Sheet, "Ctrl+9", Action::Hide(true, true), "Ocultar filas"),
    Entry(All, "Ctrl+Alt+V", Action::PasteValues, "Pegar sin formato"),
    Entry(All, "Ctrl+Mayús+>", Action::Size(1), "Letra más grande"),
    Entry(All, "Ctrl+Mayús+<", Action::Size(-1), "Letra más pequeña"),
    Entry(Writer, "Ctrl+Alt+1", heading(1), "Título 1"),
    Entry(Writer, "Ctrl+Alt+2", heading(2), "Título 2"),
    Entry(Writer, "Ctrl+Alt+3", heading(3), "Título 3"),
    Entry(Writer, "Ctrl+Alt+M", Action::Writer(Extra::Comment), "Comentario"),
    Entry(Writer, "Ctrl+Mayús+E", Action::Writer(Extra::Track), "Control de cambios"),
    Entry(Writer, "Ctrl+Mayús+G", Action::WriterLayout(Am::Tool(Tool::WordCount)), "Contar palabras"),
    Entry(Writer, "Ctrl+Espacio", Action::ClearFormat, "Quitar formato"),
    Entry(Slides, "Ctrl+Espacio", Action::ClearFormat, "Quitar formato"),
    Entry(Writer, "Mayús+Alt+D", Action::Writer(Extra::TextField(2)), "Fecha"),
    Entry(Writer, "Mayús+Alt+X", Action::WriterLayout(Am::IndexEntry), "Marcar entrada"),
    Entry(Slides, "Ctrl+G", Action::Impress(Im::Group), "Agrupar"),
    Entry(Slides, "Mayús+F9", object(OpO::Snap(SnapCmd::Grid)), "Rejilla"),
    Entry(Slides, "Alt+F9", object(OpO::Snap(SnapCmd::Guides)), "Guías"),
];

/// Spanish as this program has always had it, plus what was missing.
const SPANISH: &[Entry] = &[
    Entry(All, "Ctrl+S", Action::Save, "Guardar"),
    Entry(All, "Ctrl+G", Action::Save, "Guardar"),
    Entry(All, "Ctrl+L", REPLACE, "Reemplazar"),
    Entry(All, "Ctrl+H", REPLACE, "Reemplazar"),
    Entry(All, "Ctrl+N", Action::Bold, "Negrita"),
    Entry(All, "Ctrl+B", Action::Bold, "Negrita"),
    Entry(All, "Ctrl+K", Action::Italic, "Cursiva"),
    Entry(All, "Ctrl+I", Action::Italic, "Cursiva"),
    Entry(All, "Ctrl+U", Action::Underline, "Subrayado"),
    Entry(Writer, "Ctrl+Mayús+L", LEFT, "Alinear a la izquierda"),
    Entry(Slides, "Ctrl+Mayús+L", LEFT, "Alinear a la izquierda"),
    Entry(All, "Ctrl+T", CENTER, "Centrar"),
    Entry(All, "Ctrl+E", CENTER, "Centrar"),
    Entry(Writer, "Ctrl+1", heading(1), "Título 1"),
    Entry(Writer, "Ctrl+2", heading(2), "Título 2"),
    Entry(Writer, "Ctrl+3", heading(3), "Título 3"),
    Entry(Writer, "Ctrl+4", heading(4), "Título 4"),
];
/// Spanish as LibreOffice has it.
const SPANISH_LIBREOFFICE: &[Entry] = &[
    Entry(All, "Ctrl+U", Action::NewCustom, "Nuevo"),
    Entry(All, "Ctrl+A", Action::Open, "Abrir"),
    Entry(All, "Ctrl+G", Action::Save, "Guardar"),
    Entry(All, "Ctrl+B", Action::Find, "Buscar"),
    Entry(All, "Ctrl+Alt+B", REPLACE, "Reemplazar"),
    Entry(All, "Ctrl+E", Action::All, "Seleccionar todo"),
    Entry(All, "Ctrl+N", Action::Bold, "Negrita"),
    Entry(All, "Ctrl+K", Action::Italic, "Cursiva"),
    Entry(All, "Ctrl+S", Action::Underline, "Subrayado"),
    Entry(All, "Ctrl+L", LEFT, "Alinear a la izquierda"),
    Entry(All, "Ctrl+T", CENTER, "Centrar"),
];
const FRENCH: &[Entry] = &[Entry(All, "Ctrl+G", Action::Bold, "Negrita")];
const GERMAN: &[Entry] = &[
    Entry(All, "Ctrl+Mayús+F", Action::Bold, "Negrita"),
    Entry(All, "Ctrl+Mayús+K", Action::Italic, "Cursiva"),
    Entry(All, "Ctrl+Mayús+U", Action::Underline, "Subrayado"),
    Entry(All, "Ctrl+Alt+F", REPLACE, "Reemplazar"),
    Entry(Writer, "Ctrl+B", JUSTIFY, "Justificar"),
    Entry(Slides, "Ctrl+B", JUSTIFY, "Justificar"),
    Entry(Letters, "Ctrl+H", SUPER, "Superíndice"),
    Entry(Letters, "Ctrl+T", SUB, "Subíndice"),
    Entry(All, "Ctrl+8", Action::Size(-1), "Letra más pequeña"),
    Entry(All, "Ctrl+9", Action::Size(1), "Letra más grande"),
];
/// The ones LibreOffice has in English, which the other languages share.
const ENGLISH: &[Entry] = &[
    Entry(All, "Ctrl+N", Action::NewCustom, "Nuevo"),
    Entry(All, "Ctrl+S", Action::Save, "Guardar"),
    Entry(All, "Ctrl+H", REPLACE, "Reemplazar"),
    Entry(All, "Ctrl+B", Action::Bold, "Negrita"),
    Entry(All, "Ctrl+I", Action::Italic, "Cursiva"),
    Entry(All, "Ctrl+U", Action::Underline, "Subrayado"),
    Entry(Writer, "Ctrl+K", Action::Writer(Extra::Link), "Hipervínculo"),
    Entry(Sheet, "Ctrl+K", Action::Dialog(Act::Open(Open::Link)), "Hipervínculo"),
    Entry(Slides, "Ctrl+K", Action::Herr(tools::Hr::Link), "Hipervínculo"),
    Entry(All, "Ctrl+L", LEFT, "Alinear a la izquierda"),
    Entry(All, "Ctrl+E", CENTER, "Centrar"),
];
/// LibreOffice's in every language, but not where ours are kept.
const LIBREOFFICE: &[Entry] = &[
    Entry(Writer, "Ctrl+0", heading(0), "Texto normal"),
    Entry(Writer, "Ctrl+1", heading(1), "Título 1"),
    Entry(Writer, "Ctrl+2", heading(2), "Título 2"),
    Entry(Writer, "Ctrl+3", heading(3), "Título 3"),
    Entry(Writer, "Ctrl+4", heading(4), "Título 4"),
    Entry(Writer, "Ctrl+5", heading(5), "Título 5"),
];
const COMMON: &[Entry] = &[
    Entry(Writer, "Ctrl+Mayús+A", Action::WriterLayout(Am::Direction(false)), "De izquierda a derecha"),
    Entry(Writer, "Ctrl+Mayús+D", Action::WriterLayout(Am::Direction(true)), "De derecha a izquierda"),
    Entry(All, "Ctrl+Mayús+N", Action::NewCustom, "Nuevo"),
    Entry(All, "Ctrl+O", Action::Open, "Abrir"),
    Entry(All, "Ctrl+Mayús+S", Action::SaveAs, "Guardar como"),
    Entry(All, "Ctrl+P", Action::Print, "Imprimir"),
    Entry(All, "Ctrl+W", ELSEWHERE, "Cerrar"),
    Entry(All, "Ctrl+Q", ELSEWHERE, "Salir"),
    Entry(All, "Ctrl+Tab", ELSEWHERE, "Pestaña siguiente"),
    Entry(All, "Ctrl+Z", Action::Undo, "Deshacer"),
    Entry(All, "Ctrl+Y", Action::Redo, "Rehacer"),
    Entry(All, "Ctrl+Mayús+Z", Action::Redo, "Rehacer"),
    Entry(All, "Ctrl+Mayús+Y", Action::Shared(shared::Cmd::Repeat), "Repetir la última orden"),
    Entry(All, "F1", Action::Help(help::Ay::Guide), "Guía de uso"),
    Entry(All, "Mayús+Esc", Action::Shared(shared::Cmd::Palette), "Buscar una orden"),
    Entry(All, "Ctrl+X", Action::Cut, "Cortar"),
    Entry(All, "Ctrl+C", Action::Copy, "Copiar"),
    Entry(All, "Ctrl+V", Action::Paste, "Pegar"),
    Entry(All, "Ctrl+Mayús+V", Action::PasteValues, "Pegar sin formato"),
    Entry(All, "Ctrl+A", Action::All, "Seleccionar todo"),
    Entry(All, "Ctrl+F", Action::Find, "Buscar"),
    Entry(Writer, "F3", habit(Habit::ExpandText), "Poner el texto automático"),
    Entry(All, "F3", ELSEWHERE, "Buscar siguiente"),
    Entry(All, "Ctrl+Mayús+F", habit(Habit::FindAgain), "Repetir la búsqueda"),
    Entry(All, "Ctrl+Mayús+Alt+V", Action::PasteValues, "Pegar sin formato"),
    Entry(All, "Ctrl+Mayús+O", Action::Print, "Imprimir"),
    Entry(All, "Mayús+F7", Action::Spell(spelling::Oo::Activate), "Revisar al escribir"),
    Entry(All, "Alt+F12", Action::Common(common::Op::Preferences), "Preferencias"),
    Entry(All, "Ctrl++", ELSEWHERE, "Ampliar"),
    Entry(All, "Ctrl+-", ELSEWHERE, "Reducir"),
    Entry(All, "Ctrl+0", ELSEWHERE, "Tamaño real"),
    Entry(Slides, "Ctrl+Mayús+G", Action::Impress(Im::Group), "Agrupar"),
    Entry(Slides, "Ctrl+Mayús+Alt+G", Action::Impress(Im::Ungroup), "Desagrupar"),
    Entry(All, "Ctrl+Mayús+J", Action::Shared(shared::Cmd::FullScreen), "Pantalla completa"),
    Entry(All, "F7", ELSEWHERE, "Revisar la ortografía"),
    Entry(All, "F10", ELSEWHERE, "Abrir los menús"),
    Entry(All, "F6", ELSEWHERE, "Pasar de las barras al documento"),
    // Letters.
    Entry(All, "Ctrl+5", Action::Strike, "Tachado"),
    Entry(Writer, "Ctrl+D", DOUBLE, "Subrayado doble"),
    Entry(Letters, "Ctrl+Mayús+P", SUPER, "Superíndice"),
    Entry(Letters, "Ctrl+Mayús+B", SUB, "Subíndice"),
    Entry(Sheet, "Ctrl+Mayús+P", SUPER, "Superíndice"),
    Entry(Sheet, "Ctrl+Mayús+B", SUB, "Subíndice"),
    Entry(Letters, "Ctrl+Mayús+K", SMALL_CAPS, "Versalitas"),
    Entry(Letters, "Mayús+F3", Action::Letters(letters::Op::Case(None)), "Cambiar mayúsculas y minúsculas"),
    // In sheets these two are for formulas.
    Entry(Writer, "Ctrl+[", Action::Size(-1), "Letra más pequeña"),
    Entry(Writer, "Ctrl+]", Action::Size(1), "Letra más grande"),
    Entry(Slides, "Ctrl+[", Action::Size(-1), "Letra más pequeña"),
    Entry(Slides, "Ctrl+]", Action::Size(1), "Letra más grande"),
    Entry(Writer, "Ctrl+M", Action::ClearFormat, "Quitar formato"),
    Entry(Sheet, "Ctrl+M", Action::ClearFormat, "Quitar formato"),
    Entry(All, "Ctrl+Mayús+M", Action::ClearFormat, "Quitar formato"),
    // Paragraphs.
    Entry(All, "Ctrl+R", RIGHT, "Alinear a la derecha"),
    Entry(Writer, "Ctrl+J", JUSTIFY, "Justificar"),
    Entry(Slides, "Ctrl+J", JUSTIFY, "Justificar"),
    Entry(Writer, "Ctrl+F12", Action::Dialog(Act::Open(Open::NewTable)), "Insertar tabla"),
    Entry(Writer, "F12", Action::ListText(true), "Lista numerada"),
    Entry(Writer, "Mayús+F12", Action::ListText(false), "Lista con viñetas"),
    Entry(Writer, "Ctrl+Mayús+F12", Action::Keys(Do::RemoveList), "Sin lista"),
    Entry(Slides, "F12", Action::ListText(true), "Lista numerada"),
    Entry(Slides, "Mayús+F12", Action::ListText(false), "Lista con viñetas"),
    // Text documents.
    Entry(Writer, "F2", Action::WriterLayout(Am::TableFormula), "Fórmula"),
    Entry(Writer, "Ctrl+F2", habit(Habit::Fields), "Campos"),
    Entry(Writer, "F4", habit(Habit::ObjectSize), "Tamaño del objeto"),
    Entry(Writer, "Mayús+F4", habit(Habit::NextObject), "Elegir el objeto siguiente"),
    Entry(Writer, "F8", habit(Habit::Extend), "Ampliar la selección con las flechas"),
    Entry(Writer, "Mayús+F11", Action::WriterLayout(Am::NewStyle), "Nuevo estilo desde la selección"),
    Entry(Writer, "Ctrl+Mayús+F11", Action::WriterLayout(Am::Tool(Tool::UpdateStyle)), "Actualizar desde la selección"),
    Entry(Writer, "Mayús+Alt+P", Action::WriterLayout(Am::PageFormat), "Formato de página"),
    Entry(Writer, "Ctrl+Mayús+F5", Action::WriterLayout(Am::Tool(Tool::GoToPage)), "Ir a la página"),
    Entry(Writer, "Alt+AvPág", habit(Habit::Page(true)), "Página siguiente"),
    Entry(Writer, "Alt+RePág", habit(Habit::Page(false)), "Página anterior"),
    Entry(Writer, "Ctrl+RePág", habit(Habit::PageEdge(false)), "Ir al encabezado"),
    Entry(Writer, "Ctrl+AvPág", habit(Habit::PageEdge(true)), "Ir al pie de página"),
    Entry(Writer, "Ctrl+Mayús+Supr", habit(Habit::DeleteSentence(false)), "Borrar hasta el final de la frase"),
    Entry(Writer, "Ctrl+Mayús+Retroceso", habit(Habit::DeleteSentence(true)), "Borrar hasta el principio de la frase"),
    Entry(Writer, "Alt+X", habit(Habit::CodeOfCharacter), "Cambiar un código por su carácter"),
    Entry(Writer, "Ctrl+Alt+Espacio", Action::Shared(shared::Cmd::Aloud(shared::aloud::AloudOp::Read)), "Leer en voz alta"),
    Entry(Writer, "Mayús+Alt+Espacio", habit(Habit::Character(0)), "Espacio estrecho que no se parte"),
    Entry(Writer, "Ctrl+/", habit(Habit::Character(1)), "Permitir un salto de línea aquí"),
    Entry(Writer, "Mayús+Alt+Arriba", Action::WriterLayout(Am::Tool(Tool::Move(true))), "Subir el párrafo"),
    Entry(Writer, "Mayús+Alt+Abajo", Action::WriterLayout(Am::Tool(Tool::Move(false))), "Bajar el párrafo"),
    Entry(Writer, "Ctrl+F10", Action::WriterLayout(Am::Marks), "Marcas de formato"),
    Entry(Writer, "Ctrl+Mayús+R", Action::WriterLayout(Am::Rulers), "Reglas"),
    Entry(Writer, "F5", Action::WriterLayout(Am::Navigator), "Navegador"),
    Entry(Writer, "Mayús+F5", habit(Habit::LastChange), "Ir al último cambio"),
    Entry(Writer, "Insertar", habit(Habit::Overtype), "Escribir encima de lo que hay"),
    Entry(Writer, "F11", Action::WriterLayout(Am::Styles), "Estilos"),
    Entry(Writer, "F9", Action::WriterLayout(Am::UpdateAll), "Actualizar índices y referencias"),
    Entry(Writer, "Alt+F9", Action::WriterLayout(Am::AllCodes), "Códigos de los campos"),
    Entry(Writer, "Mayús+F9", Action::WriterLayout(Am::FieldCode), "Código del campo"),
    Entry(Writer, "Ctrl+F3", Action::WriterLayout(Am::AutoText), "Texto automático"),
    Entry(Writer, "Ctrl+F7", ELSEWHERE, "Sinónimos"),
    Entry(Slides, "Ctrl+F7", ELSEWHERE, "Sinónimos"),
    Entry(Writer, "Ctrl+Alt+K", Action::Writer(Extra::Link), "Hipervínculo"),
    Entry(Writer, "Ctrl+Alt+C", Action::Writer(Extra::Comment), "Comentario"),
    Entry(Writer, "Ctrl+Alt+F", Action::Writer(Extra::Note(false)), "Nota al pie"),
    Entry(Writer, "Ctrl+Alt+D", Action::Writer(Extra::Note(true)), "Nota al final"),
    Entry(Writer, "Ctrl+Mayús+C", Action::Writer(Extra::Track), "Control de cambios"),
    Entry(Sheet, "Ctrl+Mayús+C", super::calc_changes::order(super::calc_changes::Op::Record), "Control de cambios"),
    Entry(Writer, "Ctrl+Alt+Arriba", Action::WriterLayout(Am::Tool(Tool::Move(true))), "Subir el párrafo"),
    Entry(Writer, "Ctrl+Alt+Abajo", Action::WriterLayout(Am::Tool(Tool::Move(false))), "Bajar el párrafo"),
    Entry(Writer, "Ctrl+G", Action::WriterLayout(Am::Tool(Tool::GoToPage)), "Ir a la página"),
    Entry(Writer, "Mayús+Intro", ELSEWHERE, "Salto de línea"),
    Entry(Writer, "Ctrl+Intro", Action::PageBreak, "Salto de página"),
    Entry(Writer, "Ctrl+Mayús+Intro", Action::Writer(Extra::ColumnBreak), "Salto de columna"),
    Entry(Writer, "Alt+=", ELSEWHERE, "Ecuación"),
    // Sheets.
    Entry(Sheet, "Ctrl+1", Action::Dialog(Act::Open(Open::Format)), "Formato de celdas"),
    Entry(Sheet, "Ctrl+Mayús+L", Action::Filter, "Filtro"),
    Entry(Sheet, "Ctrl+D", calc_cells::order(CellsOp::Fill(Side::Down)), "Rellenar hacia abajo"),
    Entry(Sheet, "Ctrl+J", calc_cells::order(CellsOp::Fill(Side::Right)), "Rellenar hacia la derecha"),
    Entry(Sheet, "Ctrl+;", ELSEWHERE, "Fecha de hoy"),
    Entry(Sheet, "Ctrl+Mayús+;", ELSEWHERE, "Hora de ahora"),
    Entry(Sheet, "Ctrl+Mayús++", ELSEWHERE, "Insertar celdas"),
    Entry(Sheet, "Ctrl+Mayús+-", ELSEWHERE, "Eliminar celdas"),
    Entry(Sheet, "Ctrl+Mayús+1", ELSEWHERE, "Formato de número"),
    Entry(Sheet, "Ctrl+Mayús+2", ELSEWHERE, "Formato científico"),
    Entry(Sheet, "Ctrl+Mayús+3", ELSEWHERE, "Formato de fecha"),
    Entry(Sheet, "Ctrl+Mayús+4", ELSEWHERE, "Formato de moneda"),
    Entry(Sheet, "Ctrl+Mayús+5", ELSEWHERE, "Formato de porcentaje"),
    Entry(Sheet, "Ctrl+Mayús+6", ELSEWHERE, "Formato general"),
    Entry(Sheet, "Ctrl+Espacio", ELSEWHERE, "Seleccionar la columna"),
    Entry(Sheet, "Mayús+Espacio", ELSEWHERE, "Seleccionar la fila"),
    Entry(Sheet, "Ctrl+*", ELSEWHERE, "Seleccionar los datos de alrededor"),
    Entry(Sheet, "Ctrl+`", calc_cells::order(CellsOp::Formulas), "Mostrar las fórmulas"),
    Entry(Sheet, "Ctrl+F8", ELSEWHERE, "Destacar valores"),
    Entry(Sheet, "F9", ELSEWHERE, "Volver a calcular"),
    Entry(Sheet, "Mayús+F9", ELSEWHERE, "Rastrear precedentes"),
    Entry(Sheet, "Mayús+F5", ELSEWHERE, "Rastrear dependientes"),
    Entry(Sheet, "Alt+=", ELSEWHERE, "Sumar"),
    Entry(Sheet, "Alt+Abajo", ELSEWHERE, "Desplegar la lista de la celda"),
    Entry(Sheet, "F5", ELSEWHERE, "Cuadro de nombre"),
    Entry(Sheet, "F2", ELSEWHERE, "Editar la celda"),
    Entry(Sheet, "Ctrl+Mayús+Intro", ELSEWHERE, "Fórmula matricial en las celdas elegidas"),
    Entry(Sheet, "F4", ELSEWHERE, "Fijar la referencia ($)"),
    Entry(Sheet, "Ctrl+F2", ELSEWHERE, "Asistente de funciones"),
    Entry(Sheet, "Ctrl+F3", ELSEWHERE, "Nombres"),
    Entry(Sheet, "Ctrl+Alt+K", Action::Dialog(Act::Open(Open::Link)), "Hipervínculo"),
    Entry(Sheet, "Ctrl+Alt+C", Action::Dialog(Act::Open(Open::Thread)), "Comentario"),
    Entry(Sheet, "Mayús+F11", Action::NewSheet, "Insertar hoja"),
    // As in Excel.
    Entry(Sheet, "Alt+F1", Action::Chart(0), "Insertar gráfico"),
    Entry(Sheet, "Ctrl+AvPág", ELSEWHERE, "Hoja siguiente"),
    Entry(Sheet, "Fin", habit(Habit::LastColumn(false)), "Última columna con datos"),
    Entry(Sheet, "Mayús+Fin", habit(Habit::LastColumn(true)), "Seleccionar hasta la última columna con datos"),
    Entry(Sheet, "Ctrl+Retroceso", habit(Habit::ShowCell), "Volver a la celda elegida"),
    Entry(Sheet, "Mayús+Retroceso", habit(Habit::OneCell), "Dejar elegida una sola celda"),
    Entry(Sheet, "F8", habit(Habit::Extend), "Ampliar la selección con las flechas"),
    Entry(Sheet, "Ctrl+[", habit(Habit::Precedents(true)), "Ir a las celdas que usa la fórmula"),
    Entry(Sheet, "Ctrl+]", habit(Habit::Precedents(false)), "Ir a las fórmulas que usan la celda"),
    Entry(Sheet, "Ctrl+/", habit(Habit::WholeArray), "Seleccionar la fórmula matricial"),
    Entry(Sheet, "Ctrl+'", habit(Habit::CopyAbove), "Copiar la fórmula de arriba"),
    Entry(Sheet, "Ctrl+Mayús+T", Action::Dialog(Act::Name(super::dialog::names::Cmd::Rect)), "Cuadro de nombre"),
    Entry(Sheet, "Ctrl+Mayús+F2", habit(Habit::InputLine), "Editar en la barra de fórmulas"),
    Entry(Sheet, "F11", habit(Habit::Styles), "Estilos"),
    Entry(Sheet, "F12", habit(Habit::Group(true)), "Agrupar"),
    Entry(Sheet, "Ctrl+F12", habit(Habit::Group(false)), "Desagrupar"),
    Entry(Sheet, "Alt+AvPág", habit(Habit::Sideways(true)), "Una pantalla a la derecha"),
    Entry(Sheet, "Alt+RePág", habit(Habit::Sideways(false)), "Una pantalla a la izquierda"),
    // Slides.
    Entry(Slides, "Ctrl+Mayús++", habit(Habit::Front(true)), "Traer al frente"),
    Entry(Slides, "Ctrl+Mayús+-", habit(Habit::Front(false)), "Enviar al fondo"),
    Entry(Slides, "Ctrl+Mayús+Espacio", habit(Habit::Character(2)), "Espacio que no se parte"),
    Entry(Slides, "Mayús+Alt+RePág", object(OpO::Deck(DeckCmd::MoveOne(true))), "Subir la diapositiva"),
    Entry(Slides, "Mayús+Alt+AvPág", object(OpO::Deck(DeckCmd::MoveOne(false))), "Bajar la diapositiva"),
    Entry(Slides, "Mayús+Alt+Inicio", object(OpO::Deck(DeckCmd::MoveTo(true))), "Mover la diapositiva al principio"),
    Entry(Slides, "Mayús+Alt+Fin", object(OpO::Deck(DeckCmd::MoveTo(false))), "Mover la diapositiva al final"),
    Entry(Slides, "Ctrl+Mayús+R", Action::Impress(Im::Drawing(OpD::Tool(DrawCmd::Rulers))), "Reglas"),
    Entry(Slides, "Ctrl+F5", object(OpO::Object(ObjectCmd::Properties)), "Panel de propiedades"),
    Entry(Writer, "Alt+F10", OBJECTS_PANE, "Panel de objetos"),
    Entry(Sheet, "Alt+F10", OBJECTS_PANE, "Panel de objetos"),
    Entry(Slides, "Alt+F10", object(OpO::Object(ObjectCmd::Pane)), "Panel de objetos"),
    Entry(Slides, "Alt+=", ELSEWHERE, "Ecuación"),
    Entry(Slides, "Ctrl+M", ELSEWHERE, "Diapositiva nueva"),
    Entry(Slides, "Ctrl+D", ELSEWHERE, "Duplicar"),
    Entry(Slides, "F4", ELSEWHERE, "Posición y tamaño"),
    Entry(Slides, "F8", ELSEWHERE, "Editar puntos"),
    Entry(Slides, "F3", ELSEWHERE, "Entrar en el grupo"),
    Entry(Slides, "Ctrl+F3", ELSEWHERE, "Salir del grupo"),
    Entry(Slides, "Ctrl+Mayús+RePág", ELSEWHERE, "Adelante un puesto"),
    Entry(Slides, "Ctrl+Mayús+AvPág", ELSEWHERE, "Atrás un puesto"),
    Entry(Slides, "Ctrl+Alt+C", ELSEWHERE, "Comentario"),
    Entry(Slides, "Ctrl+Alt+K", Action::Herr(tools::Hr::Link), "Hipervínculo"),
    Entry(Slides, "F5", ELSEWHERE, "Presentar"),
    Entry(Slides, "Mayús+F5", ELSEWHERE, "Presentar desde esta diapositiva"),
];

/// Microsoft Office's in every language, where they are not LibreOffice's.
const MICROSOFT: &[Entry] = &[
    Entry(All, "F12", Action::SaveAs, "Guardar como"),
    Entry(All, "Mayús+F12", Action::Save, "Guardar"),
    Entry(All, "Ctrl+F12", Action::Open, "Abrir"),
    Entry(All, "Ctrl+Mayús+F12", Action::Print, "Imprimir"),
    Entry(All, "Ctrl+F2", Action::Print, "Imprimir"),
    Entry(All, "Alt+Q", SEARCH, "Buscar una orden"),
    Entry(Letters, "Ctrl+Mayús+C", COPY_LOOK, "Copiar formato"),
    Entry(Letters, "Ctrl+Mayús+V", PASTE_LOOK, "Pegar formato"),
    Entry(Letters, "Mayús+F7", Action::WriterLayout(Am::Thesaurus), "Sinónimos"),
    Entry(Sheet, "Ctrl+Mayús+V", Action::Keys(Do::Values), "Solo valores"),
    Entry(Writer, "Ctrl+Mayús+8", Action::WriterLayout(Am::Marks), "Marcas de formato"),
    // What LibreOffice does with these would change something, and there they do nothing.
    Entry(Sheet, "Ctrl+Mayús+C", Action::Keys(Do::Nothing), ""),
    Entry(Sheet, "Ctrl+M", Action::Keys(Do::Nothing), ""),
    Entry(Sheet, "Ctrl+Mayús+M", Action::Keys(Do::Nothing), ""),
    Entry(Writer, "Ctrl+3", Action::Keys(Do::Nothing), ""),
    Entry(Writer, "Ctrl+4", Action::Keys(Do::Nothing), ""),
    Entry(Writer, "Ctrl+Mayús+F11", Action::Keys(Do::Nothing), ""),
    Entry(Writer, "Insertar", Action::Keys(Do::Nothing), ""),
    Entry(Writer, "Ctrl+1", Action::LineRule(0), "Interlineado sencillo"),
    Entry(Writer, "Ctrl+2", Action::LineRule(3), "Interlineado doble"),
    Entry(Writer, "Ctrl+5", Action::LineRule(2), "Interlineado de 1,5"),
    Entry(Writer, "Ctrl+0", ELSEWHERE, "Tamaño real"),
    Entry(Writer, "Ctrl+Mayús+A", Action::Letters(letters::Op::Caps), "Mayúsculas"),
    Entry(Slides, "Ctrl+Mayús+G", Action::Impress(Im::Ungroup), "Desagrupar"),
    Entry(Slides, "Ctrl+Mayús+M", ELSEWHERE, "Diapositiva nueva"),
    Entry(Writer, "F4", Action::Shared(shared::Cmd::Repeat), "Repetir la última orden"),
    Entry(Slides, "F4", Action::Shared(shared::Cmd::Repeat), "Repetir la última orden"),
    Entry(Writer, "F5", Action::WriterLayout(Am::Tool(Tool::GoToPage)), "Ir a la página"),
    Entry(Writer, "Ctrl+Mayús+N", heading(0), "Texto normal"),
    Entry(Writer, "Ctrl+Mayús+D", DOUBLE, "Subrayado doble"),
    Entry(Letters, "Ctrl+=", SUB, "Subíndice"),
    Entry(Letters, "Ctrl+Mayús++", SUPER, "Superíndice"),
    Entry(Sheet, "F11", Action::Chart(0), "Insertar gráfico"),
    Entry(Sheet, "Ctrl+9", Action::Hide(true, true), "Ocultar filas"),
    Entry(Sheet, "Ctrl+0", Action::Hide(false, true), "Ocultar columnas"),
    Entry(Sheet, "Ctrl+2", Action::Bold, "Negrita"),
    Entry(Sheet, "Ctrl+3", Action::Italic, "Cursiva"),
    Entry(Sheet, "Ctrl+4", Action::Underline, "Subrayado"),
    // See `format_key`.
    Entry(Sheet, "Ctrl+Mayús+2", ELSEWHERE, "Formato de hora"),
    Entry(Sheet, "Ctrl+Mayús+6", ELSEWHERE, "Formato científico"),
    Entry(Sheet, "Ctrl+Mayús+-", ELSEWHERE, "Sin bordes"),
];
/// With the ribbon, whatever the shortcuts are: its box to search is where Office has it.
const RIBBON: &[Entry] = &[Entry(All, "Alt+Q", SEARCH, "Buscar una orden")];
/// And where the letters are those of its languages other than Spanish.
const MICROSOFT_ENGLISH: &[Entry] = &[
    Entry(Writer, "Ctrl+D", Action::Letters(letters::Op::Dialog), "Carácter"),
    Entry(Writer, "Ctrl+M", Action::Indent(1), "Aumentar la sangría"),
    Entry(Writer, "Ctrl+Mayús+M", Action::Indent(-1), "Reducir la sangría"),
    Entry(Writer, "Ctrl+Mayús+L", Action::ListText(false), "Lista con viñetas"),
    Entry(Sheet, "Ctrl+R", calc_cells::order(CellsOp::Fill(Side::Right)), "Rellenar hacia la derecha"),
    Entry(Sheet, "Ctrl+J", Action::Keys(Do::Nothing), ""),
    Entry(Sheet, "Ctrl+L", TABLE, "Tabla"),
    Entry(Sheet, "Ctrl+E", FLASH, "Relleno rápido"),
    Entry(Slides, "Ctrl+T", Action::Letters(letters::Op::Dialog), "Carácter"),
    // Without this it would leave the program.
    Entry(Writer, "Ctrl+Q", Action::Keys(Do::Nothing), ""),
    Entry(Sheet, "Ctrl+Q", Action::Keys(Do::Nothing), ""),
    Entry(All, "Ctrl+Mayús+B", Action::Bold, "Negrita"),
    Entry(Letters, "Ctrl+Mayús+F", Action::Letters(letters::Op::Dialog), "Carácter"),
    Entry(Letters, "Ctrl+Mayús+P", Action::Letters(letters::Op::Dialog), "Carácter"),
    Entry(Sheet, "Ctrl+Mayús+F", Action::Dialog(Act::Open(Open::Format)), "Formato de celdas"),
    Entry(Sheet, "Ctrl+Mayús+P", Action::Dialog(Act::Open(Open::Format)), "Formato de celdas"),
];
/// Spanish as Microsoft Office has it.
const SPANISH_MICROSOFT: &[Entry] = &[
    Entry(All, "Ctrl+U", Action::NewCustom, "Nuevo"),
    Entry(All, "Ctrl+A", Action::Open, "Abrir"),
    Entry(All, "Ctrl+G", Action::Save, "Guardar"),
    Entry(All, "Ctrl+B", Action::Find, "Buscar"),
    Entry(All, "Ctrl+L", REPLACE, "Reemplazar"),
    Entry(All, "Ctrl+E", Action::All, "Seleccionar todo"),
    Entry(All, "Ctrl+N", Action::Bold, "Negrita"),
    Entry(All, "Ctrl+K", Action::Italic, "Cursiva"),
    Entry(All, "Ctrl+S", Action::Underline, "Subrayado"),
    Entry(Writer, "Ctrl+Alt+O", Action::Writer(Extra::Note(false)), "Nota al pie"),
    Entry(Writer, "Ctrl+Alt+L", Action::Writer(Extra::Note(true)), "Nota al final"),
    Entry(Writer, "Ctrl+Q", LEFT, "Alinear a la izquierda"),
    Entry(Slides, "Ctrl+Q", LEFT, "Alinear a la izquierda"),
    Entry(Writer, "Ctrl+T", CENTER, "Centrar"),
    Entry(Slides, "Ctrl+T", CENTER, "Centrar"),
    Entry(Writer, "Ctrl+D", RIGHT, "Alinear a la derecha"),
    Entry(Writer, "Ctrl+I", Action::WriterLayout(Am::Tool(Tool::GoToPage)), "Ir a la página"),
    Entry(Writer, "Ctrl+M", Action::Letters(letters::Op::Dialog), "Carácter"),
    Entry(Sheet, "Ctrl+T", TABLE, "Tabla"),
    Entry(Sheet, "Ctrl+J", calc_cells::order(CellsOp::Fill(Side::Down)), "Rellenar hacia abajo"),
    Entry(Sheet, "Ctrl+D", calc_cells::order(CellsOp::Fill(Side::Right)), "Rellenar hacia la derecha"),
    Entry(Writer, "Ctrl+Mayús+L", Action::ListText(false), "Lista con viñetas"),
    Entry(Writer, "Ctrl+Mayús+M", Action::Indent(-1), "Reducir la sangría"),
    Entry(Sheet, "Ctrl+Q", Action::Keys(Do::Nothing), ""),
    Entry(All, "Ctrl+Mayús+B", Action::Keys(Do::Nothing), ""),
    Entry(Letters, "Ctrl+Mayús+F", Action::Letters(letters::Op::Dialog), "Carácter"),
    Entry(Letters, "Ctrl+Mayús+P", Action::Letters(letters::Op::Dialog), "Carácter"),
    Entry(Sheet, "Ctrl+Mayús+F", Action::Dialog(Act::Open(Open::Format)), "Formato de celdas"),
    Entry(Sheet, "Ctrl+Mayús+P", Action::Dialog(Act::Open(Open::Format)), "Formato de celdas"),
    // The one of the other languages, that here has nothing else to do.
    Entry(Sheet, "Ctrl+R", calc_cells::order(CellsOp::Fill(Side::Right)), "Rellenar hacia la derecha"),
];

/// The tables of a language, first the one that wins.
fn lists(l: Lang, set: Set) -> [&'static [Entry]; 6] {
    let own: [&'static [Entry]; 3] = match (l, set) {
        (Lang::Es, Set::Microsoft) => return [MICROSOFT, SPANISH_MICROSOFT, SPANISH, &[], &[], COMMON],
        (Lang::Es, Set::LibreOffice) => [SPANISH_LIBREOFFICE, LIBREOFFICE, &[]],
        (Lang::Es, _) => [SPANISH, &[], &[]],
        (Lang::Fr, _) => [FRENCH, ENGLISH, LIBREOFFICE],
        (Lang::De, _) => [GERMAN, ENGLISH, LIBREOFFICE],
        _ => [ENGLISH, LIBREOFFICE, &[]],
    };
    let [a, b, c] = own;
    match set {
        // The letters that French and German have of their own come first.
        Set::Microsoft if matches!(l, Lang::Fr | Lang::De) => [MICROSOFT, a, MICROSOFT_ENGLISH, b, c, COMMON],
        Set::Microsoft => [MICROSOFT, MICROSOFT_ENGLISH, a, b, c, COMMON],
        _ => [a, b, c, &[], &[], COMMON],
    }
}
/// Every combination that does something in some program, with any of the sets, as it is shown.
#[cfg(test)]
pub(super) fn all_shown() -> Vec<String> {
    let l = crate::lang::lang();
    let of_tables = Set::ALL.into_iter().flat_map(|b| with_tables(lists(l, b))).chain(RIBBON).map(|e| e.1);
    of_tables.chain(SAME.iter().map(|x| x.1)).map(|k| crate::lang::shortcut(k).into_owned()).collect()
}
/// Whether both work in some place.
fn meet(a: At, b: At) -> bool {
    a == b || a == All || b == All || matches!((a, b), (Letters, Writer | Slides) | (Writer | Slides, Letters))
}
/// Those of a language and, after them, the ones of tables whose keys it does not use anywhere.
fn with_tables(v: [&'static [Entry]; 6]) -> impl Iterator<Item = &'static Entry> {
    let free = move |e: &&Entry| !v.iter().any(|t| t.iter().any(|x| x.1 == e.1 && meet(x.0, e.0)));
    v.into_iter().flatten().chain(TABLES.iter().filter(free))
}
/// Keys that are not a character, and the space, as they are written.
const NAMES: [(Key, &str); 27] = [
    (Key::Char(' '), "Espacio"),
    (Key::Enter, "Intro"),
    (Key::Tab, "Tab"),
    (Key::Esc, "Esc"),
    (Key::PageDown, "AvPág"),
    (Key::PageUp, "RePág"),
    (Key::Up, "Arriba"),
    (Key::Down, "Abajo"),
    (Key::Left, "Izquierda"),
    (Key::Right, "Derecha"),
    (Key::Home, "Inicio"),
    (Key::End, "Fin"),
    (Key::Delete, "Supr"),
    (Key::Backspace, "Retroceso"),
    (Key::Insert, "Insertar"),
    (Key::F1, "F1"),
    (Key::F2, "F2"),
    (Key::F3, "F3"),
    (Key::F4, "F4"),
    (Key::F5, "F5"),
    (Key::F6, "F6"),
    (Key::F7, "F7"),
    (Key::F8, "F8"),
    (Key::F9, "F9"),
    (Key::F10, "F10"),
    (Key::F11, "F11"),
    (Key::F12, "F12"),
];
/// The key and the modifiers of a combination, as the tables write it.
pub(super) fn parse(s: &str) -> Option<(Key, Mods)> {
    // The last one can be `+` itself.
    let cut = s.char_indices().next_back().and_then(|(i, _)| s[..i].rfind('+')).map_or(0, |i| i + 1);
    let mut m = Mods::default();
    for p in s[..cut].split_terminator('+') {
        match p {
            "Ctrl" => m.ctrl = true,
            "Mayús" => m.shift = true,
            "Alt" => m.alt = true,
            _ => return None,
        }
    }
    let key = &s[cut..];
    let mut c = key.chars();
    let k = match (c.next()?, c.next()) {
        (c, None) => Key::Char(lower(c)),
        _ => NAMES.iter().find(|n| n.1 == key)?.0,
    };
    Some((k, m))
}
fn lower(c: char) -> char {
    let mut l = c.to_lowercase();
    l.next().filter(|_| l.next().is_none()).unwrap_or(c)
}
/// A combination as the tables write it.
fn write(k: Key, m: Mods) -> Option<String> {
    let mut s = String::new();
    for (on, name) in [(m.ctrl, "Ctrl+"), (m.shift, "Mayús+"), (m.alt, "Alt+")] {
        if on {
            s.push_str(name);
        }
    }
    match (NAMES.iter().find(|n| n.0 == k), k) {
        (Some(n), _) => s.push_str(n.1),
        (None, Key::Char(c)) if !c.is_control() => s.extend(c.to_uppercase()),
        _ => return None,
    }
    Some(s)
}
fn is(s: &str, k: Key, m: Mods) -> bool {
    let k = if let Key::Char(c) = k { Key::Char(lower(c)) } else { k };
    parse(s) == Some((k, m))
}
/// Keys that some part of the program sees to, and the order in the menus that does the same.
const SAME: &[(At, &str, Action)] = &[
    (All, "Ctrl+W", Action::CloseCurrent),
    (All, "Ctrl+Q", Action::Menus(menus::Go::Quit)),
    (All, "Ctrl++", Action::Zoom(1)),
    (All, "Ctrl+-", Action::Zoom(-1)),
    (All, "Ctrl+0", Action::Zoom(0)),
    (All, "F7", Action::Spell(spelling::Oo::Check)),
    (Writer, "Ctrl+F7", Action::WriterLayout(Am::Thesaurus)),
    (Slides, "Ctrl+F7", Action::WriterLayout(Am::Thesaurus)),
    (Sheet, "Ctrl+Mayús++", calc_cells::order(CellsOp::Insert)),
    (Sheet, "Ctrl+Mayús+-", calc_cells::order(CellsOp::Delete)),
    (Sheet, "Ctrl+F8", calc_more::order(calc_more::More::Colors)),
    (Sheet, "F9", calc_cells::order(CellsOp::Recalculate)),
    (Sheet, "Mayús+F9", Action::Data(data::DataAction::Tool(data_tools::Tool::Trace(true)))),
    (Sheet, "Mayús+F5", Action::Data(data::DataAction::Tool(data_tools::Tool::Trace(false)))),
    (Sheet, "Alt+=", Action::Sum),
    (Writer, "Alt+=", Action::Equation),
    (Slides, "Alt+=", Action::Equation),
    (Sheet, "F5", Action::Dialog(Act::Name(super::dialog::names::Cmd::Rect))),
    (Sheet, "Ctrl+F2", Action::Dialog(Act::Open(Open::FunctionWizard))),
    (Sheet, "Ctrl+F3", Action::Dialog(Act::Open(Open::Names))),
    (Slides, "Ctrl+M", Action::Impress(Im::NewSlideMenu)),
    (Slides, "Ctrl+M", Action::Impress(Im::Drawing(OpD::NewPage))),
    (Slides, "Ctrl+D", Action::Impress(Im::Duplicate)),
    (Slides, "F4", object(OpO::Format(0))),
    (Slides, "F8", object(OpO::Curve(CurveCmd::Points))),
    (Slides, "F3", object(OpO::EnterGroup)),
    (Slides, "Ctrl+F3", object(OpO::LeaveGroup)),
    (Slides, "Ctrl+Mayús+RePág", object(OpO::Step(true))),
    (Slides, "Ctrl+Mayús+AvPág", object(OpO::Step(false))),
    (Slides, "Ctrl+Alt+C", object(OpO::NewComment)),
    (Slides, "F5", Action::Present),
    (Slides, "Mayús+F5", Action::PresentHere),
];
const fn object(o: OpO) -> Action {
    Action::Impress(Im::Extra(OpX::Obj(o)))
}
/// What works wherever the focus is.
fn always(a: Action) -> bool {
    matches!(a, Action::NewCustom | Action::Open | Action::Save | Action::SaveAs | Action::Print | Action::Find | Action::Filter | REPLACE)
}

/// The tables of the language of the interface, with the keys of tables that are free in it.
fn tables(set: Set) -> impl Iterator<Item = &'static Entry> {
    let l = crate::lang::lang();
    // Which are is worked out once per language.
    static FREE: std::sync::OnceLock<Vec<Vec<&'static Entry>>> = std::sync::OnceLock::new();
    let free = FREE.get_or_init(|| Lang::ALL.iter().flat_map(|l| Set::ALL.map(|b| with_tables(lists(*l, b)).filter(|e| TABLES.iter().any(|t| (t.1, t.2) == (e.1, e.2))).collect())).collect());
    let k = Lang::ALL.iter().position(|x| *x == l).unwrap_or(0) * Set::ALL.len() + set as usize;
    lists(l, set).into_iter().flatten().chain(free.get(k).map_or(&[][..], |v| &v[..]).iter().copied())
}
/// Whether a shortcut gives an order of the menus. `of` tells whether [`SAME`] has that order with
/// a key: a menu asks this of every shortcut for each of its entries, so it looks there once.
fn gives(e: &Entry, a: Action, of: &dyn Fn(At, &str) -> bool) -> bool {
    match e.2 {
        ELSEWHERE => of(e.0, e.1),
        Action::Keys(Do::Same(i)) => COMMON.get(i as usize).is_some_and(|e| of(e.0, e.1)),
        b => a == b,
    }
}
/// The name of an order in the language of the interface, without what the menus add to it.
fn name(s: &'static str) -> String {
    match s.strip_prefix("Título ") {
        // The bare name is that of the style, which is never translated.
        Some(n) => format!("{} {n}", crate::lang::trc("nivel", "Título")),
        None => menus::named(s).trim_end_matches(['…', '▸', ' ']).to_string(),
    }
}

impl App {
    /// The shortcuts chosen in the preferences.
    pub(super) fn key_set(&self) -> Set {
        if let Some(v) = self.key_set.get() {
            return v;
        }
        let v = Set::of(&crate::settings::current());
        self.key_set.set(Some(v));
        v
    }
    fn here(&self, a: At) -> bool {
        match a {
            All => true,
            Writer => matches!(self.view(), Some(View::Word(v)) if v.slides.is_none()),
            Sheet => matches!(self.view(), Some(View::Sheet(_))),
            Slides => matches!(self.view(), Some(View::Slides(_))),
            Letters => self.has_letters_menu(),
        }
    }
    /// The shortcuts of the tables that work now; if two share a combination, the first one has it.
    fn factory(&self) -> impl Iterator<Item = Entry> + '_ {
        let ribbon: &[Entry] = if super::ribbon::on() { RIBBON } else { &[] };
        ribbon.iter().chain(tables(self.key_set())).filter(|e| self.here(e.0)).copied()
    }
    /// The same with those of the user, who comes first.
    fn shortcuts(&self) -> impl Iterator<Item = Entry> + '_ {
        let own = self.own_keys();
        (0..own.list.len()).map(move |i| own.list[i].entry).filter(|e| self.here(e.0)).chain(self.factory())
    }
    /// What a combination does, if the table sees to it. Those of the user were before (`own_key`).
    fn bound(&self, k: Key, m: Mods) -> Option<Action> {
        let f = matches!(k, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12);
        // What is typed is not looked for in the tables.
        if !m.ctrl && !m.alt && !f && !matches!(k, Key::End | Key::Insert) && !(m.shift && k == Key::Backspace) {
            return None;
        }
        // With no formula being written there is no reference to change.
        if (k, m) == (Key::F4, Mods::default()) && matches!(self.view(), Some(View::Sheet(v)) if v.selected.is_none()) && !self.is_editing() {
            return Some(Action::Shared(shared::Cmd::Repeat));
        }
        self.factory().find(|e| is(e.1, k, m)).map(|e| e.2).filter(|a| *a != ELSEWHERE)
    }
    /// What works wherever the focus is. `Err` if the combination is for later.
    pub(super) fn key_always(&self, k: Key, m: Mods) -> Result<Option<Action>, ()> {
        match self.bound(k, m) {
            Some(a) if always(a) => Ok(Some(a)),
            Some(_) => Err(()),
            None => Ok(None),
        }
    }
    /// What acts on the document.
    pub(super) fn key_document(&self, k: Key, m: Mods) -> Option<Action> {
        self.bound(k, m)
    }
    /// Combination of an action, or empty.
    pub(super) fn keys_of(&self, a: Action) -> &'static str {
        let same: Vec<(At, &str)> = SAME.iter().filter(|x| x.2 == a).map(|x| (x.0, x.1)).collect();
        let of = |at: At, keys: &str| same.contains(&(at, keys));
        let all = || self.shortcuts().filter(|e| gives(e, a, &of) && self.shortcuts().find(|x| x.1 == e.1).is_some_and(|x| gives(&x, a, &of))).map(|e| e.1);
        let first = all().next().unwrap_or("");
        // These are of when Office had no others: nobody looks for them.
        const OLD: [&str; 4] = ["Mayús+F12", "Ctrl+F12", "Ctrl+Mayús+F12", "Ctrl+F2"];
        if OLD.contains(&first) { all().find(|k| !OLD.contains(k)).unwrap_or(first) } else { first }
    }
    /// Every combination of an action that works.
    #[cfg(test)]
    pub(super) fn all_keys_of(&self, a: Action) -> Vec<String> {
        let of = |at: At, keys: &str| SAME.contains(&(at, keys, a));
        let works = |e: &Entry| self.shortcuts().find(|x| x.1 == e.1).is_some_and(|x| gives(&x, a, &of));
        self.shortcuts().filter(|e| gives(e, a, &of) && works(e)).map(|e| crate::lang::shortcut(e.1).into_owned()).collect()
    }
    /// The one a menu entry shows: the real one, whatever it was written with.
    pub(super) fn shown_keys(&self, a: Option<Action>, written: &'static str) -> &'static str {
        let Some(a) = a.map(objects::shares_key) else { return written };
        match self.keys_of(a) {
            // Another action took it in this language, or the user did.
            "" if self.shortcuts().find(|e| e.1 == written).is_some_and(|e| e.2 != ELSEWHERE && e.2 != a) => "",
            "" => written,
            s => s,
        }
    }
    /// Name and action of what the table does here.
    pub(super) fn table_orders(&self) -> Vec<(String, Action)> {
        self.shortcuts().filter(|e| !matches!(e.2, ELSEWHERE | COPY_LOOK | Action::Keys(Do::Same(_) | Do::Nothing))).map(|e| (name(e.3), e.2)).collect()
    }
    pub(super) fn keys_op(&mut self, a: Do) -> Option<WindowCommand> {
        match a {
            Do::Values => {
                self.values_only = true;
                self.habits.values_now = true;
                self.shared.special = None;
                return Some(WindowCommand::Paste);
            }
            Do::Replace => {
                self.make(Action::Find);
                if self.query.is_some() && self.replacement.is_none() {
                    self.make(Action::ReplaceField);
                    self.focus = Some(FieldId::Search);
                }
            }
            Do::Heading(n) => {
                let i = match self.view() {
                    Some(View::Word(v)) => v.heading_style(n as usize)?,
                    _ => return None,
                };
                return self.make(Action::Style(i as u16));
            }
            Do::RemoveList => self.lists_op(lists::Op::Remove),
            Do::Help => self.open_keys_help(),
            Do::Change => self.open_change_keys(),
            Do::Same(_) | Do::Nothing => {}
        }
        None
    }
    fn open_keys_help(&mut self) {
        let mut v: Vec<(String, Vec<&'static str>)> = vec![];
        let mut taken: Vec<&str> = vec![];
        // First what is of this kind of document.
        for own in [true, false] {
            for e in self.shortcuts().filter(|e| (e.0 == All) != own && e.2 != Action::Keys(Do::Nothing)) {
                if taken.contains(&e.1) || self.shortcuts().find(|x| x.1 == e.1).is_some_and(|x| x.3 != e.3) {
                    continue;
                }
                taken.push(e.1);
                let what = name(e.3);
                match v.iter_mut().find(|x| x.0 == what) {
                    Some(x) => x.1.push(e.1),
                    None => v.push((what, vec![e.1])),
                }
            }
        }
        // With two there is enough to know one of them.
        let rows = v.into_iter().map(|(what, keys)| (what, keys.into_iter().take(2).map(|k| crate::lang::shortcut(k).into_owned()).collect::<Vec<_>>().join(", "))).collect();
        self.open_free_dialog(Box::new(Help { rows, at: 0 }), vec![], 1);
    }
}

struct Help {
    rows: Vec<(String, String)>,
    at: usize,
}
impl Content for Help {
    fn title(&self) -> String {
        "Atajos de teclado".into()
    }
    fn width(&self) -> f32 {
        520.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Cambiar…")
    }
    fn cancel_button(&self) -> &'static str {
        "Cerrar"
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        // What goes after the tab is drawn at the right.
        let options = self.rows.iter().map(|r| format!("{}\t{}", r.0, r.1)).collect();
        vec![vec![Control::List { id: 1, width: 488., rows: 16, options, selected: self.at }]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(1, i) = a {
            self.at = i as usize;
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        app.open_change_keys();
        d.next = app.dialog.take().map(Box::new);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::lang::set_global;

    const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false };
    const SHIFT: Mods = Mods { ctrl: true, shift: true, alt: false };

    fn writer() -> Bench {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        for c in "Hola".chars() {
            b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
        b
    }
    fn press(b: &mut Bench, c: char, m: Mods) {
        b.app.key(Key::Char(c), m, None);
        b.paint();
    }
    fn all(b: &mut Bench) {
        b.app.make(Action::All);
    }
    fn look(b: &mut Bench) -> bar::Appearance {
        b.app.appearance().unwrap()
    }

    #[test]
    fn no_combination_twice() {
        for t in [COMMON, SPANISH, SPANISH_LIBREOFFICE, LIBREOFFICE, ENGLISH, FRENCH, GERMAN, MICROSOFT, MICROSOFT_ENGLISH, SPANISH_MICROSOFT] {
            for (i, a) in t.iter().enumerate() {
                let again = t[..i].iter().find(|b| b.1 == a.1 && (a.0 as u8 == b.0 as u8));
                assert!(again.is_none(), "{}: {} and {}", a.1, a.3, again.map_or("", |b| b.3));
                // The first one is taken: one for all of them before it would leave it out.
                let hidden = t[..i].iter().find(|b| b.1 == a.1 && b.0 as u8 == All as u8 && a.2 != ELSEWHERE);
                assert!(hidden.is_none(), "{}: {} is hidden by {}", a.1, a.3, hidden.map_or("", |b| b.3));
            }
        }
        // The same keys do one thing in texts and another one in sheets.
        let ctrl = Mods { ctrl: true, ..Default::default() };
        let mut b = writer();
        assert_eq!(b.app.key_document(Key::F9, Mods::default()), Some(Action::WriterLayout(Am::UpdateAll)));
        assert_eq!(b.app.key_document(Key::F3, ctrl), Some(Action::WriterLayout(Am::AutoText)));
        b.app.make(Action::New);
        assert_eq!((b.app.key_document(Key::F9, Mods::default()), b.app.key_document(Key::F3, ctrl)), (None, None));
        // Those of `TABLES` get to the program too.
        let both = Mods { alt: true, ..ctrl };
        assert_eq!((b.app.key_document(Key::Char('t'), both), b.app.key_document(Key::Char('e'), both)), (Some(TABLE), Some(FLASH)));
    }
    #[test]
    fn combinations() {
        assert!(is("Ctrl+Mayús+S", Key::Char('s'), SHIFT) && !is("Ctrl+S", Key::Char('s'), SHIFT));
        assert!(is("Ctrl++", Key::Char('+'), CTRL) && is("Ctrl+-", Key::Char('-'), CTRL));
        assert!(is("Mayús+F3", Key::F3, Mods { shift: true, ..Mods::default() }) && !is("F3", Key::F2, Mods::default()));
        // They can all be understood, and in each place each is there once.
        for v in [TABLES, SPANISH, SPANISH_LIBREOFFICE, FRENCH, GERMAN, ENGLISH, LIBREOFFICE, COMMON, MICROSOFT, MICROSOFT_ENGLISH, SPANISH_MICROSOFT] {
            for (i, e) in v.iter().enumerate() {
                assert!(!v[..i].iter().any(|x| x.1 == e.1 && (x.0 == e.0 || x.0 == All || e.0 == All) && x.2 != ELSEWHERE && e.2 != ELSEWHERE && (x.0, e.0) != (All, Sheet)), "{} twice", e.1);
            }
        }
    }

    #[test]
    fn tables_take_no_key_from_libreoffice() {
        for l in Lang::ALL {
            for set in Set::ALL {
                let before: Vec<&Entry> = lists(l, set).into_iter().flatten().collect();
                let after: Vec<&Entry> = with_tables(lists(l, set)).collect();
                // Every combination still does what it did, wherever it works.
                for e in &before {
                    let first = |v: &[&Entry]| v.iter().find(|x| x.1 == e.1 && (x.0 == e.0 || x.0 == All)).map(|x| (x.2, x.0 as u8));
                    assert_eq!(first(&after), first(&before), "{l:?} {set:?} {}", e.1);
                }
                // And tables have a key in every language.
                assert!(after.iter().any(|x| x.2 == TABLE), "{l:?}");
            }
        }
        let keys = |l: Lang, set: Set| with_tables(lists(l, set)).filter(|x| x.2 == TABLE).map(|x| x.1).collect::<Vec<_>>();
        assert_eq!(keys(Lang::Es, Set::Usual), ["Ctrl+Alt+T"]);
        assert_eq!(keys(Lang::Es, Set::LibreOffice), ["Ctrl+Alt+T"]);
        // There it is for the letters of a text only.
        assert_eq!(keys(Lang::De, Set::Usual), ["Ctrl+T", "Ctrl+Alt+T"]);
        assert_eq!(keys(Lang::En, Set::Usual), ["Ctrl+T", "Ctrl+Alt+T"]);
        assert_eq!(keys(Lang::Fr, Set::Usual), ["Ctrl+T", "Ctrl+Alt+T"]);
    }

    #[test]
    fn keys_of_other_suites() {
        let mut b = writer();
        all(&mut b);
        let both = Mods { ctrl: true, alt: true, ..Mods::default() };
        press(&mut b, '2', both);
        assert_eq!(look(&mut b).paragraph.as_deref(), Some("Título 2"));
        press(&mut b, 'e', Mods { ctrl: true, shift: true, ..Mods::default() });
        assert!(matches!(b.app.view(), Some(View::Word(v)) if v.editor().unwrap().doc.track_changes));
        // F4 does the last thing again where it has nothing else to do.
        b.app.new_workbook();
        b.wait();
        assert_eq!(b.app.key_document(Key::F4, Mods::default()), Some(Action::Shared(shared::Cmd::Repeat)));
        assert_eq!(b.app.key_document(Key::F3, Mods { shift: true, ..Mods::default() }), Some(Action::Dialog(Act::Open(Open::FunctionWizard))));
    }

    #[test]
    fn spanish_keeps_its_own() {
        let mut b = writer();
        all(&mut b);
        for (c, m) in [('n', CTRL), ('b', CTRL)] {
            press(&mut b, c, m);
            assert!(look(&mut b).bold);
            press(&mut b, c, m);
            assert!(!look(&mut b).bold);
        }
        for (c, m, n) in [('e', CTRL, 1), ('r', CTRL, 2), ('j', CTRL, 3), ('t', CTRL, 1), ('l', SHIFT, 0)] {
            press(&mut b, c, m);
            assert_eq!(look(&mut b).align, n, "{c}");
        }
        press(&mut b, '2', CTRL);
        assert_eq!(look(&mut b).paragraph.as_deref(), Some("Título 2"));
        press(&mut b, 'l', CTRL);
        assert!(b.app.replacement.is_some());
        assert_eq!(b.app.keys_of(Action::Bold), "Ctrl+N");
        assert_eq!(b.app.keys_of(REPLACE), "Ctrl+L");
    }

    #[test]
    fn spanish_of_libreoffice() {
        let mut b = writer();
        b.app.key_set.set(Some(Set::LibreOffice));
        press(&mut b, 'e', CTRL);
        press(&mut b, 's', CTRL);
        assert!(look(&mut b).underline);
        press(&mut b, 'l', CTRL);
        assert!(b.app.replacement.is_none() && look(&mut b).align == 0);
        press(&mut b, 'b', CTRL);
        assert!(b.app.query.is_some() && !look(&mut b).bold);
        assert_eq!((b.app.keys_of(Action::Save), b.app.keys_of(Action::NewCustom)), ("Ctrl+G", "Ctrl+U"));
    }

    #[test]
    fn those_of_microsoft_office() {
        let shift = Mods { shift: true, ..Mods::default() };
        let mut b = writer();
        b.app.key_set.set(Some(Set::Microsoft));
        all(&mut b);
        press(&mut b, 's', CTRL);
        press(&mut b, 't', CTRL);
        assert!(look(&mut b).underline && look(&mut b).align == 1);
        // Here it does not leave the program.
        assert_eq!(b.app.key(Key::Char('q'), CTRL, None), None);
        assert_eq!(look(&mut b).align, 0);
        assert!(matches!(b.app.key(Key::F12, Mods::default(), None), Some(WindowCommand::SaveAs { .. })));
        assert_eq!(b.app.key(Key::F12, CTRL, None), Some(WindowCommand::Dialog));
        assert_eq!((b.app.keys_of(Action::Save), b.app.keys_of(REPLACE)), ("Ctrl+G", "Ctrl+L"));
        b.app.key(Key::F2, CTRL, None);
        assert!(b.app.imp.dialog.is_some());
        b.app.imp.dialog = None;
        for l in Lang::ALL {
            set_global(l);
            let of = |b: &Bench, k: Key, m: Mods| b.app.key_document(k, m);
            // The dialog of the letters: in Spanish that key aligns to the right, and this is its own.
            let font = if l == Lang::Es { 'm' } else { 'd' };
            assert_eq!(of(&b, Key::Char(font), CTRL), Some(Action::Letters(letters::Op::Dialog)), "{l:?}");
            assert_eq!(of(&b, Key::F12, Mods::default()), Some(Action::SaveAs), "{l:?}");
            assert_eq!(of(&b, Key::F12, shift), Some(Action::Save), "{l:?}");
            // The usual ones are where they were.
            let bold = [Key::Char('b'), Key::Char('n'), Key::Char('g')].into_iter().any(|k| of(&b, k, CTRL) == Some(Action::Bold)) || of(&b, Key::Char('f'), Mods { shift: true, ..CTRL }) == Some(Action::Bold);
            assert!(bold && of(&b, Key::Char('z'), CTRL) == Some(Action::Undo), "{l:?}");
        }
        set_global(Lang::En);
        b.app.new_workbook();
        b.wait();
        for (k, a) in [('t', TABLE), ('r', calc_cells::order(CellsOp::Fill(Side::Right))), ('9', Action::Hide(true, true)), ('0', Action::Hide(false, true))] {
            assert_eq!(b.app.key_document(Key::Char(k), CTRL), Some(a), "{k}");
        }
        assert_eq!(b.app.key_document(Key::Char('k'), CTRL), Some(Action::Dialog(Act::Open(Open::Link))));
        set_global(Lang::Es);
        assert_eq!(b.app.key_document(Key::Char('j'), CTRL), Some(calc_cells::order(CellsOp::Fill(Side::Down))));
        assert_eq!(b.app.key_document(Key::Char('t'), CTRL), Some(TABLE));
        for c in ['d', 'r'] {
            assert_eq!(b.app.key_document(Key::Char(c), CTRL), Some(calc_cells::order(CellsOp::Fill(Side::Right))));
        }
        // In Spanish the one of links has Alt, as in Excel.
        assert_eq!(b.app.key_document(Key::Char('k'), CTRL), Some(Action::Italic));
        assert_eq!(b.app.key_document(Key::Char('k'), Mods { alt: true, ..CTRL }), Some(Action::Dialog(Act::Open(Open::Link))));
        for (s, set) in [("", Set::Usual), ("libreoffice", Set::LibreOffice), ("microsoft", Set::Microsoft), ("other", Set::Usual)] {
            let mut a = crate::settings::Settings::default();
            a.set(KEY, s);
            assert_eq!(Set::of(&a), set);
            set.write(&mut a);
            assert_eq!(Set::of(&a), set);
        }
    }

    /// The keys that Office gives to something else than LibreOffice do what they do there, or nothing.
    #[test]
    fn office_keys_do_no_harm() {
        let alt = Mods { alt: true, ..Mods::default() };
        for l in Lang::ALL {
            set_global(l);
            let mut b = writer();
            b.app.key_set.set(Some(Set::Microsoft));
            let of = |b: &Bench, k: &str| {
                let c = |c: char| b.app.key_document(Key::Char(c), if k.starts_with('^') { SHIFT } else { CTRL });
                c(k.chars().last().unwrap())
            };
            let nothing = Some(Action::Keys(Do::Nothing));
            assert_eq!(of(&b, "^c"), Some(COPY_LOOK), "{l:?}");
            assert_eq!(of(&b, "^v"), Some(PASTE_LOOK), "{l:?}");
            assert_eq!(["1", "2", "5", "3"].map(|k| of(&b, k)), [Some(Action::LineRule(0)), Some(Action::LineRule(3)), Some(Action::LineRule(2)), nothing], "{l:?}");
            assert_eq!(of(&b, "^a"), Some(Action::Letters(letters::Op::Caps)), "{l:?}");
            assert_eq!(b.app.key_document(Key::Insert, Mods::default()), nothing);
            assert_ne!(b.app.key(Key::Char('q'), CTRL, None), Some(WindowCommand::Leave), "{l:?}");
            b.app.new_presentation();
            b.wait();
            assert_eq!((of(&b, "^c"), of(&b, "^g")), (Some(COPY_LOOK), Some(Action::Impress(Im::Ungroup))), "{l:?}");
            b.app.new_workbook();
            b.wait();
            assert_eq!([of(&b, "^c"), of(&b, "^m"), of(&b, "m")], [nothing; 3], "{l:?}");
            assert_ne!(of(&b, "^v"), Some(PASTE_LOOK), "{l:?}");
            assert_ne!(b.app.key(Key::Char('q'), CTRL, None), Some(WindowCommand::Leave), "{l:?}");
        }
        set_global(Lang::Es);
        for (set, ribbon, opens) in [(Set::Microsoft, false, true), (Set::Usual, true, true), (Set::LibreOffice, true, true), (Set::Usual, false, false)] {
            crate::ui::ribbon::in_test(ribbon);
            let mut b = writer();
            b.app.key_set.set(Some(set));
            b.app.key(Key::Char('q'), alt, None);
            assert_eq!(b.app.dialog.is_some(), opens, "{set:?} {ribbon}");
        }
        crate::ui::ribbon::in_test(false);
    }
    #[test]
    fn the_format_goes_from_one_text_to_another() {
        let mut b = writer();
        b.app.key_set.set(Some(Set::Microsoft));
        press(&mut b, 'v', SHIFT);
        assert!(!look(&mut b).bold, "nothing was copied yet");
        all(&mut b);
        b.app.make(Action::Bold);
        b.app.make(Action::HAlign(1));
        press(&mut b, 'c', SHIFT);
        assert!(b.app.brush.is_none(), "it does not wait for the mouse");
        b.app.make(Action::Bold);
        b.app.make(Action::HAlign(0));
        for _ in 0..2 {
            press(&mut b, 'v', SHIFT);
            assert!(look(&mut b).bold && look(&mut b).align == 1);
            b.app.make(Action::Undo);
        }
        assert!(!look(&mut b).bold);
    }

    #[test]
    fn english_and_german() {
        set_global(Lang::En);
        let mut b = writer();
        all(&mut b);
        press(&mut b, 'b', CTRL);
        press(&mut b, 'e', CTRL);
        assert!(look(&mut b).bold && look(&mut b).align == 1);
        press(&mut b, 'l', CTRL);
        assert!(b.app.replacement.is_none() && look(&mut b).align == 0);
        press(&mut b, 'k', CTRL);
        assert!(b.app.dialog.is_some() && !look(&mut b).italic);
        b.app.dialog = None;
        let n = b.app.tabs.len();
        press(&mut b, 'n', CTRL);
        assert_eq!(b.app.tabs.len(), n + 1);
        // What a menu says is what happens.
        assert_eq!(b.app.shown_keys(Some(Action::NewCustom), "Ctrl+Mayús+N"), "Ctrl+N");
        assert_eq!(b.app.shown_keys(Some(Action::Writer(Extra::Link)), "Ctrl+Alt+K"), "Ctrl+K");
        set_global(Lang::De);
        assert_eq!(b.app.keys_of(Action::Bold), "Ctrl+Mayús+F");
        assert_eq!(b.app.shown_keys(Some(Action::Writer(Extra::Note(false))), "Ctrl+Alt+F"), "");
        assert_eq!(b.app.keys_of(Action::Undo), "Ctrl+Z");
        set_global(Lang::Es);
    }

    #[test]
    fn letters_and_lists_from_the_keyboard() {
        let mut b = writer();
        all(&mut b);
        press(&mut b, 'p', SHIFT);
        assert_eq!(look(&mut b).position, 1);
        press(&mut b, 'm', CTRL);
        assert_eq!(look(&mut b).position, 0);
        let shift = Mods { shift: true, ..Mods::default() };
        b.app.key(Key::F3, shift, None);
        b.app.make(Action::All);
        assert_eq!(b.app.make(Action::Copy), Some(WindowCommand::Copy("HOLA".into())));
        b.app.key(Key::F12, Mods::default(), None);
        assert_eq!(look(&mut b).list, 2);
        b.app.key(Key::F12, shift, None);
        assert_eq!(look(&mut b).list, 1);
        b.app.key(Key::F12, SHIFT, None);
        assert_eq!(look(&mut b).list, 0);
    }

    #[test]
    fn help_says_what_works() {
        let mut b = writer();
        b.app.make(Action::Keys(Do::Help));
        b.paint();
        let rows = b.app.dialog.as_ref().map(|d| d.content().rows(d)).unwrap();
        let Control::List { options, .. } = &rows[0][0] else { panic!() };
        assert!(options.contains(&"Negrita\tCtrl+N, Ctrl+B".to_string()), "{options:?}");
        assert!(options.contains(&"Título 1\tCtrl+1, Ctrl+Alt+1".to_string()));
        assert!(!options.iter().any(|o| o.starts_with("Formato de celdas")));
        // The list from one end to the other, and by pages.
        let last = options.len() - 1;
        let at = |b: &mut Bench, k: Key| {
            b.key(k, false);
            let d = b.app.dialog.as_ref().unwrap();
            let Control::List { selected, .. } = d.content().rows(d)[0][0] else { panic!() };
            selected
        };
        let first = at(&mut b, Key::Home);
        assert!(first < 3);
        assert_eq!(at(&mut b, Key::End), last);
        assert!((last - 10..last).contains(&at(&mut b, Key::PageUp)));
        assert_eq!((at(&mut b, Key::PageDown), at(&mut b, Key::Home)), (last, first));
        b.key(Key::Esc, false);
        assert!(b.app.dialog.is_none());
    }
}
