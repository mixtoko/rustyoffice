//! Editing of a presentation on top of its original XML: each slide is a tree changed in
//! place; saving rewrites only the parts touched and copies the rest.
use crate::escritura::{self, con_cuerpo};
pub use crate::escritura::{FormatoP, FormatoT, PosT};
use crate::plantilla::{self, CT_DIAPO, CT_NOTAS, CT_PATRON_NOTAS, CT_TEMA, NS, REL};
use crate::transicion::{self, Transicion};
use crate::{FormaVista, Lector};
use dibujo::{Fuentes, Orden};
use maquetacion::Pagina;
use ooxml::arbol::{insertar, Arbol, Elem, Hijo};
use ooxml::partes::rels_de;
use ooxml::{resolver, Paquete, Relacion, Relaciones};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

mod page;
mod patron;
mod pie;
mod trazo;
pub use page::Layer;
pub use patron::{Clase as ClasePatron, Fondo, InfoPatron, PATRON, TEMAS};
pub use pie::{fecha_de_hoy, FechaPie, Pie};
pub use trazo::{ConnectorKind, FillStyle, Union, GUIONES, HATCHES, PUNTAS};

type R<T> = Result<T, String>;
fn err(e: ooxml::Error) -> String {
    e.to_string()
}
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMU: f32 = 12_700.;
const MAX_DIAPOS: usize = 5000;
const ORDEN_SPPR: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];
const ORDEN_LN: &[&str] = &["noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd", "tailEnd", "extLst"];
const ORDEN_SP: &[&str] = &["nvSpPr", "nvCxnSpPr", "nvPicPr", "spPr", "style", "txBody", "extLst"];
/// Shapes that can be inserted: display name and geometry.
pub const FORMAS: [(&str, &str); 7] = [("Rectángulo", "rect"), ("Rectángulo redondeado", "roundRect"), ("Elipse", "ellipse"), ("Triángulo", "triangle"), ("Flecha", "rightArrow"), ("Línea", "line"), ("Conector con flecha", "straightConnector1")];

/// Slide: where it lives, its tree and what changed.
#[derive(Clone)]
struct Diapo {
    parte: String,
    sid: u32,
    rid: String,
    /// Tree and relationships; not read yet if it is as in the file.
    x: Option<Box<(Arbol, Arbol)>>,
    /// Notes written here, if they were changed.
    notas: Option<String>,
    nueva: bool,
    cambiada: bool,
    /// Changes with every change: used to know what has to be drawn again.
    ver: u64,
}
#[derive(Clone, Default)]
struct Estado {
    diapos: Vec<Arc<Diapo>>,
    /// Masters, layouts and themes, edited as pseudo-slides from `PATRON` on.
    patrones: Vec<Arc<Diapo>>,
    /// Bumped by every change to a master, layout or theme: every slide looks different then.
    gen: u64,
    /// Page size and layers changed here (`page`).
    doc: Option<Arc<page::Doc>>,
}
struct Paso {
    id: u64,
    antes: Estado,
    /// Typing in this body: what is typed next is merged.
    abierto: Option<(u64, u32)>,
}
/// Master layout for new slides.
#[derive(Clone, Debug)]
pub struct Diseno {
    pub parte: String,
    pub nombre: String,
    marcadores: Vec<(String, Option<String>)>,
}
/// Copied shapes, with the relationships they use.
#[derive(Clone)]
pub struct Recorte {
    formas: Vec<Elem>,
    rels: Relaciones,
    pub texto: String,
}

pub struct Editor {
    q: Paquete,
    lector: Lector,
    pres_parte: String,
    pres: Arbol,
    pres_rels: Arbol,
    tipos: Arbol,
    estado: Estado,
    hechos: Vec<Paso>,
    deshechos: Vec<Paso>,
    sig: u64,
    base: u64,
    guardado: u64,
    sig_ver: u64,
    sig_sid: u32,
    sig_rid: u32,
    disenos: Vec<Diseno>,
    /// Parts added to the package with their content type (images, copies of charts).
    anadidas: Vec<(String, String)>,
    /// Part names already used, so none is repeated.
    usadas: HashSet<String>,
    /// Parts the save rewrites, which have to be cleaned up before saving again.
    escritas: Vec<String>,
    /// Parts that only lived in memory when it was opened (a new document): cleaning up after a
    /// save puts them back instead of losing them.
    en_memoria: ooxml::Cambios,
    /// Slides there were when the file was opened.
    originales: Vec<String>,
    /// What each pseudo-slide from `PATRON` on is.
    /// Listed the first time they are needed, so opening a file does not parse its masters.
    info_patrones: Vec<patron::InfoPatron>,
    patrones_leidos: bool,
    /// Version of each master, layout or theme last put in the package for drawing.
    sincro: std::collections::HashMap<String, u64>,
    /// What the package had for each edited master, layout or theme (and its relations) before.
    previos: std::collections::HashMap<String, [Option<(String, Option<Arc<Vec<u8>>>)>; 2]>,
}

