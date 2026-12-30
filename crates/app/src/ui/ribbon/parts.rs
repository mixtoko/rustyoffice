//! What the menus have together and the ribbon has apart, each in its button: the margins, the
//! orientation and the size of the paper, the indents and spaces of the paragraph with their
//! values in view, the steps of a mail merge, the functions by their kind and the designs.
use super::*;
use crate::ui::dialog::{Act, Open};
use crate::ui::mail_merge::{Oc, What};
use crate::ui::impress::at_hand::{self, AtHand};
use crate::ui::measures;
use crate::ui::writer_layout::Am;
use document::edit::ParaChange;
use ooxml::paper::Page;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Part {
    // Of the page.
    Margins,
    Turned,
    Paper,
    Columns,
    /// How much a sheet shrinks to fit in the pages.
    Fit,
    /// A measure of the paragraph: the list of usual ones, and one of them.
    Measure(Side),
    Set(Side, i16),
    /// The assistant with the functions of a kind.
    Functions(u8),
    // Of a mail merge.
    Recipients,
    Fields,
    Record(i8),
    Preview,
    Finish,
    Generate(What),
    /// The address and the greeting of a letter, and all of them to the printer.
    Address,
    Greeting,
    PrintMerge,
    /// One of the designs of a presentation, by its place.
    Design(u8),
    /// To the header of the page or, with `true`, to its footer: they are written in their place.
    Edge(bool),
    /// The number of the page, there.
    PageNumber(bool),
    /// «Página 1 de 3», at the foot of the page unless a header is being written.
    PageOf,
    /// The number of the page at the foot or, if the header or the footer is being written, at the cursor.
    PageNumberHere,
    /// The rows of the cursor are seen again at the top of each page of the table.
    HeaderRows,
    /// The page of the lines in the dialog of the paragraph.
    MoreBorders,
    /// The lines around the paragraph: the list, and one of `LINES`.
    Borders,
    Border(u8),
    /// The pages as they are printed, out of the other views of a text.
    PrintView,
    /// One of the styles in view for the table of the cursor, and one of its parts.
    TableStyle(u8),
    TablePart(u8),
    /// The rules of a conditional format that are asked for most, and one of `RULES`.
    Rules,
    Rule(u8),
    /// Takes them away from what is selected or, with `true`, from the whole sheet.
    NoRules(bool),
    /// A total with one of `TOTALS`.
    Total(u8),
    /// The usual sizes of a slide, and one of them.
    SlideSizes,
    SlideSize(u8),
    /// What a transition, an effect and the slide show have, with its value in view.
    Slides(AtHand),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Side {
    Left,
    Right,
    Before,
    After,
}
/// The lines of a paragraph that are chosen at once: above, at the right, below and at the left.
const LINES: [(&str, [bool; 4]); 6] = [
    ("Borde inferior", [false, false, true, false]),
    ("Borde superior", [true, false, false, false]),
    ("Borde izquierdo", [false, false, false, true]),
    ("Borde derecho", [false, true, false, false]),
    ("Sin bordes", [false; 4]),
    ("Borde exterior", [true; 4]),
];
/// The other two that the cells of a table have, after those of [`LINES`].
const CELL_LINES: [&str; 2] = ["Todos los bordes", "Bordes interiores"];
/// What is chosen of a table, with the lines of its outside and whether it has any inside.
struct CellLines {
    now: [Option<document::Side>; 4],
    inside: bool,
}
/// The rules in the list of the ribbon: what they are called, and the kind and the operator that
/// the dialog begins with.
const RULES: [(&str, u8, u8); 14] = [
    ("Mayor que…", 0, 4),
    ("Menor que…", 0, 5),
    ("Entre…", 0, 0),
    ("Igual a…", 0, 2),
    ("Texto que contiene…", 1, 0),
    ("Una fecha…", 2, 0),
    ("Valores duplicados…", 3, 0),
    ("Los superiores…", 4, 0),
    ("Los inferiores…", 4, 1),
    ("Por encima de la media…", 5, 0),
    ("Por debajo de la media…", 5, 1),
    ("Barras de datos…", 9, 0),
    ("Escalas de color…", 8, 1),
    ("Conjuntos de iconos…", 10, 0),
];
/// The functions that a total is made with, by their English names.
pub(in crate::ui) const TOTALS: [&str; 5] = ["SUM", "AVERAGE", "COUNT", "MAX", "MIN"];
pub(in crate::ui) const fn part(p: Part) -> Action {
    Action::Ribbon(Op::Part(p))
}
/// With another name in the list of formats: the button «Formato de tabla» makes a table.
const AUTOFORMAT: Action = Action::Data(crate::ui::data::DataAction::Tool(crate::ui::data_tools::Tool::Autoformat));
/// The options of a dimension line go in the list of its tool.
const MEASURE: Action = Action::Impress(crate::ui::impress::Op::Drawing(crate::ui::impress::OpD::Tool(crate::ui::impress::DrawCmd::MeasureDialog)));
/// The menus that are here in parts. Each of their orders is in some button; a test says so.
pub(super) const IN_PARTS: [Action; 7] = [AUTOFORMAT, MEASURE, Action::Dialog(Act::Open(Open::Conditional)), Action::Dialog(Act::Open(Open::NewConditional)), Action::PageMenu, Action::Writer(writer::Extra::ColumnsMenu), Action::WriterLayout(Am::ReferencesMenu)];

impl Side {
    /// The usual ones, in points.
    fn usual(self) -> Vec<f32> {
        match self {
            Side::Before | Side::After => vec![0., 3., 6., 8., 10., 12., 18., 24., 30.],
            _ if measures::unit() == crate::settings::Units::Inches => [0., 0.25, 0.5, 0.75, 1., 1.5, 2.].map(|v| v * 72.).into(),
            _ => [0., 0.5, 1., 1.25, 1.5, 2., 2.5, 3., 4., 5.].map(|v| v * 72. / 2.54).into(),
        }
    }
    pub(in crate::ui) fn shown(self, v: f32) -> String {
        match self {
            Side::Before | Side::After => crate::regional::decimal(format!("{} pt", (v * 10.).round() / 10.)),
            _ => format!("{} {}", measures::show(v), measures::unit().symbol()),
        }
    }
    pub(super) fn name(self) -> &'static str {
        crate::lang::tr(match self {
            Side::Left => "Sangría izquierda",
            Side::Right => "Sangría derecha",
            Side::Before => "Espacio antes",
            Side::After => "Espacio después",
        })
    }
}

