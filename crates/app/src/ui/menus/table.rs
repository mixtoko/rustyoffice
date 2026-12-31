//! What the menu bar of each app has, in order and with its names. Everything is moved, renamed
//! or taken away here and nowhere else: the window's bar, the one of the Mac and their keys come
//! from these lists.
use super::*;
use crate::ui::impress::at_hand::{at_hand, AtHand};
use crate::ui::calc_cells::CellsOp;
use crate::ui::calc_changes::Op as Tr;
use crate::ui::calc_more::More;
use crate::ui::calc_quick::Quick;
use crate::ui::common::Op as Common;
use crate::ui::data::DataAction as Da;
use crate::ui::data_tools::{Group, Tool as Dt};
use crate::ui::objects::Ask;
use crate::ui::paste_look::Look;
use crate::ui::ribbon::parts::{part, Part};
use crate::ui::pencil::{order as pencil, PencilCmd, Tool as InHand};
use ::spreadsheet::objects_many::Order;
use crate::ui::dialog::{Act, Open};
use crate::ui::impress::dropper::DropTo;
use crate::ui::impress::tone::Tone;
use crate::ui::impress::object_pane::ObjectCmd;
use crate::ui::impress::paste_special::Special;
use crate::ui::impress::{CurveCmd, DeckCmd, DrawCmd, Op as Im, OpD, OpO, OpP, OpX, SectionCmd, SnapCmd};
use crate::ui::keys::Do;
use crate::ui::letters::Op as Le;
use crate::ui::lists::Op as Li;
use crate::ui::shared::{aloud::AloudOp, chart_links::LinkOp, files::Op as Fi, forms::Op as Fo, reading::ReadOp, usual, zoom::Op as Zo, Cmd};
use crate::ui::spelling::Oo;
use crate::ui::tools::Hr;
use crate::ui::windows::Win;
use crate::ui::writer::Extra as Wr;
use crate::ui::calc_handy::Handy as Hd;
use ::spreadsheet::handy::Alike;
use crate::ui::writer_layout::{changes_ui::ChangeOp, check_ui::CheckOp, more_tools::More as Wm, redact_ui::RedactOp, tools::Tool as Wt, Am};
use ::document::compare::Task;
use ::document::edit::Tidy;
use ::spreadsheet::cells::Side;

pub(in crate::ui) mod ribbon;

const fn wr(m: Wr) -> Action {
    Action::Writer(m)
}
const OBJECTS_PANE: Action = Action::ObjectsPane(crate::ui::objects_pane::Pane::Toggle);
const fn wl(a: Am) -> Action {
    Action::WriterLayout(a)
}
const fn wt(t: Wt) -> Action {
    Action::WriterLayout(Am::Tool(t))
}
const fn opens(o: Open) -> Action {
    Action::Dialog(Act::Open(o))
}
const fn cells(o: CellsOp) -> Action {
    crate::ui::calc_cells::order(o)
}
const fn more(m: More) -> Action {
    crate::ui::calc_more::order(m)
}
const fn tr(o: Tr) -> Action {
    crate::ui::calc_changes::order(o)
}
const fn data(d: Da) -> Action {
    Action::Data(d)
}
const fn ob(a: Ask) -> Action {
    dt(Dt::Objects(a))
}
const fn wm(m: Wm) -> Action {
    wl(Am::More(m))
}
const fn hd(h: Hd) -> Action {
    more(More::Handy(h))
}
const fn dt(t: Dt) -> Action {
    Action::Data(Da::Tool(t))
}
const fn thing(c: ObjectCmd) -> Action {
    obj(OpO::Object(c))
}
const fn im(o: Im) -> Action {
    Action::Impress(o)
}
const fn master(o: OpP) -> Action {
    Action::Impress(Im::Master(o))
}
const fn show(o: OpX) -> Action {
    Action::Impress(Im::Extra(o))
}
const fn obj(o: OpO) -> Action {
    Action::Impress(Im::Extra(OpX::Obj(o)))
}
const fn deck(c: DeckCmd) -> Action {
    obj(OpO::Deck(c))
}
const fn curve(c: CurveCmd) -> Action {
    obj(OpO::Curve(c))
}
const fn od(d: OpD) -> Action {
    Action::Impress(Im::Drawing(d))
}
const fn dr(c: DrawCmd) -> Action {
    od(OpD::Tool(c))
}
const fn file(o: Fi) -> Action {
    Action::Shared(Cmd::File(o))
}
const fn letter(o: Le) -> Action {
    Action::Letters(o)
}
const fn spell(o: Oo) -> Action {
    Action::Spell(o)
}

const fn object(o: crate::ui::embedded::Op) -> Action {
    Action::Shared(Cmd::Object(o))
}

// ---------- Titles ----------

// The letter that opens each with Alt, in every interface language (in the order of `Lang::ALL`:
// es en fr de it pt pt-BR ca gl eu nl pl): one of its title, as LibreOffice has it where it is
// free. No two menus of an app share one.
const FILE: Title = Title("Archivo", ['a', 'f', 'f', 'd', 'f', 'f', 'a', 'f', 'f', 'f', 'b', 'p']);
const EDIT: Title = Title("Editar", ['e', 'e', 'm', 'b', 'm', 'e', 'e', 'e', 'e', 'e', 'w', 'e']);
const VIEW: Title = Title("Ver", ['v', 'v', 'a', 'a', 'v', 'v', 'x', 'v', 'v', 'i', 'l', 'w']);
const INSERT: Title = Title("Insertar", ['i', 'i', 'i', 'e', 'i', 'i', 'i', 'i', 'i', 'x', 'i', 's']);
const FORMAT: Title = Title("Formato", ['o', 'o', 'r', 'f', 'o', 'o', 'o', 'o', 'o', 'm', 'o', 'f']);
const TABLE: Title = Title("Tabla", ['t', 'a', 't', 't', 't', 'b', 'b', 't', 't', 'u', 't', 't']);
const SHEET: Title = Title("menú::Hoja", ['j', 's', 'l', 't', 'g', 'l', 'p', 'l', 'l', 'o', 'd', 'a']);
const DATA: Title = Title("Datos", ['d', 'd', 's', 'n', 'd', 'd', 'd', 'd', 'd', 'd', 'g', 'd']);
const SLIDE: Title = Title("Diapositiva", ['d', 's', 'd', 'l', 'd', 'd', 's', 'd', 'd', 'd', 'd', 'd']);
const SHOW: Title = Title("Presentación", ['p', 'w', 'p', 'p', 'p', 'p', 'p', 'p', 'p', 'a', 'p', 'k']);
const PAGE: Title = Title("Página", ['p', 'p', 'p', 's', 'p', 'p', 'p', 'p', 'p', 'o', 'p', 'r']);
const TOOLS: Title = Title("Herramientas", ['h', 't', 'o', 'x', 'r', 't', 't', 'n', 'r', 't', 'x', 'n']);
const WINDOW: Title = Title("Ventana", ['n', 'n', 'n', 'r', 'n', 'j', 'j', 's', 'x', 'h', 'v', 'o']);
const HELP: Title = Title("Ayuda", ['u', 'h', 'e', 'h', 'u', 'u', 'u', 'a', 'a', 'l', 'h', 'c']);

// ---------- Menus ----------

/// The menus of an app, from left to right.
pub(super) fn bar(k: Kind) -> &'static [Top] {
    match k {
        Kind::Writer => WRITER,
        Kind::Calc => CALC,
        Kind::Impress => IMPRESS,
        Kind::Draw => DRAW,
        Kind::Viewer => VIEWER,
        Kind::Empty => EMPTY,
    }
}
const WRITER: &[Top] = &[
    Top(FILE, FILE_WRITER, &[Menu(Action::FileMenu)]),
    Top(EDIT, EDIT_WRITER, &[]),
    Top(VIEW, VIEW_WRITER, &[Menu(wl(Am::ViewMenu))]),
    Top(INSERT, INSERT_WRITER, &[Menu(Action::InsertMenu)]),
    Top(FORMAT, FORMAT_WRITER, &[]),
    Top(TABLE, TABLE_WRITER, &[Source::Table, Menu(Action::InsertMenu)]),
    Top(TOOLS, TOOLS_WRITER, &[Menu(spell(Oo::Tools))]),
    Top(WINDOW, WINDOW_ROWS, &[Source::Windows]),
    Top(HELP, HELP_ROWS, &[Menu(Action::Help(help::Ay::Menu))]),
];
const CALC: &[Top] = &[
    Top(FILE, FILE_CALC, &[Menu(Action::FileMenu)]),
    Top(EDIT, EDIT_CALC, &[]),
    Top(VIEW, VIEW_CALC, &[Menu(Action::Shared(Cmd::ViewMenu)), Menu(cells(CellsOp::Menu)), Source::Cell, Menu(spell(Oo::Tools))]),
    Top(INSERT, INSERT_CALC, &[Source::Cell, Menu(Action::Dialog(Act::DataMenu))]),
    Top(FORMAT, FORMAT_CALC, &[Menu(Action::Dialog(Act::DataMenu))]),
    Top(SHEET, SHEET_CALC, &[Menu(cells(CellsOp::Menu)), Source::Sheet]),
    Top(DATA, DATA_CALC, &[Menu(Action::Dialog(Act::DataMenu))]),
    Top(TOOLS, TOOLS_CALC, &[Menu(spell(Oo::Tools)), Menu(Action::Dialog(Act::DataMenu))]),
    Top(WINDOW, WINDOW_ROWS, &[Source::Windows]),
    Top(HELP, HELP_ROWS, &[Menu(Action::Help(help::Ay::Menu))]),
];
const IMPRESS: &[Top] = &[
    Top(FILE, FILE_IMPRESS, &[Menu(Action::FileMenu)]),
    Top(EDIT, EDIT_IMPRESS, &[Menu(im(Im::ArrangeMenu))]),
    Top(VIEW, VIEW_IMPRESS, &[Menu(im(Im::ViewMenu))]),
    Top(INSERT, INSERT_IMPRESS, &[Menu(im(Im::InsertMenu))]),
    Top(FORMAT, FORMAT_IMPRESS, &[Menu(im(Im::ArrangeMenu))]),
    Top(SLIDE, SLIDE_IMPRESS, &[]),
    Top(SHOW, SHOW_IMPRESS, &[Menu(show(OpX::MenuShow))]),
    Top(TOOLS, TOOLS_SLIDES, &[Menu(spell(Oo::Tools))]),
    Top(WINDOW, WINDOW_ROWS, &[Source::Windows]),
    Top(HELP, HELP_ROWS, &[Menu(Action::Help(help::Ay::Menu))]),
];
const DRAW: &[Top] = &[
    Top(FILE, FILE_DRAW, &[Menu(Action::FileMenu)]),
    Top(EDIT, EDIT_IMPRESS, &[Menu(im(Im::ArrangeMenu))]),
    Top(VIEW, VIEW_DRAW, &[Menu(im(Im::ViewMenu)), Source::Drawing]),
    Top(INSERT, INSERT_DRAW, &[]),
    Top(FORMAT, FORMAT_DRAW, &[Menu(im(Im::ArrangeMenu))]),
    Top(PAGE, PAGE_DRAW, &[]),
    Top(TOOLS, TOOLS_DRAW, &[Menu(spell(Oo::Tools))]),
    Top(WINDOW, WINDOW_ROWS, &[Source::Windows]),
    Top(HELP, HELP_ROWS, &[Menu(Action::Help(help::Ay::Menu))]),
];
/// Documents that are only looked at.
const VIEWER: &[Top] = &[
    Top(FILE, FILE_EMPTY, &[Menu(Action::FileMenu)]),
    Top(EDIT, EDIT_VIEWER, &[]),
    Top(VIEW, VIEW_VIEWER, &[]),
    Top(TOOLS, TOOLS_EMPTY, &[Menu(spell(Oo::Tools))]),
    Top(WINDOW, WINDOW_ROWS, &[Source::Windows]),
    Top(HELP, HELP_ROWS, &[Menu(Action::Help(help::Ay::Menu))]),
];
/// Without a document, or with one that could not be opened.
const EMPTY: &[Top] = &[
    Top(FILE, FILE_EMPTY, &[Menu(Action::FileMenu)]),
    Top(VIEW, VIEW_EMPTY, &[]),
    Top(TOOLS, TOOLS_EMPTY, &[Menu(spell(Oo::Tools))]),
    Top(WINDOW, WINDOW_ROWS, &[Source::Windows]),
    Top(HELP, HELP_ROWS, &[Menu(Action::Help(help::Ay::Menu))]),
];

