//! PPTX to the model.
use super::modelo::*;
use super::Zip;
use ooxml::tema::Tema;
use ooxml::xml::Nodo;
use std::collections::HashMap;
use std::rc::Rc;

struct Rel {
    tipo: String,
    destino: String,
    externa: bool,
}

struct Parte {
    nodo: Nodo,
    rels: HashMap<String, Rel>,
}

/// A slide, its layout and its master, with the theme already mapped.
struct Capas {
    lamina: Option<Rc<Parte>>,
    diseno: Option<Rc<Parte>>,
    patron: Option<Rc<Parte>>,
    tema: Tema,
    /// Theme format lists (fills, lines, backgrounds).
    formato: Option<Rc<Parte>>,
}

struct Lector<'z, 'b> {
    z: &'z mut Zip<'b>,
    partes: HashMap<String, Option<Rc<Parte>>>,
    p: Pres,
    defecto: Option<Nodo>,
    formas: usize,
    /// Exact hatch of the shape being read (`extras`), for its `pattFill`.
    hatch_actual: Option<String>,
}

pub fn leer(z: &mut Zip) -> Result<Pres, String> {
    let mut l = Lector { z, partes: HashMap::new(), p: Pres::default(), defecto: None, formas: 0, hatch_actual: None };
    let principal = l.rels_de("").into_iter().find(|(_, r)| r.tipo == "officeDocument").map(|(_, r)| r.destino).ok_or("El archivo no es una presentación de PowerPoint.")?;
    let pres = l.parte(&principal).ok_or("El archivo no es una presentación de PowerPoint.")?;
    if !pres.nodo.es("presentation") {
        return Err("El archivo no es una presentación de PowerPoint.".into());
    }
    let tam = |k: &str, d: i64| pres.nodo.hijo("sldSz").and_then(|s| s.num::<i64>(k)).filter(|v| *v > 0).unwrap_or(d).clamp(914_400, 51_206_400);
    (l.p.ancho, l.p.alto) = (tam("cx", 12_192_000), tam("cy", 6_858_000));
    l.defecto = pres.nodo.hijo("defaultTextStyle").cloned();
    l.p.layers = super::extras::read_layers(&pres.nodo);
    if let Some(core) = l.z.leer("docProps/core.xml").and_then(|b| Nodo::leer(&b).ok()) {
        l.p.titulo = core.hijo("title").map(|t| t.texto.trim().to_string()).filter(|t| !t.is_empty());
        l.p.autor = core.hijo("creator").map(|t| t.texto.trim().to_string()).filter(|t| !t.is_empty());
    }
    let ids: Vec<String> = pres.nodo.hijo("sldIdLst").into_iter().flat_map(|x| x.todos("sldId")).filter_map(|s| s.rel("id")).filter_map(|i| pres.rels.get(i)).map(|r| r.destino.clone()).take(5000).collect();
    // One ODP master for each layout in use.
    let mut disenos: Vec<String> = vec![];
    for d in &ids {
        let Some(s) = l.parte(d) else {
            l.p.avisos.insert("alguna diapositiva está dañada y sale vacía".into());
            l.p.laminas.push(Lamina { con_patron: true, ..Default::default() });
            continue;
        };
        let dis = s.rels.values().find(|r| r.tipo == "slideLayout").map(|r| r.destino.clone()).unwrap_or_default();
        let patron = match disenos.iter().position(|x| *x == dis) {
            Some(i) => i,
            None => {
                disenos.push(dis.clone());
                let c = l.capas(None, &dis);
                let pat = l.patron(&c, disenos.len());
                l.p.patrones.push(pat);
                disenos.len() - 1
            }
        };
        let c = l.capas(Some(s.clone()), &dis);
        let lam = l.lamina(&c, patron);
        l.p.laminas.push(lam);
    }
    if l.p.patrones.is_empty() {
        l.p.patrones.push(Patron { nombre: "Predeterminado".into(), cuerpo: vec![Nivel::default(); 9], ..Default::default() });
    }
    if l.p.laminas.is_empty() {
        l.p.laminas.push(Lamina { con_patron: true, ..Default::default() });
    }
    Ok(l.p)
}

/// Theme with the colours in the order given by the master's colour map.
fn con_mapa(t: &Tema, m: Option<&Nodo>) -> Tema {
    let mut r = t.clone();
    if let Some(m) = m {
        for (i, k) in ["tx1", "bg1", "tx2", "bg2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"].iter().enumerate() {
            if let Some(c) = m.atr(k).and_then(|n| t.por_nombre(n)) {
                r.colores[i] = c;
            }
        }
    }
    r
}

fn color(t: &Tema, n: &Nodo, ph: Option<u32>) -> Option<Color> {
    t.color_alfa(n, ph).map(|(c, a)| Color { rgb: c, alfa: a as f32 })
}

fn num<T: std::str::FromStr>(n: Option<&Nodo>, k: &str) -> Option<T> {
    n?.num(k)
}

fn marcador_de(s: &Nodo) -> Option<(Clase, Option<u32>, &str)> {
    let ph = s.hijos.iter().find(|h| h.nombre.starts_with("nv"))?.hijo("nvPr")?.hijo("ph")?;
    let t = ph.atr("type").unwrap_or("obj");
    let c = match t {
        "title" => Clase::Titulo,
        "ctrTitle" => Clase::TituloCentrado,
        "subTitle" => Clase::Subtitulo,
        "body" => Clase::Cuerpo,
        "obj" => Clase::Objeto,
        "dt" => Clase::Fecha,
        "ftr" => Clase::Pie,
        "sldNum" => Clase::Numero,
        "hdr" => Clase::Encabezado,
        "sldImg" => Clase::MiniDiapo,
        "pic" | "clipArt" | "media" => Clase::Imagen,
        "chart" | "dgm" | "orgChart" => Clase::Grafico,
        "tbl" => Clase::Tabla,
        _ => Clase::Objeto,
    };
    Some((c, ph.num("idx"), t))
}

