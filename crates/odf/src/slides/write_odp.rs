//! Model to ODP.
use super::dom::esc;
use super::geometria;
use super::modelo::*;
use super::{smil_de_transicion, Zip};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

const NS: &str = concat!(
    r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" "#,
    r#"xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" "#,
    r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" "#,
    r#"xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" "#,
    r#"xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" "#,
    r#"xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0" xmlns:anim="urn:oasis:names:tc:opendocument:xmlns:animation:1.0" "#,
    r#"xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" office:version="1.3""#
);
const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";

fn cm(v: Emu) -> String {
    let s = format!("{:.4}", v as f64 / CM);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{}cm", if s.is_empty() || s == "-" { "0" } else { s })
}
fn pt(v: f32) -> String {
    let s = format!("{v:.2}");
    format!("{}pt", s.trim_end_matches('0').trim_end_matches('.'))
}
fn hex(c: u32) -> String {
    format!("#{:06x}", c & 0xFFFFFF)
}

/// Automatic styles without repeats: same family and same properties, same name.
#[derive(Default)]
struct Auto {
    v: Vec<(String, String, String)>,
    mapa: HashMap<(String, String), String>,
    prefijo: &'static str,
}
impl Auto {
    fn poner(&mut self, familia: &str, letra: &str, cuerpo: String) -> String {
        if let Some(n) = self.mapa.get(&(familia.to_string(), cuerpo.clone())) {
            return n.clone();
        }
        let n = format!("{}{letra}{}", self.prefijo, self.v.iter().filter(|x| x.0 == familia).count() + 1);
        self.mapa.insert((familia.into(), cuerpo.clone()), n.clone());
        self.v.push((familia.into(), n.clone(), cuerpo));
        n
    }
    fn xml(&self) -> String {
        let mut o = String::new();
        for (f, n, c) in &self.v {
            if f == "list" {
                let _ = write!(o, "<text:list-style style:name=\"{n}\">{c}</text:list-style>");
            } else {
                let _ = write!(o, "<style:style style:name=\"{n}\" style:family=\"{f}\"{c}</style:style>");
            }
        }
        o
    }
}

/// What is written to `office:styles` from anywhere: gradients, images, arrowheads, dashes.
#[derive(Default)]
struct Comunes {
    degradados: Vec<String>,
    /// `draw:hatch` definitions, with `{}` where the name goes.
    tramas: Vec<String>,
    imagenes: Vec<(String, String)>,
    puntas: Vec<Punta>,
    guiones: Vec<Guion>,
    fuentes: Vec<String>,
}

struct Ctx<'a> {
    p: &'a Pres,
    auto: Auto,
    com: &'a mut Comunes,
    medios: &'a [String],
    tamanos: &'a HashMap<usize, (Emu, Emu)>,
    /// Master of the slide being written.
    patron: usize,
    en_patron: bool,
    /// A drawing (ODG) is being written: no placeholders, notes, transitions or footers.
    dibujo: bool,
    /// Number of the page being written (for its `draw:id`s).
    pag: usize,
    /// Shapes of the page that some connector names: the only ones that get a `draw:id`.
    vivos: std::collections::HashSet<u32>,
}
impl Ctx<'_> {
    fn id_odf(&self, k: u32) -> String {
        format!("id{}_{k}", self.pag)
    }
}

/// `dibujo`: ODG instead of ODP.
pub fn escribir(p: &Pres, z: &mut Zip, dibujo: bool) -> Result<Vec<u8>, String> {
    let mimetype = if dibujo { "application/vnd.oasis.opendocument.graphics" } else { "application/vnd.oasis.opendocument.presentation" };
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::with_capacity(1 << 20)));
    let guardado = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(3));
    let mal = |e: zip::result::ZipError| e.to_string();
    w.start_file("mimetype", guardado).map_err(mal)?;
    w.write_all(mimetype.as_bytes()).map_err(|e| e.to_string())?;
    // Images, copied without decompressing; the natural size is only needed for cropping.
    let mut medios = vec![];
    let mut manifiesto = String::new();
    let mut tamanos = HashMap::new();
    let recortadas: Vec<usize> = todas(p).filter_map(|f| match &f.tipo {
        Tipo::Imagen { medio, recorte } if recorte.iter().any(|v| *v != 0.) => Some(*medio),
        _ => None,
    }).collect();
    for (i, m) in p.medios.iter().enumerate() {
        let n = format!("Pictures/imagen{}.{}", i + 1, m.ext);
        if recortadas.contains(&i) {
            if let Some(t) = z.tamano_natural(&m.origen) {
                tamanos.insert(i, t);
            }
        }
        if z.copiar(&m.origen, &n, &mut w) {
            let _ = write!(manifiesto, "<manifest:file-entry manifest:full-path=\"{n}\" manifest:media-type=\"{}\"/>", super::escribir_pptx::tipo_imagen(&m.ext));
        }
        medios.push(n);
    }
    let mut com = Comunes::default();
    let contenido = contenido(p, &mut com, &medios, &tamanos, dibujo);
    let estilos = estilos(p, &mut com, &medios, &tamanos, dibujo);
    w.start_file("content.xml", op).map_err(mal)?;
    w.write_all(contenido.as_bytes()).map_err(|e| e.to_string())?;
    w.start_file("styles.xml", op).map_err(mal)?;
    w.write_all(estilos.as_bytes()).map_err(|e| e.to_string())?;
    let mut meta = format!("{CAB}<office:document-meta {NS}><office:meta><meta:generator>Oficina</meta:generator>");
    if let Some(t) = &p.titulo {
        let _ = write!(meta, "<dc:title>{}</dc:title>", esc(t));
    }
    if let Some(a) = &p.autor {
        let _ = write!(meta, "<dc:creator>{}</dc:creator>", esc(a));
    }
    meta += "</office:meta></office:document-meta>";
    w.start_file("meta.xml", op).map_err(mal)?;
    w.write_all(meta.as_bytes()).map_err(|e| e.to_string())?;
    let man = format!(
        "{CAB}<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"{mimetype}\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>{manifiesto}</manifest:manifest>"
    );
    w.start_file("META-INF/manifest.xml", op).map_err(mal)?;
    w.write_all(man.as_bytes()).map_err(|e| e.to_string())?;
    Ok(w.finish().map_err(mal)?.into_inner())
}

/// All the shapes, including those inside groups and masters.
fn todas(p: &Pres) -> impl Iterator<Item = &Forma> {
    fn mete<'a>(v: &'a [Forma], o: &mut Vec<&'a Forma>) {
        for f in v {
            o.push(f);
            if let Tipo::Grupo(h) = &f.tipo {
                mete(h, o);
            }
        }
    }
    let mut o = vec![];
    for l in &p.laminas {
        mete(&l.formas, &mut o);
    }
    for pt in &p.patrones {
        mete(&pt.formas, &mut o);
    }
    o.into_iter()
}

fn nombre_patron(i: usize) -> String {
    format!("Patron{}", i + 1)
}

