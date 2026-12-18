//! ODP (and OTP) to the model.
use super::dom::{self, El, Nodo};
use super::geometria::{self, Calculo};
use super::modelo::*;
use super::{transicion_de_smil, Zip};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
enum Ambito {
    Contenido,
    Estilos,
}

struct Odp<'a, 'b> {
    auto_c: HashMap<(&'a str, &'a str), &'a El>,
    auto_e: HashMap<(&'a str, &'a str), &'a El>,
    comunes: HashMap<(&'a str, &'a str), &'a El>,
    defecto: HashMap<&'a str, &'a El>,
    listas: HashMap<(u8, &'a str), &'a El>,
    /// `draw:gradient`, `draw:fill-image`, `draw:marker`, `draw:stroke-dash` by name.
    objetos: HashMap<(&'a str, &'a str), &'a El>,
    fuentes: HashMap<&'a str, String>,
    pies: HashMap<&'a str, String>,
    zip: RefCell<&'a mut Zip<'b>>,
    /// ODF `draw:id` or `xml:id` to a number, so connectors can name their shapes.
    ids: RefCell<HashMap<String, u32>>,
}

/// What the text inherits from its shape.
#[derive(Clone)]
struct Base<'a> {
    cadena: Vec<&'a El>,
    lista: Option<&'a El>,
    ambito: Ambito,
    /// Text of a body placeholder: outside a list it has no bullet.
    cuerpo: bool,
}

pub fn leer(z: &mut Zip) -> Result<Pres, String> {
    let contenido = dom::leer(&z.leer("content.xml").ok_or("falta content.xml")?)?;
    let estilos = z.leer("styles.xml").and_then(|b| dom::leer(&b).ok()).unwrap_or_default();
    let meta = z.leer("meta.xml").and_then(|b| dom::leer(&b).ok());
    leer_arboles(&contenido, &estilos, meta.as_ref(), z)
}

/// The same, from the trees already read. In a flat ODF they are all the same one (`office:document`).
pub fn leer_arboles(contenido: &El, estilos: &El, meta: Option<&El>, z: &mut Zip) -> Result<Pres, String> {
    let mut o = Odp { auto_c: HashMap::new(), auto_e: HashMap::new(), comunes: HashMap::new(), defecto: HashMap::new(), listas: HashMap::new(), objetos: HashMap::new(), fuentes: HashMap::new(), pies: HashMap::new(), zip: RefCell::new(z), ids: RefCell::new(HashMap::new()) };
    for (raiz, amb) in [(estilos, 1u8), (contenido, 0u8)] {
        for f in raiz.todos("office:font-face-decls").flat_map(|d| d.todos("style:font-face")) {
            if let (Some(n), Some(fam)) = (f.atr("style:name"), f.atr("svg:font-family")) {
                o.fuentes.insert(n, sin_comillas(fam));
            }
        }
        for (sec, mapa) in [("office:automatic-styles", amb), ("office:styles", 2)] {
            for e in raiz.todos(sec).flat_map(|s| s.elems()) {
                let nombre = e.atr("style:name").or(e.atr("draw:name"));
                match (e.n.as_str(), nombre) {
                    ("style:style", Some(n)) => {
                        let k = (e.atr("style:family").unwrap_or(""), n);
                        match mapa {
                            0 => o.auto_c.insert(k, e),
                            1 => o.auto_e.insert(k, e),
                            _ => o.comunes.insert(k, e),
                        };
                    }
                    ("style:default-style", _) => {
                        o.defecto.insert(e.atr("style:family").unwrap_or(""), e);
                    }
                    ("text:list-style", Some(n)) => {
                        o.listas.insert((mapa, n), e);
                    }
                    (k @ ("draw:gradient" | "draw:fill-image" | "draw:marker" | "draw:stroke-dash" | "draw:hatch" | "draw:opacity"), Some(n)) => {
                        o.objetos.insert((k, n), e);
                    }
                    _ => {}
                }
            }
        }
    }
    // A drawing (ODG) is the same without placeholders, notes or transitions.
    let pres_el = contenido.ruta(&["office:body", "office:presentation"]).or_else(|| contenido.ruta(&["office:body", "office:drawing"])).ok_or("no es una presentación ni un dibujo")?;
    for d in pres_el.todos("presentation:footer-decl") {
        if let Some(n) = d.atr("presentation:name") {
            o.pies.insert(n, d.texto());
        }
    }
    // Fixed dates; the current date is the master's field.
    let mut fechas: HashMap<&str, String> = HashMap::new();
    for d in pres_el.todos("presentation:date-time-decl").filter(|d| d.atr("presentation:source") != Some("current-date")) {
        if let Some(n) = d.atr("presentation:name") {
            fechas.insert(n, d.texto());
        }
    }
    let mut p = Pres { layers: super::extras::read_layer_set(estilos), ..Default::default() };
    if let Some(m) = meta.and_then(|m| m.hijo("office:meta")) {
        p.titulo = m.hijo("dc:title").map(|t| t.texto()).filter(|t| !t.is_empty());
        p.autor = m.hijo("dc:creator").or(m.hijo("meta:initial-creator")).map(|t| t.texto()).filter(|t| !t.is_empty());
    }
    // Masters.
    let paginas_maestras: Vec<&El> = estilos.ruta(&["office:master-styles"]).into_iter().flat_map(|m| m.todos("style:master-page")).collect();
    let mut tamanos = vec![];
    for m in &paginas_maestras {
        let mut t = (0, 0);
        if let Some(pl) = m.atr("style:page-layout-name").and_then(|n| estilos.ruta(&["office:automatic-styles"])?.todos("style:page-layout").find(|l| l.atr("style:name") == Some(n))) {
            let pp = pl.hijo("style:page-layout-properties");
            t = (pp.and_then(|x| medida(x.atr("fo:page-width")?)).unwrap_or(0), pp.and_then(|x| medida(x.atr("fo:page-height")?)).unwrap_or(0));
        }
        tamanos.push(t);
        if p.ancho == 0 {
            (p.ancho, p.alto) = t;
        }
        let pat = o.patron(m, &mut p);
        p.patrones.push(pat);
    }
    if p.patrones.is_empty() {
        let pat = o.patron(&El::nuevo("style:master-page"), &mut p);
        p.patrones.push(Patron { nombre: "Predeterminado".into(), ..pat });
    }
    if p.ancho <= 0 || p.alto <= 0 {
        (p.ancho, p.alto) = (10_080_000, 5_670_000);
    }
    let (ancho0, alto0) = (p.ancho, p.alto);
    (p.ancho, p.alto) = (p.ancho.clamp(914_400, 51_206_400), p.alto.clamp(914_400, 51_206_400));
    if (ancho0, alto0) != (p.ancho, p.alto) {
        p.avisos.insert("el tamaño de la página no cabe en el motor y se ha ajustado".into());
    }
    let nombres_pat: Vec<&str> = paginas_maestras.iter().map(|m| m.atr("style:name").unwrap_or("")).collect();
    for (i, pg) in pres_el.todos("draw:page").enumerate() {
        if i >= 5000 {
            p.avisos.insert("solo se convierten las primeras 5000 diapositivas".into());
            break;
        }
        let patron = pg.atr("draw:master-page-name").and_then(|n| nombres_pat.iter().position(|x| *x == n)).unwrap_or(0);
        if tamanos.get(patron).is_some_and(|t| *t != (0, 0) && *t != (ancho0, alto0)) {
            p.avisos.insert("las páginas con otro tamaño usan el de la primera".into());
        }
        let mut l = Lamina { patron, nombre: pg.atr("draw:name").filter(|n| !es_nombre_auto(n)).map(String::from), con_patron: true, ..Default::default() };
        if let Some(e) = pg.atr("draw:style-name").and_then(|n| o.auto_c.get(&("drawing-page", n))) {
            let dp = e.hijo("style:drawing-page-properties");
            let a = |k: &str| dp.and_then(|d| d.atr(k));
            l.oculta = matches!(a("presentation:visibility"), Some("hidden"));
            l.con_patron = !matches!(a("presentation:background-objects-visible"), Some("false"));
            if a("presentation:background-visible") != Some("false") {
                l.fondo = o.relleno(&[e], "style:drawing-page-properties", &mut p).filter(|f| *f != Relleno::Nada);
            }
            l.transicion = transicion_de_smil(a("smil:type"), a("smil:subtype"), a("smil:direction"), a("smil:fadeColor"));
            if let Some(t) = &mut l.transicion {
                t.dur_ms = match a("presentation:transition-speed") {
                    Some("slow") => Some(1000),
                    Some("fast") => Some(500),
                    Some(_) => Some(750),
                    None => None,
                };
            }
            if a("presentation:transition-type") == Some("automatic") {
                let auto = a("presentation:duration").and_then(duracion_ms).unwrap_or(0);
                l.transicion.get_or_insert_with(|| Transicion { nombre: String::new(), atrs: vec![], dur_ms: None, auto_ms: None }).auto_ms = Some(auto);
            }
            // Footer, date and number that the master shows on this slide.
            let pat = p.patrones.get(patron).cloned().unwrap_or_default();
            for (k, clase) in [("presentation:display-footer", Clase::Pie), ("presentation:display-page-number", Clase::Numero), ("presentation:display-date-time", Clase::Fecha)] {
                if a(k) != Some("true") {
                    continue;
                }
                if let Some(mut f) = pat.formas.iter().find(|f| f.marcador.is_some_and(|m| m.clase == clase)).cloned() {
                    if clase == Clase::Pie {
                        let t = pg.atr("presentation:use-footer-name").and_then(|n| o.pies.get(n)).cloned().unwrap_or_default();
                        if t.is_empty() {
                            continue;
                        }
                        f.texto = Some(Cuerpo { parrafos: vec![Parrafo { tramos: vec![Tramo::Texto(t, Letra::default())], ..Default::default() }], ..Default::default() });
                    }
                    if clase == Clase::Fecha {
                        let letra = f.texto.as_ref().and_then(|c| c.parrafos.first()).map(|p| p.fin.clone()).unwrap_or_default();
                        let campo = f.texto.as_ref().is_some_and(|c| c.parrafos.iter().flat_map(|p| &p.tramos).any(|t| matches!(t, Tramo::Campo(..))));
                        // A fixed date, or else the current one (also when the master's frame is empty).
                        let tramo = match pg.atr("presentation:use-date-time-name").and_then(|n| fechas.get(n)) {
                            Some(t) => Some(Tramo::Texto(t.clone(), letra)),
                            None => (!campo).then(|| Tramo::Campo(Campo::Fecha, String::new(), letra)),
                        };
                        if let Some(t) = tramo {
                            f.texto = Some(Cuerpo { parrafos: vec![Parrafo { tramos: vec![t], ..Default::default() }], ..Default::default() });
                        }
                    }
                    f.vacio = false;
                    l.formas.push(f);
                }
            }
        }
        // The transition can also come in the page's animation.
        if let Some(f) = pg.todos("anim:par").flat_map(|a| a.elems()).find_map(|a| a.buscar("anim:transitionFilter")) {
            let t = transicion_de_smil(f.atr("smil:type"), f.atr("smil:subtype"), f.atr("smil:direction"), f.atr("smil:fadeColor"));
            if let Some(mut t) = t {
                t.dur_ms = f.atr("smil:dur").and_then(duracion_ms).or(l.transicion.as_ref().and_then(|x| x.dur_ms));
                t.auto_ms = l.transicion.as_ref().and_then(|x| x.auto_ms);
                l.transicion = Some(t);
            }
        }
        if pg.todos("anim:par").any(|a| a.buscar("anim:animate").is_some() || a.buscar("anim:set").is_some() || a.buscar("anim:transitionFilter").is_some_and(|_| a.elems().count() > 1)) {
            p.avisos.insert("las animaciones de los objetos no se conservan".into());
        }
        let pat = p.patrones.get(patron).cloned().unwrap_or_default();
        let mut formas = vec![];
        o.formas(pg, Ambito::Contenido, &mut p, &mut formas, 0);
        resolver_enlaces(&mut formas);
        for f in &mut formas {
            super::modelo::reducir(f, &pat);
        }
        l.formas.splice(0..0, formas);
        if let Some(n) = pg.hijo("presentation:notes") {
            for fr in n.todos("draw:frame").filter(|f| f.atr("presentation:class") == Some("notes")) {
                if let Some(tb) = fr.hijo("draw:text-box") {
                    let b = Base { cadena: vec![], lista: None, ambito: Ambito::Contenido, cuerpo: false };
                    l.notas.extend(o.parrafos(tb, &b));
                }
            }
        }
        p.laminas.push(l);
    }
    if p.laminas.is_empty() {
        p.laminas.push(Lamina { con_patron: true, ..Default::default() });
    }
    Ok(p)
}

