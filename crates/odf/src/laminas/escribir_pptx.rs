//! Model to PPTX.
use super::dom::Xml;
use super::modelo::*;
use super::Zip;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument.presentationml";
const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Layouts created for each master, in this order.
const DISENOS: [(&str, &str); 4] = [("title", "Diapositiva de título"), ("obj", "Título y contenido"), ("titleOnly", "Solo el título"), ("blank", "En blanco")];

/// Relationships of a part being written.
#[derive(Default)]
struct Rels(Vec<(String, String, bool)>);
impl Rels {
    fn poner(&mut self, tipo: &str, destino: &str, externa: bool) -> String {
        if let Some(i) = self.0.iter().position(|r| r.0 == tipo && r.1 == destino) {
            return format!("rId{}", i + 1);
        }
        self.0.push((tipo.into(), destino.into(), externa));
        format!("rId{}", self.0.len())
    }
    fn xml(&self) -> String {
        let mut o = format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        for (i, (t, d, e)) in self.0.iter().enumerate() {
            let tipo = if t.starts_with("http") { t.clone() } else { format!("{REL}/{t}") };
            let _ = write!(o, "<Relationship Id=\"rId{}\" Type=\"{tipo}\" Target=\"{}\"{}/>", i + 1, super::dom::esc(d), if *e { " TargetMode=\"External\"" } else { "" });
        }
        o + "</Relationships>"
    }
}

struct Salida {
    w: zip::ZipWriter<Cursor<Vec<u8>>>,
    tipos: Vec<(String, String)>,
}
impl Salida {
    fn parte(&mut self, n: &str, tipo: Option<&str>, b: &str) -> Result<(), String> {
        let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(3));
        self.w.start_file(n, op).map_err(|e| e.to_string())?;
        self.w.write_all(b.as_bytes()).map_err(|e| e.to_string())?;
        if let Some(t) = tipo {
            self.tipos.push((format!("/{n}"), t.into()));
        }
        Ok(())
    }
}

