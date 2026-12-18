//! Page setup of a section (paper, margins, numbering, borders, column line), odd and even
//! headers, and the text watermark of every page.
use super::*;

/// Order of the children of `w:sectPr`.
const ORDEN_SECTPR: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg",
    "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];
/// What may come after `evenAndOddHeaders` in the settings.
const TRAS_PARES: &[&str] = &[
    "bookFoldRevPrinting", "bookFoldPrinting", "bookFoldPrintingSheets", "drawingGridHorizontalSpacing", "drawingGridVerticalSpacing", "displayHorizontalDrawingGridEvery", "displayVerticalDrawingGridEvery",
    "doNotUseMarginsForDrawingGridOrigin", "drawingGridHorizontalOrigin", "drawingGridVerticalOrigin", "doNotShadeFormData", "noPunctuationKerning", "characterSpacingControl", "printTwoOnOne",
    "strictFirstAndLastChars", "noLineBreaksAfter", "noLineBreaksBefore", "savePreviewPicture", "doNotValidateAgainstSchema", "saveInvalidXml", "ignoreMixedContent", "alwaysShowPlaceholderText",
    "doNotDemarcateInvalidXml", "saveXmlDataOnly", "useXSLTWhenSaving", "saveThroughXslt", "showXMLTags", "alwaysMergeEmptyNamespace", "updateFields", "hdrShapeDefaults", "footnotePr", "endnotePr",
    "compat", "docVars", "rsids", "mathPr", "attachedSchema", "themeFontLang", "clrSchemeMapping", "doNotIncludeSubdocsInStats", "doNotAutoCompressPictures", "forceUpgrade", "captions",
    "readModeInkLockDown", "smartTagType", "schemaLibrary", "shapeDefaults", "doNotEmbedSmartTags", "decimalSymbol", "listSeparator",
];
/// Page number formats offered, as Word names them.
pub const FORMATOS_NUMERO: [(&str, &str); 5] = [("1, 2, 3", "decimal"), ("i, ii, iii", "lowerRoman"), ("I, II, III", "upperRoman"), ("a, b, c", "lowerLetter"), ("A, B, C", "upperLetter")];

/// Everything the page dialog changes in a section. Sizes in points.
#[derive(Clone, Debug, PartialEq)]
pub struct DatosPagina {
    pub ancho: f32,
    pub alto: f32,
    /// Top, right, bottom, left.
    pub margen: [f32; 4],
    pub dist_cabecera: f32,
    pub dist_pie: f32,
    /// Word name of the format (`decimal`, `lowerRoman`…).
    pub num_formato: String,
    /// `None` goes on from the section before.
    pub num_inicial: Option<i64>,
    pub vertical: Vertical,
}
impl DatosPagina {
    pub fn de(s: &Seccion) -> DatosPagina {
        DatosPagina { ancho: s.ancho, alto: s.alto, margen: s.margen, dist_cabecera: s.dist_cabecera, dist_pie: s.dist_pie, num_formato: s.num_formato.clone(), num_inicial: s.num_inicial, vertical: s.vertical }
    }
}

/// A text watermark on every page.
#[derive(Clone, Debug, PartialEq)]
pub struct MarcaAgua {
    pub texto: String,
    pub fuente: String,
    pub color: u32,
    /// 1 is opaque.
    pub opacidad: f32,
    /// Across the page from the bottom left; if not, level.
    pub diagonal: bool,
}

fn tw(v: f32) -> String {
    ((v * 20.).round() as i64).to_string()
}

