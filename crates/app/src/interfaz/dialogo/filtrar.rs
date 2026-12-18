//! Standard filter: one or two conditions on a column, or its largest or smallest values.
use super::*;
use ::hoja::filtro::{Comparar, Condicion, Criterio};
use ::hoja::Rango;

/// What the condition lists offer, in order.
const CONDICIONES: [&str; 12] = [
    "es igual a",
    "no es igual a",
    "es mayor que",
    "es mayor o igual que",
    "es menor que",
    "es menor o igual que",
    "empieza por",
    "no empieza por",
    "termina en",
    "no termina en",
    "contiene",
    "no contiene",
];
/// Only for the first condition: they take a number of items or a percent.
const MEJORES: [&str; 4] = ["los N mayores", "los N menores", "el N % mayor", "el N % menor"];

const COLUMNA: u8 = 1;
const OP1: u8 = 2;
const V1: u8 = 3;
const UNION: u8 = 4;
const OP2: u8 = 5;
const V2: u8 = 6;
const QUITAR: u8 = 20;

/// `*`, `?` and `~` typed by the user are themselves, not wildcards.
fn escapar(s: &str) -> String {
    s.chars().fold(String::new(), |mut o, c| {
        if matches!(c, '*' | '?' | '~') {
            o.push('~');
        }
        o.push(c);
        o
    })
}
/// The opposite of [`escapar`], if `s` has no wildcard of its own.
fn sin_escapar(s: &str) -> Option<String> {
    let mut o = String::new();
    let mut c = s.chars();
    while let Some(x) = c.next() {
        match x {
            '~' => o.push(c.next()?),
            '*' | '?' => return None,
            x => o.push(x),
        }
    }
    Some(o)
}

/// The entry of [`CONDICIONES`] and the value as typed, for a condition of the file.
fn leer(k: &Condicion) -> (usize, String) {
    let v = k.valor.as_str();
    let igual = k.op == Comparar::Igual;
    let simple = |op: usize| (op, sin_escapar(v).unwrap_or_else(|| v.to_string()));
    match k.op {
        Comparar::Igual | Comparar::Distinto => {
            let base = if igual { 0 } else { 1 };
            let dentro = v.strip_prefix('*').and_then(|r| r.strip_suffix('*')).filter(|r| !r.ends_with('~')).and_then(sin_escapar);
            if let Some(r) = dentro {
                return (if igual { 10 } else { 11 }, r);
            }
            if let Some(r) = v.strip_suffix('*').filter(|r| !r.ends_with('~')).and_then(sin_escapar) {
                return (if igual { 6 } else { 7 }, r);
            }
            if let Some(r) = v.strip_prefix('*').and_then(sin_escapar) {
                return (if igual { 8 } else { 9 }, r);
            }
            // A pattern of its own (`a?c`) stays as it is.
            (base, v.to_string())
        }
        Comparar::Mayor => simple(2),
        Comparar::MayorIgual => simple(3),
        Comparar::Menor => simple(4),
        Comparar::MenorIgual => simple(5),
    }
}

/// The condition for an entry of [`CONDICIONES`] and what the user typed.
fn condicion(op: usize, texto: &str) -> Condicion {
    let t = texto.trim();
    // Numbers are written as the file has them, with a point.
    let numero = || ::hoja::entrada::numero(t, 0., false).map(|n| n.0.to_string());
    let (op, valor) = match op {
        0 => (Comparar::Igual, numero().unwrap_or_else(|| t.to_string())),
        1 => (Comparar::Distinto, numero().unwrap_or_else(|| t.to_string())),
        2 => (Comparar::Mayor, numero().unwrap_or_else(|| t.to_string())),
        3 => (Comparar::MayorIgual, numero().unwrap_or_else(|| t.to_string())),
        4 => (Comparar::Menor, numero().unwrap_or_else(|| t.to_string())),
        5 => (Comparar::MenorIgual, numero().unwrap_or_else(|| t.to_string())),
        6 => (Comparar::Igual, format!("{}*", escapar(t))),
        7 => (Comparar::Distinto, format!("{}*", escapar(t))),
        8 => (Comparar::Igual, format!("*{}", escapar(t))),
        9 => (Comparar::Distinto, format!("*{}", escapar(t))),
        10 => (Comparar::Igual, format!("*{}*", escapar(t))),
        _ => (Comparar::Distinto, format!("*{}*", escapar(t))),
    };
    Condicion { op, valor }
}

