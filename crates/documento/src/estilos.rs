//! Word styles: inheritance and application of properties.
use crate::*;
use ooxml::tema::{hex, mezclar, Tema};
use ooxml::xml::Nodo;
use std::collections::HashMap;

pub struct Estilos {
    pub tema: Tema,
    nodos: HashMap<String, Nodo>,
    def_r: Option<Nodo>,
    def_p: Option<Nodo>,
    pub def_parrafo: Option<String>,
    pub def_tabla: Option<String>,
    cache: HashMap<String, (PropP, PropC)>,
}

pub fn twips(n: &Nodo, k: &str) -> Option<f32> {
    let s = n.atr(k)?.trim();
    let v = if let Some(p) = s.strip_suffix("pt") {
        p.parse::<f32>().ok()?
    } else if let Some(p) = s.strip_suffix("cm") {
        p.parse::<f32>().ok()? * 28.3465
    } else if let Some(p) = s.strip_suffix("in") {
        p.parse::<f32>().ok()? * 72.
    } else {
        s.parse::<f32>().ok()? / 20.
    };
    v.is_finite().then_some(v.clamp(-3000., 3000.))
}

pub fn sombra(n: &Nodo, t: &Tema) -> Option<Color> {
    let con = |tema: &str, dir: &str, tinte: &str, sombra: &str| {
        n.atr(tema)
            .and_then(|x| t.por_nombre(x))
            .map(|c| variar(c, n.atr(tinte), n.atr(sombra)))
            .or_else(|| n.atr(dir).and_then(hex))
    };
    let fondo = con("themeFill", "fill", "themeFillTint", "themeFillShade");
    match n.atr("val") {
        Some("solid") => con("themeColor", "color", "themeTint", "themeShade").or(Some(0)),
        Some(p) if p.starts_with("pct") => {
            let k = p[3..].parse::<f64>().unwrap_or(0.) / 100.;
            Some(mezclar(fondo.unwrap_or(0xFFFFFF), n.atr("color").and_then(hex).unwrap_or(0), k))
        }
        _ => fondo,
    }
}

fn variar(c: Color, tinte: Option<&str>, sombra: Option<&str>) -> Color {
    let k = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v as f64 / 255.);
    if let Some(k) = tinte.and_then(k) {
        return mezclar(0xFFFFFF, c, k);
    }
    if let Some(k) = sombra.and_then(k) {
        return mezclar(0, c, k);
    }
    c
}

pub fn color(n: &Nodo, t: &Tema) -> Option<Color> {
    n.atr("themeColor")
        .and_then(|x| t.por_nombre(x))
        .map(|c| variar(c, n.atr("themeTint"), n.atr("themeShade")))
        .or_else(|| n.atr("val").and_then(hex))
}

/// `Some(None)` is a border removed on purpose.
pub fn lado(n: Option<&Nodo>, t: &Tema) -> Option<Option<Lado>> {
    let n = n?;
    let estilo = match n.atr("val")? {
        "nil" | "none" => return Some(None),
        "double" | "triple" | "thinThickSmallGap" | "thickThinSmallGap" => TipoLado::Doble,
        "dotted" => TipoLado::Puntos,
        v if v.to_ascii_lowercase().contains("dash") => TipoLado::Rayas,
        _ => TipoLado::Simple,
    };
    let c = n
        .atr("themeColor")
        .and_then(|x| t.por_nombre(x))
        .map(|c| variar(c, n.atr("themeTint"), n.atr("themeShade")))
        .or_else(|| n.atr("color").and_then(hex))
        .unwrap_or(0);
    Some(Some(Lado {
        grosor: (n.num::<f32>("sz").unwrap_or(4.) / 8.).clamp(0.25, 12.),
        color: c,
        estilo,
        espacio: n.num::<f32>("space").unwrap_or(0.).clamp(0., 31.),
    }))
}

