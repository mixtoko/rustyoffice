//! PowerPoint presentations: each slide is drawn as a page.
pub mod animacion;
pub mod edicion;
mod escritura;
mod hatch;
mod layers;
mod measure;
pub use layers::LayerState;
pub mod plantilla;
mod tabla;
mod texto;
pub mod transicion;

use dibujo::figura::Parada;
use dibujo::geometria::{self, Trazado};
use dibujo::{Color, Figura, Fuentes, Orden, Patron, Pintura, Trazo};
use maquetacion::{EnlacePag, Pagina, TextoPag};
use ooxml::tema::{mezclar, Tema};
use ooxml::xml::Nodo;
use ooxml::{Error, Paquete, Relaciones};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;
use texto::Herencia;

const EMU: f32 = 12_700.;
const MAX_PROF: usize = 20;
/// Across all slides.
const MAX_FORMAS: usize = 200_000;
const MAX_LETRAS: usize = 4_000_000;
const MAX_IMAGENES: usize = 1 << 30;

pub struct Presentacion {
    pub paginas: Vec<Pagina>,
    /// Those that are not shown in the slideshow.
    pub ocultas: Vec<bool>,
    pub notas: Vec<String>,
    pub avisos: Vec<String>,
    /// How each slide comes in during the slideshow.
    pub transiciones: Vec<transicion::Transicion>,
}

/// Top-level shape of a slide, as it was drawn. Only when editing.
#[derive(Clone, Debug, Default)]
pub struct FormaVista {
    /// Element of the slide tree.
    pub id: u32,
    pub caja: [f32; 4],
    pub giro: f32,
    /// Its orders within the page.
    pub ordenes: (usize, usize),
    /// Placeholder type, if it is one.
    pub marcador: Option<String>,
    /// Line or connector: grabbed by its ends.
    pub linea: bool,
    /// Flipped horizontally and vertically: for a line, which corner is its start.
    pub volteo: (bool, bool),
    pub texto: Option<TextoVista>,
    /// Sample text of an empty placeholder, which is not saved.
    pub pista: Vec<Orden>,
    /// A table's cells, each with its own text.
    pub celdas: Vec<CeldaVista>,
    /// Preset of an elbow or curved connector, whose path is not the straight line between its ends.
    pub connector_preset: Option<String>,
}
/// A table cell as drawn, for writing in it.
#[derive(Clone, Debug, Default)]
pub struct CeldaVista {
    pub fila: usize,
    pub col: usize,
    pub caja: [f32; 4],
    pub texto: TextoVista,
}
/// Text of a shape: where each run ended up, for the cursor.
#[derive(Clone, Debug, Default)]
pub struct TextoVista {
    /// `txBody` of the tree, or zero if the shape has no text yet.
    pub cuerpo: u32,
    pub caja: [f32; 4],
    pub hitos: Vec<Hito>,
    pub parrafos: Vec<ParInfo>,
}
/// Piece of a line with a single format.
#[derive(Clone, Debug)]
pub struct Hito {
    pub par: usize,
    /// Bytes of the paragraph's logical text.
    pub ini: usize,
    pub fin: usize,
    pub linea: usize,
    pub x: f32,
    pub y: f32,
    pub h: f32,
    pub tam: f32,
    pub forma: Arc<dibujo::Forma>,
    /// Logical text of `ini..fin`, which may not be the drawn one (capitals).
    pub log: String,
    pub letra: LetraInfo,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LetraInfo {
    pub fuente: String,
    pub tam: f32,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
    pub color: Color,
}
#[derive(Clone, Debug, Default)]
pub struct ParInfo {
    /// 0 left, 1 centre, 2 right, 3 justified.
    pub alin: u8,
    pub nivel: usize,
    /// 0 no bullet, 1 bullet, 2 number.
    pub vineta: u8,
    pub letra: LetraInfo,
}
impl Hito {
    /// Distance from the start of the run to a logical byte.
    pub fn x_de(&self, b: usize) -> f32 {
        let n = self.log.get(..b.saturating_sub(self.ini).min(self.log.len())).map_or(self.log.chars().count(), |s| s.chars().count());
        let d = self.forma.texto.char_indices().nth(n).map_or(self.forma.texto.len(), |c| c.0);
        self.forma.x_de(d) * self.tam
    }
    /// Logical byte closest to a distance from the start.
    pub fn byte_en(&self, x: f32) -> usize {
        let d = self.forma.byte_en(x / self.tam.max(0.01));
        let n = self.forma.texto.get(..d).map_or(0, |s| s.chars().count());
        self.ini + self.log.char_indices().nth(n).map_or(self.log.len(), |c| c.0)
    }
}

/// Measurement in points.
pub(crate) fn emu(n: &Nodo, k: &str) -> f32 {
    n.num::<f32>(k).filter(|x| x.is_finite()).map_or(0., |x| (x / EMU).clamp(-1e5, 1e5))
}
pub(crate) fn si(s: Option<&str>) -> bool {
    matches!(s, Some("1" | "true"))
}

/// Drawing that can still be moved or rotated.
#[derive(Default)]
pub(crate) struct Lote {
    pub ord: Vec<Orden>,
    pub textos: Vec<TextoPag>,
    pub enlaces: Vec<EnlacePag>,
    /// Only when editing.
    pub hitos: Vec<Hito>,
    pub pars: Vec<ParInfo>,
}
impl Lote {
    pub fn meter(&mut self, mut o: Lote) {
        self.ord.append(&mut o.ord);
        self.textos.append(&mut o.textos);
        self.enlaces.append(&mut o.enlaces);
        self.hitos.append(&mut o.hitos);
        self.pars.append(&mut o.pars);
    }
    /// Rotates clockwise.
    pub fn girar(&mut self, cx: f32, cy: f32, grados: f32) {
        let (s, c) = grados.to_radians().sin_cos();
        let f = move |p: (f32, f32)| {
            let (x, y) = (p.0 - cx, p.1 - cy);
            (cx + x * c - y * s, cy + x * s + y * c)
        };
        let caja = |x: f32, y: f32, w: f32, h: f32| vec![(vec![f((x, y)), f((x + w, y)), f((x + w, y + h)), f((x, y + h))], true)];
        // A rotated crop does not exist: it is removed.
        self.ord.retain(|o| !matches!(o, Orden::Recorte { .. } | Orden::FinRecorte));
        for o in &mut self.ord {
            match o {
                Orden::Texto { x, y, giro, .. } => {
                    (*x, *y) = f((*x, *y));
                    *giro = (*giro - grados).rem_euclid(360.);
                }
                Orden::Linea { x0, y0, x1, y1, .. } => {
                    (*x0, *y0) = f((*x0, *y0));
                    (*x1, *y1) = f((*x1, *y1));
                }
                Orden::Poligono { puntos, .. } => puntos.iter_mut().for_each(|p| *p = f(*p)),
                Orden::Figura(g) => g.transformar(&f),
                Orden::Rect { x, y, w, h, color } => *o = Orden::Figura(Box::new(Figura { contornos: caja(*x, *y, *w, *h), relleno: Some(Pintura::Liso(*color, 1.)), trazo: None })),
                Orden::Velo { x, y, w, h, color, alfa } => *o = Orden::Figura(Box::new(Figura { contornos: caja(*x, *y, *w, *h), relleno: Some(Pintura::Liso(*color, *alfa)), trazo: None })),
                Orden::Imagen { x, y, w, h, datos, recorte } => {
                    let mut g = Figura { contornos: vec![(vec![(*x, *y), (*x + *w, *y), (*x + *w, *y + *h), (*x, *y + *h)], true)], relleno: Some(Pintura::Imagen { datos: datos.clone(), recorte: *recorte, m: [*w, 0., 0., *h, *x, *y], alfa: 1. }), trazo: None };
                    g.transformar(&f);
                    *o = Orden::Figura(Box::new(g));
                }
                Orden::Recorte { .. } | Orden::FinRecorte => {}
            }
        }
        // Search marks the place, though not the slant.
        for t in &mut self.textos {
            let p = f((t.x + t.w / 2., t.y + t.h / 2.));
            (t.x, t.y) = (p.0 - t.w / 2., p.1 - t.h / 2.);
        }
        for e in &mut self.enlaces {
            let p = f((e.caja[0] + e.caja[2] / 2., e.caja[1] + e.caja[3] / 2.));
            (e.caja[0], e.caja[1]) = (p.0 - e.caja[2] / 2., p.1 - e.caja[3] / 2.);
        }
    }
}

/// Part read, with its relationships.
struct Parte {
    nodo: Nodo,
    rels: Arc<Relaciones>,
}
/// What was read that is useful for drawing again: masters, layouts, images and styles.
#[derive(Default)]
pub struct Cache {
    partes: HashMap<String, Option<Arc<Parte>>>,
    imagenes: HashMap<String, Option<Arc<Vec<u8>>>>,
    defecto: Option<Nodo>,
    tablas: Option<Nodo>,
}
pub(crate) struct Motor<'a> {
    q: &'a mut Paquete,
    pub fuentes: &'a mut Fuentes,
    partes: HashMap<String, Option<Arc<Parte>>>,
    imagenes: HashMap<String, Option<Arc<Vec<u8>>>>,
    queda: usize,
    formas: usize,
    pub letras: usize,
    avisos: BTreeSet<String>,
    defecto: Option<Nodo>,
    tablas: Option<Nodo>,
    /// Records where each shape and each run of text ends up.
    pub editar: bool,
    /// When typing: only that shape of the slide.
    solo: Option<u32>,
    layers: LayerState,
}
impl<'a> Motor<'a> {
    fn con(q: &'a mut Paquete, fuentes: &'a mut Fuentes, c: &mut Cache, editar: bool) -> Motor<'a> {
        let (partes, imagenes) = (std::mem::take(&mut c.partes), std::mem::take(&mut c.imagenes));
        Motor { q, fuentes, partes, imagenes, queda: MAX_IMAGENES, formas: MAX_FORMAS, letras: MAX_LETRAS, avisos: BTreeSet::new(), defecto: c.defecto.clone(), tablas: c.tablas.clone(), editar, solo: None, layers: LayerState::default() }
    }
    fn guardar(self, c: &mut Cache) -> BTreeSet<String> {
        (c.partes, c.imagenes) = (self.partes, self.imagenes);
        self.avisos
    }
}
impl Motor<'_> {
    fn parte(&mut self, n: &str, guardar: bool) -> Option<Arc<Parte>> {
        if let Some(p) = self.partes.get(n) {
            return p.clone();
        }
        let p = self.q.xml(n).ok().map(|nodo| Arc::new(Parte { nodo, rels: Arc::new(self.q.relaciones(n)) }));
        if guardar {
            self.partes.insert(n.into(), p.clone());
        }
        p
    }
    fn de_tipo(&mut self, p: &Parte, tipo: &str) -> Option<Arc<Parte>> {
        let d = p.rels.values().find(|r| r.tipo == tipo && !r.externa)?.destino.clone();
        self.parte(&d, true)
    }
    fn imagen(&mut self, rels: &Relaciones, id: &str) -> Option<Arc<Vec<u8>>> {
        let r = rels.get(id)?;
        if r.externa {
            self.avisos.insert("imagen externa no descargada".into());
            return None;
        }
        if !self.imagenes.contains_key(&r.destino) {
            let b = self.q.parte(&r.destino).ok().filter(|b| dibujo::lienzo::imagen_compatible(b) && b.len() <= self.queda).map(Arc::new);
            self.queda -= b.as_ref().map_or(0, |b| b.len());
            if b.is_none() {
                let ext = r.destino.rsplit('.').next().unwrap_or("").to_uppercase();
                self.avisos.insert(format!("imagen {ext} no compatible"));
            }
            self.imagenes.insert(r.destino.clone(), b);
        }
        self.imagenes[&r.destino].clone()
    }
}

