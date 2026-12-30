//! Which order goes where in the ribbon: the tabs of each app with their groups, from left to
//! right. The names, keys and state of the orders are those of the menus, in `table`: an order
//! that has no row there has no place here either. Whatever the menus have and is not here goes
//! under «Más», in the tab that its menu `goes_to`.
use super::*;
use crate::ui::ribbon::icons as ic;
use crate::ui::shared::aloud::AloudOp;
use crate::ui::ribbon::table_looks;
use crate::ui::dialog::OfChart;
use crate::ui::shared::zoom::Choice as To;
use crate::ui::ribbon::parts::{part, Part, Side as Of};
use crate::ui::impress::at_hand::{at_hand, AtHand as Hand};
use crate::ui::ribbon::{Entry, Entry::{Bar, Inside, Named, Order, Under}, Group as Set, Item, Item::*, Mini, Tab, When};

const fn on(a: Action) -> Entry {
    Order(a)
}
use crate::ui::calc_quick::Quick;
const fn quick(q: Quick) -> Action {
    more(More::Quick(q))
}
const fn button(icon: ic::Icon, a: Action) -> Mini {
    Mini::Icon(icon, a)
}

/// The designs of a presentation, and the properties of its slides.
pub(in crate::ui) const DESIGNS: Action = master(OpP::Designs);
pub(in crate::ui) const SLIDE_PROPERTIES: Action = deck(DeckCmd::Properties);

/// The tabs of an app. The first, the file menu, is not one of them.
pub(in crate::ui) fn tabs(k: Kind) -> &'static [Tab] {
    match k {
        Kind::Writer => WRITER,
        Kind::Calc => CALC,
        Kind::Impress => IMPRESS,
        Kind::Draw => DRAW,
        Kind::Viewer | Kind::Empty => &[],
    }
}
/// The tab for what a menu has and no tab places: the name of the menu, in Spanish, and of the tab.
pub(in crate::ui) fn goes_to(k: Kind, menu: &str) -> &'static str {
    match (k, menu) {
        (_, "Ver" | "Ventana") => "Vista",
        (_, "Insertar" | "Tabla") => "Insertar",
        (_, "Herramientas") => "Revisar",
        (_, "Ayuda") => "Ayuda",
        (_, "Datos") => "Datos",
        (_, "Presentación") => "Presentación con diapositivas",
        _ => "cinta::Inicio",
    }
}

const fn tab(name: &'static str, groups: &'static [Set]) -> Tab {
    Tab { name, when: When::Always, groups }
}
/// Only while something like that is chosen.
const fn only(when: When, name: &'static str, groups: &'static [Set]) -> Tab {
    Tab { name, when, groups }
}
/// A group without a dialog of its own.
const fn set(name: &'static str, icon: ic::Icon, keep: u8, items: &'static [Item]) -> Set {
    Set { name, icon, keep, corner: None, items }
}
const fn cornered(name: &'static str, icon: ic::Icon, keep: u8, corner: Action, items: &'static [Item]) -> Set {
    Set { name, icon, keep, corner: Some(corner), items }
}
const WRITER: &[Tab] = &[
    tab("cinta::Inicio", HOME_WRITER),
    tab("Insertar", INSERT_IN_WRITER),
    tab("cinta::Diseño", DESIGN_WRITER),
    tab("cinta::Disposición", LAYOUT_WRITER),
    tab("Referencias", REFERENCES),
    tab("Correspondencia", MAILINGS),
    tab("Revisar", REVIEW_WRITER),
    tab("Vista", LOOK_WRITER),
    tab("Ayuda", HELPING),
    only(When::Edge, "Encabezado y pie", EDGE_WRITER),
    only(When::Table, "Diseño de tabla", TABLE_DESIGN),
    only(When::Table, "Disposición de tabla", TABLE_LAYOUT),
    only(When::Picture, "Imagen", PICTURE_WRITER),
    only(When::Shape, "Forma", SHAPE_WRITER),
    only(When::Chart, "Gráfico", CHART_WRITER),
    only(When::Diagram, "Diagrama", DIAGRAM_WRITER),
];
const CALC: &[Tab] = &[
    tab("cinta::Inicio", HOME_CALC),
    tab("Insertar", INSERT_IN_CALC),
    tab("Disposición de página", LAYOUT_CALC),
    tab("Fórmulas", FORMULAS),
    tab("Datos", DATA_TAB),
    tab("Revisar", REVIEW_CALC),
    tab("Vista", LOOK_CALC),
    tab("Ayuda", HELPING),
    only(When::SheetTable, "Diseño de tabla", SHEET_TABLE),
    only(When::Pivot, "Tabla dinámica", PIVOT_TAB),
    only(When::Picture, "Imagen", PICTURE_CALC),
    only(When::Shape, "Forma", SHAPE_CALC),
    only(When::Chart, "Gráfico", CHART_CALC),
    only(When::Slicer, "Segmentación", SLICER_TAB),
    only(When::Diagram, "Diagrama", DIAGRAM_CALC),
];
const IMPRESS: &[Tab] = &[
    tab("cinta::Inicio", HOME_IMPRESS),
    tab("Insertar", INSERT_IN_IMPRESS),
    tab("cinta::Diseño", DESIGN_IMPRESS),
    tab("Transiciones", TRANSITIONS),
    tab("Animaciones", ANIMATIONS),
    tab("Presentación con diapositivas", SHOWING),
    tab("Revisar", REVIEW_IMPRESS),
    tab("Vista", LOOK_IMPRESS),
    tab("Ayuda", HELPING),
    only(When::Master, "Patrón", MASTER_IMPRESS),
    only(When::Table, "Diseño de tabla", TABLE_SLIDES),
    only(When::Table, "Disposición de tabla", TABLE_SLIDES_LAYOUT),
    only(When::Picture, "Imagen", PICTURE_SLIDES),
    only(When::Shape, "Forma", SHAPE_SLIDES),
    only(When::Chart, "Gráfico", CHART_SLIDES),
    only(When::Diagram, "Diagrama", DIAGRAM_SLIDES),
];
const DRAW: &[Tab] = &[
    tab("cinta::Inicio", HOME_DRAW),
    tab("Insertar", INSERT_IN_DRAW),
    tab("cinta::Diseño", DESIGN_DRAW),
    tab("Revisar", REVIEW_DRAW),
    tab("Vista", LOOK_DRAW),
    tab("Ayuda", HELPING),
    only(When::Master, "Patrón", MASTER_DRAW),
    only(When::Table, "Diseño de tabla", TABLE_SLIDES),
    only(When::Table, "Disposición de tabla", TABLE_SLIDES_LAYOUT),
    only(When::Picture, "Imagen", PICTURE_SLIDES),
    only(When::Shape, "Forma", SHAPE_SLIDES),
    only(When::Chart, "Gráfico", CHART_SLIDES),
    only(When::Diagram, "Diagrama", DIAGRAM_SLIDES),
];

// ---------- Inicio ----------

const PASTE_PICTURE_AS: Action = object(crate::ui::embedded::Op::Picture);
const PASTE_SHEET_AS: Action = object(crate::ui::embedded::Op::Paste);
const FIND_LIST: &[Entry] = &[on(Action::Find), on(Action::Keys(Do::Replace)), on(wt(Wt::GoToPage)), on(crate::ui::habits::habit(crate::ui::habits::Habit::LastChange)), Bar, on(AGAIN)];
const AGAIN: Action = Action::Shared(Cmd::Repeat);
/// The letters: the same in the four, but for what each has at the end.
const LETTERS_ABOVE: &[Mini] = &[
    Mini::Combo(130., Action::FontsMenu),
    Mini::Combo(46., Action::MenuSize),
    button(ic::BIGGER, Action::Size(1)),
    button(ic::SMALLER, Action::Size(-1)),
    Mini::Gap,
    CASES,
    button(ic::CLEAR, Action::ClearFormat),
];
const CASES: Mini = Mini::List(ic::CASES, "Mayúsculas y minúsculas", &[Inside("Formato/Texto")]);
const LETTERS_BELOW: &[Mini] = &[
    Mini::Letter(Action::Bold),
    Mini::Letter(Action::Italic),
    Mini::Letter(Action::Underline),
    button(ic::STRIKE, Action::Strike),
    button(ic::SUB, letter(Le::Position(-1))),
    button(ic::SUPER, letter(Le::Position(1))),
    Mini::Gap,
    button(ic::LETTER, Action::MenuColor(false)),
    Mini::Named(ic::MARKER, "Color de resaltado del texto", Action::MenuColor(true)),
];
const MINI_TOP: &[Mini] = &[Mini::Combo(120., Action::FontsMenu), Mini::Combo(46., Action::MenuSize), Mini::Gap, button(ic::BIGGER, Action::Size(1)), button(ic::SMALLER, Action::Size(-1)), Mini::Gap, button(ic::BRUSH, letter(Le::Brush))];
const MINI_LISTS: Mini = button(ic::BULLETS, Action::ListText(false));
const MINI_LETTERS: [Mini; 3] = [Mini::Letter(Action::Bold), Mini::Letter(Action::Italic), Mini::Letter(Action::Underline)];
const MINI_INK: Mini = button(ic::LETTER, Action::MenuColor(false));
const MINI_WRITER: &[Mini] = &[MINI_LETTERS[0], MINI_LETTERS[1], MINI_LETTERS[2], Mini::Gap, MINI_INK, Mini::Named(ic::MARKER, "Color de resaltado del texto", Action::MenuColor(true)), Mini::Gap, MINI_LISTS, button(ic::NUMBERS, Action::ListText(true))];
const MINI_SLIDES: &[Mini] = &[MINI_LETTERS[0], MINI_LETTERS[1], MINI_LETTERS[2], Mini::Gap, MINI_INK, Mini::Named(ic::MARKER, "Color de resaltado del texto", at_hand(Hand::Marks)), Mini::Gap, MINI_LISTS, button(ic::NUMBERS, Action::ListText(true))];
/// What is chosen is part of a cell.
const MINI_CELL: [&[Mini]; 2] = [&[Mini::Combo(120., Action::FontsMenu), Mini::Combo(46., Action::MenuSize)], &[MINI_LETTERS[0], MINI_LETTERS[1], MINI_LETTERS[2], button(ic::STRIKE, Action::Strike), Mini::Gap, MINI_INK]];
/// The two rows of the bar by a text chosen with the mouse.
pub(in crate::ui) fn mini_bar(k: Kind) -> [&'static [Mini]; 2] {
    match k {
        Kind::Writer => [MINI_TOP, MINI_WRITER],
        Kind::Calc => MINI_CELL,
        _ => [MINI_TOP, MINI_SLIDES],
    }
}
const EDITING: Set = Set {
    name: "cinta::Edición",
    icon: ic::FIND,
    keep: 1,
    corner: None,
    items: &[SmallBoth(ic::FIND, "", Action::Find, &[on(Action::Find), on(Action::Keys(Do::Replace)), Bar, on(AGAIN)]), SmallBoth(ic::REPLACE, "", Action::Keys(Do::Replace), &[on(Action::Keys(Do::Replace)), on(at_hand(Hand::SwapFont))]), Small(ic::POINTER, "", Action::All)],
};

