//! ODT (and OTT, and the flat ODT `.fodt`) to the neutral model.
use super::dom::{self, E, H};
use super::modelo::*;
use std::collections::HashMap;

/// Repeated rows, columns and cells: a hostile file could ask for millions.
const MAX_REPETIDAS: usize = 1024;
/// Cells in the whole document.
const MAX_CELDAS: usize = 400_000;

pub fn leer(b: &[u8]) -> Result<Doc, String> {
    let plano = {
        let ini = &b[..b.len().min(512)];
        let s = String::from_utf8_lossy(ini);
        s.trim_start_matches('\u{feff}').trim_start().starts_with('<')
    };
    if plano {
        let raiz = dom::leer(b)?;
        if !raiz.n.ends_with(":document") && raiz.n != "office:document" {
            return Err("No es un documento de texto ODF.".into());
        }
        let vacio = E::default();
        let mut l = Lector::nuevo(&raiz, &raiz, &raiz, None);
        l.tabs_absolutos = tabs_absolutos(b);
        l.leer_todo(&vacio)?;
        return Ok(l.doc);
    }
    let mut q = ooxml::Paquete::de_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    // The package gives names in lower case.
    let macros = q.nombres().any(|n| n.starts_with("basic/") || n.starts_with("scripts/"));
    let parte = |q: &mut ooxml::Paquete, n: &str| if q.existe(n) { q.parte(n).ok() } else { None };
    let bc = parte(&mut q, "content.xml").ok_or("Al documento le falta su contenido (content.xml).")?;
    let (bs, bm) = (parte(&mut q, "styles.xml"), parte(&mut q, "meta.xml"));
    // Styles are parsed together with the content: opening is what users notice most.
    let (contenido, estilos, meta) = std::thread::scope(|h| {
        let otros = h.spawn(|| {
            let leer = |b: Option<Vec<u8>>| b.and_then(|b| dom::leer(&b).ok()).unwrap_or_default();
            (leer(bs), leer(bm))
        });
        let c = dom::leer(&bc);
        let (s, m) = otros.join().unwrap_or_default();
        (c, s, m)
    });
    let contenido = contenido?;
    let ajustes = if q.existe("settings.xml") { q.parte("settings.xml").unwrap_or_default() } else { vec![] };
    let mut l = Lector::nuevo(&contenido, &estilos, &meta, Some(q));
    l.tabs_absolutos = tabs_absolutos(&ajustes);
    l.leer_todo(&estilos)?;
    if macros {
        l.doc.avisar("Las macros no se ejecutan ni se conservan al guardar.");
    }
    Ok(l.doc)
}

/// LibreOffice measures tabs from the indent unless the document says otherwise
/// (as Word and the ODT files written here do).
fn tabs_absolutos(ajustes: &[u8]) -> bool {
    let s = String::from_utf8_lossy(ajustes);
    s.find("\"TabsRelativeToIndent\"").is_some_and(|i| s[i..].split('<').next().is_some_and(|v| v.ends_with(">false")))
}

#[derive(Clone, Default)]
struct Ctx {
    estilo: Option<String>,
    pc: PropC,
}

struct Lector<'a> {
    tabs_absolutos: bool,
    doc: Doc,
    q: Option<ooxml::Paquete>,
    contenido: &'a E,
    meta: &'a E,
    fuentes: HashMap<String, String>,
    comunes: HashMap<(&'a str, &'a str), &'a E>,
    /// Automatic styles of content.xml and of styles.xml (headers and footers).
    autos_c: HashMap<(&'a str, &'a str), &'a E>,
    autos_s: HashMap<(&'a str, &'a str), &'a E>,
    en_estilos: bool,
    defecto_estilo: Option<&'a E>,
    maestras: Vec<&'a E>,
    listas: HashMap<(bool, String), usize>,
    esquema: Option<usize>,
    /// Numbering instance by list `xml:id`, and the last one of each list style.
    ids_lista: HashMap<String, u32>,
    ultima: HashMap<usize, u32>,
    sig_inst: u32,
    medios: HashMap<String, usize>,
    comentarios: HashMap<String, usize>,
    cambios: HashMap<String, &'a E>,
    sig_cambio: usize,
    /// Frames anchored to the page, waiting for a paragraph.
    sueltos: Vec<Ins>,
    secciones: Vec<Seccion>,
    pagina: Pagina,
    tam_cache: HashMap<String, f32>,
    celdas: usize,
    /// Where to look for list and page styles: automatic and common ones of styles.xml.
    raices_s: Vec<&'a E>,
    auto_c: Option<&'a E>,
    /// Open insertions: the file's identifier and our own.
    abiertos: Vec<(String, usize)>,
}

fn familia_nombre(e: &E) -> Option<(&str, &str)> {
    Some((e.atr("style:family")?, e.atr("style:name")?))
}