// ---------- Ventana ----------

/// The open windows come after the orders.
const WINDOW_ROWS: &[Row] = &[Always("Nueva ventana", "", Action::Windows(Win::New)), Own("Mover el documento a otra ventana", Action::Windows(Win::MoveMenu)), Own("", Action::Windows(Win::Move(None))), Always("Cerrar la ventana", "", Action::Windows(Win::Close)), Line, Rest];

// ---------- Archivo ----------

const NEW: Row = Own("Nuevo", Action::NewCustom);
/// Only in RustyOffice, which makes all of them: each program has its own in `NEW`.
const NEW_BOOK: Row = Own("", Action::New);
const NEW_TEXT: Row = Own("", Action::NewDocument);
const NEW_SLIDES: Row = Own("", im(Im::NewPresentation));
const NEW_DRAWING: Row = Own("", od(OpD::New));
const TEMPLATES: Row = Do("Nuevo desde plantilla…", Action::Common(Common::Templates));
const OPEN: Row = Do("Abrir…", Action::Open);
const RECENT: Row = Always("Recientes…", "", Action::RecentMenu(false));
const CLOSE: Row = Do("Cerrar", Action::CloseCurrent);
const CLOSE_ALL: Row = Own("Cerrar todo", file(Fi::CloseAll));
const SAVE: Row = Do("Guardar", Action::Save);
const SAVE_AS: Row = Do("Guardar como…", Action::SaveAs);
const SAVE_COPY: Row = Do("Guardar una copia…", file(Fi::SaveCopy));
const LIGHTER: Row = Do("Guardar una copia más ligera…", file(Fi::Lighter));
const VERSIONS: Row = Do("Versiones…", file(Fi::Versions));
const SAVE_ALL: Row = Own("Guardar todo", file(Fi::SaveAll));
const RELOAD: Row = Own("Recargar", file(Fi::Reload));
const SAVE_TEMPLATE: Row = Do("Guardar como plantilla…", Action::Common(Common::SaveTemplate));
const PASSWORD: Row = Do("Guardar con contraseña…", Action::Password(password::Op::SaveAs));
const PDF: Row = Do("Exportar a PDF…", Action::ExportPdf);
const SIGNED_PDF: Row = Do("Exportar como PDF firmado…", Action::Signing(signing::Op::ExportSigned));
const PAGE_IMAGE: Row = Do("Exportar página como imagen…", file(Fi::PageImage));
const MAIL: Row = Do("Enviar por correo…", Action::Shared(Cmd::Mail));
const PRINT: Row = Do("Imprimir…", Action::Print);
const PROPERTIES: Row = Do("Propiedades…", Action::Herr(Hr::Properties));
const LIBREOFFICE: Row = Do("Ver con LibreOffice", Action::Libreoffice);
const QUIT: Row = Always("Salir", "Ctrl+Q", Action::Menus(Go::Quit));

const MASTER_NEW: Action = Action::Shared(Cmd::Master(crate::ui::shared::master::Op::Create));
const MASTER_CHAPTERS: Action = Action::Shared(Cmd::Master(crate::ui::shared::master::Op::Chapters));
const FILE_WRITER: &[Row] = &[
    NEW, NEW_BOOK, NEW_TEXT, NEW_SLIDES, NEW_DRAWING, TEMPLATES, Do("Nuevas etiquetas…", opens(Open::Labels)), Do("Nuevas tarjetas de visita…", opens(Open::Cards)), OPEN, RECENT, CLOSE, CLOSE_ALL, Line,
    SAVE, SAVE_AS, SAVE_COPY, LIGHTER, SAVE_ALL, SAVE_TEMPLATE, PASSWORD, VERSIONS, RELOAD, Line,
    PDF, SIGNED_PDF, PAGE_IMAGE, Do("Exportar a EPUB…", file(Fi::ExportEpub)), MAIL, Do("Crear una presentación con el esquema", file(Fi::OutlineToSlides)), Do("Crear un documento maestro…", MASTER_NEW), Own("Capítulos del documento maestro…", MASTER_CHAPTERS), Line,
    Always("Comparar documento…", "", wr(Wr::Compare(Task::Compare))), Always("Combinar documento…", "", wr(Wr::Compare(Task::Combine))), Line,
    PRINT, PROPERTIES, Rest, Line,
    LIBREOFFICE, Line, QUIT,
];
const FILE_CALC: &[Row] = &[
    NEW, NEW_BOOK, NEW_TEXT, NEW_SLIDES, NEW_DRAWING, TEMPLATES, Own("", opens(Open::Labels)), Own("", opens(Open::Cards)), OPEN, RECENT, CLOSE, CLOSE_ALL, Line,
    SAVE, SAVE_AS, SAVE_COPY, LIGHTER, SAVE_ALL, SAVE_TEMPLATE, PASSWORD, VERSIONS, RELOAD, Line,
    Always("Importar CSV…", "", data(Da::ImportCsv)), Always("Opciones al guardar como CSV…", "", data(Da::CsvOutput)), Line,
    PDF, SIGNED_PDF, PAGE_IMAGE, MAIL, Line,
    PRINT, PROPERTIES, Rest, Line,
    LIBREOFFICE, Line, QUIT,
];
const FILE_IMPRESS: &[Row] = &[
    NEW, NEW_BOOK, NEW_TEXT, NEW_SLIDES, NEW_DRAWING, TEMPLATES, Own("", opens(Open::Labels)), Own("", opens(Open::Cards)), OPEN, RECENT, CLOSE, CLOSE_ALL, Line,
    SAVE, SAVE_AS, SAVE_COPY, LIGHTER, SAVE_ALL, SAVE_TEMPLATE, PASSWORD, VERSIONS, RELOAD, Line,
    PDF, SIGNED_PDF, Do("Exportar diapositiva como imagen…", im(Im::ExportPng)), Do("Exportar diapositiva como SVG…", od(OpD::Export(true))), Do("Exportar todas como imágenes…", master(OpP::PngAll)), Do("Exportar como vídeo…", master(OpP::Video)), Do("Exportar como GIF o imágenes…", master(OpP::Film)), MAIL, Do("Enviar el esquema a RustyWriter", file(Fi::OutlineToText)), Do("Crear un documento con las diapositivas y sus notas", file(Fi::NotesToText(true))), Do("Crear un documento solo con las notas", file(Fi::NotesToText(false))), Line,
    Always("Comparar con otra presentación…", "", deck(DeckCmd::Versus)), Line,
    PRINT, PROPERTIES, Rest, Line,
    LIBREOFFICE, Line, QUIT,
];
const FILE_DRAW: &[Row] = &[
    NEW, NEW_BOOK, NEW_TEXT, NEW_SLIDES, NEW_DRAWING, TEMPLATES, Own("", opens(Open::Labels)), Own("", opens(Open::Cards)), OPEN, RECENT, CLOSE, CLOSE_ALL, Line,
    SAVE, SAVE_AS, SAVE_COPY, LIGHTER, SAVE_ALL, PASSWORD, VERSIONS, RELOAD, Line,
    PDF, SIGNED_PDF, Own("Rellenar el formulario del PDF…", Action::PdfForm),
    Sub("Exportar como imagen", &[
        Do("Exportar como imagen…", dr(DrawCmd::ImageDialog)), Line,
        Do("Exportar la página como PNG…", od(OpD::Export(false))), Do("Exportar la página como SVG…", od(OpD::Export(true))), Line,
        Do("Exportar la selección como PNG…", dr(DrawCmd::ExportSelection(false))), Do("Exportar la selección como SVG…", dr(DrawCmd::ExportSelection(true))),
    ], &[Menu(Action::FileMenu)]),
    MAIL, Line,
    PRINT, PROPERTIES, Rest, Line,
    LIBREOFFICE, Line, QUIT,
];
const FILE_EMPTY: &[Row] = &[
    NEW, NEW_BOOK, NEW_TEXT, NEW_SLIDES, NEW_DRAWING, TEMPLATES, Own("", opens(Open::Labels)), Own("", opens(Open::Cards)), OPEN, Always("Recientes…", "", Action::RecentMenu(false)), Own("", Action::CloseCurrent), CLOSE_ALL, Line,
    Rest, Line,
    Own("", Action::Libreoffice), Line, QUIT,
];

