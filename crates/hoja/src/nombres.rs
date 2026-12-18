//! Defined names: create, change and delete them, with workbook or sheet scope.
use crate::edicion::{Editor, R};
use crate::funciones::{citar_hoja, fichas, Ficha};
use crate::recalculo::{Grafo, Pos};
use crate::{letras, Libro, Nombre, Rango};
use ooxml::arbol::{Elem, Hijo};
use std::sync::Arc;

/// Excel's own names (print area, titles…) start like this; they are not shown in the manager.
const PROPIOS: &str = "_xlnm.";

/// Whether `n` can be a defined name: a letter, `_` or `\` first, then letters, digits, `_`, `.`
/// and `\`; never something that reads as a cell (`A1`, `R1C1`) nor a logical value.
pub fn valido(n: &str) -> R<()> {
    let mut c = n.chars();
    let Some(p) = c.next() else { return Err("Escribe un nombre".into()) };
    if n.chars().count() > 255 {
        return Err("Un nombre admite como mucho 255 caracteres".into());
    }
    if !(p.is_alphabetic() || p == '_' || p == '\\') || !c.all(|x| x.is_alphanumeric() || matches!(x, '_' | '.' | '\\')) {
        return Err("Un nombre empieza por una letra o «_» y solo lleva letras, números, «_» y puntos".into());
    }
    let m = n.to_uppercase();
    let r1c1 = |s: &str| {
        let s = s.strip_prefix('R').map_or(s, |r| r.trim_start_matches(|x: char| x.is_ascii_digit()));
        let s = s.strip_prefix('C').map_or(s, |r| r.trim_start_matches(|x: char| x.is_ascii_digit()));
        s.is_empty()
    };
    if crate::referencia(&m).is_some() || r1c1(&m) || ["TRUE", "FALSE", "VERDADERO", "FALSO"].contains(&m.as_str()) {
        return Err("Ese nombre se confunde con una celda o un valor".into());
    }
    if m.starts_with(&PROPIOS.to_uppercase()) {
        return Err("Ese nombre está reservado".into());
    }
    Ok(())
}

/// Names a person defined, for the manager: not Excel's own nor hidden ones.
pub fn visibles(l: &Libro) -> Vec<&Nombre> {
    let mut v: Vec<&Nombre> = l.nombres.iter().filter(|n| !n.nombre.starts_with(PROPIOS) && !n.nombre.starts_with("_xlfn.")).collect();
    v.sort_by_cached_key(|n| (n.nombre.to_lowercase(), n.hoja));
    v
}

/// `Hoja1!$A$1:$B$3`: an absolute reference to the range, for a new name.
pub fn referencia_absoluta(l: &Libro, hoja: usize, r: Rango) -> String {
    let a = |f: u32, c: u32| format!("${}${}", letras(c), f + 1);
    let h = l.hojas.get(hoja).map(|h| citar_hoja(&h.nombre)).unwrap_or_default();
    if (r.f0, r.c0) == (r.f1, r.c1) { format!("{h}!{}", a(r.f0, r.c0)) } else { format!("{h}!{}:{}", a(r.f0, r.c0), a(r.f1, r.c1)) }
}

/// The sheet and range a name or reference stands for, seen from sheet `hoja`.
pub fn rango_de(l: &Libro, texto: &str, hoja: usize) -> Option<(usize, Rango)> {
    let t = texto.trim().trim_start_matches('=');
    match l.nombre(t, hoja) {
        Some(n) => rango_de_referencia(l, &n.formula, hoja),
        None => rango_de_referencia(l, t, hoja),
    }
}