fn clave(n: &str) -> String {
    n.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase()
}
fn dir_de(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |d| d.0)
}
/// Path of `destino` as seen from folder `dir`.
pub(crate) fn relativa(dir: &str, destino: &str) -> String {
    let a: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = destino.split('/').filter(|s| !s.is_empty()).collect();
    let k = a.iter().zip(&b[..b.len().saturating_sub(1)]).take_while(|(x, y)| x == y).count();
    let mut s = "../".repeat(a.len() - k);
    s += &b[k..].join("/");
    s
}
fn rels_vacias() -> Arbol {
    Arbol::leer(plantilla::rels(&[]).as_bytes()).expect("XML propio")
}
fn lista_rels(a: &Arbol, dir: &str) -> Relaciones {
    a.raiz
        .elems()
        .filter_map(|x| {
            let externa = x.atr("TargetMode").as_deref() == Some("External");
            let d = x.atr("Target")?;
            Some((x.atr("Id")?, Relacion { tipo: x.atr("Type")?.rsplit('/').next()?.to_string(), destino: if externa { d } else { resolver(dir, &d) }, externa }))
        })
        .collect()
}
/// Adds a relationship to a relationship tree; if an equal one exists, returns that one.
fn anadir_rel(a: &mut Arbol, dir: &str, tipo: &str, destino: &str, externa: bool) -> String {
    let ya = lista_rels(a, dir).into_iter().find(|(_, r)| r.tipo == tipo && r.destino == destino && r.externa == externa).map(|r| r.0);
    if let Some(id) = ya {
        return id;
    }
    let usados: BTreeSet<String> = a.raiz.elems().filter_map(|e| e.atr("Id")).collect();
    let id = (1..).map(|i| format!("rId{i}")).find(|i| !usados.contains(i)).unwrap_or_default();
    let pre = a.raiz.prefijo().to_string();
    let mut e = a.nuevo(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
    e.poner_atr("Id", &id);
    let t = if tipo.contains('/') { tipo.to_string() } else { format!("{REL}/{tipo}") };
    e.poner_atr("Type", &t);
    e.poner_atr("Target", &if externa { destino.to_string() } else { relativa(dir, destino) });
    if externa {
        e.poner_atr("TargetMode", "External");
    }
    a.raiz.hijos.push(Hijo::E(e));
    id
}
fn emu(v: f32) -> String {
    ((v * EMU).round().clamp(-2e12, 2e12) as i64).to_string()
}
fn arbol_de(spt: &Elem) -> Option<&Elem> {
    spt.hijo("cSld")?.hijo("spTree")
}
fn arbol_mut(raiz: &mut Elem) -> Option<&mut Elem> {
    raiz.hijo_mut("cSld")?.hijo_mut("spTree")
}
/// Prefix of a namespace on the root; if it is missing, it is declared.
fn prefijo(raiz: &mut Elem, uri: &str, propuesto: &str) -> String {
    if let Some(p) = raiz.nombre_espacio(uri) {
        return p;
    }
    let libre = (0..).map(|i| if i == 0 { propuesto.to_string() } else { format!("{propuesto}{i}") }).find(|p| raiz.atr(&format!("xmlns:{p}")).is_none()).unwrap_or_default();
    raiz.poner_atr(&format!("xmlns:{libre}"), uri);
    libre
}
/// Shapes affected by a change of place: the shape itself, or both versions of an alternate content.
fn sitios_mut(e: &mut Elem) -> Vec<&mut Elem> {
    if e.es("AlternateContent") {
        return e.elems_mut().filter_map(|c| c.elems_mut().next()).collect();
    }
    vec![e]
}
fn texto_de(e: &Elem, o: &mut String) {
    if e.es("t") {
        o.push_str(&e.texto());
    }
    if e.es("p") && !o.is_empty() && !o.ends_with('\n') {
        o.push('\n');
    }
    e.elems().for_each(|x| texto_de(x, o));
}
fn notas_xml(texto: &str, pa: &str) -> String {
    let esc = ooxml::arbol::escapar;
    texto
        .split('\n')
        .map(|l| if l.is_empty() { format!("<{pa}:p><{pa}:endParaRPr lang=\"es-ES\"/></{pa}:p>") } else { format!("<{pa}:p><{pa}:r><{pa}:rPr lang=\"es-ES\" dirty=\"0\"/><{pa}:t>{}</{pa}:t></{pa}:r></{pa}:p>", esc(l)) })
        .collect()
}

impl Editor {
    pub fn nuevo(b: Vec<u8>) -> R<Editor> {
        Self::de_paquete(Paquete::de_bytes(b).map_err(err)?)
    }
    pub fn en_blanco() -> Editor {
        Self::de_paquete(plantilla::nueva()).expect("plantilla propia")
    }
    pub fn de_paquete(mut q: Paquete) -> R<Editor> {
        let pres_parte = q.principal().map_err(err)?;
        let pres = Arbol::leer(&q.parte(&pres_parte).map_err(err)?).map_err(err)?;
        if !pres.raiz.es("presentation") || pres.raiz.prefijo().is_empty() {
            return Err("esta presentación usa una variante de formato que aquí solo se puede ver".into());
        }
        if pres.raiz.hijo("modifyVerifier").is_some() {
            return Err("la presentación está protegida contra cambios".into());
        }
        let pres_rels = Arbol::leer(&q.parte(&rels_de(&pres_parte)).map_err(err)?).map_err(err)?;
        let tipos = Arbol::leer(&q.parte("[Content_Types].xml").map_err(err)?).map_err(err)?;
        let rels = lista_rels(&pres_rels, dir_de(&pres_parte));
        let lector = Lector::nuevo(&mut q, &pres.raiz.a_nodo(), &rels);
        let mut diapos = vec![];
        let mut sig_sid = 255;
        let rp = pres.raiz.nombre_espacio(RNS).unwrap_or("r".into());
        let lista = pres.raiz.hijo("sldIdLst");
        for s in lista.into_iter().flat_map(|l| l.elems()).filter(|e| e.es("sldId")) {
            let (Some(sid), Some(rid)) = (s.atr("id").and_then(|i| i.parse::<u32>().ok()), s.atr(&format!("{rp}:id"))) else {
                return Err("la lista de diapositivas está dañada".into());
            };
            let Some(r) = rels.get(&rid).filter(|r| !r.externa && q.existe(&r.destino)) else { return Err("falta una diapositiva".into()) };
            sig_sid = sig_sid.max(sid);
            diapos.push(Arc::new(Diapo { parte: r.destino.clone(), sid, rid, x: None, notas: None, nueva: false, cambiada: false, ver: diapos.len() as u64 + 1 }));
        }
        if diapos.len() > MAX_DIAPOS {
            return Err("tiene demasiadas diapositivas para editarla".into());
        }
        let sig_rid = pres_rels.raiz.elems().filter_map(|e| e.atr("Id")?.strip_prefix("rId")?.parse::<u32>().ok()).max().unwrap_or(0) + 1;
        let usadas = q.nombres().map(clave).collect();
        let originales = diapos.iter().map(|d| d.parte.clone()).collect();
        let n = diapos.len() as u64;
        let mut e = Editor {
            q,
            lector,
            pres_parte,
            pres,
            pres_rels,
            tipos,
            estado: Estado { diapos, ..Default::default() },
            hechos: vec![],
            deshechos: vec![],
            sig: 1,
            base: 0,
            guardado: 0,
            sig_ver: n + 1,
            sig_sid: sig_sid + 1,
            sig_rid,
            disenos: vec![],
            anadidas: vec![],
            usadas,
            escritas: vec![],
            en_memoria: Default::default(),
            originales,
            info_patrones: vec![],
            patrones_leidos: false,
            sincro: Default::default(),
            previos: Default::default(),
        };
        e.disenos = e.leer_disenos();
        e.en_memoria = e.q.cambios.clone();
        Ok(e)
    }
    fn leer_disenos(&mut self) -> Vec<Diseno> {
        let rels = lista_rels(&self.pres_rels, dir_de(&self.pres_parte));
        let mut v = vec![];
        let ids: Vec<String> = self.pres.raiz.hijo("sldMasterIdLst").into_iter().flat_map(|l| l.elems()).filter_map(|m| m.atr("r:id")).collect();
        for p in ids.iter().filter_map(|i| rels.get(i)).map(|r| r.destino.clone()) {
            let Ok(x) = self.q.xml(&p) else { continue };
            let rp = self.q.relaciones(&p);
            for l in x.hijo("sldLayoutIdLst").into_iter().flat_map(|l| l.todos("sldLayoutId")).filter_map(|l| rp.get(l.rel("id")?)).take(100) {
                let Ok(d) = self.q.xml(&l.destino) else { continue };
                let nombre = d.hijo("cSld").and_then(|c| c.atr("name")).unwrap_or("Diseño").to_string();
                let marcadores = d
                    .ruta(&["cSld", "spTree"])
                    .into_iter()
                    .flat_map(|t| t.hijos.iter())
                    .filter_map(|s| s.hijos.iter().find(|h| h.nombre.starts_with("nv"))?.hijo("nvPr")?.hijo("ph"))
                    .map(|p| (p.atr("type").unwrap_or("obj").to_string(), p.atr("idx").map(String::from)))
                    .filter(|m| !matches!(m.0.as_str(), "dt" | "ftr" | "sldNum" | "hdr"))
                    .collect();
                v.push(Diseno { parte: l.destino.clone(), nombre, marcadores });
            }
        }
        v
    }

    // ---------- Queries ----------

    pub fn num(&self) -> usize {
        self.estado.diapos.len()
    }
    pub fn version(&self, i: usize) -> u64 {
        self.d(i).map_or(0, |d| d.ver + (self.estado.gen << 32))
    }
    /// End of the text of a body.
    pub fn fin_texto(&mut self, i: usize, cuerpo: u32) -> PosT {
        let l = self.largos(i, cuerpo);
        PosT { p: l.len().saturating_sub(1), i: l.last().copied().unwrap_or(0) }
    }
    pub fn versiones(&self) -> Vec<u64> {
        self.estado.diapos.iter().chain(&self.estado.patrones).map(|d| d.ver + (self.estado.gen << 32)).collect()
    }
    pub fn disenos(&self) -> Vec<String> {
        self.disenos.iter().map(|d| d.nombre.clone()).collect()
    }
    pub fn medidas(&self) -> (f32, f32) {
        (self.lector.ancho, self.lector.alto)
    }
    /// A slide, or a master, layout or theme from `PATRON` on.
    fn d(&self, i: usize) -> Option<&Arc<Diapo>> {
        match i.checked_sub(PATRON) {
            Some(k) => self.estado.patrones.get(k),
            None => self.estado.diapos.get(i),
        }
    }
    fn d_mut(&mut self, i: usize) -> &mut Arc<Diapo> {
        match i.checked_sub(PATRON) {
            Some(k) => &mut self.estado.patrones[k],
            None => &mut self.estado.diapos[i],
        }
    }
    fn cargar(&mut self, i: usize) -> R<()> {
        let d = self.d(i).ok_or("no existe esa diapositiva")?;
        if d.x.is_some() {
            return Ok(());
        }
        let parte = d.parte.clone();
        // A master read from the package must be the original, not an edit put there to draw it.
        if i >= PATRON && self.sincro.contains_key(&parte) {
            self.restaurar(&parte);
            self.lector.olvidar(&parte);
        }
        self.q.renovar();
        let a = Arbol::leer(&self.q.parte(&parte).map_err(err)?).map_err(err)?;
        let raiz_vale = if i >= PATRON { a.raiz.es("sldMaster") || a.raiz.es("sldLayout") || a.raiz.es("theme") } else { a.raiz.es("sld") };
        if !raiz_vale || (!a.raiz.es("theme") && arbol_de(&a.raiz).is_none()) {
            return Err("la diapositiva está dañada".into());
        }
        let r = self.q.parte(&rels_de(&parte)).ok().and_then(|b| Arbol::leer(&b).ok()).unwrap_or_else(rels_vacias);
        let mut n = (**self.d(i).expect("existe")).clone();
        n.x = Some(Box::new((a, r)));
        *self.d_mut(i) = Arc::new(n);
        Ok(())
    }
    fn xml(&mut self, i: usize) -> R<&(Arbol, Arbol)> {
        self.cargar(i)?;
        Ok(self.d(i).expect("existe").x.as_deref().expect("cargada"))
    }
    /// Slide about to be changed.
    fn tocar(&mut self, i: usize) -> R<&mut (Arbol, Arbol)> {
        self.cargar(i)?;
        let v = self.sig_ver;
        self.sig_ver += 1;
        if i >= PATRON {
            self.estado.gen += 1;
        }
        let d = Arc::make_mut(self.d_mut(i));
        d.cambiada = true;
        d.ver = v;
        Ok(d.x.as_deref_mut().expect("cargada"))
    }
    pub fn oculta(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| matches!(x.0.raiz.atr("show").as_deref(), Some("0" | "false")))
    }
    /// Entrance and exit animations of a slide, in click order.
    pub fn efectos(&mut self, i: usize) -> crate::animacion::Pasos {
        self.xml(i).map(|x| crate::animacion::efectos(&x.0.raiz)).unwrap_or_default()
    }
    /// Milliseconds after which slide `i` goes on by itself, if it does.
    pub fn avance(&mut self, i: usize) -> Option<u32> {
        self.xml(i).ok().and_then(|x| transicion::avance(&x.0.raiz.a_nodo()))
    }
    pub fn poner_avance(&mut self, diapos: &[usize], ms: Option<u32>) -> R<()> {
        let n = self.num();
        let v: Vec<usize> = diapos.iter().copied().filter(|i| *i < n).collect();
        self.agrupar(|e| {
            for i in v {
                e.hacer(None, |e| {
                    transicion::poner_avance(&mut e.tocar(i)?.0, ms);
                    Ok(())
                })?;
            }
            Ok(())
        })
    }
    pub fn transicion(&mut self, i: usize) -> Transicion {
        self.xml(i).map(|x| transicion::leer(&x.0.raiz.a_nodo())).unwrap_or_default()
    }
    pub fn notas(&mut self, i: usize) -> String {
        if i >= PATRON {
            return String::new();
        }
        if let Some(n) = self.estado.diapos.get(i).and_then(|d| d.notas.clone()) {
            return n;
        }
        let Some(p) = self.parte_notas(i) else { return String::new() };
        self.q.renovar();
        self.q.xml(&p).map(|n| crate::texto_notas(&n)).unwrap_or_default()
    }
    fn parte_notas(&mut self, i: usize) -> Option<String> {
        let parte = self.d(i)?.parte.clone();
        let x = self.xml(i).ok()?;
        lista_rels(&x.1, dir_de(&parte)).into_values().find(|r| r.tipo == "notesSlide" && !r.externa).map(|r| r.destino)
    }
    /// Text of the slide's title placeholder, on one line.
    pub fn titulo(&mut self, i: usize) -> String {
        let Ok(x) = self.xml(i) else { return String::new() };
        let Some(t) = arbol_de(&x.0.raiz) else { return String::new() };
        let mut s = String::new();
        for f in t.elems() {
            if marcador_de(f).is_some_and(|m| m.0 == "title" || m.0 == "ctrTitle") {
                texto_de(f, &mut s);
                break;
            }
        }
        s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
    }
    /// Layout a slide uses.
    pub fn diseno_de(&mut self, i: usize) -> Option<usize> {
        let parte = self.d(i)?.parte.clone();
        let x = self.xml(i).ok()?;
        let d = lista_rels(&x.1, dir_de(&parte)).into_values().find(|r| r.tipo == "slideLayout")?.destino;
        self.disenos.iter().position(|x| x.parte == d)
    }
    fn rels(&mut self, i: usize) -> R<Relaciones> {
        let parte = self.d(i).ok_or("no existe esa diapositiva")?.parte.clone();
        Ok(lista_rels(&self.xml(i)?.1, dir_de(&parte)))
    }

    // ---------- Drawing ----------

    pub fn dibujar(&mut self, i: usize, f: &mut Fuentes) -> R<(Pagina, Vec<FormaVista>)> {
        self.sincronizar();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.raiz.a_nodo();
        let (p, v, _) = self.lector.dibujar(&mut self.q, f, &n, rels, numero(i), true, None);
        Ok((p, v))
    }
    /// Only one shape, with what surrounds it: to type without laying out the slide again.
    pub fn dibujar_forma(&mut self, i: usize, id: u32, f: &mut Fuentes) -> R<(Vec<Orden>, FormaVista)> {
        self.dibujar_forma_y_textos(i, id, f).map(|(o, fv, _)| (o, fv))
    }
    /// Same, with the shape's texts as placed on the page (for spell checking).
    pub fn dibujar_forma_y_textos(&mut self, i: usize, id: u32, f: &mut Fuentes) -> R<(Vec<Orden>, FormaVista, Vec<maquetacion::TextoPag>)> {
        self.sincronizar();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.raiz.a_nodo();
        let (p, v, _) = self.lector.dibujar(&mut self.q, f, &n, rels, numero(i), true, Some(id));
        let mut fv = v.into_iter().next().ok_or("la forma ya no está")?;
        let o = p.ordenes.get(fv.ordenes.0..fv.ordenes.1).map(|s| s.to_vec()).unwrap_or_default();
        fv.ordenes = (0, o.len());
        Ok((o, fv, p.textos))
    }
    /// The page of a slide as it is shown.
    pub fn pagina(&mut self, i: usize, f: &mut Fuentes) -> R<Pagina> {
        self.sincronizar();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.raiz.a_nodo();
        Ok(self.lector.dibujar(&mut self.q, f, &n, rels, numero(i), false, None).0)
    }

    // ---------- Undo ----------

    /// Saves how everything was before a change. `abierto`: typing goes into that body.
    fn paso(&mut self, abierto: Option<(usize, u32)>) {
        let clave = abierto.and_then(|(i, c)| Some((self.d(i)?.sid as u64, c)));
        self.deshechos.clear();
        if let Some(u) = self.hechos.last_mut().filter(|u| clave.is_some() && u.abierto == clave) {
            u.id = self.sig;
            self.sig += 1;
            return;
        }
        self.hechos.push(Paso { id: self.sig, antes: self.estado.clone(), abierto: clave });
        self.sig += 1;
        // Many slides and many steps take room: fewer are kept.
        let max = (200_000 / self.estado.diapos.len().max(1)).clamp(20, 500);
        while self.hechos.len() > max {
            self.base = self.hechos.remove(0).id;
        }
    }
    /// Makes a whole change; if it fails, everything stays as it was.
    fn hacer<T>(&mut self, abierto: Option<(usize, u32)>, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let antes = self.estado.clone();
        let sig_ver = self.sig_ver;
        match f(self) {
            Ok(x) => {
                let e = std::mem::replace(&mut self.estado, antes);
                self.paso(abierto);
                self.estado = e;
                Ok(x)
            }
            Err(e) => {
                (self.estado, self.sig_ver) = (antes, sig_ver.max(self.sig_ver));
                Err(e)
            }
        }
    }
    /// Several changes undone at once.
    pub fn agrupar<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        self.cerrar_grupo();
        let n = self.hechos.len();
        let r = f(self);
        if self.hechos.len() > n + 1 {
            let ultimo = self.hechos.last().map_or(0, |p| p.id);
            self.hechos.truncate(n + 1);
            self.hechos[n].id = ultimo;
        }
        self.cerrar_grupo();
        r
    }
    pub fn cerrar_grupo(&mut self) {
        if let Some(p) = self.hechos.last_mut() {
            p.abierto = None;
        }
    }
    pub fn deshacer(&mut self, rehacer: bool) -> bool {
        let Some(p) = (if rehacer { self.deshechos.pop() } else { self.hechos.pop() }) else { return false };
        let otro = Paso { id: p.id, antes: std::mem::replace(&mut self.estado, p.antes), abierto: None };
        self.sync_doc();
        // A step from before the masters were listed has none: they were as in the file.
        self.completar_patrones();
        // The step saves the state of the other side and keeps its number.
        if rehacer {
            self.hechos.push(Paso { id: p.id, ..otro });
        } else {
            self.deshechos.push(otro);
        }
        true
    }
    fn actual_id(&self) -> u64 {
        self.hechos.last().map_or(self.base, |p| p.id)
    }
    pub fn cambiado(&self) -> bool {
        self.actual_id() != self.guardado
    }
    pub fn marcar_guardado(&mut self) {
        self.cerrar_grupo();
        self.guardado = self.actual_id();
    }
    /// Changes with every edit (for recovery copies).
    pub fn version_actual(&self) -> u64 {
        self.actual_id()
    }
    /// Unsaved even without edits (a recovered copy).
    pub fn sin_guardar(&mut self) {
        self.guardado = u64::MAX;
    }
    pub fn puede(&self) -> (bool, bool) {
        (!self.hechos.is_empty(), !self.deshechos.is_empty())
    }

    // ---------- Slides ----------

    fn parte_libre(&mut self, dir: &str, base: &str, ext: &str) -> String {
        let n = (1..).map(|n| format!("{dir}/{base}{n}.{ext}")).find(|p| !self.usadas.contains(&clave(p))).unwrap_or_default();
        self.usadas.insert(clave(&n));
        n
    }
    fn rid_nuevo(&mut self) -> String {
        let usados: HashSet<String> = self.pres_rels.raiz.elems().filter_map(|e| e.atr("Id")).collect();
        loop {
            let r = format!("rId{}", self.sig_rid);
            self.sig_rid += 1;
            if !usados.contains(&r) {
                return r;
            }
        }
    }
    fn diapo_nueva(&mut self, xml: Arbol, rels: Arbol, notas: Option<String>) -> Diapo {
        let parte = self.parte_libre("ppt/slides", "slide", "xml");
        let rid = self.rid_nuevo();
        let (sid, ver) = (self.sig_sid, self.sig_ver);
        self.sig_sid += 1;
        self.sig_ver += 1;
        Diapo { parte, sid, rid, x: Some(Box::new((xml, rels))), notas, nueva: true, cambiada: true, ver }
    }
    /// Empty slide with a layout, after `tras` (or at the beginning). Returns its position.
    pub fn nueva_diapositiva(&mut self, tras: Option<usize>, diseno: usize) -> R<usize> {
        // Edited layouts may have other placeholders now.
        if self.estado.gen > 0 {
            self.sincronizar();
            self.disenos = self.leer_disenos();
        }
        let d = self.disenos.get(diseno).cloned().or_else(|| self.disenos.first().cloned()).ok_or("la presentación no tiene diseños")?;
        self.hacer(None, |e| {
            let xml = Arbol::leer(plantilla::diapositiva(&d.marcadores).as_bytes()).map_err(err)?;
            let mut rels = rels_vacias();
            let i = tras.map_or(0, |t| t + 1).min(e.num());
            let nueva = e.diapo_nueva(xml, Arbol::leer(b"<a/>").map_err(err)?, None);
            anadir_rel(&mut rels, dir_de(&nueva.parte), "slideLayout", &d.parte, false);
            let mut nueva = nueva;
            if let Some(x) = nueva.x.as_deref_mut() {
                x.1 = rels;
            }
            e.estado.diapos.insert(i, Arc::new(nueva));
            Ok(i)
        })
    }
    /// Copies a part with its relationships, under another name in the same folder.
    fn copiar_parte(&mut self, p: &str) -> R<String> {
        self.q.renovar();
        let b = self.q.parte(p).map_err(err)?;
        let (dir, nombre) = p.rsplit_once('/').unwrap_or(("", p));
        let (base, ext) = nombre.rsplit_once('.').unwrap_or((nombre, "xml"));
        let base = base.trim_end_matches(|c: char| c.is_ascii_digit());
        let n = self.parte_libre(dir, base, ext);
        let tipo = self.tipo_de(p).unwrap_or_else(|| "application/xml".into());
        if let Ok(r) = self.q.parte(&rels_de(p)) {
            self.q.poner(&rels_de(&n), r);
        }
        self.q.poner(&n, b);
        self.anadidas.push((n.clone(), tipo));
        Ok(n)
    }
    fn tipo_de(&self, p: &str) -> Option<String> {
        let k = clave(p);
        let ext = k.rsplit('.').next().unwrap_or("");
        let t = &self.tipos.raiz;
        t.elems().find(|e| e.es("Override") && e.atr("PartName").is_some_and(|n| clave(&n) == k)).or_else(|| t.elems().find(|e| e.es("Default") && e.atr("Extension").is_some_and(|x| x.eq_ignore_ascii_case(ext)))).and_then(|e| e.atr("ContentType"))
    }
    /// Relationships of a copy: what cannot be shared between slides is copied.
    fn rels_para_copia(&mut self, rels: &Arbol, dir: &str) -> R<Arbol> {
        let mut r = rels.clone();
        let quitar: Vec<u32> = r.raiz.elems().filter(|e| e.atr("Type").is_some_and(|t| t.ends_with("/notesSlide"))).map(|e| e.id).collect();
        r.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if quitar.contains(&e.id)));
        let compartidas = ["slideLayout", "image", "hyperlink", "media", "video", "audio", "slide", "tags", "vmlDrawing"];
        let mut cambios = vec![];
        for (id, x) in lista_rels(&r, dir) {
            if !x.externa && !compartidas.contains(&x.tipo.as_str()) && self.q.existe(&x.destino) {
                cambios.push((id, self.copiar_parte(&x.destino)?));
            }
        }
        for e in r.raiz.elems_mut() {
            if let Some((_, n)) = cambios.iter().find(|c| e.atr("Id").as_deref() == Some(c.0.as_str())) {
                e.poner_atr("Target", &relativa(dir, n));
            }
        }
        Ok(r)
    }
    pub fn duplicar(&mut self, i: usize) -> R<usize> {
        self.cargar(i)?;
        let notas = Some(self.notas(i)).filter(|n| !n.is_empty());
        self.hacer(None, |e| {
            let d = e.estado.diapos[i].clone();
            let (xml, rels) = d.x.as_deref().cloned().ok_or("sin leer")?;
            let mut nueva = e.diapo_nueva(xml, rels_vacias(), notas);
            let r = e.rels_para_copia(&rels, dir_de(&d.parte))?;
            if let Some(x) = nueva.x.as_deref_mut() {
                x.1 = r;
            }
            e.estado.diapos.insert(i + 1, Arc::new(nueva));
            Ok(i + 1)
        })
    }
    pub fn borrar_diapositiva(&mut self, i: usize) -> R<()> {
        if self.num() <= 1 {
            return Err("una presentación necesita al menos una diapositiva".into());
        }
        self.hacer(None, |e| {
            e.estado.diapos.remove(i);
            Ok(())
        })
    }
    pub fn ocultar(&mut self, i: usize, oculta: bool) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            if oculta {
                x.0.raiz.poner_atr("show", "0");
            } else {
                x.0.raiz.quitar_atr("show");
            }
            Ok(())
        })
    }
    /// Moves slide `de` to position `a`.
    pub fn mover_diapositiva(&mut self, de: usize, a: usize) -> R<()> {
        if de >= self.num() || de == a {
            return Ok(());
        }
        self.hacer(None, |e| {
            let d = e.estado.diapos.remove(de);
            e.estado.diapos.insert(a.min(e.num()), d);
            Ok(())
        })
    }
    /// Adds a click that brings in (or takes out) these shapes; `None` removes their effects.
    pub fn poner_efecto(&mut self, i: usize, ids: &[u32], e: Option<(crate::animacion::Efecto, bool)>) -> R<()> {
        self.hacer(None, |ed| {
            let x = ed.tocar(i)?;
            match e {
                Some((ef, salida)) => crate::animacion::anadir(&mut x.0, ids, ef, salida),
                None => {
                    crate::animacion::quitar(&mut x.0, ids);
                    Ok(())
                }
            }
        })
    }
    /// When the last effect of a shape starts.
    pub fn poner_inicio(&mut self, i: usize, id: u32, inicio: crate::animacion::Inicio) -> R<()> {
        self.hacer(None, |ed| crate::animacion::poner_inicio(&mut ed.tocar(i)?.0, id, inicio))
    }
    pub fn poner_transicion(&mut self, i: usize, t: Transicion) -> R<()> {
        self.hacer(None, |e| {
            transicion::poner(&mut e.tocar(i)?.0, t);
            Ok(())
        })
    }
    pub fn poner_notas(&mut self, i: usize, texto: &str) -> R<()> {
        if self.notas(i) == texto {
            return Ok(());
        }
        let t = texto.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).take(100_000).collect::<String>();
        self.hacer(None, |e| {
            Arc::make_mut(&mut e.estado.diapos[i]).notas = Some(t);
            Ok(())
        })
    }

    // ---------- Shapes ----------

    fn forma_mut(x: &mut Arbol, id: u32) -> R<&mut Elem> {
        arbol_mut(&mut x.raiz).and_then(|t| t.elems_mut().find(|e| e.id == id)).ok_or_else(|| "la forma ya no está".into())
    }
    /// Sets the place of each shape, in points. Works for moving and for resizing.
    pub fn poner_cajas(&mut self, i: usize, cajas: &[(u32, [f32; 4])]) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            for (id, c) in cajas {
                let mut f = Self::forma_mut(&mut x.0, *id)?.clone();
                for s in sitios_mut(&mut f) {
                    poner_xfrm(&mut x.0, s, *c, &pa);
                }
                *Self::forma_mut(&mut x.0, *id)? = f;
            }
            // Connectors glued to what moved follow it.
            trazo::reconectar(&mut x.0);
            Ok(())
        })
    }
    pub fn borrar_formas(&mut self, i: usize, ids: &[u32]) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            let quitadas = crate::animacion::ids_de(t, ids);
            t.hijos.retain(|h| !matches!(h, Hijo::E(f) if ids.contains(&f.id)));
            crate::animacion::podar(&mut x.0.raiz, &quitadas);
            trazo::reconectar(&mut x.0);
            Ok(())
        })
    }
    /// To the front or to the back, in the order they are in.
    pub fn orden_z(&mut self, i: usize, ids: &[u32], frente: bool) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            let mut v = vec![];
            t.hijos.retain(|h| match h {
                Hijo::E(f) if ids.contains(&f.id) => {
                    v.push(h.clone());
                    false
                }
                _ => true,
            });
            let k = if frente {
                t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if f.es("extLst"))).unwrap_or(t.hijos.len())
            } else {
                t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if !f.es("nvGrpSpPr") && !f.es("grpSpPr"))).unwrap_or(t.hijos.len())
            };
            t.hijos.splice(k..k, v);
            Ok(())
        })
    }
    /// Fill colour (`None`, no fill) or outline colour of the shapes.
    pub fn poner_color(&mut self, i: usize, ids: &[u32], contorno: bool, c: Option<u32>) -> R<()> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let n = |l: &str| format!("{pa}:{l}");
            for id in ids {
                let mut f = Self::forma_mut(&mut x.0, *id)?.clone();
                for s in sitios_mut(&mut f) {
                    if !matches!(s.local(), "sp" | "cxnSp" | "pic") {
                        continue;
                    }
                    let pre = s.prefijo().to_string();
                    if s.hijo("spPr").is_none() {
                        let sp = x.0.nuevo(&if pre.is_empty() { "spPr".into() } else { format!("{pre}:spPr") });
                        insertar(s, sp, ORDEN_SP);
                    }
                    let mut sp = s.hijo("spPr").cloned().expect("spPr");
                    let relleno = match c {
                        Some(c) => escritura::solido(&mut x.0, &pa, c),
                        None => x.0.nuevo(&n("noFill")),
                    };
                    if contorno {
                        if sp.hijo("ln").is_none() {
                            let mut ln = x.0.nuevo(&n("ln"));
                            ln.poner_atr("w", "19050");
                            insertar(&mut sp, ln, ORDEN_SPPR);
                        }
                        let ln = sp.hijo_mut("ln").expect("ln");
                        for k in ["noFill", "solidFill", "gradFill", "pattFill"] {
                            ln.quitar(k);
                        }
                        insertar(ln, relleno, ORDEN_LN);
                    } else {
                        for k in ["noFill", "solidFill", "gradFill", "pattFill", "grpFill"] {
                            sp.quitar(k);
                        }
                        if !s.es("pic") {
                            sp.quitar("blipFill");
                        }
                        insertar(&mut sp, relleno, ORDEN_SPPR);
                    }
                    *s.hijo_mut("spPr").expect("spPr") = sp;
                }
                *Self::forma_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    pub fn copiar(&mut self, i: usize, formas: &[(u32, [f32; 4])]) -> R<Recorte> {
        let rels = self.rels(i)?;
        let x = &self.xml(i)?.0;
        let t = arbol_de(&x.raiz).ok_or("diapositiva sin formas")?;
        let mut v = vec![];
        let mut texto = String::new();
        let mut a = x.clone();
        let pa = a.raiz.nombre_espacio(A).unwrap_or("a".into());
        for (id, caja) in formas {
            let Some(f) = t.elems().find(|e| e.id == *id) else { continue };
            let mut c = f.clone();
            // With its place written: on another slide the inherited one would be different.
            for s in sitios_mut(&mut c) {
                if matches!(s.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame") && xfrm_de(s).is_none() {
                    poner_xfrm(&mut a, s, *caja, &pa);
                }
            }
            let mut s = String::new();
            texto_de(&c, &mut s);
            if !s.trim().is_empty() {
                texto += s.trim_end();
                texto.push('\n');
            }
            v.push(c);
        }
        if v.is_empty() {
            return Err("no hay nada que copiar".into());
        }
        Ok(Recorte { formas: v, rels, texto: texto.trim_end().to_string() })
    }
    /// Pastes copied shapes. Returns the new ones.
    pub fn pegar(&mut self, i: usize, r: &Recorte) -> R<Vec<u32>> {
        let parte = self.d(i).ok_or("no existe esa diapositiva")?.parte.clone();
        self.cargar(i)?;
        // What is not shared between slides is copied first.
        let mut copias = vec![];
        for (id, x) in &r.rels {
            if !x.externa && !["image", "hyperlink", "media", "video", "audio", "slide", "slideLayout"].contains(&x.tipo.as_str()) && self.q.existe(&x.destino) {
                copias.push((id.clone(), self.copiar_parte(&x.destino)?));
            }
        }
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let rp = prefijo(&mut x.0.raiz, RNS, "r");
            let mut sig = siguiente_cnv(&x.0.raiz);
            let ocupados: Vec<(String, Option<String>)> = arbol_de(&x.0.raiz).into_iter().flat_map(|t| t.elems()).filter_map(marcador_de).collect();
            let mut nuevos = vec![];
            for f in &r.formas {
                let mut c = x.0.copia(f);
                let mut pendientes = vec![];
                c.recorrer_mut(&mut |el| {
                    if el.es("cNvPr") {
                        el.poner_atr("id", &sig.to_string());
                        sig += 1;
                    }
                    for k in ["embed", "link", "id", "dm", "lo", "qs", "cs", "pict"] {
                        let n = format!("{rp}:{k}");
                        if let Some(v) = el.atr(&n).filter(|_| el.atr(&n).is_some() && (k != "id" || !el.es("cNvPr"))) {
                            pendientes.push((el.id, n, v));
                        }
                    }
                });
                for (eid, n, v) in pendientes {
                    let Some(rel) = r.rels.get(&v) else { continue };
                    let destino = copias.iter().find(|c| c.0 == v).map_or(rel.destino.clone(), |c| c.1.clone());
                    let nid = anadir_rel(&mut x.1, dir_de(&parte), &rel.tipo, &destino, rel.externa);
                    if let Some(el) = c.buscar_mut(eid) {
                        el.poner_atr(&n, &nid);
                    }
                }
                // A repeated placeholder stops being one.
                if let Some(m) = marcador_de(&c).filter(|m| ocupados.contains(m)) {
                    let _ = m;
                    c.recorrer_mut(&mut |el| {
                        if el.es("nvPr") {
                            el.quitar("ph");
                        }
                    });
                }
                nuevos.push(c.id);
                let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
                let k = t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if f.es("extLst"))).unwrap_or(t.hijos.len());
                t.hijos.insert(k, Hijo::E(c));
            }
            Ok(nuevos)
        })
    }
    /// Inserts a shape made from its own XML in front. Returns its identifier.
    fn meter(&mut self, i: usize, hacer: impl FnOnce(&str, &str, &str, u32) -> String) -> R<u32> {
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let pp = x.0.raiz.prefijo().to_string();
            let pa = prefijo(&mut x.0.raiz, A, "a");
            let rp = prefijo(&mut x.0.raiz, RNS, "r");
            let n = siguiente_cnv(&x.0.raiz);
            let s = hacer(&pp, &pa, &rp, n);
            let f = x.0.de_texto(&s);
            let id = f.id;
            let t = arbol_mut(&mut x.0.raiz).ok_or("diapositiva sin formas")?;
            let k = t.hijos.iter().position(|h| matches!(h, Hijo::E(f) if f.es("extLst"))).unwrap_or(t.hijos.len());
            t.hijos.insert(k, Hijo::E(f));
            Ok(id)
        })
    }
    pub fn insertar_cuadro(&mut self, i: usize, c: [f32; 4]) -> R<u32> {
        let xf = xfrm_xml(c);
        self.meter(i, |p, a, _, n| {
            format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"CuadroTexto {n}\"/><{p}:cNvSpPr txBox=\"1\"/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom><{a}:noFill/></{p}:spPr><{p}:txBody><{a}:bodyPr wrap=\"square\" rtlCol=\"0\"><{a}:spAutoFit/></{a}:bodyPr><{a}:lstStyle/><{a}:p><{a}:endParaRPr lang=\"es-ES\" dirty=\"0\"/></{a}:p></{p}:txBody></{p}:sp>", xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:")))
        })
    }
    /// `k` is the position in `FORMAS`.
    pub fn insertar_forma(&mut self, i: usize, k: usize, c: [f32; 4]) -> R<u32> {
        let (nombre, geo) = FORMAS[k.min(FORMAS.len() - 1)];
        let linea = matches!(geo, "line" | "straightConnector1");
        let c = if linea { [c[0], c[1] + c[3] / 2., c[2], 0.] } else { c };
        let xf = xfrm_xml(c);
        self.meter(i, |p, a, _, n| {
            let xf = xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:"));
            let estilo = |ln: u32, relleno: u32, letra: &str| format!("<{p}:style><{a}:lnRef idx=\"{ln}\"><{a}:schemeClr val=\"accent1\">{}</{a}:schemeClr></{a}:lnRef><{a}:fillRef idx=\"{relleno}\"><{a}:schemeClr val=\"accent1\"/></{a}:fillRef><{a}:effectRef idx=\"0\"><{a}:schemeClr val=\"accent1\"/></{a}:effectRef><{a}:fontRef idx=\"minor\"><{a}:schemeClr val=\"{letra}\"/></{a}:fontRef></{p}:style>", if ln == 2 { format!("<{a}:shade val=\"50000\"/>") } else { String::new() });
            if linea {
                let punta = if geo == "straightConnector1" { format!("<{a}:ln w=\"19050\"><{a}:tailEnd type=\"triangle\"/></{a}:ln>") } else { format!("<{a}:ln w=\"19050\"/>") };
                format!("<{p}:cxnSp><{p}:nvCxnSpPr><{p}:cNvPr id=\"{n}\" name=\"{nombre} {n}\"/><{p}:cNvCxnSpPr/><{p}:nvPr/></{p}:nvCxnSpPr><{p}:spPr>{xf}<{a}:prstGeom prst=\"{geo}\"><{a}:avLst/></{a}:prstGeom>{punta}</{p}:spPr>{}</{p}:cxnSp>", estilo(1, 0, "tx1"))
            } else {
                format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{nombre} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{xf}<{a}:prstGeom prst=\"{geo}\"><{a}:avLst/></{a}:prstGeom></{p}:spPr>{}<{p}:txBody><{a}:bodyPr rtlCol=\"0\" anchor=\"ctr\"/><{a}:lstStyle/><{a}:p><{a}:pPr algn=\"ctr\"/><{a}:endParaRPr lang=\"es-ES\" dirty=\"0\"/></{a}:p></{p}:txBody></{p}:sp>", estilo(2, 1, "lt1"))
            }
        })
    }
    /// Centred image, no larger than two thirds of the slide.
    pub fn insertar_imagen(&mut self, i: usize, b: Vec<u8>, ext: &str, w: u32, h: u32) -> R<u32> {
        let parte = self.d(i).ok_or("no existe esa diapositiva")?.parte.clone();
        let ext = if ext == "jpeg" { "jpg" } else { ext };
        let media = self.parte_libre("ppt/media", "imagen", ext);
        let tipo = if ext == "jpg" { "image/jpeg".to_string() } else { format!("image/{ext}") };
        self.q.poner(&media, b);
        self.anadidas.push((media.clone(), tipo));
        let (sw, sh) = self.medidas();
        let (aw, ah) = (w.max(1) as f32 * 0.75, h.max(1) as f32 * 0.75);
        let k = (sw * 2. / 3. / aw).min(sh * 2. / 3. / ah).min(1.);
        let (cw, ch) = (aw * k, ah * k);
        let xf = xfrm_xml([(sw - cw) / 2., (sh - ch) / 2., cw, ch]);
        self.cargar(i)?;
        // The relationship and the image are undone together.
        self.agrupar(|e| {
            let rid = e.hacer(None, |e| Ok(anadir_rel(&mut e.tocar(i)?.1, dir_de(&parte), "image", &media, false)))?;
            e.meter(i, |p, a, r, n| {
                let xf = xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:"));
                format!("<{p}:pic><{p}:nvPicPr><{p}:cNvPr id=\"{n}\" name=\"Imagen {n}\"/><{p}:cNvPicPr><{a}:picLocks noChangeAspect=\"1\"/></{p}:cNvPicPr><{p}:nvPr/></{p}:nvPicPr><{p}:blipFill><{a}:blip {r}:embed=\"{rid}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch></{p}:blipFill><{p}:spPr>{xf}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom></{p}:spPr></{p}:pic>")
            })
        })
    }
    pub fn insertar_tabla(&mut self, i: usize, filas: usize, cols: usize) -> R<u32> {
        let (filas, cols) = (filas.clamp(1, 50), cols.clamp(1, 30));
        let (sw, sh) = self.medidas();
        let w = sw * 0.8;
        let alto_fila = 26.;
        let c = [(sw - w) / 2., (sh - alto_fila * filas as f32).max(0.) / 2., w, alto_fila * filas as f32];
        let ancho_col = emu(w / cols as f32);
        self.meter(i, |p, a, _, n| {
            let celda = format!("<{a}:tc><{a}:txBody><{a}:bodyPr/><{a}:lstStyle/><{a}:p><{a}:endParaRPr lang=\"es-ES\" dirty=\"0\"/></{a}:p></{a}:txBody><{a}:tcPr/></{a}:tc>");
            let fila = format!("<{a}:tr h=\"{}\">{}</{a}:tr>", emu(alto_fila), celda.repeat(cols));
            let rejilla = format!("<{a}:gridCol w=\"{ancho_col}\"/>").repeat(cols);
            format!(
                "<{p}:graphicFrame><{p}:nvGraphicFramePr><{p}:cNvPr id=\"{n}\" name=\"Tabla {n}\"/><{p}:cNvGraphicFramePr><{a}:graphicFrameLocks noGrp=\"1\"/></{p}:cNvGraphicFramePr><{p}:nvPr/></{p}:nvGraphicFramePr><{p}:xfrm><{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/></{p}:xfrm><{a}:graphic><{a}:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/table\"><{a}:tbl><{a}:tblPr firstRow=\"1\" bandRow=\"1\"><{a}:tableStyleId>{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}</{a}:tableStyleId></{a}:tblPr><{a}:tblGrid>{rejilla}</{a}:tblGrid>{}</{a}:tbl></{a}:graphicData></{a}:graphic></{p}:graphicFrame>",
                emu(c[0]),
                emu(c[1]),
                emu(c[2]),
                emu(c[3]),
                fila.repeat(filas)
            )
        })
    }

    // ---------- Text ----------

    /// Text body of a shape; created if it has none.
    fn cuerpo(x: &mut Arbol, forma: u32, cuerpo: u32) -> R<u32> {
        if cuerpo != 0 && x.raiz.buscar(cuerpo).is_some_and(|c| c.es("txBody")) {
            return Ok(cuerpo);
        }
        let pa = prefijo(&mut x.raiz, A, "a");
        let f = Self::forma_mut(x, forma)?;
        if !f.es("sp") {
            return Err("en esta forma no se puede escribir".into());
        }
        if let Some(t) = f.hijo("txBody") {
            return Ok(t.id);
        }
        let pre = f.prefijo().to_string();
        let s = format!("<{pre}:txBody><{pa}:bodyPr rtlCol=\"0\" anchor=\"ctr\"/><{pa}:lstStyle/><{pa}:p><{pa}:pPr algn=\"ctr\"/><{pa}:endParaRPr lang=\"es-ES\" dirty=\"0\"/></{pa}:p></{pre}:txBody>");
        let t = x.de_texto(&s);
        let id = t.id;
        let f = Self::forma_mut(x, forma)?;
        insertar(f, t, ORDEN_SP);
        Ok(id)
    }
    /// Changes the text of a shape. Returns the body (which may be new) and whatever `op` gives.
    pub fn texto<T>(&mut self, i: usize, forma: u32, cuerpo: u32, teclea: bool, op: impl FnOnce(&mut Arbol, &mut Elem, &str) -> T) -> R<(u32, T)> {
        self.cargar(i)?;
        let abierto = (teclea && cuerpo != 0).then_some((i, cuerpo));
        self.hacer(abierto, |e| {
            let x = e.tocar(i)?;
            let c = Self::cuerpo(&mut x.0, forma, cuerpo)?;
            let r = con_cuerpo(&mut x.0, c, op).ok_or("el texto ya no está")?;
            Ok((c, r))
        })
    }
    pub fn escribir(&mut self, i: usize, forma: u32, cuerpo: u32, desde: PosT, hasta: PosT, s: &str, formato: &[FormatoT]) -> R<(u32, PosT)> {
        let teclea = desde == hasta && !s.contains('\n') && s.chars().count() <= 2;
        self.texto(i, forma, cuerpo, teclea, |a, t, p| {
            let d = if desde != hasta { escritura::borrar(a, t, desde, hasta, p) } else { desde };
            escritura::escribir(a, t, d, s, formato, p)
        })
    }
    pub fn borrar_texto(&mut self, i: usize, forma: u32, cuerpo: u32, desde: PosT, hasta: PosT) -> R<(u32, PosT)> {
        self.texto(i, forma, cuerpo, true, |a, t, p| escritura::borrar(a, t, desde, hasta, p))
    }
    pub fn partir(&mut self, i: usize, forma: u32, cuerpo: u32, desde: PosT, hasta: PosT) -> R<(u32, PosT)> {
        self.texto(i, forma, cuerpo, false, |a, t, p| {
            let d = escritura::borrar(a, t, desde, hasta, p);
            escritura::partir(a, t, d, p)
        })
    }
    pub fn formatear(&mut self, i: usize, forma: u32, cuerpo: u32, desde: PosT, hasta: PosT, f: &FormatoT) -> R<u32> {
        self.texto(i, forma, cuerpo, false, |a, t, p| escritura::formatear(a, t, desde, hasta, f, p)).map(|r| r.0)
    }
    /// `actual`: level and bullet shown now in each paragraph of the range.
    pub fn parrafos(&mut self, i: usize, forma: u32, cuerpo: u32, desde: usize, hasta: usize, f: FormatoP, actual: &[(usize, u8)]) -> R<u32> {
        self.texto(i, forma, cuerpo, false, |a, t, p| escritura::parrafos_con(a, t, desde, hasta, f, actual, p)).map(|r| r.0)
    }
    /// Puts a web link on a stretch of text (`None` takes it away), with its relationship,
    /// as one step to undo.
    pub fn enlazar(&mut self, i: usize, forma: u32, cuerpo: u32, desde: PosT, hasta: PosT, destino: Option<&str>) -> R<u32> {
        let parte = self.estado.diapos.get(i).ok_or("no existe esa diapositiva")?.parte.clone();
        self.cargar(i)?;
        self.hacer(None, |e| {
            let x = e.tocar(i)?;
            let f = match destino {
                Some(d) => {
                    let id = anadir_rel(&mut x.1, dir_de(&parte), "hyperlink", d, true);
                    let r = prefijo(&mut x.0.raiz, RNS, "r");
                    FormatoT::Enlace(Some((format!("{r}:id"), id)))
                }
                None => FormatoT::Enlace(None),
            };
            let c = Self::cuerpo(&mut x.0, forma, cuerpo)?;
            con_cuerpo(&mut x.0, c, |a, t, p| escritura::formatear(a, t, desde, hasta, &f, p)).ok_or("el texto ya no está")?;
            Ok(c)
        })
    }
    /// The web address linked at a place of a body.
    pub fn enlace_en(&mut self, i: usize, cuerpo: u32, pos: PosT) -> Option<String> {
        self.tramo_enlace(i, cuerpo, pos).map(|x| x.0)
    }
    /// The web address linked at a place of a body, and the stretch it covers.
    pub fn tramo_enlace(&mut self, i: usize, cuerpo: u32, pos: PosT) -> Option<(String, PosT, PosT)> {
        let parte = self.estado.diapos.get(i)?.parte.clone();
        let x = self.xml(i).ok()?;
        let (id, a, b) = escritura::enlace_en(x.0.raiz.buscar(cuerpo)?, pos)?;
        lista_rels(&x.1, dir_de(&parte)).into_iter().find(|r| r.0 == id).filter(|r| r.1.externa).map(|r| (r.1.destino, a, b))
    }
    /// Text between two positions of a body.
    pub fn texto_entre(&mut self, i: usize, cuerpo: u32, desde: PosT, hasta: PosT) -> String {
        self.xml(i).ok().and_then(|x| x.0.raiz.buscar(cuerpo)).map_or(String::new(), |t| escritura::texto_entre(t, desde, hasta))
    }
    /// Paragraphs and the length of each.
    pub fn largos(&mut self, i: usize, cuerpo: u32) -> Vec<usize> {
        let Some(t) = self.xml(i).ok().and_then(|x| x.0.raiz.buscar(cuerpo)) else { return vec![0] };
        (0..escritura::num_parrafos(t).max(1)).map(|p| escritura::largo(t, p)).collect()
    }
    pub fn logico(&mut self, i: usize, cuerpo: u32, p: usize) -> String {
        self.xml(i).ok().and_then(|x| x.0.raiz.buscar(cuerpo)).and_then(|t| t.elems().filter(|e| e.es("p")).nth(p)).map(escritura::logico).unwrap_or_default()
    }

    // ---------- Save ----------

    /// The whole presentation, checked before it is accepted.
    pub fn bytes(&mut self) -> R<Vec<u8>> {
        self.q.renovar();
        for n in std::mem::take(&mut self.escritas) {
            match self.en_memoria.get(&clave(&n)) {
                Some(c) => self.q.cambios.insert(clave(&n), c.clone()),
                None => self.q.cambios.remove(&clave(&n)),
            };
        }
        // Edited masters, layouts and themes are already in the package, as they are drawn.
        self.sincronizar();
        let mut escritas: Vec<String> = vec![];
        let mut pres = self.pres.clone();
        self.apply_doc(&mut pres);
        let mut pres_rels = self.pres_rels.clone();
        let mut tipos = self.tipos.clone();
        let pp = pres.raiz.prefijo().to_string();
        let rp = pres.raiz.nombre_espacio(RNS).unwrap_or_else(|| prefijo(&mut pres.raiz, RNS, "r"));
        let pdir = dir_de(&self.pres_parte).to_string();
        let actuales: HashSet<String> = self.estado.diapos.iter().map(|d| clave(&d.parte)).collect();
        let mut nuevas_ct: Vec<(String, String)> = self.anadidas.clone();
        let mut borradas: Vec<String> = vec![];
        // Slides that are no longer there, with their notes.
        for p in self.originales.clone() {
            if actuales.contains(&clave(&p)) {
                continue;
            }
            let notas = self.q.relaciones(&p).into_values().find(|r| r.tipo == "notesSlide").map(|r| r.destino);
            for n in [Some(p.clone()), notas].into_iter().flatten() {
                borradas.push(n.clone());
                self.q.borrar(&n);
                escritas.push(n.clone());
                if self.q.existe(&rels_de(&n)) {
                    self.q.borrar(&rels_de(&n));
                    escritas.push(rels_de(&n));
                }
            }
        }
        // Relationships of the presentation: deleted ones out, new ones in.
        let rels_p = lista_rels(&pres_rels, &pdir);
        let quitar: Vec<String> = rels_p.iter().filter(|(_, r)| r.tipo == "slide" && !actuales.contains(&clave(&r.destino))).map(|r| r.0.clone()).collect();
        pres_rels.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr("Id").is_some_and(|i| quitar.contains(&i))));
        // Notes master, if new notes are needed and there is none.
        let notas_nuevas = self.estado.diapos.iter().any(|d| d.notas.is_some());
        let mut patron_notas = rels_p.values().find(|r| r.tipo == "notesMaster").map(|r| r.destino.clone());
        if notas_nuevas && patron_notas.is_none() {
            let pn = self.parte_libre("ppt/notesMasters", "notesMaster", "xml");
            let tn = self.parte_libre("ppt/theme", "theme", "xml");
            pon(&mut self.q, &mut escritas, &pn, plantilla::patron_notas().into_bytes());
            pon(&mut self.q, &mut escritas, &tn, plantilla::tema_notas().into_bytes());
            pon(&mut self.q, &mut escritas, &rels_de(&pn), plantilla::rels(&[("rId1", "theme", &relativa(dir_de(&pn), &tn))]).into_bytes());
            nuevas_ct.push((pn.clone(), CT_PATRON_NOTAS.into()));
            nuevas_ct.push((tn, CT_TEMA.into()));
            let rid = anadir_rel(&mut pres_rels, &pdir, "notesMaster", &pn, false);
            let mut l = pres.nuevo(&format!("{pp}:notesMasterIdLst"));
            let mut m = pres.nuevo(&format!("{pp}:notesMasterId"));
            m.poner_atr(&format!("{rp}:id"), &rid);
            l.hijos.push(Hijo::E(m));
            insertar(&mut pres.raiz, l, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
            patron_notas = Some(pn);
        }
        // The list of slides, in order.
        let mut lista = pres.nuevo(&format!("{pp}:sldIdLst"));
        for d in self.estado.diapos.clone() {
            // `poner_atr` would confuse `id` with `r:id`.
            let s = pres.de_texto(&format!("<{pp}:sldId id=\"{}\" {rp}:id=\"{}\"/>", d.sid, d.rid));
            lista.hijos.push(Hijo::E(s));
            if d.nueva {
                let mut e = pres_rels.nuevo(&{
                    let pre = pres_rels.raiz.prefijo();
                    if pre.is_empty() { "Relationship".to_string() } else { format!("{pre}:Relationship") }
                });
                e.poner_atr("Id", &d.rid);
                e.poner_atr("Type", &format!("{REL}/slide"));
                e.poner_atr("Target", &relativa(&pdir, &d.parte));
                pres_rels.raiz.hijos.push(Hijo::E(e));
                nuevas_ct.push((d.parte.clone(), CT_DIAPO.into()));
            }
            let Some((xml, rels)) = d.x.as_deref() else { continue };
            let mut rels = rels.clone();
            if let Some(texto) = &d.notas {
                let dir = dir_de(&d.parte).to_string();
                let existente = lista_rels(&rels, &dir).into_values().find(|r| r.tipo == "notesSlide").map(|r| r.destino).filter(|n| self.q.existe(n) && !borradas.contains(n));
                match existente {
                    Some(n) => {
                        let mut a = Arbol::leer(&self.q.parte(&n).map_err(err)?).map_err(err)?;
                        poner_texto_notas(&mut a, texto);
                        pon(&mut self.q, &mut escritas, &n, a.escribir());
                    }
                    None => {
                        let n = self.parte_libre("ppt/notesSlides", "notesSlide", "xml");
                        let ps = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Imagen de diapositiva 1\"/><p:cNvSpPr><a:spLocks noGrp=\"1\" noRot=\"1\" noChangeAspect=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"sldImg\"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Notas 2\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{}</p:txBody></p:sp>", notas_xml(texto, "a"));
                        let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:notes {NS}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>", plantilla::arbol("", &ps));
                        pon(&mut self.q, &mut escritas, &n, x.into_bytes());
                        let pn = patron_notas.clone().ok_or("falta el patrón de notas")?;
                        let nd = dir_de(&n).to_string();
                        pon(&mut self.q, &mut escritas, &rels_de(&n), plantilla::rels(&[("rId1", "notesMaster", &relativa(&nd, &pn)), ("rId2", "slide", &relativa(&nd, &d.parte))]).into_bytes());
                        nuevas_ct.push((n.clone(), CT_NOTAS.into()));
                        anadir_rel(&mut rels, &dir, "notesSlide", &n, false);
                    }
                }
            }
            if d.cambiada || d.nueva || d.notas.is_some() {
                pon(&mut self.q, &mut escritas, &d.parte, xml.escribir());
                pon(&mut self.q, &mut escritas, &rels_de(&d.parte), rels.escribir());
            }
        }
        pres.raiz.quitar("sldIdLst");
        if !lista.hijos.is_empty() {
            insertar(&mut pres.raiz, lista, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz"]);
        }
        // Content types.
        let tp = tipos.raiz.prefijo().to_string();
        let nombre = |l: &str| if tp.is_empty() { l.to_string() } else { format!("{tp}:{l}") };
        let fuera: HashSet<String> = borradas.iter().map(|b| clave(b)).collect();
        tipos.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("Override") && e.atr("PartName").is_some_and(|n| fuera.contains(&clave(&n)))));
        for (p, t) in nuevas_ct {
            let ext = p.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            let por_ext = tipos.raiz.elems().any(|e| e.es("Default") && e.atr("Extension").is_some_and(|x| x.eq_ignore_ascii_case(&ext)) && e.atr("ContentType").as_deref() == Some(t.as_str()));
            let ya = tipos.raiz.elems().any(|e| e.es("Override") && e.atr("PartName").is_some_and(|n| clave(&n) == clave(&p)));
            if !por_ext && !ya {
                let mut e = tipos.nuevo(&nombre("Override"));
                e.poner_atr("PartName", &format!("/{p}"));
                e.poner_atr("ContentType", &t);
                tipos.raiz.hijos.push(Hijo::E(e));
            }
        }
        let pres_parte = self.pres_parte.clone();
        pon(&mut self.q, &mut escritas, &pres_parte, pres.escribir());
        pon(&mut self.q, &mut escritas, &rels_de(&pres_parte), pres_rels.escribir());
        pon(&mut self.q, &mut escritas, "[Content_Types].xml", tipos.escribir());
        self.escritas = escritas;
        let b = self.q.escribir().map_err(err)?;
        self.comprobar(&b)?;
        Ok(b)
    }
    /// Reads back what was written: the slide list must come out the same and each slide must read.
    fn comprobar(&self, b: &[u8]) -> R<()> {
        let mal = || "al comprobar el archivo no salía lo mismo; no se ha tocado el original".to_string();
        let mut q = Paquete::de_bytes(b.to_vec()).map_err(err)?;
        let p = q.principal().map_err(err)?;
        let x = q.xml(&p).map_err(err)?;
        let rels = q.relaciones(&p);
        let partes: Vec<String> = x.hijo("sldIdLst").into_iter().flat_map(|l| l.todos("sldId")).filter_map(|s| rels.get(s.rel("id")?)).map(|r| r.destino.clone()).collect();
        if partes.len() != self.num() || partes.iter().zip(&self.estado.diapos).any(|(a, d)| clave(a) != clave(&d.parte)) {
            return Err(mal());
        }
        for d in self.estado.diapos.iter().filter(|d| d.cambiada || d.nueva) {
            let a = q.parte(&d.parte).ok().and_then(|b| Arbol::leer(&b).ok()).ok_or_else(mal)?;
            if !a.raiz.es("sld") {
                return Err(mal());
            }
        }
        Ok(())
    }
}