fn contenido(p: &Pres, com: &mut Comunes, medios: &[String], tamanos: &HashMap<usize, (Emu, Emu)>, dibujo: bool) -> String {
    let mut ctx = Ctx { p, auto: Auto::default(), com, medios, tamanos, patron: 0, en_patron: false, dibujo, pag: 0, vivos: Default::default() };
    let mut cuerpo = String::new();
    let mut pies = String::new();
    for (i, l) in p.laminas.iter().enumerate() {
        ctx.patron = l.patron.min(p.patrones.len().saturating_sub(1));
        let id = format!("pagina{}", i + 1);
        // Page style: background, hidden, transition and what it shows from the master.
        ctx.pag = i + 1;
        ctx.vivos = vivos(&l.formas);
        let mut dp = String::from("<style:drawing-page-properties");
        if dibujo {
            // The only `presentation:` thing a drawing needs: not showing the master's objects.
            if !l.con_patron {
                dp += " presentation:background-objects-visible=\"false\"";
            }
        } else {
            let _ = write!(dp, " presentation:background-visible=\"true\" presentation:background-objects-visible=\"{}\"", l.con_patron);
            if l.oculta {
                dp += " presentation:visibility=\"hidden\"";
            }
            let tiene = |c: Clase| l.formas.iter().any(|f| f.marcador.is_some_and(|m| m.clase == c));
            let _ = write!(dp, " presentation:display-footer=\"{}\" presentation:display-page-number=\"{}\" presentation:display-date-time=\"{}\"", tiene(Clase::Pie), tiene(Clase::Numero), tiene(Clase::Fecha));
        }
        if let Some(f) = &l.fondo {
            dp += &relleno_atrs(f, &mut ctx);
            dp += " draw:background-size=\"full\"";
        }
        let mut anim = String::new();
        if let Some(t) = l.transicion.as_ref().filter(|_| !dibujo) {
            if let Some(a) = t.auto_ms {
                let _ = write!(dp, " presentation:transition-type=\"automatic\" presentation:duration=\"PT{}S\"", a as f64 / 1000.);
            }
            if !t.nombre.is_empty() {
                let (tipo, sub, reves) = smil_de_transicion(t);
                let vel = match t.dur_ms {
                    Some(d) if d >= 1000 => "slow",
                    Some(d) if d < 700 => "fast",
                    _ => "medium",
                };
                let _ = write!(dp, " presentation:transition-speed=\"{vel}\" smil:type=\"{tipo}\" smil:subtype=\"{sub}\"{}", if reves { " smil:direction=\"reverse\"" } else { "" });
                let dur = t.dur_ms.unwrap_or(750) as f64 / 1000.;
                let _ = write!(anim, "<anim:par presentation:node-type=\"timing-root\"><anim:par smil:begin=\"{id}.begin\"><anim:transitionFilter smil:dur=\"{dur}s\" smil:type=\"{tipo}\" smil:subtype=\"{sub}\"{}/></anim:par></anim:par>", if reves { " smil:direction=\"reverse\"" } else { "" });
            }
        }
        dp += "/>";
        let estilo = ctx.auto.poner("drawing-page", "dp", format!(">{dp}"));
        let mut pie = String::new();
        if let Some(t) = l.formas.iter().find(|f| f.marcador.is_some_and(|m| m.clase == Clase::Pie)).and_then(|f| f.texto.as_ref()).filter(|_| !dibujo) {
            let s: Vec<String> = t.parrafos.iter().map(|p| p.texto()).collect();
            let s = s.join(" ");
            if !s.trim().is_empty() {
                let n = format!("pie{}", i + 1);
                let _ = write!(pies, "<presentation:footer-decl presentation:name=\"{n}\">{}</presentation:footer-decl>", esc(&s));
                pie = format!(" presentation:use-footer-name=\"{n}\"");
            }
        }
        // A fixed date (text with no date field) is declared like the footer.
        if let Some(t) = l.formas.iter().find(|f| f.marcador.is_some_and(|m| m.clase == Clase::Fecha)).and_then(|f| f.texto.as_ref()).filter(|_| !dibujo) {
            let campo = t.parrafos.iter().flat_map(|p| &p.tramos).any(|t| matches!(t, Tramo::Campo(..)));
            let s: Vec<String> = t.parrafos.iter().map(|p| p.texto()).collect();
            let s = s.join(" ");
            if !campo && !s.trim().is_empty() {
                let n = format!("fecha{}", i + 1);
                let _ = write!(pies, "<presentation:date-time-decl presentation:name=\"{n}\" presentation:source=\"fixed\">{}</presentation:date-time-decl>", esc(&s));
                pie += &format!(" presentation:use-date-time-name=\"{n}\"");
            }
        }
        let nombre = l.nombre.clone().unwrap_or_else(|| format!("page{}", i + 1));
        let _ = write!(cuerpo, "<draw:page draw:name=\"{}\" draw:style-name=\"{estilo}\" draw:master-page-name=\"{}\" xml:id=\"{id}\" draw:id=\"{id}\"{pie}>", esc(&nombre), nombre_patron(ctx.patron));
        let pat = p.patrones.get(ctx.patron);
        for f in &l.formas {
            if f.marcador.is_some_and(|m| matches!(m.clase, Clase::Pie | Clase::Numero | Clase::Fecha | Clase::MiniDiapo | Clase::Encabezado)) {
                continue;
            }
            if dibujo && f.marcador.is_some() {
                // A drawing has no placeholders: what they hold becomes an ordinary shape.
                if f.vacio {
                    continue;
                }
                let mut g = f.clone();
                if let Some(pat) = pat {
                    expandir(&mut g, pat);
                }
                g.marcador = None;
                forma(&mut cuerpo, &g, &mut ctx);
                continue;
            }
            forma(&mut cuerpo, f, &mut ctx);
        }
        cuerpo += &anim;
        if dibujo {
            cuerpo += "</draw:page>";
            continue;
        }
        // Speaker notes.
        let notas_dp = ctx.auto.poner("drawing-page", "dp", "><style:drawing-page-properties presentation:display-header=\"false\" presentation:display-footer=\"false\" presentation:display-page-number=\"false\" presentation:display-date-time=\"false\"/>".into());
        let _ = write!(cuerpo, "<presentation:notes draw:style-name=\"{notas_dp}\"><draw:page-thumbnail draw:layer=\"layout\" svg:width=\"14.848cm\" svg:height=\"{}\" svg:x=\"3.075cm\" svg:y=\"2.257cm\" draw:page-number=\"{}\" presentation:class=\"page\"/>", cm((14.848 * CM * p.alto as f64 / p.ancho.max(1) as f64) as Emu), i + 1);
        let mut n = Forma::nueva(Tipo::Geom { prst: "rect".into(), aj: vec![] });
        n.marcador = Some(Marcador { clase: Clase::Notas, idx: None });
        n.caja = Caja { x: (2.1 * CM) as Emu, y: (14.107 * CM) as Emu, w: (16.799 * CM) as Emu, h: (13.364 * CM) as Emu, ..Default::default() };
        n.texto = Some(Cuerpo { parrafos: l.notas.clone(), ..Default::default() });
        n.vacio = l.notas.is_empty();
        forma(&mut cuerpo, &n, &mut ctx);
        cuerpo += "</presentation:notes></draw:page>";
    }
    let fuentes: String = ctx.com.fuentes.iter().map(|f| format!("<style:font-face style:name=\"{0}\" svg:font-family=\"{1}\"/>", esc(f), esc(&comillas(f)))).collect();
    format!(
        "{CAB}<office:document-content {NS}><office:font-face-decls>{fuentes}</office:font-face-decls><office:automatic-styles>{}</office:automatic-styles><office:body>{}</office:body></office:document-content>",
        ctx.auto.xml(),
        if dibujo { format!("<office:drawing>{cuerpo}</office:drawing>") } else { format!("<office:presentation>{pies}{cuerpo}<presentation:settings presentation:mouse-visible=\"true\"/></office:presentation>") }
    )
}

/// Ids of the shapes of a page that some connector names and that are on the page.
fn vivos(v: &[Forma]) -> std::collections::HashSet<u32> {
    fn mete(v: &[Forma], existen: &mut std::collections::HashSet<u32>, citados: &mut Vec<u32>) {
        for f in v {
            existen.extend(f.id);
            if let Some(e) = &f.enlace {
                citados.extend(e.ini.iter().chain(e.fin.iter()).map(|x| x.0));
            }
            if let Tipo::Grupo(h) = &f.tipo {
                mete(h, existen, citados);
            }
        }
    }
    let (mut existen, mut citados) = (Default::default(), vec![]);
    mete(v, &mut existen, &mut citados);
    citados.retain(|i| existen.contains(i));
    citados.into_iter().collect()
}

/// OOXML connection point (0 top, 1 left, 2 bottom, 3 right) to the ODF one (0 top,
/// 1 right, 2 bottom, 3 left): the same swap both ways. The others are not translated.
fn punto_odf(idx: u32) -> Option<u32> {
    [0, 3, 2, 1].get(idx as usize).copied()
}

fn comillas(f: &str) -> String {
    if f.contains(' ') {
        format!("'{f}'")
    } else {
        f.into()
    }
}