/// End of a connector glued to a shape without saying at which point.
const SIN_PUNTO: u32 = u32::MAX;

/// Gives a connection point to the ends that lack one (the nearest side of the shape) and removes
/// those that point to a shape that is not on the page.
fn resolver_enlaces(formas: &mut [Forma]) {
    fn cajas(v: &[Forma], m: &mut HashMap<u32, Caja>) {
        for f in v {
            if let Some(i) = f.id {
                m.insert(i, f.caja);
            }
            if let Tipo::Grupo(h) = &f.tipo {
                cajas(h, m);
            }
        }
    }
    fn sigue(v: &mut [Forma], m: &HashMap<u32, Caja>) {
        for f in v {
            if let Tipo::Grupo(h) = &mut f.tipo {
                sigue(h, m);
            }
            let Some(en) = f.enlace else { continue };
            let (a, b) = f.caja.extremos();
            let arreglar = |l: Option<(u32, u32)>, p: (f64, f64)| -> Option<(u32, u32)> {
                let (id, idx) = l?;
                let c = m.get(&id)?;
                if idx != SIN_PUNTO {
                    return Some((id, idx));
                }
                let d = |k: u32| c.conexion(k).map_or(f64::MAX, |q| (q.0 - p.0).powi(2) + (q.1 - p.1).powi(2));
                Some((id, (0..4).min_by(|x, y| d(*x).total_cmp(&d(*y))).unwrap_or(0)))
            };
            let nuevo = Enlace { ini: arreglar(en.ini, a), fin: arreglar(en.fin, b) };
            f.enlace = (nuevo.ini.is_some() || nuevo.fin.is_some()).then_some(nuevo);
            super::connectors::orient(f);
        }
    }
    if !formas.iter().any(|f| f.enlace.is_some() || matches!(f.tipo, Tipo::Grupo(_))) {
        return;
    }
    let mut m = HashMap::new();
    cajas(formas, &mut m);
    sigue(formas, &m);
}

/// LibreOffice calls unnamed slides `pageN`.
fn es_nombre_auto(n: &str) -> bool {
    n.strip_prefix("page").is_some_and(|r| r.parse::<u32>().is_ok())
}

pub fn sin_comillas(s: &str) -> String {
    s.split(',').next().unwrap_or("").trim().trim_matches(|c| c == '\'' || c == '"').to_string()
}

/// ODF length (`2.5cm`, `10mm`, `12pt`, `1in`) in EMU.
pub fn medida(s: &str) -> Option<Emu> {
    let s = s.trim();
    let i = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let v: f64 = s[..i].trim().parse().ok().filter(|v: &f64| v.is_finite())?;
    let f = match &s[i..] {
        "cm" => CM,
        "mm" => CM / 10.,
        "in" | "inch" => 914_400.,
        "pt" => PT,
        "pc" => PT * 12.,
        "px" => 9525.,
        "" => CM / 100.,
        _ => return None,
    };
    Some((v * f).clamp(-1e12, 1e12) as Emu)
}

fn pct(s: &str) -> Option<f32> {
    s.trim().strip_suffix('%')?.trim().parse::<f32>().ok().filter(|v| v.is_finite())
}

pub fn color(s: &str) -> Option<u32> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    u32::from_str_radix(h, 16).ok()
}

/// `PT3S`, `PT0.5S`, `1s`, `0.75s`, `PT1M2S`.
pub fn duracion_ms(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Some(r) = s.strip_prefix("PT").or(s.strip_prefix("P0DT")) {
        let mut ms = 0f64;
        let mut n = String::new();
        for c in r.chars() {
            match c {
                'H' => ms += n.parse::<f64>().ok()? * 3_600_000.,
                'M' => ms += n.parse::<f64>().ok()? * 60_000.,
                'S' => ms += n.parse::<f64>().ok()? * 1000.,
                _ => {
                    n.push(c);
                    continue;
                }
            }
            n.clear();
        }
        return Some(ms.clamp(0., 3.6e6) as u32);
    }
    let (v, f) = if let Some(v) = s.strip_suffix("ms") { (v, 1.) } else if let Some(v) = s.strip_suffix('s') { (v, 1000.) } else { (s, 1000.) };
    v.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v * f).clamp(0., 3.6e6) as u32)
}

/// ODF angle in degrees (without a unit, tenths of a degree as LibreOffice used to write).
fn grados(s: &str) -> f64 {
    let s = s.trim();
    let v = |x: &str| x.trim().parse::<f64>().unwrap_or(0.);
    if let Some(x) = s.strip_suffix("deg") {
        v(x)
    } else if let Some(x) = s.strip_suffix("grad") {
        v(x) * 0.9
    } else if let Some(x) = s.strip_suffix("rad") {
        v(x).to_degrees()
    } else {
        v(s) / 10.
    }
}

