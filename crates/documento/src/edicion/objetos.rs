//! Imágenes, formas y cuadros de texto: tamaño, posición, ajuste del texto, borde, recorte,
//! texto alternativo, y formas nuevas. Solo los dibujos de DrawingML (`w:drawing`); los VML
//! antiguos se ven pero no se cambian.
use super::*;

const EMU: f32 = 12700.;
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WPS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingShape";

/// Cómo se coloca un objeto respecto al texto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Envoltura {
    /// Como un carácter más de la línea.
    EnLinea,
    Cuadrado,
    Estrecho,
    ArribaAbajo,
    Detras,
    Delante,
}
#[derive(Clone, Debug, PartialEq)]
pub struct InfoObjeto {
    /// Elemento `w:drawing`.
    pub id: u32,
    pub ancho: f32,
    pub alto: f32,
    pub envoltura: Envoltura,
    pub imagen: bool,
    /// Forma o cuadro de texto: tiene relleno.
    pub forma: bool,
    pub borde: Option<(f32, u32)>,
    pub relleno: Option<u32>,
    /// Fracciones recortadas: izquierda, arriba, derecha y abajo.
    pub recorte: [f32; 4],
    pub alternativo: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoForma {
    Rectangulo,
    Redondeado,
    Elipse,
    Flecha,
    Linea,
    /// Cuadro de texto: rectángulo con el texto alrededor.
    Cuadro,
}
#[derive(Clone, Debug, PartialEq)]
pub struct FormaNueva {
    pub tipo: TipoForma,
    pub relleno: Option<u32>,
    pub contorno: Option<(f32, u32)>,
    pub texto: String,
    pub ancho: f32,
    pub alto: f32,
    /// Where: from the left edge of the page (or the column, if none) and from the top of the
    /// paragraph.
    pub x: Option<f32>,
    pub y: f32,
}

fn emu(v: f32) -> String {
    ((v * EMU).round() as i64).to_string()
}
fn de_emu(e: &Elem, k: &str) -> f32 {
    e.atr(k).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map_or(0., |v| v / EMU)
}
/// El `wp:inline` o `wp:anchor` de un dibujo.
fn marco(d: &Elem) -> Option<&Elem> {
    d.elems().find(|x| x.es("inline") || x.es("anchor"))
}
fn marco_mut(d: &mut Elem) -> Option<&mut Elem> {
    d.elems_mut().find(|x| x.es("inline") || x.es("anchor"))
}
/// La figura de dentro: `pic:pic`, `wps:wsp`, `wpg:wgp`…
fn figura(m: &Elem) -> Option<&Elem> {
    m.hijo("graphic")?.hijo("graphicData")?.elems().next()
}
fn figura_mut(m: &mut Elem) -> Option<&mut Elem> {
    m.hijo_mut("graphic")?.hijo_mut("graphicData")?.elems_mut().next()
}
fn sppr_mut(f: &mut Elem) -> Option<&mut Elem> {
    f.elems_mut().find(|x| x.es("spPr") || x.es("grpSpPr"))
}
fn envoltura_de(m: &Elem) -> Envoltura {
    if m.es("inline") {
        return Envoltura::EnLinea;
    }
    let detras = matches!(m.atr("behindDoc").as_deref(), Some("1" | "true"));
    if m.hijo("wrapTopAndBottom").is_some() {
        Envoltura::ArribaAbajo
    } else if m.hijo("wrapTight").is_some() || m.hijo("wrapThrough").is_some() {
        Envoltura::Estrecho
    } else if m.hijo("wrapSquare").is_some() {
        Envoltura::Cuadrado
    } else if detras {
        Envoltura::Detras
    } else {
        Envoltura::Delante
    }
}
fn color_de(x: Option<&Elem>) -> Option<u32> {
    let s = x?.hijo("solidFill")?;
    s.hijo("srgbClr").and_then(|c| u32::from_str_radix(&c.atr("val")?, 16).ok())
}
const ORDEN_ANCLA: &[&str] = &["simplePos", "positionH", "positionV", "extent", "effectExtent", "wrapNone", "wrapSquare", "wrapTight", "wrapThrough", "wrapTopAndBottom", "docPr", "cNvGraphicFramePr", "graphic"];
const ORDEN_SPPR: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];

