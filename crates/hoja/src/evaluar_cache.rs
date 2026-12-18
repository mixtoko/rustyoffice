//! Indexes of the ranges being searched, so that thousands of BUSCARV, COINCIDIR or
//! CONTAR.SI over the same table do not walk through all of it every time. They live for one
//! recalculation and are thrown away as soon as a cell of their range changes.
use super::*;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

type Caja = (u32, u32, u32, u32);
fn caja_de(r: &Rango) -> Caja {
    (r.f0, r.c0, r.f1, r.c1)
}

/// Value reduced to what matters for "is equal": texts without case and numbers with 15 digits.
#[derive(Hash, PartialEq, Eq, Clone, Debug)]
pub(super) enum Clave {
    Num(u64),
    Txt(String),
    Log(bool),
    Error(u8),
}
fn clave_num(x: f64) -> Clave {
    // Excel compares with 15 significant digits.
    let r: f64 = format!("{x:.14e}").parse().unwrap_or(x);
    Clave::Num(if r == 0. { 0 } else { r.to_bits() })
}
pub(super) fn clave(v: &Valor) -> Option<Clave> {
    Some(match v {
        Num(x) => clave_num(*x),
        Txt(t) => Clave::Txt(t.to_lowercase()),
        Log(b) => Clave::Log(*b),
        Error(e) => Clave::Error(*e),
        Vacio => return None,
    })
}

/// A row or column being searched.
pub(super) struct Lista {
    pub(super) v: Vec<Valor>,
    /// First and last position of each value.
    exacto: OnceCell<HashMap<Clave, (usize, usize)>>,
    /// Positions of the numbers and of the texts, and whether they are in ascending order.
    orden: OnceCell<[(Vec<usize>, bool); 2]>,
}
impl Lista {
    pub(super) fn exacto(&self, x: &Valor, ultimo: bool) -> Option<usize> {
        let m = self.exacto.get_or_init(|| {
            let mut m: HashMap<Clave, (usize, usize)> = HashMap::with_capacity(self.v.len());
            for (i, y) in self.v.iter().enumerate() {
                if let Some(k) = clave(y).filter(|_| !y.es_error()) {
                    m.entry(k).and_modify(|p| p.1 = i).or_insert((i, i));
                }
            }
            m
        });
        m.get(&clave(x)?).map(|p| if ultimo { p.1 } else { p.0 })
    }
    /// Approximate search (the largest one not above `x`) if those of its kind are in order.
    pub(super) fn aproximado(&self, x: &Valor) -> Option<Result<usize, u8>> {
        let k = match x {
            Num(_) => 0,
            Txt(_) => 1,
            _ => return None,
        };
        let o = self.orden.get_or_init(|| {
            let de = |f: &dyn Fn(&Valor) -> bool| {
                let p: Vec<usize> = (0..self.v.len()).filter(|i| f(&self.v[*i])).collect();
                let bien = p.windows(2).all(|w| comparar(&self.v[w[0]], &self.v[w[1]]) != Some(Ordering::Greater));
                (p, bien)
            };
            [de(&|v| matches!(v, Num(_))), de(&|v| matches!(v, Txt(_)))]
        });
        let (p, bien) = &o[k];
        if !bien {
            return None;
        }
        let n = p.partition_point(|i| comparar(&self.v[*i], x) != Some(Ordering::Greater));
        Some(n.checked_sub(1).map(|j| p[j]).ok_or(ND))
    }
}

/// What each possible value of an equality criterion matches: CONTAR.SI, SUMAR.SI…
#[derive(Default)]
pub(super) struct Grupo {
    pub(super) cuenta: u64,
    pub(super) valores: Vec<f64>,
    pub(super) error: Option<u8>,
}

/// Sheet and range of the criteria, and those of what is summed.
type LlaveGrupos = (usize, Caja, Option<(usize, Caja)>);

/// Indexes of one recalculation.
#[derive(Default)]
pub struct Cache {
    listas: RefCell<HashMap<(usize, Caja), Rc<Lista>>>,
    grupos: RefCell<HashMap<LlaveGrupos, Rc<HashMap<Clave, Grupo>>>>,
}
impl Cache {
    /// That cell has changed: whatever included it is no longer valid.
    pub fn invalidar(&self, (h, f, c): (usize, u32, u32)) {
        let dentro = |k: &Caja| (k.0..=k.2).contains(&f) && (k.1..=k.3).contains(&c);
        let mut l = self.listas.borrow_mut();
        if !l.is_empty() {
            l.retain(|k, _| !(k.0 == h && dentro(&k.1)));
        }
        let mut g = self.grupos.borrow_mut();
        if !g.is_empty() {
            g.retain(|k, _| !(k.0 == h && dentro(&k.1) || k.2.is_some_and(|s| s.0 == h && dentro(&s.1))));
        }
    }
}

