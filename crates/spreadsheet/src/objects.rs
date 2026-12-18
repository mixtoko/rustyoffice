//! New charts, and moving or removing what floats over the sheet.
use crate::edicion::{Editor, R};
use crate::{letras, Ancla, Contenido, Hoja, Libro, Objeto, Punto, Rango, Tipo, MAX_COLS, MAX_FILAS};
use ooxml::arbol::{escapar, Arbol, Elem};
use ooxml::partes::{anadir_parte, editar};
use ooxml::xml::Nodo;
use std::fmt::Write;
use std::sync::Arc;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006";
const EMU: f64 = 9525.;
/// Size of a new chart, in pixels.
const TAM: (f64, f64) = (480., 290.);

pub const GRAFICOS: [&str; 6] = ["Columnas", "Barras", "Líneas", "Áreas", "Circular", "Dispersión"];

fn err(e: ooxml::Error) -> String {
    e.to_string()
}
fn texto(h: &Hoja, f: u32, c: u32) -> bool {
    h.celda(f, c).is_some_and(|x| matches!(x.tipo, Tipo::Compartido | Tipo::Propio))
}
/// The point of the sheet at those pixels.
pub(crate) fn punto(h: &Hoja, x: f64, y: f64) -> Punto {
    let (x, y) = (x.max(0.), y.max(0.));
    let (col, fila) = (h.ancho.indice(x, MAX_COLS), h.alto.indice(y, MAX_FILAS));
    Punto { col, dx: (x - h.ancho.pos(col)).clamp(0., h.ancho.tam(col)), fila, dy: (y - h.alto.pos(fila)).clamp(0., h.alto.tam(fila)) }
}
fn en_px(h: &Hoja, p: &Punto) -> (f64, f64) {
    (h.ancho.pos(p.col) + p.dx.clamp(0., h.ancho.tam(p.col)), h.alto.pos(p.fila) + p.dy.clamp(0., h.alto.tam(p.fila)))
}
/// Left, top, width and height in sheet pixels.
pub fn caja(h: &Hoja, a: &Ancla) -> [f64; 4] {
    match a {
        Ancla::Dos(a, b) => {
            let (a, b) = (en_px(h, a), en_px(h, b));
            [a.0, a.1, b.0 - a.0, b.1 - a.1]
        }
        Ancla::Una(a, w, al) => {
            let a = en_px(h, a);
            [a.0, a.1, *w, *al]
        }
    }
}