// ---------- Editar ----------

const UNDO: Row = Always("Deshacer", "Ctrl+Z", Action::Undo);
const REDO: Row = Always("Rehacer", "Ctrl+Y", Action::Redo);
const REPEAT: Row = Always("Repetir la última orden", "Ctrl+Mayús+Y", Action::Shared(Cmd::Repeat));
const CUT: Row = Always("Cortar", "Ctrl+X", Action::Cut);
const COPY: Row = Always("Copiar", "Ctrl+C", Action::Copy);
const PASTE: Row = Always("Pegar", "Ctrl+V", Action::Paste);
const PASTE_SOURCE: Row = Always("Conservar formato de origen", "", Action::PasteAs(Look::Source));
const PASTE_HERE: Row = Always("Usar el formato del destino", "", Action::PasteAs(Look::Here));
/// The cells that were copied, as a sheet inside of the document.
const PASTE_PICTURE: Row = Always("Pegar como imagen", "", object(crate::ui::embedded::Op::Picture));
const PASTE_SHEET: Row = Always("Pegar como hoja incrustada", "", object(crate::ui::embedded::Op::Paste));
const ALL: Row = Always("Seleccionar todo", "Ctrl+A", Action::All);
const FIND: Row = Always("Buscar", "Ctrl+F", Action::Find);
const REPLACE: Row = Always("Reemplazar", "Ctrl+H", Action::Keys(Do::Replace));

const EDIT_WRITER: &[Row] = &[
    UNDO, REDO, REPEAT, Line,
    CUT, COPY, PASTE, PASTE_SOURCE, PASTE_HERE, Always("Pegar sin formato", "Ctrl+Mayús+V", Action::PasteValues), PASTE_SPECIAL, PASTE_PICTURE, PASTE_SHEET, Line,
    ALL, Always("Seleccionar el texto con el mismo formato", "", wm(Wm::Alike)), Line,
    FIND, REPLACE, Always("Ir a la página…", "Ctrl+G", wt(Wt::GoToPage)), Always("Ir al último cambio", "Mayús+F5", crate::ui::habits::habit(crate::ui::habits::Habit::LastChange)), Line,
    Sub("Control de cambios", &[
        Do("Registrar cambios", wr(Wr::Track)), Do("Ver los cambios", wr(Wr::ShowChanges)), Do("Lista de cambios", wl(Am::Changes(ChangeOp::Toggle))), Line,
        Do("Aceptar este cambio", wr(Wr::Decide(true))), Do("Rechazar este cambio", wr(Wr::Decide(false))), Do("Aceptar y pasar al siguiente", wt(Wt::DecideNext(true))), Do("Rechazar y pasar al siguiente", wt(Wt::DecideNext(false))), Line,
        Do("Siguiente cambio", wr(Wr::NextChange(1))), Do("Cambio anterior", wr(Wr::NextChange(-1))), Line,
        Do("Aceptar todos", wr(Wr::DecideAll(true))), Do("Rechazar todos", wr(Wr::DecideAll(false))),
    ], REVIEW),
    // Those of the comment at the cursor come with the rest.
    Sub("Comentarios", &[Do("Nuevo comentario…", wr(Wr::Comment)), Rest], REVIEW), Line,
    CHART_LINKS,
];
/// The kinds that a slide has are asked by its own order.
const PASTE_SPECIAL: Row = Always("Pegado especial…", "", Action::Shared(Cmd::PasteSpecial(Special::Ask)));
const CHART_LINKS: Row = Always("Gráficos vinculados a otros libros…", "", Action::Shared(Cmd::ChartLinks(LinkOp::List)));
const REVIEW: &[Source] = &[Menu(wr(Wr::ReviewMenu))];
/// One of the parts of what was copied, as `habits` has them.
const fn pastes(i: u8) -> Action {
    crate::ui::habits::habit(crate::ui::habits::Habit::PasteOnly(i))
}
const fn quick(q: Quick) -> Action {
    more(More::Quick(q))
}
const EDIT_CALC: &[Row] = &[
    UNDO, REDO, REPEAT, Line,
    CUT, COPY, PASTE, PASTE_SOURCE, PASTE_HERE,
    Sub("Pegar solo", &[Always("Solo valores", "", pastes(0)), Always("Valores y formatos", "", pastes(1)), Always("Fórmulas, sin formatos", "", pastes(2)), Always("Solo formatos", "", pastes(3)), Always("Trasponer", "", pastes(4)), Always("Pegar vínculo", "", pastes(5)), Always("Como imagen", "", hd(Hd::PastePicture))], &[]),
    Always("Pegado especial…", "Ctrl+Mayús+V", Action::PasteValues), Line,
    ALL, Line,
    FIND, REPLACE, Always("Ir a celdas especiales…", "", more(More::Special)), Line,
    Always("Borrar contenido", "Supr", Action::Backspace), Always("Borrar todo", "", quick(Quick::ClearAll)), Always("Borrar comentarios y notas", "", quick(Quick::ClearNotes)), Always("Quitar hipervínculos", "", quick(Quick::ClearLinks)), Always("Borrar parte del contenido…", "", more(More::Clear)), Always("Convertir fórmulas en valores", "", more(More::ToValues)), Always("Convertir textos en números", "", quick(Quick::ToNumbers)), Line,
    Sub("Comentarios", &[
        Always("Comentario siguiente", "", quick(Quick::Comment(true))), Always("Comentario anterior", "", quick(Quick::Comment(false))), Line,
        Always("Mostrar todos los comentarios", "", more(More::Notes(Some(true)))), Always("Ocultar todos los comentarios", "", more(More::Notes(Some(false)))), Always("Eliminar todos los comentarios", "", more(More::Notes(None))),
    ], &[]),
    Sub("Control de cambios", &[
        Do("Registrar cambios", tr(Tr::Record)), Do("Ver los cambios", tr(Tr::Show)), Do("Lista de cambios", tr(Tr::List)), Line,
        Do("Aceptar este cambio", tr(Tr::Here(true))), Do("Rechazar este cambio", tr(Tr::Here(false))), Line,
        Do("Comentario del cambio…", tr(Tr::Note)), Do("Siguiente cambio", tr(Tr::Next(1))), Do("Cambio anterior", tr(Tr::Next(-1))), Line,
        Do("Aceptar todos", tr(Tr::All(true))), Do("Rechazar todos", tr(Tr::All(false))),
    ], &[Menu(tr(Tr::Menu))]),
    Always("Vínculos con otros libros…", "", opens(Open::Books)),
];
const SWAP_FONT: Row = Always("Reemplazar fuente…", "", at_hand(AtHand::SwapFont));
const EDIT_IMPRESS: &[Row] = &[
    UNDO, REDO, REPEAT, Line,
    CUT, COPY, PASTE, PASTE_SOURCE, PASTE_HERE, Always("Pegar con el diseño de aquí", "Ctrl+Mayús+V", Action::PasteValues), Always("Pegado especial…", "", deck(DeckCmd::PasteSpecial)), PASTE_SHEET, Do("Duplicar…", obj(OpO::DuplicateDialog)), Line,
    ALL, Line,
    FIND, REPLACE, Line,
    Do("Eliminar", im(Im::DeleteShapes)), Line,
    CHART_LINKS,
];
const EDIT_VIEWER: &[Row] = &[COPY, ALL, Line, FIND];

// ---------- Ver ----------

const DARK: Row = Always("Tema oscuro", "", Action::Theme);
const ZOOM: Row = Always("Zoom", "", Action::Shared(Cmd::Zoom(Zo::Menu)));
const BUTTONS: Row = Always("Botones de la barra…", "", Action::Shared(Cmd::Buttons));
const FULL: Row = Always("Pantalla completa", "Ctrl+Mayús+J", Action::Shared(Cmd::FullScreen));

const INTERFACE: Row = Sub("Interfaz", &[Always("Menús", "", Action::Ribbon(crate::ui::ribbon::Op::Use(false))), Always("Cinta de opciones", "", Action::Ribbon(crate::ui::ribbon::Op::Use(true)))], &[]);