/// The layout or master placeholder that a slide placeholder inherits from.
fn heredado<'n>(arbol: &'n Nodo, clase: Clase, idx: Option<u32>, tipo: &str, patron: bool) -> Option<&'n Nodo> {
    let formas = arbol.ruta(&["cSld", "spTree"])?;
    fn familia(t: &str) -> &str {
        match t {
        "ctrTitle" | "title" => "title",
        "dt" | "ftr" | "sldNum" | "hdr" => t,
        _ => "body",
        }
    }
    let mut cand = formas.hijos.iter().filter(|s| marcador_de(s).is_some());
    if patron {
        return cand.find(|s| marcador_de(s).is_some_and(|m| familia(m.2) == familia(tipo)));
    }
    let v: Vec<&Nodo> = cand.by_ref().collect();
    if let Some(i) = idx {
        if let Some(s) = v.iter().find(|s| marcador_de(s).is_some_and(|m| m.1 == Some(i) && (m.0 == clase || i != 0))) {
            return Some(s);
        }
    }
    v.into_iter().find(|s| marcador_de(s).is_some_and(|m| m.2 == tipo || familia(m.2) == "title" && familia(tipo) == "title"))
}

impl<'z, 'b> Lector<'z, 'b> {
    fn rels_de(&mut self, parte: &str) -> HashMap<String, Rel> {
        let (dir, base) = parte.rsplit_once('/').unwrap_or(("", parte));
        let r = if dir.is_empty() { format!("_rels/{base}.rels") } else { format!("{dir}/_rels/{base}.rels") };
        let Some(n) = self.z.leer(&r).and_then(|b| Nodo::leer(&b).ok()) else { return HashMap::new() };
        n.todos("Relationship")
            .filter_map(|x| {
                let externa = x.atr("TargetMode") == Some("External");
                let d = x.atr("Target")?;
                Some((x.atr("Id")?.to_string(), Rel { tipo: x.atr("Type")?.rsplit('/').next()?.to_string(), destino: if externa { d.into() } else { ooxml::resolver(dir, d) }, externa }))
            })
            .collect()
    }

    fn parte(&mut self, n: &str) -> Option<Rc<Parte>> {
        if let Some(p) = self.partes.get(n) {
            return p.clone();
        }
        let r = self.z.leer(n).and_then(|b| Nodo::leer(&b).ok()).map(|nodo| Rc::new(Parte { nodo, rels: self.rels_de(n) }));
        self.partes.insert(n.into(), r.clone());
        r
    }

    fn de_tipo(&mut self, p: &Parte, tipo: &str) -> Option<Rc<Parte>> {
        let d = p.rels.values().find(|r| r.tipo == tipo)?.destino.clone();
        self.parte(&d)
    }

    fn capas(&mut self, lamina: Option<Rc<Parte>>, diseno: &str) -> Capas {
        let diseno = self.parte(diseno);
        let patron = diseno.as_ref().and_then(|d| self.de_tipo(d, "slideMaster"));
        let formato = patron.as_ref().and_then(|p| self.de_tipo(p, "theme"));
        let base = formato.as_ref().map(|t| Tema::leer(&t.nodo)).unwrap_or_default();
        let propio = |n: Option<&Rc<Parte>>| n.and_then(|n| n.nodo.ruta(&["clrMapOvr", "overrideClrMapping"])).cloned();
        let mapa = propio(lamina.as_ref()).or_else(|| propio(diseno.as_ref())).or_else(|| patron.as_ref().and_then(|p| p.nodo.hijo("clrMap")).cloned());
        Capas { tema: con_mapa(&base, mapa.as_ref()), lamina, diseno, patron, formato }
    }

    fn medio(&mut self, rels: &HashMap<String, Rel>, id: &str) -> Option<usize> {
        let r = rels.get(id).filter(|r| !r.externa)?;
        if !self.z.existe(&r.destino) {
            return None;
        }
        Some(self.p.medio(&r.destino))
    }

    fn relleno(&mut self, n: &Nodo, c: &Capas, rels: &HashMap<String, Rel>, ph: Option<u32>) -> Option<Relleno> {
        let f = n.hijos.iter().find(|h| matches!(&*h.nombre, "noFill" | "solidFill" | "gradFill" | "blipFill" | "pattFill" | "grpFill"))?;
        Some(match &*f.nombre {
            "noFill" => Relleno::Nada,
            "solidFill" => Relleno::Solido(color(&c.tema, f, ph)?),
            "gradFill" => {
                let mut paradas: Vec<(f32, Color)> = f.hijo("gsLst").into_iter().flat_map(|l| l.todos("gs")).take(50).filter_map(|g| Some(((g.num::<f32>("pos").unwrap_or(0.) / 100_000.).clamp(0., 1.), color(&c.tema, g, ph)?))).collect();
                paradas.sort_by(|a, b| a.0.total_cmp(&b.0));
                if paradas.is_empty() {
                    return None;
                }
                let radial = f.hijo("path").is_some();
                let angulo = num::<f32>(f.hijo("lin"), "ang").unwrap_or(0.) / 60_000.;
                Relleno::Degradado(Degradado { paradas, angulo, radial })
            }
            "blipFill" => {
                let m = f.hijo("blip").and_then(|b| b.rel("embed")).and_then(|i| self.medio(rels, i))?;
                Relleno::Imagen { medio: m, mosaico: f.hijo("tile").is_some() }
            }
            "pattFill" => {
                let fg = f.hijo("fgClr").and_then(|x| color(&c.tema, x, ph)).unwrap_or(Color::de(0));
                let bg = f.hijo("bgClr").and_then(|x| color(&c.tema, x, ph)).filter(|c| c.alfa > 0.);
                let exact = self.hatch_actual.take();
                match super::hatch::from_pattern(f.atr("prst").unwrap_or(""), fg, bg, exact.as_deref()) {
                    Some(h) => Relleno::Trama(h),
                    None => {
                        self.p.avisos.insert("las tramas de relleno se ven como color liso".into());
                        Relleno::Solido(fg)
                    }
                }
            }
            _ => return None,
        })
    }

    fn linea(&self, ln: &Nodo, c: &Capas, ph: Option<u32>) -> Option<Linea> {
        if ln.hijo("noFill").is_some() {
            return Some(Linea { color: None, ancho: 0, guion: Guion::Solido, ini: None, fin: None });
        }
        let col = ln.hijo("solidFill").and_then(|f| color(&c.tema, f, ph)).or_else(|| ln.ruta(&["gradFill", "gsLst", "gs"]).and_then(|g| color(&c.tema, g, ph)));
        let guion = match ln.hijo("prstDash").and_then(|d| d.atr("val")) {
            Some("sysDot" | "dot") => Guion::Punto,
            Some("dash" | "sysDash") => Guion::Raya,
            Some("dashDot" | "sysDashDot" | "lgDashDot" | "lgDashDotDot" | "sysDashDotDot") => Guion::RayaPunto,
            Some("lgDash") => Guion::RayaLarga,
            _ => Guion::Solido,
        };
        let punta = |k: &str| {
            Some(match ln.hijo(k)?.atr("type")? {
                "triangle" => Punta::Triangulo,
                "arrow" => Punta::Flecha,
                "stealth" => Punta::Sigilo,
                "oval" => Punta::Ovalo,
                "diamond" => Punta::Rombo,
                _ => return None,
            })
        };
        if col.is_none() && ln.atr("w").is_none() && punta("headEnd").is_none() && punta("tailEnd").is_none() && ln.hijo("prstDash").is_none() {
            return None;
        }
        Some(Linea { color: Some(col.unwrap_or(Color::de(0))), ancho: ln.num::<i64>("w").unwrap_or(9525).clamp(0, 20_116_800), guion, ini: punta("headEnd"), fin: punta("tailEnd") })
    }