/// Slide being drawn.
pub(crate) struct Lamina<'a, 'b> {
    pub m: &'a mut Motor<'b>,
    pub tema: Tema,
    estilos: Option<Arc<Parte>>,
    patron: Option<Arc<Parte>>,
    diseno: Option<Arc<Parte>>,
    pub rels: Arc<Relaciones>,
    pub numero: i64,
    /// Colour underneath, for translucent text.
    pub fondo: Color,
    /// Only when editing: shapes of the slide and what the last one drawn left recorded.
    pub formas: Vec<FormaVista>,
    ultima: Option<(Sitio, Option<TextoVista>, Vec<Orden>)>,
    /// Cells of the last table drawn while editing.
    pub(crate) celdas: Vec<CeldaVista>,
}

/// Where a shape goes.
#[derive(Clone, Copy, Default)]
struct Sitio {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    giro: f32,
    fh: bool,
    fv: bool,
}
fn sitio(x: &Nodo) -> Option<Sitio> {
    let (o, e) = (x.hijo("off")?, x.hijo("ext")?);
    Some(Sitio {
        x: emu(o, "x"),
        y: emu(o, "y"),
        w: emu(e, "cx").max(0.),
        h: emu(e, "cy").max(0.),
        giro: x.num::<f32>("rot").filter(|r| r.is_finite()).map_or(0., |r| (r / 60_000.) % 360.),
        fh: si(x.atr("flipH")),
        fv: si(x.atr("flipV")),
    })
}
/// From the measurements inside a group to those of the page.
#[derive(Clone, Copy)]
struct Paso {
    ox: f32,
    oy: f32,
    ex: f32,
    ey: f32,
    x: f32,
    y: f32,
}
impl Paso {
    const NADA: Paso = Paso { ox: 0., oy: 0., ex: 1., ey: 1., x: 0., y: 0. };
    fn lleva(&self, s: Sitio) -> Sitio {
        Sitio { x: (s.x - self.ox) * self.ex + self.x, y: (s.y - self.oy) * self.ey + self.y, w: s.w * self.ex, h: s.h * self.ey, ..s }
    }
}

fn marcador(n: &Nodo) -> Option<(&str, Option<&str>)> {
    let p = n.hijos.iter().find(|h| h.nombre.starts_with("nv"))?.hijo("nvPr")?.hijo("ph")?;
    Some((p.atr("type").unwrap_or("obj"), p.atr("idx")))
}
fn familia(t: &str) -> &str {
    match t {
        "ctrTitle" | "title" => "title",
        "dt" | "ftr" | "sldNum" | "hdr" => t,
        _ => "body",
    }
}
/// Shape a placeholder inherits from.
fn heredada<'n>(p: &'n Nodo, t: &str, idx: Option<&str>, patron: bool) -> Option<&'n Nodo> {
    let arbol = p.ruta(&["cSld", "spTree"])?;
    let v: Vec<_> = arbol.hijos.iter().filter_map(|s| Some((s, marcador(s)?))).collect();
    let por_idx = (!patron).then(|| idx.and_then(|i| v.iter().find(|x| x.1 .1 == Some(i)))).flatten();
    por_idx.or_else(|| v.iter().find(|x| x.1 .0 == t)).or_else(|| v.iter().find(|x| familia(x.1 .0) == familia(t) && (patron || familia(t) != "body"))).map(|x| x.0)
}

