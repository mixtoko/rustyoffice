//! How a sheet is printed: scale or fit to pages, rows and columns repeated on every page,
//! and manual page breaks.
use super::*;

const MODO: u8 = 1;
const ESCALA: u8 = 2;
const ANCHO: u8 = 3;
const ALTO: u8 = 4;
const FILAS: u8 = 5;
const COLUMNAS: u8 = 6;

/// `1:2`, `$3` or empty: rows, from 0.
fn leer_filas(s: &str) -> Result<Option<(u32, u32)>, String> {
    let t = s.trim().replace('$', "");
    if t.is_empty() {
        return Ok(None);
    }
    let (a, b) = t.split_once(':').unwrap_or((&t, &t));
    let n = |x: &str| x.trim().parse::<u32>().ok().filter(|n| *n >= 1 && *n <= ::hoja::MAX_FILAS);
    match (n(a), n(b)) {
        (Some(a), Some(b)) => Ok(Some((a.min(b) - 1, a.max(b) - 1))),
        _ => Err("Escribe las filas así: 1:2".into()),
    }
}
/// `A:B`, `$C` or empty: columns, from 0.
fn leer_columnas(s: &str) -> Result<Option<(u32, u32)>, String> {
    let t = s.trim().replace('$', "");
    if t.is_empty() {
        return Ok(None);
    }
    let (a, b) = t.split_once(':').unwrap_or((&t, &t));
    let n = |x: &str| Some(x.trim()).filter(|x| !x.is_empty() && x.chars().all(|c| c.is_ascii_alphabetic())).and_then(|x| ::hoja::referencia(&format!("{x}1"))).map(|r| r.1);
    match (n(a), n(b)) {
        (Some(a), Some(b)) => Ok(Some((a.min(b), a.max(b)))),
        _ => Err("Escribe las columnas así: A:B".into()),
    }
}

struct Impresion {
    hoja: usize,
    nombre: String,
    /// Actual size, a scale, or fit to pages.
    modo: usize,
}
impl Contenido for Impresion {
    fn titulo(&self) -> String {
        trf!("Impresión de «{}»", self.nombre)
    }
    fn ancho(&self) -> f32 {
        500.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let tr = |s: &str| crate::idioma::tr(s).to_string();
        let rot = |s: &str| vec![Control::Rotulo(s.into())];
        let mut izq = vec![rot("Tamaño")];
        let mut der = vec![vec![Control::Desplegable { id: MODO, ancho: 220., opciones: vec![tr("Tamaño real"), tr("Escala"), tr("Ajustar a páginas")], elegida: self.modo }]];
        match self.modo {
            1 => {
                izq.push(rot("Escala (%)"));
                der.push(vec![Control::Campo { id: ESCALA, ancho: 80. }]);
            }
            2 => {
                izq.extend([rot("Páginas de ancho"), rot("Páginas de alto")]);
                der.extend([vec![Control::Campo { id: ANCHO, ancho: 80. }, Control::Tenue("vacío: las que hagan falta".into())], vec![Control::Campo { id: ALTO, ancho: 80. }]]);
            }
            _ => {}
        }
        izq.extend([rot("Filas que se repiten"), rot("Columnas que se repiten")]);
        der.extend([
            vec![Control::Campo { id: FILAS, ancho: 120. }, Control::Tenue("por ejemplo, 1:2".into())],
            vec![Control::Campo { id: COLUMNAS, ancho: 120. }, Control::Tenue("por ejemplo, A:B".into())],
        ]);
        vec![vec![Control::Columna(180., izq), Control::Columna(290., der)]]
    }
    fn tocar(&mut self, _: &mut App, _: &mut Dialogo, a: Act) {
        if let Act::Elegir(MODO, i) = a {
            self.modo = (i as usize).min(2);
        }
    }
    fn aceptar(&mut self, app: &mut App, d: &mut Dialogo) -> Result<(), String> {
        let num = |id: u8| -> Result<Option<f32>, String> {
            let t = d.texto(id).trim().trim_end_matches('%').trim().to_string();
            if t.is_empty() {
                return Ok(None);
            }
            ::hoja::entrada::numero(&t, 0., false).map(|n| Some(n.0 as f32)).ok_or_else(|| "Escribe un número".to_string())
        };
        let (ajustar, escala) = match self.modo {
            1 => (None, num(ESCALA)?.ok_or("Escribe la escala")? / 100.),
            2 => {
                let p = |id| num(id).map(|n| n.map_or(0, |n| n.round().max(0.) as u32));
                (Some((p(ANCHO)?, p(ALTO)?)), 1.)
            }
            _ => (None, 1.),
        };
        let (filas, cols) = (leer_filas(d.texto(FILAS))?, leer_columnas(d.texto(COLUMNAS))?);
        let i = self.hoja;
        app.editar(|e, v| {
            e.ajustar_paginas(&mut v.libro, i, ajustar, escala)?;
            e.titulos_impresion(&mut v.libro, i, filas, cols)
        })
        .ok_or_else(|| condicional::nota(app))?;
        Ok(())
    }
}