/// Position used for the slide number field: masters and layouts show the first.
fn numero(i: usize) -> usize {
    if i >= PATRON { 0 } else { i }
}
fn pon(q: &mut Paquete, escritas: &mut Vec<String>, n: &str, b: Vec<u8>) {
    q.poner(n, b);
    escritas.push(n.to_string());
}
/// Next free shape identifier (`cNvPr`) on a slide.
fn siguiente_cnv(raiz: &Elem) -> u32 {
    let mut m = 1;
    raiz.recorrer(&mut |e| {
        if e.es("cNvPr") {
            m = m.max(e.atr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0).min(1 << 30));
        }
    });
    m + 1
}
fn marcador_de(e: &Elem) -> Option<(String, Option<String>)> {
    let ph = e.elems().find(|h| h.local().starts_with("nv"))?.hijo("nvPr")?.hijo("ph")?;
    Some((ph.atr("type").unwrap_or("obj".into()), ph.atr("idx")))
}
fn xfrm_de(s: &Elem) -> Option<&Elem> {
    match s.local() {
        "graphicFrame" => s.hijo("xfrm"),
        "grpSp" => s.hijo("grpSpPr")?.hijo("xfrm"),
        _ => s.hijo("spPr")?.hijo("xfrm"),
    }
}
fn xfrm_xml(c: [f32; 4]) -> String {
    format!("<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", emu(c[0]), emu(c[1]), emu(c[2].max(0.)), emu(c[3].max(0.)))
}
/// Writes the place of a shape, creating its `xfrm` if it was inherited.
fn poner_xfrm(a: &mut Arbol, s: &mut Elem, [x, y, w, h]: [f32; 4], pa: &str) {
    let pre = s.prefijo().to_string();
    let n = |p: &str, l: &str| if p.is_empty() { l.to_string() } else { format!("{p}:{l}") };
    let grupo = s.es("grpSp");
    let cont = match s.local() {
        "graphicFrame" => None,
        "grpSp" => Some("grpSpPr"),
        "sp" | "cxnSp" | "pic" => Some("spPr"),
        _ => return,
    };
    let padre: &mut Elem = match cont {
        Some(c) => {
            if s.hijo(c).is_none() {
                let e = a.nuevo(&n(&pre, c));
                insertar(s, e, &["nvSpPr", "nvCxnSpPr", "nvPicPr", "nvGrpSpPr", "spPr", "grpSpPr", "style", "txBody", "extLst"]);
            }
            s.hijo_mut(c).expect("contenedor")
        }
        None => s,
    };
    if padre.hijo("xfrm").is_none() {
        let p = if cont.is_none() { pre.clone() } else { pa.to_string() };
        let mut xf = a.nuevo(&n(&p, "xfrm"));
        for k in ["off", "ext"].into_iter().chain(if grupo { ["chOff", "chExt"].as_slice() } else { [].as_slice() }.iter().copied()) {
            let e = a.nuevo(&n(pa, k));
            xf.hijos.push(Hijo::E(e));
        }
        if grupo {
            // Without a place of its own, its shapes were in slide measurements.
            for (k, v) in [("chOff", [x, y]), ("chExt", [w, h])] {
                if let Some(e) = xf.hijo_mut(k) {
                    let (a1, a2) = if k == "chOff" { ("x", "y") } else { ("cx", "cy") };
                    e.poner_atr(a1, &emu(v[0]));
                    e.poner_atr(a2, &emu(v[1]));
                }
            }
        }
        if cont.is_some() {
            insertar(padre, xf, ORDEN_SPPR);
        } else {
            insertar(padre, xf, &["nvGraphicFramePr", "xfrm", "graphic", "extLst"]);
        }
    }
    let xf = padre.hijo_mut("xfrm").expect("xfrm");
    if xf.hijo("off").is_none() {
        let e = a.nuevo(&n(pa, "off"));
        xf.hijos.insert(0, Hijo::E(e));
    }
    if xf.hijo("ext").is_none() {
        let e = a.nuevo(&n(pa, "ext"));
        let k = xf.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("off"))).map_or(0, |k| k + 1);
        xf.hijos.insert(k, Hijo::E(e));
    }
    let off = xf.hijo_mut("off").expect("off");
    off.poner_atr("x", &emu(x));
    off.poner_atr("y", &emu(y));
    let ext = xf.hijo_mut("ext").expect("ext");
    ext.poner_atr("cx", &emu(w.max(0.)));
    ext.poner_atr("cy", &emu(h.max(0.)));
}
/// Changes the text of the notes placeholder of a notes part.
fn poner_texto_notas(a: &mut Arbol, texto: &str) {
    let pa = a.raiz.nombre_espacio(A).unwrap_or("a".into());
    let pp = a.raiz.prefijo().to_string();
    let body = arbol_de(&a.raiz).and_then(|t| t.elems().find(|s| marcador_de(s).is_some_and(|m| m.0 == "body")).map(|s| s.id));
    let cuerpo = format!("<{pp}:txBody><{pa}:bodyPr/><{pa}:lstStyle/>{}</{pp}:txBody>", notas_xml(texto, &pa));
    let nuevo = a.de_texto(&cuerpo);
    match body.and_then(|id| a.raiz.buscar_mut(id)) {
        Some(s) => {
            let antiguo = s.hijo("txBody").cloned();
            let mut n = nuevo;
            // The text box properties are kept.
            if let Some(v) = antiguo {
                for k in ["bodyPr", "lstStyle"] {
                    if let (Some(x), Some(d)) = (v.hijo(k), n.hijo_mut(k)) {
                        *d = x.clone();
                    }
                }
            }
            s.quitar("txBody");
            insertar(s, n, ORDEN_SP);
        }
        None => {
            let sig = siguiente_cnv(&a.raiz);
            let s = a.de_texto(&format!("<{pp}:sp><{pp}:nvSpPr><{pp}:cNvPr id=\"{sig}\" name=\"Notas\"/><{pp}:cNvSpPr/><{pp}:nvPr><{pp}:ph type=\"body\" idx=\"1\"/></{pp}:nvPr></{pp}:nvSpPr><{pp}:spPr/>{cuerpo}</{pp}:sp>"));
            if let Some(t) = arbol_mut(&mut a.raiz) {
                t.hijos.push(Hijo::E(s));
            }
        }
    }
}

#[cfg(test)]
#[path = "pruebas_edicion.rs"]
mod pruebas;

#[path = "edicion_mas.rs"]
mod mas;
pub use mas::{Hallazgo, Tabla};
