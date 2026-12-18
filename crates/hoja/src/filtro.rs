//! Autofilter: which values of each column are shown.
use crate::edicion::Editor;
use crate::{Eje, Hoja, Libro, Rango, MAX_COLS, MAX_FILAS};
use ooxml::arbol::{Arbol, Elem, Hijo};
use ooxml::xml::Nodo;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Criterio {
    /// Texts that are shown, in lower case. The empty one stands for blank cells.
    Valores(BTreeSet<String>),
    /// One or two conditions (standard filter, Excel's custom filter); `y` joins them with AND.
    Condiciones { y: bool, lista: Vec<Condicion> },
    /// The `n` largest or smallest values, or that percent of them.
    Mejores { arriba: bool, porcentaje: bool, n: f64 },
    /// Of another kind (by color, above average…): it is respected, but not changed here.
    Otro,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparar {
    Igual,
    Distinto,
    Menor,
    MenorIgual,
    Mayor,
    MayorIgual,
}
const OPERADORES: [(Comparar, &str); 6] = [
    (Comparar::Igual, "equal"),
    (Comparar::Distinto, "notEqual"),
    (Comparar::Menor, "lessThan"),
    (Comparar::MenorIgual, "lessThanOrEqual"),
    (Comparar::Mayor, "greaterThan"),
    (Comparar::MayorIgual, "greaterThanOrEqual"),
];
#[derive(Clone, Debug, PartialEq)]
pub struct Condicion {
    pub op: Comparar,
    /// As the file has it: numbers with a point; in texts `*` and `?` are wildcards and `~`
    /// escapes them, so «begins with» is `abc*` and «contains» is `*abc*`.
    pub valor: String,
}
impl Condicion {
    pub fn cumple(&self, texto: &str, num: Option<f64>) -> bool {
        use std::cmp::Ordering::*;
        let v = self.valor.trim();
        let orden = match (num, v.parse::<f64>().ok().filter(|x| x.is_finite())) {
            (Some(n), Some(x)) => n.partial_cmp(&x),
            // Numbers and texts never compare as less or greater.
            (Some(_), None) | (None, Some(_)) if !matches!(self.op, Comparar::Igual | Comparar::Distinto) => return false,
            _ if matches!(self.op, Comparar::Igual | Comparar::Distinto) => {
                let t: Vec<char> = texto.trim().to_lowercase().chars().collect();
                let p: Vec<char> = v.to_lowercase().chars().collect();
                let si = crate::evaluar::encaja(&t, &p);
                return si == (self.op == Comparar::Igual);
            }
            _ => Some(texto.trim().to_lowercase().cmp(&v.to_lowercase())),
        };
        let Some(o) = orden else { return false };
        match self.op {
            Comparar::Igual => o == Equal,
            Comparar::Distinto => o != Equal,
            Comparar::Menor => o == Less,
            Comparar::MenorIgual => o != Greater,
            Comparar::Mayor => o == Greater,
            Comparar::MayorIgual => o != Less,
        }
    }
}
/// A criterion ready to test rows: the threshold of a top/bottom filter is known.
enum Prueba<'a> {
    Valores(&'a BTreeSet<String>),
    Condiciones(bool, &'a [Condicion]),
    Umbral(bool, f64),
    /// Nothing passes: a top filter on a column without numbers.
    Nada,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Filtro {
    /// The first row is the header.
    pub rango: Rango,
    pub criterios: BTreeMap<u32, Criterio>,
}
/// Most distinct values offered.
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
                _ => match (k.hijo("customFilters"), k.hijo("top10")) {
                    (Some(f), _) if k.hijos.len() == 1 && (1..=2).contains(&f.hijos.len()) && f.hijos.iter().all(|x| x.es("customFilter")) => {
                        let lista: Option<Vec<Condicion>> = f
                            .hijos
                            .iter()
                            .map(|x| {
                                let op = x.atr("operator").unwrap_or("equal");
                                let op = OPERADORES.iter().find(|o| o.1 == op)?.0;
                                Some(Condicion { op, valor: x.atr("val").unwrap_or("").to_string() })
                            })
                            .collect();
                        match lista {
                            Some(lista) => Criterio::Condiciones { y: matches!(f.atr("and"), Some("1" | "true")), lista },
                            None => Criterio::Otro,
                        }
                    }
                    (_, Some(t)) if k.hijos.len() == 1 => match t.atr("val").and_then(|v| v.trim().parse::<f64>().ok()).filter(|n| *n > 0. && n.is_finite()) {
                        Some(n) => Criterio::Mejores { arriba: !matches!(t.atr("top"), Some("0" | "false")), porcentaje: matches!(t.atr("percent"), Some("1" | "true")), n },
                        None => Criterio::Otro,
                    },
                    _ => Criterio::Otro,
                },
            };
            criterios.insert(c, x);
        }
        Some(Filtro { rango, criterios })
    }
    /// Writes the filter into the sheet tree. Whatever is not understood is kept.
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
                Criterio::Condiciones { y, lista } => {
                    let mut x = a.nuevo(&format!("{pre}filterColumn"));
                    x.poner_atr("colId", &id);
                    let mut f = a.nuevo(&format!("{pre}customFilters"));
                    if *y && lista.len() > 1 {
                        f.poner_atr("and", "1");
                    }
                    for k in lista {
                        let mut z = a.nuevo(&format!("{pre}customFilter"));
                        if k.op != Comparar::Igual {
                            z.poner_atr("operator", OPERADORES.iter().find(|o| o.0 == k.op).map_or("equal", |o| o.1));
                        }
                        z.poner_atr("val", &k.valor);
                        f.hijos.push(Hijo::E(z));
                    }
                    x.hijos.push(Hijo::E(f));
                    e.hijos.push(Hijo::E(x));
                }
                Criterio::Mejores { arriba, porcentaje, n } => {
                    let mut x = a.nuevo(&format!("{pre}filterColumn"));
                    x.poner_atr("colId", &id);
                    let mut t = a.nuevo(&format!("{pre}top10"));
                    if !arriba {
                        t.poner_atr("top", "0");
                    }
                    if *porcentaje {
                        t.poner_atr("percent", "1");
                    }
                    t.poner_atr("val", &n.to_string());
                    x.hijos.push(Hijo::E(t));
                    e.hijos.push(Hijo::E(x));
                }
            }
        }
        e
    }
}