const PANE: Row = Always("Panel de objetos", "Alt+F10", OBJECTS_PANE);
const VIEW_WRITER: &[Row] = &[
    Do("Reglas", wl(Am::Rulers)), Do("Marcas de formato", wl(Am::Marks)), Do("Límites de las tablas", wl(Am::CellEdges)), Do("Ocultar el blanco entre páginas", wl(Am::Blank)), Line,
    Do("Navegador", wl(Am::Navigator)), Do("Estilos", wl(Am::Styles)), PANE, Rest, Line,
    Own("Dividir ventana", Action::Shared(Cmd::Split)), Do("Vista de lectura", Action::Shared(Cmd::Reading(ReadOp::Toggle))), Always("Leer en voz alta", "Ctrl+Alt+Espacio", Action::Shared(Cmd::Aloud(AloudOp::Read))), Do("Vista web", wl(Am::WebView)), Do("Códigos de los campos", wl(Am::AllCodes)), Line, DARK, INTERFACE, Line, BUTTONS, FULL, ZOOM,
];
const VIEW_CALC: &[Row] = &[
    Do("Líneas de la cuadrícula", more(More::Show(Shows::Gridlines))), Do("Encabezados de filas y columnas", more(More::Show(Shows::Headers))), Always("Barra de fórmulas", "", more(More::FormulaBar)), Do("Valores cero", more(More::Show(Shows::Zeros))), Do("Destacar valores", more(More::Colors)), Do("Resaltar la fila y la columna", hd(Hd::Cross)), PANE, Own("Mostrar las fórmulas", cells(CellsOp::Formulas)), Always("Ver los saltos de página", "", dt(Dt::BreakView)), Always("Diseño de página", "", dt(Dt::PageView)), Line,
    Own("Inmovilizar hasta aquí", Action::Freeze), Own("Inmovilizar la primera fila", cells(CellsOp::FreezeFirst(true))), Own("Inmovilizar la primera columna", cells(CellsOp::FreezeFirst(false))), Own("Dividir ventana", Action::Dialog(Act::Calc(calc_tools::CalcAct::Split))), Always("Vistas personalizadas…", "", dt(Dt::CustomViews)), Rest, Line,
    DARK, INTERFACE, Line, BUTTONS, FULL, ZOOM,
];
const TONES: Row = Sub("Color o escala de grises", &[Always("En color", "", im(Im::Tone(Tone::Color))), Always("En escala de grises", "", im(Im::Tone(Tone::Grey))), Always("En blanco y negro", "", im(Im::Tone(Tone::BlackWhite)))], &[]);
const VIEW_IMPRESS: &[Row] = &[
    Do("Normal", im(Im::Mode(0))), Do("Esquema", im(Im::Mode(3))), Do("Clasificador de diapositivas", im(Im::Mode(1))), Do("Página de notas", im(Im::Mode(4))), Line,
    Do("Patrón de diapositivas", im(Im::Mode(2))), Do("Patrón de notas…", deck(DeckCmd::NotesMaster)), Do("Patrón de documentos…", deck(DeckCmd::HandoutMaster)), Line,
    Always("Notas", "", Action::Notes), Do("Panel de propiedades", thing(ObjectCmd::Properties)), Do("Panel de objetos", thing(ObjectCmd::Pane)), Do("Reglas", dr(DrawCmd::Rulers)), GRID, TONES, Rest, Line,
    DARK, INTERFACE, Line, BUTTONS, FULL, ZOOM, ZOOM_IN, ZOOM_OUT, ZOOM_FIT, ZOOM_CHOSEN,
];
const VIEW_DRAW: &[Row] = &[
    Do("Normal", im(Im::Mode(0))), Do("Patrón", im(Im::Mode(2))), Line,
    Do("Panel de propiedades", thing(ObjectCmd::Properties)), Do("Panel de objetos", thing(ObjectCmd::Pane)), Do("Reglas", dr(DrawCmd::Rulers)), GRID, TONES, Line,
    DARK, INTERFACE, Line, BUTTONS, FULL, ZOOM, ZOOM_IN, ZOOM_OUT, ZOOM_FIT, ZOOM_CHOSEN,
];
const GRID: Row = Always("Rejilla y guías…", "", obj(OpO::Snap(SnapCmd::Menu)));
const ZOOM_IN: Row = Do("Acercar", Action::Zoom(1));
const ZOOM_OUT: Row = Do("Alejar", Action::Zoom(-1));
const ZOOM_FIT: Row = Do("Ajustar a la ventana", Action::Zoom(0));
const ZOOM_CHOSEN: Row = Do("Ver de cerca lo elegido", dr(DrawCmd::ZoomSelection));
const VIEW_VIEWER: &[Row] = &[DARK, Line, FULL, ZOOM];
const VIEW_EMPTY: &[Row] = &[DARK];

// ---------- Insertar ----------

const IMAGE: Row = Always("Imagen…", "", Action::Image);
const CAMERA: Row = Always("Imagen vinculada a celdas…", "", opens(Open::Camera));
const GALLERY: Row = Always("Galería…", "", deck(DeckCmd::Gallery));
const QR: Row = Always("Código QR…", "", Action::Shared(Cmd::Qr));
const FONTWORK: Row = Always("Fontwork…", "", Action::Shared(Cmd::Fontwork));
const DIAGRAM: Row = Always("Diagrama…", "", Action::Shared(Cmd::Diagram));
const EQUATION: Row = Always("Ecuación…", "Alt+=", Action::Equation);
const SIGNATURE: Row = Always("Espacio de firma…", "", Action::Shared(Cmd::Signature(true)));
const CHARACTERS: Row = Always("Caracteres especiales…", "", Action::Herr(Hr::SpecialChars));

/// A document inside another.
macro_rules! objects {
    ($($more:expr),*) => {
        &[
        Always("Hoja de cálculo", "", object(crate::ui::embedded::Op::New(ooxml::embedded::Kind::Sheet))), Always("Texto", "", object(crate::ui::embedded::Op::New(ooxml::embedded::Kind::Text))), Always("objeto::Presentación", "", object(crate::ui::embedded::Op::New(ooxml::embedded::Kind::Slides))), Always("Dibujo", "", object(crate::ui::embedded::Op::New(ooxml::embedded::Kind::Drawing))), Line,
        Always("Desde un archivo…", "", object(crate::ui::embedded::Op::File)), Always("Cargar las imágenes enlazadas…", "", Action::Shared(Cmd::LinkedPictures)), $($more),*
        ]
    };
}
const OBJECT: Row = Sub("Objeto", objects!(), &[]);
const OBJECT_WRITER: Row = Sub("Objeto", objects!(Always("Convertir en texto lo incrustado de otros programas", "", wl(Am::Dissolve))), &[]);
const SECTION_BREAKS: Row = Sub(
    "Salto de sección",
    &[Do("Salto de sección en página siguiente", wr(Wr::SectionBreak)), Do("Salto de sección continuo", wr(Wr::SectionBreakOf(0))), Do("Salto de sección en página par", wr(Wr::SectionBreakOf(1))), Do("Salto de sección en página impar", wr(Wr::SectionBreakOf(2)))],
    &[Menu(Action::InsertMenu)],
);
/// The pencil of texts and sheets.
const PENCILS: Row = Sub("Dibujar a mano", &[
    Always("Lápiz", "", pencil(PencilCmd::Hold(InHand::Pencil))), Always("Rotulador", "", pencil(PencilCmd::Hold(InHand::Marker))), Always("Goma de borrar", "", pencil(PencilCmd::Hold(InHand::Eraser))), Line,
    Always("Color del lápiz", "", pencil(PencilCmd::Colors)), Always("Grosor del lápiz", "", pencil(PencilCmd::Widths)),
], &[]);
const INSERT_WRITER: &[Row] = &[
    Do("Salto de página", Action::PageBreak), Do("Salto de columna", wr(Wr::ColumnBreak)), SECTION_BREAKS, Do("Página en blanco", wt(Wt::BlankPage)), Do("Portada…", wt(Wt::Cover)), Do("Quitar la portada", wt(Wt::RemoveCover)), Line,
    Do("Imagen…", Action::Image), Do("Gráfico…", opens(Open::NewChart)), Do("Ecuación…", Action::Equation), Do("Forma…", wl(Am::ShapesMenu)), Do("Cuadro de texto", wl(Am::Draw(0))), PENCILS, DIAGRAM, FONTWORK, QR, Do("Línea horizontal", wt(Wt::Line)), Do("Documento…", wl(Am::InsertDocument)), OBJECT_WRITER, SIGNATURE, Line,
    Do("Hipervínculo…", wr(Wr::Link)), Do("Marcador y referencia…", wr(Wr::Bookmarks)), Do("Comentario…", wr(Wr::Comment)), Do("Nota al pie", wr(Wr::Note(false))), Do("Nota al final", wr(Wr::Note(true))), Do("Leyenda…", wl(Am::Legend)), Do("Índices, referencias y citas…", wl(Am::ReferencesMenu)), Line,
    Do("Caracteres especiales…", wr(Wr::SpecialChars)), Do("Campos y primera página…", wr(Wr::FieldsMenu)), Do("Campos de formulario…", Action::Shared(Cmd::Form(Fo::Menu))), Always("Encabezado…", "", Action::OpenHeaderFooter(false)), Always("Pie y número de página…", "", Action::OpenHeaderFooter(true)), Do("Secciones con nombre…", wl(Am::NamedSections)), Do("Sobre…", opens(Open::Envelope)), Rest,
];
const INSERT_CALC: &[Row] = &[
    IMAGE, CAMERA, Always("Gráfico", "", Action::ChartMenu), Always("Gráficos recomendados…", "", data(Da::Advised)), Do("Minigráficos", dt(Dt::Menu(Group::Sparklines))), Do("Insertar forma", dt(Dt::Menu(Group::Shapes))), PENCILS, Do("Insertar control", dt(Dt::Menu(Group::Controls))), Always("Casillas en las celdas", "", more(More::Checkboxes(true))), Always("Quitar las casillas", "", more(More::Checkboxes(false))), Always("Ecuación…", "", Action::Equation), DIAGRAM, FONTWORK, QR, OBJECT, SIGNATURE, Line,
    Own("Tabla dinámica…", data(Da::Pivot)), Do("Segmentación de datos…", dt(Dt::Slicers)), Own("Escala de tiempo…", dt(Dt::Timelines)), Own("", dt(Dt::SlicerSettings)), Own("Tabla…", dt(Dt::Table(0))), Own("Diseño de tabla…", dt(Dt::Table(1))), Own("Convertir en rango", dt(Dt::Table(2))), Line,
    Always("Asistente de funciones…", "Ctrl+F2", opens(Open::FunctionWizard)), Always("Autosuma", "Alt+=", Action::Sum), Sub("Nombres", &[
        Do("Gestionar nombres…", opens(Open::Names)), Always("Insertar un nombre…", "", more(More::Names)), Always("Crear nombres con los títulos…", "", more(More::Titles)),
    ], &[Menu(Action::Dialog(Act::DataMenu))]), CHARACTERS, Line,
    Own("Insertar comentario…", opens(Open::Thread)), Own("Insertar nota…", opens(Open::Note)), Own("Insertar hipervínculo…", opens(Open::Link)), Rest, Line,
    Always("Encabezado…", "", Action::OpenHeaderFooter(false)), Always("Pie y número de página…", "", Action::OpenHeaderFooter(true)),
];
const PENS: [Row; 3] = [Always("Curva", "", curve(CurveCmd::Pen(0))), Always("Polígono", "", curve(CurveCmd::Pen(1))), Always("Polilínea", "", curve(CurveCmd::Pen(2)))];
const MORE_SHAPES: Row = Always("Más formas…", "", deck(DeckCmd::Shapes));
const BY_HAND: Row = Sub("Dibujar a mano", &[Always("Lápiz", "", at_hand(AtHand::Pen(0))), Always("Marcador", "", at_hand(AtHand::Pen(1))), Line, Always("Color del lápiz", "", at_hand(AtHand::PenColors))], &[]);
const ZOOMS: Row = Sub("Zoom", &[Always("Zoom de resumen…", "", deck(DeckCmd::SummaryZoom)), Always("Zoom de sección…", "", deck(DeckCmd::SectionZoom)), Always("Zoom de diapositiva…", "", deck(DeckCmd::Zoom)), Line, Always("Actualizar las imágenes de los zooms", "", deck(DeckCmd::RenewZooms))], &[]);
const INSERT_IMPRESS: &[Row] = &[
    Do("Imagen…", Action::Image), GALLERY, Do("Audio o vídeo…", show(OpX::InsertMedia)), Do("Gráfico…", opens(Open::NewChart)), Do("Tabla…", Action::TableMenu), Do("Cuadro de texto", show(OpX::Place(crate::ui::impress::TEXT_BOX))), EQUATION, DIAGRAM, FONTWORK, QR, OBJECT, Line,
    Sub("Forma", &[
        Do("Línea", show(OpX::Place(5))), Do("Flecha", show(OpX::Place(4))), Do("Conector con flecha", show(OpX::Place(6))), Line,
        Do("Rectángulo", show(OpX::Place(0))), Do("Rectángulo redondeado", show(OpX::Place(1))), Do("Elipse", show(OpX::Place(2))), Do("Triángulo", show(OpX::Place(3))), Line,
        PENS[0], PENS[1], PENS[2], Line,
        Rest, MORE_SHAPES,
    ], &[Menu(im(Im::InsertMenu))]), BY_HAND, Line,
    Do("Comentario nuevo…", obj(OpO::NewComment)), Do("Comentarios…", obj(OpO::Comments)), Always("Hipervínculo…", "Ctrl+K", Action::Herr(Hr::Link)), ZOOMS, CHARACTERS, Line,
    Do("Campo…", deck(DeckCmd::FieldMenu)), Do("Encabezado y pie de página…", master(OpP::Footer)),
];
const INSERT_DRAW: &[Row] = &[
    IMAGE, GALLERY, Always("Gráfico…", "", opens(Open::NewChart)), Always("Tabla…", "", Action::TableMenu), Always("Cuadro de texto", "", od(OpD::Herr(TOOL_TEXT))), EQUATION, DIAGRAM, FONTWORK, QR, Always("Audio o vídeo…", "", show(OpX::InsertMedia)), OBJECT, Line,
    Sub("menú::Líneas", &[
        Always("Línea", "", od(OpD::Herr(1))), Always("Flecha", "", od(OpD::Herr(2))), Always("Línea de cota", "", dr(DrawCmd::MeasureTool)), Always("Línea a mano alzada", "", od(OpD::Herr(4))), Line,
        PENS[0], PENS[1], PENS[2],
    ], &[]), BY_HAND,
    Sub("Forma", &[Always("Rectángulo", "", od(OpD::Herr(5))), Always("Elipse", "", od(OpD::Herr(6))), Always("Formas básicas", "", od(OpD::ShapesMenu)), MORE_SHAPES], &[]),
    Sub("menú::Conector", &[Always("menú::Conector", "", od(OpD::Herr(3))), Always("Tipo de conector", "", dr(DrawCmd::ConnectorMenu))], &[]), Line,
    Always("Comentario nuevo…", "Ctrl+Alt+C", obj(OpO::NewComment)), Always("Comentarios…", "", obj(OpO::Comments)), Always("Hipervínculo…", "Ctrl+K", Action::Herr(Hr::Link)), CHARACTERS, Line,
    Always("Campo…", "", deck(DeckCmd::FieldMenu)), Always("Encabezado y pie de página…", "", master(OpP::Footer)),
];
/// Place of the text box among the tools of the drawings.
const TOOL_TEXT: u8 = 8;