pub fn escribir(p: &Pres, z: &mut Zip) -> Result<Vec<u8>, String> {
    let mut s = Salida { w: zip::ZipWriter::new(Cursor::new(Vec::with_capacity(1 << 20))), tipos: vec![] };
    let mut pres_rels = Rels::default();
    let n_pat = p.patrones.len().max(1);
    // Images: copied without decompressing.
    let mut medios = vec![];
    let mut exts = std::collections::BTreeSet::new();
    for (i, m) in p.medios.iter().enumerate() {
        let destino = format!("ppt/media/imagen{}.{}", i + 1, m.ext);
        if z.copiar(&m.origen, &destino, &mut s.w) {
            exts.insert(m.ext.clone());
        }
        medios.push(format!("../media/imagen{}.{}", i + 1, m.ext));
    }
    let mut ids_patron = String::new();
    let mut id_diseno = 2_147_483_648u64 + n_pat as u64 * 20;
    for (i, pat) in p.patrones.iter().enumerate() {
        let k = i + 1;
        let mut rels = Rels::default();
        let mut lista = String::new();
        for (j, (tipo, nombre)) in DISENOS.iter().enumerate() {
            let n = i * DISENOS.len() + j + 1;
            let r = rels.poner("slideLayout", &format!("../slideLayouts/slideLayout{n}.xml"), false);
            id_diseno += 1;
            let _ = write!(lista, "<p:sldLayoutId id=\"{id_diseno}\" r:id=\"{r}\"/>");
            let mut lr = Rels::default();
            lr.poner("slideMaster", &format!("../slideMasters/slideMaster{k}.xml"), false);
            s.parte(&format!("ppt/slideLayouts/slideLayout{n}.xml"), Some(&format!("{CT}.slideLayout+xml")), &diseno(pat, tipo, nombre, p))?;
            s.parte(&format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"), None, &lr.xml())?;
        }
        rels.poner("theme", &format!("../theme/theme{k}.xml"), false);
        let mut ctx = Ctx::nuevo(rels, &medios);
        let x = patron(pat, &lista, &mut ctx, p);
        s.parte(&format!("ppt/slideMasters/slideMaster{k}.xml"), Some(&format!("{CT}.slideMaster+xml")), &x)?;
        s.parte(&format!("ppt/slideMasters/_rels/slideMaster{k}.xml.rels"), None, &ctx.rels.xml())?;
        s.parte(&format!("ppt/theme/theme{k}.xml"), Some("application/vnd.openxmlformats-officedocument.theme+xml"), &tema(pat))?;
        let r = pres_rels.poner("slideMaster", &format!("slideMasters/slideMaster{k}.xml"), false);
        let _ = write!(ids_patron, "<p:sldMasterId id=\"{}\" r:id=\"{r}\"/>", 2_147_483_648u64 + i as u64 * 20);
    }
    let con_notas = p.laminas.iter().any(|l| !l.notas.is_empty());
    let mut ids_notas = String::new();
    if con_notas {
        let k = n_pat + 1;
        s.parte("ppt/notesMasters/notesMaster1.xml", Some(&format!("{CT}.notesMaster+xml")), &patron_notas(p))?;
        let mut r = Rels::default();
        r.poner("theme", &format!("../theme/theme{k}.xml"), false);
        s.parte("ppt/notesMasters/_rels/notesMaster1.xml.rels", None, &r.xml())?;
        s.parte(&format!("ppt/theme/theme{k}.xml"), Some("application/vnd.openxmlformats-officedocument.theme+xml"), &tema(p.patrones.first().unwrap_or(&Patron::default())))?;
        let r = pres_rels.poner("notesMaster", "notesMasters/notesMaster1.xml", false);
        ids_notas = format!("<p:notesMasterIdLst><p:notesMasterId r:id=\"{r}\"/></p:notesMasterIdLst>");
    }
    let mut ids = String::new();
    let mut rids = vec![];
    for (i, l) in p.laminas.iter().enumerate() {
        let k = i + 1;
        let pat = l.patron.min(n_pat - 1);
        let d = disenar(l);
        let mut ctx = Ctx::nuevo(Rels::default(), &medios);
        ctx.rels.poner("slideLayout", &format!("../slideLayouts/slideLayout{}.xml", pat * DISENOS.len() + d + 1), false);
        if !l.notas.is_empty() {
            ctx.rels.poner("notesSlide", &format!("../notesSlides/notesSlide{k}.xml"), false);
            s.parte(&format!("ppt/notesSlides/notesSlide{k}.xml"), Some(&format!("{CT}.notesSlide+xml")), &notas(l, p))?;
            let mut r = Rels::default();
            r.poner("notesMaster", "../notesMasters/notesMaster1.xml", false);
            r.poner("slide", &format!("../slides/slide{k}.xml"), false);
            s.parte(&format!("ppt/notesSlides/_rels/notesSlide{k}.xml.rels"), None, &r.xml())?;
        }
        let x = lamina(l, d, &mut ctx, p);
        s.parte(&format!("ppt/slides/slide{k}.xml"), Some(&format!("{CT}.slide+xml")), &x)?;
        s.parte(&format!("ppt/slides/_rels/slide{k}.xml.rels"), None, &ctx.rels.xml())?;
        let r = pres_rels.poner("slide", &format!("slides/slide{k}.xml"), false);
        let _ = write!(ids, "<p:sldId id=\"{}\" r:id=\"{r}\"/>", 256 + i);
        rids.push(r);
    }
    pres_rels.poner("presProps", "presProps.xml", false);
    pres_rels.poner("tableStyles", "tableStyles.xml", false);
    let show_pr = super::show::pptx_show_pr(&p.show, p.laminas.len());
    s.parte("ppt/presProps.xml", Some(&format!("{CT}.presProps+xml")), &if show_pr.is_empty() { format!("{CAB}<p:presentationPr {NS}/>") } else { format!("{CAB}<p:presentationPr {NS}>{show_pr}</p:presentationPr>") })?;
    s.parte("ppt/tableStyles.xml", Some("application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"), &format!("{CAB}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\"/>"))?;
    let mut defecto = Xml::default();
    if let Some(pat) = p.patrones.first() {
        estilo_nivel(&mut defecto, "a:lvl1pPr", &pat.otro);
    }
    let x = format!(
        "{CAB}<p:presentation {NS} saveSubsetFonts=\"1\"><p:sldMasterIdLst>{ids_patron}</p:sldMasterIdLst>{ids_notas}<p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/>{}<p:defaultTextStyle>{}</p:defaultTextStyle></p:presentation>",
        p.ancho, p.alto, super::show::pptx_custom_shows(&p.show, &rids), defecto.0
    );
    s.parte("ppt/presentation.xml", Some(&format!("{CT}.presentation.main+xml")), &x)?;
    s.parte("ppt/_rels/presentation.xml.rels", None, &pres_rels.xml())?;
    let mut core = format!("{CAB}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">");
    if let Some(t) = &p.titulo {
        let _ = write!(core, "<dc:title>{}</dc:title>", super::dom::esc(t));
    }
    if let Some(a) = &p.autor {
        let _ = write!(core, "<dc:creator>{}</dc:creator>", super::dom::esc(a));
    }
    core += "</cp:coreProperties>";
    s.parte("docProps/core.xml", Some("application/vnd.openxmlformats-package.core-properties+xml"), &core)?;
    s.parte("docProps/app.xml", Some("application/vnd.openxmlformats-officedocument.extended-properties+xml"), &format!("{CAB}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Oficina</Application><Slides>{}</Slides></Properties>", p.laminas.len()))?;
    s.parte("_rels/.rels", None, &format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"ppt/presentation.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"{REL}/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"))?;
    let mut ct = format!("{CAB}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    for e in &exts {
        let _ = write!(ct, "<Default Extension=\"{e}\" ContentType=\"{}\"/>", tipo_imagen(e));
    }
    for (n, t) in &s.tipos {
        let _ = write!(ct, "<Override PartName=\"{n}\" ContentType=\"{t}\"/>");
    }
    ct += "</Types>";
    let op = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    s.w.start_file("[Content_Types].xml", op).map_err(|e| e.to_string())?;
    s.w.write_all(ct.as_bytes()).map_err(|e| e.to_string())?;
    Ok(s.w.finish().map_err(|e| e.to_string())?.into_inner())
}

pub fn tipo_imagen(e: &str) -> &'static str {
    match e {
        "png" => "image/png",
        "jpeg" | "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "wmf" => "image/x-wmf",
        "emf" => "image/x-emf",
        "webp" => "image/webp",
        _ => super::media::mime(e).unwrap_or("application/octet-stream"),
    }
}

struct Ctx<'m> {
    rels: Rels,
    medios: &'m [String],
    id: u32,
    /// Model id of the slide's shapes (`Forma::id`) to their id in the file.
    ids: HashMap<u32, u32>,
    usados: std::collections::HashSet<u32>,
}
impl Ctx<'_> {
    fn nuevo<'m>(rels: Rels, medios: &'m [String]) -> Ctx<'m> {
        Ctx { rels, medios, id: 1, ids: HashMap::new(), usados: Default::default() }
    }
    fn sig(&mut self) -> String {
        self.id += 1;
        self.id.to_string()
    }
    /// Reserves ids for the shapes that others point to, so a connector can name a
    /// shape that comes after it.
    fn reservar(&mut self, v: &[Forma]) {
        for f in v {
            if let Some(k) = f.id {
                if !self.ids.contains_key(&k) {
                    self.id += 1;
                    self.ids.insert(k, self.id);
                }
            }
            if let Tipo::Grupo(h) = &f.tipo {
                self.reservar(h);
            }
        }
    }
    /// Id of a shape: the one reserved for its model id (only once) or a new one.
    fn id_de(&mut self, f: &Forma) -> String {
        match f.id.and_then(|k| self.ids.get(&k).copied().filter(|_| self.usados.insert(k))) {
            Some(i) => i.to_string(),
            None => self.sig(),
        }
    }
    fn imagen(&mut self, m: usize) -> String {
        let d = self.medios.get(m).cloned().unwrap_or_default();
        self.rels.poner("image", &d, false)
    }
}

/// Layout that matches a slide according to its placeholders.
fn disenar(l: &Lamina) -> usize {
    let tiene = |c: &[Clase]| l.formas.iter().any(|f| f.marcador.is_some_and(|m| c.contains(&m.clase)));
    if tiene(&[Clase::Subtitulo]) {
        0
    } else if tiene(&[Clase::Cuerpo, Clase::Objeto, Clase::Imagen, Clase::Grafico, Clase::Tabla]) {
        1
    } else if tiene(&[Clase::Titulo, Clase::TituloCentrado]) {
        2
    } else {
        3
    }
}

fn arbol_ini(x: &mut Xml) {
    x.crudo("<p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>");
}

fn fondo(x: &mut Xml, f: &Relleno, ctx: &mut Ctx) {
    x.crudo("<p:bg><p:bgPr>");
    relleno(x, f, ctx);
    x.crudo("<a:effectLst/></p:bgPr></p:bg>");
}

