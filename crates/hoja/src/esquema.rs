//! Outline: grouped rows and columns (`outlineLevel`), folding them, and Data > Subtotals.
//! Levels are kept as runs, so nothing here walks every row of the sheet.
use crate::edicion::{Editor, R};
use crate::volcar::{insertar, Cambios};
use crate::{Libro, Rango, MAX_COLS, MAX_FILAS};
use ooxml::arbol::Arbol;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Deepest level Excel allows.
pub const MAX_NIVEL: u8 = 7;

/// Levels along one axis: start, end (excluded) and level above zero, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Niveles(Vec<(u32, u32, u8)>);

impl Niveles {
    pub fn nivel(&self, i: u32) -> u8 {
        let k = self.0.partition_point(|t| t.1 <= i);
        self.0.get(k).filter(|t| t.0 <= i).map_or(0, |t| t.2)
    }
    pub fn maximo(&self) -> u8 {
        self.0.iter().map(|t| t.2).max().unwrap_or(0)
    }
    pub fn vacio(&self) -> bool {
        self.0.is_empty()
    }
    pub fn tramos(&self) -> &[(u32, u32, u8)] {
        &self.0
    }
    /// Adds `[a, b)` at level `n`, after everything already there (reading in order).
    pub(crate) fn anadir(&mut self, a: u32, b: u32, n: u8) {
        let n = n.min(MAX_NIVEL);
        let a = a.max(self.0.last().map_or(0, |t| t.1));
        if n == 0 || b <= a {
            return;
        }
        match self.0.last_mut() {
            Some(t) if t.1 == a && t.2 == n => t.1 = b,
            _ => self.0.push((a, b, n)),
        }
    }
    /// Raises or lowers by `d` the level of `a..=b`.
    pub(crate) fn cambiar(&mut self, a: u32, b: u32, d: i8) {
        let mut puntos: Vec<u32> = self.0.iter().flat_map(|t| [t.0, t.1]).chain([a, b + 1]).collect();
        puntos.sort_unstable();
        puntos.dedup();
        let mut nuevo = Niveles::default();
        for w in puntos.windows(2) {
            let mut n = self.nivel(w[0]);
            if w[0] >= a && w[1] <= b + 1 {
                n = (n as i8 + d).clamp(0, MAX_NIVEL as i8) as u8;
            }
            nuevo.anadir(w[0], w[1], n);
        }
        *self = nuevo;
    }
    /// Groups at level `n`: widest stretches with that level or deeper, inclusive, touching `desde..=hasta`.
    pub fn grupos(&self, n: u8, desde: u32, hasta: u32) -> Vec<(u32, u32)> {
        let mut v: Vec<(u32, u32)> = vec![];
        for t in self.0.iter().filter(|t| t.2 >= n) {
            match v.last_mut() {
                Some(g) if g.1 + 1 == t.0 => g.1 = t.1 - 1,
                _ => {
                    if v.last().is_some_and(|g| g.0 > hasta) {
                        break;
                    }
                    v.push((t.0, t.1 - 1));
                }
            }
        }
        v.retain(|g| g.1 >= desde && g.0 <= hasta);
        v
    }
    /// The group at level `n` holding `i`.
    pub fn grupo(&self, n: u8, i: u32) -> Option<(u32, u32)> {
        self.grupos(n, i, i).into_iter().next()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Esquema {
    pub filas: Niveles,
    pub columnas: Niveles,
    /// Summary rows and columns of folded groups (`collapsed="1"`).
    pub plegadas_f: BTreeSet<u32>,
    pub plegadas_c: BTreeSet<u32>,
    /// Summary row below each group, and summary column to its right.
    pub debajo: bool,
    pub derecha: bool,
}
impl Default for Esquema {
    fn default() -> Self {
        Esquema { filas: Niveles::default(), columnas: Niveles::default(), plegadas_f: BTreeSet::new(), plegadas_c: BTreeSet::new(), debajo: true, derecha: true }
    }
}
impl Esquema {
    pub fn eje(&self, filas: bool) -> &Niveles {
        if filas { &self.filas } else { &self.columnas }
    }
    pub fn plegadas(&self, filas: bool) -> &BTreeSet<u32> {
        if filas { &self.plegadas_f } else { &self.plegadas_c }
    }
    /// Row or column with the button of a group.
    pub fn resumen(&self, filas: bool, g: (u32, u32)) -> Option<u32> {
        let (max, despues) = if filas { (MAX_FILAS, self.debajo) } else { (MAX_COLS, self.derecha) };
        if despues { (g.1 + 1 < max).then_some(g.1 + 1) } else { g.0.checked_sub(1) }
    }
    /// The group whose summary is `i`, if it is one.
    pub fn de_resumen(&self, filas: bool, i: u32) -> Option<(u32, u32)> {
        let e = self.eje(filas);
        let despues = if filas { self.debajo } else { self.derecha };
        let vecino = if despues { i.checked_sub(1)? } else { i + 1 };
        let n = e.nivel(i) + 1;
        (e.nivel(vecino) >= n).then(|| e.grupo(n, vecino)).flatten()
    }
    fn eje_mut(&mut self, filas: bool) -> (&mut Niveles, &mut BTreeSet<u32>) {
        if filas { (&mut self.filas, &mut self.plegadas_f) } else { (&mut self.columnas, &mut self.plegadas_c) }
    }
}

/// Rows or columns of `a..=b` that show when its group at level `n` opens:
/// subgroups that stay folded keep their rows hidden.
fn visibles(e: &Esquema, filas: bool, a: u32, b: u32, n: u8, o: &mut Vec<(u32, u32)>) {
    let mut desde = a;
    for (ga, gb) in e.eje(filas).grupos(n + 1, a, b) {
        let (ga, gb) = (ga.max(a), gb.min(b));
        if desde < ga {
            o.push((desde, ga - 1));
        }
        let abierta = e.resumen(filas, (ga, gb)).is_none_or(|r| !e.plegadas(filas).contains(&r));
        if abierta {
            visibles(e, filas, ga, gb, n + 1, o);
        }
        desde = gb + 1;
    }
    if desde <= b {
        o.push((desde, b));
    }
}

impl Editor {
    /// Shows or hides rows or columns `a..=b`, keeping the size they had.
    fn ver(&mut self, l: &mut Libro, i: usize, filas: bool, a: u32, b: u32, ver: bool) {
        let h = Arc::make_mut(&mut l.hojas[i]);
        let k = &mut self.k[i];
        if filas {
            if ver {
                // Rows that come back in stretches of equal height.
                let mut tramo: Option<(u32, u32, f32)> = None;
                let defecto = h.alto.defecto.max(1.) as f32;
                for f in a..=b {
                    if h.alto.tam(f) > 0. {
                        continue;
                    }
                    let t = h.altos_previos.remove(&f).unwrap_or(defecto);
                    k.filas.entry(f).or_default().0 = Some((t, false));
                    match &mut tramo {
                        Some(x) if x.1 + 1 == f && x.2 == t => x.1 = f,
                        _ => {
                            if let Some(x) = tramo.replace((f, f, t)) {
                                h.alto.poner(x.0, x.1, x.2);
                            }
                        }
                    }
                }
                if let Some(x) = tramo {
                    h.alto.poner(x.0, x.1, x.2);
                }
            } else {
                for f in a..=b {
                    let t = h.alto.tam(f) as f32;
                    if t > 0. {
                        h.altos_previos.insert(f, t);
                        k.filas.entry(f).or_default().0 = Some((0., false));
                    }
                }
                h.alto.poner(a, b, 0.);
            }
        } else {
            let defecto = h.ancho.defecto.max(8.) as f32;
            for c in a..=b {
                let w = h.ancho.tam(c) as f32;
                if ver && w == 0. {
                    h.ancho.poner(c, c, defecto);
                    k.cols.push((c, c, Some(defecto), None));
                } else if !ver && w > 0. {
                    h.ancho.poner(c, c, 0.);
                    k.cols.push((c, c, Some(0.), None));
                }
            }
        }
    }
    /// Rows `a..=b` will be written again with their outline attributes.
    fn marcar(&mut self, i: usize, filas: bool, a: u32, b: u32) {
        let k = &mut self.k[i];
        k.esquema = true;
        if filas {
            for f in a..=b.min(MAX_FILAS - 1) {
                k.filas.entry(f).or_default();
            }
        }
    }
    fn esquema_libre(&self, l: &Libro, i: usize) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no guarda grupos: guárdalo antes como Excel".into());
        }
        if l.hojas[i].protegida {
            return Err("La hoja está protegida".into());
        }
        Ok(())
    }
    /// Groups (or ungroups) rows or columns `a..=b`, one level more (or less).
    pub fn agrupar(&mut self, l: &mut Libro, i: usize, filas: bool, a: u32, b: u32, si: bool) -> R<()> {
        self.esquema_libre(l, i)?;
        let (a, b) = (a.min(b), a.max(b));
        let e = &l.hojas[i].esquema;
        let tramos = e.eje(filas).tramos();
        let dentro = tramos.iter().filter(|t| t.0 <= b && t.1 > a);
        if si {
            if dentro.clone().any(|t| t.2 >= MAX_NIVEL) {
                return Err("Como mucho se agrupan 7 niveles".into());
            }
            if filas && b - a > 1_000_000 {
                return Err("Son demasiadas filas de una vez".into());
            }
        } else if dentro.clone().next().is_none() {
            return Err(if filas { "Esas filas no están agrupadas" } else { "Esas columnas no están agrupadas" }.into());
        }
        let foco = if filas { Rango { f0: a, c0: 0, f1: b, c1: MAX_COLS - 1 } } else { Rango { f0: 0, c0: a, f1: MAX_FILAS - 1, c1: b } };
        self.entero(l, (i, foco), |s, l| {
            let h = Arc::make_mut(&mut l.hojas[i]);
            let (n, plegadas) = h.esquema.eje_mut(filas);
            n.cambiar(a, b, if si { 1 } else { -1 });
            // A group that no longer exists cannot stay folded.
            let quitar: Vec<u32> = plegadas.range(a.saturating_sub(1)..=b.saturating_add(1)).copied().collect();
            for r in quitar {
                if h.esquema.de_resumen(filas, r).is_none() {
                    h.esquema.eje_mut(filas).1.remove(&r);
                }
            }
            s.marcar(i, filas, a.saturating_sub(1), b + 1);
            Ok(())
        })
    }
    /// Folds or unfolds the group under `pos`, or the one whose summary is `pos`.
    pub fn detalle(&mut self, l: &mut Libro, i: usize, filas: bool, pos: u32, ver: bool) -> R<()> {
        self.esquema_libre(l, i)?;
        let e = &l.hojas[i].esquema;
        let n = e.eje(filas).nivel(pos);
        let g = match e.de_resumen(filas, pos) {
            Some(g) => Some((g, n + 1)),
            None => (n > 0).then(|| e.eje(filas).grupo(n, pos).map(|g| (g, n))).flatten(),
        };
        let Some((g, n)) = g else { return Err("Aquí no hay ningún grupo".into()) };
        self.plegar(l, i, filas, g, n, !ver)
    }
    /// Button of a group in the margin: folds it if open, unfolds it if folded.
    pub fn boton_grupo(&mut self, l: &mut Libro, i: usize, filas: bool, resumen: u32) -> R<()> {
        let e = &l.hojas[i].esquema;
        let Some(g) = e.de_resumen(filas, resumen) else { return Err("Aquí no hay ningún grupo".into()) };
        let n = e.eje(filas).nivel(resumen) + 1;
        let plegada = e.plegadas(filas).contains(&resumen);
        self.plegar(l, i, filas, g, n, !plegada)
    }
    fn plegar(&mut self, l: &mut Libro, i: usize, filas: bool, g: (u32, u32), n: u8, plegar: bool) -> R<()> {
        let foco = if filas { Rango { f0: g.0, c0: 0, f1: g.1, c1: MAX_COLS - 1 } } else { Rango { f0: 0, c0: g.0, f1: MAX_FILAS - 1, c1: g.1 } };
        self.entero(l, (i, foco), |s, l| {
            let e = l.hojas[i].esquema.clone();
            let r = e.resumen(filas, g);
            {
                let h = Arc::make_mut(&mut l.hojas[i]);
                let p = h.esquema.eje_mut(filas).1;
                if let Some(r) = r {
                    if plegar {
                        p.insert(r);
                    } else {
                        p.remove(&r);
                    }
                }
            }
            if plegar {
                s.ver(l, i, filas, g.0, g.1, false);
            } else {
                let mut v = vec![];
                visibles(&l.hojas[i].esquema, filas, g.0, g.1, n, &mut v);
                for (a, b) in v {
                    s.ver(l, i, filas, a, b, true);
                }
            }
            s.marcar(i, filas, g.0, r.unwrap_or(g.1).max(g.1));
            Ok(())
        })
    }
    /// Level button: shows levels up to `n` and folds the rest.
    pub fn nivel_esquema(&mut self, l: &mut Libro, i: usize, filas: bool, n: u8) -> R<()> {
        self.esquema_libre(l, i)?;
        let e = l.hojas[i].esquema.clone();
        let tramos = e.eje(filas).tramos().to_vec();
        let (Some(a), Some(b)) = (tramos.first().map(|t| t.0), tramos.last().map(|t| t.1 - 1)) else { return Err("La hoja no tiene grupos".into()) };
        let foco = if filas { Rango { f0: a, c0: 0, f1: b, c1: MAX_COLS - 1 } } else { Rango { f0: 0, c0: a, f1: MAX_FILAS - 1, c1: b } };
        self.entero(l, (i, foco), |s, l| {
            let mut pleg = BTreeSet::new();
            for m in n.max(1)..=MAX_NIVEL {
                for g in e.eje(filas).grupos(m, 0, u32::MAX) {
                    pleg.extend(e.resumen(filas, g));
                }
            }
            {
                let h = Arc::make_mut(&mut l.hojas[i]);
                let p = h.esquema.eje_mut(filas).1;
                p.retain(|x| *x < a.saturating_sub(1) || *x > b + 1);
                p.extend(pleg);
            }
            for (x, y, m) in tramos {
                s.ver(l, i, filas, x, y - 1, m < n);
            }
            s.marcar(i, filas, a.saturating_sub(1), b + 1);
            Ok(())
        })
    }
    /// Takes the outline away from rows or columns, showing what it kept folded.
    pub fn quitar_esquema(&mut self, l: &mut Libro, i: usize, filas: bool) -> R<()> {
        self.esquema_libre(l, i)?;
        let e = l.hojas[i].esquema.clone();
        let tramos = e.eje(filas).tramos().to_vec();
        let (Some(a), Some(b)) = (tramos.first().map(|t| t.0), tramos.last().map(|t| t.1 - 1)) else { return Err("No hay grupos que quitar".into()) };
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            for g in e.eje(filas).grupos(1, 0, u32::MAX) {
                if e.resumen(filas, g).is_some_and(|r| e.plegadas(filas).contains(&r)) {
                    s.ver(l, i, filas, g.0, g.1, true);
                }
            }
            let h = Arc::make_mut(&mut l.hojas[i]);
            let (n, p) = h.esquema.eje_mut(filas);
            *n = Niveles::default();
            p.clear();
            s.marcar(i, filas, a.saturating_sub(1), b + 1);
            Ok(())
        })
    }
}