// ---------- Formato ----------

const BOLD: Row = Always("Negrita", "Ctrl+B", Action::Bold);
const ITALIC: Row = Always("Cursiva", "Ctrl+I", Action::Italic);
const UNDERLINE: Row = Always("Subrayado", "Ctrl+U", Action::Underline);
const STRIKE: Row = Always("Tachado", "Ctrl+5", Action::Strike);
const BRUSH: Row = Always("Copiar formato", "", letter(Le::Brush));
const PASTE_LOOK: Row = Always("Pegar formato", "", letter(Le::PasteLook));
const CLEAR: Row = Always("Quitar formato", "Ctrl+M", Action::ClearFormat);
const LEFT: Row = Always("Alinear a la izquierda", "", Action::HAlign(0));
const CENTER: Row = Always("Centrar", "", Action::HAlign(1));
const RIGHT: Row = Always("Alinear a la derecha", "", Action::HAlign(2));
const JUSTIFY: Row = Always("Justificar", "", Action::HAlign(3));
const TO_RIGHT: Row = Always("De izquierda a derecha", "", wl(Am::Direction(false)));
const TO_LEFT: Row = Always("De derecha a izquierda", "", wl(Am::Direction(true)));
const BULLETS: Row = Always("Lista con viñetas", "", Action::ListText(false));
const NUMBERS: Row = Always("Lista numerada", "", Action::ListText(true));
const MORE_INDENT: Row = Always("Aumentar la sangría", "", Action::Indent(1));
const LESS_INDENT: Row = Always("Reducir la sangría", "", Action::Indent(-1));
const FONT: Row = Always("Tipo de letra", "", Action::FontsMenu);
const SIZE: Row = Always("Tamaño de la letra", "", Action::MenuSize);
const BIGGER: Row = Always("Letra más grande", "", Action::Size(1));
const SMALLER: Row = Always("Letra más pequeña", "", Action::Size(-1));
const TEXT_COLOR: Row = Always("Color de la letra", "", Action::MenuColor(false));
/// Style, height and case of the letters: the rest of that menu goes at the end.
const TEXT: Row = Sub("Texto", &[
    BOLD, ITALIC, UNDERLINE, STRIKE, Do("Subrayado doble", letter(Le::DoubleUnderline)), Line,
    Do("Superíndice", letter(Le::Position(1))), Do("Subíndice", letter(Le::Position(-1))), Line,
    FONT, SIZE, BIGGER, SMALLER, TEXT_COLOR, Line,
    Do("Versalitas", letter(Le::SmallCaps)), Do("Todo en mayúsculas", letter(Le::Caps)), Rest,
], &[Menu(letter(Le::Menu))]);
const PICTURE: Row = Always("Formato de imagen…", "", opens(Open::Picture));
const CUT_OUT: Row = Always("Quitar el fondo…", "", Action::Shared(Cmd::CutOut));
const RECOLOR: Row = Always("Reemplazar colores…", "", Action::Shared(Cmd::Recolor));
const FILTER: Row = Always("Efectos de la imagen…", "", Action::Shared(Cmd::Filter));
const IMAGE_MAP: Row = Always("Mapa de imagen…", "", Action::Shared(Cmd::ImageMap));
const LETTERS: Row = Always("Carácter…", "", letter(Le::Dialog));

