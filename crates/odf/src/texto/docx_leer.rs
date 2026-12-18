//! DOCX to the neutral model.
use super::dom::{self, E, H};
use super::modelo::*;
use super::odt_leer::extension;
use ooxml::{Paquete, Relaciones};
use std::collections::HashMap;

fn tw(s: &str) -> Option<f32> {
    s.trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (v / 20.).clamp(-1e5, 1e5))
}
fn emu(s: &str) -> Option<f32> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v / 12700.).clamp(-1e5, 1e5) as f32)
}
fn activo(e: &E) -> bool {
    !matches!(e.atr("w:val"), Some("0" | "false" | "off" | "none"))
}
fn val<'a>(e: &'a E, n: &str) -> Option<&'a str> {
    e.hijo(n).and_then(|x| x.atr("w:val"))
}

struct Campo_ {
    instr: String,
    resultado: bool,
    desde: usize,
    tipo: Option<Campo>,
    enlace: bool,
}

struct L {
    doc: Doc,
    q: Paquete,
    rels: Relaciones,
    tabla_estilos: HashMap<String, [Option<Option<Borde>>; 6]>,
    abstractos: HashMap<String, usize>,
    /// numId → list, changed start values and whether it has its own numbering.
    nums: HashMap<String, (usize, Vec<(u8, u32)>)>,
    inst_num: HashMap<String, u32>,
    inst_abs: HashMap<usize, u32>,
    empezadas: std::collections::HashSet<u32>,
    sig_inst: u32,
    notas: HashMap<String, E>,
    finales: HashMap<String, E>,
    rels_notas: Relaciones,
    rels_finales: Relaciones,
    comentarios: HashMap<String, usize>,
    coment_abiertos: std::collections::HashSet<String>,
    marcas: HashMap<String, String>,
    medios: HashMap<String, usize>,
    fuentes_tema: (Option<String>, Option<String>),
    campos: Vec<Campo_>,
    sig_cambio: usize,
    cabeceras: HashMap<String, Vec<Bloque>>,
    estilo_defecto: Option<String>,
    ancho_util: f32,
    pares: bool,
}

pub fn leer(b: &[u8]) -> Result<Doc, String> {
    let mut q = Paquete::de_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    let parte = q.principal().map_err(|e| e.to_string())?;
    let raiz = dom::leer(&q.parte(&parte).map_err(|e| e.to_string())?)?;
    let cuerpo = raiz.hijo("w:body").filter(|_| raiz.n == "w:document").ok_or("No es un documento de Word.")?;
    let rels = q.relaciones(&parte);
    let mut l = L {
        doc: Doc::default(),
        q,
        rels,
        tabla_estilos: HashMap::new(),
        abstractos: HashMap::new(),
        nums: HashMap::new(),
        inst_num: HashMap::new(),
        inst_abs: HashMap::new(),
        empezadas: Default::default(),
        sig_inst: 1,
        notas: HashMap::new(),
        finales: HashMap::new(),
        rels_notas: HashMap::new(),
        rels_finales: HashMap::new(),
        comentarios: HashMap::new(),
        coment_abiertos: Default::default(),
        marcas: HashMap::new(),
        medios: HashMap::new(),
        fuentes_tema: (None, None),
        campos: vec![],
        sig_cambio: 1,
        cabeceras: HashMap::new(),
        estilo_defecto: None,
        ancho_util: 451.,
        pares: false,
    };
    l.preparar();
    if let Some(s) = cuerpo.hijo("w:sectPr") {
        let p = l.pagina_basica(s);
        l.ancho_util = (p.ancho - p.margen[1] - p.margen[3]).max(72.);
    }
    let mut bloques = vec![];
    let mut cabs: [Option<String>; 6] = Default::default();
    for c in cuerpo.elems() {
        l.en_cuerpo(c, &mut bloques, &mut cabs);
    }
    let fin = cuerpo.hijo("w:sectPr");
    let s = l.seccion(fin, std::mem::take(&mut bloques), &mut cabs);
    l.doc.secciones.push(s);
    for s in &mut l.doc.secciones {
        super::typography::join_drop_caps(&mut s.bloques);
    }
    Ok(l.doc)
}

impl L {
    fn xml(&mut self, n: &str) -> Option<E> {
        let b = self.q.parte(n).ok()?;
        dom::leer(&b).ok()
    }
    fn de_tipo(&self, t: &str) -> Option<String> {
        self.rels.values().find(|r| r.tipo == t && !r.externa).map(|r| r.destino.clone())
    }

    fn preparar(&mut self) {
        if let Some(t) = self.de_tipo("theme").and_then(|p| self.xml(&p)) {
            let f = |k: &str| t.buscar(k).and_then(|x| x.hijo("a:latin")).and_then(|x| x.atr("typeface")).map(String::from);
            self.fuentes_tema = (f("a:majorFont"), f("a:minorFont"));
        }
        if let Some(s) = self.de_tipo("settings").and_then(|p| self.xml(&p)) {
            self.pares = s.hijo("w:evenAndOddHeaders").is_some_and(activo);
            self.doc.tab_defecto = val(&s, "w:defaultTabStop").and_then(tw);
            super::typography::docx_settings(&s, &mut self.doc);
        }
        if let Some(n) = self.de_tipo("numbering").and_then(|p| self.xml(&p)) {
            self.numeracion(&n);
        }
        if let Some(s) = self.de_tipo("styles").and_then(|p| self.xml(&p)) {
            self.estilos(&s);
        }
        for (t, finales) in [("footnotes", false), ("endnotes", true)] {
            let Some(p) = self.de_tipo(t) else { continue };
            let r = self.q.relaciones(&p);
            let Some(x) = self.xml(&p) else { continue };
            let mut m = HashMap::new();
            for n in x.h.into_iter().filter_map(|h| if let H::E(e) = h { Some(e) } else { None }) {
                if n.atr("w:type").is_some_and(|t| t != "normal") {
                    continue;
                }
                if let Some(id) = n.atr("w:id") {
                    m.insert(id.to_string(), n);
                }
            }
            if finales {
                (self.finales, self.rels_finales) = (m, r);
            } else {
                (self.notas, self.rels_notas) = (m, r);
            }
        }
        if let Some(p) = self.de_tipo("comments") {
            let r = self.q.relaciones(&p);
            if let Some(x) = self.xml(&p) {
                let guardadas = std::mem::replace(&mut self.rels, r);
                for c in x.hijos("w:comment") {
                    let k = Comentario {
                        autor: c.atr("w:author").unwrap_or("").into(),
                        iniciales: c.atr("w:initials").unwrap_or("").into(),
                        fecha: c.atr("w:date").unwrap_or("").trim_end_matches('Z').into(),
                        bloques: vec![],
                    };
                    self.doc.comentarios.push(k);
                    let i = self.doc.comentarios.len() - 1;
                    let b = self.bloques(c);
                    self.doc.comentarios[i].bloques = b;
                    self.comentarios.insert(c.atr("w:id").unwrap_or("").to_string(), i);
                }
                self.rels = guardadas;
            }
        }
        let core = self.q.relaciones("").values().find(|r| r.tipo == "core-properties").map(|r| r.destino.clone());
        if let Some(c) = core.and_then(|p| self.xml(&p)) {
            self.doc.titulo = c.hijo("dc:title").map(|t| t.texto()).filter(|t| !t.is_empty());
            self.doc.autor = c.hijo("dc:creator").map(|t| t.texto()).filter(|t| !t.is_empty());
        }
    }

    // ---------- Styles ----------