    /// Theme fill or line by its index (`fillRef`, `lnRef`, `bgRef`).
    fn del_tema(&mut self, c: &Capas, lista: &str, i: usize) -> Option<Nodo> {
        c.formato.as_ref()?.nodo.buscar("fmtScheme")?.hijo(lista)?.hijos.get(i).cloned()
    }

    fn fondo(&mut self, parte: &Parte, c: &Capas) -> Option<Relleno> {
        let b = parte.nodo.ruta(&["cSld", "bg"])?;
        if let Some(pr) = b.hijo("bgPr") {
            return self.relleno(pr, c, &parte.rels, None);
        }
        let r = b.hijo("bgRef")?;
        let ph = c.tema.color_alfa(r, None).map(|x| x.0);
        let i = r.num::<usize>("idx").unwrap_or(0);
        let n = if i > 1000 { self.del_tema(c, "bgFillStyleLst", i - 1001) } else if i > 0 { self.del_tema(c, "fillStyleLst", i - 1) } else { None };
        let rels_tema = c.formato.as_ref().map(|f| f.rels.iter().map(|(k, v)| (k.clone(), Rel { tipo: v.tipo.clone(), destino: v.destino.clone(), externa: v.externa })).collect()).unwrap_or_default();
        match n {
            Some(n) => {
                let envuelto = envolver(n);
                self.relleno(&envuelto, c, &rels_tema, ph).or(ph.map(|c| Relleno::Solido(Color::de(c))))
            }
            None => ph.map(|c| Relleno::Solido(Color::de(c))),
        }
    }