pub fn alin(v: &str) -> Alin {
    match v {
        "center" => Alin::Centro,
        "right" | "end" => Alin::Derecha,
        "both" | "distribute" | "thaiDistribute" => Alin::Justificado,
        _ => Alin::Izquierda,
    }
}

impl Estilos {
    pub fn leer(n: Option<&Nodo>, tema: Tema) -> Estilos {
        let mut e = Estilos {
            tema,
            nodos: HashMap::new(),
            def_r: None,
            def_p: None,
            def_parrafo: None,
            def_tabla: None,
            cache: HashMap::new(),
        };
        let Some(n) = n else { return e };
        let d = n.hijo("docDefaults");
        e.def_r = d.and_then(|d| d.ruta(&["rPrDefault", "rPr"])).cloned();
        e.def_p = d.and_then(|d| d.ruta(&["pPrDefault", "pPr"])).cloned();
        for s in n.todos("style") {
            let Some(id) = s.atr("styleId") else { continue };
            if matches!(s.atr("default"), Some("1" | "true")) {
                match s.atr("type") {
                    Some("paragraph") => e.def_parrafo = Some(id.into()),
                    Some("table") => e.def_tabla = Some(id.into()),
                    _ => {}
                }
            }
            e.nodos.insert(id.into(), s.clone());
        }
        e
    }

    /// Style and its ancestors, from the most general to the most specific. Breaks cycles.
    pub fn cadena(&self, id: &str) -> Vec<&Nodo> {
        let mut v: Vec<&Nodo> = vec![];
        let mut a = self.nodos.get(id);
        while let Some(n) = a {
            if v.len() > 64 || v.iter().any(|x| std::ptr::eq(*x, n)) {
                break;
            }
            v.push(n);
            a = n.hijo("basedOn").and_then(|b| b.atr("val")).and_then(|b| self.nodos.get(b));
        }
        v.reverse();
        v
    }

    pub fn num_de(&self, id: &str) -> Option<i64> {
        self.nodos.get(id)?.ruta(&["pPr", "numPr", "numId"])?.num("val")
    }

    pub fn base(&self) -> (PropP, PropC) {
        let (mut p, mut c) = (PropP::default(), PropC::default());
        if let Some(n) = &self.def_p {
            self.aplicar_p(&mut p, n);
        }
        if let Some(n) = &self.def_r {
            self.aplicar_c(&mut c, n);
        }
        (p, c)
    }

    /// Properties of the paragraph style. `tabla`: those imposed by the style of the table that contains it.
    pub fn parrafo(&mut self, id: Option<&str>, tabla: &[&Nodo]) -> (PropP, PropC) {
        let id = id.filter(|i| self.nodos.contains_key(*i)).or(self.def_parrafo.as_deref()).unwrap_or("").to_string();
        if tabla.is_empty() {
            if let Some(x) = self.cache.get(&id) {
                return x.clone();
            }
        }
        let (mut p, mut c) = self.base();
        for t in tabla {
            if let Some(n) = t.hijo("pPr") {
                self.aplicar_p(&mut p, n);
            }
            if let Some(n) = t.hijo("rPr") {
                self.aplicar_c(&mut c, n);
            }
        }
        let normal = self.def_parrafo.clone().unwrap_or_default();
        for n in self.cadena(&id) {
            // The table style beats what the normal style only repeats from the defaults.
            let es_normal = n.atr("styleId") == Some(&normal);
            if let Some(x) = n.hijo("pPr") {
                self.aplicar_p(&mut p, x);
            }
            if let Some(x) = n.hijo("rPr") {
                if es_normal && !tabla.is_empty() {
                    let (tam, color) = (c.tam, c.color);
                    self.aplicar_c(&mut c, x);
                    if tabla.iter().any(|t| t.ruta(&["rPr", "sz"]).is_some()) {
                        c.tam = tam;
                    }
                    c.color = color.or(c.color);
                } else {
                    self.aplicar_c(&mut c, x);
                }
            }
        }
        p.estilo = id.clone();
        if tabla.is_empty() {
            self.cache.insert(id, (p.clone(), c.clone()));
        }
        (p, c)
    }

