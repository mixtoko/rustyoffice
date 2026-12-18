//! Tools > Goal seek, and descriptive statistics.
use super::datos::{Acc, Panel};
use super::*;
use ::hoja::objetivo::{Hallado, Sitio};

pub(super) struct PanelObjetivo {
    pub pestana: u64,
    pub foco: u8,
    /// Formula cell, target value and variable cell.
    pub campos: Vec<Campo>,
    hallado: Option<(Hallado, Sitio)>,
}
const ANCHO: f32 = 420.;
const ROTULOS: [&str; 3] = ["Celda con la fórmula", "Valor buscado", "Celda variable"];

impl App {
    pub(super) fn abrir_objetivo(&mut self) {
        let Some((hoja, _, (f, c))) = self.hoja_y_seleccion() else { return };
        let Some(v) = self.vista_hoja() else { return };
        // The cursor on a formula is the usual start; the variable is left to the user.
        let formula = v.libro.hojas[hoja].celda(f, c).is_some_and(|x| x.formula);
        let a1 = format!("{}{}", ::hoja::letras(c), f + 1);
        let campos = vec![Campo::nuevo(if formula { &a1 } else { "" }), Campo::nuevo(""), Campo::nuevo(if formula { "" } else { &a1 })];
        let foco = if formula { 1 } else { 0 };
        self.datos.panel = Some(Panel::Objetivo(PanelObjetivo { pestana: self.pestana_actual(), foco, campos, hallado: None }));
        if let Some(Panel::Objetivo(p)) = &mut self.datos.panel {
            p.campos[foco as usize].todo();
        }
    }
    /// A cell typed as `B2` or `Sheet!B2`.
    fn sitio(&mut self, t: &str) -> Option<Sitio> {
        let v = self.vista_hoja()?;
        let t = t.trim().trim_start_matches('=');
        let (h, r) = match t.rsplit_once('!') {
            Some((n, r)) => (v.libro.indice_hoja(n.trim_matches('\''))?, r),
            None => (v.idx, t),
        };
        let (f, c) = ::hoja::referencia(&r.replace('$', ""))?;
        Some((h, f, c))
    }
    pub(super) fn aceptar_objetivo(&mut self) {
        let Some(Panel::Objetivo(p)) = &self.datos.panel else { return };
        if let Some((h, (vh, vf, vc))) = p.hallado {
            // Apply: the value goes into the variable cell, as one undo step.
            let t = crate::regional::decimal(h.x.to_string());
            if self.editar(|e, v| e.escribir(&mut v.libro, vh, vec![(vf, vc, t)])).is_some() {
                self.datos.panel = None;
            }
            return;
        }
        let textos: Vec<String> = p.campos.iter().map(|c| c.texto.clone()).collect();
        let Some(formula) = self.sitio(&textos[0]) else { return self.anotar("Escribe la celda de la fórmula, como B5") };
        let Some(variable) = self.sitio(&textos[2]) else { return self.anotar("Escribe la celda variable, como B2") };
        let Some(objetivo) = ::hoja::entrada::numero(&textos[1], 0., false).map(|x| x.0) else { return self.anotar("Escribe el valor buscado, un número") };
        if let Some(h) = self.editar(|e, v| e.buscar_objetivo(&mut v.libro, formula, objetivo, variable)) {
            if let Some(Panel::Objetivo(p)) = &mut self.datos.panel {
                p.hallado = Some((h, variable));
            }
        }
    }
    pub(super) fn tecla_objetivo(&mut self, k: Tecla, m: Mods, texto: Option<&str>) {
        let Some(Panel::Objetivo(p)) = &mut self.datos.panel else { return };
        match k {
            Tecla::Esc => self.datos.panel = None,
            Tecla::Intro => self.aceptar_objetivo(),
            Tecla::Tab | Tecla::Aba | Tecla::Arr if p.hallado.is_none() => {
                let atras = m.mayus || k == Tecla::Arr;
                p.foco = if atras { (p.foco + 2) % 3 } else { (p.foco + 1) % 3 };
                let i = p.foco as usize;
                p.campos[i].todo();
            }
            _ if p.hallado.is_none() => {
                let i = (p.foco as usize).min(2);
                p.campos[i].tecla(k, m, texto);
            }
            _ => {}
        }
    }
    pub(super) fn pintar_objetivo(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Panel::Objetivo(p)) = &self.datos.panel else { return };
        let (campos, foco, hallado) = (p.campos.clone(), p.foco, p.hallado);
        let alto = 40. + 3. * 32. + if hallado.is_some() { 48. } else { 0. } + 50.;
        let (x, y) = self.marco_panel(o, aw, ah, ANCHO, alto, "Buscar objetivo", t);
        let mut yy = y + 36.;
        for (i, c) in campos.iter().enumerate() {
            self.rotulo(o, ROTULOS[i], x + 12., yy + 12., TAM, t.tenue, false);
            let caja = [x + 170., yy, ANCHO - 182., 24.];
            if hallado.is_some() {
                self.recortado(o, &c.texto, caja[0] + 5., caja[1] + 12., caja[2] - 10., TAM, t.texto);
            } else {
                self.campo_panel(o, c, caja, i as u8, foco == i as u8, t);
            }
            yy += 32.;
        }
        let (si, no) = match hallado {
            Some((h, _)) => {
                let x_txt = corto(h.x);
                let r_txt = corto(h.resultado);
                self.rotulo(o, &format!("Hallado: {} = {x_txt}", campos[2].texto.trim().to_uppercase()), x + 12., yy + 10., TAM, t.texto, false);
                self.rotulo(o, &trf!("La fórmula da {}. ¿Poner ese valor en la celda?", r_txt), x + 12., yy + 30., TAM, t.tenue, false);
                ("Aplicar", "Descartar")
            }
            None => ("Buscar", "Cancelar"),
        };
        let w = self.boton(o, si, x + 8., y + alto - 38., 30., Accion::Datos(Acc::Aceptar), t);
        self.boton(o, no, x + 14. + w, y + alto - 38., 30., Accion::Datos(Acc::Cancelar), t);
    }
    pub(super) fn estadisticas(&mut self) {
        let Some((hoja, r, (f, c))) = self.hoja_y_seleccion() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let r = if (r.f0, r.c0) == (r.f1, r.c1) { super::hoja::bloque_entero(&h, f, c) } else { r };
        // Titles if the first row has text over numbers.
        let texto = |f: u32, c: u32| h.celda(f, c).is_some_and(|x| x.tipo != ::hoja::Tipo::Num && x.tipo != ::hoja::Tipo::Vacia);
        let titulos = r.f1 > r.f0 && (r.c0..=r.c1).any(|c| texto(r.f0, c)) && (r.c0..=r.c1).any(|c| !texto(r.f0 + 1, c));
        if let Some(i) = self.editar(|e, v| e.estadisticas(&mut v.libro, hoja, r, titulos)) {
            if let Some(v) = self.vista_hoja() {
                v.ir_a_hoja(i);
            }
        }
    }
}

/// A number with at most ten decimals and the locale's decimal separator.
fn corto(x: f64) -> String {
    let s = format!("{x:.10}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" { "0".into() } else { crate::regional::decimal(s.to_string()) }
}