const HOME_WRITER: &[Set] = &[
    Set {
        name: "Portapapeles",
        icon: ic::PASTE,
        keep: 5,
        corner: None,
        items: &[
            Both(ic::PASTE, "", Action::Paste, &[on(Action::Paste), on(Action::PasteAs(Look::Source)), on(Action::PasteAs(Look::Here)), on(Action::PasteValues), on(Action::Shared(Cmd::PasteSpecial(Special::Ask))), on(PASTE_PICTURE_AS), on(PASTE_SHEET_AS), Bar, on(letter(Le::PasteLook))]),
            Small(ic::CUT, "", Action::Cut),
            Small(ic::COPY, "", Action::Copy),
            Small(ic::BRUSH, "", letter(Le::Brush)),
        ],
    },
    Set { name: "Fuente", icon: ic::LETTER, keep: 9, corner: Some(letter(Le::Dialog)), items: &[Two(LETTERS_ABOVE, LETTERS_BELOW)] },
    Set {
        name: "Párrafo",
        icon: ic::JUSTIFY,
        keep: 8,
        corner: Some(wr(Wr::Paragraph)),
        items: &[Two(
            &[
                button(ic::BULLETS, Action::ListText(false)),
                button(ic::NUMBERS, Action::ListText(true)),
                Mini::List(ic::LEVELS, "Lista de varios niveles y otros estilos", &[Inside("Formato/Listas")]),
                Mini::Gap,
                button(ic::LESS, Action::Indent(-1)),
                button(ic::MORE, Action::Indent(1)),
                Mini::Gap,
                button(ic::SORT, wt(Wt::SortText)),
                Mini::List(ic::JOIN_LINES, "Arreglar las líneas", &[Inside("Herramientas/Arreglar las líneas")]),
                button(ic::MARKS, wl(Am::Marks)),
            ],
            &[
                button(ic::LEFT, Action::HAlign(0)),
                button(ic::CENTER, Action::HAlign(1)),
                button(ic::RIGHT, Action::HAlign(2)),
                button(ic::JUSTIFY, Action::HAlign(3)),
                Mini::Gap,
                button(ic::SPACING, Action::LineSpacingMenu),
                button(ic::BUCKET, wm(Wm::ShadeMenu)),
                Mini::Named(ic::BORDERS, "Bordes", part(Part::Borders)),
                Mini::Gap,
                button(ic::TO_RIGHT, wl(Am::Direction(false))),
                button(ic::TO_LEFT, wl(Am::Direction(true))),
            ],
        )],
    },
    Set { name: "Estilos", icon: ic::STYLES, keep: 3, corner: Some(wl(Am::Styles)), items: &[Styles] },
    Set {
        name: "cinta::Edición",
        icon: ic::FIND,
        keep: 1,
        corner: None,
        items: &[SmallBoth(ic::FIND, "", Action::Find, FIND_LIST), Small(ic::REPLACE, "", Action::Keys(Do::Replace)), SmallBoth(ic::POINTER, "", Action::All, &[on(Action::All), on(wm(Wm::Alike))])],
    },
];

const HOME_CALC: &[Set] = &[
    Set {
        name: "Portapapeles",
        icon: ic::PASTE,
        keep: 5,
        corner: None,
        items: &[
            Both(ic::PASTE, "", Action::Paste, &[on(Action::Paste), on(Action::PasteAs(Look::Source)), on(Action::PasteAs(Look::Here)), Bar, Inside("Editar/Pegar solo"), Bar, on(Action::PasteValues), Bar, on(letter(Le::PasteLook))]),
            Small(ic::CUT, "", Action::Cut),
            Small(ic::COPY, "", Action::Copy),
            Small(ic::BRUSH, "", letter(Le::Brush)),
        ],
    },
    Set {
        name: "Fuente",
        icon: ic::LETTER,
        keep: 9,
        corner: Some(opens(Open::Format)),
        items: &[Two(
            &[Mini::Combo(130., Action::FontsMenu), Mini::Combo(46., Action::MenuSize), button(ic::BIGGER, Action::Size(1)), button(ic::SMALLER, Action::Size(-1))],
            &[
                Mini::Letter(Action::Bold),
                Mini::Letter(Action::Italic),
                Mini::Letter(Action::Underline),
                button(ic::STRIKE, Action::Strike),
                Mini::Gap,
                button(ic::BORDERS, Action::BordersMenu),
                button(ic::BUCKET, Action::MenuColor(true)),
                button(ic::LETTER, Action::MenuColor(false)),
                CASES,
            ],
        )],
    },
    Set {
        name: "Alineación",
        icon: ic::CENTER,
        keep: 8,
        corner: Some(opens(Open::Format)),
        items: &[
            Two(
                &[button(ic::TOP, Action::VAlign(0)), button(ic::MIDDLE, Action::VAlign(1)), button(ic::BOTTOM, Action::VAlign(2)), Mini::Gap, Mini::List(ic::SLANTED, "Orientación del texto", &[Inside("Formato/Orientación del texto")]), button(ic::WRAP, Action::WrapText)],
                &[button(ic::LEFT, Action::HAlign(0)), button(ic::CENTER, Action::HAlign(1)), button(ic::RIGHT, Action::HAlign(2)), button(ic::JUSTIFY, Action::HAlign(3)), Mini::Gap, Mini::Spare(ic::LESS, Action::Indent(-1)), Mini::Spare(ic::MORE, Action::Indent(1)), Mini::Both(ic::MERGE, Action::Merge, &[Inside("Formato/Combinar celdas")])],
            ),
        ],
    },
    Set {
        name: "Número",
        icon: ic::NUMBER,
        keep: 7,
        corner: Some(opens(Open::Format)),
        items: &[Two(&[Mini::Combo(136., Action::FormatMenu)], &[Mini::Letter(Action::Format(3)), Mini::Letter(Action::Format(5)), Mini::Spare("", Action::Format(1)), Mini::Gap, Mini::Letter(Action::Decimals(-1)), Mini::Letter(Action::Decimals(1))])],
    },
    Set {
        name: "Estilos",
        icon: ic::CELL_STYLE,
        keep: 3,
        corner: None,
        items: &[
            Big(ic::CONDITION, "Formato condicional", part(Part::Rules)),
            Big(ic::TABLE, "Formato de tabla…", dt(Dt::Table(0))),
            Big(ic::CELL_STYLE, "", Action::StylesMenu),
        ],
    },
    Set {
        name: "Celdas",
        icon: ic::CELLS_IN,
        keep: 4,
        corner: None,
        items: &[
            BigList(ic::CELLS_IN, "Insertar", &[on(cells(CellsOp::Insert)), Bar, on(Action::Rows(1)), on(Action::Rows(2)), Bar, on(Action::Columns(1)), on(Action::Columns(2)), Bar, on(Action::NewSheet), on(more(More::FromFile))]),
            BigList(ic::CELLS_OUT, "Eliminar", &[on(cells(CellsOp::Delete)), Bar, on(Action::Rows(-1)), on(Action::Columns(-1)), Bar, on(Action::RemoveSheet(0))]),
            BigList(
                ic::CELLS_SIZE,
                "Formato",
                &[
                    on(opens(Open::Format)), Named("Formato automático…", dt(Dt::Autoformat)), Bar,
                    Inside("Formato/Filas"), Bar,
                    Inside("Formato/Columnas"), Bar,
                    on(Action::RenameSheet(0)), on(crate::ui::habits::habit(crate::ui::habits::Habit::DuplicateSheet)), on(opens(Open::MoveSheet(0))), on(opens(Open::SheetColor(0))), on(Action::Dialog(Act::DoSheet(SheetOp::Hide(0)))), on(opens(Open::ShowSheets)), Bar,
                    on(opens(Open::Protect(Some(0)))), on(opens(Open::Unprotect(Some(0)))), on(quick(Quick::Lock)),
                ],
            ),
        ],
    },
    Set {
        name: "cinta::Edición",
        icon: ic::SUM,
        keep: 2,
        corner: None,
        items: &[
            SmallBoth(ic::SUM, "Suma", Action::Sum, SUMS),
            SmallList(ic::FILL_DOWN, "cinta::Rellenar", &[Inside("Hoja/Rellenar celdas")]),
            SmallList(ic::ERASER, "cinta::Borrar", &[on(quick(Quick::ClearAll)), on(Action::ClearFormat), on(Action::Backspace), on(quick(Quick::ClearNotes)), on(quick(Quick::ClearLinks)), Bar, on(more(More::Clear))]),
            BigList(ic::FUNNEL, "Ordenar y filtrar", &[on(Action::Sort(false)), on(Action::Sort(true)), on(opens(Open::Sort)), Bar, on(Action::Filter), Named("Borrar el filtro", dt(Dt::AllRows)), Named("Volver a aplicar el filtro", dt(Dt::Reapply)), on(opens(Open::Standard(u32::MAX))), on(dt(Dt::Menu(Group::Filter)))]),
            BigList(ic::FIND, "Buscar y seleccionar", &[on(Action::Find), on(Action::Keys(Do::Replace)), Bar, on(Action::All), on(more(More::Special)), on(more(More::Invalid)), on(ob(Ask::Arrow)), Bar, on(AGAIN)]),
        ],
    },
];

const CHART_LINKS: Action = Action::Shared(Cmd::ChartLinks(LinkOp::List));
const PASTE_SLIDES: Item = Both(ic::PASTE, "", Action::Paste, &[on(Action::Paste), on(Action::PasteAs(Look::Source)), on(Action::PasteAs(Look::Here)), on(Action::PasteValues), on(deck(DeckCmd::PasteSpecial)), on(PASTE_SHEET_AS), on(letter(Le::PasteLook)), Bar, on(obj(OpO::DuplicateDialog)), on(im(Im::DeleteShapes))]);
const CLIPBOARD_SLIDES: Set = Set {
    name: "Portapapeles",
    icon: ic::PASTE,
    keep: 5,
    corner: None,
    items: &[PASTE_SLIDES, Small(ic::CUT, "", Action::Cut), Small(ic::COPY, "", Action::Copy), Small(ic::BRUSH, "", letter(Le::Brush))],
};
const PARAGRAPH_BELOW: &[Mini] = &[
    button(ic::LEFT, Action::HAlign(0)),
    button(ic::CENTER, Action::HAlign(1)),
    button(ic::RIGHT, Action::HAlign(2)),
    button(ic::JUSTIFY, Action::HAlign(3)),
    button(ic::SPACING, Action::LineSpacingMenu),
    Mini::Named(ic::MIDDLE, "Alinear el texto en vertical", at_hand(Hand::Anchors)),
    Mini::Named(ic::COLUMNS, "Columnas de texto", at_hand(Hand::Columns)),
    Mini::Gap,
    button(ic::TO_RIGHT, wl(Am::Direction(false))),
    button(ic::TO_LEFT, wl(Am::Direction(true))),
];
const LETTERS_SLIDES: Set = Set {
    name: "Fuente",
    icon: ic::LETTER,
    keep: 9,
    corner: Some(letter(Le::Dialog)),
    items: &[Two(
        &[Mini::Combo(130., Action::FontsMenu), Mini::Combo(46., Action::MenuSize), button(ic::BIGGER, Action::Size(1)), button(ic::SMALLER, Action::Size(-1)), CASES],
        &[
            Mini::Letter(Action::Bold),
            Mini::Letter(Action::Italic),
            Mini::Letter(Action::Underline),
            button(ic::STRIKE, Action::Strike),
            button(ic::SUB, letter(Le::Position(-1))),
            button(ic::SUPER, letter(Le::Position(1))),
            Mini::Gap,
            Mini::Named(ic::MARKER, "Color de resaltado del texto", at_hand(Hand::Marks)),
            button(ic::LETTER, Action::MenuColor(false)),
        ],
    )],
};
const ARRANGE_LIST: &[Entry] = &[Inside("Formato/Organizar"), Bar, on(od(OpD::AlignMenu)), Under("Formato/Grupo"), Under("Formato/Girar y voltear")];

const SLIDE_LIST: &[Entry] = &[
    on(im(Im::Duplicate)), on(im(Im::DeleteSlide)), on(im(Im::Hide)), Bar,
    on(deck(DeckCmd::MoveOne(true))), on(deck(DeckCmd::MoveOne(false))), on(deck(DeckCmd::MoveTo(true))), on(deck(DeckCmd::MoveTo(false))), Bar, on(deck(DeckCmd::GoTo)), Bar, Under("Diapositiva/Sección"),
];

const HOME_IMPRESS: &[Set] = &[
    CLIPBOARD_SLIDES,
    Set {
        name: "Diapositivas",
        icon: ic::NEW_SLIDE,
        keep: 6,
        corner: None,
        items: &[
            Big(ic::NEW_SLIDE, "Nueva diapositiva", im(Im::NewSlideMenu)),
            Small(ic::LAYOUT, "Diseño", im(Im::LayoutMenu)),
            Small(ic::UPDATE, "Restablecer", deck(DeckCmd::Reset)),
            SmallList(ic::MOVE_SLIDE, "cinta::Diapositiva", SLIDE_LIST),
        ],
    },
    LETTERS_SLIDES,
    Set {
        name: "Párrafo",
        icon: ic::JUSTIFY,
        keep: 8,
        corner: Some(obj(OpO::Paragraph)),
        items: &[Two(
            &[button(ic::BULLETS, Action::ListText(false)), button(ic::NUMBERS, Action::ListText(true)), button(ic::LEVELS, obj(OpO::ListMenu)), Mini::Gap, Mini::Spare(ic::LESS, Action::Indent(-1)), Mini::Spare(ic::MORE, Action::Indent(1)), Mini::Gap, Mini::Named(ic::DIAGRAM, "Convertir en diagrama…", Action::Shared(Cmd::ToDiagram))],
            PARAGRAPH_BELOW,
        )],
    },
    Set {
        name: "Dibujo",
        icon: ic::SHAPES,
        keep: 4,
        corner: Some(obj(OpO::Format(0))),
        items: &[
            BigList(ic::SHAPES, "Formas", &[Inside("Insertar/Forma")]),
            BigList(ic::ARRANGE, "Organizar", ARRANGE_LIST),
            Small(ic::BUCKET, "Relleno", Action::MenuColor(true)),
            Small(ic::PENCIL, "Contorno", im(Im::OutlineMenu)),
            Small(ic::PLACE, "Posición y tamaño", obj(OpO::Format(0))),
        ],
    },
    EDITING,
];

