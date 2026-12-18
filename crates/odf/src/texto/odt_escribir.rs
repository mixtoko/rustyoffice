//! Neutral model to ODT.
use super::docx_escribir::CONOCIDOS;
use super::dom::esc;
use super::modelo::*;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
const ESPACIOS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" office:version=\"1.3\"";

/// Automatic styles without repeats: the same formatting gets the same name.
#[derive(Default)]
struct Pool {
    xml: String,
    claves: HashMap<String, String>,
    n: usize,
}
impl Pool {
    fn poner(&mut self, familia: &str, prefijo: &str, padre: Option<&str>, resto: &str, cuerpo: &str) -> String {
        let clave = format!("{familia}|{padre:?}|{resto}|{cuerpo}");
        if let Some(n) = self.claves.get(&clave) {
            return n.clone();
        }
        self.n += 1;
        let n = format!("{prefijo}{}", self.n);
        let p = padre.map(|p| format!(" style:parent-style-name=\"{}\"", esc(p))).unwrap_or_default();
        let _ = write!(self.xml, "<style:style style:name=\"{n}\" style:family=\"{familia}\"{p}{resto}>{cuerpo}</style:style>");
        self.claves.insert(clave, n.clone());
        n
    }
}

struct Esc<'a> {
    d: &'a Doc,
    nombres: HashMap<String, String>,
    fuentes: BTreeSet<String>,
    /// Sequences used (captions), declared at the start of the text.
    secuencias: BTreeSet<String>,
    autos_c: Pool,
    autos_s: Pool,
    en_estilos: bool,
    listas: Vec<String>,
    esquema: Option<usize>,
    inst_ids: HashMap<u32, String>,
    sig_lista: u32,
    n_notas: u32,
    n_finales: u32,
    cambios: String,
    sig_cambio: u32,
    medios: HashMap<usize, String>,
    sig_marco: u32,
    /// MathML of each formula object, in order.
    formulas: Vec<Vec<u8>>,
    sig_tabla: u32,
    sig_seccion: u32,
    sig_coment: u32,
    /// Page that the next paragraph or table must start, and its first number.
    maestra: Option<(String, Option<u32>)>,
    /// Page or column break left at the end of a paragraph.
    salto: Option<Salto>,
    maestras: Vec<(Pagina, String)>,
    coment_abiertos: HashMap<usize, String>,
    insercion: Option<u32>,
    /// Width and height of the text area of the page whose headers are being written.
    area: (f32, f32),
}

pub fn escribir(d: &Doc) -> Result<Vec<u8>, String> {
    let mut e = Esc {
        d,
        nombres: HashMap::new(),
        fuentes: BTreeSet::new(),
        secuencias: BTreeSet::new(),
        autos_c: Pool::default(),
        autos_s: Pool::default(),
        en_estilos: false,
        listas: vec![],
        esquema: None,
        inst_ids: HashMap::new(),
        sig_lista: 1,
        n_notas: 0,
        n_finales: 0,
        cambios: String::new(),
        sig_cambio: 1,
        medios: HashMap::new(),
        sig_marco: 1,
        formulas: vec![],
        sig_tabla: 1,
        sig_seccion: 1,
        sig_coment: 1,
        maestra: None,
        salto: None,
        maestras: vec![],
        coment_abiertos: HashMap::new(),
        insercion: None,
        area: (481.9, 728.5),
    };
    e.poner_nombres();
    e.buscar_esquema();
    // Pages first: their headers use the automatic styles of styles.xml.
    let mut paginas = String::new();
    let mut maestras = String::new();
    for s in &d.secciones {
        e.maestra_de(&s.pagina, &mut paginas, &mut maestras);
    }
    let mut cuerpo = String::with_capacity(1 << 16);
    for (i, s) in d.secciones.iter().enumerate() {
        if i == 0 || !s.continua {
            let m = e.maestra_de(&s.pagina, &mut paginas, &mut maestras);
            e.maestra = Some((m, s.pagina.inicio_num));
        }
        let mut b = String::new();
        e.bloques(&s.bloques, &mut b);
        if e.maestra.is_some() {
            // Empty section: a paragraph to carry the page.
            let mut p = String::new();
            e.parrafo(&Parrafo::default(), &mut p);
            b = p + &b;
        }
        if s.continua && s.pagina.columnas > 1 {
            let st = e.autos_c.poner("section", "Sect", None, "", &format!("<style:section-properties text:dont-balance-text-columns=\"false\"><style:columns fo:column-count=\"{}\" fo:column-gap=\"{}\"/></style:section-properties>", s.pagina.columnas, pt(s.pagina.espacio_col)));
            let n = e.sig_seccion;
            e.sig_seccion += 1;
            let _ = write!(cuerpo, "<text:section text:style-name=\"{st}\" text:name=\"Sección{n}\">{b}</text:section>");
        } else {
            cuerpo.push_str(&b);
        }
    }
    let estilos_comunes = e.comunes();
    let fuentes: String = e.fuentes.iter().map(|f| format!("<style:font-face style:name=\"{0}\" svg:font-family=\"{1}\"/>", esc(f), esc(&if f.contains(' ') { format!("'{f}'") } else { f.clone() }))).collect();
    let cambios = if e.cambios.is_empty() { String::new() } else { format!("<text:tracked-changes text:track-changes=\"false\">{}</text:tracked-changes>", e.cambios) };
    let cambios = if e.secuencias.is_empty() {
        cambios
    } else {
        let d: String = e.secuencias.iter().map(|n| format!("<text:sequence-decl text:display-outline-level=\"0\" text:name=\"{}\"/>", esc(n))).collect();
        format!("<text:sequence-decls>{d}</text:sequence-decls>{cambios}")
    };
    let contenido = format!(
        "{X}<office:document-content {ESPACIOS}><office:font-face-decls>{fuentes}</office:font-face-decls><office:automatic-styles>{}</office:automatic-styles><office:body><office:text>{cambios}{cuerpo}</office:text></office:body></office:document-content>",
        e.autos_c.xml
    );
    let estilos = format!(
        "{X}<office:document-styles {ESPACIOS}><office:font-face-decls>{fuentes}</office:font-face-decls><office:styles>{estilos_comunes}</office:styles><office:automatic-styles>{paginas}{}</office:automatic-styles><office:master-styles>{maestras}</office:master-styles></office:document-styles>",
        e.autos_s.xml
    );
    let mut meta = format!("{X}<office:document-meta {ESPACIOS}><office:meta><meta:generator>Oficina</meta:generator>");
    if let Some(t) = &d.titulo {
        let _ = write!(meta, "<dc:title>{}</dc:title>", esc(t));
    }
    if let Some(t) = &d.autor {
        let _ = write!(meta, "<meta:initial-creator>{}</meta:initial-creator>", esc(t));
    }
    meta.push_str("</office:meta></office:document-meta>");
    let ajustes = format!("{X}<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.3\"><office:settings><config:config-item-set config:name=\"ooo:configuration-settings\"><config:config-item config:name=\"TabsRelativeToIndent\" config:type=\"boolean\">false</config:config-item></config:config-item-set></office:settings></office:document-settings>");
    let mut manifiesto = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>");
    let mut partes: Vec<(String, Vec<u8>)> = vec![("mimetype".into(), b"application/vnd.oasis.opendocument.text".to_vec())];
    for n in ["content.xml", "styles.xml", "meta.xml", "settings.xml"] {
        let _ = write!(manifiesto, "<manifest:file-entry manifest:full-path=\"{n}\" manifest:media-type=\"text/xml\"/>");
    }
    let mut medios: Vec<(&usize, &String)> = e.medios.iter().collect();
    medios.sort();
    for (i, ruta) in medios {
        let tipo = match ruta.rsplit_once('.').map(|x| x.1) {
            Some("jpeg" | "jpg") => "image/jpeg",
            Some("svg") => "image/svg+xml",
            Some("gif") => "image/gif",
            Some("bmp") => "image/bmp",
            Some("tiff" | "tif") => "image/tiff",
            Some("wmf") => "image/x-wmf",
            Some("emf") => "image/x-emf",
            Some("webp") => "image/webp",
            _ => "image/png",
        };
        let _ = write!(manifiesto, "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{tipo}\"/>", esc(ruta));
        partes.push((ruta.clone(), d.medios[*i].1.clone()));
    }
    super::formulas::partes(std::mem::take(&mut e.formulas), &mut manifiesto, &mut partes);
    manifiesto.push_str("</manifest:manifest>");
    partes.push(("content.xml".into(), contenido.into_bytes()));
    partes.push(("styles.xml".into(), estilos.into_bytes()));
    partes.push(("meta.xml".into(), meta.into_bytes()));
    partes.push(("settings.xml".into(), ajustes.into_bytes()));
    partes.push(("META-INF/manifest.xml".into(), manifiesto.into_bytes()));
    super::zip(partes, true)
}