fn estilos(p: &Pres, com: &mut Comunes, medios: &[String], tamanos: &HashMap<usize, (Emu, Emu)>, dibujo: bool) -> String {
    let mut ctx = Ctx { p, auto: Auto { prefijo: "M", ..Default::default() }, com, medios, tamanos, patron: 0, en_patron: true, dibujo, pag: 0, vivos: Default::default() };
    let mut maestras = String::new();
    let mut comunes = String::new();
    for (i, pat) in p.patrones.iter().enumerate() {
        ctx.patron = i;
        let n = nombre_patron(i);
        let mut dp = String::from("<style:drawing-page-properties draw:background-size=\"full\"");
        dp += &relleno_atrs(pat.fondo.as_ref().unwrap_or(&Relleno::Solido(Color::de(0xFFFFFF))), &mut ctx);
        dp += "/>";
        let estilo = ctx.auto.poner("drawing-page", "dp", format!(">{dp}"));
        let _ = write!(maestras, "<style:master-page style:name=\"{n}\" style:display-name=\"{}\" style:page-layout-name=\"PM1\" draw:style-name=\"{estilo}\">", esc(&pat.nombre));
        let mut hay_titulo = false;
        let mut hay_cuerpo = false;
        for f in &pat.formas {
            if dibujo && f.marcador.is_some() {
                continue;
            }
            match f.marcador.map(|m| m.clase) {
                Some(Clase::Titulo | Clase::TituloCentrado) => hay_titulo = true,
                Some(Clase::Cuerpo | Clase::Objeto) => hay_cuerpo = true,
                _ => {}
            }
            forma(&mut maestras, f, &mut ctx);
        }
        // LibreOffice places new placeholders where the master says.
        for (c, hay) in [(Clase::Titulo, hay_titulo), (Clase::Cuerpo, hay_cuerpo)] {
            if !hay && !dibujo {
                let mut f = Forma::nueva(Tipo::Geom { prst: "rect".into(), aj: vec![] });
                f.marcador = Some(Marcador { clase: c, idx: None });
                f.vacio = true;
                let (w, h) = (p.ancho, p.alto);
                f.caja = if c == Clase::Titulo { Caja { x: w / 20, y: h / 25, w: w * 9 / 10, h: h / 6, ..Default::default() } } else { Caja { x: w / 20, y: h / 4, w: w * 9 / 10, h: h * 2 / 3, ..Default::default() } };
                forma(&mut maestras, &f, &mut ctx);
            }
        }
        if dibujo {
            maestras += "</style:master-page>";
            continue;
        }
        let _ = write!(maestras, "<presentation:notes style:page-layout-name=\"PM0\"><draw:page-thumbnail presentation:style-name=\"{n}-title\" draw:layer=\"backgroundobjects\" svg:width=\"14.848cm\" svg:height=\"8.35cm\" svg:x=\"3.075cm\" svg:y=\"2.257cm\" presentation:class=\"page\"/><draw:frame presentation:style-name=\"{n}-notes\" draw:layer=\"backgroundobjects\" svg:width=\"16.799cm\" svg:height=\"13.364cm\" svg:x=\"2.1cm\" svg:y=\"14.107cm\" presentation:class=\"notes\" presentation:placeholder=\"true\"><draw:text-box/></draw:frame></presentation:notes></style:master-page>");
        // Presentation styles of the master.
        let ancla = |c: Clase| pat.formas.iter().find(|f| f.marcador.is_some_and(|m| m.clase == c)).and_then(|f| f.texto.as_ref()).and_then(|t| t.anclaje);
        let va = |a: Option<Anclaje>, d: &str| match a {
            Some(Anclaje::Medio) => "middle".to_string(),
            Some(Anclaje::Abajo) => "bottom".into(),
            Some(Anclaje::Arriba) => "top".into(),
            None => d.into(),
        };
        let _ = write!(comunes, "<style:style style:name=\"{n}-title\" style:family=\"presentation\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" draw:textarea-vertical-align=\"{}\" draw:auto-grow-height=\"false\"/>{}</style:style>", va(ancla(Clase::Titulo), "middle"), props_nivel(&pat.titulo, &mut ctx, true));
        let _ = write!(comunes, "<style:style style:name=\"{n}-subtitle\" style:family=\"presentation\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" draw:textarea-vertical-align=\"{}\" draw:auto-grow-height=\"false\"/>{}</style:style>", va(ancla(Clase::Subtitulo), "top"), props_nivel(&Nivel { alin: pat.subtitulo.alin.or(Some(Alin::Centro)), ..pat.subtitulo.clone() }, &mut ctx, true));
        let mut lista = String::new();
        for (k, nv) in pat.cuerpo.iter().enumerate().take(9) {
            lista += &nivel_lista(k, nv, nv.vineta.as_ref(), &mut ctx);
        }
        for (k, nv) in pat.cuerpo.iter().enumerate().take(9) {
            let padre = if k == 0 { String::new() } else { format!(" style:parent-style-name=\"{n}-outline{k}\"") };
            let graf = if k == 0 { format!("<style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" draw:auto-grow-height=\"false\" draw:fit-to-size=\"false\"><text:list-style style:name=\"{n}-outline1\">{lista}</text:list-style></style:graphic-properties>") } else { String::new() };
            let sin_margen = Nivel { marg_izq: None, sangria: None, vineta: None, ..nv.clone() };
            let _ = write!(comunes, "<style:style style:name=\"{n}-outline{}\" style:family=\"presentation\"{padre}>{graf}{}</style:style>", k + 1, props_nivel(&sin_margen, &mut ctx, true));
        }
        let _ = write!(comunes, "<style:style style:name=\"{n}-notes\" style:family=\"presentation\"><style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\"/><style:paragraph-properties fo:margin-left=\"0cm\" fo:text-indent=\"0cm\"/><style:text-properties fo:font-size=\"12pt\"/></style:style>");
        let _ = write!(comunes, "<style:style style:name=\"{n}-background\" style:family=\"presentation\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"/></style:style><style:style style:name=\"{n}-backgroundobjects\" style:family=\"presentation\"/>");
    }
    let otro = p.patrones.first().map(|x| x.otro.clone()).unwrap_or_default();
    let estandar = props_nivel(&Nivel { vineta: None, marg_izq: None, sangria: None, ..otro }, &mut ctx, true);
    let mut objetos = String::new();
    for (i, g) in ctx.com.degradados.iter().enumerate() {
        let _ = write!(objetos, "<draw:gradient draw:name=\"Degradado{}\" {g}</draw:gradient>", i + 1);
    }
    for (i, t) in ctx.com.tramas.iter().enumerate() {
        objetos += &t.replace("{}", &format!("Trama{}", i + 1));
    }
    for (n, h) in &ctx.com.imagenes {
        let _ = write!(objetos, "<draw:fill-image draw:name=\"{n}\" xlink:href=\"{h}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>");
    }
    for pu in &ctx.com.puntas {
        objetos += marcador_def(*pu);
    }
    for g in &ctx.com.guiones {
        objetos += guion_def(*g);
    }
    let fuentes: String = ctx.com.fuentes.iter().map(|f| format!("<style:font-face style:name=\"{0}\" svg:font-family=\"{1}\"/>", esc(f), esc(&comillas(f)))).collect();
    let (pw, ph) = (cm(p.ancho), cm(p.alto));
    let orient = if p.ancho >= p.alto { "landscape" } else { "portrait" };
    // The notes page is only needed in a presentation.
    let pm0 = if dibujo { "" } else { "<style:page-layout style:name=\"PM0\"><style:page-layout-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" fo:margin-left=\"0cm\" fo:margin-right=\"0cm\" fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" style:print-orientation=\"portrait\"/></style:page-layout>" };
    format!(
        "{CAB}<office:document-styles {NS}><office:font-face-decls>{fuentes}</office:font-face-decls><office:styles>{objetos}\
<style:default-style style:family=\"graphic\"><style:graphic-properties svg:stroke-color=\"#3465a4\" draw:fill-color=\"#729fcf\" fo:wrap-option=\"wrap\"/><style:paragraph-properties style:writing-mode=\"lr-tb\"/><style:text-properties fo:font-size=\"18pt\"/></style:default-style>\
<style:style style:name=\"standard\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\" fo:padding-top=\"0.125cm\" fo:padding-bottom=\"0.125cm\" fo:padding-left=\"0.25cm\" fo:padding-right=\"0.25cm\"/>{estandar}</style:style>\
{comunes}</office:styles><office:automatic-styles>{pm0}<style:page-layout style:name=\"PM1\"><style:page-layout-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0cm\" fo:margin-left=\"0cm\" fo:margin-right=\"0cm\" fo:page-width=\"{pw}\" fo:page-height=\"{ph}\" style:print-orientation=\"{orient}\"/></style:page-layout>{}</office:automatic-styles><office:master-styles>{}{maestras}</office:master-styles></office:document-styles>",
        ctx.auto.xml(),
        super::extras::layer_set_xml(&p.layers)
    )
}