fn patron(pat: &Patron, lista: &str, ctx: &mut Ctx, p: &Pres) -> String {
    let mut x = Xml(format!("{CAB}<p:sldMaster {NS}><p:cSld>"));
    fondo(&mut x, pat.fondo.as_ref().filter(|f| **f != Relleno::Nada).unwrap_or(&Relleno::Solido(Color::de(0xFFFFFF))), ctx);
    arbol_ini(&mut x);
    // PowerPoint needs a title and a body in the master.
    let mut formas = pat.formas.clone();
    let hay = |c: Clase, v: &[Forma]| v.iter().any(|f| f.marcador.is_some_and(|m| m.clase == c));
    if !hay(Clase::Titulo, &formas) {
        formas.push(marcador_nuevo(Clase::Titulo, sitio_defecto(Clase::Titulo, p)));
    }
    if !hay(Clase::Cuerpo, &formas) {
        formas.push(marcador_nuevo(Clase::Cuerpo, sitio_defecto(Clase::Cuerpo, p)));
    }
    let mut vistas = vec![];
    for f in &formas {
        // The subtitle and the notes have no place in the slide master.
        if let Some(m) = f.marcador {
            if matches!(m.clase, Clase::Subtitulo | Clase::Notas | Clase::MiniDiapo | Clase::Encabezado) || vistas.contains(&m.clase) {
                continue;
            }
            vistas.push(m.clase);
            let mut g = f.clone();
            g.vacio = true;
            if matches!(m.clase, Clase::Fecha | Clase::Pie | Clase::Numero) {
                g.vacio = false;
            }
            forma(&mut x, &g, ctx, Rol::Patron);
        } else {
            forma(&mut x, f, ctx, Rol::Normal);
        }
    }
    x.crudo("</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>");
    let _ = write!(x.0, "<p:sldLayoutIdLst>{lista}</p:sldLayoutIdLst><p:txStyles><p:titleStyle>");
    estilo_nivel(&mut x, "a:lvl1pPr", &pat.titulo);
    x.crudo("</p:titleStyle><p:bodyStyle>");
    for (i, n) in pat.cuerpo.iter().enumerate().take(9) {
        estilo_nivel(&mut x, &format!("a:lvl{}pPr", i + 1), n);
    }
    x.crudo("</p:bodyStyle><p:otherStyle>");
    estilo_nivel(&mut x, "a:lvl1pPr", &pat.otro);
    x.crudo("</p:otherStyle></p:txStyles></p:sldMaster>");
    x.0
}

fn sitio_defecto(c: Clase, p: &Pres) -> Caja {
    let (w, h) = (p.ancho, p.alto);
    match c {
        Clase::Titulo | Clase::TituloCentrado => Caja { x: w / 20, y: h / 25, w: w * 9 / 10, h: h / 6, ..Default::default() },
        Clase::Subtitulo => Caja { x: w / 10, y: h / 2, w: w * 8 / 10, h: h / 4, ..Default::default() },
        _ => Caja { x: w / 20, y: h / 4, w: w * 9 / 10, h: h * 2 / 3, ..Default::default() },
    }
}

fn marcador_nuevo(c: Clase, caja: Caja) -> Forma {
    let mut f = Forma::nueva(Tipo::Geom { prst: "rect".into(), aj: vec![] });
    f.marcador = Some(Marcador { clase: c, idx: None });
    f.caja = caja;
    f.vacio = true;
    f
}

