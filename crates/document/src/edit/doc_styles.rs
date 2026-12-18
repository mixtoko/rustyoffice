//! Document styles for the panel: list them, apply them, create them, change them and delete them.
//! The changes go to the `styles.xml` tree loaded as another part, so they are undone the same way.
use super::*;
use crate::estilos::Estilos;
use ooxml::xml::Nodo;

/// Internal Word names with the one they are shown as.
const NOMBRES: &[(&str, &str)] = &[
    ("normal", "Normal"),
    ("title", "Título"),
    ("subtitle", "Subtítulo"),
    ("quote", "Cita"),
    ("intense quote", "Cita destacada"),
    ("list paragraph", "Párrafo de lista"),
    ("no spacing", "Sin espaciado"),
    ("caption", "Descripción"),
    ("header", "Encabezado"),
    ("footer", "Pie de página"),
    ("footnote text", "Texto de nota al pie"),
    ("endnote text", "Texto de nota final"),
    ("comment text", "Texto de comentario"),
    ("toc heading", "Título de índice"),
    ("emphasis", "Énfasis"),
    ("strong", "Texto en negrita"),
    ("subtle emphasis", "Énfasis sutil"),
    ("intense emphasis", "Énfasis intenso"),
    ("subtle reference", "Referencia sutil"),
    ("intense reference", "Referencia intensa"),
    ("book title", "Título del libro"),
    ("hyperlink", "Hipervínculo"),
    ("default paragraph font", "Fuente de párrafo predeterminada"),
    ("footnote reference", "Referencia de nota al pie"),
    ("page number", "Número de página"),
];
/// Order of the children of `w:style`.
const ORDEN_ESTILO: &[&str] = &[
    "name", "aliases", "basedOn", "next", "link", "autoRedefine", "hidden", "uiPriority", "semiHidden", "unhideWhenUsed", "qFormat", "locked", "personal", "personalCompose",
    "personalReply", "rsid", "pPr", "rPr", "tblPr", "trPr", "tcPr", "tblStylePr",
];

/// Display name of a style from the one Word stores.
pub fn nombre_visible(n: &str) -> String {
    let l = n.to_lowercase();
    if let Some(k) = l.strip_prefix("heading ") {
        return format!("Título {k}");
    }
    if let Some(k) = l.strip_prefix("toc ") {
        return format!("Índice {k}");
    }
    NOMBRES.iter().find(|x| x.0 == l).map_or_else(|| n.to_string(), |x| x.1.to_string())
}