const HOME_DRAW: &[Set] = &[
    CLIPBOARD_SLIDES,
    Set {
        name: "Herramientas",
        icon: ic::POINTER,
        keep: 6,
        corner: None,
        items: &[
            Two(
                &[button(ic::POINTER, od(OpD::Herr(0))), button(ic::LINE, od(OpD::Herr(1))), button(ic::ARROW, od(OpD::Herr(2))), button(ic::CONNECTOR, od(OpD::Herr(3))), button(ic::FREEHAND, od(OpD::Herr(4))), button(ic::MARKER, at_hand(Hand::Pen(1)))],
                &[button(ic::BOX, od(OpD::Herr(5))), button(ic::CIRCLE, od(OpD::Herr(6))), button(ic::TEXT_BOX, od(OpD::Herr(TOOL_TEXT))), button(ic::MEASURE, dr(DrawCmd::MeasureTool)), button(ic::CURVE, curve(CurveCmd::Menu))],
            ),
            BigList(ic::SHAPES, "Formas", &[on(od(OpD::ShapesMenu)), Under("Insertar/Líneas"), Under("Insertar/Conector"), on(deck(DeckCmd::Shapes))]),
        ],
    },
    LETTERS_SLIDES,
    Set {
        name: "Párrafo",
        icon: ic::JUSTIFY,
        keep: 8,
        corner: Some(obj(OpO::Paragraph)),
        items: &[Two(&[button(ic::BULLETS, Action::ListText(false)), button(ic::NUMBERS, Action::ListText(true))], PARAGRAPH_BELOW)],
    },
    Set {
        name: "Estilos de forma",
        icon: ic::BUCKET,
        keep: 5,
        corner: Some(dr(DrawCmd::AreaDialog)),
        items: &[
            Small(ic::BUCKET, "Relleno", Action::MenuColor(true)),
            Small(ic::PENCIL, "Contorno", im(Im::OutlineMenu)),
            Small(ic::PICTURE, "Estilo de relleno", dr(DrawCmd::FillMenu)),
            Small(ic::WIDTHS, "Grosor", od(OpD::WidthMenu)),
            Small(ic::DASHES, "Trazo", od(OpD::DashMenu)),
            Small(ic::HEADS, "Puntas", od(OpD::ArrowheadsMenu)),
        ],
    },
    Set {
        name: "Organizar",
        icon: ic::ARRANGE,
        keep: 4,
        corner: Some(obj(OpO::Format(0))),
        items: &[
            BigList(ic::ARRANGE, "Organizar", &[Inside("Formato/Organizar")]),
            Small(ic::ALIGN, "Alinear", od(OpD::AlignMenu)),
            SmallList(ic::GROUP, "Grupo", &[Inside("Formato/Grupo")]),
            SmallList(ic::TURN, "cinta::Girar", &[Inside("Formato/Girar y voltear")]),
        ],
    },
    EDITING,
];

// ---------- Shared by several ----------

const HELPING: &[Set] = &[
    set("Ayuda", ic::HELP, 5, &[Big(ic::HELP, "", Action::Help(help::Ay::Guide)), Big(ic::FIND, "Buscar una orden…", Action::Shared(Cmd::Palette)), Big(ic::KEYBOARD, "", Action::Keys(Do::Help))]),
    set("Personalizar", ic::GEAR, 4, &[Big(ic::GEAR, "", Action::Common(Common::Preferences)), Big(ic::KEYS, "Cambiar los atajos", Action::Keys(Do::Change)), Big(ic::MY_BARS, "Personalizar las barras", crate::ui::my_bars::bars(crate::ui::my_bars::Op::Open(crate::ui::my_bars::Which::Quick))), BigList(ic::BARS, "Interfaz", &[Inside("Ver/Interfaz")])]),
    set("RustyOffice", ic::INFO, 3, &[Big(ic::INFO, "Acerca de…", Action::Help(help::Ay::About)), BigList(ic::DOTS, "cinta::Más", &[on(Action::Help(help::Ay::Agents)), on(Action::Help(help::Ay::Updates)), on(Action::Help(help::Ay::Donate)), Entry::Rest("Ayuda"), Entry::Rest("Herramientas")])]),
];
const WINDOWS_SET: Set = set(
    "Ventana",
    ic::WINDOWS,
    3,
    &[Big(ic::WINDOW, "Nueva ventana", Action::Windows(Win::New)), BigList(ic::WINDOWS, "Cambiar de ventana", &[Entry::All("Ventana")])],
);
const SCREEN: Set = set("Pantalla", ic::MOON, 2, &[Small(ic::MOON, "", Action::Theme), Small(ic::FULL, "", Action::Shared(Cmd::FullScreen)), SmallList(ic::BARS, "Interfaz", &[Inside("Ver/Interfaz"), Entry::Rest("Ver")])]);
const fn zoom_to(c: To) -> Action {
    Action::Shared(Cmd::Zoom(Zo::Set(c)))
}
const ZOOM_MENU: Action = Action::Shared(Cmd::Zoom(Zo::Menu));
const FIELD_SIGNS: Item = Big(ic::OMEGA, "Caracteres especiales", Action::Herr(Hr::SpecialChars));
const SMALL_QR: Item = Small(ic::QR, "", Action::Shared(Cmd::Qr));
const ART: Item = Small(ic::FONTWORK, "", Action::Shared(Cmd::Fontwork));
const PICTURE_OR_GALLERY: Item = Both(ic::PICTURE, "", Action::Image, &[on(Action::Image), on(deck(DeckCmd::Gallery))]);
const SMALL_DIAGRAM: Item = Small(ic::DIAGRAM, "", Action::Shared(Cmd::Diagram));
const OBJECT_LIST: Item = SmallList(ic::OBJECT, "Objeto", &[Inside("Insertar/Objeto")]);
const SIGNATURE_LINE: Item = Small(ic::SIGN, "", Action::Shared(Cmd::Signature(true)));
const LANGUAGE: Set = set("Idioma", ic::GLOBE, 3, &[BigList(ic::GLOBE, "Idioma", &[Inside("Herramientas/Idioma")])]);
const ACCESSIBLE: Set = set("Accesibilidad", ic::PERSON, 3, &[Big(ic::PERSON, "Accesibilidad", wl(Am::Check(CheckOp::Toggle)))]);
const CORRECT: Item = Small(ic::FLASH, "Autocorrección", spell(Oo::Autocorrect));
const CORRECT_SETUP: Item = Small(ic::FLASH_SETUP, "Opciones", spell(Oo::AutocorrectOptions));
const TYPING: Item = Small(ic::WAVY, "", spell(Oo::Activate));
/// Pictures, wherever they are.
const CUTS_OUT: Item = Big(ic::CUT_OUT, "Quitar el fondo", Action::Shared(Cmd::CutOut));
const RECOLORS: Item = Small(ic::RECOLOR, "", Action::Shared(Cmd::Recolor));
const FILTERS: Item = Big(ic::EFFECTS, "Efectos de la imagen", Action::Shared(Cmd::Filter));
const MAP: Item = Small(ic::IMAGE_MAP, "", Action::Shared(Cmd::ImageMap));
const PICTURE_FORM: Action = opens(Open::Picture);
const EVERYTHING: Set = set("cinta::Más", ic::DOTS, 1, &[Big(ic::DOTS, "Más opciones", Action::Ribbon(crate::ui::ribbon::Op::ObjectMenu))]);

// ---------- Writer ----------