const FORMAT_WRITER: &[Row] = &[
    TEXT, Sub("Alinear", &[LEFT, CENTER, RIGHT, JUSTIFY, Line, TO_RIGHT, TO_LEFT], &[]), Always("Interlineado", "", Action::LineSpacingMenu),
    Sub("Listas", &[
        BULLETS, NUMBERS, Always("Entrada sin número", "", Action::Lists(Li::NoNumber)), Always("Sin lista", "", Action::Keys(Do::RemoveList)), Line,
        Always("Lista de varios niveles y otros estilos", "", Action::Lists(Li::Menu)), Always("Lista a medida…", "", Action::Lists(Li::Custom)), Line,
        MORE_INDENT, LESS_INDENT,
    ], &[]), Line,
    BRUSH, PASTE_LOOK, CLEAR, Line,
    LETTERS, Always("Párrafo…", "", wr(Wr::Paragraph)), Always("Tabulaciones…", "", wl(Am::TabStops)), Always("Letra capital…", "", wl(Am::DropCap)), Always("Guía fonética…", "", wl(Am::Ruby)), Always("Color de resaltado del texto", "", Action::MenuColor(true)), Always("Color de fondo del párrafo", "", wm(Wm::ShadeMenu)), Always("Estilo del párrafo", "", Action::StylesMenu), PICTURE, CUT_OUT, RECOLOR, FILTER, IMAGE_MAP, Always("Alinear y distribuir", "", wm(Wm::AlignMenu)), Line,
    Always("Formato de página…", "", wl(Am::PageFormat)), Always("Configurar página…", "", Action::PageMenu), Always("Columnas…", "", wr(Wr::ColumnsMenu)), Always("Marca de agua…", "", wl(Am::Watermark)), Always("Colores y fuentes…", "", wt(Wt::Colors)),
];
const FORMAT_CALC: &[Row] = &[
    Sub("Texto", &[
        BOLD, ITALIC, UNDERLINE, STRIKE, Line,
        FONT, SIZE, BIGGER, SMALLER, TEXT_COLOR, Line,
        Always("minúsculas", "", more(More::Case(LetterCase::Lower))), Always("MAYÚSCULAS", "", more(More::Case(LetterCase::Upper))), Always("Tipo oración", "", more(More::Case(LetterCase::Sentence))), Always("Poner En Mayúsculas Cada Palabra", "", more(More::Case(LetterCase::Title))), Always("iNVERTIR mAYÚSCULAS y minúsculas", "", more(More::Case(LetterCase::Toggle))),
    ], &[]),
    Sub("Alinear", &[LEFT, CENTER, RIGHT, JUSTIFY, Line, Always("Alinear arriba", "", Action::VAlign(0)), Always("Centrar en vertical", "", Action::VAlign(1)), Always("Alinear abajo", "", Action::VAlign(2)), Line, Always("Ajustar el texto a la celda", "", Action::WrapText), Line, MORE_INDENT, LESS_INDENT], &[]),
    Sub("Orientación del texto", &[
        Always("Inclinado hacia arriba", "", quick(Quick::Turn(45))), Always("Inclinado hacia abajo", "", quick(Quick::Turn(-45))), Always("Letras una debajo de otra", "", quick(Quick::Turn(255))), Always("Girar el texto hacia arriba", "", quick(Quick::Turn(90))), Always("Girar el texto hacia abajo", "", quick(Quick::Turn(-90))), Line,
        Always("Texto horizontal", "", quick(Quick::Turn(0))),
    ], &[]),
    Always("Párrafo…", "", obj(OpO::Paragraph)), Always("Formato de número", "", Action::FormatMenu), Always("Más decimales", "", Action::Decimals(1)), Always("Menos decimales", "", Action::Decimals(-1)), Line,
    BRUSH, PASTE_LOOK, CLEAR, Line,
    Do("Formato de celdas…", opens(Open::Format)), Always("Bordes", "", Action::BordersMenu), Always("Color de fondo", "", Action::MenuColor(true)), 
    Sub("Combinar celdas", &[Always("Combinar o separar celdas", "", Action::Merge), Always("Combinar cada fila", "", quick(Quick::Merge { rows: true })), Always("Combinar sin centrar", "", quick(Quick::Merge { rows: false })), Always("Separar celdas", "", quick(Quick::Unmerge))], &[]), Line,
    Sub("Filas", &[Always("Alto de fila…", "", cells(CellsOp::Size(true))), Always("Alto óptimo", "", cells(CellsOp::Optimal(true))), Line, Always("Ocultar filas", "", Action::Hide(true, true)), Always("Mostrar filas", "", Action::Hide(true, false))], &[]),
    Sub("menú::Columnas", &[Always("Ancho de columna…", "", cells(CellsOp::Size(false))), Always("Ancho óptimo", "", cells(CellsOp::Optimal(false))), Always("Ancho predeterminado…", "", more(More::UsualWidth)), Line, Always("Ocultar columnas", "", Action::Hide(false, true)), Always("Mostrar columnas", "", Action::Hide(false, false))], &[]), Line,
    Do("Formato condicional…", opens(Open::Conditional)), Do("Nueva regla condicional…", opens(Open::NewConditional)), Do("Formato de tabla…", dt(Dt::Autoformat)), Always("Estilo de la celda", "", Action::StylesMenu), Always("Colores y fuentes…", "", more(More::Theme)), PICTURE, CUT_OUT, RECOLOR, FILTER, OBJECTS, Line,
    Always("Configurar página…", "", Action::PageMenu), Do("Formato de página…", opens(Open::SheetPaper)), Do("Imprimir títulos y cuadrícula…", opens(Open::SheetPrint)), Do("Definir área de impresión", Action::Dialog(Act::DoSheet(SheetOp::Area(true)))), Own("Quitar área de impresión", Action::Dialog(Act::DoSheet(SheetOp::Area(false)))),
];
const OBJECTS: Row = Sub("Organizar", &[
    Do("Traer al frente", ob(Ask::Order(Order::Front))), Do("Adelante un puesto", ob(Ask::Order(Order::Forward))), Do("Atrás un puesto", ob(Ask::Order(Order::Backward))), Do("Enviar al fondo", ob(Ask::Order(Order::Back))), Line,
    Do("Alinear y distribuir", dt(Dt::Menu(Group::Align))), Do("Agrupar", ob(Ask::Group)), Do("Desagrupar", ob(Ask::Ungroup)), Line,
    Do("Ajustar a la celda", ob(Ask::FitCell)), Do("Al cambiar las celdas", dt(Dt::Menu(Group::Hold))), Do("Posición y tamaño…", ob(Ask::Place)), Do("Duplicar", ob(Ask::Duplicate)), Do("Mover a otra hoja", hd(Hd::SheetsMenu)), Line,
    Do("Seleccionar objetos", ob(Ask::Arrow)),
], &[Menu(dt(Dt::Menu(Group::Arrange)))]);
const PLACE: Row = Do("Posición, tamaño y efectos…", obj(OpO::Format(0)));
const PROTECT: Row = Always("Proteger posición y tamaño", "", obj(OpO::Protect));
const ORDER: Row = Sub("Organizar", &[
    Do("Traer al frente", im(Im::ToFront(true))), Do("Adelante un puesto", obj(OpO::Step(true))), Do("Atrás un puesto", obj(OpO::Step(false))), Do("Enviar al fondo", im(Im::ToFront(false))), Line,
    Do("Delante de un objeto…", obj(OpO::Beside(true))), Do("Detrás de un objeto…", obj(OpO::Beside(false))), Do("Invertir el orden", dr(DrawCmd::Reverse)), Line,
    Do("Cambiar la forma…", thing(ObjectCmd::ChangeShape)), Do("Unir los textos en un cuadro", thing(ObjectCmd::JoinTexts)), Do("Convertir en imagen", thing(ObjectCmd::ToPicture)), Do("Convertir en diagrama…", Action::Shared(Cmd::ToDiagram)), Do(usual::NAME, usual::ORDER),
], ARRANGE);
const ALIGN_SHAPES: Row = Do("Alinear y distribuir…", od(OpD::AlignMenu));
const TURN: Row = Sub("Girar y voltear", &[Do("Girar 90° a la derecha", im(Im::Rotate(90))), Do("Girar 90° a la izquierda", im(Im::Rotate(-90))), Line, Do("Voltear horizontalmente", od(OpD::Flip(true))), Do("Voltear verticalmente", od(OpD::Flip(false))), Line, Do("Inclinar…", curve(CurveCmd::Slant))], ARRANGE);
const GROUP: Row = Sub("Grupo", &[Do("Agrupar", im(Im::Group)), Do("Desagrupar", im(Im::Ungroup)), Line, Do("Entrar en el grupo", obj(OpO::EnterGroup)), Do("Salir del grupo", obj(OpO::LeaveGroup))], ARRANGE);
const CURVES: Row = Always("Curvas y puntos…", "", curve(CurveCmd::Menu));
const COMBINE: Row = Sub("Combinar formas", &[
    Do("forma::Unir", curve(CurveCmd::Combine(0))), Do("forma::Restar", curve(CurveCmd::Combine(1))), Do("forma::Intersecar", curve(CurveCmd::Combine(2))), Do("forma::Combinar", curve(CurveCmd::Combine(3))), Do("Fragmentar", curve(CurveCmd::Fragment)), Line,
    Do("Disolvencia…", curve(CurveCmd::Blend)),
], &[Menu(curve(CurveCmd::CombineMenu))]);
/// Colours taken from the slide.
const DROPPER: Row = Sub("Cuentagotas", &[Always("Cuentagotas para el relleno", "", thing(ObjectCmd::Dropper(DropTo::Fill))), Always("Cuentagotas para la letra", "", thing(ObjectCmd::Dropper(DropTo::Letters))), Always("Cuentagotas para el contorno", "", thing(ObjectCmd::Dropper(DropTo::Outline)))], &[]);
const CROP: Row = Do("Recortar imagen", obj(OpO::Crop));
const CLICK: Row = Do("Acción al hacer clic…", obj(OpO::ClickAction));
const ARRANGE: &[Source] = &[Menu(im(Im::ArrangeMenu))];
const ALIGN_TEXT: Row = Sub("Alinear", &[LEFT, CENTER, RIGHT, JUSTIFY, Line, TO_RIGHT, TO_LEFT], &[]);
const SLIDE_LISTS: Row = Sub("Listas", &[BULLETS, NUMBERS, Always("Lista de varios niveles y otros estilos", "", obj(OpO::ListMenu)), Line, MORE_INDENT, LESS_INDENT], &[]);

const FORMAT_IMPRESS: &[Row] = &[
    TEXT, ALIGN_TEXT, SLIDE_LISTS, Line,
    BRUSH, PASTE_LOOK, Do("Estilo de objeto…", thing(ObjectCmd::Style)), Do("Guardar como estilo…", thing(ObjectCmd::NewStyle)), Line,
    LETTERS, Always("Párrafo…", "", obj(OpO::Paragraph)), SWAP_FONT, Line,
    PLACE, PROTECT, Always("Color de fondo", "", Action::MenuColor(true)), Always("Área…", "", dr(DrawCmd::AreaDialog)), Always("Color del contorno", "", im(Im::OutlineMenu)), Always("Línea…", "", dr(DrawCmd::LineDialog)), DROPPER, CROP, PICTURE, CUT_OUT, RECOLOR, FILTER, IMAGE_MAP, Always("Reproducción del audio o vídeo…", "", show(OpX::MediaOptions)), CLICK, Line,
    ORDER, ALIGN_SHAPES, TURN, GROUP, CURVES, COMBINE, Rest,
];
const FORMAT_DRAW: &[Row] = &[
    TEXT, ALIGN_TEXT, Sub("Listas", &[BULLETS, NUMBERS], &[]), Line,
    BRUSH, PASTE_LOOK, Do("Estilo de objeto…", thing(ObjectCmd::Style)), Do("Guardar como estilo…", thing(ObjectCmd::NewStyle)), Line,
    LETTERS, Always("Párrafo…", "", obj(OpO::Paragraph)), SWAP_FONT, Line,
    PLACE, PROTECT,
    Sub("Área", &[Always("Área…", "", dr(DrawCmd::AreaDialog)), Always("Color de fondo", "", Action::MenuColor(true)), Always("Estilo de relleno…", "", dr(DrawCmd::FillMenu)), Always("Rellenar con una imagen…", "", dr(DrawCmd::PictureFill))], &[]),
    Sub("Línea", &[Always("Línea…", "", dr(DrawCmd::LineDialog)), Always("Color del contorno", "", im(Im::OutlineMenu)), Always("Grosor de la línea", "", od(OpD::WidthMenu)), Always("Estilo de la línea", "", od(OpD::DashMenu)), Always("Puntas de flecha", "", od(OpD::ArrowheadsMenu)), Always("Línea de cota…", "", dr(DrawCmd::MeasureDialog))], &[]), DROPPER, CROP, PICTURE, CUT_OUT, RECOLOR, FILTER, IMAGE_MAP, CLICK, Line,
    ORDER, ALIGN_SHAPES, TURN, GROUP, CURVES, COMBINE, Rest,
];

// ---------- Tabla, Hoja, Datos, Diapositiva, Presentación, Página ----------

