//! Printing a sheet: fit to pages, rows and columns repeated on every page, manual page breaks.
use crate::edicion::{Editor, R};
use crate::funciones::citar_hoja;
use crate::{letras, Libro, Nombre, MAX_COLS, MAX_FILAS};
use ooxml::arbol::{Arbol, Hijo};
use std::sync::Arc;

/// Excel keeps at most 1026 manual breaks of each kind.
pub const MAX_SALTOS: usize = 1026;
const TITULOS: &str = "_xlnm.Print_Titles";

impl Libro {
    /// Columns repeated on every printed page of sheet `i`.
    pub fn columnas_impresas(&self, i: usize) -> Option<(u32, u32)> {
        let n = self.nombres.iter().find(|x| x.hoja == Some(i) && x.nombre.eq_ignore_ascii_case(TITULOS))?;
        n.formula.split(',').find_map(|p| {
            let (a, b) = p.rsplit('!').next()?.split_once(':')?;
            let c = |x: &str| {
                let x = x.trim().replace('$', "");
                (!x.is_empty() && x.chars().all(|c| c.is_ascii_alphabetic())).then(|| crate::referencia(&format!("{x}1")).map(|r| r.1)).flatten()
            };
            Some((c(a)?, c(b)?)).filter(|x| x.0 <= x.1)
        })
    }
}

/// Writes the manual breaks of the model; automatic ones in the file stay.
pub(crate) fn volcar_saltos(a: &mut Arbol, pre: &str, (filas, cols): &(Vec<u32>, Vec<u32>)) {
    for (nombre, v, max) in [("rowBreaks", filas, MAX_COLS - 1), ("colBreaks", cols, MAX_FILAS - 1)] {
        let mut e = a.raiz.hijo(nombre).cloned().unwrap_or_else(|| a.nuevo(&format!("{pre}{nombre}")));
        e.hijos.retain(|h| !matches!(h, Hijo::E(b) if b.es("brk") && matches!(b.atr("man").as_deref(), Some("1" | "true"))));
        for i in v.iter().take(MAX_SALTOS) {
            let mut b = a.nuevo(&format!("{pre}brk"));
            b.poner_atr("id", &i.to_string());
            b.poner_atr("max", &max.to_string());
            b.poner_atr("man", "1");
            e.hijos.push(Hijo::E(b));
        }
        let n = e.elems().filter(|b| b.es("brk")).count();
        a.raiz.quitar(nombre);
        if n > 0 {
            e.poner_atr("count", &n.to_string());
            e.poner_atr("manualBreakCount", &v.len().min(MAX_SALTOS).to_string());
            crate::volcar::insertar(&mut a.raiz, e, crate::volcar::ORDEN);
        }
    }
}