impl Lamina<'_, '_> {
    fn formato(&self, lista: &str, i: usize) -> Option<&Nodo> {
        self.estilos.as_ref()?.nodo.buscar("fmtScheme")?.hijo(lista)?.hijos.get(i)
    }
    /// Fill of an element that carries it inside. `None` if it says nothing; `Some(None)` if it has no fill.
    pub(crate) fn relleno(&mut self, n: &Nodo, ph: Option<Color>, c: [f32; 4], rels: &Relaciones) -> Option<Option<Pintura>> {
        n.hijos.iter().find_map(|f| self.un_relleno(f, ph, c, rels))
    }
    fn un_relleno(&mut self, f: &Nodo, ph: Option<Color>, [x, y, w, h]: [f32; 4], rels: &Relaciones) -> Option<Option<Pintura>> {
        Some(match &*f.nombre {
            "noFill" => None,
            "solidFill" => self.tema.color_alfa(f, ph).map(|(c, a)| Pintura::Liso(c, a as f32)),
            "gradFill" => {
                let mut v: Vec<Parada> = f.hijo("gsLst").into_iter().flat_map(|l| l.todos("gs")).take(100).filter_map(|g| {
                    let (c, a) = self.tema.color_alfa(g, ph)?;
                    Some((g.num::<f32>("pos").unwrap_or(0.).clamp(0., 100_000.) / 100_000., c, a as f32))
                }).collect();
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                if v.is_empty() {
                    return Some(None);
                }
                let (cx, cy) = (x + w / 2., y + h / 2.);
                Some(if let Some(p) = f.hijo("path") {
                    let r = |k: &str| p.hijo("fillToRect").and_then(|r| r.num::<f32>(k)).unwrap_or(0.).clamp(0., 100_000.) / 100_000.;
                    let centro = (x + w * (r("l") + 1. - r("r")) / 2., y + h * (r("t") + 1. - r("b")) / 2.);
                    let radio = (centro.0 - x).max(x + w - centro.0).hypot((centro.1 - y).max(y + h - centro.1));
                    Pintura::Radial { centro, radio: radio.max(1.), paradas: v }
                } else {
                    let a = f.hijo("lin").and_then(|l| l.num::<f32>("ang")).unwrap_or(0.);
                    let (s, c) = (a / 60_000.).to_radians().sin_cos();
                    let m = ((w * c).abs() + (h * s).abs()) / 2.;
                    Pintura::Lineal { a: (cx - c * m, cy - s * m), b: (cx + c * m, cy + s * m), paradas: v }
                })
            }
            "blipFill" => {
                let b = f.hijo("blip")?;
                let datos = b.rel("embed").or(b.rel("link")).and_then(|i| self.m.imagen(rels, i));
                let Some(mut datos) = datos else { return Some(None) };
                // Two tints or greys, widely used in theme backgrounds.
                let tintas = match b.hijo("duotone") {
                    Some(d) => {
                        let v: Vec<Color> = d.hijos.iter().filter_map(|c| {
                            let mut n = Nodo::default();
                            n.hijos.push(c.clone());
                            self.tema.color_alfa(&n, ph)
                        }).map(|c| c.0).collect();
                        (v.len() == 2).then(|| (v[0], v[1]))
                    }
                    None => b.hijo("grayscl").map(|_| (0, 0xFFFFFF)),
                };
                if let Some((c0, c1)) = tintas {
                    let k = format!("{:p} {c0:06x} {c1:06x}", Arc::as_ptr(&datos));
                    let original = datos.clone();
                    let r = self.m.imagenes.entry(k).or_insert_with(|| dibujo::lienzo::recolorear(&original, &std::array::from_fn(|i| mezclar(c0, c1, i as f64 / 255.))).map(Arc::new));
                    if let Some(n) = r {
                        datos = n.clone();
                    }
                }
                let r = |n: Option<&Nodo>, k: &str| n.and_then(|n| n.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.) / 100_000.;
                let s = f.hijo("srcRect");
                let mut rec = [r(s, "l"), r(s, "t"), r(s, "r"), r(s, "b")];
                // A negative crop leaves space around.
                let aire = rec.map(|v| (-v).clamp(0., 10.));
                rec = rec.map(|v| v.clamp(0., 0.95));
                let e = f.ruta(&["stretch", "fillRect"]);
                let d = [r(e, "l"), r(e, "t"), r(e, "r"), r(e, "b")].map(|v| v.clamp(-10., 0.95));
                let (x, y, w, h) = (x + w * d[0], y + h * d[1], w * (1. - d[0] - d[2]).max(0.01), h * (1. - d[1] - d[3]).max(0.01));
                let (tw, th) = (1. + aire[0] + aire[2], 1. + aire[1] + aire[3]);
                let m = [w / tw, 0., 0., h / th, x + w * aire[0] / tw, y + h * aire[1] / th];
                let alfa = b.hijo("alphaModFix").and_then(|a| a.num::<f32>("amt")).map_or(1., |a| (a / 100_000.).clamp(0., 1.));
                Some(Pintura::Imagen { datos, recorte: rec, m, alfa })
            }
            // A hatch: its background here, its lines with the shape (`hatch::lines`).
            "pattFill" if f.atr("prst").is_some_and(hatch::is_hatch) => f.hijo("bgClr").and_then(|c| self.tema.color_alfa(c, ph)).filter(|c| c.1 > 0.).map(|(c, a)| Pintura::Liso(c, a as f32)),
            "pattFill" => {
                let c = |k: &str| f.hijo(k).and_then(|c| self.tema.color_dml(c));
                let t = f.atr("prst").and_then(|p| p.strip_prefix("pct")).and_then(|p| p.parse::<f64>().ok()).map_or(0.35, |p| p / 100.);
                Some(Pintura::Liso(mezclar(c("bgClr").unwrap_or(0xFFFFFF), c("fgClr").unwrap_or(0), t), 1.))
            }
            _ => return None,
        })
    }
    pub(crate) fn trazo(&self, capas: &[&Nodo], estilo: Option<(usize, Option<Color>)>) -> Option<Trazo> {
        let base = estilo.filter(|e| e.0 > 0).and_then(|(i, c)| Some((self.formato("lnStyleLst", i - 1)?, c)));
        let pinta = |n: &Nodo, ph| -> Option<Option<(Color, f64)>> {
            n.hijos.iter().find_map(|f| match &*f.nombre {
                "noFill" => Some(None),
                "solidFill" | "pattFill" => Some(self.tema.color_alfa(f, ph).or_else(|| self.tema.color_alfa(f.hijo("fgClr")?, ph))),
                "gradFill" => Some(f.ruta(&["gsLst", "gs"]).and_then(|g| self.tema.color_alfa(g, ph))),
                _ => None,
            })
        };
        let (color, alfa) = capas.iter().find_map(|n| pinta(n, None)).or_else(|| base.and_then(|(n, c)| pinta(n, c)))??;
        let todos = || capas.iter().copied().chain(base.map(|b| b.0));
        let grosor = todos().find_map(|n| n.atr("w").map(|_| emu(n, "w"))).unwrap_or(0.75).clamp(0.1, 500.);
        let patron = match todos().find_map(|n| n.hijo("prstDash")).and_then(|d| d.atr("val")) {
            Some("dot" | "sysDot") => Patron::Puntos,
            Some(d) if d != "solid" => Patron::Rayas,
            _ => Patron::Continuo,
        };
        Some(Trazo { grosor, color, alfa: alfa as f32, patron })
    }