impl Editor {
    /// Elemento `w:drawing` que hay en esa posición de un párrafo.
    pub fn objeto_en(&self, s: Sitio) -> Option<u32> {
        let p = self.parrafo(s.p)?;
        let mut i = 0u32;
        for t in &p.trozos {
            if i == s.i && matches!(t.cont, Cont::Objeto(_)) {
                let (_, f) = tramos(&p.fuentes).find(|(a, y)| *a == i && !y.texto && y.largo == 1)?;
                return self.raiz(s.p).buscar(f.id).filter(|e| e.es("drawing")).map(|e| e.id);
            }
            i += t.cont.largo() as u32;
            if i > s.i {
                break;
            }
        }
        None
    }
    fn dibujo(&self, id: u32) -> Option<&Elem> {
        self.raiz(id).buscar(id).filter(|e| e.es("drawing"))
    }
    pub fn texto_alternativo(&self, id: u32) -> Option<String> {
        marco(self.dibujo(id)?)?.hijo("docPr")?.atr("descr")
    }
    pub fn info_objeto(&self, id: u32) -> Option<InfoObjeto> {
        let m = marco(self.dibujo(id)?)?;
        let ext = m.hijo("extent")?;
        let f = figura(m);
        let sp = f.and_then(|f| f.elems().find(|x| x.es("spPr") || x.es("grpSpPr")));
        let ln = sp.and_then(|s| s.hijo("ln"));
        let mut recorte = [0.; 4];
        if let Some(r) = f.and_then(|f| f.hijo("blipFill")).and_then(|b| b.hijo("srcRect")) {
            for (i, k) in ["l", "t", "r", "b"].iter().enumerate() {
                recorte[i] = r.atr(k).and_then(|v| v.parse::<f32>().ok()).map_or(0., |v| (v / 100_000.).clamp(0., 0.95));
            }
        }
        Some(InfoObjeto {
            id,
            ancho: de_emu(ext, "cx"),
            alto: de_emu(ext, "cy"),
            envoltura: envoltura_de(m),
            imagen: f.is_some_and(|f| f.es("pic")),
            forma: f.is_some_and(|f| f.es("wsp")),
            borde: color_de(ln).map(|c| (ln.map_or(0.75, |l| de_emu(l, "w").max(0.25)), c)),
            relleno: color_de(sp),
            recorte,
            alternativo: m.hijo("docPr").and_then(|d| d.atr("descr")).unwrap_or_default(),
        })
    }

    /// Cambia un dibujo dentro de su párrafo, como un paso que se deshace.
    fn con_dibujo(&mut self, sel: Seleccion, id: u32, f: impl FnOnce(&mut Editor, &mut Elem) -> R<()>) -> R<Seleccion> {
        if self.dibujo(id).is_none() {
            return Err("ese objeto no se puede cambiar aquí".into());
        }
        // El párrafo más cercano que lo contiene.
        let raiz = self.raiz(id);
        let c = raiz.camino(id).ok_or("no se encuentra el objeto")?;
        let k = (0..c.len()).rev().find(|k| raiz.en(&c[..*k]).is_some_and(|x| x.es("p"))).ok_or("no se encuentra el párrafo del objeto")?;
        let p = raiz.en(&c[..k]).ok_or("no se encuentra el párrafo del objeto")?.id;
        self.paso(sel, false, |e| {
            let (pp, i, mut x) = e.donde(p)?;
            abrir_alternativa(&mut x, id);
            let d = x.buscar_mut(id).ok_or("no se encuentra el objeto")?;
            f(e, d)?;
            e.poner_parrafo(pp, i, x);
            Ok(sel)
        })
    }
    /// Elemento nuevo con el prefijo y el espacio de nombres de un elemento que ya está.
    fn elem_como(&mut self, junto: &Elem, s: &str) -> Elem {
        let pre = junto.prefijo().to_string();
        let s = s.replace("<x:", &format!("<{pre}:")).replace("</x:", &format!("</{pre}:"));
        self.arbol.de_texto(&s)
    }