const PAGE_BREAKS: &[Entry] = &[on(Action::PageBreak), on(wr(Wr::ColumnBreak)), Bar, Inside("Insertar/Salto de sección")];
const NEW_TABLE: Item = Both(ic::TABLE, "Tabla", Action::TableMenu, &[on(Action::TableMenu), on(opens(Open::NewTable)), Bar, on(wl(Am::TextToTable))]);
const BY_HAND: Item = SmallList(ic::CRAYON, "Dibujar a mano", &[Inside("Insertar/Dibujar a mano")]);
const INSERT_IN_WRITER: &[Set] = &[
    set("Páginas", ic::PAGE, 2, &[SmallBoth(ic::COVER, "", wt(Wt::Cover), &[on(wt(Wt::Cover)), on(wt(Wt::RemoveCover))]), Small(ic::BLANK, "", wt(Wt::BlankPage)), Small(ic::BREAK, "", Action::PageBreak)]),
    set("Tablas", ic::TABLE, 9, &[NEW_TABLE]),
    set("Ilustraciones", ic::PICTURE, 8, &[Big(ic::PICTURE, "", Action::Image), Big(ic::SHAPES, "Formas", wl(Am::ShapesMenu)), BY_HAND, Small(ic::CHART, "", opens(Open::NewChart)), SMALL_DIAGRAM, SMALL_QR]),
    set("Vínculos", ic::LINK, 5, &[Small(ic::LINK, "", wr(Wr::Link)), Small(ic::BOOKMARK, "Marcador", wr(Wr::Bookmarks)), Small(ic::REFER, "Referencia cruzada", wl(Am::Reference)), Small(ic::UPDATE, "Gráficos vinculados…", CHART_LINKS)]),
    set("Comentarios", ic::COMMENT, 4, &[Big(ic::COMMENT, "", wr(Wr::Comment))]),
    set("Encabezado y pie", ic::HEADER, 6, &[Small(ic::HEADER, "Encabezado", part(Part::Edge(false))), Small(ic::FOOTER, "Pie de página", part(Part::Edge(true))), SmallBoth(ic::PAGE_NUMBER, "Número de página", part(Part::PageNumberHere), PAGE_NUMBERS)]),
    set(
        "Texto",
        ic::TEXT_BOX,
        3,
        &[Big(ic::TEXT_BOX, "", wl(Am::Draw(0))), Small(ic::FIELD, "Campos", wr(Wr::FieldsMenu)), ART, Small(ic::DROP_CAP, "", wl(Am::DropCap)), Small(ic::RUBY, "", wl(Am::Ruby)), Small(ic::AUTOTEXT, "", wl(Am::AutoText)), OBJECT_LIST, SIGNATURE_LINE, Small(ic::DOCUMENT_IN, "", wl(Am::InsertDocument)), Small(ic::RULE, "", wt(Wt::Line))],
    ),
    set("Símbolos", ic::OMEGA, 3, &[Big(ic::EQUATION, "", Action::Equation), Big(ic::OMEGA, "Caracteres especiales", wr(Wr::SpecialChars)), BigList(ic::FORM, "Formulario", &[on(Action::Shared(Cmd::Form(Fo::Menu))), Entry::Rest("Insertar")])]),
];
const PAGE_NUMBERS: &[Entry] = &[Named("Principio de página", part(Part::PageNumber(false))), Named("Final de página", part(Part::PageNumber(true))), Named("Posición actual", wr(Wr::TextField(0))), Bar, Named("Página X de Y", part(Part::PageOf)), Bar, Named("Formato de los números de página…", wl(Am::PageNumbers))];
/// While the header or the footer is written.
const EDGE_WRITER: &[Set] = &[
    set("Encabezado y pie", ic::HEADER, 6, &[Small(ic::HEADER, "", Action::OpenHeaderFooter(false)), Small(ic::FOOTER, "", Action::OpenHeaderFooter(true)), SmallBoth(ic::PAGE_NUMBER, "Número de página", part(Part::PageNumberHere), PAGE_NUMBERS)]),
    set("Insertar", ic::FIELD, 5, &[Big(ic::DAYS, "Fecha", wr(Wr::TextField(2))), Big(ic::FIELD, "Campos", wr(Wr::FieldsMenu)), Big(ic::PICTURE, "", Action::Image)]),
    set("Navegación", ic::NAVIGATOR, 4, &[Big(ic::HEADER, "Ir al encabezado", part(Part::Edge(false))), Big(ic::FOOTER, "Ir al pie de página", part(Part::Edge(true))), Big(ic::LINK, "Vincular a la sección anterior", wr(Wr::LinkPrevious))]),
    set("Opciones", ic::GEAR, 3, &[Small(ic::COVER, "Primera página diferente", wr(Wr::DifferentFirst)), Small(ic::READING, "Pares e impares diferentes", wl(Am::EvenOdd))]),
    set("Posición", ic::MARGINS, 2, &[Big(ic::MARGINS, "Formato de página", wl(Am::PageFormat))]),
    set("Cerrar", ic::REJECT, 7, &[Big(ic::REJECT, "Cerrar encabezado y pie", wr(Wr::ExitHeaderFooter))]),
];
const DESIGN_WRITER: &[Set] = &[
    set("Formato del documento", ic::COLORS, 5, &[Big(ic::COLORS, "", wt(Wt::Colors)), Big(ic::STYLES, "Panel de estilos", wl(Am::Styles)), Styles]),
    set(
        "Fondo de página",
        ic::WATERMARK,
        4,
        &[Both(ic::WATERMARK, "", wl(Am::Watermark), &[on(wl(Am::Watermark)), Named("Marca de agua con imagen…", wl(Am::PictureWatermark))]), Big(ic::PAGE_COLOR, "Color de página", wl(Am::PageColorMenu)), Big(ic::FRAME, "Bordes de página…", wl(Am::PageBorders))],
    ),
];
const LAYOUT_WRITER: &[Set] = &[
    cornered(
        "Configurar página",
        ic::PAGE_SETUP,
        6,
        wl(Am::PageFormat),
        &[
            Big(ic::MARGINS, "Márgenes", part(Part::Margins)),
            Big(ic::TURNED, "Orientación", part(Part::Turned)),
            Big(ic::PAPER, "Tamaño", part(Part::Paper)),
            Big(ic::COLUMNS, "cinta::Columnas", part(Part::Columns)),
            BigList(ic::BREAK, "Saltos", PAGE_BREAKS),
            Small(ic::LINE_NUMBERS, "Números de línea", wl(Am::LineNumbering)),
            SmallBoth(ic::HYPHEN, "Guiones", wl(Am::Hyphenation), &[on(wl(Am::Hyphenation)), on(wl(Am::HyphenOptions))]),
            Small(ic::SECTION, "", wl(Am::NamedSections)),
        ],
    ),
    cornered("Sangría y espaciado", ic::JUSTIFY, 5, wr(Wr::Paragraph), &[
        Two(&[Mini::Measure(ic::FROM_LEFT, Of::Left), Mini::Gap, Mini::Measure(ic::ABOVE, Of::Before)], &[Mini::Measure(ic::FROM_RIGHT, Of::Right), Mini::Gap, Mini::Measure(ic::BELOW, Of::After)]),
        Big(ic::SPACING, "", Action::LineSpacingMenu),
        Small(ic::TABS, "", wl(Am::TabStops)),
    ]),
    set("Página", ic::TURN_PAGE, 3, &[Big(ic::TURN_PAGE, "Girar la página de la selección", wl(Am::TurnPage)), Big(ic::PAGE, "", wl(Am::PageFormat))]),
];
const REFERENCES: &[Set] = &[
    set("Tabla de contenido", ic::INDEX, 7, &[Big(ic::INDEX, "Tabla de contenido", wl(Am::Contents)), Big(ic::UPDATE, "Actualizar todo", wl(Am::UpdateAll))]),
    cornered("Notas al pie", ic::NOTE, 6, wl(Am::NotesDialog), &[Big(ic::NOTE, "", wr(Wr::Note(false))), Small(ic::END_NOTE, "", wr(Wr::Note(true))), SmallList(ic::REPLACE, "Convertir", &[on(wm(Wm::AllNotes(true))), on(wm(Wm::AllNotes(false)))]), Small(ic::RULE, "Línea de las notas al pie…", wl(Am::NoteLineDialog))]),
    set("Citas y bibliografía", ic::CITATION, 5, &[Big(ic::CITATION, "Insertar cita", wl(Am::Citation)), Small(ic::LIST, "Administrar fuentes", wl(Am::Sources)), Small(ic::BOOKS, "Bibliografía", wl(Am::Bibliography))]),
    set("Leyendas y referencias", ic::CAPTION, 4, &[Big(ic::CAPTION, "", wl(Am::Legend)), Small(ic::FIGURES, "Tabla de ilustraciones", wl(Am::FiguresIndex)), Small(ic::LINK, "Referencia cruzada", wl(Am::Reference)), Small(ic::BOOKMARK, "Marcador y referencia", wr(Wr::Bookmarks))]),
    set("cinta::Índice", ic::ENTRY, 3, &[Small(ic::ENTRY, "Marcar entrada", wl(Am::IndexEntry)), Small(ic::SORT, "Insertar índice", wl(Am::AlphabeticalIndex))]),
    set("Numeración", ic::CHAPTERS, 3, &[Big(ic::CHAPTERS, "", Action::Lists(Li::Chapters)), Big(ic::NOTE, "Numeración de las notas", wl(Am::NotesDialog))]),
];
const MAILINGS: &[Set] = &[
    set("Crear", ic::ENVELOPE, 4, &[Big(ic::ENVELOPE, "Sobre", opens(Open::Envelope)), Big(ic::LABELS, "Etiquetas", opens(Open::Labels)), Big(ic::CARD, "Tarjetas de visita", opens(Open::Cards))]),
    set("Iniciar combinación", ic::MERGE_MAIL, 6, &[Big(ic::MERGE_MAIL, "Combinar correspondencia", Action::MailMerge(mail_merge::Oc::Open)), Big(ic::RECIPIENTS, "Seleccionar destinatarios", part(Part::Recipients))]),
    set("Campos", ic::FIELD, 5, &[Big(ic::ENTRY, "Insertar campo combinado", part(Part::Fields)), Small(ic::ENVELOPE, "Bloque de direcciones", part(Part::Address)), Small(ic::COMMENT, "Línea de saludo", part(Part::Greeting)), Small(ic::BRUSH, "Resaltar los campos", Action::MailMerge(mail_merge::Oc::Shade)), Big(ic::FIELD, "Campos", wr(Wr::FieldsMenu))]),
    set("Vista previa", ic::PREVIEW, 3, &[Big(ic::PREVIEW, "Vista previa", part(Part::Preview)), Small(ic::PREVIOUS, "Registro anterior", part(Part::Record(-1))), Small(ic::NEXT, "Registro siguiente", part(Part::Record(1))), Small(ic::FIND, "Buscar destinatario", Action::MailMerge(mail_merge::Oc::Find))]),
    set("Finalizar", ic::FINISH, 5, &[Big(ic::FINISH, "Finalizar y combinar", part(Part::Finish))]),
];
const REVIEW_WRITER: &[Set] = &[
    set("Revisión", ic::SPELL, 6, &[Big(ic::SPELL, "", spell(Oo::Check)), TYPING, Small(ic::BOOK, "", wl(Am::Thesaurus)), Small(ic::COUNT, "", wt(Wt::WordCount)), CORRECT, CORRECT_SETUP]),
    set("Voz", ic::ALOUD, 4, &[Big(ic::ALOUD, "Leer en voz alta", Action::Shared(Cmd::Aloud(AloudOp::Read)))]),
    ACCESSIBLE,
    LANGUAGE,
    set("Comentarios", ic::COMMENTS, 4, &[Big(ic::COMMENT, "Nuevo comentario", wr(Wr::Comment)), BigList(ic::COMMENTS, "Comentarios", &[Inside("Editar/Comentarios")])]),
    set("Seguimiento", ic::TRACK, 5, &[Big(ic::TRACK, "", wr(Wr::Track)), Small(ic::CHANGES, "", wr(Wr::ShowChanges)), Small(ic::LIST, "", wl(Am::Changes(ChangeOp::Toggle)))]),
    set(
        "Cambios",
        ic::ACCEPT,
        5,
        &[
            Both(ic::ACCEPT, "Aceptar", wt(Wt::DecideNext(true)), &[on(wt(Wt::DecideNext(true))), on(wr(Wr::Decide(true))), on(wr(Wr::DecideAll(true)))]),
            Both(ic::REJECT, "Rechazar", wt(Wt::DecideNext(false)), &[on(wt(Wt::DecideNext(false))), on(wr(Wr::Decide(false))), on(wr(Wr::DecideAll(false)))]),
            Small(ic::PREVIOUS, "", wr(Wr::NextChange(-1))),
            Small(ic::NEXT, "", wr(Wr::NextChange(1))),
        ],
    ),
    set("Comparar", ic::COMPARE, 2, &[BigList(ic::COMPARE, "Comparar", &[on(wr(Wr::Compare(Task::Compare))), on(wr(Wr::Compare(Task::Combine)))])]),
    set("Proteger", ic::LOCK, 1, &[Big(ic::LOCK, "Guardar con contraseña", Action::Password(password::Op::SaveAs)), Big(ic::PROTECT, "Proteger el documento", wl(Am::Protect)), Small(ic::PROTECT, "Siguiente zona editable", wl(Am::NextZone)), Big(ic::REDACT, "", wl(Am::Redact(RedactOp::Menu)))]),
];
const LOOK_WRITER: &[Set] = &[
    set("Vistas", ic::READING, 6, &[Big(ic::READING, "", Action::Shared(Cmd::Reading(ReadOp::Toggle))), Big(ic::PAGE, "Diseño de impresión", part(Part::PrintView)), Big(ic::GLOBE, "", wl(Am::WebView)), Small(ic::BREAK, "", wl(Am::Blank))]),
    set("cinta::Mostrar", ic::RULER, 5, &[Small(ic::RULER, "", wl(Am::Rulers)), Small(ic::NAVIGATOR, "", wl(Am::Navigator)), Small(ic::MARKS, "", wl(Am::Marks)), Small(ic::TABLE, "", wl(Am::CellEdges)), Small(ic::STYLES, "", wl(Am::Styles)), Small(ic::OBJECTS, "", OBJECTS_PANE), Small(ic::CODES, "", wl(Am::AllCodes))]),
    set("Zoom", ic::ZOOM, 4, &[Big(ic::ZOOM, "", ZOOM_MENU), Big(ic::HUNDRED, "100%", zoom_to(To::Percent(100))), Small(ic::PAGE, "Una página", zoom_to(To::Whole)), Small(ic::READING, "Dos páginas", zoom_to(To::Pages(2))), Small(ic::FIT_WIDTH, "Ancho de página", zoom_to(To::Width))]),
    WINDOWS_SET,
    set("Dividir", ic::SPLIT, 2, &[Big(ic::SPLIT, "", Action::Shared(Cmd::Split))]),
    SCREEN,
];
const PARTS_OF_TABLE: Set = set(
    "Opciones de estilo",
    ic::CHECK,
    8,
    &[
        Small(ic::CHECK, table_looks::PARTS[0], part(Part::TablePart(0))),
        Small(ic::CHECK, table_looks::PARTS[1], part(Part::TablePart(1))),
        Small(ic::CHECK, table_looks::PARTS[4], part(Part::TablePart(4))),
        Small(ic::CHECK, table_looks::PARTS[2], part(Part::TablePart(2))),
        Small(ic::CHECK, table_looks::PARTS[3], part(Part::TablePart(3))),
        Small(ic::CHECK, table_looks::PARTS[5], part(Part::TablePart(5))),
    ],
);
const TABLE_DESIGN: &[Set] = &[
    PARTS_OF_TABLE,
    set("Estilos de tabla", ic::TABLE, 6, &[Tables(wl(Am::TableAutoFormat))]),
    set("Bordes y fondo", ic::BORDERS, 4, &[Big(ic::BORDERS, "", wl(Am::TableBorders)), Big(ic::BUCKET, "Color de las celdas", wl(Am::ShadeMenu)), Big(ic::CELL_STYLE, "", wl(Am::CellsMenu))]),
    set("Tabla", ic::GEAR, 3, &[Big(ic::GEAR, "", wl(Am::TableProps))]),
];
const TABLE_LAYOUT: &[Set] = &[
    set("Tabla", ic::SELECT_TABLE, 5, &[Big(ic::SELECT_TABLE, "", wt(Wt::SelectMenu)), Small(ic::GEAR, "Propiedades", wl(Am::TableProps)), Small(ic::CELL_MARGINS, "Márgenes", wl(Am::CellMargins))]),
    set(
        "Filas y columnas",
        ic::ROW_BELOW,
        7,
        &[
            BigList(ic::CELLS_OUT, "Eliminar", &[Inside("Tabla/Eliminar")]),
            Small(ic::ROW_ABOVE, "Fila encima", wl(Am::TableBefore(false))),
            Small(ic::ROW_BELOW, "Fila debajo", Action::TableCells(false, false)),
            Small(ic::MANY, "Insertar varias…", wt(Wt::InsertMany)),
            Small(ic::COLUMN_LEFT, "Columna a la izquierda", wl(Am::TableBefore(true))),
            Small(ic::COLUMN_RIGHT, "Columna a la derecha", Action::TableCells(true, false)),
        ],
    ),
    set("Combinar", ic::MERGE, 6, &[Small(ic::MERGE, "", wl(Am::Merge)), Small(ic::DIVIDE, "", wl(Am::Divide)), Small(ic::SPLIT_TABLE, "", wl(Am::SplitTable)), Small(ic::JOIN_TABLES, "", wl(Am::JoinTables))]),
    set("Tamaño", ic::CELLS_SIZE, 4, &[Big(ic::CELLS_SIZE, "Ancho y alto", wl(Am::TableSize)), Small(ic::FIT_COLUMNS, "Ancho óptimo", wt(Wt::FitColumns)), Small(ic::FIT_COLUMNS, "Ajustar a la página", wm(Wm::FitWindow)), Small(ic::SPREAD, "", wl(Am::Distribute(true))), Small(ic::SPREAD_ROWS, "", wl(Am::Distribute(false)))]),
    set("Alineación", ic::MIDDLE, 3, &[Two(
        &[button(ic::LEFT, Action::HAlign(0)), button(ic::CENTER, Action::HAlign(1)), button(ic::RIGHT, Action::HAlign(2))],
        &[Mini::Named(ic::TOP, "Alinear arriba", wl(Am::Cells(1, 0))), Mini::Named(ic::MIDDLE, "Alinear en el centro", wl(Am::Cells(1, 1))), Mini::Named(ic::BOTTOM, "Alinear abajo", wl(Am::Cells(1, 2)))],
    )]),
    set("Datos", ic::SORT, 3, &[Small(ic::SORT, "", wl(Am::Sort)), Small(ic::TO_TEXT, "Convertir en texto", wl(Am::TableToText)), Small(ic::FX, "", wl(Am::TableFormula)), Small(ic::UPDATE, "", wl(Am::UpdateFormulas)), Small(ic::NUMBER, "", wl(Am::TableNumbers)), Small(ic::HEADERS, "Repetir filas de título", part(Part::HeaderRows))]),
];
const PLACED_WRITER: Set = set(
    "Organizar",
    ic::ARRANGE,
    5,
    &[
        Big(ic::WRAP_TEXT, "Ajuste del texto…", wl(Am::WrapMenu)),
        Big(ic::ARRANGE, "Orden", wt(Wt::OrderMenu)),
        Small(ic::GROUP, "Agrupar", wl(Am::Group)),
        Small(ic::ALIGN, "", wm(Wm::AlignMenu)),
        SmallList(ic::TURN, "cinta::Girar", &[Named("Girar 90° a la derecha", wl(Am::Rotate(true))), Named("Girar 90° a la izquierda", wl(Am::Rotate(false))), Bar, Named("Voltear horizontalmente", wt(Wt::Flip(false))), Named("Voltear verticalmente", wt(Wt::Flip(true)))]),
        Small(ic::PLACE, "Posición y separación…", wl(Am::FramePosition)),
    ],
);
const SAID_WRITER: Set = set("Accesibilidad", ic::ALT_TEXT, 2, &[Small(ic::ALT_TEXT, "Texto alternativo…", wl(Am::AltText)), Small(ic::CAPTION, "Insertar leyenda…", wl(Am::Legend)), Small(ic::LINK, "Hipervínculo…", wl(Am::ObjectLink))]);
const PICTURE_WRITER: &[Set] = &[
    set("Ajustar", ic::EFFECTS, 6, &[CUTS_OUT, Big(ic::PICTURE_SETUP, "Formato de imagen", PICTURE_FORM), FILTERS, RECOLORS, Small(ic::REPLACE_PICTURE, "Reemplazar imagen…", wt(Wt::ReplacePicture)), Small(ic::SAVE_PICTURE, "Guardar imagen…", wt(Wt::SavePicture))]),
    SAID_WRITER,
    PLACED_WRITER,
    set("Tamaño", ic::CROP, 5, &[Big(ic::CROP, "Recortar", wl(Am::Crop)), Small(ic::CROP, "Recortar en %…", wl(Am::CropNumbers)), Small(ic::SIZE, "Tamaño…", wl(Am::Size)), Small(ic::FRAME, "Borde…", wl(Am::Border)), MAP]),
    EVERYTHING,
];
const SHAPE_WRITER: &[Set] = &[
    set("Insertar formas", ic::SHAPES, 4, &[Big(ic::SHAPES, "Formas", wl(Am::ShapesMenu)), Big(ic::TEXT_BOX, "", wl(Am::Draw(0)))]),
    set("Estilos de forma", ic::AREA, 6, &[Big(ic::AREA, "Relleno", wl(Am::Fill)), Big(ic::PENCIL, "Contorno", wl(Am::Border)), Big(ic::EFFECTS, "Efectos…", wl(Am::Effects)), Big(ic::TEXT_IN, "Texto de la forma…", wl(Am::ShapeText)), Small(ic::AREA, "Forma predeterminada", usual::ORDER)]),
    SAID_WRITER,
    PLACED_WRITER,
    set("Tamaño", ic::SIZE, 3, &[Big(ic::SIZE, "Tamaño…", wl(Am::Size))]),
    EVERYTHING,
];
const CHART_WRITER: &[Set] = &[CHART_LAYOUT, CHART_PART, CHART_LOOKS, CHART_PALETTES, CHART_STYLE, CHART_DATA_LINKED, SAID_WRITER, PLACED_WRITER, set("Tamaño", ic::SIZE, 3, &[Big(ic::SIZE, "Tamaño…", wl(Am::Size))]), EVERYTHING];
const fn chart(o: OfChart) -> Action {
    Action::Ribbon(crate::ui::ribbon::Op::Chart(o))
}
const CHART_LAYOUT: Set = set("Diseño de gráfico", ic::CHART_PARTS, 6, &[Big(ic::CHART_PARTS, "Agregar elemento", chart(OfChart::Elements)), Big(ic::CHART_AXES, "Ejes", chart(OfChart::Page(3)))]);
const CHART_PART: Set = set("Selección actual", ic::CHART_PARTS, 5, &[Small(ic::CHART_PARTS, "Elementos del gráfico", chart(OfChart::Parts)), Small(ic::GEAR, "Formato de la selección…", chart(OfChart::FormatPart))]);
const CHART_STYLE: Set = set("Series y letra", ic::CHART_COLORS, 5, &[Big(ic::CHART_COLORS, "Colores de las series", chart(OfChart::Page(4))), Big(ic::LETTER, "Letra", chart(OfChart::Page(5)))]);
/// The styles and the palettes, drawn.
const CHART_LOOKS: Set = set("Estilos de gráfico", ic::DESIGN, 7, &[Gallery(chart(OfChart::Styles), 8)]);
const CHART_PALETTES: Set = set("Colores del gráfico", ic::CHART_COLORS, 5, &[Gallery(chart(OfChart::Palettes), 6)]);
const CHART_KINDS: Item = Big(ic::CHART, "Cambiar tipo de gráfico", chart(OfChart::Kinds));
const CHART_NUMBERS: Item = Big(ic::DATA_EDIT, "Seleccionar datos", chart(OfChart::Page(1)));
const CHART_SWAP: Item = Big(ic::SWAP, "Cambiar entre filas y columnas", chart(OfChart::Swap));
const CHART_EDIT: Item = Big(ic::GEAR, "Editar gráfico…", opens(Open::Chart));
const CHART_DATA: Set = set("Datos y tipo", ic::DATA_EDIT, 9, &[CHART_KINDS, CHART_NUMBERS, CHART_SWAP, CHART_EDIT]);
/// In a document or a slide it may be linked to a workbook.
const CHART_DATA_LINKED: Set = set("Datos y tipo", ic::DATA_EDIT, 9, &[CHART_KINDS, CHART_NUMBERS, CHART_SWAP, CHART_EDIT, Big(ic::UPDATE, "Gráficos vinculados…", CHART_LINKS)]);
const EDIT_DIAGRAM: Set = set("Diagrama", ic::DIAGRAM, 6, &[Big(ic::DIAGRAM, "Editar diagrama…", Action::Shared(Cmd::Diagram))]);
const DIAGRAM_WRITER: &[Set] = &[EDIT_DIAGRAM, SAID_WRITER, PLACED_WRITER, set("Tamaño", ic::SIZE, 3, &[Big(ic::SIZE, "Tamaño…", wl(Am::Size))]), EVERYTHING];