/// What is seen and changed of a style. These are the values already resolved with their inheritance.
#[derive(Clone, Debug, PartialEq)]
pub struct DatosEstilo {
    pub nombre: String,
    pub fuente: String,
    pub tam: f32,
    pub color: Option<u32>,
    pub negrita: bool,
    pub cursiva: bool,
    pub alin: Alin,
    pub izq: f32,
    pub der: f32,
    /// First line indent; negative if it is hanging.
    pub primera: f32,
    pub antes: f32,
    pub despues: f32,
    pub interlinea: Interlinea,
    /// Identifier of the base style, or empty.
    pub basado: String,
    /// Identifier of the style of the next paragraph, or empty if it is the same.
    pub siguiente: String,
}
impl Default for DatosEstilo {
    fn default() -> Self {
        let (p, c) = (PropP::default(), PropC::default());
        DatosEstilo::de(String::new(), &p, &c, String::new(), String::new())
    }
}
impl DatosEstilo {
    fn de(nombre: String, p: &PropP, c: &PropC, basado: String, siguiente: String) -> Self {
        DatosEstilo {
            nombre,
            fuente: c.fuente.to_string(),
            tam: c.tam,
            color: c.color,
            negrita: c.negrita,
            cursiva: c.cursiva,
            alin: p.alin,
            izq: p.izq,
            der: p.der,
            primera: p.primera,
            antes: p.antes,
            despues: p.despues,
            interlinea: p.interlinea,
            basado,
            siguiente,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct InfoEstilo {
    /// `styleId`, or `+nombre` if it is one of the usual ones the document does not have yet.
    pub id: String,
    pub caracter: bool,
    /// Paragraphs (or texts) that use it.
    pub usos: usize,
    /// Created by the user: it can be deleted.
    pub propio: bool,
    pub defecto: bool,
    pub datos: DatosEstilo,
}

impl Editor {
    /// `styles.xml` as it is now, also if it has already been changed here.
    fn nodo_estilos(&mut self) -> Option<Nodo> {
        let p = self.parte_de("styles")?;
        if let Some(x) = self.otras.iter().find(|x| x.nombre == p) {
            return Some(x.arbol.raiz.a_nodo());
        }
        let n = self.q.xml(&p).ok();
        self.q.renovar();
        n
    }
    /// Position in `otras` of the styles tree, creating the part if it does not exist.
    pub(super) fn parte_estilos(&mut self) -> R<usize> {
        let vacia = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles xmlns:w=\"{W}\"/>");
        let p = match self.parte_de("styles") {
            Some(p) => p,
            None => self.leer_parte("styles", "styles", &vacia)?.0,
        };
        let i = self.cargar_parte(&p).ok_or("no se pueden leer los estilos")?;
        if self.otras[i].arbol.raiz.prefijo().is_empty() || !self.otras[i].arbol.raiz.es("styles") {
            return Err("el documento usa una variante de formato que no se puede ampliar".into());
        }
        Ok(i)
    }
    /// XML with the `w` prefix written as in the styles part.
    fn xml_estilos(&mut self, i: usize, s: &str) -> Elem {
        let pre = self.otras[i].arbol.raiz.prefijo().to_string();
        let s = if pre == "w" { s.to_string() } else { s.replace("<w:", &format!("<{pre}:")).replace("</w:", &format!("</{pre}:")).replace(" w:", &format!(" {pre}:")) };
        self.arbol.de_texto(&s)
    }
    /// Inserts a new style in `styles.xml`. It has to be within a step.
    pub(super) fn meter_estilo(&mut self, xml: &str) -> R<()> {
        let i = self.parte_estilos()?;
        let x = self.xml_estilos(i, xml);
        let r = &self.otras[i].arbol.raiz;
        // After the existing ones, before anything that is not a style.
        let k = r.hijos.iter().rposition(|h| matches!(h, Hijo::E(e) if matches!(e.local(), "style" | "latentStyles" | "docDefaults"))).map_or(r.hijos.len(), |k| k + 1);
        let id = r.id;
        self.sust(id, k, 0, vec![Hijo::E(x)]);
        Ok(())
    }
    /// The element of a style and its place among the children of the root.
    fn elem_estilo(&mut self, id: &str) -> R<(usize, u32, usize, Elem)> {
        let i = self.parte_estilos()?;
        let r = &self.otras[i].arbol.raiz;
        let k = r.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("style") && e.atr("styleId").as_deref() == Some(id))).ok_or("no existe ese estilo")?;
        let Hijo::E(e) = &r.hijos[k] else { return Err("no existe ese estilo".into()) };
        Ok((i, r.id, k, e.clone()))
    }
    fn usado(&self, i: usize, id: &str) -> bool {
        self.otras[i].arbol.raiz.elems().any(|s| s.atr("styleId").is_some_and(|x| x.eq_ignore_ascii_case(id)))
    }
    /// Free identifier from a name.
    fn id_libre(&self, i: usize, nombre: &str) -> String {
        let base: String = nombre.chars().filter(|c| c.is_ascii_alphanumeric()).take(30).collect();
        let mut id = if base.is_empty() { "Estilo".to_string() } else { base };
        let mut n = 1;
        let raiz = id.clone();
        while self.usado(i, &id) {
            n += 1;
            id = format!("{raiz}{n}");
        }
        id
    }