/// Like [`rango_de`], for a reference only: names are not looked up.
pub fn rango_de_referencia(l: &Libro, texto: &str, hoja: usize) -> Option<(usize, Rango)> {
    let t = texto.trim().trim_start_matches('=');
    let h = match t.rsplit_once('!') {
        Some((n, _)) => {
            let n = n.trim_matches('\'').replace("''", "'");
            l.indice_hoja(&n)?
        }
        None => hoja,
    };
    let r = t.rsplit('!').next()?;
    // Whole columns and rows too.
    let col = |s: &str| s.replace('$', "").chars().all(|c| c.is_ascii_alphabetic()) && !s.is_empty();
    let fila = |s: &str| s.replace('$', "").chars().all(|c| c.is_ascii_digit()) && !s.is_empty();
    if let Some((a, b)) = r.split_once(':') {
        if col(a) && col(b) {
            let (x, y) = (crate::referencia(&format!("{}1", a.replace('$', "")))?.1, crate::referencia(&format!("{}1", b.replace('$', "")))?.1);
            return Some((h, Rango { f0: 0, c0: x.min(y), f1: crate::MAX_FILAS - 1, c1: x.max(y) }));
        }
        if fila(a) && fila(b) {
            let (x, y) = (crate::referencia(&format!("A{}", a.replace('$', "")))?.0, crate::referencia(&format!("A{}", b.replace('$', "")))?.0);
            return Some((h, Rango { f0: x.min(y), c0: 0, f1: x.max(y), c1: crate::MAX_COLS - 1 }));
        }
    }
    Some((h, Rango::leer(r)?))
}