impl<'a> Ctx<'a> {
    fn indice_de(&self, h: &Hoja) -> usize {
        self.libro.hojas.iter().position(|x| std::ptr::eq(&**x, h)).unwrap_or(usize::MAX)
    }
    /// The list of a range, kept for the following formulas.
    pub(super) fn lista_guardada(&self, h: &Hoja, r: Rango) -> Result<Rc<Lista>, u8> {
        let nueva = |v| Rc::new(Lista { v, exacto: OnceCell::new(), orden: OnceCell::new() });
        let Some(c) = self.cache else { return Ok(nueva(self.lista(h, r)?)) };
        let k = (self.indice_de(h), caja_de(&r));
        if let Some(l) = c.listas.borrow().get(&k) {
            self.gastar(1);
            return Ok(l.clone());
        }
        let l = nueva(self.lista(h, r)?);
        c.listas.borrow_mut().insert(k, l.clone());
        Ok(l)
    }
    /// Like `situar`, but with the indexes of the list.
    pub(super) fn situar_en(&self, x: &Valor, l: &Lista, modo: i32, comodines: bool, ultimo: bool) -> Result<usize, u8> {
        if let Error(e) = x {
            return Err(*e);
        }
        let x = if *x == Vacio { &Num(0.) } else { x };
        if self.cache.is_some() {
            let comodin = comodines && matches!(x, Txt(t) if t.contains(['*', '?', '~']));
            if modo == 0 && !comodin {
                self.gastar(1);
                return l.exacto(x, ultimo).ok_or(ND);
            }
            if modo > 0 && !ultimo {
                if let Some(r) = l.aproximado(x) {
                    self.gastar(1);
                    return r;
                }
            }
        }
        if ultimo {
            let mut v = l.v.clone();
            v.reverse();
            return self.situar(x, &v, modo, comodines).map(|i| l.v.len() - 1 - i);
        }
        self.situar(x, &l.v, modo, comodines)
    }
    /// CONTAR.SI, SUMAR.SI, PROMEDIO.SI, MAX.SI.CONJUNTO… with a single equality criterion.
    pub(super) fn condicional_rapido(&self, n: &str, que: Option<&Expr>, rango: &Expr, crit: &Criterio) -> Option<R> {
        let c = self.cache?;
        if !matches!(crit.op, "" | "=") || crit.val == Vacio || crit.patron.iter().any(|c| matches!(c, '*' | '?' | '~')) {
            return None;
        }
        let k = clave(&crit.val)?;
        let r = (|| {
            let (h, g) = self.rango(rango).ok_or(VALOR)??;
            let suma = match n {
                "COUNT" => None,
                _ => Some(self.rango(que.unwrap_or(rango)).ok_or(VALOR)??),
            };
            let llave = (self.indice_de(h), caja_de(&g), suma.map(|(h2, s)| (self.indice_de(h2), caja_de(&s))));
            let hecho = c.grupos.borrow().get(&llave).cloned();
            let grupos = match hecho {
                Some(x) => x,
                None => {
                    let mut m: HashMap<Clave, Grupo> = HashMap::new();
                    for (f, x) in h.en_rango(g) {
                        if !self.gastar(1) {
                            return Err(VALOR);
                        }
                        let v = valor(self.libro, h, x);
                        let mut claves = vec![];
                        if let Txt(t) = &v {
                            if let Some((y, _)) = entrada::numero(t, 0., false) {
                                claves.push(clave_num(y));
                            }
                        }
                        claves.extend(clave(&v));
                        for k in claves {
                            let e = m.entry(k).or_default();
                            e.cuenta += 1;
                            if let Some((h2, s)) = suma {
                                match valor_celda(self.libro, h2, s.f0.saturating_add(f - g.f0), s.c0.saturating_add(x.col as u32 - g.c0)) {
                                    Num(y) if e.error.is_none() => e.valores.push(y),
                                    Error(z) if e.error.is_none() => e.error = Some(z),
                                    _ => {}
                                }
                            }
                        }
                    }
                    let m = Rc::new(m);
                    c.grupos.borrow_mut().insert(llave, m.clone());
                    m
                }
            };
            self.gastar(1);
            let gr = grupos.get(&k);
            if n == "COUNT" {
                return Ok(Num(gr.map_or(0, |x| x.cuenta) as f64));
            }
            if let Some(e) = gr.and_then(|x| x.error) {
                return Err(e);
            }
            self.agregar(n, gr.map_or(&[][..], |x| &x.valores))
        })();
        Some(r)
    }
}