    fn patron(&mut self, c: &Capas, n: usize) -> Patron {
        let nombre = c.diseno.as_ref().and_then(|d| d.nodo.hijo("cSld")?.atr("name")).filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| format!("Patrón {n}"));
        let mut pat = Patron { nombre: format!("{nombre} {n}"), ..Default::default() };
        let capas: Vec<Rc<Parte>> = [c.diseno.clone(), c.patron.clone()].into_iter().flatten().collect();
        pat.fondo = capas.iter().find_map(|p| p.nodo.ruta(&["cSld", "bg"]).map(|_| p.clone())).and_then(|p| self.fondo(&p, c));
        let ve = |n: &Nodo| !matches!(n.atr("showMasterSp"), Some("0" | "false"));
        let con_patron = c.diseno.as_ref().is_none_or(|d| ve(&d.nodo));
        // Loose shapes of the master and the layout, and the placeholders with their positions.
        let mut formas = vec![];
        for (capa, va) in [(c.patron.clone(), con_patron), (c.diseno.clone(), true)] {
            let Some(capa) = capa.filter(|_| va) else { continue };
            if let Some(a) = capa.nodo.ruta(&["cSld", "spTree"]) {
                let solo = Capas { lamina: None, diseno: if Rc::ptr_eq(&capa, c.diseno.as_ref().unwrap_or(&capa)) && c.diseno.is_some() { c.diseno.clone() } else { None }, patron: c.patron.clone(), tema: c.tema.clone(), formato: c.formato.clone() };
                self.arbol(a, &capa, &solo, &mut formas, Paso::default(), 0, true);
            }
        }
        // One placeholder per type: the layout's wins over the master's.
        let mut vistos: Vec<Clase> = vec![];
        for f in formas.into_iter().rev() {
            match f.marcador {
                Some(m) => {
                    let k = if m.clase == Clase::TituloCentrado { Clase::Titulo } else if m.clase == Clase::Objeto { Clase::Cuerpo } else { m.clase };
                    if vistos.contains(&k) {
                        continue;
                    }
                    vistos.push(k);
                    let mut f = f;
                    f.marcador = Some(Marcador { clase: k, idx: None });
                    f.vacio = !matches!(k, Clase::Fecha | Clase::Pie | Clase::Numero);
                    if f.vacio {
                        f.texto = f.texto.map(|t| Cuerpo { parrafos: vec![], ..t });
                    }
                    pat.formas.insert(0, f);
                }
                None => pat.formas.insert(0, f),
            }
        }
        // Text styles: the master's ones, with what its placeholders and the layout's change.
        let estilos = c.patron.as_ref().and_then(|p| p.nodo.hijo("txStyles")).cloned();
        let lst = |p: Option<&Rc<Parte>>, tipo: &str| -> Option<Nodo> {
            let a = p?.nodo.ruta(&["cSld", "spTree"])?;
            let s = a.hijos.iter().find(|s| marcador_de(s).is_some_and(|m| m.2 == tipo || (tipo == "body" && m.2 == "obj" && m.1 == Some(1))))?;
            s.ruta(&["txBody", "lstStyle"]).cloned()
        };
        let niveles = |estilo: Option<&Nodo>, extra: &[Option<Nodo>], i: usize, c: &Capas, yo: &mut Self| -> Nivel {
            let k = format!("lvl{}pPr", i + 1);
            let mut n = Nivel::default();
            // Most specific first: layout, master placeholder and master styles.
            for x in extra.iter().rev().flatten().chain(estilo) {
                if let Some(p) = x.hijo(&k) {
                    let q = yo.ppr(p, c);
                    let l = yo.letra(p.hijo("defRPr"), c, None);
                    n.sobre(&q);
                    n.fin.sobre(&l);
                }
            }
            n
        };
        let titulo_t = if c.diseno.as_ref().is_some_and(|d| d.nodo.atr("type") == Some("title")) { "ctrTitle" } else { "title" };
        let ts = estilos.as_ref().and_then(|e| e.hijo("titleStyle"));
        let bs = estilos.as_ref().and_then(|e| e.hijo("bodyStyle"));
        let os = estilos.as_ref().and_then(|e| e.hijo("otherStyle"));
        let ext_t = [lst(c.patron.as_ref(), "title"), lst(c.diseno.as_ref(), titulo_t)];
        pat.titulo = niveles(ts, &ext_t, 0, c, self);
        let ext_b = [lst(c.patron.as_ref(), "body"), lst(c.diseno.as_ref(), "body")];
        pat.cuerpo = (0..9).map(|i| niveles(bs, &ext_b, i, c, self)).collect();
        let ext_s = [lst(c.patron.as_ref(), "body"), lst(c.diseno.as_ref(), "subTitle")];
        pat.subtitulo = niveles(bs, &ext_s, 0, c, self);
        let def = self.defecto.clone();
        pat.otro = niveles(def.as_ref(), &[os.cloned()], 0, c, self);
        pat
    }

    fn lamina(&mut self, c: &Capas, patron: usize) -> Lamina {
        let Some(s) = c.lamina.clone() else { return Lamina::default() };
        let mut l = Lamina { patron, con_patron: !matches!(s.nodo.atr("showMasterSp"), Some("0" | "false")), oculta: matches!(s.nodo.atr("show"), Some("0" | "false")), ..Default::default() };
        l.nombre = s.nodo.hijo("cSld").and_then(|c| c.atr("name")).filter(|n| !n.is_empty()).map(String::from);
        if s.nodo.ruta(&["cSld", "bg"]).is_some() {
            l.fondo = self.fondo(&s, c);
        }
        if let Some(a) = s.nodo.ruta(&["cSld", "spTree"]) {
            self.arbol(a, &s, c, &mut l.formas, Paso::default(), 0, false);
        }
        let pat = self.p.patrones.get(patron).cloned().unwrap_or_default();
        for f in &mut l.formas {
            super::modelo::reducir(f, &pat);
        }
        if let Some(t) = s.nodo.hijo("transition").or_else(|| s.nodo.hijo("AlternateContent").and_then(|a| a.hijo("Fallback").or(a.hijo("Choice"))).and_then(|f| f.hijo("transition"))) {
            l.transicion = transicion(t);
        }
        if s.nodo.buscar("timing").is_some_and(|t| t.buscar("anim").is_some() || t.buscar("animEffect").is_some() || t.buscar("set").is_some()) {
            self.p.avisos.insert("las animaciones de los objetos no se conservan".into());
        }
        if let Some(n) = self.de_tipo(&s, "notesSlide") {
            let cn = Capas { lamina: None, diseno: None, patron: None, tema: c.tema.clone(), formato: c.formato.clone() };
            if let Some(a) = n.nodo.ruta(&["cSld", "spTree"]) {
                for sp in a.todos("sp").filter(|sp| marcador_de(sp).is_some_and(|m| m.2 == "body")) {
                    if let Some(tx) = sp.hijo("txBody") {
                        let b = self.cuerpo(tx, &cn, None, false, None, &[]);
                        l.notas.extend(b.parrafos);
                    }
                }
            }
        }
        l
    }

    #[allow(clippy::too_many_arguments)]
    fn arbol(&mut self, a: &Nodo, parte: &Parte, c: &Capas, o: &mut Vec<Forma>, paso: Paso, prof: usize, de_patron: bool) {
        if prof > 30 {
            return;
        }
        for s in &a.hijos {
            if self.formas > 200_000 {
                self.p.avisos.insert("hay demasiadas formas".into());
                return;
            }
            self.formas += 1;
            match &*s.nombre {
                "sp" | "cxnSp" | "pic" => {
                    if let Some(f) = self.forma(s, parte, c, paso, de_patron) {
                        o.push(f);
                    }
                }
                "graphicFrame" => {
                    if let Some(f) = self.marco(s, parte, c, paso) {
                        o.push(f);
                    }
                }
                "grpSp" => {
                    let Some(x) = s.ruta(&["grpSpPr", "xfrm"]) else { continue };
                    let n = |k: &str, h: &str| num::<f64>(x.hijo(k), h).unwrap_or(0.);
                    let (ox, oy, ew, eh) = (n("off", "x"), n("off", "y"), n("ext", "cx"), n("ext", "cy"));
                    let (cx, cy, cw, ch) = (n("chOff", "x"), n("chOff", "y"), n("chExt", "cx"), n("chExt", "cy"));
                    let (sx, sy) = (if cw > 0. { ew / cw } else { 1. }, if ch > 0. { eh / ch } else { 1. });
                    if num::<i64>(Some(x), "rot").is_some_and(|r| r != 0) {
                        self.p.avisos.insert("los grupos girados salen sin girar".into());
                    }
                    let interior = Paso { sx: sx * paso.sx, sy: sy * paso.sy, dx: paso.dx + paso.sx * (ox - cx * sx), dy: paso.dy + paso.sy * (oy - cy * sy) };
                    let mut hijos = vec![];
                    self.arbol(s, parte, c, &mut hijos, interior, prof + 1, de_patron);
                    if hijos.is_empty() {
                        continue;
                    }
                    let mut f = Forma::nueva(Tipo::Grupo(vec![]));
                    f.nombre = s.ruta(&["nvGrpSpPr", "cNvPr"]).and_then(|n| n.atr("name")).unwrap_or("").into();
                    f.id = s.ruta(&["nvGrpSpPr", "cNvPr"]).and_then(|n| n.num::<u32>("id"));
                    f.caja = super::leer_odp::caja_de(&hijos);
                    f.tipo = Tipo::Grupo(hijos);
                    o.push(f);
                }
                "AlternateContent" => {
                    if let Some(x) = s.hijo("Fallback").or(s.hijo("Choice")) {
                        self.arbol(x, parte, c, o, paso, prof + 1, de_patron);
                    }
                }
                "contentPart" => {
                    self.p.avisos.insert("la tinta dibujada a mano no se convierte".into());
                }
                _ => {}
            }
        }
    }

    fn forma(&mut self, s: &Nodo, parte: &Parte, c: &Capas, paso: Paso, _de_patron: bool) -> Option<Forma> {
        let mut f = Forma::nueva(Tipo::Geom { prst: "rect".into(), aj: vec![] });
        let nv = s.hijos.iter().find(|h| h.nombre.starts_with("nv"))?;
        let cnv = nv.hijo("cNvPr");
        if cnv.is_some_and(|c| matches!(c.atr("hidden"), Some("1" | "true"))) {
            return None;
        }
        f.nombre = cnv.and_then(|c| c.atr("name")).unwrap_or("").into();
        f.descripcion = cnv.and_then(|c| c.atr("descr")).filter(|d| !d.is_empty()).map(String::from);
        f.id = cnv.and_then(|c| c.num::<u32>("id"));
        f.extras = super::extras::read_shape(nv);
        self.hatch_actual = super::extras::get(&f.extras, "hatch").map(String::from);
        if s.es("cxnSp") {
            // Ends glued to other shapes: `a:stCxn` and `a:endCxn` (shape id and point).
            let c = nv.hijo("cNvCxnSpPr");
            let lado = |k: &str| c.and_then(|c| c.hijo(k)).and_then(|e| Some((e.num::<u32>("id")?, e.num::<u32>("idx").unwrap_or(0))));
            let e = Enlace { ini: lado("stCxn"), fin: lado("endCxn") };
            if e.ini.is_some() || e.fin.is_some() {
                f.enlace = Some(e);
            }
        }
        let ph = marcador_de(s);
        // What is inherited: layout and master placeholder, with the relationships of each.
        let mut capas: Vec<(Nodo, Option<Rc<Parte>>)> = vec![(s.clone(), None)];
        if let Some((clase, idx, tipo)) = ph {
            f.marcador = Some(Marcador { clase, idx });
            if let Some(d) = &c.diseno {
                if let Some(h) = heredado(&d.nodo, clase, idx, tipo, false).filter(|h| !std::ptr::eq(*h, s)) {
                    capas.push((h.clone(), Some(d.clone())));
                }
            }
            if let Some(m) = &c.patron {
                if let Some(h) = heredado(&m.nodo, clase, idx, tipo, true).filter(|h| !std::ptr::eq(*h, s)) {
                    capas.push((h.clone(), Some(m.clone())));
                }
            }
        }
        let sppr: Vec<(&Nodo, &HashMap<String, Rel>)> = capas.iter().filter_map(|(x, p)| Some((x.hijo("spPr")?, p.as_ref().map_or(&parte.rels, |p| &p.rels)))).collect();
        let x = sppr.iter().find_map(|p| p.0.hijo("xfrm"))?;
        f.caja = paso.lleva(caja(x));
        let estilo = |k: &str| s.ruta(&["style", k]);
        match &*s.nombre {
            "pic" => {
                let bf = s.hijo("blipFill")?;
                let Some(m) = bf.hijo("blip").and_then(|b| b.rel("embed")).and_then(|i| self.medio(&parte.rels, i)) else {
                    self.p.avisos.insert("alguna imagen enlazada o dañada no se convierte".into());
                    return None;
                };
                let r = bf.hijo("srcRect");
                let v = |k: &str| num::<f64>(r, k).unwrap_or(0.) / 100_000.;
                f.tipo = Tipo::Imagen { medio: m, recorte: [v("l"), v("t"), v("r"), v("b")] };
                if nv.hijo("nvPr").is_some_and(|n| n.hijo("videoFile").is_some() || n.hijo("audioFile").is_some() || n.buscar("media").is_some()) {
                    self.p.avisos.insert("los vídeos y sonidos se quedan en su imagen fija".into());
                }
                if f.marcador.is_some_and(|m| m.clase == Clase::Imagen) {
                    f.marcador = None;
                }
            }
            _ => {
                let geo = sppr.iter().find_map(|p| p.0.hijos.iter().find(|h| matches!(&*h.nombre, "prstGeom" | "custGeom")));
                f.tipo = match geo {
                    Some(g) if g.es("custGeom") => Tipo::Caminos(caminos(g)),
                    Some(g) => {
                        let prst = g.atr("prst").unwrap_or("rect").to_string();
                        let aj = g.hijo("avLst").into_iter().flat_map(|l| l.todos("gd")).filter_map(|d| Some((d.atr("name")?.to_string(), d.atr("fmla")?.strip_prefix("val ")?.trim().parse::<i64>().ok()?))).collect();
                        if s.es("cxnSp") || matches!(prst.as_str(), "line" | "straightConnector1" | "bentConnector2" | "bentConnector3" | "bentConnector4" | "bentConnector5" | "curvedConnector2" | "curvedConnector3" | "curvedConnector4" | "curvedConnector5") {
                            Tipo::Conector(prst)
                        } else {
                            Tipo::Geom { prst, aj }
                        }
                    }
                    None => Tipo::Geom { prst: "rect".into(), aj: vec![] },
                };
            }
        }
        // Fill: its own, the inherited one or the one from the shape style.
        let blip = if s.es("pic") { None } else { s.hijo("blipFill").map(|b| envolver(b.clone())) };
        f.relleno = match blip {
            Some(b) => self.relleno(&b, c, &parte.rels, None),
            None => {
                let mut r = None;
                for (p, rels) in &sppr {
                    if let Some(x) = self.relleno(p, c, rels, None) {
                        r = Some(x);
                        break;
                    }
                }
                r
            }
        };
        if f.relleno.is_none() && !s.es("pic") {
            if let Some(r) = estilo("fillRef") {
                let ph = c.tema.color_alfa(r, None).map(|x| x.0);
                let i = r.num::<usize>("idx").unwrap_or(0);
                f.relleno = if i == 0 { Some(Relleno::Nada) } else { self.del_tema(c, "fillStyleLst", i - 1).and_then(|n| self.relleno(&envolver(n), c, &HashMap::new(), ph)) };
            }
        }
        let lns: Vec<&Nodo> = sppr.iter().filter_map(|p| p.0.hijo("ln")).collect();
        f.linea = lns.iter().find_map(|l| self.linea(l, c, None));
        if let Some(r) = estilo("lnRef") {
            let ph = c.tema.color_alfa(r, None).map(|x| x.0);
            let i = r.num::<usize>("idx").unwrap_or(0);
            let del_estilo = if i == 0 { None } else { self.del_tema(c, "lnStyleLst", i - 1).and_then(|n| self.linea(&n, c, ph)) };
            match (&mut f.linea, del_estilo) {
                (None, d) => f.linea = d,
                // An `a:ln` without a colour takes the style's.
                (Some(l), Some(d)) if lns.iter().all(|x| x.hijo("solidFill").is_none() && x.hijo("noFill").is_none()) => {
                    l.color = d.color;
                    if lns.iter().all(|x| x.atr("w").is_none()) {
                        l.ancho = d.ancho;
                    }
                }
                _ => {}
            }
        }
        if f.linea.is_none() && f.marcador.is_none() {
            f.linea = Some(Linea { color: None, ancho: 0, guion: Guion::Solido, ini: None, fin: None });
        }
        if f.relleno.is_none() && f.marcador.is_none() && !s.es("pic") {
            f.relleno = Some(Relleno::Nada);
        }
        // Text.
        let fuente_estilo = estilo("fontRef").and_then(|r| color(&c.tema, r, None));
        if let Some(tx) = s.hijo("txBody") {
            let lsts: Vec<Nodo> = capas.iter().skip(1).filter_map(|x| x.0.ruta(&["txBody", "lstStyle"]).cloned()).collect();
            let bodys: Vec<Nodo> = capas.iter().skip(1).filter_map(|x| x.0.ruta(&["txBody", "bodyPr"]).cloned()).collect();
            let mut cu = self.cuerpo(tx, c, fuente_estilo, f.marcador.is_none(), f.marcador.map(|m| m.clase), &lsts);
            for b in &bodys {
                cuerpo_props(b, &mut cu, true);
            }
            if f.marcador.is_some() && cu.parrafos.iter().all(|p| p.texto().is_empty()) {
                f.vacio = true;
            }
            if f.marcador.is_none() && cu.parrafos.iter().all(|p| p.tramos.is_empty()) {
                cu.parrafos.clear();
            }
            if !cu.parrafos.is_empty() || f.marcador.is_some() {
                f.texto = Some(cu);
            }
        } else if f.marcador.is_some() {
            f.vacio = true;
        }
        Some(f)
    }

    fn marco(&mut self, s: &Nodo, parte: &Parte, c: &Capas, paso: Paso) -> Option<Forma> {
        let x = s.hijo("xfrm")?;
        let mut f = Forma::nueva(Tipo::Grupo(vec![]));
        f.caja = paso.lleva(caja(x));
        f.nombre = s.ruta(&["nvGraphicFramePr", "cNvPr"]).and_then(|n| n.atr("name")).unwrap_or("").into();
        let d = s.ruta(&["graphic", "graphicData"])?;
        if let Some(t) = d.hijo("tbl") {
            f.tipo = Tipo::Tabla(self.tabla(t, c, &parte.rels));
            return Some(f);
        }
        // Embedded objects with their preview image.
        if let Some(p) = d.buscar("pic") {
            let mut g = self.forma(p, parte, c, Paso::default(), false)?;
            g.caja = f.caja;
            self.p.avisos.insert("los objetos incrustados se convierten en imágenes".into());
            return Some(g);
        }
        if d.hijo("chart").is_some() {
            self.p.avisos.insert("los gráficos no se convierten".into());
        } else if d.hijo("relIds").is_some() {
            self.p.avisos.insert("los diagramas SmartArt no se convierten".into());
        } else {
            self.p.avisos.insert("algún objeto incrustado no se convierte".into());
        }
        None
    }

    fn tabla(&mut self, t: &Nodo, c: &Capas, rels: &HashMap<String, Rel>) -> Tabla {
        let cols = t.hijo("tblGrid").into_iter().flat_map(|g| g.todos("gridCol")).take(200).map(|g| g.num::<i64>("w").unwrap_or(914_400).max(1)).collect();
        let mut tb = Tabla { cols, ..Default::default() };
        let pr = t.hijo("tblPr");
        tb.primera_fila = pr.is_some_and(|p| matches!(p.atr("firstRow"), Some("1" | "true")));
        tb.bandas = pr.is_some_and(|p| matches!(p.atr("bandRow"), Some("1" | "true")));
        if pr.and_then(|p| p.hijo("tableStyleId")).is_some() {
            self.p.avisos.insert("los estilos de tabla se aproximan".into());
        }
        for r in t.todos("tr").take(1000) {
            let mut celdas = vec![];
            for tc in r.todos("tc").take(200) {
                let mut ce = Celda { cols: tc.num("gridSpan").unwrap_or(1u32).clamp(1, 200), filas: tc.num("rowSpan").unwrap_or(1u32).clamp(1, 1000), ..Default::default() };
                ce.tapada = matches!(tc.atr("hMerge"), Some("1" | "true")) || matches!(tc.atr("vMerge"), Some("1" | "true"));
                if let Some(tx) = tc.hijo("txBody") {
                    ce.cuerpo = self.cuerpo(tx, c, None, true, None, &[]);
                }
                if let Some(p) = tc.hijo("tcPr") {
                    ce.relleno = self.relleno(p, c, rels, None);
                    let m = |k: &str, d: i64| p.num::<i64>(k).unwrap_or(d);
                    ce.cuerpo.margenes = Some([m("marL", 91_440), m("marT", 45_720), m("marR", 91_440), m("marB", 45_720)]);
                    ce.cuerpo.anclaje = p.atr("anchor").map(anclaje);
                    for (i, k) in ["lnL", "lnR", "lnT", "lnB"].iter().enumerate() {
                        ce.bordes[i] = p.hijo(k).and_then(|l| self.linea(l, c, None));
                    }
                }
                celdas.push(ce);
            }
            tb.filas.push((r.num::<i64>("h").unwrap_or(370_840).max(1), celdas));
        }
        tb
    }

    /// `lstStyle`s inherited from the placeholders; `suelta`: shape without a placeholder (inherits `otherStyle`).
    fn cuerpo(&mut self, tx: &Nodo, c: &Capas, color_forma: Option<Color>, suelta: bool, clase: Option<Clase>, heredados: &[Nodo]) -> Cuerpo {
        let mut cu = Cuerpo::default();
        if let Some(b) = tx.hijo("bodyPr") {
            cuerpo_props(b, &mut cu, false);
        }
        let _ = clase;
        let mut listas: Vec<Nodo> = tx.hijo("lstStyle").cloned().into_iter().collect();
        listas.extend(heredados.iter().cloned());
        let mut generales: Vec<Nodo> = vec![];
        if suelta {
            generales.extend(c.patron.as_ref().and_then(|p| p.nodo.ruta(&["txStyles", "otherStyle"])).cloned());
            generales.extend(self.defecto.clone());
        }
        for p in tx.todos("p").take(10_000) {
            let ppr = p.hijo("pPr");
            let nivel = num::<u8>(ppr, "lvl").unwrap_or(0).min(8);
            let k = format!("lvl{}pPr", nivel + 1);
            let mut par = ppr.map(|x| self.ppr(x, c)).unwrap_or_default();
            par.nivel = nivel;
            let mut base = Letra::default();
            for (i, l) in listas.iter().chain(generales.iter()).enumerate() {
                // The colour of the shape style comes before the master's.
                if i == listas.len() && base.color.is_none() {
                    base.color = color_forma;
                }
                if let Some(x) = l.hijo(&k) {
                    let q = self.ppr(x, c);
                    par.sobre(&q);
                    base.sobre(&self.letra(x.hijo("defRPr"), c, None));
                }
            }
            if base.color.is_none() {
                base.color = color_forma;
            }
            par.fin = self.letra(p.hijo("endParaRPr"), c, None);
            par.fin.sobre(&base);
            for r in &p.hijos {
                match &*r.nombre {
                    "r" => {
                        let mut l = self.letra(r.hijo("rPr"), c, r.hijo("rPr").and_then(|x| x.hijo("hlinkClick")).and_then(|h| h.rel("id")).and_then(|i| self.enlace(c, i)));
                        l.sobre(&base);
                        let t = r.hijo("t").map(|t| t.texto.clone()).unwrap_or_default();
                        if let Some(Tramo::Texto(s, l0)) = par.tramos.last_mut() {
                            if *l0 == l {
                                s.push_str(&t);
                                continue;
                            }
                        }
                        par.tramos.push(Tramo::Texto(t, l));
                    }
                    "br" => {
                        let mut l = self.letra(r.hijo("rPr"), c, None);
                        l.sobre(&base);
                        par.tramos.push(Tramo::Salto(l));
                    }
                    "fld" => {
                        let mut l = self.letra(r.hijo("rPr"), c, None);
                        l.sobre(&base);
                        let t = r.hijo("t").map(|t| t.texto.clone()).unwrap_or_default();
                        let campo = match r.atr("type") {
                            Some("slidenum") => Some(Campo::Numero),
                            Some(x) if x.starts_with("datetime") => Some(if matches!(x, "datetime10" | "datetime11" | "datetime12" | "datetime13") { Campo::Hora } else { Campo::Fecha }),
                            _ => None,
                        };
                        par.tramos.push(match campo {
                            Some(k) => Tramo::Campo(k, t, l),
                            None => Tramo::Texto(t, l),
                        });
                    }
                    _ => {}
                }
            }
            cu.parrafos.push(par);
        }
        cu
    }

    fn enlace(&self, c: &Capas, id: &str) -> Option<String> {
        let r = c.lamina.as_ref()?.rels.get(id)?;
        (r.externa && ooxml::enlace_seguro(&r.destino)).then(|| r.destino.clone())
    }

    fn ppr(&self, p: &Nodo, c: &Capas) -> Parrafo {
        let esp = |k: &str| -> Option<Espacio> {
            let e = p.hijo(k)?;
            if let Some(v) = e.hijo("spcPct").and_then(|x| x.num::<f32>("val")) {
                return Some(Espacio::Pct(v / 100_000.));
            }
            e.hijo("spcPts").and_then(|x| x.num::<f32>("val")).map(|v| Espacio::Pt(v / 100.))
        };
        let mut v = None;
        if p.hijo("buNone").is_some() {
            v = Some(Vineta::Nada);
        } else if let Some(b) = p.hijo("buChar") {
            v = Some(Vineta::Car {
                c: b.atr("char").unwrap_or("•").chars().next().map(String::from).unwrap_or_default(),
                fuente: p.hijo("buFont").and_then(|f| f.atr("typeface")).map(|f| self.fuente(f, c)),
                color: p.hijo("buClr").and_then(|x| color(&c.tema, x, None)),
                tam: p.hijo("buSzPct").and_then(|x| x.num::<f32>("val")).map(|v| v / 100_000.),
            });
        } else if let Some(b) = p.hijo("buAutoNum") {
            v = Some(Vineta::Num { tipo: b.atr("type").unwrap_or("arabicPeriod").into(), inicio: b.num("startAt").unwrap_or(1) });
        } else if p.hijo("buBlip").is_some() {
            v = Some(Vineta::Car { c: "•".into(), fuente: None, color: None, tam: None });
        }
        Parrafo {
            alin: p.atr("algn").map(|a| match a {
                "ctr" => Alin::Centro,
                "r" => Alin::Der,
                "just" | "dist" | "justLow" | "thaiDist" => Alin::Just,
                _ => Alin::Izq,
            }),
            vineta: v,
            marg_izq: p.num("marL"),
            sangria: p.num("indent"),
            interlineado: esp("lnSpc"),
            antes: esp("spcBef"),
            despues: esp("spcAft"),
            ..Default::default()
        }
    }

    fn fuente(&self, f: &str, c: &Capas) -> String {
        match f {
            x if x.starts_with("+mj") => c.tema.mayor.clone(),
            x if x.starts_with("+mn") => c.tema.menor.clone(),
            x => x.into(),
        }
    }

    fn letra(&self, r: Option<&Nodo>, c: &Capas, enlace: Option<String>) -> Letra {
        let Some(r) = r else { return Letra { enlace, ..Default::default() } };
        let si = |k: &str| r.atr(k).map(|v| matches!(v, "1" | "true"));
        Letra {
            fuente: r.hijo("latin").and_then(|l| l.atr("typeface")).filter(|f| !f.is_empty()).map(|f| self.fuente(f, c)),
            tam: r.num::<f32>("sz").map(|s| s / 100.).filter(|s| *s > 0.),
            negrita: si("b"),
            cursiva: si("i"),
            subrayado: r.atr("u").map(|u| u != "none"),
            tachado: r.atr("strike").map(|u| u != "noStrike"),
            color: r.hijo("solidFill").and_then(|f| color(&c.tema, f, None)),
            base: r.num::<i32>("baseline").map(|b| b / 1000),
            enlace,
        }
    }
}