    fn estilos(&mut self, s: &E) {
        if let Some(d) = s.hijo("w:docDefaults") {
            if let Some(r) = d.ruta(&["w:rPrDefault", "w:rPr"]) {
                self.doc.defecto_c = self.pc_de(r).1;
            }
            if let Some(p) = d.ruta(&["w:pPrDefault", "w:pPr"]) {
                self.doc.defecto_p = pp_de(p);
            }
        }
        if self.doc.defecto_c.tam.is_none() {
            self.doc.defecto_c.tam = Some(10.);
        }
        for e in s.hijos("w:style") {
            let Some(id) = e.atr("w:styleId") else { continue };
            let tipo = match e.atr("w:type") {
                Some("paragraph") => TipoEstilo::Parrafo,
                Some("character") => TipoEstilo::Caracter,
                Some("table") => {
                    if let Some(b) = e.ruta(&["w:tblPr", "w:tblBorders"]) {
                        self.tabla_estilos.insert(id.to_string(), bordes_tabla(b));
                    }
                    continue;
                }
                _ => continue,
            };
            if tipo == TipoEstilo::Parrafo && e.atr("w:default").is_some_and(|d| d == "1" || d == "true") {
                self.estilo_defecto = Some(id.to_string());
            }
            let pp = e.hijo("w:pPr").map(pp_de).unwrap_or_default();
            let lista = e.ruta(&["w:pPr", "w:numPr"]).and_then(|n| {
                let num = val(n, "w:numId")?;
                let (l, _) = self.nums.get(num)?;
                Some((*l, val(n, "w:ilvl").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(8)))
            });
            let pc = e.hijo("w:rPr").map(|r| self.pc_de(r).1).unwrap_or_default();
            self.doc.estilos.push(Estilo {
                id: id.to_string(),
                nombre: val(e, "w:name").unwrap_or(id).to_string(),
                tipo,
                padre: val(e, "w:basedOn").map(String::from),
                siguiente: val(e, "w:next").map(String::from),
                pp,
                pc,
                lista,
            });
        }
    }

    fn fuente(&self, r: &E, k: &str, tema: &str) -> Option<String> {
        if let Some(t) = r.atr(tema) {
            return if t.starts_with("major") { self.fuentes_tema.0.clone() } else { self.fuentes_tema.1.clone() };
        }
        r.atr(k).map(String::from)
    }
    fn pc_de(&self, r: &E) -> (Option<String>, PropC) {
        let mut c = PropC::default();
        let mut estilo = None;
        for x in r.elems() {
            match x.n.as_str() {
                "w:rStyle" => estilo = x.atr("w:val").map(String::from),
                "w:rFonts" => {
                    c.fuente = self.fuente(x, "w:ascii", "w:asciiTheme").or_else(|| self.fuente(x, "w:hAnsi", "w:hAnsiTheme"));
                    c.fuente_asia = self.fuente(x, "w:eastAsia", "w:eastAsiaTheme");
                    c.fuente_cs = self.fuente(x, "w:cs", "w:cstheme");
                }
                "w:b" => c.negrita = Some(activo(x)),
                "w:i" => c.cursiva = Some(activo(x)),
                "w:caps" => c.mayusculas = Some(activo(x)),
                "w:smallCaps" => c.versalitas = Some(activo(x)),
                "w:strike" => c.tachado = Some(activo(x) as u8),
                "w:dstrike" if activo(x) => c.tachado = Some(2),
                "w:vanish" => c.oculto = Some(activo(x)),
                "w:outline" => c.contorno = Some(activo(x)),
                "w:shadow" => c.sombra = Some(activo(x)),
                "w:color" => c.color = x.atr("w:val").map(|v| if v == "auto" { "auto".into() } else { v.to_ascii_uppercase() }).filter(|v| v == "auto" || v.len() == 6),
                "w:sz" => c.tam = x.atr("w:val").and_then(|v| v.parse::<f32>().ok()).map(|v| (v / 2.).clamp(1., 1638.)),
                "w:highlight" => {
                    c.resaltado = match x.atr("w:val") {
                        Some("none") => Some("transparent".into()),
                        Some(n) => super::docx_escribir::resalte_por_nombre(n).map(String::from),
                        None => None,
                    }
                }
                "w:shd" if c.resaltado.is_none() => c.resaltado = x.atr("w:fill").filter(|f| f.len() == 6 && *f != "auto").map(|f| f.to_ascii_uppercase()),
                "w:u" => {
                    c.subrayado = Some(match x.atr("w:val").unwrap_or("single") {
                        "none" => Sub::No,
                        "double" => Sub::Doble,
                        "thick" => Sub::Grueso,
                        "dotted" | "dottedHeavy" => Sub::Puntos,
                        "dash" | "dashLong" | "dotDash" | "dotDotDash" | "dashedHeavy" | "dashLongHeavy" => Sub::Rayas,
                        "wave" | "wavyHeavy" | "wavyDouble" => Sub::Onda,
                        "words" => Sub::Palabras,
                        _ => Sub::Simple,
                    })
                }
                "w:vertAlign" => {
                    c.vertical = Some(match x.atr("w:val") {
                        Some("superscript") => Vert::Super,
                        Some("subscript") => Vert::Sub,
                        _ => Vert::Normal,
                    })
                }
                "w:spacing" => c.espaciado = x.atr("w:val").and_then(tw),
                "w:w" => c.escala = x.atr("w:val").and_then(|v| v.parse::<u16>().ok()).map(|v| v.clamp(1, 600)),
                "w:lang" => c.idioma = x.atr("w:val").map(String::from),
                _ => {}
            }
        }
        (estilo, c)
    }

    // ---------- Numbering ----------

    fn numeracion(&mut self, n: &E) {
        for a in n.hijos("w:abstractNum") {
            let Some(id) = a.atr("w:abstractNumId") else { continue };
            let mut niveles = vec![];
            for k in 0..9u8 {
                let lv = a.hijos("w:lvl").find(|x| x.atr("w:ilvl").and_then(|v| v.parse::<u8>().ok()) == Some(k));
                let mut v = Nivel { texto: format!("%{}.", k + 1), izq: 36. * (k + 1) as f32, ..Default::default() };
                if let Some(lv) = lv {
                    v.inicio = val(lv, "w:start").and_then(|s| s.parse().ok()).unwrap_or(1);
                    v.formato = match val(lv, "w:numFmt").unwrap_or("decimal") {
                        "bullet" => FormatoNum::Vineta,
                        "decimalZero" => FormatoNum::CeroDecimal,
                        "lowerLetter" => FormatoNum::LetraMin,
                        "upperLetter" => FormatoNum::LetraMay,
                        "lowerRoman" => FormatoNum::RomanoMin,
                        "upperRoman" => FormatoNum::RomanoMay,
                        "none" => FormatoNum::Ninguno,
                        _ => FormatoNum::Decimal,
                    };
                    v.texto = val(lv, "w:lvlText").unwrap_or("").to_string();
                    if v.formato == FormatoNum::Vineta {
                        v.texto = vineta(&v.texto);
                    }
                    v.sigue = match val(lv, "w:suff") {
                        Some("space") => Sigue::Espacio,
                        Some("nothing") => Sigue::Nada,
                        _ => Sigue::Tab,
                    };
                    v.alin = match val(lv, "w:lvlJc") {
                        Some("center") => Alin::Centro,
                        Some("right" | "end") => Alin::Der,
                        _ => Alin::Izq,
                    };
                    if let Some(p) = lv.hijo("w:pPr") {
                        let pp = pp_de(p);
                        v.izq = pp.izq.unwrap_or(0.);
                        v.sangria = -pp.primera.unwrap_or(0.);
                        v.tab = p.ruta(&["w:tabs"]).and_then(|t| t.hijos("w:tab").find(|x| x.atr("w:val") == Some("num"))).and_then(|t| t.atr("w:pos")).and_then(tw);
                    }
                    if let Some(r) = lv.hijo("w:rPr") {
                        v.pc = self.pc_de(r).1;
                        if v.formato == FormatoNum::Vineta {
                            v.pc.fuente = None;
                        }
                    }
                }
                niveles.push(v);
            }
            self.doc.listas.push(Lista { nombre: None, niveles });
            self.abstractos.insert(id.to_string(), self.doc.listas.len() - 1);
        }
        for x in n.hijos("w:num") {
            let (Some(id), Some(a)) = (x.atr("w:numId"), val(x, "w:abstractNumId")) else { continue };
            let Some(l) = self.abstractos.get(a).copied() else { continue };
            let cambios = x
                .hijos("w:lvlOverride")
                .filter_map(|o| Some((o.atr("w:ilvl")?.parse::<u8>().ok()?, val(o, "w:startOverride")?.parse::<u32>().ok()?)))
                .collect();
            self.nums.insert(id.to_string(), (l, cambios));
        }
    }