fn diseno(pat: &Patron, tipo: &str, nombre: &str, p: &Pres) -> String {
    let mut x = Xml(format!("{CAB}<p:sldLayout {NS} type=\"{tipo}\" preserve=\"1\"><p:cSld name=\"{nombre}\">"));
    arbol_ini(&mut x);
    let mut ctx = Ctx::nuevo(Rels::default(), &[]);
    let del_patron = |c: Clase| pat.formas.iter().find(|f| f.marcador.is_some_and(|m| m.clase == c)).map(|f| f.caja);
    let titulo = del_patron(Clase::Titulo).unwrap_or_else(|| sitio_defecto(Clase::Titulo, p));
    match tipo {
        "title" => {
            // Title slide: title somewhat lower and centred subtitle, without bullets.
            let sub = pat.formas.iter().find(|f| f.marcador.is_some_and(|m| m.clase == Clase::Subtitulo)).map(|f| f.caja).unwrap_or_else(|| sitio_defecto(Clase::Subtitulo, p));
            let mut t = marcador_nuevo(Clase::TituloCentrado, Caja { y: (sub.y - titulo.h).max(0), ..titulo });
            t.vacio = true;
            forma(&mut x, &t, &mut ctx, Rol::Diseno);
            // No bullets and centred, unless the master says otherwise.
            x.crudo("<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Subtítulo\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"subTitle\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr>");
            xfrm(&mut x, &sub, "a:xfrm");
            x.crudo("</p:spPr><p:txBody><a:bodyPr/><a:lstStyle>");
            let mut n = pat.subtitulo.clone();
            if n.vineta.is_none() {
                n.vineta = Some(Vineta::Nada);
                n.marg_izq = Some(0);
                n.sangria = Some(0);
            }
            n.alin.get_or_insert(Alin::Centro);
            estilo_nivel(&mut x, "a:lvl1pPr", &n);
            x.crudo("</a:lstStyle><a:p><a:endParaRPr lang=\"es-ES\"/></a:p></p:txBody></p:sp>");
        }
        "obj" => {
            forma(&mut x, &marcador_nuevo(Clase::Titulo, titulo), &mut ctx, Rol::Diseno);
            let c = del_patron(Clase::Cuerpo).unwrap_or_else(|| sitio_defecto(Clase::Cuerpo, p));
            forma(&mut x, &marcador_nuevo(Clase::Cuerpo, c), &mut ctx, Rol::Diseno);
        }
        "titleOnly" => forma(&mut x, &marcador_nuevo(Clase::Titulo, titulo), &mut ctx, Rol::Diseno),
        _ => {}
    }
    x.crudo("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>");
    x.0
}

fn lamina(l: &Lamina, d: usize, ctx: &mut Ctx, p: &Pres) -> String {
    let mut x = Xml(format!("{CAB}<p:sld {NS}{}{}><p:cSld{}>", if l.oculta { " show=\"0\"" } else { "" }, if l.con_patron { "" } else { " showMasterSp=\"0\"" }, l.nombre.as_ref().map(|n| format!(" name=\"{}\"", super::dom::esc(n))).unwrap_or_default()));
    if let Some(f) = &l.fondo {
        fondo(&mut x, f, ctx);
    }
    arbol_ini(&mut x);
    ctx.reservar(&l.formas);
    let mut cuerpos = 0;
    for f in &l.formas {
        let mut f = f.clone();
        if let Some(m) = &mut f.marcador {
            if d == 0 && m.clase == Clase::Titulo {
                m.clase = Clase::TituloCentrado;
            }
            if d != 0 && m.clase == Clase::TituloCentrado {
                m.clase = Clase::Titulo;
            }
            if matches!(m.clase, Clase::Cuerpo | Clase::Objeto | Clase::Subtitulo) {
                cuerpos += 1;
                m.idx = Some(cuerpos);
            }
            // An empty picture or chart placeholder adds nothing outside PowerPoint.
            if f.vacio && matches!(m.clase, Clase::Imagen | Clase::Grafico | Clase::Tabla | Clase::Objeto) {
                continue;
            }
            if matches!(f.tipo, Tipo::Imagen { .. } | Tipo::Tabla(_)) {
                f.marcador = None;
            }
        }
        forma(&mut x, &f, ctx, Rol::Normal);
    }
    let _ = p;
    x.crudo("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>");
    if let Some(t) = &l.transicion {
        let spd = match t.dur_ms {
            Some(d) if d >= 1000 => " spd=\"slow\"",
            Some(d) if d >= 700 => " spd=\"med\"",
            Some(_) => " spd=\"fast\"",
            None => "",
        };
        let adv = t.auto_ms.map(|a| format!(" advTm=\"{a}\"")).unwrap_or_default();
        if t.nombre.is_empty() {
            let _ = write!(x.0, "<p:transition{spd}{adv}/>");
        } else {
            let atrs: String = t.atrs.iter().map(|(k, v)| format!(" {k}=\"{}\"", super::dom::esc(v))).collect();
            let _ = write!(x.0, "<p:transition{spd}{adv}><p:{}{atrs}/></p:transition>", t.nombre);
        }
    }
    x.0 += &super::animations::to_pptx(&l.animations, &ctx.ids);
    x.crudo("</p:sld>");
    x.0
}

fn patron_notas(p: &Pres) -> String {
    let mut x = Xml(format!("{CAB}<p:notesMaster {NS}><p:cSld>"));
    arbol_ini(&mut x);
    let mut ctx = Ctx::nuevo(Rels::default(), &[]);
    let (w, h) = (6_858_000, 9_144_000);
    let mini = |c: Clase, caja: Caja| {
        let mut f = marcador_nuevo(c, caja);
        f.vacio = true;
        f
    };
    let alto = (w as f64 * 0.8 * p.alto as f64 / p.ancho.max(1) as f64) as Emu;
    forma(&mut x, &mini(Clase::MiniDiapo, Caja { x: w / 10, y: h / 12, w: w * 8 / 10, h: alto, ..Default::default() }), &mut ctx, Rol::Patron);
    forma(&mut x, &mini(Clase::Notas, Caja { x: w / 10, y: h / 2, w: w * 8 / 10, h: h * 4 / 10, ..Default::default() }), &mut ctx, Rol::Patron);
    x.crudo("</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:notesStyle><a:lvl1pPr><a:defRPr sz=\"1200\"/></a:lvl1pPr></p:notesStyle></p:notesMaster>");
    x.0
}

fn notas(l: &Lamina, p: &Pres) -> String {
    let mut x = Xml(format!("{CAB}<p:notes {NS}><p:cSld>"));
    arbol_ini(&mut x);
    let mut ctx = Ctx::nuevo(Rels::default(), &[]);
    let mut m = marcador_nuevo(Clase::MiniDiapo, Caja::default());
    m.caja = Caja::default();
    forma(&mut x, &m, &mut ctx, Rol::Diseno);
    let mut n = marcador_nuevo(Clase::Notas, Caja::default());
    n.vacio = false;
    n.texto = Some(Cuerpo { parrafos: l.notas.clone(), ..Default::default() });
    forma(&mut x, &n, &mut ctx, Rol::Diseno);
    let _ = p;
    x.crudo("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>");
    x.0
}

#[derive(Clone, Copy, PartialEq)]
enum Rol {
    Normal,
    Patron,
    /// In layouts and notes: with no position of its own, it is inherited.
    Diseno,
}

fn ph(c: Clase, idx: Option<u32>) -> String {
    let (t, i) = match c {
        Clase::Titulo => ("title", None),
        Clase::TituloCentrado => ("ctrTitle", None),
        Clase::Subtitulo => ("subTitle", Some(idx.unwrap_or(1))),
        Clase::Cuerpo | Clase::Objeto => ("", Some(idx.unwrap_or(1))),
        Clase::Notas => ("body", Some(1)),
        Clase::Fecha => ("dt", Some(10)),
        Clase::Pie => ("ftr", Some(11)),
        Clase::Numero => ("sldNum", Some(12)),
        Clase::Encabezado => ("hdr", Some(13)),
        Clase::MiniDiapo => ("sldImg", None),
        Clase::Imagen => ("pic", Some(idx.unwrap_or(1))),
        Clase::Grafico => ("chart", Some(idx.unwrap_or(1))),
        Clase::Tabla => ("tbl", Some(idx.unwrap_or(1))),
    };
    let t = if t.is_empty() { String::new() } else { format!(" type=\"{t}\"") };
    let i = i.map(|i| format!(" idx=\"{i}\"")).unwrap_or_default();
    format!("<p:ph{t}{i}/>")
}

fn xfrm(x: &mut Xml, c: &Caja, etiqueta: &str) {
    let rot = ((c.rot % 360. + 360.) % 360. * 60_000.).round() as i64;
    let mut a = String::new();
    if rot != 0 && rot != 21_600_000 {
        let _ = write!(a, " rot=\"{rot}\"");
    }
    if c.fh {
        a += " flipH=\"1\"";
    }
    if c.fv {
        a += " flipV=\"1\"";
    }
    let _ = write!(x.0, "<{etiqueta}{a}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></{etiqueta}>", c.x, c.y, c.w.max(0), c.h.max(0));
}

fn srgb(x: &mut Xml, c: &Color) {
    if c.alfa < 1. {
        let _ = write!(x.0, "<a:srgbClr val=\"{:06X}\"><a:alpha val=\"{}\"/></a:srgbClr>", c.rgb & 0xFFFFFF, (c.alfa * 100_000.).round() as i64);
    } else {
        let _ = write!(x.0, "<a:srgbClr val=\"{:06X}\"/>", c.rgb & 0xFFFFFF);
    }
}

fn relleno(x: &mut Xml, f: &Relleno, ctx: &mut Ctx) {
    match f {
        Relleno::Nada => x.crudo("<a:noFill/>"),
        Relleno::Solido(c) => {
            x.crudo("<a:solidFill>");
            srgb(x, c);
            x.crudo("</a:solidFill>");
        }
        Relleno::Degradado(g) => {
            x.crudo("<a:gradFill rotWithShape=\"1\"><a:gsLst>");
            for (p, c) in &g.paradas {
                let _ = write!(x.0, "<a:gs pos=\"{}\">", (p.clamp(0., 1.) * 100_000.).round() as i64);
                srgb(x, c);
                x.crudo("</a:gs>");
            }
            x.crudo("</a:gsLst>");
            if g.radial {
                x.crudo("<a:path path=\"circle\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path>");
            } else {
                let _ = write!(x.0, "<a:lin ang=\"{}\" scaled=\"0\"/>", ((g.angulo as f64 % 360. + 360.) % 360. * 60_000.).round() as i64);
            }
            x.crudo("</a:gradFill>");
        }
        Relleno::Imagen { medio, mosaico } => {
            let r = ctx.imagen(*medio);
            let _ = write!(x.0, "<a:blipFill rotWithShape=\"1\"><a:blip r:embed=\"{r}\"/>{}</a:blipFill>", if *mosaico { "<a:tile tx=\"0\" ty=\"0\" sx=\"100000\" sy=\"100000\" flip=\"none\" algn=\"tl\"/>" } else { "<a:stretch><a:fillRect/></a:stretch>" });
        }
    }
}

fn linea(x: &mut Xml, l: &Linea, etiqueta: &str) {
    let Some(c) = &l.color else {
        let _ = write!(x.0, "<{etiqueta}><a:noFill/></{etiqueta}>");
        return;
    };
    let _ = write!(x.0, "<{etiqueta} w=\"{}\"><a:solidFill>", l.ancho.max(0));
    srgb(x, c);
    x.crudo("</a:solidFill>");
    let g = match l.guion {
        Guion::Solido => "",
        Guion::Punto => "sysDot",
        Guion::Raya => "dash",
        Guion::RayaPunto => "dashDot",
        Guion::RayaLarga => "lgDash",
    };
    if !g.is_empty() {
        let _ = write!(x.0, "<a:prstDash val=\"{g}\"/>");
    }
    for (k, p) in [("a:headEnd", l.ini), ("a:tailEnd", l.fin)] {
        if let Some(p) = p {
            let t = match p {
                Punta::Triangulo => "triangle",
                Punta::Flecha => "arrow",
                Punta::Sigilo => "stealth",
                Punta::Ovalo => "oval",
                Punta::Rombo => "diamond",
            };
            let _ = write!(x.0, "<{k} type=\"{t}\"/>");
        }
    }
    let _ = write!(x.0, "</{etiqueta}>");
}

fn geometria(x: &mut Xml, t: &Tipo) {
    match t {
        Tipo::Geom { prst, aj } => {
            let _ = write!(x.0, "<a:prstGeom prst=\"{}\"><a:avLst>", super::dom::esc(prst));
            for (n, v) in aj {
                let _ = write!(x.0, "<a:gd name=\"{}\" fmla=\"val {v}\"/>", super::dom::esc(n));
            }
            x.crudo("</a:avLst></a:prstGeom>");
        }
        Tipo::Conector(p) => {
            let _ = write!(x.0, "<a:prstGeom prst=\"{p}\"><a:avLst/></a:prstGeom>");
        }
        Tipo::Caminos(v) => {
            x.crudo("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"l\" t=\"t\" r=\"r\" b=\"b\"/><a:pathLst>");
            for c in v {
                let r = |v: f64| v.round() as i64;
                let _ = write!(x.0, "<a:path w=\"{}\" h=\"{}\"{}{}>", r(c.w).max(1), r(c.h).max(1), if c.relleno { "" } else { " fill=\"none\"" }, if c.linea { "" } else { " stroke=\"0\"" });
                for m in &c.cmds {
                    let pt = |x: f64, y: f64| format!("<a:pt x=\"{}\" y=\"{}\"/>", r(x), r(y));
                    let _ = match m {
                        Cmd::M(a, b) => write!(x.0, "<a:moveTo>{}</a:moveTo>", pt(*a, *b)),
                        Cmd::L(a, b) => write!(x.0, "<a:lnTo>{}</a:lnTo>", pt(*a, *b)),
                        Cmd::C(p) => write!(x.0, "<a:cubicBezTo>{}{}{}</a:cubicBezTo>", pt(p[0], p[1]), pt(p[2], p[3]), pt(p[4], p[5])),
                        Cmd::Q(p) => write!(x.0, "<a:quadBezTo>{}{}</a:quadBezTo>", pt(p[0], p[1]), pt(p[2], p[3])),
                        Cmd::Z => write!(x.0, "<a:close/>"),
                    };
                }
                x.crudo("</a:path>");
            }
            x.crudo("</a:pathLst></a:custGeom>");
        }
        _ => x.crudo("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>"),
    }
}

/// Links from a connector to other shapes on the same slide, in `p:cNvCxnSpPr`.
fn cxn(f: &Forma, ctx: &Ctx) -> String {
    let Some(e) = &f.enlace else { return "<p:cNvCxnSpPr/>".into() };
    let mut o = String::new();
    for (k, l) in [("a:stCxn", e.ini), ("a:endCxn", e.fin)] {
        if let Some((id, idx)) = l {
            if let Some(i) = ctx.ids.get(&id) {
                let _ = write!(o, "<{k} id=\"{i}\" idx=\"{idx}\"/>");
            }
        }
    }
    if o.is_empty() { "<p:cNvCxnSpPr/>".into() } else { format!("<p:cNvCxnSpPr>{o}</p:cNvCxnSpPr>") }
}

fn forma(x: &mut Xml, f: &Forma, ctx: &mut Ctx, rol: Rol) {
    let id = ctx.id_de(f);
    let nombre = if f.nombre.is_empty() { format!("Forma {id}") } else { f.nombre.clone() };
    let descr = f.descripcion.as_ref().map(|d| format!(" descr=\"{}\"", super::dom::esc(d))).unwrap_or_default();
    let cnv = format!("<p:cNvPr id=\"{id}\" name=\"{}\"{descr}/>", super::dom::esc(&nombre));
    let mut nvpr = match f.marcador {
        Some(m) => format!("<p:nvPr>{}</p:nvPr>", ph(m.clase, m.idx)),
        None => "<p:nvPr/>".into(),
    };
    let mut cnv = cnv;
    if let (Some(c), Tipo::Imagen { .. }) = (&f.clip, &f.tipo) {
        let d = ctx.medios.get(c.medio).cloned().unwrap_or_default();
        let link = ctx.rels.poner(if c.video { "video" } else { "audio" }, &d, false);
        let media = ctx.rels.poner(super::media::REL_MEDIA, &d, false);
        nvpr = format!("<p:nvPr>{}</p:nvPr>", super::media::pptx_nvpr(c, &link, &media));
        cnv = cnv.replacen("/>", &format!(">{}</p:cNvPr>", super::media::PPTX_CLICK), 1);
    }
    let sitio = |x: &mut Xml| {
        if rol != Rol::Diseno || f.caja.w > 0 {
            xfrm(x, &f.caja, "a:xfrm");
        }
    };
    match &f.tipo {
        Tipo::Imagen { medio, recorte } => {
            let r = ctx.imagen(*medio);
            let _ = write!(x.0, "<p:pic><p:nvPicPr>{cnv}<p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr>{nvpr}</p:nvPicPr><p:blipFill><a:blip r:embed=\"{r}\"/>");
            if recorte.iter().any(|v| *v != 0.) {
                let v = |i: usize| (recorte[i] * 100_000.).round() as i64;
                let _ = write!(x.0, "<a:srcRect l=\"{}\" t=\"{}\" r=\"{}\" b=\"{}\"/>", v(0), v(1), v(2), v(3));
            }
            x.crudo("<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>");
            sitio(x);
            x.crudo("<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>");
            if let Some(r) = &f.relleno {
                relleno(x, r, ctx);
            }
            if let Some(l) = &f.linea {
                linea(x, l, "a:ln");
            }
            x.crudo("</p:spPr></p:pic>");
        }
        Tipo::Tabla(t) => {
            let _ = write!(x.0, "<p:graphicFrame><p:nvGraphicFramePr>{cnv}<p:cNvGraphicFramePr><a:graphicFrameLocks noGrp=\"1\"/></p:cNvGraphicFramePr>{nvpr}</p:nvGraphicFramePr>");
            xfrm(x, &Caja { rot: 0., fh: false, fv: false, ..f.caja }, "p:xfrm");
            x.crudo("<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\">");
            tabla(x, t, ctx);
            x.crudo("</a:graphicData></a:graphic></p:graphicFrame>");
        }
        Tipo::Grupo(v) => {
            let _ = write!(x.0, "<p:grpSp><p:nvGrpSpPr>{cnv}<p:cNvGrpSpPr/>{nvpr}</p:nvGrpSpPr><p:grpSpPr>");
            let c = &f.caja;
            let _ = write!(x.0, "<a:xfrm><a:off x=\"{0}\" y=\"{1}\"/><a:ext cx=\"{2}\" cy=\"{3}\"/><a:chOff x=\"{0}\" y=\"{1}\"/><a:chExt cx=\"{2}\" cy=\"{3}\"/></a:xfrm></p:grpSpPr>", c.x, c.y, c.w.max(0), c.h.max(0));
            for h in v {
                forma(x, h, ctx, Rol::Normal);
            }
            x.crudo("</p:grpSp>");
        }
        Tipo::Conector(_) if f.texto.is_none() => {
            let _ = write!(x.0, "<p:cxnSp><p:nvCxnSpPr>{cnv}{}{nvpr}</p:nvCxnSpPr><p:spPr>", cxn(f, ctx));
            sitio(x);
            geometria(x, &f.tipo);
            if let Some(l) = &f.linea {
                linea(x, l, "a:ln");
            }
            x.crudo("</p:spPr></p:cxnSp>");
        }
        _ => {
            let caja_texto = f.marcador.is_none() && f.relleno == Some(Relleno::Nada) && f.linea.as_ref().is_none_or(|l| l.color.is_none()) && matches!(&f.tipo, Tipo::Geom { prst, .. } if prst == "rect");
            let _ = write!(x.0, "<p:sp><p:nvSpPr>{cnv}<p:cNvSpPr{}/>{nvpr}</p:nvSpPr><p:spPr>", if caja_texto && f.texto.is_some() { " txBox=\"1\"" } else { "" });
            if rol != Rol::Diseno || f.caja.w > 0 {
                sitio(x);
                if f.marcador.is_none() || rol == Rol::Patron || !matches!(&f.tipo, Tipo::Geom { prst, .. } if prst == "rect") {
                    geometria(x, &f.tipo);
                }
            }
            if let Some(r) = &f.relleno {
                relleno(x, r, ctx);
            }
            if let Some(l) = &f.linea {
                linea(x, l, "a:ln");
            }
            x.crudo("</p:spPr>");
            match &f.texto {
                Some(t) if !(f.vacio && rol == Rol::Normal) => cuerpo(x, t, ctx, f.marcador.is_some() && rol == Rol::Normal),
                _ if f.marcador.is_some() && rol != Rol::Diseno => {
                    x.crudo("<p:txBody><a:bodyPr/><a:lstStyle/>");
                    // In the master, the text of the fields shows on every slide.
                    match f.marcador.map(|m| m.clase) {
                        Some(Clase::Numero) if rol == Rol::Patron => x.crudo("<a:p><a:fld id=\"{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}\" type=\"slidenum\"><a:rPr lang=\"es-ES\"/><a:t>‹#›</a:t></a:fld><a:endParaRPr lang=\"es-ES\"/></a:p>"),
                        _ => x.crudo("<a:p><a:endParaRPr lang=\"es-ES\"/></a:p>"),
                    }
                    x.crudo("</p:txBody>");
                }
                _ if f.marcador.is_some() => x.crudo("<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"es-ES\"/></a:p></p:txBody>"),
                _ => {}
            }
            x.crudo("</p:sp>");
        }
    }
}

fn cuerpo(x: &mut Xml, t: &Cuerpo, ctx: &mut Ctx, marcador: bool) {
    x.crudo("<p:txBody>");
    cuerpo_dentro(x, t, ctx, marcador, "a:bodyPr");
    x.crudo("</p:txBody>");
}

fn cuerpo_dentro(x: &mut Xml, t: &Cuerpo, ctx: &mut Ctx, marcador: bool, bodypr: &str) {
    let mut a = String::new();
    if let Some([l, tt, r, b]) = t.margenes {
        let _ = write!(a, " lIns=\"{}\" tIns=\"{}\" rIns=\"{}\" bIns=\"{}\"", l.max(0), tt.max(0), r.max(0), b.max(0));
    }
    if t.vertical {
        a += " vert=\"vert\"";
    }
    match t.envolver {
        Some(false) => a += " wrap=\"none\"",
        Some(true) => a += " wrap=\"square\"",
        None => {}
    }
    if let Some(an) = t.anclaje {
        a += match an {
            Anclaje::Arriba => " anchor=\"t\"",
            Anclaje::Medio => " anchor=\"ctr\"",
            Anclaje::Abajo => " anchor=\"b\"",
        };
    }
    let _ = write!(x.0, "<{bodypr}{a}>");
    match t.ajuste {
        Some(Ajuste::Encoger(e)) if e < 0.999 => {
            let _ = write!(x.0, "<a:normAutofit fontScale=\"{}\"/>", (e * 100_000.).round() as i64);
        }
        Some(Ajuste::Encoger(_)) => x.crudo("<a:normAutofit/>"),
        Some(Ajuste::Forma) => x.crudo("<a:spAutoFit/>"),
        Some(Ajuste::Nada) if !marcador => x.crudo("<a:noAutofit/>"),
        _ => {}
    }
    let _ = write!(x.0, "</{bodypr}><a:lstStyle/>");
    if t.parrafos.is_empty() {
        x.crudo("<a:p><a:endParaRPr lang=\"es-ES\"/></a:p>");
    }
    for p in &t.parrafos {
        parrafo(x, p, ctx);
    }
}

fn espacio(x: &mut Xml, k: &str, e: &Espacio) {
    let _ = match e {
        Espacio::Pct(p) => write!(x.0, "<{k}><a:spcPct val=\"{}\"/></{k}>", (p * 100_000.).round().clamp(0., 13_200_000.) as i64),
        Espacio::Pt(p) => write!(x.0, "<{k}><a:spcPts val=\"{}\"/></{k}>", (p * 100.).round().clamp(0., 158_400.) as i64),
    };
}

/// Paragraph properties (`a:pPr` or `a:lvlNpPr`) with their default font.
fn ppr(x: &mut Xml, etiqueta: &str, p: &Parrafo, def: Option<&Letra>, ctx: Option<&mut Ctx>) {
    let mut a = String::new();
    if p.nivel > 0 && etiqueta == "a:pPr" {
        let _ = write!(a, " lvl=\"{}\"", p.nivel.min(8));
    }
    if let Some(m) = p.marg_izq {
        let _ = write!(a, " marL=\"{}\"", m.clamp(0, 51_206_400));
    }
    if let Some(s) = p.sangria {
        let _ = write!(a, " indent=\"{}\"", s.clamp(-51_206_400, 51_206_400));
    }
    if let Some(al) = p.alin {
        a += match al {
            Alin::Izq => " algn=\"l\"",
            Alin::Centro => " algn=\"ctr\"",
            Alin::Der => " algn=\"r\"",
            Alin::Just => " algn=\"just\"",
        };
    }
    let _ = write!(x.0, "<{etiqueta}{a}>");
    if let Some(e) = &p.interlineado {
        espacio(x, "a:lnSpc", e);
    }
    if let Some(e) = &p.antes {
        espacio(x, "a:spcBef", e);
    }
    if let Some(e) = &p.despues {
        espacio(x, "a:spcAft", e);
    }
    match &p.vineta {
        Some(Vineta::Nada) => x.crudo("<a:buNone/>"),
        Some(Vineta::Car { c, fuente, color, tam }) => {
            if let Some(col) = color {
                x.crudo("<a:buClr>");
                srgb(x, col);
                x.crudo("</a:buClr>");
            }
            if let Some(t) = tam {
                let _ = write!(x.0, "<a:buSzPct val=\"{}\"/>", (t * 100_000.).round().clamp(25_000., 400_000.) as i64);
            }
            if let Some(f) = fuente {
                let _ = write!(x.0, "<a:buFont typeface=\"{}\"/>", super::dom::esc(&fuente_office(f)));
            }
            let _ = write!(x.0, "<a:buChar char=\"{}\"/>", super::dom::esc(&caracter_office(c)));
        }
        Some(Vineta::Num { tipo, inicio }) => {
            let ini = if *inicio > 1 { format!(" startAt=\"{inicio}\"") } else { String::new() };
            let _ = write!(x.0, "<a:buAutoNum type=\"{}\"{ini}/>", super::dom::esc(tipo));
        }
        None => {}
    }
    if let Some(d) = def {
        rpr(x, "a:defRPr", d, ctx);
    }
    let _ = write!(x.0, "</{etiqueta}>");
}

/// OpenSymbol bullets do not exist in Office.
fn fuente_office(f: &str) -> String {
    match f {
        "OpenSymbol" | "StarSymbol" => "Arial".into(),
        f => f.into(),
    }
}
fn caracter_office(c: &str) -> String {
    match c {
        "●" => "•".into(),
        c => c.into(),
    }
}

fn estilo_nivel(x: &mut Xml, etiqueta: &str, n: &Nivel) {
    ppr(x, etiqueta, n, Some(&n.fin), None);
}

fn rpr(x: &mut Xml, etiqueta: &str, l: &Letra, ctx: Option<&mut Ctx>) {
    let mut a = String::from(" lang=\"es-ES\"");
    if let Some(t) = l.tam {
        let _ = write!(a, " sz=\"{}\"", (t * 100.).round().clamp(100., 400_000.) as i64);
    }
    if let Some(b) = l.negrita {
        a += if b { " b=\"1\"" } else { " b=\"0\"" };
    }
    if let Some(b) = l.cursiva {
        a += if b { " i=\"1\"" } else { " i=\"0\"" };
    }
    if let Some(b) = l.subrayado {
        a += if b { " u=\"sng\"" } else { " u=\"none\"" };
    }
    if let Some(b) = l.tachado {
        a += if b { " strike=\"sngStrike\"" } else { " strike=\"noStrike\"" };
    }
    if let Some(b) = l.base.filter(|b| *b != 0) {
        let _ = write!(a, " baseline=\"{}\"", b.clamp(-100, 100) * 1000);
    }
    let enlace = l.enlace.as_ref().filter(|e| ooxml::enlace_seguro(e));
    if l.color.is_none() && l.fuente.is_none() && (enlace.is_none() || ctx.is_none()) {
        let _ = write!(x.0, "<{etiqueta}{a}/>");
        return;
    }
    let _ = write!(x.0, "<{etiqueta}{a}>");
    if let Some(c) = &l.color {
        x.crudo("<a:solidFill>");
        srgb(x, c);
        x.crudo("</a:solidFill>");
    }
    if let Some(f) = &l.fuente {
        let f = super::dom::esc(f);
        let _ = write!(x.0, "<a:latin typeface=\"{f}\"/><a:ea typeface=\"{f}\"/><a:cs typeface=\"{f}\"/>");
    }
    if let (Some(e), Some(ctx)) = (enlace, ctx) {
        let r = ctx.rels.poner("hyperlink", e, true);
        let _ = write!(x.0, "<a:hlinkClick r:id=\"{r}\"/>");
    }
    let _ = write!(x.0, "</{etiqueta}>");
}

fn parrafo(x: &mut Xml, p: &Parrafo, ctx: &mut Ctx) {
    x.crudo("<a:p>");
    let vacio = Parrafo { nivel: p.nivel, ..Default::default() };
    let pp = Parrafo { tramos: vec![], fin: Letra::default(), ..p.clone() };
    if pp != vacio || p.nivel > 0 {
        ppr(x, "a:pPr", &pp, None, None);
    }
    for t in &p.tramos {
        match t {
            Tramo::Texto(s, l) => {
                // Line breaks inside the text are `a:br`.
                for (i, trozo) in s.split('\n').enumerate() {
                    if i > 0 {
                        x.crudo("<a:br>");
                        rpr(x, "a:rPr", l, None);
                        x.crudo("</a:br>");
                    }
                    if !trozo.is_empty() {
                        x.crudo("<a:r>");
                        rpr(x, "a:rPr", l, Some(ctx));
                        x.crudo("<a:t>");
                        x.texto(trozo);
                        x.crudo("</a:t></a:r>");
                    }
                }
            }
            Tramo::Salto(l) => {
                x.crudo("<a:br>");
                rpr(x, "a:rPr", l, None);
                x.crudo("</a:br>");
            }
            Tramo::Campo(c, s, l) => {
                let (tipo, id) = match c {
                    Campo::Numero => ("slidenum", "{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}"),
                    Campo::Fecha => ("datetime1", "{1D8BD707-D9CF-40AE-B4C6-C98DA3205C09}"),
                    Campo::Hora => ("datetime10", "{2A0A8A44-6E6B-4F7D-9C43-2B1E0E5E1A3B}"),
                };
                let _ = write!(x.0, "<a:fld id=\"{id}\" type=\"{tipo}\">");
                rpr(x, "a:rPr", l, None);
                x.crudo("<a:t>");
                x.texto(if s.is_empty() && *c == Campo::Numero { "‹#›" } else { s });
                x.crudo("</a:t></a:fld>");
            }
        }
    }
    rpr(x, "a:endParaRPr", &p.fin, None);
    x.crudo("</a:p>");
}

fn tabla(x: &mut Xml, t: &Tabla, ctx: &mut Ctx) {
    let _ = write!(x.0, "<a:tbl><a:tblPr{}{}/><a:tblGrid>", if t.primera_fila { " firstRow=\"1\"" } else { "" }, if t.bandas { " bandRow=\"1\"" } else { "" });
    let ncols = t.cols.len();
    for c in &t.cols {
        let _ = write!(x.0, "<a:gridCol w=\"{}\"/>", c.max(&1));
    }
    x.crudo("</a:tblGrid>");
    // Which cells each merged cell covers: (row, column) → (horizontal, vertical).
    let mut tapa = std::collections::HashMap::new();
    for (r, (_, celdas)) in t.filas.iter().enumerate() {
        for (c, ce) in celdas.iter().enumerate() {
            if ce.tapada || (ce.cols <= 1 && ce.filas <= 1) {
                continue;
            }
            for dr in 0..ce.filas.min(1000) as usize {
                for dc in 0..ce.cols.min(200) as usize {
                    if dr + dc > 0 {
                        tapa.insert((r + dr, c + dc), (dc > 0, dr > 0));
                    }
                }
            }
        }
    }
    for (r, (alto, celdas)) in t.filas.iter().enumerate() {
        let _ = write!(x.0, "<a:tr h=\"{}\">", alto.max(&1));
        for c in 0..ncols {
            let ce = celdas.get(c).cloned().unwrap_or(Celda { cols: 1, filas: 1, ..Default::default() });
            let mut a = String::new();
            if !ce.tapada {
                if ce.cols > 1 {
                    let _ = write!(a, " gridSpan=\"{}\"", ce.cols);
                }
                if ce.filas > 1 {
                    let _ = write!(a, " rowSpan=\"{}\"", ce.filas);
                }
            } else {
                let (h, v) = tapa.get(&(r, c)).copied().unwrap_or((true, false));
                if h {
                    a += " hMerge=\"1\"";
                }
                if v {
                    a += " vMerge=\"1\"";
                }
            }
            let _ = write!(x.0, "<a:tc{a}>");
            x.crudo("<a:txBody>");
            cuerpo_dentro(x, &Cuerpo { margenes: None, anclaje: None, ..ce.cuerpo.clone() }, ctx, false, "a:bodyPr");
            x.crudo("</a:txBody>");
            let mut pa = String::new();
            if let Some([l, tt, rr, b]) = ce.cuerpo.margenes {
                let _ = write!(pa, " marL=\"{l}\" marR=\"{rr}\" marT=\"{tt}\" marB=\"{b}\"");
            }
            match ce.cuerpo.anclaje {
                Some(Anclaje::Medio) => pa += " anchor=\"ctr\"",
                Some(Anclaje::Abajo) => pa += " anchor=\"b\"",
                _ => {}
            }
            let _ = write!(x.0, "<a:tcPr{pa}>");
            for (i, k) in ["a:lnL", "a:lnR", "a:lnT", "a:lnB"].iter().enumerate() {
                if let Some(l) = &ce.bordes[i] {
                    linea(x, l, k);
                }
            }
            if let Some(r) = &ce.relleno {
                relleno(x, r, ctx);
            }
            x.crudo("</a:tcPr></a:tc>");
        }
        x.crudo("</a:tr>");
    }
    x.crudo("</a:tbl>");
}

fn tema(pat: &Patron) -> String {
    let mayor = super::dom::esc(pat.titulo.fin.fuente.as_deref().unwrap_or("Calibri Light"));
    let menor = super::dom::esc(pat.cuerpo.first().and_then(|c| c.fin.fuente.as_deref()).or(pat.otro.fin.fuente.as_deref()).unwrap_or("Calibri"));
    let colores = [("dk1", "000000"), ("lt1", "FFFFFF"), ("dk2", "44546A"), ("lt2", "E7E6E6"), ("accent1", "4472C4"), ("accent2", "ED7D31"), ("accent3", "A5A5A5"), ("accent4", "FFC000"), ("accent5", "5B9BD5"), ("accent6", "70AD47"), ("hlink", "0563C1"), ("folHlink", "954F72")];
    let c: String = colores.iter().map(|(k, v)| format!("<a:{k}><a:srgbClr val=\"{v}\"/></a:{k}>")).collect();
    let solido = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let ln = |w: u32| format!("<a:ln w=\"{w}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/></a:ln>");
    format!(
        "{CAB}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Oficina\"><a:themeElements><a:clrScheme name=\"Oficina\">{c}</a:clrScheme><a:fontScheme name=\"Oficina\"><a:majorFont><a:latin typeface=\"{mayor}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"{menor}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Oficina\"><a:fillStyleLst>{solido}{solido}{solido}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{solido}{solido}{solido}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        ln(6350),
        ln(12700),
        ln(19050)
    )
}