fn marcador_def(p: Punta) -> &'static str {
    match p {
        Punta::Triangulo => "<draw:marker draw:name=\"Arrow\" svg:viewBox=\"0 0 20 30\" svg:d=\"M10 0l-10 30h20z\"/>",
        Punta::Ovalo => "<draw:marker draw:name=\"Circle\" svg:viewBox=\"0 0 1131 1131\" svg:d=\"M462 1118l-102-29-102-51-93-72-72-93-51-102-29-102-13-105 13-102 29-106 51-102 72-89 93-72 102-50 102-34 106-9 101 9 106 34 98 50 93 72 72 89 51 102 29 106 13 102-13 105-29 102-51 102-72 93-93 72-98 51-106 29-101 13z\"/>",
        Punta::Rombo => "<draw:marker draw:name=\"Square_20_45\" draw:display-name=\"Square 45\" svg:viewBox=\"0 0 1131 1131\" svg:d=\"M0 564l564 567 567-567-567-564z\"/>",
        Punta::Flecha => "<draw:marker draw:name=\"Line_20_Arrow\" draw:display-name=\"Line Arrow\" svg:viewBox=\"0 0 1122 2243\" svg:d=\"M0 2108v17 17l12 42 30 34 38 21 43 4 29-8 30-21 25-26 13-34 343-1532 339 1520 13 42 29 34 39 21 42 4 42-12 34-30 21-42v-39-12l-4 4-440-1998-9-42-25-39-38-25-43-8-42 8-38 25-26 39-8 42z\"/>",
        Punta::Sigilo => "<draw:marker draw:name=\"Arrow_20_concave\" draw:display-name=\"Arrow concave\" svg:viewBox=\"0 0 1131 1580\" svg:d=\"M1013 1491l118 89-567-1580-564 1580 114-85 136-68 148-46 161-17 161 13 153 46z\"/>",
    }
}
fn nombre_punta(p: Punta) -> &'static str {
    match p {
        Punta::Triangulo => "Arrow",
        Punta::Ovalo => "Circle",
        Punta::Rombo => "Square_20_45",
        Punta::Flecha => "Line_20_Arrow",
        Punta::Sigilo => "Arrow_20_concave",
    }
}
fn guion_def(g: Guion) -> &'static str {
    match g {
        Guion::Punto => "<draw:stroke-dash draw:name=\"Punto\" draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"100%\" draw:distance=\"100%\"/>",
        Guion::RayaPunto => "<draw:stroke-dash draw:name=\"RayaPunto\" draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"400%\" draw:dots2=\"1\" draw:dots2-length=\"100%\" draw:distance=\"300%\"/>",
        Guion::RayaLarga => "<draw:stroke-dash draw:name=\"RayaLarga\" draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"800%\" draw:distance=\"300%\"/>",
        _ => "<draw:stroke-dash draw:name=\"Raya\" draw:style=\"rect\" draw:dots1=\"1\" draw:dots1-length=\"400%\" draw:distance=\"300%\"/>",
    }
}
fn nombre_guion(g: Guion) -> &'static str {
    match g {
        Guion::Punto => "Punto",
        Guion::RayaPunto => "RayaPunto",
        Guion::RayaLarga => "RayaLarga",
        _ => "Raya",
    }
}

