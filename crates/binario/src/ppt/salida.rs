//! Escribe la presentación leída de un .ppt como PPTX: un patrón con su diseño por cada
//! patrón antiguo, las diapositivas con formas explícitas (sin heredar de marcadores) y notas.
use super::{rgb, Cf, Doc, Estilos, Forma, Pf, Relleno, Texto};
use crate::doc::imagen::blip_;
use crate::escribir::{esc, Zip};
use crate::lectura::u32_;
use crate::{Convertido, Resultado};
use std::collections::HashMap;
use std::fmt::Write as _;

const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const GRUPO: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
const MAPA: &str = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;

type Rels = Vec<(&'static str, String)>;

struct Escritor<'d, 'a> {
    d: &'d Doc<'a>,
    /// Imagen del almacén ya escrita: su nombre en `media`, o `None` si no se puede ver.
    medios: HashMap<u32, Option<String>>,
    z: Zip,
    avisos: Vec<String>,
    campos: usize,
}

pub fn pptx(d: &Doc) -> Resultado {
    let mut e = Escritor { d, medios: HashMap::new(), z: Zip::nuevo(), avisos: d.avisos.clone(), campos: 0 };
    let mut tipos = String::from(CAB);
    tipos.push_str(r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="bmp" ContentType="image/bmp"/><Default Extension="tiff" ContentType="image/tiff"/>"#);
    let tipo = |t: &mut String, p: &str, c: &str| {
        let _ = write!(t, "<Override PartName=\"/ppt/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.{c}+xml\"/>");
    };
    tipo(&mut tipos, "presentation.xml", "presentationml.presentation.main");
    tipo(&mut tipos, "theme/theme1.xml", "theme");
    e.z.poner("ppt/theme/theme1.xml", tema(&d.patrones[0].esquema).as_bytes())?;
    let mut prels: Rels = vec![];
    let mut ids_patron = String::new();
    for (k, p) in d.patrones.iter().enumerate() {
        let n = k + 1;
        tipo(&mut tipos, &format!("slideMasters/slideMaster{n}.xml"), "presentationml.slideMaster");
        tipo(&mut tipos, &format!("slideLayouts/slideLayout{n}.xml"), "presentationml.slideLayout");
        let mut r: Rels = vec![("slideLayout", format!("../slideLayouts/slideLayout{n}.xml")), ("theme", "../theme/theme1.xml".into())];
        let mut o = format!("{CAB}<p:sldMaster {NS}><p:cSld>");
        e.fondo(&mut o, &mut r, Some(p.fondo), &p.esquema);
        let _ = write!(o, "<p:spTree>{GRUPO}");
        let mut id = 2;
        for f in p.formas.iter().filter(|f| f.marcador.is_none()) {
            e.forma(&mut o, &mut r, f, &p.estilos, &p.esquema, &mut id);
        }
        let _ = write!(o, "</p:spTree></p:cSld>{MAPA}<p:sldLayoutIdLst><p:sldLayoutId id=\"{}\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>", 2147483649u64 + 2 * k as u64);
        e.z.poner(&format!("ppt/slideMasters/slideMaster{n}.xml"), o.as_bytes())?;
        poner_rels(&mut e.z, &format!("ppt/slideMasters/_rels/slideMaster{n}.xml.rels"), &r)?;
        e.z.poner(&format!("ppt/slideLayouts/slideLayout{n}.xml"), format!("{CAB}<p:sldLayout {NS} type=\"blank\"><p:cSld name=\"En blanco\"><p:spTree>{GRUPO}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>").as_bytes())?;
        poner_rels(&mut e.z, &format!("ppt/slideLayouts/_rels/slideLayout{n}.xml.rels"), &vec![("slideMaster", format!("../slideMasters/slideMaster{n}.xml"))])?;
        prels.push(("slideMaster", format!("slideMasters/slideMaster{n}.xml")));
        let _ = write!(ids_patron, "<p:sldMasterId id=\"{}\" r:id=\"rId{}\"/>", 2147483648u64 + 2 * k as u64, prels.len());
    }
    let mut ids = String::new();
    for (k, s) in d.diapos.iter().enumerate() {
        let n = k + 1;
        tipo(&mut tipos, &format!("slides/slide{n}.xml"), "presentationml.slide");
        let p = &d.patrones[s.patron];
        let mut r: Rels = vec![("slideLayout", format!("../slideLayouts/slideLayout{}.xml", s.patron + 1))];
        let mut o = format!("{CAB}<p:sld {NS}{}{}><p:cSld>", if s.oculta { " show=\"0\"" } else { "" }, if s.ver_patron { "" } else { " showMasterSp=\"0\"" });
        e.fondo(&mut o, &mut r, s.fondo, &s.esquema);
        let _ = write!(o, "<p:spTree>{GRUPO}");
        let mut id = 2;
        for f in &s.formas {
            e.forma(&mut o, &mut r, f, &p.estilos, &s.esquema, &mut id);
        }
        o.push_str("</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>");
        if !s.notas.is_empty() {
            tipo(&mut tipos, &format!("notesSlides/notesSlide{n}.xml"), "presentationml.notesSlide");
            r.push(("notesSlide", format!("../notesSlides/notesSlide{n}.xml")));
            let mut x = format!("{CAB}<p:notes {NS}><p:cSld><p:spTree>{GRUPO}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notas\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>");
            for l in s.notas.lines() {
                x.push_str("<a:p><a:r><a:rPr lang=\"es-ES\"/><a:t>");
                esc(&mut x, l);
                x.push_str("</a:t></a:r></a:p>");
            }
            x.push_str("</p:txBody></p:sp></p:spTree></p:cSld></p:notes>");
            e.z.poner(&format!("ppt/notesSlides/notesSlide{n}.xml"), x.as_bytes())?;
            poner_rels(&mut e.z, &format!("ppt/notesSlides/_rels/notesSlide{n}.xml.rels"), &vec![("slide", format!("../slides/slide{n}.xml"))])?;
        }
        e.z.poner(&format!("ppt/slides/slide{n}.xml"), o.as_bytes())?;
        poner_rels(&mut e.z, &format!("ppt/slides/_rels/slide{n}.xml.rels"), &r)?;
        prels.push(("slide", format!("slides/slide{n}.xml")));
        let _ = write!(ids, "<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + k, prels.len());
    }
    prels.push(("theme", "theme/theme1.xml".into()));
    let lista = if ids.is_empty() { String::new() } else { format!("<p:sldIdLst>{ids}</p:sldIdLst>") };
    let x = format!("{CAB}<p:presentation {NS}><p:sldMasterIdLst>{ids_patron}</p:sldMasterIdLst>{lista}<p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>", d.ancho, d.alto);
    e.z.poner("ppt/presentation.xml", x.as_bytes())?;
    poner_rels(&mut e.z, "ppt/_rels/presentation.xml.rels", &prels)?;
    tipos.push_str("</Types>");
    e.z.poner("[Content_Types].xml", tipos.as_bytes())?;
    e.z.poner("_rels/.rels", format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}officeDocument\" Target=\"ppt/presentation.xml\"/></Relationships>").as_bytes())?;
    let Escritor { z, avisos, .. } = e;
    Ok(Convertido { bytes: z.fin()?, avisos })
}

fn poner_rels(z: &mut Zip, n: &str, r: &Rels) -> Result<(), String> {
    let mut o = format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for (k, (t, d)) in r.iter().enumerate() {
        let _ = write!(o, "<Relationship Id=\"rId{}\" Type=\"{REL}{t}\" Target=\"", k + 1);
        esc(&mut o, d);
        o.push_str("\"/>");
    }
    o.push_str("</Relationships>");
    z.poner(n, o.as_bytes())
}

fn aviso(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

fn tema(e: &[u32; 8]) -> String {
    let c = |n: &str, v: u32| format!("<a:{n}><a:srgbClr val=\"{v:06X}\"/></a:{n}>");
    let esquema = [c("dk1", e[1]), c("lt1", e[0]), c("dk2", e[3]), c("lt2", e[2]), c("accent1", e[4]), c("accent2", e[5]), c("accent3", e[6]), c("accent4", e[7]), c("accent5", 0x4BACC6), c("accent6", 0xF79646), c("hlink", e[6]), c("folHlink", e[7])].concat();
    let liso = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let linea = "<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>";
    let efecto = "<a:effectStyle><a:effectLst/></a:effectStyle>";
    format!("{CAB}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Office\"><a:themeElements><a:clrScheme name=\"PowerPoint 97\">{esquema}</a:clrScheme><a:fontScheme name=\"Office\"><a:majorFont><a:latin typeface=\"Arial\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Arial\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Office\"><a:fillStyleLst>{0}{0}{0}</a:fillStyleLst><a:lnStyleLst>{1}{1}{1}</a:lnStyleLst><a:effectStyleLst>{2}{2}{2}</a:effectStyleLst><a:bgFillStyleLst>{0}{0}{0}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>", liso, linea, efecto)
}

/// Propiedades de párrafo y carácter del patrón para un tipo de texto y nivel.
fn del_patron(e: &Estilos, tipo: u32, nivel: u16) -> (Pf, Cf) {
    let titulo = matches!(tipo, 0 | 6);
    let cuerpo = matches!(tipo, 1 | 5 | 7 | 8);
    let tam = if titulo { 44 } else if cuerpo { [32, 28, 24, 20, 20][nivel as usize % 5] } else { 18 };
    let mut pf = Pf { alin: Some(if titulo { 1 } else { 0 }), ..Default::default() };
    let mut cf = Cf { tam: Some(tam), fuente: Some(0), color: Some(0x0800_0000 | if titulo { 3 } else { 1 }), ..Default::default() };
    let padre = match tipo {
        6 => Some(0),
        5 | 7 | 8 => Some(1),
        _ => None,
    };
    for t in padre.into_iter().chain([tipo]) {
        if let Some(Some((p, c))) = e.get(t as usize).and_then(|n| n.get(nivel as usize)) {
            pf.sobre(p);
            cf.sobre(c);
        }
    }
    (pf, cf)
}

fn rellena(o: &mut String, c: Option<u32>) {
    if let Some(c) = c {
        let _ = write!(o, "<a:solidFill><a:srgbClr val=\"{c:06X}\"/></a:solidFill>");
    }
}

/// Espaciado de PowerPoint: positivo, porcentaje; negativo, unidades maestras (8 por punto).
fn espacio(o: &mut String, et: &str, v: Option<i16>) {
    match v {
        Some(v) if v > 0 => {
            let _ = write!(o, "<a:{et}><a:spcPct val=\"{}\"/></a:{et}>", v as i32 * 1000);
        }
        Some(v) if v < 0 => {
            let _ = write!(o, "<a:{et}><a:spcPts val=\"{}\"/></a:{et}>", -(v as i32) * 100 / 8);
        }
        _ => {}
    }
}

impl Escritor<'_, '_> {
    /// Nombre en `media` de una imagen del almacén (1 = la primera), escribiéndola la primera vez.
    fn medio(&mut self, pib: u32) -> Option<String> {
        if let Some(m) = self.medios.get(&pib) {
            return m.clone();
        }
        let d = self.d;
        let r = d.blips.get((pib as usize).wrapping_sub(1)).ok_or("una imagen no se encontró").and_then(|&(pos, fbse)| {
            let p = pos as usize;
            if pos != u32::MAX && p + 8 <= d.fotos.len() {
                let fin = p.saturating_add(8 + u32_(d.fotos, p + 4) as usize).min(d.fotos.len());
                blip_(&d.fotos[p..fin])
            } else {
                blip_(fbse.get(36 + *fbse.get(33).unwrap_or(&0) as usize..).unwrap_or(&[]))
            }
        });
        let n = match r {
            Ok((b, ext)) => {
                let n = format!("imagen{}.{ext}", self.medios.len() + 1);
                self.z.poner(&format!("ppt/media/{n}"), &b).ok().map(|_| n)
            }
            Err(a) => {
                aviso(&mut self.avisos, a);
                None
            }
        };
        self.medios.insert(pib, n.clone());
        n
    }

    fn blip(&mut self, o: &mut String, r: &mut Rels, pib: u32, et: &str) -> bool {
        let Some(n) = self.medio(pib) else { return false };
        r.push(("image", format!("../media/{n}")));
        let _ = write!(o, "<{et}><a:blip r:embed=\"rId{}\"/><a:stretch><a:fillRect/></a:stretch></{et}>", r.len());
        true
    }

    fn fondo(&mut self, o: &mut String, r: &mut Rels, f: Option<Relleno>, esq: &[u32; 8]) {
        let mut x = String::new();
        match f {
            Some(Relleno::Color(c)) => rellena(&mut x, rgb(c, esq).or(Some(esq[0]))),
            Some(Relleno::Imagen(p)) => {
                self.blip(&mut x, r, p, "a:blipFill");
            }
            _ => {}
        }
        if !x.is_empty() {
            let _ = write!(o, "<p:bg><p:bgPr>{x}<a:effectLst/></p:bgPr></p:bg>");
        }
    }

    fn forma(&mut self, o: &mut String, r: &mut Rels, f: &Forma, estilos: &Estilos, esq: &[u32; 8], id: &mut usize) {
        let n = *id;
        *id += 1;
        let mut xfrm = String::from("<a:xfrm");
        if f.giro != 0 {
            let _ = write!(xfrm, " rot=\"{}\"", f.giro);
        }
        if f.voltea.0 {
            xfrm.push_str(" flipH=\"1\"");
        }
        if f.voltea.1 {
            xfrm.push_str(" flipV=\"1\"");
        }
        let _ = write!(xfrm, "><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", f.x, f.y, f.w.max(0), f.h.max(0));
        if let Some(pib) = f.imagen {
            let mut b = String::new();
            if self.blip(&mut b, r, pib, "p:blipFill") {
                let _ = write!(o, "<p:pic><p:nvPicPr><p:cNvPr id=\"{n}\" name=\"Imagen {n}\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>{b}<p:spPr>{xfrm}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>");
                self.linea(o, f, esq);
                o.push_str("</p:spPr></p:pic>");
            }
            return;
        }
        let geom = geometria(f.tipo);
        let _ = write!(o, "<p:sp><p:nvSpPr><p:cNvPr id=\"{n}\" name=\"Forma {n}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{xfrm}<a:prstGeom prst=\"{geom}\"><a:avLst/></a:prstGeom>");
        match f.relleno {
            Relleno::Nada => o.push_str("<a:noFill/>"),
            Relleno::Color(c) => rellena(o, rgb(c, esq).or(Some(esq[4]))),
            Relleno::Imagen(p) => {
                if !self.blip(o, r, p, "a:blipFill") {
                    o.push_str("<a:noFill/>");
                }
            }
        }
        self.linea(o, f, esq);
        o.push_str("</p:spPr>");
        if let Some(t) = f.texto.as_ref().filter(|t| !t.chars.is_empty()) {
            let (ancla, centro) = match f.ancla {
                1 | 4 | 7 => ("ctr", f.ancla == 4),
                2 | 5 | 8 => ("b", f.ancla == 5),
                a => ("t", a == 3),
            };
            let m = f.margenes;
            let _ = write!(o, "<p:txBody><a:bodyPr wrap=\"{}\" lIns=\"{}\" tIns=\"{}\" rIns=\"{}\" bIns=\"{}\" anchor=\"{ancla}\"{} rtlCol=\"0\"><a:noAutofit/></a:bodyPr><a:lstStyle/>", if f.sin_ajuste { "none" } else { "square" }, m[0], m[1], m[2], m[3], if centro { " anchorCtr=\"1\"" } else { "" });
            self.texto(o, t, estilos, esq);
            o.push_str("</p:txBody>");
        }
        o.push_str("</p:sp>");
    }

    fn linea(&self, o: &mut String, f: &Forma, esq: &[u32; 8]) {
        match f.linea {
            Some((c, w)) => {
                let _ = write!(o, "<a:ln w=\"{}\">", w.clamp(0, 20_116_800));
                rellena(o, rgb(c, esq).or(Some(esq[1])));
                o.push_str("</a:ln>");
            }
            None => o.push_str("<a:ln><a:noFill/></a:ln>"),
        }
    }

    fn texto(&mut self, o: &mut String, t: &Texto, estilos: &Estilos, esq: &[u32; 8]) {
        let d = self.d;
        let fuente = |i: Option<u16>| i.and_then(|i| d.fuentes.get(i as usize)).filter(|f| !f.is_empty());
        let n = t.chars.len();
        // Tramo de párrafo y de carácter de cada posición, avanzando a la vez.
        let (mut ip, mut fp) = (0usize, t.pf.first().map_or(u32::MAX, |p| p.0));
        let (mut ic, mut fc) = (0usize, t.cf.first().map_or(u32::MAX, |c| c.0));
        let mut i = 0;
        while i <= n {
            // Un párrafo: de `i` a la siguiente marca (o al final).
            let fin = t.chars[i..].iter().position(|&c| c == 13).map_or(n, |k| i + k);
            while i as u32 >= fp && ip + 1 < t.pf.len() {
                ip += 1;
                fp = fp.saturating_add(t.pf[ip].0);
            }
            let (nivel, propio) = t.pf.get(ip).map_or((0, Pf::default()), |p| (p.1, p.2.clone()));
            let (mut pf, base) = del_patron(estilos, t.tipo, nivel);
            pf.sobre(&propio);
            o.push_str("<a:p><a:pPr");
            if nivel > 0 {
                let _ = write!(o, " lvl=\"{nivel}\"");
            }
            let emu = |v: i16| (v as f64 * super::EMU) as i64;
            if let Some(m) = pf.margen {
                let _ = write!(o, " marL=\"{}\"", emu(m));
            }
            if let Some(s) = pf.sangria {
                let _ = write!(o, " indent=\"{}\"", emu(s) - pf.margen.map_or(0, emu));
            }
            let alin = ["l", "ctr", "r", "just", "dist", "thaiDist", "justLow"].get(pf.alin.unwrap_or(0) as usize).copied().unwrap_or("l");
            let _ = write!(o, " algn=\"{alin}\">");
            espacio(o, "lnSpc", pf.interlinea);
            espacio(o, "spcBef", pf.antes);
            espacio(o, "spcAft", pf.despues);
            if pf.vineta == Some(true) && fin > i {
                if pf.vineta_color_propio == Some(true) {
                    if let Some(c) = pf.color.and_then(|c| rgb(c, esq)) {
                        let _ = write!(o, "<a:buClr><a:srgbClr val=\"{c:06X}\"/></a:buClr>");
                    }
                }
                if let Some(s) = pf.tam.filter(|s| *s > 0 && pf.vineta_tam_propio == Some(true)) {
                    let _ = write!(o, "<a:buSzPct val=\"{}\"/>", (s as i32 * 1000).clamp(25000, 400000));
                }
                if let Some(f) = fuente(pf.fuente).filter(|_| pf.vineta_fuente == Some(true)) {
                    o.push_str("<a:buFont typeface=\"");
                    esc(o, f);
                    o.push_str("\"/>");
                }
                let c = char::from_u32(pf.caracter.unwrap_or(0x2022) as u32).filter(|c| *c >= ' ').unwrap_or('•');
                o.push_str("<a:buChar char=\"");
                esc(o, c.encode_utf8(&mut [0; 4]));
                o.push_str("\"/>");
            } else {
                o.push_str("<a:buNone/>");
            }
            o.push_str("</a:pPr>");
            let mut ultimo = base.clone();
            let mut k = i;
            while k < fin {
                while k as u32 >= fc && ic + 1 < t.cf.len() {
                    ic += 1;
                    fc = fc.saturating_add(t.cf[ic].0);
                }
                let mut cf = base.clone();
                if let Some(c) = t.cf.get(ic) {
                    cf.sobre(&c.1);
                }
                let hasta = (fc as usize).min(fin).max(k + 1);
                let mut rpr = String::from("<a:rPr lang=\"es-ES\"");
                if let Some(s) = cf.tam.filter(|s| (1..=4000).contains(s)) {
                    let _ = write!(rpr, " sz=\"{}\"", s as u32 * 100);
                }
                for (v, a) in [(cf.negrita, "b"), (cf.cursiva, "i")] {
                    if let Some(v) = v {
                        let _ = write!(rpr, " {a}=\"{}\"", v as u8);
                    }
                }
                if cf.subrayado == Some(true) {
                    rpr.push_str(" u=\"sng\"");
                }
                if let Some(p) = cf.pos.filter(|p| *p != 0) {
                    let _ = write!(rpr, " baseline=\"{}\"", (p as i32 * 1000).clamp(-100_000, 100_000));
                }
                rpr.push('>');
                rellena(&mut rpr, cf.color.and_then(|c| rgb(c, esq)));
                if let Some(f) = fuente(cf.fuente) {
                    rpr.push_str("<a:latin typeface=\"");
                    esc(&mut rpr, f);
                    rpr.push_str("\"/>");
                }
                rpr.push_str("</a:rPr>");
                // Dentro del tramo: saltos de línea y campos van aparte.
                let mut s = String::new();
                let suelta = |o: &mut String, s: &mut String| {
                    if !s.is_empty() {
                        let _ = write!(o, "<a:r>{rpr}<a:t>{s}</a:t></a:r>");
                        s.clear();
                    }
                };
                let mut j = k;
                while j < hasta {
                    let c = t.chars[j];
                    if let Some(&(_, campo)) = t.campos.iter().find(|x| x.0 as usize == j) {
                        suelta(o, &mut s);
                        self.campos += 1;
                        let _ = write!(o, "<a:fld id=\"{{00000000-0000-4000-8000-{:012X}}}\" type=\"{campo}\">{rpr}<a:t>{}</a:t></a:fld>", self.campos, if campo == "slidenum" { "‹#›" } else { "" });
                    } else if c == 11 {
                        suelta(o, &mut s);
                        let _ = write!(o, "<a:br>{rpr}</a:br>");
                    } else if (0xD800..0xDC00).contains(&c) {
                        if let Some(ch) = t.chars.get(j + 1).and_then(|&b| char::decode_utf16([c, b]).next()).and_then(|r| r.ok()) {
                            esc(&mut s, ch.encode_utf8(&mut [0; 4]));
                            j += 1;
                        }
                    } else if c == 9 || c >= 0x20 {
                        if let Some(ch) = char::from_u32(c as u32).filter(|_| !(0xDC00..0xE000).contains(&c)) {
                            esc(&mut s, ch.encode_utf8(&mut [0; 4]));
                        }
                    }
                    j += 1;
                }
                suelta(o, &mut s);
                ultimo = cf;
                k = j;
            }
            let _ = write!(o, "<a:endParaRPr lang=\"es-ES\"{}/></a:p>", ultimo.tam.filter(|s| (1..=4000).contains(s)).map_or(String::new(), |s| format!(" sz=\"{}\"", s as u32 * 100)));
            i = fin + 1;
            if fin == n {
                break;
            }
        }
    }
}

/// Geometría DrawingML del tipo de forma de OfficeArt.
fn geometria(t: u16) -> &'static str {
    match t {
        2 => "roundRect",
        3 => "ellipse",
        4 => "diamond",
        5 => "triangle",
        6 => "rtTriangle",
        7 => "parallelogram",
        8 => "trapezoid",
        9 => "hexagon",
        10 => "octagon",
        11 => "plus",
        12 => "star5",
        13 => "rightArrow",
        15 => "homePlate",
        16 => "cube",
        20 | 32 => "line",
        21 => "plaque",
        22 => "can",
        23 => "donut",
        55 => "chevron",
        56 => "pentagon",
        66 => "leftArrow",
        67 => "downArrow",
        68 => "upArrow",
        69 => "leftRightArrow",
        70 => "upDownArrow",
        74 => "heart",
        92 => "star24",
        96 => "smileyFace",
        183 => "sun",
        184 => "moon",
        _ => "rect",
    }
}