impl Editor {
    /// Paper, margins, page numbers and vertical alignment of the cursor's section.
    pub fn formato_pagina(&mut self, sel: Seleccion, d: &DatosPagina) -> R<Seleccion> {
        if !(36. ..=3000.).contains(&d.ancho) || !(36. ..=3000.).contains(&d.alto) {
            return Err("ese tamaño de papel no es válido".into());
        }
        if d.margen.iter().chain([&d.dist_cabecera, &d.dist_pie]).any(|m| !(0. ..=1500.).contains(m)) || d.margen[1] + d.margen[3] > d.ancho - 20. || d.margen[0] + d.margen[2] > d.alto - 20. {
            return Err("los márgenes no dejan sitio para el texto".into());
        }
        let d = d.clone();
        self.en_seccion(sel, |e, s| {
            let p = e.pre.clone();
            if s.hijo("pgSz").is_none() {
                let t = e.e("pgSz", &[]);
                insertar(s, t, ORDEN_SECTPR);
            }
            let t = s.hijo_mut("pgSz").ok_or("sección no válida")?;
            t.quitar_atr("code");
            t.poner_atr(&format!("{p}:w"), &tw(d.ancho));
            t.poner_atr(&format!("{p}:h"), &tw(d.alto));
            t.quitar_atr("orient");
            if d.ancho > d.alto {
                t.poner_atr(&format!("{p}:orient"), "landscape");
            }
            if s.hijo("pgMar").is_none() {
                let m = e.e("pgMar", &[]);
                insertar(s, m, ORDEN_SECTPR);
            }
            let m = s.hijo_mut("pgMar").ok_or("sección no válida")?;
            for (k, v) in [("top", d.margen[0]), ("right", d.margen[1]), ("bottom", d.margen[2]), ("left", d.margen[3]), ("header", d.dist_cabecera), ("footer", d.dist_pie), ("gutter", 0.)] {
                m.poner_atr(&format!("{p}:{k}"), &tw(v));
            }
            // Page numbers: the attributes this dialog does not know stay.
            let mut n = s.hijo("pgNumType").cloned().unwrap_or_else(|| e.e("pgNumType", &[]));
            n.quitar_atr("fmt");
            n.quitar_atr("start");
            if d.num_formato != "decimal" && !d.num_formato.is_empty() {
                n.poner_atr(&format!("{p}:fmt"), &d.num_formato);
            }
            if let Some(i) = d.num_inicial {
                n.poner_atr(&format!("{p}:start"), &i.clamp(0, 99_999).to_string());
            }
            s.quitar("pgNumType");
            if ["fmt", "start", "chapStyle", "chapSep"].iter().any(|k| n.atr(k).is_some()) {
                insertar(s, n, ORDEN_SECTPR);
            }
            s.quitar("vAlign");
            let v = match d.vertical {
                Vertical::Arriba => None,
                Vertical::Centro => Some("center"),
                Vertical::Abajo => Some("bottom"),
            };
            if let Some(v) = v {
                let x = e.e("vAlign", &[("val", v)]);
                insertar(s, x, ORDEN_SECTPR);
            }
            Ok(())
        })
    }

    /// Borders round the pages of the cursor's section, at `espacio` points from the text;
    /// `None` takes them away.
    pub fn bordes_pagina(&mut self, sel: Seleccion, l: Option<Lado>) -> R<Seleccion> {
        self.en_seccion(sel, |e, s| {
            s.quitar("pgBorders");
            let Some(l) = l else { return Ok(()) };
            let estilo = match l.estilo {
                TipoLado::Simple => "single",
                TipoLado::Doble => "double",
                TipoLado::Puntos => "dotted",
                TipoLado::Rayas => "dashed",
            };
            let mut b = e.e("pgBorders", &[("offsetFrom", "text")]);
            let sz = ((l.grosor * 8.).round() as i64).clamp(2, 96).to_string();
            let esp = (l.espacio.round() as i64).clamp(0, 31).to_string();
            let color = format!("{:06X}", l.color & 0xFFFFFF);
            for k in ["top", "left", "bottom", "right"] {
                let x = e.e(k, &[("val", estilo), ("sz", &sz), ("space", &esp), ("color", &color)]);
                b.hijos.push(Hijo::E(x));
            }
            insertar(s, b, ORDEN_SECTPR);
            Ok(())
        })
    }

