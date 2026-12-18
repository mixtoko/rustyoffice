//! Cell styles of RustyCalc: the style box of the toolbar with its menu (apply, new from the
//! selection, update from the selection, delete) and the dialog that names a new style.
use super::super::calc_tools::CalcAct;
use super::*;
use ::hoja::cell_styles::PRESETS;
use ::hoja::Rango;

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
fn style_label(name: &str) -> String {
    match ::hoja::cell_styles::preset_index(name) {
        Some(i) => crate::idioma::tr(PRESET_LABELS[i]).to_string(),
        None => name.to_string(),
    }
}

/// The dialog that names a new style taken from the active cell.
struct NewCellStyle {
    sheet: usize,
    range: Rango,
}
impl Contenido for NewCellStyle {
    fn titulo(&self) -> String {
        "Nuevo estilo de celda".into()
    }
    fn ancho(&self) -> f32 {
        420.
    }
    fn boton(&self) -> Option<&'static str> {
        Some("Crear")
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Rotulo("Nombre del estilo".into())],
            vec![Control::Campo { id: NAME, ancho: 380. }],
            vec![Control::Tenue("Toma el formato de la celda activa y se aplica a la selección".into())],
        ]
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let name = d.texto(NAME).trim().to_string();
        if name.is_empty() {
            return Err("Escribe un nombre para el estilo".into());
        }
        let (sheet, range) = (self.sheet, self.range);
        app.editar(|e, v| e.new_cell_style(&mut v.libro, sheet, range, &name)).ok_or_else(|| condicional::nota(app))
    }
}

impl App {
    /// The named style of the active cell, for the toolbar.
    pub(in super::super) fn cell_style_label(&mut self) -> Option<String> {
        let (_, _, (f, c)) = self.activa()?;
        let v = self.vista_hoja()?;
        let h = v.hoja()?;
        let name = v.libro.estilos.named_style(h.estilo(f, c)).map_or("Normal", |s| s.name.as_str());
        Some(style_label(name))
    }
    /// The menu of the style box.
    pub(in super::super) fn cell_style_menu(&mut self) -> Vec<barra::Opcion> {
        let Some((_, _, (f, c))) = self.activa() else { return vec![] };
        let Some(v) = self.vista_hoja() else { return vec![] };
        let Some(h) = v.hoja() else { return vec![] };
        let current = v.libro.estilos.named_style(h.estilo(f, c)).map_or("Normal".to_string(), |s| s.name.clone());
        let mut o: Vec<barra::Opcion> = v
            .libro
            .estilos
            .style_names()
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let label = format!("{}{}", if n.eq_ignore_ascii_case(&current) { "✓ " } else { "     " }, style_label(n));
                barra::op(label, "", Accion::Dialogo(Act::Calc(CalcAct::ApplyStyle(i as u16))))
            })
            .collect();
        o.push(raya());
        o.push(barra::op("Nuevo estilo a partir de la selección…", "", Accion::Dialogo(Act::Abrir(Abre::NewCellStyle))));
        o.push(barra::op("Actualizar el estilo con la selección", "", Accion::Dialogo(Act::Calc(CalcAct::UpdateStyle))));
        let preset = ::hoja::cell_styles::preset_index(&current).is_some();
        if !preset {
            o.push(barra::op(trf!("Borrar el estilo «{}»", current), "", Accion::Dialogo(Act::Calc(CalcAct::DeleteStyle))));
        }
        o
    }
    pub(in super::super) fn cell_style_act(&mut self, a: CalcAct) {
        let Some((sheet, r, (f, c))) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let current = v.libro.estilos.named_style(h.estilo(f, c)).map(|s| s.name.clone());
        let names = v.libro.estilos.style_names();
        match a {
            CalcAct::ApplyStyle(i) => {
                let Some(name) = names.get(i as usize).cloned() else { return };
                self.editar(|e, v| e.apply_cell_style(&mut v.libro, sheet, r, &name));
            }
            CalcAct::UpdateStyle => {
                let cell = Rango { f0: f, c0: c, f1: f, c1: c };
                self.editar(|e, v| e.update_cell_style(&mut v.libro, sheet, cell));
            }
            CalcAct::DeleteStyle => {
                let Some(name) = current else { return };
                self.editar(|e, v| e.delete_cell_style(&mut v.libro, sheet, &name));
            }
            _ => {}
        }
    }
    pub(in super::super) fn open_new_cell_style(&mut self) {
        if !self.poder_editar() {
            return;
        }
        let Some((sheet, range, _)) = self.activa() else { return };
        let Some(p) = self.pestanas.get(self.actual) else { return };
        self.menu = None;
        self.dialogo = Some(Dialogo::nuevo(p.id, Box::new(NewCellStyle { sheet, range }), vec![(NAME, String::new())], NAME));
    }
}
