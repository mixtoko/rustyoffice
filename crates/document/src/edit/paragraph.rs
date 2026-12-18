//! Full paragraph format, column and section breaks, columns and first page.
use super::*;

/// Everything in the paragraph dialog, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct DatosParrafo {
    pub izq: f32,
    pub der: f32,
    /// Negative if it is hanging.
    pub primera: f32,
    pub antes: f32,
    pub despues: f32,
    /// Multiple of single spacing, or exact or minimum height in points.
    pub interlinea: Interlinea,
    pub alin: Alin,
    pub con_siguiente: bool,
    pub viudas: bool,
    pub borde: bool,
    pub fondo: Option<u32>,
    /// Keep the lines of the paragraph on one page.
    pub juntas: bool,
    pub salto_antes: bool,
}

impl DatosParrafo {
    pub fn de(p: &PropP) -> DatosParrafo {
        DatosParrafo {
            izq: p.izq,
            der: p.der,
            primera: p.primera,
            antes: p.antes,
            despues: p.despues,
            interlinea: p.interlinea,
            alin: p.alin,
            con_siguiente: p.con_siguiente,
            viudas: p.viudas,
            borde: p.bordes.iter().any(Option::is_some),
            fondo: p.fondo,
            juntas: p.lineas_juntas,
            salto_antes: p.salto_antes,
        }
    }
}

fn tw(p: f32) -> String {
    ((p * 20.).round() as i32).to_string()
}

