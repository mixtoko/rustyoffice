//! Changing a chart that already exists: kind, data, titles, legend and colors.
//! Titles, legend and colors are edited in its XML; the kind and the data rebuild it.
use crate::edicion::{err, Editor, R};
use crate::objetos::{ancla, chart};
use crate::{Contenido, Libro, Rango};
use ooxml::arbol::{escapar, Arbol, Elem, Hijo};
use ooxml::grafico::{Grafico, Pos, Tipo};
use ooxml::partes::editar;
use ooxml::xml::Nodo;
use std::sync::Arc;

const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const ORDEN_GRAFICO: &[&str] = &["title", "autoTitleDeleted", "pivotFmts", "view3D", "floor", "sideWall", "backWall", "plotArea", "legend", "plotVisOnly", "dispBlanksAs", "showDLblsOverMax", "extLst"];
const ORDEN_EJE: &[&str] = &["axId", "scaling", "delete", "axPos", "majorGridlines", "minorGridlines", "title", "numFmt", "majorTickMark", "minorTickMark", "tickLblPos", "spPr", "txPr", "crossAx", "crosses", "crossesAt"];
const ORDEN_SERIE: &[&str] = &["idx", "order", "tx", "spPr"];

/// What is changed; whatever is `None` is left as it is.
#[derive(Clone, Debug, Default)]
pub struct CambioGrafico {
    /// One of `objetos::GRAFICOS`.
    pub tipo: Option<usize>,
    /// Sheet (by its name, or the same one) and range of the data.
    pub datos: Option<(Option<String>, Rango)>,
    /// Empty removes the title.
    pub titulo: Option<String>,
    pub eje_x: Option<String>,
    pub eje_y: Option<String>,
    /// `Some(None)` removes the legend.
    pub leyenda: Option<Option<Pos>>,
    /// Color of each series, in their order.
    pub colores: Vec<(usize, u32)>,
}

/// Kind from `objetos::GRAFICOS` closest to the chart's own.
pub fn tipo_de(g: &Grafico) -> usize {
    match g.grupos.first().map(|x| x.tipo) {
        Some(Tipo::Barras { horizontal: true }) => 1,
        Some(Tipo::Lineas) => 2,
        Some(Tipo::Area) => 3,
        Some(Tipo::Circular { .. }) => 4,
        Some(Tipo::Dispersion) => 5,
        _ => 0,
    }
}

/// Sheet and range that cover the data of all the series.
pub fn datos_de(g: &Grafico) -> Option<(Option<String>, Rango)> {
    let mut hoja: Option<Option<String>> = None;
    let mut r: Option<Rango> = None;
    for s in g.grupos.iter().flat_map(|x| &x.series) {
        for f in s.refs.iter().flatten() {
            let f = f.trim().trim_start_matches('=').trim_matches(['(', ')']);
            for parte in f.split(',') {
                let (h, x) = match parte.rsplit_once('!') {
                    Some((h, x)) => (Some(h.trim_matches('\'').replace("''", "'")), x),
                    None => (None, parte),
                };
                let g = Rango::leer(&x.replace('$', ""))?;
                match &hoja {
                    Some(a) if !a.as_deref().map(str::to_lowercase).eq(&h.as_deref().map(str::to_lowercase)) => return None,
                    _ => hoja = Some(h),
                }
                r = Some(match r {
                    Some(a) => Rango { f0: a.f0.min(g.f0), c0: a.c0.min(g.c0), f1: a.f1.max(g.f1), c1: a.c1.max(g.c1) },
                    None => g,
                });
            }
        }
    }
    Some((hoja?, r?))
}