    pub fn tam_objeto(&mut self, sel: Seleccion, id: u32, ancho: f32, alto: f32) -> R<Seleccion> {
        let (w, h) = (ancho.clamp(2., 4000.), alto.clamp(2., 4000.));
        self.con_dibujo(sel, id, |_, d| {
            let m = marco_mut(d).ok_or("dibujo no válido")?;
            if let Some(x) = m.hijo_mut("extent") {
                x.poner_atr("cx", &emu(w));
                x.poner_atr("cy", &emu(h));
            }
            if let Some(x) = figura_mut(m).and_then(sppr_mut).and_then(|s| s.hijo_mut("xfrm")).and_then(|x| x.hijo_mut("ext")) {
                x.poner_atr("cx", &emu(w));
                x.poner_atr("cy", &emu(h));
            }
            Ok(())
        })
    }
    /// Lleva un objeto flotante a otra posición: `x` desde el borde de la página y `y` desde el
    /// principio del párrafo `destino`, que pasa a ser su ancla.
    pub fn mover_objeto(&mut self, sel: Seleccion, id: u32, x: f32, destino: u32, y: f32) -> R<Seleccion> {
        let (x, y) = (x.clamp(-2000., 4000.), y.clamp(-4000., 4000.));
        let actual = {
            let raiz = self.raiz(id);
            let c = raiz.camino(id).ok_or("no se encuentra el objeto")?;
            let k = (0..c.len()).rev().find(|k| raiz.en(&c[..*k]).is_some_and(|x| x.es("p"))).ok_or("no se encuentra el párrafo")?;
            raiz.en(&c[..k]).map(|p| p.id).unwrap_or(0)
        };
        let ajustar = |e: &mut Editor, m: &mut Elem| -> R<()> {
            if !m.es("anchor") {
                return Err("los objetos en línea se mueven con el texto".into());
            }
            let pre = m.prefijo().to_string();
            for (k, rel, v) in [("positionH", "page", x), ("positionV", "paragraph", y)] {
                let mut n = m.hijo(k).cloned().ok_or("dibujo no válido")?;
                n.poner_atr("relativeFrom", rel);
                n.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("align") || e.es("posOffset")));
                m.quitar(k);
                let o = e.arbol.de_texto(&format!("<{pre}:posOffset>{}</{pre}:posOffset>", emu(v)));
                n.hijos.push(Hijo::E(o));
                insertar(m, n, ORDEN_ANCLA);
            }
            Ok(())
        };
        if destino == actual || destino == 0 {
            return self.con_dibujo(sel, id, |e, d| ajustar(e, marco_mut(d).ok_or("dibujo no válido")?));
        }
        // A otro párrafo: la tirada del dibujo se va al principio de ese.
        self.paso(sel, false, |e| {
            let (pa, ia, mut xa) = e.donde(actual)?;
            abrir_alternativa(&mut xa, id);
            let c = camino(&xa, id).ok_or("no se encuentra el objeto")?;
            let r = xa.en(&c[..c.len() - 1]).ok_or("no se encuentra el objeto")?.clone();
            // Se lleva el mismo elemento, con sus identificadores, y las propiedades de la tirada.
            let mut tirada = r.sin_hijos();
            tirada.id = e.arbol.nuevo_id();
            tirada.hijos = r.hijos.iter().filter(|h| matches!(h, Hijo::E(x) if x.id == id)).cloned().collect();
            if let Some(rpr) = r.hijo("rPr") {
                let c = e.arbol.copia(rpr);
                tirada.hijos.insert(0, Hijo::E(c));
            }
            let d = tirada.elems_mut().find(|x| x.es("drawing")).ok_or("no se encuentra el objeto")?;
            ajustar(e, marco_mut(d).ok_or("dibujo no válido")?)?;
            // Fuera del sitio viejo.
            if let Some(r) = xa.en_mut(&c[..c.len() - 1]) {
                r.hijos.retain(|h| !matches!(h, Hijo::E(x) if x.id == id));
            }
            if xa.en(&c[..c.len() - 1]).is_some_and(hueco) {
                if let Some(x) = xa.en_mut(&c[..c.len() - 2]) {
                    x.hijos.remove(c[c.len() - 2]);
                }
            }
            e.poner_parrafo(pa, ia, xa);
            let (pb, ib, mut xb) = e.donde(destino)?;
            let k = tras_ppr(&xb);
            xb.hijos.insert(k, Hijo::E(tirada));
            e.poner_parrafo(pb, ib, xb);
            e.cerca(sel.1, None)
        })
    }
    /// En línea, con el texto alrededor, detrás o delante.
    pub fn envolver(&mut self, sel: Seleccion, id: u32, como: Envoltura) -> R<Seleccion> {
        let n = self.max_docpr() + 1;
        self.con_dibujo(sel, id, |e, d| {
            let m = marco(d).ok_or("dibujo no válido")?.clone();
            let mut nuevo = if como == Envoltura::EnLinea {
                if m.es("inline") {
                    return Ok(());
                }
                e.elem_como(&m, "<x:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"/>")
            } else if m.es("inline") {
                let s = format!(
                    "<x:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><x:simplePos x=\"0\" y=\"0\"/><x:positionH relativeFrom=\"column\"><x:posOffset>0</x:posOffset></x:positionH><x:positionV relativeFrom=\"paragraph\"><x:posOffset>0</x:posOffset></x:positionV></x:anchor>",
                    251_658_240 + n
                );
                e.elem_como(&m, &s)
            } else {
                m.sin_hijos()
            };
            // Lo de siempre pasa tal cual: tamaño, nombre y figura.
            for h in m.elems() {
                let pasa = if nuevo.es("inline") { matches!(h.local(), "extent" | "effectExtent" | "docPr" | "cNvGraphicFramePr" | "graphic") } else { !h.local().starts_with("wrap") };
                if pasa && nuevo.hijo(h.local()).is_none() {
                    insertar(&mut nuevo, h.clone(), ORDEN_ANCLA);
                }
            }
            if nuevo.es("anchor") {
                nuevo.poner_atr("behindDoc", if como == Envoltura::Detras { "1" } else { "0" });
                let w = match como {
                    Envoltura::Cuadrado => "<x:wrapSquare wrapText=\"bothSides\"/>",
                    Envoltura::Estrecho => "<x:wrapTight wrapText=\"bothSides\"><x:wrapPolygon edited=\"0\"><x:start x=\"0\" y=\"0\"/><x:lineTo x=\"0\" y=\"21600\"/><x:lineTo x=\"21600\" y=\"21600\"/><x:lineTo x=\"21600\" y=\"0\"/><x:lineTo x=\"0\" y=\"0\"/></x:wrapPolygon></x:wrapTight>",
                    Envoltura::ArribaAbajo => "<x:wrapTopAndBottom/>",
                    _ => "<x:wrapNone/>",
                };
                let w = e.elem_como(&m, w);
                insertar(&mut nuevo, w, ORDEN_ANCLA);
                // Con el texto apartado hace falta algo de aire.
                if matches!(como, Envoltura::Cuadrado | Envoltura::Estrecho) && nuevo.atr("distL").as_deref() == Some("0") {
                    nuevo.poner_atr("distL", "114300");
                    nuevo.poner_atr("distR", "114300");
                }
            }
            let k = d.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.id == m.id)).ok_or("dibujo no válido")?;
            d.hijos[k] = Hijo::E(nuevo);
            Ok(())
        })
    }
    /// Mayor identificador de dibujo del documento, que debe ser único.
    fn max_docpr(&self) -> u32 {
        let mut n = 0u32;
        let mut ver = |x: &Elem| {
            if x.es("docPr") || x.es("cNvPr") {
                n = n.max(x.atr("id").and_then(|v| v.parse().ok()).unwrap_or(0));
            }
        };
        self.arbol.raiz.recorrer(&mut ver);
        for p in &self.otras {
            p.arbol.raiz.recorrer(&mut ver);
        }
        n.min(u32::MAX / 4)
    }
    pub fn poner_alternativo(&mut self, sel: Seleccion, id: u32, texto: &str) -> R<Seleccion> {
        let t: String = texto.chars().filter(|c| !c.is_control()).take(2000).collect();
        self.con_dibujo(sel, id, |_, d| {
            let x = marco_mut(d).and_then(|m| m.hijo_mut("docPr")).ok_or("dibujo no válido")?;
            if t.trim().is_empty() {
                x.quitar_atr("descr");
            } else {
                x.poner_atr("descr", t.trim());
            }
            Ok(())
        })
    }
    /// Borde de una imagen o contorno de una forma; `None` lo quita.
    pub fn borde_objeto(&mut self, sel: Seleccion, id: u32, borde: Option<(f32, u32)>) -> R<Seleccion> {
        self.con_dibujo(sel, id, |e, d| {
            let s = marco_mut(d).and_then(figura_mut).and_then(sppr_mut).ok_or("este objeto no tiene borde")?;
            let a = s.elems().find(|x| x.es("xfrm") || x.es("prstGeom")).map_or("a".to_string(), |x| x.prefijo().to_string());
            s.quitar("ln");
            let x = match borde {
                Some((g, c)) => format!("<{a}:ln w=\"{}\"><{a}:solidFill><{a}:srgbClr val=\"{c:06X}\"/></{a}:solidFill></{a}:ln>", emu(g.clamp(0.25, 20.))),
                None => format!("<{a}:ln><{a}:noFill/></{a}:ln>"),
            };
            let x = e.arbol.de_texto(&x);
            insertar(s, x, ORDEN_SPPR);
            Ok(())
        })
    }
    /// Relleno de una forma; `None` la deja transparente.
    pub fn relleno_objeto(&mut self, sel: Seleccion, id: u32, color: Option<u32>) -> R<Seleccion> {
        self.con_dibujo(sel, id, |e, d| {
            let f = marco_mut(d).and_then(figura_mut).filter(|f| f.es("wsp")).ok_or("solo las formas tienen relleno")?;
            let s = sppr_mut(f).ok_or("forma no válida")?;
            let a = s.elems().find(|x| x.es("xfrm") || x.es("prstGeom")).map_or("a".to_string(), |x| x.prefijo().to_string());
            for k in ["noFill", "solidFill", "gradFill", "pattFill", "blipFill"] {
                s.quitar(k);
            }
            let x = match color {
                Some(c) => format!("<{a}:solidFill><{a}:srgbClr val=\"{c:06X}\"/></{a}:solidFill>"),
                None => format!("<{a}:noFill/>"),
            };
            let x = e.arbol.de_texto(&x);
            insertar(s, x, ORDEN_SPPR);
            Ok(())
        })
    }
    /// Recorta una imagen por sus lados (fracciones). Lo que se ve conserva su escala.
    pub fn recortar_objeto(&mut self, sel: Seleccion, id: u32, r: [f32; 4]) -> R<Seleccion> {
        let r = r.map(|v| if v.is_finite() { v.clamp(0., 0.9) } else { 0. });
        if r[0] + r[2] > 0.95 || r[1] + r[3] > 0.95 {
            return Err("no puede quedar sin nada que ver".into());
        }
        let antes = self.info_objeto(id).ok_or("ese objeto no se puede cambiar aquí")?;
        if !antes.imagen {
            return Err("solo se recortan las imágenes".into());
        }
        let a = antes.recorte;
        let kx = (1. - r[0] - r[2]) / (1. - a[0] - a[2]).max(0.05);
        let ky = (1. - r[1] - r[3]) / (1. - a[1] - a[3]).max(0.05);
        let (w, h) = (antes.ancho * kx, antes.alto * ky);
        self.con_dibujo(sel, id, |e, d| {
            let m = marco_mut(d).ok_or("dibujo no válido")?;
            for x in [m.hijo_mut("extent")].into_iter().flatten() {
                x.poner_atr("cx", &emu(w));
                x.poner_atr("cy", &emu(h));
            }
            let f = figura_mut(m).ok_or("dibujo no válido")?;
            if let Some(x) = sppr_mut(f).and_then(|s| s.hijo_mut("xfrm")).and_then(|x| x.hijo_mut("ext")) {
                x.poner_atr("cx", &emu(w));
                x.poner_atr("cy", &emu(h));
            }
            let b = f.hijo_mut("blipFill").ok_or("imagen no válida")?;
            let pre = b.elems().find(|x| x.es("blip")).map_or("a".to_string(), |x| x.prefijo().to_string());
            b.quitar("srcRect");
            if r.iter().any(|v| *v > 0.) {
                let v: Vec<String> = r.iter().map(|x| ((x * 100_000.).round() as i64).to_string()).collect();
                let x = e.arbol.de_texto(&format!("<{pre}:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", v[0], v[1], v[2], v[3]));
                let k = b.hijos.iter().position(|h| matches!(h, Hijo::E(y) if y.es("blip"))).map_or(0, |k| k + 1);
                b.hijos.insert(k, Hijo::E(x));
            }
            Ok(())
        })
    }
    /// Cambia los datos de una imagen (por ejemplo, girada). Con `cruzar`, se cambian el ancho y el alto.
    pub fn cambiar_imagen(&mut self, sel: Seleccion, id: u32, datos: Vec<u8>, ext: &str, cruzar: bool) -> R<Seleccion> {
        let antes = self.info_objeto(id).ok_or("ese objeto no se puede cambiar aquí")?;
        if !antes.imagen {
            return Err("eso no es una imagen".into());
        }
        let dir = self.parte.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| !self.q.existe(&format!("{dir}/media/imagen{n}.{ext}"))).unwrap_or(1);
        let tipo = if ext == "jpg" { "image/jpeg".into() } else { format!("image/{ext}") };
        self.q.renovar();
        let parte = self.parte.clone();
        let rel = ooxml::partes::anadir_parte(&mut self.q, &parte, &format!("{dir}/media/imagen{n}.{ext}"), datos, "image", &tipo).map_err(err)?;
        let (w, h) = if cruzar { (antes.alto, antes.ancho) } else { (antes.ancho, antes.alto) };
        self.con_dibujo(sel, id, |_, d| {
            let m = marco_mut(d).ok_or("dibujo no válido")?;
            if let Some(x) = m.hijo_mut("extent") {
                x.poner_atr("cx", &emu(w));
                x.poner_atr("cy", &emu(h));
            }
            let f = figura_mut(m).ok_or("dibujo no válido")?;
            if let Some(x) = sppr_mut(f).and_then(|s| s.hijo_mut("xfrm")).and_then(|x| x.hijo_mut("ext")) {
                x.poner_atr("cx", &emu(w));
                x.poner_atr("cy", &emu(h));
            }
            let b = f.hijo_mut("blipFill").and_then(|b| b.hijo_mut("blip")).ok_or("imagen no válida")?;
            b.poner_atr("r:embed", &rel);
            Ok(())
        })
    }

    /// Mete una forma o un cuadro de texto flotante junto al cursor.
    pub fn insertar_forma(&mut self, sel: Seleccion, f: &FormaNueva) -> R<Seleccion> {
        let n = self.max_docpr() + 1;
        let (w, h) = (f.ancho.clamp(4., 2000.), f.alto.clamp(if f.tipo == TipoForma::Linea { 0. } else { 4. }, 2000.));
        let geo = match f.tipo {
            TipoForma::Rectangulo | TipoForma::Cuadro => "rect",
            TipoForma::Redondeado => "roundRect",
            TipoForma::Elipse => "ellipse",
            TipoForma::Flecha => "rightArrow",
            TipoForma::Linea => "line",
        };
        let relleno = match (f.tipo, f.relleno) {
            (TipoForma::Linea, _) | (_, None) => "<a:noFill/>".to_string(),
            (_, Some(c)) => format!("<a:solidFill><a:srgbClr val=\"{c:06X}\"/></a:solidFill>"),
        };
        let ln = match f.contorno {
            Some((g, c)) => format!("<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"{c:06X}\"/></a:solidFill></a:ln>", emu(g.clamp(0.25, 20.))),
            None => "<a:ln><a:noFill/></a:ln>".into(),
        };
        let parrafos: String = if f.tipo == TipoForma::Linea {
            String::new()
        } else {
            let t: String = f.texto.chars().filter(|c| *c == '\n' || !c.is_control()).take(5000).collect();
            let v: Vec<String> = t.split('\n').map(|l| format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/>{}</w:pPr>{}</w:p>", if f.tipo == TipoForma::Cuadro { "" } else { "<w:jc w:val=\"center\"/>" }, if l.is_empty() { String::new() } else { format!("<w:r><w:rPr><w:color w:val=\"000000\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", ooxml::arbol::escapar(l)) })).collect();
            format!("<wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx>", v.join(""))
        };
        let cuerpo = format!("<wps:bodyPr rot=\"0\" vert=\"horz\" wrap=\"square\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" anchor=\"{}\" anchorCtr=\"0\"><a:noAutofit/></wps:bodyPr>", if f.tipo == TipoForma::Cuadro { "t" } else { "ctr" });
        let (ajuste, detras) = if f.tipo == TipoForma::Cuadro { ("<wp:wrapSquare wrapText=\"bothSides\"/>", 0) } else { ("<wp:wrapNone/>", 0) };
        let nombre = match f.tipo {
            TipoForma::Cuadro => "Cuadro de texto",
            TipoForma::Linea => "Línea",
            _ => "Forma",
        };
        let xml = format!(
            "<w:drawing xmlns:wp=\"{WP}\" xmlns:a=\"{A}\" xmlns:wps=\"{WPS}\"><wp:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"{detras}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"{rel_x}\"><wp:posOffset>{pos_x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{pos_y}</wp:posOffset></wp:positionV><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{ajuste}<wp:docPr id=\"{n}\" name=\"{nombre} {n}\"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri=\"{WPS}\"><wps:wsp>{}<wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"{geo}\"><a:avLst/></a:prstGeom>{relleno}{ln}</wps:spPr>{parrafos}{cuerpo}</wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing>",
            251_658_240 + n,
            if f.tipo == TipoForma::Linea { "<wps:cNvCnPr/>" } else { "<wps:cNvSpPr/>" },
            cx = emu(w),
            cy = emu(h),
            rel_x = if f.x.is_some() { "page" } else { "column" },
            pos_x = emu(f.x.unwrap_or(0.).clamp(-2000., 4000.)),
            pos_y = emu(f.y.clamp(-4000., 4000.)),
        );
        self.meter_dibujo(sel, &xml)
    }
    /// Escribe un dibujo en el cursor, en una tirada propia.
    pub(super) fn meter_dibujo(&mut self, sel: Seleccion, xml: &str) -> R<Seleccion> {
        let xml = xml.to_string();
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let f = e.fuentes(a.p);
            let (pp, i, mut x) = e.donde(a.p)?;
            // Se escribe una marca y se cambia por el dibujo.
            e.insertar_en(&mut x, &f, a.i, "\t");
            let mut tab = None;
            let viejos: HashSet<u32> = f.iter().map(|y| y.id).collect();
            x.recorrer(&mut |y| {
                if y.es("tab") && !viejos.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let d = e.xml(&xml);
            let t = tab.and_then(|t| x.buscar_mut(t)).ok_or("no se puede poner aquí")?;
            *t = d;
            e.poner_parrafo(pp, i, x);
            let s = Sitio { p: a.p, i: a.i + 1 };
            Ok((s, s))
        })
    }

    /// What will have to be laid out again, without taking it.
    pub fn cambio_pendiente(&self) -> Cambio {
        self.cambio
    }
    /// Párrafo (del árbol) que contiene un elemento.
    fn parrafo_de(&self, id: u32) -> Option<u32> {
        let raiz = self.raiz(id);
        let c = raiz.camino(id)?;
        let k = (0..c.len()).rev().find(|k| raiz.en(&c[..*k]).is_some_and(|x| x.es("p")))?;
        raiz.en(&c[..k]).map(|p| p.id)
    }
    /// Quita el dibujo, y su tirada si se queda vacía.
    fn sacar_dibujo(x: &mut Elem, id: u32) -> Option<Elem> {
        let c = camino(x, id)?;
        let (k, padre) = c.split_last()?;
        let r = x.en_mut(padre)?;
        let d = match r.hijos.remove(*k) {
            Hijo::E(d) => d,
            _ => return None,
        };
        if x.en(padre).is_some_and(hueco) {
            if let Some((j, abuelo)) = padre.split_last() {
                if let Some(a) = x.en_mut(abuelo) {
                    a.hijos.remove(*j);
                }
            }
        }
        Some(d)
    }
    pub fn borrar_objeto(&mut self, sel: Seleccion, id: u32) -> R<Seleccion> {
        if self.dibujo(id).is_none() {
            return Err("ese objeto no se puede borrar aquí".into());
        }
        let p = self.parrafo_de(id).ok_or("no se encuentra el párrafo del objeto")?;
        self.paso(sel, false, |e| {
            let (pp, i, mut x) = e.donde(p)?;
            abrir_alternativa(&mut x, id);
            Self::sacar_dibujo(&mut x, id).ok_or("no se encuentra el objeto")?;
            e.poner_parrafo(pp, i, x);
            e.cerca(sel.1, None)
        })
    }
    /// Lleva un objeto en línea a otro sitio del texto.
    pub fn mover_en_linea(&mut self, sel: Seleccion, id: u32, destino: Sitio) -> R<Seleccion> {
        if self.info_objeto(id).is_none_or(|i| i.envoltura != Envoltura::EnLinea) {
            return Err("solo se llevan así los objetos en línea".into());
        }
        let p = self.parrafo_de(id).ok_or("no se encuentra el párrafo del objeto")?;
        let f = self.fuentes(p);
        let viejo = tramos(&f).find(|(_, y)| y.id == id).map(|x| x.0);
        self.paso(sel, false, |e| {
            let (pp, i, mut x) = e.donde(p)?;
            abrir_alternativa(&mut x, id);
            let d = Self::sacar_dibujo(&mut x, id).ok_or("no se encuentra el objeto")?;
            e.poner_parrafo(pp, i, x);
            e.releer()?;
            // Lo de detrás del sitio viejo, en el mismo párrafo, se ha corrido uno.
            let a = match viejo {
                Some(v) if destino.p == p && destino.i > v => Sitio { p, i: destino.i - 1 },
                _ => destino,
            };
            let f = e.fuentes(a.p);
            let (pp, i, mut x) = e.donde(a.p)?;
            e.insertar_en(&mut x, &f, a.i, "\t");
            let viejos: HashSet<u32> = f.iter().map(|y| y.id).collect();
            let mut tab = None;
            x.recorrer(&mut |y| {
                if y.es("tab") && !viejos.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let t = tab.and_then(|t| x.buscar_mut(t)).ok_or("no se puede poner aquí")?;
            *t = d;
            e.poner_parrafo(pp, i, x);
            let s = Sitio { p: a.p, i: a.i + 1 };
            Ok((s, s))
        })
    }
    /// Bytes de una imagen y su extensión.
    pub fn datos_imagen(&mut self, id: u32) -> Option<(Vec<u8>, String)> {
        let m = marco(self.dibujo(id)?)?;
        let b = figura(m)?.hijo("blipFill")?.hijo("blip")?;
        let rel = b.atr("embed")?;
        let parte = match self.parte_de_id(id) {
            Some(i) => self.otras[i].nombre.clone(),
            None => self.parte.clone(),
        };
        let r = self.q.relaciones(&parte).remove(&rel).filter(|r| !r.externa)?;
        let ext = r.destino.rsplit('.').next().unwrap_or("png").to_lowercase();
        Some((self.q.parte(&r.destino).ok()?, ext))
    }
    /// Texto de una forma o un cuadro de texto, con un párrafo por línea.
    pub fn texto_forma(&self, id: u32) -> Option<String> {
        let f = figura(marco(self.dibujo(id)?)?)?;
        let c = f.hijo("txbx")?.hijo("txbxContent")?;
        let mut v = vec![];
        for p in c.elems().filter(|x| x.es("p")) {
            let mut s = String::new();
            p.recorrer(&mut |x| {
                if x.es("t") {
                    s.push_str(&x.texto());
                }
            });
            v.push(s);
        }
        Some(v.join("\n"))
    }
    /// Cambia el texto de una forma conservando el formato del primer párrafo y de su primera tirada.
    pub fn poner_texto_forma(&mut self, sel: Seleccion, id: u32, texto: &str) -> R<Seleccion> {
        let t: String = texto.chars().filter(|c| *c == '\n' || !c.is_control()).take(5000).collect();
        self.con_dibujo(sel, id, |e, d| {
            let f = marco_mut(d).and_then(figura_mut).filter(|f| f.es("wsp")).ok_or("solo las formas llevan texto")?;
            if f.hijo("txbx").is_none() {
                let pre = f.prefijo().to_string();
                let x = e.arbol.de_texto(&format!("<{pre}:txbx><w:txbxContent/></{pre}:txbx>"));
                let k = f.hijos.iter().position(|h| matches!(h, Hijo::E(y) if y.es("bodyPr"))).unwrap_or(f.hijos.len());
                f.hijos.insert(k, Hijo::E(x));
            }
            let c = f.hijo_mut("txbx").and_then(|x| x.hijo_mut("txbxContent")).ok_or("forma no válida")?;
            let ppr = c.elems().find(|x| x.es("p")).and_then(|p| p.hijo("pPr")).cloned();
            let rpr = c.elems().find(|x| x.es("p")).and_then(|p| p.elems().find(|r| r.es("r"))).and_then(|r| r.hijo("rPr")).cloned();
            c.hijos.retain(|h| !matches!(h, Hijo::E(y) if y.es("p")));
            for l in t.split('\n') {
                let mut p = e.e("p", &[]);
                if let Some(x) = &ppr {
                    p.hijos.push(Hijo::E(e.arbol.copia(x)));
                }
                if !l.is_empty() {
                    let mut r = e.e("r", &[]);
                    if let Some(x) = &rpr {
                        r.hijos.push(Hijo::E(e.arbol.copia(x)));
                    }
                    let mut w = e.e("t", &[]);
                    w.poner_atr("xml:space", "preserve");
                    w.hijos.push(Hijo::T(l.into()));
                    r.hijos.push(Hijo::E(w));
                    p.hijos.push(Hijo::E(r));
                }
                c.hijos.push(Hijo::E(p));
            }
            Ok(())
        })
    }
}