impl Editor {
    /// Changes the properties of a paragraph (`pPr`) according to the data.
    pub(super) fn poner_datos(&mut self, q: &mut Elem, d: &DatosParrafo) {
        let pre = self.pre.clone();
        let a = |n: &str| format!("{pre}:{n}");
        for n in ["ind", "spacing", "jc", "keepNext", "keepLines", "pageBreakBefore", "widowControl", "pBdr", "shd"] {
            q.quitar(n);
        }
        let mut ind = self.e("ind", &[("left", &tw(d.izq.max(0.))), ("right", &tw(d.der.max(0.)))]);
        if d.primera < 0. {
            ind.poner_atr(&a("hanging"), &tw(-d.primera));
        } else {
            ind.poner_atr(&a("firstLine"), &tw(d.primera));
        }
        insertar(q, ind, ORDEN_P);
        let (linea, regla) = match d.interlinea {
            Interlinea::Multiple(m) => (((m.clamp(0.5, 10.) * 240.).round() as i32).to_string(), "auto"),
            Interlinea::Exacto(p) => (tw(p.clamp(1., 1500.)), "exact"),
            Interlinea::Minimo(p) => (tw(p.clamp(1., 1500.)), "atLeast"),
        };
        let sp = self.e("spacing", &[("before", &tw(d.antes.max(0.))), ("after", &tw(d.despues.max(0.))), ("line", &linea), ("lineRule", regla)]);
        insertar(q, sp, ORDEN_P);
        let jc = match d.alin {
            Alin::Izquierda => "left",
            Alin::Centro => "center",
            Alin::Derecha => "right",
            Alin::Justificado => "both",
        };
        let jc = self.e("jc", &[("val", jc)]);
        insertar(q, jc, ORDEN_P);
        if d.con_siguiente {
            let k = self.e("keepNext", &[]);
            insertar(q, k, ORDEN_P);
        }
        if d.juntas {
            let k = self.e("keepLines", &[]);
            insertar(q, k, ORDEN_P);
        }
        if d.salto_antes {
            let k = self.e("pageBreakBefore", &[]);
            insertar(q, k, ORDEN_P);
        }
        let w = self.e("widowControl", &[("val", if d.viudas { "1" } else { "0" })]);
        insertar(q, w, ORDEN_P);
        if d.borde {
            let mut b = self.e("pBdr", &[]);
            for l in ["top", "left", "bottom", "right"] {
                let x = self.e(l, &[("val", "single"), ("sz", "4"), ("space", "4"), ("color", "auto")]);
                b.hijos.push(Hijo::E(x));
            }
            insertar(q, b, ORDEN_P);
        }
        if let Some(c) = d.fondo {
            let s = self.e("shd", &[("val", "clear"), ("color", "auto"), ("fill", &format!("{c:06X}"))]);
            insertar(q, s, ORDEN_P);
        }
    }
    /// Column break at the cursor.
    pub fn salto_columna(&mut self, sel: Seleccion) -> R<Seleccion> {
        self.escribir(sel, "\u{b}", &[])
    }
    /// Splits the document into a new section that starts on another page, with the same settings as the current one.
    pub fn salto_seccion(&mut self, sel: Seleccion) -> R<Seleccion> {
        if !self.en_cuerpo(sel.1.p) || self.en_tabla(sel.1.p) {
            return Err("el salto de sección va en el texto, fuera de tablas".into());
        }
        let s = self.partir(sel)?;
        // The paragraph before the split closes a section with the properties of the current one.
        let antes = self.vecino(s.1.p, -1).ok_or("no se puede partir aquí")?;
        let secc = self.seccion_xml(antes)?;
        self.paso(s, false, |e| {
            let (pp, i, mut x) = e.donde(antes)?;
            if x.hijo("pPr").is_none() {
                let q = e.e("pPr", &[]);
                x.hijos.insert(0, Hijo::E(q));
            }
            let mut c = e.arbol.copia(&secc);
            c.quitar("type");
            let t = e.e("type", &[("val", "nextPage")]);
            insertar(&mut c, t, &["footnotePr", "endnotePr", "type"]);
            // The headers follow the previous ones.
            c.hijos.retain(|h| !matches!(h, Hijo::E(y) if y.es("headerReference") || y.es("footerReference")));
            if let Some(q) = x.hijo_mut("pPr") {
                q.quitar("sectPr");
                insertar(q, c, ORDEN_P);
            }
            e.poner_parrafo(pp, i, x);
            Ok(s)
        })?;
        self.juntar_pasos();
        Ok(s)
    }
    /// The section definition of a paragraph.
    fn seccion_xml(&self, p: u32) -> R<Elem> {
        let c = self.arbol.raiz.camino(p).ok_or("no se encuentra el párrafo")?;
        let cuerpo = self.arbol.raiz.hijo("body").ok_or("el documento no tiene cuerpo")?;
        let desde = c.get(1).copied().unwrap_or(0);
        for h in cuerpo.hijos.iter().skip(desde) {
            let Hijo::E(x) = h else { continue };
            if x.es("sectPr") {
                return Ok(x.clone());
            }
            if let Some(s) = x.hijo("pPr").and_then(|q| q.hijo("sectPr")) {
                return Ok(s.clone());
            }
        }
        Ok(self.arbol.raiz.sin_hijos())
    }
    /// Columns of the section at the cursor.
    pub fn columnas(&mut self, sel: Seleccion, n: u8) -> R<Seleccion> {
        let n = n.clamp(1, 6);
        self.en_seccion(sel, |e, s| {
            s.quitar("cols");
            let c = e.e("cols", &[("num", &n.to_string()), ("space", "708")]);
            insertar(s, c, &["footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols"]);
            Ok(())
        })
    }
    /// First page with its own header and footer; when it is turned on, empty ones are created if there are none.
    pub fn primera_distinta(&mut self, sel: Seleccion, si: bool) -> R<Seleccion> {
        let s = self.doc.secciones.get(self.seccion_de(sel.1.p)).ok_or("no hay sección")?;
        let faltan: Vec<bool> = [false, true].into_iter().filter(|pie| si && (if *pie { &s.pies } else { &s.cabeceras })[1].is_none()).collect();
        let mut nuevas = vec![];
        for pie in faltan {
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
            nuevas.push((tipo, rel));
        }
        self.en_seccion(sel, |e, s| {
            s.quitar("titlePg");
            if si {
                let t = e.e("titlePg", &[]);
                insertar(s, t, &["headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg"]);
            }
            for (tipo, rel) in nuevas {
                let x = e.xml(&format!("<w:{tipo}Reference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"first\" r:id=\"{rel}\"/>"));
                s.hijos.insert(0, Hijo::E(x));
            }
            Ok(())
        })
    }
    /// Merges the last two steps into one, to undo them together.
    /// Changes every time something undoable is done.
    pub fn contador_pasos(&self) -> u64 {
        self.sig
    }
    pub fn juntar_pasos(&mut self) {
        if self.hechos.len() < 2 {
            return;
        }
        let Some(u) = self.hechos.pop() else { return };
        if let Some(p) = self.hechos.last_mut() {
            p.cambios.extend(u.cambios);
            p.despues = u.despues;
            p.abierto = false;
            p.id = u.id;
        }
    }
}
