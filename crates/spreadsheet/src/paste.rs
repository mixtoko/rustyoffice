//! Paste special: only values, formats or formulas, transposed or operating with what is there.
use crate::edicion::{Contenido, Copiado, Editor, R, MAX_CELDAS};
use crate::evaluar::{Valor, DIV0, NUM};
use crate::{funciones, Libro, Rango, Tipo, MAX_COLS, MAX_FILAS};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Pegar {
    #[default]
    Todo,
    Valores,
    Formatos,
    /// Formulas and values, without formats.
    Formulas,
    /// Values with their format.
    ValoresFormatos,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Operacion {
    #[default]
    Ninguna,
    Sumar,
    Restar,
    Multiplicar,
    Dividir,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Especial {
    pub que: Pegar,
    pub operacion: Operacion,
    pub transponer: bool,
    /// Empty cells of what was copied do not erase what is underneath.
    pub saltar_vacias: bool,
}

fn operar(op: Operacion, a: f64, b: f64) -> Valor {
    let r = match op {
        Operacion::Sumar => a + b,
        Operacion::Restar => a - b,
        Operacion::Multiplicar => a * b,
        Operacion::Dividir if b == 0. => return Valor::Error(DIV0),
        Operacion::Dividir => a / b,
        Operacion::Ninguna => b,
    };
    if r.is_finite() { Valor::Num(r) } else { Valor::Error(NUM) }
}
fn signo(op: Operacion) -> &'static str {
    match op {
        Operacion::Sumar => "+",
        Operacion::Restar => "-",
        Operacion::Multiplicar => "*",
        _ => "/",
    }
}

/// Formula of cell `de` carried to `a` when transposing block `o`, which starts at `ini`:
/// whatever points inside the block is transposed with it; the rest moves as when copying.
fn trasponer(t: &str, o: Rango, ini: (u32, u32), de: (u32, u32), a: (u32, u32)) -> String {
    use crate::funciones::{fichas, ref_a1, Ficha};
    let v = fichas(t);
    let (df, dc) = (a.0 as i64 - de.0 as i64, a.1 as i64 - de.1 as i64);
    let mut s = String::with_capacity(t.len() + 8);
    for (i, x) in v.iter().enumerate() {
        let Ficha::Ident(t) = x else {
            match x {
                Ficha::Cadena(t) | Ficha::Num(t) | Ficha::Error(t) | Ficha::Op(t) => s.push_str(t),
                Ficha::Ident(_) => {}
            }
            continue;
        };
        let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
        // Those on another sheet are not transposed.
        let otra = i > 0 && matches!(&v[i - 1], Ficha::Ident(p) if p.ends_with('!'));
        let Some((c, cf, f, ff)) = ref_a1(t).filter(|_| !func) else {
            s.push_str(t);
            continue;
        };
        let (nf, nc) = if !cf && !ff && !otra && o.contiene(f, c) {
            (ini.0 as i64 + (c - o.c0) as i64, ini.1 as i64 + (f - o.f0) as i64)
        } else {
            (if ff { f as i64 } else { f as i64 + df }, if cf { c as i64 } else { c as i64 + dc })
        };
        if !(0..MAX_FILAS as i64).contains(&nf) || !(0..MAX_COLS as i64).contains(&nc) {
            s.push_str("#REF!");
            continue;
        }
        s.push_str(&format!("{}{}{}{}", if cf { "$" } else { "" }, crate::letras(nc as u32), if ff { "$" } else { "" }, nf + 1));
    }
    s
}

impl Editor {
    pub fn pegar_especial(&mut self, l: &mut Libro, i: usize, en: Rango, que: &Copiado, p: Especial) -> R<Rango> {
        if que.cortar {
            return Err("Lo cortado solo se pega entero: cópialo para el pegado especial".into());
        }
        if l.hojas.is_empty() {
            return Err("No hay hojas".into());
        }
        let o = que.rango;
        let h = &l.hojas[que.hoja.min(l.hojas.len() - 1)];
        let (al, an) = (
            if o.f1 - o.f0 == MAX_FILAS - 1 { h.usadas.0.max(1) } else { o.f1 - o.f0 + 1 },
            if o.c1 - o.c0 == MAX_COLS - 1 { h.usadas.1.max(1) } else { o.c1 - o.c0 + 1 },
        );
        // Transposed, rows become columns.
        let (al, an) = if p.transponer { (an, al) } else { (al, an) };
        let veces = |a: u32, b: u32, n: u32| if (b - a + 1).is_multiple_of(n) && b - a < 100_000 { (b - a + 1) / n } else { 1 };
        let (vf, vc) = (veces(en.f0, en.f1, al), veces(en.c0, en.c1, an));
        let total = al as u64 * an as u64 * vf as u64 * vc as u64;
        if total > MAX_CELDAS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let fin = (en.f0 as u64 + al as u64 * vf as u64 - 1, en.c0 as u64 + an as u64 * vc as u64 - 1);
        if fin.0 >= MAX_FILAS as u64 || fin.1 >= MAX_COLS as u64 {
            return Err("No cabe en la hoja".into());
        }
        let dest = Rango { f0: en.f0, c0: en.c0, f1: fin.0 as u32, c1: fin.1 as u32 };
        let de: HashMap<(u32, u32), &(u32, u32, u16, Contenido, Valor)> = que.celdas.iter().map(|c| ((c.0, c.1), c)).collect();
        let destino = &l.hojas[i];
        let mut v = Vec::with_capacity(total as usize);
        for f in dest.f0..=dest.f1 {
            for c in dest.c0..=dest.c1 {
                let k = ((f - dest.f0) % al, (c - dest.c0) % an);
                // The source cell that lands here.
                let ko = if p.transponer { (k.1, k.0) } else { k };
                let x = de.get(&ko);
                let vacia = x.is_none_or(|x| x.3.formula.is_none() && x.4 == Valor::Vacio && x.3.valor == Valor::Vacio);
                if vacia && p.saltar_vacias {
                    continue;
                }
                let estilo = x.map_or(0, |x| x.2);
                let estilo = match p.que {
                    Pegar::Todo | Pegar::Formatos | Pegar::ValoresFormatos => Some(estilo),
                    Pegar::Valores | Pegar::Formulas => None,
                };
                if p.que == Pegar::Formatos {
                    v.push((f, c, None, estilo));
                    continue;
                }
                let mut nuevo = x.map(|x| x.3.clone()).unwrap_or_else(Contenido::vacio);
                if let Some(t) = nuevo.formula.take() {
                    let de = (o.f0 + ko.0, o.c0 + ko.1);
                    nuevo.formula = Some(if p.transponer {
                        // The transposed block starts where this repetition starts.
                        trasponer(&t, o, (f - k.0, c - k.1), de, (f, c))
                    } else {
                        funciones::desplazar(&t, f as i64 - de.0 as i64, c as i64 - de.1 as i64)
                    });
                }
                if matches!(p.que, Pegar::Valores | Pegar::ValoresFormatos) && nuevo.formula.is_some() {
                    nuevo = Contenido::de(x.map(|x| x.4.clone()).unwrap_or(Valor::Vacio));
                }
                if p.operacion != Operacion::Ninguna {
                    // Only a copied number operates with what is underneath; otherwise it is simply pasted.
                    let s = match (&nuevo.formula, x.map(|x| &x.4)) {
                        (None, Some(Valor::Num(n))) => Some(*n),
                        (None, None) => Some(0.),
                        (None, Some(Valor::Vacio)) => Some(0.),
                        _ => None,
                    };
                    let abajo = destino.celda(f, c);
                    // Empty with empty does not write a zero.
                    if vacia && abajo.is_none_or(|a| a.tipo == Tipo::Vacia && !a.formula) {
                        continue;
                    }
                    if let Some(s) = s {
                        let formula = abajo.filter(|a| a.formula).and_then(|_| destino.formula(f, c));
                        nuevo = match formula {
                            Some(t) => Contenido { formula: Some(format!("({t}){}{s}", signo(p.operacion))), ..Contenido::vacio() },
                            None => {
                                let d = match abajo.map(|_| crate::evaluar::valor_celda(l, destino, f, c)) {
                                    None | Some(Valor::Vacio) => Some(0.),
                                    Some(Valor::Num(n)) => Some(n),
                                    _ => None,
                                };
                                match d {
                                    Some(d) => Contenido::de(operar(p.operacion, d, s)),
                                    // The text underneath stays.
                                    None => continue,
                                }
                            }
                        };
                    }
                }
                v.push((f, c, Some(nuevo), estilo));
            }
        }
        self.cambiar(l, i, v, dest)?;
        self.altos(l, i, (dest.f0..=dest.f1).collect());
        Ok(dest)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;
    use crate::Estilizar;

    fn libro() -> (Libro, Editor) {
        let mut q = crate::nuevo::plantilla("Hoja1");
        let l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        (l, Editor::de_paquete(q).unwrap())
    }
    fn ver(l: &Libro, a1: &str) -> String {
        let (f, c) = crate::referencia(a1).unwrap();
        l.visible(&l.hojas[0], f, c)
    }

    #[test]
    fn valores_formatos_y_trasponer() {
        let (mut l, mut e) = libro();
        e.escribir(&mut l, 0, vec![(0, 0, "1".into()), (0, 1, "2".into()), (1, 0, "=A1+B1".into()), (1, 1, "x".into())]).unwrap();
        e.estilo(&mut l, 0, Rango::leer("A1:B2").unwrap(), &|_, _| vec![Estilizar::Negrita(true)]).unwrap();
        let r = Rango::leer("A1:B2").unwrap();
        let c = Editor::copiar(&l, 0, r, String::new(), false);
        // Values only: the formula stays as its result and without bold.
        e.pegar_especial(&mut l, 0, Rango::una(4, 0), &c, Especial { que: Pegar::Valores, ..Default::default() }).unwrap();
        assert_eq!(ver(&l, "A6"), "3");
        assert!(!l.hojas[0].celda(5, 0).unwrap().formula);
        let negrita = |l: &Libro, f, c| l.estilos.fuente(l.estilos.estilo(l.hojas[0].estilo(f, c))).negrita;
        assert!(!negrita(&l, 5, 0));
        // Formats only: the content underneath stays.
        e.escribir(&mut l, 0, vec![(8, 0, "hola".into())]).unwrap();
        e.pegar_especial(&mut l, 0, Rango::una(8, 0), &c, Especial { que: Pegar::Formatos, ..Default::default() }).unwrap();
        assert_eq!(ver(&l, "A9"), "hola");
        assert!(negrita(&l, 8, 0));
        // Transposed: B1 goes to A2 and the formula follows its cell.
        e.pegar_especial(&mut l, 0, Rango::una(10, 3), &c, Especial { transponer: true, ..Default::default() }).unwrap();
        assert_eq!((ver(&l, "D11"), ver(&l, "E11"), ver(&l, "D12"), ver(&l, "E12")), ("1".into(), "3".into(), "2".into(), "x".into()));
        assert_eq!(l.hojas[0].formula(10, 4).as_deref(), Some("D11+D12"));
    }

    #[test]
    fn operaciones_y_vacias() {
        let (mut l, mut e) = libro();
        e.escribir(&mut l, 0, vec![(0, 0, "10".into()), (1, 0, "".into()), (2, 0, "4".into())]).unwrap();
        e.escribir(&mut l, 0, vec![(0, 2, "5".into()), (1, 2, "7".into()), (2, 2, "texto".into()), (3, 2, "=1+1".into())]).unwrap();
        let c = Editor::copiar(&l, 0, Rango::leer("A1:A4").unwrap(), String::new(), false);
        e.pegar_especial(&mut l, 0, Rango::una(0, 2), &c, Especial { que: Pegar::Valores, operacion: Operacion::Multiplicar, saltar_vacias: true, ..Default::default() }).unwrap();
        assert_eq!((ver(&l, "C1"), ver(&l, "C2"), ver(&l, "C3"), ver(&l, "C4")), ("50".into(), "7".into(), "texto".into(), "2".into()));
        e.pegar_especial(&mut l, 0, Rango::una(0, 2), &c, Especial { que: Pegar::Valores, operacion: Operacion::Dividir, saltar_vacias: true, ..Default::default() }).unwrap();
        assert_eq!(ver(&l, "C1"), "5");
        // Subtracting from a formula wraps it.
        let d = Editor::copiar(&l, 0, Rango::leer("A1").unwrap(), String::new(), false);
        e.pegar_especial(&mut l, 0, Rango::una(3, 2), &d, Especial { que: Pegar::Valores, operacion: Operacion::Restar, ..Default::default() }).unwrap();
        assert_eq!(l.hojas[0].formula(3, 2).as_deref(), Some("(1+1)-10"));
        assert_eq!(ver(&l, "C4"), "-8");
        // Everything is undone step by step.
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(ver(&l, "C4"), "2");
    }
}
