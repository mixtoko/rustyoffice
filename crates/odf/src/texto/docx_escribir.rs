//! Neutral model to DOCX.
use super::dom::esc;
use super::modelo::*;
use std::collections::HashMap;
use std::fmt::Write;

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const T: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const ESPACIOS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\"";

/// Known style names: ODF, Word identifier and Word name.
pub const CONOCIDOS: &[(&str, &str, &str)] = &[
    ("Standard", "Normal", "Normal"),
    ("Heading", "Heading", "Heading"),
    ("Heading_20_1", "Heading1", "heading 1"),
    ("Heading_20_2", "Heading2", "heading 2"),
    ("Heading_20_3", "Heading3", "heading 3"),
    ("Heading_20_4", "Heading4", "heading 4"),
    ("Heading_20_5", "Heading5", "heading 5"),
    ("Heading_20_6", "Heading6", "heading 6"),
    ("Heading_20_7", "Heading7", "heading 7"),
    ("Heading_20_8", "Heading8", "heading 8"),
    ("Heading_20_9", "Heading9", "heading 9"),
    ("Title", "Title", "Title"),
    ("Subtitle", "Subtitle", "Subtitle"),
    ("Text_20_body", "BodyText", "Body Text"),
    ("Footnote", "FootnoteText", "footnote text"),
    ("Endnote", "EndnoteText", "endnote text"),
    ("Header", "Header", "header"),
    ("Footer", "Footer", "footer"),
    ("Caption", "Caption", "caption"),
    ("Quotations", "Quote", "Quote"),
    ("List_20_Paragraph", "ListParagraph", "List Paragraph"),
    ("Internet_20_link", "Hyperlink", "Hyperlink"),
    ("Footnote_20_Symbol", "FootnoteReference", "footnote reference"),
    ("Endnote_20_Symbol", "EndnoteReference", "endnote reference"),
    ("Contents_20_1", "TOC1", "toc 1"),
    ("Contents_20_2", "TOC2", "toc 2"),
    ("Contents_20_3", "TOC3", "toc 3"),
];

fn tw(v: f32) -> i64 {
    (v * 20.).round() as i64
}
fn emu(v: f32) -> i64 {
    (v * 12700.).round() as i64
}

#[derive(Default)]
struct Rels {
    v: Vec<(String, String, String, bool)>,
    medios: HashMap<usize, String>,
}
impl Rels {
    fn poner(&mut self, tipo: &str, destino: &str, externo: bool) -> String {
        let id = format!("rId{}", self.v.len() + 1);
        self.v.push((id.clone(), tipo.into(), destino.into(), externo));
        id
    }
    fn xml(&self) -> String {
        let mut o = format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (id, t, d, ext) in &self.v {
            let _ = write!(o, "<Relationship Id=\"{id}\" Type=\"{R}/{t}\" Target=\"{}\"{}/>", esc(d), if *ext { " TargetMode=\"External\"" } else { "" });
        }
        o + "</Relationships>"
    }
}

struct Esc<'a> {
    d: &'a Doc,
    ids: HashMap<String, String>,
    nums: String,
    instancias: HashMap<(usize, u32), u32>,
    usadas: std::collections::HashSet<usize>,
    sig_num: u32,
    notas: String,
    n_notas: u32,
    finales: String,
    n_finales: u32,
    docpr: u32,
    marcas: HashMap<String, u32>,
    sig_marca: u32,
    cambio: Option<(TipoCambio, usize, String, String)>,
    /// What goes at the start of the next paragraph (the mark of a note).
    prefijo: Option<String>,
    partes: Vec<(String, String, Rels)>,
    cabeceras: Vec<(Vec<Bloque>, String)>,
    pares: bool,
    /// Relationships of the footnotes and endnotes (their images and links).
    rnotas: Rels,
    rfinales: Rels,
}