// ---------- Calc ----------

const INSERT_IN_CALC: &[Set] = &[
    set("Tablas", ic::PIVOT, 9, &[Big(ic::PIVOT, "", data(Da::Pivot)), Big(ic::TABLE, "", dt(Dt::Table(0)))]),
    set("Ilustraciones", ic::PICTURE, 7, &[Big(ic::PICTURE, "", Action::Image), Big(ic::SHAPES, "Formas", dt(Dt::Menu(Group::Shapes))), BY_HAND, Small(ic::CAMERA, "Imagen vinculada", opens(Open::Camera)), SMALL_DIAGRAM, SMALL_QR, OBJECT_LIST]),
    set("Gráficos", ic::CHART, 8, &[Big(ic::ADVISED, "Gráficos recomendados", data(Da::Advised)), Big(ic::CHART, "", Action::ChartMenu), Big(ic::SPARK, "", dt(Dt::Menu(Group::Sparklines)))]),
    set("cinta::Filtros", ic::SLICER, 4, &[Big(ic::SLICER, "Segmentación de datos", dt(Dt::Slicers)), Big(ic::TIMELINE, "Escala de tiempo", dt(Dt::Timelines))]),
    set("Vínculos", ic::LINK, 5, &[Big(ic::LINK, "Hipervínculo…", opens(Open::Link))]),
    set("Comentarios", ic::COMMENT, 4, &[BigList(ic::COMMENT, "Comentario", &[on(opens(Open::Thread)), on(opens(Open::Note)), Entry::Rest("Insertar")])]),
    set("Texto", ic::HEADER, 3, &[Small(ic::HEADER, "", Action::OpenHeaderFooter(false)), Small(ic::FOOTER, "Pie y número", Action::OpenHeaderFooter(true)), ART, SIGNATURE_LINE]),
    set("Símbolos", ic::OMEGA, 3, &[Big(ic::EQUATION, "", Action::Equation), FIELD_SIGNS]),
    set("Controles", ic::CONTROLS, 1, &[
        Big(ic::CONTROLS, "Controles", dt(Dt::Menu(Group::Controls))),
        Both(ic::CHECK, "Casillas", more(More::Checkboxes(true)), &[on(more(More::Checkboxes(true))), on(more(More::Checkboxes(false)))]),
    ]),
];
const LAYOUT_CALC: &[Set] = &[
    set("Temas", ic::COLORS, 4, &[Big(ic::COLORS, "", more(More::Theme))]),
    cornered(
        "Configurar página",
        ic::PAGE_SETUP,
        6,
        opens(Open::SheetPaper),
        &[
            Big(ic::MARGINS, "Márgenes", part(Part::Margins)),
            Big(ic::TURNED, "Orientación", part(Part::Turned)),
            Big(ic::PAPER, "Tamaño", part(Part::Paper)),
            BigList(ic::PRINT_AREA, "Área de impresión", &[on(Action::Dialog(Act::DoSheet(SheetOp::Area(true)))), on(Action::Dialog(Act::DoSheet(SheetOp::Area(false))))]),
            Big(ic::BREAK, "", dt(Dt::Menu(Group::Breaks))),
            Big(ic::PRINTER, "Imprimir títulos y cuadrícula…", opens(Open::SheetPrint)),
        ],
    ),
    set("Ajustar área de impresión", ic::FIT_PAGES, 5, &[Big(ic::FIT_PAGES, "Ajustar a la página", part(Part::Fit))]),
    set("Opciones de la hoja", ic::GRID, 5, &[Small(ic::GRID, "", more(More::Show(Shows::Gridlines))), Small(ic::HEADERS, "Encabezados", more(More::Show(Shows::Headers))), Small(ic::TO_LEFT, "De derecha a izquierda", cells(CellsOp::RightToLeft))]),
    set("Organizar", ic::ARRANGE, 4, &[BigList(ic::ARRANGE, "Organizar", &[Inside("Formato/Organizar")])]),
    set("Párrafo", ic::JUSTIFY, 1, &[Big(ic::JUSTIFY, "Párrafo…", obj(OpO::Paragraph))]),
];
const SUMS: &[Entry] = &[
    Named("Suma", part(Part::Total(0))), Named("Promedio", part(Part::Total(1))), Named("Contar números", part(Part::Total(2))), Named("Máximo", part(Part::Total(3))), Named("Mínimo", part(Part::Total(4))),
    Bar, on(opens(Open::FunctionWizard)),
];
const FORMULAS: &[Set] = &[
    set("Biblioteca de funciones", ic::FX, 7, &[
        Big(ic::FX, "Asistente de funciones", opens(Open::FunctionWizard)),
        Both(ic::SUM, "", Action::Sum, SUMS),
        Big(ic::RECENT, "Usadas recientemente", part(Part::Functions(1))),
        Small(ic::MONEY, "Financieras", part(Part::Functions(9))),
        Small(ic::LOGIC, "Lógicas", part(Part::Functions(7))),
        Small(ic::LETTERS_FX, "Texto", part(Part::Functions(5))),
        Small(ic::DAYS, "Fecha y hora", part(Part::Functions(6))),
        Small(ic::LOOKUP, "Búsqueda y referencia", part(Part::Functions(4))),
        Small(ic::ANGLE, "Matemáticas y trigonometría", part(Part::Functions(2))),
        BigList(ic::BOOKS, "Más funciones", &[Named("Estadística", part(Part::Functions(3))), Named("Ingeniería", part(Part::Functions(11))), Named("Información", part(Part::Functions(8))), Named("Base de datos", part(Part::Functions(10)))]),
    ]),
    set("Nombres definidos", ic::TAG, 5, &[Big(ic::TAG, "", opens(Open::Names)), Small(ic::FIELD, "", more(More::Names)), Small(ic::HEADERS, "Crear con los títulos…", more(More::Titles))]),
    set("Auditoría de fórmulas", ic::TRACE, 6, &[
        Small(ic::TRACE_BACK, "Rastrear precedentes", dt(Dt::Trace(true))),
        Small(ic::TRACE_ON, "Rastrear dependientes", dt(Dt::Trace(false))),
        Small(ic::TRACE_OFF, "Quitar las flechas", dt(Dt::ClearTraces)),
        Small(ic::CODES, "", cells(CellsOp::Formulas)),
        Small(ic::VALUES, "Convertir en valores", more(More::ToValues)),
        Small(ic::DOTS, "Más comprobaciones", dt(Dt::Menu(Group::Trace))),
    ]),
    set("Cálculo", ic::CALCULATE, 4, &[Big(ic::CALCULATE, "", cells(CellsOp::Recalculate)), Big(ic::GEAR, "Opciones de cálculo", cells(CellsOp::Calculation))]),
];
const DATA_TAB: &[Set] = &[
    set("Obtener datos", ic::IMPORT, 4, &[Big(ic::IMPORT, "", data(Da::ImportCsv)), Small(ic::TABLE, "", data(Da::FromFile)), Small(ic::LINK, "", data(Da::FromWeb)), Small(ic::UPDATE, "", data(Da::RefreshAll(false))), Small(ic::TABLE, "Orígenes de los datos…", opens(Open::Sources)), Small(ic::LINK, "Vínculos con otros libros…", opens(Open::Books)), Small(ic::GEAR, "Al guardar como CSV…", data(Da::CsvOutput))]),
    set(
        "Ordenar y filtrar",
        ic::FUNNEL,
        8,
        &[Small(ic::UP_AZ, "De menor a mayor", Action::Sort(false)), Small(ic::DOWN_ZA, "De mayor a menor", Action::Sort(true)), Big(ic::SORT, "", opens(Open::Sort)), Big(ic::FILTER, "", Action::Filter), Small(ic::ERASER, "Borrar el filtro", dt(Dt::AllRows)), Small(ic::UPDATE, "Volver a aplicar", dt(Dt::Reapply)), SmallList(ic::FUNNEL, "Avanzadas", &[Inside("Datos/Filtrar por esta celda"), Bar, on(opens(Open::Standard(u32::MAX))), on(dt(Dt::Menu(Group::Filter)))])],
    ),
    set(
        "Herramientas de datos",
        ic::TO_COLUMNS,
        6,
        &[
            Big(ic::TO_COLUMNS, "Texto en columnas", opens(Open::Columns)),
            Small(ic::FLASH, "", more(More::FlashFill)),
            Small(ic::DUPLICATES, "", opens(Open::Duplicates)),
            SmallBoth(ic::VALID, "", opens(Open::Validation), &[on(opens(Open::Validation)), on(more(More::Invalid))]),
            Small(ic::FORM, "", opens(Open::DataForm)),
            SmallList(ic::DOTS, "Más herramientas", &[on(hd(Hd::EmptyRows)), on(hd(Hd::Trim)), on(quick(Quick::ToNumbers)), on(more(More::ToValues)), Bar, on(more(More::Random)), on(more(More::Shuffle)), Bar, Entry::Rest("Datos"), Entry::Rest("Hoja")]),
        ],
    ),
    set("Análisis", ic::WHAT_IF, 5, &[Big(ic::WHAT_IF, "Calcular y analizar", dt(Dt::Menu(Group::Compute))), Small(ic::TARGET, "", data(Da::GoalSeek)), Small(ic::FORECAST, "", dt(Dt::Forecast)), Small(ic::STATISTICS, "Estadísticas", data(Da::Statistics)), Small(ic::COUNT, "Estadísticas del libro…", more(More::Census))]),
    set("Esquema", ic::OUTLINE_ROWS, 3, &[BigList(ic::OUTLINE_ROWS, "Agrupar", &[Inside("Datos/Agrupar y esquema")]), Big(ic::SUBTOTAL, "", data(Da::Subtotals))]),
];
const REVIEW_CALC: &[Set] = &[
    set("Revisión", ic::SPELL, 6, &[Big(ic::SPELL, "", spell(Oo::Check)), TYPING, CORRECT, CORRECT_SETUP, Small(ic::FILL_DOWN, "", Action::Dialog(Act::Calc(calc_tools::CalcAct::ToggleAutoInput)))]),
    ACCESSIBLE,
    LANGUAGE,
    set("Comentarios", ic::COMMENT, 4, &[Big(ic::COMMENT, "Nuevo comentario", opens(Open::Thread)), Small(ic::NOTE, "Insertar nota…", opens(Open::Note)), Small(ic::NEXT, "", quick(Quick::Comment(true))), Small(ic::PREVIOUS, "", quick(Quick::Comment(false))), SmallList(ic::COMMENTS, "Todos los comentarios", &[on(more(More::Notes(Some(true)))), on(more(More::Notes(Some(false)))), Bar, on(quick(Quick::ClearNotes)), on(more(More::Notes(None)))])]),
    set("Seguimiento", ic::TRACK, 5, &[Big(ic::TRACK, "", tr(Tr::Record)), Small(ic::CHANGES, "", tr(Tr::Show)), Small(ic::LIST, "", tr(Tr::List)), Small(ic::COMMENT, "Comentario del cambio…", tr(Tr::Note))]),
    set(
        "Cambios",
        ic::ACCEPT,
        5,
        &[
            Both(ic::ACCEPT, "Aceptar", tr(Tr::Here(true)), &[on(tr(Tr::Here(true))), on(tr(Tr::All(true)))]),
            Both(ic::REJECT, "Rechazar", tr(Tr::Here(false)), &[on(tr(Tr::Here(false))), on(tr(Tr::All(false)))]),
            Small(ic::PREVIOUS, "", tr(Tr::Next(-1))),
            Small(ic::NEXT, "", tr(Tr::Next(1))),
        ],
    ),
    set(
        "Proteger",
        ic::LOCK,
        6,
        &[
            BigList(ic::LOCK, "Proteger hoja", &[on(opens(Open::Protect(Some(0)))), on(opens(Open::Unprotect(Some(0)))), Bar, on(quick(Quick::Lock)), on(opens(Open::AllowedRanges))]),
            BigList(ic::BOOKS, "Proteger libro", &[on(opens(Open::Protect(None))), on(opens(Open::Unprotect(None))), Bar, on(Action::Password(password::Op::SaveAs)), Entry::Rest("Herramientas")]),
        ],
    ),
];
const LOOK_CALC: &[Set] = &[
    set("Vistas del libro", ic::PAGE, 6, &[Small(ic::BREAK, "Saltos de página", dt(Dt::BreakView)), Small(ic::PAGE, "", dt(Dt::PageView)), Small(ic::VIEWS, "", dt(Dt::CustomViews))]),
    set("cinta::Mostrar", ic::GRID, 5, &[Small(ic::GRID, "", more(More::Show(Shows::Gridlines))), Small(ic::HEADERS, "Encabezados", more(More::Show(Shows::Headers))), Small(ic::ZERO, "", more(More::Show(Shows::Zeros))), Small(ic::FX, "", more(More::FormulaBar)), Small(ic::HIGHLIGHT, "", more(More::Colors)), Small(ic::MIDDLE, "Fila y columna", hd(Hd::Cross)), Small(ic::OBJECTS, "", OBJECTS_PANE), Small(ic::CODES, "", cells(CellsOp::Formulas))]),
    set("Zoom", ic::ZOOM, 4, &[Big(ic::ZOOM, "", ZOOM_MENU)]),
    set(
        "Inmovilizar",
        ic::FREEZE,
        7,
        &[Both(ic::FREEZE, "Inmovilizar", Action::Freeze, &[on(Action::Freeze), on(cells(CellsOp::FreezeFirst(true))), on(cells(CellsOp::FreezeFirst(false)))]), Big(ic::SPLIT, "", Action::Dialog(Act::Calc(calc_tools::CalcAct::Split)))],
    ),
    WINDOWS_SET,
    SCREEN,
];
const SHEET_TABLE: &[Set] = &[
    set("Tabla", ic::TABLE, 6, &[Big(ic::TABLE, "", dt(Dt::Table(1))), Big(ic::TO_TEXT, "", dt(Dt::Table(2)))]),
    set("Herramientas", ic::PIVOT, 5, &[Big(ic::PIVOT, "", data(Da::Pivot)), Small(ic::DUPLICATES, "", opens(Open::Duplicates)), Small(ic::SLICER, "Segmentación de datos…", dt(Dt::Slicers)), Small(ic::FILTER, "", Action::Filter)]),
    PARTS_OF_TABLE,
    set("Estilos de tabla", ic::CELL_STYLE, 4, &[Tables(dt(Dt::Table(1))), Big(ic::CELL_STYLE, "", dt(Dt::Autoformat))]),
];
const PIVOT_TAB: &[Set] = &[
    set("Tabla dinámica", ic::PIVOT, 7, &[Big(ic::PIVOT, "Campos y filtros", data(Da::Pivot)), Big(ic::UPDATE, "", data(Da::Refresh)), Small(ic::DESIGN, "Diseño", data(Da::DDesign)), Small(ic::SPLIT, "Páginas de filtro", data(Da::FilterPages)), Small(ic::ERASER, "Quitar", data(Da::RemovePivot))]),
    set("cinta::Campo", ic::SORT, 6, &[Small(ic::SORT, "", data(Da::DOrder)), Small(ic::GROUP, "", data(Da::DGroups(true))), Small(ic::BOX, "", data(Da::DGroups(false))), Small(ic::OUTLINE_ROWS, "Mostrar u ocultar el detalle", data(Da::Collapse)), Small(ic::LIST, "Ver las filas de este valor", data(Da::Behind)), Small(ic::FX, "", data(Da::DFormula(true)))]),
    set("Filtros", ic::SLICER, 4, &[Big(ic::SLICER, "Segmentación de datos", dt(Dt::Slicers)), Big(ic::TIMELINE, "Escala de tiempo", dt(Dt::Timelines))]),
    set("Gráfico", ic::CHART, 5, &[Big(ic::CHART, "", dt(Dt::Table(3))), Big(ic::ADVISED, "Tipo de gráfico", dt(Dt::Table(4)))]),
];
const PLACED_CALC: Set = set(
    "Organizar",
    ic::ARRANGE,
    5,
    &[BigList(ic::ARRANGE, "Organizar", &[Inside("Formato/Organizar")]), Small(ic::ALIGN, "Alinear", dt(Dt::Menu(Group::Align))), Small(ic::GROUP, "", ob(Ask::Group)), Small(ic::PLACE, "", ob(Ask::Place)), Small(ic::COPY, "", ob(Ask::Duplicate)), Small(ic::FIT, "", ob(Ask::FitCell)), Small(ic::MOVE_SLIDE, "", hd(Hd::SheetsMenu))],
);
const SAID_CALC: Set = set("Accesibilidad", ic::ALT_TEXT, 2, &[Big(ic::ALT_TEXT, "Texto alternativo…", wl(Am::Check(CheckOp::Describe)))]);
const PICTURE_CALC: &[Set] = &[
    set("Ajustar", ic::EFFECTS, 6, &[CUTS_OUT, Big(ic::PICTURE_SETUP, "Formato de imagen", PICTURE_FORM), FILTERS, RECOLORS, Small(ic::REPLACE_PICTURE, "Reemplazar imagen…", opens(Open::ReplacePicture))]),
    SAID_CALC,
    PLACED_CALC,
    EVERYTHING,
];
const SHAPE_CALC: &[Set] = &[set("Forma", ic::SHAPES, 6, &[Big(ic::AREA, "Editar la forma…", dt(Dt::EditShape)), Big(ic::SHAPES, "Formas", dt(Dt::Menu(Group::Shapes))), Small(ic::AREA, "Forma predeterminada", usual::ORDER)]), SAID_CALC, PLACED_CALC, EVERYTHING];
const CHART_CALC: &[Set] = &[CHART_LAYOUT, CHART_PART, CHART_LOOKS, CHART_PALETTES, CHART_STYLE, CHART_DATA, SAID_CALC, PLACED_CALC, EVERYTHING];
const SLICER_TAB: &[Set] = &[set("Segmentación", ic::SLICER, 6, &[Big(ic::SLICER, "Configurar la segmentación", dt(Dt::SlicerSettings))]), PLACED_CALC, EVERYTHING];
const DIAGRAM_CALC: &[Set] = &[EDIT_DIAGRAM, SAID_CALC, PLACED_CALC, EVERYTHING];