fn relleno_atrs(f: &Relleno, ctx: &mut Ctx) -> String {
    match f {
        Relleno::Nada => " draw:fill=\"none\"".into(),
        Relleno::Solido(c) => {
            let mut s = format!(" draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(c.rgb));
            if c.alfa < 1. {
                let _ = write!(s, " draw:opacity=\"{}%\"", (c.alfa * 100.).round());
            }
            s
        }
        Relleno::Degradado(g) => {
            let mut paradas = g.paradas.clone();
            if paradas.is_empty() {
                return " draw:fill=\"none\"".into();
            }
            // In ODF the radial gradient starts from the outside.
            if g.radial {
                paradas = paradas.iter().rev().map(|(p, c)| (1. - p, *c)).collect();
            }
            let (ini, fin) = (paradas[0].1, paradas[paradas.len() - 1].1);
            let estilo = if g.radial { "radial\" draw:cx=\"50%\" draw:cy=\"50%" } else { "linear" };
            let angulo = if g.radial { 0. } else { ((90. - g.angulo as f64) % 360. + 360.) % 360. };
            let mut d = format!("draw:style=\"{estilo}\" draw:start-color=\"{}\" draw:end-color=\"{}\" draw:start-intensity=\"100%\" draw:end-intensity=\"100%\" draw:angle=\"{}deg\" draw:border=\"0%\">", hex(ini.rgb), hex(fin.rgb), angulo.round());
            for (p, c) in &paradas {
                let _ = write!(d, "<loext:gradient-stop svg:offset=\"{}\" loext:color-type=\"rgb\" loext:color-value=\"{}\"/>", p.clamp(0., 1.), hex(c.rgb));
            }
            let i = match ctx.com.degradados.iter().position(|x| *x == d) {
                Some(i) => i,
                None => {
                    ctx.com.degradados.push(d);
                    ctx.com.degradados.len() - 1
                }
            };
            let mut s = format!(" draw:fill=\"gradient\" draw:fill-gradient-name=\"Degradado{}\"", i + 1);
            if ini.alfa < 1. {
                let _ = write!(s, " draw:opacity=\"{}%\"", (ini.alfa * 100.).round());
            }
            s
        }
        Relleno::Trama(h) => {
            let d = super::hatch::odf_def("{}", h);
            let i = match ctx.com.tramas.iter().position(|x| *x == d) {
                Some(i) => i,
                None => {
                    ctx.com.tramas.push(d);
                    ctx.com.tramas.len() - 1
                }
            };
            let mut s = format!(" draw:fill=\"hatch\" draw:fill-hatch-name=\"Trama{}\"", i + 1);
            match h.background {
                Some(c) => {
                    let _ = write!(s, " draw:fill-hatch-solid=\"true\" draw:fill-color=\"{}\"", hex(c.rgb));
                    if c.alfa < 1. {
                        let _ = write!(s, " draw:opacity=\"{}%\"", (c.alfa * 100.).round());
                    }
                }
                None => s += " draw:fill-hatch-solid=\"false\"",
            }
            s
        }
        Relleno::Imagen { medio, mosaico } => {
            let Some(h) = ctx.medios.get(*medio) else { return " draw:fill=\"none\"".into() };
            let n = format!("Imagen{}", medio + 1);
            if !ctx.com.imagenes.iter().any(|x| x.0 == n) {
                ctx.com.imagenes.push((n.clone(), h.clone()));
            }
            format!(" draw:fill=\"bitmap\" draw:fill-image-name=\"{n}\" style:repeat=\"{}\"", if *mosaico { "repeat" } else { "stretch" })
        }
    }
}

fn linea_atrs(l: &Linea, ctx: &mut Ctx) -> String {
    let Some(c) = &l.color else { return " draw:stroke=\"none\"".into() };
    let mut s = String::new();
    if l.guion == Guion::Solido {
        s += " draw:stroke=\"solid\"";
    } else {
        if !ctx.com.guiones.contains(&l.guion) {
            ctx.com.guiones.push(l.guion);
        }
        let _ = write!(s, " draw:stroke=\"dash\" draw:stroke-dash=\"{}\"", nombre_guion(l.guion));
    }
    let _ = write!(s, " svg:stroke-color=\"{}\" svg:stroke-width=\"{}\"", hex(c.rgb), cm(l.ancho));
    if c.alfa < 1. {
        let _ = write!(s, " svg:stroke-opacity=\"{}%\"", (c.alfa * 100.).round());
    }
    let ancho = cm((l.ancho * 3).max((0.2 * CM) as Emu));
    for (k, p) in [("start", l.ini), ("end", l.fin)] {
        if let Some(p) = p {
            if !ctx.com.puntas.contains(&p) {
                ctx.com.puntas.push(p);
            }
            let _ = write!(s, " draw:marker-{k}=\"{}\" draw:marker-{k}-width=\"{ancho}\" draw:marker-{k}-center=\"{}\"", nombre_punta(p), matches!(p, Punta::Ovalo | Punta::Rombo));
        }
    }
    s
}

fn cuerpo_atrs(t: &Cuerpo, caja_texto: bool) -> String {
    let mut s = String::new();
    if let Some(a) = t.anclaje {
        s += match a {
            Anclaje::Arriba => " draw:textarea-vertical-align=\"top\"",
            Anclaje::Medio => " draw:textarea-vertical-align=\"middle\"",
            Anclaje::Abajo => " draw:textarea-vertical-align=\"bottom\"",
        };
    }
    if let Some([l, tt, r, b]) = t.margenes {
        let _ = write!(s, " fo:padding-left=\"{}\" fo:padding-top=\"{}\" fo:padding-right=\"{}\" fo:padding-bottom=\"{}\"", cm(l), cm(tt), cm(r), cm(b));
    }
    match t.ajuste {
        Some(Ajuste::Encoger(_)) => s += " draw:auto-grow-height=\"false\" draw:fit-to-size=\"false\" style:shrink-to-fit=\"true\"",
        Some(Ajuste::Forma) => s += " draw:auto-grow-height=\"true\"",
        Some(Ajuste::Nada) => s += " draw:auto-grow-height=\"false\"",
        None if !caja_texto => s += " draw:auto-grow-height=\"false\"",
        None => {}
    }
    match t.envolver {
        Some(false) => s += " fo:wrap-option=\"no-wrap\"",
        Some(true) => s += " fo:wrap-option=\"wrap\"",
        None => {}
    }
    s
}

/// Paragraph and font properties of one level of a master (or of a style).
fn props_nivel(n: &Nivel, ctx: &mut Ctx, completo: bool) -> String {
    let mut o = String::new();
    let pp = parrafo_atrs(n, completo);
    if !pp.is_empty() {
        let _ = write!(o, "<style:paragraph-properties{pp}/>");
    }
    let tp = letra_atrs(&n.fin, ctx);
    if !tp.is_empty() {
        let _ = write!(o, "<style:text-properties{tp}/>");
    }
    o
}

fn espacio_atr(e: &Espacio) -> String {
    match e {
        Espacio::Pct(p) => format!("{}%", (p * 100.).round()),
        Espacio::Pt(p) => pt(*p),
    }
}

fn parrafo_atrs(p: &Parrafo, con_margen: bool) -> String {
    let mut s = String::new();
    if let Some(a) = p.alin {
        s += match a {
            Alin::Izq => " fo:text-align=\"start\"",
            Alin::Centro => " fo:text-align=\"center\"",
            Alin::Der => " fo:text-align=\"end\"",
            Alin::Just => " fo:text-align=\"justify\"",
        };
    }
    if con_margen {
        if let Some(m) = p.marg_izq {
            let _ = write!(s, " fo:margin-left=\"{}\"", cm(m));
        }
        if let Some(m) = p.sangria {
            let _ = write!(s, " fo:text-indent=\"{}\"", cm(m));
        }
    }
    if let Some(e) = &p.interlineado {
        let _ = write!(s, " fo:line-height=\"{}\"", espacio_atr(e));
    }
    // Percentage spacing before and after does not exist in ODF: it is taken relative to 18 points.
    let dist = |e: &Espacio| match e {
        Espacio::Pt(p) => pt(*p),
        Espacio::Pct(p) => pt(p * 18.),
    };
    if let Some(e) = &p.antes {
        let _ = write!(s, " fo:margin-top=\"{}\"", dist(e));
    }
    if let Some(e) = &p.despues {
        let _ = write!(s, " fo:margin-bottom=\"{}\"", dist(e));
    }
    s
}

fn letra_atrs(l: &Letra, ctx: &mut Ctx) -> String {
    let mut s = String::new();
    if let Some(f) = &l.fuente {
        if !ctx.com.fuentes.contains(f) {
            ctx.com.fuentes.push(f.clone());
        }
        let _ = write!(s, " style:font-name=\"{0}\" fo:font-family=\"{1}\"", esc(f), esc(&comillas(f)));
    }
    if let Some(t) = l.tam {
        let _ = write!(s, " fo:font-size=\"{}\"", pt(t));
    }
    if let Some(b) = l.negrita {
        s += if b { " fo:font-weight=\"bold\"" } else { " fo:font-weight=\"normal\"" };
    }
    if let Some(b) = l.cursiva {
        s += if b { " fo:font-style=\"italic\"" } else { " fo:font-style=\"normal\"" };
    }
    if let Some(b) = l.subrayado {
        s += if b { " style:text-underline-style=\"solid\" style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"" } else { " style:text-underline-style=\"none\"" };
    }
    if let Some(b) = l.tachado {
        s += if b { " style:text-line-through-style=\"solid\"" } else { " style:text-line-through-style=\"none\"" };
    }
    if let Some(c) = &l.color {
        let _ = write!(s, " fo:color=\"{}\"", hex(c.rgb));
    }
    if let Some(b) = l.base.filter(|b| *b != 0) {
        let _ = write!(s, " style:text-position=\"{}% 58%\"", b.clamp(-100, 100));
    }
    s
}

/// One level of a list style.
fn nivel_lista(k: usize, n: &Parrafo, v: Option<&Vineta>, ctx: &mut Ctx) -> String {
    let marg = n.marg_izq.unwrap_or((k as f64 * 0.9 * CM) as Emu + (0.6 * CM) as Emu);
    let sang = n.sangria.unwrap_or(-(0.6 * CM) as Emu);
    let ancho = (-sang).max(0);
    let antes = (marg + sang).max(0);
    let props = format!("<style:list-level-properties text:space-before=\"{}\" text:min-label-width=\"{}\"/>", cm(antes), cm(ancho));
    let nivel = k + 1;
    match v {
        Some(Vineta::Num { tipo, inicio }) => {
            let (f, pre, suf) = numeracion(tipo);
            let mut tp = letra_atrs(&Letra { color: n.fin.color, ..Default::default() }, ctx);
            if tp.is_empty() {
                tp = " style:use-window-font-color=\"true\"".into();
            }
            format!("<text:list-level-style-number text:level=\"{nivel}\" style:num-format=\"{f}\" style:num-prefix=\"{pre}\" style:num-suffix=\"{suf}\" text:start-value=\"{inicio}\">{props}<style:text-properties{tp} fo:font-size=\"100%\"/></text:list-level-style-number>")
        }
        Some(Vineta::Car { c, fuente, color, tam }) => {
            let mut tp = String::new();
            if let Some(f) = fuente {
                let _ = write!(tp, " fo:font-family=\"{}\"", esc(&comillas(f)));
            }
            match color {
                Some(c) => {
                    let _ = write!(tp, " fo:color=\"{}\"", hex(c.rgb));
                }
                None => tp += " style:use-window-font-color=\"true\"",
            }
            let _ = write!(tp, " fo:font-size=\"{}%\"", (tam.unwrap_or(1.) * 100.).round());
            format!("<text:list-level-style-bullet text:level=\"{nivel}\" text:bullet-char=\"{}\">{props}<style:text-properties{tp}/></text:list-level-style-bullet>", esc(c))
        }
        _ => format!("<text:list-level-style-bullet text:level=\"{nivel}\" text:bullet-char=\"\">{props}</text:list-level-style-bullet>"),
    }
}

/// ODF format, prefix and suffix for a `buAutoNum`.
fn numeracion(t: &str) -> (&'static str, &'static str, &'static str) {
    let f = if t.starts_with("alphaLc") {
        "a"
    } else if t.starts_with("alphaUc") {
        "A"
    } else if t.starts_with("romanLc") {
        "i"
    } else if t.starts_with("romanUc") {
        "I"
    } else {
        "1"
    };
    let (pre, suf) = if t.ends_with("ParenBoth") {
        ("(", ")")
    } else if t.ends_with("ParenR") {
        ("", ")")
    } else if t.ends_with("Plain") {
        ("", "")
    } else if t.ends_with("Minus") {
        ("", "-")
    } else {
        ("", ".")
    };
    (f, pre, suf)
}

/// Box with rotation: `svg:x`... or `draw:transform`.
fn sitio(c: &Caja) -> String {
    let mut s = format!(" svg:width=\"{}\" svg:height=\"{}\"", cm(c.w.max(0)), cm(c.h.max(0)));
    if c.rot.abs() < 0.01 || (c.rot - 360.).abs() < 0.01 {
        let _ = write!(s, " svg:x=\"{}\" svg:y=\"{}\"", cm(c.x), cm(c.y));
    } else {
        let a = -c.rot.to_radians();
        let (sn, co) = a.sin_cos();
        let (cx, cy) = (c.x as f64 + c.w as f64 / 2., c.y as f64 + c.h as f64 / 2.);
        let (hx, hy) = (-c.w as f64 / 2., -c.h as f64 / 2.);
        let (tx, ty) = (cx + hx * co + hy * sn, cy - hx * sn + hy * co);
        let _ = write!(s, " draw:transform=\"rotate ({a}) translate ({} {})\"", cm(tx.round() as Emu), cm(ty.round() as Emu));
    }
    s
}

fn clase_odf(c: Clase) -> &'static str {
    match c {
        Clase::Titulo | Clase::TituloCentrado => "title",
        Clase::Subtitulo => "subtitle",
        Clase::Cuerpo | Clase::Objeto => "outline",
        Clase::Notas => "notes",
        Clase::Fecha => "date-time",
        Clase::Pie => "footer",
        Clase::Numero => "page-number",
        Clase::Encabezado => "header",
        Clase::MiniDiapo => "page",
        Clase::Imagen => "graphic",
        Clase::Grafico => "chart",
        Clase::Tabla => "table",
    }
}

fn estilo_pres(c: Clase, ctx: &Ctx) -> String {
    let n = nombre_patron(ctx.patron);
    match c {
        Clase::Titulo | Clase::TituloCentrado => format!("{n}-title"),
        Clase::Subtitulo => format!("{n}-subtitle"),
        Clase::Notas => format!("{n}-notes"),
        Clase::Fecha | Clase::Pie | Clase::Numero | Clase::Encabezado => format!("{n}-backgroundobjects"),
        _ => format!("{n}-outline1"),
    }
}