/// First value of a property attribute along the style chain.
fn prop<'x>(c: &[&'x El], tipo: &str, k: &str) -> Option<&'x str> {
    c.iter().find_map(|e| {
        e.hijo(tipo).and_then(|p| p.atr(k)).or_else(|| if tipo == "style:graphic-properties" { e.hijo("loext:graphic-properties").and_then(|p| p.atr(k)) } else { None })
    })
}

/// `draw:id` or `xml:id` of a shape.
fn id_odf(e: &El) -> Option<&str> {
    e.atr("draw:id").or(e.atr("xml:id")).filter(|i| !i.is_empty())
}

impl<'a, 'b> Odp<'a, 'b> {
    /// Number of an ODF id (the same for whoever defines it and whoever names it).
    fn id(&self, s: &str) -> u32 {
        let mut m = self.ids.borrow_mut();
        let n = m.len() as u32 + 1;
        *m.entry(s.to_string()).or_insert(n)
    }
    fn estilo(&self, fam: &str, n: &str, amb: Ambito) -> Option<&'a El> {
        let auto = if amb == Ambito::Contenido { &self.auto_c } else { &self.auto_e };
        auto.get(&(fam, n)).or_else(|| self.comunes.get(&(fam, n))).copied()
    }
    /// The style, its parents and the family's default. `todo` false: only the style itself.
    fn cadena(&self, fam: &str, n: Option<&str>, amb: Ambito, todo: bool) -> Vec<&'a El> {
        let mut v = vec![];
        let mut e = n.and_then(|n| self.estilo(fam, n, amb));
        while let Some(x) = e {
            v.push(x);
            if !todo || v.len() > 20 {
                break;
            }
            e = x.atr("style:parent-style-name").and_then(|p| self.comunes.get(&(fam, p)).copied());
        }
        if todo {
            if let Some(d) = self.defecto.get(fam) {
                v.push(d);
            }
        }
        v
    }
    fn lista(&self, n: &str, amb: Ambito) -> Option<&'a El> {
        let a = if amb == Ambito::Contenido { 0 } else { 1 };
        self.listas.get(&(a, n)).or_else(|| self.listas.get(&(2, n))).copied()
    }

    fn relleno(&self, c: &[&El], tipo: &str, p: &mut Pres) -> Option<Relleno> {
        let alfa = prop(c, tipo, "draw:opacity").and_then(pct).map_or(1., |v| (v / 100.).clamp(0., 1.));
        Some(match prop(c, tipo, "draw:fill")? {
            "none" => Relleno::Nada,
            "solid" => Relleno::Solido(Color { rgb: prop(c, tipo, "draw:fill-color").and_then(color).unwrap_or(0x729FCF), alfa }),
            "gradient" => {
                let Some(g) = prop(c, tipo, "draw:fill-gradient-name").and_then(|n| self.objetos.get(&("draw:gradient", n))) else {
                    return Some(Relleno::Solido(Color { rgb: prop(c, tipo, "draw:fill-color").and_then(color).unwrap_or(0x729FCF), alfa }));
                };
                Relleno::Degradado(degradado(g, alfa))
            }
            "bitmap" => {
                let img = prop(c, tipo, "draw:fill-image-name").and_then(|n| self.objetos.get(&("draw:fill-image", n))).and_then(|i| i.atr("xlink:href"));
                match img.and_then(|h| interna(h, &self.zip.borrow().nombres)) {
                    Some(h) => Relleno::Imagen { medio: p.medio(&h), mosaico: !matches!(prop(c, tipo, "style:repeat"), Some("stretch" | "no-repeat")) },
                    None => Relleno::Nada,
                }
            }
            "hatch" => {
                let fondo = (prop(c, tipo, "draw:fill-hatch-solid") == Some("true")).then(|| Color { rgb: prop(c, tipo, "draw:fill-color").and_then(color).unwrap_or(0x729FCF), alfa });
                match prop(c, tipo, "draw:fill-hatch-name").and_then(|n| self.objetos.get(&("draw:hatch", n))) {
                    Some(h) => Relleno::Trama(super::hatch::from_odf(h, fondo)),
                    None => Relleno::Solido(Color { rgb: 0x808080, alfa }),
                }
            }
            _ => return None,
        })
    }

    fn linea(&self, c: &[&El]) -> Option<Linea> {
        let t = "style:graphic-properties";
        let trazo = prop(c, t, "draw:stroke")?;
        if trazo == "none" {
            return Some(Linea { color: None, ancho: 0, guion: Guion::Solido, ini: None, fin: None });
        }
        let alfa = prop(c, t, "svg:stroke-opacity").and_then(|v| pct(v).map(|p| p / 100.).or_else(|| v.parse().ok())).unwrap_or(1f32).clamp(0., 1.);
        let col = Color { rgb: prop(c, t, "svg:stroke-color").and_then(color).unwrap_or(0x3465A4), alfa };
        let ancho = prop(c, t, "svg:stroke-width").and_then(medida).filter(|w| *w > 0).unwrap_or(9525).min(20 * 12_700 * 100);
        let guion = if trazo == "dash" {
            match prop(c, t, "draw:stroke-dash").and_then(|n| self.objetos.get(&("draw:stroke-dash", n))) {
                Some(d) => {
                    let n1 = d.atr("draw:dots1").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                    let n2 = d.atr("draw:dots2").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                    let largo = |k: &str| d.atr(k).map(|v| pct(v).map(|p| p as f64 / 100. * ancho as f64).or(medida(v).map(|m| m as f64)).unwrap_or(0.)).unwrap_or(0.);
                    let (l1, l2) = (largo("draw:dots1-length"), largo("draw:dots2-length"));
                    if n1 > 0 && n2 > 0 && (l1 - l2).abs() > ancho as f64 * 0.5 {
                        Guion::RayaPunto
                    } else if l1.max(l2) <= ancho as f64 * 1.5 {
                        Guion::Punto
                    } else if l1.max(l2) > ancho as f64 * 6. {
                        Guion::RayaLarga
                    } else {
                        Guion::Raya
                    }
                }
                None => Guion::Raya,
            }
        } else {
            Guion::Solido
        };
        let punta = |k: &str| prop(c, t, k).filter(|n| !n.is_empty()).map(|n| self.punta(n));
        Some(Linea { color: Some(col), ancho, guion, ini: punta("draw:marker-start"), fin: punta("draw:marker-end") })
    }

    fn punta(&self, n: &str) -> Punta {
        let d = self.objetos.get(&("draw:marker", n)).and_then(|m| m.atr("draw:display-name")).unwrap_or(n).to_ascii_lowercase();
        if d.contains("circle") || d.contains("oval") {
            Punta::Ovalo
        } else if d.contains("square") || d.contains("diamond") {
            Punta::Rombo
        } else if d.contains("line") || d.contains("open") {
            Punta::Flecha
        } else if d.contains("concave") || d.contains("stealth") {
            Punta::Sigilo
        } else {
            Punta::Triangulo
        }
    }

    fn patron(&self, m: &El, p: &mut Pres) -> Patron {
        let nombre = m.atr("style:name").unwrap_or("Predeterminado");
        let visible = m.atr("style:display-name").map(String::from).unwrap_or_else(|| decodificar(nombre));
        let mut pat = Patron { nombre: visible, ..Default::default() };
        if let Some(e) = m.atr("draw:style-name").and_then(|n| self.estilo("drawing-page", n, Ambito::Estilos)) {
            pat.fondo = self.relleno(&[e], "style:drawing-page-properties", p);
        }
        // Old-style background, in the "-background" presentation style.
        if pat.fondo.is_none() {
            let c = self.cadena("presentation", Some(&format!("{nombre}-background")), Ambito::Estilos, true);
            pat.fondo = self.relleno(&c, "style:graphic-properties", p);
        }
        let nivel = |sufijo: &str| -> Nivel {
            let c = self.cadena("presentation", Some(&format!("{nombre}-{sufijo}")), Ambito::Estilos, true);
            let mut n = parrafo_props(&c);
            n.fin = self.letra(&c);
            n
        };
        pat.titulo = nivel("title");
        pat.subtitulo = nivel("subtitle");
        let lista = self.cadena("presentation", Some(&format!("{nombre}-outline1")), Ambito::Estilos, true).iter().find_map(|e| e.hijo("style:graphic-properties")?.hijo("text:list-style"));
        pat.cuerpo = (1..=9)
            .map(|i| {
                let mut n = nivel(&format!("outline{i}"));
                if let Some(l) = lista {
                    let (v, marg, sang) = vineta(l, i - 1, self);
                    n.vineta = v.or(Some(Vineta::Nada));
                    n.marg_izq = marg.or(n.marg_izq);
                    n.sangria = sang.or(n.sangria);
                }
                n
            })
            .collect();
        let c = self.cadena("graphic", Some("standard"), Ambito::Estilos, true);
        pat.otro = parrafo_props(&c);
        pat.otro.fin = self.letra(&c);
        self.formas(m, Ambito::Estilos, p, &mut pat.formas, 0);
        pat
    }

    fn letra(&self, c: &[&El]) -> Letra {
        let t = "style:text-properties";
        let a = |k: &str| prop(c, t, k);
        let fuente = a("fo:font-family").map(sin_comillas).or_else(|| a("style:font-name").map(|n| self.fuentes.get(n).cloned().unwrap_or_else(|| n.to_string()))).filter(|f| !f.is_empty());
        let alfa = a("loext:opacity").and_then(pct).map_or(1., |v| (v / 100.).clamp(0., 1.));
        let col = match (a("style:use-window-font-color"), a("fo:color").and_then(color)) {
            (Some("true"), _) => None,
            (_, c) => c.map(|rgb| Color { rgb, alfa: if alfa == 0. { 1. } else { alfa } }),
        };
        Letra {
            fuente,
            tam: a("fo:font-size").and_then(|s| s.trim().strip_suffix("pt")?.trim().parse::<f32>().ok()).filter(|v| *v > 0. && *v < 4000.),
            negrita: a("fo:font-weight").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600)),
            cursiva: a("fo:font-style").map(|s| s != "normal"),
            subrayado: a("style:text-underline-style").map(|s| s != "none"),
            tachado: a("style:text-line-through-style").map(|s| s != "none"),
            color: col,
            base: a("style:text-position").map(|s| {
                let p = s.split_whitespace().next().unwrap_or("0");
                match p {
                    "super" => 33,
                    "sub" => -33,
                    x => pct(x).unwrap_or(0.) as i32,
                }
            }),
            enlace: None,
        }
    }

    fn formas(&self, cont: &El, amb: Ambito, p: &mut Pres, o: &mut Vec<Forma>, prof: usize) {
        if prof > 30 {
            return;
        }
        for e in cont.elems() {
            if o.len() > 20_000 {
                p.avisos.insert("hay demasiadas formas en una diapositiva".into());
                return;
            }
            match e.n.as_str() {
                "draw:g" => {
                    let mut hijos = vec![];
                    self.formas(e, amb, p, &mut hijos, prof + 1);
                    if hijos.is_empty() {
                        continue;
                    }
                    let mut f = Forma::nueva(Tipo::Grupo(vec![]));
                    f.nombre = e.atr("draw:name").unwrap_or("").into();
                    f.id = id_odf(e).map(|i| self.id(i));
                    f.caja = caja_de(&hijos);
                    f.tipo = Tipo::Grupo(hijos);
                    o.push(f);
                }
                "draw:a" => self.formas(e, amb, p, o, prof + 1),
                "dr3d:scene" => {
                    p.avisos.insert("los objetos 3D no se convierten".into());
                }
                "draw:control" => {
                    p.avisos.insert("los controles no se convierten".into());
                }
                n if n.starts_with("draw:") && !matches!(n, "draw:page-thumbnail" | "draw:layer-set") => {
                    if let Some(f) = self.forma(e, amb, p) {
                        o.push(f);
                    }
                }
                _ => {}
            }
        }
    }

    fn forma(&self, e: &El, amb: Ambito, p: &mut Pres) -> Option<Forma> {
        let clase = e.atr("presentation:class").and_then(clase_de);
        // In the master's notes and in handouts they are not needed.
        if matches!(clase, Some(Clase::MiniDiapo)) {
            return None;
        }
        let marcador = clase.map(|c| Marcador { clase: c, idx: None });
        let (fam, est) = match e.atr("presentation:style-name") {
            Some(s) if clase.is_some() => ("presentation", Some(s)),
            Some(s) if e.atr("draw:style-name").is_none() => ("presentation", Some(s)),
            _ => ("graphic", e.atr("draw:style-name")),
        };
        let cadena = self.cadena(fam, est, amb, true);
        // Slide placeholders inherit from the master: only their automatic style counts.
        let auto = if amb == Ambito::Contenido { &self.auto_c } else { &self.auto_e };
        let propia: Vec<&El> = if marcador.is_some() && amb == Ambito::Contenido { est.and_then(|n| auto.get(&(fam, n)).copied()).into_iter().collect() } else { cadena.clone() };
        let mut f = Forma::nueva(Tipo::Geom { prst: "rect".into(), aj: vec![] });
        f.nombre = e.atr("draw:name").unwrap_or("").into();
        if let Some(l) = e.atr("draw:layer").filter(|l| amb == Ambito::Contenido && !l.is_empty() && *l != "layout") {
            f.extras.push(("layer".into(), l.chars().take(200).collect()));
        }
        f.id = id_odf(e).map(|i| self.id(i));
        f.marcador = marcador;
        f.descripcion = e.hijo("svg:desc").or(e.hijo("svg:title")).map(|d| d.texto()).filter(|d| !d.is_empty());
        f.relleno = self.relleno(&propia, "style:graphic-properties", p);
        if let Some(Relleno::Trama(h)) = &f.relleno {
            f.extras.push(("hatch".into(), super::hatch::spec(h)));
        }
        f.linea = self.linea(&propia);
        f.caja = caja_odf(e);
        let lista_forma = e
            .atr("draw:style-name")
            .and_then(|n| self.estilo("graphic", n, amb))
            .and_then(|s| s.atr("style:list-style-name"))
            .and_then(|n| self.lista(n, amb))
            .or_else(|| cadena.iter().find_map(|x| x.hijo("style:graphic-properties")?.hijo("text:list-style")));
        let base = Base { cadena: if marcador.is_some() { propia.clone() } else { cadena.clone() }, lista: lista_forma, ambito: amb, cuerpo: matches!(clase, Some(Clase::Cuerpo | Clase::Objeto)) };
        let con_texto = |f: &mut Forma, cont: &El| {
            let pars = self.parrafos(cont, &base);
            let mut cu = cuerpo_props(&propia);
            cu.parrafos = pars;
            f.texto = Some(cu);
        };
        match e.n.as_str() {
            "draw:frame" => {
                if let Some(tb) = e.hijo("draw:text-box") {
                    con_texto(&mut f, tb);
                    f.vacio = e.atr("presentation:placeholder") == Some("true") && f.texto.as_ref().is_none_or(|t| t.parrafos.iter().all(|p| p.texto().is_empty()));
                    if marcador.is_none() && f.relleno.is_none() {
                        f.relleno = Some(Relleno::Nada);
                    }
                } else if let Some(t) = e.hijo("table:table") {
                    f.tipo = Tipo::Tabla(self.tabla(t, amb, p));
                } else if let Some(img) = imagen_de(e) {
                    let Some(h) = img.atr("xlink:href").and_then(|h| interna(h, &self.zip.borrow().nombres)) else {
                        p.avisos.insert("las imágenes enlazadas fuera del archivo no se convierten".into());
                        return None;
                    };
                    if e.hijo("draw:object").is_some() || e.hijo("draw:object-ole").is_some() {
                        p.avisos.insert("los gráficos y objetos incrustados se convierten en imágenes".into());
                    }
                    let m = p.medio(&h);
                    let recorte = prop(&cadena, "style:graphic-properties", "fo:clip").and_then(|c| self.recorte(c, &h)).unwrap_or([0.; 4]);
                    f.tipo = Tipo::Imagen { medio: m, recorte };
                    if marcador.is_none() {
                        f.relleno = f.relleno.filter(|r| *r != Relleno::Nada);
                        f.linea = f.linea.filter(|l| l.color.is_some());
                    }
                } else if e.hijo("draw:object").is_some() || e.hijo("draw:object-ole").is_some() || e.hijo("draw:plugin").is_some() {
                    p.avisos.insert("los gráficos, objetos y vídeos sin imagen de muestra no se convierten".into());
                    return None;
                } else if marcador.is_some() {
                    f.vacio = true;
                } else {
                    return None;
                }
            }
            "draw:custom-shape" => {
                con_texto(&mut f, e);
                let g = e.hijo("draw:enhanced-geometry");
                f.tipo = g.map(|g| self.geometria(g, &f.caja, p)).unwrap_or(Tipo::Geom { prst: "rect".into(), aj: vec![] });
                if let Some(g) = g {
                    f.caja.fh ^= g.atr("draw:mirror-horizontal") == Some("true");
                    f.caja.fv ^= g.atr("draw:mirror-vertical") == Some("true");
                }
            }
            "draw:rect" | "draw:caption" => {
                con_texto(&mut f, e);
                if let Some(r) = e.atr("draw:corner-radius").and_then(medida).filter(|r| *r > 0) {
                    let ss = f.caja.w.min(f.caja.h).max(1);
                    f.tipo = Tipo::Geom { prst: "roundRect".into(), aj: vec![("adj".into(), (r * 100_000 / ss).clamp(0, 50_000))] };
                }
            }
            "draw:ellipse" | "draw:circle" => {
                con_texto(&mut f, e);
                let kind = e.atr("draw:kind").unwrap_or("full");
                let (a0, a1) = (e.atr("draw:start-angle").map(grados).unwrap_or(0.), e.atr("draw:end-angle").map(grados).unwrap_or(360.));
                let ooxml = |g: f64| (((360. - g) % 360. + 360.) % 360. * 60_000.) as i64;
                f.tipo = match kind {
                    "section" => Tipo::Geom { prst: "pie".into(), aj: vec![("adj1".into(), ooxml(a1)), ("adj2".into(), ooxml(a0))] },
                    "cut" => Tipo::Geom { prst: "chord".into(), aj: vec![("adj1".into(), ooxml(a1)), ("adj2".into(), ooxml(a0))] },
                    "arc" => Tipo::Geom { prst: "arc".into(), aj: vec![("adj1".into(), ooxml(a1)), ("adj2".into(), ooxml(a0))] },
                    _ => Tipo::Geom { prst: "ellipse".into(), aj: vec![] },
                };
            }
            "draw:line" | "draw:connector" | "draw:measure" => {
                if e.es("draw:measure") {
                    // Its text is the measured length, drawn by the slide engine.
                    f.extras.push(("measure".into(), "1".into()));
                } else {
                    con_texto(&mut f, e);
                }
                let v = |k: &str| e.atr(k).and_then(medida).unwrap_or(0);
                let (x1, y1, x2, y2) = (v("svg:x1"), v("svg:y1"), v("svg:x2"), v("svg:y2"));
                f.caja = Caja { x: x1.min(x2), y: y1.min(y2), w: (x2 - x1).abs(), h: (y2 - y1).abs(), rot: 0., fh: x2 < x1, fv: y2 < y1 };
                let prst = match (e.n.as_str(), e.atr("draw:type")) {
                    ("draw:line", _) => "line",
                    (_, Some("line")) => "straightConnector1",
                    (_, Some("curve")) => "curvedConnector3",
                    _ => "bentConnector3",
                };
                f.tipo = Tipo::Conector(prst.into());
                f.relleno = None;
                if e.es("draw:connector") {
                    // ODF connection point (0 top, 1 right, 2 bottom, 3 left) to the OOXML one
                    // (0 top, 1 left, 2 bottom, 3 right). Without a point of its own, the nearest
                    // side is chosen later (`SIN_PUNTO`).
                    let lado = |forma: &str, punto: &str| {
                        let id = self.id(e.atr(forma)?);
                        let idx = match e.atr(punto).and_then(|v| v.trim().parse::<u32>().ok()) {
                            Some(k @ 0..=3) => [0, 3, 2, 1][k as usize],
                            _ => SIN_PUNTO,
                        };
                        Some((id, idx))
                    };
                    let en = Enlace { ini: lado("draw:start-shape", "draw:start-glue-point"), fin: lado("draw:end-shape", "draw:end-glue-point") };
                    if en.ini.is_some() || en.fin.is_some() {
                        f.enlace = Some(en);
                    }
                }
            }
            "draw:polygon" | "draw:polyline" | "draw:path" => {
                con_texto(&mut f, e);
                let vb: Vec<f64> = e.atr("svg:viewBox").unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
                let [vx, vy, vw, vh] = vb[..] else { return None };
                let mut c = if e.es("draw:path") {
                    geometria::camino_svg(e.atr("svg:d").unwrap_or(""), vw, vh)
                } else {
                    let pts: Vec<(f64, f64)> = e.atr("draw:points").unwrap_or("").split_whitespace().filter_map(|p| {
                        let (x, y) = p.split_once(',')?;
                        Some((x.parse().ok()?, y.parse().ok()?))
                    }).take(50_000).collect();
                    let mut cmds: Vec<Cmd> = pts.iter().enumerate().map(|(i, &(x, y))| if i == 0 { Cmd::M(x, y) } else { Cmd::L(x, y) }).collect();
                    if e.es("draw:polygon") {
                        cmds.push(Cmd::Z);
                    }
                    Camino { w: vw, h: vh, cmds, relleno: true, linea: true }
                };
                if e.es("draw:polyline") {
                    c.relleno = false;
                }
                mover(&mut c, -vx, -vy);
                f.tipo = Tipo::Caminos(vec![c]);
            }
            "draw:regular-polygon" => {
                con_texto(&mut f, e);
                let n = e.atr("draw:corners").and_then(|v| v.parse::<usize>().ok()).unwrap_or(5).clamp(3, 100);
                let estrella = e.atr("draw:concave") == Some("true");
                let ratio = e.atr("draw:sharpness").and_then(pct).map_or(0.5, |v| 1. - v as f64 / 100.);
                let (w, h) = (f.caja.w as f64, f.caja.h as f64);
                let mut cmds = vec![];
                let k = if estrella { n * 2 } else { n };
                for i in 0..k {
                    let a = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::TAU / k as f64;
                    let r = if estrella && i % 2 == 1 { ratio } else { 1. };
                    let (x, y) = (w / 2. * (1. + r * a.cos()), h / 2. * (1. + r * a.sin()));
                    cmds.push(if i == 0 { Cmd::M(x, y) } else { Cmd::L(x, y) });
                }
                cmds.push(Cmd::Z);
                f.tipo = Tipo::Caminos(vec![Camino { w, h, cmds, relleno: true, linea: true }]);
            }
            _ => return None,
        }
        if let Some(t) = &mut f.texto {
            if t.parrafos.iter().all(|p| p.tramos.is_empty()) && marcador.is_none() {
                f.texto = None;
            } else if marcador.is_some() && t.parrafos.iter().all(|p| p.texto().is_empty()) && e.atr("presentation:placeholder") == Some("true") {
                f.vacio = true;
            }
        }
        Some(f)
    }

    /// `rect(top, right, bottom, left)` in fractions of the image's natural size.
    fn recorte(&self, c: &str, h: &str) -> Option<[f64; 4]> {
        let v: Vec<Emu> = c.trim().strip_prefix("rect(")?.strip_suffix(')')?.split([',', ' ']).filter(|x| !x.trim().is_empty()).filter_map(|x| if x.trim() == "auto" { Some(0) } else { medida(x) }).collect();
        let [t, r, b, l] = v[..] else { return None };
        if t == 0 && r == 0 && b == 0 && l == 0 {
            return None;
        }
        let (w, hh) = self.zip.borrow_mut().tamano_natural(h)?;
        let f = |x: Emu, d: Emu| (x as f64 / d as f64).clamp(-1., 1.);
        Some([f(l, w), f(t, hh), f(r, w), f(b, hh)])
    }

    fn geometria(&self, g: &El, caja: &Caja, p: &mut Pres) -> Tipo {
        let tipo = g.atr("draw:type").unwrap_or("non-primitive");
        let mods: Vec<f64> = g.atr("draw:modifiers").unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if let Some(prst) = tipo.strip_prefix("ooxml-").filter(|t| *t != "non-primitive") {
            let nombres = geometria::nombres_ajustes(prst, mods.len());
            return Tipo::Geom { prst: prst.into(), aj: nombres.into_iter().zip(mods.iter().map(|m| *m as i64)).collect() };
        }
        if let Some((_, prst)) = geometria::NATIVAS.iter().find(|n| n.0 == tipo) {
            return Tipo::Geom { prst: prst.to_string(), aj: vec![] };
        }
        if tipo == "round-rectangle" || tipo == "round-quadrat" {
            let m = mods.first().copied().unwrap_or(3600.);
            return Tipo::Geom { prst: "roundRect".into(), aj: vec![("adj".into(), (m / 21600. * 100_000.).clamp(0., 50_000.) as i64)] };
        }
        if (tipo == "isosceles-triangle" || tipo == "triangle") && mods.first().is_none_or(|m| (*m - 10800.).abs() < 1.) {
            return Tipo::Geom { prst: "triangle".into(), aj: vec![] };
        }
        let ruta = g.atr("drawooo:enhanced-path").or(g.atr("draw:enhanced-path")).unwrap_or("");
        if ruta.trim().is_empty() || ruta.trim() == "M" {
            if tipo != "non-primitive" && tipo != "ooxml-non-primitive" && !tipo.is_empty() {
                p.avisos.insert(format!("la forma «{tipo}» se ve como un rectángulo"));
            }
            return Tipo::Geom { prst: "rect".into(), aj: vec![] };
        }
        let vb: Vec<f64> = g.atr("svg:viewBox").unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
        // Without its own box, the path is in hundredths of a millimetre of the shape (or in `sub-view-size`).
        let logico = ((caja.w as f64 / 360.).max(1.), (caja.h as f64 / 360.).max(1.));
        let vista = match vb[..] {
            [x, y, w, h] if w > 0. && h > 0. => [x, y, w, h],
            _ => match g.atr("drawooo:sub-view-size").map(|s| s.split_whitespace().filter_map(|x| x.parse::<f64>().ok()).collect::<Vec<_>>()).as_deref() {
                Some([w, h, ..]) if *w > 0. && *h > 0. => [0., 0., *w, *h],
                _ => [0., 0., logico.0, logico.1],
            },
        };
        let ecs: HashMap<&str, &str> = g.todos("draw:equation").filter_map(|e| Some((e.atr("draw:name")?, e.atr("draw:formula")?))).take(2000).collect();
        let mut c = Calculo::nuevo(vista, logico, ecs, mods);
        let mut v = geometria::camino_odf(ruta, &mut c, vista[2], vista[3]);
        for x in &mut v {
            mover(x, -vista[0], -vista[1]);
        }
        if v.is_empty() {
            return Tipo::Geom { prst: "rect".into(), aj: vec![] };
        }
        Tipo::Caminos(v)
    }

    fn tabla(&self, t: &El, amb: Ambito, p: &mut Pres) -> Tabla {
        let mut tb = Tabla::default();
        let ancho = |e: &El| e.atr("table:style-name").and_then(|n| self.estilo("table-column", n, amb)).and_then(|s| s.hijo("style:table-column-properties")?.atr("style:column-width")).and_then(medida).unwrap_or(2 * CM as Emu);
        for c in t.todos("table:table-column").chain(t.todos("table:table-columns").flat_map(|x| x.todos("table:table-column"))) {
            let n = c.atr("table:number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 200);
            for _ in 0..n {
                tb.cols.push(ancho(c));
            }
        }
        tb.primera_fila = t.atr("table:use-first-row-styles") == Some("true");
        tb.bandas = t.atr("table:use-banding-rows-styles") == Some("true");
        let filas = t.todos("table:table-row").chain(t.todos("table:table-rows").flat_map(|x| x.todos("table:table-row"))).chain(t.todos("table:table-header-rows").flat_map(|x| x.todos("table:table-row")));
        for (i, r) in filas.enumerate() {
            if i >= 1000 {
                break;
            }
            let alto = r.atr("table:style-name").and_then(|n| self.estilo("table-row", n, amb)).and_then(|s| s.hijo("style:table-row-properties")?.atr("style:row-height").or(s.hijo("style:table-row-properties")?.atr("style:min-row-height"))).and_then(medida).unwrap_or(CM as Emu);
            let defecto = r.atr("table:default-cell-style-name");
            let mut celdas = vec![];
            for c in r.elems().filter(|c| c.es("table:table-cell") || c.es("table:covered-table-cell")).take(200) {
                let rep = c.atr("table:number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 200);
                let cad = self.cadena("table-cell", c.atr("table:style-name").or(defecto), amb, true);
                for _ in 0..rep {
                    let mut ce = Celda { cols: 1, filas: 1, ..Default::default() };
                    ce.tapada = c.es("table:covered-table-cell");
                    ce.cols = c.atr("table:number-columns-spanned").and_then(|v| v.parse().ok()).unwrap_or(1u32).clamp(1, 200);
                    ce.filas = c.atr("table:number-rows-spanned").and_then(|v| v.parse().ok()).unwrap_or(1u32).clamp(1, 1000);
                    ce.relleno = self.relleno(&cad, "style:graphic-properties", p);
                    let mut cu = cuerpo_props(&cad);
                    let base = Base { cadena: cad.clone(), lista: None, ambito: amb, cuerpo: false };
                    cu.parrafos = self.parrafos(c, &base);
                    ce.cuerpo = cu;
                    let borde = |k: &str| prop(&cad, "style:paragraph-properties", k).or(prop(&cad, "style:table-cell-properties", k)).and_then(borde_odf);
                    let todo = borde("fo:border");
                    ce.bordes = [borde("fo:border-left").or(todo.clone()), borde("fo:border-right").or(todo.clone()), borde("fo:border-top").or(todo.clone()), borde("fo:border-bottom").or(todo)];
                    celdas.push(ce);
                }
            }
            tb.filas.push((alto, celdas));
        }
        let n = tb.filas.iter().map(|f| f.1.len()).max().unwrap_or(0);
        while tb.cols.len() < n {
            tb.cols.push(2 * CM as Emu);
        }
        tb
    }

    fn parrafos(&self, cont: &El, b: &Base<'a>) -> Vec<Parrafo> {
        let mut v = vec![];
        self.bloque(cont, b, 0, None, &mut v);
        v
    }

    fn bloque(&self, cont: &El, b: &Base<'a>, nivel: u8, lista: Option<&'a El>, o: &mut Vec<Parrafo>) {
        for e in cont.elems() {
            if o.len() > 10_000 {
                return;
            }
            match e.n.as_str() {
                "text:p" | "text:h" => o.push(self.parrafo(e, b, 0, None, b.cuerpo)),
                "text:list" => {
                    let l = e.atr("text:style-name").and_then(|n| self.lista(n, b.ambito)).or(lista).or(b.lista);
                    self.items(e, b, nivel, l, o);
                }
                _ => {}
            }
        }
    }

    fn items(&self, lst: &El, b: &Base<'a>, nivel: u8, l: Option<&'a El>, o: &mut Vec<Parrafo>) {
        if nivel > 9 {
            return;
        }
        for it in lst.elems() {
            let cabecera = it.es("text:list-header");
            if !cabecera && !it.es("text:list-item") {
                continue;
            }
            let inicio = it.atr("text:start-value").and_then(|v| v.parse::<u32>().ok());
            for e in it.elems() {
                match e.n.as_str() {
                    "text:p" | "text:h" => {
                        let mut p = self.parrafo(e, b, nivel.min(8), if cabecera { None } else { l }, cabecera);
                        if let (Some(i), Some(Vineta::Num { inicio, .. })) = (inicio, &mut p.vineta) {
                            *inicio = i;
                        }
                        o.push(p);
                    }
                    "text:list" => {
                        let l2 = e.atr("text:style-name").and_then(|n| self.lista(n, b.ambito)).or(l);
                        self.items(e, b, nivel + 1, l2, o);
                    }
                    _ => {}
                }
            }
        }
    }

    /// `lista` with a style: the paragraph carries its bullet; `sin` and outside a list: explicitly none.
    fn parrafo(&self, e: &El, b: &Base<'a>, nivel: u8, lista: Option<&'a El>, sin: bool) -> Parrafo {
        let cad = self.cadena("paragraph", e.atr("text:style-name"), b.ambito, true);
        let cad: Vec<&El> = cad.into_iter().filter(|x| !x.es("style:default-style")).collect();
        let mut p = parrafo_props(&cad);
        let mut todo: Vec<&El> = cad.clone();
        todo.extend(b.cadena.iter().copied());
        p.sobre(&parrafo_props(&b.cadena));
        p.nivel = nivel;
        if let Some(l) = lista {
            let (v, marg, sang) = vineta(l, nivel as usize, self);
            p.vineta = v;
            if p.vineta.as_ref().is_some_and(|v| *v != Vineta::Nada) {
                p.marg_izq = marg.or(p.marg_izq);
                p.sangria = sang.or(p.sangria);
            }
        } else if sin {
            p.vineta = Some(Vineta::Nada);
        }
        let letra = self.letra(&todo);
        p.fin = letra.clone();
        let mut espacio = true;
        self.tramos(e, &letra, None, &mut p.tramos, &mut espacio, 0, b.ambito);
        // Trailing spaces are not visible.
        if let Some(Tramo::Texto(t, _)) = p.tramos.last_mut() {
            let n = t.trim_end_matches(' ').len();
            t.truncate(n);
        }
        p.tramos.retain(|t| !matches!(t, Tramo::Texto(s, _) if s.is_empty()));
        p
    }

    #[allow(clippy::too_many_arguments)]
    fn tramos(&self, e: &El, letra: &Letra, enlace: Option<&str>, o: &mut Vec<Tramo>, espacio: &mut bool, prof: usize, amb: Ambito) {
        if prof > 20 {
            return;
        }
        let con = |l: &Letra| {
            let mut l = l.clone();
            if let Some(h) = enlace {
                l.enlace = Some(h.into());
            }
            l
        };
        for h in &e.h {
            match h {
                Nodo::T(t) => {
                    let mut s = String::with_capacity(t.len());
                    for c in t.chars() {
                        if matches!(c, ' ' | '\t' | '\n' | '\r') {
                            if !*espacio {
                                s.push(' ');
                                *espacio = true;
                            }
                        } else {
                            s.push(c);
                            *espacio = false;
                        }
                    }
                    poner(o, s, con(letra));
                }
                Nodo::E(x) => match x.n.as_str() {
                    "text:span" => {
                        let mut l = self.letra(&self.cadena("text", x.atr("text:style-name"), amb, true));
                        l.sobre(letra);
                        self.tramos(x, &l, enlace, o, espacio, prof + 1, amb);
                    }
                    "text:a" => {
                        let h = x.atr("xlink:href").filter(|h| ooxml::enlace_seguro(h));
                        self.tramos(x, letra, h.or(enlace), o, espacio, prof + 1, amb);
                    }
                    "text:s" => {
                        let n = x.atr("text:c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
                        poner(o, " ".repeat(n), con(letra));
                        *espacio = false;
                    }
                    "text:tab" => {
                        poner(o, "\t".into(), con(letra));
                        *espacio = false;
                    }
                    "text:line-break" => {
                        o.push(Tramo::Salto(con(letra)));
                        *espacio = true;
                    }
                    "text:page-number" => {
                        o.push(Tramo::Campo(Campo::Numero, x.texto(), con(letra)));
                        *espacio = false;
                    }
                    "text:date" | "presentation:date-time" => {
                        o.push(Tramo::Campo(Campo::Fecha, x.texto(), con(letra)));
                        *espacio = false;
                    }
                    "text:time" => {
                        o.push(Tramo::Campo(Campo::Hora, x.texto(), con(letra)));
                        *espacio = false;
                    }
                    "text:note" | "office:annotation" | "office:annotation-end" | "text:bookmark" | "text:bookmark-start" | "text:bookmark-end" | "text:soft-page-break" => {}
                    _ => self.tramos(x, letra, enlace, o, espacio, prof + 1, amb),
                },
            }
        }
    }
}

fn poner(o: &mut Vec<Tramo>, s: String, l: Letra) {
    if s.is_empty() {
        return;
    }
    if let Some(Tramo::Texto(t, l0)) = o.last_mut() {
        if *l0 == l {
            t.push_str(&s);
            return;
        }
    }
    o.push(Tramo::Texto(s, l));
}

/// `_20_` and friends in style names.
fn decodificar(n: &str) -> String {
    let mut o = String::new();
    let mut r = n;
    while let Some(i) = r.find('_') {
        o.push_str(&r[..i]);
        let resto = &r[i + 1..];
        match resto.find('_').and_then(|f| u32::from_str_radix(&resto[..f], 16).ok().and_then(char::from_u32).map(|c| (c, f))) {
            Some((c, f)) => {
                o.push(c);
                r = &resto[f + 1..];
            }
            None => {
                o.push('_');
                r = resto;
            }
        }
    }
    o.push_str(r);
    o
}

fn clase_de(c: &str) -> Option<Clase> {
    Some(match c {
        "title" => Clase::Titulo,
        "subtitle" => Clase::Subtitulo,
        "outline" => Clase::Cuerpo,
        "notes" => Clase::Notas,
        "graphic" => Clase::Imagen,
        "object" | "orgchart" => Clase::Objeto,
        "chart" => Clase::Grafico,
        "table" => Clase::Tabla,
        "page" | "handout" => Clase::MiniDiapo,
        "header" => Clase::Encabezado,
        "footer" => Clase::Pie,
        "date-time" => Clase::Fecha,
        "page-number" => Clase::Numero,
        _ => return None,
    })
}

/// First viewable image of a frame (skips SVG and metafiles if there is another one).
fn imagen_de(e: &El) -> Option<&El> {
    let mut imgs: Vec<&El> = e.todos("draw:image").collect();
    for o in e.todos("draw:object").chain(e.todos("draw:object-ole")) {
        imgs.extend(o.todos("draw:image"));
    }
    let malo = |i: &&El| i.atr("xlink:href").is_none_or(|h| {
        let h = h.to_ascii_lowercase();
        h.ends_with(".svg") || h.ends_with(".svm") || h.ends_with(".wmf") || h.ends_with(".emf")
    });
    imgs.iter().find(|i| !malo(i)).or(imgs.first()).copied()
}

/// Path inside the package, only if it exists there.
fn interna(h: &str, nombres: &[String]) -> Option<String> {
    let h = h.trim().trim_start_matches("./");
    if h.contains("://") || h.starts_with('/') || h.contains("..") {
        return None;
    }
    nombres.iter().find(|n| n.as_str() == h).cloned()
}

fn mover(c: &mut Camino, dx: f64, dy: f64) {
    if dx == 0. && dy == 0. {
        return;
    }
    for m in &mut c.cmds {
        match m {
            Cmd::M(x, y) | Cmd::L(x, y) => {
                *x += dx;
                *y += dy;
            }
            Cmd::C(p) => {
                for i in 0..3 {
                    p[i * 2] += dx;
                    p[i * 2 + 1] += dy;
                }
            }
            Cmd::Q(p) => {
                for i in 0..2 {
                    p[i * 2] += dx;
                    p[i * 2 + 1] += dy;
                }
            }
            Cmd::Z => {}
        }
    }
}

pub fn caja_de(v: &[Forma]) -> Caja {
    let (mut x0, mut y0, mut x1, mut y1) = (Emu::MAX, Emu::MAX, Emu::MIN, Emu::MIN);
    for f in v {
        x0 = x0.min(f.caja.x);
        y0 = y0.min(f.caja.y);
        x1 = x1.max(f.caja.x + f.caja.w);
        y1 = y1.max(f.caja.y + f.caja.h);
    }
    if x0 > x1 {
        return Caja::default();
    }
    Caja { x: x0, y: y0, w: x1 - x0, h: y1 - y0, ..Default::default() }
}

/// Position of a shape, with its rotation (`draw:transform`).
fn caja_odf(e: &El) -> Caja {
    let v = |k: &str| e.atr(k).and_then(medida).unwrap_or(0);
    let (w, h) = (v("svg:width").max(0), v("svg:height").max(0));
    let mut c = Caja { x: v("svg:x"), y: v("svg:y"), w, h, ..Default::default() };
    let Some(t) = e.atr("draw:transform") else { return c };
    // Matrix [a b; d e] and translation (tx, ty): x' = a x + b y + tx.
    let (mut a, mut b, mut d, mut ee, mut tx, mut ty) = (1f64, 0f64, 0f64, 1f64, c.x as f64, c.y as f64);
    let mut r = t;
    let mut vueltas = 0;
    while let Some(i) = r.find('(') {
        vueltas += 1;
        if vueltas > 20 {
            break;
        }
        let op = r[..i].trim().trim_start_matches(',').trim();
        let Some(f) = r[i..].find(')') else { break };
        let args: Vec<&str> = r[i + 1..i + f].split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|x| !x.is_empty()).collect();
        r = &r[i + f + 1..];
        let num = |k: usize| args.get(k).map(|s| medida(s).map(|m| m as f64).unwrap_or_else(|| s.parse::<f64>().unwrap_or(0.)));
        match op {
            "rotate" => {
                let al = args.first().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.);
                let (s, co) = al.sin_cos();
                // Rotates what has been built so far: x' = x cos + y sin, y' = -x sin + y cos.
                let m = |x: f64, y: f64| (x * co + y * s, -x * s + y * co);
                let (na, nd) = m(a, d);
                let (nb, ne) = m(b, ee);
                let (ntx, nty) = m(tx, ty);
                (a, d, b, ee, tx, ty) = (na, nd, nb, ne, ntx, nty);
            }
            "translate" => {
                tx += num(0).unwrap_or(0.);
                ty += num(1).unwrap_or(0.);
            }
            "scale" => {
                let sx = args.first().and_then(|s| s.parse::<f64>().ok()).unwrap_or(1.);
                let sy = args.get(1).and_then(|s| s.parse::<f64>().ok()).unwrap_or(sx);
                (a, b, tx) = (a * sx, b * sx, tx * sx);
                (d, ee, ty) = (d * sy, ee * sy, ty * sy);
            }
            _ => {}
        }
    }
    let (sx, sy) = ((a * a + d * d).sqrt(), (b * b + ee * ee).sqrt());
    let (w2, h2) = (w as f64 * sx, h as f64 * sy);
    let (cx, cy) = (a * w as f64 / 2. + b * h as f64 / 2. + tx, d * w as f64 / 2. + ee * h as f64 / 2. + ty);
    let al = (b / sy.max(1e-9)).atan2(a / sx.max(1e-9));
    let rot = ((-al.to_degrees()) % 360. + 360.) % 360.;
    c.w = w2 as Emu;
    c.h = h2 as Emu;
    c.x = (cx - w2 / 2.).round() as Emu;
    c.y = (cy - h2 / 2.).round() as Emu;
    c.rot = if rot.abs() < 0.01 || (360. - rot).abs() < 0.01 { 0. } else { rot };
    c
}