/// One line of a filter's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Opcion {
    pub texto: String,
    pub visible: bool,
}

impl crate::Hoja {
    /// Row hidden by the filter, not by hand.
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
    /// Values of a filter column that the other columns let through, sorted. And whether some are missing for being too many.
    pub fn opciones_filtro(&self, h: &Hoja, col: u32) -> (Vec<Opcion>, bool) {
        let Some(g) = &h.filtro else { return (vec![], false) };
        let otros = self.pruebas(h, g, Some(col));
        let propio = match g.criterios.get(&col) {
            Some(Criterio::Valores(v)) => Some(v),
            _ => None,
        };
        // First the numbers by value, then the texts and at the end the empty ones.
        let mut v: BTreeMap<(u8, i128, String), String> = BTreeMap::new();
        let mut vistos = std::collections::HashSet::new();
        let mut faltan = false;
        for f in g.rango.f0 + 1..=self.fin_filtro(h, g) {
            let t = self.texto_filtro(h, f, col);
            let k = clave(&t);
            if vistos.contains(&k) || !self.pasa(h, f, &otros) {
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
    /// The criteria of the filter but `salvo`'s, ready to test rows.
    fn pruebas<'a>(&self, h: &Hoja, g: &'a Filtro, salvo: Option<u32>) -> Vec<(u32, Prueba<'a>)> {
        let fin = self.fin_filtro(h, g);
        g.criterios
            .iter()
            .filter(|k| Some(*k.0) != salvo)
            .filter_map(|(c, k)| {
                let p = match k {
                    Criterio::Valores(v) => Prueba::Valores(v),
                    Criterio::Condiciones { y, lista } => Prueba::Condiciones(*y, lista),
                    Criterio::Mejores { arriba, porcentaje, n } => {
                        let mut v: Vec<f64> = (g.rango.f0 + 1..=fin).filter_map(|f| h.celda(f, *c).and_then(|x| self.numero(x))).collect();
                        if v.is_empty() {
                            Prueba::Nada
                        } else {
                            v.sort_unstable_by(|a, b| if *arriba { b.total_cmp(a) } else { a.total_cmp(b) });
                            let k = if *porcentaje { (v.len() as f64 * n / 100.).floor() } else { n.floor() };
                            Prueba::Umbral(*arriba, v[(k.max(1.) as usize).min(v.len()) - 1])
                        }
                    }
                    Criterio::Otro => return None,
                };
                Some((*c, p))
            })
            .collect()
    }
    fn pasa(&self, h: &Hoja, f: u32, pruebas: &[(u32, Prueba)]) -> bool {
        pruebas.iter().all(|(c, p)| match p {
            Prueba::Valores(v) => v.contains(&clave(&self.texto_filtro(h, f, *c))),
            Prueba::Condiciones(y, lista) => {
                let (t, n) = (self.texto_filtro(h, f, *c), h.celda(f, *c).and_then(|x| self.numero(x)));
                let mut v = lista.iter().map(|k| k.cumple(&t, n));
                if *y { v.all(|x| x) } else { v.any(|x| x) }
            }
            Prueba::Umbral(arriba, u) => h.celda(f, *c).and_then(|x| self.numero(x)).is_some_and(|n| if *arriba { n >= *u } else { n <= *u }),
            Prueba::Nada => false,
        })
    }
    /// Last filtered row: also whatever is added later right below.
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
    /// Puts the filter on a range with a header, or removes it.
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
    /// Shows only some values of a column, or all of them.
    pub fn filtrar_columna(&mut self, l: &mut Libro, i: usize, col: u32, ver: Option<Vec<String>>) -> Result<(), String> {
        self.filtrar_por(l, i, col, ver.map(|v| Criterio::Valores(v.iter().map(|t| clave(t)).collect())), None)
    }
    /// Filters a column by any criterion, or shows all of it. Without a filter yet, `nuevo`
    /// is the range that gets one, in the same step.
    pub fn filtrar_por(&mut self, l: &mut Libro, i: usize, col: u32, k: Option<Criterio>, nuevo: Option<Rango>) -> Result<(), String> {
        match &k {
            Some(Criterio::Condiciones { lista, .. }) if lista.is_empty() || lista.len() > 2 => return Err("Un filtro lleva una o dos condiciones".into()),
            Some(Criterio::Mejores { porcentaje, n, .. }) if !(*n >= 1. && *n <= if *porcentaje { 100. } else { 500. }) => {
                return Err(if *porcentaje { "El porcentaje va de 1 a 100" } else { "Son de 1 a 500 elementos" }.into());
            }
            Some(Criterio::Otro) => return Err("Ese filtro no se sabe aplicar".into()),
            _ => {}
        }
        if l.hojas[i].filtro.is_none() {
            if let Some(r) = nuevo {
                if r.f1 <= r.f0 || r.f1 >= MAX_FILAS || r.c1 >= MAX_COLS || col < r.c0 || col > r.c1 {
                    return Err("El filtro necesita una fila de títulos y datos debajo".into());
                }
            }
        }
        self.con_filtro(l, i, |g| {
            let mut g = g.or(nuevo.map(|rango| Filtro { rango, criterios: BTreeMap::new() })).ok_or("No hay ningún filtro")?;
            if col < g.rango.c0 || col > g.rango.c1 {
                return Err("Esa columna está fuera del filtro".into());
            }
            match k {
                Some(k) => g.criterios.insert(col, k),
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
        crate::proteccion::permitido(h, crate::proteccion::Permiso::Filtro)?;
        let viejo = h.filtro.clone();
        let mut nuevo = f(viejo.clone())?;
        if let Some(g) = &mut nuevo {
            g.rango.f1 = l.fin_filtro(h, g).max(g.rango.f1);
        }
        let Some(r) = nuevo.as_ref().or(viejo.as_ref()).map(|g| g.rango) else { return Ok(()) };
        if self.es_csv() {
            // A CSV does not store filters: only what is shown changes.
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
        let pruebas = nuevo.as_ref().map(|g| l.pruebas(h, g, None)).unwrap_or_default();
        let mut altos: Vec<(u32, u32, f32)> = vec![];
        for (x, y, t) in h.alto.lista() {
            altos.push((x, y.min(a), t));
            altos.push((x.max(b + 1), y, t));
        }
        let (mut previos, mut cambian) = (h.altos_previos.clone(), vec![]);
        for f in a..=b {
            let ver = l.pasa(h, f, &pruebas);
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
        // Subtotals do not count what is hidden.
        let mut que = vec![];
        for (j, h) in l.hojas.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                if h.formula(*f, *c as u32).is_some_and(|t| { let t = t.to_ascii_uppercase(); t.contains("SUBTOTAL(") || t.contains("AGGREGATE(") }) {
                    que.push((j, *f, *c as u32));
                }
            }
        }
        if !que.is_empty() {
            let g = self.tomar_grafo(l);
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
        // The other column only offers what is shown.
        assert_eq!(l.opciones_filtro(&l.hojas[0], 1).0.len(), 3);
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        let mut m = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        assert_eq!(vis(&m), vis(&l));
        assert_eq!(m.hojas[0].filtro, l.hojas[0].filtro);
        // When removing it in the reread file, the row gets back the height it had.
        let mut e2 = Editor::de_paquete(q).unwrap();
        e2.filtrar(&mut m, 0, None).unwrap();
        assert_eq!((vis(&m).len(), m.hojas[0].alto.tam(2)), (9, 50.));
        assert_eq!(m.visible(&m.hojas[0], 8, 1), "150");
        e.deshacer(&mut l, false);
        assert_eq!(vis(&l).len(), 9);
        assert!(l.hojas[0].filtro.is_some());
    }

    fn condicion(op: Comparar, v: &str) -> Condicion {
        Condicion { op, valor: v.into() }
    }

    #[test]
    fn condiciones_sueltas() {
        use Comparar::*;
        let c = |op, v: &str, t: &str, n: Option<f64>| condicion(op, v).cumple(t, n);
        assert!(c(Igual, "rojo", " Rojo ", None));
        assert!(c(Igual, "ro*", "Rosa", None) && !c(Igual, "ro*", "aro", None));
        assert!(c(Igual, "*sa", "Rosa", None) && c(Igual, "*o*", "Rosa", None) && c(Igual, "r?sa", "rosa", None));
        assert!(c(Distinto, "*o*", "azul", None) && !c(Distinto, "*o*", "rojo", None));
        assert!(c(Igual, "~*", "*", None) && !c(Igual, "~*", "a", None));
        assert!(c(Mayor, "10", "12", Some(12.)) && !c(Mayor, "10", "10", Some(10.)) && c(MayorIgual, "10", "10", Some(10.)));
        assert!(c(Menor, "1.5", "1", Some(1.)) && c(Igual, "1.5", "1,5", Some(1.5)));
        // Texts and numbers are never less or greater than each other.
        assert!(!c(Mayor, "10", "abc", None) && !c(Menor, "abc", "1", Some(1.)));
        assert!(c(Menor, "m", "casa", None) && !c(Menor, "m", "pera", None));
        // Empty: blank cells.
        assert!(c(Igual, "", "", None) && c(Distinto, "", "x", None));
    }

    #[test]
    fn por_condicion_y_los_mejores() {
        let mut q = nuevo::plantilla("H");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        let datos = [("Nombre", "Importe"), ("Ana", "50"), ("Berta", "10"), ("Carlos", "30"), ("Andrés", "40"), ("Beatriz", "20")];
        let v: Vec<(u32, u32, String)> = datos.iter().enumerate().flat_map(|(i, (a, b))| [(i as u32, 0, a.to_string()), (i as u32, 1, b.to_string())]).collect();
        e.escribir(&mut l, 0, v).unwrap();
        let vis = |l: &Libro| (1..6).filter(|f| l.hojas[0].alto.tam(*f) > 0.).collect::<Vec<u32>>();
        // A filter is put on and used in one step.
        let r = Rango { f0: 0, c0: 0, f1: 5, c1: 1 };
        let k = Criterio::Condiciones { y: false, lista: vec![condicion(Comparar::Igual, "a*"), condicion(Comparar::Igual, "*z")] };
        e.filtrar_por(&mut l, 0, 0, Some(k.clone()), Some(r)).unwrap();
        assert_eq!(vis(&l), [1, 4, 5]);
        let y = Criterio::Condiciones { y: true, lista: vec![condicion(Comparar::MayorIgual, "20"), condicion(Comparar::Menor, "50")] };
        e.filtrar_por(&mut l, 0, 1, Some(y.clone()), None).unwrap();
        assert_eq!(vis(&l), [4, 5]);
        // The values offered in the other column are only those left.
        assert_eq!(l.opciones_filtro(&l.hojas[0], 0).0.len(), 3);
        e.filtrar_columna(&mut l, 0, 0, None).unwrap();
        assert_eq!(vis(&l), [3, 4, 5]);
        let m = Criterio::Mejores { arriba: true, porcentaje: false, n: 2. };
        e.filtrar_por(&mut l, 0, 1, Some(m.clone()), None).unwrap();
        assert_eq!(vis(&l), [1, 4]);
        e.filtrar_por(&mut l, 0, 1, Some(Criterio::Mejores { arriba: false, porcentaje: true, n: 40. }), None).unwrap();
        assert_eq!(vis(&l), [2, 5]);
        assert!(e.filtrar_por(&mut l, 0, 1, Some(Criterio::Mejores { arriba: false, porcentaje: true, n: 140. }), None).is_err());
        // Saved and read again, the same.
        e.filtrar_por(&mut l, 0, 0, Some(k), None).unwrap();
        e.filtrar_por(&mut l, 0, 1, Some(m), None).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        let x = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert!(x.contains(r#"<customFilters><customFilter val="a*"/><customFilter val="*z"/></customFilters>"#), "{x}");
        assert!(x.contains(r#"<top10 val="2"/>"#), "{x}");
        let m = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        assert_eq!(m.hojas[0].filtro, l.hojas[0].filtro);
        assert_eq!(vis(&m), [1, 4]);
        let _ = y;
    }
}
