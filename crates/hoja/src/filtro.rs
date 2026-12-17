//! Filtro automático: qué valores se ven de cada columna.
use crate::edicion::Editor;
use crate::{Eje, Hoja, Libro, Rango, MAX_COLS, MAX_FILAS};
use ooxml::arbol::{Arbol, Elem, Hijo};
use ooxml::xml::Nodo;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Criterio {
    /// Textos que se ven, en minúsculas. El vacío vale por las celdas en blanco.
    Valores(BTreeSet<String>),
    /// De otra clase (por color, los diez mejores…): se respeta, pero aquí no se cambia.
    Otro,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Filtro {
    /// La primera fila es la cabecera.
    pub rango: Rango,
    pub criterios: BTreeMap<u32, Criterio>,
}
/// Valores distintos que se ofrecen como mucho.
pub const MAX_VALORES: usize = 10_000;

fn clave(s: &str) -> String {
    s.trim().to_lowercase()
}
impl Filtro {
    pub(crate) fn leer(n: &Nodo) -> Option<Filtro> {
        let rango = Rango::leer(n.atr("ref")?)?;
        let mut criterios = BTreeMap::new();
        for k in n.todos("filterColumn") {
            let Some(c) = k.num::<u32>("colId").map(|c| c.saturating_add(rango.c0)).filter(|c| *c <= rango.c1) else { continue };
            let x = match k.hijo("filters") {
                Some(f) if f.hijos.iter().all(|x| x.es("filter")) => {
                    let mut v: BTreeSet<String> = f.hijos.iter().filter_map(|x| x.atr("val")).map(clave).collect();
                    if matches!(f.atr("blank"), Some("1" | "true")) {
                        v.insert(String::new());
                    }
                    Criterio::Valores(v)
                }
                None if k.hijos.is_empty() => continue,
                _ => Criterio::Otro,
            };
            criterios.insert(c, x);
        }
        Some(Filtro { rango, criterios })
    }
    /// Lleva el filtro al árbol de la hoja. Lo que no se entiende se conserva.
    pub(crate) fn escribir(&self, a: &mut Arbol, pre: &str) -> Elem {
        let viejo = a.raiz.hijo("autoFilter").cloned();
        let mut e = a.nuevo(&format!("{pre}autoFilter"));
        e.poner_atr("ref", &self.rango.a1());
        for (c, k) in &self.criterios {
            let id = (c - self.rango.c0).to_string();
            match k {
                Criterio::Otro => {
                    let x = viejo.as_ref().and_then(|v| v.elems().find(|x| x.es("filterColumn") && x.atr("colId").as_deref() == Some(&id)).cloned());
                    e.hijos.extend(x.map(Hijo::E));
                }
                Criterio::Valores(v) => {
                    let mut x = a.nuevo(&format!("{pre}filterColumn"));
                    x.poner_atr("colId", &id);
                    let mut f = a.nuevo(&format!("{pre}filters"));
                    if v.contains("") {
                        f.poner_atr("blank", "1");
                    }
                    for t in v.iter().filter(|t| !t.is_empty()) {
                        let mut y = a.nuevo(&format!("{pre}filter"));
                        y.poner_atr("val", t);
                        f.hijos.push(Hijo::E(y));
                    }
                    x.hijos.push(Hijo::E(f));
                    e.hijos.push(Hijo::E(x));
                }
            }
        }
        e
    }
}

/// Una línea de la lista de un filtro.
#[derive(Clone, Debug, PartialEq)]
pub struct Opcion {
    pub texto: String,
    pub visible: bool,
}

impl crate::Hoja {
    /// Fila escondida por el filtro, no a mano.
    pub fn filtrada(&self, f: u32) -> bool {
        self.filtro.as_ref().is_some_and(|g| !g.criterios.is_empty() && f > g.rango.f0 && f <= g.rango.f1) && self.alto.tam(f) == 0.
    }
    pub fn hay_filtradas(&self, f0: u32, f1: u32) -> bool {
        let Some(g) = self.filtro.as_ref().filter(|g| !g.criterios.is_empty()) else { return false };
        (f0.max(g.rango.f0)..=f1.min(g.rango.f1)).any(|f| self.filtrada(f))
    }
}
impl Libro {
    fn texto_filtro(&self, h: &Hoja, f: u32, c: u32) -> String {
        self.visible(h, f, c)
    }
    /// Valores de una columna del filtro que dejan ver las demás, ordenados. Y si faltan por ser muchos.
    pub fn opciones_filtro(&self, h: &Hoja, col: u32) -> (Vec<Opcion>, bool) {
        let Some(g) = &h.filtro else { return (vec![], false) };
        let otros: Vec<(u32, &BTreeSet<String>)> = g.criterios.iter().filter(|k| *k.0 != col).filter_map(|(c, k)| if let Criterio::Valores(v) = k { Some((*c, v)) } else { None }).collect();
        let propio = match g.criterios.get(&col) {
            Some(Criterio::Valores(v)) => Some(v),
            _ => None,
        };
        // Primero los números por su valor, luego los textos y al final los vacíos.
        let mut v: BTreeMap<(u8, i128, String), String> = BTreeMap::new();
        let mut vistos = std::collections::HashSet::new();
        let mut faltan = false;
        for f in g.rango.f0 + 1..=self.fin_filtro(h, g) {
            let t = self.texto_filtro(h, f, col);
            let k = clave(&t);
            if vistos.contains(&k) || !otros.iter().all(|(c, v)| v.contains(&clave(&self.texto_filtro(h, f, *c)))) {
                continue;
            }
            if vistos.len() >= MAX_VALORES {
                faltan = true;
                break;
            }
            vistos.insert(k.clone());
            let n = h.celda(f, col).and_then(|c| self.numero(c));
            let orden = match n {
                _ if k.is_empty() => 2,
                Some(_) => 0,
                None => 1,
            };
            v.insert((orden, n.map_or(0, |n| (n * 1e6) as i128), k), t.trim().to_string());
        }
        (v.into_iter().map(|((_, _, k), t)| Opcion { visible: propio.is_none_or(|p| p.contains(&k)), texto: t }).collect(), faltan)
    }
    /// Última fila filtrada: también lo añadido después justo debajo.
    fn fin_filtro(&self, h: &Hoja, g: &Filtro) -> u32 {
        let mut f = g.rango.f1.min(h.usadas.0.saturating_sub(1)).max(g.rango.f0);
        if f == g.rango.f1 {
            while f + 1 < h.usadas.0 && h.fila(f + 1).iter().any(|c| c.tipo != crate::Tipo::Vacia && c.col as u32 >= g.rango.c0 && c.col as u32 <= g.rango.c1) {
                f += 1;
            }
        }
        f
    }
}

impl Editor {
    /// Pone el filtro en un rango con cabecera, o lo quita.
    pub fn filtrar(&mut self, l: &mut Libro, i: usize, r: Option<Rango>) -> Result<(), String> {
        if let Some(r) = r {
            if r.f1 <= r.f0 || r.f1 >= MAX_FILAS || r.c1 >= MAX_COLS {
                return Err("El filtro necesita una fila de títulos y datos debajo".into());
            }
            if l.hojas[i].tablas.iter().any(|t| t.rango.f0 <= r.f1 && t.rango.f1 >= r.f0 && t.rango.c0 <= r.c1 && t.rango.c1 >= r.c0) {
                return Err("El filtro de una tabla todavía no se puede cambiar aquí".into());
            }
        }
        self.con_filtro(l, i, |_| Ok(r.map(|rango| Filtro { rango, criterios: BTreeMap::new() })))
    }
    /// Deja ver solo unos valores de una columna, o todos.
    pub fn filtrar_columna(&mut self, l: &mut Libro, i: usize, col: u32, ver: Option<Vec<String>>) -> Result<(), String> {
        self.con_filtro(l, i, |g| {
            let mut g = g.ok_or("No hay ningún filtro")?;
            match ver {
                Some(v) => g.criterios.insert(col, Criterio::Valores(v.iter().map(|t| clave(t)).collect())),
                None => g.criterios.remove(&col),
            };
            if g.criterios.values().any(|k| *k == Criterio::Otro) {
                return Err("Hay otra columna con un filtro especial (por color, por condición…) que aquí no se sabe aplicar".into());
            }
            Ok(Some(g))
        })
    }
    fn con_filtro(&mut self, l: &mut Libro, i: usize, f: impl FnOnce(Option<Filtro>) -> Result<Option<Filtro>, String>) -> Result<(), String> {
        let h = &l.hojas[i];
        if h.protegida {
            return Err("La hoja está protegida".into());
        }
        let viejo = h.filtro.clone();
        let mut nuevo = f(viejo.clone())?;
        if let Some(g) = &mut nuevo {
            g.rango.f1 = l.fin_filtro(h, g).max(g.rango.f1);
        }
        let Some(r) = nuevo.as_ref().or(viejo.as_ref()).map(|g| g.rango) else { return Ok(()) };
        if self.es_csv() {
            // Un CSV no guarda filtros: solo cambia lo que se ve.
            self.aplicar_filtro(l, i, nuevo, r);
            return Ok(());
        }
        self.entero(l, (i, Rango { f1: r.f0, ..r }), |s, l| {
            s.aplicar_filtro(l, i, nuevo, r);
            Ok(())
        })
    }
    fn aplicar_filtro(&mut self, l: &mut Libro, i: usize, nuevo: Option<Filtro>, r: Rango) {
        let h = &l.hojas[i];
        let (a, b) = (r.f0 + 1, r.f1.min(h.usadas.0.max(r.f0 + 1)));
        let criterios: Vec<(u32, &BTreeSet<String>)> = nuevo.iter().flat_map(|g| &g.criterios).filter_map(|(c, k)| if let Criterio::Valores(v) = k { Some((*c, v)) } else { None }).collect();
        let mut altos: Vec<(u32, u32, f32)> = vec![];
        for (x, y, t) in h.alto.lista() {
            altos.push((x, y.min(a), t));
            altos.push((x.max(b + 1), y, t));
        }
        let (mut previos, mut cambian) = (h.altos_previos.clone(), vec![]);
        for f in a..=b {
            let ver = criterios.iter().all(|(c, v)| v.contains(&clave(&l.texto_filtro(h, f, *c))));
            let t = h.alto.tam(f) as f32;
            let n = match (ver, t == 0.) {
                (false, true) | (true, false) => t,
                (false, false) => {
                    previos.insert(f, t);
                    0.
                }
                (true, true) => previos.remove(&f).unwrap_or(h.alto.defecto as f32),
            };
            if n != t {
                cambian.push((f, n));
            }
            if n != h.alto.defecto as f32 {
                altos.push((f, f + 1, n));
            }
        }
        altos.retain(|t| t.0 < t.1);
        let alto = Eje::nuevo(h.alto.defecto, altos);
        let h = Arc::make_mut(&mut l.hojas[i]);
        (h.alto, h.altos_previos, h.filtro) = (alto, previos, nuevo);
        self.k[i].filtro = true;
        for (f, t) in cambian {
            self.k[i].filas.entry(f).or_default().0 = Some((t, h.altos_fijos.binary_search(&f).is_ok()));
        }
        // Los subtotales no cuentan lo escondido.
        let mut que = vec![];
        for (j, h) in l.hojas.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                if h.formula(*f, *c as u32).is_some_and(|t| { let t = t.to_ascii_uppercase(); t.contains("SUBTOTAL(") || t.contains("AGGREGATE(") }) {
                    que.push((j, *f, *c as u32));
                }
            }
        }
        if !que.is_empty() {
            let g = self.grafo.take().unwrap_or_else(|| crate::recalculo::Grafo::nuevo(l));
            que.extend(g.afectadas(l, &que));
            que.sort_unstable();
            que.dedup();
            self.recalcular(l, &que, &mut vec![]);
            self.grafo = Some(g);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::nuevo;

    #[test]
    fn filtra_guarda_y_deshace() {
        let mut q = nuevo::plantilla("H");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        let datos = ["Tipo", "Rojo", "azul", "rojo", "", "Verde"];
        let mut v: Vec<(u32, u32, String)> = datos.iter().enumerate().map(|(i, t)| (i as u32, 0, t.to_string())).collect();
        v.push((0, 1, "N".into()));
        v.extend((1..6).map(|i| (i, 1, (i * 10).to_string())));
        v.push((8, 1, "=SUBTOTALES(9;B2:B6)".into()));
        e.escribir(&mut l, 0, v).unwrap();
        e.alto(&mut l, 0, 2, 2, 50.).unwrap();
        e.filtrar(&mut l, 0, Some(Rango { f0: 0, c0: 0, f1: 5, c1: 1 })).unwrap();
        let o: Vec<String> = l.opciones_filtro(&l.hojas[0], 0).0.into_iter().map(|o| o.texto).collect();
        assert_eq!(o, ["azul", "Rojo", "Verde", ""]);
        e.filtrar_columna(&mut l, 0, 0, Some(vec!["Rojo".into(), "".into()])).unwrap();
        let vis = |l: &Libro| (0..9).filter(|f| l.hojas[0].alto.tam(*f) > 0.).collect::<Vec<u32>>();
        assert_eq!(vis(&l), [0, 1, 3, 4, 6, 7, 8]);
        assert_eq!(l.visible(&l.hojas[0], 8, 1), "80");
        // La otra columna solo ofrece lo que se ve.
        assert_eq!(l.opciones_filtro(&l.hojas[0], 1).0.len(), 3);
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        let mut m = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        assert_eq!(vis(&m), vis(&l));
        assert_eq!(m.hojas[0].filtro, l.hojas[0].filtro);
        // Al quitarlo en el archivo releído vuelve el alto que tenía la fila.
        let mut e2 = Editor::de_paquete(q).unwrap();
        e2.filtrar(&mut m, 0, None).unwrap();
        assert_eq!((vis(&m).len(), m.hojas[0].alto.tam(2)), (9, 50.));
        assert_eq!(m.visible(&m.hojas[0], 8, 1), "150");
        e.deshacer(&mut l, false);
        assert_eq!(vis(&l).len(), 9);
        assert!(l.hojas[0].filtro.is_some());
    }
}