/// XML of the chart. Each column is a series; if there are more columns than rows, each row.
pub(crate) fn chart(l: &Libro, h: &Hoja, r: Rango, tipo: usize) -> R<String> {
    let dispersion = tipo == 5;
    let tumbado = r.c1 - r.c0 > r.f1 - r.f0 && !dispersion;
    // Everything in terms of series (s) and points (p).
    let (ns, np) = if tumbado { (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1) } else { (r.c1 - r.c0 + 1, r.f1 - r.f0 + 1) };
    let celda = |s: u32, p: u32| if tumbado { (r.f0 + s, r.c0 + p) } else { (r.f0 + p, r.c0 + s) };
    let es_texto = |s: u32, p: u32| texto(h, celda(s, p).0, celda(s, p).1);
    let fecha = |s: u32, p: u32| {
        let (f, c) = celda(s, p);
        h.celda(f, c).is_some_and(|x| x.tipo == Tipo::Num && l.estilos.formato(x.estilo).es_fecha())
    };
    let esquina = h.celda(r.f0, r.c0).is_none_or(|x| x.tipo == Tipo::Vacia);
    // The first series is the categories if it holds texts, dates or an empty corner.
    let cab = (ns > 1 || np > 1) && np > 1 && (0..ns).any(|s| es_texto(s, 0)) && (0..ns).all(|s| es_texto(s, 0) || s == 0);
    let p0 = cab as u32;
    let cat = ns > 1 && (dispersion || cab && esquina || (p0..np).take(200).any(|p| es_texto(0, p) || fecha(0, p)));
    let s0 = cat as u32;
    if dispersion && ns < 2 {
        return Err("Para un gráfico de dispersión hacen falta dos columnas: X e Y".into());
    }
    let numeros = (s0..ns).any(|s| (p0..np).any(|p| h.celda(celda(s, p).0, celda(s, p).1).is_some_and(|x| l.numero(x).is_some())));
    if !numeros {
        return Err("No hay números que dibujar en lo seleccionado".into());
    }
    if ns - s0 > 50 || np > 20_000 {
        return Err("Son demasiados datos para un gráfico".into());
    }
    let hoja = format!("'{}'", h.nombre.replace('\'', "''"));
    let refe = |s: u32, a: u32, b: u32| {
        let ((f0, c0), (f1, c1)) = (celda(s, a), celda(s, b));
        let una = format!("${}${}", letras(c0), f0 + 1);
        escapar(&if a == b { format!("{hoja}!{una}") } else { format!("{hoja}!{una}:${}${}", letras(c1), f1 + 1) })
    };
    let cadenas = |s: u32, a: u32, b: u32| {
        let mut o = format!("<c:strRef><c:f>{}</c:f><c:strCache><c:ptCount val=\"{}\"/>", refe(s, a, b), b - a + 1);
        for p in a..=b {
            let (f, c) = celda(s, p);
            let t: String = l.visible(h, f, c).chars().filter(|c| !c.is_control()).collect();
            if !t.is_empty() {
                let _ = write!(o, "<c:pt idx=\"{}\"><c:v>{}</c:v></c:pt>", p - a, escapar(&t));
            }
        }
        o + "</c:strCache></c:strRef>"
    };
    let numeros = |s: u32| {
        let mut o = format!("<c:numRef><c:f>{}</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", refe(s, p0, np - 1), np - p0);
        for p in p0..np {
            let (f, c) = celda(s, p);
            if let Some(v) = h.celda(f, c).and_then(|x| l.numero(x)).filter(|v| v.is_finite()) {
                let _ = write!(o, "<c:pt idx=\"{}\"><c:v>{v}</c:v></c:pt>", p - p0);
            }
        }
        o + "</c:numCache></c:numRef>"
    };
    let circular = tipo == 4;
    let hasta = if circular { (s0 + 1).min(ns) } else { ns };
    let mut series = String::new();
    for (i, s) in (s0..hasta).enumerate() {
        let _ = write!(series, "<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>");
        if cab {
            let _ = write!(series, "<c:tx>{}</c:tx>", cadenas(s, 0, 0));
        }
        // The color is written out: not every program takes it from the theme.
        let color = |i: usize| format!("<a:solidFill><a:srgbClr val=\"{:06X}\"/></a:solidFill>", l.estilos.tema.por_nombre(&format!("accent{}", i % 6 + 1)).unwrap_or(0x4472C4));
        let c = color(i);
        series += &match tipo {
            2 => format!("<c:spPr><a:ln w=\"28575\" cap=\"rnd\">{c}<a:round/></a:ln></c:spPr>"),
            0 | 1 | 3 => format!("<c:spPr>{c}</c:spPr>"),
            _ => String::new(),
        };
        match tipo {
            4 => {
                for p in 0..(np - p0).min(200) {
                    let _ = write!(series, "<c:dPt><c:idx val=\"{p}\"/><c:bubble3D val=\"0\"/><c:spPr>{}<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill></a:ln></c:spPr></c:dPt>", color(p as usize));
                }
            }
            2 => series += "<c:marker><c:symbol val=\"none\"/></c:marker>",
            5 => series += "<c:spPr><a:ln w=\"19050\"><a:noFill/></a:ln></c:spPr><c:marker><c:symbol val=\"circle\"/><c:size val=\"6\"/><c:spPr>",
            _ => {}
        }
        match tipo {
            5 => series += &format!("{c}</c:spPr></c:marker>"),
            0 | 1 => series += "<c:invertIfNegative val=\"0\"/>",
            _ => {}
        }
        if dispersion {
            let _ = write!(series, "<c:xVal>{}</c:xVal><c:yVal>{}</c:yVal>", numeros(0), numeros(s));
        } else {
            if cat {
                let _ = write!(series, "<c:cat>{}</c:cat>", cadenas(0, p0, np - 1));
            }
            let _ = write!(series, "<c:val>{}</c:val>", numeros(s));
        }
        if matches!(tipo, 2 | 5) {
            series += "<c:smooth val=\"0\"/>";
        }
        series += "</c:ser>";
    }
    let ejes = "<c:axId val=\"111111\"/><c:axId val=\"222222\"/>";
    let (cuerpo, horizontal) = match tipo {
        0 | 1 => (format!("<c:barChart><c:barDir val=\"{}\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/>{series}<c:gapWidth val=\"80\"/>{ejes}</c:barChart>", if tipo == 1 { "bar" } else { "col" }), tipo == 1),
        2 => (format!("<c:lineChart><c:grouping val=\"standard\"/><c:varyColors val=\"0\"/>{series}<c:marker val=\"1\"/>{ejes}</c:lineChart>"), false),
        3 => (format!("<c:areaChart><c:grouping val=\"stacked\"/><c:varyColors val=\"0\"/>{series}{ejes}</c:areaChart>"), false),
        4 => (format!("<c:pieChart><c:varyColors val=\"1\"/>{series}<c:firstSliceAng val=\"0\"/></c:pieChart>"), false),
        _ => (format!("<c:scatterChart><c:scatterStyle val=\"lineMarker\"/><c:varyColors val=\"0\"/>{series}{ejes}</c:scatterChart>"), false),
    };
    let eje = |n: &str, id: u32, otro: u32, pos: &str, resto: &str| {
        format!("<c:{n}><c:axId val=\"{id}\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{pos}\"/>{resto}<c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/><c:crossAx val=\"{otro}\"/><c:crosses val=\"autoZero\"/>{}</c:{n}>", match (n, tipo) { ("valAx", 3 | 5) => "<c:crossBetween val=\"midCat\"/>", ("valAx", _) => "<c:crossBetween val=\"between\"/>", _ => "" })
    };
    let (pa, pb) = if horizontal { ("l", "b") } else { ("b", "l") };
    let rejilla = "<c:majorGridlines><c:spPr><a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>";
    let ejes = match tipo {
        4 => String::new(),
        5 => eje("valAx", 111111, 222222, pa, "<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>") + &eje("valAx", 222222, 111111, pb, rejilla),
        _ => eje("catAx", 111111, 222222, pa, "<c:numFmt formatCode=\"General\" sourceLinked=\"1\"/>") + &eje("valAx", 222222, 111111, pb, rejilla),
    };
    let leyenda = if circular || hasta - s0 > 1 { "<c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/></c:legend>" } else { "" };
    // With a single named series, the name is the title.
    let titulo = if cab && hasta - s0 == 1 { "<c:title><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>".to_string() } else { "<c:autoTitleDeleted val=\"1\"/>".into() };
    let titulo = if cab && hasta - s0 == 1 { titulo.replace("<c:title>", &format!("<c:title><c:tx>{}</c:tx>", cadenas(s0, 0, 0))) } else { titulo };
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"{DML}/chart\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\"><c:roundedCorners val=\"0\"/><c:chart>{titulo}<c:plotArea><c:layout/>{cuerpo}{ejes}</c:plotArea>{leyenda}<c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart></c:chartSpace>"
    ))
}