impl Editor {
    /// Defines a name, or changes `antes` (name and scope) into it. `referencia` is what the
    /// user wrote, in Spanish, with or without `=`.
    pub fn definir_nombre(&mut self, l: &mut Libro, antes: Option<(&str, Option<usize>)>, nombre: &str, hoja: Option<usize>, referencia: &str) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no guarda nombres: guárdalo como Excel".into());
        }
        let nombre = nombre.trim();
        valido(nombre)?;
        if hoja.is_some_and(|h| h >= l.hojas.len()) {
            return Err("No existe esa hoja".into());
        }
        let r = referencia.trim().trim_start_matches('=').trim();
        if r.is_empty() {
            return Err("Escribe a qué se refiere el nombre".into());
        }
        let formula = crate::funciones::a_ingles(r)?;
        let mismo = |n: &Nombre, (x, h): (&str, Option<usize>)| n.hoja == h && n.nombre.to_lowercase() == x.to_lowercase();
        if l.nombres.iter().any(|n| mismo(n, (nombre, hoja)) && antes.is_none_or(|a| !mismo(n, a))) {
            return Err("Ya hay un nombre así en ese ámbito".into());
        }
        if antes.is_some_and(|a| !l.nombres.iter().any(|n| mismo(n, a))) {
            return Err("Ese nombre ya no existe".into());
        }
        let viejo = antes.map(|a| a.0.to_string());
        let nuevo = Nombre { nombre: nombre.into(), hoja, formula };
        let antes = antes.map(|(n, h)| (n.to_string(), h));
        self.entero(l, (l.activa, Rango::una(0, 0)), |s, l| {
            s.escribir_nombres(l, antes.as_ref(), Some(&nuevo))?;
            s.recalcular_nombres(l, &[Some(nombre), viejo.as_deref()]);
            Ok(())
        })
    }

    pub fn quitar_nombre(&mut self, l: &mut Libro, nombre: &str, hoja: Option<usize>) -> R<()> {
        if !l.nombres.iter().any(|n| n.hoja == hoja && n.nombre.eq_ignore_ascii_case(nombre)) {
            return Err("Ese nombre ya no existe".into());
        }
        let antes = (nombre.to_string(), hoja);
        self.entero(l, (l.activa, Rango::una(0, 0)), |s, l| {
            s.escribir_nombres(l, Some(&antes), None)?;
            s.recalcular_nombres(l, &[Some(nombre)]);
            Ok(())
        })
    }

    /// Takes `antes` out of the workbook and puts `nuevo` in, in the XML and in the model.
    pub(crate) fn escribir_nombres(&mut self, l: &mut Libro, antes: Option<&(String, Option<usize>)>, nuevo: Option<&Nombre>) -> R<()> {
        let es = |e: &Elem, (n, h): &(String, Option<usize>)| e.atr("name").is_some_and(|x| x.to_lowercase() == n.to_lowercase()) && e.atr("localSheetId").and_then(|x| x.trim().parse::<usize>().ok()) == *h;
        self.libro_xml(|a| {
            let pre = match a.raiz.prefijo() {
                "" => String::new(),
                p => format!("{p}:"),
            };
            let e = nuevo.map(|n| {
                let mut e = a.nuevo(&format!("{pre}definedName"));
                e.poner_atr("name", &n.nombre);
                if let Some(h) = n.hoja {
                    e.poner_atr("localSheetId", &h.to_string());
                }
                e.poner_texto(&n.formula);
                e
            });
            if a.raiz.hijo("definedNames").is_none() {
                if e.is_none() {
                    return;
                }
                let d = a.nuevo(&format!("{pre}definedNames"));
                crate::volcar::insertar(&mut a.raiz, d, crate::pestanas::LIBRO);
            }
            let Some(d) = a.raiz.hijo_mut("definedNames") else { return };
            // In place, so the order and other attributes (comment, hidden) stay.
            let k = antes.and_then(|x| d.hijos.iter().position(|h| matches!(h, Hijo::E(y) if es(y, x))));
            match (k, e) {
                (Some(k), Some(e)) => {
                    if let Hijo::E(y) = &mut d.hijos[k] {
                        let n = nuevo.map(|n| n.nombre.clone()).unwrap_or_default();
                        y.poner_atr("name", &n);
                        match e.atr("localSheetId") {
                            Some(h) => y.poner_atr("localSheetId", &h),
                            None => y.quitar_atr("localSheetId"),
                        }
                        y.poner_texto(&e.texto());
                    }
                }
                (Some(k), None) => {
                    d.hijos.remove(k);
                }
                (None, Some(e)) => d.hijos.push(Hijo::E(e)),
                (None, None) => {}
            }
            if d.elems().next().is_none() {
                a.raiz.quitar("definedNames");
            }
        })?;
        let v = Arc::make_mut(&mut l.nombres);
        if let Some((n, h)) = antes {
            v.retain(|x| !(x.hoja == *h && x.nombre.to_lowercase() == n.to_lowercase()));
        }
        v.extend(nuevo.cloned());
        Ok(())
    }

    /// Formulas that use these names get their result again, and so does whatever uses them.
    fn recalcular_nombres(&mut self, l: &mut Libro, nombres: &[Option<&str>]) {
        let buscados: Vec<String> = nombres.iter().flatten().map(|n| n.to_lowercase()).collect();
        let mut usan: Vec<Pos> = vec![];
        for (i, h) in l.hojas.iter().enumerate() {
            for (f, c, _) in &h.formulas {
                let Some(t) = h.formula(*f, *c as u32) else { continue };
                // Cheap test first: most formulas do not even contain the text.
                let m = t.to_lowercase();
                if buscados.iter().any(|b| m.contains(b.as_str())) && fichas(&t).iter().any(|x| matches!(x, Ficha::Ident(s) if buscados.contains(&s.to_lowercase()))) {
                    usan.push((i, *f, *c as u32));
                }
            }
        }
        // Names feed the graph: it is built again for the new definitions.
        self.olvidar_grafo();
        if usan.is_empty() {
            return;
        }
        let g = Grafo::nuevo(l);
        let mut que = g.afectadas(l, &usan);
        que.extend(usan);
        que.sort_unstable();
        que.dedup();
        self.grafo = Some(g);
        self.recalcular(l, &que, &mut vec![]);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    fn libro() -> (Libro, Editor) {
        let mut q = crate::nuevo::plantilla("Hoja1");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        e.hoja_nueva(&mut l, 0).unwrap();
        e.escribir(&mut l, 0, vec![(0, 0, "2".into()), (1, 0, "3".into()), (0, 1, "=Tasa*10".into()), (1, 1, "=B1+1".into())]).unwrap();
        (l, e)
    }
    fn releer(e: &mut Editor, l: &Libro) -> Libro {
        let mut q = ooxml::Paquete::de_bytes(e.bytes(l).unwrap()).unwrap();
        Libro::de_paquete(&mut q, &mut |_| {}).unwrap()
    }
    fn ver(l: &Libro, a1: &str) -> String {
        let (f, c) = crate::referencia(a1).unwrap();
        l.visible(&l.hojas[0], f, c)
    }

    #[test]
    fn nombres_validos() {
        for n in ["Tasa", "_x", "Ventas.2024", "Año", "\\raro"] {
            assert!(valido(n).is_ok(), "{n}");
        }
        for n in ["", "A1", "xfd3", "R1C1", "R", "c", "1a", "a b", "Verdadero", "_xlnm.Print_Area", "a-b"] {
            assert!(valido(n).is_err(), "{n}");
        }
    }

    #[test]
    fn definir_cambiar_y_quitar() {
        let (mut l, mut e) = libro();
        assert_eq!(ver(&l, "B1"), "#¿NOMBRE?");
        e.definir_nombre(&mut l, None, "Tasa", None, "=Hoja1!$A$1").unwrap();
        assert_eq!((ver(&l, "B1"), ver(&l, "B2")), ("20".into(), "21".into()));
        // A cell of the new range now feeds the formula.
        e.escribir(&mut l, 0, vec![(0, 0, "5".into())]).unwrap();
        assert_eq!(ver(&l, "B1"), "50");
        assert!(e.definir_nombre(&mut l, None, "tasa", None, "1").is_err(), "same name, same scope");
        // Change what it refers to, and its name.
        e.definir_nombre(&mut l, Some(("Tasa", None)), "Tasa", None, "Hoja1!$A$2").unwrap();
        assert_eq!(ver(&l, "B1"), "30");
        let r = releer(&mut e, &l);
        assert_eq!(visibles(&r).iter().map(|n| (n.nombre.as_str(), n.formula.as_str())).collect::<Vec<_>>(), [("Tasa", "Hoja1!$A$2")]);
        // A sheet-scoped one hides the workbook one on its sheet.
        e.definir_nombre(&mut l, None, "Tasa", Some(0), "SUMA(1;2)").unwrap();
        assert_eq!(ver(&l, "B1"), "30");
        assert_eq!(releer(&mut e, &l).nombre("Tasa", 0).map(|n| n.formula.clone()), Some("SUM(1,2)".into()));
        e.quitar_nombre(&mut l, "Tasa", Some(0)).unwrap();
        e.quitar_nombre(&mut l, "Tasa", None).unwrap();
        assert_eq!(ver(&l, "B1"), "#¿NOMBRE?");
        assert!(visibles(&releer(&mut e, &l)).is_empty());
        // Undo brings it back with its values.
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(ver(&l, "B1"), "30");
    }

    #[test]
    fn rangos_de_nombres_y_referencias() {
        let (mut l, mut e) = libro();
        e.definir_nombre(&mut l, None, "Zona", None, "'Hoja2'!$B$2:$C$4").unwrap();
        assert_eq!(rango_de(&l, "Zona", 0), Some((1, Rango::leer("B2:C4").unwrap())));
        assert_eq!(rango_de(&l, "b3", 0), Some((0, Rango::leer("B3").unwrap())));
        assert_eq!(rango_de(&l, "Hoja2!A1:A2", 0), Some((1, Rango::leer("A1:A2").unwrap())));
        assert_eq!(rango_de(&l, "C:D", 0).map(|x| x.1.f1), Some(crate::MAX_FILAS - 1));
        assert_eq!(rango_de(&l, "nada", 0), None);
        assert_eq!(referencia_absoluta(&l, 1, Rango::leer("B2:C4").unwrap()), "Hoja2!$B$2:$C$4");
    }
}
