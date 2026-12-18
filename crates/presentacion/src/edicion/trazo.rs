//! Drawing operations shared by RustyImpress and RustyDraw: lines, arrows and connectors that
//! follow their shapes, freeform lines, any preset shape, rotation, line style and grouping.
//! Everything goes through `hacer`, so each operation is one undo step.
use super::*;
use std::collections::HashMap;

/// End of a connector glued to a shape: the shape (its element in the slide tree) and the
/// connection site, with the OOXML rectangle convention: 0 top, 1 left, 2 bottom, 3 right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Union {
    pub forma: u32,
    pub sitio: u8,
}

/// Arrowheads that can be put on a line end.
pub const PUNTAS: [(&str, &str); 6] = [("Sin punta", "none"), ("Triángulo", "triangle"), ("Flecha", "arrow"), ("Flecha fina", "stealth"), ("Círculo", "oval"), ("Rombo", "diamond")];
/// Line dashes: name and `prstDash`.
pub const GUIONES: [(&str, &str); 5] = [("Continua", "solid"), ("Puntos", "sysDot"), ("Rayas", "dash"), ("Raya y punto", "dashDot"), ("Rayas largas", "lgDash")];

/// Place of a shape in slide points, with its rotation in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Xf {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
    pub fh: bool,
    pub fv: bool,
}
impl Xf {
    fn centro(&self) -> (f32, f32) {
        (self.x + self.w / 2., self.y + self.h / 2.)
    }
    fn girado(&self, p: (f32, f32)) -> (f32, f32) {
        girar_punto(p, self.centro(), self.rot)
    }
    /// Connection site in slide points.
    pub fn sitio(&self, k: u8) -> (f32, f32) {
        let (cx, cy) = self.centro();
        let p = match k % 4 {
            0 => (cx, self.y),
            1 => (self.x, cy),
            2 => (cx, self.y + self.h),
            _ => (self.x + self.w, cy),
        };
        self.girado(p)
    }
    /// Ends of a line drawn in this box: its flips say which corner is the start.
    pub fn extremos(&self) -> [(f32, f32); 2] {
        let a = (if self.fh { self.x + self.w } else { self.x }, if self.fv { self.y + self.h } else { self.y });
        let b = (if self.fh { self.x } else { self.x + self.w }, if self.fv { self.y } else { self.y + self.h });
        [self.girado(a), self.girado(b)]
    }
    /// Box of a line from `a` to `b`, without rotation.
    pub fn de_extremos(a: (f32, f32), b: (f32, f32)) -> Xf {
        Xf { x: a.0.min(b.0), y: a.1.min(b.1), w: (b.0 - a.0).abs(), h: (b.1 - a.1).abs(), rot: 0., fh: b.0 < a.0, fv: b.1 < a.1 }
    }
    /// Axis-aligned box around the rotated shape.
    fn envolvente(&self) -> [f32; 4] {
        let c = [(self.x, self.y), (self.x + self.w, self.y), (self.x + self.w, self.y + self.h), (self.x, self.y + self.h)].map(|p| self.girado(p));
        let (x0, y0) = c.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let (x1, y1) = c.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        [x0, y0, x1 - x0, y1 - y0]
    }
}

pub(crate) fn girar_punto(p: (f32, f32), c: (f32, f32), grados: f32) -> (f32, f32) {
    if grados == 0. {
        return p;
    }
    let (s, k) = grados.to_radians().sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * k - dy * s, c.1 + dx * s + dy * k)
}