/// `Heading 1` → `Heading_20_1`.
fn codificar(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || (c == '-' && !o.is_empty()) {
            o.push(c);
        } else {
            let _ = write!(o, "_{:x}_", c as u32);
        }
    }
    if o.is_empty() { "Estilo".into() } else { o }
}

impl Esc<'_> {
    fn poner_nombres(&mut self) {
        let mut usados = std::collections::HashSet::new();
        for s in &self.d.estilos {
            let n = match CONOCIDOS.iter().find(|c| c.1 == s.id || c.0 == s.id) {
                Some(c) => c.0.to_string(),
                None if s.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') && !s.id.is_empty() => s.id.clone(),
                None => codificar(&s.nombre),
            };
            let mut n2 = n.clone();
            let mut k = 2;
            while !usados.insert(n2.clone()) {
                n2 = format!("{n}{k}");
                k += 1;
            }
            self.nombres.insert(s.id.clone(), n2);
        }
        for (i, l) in self.d.listas.iter().enumerate() {
            let n = l.nombre.clone().filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).unwrap_or_else(|| format!("Lista{}", i + 1));
            let n = if self.listas.contains(&n) { format!("Lista{}", i + 1) } else { n };
            self.listas.push(n);
        }
    }
    fn nombre(&self, id: &str) -> String {
        self.nombres.get(id).cloned().unwrap_or_else(|| CONOCIDOS.iter().find(|c| c.1 == id).map_or_else(|| codificar(id), |c| c.0.to_string()))
    }
    /// If the headings share a list by levels, that is the outline numbering.
    fn buscar_esquema(&mut self) {
        let mut cand = None;
        for s in &self.d.estilos {
            if let (Some(n), Some((l, k))) = (s.pp.esquema, s.lista) {
                if k + 1 == n && cand.is_none_or(|c| c == l) {
                    cand = Some(l);
                } else {
                    return;
                }
            }
        }
        self.esquema = cand;
    }
    fn pool(&mut self) -> &mut Pool {
        if self.en_estilos { &mut self.autos_s } else { &mut self.autos_c }
    }
    fn esquema_de(&self, estilo: Option<&str>, prof: usize) -> Option<u8> {
        let s = self.d.estilo(estilo?)?;
        s.pp.esquema.or_else(|| if prof < 32 { self.esquema_de(s.padre.as_deref(), prof + 1) } else { None })
    }

    // ---------- Properties ----------

    fn texto_props(&mut self, c: &PropC) -> String {
        let mut o = String::new();
        if let Some(f) = &c.fuente {
            self.fuentes.insert(f.clone());
            let _ = write!(o, " style:font-name=\"{}\"", esc(f));
        }
        if let Some(f) = &c.fuente_asia {
            self.fuentes.insert(f.clone());
            let _ = write!(o, " style:font-name-asian=\"{}\"", esc(f));
        }
        if let Some(f) = &c.fuente_cs {
            self.fuentes.insert(f.clone());
            let _ = write!(o, " style:font-name-complex=\"{}\"", esc(f));
        }
        if let Some(t) = c.tam {
            let t = pt(t);
            let _ = write!(o, " fo:font-size=\"{t}\" style:font-size-asian=\"{t}\" style:font-size-complex=\"{t}\"");
        }
        if let Some(b) = c.negrita {
            let v = if b { "bold" } else { "normal" };
            let _ = write!(o, " fo:font-weight=\"{v}\" style:font-weight-asian=\"{v}\" style:font-weight-complex=\"{v}\"");
        }
        if let Some(b) = c.cursiva {
            let v = if b { "italic" } else { "normal" };
            let _ = write!(o, " fo:font-style=\"{v}\" style:font-style-asian=\"{v}\" style:font-style-complex=\"{v}\"");
        }
        if let Some(u) = c.subrayado {
            let (estilo, extra) = match u {
                Sub::No => ("none", ""),
                Sub::Simple => ("solid", ""),
                Sub::Doble => ("solid", " style:text-underline-type=\"double\""),
                Sub::Grueso => ("solid", " style:text-underline-width=\"bold\""),
                Sub::Puntos => ("dotted", ""),
                Sub::Rayas => ("dash", ""),
                Sub::Onda => ("wave", ""),
                Sub::Palabras => ("solid", " style:text-underline-mode=\"skip-white-space\""),
            };
            let _ = write!(o, " style:text-underline-style=\"{estilo}\"{extra}");
            if u != Sub::No {
                o.push_str(" style:text-underline-color=\"font-color\"");
                if u != Sub::Grueso {
                    o.push_str(" style:text-underline-width=\"auto\"");
                }
            }
        }
        match c.tachado {
            Some(0) => o.push_str(" style:text-line-through-style=\"none\""),
            Some(2) => o.push_str(" style:text-line-through-style=\"solid\" style:text-line-through-type=\"double\""),
            Some(_) => o.push_str(" style:text-line-through-style=\"solid\""),
            None => {}
        }
        match c.vertical {
            Some(Vert::Super) => o.push_str(" style:text-position=\"super 58%\""),
            Some(Vert::Sub) => o.push_str(" style:text-position=\"sub 58%\""),
            Some(Vert::Normal) => o.push_str(" style:text-position=\"0% 100%\""),
            None => {}
        }
        match c.color.as_deref() {
            Some("auto") => o.push_str(" style:use-window-font-color=\"true\""),
            Some(x) => {
                let _ = write!(o, " fo:color=\"#{x}\"");
            }
            None => {}
        }
        match c.resaltado.as_deref() {
            Some("transparent") => o.push_str(" fo:background-color=\"transparent\""),
            Some(x) => {
                let _ = write!(o, " fo:background-color=\"#{x}\"");
            }
            None => {}
        }
        if let Some(v) = c.versalitas {
            let _ = write!(o, " fo:font-variant=\"{}\"", if v { "small-caps" } else { "normal" });
        }
        if let Some(v) = c.mayusculas {
            let _ = write!(o, " fo:text-transform=\"{}\"", if v { "uppercase" } else { "none" });
        }
        if c.oculto == Some(true) {
            o.push_str(" text:display=\"none\"");
        }
        if let Some(v) = c.espaciado {
            let _ = write!(o, " fo:letter-spacing=\"{}\"", if v == 0. { "normal".into() } else { pt(v) });
        }
        if let Some(v) = c.escala {
            let _ = write!(o, " style:text-scale=\"{v}%\"");
        }
        if let Some(l) = &c.idioma {
            let (a, b) = l.split_once('-').unwrap_or((l, ""));
            let _ = write!(o, " fo:language=\"{}\"", esc(a));
            if !b.is_empty() {
                let _ = write!(o, " fo:country=\"{}\"", esc(b));
            }
        }
        if let Some(v) = c.contorno {
            let _ = write!(o, " style:text-outline=\"{v}\"");
        }
        if let Some(v) = c.sombra {
            let _ = write!(o, " fo:text-shadow=\"{}\"", if v { "1pt 1pt" } else { "none" });
        }
        o
    }

    fn parrafo_props(&self, p: &PropP, num_pagina: Option<u32>) -> (String, String) {
        let mut o = String::new();
        let mut hijos = String::new();
        if let Some(a) = p.alin {
            let v = match a {
                Alin::Izq => "start",
                Alin::Centro => "center",
                Alin::Der => "end",
                Alin::Just => "justify",
            };
            let _ = write!(o, " fo:text-align=\"{v}\"");
        }
        for (v, k) in [(p.izq, "fo:margin-left"), (p.der, "fo:margin-right"), (p.primera, "fo:text-indent"), (p.antes, "fo:margin-top"), (p.despues, "fo:margin-bottom")] {
            if let Some(v) = v {
                let _ = write!(o, " {k}=\"{}\"", pt(v));
            }
        }
        match p.interlineado {
            Some(Interl::Prop(f)) => {
                let _ = write!(o, " fo:line-height=\"{}%\"", (f * 100.).round() as i64);
            }
            Some(Interl::Exacto(v)) => {
                let _ = write!(o, " fo:line-height=\"{}\"", pt(v));
            }
            Some(Interl::Minimo(v)) => {
                let _ = write!(o, " style:line-height-at-least=\"{}\"", pt(v));
            }
            None => {}
        }
        if let Some(v) = p.con_siguiente {
            let _ = write!(o, " fo:keep-with-next=\"{}\"", if v { "always" } else { "auto" });
        }
        if let Some(v) = p.juntas {
            let _ = write!(o, " fo:keep-together=\"{}\"", if v { "always" } else { "auto" });
        }
        if let Some(v) = p.viudas {
            let n = if v { 2 } else { 0 };
            let _ = write!(o, " fo:widows=\"{n}\" fo:orphans=\"{n}\"");
        }
        if let Some(v) = p.salto_antes {
            let _ = write!(o, " fo:break-before=\"{}\"", if v { "page" } else { "auto" });
        }
        if let Some(f) = &p.fondo {
            let _ = write!(o, " fo:background-color=\"#{f}\"");
        }
        if let Some(b) = &p.bordes {
            o.push_str(&bordes(b, true));
        }
        if let Some(v) = p.dcha_izq {
            let _ = write!(o, " style:writing-mode=\"{}\"", if v { "rl-tb" } else { "lr-tb" });
        }
        if let Some(n) = num_pagina {
            let _ = write!(o, " style:page-number=\"{n}\"");
        }
        let (a, h) = super::typography::odt_paragraph_props(p);
        o.push_str(&a);
        if let Some(t) = &p.tabs {
            hijos.push_str("<style:tab-stops>");
            for x in t {
                let tipo = match x.tipo {
                    TipoTab::Izq => "left",
                    TipoTab::Centro => "center",
                    TipoTab::Der => "right",
                    TipoTab::Decimal => "char\" style:char=\",",
                };
                let _ = write!(hijos, "<style:tab-stop style:position=\"{}\" style:type=\"{tipo}\"", pt(x.pos));
                if let Some(r) = x.relleno {
                    let estilo = match r {
                        '.' | '·' => "dotted",
                        '-' => "dash",
                        _ => "solid",
                    };
                    let _ = write!(hijos, " style:leader-style=\"{estilo}\" style:leader-text=\"{}\"", esc(&r.to_string()));
                }
                hijos.push_str("/>");
            }
            hijos.push_str("</style:tab-stops>");
        }
        hijos.push_str(&h);
        (o, hijos)
    }

    fn comunes(&mut self) -> String {
        let d = self.d;
        let mut o = String::new();
        let (pa, ph) = self.parrafo_props(&d.defecto_p, None);
        let tab = d.tab_defecto.map(|t| format!(" style:tab-stop-distance=\"{}\"", pt(t))).unwrap_or_default();
        let tp = self.texto_props(&d.defecto_c) + super::typography::odt_default_hyphens(d);
        let _ = write!(o, "<style:default-style style:family=\"paragraph\"><style:paragraph-properties{pa}{tab}>{ph}</style:paragraph-properties><style:text-properties{tp}/></style:default-style>");
        if !d.estilos.iter().any(|s| self.nombre(&s.id) == "Standard") {
            o.push_str("<style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>");
        }
        for s in &d.estilos {
            let n = self.nombre(&s.id);
            let visible = CONOCIDOS.iter().find(|c| c.0 == n).map(|c| {
                // Known names are shown as in LibreOffice.
                let mut v = super::odt_leer::decodificar(c.0);
                if v == "Standard" {
                    v = "Default Paragraph Style".into();
                }
                v
            });
            let visible = visible.unwrap_or_else(|| s.nombre.clone());
            let fam = if s.tipo == TipoEstilo::Parrafo { "paragraph" } else { "text" };
            let _ = write!(o, "<style:style style:name=\"{}\" style:display-name=\"{}\" style:family=\"{fam}\"", esc(&n), esc(&visible));
            if let Some(p) = s.padre.as_deref().filter(|p| d.estilo(p).is_some_and(|x| x.tipo == s.tipo)) {
                let _ = write!(o, " style:parent-style-name=\"{}\"", esc(&self.nombre(p)));
            }
            if let Some(p) = s.siguiente.as_deref().filter(|p| d.estilo(p).is_some()) {
                let _ = write!(o, " style:next-style-name=\"{}\"", esc(&self.nombre(p)));
            }
            if let Some(n) = s.pp.esquema.filter(|n| (1..=10).contains(n)) {
                let _ = write!(o, " style:default-outline-level=\"{n}\"");
            }
            if let Some((l, _)) = s.lista.filter(|(l, _)| Some(*l) != self.esquema && *l < self.listas.len()) {
                let _ = write!(o, " style:list-style-name=\"{}\"", esc(&self.listas[l]));
            }
            o.push('>');
            if s.tipo == TipoEstilo::Parrafo {
                let (a, h) = self.parrafo_props(&s.pp, None);
                if !a.is_empty() || !h.is_empty() {
                    let _ = write!(o, "<style:paragraph-properties{a}>{h}</style:paragraph-properties>");
                }
            }
            let mut t = self.texto_props(&s.pc);
            if s.tipo == TipoEstilo::Parrafo {
                t.push_str(super::typography::odt_hyphens(&s.pp));
            }
            if !t.is_empty() {
                let _ = write!(o, "<style:text-properties{t}/>");
            }
            o.push_str("</style:style>");
        }
        for (i, l) in d.listas.iter().enumerate() {
            if Some(i) == self.esquema {
                let niveles = self.niveles(l, true);
                let _ = write!(o, "<text:outline-style style:name=\"Outline\">{niveles}</text:outline-style>");
            } else {
                let niveles = self.niveles(l, false);
                let _ = write!(o, "<text:list-style style:name=\"{}\">{niveles}</text:list-style>", esc(&self.listas[i]));
            }
        }
        o.push_str(&super::typography::odt_line_numbering_xml(d));
        o.push_str("<text:notes-configuration text:note-class=\"footnote\" style:num-format=\"1\" text:start-value=\"0\" text:footnotes-position=\"page\" text:start-numbering-at=\"document\"/><text:notes-configuration text:note-class=\"endnote\" style:num-format=\"i\" text:start-value=\"0\"/>");
        o
    }

    fn niveles(&mut self, l: &Lista, esquema: bool) -> String {
        let mut o = String::new();
        for (k, n) in l.niveles.iter().take(10).enumerate() {
            let nivel = k + 1;
            let props = {
                let sigue = match n.sigue {
                    Sigue::Tab => "listtab",
                    Sigue::Espacio => "space",
                    Sigue::Nada => "nothing",
                };
                let tab = n.tab.map(|t| format!(" text:list-tab-stop-position=\"{}\"", pt(t))).unwrap_or_default();
                let alin = match n.alin {
                    Alin::Centro => " fo:text-align=\"center\"",
                    Alin::Der => " fo:text-align=\"end\"",
                    _ => "",
                };
                format!("<style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\"{alin}><style:list-level-label-alignment text:label-followed-by=\"{sigue}\"{tab} fo:text-indent=\"{}\" fo:margin-left=\"{}\"/></style:list-level-properties>", pt(-n.sangria), pt(n.izq))
            };
            let tp = self.texto_props(&n.pc);
            let tp = if tp.is_empty() { String::new() } else { format!("<style:text-properties{tp}/>") };
            if n.formato == FormatoNum::Vineta && !esquema {
                let c: String = n.texto.chars().next().map_or("•".into(), |c| c.to_string());
                let _ = write!(o, "<text:list-level-style-bullet text:level=\"{nivel}\" text:bullet-char=\"{}\">{props}{tp}</text:list-level-style-bullet>", esc(&c));
                continue;
            }
            let fmt = match n.formato {
                FormatoNum::Decimal | FormatoNum::CeroDecimal => "1",
                FormatoNum::LetraMin => "a",
                FormatoNum::LetraMay => "A",
                FormatoNum::RomanoMin => "i",
                FormatoNum::RomanoMay => "I",
                FormatoNum::Vineta | FormatoNum::Ninguno => "",
            };
            // `%1.%2.` → prefix, displayed levels and suffix.
            let t = &n.texto;
            let (pre, suf, mostrar) = match (t.find('%'), t.rfind('%')) {
                (Some(a), Some(b)) => {
                    let fin = b + 1 + t[b + 1..].chars().take_while(|c| c.is_ascii_digit()).map(|c| c.len_utf8()).sum::<usize>();
                    (&t[..a], &t[fin..], t.matches('%').count().max(1))
                }
                _ => (t.as_str(), "", 1),
            };
            let etq = if esquema { "text:outline-level-style" } else { "text:list-level-style-number" };
            let _ = write!(o, "<{etq} text:level=\"{nivel}\" style:num-prefix=\"{}\" style:num-suffix=\"{}\" style:num-format=\"{fmt}\"", esc(pre), esc(suf));
            if mostrar > 1 {
                let _ = write!(o, " text:display-levels=\"{}\"", mostrar.min(nivel));
            }
            if n.inicio != 1 {
                let _ = write!(o, " text:start-value=\"{}\"", n.inicio);
            }
            let _ = write!(o, ">{props}{tp}</{etq}>");
        }
        o
    }

    // ---------- Pages ----------

    fn maestra_de(&mut self, p: &Pagina, paginas: &mut String, maestras: &mut String) -> String {
        let mut clave = p.clone();
        clave.inicio_num = None;
        if let Some((_, n)) = self.maestras.iter().find(|(x, _)| *x == clave) {
            return n.clone();
        }
        let i = self.maestras.len() + 1;
        let nombre = if i == 1 { "Standard".to_string() } else { format!("Pagina{i}") };
        let hay = |c: &Cabeceras| c.normal.is_some() || c.primera.as_ref().is_some_and(|b| !b.is_empty());
        let (cab, pie) = (hay(&p.cab), hay(&p.pie));
        let m = p.margen;
        let arriba = if cab { p.dist_cab.min(m[0]) } else { m[0] };
        let abajo = if pie { p.dist_pie.min(m[2]) } else { m[2] };
        // A border sits between the margin and the text: ODF's margin ends where it starts.
        let hueco = |k: usize| p.bordes[k].as_ref().map_or(0., |b| b.espacio + b.ancho);
        let mg = [(arriba - hueco(0)).max(0.), (abajo - hueco(1)).max(0.), (m[3] - hueco(2)).max(0.), (m[1] - hueco(3)).max(0.)];
        let _ = write!(paginas, "<style:page-layout style:name=\"pm{i}\"><style:page-layout-properties fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{}\" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\"", pt(p.ancho), pt(p.alto), if p.horizontal { "landscape" } else { "portrait" }, pt(mg[0]), pt(mg[1]), pt(mg[2]), pt(mg[3]));
        if let Some(f) = &p.fondo {
            let _ = write!(paginas, " fo:background-color=\"#{f}\"");
        }
        if let Some(f) = p.num_formato.as_deref().and_then(formato_odf) {
            let _ = write!(paginas, " style:num-format=\"{f}\"");
        }
        for (k, lado) in ["top", "bottom", "left", "right"].iter().enumerate() {
            if let Some(b) = &p.bordes[k] {
                let _ = write!(paginas, " fo:border-{lado}=\"{}\" fo:padding-{lado}=\"{}\"", borde(b), pt(b.espacio));
            }
        }
        paginas.push('>');
        if p.columnas > 1 {
            let _ = write!(paginas, "<style:columns fo:column-count=\"{}\" fo:column-gap=\"{}\">", p.columnas, pt(p.espacio_col));
            paginas.push_str(&super::typography::odt_columns_xml(p));
            if p.linea_col {
                paginas.push_str("<style:column-sep style:width=\"0.5pt\" style:color=\"#000000\" style:height=\"100%\"/>");
            }
            paginas.push_str("</style:columns>");
        }
        paginas.push_str("</style:page-layout-properties>");
        if cab {
            let _ = write!(paginas, "<style:header-style><style:header-footer-properties fo:min-height=\"{}\" fo:margin-bottom=\"0pt\" style:dynamic-spacing=\"true\"/></style:header-style>", pt((m[0] - arriba).max(0.)));
        }
        if pie {
            let _ = write!(paginas, "<style:footer-style><style:header-footer-properties fo:min-height=\"{}\" fo:margin-top=\"0pt\" style:dynamic-spacing=\"true\"/></style:footer-style>", pt((m[2] - abajo).max(0.)));
        }
        paginas.push_str("</style:page-layout>");
        let _ = write!(maestras, "<style:master-page style:name=\"{nombre}\" style:page-layout-name=\"pm{i}\">");
        let antes = self.en_estilos;
        self.en_estilos = true;
        self.area = ((p.ancho - m[1] - m[3]).max(1.), (p.alto - m[0] - m[2]).max(1.));
        for (c, base, visible) in [(&p.cab, "header", cab), (&p.pie, "footer", pie)] {
            if !visible {
                continue;
            }
            let vacio = vec![Bloque::P(Parrafo::default())];
            let normal = c.normal.as_ref().unwrap_or(&vacio);
            let _ = write!(maestras, "<style:{base}>");
            self.bloques(normal, maestras);
            let _ = write!(maestras, "</style:{base}>");
            if let Some(b) = &c.pares {
                let _ = write!(maestras, "<style:{base}-left>");
                self.bloques(if b.is_empty() { &vacio } else { b }, maestras);
                let _ = write!(maestras, "</style:{base}-left>");
            }
            if let Some(b) = &c.primera {
                let _ = write!(maestras, "<style:{base}-first>");
                self.bloques(if b.is_empty() { &vacio } else { b }, maestras);
                let _ = write!(maestras, "</style:{base}-first>");
            }
        }
        self.en_estilos = antes;
        maestras.push_str("</style:master-page>");
        self.maestras.push((clave, nombre.clone()));
        nombre
    }

    // ---------- Blocks ----------

    fn bloques(&mut self, bs: &[Bloque], o: &mut String) {
        // Open lists: (list, instance) and how many levels; and whether there is an open item at each level.
        let mut abierta: Option<(usize, u32)> = None;
        let mut items: Vec<bool> = vec![];
        let cerrar = |o: &mut String, items: &mut Vec<bool>, hasta: usize| {
            while items.len() > hasta {
                if items.pop() == Some(true) {
                    o.push_str("</text:list-item>");
                }
                o.push_str("</text:list>");
                if let Some(x) = items.last_mut() {
                    // The outer level keeps its item open.
                    let _ = x;
                }
            }
        };
        for b in bs {
            let en = match b {
                Bloque::P(p) => p.lista.as_ref().filter(|l| l.lista < self.d.listas.len()),
                Bloque::T(_) => None,
            };
            let Some(l) = en else {
                cerrar(o, &mut items, 0);
                abierta = None;
                match b {
                    Bloque::P(p) => self.parrafo(p, o),
                    Bloque::T(t) => self.tabla(t, o),
                }
                continue;
            };
            let p = match b {
                Bloque::P(p) => p,
                Bloque::T(_) => unreachable!(),
            };
            if abierta != Some((l.lista, l.instancia)) {
                cerrar(o, &mut items, 0);
                abierta = Some((l.lista, l.instancia));
            }
            let nivel = l.nivel as usize;
            if items.len() > nivel + 1 {
                cerrar(o, &mut items, nivel + 1);
            }
            while items.len() < nivel + 1 {
                if items.is_empty() {
                    let id = format!("lista{}", self.sig_lista);
                    self.sig_lista += 1;
                    let sigue = self.inst_ids.get(&l.instancia).map(|x| format!(" text:continue-list=\"{x}\"")).unwrap_or_default();
                    self.inst_ids.entry(l.instancia).or_insert(id.clone());
                    let _ = write!(o, "<text:list xml:id=\"{id}\" text:style-name=\"{}\"{sigue}>", esc(&self.listas[l.lista]));
                } else {
                    // A deeper level goes inside the open item of the outer level.
                    if items.last() == Some(&false) {
                        o.push_str("<text:list-item>");
                        *items.last_mut().unwrap() = true;
                    }
                    o.push_str("<text:list>");
                }
                items.push(false);
            }
            if items.last() == Some(&true) {
                o.push_str("</text:list-item>");
            }
            if l.sin_numero {
                o.push_str("<text:list-header>");
                self.parrafo(p, o);
                o.push_str("</text:list-header>");
                *items.last_mut().unwrap() = false;
                continue;
            }
            match l.reinicio {
                Some(v) => {
                    let _ = write!(o, "<text:list-item text:start-value=\"{v}\">");
                }
                None => o.push_str("<text:list-item>"),
            }
            *items.last_mut().unwrap() = true;
            self.parrafo(p, o);
        }
        cerrar(o, &mut items, 0);
    }

    fn parrafo(&mut self, p: &Parrafo, o: &mut String) {
        let trozos = p.trozos();
        let n = trozos.len();
        for (k, (antes, ins, despues)) in trozos.into_iter().enumerate() {
            let mut pp = p.pp.clone();
            let antes = antes.or(self.salto.take());
            if antes == Some(Salto::Pagina) {
                pp.salto_antes = Some(true);
            }
            let ultimo = k + 1 == n;
            self.un_parrafo(p, &pp, ins, o, antes == Some(Salto::Columna));
            if ultimo {
                self.salto = despues;
            }
        }
    }

    fn un_parrafo(&mut self, p: &Parrafo, pp: &PropP, ins: &[Ins], o: &mut String, columna: bool) {
        let estilo = p.estilo.as_deref().map(|s| self.nombre(s)).unwrap_or_else(|| "Standard".into());
        let maestra = self.maestra.take();
        let vacio = !ins.iter().any(|i| matches!(i, Ins::Texto { .. } | Ins::Tab { .. } | Ins::Campo { .. }));
        let (mut a, h) = self.parrafo_props(pp, maestra.as_ref().and_then(|m| m.1));
        if columna {
            a.push_str(" fo:break-before=\"column\"");
        }
        let tp = if vacio { self.texto_props(&p.pc) } else { String::new() } + super::typography::odt_hyphens(pp);
        let nombre = if a.is_empty() && h.is_empty() && tp.is_empty() && maestra.is_none() {
            estilo.clone()
        } else {
            let mp = maestra.as_ref().map(|m| format!(" style:master-page-name=\"{}\"", esc(&m.0))).unwrap_or_default();
            let mut c = String::new();
            if !a.is_empty() || !h.is_empty() {
                let _ = write!(c, "<style:paragraph-properties{a}>{h}</style:paragraph-properties>");
            }
            if !tp.is_empty() {
                let _ = write!(c, "<style:text-properties{tp}/>");
            }
            self.pool().poner("paragraph", "P", Some(&estilo), &mp, &c)
        };
        let esquema = pp.esquema.or_else(|| self.esquema_de(p.estilo.as_deref(), 0)).filter(|n| (1..=10).contains(n));
        match esquema {
            Some(n) => {
                let _ = write!(o, "<text:h text:style-name=\"{}\" text:outline-level=\"{n}\">", esc(&nombre));
            }
            None => {
                let _ = write!(o, "<text:p text:style-name=\"{}\">", esc(&nombre));
            }
        }
        self.en_linea(ins, o);
        o.push_str(if esquema.is_some() { "</text:h>" } else { "</text:p>" });
    }

    fn estilo_t(&mut self, estilo: Option<&str>, pc: &PropC) -> Option<String> {
        let padre = estilo.map(|s| self.nombre(s));
        if pc.vacio() {
            return padre;
        }
        let t = self.texto_props(pc);
        Some(self.pool().poner("text", "T", padre.as_deref(), "", &format!("<style:text-properties{t}/>")))
    }

    fn en_linea(&mut self, ins: &[Ins], o: &mut String) {
        let mut esp = true;
        let mut enlace = false;
        // Open deletion: number, author and date, deleted text and its space state.
        let mut borrado: Option<(u32, String, String, bool)> = None;
        let mut i = 0;
        while i < ins.len() {
            let x = &ins[i];
            i += 1;
            if let Some((_, _, b, e)) = &mut borrado {
                match x {
                    Ins::Texto { t, .. } => {
                        texto(b, t, e);
                        continue;
                    }
                    Ins::Tab { .. } => {
                        b.push_str("<text:tab/>");
                        *e = false;
                        continue;
                    }
                    Ins::Salto(Salto::Linea) => {
                        b.push_str("<text:line-break/>");
                        *e = false;
                        continue;
                    }
                    _ => {}
                }
            }
            match x {
                Ins::Texto { t, estilo, pc } => {
                    match self.estilo_t(estilo.as_deref(), pc) {
                        Some(n) => {
                            let _ = write!(o, "<text:span text:style-name=\"{}\">", esc(&n));
                            texto(o, t, &mut esp);
                            o.push_str("</text:span>");
                        }
                        None => texto(o, t, &mut esp),
                    }
                }
                Ins::Tab { .. } => {
                    o.push_str("<text:tab/>");
                    esp = false;
                }
                Ins::Salto(Salto::Linea) => {
                    o.push_str("<text:line-break/>");
                    esp = false;
                }
                Ins::Salto(_) => {}
                Ins::Campo { campo, texto: t, pc } => {
                    let seq;
                    let (e, extra) = match campo {
                        Campo::Secuencia(n) => {
                            self.secuencias.insert(n.clone());
                            seq = format!(" text:name=\"{0}\" text:formula=\"ooow:{0}+1\" style:num-format=\"1\"", esc(n));
                            ("text:sequence", seq.as_str())
                        }
                        Campo::Pagina => ("text:page-number", " text:select-page=\"current\""),
                        Campo::Paginas => ("text:page-count", ""),
                        Campo::Fecha => ("text:date", ""),
                        Campo::Hora => ("text:time", ""),
                        Campo::Titulo => ("text:title", ""),
                        Campo::Asunto => ("text:subject", ""),
                        Campo::Autor => ("text:initial-creator", ""),
                        Campo::Archivo => ("text:file-name", " text:display=\"name-and-extension\""),
                        Campo::Palabras => ("text:word-count", ""),
                    };
                    let s = self.estilo_t(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", esc(s));
                    }
                    let _ = write!(o, "<{e}{extra}>{}</{e}>", esc(t));
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                }
                Ins::EnlaceIni(d) => {
                    if enlace {
                        o.push_str("</text:a>");
                    }
                    enlace = true;
                    let _ = write!(o, "<text:a xlink:type=\"simple\" xlink:href=\"{}\">", esc(d));
                }
                Ins::EnlaceFin => {
                    if enlace {
                        o.push_str("</text:a>");
                        enlace = false;
                    }
                }
                Ins::MarcaIni(n) => {
                    if matches!(ins.get(i), Some(Ins::MarcaFin(m)) if m == n) {
                        i += 1;
                        let _ = write!(o, "<text:bookmark text:name=\"{}\"/>", esc(n));
                    } else {
                        let _ = write!(o, "<text:bookmark-start text:name=\"{}\"/>", esc(n));
                    }
                }
                Ins::MarcaFin(n) => {
                    let _ = write!(o, "<text:bookmark-end text:name=\"{}\"/>", esc(n));
                }
                Ins::Nota { final_, cuerpo, pc } => {
                    let (n, clase, cita) = if *final_ {
                        self.n_finales += 1;
                        (self.n_finales, "endnote", romano(self.n_finales))
                    } else {
                        self.n_notas += 1;
                        (self.n_notas, "footnote", self.n_notas.to_string())
                    };
                    let s = self.estilo_t(None, pc);
                    if let Some(s) = &s {
                        let _ = write!(o, "<text:span text:style-name=\"{}\">", esc(s));
                    }
                    let id = if *final_ { format!("edn{n}") } else { format!("ftn{n}") };
                    let _ = write!(o, "<text:note text:id=\"{id}\" text:note-class=\"{clase}\"><text:note-citation>{cita}</text:note-citation><text:note-body>");
                    let guardada = (self.maestra.take(), self.salto.take());
                    let mut b = String::new();
                    self.bloques(cuerpo, &mut b);
                    if b.is_empty() {
                        b.push_str("<text:p/>");
                    }
                    (self.maestra, self.salto) = guardada;
                    o.push_str(&b);
                    o.push_str("</text:note-body></text:note>");
                    if s.is_some() {
                        o.push_str("</text:span>");
                    }
                    esp = false;
                }
                Ins::Imagen(im) => self.imagen(im, o),
                Ins::Formula(f) => {
                    let st = self.autos_c.poner("graphic", "fr", None, "", super::formulas::ESTILO);
                    let (m, x) = super::formulas::a_odf(f, self.formulas.len() + 1, &st);
                    self.formulas.push(x);
                    o.push_str(&m);
                }
                Ins::Cuadro(c) => self.cuadro(c, o),
                Ins::Rotulo(r) => self.rotulo(r, o),
                Ins::ComentIni(k) => {
                    let Some(c) = self.d.comentarios.get(*k) else { continue };
                    let punto = matches!(ins.get(i), Some(Ins::ComentFin(m)) if m == k);
                    let nombre = format!("__Annotation__{}", self.sig_coment);
                    self.sig_coment += 1;
                    if punto {
                        i += 1;
                        o.push_str("<office:annotation>");
                    } else {
                        let _ = write!(o, "<office:annotation office:name=\"{nombre}\">");
                        self.coment_abiertos.insert(*k, nombre);
                    }
                    let _ = write!(o, "<dc:creator>{}</dc:creator>", esc(&c.autor));
                    if !c.fecha.is_empty() {
                        let _ = write!(o, "<dc:date>{}</dc:date>", esc(&c.fecha));
                    }
                    if !c.iniciales.is_empty() {
                        let _ = write!(o, "<meta:creator-initials>{}</meta:creator-initials>", esc(&c.iniciales));
                    }
                    let guardada = (self.maestra.take(), self.salto.take());
                    let mut b = String::new();
                    let mut planos = vec![];
                    aplanar(&c.bloques, &mut planos);
                    self.bloques(&planos, &mut b);
                    (self.maestra, self.salto) = guardada;
                    if b.is_empty() {
                        b.push_str("<text:p/>");
                    }
                    o.push_str(&b);
                    o.push_str("</office:annotation>");
                }
                Ins::ComentFin(k) => {
                    if let Some(n) = self.coment_abiertos.remove(k) {
                        let _ = write!(o, "<office:annotation-end office:name=\"{n}\"/>");
                    }
                }
                Ins::CambioIni { id: _, tipo, autor, fecha } => {
                    let n = self.sig_cambio;
                    self.sig_cambio += 1;
                    let fecha = if fecha.is_empty() { "1970-01-01T00:00:00".to_string() } else { fecha.clone() };
                    let info = format!("<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>", esc(autor), esc(&fecha));
                    match tipo {
                        TipoCambio::Insercion => {
                            let _ = write!(self.cambios, "<text:changed-region xml:id=\"ct{n}\" text:id=\"ct{n}\"><text:insertion>{info}</text:insertion></text:changed-region>");
                            let _ = write!(o, "<text:change-start text:change-id=\"ct{n}\"/>");
                            self.insercion = Some(n);
                        }
                        TipoCambio::Borrado => {
                            let _ = write!(o, "<text:change text:change-id=\"ct{n}\"/>");
                            borrado = Some((n, info, String::new(), true));
                        }
                    }
                }
                Ins::CambioFin(_) => {
                    if let Some((n, info, b, _)) = borrado.take() {
                        // The deleted text stays in the change region.
                        let _ = write!(self.cambios, "<text:changed-region xml:id=\"ct{n}\" text:id=\"ct{n}\"><text:deletion>{info}<text:p>{b}</text:p></text:deletion></text:changed-region>");
                    } else if let Some(n) = self.insercion.take() {
                        let _ = write!(o, "<text:change-end text:change-id=\"ct{n}\"/>");
                    }
                }
            }
        }
        if let Some((n, info, b, _)) = borrado.take() {
            let _ = write!(self.cambios, "<text:changed-region xml:id=\"ct{n}\" text:id=\"ct{n}\"><text:deletion>{info}<text:p>{b}</text:p></text:deletion></text:changed-region>");
        }
        if enlace {
            o.push_str("</text:a>");
        }
        if let Some(n) = self.insercion.take() {
            let _ = write!(o, "<text:change-end text:change-id=\"ct{n}\"/>");
        }
    }
}

