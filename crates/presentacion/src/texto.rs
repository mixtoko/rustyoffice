//! Text of shapes: paragraphs with bullets, autofit and alignment.
use crate::{emu, si, Hito, Lamina, LetraInfo, Lote, ParInfo};
use dibujo::{Cara, Color, Forma, Fuentes, Orden, Patron};
use maquetacion::{EnlacePag, TextoPag, Tras};
use ooxml::xml::Nodo;
use std::sync::Arc;

/// Look of a run of text.
#[derive(Clone)]
struct Letra {
    cara: Arc<Cara>,
    tam: f32,
    color: Color,
    sube: f32,
    subrayado: bool,
    tachado: bool,
    fondo: Option<Color>,
    enlace: Option<Arc<str>>,
    /// The requested family, not the one used in its place.
    familia: Arc<str>,
    negrita: bool,
    cursiva: bool,
    escala: f32,
}
impl Letra {
    fn info(&self) -> LetraInfo {
        let tam = if self.sube != 0. { self.tam / 0.66 } else { self.tam };
        LetraInfo { fuente: self.familia.to_string(), tam: (tam / self.escala * 10.).round() / 10., negrita: self.negrita, cursiva: self.cursiva, subrayado: self.subrayado, tachado: self.tachado, color: self.color }
    }
}
enum Pieza {
    /// Text, width without the trailing spaces, full width and whether it can be broken after it.
    /// `ini` and `fin` are bytes of the paragraph's logical text, for the cursor.
    Pal { letra: usize, texto: String, util: f32, ancho: f32, corta: bool, ini: usize, fin: usize },
    Tab,
    Salto,
}
#[derive(Default)]
struct Linea {
    /// Position, piece and width.
    piezas: Vec<(f32, usize, f32)>,
    ancho: f32,
    asc: f32,
    desc: f32,
    /// Ends with a break or is the last one of the paragraph.
    fin: bool,
}
struct Parrafo {
    letras: Vec<Letra>,
    piezas: Vec<Pieza>,
    lineas: Vec<Linea>,
    vineta: Option<(Letra, Arc<Forma>)>,
    izq: f32,
    sangria: f32,
    antes: f32,
    despues: f32,
    alin: u8,
    /// Proportion or fixed measurement.
    inter: Result<f32, f32>,
    /// Only when editing: its number, the logical text and what has to be shown in the toolbar.
    par: usize,
    logico: String,
    info: Option<ParInfo>,
    /// The font of what is typed in an empty paragraph.
    vacia: Option<Letra>,
}

/// What the text inherits, from the most specific to the most general.
pub(crate) struct Herencia<'a> {
    pub listas: Vec<&'a Nodo>,
    pub cuerpos: Vec<&'a Nodo>,
    /// Colour from the shape's style, ahead of the lists from the one where it is stated.
    pub color: Option<(usize, Color)>,
    pub negrita: Option<bool>,
}

fn nivel(l: &Nodo, n: usize) -> Option<&Nodo> {
    const N: [&str; 9] = ["lvl1pPr", "lvl2pPr", "lvl3pPr", "lvl4pPr", "lvl5pPr", "lvl6pPr", "lvl7pPr", "lvl8pPr", "lvl9pPr"];
    l.hijo(N[n.min(8)]).or_else(|| l.hijo("defPPr"))
}
fn proporcion(n: &Nodo) -> Option<Result<f32, f32>> {
    if let Some(p) = n.hijo("spcPct").and_then(|p| porcentaje(p.atr("val")?)) {
        return Some(Ok(p));
    }
    n.hijo("spcPts").and_then(|p| p.num::<f32>("val")).map(|p| Err((p / 100.).clamp(0., 2000.)))
}
/// `90000` or `90%`.
fn porcentaje(s: &str) -> Option<f32> {
    let v = match s.strip_suffix('%') {
        Some(p) => p.parse::<f32>().ok()? / 100.,
        None => s.parse::<f32>().ok()? / 100_000.,
    };
    v.is_finite().then(|| v.clamp(0., 20.))
}
fn numeral(n: i64, tipo: &str) -> String {
    let f = if tipo.starts_with("alphaLc") {
        "lowerLetter"
    } else if tipo.starts_with("alphaUc") {
        "upperLetter"
    } else if tipo.starts_with("romanLc") {
        "lowerRoman"
    } else if tipo.starts_with("romanUc") {
        "upperRoman"
    } else {
        "decimal"
    };
    let t = documento::numero(n, f);
    if tipo.ends_with("ParenBoth") {
        format!("({t})")
    } else if tipo.ends_with("ParenR") {
        format!("{t})")
    } else if tipo.ends_with("Plain") {
        t
    } else {
        format!("{t}.")
    }
}

