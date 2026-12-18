//! Validación de datos: qué se puede escribir en una celda y la lista desplegable.
use crate::edicion::{err, Editor, R};
use crate::evaluar::{comparar, compilar, Ctx, Valor};
use crate::volcar::{alrededor, insertar, ORDEN};
use crate::{Hoja, Libro, Rango, Tipo};
use ooxml::arbol::{escapar, Elem, Hijo};
use ooxml::xml::Nodo;
use std::cmp::Ordering;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Clase {
    #[default]
    Cualquiera,
    Entero,
    Decimal,
    Lista,
    Fecha,
    Hora,
    Longitud,
    Propia,
}
impl Clase {
    fn xml(self) -> &'static str {
        match self {
            Clase::Cualquiera => "none",
            Clase::Entero => "whole",
            Clase::Decimal => "decimal",
            Clase::Lista => "list",
            Clase::Fecha => "date",
            Clase::Hora => "time",
            Clase::Longitud => "textLength",
            Clase::Propia => "custom",
        }
    }
    fn de(s: &str) -> Clase {
        match s {
            "whole" => Clase::Entero,
            "decimal" => Clase::Decimal,
            "list" => Clase::Lista,
            "date" => Clase::Fecha,
            "time" => Clase::Hora,
            "textLength" => Clase::Longitud,
            "custom" => Clase::Propia,
            _ => Clase::Cualquiera,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Aviso {
    /// No deja escribirlo.
    #[default]
    Detener,
    /// Pregunta si seguir.
    Advertir,
    /// Solo informa.
    Informar,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Validacion {
    pub rangos: Vec<Rango>,
    pub clase: Clase,
    /// Operador como en el XML (`between`, `greaterThan`…).
    pub operador: String,
    /// Fórmulas en inglés, como en el archivo.
    pub f1: String,
    pub f2: String,
    pub en_blanco: bool,
    /// Flecha para desplegar la lista.
    pub desplegable: bool,
    pub entrada: Option<(String, String)>,
    pub error: Option<(String, String)>,
    pub aviso: Aviso,
    /// Número en el archivo, para copiarla tal cual si no cambia.
    pub orden: Option<u32>,
}

const MAX_LISTA: usize = 10_000;

/// Lee un bloque `dataValidations`.
pub fn leer(n: &Nodo) -> Vec<Validacion> {
    let mut v = vec![];
    for (k, d) in n.todos("dataValidation").enumerate() {
        let rangos = Rango::lista(d.atr("sqref").or_else(|| d.hijo("sqref").map(|s| s.texto.as_str())).unwrap_or(""));
        if rangos.is_empty() {
            continue;
        }
        let si = |a: &str| d.atr(a).is_some_and(|x| x == "1" || x == "true");
        let t = |a: &str| d.atr(a).unwrap_or("").to_string();
        let f = |a: &str| d.hijo(a).map(|x| x.texto.trim().to_string()).unwrap_or_default();
        v.push(Validacion {
            rangos,
            clase: Clase::de(d.atr("type").unwrap_or("none")),
            operador: d.atr("operator").unwrap_or("between").into(),
            f1: f("formula1"),
            f2: f("formula2"),
            en_blanco: si("allowBlank"),
            // Al revés de lo que dice el nombre: 1 esconde la flecha.
            desplegable: !si("showDropDown"),
            entrada: si("showInputMessage").then(|| (t("promptTitle"), t("prompt"))).filter(|x| !x.0.is_empty() || !x.1.is_empty()),
            error: si("showErrorMessage").then(|| (t("errorTitle"), t("error"))),
            aviso: match d.atr("errorStyle") {
                Some("warning") => Aviso::Advertir,
                Some("information") => Aviso::Informar,
                _ => Aviso::Detener,
            },
            orden: Some(k as u32),
        });
    }
    v
}

impl Validacion {
    fn xml(&self, pre: &str) -> String {
        let mut a = format!(" type=\"{}\"", self.clase.xml());
        if self.clase != Clase::Lista && self.clase != Clase::Propia && self.clase != Clase::Cualquiera && self.operador != "between" {
            a += &format!(" operator=\"{}\"", escapar(&self.operador));
        }
        if !matches!(self.aviso, Aviso::Detener) {
            a += if self.aviso == Aviso::Advertir { " errorStyle=\"warning\"" } else { " errorStyle=\"information\"" };
        }
        if self.en_blanco {
            a += " allowBlank=\"1\"";
        }
        if self.clase == Clase::Lista && !self.desplegable {
            a += " showDropDown=\"1\"";
        }
        if let Some((t, m)) = &self.entrada {
            a += &format!(" showInputMessage=\"1\" promptTitle=\"{}\" prompt=\"{}\"", escapar(t), escapar(m));
        }
        if self.clase != Clase::Cualquiera {
            a += " showErrorMessage=\"1\"";
        }
        if let Some((t, m)) = &self.error {
            a += &format!(" errorTitle=\"{}\" error=\"{}\"", escapar(t), escapar(m));
        }
        a += &format!(" sqref=\"{}\"", self.rangos.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" "));
        let mut dentro = String::new();
        if self.clase != Clase::Cualquiera && !self.f1.is_empty() {
            dentro += &format!("<{pre}formula1>{}</{pre}formula1>", escapar(&self.f1));
            if matches!(self.operador.as_str(), "between" | "notBetween") && !matches!(self.clase, Clase::Lista | Clase::Propia) {
                dentro += &format!("<{pre}formula2>{}</{pre}formula2>", escapar(&self.f2));
            }
        }
        if dentro.is_empty() {
            format!("<{pre}dataValidation{a}/>")
        } else {
            format!("<{pre}dataValidation{a}>{dentro}</{pre}dataValidation>")
        }
    }
    fn ancla(&self) -> (u32, u32) {
        (self.rangos.iter().map(|g| g.f0).min().unwrap_or(0), self.rangos.iter().map(|g| g.c0).min().unwrap_or(0))
    }
    /// Valores de la lista: los escritos entre comillas o los de un rango.
    pub fn opciones(&self, l: &Libro, h: &Hoja) -> Vec<String> {
        if self.clase != Clase::Lista {
            return vec![];
        }
        let f = self.f1.trim();
        if let Some(t) = f.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            return t.replace("\"\"", "\"").split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(MAX_LISTA).collect();
        }
        let Some((hoja, r)) = referencia(l, h, f, 0) else { return vec![] };
        hoja.en_rango(r).filter(|(_, c)| c.tipo != Tipo::Vacia).map(|(_, c)| l.texto(hoja, c).formateado.texto).filter(|s| !s.is_empty()).take(MAX_LISTA).collect()
    }
    /// ¿Vale ese valor en esa celda?
    pub fn cumple(&self, l: &Libro, h: &Hoja, (f, c): (u32, u32), v: &Valor) -> bool {
        let vacio = matches!(v, Valor::Vacio) || matches!(v, Valor::Txt(t) if t.is_empty());
        if vacio {
            return true;
        }
        let x = Ctx::nuevo(l, h, (f, c), self.ancla());
        let eval = |s: &str| compilar(s).map(|e| x.eval(&e));
        match self.clase {
            Clase::Cualquiera => true,
            Clase::Lista => {
                let t = match v {
                    Valor::Num(n) => ooxml::formato::general(*n, 15).replace('.', ","),
                    Valor::Txt(t) => t.clone(),
                    Valor::Log(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
                    _ => return false,
                };
                let ops = self.opciones(l, h);
                let n = v.num().filter(|_| matches!(v, Valor::Num(_)));
                ops.iter().any(|o| o.eq_ignore_ascii_case(&t) || n.is_some_and(|n| crate::entrada::numero(o, 0., l.f1904).is_some_and(|x| x.0 == n)))
            }
            Clase::Propia => eval(&self.f1).is_some_and(|r| r.verdad()),
            _ => {
                let y = match (self.clase, v) {
                    (Clase::Longitud, Valor::Num(n)) => ooxml::formato::general(*n, 15).chars().count() as f64,
                    (Clase::Longitud, Valor::Txt(t)) => t.chars().count() as f64,
                    (Clase::Longitud, Valor::Log(b)) => if *b { 9. } else { 5. },
                    (_, Valor::Num(n)) => *n,
                    _ => return false,
                };
                if self.clase == Clase::Entero && y.fract() != 0. {
                    return false;
                }
                if self.clase == Clase::Hora && !(0. ..1.).contains(&y) {
                    return false;
                }
                let (Some(a), b) = (eval(&self.f1), eval(&self.f2)) else { return false };
                let y = Valor::Num(y);
                let ca = comparar(&y, &a);
                let entre = |b: Option<Valor>| ca.is_some_and(|o| o != Ordering::Less) && b.as_ref().and_then(|b| comparar(&y, b)).is_some_and(|o| o != Ordering::Greater);
                match self.operador.as_str() {
                    "equal" => ca == Some(Ordering::Equal),
                    "notEqual" => ca.is_some_and(|o| o != Ordering::Equal),
                    "greaterThan" => ca == Some(Ordering::Greater),
                    "lessThan" => ca == Some(Ordering::Less),
                    "greaterThanOrEqual" => matches!(ca, Some(Ordering::Greater | Ordering::Equal)),
                    "lessThanOrEqual" => matches!(ca, Some(Ordering::Less | Ordering::Equal)),
                    "notBetween" => !entre(b),
                    _ => entre(b),
                }
            }
        }
    }
}

/// Rango al que se refiere el texto: `A1:A5`, `Hoja2!$A$1:$A$9` o un nombre definido.
fn referencia<'a>(l: &'a Libro, h: &'a Hoja, f: &str, prof: u8) -> Option<(&'a Hoja, Rango)> {
    let f = f.trim().trim_start_matches('=');
    let (hoja, r) = match f.rsplit_once('!') {
        Some((n, r)) => (Some(n.trim_matches('\'').replace("''", "'")), r),
        None => (None, f),
    };
    let r = r.replace('$', "");
    if let Some(g) = Rango::leer(&r) {
        let h = match hoja {
            Some(n) => &*l.hojas[l.indice_hoja(&n)?],
            None => h,
        };
        return Some((h, g));
    }
    // Un nombre definido, como mucho dos veces seguidas.
    let n = l.nombres.iter().find(|n| n.nombre.eq_ignore_ascii_case(f))?;
    (prof < 2).then(|| referencia(l, h, &n.formula, prof + 1)).flatten()
}

/// Lo que queda de `a` al quitarle `b`, en rectángulos.
pub fn restar(a: Rango, b: Rango) -> Vec<Rango> {
    if b.f0 > a.f1 || b.f1 < a.f0 || b.c0 > a.c1 || b.c1 < a.c0 {
        return vec![a];
    }
    let mut v = vec![];
    if b.f0 > a.f0 {
        v.push(Rango { f1: b.f0 - 1, ..a });
    }
    if b.f1 < a.f1 {
        v.push(Rango { f0: b.f1 + 1, ..a });
    }
    let (f0, f1) = (a.f0.max(b.f0), a.f1.min(b.f1));
    if b.c0 > a.c0 {
        v.push(Rango { f0, f1, c0: a.c0, c1: b.c0 - 1 });
    }
    if b.c1 < a.c1 {
        v.push(Rango { f0, f1, c0: b.c1 + 1, c1: a.c1 });
    }
    v
}

impl Hoja {
    /// La validación de una celda.
    pub fn validacion(&self, f: u32, c: u32) -> Option<&Validacion> {
        self.validaciones.iter().find(|v| v.rangos.iter().any(|r| r.contiene(f, c)))
    }
}

impl Editor {
    /// Pone (o quita, sin `v`) la validación de un rango, quitándoselo a las que había.
    pub fn validar(&mut self, l: &mut Libro, i: usize, r: Rango, v: Option<Validacion>) -> R<()> {
        if i >= l.hojas.len() {
            return Err("No existe esa hoja".into());
        }
        if l.hojas[i].protegida {
            return Err("La hoja está protegida".into());
        }
        let mut lista: Vec<Validacion> = vec![];
        for x in &l.hojas[i].validaciones {
            let rangos: Vec<Rango> = x.rangos.iter().flat_map(|g| restar(*g, r)).collect();
            if rangos.is_empty() {
                continue;
            }
            let mut y = x.clone();
            y.rangos = rangos;
            lista.push(y);
        }
        if lista.iter().map(|x| x.rangos.len()).sum::<usize>() > 10_000 {
            return Err("Son demasiados trozos de validación".into());
        }
        if let Some(mut v) = v {
            v.rangos = vec![r];
            v.orden = None;
            lista.push(v);
        }
        self.entero(l, (i, r), |s, l| {
            s.volcar(l)?;
            let parte = s.partes[i].clone();
            let x = crate::trozos::texto(&s.paquete.parte(&parte).map_err(err)?).map_err(err)?;
            let (n, nodo) = alrededor(
                &x,
                |a, pre| {
                    let viejas: Vec<Elem> = a.raiz.hijo("dataValidations").map(|d| d.elems().filter(|e| e.es("dataValidation")).cloned().collect()).unwrap_or_default();
                    let bloque = a.raiz.hijo("dataValidations").map(|b| b.sin_hijos());
                    a.raiz.quitar("dataValidations");
                    if lista.is_empty() {
                        return Ok(None);
                    }
                    let mut b = match bloque {
                        Some(b) => a.copia(&b),
                        None => a.nuevo(&format!("{pre}dataValidations")),
                    };
                    for v in &lista {
                        let e = match v.orden.and_then(|o| viejas.get(o as usize)) {
                            Some(e) => {
                                let mut e = a.copia(e);
                                // El rango puede ir en un atributo o, en Excel 2010, en un hijo.
                                e.quitar("sqref");
                                e.poner_atr("sqref", &v.rangos.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" "));
                                e
                            }
                            None => a.de_texto(&v.xml(pre)),
                        };
                        b.hijos.push(Hijo::E(e));
                    }
                    b.poner_atr("count", &lista.len().to_string());
                    let nodo = b.a_nodo();
                    insertar(&mut a.raiz, b, ORDEN);
                    Ok(Some(nodo))
                },
                |f, _| Ok(f.to_string()),
            )
            .map_err(err)?;
            s.paquete.poner(&parte, n.into_bytes());
            Arc::make_mut(&mut l.hojas[i]).validaciones = nodo.map(|n| leer(&n)).unwrap_or_default();
            Ok(())
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn libro(extra: &str) -> (Editor, Libro) {
        let mut q = crate::nuevo::plantilla("Hoja1");
        let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let filas: String = ["uno", "dos", "tres"].iter().enumerate().map(|(i, t)| format!("<row r=\"{}\"><c r=\"E{}\" t=\"inlineStr\"><is><t>{t}</t></is></c></row>", i + 1, i + 1)).collect();
        let s = s.replace("<sheetData/>", &format!("<sheetData>{filas}</sheetData>{extra}"));
        q.poner("xl/worksheets/sheet1.xml", s.into_bytes());
        let l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        (Editor::de_paquete(q).unwrap(), l)
    }
    fn releer(e: &mut Editor, l: &Libro) -> Libro {
        let b = e.bytes(l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        Libro::de_paquete(&mut q, &mut |_| {}).unwrap()
    }

    #[test]
    fn restar_rangos() {
        let r = |s| Rango::leer(s).unwrap();
        assert_eq!(restar(r("A1:C3"), r("B2")), vec![r("A1:C1"), r("A3:C3"), r("A2"), r("C2")]);
        assert_eq!(restar(r("A1:A3"), r("A1:A3")), vec![]);
        assert_eq!(restar(r("A1:A3"), r("C1")), vec![r("A1:A3")]);
    }

    #[test]
    fn listas_numeros_y_guardado() {
        let dv = "<dataValidations count=\"1\"><dataValidation type=\"whole\" operator=\"between\" allowBlank=\"1\" showErrorMessage=\"1\" errorTitle=\"Ojo\" error=\"De 1 a 10\" sqref=\"A1:A5\"><formula1>1</formula1><formula2>10</formula2></dataValidation></dataValidations>";
        let (mut e, mut l) = libro(dv);
        let h = l.hojas[0].clone();
        let v = h.validacion(2, 0).unwrap();
        assert_eq!((v.clase, v.error.clone()), (Clase::Entero, Some(("Ojo".into(), "De 1 a 10".into()))));
        assert!(v.cumple(&l, &h, (2, 0), &Valor::Num(3.)));
        assert!(!v.cumple(&l, &h, (2, 0), &Valor::Num(3.5)));
        assert!(!v.cumple(&l, &h, (2, 0), &Valor::Num(11.)));
        assert!(!v.cumple(&l, &h, (2, 0), &Valor::Txt("x".into())));
        // Una lista de un rango en B2, que parte la de A en dos.
        let lista = Validacion { clase: Clase::Lista, f1: "$E$1:$E$3".into(), desplegable: true, entrada: Some(("Elige".into(), "Uno de la lista".into())), ..Default::default() };
        e.validar(&mut l, 0, Rango::leer("A3:B3").unwrap(), Some(lista)).unwrap();
        let h = l.hojas[0].clone();
        assert_eq!(h.validaciones.len(), 2);
        assert_eq!(h.validacion(2, 0).unwrap().clase, Clase::Lista);
        assert_eq!(h.validacion(3, 0).unwrap().clase, Clase::Entero);
        let x = h.validacion(2, 1).unwrap();
        assert_eq!(x.opciones(&l, &h), ["uno", "dos", "tres"]);
        assert!(x.cumple(&l, &h, (2, 1), &Valor::Txt("DOS".into())));
        assert!(!x.cumple(&l, &h, (2, 1), &Valor::Txt("cuatro".into())));
        let r = releer(&mut e, &l);
        let h = &r.hojas[0];
        assert_eq!(h.validaciones.len(), 2);
        assert_eq!(h.validacion(4, 0).unwrap().error.as_ref().unwrap().1, "De 1 a 10");
        assert_eq!(h.validacion(2, 1).unwrap().entrada.as_ref().unwrap().0, "Elige");
        // Quitarla y deshacer.
        e.validar(&mut l, 0, Rango::leer("A1:Z100").unwrap(), None).unwrap();
        assert!(l.hojas[0].validaciones.is_empty());
        assert!(releer(&mut e, &l).hojas[0].validaciones.is_empty());
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(l.hojas[0].validaciones.len(), 2);
        assert_eq!(releer(&mut e, &l).hojas[0].validaciones.len(), 2);
    }

    #[test]
    fn listas_escritas_y_longitud() {
        let (_, l) = libro("");
        let h = &l.hojas[0];
        let v = Validacion { clase: Clase::Lista, f1: "\"sí,no, quizá\"".into(), ..Default::default() };
        assert_eq!(v.opciones(&l, h), ["sí", "no", "quizá"]);
        let n = Validacion { clase: Clase::Longitud, operador: "lessThanOrEqual".into(), f1: "3".into(), ..Default::default() };
        assert!(n.cumple(&l, h, (0, 0), &Valor::Txt("abc".into())));
        assert!(!n.cumple(&l, h, (0, 0), &Valor::Txt("abcd".into())));
        let p = Validacion { clase: Clase::Propia, f1: "A1>2".into(), ..Default::default() };
        assert!(!p.cumple(&l, h, (0, 0), &Valor::Num(5.)));
    }
}