impl Esc<'_> {
    fn ruta_medio(&mut self, m: usize) -> Option<String> {
        let (n, _) = self.d.medios.get(m)?;
        Some(self.medios.entry(m).or_insert_with(|| format!("Pictures/{n}")).clone())
    }
    /// Style of a frame and its anchor and position attributes.
    fn marco(&mut self, ancla: Option<&Ancla>, extra: &str) -> (String, String) {
        let (props, attrs) = match ancla {
            None => ("style:vertical-pos=\"top\" style:vertical-rel=\"baseline\"".to_string(), " text:anchor-type=\"as-char\"".to_string()),
            Some(a) => {
                let wrap = match a.ajuste {
                    Ajuste::Cuadrado => "style:wrap=\"parallel\" style:number-wrapped-paragraphs=\"no-limit\"",
                    Ajuste::ArribaAbajo => "style:wrap=\"none\"",
                    Ajuste::Detras => "style:wrap=\"run-through\" style:run-through=\"background\"",
                    Ajuste::Delante => "style:wrap=\"run-through\" style:run-through=\"foreground\"",
                };
                let hpos = match a.alin_h {
                    Some(AlinH::Izq) => "left",
                    Some(AlinH::Centro) => "center",
                    Some(AlinH::Der) => "right",
                    None => "from-left",
                };
                let hrel = match a.rel_h {
                    RelH::Pagina => "page",
                    RelH::Margen => "page-content",
                    RelH::Columna => "paragraph",
                    RelH::Caracter => "char",
                };
                let vpos = match a.alin_v {
                    Some(AlinV::Arriba) => "top",
                    Some(AlinV::Centro) => "middle",
                    Some(AlinV::Abajo) => "bottom",
                    None => "from-top",
                };
                let vrel = match a.rel_v {
                    RelV::Pagina => "page",
                    RelV::Margen => "page-content",
                    RelV::Parrafo => "paragraph",
                    RelV::Linea => "line",
                };
                let m = if a.margen > 0. { format!(" fo:margin-left=\"{0}\" fo:margin-right=\"{0}\" fo:margin-top=\"{0}\" fo:margin-bottom=\"{0}\"", pt(a.margen)) } else { String::new() };
                let anclaje = if a.rel_h == RelH::Caracter || a.rel_v == RelV::Linea { "char" } else { "paragraph" };
                (
                    format!("{wrap} style:vertical-pos=\"{vpos}\" style:vertical-rel=\"{vrel}\" style:horizontal-pos=\"{hpos}\" style:horizontal-rel=\"{hrel}\"{m}"),
                    format!(" text:anchor-type=\"{anclaje}\" svg:x=\"{}\" svg:y=\"{}\"", pt(a.x), pt(a.y)),
                )
            }
        };
        let st = self.pool().poner("graphic", "fr", None, "", &format!("<style:graphic-properties {props}{extra}/>"));
        (st, attrs)
    }
    fn imagen(&mut self, im: &Imagen, o: &mut String) {
        let Some(ruta) = self.ruta_medio(im.medio) else { return };
        let (st, attrs) = self.marco(im.ancla.as_ref(), if im.washout { " draw:color-mode=\"watermark\"" } else { "" });
        let n = self.sig_marco;
        self.sig_marco += 1;
        let _ = write!(o, "<draw:frame draw:style-name=\"{st}\" draw:name=\"Imagen{n}\"{attrs} svg:width=\"{}\" svg:height=\"{}\" draw:z-index=\"{n}\"><draw:image xlink:href=\"{}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>", pt(im.ancho), pt(im.alto), esc(&ruta));
        if !im.descr.is_empty() {
            let _ = write!(o, "<svg:desc>{}</svg:desc>", esc(&im.descr));
        }
        o.push_str("</draw:frame>");
    }
    fn cuadro(&mut self, c: &Cuadro, o: &mut String) {
        let mut extra = String::from(" fo:padding=\"2.83pt\"");
        match &c.fondo {
            Some(f) => {
                let _ = write!(extra, " fo:background-color=\"#{f}\" draw:fill=\"solid\" draw:fill-color=\"#{f}\"");
            }
            None => extra.push_str(" fo:background-color=\"transparent\" draw:fill=\"none\""),
        }
        match &c.borde {
            Some(b) => {
                let _ = write!(extra, " fo:border=\"{}\"", borde(b));
            }
            None => extra.push_str(" fo:border=\"none\""),
        }
        let (st, attrs) = self.marco(c.ancla.as_ref(), &extra);
        let n = self.sig_marco;
        self.sig_marco += 1;
        let _ = write!(o, "<draw:frame draw:style-name=\"{st}\" draw:name=\"Cuadro{n}\"{attrs} svg:width=\"{}\" draw:z-index=\"{n}\"><draw:text-box fo:min-height=\"{}\">", pt(c.ancho), pt(c.alto));
        let guardada = (self.maestra.take(), self.salto.take());
        let mut b = String::new();
        self.bloques(&c.bloques, &mut b);
        (self.maestra, self.salto) = guardada;
        if b.is_empty() {
            b.push_str("<text:p/>");
        }
        o.push_str(&b);
        o.push_str("</draw:text-box></draw:frame>");
    }

    /// Text as a fontwork shape, the way LibreOffice writes its watermarks.
    fn rotulo(&mut self, r: &Rotulo, o: &mut String) {
        let a = r.opacidad.clamp(0., 1.);
        // Without the fixed size LibreOffice shrinks the shape to the text.
        let extra = format!(
            " draw:stroke=\"none\" draw:fill=\"solid\" draw:fill-color=\"#{}\" draw:opacity=\"{}%\" draw:auto-grow-height=\"false\" draw:auto-grow-width=\"false\" fo:min-width=\"{}\" fo:min-height=\"{}\"",
            r.color.to_lowercase(),
            (a * 100.).round(),
            pt(r.ancho),
            pt(r.alto)
        );
        let (st, mut attrs) = self.marco(r.ancla.as_ref(), &extra);
        let pc = PropC { fuente: Some(r.fuente.clone()), ..Default::default() };
        let t = self.texto_props(&pc);
        let ps = self.pool().poner("paragraph", "P", None, "", &format!("<style:text-properties{t} fo:font-size=\"1pt\"/>"));
        let n = self.sig_marco;
        self.sig_marco += 1;
        let nombre = if r.marca_agua { format!("PowerPlusWaterMarkObject{n}") } else { format!("Rotulo{n}") };
        if r.giro.abs() > 0.01 {
            // Turned about its centre: the position goes in the transformation, from the text area.
            if let Some(k) = attrs.find(" svg:x=") {
                attrs.truncate(k);
            }
            let x0 = match r.ancla.as_ref().and_then(|a| a.alin_h) {
                Some(AlinH::Izq) => 0.,
                Some(AlinH::Centro) => (self.area.0 - r.ancho) / 2.,
                Some(AlinH::Der) => self.area.0 - r.ancho,
                None => r.ancla.as_ref().map_or(0., |a| a.x),
            };
            let y0 = match r.ancla.as_ref().and_then(|a| a.alin_v) {
                Some(AlinV::Arriba) => 0.,
                Some(AlinV::Centro) => (self.area.1 - r.alto) / 2.,
                Some(AlinV::Abajo) => self.area.1 - r.alto,
                None => r.ancla.as_ref().map_or(0., |a| a.y),
            };
            let g = r.giro.to_radians();
            let (sn, cs) = g.sin_cos();
            let (cx, cy) = (r.ancho / 2., r.alto / 2.);
            let (tx, ty) = (x0 + cx - (cx * cs + cy * sn), y0 + cy - (-cx * sn + cy * cs));
            let _ = write!(attrs, " draw:transform=\"rotate ({g}) translate ({} {})\"", pt(tx), pt(ty));
        }
        let _ = write!(
            o,
            "<draw:custom-shape draw:style-name=\"{st}\" draw:name=\"{nombre}\" draw:text-style-name=\"{ps}\"{attrs} svg:width=\"{}\" svg:height=\"{}\" draw:z-index=\"{n}\"><text:p text:style-name=\"{ps}\">{}</text:p>",
            pt(r.ancho),
            pt(r.alto),
            esc(&r.texto)
        );
        o.push_str("<draw:enhanced-geometry svg:viewBox=\"0 0 21600 21600\" draw:text-areas=\"0 0 21600 21600\" draw:text-path=\"true\" draw:text-path-mode=\"shape\" draw:text-path-scale=\"path\" draw:text-path-same-letter-heights=\"false\" draw:type=\"fontwork-plain-text\" draw:modifiers=\"10800\" draw:enhanced-path=\"M ?f3 0 L ?f5 0 N M ?f6 21600 L ?f7 21600 N\">");
        for (k, f) in ["$0 -10800", "?f0 *2", "abs(?f1 )", "if(?f1 ,0,?f2 )", "21600-?f2 ", "if(?f1 ,?f4 ,21600)", "if(?f1 ,?f2 ,0)", "if(?f1 ,21600,?f4 )"].iter().enumerate() {
            let _ = write!(o, "<draw:equation draw:name=\"f{k}\" draw:formula=\"{f}\"/>");
        }
        o.push_str("</draw:enhanced-geometry></draw:custom-shape>");
    }

    fn tabla(&mut self, t: &Tabla, o: &mut String) {
        let n = self.sig_tabla;
        self.sig_tabla += 1;
        let total: f32 = t.columnas.iter().sum();
        let ancho = t.ancho.unwrap_or(total).max(1.);
        let alin = match t.alin {
            Some(Alin::Centro) => "center",
            Some(Alin::Der) => "right",
            _ => "left",
        };
        let mut props = format!(" style:width=\"{}\" table:align=\"{alin}\"", pt(ancho));
        if let Some(s) = t.sangria {
            let _ = write!(props, " fo:margin-left=\"{}\"", pt(s));
        }
        if let Some(f) = &t.fondo {
            let _ = write!(props, " fo:background-color=\"#{f}\"");
        }
        if self.salto.take() == Some(Salto::Pagina) {
            props.push_str(" fo:break-before=\"page\"");
        }
        let maestra = self.maestra.take();
        if let Some(Some(num)) = maestra.as_ref().map(|m| m.1) {
            let _ = write!(props, " style:page-number=\"{num}\"");
        }
        let mp = maestra.map(|m| format!(" style:master-page-name=\"{}\"", esc(&m.0))).unwrap_or_default();
        let st = self.pool().poner("table", "Tabla", None, &mp, &format!("<style:table-properties{props}/>"));
        let _ = write!(o, "<table:table table:name=\"Tabla{n}\" table:style-name=\"{st}\">");
        let ncols = t.columnas.len().max(t.filas.iter().map(|f| f.celdas.iter().map(|c| c.span.max(1) as usize).sum::<usize>()).max().unwrap_or(1)).max(1);
        for k in 0..ncols {
            let w = t.columnas.get(k).copied().unwrap_or(36.).max(1.);
            let c = self.pool().poner("table-column", "TC", None, "", &format!("<style:table-column-properties style:column-width=\"{}\"/>", pt(w)));
            let _ = write!(o, "<table:table-column table:style-name=\"{c}\"/>");
        }
        // Position of each cell in the grid, for cells merged downwards.
        let pos: Vec<Vec<usize>> = t.filas.iter().map(|f| f.celdas.iter().scan(0usize, |c, x| { let p = *c; *c += x.span.max(1) as usize; Some(p) }).collect()).collect();
        let cab = t.filas.iter().take_while(|f| f.cabecera).count();
        if cab > 0 && cab < t.filas.len() {
            o.push_str("<table:table-header-rows>");
        }
        for (i, f) in t.filas.iter().enumerate() {
            let mut rp = String::new();
            if let Some((a, exacto)) = f.alto {
                let _ = write!(rp, " {}=\"{}\"", if exacto { "style:row-height" } else { "style:min-row-height" }, pt(a));
            }
            if f.no_partir {
                rp.push_str(" fo:keep-together=\"always\"");
            }
            if rp.is_empty() {
                o.push_str("<table:table-row>");
            } else {
                let r = self.pool().poner("table-row", "TF", None, "", &format!("<style:table-row-properties{rp}/>"));
                let _ = write!(o, "<table:table-row table:style-name=\"{r}\">");
            }
            let mut usadas = 0usize;
            for (j, c) in f.celdas.iter().enumerate() {
                let span = (c.span.max(1) as usize).min(ncols.saturating_sub(usadas).max(1));
                usadas += span;
                if c.vmerge == VMerge::Sigue {
                    for _ in 0..span {
                        o.push_str("<table:covered-table-cell/>");
                    }
                    continue;
                }
                let mut a = String::new();
                if span > 1 {
                    let _ = write!(a, " table:number-columns-spanned=\"{span}\"");
                }
                if c.vmerge == VMerge::Inicio {
                    let col = pos[i][j];
                    let mut filas = 1;
                    while let Some(sig) = t.filas.get(i + filas) {
                        let sigue = pos[i + filas].iter().position(|p| *p == col).is_some_and(|k| sig.celdas[k].vmerge == VMerge::Sigue);
                        if !sigue {
                            break;
                        }
                        filas += 1;
                    }
                    if filas > 1 {
                        let _ = write!(a, " table:number-rows-spanned=\"{filas}\"");
                    }
                }
                let mut cp = String::new();
                if let Some(f) = &c.fondo {
                    let _ = write!(cp, " fo:background-color=\"#{f}\"");
                }
                cp.push_str(&bordes(&c.bordes, c.relleno.is_none()));
                if !c.bordes.iter().any(|b| matches!(b, Some(Some(_)))) {
                    if !c.bordes.iter().any(|b| b.is_some()) {
                        cp.push_str(" fo:border=\"none\"");
                    }
                }
                if let Some(r) = c.relleno {
                    let _ = write!(cp, " fo:padding-top=\"{}\" fo:padding-bottom=\"{}\" fo:padding-left=\"{}\" fo:padding-right=\"{}\"", pt(r[0]), pt(r[1]), pt(r[2]), pt(r[3]));
                }
                if let Some(v) = c.valign {
                    let v = match v {
                        VAlin::Arriba => "top",
                        VAlin::Centro => "middle",
                        VAlin::Abajo => "bottom",
                    };
                    let _ = write!(cp, " style:vertical-align=\"{v}\"");
                }
                let st = self.pool().poner("table-cell", "TCel", None, "", &format!("<style:table-cell-properties{cp}/>"));
                let _ = write!(o, "<table:table-cell table:style-name=\"{st}\" office:value-type=\"string\"{a}>");
                let mut b = String::new();
                self.bloques(&c.bloques, &mut b);
                if b.is_empty() {
                    b.push_str("<text:p/>");
                }
                o.push_str(&b);
                o.push_str("</table:table-cell>");
                for _ in 1..span {
                    o.push_str("<table:covered-table-cell/>");
                }
            }
            for _ in usadas..ncols {
                o.push_str("<table:table-cell office:value-type=\"string\"><text:p/></table:table-cell>");
            }
            o.push_str("</table:table-row>");
            if i + 1 == cab && cab < t.filas.len() {
                o.push_str("</table:table-header-rows>");
            }
        }
        o.push_str("</table:table>");
    }
}