    fn arbol(&mut self, n: &Nodo, rels: &Arc<Relaciones>, paso: Paso, marcadores: bool, prof: usize, o: &mut Lote) {
        if prof > MAX_PROF {
            self.m.avisos.insert("formas demasiado anidadas, no visibles".into());
            return;
        }
        for s in &n.hijos {
            if self.m.formas == 0 {
                self.m.avisos.insert("hay demasiadas formas: no se ven todas".into());
                return;
            }
            // What the master and the layout leave to be filled is not painted.
            if !marcadores && marcador(s).is_some() {
                continue;
            }
            if marcadores && prof == 0 && self.m.solo.is_some_and(|i| i != s.id) {
                continue;
            }
            let oculta = s.hijos.first().and_then(|n| n.hijo("cNvPr")).is_some_and(|c| si(c.atr("hidden")));
            let (shown, editable) = self.m.layers.of(s);
            if oculta || !shown {
                continue;
            }
            self.m.formas -= 1;
            let apunta = self.m.editar && marcadores && prof == 0 && editable;
            let (o0, h0, p0) = (o.ord.len(), o.hitos.len(), o.pars.len());
            self.ultima = None;
            self.celdas.clear();
            self.una_forma(s, rels, paso, marcadores, prof, o);
            if apunta {
                self.apuntar(s, o, (o0, h0, p0));
            }
        }
    }
    /// What is needed to select, move and type in a shape of the slide.
    fn apuntar(&mut self, s: &Nodo, o: &mut Lote, (o0, h0, p0): (usize, usize, usize)) {
        let (sitio_, mut texto, pista) = match self.ultima.take() {
            Some(u) => (Some(u.0), u.1, u.2),
            None => (None, None, vec![]),
        };
        let caja = match &*s.nombre {
            "graphicFrame" => s.hijo("xfrm").and_then(sitio),
            "grpSp" => s.ruta(&["grpSpPr", "xfrm"]).and_then(sitio),
            _ => sitio_,
        };
        let Some(g) = caja else { return };
        let geo = s.ruta(&["spPr", "prstGeom"]).and_then(|g| g.atr("prst")).unwrap_or("");
        let linea = s.es("cxnSp") || geo == "line" || geo.contains("Connector");
        if let Some(t) = &mut texto {
            t.hitos = o.hitos.drain(h0..).collect();
            t.parrafos = o.pars.drain(p0..).collect();
        }
        o.hitos.truncate(h0);
        o.pars.truncate(p0);
        let celdas = if s.es("graphicFrame") { std::mem::take(&mut self.celdas) } else { vec![] };
        self.formas.push(FormaVista { id: s.id, caja: [g.x, g.y, g.w, g.h], giro: g.giro, ordenes: (o0, o.ord.len()), marcador: marcador(s).map(|m| m.0.to_string()), linea, volteo: (g.fh, g.fv), texto, pista, celdas, connector_preset: (geo.starts_with("bent") || geo.starts_with("curved")).then(|| geo.to_string()) });
    }
    fn una_forma(&mut self, s: &Nodo, rels: &Arc<Relaciones>, paso: Paso, marcadores: bool, prof: usize, o: &mut Lote) {
        {
            match &*s.nombre {
                "sp" | "cxnSp" | "pic" => self.forma(s, rels, paso, o),
                "graphicFrame" => self.marco(s, rels, paso, prof, o),
                "grpSp" => {
                    let Some(x) = s.ruta(&["grpSpPr", "xfrm"]) else {
                        self.arbol(s, rels, paso, marcadores, prof + 1, o);
                        return;
                    };
                    let Some(g) = sitio(x).map(|g| paso.lleva(g)) else { return };
                    let par = |k: &str, a: &str, b: &str, d: (f32, f32)| x.hijo(k).map_or(d, |q| (emu(q, a), emu(q, b)));
                    let (ox, oy) = par("chOff", "x", "y", (0., 0.));
                    let (cw, ch) = par("chExt", "cx", "cy", (g.w, g.h));
                    let p = Paso { ox, oy, ex: if cw > 0. { (g.w / cw).min(1e4) } else { 1. }, ey: if ch > 0. { (g.h / ch).min(1e4) } else { 1. }, x: g.x, y: g.y };
                    // A group's fill is given to its shapes with `grpFill`; it is rare and let through.
                    let mut d = Lote::default();
                    self.arbol(s, rels, p, marcadores, prof + 1, &mut d);
                    if g.fh || g.fv {
                        reflejar(&mut d, g);
                    }
                    if g.giro != 0. {
                        d.girar(g.x + g.w / 2., g.y + g.h / 2., g.giro);
                    }
                    o.meter(d);
                }
                "AlternateContent" => {
                    let vale = |n: &&Nodo| !n.hijos.is_empty();
                    if let Some(c) = s.hijo("Fallback").filter(vale).or(s.hijo("Choice")) {
                        self.arbol(c, rels, paso, marcadores, prof + 1, o);
                    }
                }
                "contentPart" => {
                    self.m.avisos.insert("trazos a mano, no visibles".into());
                }
                _ => {}
            }
        }
    }

