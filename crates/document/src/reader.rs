use crate::estilos::{alin, lado, sombra, twips, Estilos};
use crate::numeracion::{numero, simbolo, Numeracion};
use crate::*;
use ooxml::xml::Nodo;
use ooxml::{Paquete, Relaciones};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

const EMU: f32 = 12700.;
/// Images already read, per part.
pub type Imagenes = HashMap<String, Option<Arc<Vec<u8>>>>;
/// Parts already parsed, with the identifiers of their elements so they can be edited.
pub type Partes = HashMap<String, Nodo>;
const MAX_ANIDADO: usize = 40;

#[derive(PartialEq)]
enum TipoCampo {
    Pagina,
    Paginas,
    /// Shown with its value of now (`fields`).
    Vivo,
    Otro,
}
struct Campo {
    instr: String,
    /// Already past the separator: what follows is the result.
    resultado: bool,
    tipo: TipoCampo,
    enlace: Option<Arc<str>>,
    /// What a form checkbox or drop-down shows.
    control: Option<String>,
    /// The result saved in the file, for a live field.
    cache: String,
}

/// Style of a VML shape: `width:10pt;height:5pt`.
struct EstiloVml<'a>(HashMap<&'a str, &'a str>);
impl<'a> EstiloVml<'a> {
    fn de(n: &'a Nodo) -> Self {
        EstiloVml(n.atr("style").unwrap_or("").split(';').filter_map(|p| p.split_once(':')).map(|(a, b)| (a.trim(), b.trim())).collect())
    }
    fn es(&self, k: &str, v: &str) -> bool {
        self.0.get(k) == Some(&v)
    }
    /// Number and unit.
    fn partes(&self, k: &str) -> Option<(f32, &'a str)> {
        let v = self.0.get(k)?;
        let i = v.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(v.len());
        Some((v[..i].trim().parse().ok().filter(|x: &f32| x.is_finite())?, &v[i..]))
    }
    /// In points.
    fn medida(&self, k: &str) -> Option<f32> {
        let (x, u) = self.partes(k)?;
        let k = match u {
            "in" => 72.,
            "cm" => 28.3465,
            "mm" => 2.83465,
            "px" => 0.75,
            _ => 1.,
        };
        Some((x * k).clamp(-4000., 4000.))
    }
}
/// Pair of numbers `a,b`.
fn pareja(n: &Nodo, k: &str) -> Option<(f32, f32)> {
    let (a, b) = n.atr(k)?.split_once(',')?;
    let f = |s: &str| s.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<f32>().ok().filter(|x| x.is_finite());
    Some((f(a)?, f(b)?))
}

struct Lec<'a> {
    q: &'a mut Paquete,
    extra: &'a Partes,
    /// Tracked change containing what is being read.
    revision: Option<Arc<Revision>>,
    hay_cambios: bool,
    e: Estilos,
    n: Numeracion,
    rels: Relaciones,
    campos: Vec<Campo>,
    notas: Vec<Nota>,
    /// Note content by (endnote, id), and their relationships.
    origen: HashMap<(bool, String), Nodo>,
    rels_notas: [Relaciones; 2],
    cuenta_notas: [i64; 2],
    formato_notas: [String; 2],
    marca_nota: Option<String>,
    /// Identifier of each comment and its position in the list.
    comentarios: HashMap<String, usize>,
    /// Those that span what is being read.
    abiertos: Vec<String>,
    imagenes: Imagenes,
    avisos: BTreeSet<String>,
    prof: usize,
    en_nota: bool,
    /// Inside deleted text: only field boundaries count.
    borrado: bool,
    /// Of the paragraph being read.
    fuentes: Vec<Fuente>,
}

fn emu(n: &Nodo, k: &str) -> f32 {
    n.num::<f32>(k).filter(|x| x.is_finite()).unwrap_or(0.) / EMU
}

fn compatible(b: &[u8]) -> bool {
    b.starts_with(b"\x89PNG")
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || b.starts_with(b"GIF8")
        || b.starts_with(b"BM")
        || b.starts_with(b"II*\0")
        || b.starts_with(b"MM\0*")
        || b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP")
}

