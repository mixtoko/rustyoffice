//! RustyImpress: presentations with their thumbnails, the slide being edited and its notes.
//! What was read on opening is shown as is; the editor is created on the first change and from
//! then on each changed slide is redrawn on its own, never the whole presentation.
use super::*;
use presentacion::edicion::{Editor, FormatoP, FormatoT, PosT, Recorte, FORMAS};
use presentacion::transicion::{Dir, Tipo, Transicion, TIPOS};
use presentacion::FormaVista;
use std::collections::HashMap;

mod ortografia;
mod animation_pane;
mod clasificador;
mod extra;
mod show_settings;
mod outline;
mod notes_page;
pub(super) mod media_view;
mod mas;
mod patron;
mod pie;
mod pintar;
mod raton;
mod svg;
mod trazo;
pub(super) use trazo::{archivo_dibujo, Dibujo, OpD};
pub(super) use mas::Modo;
pub(super) use patron::OpP;
pub(super) use extra::OpX;

/// Commands specific to presentations.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    NuevaPresentacion,
    MenuNueva,
    MenuInsertar,
    MenuOrden,
    MenuTransicion,
    MenuContorno,
    /// New slide with that layout from the master.
    Nueva(u8),
    Duplicar,
    Eliminar,
    Ocultar,
    Cuadro,
    Forma(u8),
    Frente(bool),
    BorrarFormas,
    Contorno(Option<u32>),
    Transicion(u8),
    TransicionTodas,
    /// A click on the notes while not typing in them.
    Notas,
    /// Slideshow and presenter console.
    Pase(super::laminas::Mando),
    MenuAnimacion,
    /// Entrance or exit effect from `EFECTOS`, or removing it.
    Efecto(u8, bool),
    Agrupar,
    Desagrupar,
    /// Turns the chosen shapes, in degrees.
    Girar(i16),
    MenuDiseno,
    /// Another layout for the slide in view.
    Diseno(u8),
    MenuVer,
    /// Normal view, slide sorter or master.
    Modo(u8),
    /// Table rows and columns: above, below, remove row; left, right, remove column.
    Tabla(u8),
    ExportarPng,
    /// Drawing tools (RustyDraw), also usable on slides.
    Dibujo(OpD),
    /// Master view, backgrounds and designs.
    Patron(OpP),
    /// Animation pane, show settings, outline and notes page views, media.
    Extra(OpX),
}
pub(super) fn ayuda_op(o: Op) -> &'static str {
    match o {
        Op::MenuNueva => "Diapositiva nueva (Ctrl+M)",
        Op::MenuInsertar => "Insertar cuadro de texto, imagen, forma o tabla",
        Op::MenuOrden => "Traer al frente o enviar al fondo, agrupar, girar, voltear y alinear",
        Op::MenuTransicion => "Transición al llegar a esta diapositiva",
        Op::MenuContorno => "Color del contorno",
        Op::MenuAnimacion => "Efecto de entrada o salida de lo elegido",
        Op::MenuDiseno => "Diseño de esta diapositiva",
        Op::MenuVer => "Normal, clasificador de diapositivas, patrón y zoom",
        Op::Dibujo(d) => trazo::ayuda(d),
        Op::Patron(p) => patron::ayuda(p),
        Op::Extra(x) => extra::help(x),
        _ => "",
    }
}
const CONTORNOS: [(&str, Option<u32>); 9] = [
    ("Sin contorno", None),
    ("Negro", Some(0x000000)),
    ("Gris", Some(0x7F7F7F)),
    ("Blanco", Some(0xFFFFFF)),
    ("Azul", Some(0x4472C4)),
    ("Rojo", Some(0xC00000)),
    ("Verde", Some(0x00B050)),
    ("Naranja", Some(0xED7D31)),
    ("Amarillo", Some(0xFFC000)),
];

/// Image already drawn.
pub(super) struct Mapa {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}
impl Mapa {
    /// Draws a whole page at `w`×`h` points.
    pub(super) fn de(pag: &Pagina, w: usize, h: usize, fondo: u32, pintor: &mut Pintor) -> Mapa {
        let (w, h) = (w.clamp(1, 8000), h.clamp(1, 8000));
        let mut px = vec![fondo; w * h];
        let mut l = Lienzo::nuevo(&mut px, w, h);
        let k = (w as f32 / pag.ancho.max(1.)).min(h as f32 / pag.alto.max(1.));
        let (x, y) = (((w as f32 - pag.ancho * k) / 2.).round(), ((h as f32 - pag.alto * k) / 2.).round());
        l.meter_recorte(x, y, pag.ancho * k, pag.alto * k);
        pintor.pintar(&mut l, &pag.ordenes, k, x, y);
        Mapa { w, h, px }
    }
}

