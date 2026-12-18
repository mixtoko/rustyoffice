//! Qué fórmulas hay que volver a calcular tras un cambio, y en qué orden.
use crate::analizar::{caja, compilar, compilar_matriz, dependencias, Deps, Esq, Expr};
use crate::evaluar::{Ctx, Valor};
use crate::{Celda, Formula, Hoja, Libro, Rango, Tipo};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Hoja, fila y columna.
pub type Pos = (usize, u32, u32);

/// Celdas por columna, para saber rápido si hay alguna dentro de un rango.
#[derive(Default, Debug)]
struct Mapa(BTreeMap<u32, BTreeSet<u32>>);
#[derive(Default, Debug)]
pub struct Mapas(Vec<Mapa>);
impl Mapas {
    fn meter(&mut self, (h, f, c): Pos) {
        if self.0.len() <= h {
            self.0.resize_with(h + 1, Default::default);
        }
        self.0[h].0.entry(c).or_default().insert(f);
    }
    fn quitar(&mut self, (h, f, c): Pos) {
        let Some(m) = self.0.get_mut(h) else { return };
        if let Some(s) = m.0.get_mut(&c) {
            s.remove(&f);
            if s.is_empty() {
                m.0.remove(&c);
            }
        }
    }
    pub(crate) fn alguna(&self, h: usize, g: &Rango) -> Option<(u32, u32)> {
        self.0.get(h)?.0.range(g.c0..=g.c1).find_map(|(c, s)| s.range(g.f0..=g.f1).next().map(|f| (*f, *c)))
    }
}

fn mover(e: &Esq, df: i64, dc: i64) -> Esq {
    let m = |x: u32, d: i64, fijo: bool, max: u32| if fijo { x } else { (x as i64 + d).clamp(0, max as i64 - 1) as u32 };
    (m(e.0, dc, e.1, crate::MAX_COLS), e.1, m(e.2, df, e.3, crate::MAX_FILAS), e.3)
}

/// Calcula dependencias sin repetir el análisis de las fórmulas compartidas.
#[derive(Default)]
struct Lector {
    plantillas: HashMap<(usize, u32), Option<Deps>>,
}
impl Lector {
    fn leer(&mut self, l: &Libro, (h, f, c): Pos) -> (Vec<(usize, Rango)>, bool) {
        let hoja = &l.hojas[h];
        let k = hoja.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        let de = |d: &Deps, df: i64, dc: i64| (d.rangos.iter().map(|(h, a, b)| (*h, caja(&mover(a, df, dc), &mover(b, df, dc)))).collect(), d.siempre);
        if let Ok(Formula::Compartida(si)) = k.map(|k| &hoja.formulas[k].2) {
            if let Some((bf, bc, t)) = hoja.bases.get(si) {
                let p = self.plantillas.entry((h, *si)).or_insert_with(|| {
                    let mut d = Deps::default();
                    dependencias(l, h, (*bf, *bc as u32), t, 0, &mut d);
                    (!d.fila).then_some(d)
                });
                if let Some(d) = p {
                    return de(d, f as i64 - *bf as i64, c as i64 - *bc as i64);
                }
            }
        }
        let mut d = Deps::default();
        if let Some(t) = hoja.formula(f, c) {
            dependencias(l, h, (f, c), &t, 0, &mut d);
        }
        de(&d, 0, 0)
    }
}

/// Celda antes de un cambio, para deshacer.
#[derive(Clone, Debug)]
pub struct Foto {
    pub pos: Pos,
    pub(crate) celda: Option<Celda>,
    pub(crate) formula: Option<Formula>,
    pub(crate) sin_valor: bool,
}