    fn forma(&mut self, s: &Nodo, rels: &Arc<Relaciones>, paso: Paso, o: &mut Lote) {
        let ph = marcador(s);
        let (dis, pat) = (self.diseno.clone(), self.patron.clone());
        let h1 = ph.and_then(|(t, i)| heredada(&dis.as_ref()?.nodo, t, i, false));
        // The layout's type rules when looking in the master.
        let tipo = ph.map(|(t, _)| if t == "obj" { h1.and_then(marcador).map_or(t, |m| m.0) } else { t });
        let h2 = tipo.and_then(|t| heredada(&pat.as_ref()?.nodo, t, None, true));
        let capas: Vec<&Nodo> = [Some(s), h1, h2].into_iter().flatten().collect();
        let sp: Vec<&Nodo> = capas.iter().filter_map(|c| c.hijo("spPr")).collect();
        let Some(g) = sp.iter().find_map(|p| sitio(p.hijo("xfrm")?)) else { return };
        let g = paso.lleva(g);
        let caja = [g.x, g.y, g.w, g.h];
        // Outline.
        let geo = sp.iter().find_map(|p| p.hijos.iter().find(|h| matches!(&*h.nombre, "prstGeom" | "custGeom")));
        let mut v: Vec<Trazado> = match geo {
            Some(c) if c.es("custGeom") => geometria::propia(c, g.w, g.h),
            Some(p) => {
                let aj = |k: &str| p.hijo("avLst")?.todos("gd").find(|d| d.atr("name") == Some(k))?.atr("fmla")?.strip_prefix("val ")?.trim().parse::<f32>().ok().filter(|x| x.is_finite());
                let n = p.atr("prst").unwrap_or("rect");
                geometria::prefijada(n, &aj, g.w, g.h).unwrap_or_else(|| {
                    self.m.avisos.insert(format!("la forma {n} se ve como un rectángulo"));
                    geometria::prefijada("rect", &|_| None, g.w, g.h).unwrap_or_default()
                })
            }
            None => geometria::prefijada("rect", &|_| None, g.w, g.h).unwrap_or_default(),
        };
        for p in v.iter_mut().flat_map(|t| &mut t.contornos).flat_map(|c| &mut c.0) {
            let (x, y) = (if g.fh { g.w - p.0 } else { p.0 }, if g.fv { g.h - p.1 } else { p.1 });
            *p = (x + g.x, y + g.y);
        }
        let estilo = |k: &str| s.ruta(&["style", k]).map(|r| (r.num::<usize>("idx").unwrap_or(0), r));
        // Fill: image, own, inherited or from the style.
        let mut relleno = match s.hijo("blipFill") {
            Some(b) => match self.un_relleno(b, None, caja, rels) {
                Some(None) => {
                    let mut d = vec![];
                    dibujo::hueco(&mut d, self.m.fuentes, g.x, g.y, g.w, g.h, "Imagen no compatible");
                    o.ord.append(&mut d);
                    return;
                }
                r => r.flatten(),
            },
            None => {
                let mut r = None;
                for (i, p) in sp.iter().enumerate() {
                    let propias = if i == 0 { rels.clone() } else if i == 1 && h1.is_some() { dis.as_ref().map_or(rels.clone(), |d| d.rels.clone()) } else { pat.as_ref().map_or(rels.clone(), |d| d.rels.clone()) };
                    r = self.relleno(p, None, caja, &propias);
                    if r.is_some() {
                        break;
                    }
                }
                match (r, estilo("fillRef")) {
                    (Some(r), _) => r,
                    (None, Some((i, n))) if i > 0 => {
                        let c = self.tema.color_dml(n);
                        let f = self.formato("fillStyleLst", i - 1).cloned();
                        f.and_then(|f| self.un_relleno(&f, c, caja, rels)).flatten().or(c.map(|c| Pintura::Liso(c, 1.)))
                    }
                    _ => None,
                }
            }
        };
        if let (Some(Pintura::Imagen { m, .. }), true) = (&mut relleno, g.fh || g.fv) {
            if g.fh {
                (m[4], m[0]) = (2. * g.x + g.w - m[4], -m[0]);
            }
            if g.fv {
                (m[5], m[3]) = (2. * g.y + g.h - m[5], -m[3]);
            }
        }
        let lns: Vec<&Nodo> = sp.iter().filter_map(|p| p.hijo("ln")).collect();
        let trazo = self.trazo(&lns, estilo("lnRef").map(|(i, n)| (i, self.tema.color_dml(n))));
        let mut d = Lote::default();
        let trama = sp.first().and_then(|p| p.hijo("pattFill")).and_then(|f| hatch::of_pattern(f.atr("prst")?, self.tema.color_alfa(f.hijo("fgClr")?, None)?.0, s));
        for t in v {
            let lineas = trama.as_ref().filter(|_| t.relleno).map(|h| (h, t.contornos.clone()));
            let recta = t.contornos.len() == 1 && t.contornos[0].0.len() == 4 && matches!(geo.and_then(|g| g.atr("prst")), None | Some("rect"));
            let re = if t.relleno { relleno.clone() } else { None };
            let tr = trazo.filter(|_| t.linea);
            // The common case takes the fast path.
            match (re, recta) {
                (Some(Pintura::Liso(c, a)), true) if a >= 1. && tr.is_none() => d.ord.push(Orden::Rect { x: g.x, y: g.y, w: g.w, h: g.h, color: c }),
                (Some(Pintura::Imagen { datos, recorte, m, alfa }), true) if alfa >= 1. && m == [g.w, 0., 0., g.h, g.x, g.y] => {
                    d.ord.push(Orden::Imagen { x: g.x, y: g.y, w: g.w, h: g.h, datos, recorte });
                    if tr.is_some() {
                        d.ord.push(Orden::Figura(Box::new(Figura { contornos: t.contornos, relleno: None, trazo: tr })));
                    }
                }
                (None, _) if tr.is_none() => {}
                (re, _) => {
                    if let Some(tr) = &tr {
                        puntas(&lns, &t.contornos, tr, &mut d);
                    }
                    d.ord.push(Orden::Figura(Box::new(Figura { contornos: t.contornos, relleno: re, trazo: tr })));
                }
            }
            if let Some((h, c)) = lineas {
                hatch::lines(&c, h, &mut d.ord);
            }
        }
        if let (Some(tr), true) = (trazo, measure::is_measure(s)) {
            let (a, b) = ((g.x + if g.fh { g.w } else { 0. }, g.y + if g.fv { g.h } else { 0. }), (g.x + if g.fh { 0. } else { g.w }, g.y + if g.fv { 0. } else { g.h }));
            measure::decorate(a, b, tr.grosor, tr.color, self.m.fuentes, &mut d.ord);
        }
        if let Some(u) = s.hijos.first().and_then(|n| n.hijo("cNvPr")).and_then(|c| c.hijo("hlinkClick")).and_then(|h| h.rel("id")).and_then(|i| rels.get(i)).filter(|r| r.externa) {
            d.enlaces.push(EnlacePag { caja, destino: u.destino.as_str().into() });
        }
        let real = s.hijo("txBody");
        let con_texto = real.is_some_and(|t| t.todos("p").any(|p| p.buscar("t").is_some_and(|t| !t.texto.is_empty()) || p.hijo("fld").is_some() || p.buscar("m").is_some()));
        // When editing, every shape accepts text even if it has none.
        let editable = self.m.editar && s.es("sp");
        let falso = (editable && real.is_none()).then(|| Nodo::leer(b"<txBody><bodyPr anchor='ctr'/><p><pPr algn='ctr'/></p></txBody>").unwrap_or_default());
        let mut apunte = None;
        let mut pista = vec![];
        if let Some(tx) = real.filter(|_| con_texto || editable).or(falso.as_ref()) {
            let mut listas: Vec<&Nodo> = capas.iter().filter_map(|c| c.ruta(&["txBody", "lstStyle"])).collect();
            let propias = listas.len();
            let estilos = pat.as_ref().and_then(|p| p.nodo.hijo("txStyles"));
            let cual = match tipo.map(familia) {
                Some("title") => "titleStyle",
                Some("body") => "bodyStyle",
                _ => "otherStyle",
            };
            let def = self.m.defecto.clone();
            if tipo.is_some() {
                listas.extend(estilos.and_then(|e| e.hijo(cual)));
            }
            listas.extend(&def);
            if tipo.is_none() {
                listas.extend(estilos.and_then(|e| e.hijo(cual)));
            }
            let mut cuerpos: Vec<&Nodo> = capas.iter().filter_map(|c| c.ruta(&["txBody", "bodyPr"])).collect();
            if real.is_none() {
                cuerpos.extend(tx.hijo("bodyPr"));
            }
            let color = estilo("fontRef").and_then(|(_, n)| self.tema.color_dml(n)).map(|c| (propias, c));
            let h = Herencia { listas, cuerpos, color, negrita: None };
            // In SmartArt the text brings its own box.
            let caja = match s.hijo("txXfrm").and_then(sitio) {
                Some(t) => {
                    let t = paso.lleva(t);
                    [t.x, t.y, t.w, t.h]
                }
                None => caja_texto(geo.and_then(|g| g.atr("prst")).unwrap_or("rect"), caja),
            };
            if let Some(Pintura::Liso(c, _)) = relleno {
                self.fondo = c;
            }
            let antes = std::mem::replace(&mut self.rels, rels.clone());
            self.texto(tx, &h, caja, &mut d, true);
            if editable {
                apunte = Some(TextoVista { cuerpo: real.map_or(0, |t| t.id), caja, ..Default::default() });
                if let (false, Some(t)) = (con_texto, ph.map(|p| p.0).and_then(texto_de_ejemplo)) {
                    // The sample text, with the font that typed text would have.
                    let mut n = tx.clone();
                    n.hijos.retain(|h| h.es("p") || h.es("bodyPr") || h.es("lstStyle"));
                    if let Some(p) = n.hijos.iter_mut().find(|h| h.es("p")) {
                        let mut rpr = p.hijo("endParaRPr").cloned().unwrap_or_default();
                        rpr.nombre = "rPr".into();
                        p.hijos.retain(|h| h.es("pPr"));
                        let mut x = Nodo::default();
                        x.nombre = "t".into();
                        x.texto = t.into();
                        let mut r = Nodo::default();
                        r.nombre = "r".into();
                        r.hijos = vec![rpr, x];
                        p.hijos.push(r);
                        let mut e = Lote::default();
                        let ed = std::mem::take(&mut self.m.editar);
                        self.texto(&n, &h, caja, &mut e, true);
                        self.m.editar = ed;
                        pista = e.ord;
                    }
                }
            }
            self.rels = antes;
        }
        if g.giro != 0. {
            d.girar(g.x + g.w / 2., g.y + g.h / 2., g.giro);
            let mut e = Lote { ord: std::mem::take(&mut pista), ..Default::default() };
            e.girar(g.x + g.w / 2., g.y + g.h / 2., g.giro);
            pista = e.ord;
        }
        if self.m.editar {
            self.ultima = Some((g, apunte, pista));
        }
        o.meter(d);
    }