// ---------- Impress ----------

const LINKS_IMPRESS: Set = set("Vínculos", ic::LINK, 5, &[Big(ic::LINK, "", Action::Herr(Hr::Link)), Big(ic::HAND, "Acción al hacer clic", obj(OpO::ClickAction)), Big(ic::UPDATE, "Gráficos vinculados…", CHART_LINKS), BigList(ic::ZOOM, "Zoom", &[on(deck(DeckCmd::SummaryZoom)), on(deck(DeckCmd::SectionZoom)), on(deck(DeckCmd::Zoom)), Bar, on(deck(DeckCmd::RenewZooms))])]);
const LINKS_SLIDES: Set = set("Vínculos", ic::LINK, 5, &[Big(ic::LINK, "", Action::Herr(Hr::Link)), Big(ic::HAND, "Acción al hacer clic", obj(OpO::ClickAction)), Big(ic::UPDATE, "Gráficos vinculados…", CHART_LINKS)]);
const COMMENTS_SLIDES: Set = set("Comentarios", ic::COMMENT, 4, &[Big(ic::COMMENT, "Nuevo comentario", obj(OpO::NewComment)), Big(ic::COMMENTS, "Comentarios", obj(OpO::Comments))]);
const TEXT_SLIDES_REST: [Item; 4] = [Small(ic::HEADER, "Encabezado y pie", master(OpP::Footer)), ART, OBJECT_LIST, Small(ic::FIELD, "", deck(DeckCmd::FieldMenu))];
const SYMBOLS: Set = set("Símbolos", ic::OMEGA, 3, &[Big(ic::EQUATION, "", Action::Equation), FIELD_SIGNS]);
const INSERT_IN_IMPRESS: &[Set] = &[
    set(
        "Diapositivas",
        ic::NEW_SLIDE,
        7,
        &[Big(ic::NEW_SLIDE, "Nueva diapositiva", im(Im::NewSlideMenu)), SmallList(ic::IMPORT, "Reutilizar", &[on(deck(DeckCmd::Import)), on(deck(DeckCmd::Summary)), on(deck(DeckCmd::Expand))]), SmallList(ic::MOVE_SLIDE, "cinta::Diapositiva", SLIDE_LIST)],
    ),
    set("Tablas", ic::TABLE, 9, &[Big(ic::TABLE, "", Action::TableMenu)]),
    set("Imágenes", ic::PICTURE, 8, &[PICTURE_OR_GALLERY, Big(ic::ALBUM, "", deck(DeckCmd::Album))]),
    set("Ilustraciones", ic::SHAPES, 7, &[BigList(ic::SHAPES, "Formas", &[Inside("Insertar/Forma")]), BigList(ic::CRAYON, "Dibujar a mano", &[Inside("Insertar/Dibujar a mano")]), Small(ic::CHART, "", opens(Open::NewChart)), SMALL_DIAGRAM, SMALL_QR]),
    LINKS_IMPRESS,
    COMMENTS_SLIDES,
    set("Texto", ic::TEXT_BOX, 6, &[Big(ic::TEXT_BOX, "", show(OpX::Place(crate::ui::impress::TEXT_BOX))), TEXT_SLIDES_REST[0], TEXT_SLIDES_REST[1], TEXT_SLIDES_REST[2], TEXT_SLIDES_REST[3]]),
    SYMBOLS,
    set("Multimedia", ic::MEDIA, 2, &[Big(ic::MEDIA, "", show(OpX::InsertMedia))]),
];
const DESIGN_IMPRESS: &[Set] = &[
    set("Temas", ic::DESIGN, 6, &[Gallery(DESIGNS, 8)]),
    set("Variantes", ic::COLORS, 4, &[Big(ic::COLORS, "", master(OpP::Colors))]),
    set("Personalizar", ic::BACKGROUND, 5, &[Big(ic::PAPER, "Tamaño de diapositiva", part(Part::SlideSizes)), Big(ic::BACKGROUND, "", master(OpP::BackgroundMenu)), Small(ic::LAYOUT, "", im(Im::LayoutMenu)), Small(ic::PAGE_SETUP, "Propiedades", SLIDE_PROPERTIES)]),
    set("Patrones", ic::MASTER, 4, &[Big(ic::MASTER, "", im(Im::Mode(2)))]),
];
/// While the masters are changed.
const EDIT_MASTER: Set = set("Modificar patrón", ic::MASTER, 6, &[Big(ic::NEW_SLIDE, "Patrón nuevo", deck(DeckCmd::NewMaster)), Small(ic::COPY, "Duplicar", deck(DeckCmd::CopyMaster)), Small(ic::FIELD, "Cambiar el nombre…", deck(DeckCmd::RenameMaster)), Small(ic::REJECT, "Eliminar", deck(DeckCmd::DeleteMaster))]);
const LEAVE_MASTER: Set = set("Cerrar", ic::NORMAL, 7, &[Big(ic::NORMAL, "Cerrar vista de patrón", im(Im::Mode(0)))]);
const MASTER_IMPRESS: &[Set] = &[
    EDIT_MASTER,
    set("Diseños", ic::LAYOUT, 6, &[Big(ic::LAYOUT, "Diseño nuevo", deck(DeckCmd::NewLayout)), Big(ic::HEADER, "Marcadores", deck(DeckCmd::HolderMenu))]),
    set("Temas", ic::DESIGN, 5, &[Big(ic::DESIGN, "Temas", DESIGNS), Big(ic::COLORS, "", master(OpP::Colors))]),
    set("cinta::Fondo", ic::BACKGROUND, 4, &[Big(ic::BACKGROUND, "", master(OpP::BackgroundMenu)), Big(ic::PAPER, "Tamaño de diapositiva", part(Part::SlideSizes))]),
    LEAVE_MASTER,
];
const MASTER_DRAW: &[Set] = &[EDIT_MASTER, set("cinta::Fondo", ic::BACKGROUND, 4, &[Big(ic::BACKGROUND, "", master(OpP::BackgroundMenu)), Big(ic::COLORS, "", master(OpP::Colors))]), LEAVE_MASTER];
const TRANSITIONS: &[Set] = &[
    set("Vista previa", ic::PLAY_HERE, 3, &[Big(ic::PLAY_HERE, "", Action::PresentHere)]),
    set("Transición a esta diapositiva", ic::TRANSITION, 7, &[Gallery(im(Im::TransitionMenu), 12), Big(ic::MOVE_SLIDE, "Opciones de efectos", at_hand(Hand::Ways))]),
    cornered("Intervalos", ic::CLOCK, 8, show(OpX::TransitionOptions), &[
        Two(&[Mini::Value(132., "Duración", at_hand(Hand::Lengths))], &[Mini::Value(132., "Pasar sola", at_hand(Hand::Stays))]),
        Small(ic::CHECK, "Pasar al hacer clic", at_hand(Hand::Click)),
        Small(ic::MEDIA, "Sonido…", show(OpX::TransitionOptions)),
        Small(ic::SORTER, "Aplicar a todas", im(Im::TransitionAll)),
    ]),
];
const ANIMATIONS: &[Set] = &[
    set("Vista previa", ic::PLAY_HERE, 4, &[Big(ic::STAR_PLAY, "Ver los efectos aquí", show(OpX::SeeEffects)), Big(ic::PLAY_HERE, "", Action::PresentHere)]),
    set("Animación", ic::STAR, 7, &[Gallery(im(Im::AnimationMenu), 11), Big(ic::GEAR, "Opciones de efectos", at_hand(Hand::Choices))]),
    set("Animación avanzada", ic::LIST, 5, &[Big(ic::STAR, "Más efectos…", show(OpX::AddEffect)), Small(ic::LIST, "Panel de animación…", show(OpX::AnimationPane)), Small(ic::FREEHAND, "Dibujar trayectoria", show(OpX::DrawPath))]),
    cornered("Intervalos", ic::CLOCK, 8, show(OpX::AnimationPane), &[
        Two(&[Mini::Value(196., "Empieza", at_hand(Hand::Starts))], &[Mini::Value(108., "Duración", at_hand(Hand::EffectLengths)), Mini::Value(87., "Retraso", at_hand(Hand::Delays))]),
        Small(ic::PREVIOUS, "Mover antes", at_hand(Hand::Sooner(true))),
        Small(ic::NEXT, "Mover después", at_hand(Hand::Sooner(false))),
    ]),
];
const SHOWING: &[Set] = &[
    set("Iniciar presentación", ic::PLAY, 6, &[Big(ic::PLAY, "", Action::Present), Big(ic::PLAY_HERE, "", Action::PresentHere), Big(ic::PLAY_WINDOW, "", show(OpX::InWindow)), BigList(ic::CUSTOM_SHOW, "Presentaciones a medida", &[on(show(OpX::CustomShows)), Entry::Rest("Presentación")])]),
    set("Grabar", ic::MICROPHONE, 4, &[BigList(ic::MICROPHONE, "Grabar", &[on(show(OpX::Record(false))), on(show(OpX::Record(true))), Bar, on(show(OpX::ClearRecorded(false))), on(show(OpX::ClearRecorded(true)))])]),
    set("Configurar", ic::SHOW_SETUP, 5, &[Big(ic::SHOW_SETUP, "Configurar presentación", show(OpX::ShowSettings)), Big(ic::HIDE_SLIDE, "Ocultar diapositiva", im(Im::Hide)), Big(ic::CLOCK, "", show(OpX::Rehearse)), Small(ic::CHECK, "Usar los tiempos", at_hand(Hand::Show(1))), Small(ic::CHECK, "Reproducir la narración", at_hand(Hand::Show(2))), Small(ic::CHECK, "Repetir hasta pulsar Esc", at_hand(Hand::Show(3)))]),
    set("Monitores", ic::SHOW_SETUP, 5, &[Small(ic::CHECK, "Consola del presentador", at_hand(Hand::Show(0)))]),
];
const SPELL_SLIDES: Set = set("Revisión", ic::SPELL, 6, &[Big(ic::SPELL, "", spell(Oo::Check)), TYPING, Small(ic::BOOK, "", wl(Am::Thesaurus)), CORRECT, CORRECT_SETUP]);
const COMPARE_SLIDES: Set = set("Comparar", ic::COMPARE, 2, &[Big(ic::COMPARE, "Comparar", deck(DeckCmd::Versus))]);
const PASSWORDS: Set = set("Proteger", ic::LOCK, 1, &[Big(ic::LOCK, "Guardar con contraseña", Action::Password(password::Op::SaveAs))]);
const REVIEW_IMPRESS: &[Set] = &[SPELL_SLIDES, ACCESSIBLE, LANGUAGE, COMMENTS_SLIDES, COMPARE_SLIDES, PASSWORDS];
const ZOOM_SLIDES: Set = set("Zoom", ic::ZOOM, 4, &[Big(ic::ZOOM, "", ZOOM_MENU), Small(ic::ZOOM, "", Action::Zoom(1)), Small(ic::ZOOM_OUT, "", Action::Zoom(-1)), Small(ic::FIT, "", Action::Zoom(0)), Small(ic::FULL, "Ver lo elegido", dr(DrawCmd::ZoomSelection))]);
const LOOK_IMPRESS: &[Set] = &[
    set("Vistas de presentación", ic::NORMAL, 6, &[Big(ic::NORMAL, "", im(Im::Mode(0))), Small(ic::OUTLINE, "", im(Im::Mode(3))), Small(ic::SORTER, "Clasificador", im(Im::Mode(1))), Small(ic::NOTES_PAGE, "", im(Im::Mode(4)))]),
    set("Vistas de patrón", ic::MASTER, 5, &[Big(ic::MASTER, "Patrón de diapositivas", im(Im::Mode(2))), Big(ic::NOTES_PAGE, "Patrón de notas", deck(DeckCmd::NotesMaster)), Big(ic::PRINTER, "Patrón de documentos", deck(DeckCmd::HandoutMaster))]),
    set("cinta::Mostrar", ic::RULER, 5, &[Small(ic::RULER, "", dr(DrawCmd::Rulers)), Small(ic::GRID, "", obj(OpO::Snap(SnapCmd::Menu))), SmallList(ic::RECOLOR, "Color o escala de grises", &[Inside("Ver/Color o escala de grises")]), Small(ic::NOTES_PAGE, "", Action::Notes), Small(ic::PROPERTIES, "", thing(ObjectCmd::Properties)), Small(ic::OBJECTS, "", thing(ObjectCmd::Pane))]),
    ZOOM_SLIDES,
    WINDOWS_SET,
    SCREEN,
];
const TABLE_SLIDES: &[Set] = &[
    PARTS_OF_TABLE,
    set("Estilos de tabla", ic::TABLE, 6, &[Tables(obj(OpO::TableDialog(0))), Big(ic::CELL_STYLE, "Formato de celdas…", obj(OpO::TableDialog(1))), Big(ic::BUCKET, "Relleno", Action::MenuColor(true)), Big(ic::BORDERS, "Bordes", at_hand(Hand::Lines))]),
    EVERYTHING,
];
const TABLE_SLIDES_LAYOUT: &[Set] = &[
    set("Tabla", ic::SELECT_TABLE, 2, &[BigList(ic::SELECT_TABLE, "Seleccionar", &[Named("Seleccionar fila", at_hand(Hand::Pick(0))), Named("Seleccionar columna", at_hand(Hand::Pick(1))), Named("Seleccionar tabla", at_hand(Hand::Pick(2)))])]),
    set(
        "Filas y columnas",
        ic::ROW_BELOW,
        7,
        &[
            BigList(ic::CELLS_OUT, "Eliminar", &[Named("Eliminar fila", im(Im::Table(2))), Named("Eliminar columna", im(Im::Table(5))), Bar, Named("Eliminar tabla", im(Im::DeleteShapes))]),
            Small(ic::ROW_ABOVE, "Fila encima", im(Im::Table(0))),
            Small(ic::ROW_BELOW, "Fila debajo", im(Im::Table(1))),
            Small(ic::COLUMN_LEFT, "Columna a la izquierda", im(Im::Table(3))),
            Small(ic::COLUMN_RIGHT, "Columna a la derecha", im(Im::Table(4))),
        ],
    ),
    set("Combinar", ic::MERGE, 5, &[Small(ic::MERGE, "Combinar celdas", obj(OpO::Merge)), Small(ic::BOX, "Separar celdas", obj(OpO::Split)), Small(ic::DIVIDE, "Dividir celda…", obj(OpO::SplitDialog))]),
    set("Tamaño", ic::SPREAD, 5, &[Two(&[Mini::Value(126., "Alto", at_hand(Hand::LineSize(true)))], &[Mini::Value(126., "Ancho", at_hand(Hand::LineSize(false)))]), Small(ic::FIT_COLUMNS, "Ajustar las columnas al texto", obj(OpO::FitColumns)), Small(ic::SPREAD_ROWS, "Distribuir filas", obj(OpO::Even(true))), Small(ic::SPREAD, "Distribuir columnas", obj(OpO::Even(false))), Small(ic::PLACE, "Posición y tamaño", obj(OpO::Format(0)))]),
    set("Alineación", ic::MIDDLE, 4, &[Two(
        &[button(ic::LEFT, Action::HAlign(0)), button(ic::CENTER, Action::HAlign(1)), button(ic::RIGHT, Action::HAlign(2))],
        &[Mini::Named(ic::TOP, "Alinear arriba", at_hand(Hand::Anchor(0))), Mini::Named(ic::MIDDLE, "Alinear en el centro", at_hand(Hand::Anchor(1))), Mini::Named(ic::BOTTOM, "Alinear abajo", at_hand(Hand::Anchor(2)))],
    )]),
    EVERYTHING,
];
const PLACED_SLIDES: Set = cornered(
    "Organizar",
    ic::ARRANGE,
    5,
    obj(OpO::Format(0)),
    &[
        BigList(ic::ARRANGE, "Organizar", &[Inside("Formato/Organizar"), Entry::Rest("Formato")]),
        Small(ic::ALIGN, "Alinear", od(OpD::AlignMenu)),
        SmallList(ic::GROUP, "Grupo", &[Inside("Formato/Grupo")]),
        SmallList(ic::TURN, "cinta::Girar", &[Inside("Formato/Girar y voltear")]),
        Small(ic::PLACE, "Posición y tamaño", obj(OpO::Format(0))),
        Small(ic::LOCK, "Proteger", obj(OpO::Protect)),
    ],
);
const PICTURE_SLIDES: &[Set] = &[
    set("Estilos de imagen", ic::PICTURE, 7, &[Quick(true), Small(ic::DASHES, "Borde de la imagen", dr(DrawCmd::LineDialog)), Small(ic::EFFECTS, "Sombra y efectos", obj(OpO::Format(3)))]),
    set("Ajustar", ic::EFFECTS, 6, &[CUTS_OUT, Big(ic::PICTURE_SETUP, "Formato de imagen", PICTURE_FORM), FILTERS, RECOLORS, Small(ic::REPLACE_PICTURE, "Cambiar imagen…", deck(DeckCmd::ChangePicture)), MAP]),
    set("Tamaño", ic::CROP, 5, &[Big(ic::CROP, "", obj(OpO::Crop)), Small(ic::CHANGE_SHAPE, "Recortar a una forma…", thing(ObjectCmd::ChangeShape)), Small(ic::MEDIA, "Reproducción", show(OpX::MediaOptions)), Small(ic::HAND, "Acción al hacer clic", obj(OpO::ClickAction))]),
    PLACED_SLIDES,
    EVERYTHING,
];
const SHAPE_SLIDES: &[Set] = &[
    set("Insertar formas", ic::SHAPES, 4, &[Big(ic::SHAPES, "Más formas…", deck(DeckCmd::Shapes)), Small(ic::POINTS, "Curvas y puntos", curve(CurveCmd::Menu)), Small(ic::CHANGE_SHAPE, "Cambiar la forma…", thing(ObjectCmd::ChangeShape)), SmallList(ic::COMBINE, "Combinar formas", &[Inside("Formato/Combinar formas")])]),
    cornered(
        "Estilos de forma",
        ic::AREA,
        6,
        dr(DrawCmd::AreaDialog),
        &[Quick(false), Big(ic::AREA, "Relleno", Action::MenuColor(true)), Big(ic::PENCIL, "Contorno", im(Im::OutlineMenu)), SmallList(ic::DROPPER, "Cuentagotas", &[Inside("Formato/Cuentagotas")]), Small(ic::EFFECTS, "Sombra y efectos", obj(OpO::Format(3))), Small(ic::BACKGROUND, "Área…", dr(DrawCmd::AreaDialog)), Small(ic::DASHES, "Línea…", dr(DrawCmd::LineDialog)), Small(ic::STYLES, "Estilo de objeto…", thing(ObjectCmd::Style)), Small(ic::BRUSH, "Guardar como estilo…", thing(ObjectCmd::NewStyle)), Small(ic::HAND, "Acción al hacer clic", obj(OpO::ClickAction)), Small(ic::AREA, "Forma predeterminada", usual::ORDER)],
    ),
    PLACED_SLIDES,
    EVERYTHING,
];
const CHART_SLIDES: &[Set] = &[CHART_LAYOUT, CHART_PART, CHART_LOOKS, CHART_PALETTES, CHART_STYLE, CHART_DATA_LINKED, PLACED_SLIDES, EVERYTHING];
const DIAGRAM_SLIDES: &[Set] = &[EDIT_DIAGRAM, PLACED_SLIDES, EVERYTHING];

