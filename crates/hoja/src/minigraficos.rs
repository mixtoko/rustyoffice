//! Minigráficos (sparklines) de Excel 2010: viven en la extensión de la hoja.
use crate::{referencia, Libro, Rango, Tipo};
use ooxml::tema::Color;
use ooxml::xml::Nodo;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Clase {
    Linea,
    Columna,
    /// Ganancia o pérdida: barras iguales arriba o abajo.
    Ganancia,
}

/// Lo que comparten los minigráficos de un grupo.
#[derive(Clone, Debug)]
pub struct Grupo {
    pub clase: Clase,
    pub serie: Color,
    pub negativo: Option<Color>,
    pub marcadores: Option<Color>,
    pub alto: Option<Color>,
    pub bajo: Option<Color>,
    pub primero: Option<Color>,
    pub ultimo: Option<Color>,
    pub eje: Option<Color>,
    /// Grosor de la línea, en puntos.
    pub grosor: f32,
    /// Mínimo y máximo fijos del eje vertical.
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Minigrafico {
    pub celda: (u32, u32),
    /// Hoja de los datos; sin ella, la misma.
    pub hoja: Option<String>,
    pub datos: Rango,
    pub grupo: Arc<Grupo>,
}

const MAX: usize = 100_000;

/// Lee los `sparklineGroup` de una extensión.
pub fn leer(n: &Nodo, color: &dyn Fn(&Nodo) -> Option<Color>) -> Vec<Minigrafico> {
    let mut v = vec![];
    n.recorrer(&mut |g| {
        if !g.es("sparklineGroup") || v.len() >= MAX {
            return;
        }
        let si = |k: &str| g.atr(k).is_some_and(|x| x == "1" || x == "true");
        let c = |k: &str| g.hijo(k).and_then(color);
        let custom = |k: &str| g.atr(k).filter(|_| g.atr(&format!("{}AxisType", &k[6..].to_lowercase())) == Some("custom")).and_then(|x| x.parse().ok());
        let grupo = Arc::new(Grupo {
            clase: match g.atr("type") {
                Some("column") => Clase::Columna,
                Some("stacked") => Clase::Ganancia,
                _ => Clase::Linea,
            },
            serie: c("colorSeries").unwrap_or(0x376092),
            negativo: c("colorNegative").filter(|_| si("negative")),
            marcadores: c("colorMarkers").filter(|_| si("markers")),
            alto: c("colorHigh").filter(|_| si("high")),
            bajo: c("colorLow").filter(|_| si("low")),
            primero: c("colorFirst").filter(|_| si("first")),
            ultimo: c("colorLast").filter(|_| si("last")),
            eje: c("colorAxis").filter(|_| si("displayXAxis")),
            grosor: g.num::<f32>("lineWeight").unwrap_or(0.75).clamp(0.25, 6.),
            min: custom("manualMin"),
            max: custom("manualMax"),
        });
        let Some(lista) = g.hijo("sparklines") else { return };
        for s in lista.todos("sparkline") {
            let (Some(f), Some(r)) = (s.hijo("f"), s.hijo("sqref")) else { continue };
            let Some(celda) = referencia(r.texto.trim()) else { continue };
            let f = f.texto.trim();
            let (hoja, rango) = match f.rsplit_once('!') {
                Some((h, r)) => (Some(h.trim_matches('\'').replace("''", "'")), r),
                None => (None, f),
            };
            let Some(datos) = Rango::leer(&rango.replace('$', "")) else { continue };
            v.push(Minigrafico { celda, hoja, datos, grupo: grupo.clone() });
        }
    });
    v.sort_by_key(|m| m.celda);
    v
}

impl crate::Hoja {
    pub fn minigrafico(&self, f: u32, c: u32) -> Option<&Minigrafico> {
        let v = &self.minigraficos;
        v.binary_search_by_key(&(f, c), |m| m.celda).ok().map(|i| &v[i])
    }
}

impl Minigrafico {
    /// Los valores, en orden; los que no son números, vacíos. Como mucho 1000.
    pub fn valores(&self, l: &Libro, actual: usize) -> Vec<Option<f64>> {
        let h = match &self.hoja {
            Some(n) => l.hojas.iter().find(|h| h.nombre.eq_ignore_ascii_case(n)),
            None => l.hojas.get(actual),
        };
        let Some(h) = h else { return vec![] };
        let r = self.datos;
        let fila = r.f0 == r.f1;
        let n = if fila { r.c1 - r.c0 + 1 } else { r.f1 - r.f0 + 1 }.min(1000);
        (0..n)
            .map(|i| {
                let (f, c) = if fila { (r.f0, r.c0 + i) } else { (r.f0 + i, r.c0) };
                h.celda(f, c).filter(|x| x.tipo == Tipo::Num).map(|x| f64::from_bits(x.dato)).filter(|x| x.is_finite())
            })
            .collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lee_grupos() {
        let x = r#"<extLst><ext><x14:sparklineGroups><x14:sparklineGroup type="column" negative="1" displayXAxis="1"><x14:colorSeries rgb="FF376092"/><x14:colorNegative rgb="FFD00000"/><x14:colorAxis rgb="FF000000"/><x14:sparklines><x14:sparkline><xm:f>'Mi hoja'!A1:E1</xm:f><xm:sqref>F1</xm:sqref></x14:sparkline><x14:sparkline><xm:f>A2:E2</xm:f><xm:sqref>F2</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup><x14:sparklineGroup><x14:sparklines><x14:sparkline><xm:f>basura</xm:f><xm:sqref>F3</xm:sqref></x14:sparkline></x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst>"#;
        let n = Nodo::leer(x.as_bytes()).unwrap();
        let v = leer(&n, &|c| c.atr("rgb").and_then(ooxml::tema::hex));
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].celda, (0, 5));
        assert_eq!(v[0].hoja.as_deref(), Some("Mi hoja"));
        assert_eq!(v[1].datos, Rango::leer("A2:E2").unwrap());
        assert_eq!(v[0].grupo.clase, Clase::Columna);
        assert_eq!(v[0].grupo.negativo, Some(0xD00000));
        assert!(v[0].grupo.eje.is_some() && v[0].grupo.marcadores.is_none());
    }
}