    fn marco(&mut self, s: &Nodo, rels: &Arc<Relaciones>, paso: Paso, prof: usize, o: &mut Lote) {
        let Some(g) = s.hijo("xfrm").and_then(sitio).map(|g| paso.lleva(g)) else { return };
        let Some(d) = s.ruta(&["graphic", "graphicData"]) else { return };
        if let Some(t) = d.hijo("tbl") {
            return self.tabla(t, rels, [g.x, g.y, g.w, g.h], o);
        }
        let destino = |n: &Nodo, k: &str| n.rel(k).and_then(|i| rels.get(i)).filter(|r| !r.externa).map(|r| r.destino.clone());
        if let Some(p) = d.hijo("chart").and_then(|c| destino(c, "id")).and_then(|p| self.m.q.xml(&p).ok()) {
            let mut gr = ooxml::grafico::leer(&p, &self.tema);
            // On a slide, with no background stated, what is underneath shows.
            gr.transparente |= p.hijo("spPr").is_none_or(|s| s.hijo("solidFill").is_none());
            if gr.texto.is_none() {
                gr.texto = Some(self.tema.colores[0]);
            }
            for a in &gr.avisos {
                self.m.avisos.insert(a.clone());
            }
            o.ord.extend(dibujo::graficos::dibujar(&gr, g.x, g.y, g.w, g.h, self.m.fuentes));
            return;
        }
        // SmartArt: PowerPoint saves the finished drawing alongside.
        if let Some(p) = d.hijo("relIds").and_then(|r| destino(r, "dm")).and_then(|p| self.m.q.xml(&p).ok()) {
            let dib = p.buscar("dataModelExt").and_then(|e| e.atr("relId")).and_then(|i| rels.get(i)).map(|r| r.destino.clone());
            if let Some(p) = dib.and_then(|d| self.m.parte(&d, false)) {
                if let Some(a) = p.nodo.hijo("spTree") {
                    let paso = Paso { x: g.x, y: g.y, ..Paso::NADA };
                    return self.arbol(a, &p.rels, paso, true, prof + 1, o);
                }
            }
            // No saved drawing: at least its texts, one per box.
            let puntos: Vec<&Nodo> = p.buscar("ptLst").into_iter().flat_map(|l| l.todos("pt")).filter(|p| matches!(p.atr("type"), None | Some("node"))).filter_map(|p| p.hijo("t")).filter(|t| !ooxml::grafico::texto_dml(t).trim().is_empty()).take(40).collect();
            if !puntos.is_empty() {
                self.m.avisos.insert("SmartArt: se ven sus textos, no su forma".into());
                let alto = g.h / puntos.len() as f32;
                let c = self.tema.colores[4];
                let cuerpo = Nodo::leer(b"<bodyPr anchor='ctr'><normAutofit fontScale='70000'/></bodyPr>").unwrap_or_default();
                for (i, t) in puntos.into_iter().enumerate() {
                    let caja = [g.x, g.y + alto * i as f32, g.w, alto * 0.88];
                    o.ord.push(Orden::Rect { x: caja[0], y: caja[1], w: caja[2], h: caja[3], color: c });
                    let h = Herencia { listas: vec![], cuerpos: vec![&cuerpo], color: Some((0, dibujo::graficos::contraste(c))), negrita: None };
                    self.texto(t, &h, caja, o, true);
                }
                return;
            }
        }
        // Embedded object: its image.
        if let Some(p) = d.buscar("pic") {
            return self.forma(p, rels, paso, o);
        }
        self.m.avisos.insert("objeto incrustado, no visible".into());
        dibujo::hueco(&mut o.ord, self.m.fuentes, g.x, g.y, g.w, g.h, "Objeto no compatible");
    }
}

/// Translates the interface strings this crate draws (the prompts below); the app sets it.
pub static TRADUCIR: std::sync::OnceLock<fn(&'static str) -> &'static str> = std::sync::OnceLock::new();

/// What is shown in an empty placeholder while editing.
fn texto_de_ejemplo(tipo: &str) -> Option<&'static str> {
    let s = texto_de_ejemplo_es(tipo)?;
    Some(TRADUCIR.get().map_or(s, |t| t(s)))
}
fn texto_de_ejemplo_es(tipo: &str) -> Option<&'static str> {
    Some(match tipo {
        "title" | "ctrTitle" => "Haga clic para añadir un título",
        "subTitle" => "Haga clic para añadir un subtítulo",
        "body" | "obj" => "Haga clic para añadir texto",
        "pic" => "Haga clic para añadir una imagen",
        _ => return None,
    })
}

/// Where the text fits in shapes that are not a rectangle.
fn caja_texto(n: &str, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let d = |a: f32, b: f32, c: f32, e: f32| [x + w * a, y + h * b, w * (1. - a - c), h * (1. - b - e)];
    match n {
        "ellipse" | "flowChartConnector" | "wedgeEllipseCallout" | "donut" | "cloud" | "cloudCallout" => d(0.146, 0.146, 0.146, 0.146),
        "triangle" => d(0.25, 0.5, 0.25, 0.),
        "diamond" | "flowChartDecision" => d(0.25, 0.25, 0.25, 0.25),
        "hexagon" | "octagon" => d(0.1, 0.1, 0.1, 0.1),
        "star5" | "star4" | "star6" => d(0.28, 0.35, 0.28, 0.25),
        "roundRect" => {
            let r = w.min(h) * 0.049;
            [x + r, y + r, w - 2. * r, h - 2. * r]
        }
        _ => [x, y, w, h],
    }
}

