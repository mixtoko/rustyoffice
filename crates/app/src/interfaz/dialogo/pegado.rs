//! Paste Special (Ctrl+Shift+V): what to paste, with which operation and whether to transpose.
use super::*;
use ::hoja::edicion::Copiado;
use ::hoja::pegado::{Especial, Operacion, Pegar};

const QUE: [(&str, Pegar); 5] = [("Todo", Pegar::Todo), ("Solo valores", Pegar::Valores), ("Valores y formatos", Pegar::ValoresFormatos), ("Fórmulas, sin formatos", Pegar::Formulas), ("Solo formatos", Pegar::Formatos)];
const OPERACIONES: [(&str, Operacion); 5] = [("Ninguna", Operacion::Ninguna), ("Sumar", Operacion::Sumar), ("Restar", Operacion::Restar), ("Multiplicar", Operacion::Multiplicar), ("Dividir", Operacion::Dividir)];

struct PegadoEspecial {
    copiado: Copiado,
    que: usize,
    operacion: usize,
    transponer: bool,
    saltar: bool,
}

impl App {
    /// What was copied in Oficina is pasted choosing how; anything from outside, as plain text.
    pub(in super::super) fn abrir_pegado(&mut self, c: Copiado) {
        if c.cortar {
            return self.avisar("Lo cortado solo se pega entero: cópialo para el pegado especial");
        }
        let d = PegadoEspecial { copiado: c, que: 1, operacion: 0, transponer: false, saltar: false };
        self.abrir_dialogo(Box::new(d), vec![], 10);
    }
}

impl Contenido for PegadoEspecial {
    fn titulo(&self) -> String {
        "Pegado especial".into()
    }
    fn ancho(&self) -> f32 {
        440.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let lista = |id, v: &[&str], e| Control::Lista { id, ancho: 190., filas: 5, opciones: v.iter().map(|s| s.to_string()).collect(), elegida: e };
        vec![
            vec![Control::Rotulo("Pegar".into()), Control::Rotulo(" ".repeat(34)), Control::Rotulo("Operación".into())],
            vec![lista(10, &QUE.map(|x| x.0), self.que), lista(11, &OPERACIONES.map(|x| x.0), self.operacion)],
            vec![Control::Casilla { id: 12, texto: "Saltar las celdas vacías".into(), si: self.saltar }, Control::Casilla { id: 13, texto: "Trasponer".into(), si: self.transponer }],
        ]
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(10, i) => self.que = i as usize % QUE.len(),
            Act::Elegir(11, i) => self.operacion = i as usize % OPERACIONES.len(),
            Act::Marcar(12) => self.saltar = !self.saltar,
            Act::Marcar(13) => self.transponer = !self.transponer,
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        let Some((hoja, r, _)) = app.activa() else { return Ok(()) };
        let p = Especial { que: QUE[self.que].1, operacion: OPERACIONES[self.operacion].1, transponer: self.transponer, saltar_vacias: self.saltar };
        let c = &self.copiado;
        let hecho = app.editar(|e, v| e.pegar_especial(&mut v.libro, hoja, r, c, p)).ok_or_else(|| condicional::nota(app))?;
        if let Some(v) = app.vista_hoja() {
            v.elegir(hecho);
        }
        Ok(())
    }
}