/// The slide being edited, drawn with its shapes recorded.
pub(super) struct Hoja {
    i: usize,
    ver: u64,
    pagina: Arc<Pagina>,
    formas: Vec<FormaVista>,
}
/// Typing in a shape.
#[derive(Clone, Debug)]
pub(super) struct EnTexto {
    pub forma: u32,
    pub cuerpo: u32,
    pub cur: PosT,
    pub ancla: PosT,
    /// Format for whatever is typed next.
    pub pendiente: Vec<FormatoT>,
    /// Column aimed for when going up and down.
    pub x: Option<f32>,
}
impl EnTexto {
    fn rango(&self) -> (PosT, PosT) {
        (self.cur.min(self.ancla), self.cur.max(self.ancla))
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum Gesto {
    #[default]
    Nada,
    /// Moving the selected shapes: from where and by how much, in slide points.
    /// `escribir`: if released without moving, typing starts in that shape.
    Mover { desde: (f32, f32), d: (f32, f32), mayus: bool, escribir: Option<u32> },
    /// Resizing through a handle.
    Tam { id: u32, asa: u8, caja0: [f32; 4], caja: [f32; 4], desde: (f32, f32), mayus: bool },
    /// Selecting with a marquee.
    Marco { desde: (f32, f32), hasta: (f32, f32) },
    Texto,
    /// Moving a thumbnail somewhere else.
    Mini { de: usize, a: usize, movida: bool },
    /// Turning a shape by its handle: angle before and now.
    Girar { id: u32, g0: f32, g: f32, mayus: bool },
    /// Drawing a new shape or line with a tool, from one corner (or end) to the other.
    Crear { desde: (f32, f32), hasta: (f32, f32) },
    /// Drawing a freehand line.
    Libre { puntos: Vec<(f32, f32)> },
    /// Moving end `k` (0 start, 1 end) of a line.
    Extremo { id: u32, k: u8, otro: (f32, f32), punto: (f32, f32) },
}
/// Where each thing ended up in the last drawing.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Sitio {
    pub panel: Caja,
    pub lienzo: Caja,
    pub notas: Caja,
    pub ox: f32,
    pub oy: f32,
    pub k: f32,
    pub mini: (f32, f32),
    pub paso: f32,
}

pub struct VistaLaminas {
    leidas: Vec<Arc<Pagina>>,
    ocultas: Vec<bool>,
    notas: Vec<String>,
    transiciones: Vec<Transicion>,
    pub(super) editor: Option<Editor>,
    pub(super) no_editable: Option<String>,
    /// Pages of changed slides, by version.
    hechas: HashMap<u64, Arc<Pagina>>,
    pub actual: usize,
    hoja: Option<Hoja>,
    pub(super) sel: Vec<u32>,
    pub(super) texto: Option<EnTexto>,
    pub(super) gesto: Gesto,
    pub(super) desp: f32,
    minis: HashMap<u64, Mapa>,
    minis_ancho: (usize, usize),
    /// Notes being typed.
    pub(super) notas_campo: Option<Campo>,
    /// Notes of the slide in view, already read.
    notas_vistas: Option<(usize, String)>,
    pub(super) sitio: Sitio,
    recorte: Option<Recorte>,
    pub(super) foco_panel: bool,
    pub(super) sin_notas: bool,
    /// Unknown words of each slide.
    pub erratas: crate::vista_word::ortografia::Erratas,
    pub(super) extra: mas::Extra,
    /// Drawing mode (RustyDraw): tools, grid and zoom. `None` for presentations.
    pub(super) dib: Option<Box<Dibujo>>,
}

impl VistaLaminas {
    pub fn de_leida(p: presentacion::Presentacion) -> VistaLaminas {
        VistaLaminas {
            leidas: p.paginas.into_iter().map(Arc::new).collect(),
            ocultas: p.ocultas,
            notas: p.notas,
            transiciones: p.transiciones,
            editor: None,
            no_editable: None,
            hechas: HashMap::new(),
            actual: 0,
            hoja: None,
            sel: vec![],
            texto: None,
            gesto: Gesto::Nada,
            desp: 0.,
            minis: HashMap::new(),
            minis_ancho: (0, 0),
            notas_campo: None,
            notas_vistas: None,
            sitio: Sitio::default(),
            recorte: None,
            foco_panel: false,
            sin_notas: false,
            erratas: Default::default(),
            extra: mas::Extra::default(),
            dib: None,
        }
    }
    pub fn nueva(e: Editor) -> VistaLaminas {
        let mut v = Self::de_leida(presentacion::Presentacion { paginas: vec![], ocultas: vec![], notas: vec![], avisos: vec![], transiciones: vec![] });
        v.editor = Some(e);
        v
    }
    pub fn num(&self) -> usize {
        self.editor.as_ref().map_or(self.leidas.len(), |e| e.num())
    }
    pub(super) fn ver(&self, i: usize) -> u64 {
        self.editor.as_ref().map_or(i as u64 + 1, |e| e.version(i))
    }
    pub fn medidas(&self) -> (f32, f32) {
        match (&self.editor, self.leidas.first()) {
            (Some(e), _) => e.medidas(),
            (None, Some(p)) => (p.ancho, p.alto),
            _ => (960., 540.),
        }
    }
    pub fn oculta(&mut self, i: usize) -> bool {
        match &mut self.editor {
            Some(e) => e.oculta(i),
            None => self.ocultas.get(i).copied().unwrap_or(false),
        }
    }
    pub fn transicion(&mut self, i: usize) -> Transicion {
        match &mut self.editor {
            Some(e) => e.transicion(i),
            None => self.transiciones.get(i).copied().unwrap_or_default(),
        }
    }
    /// Notes of a slide, including whatever is being typed.
    pub fn notas_de(&mut self, i: usize) -> String {
        if i == self.actual {
            if let Some(c) = &self.notas_campo {
                return c.texto.clone();
            }
            if let Some((j, s)) = &self.notas_vistas {
                if *j == i {
                    return s.clone();
                }
            }
        }
        let s = match &mut self.editor {
            Some(e) => e.notas(i),
            None => self.notas.get(i).cloned().unwrap_or_default(),
        };
        if i == self.actual {
            self.notas_vistas = Some((i, s.clone()));
        }
        s
    }
    /// Title of a slide, if it can be read.
    pub(super) fn titulo(&mut self, i: usize) -> String {
        self.editor.as_mut().map(|e| e.titulo(i)).unwrap_or_default()
    }
    /// The page of a slide, for thumbnails, presenting or exporting.
    pub(super) fn pagina(&mut self, i: usize, f: &mut Fuentes) -> Option<Arc<Pagina>> {
        if i >= self.num() {
            return None;
        }
        let ver = self.ver(i);
        if ver >= 1 && ver as usize <= self.leidas.len() {
            return self.leidas.get(ver as usize - 1).cloned();
        }
        if let Some(h) = self.hoja.as_ref().filter(|h| h.i == i && h.ver == ver) {
            return Some(h.pagina.clone());
        }
        if let Some(p) = self.hechas.get(&ver) {
            return Some(p.clone());
        }
        let e = self.editor.as_mut()?;
        let p = Arc::new(catch_unwind(AssertUnwindSafe(|| e.dibujar(i, f))).ok()?.ok()?.0);
        self.guardar_hecha(ver, p.clone());
        Some(p)
    }
    fn guardar_hecha(&mut self, ver: u64, p: Arc<Pagina>) {
        if ver as usize <= self.leidas.len() {
            return;
        }
        // Anything from versions that no longer exist is forgotten every now and then.
        if self.hechas.len() > self.num() + 64 {
            let vivas: std::collections::HashSet<u64> = self.editor.as_ref().map(|e| e.versiones().into_iter().collect()).unwrap_or_default();
            self.hechas.retain(|v, _| vivas.contains(v));
        }
        self.hechas.insert(ver, p);
    }
    /// All the pages, for the PDF.
    pub fn todas(&mut self, f: &mut Fuentes) -> Vec<Pagina> {
        (0..self.num()).filter_map(|i| self.pagina(i, f)).map(|p| (*p).clone()).collect()
    }
    /// Draws the current slide for editing if it has changed.
    pub(super) fn asegurar(&mut self, f: &mut Fuentes) {
        let n = self.num();
        self.acotar();
        let Some(e) = &mut self.editor else {
            self.hoja = None;
            return;
        };
        let (i, ver) = (self.actual, e.version(self.actual));
        if self.hoja.as_ref().is_some_and(|h| h.i == i && h.ver == ver) || n == 0 {
            return;
        }
        let r = catch_unwind(AssertUnwindSafe(|| e.dibujar(i, f)));
        self.hoja = match r {
            Ok(Ok((p, formas))) => {
                let p = Arc::new(p);
                self.guardar_hecha(ver, p.clone());
                Some(Hoja { i, ver, pagina: p, formas })
            }
            _ => None,
        };
        let h = self.hoja.as_ref();
        self.sel.retain(|id| h.is_some_and(|h| h.formas.iter().any(|f| f.id == *id)));
        // In a table, the cell has to be there still.
        let vale = |f: &FormaVista, t: &EnTexto| if f.celdas.is_empty() { f.texto.is_some() } else { f.celdas.iter().any(|c| c.texto.cuerpo == t.cuerpo) };
        if self.texto.as_ref().is_some_and(|t| h.is_none_or(|h| !h.formas.iter().any(|f| f.id == t.forma && vale(f, t)))) {
            self.texto = None;
        }
    }
    pub(super) fn formas(&self) -> &[FormaVista] {
        self.hoja.as_ref().map_or(&[], |h| &h.formas)
    }
    pub(super) fn forma(&self, id: u32) -> Option<&FormaVista> {
        self.formas().iter().find(|f| f.id == id)
    }
    /// Lays out a single shape again after typing in it.
    fn recomponer(&mut self, id: u32, f: &mut Fuentes) {
        let (Some(e), Some(h)) = (&mut self.editor, &mut self.hoja) else { return };
        let ver = e.version(h.i);
        let Some(k) = h.formas.iter().position(|x| x.id == id) else { return };
        let Ok((o, mut fv, textos)) = e.dibujar_forma_y_textos(h.i, id, f) else { return };
        let (a, b) = h.formas[k].ordenes;
        let p = Arc::make_mut(&mut h.pagina);
        if b > p.ordenes.len() || a > b {
            self.hoja = None;
            return;
        }
        let n = o.len();
        p.ordenes.splice(a..b, o);
        ortografia::cambiar_textos(p, h.formas[k].texto.as_ref(), textos);
        let d = n as isize - (b - a) as isize;
        fv.ordenes = (a, a + n);
        h.formas[k] = fv;
        for x in h.formas.iter_mut().skip(k + 1) {
            x.ordenes = ((x.ordenes.0 as isize + d) as usize, (x.ordenes.1 as isize + d) as usize);
        }
        h.ver = ver;
        let p = h.pagina.clone();
        self.guardar_hecha(ver, p);
    }
    pub fn cambiado(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.cambiado()) || self.notas_campo.as_ref().is_some_and(|c| Some(&c.texto) != self.notas_vistas.as_ref().map(|n| &n.1))
    }
    pub fn marcar_guardado(&mut self) {
        if let Some(e) = &mut self.editor {
            e.marcar_guardado();
        }
    }
    /// Hands the notes being typed to the editor.
    pub(super) fn dejar_notas(&mut self) -> Result<(), String> {
        let Some(c) = self.notas_campo.take() else { return Ok(()) };
        let i = self.actual;
        let e = self.editor.as_mut().ok_or("no se puede editar")?;
        let r = e.poner_notas(i, &c.texto);
        self.notas_vistas = None;
        r
    }
    pub fn bytes(&mut self) -> Result<Vec<u8>, String> {
        self.dejar_notas()?;
        self.dejar_texto();
        let e = self.editor.as_mut().ok_or("no hay cambios")?;
        catch_unwind(AssertUnwindSafe(|| e.bytes())).unwrap_or_else(|_| Err("hay algo en la presentación que no se puede guardar".into()))
    }
    pub(super) fn dejar_texto(&mut self) {
        self.texto = None;
        if let Some(e) = &mut self.editor {
            e.cerrar_grupo();
        }
    }
    /// Another slide in view.
    pub(super) fn ir(&mut self, i: usize) -> Result<(), String> {
        let i = i.min(self.num().saturating_sub(1));
        if i != self.actual {
            self.dejar_notas()?;
            self.dejar_texto();
            self.sel.clear();
            self.notas_vistas = None;
        }
        self.actual = i;
        // Make its thumbnail visible.
        let s = self.sitio;
        if s.paso > 0. {
            let y = 10. + i as f32 * s.paso;
            if y < self.desp {
                self.desp = y - 10.;
            } else if y + s.paso > self.desp + s.panel[3] {
                self.desp = y + s.paso - s.panel[3] + 4.;
            }
            self.desp = self.desp.max(0.);
        }
        Ok(())
    }
    /// After any change in the editor.
    fn tocado(&mut self) {
        self.notas_vistas = None;
        self.acotar();
    }
    /// Format of the selection, for the bar.
    pub(super) fn aspecto(&self) -> barra::Aspecto {
        let mut a = barra::Aspecto { fuente: "Calibri".into(), tam: 18., ..Default::default() };
        a.puede = self.editor.as_ref().map_or((false, false), |e| e.puede());
        let ids: Vec<u32> = match &self.texto {
            Some(t) => vec![t.forma],
            None => self.sel.clone(),
        };
        let Some(f) = ids.first().and_then(|id| self.forma(*id)) else { return a };
        let tv = if self.texto.is_some() { self.tv_actual() } else { f.texto.as_ref() };
        let Some(tv) = tv else { return a };
        let (p, letra) = match &self.texto {
            Some(t) => {
                let (d, _) = t.rango();
                let h = tv.hitos.iter().filter(|h| h.par == d.p && h.ini < h.fin.max(h.ini + 1)).find(|h| h.ini <= d.i.saturating_sub(1).max(h.ini) && d.i.saturating_sub(1) < h.fin.max(h.ini + 1));
                let letra = h.map(|h| h.letra.clone()).or_else(|| tv.parrafos.get(d.p).map(|p| p.letra.clone()));
                (d.p, letra)
            }
            None => (0, tv.hitos.first().map(|h| h.letra.clone()).or_else(|| tv.parrafos.first().map(|p| p.letra.clone()))),
        };
        if let Some(l) = letra {
            (a.fuente, a.tam, a.negrita, a.cursiva, a.subrayado, a.tachado, a.color) = (l.fuente, l.tam, l.negrita, l.cursiva, l.subrayado, l.tachado, Some(l.color));
        }
        if let Some(t) = &self.texto {
            for x in &t.pendiente {
                match x {
                    FormatoT::Negrita(b) => a.negrita = *b,
                    FormatoT::Cursiva(b) => a.cursiva = *b,
                    FormatoT::Subrayado(b) => a.subrayado = *b,
                    FormatoT::Tachado(b) => a.tachado = *b,
                    FormatoT::Tam(x) => a.tam = *x,
                    FormatoT::Fuente(n) => a.fuente = n.clone(),
                    FormatoT::Color(c) => a.color = *c,
                    FormatoT::Enlace(_) => {}
                }
            }
        }
        if let Some(q) = tv.parrafos.get(p) {
            (a.alin, a.lista) = (q.alin, q.vineta);
        }
        a
    }
    /// Paragraphs of the span with their level and bullet, to change them.
    fn parrafos_de(&self, id: u32) -> (usize, usize, Vec<(usize, u8)>) {
        let tv = match &self.texto {
            Some(t) if t.forma == id => self.tv_de(id, t.cuerpo),
            _ => self.forma(id).and_then(|f| f.texto.as_ref()),
        };
        let Some(tv) = tv else { return (0, 0, vec![]) };
        let (a, b) = match &self.texto {
            Some(t) if t.forma == id => {
                let (d, h) = t.rango();
                (d.p, h.p)
            }
            _ => (0, tv.parrafos.len().saturating_sub(1)),
        };
        let v = (a..=b).map(|p| tv.parrafos.get(p).map_or((0, 0), |x| (x.nivel, x.vineta))).collect();
        (a, b, v)
    }
}

