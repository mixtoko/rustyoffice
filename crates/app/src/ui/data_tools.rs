//! Calc tools of the «Datos» menu that are not panels: page break view, formula tracer and the
//! menus that lead to the dialogs of `dialog::analysis`, `dialog::drawings` and the like.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tool {
    /// A menu that opens in the place of this one.
    Menu(Group),
    BreakView,
    PageView,
    RemoveBreaks,
    /// Of the column of a filter: background or letters, and the colour.
    FilterColor(u32, bool, Option<u32>),
    AdvancedFilter,
    AllRows,
    /// The filters of the sheet again, by what there is now in it and by today.
    Reapply,
    /// Arrows: to what the formula reads, or to who reads the cell.
    Trace(bool),
    TraceError,
    ClearTraces,
    Errors,
    /// Of the list of shapes.
    Shape(u8),
    EditShape,
    /// New ones, or change those of the cell.
    Sparklines(bool),
    RemoveSparklines,
    Consolidate,
    Scenarios,
    CustomViews,
    DataTable,
    Solver,
    Analysis,
    Forecast,
    Autoformat,
    /// New table, Table Design, convert to range (`calc_tables`).
    Table(u8),
    /// A pivot chart of that kind, or that kind for the chosen one.
    PivotChart(u8, bool),
    /// Field button of a pivot chart: the object and the button.
    PivotField(u16, u8),
    /// New slicers.
    Slicers,
    /// New timelines.
    Timelines,
    /// A step of a timeline: the object and its place.
    Period(u16, u16),
    /// The list of kinds of step of a timeline, and one of them.
    TimeLevels(u16),
    TimeLevel(u16, u8),
    /// A button of a slicer: the object and its place.
    Slicer(u16, u16),
    ClearSlicer(u16),
    /// A control over the cells, and one of its list.
    Control(u16),
    Choose(u16, u32),
    /// A new one, of the list of kinds.
    NewControl(u8),
    EditControl(u16),
    RemoveControl(u16),
    /// Gives them the keyboard.
    UseControls,
    /// Its buttons, a view up or down.
    ScrollSlicer(u16, bool),
    /// The settings of the slicer that is chosen.
    SlicerSettings,
    /// What is done with the objects that are chosen.
    Objects(super::objects::Ask),
}
/// The menus.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Group {
    Breaks,
    Filter,
    Trace,
    Shapes,
    Sparklines,
    Compute,
    Controls,
    /// Order, groups and the rest of the objects that are chosen; and two menus of that one.
    Arrange,
    Align,
    Hold,
}

fn cmd(t: Tool) -> Action {
    Action::Data(data::DataAction::Tool(t))
}