    pub fn caracter(&self, c: &mut PropC, id: &str) {
        for n in self.cadena(id) {
            if let Some(x) = n.hijo("rPr") {
                self.aplicar_c(c, x);
            }
        }
    }

    pub fn aplicar_c(&self, c: &mut PropC, n: &Nodo) {
        for x in &n.hijos {
            let v = x.atr("val");
            match &*x.nombre {
                "rFonts" => {
                    let de_tema = |k: &str| {
                        x.atr(k).map(|t| if t.starts_with("major") { self.tema.mayor.clone() } else { self.tema.menor.clone() })
                    };
                    let f = de_tema("asciiTheme")
                        .or_else(|| x.atr("ascii").map(Into::into))
                        .or_else(|| de_tema("hAnsiTheme"))
                        .or_else(|| x.atr("hAnsi").map(Into::into));
                    if let Some(f) = f.filter(|f| !f.is_empty()) {
                        c.fuente = f.into();
                    }
                }
                "sz" => {
                    if let Some(t) = x.num::<f32>("val").filter(|t| t.is_finite() && *t > 0.) {
                        c.tam = (t / 2.).clamp(1., 1638.);
                    }
                }
                "b" => c.negrita = x.activo(),
                "i" => c.cursiva = x.activo(),
                "strike" | "dstrike" => c.tachado = x.activo(),
                "caps" => c.mayusculas = x.activo(),
                "smallCaps" => c.versalitas = x.activo(),
                "vanish" => c.oculto = x.activo(),
                // After `noProof` in the same rPr comes `lang`, which does not cancel it.
                "noProof" if x.activo() => c.idioma = crate::idioma::SIN_REVISION,
                "noProof" if c.idioma == crate::idioma::SIN_REVISION => c.idioma = crate::idioma::SIN_INDICAR,
                "lang" if c.idioma != crate::idioma::SIN_REVISION => {
                    if let Some(n) = v.map(crate::idioma::numero).filter(|n| *n != crate::idioma::SIN_INDICAR) {
                        c.idioma = n;
                    }
                }
                "u" => {
                    c.subrayado = match v {
                        None | Some("none") => None,
                        Some("double") => Some(Subrayado::Doble),
                        Some(s) if s.starts_with("dotted") => Some(Subrayado::Puntos),
                        Some(s) if s.to_ascii_lowercase().contains("dash") => Some(Subrayado::Rayas),
                        _ => Some(Subrayado::Simple),
                    }
                }
                "color" => c.color = color(x, &self.tema),
                "highlight" => {
                    c.fondo = Some(match v.unwrap_or("none") {
                        "yellow" => 0xFFFF00,
                        "green" => 0x00FF00,
                        "cyan" => 0x00FFFF,
                        "magenta" => 0xFF00FF,
                        "blue" => 0x0000FF,
                        "red" => 0xFF0000,
                        "darkBlue" => 0x000080,
                        "darkCyan" => 0x008080,
                        "darkGreen" => 0x008000,
                        "darkMagenta" => 0x800080,
                        "darkRed" => 0x800000,
                        "darkYellow" => 0x808000,
                        "darkGray" => 0x808080,
                        "lightGray" => 0xC0C0C0,
                        "black" => 0,
                        _ => {
                            c.fondo = None;
                            continue;
                        }
                    })
                }
                "shd" => c.fondo = sombra(x, &self.tema).or(c.fondo),
                "vertAlign" => {
                    c.posicion = match v {
                        Some("superscript") => 1,
                        Some("subscript") => -1,
                        _ => 0,
                    }
                }
                "position" => c.elevacion = x.num::<f32>("val").filter(|t| t.is_finite()).unwrap_or(0.).clamp(-200., 200.) / 2.,
                "spacing" => c.espaciado = twips(x, "val").unwrap_or(0.).clamp(-20., 100.),
                _ => {}
            }
        }
    }