    fn en_lista(&mut self, num: &str, nivel: u8) -> Option<EnLista> {
        let (lista, cambios) = self.nums.get(num)?.clone();
        // Numbers with the same abstract format continue the count, unless they start over.
        let inst = if cambios.is_empty() {
            *self.inst_abs.entry(lista).or_insert_with(|| {
                self.sig_inst += 1;
                self.sig_inst
            })
        } else {
            *self.inst_num.entry(num.to_string()).or_insert_with(|| {
                self.sig_inst += 1;
                self.sig_inst
            })
        };
        let reinicio = if self.empezadas.insert(inst) {
            cambios.iter().find(|c| c.0 == nivel).map(|c| c.1).filter(|v| Some(*v) != self.doc.listas[lista].niveles.get(nivel as usize).map(|n| n.inicio))
        } else {
            None
        };
        Some(EnLista { lista, instancia: inst, nivel: nivel.min(8), reinicio, sin_numero: false })
    }

    // ---------- Sections ----------

    fn pagina_basica(&self, s: &E) -> Pagina {
        let mut p = Pagina::default();
        if let Some(g) = s.hijo("w:pgSz") {
            p.ancho = g.atr("w:w").and_then(tw).unwrap_or(612.).clamp(36., 5000.);
            p.alto = g.atr("w:h").and_then(tw).unwrap_or(792.).clamp(36., 5000.);
            p.horizontal = g.atr("w:orient") == Some("landscape");
        }
        if let Some(m) = s.hijo("w:pgMar") {
            let v = |k: &str, d: f32| m.atr(k).and_then(tw).map(f32::abs).unwrap_or(d);
            p.margen = [v("w:top", 72.), v("w:right", 72.), v("w:bottom", 72.), v("w:left", 72.)];
            p.dist_cab = v("w:header", 36.);
            p.dist_pie = v("w:footer", 36.);
        }
        if let Some(c) = s.hijo("w:cols") {
            p.columnas = c.atr("w:num").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 16);
            p.espacio_col = c.atr("w:space").and_then(tw).unwrap_or(36.);
            p.linea_col = matches!(c.atr("w:sep"), Some("1" | "true" | "on"));
        }
        p.inicio_num = s.hijo("w:pgNumType").and_then(|n| n.atr("w:start")).and_then(|v| v.parse().ok());
        p.num_formato = s.hijo("w:pgNumType").and_then(|n| n.atr("w:fmt")).filter(|f| super::odt_escribir::formato_odf(f).is_some() && *f != "decimal").map(String::from);
        if let Some(b) = s.hijo("w:pgBorders") {
            let v = bordes_tabla(b);
            let desde_pagina = b.atr("w:offsetFrom") == Some("page");
            // Top, bottom, left, right, and the margin on that side.
            for (k, m) in [(0, p.margen[0]), (1, p.margen[2]), (2, p.margen[3]), (3, p.margen[1])] {
                if let Some(Some(mut l)) = v[k].clone() {
                    if desde_pagina {
                        l.espacio = (m - l.espacio - l.ancho).max(0.);
                    }
                    p.bordes[k] = Some(l);
                }
            }
        }
        p
    }

    fn cabecera(&mut self, rid: &Option<String>) -> Option<Vec<Bloque>> {
        let r = self.rels.get(rid.as_deref()?)?.destino.clone();
        if let Some(b) = self.cabeceras.get(&r) {
            return Some(b.clone());
        }
        let x = self.xml(&r)?;
        let nuevas = self.q.relaciones(&r);
        let guardadas = std::mem::replace(&mut self.rels, nuevas);
        let b = self.bloques(&x);
        self.rels = guardadas;
        self.cabeceras.insert(r, b.clone());
        Some(b)
    }

    fn seccion(&mut self, s: Option<&E>, bloques: Vec<Bloque>, cabs: &mut [Option<String>; 6]) -> Seccion {
        let Some(s) = s else { return Seccion { pagina: Pagina::default(), continua: false, bloques } };
        let mut p = self.pagina_basica(s);
        super::typography::docx_section(s, &mut p, &mut self.doc);
        if val(s, "w:vAlign").is_some_and(|v| v != "top") {
            self.doc.avisar("La alineación vertical de la página no se guarda en ODT.");
        }
        // Whatever is not specified is inherited from the previous section.
        for x in s.elems() {
            let pie = x.es("w:footerReference");
            if !pie && !x.es("w:headerReference") {
                continue;
            }
            let k = match x.atr("w:type") {
                Some("first") => 1,
                Some("even") => 2,
                _ => 0,
            } + if pie { 3 } else { 0 };
            cabs[k] = x.atr("r:id").map(String::from);
        }
        let primera = s.hijo("w:titlePg").is_some_and(activo);
        let pares = self.pares;
        for pie in [false, true] {
            let o = if pie { 3 } else { 0 };
            let normal = self.cabecera(&cabs[o].clone());
            let c = Cabeceras {
                primera: if primera { Some(self.cabecera(&cabs[o + 1].clone()).unwrap_or_default()) } else { None },
                pares: if pares { Some(self.cabecera(&cabs[o + 2].clone()).unwrap_or_default()) } else { None },
                normal,
            };
            if pie {
                p.pie = c;
            } else {
                p.cab = c;
            }
        }
        let continua = val(s, "w:type") == Some("continuous");
        Seccion { pagina: p, continua, bloques }
    }

    // ---------- Body ----------

    fn en_cuerpo(&mut self, c: &E, bloques: &mut Vec<Bloque>, cabs: &mut [Option<String>; 6]) {
        match c.n.as_str() {
            "w:p" => {
                let p = self.parrafo(c);
                let s = c.ruta(&["w:pPr", "w:sectPr"]);
                // Word needs a paragraph to close the section after a table; that one is not visible.
                let solo_cierre = s.is_some() && p.ins.is_empty() && matches!(bloques.last(), Some(Bloque::T(_)));
                if !solo_cierre {
                    bloques.push(Bloque::P(p));
                }
                if let Some(s) = s {
                    let s = self.seccion(Some(s), std::mem::take(bloques), cabs);
                    self.doc.secciones.push(s);
                }
            }
            "w:sdt" | "w:customXml" => {
                if let Some(x) = c.hijo("w:sdtContent").or(if c.es("w:customXml") { Some(c) } else { None }) {
                    for y in x.elems() {
                        self.en_cuerpo(y, bloques, cabs);
                    }
                }
            }
            _ => bloques.extend(self.bloque(c)),
        }
    }

    fn bloques(&mut self, e: &E) -> Vec<Bloque> {
        let mut v = vec![];
        for c in e.elems() {
            v.extend(self.bloque(c));
        }
        v
    }
    fn bloque(&mut self, c: &E) -> Vec<Bloque> {
        match c.n.as_str() {
            "w:p" => vec![Bloque::P(self.parrafo(c))],
            "w:tbl" => vec![Bloque::T(self.tabla(c))],
            "w:sdt" => c.hijo("w:sdtContent").map(|x| self.bloques(x)).unwrap_or_default(),
            "w:customXml" => self.bloques(c),
            "w:altChunk" => {
                self.doc.avisar("Hay contenido incrustado de otro formato que no se ve.");
                vec![]
            }
            _ => vec![],
        }
    }

    fn parrafo(&mut self, p: &E) -> Parrafo {
        let mut r = Parrafo::default();
        if let Some(pr) = p.hijo("w:pPr") {
            r.estilo = val(pr, "w:pStyle").map(String::from);
            r.pp = pp_de(pr);
            if let Some(n) = pr.hijo("w:numPr") {
                let nivel = val(n, "w:ilvl").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0).min(8);
                if let Some(num) = val(n, "w:numId").filter(|n| *n != "0") {
                    r.lista = self.en_lista(num, nivel);
                }
            } else if let Some((l, nivel)) = r.estilo.as_deref().and_then(|s| self.doc.estilo(s)).and_then(|s| s.lista) {
                // Numbering set by the style: it is left in the style.
                let _ = (l, nivel);
            }
            if let Some(m) = pr.hijo("w:rPr") {
                r.pc = self.pc_de(m).1;
            }
        }
        if r.estilo.is_none() {
            r.estilo = self.estilo_defecto.clone();
        }
        let mut ins = vec![];
        self.en_linea(p, &mut ins);
        r.ins = ins;
        r
    }

    fn en_linea(&mut self, e: &E, o: &mut Vec<Ins>) {
        for x in e.elems() {
            match x.n.as_str() {
                "w:pPr" | "w:proofErr" | "w:permStart" | "w:permEnd" | "w:rPr" => {}
                "w:r" => self.run(x, o),
                "w:hyperlink" => {
                    let d = x.atr("r:id").and_then(|id| self.rels.get(id)).map(|r| r.destino.clone()).or_else(|| x.atr("w:anchor").map(|a| format!("#{a}"))).unwrap_or_default();
                    o.push(Ins::EnlaceIni(d));
                    self.en_linea(x, o);
                    o.push(Ins::EnlaceFin);
                }
                "w:fldSimple" => {
                    let instr = x.atr("w:instr").unwrap_or("");
                    let mut v = vec![];
                    self.en_linea(x, &mut v);
                    match tipo_campo(instr) {
                        Some(c) => {
                            let pc = v.iter().find_map(|i| if let Ins::Texto { pc, .. } = i { Some(pc.clone()) } else { None }).unwrap_or_default();
                            o.push(Ins::Campo { campo: c, texto: textos(&v), pc });
                        }
                        None => o.extend(v),
                    }
                }
                "w:bookmarkStart" => {
                    let n = x.atr("w:name").unwrap_or("");
                    if n != "_GoBack" && !n.is_empty() {
                        self.marcas.insert(x.atr("w:id").unwrap_or("").to_string(), n.to_string());
                        o.push(Ins::MarcaIni(n.to_string()));
                    }
                }
                "w:bookmarkEnd" => {
                    if let Some(n) = x.atr("w:id").and_then(|i| self.marcas.remove(i)) {
                        o.push(Ins::MarcaFin(n));
                    }
                }
                "w:commentRangeStart" => {
                    if let Some(i) = x.atr("w:id").and_then(|i| self.comentarios.get(i)) {
                        o.push(Ins::ComentIni(*i));
                        self.coment_abiertos.insert(x.atr("w:id").unwrap_or("").to_string());
                    }
                }
                "w:commentRangeEnd" => {
                    let id = x.atr("w:id").unwrap_or("");
                    if self.coment_abiertos.remove(id) {
                        if let Some(i) = self.comentarios.get(id) {
                            o.push(Ins::ComentFin(*i));
                        }
                    }
                }
                "w:ins" | "w:moveTo" | "w:del" | "w:moveFrom" => {
                    let tipo = if x.es("w:ins") || x.es("w:moveTo") { TipoCambio::Insercion } else { TipoCambio::Borrado };
                    let id = self.sig_cambio;
                    self.sig_cambio += 1;
                    o.push(Ins::CambioIni { id, tipo, autor: x.atr("w:author").unwrap_or("").into(), fecha: x.atr("w:date").unwrap_or("").trim_end_matches('Z').into() });
                    self.en_linea(x, o);
                    o.push(Ins::CambioFin(id));
                }
                "w:smartTag" | "w:customXml" | "w:dir" | "w:bdo" => self.en_linea(x, o),
                "w:sdt" => {
                    if let Some(c) = x.hijo("w:sdtContent") {
                        self.en_linea(c, o);
                    }
                }
                "mc:AlternateContent" => {
                    if let Some(c) = elegir(x) {
                        self.en_linea(c, o);
                    }
                }
                "m:oMath" | "m:oMathPara" if super::formulas::de_omml(x, o) => {}
                "m:oMath" | "m:oMathPara" => {
                    self.doc.avisar("Las ecuaciones se convierten en texto sencillo.");
                    let mut t = String::new();
                    x.elems().for_each(|y| texto_m(y, &mut t));
                    if !t.is_empty() {
                        poner_texto(o, t, None, PropC::default());
                    }
                }
                _ => {}
            }
        }
    }

    fn run(&mut self, r: &E, o: &mut Vec<Ins>) {
        let (estilo, pc) = r.hijo("w:rPr").map(|x| self.pc_de(x)).unwrap_or_default();
        for x in r.elems() {
            match x.n.as_str() {
                "w:t" | "w:delText" => {
                    if self.campos.last().is_some_and(|c| !c.resultado) {
                        continue;
                    }
                    let t: String = x.texto().chars().filter(|c| *c != '\r').collect();
                    // The result of a field starts separately: if it were glued to the text
                    // before it, that text would also be kept when the field is closed.
                    if self.campos.last().is_some_and(|c| c.resultado && c.desde == o.len()) && !t.is_empty() {
                        o.push(Ins::Texto { t: String::new(), estilo: estilo.clone(), pc: pc.clone() });
                    }
                    for (i, trozo) in t.split('\t').enumerate() {
                        if i > 0 {
                            o.push(Ins::Tab { pc: pc.clone() });
                        }
                        poner_texto(o, trozo.to_string(), estilo.clone(), pc.clone());
                    }
                }
                "w:tab" if !self.en_instr() => o.push(Ins::Tab { pc: pc.clone() }),
                "w:ptab" if !self.en_instr() => o.push(Ins::Tab { pc: pc.clone() }),
                "w:br" | "w:cr" if !self.en_instr() => o.push(Ins::Salto(match x.atr("w:type") {
                    Some("page") => Salto::Pagina,
                    Some("column") => Salto::Columna,
                    _ => Salto::Linea,
                })),
                "w:noBreakHyphen" => poner_texto(o, "\u{2011}".into(), estilo.clone(), pc.clone()),
                "w:softHyphen" => poner_texto(o, "\u{AD}".into(), estilo.clone(), pc.clone()),
                "w:sym" => {
                    let c = x.atr("w:char").and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32).map(|c| vineta(&c.to_string()));
                    if let Some(c) = c {
                        poner_texto(o, c, estilo.clone(), pc.clone());
                    }
                }
                "w:fldChar" => match x.atr("w:fldCharType") {
                    Some("begin") => self.campos.push(Campo_ { instr: String::new(), resultado: false, desde: o.len(), tipo: None, enlace: false }),
                    Some("separate") => {
                        if let Some(c) = self.campos.last_mut() {
                            c.resultado = true;
                            c.desde = o.len();
                            c.tipo = tipo_campo(&c.instr);
                            if c.tipo.is_none() {
                                if let Some(u) = enlace_campo(&c.instr) {
                                    c.enlace = true;
                                    o.push(Ins::EnlaceIni(u));
                                }
                            }
                        }
                    }
                    Some("end") => {
                        if let Some(c) = self.campos.pop() {
                            if c.enlace {
                                o.push(Ins::EnlaceFin);
                            } else if let Some(t) = c.tipo.clone().or_else(|| if c.resultado { None } else { tipo_campo(&c.instr) }) {
                                let desde = if c.resultado { c.desde.min(o.len()) } else { o.len() };
                                let v: Vec<Ins> = o.drain(desde..).collect();
                                let pc = v.iter().find_map(|i| if let Ins::Texto { pc, .. } = i { Some(pc.clone()) } else { None }).unwrap_or(pc.clone());
                                // Whatever is not result text stays.
                                let resto: Vec<Ins> = v.iter().filter(|i| !matches!(i, Ins::Texto { .. } | Ins::Tab { .. })).cloned().collect();
                                o.push(Ins::Campo { campo: t, texto: textos(&v), pc });
                                o.extend(resto);
                            }
                        }
                    }
                    _ => {}
                },
                "w:instrText" => {
                    if let Some(c) = self.campos.last_mut().filter(|c| !c.resultado) {
                        if c.instr.len() < 4096 {
                            c.instr.push_str(&x.texto());
                        }
                    }
                }
                "w:footnoteReference" | "w:endnoteReference" => {
                    let final_ = x.es("w:endnoteReference");
                    let id = x.atr("w:id").unwrap_or("");
                    let n = if final_ { self.finales.remove(id) } else { self.notas.remove(id) };
                    let Some(n) = n else { continue };
                    let nuevas = if final_ { self.rels_finales.clone() } else { self.rels_notas.clone() };
                    let guardadas = std::mem::replace(&mut self.rels, nuevas);
                    let campos = std::mem::take(&mut self.campos);
                    let mut cuerpo = self.bloques(&n);
                    self.campos = campos;
                    self.rels = guardadas;
                    // The note mark goes separately in ODF: drop the space that follows it.
                    if let Some(Bloque::P(p)) = cuerpo.first_mut() {
                        if matches!(p.ins.first(), Some(Ins::Tab { .. })) {
                            p.ins.remove(0);
                        }
                        if let Some(Ins::Texto { t, .. }) = p.ins.first_mut() {
                            if t.starts_with(' ') {
                                t.remove(0);
                            }
                        }
                        if matches!(p.ins.first(), Some(Ins::Texto { t, .. }) if t.is_empty()) {
                            p.ins.remove(0);
                        }
                    }
                    let mut pn = pc.clone();
                    pn.vertical = None;
                    o.push(Ins::Nota { final_, cuerpo, pc: pn });
                }
                "w:commentReference" => {
                    // Comment without a range: it goes at this point.
                    let id = x.atr("w:id").unwrap_or("");
                    if let Some(i) = self.comentarios.get(id).copied() {
                        if !o.iter().any(|y| matches!(y, Ins::ComentFin(k) if *k == i)) && !self.coment_abiertos.contains(id) {
                            let ya = o.iter().any(|y| matches!(y, Ins::ComentIni(k) if *k == i));
                            if !ya {
                                o.push(Ins::ComentIni(i));
                            }
                            o.push(Ins::ComentFin(i));
                        }
                    }
                }
                "w:drawing" => {
                    if let Some(i) = self.dibujo(x) {
                        o.push(i);
                    }
                }
                "w:pict" | "w:object" => {
                    if let Some(i) = self.vml(x) {
                        o.push(i);
                    }
                }
                "mc:AlternateContent" => {
                    if let Some(c) = elegir(x) {
                        let r2 = E { n: "w:r".into(), a: vec![], h: r.h.iter().filter(|h| matches!(h, H::E(e) if e.n == "w:rPr")).cloned().chain(c.h.iter().cloned()).collect() };
                        self.run(&r2, o);
                    }
                }
                _ => {}
            }
        }
    }
    fn en_instr(&self) -> bool {
        self.campos.last().is_some_and(|c| !c.resultado)
    }

    fn medio(&mut self, rid: &str) -> Option<usize> {
        let r = self.rels.get(rid)?;
        if r.externa {
            self.doc.avisar("Las imágenes enlazadas fuera del documento no se ven.");
            return None;
        }
        let d = r.destino.clone();
        if let Some(i) = self.medios.get(&d) {
            return Some(*i);
        }
        let b = self.q.parte(&d).ok()?;
        let ext = extension(&b).map(String::from).or_else(|| d.rsplit_once('.').map(|x| x.1.to_ascii_lowercase())).unwrap_or_else(|| "png".into());
        let n = self.doc.medios.len() + 1;
        self.doc.medios.push((format!("imagen{n}.{ext}"), b));
        self.medios.insert(d, n - 1);
        Some(n - 1)
    }

    fn dibujo(&mut self, d: &E) -> Option<Ins> {
        let marco = d.elems().find(|x| x.es("wp:inline") || x.es("wp:anchor"))?;
        let ext = marco.hijo("wp:extent");
        let ancho = ext.and_then(|e| e.atr("cx")).and_then(emu).unwrap_or(72.).clamp(1., 5000.);
        let alto = ext.and_then(|e| e.atr("cy")).and_then(emu).unwrap_or(72.).clamp(1., 5000.);
        let descr = marco.hijo("wp:docPr").and_then(|p| p.atr("descr")).unwrap_or("").to_string();
        let ancla = if marco.es("wp:anchor") {
            let pos = |k: &str| marco.hijo(k);
            let (ph, pv) = (pos("wp:positionH"), pos("wp:positionV"));
            let rel_h = match ph.and_then(|p| p.atr("relativeFrom")) {
                Some("page") | Some("leftMargin") | Some("rightMargin") | Some("insideMargin") | Some("outsideMargin") => RelH::Pagina,
                Some("margin") => RelH::Margen,
                Some("character") => RelH::Caracter,
                _ => RelH::Columna,
            };
            let rel_v = match pv.and_then(|p| p.atr("relativeFrom")) {
                Some("page") | Some("topMargin") | Some("bottomMargin") => RelV::Pagina,
                Some("margin") => RelV::Margen,
                Some("line") => RelV::Linea,
                _ => RelV::Parrafo,
            };
            let alin_h = ph.and_then(|p| p.hijo("wp:align")).map(|a| match a.texto().trim() {
                "center" => AlinH::Centro,
                "right" | "outside" => AlinH::Der,
                _ => AlinH::Izq,
            });
            let alin_v = pv.and_then(|p| p.hijo("wp:align")).map(|a| match a.texto().trim() {
                "center" => AlinV::Centro,
                "bottom" | "outside" => AlinV::Abajo,
                _ => AlinV::Arriba,
            });
            let x = ph.and_then(|p| p.hijo("wp:posOffset")).and_then(|o| emu(&o.texto())).unwrap_or(0.);
            let y = pv.and_then(|p| p.hijo("wp:posOffset")).and_then(|o| emu(&o.texto())).unwrap_or(0.);
            let detras = marco.atr("behindDoc").is_some_and(|v| v == "1" || v == "true");
            let ajuste = if marco.hijo("wp:wrapTopAndBottom").is_some() {
                Ajuste::ArribaAbajo
            } else if marco.hijo("wp:wrapSquare").is_some() || marco.hijo("wp:wrapTight").is_some() || marco.hijo("wp:wrapThrough").is_some() {
                Ajuste::Cuadrado
            } else if detras {
                Ajuste::Detras
            } else {
                Ajuste::Delante
            };
            let margen = ["distT", "distB", "distL", "distR"].iter().filter_map(|k| marco.atr(k).and_then(emu)).fold(0f32, f32::max);
            Some(Ancla { x, y, rel_h, rel_v, alin_h, alin_v, ajuste, margen })
        } else {
            None
        };
        let gd = marco.ruta(&["a:graphic", "a:graphicData"])?;
        if let Some(b) = gd.buscar("a:blip").filter(|_| gd.hijo("pic:pic").is_some()) {
            let rid = b.atr("r:embed")?;
            let medio = self.medio(rid)?;
            let washout = super::typography::dml_washout(b);
            return Some(Ins::Imagen(Imagen { medio, ancho, alto, ancla, descr, washout }));
        }
        if let Some(w) = gd.hijo("wps:wsp") {
            if let Some(t) = w.ruta(&["wps:txbx", "w:txbxContent"]) {
                let campos = std::mem::take(&mut self.campos);
                let bloques = self.bloques(t);
                self.campos = campos;
                let sp = w.hijo("wps:spPr");
                let fondo = sp.and_then(|s| s.hijo("a:solidFill")).and_then(|f| f.hijo("a:srgbClr")).and_then(|c| c.atr("val")).map(|v| v.to_ascii_uppercase());
                let borde = sp.and_then(|s| s.hijo("a:ln")).filter(|l| l.hijo("a:noFill").is_none() && l.hijo("a:solidFill").is_some()).map(|l| Borde {
                    ancho: l.atr("w").and_then(emu).unwrap_or(0.75),
                    estilo: EstiloBorde::Simple,
                    color: l.buscar("a:srgbClr").and_then(|c| c.atr("val")).unwrap_or("000000").to_ascii_uppercase(),
                    espacio: 0.,
                });
                return Some(Ins::Cuadro(Box::new(Cuadro { ancho, alto, ancla, fondo, borde, bloques })));
            }
            self.doc.avisar("Las formas de dibujo no se guardan en ODT.");
            return None;
        }
        if gd.buscar("c:chart").is_some() || gd.atr("uri").is_some_and(|u| u.contains("chart")) {
            self.doc.avisar("Los gráficos no se guardan en ODT.");
        } else if gd.atr("uri").is_some_and(|u| u.contains("diagram")) {
            self.doc.avisar("Los diagramas SmartArt no se guardan en ODT.");
        } else {
            self.doc.avisar("Las formas de dibujo no se guardan en ODT.");
        }
        None
    }

    fn vml(&mut self, p: &E) -> Option<Ins> {
        // The shape, not the type it is made from (`v:shapetype` goes before it).
        let forma = p.elems().find(|x| x.n.starts_with("v:") && x.n != "v:shapetype")?;
        let estilo = forma.atr("style").unwrap_or("");
        let dato = |k: &str| estilo.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).and_then(|x| medida(x.1.trim()));
        let ancho = dato("width").unwrap_or(72.).clamp(1., 5000.);
        let alto = dato("height").unwrap_or(72.).clamp(1., 5000.);
        if let Some(t) = forma.hijo("v:textpath").filter(|t| t.atr("string").is_some()) {
            return Some(Ins::Rotulo(Box::new(rotulo_vml(forma, t, estilo, ancho, alto))));
        }
        if let Some(t) = forma.buscar("w:txbxContent") {
            let campos = std::mem::take(&mut self.campos);
            let bloques = self.bloques(t);
            self.campos = campos;
            return Some(Ins::Cuadro(Box::new(Cuadro { ancho, alto, ancla: None, fondo: None, borde: None, bloques })));
        }
        let rid = forma.buscar("v:imagedata").and_then(|i| i.atr("r:id"))?;
        let medio = self.medio(rid)?;
        Some(Ins::Imagen(super::typography::vml_picture(forma, estilo, Imagen { medio, ancho, alto, ancla: None, descr: String::new(), washout: false })))
    }

    // ---------- Tables ----------

    fn tabla(&mut self, t: &E) -> Tabla {
        let mut r = Tabla::default();
        let pr = t.hijo("w:tblPr");
        let mut bt: [Option<Option<Borde>>; 6] = Default::default();
        let mut relleno = None;
        if let Some(pr) = pr {
            if let Some(b) = val(pr, "w:tblStyle").and_then(|s| self.tabla_estilos.get(s)) {
                bt = b.clone();
            }
            if let Some(b) = pr.hijo("w:tblBorders") {
                for (i, x) in bordes_tabla(b).into_iter().enumerate() {
                    if x.is_some() {
                        bt[i] = x;
                    }
                }
            }
            if let Some(w) = pr.hijo("w:tblW") {
                r.ancho = match w.atr("w:type") {
                    Some("pct") => w.atr("w:w").and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).map(|v| if w.atr("w:w").is_some_and(|s| s.ends_with('%')) { v / 100. } else { v / 5000. } * self.ancho_util),
                    Some("dxa") | None => w.atr("w:w").and_then(tw).filter(|v| *v > 0.),
                    _ => None,
                };
            }
            r.alin = val(pr, "w:jc").map(|j| match j {
                "center" => Alin::Centro,
                "right" | "end" => Alin::Der,
                _ => Alin::Izq,
            });
            r.sangria = pr.hijo("w:tblInd").and_then(|i| i.atr("w:w")).and_then(tw).filter(|v| *v != 0.);
            r.fondo = pr.hijo("w:shd").and_then(|s| s.atr("w:fill")).filter(|f| f.len() == 6).map(|f| f.to_ascii_uppercase());
            if let Some(m) = pr.hijo("w:tblCellMar") {
                let v = |k: &str, k2: &str| m.hijo(k).or(m.hijo(k2)).and_then(|x| x.atr("w:w")).and_then(tw);
                relleno = Some([v("w:top", "w:top").unwrap_or(0.), v("w:bottom", "w:bottom").unwrap_or(0.), v("w:left", "w:start").unwrap_or(5.4), v("w:right", "w:end").unwrap_or(5.4)]);
            }
        }
        if let Some(g) = t.hijo("w:tblGrid") {
            r.columnas = g.hijos("w:gridCol").take(1000).map(|c| c.atr("w:w").and_then(tw).unwrap_or(0.).max(0.)).collect();
        }
        let mut filas: Vec<&E> = vec![];
        recoger_filas(t, &mut filas);
        let n = filas.len();
        for (i, f) in filas.into_iter().enumerate() {
            let mut fila = Fila::default();
            let mut antes = 0;
            if let Some(p) = f.hijo("w:trPr") {
                if let Some(h) = p.hijo("w:trHeight") {
                    fila.alto = h.atr("w:val").and_then(tw).filter(|v| *v > 0.).map(|v| (v, h.atr("w:hRule") == Some("exact")));
                }
                fila.cabecera = p.hijo("w:tblHeader").is_some_and(activo);
                fila.no_partir = p.hijo("w:cantSplit").is_some_and(activo);
                antes = val(p, "w:gridBefore").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).min(63);
            }
            if antes > 0 {
                fila.celdas.push(Celda { span: antes, bloques: vec![Bloque::P(Parrafo::default())], ..Default::default() });
            }
            let mut celdas: Vec<&E> = vec![];
            recoger_celdas(f, &mut celdas);
            let m = celdas.len();
            let mut col = antes as usize;
            for (j, c) in celdas.into_iter().enumerate() {
                let mut celda = Celda { relleno, ..Default::default() };
                let pr = c.hijo("w:tcPr");
                if let Some(pr) = pr {
                    celda.span = val(pr, "w:gridSpan").and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 63);
                    if let Some(v) = pr.hijo("w:vMerge") {
                        celda.vmerge = if v.atr("w:val") == Some("restart") { VMerge::Inicio } else { VMerge::Sigue };
                    }
                    celda.fondo = pr.hijo("w:shd").and_then(|s| s.atr("w:fill")).filter(|f| f.len() == 6).map(|f| f.to_ascii_uppercase());
                    celda.valign = val(pr, "w:vAlign").map(|v| match v {
                        "center" => VAlin::Centro,
                        "bottom" => VAlin::Abajo,
                        _ => VAlin::Arriba,
                    });
                    if let Some(m) = pr.hijo("w:tcMar") {
                        let b = relleno.unwrap_or([0., 0., 5.4, 5.4]);
                        let v = |k: &str, k2: &str, d: f32| m.hijo(k).or(m.hijo(k2)).and_then(|x| x.atr("w:w")).and_then(tw).unwrap_or(d);
                        celda.relleno = Some([v("w:top", "w:top", b[0]), v("w:bottom", "w:bottom", b[1]), v("w:left", "w:start", b[2]), v("w:right", "w:end", b[3])]);
                    }
                }
                // The table borders are distributed over the cells, as ODF wants them.
                let fin = col + celda.span as usize >= r.columnas.len().max(1) || j + 1 == m;
                let mut b: Bordes = [
                    if i == 0 { bt[0].clone() } else { bt[4].clone() },
                    if i + 1 == n { bt[1].clone() } else { bt[4].clone() },
                    if col == 0 { bt[2].clone() } else { bt[5].clone() },
                    if fin { bt[3].clone() } else { bt[5].clone() },
                ];
                if let Some(tb) = pr.and_then(|p| p.hijo("w:tcBorders")) {
                    let x = bordes_tabla(tb);
                    for k in 0..4 {
                        if x[k].is_some() {
                            b[k] = x[k].clone();
                        }
                    }
                }
                celda.bordes = b;
                celda.bloques = self.bloques(c);
                if celda.bloques.is_empty() {
                    celda.bloques.push(Bloque::P(Parrafo::default()));
                }
                col += celda.span as usize;
                fila.celdas.push(celda);
            }
            r.filas.push(fila);
        }
        let n = r.filas.iter().map(|f| f.celdas.iter().map(|c| c.span as usize).sum::<usize>()).max().unwrap_or(0);
        if r.columnas.len() < n {
            let falta = (r.ancho.unwrap_or(self.ancho_util) - r.columnas.iter().sum::<f32>()).max(20. * (n - r.columnas.len()) as f32) / (n - r.columnas.len()) as f32;
            r.columnas.resize(n, falta);
        }
        r
    }
}