/// Data > Subtotals: a total row after each change in one column, and an outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtotales {
    /// The table, with its header row.
    pub rango: Rango,
    /// Column whose changes start a new group.
    pub por: u32,
    /// Code of SUBTOTAL: 9 sum, 3 count, 1 average, 4 max, 5 min, 6 product.
    pub funcion: u8,
    pub columnas: Vec<u32>,
}
/// Functions offered, by SUBTOTAL code.
pub const FUNCIONES: [(u8, &str); 6] = [(9, "Suma"), (3, "Cuenta"), (1, "Promedio"), (4, "Máx."), (5, "Mín."), (6, "Producto")];
const MAX_GRUPOS: usize = 2000;

impl Editor {
    /// Adds the totals and the outline. Returns where the table ends up.
    pub fn subtotales(&mut self, l: &mut Libro, i: usize, s: &Subtotales) -> R<Rango> {
        self.esquema_libre(l, i)?;
        let r = s.rango;
        if r.f1 <= r.f0 {
            return Err("Elige una tabla con títulos y al menos una fila de datos".into());
        }
        if s.columnas.is_empty() {
            return Err("Elige al menos una columna que totalizar".into());
        }
        if !(r.c0..=r.c1).contains(&s.por) || s.columnas.iter().any(|c| !(r.c0..=r.c1).contains(c)) {
            return Err("Las columnas tienen que ser de la tabla".into());
        }
        // Groups of data rows with the same value in `por`, compared without case.
        let h = l.hojas[i].clone();
        let clave = |f: u32| l.visible(&h, f, s.por).to_lowercase();
        let mut grupos: Vec<(u32, u32, String)> = vec![];
        for f in r.f0 + 1..=r.f1 {
            let k = clave(f);
            match grupos.last_mut() {
                Some(g) if g.2.to_lowercase() == k => g.1 = f,
                _ => grupos.push((f, f, l.visible(&h, f, s.por))),
            }
            if grupos.len() > MAX_GRUPOS {
                return Err(format!("Salen más de {MAX_GRUPOS} grupos: ordena antes la tabla por esa columna"));
            }
        }
        let n = grupos.len() as u32;
        let foco = Rango { f1: r.f1 + n + 1, ..r };
        self.entero(l, (i, foco), |e, l| {
            e.sin_apuntar(|e| -> R<()> {
                // From the bottom up, so the rows above keep their place.
                e.insertar(l, i, crate::edicion::Eje2::Filas, r.f1 + 1, 1)?;
                for g in grupos.iter().rev() {
                    e.insertar(l, i, crate::edicion::Eje2::Filas, g.1 + 1, 1)?;
                }
                Ok(())
            })?;
            let mut v = vec![];
            let negrita = |e: &mut Editor, l: &mut Libro, f: u32, c: u32| e.derivar(l, l.hojas[i].estilo(f, c), &crate::Estilizar::Negrita(true));
            let total = |e: &mut Editor, l: &mut Libro, v: &mut Vec<_>, f: u32, texto: String, a: u32, b: u32| -> R<()> {
                let st = negrita(e, l, f, s.por)?;
                v.push((f, s.por, Some(crate::edicion::Contenido::de(crate::evaluar::Valor::Txt(texto))), Some(st)));
                for &c in &s.columnas {
                    let col = crate::letras(c);
                    let x = crate::edicion::Contenido { formula: Some(format!("SUBTOTAL({},{col}{}:{col}{})", s.funcion, a + 1, b + 1)), ..crate::edicion::Contenido::vacio() };
                    let st = negrita(e, l, f, c)?;
                    v.push((f, c, Some(x), Some(st)));
                }
                Ok(())
            };
            let mut nivel = Niveles::default();
            for (j, g) in grupos.iter().enumerate() {
                let (a, b) = (g.0 + j as u32, g.1 + j as u32);
                let titulo = if g.2.is_empty() { "(vacío) Total".to_string() } else { format!("{} Total", g.2) };
                total(e, l, &mut v, b + 1, titulo, a, b)?;
                nivel.cambiar(a, b, 1);
            }
            let fin = r.f1 + n;
            total(e, l, &mut v, fin + 1, "Total general".to_string(), r.f0 + 1, fin)?;
            e.cambiar_sin_apuntar(l, vec![(i, v)])?;
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.esquema.filas.cambiar(r.f0 + 1, fin, 1);
            for t in nivel.tramos() {
                h.esquema.filas.cambiar(t.0, t.1 - 1, 1);
            }
            e.marcar(i, true, r.f0, fin + 1);
            Ok(foco)
        })
    }
}

