//! Dialogs of the tools that compute something: consolidate, scenarios, multiple operations,
//! solver, statistical analyses, and the look of a table.
use super::form::{nothing_in, range, range_text, Form, Item, Values};
use super::*;
use ::spreadsheet::analysis::{Analysis, Tails};
use ::spreadsheet::autoformat::Look;
use ::spreadsheet::forecast_sheet::Forecast;
use ::spreadsheet::consolidate::{Consolidation, FUNCTIONS};
use ::spreadsheet::solver::{Goal, Limit, Method, Model, Relation, Side};
use ::spreadsheet::{Range, TableStyleIntensity};

fn options(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| crate::lang::tr(s).to_string()).collect()
}
/// Several ranges, separated by `;` or by lines.
fn ranges(app: &mut App, t: &str) -> Result<Vec<(usize, Range)>, String> {
    t.split([';', '\n']).map(str::trim).filter(|s| !s.is_empty()).map(|s| range(app, s)).collect()
}
/// A cell: the first one of a range.
fn cell(app: &mut App, t: &str) -> Result<(usize, u32, u32), String> {
    range(app, t).map(|(i, r)| (i, r.f0, r.c0))
}
fn number(t: &str) -> Option<f64> {
    ::spreadsheet::input::number(t, 0., false).map(|x| x.0)
}

/// The conditions of the solver: one in each line, like `B2:B5 <= 40` or `D7 >= D8`.
fn limits(app: &mut App, t: &str) -> Result<Vec<Limit>, String> {
    let mut v = vec![];
    for line in t.lines().map(str::trim).filter(|s| !s.is_empty()) {
        let wrong = || trf!("No se entiende la condición «{}»", line);
        let signs = [("<=", Relation::AtMost), ("≤", Relation::AtMost), (">=", Relation::AtLeast), ("≥", Relation::AtLeast), ("=", Relation::Equal)];
        let (at, sign, relation) = signs.iter().find_map(|(s, r)| line.find(s).map(|i| (i, *s, *r))).ok_or_else(wrong)?;
        let (a, b) = (line[..at].trim(), line[at + sign.len()..].trim());
        let left = range(app, a)?;
        let right = match number(b) {
            Some(x) => Side::Value(x),
            None if b.is_empty() => return Err(wrong()),
            None => range(app, b).map(|(i, r)| Side::Cells(i, r))?,
        };
        v.push(Limit { left, relation, right });
    }
    Ok(v)
}

const ANALYSES: [&str; 17] = [
    "Correlación",
    "Covarianza",
    "Regresión lineal",
    "Varianza (ANOVA) de un factor",
    "Varianza (ANOVA) de dos factores",
    "Prueba t de datos emparejados",
    "Prueba t con varianzas iguales",
    "Prueba t con varianzas distintas",
    "Prueba F de las varianzas",
    "Media móvil",
    "Histograma",
    "Prueba z de dos medias",
    "Prueba ji cuadrado de independencia",
    "Suavizado exponencial",
    "Muestra de las filas",
    "Análisis de Fourier",
    "Inversa de Fourier",
];

impl App {
    /// The selection, or the data around the cursor, and whether it has titles.
    fn data_here(&mut self) -> Option<(Range, bool)> {
        let (_, r, cell) = self.active()?;
        let v = self.sheet_view()?;
        Some(block_of(&v.workbook, &*v.sheet()?, r, cell))
    }
    pub(in super::super) fn go_to_new_sheet(&mut self, i: usize) {
        if let Some(v) = self.sheet_view() {
            v.go_to_sheet(i);
        }
    }