/// Mirrors a whole group. Letters are not turned back to front.
fn reflejar(d: &mut Lote, g: Sitio) {
    let f = |p: (f32, f32)| (if g.fh { 2. * g.x + g.w - p.0 } else { p.0 }, if g.fv { 2. * g.y + g.h - p.1 } else { p.1 });
    for o in &mut d.ord {
        match o {
            Orden::Figura(q) => q.transformar(&f),
            Orden::Poligono { puntos, .. } => puntos.iter_mut().for_each(|p| *p = f(*p)),
            Orden::Linea { x0, y0, x1, y1, .. } => {
                (*x0, *y0) = f((*x0, *y0));
                (*x1, *y1) = f((*x1, *y1));
            }
            Orden::Rect { x, y, w, h, .. } | Orden::Velo { x, y, w, h, .. } | Orden::Imagen { x, y, w, h, .. } | Orden::Recorte { x, y, w, h } => {
                let p = f((*x + *w / 2., *y + *h / 2.));
                (*x, *y) = (p.0 - *w / 2., p.1 - *h / 2.);
            }
            Orden::Texto { x, y, forma, tam, .. } => {
                let a = forma.ancho * *tam;
                let p = f((*x + a / 2., *y));
                (*x, *y) = (p.0 - a / 2., p.1);
            }
            Orden::FinRecorte => {}
        }
    }
    for t in &mut d.textos {
        let p = f((t.x + t.w / 2., t.y + t.h / 2.));
        (t.x, t.y) = (p.0 - t.w / 2., p.1 - t.h / 2.);
    }
}

/// Arrowheads on the open ends.
fn puntas(lns: &[&Nodo], c: &[(Vec<(f32, f32)>, bool)], t: &Trazo, o: &mut Lote) {
    for (k, v) in [("headEnd", true), ("tailEnd", false)] {
        let Some(e) = lns.iter().find_map(|l| l.hijo(k)).filter(|e| !matches!(e.atr("type"), None | Some("none"))) else { continue };
        let Some((p, false)) = (if v { c.first() } else { c.last() }) else { continue };
        let p: Vec<_> = if v { p.clone() } else { p.iter().rev().copied().collect() };
        let Some(a) = p.first().copied() else { continue };
        let Some(b) = p.iter().find(|q| (q.0 - a.0).hypot(q.1 - a.1) > 0.5) else { continue };
        let l = (b.0 - a.0).hypot(b.1 - a.1);
        let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
        let med = |k: &str| match e.atr(k) { Some("sm") => 2., Some("lg") => 5., _ => 3. } * t.grosor.max(1.2);
        let (largo, ancho) = (med("len"), med("w") / 2.);
        let en = |d: f32, n: f32| (a.0 + ux * d - uy * n, a.1 + uy * d + ux * n);
        // The head sticks out to cover the square end of the line.
        let s = -t.grosor * 0.6;
        let puntos = match e.atr("type") {
            Some("oval") => (0..16).map(|i| { let q = i as f32 / 16. * std::f32::consts::TAU; en(q.cos() * largo / 2., q.sin() * ancho) }).collect(),
            Some("diamond") => vec![en(-largo / 2., 0.), en(0., ancho), en(largo / 2., 0.), en(0., -ancho)],
            Some("stealth") => vec![en(s, 0.), en(largo, ancho), en(largo * 0.6, 0.), en(largo, -ancho)],
            _ => vec![en(s, 0.), en(largo, ancho), en(largo, -ancho)],
        };
        o.ord.push(Orden::Figura(Box::new(Figura { contornos: vec![(puntos, true)], relleno: Some(Pintura::Liso(t.color, t.alfa)), trazo: None })));
    }
}

/// Theme with the colours in the order the master's map says.
fn con_mapa(t: &Tema, m: Option<&Nodo>) -> Tema {
    let mut r = t.clone();
    if let Some(m) = m {
        for (i, k) in ["tx1", "bg1", "tx2", "bg2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"].iter().enumerate() {
            if let Some(c) = m.atr(k).and_then(|n| t.por_nombre(n)) {
                r.colores[i] = c;
            }
        }
    }
    r
}

/// What is read once to be able to draw single slides.
pub struct Lector {
    pub cache: Cache,
    pub ancho: f32,
    pub alto: f32,
    pub primero: i64,
    /// Hidden and locked layers of a drawing.
    pub layers: LayerState,
}
impl Lector {
    /// Forgets a master, layout or theme read before, because it was edited.
    pub(crate) fn olvidar(&mut self, parte: &str) {
        let k = parte.trim_start_matches('/').to_ascii_lowercase();
        self.cache.partes.retain(|n, _| n.trim_start_matches('/').to_ascii_lowercase() != k);
    }
    pub fn nuevo(q: &mut Paquete, x: &Nodo, rels: &Relaciones) -> Lector {
        let med = |k: &str, d: f32| x.hijo("sldSz").map(|s| emu(s, k)).filter(|v| *v > 1.).unwrap_or(d).min(5000.);
        let tablas = rels.values().find(|r| r.tipo == "tableStyles").and_then(|r| q.xml(&r.destino).ok());
        let cache = Cache { defecto: x.hijo("defaultTextStyle").cloned(), tablas, ..Default::default() };
        Lector { cache, ancho: med("cx", 960.), alto: med("cy", 540.), primero: x.num::<i64>("firstSlideNum").unwrap_or(1), layers: LayerState::of_presentation(x) }
    }
    /// Draws a slide from its tree. When editing, records its shapes.
    #[allow(clippy::too_many_arguments)]
    pub fn dibujar(&mut self, q: &mut Paquete, f: &mut Fuentes, x: &Nodo, rels: Relaciones, i: usize, editar: bool, solo: Option<u32>) -> (Pagina, Vec<FormaVista>, Vec<String>) {
        q.renovar();
        let mut m = Motor::con(q, f, &mut self.cache, editar);
        m.solo = solo;
        m.layers = self.layers.clone();
        let mut pag = Pagina { ancho: self.ancho, alto: self.alto, ..Default::default() };
        pag.ordenes.push(Orden::Rect { x: 0., y: 0., w: self.ancho, h: self.alto, color: 0xFFFFFF });
        let p = Arc::new(Parte { nodo: x.clone(), rels: Arc::new(rels) });
        let formas = una(&mut m, &p, self.primero + i as i64, &mut pag);
        let avisos = m.guardar(&mut self.cache).into_iter().collect();
        (pag, formas, avisos)
    }
}