/// Writes the outline of the sheet into its `cols`, `sheetFormatPr` and `sheetPr`.
pub(crate) fn volcar(a: &mut Arbol, pre: &str, e: &Esquema, k: &Cambios, orden: &[&str]) {
    if !k.esquema {
        return;
    }
    // Columns: split the `col` entries at the edges of every stretch, then mark them.
    for &(x, y, _) in e.columnas.tramos() {
        crate::volcar::columnas(a, pre, x, y - 1, None, None);
    }
    if let Some(cols) = a.raiz.hijo_mut("cols") {
        for c in cols.elems_mut() {
            let Some(x) = c.atr("min").and_then(|m| m.parse::<u32>().ok()).and_then(|m| m.checked_sub(1)) else { continue };
            match e.columnas.nivel(x) {
                0 => c.quitar_atr("outlineLevel"),
                n => c.poner_atr("outlineLevel", &n.to_string()),
            }
            let y = c.atr("max").and_then(|m| m.parse::<u32>().ok()).map_or(x, |m| m.saturating_sub(1));
            if e.plegadas_c.range(x..=y).next().is_some() {
                c.poner_atr("collapsed", "1");
            } else {
                c.quitar_atr("collapsed");
            }
        }
    }
    if a.raiz.hijo("sheetFormatPr").is_none() {
        let mut f = a.nuevo(&format!("{pre}sheetFormatPr"));
        f.poner_atr("defaultRowHeight", "15");
        insertar(&mut a.raiz, f, orden);
    }
    if let Some(f) = a.raiz.hijo_mut("sheetFormatPr") {
        for (n, m) in [("outlineLevelRow", e.filas.maximo()), ("outlineLevelCol", e.columnas.maximo())] {
            if m > 0 {
                f.poner_atr(n, &m.to_string());
            } else {
                f.quitar_atr(n);
            }
        }
    }
}

