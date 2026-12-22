//! Cell styles of RustyCalc: the style box of the toolbar with its menu (apply, new from the
//! selection, update from the selection, delete) and the dialog that names a new style.
use super::super::calc_tools::CalcAct;
use super::*;
use ::spreadsheet::cell_styles::PRESETS;
use ::spreadsheet::Range;

const NAME: u8 = 1;

/// What the presets are called in the interface, in the order of `PRESETS`.
const PRESET_LABELS: [&str; 16] = [
    "Predeterminado",
    "Título",
    "Encabezado 1",
    "Encabezado 2",
    "Bueno",
    "Neutral",
    "Malo",
    "Texto de advertencia",
    "Nota",
    "Énfasis 1",
    "Énfasis 2",
    "Énfasis 3",
    "Total",
    "Entrada de datos",
    "Salida de datos",
    "Cálculo",
];
const _: () = assert!(PRESET_LABELS.len() == PRESETS.len());

/// The name of a style as the interface shows it: presets in its language, the rest as they are.
pub(in crate::ui) fn style_label(name: &str) -> String {
    match ::spreadsheet::cell_styles::preset_index(name) {
        Some(i) => crate::lang::tr(PRESET_LABELS[i]).to_string(),
        None => name.to_string(),
    }
}

/// The dialog that names a new style taken from the active cell.
struct NewCellStyle {
    sheet: usize,
    range: Range,
}
impl Content for NewCellStyle {
    fn title(&self) -> String {
        "Nuevo estilo de celda".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Crear")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Label("Nombre del estilo".into())],
            vec![Control::TextField { id: NAME, width: 380. }],
            vec![Control::Muted("Toma el formato de la celda activa y se aplica a la selección".into())],
        ]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let name = d.text(NAME).trim().to_string();
        if name.is_empty() {
            return Err("Escribe un nombre para el estilo".into());
        }
        let (sheet, range) = (self.sheet, self.range);
        app.edit(|e, v| e.new_cell_style(&mut v.workbook, sheet, range, &name)).ok_or_else(|| conditional::note(app))
    }
}

impl App {
    /// The named style of the active cell, for the toolbar.
    pub(in super::super) fn cell_style_label(&mut self) -> Option<String> {
        let (_, _, (f, c)) = self.active()?;
        let v = self.sheet_view()?;
        let h = v.sheet()?;
        let name = v.workbook.styles.named_style(h.style(f, c)).map_or("Normal", |s| s.name.as_str());
        Some(style_label(name))
    }
    /// The menu of the style box.
    pub(in super::super) fn cell_style_menu(&mut self) -> Vec<bar::Choice> {
        let Some((_, _, (f, c))) = self.active() else { return vec![] };
        let Some(v) = self.sheet_view() else { return vec![] };
        let Some(h) = v.sheet() else { return vec![] };
        let current = v.workbook.styles.named_style(h.style(f, c)).map_or("Normal".to_string(), |s| s.name.clone());
        let mut o: Vec<bar::Choice> = v
            .workbook
            .styles
            .style_names()
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let label = format!("{}{}", if n.eq_ignore_ascii_case(&current) { "✓ " } else { "     " }, style_label(n));
                bar::op(label, "", Action::Dialog(Act::Calc(CalcAct::ApplyStyle(i as u16))))
            })
            .collect();
        o.push(rule());
        o.push(bar::op("Nuevo estilo a partir de la selección…", "", Action::Dialog(Act::Open(Open::NewCellStyle))));
        o.push(bar::op("Actualizar el estilo con la selección", "", Action::Dialog(Act::Calc(CalcAct::UpdateStyle))));
        let preset = ::spreadsheet::cell_styles::preset_index(&current).is_some();
        if !preset {
            o.push(bar::op(trf!("Borrar el estilo «{}»", current), "", Action::Dialog(Act::Calc(CalcAct::DeleteStyle))));
        }
        o
    }
    pub(in super::super) fn cell_style_act(&mut self, a: CalcAct) {
        let Some((sheet, r, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let current = v.workbook.styles.named_style(h.style(f, c)).map(|s| s.name.clone());
        let names = v.workbook.styles.style_names();
        match a {
            CalcAct::ApplyStyle(i) => {
                let Some(name) = names.get(i as usize).cloned() else { return };
                self.edit(|e, v| e.apply_cell_style(&mut v.workbook, sheet, r, &name));
            }
            CalcAct::UpdateStyle => {
                let cell = Range { f0: f, c0: c, f1: f, c1: c };
                self.edit(|e, v| e.update_cell_style(&mut v.workbook, sheet, cell));
            }
            CalcAct::DeleteStyle => {
                let Some(name) = current else { return };
                self.edit(|e, v| e.delete_cell_style(&mut v.workbook, sheet, &name));
            }
            _ => {}
        }
    }
    pub(in super::super) fn open_new_cell_style(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some((sheet, range, _)) = self.active() else { return };
        let Some(p) = self.tabs.get(self.current) else { return };
        self.menu = None;
        self.dialog = Some(Dialog::new(p.id, Box::new(NewCellStyle { sheet, range }), vec![(NAME, String::new())], NAME));
    }
}