impl App {
    pub(super) fn part_op(&mut self, p: Part) -> Option<WindowCommand> {
        let (x, y) = self.menu_pos;
        let entry = |on: bool, s: String, p: Part| op(format!("{}{s}", if on { "✓ " } else { bar::NO_MARK }), "", part(p));
        match p {
            Part::Margins | Part::Turned | Part::Paper | Part::Columns | Part::Fit => {
                let mine = |a: &Action| match a {
                    Action::Page(Page::Margins(_)) => p == Part::Margins,
                    Action::Page(Page::Rotated(_)) => p == Part::Turned,
                    Action::Page(Page::Paper(_)) => p == Part::Paper,
                    Action::WriterLayout(Am::Columns(_) | Am::ColumnsDialog | Am::ColumnLine) => p == Part::Columns,
                    Action::Page(Page::Fit(_) | Page::Gridlines(_)) => p == Part::Fit,
                    _ => false,
                };
                let mut v: Vec<Choice> = self.page_options().into_iter().filter(|c| c.order.as_ref().is_some_and(mine)).collect();
                if v.is_empty() {
                    return None;
                }
                if p == Part::Margins || p == Part::Paper {
                    let own = if matches!(self.view(), Some(View::Sheet(_))) { Action::Dialog(Act::Open(Open::SheetPaper)) } else { Action::WriterLayout(Am::PageFormat) };
                    v.extend([rule(), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", own)]);
                }
                self.open_menu(x, y, v);
            }
            Part::Measure(s) => {
                let now = self.measure_now(s);
                let is = |v: f32| now.is_some_and(|n| (n - v).abs() < 0.2);
                let mut v: Vec<Choice> = s.usual().into_iter().map(|v| entry(is(v), s.shown(v), Part::Set(s, (v * 20.).round() as i16))).collect();
                v.extend([rule(), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", Action::Writer(writer::Extra::Paragraph))]);
                self.open_menu(x, y, v);
            }
            Part::Set(s, v) => {
                let v = Some(v as f32 / 20.);
                let mut c = ParaChange::default();
                match s {
                    // Counted from the first line, if it hangs.
                    Side::Left => c.left = v.map(|v| v + self.hangs_now()),
                    Side::Right => c.right = v,
                    Side::Before => c.before = v,
                    Side::After => c.after = v,
                }
                self.edit_word(|e, s| e.paragraph_format(s, &c, None));
            }
            Part::Functions(k) => self.open_functions_of(k as usize),
            Part::Recipients => {
                let r = self.merge_cmd(Oc::Open);
                return if r.is_some() || self.merge.is_none() { r } else { self.merge_cmd(Oc::Choose) };
            }
            // Without data yet, the panel says what has to be done first.
            Part::Fields => {
                if self.merge_origin().is_none() {
                    return self.merge_cmd(Oc::Open);
                }
                let v = self.merge_names().into_iter().take(200).enumerate().map(|(i, s)| op(s, "", Action::MailMerge(Oc::Insert(i as u16)))).collect();
                self.open_menu(x, y, v);
            }
            Part::Preview | Part::Record(_) | Part::Generate(_) | Part::Address | Part::Greeting | Part::PrintMerge => {
                return self.merge_with_data(match p {
                    Part::Record(d) => Oc::Record(d),
                    Part::Generate(q) => Oc::Generate(q),
                    Part::Address => Oc::Address,
                    Part::Greeting => Oc::Greeting,
                    Part::PrintMerge => Oc::Print,
                    _ => Oc::Preview,
                });
            }
            Part::Finish => {
                let v = [("Documento", What::Document), ("PDF…", What::Pdf), ("PDF por registro…", What::Folder), ("Borradores de correo…", What::Mail)];
                self.open_menu(x, y, v.into_iter().map(|(s, q)| op(s, "", part(Part::Generate(q)))).chain([op("Imprimir…", "", part(Part::PrintMerge))]).collect());
            }
            Part::Design(i) => self.use_design(i as usize),
            Part::SlideSizes => {
                let (now, names) = self.slide_sizes();
                let mut v: Vec<Choice> = names.into_iter().enumerate().map(|(i, s)| entry(now == i, crate::lang::tr(s).to_string(), Part::SlideSize(i as u8))).collect();
                v.extend([rule(), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", menus::table::ribbon::SLIDE_PROPERTIES)]);
                self.open_menu(x, y, v);
            }
            Part::Edge(footer) => _ = self.to_edge(footer),
            Part::PageNumberHere => {
                let there = matches!(self.view(), Some(View::Word(v)) if v.editing_story());
                return self.make(if there { Action::Writer(writer::Extra::TextField(0)) } else { part(Part::PageNumber(true)) });
            }
            Part::PageNumber(_) | Part::PageOf => {
                let there = p == Part::PageOf && matches!(self.view(), Some(View::Word(v)) if v.editing_story());
                if there || self.to_edge(p != Part::PageNumber(false)) {
                    // Alone in the middle; with something else, where the cursor is.
                    let empty = matches!(self.view(), Some(View::Word(v)) if v.current_selection().zip(v.editor()).is_some_and(|(s, e)| e.paragraph(s.1.p).is_some_and(|p| p.text().is_empty())));
                    if empty {
                        self.make(Action::HAlign(1));
                    }
                    self.drop_page_number();
                    self.make(if p == Part::PageOf { Action::WriterLayout(Am::PageXOfY) } else { Action::Writer(writer::Extra::TextField(0)) });
                }
            }
            Part::Borders => {
                let cells = self.cell_lines();
                let now = cells.as_ref().map(|c| c.now.map(|s| s.is_some())).or_else(|| self.lines_now());
                let mut v = vec![];
                for (i, (s, l)) in LINES.iter().enumerate() {
                    if i == 4 {
                        v.push(rule());
                    }
                    let inside = cells.as_ref().is_some_and(|c| c.inside);
                    let on = now.is_some_and(|n| if l.contains(&true) && *l != [true; 4] { (0..4).all(|j| !l[j] || n[j]) } else { n == *l && !inside });
                    v.push(entry(on, crate::lang::tr(s).to_string(), Part::Border(i as u8)));
                }
                if let Some(c) = &cells {
                    for (i, s) in CELL_LINES.iter().enumerate() {
                        let on = c.inside && (i == 1 || now == Some([true; 4]));
                        v.push(entry(on, crate::lang::tr(s).to_string(), Part::Border((LINES.len() + i) as u8)));
                    }
                }
                let row = |a| menus::row_of(Kind::Writer, a).and_then(|f| f.row.name()).map_or("", menus::named);
                let line = Action::WriterLayout(Am::Tool(crate::ui::writer_layout::tools::Tool::Line));
                v.extend([rule(), op(format!("{}{}", bar::NO_MARK, row(line)), "", line), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Más bordes…")), "", part(Part::MoreBorders))]);
                self.open_menu(x, y, v);
            }
            Part::MoreBorders if self.cell_lines().is_some() => return self.make(Action::WriterLayout(Am::TableBorders)),
            Part::MoreBorders => self.open_para_form(3),
            Part::HeaderRows => {
                let on = self.part_on(p) == Some(true);
                let far = matches!(self.view(), Some(View::Word(v)) if v.current_selection().and_then(|s| v.with_editor(|e| e.may_repeat(s))) == Some(false));
                if !on && far {
                    self.notify("Los títulos se repiten desde la primera fila: pon ahí el cursor o elige las filas desde ella");
                    return None;
                }
                return self.make(Action::WriterLayout(Am::Cells(3, !on as u8)));
            }
            Part::Border(i) => {
                if let Some(c) = self.cell_lines() {
                    self.put_cell_lines(&c, i as usize);
                    return None;
                }
                let (Some((_, l)), now) = (LINES.get(i as usize), self.lines_now().unwrap_or_default()) else { return None };
                // One side is put or taken away; the others stay.
                let one = l.contains(&true) && *l != [true; 4];
                let want: [bool; 4] = std::array::from_fn(|j| if one { now[j] != l[j] } else { l[j] });
                self.edit_word(|e, s| {
                    let was = e.paragraph(s.1.p).map(|p| p.prop.borders).unwrap_or_default();
                    let new = was.into_iter().flatten().next().unwrap_or(document::Side { thickness: 0.5, color: 0, style: document::BorderStyle::Simple, space: 1. });
                    let borders = std::array::from_fn(|j| want[j].then(|| was[j].unwrap_or(document::Side { space: if j % 2 == 0 { 1. } else { 4. }, ..new })));
                    e.paragraph_format(s, &ParaChange { borders: Some(borders), borders_were: one.then_some(was), ..ParaChange::default() }, None)
                });
            }
            Part::PrintView => {
                if matches!(self.view(), Some(View::Word(v)) if v.is_web()) {
                    return self.make(Action::WriterLayout(Am::WebView));
                }
            }
            Part::TableStyle(_) | Part::TablePart(_) => self.put_table_look(p),
            Part::Rules => {
                let mut v = vec![];
                for (i, (s, ..)) in RULES.iter().enumerate() {
                    // Those of the cells, the ends and the drawings.
                    if matches!(i, 7 | 11) {
                        v.push(rule());
                    }
                    v.push(op(*s, "", part(Part::Rule(i as u8))));
                }
                let open = |o| Action::Dialog(Act::Open(o));
                v.extend([
                    rule(),
                    op("Nueva regla…", "", open(Open::NewConditional)),
                    op("Borrar las reglas de la selección", "", part(Part::NoRules(false))),
                    op("Borrar las reglas de la hoja", "", part(Part::NoRules(true))),
                    op("Administrar reglas…", "", open(Open::Conditional)),
                ]);
                self.open_menu(x, y, v);
            }
            Part::Rule(i) => {
                let (_, kind, how) = RULES.get(i as usize)?;
                self.open_rule(*kind, *how);
            }
            Part::NoRules(all) => self.remove_rules(all),
            Part::Total(k) => self.sheet_total(TOTALS.get(k as usize)?),
            Part::SlideSize(i) => self.put_slide_size(i as usize),
            Part::Slides(a) => self.at_hand_op(a),
        }
        None
    }
    /// Goes to the header or the footer, from the text or from the other.
    fn to_edge(&mut self, footer: bool) -> bool {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return false;
        }
        if matches!(self.view(), Some(View::Word(v)) if v.editing_story()) {
            self.make(Action::Writer(writer::Extra::ExitHeaderFooter));
        }
        self.enter_edge(footer, true);
        matches!(self.view(), Some(View::Word(v)) if v.editing_story())
    }
    /// Which sides of the paragraph have a line.
    fn lines_now(&self) -> Option<[bool; 4]> {
        let Some(View::Word(v)) = self.view() else { return None };
        let at = v.current_selection()?.1.p;
        v.with_editor(|e| e.paragraph(at).map(|p| p.prop.borders.map(|b| b.is_some()))).flatten()
    }
    /// With only the number of the page in the paragraph of the cursor, the new one goes in its place.
    fn drop_page_number(&mut self) {
        let Some(View::Word(v)) = self.view() else { return };
        let Some(p) = v.current_selection().map(|s| s.1.p) else { return };
        let only = v.editor().and_then(|e| e.paragraph(p)).is_some_and(|q| {
            use document::RunContent::{PageCount, PageNum, Text};
            let (mut any, mut rest) = (false, String::new());
            for c in &q.chunks {
                match &c.content {
                    PageNum | PageCount => any = true,
                    Text(t) => rest += t,
                    _ => return false,
                }
            }
            any && (rest.trim().is_empty() || rest == format!("{}{}", crate::lang::tr("Página "), crate::lang::tr(" de ")))
        });
        if only {
            self.edit_word(|e, _| {
                let at = |i| document::edit::TextPos { p, i };
                e.write((at(0), at(e.len(p))), "", &[])
            });
        }
    }
    /// The lines of the chosen cells, or of the cell of the cursor: with nothing selected, or all of
    /// a cell or more, it is them that get the borders, and not their paragraphs.
    fn cell_lines(&self) -> Option<CellLines> {
        let Some(View::Word(v)) = self.view() else { return None };
        let s = v.current_selection()?;
        v.with_editor(|e| {
            let one = |p: u32| Some(e.cell_text(p)?.borders);
            let Some(k) = e.cell_block(s.0.p, s.1.p) else {
                let whole = || {
                    let (a, b) = e.normalized(s);
                    let out = |p, d| e.neighbor(p, d).is_none_or(|q| !e.same_cell(p, q));
                    e.same_cell(a.p, b.p) && a.i == 0 && b.i == e.len(b.p) && out(a.p, -1) && out(b.p, 1)
                };
                return (s.0 == s.1 || whole()).then_some(CellLines { now: one(s.1.p)?, inside: false });
            };
            let (first, last) = (k.rows.first()?, k.rows.last()?);
            let at = |row: &Vec<Vec<u32>>, end: bool| one(*if end { row.last() } else { row.first() }?.first()?);
            let (a, b) = (at(first, false)?, at(last, true)?);
            // The corners are enough: a mixed block shows as they are.
            let inside = if first.len() > 1 { a[1] } else { None }.or(if k.rows.len() > 1 { a[2] } else { None }).is_some();
            Some(CellLines { now: [a[0], b[1], b[2], a[3]], inside })
        })
        .flatten()
    }
    fn put_cell_lines(&mut self, c: &CellLines, i: usize) {
        use document::edit::{CellLine, LineKind, Sides};
        let all = Sides { top: true, right: true, bottom: true, left: true, rows: true, columns: true };
        let one = LINES.get(i).filter(|l| l.1.contains(&true) && l.1 != [true; 4]);
        let (sides, on) = match (one, i) {
            (Some((_, l)), _) => (Sides { top: l[0], right: l[1], bottom: l[2], left: l[3], ..Sides::default() }, !(0..4).all(|j| !l[j] || c.now[j].is_some())),
            (_, 4) => (all, false),
            (_, 5) => (Sides { rows: false, columns: false, ..all }, true),
            (_, 6) => (all, true),
            _ => (Sides { rows: true, columns: true, ..Sides::default() }, !c.inside),
        };
        // Like the ones that are there.
        let (width, color) = c.now.iter().flatten().next().map_or((0.5, 0), |s| (s.thickness, s.color));
        self.edit_word(|e, s| e.cell_borders(s, sides, on.then_some(CellLine { kind: LineKind::Single, width, color })));
    }
    /// Whether what a button does is on, for those that stay on.
    pub(super) fn part_on(&self, p: Part) -> Option<bool> {
        if let Part::TablePart(k) = p {
            return Some(self.table_part_on(k));
        }
        let Some(View::Word(v)) = self.view() else { return None };
        match p {
            Part::Preview => Some(v.preview_row().is_some()),
            Part::PrintView => Some(!v.is_web()),
            Part::HeaderRows => Some(v.with_editor(|e| v.cursor_pos().and_then(|s| e.table_row(s.p))).flatten().is_some_and(|r| r.0)),
            Part::Borders => Some(self.lines_now().is_some_and(|l| l.contains(&true))),
            _ => None,
        }
    }
    fn measure_now(&self, s: Side) -> Option<f32> {
        let Some(View::Word(v)) = self.view() else { return None };
        let at = v.current_selection()?.1.p;
        v.with_editor(|e| e.paragraph(at).map(|p| [p.prop.left + p.prop.first_line.min(0.), p.prop.right, p.prop.before, p.prop.after][s as usize])).flatten()
    }
    /// How far the lines after the first of the paragraph hang.
    fn hangs_now(&self) -> f32 {
        let Some(View::Word(v)) = self.view() else { return 0. };
        let at = v.current_selection().map_or(0, |s| s.1.p);
        v.with_editor(|e| e.paragraph(at).map(|p| -p.prop.first_line.min(0.))).flatten().unwrap_or(0.)
    }
    /// What the box of a measure says.
    pub(in crate::ui) fn measure_text(&self, s: Side) -> String {
        self.measure_now(s).map_or(String::new(), |v| s.shown(v))
    }
}
/// It opens a list under it.
pub(super) fn drops(p: Part) -> bool {
    matches!(p, Part::Margins | Part::Turned | Part::Paper | Part::Columns | Part::Fit | Part::Measure(_) | Part::Fields | Part::Finish | Part::SlideSizes | Part::Borders | Part::Rules) || matches!(p, Part::Slides(a) if at_hand::drops(a))
}
/// It says whether it is on with a box, as in a dialog.
pub(super) fn ticks(p: Part) -> bool {
    matches!(p, Part::TablePart(_)) || matches!(p, Part::Slides(a) if at_hand::ticks(a))
}