/// A VML text path (watermark or old WordArt), with its place on the page.
fn rotulo_vml(forma: &E, t: &E, estilo: &str, ancho: f32, alto: f32) -> Rotulo {
    let dato = |k: &str| estilo.split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == k)).map(|x| x.1.trim());
    let texto: String = t.atr("string").unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect();
    let fuente = t.atr("style").unwrap_or("").split(';').find_map(|p| p.split_once(':').filter(|x| x.0.trim() == "font-family")).map(|x| x.1.trim().trim_matches(['"', '\'']).to_string()).filter(|f| !f.is_empty()).unwrap_or_else(|| "Calibri".into());
    let color = match forma.atr("fillcolor").unwrap_or("silver").trim() {
        c if c.starts_with('#') && c.len() == 7 => c[1..].to_ascii_uppercase(),
        c if c.starts_with('#') && c.len() == 4 => c[1..].chars().flat_map(|x| [x, x]).collect::<String>().to_ascii_uppercase(),
        "black" => "000000".into(),
        "gray" | "grey" => "808080".into(),
        "red" => "FF0000".into(),
        "blue" => "0000FF".into(),
        _ => "C0C0C0".into(),
    };
    let opacidad = forma.hijo("v:fill").and_then(|f| f.atr("opacity")).and_then(|o| {
        let o = o.trim();
        let x = if let Some(f) = o.strip_suffix('f') { f.parse::<f32>().ok()? / 65536. } else if let Some(p) = o.strip_suffix('%') { p.parse::<f32>().ok()? / 100. } else { o.parse::<f32>().ok()? };
        x.is_finite().then_some(x.clamp(0., 1.))
    });
    let giro = dato("rotation").and_then(|r| r.trim_end_matches("fd").parse::<f32>().ok()).filter(|g| g.is_finite()).map_or(0., |g| {
        let g = (-g).rem_euclid(360.);
        if g > 180. { g - 360. } else { g }
    });
    let ancla = (dato("position") == Some("absolute")).then(|| {
        let rel = |k: &str| dato(k).unwrap_or("text");
        let al = |k: &str| match dato(k) {
            Some("center") => Some(1),
            Some("left" | "top") => Some(0),
            Some("right" | "bottom") => Some(2),
            _ => None,
        };
        Ancla {
            x: dato("margin-left").and_then(medida).unwrap_or(0.),
            y: dato("margin-top").and_then(medida).unwrap_or(0.),
            rel_h: match rel("mso-position-horizontal-relative") {
                "page" => RelH::Pagina,
                "margin" => RelH::Margen,
                _ => RelH::Columna,
            },
            rel_v: match rel("mso-position-vertical-relative") {
                "page" => RelV::Pagina,
                "margin" => RelV::Margen,
                _ => RelV::Parrafo,
            },
            alin_h: al("mso-position-horizontal").map(|k| [AlinH::Izq, AlinH::Centro, AlinH::Der][k]),
            alin_v: al("mso-position-vertical").map(|k| [AlinV::Arriba, AlinV::Centro, AlinV::Abajo][k]),
            ajuste: if dato("z-index").is_some_and(|z| z.starts_with('-')) { Ajuste::Detras } else { Ajuste::Delante },
            margen: 0.,
        }
    });
    let marca_agua = forma.atr("id").is_some_and(|i| i.starts_with("PowerPlusWaterMarkObject"));
    Rotulo { texto, fuente, color, opacidad: opacidad.unwrap_or(1.), giro, ancho, alto, ancla, marca_agua }
}