fn anclaje(a: &str) -> Anclaje {
    match a {
        "ctr" => Anclaje::Medio,
        "b" => Anclaje::Abajo,
        _ => Anclaje::Arriba,
    }
}

/// What `bodyPr` says; `heredado` only fills in what is missing.
fn cuerpo_props(b: &Nodo, cu: &mut Cuerpo, heredado: bool) {
    let m = |k: &str| b.num::<i64>(k);
    let ins = [m("lIns"), m("tIns"), m("rIns"), m("bIns")];
    if ins.iter().any(|x| x.is_some()) && (!heredado || cu.margenes.is_none()) {
        let d = cu.margenes.unwrap_or([91_440, 45_720, 91_440, 45_720]);
        cu.margenes = Some([ins[0].unwrap_or(d[0]), ins[1].unwrap_or(d[1]), ins[2].unwrap_or(d[2]), ins[3].unwrap_or(d[3])]);
    }
    if cu.anclaje.is_none() || !heredado {
        if let Some(a) = b.atr("anchor") {
            cu.anclaje = Some(anclaje(a));
        }
    }
    if cu.envolver.is_none() || !heredado {
        if let Some(w) = b.atr("wrap") {
            cu.envolver = Some(w != "none");
        }
    }
    if !heredado && matches!(b.atr("vert"), Some("vert" | "eaVert" | "vert270" | "wordArtVert")) {
        cu.vertical = true;
    }
    if cu.ajuste.is_none() || !heredado {
        if let Some(n) = b.hijo("normAutofit") {
            cu.ajuste = Some(Ajuste::Encoger(n.num::<f32>("fontScale").map_or(1., |v| (v / 100_000.).clamp(0.01, 1.))));
        } else if b.hijo("spAutoFit").is_some() {
            cu.ajuste = Some(Ajuste::Forma);
        } else if b.hijo("noAutofit").is_some() {
            cu.ajuste = Some(Ajuste::Nada);
        }
    }
}

