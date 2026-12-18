//! Tables: more options in their menu, cell properties, sorting, converting, and column widths
//! by dragging their edges.
use super::dialogo::{Dialogo, Para, Valor, COLORES};
use super::*;
use crate::vista_word::BordeColumna;
use documento::edicion::{BordesCelda, PropCeldas};
use documento::Vertical;

/// A column edge being dragged.
pub(super) struct Columna {
    pestana: u64,
    b: BordeColumna,
    x: f32,
}
/// Narrowest column a drag leaves, in points.
const MINIMA: f32 = 14.;

/// New widths after moving edge `k` by `dx` points: the columns on both sides share the change,
/// the last edge makes the table wider or narrower.
pub(super) fn nuevos_anchos(bordes: &[f32], k: usize, dx: f32) -> Vec<f32> {
    let mut w: Vec<f32> = bordes.windows(2).map(|p| p[1] - p[0]).collect();
    if k == 0 || k > w.len() {
        return w;
    }
    if k == w.len() {
        w[k - 1] = (w[k - 1] + dx).max(MINIMA);
    } else {
        let d = dx.clamp(MINIMA - w[k - 1], w[k] - MINIMA);
        w[k - 1] += d;
        w[k] -= d;
    }
    w
}

impl App {
    pub(in crate::interfaz) fn opciones_tabla_maq() -> Vec<barra::Opcion> {
        vec![
            raya(),
            op("Insertar fila encima", "", Accion::Maq(Am::TablaAntes(false))),
            op("Insertar columna a la izquierda", "", Accion::Maq(Am::TablaAntes(true))),
            op("Combinar celdas", "", Accion::Maq(Am::Combinar)),
            op("Dividir celda", "", Accion::Maq(Am::Dividir)),
            op("Propiedades de celda ▸", "", Accion::Maq(Am::MenuCeldas)),
            op("Ordenar filas…", "", Accion::Maq(Am::Ordenar)),
            op("Convertir tabla en texto", "", Accion::Maq(Am::TablaTexto)),
        ]
    }
    pub(super) fn orden_tabla_maq(&mut self, a: Am) {
        match a {
            Am::TablaAntes(columna) => self.editar_word(|e, s| e.tabla_antes(s.1, columna)),
            Am::Combinar => self.editar_word(|e, s| e.combinar_celdas(s)),
            Am::Dividir => self.editar_word(|e, s| e.dividir_celda(s.1)),
            Am::TablaTexto => self.editar_word(|e, s| e.tabla_a_texto(s.1)),
            Am::TextoTabla => self.editar_word(|e, s| e.texto_a_tabla(s)),
            Am::MenuCeldas => {
                let fila = self.vw_maq().and_then(|v| v.con_ed(|e| v.sitio_cursor().and_then(|s| e.fila_tabla(s.p))).flatten());
                let (cab, entera) = fila.unwrap_or_default();
                let marca = |si: bool, s: &str| format!("{}{s}", if si { "✓ " } else { "     " });
                let mut v = vec![
                    op("Bordes: todos", "", Accion::Maq(Am::Celdas(0, 0))),
                    op("Bordes: solo el contorno", "", Accion::Maq(Am::Celdas(0, 1))),
                    op("Bordes: ninguno", "", Accion::Maq(Am::Celdas(0, 2))),
                    raya(),
                    op("Alinear arriba", "", Accion::Maq(Am::Celdas(1, 0))),
                    op("Alinear al centro", "", Accion::Maq(Am::Celdas(1, 1))),
                    op("Alinear abajo", "", Accion::Maq(Am::Celdas(1, 2))),
                    raya(),
                ];
                v.extend(COLORES.iter().enumerate().map(|(i, c)| op(format!("Sombreado: {}", c.0.to_lowercase()), "", Accion::Maq(Am::Celdas(2, i as u8)))));
                v.extend([raya(), op(marca(cab, "Repetir como cabecera en cada página"), "", Accion::Maq(Am::Celdas(3, !cab as u8))), op(marca(entera, "No partir la fila entre páginas"), "", Accion::Maq(Am::Celdas(4, !entera as u8)))]);
                self.abrir_menu(self.raton.0, self.raton.1, v);
            }
            Am::Celdas(que, v) => {
                let mut p = PropCeldas::default();
                match que {
                    0 => p.bordes = Some([BordesCelda::Todos, BordesCelda::Exterior, BordesCelda::Ninguno][v.min(2) as usize]),
                    1 => p.vertical = Some([Vertical::Arriba, Vertical::Centro, Vertical::Abajo][v.min(2) as usize]),
                    2 => p.sombreado = COLORES.get(v as usize).map(|c| c.1),
                    3 => p.cabecera = Some(v != 0),
                    _ => p.no_partir = Some(v != 0),
                }
                self.editar_word(|e, s| e.propiedades_celdas(s, &p));
            }
            Am::Ordenar => {
                let pestana = self.pestana_maq();
                let cols = self.vw_maq().and_then(|v| v.con_ed(|e| v.sitio_cursor().map(|s| (e.columnas_tabla(s.p), s)))).flatten();
                let Some((cols, s)) = cols.filter(|c| !c.0.is_empty()) else { return self.anotar("El cursor no está en una tabla".to_string()) };
                let col = self.vw_maq().and_then(|v| v.con_ed(|e| e.columna_de(s.p))).flatten().unwrap_or(0);
                let nombres = cols.iter().enumerate().map(|(i, c)| if c.trim().is_empty() { format!("Columna {}", i + 1) } else { format!("{} ({})", c.trim(), i + 1) }).collect();
                let d = Dialogo::nuevo(
                    "Ordenar filas",
                    Para::Ordenar,
                    vec![
                        ("Por la columna", Valor::Elige(col.min(cols.len() - 1), nombres)),
                        ("Orden", Valor::Elige(0, vec!["De menor a mayor".into(), "De mayor a menor".into()])),
                        ("La primera fila es la cabecera", Valor::Si(true)),
                    ],
                    pestana,
                );
                self.maq.dialogo = Some(d);
            }
            _ => {}
        }
    }
    pub(super) fn aceptar_tabla(&mut self, d: &Dialogo) -> Result<(), String> {
        let elige = |i: usize| match d.campos.get(i).map(|c| &c.1) {
            Some(Valor::Elige(k, _)) => *k,
            _ => 0,
        };
        let cab = matches!(d.campos.get(2).map(|c| &c.1), Some(Valor::Si(true)));
        let (col, desc) = (elige(0), elige(1) == 1);
        self.editar_word(|e, s| e.ordenar_tabla(s.1, col, desc, cab));
        Ok(())
    }