impl<'a> Lector<'a> {
    fn nuevo(contenido: &'a E, estilos: &'a E, meta: &'a E, q: Option<ooxml::Paquete>) -> Lector<'a> {
        let mut l = Lector {
            tabs_absolutos: false,
            doc: Doc::default(),
            q,
            contenido,
            meta,
            fuentes: HashMap::new(),
            comunes: HashMap::new(),
            autos_c: HashMap::new(),
            autos_s: HashMap::new(),
            en_estilos: false,
            defecto_estilo: None,
            maestras: vec![],
            listas: HashMap::new(),
            esquema: None,
            ids_lista: HashMap::new(),
            ultima: HashMap::new(),
            sig_inst: 1,
            medios: HashMap::new(),
            comentarios: HashMap::new(),
            cambios: HashMap::new(),
            sig_cambio: 1,
            sueltos: vec![],
            secciones: vec![],
            pagina: Pagina::default(),
            tam_cache: HashMap::new(),
            celdas: 0,
            raices_s: [estilos.hijo("office:automatic-styles"), estilos.hijo("office:styles")].into_iter().flatten().collect(),
            auto_c: contenido.hijo("office:automatic-styles"),
            abiertos: vec![],
        };
        for raiz in [estilos, contenido] {
            if let Some(f) = raiz.hijo("office:font-face-decls") {
                for x in f.hijos("style:font-face") {
                    if let (Some(n), Some(fam)) = (x.atr("style:name"), x.atr("svg:font-family")) {
                        l.fuentes.insert(n.to_string(), fam.trim_matches(['\'', '"']).to_string());
                    }
                }
            }
        }
        // In the flat ODT everything is under the same root: the automatic styles apply everywhere.
        let plano = std::ptr::eq(contenido, estilos);
        if let Some(s) = estilos.hijo("office:styles") {
            for x in s.elems() {
                match x.n.as_str() {
                    "style:style" => {
                        if let Some(k) = familia_nombre(x) {
                            l.comunes.insert(k, x);
                        }
                    }
                    "style:default-style" if x.atr("style:family") == Some("paragraph") => l.defecto_estilo = Some(x),
                    _ => {}
                }
            }
        }
        if let Some(s) = estilos.hijo("office:automatic-styles") {
            for x in s.elems() {
                if let Some(k) = familia_nombre(x) {
                    l.autos_s.insert(k, x);
                }
            }
        }
        if let Some(s) = contenido.hijo("office:automatic-styles") {
            for x in s.elems() {
                if let Some(k) = familia_nombre(x) {
                    l.autos_c.insert(k, x);
                }
            }
        }
        if plano {
            l.autos_s = l.autos_c.clone();
        }
        if let Some(m) = estilos.hijo("office:master-styles") {
            l.maestras = m.hijos("style:master-page").collect();
        }
        l
    }

    fn leer_todo(&mut self, estilos: &'a E) -> Result<(), String> {
        let cuerpo = self.contenido.ruta(&["office:body", "office:text"]).ok_or("No es un documento de texto ODF.")?;
        if let Some(t) = cuerpo.hijo("text:tracked-changes") {
            for r in t.hijos("text:changed-region") {
                if let Some(id) = r.atr("text:id").or_else(|| r.atr("xml:id")) {
                    self.cambios.insert(id.to_string(), r);
                }
            }
        }
        self.leer_estilos(estilos);
        let meta = self.meta.hijo("office:meta").unwrap_or(self.meta);
        self.doc.titulo = meta.hijo("dc:title").map(|t| t.texto()).filter(|t| !t.is_empty());
        self.doc.autor = meta.hijo("meta:initial-creator").or_else(|| meta.hijo("dc:creator")).map(|t| t.texto()).filter(|t| !t.is_empty());
        // Starting page: the one of the first paragraph, the standard one or the first there is.
        let primera = self.maestras.iter().find(|m| m.atr("style:name") == Some("Standard")).or(self.maestras.first()).and_then(|m| m.atr("style:name")).unwrap_or("Standard").to_string();
        self.pagina = self.pagina_de(&primera);
        self.secciones.push(Seccion { pagina: self.pagina.clone(), continua: false, bloques: vec![] });
        for c in cuerpo.elems() {
            self.en_cuerpo(c);
        }
        if !self.sueltos.is_empty() {
            let ins = std::mem::take(&mut self.sueltos);
            self.poner(vec![Bloque::P(Parrafo { ins, ..Default::default() })]);
        }
        self.doc.secciones = std::mem::take(&mut self.secciones);
        super::typography::settle_hyphenation(&mut self.doc);
        if self.doc.secciones.iter().all(|s| s.bloques.is_empty()) {
            self.doc.secciones.last_mut().unwrap().bloques.push(Bloque::P(Parrafo::default()));
        }
        Ok(())
    }

    // ---------- Styles ----------

    fn auto(&self, fam: &str, n: &str) -> Option<&'a E> {
        let m = if self.en_estilos { &self.autos_s } else { &self.autos_c };
        m.get(&(fam, n)).copied()
    }
    fn estilo_e(&self, fam: &str, n: &str) -> Option<&'a E> {
        self.auto(fam, n).or_else(|| self.comunes.get(&(fam, n)).copied())
    }

    fn leer_estilos(&mut self, estilos: &'a E) {
        if let Some(d) = self.defecto_estilo {
            if let Some(t) = d.hijo("style:text-properties") {
                self.doc.defecto_c = self.pc_de(t, 12.);
            }
            if let Some(p) = d.hijo("style:paragraph-properties") {
                self.doc.defecto_p = self.pp_de(p, 0.);
                self.doc.tab_defecto = p.atr("style:tab-stop-distance").and_then(medida);
            }
            self.doc.hyphenation = super::typography::odt_hyphenate(d.hijo("style:text-properties")) == Some(true);
        }
        if let Some(s) = estilos.hijo("office:styles") {
            self.doc.line_numbering = super::typography::odt_line_numbering(s);
        }
        if let Some(o) = estilos.ruta(&["office:styles", "text:outline-style"]) {
            let l = self.lista_de(o);
            if l.niveles.iter().any(|n| n.formato != FormatoNum::Ninguno) {
                self.doc.listas.push(l);
                self.esquema = Some(self.doc.listas.len() - 1);
            }
        }
        let mut v: Vec<&'a E> = self.comunes.values().copied().collect();
        v.sort_by_key(|e| e.atr("style:name").unwrap_or(""));
        for e in v {
            let tipo = match e.atr("style:family") {
                Some("paragraph") => TipoEstilo::Parrafo,
                Some("text") => TipoEstilo::Caracter,
                _ => continue,
            };
            let id = e.atr("style:name").unwrap_or("").to_string();
            let tam = self.tam_de(&id, 0);
            let base = e.atr("style:parent-style-name").map_or(self.doc.defecto_c.tam.unwrap_or(12.), |p| self.tam_de(p, 0));
            let mut pc = e.hijo("style:text-properties").map(|t| self.pc_de(t, base)).unwrap_or_default();
            if pc.tam.is_some() {
                pc.tam = Some(tam);
            }
            let izq = self.izq_de(e.atr("style:parent-style-name"), 0);
            let mut pp = e.hijo("style:paragraph-properties").map(|p| self.pp_de(p, izq)).unwrap_or_default();
            pp.hyphenate = super::typography::odt_hyphenate(e.hijo("style:text-properties"));
            let nivel = e.atr("style:default-outline-level").and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=10).contains(n));
            if let Some(n) = nivel {
                pp.esquema = Some(n.min(9));
            }
            let lista = match (e.atr("style:list-style-name").filter(|s| !s.is_empty()), nivel, self.esquema) {
                (Some(l), _, _) => self.lista_idx(l).map(|i| (i, 0)),
                (None, Some(n), Some(o)) => Some((o, n.min(9) - 1)),
                _ => None,
            };
            let nombre = e.atr("style:display-name").map(String::from).unwrap_or_else(|| decodificar(&id));
            self.doc.estilos.push(Estilo {
                id,
                nombre,
                tipo,
                padre: e.atr("style:parent-style-name").map(String::from),
                siguiente: e.atr("style:next-style-name").map(String::from),
                pp,
                pc,
                lista,
            });
        }
    }

    /// Effective font size of a common style (for percentages).
    fn tam_de(&mut self, n: &str, prof: usize) -> f32 {
        if let Some(t) = self.tam_cache.get(n) {
            return *t;
        }
        let def = self.doc.defecto_c.tam.unwrap_or(12.);
        let Some(e) = self.comunes.get(&("paragraph", n)).or_else(|| self.comunes.get(&("text", n))).copied() else { return def };
        let base = match e.atr("style:parent-style-name") {
            Some(p) if prof < 32 => self.tam_de(p, prof + 1),
            _ => def,
        };
        let t = e.hijo("style:text-properties").and_then(|t| t.atr("fo:font-size")).and_then(|s| tamano(s, base)).unwrap_or(base);
        self.tam_cache.insert(n.to_string(), t);
        t
    }
    /// Effective left indent of a common style (tabs count from it).
    fn izq_de(&self, n: Option<&str>, prof: usize) -> f32 {
        let def = self.defecto_estilo.and_then(|d| d.hijo("style:paragraph-properties")).and_then(|p| p.atr("fo:margin-left")).and_then(medida).unwrap_or(0.);
        let Some(e) = n.and_then(|n| self.estilo_e("paragraph", n)) else { return def };
        if let Some(v) = e.hijo("style:paragraph-properties").and_then(|p| p.atr("fo:margin-left")).and_then(medida) {
            return v;
        }
        if prof > 32 { def } else { self.izq_de(e.atr("style:parent-style-name"), prof + 1) }
    }

    fn fuente(&self, n: &str) -> String {
        self.fuentes.get(n).cloned().unwrap_or_else(|| n.to_string())
    }

    fn pc_de(&self, t: &E, base: f32) -> PropC {
        let mut c = PropC::default();
        let a = |k: &str| t.atr(k);
        c.fuente = a("style:font-name").map(|f| self.fuente(f)).or_else(|| a("fo:font-family").map(|f| f.trim_matches(['\'', '"']).to_string()));
        c.fuente_asia = a("style:font-name-asian").map(|f| self.fuente(f));
        c.fuente_cs = a("style:font-name-complex").map(|f| self.fuente(f));
        c.tam = a("fo:font-size").and_then(|s| tamano(s, base));
        c.negrita = a("fo:font-weight").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
        c.cursiva = a("fo:font-style").map(|s| s == "italic" || s == "oblique");
        if let Some(u) = a("style:text-underline-style") {
            c.subrayado = Some(match u {
                "none" => Sub::No,
                _ if a("style:text-underline-type") == Some("double") => Sub::Doble,
                "dotted" => Sub::Puntos,
                "dash" | "long-dash" | "dot-dash" | "dot-dot-dash" => Sub::Rayas,
                "wave" => Sub::Onda,
                _ if matches!(a("style:text-underline-width"), Some("bold" | "thick")) => Sub::Grueso,
                _ if a("style:text-underline-mode") == Some("skip-white-space") => Sub::Palabras,
                _ => Sub::Simple,
            });
        }
        if let Some(s) = a("style:text-line-through-style") {
            c.tachado = Some(if s == "none" { 0 } else if a("style:text-line-through-type") == Some("double") { 2 } else { 1 });
        }
        if let Some(p) = a("style:text-position") {
            let v = p.split_whitespace().next().unwrap_or("0");
            c.vertical = Some(match v {
                "super" => Vert::Super,
                "sub" => Vert::Sub,
                v => match v.trim_end_matches('%').parse::<f32>() {
                    Ok(x) if x > 0. => Vert::Super,
                    Ok(x) if x < 0. => Vert::Sub,
                    _ => Vert::Normal,
                },
            });
        }
        if a("style:use-window-font-color") == Some("true") {
            c.color = Some("auto".into());
        } else {
            c.color = a("fo:color").and_then(hex);
        }
        c.resaltado = a("fo:background-color").and_then(hex);
        if a("fo:background-color") == Some("transparent") {
            c.resaltado = Some("transparent".into());
        }
        c.versalitas = a("fo:font-variant").map(|v| v == "small-caps");
        c.mayusculas = a("fo:text-transform").map(|v| v == "uppercase");
        c.oculto = a("text:display").map(|v| v == "none");
        c.espaciado = a("fo:letter-spacing").and_then(|s| if s == "normal" { Some(0.) } else { medida(s) });
        c.escala = a("style:text-scale").and_then(|s| s.trim_end_matches('%').parse().ok());
        if let Some(l) = a("fo:language").filter(|l| *l != "zxx" && *l != "none") {
            c.idioma = Some(match a("fo:country").filter(|p| *p != "none") {
                Some(p) => format!("{l}-{p}"),
                None => l.to_string(),
            });
        }
        c.contorno = a("style:text-outline").map(|v| v == "true");
        c.sombra = a("fo:text-shadow").map(|v| v != "none");
        c
    }

    /// `izq` is the inherited indent, to move the tabs to the page margin.
    fn pp_de(&self, p: &E, izq: f32) -> PropP {
        let a = |k: &str| p.atr(k);
        let mut r = PropP::default();
        r.alin = a("fo:text-align").map(|v| match v {
            "center" => Alin::Centro,
            "end" | "right" => Alin::Der,
            "justify" => Alin::Just,
            _ => Alin::Izq,
        });
        r.izq = a("fo:margin-left").and_then(medida);
        r.der = a("fo:margin-right").and_then(medida);
        r.primera = a("fo:text-indent").and_then(medida);
        r.antes = a("fo:margin-top").and_then(medida);
        r.despues = a("fo:margin-bottom").and_then(medida);
        r.interlineado = if let Some(l) = a("fo:line-height").filter(|l| *l != "normal") {
            if let Some(p) = l.strip_suffix('%') {
                p.trim().parse::<f32>().ok().map(|v| Interl::Prop(v / 100.))
            } else {
                medida(l).map(Interl::Exacto)
            }
        } else if a("fo:line-height") == Some("normal") {
            Some(Interl::Prop(1.))
        } else if let Some(m) = a("style:line-height-at-least").and_then(medida) {
            Some(Interl::Minimo(m))
        } else {
            a("style:line-spacing").and_then(medida).map(|e| Interl::Prop(1. + e / 14.))
        };
        if let Some(t) = p.hijo("style:tab-stops") {
            let base = if self.tabs_absolutos { 0. } else { r.izq.unwrap_or(izq) };
            r.tabs = Some(
                t.hijos("style:tab-stop")
                    .filter_map(|x| {
                        let pos = x.atr("style:position").and_then(medida)? + base;
                        let tipo = match x.atr("style:type") {
                            Some("center") => TipoTab::Centro,
                            Some("right") => TipoTab::Der,
                            Some("char") => TipoTab::Decimal,
                            _ => TipoTab::Izq,
                        };
                        let relleno = x.atr("style:leader-text").and_then(|s| s.chars().next()).filter(|c| *c != ' ').or(match x.atr("style:leader-style") {
                            Some("dotted") => Some('.'),
                            Some("solid") => Some('_'),
                            Some("dash") => Some('-'),
                            _ => None,
                        });
                        Some(Tab { pos, tipo, relleno })
                    })
                    .take(64)
                    .collect(),
            );
        }
        r.con_siguiente = a("fo:keep-with-next").map(|v| v == "always");
        r.juntas = a("fo:keep-together").map(|v| v == "always");
        r.viudas = a("fo:widows").or(a("fo:orphans")).map(|v| v != "0");
        r.salto_antes = a("fo:break-before").map(|v| v == "page");
        r.fondo = a("fo:background-color").and_then(hex);
        r.bordes = bordes_de(p);
        r.dcha_izq = a("style:writing-mode").map(|w| w.starts_with("rl"));
        super::typography::odt_paragraph(p, &mut r);
        r
    }

    // ---------- Lists ----------

    fn lista_idx(&mut self, nombre: &str) -> Option<usize> {
        // List styles have no family: they are looked up by name, automatic ones first.
        let busca = |r: &'a E| r.hijos("text:list-style").find(|x| x.atr("style:name") == Some(nombre));
        let propio = if self.en_estilos { None } else { self.auto_c.and_then(busca) };
        let clave = (propio.is_some(), nombre.to_string());
        if let Some(i) = self.listas.get(&clave) {
            return Some(*i);
        }
        let e = propio.or_else(|| self.raices_s.iter().find_map(|r| busca(r)))?;
        let mut l = self.lista_de(e);
        l.nombre = Some(nombre.to_string());
        self.doc.listas.push(l);
        let i = self.doc.listas.len() - 1;
        self.listas.insert(clave, i);
        Some(i)
    }

    fn lista_de(&self, e: &E) -> Lista {
        let mut niveles: Vec<Nivel> = (0..10).map(|i| Nivel { texto: format!("%{}.", i + 1), izq: 36. * (i + 1) as f32, ..Default::default() }).collect();
        for x in e.elems() {
            let Some(n) = x.atr("text:level").and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=10).contains(n)) else { continue };
            let mut v = Nivel::default();
            match x.n.as_str() {
                "text:list-level-style-number" | "text:outline-level-style" => {
                    let fmt = x.atr("style:num-format").unwrap_or("");
                    v.formato = match fmt {
                        "1" => FormatoNum::Decimal,
                        "a" => FormatoNum::LetraMin,
                        "A" => FormatoNum::LetraMay,
                        "i" => FormatoNum::RomanoMin,
                        "I" => FormatoNum::RomanoMay,
                        "" => FormatoNum::Ninguno,
                        _ => FormatoNum::Decimal,
                    };
                    let mostrar = x.atr("text:display-levels").and_then(|d| d.parse::<usize>().ok()).unwrap_or(1).clamp(1, n);
                    let numeros: Vec<String> = (n + 1 - mostrar..=n).map(|k| format!("%{k}")).collect();
                    v.texto = if v.formato == FormatoNum::Ninguno {
                        format!("{}{}", x.atr("style:num-prefix").unwrap_or(""), x.atr("style:num-suffix").unwrap_or(""))
                    } else {
                        format!("{}{}{}", x.atr("style:num-prefix").unwrap_or(""), numeros.join("."), x.atr("style:num-suffix").unwrap_or(""))
                    };
                    v.inicio = x.atr("text:start-value").and_then(|s| s.parse().ok()).unwrap_or(1);
                }
                "text:list-level-style-bullet" => {
                    v.formato = FormatoNum::Vineta;
                    v.texto = x.atr("text:bullet-char").filter(|c| !c.is_empty()).unwrap_or("•").chars().take(1).collect();
                }
                "text:list-level-style-image" => {
                    v.formato = FormatoNum::Vineta;
                    v.texto = "•".into();
                }
                _ => continue,
            }
            if let Some(t) = x.hijo("style:text-properties") {
                v.pc = self.pc_de(t, 12.);
            }
            if let Some(p) = x.hijo("style:list-level-properties") {
                if let Some(la) = p.hijo("style:list-level-label-alignment") {
                    v.izq = la.atr("fo:margin-left").and_then(medida).unwrap_or(0.);
                    v.sangria = -la.atr("fo:text-indent").and_then(medida).unwrap_or(0.);
                    v.tab = la.atr("text:list-tab-stop-position").and_then(medida);
                    v.sigue = match la.atr("text:label-followed-by") {
                        Some("space") => Sigue::Espacio,
                        Some("nothing") => Sigue::Nada,
                        _ => Sigue::Tab,
                    };
                } else {
                    let antes = p.atr("text:space-before").and_then(medida).unwrap_or(0.);
                    let ancho = p.atr("text:min-label-width").and_then(medida).unwrap_or(0.);
                    v.izq = antes + ancho;
                    v.sangria = ancho;
                }
                v.alin = match p.atr("fo:text-align") {
                    Some("center") => Alin::Centro,
                    Some("end" | "right") => Alin::Der,
                    _ => Alin::Izq,
                };
            }
            niveles[n - 1] = v;
        }
        Lista { nombre: e.atr("style:name").map(String::from), niveles }
    }

    // ---------- Pages ----------

    fn maestra(&self, n: &str) -> Option<&'a E> {
        self.maestras.iter().copied().find(|m| m.atr("style:name") == Some(n))
    }
    fn pagina_de(&mut self, n: &str) -> Pagina {
        let mut p = Pagina::default();
        let Some(m) = self.maestra(n).or(self.maestras.first().copied()) else { return p };
        // "First page" that leads to another one: in Word, a different first page.
        let siguiente = m.atr("style:next-style-name").filter(|s| Some(*s) != m.atr("style:name")).and_then(|s| self.maestra(s));
        let pl = m.atr("style:page-layout-name").and_then(|l| self.layout(l));
        let props = pl.and_then(|l| l.hijo("style:page-layout-properties"));
        let mut mg = [56.7f32; 4];
        if let Some(x) = props {
            p.ancho = x.atr("fo:page-width").and_then(medida).unwrap_or(p.ancho);
            p.alto = x.atr("fo:page-height").and_then(medida).unwrap_or(p.alto);
            p.horizontal = x.atr("style:print-orientation") == Some("landscape");
            for (i, k) in ["fo:margin-top", "fo:margin-right", "fo:margin-bottom", "fo:margin-left"].iter().enumerate() {
                mg[i] = x.atr(k).or(x.atr("fo:margin")).and_then(medida).unwrap_or(mg[i]).max(0.);
            }
            if let Some(c) = x.hijo("style:columns") {
                p.columnas = c.atr("fo:column-count").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 16);
                p.espacio_col = c.atr("fo:column-gap").and_then(medida).unwrap_or(p.espacio_col);
                p.col_widths = super::typography::odt_columns(c, p.ancho - mg[1] - mg[3]);
                if !p.col_widths.is_empty() {
                    p.columnas = p.col_widths.len() as u32;
                }
                p.linea_col = c.hijo("style:column-sep").is_some_and(|l| l.atr("style:style") != Some("none") && l.atr("style:width").and_then(medida).is_none_or(|w| w > 0.));
            }
            p.num_formato = match x.atr("style:num-format") {
                Some("i") => Some("lowerRoman".into()),
                Some("I") => Some("upperRoman".into()),
                Some("a") => Some("lowerLetter".into()),
                Some("A") => Some("upperLetter".into()),
                _ => None,
            };
            // Border and padding are inside the margin: Word counts them in it.
            if let Some(b) = bordes_de(x) {
                for (k, i) in [(0, 0), (1, 2), (2, 3), (3, 1)] {
                    if let Some(Some(l)) = &b[k] {
                        mg[i] += l.espacio + l.ancho;
                        p.bordes[k] = Some(l.clone());
                    }
                }
            }
            p.fondo = x.atr("fo:background-color").and_then(hex);
            p.inicio_num = None;
        }
        let zona = |l: Option<&E>, k: &str| -> (f32, f32) {
            let h = l.and_then(|l| l.hijo(k)).and_then(|h| h.hijo("style:header-footer-properties"));
            let alto = h.and_then(|h| h.atr("fo:min-height").or(h.atr("svg:height"))).and_then(medida).unwrap_or(0.);
            let sep = h.and_then(|h| h.atr(if k == "style:header-style" { "fo:margin-bottom" } else { "fo:margin-top" })).and_then(medida).unwrap_or(0.);
            (alto, sep)
        };
        p.margen = mg;
        self.en_estilos = true;
        let visible = |e: &&E| e.atr("style:display") != Some("false");
        let cab = m.hijo("style:header").filter(visible);
        let pie = m.hijo("style:footer").filter(visible);
        let bloques = |l: &mut Self, e: Option<&'a E>| e.map(|e| l.bloques(e));
        let (cn, cp) = (bloques(self, cab), bloques(self, m.hijo("style:header-left").filter(visible)));
        let cpri = bloques(self, m.hijo("style:header-first").or(m.hijo("loext:header-first")).filter(visible));
        let (pn, pp) = (bloques(self, pie), bloques(self, m.hijo("style:footer-left").filter(visible)));
        let ppri = bloques(self, m.hijo("style:footer-first").or(m.hijo("loext:footer-first")).filter(visible));
        p.cab = Cabeceras { normal: cn.clone(), pares: cp, primera: cpri };
        p.pie = Cabeceras { normal: pn.clone(), pares: pp, primera: ppri };
        if let Some(s) = siguiente {
            let v = |e: &&E| e.atr("style:display") != Some("false");
            let (sc, sp) = (bloques(self, s.hijo("style:header").filter(v)), bloques(self, s.hijo("style:footer").filter(v)));
            p.cab = Cabeceras { primera: Some(cn.unwrap_or_default()), normal: sc, pares: bloques(self, s.hijo("style:header-left").filter(v)) };
            p.pie = Cabeceras { primera: Some(pn.unwrap_or_default()), normal: sp, pares: bloques(self, s.hijo("style:footer-left").filter(v)) };
        }
        self.en_estilos = false;
        // In ODF the header is inside the margin and pushes the text; in Word it sits in the margin.
        let lineas = |b: &Option<Vec<Bloque>>| b.as_ref().map_or(0, |b| b.len().max(1)) as f32;
        let con_cab = p.cab.normal.is_some() || p.cab.primera.as_ref().is_some_and(|b| !b.is_empty());
        if con_cab {
            let (alto, sep) = zona(pl, "style:header-style");
            let alto = alto.max(lineas(&p.cab.normal).min(4.) * 14.);
            p.dist_cab = mg[0];
            p.margen[0] = mg[0] + alto + sep;
        } else {
            p.dist_cab = (mg[0] / 2.).min(35.4);
        }
        let con_pie = p.pie.normal.is_some() || p.pie.primera.as_ref().is_some_and(|b| !b.is_empty());
        if con_pie {
            let (alto, sep) = zona(pl, "style:footer-style");
            let alto = alto.max(lineas(&p.pie.normal).min(4.) * 14.);
            p.dist_pie = mg[2];
            p.margen[2] = mg[2] + alto + sep;
        } else {
            p.dist_pie = (mg[2] / 2.).min(35.4);
        }
        p
    }
    fn layout(&self, n: &str) -> Option<&'a E> {
        self.raices_s.iter().flat_map(|r| r.elems()).find(|x| x.es("style:page-layout") && x.atr("style:name") == Some(n))
    }

    // ---------- Body ----------

    fn poner(&mut self, b: Vec<Bloque>) {
        self.secciones.last_mut().unwrap().bloques.extend(b);
    }
    /// A section starts: with another page, or with other columns on the same page.
    fn cortar(&mut self, pagina: Pagina, continua: bool) {
        let solo = self.secciones.len() == 1;
        let s = self.secciones.last_mut().unwrap();
        if s.bloques.is_empty() && solo && !continua {
            s.pagina = pagina;
            return;
        }
        if s.bloques.is_empty() {
            let c = s.continua;
            *s = Seccion { pagina, continua: continua && c, bloques: vec![] };
            return;
        }
        self.secciones.push(Seccion { pagina, continua, bloques: vec![] });
    }

    fn en_cuerpo(&mut self, c: &'a E) {
        match c.n.as_str() {
            "text:p" | "text:h" | "table:table" => {
                let fam = if c.n == "table:table" { "table" } else { "paragraph" };
                let est = c.atr(if fam == "table" { "table:style-name" } else { "text:style-name" }).and_then(|s| self.auto(fam, s));
                if let Some(m) = est.and_then(|e| e.atr("style:master-page-name")).filter(|m| !m.is_empty()) {
                    let mut p = self.pagina_de(m);
                    let props = est.and_then(|e| e.hijo(if fam == "table" { "style:table-properties" } else { "style:paragraph-properties" }));
                    p.inicio_num = props.and_then(|x| x.atr("style:page-number")).and_then(|n| n.parse().ok()).filter(|n| *n > 0);
                    self.pagina = p.clone();
                    self.cortar(p, false);
                }
                let b = self.bloque(c);
                self.poner(b);
            }
            "text:section" => {
                let cols = c
                    .atr("text:style-name")
                    .and_then(|s| self.auto("section", s).or_else(|| self.comunes.get(&("section", s)).copied()))
                    .and_then(|s| s.ruta(&["style:section-properties", "style:columns"]))
                    .map(|x| (x.atr("fo:column-count").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).clamp(1, 16), x.atr("fo:column-gap").and_then(medida)));
                let multi = cols.is_some_and(|c| c.0 > 1);
                if multi {
                    let mut p = self.pagina.clone();
                    p.inicio_num = None;
                    let (n, g) = cols.unwrap();
                    p.columnas = n;
                    p.espacio_col = g.unwrap_or(p.espacio_col);
                    self.cortar(p, true);
                }
                if c.atr("text:display") == Some("none") {
                    self.doc.avisar("Las secciones ocultas no se muestran.");
                } else {
                    for x in c.elems() {
                        self.en_cuerpo(x);
                    }
                }
                if multi {
                    let mut p = self.pagina.clone();
                    p.inicio_num = None;
                    self.cortar(p, true);
                }
            }
            "text:table-of-content" | "text:alphabetical-index" | "text:illustration-index" | "text:table-index" | "text:object-index" | "text:user-index" | "text:bibliography" => {
                self.doc.avisar("Los índices se ven como texto: no se actualizan.");
                if let Some(b) = c.hijo("text:index-body") {
                    for x in b.elems() {
                        if x.es("text:index-title") {
                            x.elems().for_each(|y| self.en_cuerpo(y));
                        } else {
                            self.en_cuerpo(x);
                        }
                    }
                }
            }
            "text:index-title" => c.elems().for_each(|y| self.en_cuerpo(y)),
            "draw:frame" | "draw:a" => {
                let mut v = vec![];
                self.en_linea(c, &Ctx::default(), &mut v, &mut true);
                self.sueltos.extend(v);
            }
            _ => {
                let b = self.bloque(c);
                self.poner(b);
            }
        }
    }

    /// Contents of a container (cell, note, header, box).
    fn bloques(&mut self, e: &'a E) -> Vec<Bloque> {
        let mut v = vec![];
        for c in e.elems() {
            v.extend(self.bloque(c));
        }
        if !self.sueltos.is_empty() && !self.en_estilos {
            // A frame at the end of a container needs a paragraph.
            if let Some(Bloque::P(p)) = v.last_mut() {
                p.ins.append(&mut self.sueltos);
            }
        }
        v
    }

    fn bloque(&mut self, c: &'a E) -> Vec<Bloque> {
        match c.n.as_str() {
            "text:p" | "text:h" => vec![Bloque::P(self.parrafo(c, None))],
            "text:list" => {
                let mut v = vec![];
                self.lista(c, 0, None, None, &mut v);
                v
            }
            "text:numbered-paragraph" => {
                let mut v = vec![];
                let l = c.atr("text:style-name").and_then(|s| self.lista_idx(s));
                let nivel = c.atr("text:level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 10) - 1;
                for x in c.elems().filter(|x| x.es("text:p") || x.es("text:h")) {
                    let en = l.map(|lista| EnLista { lista, instancia: self.instancia(lista, false), nivel, reinicio: None, sin_numero: false });
                    v.push(Bloque::P(self.parrafo(x, en)));
                }
                v
            }
            "table:table" => vec![Bloque::T(self.tabla(c))],
            "text:section" | "text:index-body" | "text:index-title" => self.bloques(c),
            "text:table-of-content" | "text:alphabetical-index" | "text:illustration-index" | "text:table-index" | "text:object-index" | "text:user-index" | "text:bibliography" => {
                self.doc.avisar("Los índices se ven como texto: no se actualizan.");
                c.hijo("text:index-body").map(|b| self.bloques(b)).unwrap_or_default()
            }
            "draw:frame" | "draw:a" => {
                let mut v = vec![];
                self.en_linea(c, &Ctx::default(), &mut v, &mut true);
                self.sueltos.extend(v);
                vec![]
            }
            "draw:custom-shape" if es_rotulo(c) => {
                let r = self.rotulo(c);
                self.sueltos.push(Ins::Rotulo(Box::new(r)));
                vec![]
            }
            "draw:custom-shape" | "draw:rect" | "draw:ellipse" | "draw:line" | "draw:g" | "draw:polygon" | "draw:path" | "draw:connector" | "draw:polyline" => {
                self.doc.avisar("Las formas de dibujo no se ven.");
                vec![]
            }
            _ => vec![],
        }
    }

    fn instancia(&mut self, lista: usize, seguir: bool) -> u32 {
        if seguir {
            if let Some(i) = self.ultima.get(&lista) {
                return *i;
            }
        }
        let i = self.sig_inst;
        self.sig_inst += 1;
        self.ultima.insert(lista, i);
        i
    }

    fn lista(&mut self, e: &'a E, nivel: u8, estilo: Option<String>, inst: Option<(usize, u32)>, v: &mut Vec<Bloque>) {
        let nombre = e.atr("text:style-name").map(String::from).or(estilo);
        let idx = match nombre.as_deref().and_then(|n| self.lista_idx(n)) {
            Some(i) => i,
            None => {
                // List without a style: plain bullets.
                if let Some(i) = self.listas.get(&(false, String::new())) {
                    *i
                } else {
                    let niveles = (0..10).map(|i| Nivel { formato: FormatoNum::Vineta, texto: "•".into(), izq: 18. * (i + 1) as f32, sangria: 18., ..Default::default() }).collect();
                    self.doc.listas.push(Lista { nombre: None, niveles });
                    let i = self.doc.listas.len() - 1;
                    self.listas.insert((false, String::new()), i);
                    i
                }
            }
        };
        let inst = match inst.filter(|x| x.0 == idx) {
            Some((_, i)) => i,
            None => {
                let i = if let Some(i) = e.atr("text:continue-list").and_then(|id| self.ids_lista.get(id)) {
                    let i = *i;
                    self.ultima.insert(idx, i);
                    i
                } else {
                    let seguir = e.atr("text:continue-numbering") == Some("true");
                    self.instancia(idx, seguir)
                };
                if let Some(id) = e.atr("xml:id") {
                    self.ids_lista.insert(id.to_string(), i);
                }
                i
            }
        };
        for it in e.elems() {
            let cabecera = it.es("text:list-header");
            if !cabecera && !it.es("text:list-item") {
                continue;
            }
            let mut inicio = it.atr("text:start-value").and_then(|s| s.parse::<u32>().ok());
            let mut primero = true;
            for x in it.elems() {
                match x.n.as_str() {
                    "text:p" | "text:h" => {
                        let en = EnLista { lista: idx, instancia: inst, nivel: nivel.min(9), reinicio: inicio.take(), sin_numero: cabecera || !primero };
                        primero = false;
                        v.push(Bloque::P(self.parrafo(x, Some(en))));
                    }
                    "text:list" => {
                        primero = false;
                        self.lista(x, nivel.saturating_add(1), nombre.clone(), Some((idx, inst)), v)
                    }
                    _ => v.extend(self.bloque(x)),
                }
            }
        }
    }

    /// Common style, paragraph and character formatting set by style `n` of a paragraph.
    fn estilo_p(&mut self, n: Option<&str>) -> (Option<String>, PropP, PropC, Option<&'a E>) {
        let Some(n) = n else {
            let e = self.comunes.contains_key(&("paragraph", "Standard")).then(|| "Standard".to_string());
            return (e, PropP::default(), PropC::default(), None);
        };
        if let Some(a) = self.auto("paragraph", n) {
            let padre = a.atr("style:parent-style-name").map(String::from);
            let tam = padre.as_deref().map_or(self.doc.defecto_c.tam.unwrap_or(12.), |p| self.tam_de(p, 0));
            let izq = self.izq_de(padre.as_deref(), 0);
            let mut pp = a.hijo("style:paragraph-properties").map(|p| self.pp_de(p, izq)).unwrap_or_default();
            pp.hyphenate = super::typography::odt_hyphenate(a.hijo("style:text-properties"));
            let pc = a.hijo("style:text-properties").map(|t| self.pc_de(t, tam)).unwrap_or_default();
            return (padre, pp, pc, Some(a));
        }
        (Some(n.to_string()), PropP::default(), PropC::default(), None)
    }

    fn parrafo(&mut self, e: &'a E, lista: Option<EnLista>) -> Parrafo {
        let (estilo, mut pp, pc, auto) = self.estilo_p(e.atr("text:style-name"));
        let mut lista = lista;
        // A paragraph with its own list style and no `text:list` around it is numbered too.
        if lista.is_none() {
            if let Some(l) = auto.and_then(|a| a.atr("style:list-style-name")).filter(|s| !s.is_empty()) {
                if let Some(i) = self.lista_idx(l) {
                    lista = Some(EnLista { lista: i, instancia: self.instancia(i, true), nivel: 0, reinicio: None, sin_numero: false });
                }
            }
        }
        if e.es("text:h") {
            let n = e.atr("text:outline-level").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).clamp(1, 9);
            let del_estilo = estilo.as_deref().and_then(|s| self.doc.estilo(s)).and_then(|s| s.pp.esquema);
            if del_estilo != Some(n) {
                pp.esquema = Some(n);
            }
        }
        let ctx = Ctx { estilo: None, pc: pc.clone() };
        let mut ins = std::mem::take(&mut self.sueltos);
        let mut esp = true;
        self.en_linea(e, &ctx, &mut ins, &mut esp);
        if let Some(s) = auto.and_then(|a| a.hijo("style:paragraph-properties")).and_then(|p| p.atr("fo:break-after")) {
            match s {
                "page" => ins.push(Ins::Salto(Salto::Pagina)),
                "column" => ins.push(Ins::Salto(Salto::Columna)),
                _ => {}
            }
        }
        if auto.and_then(|a| a.hijo("style:paragraph-properties")).and_then(|p| p.atr("fo:break-before")) == Some("column") {
            ins.insert(0, Ins::Salto(Salto::Columna));
        }
        let mut p = Parrafo { estilo, pp, pc, lista, ins };
        super::typography::odt_word_letters(&mut p);
        p
    }

    fn en_linea(&mut self, e: &'a E, ctx: &Ctx, o: &mut Vec<Ins>, esp: &mut bool) {
        for h in &e.h {
            match h {
                H::T(t) => {
                    let mut s = String::with_capacity(t.len());
                    for c in t.chars() {
                        if matches!(c, ' ' | '\t' | '\n' | '\r') {
                            if !*esp {
                                s.push(' ');
                                *esp = true;
                            }
                        } else {
                            s.push(c);
                            *esp = false;
                        }
                    }
                    texto(o, s, ctx);
                }
                H::E(x) => self.elemento(x, ctx, o, esp),
            }
        }
    }

    fn elemento(&mut self, x: &'a E, ctx: &Ctx, o: &mut Vec<Ins>, esp: &mut bool) {
        match x.n.as_str() {
            "text:span" => {
                let c = self.ctx_span(ctx, x.atr("text:style-name"));
                self.en_linea(x, &c, o, esp);
            }
            "text:s" => {
                let n = x.atr("text:c").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, 1000);
                texto(o, " ".repeat(n), ctx);
                *esp = false;
            }
            "text:tab" => {
                o.push(Ins::Tab { pc: ctx.pc.clone() });
                *esp = false;
            }
            "text:line-break" => {
                o.push(Ins::Salto(Salto::Linea));
                *esp = false;
            }
            "text:soft-page-break" | "office:binary-data" | "text:bookmark-ref-start" => {}
            "text:a" => {
                let mut c = ctx.clone();
                if c.estilo.is_none() {
                    c.estilo = x.atr("text:style-name").filter(|s| self.comunes.contains_key(&("text", *s))).map(String::from);
                }
                let destino = x.atr("xlink:href").unwrap_or("").to_string();
                o.push(Ins::EnlaceIni(destino));
                self.en_linea(x, &c, o, esp);
                o.push(Ins::EnlaceFin);
            }
            "text:bookmark" | "text:reference-mark" => {
                let n = x.atr("text:name").unwrap_or("").to_string();
                o.push(Ins::MarcaIni(n.clone()));
                o.push(Ins::MarcaFin(n));
            }
            "text:bookmark-start" | "text:reference-mark-start" => o.push(Ins::MarcaIni(x.atr("text:name").unwrap_or("").to_string())),
            "text:bookmark-end" | "text:reference-mark-end" => o.push(Ins::MarcaFin(x.atr("text:name").unwrap_or("").to_string())),
            "text:note" => {
                let final_ = x.atr("text:note-class") == Some("endnote");
                let cuerpo = x.hijo("text:note-body").map(|b| self.bloques(b)).unwrap_or_default();
                o.push(Ins::Nota { final_, cuerpo, pc: ctx.pc.clone() });
                *esp = false;
            }
            "draw:frame" => {
                if let Some(i) = self.marco(x) {
                    o.push(i);
                }
            }
            "draw:a" => {
                // Image with a link: the image is kept.
                for y in x.elems() {
                    self.elemento(y, ctx, o, esp);
                }
            }
            "draw:custom-shape" if es_rotulo(x) => o.push(Ins::Rotulo(Box::new(self.rotulo(x)))),
            "draw:custom-shape" | "draw:rect" | "draw:ellipse" | "draw:line" | "draw:g" | "draw:polygon" | "draw:path" | "draw:connector" | "draw:polyline" | "draw:circle" | "draw:measure" => {
                self.doc.avisar("Las formas de dibujo no se ven.");
            }
            "office:annotation" => {
                let autor = x.hijo("dc:creator").map(|t| t.texto()).unwrap_or_default();
                let fecha = x.hijo("dc:date").map(|t| t.texto()).unwrap_or_default();
                let iniciales = x.hijo("meta:creator-initials").or(x.hijo("loext:sender-initials")).map(|t| t.texto()).unwrap_or_default();
                let mut b = vec![];
                for y in x.elems().filter(|y| y.es("text:p") || y.es("text:list") || y.es("text:h")) {
                    b.extend(self.bloque(y));
                }
                self.doc.comentarios.push(Comentario { autor, iniciales, fecha, bloques: b });
                let i = self.doc.comentarios.len() - 1;
                o.push(Ins::ComentIni(i));
                match x.atr("office:name") {
                    Some(n) => {
                        self.comentarios.insert(n.to_string(), i);
                    }
                    None => o.push(Ins::ComentFin(i)),
                }
            }
            "office:annotation-end" => {
                if let Some(i) = x.atr("office:name").and_then(|n| self.comentarios.remove(n)) {
                    o.push(Ins::ComentFin(i));
                }
            }
            "text:change-start" | "text:change" => {
                let Some(r) = x.atr("text:change-id").and_then(|i| self.cambios.get(i).copied()) else { return };
                let (tipo, d) = if let Some(d) = r.hijo("text:insertion") {
                    (TipoCambio::Insercion, d)
                } else if let Some(d) = r.hijo("text:deletion") {
                    (TipoCambio::Borrado, d)
                } else {
                    return;
                };
                let info = d.hijo("office:change-info");
                let autor = info.and_then(|i| i.hijo("dc:creator")).map(|t| t.texto()).unwrap_or_default();
                let fecha = info.and_then(|i| i.hijo("dc:date")).map(|t| t.texto()).unwrap_or_default();
                let id = self.sig_cambio;
                self.sig_cambio += 1;
                if x.es("text:change") {
                    if tipo != TipoCambio::Borrado {
                        return;
                    }
                    o.push(Ins::CambioIni { id, tipo, autor, fecha });
                    // The deleted text, concatenated: deleted paragraphs are joined with a space.
                    let mut primero = true;
                    for p in d.elems().filter(|p| p.es("text:p") || p.es("text:h")) {
                        if !primero {
                            texto(o, " ".into(), ctx);
                        }
                        primero = false;
                        let mut e2 = true;
                        self.en_linea(p, ctx, o, &mut e2);
                    }
                    o.push(Ins::CambioFin(id));
                } else if tipo == TipoCambio::Insercion {
                    self.abiertos.push((x.atr("text:change-id").unwrap_or("").to_string(), id));
                    o.push(Ins::CambioIni { id, tipo, autor, fecha });
                }
            }
            "text:change-end" => {
                let k = x.atr("text:change-id").unwrap_or("");
                if let Some(p) = self.abiertos.iter().position(|a| a.0 == k) {
                    let (_, id) = self.abiertos.remove(p);
                    o.push(Ins::CambioFin(id));
                }
            }
            "text:page-number" => campo(o, Campo::Pagina, x, ctx),
            "text:page-count" => campo(o, Campo::Paginas, x, ctx),
            "text:date" | "text:time" if x.atr("text:fixed") == Some("true") => texto(o, x.texto(), ctx),
            "text:date" => campo(o, Campo::Fecha, x, ctx),
            "text:time" => campo(o, Campo::Hora, x, ctx),
            "text:title" => campo(o, Campo::Titulo, x, ctx),
            "text:subject" => campo(o, Campo::Asunto, x, ctx),
            "text:initial-creator" | "text:author-name" | "text:creator" => campo(o, Campo::Autor, x, ctx),
            "text:file-name" => campo(o, Campo::Archivo, x, ctx),
            "text:word-count" => campo(o, Campo::Palabras, x, ctx),
            "text:sequence" => match x.atr("text:name").and_then(super::docx_leer::nombre_secuencia) {
                Some(n) => campo(o, Campo::Secuencia(n), x, ctx),
                None => self.en_linea(x, ctx, o, esp),
            },
            "text:ruby" => {
                if let Some(b) = x.hijo("text:ruby-base") {
                    self.en_linea(b, ctx, o, esp);
                }
            }
            "text:hidden-text" | "text:hidden-paragraph" | "text:alphabetical-index-mark-end" | "text:toc-mark-end" | "text:user-index-mark-end" => {}
            "text:alphabetical-index-mark" | "text:toc-mark" | "text:user-index-mark" => {}
            "draw:object" | "draw:object-ole" => {}
            "text:sequence-decls" | "text:variable-decls" | "text:user-field-decls" | "office:forms" | "text:tracked-changes" => {}
            _ => self.en_linea(x, ctx, o, esp),
        }
    }

    fn ctx_span(&mut self, ctx: &Ctx, n: Option<&str>) -> Ctx {
        let mut c = ctx.clone();
        let Some(n) = n else { return c };
        if let Some(a) = self.auto("text", n) {
            if let Some(p) = a.atr("style:parent-style-name") {
                c.estilo = Some(p.to_string());
            }
            let base = c.pc.tam.unwrap_or(self.doc.defecto_c.tam.unwrap_or(12.));
            if let Some(t) = a.hijo("style:text-properties") {
                let p = self.pc_de(t, base);
                c.pc.encima(&p);
            }
        } else if self.comunes.contains_key(&("text", n)) {
            c.estilo = Some(n.to_string());
        }
        c
    }

    // ---------- Frames ----------

    /// Where a frame or shape goes, from its anchor and its graphic style.
    fn ancla_de(&self, f: &'a E) -> Option<Ancla> {
        let ancla_t = f.atr("text:anchor-type").unwrap_or("paragraph");
        let g = f.atr("draw:style-name").and_then(|s| self.estilo_e("graphic", s));
        let gp = g.and_then(|g| g.hijo("style:graphic-properties"));
        let ga = |k: &str| gp.and_then(|p| p.atr(k));
        if ancla_t == "as-char" {
            return None;
        }
        {
            let pagina = ancla_t == "page";
            let rel_h = match ga("style:horizontal-rel") {
                Some("page" | "page-start-margin" | "page-end-margin") => RelH::Pagina,
                Some("page-content") => RelH::Margen,
                Some("char") => RelH::Caracter,
                Some(_) => RelH::Columna,
                None if pagina => RelH::Pagina,
                None => RelH::Columna,
            };
            let rel_v = match ga("style:vertical-rel") {
                Some("page") => RelV::Pagina,
                Some("page-content") => RelV::Margen,
                Some("line" | "char" | "baseline" | "text") => RelV::Linea,
                Some(_) => RelV::Parrafo,
                None if pagina => RelV::Pagina,
                None => RelV::Parrafo,
            };
            let alin_h = match ga("style:horizontal-pos") {
                Some("left" | "inside") => Some(AlinH::Izq),
                Some("center") => Some(AlinH::Centro),
                Some("right" | "outside") => Some(AlinH::Der),
                _ => None,
            };
            let alin_v = match ga("style:vertical-pos") {
                Some("top") => Some(AlinV::Arriba),
                Some("middle") => Some(AlinV::Centro),
                Some("bottom" | "below") => Some(AlinV::Abajo),
                _ => None,
            };
            let ajuste = match ga("style:wrap") {
                Some("run-through") if ga("style:run-through") == Some("background") => Ajuste::Detras,
                Some("run-through") => Ajuste::Delante,
                Some("none") | None => Ajuste::ArribaAbajo,
                Some(_) => Ajuste::Cuadrado,
            };
            let margen = ["fo:margin-left", "fo:margin-right", "fo:margin-top", "fo:margin-bottom"].iter().filter_map(|k| ga(k).and_then(medida)).fold(0f32, f32::max);
            Some(Ancla { x: f.atr("svg:x").and_then(medida).unwrap_or(0.), y: f.atr("svg:y").and_then(medida).unwrap_or(0.), rel_h, rel_v, alin_h, alin_v, ajuste, margen })
        }
    }

    /// Fontwork text (LibreOffice's watermark).
    fn rotulo(&self, f: &'a E) -> Rotulo {
        let g = f.atr("draw:style-name").and_then(|s| self.estilo_e("graphic", s));
        let gp = g.and_then(|g| g.hijo("style:graphic-properties"));
        let ga = |k: &str| gp.and_then(|p| p.atr(k));
        let texto: String = f.hijos("text:p").map(|p| p.texto()).collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(500).collect();
        // The font: in the text style of the shape or of its paragraph.
        let fuente = [f.atr("draw:text-style-name"), f.hijo("text:p").and_then(|p| p.atr("text:style-name"))]
            .into_iter()
            .flatten()
            .filter_map(|n| self.estilo_e("paragraph", n))
            .filter_map(|e| e.hijo("style:text-properties"))
            .find_map(|t| t.atr("style:font-name").map(|n| self.fuente(n)).or(t.atr("fo:font-family").map(|f| f.trim_matches(['\'', '"']).to_string())))
            .unwrap_or_else(|| "Liberation Sans".into());
        let color = ga("draw:fill-color").and_then(hex).unwrap_or_else(|| "C0C0C0".into());
        let opacidad = ga("draw:opacity").and_then(|o| o.trim_end_matches('%').parse::<f32>().ok()).filter(|o| o.is_finite()).map_or(1., |o| (o / 100.).clamp(0., 1.));
        let ancho = f.atr("svg:width").and_then(medida).unwrap_or(200.).clamp(1., 5000.);
        let alto = f.atr("svg:height").and_then(medida).unwrap_or(50.).clamp(1., 5000.);
        let mut ancla = self.ancla_de(f);
        let mut giro = 0.;
        if let Some(t) = f.atr("draw:transform") {
            let num = |k: &str| t.split(k).nth(1).and_then(|r| r.trim_start().strip_prefix('(')).and_then(|r| r.split(')').next());
            let rad = num("rotate").and_then(|r| r.trim().parse::<f32>().ok()).filter(|r| r.is_finite()).unwrap_or(0.);
            giro = rad.to_degrees();
            if giro > 180. {
                giro -= 360.;
            }
            // Without alignment the place is in the translation, of the turned box.
            if let (Some(a), Some(tr)) = (ancla.as_mut(), num("translate")) {
                let v: Vec<f32> = tr.split_whitespace().filter_map(medida).collect();
                if let [tx, ty] = v[..] {
                    let (sn, cs) = rad.sin_cos();
                    let (cx, cy) = (ancho / 2., alto / 2.);
                    a.x = tx - cx + (cx * cs + cy * sn);
                    a.y = ty - cy + (-cx * sn + cy * cs);
                }
            }
        }
        let marca_agua = f.atr("draw:name").is_some_and(|n| n.starts_with("PowerPlusWaterMarkObject"));
        Rotulo { texto, fuente, color, opacidad, giro, ancho, alto, ancla, marca_agua }
    }

    fn marco(&mut self, f: &'a E) -> Option<Ins> {
        let g = f.atr("draw:style-name").and_then(|s| self.estilo_e("graphic", s));
        let gp = g.and_then(|g| g.hijo("style:graphic-properties"));
        let ga = |k: &str| gp.and_then(|p| p.atr(k));
        let tb = f.hijo("draw:text-box");
        let ancho = f.atr("svg:width").or(f.atr("fo:min-width")).or(tb.and_then(|t| t.atr("fo:min-width"))).and_then(medida).unwrap_or(72.).clamp(1., 5000.);
        let alto = f.atr("svg:height").or(f.atr("fo:min-height")).or(tb.and_then(|t| t.atr("fo:min-height"))).and_then(medida).unwrap_or(36.).clamp(1., 5000.);
        let ancla = self.ancla_de(f);
        let descr = f.hijo("svg:desc").or(f.hijo("svg:title")).map(|d| d.texto()).unwrap_or_default();
        if let Some(t) = tb {
            let en = self.en_estilos;
            let bloques = self.bloques(t);
            self.en_estilos = en;
            let fondo = ga("fo:background-color").and_then(hex).or_else(|| if ga("draw:fill") == Some("solid") { ga("draw:fill-color").and_then(hex) } else { None });
            let borde = ga("fo:border").and_then(borde);
            return Some(Ins::Cuadro(Box::new(Cuadro { ancho, alto, ancla, fondo, borde, bloques })));
        }
        if let Some(i) = super::formulas::de_marco(f, self.q.as_mut()) {
            return Some(i);
        }
        // Among several versions of the image, the one we know how to paint.
        let imgs: Vec<&E> = f.hijos("draw:image").collect();
        let img = imgs.iter().find(|i| !es_svg(i.atr("xlink:href").unwrap_or(""))).or(imgs.first()).copied();
        if f.hijo("draw:object").is_some() || f.hijo("draw:object-ole").is_some() {
            self.doc.avisar("Los objetos incrustados (gráficos, fórmulas) se ven como imagen fija.");
        }
        let img = match img {
            Some(i) => i,
            None => {
                if f.hijo("draw:object").is_some() || f.hijo("draw:object-ole").is_some() {
                    self.doc.avisar("Algunos objetos incrustados no se ven.");
                }
                return None;
            }
        };
        let medio = self.medio(img)?;
        let washout = ga("draw:color-mode") == Some("watermark");
        Some(Ins::Imagen(Imagen { medio, ancho, alto, ancla, descr, washout }))
    }

    fn medio(&mut self, img: &E) -> Option<usize> {
        if let Some(b) = img.hijo("office:binary-data") {
            let datos = base64(&b.texto())?;
            return Some(self.poner_medio(datos, None));
        }
        let href = img.atr("xlink:href")?.trim_start_matches("./");
        if let Some(i) = self.medios.get(href) {
            return Some(*i);
        }
        if href.contains("://") || href.starts_with('/') || href.starts_with("..") {
            self.doc.avisar("Las imágenes enlazadas fuera del documento no se ven.");
            return None;
        }
        let datos = self.q.as_mut()?.parte(href).ok()?;
        let i = self.poner_medio(datos, Some(href));
        self.medios.insert(href.to_string(), i);
        Some(i)
    }
    fn poner_medio(&mut self, datos: Vec<u8>, ruta: Option<&str>) -> usize {
        let ext = extension(&datos).map(String::from).or_else(|| ruta.and_then(|r| r.rsplit_once('.')).map(|x| x.1.to_ascii_lowercase())).unwrap_or_else(|| "png".into());
        let n = self.doc.medios.len() + 1;
        self.doc.medios.push((format!("imagen{n}.{ext}"), datos));
        n - 1
    }

    // ---------- Tables ----------

    fn tabla(&mut self, t: &'a E) -> Tabla {
        let mut r = Tabla::default();
        let ts = t.atr("table:style-name").and_then(|s| self.estilo_e("table", s)).and_then(|s| s.hijo("style:table-properties"));
        if let Some(p) = ts {
            r.ancho = p.atr("style:width").and_then(medida);
            r.alin = match p.atr("table:align") {
                Some("center") => Some(Alin::Centro),
                Some("right") => Some(Alin::Der),
                Some("left") => Some(Alin::Izq),
                _ => None,
            };
            r.sangria = p.atr("fo:margin-left").and_then(medida).filter(|m| *m != 0.);
            r.fondo = p.atr("fo:background-color").and_then(hex);
        }
        let mut cols: Vec<(Option<f32>, Option<f32>)> = vec![];
        let mut filas: Vec<(&'a E, bool)> = vec![];
        self.recoger(t, &mut cols, &mut filas, false);
        let total = r.ancho.unwrap_or(0.);
        let suma_rel: f32 = cols.iter().filter_map(|c| c.1).sum();
        r.columnas = cols
            .iter()
            .map(|(a, rel)| match (a, rel) {
                (Some(a), _) => *a,
                (None, Some(x)) if suma_rel > 0. && total > 0. => total * x / suma_rel,
                _ => 0.,
            })
            .collect();
        let mut pend: Vec<(u32, u32)> = vec![];
        let mut n_filas = 0;
        for (f, cab) in filas {
            let rep = f.atr("table:number-rows-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_REPETIDAS);
            for _ in 0..rep {
                n_filas += 1;
                if n_filas > MAX_REPETIDAS * 8 || self.celdas > MAX_CELDAS {
                    self.doc.avisar("Una tabla tiene demasiadas filas: se ha cortado.");
                    break;
                }
                let fila = self.fila(f, cab, &mut pend);
                r.filas.push(fila);
            }
        }
        // No column widths: the width (or the page's) is shared out.
        let n = r.filas.iter().map(|f| f.celdas.iter().map(|c| c.span as usize).sum::<usize>()).max().unwrap_or(0).max(r.columnas.len());
        if r.columnas.len() < n {
            r.columnas.resize(n, 0.);
        }
        if r.columnas.iter().any(|c| *c <= 0.) {
            let util = self.pagina.ancho - self.pagina.margen[1] - self.pagina.margen[3];
            let dado: f32 = r.columnas.iter().filter(|c| **c > 0.).sum();
            let faltan = r.columnas.iter().filter(|c| **c <= 0.).count() as f32;
            let resto = (r.ancho.unwrap_or(util) - dado).max(faltan * 20.) / faltan.max(1.);
            r.columnas.iter_mut().filter(|c| **c <= 0.).for_each(|c| *c = resto);
        }
        r
    }
    fn recoger(&self, t: &'a E, cols: &mut Vec<(Option<f32>, Option<f32>)>, filas: &mut Vec<(&'a E, bool)>, cab: bool) {
        for x in t.elems() {
            match x.n.as_str() {
                "table:table-column" => {
                    let n = x.atr("table:number-columns-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_REPETIDAS);
                    let p = x.atr("table:style-name").and_then(|s| self.estilo_e("table-column", s)).and_then(|s| s.hijo("style:table-column-properties"));
                    let a = p.and_then(|p| p.atr("style:column-width")).and_then(medida);
                    let rel = p.and_then(|p| p.atr("style:rel-column-width")).and_then(|r| r.trim_end_matches('*').parse::<f32>().ok());
                    for _ in 0..n.min(MAX_REPETIDAS.saturating_sub(cols.len())) {
                        cols.push((a, rel));
                    }
                }
                "table:table-columns" | "table:table-header-columns" | "table:table-column-group" => self.recoger(x, cols, filas, cab),
                "table:table-row" => filas.push((x, cab)),
                "table:table-header-rows" => self.recoger(x, cols, filas, true),
                "table:table-rows" | "table:table-row-group" => self.recoger(x, cols, filas, cab),
                _ => {}
            }
        }
    }
    fn fila(&mut self, f: &'a E, cab: bool, pend: &mut Vec<(u32, u32)>) -> Fila {
        let mut fila = Fila { cabecera: cab, ..Default::default() };
        if let Some(p) = f.atr("table:style-name").and_then(|s| self.estilo_e("table-row", s)).and_then(|s| s.hijo("style:table-row-properties")) {
            fila.alto = p.atr("style:row-height").and_then(medida).map(|a| (a, true)).or_else(|| p.atr("style:min-row-height").and_then(medida).map(|a| (a, false)));
            fila.no_partir = p.atr("fo:keep-together") == Some("always");
        }
        let mut col = 0usize;
        let mut saltar = 0u32;
        for c in f.elems() {
            let cubierta = c.es("table:covered-table-cell");
            if !cubierta && !c.es("table:table-cell") {
                continue;
            }
            let rep = c.atr("table:number-columns-repeated").and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_REPETIDAS);
            for _ in 0..rep {
                if col >= MAX_REPETIDAS || self.celdas > MAX_CELDAS {
                    break;
                }
                self.celdas += 1;
                if pend.len() <= col {
                    pend.resize(col + 1, (0, 0));
                }
                if cubierta {
                    if saltar > 0 {
                        saltar -= 1;
                    } else if pend[col].0 > 0 {
                        let span = pend[col].1.max(1);
                        pend[col].0 -= 1;
                        fila.celdas.push(Celda { span, vmerge: VMerge::Sigue, ..self.formato_celda(None) });
                        saltar = span - 1;
                    }
                    col += 1;
                    continue;
                }
                let cs = c.atr("table:number-columns-spanned").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).clamp(1, 64);
                let rs = c.atr("table:number-rows-spanned").and_then(|n| n.parse::<u32>().ok()).unwrap_or(1).clamp(1, 10_000);
                let mut celda = self.formato_celda(c.atr("table:style-name"));
                celda.span = cs;
                if rs > 1 {
                    celda.vmerge = VMerge::Inicio;
                    pend[col] = (rs - 1, cs);
                }
                celda.bloques = self.bloques(c);
                if celda.bloques.is_empty() {
                    celda.bloques.push(Bloque::P(Parrafo::default()));
                }
                fila.celdas.push(celda);
                saltar = cs - 1;
                col += 1;
            }
        }
        // Merged cells that continue downwards copy the formatting of the top one when written.
        fila
    }
    fn formato_celda(&self, n: Option<&str>) -> Celda {
        let mut c = Celda::default();
        let Some(p) = n.and_then(|s| self.estilo_e("table-cell", s)).and_then(|s| s.hijo("style:table-cell-properties")) else { return c };
        c.fondo = p.atr("fo:background-color").and_then(hex);
        c.bordes = bordes_de(p).unwrap_or_default();
        let r = |k: &str| p.atr(k).or(p.atr("fo:padding")).and_then(medida);
        if p.atr("fo:padding").is_some() || p.atr("fo:padding-top").is_some() || p.atr("fo:padding-left").is_some() {
            c.relleno = Some([r("fo:padding-top").unwrap_or(0.), r("fo:padding-bottom").unwrap_or(0.), r("fo:padding-left").unwrap_or(0.), r("fo:padding-right").unwrap_or(0.)]);
        }
        c.valign = match p.atr("style:vertical-align") {
            Some("middle") => Some(VAlin::Centro),
            Some("bottom") => Some(VAlin::Abajo),
            Some("top") => Some(VAlin::Arriba),
            _ => None,
        };
        c
    }
}