const TABLE_WRITER: &[Row] = &[
    Do("Insertar tabla", Action::TableMenu), Always("Insertar tabla a medida…", "", opens(Open::NewTable)), Line,
    Sub("Insertar", &[
        Do("Insertar fila encima", wl(Am::TableBefore(false))), Do("Insertar fila debajo", Action::TableCells(false, false)), Do("Insertar columna a la izquierda", wl(Am::TableBefore(true))), Do("Insertar columna a la derecha", Action::TableCells(true, false)), Line,
        Do("Insertar varias filas o columnas…", wt(Wt::InsertMany)),
    ], TABLES),
    Sub("Eliminar", &[Do("Eliminar fila", Action::TableCells(false, true)), Do("Eliminar columna", Action::TableCells(true, true)), Do("Eliminar tabla", Action::RemoveTable)], TABLES),
    Do("Seleccionar", wt(Wt::SelectMenu)), Line,
    Do("Combinar celdas", wl(Am::Merge)), Do("Dividir celda…", wl(Am::Divide)), Do("Dividir tabla", wl(Am::SplitTable)), Do("Unir con la tabla siguiente", wl(Am::JoinTables)), Line,
    Sub("Tamaño", &[Do("Ancho de columna y alto de fila…", wl(Am::TableSize)), Do("Ancho óptimo de las columnas", wt(Wt::FitColumns)), Do("Ajustar la tabla a la página", wm(Wm::FitWindow)), Do("Distribuir columnas", wl(Am::Distribute(true))), Do("Distribuir filas", wl(Am::Distribute(false)))], TABLES), Line,
    Do("Convertir texto en tabla…", wl(Am::TextToTable)), Do("Convertir tabla en texto…", wl(Am::TableToText)), Line,
    Do("Fórmula…", wl(Am::TableFormula)), Do("Actualizar fórmulas", wl(Am::UpdateFormulas)), Do("Ordenar filas…", wl(Am::Sort)), Always("Reconocer números al escribir", "", wl(Am::TableNumbers)), Line,
    Do("Estilo de tabla…", wl(Am::TableAutoFormat)), Do("Bordes…", wl(Am::TableBorders)), Do("Márgenes de las celdas…", wl(Am::CellMargins)), Do("Propiedades de celda", wl(Am::CellsMenu)), Do("Propiedades de la tabla…", wl(Am::TableProps)),
];
const TABLES: &[Source] = &[Source::Table];
const SHEET_CALC: &[Row] = &[
    Do("Insertar celdas…", cells(CellsOp::Insert)), Do("Eliminar celdas…", cells(CellsOp::Delete)),
    Sub("Filas", &[Always("Insertar filas encima", "", Action::Rows(1)), Always("Insertar filas debajo", "", Action::Rows(2)), Always("Eliminar filas", "", Action::Rows(-1))], &[]),
    Sub("menú::Columnas", &[Always("Insertar columnas a la izquierda", "", Action::Columns(1)), Always("Insertar columnas a la derecha", "", Action::Columns(2)), Always("Eliminar columnas", "", Action::Columns(-1))], &[]),
    Always("Saltos de página", "", dt(Dt::Menu(Group::Breaks))), Line,
    Always("Insertar hoja", "Mayús+F11", Action::NewSheet), Do("Insertar hojas de un archivo…", more(More::FromFile)), Do("Eliminar hoja", Action::RemoveSheet(0)), Do("Cambiar nombre…", Action::RenameSheet(0)), Always("Duplicar hoja", "", crate::ui::habits::habit(crate::ui::habits::Habit::DuplicateSheet)), Do("Mover o copiar…", opens(Open::MoveSheet(0))), Do("Color de pestaña…", opens(Open::SheetColor(0))), Do("Ocultar hoja", Action::Dialog(Act::DoSheet(SheetOp::Hide(0)))), Own("Mostrar hojas ocultas…", opens(Open::ShowSheets)), Own("Hoja de derecha a izquierda", cells(CellsOp::RightToLeft)), Line,
    Sub("Rellenar celdas", &[
        Do("Rellenar hacia abajo", cells(CellsOp::Fill(Side::Down))), Do("Rellenar hacia la derecha", cells(CellsOp::Fill(Side::Right))), Do("Rellenar hacia arriba", cells(CellsOp::Fill(Side::Up))), Do("Rellenar hacia la izquierda", cells(CellsOp::Fill(Side::Left))), Line,
        Do("Rellenar serie…", cells(CellsOp::Series)), Always("Relleno rápido", "Ctrl+Alt+E", more(More::FlashFill)), Always("Números al azar…", "", more(More::Random)), Always("Desordenar las filas", "", more(More::Shuffle)),
    ], &[Menu(cells(CellsOp::Menu))]), Rest, Line,
    Do("Volver a calcular", cells(CellsOp::Recalculate)), Do("Opciones de cálculo…", cells(CellsOp::Calculation)),
];
const DATA_CALC: &[Row] = &[
    Do("Ordenar…", opens(Open::Sort)), Always("Ordenar de menor a mayor", "", Action::Sort(false)), Always("Ordenar de mayor a menor", "", Action::Sort(true)), Line,
    Own("Filtrar", Action::Filter), Do("Filtro estándar…", opens(Open::Standard(u32::MAX))), Do("Más filtros", dt(Dt::Menu(Group::Filter))),
    Sub("Filtrar por esta celda", &[Always("Por el valor de la celda", "", hd(Hd::Filter(Alike::Value))), Always("Por el color de la celda", "", hd(Hd::Filter(Alike::Background))), Always("Por el color de la letra", "", hd(Hd::Filter(Alike::Letters)))], &[]), Line,
    Do("Validación de datos…", opens(Open::Validation)), Always("Seleccionar los datos no válidos", "", more(More::Invalid)), Do("Quitar duplicados…", opens(Open::Duplicates)), Always("Quitar las filas vacías", "", hd(Hd::EmptyRows)), Always("Quitar los espacios sobrantes", "", hd(Hd::Trim)), Do("Texto en columnas…", opens(Open::Columns)), Do("Formulario…", opens(Open::DataForm)), Do("Subtotales…", data(Da::Subtotals)), Line,
    Sub("Agrupar y esquema", &[
        Do("Agrupar filas", data(Da::Group(true))), Do("Agrupar columnas", data(Da::Group(false))), Do("Desagrupar filas", data(Da::Ungroup(true))), Do("Desagrupar columnas", data(Da::Ungroup(false))), Line,
        Do("Ocultar detalle", data(Da::Detail(false))), Do("Mostrar detalle", data(Da::Detail(true))), Line, Do("Esquema automático", data(Da::AutoOutline)), Do("Quitar el esquema", data(Da::RemoveOutline)),
    ], &[Menu(Action::Dialog(Act::DataMenu))]),
    Always("Hoja de previsión…", "", dt(Dt::Forecast)),
    Always("Traer datos de HTML o XML…", "", data(Da::FromFile)), Always("Traer datos de una dirección web…", "", data(Da::FromWeb)), Always("Actualizar todo", "", data(Da::RefreshAll(false))), Always("Orígenes de los datos…", "", opens(Open::Sources)),
    // What the pivot table at the cursor can do.
    Sub("Tabla dinámica", &[
        Own("Tabla dinámica…", data(Da::Pivot)), Do("Actualizar", data(Da::Refresh)), Do("Quitar la tabla dinámica", data(Da::RemovePivot)), Line,
        Do("Diseño de la tabla dinámica…", data(Da::DDesign)),
        Always("Páginas de filtro de informe…", "", data(Da::FilterPages)),
        Do("Mostrar u ocultar el detalle", data(Da::Collapse)), Do("Ver las filas de este valor", data(Da::Behind)), Do("Ordenar el campo…", data(Da::DOrder)), Do("Agrupar el campo…", data(Da::DGroups(true))), Do("Desagrupar el campo", data(Da::DGroups(false))), Do("Campo calculado…", data(Da::DFormula(true))), Line,
        Own("Gráfico dinámico", dt(Dt::Table(3))), Own("Tipo de gráfico dinámico", dt(Dt::Table(4))),
    ], &[Menu(Action::Dialog(Act::DataMenu))]),
    // Whatever has no other place.
    Rest,
];
const SLIDE_IMPRESS: &[Row] = &[
    Always("Diapositiva nueva", "Ctrl+M", im(Im::NewSlideMenu)), Always("Duplicar", "Ctrl+D", im(Im::Duplicate)), Always("Eliminar", "", im(Im::DeleteSlide)), Always("Mostrar u ocultar", "", im(Im::Hide)), Line,
    Always("Importar diapositivas…", "", deck(DeckCmd::Import)), Always("Álbum de fotos…", "", deck(DeckCmd::Album)), Always("Diapositiva resumen", "", deck(DeckCmd::Summary)), Always("Expandir la diapositiva", "", deck(DeckCmd::Expand)), Line,
    Always("Subir un puesto", "Ctrl+Mayús+Arriba", deck(DeckCmd::MoveOne(true))), Always("Bajar un puesto", "Ctrl+Mayús+Abajo", deck(DeckCmd::MoveOne(false))), Always("Mover al principio", "", deck(DeckCmd::MoveTo(true))), Always("Mover al final", "", deck(DeckCmd::MoveTo(false))), Always("Ir a la diapositiva…", "", deck(DeckCmd::GoTo)),
    Sub("menú::Sección", &[
        Always("Añadir una sección…", "", deck(DeckCmd::Section(SectionCmd::Add))), Always("Cambiar el nombre…", "", deck(DeckCmd::Section(SectionCmd::Rename))), Always("Subir la sección", "", deck(DeckCmd::Section(SectionCmd::Move(true)))), Always("Bajar la sección", "", deck(DeckCmd::Section(SectionCmd::Move(false)))), Line,
        Always("Plegar o desplegar la sección", "", deck(DeckCmd::Section(SectionCmd::Fold))), Always("Plegar todas las secciones", "", deck(DeckCmd::Section(SectionCmd::FoldAll(true)))), Always("Desplegar todas las secciones", "", deck(DeckCmd::Section(SectionCmd::FoldAll(false)))), Line,
        Always("Quitar la sección sin sus diapositivas", "", deck(DeckCmd::Section(SectionCmd::Remove))), Always("Eliminar la sección y sus diapositivas", "", deck(DeckCmd::Section(SectionCmd::Delete))),
    ], &[]), Line,
    Always("Diseño de esta diapositiva", "", im(Im::LayoutMenu)), Always("Restablecer la diapositiva", "", deck(DeckCmd::Reset)), Always("Diseños de diapositiva…", "", master(OpP::Designs)), Always("Fondo…", "", master(OpP::BackgroundMenu)), Always("Colores y fuentes…", "", master(OpP::Colors)), Always("Propiedades de la diapositiva…", "", deck(DeckCmd::Properties)), Line,
    Always("Transición", "", im(Im::TransitionMenu)), Always("Animación", "", im(Im::AnimationMenu)),
];
const SHOW_IMPRESS: &[Row] = &[
    Do("Desde el principio", Action::Present), Do("Desde la diapositiva actual", Action::PresentHere), Do("En una ventana", show(OpX::InWindow)), Line,
    Do("Ensayar los tiempos", show(OpX::Rehearse)),
    Sub("Grabar", &[
        Do("Grabar desde el principio", show(OpX::Record(false))), Do("Grabar desde la diapositiva actual", show(OpX::Record(true))), Line,
        Do("Borrar la grabación de esta diapositiva", show(OpX::ClearRecorded(false))), Do("Borrar la grabación de todas las diapositivas", show(OpX::ClearRecorded(true))),
    ], &[Menu(show(OpX::MenuShow))]), Line,
    Do("Configuración de la presentación…", show(OpX::ShowSettings)), Do("Presentaciones personalizadas…", show(OpX::CustomShows)), Rest,
];
const PAGE_DRAW: &[Row] = &[
    Always("Página nueva", "Ctrl+M", od(OpD::NewPage)), Always("Duplicar página", "Ctrl+D", im(Im::Duplicate)), Always("Eliminar página", "", im(Im::DeleteSlide)), Always("Insertar páginas de un archivo…", "", deck(DeckCmd::Pages)), Always("Extraer páginas…", "", deck(DeckCmd::Extract)), Always("Dividir en varios PDF…", "", deck(DeckCmd::Split)), Line,
    Always("Girar la página a la derecha", "", deck(DeckCmd::TurnPage(true))), Always("Girar la página a la izquierda", "", deck(DeckCmd::TurnPage(false))),
    Always("Mover al principio", "", deck(DeckCmd::MoveTo(true))), Always("Mover al final", "", deck(DeckCmd::MoveTo(false))), Line,
    Always("Página…", "", dr(DrawCmd::PageDialog)), Always("Fondo…", "", master(OpP::BackgroundMenu)), Always("Colores y fuentes…", "", master(OpP::Colors)), Always("Diseño de esta página", "", im(Im::LayoutMenu)), Always("Capas…", "", dr(DrawCmd::LayersDialog)),
];