pub fn escribir(d: &Doc) -> Result<Vec<u8>, String> {
    let mut e = Esc {
        d,
        ids: HashMap::new(),
        nums: String::new(),
        instancias: HashMap::new(),
        usadas: Default::default(),
        sig_num: 1,
        notas: String::new(),
        n_notas: 0,
        finales: String::new(),
        n_finales: 0,
        docpr: 1,
        marcas: HashMap::new(),
        sig_marca: 1,
        cambio: None,
        prefijo: None,
        partes: vec![],
        cabeceras: vec![],
        pares: d.secciones.iter().any(|s| s.pagina.cab.pares.is_some() || s.pagina.pie.pares.is_some()),
        rnotas: Rels::default(),
        rfinales: Rels::default(),
    };
    e.poner_ids();
    let estilos = e.estilos();
    let mut rels = Rels::default();
    let mut cuerpo = String::with_capacity(1 << 16);
    let n = d.secciones.len();
    for (i, s) in d.secciones.iter().enumerate() {
        let sect = e.sect(s, i == 0, &mut rels);
        if i + 1 < n {
            // The section ends in its last paragraph; if it ends in a table, in an empty one.
            match s.bloques.split_last() {
                Some((Bloque::P(p), resto)) => {
                    e.bloques(resto, &mut cuerpo, &mut rels);
                    e.parrafo(p, &mut cuerpo, &mut rels, Some(&sect));
                }
                _ => {
                    e.bloques(&s.bloques, &mut cuerpo, &mut rels);
                    let _ = write!(cuerpo, "<w:p><w:pPr>{sect}</w:pPr></w:p>");
                }
            }
        } else {
            e.bloques(&s.bloques, &mut cuerpo, &mut rels);
            cuerpo.push_str(&sect);
        }
    }
    let documento = format!("{X}<w:document {ESPACIOS}><w:body>{cuerpo}</w:body></w:document>");
    let mut partes: Vec<(String, Vec<u8>)> = vec![];
    let mut tipos = String::new();
    let sobre = |p: &str, t: &str, tipos: &mut String| {
        let _ = write!(tipos, "<Override PartName=\"/word/{p}\" ContentType=\"{t}\"/>");
    };
    sobre("document.xml", &format!("{T}.document.main+xml"), &mut tipos);
    rels.poner("styles", "styles.xml", false);
    partes.push(("word/styles.xml".into(), estilos.into_bytes()));
    sobre("styles.xml", &format!("{T}.styles+xml"), &mut tipos);
    rels.poner("settings", "settings.xml", false);
    partes.push(("word/settings.xml".into(), e.ajustes().into_bytes()));
    sobre("settings.xml", &format!("{T}.settings+xml"), &mut tipos);
    if !e.nums.is_empty() || !d.listas.is_empty() {
        rels.poner("numbering", "numbering.xml", false);
        partes.push(("word/numbering.xml".into(), e.numeracion().into_bytes()));
        sobre("numbering.xml", &format!("{T}.numbering+xml"), &mut tipos);
    }
    if e.n_notas > 0 {
        rels.poner("footnotes", "footnotes.xml", false);
        let x = format!("{X}<w:footnotes {ESPACIOS}><w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote><w:footnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>{}</w:footnotes>", e.notas);
        partes.push(("word/footnotes.xml".into(), x.into_bytes()));
        if !e.rnotas.v.is_empty() {
            partes.push(("word/_rels/footnotes.xml.rels".into(), e.rnotas.xml().into_bytes()));
        }
        sobre("footnotes.xml", &format!("{T}.footnotes+xml"), &mut tipos);
    }
    if e.n_finales > 0 {
        rels.poner("endnotes", "endnotes.xml", false);
        let x = format!("{X}<w:endnotes {ESPACIOS}><w:endnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:endnote><w:endnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:endnote>{}</w:endnotes>", e.finales);
        partes.push(("word/endnotes.xml".into(), x.into_bytes()));
        if !e.rfinales.v.is_empty() {
            partes.push(("word/_rels/endnotes.xml.rels".into(), e.rfinales.xml().into_bytes()));
        }
        sobre("endnotes.xml", &format!("{T}.endnotes+xml"), &mut tipos);
    }
    if !d.comentarios.is_empty() {
        let mut c = format!("{X}<w:comments {ESPACIOS}>");
        let mut crels = Rels::default();
        for (i, k) in d.comentarios.iter().enumerate() {
            let _ = write!(c, "<w:comment w:id=\"{i}\" w:author=\"{}\" w:date=\"{}\" w:initials=\"{}\">", esc(&k.autor), esc(&fecha(&k.fecha)), esc(&k.iniciales));
            let mut b = String::new();
            e.bloques(&k.bloques, &mut b, &mut crels);
            if b.is_empty() {
                b.push_str("<w:p/>");
            }
            c.push_str(&b);
            c.push_str("</w:comment>");
        }
        c.push_str("</w:comments>");
        rels.poner("comments", "comments.xml", false);
        partes.push(("word/comments.xml".into(), c.into_bytes()));
        if !crels.v.is_empty() {
            partes.push(("word/_rels/comments.xml.rels".into(), crels.xml().into_bytes()));
        }
        sobre("comments.xml", &format!("{T}.comments+xml"), &mut tipos);
    }
    for (nombre, xml, r) in std::mem::take(&mut e.partes) {
        let tipo = if nombre.starts_with("header") { "header" } else { "footer" };
        sobre(&nombre, &format!("{T}.{tipo}+xml"), &mut tipos);
        if !r.v.is_empty() {
            partes.push((format!("word/_rels/{nombre}.rels"), r.xml().into_bytes()));
        }
        partes.push((format!("word/{nombre}"), xml.into_bytes()));
    }
    let mut exts = std::collections::BTreeSet::new();
    for (i, (n, b)) in d.medios.iter().enumerate() {
        if e.usadas.contains(&i) {
            partes.push((format!("word/media/{n}"), b.clone()));
            exts.insert(n.rsplit_once('.').map_or("png", |x| x.1).to_ascii_lowercase());
        }
    }
    partes.push(("word/_rels/document.xml.rels".into(), rels.xml().into_bytes()));
    partes.push(("word/document.xml".into(), documento.into_bytes()));
    let mut core = format!("{X}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">");
    if let Some(t) = &d.titulo {
        let _ = write!(core, "<dc:title>{}</dc:title>", esc(t));
    }
    if let Some(t) = &d.autor {
        let _ = write!(core, "<dc:creator>{}</dc:creator>", esc(t));
    }
    core.push_str("</cp:coreProperties>");
    partes.push(("docProps/core.xml".into(), core.into_bytes()));
    let mut ct = format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    for x in exts {
        let m = match x.as_str() {
            "jpg" | "jpeg" => "image/jpeg",
            "svg" => "image/svg+xml",
            "wmf" => "image/x-wmf",
            "emf" => "image/x-emf",
            "tif" | "tiff" => "image/tiff",
            o => {
                let _ = write!(ct, "<Default Extension=\"{o}\" ContentType=\"image/{o}\"/>");
                continue;
            }
        };
        let _ = write!(ct, "<Default Extension=\"{x}\" ContentType=\"{m}\"/>");
    }
    ct.push_str(&tipos);
    ct.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>");
    let raiz = format!("{X}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>");
    partes.insert(0, ("_rels/.rels".into(), raiz.into_bytes()));
    partes.insert(0, ("[Content_Types].xml".into(), ct.into_bytes()));
    super::zip(partes, false)
}

/// ODF date (`2024-01-02T03:04:05.123`) the way Word wants it.
fn fecha(f: &str) -> String {
    let f = f.split('.').next().unwrap_or("");
    if f.len() >= 19 { format!("{}Z", &f[..19]) } else { f.to_string() }
}

impl Esc<'_> {
    fn poner_ids(&mut self) {
        let mut usados = std::collections::HashSet::new();
        for s in &self.d.estilos {
            let id = match CONOCIDOS.iter().find(|c| c.0 == s.id || c.1 == s.id) {
                Some(c) => c.1.to_string(),
                None => {
                    let b: String = s.id.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
                    if b.is_empty() { "Estilo".into() } else { b }
                }
            };
            let mut id2 = id.clone();
            let mut k = 2;
            while !usados.insert(id2.clone()) {
                id2 = format!("{id}{k}");
                k += 1;
            }
            self.ids.insert(s.id.clone(), id2);
        }
    }
    fn id(&self, s: &str) -> String {
        self.ids.get(s).cloned().unwrap_or_else(|| CONOCIDOS.iter().find(|c| c.0 == s).map_or_else(|| s.chars().filter(|c| c.is_ascii_alphanumeric()).collect(), |c| c.1.to_string()))
    }

    fn estilos(&mut self) -> String {
        let d = self.d;
        let mut o = format!("{X}<w:styles {ESPACIOS}><w:docDefaults><w:rPrDefault><w:rPr>{}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>{}</w:pPr></w:pPrDefault></w:docDefaults>", rpr(&d.defecto_c, None), self.ppr_simple(&d.defecto_p));
        let hay_normal = d.estilos.iter().any(|s| self.id(&s.id) == "Normal");
        if !hay_normal {
            o.push_str("<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>");
        }
        for s in &d.estilos {
            let id = self.id(&s.id);
            let nombre = CONOCIDOS.iter().find(|c| c.1 == id).map_or(s.nombre.as_str(), |c| c.2);
            let tipo = if s.tipo == TipoEstilo::Parrafo { "paragraph" } else { "character" };
            let def = if id == "Normal" { " w:default=\"1\"" } else { "" };
            let _ = write!(o, "<w:style w:type=\"{tipo}\"{def} w:styleId=\"{}\"><w:name w:val=\"{}\"/>", esc(&id), esc(nombre));
            if let Some(p) = s.padre.as_deref().filter(|p| d.estilo(p).is_some_and(|x| x.tipo == s.tipo)) {
                let _ = write!(o, "<w:basedOn w:val=\"{}\"/>", esc(&self.id(p)));
            }
            if let Some(p) = s.siguiente.as_deref().filter(|p| d.estilo(p).is_some()) {
                let _ = write!(o, "<w:next w:val=\"{}\"/>", esc(&self.id(p)));
            }
            o.push_str("<w:qFormat/>");
            if s.tipo == TipoEstilo::Parrafo {
                let num = s.lista.map(|(l, n)| (self.num_estilo(l), n));
                let p = self.ppr(&s.pp, None, num, None, None, None);
                if !p.is_empty() {
                    let _ = write!(o, "<w:pPr>{p}</w:pPr>");
                }
            }
            let r = rpr(&s.pc, None);
            if !r.is_empty() {
                let _ = write!(o, "<w:rPr>{r}</w:rPr>");
            }
            o.push_str("</w:style>");
        }
        o + "</w:styles>"
    }

    fn ajustes(&self) -> String {
        let mut o = format!("{X}<w:settings {ESPACIOS}>");
        let _ = write!(o, "<w:defaultTabStop w:val=\"{}\"/>", tw(self.d.tab_defecto.unwrap_or(35.45)));
        if self.d.hyphenation {
            o.push_str("<w:autoHyphenation/>");
        }
        if self.pares {
            o.push_str("<w:evenAndOddHeaders/>");
        }
        if self.n_notas > 0 {
            o.push_str("<w:footnotePr><w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/></w:footnotePr>");
        }
        if self.n_finales > 0 {
            o.push_str("<w:endnotePr><w:endnote w:id=\"-1\"/><w:endnote w:id=\"0\"/></w:endnotePr>");
        }
        o + "<w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"
    }

    fn numeracion(&self) -> String {
        let mut o = format!("{X}<w:numbering {ESPACIOS}>");
        for (i, l) in self.d.listas.iter().enumerate() {
            let _ = write!(o, "<w:abstractNum w:abstractNumId=\"{i}\"><w:multiLevelType w:val=\"{}\"/>", if l.niveles.len() > 1 { "multilevel" } else { "singleLevel" });
            for (k, n) in l.niveles.iter().take(9).enumerate() {
                let fmt = match n.formato {
                    FormatoNum::Decimal => "decimal",
                    FormatoNum::CeroDecimal => "decimalZero",
                    FormatoNum::LetraMin => "lowerLetter",
                    FormatoNum::LetraMay => "upperLetter",
                    FormatoNum::RomanoMin => "lowerRoman",
                    FormatoNum::RomanoMay => "upperRoman",
                    FormatoNum::Vineta => "bullet",
                    FormatoNum::Ninguno => "none",
                };
                let _ = write!(o, "<w:lvl w:ilvl=\"{k}\"><w:start w:val=\"{}\"/><w:numFmt w:val=\"{fmt}\"/>", n.inicio);
                match n.sigue {
                    Sigue::Tab => {}
                    Sigue::Espacio => o.push_str("<w:suff w:val=\"space\"/>"),
                    Sigue::Nada => o.push_str("<w:suff w:val=\"nothing\"/>"),
                }
                let jc = match n.alin {
                    Alin::Centro => "center",
                    Alin::Der => "right",
                    _ => "left",
                };
                let _ = write!(o, "<w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"{jc}\"/><w:pPr>", esc(&n.texto));
                if let Some(t) = n.tab.filter(|_| n.sigue == Sigue::Tab) {
                    let _ = write!(o, "<w:tabs><w:tab w:val=\"num\" w:pos=\"{}\"/></w:tabs>", tw(t));
                }
                let _ = write!(o, "<w:ind w:left=\"{}\" w:hanging=\"{}\"/></w:pPr>", tw(n.izq), tw(n.sangria));
                let mut pc = n.pc.clone();
                if pc.fuente.as_deref().is_some_and(|f| f.eq_ignore_ascii_case("OpenSymbol")) {
                    pc.fuente = None;
                }
                let r = rpr(&pc, None);
                if !r.is_empty() {
                    let _ = write!(o, "<w:rPr>{r}</w:rPr>");
                }
                o.push_str("</w:lvl>");
            }
            o.push_str("</w:abstractNum>");
        }
        o.push_str(&self.nums);
        o + "</w:numbering>"
    }

    fn nuevo_num(&mut self, lista: usize, reinicio: Option<(u8, u32)>, todos: bool) -> u32 {
        let id = self.sig_num;
        self.sig_num += 1;
        let _ = write!(self.nums, "<w:num w:numId=\"{id}\"><w:abstractNumId w:val=\"{lista}\"/>");
        if todos || reinicio.is_some() {
            let niveles = self.d.listas.get(lista).map_or(0, |l| l.niveles.len().min(9));
            for k in 0..niveles {
                let v = match reinicio {
                    Some((n, v)) if n as usize == k => v,
                    Some((n, _)) if (k as u8) < n => continue,
                    _ => self.d.listas[lista].niveles[k].inicio,
                };
                let _ = write!(self.nums, "<w:lvlOverride w:ilvl=\"{k}\"><w:startOverride w:val=\"{v}\"/></w:lvlOverride>");
            }
        }
        self.nums.push_str("</w:num>");
        id
    }
    fn num_estilo(&mut self, lista: usize) -> u32 {
        if let Some(n) = self.instancias.get(&(lista, u32::MAX)) {
            return *n;
        }
        let n = self.nuevo_num(lista, None, false);
        self.instancias.insert((lista, u32::MAX), n);
        self.usadas_lista(lista);
        n
    }
    fn usadas_lista(&mut self, _l: usize) {}
    fn num(&mut self, en: &EnLista) -> u32 {
        let k = (en.lista, en.instancia);
        if let (Some(n), None) = (self.instancias.get(&k), en.reinicio) {
            return *n;
        }
        // Another numbering of the same style starts over; the first one does not need to.
        let usada = self.instancias.keys().any(|x| x.0 == en.lista);
        let n = self.nuevo_num(en.lista, en.reinicio.map(|r| (en.nivel, r)), usada && en.reinicio.is_none());
        self.instancias.insert(k, n);
        n
    }

    fn ppr_simple(&mut self, p: &PropP) -> String {
        self.ppr(p, None, None, None, None, None)
    }
    fn ppr(&mut self, p: &PropP, estilo: Option<&str>, num: Option<(u32, u8)>, ind_lista: Option<f32>, marca: Option<&PropC>, sect: Option<&str>) -> String {
        let mut o = String::new();
        if let Some(s) = estilo {
            let _ = write!(o, "<w:pStyle w:val=\"{}\"/>", esc(&self.id(s)));
        }
        let b = |o: &mut String, n: &str, v: Option<bool>| {
            if let Some(v) = v {
                let _ = write!(o, "<w:{n}{}/>", if v { "" } else { " w:val=\"0\"" });
            }
        };
        b(&mut o, "keepNext", p.con_siguiente);
        b(&mut o, "keepLines", p.juntas);
        b(&mut o, "pageBreakBefore", p.salto_antes);
        o.push_str(&super::typography::docx_frame(p));
        b(&mut o, "widowControl", p.viudas);
        if let Some((n, l)) = num {
            let _ = write!(o, "<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{n}\"/></w:numPr>");
        }
        o.push_str(super::typography::docx_line_numbers(p));
        if let Some(bs) = &p.bordes {
            o.push_str("<w:pBdr>");
            for (i, n) in [(0, "top"), (2, "left"), (1, "bottom"), (3, "right")] {
                if let Some(x) = &bs[i] {
                    o.push_str(&borde(n, x.as_ref()));
                }
            }
            o.push_str("</w:pBdr>");
        }
        if let Some(f) = &p.fondo {
            let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"/>");
        }
        if let Some(t) = &p.tabs {
            if !t.is_empty() {
                o.push_str("<w:tabs>");
                for x in t {
                    let v = match x.tipo {
                        TipoTab::Izq => "left",
                        TipoTab::Centro => "center",
                        TipoTab::Der => "right",
                        TipoTab::Decimal => "decimal",
                    };
                    let rel = match x.relleno {
                        Some('.') => " w:leader=\"dot\"",
                        Some('-') => " w:leader=\"hyphen\"",
                        Some('_') => " w:leader=\"underscore\"",
                        Some('·') => " w:leader=\"middleDot\"",
                        _ => "",
                    };
                    let _ = write!(o, "<w:tab w:val=\"{v}\"{rel} w:pos=\"{}\"/>", tw(x.pos));
                }
                o.push_str("</w:tabs>");
            }
        }
        o.push_str(super::typography::docx_hyphens(p));
        b(&mut o, "bidi", p.dcha_izq);
        if p.antes.is_some() || p.despues.is_some() || p.interlineado.is_some() {
            o.push_str("<w:spacing");
            if let Some(v) = p.antes {
                let _ = write!(o, " w:before=\"{}\"", tw(v).max(0));
            }
            if let Some(v) = p.despues {
                let _ = write!(o, " w:after=\"{}\"", tw(v).max(0));
            }
            match p.interlineado {
                Some(Interl::Prop(f)) => {
                    let _ = write!(o, " w:line=\"{}\" w:lineRule=\"auto\"", (f * 240.).round() as i64);
                }
                Some(Interl::Exacto(v)) => {
                    let _ = write!(o, " w:line=\"{}\" w:lineRule=\"exact\"", tw(v));
                }
                Some(Interl::Minimo(v)) => {
                    let _ = write!(o, " w:line=\"{}\" w:lineRule=\"atLeast\"", tw(v));
                }
                None => {}
            }
            o.push_str("/>");
        }
        let izq = p.izq.or(ind_lista);
        if izq.is_some() || p.der.is_some() || p.primera.is_some() {
            o.push_str("<w:ind");
            if let Some(v) = izq {
                let _ = write!(o, " w:left=\"{}\"", tw(v));
            }
            if let Some(v) = p.der {
                let _ = write!(o, " w:right=\"{}\"", tw(v));
            }
            match p.primera {
                Some(v) if v < 0. => {
                    let _ = write!(o, " w:hanging=\"{}\"", tw(-v));
                }
                Some(v) => {
                    let _ = write!(o, " w:firstLine=\"{}\"", tw(v));
                }
                None => {}
            }
            o.push_str("/>");
        }
        if let Some(a) = p.alin {
            let v = match a {
                Alin::Izq => "left",
                Alin::Centro => "center",
                Alin::Der => "right",
                Alin::Just => "both",
            };
            let _ = write!(o, "<w:jc w:val=\"{v}\"/>");
        }
        if let Some(n) = p.esquema.filter(|n| (1..=9).contains(n)) {
            let _ = write!(o, "<w:outlineLvl w:val=\"{}\"/>", n - 1);
        }
        if let Some(m) = marca {
            let r = rpr(m, None);
            if !r.is_empty() {
                let _ = write!(o, "<w:rPr>{r}</w:rPr>");
            }
        }
        if let Some(s) = sect {
            o.push_str(s);
        }
        o
    }

    // ---------- Body ----------

    fn bloques(&mut self, bs: &[Bloque], o: &mut String, rels: &mut Rels) {
        for b in bs {
            match b {
                Bloque::P(p) => self.parrafo(p, o, rels, None),
                Bloque::T(t) => self.tabla(t, o, rels),
            }
        }
    }

    fn parrafo(&mut self, p: &Parrafo, o: &mut String, rels: &mut Rels, sect: Option<&str>) {
        if let Some((frame, rest)) = super::typography::split_drop_cap(p) {
            self.parrafo(&frame, o, rels, None);
            return self.parrafo(&rest, o, rels, sect);
        }
        let (num, ind) = match &p.lista {
            Some(l) if l.sin_numero => (None, self.d.listas.get(l.lista).and_then(|x| x.niveles.get(l.nivel as usize)).map(|n| n.izq)),
            Some(l) if (l.nivel as usize) < 9 && l.lista < self.d.listas.len() => (Some((self.num(l), l.nivel)), None),
            _ => (None, None),
        };
        let ppr = self.ppr(&p.pp, p.estilo.as_deref(), num, ind, Some(&p.pc), sect);
        o.push_str("<w:p>");
        if !ppr.is_empty() {
            let _ = write!(o, "<w:pPr>{ppr}</w:pPr>");
        }
        if let Some(x) = self.prefijo.take() {
            o.push_str(&x);
        }
        let mut enlace = false;
        for i in &p.ins {
            match i {
                Ins::Texto { t, estilo, pc } => {
                    let r = rpr(pc, estilo.as_deref().map(|s| self.id(s)).as_deref());
                    let etiqueta = if matches!(self.cambio, Some((TipoCambio::Borrado, ..))) { "w:delText" } else { "w:t" };
                    self.run(o, &r, &format!("<{etiqueta} xml:space=\"preserve\">{}</{etiqueta}>", esc(t)));
                }
                Ins::Tab { pc } => {
                    let r = rpr(pc, None);
                    self.run(o, &r, "<w:tab/>");
                }
                Ins::Salto(s) => {
                    let x = match s {
                        Salto::Linea => "<w:br/>",
                        Salto::Pagina => "<w:br w:type=\"page\"/>",
                        Salto::Columna => "<w:br w:type=\"column\"/>",
                    };
                    self.run(o, "", x);
                }
                Ins::Campo { campo, texto, pc } => {
                    let seq;
                    let instr = match campo {
                        Campo::Secuencia(n) => {
                            seq = format!(" SEQ {n} \\* ARABIC ");
                            seq.as_str()
                        }
                        Campo::Pagina => " PAGE ",
                        Campo::Paginas => " NUMPAGES ",
                        Campo::Fecha => " DATE ",
                        Campo::Hora => " TIME ",
                        Campo::Titulo => " TITLE ",
                        Campo::Asunto => " SUBJECT ",
                        Campo::Autor => " AUTHOR ",
                        Campo::Archivo => " FILENAME ",
                        Campo::Palabras => " NUMWORDS ",
                    };
                    let r = rpr(pc, None);
                    let _ = write!(o, "<w:fldSimple w:instr=\"{instr}\">");
                    self.run(o, &r, &format!("<w:t xml:space=\"preserve\">{}</w:t>", esc(texto)));
                    o.push_str("</w:fldSimple>");
                }
                Ins::EnlaceIni(d) => {
                    if enlace {
                        o.push_str("</w:hyperlink>");
                    }
                    enlace = true;
                    if let Some(m) = d.strip_prefix('#') {
                        let _ = write!(o, "<w:hyperlink w:anchor=\"{}\">", esc(m));
                    } else if d.is_empty() {
                        o.push_str("<w:hyperlink>");
                    } else {
                        let id = rels.poner("hyperlink", d, true);
                        let _ = write!(o, "<w:hyperlink r:id=\"{id}\" w:history=\"1\">");
                    }
                }
                Ins::EnlaceFin => {
                    if enlace {
                        o.push_str("</w:hyperlink>");
                        enlace = false;
                    }
                }
                Ins::MarcaIni(n) => {
                    let id = self.sig_marca;
                    self.sig_marca += 1;
                    self.marcas.insert(n.clone(), id);
                    let _ = write!(o, "<w:bookmarkStart w:id=\"{id}\" w:name=\"{}\"/>", esc(n));
                }
                Ins::MarcaFin(n) => {
                    if let Some(id) = self.marcas.remove(n) {
                        let _ = write!(o, "<w:bookmarkEnd w:id=\"{id}\"/>");
                    }
                }
                Ins::Nota { final_, cuerpo, pc } => {
                    let (n, etq) = if *final_ {
                        self.n_finales += 1;
                        (self.n_finales, "endnote")
                    } else {
                        self.n_notas += 1;
                        (self.n_notas, "footnote")
                    };
                    let mut r = pc.clone();
                    r.vertical = Some(Vert::Super);
                    let rr = rpr(&r, None);
                    let ref_ = if *final_ { "endnoteReference" } else { "footnoteReference" };
                    self.run(o, &rr, &format!("<w:{ref_} w:id=\"{n}\"/>"));
                    let marca = if *final_ { "endnoteRef" } else { "footnoteRef" };
                    let guardado = self.cambio.take();
                    self.prefijo = Some(format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:{marca}/></w:r><w:r><w:t xml:space=\"preserve\"> </w:t></w:r>"));
                    let mut b = String::new();
                    let mut nrels = std::mem::take(if *final_ { &mut self.rfinales } else { &mut self.rnotas });
                    self.bloques(cuerpo, &mut b, &mut nrels);
                    *(if *final_ { &mut self.rfinales } else { &mut self.rnotas }) = nrels;
                    if let Some(x) = self.prefijo.take() {
                        let _ = write!(b, "<w:p>{x}</w:p>");
                    }
                    self.cambio = guardado;
                    let destino = if *final_ { &mut self.finales } else { &mut self.notas };
                    let _ = write!(destino, "<w:{etq} w:id=\"{n}\">{b}</w:{etq}>");
                }
                Ins::Imagen(im) => {
                    let x = self.imagen(im, rels);
                    self.run(o, "", &x);
                }
                Ins::Cuadro(c) => {
                    let x = self.cuadro(c, rels);
                    self.run(o, "", &x);
                }
                Ins::Rotulo(r) => {
                    let x = self.rotulo(r);
                    self.run(o, "", &x);
                }
                Ins::Formula(e) => o.push_str(&super::formulas::a_omml(e)),
                Ins::ComentIni(i) => {
                    let _ = write!(o, "<w:commentRangeStart w:id=\"{i}\"/>");
                }
                Ins::ComentFin(i) => {
                    let _ = write!(o, "<w:commentRangeEnd w:id=\"{i}\"/><w:r><w:commentReference w:id=\"{i}\"/></w:r>");
                }
                Ins::CambioIni { id, tipo, autor, fecha: f } => self.cambio = Some((*tipo, *id, autor.clone(), f.clone())),
                Ins::CambioFin(id) => {
                    if self.cambio.as_ref().is_some_and(|c| c.1 == *id) {
                        self.cambio = None;
                    }
                }
            }
        }
        if enlace {
            o.push_str("</w:hyperlink>");
        }
        o.push_str("</w:p>");
    }

    /// A run of text, inside its tracked change if there is one.
    fn run(&self, o: &mut String, rpr: &str, x: &str) {
        let (ini, fin) = match &self.cambio {
            Some((t, id, autor, f)) => {
                let e = if *t == TipoCambio::Insercion { "w:ins" } else { "w:del" };
                (format!("<{e} w:id=\"{}\" w:author=\"{}\" w:date=\"{}\">", 9000 + id, esc(autor), esc(&fecha(f))), format!("</{e}>"))
            }
            None => (String::new(), String::new()),
        };
        o.push_str(&ini);
        o.push_str("<w:r>");
        if !rpr.is_empty() {
            let _ = write!(o, "<w:rPr>{rpr}</w:rPr>");
        }
        o.push_str(x);
        o.push_str("</w:r>");
        o.push_str(&fin);
    }

    fn medio(&mut self, m: usize, rels: &mut Rels) -> Option<String> {
        let (n, _) = self.d.medios.get(m)?;
        self.usadas.insert(m);
        if let Some(id) = rels.medios.get(&m) {
            return Some(id.clone());
        }
        let id = rels.poner("image", &format!("media/{n}"), false);
        rels.medios.insert(m, id.clone());
        Some(id)
    }

    fn imagen(&mut self, im: &Imagen, rels: &mut Rels) -> String {
        let Some(rid) = self.medio(im.medio, rels) else { return String::new() };
        let (cx, cy) = (emu(im.ancho), emu(im.alto));
        let n = self.docpr;
        let g = format!("<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"{n}\" name=\"Imagen {n}\" descr=\"{}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\">{}</a:blip><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>", esc(&im.descr), super::typography::DML_WASHOUT.filter(|_| im.washout).unwrap_or(""));
        self.dibujo(cx, cy, im.ancla.as_ref(), &format!("Imagen {n}"), &im.descr, &g)
    }

    fn cuadro(&mut self, c: &Cuadro, rels: &mut Rels) -> String {
        let (cx, cy) = (emu(c.ancho), emu(c.alto));
        let mut b = String::new();
        let guardado = self.cambio.take();
        self.bloques(&c.bloques, &mut b, rels);
        self.cambio = guardado;
        if !b.ends_with("</w:p>") {
            b.push_str("<w:p/>");
        }
        let relleno = c.fondo.as_ref().map_or("<a:noFill/>".to_string(), |f| format!("<a:solidFill><a:srgbClr val=\"{f}\"/></a:solidFill>"));
        let linea = c.borde.as_ref().map_or("<a:ln><a:noFill/></a:ln>".to_string(), |x| format!("<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:ln>", emu(x.ancho), x.color));
        let g = format!("<a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{relleno}{linea}</wps:spPr><wps:txbx><w:txbxContent>{b}</w:txbxContent></wps:txbx><wps:bodyPr lIns=\"36000\" tIns=\"36000\" rIns=\"36000\" bIns=\"36000\"/></wps:wsp></a:graphicData></a:graphic>");
        let n = self.docpr;
        let d = self.dibujo(cx, cy, c.ancla.as_ref(), &format!("Cuadro {n}"), "", &g);
        format!("<mc:AlternateContent><mc:Choice Requires=\"wps\">{d}</mc:Choice></mc:AlternateContent>")
    }

    /// Text as a shape, in VML as Word writes its watermarks.
    fn rotulo(&mut self, r: &Rotulo) -> String {
        let n = self.docpr;
        self.docpr += 1;
        let nombre = if r.marca_agua { format!("PowerPlusWaterMarkObject{n}") } else { format!("Rotulo{n}") };
        let mut estilo = format!("position:absolute;margin-left:0;margin-top:0;width:{:.1}pt;height:{:.1}pt;", r.ancho, r.alto);
        if r.giro.abs() > 0.01 {
            let _ = write!(estilo, "rotation:{};", ((-r.giro).rem_euclid(360.) * 100.).round() / 100.);
        }
        match &r.ancla {
            Some(a) => {
                let pos = |al: Option<&str>, rel: &str, eje: &str, d: f32| match al {
                    Some(v) => format!("mso-position-{eje}:{v};mso-position-{eje}-relative:{rel};"),
                    None => format!("margin-{}:{:.1}pt;mso-position-{eje}-relative:{rel};", if eje == "horizontal" { "left" } else { "top" }, d),
                };
                let ah = a.alin_h.map(|x| match x {
                    AlinH::Izq => "left",
                    AlinH::Centro => "center",
                    AlinH::Der => "right",
                });
                let av = a.alin_v.map(|x| match x {
                    AlinV::Arriba => "top",
                    AlinV::Centro => "center",
                    AlinV::Abajo => "bottom",
                });
                let rh = match a.rel_h {
                    RelH::Pagina => "page",
                    RelH::Margen => "margin",
                    _ => "text",
                };
                let rv = match a.rel_v {
                    RelV::Pagina => "page",
                    RelV::Margen => "margin",
                    _ => "text",
                };
                estilo = estilo.replace("margin-left:0;margin-top:0;", "");
                estilo.push_str(&pos(ah, rh, "horizontal", a.x));
                estilo.push_str(&pos(av, rv, "vertical", a.y));
                if a.ajuste == Ajuste::Detras {
                    estilo.push_str("z-index:-251657216;");
                }
            }
            None => estilo = estilo.replace("position:absolute;margin-left:0;margin-top:0;", ""),
        }
        format!(
            "<w:pict><v:shapetype id=\"_x0000_t136\" coordsize=\"21600,21600\" o:spt=\"136\" adj=\"10800\" path=\"m@7,l@8,m@5,21600l@6,21600e\"><v:path textpathok=\"t\" o:connecttype=\"custom\"/><v:textpath on=\"t\" fitshape=\"t\"/><o:lock v:ext=\"edit\" text=\"t\" shapetype=\"t\"/></v:shapetype><v:shape id=\"{nombre}\" type=\"#_x0000_t136\" style=\"{}\" o:allowincell=\"f\" fillcolor=\"#{}\" stroked=\"f\"><v:fill opacity=\"{:.2}\"/><v:textpath on=\"t\" style=\"font-family:&quot;{}&quot;;font-size:1pt\" string=\"{}\"/></v:shape></w:pict>",
            esc(estilo.trim_end_matches(';')),
            r.color,
            r.opacidad.clamp(0., 1.),
            esc(&r.fuente),
            esc(&r.texto)
        )
    }

    fn dibujo(&mut self, cx: i64, cy: i64, ancla: Option<&Ancla>, nombre: &str, descr: &str, g: &str) -> String {
        let n = self.docpr;
        self.docpr += 1;
        let pr = format!("<wp:docPr id=\"{n}\" name=\"{}\" descr=\"{}\"/>", esc(nombre), esc(descr));
        let Some(a) = ancla else {
            return format!("<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{pr}<wp:cNvGraphicFramePr/>{g}</wp:inline></w:drawing>");
        };
        let m = emu(a.margen);
        let detras = a.ajuste == Ajuste::Detras;
        let rh = match a.rel_h {
            RelH::Pagina => "page",
            RelH::Margen => "margin",
            RelH::Columna => "column",
            RelH::Caracter => "character",
        };
        let rv = match a.rel_v {
            RelV::Pagina => "page",
            RelV::Margen => "margin",
            RelV::Parrafo => "paragraph",
            RelV::Linea => "line",
        };
        let ph = match a.alin_h {
            Some(AlinH::Izq) => "<wp:align>left</wp:align>".to_string(),
            Some(AlinH::Centro) => "<wp:align>center</wp:align>".to_string(),
            Some(AlinH::Der) => "<wp:align>right</wp:align>".to_string(),
            None => format!("<wp:posOffset>{}</wp:posOffset>", emu(a.x)),
        };
        let pv = match a.alin_v {
            Some(AlinV::Arriba) => "<wp:align>top</wp:align>".to_string(),
            Some(AlinV::Centro) => "<wp:align>center</wp:align>".to_string(),
            Some(AlinV::Abajo) => "<wp:align>bottom</wp:align>".to_string(),
            None => format!("<wp:posOffset>{}</wp:posOffset>", emu(a.y)),
        };
        let ajuste = match a.ajuste {
            Ajuste::Detras | Ajuste::Delante => "<wp:wrapNone/>",
            Ajuste::Cuadrado => "<wp:wrapSquare wrapText=\"bothSides\"/>",
            Ajuste::ArribaAbajo => "<wp:wrapTopAndBottom/>",
        };
        format!("<w:drawing><wp:anchor distT=\"{m}\" distB=\"{m}\" distL=\"{m}\" distR=\"{m}\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"{}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"{rh}\">{ph}</wp:positionH><wp:positionV relativeFrom=\"{rv}\">{pv}</wp:positionV><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>{ajuste}{pr}<wp:cNvGraphicFramePr/>{g}</wp:anchor></w:drawing>", 251658240 + n, detras as u8)
    }

    fn tabla(&mut self, t: &Tabla, o: &mut String, rels: &mut Rels) {
        o.push_str("<w:tbl><w:tblPr>");
        let total: f32 = t.columnas.iter().sum();
        match t.ancho {
            Some(a) => {
                let _ = write!(o, "<w:tblW w:w=\"{}\" w:type=\"dxa\"/>", tw(a));
            }
            None => {
                let _ = write!(o, "<w:tblW w:w=\"{}\" w:type=\"dxa\"/>", tw(total));
            }
        }
        if let Some(a) = t.alin {
            let v = match a {
                Alin::Centro => "center",
                Alin::Der => "right",
                _ => "left",
            };
            let _ = write!(o, "<w:jc w:val=\"{v}\"/>");
        }
        if let Some(s) = t.sangria {
            let _ = write!(o, "<w:tblInd w:w=\"{}\" w:type=\"dxa\"/>", tw(s));
        }
        if let Some(f) = &t.fondo {
            let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"/>");
        }
        o.push_str("<w:tblLayout w:type=\"fixed\"/><w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>");
        for c in &t.columnas {
            let _ = write!(o, "<w:gridCol w:w=\"{}\"/>", tw(*c));
        }
        o.push_str("</w:tblGrid>");
        // Formatting of the cell that starts each vertical merge, per column.
        let mut arriba: HashMap<usize, &Celda> = HashMap::new();
        for f in &t.filas {
            o.push_str("<w:tr>");
            if f.no_partir || f.alto.is_some() || f.cabecera {
                o.push_str("<w:trPr>");
                if f.no_partir {
                    o.push_str("<w:cantSplit/>");
                }
                if let Some((a, exacto)) = f.alto {
                    let _ = write!(o, "<w:trHeight w:val=\"{}\" w:hRule=\"{}\"/>", tw(a), if exacto { "exact" } else { "atLeast" });
                }
                if f.cabecera {
                    o.push_str("<w:tblHeader/>");
                }
                o.push_str("</w:trPr>");
            }
            let mut col = 0usize;
            for c in &f.celdas {
                let span = c.span.max(1) as usize;
                let ancho: f32 = t.columnas.iter().skip(col).take(span).sum();
                let base = match c.vmerge {
                    VMerge::Sigue => arriba.get(&col).copied().unwrap_or(c),
                    VMerge::Inicio => {
                        arriba.insert(col, c);
                        c
                    }
                    VMerge::No => c,
                };
                let _ = write!(o, "<w:tc><w:tcPr><w:tcW w:w=\"{}\" w:type=\"dxa\"/>", tw(ancho));
                if span > 1 {
                    let _ = write!(o, "<w:gridSpan w:val=\"{span}\"/>");
                }
                match c.vmerge {
                    VMerge::Inicio => o.push_str("<w:vMerge w:val=\"restart\"/>"),
                    VMerge::Sigue => o.push_str("<w:vMerge/>"),
                    VMerge::No => {}
                }
                if base.bordes.iter().any(|b| b.is_some()) {
                    o.push_str("<w:tcBorders>");
                    for (i, n) in [(0, "top"), (2, "left"), (1, "bottom"), (3, "right")] {
                        if let Some(x) = &base.bordes[i] {
                            o.push_str(&borde(n, x.as_ref()));
                        }
                    }
                    o.push_str("</w:tcBorders>");
                }
                if let Some(f) = &base.fondo {
                    let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"/>");
                }
                if let Some(r) = base.relleno {
                    let _ = write!(o, "<w:tcMar><w:top w:w=\"{}\" w:type=\"dxa\"/><w:left w:w=\"{}\" w:type=\"dxa\"/><w:bottom w:w=\"{}\" w:type=\"dxa\"/><w:right w:w=\"{}\" w:type=\"dxa\"/></w:tcMar>", tw(r[0]), tw(r[2]), tw(r[1]), tw(r[3]));
                }
                if let Some(v) = base.valign {
                    let v = match v {
                        VAlin::Arriba => "top",
                        VAlin::Centro => "center",
                        VAlin::Abajo => "bottom",
                    };
                    let _ = write!(o, "<w:vAlign w:val=\"{v}\"/>");
                }
                o.push_str("</w:tcPr>");
                let mut b = String::new();
                if c.vmerge != VMerge::Sigue {
                    self.bloques(&c.bloques, &mut b, rels);
                }
                if !b.ends_with("</w:p>") {
                    b.push_str("<w:p/>");
                }
                o.push_str(&b);
                o.push_str("</w:tc>");
                col += span;
            }
            if f.celdas.is_empty() {
                o.push_str("<w:tc><w:p/></w:tc>");
            }
            o.push_str("</w:tr>");
        }
        o.push_str("</w:tbl>");
    }

    // ---------- Sections ----------

    fn cabecera(&mut self, b: &[Bloque], pie: bool) -> String {
        if let Some((_, n)) = self.cabeceras.iter().find(|(x, n)| x == b && n.starts_with(if pie { "footer" } else { "header" })) {
            return n.clone();
        }
        let n = format!("{}{}.xml", if pie { "footer" } else { "header" }, self.partes.len() + 1);
        let mut r = Rels::default();
        let mut x = String::new();
        let guardado = self.cambio.take();
        self.bloques(b, &mut x, &mut r);
        self.cambio = guardado;
        if !x.ends_with("</w:p>") {
            x.push_str("<w:p/>");
        }
        let e = if pie { "ftr" } else { "hdr" };
        let xml = format!("{X}<w:{e} {ESPACIOS}>{x}</w:{e}>");
        self.partes.push((n.clone(), xml, r));
        self.cabeceras.push((b.to_vec(), n.clone()));
        n
    }

    fn sect(&mut self, s: &Seccion, primera: bool, rels: &mut Rels) -> String {
        let p = &s.pagina;
        let mut o = String::from("<w:sectPr>");
        let hay_cab = self.d.secciones.iter().any(|s| s.pagina.cab.normal.is_some() || s.pagina.cab.primera.is_some());
        let hay_pie = self.d.secciones.iter().any(|s| s.pagina.pie.normal.is_some() || s.pagina.pie.primera.is_some());
        for (pie, c, hay) in [(false, &p.cab, hay_cab), (true, &p.pie, hay_pie)] {
            if !hay {
                continue;
            }
            let etq = if pie { "footerReference" } else { "headerReference" };
            let vacio: Vec<Bloque> = vec![];
            let normal = c.normal.as_deref().unwrap_or(&vacio);
            let mut refs = vec![("default", normal)];
            if self.pares {
                refs.push(("even", c.pares.as_deref().unwrap_or(normal)));
            }
            if let Some(x) = &c.primera {
                refs.push(("first", x));
            }
            for (tipo, b) in refs {
                let parte = self.cabecera(b, pie);
                let id = rels.poner(if pie { "footer" } else { "header" }, &parte, false);
                let _ = write!(o, "<w:{etq} w:type=\"{tipo}\" r:id=\"{id}\"/>");
            }
        }
        if s.continua && !primera {
            o.push_str("<w:type w:val=\"continuous\"/>");
        }
        let _ = write!(o, "<w:pgSz w:w=\"{}\" w:h=\"{}\"{}/>", tw(p.ancho), tw(p.alto), if p.horizontal { " w:orient=\"landscape\"" } else { "" });
        let m = p.margen;
        let _ = write!(o, "<w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" w:header=\"{}\" w:footer=\"{}\" w:gutter=\"0\"/>", tw(m[0]), tw(m[1]), tw(m[2]), tw(m[3]), tw(p.dist_cab), tw(p.dist_pie));
        if p.bordes.iter().any(Option::is_some) {
            // ODF measures the gap from the text, as `offsetFrom="text"` does.
            o.push_str("<w:pgBorders w:offsetFrom=\"text\">");
            for (k, n) in [(0, "top"), (2, "left"), (1, "bottom"), (3, "right")] {
                if let Some(b) = &p.bordes[k] {
                    o.push_str(&borde(n, Some(b)));
                }
            }
            o.push_str("</w:pgBorders>");
        }
        o.push_str(&super::typography::docx_ln_num_type(self.d));
        if p.inicio_num.is_some() || p.num_formato.is_some() {
            o.push_str("<w:pgNumType");
            if let Some(f) = &p.num_formato {
                let _ = write!(o, " w:fmt=\"{}\"", esc(f));
            }
            if let Some(n) = p.inicio_num {
                let _ = write!(o, " w:start=\"{n}\"");
            }
            o.push_str("/>");
        }
        if let Some(c) = super::typography::docx_cols(p) {
            o.push_str(&c);
        } else if p.columnas > 1 {
            let _ = write!(o, "<w:cols w:num=\"{}\" w:space=\"{}\"{}/>", p.columnas, tw(p.espacio_col), if p.linea_col { " w:sep=\"1\"" } else { "" });
        }
        if p.cab.primera.is_some() || p.pie.primera.is_some() {
            o.push_str("<w:titlePg/>");
        }
        o + "</w:sectPr>"
    }
}