impl Editor {
    /// Fits the printout in `ajustar` pages wide and tall (zero is any number), or prints it
    /// at `escala` (1 is actual size).
    pub fn ajustar_paginas(&mut self, l: &mut Libro, i: usize, ajustar: Option<(u32, u32)>, escala: f32) -> R<()> {
        if ajustar.is_some_and(|(a, b)| a > 999 || b > 999 || a == 0 && b == 0) {
            return Err("Escribe de 1 a 999 páginas de ancho o de alto".into());
        }
        if ajustar.is_none() && !(0.1..=4.).contains(&escala) {
            return Err("La escala va del 10 % al 400 %".into());
        }
        self.entero(l, (i, crate::Rango::una(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.hojas[i]).impresion;
            (p.ajustar, p.escala) = (ajustar, if ajustar.is_some() { 1. } else { escala });
            s.k[i].impresion = true;
            Ok(())
        })
    }
    /// Rows and columns printed on every page; `None` is none.
    pub fn titulos_impresion(&mut self, l: &mut Libro, i: usize, filas: Option<(u32, u32)>, cols: Option<(u32, u32)>) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no guarda cómo se imprime: guárdalo como Excel".into());
        }
        if filas.is_some_and(|f| f.0 > f.1 || f.1 >= MAX_FILAS) || cols.is_some_and(|c| c.0 > c.1 || c.1 >= MAX_COLS) {
            return Err("Esas filas o columnas no existen".into());
        }
        let h = citar_hoja(&l.hojas[i].nombre);
        let mut partes = vec![];
        if let Some((a, b)) = cols {
            partes.push(format!("{h}!${}:${}", letras(a), letras(b)));
        }
        if let Some((a, b)) = filas {
            partes.push(format!("{h}!${}:${}", a + 1, b + 1));
        }
        let nuevo = (!partes.is_empty()).then(|| Nombre { nombre: TITULOS.into(), hoja: Some(i), formula: partes.join(",") });
        let antes = l.nombres.iter().find(|n| n.hoja == Some(i) && n.nombre.eq_ignore_ascii_case(TITULOS)).map(|n| (n.nombre.clone(), n.hoja));
        if antes.is_none() && nuevo.is_none() {
            return Ok(());
        }
        self.entero(l, (i, crate::Rango::una(0, 0)), |s, l| s.escribir_nombres(l, antes.as_ref(), nuevo.as_ref()))
    }
    /// Puts or takes away a manual page break before row (or column) `n`.
    pub fn salto_pagina(&mut self, l: &mut Libro, i: usize, filas: bool, n: u32, poner: bool) -> R<()> {
        if n == 0 || n >= if filas { MAX_FILAS } else { MAX_COLS } {
            return Err("Ahí no puede empezar una página".into());
        }
        let v = if filas { &l.hojas[i].impresion.saltos.0 } else { &l.hojas[i].impresion.saltos.1 };
        if v.contains(&n) == poner {
            return Ok(());
        }
        if poner && v.len() >= MAX_SALTOS {
            return Err("Son demasiados saltos de página".into());
        }
        self.entero(l, (i, crate::Rango::una(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.hojas[i]).impresion;
            let v = if filas { &mut p.saltos.0 } else { &mut p.saltos.1 };
            if poner {
                v.push(n);
                v.sort_unstable();
            } else {
                v.retain(|x| *x != n);
            }
            s.k[i].impresion = true;
            Ok(())
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    fn releer(e: &mut Editor, l: &Libro) -> (Libro, String) {
        let mut q = ooxml::Paquete::de_bytes(e.bytes(l).unwrap()).unwrap();
        let x = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        (Libro::de_paquete(&mut q, &mut |_| {}).unwrap(), x)
    }

    #[test]
    fn ajustes_titulos_y_saltos() {
        let mut q = crate::nuevo::plantilla("Hoja 1");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        e.escribir(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
        e.ajustar_paginas(&mut l, 0, Some((2, 0)), 1.).unwrap();
        e.titulos_impresion(&mut l, 0, Some((0, 1)), Some((0, 0))).unwrap();
        e.salto_pagina(&mut l, 0, true, 20, true).unwrap();
        e.salto_pagina(&mut l, 0, true, 10, true).unwrap();
        e.salto_pagina(&mut l, 0, false, 3, true).unwrap();
        assert!(e.salto_pagina(&mut l, 0, true, 0, true).is_err());
        let (m, x) = releer(&mut e, &l);
        let h = &m.hojas[0];
        assert_eq!(h.impresion.ajustar, Some((2, 0)));
        // LibreOffice writes `man="true"`.
        let mut q = ooxml::Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap();
        let y = x.replace("man=\"1\"", "man=\"true\"");
        q.poner("xl/worksheets/sheet1.xml", y.into_bytes());
        let mut q = ooxml::Paquete::de_bytes(q.escribir().unwrap()).unwrap();
        assert_eq!(Libro::de_paquete(&mut q, &mut |_| {}).unwrap().hojas[0].impresion.saltos.0, [10, 20]);
        assert_eq!(h.impresion.saltos, (vec![10, 20], vec![3]));
        assert_eq!((m.zona_impresa(0).1, m.columnas_impresas(0)), (Some((0, 1)), Some((0, 0))));
        assert!(x.contains(r#"<rowBreaks count="2" manualBreakCount="2"><brk id="10" max="16383" man="1"/><brk id="20" max="16383" man="1"/></rowBreaks>"#), "{x}");
        // A scale, no titles, one break less.
        e.ajustar_paginas(&mut l, 0, None, 0.8).unwrap();
        e.titulos_impresion(&mut l, 0, None, None).unwrap();
        e.salto_pagina(&mut l, 0, true, 10, false).unwrap();
        e.salto_pagina(&mut l, 0, false, 3, false).unwrap();
        let (m, x) = releer(&mut e, &l);
        let h = &m.hojas[0];
        assert_eq!((h.impresion.ajustar, h.impresion.escala, h.impresion.saltos.clone()), (None, 0.8, (vec![20], vec![])));
        assert!(m.nombres.is_empty() && !x.contains("colBreaks"), "{x}");
        assert!(e.ajustar_paginas(&mut l, 0, None, 5.).is_err());
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(l.hojas[0].impresion.saltos.1, [3]);
    }
}