impl Lamina<'_, '_> {
    /// `propios` are the levels that come ahead of the style's colour.
    fn letra(&mut self, r: Option<&Nodo>, h: &Herencia, niv: &[&Nodo], propios: usize, escala: f32) -> Letra {
        let defs: Vec<&Nodo> = r.into_iter().chain(niv.iter().filter_map(|n| n.hijo("defRPr"))).collect();
        let atr = |k: &str| defs.iter().find_map(|d| d.atr(k));
        let tam = atr("sz").and_then(|s| s.parse::<f32>().ok()).filter(|s| s.is_finite()).map_or(18., |s| s / 100.).clamp(1., 1000.) * escala;
        let negrita = r.and_then(|r| r.atr("b")).map(|b| b == "1" || b == "true").or(h.negrita).unwrap_or_else(|| matches!(atr("b"), Some("1" | "true")));
        let cursiva = matches!(atr("i"), Some("1" | "true"));
        let latin = defs.iter().find_map(|d| d.hijo("latin").and_then(|l| l.atr("typeface"))).unwrap_or("+mn-lt");
        let simbolos = r.and_then(|r| r.hijo("sym")).and_then(|s| s.atr("typeface"));
        let familia = match simbolos.unwrap_or(latin) {
            s if s.starts_with("+mj") => self.tema.mayor.clone(),
            s if s.starts_with("+mn") => self.tema.menor.clone(),
            s => s.to_string(),
        };
        let enlace = r.and_then(|r| r.hijo("hlinkClick")).and_then(|x| x.rel("id")).and_then(|i| self.rels.get(i)).filter(|r| r.externa).map(|r| Arc::from(r.destino.as_str()));
        let relleno = |d: &&Nodo| {
            let s = d.hijo("solidFill").or_else(|| d.hijo("gradFill").and_then(|g| g.ruta(&["gsLst", "gs"])))?;
            self.tema.color_alfa(s, None).map(|(c, a)| if a < 1. { ooxml::tema::mezclar(self.fondo, c, a) } else { c })
        };
        let corte = if h.color.is_some() { niv[..propios].iter().filter(|n| n.hijo("defRPr").is_some()).count() + r.is_some() as usize } else { usize::MAX };
        let color = defs.iter().take(corte).find_map(relleno).or(h.color.map(|c| c.1)).or_else(|| defs.iter().skip(corte.min(defs.len())).find_map(relleno));
        let color = if enlace.is_some() && r.and_then(|r| r.hijo("solidFill")).is_none() { self.tema.por_nombre("hlink") } else { color };
        let sube = atr("baseline").and_then(porcentaje_signo).unwrap_or(0.);
        Letra {
            familia: familia.as_str().into(),
            negrita,
            cursiva,
            escala,
            cara: self.m.fuentes.buscar(&familia, negrita, cursiva),
            color: color.unwrap_or_else(|| self.tema.colores[0]),
            sube: sube * tam,
            tam: if sube != 0. { tam * 0.66 } else { tam },
            subrayado: enlace.is_some() || atr("u").is_some_and(|u| u != "none"),
            tachado: atr("strike").is_some_and(|u| u != "noStrike"),
            fondo: r.and_then(|r| r.hijo("highlight")).and_then(|h| self.tema.color_dml(h)),
            enlace,
        }
    }