fn borde(n: &str, b: Option<&Borde>) -> String {
    match b {
        None => format!("<w:{n} w:val=\"nil\"/>"),
        Some(b) => {
            let v = match b.estilo {
                EstiloBorde::Simple => "single",
                EstiloBorde::Doble => "double",
                EstiloBorde::Puntos => "dotted",
                EstiloBorde::Rayas => "dashed",
            };
            format!("<w:{n} w:val=\"{v}\" w:sz=\"{}\" w:space=\"{}\" w:color=\"{}\"/>", ((b.ancho * 8.).round() as i64).clamp(2, 96), b.espacio.round().clamp(0., 31.) as i64, b.color)
        }
    }
}

const RESALTES: &[(&str, &str)] = &[
    ("FFFF00", "yellow"),
    ("00FF00", "green"),
    ("00FFFF", "cyan"),
    ("FF00FF", "magenta"),
    ("0000FF", "blue"),
    ("FF0000", "red"),
    ("000080", "darkBlue"),
    ("008080", "darkCyan"),
    ("008000", "darkGreen"),
    ("800080", "darkMagenta"),
    ("800000", "darkRed"),
    ("808000", "darkYellow"),
    ("808080", "darkGray"),
    ("C0C0C0", "lightGray"),
    ("000000", "black"),
    ("FFFFFF", "white"),
];
pub fn resalte_por_nombre(n: &str) -> Option<&'static str> {
    RESALTES.iter().find(|x| x.1 == n).map(|x| x.0)
}