fn caja(x: &Nodo) -> Caja {
    let n = |k: &str, h: &str| num::<i64>(x.hijo(k), h).unwrap_or(0).clamp(-100_000_000_000, 100_000_000_000);
    Caja {
        x: n("off", "x"),
        y: n("off", "y"),
        w: n("ext", "cx").max(0),
        h: n("ext", "cy").max(0),
        rot: x.num::<f64>("rot").filter(|r| r.is_finite()).map_or(0., |r| ((r / 60_000.) % 360. + 360.) % 360.),
        fh: matches!(x.atr("flipH"), Some("1" | "true")),
        fv: matches!(x.atr("flipV"), Some("1" | "true")),
    }
}

/// Mapping from the coordinates inside a group to those of the slide.
#[derive(Clone, Copy)]
struct Paso {
    sx: f64,
    sy: f64,
    dx: f64,
    dy: f64,
}
impl Default for Paso {
    fn default() -> Self {
        Paso { sx: 1., sy: 1., dx: 0., dy: 0. }
    }
}
impl Paso {
    fn lleva(&self, c: Caja) -> Caja {
        Caja { x: (c.x as f64 * self.sx + self.dx).round() as i64, y: (c.y as f64 * self.sy + self.dy).round() as i64, w: (c.w as f64 * self.sx).round() as i64, h: (c.h as f64 * self.sy).round() as i64, ..c }
    }
}