fn recoger_filas<'a>(t: &'a E, v: &mut Vec<&'a E>) {
    for x in t.elems() {
        match x.n.as_str() {
            "w:tr" => v.push(x),
            "w:sdt" => {
                if let Some(c) = x.hijo("w:sdtContent") {
                    recoger_filas(c, v)
                }
            }
            "w:customXml" => recoger_filas(x, v),
            _ => {}
        }
    }
}
fn recoger_celdas<'a>(t: &'a E, v: &mut Vec<&'a E>) {
    for x in t.elems() {
        match x.n.as_str() {
            "w:tc" => v.push(x),
            "w:sdt" => {
                if let Some(c) = x.hijo("w:sdtContent") {
                    recoger_celdas(c, v)
                }
            }
            "w:customXml" => recoger_celdas(x, v),
            _ => {}
        }
    }
}

/// The branch of `mc:AlternateContent` that we understand.
fn elegir(x: &E) -> Option<&E> {
    let choice = x.hijos("mc:Choice").find(|c| c.atr("Requires").is_some_and(|r| r.split_whitespace().all(|p| matches!(p, "wps" | "wpg" | "w14" | "w15" | "wp14" | "a14"))));
    choice.or(x.hijo("mc:Fallback"))
}

fn texto_m(e: &E, o: &mut String) {
    if e.es("m:t") {
        o.push_str(&e.texto());
    }
    e.elems().for_each(|x| texto_m(x, o));
}