    fn parrafo(&mut self, p: &Nodo, h: &Herencia, cuentas: &mut [i64; 9], escala: (f32, f32), ancho: f32) -> Parrafo {
        let propio = p.hijo("pPr");
        let n = propio.and_then(|p| p.num::<usize>("lvl")).unwrap_or(0).min(8);
        let niv: Vec<&Nodo> = h.listas.iter().filter_map(|l| nivel(l, n)).collect();
        let propios = h.listas.iter().take(h.color.map_or(0, |c| c.0)).filter(|l| nivel(l, n).is_some()).count();
        let todos: Vec<&Nodo> = propio.into_iter().chain(niv.iter().copied()).collect();
        let medida = |k: &str| todos.iter().find_map(|d| d.atr(k).map(|_| emu(d, k))).unwrap_or(0.).clamp(-2000., 2000.);
        let hijo = |k: &str| todos.iter().find_map(|d| d.hijo(k));
        let mut letras = vec![];
        let mut piezas = vec![];
        let editar = self.m.editar;
        let mut logico = String::new();
        for r in &p.hijos {
            let rpr = r.hijo("rPr");
            // What counts for the cursor, which is not always what is shown.
            let base = logico.len();
            let original = match &*r.nombre {
                "r" | "fld" => r.hijo("t").map_or("", |t| t.texto.as_str()),
                "br" => "\n",
                _ => "",
            };
            if editar {
                logico.push_str(original);
            }
            let mut t = match &*r.nombre {
                "r" => r.hijo("t").map_or(String::new(), |t| t.texto.clone()),
                "fld" if r.atr("type") == Some("slidenum") => self.numero.to_string(),
                // Automatic dates show today's, as when the presentation is shown.
                "fld" if r.atr("type").is_some_and(|t| t.starts_with("datetime")) => crate::edicion::fecha_de_hoy(),
                "fld" => r.hijo("t").map_or(String::new(), |t| t.texto.clone()),
                "br" => {
                    piezas.push(Pieza::Salto);
                    continue;
                }
                _ => {
                    // Formulas: at least their text.
                    let mut s = String::new();
                    if !matches!(&*r.nombre, "pPr" | "endParaRPr") {
                        r.recorrer(&mut |x| if x.es("t") { s.push_str(&x.texto) });
                    }
                    s
                }
            };
            if t.is_empty() {
                continue;
            }
            if rpr.and_then(|r| r.atr("cap")).or_else(|| niv.iter().find_map(|n| n.hijo("defRPr")?.atr("cap"))).is_some_and(|c| c == "all" || c == "small") {
                t = t.to_uppercase();
            }
            t = t.chars().map(documento::simbolo).collect();
            let l = self.letra(rpr, h, &niv, propios, escala.0);
            let k = letras.len();
            // Byte of each letter of the original, in case its length changes when drawn.
            let offs: Vec<usize> = if editar { original.char_indices().map(|c| c.0).chain([original.len()]).collect() } else { vec![] };
            let en = |c: usize| base + offs.get(c).or(offs.last()).copied().unwrap_or(0);
            let mut c = 0;
            for (i, q) in t.split('\t').enumerate() {
                if i > 0 {
                    piezas.push(Pieza::Tab);
                    c += 1;
                }
                for (j, q) in q.split(['\n', '\u{b}']).enumerate() {
                    if j > 0 {
                        piezas.push(Pieza::Salto);
                        c += 1;
                    }
                    let n0 = piezas.len();
                    trocear(q, k, &l, ancho, &mut self.m.fuentes, &mut piezas);
                    if editar {
                        for x in &mut piezas[n0..] {
                            if let Pieza::Pal { texto, ini, fin, .. } = x {
                                let n = texto.chars().count();
                                (*ini, *fin) = (en(c), en(c + n));
                                c += n;
                            }
                        }
                    } else {
                        c += q.chars().count();
                    }
                }
            }
            letras.push(l);
        }
        let final_ = self.letra(p.hijo("endParaRPr").filter(|_| letras.is_empty()), h, &niv, propios, escala.0);
        let (izq, sangria) = (medida("marL"), medida("indent"));
        // Bullet: the first layer that says something wins.
        let vineta = todos.iter().find_map(|d| d.hijos.iter().find(|x| matches!(&*x.nombre, "buNone" | "buChar" | "buAutoNum" | "buBlip")));
        let con_texto = piezas.iter().any(|p| matches!(p, Pieza::Pal { .. }));
        let tipo_vin = match vineta.map(|v| &*v.nombre) {
            Some("buAutoNum") => 2,
            Some("buChar" | "buBlip") => 1,
            _ => 0,
        };
        let mut texto = None;
        match vineta.map(|v| (&*v.nombre, v)) {
            Some(("buAutoNum", v)) if con_texto => {
                let ini = v.num::<i64>("startAt").unwrap_or(1);
                cuentas[n] = if cuentas[n] == 0 { ini } else { cuentas[n].saturating_add(1) };
                texto = Some(numeral(cuentas[n], v.atr("type").unwrap_or("")));
            }
            Some((k, v)) => {
                if con_texto {
                    cuentas[n] = 0;
                }
                if con_texto && k != "buNone" {
                    let c = v.atr("char").unwrap_or("•");
                    let simb = hijo("buFont").and_then(|f| f.atr("typeface")).is_some_and(|f| f.contains("ngdings") || f == "Symbol");
                    // In symbol fonts the ordinary letter is a drawing too.
                    texto = Some(c.chars().map(|c| if simb && (c as u32) < 0x100 { documento::simbolo(char::from_u32(0xF000 + c as u32).unwrap_or(c)) } else { documento::simbolo(c) }).collect());
                }
            }
            None => {}
        }
        if con_texto {
            cuentas[n + 1..].fill(0);
        }
        let vineta = texto.map(|t| {
            let mut l = letras.first().unwrap_or(&final_).clone();
            (l.subrayado, l.tachado, l.enlace, l.fondo, l.sube) = (false, false, None, None, 0.);
            if let Some(c) = hijo("buClr").and_then(|c| self.tema.color_dml(c)) {
                l.color = c;
            }
            match todos.iter().find_map(|d| d.hijos.iter().find(|x| x.nombre.starts_with("buSz"))) {
                Some(s) if s.es("buSzPct") => l.tam *= s.atr("val").and_then(porcentaje).unwrap_or(1.),
                Some(s) if s.es("buSzPts") => l.tam = s.num::<f32>("val").map_or(l.tam, |v| (v / 100.).clamp(1., 400.) * escala.0),
                _ => {}
            }
            // The bullet of an ordinary font is drawn with it: Carlito's is huge.
            if let Some(n) = hijo("buFont").and_then(|f| f.atr("typeface")).filter(|n| !n.starts_with('+') && !n.contains("dings") && *n != "Symbol") {
                l.cara = self.m.fuentes.buscar(n, false, false);
            }
            let f = self.m.fuentes.formar(&l.cara, &t);
            (l, f)
        });
        let esp = |k: &str, m: &Self| {
            let _ = m;
            match hijo(k).and_then(proporcion) {
                Some(Ok(p)) => p * letras.first().unwrap_or(&final_).tam * 1.2,
                Some(Err(v)) => v,
                None => 0.,
            }
        };
        let (antes, despues) = (esp("spcBef", self) * escala.0, esp("spcAft", self) * escala.0);
        let inter = match hijo("lnSpc").and_then(proporcion).unwrap_or(Ok(1.)) {
            Ok(p) => Ok((p - escala.1).max(0.1)),
            x => x,
        };
        let tabs: Vec<f32> = hijo("tabLst").map(|t| t.todos("tab").map(|t| emu(t, "pos")).collect()).unwrap_or_default();
        let tab = Some(medida("defTabSz")).filter(|t| *t > 1.).unwrap_or(72.);
        let alin = match todos.iter().find_map(|d| d.atr("algn")) {
            Some("ctr") => 1,
            Some("r") => 2,
            Some("just" | "dist") => 3,
            _ => 0,
        };
        let info = editar.then(|| ParInfo { alin, nivel: n, vineta: tipo_vin, letra: letras.first().unwrap_or(&final_).info() });
        let mut q = Parrafo { letras, piezas, lineas: vec![], vineta, izq, sangria, antes, despues, alin, inter, par: 0, logico, info, vacia: None };
        q.repartir(ancho, &tabs, tab);
        for l in &mut q.lineas {
            let mut medir = |x: &Letra| {
                l.asc = l.asc.max((x.cara.ascenso + x.cara.entrelinea) * x.tam + x.sube.max(0.));
                l.desc = l.desc.max(x.cara.descenso * x.tam - x.sube.min(0.));
            };
            let mut hay = false;
            for (_, i, _) in &l.piezas {
                if let Pieza::Pal { letra, .. } = &q.piezas[*i] {
                    medir(&q.letras[*letra]);
                    hay = true;
                }
            }
            if !hay {
                medir(q.letras.first().unwrap_or(&final_));
            }
        }
        if editar && q.letras.is_empty() {
            q.vacia = Some(final_);
        }
        q
    }