fn cuerpo_props(c: &[&El]) -> Cuerpo {
    let t = "style:graphic-properties";
    let a = |k: &str| prop(c, t, k);
    let mut cu = Cuerpo {
        anclaje: a("draw:textarea-vertical-align").map(|v| match v {
            "middle" => Anclaje::Medio,
            "bottom" => Anclaje::Abajo,
            _ => Anclaje::Arriba,
        }),
        ..Default::default()
    };
    let m = |k: &str| a(k).and_then(medida);
    if let (Some(l), Some(t), Some(r), Some(b)) = (m("fo:padding-left"), m("fo:padding-top"), m("fo:padding-right"), m("fo:padding-bottom")) {
        cu.margenes = Some([l, t, r, b]);
    } else if let Some(p) = m("fo:padding") {
        cu.margenes = Some([p; 4]);
    }
    if a("style:shrink-to-fit") == Some("true") || matches!(a("draw:fit-to-size"), Some("shrink-to-fit" | "true")) {
        cu.ajuste = Some(Ajuste::Encoger(1.));
    } else if a("draw:auto-grow-height") == Some("true") {
        cu.ajuste = Some(Ajuste::Forma);
    } else if a("draw:auto-grow-height") == Some("false") {
        cu.ajuste = Some(Ajuste::Nada);
    }
    cu.envolver = a("fo:wrap-option").map(|w| w != "no-wrap");
    cu.vertical = matches!(prop(c, "style:paragraph-properties", "style:writing-mode"), Some("tb-rl" | "tb"));
    cu
}