impl App {
    pub(in super::super) fn abrir_impresion_hoja(&mut self) {
        if !self.poder_editar() || !self.confirmar_celda(0, 0) {
            return;
        }
        let Some(v) = self.vista_hoja() else { return };
        let (i, Some(h)) = (v.idx, v.hoja()) else { return };
        let im = &h.impresion;
        let modo = if im.ajustar.is_some() { 2 } else if im.escala != 1. { 1 } else { 0 };
        let (an, al) = im.ajustar.map_or((String::new(), String::new()), |(a, b)| ([a, b].map(|n| if n == 0 { String::new() } else { n.to_string() })).into());
        let filas = v.libro.zona_impresa(i).1.map_or(String::new(), |(a, b)| format!("{}:{}", a + 1, b + 1));
        let cols = v.libro.columnas_impresas(i).map_or(String::new(), |(a, b)| format!("{}:{}", ::hoja::letras(a), ::hoja::letras(b)));
        let escala = format!("{}", (im.escala * 100.).round());
        let d = Impresion { hoja: i, nombre: h.nombre.clone(), modo };
        self.abrir_dialogo(Box::new(d), vec![(ESCALA, escala), (ANCHO, an), (ALTO, al), (FILAS, filas), (COLUMNAS, cols)], FILAS);
    }
    /// Data menu entries for the page breaks at the cursor.
    pub(in super::super) fn opciones_saltos(&mut self) -> Vec<barra::Opcion> {
        let Some((_, _, (f, c))) = self.activa() else { return vec![] };
        let Some(h) = self.vista_hoja().and_then(|v| v.hoja()) else { return vec![] };
        let (sf, sc) = (h.impresion.saltos.0.contains(&f), h.impresion.saltos.1.contains(&c));
        let hace = |a: datos::HaceHoja| Accion::Dialogo(Act::HacerHoja(a));
        let mut v = vec![];
        if f > 0 {
            v.push(op(if sf { "Quitar el salto de página de esta fila" } else { "Salto de página antes de esta fila" }, "", hace(datos::HaceHoja::Salto(true, !sf))));
        }
        if c > 0 {
            v.push(op(if sc { "Quitar el salto de página de esta columna" } else { "Salto de página antes de esta columna" }, "", hace(datos::HaceHoja::Salto(false, !sc))));
        }
        v
    }
    pub(in super::super) fn poner_salto(&mut self, filas: bool, poner: bool) {
        let Some((i, _, (f, c))) = self.activa() else { return };
        let n = if filas { f } else { c };
        self.editar(|e, v| e.salto_pagina(&mut v.libro, i, filas, n, poner));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn filas_y_columnas_escritas() {
        assert_eq!(leer_filas(" $1:$3 "), Ok(Some((0, 2))));
        assert_eq!(leer_filas("4"), Ok(Some((3, 3))));
        assert_eq!(leer_filas(""), Ok(None));
        assert!(leer_filas("a:b").is_err() && leer_filas("0").is_err());
        assert_eq!(leer_columnas("b:a"), Ok(Some((0, 1))));
        assert_eq!(leer_columnas("$C"), Ok(Some((2, 2))));
        assert!(leer_columnas("1:2").is_err());
    }
}