fn num(e: Option<&Elem>, k: &str) -> f32 {
    e.and_then(|e| e.atr(k)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.) as f32
}
fn si(v: Option<String>) -> bool {
    matches!(v.as_deref(), Some("1" | "true"))
}
/// Own place of an element, if it says it.
pub(crate) fn xf_de(s: &Elem) -> Option<Xf> {
    let x = xfrm_de(s)?;
    let (o, e) = (x.hijo("off"), x.hijo("ext"));
    o?;
    Some(Xf {
        x: num(o, "x") / EMU,
        y: num(o, "y") / EMU,
        w: num(e, "cx").max(0.) / EMU,
        h: num(e, "cy").max(0.) / EMU,
        rot: (num(Some(x), "rot") / 60_000.).rem_euclid(360.),
        fh: si(x.atr("flipH")),
        fv: si(x.atr("flipV")),
    })
}
/// Writes the whole place of an element: position, size, rotation and flips.
fn poner_xf(a: &mut Arbol, s: &mut Elem, g: Xf, pa: &str) {
    poner_xfrm(a, s, [g.x, g.y, g.w, g.h], pa);
    let cont = match s.local() {
        "grpSp" => "grpSpPr",
        "graphicFrame" => return,
        _ => "spPr",
    };
    let Some(x) = s.hijo_mut(cont).and_then(|c| c.hijo_mut("xfrm")) else { return };
    let rot = (g.rot.rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000;
    if rot == 0 {
        x.quitar_atr("rot");
    } else {
        x.poner_atr("rot", &rot.to_string());
    }
    for (k, v) in [("flipH", g.fh), ("flipV", g.fv)] {
        if v {
            x.poner_atr(k, "1");
        } else {
            x.quitar_atr(k);
        }
    }
}
/// `cNvPr id` of a shape.
fn cnv(e: &Elem) -> Option<u32> {
    e.elems().find(|h| h.local().starts_with("nv"))?.hijo("cNvPr")?.atr("id")?.parse().ok()
}
/// Absolute place of every shape with a `cNvPr id`, inside groups too (group rotation is not
/// followed: a connector to a shape inside a rotated group ends at its unrotated site).
fn cajas_por_cnv(t: &Elem) -> HashMap<u32, Xf> {
    fn ir(t: &Elem, m: &mut HashMap<u32, Xf>, paso: [f32; 6], prof: usize) {
        if prof > 20 {
            return;
        }
        for s in t.elems() {
            let Some(g) = xf_de(s) else { continue };
            let [ox, oy, cx, cy, sx, sy] = paso;
            let g2 = Xf { x: (g.x - cx) * sx + ox, y: (g.y - cy) * sy + oy, w: g.w * sx, h: g.h * sy, ..g };
            if let Some(id) = cnv(s) {
                m.insert(id, g2);
            }
            if s.es("grpSp") {
                let x = xfrm_de(s);
                let (co, ce) = (x.and_then(|x| x.hijo("chOff")), x.and_then(|x| x.hijo("chExt")));
                let (chx, chy) = (num(co, "x") / EMU, num(co, "y") / EMU);
                let (chw, chh) = (num(ce, "cx") / EMU, num(ce, "cy") / EMU);
                let k = |a: f32, b: f32| if b > 0. { (a / b).min(1e4) } else { 1. };
                ir(s, m, [g2.x, g2.y, chx, chy, k(g2.w, chw), k(g2.h, chh)], prof + 1);
            }
        }
    }
    let mut m = HashMap::new();
    ir(t, &mut m, [0., 0., 0., 0., 1., 1.], 0);
    m
}
/// Glued ends of a connector: (`stCxn`, `endCxn`) as (`cNvPr id`, site).
fn uniones_de(e: &Elem) -> [Option<(u32, u8)>; 2] {
    let c = e.hijo("nvCxnSpPr").and_then(|n| n.hijo("cNvCxnSpPr"));
    ["stCxn", "endCxn"].map(|k| {
        let u = c?.hijo(k)?;
        Some((u.atr("id")?.parse().ok()?, u.atr("idx").and_then(|i| i.parse().ok()).unwrap_or(0)))
    })
}
/// Site of `g` closest to `p`.
fn sitio_cercano(g: &Xf, p: (f32, f32)) -> u8 {
    (0..4u8).min_by(|a, b| {
        let d = |k: u8| {
            let q = g.sitio(k);
            (q.0 - p.0).hypot(q.1 - p.1)
        };
        d(*a).total_cmp(&d(*b))
    }).unwrap_or(0)
}

/// Moves the glued ends of every connector of a slide to their shapes, choosing on each
/// shape the site that faces the other end. A shape that is gone ungLues that end.
pub(crate) fn reconectar(a: &mut Arbol) {
    let Some(t) = arbol_de(&a.raiz) else { return };
    let cajas = cajas_por_cnv(t);
    let mut cambios = vec![];
    for c in t.elems().filter(|e| e.es("cxnSp")) {
        let u = uniones_de(c);
        if u.iter().all(Option::is_none) {
            continue;
        }
        let Some(g) = xf_de(c) else { continue };
        let [mut p0, mut p1] = g.extremos();
        let destinos = u.map(|x| x.and_then(|(id, _)| cajas.get(&id).copied().map(|g| (id, g))));
        // First guess each end from the other shape's centre (or the free end).
        let mira = |k: usize, p: (f32, f32)| destinos[k].map_or(p, |(_, g)| g.centro());
        let (m0, m1) = (mira(0, p0), mira(1, p1));
        let mut sitios = [None, None];
        if let Some((id, g)) = destinos[0] {
            let k = sitio_cercano(&g, m1);
            p0 = g.sitio(k);
            sitios[0] = Some((id, k));
        }
        if let Some((id, g)) = destinos[1] {
            let k = sitio_cercano(&g, p0);
            p1 = g.sitio(k);
            sitios[1] = Some((id, k));
        }
        // The start again, now that the end is known.
        if let Some((id, g)) = destinos[0] {
            let k = sitio_cercano(&g, if destinos[1].is_some() { p1 } else { m0 });
            p0 = g.sitio(k);
            sitios[0] = Some((id, k));
        }
        cambios.push((c.id, Xf::de_extremos(p0, p1), sitios));
    }
    if cambios.is_empty() {
        return;
    }
    let pa = prefijo(&mut a.raiz, A, "a");
    for (id, g, sitios) in cambios {
        let Some(mut f) = arbol_de(&a.raiz).and_then(|t| t.elems().find(|e| e.id == id)).cloned() else { continue };
        poner_xf(a, &mut f, g, &pa);
        if let Some(c) = f.hijo_mut("nvCxnSpPr").and_then(|n| n.hijo_mut("cNvCxnSpPr")) {
            for (k, s) in ["stCxn", "endCxn"].into_iter().zip(sitios) {
                match (s, c.hijo_mut(k)) {
                    (Some((cid, idx)), Some(e)) => {
                        e.poner_atr("id", &cid.to_string());
                        e.poner_atr("idx", &idx.to_string());
                    }
                    (None, _) => {
                        c.quitar(k);
                    }
                    _ => {}
                }
            }
        }
        if let Some(d) = arbol_mut(&mut a.raiz).and_then(|t| t.elems_mut().find(|e| e.id == id)) {
            *d = f;
        }
    }
}

/// Theme style of new shapes: line, fill and font references, as `insertar_forma` writes them.
fn estilo(p: &str, a: &str, ln: u32, relleno: u32, letra: &str) -> String {
    format!("<{p}:style><{a}:lnRef idx=\"{ln}\"><{a}:schemeClr val=\"accent1\">{}</{a}:schemeClr></{a}:lnRef><{a}:fillRef idx=\"{relleno}\"><{a}:schemeClr val=\"accent1\"/></{a}:fillRef><{a}:effectRef idx=\"0\"><{a}:schemeClr val=\"accent1\"/></{a}:effectRef><{a}:fontRef idx=\"minor\"><{a}:schemeClr val=\"{letra}\"/></{a}:fontRef></{p}:style>", if ln == 2 { format!("<{a}:shade val=\"50000\"/>") } else { String::new() })
}
fn xfrm_txt(a: &str, g: Xf) -> String {
    let rot = (g.rot.rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000;
    let mut at = String::new();
    if rot != 0 {
        at += &format!(" rot=\"{rot}\"");
    }
    if g.fh {
        at += " flipH=\"1\"";
    }
    if g.fv {
        at += " flipV=\"1\"";
    }
    format!("<{a}:xfrm{at}><{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/></{a}:xfrm>", emu(g.x), emu(g.y), emu(g.w.max(0.)), emu(g.h.max(0.)))
}
fn valida(p: (f32, f32)) -> bool {
    p.0.is_finite() && p.1.is_finite() && p.0.abs() < 1e6 && p.1.abs() < 1e6
}

impl Editor {
    /// A new drawing: one blank A4 landscape page.
    pub fn dibujo_en_blanco() -> Editor {
        Self::de_paquete(plantilla::dibujo()).expect("plantilla propia")
    }
    /// Inserts XML of a new shape in front, as one change together with `despues`.
    fn meter_y(&mut self, i: usize, hacer: impl FnOnce(&str, &str, u32) -> R<String>, despues: impl FnOnce(&mut Arbol)) -> R<u32> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pp = x.0.raiz.prefijo().to_string();
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let n = siguiente_cnv(&x.0.raiz);
            let s = hacer(&pp, &pa, n)?;
            let f = x.0.de_texto(&s);
            let id = f.id;
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            let k = t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if f.es("extLst"))).unwrap_or(t.hijos.len());
            t.hijos.insert(k, Hijo::E(f));
            despues(&mut x.0);
            Ok(id)
        })
    }
    /// `cNvPr id` of each shape of a slide by its tree element.
    fn cnv_de(&mut self, i: usize, ids: &[u32]) -> R<Vec<Option<u32>>> {
        let x = self.xml(i)?;
        let t = arbol_de(&x.0.raiz).ok_or("diapositiva sin formas")?;
        Ok(ids.iter().map(|id| t.elems().find(|e| e.id == *id).and_then(cnv)).collect())
    }
    /// A line from `a` to `b` in slide points. `puntas`: arrowhead at the start and at the end
    /// (`PUNTAS` types). Glued ends become a connector that follows its shapes.
    pub fn insertar_linea(&mut self, i: usize, a: (f32, f32), b: (f32, f32), puntas: [&str; 2], uniones: [Option<Union>; 2]) -> R<u32> {
        if !valida(a) || !valida(b) {
            return Err("ese sitio no vale".into());
        }
        let ids: Vec<u32> = uniones.iter().flatten().map(|u| u.forma).collect();
        let cnvs = self.cnv_de(i, &ids)?;
        let mut k = cnvs.into_iter();
        let glue: Vec<Option<(u32, u8)>> = uniones.iter().map(|u| u.and_then(|u| Some((k.next().flatten()?, u.sitio % 4)))).collect();
        let conector = glue.iter().any(Option::is_some);
        let g = Xf::de_extremos(a, b);
        let puntas = puntas.map(|p| PUNTAS.iter().find(|x| x.1 == p).map_or("none", |x| x.1));
        self.meter_y(
            i,
            |p, a, n| {
                let mut c = String::new();
                for (k, u) in ["stCxn", "endCxn"].iter().zip(&glue) {
                    if let Some((id, idx)) = u {
                        c += &format!("<{a}:{k} id=\"{id}\" idx=\"{idx}\"/>");
                    }
                }
                let mut ln = String::new();
                for (k, t) in ["headEnd", "tailEnd"].iter().zip(puntas) {
                    if t != "none" {
                        ln += &format!("<{a}:{k} type=\"{t}\" w=\"lg\" len=\"lg\"/>");
                    }
                }
                let (nombre, geo) = if conector { ("Conector", "straightConnector1") } else if puntas.iter().any(|p| *p != "none") { ("Flecha", "straightConnector1") } else { ("Línea", "line") };
                Ok(format!("<{p}:cxnSp><{p}:nvCxnSpPr><{p}:cNvPr id=\"{n}\" name=\"{nombre} {n}\"/><{p}:cNvCxnSpPr>{c}</{p}:cNvCxnSpPr><{p}:nvPr/></{p}:nvCxnSpPr><{p}:spPr>{}<{a}:prstGeom prst=\"{geo}\"><{a}:avLst/></{a}:prstGeom><{a}:ln w=\"19050\">{ln}</{a}:ln></{p}:spPr>{}</{p}:cxnSp>", xfrm_txt(a, g), estilo(p, a, 1, 0, "tx1")))
            },
            reconectar,
        )
    }
    /// Moves the ends of a line. `uniones`: what each end is glued to now (`None`, free).
    pub fn poner_extremos(&mut self, i: usize, id: u32, a: (f32, f32), b: (f32, f32), uniones: [Option<Union>; 2]) -> R<()> {
        if !valida(a) || !valida(b) {
            return Err("ese sitio no vale".into());
        }
        let ids: Vec<u32> = uniones.iter().flatten().map(|u| u.forma).collect();
        let cnvs = self.cnv_de(i, &ids)?;
        let mut k = cnvs.into_iter();
        let glue: Vec<Option<(u32, u8)>> = uniones.iter().map(|u| u.and_then(|u| Some((k.next().flatten()?, u.sitio % 4)))).collect();
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let mut f = Self::forma_mut(&mut x.0, id)?.clone();
            if !matches!(f.local(), "cxnSp" | "sp") {
                return Err("no es una línea".into());
            }
            poner_xf(&mut x.0, &mut f, Xf::de_extremos(a, b), &pa);
            if f.es("cxnSp") {
                let pre = f.prefijo().to_string();
                let nv = f.hijo("nvCxnSpPr").is_some();
                if nv {
                    if f.hijo("nvCxnSpPr").and_then(|n| n.hijo("cNvCxnSpPr")).is_none() {
                        let c = x.0.nuevo(&format!("{pre}{}cNvCxnSpPr", if pre.is_empty() { "" } else { ":" }));
                        insertar(f.hijo_mut("nvCxnSpPr").expect("nv"), c, &["cNvPr", "cNvCxnSpPr", "nvPr"]);
                    }
                    let mut nuevos = vec![];
                    for (k, u) in ["stCxn", "endCxn"].iter().zip(&glue) {
                        if let Some((cid, idx)) = u {
                            let mut el = x.0.nuevo(&format!("{pa}:{k}"));
                            el.poner_atr("id", &cid.to_string());
                            el.poner_atr("idx", &idx.to_string());
                            nuevos.push(el);
                        }
                    }
                    let c = f.hijo_mut("nvCxnSpPr").and_then(|n| n.hijo_mut("cNvCxnSpPr")).expect("cNvCxnSpPr");
                    c.quitar("stCxn");
                    c.quitar("endCxn");
                    for el in nuevos {
                        insertar(c, el, &["cxnSpLocks", "stCxn", "endCxn", "extLst"]);
                    }
                }
            }
            *Self::forma_mut(&mut x.0, id)? = f;
            reconectar(&mut x.0);
            Ok(())
        })
    }
    /// A freehand line or polygon through `puntos` (slide points).
    pub fn insertar_trazo_libre(&mut self, i: usize, puntos: &[(f32, f32)], cerrado: bool) -> R<u32> {
        let v: Vec<(f32, f32)> = puntos.iter().copied().filter(|p| valida(*p)).take(20_000).collect();
        if v.len() < 2 {
            return Err("hacen falta al menos dos puntos".into());
        }
        let (x0, y0) = v.iter().fold((f32::MAX, f32::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let (x1, y1) = v.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        let g = Xf { x: x0, y: y0, w: (x1 - x0).max(0.), h: (y1 - y0).max(0.), ..Default::default() };
        self.meter_y(
            i,
            |p, a, n| {
                let (w, h) = (emu(g.w), emu(g.h));
                let pt = |q: &(f32, f32)| format!("<{a}:pt x=\"{}\" y=\"{}\"/>", emu(q.0 - x0), emu(q.1 - y0));
                let mut camino = format!("<{a}:moveTo>{}</{a}:moveTo>", pt(&v[0]));
                for q in &v[1..] {
                    camino += &format!("<{a}:lnTo>{}</{a}:lnTo>", pt(q));
                }
                if cerrado {
                    camino += &format!("<{a}:close/>");
                }
                let relleno = if cerrado { "" } else { " fill=\"none\"" };
                let geo = format!("<{a}:custGeom><{a}:avLst/><{a}:gdLst/><{a}:ahLst/><{a}:cxnLst/><{a}:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><{a}:pathLst><{a}:path w=\"{w}\" h=\"{h}\"{relleno}>{camino}</{a}:path></{a}:pathLst></{a}:custGeom>");
                let (nombre, est, ln) = if cerrado { ("Polígono", estilo(p, a, 2, 1, "lt1"), String::new()) } else { ("Línea a mano alzada", estilo(p, a, 1, 0, "tx1"), format!("<{a}:noFill/><{a}:ln w=\"19050\"/>")) };
                Ok(format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{nombre} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}{geo}{ln}</{p}:spPr>{est}</{p}:sp>", xfrm_txt(a, g)))
            },
            |_| {},
        )
    }
    /// Any preset shape (`rect`, `ellipse`, `star5`…) in a box of slide points.
    pub fn insertar_geometria(&mut self, i: usize, nombre: &str, prst: &str, c: [f32; 4]) -> R<u32> {
        if !c.iter().all(|v| v.is_finite() && v.abs() < 1e6) || prst.is_empty() || !prst.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err("esa forma no vale".into());
        }
        let g = Xf { x: c[0], y: c[1], w: c[2].max(1.), h: c[3].max(1.), ..Default::default() };
        let nombre = ooxml::arbol::escapar(nombre);
        self.meter_y(
            i,
            |p, a, n| Ok(format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{nombre} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}<{a}:prstGeom prst=\"{prst}\"><{a}:avLst/></{a}:prstGeom></{p}:spPr>{}<{p}:txBody><{a}:bodyPr rtlCol=\"0\" anchor=\"ctr\"/><{a}:lstStyle/><{a}:p><{a}:pPr algn=\"ctr\"/><{a}:endParaRPr lang=\"es-ES\" dirty=\"0\"/></{a}:p></{p}:txBody></{p}:sp>", xfrm_txt(a, g), estilo(p, a, 2, 1, "lt1"))),
            |_| {},
        )
    }
    /// Rotation of shapes in degrees, clockwise: absolute, or added to what they have.
    pub fn girar(&mut self, i: usize, ids: &[u32], grados: f32, sumar: bool) -> R<()> {
        if !grados.is_finite() {
            return Err("ese giro no vale".into());
        }
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            for id in ids {
                let mut f = Self::forma_mut(&mut x.0, *id)?.clone();
                for s in sitios_mut(&mut f) {
                    if !matches!(s.local(), "sp" | "cxnSp" | "pic" | "grpSp") {
                        continue;
                    }
                    let Some(g) = xf_de(s) else { continue };
                    let rot = if sumar { g.rot + grados } else { grados };
                    poner_xf(&mut x.0, s, Xf { rot: rot.rem_euclid(360.), ..g }, &pa);
                }
                *Self::forma_mut(&mut x.0, *id)? = f;
            }
            reconectar(&mut x.0);
            Ok(())
        })
    }
    /// Flips shapes horizontally or vertically.
    pub fn voltear(&mut self, i: usize, ids: &[u32], horizontal: bool) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            for id in ids {
                let mut f = Self::forma_mut(&mut x.0, *id)?.clone();
                for s in sitios_mut(&mut f) {
                    let Some(g) = xf_de(s).filter(|_| matches!(s.local(), "sp" | "cxnSp" | "pic" | "grpSp")) else { continue };
                    // Mirroring a rotated shape also mirrors its angle.
                    let g = if horizontal { Xf { fh: !g.fh, rot: (360. - g.rot).rem_euclid(360.), ..g } } else { Xf { fv: !g.fv, rot: (360. - g.rot).rem_euclid(360.), ..g } };
                    poner_xf(&mut x.0, s, g, &pa);
                }
                *Self::forma_mut(&mut x.0, *id)? = f;
            }
            reconectar(&mut x.0);
            Ok(())
        })
    }
    /// Line width in points and dash (`GUIONES`), each only if given.
    pub fn poner_linea(&mut self, i: usize, ids: &[u32], ancho: Option<f32>, guion: Option<&str>) -> R<()> {
        let guion = guion.map(|g| GUIONES.iter().find(|x| x.1 == g).map_or("solid", |x| x.1));
        self.cambiar_ln(i, ids, |a, ln, pa| {
            if let Some(w) = ancho {
                ln.poner_atr("w", &emu(w.clamp(0., 200.)));
            }
            if let Some(g) = guion {
                ln.quitar("prstDash");
                ln.quitar("custDash");
                let mut d = a.nuevo(&format!("{pa}:prstDash"));
                d.poner_atr("val", g);
                insertar(ln, d, ORDEN_LN);
            }
        })
    }
    /// Arrowheads at the start and the end of lines (`PUNTAS` types), each only if given.
    pub fn poner_puntas(&mut self, i: usize, ids: &[u32], ini: Option<&str>, fin: Option<&str>) -> R<()> {
        let t = |p: Option<&str>| p.map(|p| PUNTAS.iter().find(|x| x.1 == p).map_or("none", |x| x.1));
        let (ini, fin) = (t(ini), t(fin));
        self.cambiar_ln(i, ids, |a, ln, pa| {
            for (k, v) in [("headEnd", ini), ("tailEnd", fin)] {
                let Some(v) = v else { continue };
                ln.quitar(k);
                if v != "none" {
                    let mut e = a.nuevo(&format!("{pa}:{k}"));
                    e.poner_atr("type", v);
                    // Large heads: the medium ones are hard to see on thin lines.
                    e.poner_atr("w", "lg");
                    e.poner_atr("len", "lg");
                    insertar(ln, e, ORDEN_LN);
                }
            }
        })
    }
    fn cambiar_ln(&mut self, i: usize, ids: &[u32], cambio: impl Fn(&mut Arbol, &mut Elem, &str)) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            for id in ids {
                let mut f = Self::forma_mut(&mut x.0, *id)?.clone();
                for s in sitios_mut(&mut f) {
                    if !matches!(s.local(), "sp" | "cxnSp" | "pic") {
                        continue;
                    }
                    let pre = s.prefijo().to_string();
                    if s.hijo("spPr").is_none() {
                        let sp = x.0.nuevo(&if pre.is_empty() { "spPr".into() } else { format!("{pre}:spPr") });
                        insertar(s, sp, ORDEN_SP);
                    }
                    let mut sp = s.hijo("spPr").cloned().expect("spPr");
                    if sp.hijo("ln").is_none() {
                        let ln = x.0.nuevo(&format!("{pa}:ln"));
                        insertar(&mut sp, ln, ORDEN_SPPR);
                    }
                    cambio(&mut x.0, sp.hijo_mut("ln").expect("ln"), &pa);
                    *s.hijo_mut("spPr").expect("spPr") = sp;
                }
                *Self::forma_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// Groups shapes. `formas`: each shape with its box as drawn (shapes that inherit their place
    /// get it written). Returns the group.
    pub fn agrupar_formas(&mut self, i: usize, formas: &[(u32, [f32; 4])]) -> R<u32> {
        if formas.len() < 2 {
            return Err("para agrupar hacen falta dos formas o más".into());
        }
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pp = x.0.raiz.prefijo().to_string();
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let n = siguiente_cnv(&x.0.raiz);
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            let ids: Vec<u32> = formas.iter().map(|f| f.0).collect();
            // In their stacking order, at the place of the topmost one.
            let pos: Vec<usize> = t.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(f) if ids.contains(&f.id) && matches!(f.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame"))).map(|(k, _)| k).collect();
            if pos.len() < 2 {
                return Err("para agrupar hacen falta dos formas o más".into());
            }
            let mut hijos = vec![];
            for k in pos.iter().rev() {
                if let Hijo::E(f) = t.hijos.remove(*k) {
                    hijos.push(f);
                }
            }
            hijos.reverse();
            let sitio = pos[pos.len() - 1] + 1 - pos.len();
            let mut cajas = vec![];
            for f in &mut hijos {
                let g = match xf_de(f) {
                    Some(g) => g,
                    None => {
                        let c = formas.iter().find(|x| x.0 == f.id).map_or([0.; 4], |x| x.1);
                        for s in sitios_mut(f) {
                            poner_xfrm(&mut x.0, s, c, &pa);
                        }
                        Xf { x: c[0], y: c[1], w: c[2], h: c[3], ..Default::default() }
                    }
                };
                // A placeholder inside a group would lose its link: it becomes a plain shape.
                f.recorrer_mut(&mut |el| {
                    if el.es("nvPr") {
                        el.quitar("ph");
                    }
                });
                cajas.push(g.envolvente());
            }
            let x0 = cajas.iter().map(|c| c[0]).fold(f32::MAX, f32::min);
            let y0 = cajas.iter().map(|c| c[1]).fold(f32::MAX, f32::min);
            let x1 = cajas.iter().map(|c| c[0] + c[2]).fold(f32::MIN, f32::max);
            let y1 = cajas.iter().map(|c| c[1] + c[3]).fold(f32::MIN, f32::max);
            let (off, ext) = (format!("x=\"{}\" y=\"{}\"", emu(x0), emu(y0)), format!("cx=\"{}\" cy=\"{}\"", emu(x1 - x0), emu(y1 - y0)));
            let s = format!("<{pp}:grpSp><{pp}:nvGrpSpPr><{pp}:cNvPr id=\"{n}\" name=\"Grupo {n}\"/><{pp}:cNvGrpSpPr/><{pp}:nvPr/></{pp}:nvGrpSpPr><{pp}:grpSpPr><{pa}:xfrm><{pa}:off {off}/><{pa}:ext {ext}/><{pa}:chOff {off}/><{pa}:chExt {ext}/></{pa}:xfrm></{pp}:grpSpPr></{pp}:grpSp>");
            let mut grupo = x.0.de_texto(&s);
            grupo.hijos.extend(hijos.into_iter().map(Hijo::E));
            let id = grupo.id;
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            t.hijos.insert(sitio.min(t.hijos.len()), Hijo::E(grupo));
            Ok(id)
        })
    }
    /// Takes the shapes out of a group, where the group showed them. Returns them.
    pub fn desagrupar(&mut self, i: usize, id: u32) -> R<Vec<u32>> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            let k = t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if f.id == id && f.es("grpSp"))).ok_or("no es un grupo")?;
            let Hijo::E(grupo) = t.hijos.remove(k) else { return Err("no es un grupo".into()) };
            let g = xf_de(&grupo).unwrap_or_default();
            let xf = xfrm_de(&grupo);
            let (co, ce) = (xf.and_then(|x| x.hijo("chOff")), xf.and_then(|x| x.hijo("chExt")));
            let (chx, chy, chw, chh) = (num(co, "x") / EMU, num(co, "y") / EMU, num(ce, "cx") / EMU, num(ce, "cy") / EMU);
            let sx = if chw > 0. { g.w / chw } else { 1. };
            let sy = if chh > 0. { g.h / chh } else { 1. };
            let centro = g.centro();
            let mut sueltas = vec![];
            for h in grupo.hijos {
                let Hijo::E(mut f) = h else { continue };
                if !matches!(f.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame" | "AlternateContent") {
                    continue;
                }
                for s in sitios_mut(&mut f) {
                    let Some(c) = xf_de(s) else { continue };
                    let (cx, cy) = c.centro();
                    let mut p = ((cx - chx) * sx + g.x, (cy - chy) * sy + g.y);
                    let (mut fh, mut fv, mut rot) = (c.fh, c.fv, c.rot);
                    if g.fh {
                        p.0 = 2. * centro.0 - p.0;
                        fh = !fh;
                        rot = 360. - rot;
                    }
                    if g.fv {
                        p.1 = 2. * centro.1 - p.1;
                        fv = !fv;
                        rot = 360. - rot;
                    }
                    let p = girar_punto(p, centro, g.rot);
                    let (w, h) = (c.w * sx, c.h * sy);
                    let n = Xf { x: p.0 - w / 2., y: p.1 - h / 2., w, h, rot: (rot + g.rot).rem_euclid(360.), fh, fv };
                    poner_xf(&mut x.0, s, n, &pa);
                }
                sueltas.push(f);
            }
            let ids: Vec<u32> = sueltas.iter().map(|f| f.id).collect();
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            let k = k.min(t.hijos.len());
            t.hijos.splice(k..k, sueltas.into_iter().map(Hijo::E));
            reconectar(&mut x.0);
            Ok(ids)
        })
    }
    /// Place of a shape as written (for lines: their ends come from its flips).
    pub fn sitio_de(&mut self, i: usize, id: u32) -> Option<([f32; 4], f32, bool, bool)> {
        let x = self.xml(i).ok()?;
        let g = xf_de(arbol_de(&x.0.raiz)?.elems().find(|e| e.id == id)?)?;
        Some(([g.x, g.y, g.w, g.h], g.rot, g.fh, g.fv))
    }
    /// What each end of a connector is glued to: the shape's element and the site.
    pub fn uniones(&mut self, i: usize, id: u32) -> [Option<Union>; 2] {
        let Ok(x) = self.xml(i) else { return [None, None] };
        let Some(t) = arbol_de(&x.0.raiz) else { return [None, None] };
        let Some(c) = t.elems().find(|e| e.id == id) else { return [None, None] };
        uniones_de(c).map(|u| {
            let (cid, sitio) = u?;
            let forma = t.elems().find(|e| cnv(e) == Some(cid))?.id;
            Some(Union { forma, sitio })
        })
    }
}

#[cfg(test)]
#[path = "pruebas_trazo.rs"]
mod pruebas;