fn prefijo(a: &Arbol) -> String {
    let p = a.raiz.prefijo();
    if p.is_empty() { String::new() } else { format!("{p}:") }
}
/// Title with its text, for the chart or for an axis.
fn titulo(a: &mut Arbol, pre: &str, s: &str) -> Elem {
    let parrafos: String = s.lines().map(|l| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escapar(l))).collect();
    a.de_texto(&format!("<{pre}title><{pre}tx><{pre}rich xmlns:a=\"{DML}\"><a:bodyPr/><a:lstStyle/>{parrafos}</{pre}rich></{pre}tx><{pre}overlay val=\"0\"/></{pre}title>"))
}
fn poner_titulo(a: &mut Arbol, s: &str) {
    let pre = prefijo(a);
    let nuevo = (!s.trim().is_empty()).then(|| titulo(a, &pre, s.trim()));
    let auto = a.de_texto(&format!("<{pre}autoTitleDeleted val=\"{}\"/>", if nuevo.is_some() { 0 } else { 1 }));
    let Some(c) = a.raiz.hijo_mut("chart") else { return };
    c.quitar("title");
    c.quitar("autoTitleDeleted");
    if let Some(t) = nuevo {
        crate::volcar::insertar(c, t, ORDEN_GRAFICO);
    }
    crate::volcar::insertar(c, auto, ORDEN_GRAFICO);
}
/// Axes: the horizontal one is the first except in horizontal bar charts.
fn poner_eje(a: &mut Arbol, x: bool, s: &str) {
    let pre = prefijo(a);
    let nuevo = (!s.trim().is_empty()).then(|| titulo(a, &pre, s.trim()));
    let Some(area) = a.raiz.hijo_mut("chart").and_then(|c| c.hijo_mut("plotArea")) else { return };
    let tumbado = area.elems().any(|e| e.es("barChart") && e.hijo("barDir").and_then(|d| d.atr("val")).as_deref() == Some("bar"));
    let ejes: Vec<usize> = area.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(e) if matches!(e.local(), "catAx" | "valAx" | "dateAx"))).map(|(i, _)| i).collect();
    let k = if x != tumbado { 0 } else { 1 };
    let Some(Hijo::E(e)) = ejes.get(k).and_then(|i| area.hijos.get_mut(*i)) else { return };
    e.quitar("title");
    if let Some(t) = nuevo {
        crate::volcar::insertar(e, t, ORDEN_EJE);
    }
}
fn poner_leyenda(a: &mut Arbol, p: Option<Pos>) {
    let pre = prefijo(a);
    let nueva = p.map(|p| {
        let v = match p {
            Pos::Derecha => "r",
            Pos::Izquierda => "l",
            Pos::Arriba => "t",
            Pos::Abajo => "b",
        };
        a.de_texto(&format!("<{pre}legend><{pre}legendPos val=\"{v}\"/><{pre}overlay val=\"0\"/></{pre}legend>"))
    });
    let Some(c) = a.raiz.hijo_mut("chart") else { return };
    // The existing one keeps its formatting; only its place changes.
    match (c.hijo_mut("legend"), nueva) {
        (Some(l), Some(n)) => {
            let pos = n.hijo("legendPos").cloned();
            l.quitar("legendPos");
            if let Some(p) = pos {
                l.hijos.insert(0, Hijo::E(p));
            }
        }
        (None, Some(n)) => crate::volcar::insertar(c, n, ORDEN_GRAFICO),
        (Some(_), None) => {
            c.quitar("legend");
        }
        (None, None) => {}
    }
}
fn poner_color(a: &mut Arbol, k: usize, color: u32) {
    let pre = prefijo(a);
    let relleno = format!("<a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", color & 0xFFFFFF);
    let linea = a.de_texto(&format!("<{pre}spPr xmlns:a=\"{DML}\"><a:ln w=\"28575\" cap=\"rnd\">{relleno}<a:round/></a:ln></{pre}spPr>"));
    let lleno = a.de_texto(&format!("<{pre}spPr xmlns:a=\"{DML}\">{relleno}</{pre}spPr>"));
    let Some(area) = a.raiz.hijo_mut("chart").and_then(|c| c.hijo_mut("plotArea")) else { return };
    let mut n = 0;
    for g in area.elems_mut().filter(|e| e.local().ends_with("Chart")) {
        let es_linea = matches!(g.local(), "lineChart" | "line3DChart" | "scatterChart" | "radarChart");
        for s in g.elems_mut().filter(|e| e.es("ser")) {
            if n == k {
                s.quitar("spPr");
                crate::volcar::insertar(s, if es_linea { linea.clone() } else { lleno.clone() }, ORDEN_SERIE);
                // The markers, in the same color.
                if let Some(m) = s.hijo_mut("marker").and_then(|m| m.hijo_mut("spPr")) {
                    m.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("solidFill")));
                    if let Ok(x) = Arbol::leer(format!("<x xmlns:a=\"{DML}\">{relleno}</x>").as_bytes()) {
                        m.hijos.splice(0..0, x.raiz.hijos);
                    }
                }
                return;
            }
            n += 1;
        }
    }
}