/// The named orders of a script (`o:`), to say which one looks like one that is not there.
const ORDERS: &[&str] = &[
    "accion", "advanced-filter", "analysis", "area", "arrange-menu", "borrar-grabacion", "breaks", "calculation", "campo", "cards", "cells", "clasificador", "combinar-celdas",
    "combinar-formas", "combine=", "comentario", "comentarios", "compare=", "compute-menu", "conectar-lineas", "configurar-presentacion", "consolidate",
    "controls-menu", "curva", "custom-views", "data-table", "delante-de", "dependents", "desproteger-hoja", "detras-de", "dibujar-trayectoria", "dictionaries", "disenos",
    "dividir-celda", "dividir-lineas", "duplicar", "en-curva", "ensayar", "entrar-grupo", "envelope", "errors", "esquema", "expandir", "filtro-estandar",
    "fondo", "fondo-todas", "forecast", "form", "formas", "formato-objeto", "formato-tabla", "formulas", "function-wizard", "grabar", "guardar-plantilla", "guia", "importar",
    "impresion-hoja", "insert-cells", "insert=", "insertar-medio", "ir-a", "labels", "linea", "menu-curvas", "menu-diseno", "menu-fondo", "menu-guias",
    "menu-patrones", "menu-presentacion", "menu-tema", "more-cells", "nombres", "normal", "opciones-medio", "opciones-transicion", "otro-efecto", "pagina-notas",
    "panel-animacion", "parrafo", "paso-rejilla", "patron", "patron-documentos", "patron-notas", "patron-nuevo", "personalizadas", "pie", "pivot-chart", "place", "plantillas",
    "png-todas", "precedents", "preferences", "preferencias", "presentar-personalizada", "propiedades", "proteger", "proteger-hoja", "proteger-libro", "puntos",
    "recortar", "rejilla", "rellenar-imagen", "resumen", "row-height", "salir-grupo", "save-template", "scenarios", "series", "shape", "slicer-settings",
    "slicers", "solver", "sort", "sparklines", "split", "styles=", "table", "table-design", "table-look", "tema", "templates", "timelines", "tipo-punto",
    "use-controls", "vinetas",
];
impl App {
    /// Entries of the «Datos» menu.
    pub(super) fn tool_entries(&mut self) -> Vec<bar::Choice> {
        let menu = |s: &str, g: Group| op(format!("{} ▸", crate::lang::tr(s)), "", cmd(Tool::Menu(g)));
        vec![
            rule(),
            menu("Más filtros", Group::Filter),
            menu("Rastrear fórmulas", Group::Trace),
            menu("Calcular y analizar", Group::Compute),
            menu("Insertar forma", Group::Shapes),
            menu("Insertar control", Group::Controls),
            menu("Organizar los objetos", Group::Arrange),
            menu("Minigráficos", Group::Sparklines),
            menu("Saltos de página", Group::Breaks),
            op("Formato de tabla…", "", cmd(Tool::Autoformat)),
        ]
        .into_iter()
        .chain(self.table_entries())
        .collect()
    }
    fn tool_menu(&mut self, g: Group) {
        let v = match g {
            Group::Breaks => {
                let on = self.sheet_view().is_some_and(|v| v.overlay.breaks);
                let mut v = vec![op(if on { "Ocultar los saltos de página" } else { "Ver los saltos de página" }, "", cmd(Tool::BreakView))];
                v.extend(self.break_options());
                if self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.print.breaks != (vec![], vec![])) {
                    v.push(op("Quitar todos los saltos de página", "", cmd(Tool::RemoveBreaks)));
                }
                v
            }
            Group::Filter => vec![op("Filtro avanzado…", "", cmd(Tool::AdvancedFilter)), op("Volver a aplicar el filtro", "", cmd(Tool::Reapply)), op("Mostrar todas las filas", "", cmd(Tool::AllRows))],
            Group::Trace => vec![
                op("Rastrear precedentes", "Mayús+F9", cmd(Tool::Trace(true))),
                op("Rastrear dependientes", "Mayús+F5", cmd(Tool::Trace(false))),
                op("Rastrear el error", "", cmd(Tool::TraceError)),
                op("Quitar las flechas", "", cmd(Tool::ClearTraces)),
                rule(),
                op("Errores de la hoja…", "", cmd(Tool::Errors)),
                op("Evaluar la fórmula…", "", super::calc_more::order(super::calc_more::More::Steps)),
                op("Celdas vigiladas", "", super::calc_more::order(super::calc_more::More::Watch(super::calc_audit::Look::Panel))),
            ],
            Group::Shapes => {
                let mut v: Vec<bar::Choice> = dialog::drawings::SHAPES.iter().enumerate().map(|(k, s)| op(s.0, "", cmd(Tool::Shape(k as u8)))).collect();
                v.extend([rule(), op("Editar la forma…", "", cmd(Tool::EditShape))]);
                v
            }
            Group::Controls => self.control_entries(),
            Group::Arrange | Group::Align | Group::Hold => self.objects_menu(g),
            Group::Compute => vec![
                op("Consolidar…", "", cmd(Tool::Consolidate)),
                op("Escenarios…", "", cmd(Tool::Scenarios)),
                op("Tabla de datos (operaciones múltiples)…", "", cmd(Tool::DataTable)),
                op("Solver…", "", cmd(Tool::Solver)),
                rule(),
                op("Análisis estadístico…", "", cmd(Tool::Analysis)),
                op("Hoja de previsión…", "", cmd(Tool::Forecast)),
            ],
            Group::Sparklines => vec![
                op("Insertar minigráficos…", "", cmd(Tool::Sparklines(false))),
                op("Cambiar los minigráficos…", "", cmd(Tool::Sparklines(true))),
                op("Quitar los minigráficos", "", cmd(Tool::RemoveSparklines)),
            ],
        };
        let (x, y) = self.menu_pos;
        self.open_menu(x, y, v);
    }
    /// Named orders of these tools for `--script`.
    pub(super) fn data_order(&mut self, s: &str) {
        let t = match s {
            "breaks" => Tool::BreakView,
            "page-layout" => Tool::PageView,
            "precedents" => Tool::Trace(true),
            "dependents" => Tool::Trace(false),
            "advanced-filter" => Tool::AdvancedFilter,
            "errors" => Tool::Errors,
            "shape" => Tool::Shape(0),
            "sparklines" => Tool::Sparklines(false),
            "consolidate" => Tool::Consolidate,
            "scenarios" => Tool::Scenarios,
            "custom-views" => Tool::CustomViews,
            "data-table" => Tool::DataTable,
            "solver" => Tool::Solver,
            "analysis" => Tool::Analysis,
            "forecast" => Tool::Forecast,
            "table-look" => Tool::Autoformat,
            "table" => Tool::Table(0),
            "table-design" => Tool::Table(1),
            "pivot-chart" => Tool::Table(3),
            "slicers" => Tool::Slicers,
            "timelines" => Tool::Timelines,
            "slicer-settings" => Tool::SlicerSettings,
            "controls-menu" => super::controls::MENU_OF,
            "use-controls" => Tool::UseControls,
            "arrange-menu" => Tool::Menu(Group::Arrange),
            "place" => Tool::Objects(super::objects::Ask::Place),
            "compute-menu" => Tool::Menu(Group::Compute),
            _ => {
                self.no_such_order = Some(ORDERS.iter().map(|s| s.to_string()).collect());
                return;
            }
        };
        self.data_tool(t);
    }
    pub(super) fn data_tool(&mut self, t: Tool) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, r, _)) = self.active() else { return };
        // The view and the menus work on a sheet that cannot be changed.
        if !matches!(t, Tool::Menu(_) | Tool::Table(3 | 4) | Tool::BreakView | Tool::PageView | Tool::ClearTraces | Tool::ScrollSlicer(..)) && !self.can_edit() {
            return;
        }
        match t {
            Tool::FilterColor(c, background, color) => self.filter_color(c, background, color),
            Tool::AdvancedFilter => self.open_advanced_filter(),
            Tool::AllRows => {
                self.edit(|e, v| e.show_all_rows(&mut v.workbook, i));
            }
            Tool::Reapply => {
                let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
                if h.rows_filtered((0, 0)).is_none() {
                    return self.notify("No hay ningún filtro");
                }
                let cells = h.used.0 as u64;
                self.edit_apart(cells, move |e, l| e.reapply_filters(l, i), |_, _| ());
            }
            Tool::Trace(back) => self.trace(back),
            Tool::TraceError => self.trace_error(),
            Tool::ClearTraces => self.clear_traces(),
            Tool::Errors => self.open_errors(),
            Tool::Shape(k) => self.start_drawing(super::draw_over::What::Shape(k)),
            Tool::EditShape => self.edit_shape(),
            Tool::Sparklines(change) => self.open_sparklines(change),
            Tool::RemoveSparklines => {
                self.edit(|e, v| e.remove_sparklines(&mut v.workbook, i, r));
            }
            Tool::Consolidate => self.open_consolidate(),
            Tool::Scenarios => self.open_scenarios(),
            Tool::CustomViews => self.open_custom_views(),
            Tool::DataTable => self.open_data_table(),
            Tool::Solver => self.open_solver(),
            Tool::Analysis => self.open_analysis(),
            Tool::Forecast => self.open_forecast(),
            Tool::Autoformat => self.open_autoformat(),
            Tool::Table(k) => self.table_tool(k),
            Tool::PivotChart(k, change) => self.pivot_chart(k, change),
            Tool::PivotField(n, b) => self.pivot_field(n as usize, b as usize),
            Tool::Slicers => self.open_slicers(false),
            Tool::Timelines => self.open_slicers(true),
            Tool::Period(n, k) => self.choose_periods(n as usize, k as usize, k as usize, self.ctrl_pressed),
            Tool::TimeLevels(n) => self.time_levels(n),
            Tool::TimeLevel(n, k) => self.time_level(n as usize, k),
            Tool::Slicer(n, k) => self.slicer_click(n as usize, k as usize),
            Tool::ClearSlicer(n) => self.clear_slicer(n as usize),
            Tool::Control(_) | Tool::Choose(..) | Tool::NewControl(_) | Tool::EditControl(_) | Tool::RemoveControl(_) | Tool::UseControls => self.control_tool(t),
            Tool::SlicerSettings => self.open_slicer_settings(),
            Tool::Objects(a) => self.objects_ask(a),
            Tool::ScrollSlicer(n, down) => {
                if let Some(v) = self.sheet_view() {
                    v.scroll_slicer(n as usize, if down { 1 } else { -1 }, true);
                }
            }
            Tool::Menu(g) => self.tool_menu(g),
            Tool::BreakView => {
                if let Some(v) = self.sheet_view() {
                    v.show_breaks(!v.overlay.breaks);
                }
            }
            Tool::PageView => self.toggle_pages(),
            Tool::RemoveBreaks => {
                self.edit(|e, v| e.remove_breaks(&mut v.workbook, i));
            }
        }
    }
    /// A page break line is being dragged.
    pub(super) fn break_drag(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let rows = self.sheet_view().and_then(|v| {
            v.drag_break(x, y);
            v.overlay.dragged
        });
        (true, if rows.is_some_and(|d| d.0) { Cursor::RowResize } else { Cursor::ColResize })
    }
    pub(super) fn release_break(&mut self, x: f32, y: f32) {
        let moved = (x - self.pressed.0).abs() >= 4. || (y - self.pressed.1).abs() >= 4.;
        let Some((i, ..)) = self.active() else { return };
        let Some((rows, from, to)) = self.sheet_view().and_then(|v| {
            v.drag_break(x, y);
            v.overlay.dragged.take()
        }) else {
            return;
        };
        if moved {
            self.edit(|e, v| e.move_break(&mut v.workbook, i, rows, from, to));
        }
    }
}