struct Estandar {
    hoja: usize,
    /// The columns of the filter and their titles.
    columnas: Vec<(u32, String)>,
    col: usize,
    /// The range that gets a filter, when it has none yet.
    nuevo: Option<Rango>,
    op1: usize,
    y: bool,
    /// 0 is none.
    op2: usize,
}
impl Estandar {
    fn criterio(&self, d: &Dialogo) -> Result<Criterio, String> {
        let (v1, v2) = (d.texto(V1).trim().to_string(), d.texto(V2).trim().to_string());
        if self.op1 >= CONDICIONES.len() {
            let k = self.op1 - CONDICIONES.len();
            let n = ::hoja::entrada::numero(&v1, 0., false).map(|x| x.0).filter(|n| n.fract() == 0.).ok_or("Escribe cuántos, con un número entero")?;
            return Ok(Criterio::Mejores { arriba: k % 2 == 0, porcentaje: k >= 2, n });
        }
        let mut lista = vec![condicion(self.op1, &v1)];
        if self.op2 > 0 {
            lista.push(condicion(self.op2 - 1, &v2));
        }
        Ok(Criterio::Condiciones { y: self.y, lista })
    }
    /// Takes what the column has now; returns the two values to type.
    fn poner(&mut self, app: &mut App) -> (String, String) {
        let (mut op1, mut op2, mut y, mut v1, mut v2) = (0, 0, true, String::new(), String::new());
        let col = self.columnas.get(self.col).map(|c| c.0);
        let k = app.vista_hoja().and_then(|v| v.hoja()).and_then(|h| h.filtro.as_ref().and_then(|g| col.and_then(|c| g.criterios.get(&c).cloned())));
        match k {
            Some(Criterio::Condiciones { y: yy, lista }) if !lista.is_empty() => {
                (op1, v1) = leer(&lista[0]);
                if let Some(k) = lista.get(1) {
                    let (o, v) = leer(k);
                    (op2, v2) = (o + 1, v);
                }
                y = yy;
            }
            Some(Criterio::Mejores { arriba, porcentaje, n }) => {
                op1 = CONDICIONES.len() + (!arriba) as usize + 2 * porcentaje as usize;
                v1 = n.to_string();
            }
            _ => {}
        }
        (self.op1, self.op2, self.y) = (op1, op2, y);
        (v1, v2)
    }
}
impl Contenido for Estandar {
    fn titulo(&self) -> String {
        "Filtro estándar".into()
    }
    fn ancho(&self) -> f32 {
        540.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::idioma::tr(s).to_string();
        let mut ops1: Vec<String> = CONDICIONES.iter().map(|s| tr(s)).collect();
        ops1.extend(MEJORES.iter().map(|s| tr(s)));
        let mut ops2 = vec![tr("(ninguna)")];
        ops2.extend(CONDICIONES.iter().map(|s| tr(s)));
        let des = |id, ancho, opciones, elegida| Control::Desplegable { id, ancho, opciones, elegida };
        let mejores = self.op1 >= CONDICIONES.len();
        let mut v = vec![
            vec![Control::Rotulo("Columna".into()), des(COLUMNA, 300., self.columnas.iter().map(|c| c.1.clone()).collect(), self.col)],
            vec![des(OP1, 220., ops1, self.op1), Control::Campo { id: V1, ancho: 280. }],
        ];
        if !mejores {
            v.push(vec![des(UNION, 220., vec![tr("y además"), tr("o bien")], (!self.y) as usize)]);
            v.push(vec![des(OP2, 220., ops2, self.op2), Control::Campo { id: V2, ancho: 280. }]);
        }
        v.push(vec![Control::Tenue("En los textos, * es cualquier texto y ? cualquier letra con «es igual a» y «no es igual a».".into())]);
        v.push(vec![Control::Boton { id: QUITAR, texto: "Quitar el filtro de esta columna".into() }]);
        v
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(COLUMNA, i) if (i as usize) < self.columnas.len() => {
                self.col = i as usize;
                let (v1, v2) = self.poner(app);
                d.poner(V1, &v1);
                d.poner(V2, &v2);
            }
            Act::Elegir(OP1, i) => self.op1 = (i as usize).min(CONDICIONES.len() + MEJORES.len() - 1),
            Act::Elegir(UNION, i) => self.y = i == 0,
            Act::Elegir(OP2, i) => self.op2 = (i as usize).min(CONDICIONES.len()),
            Act::Boton(QUITAR) => {
                let (hoja, col) = (self.hoja, self.columnas[self.col].0);
                if self.nuevo.is_none() && app.editar(|e, v| e.filtrar_por(&mut v.libro, hoja, col, None, None)).is_none() {
                    d.nota = Some(condicional::nota(app));
                    return;
                }
                d.cerrar = true;
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let k = self.criterio(d)?;
        let (hoja, col, nuevo) = (self.hoja, self.columnas[self.col].0, self.nuevo);
        app.editar(|e, v| e.filtrar_por(&mut v.libro, hoja, col, Some(k), nuevo)).ok_or_else(|| condicional::nota(app))?;
        Ok(())
    }
}

impl App {
    /// Opens the standard filter on column `col`, or on the cursor's with `u16::MAX`.
    pub(in super::super) fn abrir_estandar(&mut self, col: u16) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some((hoja, r, (f, c))) = self.activa() else { return };
        let Some(v) = self.vista_hoja() else { return };
        let Some(h) = v.hoja() else { return };
        let (rango, nuevo) = match &h.filtro {
            Some(g) => (g.rango, None),
            None => {
                let z = if (r.f0, r.c0) == (r.f1, r.c1) { super::super::hoja::bloque_entero(&h, f, c) } else { r };
                (z, Some(z))
            }
        };
        if rango.f1 <= rango.f0 {
            self.anotar("El filtro necesita una fila de títulos y datos debajo");
            return;
        }
        let l = &v.libro;
        let columnas: Vec<(u32, String)> = (rango.c0..=rango.c1.min(rango.c0 + 255))
            .map(|k| {
                let t = l.visible(&h, rango.f0, k);
                (k, if t.trim().is_empty() { trf!("Columna {}", ::hoja::letras(k)) } else { t })
            })
            .collect();
        let col = if col == u16::MAX { c } else { col as u32 };
        let i = columnas.iter().position(|x| x.0 == col).unwrap_or(0);
        let mut e = Estandar { hoja, columnas, col: i, nuevo, op1: 0, y: true, op2: 0 };
        let (v1, v2) = e.poner(self);
        self.abrir_dialogo(Box::new(e), vec![(V1, v1), (V2, v2)], V1);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn condiciones_de_ida_y_vuelta() {
        for (op, t, valor) in [(0, "1,5", "1.5"), (6, "a*b", "a~*b*"), (10, "rojo", "*rojo*"), (9, "és", "*és"), (11, "x", "*x*"), (0, "a?c", "a?c"), (3, "10", "10")] {
            let k = condicion(op, t);
            assert_eq!(k.valor, valor, "{op} {t}");
            let back = if op == 0 && t.contains('?') { (0, "a?c".to_string()) } else { (op, if op == 0 { valor.into() } else { t.into() }) };
            assert_eq!(leer(&k), back, "{op} {t}");
        }
        assert_eq!(escapar("~a*"), "~~a~*");
        assert_eq!(sin_escapar("~~a~*").as_deref(), Some("~a*"));
        assert_eq!(sin_escapar("a*"), None);
    }
}