    /// A press on a column edge starts dragging it. `true` if it was one.
    pub(super) fn pulsar_columna(&mut self, x: f32, y: f32) -> bool {
        let pestana = self.pestana_maq();
        let Some(b) = self.vw_maq().and_then(|v| v.borde_columna(x, y)) else { return false };
        if self.preparar_word().is_err() {
            return false;
        }
        self.maq.columna = Some(Columna { pestana, b, x });
        self.arrastre = Arrastre::Maq;
        true
    }
    pub(in crate::interfaz) fn cursor_maq(&self) -> Cursor {
        if self.maq.columna.is_some() { Cursor::Ancho } else { Cursor::Mano }
    }
    pub(super) fn arrastrar_columna(&mut self, x: f32) -> bool {
        let Some(c) = &mut self.maq.columna else { return false };
        c.x = x;
        true
    }
    pub(super) fn soltar_columna(&mut self, x: f32) -> bool {
        let Some(c) = self.maq.columna.take() else { return false };
        if c.pestana != self.pestana_maq() {
            return true;
        }
        let x0 = c.b.caja[0] + c.b.bordes[c.b.k] * c.b.escala;
        let dx = (x - x0) / c.b.escala;
        if dx.abs() * c.b.escala < 2. {
            return true;
        }
        let w = nuevos_anchos(&c.b.bordes, c.b.k, dx);
        let p = c.b.p;
        self.editar_word(|e, s| {
            e.anchos_columnas(documento::edicion::Sitio { p, i: 0 }, &w)?;
            Ok(s)
        });
        true
    }
    pub(super) fn pintar_columna(&self, o: &mut Vec<Orden>, t: &Tema) {
        let Some(c) = &self.maq.columna else { return };
        let b = &c.b;
        let x0 = b.caja[0] + b.bordes[b.k] * b.escala;
        let w = nuevos_anchos(&b.bordes, b.k, (c.x - x0) / b.escala);
        let x = b.caja[0] + w[..b.k].iter().sum::<f32>() * b.escala;
        let (y0, y1) = (b.caja[1].max(self.contenido[1]), (b.caja[1] + b.caja[3]).min(self.contenido[1] + self.contenido[3]));
        if y1 > y0 {
            o.push(Orden::Linea { x0: x, y0, x1: x, y1, grosor: 1., color: t.acento, patron: dibujo::Patron::Rayas });
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn anchos_al_mover_un_borde() {
        let b = [0., 100., 200., 300.];
        assert_eq!(nuevos_anchos(&b, 1, 30.), [130., 70., 100.]);
        assert_eq!(nuevos_anchos(&b, 1, 500.), [186., 14., 100.]);
        assert_eq!(nuevos_anchos(&b, 3, -50.), [100., 100., 50.]);
        assert_eq!(nuevos_anchos(&b, 3, -500.), [100., 100., 14.]);
    }
}
