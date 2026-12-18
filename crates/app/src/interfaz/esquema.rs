//! Grouping rows and columns, their margin buttons, and Data > Subtotals.
use super::datos::{Acc, Panel, FILA};
use super::*;
use crate::vista_hoja::BotonEsquema;
use ::hoja::esquema::{Subtotales, FUNCIONES};
use ::hoja::Rango;

pub(super) struct PanelSubtotales {
    pub pestana: u64,
    hoja: usize,
    rango: Rango,
    nombres: Vec<String>,
    /// Column that starts a new group, counted inside the table.
    por: usize,
    funcion: usize,
    columnas: Vec<bool>,
    elegido: usize,
    desde: usize,
}
const LISTA: usize = 8;
const ANCHO: f32 = 380.;

impl PanelSubtotales {
    pub fn rodar(&mut self, d: f64) {
        let max = self.nombres.len().saturating_sub(LISTA) as i64;
        self.desde = (self.desde as i64 + d.signum() as i64).clamp(0, max) as usize;
    }
    fn ver(&mut self) {
        self.elegido = self.elegido.min(self.nombres.len().saturating_sub(1));
        if self.elegido < self.desde {
            self.desde = self.elegido;
        } else if self.elegido >= self.desde + LISTA {
            self.desde = self.elegido + 1 - LISTA;
        }
    }
}