pub fn abrir(p: &Path, fuentes: &mut Fuentes, avance: &mut dyn FnMut(Vec<Pagina>)) -> Result<Presentacion, Error> {
    leer(&mut Paquete::abrir(p)?, fuentes, avance)
}
pub fn leer(q: &mut Paquete, fuentes: &mut Fuentes, avance: &mut dyn FnMut(Vec<Pagina>)) -> Result<Presentacion, Error> {
    let principal = q.principal()?;
    let x = q.xml(&principal)?;
    if !x.es("presentation") {
        return Err(Error::Danado("no es una presentación".into()));
    }
    let rels = q.relaciones(&principal);
    let mut l = Lector::nuevo(q, &x, &rels);
    let (ancho, alto) = (l.ancho, l.alto);
    let mut m = Motor::con(q, fuentes, &mut l.cache, false);
    let mut r = Presentacion { paginas: vec![], ocultas: vec![], notas: vec![], avisos: vec![], transiciones: vec![] };
    let ids: Vec<String> = x.hijo("sldIdLst").into_iter().flat_map(|l| l.todos("sldId")).filter_map(|s| s.rel("id")).filter_map(|i| rels.get(i)).map(|r| r.destino.clone()).take(5000).collect();
    for (i, d) in ids.iter().enumerate() {
        let mut pag = Pagina { ancho, alto, ..Default::default() };
        pag.ordenes.push(Orden::Rect { x: 0., y: 0., w: ancho, h: alto, color: 0xFFFFFF });
        let Some(p) = m.parte(d, false) else {
            m.avisos.insert(format!("la diapositiva {} está dañada", i + 1));
            r.paginas.push(pag);
            r.ocultas.push(false);
            r.notas.push(String::new());
            r.transiciones.push(Default::default());
            continue;
        };
        r.ocultas.push(matches!(p.nodo.atr("show"), Some("0" | "false")));
        r.notas.push(notas(&mut m, &p));
        r.transiciones.push(transicion::leer(&p.nodo));
        una(&mut m, &p, l.primero + i as i64, &mut pag);
        r.paginas.push(pag);
        // Something to see as soon as possible.
        if i == 0 && ids.len() > 1 {
            avance(r.paginas.clone());
        }
    }
    r.avisos = m.guardar(&mut l.cache).into_iter().collect();
    Ok(r)
}

/// Text of the speaker notes of a notes part.
pub(crate) fn texto_notas(n: &Nodo) -> String {
    n.ruta(&["cSld", "spTree"]).into_iter().flat_map(|t| t.todos("sp")).filter(|s| marcador(s).is_some_and(|m| m.0 == "body")).filter_map(|s| s.hijo("txBody")).map(ooxml::grafico::texto_dml).collect::<Vec<_>>().join("\n").trim().into()
}
fn notas(m: &mut Motor, p: &Parte) -> String {
    let Some(d) = p.rels.values().find(|r| r.tipo == "notesSlide").map(|r| r.destino.clone()) else { return String::new() };
    let Ok(n) = m.q.xml(&d) else { return String::new() };
    texto_notas(&n)
}

fn una(m: &mut Motor, p: &Arc<Parte>, numero: i64, pag: &mut Pagina) -> Vec<FormaVista> {
    // A layout or a master is drawn as a slide of its own, to edit it: its placeholders are shapes.
    let (es_diseno, es_patron) = (p.nodo.es("sldLayout"), p.nodo.es("sldMaster"));
    let diseno = if es_diseno || es_patron { None } else { m.de_tipo(p, "slideLayout") };
    let patron = if es_patron {
        Some(p.clone())
    } else if es_diseno {
        m.de_tipo(p, "slideMaster")
    } else {
        diseno.as_ref().and_then(|d| m.de_tipo(d, "slideMaster"))
    };
    let tema = patron.as_ref().and_then(|t| m.de_tipo(t, "theme"));
    let base = tema.as_ref().map(|t| Tema::leer(&t.nodo)).unwrap_or_default();
    let propio = |n: Option<&Nodo>| n.and_then(|n| n.ruta(&["clrMapOvr", "overrideClrMapping"])).cloned();
    let mapa = propio(Some(&p.nodo)).or_else(|| propio(diseno.as_ref().map(|d| &d.nodo))).or_else(|| patron.as_ref().and_then(|p| p.nodo.hijo("clrMap")).cloned());
    let tema_color = con_mapa(&base, mapa.as_ref());
    let blanco = tema_color.colores[1];
    let mut l = Lamina { m, tema: tema_color, estilos: tema, patron: patron.clone(), diseno: diseno.clone(), rels: p.rels.clone(), numero, fondo: blanco, formas: vec![], ultima: None, celdas: vec![] };
    let mut o = Lote::default();
    let caja = [0., 0., pag.ancho, pag.alto];
    // Background: that of the slide, the layout or the master.
    let capas: Vec<&Arc<Parte>> = [Some(p), diseno.as_ref(), patron.as_ref().filter(|_| !es_patron)].into_iter().flatten().collect();
    let fondo = capas.iter().find_map(|c| Some((c.nodo.ruta(&["cSld", "bg"])?, c.rels.clone())));
    if let Some((b, rels)) = fondo {
        let f = if let Some(b) = b.hijo("bgPr") {
            l.relleno(b, None, caja, &rels).flatten()
        } else if let Some(r) = b.hijo("bgRef") {
            let c = l.tema.color_dml(r);
            let i = r.num::<usize>("idx").unwrap_or(0);
            let n = if i > 1000 { l.formato("bgFillStyleLst", i - 1001) } else if i > 0 { l.formato("fillStyleLst", i - 1) } else { None }.cloned();
            let del_tema = l.estilos.as_ref().map_or(rels, |t| t.rels.clone());
            n.and_then(|n| l.un_relleno(&n, c, caja, &del_tema)).flatten().or(c.map(|c| Pintura::Liso(c, 1.)))
        } else {
            None
        };
        match f {
            Some(Pintura::Liso(c, _)) => {
                l.fondo = c;
                pag.ordenes[0] = Orden::Rect { x: 0., y: 0., w: pag.ancho, h: pag.alto, color: c };
            }
            Some(Pintura::Imagen { datos, recorte, m, alfa }) if alfa >= 1. && m[0] > 0. && m[3] > 0. => o.ord.push(Orden::Imagen { x: m[4], y: m[5], w: m[0], h: m[3], datos, recorte }),
            Some(f) => {
                if let Pintura::Lineal { paradas, .. } | Pintura::Radial { paradas, .. } = &f {
                    l.fondo = dibujo::figura::en_parada(paradas, 0.5).0;
                }
                o.ord.push(Orden::Figura(Box::new(Figura { contornos: vec![(vec![(0., 0.), (pag.ancho, 0.), (pag.ancho, pag.alto), (0., pag.alto)], true)], relleno: Some(f), trazo: None })));
            }
            None => {}
        }
    }
    let fondo = l.fondo;
    let ve = |n: &Nodo| !matches!(n.atr("showMasterSp"), Some("0" | "false"));
    let del_patron = ve(&p.nodo) && diseno.as_ref().is_none_or(|d| ve(&d.nodo));
    for (c, va, marc) in [(patron.as_ref().filter(|_| !es_patron), del_patron, false), (diseno.as_ref(), ve(&p.nodo), false), (Some(p), true, true)] {
        let Some(c) = c.filter(|_| va && (marc || l.m.solo.is_none())) else { continue };
        l.fondo = fondo;
        if let Some(a) = c.nodo.ruta(&["cSld", "spTree"]) {
            l.arbol(a, &c.rels, Paso::NADA, marc, 0, &mut o);
        }
    }
    pag.ordenes.push(Orden::Recorte { x: 0., y: 0., w: pag.ancho, h: pag.alto });
    let base = pag.ordenes.len();
    pag.ordenes.append(&mut o.ord);
    pag.ordenes.push(Orden::FinRecorte);
    (pag.textos, pag.enlaces) = (o.textos, o.enlaces);
    let mut formas = std::mem::take(&mut l.formas);
    for f in &mut formas {
        f.ordenes = (f.ordenes.0 + base, f.ordenes.1 + base);
    }
    formas
}

#[cfg(test)]
mod pruebas;