    /// A line between the columns of the cursor's section.
    pub fn linea_columnas(&mut self, sel: Seleccion, si: bool) -> R<Seleccion> {
        self.en_seccion(sel, |e, s| {
            if s.hijo("cols").is_none() {
                let c = e.e("cols", &[("space", "708")]);
                insertar(s, c, ORDEN_SECTPR);
            }
            let p = e.pre.clone();
            let c = s.hijo_mut("cols").ok_or("sección no válida")?;
            c.quitar_atr("sep");
            if si {
                c.poner_atr(&format!("{p}:sep"), "1");
            }
            Ok(())
        })
    }

    /// Different headers and footers on even pages, in the whole document. Turning it on makes
    /// empty even ones in the sections that have none, as LibreOffice and Word do.
    pub fn pares_impares(&mut self, sel: Seleccion, si: bool) -> R<Seleccion> {
        let ajustes = self.parte_ajustes_disp()?;
        let mut nuevas = vec![];
        if si && self.doc.secciones.first().is_some_and(|s| s.cabeceras[2].is_none() || s.pies[2].is_none()) {
            for pie in [false, true] {
                let falta = self.doc.secciones.first().is_some_and(|s| (if pie { &s.pies } else { &s.cabeceras })[2].is_none());
                if falta {
                    nuevas.push((pie, self.zona_vacia(pie)?));
                }
            }
        }
        let primera = self.primera_seccion();
        self.paso(sel, false, |e| {
            let r = &e.otras[ajustes].arbol.raiz;
            let id = r.id;
            let i = r.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("evenAndOddHeaders")));
            if let Some(i) = i {
                e.sust(id, i, 1, vec![]);
            }
            if si {
                let r = &e.otras[ajustes].arbol.raiz;
                let k = r.hijos.iter().position(|h| matches!(h, Hijo::E(x) if TRAS_PARES.contains(&x.local()))).unwrap_or(r.hijos.len());
                let x = e.e("evenAndOddHeaders", &[]);
                e.sust(id, k, 0, vec![Hijo::E(x)]);
            }
            Ok(sel)
        })?;
        if !nuevas.is_empty() {
            self.en_seccion((primera, primera), |e, s| {
                for (pie, rel) in nuevas {
                    let tipo = if pie { "footer" } else { "header" };
                    let x = e.xml(&format!("<w:{tipo}Reference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"even\" r:id=\"{rel}\"/>"));
                    s.hijos.insert(0, Hijo::E(x));
                }
                Ok(())
            })?;
            self.juntar_pasos();
        }
        Ok(sel)
    }

    /// The tab stops of the chosen paragraphs become exactly `tabs` (those of the style that
    /// are not wanted are cleared).
    pub fn tabuladores(&mut self, sel: Seleccion, tabs: &[Tabulador]) -> R<Seleccion> {
        let v = self.abarca(self.ordenada(sel));
        if v.is_empty() {
            return Err("pon el cursor en un párrafo".into());
        }
        let mut tabs: Vec<Tabulador> = tabs.iter().copied().filter(|t| (0. ..=1500.).contains(&t.pos)).take(64).collect();
        tabs.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        tabs.dedup_by(|a, b| (a.pos - b.pos).abs() < 0.5);
        self.paso(sel, false, |e| {
            for p in v {
                let antes = e.parrafo(p).map(|x| x.prop.tabs.clone()).unwrap_or_default();
                let (pp, i, mut x) = e.donde(p)?;
                if x.hijo("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.hijos.insert(0, Hijo::E(q));
                }
                let mut t = e.e("tabs", &[]);
                for a in antes.iter().filter(|a| !tabs.iter().any(|b| (a.pos - b.pos).abs() < 0.5)) {
                    let c = e.e("tab", &[("val", "clear"), ("pos", &tw(a.pos))]);
                    t.hijos.push(Hijo::E(c));
                }
                for b in &tabs {
                    let val = match (b.decimal, b.tipo) {
                        (true, _) => "decimal",
                        (_, Alin::Centro) => "center",
                        (_, Alin::Derecha) => "right",
                        _ => "left",
                    };
                    let lider = match b.lider {
                        Some('.') => Some("dot"),
                        Some('-') => Some("hyphen"),
                        Some('_') => Some("underscore"),
                        _ => None,
                    };
                    let pos = tw(b.pos);
                    let mut c = e.e("tab", &[("val", val), ("pos", &pos)]);
                    if let Some(l) = lider {
                        let pre = e.pre.clone();
                        c.poner_atr(&format!("{pre}:leader"), l);
                    }
                    t.hijos.push(Hijo::E(c));
                }
                let Some(q) = x.hijo_mut("pPr") else { continue };
                q.quitar("tabs");
                if !t.hijos.is_empty() {
                    insertar(q, t, ORDEN_P);
                }
                e.poner_parrafo(pp, i, x);
            }
            Ok(sel)
        })
    }

    /// Restarts the list of the paragraph at the cursor at `inicio`, or with `None` makes it
    /// go on from the previous list of the same kind. The paragraphs below in the same list
    /// follow it, as in Word.
    pub fn reiniciar_lista(&mut self, sel: Seleccion, inicio: Option<u32>) -> R<Seleccion> {
        let p = sel.1.p;
        let Some((num, nivel)) = self.parrafo(p).and_then(|x| x.prop.num).filter(|n| n.0 > 0) else {
            return Err("el párrafo no está en una lista".into());
        };
        let vacia = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"/>");
        let (parte, mut a) = self.leer_parte("numbering", "numbering", &vacia)?;
        let abs_de = |a: &Arbol, n: i64| {
            let n = n.to_string();
            a.raiz.elems().find(|x| x.es("num") && x.atr("numId").as_deref() == Some(n.as_str())).and_then(|x| x.hijo("abstractNumId")?.atr("val"))
        };
        let abs = abs_de(&a, num).ok_or("la lista no está en el documento")?;
        let k = *self.orden.get(&p).ok_or("el párrafo no está en el documento")?;
        let nuevo = match inicio {
            Some(v) => {
                let v = v.min(99_999);
                let n = a.raiz.elems().filter(|x| x.es("num")).filter_map(|x| x.atr("numId")?.parse::<i64>().ok()).max().unwrap_or(0) + 1;
                let x = a.de_texto(&format!("<w:num xmlns:w=\"{W}\" w:numId=\"{n}\"><w:abstractNumId w:val=\"{abs}\"/><w:lvlOverride w:ilvl=\"{nivel}\"><w:startOverride w:val=\"{v}\"/></w:lvlOverride></w:num>"));
                insertar(&mut a.raiz, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
                n
            }
            None => self.ids[..k]
                .iter()
                .rev()
                .filter_map(|q| self.parrafo(*q)?.prop.num)
                .map(|n| n.0)
                .find(|n| *n != num && *n > 0 && abs_de(&a, *n) == Some(abs.clone()))
                .ok_or("no hay una lista anterior que seguir")?,
        };
        let siguen: Vec<u32> = self.ids[k..].iter().copied().filter(|q| self.parrafo(*q).and_then(|x| x.prop.num).is_some_and(|n| n.0 == num)).collect();
        self.paso(sel, false, |e| {
            if inicio.is_some() {
                e.q.poner(&parte, a.escribir());
            }
            for q in siguen {
                let l = e.parrafo(q).and_then(|x| x.prop.num).map_or(0, |n| n.1);
                let (pp, i, mut x) = e.donde(q)?;
                if x.hijo("pPr").is_none() {
                    let k = e.e("pPr", &[]);
                    x.hijos.insert(0, Hijo::E(k));
                }
                let mut k = e.e("numPr", &[]);
                let il = e.e("ilvl", &[("val", &l.to_string())]);
                let m = e.e("numId", &[("val", &nuevo.to_string())]);
                k.hijos = vec![Hijo::E(il), Hijo::E(m)];
                let Some(pr) = x.hijo_mut("pPr") else { continue };
                pr.quitar("numPr");
                insertar(pr, k, ORDEN_P);
                e.poner_parrafo(pp, i, x);
            }
            e.pend.todo = true;
            Ok(sel)
        })
    }

    /// The watermark of the whole document: in every header, like Word; `None` takes it away.
    pub fn marca_agua(&mut self, sel: Seleccion, m: Option<&MarcaAgua>) -> R<Seleccion> {
        if let Some(m) = m {
            if m.texto.trim().is_empty() {
                return Err("escribe el texto de la marca de agua".into());
            }
        }
        // Without a header there is nowhere to put it: one, empty, in the first section.
        let mut nueva = None;
        if m.is_some() && self.doc.secciones.first().is_some_and(|s| s.cabeceras[0].is_none()) {
            nueva = Some(self.zona_vacia(false)?);
        }
        let primera = self.primera_seccion();
        if let Some(rel) = &nueva {
            self.en_seccion((primera, primera), |e, s| {
                let x = e.xml(&format!("<w:headerReference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"default\" r:id=\"{rel}\"/>"));
                s.hijos.insert(0, Hijo::E(x));
                Ok(())
            })?;
        }
        let partes = self.partes_cabecera();
        let mut n = 0;
        self.paso(sel, false, |e| {
            for k in partes {
                // Out with the old one.
                let mut quitar = vec![];
                e.otras[k].arbol.raiz.recorrer(&mut |x| {
                    for (i, h) in x.hijos.iter().enumerate() {
                        if let Hijo::E(r) = h {
                            if r.es("r") && es_marca_agua(r) {
                                quitar.push((x.id, i));
                            }
                        }
                    }
                });
                for (padre, i) in quitar.into_iter().rev() {
                    e.sust(padre, i, 1, vec![]);
                }
                let Some(m) = m else { continue };
                n += 1;
                let r = e.run_marca_agua(m, n);
                let raiz = &e.otras[k].arbol.raiz;
                let id = raiz.id;
                let p = raiz.elems().find(|x| x.es("p")).map(|p| (p.id, p.hijos.iter().position(|h| matches!(h, Hijo::E(x) if !x.es("pPr"))).unwrap_or(p.hijos.len())));
                match p {
                    Some((id, i)) => e.sust(id, i, 0, vec![Hijo::E(r)]),
                    None => {
                        let mut p = e.e("p", &[]);
                        p.hijos.push(Hijo::E(r));
                        e.sust(id, 0, 0, vec![Hijo::E(p)]);
                    }
                }
            }
            Ok(sel)
        })?;
        if nueva.is_some() {
            self.juntar_pasos();
        }
        Ok(sel)
    }

    /// The watermark in the document, if it has one.
    pub fn marca_agua_actual(&self) -> Option<MarcaAgua> {
        let mut r = None;
        for s in &self.doc.secciones {
            for z in s.cabeceras.iter().flatten() {
                parrafos(z, &mut |p| {
                    for t in &p.trozos {
                        if let Cont::Objeto(o) = &t.cont {
                            if let Dibujo::Rotulo(x) = &o.dibujo {
                                if x.marca_agua && r.is_none() {
                                    r = Some(MarcaAgua { texto: x.texto.clone(), fuente: x.fuente.to_string(), color: x.color, opacidad: x.opacidad, diagonal: x.giro.abs() > 1. });
                                }
                            }
                        }
                    }
                });
            }
        }
        r
    }

    /// The run with Word's watermark shape (VML), as Word writes it.
    fn run_marca_agua(&mut self, m: &MarcaAgua, n: usize) -> Elem {
        let s = self.doc.secciones.first();
        let ancho = s.map_or(451., |s| s.ancho - s.margen[1] - s.margen[3]).max(50.);
        let (w, h) = if m.diagonal { (ancho, ancho / 4.) } else { (ancho, ancho / 5.) };
        let texto = ooxml::arbol::escapar(&m.texto.chars().filter(|c| !c.is_control()).take(200).collect::<String>());
        let fuente = ooxml::arbol::escapar(&m.fuente.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(60).collect::<String>());
        let giro = if m.diagonal { "rotation:315;" } else { "" };
        let opacidad = format!("{:.2}", m.opacidad.clamp(0., 1.));
        self.xml(&format!(
            "<w:r><w:rPr><w:noProof/></w:rPr><w:pict xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">\
<v:shapetype id=\"_x0000_t136\" coordsize=\"21600,21600\" o:spt=\"136\" adj=\"10800\" path=\"m@7,l@8,m@5,21600l@6,21600e\"><v:path textpathok=\"t\" o:connecttype=\"custom\"/><v:textpath on=\"t\" fitshape=\"t\"/><o:lock v:ext=\"edit\" text=\"t\" shapetype=\"t\"/></v:shapetype>\
<v:shape id=\"PowerPlusWaterMarkObject{n}\" o:spid=\"_x0000_s{}\" type=\"#_x0000_t136\" style=\"position:absolute;margin-left:0;margin-top:0;width:{w:.1}pt;height:{h:.1}pt;{giro}z-index:-251657216;mso-wrap-edited:f;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin\" o:allowincell=\"f\" fillcolor=\"#{:06X}\" stroked=\"f\">\
<v:fill opacity=\"{opacidad}\"/><v:textpath style=\"font-family:&quot;{fuente}&quot;;font-size:1pt\" string=\"{texto}\"/></v:shape></w:pict></w:r>",
            2049 + n,
            m.color & 0xFFFFFF
        ))
    }

    /// Header parts that some section uses, loaded for editing.
    pub(super) fn partes_cabecera(&mut self) -> Vec<usize> {
        let rels = self.q.relaciones(&self.parte);
        let mut nombres = vec![];
        self.arbol.raiz.recorrer(&mut |x| {
            if x.es("headerReference") {
                if let Some(r) = x.atr("id").and_then(|i| rels.get(&i)) {
                    nombres.push(r.destino.clone());
                }
            }
        });
        nombres.sort();
        nombres.dedup();
        nombres.iter().filter_map(|n| self.cargar_parte(n)).collect()
    }

    /// The cursor at the start of the first section, to change it.
    pub(super) fn primera_seccion(&self) -> Sitio {
        self.inicio()
    }

    /// A new, empty header or footer part; returns its relation.
    pub(super) fn zona_vacia(&mut self, pie: bool) -> R<String> {
        let (raiz, nombre, tipo) = if pie { ("ftr", "pie", "footer") } else { ("hdr", "encabezado", "header") };
        let dir = self.parte.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| !self.q.existe(&format!("{dir}/{nombre}{n}.xml"))).unwrap_or(1);
        let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{raiz} xmlns:w=\"{W}\"><w:p/></w:{raiz}>");
        self.q.renovar();
        let parte = self.parte.clone();
        let mime = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{tipo}+xml");
        let nombre = format!("{dir}/{nombre}{n}.xml");
        let rel = ooxml::partes::anadir_parte(&mut self.q, &parte, &nombre, x.into_bytes(), tipo, &mime).map_err(err)?;
        self.cargar_parte(&nombre);
        Ok(rel)
    }

    fn parte_ajustes_disp(&mut self) -> R<usize> {
        let vacia = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\"/>");
        let p = match self.parte_de("settings") {
            Some(p) => p,
            None => self.leer_parte("settings", "settings", &vacia)?.0,
        };
        let i = self.cargar_parte(&p).ok_or("no se pueden leer los ajustes")?;
        if self.otras[i].arbol.raiz.prefijo() != self.pre {
            return Err("el documento usa una variante de formato que no se puede ampliar".into());
        }
        Ok(i)
    }
}

/// A run that holds a watermark made by Word or LibreOffice.
fn es_marca_agua(r: &Elem) -> bool {
    let mut si = false;
    r.recorrer(&mut |x| {
        if x.local() == "shape" && x.atr("id").is_some_and(|i| i.starts_with("PowerPlusWaterMarkObject") || i.starts_with("WordPictureWatermark")) {
            si = true;
        }
    });
    si
}