fn texto(o: &mut Vec<Ins>, s: String, ctx: &Ctx) {
    if s.is_empty() {
        return;
    }
    if let Some(Ins::Texto { t, estilo, pc }) = o.last_mut() {
        if *estilo == ctx.estilo && *pc == ctx.pc {
            t.push_str(&s);
            return;
        }
    }
    o.push(Ins::Texto { t: s, estilo: ctx.estilo.clone(), pc: ctx.pc.clone() });
}
fn campo(o: &mut Vec<Ins>, c: Campo, x: &E, ctx: &Ctx) {
    o.push(Ins::Campo { campo: c, texto: x.texto(), pc: ctx.pc.clone() });
}

/// `Heading_20_1` → `Heading 1`.
pub fn decodificar(s: &str) -> String {
    let mut o = String::new();
    let mut r = s;
    while let Some(i) = r.find('_') {
        o.push_str(&r[..i]);
        let resto = &r[i + 1..];
        match resto.find('_').and_then(|f| u32::from_str_radix(&resto[..f], 16).ok().and_then(char::from_u32).map(|c| (f, c))) {
            Some((f, c)) if f <= 6 => {
                o.push(c);
                r = &resto[f + 1..];
            }
            _ => {
                o.push('_');
                r = resto;
            }
        }
    }
    o.push_str(r);
    o
}