    /// Places the text in its box. Returns the height it takes.
    pub(crate) fn texto(&mut self, tx: &Nodo, h: &Herencia, caja: [f32; 4], o: &mut Lote, pinta: bool) -> f32 {
        let cuerpo = |k: &str| h.cuerpos.iter().find_map(|c| c.atr(k));
        let margen = |k: &str, d: f32| h.cuerpos.iter().find(|c| c.atr(k).is_some()).map_or(d, |c| emu(c, k)).clamp(-500., 500.);
        let giro = match cuerpo("vert") {
            Some("vert" | "eaVert" | "wordArtVert") => 90.,
            Some("vert270") => -90.,
            _ => 0.,
        };
        let [x, y, w, a] = caja;
        let (cx, cy) = (x + w / 2., y + a / 2.);
        let (x, y, w, a) = if giro == 0. { (x, y, w, a) } else { (cx - a / 2., cy - w / 2., a, w) };
        let (ml, mt, mr, mb) = (margen("lIns", 7.2), margen("tIns", 3.6), margen("rIns", 7.2), margen("bIns", 3.6));
        // When rotated, the margins are still those of the page.
        let (ml, mt, mr, mb) = if giro == 90. { (mt, mr, mb, ml) } else if giro == -90. { (mb, ml, mt, mr) } else { (ml, mt, mr, mb) };
        let (x, y, w, a) = (x + ml, y + mt, (w - ml - mr).max(1.), (a - mt - mb).max(0.));
        let ajuste = h.cuerpos.first().and_then(|c| c.hijo("normAutofit"));
        let pct = |k: &str, d: f32| ajuste.and_then(|n| n.atr(k)).and_then(porcentaje).unwrap_or(d);
        let escala = (pct("fontScale", 1.).clamp(0.1, 1.), pct("lnSpcReduction", 0.).clamp(0., 0.9));
        let libre = cuerpo("wrap") == Some("none");
        let cols = cuerpo("numCol").and_then(|c| c.parse::<usize>().ok()).unwrap_or(1).clamp(1, 16);
        let hueco = if cols > 1 { margen("spcCol", 0.).max(0.) } else { 0. };
        let wc = ((w - hueco * (cols - 1) as f32) / cols as f32).max(1.);
        let mut cuentas = [0; 9];
        let mut ps: Vec<Parrafo> = vec![];
        for (k, p) in tx.todos("p").enumerate() {
            if self.m.letras == 0 {
                break;
            }
            let mut q = self.parrafo(p, h, &mut cuentas, escala, if libre { 1e5 } else { wc });
            q.par = k;
            self.m.letras = self.m.letras.saturating_sub(1 + q.piezas.len());
            ps.push(q);
        }
        // Line by line: height and what comes before.
        let alto_de = |p: &Parrafo, l: &Linea| match p.inter {
            Ok(k) => (l.asc + l.desc) * k,
            Err(v) => v,
        };
        let mut total = 0.;
        let mut filas: Vec<(usize, usize, f32, f32)> = vec![];
        for (i, p) in ps.iter().enumerate() {
            for (j, l) in p.lineas.iter().enumerate() {
                let antes = if j == 0 && i > 0 { p.antes + ps[i - 1].despues } else { 0. };
                let al = alto_de(p, l);
                filas.push((i, j, antes, al));
                total += antes + al;
            }
        }
        if !pinta {
            return if giro == 0. { total + mt + mb } else { 0. };
        }
        let ancla = match cuerpo("anchor") {
            Some("ctr") => 0.5,
            Some("b") => 1.,
            _ => 0.,
        };
        let mas = ps.iter().flat_map(|p| p.lineas.iter().map(|l| l.ancho + p.izq)).fold(0f32, f32::max);
        // Centred in its box even if the text is not.
        let dx = if si(cuerpo("anchorCtr")) && mas < w { (w - mas) / 2. } else { 0. };
        let mut d = Lote::default();
        d.pars.extend(ps.iter_mut().filter_map(|p| p.info.take()));
        let y0 = y + if cols == 1 { (a - total) * if total > a && ancla == 0.5 { 0.5 } else if total > a { 0. } else { ancla } } else { 0. };
        let (mut yy, mut col) = (y0, 0);
        for (k, (i, j, antes, al)) in filas.into_iter().enumerate() {
            yy += antes;
            if cols > 1 && col + 1 < cols && yy + al > y + a + 0.5 {
                col += 1;
                yy = y;
            }
            let (p, l) = (&ps[i], &p_linea(&ps, i, j));
            let xc = x + dx + (wc + hueco) * col as f32;
            p.pintar(l, (j == 0, k, self.m.editar), xc, wc, yy, al, &mut self.m.fuentes, &mut d);
            if j + 1 == p.lineas.len() {
                if let Some(t) = d.textos.last_mut() {
                    t.tras = Tras::Parrafo;
                }
            }
            yy += al;
        }
        if giro != 0. {
            d.girar(cx, cy, giro);
        }
        o.meter(d);
        total + mt + mb
    }
}
fn ini_x(l: &Linea) -> f32 {
    l.piezas.first().map_or(0., |q| q.0)
}
fn p_linea(v: &[Parrafo], i: usize, j: usize) -> &Linea {
    &v[i].lineas[j]
}
fn porcentaje_signo(s: &str) -> Option<f32> {
    match s.strip_prefix('-') {
        Some(s) => porcentaje(s).map(|v| -v),
        None => porcentaje(s),
    }
}