    pub fn aplicar_p(&self, p: &mut PropP, n: &Nodo) {
        for x in &n.hijos {
            let v = x.atr("val");
            match &*x.nombre {
                "jc" => p.alin = alin(v.unwrap_or("")),
                "ind" => {
                    if let Some(i) = twips(x, "left").or(twips(x, "start")) {
                        p.izq = i;
                    }
                    if let Some(i) = twips(x, "right").or(twips(x, "end")) {
                        p.der = i;
                    }
                    if let Some(i) = twips(x, "hanging") {
                        p.primera = -i;
                    } else if let Some(i) = twips(x, "firstLine") {
                        p.primera = i;
                    }
                }
                "spacing" => {
                    let si = |k: &str| matches!(x.atr(k), Some("1" | "true" | "on"));
                    if si("beforeAutospacing") {
                        p.antes = 14.;
                    } else if let Some(i) = twips(x, "before") {
                        p.antes = i.max(0.);
                    }
                    if si("afterAutospacing") {
                        p.despues = 14.;
                    } else if let Some(i) = twips(x, "after") {
                        p.despues = i.max(0.);
                    }
                    if let Some(l) = x.num::<f32>("line").filter(|l| l.is_finite() && *l > 0.) {
                        p.interlinea = match x.atr("lineRule") {
                            Some("exact") => Interlinea::Exacto((l / 20.).max(1.)),
                            Some("atLeast") => Interlinea::Minimo(l / 20.),
                            _ => Interlinea::Multiple((l / 240.).clamp(0.06, 132.)),
                        };
                    }
                }
                "contextualSpacing" => p.contextual = x.activo(),
                "keepNext" => p.con_siguiente = x.activo(),
                "keepLines" => p.lineas_juntas = x.activo(),
                "pageBreakBefore" => p.salto_antes = x.activo(),
                "widowControl" => p.viudas = x.activo(),
                "outlineLvl" => p.esquema = x.num::<u8>("val").filter(|n| *n < 9),
                "framePr" => p.drop_cap = crate::typography::drop_cap(x),
                "suppressAutoHyphens" => p.no_hyphenation = x.activo(),
                "suppressLineNumbers" => p.no_line_numbers = x.activo(),
                "shd" => p.fondo = sombra(x, &self.tema),
                "pBdr" => {
                    for (i, k) in ["top", "right", "bottom", "left"].iter().enumerate() {
                        if let Some(l) = lado(x.hijo(k), &self.tema) {
                            p.bordes[i] = l;
                        }
                    }
                }
                "tabs" => {
                    for t in x.todos("tab") {
                        let Some(pos) = twips(t, "pos") else { continue };
                        p.tabs.retain(|y| (y.pos - pos).abs() > 0.5);
                        let tipo = t.atr("val").unwrap_or("left");
                        if tipo == "clear" || tipo == "bar" {
                            continue;
                        }
                        p.tabs.push(Tabulador {
                            pos,
                            tipo: alin(tipo),
                            decimal: tipo == "decimal",
                            lider: match t.atr("leader") {
                                Some("dot" | "middleDot") => Some('.'),
                                Some("hyphen") => Some('-'),
                                Some("underscore" | "heavy") => Some('_'),
                                _ => None,
                            },
                        });
                    }
                    p.tabs.sort_by(|a, b| a.pos.total_cmp(&b.pos));
                    p.tabs.truncate(200);
                }
                "numPr" => {
                    let id = x.hijo("numId").and_then(|i| i.num::<i64>("val"));
                    let l = x.hijo("ilvl").and_then(|i| i.num::<usize>("val"));
                    let ant = p.num;
                    p.num = match (id, l) {
                        (Some(0), _) => None,
                        (Some(i), l) => Some((i, l.unwrap_or(0).min(8))),
                        (None, Some(l)) => ant.map(|a| (a.0, l.min(8))),
                        _ => ant,
                    };
                }
                _ => {}
            }
        }
    }
}