fn tamano(s: &str, base: f32) -> Option<f32> {
    if let Some(p) = s.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|v| base * v / 100.).filter(|v| *v > 0. && *v < 2000.);
    }
    medida(s).filter(|v| *v > 0. && *v < 2000.)
}

pub fn hex(s: &str) -> Option<String> {
    let h = s.trim().strip_prefix('#')?;
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

/// `0.06pt solid #000000`.
pub fn borde(s: &str) -> Option<Borde> {
    if s.trim() == "none" || s.trim().is_empty() {
        return None;
    }
    let mut b = Borde { ancho: 0.5, estilo: EstiloBorde::Simple, color: "000000".into(), espacio: 0. };
    for p in s.split_whitespace() {
        if let Some(c) = hex(p) {
            b.color = c;
        } else if let Some(m) = medida(p) {
            b.ancho = m;
        } else {
            match p {
                "thin" => b.ancho = 0.5,
                "medium" => b.ancho = 1.5,
                "thick" => b.ancho = 3.,
                "double" | "double-thin" => b.estilo = EstiloBorde::Doble,
                "dotted" => b.estilo = EstiloBorde::Puntos,
                "dashed" | "dash-dot" | "dash-dot-dot" => b.estilo = EstiloBorde::Rayas,
                "none" | "hidden" => return None,
                _ => {}
            }
        }
    }
    Some(b)
}
fn bordes_de(p: &E) -> Option<Bordes> {
    let todo = p.atr("fo:border");
    let mut r: Bordes = Default::default();
    let mut alguno = false;
    for (i, k) in ["fo:border-top", "fo:border-bottom", "fo:border-left", "fo:border-right"].iter().enumerate() {
        if let Some(v) = p.atr(k).or(todo) {
            alguno = true;
            let mut b = borde(v);
            let pad = ["fo:padding-top", "fo:padding-bottom", "fo:padding-left", "fo:padding-right"][i];
            if let Some(b) = &mut b {
                b.espacio = p.atr(pad).or(p.atr("fo:padding")).and_then(medida).unwrap_or(0.);
            }
            r[i] = Some(b);
        }
    }
    alguno.then_some(r)
}

fn es_svg(h: &str) -> bool {
    h.to_ascii_lowercase().ends_with(".svg") || h.to_ascii_lowercase().ends_with(".svm") || h.to_ascii_lowercase().ends_with(".wmf") || h.to_ascii_lowercase().ends_with(".emf")
}
/// Extension from the first bytes.
pub fn extension(b: &[u8]) -> Option<&'static str> {
    Some(if b.starts_with(b"\x89PNG") {
        "png"
    } else if b.starts_with(&[0xFF, 0xD8]) {
        "jpeg"
    } else if b.starts_with(b"GIF8") {
        "gif"
    } else if b.starts_with(b"BM") {
        "bmp"
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        "tiff"
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        "webp"
    } else if b.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) {
        "wmf"
    } else if b.get(40..44) == Some(b" EMF") {
        "emf"
    } else {
        let s = String::from_utf8_lossy(&b[..b.len().min(256)]);
        if s.contains("<svg") || s.trim_start().starts_with("<?xml") {
            "svg"
        } else {
            return None;
        }
    })
}

pub fn base64(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut n = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((acc >> n) as u8);
        }
    }
    Some(o)
}

/// A custom shape that is fontwork text (watermarks).
fn es_rotulo(e: &E) -> bool {
    e.hijo("draw:enhanced-geometry").is_some_and(|g| g.atr("draw:type").is_some_and(|t| t.starts_with("fontwork")) || g.atr("draw:text-path") == Some("true"))
}