fn trocear(s: &str, k: usize, l: &Letra, ancho: f32, f: &mut Fuentes, o: &mut Vec<Pieza>) {
    let mut pon = |t: &str, corta: bool, f: &mut Fuentes| {
        let a = f.ancho(&l.cara, t) * l.tam;
        let u = t.trim_end_matches(' ');
        let util = if u.len() < t.len() { f.ancho(&l.cara, u) * l.tam } else { a };
        o.push(Pieza::Pal { letra: k, texto: t.into(), util, ancho: a, corta, ini: 0, fin: 0 });
    };
    let oriental = |c: char| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF);
    for pal in s.split_inclusive([' ', '-', '\u{200b}']) {
        let corta = pal.ends_with([' ', '-', '\u{200b}']);
        let mut ini = 0;
        // Longer than a line, or written without spaces: broken by letters.
        let larga = pal.len() > 12 && (pal.len() > 2000 || f.ancho(&l.cara, pal.trim_end()) * l.tam > ancho);
        // Not measured yet, or what it takes up to here.
        let mut acum: Option<f32> = None;
        for (i, c) in pal.char_indices() {
            if i > ini && (oriental(c) || larga) {
                if larga {
                    acum = Some(match acum {
                        None => f.ancho(&l.cara, &pal[ini..i]) * l.tam,
                        Some(a) => a + f.ancho(&l.cara, c.encode_utf8(&mut [0; 4])) * l.tam,
                    });
                }
                // What takes no space (thousands of accents in a row) is broken too.
                if !larga || acum.unwrap_or(0.) + l.tam > ancho || i - ini > 2000 {
                    pon(&pal[ini..i], true, f);
                    (ini, acum) = (i, None);
                }
            }
        }
        pon(&pal[ini..], corta, f);
    }
}