    pub(in super::super) fn open_consolidate(&mut self) {
        let Some((i, r, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        // A selected block is the first source; otherwise the cursor is where the result goes.
        let one = (r.f0, r.c0) == (r.f1, r.c1);
        let from = if one { String::new() } else { range_text(&v.workbook, usize::MAX, (i, r)) };
        let to = if one { ::spreadsheet::r1c1::cells(Range::single(f, c)) } else { String::new() };
        let items = vec![
            Item::Lines(1, "Rangos de datos, uno en cada línea", 5),
            Item::Choice(2, "Función", FUNCTIONS.iter().map(|f| crate::lang::tr(f.0).to_string()).collect(), 0),
            Item::Check(3, "La primera fila tiene títulos", true),
            Item::Check(4, "La primera columna tiene títulos", true),
            Item::Note("Con títulos se junta lo que tiene el mismo; sin ellos, lo que está en la misma posición."),
            Item::Check(5, "Enlazar con los datos mediante fórmulas", false),
            Item::Text(6, "Primera celda del resultado", 200., ""),
        ];
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let x = Consolidation { sources: ranges(app, v.raw(1))?, function: v.choice(2), top: v.on(3), left: v.on(4), links: v.on(5) };
            let to = cell(app, v.text(6))?;
            let cells = app.cells_of_book();
            app.dialog_apart(cells, move |e, l| e.consolidate(l, &x, to), move |app, r| {
                app.go_to_new_sheet(to.0);
                if let Some(v) = app.sheet_view() {
                    v.go_to_cell(r.f0, r.c0);
                }
            }).map(drop)
        };
        let mut f = Form::new("Consolidar", items, Box::new(apply));
        f.cells = &[(1, Points::Several("\n")), (6, Points::Cell)];
        f.labels = 200.;
        self.open_form(f, vec![(1, if from.is_empty() { from } else { from + "\n" }), (6, to)]);
    }

    pub(in super::super) fn open_scenarios(&mut self) {
        let Some((i, r, _)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let names = |h: &::spreadsheet::Sheet| h.scenarios.iter().map(|s| if s.comment.is_empty() { crate::lang::own(&s.name) } else { format!("{} – {}", s.name, s.comment.replace('\n', " ")) }).collect::<Vec<_>>();
        let cells = |s: &::spreadsheet::scenarios::Scenario| {
            // Runs of a column together.
            let mut v: Vec<Range> = vec![];
            for (p, _) in &s.cells {
                match v.last_mut() {
                    Some(r) if r.c0 == p.1 && r.c1 == p.1 && r.f1 + 1 == p.0 => r.f1 = p.0,
                    _ => v.push(Range::single(p.0, p.1)),
                }
            }
            v.iter().map(|r| ::spreadsheet::r1c1::cells(*r)).collect::<Vec<_>>().join("; ")
        };
        let items = vec![
            Item::List(1, 6, names(&h), 0),
            Item::Buttons(vec![(2, "Mostrar"), (3, "Eliminar"), (4, "Resumen en otra hoja")]),
            Item::Text(8, "Resultados del resumen", 200., "Opcional"),
            Item::Note("Un escenario guarda los valores que hay ahora en unas celdas, hasta 32."),
            Item::Text(5, "Nombre", 200., ""),
            Item::Text(6, "Comentario", 260., ""),
            Item::Text(7, "Celdas que cambian", 200., ""),
            Item::Buttons(vec![(9, "Guardar el escenario")]),
        ];
        let mut f = Form::new("Escenarios", items, Box::new(|_, _| Ok(())));
        f.button = None;
        f.width = 520.;
        f.cells = &[(7, Points::Several("; ")), (8, Points::Range)];
        f.idle = |items, id| matches!(id, 2..=4) && nothing_in(items, 1);
        f.enter = |d| match d.focus {
            1 => Some(2),
            5..=7 if d.typed_in(&[5, 6, 7]) => Some(9),
            8 if d.typed_in(&[8]) => Some(4),
            _ => None,
        };
        f.press = Box::new(move |app, d, items, id| {
            let k = items.iter().find_map(|x| if let Item::List(1, _, _, k) = x { Some(*k) } else { None }).unwrap_or(0);
            let here = |app: &mut App| app.sheet_view().and_then(|v| v.workbook.sheets.get(i).cloned());
            match id {
                1 => {
                    if let Some(s) = here(app).and_then(|h| h.scenarios.get(k).cloned()) {
                        d.set(5, &s.name);
                        d.set(6, &s.comment);
                        d.set(7, &cells(&s));
                        d.kept();
                    }
                    return Ok(());
                }
                2 => app.dialog_edit(|e, v| e.show_scenario(&mut v.workbook, i, k))?,
                3 => app.dialog_edit(|e, v| e.remove_scenario(&mut v.workbook, i, k))?,
                4 => {
                    let t = d.text(8).trim().to_string();
                    let results = if t.is_empty() { None } else { Some(range(app, &t)?.1) };
                    let n = app.dialog_edit(|e, v| e.scenario_summary(&mut v.workbook, i, results))?;
                    app.go_to_new_sheet(n);
                    // It is there to be read.
                    d.close = true;
                    return Ok(());
                }
                _ => {
                    let (name, comment, t) = (d.text(5).to_string(), d.text(6).to_string(), d.text(7).to_string());
                    let r = ranges(app, &t)?;
                    if r.iter().any(|r| r.0 != i) {
                        return Err("Las celdas de un escenario son de su hoja".into());
                    }
                    let r: Vec<Range> = r.into_iter().map(|r| r.1).collect();
                    app.dialog_edit(|e, v| e.save_scenario(&mut v.workbook, i, &name, &comment, &r))?;
                    d.kept();
                }
            }
            if let Some(h) = here(app) {
                let n = names(&h);
                items[0] = Item::List(1, 6, n, k.min(h.scenarios.len().saturating_sub(1)));
            }
            Ok(())
        });
        let first = h.scenarios.first();
        let texts = vec![
            (5, first.map(|s| s.name.clone()).unwrap_or_default()),
            (6, first.map(|s| s.comment.clone()).unwrap_or_default()),
            (7, first.map(cells).unwrap_or_else(|| ::spreadsheet::r1c1::cells(r))),
            (8, String::new()),
        ];
        self.open_form(f, texts);
    }

    pub(in super::super) fn open_data_table(&mut self) {
        let Some((i, r, _)) = self.active() else { return };
        let exists = self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.data_tables.iter().any(|t| t.range.f0 <= r.f1 && t.range.f1 >= r.f0 && t.range.c0 <= r.c1 && t.range.c1 >= r.c0));
        let mut items = vec![
            Item::Note("La primera fila y la primera columna tienen los valores que se prueban y las fórmulas."),
            Item::Text(1, "Tabla entera", 200., ""),
            Item::Text(2, "Los valores de la fila van a", 200., ""),
            Item::Text(3, "Los valores de la columna van a", 200., ""),
            Item::Note("Con una sola celda, las fórmulas van al otro lado; con las dos, hay una fórmula en la esquina."),
        ];
        if exists {
            items.push(Item::Buttons(vec![(4, "Convertir en valores")]));
        }
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let t = v.range(app, 1)?;
            let mut input = |id: u8| -> Result<Option<(u32, u32)>, String> {
                match v.maybe_range(app, id)? {
                    Some((j, _)) if j != t.0 => Err("Las celdas de entrada tienen que estar en la misma hoja".into()),
                    x => Ok(x.map(|x| (x.1.f0, x.1.c0))),
                }
            };
            let (row, col) = (input(2)?, input(3)?);
            // Each result is a calculation of what depends on the cell, which may be the whole workbook.
            let cells = app.cells_of_book().saturating_mul(super::super::apart::size(&t.1));
            app.dialog_apart(cells, move |e, l| e.insert_data_table(l, t.0, t.1, row, col), |_, ()| ()).map(drop)
        };
        let mut f = Form::new("Tabla de datos", items, Box::new(apply));
        f.labels = 220.;
        f.cells = &[(1, Points::Range), (2, Points::Cell), (3, Points::Cell)];
        f.width = 520.;
        f.press = Box::new(move |app, _, items, _| {
            app.dialog_edit(|e, v| e.remove_data_tables(&mut v.workbook, i, r))?;
            items.pop();
            Ok(())
        });
        let text = if (r.f0, r.c0) == (r.f1, r.c1) { String::new() } else { ::spreadsheet::r1c1::cells(r) };
        // With the table already chosen, the next thing is where its values go.
        let texts = if text.is_empty() { [1, 2, 3] } else { [2, 3, 1] };
        self.open_form(f, texts.map(|i| (i, if i == 1 { text.clone() } else { String::new() })).into());
    }