    /// Paragraph and character styles with their properties and how many times they are used.
    pub fn lista_estilos(&mut self) -> Vec<InfoEstilo> {
        let Some(n) = self.nodo_estilos() else { return vec![] };
        let rels = self.q.relaciones(&self.parte);
        let tema = self.q.tema(&rels);
        self.q.renovar();
        let mut e = Estilos::leer(Some(&n), tema);
        // Uses: paragraphs by their already resolved style, texts by `rStyle`.
        let mut usos: HashMap<String, usize> = HashMap::new();
        todos_los_parrafos(&self.doc, &mut |p| *usos.entry(p.prop.estilo.clone()).or_default() += 1);
        let mut car: HashMap<String, usize> = HashMap::new();
        let mut contar = |x: &Elem| {
            x.recorrer(&mut |y| {
                if y.es("rStyle") {
                    if let Some(v) = y.atr("val") {
                        *car.entry(v).or_default() += 1;
                    }
                }
            })
        };
        contar(&self.arbol.raiz);
        self.otras.iter().filter(|p| !p.arbol.raiz.es("styles")).for_each(|p| contar(&p.arbol.raiz));
        let defecto = e.def_parrafo.clone().unwrap_or_default();
        let mut v = vec![];
        let val = |s: &Nodo, k: &str| s.hijo(k).and_then(|x| x.atr("val")).map(String::from);
        for s in n.todos("style") {
            let caracter = match s.atr("type") {
                Some("paragraph") => false,
                Some("character") => true,
                _ => continue,
            };
            let Some(id) = s.atr("styleId").map(String::from) else { continue };
            let u = if caracter { car.get(&id).copied().unwrap_or(0) } else { usos.get(&id).copied().unwrap_or(0) };
            let oculto = s.hijo("semiHidden").is_some_and(|x| x.atr("val") != Some("0")) || s.hijo("hidden").is_some_and(|x| x.atr("val") != Some("0"));
            // The default paragraph font is not a style to choose.
            if caracter && matches!(s.atr("default"), Some("1" | "true")) || oculto && u == 0 && id != defecto {
                continue;
            }
            let nombre = nombre_visible(&val(s, "name").unwrap_or_else(|| id.clone()));
            let (p, c) = if caracter {
                let (p, mut c) = e.base();
                e.caracter(&mut c, &id);
                (p, c)
            } else {
                e.parrafo(Some(&id), &[])
            };
            let siguiente = val(s, "next").filter(|x| *x != id).unwrap_or_default();
            let datos = DatosEstilo::de(nombre, &p, &c, val(s, "basedOn").unwrap_or_default(), siguiente);
            v.push(InfoEstilo { propio: matches!(s.atr("customStyle"), Some("1" | "true")), defecto: id == defecto, id, caracter, usos: u, datos });
        }
        // The usual ones, even if the document does not have them.
        for (k, a_vista, pp, rp) in super::ESTILOS {
            if pp.is_empty() || n.todos("style").any(|s| s.atr("type") == Some("paragraph") && s.hijo("name").and_then(|m| m.atr("val")).is_some_and(|m| m.eq_ignore_ascii_case(k))) {
                continue;
            }
            let ejemplo = format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\" w:styleId=\"x\"><w:basedOn w:val=\"{}\"/><w:pPr>{pp}</w:pPr><w:rPr>{rp}</w:rPr></w:style>", ooxml::arbol::escapar(&defecto));
            let Ok(x) = Nodo::leer(ejemplo.as_bytes()) else { continue };
            let (mut p, mut c) = e.parrafo(Some(&defecto), &[]);
            if let Some(q) = x.hijo("pPr") {
                e.aplicar_p(&mut p, q);
            }
            if let Some(q) = x.hijo("rPr") {
                e.aplicar_c(&mut c, q);
            }
            v.push(InfoEstilo { id: format!("+{k}"), caracter: false, usos: 0, propio: false, defecto: false, datos: DatosEstilo::de(a_vista.to_string(), &p, &c, defecto.clone(), String::new()) });
        }
        v
    }

    /// Sets a character style on the selection, or removes it with `None`.
    pub fn estilo_caracter(&mut self, sel: Seleccion, id: Option<&str>) -> R<Seleccion> {
        if sel.0 == sel.1 {
            return Err("Elige primero el texto".into());
        }
        let id = id.map(String::from);
        self.paso(sel, false, |e| {
            e.en_tiradas(sel, &mut |e, r| {
                r.quitar("rStyle");
                if let Some(v) = &id {
                    let k = e.e("rStyle", &[("val", v)]);
                    insertar(r, k, ORDEN_R);
                }
            })?;
            Ok(sel)
        })
    }
    /// Applies something to the properties of each run of the selection, splitting them at its edges.
    pub(super) fn en_tiradas(&mut self, s: Seleccion, f: &mut dyn FnMut(&mut Editor, &mut Elem)) -> R<()> {
        let (a, b) = self.ordenada(s);
        for p in self.abarca((a, b)) {
            let mut fu = self.fuentes(p);
            let n = largo(&fu);
            let (d, h) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { n });
            let (pp, i, mut e) = self.donde(p)?;
            aislar(&mut self.arbol, &mut e, &mut fu, d);
            aislar(&mut self.arbol, &mut e, &mut fu, h);
            let mut hechas = HashSet::new();
            for (ini, x) in tramos(&fu) {
                if x.id == 0 || ini < d || ini + x.largo > h {
                    continue;
                }
                let Some(c) = camino(&e, x.id) else { continue };
                let Some(r) = e.en_mut(&c[..c.len() - 1]).filter(|r| hechas.insert(r.id)) else { continue };
                self.rpr(r, &[]);
                if let Some(k) = r.hijo_mut("rPr") {
                    f(self, k);
                }
            }
            self.poner_parrafo(pp, i, e);
        }
        Ok(())
    }

    /// Creates a style with the look of the selection and applies it. Returns its identifier.
    pub fn nuevo_estilo(&mut self, sel: Seleccion, nombre: &str, caracter: bool) -> R<(Seleccion, String)> {
        let nombre: String = nombre.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_string();
        if nombre.is_empty() {
            return Err("El estilo necesita un nombre".into());
        }
        let i = self.parte_estilos()?;
        let repetido = self.otras[i].arbol.raiz.elems().any(|s| s.es("style") && s.hijo("name").and_then(|n| n.atr("val")).is_some_and(|n| n.eq_ignore_ascii_case(&nombre) || nombre_visible(&n).eq_ignore_ascii_case(&nombre)));
        if repetido {
            return Err("Ya hay un estilo con ese nombre".into());
        }
        let id = self.id_libre(i, &nombre);
        let (a, _) = self.ordenada(sel);
        let (_, _, par) = self.donde(a.p)?;
        // Format of the first selected letter, or of the paragraph mark if there is no text.
        let f = self.fuentes(a.p);
        let rpr = formato_en(&par, &f, a.i + 1).map(|mut r| {
            for k in ["rStyle", "lang", "noProof", "rPrChange", "ins", "del", "webHidden", "vanish", "specVanish"] {
                r.quitar(k);
            }
            r
        });
        let quita_r: Vec<String> = rpr.iter().flat_map(|r| r.elems().map(|x| x.local().to_string())).collect();
        let dentro = |e: Option<&Elem>| e.map(interior_w).unwrap_or_default();
        let r_xml = dentro(rpr.as_ref());
        let esc = ooxml::arbol::escapar(&nombre);
        let xml = if caracter {
            format!("<w:style xmlns:w=\"{W}\" w:type=\"character\" w:customStyle=\"1\" w:styleId=\"{id}\"><w:name w:val=\"{esc}\"/><w:qFormat/><w:rPr>{r_xml}</w:rPr></w:style>")
        } else {
            let base = self.parrafo(a.p).map(|p| p.prop.estilo.clone()).unwrap_or_default();
            let ppr = par.hijo("pPr").cloned().map(|mut q| {
                for k in ["pStyle", "numPr", "sectPr", "rPr", "pPrChange", "framePr", "cnfStyle", "divId"] {
                    q.quitar(k);
                }
                q
            });
            let p_xml = dentro(ppr.as_ref());
            let base = if base.is_empty() { String::new() } else { format!("<w:basedOn w:val=\"{}\"/>", ooxml::arbol::escapar(&base)) };
            format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\" w:customStyle=\"1\" w:styleId=\"{id}\"><w:name w:val=\"{esc}\"/>{base}<w:next w:val=\"{id}\"/><w:qFormat/><w:pPr>{p_xml}</w:pPr><w:rPr>{r_xml}</w:rPr></w:style>")
        };
        let d = self.paso(sel, false, |e| {
            e.meter_estilo(&xml)?;
            if caracter {
                let id2 = id.clone();
                e.en_tiradas(sel, &mut |e, r| {
                    r.hijos.retain(|h| !matches!(h, Hijo::E(x) if quita_r.iter().any(|q| q == x.local())));
                    r.quitar("rStyle");
                    let k = e.e("rStyle", &[("val", &id2)]);
                    insertar(r, k, ORDEN_R);
                })?;
            } else {
                // The paragraph now uses the style: the direct formatting is already in it.
                for p in e.abarca(e.ordenada(sel)) {
                    let (pp, k, mut x) = e.donde(p)?;
                    if x.hijo("pPr").is_none() {
                        let q = e.e("pPr", &[]);
                        x.hijos.insert(0, Hijo::E(q));
                    }
                    let estilo = e.e("pStyle", &[("val", &id)]);
                    if let Some(q) = x.hijo_mut("pPr") {
                        for n in ["pStyle", "spacing", "ind", "jc", "keepNext", "keepLines", "pBdr", "shd", "tabs", "contextualSpacing", "outlineLvl"] {
                            q.quitar(n);
                        }
                        insertar(q, estilo, ORDEN_P);
                    }
                    for r in x.elems_mut().filter(|r| r.es("r")) {
                        if let Some(k) = r.hijo_mut("rPr") {
                            k.hijos.retain(|h| !matches!(h, Hijo::E(y) if quita_r.iter().any(|q| q == y.local())));
                        }
                    }
                    e.poner_parrafo(pp, k, x);
                }
            }
            Ok(sel)
        })?;
        Ok((d, id))
    }

    /// Changes a style: only what differs from what it already had is written.
    pub fn modificar_estilo(&mut self, sel: Seleccion, id: &str, nuevo: &DatosEstilo) -> R<Seleccion> {
        let id = if id.starts_with('+') { self.estilo_id(id)? } else { id.to_string() };
        let antes = self.lista_estilos().into_iter().find(|x| x.id == id).ok_or("no existe ese estilo")?;
        if nuevo.basado == id || !nuevo.basado.is_empty() && self.cadena_estilo(&nuevo.basado).iter().any(|x| *x == id) {
            return Err("Un estilo no puede basarse en sí mismo".into());
        }
        let a = &antes.datos;
        let caracter = antes.caracter;
        self.paso(sel, false, |e| {
            let (i, raiz, k, mut s) = e.elem_estilo(&id)?;
            let pre = s.prefijo().to_string();
            let hijo = |e: &mut Editor, s: &mut Elem, n: &str, at: &[(&str, &str)]| {
                s.quitar(n);
                let x = e.xml_estilos(i, &format!("<w:{n} {}/>", at.iter().map(|(k, v)| format!("w:{k}=\"{}\"", ooxml::arbol::escapar(v))).collect::<Vec<_>>().join(" ")));
                insertar(s, x, ORDEN_ESTILO);
            };
            if nuevo.nombre.trim() != a.nombre && !nuevo.nombre.trim().is_empty() {
                hijo(e, &mut s, "name", &[("val", nuevo.nombre.trim())]);
            }
            if nuevo.basado != a.basado {
                if nuevo.basado.is_empty() {
                    s.quitar("basedOn");
                } else {
                    hijo(e, &mut s, "basedOn", &[("val", &nuevo.basado)]);
                }
            }
            if nuevo.siguiente != a.siguiente && !caracter {
                let v = if nuevo.siguiente.is_empty() { id.clone() } else { nuevo.siguiente.clone() };
                hijo(e, &mut s, "next", &[("val", &v)]);
            }
            // Character properties.
            let mut r = s.hijo("rPr").cloned().unwrap_or_else(|| e.xml_estilos(i, "<w:rPr/>"));
            let poner = |e: &mut Editor, r: &mut Elem, nombres: &[&str], at: &[(&str, String)]| {
                for n in nombres {
                    r.quitar(n);
                    let x = e.xml_estilos(i, &format!("<w:{n} {}/>", at.iter().map(|(k, v)| format!("w:{k}=\"{}\"", ooxml::arbol::escapar(v))).collect::<Vec<_>>().join(" ")));
                    insertar(r, x, ORDEN_R);
                }
            };
            let si = |b: bool| if b { "1".to_string() } else { "0".to_string() };
            if nuevo.fuente != a.fuente && !nuevo.fuente.trim().is_empty() {
                let f = nuevo.fuente.trim().to_string();
                poner(e, &mut r, &["rFonts"], &[("ascii", f.clone()), ("hAnsi", f.clone()), ("eastAsia", f.clone()), ("cs", f)]);
            }
            if (nuevo.tam - a.tam).abs() > 0.01 {
                let t = ((nuevo.tam * 2.).round().clamp(2., 3276.) as i32).to_string();
                poner(e, &mut r, &["sz", "szCs"], &[("val", t)]);
            }
            if nuevo.color != a.color {
                poner(e, &mut r, &["color"], &[("val", nuevo.color.map_or("auto".into(), |c| format!("{c:06X}")))]);
            }
            if nuevo.negrita != a.negrita {
                poner(e, &mut r, &["b", "bCs"], &[("val", si(nuevo.negrita))]);
            }
            if nuevo.cursiva != a.cursiva {
                poner(e, &mut r, &["i", "iCs"], &[("val", si(nuevo.cursiva))]);
            }
            s.quitar("rPr");
            if r.elems().next().is_some() {
                insertar(&mut s, r, ORDEN_ESTILO);
            }
            // Paragraph properties.
            if !caracter {
                let mut q = s.hijo("pPr").cloned().unwrap_or_else(|| e.xml_estilos(i, "<w:pPr/>"));
                let tw = |v: f32| ((v * 20.).round() as i32).to_string();
                let poner = |e: &mut Editor, q: &mut Elem, n: &str, at: &[(&str, String)]| {
                    let mut x = q.hijo(n).cloned().unwrap_or_else(|| e.xml_estilos(i, &format!("<w:{n}/>")));
                    q.quitar(n);
                    for (k, v) in at {
                        x.poner_atr(&format!("{pre}:{k}"), v);
                    }
                    insertar(q, x, ORDEN_P);
                };
                if nuevo.alin != a.alin {
                    let k = match nuevo.alin {
                        Alin::Izquierda => "left",
                        Alin::Centro => "center",
                        Alin::Derecha => "right",
                        Alin::Justificado => "both",
                    };
                    q.quitar("jc");
                    poner(e, &mut q, "jc", &[("val", k.into())]);
                }
                if nuevo.izq != a.izq || nuevo.der != a.der || nuevo.primera != a.primera {
                    let mut x = q.hijo("ind").cloned().unwrap_or_else(|| e.xml_estilos(i, "<w:ind/>"));
                    for k in ["start", "end", "firstLine", "hanging", "firstLineChars", "hangingChars", "leftChars", "rightChars", "startChars", "endChars"] {
                        x.quitar_atr(k);
                    }
                    q.quitar("ind");
                    x.poner_atr(&format!("{pre}:left"), &tw(nuevo.izq));
                    x.poner_atr(&format!("{pre}:right"), &tw(nuevo.der));
                    if nuevo.primera < 0. {
                        x.poner_atr(&format!("{pre}:hanging"), &tw(-nuevo.primera));
                    } else {
                        x.poner_atr(&format!("{pre}:firstLine"), &tw(nuevo.primera));
                    }
                    insertar(&mut q, x, ORDEN_P);
                }
                let mut sp: Vec<(&str, String)> = vec![];
                if nuevo.antes != a.antes {
                    sp.push(("before", tw(nuevo.antes.max(0.))));
                    sp.push(("beforeAutospacing", "0".into()));
                }
                if nuevo.despues != a.despues {
                    sp.push(("after", tw(nuevo.despues.max(0.))));
                    sp.push(("afterAutospacing", "0".into()));
                }
                if nuevo.interlinea != a.interlinea {
                    let (l, regla) = match nuevo.interlinea {
                        Interlinea::Multiple(m) => (((m * 240.).round().max(1.) as i32).to_string(), "auto"),
                        Interlinea::Minimo(m) => (tw(m.max(1.)), "atLeast"),
                        Interlinea::Exacto(m) => (tw(m.max(1.)), "exact"),
                    };
                    sp.push(("line", l));
                    sp.push(("lineRule", regla.into()));
                }
                if !sp.is_empty() {
                    poner(e, &mut q, "spacing", &sp);
                }
                s.quitar("pPr");
                if q.elems().next().is_some() {
                    insertar(&mut s, q, ORDEN_ESTILO);
                }
            }
            e.sust(raiz, k, 1, vec![Hijo::E(s)]);
            Ok(sel)
        })
    }
    /// The style and its ancestors upwards.
    fn cadena_estilo(&mut self, id: &str) -> Vec<String> {
        let Some(n) = self.nodo_estilos() else { return vec![] };
        let mut v: Vec<String> = vec![];
        let mut a = Some(id.to_string());
        while let Some(x) = a.take() {
            if v.contains(&x) || v.len() > 64 {
                break;
            }
            a = n.todos("style").find(|s| s.atr("styleId") == Some(x.as_str())).and_then(|s| s.hijo("basedOn")?.atr("val").map(String::from));
            v.push(x);
        }
        v
    }

    /// Deletes a style created by the user. Whatever used it moves to its base style.
    pub fn borrar_estilo(&mut self, sel: Seleccion, id: &str) -> R<Seleccion> {
        let (_, _, _, s) = self.elem_estilo(id)?;
        if !matches!(s.atr("customStyle").as_deref(), Some("1" | "true")) {
            return Err("Solo se borran los estilos creados a mano".into());
        }
        let base = s.hijo("basedOn").and_then(|b| b.atr("val"));
        let caracter = s.atr("type").as_deref() == Some("character");
        let id = id.to_string();
        self.paso(sel, false, |e| {
            // References in the body and in the other parts.
            let mut cambios: Vec<(u32, usize, Elem)> = vec![];
            let mira = |raiz: &Elem, cambios: &mut Vec<(u32, usize, Elem)>| {
                fn busca(x: &Elem, id: &str, caracter: bool, padre: u32, k: usize, v: &mut Vec<(u32, usize, Elem)>) {
                    let usa = |y: &Elem| y.es(if caracter { "rStyle" } else { "pStyle" }) && y.atr("val").as_deref() == Some(id);
                    // The whole paragraph is replaced, which is what gets read again.
                    if x.es("p") {
                        let mut hay = false;
                        x.recorrer(&mut |y| hay |= usa(y));
                        if hay {
                            v.push((padre, k, x.clone()));
                        }
                        return;
                    }
                    for (j, h) in x.hijos.iter().enumerate() {
                        if let Hijo::E(y) = h {
                            busca(y, id, caracter, x.id, j, v);
                        }
                    }
                }
                busca(raiz, &id, caracter, 0, 0, cambios);
            };
            mira(&e.arbol.raiz, &mut cambios);
            for p in &e.otras {
                if !p.arbol.raiz.es("styles") {
                    mira(&p.arbol.raiz, &mut cambios);
                }
            }
            for (padre, k, mut x) in cambios {
                let pre = x.prefijo().to_string();
                x.recorrer_mut(&mut |y| {
                    let es = y.es(if caracter { "rStyle" } else { "pStyle" });
                    let quita = |h: &Hijo| matches!(h, Hijo::E(z) if z.es(if caracter { "rStyle" } else { "pStyle" }) && z.atr("val").as_deref() == Some(id.as_str()));
                    if !es && y.hijos.iter().any(quita) {
                        match &base {
                            Some(b) if !caracter => {
                                for h in y.hijos.iter_mut() {
                                    if let Hijo::E(z) = h {
                                        if z.es("pStyle") {
                                            z.poner_atr(&format!("{pre}:val"), b);
                                        }
                                    }
                                }
                            }
                            _ => y.hijos.retain(|h| !quita(h)),
                        }
                    }
                });
                e.sust(padre, k, 1, vec![Hijo::E(x)]);
            }
            // Those based on it move to its base.
            let (i, raiz, _, _) = e.elem_estilo(&id)?;
            let hijos: Vec<(usize, Elem)> = e.otras[i].arbol.raiz.hijos.iter().enumerate().filter_map(|(k, h)| if let Hijo::E(s) = h { (s.es("style") && s.elems().any(|b| (b.es("basedOn") || b.es("next")) && b.atr("val").as_deref() == Some(id.as_str()))).then(|| (k, s.clone())) } else { None }).collect();
            for (k, mut s) in hijos {
                let otro = s.atr("styleId").unwrap_or_default();
                for b in s.elems_mut() {
                    if b.atr("val").as_deref() == Some(id.as_str()) {
                        if b.es("basedOn") {
                            match &base {
                                Some(v) => b.poner_atr("w:val", v),
                                None => b.poner_atr("w:val", ""),
                            }
                        } else if b.es("next") {
                            b.poner_atr("w:val", &otro);
                        }
                    }
                }
                s.hijos.retain(|h| !matches!(h, Hijo::E(b) if b.es("basedOn") && b.atr("val").as_deref() == Some("")));
                e.sust(raiz, k, 1, vec![Hijo::E(s)]);
            }
            let (_, raiz, k, _) = e.elem_estilo(&id)?;
            e.sust(raiz, k, 1, vec![]);
            e.cerca(sel.1, None)
        })
    }
}

/// Content of an element written with the `w` prefix.
fn interior_w(e: &Elem) -> String {
    let pre = e.prefijo().to_string();
    let mut o = String::new();
    e.elems().for_each(|y| y.escribir(&mut o));
    if pre == "w" || pre.is_empty() {
        return o;
    }
    o.replace(&format!("<{pre}:"), "<w:").replace(&format!("</{pre}:"), "</w:").replace(&format!(" {pre}:"), " w:")
}