impl Hoja {
    pub(crate) fn foto(&self, pos: Pos) -> Foto {
        let (_, f, c) = pos;
        let k = self.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        Foto { pos, celda: self.celda(f, c).copied(), formula: k.ok().map(|k| self.formulas[k].2.clone()), sin_valor: self.sin_valor.contains(&(f, c)) }
    }
    pub(crate) fn celda_mut(&mut self, f: u32, c: u32) -> Option<&mut Celda> {
        let i = self.filas.binary_search_by_key(&f, |x| x.num).ok()?;
        let fin = self.filas.get(i + 1).map_or(self.celdas.len(), |x| x.ini as usize);
        let ini = self.filas[i].ini as usize;
        let k = self.celdas[ini..fin].binary_search_by_key(&c, |x| x.col as u32).ok()?;
        Some(&mut self.celdas[ini + k])
    }
    pub(crate) fn guardar_texto(&mut self, t: &str) -> u64 {
        let a = self.textos.len();
        self.textos.push_str(t);
        (a as u64) << 24 | (t.len() as u64).min(0xFF_FFFF)
    }
    pub(crate) fn poner_valor(&mut self, f: u32, c: u32, v: Valor) {
        let (tipo, dato) = match v {
            Valor::Num(n) => (Tipo::Num, n.to_bits()),
            Valor::Vacio => (Tipo::Num, 0f64.to_bits()),
            Valor::Log(b) => (Tipo::Logico, b as u64),
            Valor::Error(e) => (Tipo::Error, e as u64),
            Valor::Txt(t) => (Tipo::Propio, self.guardar_texto(&t)),
        };
        if let Some(x) = self.celda_mut(f, c) {
            (x.tipo, x.dato) = (tipo, dato);
        }
        self.sin_valor.remove(&(f, c));
    }
}

/// Calcula las fórmulas dadas, cada una después de las que necesita. Las que no se saben
/// calcular se quedan enseñando la fórmula. Devuelve cómo estaban las que cambian.
pub fn completar(l: &mut Libro, que: &[Pos]) -> Vec<Foto> {
    /// Celdas leídas y texto nuevo, para todo el cálculo.
    const MAX_TRABAJO: u64 = 200_000_000;
    const MAX_NUEVO: usize = 64 << 20;
    // `malas` son las que no se pueden calcular; lo que dependa de ellas, tampoco.
    let (mut pend, mut malas) = (Mapas::default(), Mapas::default());
    let mut fotos = vec![];
    let mut lector = Lector::default();
    let mut escrito = 0;
    struct Nodo {
        e: Option<Expr>,
        refs: Vec<(usize, Rango)>,
        /// Fórmula matricial: las celdas que llena.
        matriz: Option<Rango>,
    }
    let mut nodos: BTreeMap<Pos, Nodo> = BTreeMap::new();
    // Celdas de una fórmula matricial que no son la primera: se espera a esa.
    let mut anclas: HashMap<Pos, Pos> = HashMap::new();
    for p in que {
        let h = &l.hojas[p.0];
        let t = if escrito > MAX_NUEVO { None } else { h.formula(p.1, p.2) };
        escrito += t.as_ref().map_or(0, |t| t.len());
        let matriz = h.matrices.iter().find(|g| (g.f0, g.c0) == (p.1, p.2)).copied();
        let grande = matriz.is_some_and(|g| (g.f1 - g.f0 + 1) as u64 * (g.c1 - g.c0 + 1) as u64 > MAX_MATRIZ);
        for (f, c) in matriz.filter(|_| !grande).iter().flat_map(|g| celdas(*g)).skip(1) {
            anclas.insert((p.0, f, c), *p);
            pend.meter((p.0, f, c));
        }
        let refs = lector.leer(l, *p).0;
        let e = t.filter(|_| !grande).and_then(|t| if matriz.is_some() { compilar_matriz(&t) } else { compilar(&t) });
        nodos.insert(*p, Nodo { e, refs, matriz });
        pend.meter(*p);
    }
    drop(lector);
    for (i, h) in l.hojas.iter().enumerate() {
        for (f, c) in &h.sin_valor {
            if !nodos.contains_key(&(i, *f, *c)) {
                malas.meter((i, *f, *c));
            }
        }
    }
    let mut trabajo = 0;
    let mut nuevo = 0;
    let cache = crate::evaluar::Cache::default();
    let orden: Vec<Pos> = nodos.keys().copied().collect();
    let mut en_pila: HashSet<Pos> = HashSet::new();
    for inicio in orden {
        let mut pila = vec![inicio];
        while let Some(&p) = pila.last() {
            let Some(n) = nodos.get(&p) else {
                pila.pop();
                continue;
            };
            en_pila.insert(p);
            trabajo += n.refs.len() as u64;
            let mut mala = n.e.is_none() || trabajo > MAX_TRABAJO || nuevo > MAX_NUEVO || n.refs.iter().any(|(h, g)| malas.alguna(*h, g).is_some());
            if !mala {
                if let Some(k) = n.refs.iter().find_map(|(h, g)| pend.alguna(*h, g).map(|x| (*h, x.0, x.1))) {
                    let k = anclas.get(&k).copied().unwrap_or(k);
                    if !en_pila.contains(&k) {
                        pila.push(k);
                        continue;
                    }
                    // Referencia circular.
                    mala = true;
                }
            }
            let mut res = None;
            let g = n.matriz.unwrap_or(Rango::una(p.1, p.2));
            if let Some(e) = n.e.as_ref().filter(|_| !mala) {
                let mut x = Ctx::nuevo(l, &l.hojas[p.0], (p.1, p.2), (p.1, p.2));
                x.pendientes = Some(&pend);
                x.cache = Some(&cache);
                x.matricial = n.matriz.is_some();
                res = if n.matriz.is_some() { x.calcular_matriz(e, (g.f1 - g.f0 + 1) as usize, (g.c1 - g.c0 + 1) as usize) } else { x.calcular(e).map(|v| vec![v]) };
                trabajo += x.cuenta.celdas.get();
                if let Some(k) = x.cuenta.falta.get().map(|k| anclas.get(&k).copied().unwrap_or(k)).filter(|k| !en_pila.contains(k)) {
                    pila.push(k);
                    continue;
                }
            }
            pila.pop();
            en_pila.remove(&p);
            nodos.remove(&p);
            for (f, c) in celdas(g) {
                pend.quitar((p.0, f, c));
                cache.invalidar((p.0, f, c));
            }
            match res {
                Some(v) => {
                    for ((f, c), v) in celdas(g).zip(v) {
                        let h = &l.hojas[p.0];
                        let igual = !h.sin_valor.contains(&(f, c)) && crate::evaluar::valor_celda(l, h, f, c) == if v == Valor::Vacio { Valor::Num(0.) } else { v.clone() };
                        if !igual {
                            if let Valor::Txt(t) = &v {
                                nuevo += t.len();
                            }
                            fotos.push(h.foto((p.0, f, c)));
                            Arc::make_mut(&mut l.hojas[p.0]).poner_valor(f, c, v);
                        }
                    }
                }
                None => {
                    for (f, c) in celdas(g) {
                        malas.meter((p.0, f, c));
                    }
                    fotos.extend(sin_resultado(l, p));
                }
            }
        }
    }
    fotos
}