fn espacio(s: &str) -> Option<Espacio> {
    if let Some(p) = pct(s) {
        return Some(Espacio::Pct(p / 100.));
    }
    medida(s).map(|m| Espacio::Pt(m as f32 / PT as f32))
}

fn parrafo_props(c: &[&El]) -> Parrafo {
    let t = "style:paragraph-properties";
    let a = |k: &str| prop(c, t, k);
    Parrafo {
        alin: a("fo:text-align").map(|v| match v {
            "center" => Alin::Centro,
            "end" | "right" => Alin::Der,
            "justify" => Alin::Just,
            _ => Alin::Izq,
        }),
        marg_izq: a("fo:margin-left").and_then(medida),
        sangria: a("fo:text-indent").and_then(medida),
        interlineado: a("fo:line-height").and_then(espacio).filter(|e| *e != Espacio::Pct(0.)).or_else(|| a("style:line-height-at-least").and_then(espacio)),
        antes: a("fo:margin-top").and_then(|s| medida(s).map(|m| Espacio::Pt(m as f32 / PT as f32))),
        despues: a("fo:margin-bottom").and_then(|s| medida(s).map(|m| Espacio::Pt(m as f32 / PT as f32))),
        ..Default::default()
    }
}

/// Bullet, left margin and indent of one level (0-based) of a list style.
fn vineta(l: &El, nivel: usize, o: &Odp<'_, '_>) -> (Option<Vineta>, Option<Emu>, Option<Emu>) {
    let n = (nivel + 1).to_string();
    let Some(x) = l.elems().find(|e| e.atr("text:level") == Some(&n)) else { return (None, None, None) };
    let props = x.hijo("style:list-level-properties");
    let (mut marg, mut sang) = (None, None);
    if let Some(pp) = props {
        if let Some(al) = pp.hijo("style:list-level-label-alignment") {
            marg = al.atr("fo:margin-left").and_then(medida);
            sang = al.atr("fo:text-indent").and_then(medida);
        } else {
            let antes = pp.atr("text:space-before").and_then(medida).unwrap_or(0);
            let ancho = pp.atr("text:min-label-width").and_then(medida).unwrap_or(0);
            marg = Some(antes + ancho);
            sang = Some(-ancho);
        }
    }
    let tp = x.hijo("style:text-properties");
    let col = tp.filter(|t| t.atr("style:use-window-font-color") != Some("true")).and_then(|t| t.atr("fo:color")).and_then(color).map(Color::de);
    let tam = tp.and_then(|t| t.atr("fo:font-size")).and_then(pct).map(|p| p / 100.);
    let fuente = tp.and_then(|t| t.atr("fo:font-family").map(sin_comillas).or_else(|| t.atr("style:font-name").map(|n| o.fuentes.get(n).cloned().unwrap_or_else(|| n.to_string()))));
    let v = match x.n.as_str() {
        "text:list-level-style-bullet" => match x.atr("text:bullet-char") {
            Some(c) if !c.is_empty() => Vineta::Car { c: c.chars().next().map(String::from).unwrap_or_default(), fuente, color: col, tam },
            _ => Vineta::Nada,
        },
        "text:list-level-style-number" => {
            let f = x.atr("style:num-format").unwrap_or("");
            if f.is_empty() {
                Vineta::Nada
            } else {
                let suf = x.atr("style:num-suffix").unwrap_or("");
                let pre = x.atr("style:num-prefix").unwrap_or("");
                let base = match f {
                    "a" => "alphaLc",
                    "A" => "alphaUc",
                    "i" => "romanLc",
                    "I" => "romanUc",
                    _ => "arabic",
                };
                let fin = match (pre, suf) {
                    ("(", ")") => "ParenBoth",
                    (_, ")") => "ParenR",
                    (_, "") if base == "arabic" => "Plain",
                    _ => "Period",
                };
                Vineta::Num { tipo: format!("{base}{fin}"), inicio: x.atr("text:start-value").and_then(|v| v.parse().ok()).unwrap_or(1) }
            }
        }
        "text:list-level-style-image" => Vineta::Car { c: "•".into(), fuente: None, color: col, tam },
        _ => return (None, marg, sang),
    };
    (Some(v), marg, sang)
}