fn poner_texto(o: &mut Vec<Ins>, s: String, estilo: Option<String>, pc: PropC) {
    if s.is_empty() {
        return;
    }
    if let Some(Ins::Texto { t, estilo: e, pc: p }) = o.last_mut() {
        if *e == estilo && *p == pc {
            t.push_str(&s);
            return;
        }
    }
    o.push(Ins::Texto { t: s, estilo, pc });
}
fn textos(v: &[Ins]) -> String {
    v.iter()
        .filter_map(|i| match i {
            Ins::Texto { t, .. } => Some(t.as_str()),
            Ins::Tab { .. } => Some("\t"),
            _ => None,
        })
        .collect()
}

fn tipo_campo(instr: &str) -> Option<Campo> {
    let p = instr.split_whitespace().next()?.to_ascii_uppercase();
    Some(match p.as_str() {
        "PAGE" => Campo::Pagina,
        "NUMPAGES" | "SECTIONPAGES" => Campo::Paginas,
        "DATE" => Campo::Fecha,
        "TIME" => Campo::Hora,
        "TITLE" => Campo::Titulo,
        "SUBJECT" => Campo::Asunto,
        "AUTHOR" | "LASTSAVEDBY" => Campo::Autor,
        "FILENAME" => Campo::Archivo,
        "NUMWORDS" => Campo::Palabras,
        "SEQ" => Campo::Secuencia(nombre_secuencia(instr.split_whitespace().nth(1)?)?),
        _ => return None,
    })
}
/// The name of a sequence, as a safe identifier for both formats.
pub(super) fn nombre_secuencia(s: &str) -> Option<String> {
    let n: String = s.trim_matches('"').chars().filter(|c| c.is_alphanumeric() || *c == '_').take(40).collect();
    (!n.is_empty()).then_some(n)
}
fn enlace_campo(instr: &str) -> Option<String> {
    let mut p = instr.split_whitespace();
    if !p.next()?.eq_ignore_ascii_case("HYPERLINK") {
        return None;
    }
    let resto: Vec<&str> = p.collect();
    let mut i = 0;
    let mut ancla = false;
    while i < resto.len() {
        match resto[i] {
            "\\l" => ancla = true,
            s if s.starts_with('\\') => {
                i += 1;
            }
            s => {
                let u = s.trim_matches('"').to_string();
                return Some(if ancla { format!("#{u}") } else { u });
            }
        }
        i += 1;
    }
    None
}