impl Parrafo {
    fn repartir(&mut self, ancho: f32, tabs: &[f32], tab: f32) {
        let v = self.vineta.as_ref().map_or(0., |(l, f)| f.ancho * l.tam + l.tam * 0.25);
        // With a bullet the text starts at the margin; if it does not fit, after the bullet.
        let primera = if self.vineta.is_some() { (self.izq + self.sangria + v).max(if self.sangria < 0. { self.izq } else { 0. }) } else { self.izq + self.sangria };
        let mut l = Linea::default();
        let mut x = primera.max(0.);
        let izq = self.izq.max(0.);
        let mut vacia = true;
        for (i, p) in self.piezas.iter().enumerate() {
            match p {
                Pieza::Salto => {
                    (l.ancho, l.fin) = (x - izq, true);
                    self.lineas.push(std::mem::take(&mut l));
                    (x, vacia) = (izq, true);
                }
                Pieza::Tab => {
                    let a = tabs.iter().copied().find(|t| *t > x + 0.5).unwrap_or(((x + 0.5) / tab).floor() * tab + tab);
                    l.piezas.push((x, i, a - x));
                    x = a;
                }
                Pieza::Pal { util, ancho: w, .. } => {
                    if x + util > ancho + 0.1 && !vacia {
                        // Go back from the last place where it can be broken.
                        let corte = l.piezas.iter().rposition(|q| matches!(self.piezas[q.1], Pieza::Pal { corta: true, .. } | Pieza::Tab));
                        let cola = corte.map_or(vec![], |c| l.piezas.split_off(c + 1));
                        self.lineas.push(std::mem::take(&mut l));
                        x = izq;
                        for (_, j, w) in cola {
                            l.piezas.push((x, j, w));
                            x += w;
                        }
                    }
                    l.piezas.push((x, i, *w));
                    x += w;
                    vacia = false;
                }
            }
        }
        l.fin = true;
        self.lineas.push(l);
        for l in &mut self.lineas {
            l.ancho = l.piezas.last().map_or(0., |q| q.0 + if let Pieza::Pal { util, .. } = &self.piezas[q.1] { *util } else { q.2 });
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn pintar(&self, l: &Linea, (primera, nl, editar): (bool, usize, bool), x: f32, w: f32, y: f32, al: f32, f: &mut Fuentes, o: &mut Lote) {
        let base = y + al - l.desc * self.inter.map_or(1., |k| if k < 1. { k } else { 1. });
        let ini = l.piezas.first().map_or(0., |q| q.0);
        let sobra = w - l.ancho;
        let dx = x + match self.alin {
            // Centred counts the left margin.
            1 => sobra / 2.,
            2 => sobra,
            _ => 0.,
        };
        if let (true, Some((b, forma))) = (primera, &self.vineta) {
            let bx = dx + (self.izq + self.sangria).max(0.).min(ini);
            o.ord.push(Orden::Texto { x: bx, y: base, tam: b.tam, color: b.color, forma: forma.clone(), giro: 0. });
            // Copied with the text, but without getting in the way when searching.
            o.textos.push(TextoPag { x: bx, y, w: forma.ancho * b.tam, h: al, tam: b.tam, forma: forma.clone(), tras: Tras::Tab, sale: Default::default() });
        }
        if editar && !l.piezas.iter().any(|q| matches!(self.piezas[q.1], Pieza::Pal { .. })) {
            // Empty line: the cursor must be able to be here too.
            let e = self.letras.first().or(self.vacia.as_ref());
            let (tam, info) = e.map_or((18., Default::default()), |e| (e.tam, e.info()));
            let cara = e.map_or_else(|| f.buscar("Carlito", false, false), |e| e.cara.clone());
            let ini = self.piezas.iter().filter_map(|p| if let Pieza::Pal { fin, .. } = p { Some(*fin) } else { None }).next_back().unwrap_or(0);
            let ini = if l.fin && ini == 0 { self.logico.len() } else { ini };
            let px = dx + if l.piezas.is_empty() && self.alin == 0 { (self.izq + if primera { self.sangria } else { 0. }).max(0.) } else { ini_x(l) };
            o.hitos.push(Hito { par: self.par, ini, fin: ini, linea: nl, x: px, y, h: al, tam, forma: f.formar(&cara, ""), log: String::new(), letra: info });
        }
        let huecos = l.piezas.iter().rev().skip(1).filter(|q| matches!(&self.piezas[q.1], Pieza::Pal { texto, .. } if texto.ends_with(' '))).count();
        let estira = if self.alin == 3 && !l.fin && huecos > 0 && sobra > 0. { sobra / huecos as f32 } else { 0. };
        let mut mas = 0.;
        let mut i = 0;
        while i < l.piezas.len() {
            let (px, k, w0) = l.piezas[i];
            i += 1;
            let Pieza::Pal { letra, texto, .. } = &self.piezas[k] else {
                if let Some(t) = o.textos.last_mut() {
                    t.tras = Tras::Tab;
                }
                continue;
            };
            let (mut t, mut an) = (texto.clone(), w0);
            let Pieza::Pal { ini, mut fin, .. } = self.piezas[k] else { continue };
            // Consecutive text of the same run is drawn at once.
            while estira == 0. && i < l.piezas.len() {
                match &self.piezas[l.piezas[i].1] {
                    Pieza::Pal { letra: q, texto, fin: f2, .. } if q == letra => {
                        t.push_str(texto);
                        an += l.piezas[i].2;
                        fin = *f2;
                        i += 1;
                    }
                    _ => break,
                }
            }
            let e = &self.letras[*letra];
            let px = dx + px + mas;
            if estira > 0. && t.ends_with(' ') {
                mas += estira;
            }
            let forma = f.formar(&e.cara, &t);
            let visible = if i == l.piezas.len() { forma.x_de(t.trim_end_matches(' ').len()) * e.tam } else { an };
            if let Some(c) = e.fondo {
                o.ord.push(Orden::Rect { x: px, y, w: an, h: al, color: c });
            }
            let yb = base - e.sube;
            o.ord.push(Orden::Texto { x: px, y: yb, tam: e.tam, color: e.color, forma: forma.clone(), giro: 0. });
            let g = (e.tam / 16.).max(0.5);
            for yr in [e.subrayado.then_some(base + e.tam * 0.12), e.tachado.then_some(yb - e.tam * 0.27)].into_iter().flatten() {
                o.ord.push(Orden::Linea { x0: px, y0: yr, x1: px + visible, y1: yr, grosor: g, color: e.color, patron: Patron::Continuo });
            }
            if let Some(u) = &e.enlace {
                o.enlaces.push(EnlacePag { caja: [px, y, an, al], destino: u.clone() });
            }
            if editar {
                let log = self.logico.get(ini..fin).unwrap_or("").to_string();
                o.hitos.push(Hito { par: self.par, ini, fin, linea: nl, x: px, y, h: al, tam: e.tam, forma: forma.clone(), log, letra: e.info() });
            }
            o.textos.push(TextoPag { x: px, y, w: an, h: al, tam: e.tam, forma, tras: Tras::Nada, sale: Default::default() });
        }
    }
}