fn degradado(g: &El, alfa: f32) -> Degradado {
    let estilo = g.atr("draw:style").unwrap_or("linear");
    let ini = g.atr("draw:start-color").and_then(color).unwrap_or(0);
    let fin = g.atr("draw:end-color").and_then(color).unwrap_or(0xFFFFFF);
    let borde = g.atr("draw:border").and_then(pct).unwrap_or(0.).clamp(0., 100.) / 100.;
    let c = |rgb| Color { rgb, alfa };
    let mut paradas: Vec<(f32, Color)> = g
        .todos("loext:gradient-stop")
        .filter_map(|s| Some((s.atr("svg:offset")?.parse::<f32>().ok()?.clamp(0., 1.), c(color(s.atr("loext:color-value")?)?))))
        .take(50)
        .collect();
    if paradas.len() < 2 {
        paradas = vec![(0., c(ini)), (1., c(fin))];
    }
    // The border is the unblended part at the start.
    if borde > 0. {
        for p in &mut paradas {
            p.0 = borde + p.0 * (1. - borde);
        }
        paradas.insert(0, (0., paradas[0].1));
    }
    let angulo = ((90. - grados(g.atr("draw:angle").unwrap_or("0"))) % 360. + 360.) % 360.;
    match estilo {
        "axial" => {
            let mut v: Vec<(f32, Color)> = paradas.iter().map(|(p, c)| (p / 2., *c)).collect();
            v.extend(paradas.iter().rev().map(|(p, c)| (1. - p / 2., *c)));
            Degradado { paradas: v, angulo: angulo as f32, radial: false }
        }
        "radial" | "ellipsoid" | "square" | "rectangular" => {
            // In ODF the start colour is on the outside; in OOXML the first stop is the centre.
            let v = paradas.iter().rev().map(|(p, c)| (1. - p, *c)).collect();
            Degradado { paradas: v, angulo: 0., radial: true }
        }
        _ => Degradado { paradas, angulo: angulo as f32, radial: false },
    }
}

/// `0.5pt solid #000000` to a line.
fn borde_odf(s: &str) -> Option<Linea> {
    let t: Vec<&str> = s.split_whitespace().collect();
    if t.is_empty() || t[0] == "none" || t.contains(&"none") {
        return Some(Linea { color: None, ancho: 0, guion: Guion::Solido, ini: None, fin: None });
    }
    let ancho = t.iter().find_map(|x| medida(x)).unwrap_or(9525);
    let col = t.iter().find_map(|x| color(x)).unwrap_or(0);
    let guion = if t.contains(&"dotted") { Guion::Punto } else if t.contains(&"dashed") { Guion::Raya } else { Guion::Solido };
    Some(Linea { color: Some(Color::de(col)), ancho, guion, ini: None, fin: None })
}