/// Character properties in the order Word requires.
fn rpr(c: &PropC, estilo: Option<&str>) -> String {
    let mut o = String::new();
    if let Some(s) = estilo {
        let _ = write!(o, "<w:rStyle w:val=\"{}\"/>", esc(s));
    }
    if c.fuente.is_some() || c.fuente_asia.is_some() || c.fuente_cs.is_some() {
        o.push_str("<w:rFonts");
        if let Some(f) = &c.fuente {
            let _ = write!(o, " w:ascii=\"{0}\" w:hAnsi=\"{0}\"", esc(f));
        }
        if let Some(f) = &c.fuente_asia {
            let _ = write!(o, " w:eastAsia=\"{}\"", esc(f));
        }
        if let Some(f) = &c.fuente_cs {
            let _ = write!(o, " w:cs=\"{}\"", esc(f));
        }
        o.push_str("/>");
    }
    let b = |o: &mut String, n: &str, v: Option<bool>| {
        if let Some(v) = v {
            let _ = write!(o, "<w:{n}{}/>", if v { "" } else { " w:val=\"0\"" });
        }
    };
    b(&mut o, "b", c.negrita);
    b(&mut o, "bCs", c.negrita);
    b(&mut o, "i", c.cursiva);
    b(&mut o, "iCs", c.cursiva);
    b(&mut o, "caps", c.mayusculas);
    b(&mut o, "smallCaps", c.versalitas);
    match c.tachado {
        Some(0) => o.push_str("<w:strike w:val=\"0\"/>"),
        Some(2) => o.push_str("<w:dstrike/>"),
        Some(_) => o.push_str("<w:strike/>"),
        None => {}
    }
    b(&mut o, "outline", c.contorno);
    b(&mut o, "shadow", c.sombra);
    b(&mut o, "vanish", c.oculto);
    if let Some(x) = &c.color {
        let _ = write!(o, "<w:color w:val=\"{x}\"/>");
    }
    if let Some(x) = c.espaciado {
        let _ = write!(o, "<w:spacing w:val=\"{}\"/>", tw(x));
    }
    if let Some(x) = c.escala {
        let _ = write!(o, "<w:w w:val=\"{x}\"/>");
    }
    if let Some(t) = c.tam {
        let h = ((t * 2.).round() as i64).clamp(2, 3276);
        let _ = write!(o, "<w:sz w:val=\"{h}\"/><w:szCs w:val=\"{h}\"/>");
    }
    if let Some(r) = c.resaltado.as_deref() {
        match RESALTES.iter().find(|x| x.0 == r) {
            Some((_, n)) => {
                let _ = write!(o, "<w:highlight w:val=\"{n}\"/>");
            }
            None if r == "transparent" => {}
            None => {}
        }
    }
    if let Some(u) = c.subrayado {
        let v = match u {
            Sub::No => "none",
            Sub::Simple => "single",
            Sub::Doble => "double",
            Sub::Grueso => "thick",
            Sub::Puntos => "dotted",
            Sub::Rayas => "dash",
            Sub::Onda => "wave",
            Sub::Palabras => "words",
        };
        let _ = write!(o, "<w:u w:val=\"{v}\"/>");
    }
    if let Some(r) = c.resaltado.as_deref().filter(|r| *r != "transparent" && !RESALTES.iter().any(|x| x.0 == *r)) {
        let _ = write!(o, "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{r}\"/>");
    }
    if let Some(v) = c.vertical {
        let v = match v {
            Vert::Super => "superscript",
            Vert::Sub => "subscript",
            Vert::Normal => "baseline",
        };
        let _ = write!(o, "<w:vertAlign w:val=\"{v}\"/>");
    }
    if let Some(l) = &c.idioma {
        let _ = write!(o, "<w:lang w:val=\"{}\"/>", esc(l));
    }
    o
}