impl Editor {
    /// Chart part that is object `k` of the sheet.
    fn parte_grafico(&mut self, l: &Libro, i: usize, k: usize) -> R<String> {
        let n = l.hojas[i].objetos.get(k).filter(|o| matches!(o.contenido, Contenido::Grafico(_))).ok_or("Eso no es un gráfico")?.n;
        let d = self.dibujo(i).ok_or("no se encuentra el dibujo")?;
        let mut a = Arbol::leer(&self.paquete.parte(&d).map_err(err)?).map_err(err)?;
        let mut id = None;
        if let Some(e) = ancla(&mut a, n) {
            e.recorrer(&mut |x| {
                if x.es("chart") && id.is_none() {
                    id = x.atr("r:id").or_else(|| x.atr("id"));
                }
            });
        }
        let id = id.ok_or("este gráfico no se puede cambiar")?;
        let r = self.paquete.relaciones(&d);
        r.get(&id).filter(|r| !r.externa).map(|r| r.destino.clone()).ok_or_else(|| "no se encuentra el gráfico".into())
    }
    pub fn editar_grafico(&mut self, l: &mut Libro, i: usize, k: usize, c: CambioGrafico) -> R<()> {
        if l.hojas[i].protegida {
            return Err("La hoja está protegida".into());
        }
        let parte = self.parte_grafico(l, i, k)?;
        let Contenido::Grafico(g) = &l.hojas[i].objetos[k].contenido else { return Err("Eso no es un gráfico".into()) };
        let g = g.clone();
        // Rebuild it, if the kind or the data change.
        let nuevo = if c.tipo.is_some_and(|t| t != tipo_de(&g)) || c.datos.is_some() {
            let (hoja, r) = c.datos.clone().or_else(|| datos_de(&g)).ok_or("No se sabe de dónde salen los datos de este gráfico: elige el rango")?;
            let j = match &hoja {
                Some(n) => l.indice_hoja(n).ok_or_else(|| format!("No hay una hoja «{n}»"))?,
                None => i,
            };
            let h = l.hojas[j].clone();
            let r = Rango { f1: r.f1.min(h.usadas.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.usadas.1.max(1) - 1).max(r.c0), ..r };
            Some(chart(l, &h, r, c.tipo.unwrap_or_else(|| tipo_de(&g)))?)
        } else {
            None
        };
        let tema = l.estilos.tema.clone();
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            s.paquete.renovar();
            if let Some(x) = nuevo {
                s.paquete.poner(&parte, x.into_bytes());
                // Whatever it had and was not changed is kept.
                if c.titulo.is_none() {
                    if let Some(t) = &g.titulo {
                        editar(&mut s.paquete, &parte, |a| Ok(poner_titulo(a, t))).map_err(err)?;
                    }
                }
            }
            let b = editar(&mut s.paquete, &parte, |a| {
                if let Some(t) = &c.titulo {
                    poner_titulo(a, t);
                }
                if let Some(t) = &c.eje_x {
                    poner_eje(a, true, t);
                }
                if let Some(t) = &c.eje_y {
                    poner_eje(a, false, t);
                }
                if let Some(p) = c.leyenda {
                    poner_leyenda(a, p);
                }
                for (k, color) in &c.colores {
                    poner_color(a, *k, *color);
                }
                Ok(a.escribir())
            })
            .map_err(err)?;
            let g = ooxml::grafico::leer(&Nodo::leer(&b).map_err(err)?, &tema);
            Arc::make_mut(&mut l.hojas[i]).objetos[k].contenido = Contenido::Grafico(g.into());
            Ok(())
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    #[test]
    fn cambiar_titulos_leyenda_colores_y_tipo() {
        let mut q = crate::nuevo::plantilla("Datos");
        let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let mut filas = String::from("<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Mes</t></is></c><c r=\"B1\" t=\"inlineStr\"><is><t>Ventas</t></is></c><c r=\"C1\" t=\"inlineStr\"><is><t>Gastos</t></is></c></row>");
        for f in 2..=5 {
            filas += &format!("<row r=\"{f}\"><c r=\"A{f}\" t=\"inlineStr\"><is><t>M{f}</t></is></c><c r=\"B{f}\"><v>{}</v></c><c r=\"C{f}\"><v>{}</v></c></row>", f * 10, f * 3);
        }
        q.poner("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData>{filas}</sheetData>")).into_bytes());
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        let k = e.insertar_grafico(&mut l, 0, Rango::leer("A1:C5").unwrap(), 0).unwrap();
        let g = |l: &Libro| match &l.hojas[0].objetos[k].contenido {
            Contenido::Grafico(g) => g.clone(),
            _ => panic!(),
        };
        assert_eq!(datos_de(&g(&l)).map(|x| x.1), Rango::leer("A1:C5"));
        let c = CambioGrafico { titulo: Some("Resumen".into()), eje_x: Some("Mes".into()), eje_y: Some("Euros".into()), leyenda: Some(Some(Pos::Derecha)), colores: vec![(1, 0xFF0000)], ..Default::default() };
        e.editar_grafico(&mut l, 0, k, c).unwrap();
        let x = g(&l);
        assert_eq!((x.titulo.as_deref(), x.titulo_cat.as_deref(), x.titulo_val.as_deref(), x.leyenda), (Some("Resumen"), Some("Mes"), Some("Euros"), Some(Pos::Derecha)));
        assert_eq!(x.grupos[0].series[1].color, Some(0xFF0000));
        // It is saved and read back the same.
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        let r = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let Contenido::Grafico(y) = &r.hojas[0].objetos[0].contenido else { panic!() };
        assert_eq!((y.titulo.as_deref(), y.titulo_val.as_deref(), y.leyenda), (Some("Resumen"), Some("Euros"), Some(Pos::Derecha)));
        // Another kind: lines, with the same title; and with no legend or title.
        e.editar_grafico(&mut l, 0, k, CambioGrafico { tipo: Some(2), ..Default::default() }).unwrap();
        assert_eq!((tipo_de(&g(&l)), g(&l).titulo.as_deref()), (2, Some("Resumen")));
        e.editar_grafico(&mut l, 0, k, CambioGrafico { titulo: Some(String::new()), leyenda: Some(None), ..Default::default() }).unwrap();
        assert_eq!((g(&l).titulo.clone(), g(&l).leyenda), (None, None));
        // Less data.
        e.editar_grafico(&mut l, 0, k, CambioGrafico { datos: Some((None, Rango::leer("A1:B5").unwrap())), ..Default::default() }).unwrap();
        assert_eq!(g(&l).grupos[0].series.len(), 1);
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(g(&l).grupos[0].series.len(), 2);
    }
}