fn forma(o: &mut String, f: &Forma, ctx: &mut Ctx) {
    let capa = match super::extras::get(&f.extras, "layer") {
        _ if ctx.en_patron => " draw:layer=\"backgroundobjects\"".to_string(),
        Some(l) => format!(" draw:layer=\"{}\"", esc(l)),
        None => " draw:layer=\"layout\"".to_string(),
    };
    let mut nombre = if f.nombre.is_empty() { String::new() } else { format!(" draw:name=\"{}\"", esc(&f.nombre)) };
    if let Some(k) = f.id.filter(|k| ctx.vivos.contains(k)) {
        let _ = write!(nombre, " draw:id=\"{}\"", ctx.id_odf(k));
    }
    let descr = f.descripcion.as_ref().map(|d| format!("<svg:desc>{}</svg:desc>", esc(d))).unwrap_or_default();
    // Graphic properties.
    let mut g = String::new();
    if let Some(r) = &f.relleno {
        g += &relleno_atrs(r, ctx);
    }
    if let Some(l) = &f.linea {
        g += &linea_atrs(l, ctx);
    }
    if let Some(m) = f.marcador {
        let pres = estilo_pres(m.clase, ctx);
        let t = f.texto.clone().unwrap_or_default();
        g += &cuerpo_atrs(&Cuerpo { ajuste: t.ajuste, ..t.clone() }, true);
        let est = if g.is_empty() { pres } else { ctx.auto.poner("presentation", "pr", format!(" style:parent-style-name=\"{pres}\"><style:graphic-properties{g}/>")) };
        let marc = if f.vacio { " presentation:placeholder=\"true\"" } else { "" };
        let _ = write!(o, "<draw:frame{nombre} presentation:style-name=\"{est}\"{capa}{} presentation:class=\"{}\"{marc} presentation:user-transformed=\"true\">", sitio(&f.caja), clase_odf(m.clase));
        // Images and tables inside a placeholder.
        match &f.tipo {
            Tipo::Imagen { medio, .. } => {
                let h = ctx.medios.get(*medio).cloned().unwrap_or_default();
                let _ = write!(o, "<draw:image xlink:href=\"{h}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"><text:p/></draw:image>");
            }
            Tipo::Tabla(t) => tabla(o, t, ctx),
            _ => {
                o.push_str("<draw:text-box>");
                if !f.vacio {
                    let cuerpo = matches!(m.clase, Clase::Cuerpo | Clase::Objeto);
                    let nivel = |k: usize| -> Option<Parrafo> {
                        let pat = ctx.p.patrones.get(ctx.patron)?;
                        match m.clase {
                            Clase::Cuerpo | Clase::Objeto => pat.cuerpo.get(k).cloned(),
                            Clase::Subtitulo if k == 0 => Some(pat.subtitulo.clone()),
                            _ => None,
                        }
                    };
                    let niveles: Vec<Option<Parrafo>> = (0..9).map(nivel).collect();
                    parrafos(o, &t.parrafos, ctx, cuerpo, &niveles);
                }
                o.push_str("</draw:text-box>");
            }
        }
        let _ = write!(o, "{descr}</draw:frame>");
        return;
    }
    match &f.tipo {
        Tipo::Grupo(v) => {
            let _ = write!(o, "<draw:g{nombre}>");
            for h in v {
                forma(o, h, ctx);
            }
            o.push_str("</draw:g>");
        }
        Tipo::Imagen { medio, recorte } => {
            if recorte.iter().any(|v| *v != 0.) {
                if let Some((w, h)) = ctx.tamanos.get(medio) {
                    let v = |i: usize, d: Emu| cm((recorte[i] * d as f64).round() as Emu);
                    let _ = write!(g, " fo:clip=\"rect({}, {}, {}, {})\"", v(1, *h), v(2, *w), v(3, *h), v(0, *w));
                }
            }
            if f.caja.fh || f.caja.fv {
                let _ = write!(g, " style:mirror=\"{}\"", match (f.caja.fh, f.caja.fv) {
                    (true, true) => "horizontal vertical",
                    (true, false) => "horizontal",
                    _ => "vertical",
                });
            }
            if f.relleno.is_none() {
                g += " draw:fill=\"none\"";
            }
            if f.linea.is_none() {
                g += " draw:stroke=\"none\"";
            }
            let est = ctx.auto.poner("graphic", "gr", format!(" style:parent-style-name=\"standard\"><style:graphic-properties{g}/>"));
            let h = ctx.medios.get(*medio).cloned().unwrap_or_default();
            let _ = write!(o, "<draw:frame{nombre} draw:style-name=\"{est}\"{capa}{}><draw:image xlink:href=\"{h}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"><text:p/></draw:image>{descr}</draw:frame>", sitio(&f.caja));
        }
        Tipo::Tabla(t) => {
            let est = ctx.auto.poner("graphic", "gr", " style:parent-style-name=\"standard\"><style:graphic-properties draw:fill=\"none\" draw:stroke=\"none\"/>".into());
            let _ = write!(o, "<draw:frame{nombre} draw:style-name=\"{est}\"{capa}{}>", sitio(&Caja { rot: 0., ..f.caja }));
            tabla(o, t, ctx);
            let _ = write!(o, "{descr}</draw:frame>");
        }
        Tipo::Conector(prst) => {
            if f.linea.is_none() {
                g += " draw:stroke=\"solid\" svg:stroke-color=\"#000000\"";
            }
            if f.relleno.is_none() {
                g += " draw:fill=\"none\"";
            }
            let est = ctx.auto.poner("graphic", "gr", format!(" style:parent-style-name=\"standard\"><style:graphic-properties{g}/>"));
            let ((x1, y1), (x2, y2)) = f.caja.extremos();
            let p = |v: f64| cm(v.round() as Emu);
            let pegado = f.enlace.is_some_and(|e| [e.ini, e.fin].iter().flatten().any(|x| ctx.vivos.contains(&x.0)));
            let medida = super::extras::get(&f.extras, "measure").is_some();
            let (etiqueta, tipo) = match prst.as_str() {
                _ if medida => ("draw:measure", ""),
                "line" if !pegado => ("draw:line", ""),
                "line" => ("draw:connector", " draw:type=\"line\""),
                "straightConnector1" => ("draw:connector", " draw:type=\"line\""),
                p if p.starts_with("curved") => ("draw:connector", " draw:type=\"curve\""),
                _ => ("draw:connector", " draw:type=\"standard\""),
            };
            let mut refs = String::new();
            if let Some(e) = &f.enlace {
                for (k, l) in [("start", e.ini), ("end", e.fin)] {
                    if let Some((id, idx)) = l.filter(|x| ctx.vivos.contains(&x.0)) {
                        let _ = write!(refs, " draw:{k}-shape=\"{}\"", ctx.id_odf(id));
                        if let Some(g) = punto_odf(idx) {
                            let _ = write!(refs, " draw:{k}-glue-point=\"{g}\"");
                        }
                    }
                }
            }
            let _ = write!(o, "<{etiqueta}{nombre} draw:style-name=\"{est}\"{capa}{tipo}{refs} svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\">", p(x1), p(y1), p(x2), p(y2));
            match &f.texto {
                Some(t) if !medida => parrafos(o, &t.parrafos, ctx, false, &[]),
                _ => o.push_str("<text:p/>"),
            }
            let _ = write!(o, "{descr}</{etiqueta}>");
        }
        Tipo::Caminos(v) if ctx.dibujo && v.len() == 1 && !v[0].cmds.is_empty() => {
            let c = &v[0];
            let t = f.texto.clone().unwrap_or_default();
            if !c.relleno {
                // Path without fill (open line): not even the shape's colour fills it.
                g = " draw:fill=\"none\"".into();
                if let Some(l) = &f.linea {
                    g += &linea_atrs(l, ctx);
                }
            } else if f.relleno.is_none() {
                g += " draw:fill=\"none\"";
            }
            if f.linea.is_none() {
                g += " draw:stroke=\"none\"";
            }
            g += &cuerpo_atrs(&t, false);
            let est = ctx.auto.poner("graphic", "gr", format!(" style:parent-style-name=\"standard\"><style:graphic-properties{g}/>"));
            let (etiqueta, forma_xml) = camino_dibujo(c, &f.caja);
            let _ = write!(o, "<{etiqueta}{nombre} draw:style-name=\"{est}\"{capa}{}{forma_xml}>", sitio(&f.caja));
            parrafos(o, &t.parrafos, ctx, false, &[]);
            let _ = write!(o, "{descr}</{etiqueta}>");
        }
        _ => {
            let t = f.texto.clone().unwrap_or_default();
            let caja_texto = f.relleno.as_ref().is_none_or(|r| *r == Relleno::Nada) && f.linea.as_ref().is_none_or(|l| l.color.is_none()) && matches!(&f.tipo, Tipo::Geom { prst, .. } if prst == "rect") && f.caja.rot == 0. && f.texto.is_some();
            if f.relleno.is_none() {
                g += " draw:fill=\"none\"";
            }
            if f.linea.is_none() {
                g += " draw:stroke=\"none\"";
            }
            g += &cuerpo_atrs(&t, caja_texto);
            let pp = if t.vertical { "<style:paragraph-properties style:writing-mode=\"tb-rl\"/>" } else { "" };
            let est = ctx.auto.poner("graphic", "gr", format!(" style:parent-style-name=\"standard\"><style:graphic-properties draw:textarea-horizontal-align=\"justify\"{g}/>{pp}"));
            if caja_texto {
                let _ = write!(o, "<draw:frame{nombre} draw:style-name=\"{est}\"{capa}{}><draw:text-box>", sitio(&f.caja));
                parrafos(o, &t.parrafos, ctx, false, &[]);
                let _ = write!(o, "</draw:text-box>{descr}</draw:frame>");
                return;
            }
            let _ = write!(o, "<draw:custom-shape{nombre} draw:style-name=\"{est}\"{capa}{}>", sitio(&f.caja));
            parrafos(o, &t.parrafos, ctx, false, &[]);
            o.push_str(&geometria_odf(f));
            let _ = write!(o, "{descr}</draw:custom-shape>");
        }
    }
}

/// A single-piece path as `draw:polyline`, `draw:polygon` or `draw:path`: what Draw
/// shows as an editable polyline or curve, not as a custom shape. Returns the element name
/// and its geometry attributes (in hundredths of a millimetre, with flips applied).
fn camino_dibujo(c: &Camino, caja: &Caja) -> (&'static str, String) {
    let (w, h) = ((caja.w as f64 / 360.).round().max(1.), (caja.h as f64 / 360.).round().max(1.));
    let (sx, sy) = (w / c.w.max(1e-6), h / c.h.max(1e-6));
    let t = |x: f64, y: f64| {
        let (x, y) = (x * sx, y * sy);
        ((if caja.fh { w - x } else { x }).round(), (if caja.fv { h - y } else { y }).round())
    };
    let vista = format!(" svg:viewBox=\"0 0 {w} {h}\"");
    let n = c.cmds.len();
    let cerrado = matches!(c.cmds.last(), Some(Cmd::Z));
    let simple = n >= 2 && matches!(c.cmds[0], Cmd::M(..)) && c.cmds[1..].iter().enumerate().all(|(i, m)| matches!(m, Cmd::L(..)) || (matches!(m, Cmd::Z) && i == n - 2));
    if simple {
        let pts: Vec<String> = c.cmds.iter().filter_map(|m| if let Cmd::M(x, y) | Cmd::L(x, y) = m { let (x, y) = t(*x, *y); Some(format!("{x},{y}")) } else { None }).take(50_000).collect();
        return (if cerrado { "draw:polygon" } else { "draw:polyline" }, format!("{vista} draw:points=\"{}\"", pts.join(" ")));
    }
    let mut d = String::new();
    let mut act = (0., 0.);
    let mut ini = (0., 0.);
    for m in c.cmds.iter().take(100_000) {
        match m {
            Cmd::M(x, y) => {
                act = (*x, *y);
                ini = act;
                let (x, y) = t(*x, *y);
                let _ = write!(d, "M{x} {y} ");
            }
            Cmd::L(x, y) => {
                act = (*x, *y);
                let (x, y) = t(*x, *y);
                let _ = write!(d, "L{x} {y} ");
            }
            Cmd::C(p) => {
                act = (p[4], p[5]);
                let (a, b, e) = (t(p[0], p[1]), t(p[2], p[3]), t(p[4], p[5]));
                let _ = write!(d, "C{} {} {} {} {} {} ", a.0, a.1, b.0, b.1, e.0, e.1);
            }
            Cmd::Q(p) => {
                // Quadratic curve as a cubic one: the control points go at two thirds.
                let (p0, q1, q2) = (act, (p[0], p[1]), (p[2], p[3]));
                let c1 = (p0.0 + 2. / 3. * (q1.0 - p0.0), p0.1 + 2. / 3. * (q1.1 - p0.1));
                let c2 = (q2.0 + 2. / 3. * (q1.0 - q2.0), q2.1 + 2. / 3. * (q1.1 - q2.1));
                act = q2;
                let (a, b, e) = (t(c1.0, c1.1), t(c2.0, c2.1), t(q2.0, q2.1));
                let _ = write!(d, "C{} {} {} {} {} {} ", a.0, a.1, b.0, b.1, e.0, e.1);
            }
            Cmd::Z => {
                act = ini;
                d += "Z ";
            }
        }
    }
    ("draw:path", format!("{vista} svg:d=\"{}\"", d.trim_end()))
}

/// `draw:enhanced-geometry` with an explicit path, so LibreOffice does not depend on its own shapes.
fn geometria_odf(f: &Forma) -> String {
    let espejo = format!(" draw:mirror-horizontal=\"{}\" draw:mirror-vertical=\"{}\"", f.caja.fh, f.caja.fv);
    // Hundredths of a millimetre.
    let (w, h) = ((f.caja.w as f64 / 360.).max(1.), (f.caja.h as f64 / 360.).max(1.));
    match &f.tipo {
        Tipo::Caminos(v) if !v.is_empty() => {
            let (bw, bh) = (v[0].w.max(1e-6), v[0].h.max(1e-6));
            let ruta: Vec<String> = v.iter().map(|c| geometria::ruta_odf(c, w / c.w.max(1e-6), h / c.h.max(1e-6))).collect();
            let _ = (bw, bh);
            format!("<draw:enhanced-geometry svg:viewBox=\"0 0 {} {}\" draw:type=\"non-primitive\"{espejo} draw:enhanced-path=\"{}\"/>", w.round(), h.round(), ruta.join(" "))
        }
        Tipo::Geom { prst, aj } => {
            // With adjust values, LibreOffice's type would read them in its own units: better the OOXML one.
            let tipo = match geometria::nativa_de(prst).filter(|_| aj.is_empty()) {
                Some(n) => n.to_string(),
                None => format!("ooxml-{prst}"),
            };
            let busca = |k: &str| aj.iter().find(|a| a.0 == k).map(|a| a.1 as f32);
            let trazados = dibujo::geometria::prefijada(prst, &busca, w as f32, h as f32).or_else(|| dibujo::geometria::prefijada("rect", &|_| None, w as f32, h as f32)).unwrap_or_default();
            let mut ruta = String::new();
            for t in &trazados {
                for (pts, cerrado) in &t.contornos {
                    for (i, p) in pts.iter().enumerate().take(20_000) {
                        let _ = write!(ruta, "{} {} {} ", if i == 0 { "M" } else { "L" }, p.0.round(), p.1.round());
                    }
                    if *cerrado {
                        ruta += "Z ";
                    }
                }
                if !t.relleno {
                    ruta += "F ";
                }
                if !t.linea {
                    ruta += "S ";
                }
                ruta += "N ";
            }
            let mods = if aj.is_empty() { String::new() } else { format!(" draw:modifiers=\"{}\"", aj.iter().map(|a| a.1.to_string()).collect::<Vec<_>>().join(" ")) };
            format!("<draw:enhanced-geometry svg:viewBox=\"0 0 {} {}\" draw:type=\"{}\"{mods}{espejo} draw:enhanced-path=\"{}\"/>", w.round(), h.round(), esc(&tipo), ruta.trim_end())
        }
        _ => format!("<draw:enhanced-geometry svg:viewBox=\"0 0 21600 21600\" draw:type=\"rectangle\"{espejo} draw:enhanced-path=\"M 0 0 L 21600 0 21600 21600 0 21600 Z N\"/>"),
    }
}

fn tabla(o: &mut String, t: &Tabla, ctx: &mut Ctx) {
    let _ = write!(o, "<table:table{}{}>", if t.primera_fila { " table:use-first-row-styles=\"true\"" } else { "" }, if t.bandas { " table:use-banding-rows-styles=\"true\"" } else { "" });
    for c in &t.cols {
        let n = ctx.auto.poner("table-column", "co", format!("><style:table-column-properties style:column-width=\"{}\" style:use-optimal-column-width=\"false\"/>", cm(*c)));
        let _ = write!(o, "<table:table-column table:style-name=\"{n}\"/>");
    }
    for (alto, celdas) in &t.filas {
        let n = ctx.auto.poner("table-row", "ro", format!("><style:table-row-properties style:row-height=\"{}\" style:use-optimal-row-height=\"false\"/>", cm(*alto)));
        let _ = write!(o, "<table:table-row table:style-name=\"{n}\">");
        for k in 0..t.cols.len() {
            let ce = celdas.get(k).cloned().unwrap_or(Celda { cols: 1, filas: 1, ..Default::default() });
            if ce.tapada {
                o.push_str("<table:covered-table-cell/>");
                continue;
            }
            let mut g = String::new();
            if let Some(r) = &ce.relleno {
                g += &relleno_atrs(r, ctx);
            }
            if let Some(a) = ce.cuerpo.anclaje {
                g += match a {
                    Anclaje::Arriba => " draw:textarea-vertical-align=\"top\"",
                    Anclaje::Medio => " draw:textarea-vertical-align=\"middle\"",
                    Anclaje::Abajo => " draw:textarea-vertical-align=\"bottom\"",
                };
            }
            if let Some([l, tt, r, b]) = ce.cuerpo.margenes {
                let _ = write!(g, " fo:padding-left=\"{}\" fo:padding-top=\"{}\" fo:padding-right=\"{}\" fo:padding-bottom=\"{}\"", cm(l), cm(tt), cm(r), cm(b));
            }
            let mut bordes = String::new();
            for (i, k) in ["left", "right", "top", "bottom"].iter().enumerate() {
                if let Some(l) = &ce.bordes[i] {
                    let v = match &l.color {
                        Some(c) => format!("{} solid {}", pt(l.ancho as f32 / PT as f32), hex(c.rgb)),
                        None => "none".into(),
                    };
                    let _ = write!(bordes, " fo:border-{k}=\"{v}\"");
                }
            }
            let mut cuerpo = String::new();
            if !g.is_empty() {
                let _ = write!(cuerpo, "<style:graphic-properties{g}/>");
            }
            if !bordes.is_empty() {
                let _ = write!(cuerpo, "<style:paragraph-properties{bordes}/>");
            }
            let est = if cuerpo.is_empty() { String::new() } else { format!(" table:style-name=\"{}\"", ctx.auto.poner("table-cell", "ce", format!(">{cuerpo}"))) };
            let mut span = String::new();
            if ce.cols > 1 {
                let _ = write!(span, " table:number-columns-spanned=\"{}\"", ce.cols);
            }
            if ce.filas > 1 {
                let _ = write!(span, " table:number-rows-spanned=\"{}\"", ce.filas);
            }
            let _ = write!(o, "<table:table-cell{est}{span}>");
            parrafos(o, &ce.cuerpo.parrafos, ctx, false, &[]);
            o.push_str("</table:table-cell>");
        }
        o.push_str("</table:table-row>");
    }
    o.push_str("</table:table>");
}

/// Paragraphs; in a body placeholder they go inside nested lists that give the level.
fn parrafos(o: &mut String, v: &[Parrafo], ctx: &mut Ctx, cuerpo: bool, niveles: &[Option<Parrafo>]) {
    if v.is_empty() {
        o.push_str("<text:p/>");
        return;
    }
    for p in v {
        let base = niveles.get(p.nivel as usize).cloned().flatten();
        let vineta = p.vineta.clone().or_else(|| base.as_ref().and_then(|b| b.vineta.clone()));
        let en_lista = if cuerpo { !matches!(vineta, Some(Vineta::Nada)) || p.nivel > 0 } else { matches!(vineta, Some(Vineta::Car { .. } | Vineta::Num { .. })) };
        // Own list style if the bullet or its margins are not the master's.
        // LibreOffice does not inherit the list from the presentation style properly: each list carries its own.
        let propio = en_lista;
        let lista = if propio {
            let mut niv = String::new();
            for k in 0..=(p.nivel as usize) {
                let b = niveles.get(k).cloned().flatten().unwrap_or_default();
                let n = if k == p.nivel as usize { Parrafo { marg_izq: p.marg_izq.or(b.marg_izq), sangria: p.sangria.or(b.sangria), fin: Letra { color: None, ..Default::default() }, ..Default::default() } } else { b.clone() };
                let vk = if k == p.nivel as usize { vineta.clone() } else { b.vineta.clone() };
                niv += &nivel_lista(k, &n, vk.as_ref().filter(|v| **v != Vineta::Nada), ctx);
            }
            Some(ctx.auto.poner("list", "L", niv))
        } else {
            None
        };
        let pp = parrafo_atrs(p, !en_lista);
        let tp = letra_atrs(&p.fin, ctx);
        let mut cuerpo_estilo = String::new();
        if !pp.is_empty() {
            let _ = write!(cuerpo_estilo, "<style:paragraph-properties{pp}/>");
        }
        if !tp.is_empty() {
            let _ = write!(cuerpo_estilo, "<style:text-properties{tp}/>");
        }
        let pe = if cuerpo_estilo.is_empty() { String::new() } else { format!(" text:style-name=\"{}\"", ctx.auto.poner("paragraph", "P", format!(">{cuerpo_estilo}"))) };
        let mut texto = String::new();
        tramos(&mut texto, &p.tramos, ctx);
        let par = format!("<text:p{pe}>{texto}</text:p>");
        if !en_lista {
            o.push_str(&par);
            continue;
        }
        let profundo = p.nivel as usize;
        let ls = lista.map(|l| format!(" text:style-name=\"{l}\"")).unwrap_or_default();
        let _ = write!(o, "<text:list{ls}>");
        for _ in 0..profundo {
            o.push_str("<text:list-item><text:list>");
        }
        let item = if matches!(vineta, Some(Vineta::Nada)) { "text:list-header" } else { "text:list-item" };
        let inicio = match &vineta {
            Some(Vineta::Num { inicio, .. }) if *inicio > 1 && p.vineta.is_some() => format!(" text:start-value=\"{inicio}\""),
            _ => String::new(),
        };
        let _ = write!(o, "<{item}{}>{par}</{item}>", if item == "text:list-item" { inicio.as_str() } else { "" });
        for _ in 0..profundo {
            o.push_str("</text:list></text:list-item>");
        }
        o.push_str("</text:list>");
    }
}

fn tramos(o: &mut String, v: &[Tramo], ctx: &mut Ctx) {
    let mut inicio = true;
    for t in v {
        let (l, contenido) = match t {
            Tramo::Texto(s, l) => (l, texto_odf(s, &mut inicio)),
            Tramo::Salto(l) => {
                inicio = true;
                (l, "<text:line-break/>".to_string())
            }
            Tramo::Campo(c, s, l) => {
                inicio = false;
                let x = match c {
                    Campo::Numero => format!("<text:page-number text:select-page=\"current\">{}</text:page-number>", esc(s)),
                    Campo::Fecha => format!("<text:date>{}</text:date>", esc(s)),
                    Campo::Hora => format!("<text:time>{}</text:time>", esc(s)),
                };
                (l, x)
            }
        };
        let tp = letra_atrs(&Letra { enlace: None, ..l.clone() }, ctx);
        let mut x = if tp.is_empty() { contenido } else { format!("<text:span text:style-name=\"{}\">{contenido}</text:span>", ctx.auto.poner("text", "T", format!("><style:text-properties{tp}/>"))) };
        if let Some(e) = l.enlace.as_ref().filter(|e| ooxml::enlace_seguro(e)) {
            x = format!("<text:a xlink:type=\"simple\" xlink:href=\"{}\">{x}</text:a>", esc(e));
        }
        o.push_str(&x);
    }
}

/// Text with the consecutive spaces, tabs and line breaks that ODF requires to be written separately.
fn texto_odf(s: &str, inicio: &mut bool) -> String {
    let mut o = String::with_capacity(s.len());
    let mut espacios = 0usize;
    let soltar = |o: &mut String, n: &mut usize, inicio: &mut bool| {
        if *n == 0 {
            return;
        }
        // A single space is kept as is except at the start; the rest, with `text:s`.
        if *inicio {
            let _ = write!(o, "<text:s{}/>", if *n > 1 { format!(" text:c=\"{n}\"") } else { String::new() });
        } else {
            o.push(' ');
            if *n > 1 {
                let _ = write!(o, "<text:s{}/>", if *n > 2 { format!(" text:c=\"{}\"", *n - 1) } else { String::new() });
            }
        }
        *n = 0;
    };
    for c in s.chars() {
        match c {
            ' ' => espacios += 1,
            '\t' => {
                soltar(&mut o, &mut espacios, inicio);
                o.push_str("<text:tab/>");
                *inicio = false;
            }
            '\n' | '\r' | '\u{b}' => {
                soltar(&mut o, &mut espacios, inicio);
                o.push_str("<text:line-break/>");
                *inicio = true;
            }
            c => {
                soltar(&mut o, &mut espacios, inicio);
                o.push_str(&esc(&c.to_string()));
                *inicio = false;
            }
        }
    }
    soltar(&mut o, &mut espacios, inicio);
    o
}