    pub(in super::super) fn open_solver(&mut self) {
        let Some((_, _, (f, c))) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let formula = h.cell(f, c).is_some_and(|x| x.formula);
        let items = vec![
            Item::Text(1, "Celda objetivo", 150., ""),
            Item::Choice(2, "Que sea", options(&["Lo mayor posible", "Lo menor posible", "Igual a un valor"]), 0),
            Item::Text(3, "Valor", 150., ""),
            Item::Text(4, "Celdas que cambian", 260., ""),
            Item::Lines(5, "Condiciones, una en cada línea: B2:B5 <= 40", 4),
            Item::Text(6, "Tienen que ser enteras", 260., ""),
            Item::Text(7, "Solo pueden ser 0 o 1", 260., ""),
            Item::Check(8, "Sin valores negativos", true),
            Item::Choice(9, "Método", options(&["Automático", "Lineal (símplex)", "No lineal"]), 0),
        ];
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let formula = cell(app, v.text(1))?;
            let goal = match v.choice(2) {
                0 => Goal::Max,
                1 => Goal::Min,
                _ => Goal::Value(v.number(3)?),
            };
            let variables = ranges(app, v.raw(4))?;
            let mut all = limits(app, v.raw(5))?;
            for (id, relation) in [(6, Relation::Whole), (7, Relation::Binary)] {
                all.extend(ranges(app, v.raw(id))?.into_iter().map(|left| Limit { left, relation, right: Side::Value(0.) }));
            }
            let method = [Method::Automatic, Method::Linear, Method::Nonlinear][v.choice(9).min(2)];
            let m = Model { formula, goal, variables, limits: all, positive: v.on(8), method };
            app.start_solver(m)
        };
        let mut form = Form::new("Solver", items, Box::new(apply));
        form.width = 520.;
        form.labels = 180.;
        form.cells = &[(1, Points::Cell), (4, Points::Several("; ")), (5, Points::Argument), (6, Points::Several("; ")), (7, Points::Several("; "))];
        form.visible = |v, id| id != 3 || v.choice(2) == 2;
        let at = if formula { ::spreadsheet::r1c1::cells(Range::single(f, c)) } else { String::new() };
        self.open_form(form, vec![(1, at), (3, String::new()), (4, String::new()), (5, String::new()), (6, String::new()), (7, String::new())]);
    }

    pub(in super::super) fn open_analysis(&mut self) {
        let Some((r, titles)) = self.data_here() else { return };
        let items = vec![
            Item::Choice(1, "Análisis", options(&ANALYSES), 0),
            Item::Text(2, "Datos, en columnas", 200., ""),
            Item::Check(3, "La primera fila tiene títulos", titles),
            Item::Choice(4, "Lo que se explica", options(&["La última columna", "La primera columna"]), 0),
            Item::Check(5, "Con término constante", true),
            Item::Text(6, "Diferencia supuesta", 100., ""),
            Item::Text(7, "Cuántos valores cada vez", 100., ""),
            Item::Text(8, "Intervalos", 100., "Vacío: los que convengan"),
            Item::Text(9, "Varianza de la primera", 100., "Vacío: la de los datos"),
            Item::Text(10, "Varianza de la segunda", 100., "Vacío: la de los datos"),
            Item::Text(11, "Factor de suavizado", 100., "De 0 a 1"),
            Item::Choice(12, "Se toma", options(&["Una cantidad al azar", "Una de cada tantas"]), 0),
            Item::Text(13, "Cuántas", 100., ""),
            Item::Note("El resultado va a una hoja nueva, como valores."),
        ];
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let (j, r) = v.range(app, 2)?;
            let whole = |id: u8| v.number(id).and_then(|x| if x.fract() == 0. && (1. ..1e6).contains(&x) { Ok(x as usize) } else { Err("Escribe un número entero".to_string()) });
            let t = |kind| -> Result<Analysis, String> { Ok(Analysis::TTest { kind, difference: if v.text(6).is_empty() { 0. } else { v.number(6)? } }) };
            let what = match v.choice(1) {
                0 => Analysis::Correlation,
                1 => Analysis::Covariance,
                2 => Analysis::Regression { y_first: v.choice(4) == 1, intercept: v.on(5) },
                3 => Analysis::Anova,
                4 => Analysis::AnovaTwo,
                5 => t(Tails::Paired)?,
                6 => t(Tails::SameVariance)?,
                7 => t(Tails::OtherVariance)?,
                8 => Analysis::FTest,
                9 => Analysis::MovingAverage(whole(7)?),
                11 => {
                    let variance = |id: u8| if v.text(id).is_empty() { Ok(None) } else { v.number(id).map(Some) };
                    Analysis::ZTest { difference: if v.text(6).is_empty() { 0. } else { v.number(6)? }, variances: [variance(9)?, variance(10)?] }
                }
                12 => Analysis::Independence,
                13 => Analysis::Smoothing(v.number(11)?),
                14 => Analysis::Sample { every: if v.choice(12) == 1 { Some(whole(13)?) } else { None }, count: whole(13)?, seed: super::super::calc_more::seed() },
                15 | 16 => Analysis::Fourier(v.choice(1) == 16),
                _ => Analysis::Histogram(if v.text(8).is_empty() { None } else { Some(whole(8)?) }),
            };
            let titles = v.on(3);
            let cells = app.cells_of_book();
            app.dialog_apart(cells, move |e, l| e.analyze(l, j, r, titles, &what), |app, n| app.go_to_new_sheet(n)).map(drop)
        };
        let mut f = Form::new("Análisis estadístico", items, Box::new(apply));
        f.cells = &[(2, Points::Range)];
        f.labels = 180.;
        f.visible = |v, id| match id {
            4 | 5 => v.choice(1) == 2,
            6 => (5..=7).contains(&v.choice(1)) || v.choice(1) == 11,
            7 => v.choice(1) == 9,
            8 => v.choice(1) == 10,
            9 | 10 => v.choice(1) == 11,
            11 => v.choice(1) == 13,
            12 | 13 => v.choice(1) == 14,
            _ => true,
        };
        self.open_form(f, vec![(2, ::spreadsheet::r1c1::cells(r)), (6, String::new()), (7, "3".into()), (8, String::new()), (9, String::new()), (10, String::new()), (11, ::spreadsheet::functions::to_local("0.3")), (13, "10".into())]);
    }

    pub(in super::super) fn open_forecast(&mut self) {
        let Some((r, titles)) = self.data_here() else { return };
        let items = vec![
            Item::Text(1, "Fechas y valores", 200., "Dos columnas"),
            Item::Check(2, "La primera fila tiene títulos", titles),
            Item::Text(3, "Periodos que prever", 100., ""),
            Item::Text(4, "Confianza (%)", 100., ""),
            Item::Text(5, "Periodos por temporada", 100., "Vacío: los que convengan"),
            Item::Note("Crea una hoja con los datos, la previsión con sus límites y un gráfico. Con 12 periodos por temporada se repite cada año lo que va por meses; con 0 no hay temporadas."),
        ];
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let (j, r) = v.range(app, 1)?;
            let whole = |id: u8| v.number(id).and_then(|x| if x.fract() == 0. && (0. ..1e6).contains(&x) { Ok(x as usize) } else { Err("Escribe un número entero".to_string()) });
            let season = if v.text(5).is_empty() { None } else { Some(whole(5)?) };
            // One step is no season: it is what the formula takes as finding it out.
            let o = Forecast { titles: v.on(2), ahead: whole(3)?, confidence: v.number(4)? / 100., season: season.map(|k| if k == 1 { 0 } else { k }) };
            let cells = app.cells_of_book();
            app.dialog_apart(cells, move |e, l| e.forecast_sheet(l, j, r, &o), |app, n| app.go_to_new_sheet(n)).map(drop)
        };
        let mut f = Form::new("Hoja de previsión", items, Box::new(apply));
        f.cells = &[(1, Points::Range)];
        f.labels = 180.;
        let rows = (r.f1 - r.f0 + 1).saturating_sub(titles as u32);
        let sheet = self.active().map_or(0, |a| a.0);
        let season = self.sheet_view().and_then(|v| v.workbook.season_of(sheet, r, titles)).map(|k| k.to_string()).unwrap_or_default();
        self.open_form(f, vec![(1, ::spreadsheet::r1c1::cells(r)), (3, (rows / 4).clamp(3, 60).to_string()), (4, "95".into()), (5, season)]);
    }

    pub(in super::super) fn open_autoformat(&mut self) {
        let Some((r, titles)) = self.data_here() else { return };
        let items = vec![
            Item::Choice(1, "Estilo", options(&["Claro", "Medio", "Oscuro"]), 1),
            Item::Color(2, "Color", Some(0x3A6EA5)),
            Item::Check(3, "La primera fila tiene títulos", titles),
            Item::Check(4, "La última fila tiene los totales", false),
            Item::Check(5, "Filas alternas", true),
            Item::Check(6, "Destacar la primera columna", false),
            Item::Text(7, "Celdas", 200., ""),
        ];
        let apply = |app: &mut App, v: &Values| -> Result<(), String> {
            let (j, r) = v.range(app, 7)?;
            let intensity = [TableStyleIntensity::Light, TableStyleIntensity::Media, TableStyleIntensity::Dark][v.choice(1).min(2)];
            let look = Look { color: v.color(2).unwrap_or(0x808080), intensity, titles: v.on(3), total: v.on(4), bands: v.on(5), first_column: v.on(6) };
            let cells = app.cells_in(&[r]);
            app.dialog_apart(cells, move |e, l| e.autoformat(l, j, r, &look), |_, ()| ()).map(drop)
        };
        let mut f = Form::new("Formato de tabla", items, Box::new(apply));
        f.cells = &[(7, Points::Range)];
        self.open_form(f, vec![(7, ::spreadsheet::r1c1::cells(r))]);
    }
}
