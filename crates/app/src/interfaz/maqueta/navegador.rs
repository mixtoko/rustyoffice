//! Navigator (Ctrl+F5): headings, tables, images, comments and bookmarks of the body. It is
//! built once and then changed by blocks, as they are edited.
use super::*;
use crate::vista_word::CambiosNav;
use documento::edicion::{Entrada, TipoEntrada};
use std::collections::HashSet;

pub(super) struct Nav {
    pub desde: usize,
    entradas: Vec<Entrada>,
    /// Groups folded: headings, tables, objects, comments and bookmarks.
    plegado: [bool; 5],
    pestana: u64,
}
const GRUPOS: [&str; 5] = ["Títulos", "Tablas", "Imágenes y objetos", "Comentarios", "Marcadores"];

fn grupo(t: TipoEntrada) -> usize {
    match t {
        TipoEntrada::Titulo(_) => 0,
        TipoEntrada::Tabla => 1,
        TipoEntrada::Imagen => 2,
        TipoEntrada::Comentario => 3,
        TipoEntrada::Marcador => 4,
    }
}
enum Fila {
    Grupo(usize, usize),
    Entrada(usize),
}

impl App {
    pub(in crate::interfaz) fn alternar_nav(&mut self) {
        if self.maq.nav.take().is_some() {
            return;
        }
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        self.maq.nav = Some(Nav { desde: 0, entradas: vec![], plegado: [false, true, true, true, true], pestana: 0 });
    }
    /// Brings the list up to date with what changed since it was last drawn.
    fn al_dia_nav(&mut self) {
        let id = self.pestana_maq();
        let Some(mut n) = self.maq.nav.take() else { return };
        if let Some(v) = self.vw_maq() {
            let c = if n.pestana != id { CambiosNav::Todo } else { v.cambios_nav() };
            match c {
                CambiosNav::Ninguno => {}
                CambiosNav::Todo => n.entradas = v.con_ed(|e| e.esquema()).unwrap_or_default(),
                CambiosNav::Bloques(b) => {
                    for (s, k) in b {
                        if !Self::bloque_nav(v, &mut n.entradas, s, k) {
                            n.entradas = v.con_ed(|e| e.esquema()).unwrap_or_default();
                            break;
                        }
                    }
                }
            }
            n.pestana = id;
        }
        self.maq.nav = Some(n);
    }
    /// Changes the entries of one block. `false` if numbers after it change (rebuild).
    fn bloque_nav(v: &VistaWord, entradas: &mut Vec<Entrada>, s: usize, k: usize) -> bool {
        v.con_ed(|e| {
            let Some((ids, _)) = e.esquema_bloque(s, k, 0, 0) else { return false };
            let Some(primero) = ids.iter().find_map(|i| e.orden_de(*i)) else { return true };
            let ids: HashSet<u32> = ids.into_iter().collect();
            let a = entradas.partition_point(|x| x.orden < primero);
            let cuenta = |v: &[Entrada], t: TipoEntrada| v.iter().filter(|x| x.tipo == t).count();
            let (tablas, imagenes) = (cuenta(&entradas[..a], TipoEntrada::Tabla), cuenta(&entradas[..a], TipoEntrada::Imagen));
            let Some((_, nuevas)) = e.esquema_bloque(s, k, tablas, imagenes) else { return false };
            let viejas: Vec<Entrada> = entradas.iter().filter(|x| ids.contains(&x.sitio.p)).cloned().collect();
            if cuenta(&viejas, TipoEntrada::Tabla) != cuenta(&nuevas, TipoEntrada::Tabla) || cuenta(&viejas, TipoEntrada::Imagen) != cuenta(&nuevas, TipoEntrada::Imagen) {
                return false;
            }
            entradas.retain(|x| !ids.contains(&x.sitio.p));
            let a = entradas.partition_point(|x| x.orden < primero);
            entradas.splice(a..a, nuevas);
            true
        })
        .unwrap_or(false)
    }
    fn filas_nav(n: &Nav) -> Vec<Fila> {
        let mut v = vec![];
        for g in 0..GRUPOS.len() {
            let es: Vec<usize> = n.entradas.iter().enumerate().filter(|x| grupo(x.1.tipo) == g).map(|x| x.0).collect();
            if es.is_empty() {
                continue;
            }
            v.push(Fila::Grupo(g, es.len()));
            if !n.plegado[g] {
                v.extend(es.into_iter().map(Fila::Entrada));
            }
        }
        v
    }
    /// The heading the cursor is under.
    fn titulo_actual(&self, n: &Nav) -> Option<usize> {
        let Some(Vista::Word(v)) = self.vista() else { return None };
        let s = v.sitio_cursor()?;
        let o = v.con_ed(|e| e.orden_de(s.p)).flatten()?;
        let k = n.entradas.partition_point(|x| x.orden <= o);
        n.entradas[..k].iter().rposition(|x| matches!(x.tipo, TipoEntrada::Titulo(_)))
    }
    pub(in crate::interfaz) fn pintar_nav(&mut self, o: &mut Vec<Orden>, c: Caja, t: &Tema) {
        self.al_dia_nav();
        self.cabecera_panel(o, c, "Navegador", Am::Navegador, t);
        let Some(n) = self.maq.nav.take() else { return };
        let actual = self.titulo_actual(&n);
        let mut y = c[1] + 32.;
        o.push(Orden::Rect { x: c[0], y, w: c[2], h: 1. / self.e, color: t.linea });
        y += 4.;
        let filas = Self::filas_nav(&n);
        if filas.is_empty() {
            self.rotulo(o, "No hay títulos, tablas ni imágenes.", c[0] + 12., y + FILA / 2., 12., t.tenue, false);
        }
        let caben = ((c[1] + c[3] - y) / FILA).floor().max(1.) as usize;
        let desde = n.desde.min(filas.len().saturating_sub(caben));
        for f in filas.iter().skip(desde).take(caben) {
            let r = [c[0] + 2., y, c[2] - 4., FILA];
            let encima = dentro(r, self.raton.0, self.raton.1);
            match f {
                Fila::Grupo(g, k) => {
                    if encima {
                        o.push(Orden::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.encima });
                    }
                    let s = format!("{} {} ({k})", if n.plegado[*g] { "▸" } else { "▾" }, GRUPOS[*g]);
                    self.rotulo(o, &s, c[0] + 8., y + FILA / 2., 13., t.tenue, false);
                    self.zonas.push((r, Accion::Maq(Am::Plegar(*g as u8))));
                }
                Fila::Entrada(i) => {
                    let e = &n.entradas[*i];
                    let es = actual == Some(*i);
                    if es {
                        o.push(Orden::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.cabecera_activa });
                    } else if encima {
                        o.push(Orden::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.encima });
                    }
                    let sangria = match e.tipo {
                        TipoEntrada::Titulo(k) => 8. + 12. * k.min(6) as f32,
                        _ => 8.,
                    };
                    let botones = if es { 50. } else { 0. };
                    self.recortado(o, &e.texto, c[0] + 12. + sangria, y + FILA / 2., c[2] - 20. - sangria - botones, if matches!(e.tipo, TipoEntrada::Titulo(0)) { TAM } else { 13. }, t.texto);
                    self.zonas.push((r, Accion::Maq(Am::Ir(*i as u32))));
                    if es {
                        // Move the whole chapter.
                        let mut bx = c[0] + c[2] - 54.;
                        for (s, arriba) in [("▲", true), ("▼", false)] {
                            let b = [bx, y + 1., 24., FILA - 2.];
                            if dentro(b, self.raton.0, self.raton.1) {
                                o.push(Orden::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.linea });
                            }
                            self.rotulo(o, s, b[0] + 12., b[1] + b[3] / 2., 11., t.texto, true);
                            self.zonas.push((b, Accion::Maq(Am::Capitulo(arriba))));
                            bx += 26.;
                        }
                    }
                }
            }
            y += FILA;
        }
        self.maq.nav = Some(Nav { desde, ..n });
    }
    pub(in crate::interfaz) fn orden_nav(&mut self, a: Am) {
        match a {
            Am::Plegar(g) => {
                if let Some(p) = self.maq.nav.as_mut().and_then(|n| n.plegado.get_mut(g as usize)) {
                    *p = !*p;
                }
            }
            Am::Ir(i) => {
                let Some(s) = self.maq.nav.as_ref().and_then(|n| n.entradas.get(i as usize)).map(|e| e.sitio) else { return };
                if let Some(v) = self.vw_maq() {
                    v.ir_a(s);
                }
            }
            Am::Capitulo(arriba) => {
                let Some(n) = self.maq.nav.take() else { return };
                let t = self.titulo_actual(&n).map(|i| n.entradas[i].sitio);
                self.maq.nav = Some(n);
                let Some(t) = t else { return };
                self.editar_word(|e, s| e.mover_capitulo(s, t.p, if arriba { -1 } else { 1 }));
                // The cursor stays on the heading that moved.
                if let Some(v) = self.vw_maq() {
                    v.ir_a(t);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
impl App {
    pub(super) fn textos_nav(&self) -> Vec<String> {
        self.maq.nav.iter().flat_map(|n| &n.entradas).map(|e| e.texto.clone()).collect()
    }
}