/// Comments: paragraphs only.
fn aplanar(b: &[Bloque], o: &mut Vec<Bloque>) {
    for x in b {
        match x {
            Bloque::P(p) => {
                let mut p = p.clone();
                p.lista = None;
                p.ins.retain(|i| matches!(i, Ins::Texto { .. } | Ins::Tab { .. } | Ins::Salto(Salto::Linea) | Ins::EnlaceIni(_) | Ins::EnlaceFin));
                o.push(Bloque::P(p));
            }
            Bloque::T(t) => t.filas.iter().flat_map(|f| &f.celdas).for_each(|c| aplanar(&c.bloques, o)),
        }
    }
}

/// ODF's `style:num-format` for a Word number format.
pub(super) fn formato_odf(f: &str) -> Option<&'static str> {
    Some(match f {
        "lowerRoman" => "i",
        "upperRoman" => "I",
        "lowerLetter" => "a",
        "upperLetter" => "A",
        "decimal" => "1",
        _ => return None,
    })
}

fn romano(mut n: u32) -> String {
    let mut o = String::new();
    for (v, s) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while n >= v {
            o.push_str(s);
            n -= v;
        }
    }
    o
}

/// Text with spaces as ODF reads them: repeated and leading ones go in `text:s`.
fn texto(o: &mut String, t: &str, esp: &mut bool) {
    let mut espacios = 0usize;
    let soltar = |o: &mut String, n: &mut usize, esp: &mut bool| {
        if *n == 0 {
            return;
        }
        let mut k = *n;
        if !*esp {
            o.push(' ');
            k -= 1;
        }
        if k > 0 {
            if k == 1 {
                o.push_str("<text:s/>");
            } else {
                let _ = write!(o, "<text:s text:c=\"{k}\"/>");
            }
            *esp = false;
        } else {
            *esp = true;
        }
        *n = 0;
    };
    for c in t.chars() {
        match c {
            ' ' => espacios += 1,
            '\t' => {
                soltar(o, &mut espacios, esp);
                o.push_str("<text:tab/>");
                *esp = false;
            }
            '\n' => {
                soltar(o, &mut espacios, esp);
                o.push_str("<text:line-break/>");
                *esp = false;
            }
            '\r' => {}
            c => {
                soltar(o, &mut espacios, esp);
                match c {
                    '&' => o.push_str("&amp;"),
                    '<' => o.push_str("&lt;"),
                    '>' => o.push_str("&gt;"),
                    c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
                    c => o.push(c),
                }
                *esp = false;
            }
        }
    }
    soltar(o, &mut espacios, esp);
}

/// With `relleno`, the spacing of each border goes as padding on that side.
fn bordes(b: &Bordes, relleno: bool) -> String {
    let mut o = String::new();
    for (i, (k, pad)) in [("fo:border-top", "fo:padding-top"), ("fo:border-bottom", "fo:padding-bottom"), ("fo:border-left", "fo:padding-left"), ("fo:border-right", "fo:padding-right")].iter().enumerate() {
        match &b[i] {
            Some(Some(x)) => {
                let _ = write!(o, " {k}=\"{}\"", borde(x));
                if relleno && x.espacio > 0. {
                    let _ = write!(o, " {pad}=\"{}\"", pt(x.espacio));
                }
            }
            Some(None) => {
                let _ = write!(o, " {k}=\"none\"");
            }
            None => {}
        }
    }
    o
}
fn borde(x: &Borde) -> String {
    let e = match x.estilo {
        EstiloBorde::Simple => "solid",
        EstiloBorde::Doble => "double",
        EstiloBorde::Puntos => "dotted",
        EstiloBorde::Rayas => "dashed",
    };
    format!("{} {e} #{}", pt(x.ancho), x.color)
}