/// `custGeom` paths (guides with formulas are taken as zero).
fn caminos(g: &Nodo) -> Vec<Camino> {
    let mut v = vec![];
    for p in g.hijo("pathLst").into_iter().flat_map(|l| l.todos("path")).take(100) {
        let w = p.num::<f64>("w").unwrap_or(0.);
        let h = p.num::<f64>("h").unwrap_or(0.);
        let mut cmds = vec![];
        let pt = |n: &Nodo| (n.num::<f64>("x").unwrap_or(0.), n.num::<f64>("y").unwrap_or(0.));
        let mut pos = (0., 0.);
        for c in p.hijos.iter().take(60_000) {
            let pts: Vec<(f64, f64)> = c.todos("pt").map(pt).collect();
            match (&*c.nombre, &pts[..]) {
                ("moveTo", [a, ..]) => {
                    cmds.push(Cmd::M(a.0, a.1));
                    pos = *a;
                }
                ("lnTo", [a, ..]) => {
                    cmds.push(Cmd::L(a.0, a.1));
                    pos = *a;
                }
                ("cubicBezTo", [a, b, d, ..]) => {
                    cmds.push(Cmd::C([a.0, a.1, b.0, b.1, d.0, d.1]));
                    pos = *d;
                }
                ("quadBezTo", [a, b, ..]) => {
                    cmds.push(Cmd::Q([a.0, a.1, b.0, b.1]));
                    pos = *b;
                }
                ("arcTo", _) => {
                    let n = |k: &str| c.num::<f64>(k).unwrap_or(0.);
                    let (rx, ry, a0, b) = (n("wR"), n("hR"), (n("stAng") / 60_000.).to_radians(), (n("swAng") / 60_000.).to_radians());
                    let (cx, cy) = (pos.0 - rx * a0.cos(), pos.1 - ry * a0.sin());
                    super::geometria::arco(cx, cy, rx, ry, a0, b, &mut cmds);
                    pos = (cx + rx * (a0 + b).cos(), cy + ry * (a0 + b).sin());
                }
                ("close", _) => cmds.push(Cmd::Z),
                _ => {}
            }
        }
        // Without its own size, the path is in the shape's EMU: the size is taken from its points.
        let (w, h) = if w > 0. && h > 0. {
            (w, h)
        } else {
            let mut m = (1f64, 1f64);
            for c in &cmds {
                if let Cmd::M(x, y) | Cmd::L(x, y) = c {
                    m = (m.0.max(*x), m.1.max(*y));
                }
            }
            m
        };
        v.push(Camino { w, h, cmds, relleno: p.atr("fill") != Some("none"), linea: !matches!(p.atr("stroke"), Some("0" | "false")) });
    }
    v
}