/// Bullets from symbol fonts (Unicode private use area) to normal characters.
fn vineta(s: &str) -> String {
    let c = s.chars().next().unwrap_or('•');
    let r = match c as u32 {
        0xF0B7 | 0xF0A8 | 0xF09F => '•',
        0xF0A7 | 0xF06E => '▪',
        0xF0D8 | 0xF0E8 => '➢',
        0xF076 => '❖',
        0xF0FC => '✓',
        0xF0A1 => '○',
        0xF02D => '–',
        0xE000..=0xF8FF => '•',
        _ if s == "o" => '◦',
        _ => return s.to_string(),
    };
    r.to_string()
}

pub fn pp_de(p: &E) -> PropP {
    let mut r = PropP::default();
    for x in p.elems() {
        match x.n.as_str() {
            "w:jc" => {
                r.alin = x.atr("w:val").map(|v| match v {
                    "center" => Alin::Centro,
                    "right" | "end" => Alin::Der,
                    "both" | "distribute" | "thaiDistribute" => Alin::Just,
                    _ => Alin::Izq,
                })
            }
            "w:ind" => {
                r.izq = x.atr("w:left").or(x.atr("w:start")).and_then(tw);
                r.der = x.atr("w:right").or(x.atr("w:end")).and_then(tw);
                r.primera = x.atr("w:hanging").and_then(tw).map(|v| -v).or_else(|| x.atr("w:firstLine").and_then(tw));
            }
            "w:spacing" => {
                r.antes = x.atr("w:before").and_then(tw);
                r.despues = x.atr("w:after").and_then(tw);
                if x.atr("w:beforeAutospacing").is_some_and(|v| v == "1" || v == "true") {
                    r.antes = Some(14.);
                }
                if x.atr("w:afterAutospacing").is_some_and(|v| v == "1" || v == "true") {
                    r.despues = Some(14.);
                }
                if let Some(l) = x.atr("w:line").and_then(|v| v.parse::<f32>().ok()) {
                    r.interlineado = Some(match x.atr("w:lineRule") {
                        Some("exact") => Interl::Exacto(l / 20.),
                        Some("atLeast") => Interl::Minimo(l / 20.),
                        _ => Interl::Prop((l / 240.).clamp(0.1, 10.)),
                    });
                }
            }
            "w:tabs" => {
                r.tabs = Some(
                    x.hijos("w:tab")
                        .filter_map(|t| {
                            let tipo = match t.atr("w:val")? {
                                "center" => TipoTab::Centro,
                                "right" | "end" => TipoTab::Der,
                                "decimal" => TipoTab::Decimal,
                                "left" | "start" => TipoTab::Izq,
                                _ => return None,
                            };
                            let relleno = match t.atr("w:leader") {
                                Some("dot") => Some('.'),
                                Some("hyphen") => Some('-'),
                                Some("underscore" | "heavy") => Some('_'),
                                Some("middleDot") => Some('·'),
                                _ => None,
                            };
                            Some(Tab { pos: t.atr("w:pos").and_then(tw)?, tipo, relleno })
                        })
                        .take(64)
                        .collect(),
                )
            }
            "w:keepNext" => r.con_siguiente = Some(activo(x)),
            "w:keepLines" => r.juntas = Some(activo(x)),
            "w:widowControl" => r.viudas = Some(activo(x)),
            "w:pageBreakBefore" => r.salto_antes = Some(activo(x)),
            "w:bidi" => r.dcha_izq = Some(activo(x)),
            "w:shd" => r.fondo = x.atr("w:fill").filter(|f| f.len() == 6).map(|f| f.to_ascii_uppercase()),
            "w:pBdr" => {
                let b = bordes_tabla(x);
                r.bordes = Some([b[0].clone(), b[1].clone(), b[2].clone(), b[3].clone()]);
            }
            "w:outlineLvl" => r.esquema = x.atr("w:val").and_then(|v| v.parse::<u8>().ok()).filter(|v| *v < 9).map(|v| v + 1),
            _ => super::typography::docx_paragraph(x, &mut r),
        }
    }
    r
}

