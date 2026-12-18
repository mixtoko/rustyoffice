//! Tablas de una diapositiva, con sus estilos.
use crate::texto::Herencia;
use crate::{emu, si, Lamina, Lote};
use dibujo::{Figura, Orden, Trazo};
use ooxml::xml::Nodo;
use ooxml::Relaciones;
use std::sync::Arc;

/// Los estilos corrientes, que muchos programas usan sin escribirlos en el archivo.
fn conocido(id: &str) -> Option<Nodo> {
    let a = match id {
        "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}" => "accent1",
        "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}" => "accent2",
        "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}" => "accent3",
        "{00A15C55-8517-42AA-B614-E9B94910E393}" => "accent4",
        "{7DF18680-E054-41AD-8BC1-D1AEF772440D}" => "accent5",
        "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}" => "accent6",
        "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}" => "dk1",
        "{5940675A-B579-460E-94D1-54222C63F5DA}" => {
            let l = |k: &str| format!("<{k}><ln w='12700'><solidFill><schemeClr val='tx1'/></solidFill></ln></{k}>");
            let b: String = ["left", "right", "top", "bottom", "insideH", "insideV"].map(l).concat();
            return Nodo::leer(format!("<tblStyle><wholeTbl><tcTxStyle><schemeClr val='tx1'/></tcTxStyle><tcStyle><tcBdr>{b}</tcBdr></tcStyle></wholeTbl></tblStyle>").as_bytes()).ok();
        }
        _ => return None,
    };
    let l = |k: &str, w: u32| format!("<{k}><ln w='{w}'><solidFill><schemeClr val='lt1'/></solidFill></ln></{k}>");
    let b: String = ["left", "right", "top", "bottom", "insideH", "insideV"].map(|k| l(k, 12700)).concat();
    let f = |m: &str| format!("<fill><solidFill><schemeClr val='{a}'>{m}</schemeClr></solidFill></fill>");
    let cab = |k: &str, borde: &str| format!("<{k}><tcTxStyle b='on'><schemeClr val='lt1'/></tcTxStyle><tcStyle><tcBdr>{borde}</tcBdr>{}</tcStyle></{k}>", f(""));
    Nodo::leer(
        format!(
            "<tblStyle><wholeTbl><tcTxStyle><schemeClr val='dk1'/></tcTxStyle><tcStyle><tcBdr>{b}</tcBdr>{}</tcStyle></wholeTbl><band1H><tcStyle>{}</tcStyle></band1H><band1V><tcStyle>{}</tcStyle></band1V>{}{}{}{}</tblStyle>",
            f("<tint val='20000'/>"),
            f("<tint val='40000'/>"),
            f("<tint val='40000'/>"),
            cab("firstRow", &l("bottom", 38100)),
            cab("lastRow", &l("top", 38100)),
            cab("firstCol", ""),
            cab("lastCol", "")
        )
        .as_bytes(),
    )
    .ok()
}