/// Celdas de una fórmula matricial que se calculan; más grandes se quedan con lo guardado.
const MAX_MATRIZ: u64 = 100_000;
fn celdas(g: Rango) -> impl Iterator<Item = (u32, u32)> {
    (g.f0..=g.f1).flat_map(move |f| (g.c0..=g.c1).map(move |c| (f, c)))
}

/// Deja la celda enseñando su fórmula.
fn sin_resultado(l: &mut Libro, p: Pos) -> Vec<Foto> {
    let h = &l.hojas[p.0];
    if h.sin_valor.contains(&(p.1, p.2)) {
        return vec![];
    }
    let mut v = vec![h.foto(p)];
    let t = format!("={}", h.formula(p.1, p.2).map(|t| crate::funciones::a_espanol(&t)).unwrap_or_default());
    let g = h.matrices.iter().find(|g| (g.f0, g.c0) == (p.1, p.2)).copied();
    let otras: Vec<(u32, u32)> = g.map(|g| h.en_rango(g).map(|(f, c)| (f, c.col as u32)).filter(|q| *q != (p.1, p.2)).collect()).unwrap_or_default();
    v.extend(otras.iter().map(|q| h.foto((p.0, q.0, q.1))));
    let h = Arc::make_mut(&mut l.hojas[p.0]);
    let d = h.guardar_texto(&t);
    if let Some(x) = h.celda_mut(p.1, p.2) {
        (x.tipo, x.dato) = (Tipo::Propio, d);
    }
    h.sin_valor.insert((p.1, p.2));
    // El resto de una fórmula matricial tampoco tiene ya un valor de fiar.
    for q in otras {
        if let Some(x) = h.celda_mut(q.0, q.1) {
            (x.tipo, x.dato) = (Tipo::Vacia, 0);
        }
    }
    v
}