// ---------- Herramientas y Ayuda ----------

const SPELLING: Row = Do("Ortografía…", spell(Oo::Check));
const WHILE_TYPING: Row = Do("Revisar al escribir", spell(Oo::Activate));
const AUTOCORRECT: Row = Do("Autocorrección al escribir", spell(Oo::Autocorrect));
const AUTOCORRECT_OPTIONS: Row = Do("Opciones de autocorrección…", spell(Oo::AutocorrectOptions));
const DOCUMENT_LANGUAGE: Row = Do("Idioma del documento…", spell(Oo::LangMenu));
const TEXT_LANGUAGE: Row = Do("Idioma del texto elegido…", wt(Wt::LanguageMenu));
const SYNONYMS: Row = Do("Sinónimos…", wl(Am::Thesaurus));
const DICTIONARIES: Row = Do("Idiomas y diccionarios…", spell(Oo::Dictionaries));
const OWN_WORDS: Row = Do("Palabras añadidas…", spell(Oo::OwnWords));
const BARS: Row = Always("Personalizar las barras…", "", super::super::my_bars::bars(super::super::my_bars::Op::Open(super::super::my_bars::Which::Quick)));
const KEYS: Row = Always("Cambiar los atajos de teclado…", "", Action::Keys(Do::Change));
const PREFERENCES: Row = Always("Preferencias…", "", Action::Common(Common::Preferences));

/// Without the data of the list yet, they open the pane that asks for them.
const MERGE_FIELDS: Row = Sub("Campos de combinación", &[
    Always("Insertar campo combinado", "", part(Part::Fields)), Always("Bloque de direcciones", "", part(Part::Address)), Always("Línea de saludo", "", part(Part::Greeting)),
], &[]);
const TOOLS_WRITER: &[Row] = &[
    SPELLING, WHILE_TYPING, SYNONYMS,
    Sub("Idioma", &[DOCUMENT_LANGUAGE, TEXT_LANGUAGE, DICTIONARIES, OWN_WORDS, Line, Do("Separación silábica automática", wl(Am::Hyphenation)), Do("Opciones de separación silábica…", wl(Am::HyphenOptions))], &[Menu(spell(Oo::Tools))]),
    Do("Contar palabras…", wt(Wt::WordCount)), Always("Comprobar la accesibilidad", "", wl(Am::Check(CheckOp::Toggle))), Line,
    AUTOCORRECT, AUTOCORRECT_OPTIONS, Always("Texto automático…", "Ctrl+F3", wl(Am::AutoText)), Line,
    Always("Numerar los títulos…", "", Action::Lists(Li::Chapters)), Do("Numeración de líneas…", wl(Am::LineNumbering)), Always("Numeración de las notas…", "", wl(Am::NotesDialog)), Always("Convertir las notas al pie en notas al final", "", wm(Wm::AllNotes(true))), Always("Convertir las notas al final en notas al pie", "", wm(Wm::AllNotes(false))), Always("Actualizar índices y referencias", "F9", wl(Am::UpdateAll)), Do("Ordenar párrafos…", wt(Wt::SortText)),
    Sub("Arreglar las líneas", &[Always("Unir las líneas cortadas", "", wm(Wm::Lines(Tidy::Cut))), Always("Unir en un solo párrafo", "", wm(Wm::Lines(Tidy::One))), Always("Quitar las líneas en blanco", "", wm(Wm::Lines(Tidy::Blank)))], &[]), Line,
    Do("Combinar correspondencia…", Action::MailMerge(mail_merge::Oc::Open)), MERGE_FIELDS, Always("Buscar destinatario…", "", Action::MailMerge(mail_merge::Oc::Find)), Always("Resaltar los campos de combinación", "", Action::MailMerge(mail_merge::Oc::Shade)), Always("Proteger el documento…", "", wl(Am::Protect)), Always("Ir a la siguiente zona editable", "", wl(Am::NextZone)), Always("Censurar…", "", wl(Am::Redact(RedactOp::Menu))), Rest, Line,
    BARS, KEYS, PREFERENCES,
];
const TOOLS_CALC: &[Row] = &[
    SPELLING, WHILE_TYPING, Sub("Idioma", &[DOCUMENT_LANGUAGE, DICTIONARIES, OWN_WORDS], &[Menu(spell(Oo::Tools))]), Always("Comprobar la accesibilidad", "", wl(Am::Check(CheckOp::Toggle))), Line,
    AUTOCORRECT, AUTOCORRECT_OPTIONS, Do("Entrada automática", Action::Dialog(Act::Calc(calc_tools::CalcAct::ToggleAutoInput))), Line,
    Do("Rastrear fórmulas", dt(Dt::Menu(Group::Trace))), Do("Buscar objetivo…", data(Da::GoalSeek)), Do("Calcular y analizar", dt(Dt::Menu(Group::Compute))), Do("Estadísticas descriptivas", data(Da::Statistics)), Always("Estadísticas del libro…", "", more(More::Census)), Line,
    Always("Bloquear celda", "", quick(Quick::Lock)), Own("Proteger hoja…", opens(Open::Protect(Some(0)))), Own("Desproteger hoja…", opens(Open::Unprotect(Some(0)))), Always("Rangos editables…", "", opens(Open::AllowedRanges)), Own("Proteger la estructura del libro…", opens(Open::Protect(None))), Own("Desproteger la estructura del libro…", opens(Open::Unprotect(None))), Rest, Line,
    BARS, KEYS, PREFERENCES,
];
const TOOLS_SLIDES: &[Row] = &[
    SPELLING, WHILE_TYPING, SYNONYMS, Sub("Idioma", &[DOCUMENT_LANGUAGE, TEXT_LANGUAGE, DICTIONARIES, OWN_WORDS], &[Menu(spell(Oo::Tools))]), Always("Comprobar la accesibilidad", "", wl(Am::Check(CheckOp::Toggle))), Line,
    AUTOCORRECT, AUTOCORRECT_OPTIONS, Rest, Line,
    BARS, KEYS, PREFERENCES,
];
const TOOLS_DRAW: &[Row] = &[
    SPELLING, WHILE_TYPING, SYNONYMS, Sub("Idioma", &[DOCUMENT_LANGUAGE, TEXT_LANGUAGE, DICTIONARIES, OWN_WORDS], &[Menu(spell(Oo::Tools))]), Always("Comprobar la accesibilidad", "", wl(Am::Check(CheckOp::Toggle))), Line,
    AUTOCORRECT, AUTOCORRECT_OPTIONS, Line,
    Sub("Censurar", &[
        Always("Marcar zonas arrastrando", "", wl(Am::Redact(RedactOp::Drag))), Always("Marcar o desmarcar la selección", "", wl(Am::Redact(RedactOp::Toggle))), Always("Marcar un texto en todo el documento…", "", wl(Am::Redact(RedactOp::All))), Always("Ir a la marca siguiente", "", wl(Am::Redact(RedactOp::Next))), Always("Quitar todas las marcas", "", wl(Am::Redact(RedactOp::Clear))), Line,
        Always("Exportar un PDF censurado…", "", wl(Am::Redact(RedactOp::Export))), Always("Exportar un PDF censurado, con las páginas marcadas como imagen…", "", wl(Am::Redact(RedactOp::ExportWhole))),
    ], &[]), Rest, Line,
    BARS, KEYS, PREFERENCES,
];
const TOOLS_EMPTY: &[Row] = &[Rest, Line, BARS, KEYS, PREFERENCES];
const HELP_ROWS: &[Row] = &[
    Always("Guía de uso", "F1", Action::Help(help::Ay::Guide)), Always("Buscar una orden…", "Mayús+Esc", Action::Shared(Cmd::Palette)), Do("Atajos de teclado…", Action::Keys(Do::Help)), Always("Conectar un agente de IA…", "", Action::Help(help::Ay::Agents)), Rest, Line,
    Own("", Action::Help(help::Ay::Donate)), Line,
    Do("Buscar actualizaciones…", Action::Help(help::Ay::Updates)), Do("Acerca de RustyOffice…", Action::Help(help::Ay::About)),
];