// ---------- Draw ----------

const INSERT_IN_DRAW: &[Set] = &[
    set(
        "Páginas",
        ic::BLANK,
        6,
        &[
            Big(ic::NEW_SLIDE, "", od(OpD::NewPage)),
            Small(ic::COPY, "", im(Im::Duplicate)),
            Small(ic::IMPORT, "De un archivo…", deck(DeckCmd::Pages)),
            SmallList(ic::MOVE_SLIDE, "Página", &[on(deck(DeckCmd::MoveTo(true))), on(deck(DeckCmd::MoveTo(false))), Bar, on(deck(DeckCmd::Extract)), on(deck(DeckCmd::Split)), Bar, on(im(Im::DeleteSlide))]),
        ],
    ),
    set("Tablas", ic::TABLE, 7, &[Big(ic::TABLE, "", Action::TableMenu)]),
    set("Ilustraciones", ic::PICTURE, 8, &[Big(ic::PICTURE, "", Action::Image), Big(ic::ALBUM, "", deck(DeckCmd::Gallery)), Big(ic::SHAPES, "Formas", od(OpD::ShapesMenu)), Small(ic::CHART, "", opens(Open::NewChart)), SMALL_DIAGRAM, SMALL_QR]),
    LINKS_SLIDES,
    COMMENTS_SLIDES,
    set("Texto", ic::TEXT_BOX, 6, &[Big(ic::TEXT_BOX, "", od(OpD::Herr(TOOL_TEXT))), TEXT_SLIDES_REST[0], TEXT_SLIDES_REST[1], TEXT_SLIDES_REST[2], TEXT_SLIDES_REST[3]]),
    SYMBOLS,
    set("Multimedia", ic::MEDIA, 2, &[Big(ic::MEDIA, "", show(OpX::InsertMedia))]),
];
const DESIGN_DRAW: &[Set] = &[
    set("Página", ic::PAGE_SETUP, 6, &[Big(ic::PAGE_SETUP, "", dr(DrawCmd::PageDialog)), Big(ic::LAYOUT, "Diseño de esta página", im(Im::LayoutMenu)), Big(ic::BACKGROUND, "", master(OpP::BackgroundMenu)), Big(ic::COLORS, "", master(OpP::Colors)), SmallList(ic::TURN, "cinta::Girar", &[on(deck(DeckCmd::TurnPage(true))), on(deck(DeckCmd::TurnPage(false)))]), Small(ic::IMPORT, "Extraer páginas", deck(DeckCmd::Extract)), Small(ic::SPLIT, "Dividir en PDF", deck(DeckCmd::Split))]),
    set("Capas", ic::LAYERS, 5, &[Big(ic::LAYERS, "", dr(DrawCmd::LayersDialog)), Big(ic::MASTER, "", im(Im::Mode(2)))]),
    set("Herramientas", ic::MEASURE, 3, &[Both(ic::MEASURE, "", dr(DrawCmd::MeasureTool), &[on(dr(DrawCmd::MeasureTool)), Named("Opciones de la línea de cota…", dr(DrawCmd::MeasureDialog))]), Big(ic::PICTURE, "Rellenar con una imagen", dr(DrawCmd::PictureFill))]),
];
const REVIEW_DRAW: &[Set] = &[SPELL_SLIDES, ACCESSIBLE, LANGUAGE, COMMENTS_SLIDES, set("Dibujar a mano", ic::MARKER, 4, &[Big(ic::MARKER, "Marcador", at_hand(Hand::Pen(1))), Big(ic::CRAYON, "Lápiz", at_hand(Hand::Pen(0))), Small(ic::BUCKET, "Color del lápiz", at_hand(Hand::PenColors))]), set("Proteger", ic::LOCK, 1, &[Big(ic::LOCK, "Guardar con contraseña", Action::Password(password::Op::SaveAs)), BigList(ic::REDACT, "Censurar", &[Inside("Herramientas/Censurar")])])];
const LOOK_DRAW: &[Set] = &[
    set("Vistas", ic::NORMAL, 6, &[Big(ic::NORMAL, "", im(Im::Mode(0))), Big(ic::MASTER, "", im(Im::Mode(2)))]),
    set("cinta::Mostrar", ic::RULER, 5, &[Small(ic::RULER, "", dr(DrawCmd::Rulers)), Small(ic::GRID, "", obj(OpO::Snap(SnapCmd::Menu))), SmallList(ic::RECOLOR, "Color o escala de grises", &[Inside("Ver/Color o escala de grises")]), Small(ic::PROPERTIES, "", thing(ObjectCmd::Properties)), Small(ic::OBJECTS, "", thing(ObjectCmd::Pane))]),
    ZOOM_SLIDES,
    WINDOWS_SET,
    SCREEN,
];