impl Lec<'_> {
    fn avisar(&mut self, s: &str) {
        if self.avisos.len() < 100 {
            self.avisos.insert(s.into());
        }
    }

    fn bloques(&mut self, n: &Nodo, est: &[&Nodo]) -> Vec<Bloque> {
        let mut v = vec![];
        self.prof += 1;
        if self.prof > MAX_ANIDADO {
            self.avisar("contenido demasiado anidado, no visible");
        } else {
            self.bloques_en(n, est, &mut v);
        }
        self.prof -= 1;
        v
    }
    fn bloques_en(&mut self, n: &Nodo, est: &[&Nodo], v: &mut Vec<Bloque>) {
        for x in &n.hijos {
            self.bloque(x, est, v);
        }
    }
    fn bloque(&mut self, x: &Nodo, est: &[&Nodo], v: &mut Vec<Bloque>) {
        match &*x.nombre {
            "p" => {
                let p = self.parrafo(x, est);
                v.push(Bloque::Parrafo(p));
            }
            "tbl" => {
                if let Some(t) = self.tabla(x) {
                    v.push(Bloque::Tabla(t));
                }
            }
            "sdt" => {
                if let Some(c) = x.hijo("sdtContent") {
                    self.bloques_en(c, est, v);
                }
            }
            "ins" | "moveTo" | "customXml" | "smartTag" => self.bloques_en(x, est, v),
            "altChunk" => self.avisar("contenido incrustado no visible"),
            "oMathPara" => {
                let mut p = Parrafo::default();
                let prop = Arc::new(self.e.parrafo(None, est).1);
                p.fin = prop.clone();
                p.prop.alin = Alin::Centro;
                self.ecuacion(x, &prop, &mut p.trozos);
                v.push(Bloque::Parrafo(p));
            }
            _ => {}
        }
    }

    fn ecuacion(&mut self, n: &Nodo, prop: &Arc<PropC>, v: &mut Vec<Trozo>) {
        for (i, (e, id)) in crate::formulas::leer(n).into_iter().enumerate() {
            if i > 0 {
                self.pon(v, prop, Cont::SaltoLinea, 0, false);
            }
            self.pon(v, prop, Cont::Ecuacion(Arc::new(e)), id, false);
        }
    }

    /// Adds content and records which element it comes from.
    fn pon(&mut self, v: &mut Vec<Trozo>, p: &Arc<PropC>, c: Cont, id: u32, texto: bool) {
        let largo = c.largo() as u32;
        if largo > 0 {
            self.fuentes.push(Fuente { id, largo, texto, borrado: self.borrado });
        }
        poner(v, p, c);
    }
    fn parrafo(&mut self, n: &Nodo, est: &[&Nodo]) -> Parrafo {
        let antes = std::mem::take(&mut self.fuentes);
        let vacio = Nodo::default();
        let pp = n.hijo("pPr").unwrap_or(&vacio);
        let id = pp.hijo("pStyle").and_then(|s| s.atr("val"));
        let (mut p, base) = self.e.parrafo(id, est);
        let num_estilo = p.num;
        // The numbering one first, which yields to the paragraph's own indent.
        let mut directa = p.clone();
        self.e.aplicar_p(&mut directa, pp);
        p.num = directa.num;
        if let Some((id, l)) = p.num {
            let l = if p.num == num_estilo && pp.hijo("numPr").is_none() {
                self.n.nivel_de_estilo(id, &p.estilo).unwrap_or(l)
            } else {
                l
            };
            p.num = Some((id, l));
            if let Some(x) = self.n.nivel(id, l).and_then(|n| n.ppr.clone()) {
                let fijo = p.num;
                self.e.aplicar_p(&mut p, &x);
                p.num = fijo;
            }
        }
        let num = p.num;
        self.e.aplicar_p(&mut p, pp);
        p.num = num;
        let mut fin = base.clone();
        let cambio_marca = pp.hijo("rPr").and_then(|r| r.hijo("ins").or(r.hijo("del"))).map(|x| {
            self.hay_cambios = true;
            Arc::new(revision(x, if x.es("ins") { TipoRev::Insertado } else { TipoRev::Borrado }))
        });
        if let Some(r) = pp.hijo("rPr") {
            if let Some(s) = r.hijo("rStyle").and_then(|s| s.atr("val")) {
                self.e.caracter(&mut fin, s);
            }
            self.e.aplicar_c(&mut fin, r);
        }
        let marca = p.num.and_then(|(id, l)| {
            let texto = self.n.siguiente(id, l)?;
            let nv = self.n.nivel(id, l)?.clone();
            let mut c = fin.clone();
            c.subrayado = None;
            if let Some(r) = &nv.rpr {
                self.e.aplicar_c(&mut c, r);
            }
            c.oculto = false;
            if matches!(&*c.fuente, "Symbol" | "Wingdings" | "Wingdings 2" | "Wingdings 3" | "Webdings") {
                c.fuente = base.fuente.clone();
            }
            Some(Marca { texto, prop: c.into(), alin: nv.alin, tab: nv.tab, espacio: nv.espacio })
        });
        let mut trozos = vec![];
        self.contenido(n, &base, None, &mut trozos);
        crate::formulas::ajustar(n, &mut p, &trozos);
        // A field that is never closed would hide the rest of the document.
        if let Some(i) = self.campos.iter().position(|k| !k.resultado || k.tipo != TipoCampo::Otro) {
            let k = self.campos.drain(i..).next();
            self.avisar("campo sin cerrar: puede faltar o sobrar texto");
            let c = Arc::new(base.clone());
            match k.as_ref().map_or(TipoCampo::Otro, |k| tipo_campo(&k.instr)) {
                TipoCampo::Pagina => self.pon(&mut trozos, &c, Cont::NumPagina, 0, false),
                TipoCampo::Paginas => self.pon(&mut trozos, &c, Cont::NumPaginas, 0, false),
                TipoCampo::Vivo => {
                    if let Some(k) = k {
                        self.pon(&mut trozos, &c, campo_vivo(&k.instr, k.cache), 0, false)
                    }
                }
                TipoCampo::Otro => {}
            }
        }
        let fuentes = std::mem::replace(&mut self.fuentes, antes);
        // Only needed for editing.
        let fuentes = if n.id == 0 { vec![] } else { fuentes };
        Parrafo { prop: p, trozos, fin: fin.into(), marca, id: n.id, fuentes, cambio_marca }
    }

    fn contenido(&mut self, n: &Nodo, base: &PropC, enlace: Option<&Arc<str>>, v: &mut Vec<Trozo>) {
        self.prof += 1;
        if self.prof > MAX_ANIDADO {
            self.avisar("contenido demasiado anidado, no visible");
            self.prof -= 1;
            return;
        }
        for x in &n.hijos {
            match &*x.nombre {
                "r" => self.tirada(x, base, enlace, v),
                "commentRangeStart" => {
                    if let Some(i) = x.atr("id").and_then(|i| self.comentarios.get(i)).filter(|i| !self.abiertos.contains(&i.to_string())) {
                        self.abiertos.push(i.to_string());
                    }
                }
                "commentRangeEnd" => {
                    let k = x.atr("id").and_then(|i| self.comentarios.get(i)).map(|i| i.to_string());
                    self.abiertos.retain(|i| Some(i) != k.as_ref());
                }
                "hyperlink" => {
                    let d: Option<Arc<str>> = x
                        .rel("id")
                        .and_then(|i| self.rels.get(i))
                        .map(|r| r.destino.clone())
                        .or_else(|| x.atr("anchor").map(|a| format!("#{a}")))
                        .map(Into::into);
                    self.contenido(x, base, d.as_ref().or(enlace), v);
                }
                "ins" | "moveTo" | "del" | "moveFrom" => {
                    self.hay_cambios = true;
                    let borra = x.es("del") || x.es("moveFrom");
                    let r = Arc::new(revision(x, if borra { TipoRev::Borrado } else { TipoRev::Insertado }));
                    // What is deleted inside something inserted is still deleted.
                    let antes = (self.revision.clone(), self.borrado);
                    if borra || !self.borrado {
                        self.revision = Some(r);
                    }
                    self.borrado |= borra;
                    self.contenido(x, base, enlace, v);
                    (self.revision, self.borrado) = antes;
                }
                "sdt" => {
                    if let Some(c) = x.hijo("sdtContent") {
                        self.contenido(c, base, enlace, v);
                    }
                }
                "smartTag" | "customXml" | "dir" | "bdo" => self.contenido(x, base, enlace, v),
                "fldSimple" => {
                    let i = x.atr("instr").unwrap_or("").to_string();
                    match tipo_campo(&i) {
                        TipoCampo::Otro => self.contenido(x, base, enlace_campo(&i).as_ref().or(enlace), v),
                        t => {
                            let mut c = base.clone();
                            if let Some(r) = x.buscar("rPr") {
                                self.e.aplicar_c(&mut c, r);
                            }
                            let k = match t {
                                TipoCampo::Pagina => Cont::NumPagina,
                                TipoCampo::Vivo => campo_vivo(&i, x.todos("r").flat_map(|r| r.todos("t")).map(|t| t.texto.as_str()).collect()),
                                _ => Cont::NumPaginas,
                            };
                            self.pon(v, &c.into(), k, 0, false);
                        }
                    }
                }
                "oMath" | "oMathPara" => self.ecuacion(x, &Arc::new(base.clone()), v),
                _ => {}
            }
        }
        self.prof -= 1;
    }

    fn tirada(&mut self, n: &Nodo, base: &PropC, enlace: Option<&Arc<str>>, v: &mut Vec<Trozo>) {
        let mut c = base.clone();
        if let Some(r) = n.hijo("rPr") {
            if let Some(s) = r.hijo("rStyle").and_then(|s| s.atr("val")) {
                self.e.caracter(&mut c, s);
            }
            self.e.aplicar_c(&mut c, r);
        }
        if !self.abiertos.is_empty() {
            c.comentario = Some(self.abiertos.join(" ").into());
        }
        c.cambio = self.revision.clone().or_else(|| {
            let x = n.hijo("rPr")?.hijo("rPrChange")?;
            self.hay_cambios = true;
            Some(Arc::new(revision(x, TipoRev::Formato)))
        });
        c.enlace = enlace.cloned().or_else(|| self.campos.iter().rev().find_map(|k| k.enlace.clone()));
        let c = Arc::new(c);
        self.piezas(n, &c, v);
    }

    fn piezas(&mut self, n: &Nodo, c: &Arc<PropC>, v: &mut Vec<Trozo>) {
        for x in &n.hijos {
            match &*x.nombre {
                "fldChar" => match x.atr("fldCharType") {
                    Some("begin") if self.campos.len() < 100 => {
                        self.campos.push(Campo { instr: String::new(), resultado: false, tipo: TipoCampo::Otro, enlace: None, control: x.hijo("ffData").and_then(control), cache: String::new() })
                    }
                    Some("separate") => {
                        if let Some(k) = self.campos.last_mut() {
                            k.resultado = true;
                            k.tipo = tipo_campo(&k.instr);
                            k.enlace = enlace_campo(&k.instr);
                        }
                    }
                    Some("end") => {
                        if let Some(k) = self.campos.pop() {
                            let dentro = self.campos.iter().all(|k| k.resultado && k.tipo == TipoCampo::Otro);
                            match tipo_campo(&k.instr) {
                                _ if self.borrado || c.oculto => {}
                                TipoCampo::Pagina if dentro => self.pon(v, c, Cont::NumPagina, 0, false),
                                TipoCampo::Paginas if dentro => self.pon(v, c, Cont::NumPaginas, 0, false),
                                TipoCampo::Vivo if dentro => self.pon(v, c, campo_vivo(&k.instr, k.cache), 0, false),
                                TipoCampo::Otro if dentro => {
                                    if let Some(t) = k.control {
                                        self.pon(v, c, Cont::Texto(t), 0, false);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                },
                "instrText" | "delInstrText" => {
                    if let Some(k) = self.campos.last_mut().filter(|k| !k.resultado && k.instr.len() < 10_000) {
                        k.instr.push_str(&x.texto);
                    }
                }
                "t" if matches!(self.campos.last(), Some(k) if k.resultado && k.tipo == TipoCampo::Vivo) => {
                    if let Some(k) = self.campos.last_mut().filter(|k| k.cache.len() < 2000) {
                        k.cache.push_str(&x.texto);
                    }
                }
                // Inside the instructions of a field, or the result of one that is recalculated.
                _ if self.campos.iter().any(|k| !k.resultado || k.tipo != TipoCampo::Otro) => {}
                "delText" if self.borrado && !c.oculto => self.pon(v, c, Cont::Texto(x.texto.clone()), x.id, true),
                "tab" if self.borrado && !c.oculto => self.pon(v, c, Cont::Tab, x.id, false),
                _ if c.oculto || self.borrado => {}
                "t" => self.pon(v, c, Cont::Texto(x.texto.clone()), x.id, true),
                "tab" | "ptab" => self.pon(v, c, Cont::Tab, x.id, false),
                "br" => {
                    let k = match x.atr("type") {
                        Some("page") => Cont::SaltoPagina,
                        Some("column") => Cont::SaltoColumna,
                        _ => Cont::SaltoLinea,
                    };
                    self.pon(v, c, k, x.id, false)
                }
                "cr" => self.pon(v, c, Cont::SaltoLinea, x.id, false),
                "noBreakHyphen" => self.pon(v, c, Cont::Texto("\u{2011}".into()), x.id, false),
                "softHyphen" => {}
                "sym" => {
                    let k = x.atr("char").and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32);
                    if let Some(k) = k {
                        let k = if (k as u32) < 0x100 { char::from_u32(0xF000 + k as u32).unwrap_or(k) } else { k };
                        self.pon(v, c, Cont::Texto(simbolo(k).into()), x.id, false);
                    }
                }
                "footnoteReference" | "endnoteReference" => {
                    if let Some(i) = x.atr("id") {
                        self.nota(x.es("endnoteReference"), i.to_string(), c, v, matches!(x.atr("customMarkFollows"), Some("1" | "true" | "on")), x.id);
                    }
                }
                "footnoteRef" | "endnoteRef" => {
                    if let Some(m) = self.marca_nota.clone() {
                        self.pon(v, c, Cont::Texto(m), 0, false);
                    }
                }
                "drawing" => {
                    for a in &x.hijos {
                        if let Some(o) = self.dibujo(a) {
                            self.pon(v, c, Cont::Objeto(o.into()), x.id, false);
                        }
                    }
                }
                "AlternateContent" => {
                    let o = x.hijo("Choice").filter(|o| o.buscar("drawing").is_some()).or(x.hijo("Fallback")).or(x.hijo("Choice"));
                    if let Some(o) = o {
                        self.piezas(o, c, v);
                    }
                }
                "pict" | "object" => {
                    if let Some(o) = self.vml(x) {
                        self.pon(v, c, Cont::Objeto(o.into()), x.id, false);
                    }
                }
                "ruby" => {
                    if let Some(b) = x.hijo("rubyBase") {
                        b.todos("r").for_each(|r| self.piezas(r, c, v));
                    }
                }
                _ => {}
            }
        }
    }

    fn nota(&mut self, fin: bool, id: String, c: &Arc<PropC>, v: &mut Vec<Trozo>, marca_propia: bool, nodo: u32) {
        if self.en_nota {
            return;
        }
        let Some(n) = self.origen.remove(&(fin, id)) else { return };
        let k = fin as usize;
        let marca = if marca_propia {
            String::new()
        } else {
            self.cuenta_notas[k] += 1;
            numero(self.cuenta_notas[k], &self.formato_notas[k])
        };
        let rels = std::mem::replace(&mut self.rels, self.rels_notas[k].clone());
        let campos = std::mem::take(&mut self.campos);
        self.marca_nota = Some(marca.clone());
        self.en_nota = true;
        // The note is another text: it is not inside the comments or changes of its reference.
        let abiertos = std::mem::take(&mut self.abiertos);
        let revision = self.revision.take();
        let bloques = self.bloques(&n, &[]);
        (self.abiertos, self.revision) = (abiertos, revision);
        self.en_nota = false;
        self.marca_nota = None;
        self.campos = campos;
        self.rels = rels;
        self.notas.push(Nota { marca, bloques, final_: fin, id: n.atr("id").unwrap_or("").to_string() });
        self.pon(v, c, Cont::Nota(self.notas.len() - 1), nodo, false);
    }

    fn imagen(&mut self, id: &str) -> Dibujo {
        let Some(r) = self.rels.get(id).cloned() else { return Dibujo::Hueco("Imagen no encontrada".into()) };
        if r.externa {
            self.avisar("imagen externa no descargada");
            return Dibujo::Hueco("Imagen externa".into());
        }
        if !self.imagenes.contains_key(&r.destino) {
            let b = self.q.parte(&r.destino).ok().filter(|b| compatible(b)).map(Arc::new);
            self.imagenes.insert(r.destino.clone(), b);
        }
        match &self.imagenes[&r.destino] {
            Some(d) => Dibujo::Imagen { datos: d.clone(), recorte: [0.; 4] },
            None => {
                let ext = r.destino.rsplit('.').next().unwrap_or("").to_uppercase();
                self.avisar(&format!("imagen {ext} no compatible"));
                Dibujo::Hueco(format!("Imagen {ext} no compatible"))
            }
        }
    }

    fn pic(&mut self, n: &Nodo) -> Dibujo {
        let f = n.hijo("blipFill");
        let Some(id) = f.and_then(|f| f.hijo("blip")).and_then(|b| b.rel("embed").or(b.rel("link"))) else {
            return Dibujo::Hueco("Imagen".into());
        };
        let mut d = self.imagen(id);
        let washout = f.and_then(|f| f.hijo("blip")).is_some_and(crate::watermark::washed_dml);
        if let (Dibujo::Imagen { recorte, .. }, Some(s)) = (&mut d, f.and_then(|f| f.hijo("srcRect"))) {
            for (i, k) in ["l", "t", "r", "b"].iter().enumerate() {
                recorte[i] = (s.num::<f32>(k).filter(|x| x.is_finite()).unwrap_or(0.) / 100_000.).clamp(0., 0.95);
            }
        }
        // With a border, it goes inside a frame.
        let ln = n.ruta(&["spPr", "ln"]);
        let color = ln.and_then(|l| l.hijo("solidFill")).and_then(|f| self.e.tema.color_dml(f));
        if let (Some(c), false) = (color, matches!(d, Dibujo::Hueco(_))) {
            let g = ln.and_then(|l| l.num::<f32>("w")).filter(|w| w.is_finite()).map_or(0.75, |w| (w / EMU).clamp(0.25, 50.));
            return Dibujo::Figura { geometria: "rect".into(), fondo: None, borde: Some((g, c)), dentro: Some(Box::new(d)) };
        }
        if washout {
            return Dibujo::Washout(Box::new(d));
        }
        d
    }

    fn forma(&mut self, n: &Nodo) -> Dibujo {
        let sp = n.hijo("spPr");
        let t = self.e.tema.clone();
        let sin = |p: Option<&Nodo>| p.is_some_and(|s| s.hijo("noFill").is_some());
        let estilo = |k: &str| n.ruta(&["style", k]).filter(|x| x.atr("idx") != Some("0")).and_then(|f| t.color_dml(f));
        let ln = sp.and_then(|s| s.hijo("ln"));
        let fondo = sp
            .and_then(|s| s.hijo("solidFill"))
            .and_then(|f| t.color_dml(f))
            .or_else(|| sp.and_then(|s| s.ruta(&["gradFill", "gsLst", "gs"])).and_then(|f| t.color_dml(f)))
            .or_else(|| if sin(sp) { None } else { estilo("fillRef") });
        let color = ln.and_then(|l| l.hijo("solidFill")).and_then(|f| t.color_dml(f)).or_else(|| if sin(ln) { None } else { estilo("lnRef") });
        let grosor = ln.and_then(|l| l.num::<f32>("w")).filter(|w| w.is_finite()).map_or(0.75, |w| (w / EMU).clamp(0.25, 50.));
        let geo = sp.and_then(|s| s.hijo("prstGeom")).and_then(|g| g.atr("prst")).unwrap_or("rect");
        if matches!(geo, "line" | "straightConnector1") || geo.contains("Connector") {
            let sube = sp.and_then(|s| s.hijo("xfrm")).is_some_and(|x| {
                let si = |k: &str| matches!(x.atr(k), Some("1" | "true"));
                si("flipV") != si("flipH")
            });
            return Dibujo::Linea { grosor, color: color.unwrap_or(0), sube };
        }
        let cuerpo = n.hijo("bodyPr");
        let m = |k: &str, d: f32| cuerpo.filter(|c| c.atr(k).is_some()).map_or(d, |c| emu(c, k)).clamp(0., 200.);
        let margen = [m("tIns", 3.6), m("rIns", 7.2), m("bIns", 3.6), m("lIns", 7.2)];
        let bloques = match n.ruta(&["txbx", "txbxContent"]) {
            Some(x) => {
                let campos = std::mem::take(&mut self.campos);
                let color = n.ruta(&["style", "fontRef"]).and_then(|f| t.color_dml(f));
                let mut b = self.bloques(x, &[]);
                self.campos = campos;
                if let Some(c) = color {
                    colorear(&mut b, c);
                }
                b
            }
            None => vec![],
        };
        // Shapes that are neither a rectangle nor an ellipse carry their outline separately.
        if !matches!(geo, "rect" | "ellipse" | "") {
            let caja = Dibujo::Caja { bloques, fondo: None, borde: None, margen, vertical: vertical_caja(cuerpo), elipse: false };
            return Dibujo::Figura { geometria: geo.into(), fondo, borde: color.map(|c| (grosor, c)), dentro: Some(Box::new(caja)) };
        }
        Dibujo::Caja {
            bloques,
            fondo,
            borde: color.map(|c| (grosor, c)),
            margen,
            vertical: vertical_caja(cuerpo),
            elipse: geo == "ellipse",
        }
    }

    fn grupo(&mut self, n: &Nodo, w: f32, h: f32) -> Dibujo {
        self.prof += 1;
        let mut v = vec![];
        let x = n.hijo("grpSpPr").and_then(|g| g.hijo("xfrm"));
        let par = |x: Option<&Nodo>, k: &str, a: &str, b: &str| {
            x.and_then(|x| x.hijo(k)).map_or((0., 0.), |q| (emu(q, a), emu(q, b)))
        };
        let (ox, oy) = par(x, "chOff", "x", "y");
        let (cw, ch) = par(x, "chExt", "cx", "cy");
        let (ex, ey) = (if cw > 0. { w / cw } else { 1. }, if ch > 0. { h / ch } else { 1. });
        if self.prof > MAX_ANIDADO {
            self.avisar("contenido demasiado anidado, no visible");
        } else {
            for s in &n.hijos {
                let xf = match &*s.nombre {
                    "wsp" | "pic" | "sp" => s.ruta(&["spPr", "xfrm"]),
                    "grpSp" | "wgp" => s.ruta(&["grpSpPr", "xfrm"]),
                    "graphicFrame" => s.hijo("xfrm"),
                    _ => continue,
                };
                let (a, b) = par(xf, "off", "x", "y");
                let (pw, ph) = par(xf, "ext", "cx", "cy");
                let caja = [(a - ox) * ex, (b - oy) * ey, pw * ex, ph * ey];
                let d = match &*s.nombre {
                    "wsp" | "sp" => self.forma(s),
                    "pic" => self.pic(s),
                    "graphicFrame" => self.grafico(s),
                    _ => self.grupo(s, caja[2], caja[3]),
                };
                v.push((caja, d));
            }
        }
        self.prof -= 1;
        Dibujo::Grupo(v)
    }

    fn grafico(&mut self, n: &Nodo) -> Dibujo {
        let r = n.buscar("chart").and_then(|c| c.rel("id")).and_then(|i| self.rels.get(i)).map(|r| r.destino.clone());
        match r.and_then(|r| self.q.xml(&r).ok()) {
            Some(x) => {
                let g = ooxml::grafico::leer(&x, &self.e.tema);
                g.avisos.iter().for_each(|a| self.avisar(a));
                Dibujo::Grafico(g.into())
            }
            None => {
                let s = if n.buscar("relIds").is_some() { "SmartArt" } else { "Objeto no compatible" };
                self.avisar(&format!("{s}: no visible"));
                Dibujo::Hueco(s.into())
            }
        }
    }

    fn dibujo(&mut self, a: &Nodo) -> Option<Objeto> {
        let anclado = match &*a.nombre {
            "inline" => false,
            "anchor" => true,
            _ => return None,
        };
        let ext = a.hijo("extent")?;
        let (w, h) = (emu(ext, "cx").clamp(0., 4000.), emu(ext, "cy").clamp(0., 4000.));
        let g = a.ruta(&["graphic", "graphicData"])?;
        let dibujo = if let Some(p) = g.hijo("pic") {
            self.pic(p)
        } else if let Some(s) = g.hijo("wsp") {
            self.forma(s)
        } else if let Some(s) = g.hijo("wgp") {
            self.grupo(s, w, h)
        } else {
            self.grafico(g)
        };
        let ancla = anclado.then(|| {
            let pos = |k: &str, d: Respecto| {
                let Some(p) = a.hijo(k) else { return (d, Donde::Desplazado(0.)) };
                let r = match p.atr("relativeFrom").unwrap_or("") {
                    "page" => Respecto::Pagina,
                    "margin" => Respecto::Margen,
                    x if x.ends_with("Margin") => Respecto::Pagina,
                    _ => Respecto::Texto,
                };
                let x = if let Some(al) = p.hijo("align") {
                    Donde::Alineado(match al.texto.trim() {
                        "center" => 0.5,
                        "right" | "bottom" | "outside" => 1.,
                        _ => 0.,
                    })
                } else {
                    let v = p.hijo("posOffset").and_then(|o| o.texto.trim().parse::<f32>().ok()).filter(|x| x.is_finite());
                    Donde::Desplazado((v.unwrap_or(0.) / EMU).clamp(-4000., 4000.))
                };
                (r, x)
            };
            let aj = if a.hijo("wrapTopAndBottom").is_some() {
                Ajuste::ArribaAbajo
            } else if ["wrapSquare", "wrapTight", "wrapThrough"].iter().any(|k| a.hijo(k).is_some()) {
                Ajuste::Cuadrado
            } else {
                Ajuste::Ninguno
            };
            let d = |k: &str| emu(a, k).clamp(0., 500.);
            Ancla {
                h: pos("positionH", Respecto::Texto),
                v: pos("positionV", Respecto::Texto),
                ajuste: aj,
                detras: matches!(a.atr("behindDoc"), Some("1" | "true")),
                distancia: [d("distT"), d("distR"), d("distB"), d("distL")],
            }
        });
        Some(Objeto { ancho: w, alto: h, ancla, dibujo })
    }

    /// Old drawings (VML).
    fn vml(&mut self, n: &Nodo) -> Option<Objeto> {
        let es = |x: &Nodo| matches!(&*x.nombre, "shape" | "rect" | "roundrect" | "oval" | "line" | "group");
        let s = n.hijos.iter().find(|x| es(x)).or_else(|| {
            let mut r = None;
            n.recorrer(&mut |x| {
                if r.is_none() && es(x) {
                    r = Some(x);
                }
            });
            r
        })?;
        let estilo = EstiloVml::de(s);
        if estilo.es("visibility", "hidden") {
            return None;
        }
        if s.atr("hr").is_some() {
            return Some(Objeto { ancho: 450., alto: 2., ancla: None, dibujo: Dibujo::Linea { grosor: 1., color: 0xA0A0A0, sube: false } });
        }
        let (w, h) = (estilo.medida("width").unwrap_or(0.).max(0.), estilo.medida("height").unwrap_or(0.).max(0.));
        let dibujo = if s.es("group") { self.grupo_vml(s, w, h) } else { self.forma_vml(s, n.es("object"))? };
        if w <= 0. || h <= 0. {
            return None;
        }
        let ancla = estilo.es("position", "absolute").then(|| {
            let eje = |p: &str, rel: &str, d: &str| {
                let r = match estilo.0.get(rel).copied() {
                    Some("page") => Respecto::Pagina,
                    Some("margin") => Respecto::Margen,
                    _ => Respecto::Texto,
                };
                let x = match estilo.0.get(p).copied() {
                    Some("center") => Donde::Alineado(0.5),
                    Some("right" | "bottom") => Donde::Alineado(1.),
                    Some("left" | "top") => Donde::Alineado(0.),
                    _ => Donde::Desplazado(estilo.medida(d).unwrap_or(0.)),
                };
                (r, x)
            };
            Ancla {
                h: eje("mso-position-horizontal", "mso-position-horizontal-relative", "margin-left"),
                v: eje("mso-position-vertical", "mso-position-vertical-relative", "margin-top"),
                ajuste: match s.hijo("wrap").and_then(|w| w.atr("type")) {
                    Some("square" | "tight" | "through") => Ajuste::Cuadrado,
                    Some("topAndBottom") => Ajuste::ArribaAbajo,
                    _ => Ajuste::Ninguno,
                },
                detras: estilo.0.get("z-index").is_some_and(|z| z.starts_with('-')),
                distancia: [0., 9., 0., 9.],
            }
        });
        Some(Objeto { ancho: w, alto: h, ancla, dibujo })
    }

    /// Content of a VML shape, without its size.
    fn forma_vml(&mut self, s: &Nodo, incrustado: bool) -> Option<Dibujo> {
        let no = |k: &str| matches!(s.atr(k), Some("f" | "false"));
        let col = |k: &str, d| s.atr(k).and_then(|c| ooxml::tema::hex(c.split(' ').next()?)).unwrap_or(d);
        if let Some(i) = s.hijo("imagedata") {
            if let Some(id) = i.rel("id") {
                return Some(crate::watermark::washed_vml(s, i, self.imagen(id)));
            }
        }
        if let Some(t) = s.buscar("txbxContent") {
            let campos = std::mem::take(&mut self.campos);
            let bloques = self.bloques(t, &[]);
            self.campos = campos;
            return Some(Dibujo::Caja {
                bloques,
                fondo: (!no("filled")).then(|| col("fillcolor", 0xFFFFFF)),
                borde: (!no("stroked")).then(|| (0.75, col("strokecolor", 0))),
                margen: [3.6, 7.2, 3.6, 7.2],
                vertical: Vertical::Arriba,
                elipse: s.es("oval"),
            });
        }
        if let Some(t) = s.hijo("textpath").filter(|t| t.atr("string").is_some()) {
            return Some(Dibujo::Rotulo(Arc::new(rotulo_vml(s, t))));
        }
        if incrustado {
            self.avisar("objeto incrustado no visible");
            return Some(Dibujo::Hueco("Objeto incrustado".into()));
        }
        self.avisar("forma antigua no visible");
        None
    }

    /// The shapes of a group are in `coordsize` units, not in points.
    fn grupo_vml(&mut self, g: &Nodo, w: f32, h: f32) -> Dibujo {
        let mut v = vec![];
        self.prof += 1;
        if self.prof > MAX_ANIDADO {
            self.avisar("contenido demasiado anidado, no visible");
        } else {
            let (cw, ch) = pareja(g, "coordsize").filter(|c| c.0 > 0. && c.1 > 0.).unwrap_or((1000., 1000.));
            let (ox, oy) = pareja(g, "coordorigin").unwrap_or((0., 0.));
            let (ex, ey) = (w / cw, h / ch);
            for s in &g.hijos {
                let e = EstiloVml::de(s);
                let m = |k: &str| e.partes(k).map_or(0., |p| p.0);
                let l = |x: f32| if x.is_finite() { x.clamp(-4000., 4000.) } else { 0. };
                let c = [l((m("left") - ox) * ex), l((m("top") - oy) * ey), l(m("width") * ex), l(m("height") * ey)];
                let d = match &*s.nombre {
                    "group" => Some(self.grupo_vml(s, c[2], c[3])),
                    "shape" | "rect" | "roundrect" | "oval" => self.forma_vml(s, false),
                    "line" => {
                        self.avisar("forma antigua no visible");
                        None
                    }
                    _ => None,
                };
                if let Some(d) = d.filter(|_| c[2] > 0. && c[3] > 0.) {
                    v.push((c, d));
                }
            }
        }
        self.prof -= 1;
        Dibujo::Grupo(v)
    }

    fn tabla(&mut self, n: &Nodo) -> Option<Tabla> {
        self.prof += 1;
        let t = if self.prof > MAX_ANIDADO { None } else { self.tabla_en(n) };
        self.prof -= 1;
        t
    }

    fn tabla_en(&mut self, n: &Nodo) -> Option<Tabla> {
        let vacio = Nodo::default();
        let tp = n.hijo("tblPr").unwrap_or(&vacio);
        let id = tp.hijo("tblStyle").and_then(|s| s.atr("val")).map(String::from).or(self.e.def_tabla.clone());
        let cadena: Vec<Nodo> = id.map(|i| self.e.cadena(&i).into_iter().cloned().collect()).unwrap_or_default();
        let tema = self.e.tema.clone();
        // Borders: top, right, bottom, left, inside horizontal, inside vertical.
        const LADOS: [&str; 6] = ["top", "right", "bottom", "left", "insideH", "insideV"];
        let leer_bordes = |b: Option<&Nodo>, d: &mut [Option<Lado>; 6]| {
            let Some(b) = b else { return };
            for (i, k) in LADOS.iter().enumerate() {
                let alt = match i {
                    1 => "end",
                    3 => "start",
                    _ => k,
                };
                if let Some(l) = lado(b.hijo(k).or(b.hijo(alt)), &tema) {
                    d[i] = l;
                }
            }
        };
        let leer_margen = |m: Option<&Nodo>, d: &mut [f32; 4]| {
            let Some(m) = m else { return };
            for (i, (k, alt)) in [("top", "top"), ("right", "end"), ("bottom", "bottom"), ("left", "start")].iter().enumerate() {
                if let Some(w) = m.hijo(k).or(m.hijo(alt)).and_then(|x| twips(x, "w")) {
                    d[i] = w.clamp(0., 200.);
                }
            }
        };
        let mut bt = [None; 6];
        let mut margen = [0., 5.4, 0., 5.4];
        let (mut filas_banda, mut cols_banda) = (1usize, 1usize);
        for s in &cadena {
            if let Some(p) = s.hijo("tblPr") {
                leer_bordes(p.hijo("tblBorders"), &mut bt);
                leer_margen(p.hijo("tblCellMar"), &mut margen);
                let b = |k: &str| p.hijo(k).and_then(|x| x.num::<usize>("val"));
                filas_banda = b("tblStyleRowBandSize").unwrap_or(filas_banda);
                cols_banda = b("tblStyleColBandSize").unwrap_or(cols_banda);
            }
        }
        leer_bordes(tp.hijo("tblBorders"), &mut bt);
        leer_margen(tp.hijo("tblCellMar"), &mut margen);
        let look = tp.hijo("tblLook");
        let bits = look.and_then(|l| l.atr("val")).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(0x04A0);
        let mira = |k: &str, bit: u32| look.and_then(|l| l.atr(k)).map_or(bits & bit != 0, |v| v == "1" || v == "true");
        let (pf, uf, pc, uc) = (mira("firstRow", 0x20), mira("lastRow", 0x40), mira("firstColumn", 0x80), mira("lastColumn", 0x100));
        let (bh, bv) = (!mira("noHBand", 0x200), !mira("noVBand", 0x400));
        let rejilla: Vec<f32> = n
            .hijo("tblGrid")
            .map(|g| g.todos("gridCol").take(500).map(|c| twips(c, "w").unwrap_or(0.).max(0.)).collect())
            .unwrap_or_default();
        let mut trs: Vec<&Nodo> = vec![];
        fn juntar<'a>(n: &'a Nodo, k: &str, v: &mut Vec<&'a Nodo>) {
            for x in &n.hijos {
                if x.es(k) {
                    v.push(x);
                } else if matches!(&*x.nombre, "sdt" | "sdtContent" | "ins" | "customXml") {
                    juntar(x, k, v);
                }
            }
        }
        juntar(n, "tr", &mut trs);
        let mut filas: Vec<Fila> = vec![];
        let nf = trs.len();
        for (fi, tr) in trs.into_iter().enumerate() {
            let trp = tr.hijo("trPr").unwrap_or(&vacio);
            let v = |k: &str| trp.hijo(k).and_then(|x| x.num::<usize>("val")).unwrap_or(0).min(500);
            if trp.hijo("del").is_some() {
                self.avisar("control de cambios mostrado como aceptado");
                continue;
            }
            let mut f = Fila {
                antes: v("gridBefore"),
                alto: trp.hijo("trHeight").and_then(|h| twips(h, "val")).unwrap_or(0.).max(0.),
                exacto: trp.hijo("trHeight").and_then(|h| h.atr("hRule")) == Some("exact"),
                cabecera: trp.hijo("tblHeader").is_some_and(|x| x.activo()),
                no_partir: trp.hijo("cantSplit").is_some_and(|x| x.activo()),
                celdas: vec![],
            };
            let mut tcs = vec![];
            juntar(tr, "tc", &mut tcs);
            let nc = tcs.len();
            let mut col = f.antes;
            for (ci, tc) in tcs.into_iter().enumerate() {
                let tcp = tc.hijo("tcPr").unwrap_or(&vacio);
                let columnas = tcp.hijo("gridSpan").and_then(|x| x.num::<usize>("val")).unwrap_or(1).clamp(1, 500);
                let mut cond: Vec<&str> = vec!["wholeTable"];
                let fb = fi.saturating_sub(pf as usize) / filas_banda.max(1);
                let cb = col.saturating_sub(pc as usize) / cols_banda.max(1);
                if bv {
                    cond.push(if cb % 2 == 0 { "band1Vert" } else { "band2Vert" });
                }
                if bh {
                    cond.push(if fb % 2 == 0 { "band1Horz" } else { "band2Horz" });
                }
                if pc && ci == 0 {
                    cond.push("firstCol");
                }
                if uc && ci + 1 == nc {
                    cond.push("lastCol");
                }
                if pf && fi == 0 {
                    cond.truncate(1);
                    cond.push("firstRow");
                }
                if uf && fi + 1 == nf {
                    cond.push("lastRow");
                }
                let mut capas: Vec<&Nodo> = cadena.iter().collect();
                for k in &cond {
                    for s in &cadena {
                        capas.extend(s.todos("tblStylePr").filter(|x| x.atr("type") == Some(k)));
                    }
                }
                let (arriba, abajo, izda, dcha) = (fi == 0, fi + 1 == nf, ci == 0, ci + 1 == nc);
                let mut b: Bordes = [
                    if arriba { bt[0] } else { bt[4] },
                    if dcha { bt[1] } else { bt[5] },
                    if abajo { bt[2] } else { bt[4] },
                    if izda { bt[3] } else { bt[5] },
                ];
                let mut fondo = None;
                let mut mc = margen;
                let mut vertical = Vertical::Arriba;
                let mut aplicar = |p: &Nodo| {
                    if let Some(x) = p.hijo("tcBorders") {
                        for (i, (k, alt)) in [("top", "top"), ("right", "end"), ("bottom", "bottom"), ("left", "start")].iter().enumerate() {
                            if let Some(l) = lado(x.hijo(k).or(x.hijo(alt)), &tema) {
                                b[i] = l;
                            }
                        }
                    }
                    if let Some(s) = p.hijo("shd") {
                        fondo = sombra(s, &tema);
                    }
                    leer_margen(p.hijo("tcMar"), &mut mc);
                    match p.hijo("vAlign").and_then(|v| v.atr("val")) {
                        Some("center") => vertical = Vertical::Centro,
                        Some("bottom") => vertical = Vertical::Abajo,
                        Some("top") => vertical = Vertical::Arriba,
                        _ => {}
                    }
                };
                capas.iter().filter_map(|c| c.hijo("tcPr")).for_each(&mut aplicar);
                aplicar(tcp);
                let union = match tcp.hijo("vMerge") {
                    None => UnionV::No,
                    Some(m) if m.atr("val") == Some("restart") => UnionV::Inicio,
                    Some(_) => UnionV::Sigue,
                };
                let bloques = self.bloques(tc, &capas);
                if tcp.hijo("textDirection").and_then(|t| t.atr("val")).is_some_and(|t| t != "lrTb") {
                    self.avisar("texto vertical de tabla mostrado en horizontal");
                }
                f.celdas.push(Celda {
                    columnas,
                    union,
                    bloques,
                    fondo,
                    bordes: b,
                    margen: mc,
                    vertical,
                    ancho: tcp.hijo("tcW").filter(|w| w.atr("type") == Some("dxa")).and_then(|w| twips(w, "w")).filter(|w| *w > 0.),
                });
                col += columnas;
            }
            filas.push(f);
        }
        if filas.iter().all(|f| f.celdas.is_empty()) {
            return None;
        }
        if tp.hijo("tblpPr").is_some() {
            self.avisar("tabla flotante colocada en el texto");
        }
        let w = tp.hijo("tblW");
        let ancho = match w.and_then(|w| w.atr("type")) {
            Some("dxa") => w.and_then(|w| twips(w, "w")).filter(|w| *w > 0.).map_or(AnchoT::Auto, AnchoT::Puntos),
            Some("pct") => {
                let v = w.and_then(|w| w.atr("w")).unwrap_or("");
                let k = match v.strip_suffix('%') {
                    Some(p) => p.parse::<f32>().map(|p| p / 100.),
                    None => v.parse::<f32>().map(|p| p / 5000.),
                };
                k.ok().filter(|k| *k > 0. && k.is_finite()).map_or(AnchoT::Auto, |k| AnchoT::Fraccion(k.min(3.)))
            }
            _ => AnchoT::Auto,
        };
        Some(Tabla {
            rejilla,
            filas,
            alin: tp.hijo("jc").and_then(|j| j.atr("val")).map(alin).unwrap_or_default(),
            sangria: tp.hijo("tblInd").and_then(|i| twips(i, "w")).unwrap_or(0.),
            ancho,
            fija: tp.hijo("tblLayout").and_then(|l| l.atr("type")) == Some("fixed"),
        })
    }

    fn seccion(&mut self, n: &Nodo, ant: Option<&Seccion>, zonas: &mut HashMap<String, Arc<Vec<Bloque>>>) -> Seccion {
        let mut s = Seccion::default();
        if let Some(a) = ant {
            s.cabeceras = a.cabeceras.clone();
            s.pies = a.pies.clone();
        }
        s.inicio = match n.hijo("type").and_then(|t| t.atr("val")) {
            Some("continuous") => Inicio::Continua,
            Some("evenPage") => Inicio::Par,
            Some("oddPage") => Inicio::Impar,
            _ => Inicio::Pagina,
        };
        if let Some(p) = n.hijo("pgSz") {
            s.ancho = twips(p, "w").unwrap_or(s.ancho).clamp(36., 3000.);
            s.alto = twips(p, "h").unwrap_or(s.alto).clamp(36., 3000.);
        }
        if let Some(m) = n.hijo("pgMar") {
            let g = twips(m, "gutter").unwrap_or(0.).max(0.);
            for (i, k) in ["top", "right", "bottom", "left"].iter().enumerate() {
                s.margen[i] = twips(m, k).unwrap_or(72.).abs();
            }
            s.margen[3] += g;
            s.dist_cabecera = twips(m, "header").unwrap_or(36.).max(0.);
            s.dist_pie = twips(m, "footer").unwrap_or(36.).max(0.);
        }
        // Impossible margins: there is always room left for the text.
        if s.margen[1] + s.margen[3] > s.ancho - 20. {
            s.margen[1] = 10f32.min(s.ancho / 10.);
            s.margen[3] = s.margen[1];
        }
        if s.margen[0] + s.margen[2] > s.alto - 20. {
            s.margen[0] = 10f32.min(s.alto / 10.);
            s.margen[2] = s.margen[0];
        }
        if let Some(c) = n.hijo("cols") {
            s.columnas = c.num::<usize>("num").unwrap_or(1).clamp(1, 12);
            s.entre_columnas = twips(c, "space").unwrap_or(36.).clamp(0., 200.);
            s.linea_columnas = matches!(c.atr("sep"), Some("1" | "true" | "on"));
            s.column_widths = crate::typography::column_widths(c);
        }
        if let Some(b) = n.hijo("pgBorders") {
            for (i, k) in ["top", "right", "bottom", "left"].iter().enumerate() {
                s.bordes[i] = crate::estilos::lado(b.hijo(k), &self.e.tema).flatten();
            }
            s.bordes_texto = b.atr("offsetFrom") != Some("page");
        }
        s.primera_distinta = n.hijo("titlePg").is_some_and(|t| t.activo());
        s.line_numbers = n.hijo("lnNumType").and_then(crate::typography::line_numbers);
        if let Some(p) = n.hijo("pgNumType") {
            s.num_inicial = p.num("start");
            if let Some(f) = p.atr("fmt") {
                s.num_formato = f.into();
            }
        }
        s.vertical = match n.hijo("vAlign").and_then(|v| v.atr("val")) {
            Some("center") => Vertical::Centro,
            Some("bottom") => Vertical::Abajo,
            _ => Vertical::Arriba,
        };
        for x in &n.hijos {
            let pie = match &*x.nombre {
                "headerReference" => false,
                "footerReference" => true,
                _ => continue,
            };
            let i = match x.atr("type") {
                Some("first") => 1,
                Some("even") => 2,
                _ => 0,
            };
            let Some(r) = x.rel("id").and_then(|i| self.rels.get(i)).map(|r| r.destino.clone()) else { continue };
            let z = match zonas.get(&r) {
                Some(z) => z.clone(),
                None => {
                    let b = match self.extra.get(&r).cloned().map(Ok).unwrap_or_else(|| self.q.xml(&r)) {
                        Ok(h) => {
                            let nuevas = self.q.relaciones(&r);
                            let ant = std::mem::replace(&mut self.rels, nuevas);
                            let campos = std::mem::take(&mut self.campos);
                            let b = self.bloques(&h, &[]);
                            self.campos = campos;
                            self.rels = ant;
                            b
                        }
                        Err(_) => {
                            self.avisar("no se pudo leer una cabecera o un pie");
                            vec![]
                        }
                    };
                    let z = Arc::new(b);
                    zonas.insert(r, z.clone());
                    z
                }
            };
            let lista = if pie { &mut s.pies } else { &mut s.cabeceras };
            lista[i] = Some(z);
        }
        s
    }
}

/// A VML text path (`v:textpath`): Word's watermarks and old WordArt.
fn rotulo_vml(s: &Nodo, t: &Nodo) -> Rotulo {
    let estilo = EstiloVml::de(s);
    let texto: String = t.atr("string").unwrap_or("").chars().filter(|c| !c.is_control()).take(500).collect();
    let fuente = EstiloVml::de(t).0.get("font-family").map(|f| f.trim_matches(['"', '\'', ' '])).filter(|f| !f.is_empty()).unwrap_or("Calibri").to_string();
    let color = s.atr("fillcolor").and_then(color_vml).unwrap_or(0xC0C0C0);
    let opacidad = s.hijo("fill").and_then(|f| f.atr("opacity")).and_then(fraccion_vml).unwrap_or(1.).clamp(0., 1.);
    let giro = estilo.0.get("rotation").and_then(|r| r.trim_end_matches("fd").parse::<f32>().ok()).filter(|g| g.is_finite()).unwrap_or(0.);
    let marca_agua = s.atr("id").is_some_and(|i| i.starts_with("PowerPlusWaterMarkObject")) || estilo.es("mso-position-horizontal", "center") && estilo.es("mso-position-vertical", "center");
    Rotulo { texto, fuente: fuente.into(), color, opacidad, giro: { let g = (-giro).rem_euclid(360.); if g > 180. { g - 360. } else { g } }, marca_agua }
}
/// VML colour: `#RGB`, `#RRGGBB` or one of the names Word writes.
fn color_vml(c: &str) -> Option<Color> {
    let c = c.split_whitespace().next()?;
    if let Some(h) = c.strip_prefix('#') {
        return match h.len() {
            3 => u32::from_str_radix(&h.chars().flat_map(|c| [c, c]).collect::<String>(), 16).ok(),
            _ => ooxml::tema::hex(h),
        };
    }
    Some(match c.to_ascii_lowercase().as_str() {
        "silver" => 0xC0C0C0,
        "gray" | "grey" => 0x808080,
        "black" => 0,
        "white" => 0xFFFFFF,
        "red" => 0xFF0000,
        "blue" => 0x0000FF,
        "green" => 0x008000,
        "yellow" => 0xFFFF00,
        "maroon" => 0x800000,
        "navy" => 0x000080,
        _ => return None,
    })
}
/// VML fraction: `.5`, `50%` or `32768f` (in 65536ths).
fn fraccion_vml(v: &str) -> Option<f32> {
    let v = v.trim();
    let x = if let Some(p) = v.strip_suffix('%') {
        p.parse::<f32>().ok()? / 100.
    } else if let Some(f) = v.strip_suffix('f') {
        f.parse::<f32>().ok()? / 65536.
    } else {
        v.parse::<f32>().ok()?
    };
    x.is_finite().then_some(x)
}

fn colorear(b: &mut [Bloque], c: Color) {
    for x in b {
        if let Bloque::Parrafo(p) = x {
            for t in &mut p.trozos {
                if t.prop.color.is_none() {
                    Arc::make_mut(&mut t.prop).color = Some(c);
                }
            }
        }
    }
}

/// Value of a checkbox or a drop-down; text fields already bring their own.
fn control(f: &Nodo) -> Option<String> {
    let num = |n: &Nodo, k: &str| n.hijo(k).and_then(|x| x.num::<usize>("val"));
    if let Some(k) = f.hijo("checkBox") {
        let si = k.hijo("checked").or(k.hijo("default")).is_some_and(|x| x.activo());
        return Some(if si { "☒" } else { "☐" }.into());
    }
    let d = f.hijo("ddList")?;
    let i = num(d, "result").or(num(d, "default")).unwrap_or(0);
    let t = d.todos("listEntry").nth(i)?.atr("val")?.to_string();
    Some(t)
}

fn poner(v: &mut Vec<Trozo>, p: &Arc<PropC>, c: Cont) {
    if let Cont::Texto(s) = &c {
        if s.is_empty() {
            return;
        }
        // Word splits the text into identical runs: they are joined.
        if let Some(Trozo { prop, cont: Cont::Texto(u) }) = v.last_mut() {
            if Arc::ptr_eq(prop, p) || prop == p {
                u.push_str(s);
                return;
            }
        }
    }
    v.push(Trozo { prop: p.clone(), cont: c });
}

fn revision(x: &Nodo, tipo: TipoRev) -> Revision {
    let t = |k: &str| -> Arc<str> { x.atr(k).unwrap_or("").chars().take(200).collect::<String>().into() };
    Revision { tipo, autor: t("author"), fecha: t("date") }
}

/// Comments by identifier, and their list with replies and whether they are resolved.
fn leer_comentarios(c: Option<Nodo>, ext: Option<Nodo>) -> (HashMap<String, usize>, Vec<Comentario>) {
    let (mut ids, mut v, mut por_parrafo) = (HashMap::new(), vec![], HashMap::new());
    for c in c.iter().flat_map(|c| c.todos("comment")) {
        let Some(id) = c.atr("id").filter(|i| v.len() < 20_000 && !ids.contains_key(*i)) else { continue };
        let mut t = String::new();
        c.recorrer(&mut |n| match &*n.nombre {
            "p" => t.push('\n'),
            "t" => t.push_str(&n.texto),
            "tab" | "br" => t.push(' '),
            _ => {}
        });
        let x = |k: &str| c.atr(k).unwrap_or("").trim().chars().take(200).collect::<String>();
        if let Some(p) = c.todos("p").last().and_then(|p| p.atr("w14:paraId").or(p.atr("paraId"))) {
            por_parrafo.insert(p.to_string(), v.len());
        }
        ids.insert(id.to_string(), v.len());
        v.push(Comentario { id: id.into(), autor: x("author"), iniciales: x("initials"), fecha: x("date"), texto: t.trim().chars().take(4000).collect(), padre: None, resuelto: false });
    }
    for e in ext.iter().flat_map(|e| e.todos("commentEx")) {
        let Some(&i) = e.atr("paraId").and_then(|p| por_parrafo.get(p)) else { continue };
        v[i].resuelto = matches!(e.atr("done"), Some("1" | "true"));
        v[i].padre = e.atr("paraIdParent").and_then(|p| por_parrafo.get(p)).copied().filter(|p| *p != i);
    }
    (ids, v)
}

fn tipo_campo(i: &str) -> TipoCampo {
    match i.split_whitespace().next().unwrap_or("").to_ascii_uppercase().as_str() {
        "PAGE" => TipoCampo::Pagina,
        "NUMPAGES" | "SECTIONPAGES" => TipoCampo::Paginas,
        _ if crate::fields::parse(i).is_some() => TipoCampo::Vivo,
        _ => TipoCampo::Otro,
    }
}
/// A field that shows its value of now, with the result the file had.
fn campo_vivo(instr: &str, cache: String) -> Cont {
    match crate::fields::parse(instr) {
        Some(kind) => Cont::Field(Arc::new(crate::fields::Field { kind, cached: cache, case: crate::fields::case_of(instr) })),
        None => Cont::Texto(cache),
    }
}
fn enlace_campo(i: &str) -> Option<Arc<str>> {
    let r = i.trim().strip_prefix("HYPERLINK")?.trim();
    let local = r.starts_with("\\l");
    let d = r.split('"').nth(1)?;
    Some(if local { format!("#{d}") } else { d.to_string() }.into())
}

impl Documento {
    pub fn abrir(p: &Path) -> Result<Documento, Error> {
        Self::de_paquete(&mut Paquete::abrir(p)?)
    }
    /// Reads the document from an already opened package (for example, one translated in memory).
    pub fn de_paquete(q: &mut Paquete) -> Result<Documento, Error> {
        let parte = q.principal()?;
        let n = q.xml(&parte)?;
        Self::leer(q, &parte, &n, &mut HashMap::new())
    }
    /// Reads the document from its already parsed content. Images are reused.
    pub fn leer(q: &mut Paquete, parte: &str, n: &Nodo, imagenes: &mut Imagenes) -> Result<Documento, Error> {
        Self::leer_con(q, parte, n, imagenes, &HashMap::new())
    }
    /// Only the comments, for when they change without touching the text.
    pub fn comentarios_con(q: &mut Paquete, parte: &str, extra: &Partes) -> Vec<Comentario> {
        let rels = q.relaciones(parte);
        let de = |t: &str| rels.values().find(|r| r.tipo == t).map(|r| r.destino.clone());
        let xml_de = |q: &mut Paquete, t: &str| de(t).and_then(|p| extra.get(&p).cloned().or_else(|| q.xml(&p).ok()));
        leer_comentarios(xml_de(q, "comments"), xml_de(q, "commentsExtended")).1
    }
    /// Like `leer`, with other already parsed parts (notes, comments, headers) that take precedence over those of the package.
    pub fn leer_con(q: &mut Paquete, parte: &str, n: &Nodo, imagenes: &mut Imagenes, extra: &Partes) -> Result<Documento, Error> {
        let cuerpo = n.hijo("body").filter(|_| n.es("document")).ok_or_else(|| Error::Danado("no es un documento de Word".into()))?;
        let rels = q.relaciones(parte);
        let tema = q.tema(&rels);
        let de = |t: &str| rels.values().find(|r| r.tipo == t).map(|r| r.destino.clone());
        let mut avisos = BTreeSet::new();
        let mut leer = |q: &mut Paquete, t: &str, que: &str| {
            let p = de(t)?;
            let x = extra.get(&p).cloned().map(Ok).unwrap_or_else(|| q.xml(&p));
            if x.is_err() {
                avisos.insert(format!("no se pudieron leer {que}"));
            }
            x.ok()
        };
        let est = leer(q, "styles", "los estilos");
        let num = leer(q, "numbering", "las listas");
        let aj = leer(q, "settings", "los ajustes");
        let mut origen = HashMap::new();
        let mut rels_notas = [HashMap::new(), HashMap::new()];
        for (i, t) in ["footnotes", "endnotes"].iter().enumerate() {
            let Some(x) = leer(q, t, "las notas") else { continue };
            rels_notas[i] = de(t).map(|p| q.relaciones(&p)).unwrap_or_default();
            for k in x.hijos {
                if let Some(id) = k.atr("id").filter(|_| k.atr("type").is_none_or(|t| t == "normal")) {
                    origen.insert((i == 1, id.to_string()), k);
                }
            }
        }
        let xml_de = |q: &mut Paquete, t: &str| de(t).and_then(|p| extra.get(&p).cloned().or_else(|| q.xml(&p).ok()));
        let (comentarios, lista) = leer_comentarios(xml_de(q, "comments"), xml_de(q, "commentsExtended"));
        if q.nombres().any(|n| n.ends_with("vbaproject.bin")) {
            avisos.insert("las macros no se ejecutan".into());
        }
        let e = Estilos::leer(est.as_ref(), tema);
        let mut num = num.map(|n| Numeracion::leer(&n)).unwrap_or_default();
        num.enlazar(&|s| e.num_de(s));
        let fmt = |k: &str, d: &str| {
            aj.as_ref()
                .and_then(|a| a.ruta(&[k, "numFmt"]))
                .and_then(|f| f.atr("val"))
                .unwrap_or(d)
                .to_string()
        };
        let mut l = Lec {
            q,
            e,
            n: num,
            rels,
            campos: vec![],
            notas: vec![],
            origen,
            rels_notas,
            cuenta_notas: [0; 2],
            formato_notas: [fmt("footnotePr", "decimal"), fmt("endnotePr", "lowerRoman")],
            marca_nota: None,
            comentarios,
            extra,
            revision: None,
            hay_cambios: false,
            abiertos: vec![],
            imagenes: std::mem::take(imagenes),
            avisos,
            prof: 0,
            en_nota: false,
            borrado: false,
            fuentes: vec![],
        };
        let mut d = Documento {
            fondo: n.hijo("background").and_then(|b| b.atr("color")).filter(|c| c.len() == 6).and_then(|c| u32::from_str_radix(c, 16).ok()),
            comentarios: lista,
            ver_cambios: true,
            registrar: aj.as_ref().and_then(|a| a.hijo("trackRevisions")).is_some_and(|x| x.activo()),
            pares_impares: aj.as_ref().and_then(|a| a.hijo("evenAndOddHeaders")).is_some_and(|x| x.activo()),
            hyphenation: aj.as_ref().and_then(|a| a.hijo("autoHyphenation")).is_some_and(|x| x.activo()),
            tab_defecto: aj
                .as_ref()
                .and_then(|a| a.hijo("defaultTabStop"))
                .and_then(|t| twips(t, "val"))
                .filter(|t| *t >= 1.)
                .unwrap_or(35.4),
            ..Default::default()
        };
        let mut zonas = HashMap::new();
        let mut bloques: Vec<Bloque> = vec![];
        // Sections end at the paragraph that carries their properties.
        for x in &cuerpo.hijos {
            if x.es("sectPr") {
                let mut s = l.seccion(x, d.secciones.last(), &mut zonas);
                s.bloques = std::mem::take(&mut bloques);
                d.secciones.push(s);
                continue;
            }
            l.bloque(x, &[], &mut bloques);
            if let Some(sp) = x.hijo("pPr").and_then(|p| p.hijo("sectPr")).filter(|_| x.es("p")) {
                let mut s = l.seccion(sp, d.secciones.last(), &mut zonas);
                s.bloques = std::mem::take(&mut bloques);
                d.secciones.push(s);
            }
        }
        if !bloques.is_empty() || d.secciones.is_empty() {
            let mut s = d.secciones.last().cloned().unwrap_or_default();
            s.bloques = bloques;
            d.secciones.push(s);
        }
        *imagenes = l.imagenes;
        d.notas = l.notas;
        d.hay_cambios = l.hay_cambios;
        // Title, subject and author only matter to the fields that show them.
        let mut vivos = false;
        todos_los_parrafos(&d, &mut |p| vivos |= p.trozos.iter().any(|t| matches!(t.cont, Cont::Field(_))));
        if vivos {
            let p = ooxml::propiedades::leer(l.q);
            d.field_data = crate::fields::FieldData { title: p.titulo, subject: p.asunto, author: p.autor, path: None };
        }
        d.avisos = l.avisos.into_iter().collect();
        Ok(d)
    }
}


/// Vertical alignment of the text inside a shape.
fn vertical_caja(cuerpo: Option<&Nodo>) -> Vertical {
    match cuerpo.and_then(|c| c.atr("anchor")) {
        Some("ctr") => Vertical::Centro,
        Some("b") => Vertical::Abajo,
        _ => Vertical::Arriba,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::Write;

    fn doc(cuerpo: &str, partes: &[(&str, &str, &str)]) -> Documento {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("oficina-doc-{}-{}.docx", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        let mut pon = |n: &str, s: &str| {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        };
        pon("_rels/.rels", "<R><Relationship Id='a' Type='x/officeDocument' Target='word/document.xml'/></R>");
        pon("word/document.xml", &format!("<w:document><w:body>{cuerpo}</w:body></w:document>"));
        let mut r = String::new();
        for (t, n, s) in partes {
            pon(&format!("word/{n}"), s);
            r += &format!("<Relationship Id='{t}' Type='x/{t}' Target='{n}'/>");
        }
        pon("word/_rels/document.xml.rels", &format!("<R>{r}</R>"));
        z.finish().unwrap();
        let d = Documento::abrir(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        d
    }
    fn par(d: &Documento, i: usize) -> &Parrafo {
        match &d.secciones[0].bloques[i] {
            Bloque::Parrafo(p) => p,
            _ => panic!(),
        }
    }
    const ESTILOS: &str = "<s><w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val='24'/></w:rPr></w:rPrDefault></w:docDefaults>\
      <w:style w:type='paragraph' w:default='1' w:styleId='N'><w:rPr><w:rFonts w:ascii='Arial'/></w:rPr></w:style>\
      <w:style w:type='paragraph' w:styleId='T'><w:basedOn w:val='N'/><w:pPr><w:jc w:val='center'/></w:pPr><w:rPr><w:b/><w:sz w:val='40'/></w:rPr></w:style>\
      <w:style w:type='paragraph' w:styleId='U'><w:basedOn w:val='T'/><w:rPr><w:b w:val='0'/></w:rPr></w:style>\
      <w:style w:type='paragraph' w:styleId='C1'><w:basedOn w:val='C2'/></w:style><w:style w:type='paragraph' w:styleId='C2'><w:basedOn w:val='C1'/><w:rPr><w:i/></w:rPr></w:style></s>";

    #[test]
    fn comentarios_con_autor() {
        let c = "<w:p><w:r><w:t>a</w:t></w:r><w:commentRangeStart w:id='3'/><w:r><w:t>b</w:t></w:r></w:p><w:p><w:r><w:t>c</w:t></w:r><w:commentRangeEnd w:id='3'/><w:r><w:t>d</w:t></w:r></w:p>";
        let d = doc(c, &[("comments", "c.xml", "<w:comments><w:comment w:id='3' w:author='Ana'><w:p><w:r><w:t>Ojo</w:t></w:r></w:p></w:comment></w:comments>")]);
        let v: Vec<Option<&str>> = (0..2).flat_map(|i| &par(&d, i).trozos).map(|t| t.prop.comentario.as_deref()).collect();
        assert_eq!(v, [None, Some("0"), Some("0"), None]);
        assert_eq!(d.texto_comentarios("0"), "Ana: Ojo");
    }
    #[test]
    fn herencia_y_ciclos() {
        let d = doc(
            "<w:p><w:pPr><w:pStyle w:val='U'/></w:pPr><w:r><w:rPr><w:i/></w:rPr><w:t>a</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val='C1'/></w:pPr><w:r><w:t>b</w:t></w:r></w:p>",
            &[("styles", "styles.xml", ESTILOS)],
        );
        let p = par(&d, 0);
        let c = &p.trozos[0].prop;
        assert_eq!((&*c.fuente, c.tam, c.negrita, c.cursiva, p.prop.alin), ("Arial", 20., false, true, Alin::Centro));
        assert!(par(&d, 1).trozos[0].prop.cursiva);
    }
    #[test]
    fn cambios_y_campos() {
        let d = doc(
            "<w:p><w:r><w:t>a</w:t></w:r><w:ins><w:r><w:t>b</w:t></w:r></w:ins><w:del><w:r><w:delText>x</w:delText></w:r></w:del>\
             <w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText> SAVEDATE </w:instrText></w:r><w:r><w:fldChar w:fldCharType='separate'/></w:r><w:r><w:t>hoy</w:t></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r>\
             <w:r><w:fldChar w:fldCharType='begin'/></w:r><w:r><w:instrText>PAGE</w:instrText></w:r><w:r><w:fldChar w:fldCharType='separate'/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r></w:p>",
            &[],
        );
        let p = par(&d, 0);
        // Deleted text is read, marked, to show it struck through.
        assert_eq!(p.texto(), "abxhoy");
        let t: Vec<_> = p.trozos.iter().take(3).map(|t| t.prop.cambio.as_ref().map(|c| c.tipo)).collect();
        assert_eq!(t, [None, Some(TipoRev::Insertado), Some(TipoRev::Borrado)]);
        assert!(d.hay_cambios);
        assert!(matches!(p.trozos.last().unwrap().cont, Cont::NumPagina));
        assert!(d.avisos.is_empty());
    }
    #[test]
    fn campo_sin_cerrar_no_oculta() {
        let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType='{t}'/></w:r>");
        let pag = format!("{}<w:r><w:instrText>PAGE</w:instrText></w:r>{}<w:r><w:t>7</w:t></w:r>", fc("begin"), fc("separate"));
        let d = doc(&format!("<w:p>{pag}<w:del>{}</w:del></w:p><w:p><w:r><w:t>sigue</w:t></w:r></w:p>", fc("end")), &[]);
        assert_eq!(par(&d, 1).texto(), "sigue");
        let d = doc(&format!("<w:p>{pag}</w:p><w:p><w:r><w:t>sigue</w:t></w:r></w:p>"), &[]);
        assert!(matches!(par(&d, 0).trozos[0].cont, Cont::NumPagina));
        assert_eq!((par(&d, 1).texto(), d.avisos.len()), ("sigue".into(), 1));
        // A normal field can span several paragraphs, like a table of contents.
        let d = doc(&format!("<w:p>{}<w:r><w:instrText>TOC</w:instrText></w:r>{}<w:r><w:t>uno</w:t></w:r></w:p><w:p><w:r><w:t>dos</w:t></w:r>{}</w:p>", fc("begin"), fc("separate"), fc("end")), &[]);
        assert_eq!((par(&d, 0).texto(), par(&d, 1).texto(), d.avisos.len()), ("uno".into(), "dos".into(), 0));
    }
    #[test]
    fn formularios() {
        let campo = |ff: &str, i: &str| format!("<w:r><w:fldChar w:fldCharType='begin'><w:ffData>{ff}</w:ffData></w:fldChar></w:r><w:r><w:instrText>{i}</w:instrText></w:r><w:r><w:fldChar w:fldCharType='end'/></w:r>");
        let d = doc(
            &format!(
                "<w:p>{}{}{}</w:p>",
                campo("<w:checkBox><w:default w:val='0'/><w:checked/></w:checkBox>", "FORMCHECKBOX"),
                campo("<w:checkBox><w:default w:val='0'/></w:checkBox>", "FORMCHECKBOX"),
                campo("<w:ddList><w:result w:val='1'/><w:listEntry w:val='A'/><w:listEntry w:val='B'/></w:ddList>", "FORMDROPDOWN")
            ),
            &[],
        );
        assert_eq!(par(&d, 0).texto(), "☒☐B");
    }
    #[test]
    fn grupo_antiguo() {
        let caja = |l: u32, t: &str| format!("<v:shape style='position:absolute;left:{l};top:0;width:2880;height:720'><v:textbox><w:txbxContent><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape>");
        let d = doc(&format!("<w:p><w:r><w:pict><v:group style='width:288pt;height:36pt' coordsize='5760,720'>{}{}</v:group></w:pict></w:r></w:p>", caja(0, "uno"), caja(2880, "dos")), &[]);
        let Cont::Objeto(o) = &par(&d, 0).trozos[0].cont else { panic!() };
        let Dibujo::Grupo(v) = &o.dibujo else { panic!() };
        assert_eq!((o.ancho, o.alto, v[0].0, v[1].0), (288., 36., [0., 0., 144., 36.], [144., 0., 144., 36.]));
    }
    #[test]
    fn alternativa_no_duplica() {
        let caja = "<w:txbxContent><w:p><w:r><w:t>caja</w:t></w:r></w:p></w:txbxContent>";
        let d = doc(
            &format!("<w:p><w:r><mc:AlternateContent><mc:Choice><w:drawing><wp:anchor><wp:extent cx='1270000' cy='635000'/><a:graphic><a:graphicData><wps:wsp><wps:txbx>{caja}</wps:txbx></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:shape style='width:100pt;height:50pt'><v:textbox>{caja}</v:textbox></v:shape></w:pict></mc:Fallback></mc:AlternateContent></w:r></w:p>"),
            &[],
        );
        let mut t = vec![];
        parrafos(&d.secciones[0].bloques, &mut |p| t.push(p.texto()));
        assert_eq!(t, ["", "caja"]);
        let Cont::Objeto(o) = &par(&d, 0).trozos[0].cont else { panic!() };
        assert_eq!((o.ancho, o.alto, o.ancla.is_some()), (100., 50., true));
    }
    #[test]
    fn notas_secciones_tablas() {
        let d = doc(
            "<w:p><w:pPr><w:sectPr><w:pgSz w:w='10000' w:h='8000'/></w:sectPr></w:pPr><w:r><w:t>a</w:t></w:r><w:r><w:footnoteReference w:customMarkFollows='0' w:id='3'/></w:r></w:p>\
             <w:tbl><w:tblPr><w:tblBorders><w:top w:val='single' w:sz='8'/><w:insideV w:val='single'/></w:tblBorders></w:tblPr><w:tblGrid><w:gridCol w:w='1000'/><w:gridCol w:w='2000'/></w:tblGrid>\
             <w:tr><w:tc><w:tcPr><w:vMerge w:val='restart'/><w:shd w:val='clear' w:fill='FF0000'/></w:tcPr><w:p/></w:tc><w:tc><w:p/></w:tc></w:tr></w:tbl><w:sectPr/>",
            &[("footnotes", "f.xml", "<f><w:footnote w:id='-1' w:type='separator'/><w:footnote w:id='3'><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t> nota</w:t></w:r></w:p></w:footnote></f>")],
        );
        assert_eq!((d.secciones.len(), d.secciones[0].ancho, d.notas.len()), (2, 500., 1));
        let Bloque::Parrafo(n) = &d.notas[0].bloques[0] else { panic!() };
        assert_eq!(n.texto(), "1 nota");
        let Bloque::Tabla(t) = &d.secciones[1].bloques[0] else { panic!() };
        assert_eq!(t.rejilla, [50., 100.]);
        let c = &t.filas[0].celdas;
        assert_eq!((c[0].union, c[0].fondo, c[0].bordes[0].unwrap().grosor), (UnionV::Inicio, Some(0xFF0000), 1.));
        assert!(c[0].bordes[1].is_some() && c[1].bordes[1].is_none());
    }
}