/// Anchors of the drawing, in the order they are read.
pub(crate) fn ancla(a: &mut Arbol, n: usize) -> Option<&mut Elem> {
    a.raiz.elems_mut().nth(n)
}

impl Editor {
    pub(crate) fn dibujo(&mut self, i: usize) -> Option<String> {
        self.paquete.relaciones(&self.partes[i]).values().find(|r| r.tipo == "drawing" && !r.externa).map(|r| r.destino.clone())
    }
    /// Plots the data of the range in a new chart, beside it. Returns its number.
    pub fn insertar_grafico(&mut self, l: &mut Libro, i: usize, r: Rango, tipo: usize) -> R<usize> {
        if self.es_csv() {
            return Err("Un CSV no guarda gráficos: guárdalo como Excel para crearlos".into());
        }
        let h = l.hojas[i].clone();
        if h.protegida {
            return Err("La hoja está protegida".into());
        }
        let r = Rango { f1: r.f1.min(h.usadas.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.usadas.1.max(1) - 1).max(r.c0), ..r };
        let xml = chart(l, &h, r, tipo)?;
        // To the right of the data, without covering another one.
        let (x, mut y) = (h.ancho.pos(r.c1 + 1) + 20., h.alto.pos(r.f0) + 4.);
        while let Some(c) = h.objetos.iter().map(|o| caja(&h, &o.ancla)).find(|c| c[0] < x + TAM.0 && c[0] + c[2] > x && c[1] < y + TAM.1 && c[1] + c[3] > y) {
            y = c[1] + c[3] + 12.;
        }
        let p = punto(&h, x, y);
        self.entero(l, (i, r), |s, l| {
            s.paquete.renovar();
            let q = &mut s.paquete;
            let libre = |q: &ooxml::Paquete, n: &str| (1..).map(|k| format!("xl/{n}{k}.xml")).find(|p| !q.existe(p)).unwrap_or_default();
            let dibujo = match q.relaciones(&s.partes[i]).values().find(|r| r.tipo == "drawing" && !r.externa).map(|r| r.destino.clone()) {
                Some(d) => d,
                None => {
                    let d = libre(q, "drawings/drawing");
                    let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"/>");
                    let rel = anadir_parte(q, &s.partes[i], &d, b.into_bytes(), "drawing", "application/vnd.openxmlformats-officedocument.drawing+xml").map_err(err)?;
                    s.k[i].dibujo = Some(rel);
                    d
                }
            };
            let parte = libre(q, "charts/chart");
            let rel = anadir_parte(q, &dibujo, &parte, xml.clone().into_bytes(), "chart", "application/vnd.openxmlformats-officedocument.drawingml.chart+xml").map_err(err)?;
            let n = editar(q, &dibujo, |a| {
                let mut id = 1;
                a.raiz.recorrer(&mut |e| if e.es("cNvPr") { id = id.max(e.atr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let e = a.de_texto(&format!(
                    "<xdr:oneCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:ext cx=\"{}\" cy=\"{}\"/><xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr id=\"{id}\" name=\"Gráfico {id}\"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/></xdr:xfrm><a:graphic><a:graphicData uri=\"{DML}/chart\"><c:chart xmlns:c=\"{DML}/chart\" xmlns:r=\"{REL}\" r:id=\"{rel}\"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor>",
                    p.col,
                    (p.dx * EMU) as i64,
                    p.fila,
                    (p.dy * EMU) as i64,
                    (TAM.0 * EMU) as i64,
                    (TAM.1 * EMU) as i64
                ));
                a.raiz.hijos.push(ooxml::arbol::Hijo::E(e));
                Ok(a.raiz.elems().count() - 1)
            })
            .map_err(err)?;
            let g = ooxml::grafico::leer(&Nodo::leer(xml.as_bytes()).map_err(err)?, &l.estilos.tema);
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.objetos.push(Objeto { ancla: Ancla::Una(p, TAM.0, TAM.1), contenido: Contenido::Grafico(g.into()), n });
            Ok(h.objetos.len() - 1)
        })
    }
    /// Puts a picture with its top-left corner on cell (`f`, `c`), at most 480 pixels wide or
    /// 360 tall. `ext` is `png`, `jpeg`, `gif` or `bmp`; `w` and `al` its size in pixels.
    pub fn insertar_imagen(&mut self, l: &mut Libro, i: usize, (f, c): (u32, u32), b: Vec<u8>, ext: &str, (w, al): (u32, u32)) -> R<usize> {
        if self.es_csv() {
            return Err("Un CSV no guarda imágenes: guárdalo como Excel".into());
        }
        if l.hojas[i].protegida {
            return Err("La hoja está protegida".into());
        }
        let tipo = match ext {
            "png" => "image/png",
            "jpeg" | "jpg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => return Err("Esa imagen no es PNG, JPEG, GIF ni BMP".into()),
        };
        if w == 0 || al == 0 {
            return Err("La imagen está vacía".into());
        }
        let k = (480. / w as f64).min(360. / al as f64).min(1.);
        let tam = ((w as f64 * k).max(1.), (al as f64 * k).max(1.));
        let p = Punto { col: c.min(MAX_COLS - 1), dx: 0., fila: f.min(MAX_FILAS - 1), dy: 0. };
        let datos = Arc::new(b);
        self.entero(l, (i, Rango::una(f, c)), |s, l| {
            s.paquete.renovar();
            let q = &mut s.paquete;
            let libre = |q: &ooxml::Paquete, n: &str, e: &str| (1..).map(|k| format!("xl/{n}{k}.{e}")).find(|p| !q.existe(p)).unwrap_or_default();
            let dibujo = match q.relaciones(&s.partes[i]).values().find(|r| r.tipo == "drawing" && !r.externa).map(|r| r.destino.clone()) {
                Some(d) => d,
                None => {
                    let d = libre(q, "drawings/drawing", "xml");
                    let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<xdr:wsDr xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\"/>");
                    let rel = anadir_parte(q, &s.partes[i], &d, b.into_bytes(), "drawing", "application/vnd.openxmlformats-officedocument.drawing+xml").map_err(err)?;
                    s.k[i].dibujo = Some(rel);
                    d
                }
            };
            let parte = libre(q, "media/image", if ext == "jpg" { "jpeg" } else { ext });
            let rel = anadir_parte(q, &dibujo, &parte, datos.to_vec(), "image", tipo).map_err(err)?;
            let n = editar(q, &dibujo, |a| {
                let mut id = 1;
                a.raiz.recorrer(&mut |e| if e.es("cNvPr") { id = id.max(e.atr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                let (cx, cy) = ((tam.0 * EMU) as i64, (tam.1 * EMU) as i64);
                let e = a.de_texto(&format!(
                    "<xdr:oneCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\"><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"{cx}\" cy=\"{cy}\"/><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{id}\" name=\"Imagen {id}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:oneCellAnchor>",
                    p.col, p.fila
                ));
                a.raiz.hijos.push(ooxml::arbol::Hijo::E(e));
                Ok(a.raiz.elems().count() - 1)
            })
            .map_err(err)?;
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.objetos.push(Objeto { ancla: Ancla::Una(p, tam.0, tam.1), contenido: Contenido::Imagen(datos), n });
            Ok(h.objetos.len() - 1)
        })
    }
    fn tocar_objeto(&mut self, l: &mut Libro, i: usize, k: usize, f: impl FnOnce(&mut Arbol, usize, &mut Hoja) -> Option<()>) -> R<()> {
        if l.hojas[i].protegida {
            return Err("La hoja está protegida".into());
        }
        let n = l.hojas[i].objetos.get(k).ok_or("ese objeto ya no está")?.n;
        let d = self.dibujo(i).ok_or("no se encuentra el dibujo")?;
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            s.paquete.renovar();
            let h = Arc::make_mut(&mut l.hojas[i]);
            let hecho = editar(&mut s.paquete, &d, |a| Ok(f(a, n, h))).map_err(err)?;
            hecho.ok_or_else(|| "este objeto no se puede cambiar".to_string())
        })
    }
    pub fn quitar_objeto(&mut self, l: &mut Libro, i: usize, k: usize) -> R<()> {
        self.tocar_objeto(l, i, k, |a, n, h| {
            let id = ancla(a, n)?.id;
            a.raiz.hijos.retain(|x| !matches!(x, ooxml::arbol::Hijo::E(e) if e.id == id));
            h.objetos.remove(k);
            h.objetos.iter_mut().filter(|o| o.n > n).for_each(|o| o.n -= 1);
            Some(())
        })
    }
    /// Puts it in another position and size, in sheet pixels.
    pub fn mover_objeto(&mut self, l: &mut Libro, i: usize, k: usize, c: [f64; 4]) -> R<()> {
        self.tocar_objeto(l, i, k, |a, n, h| {
            let (w, al) = (c[2].max(16.), c[3].max(16.));
            let (p, q) = (punto(h, c[0], c[1]), punto(h, c[0].max(0.) + w, c[1].max(0.) + al));
            let e = ancla(a, n)?;
            let poner = |e: &mut Elem, p: &Punto| -> Option<()> {
                for (k, v) in [("col", p.col as i64), ("colOff", (p.dx * EMU) as i64), ("row", p.fila as i64), ("rowOff", (p.dy * EMU) as i64)] {
                    e.hijo_mut(k)?.poner_texto(&v.to_string());
                }
                Some(())
            };
            let medir = |e: &mut Elem| -> Option<()> {
                let x = e.hijo_mut("ext")?;
                x.poner_atr("cx", &((w * EMU) as i64).to_string());
                x.poner_atr("cy", &((al * EMU) as i64).to_string());
                Some(())
            };
            let o = h.objetos.get_mut(k)?;
            match e.local() {
                "twoCellAnchor" => {
                    poner(e.hijo_mut("from")?, &p)?;
                    poner(e.hijo_mut("to")?, &q)?;
                    o.ancla = Ancla::Dos(p, q);
                }
                "oneCellAnchor" => {
                    poner(e.hijo_mut("from")?, &p)?;
                    medir(e)?;
                    o.ancla = Ancla::Una(p, w, al);
                }
                _ => return None,
            }
            Some(())
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use ooxml::grafico::Tipo as T;
    use ooxml::Paquete;

    #[test]
    fn crear_mover_y_quitar() {
        let mut q = crate::nuevo::plantilla("Año 'x");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        let t = [["Mes", "Luz", "Agua"], ["ene", "3", "1"], ["feb", "5", "2"], ["mar", "4", "x<&"]];
        e.escribir(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let r = Rango { f0: 0, c0: 0, f1: 3, c1: 2 };
        let abrir = |b: Vec<u8>| Libro::de_paquete(&mut Paquete::de_bytes(b).unwrap(), &mut |_| {}).unwrap();
        for tipo in 0..6 {
            assert_eq!(e.insertar_grafico(&mut l, 0, r, tipo).unwrap(), tipo);
        }
        let m = abrir(e.bytes(&l).unwrap());
        let graficos = |l: &Libro| l.hojas[0].objetos.iter().map(|o| match &o.contenido { Contenido::Grafico(g) => (**g).clone(), x => panic!("{x:?}") }).collect::<Vec<_>>();
        for (a, b) in graficos(&l).iter().zip(graficos(&m)) {
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
            assert_eq!(format!("{:?}", l.grafico_al_dia(a, 0).grupos[0].series[0].valores), "[Some(3.0), Some(5.0), Some(4.0)]");
        }
        let g = graficos(&m);
        assert_eq!(g.len(), 6);
        assert_eq!((g[0].grupos[0].tipo, g[0].grupos[0].series.len(), g[0].grupos[0].series[1].nombre.as_str()), (T::Barras { horizontal: false }, 2, "Agua"));
        assert_eq!(g[0].grupos[0].series[0].categorias, ["ene", "feb", "mar"]);
        assert_eq!((g[4].grupos[0].series.len(), g[4].titulo.as_deref()), (1, Some("Luz")));
        // None covers another.
        let c: Vec<_> = l.hojas[0].objetos.iter().map(|o| caja(&l.hojas[0], &o.ancla)).collect();
        assert!((1..6).all(|i| c[i][1] >= c[i - 1][1] + c[i - 1][3]));
        e.mover_objeto(&mut l, 0, 1, [300., 500., 200., 100.]).unwrap();
        e.quitar_objeto(&mut l, 0, 0).unwrap();
        e.insertar(&mut l, 0, crate::edicion::Eje2::Filas, 0, 1).unwrap();
        let m = abrir(e.bytes(&l).unwrap());
        assert_eq!(m.hojas[0].objetos.len(), 5);
        let v = caja(&m.hojas[0], &m.hojas[0].objetos[0].ancla);
        assert!((v[0] - 300.).abs() < 1. && (v[1] - 520.).abs() < 1. && v[2] == 200., "{v:?}");
        assert_eq!(graficos(&m)[0].grupos[0].series[0].refs[2].as_deref(), Some("'Año ''x'!$B$3:$B$5"));
        while e.puede().0 {
            e.deshacer(&mut l, false);
        }
        assert!(abrir(e.bytes(&l).unwrap()).hojas[0].objetos.is_empty());
        assert!(e.insertar_grafico(&mut l, 0, Rango::una(9, 9), 0).is_err());
    }
}

#[cfg(test)]
mod pruebas_imagen {
    use super::*;

    #[test]
    fn imagen_en_una_celda() {
        let mut q = crate::nuevo::plantilla("H");
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        let png = b"\x89PNG\r\n\x1a\nfalso".to_vec();
        assert!(e.insertar_imagen(&mut l, 0, (2, 1), png.clone(), "tiff", (10, 10)).is_err());
        e.insertar_imagen(&mut l, 0, (2, 1), png.clone(), "png", (960, 100)).unwrap();
        e.insertar_imagen(&mut l, 0, (8, 0), png.clone(), "png", (20, 20)).unwrap();
        let mut q = ooxml::Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap();
        let m = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let o = &m.hojas[0].objetos;
        assert_eq!(o.len(), 2);
        assert!(matches!(&o[0].contenido, Contenido::Imagen(b) if **b == png));
        // Wide pictures are made smaller, keeping their shape.
        assert!(matches!(o[0].ancla, Ancla::Una(p, w, h) if p.col == 1 && p.fila == 2 && (w - 480.).abs() < 1. && (h - 50.).abs() < 1.), "{:?}", o[0].ancla);
        assert!(q.existe("xl/media/image1.png") && q.existe("xl/media/image2.png"));
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(l.hojas[0].objetos.len(), 1);
    }
}
