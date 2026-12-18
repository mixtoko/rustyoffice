//! RustyDraw: fill styles of the chosen shapes, and the page dialog (name, size and orientation).
use super::super::dialogo::{Act, Contenido, Control, Dialogo};
use super::draw_cmds::DrawCmd;
use super::*;
use presentacion::edicion::{FillStyle, HATCHES};

/// Entries of the fill menu, in order; `None` is a separator.
const FILLS: [Option<(&str, FillStyle)>; 16] = [
    Some(("Color liso", FillStyle::Solid)),
    None,
    Some(("Degradado horizontal", FillStyle::Gradient(0))),
    Some(("Degradado vertical", FillStyle::Gradient(1))),
    Some(("Degradado diagonal", FillStyle::Gradient(2))),
    Some(("Degradado radial", FillStyle::Gradient(3))),
    None,
    Some((HATCHES[0].0, FillStyle::Hatch(HATCHES[0].1))),
    Some((HATCHES[1].0, FillStyle::Hatch(HATCHES[1].1))),
    Some((HATCHES[2].0, FillStyle::Hatch(HATCHES[2].1))),
    Some((HATCHES[3].0, FillStyle::Hatch(HATCHES[3].1))),
    Some((HATCHES[5].0, FillStyle::Hatch(HATCHES[5].1))),
    None,
    Some(("Sin transparencia", FillStyle::Transparency(0))),
    Some(("Transparencia del 50 %", FillStyle::Transparency(50))),
    Some(("Transparencia del 75 %", FillStyle::Transparency(75))),
];

/// Page sizes offered, in millimetres, portrait.
pub(super) const SIZES: [(&str, f32, f32); 6] = [("A3", 297., 420.), ("A4", 210., 297.), ("A5", 148., 210.), ("Carta", 215.9, 279.4), ("Legal", 215.9, 355.6), ("Pantalla 16:9", 190.5, 338.67)];
const PT_MM: f32 = 72. / 25.4;

fn cmd(c: DrawCmd) -> Accion {
    Accion::Proyector(Op::Dibujo(OpD::Tool(c)))
}

impl App {
    pub(super) fn fill_menu(&mut self) {
        let v = FILLS.iter().enumerate().map(|(k, e)| e.map_or_else(raya, |(n, _)| op(n, "", cmd(DrawCmd::Fill(k as u8))))).collect();
        self.menu_op(Op::Dibujo(OpD::Tool(DrawCmd::FillMenu)), v);
    }
    pub(super) fn set_fill(&mut self, k: u8, ids: Vec<u32>) {
        let Some(Some((_, s))) = FILLS.get(k as usize) else { return };
        let s = *s;
        self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_estilo_relleno(v.actual, &ids, s));
    }
    pub(super) fn open_page_dialog(&mut self) {
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return;
        }
        let Some(v) = self.laminas() else { return };
        let i = v.actual;
        let (w, h) = v.medidas();
        let Some(e) = v.editor.as_mut() else { return };
        let name = e.nombre_pagina(i).unwrap_or_default();
        let (a, b) = (w.min(h) / PT_MM, w.max(h) / PT_MM);
        let size = SIZES.iter().position(|s| (s.1 - a).abs() < 1. && (s.2 - b).abs() < 1.).unwrap_or(SIZES.len());
        let d = PageDialog { size, landscape: w > h };
        let cm = |x: f32| format!("{:.2}", x / PT_MM / 10.).replace('.', ",");
        self.abrir_dialogo(Box::new(d), vec![(NAME, name), (WIDTH, cm(w)), (HEIGHT, cm(h))], NAME);
    }
}

const NAME: u8 = 10;
const SIZE: u8 = 11;
const ORIENTATION: u8 = 12;
const WIDTH: u8 = 13;
const HEIGHT: u8 = 14;

struct PageDialog {
    /// Index in `SIZES`, or its length for a custom size.
    size: usize,
    landscape: bool,
}

impl PageDialog {
    /// Size in points of the choice.
    fn size(&self, d: &Dialogo) -> Result<(f32, f32), String> {
        let (w, h) = match SIZES.get(self.size) {
            Some(s) => (s.1 * PT_MM, s.2 * PT_MM),
            None => {
                let n = |id| super::super::dialogo::numero(d.texto(id)).map(|x| x as f32 * 10. * PT_MM).ok_or_else(|| "el ancho y el alto van en centímetros".to_string());
                return Ok((n(WIDTH)?, n(HEIGHT)?));
            }
        };
        Ok(if self.landscape { (h, w) } else { (w, h) })
    }
}

impl Contenido for PageDialog {
    fn titulo(&self) -> String {
        "Página".into()
    }
    fn ancho(&self) -> f32 {
        440.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut sizes: Vec<String> = SIZES.iter().map(|s| s.0.to_string()).collect();
        sizes.push("Personalizado".into());
        let mut v = vec![
            vec![Control::Rotulo("Nombre".into()), Control::Campo { id: NAME, ancho: 280. }],
            vec![Control::Rotulo("Tamaño".into()), Control::Desplegable { id: SIZE, ancho: 180., opciones: sizes, elegida: self.size }],
        ];
        if self.size < SIZES.len() {
            v.push(vec![Control::Rotulo("Orientación".into()), Control::Desplegable { id: ORIENTATION, ancho: 180., opciones: vec!["Vertical".into(), "Horizontal".into()], elegida: self.landscape as usize }]);
        } else {
            v.push(vec![Control::Rotulo("Ancho (cm)".into()), Control::Campo { id: WIDTH, ancho: 80. }, Control::Rotulo("Alto (cm)".into()), Control::Campo { id: HEIGHT, ancho: 80. }]);
        }
        v.push(vec![Control::Tenue("Las formas se quedan donde están".into())]);
        v
    }
    fn tocar(&mut self, _app: &mut App, _d: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(SIZE, k) => self.size = (k as usize).min(SIZES.len()),
            Act::Elegir(ORIENTATION, k) => self.landscape = k == 1,
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let (w, h) = self.size(d)?;
        let name = d.texto(NAME).to_string();
        app.en_laminas(|v, _| {
            let i = v.actual;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let before = e.medidas();
            // One undo step, all or nothing.
            let r = e.agrupar(|e| {
                e.poner_tamano(w, h)?;
                e.poner_nombre_pagina(i, &name)
            });
            if r.is_err() && e.medidas() != before {
                e.deshacer(false);
            }
            r
        })
        .ok_or_else(|| app.pestanas.get(app.actual).and_then(|p| p.nota.clone()).unwrap_or_default())
    }
}