impl App {
    pub fn nueva_presentacion(&mut self) {
        let n = (1..).find(|n| !self.pestanas.iter().any(|p| p.titulo == trf!("Presentación {}", n))).unwrap_or(1);
        self.anadir_nueva(trf!("Presentación {}", n), Vista::Laminas(Box::new(VistaLaminas::nueva(Editor::en_blanco()))));
    }
    pub(super) fn poner_laminas(&mut self, i: usize, p: presentacion::Presentacion) {
        let Some(t) = self.pestanas.get_mut(i) else { return };
        t.recargando = false;
        let (actual, dib) = match &mut t.vista {
            Vista::Laminas(v) => (v.actual, v.dib.take()),
            _ => (0, None),
        };
        let mut v = VistaLaminas::de_leida(p);
        v.actual = actual.min(v.num().saturating_sub(1));
        v.poner_dibujo(dib.or_else(|| trazo::es_dibujo(&t.ruta).then(Box::default)));
        t.vista = Vista::Laminas(Box::new(v));
    }
    pub(super) fn laminas(&mut self) -> Option<&mut VistaLaminas> {
        match &mut self.pestanas.get_mut(self.actual)?.vista {
            Vista::Laminas(v) => Some(v),
            _ => None,
        }
    }
    /// Prepares editing: the file is read again, and it has to be the one in view.
    pub(super) fn preparar_laminas(&mut self) -> Result<(), String> {
        let p = self.pestanas.get_mut(self.actual).ok_or("no hay nada abierto")?;
        let Vista::Laminas(v) = &mut p.vista else { return Err("no es una presentación".into()) };
        if v.editor.is_some() {
            return Ok(());
        }
        if p.leyendo {
            return Err("Espera a que termine de leerse para editar".into());
        }
        if let Some(e) = &v.no_editable {
            return Err(e.clone());
        }
        let antes = sello(&p.ruta);
        // ODP is edited through its in-memory PPTX translation, as when it was read.
        let b = crate::formatos::leer(&p.ruta).map(|x| x.0);
        if antes.is_none() || antes != p.sello || antes != sello(&p.ruta) {
            self.recargar();
            return Err("El archivo ha cambiado: se vuelve a leer".into());
        }
        let r = b.and_then(|b| catch_unwind(AssertUnwindSafe(|| Editor::nuevo(b))).unwrap_or_else(|_| Err("tiene algo que no se sabe cambiar".into())));
        match r {
            Ok(e) => {
                // If what was read does not match the editor, everything is drawn from the editor.
                if e.num() != v.leidas.len() {
                    v.leidas.clear();
                    v.minis.clear();
                }
                v.editor = Some(e);
                v.hoja = None;
                Ok(())
            }
            Err(e) => {
                let e = trf!("No se puede editar: {}", e);
                v.no_editable = Some(e.clone());
                Err(e)
            }
        }
    }
    /// Changes the current presentation and shows the failure, if any.
    pub(super) fn en_laminas<T>(&mut self, f: impl FnOnce(&mut VistaLaminas, &mut Fuentes) -> Result<T, String>) -> Option<T> {
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return None;
        }
        let p = self.pestanas.get_mut(self.actual)?;
        let Vista::Laminas(v) = &mut p.vista else { return None };
        let r = catch_unwind(AssertUnwindSafe(|| f(v, &mut self.fuentes))).unwrap_or_else(|_| Err("no se ha podido hacer".into()));
        v.tocado();
        match r {
            Ok(x) => {
                p.nota = None;
                Some(x)
            }
            Err(e) => {
                p.nota = Some(e);
                None
            }
        }
    }
    /// Changes the text being typed in and lays out only that shape again.
    pub(super) fn en_texto(&mut self, op: impl FnOnce(&mut Editor, usize, &EnTexto) -> Result<(u32, PosT), String>) {
        self.en_laminas(|v, f| {
            let t = v.texto.clone().ok_or("no se está escribiendo")?;
            let i = v.actual;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let (cuerpo, pos) = op(e, i, &t)?;
            if let Some(x) = &mut v.texto {
                (x.cuerpo, x.cur, x.ancla, x.x) = (cuerpo, pos, pos, None);
                // What was pending is now in the text, and whatever follows inherits it.
                x.pendiente.clear();
            }
            v.recomponer(t.forma, f);
            Ok(())
        });
    }
    /// Shapes a change affects: the one with the text, or the selected ones.
    fn afectadas(&mut self) -> Vec<u32> {
        let Some(v) = self.laminas() else { return vec![] };
        match &v.texto {
            Some(t) => vec![t.forma],
            None => v.sel.clone(),
        }
    }
    /// Character format: on the selected text or on all the text of the selected shapes.
    fn formato_texto(&mut self, x: FormatoT) {
        let vacio = self.laminas().and_then(|v| v.texto.as_ref()).is_some_and(|t| t.cur == t.ancla);
        if vacio {
            if let Some(t) = self.laminas().and_then(|v| v.texto.as_mut()) {
                t.pendiente.retain(|p| std::mem::discriminant(p) != std::mem::discriminant(&x));
                t.pendiente.push(x.clone());
            }
            // In an empty paragraph, also for its end mark.
            let vacio_par = self.laminas().and_then(|v| {
                let t = v.texto.as_ref()?;
                let e = v.editor.as_mut()?;
                Some(e.largos(v.actual, t.cuerpo).get(t.cur.p).copied() == Some(0))
            });
            if vacio_par != Some(true) {
                return;
            }
        }
        let ids = self.afectadas();
        self.en_laminas(|v, f| {
            let i = v.actual;
            let t = v.texto.clone();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let mut cambiadas = vec![];
            e.agrupar(|e| {
                for id in &ids {
                    let f0 = v.hoja.as_ref().and_then(|h| h.formas.iter().find(|f| f.id == *id));
                    // In a table cell, the cell's own body.
                    let cuerpo = match (&t, f0.and_then(|f| f.texto.as_ref())) {
                        (Some(t), _) if t.forma == *id => t.cuerpo,
                        (_, Some(tv)) => tv.cuerpo,
                        _ => continue,
                    };
                    let (a, b) = match &t {
                        Some(t) => t.rango(),
                        None => (PosT::default(), e.fin_texto(i, cuerpo)),
                    };
                    let c = e.formatear(i, *id, cuerpo, a, b, &x)?;
                    cambiadas.push((*id, c));
                }
                Ok(())
            })?;
            for (id, c) in cambiadas {
                if let Some(t) = v.texto.as_mut().filter(|t| t.forma == id) {
                    t.cuerpo = c;
                }
                v.recomponer(id, f);
            }
            Ok(())
        });
    }
    fn formato_parrafo(&mut self, x: impl Fn(&[(usize, u8)]) -> FormatoP) {
        let ids = self.afectadas();
        self.en_laminas(|v, f| {
            let i = v.actual;
            let datos: Vec<(u32, u32, usize, usize, Vec<(usize, u8)>)> = ids
                .iter()
                .filter_map(|id| {
                    let cuerpo = match &v.texto {
                        Some(t) if t.forma == *id => t.cuerpo,
                        _ => v.forma(*id)?.texto.as_ref()?.cuerpo,
                    };
                    let (a, b, act) = v.parrafos_de(*id);
                    Some((*id, cuerpo, a, b, act))
                })
                .collect();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let mut cambiadas = vec![];
            e.agrupar(|e| {
                for (id, cuerpo, a, b, act) in &datos {
                    cambiadas.push((*id, e.parrafos(i, *id, *cuerpo, *a, *b, x(act), act)?));
                }
                Ok(())
            })?;
            for (id, c) in cambiadas {
                if let Some(t) = v.texto.as_mut().filter(|t| t.forma == id) {
                    t.cuerpo = c;
                }
                v.recomponer(id, f);
            }
            Ok(())
        });
    }
    /// Opens a menu of its own below its button.
    fn menu_op(&mut self, o: Op, v: Vec<barra::Opcion>) {
        let c = self.zonas.iter().find(|z| z.1 == Accion::Proyector(o)).map(|z| z.0);
        let (x, y) = c.map_or(self.raton, |c| (c[0], c[1] + c[3] + 1.));
        self.pos_menu = (x, y);
        self.abrir_menu(x, y, v);
    }
    fn opciones_nueva(&mut self) -> Vec<barra::Opcion> {
        let nombres = self.laminas().and_then(|v| v.editor.as_ref()).map(|e| e.disenos()).unwrap_or_default();
        nombres.into_iter().take(40).enumerate().map(|(k, n)| op(n, "", Accion::Proyector(Op::Nueva(k as u8)))).collect()
    }
    pub(super) fn op_proyector(&mut self, o: Op) -> Option<Orden2> {
        if o == Op::NuevaPresentacion {
            self.nueva_presentacion();
            return None;
        }
        if o == Op::Dibujo(OpD::Nuevo) {
            self.nuevo_dibujo();
            return None;
        }
        if let Op::Pase(_) = o {
            return self.op_pase(o);
        }
        self.laminas()?;
        if self.fuera_del_patron(o) {
            return None;
        }
        if let Op::Patron(p) = o {
            return self.op_patron(p);
        }
        if let Op::Extra(x) = o {
            return self.op_extra(x);
        }
        if o == Op::ExportarPng {
            return self.pedir_imagen(false);
        }
        if self.op_mas(o) {
            return None;
        }
        match o {
            Op::NuevaPresentacion => {}
            Op::MenuNueva => {
                if let Err(e) = self.preparar_laminas() {
                    self.anotar(e);
                    return None;
                }
                let v = self.opciones_nueva();
                self.menu_op(o, v);
            }
            Op::MenuInsertar => {
                let mut v = vec![op("Cuadro de texto", "", Accion::Proyector(Op::Cuadro)), op("Imagen…", "", Accion::Imagen), op("Tabla…", "", Accion::MenuTabla), op("Encabezado y pie de página…", "", Accion::Proyector(Op::Patron(OpP::Pie))), raya()];
                v.extend(FORMAS.iter().enumerate().map(|(k, f)| op(f.0, "", Accion::Proyector(Op::Forma(k as u8)))));
                self.menu_op(o, v);
            }
            Op::MenuOrden => self.menu_op(
                o,
                vec![
                    op("Traer al frente", "", Accion::Proyector(Op::Frente(true))),
                    op("Enviar al fondo", "", Accion::Proyector(Op::Frente(false))),
                    raya(),
                    op("Agrupar", "", Accion::Proyector(Op::Agrupar)),
                    op("Desagrupar", "", Accion::Proyector(Op::Desagrupar)),
                    raya(),
                    op("Girar 90° a la derecha", "", Accion::Proyector(Op::Girar(90))),
                    op("Girar 90° a la izquierda", "", Accion::Proyector(Op::Girar(-90))),
                    op("Voltear horizontalmente", "", Accion::Proyector(Op::Dibujo(OpD::Voltear(true)))),
                    op("Voltear verticalmente", "", Accion::Proyector(Op::Dibujo(OpD::Voltear(false)))),
                    op("Alinear y distribuir…", "", Accion::Proyector(Op::Dibujo(OpD::MenuAlinear))),
                    raya(),
                    op("Eliminar", "Supr", Accion::Proyector(Op::BorrarFormas)),
                ],
            ),
            Op::MenuContorno => {
                let v = CONTORNOS.iter().map(|(n, c)| op(*n, "", Accion::Proyector(Op::Contorno(*c)))).collect();
                self.menu_op(o, v);
            }
            Op::MenuTransicion => {
                let actual = self.laminas().map(|v| {
                    let i = v.actual;
                    v.transicion(i).tipo
                });
                let mut v: Vec<barra::Opcion> = TIPOS.iter().enumerate().map(|(k, (tp, n))| op(format!("{}{}", if actual == Some(*tp) { "✓ " } else { "     " }, crate::idioma::tr(n)), "", Accion::Proyector(Op::Transicion(k as u8)))).collect();
                v.extend([raya(), op("Aplicar a todas", "", Accion::Proyector(Op::TransicionTodas))]);
                v.extend(self.opciones_avance());
                self.menu_op(o, v);
            }
            Op::Nueva(k) => {
                self.en_laminas(|v, _| {
                    v.dejar_notas()?;
                    v.dejar_texto();
                    let i = v.editor.as_mut().ok_or("no se puede editar")?.nueva_diapositiva(Some(v.actual), k as usize)?;
                    v.ir(i)
                });
            }
            Op::Duplicar => {
                self.en_laminas(|v, _| {
                    v.dejar_notas()?;
                    let i = v.editor.as_mut().ok_or("no se puede editar")?.duplicar(v.actual)?;
                    v.ir(i)
                });
            }
            Op::Eliminar => {
                self.en_laminas(|v, _| {
                    v.dejar_notas()?;
                    v.dejar_texto();
                    v.editor.as_mut().ok_or("no se puede editar")?.borrar_diapositiva(v.actual)?;
                    v.sel.clear();
                    let i = v.actual.min(v.num().saturating_sub(1));
                    v.actual = usize::MAX;
                    v.ir(i)
                });
            }
            Op::Ocultar => {
                self.en_laminas(|v, _| {
                    let i = v.actual;
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let o = e.oculta(i);
                    e.ocultar(i, !o)
                });
            }
            Op::Cuadro | Op::Forma(_) => {
                self.en_laminas(|v, _| {
                    let (w, h) = v.medidas();
                    let i = v.actual;
                    v.dejar_texto();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let id = match o {
                        Op::Cuadro => e.insertar_cuadro(i, [w * 0.3, h * 0.42, w * 0.4, h * 0.1])?,
                        Op::Forma(k) => e.insertar_forma(i, k as usize, [w * 0.375, h * 0.35, w * 0.25, h * 0.3])?,
                        _ => return Ok(()),
                    };
                    v.sel = vec![id];
                    // In a text box, typing starts right away.
                    if o == Op::Cuadro {
                        v.texto = Some(EnTexto { forma: id, cuerpo: 0, cur: PosT::default(), ancla: PosT::default(), pendiente: vec![], x: None });
                    }
                    Ok(())
                });
                // The body of the new box is known when it is drawn.
                let fuentes = &mut self.fuentes;
                if let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    v.asegurar(fuentes);
                    if let Some(t) = v.texto.clone() {
                        let c = v.forma(t.forma).and_then(|f| f.texto.as_ref()).map_or(0, |x| x.cuerpo);
                        if let Some(x) = &mut v.texto {
                            x.cuerpo = c;
                        }
                    }
                }
            }
            Op::Frente(frente) => {
                let ids = self.afectadas();
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.orden_z(v.actual, &ids, frente));
            }
            Op::BorrarFormas => {
                let ids = self.afectadas();
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    v.editor.as_mut().ok_or("no se puede editar")?.borrar_formas(v.actual, &ids)?;
                    v.sel.clear();
                    Ok(())
                });
            }
            Op::Contorno(c) => {
                let ids = self.afectadas();
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_color(v.actual, &ids, true, c));
            }
            Op::Transicion(k) => {
                self.en_laminas(|v, _| {
                    let tipo = tipo_de(k);
                    v.editor.as_mut().ok_or("no se puede editar")?.poner_transicion(v.actual, Transicion { tipo, dir: Dir::Izq, ms: 700 })
                });
            }
            Op::TransicionTodas => {
                self.en_laminas(|v, _| {
                    let t = v.transicion(v.actual);
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    e.agrupar(|e| (0..e.num()).try_for_each(|i| e.poner_transicion(i, t)))
                });
            }
            Op::Notas => self.empezar_notas(),
            Op::Dibujo(d) => return self.op_dibujo(d),
            _ => {}
        }
        None
    }
    /// Common commands (format, copy, undo…) in a presentation.
    pub(super) fn orden_laminas(&mut self, a: Accion) -> Option<Orden2> {
        let notas = self.laminas().is_some_and(|v| v.notas_campo.is_some());
        if notas {
            let v = self.laminas()?;
            let c = v.notas_campo.as_mut()?;
            match a {
                Accion::Copiar | Accion::Cortar => {
                    let s = c.elegido().to_string();
                    if a == Accion::Cortar {
                        c.insertar("");
                    }
                    return (!s.is_empty()).then_some(Orden2::Copiar(s));
                }
                Accion::Todo => {
                    c.todo();
                    return None;
                }
                Accion::Deshacer | Accion::Rehacer => {}
                _ => return None,
            }
        }
        match a {
            Accion::Deshacer | Accion::Rehacer => {
                self.en_laminas(|v, _| {
                    v.dejar_notas()?;
                    v.dejar_texto();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    if !e.deshacer(a == Accion::Rehacer) {
                        return Err(if a == Accion::Rehacer { "No hay nada que rehacer" } else { "No hay nada que deshacer" }.into());
                    }
                    v.acotar();
                    Ok(())
                });
            }
            Accion::Copiar | Accion::Cortar => return self.copiar_laminas(a == Accion::Cortar),
            Accion::Todo => {
                let f = &mut self.fuentes;
                let v = match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    Some(Vista::Laminas(v)) => v,
                    _ => return None,
                };
                v.asegurar(f);
                match &mut v.texto {
                    Some(t) => {
                        let fin = v.editor.as_mut().map(|e| e.fin_texto(v.actual, t.cuerpo)).unwrap_or_default();
                        (t.ancla, t.cur) = (PosT::default(), fin);
                    }
                    None => v.sel = v.formas().iter().map(|f| f.id).collect(),
                }
            }
            Accion::Imagen => {
                if let Err(e) = self.preparar_laminas() {
                    self.anotar(e);
                    return None;
                }
                return Some(Orden2::Imagen(self.pestanas[self.actual].id));
            }
            Accion::Tabla(f, c) => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    let id = v.editor.as_mut().ok_or("no se puede editar")?.insertar_tabla(v.actual, f as usize, c as usize)?;
                    v.sel = vec![id];
                    Ok(())
                });
            }
            Accion::Color(true, c) => {
                let ids = self.afectadas();
                self.en_laminas(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.poner_color(v.actual, &ids, false, c));
            }
            Accion::Borrar => return self.op_proyector(Op::BorrarFormas),
            Accion::AlinH(k) => self.formato_parrafo(|_| FormatoP::Alin(k)),
            Accion::Sangria(d) => self.formato_parrafo(|_| FormatoP::Nivel(d as i32)),
            Accion::ListaTexto(n) => self.formato_parrafo(|act| {
                let quiere = 1 + n as u8;
                FormatoP::Vineta(if act.iter().all(|x| x.1 == quiere) { 0 } else { quiere })
            }),
            _ => {
                let x = self.laminas().map(|v| v.aspecto())?;
                let f = match a {
                    Accion::Negrita => FormatoT::Negrita(!x.negrita),
                    Accion::Cursiva => FormatoT::Cursiva(!x.cursiva),
                    Accion::Subrayado => FormatoT::Subrayado(!x.subrayado),
                    Accion::Tachado => FormatoT::Tachado(!x.tachado),
                    Accion::Tam(d) => FormatoT::Tam(super::hoja::otro_tam(x.tam, d)),
                    Accion::PonerTam(i) => FormatoT::Tam(super::hoja::TAMANOS[i as usize % super::hoja::TAMANOS.len()]),
                    Accion::Fuente(i) => FormatoT::Fuente(super::hoja::FUENTES[i as usize % super::hoja::FUENTES.len()].into()),
                    Accion::Color(false, c) => FormatoT::Color(c),
                    _ => return None,
                };
                self.formato_texto(f);
            }
        }
        None
    }
    fn copiar_laminas(&mut self, cortar: bool) -> Option<Orden2> {
        let f = &mut self.fuentes;
        let v = match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Laminas(v)) => v,
            _ => return None,
        };
        v.asegurar(f);
        if let Some(t) = v.texto.clone() {
            let (a, b) = t.rango();
            if a == b {
                return None;
            }
            let s = v.editor.as_mut()?.texto_entre(v.actual, t.cuerpo, a, b);
            if cortar {
                self.en_texto(|e, i, t| e.borrar_texto(i, t.forma, t.cuerpo, a, b));
            }
            return Some(Orden2::Copiar(s));
        }
        let cajas: Vec<(u32, [f32; 4])> = v.sel.iter().filter_map(|id| v.forma(*id).map(|f| (*id, f.caja))).collect();
        if cajas.is_empty() {
            return None;
        }
        let i = v.actual;
        let r = v.editor.as_mut()?.copiar(i, &cajas);
        match r {
            Ok(r) => {
                // What goes to the system clipboard also serves to recognise it when pasting.
                let s = if r.texto.is_empty() { trf!("[{} formas]", cajas.len()) } else { r.texto.clone() };
                v.recorte = Some(r);
                if cortar {
                    self.op_proyector(Op::BorrarFormas);
                }
                if let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    if let Some(r) = &mut v.recorte {
                        r.texto = s.clone();
                    }
                }
                Some(Orden2::Copiar(s))
            }
            Err(e) => {
                self.anotar(e);
                None
            }
        }
    }
    pub(super) fn pegar_laminas(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n");
        let Some(v) = self.laminas() else { return };
        if let Some(c) = &mut v.notas_campo {
            c.insertar(&s);
            return;
        }
        if v.texto.is_some() {
            let s2 = s.clone();
            self.en_texto(|e, i, t| {
                let (a, b) = t.rango();
                e.escribir(i, t.forma, t.cuerpo, a, b, &s2, &t.pendiente)
            });
            return;
        }
        let propia = v.recorte.clone().filter(|r| r.texto.trim_end() == s.trim_end());
        match propia {
            Some(r) => {
                self.en_laminas(|v, _| {
                    let ids = v.editor.as_mut().ok_or("no se puede editar")?.pegar(v.actual, &r)?;
                    v.sel = ids;
                    Ok(())
                });
            }
            None if !s.trim().is_empty() => {
                self.op_proyector(Op::Cuadro);
                let s2 = s.clone();
                self.en_texto(|e, i, t| e.escribir(i, t.forma, t.cuerpo, t.cur, t.cur, &s2, &[]));
            }
            None => {}
        }
    }
    pub(super) fn imagen_laminas(&mut self, id: u64, ruta: PathBuf) {
        let Some(i) = self.pestanas.iter().position(|p| p.id == id) else { return };
        self.elegir(i);
        if self.imagen_de_fondo(&ruta) {
            return;
        }
        let leida = (|| {
            let m = std::fs::metadata(&ruta).map_err(|e| e.to_string())?;
            if m.len() > 50 << 20 {
                return Err("la imagen es demasiado grande".to_string());
            }
            let b = std::fs::read(&ruta).map_err(|e| e.to_string())?;
            let (w, h, ext) = dibujo::medir_imagen(&b).ok_or("ese archivo no es una imagen PNG, JPEG, GIF o BMP")?;
            Ok((b, w, h, ext))
        })();
        match leida {
            Ok((b, w, h, ext)) => {
                self.en_laminas(|v, _| {
                    v.dejar_texto();
                    let id = v.editor.as_mut().ok_or("no se puede editar")?.insertar_imagen(v.actual, b, ext, w, h)?;
                    v.sel = vec![id];
                    Ok(())
                });
            }
            Err(e) => self.anotar(trf!("No se ha insertado: {}", e)),
        }
    }
    /// Right-click menu over the presentation.
    pub(super) fn menu_laminas(&mut self, x: f32, y: f32) {
        if self.menu_modo(x, y).is_some() {
            return;
        }
        if self.es_dibujo_actual() {
            return self.menu_dibujo(x, y);
        }
        if dentro(self.laminas().map_or([0.; 4], |v| v.sitio.lienzo), x, y) {
            if let Err(e) = self.preparar_laminas() {
                self.anotar(e);
            }
        }
        let f = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return };
        v.asegurar(f);
        let s = v.sitio;
        let mut o = vec![];
        if dentro(s.panel, x, y) {
            if let Some(i) = v.mini_en(x, y) {
                let _ = v.ir(i);
                v.foco_panel = true;
                let oculta = v.oculta(i);
                o.extend([op("Diapositiva nueva", "Ctrl+M", Accion::Proyector(Op::MenuNueva)), op("Duplicar", "Ctrl+D", Accion::Proyector(Op::Duplicar)), op("Eliminar", "Supr", Accion::Proyector(Op::Eliminar)), op(if oculta { "Mostrar" } else { "Ocultar" }, "", Accion::Proyector(Op::Ocultar)), raya(), op("Transición…", "", Accion::Proyector(Op::MenuTransicion)), op("Presentar desde aquí", "Mayús+F5", Accion::PresentarAqui)]);
            }
        } else {
            v.foco_panel = false;
            let (sx, sy) = v.a_diapo(x, y);
            match v.forma_en(sx, sy) {
                Some(id) => {
                    if !v.sel.contains(&id) && v.texto.as_ref().is_none_or(|t| t.forma != id) {
                        v.dejar_texto();
                        v.sel = vec![id];
                    }
                    let celda = v.celda_en(id, sx, sy).map(|c| (c.fila, c.col));
                    v.extra.celda_menu = celda;
                    let varias = v.sel.len() > 1;
                    o.extend([op("Cortar", "Ctrl+X", Accion::Cortar), op("Copiar", "Ctrl+C", Accion::Copiar), op("Pegar", "Ctrl+V", Accion::Pegar), raya()]);
                    if celda.is_some() {
                        o.extend(self.opciones_tabla());
                        o.push(raya());
                    }
                    o.extend([op("Traer al frente", "", Accion::Proyector(Op::Frente(true))), op("Enviar al fondo", "", Accion::Proyector(Op::Frente(false)))]);
                    o.push(if varias { op("Agrupar", "", Accion::Proyector(Op::Agrupar)) } else { op("Desagrupar", "", Accion::Proyector(Op::Desagrupar)) });
                    o.extend([op("Animación…", "", Accion::Proyector(Op::MenuAnimacion)), op("Eliminar", "Supr", Accion::Proyector(Op::BorrarFormas))]);
                }
                None => {
                    v.dejar_texto();
                    v.sel.clear();
                    o.extend([op("Pegar", "Ctrl+V", Accion::Pegar), op("Seleccionar todo", "Ctrl+A", Accion::Todo), raya(), op("Diapositiva nueva", "Ctrl+M", Accion::Proyector(Op::MenuNueva)), op("Diseño…", "", Accion::Proyector(Op::MenuDiseno)), op("Transición…", "", Accion::Proyector(Op::MenuTransicion)), op("Exportar como imagen PNG…", "", Accion::Proyector(Op::ExportarPng)), raya(), op("Presentar desde el principio", "F5", Accion::Presentar), op("Presentar desde aquí", "Mayús+F5", Accion::PresentarAqui)]);
                }
            }
        }
        if !o.is_empty() {
            o.extend(self.menu_enlace_lamina());
            self.pos_menu = (x, y);
            self.abrir_menu(x, y, o);
        }
    }
    /// Starts typing the notes of the slide in view.
    fn empezar_notas(&mut self) {
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return;
        }
        let (x, y) = self.raton;
        let f = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return };
        v.dejar_texto();
        v.sel.clear();
        let i = v.actual;
        let s = v.notas_de(i);
        let k = pintar::byte_en_notas(&s, v.sitio.notas, x, y, f);
        let mut c = Campo::nuevo(&s);
        c.poner(k, false);
        v.notas_campo = Some(c);
        v.notas_vistas = Some((i, s));
    }
}

fn tipo_de(k: u8) -> Tipo {
    [Tipo::Ninguna, Tipo::Desvanecer, Tipo::Empujar, Tipo::Barrido, Tipo::Cubrir][k as usize % 5]
}

#[cfg(test)]
#[path = "pruebas_proyector.rs"]
mod pruebas;
#[cfg(test)]
#[path = "pruebas_dibujo.rs"]
mod pruebas_dibujo;
#[cfg(test)]
#[path = "pruebas_patron.rs"]
mod pruebas_patron;