impl Lamina<'_, '_> {
    pub(crate) fn tabla(&mut self, t: &Nodo, rels: &Arc<Relaciones>, [x, y, ancho, _]: [f32; 4], o: &mut Lote) {
        let pr = t.hijo("tblPr");
        let op = |k: &str| si(pr.and_then(|p| p.atr(k)));
        let id = pr.and_then(|p| p.hijo("tableStyleId")).map(|i| i.texto.trim().to_string());
        let estilo = id.as_ref().and_then(|id| self.m.tablas.as_ref().and_then(|t| t.todos("tblStyle").find(|s| s.atr("styleId") == Some(id))).cloned().or_else(|| conocido(id)));
        let mut anchos: Vec<f32> = t.hijo("tblGrid").into_iter().flat_map(|g| g.todos("gridCol")).take(1000).map(|c| emu(c, "w").max(1.)).collect();
        let filas: Vec<&Nodo> = t.todos("tr").take(5000).collect();
        if anchos.is_empty() || filas.is_empty() {
            return;
        }
        // Dentro de un grupo la tabla se encoge con él.
        let suma: f32 = anchos.iter().sum();
        if ancho > 1. && (suma - ancho).abs() > ancho * 0.02 {
            anchos.iter_mut().for_each(|a| *a *= ancho / suma);
        }
        let (nf, nc) = (filas.len(), anchos.len());
        // Partes del estilo que tocan a una celda, de más a menos fuerza.
        let partes = |f: usize, c: usize| -> Vec<&Nodo> {
            let Some(e) = &estilo else { return vec![] };
            let (pf, uf, pc, uc) = (op("firstRow") && f == 0, op("lastRow") && f + 1 == nf, op("firstCol") && c == 0, op("lastCol") && c + 1 == nc);
            let mut v = vec![];
            for (va, k) in [(pf && pc, "nwCell"), (pf && uc, "neCell"), (uf && pc, "swCell"), (uf && uc, "seCell"), (pf, "firstRow"), (uf, "lastRow"), (pc, "firstCol"), (uc, "lastCol")] {
                v.extend(e.hijo(k).filter(|_| va));
            }
            if op("bandRow") && !pf && !uf {
                v.extend(e.hijo(if (f - op("firstRow") as usize) % 2 == 0 { "band1H" } else { "band2H" }));
            }
            if op("bandCol") && !pc && !uc {
                v.extend(e.hijo(if (c - op("firstCol") as usize) % 2 == 0 { "band1V" } else { "band2V" }));
            }
            v.extend(e.hijo("wholeTbl"));
            v
        };
        struct Celda<'n> {
            n: &'n Nodo,
            f: usize,
            c: usize,
            ff: usize,
            cf: usize,
        }
        let mut celdas = vec![];
        for (f, r) in filas.iter().enumerate() {
            for (c, n) in r.todos("tc").take(nc).enumerate() {
                if si(n.atr("hMerge")) || si(n.atr("vMerge")) {
                    continue;
                }
                let g = |k: &str| n.num::<usize>(k).unwrap_or(1).clamp(1, 10_000);
                celdas.push(Celda { n, f, c, ff: (f + g("rowSpan")).min(nf), cf: (c + g("gridSpan")).min(nc) });
            }
        }
        let xs: Vec<f32> = std::iter::once(x).chain(anchos.iter().scan(x, |a, w| { *a += w; Some(*a) })).collect();
        let mut altos: Vec<f32> = filas.iter().map(|r| emu(r, "h").clamp(0., 5000.)).collect();
        let def = self.m.defecto.clone();
        let vacio = Nodo::default();
        // Primero se mide, y las filas crecen con lo que llevan; después se pinta.
        for pinta in [false, true] {
            let ys: Vec<f32> = std::iter::once(y).chain(altos.iter().scan(y, |a, h| { *a += h; Some(*a) })).collect();
            if pinta {
                for k in &celdas {
                    let caja = [xs[k.c], ys[k.f], xs[k.cf] - xs[k.c], ys[k.ff] - ys[k.f]];
                    let propio = k.n.hijo("tcPr").and_then(|p| self.relleno(p, None, caja, rels));
                    let relleno = match propio {
                        Some(r) => r,
                        None => {
                            let mut r = None;
                            for p in partes(k.f, k.c) {
                                let Some(s) = p.hijo("tcStyle") else { continue };
                                r = s.hijo("fill").and_then(|f| self.relleno(f, None, caja, rels));
                                if r.is_none() {
                                    r = s.hijo("fillRef").filter(|f| f.atr("idx") != Some("0")).and_then(|f| self.tema.color_dml(f)).map(|c| Some(dibujo::Pintura::Liso(c, 1.)));
                                }
                                if r.is_some() {
                                    break;
                                }
                            }
                            r.flatten()
                        }
                    };
                    if let Some(r) = relleno {
                        let [x, y, w, h] = caja;
                        o.ord.push(match r {
                            dibujo::Pintura::Liso(c, a) if a >= 1. => Orden::Rect { x, y, w, h, color: c },
                            r => Orden::Figura(Box::new(Figura { contornos: vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)], relleno: Some(r), trazo: None })),
                        });
                    }
                }
                for k in &celdas {
                    let (x0, x1, y0, y1) = (xs[k.c], xs[k.cf], ys[k.f], ys[k.ff]);
                    for (propio, fuera, dentro, borde, a, b) in [
                        ("lnL", "left", "insideV", k.c == 0, (x0, y0), (x0, y1)),
                        ("lnR", "right", "insideV", k.cf == nc, (x1, y0), (x1, y1)),
                        ("lnT", "top", "insideH", k.f == 0, (x0, y0), (x1, y0)),
                        ("lnB", "bottom", "insideH", k.ff == nf, (x0, y1), (x1, y1)),
                    ] {
                        let ln = k.n.hijo("tcPr").and_then(|p| p.hijo(propio));
                        let t: Option<Trazo> = match ln {
                            Some(l) if !l.hijos.is_empty() => self.trazo(&[l], None),
                            _ => partes(k.f, k.c).into_iter().find_map(|p| {
                                let b = p.ruta(&["tcStyle", "tcBdr"])?;
                                let entera = p.es("wholeTbl");
                                let q = if borde || !entera { b.hijo(fuera).or(if borde { None } else { b.hijo(dentro) }) } else { b.hijo(dentro) }?;
                                Some(match (q.hijo("ln"), q.hijo("lnRef")) {
                                    (Some(l), _) => self.trazo(&[l], None),
                                    (_, Some(r)) => self.trazo(&[], Some((r.num("idx").unwrap_or(0), self.tema.color_dml(r)))),
                                    _ => None,
                                })
                            }).flatten(),
                        };
                        if let Some(t) = t {
                            o.ord.push(Orden::Linea { x0: a.0, y0: a.1, x1: b.0, y1: b.1, grosor: t.grosor, color: t.color, patron: t.patron });
                        }
                    }
                }
            }
            for k in &celdas {
                let Some(tx) = k.n.hijo("txBody") else { continue };
                let pr = k.n.hijo("tcPr").unwrap_or(&vacio);
                // Los márgenes de una celda se llaman de otra manera.
                let m = |a: &str, d: u32| pr.atr(a).map_or(d.to_string(), |v| v.chars().filter(|c| c.is_ascii_digit() || *c == '-').collect());
                let cuerpo = format!(
                    "<bodyPr lIns='{}' rIns='{}' tIns='{}' bIns='{}' anchor='{}' vert='{}'/>",
                    m("marL", 91440), m("marR", 91440), m("marT", 45720), m("marB", 45720),
                    match pr.atr("anchor") { Some("ctr") => "ctr", Some("b") => "b", _ => "t" },
                    match pr.atr("vert") { Some("vert") => "vert", Some("vert270") => "vert270", _ => "horz" }
                );
                let Ok(cuerpo) = Nodo::leer(cuerpo.as_bytes()) else { continue };
                let ps = partes(k.f, k.c);
                let st: Vec<&Nodo> = ps.iter().filter_map(|p| p.hijo("tcTxStyle")).collect();
                let color = st.iter().find_map(|s| self.tema.color_dml(s).or_else(|| self.tema.color_dml(s.hijo("fontRef")?)));
                let negrita = st.iter().find_map(|s| s.atr("b")).map(|b| b == "on");
                let listas: Vec<&Nodo> = tx.hijo("lstStyle").into_iter().chain(&def).collect();
                let n = tx.hijo("lstStyle").is_some() as usize;
                let h = Herencia { listas, cuerpos: vec![&cuerpo], color: color.map(|c| (n, c)), negrita };
                let caja = [xs[k.c], ys[k.f], xs[k.cf] - xs[k.c], ys[k.ff] - ys[k.f]];
                let antes = std::mem::replace(&mut self.rels, rels.clone());
                let (h0, p0) = (o.hitos.len(), o.pars.len());
                let usa = self.texto(tx, &h, caja, o, pinta);
                self.rels = antes;
                if pinta && self.m.editar {
                    let texto = crate::TextoVista { cuerpo: tx.id, caja, hitos: o.hitos.drain(h0..).collect(), parrafos: o.pars.drain(p0..).collect() };
                    self.celdas.push(crate::CeldaVista { fila: k.f, col: k.c, caja, texto });
                }
                if !pinta {
                    let hay: f32 = altos[k.f..k.ff].iter().sum();
                    altos[k.ff - 1] += (usa - hay).max(0.);
                }
            }
        }
    }
}