impl App {
    /// Rows or columns under the cursor that belong to an outline: rows first.
    fn eje_esquema(&mut self) -> Option<(bool, u32)> {
        let (_, _, (f, c)) = self.activa()?;
        let h = self.vista_hoja()?.hoja()?;
        let e = &h.esquema;
        if e.filas.nivel(f) > 0 || e.de_resumen(true, f).is_some() {
            return Some((true, f));
        }
        if e.columnas.nivel(c) > 0 || e.de_resumen(false, c).is_some() {
            return Some((false, c));
        }
        None
    }
    pub(super) fn agrupar(&mut self, filas: bool, si: bool) {
        let Some((hoja, r, _)) = self.hoja_y_seleccion() else { return };
        let (a, b) = if filas { (r.f0, r.f1) } else { (r.c0, r.c1) };
        self.editar(|e, v| e.agrupar(&mut v.libro, hoja, filas, a, b, si));
    }
    pub(super) fn detalle(&mut self, ver: bool) {
        let Some((hoja, _, _)) = self.activa() else { return };
        let Some((filas, i)) = self.eje_esquema() else { return self.anotar("Pon el cursor en un grupo o en su fila de total") };
        self.editar(|e, v| e.detalle(&mut v.libro, hoja, filas, i, ver));
    }
    pub(super) fn quitar_esquema(&mut self) {
        let Some((hoja, _, _)) = self.activa() else { return };
        let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return };
        let (f, c) = (!h.esquema.filas.vacio(), !h.esquema.columnas.vacio());
        if !f && !c {
            return self.anotar("La hoja no tiene grupos");
        }
        // The axis under the cursor; otherwise rows before columns.
        let filas = match self.eje_esquema() {
            Some((filas, _)) => filas,
            None => f,
        };
        self.editar(|e, v| e.quitar_esquema(&mut v.libro, hoja, filas));
    }
    pub(super) fn nivel_esquema(&mut self, filas: bool, n: u8) {
        let Some((hoja, _, _)) = self.activa() else { return };
        self.editar(|e, v| e.nivel_esquema(&mut v.libro, hoja, filas, n));
    }
    pub(super) fn boton_grupo(&mut self, filas: bool, i: u32) {
        let Some((hoja, _, _)) = self.activa() else { return };
        self.editar(|e, v| e.boton_grupo(&mut v.libro, hoja, filas, i));
    }
    /// Margin buttons of the sheet in view, as click zones.
    pub(super) fn botones_esquema(&mut self) {
        let Some(Vista::Hoja(v)) = self.vista() else { return };
        let b: Vec<(Caja, Accion)> = v
            .botones_esquema
            .iter()
            .map(|(c, q)| {
                let a = match *q {
                    BotonEsquema::Nivel(f, n) => Acc::Nivel(f, n),
                    BotonEsquema::Grupo(f, i) => Acc::Grupo(f, i),
                };
                (*c, Accion::Datos(a))
            })
            .collect();
        self.zonas.extend(b);
    }
    pub(super) fn abrir_subtotales(&mut self) {
        let Some((hoja, r, (f, c))) = self.hoja_y_seleccion() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let rango = if (r.f0, r.c0) == (r.f1, r.c1) { super::hoja::bloque_entero(&h, f, c) } else { r };
        if rango.f1 <= rango.f0 || rango.c1 - rango.c0 > 1000 {
            return self.anotar("Pon el cursor en una tabla con títulos y datos, o elígela entera");
        }
        let nombres: Vec<String> = (rango.c0..=rango.c1).map(|x| v.libro.visible(&h, rango.f0, x)).map(|s| if s.is_empty() { "(sin título)".into() } else { s }).collect();
        let numero = |x: u32| h.celda(rango.f0 + 1, x).is_some_and(|c| c.tipo == ::hoja::Tipo::Num);
        let por = (c.clamp(rango.c0, rango.c1) - rango.c0) as usize;
        let columnas = (rango.c0..=rango.c1).map(|x| x - rango.c0 != por as u32 && numero(x)).collect();
        self.datos.panel = Some(Panel::Subtotales(PanelSubtotales { pestana: self.pestana_actual(), hoja, rango, nombres, por, funcion: 0, columnas, elegido: 0, desde: 0 }));
    }
    pub(super) fn accion_subtotales(&mut self, a: Acc) {
        let Some(Panel::Subtotales(p)) = &mut self.datos.panel else { return };
        match a {
            Acc::SPor => p.por = (p.por + 1) % p.nombres.len(),
            Acc::SFuncion => p.funcion = (p.funcion + 1) % FUNCIONES.len(),
            Acc::SColumna(i) => {
                let i = i as usize;
                if let Some(x) = p.columnas.get_mut(i) {
                    *x = !*x;
                }
                p.elegido = i;
            }
            Acc::SOpcion(_) => p.por = (p.por + p.nombres.len() - 1) % p.nombres.len(),
            _ => {}
        }
    }
    pub(super) fn aceptar_subtotales(&mut self) {
        let Some(Panel::Subtotales(p)) = &self.datos.panel else { return };
        let s = Subtotales {
            rango: p.rango,
            por: p.rango.c0 + p.por as u32,
            funcion: FUNCIONES[p.funcion].0,
            columnas: p.columnas.iter().enumerate().filter(|x| *x.1).map(|x| p.rango.c0 + x.0 as u32).collect(),
        };
        let hoja = p.hoja;
        if let Some(r) = self.editar(|e, v| e.subtotales(&mut v.libro, hoja, &s)) {
            self.datos.panel = None;
            if let Some(v) = self.vista_hoja() {
                v.ir_a_celda(r.f0, r.c0);
            }
        }
    }
    pub(super) fn tecla_subtotales(&mut self, k: Tecla) {
        let Some(Panel::Subtotales(p)) = &mut self.datos.panel else { return };
        match k {
            Tecla::Esc => self.datos.panel = None,
            Tecla::Intro => self.aceptar_subtotales(),
            Tecla::Arr => {
                p.elegido = p.elegido.saturating_sub(1);
                p.ver();
            }
            Tecla::Aba => {
                p.elegido += 1;
                p.ver();
            }
            Tecla::Letra(' ') => {
                if let Some(x) = p.columnas.get_mut(p.elegido) {
                    *x = !*x;
                }
            }
            Tecla::Izq => p.por = (p.por + p.nombres.len() - 1) % p.nombres.len(),
            Tecla::Der => p.por = (p.por + 1) % p.nombres.len(),
            Tecla::Tab => p.funcion = (p.funcion + 1) % FUNCIONES.len(),
            _ => {}
        }
    }
    pub(super) fn pintar_subtotales(&mut self, o: &mut Vec<Orden>, aw: f32, ah: f32, t: &Tema) {
        let Some(Panel::Subtotales(p)) = &self.datos.panel else { return };
        let (nombres, por, funcion, columnas, elegido, desde, rango) = (p.nombres.clone(), p.por, p.funcion, p.columnas.clone(), p.elegido, p.desde, p.rango);
        let alto = 40. + 2. * 30. + 24. + LISTA as f32 * FILA + 8. + 60.;
        let (x, y) = self.marco_panel(o, aw, ah, ANCHO, alto, "Subtotales", t);
        let r = format!("Datos: {}", rango.a1());
        let w = self.ancho(&r, 13., false);
        self.rotulo(o, &r, x + ANCHO - 12. - w, y + 18., 13., t.tenue, false);
        let mut yy = y + 38.;
        // Two choosers: the column that groups and the function.
        for (k, (rot, valor, a)) in [("Agrupar por", nombres[por].clone(), Acc::SPor), ("Función", FUNCIONES[funcion].1.trim_end_matches('.').to_string(), Acc::SFuncion)].into_iter().enumerate() {
            self.rotulo(o, rot, x + 12., yy + 12., TAM, t.tenue, false);
            let c = [x + 110., yy, ANCHO - 122., 24.];
            let encima = dentro(c, self.raton.0, self.raton.1);
            o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if encima { t.encima } else { t.campo } });
            o.extend(dibujo::marco(c[0], c[1], c[2], c[3], 1., t.linea));
            self.recortado(o, &valor, c[0] + 6., c[1] + 12., c[2] - 26., TAM, t.texto);
            self.rotulo(o, "▸", c[0] + c[2] - 14., c[1] + 12., TAM, t.tenue, false);
            self.zonas.push((c, Accion::Datos(a)));
            if k == 0 {
                let q = [c[0] - 22., c[1] + 2., 20., 20.];
                self.rotulo(o, "◂", q[0] + 6., q[1] + 10., TAM, t.tenue, false);
                self.zonas.push((q, Accion::Datos(Acc::SOpcion(0))));
            }
            yy += 30.;
        }
        self.rotulo(o, "Sumar en:", x + 12., yy + 12., TAM, t.tenue, false);
        yy += 24.;
        let lw = ANCHO - 24.;
        o.push(Orden::Rect { x: x + 10., y: yy - 2., w: lw + 4., h: LISTA as f32 * FILA + 4., color: t.campo });
        o.extend(dibujo::marco(x + 10., yy - 2., lw + 4., LISTA as f32 * FILA + 4., 1., t.linea));
        for i in desde..(desde + LISTA).min(nombres.len()) {
            let fy = yy + (i - desde) as f32 * FILA;
            let c = [x + 12., fy, lw, FILA];
            if i == elegido {
                o.push(Orden::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.cabecera_activa });
            }
            self.pintar_marca(o, [c[0] + 4., fy + 4., 14., 14.], columnas[i], t);
            self.recortado(o, &nombres[i], c[0] + 24., fy + 11., lw - 30., TAM, t.texto);
            self.zonas.push((c, Accion::Datos(Acc::SColumna(i as u16))));
        }
        let w = self.boton(o, "Aceptar", x + 8., y + alto - 38., 30., Accion::Datos(Acc::Aceptar), t);
        self.boton(o, "Cancelar", x + 14. + w, y + alto - 38., 30., Accion::Datos(Acc::Cancelar), t);
    }
}