fn transicion(t: &Nodo) -> Option<Transicion> {
    let dur_ms = t.num::<u32>("dur").or_else(|| match t.atr("spd") {
        Some("slow") => Some(1000),
        Some("fast") => Some(500),
        Some(_) => Some(750),
        None => None,
    });
    let auto_ms = t.num::<u32>("advTm");
    let e = t.hijos.iter().find(|h| !matches!(&*h.nombre, "sndAc" | "extLst"));
    let (nombre, atrs) = match e {
        Some(e) => {
            // A `p14:` transition with no equivalent becomes a fade.
            let conocido = ["fade", "push", "wipe", "cover", "pull", "split", "dissolve", "blinds", "checker", "circle", "diamond", "plus", "wedge", "wheel", "randomBar", "random", "zoom", "strips", "cut", "newsflash", "comb"].contains(&&*e.nombre);
            if conocido {
                let atrs = ["dir", "orient", "thruBlk", "spokes"].iter().filter_map(|k| Some((k.to_string(), e.atr(k)?.to_string()))).collect();
                (e.nombre.to_string(), atrs)
            } else {
                ("fade".to_string(), vec![])
            }
        }
        None => (String::new(), vec![]),
    };
    if nombre.is_empty() && auto_ms.is_none() {
        return None;
    }
    Some(Transicion { nombre, atrs, dur_ms, auto_ms })
}

/// Node that contains another one, to read a loose fill as if it were `spPr`.
fn envolver(n: Nodo) -> Nodo {
    let mut e = Nodo::default();
    e.hijos.push(n);
    e
}