/// Top, bottom, left, right, between rows and between columns.
fn bordes_tabla(b: &E) -> [Option<Option<Borde>>; 6] {
    let mut r: [Option<Option<Borde>>; 6] = Default::default();
    for (i, ks) in [["w:top", "w:top"], ["w:bottom", "w:bottom"], ["w:left", "w:start"], ["w:right", "w:end"], ["w:insideH", "w:insideH"], ["w:insideV", "w:insideV"]].iter().enumerate() {
        if let Some(x) = b.hijo(ks[0]).or(b.hijo(ks[1])) {
            let v = x.atr("w:val").unwrap_or("single");
            r[i] = Some(if matches!(v, "nil" | "none") {
                None
            } else {
                Some(Borde {
                    ancho: x.atr("w:sz").and_then(|s| s.parse::<f32>().ok()).map_or(0.5, |s| (s / 8.).max(0.25)),
                    estilo: match v {
                        "double" | "triple" | "thinThickSmallGap" | "thickThinSmallGap" => EstiloBorde::Doble,
                        "dotted" => EstiloBorde::Puntos,
                        "dashed" | "dotDash" | "dashSmallGap" => EstiloBorde::Rayas,
                        _ => EstiloBorde::Simple,
                    },
                    color: x.atr("w:color").filter(|c| c.len() == 6).unwrap_or("000000").to_ascii_uppercase(),
                    espacio: x.atr("w:space").and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.),
                })
            });
        }
    }
    r
}