/// Outline attributes of row `f`.
pub(crate) fn atributos_fila(e: &Esquema, f: u32) -> [(&'static str, Option<String>); 2] {
    let n = e.filas.nivel(f);
    [("outlineLevel", (n > 0).then(|| n.to_string())), ("collapsed", e.plegadas_f.contains(&f).then(|| "1".into()))]
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::dinamica::pruebas::libro;

    #[test]
    fn niveles_por_tramos() {
        let mut n = Niveles::default();
        n.cambiar(2, 9, 1);
        n.cambiar(4, 5, 1);
        assert_eq!(n.tramos(), &[(2, 4, 1), (4, 6, 2), (6, 10, 1)]);
        assert_eq!((n.nivel(1), n.nivel(2), n.nivel(5), n.nivel(9), n.nivel(10)), (0, 1, 2, 1, 0));
        assert_eq!(n.grupos(1, 0, 100), vec![(2, 9)]);
        assert_eq!(n.grupos(2, 0, 100), vec![(4, 5)]);
        n.cambiar(4, 5, -1);
        assert_eq!(n.tramos(), &[(2, 10, 1)]);
        n.cambiar(0, 20, -1);
        assert!(n.vacio());
    }

    #[test]
    fn agrupar_plegar_y_guardar() {
        let (mut l, mut e) = libro(&["a;1", "b;2", "c;3", "d;4", "e;5", "f;6", "g;7"]);
        // Rows 2..4 (B..D) and inside them row 3.
        e.agrupar(&mut l, 0, true, 1, 3, true).unwrap();
        e.agrupar(&mut l, 0, true, 2, 2, true).unwrap();
        e.agrupar(&mut l, 0, false, 1, 1, true).unwrap();
        let h = &l.hojas[0];
        assert_eq!((h.esquema.filas.nivel(2), h.esquema.filas.nivel(4)), (2, 0));
        // Fold the inner group from its summary row, then the outer one.
        e.detalle(&mut l, 0, true, 3, false).unwrap();
        assert_eq!(l.hojas[0].alto.tam(2), 0.);
        e.boton_grupo(&mut l, 0, true, 4).unwrap();
        assert!((1..=3).all(|f| l.hojas[0].alto.tam(f) == 0.));
        // Opening the outer group leaves the inner one folded.
        e.boton_grupo(&mut l, 0, true, 4).unwrap();
        assert_eq!((l.hojas[0].alto.tam(1) > 0., l.hojas[0].alto.tam(2), l.hojas[0].alto.tam(3) > 0.), (true, 0., true));
        let b = e.bytes(&l).unwrap();
        let mut l2 = Libro::de_paquete(&mut ooxml::Paquete::de_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e2 = Editor::nuevo(b, false).unwrap();
        let h = &l2.hojas[0];
        assert_eq!(h.esquema.filas, l.hojas[0].esquema.filas);
        assert_eq!(h.esquema.columnas.nivel(1), 1);
        assert!(h.esquema.plegadas_f.contains(&3));
        assert_eq!(h.alto.tam(2), 0.);
        // Level 1 folds everything; level 3 opens everything.
        e2.nivel_esquema(&mut l2, 0, true, 1).unwrap();
        assert!((1..=3).all(|f| l2.hojas[0].alto.tam(f) == 0.));
        e2.nivel_esquema(&mut l2, 0, true, 3).unwrap();
        assert!((1..=3).all(|f| l2.hojas[0].alto.tam(f) > 0.));
        e2.quitar_esquema(&mut l2, 0, true).unwrap();
        assert!(l2.hojas[0].esquema.filas.vacio());
        e2.deshacer(&mut l2, false);
        assert!(!l2.hojas[0].esquema.filas.vacio());
        assert!(e2.agrupar(&mut l2, 0, true, 5, 6, false).is_err());
    }

    #[test]
    fn subtotales_con_esquema() {
        let (mut l, mut e) = libro(&["Zona;Ventas;Uds", "Norte;10;1", "norte;5;2", "Sur;20;3", "Este;7;4", "Este;1;5", "fin;;"]);
        let s = Subtotales { rango: Rango::leer("A1:C6").unwrap(), por: 0, funcion: 9, columnas: vec![1, 2] };
        let r = e.subtotales(&mut l, 0, &s).unwrap();
        assert_eq!(r, Rango::leer("A1:C10").unwrap());
        let ve = |l: &Libro, a: &str| {
            let p = crate::referencia(a).unwrap();
            l.visible(&l.hojas[0], p.0, p.1)
        };
        assert_eq!((ve(&l, "A4"), ve(&l, "B4"), ve(&l, "C4")), ("Norte Total".into(), "15".into(), "3".into()));
        assert_eq!((ve(&l, "A6"), ve(&l, "B6")), ("Sur Total".into(), "20".into()));
        assert_eq!((ve(&l, "A9"), ve(&l, "B9")), ("Este Total".into(), "8".into()));
        // The grand total skips the other subtotals.
        assert_eq!((ve(&l, "A10"), ve(&l, "B10"), ve(&l, "A11")), ("Total general".into(), "43".into(), "fin".into()));
        let n = &l.hojas[0].esquema.filas;
        assert_eq!((0..11).map(|f| n.nivel(f)).collect::<Vec<_>>(), vec![0, 2, 2, 1, 2, 1, 2, 2, 1, 0, 0]);
        // Level 2 leaves only the totals.
        e.nivel_esquema(&mut l, 0, true, 2).unwrap();
        assert_eq!((l.hojas[0].alto.tam(1), l.hojas[0].alto.tam(3) > 0.), (0., true));
        let b = e.bytes(&l).unwrap();
        // To open it with other programs: ESQUEMA=/path/file.xlsx cargo test subtotales_con_esquema
        if let Ok(p) = std::env::var("ESQUEMA") {
            std::fs::write(p, &b).unwrap();
        }
        let l2 = Libro::de_paquete(&mut ooxml::Paquete::de_bytes(b).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l2.hojas[0].esquema.filas, l.hojas[0].esquema.filas);
        assert_eq!(ve(&l2, "B10"), "43");
        // One undo step takes it all back.
        e.deshacer(&mut l, false);
        e.deshacer(&mut l, false);
        assert_eq!((ve(&l, "A4"), ve(&l, "A7")), ("Sur".into(), "fin".into()));
        assert!(l.hojas[0].esquema.filas.vacio());
    }

    /// cargo test --release -p hoja tiempo_subtotales -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tiempo_subtotales() {
        let filas: Vec<String> = std::iter::once("Grupo;Valor".to_string()).chain((0..20_000).map(|i| format!("g{:03};{i}", i / 400))).collect();
        let v: Vec<&str> = filas.iter().map(String::as_str).collect();
        let (l, mut e) = libro(&v);
        let b = e.bytes(&l).unwrap();
        let mut l = Libro::de_paquete(&mut ooxml::Paquete::de_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::nuevo(b, false).unwrap();
        let t = std::time::Instant::now();
        let s = Subtotales { rango: Rango { f0: 0, c0: 0, f1: 20_000, c1: 1 }, por: 0, funcion: 9, columnas: vec![1] };
        e.subtotales(&mut l, 0, &s).unwrap();
        eprintln!("subtotales de 20.000 filas en 50 grupos: {:?}", t.elapsed());
    }
}