/// Quién depende de quién. Se construye con la primera edición.
#[derive(Default)]
pub struct Grafo {
    nodos: Vec<(Pos, bool)>,
    de: HashMap<Pos, u32>,
    sueltas: HashMap<Pos, Vec<u32>>,
    grandes: Vec<HashMap<(u32, u32, u32, u32), Vec<u32>>>,
    siempre: Vec<u32>,
}
const SUELTAS: u64 = 12;

impl Grafo {
    pub fn nuevo(l: &Libro) -> Grafo {
        let mut g = Grafo::default();
        let mut lector = Lector::default();
        for (i, h) in l.hojas.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                g.meter(l, (i, *f, *c as u32), &mut lector);
            }
        }
        g
    }
    fn meter(&mut self, l: &Libro, p: Pos, lector: &mut Lector) {
        let (v, siempre) = lector.leer(l, p);
        let n = self.nodos.len() as u32;
        self.nodos.push((p, true));
        self.de.insert(p, n);
        if siempre {
            self.siempre.push(n);
        }
        for (h, r) in v {
            if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 <= SUELTAS {
                for f in r.f0..=r.f1 {
                    for c in r.c0..=r.c1 {
                        self.sueltas.entry((h, f, c)).or_default().push(n);
                    }
                }
            } else {
                if self.grandes.len() <= h {
                    self.grandes.resize_with(h + 1, Default::default);
                }
                self.grandes[h].entry((r.f0, r.c0, r.f1, r.c1)).or_default().push(n);
            }
        }
    }
    /// La fórmula de esa celda ha cambiado, o ya no está.
    pub fn cambiar(&mut self, l: &Libro, p: Pos) {
        if let Some(n) = self.de.remove(&p) {
            self.nodos[n as usize].1 = false;
        }
        if l.hojas[p.0].celda(p.1, p.2).is_some_and(|c| c.formula) {
            self.meter(l, p, &mut Lector::default());
        }
    }
    /// Fórmulas que dependen, de forma directa o no, de esas celdas.
    pub fn afectadas(&self, l: &Libro, cambios: &[Pos]) -> Vec<Pos> {
        let mut vistos = vec![false; self.nodos.len()];
        let mut r = vec![];
        let mut pila: Vec<Pos> = cambios.to_vec();
        let mut grandes: Vec<Vec<(Rango, &Vec<u32>)>> =
            self.grandes.iter().map(|m| m.iter().map(|(k, v)| (Rango { f0: k.0, c0: k.1, f1: k.2, c1: k.3 }, v)).collect()).collect();
        let mut marcar = |n: u32, pila: &mut Vec<Pos>| {
            if !std::mem::replace(&mut vistos[n as usize], true) && self.nodos[n as usize].1 {
                let p = self.nodos[n as usize].0;
                r.push(p);
                pila.push(p);
                // Lo que cambia en una fórmula matricial son todas sus celdas.
                for g in l.hojas[p.0].matrices.iter().filter(|g| (g.f0, g.c0) == (p.1, p.2)) {
                    for (f, c) in (g.f0..=g.f1).flat_map(|f| (g.c0..=g.c1).map(move |c| (f, c))).take(100_000).skip(1) {
                        pila.push((p.0, f, c));
                    }
                }
            }
        };
        if !cambios.is_empty() {
            self.siempre.iter().for_each(|n| marcar(*n, &mut pila));
        }
        while let Some(p) = pila.pop() {
            if let Some(v) = self.sueltas.get(&p) {
                v.iter().for_each(|n| marcar(*n, &mut pila));
            }
            if let Some(g) = grandes.get_mut(p.0) {
                let mut i = 0;
                while i < g.len() {
                    if g[i].0.contiene(p.1, p.2) {
                        // Avisado una vez, no hace falta volver a mirarlo.
                        let (_, v) = g.swap_remove(i);
                        v.iter().for_each(|n| marcar(*n, &mut pila));
                    } else {
                        i += 1;
                    }
                }
            }
        }
        r
    }
}
