//! Spelling in the three applications: menu of an underlined word, Tools menu and
//! checking with F7. What is specific to RustyCalc and RustyImpress is in `otras`.
use super::*;
use crate::vista_hoja::ortografia::ErratasHoja;
use crate::vista_word::ortografia::{Compartido, Errata, Revisor};
use std::time::Duration;

mod otras;

const MAX_SUG: usize = 5;
/// Longest wait for the suggestions before opening the menu without them.
const ESPERA: Duration = Duration::from_millis(30);
const ANCHO: f32 = 300.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Oo {
    /// Replace with the suggestion at that index.
    Cambiar(u8),
    IgnorarTodo,
    Anadir,
    Herramientas,
    Activar,
    MenuIdioma,
    /// 0: each text's own; otherwise, one of the installed dictionaries.
    Idioma(u8),
    /// Opens the F7 panel.
    Revisar,
    /// This time, in the panel.
    Ignorar,
    Elegir(u8),
    Cerrar,
    Autocorreccion,
    /// The AutoCorrect options dialog.
    OpcionesAuto,
    Nada,
}

/// Where a misspelled word is, in each kind of document.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Donde {
    Word { pag: usize, errata: Errata },
    /// Bytes of a cell's text.
    Celda { hoja: usize, f: u32, c: u32, a: usize, b: usize },
    /// The cell being edited, or the notes being written.
    Campo { a: usize, b: usize },
    /// Text of a slide (positions in its page), and once known, its shape and paragraph.
    Diapo { i: usize, errata: Errata, pos: Option<(u32, u32, presentacion::edicion::PosT, presentacion::edicion::PosT)> },
    Notas { i: usize, a: usize, b: usize },
}

/// Word of the menu or the panel.
pub(super) struct Palabra {
    pestana: u64,
    donde: Donde,
    palabra: String,
    /// Code of the dictionary it was checked with.
    idioma: String,
    /// Not computed yet.
    sug: Option<Vec<String>>,
}
struct Panel {
    /// Where it is, where it started, and whether it has already wrapped around the document.
    desde: (usize, usize, usize),
    inicio: (usize, usize, usize),
    vuelta: bool,
    elegida: usize,
    mensaje: Option<&'static str>,
}

pub(super) struct Ortografia {
    pub rev: Compartido,
    palabra: Option<Palabra>,
    /// Position of the word's menu.
    en_menu: Option<(f32, f32)>,
    panel: Option<Panel>,
    pub autocorreccion: bool,
    pub auto: super::autocorreccion::Auto,
    idiomas: Vec<String>,
    /// Checks the text fields: the cell being edited and the speaker notes.
    campos: ErratasHoja,
    /// Underlined words of those fields in the last frame, for the right click.
    vistos: Vec<(Caja, Donde, String)>,
}

impl Ortografia {
    pub fn nueva(emisor: Emisor) -> Ortografia {
        let (revisar, auto, reglas) = leer_ajustes();
        let rev = Revisor::compartido(Some(emisor));
        if let Ok(mut r) = rev.lock() {
            r.activa = revisar;
        }
        let mut campos = ErratasHoja::default();
        campos.rev = Some(rev.clone());
        let mut auto_ = super::autocorreccion::Auto::default();
        auto_.reglas = reglas;
        Ortografia { rev, palabra: None, en_menu: None, panel: None, autocorreccion: auto, auto: auto_, idiomas: vec![], campos, vistos: vec![] }
    }
}

/// `$XDG_CONFIG_HOME/rustyoffice/ortografia`, next to the theme. In tests, none.
fn ajustes() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    ::ortografia::Personal::ruta_por_defecto().map(|p| p.with_file_name("ortografia"))
}
/// Check while typing, autocorrection and its rules; all on unless they were turned off.
/// In tests of other parts autocorrection is absent, so what is typed stays as it is.
fn leer_ajustes() -> (bool, bool, ::ortografia::autocorreccion::Opciones) {
    let t = ajustes().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut reglas = ::ortografia::autocorreccion::Opciones::default();
    reglas.leer(&t);
    (!t.lines().any(|l| l.trim() == "revisar=no"), !cfg!(test) && !t.lines().any(|l| l.trim() == "autocorreccion=no"), reglas)
}

/// `es_ES` → «Español (España)».
pub(super) fn nombre_idioma(c: &str) -> String {
    let n = ::ortografia::normalizar(c);
    let mut p = n.split('_');
    let lengua = match p.next().unwrap_or("") {
        "es" => "Español",
        "ca" => "Catalán",
        "en" => "Inglés",
        "fr" => "Francés",
        "de" => "Alemán",
        "it" => "Italiano",
        "pt" => "Portugués",
        "gl" => "Gallego",
        "eu" => "Euskera",
        "nl" => "Neerlandés",
        "ast" => "Asturiano",
        "an" => "Aragonés",
        _ => return n,
    };
    let pais = match p.next() {
        Some("ES") => "España",
        Some("US") => "Estados Unidos",
        Some("GB") => "Reino Unido",
        Some("MX") => "México",
        Some("AR") => "Argentina",
        Some("FR") => "Francia",
        Some("DE") => "Alemania",
        Some("IT") => "Italia",
        Some("PT") => "Portugal",
        Some("BR") => "Brasil",
        Some(o) => return format!("{} ({o})", crate::idioma::tr(lengua)),
        None => return crate::idioma::tr(lengua).into(),
    };
    format!("{} ({})", crate::idioma::tr(lengua), crate::idioma::tr(pais))
}

impl App {
    fn rev(&self) -> std::sync::MutexGuard<'_, Revisor> {
        // A panic while the checker is taken must not leave it unusable.
        self.orto.rev.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn guardar_ajustes_orto(&self) {
        if let Some(p) = ajustes() {
            let _ = p.parent().map(std::fs::create_dir_all);
            let si = |b: bool| if b { "si" } else { "no" };
            let t = format!("revisar={}\nautocorreccion={}\n{}", si(self.rev().activa), si(self.orto.autocorreccion), self.orto.auto.reglas.escribir());
            let _ = std::fs::write(p, t);
        }
    }
    fn vista_word(&mut self) -> Option<&mut VistaWord> {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) if v.laminas.is_none() => Some(v),
            _ => None,
        }
    }
    /// The tab can be spell checked: a text document, a workbook or a presentation.
    fn orto_revisable(&self) -> bool {
        matches!(self.vista(), Some(Vista::Word(v)) if v.laminas.is_none()) || matches!(self.vista(), Some(Vista::Hoja(_) | Vista::Laminas(_)))
    }
    /// Before drawing: the document in view uses the application's checker.
    pub(super) fn enganchar_ortografia(&mut self) {
        self.orto.vistos.clear();
        let r = self.orto.rev.clone();
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) if v.laminas.is_none() => {
                v.erratas.rev.get_or_insert(r);
            }
            Some(Vista::Hoja(v)) => {
                v.orto.rev.get_or_insert(r);
            }
            Some(Vista::Laminas(v)) => {
                v.erratas.rev.get_or_insert(r);
            }
            _ => {}
        }
    }
    /// Something finished in another thread: dictionaries or suggestions.
    pub(super) fn ortografia_lista(&mut self) {
        self.rev().recoger();
        // The panel was waiting for a dictionary (and so has no word yet).
        if self.orto.panel.as_ref().is_some_and(|p| p.mensaje == Some(CARGANDO)) {
            self.buscar_en_panel();
            return;
        }
        let Some(p) = &self.orto.palabra else { return };
        if p.sug.is_some() {
            return;
        }
        let s = self.rev().sugerencias_ya(&p.idioma, &p.palabra);
        if let Some(p) = &mut self.orto.palabra {
            p.sug = s;
        }
        if self.orto.palabra.as_ref().is_some_and(|p| p.sug.is_some()) {
            if let (Some((x, y)), Some(m)) = (self.orto.en_menu, &self.menu) {
                if (m.x, m.y) == (x, y) {
                    self.abrir_menu(x, y, self.opciones_palabra());
                }
            }
        }
    }
    /// Suggestions right away if they come quickly; otherwise they arrive later through `ortografia_lista`.
    fn sugerir(&mut self) {
        let Some(p) = &self.orto.palabra else { return };
        let (idioma, w) = (p.idioma.clone(), p.palabra.clone());
        let ya = self.rev().sugerencias_ya(&idioma, &w);
        let s = ya.or_else(|| {
            let rx = self.rev().pedir_sugerencias(&idioma, &w, MAX_SUG)?;
            rx.recv_timeout(ESPERA).ok()
        });
        if let Some(p) = &mut self.orto.palabra {
            p.sug = s;
        }
    }
    /// Right click on an underlined word: its menu. Returns whether it was one.
    pub(super) fn menu_palabra(&mut self, x: f32, y: f32) -> bool {
        let id = self.pestanas.get(self.actual).map_or(0, |p| p.id);
        let hallada = match self.vista() {
            Some(Vista::Word(_)) => self.palabra_word_en(x, y),
            Some(Vista::Hoja(_) | Vista::Laminas(_)) => self.palabra_otra_en(x, y),
            _ => None,
        };
        let Some((donde, palabra, idioma)) = hallada else { return false };
        self.orto.palabra = Some(Palabra { pestana: id, donde, palabra, idioma, sug: None });
        self.sugerir();
        self.orto.en_menu = Some((x, y));
        self.abrir_menu(x, y, self.opciones_palabra());
        true
    }
    fn palabra_word_en(&mut self, x: f32, y: f32) -> Option<(Donde, String, String)> {
        let v = self.vista_word()?;
        v.errata_en(x, y)?;
        v.pulsar(x, y, false, 1);
        // May re-lay out the pages: the word is looked up again.
        let _ = self.preparar_word();
        let (pag, errata) = self.vista_word().and_then(|v| v.errata_en(x, y))?;
        let (w, i) = (errata.palabra.clone(), errata.idioma.clone());
        Some((Donde::Word { pag, errata }, w, i))
    }
    fn opciones_palabra(&self) -> Vec<barra::Opcion> {
        let Some(p) = &self.orto.palabra else { return vec![] };
        let mut v = match &p.sug {
            None => vec![op("Buscando sugerencias…", "", Accion::Orto(Oo::Nada))],
            Some(s) if s.is_empty() => vec![op("(Sin sugerencias)", "", Accion::Orto(Oo::Nada))],
            Some(s) => s.iter().enumerate().map(|(i, s)| op(s.clone(), "", Accion::Orto(Oo::Cambiar(i as u8)))).collect(),
        };
        v.extend([raya(), op("Ignorar todo", "", Accion::Orto(Oo::IgnorarTodo)), op("Añadir al diccionario", "", Accion::Orto(Oo::Anadir)), raya(), op("Ortografía…", "F7", Accion::Orto(Oo::Revisar))]);
        v
    }
    /// The chosen word, if it still belongs to the tab in view.
    fn palabra_aqui(&self) -> Option<&Palabra> {
        let id = self.pestanas.get(self.actual)?.id;
        self.orto.palabra.as_ref().filter(|p| p.pestana == id)
    }
    fn opciones_herramientas(&self) -> Vec<barra::Opcion> {
        let (activa, auto) = (self.rev().activa, self.orto.autocorreccion);
        let marca = |si: bool, s: &str| format!("{}{}", if si { "✓ " } else { "     " }, crate::idioma::tr(s));
        let mut v = vec![];
        // Spell checking in texts, workbooks and presentations; mail merge in texts;
        // preferences are for everything.
        if self.orto_revisable() {
            v = vec![
                op(marca(false, "Ortografía…"), "F7", Accion::Orto(Oo::Revisar)),
                op(marca(activa, "Revisar al escribir"), "", Accion::Orto(Oo::Activar)),
                op(marca(false, "Idioma del documento…"), "", Accion::Orto(Oo::MenuIdioma)),
                raya(),
                op(marca(auto, "Autocorrección al escribir"), "", Accion::Orto(Oo::Autocorreccion)),
                op(marca(false, "Opciones de autocorrección…"), "", Accion::Orto(Oo::OpcionesAuto)),
            ];
        }
        v.extend(self.opciones_correspondencia(&marca));
        v.extend(self.calc_tools_entries(&marca));
        v.extend(self.herramientas_herr(&marca));
        if !v.is_empty() {
            v.push(raya());
        }
        v.extend(self.opciones_comunes());
        v
    }
    /// Spell checker switches, for the Preferences dialog.
    pub(super) fn ortografia_activa(&self) -> (bool, bool) {
        (self.rev().activa, self.orto.autocorreccion)
    }
    pub(super) fn poner_ortografia(&mut self, revisar: bool, auto: bool) {
        {
            let mut r = self.rev();
            if r.activa != revisar {
                r.activa = revisar;
                r.version += 1;
            }
        }
        self.orto.autocorreccion = auto;
        self.guardar_ajustes_orto();
    }
    /// Language chosen for the whole document, if any.
    fn idioma_elegido(&mut self) -> Option<Option<String>> {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) if v.laminas.is_none() => Some(v.erratas.idioma.clone()),
            Some(Vista::Hoja(v)) => Some(v.orto.idioma.clone()),
            Some(Vista::Laminas(v)) => Some(v.erratas.idioma.clone()),
            _ => None,
        }
    }
    fn elegir_idioma(&mut self, elegido: Option<String>) {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) if v.laminas.is_none() => {
                v.erratas.idioma = elegido;
                v.erratas.olvidar();
            }
            Some(Vista::Hoja(v)) => {
                v.orto.idioma = elegido;
                v.orto.olvidar();
            }
            Some(Vista::Laminas(v)) => {
                v.erratas.idioma = elegido;
                v.erratas.olvidar();
            }
            _ => {}
        }
        self.orto.campos.olvidar();
    }
    pub(super) fn orden_orto(&mut self, o: Oo) -> Option<Orden2> {
        match o {
            Oo::Nada => {}
            Oo::Herramientas => {
                let c = self.zonas.iter().find(|z| z.1 == Accion::Orto(Oo::Herramientas)).map(|z| z.0).unwrap_or([self.pos_menu.0, self.pos_menu.1, 0., 0.]);
                self.pos_menu = (c[0], c[1] + c[3] + 1.);
                self.abrir_menu(self.pos_menu.0, self.pos_menu.1, self.opciones_herramientas());
            }
            Oo::Activar | Oo::Autocorreccion => {
                if o == Oo::Activar {
                    let mut r = self.rev();
                    r.activa = !r.activa;
                    r.version += 1;
                } else {
                    self.orto.autocorreccion = !self.orto.autocorreccion;
                    self.orto.auto.sugerida = None;
                }
                self.guardar_ajustes_orto();
            }
            Oo::OpcionesAuto => self.abrir_opciones_auto(),
            Oo::MenuIdioma => {
                self.orto.idiomas = ::ortografia::disponibles();
                let actual = self.idioma_elegido().unwrap_or_default();
                let marca = |si: bool, s: String| format!("{}{}", if si { "✓ " } else { "     " }, crate::idioma::tr(&s));
                let primero = if matches!(self.vista(), Some(Vista::Word(_))) { "El de cada texto".to_string() } else { trf!("El predeterminado ({})", nombre_idioma(&crate::vista_word::ortografia::idioma_defecto())) };
                let mut v = vec![op(marca(actual.is_none(), primero), "", Accion::Orto(Oo::Idioma(0)))];
                if !self.orto.idiomas.is_empty() {
                    v.push(raya());
                }
                for (i, c) in self.orto.idiomas.iter().enumerate().take(200) {
                    let si = actual.as_deref().is_some_and(|a| ::ortografia::normalizar(a) == *c);
                    v.push(op(marca(si, nombre_idioma(c)), "", Accion::Orto(Oo::Idioma(i as u8 + 1))));
                }
                if self.orto.idiomas.is_empty() {
                    v.push(op("No hay diccionarios instalados", "", Accion::Orto(Oo::Nada)));
                }
                self.abrir_menu(self.pos_menu.0, self.pos_menu.1, v);
            }
            Oo::Idioma(i) => {
                let elegido = (i as usize).checked_sub(1).and_then(|i| self.orto.idiomas.get(i)).map(|c| c.replace('_', "-"));
                self.elegir_idioma(elegido);
            }
            Oo::Cambiar(i) => {
                let Some(p) = self.palabra_aqui() else { return None };
                let Some(nueva) = p.sug.as_ref().and_then(|s| s.get(i as usize)).cloned() else { return None };
                let (donde, w) = (p.donde.clone(), p.palabra.clone());
                self.orto.palabra = None;
                if let Err(e) = self.cambiar_palabra(&donde, &w, &nueva) {
                    self.anotar(e);
                }
                if self.orto.panel.is_some() {
                    if let Some(c) = self.posicion_tras(&donde, nueva.len() as isize - w.len() as isize) {
                        self.mover_panel(c);
                    }
                }
            }
            Oo::IgnorarTodo | Oo::Anadir | Oo::Ignorar => {
                let Some(p) = self.palabra_aqui() else { return None };
                let (w, donde) = (p.palabra.clone(), p.donde.clone());
                match o {
                    Oo::IgnorarTodo => self.rev().ignorar(&w),
                    Oo::Anadir => {
                        let r = self.rev().anadir(&w);
                        if let Err(x) = r {
                            self.anotar(x);
                        }
                    }
                    _ => {}
                }
                self.orto.palabra = None;
                if self.orto.panel.is_some() {
                    // Ignore once moves on past the word; the rest removes it everywhere.
                    let c = match &donde {
                        Donde::Word { pag, errata } if o == Oo::Ignorar => Some((*pag, errata.b.0, errata.b.1)),
                        _ if o == Oo::Ignorar => self.posicion_tras(&donde, 0),
                        _ => Some(clave(&donde)),
                    };
                    if let Some(c) = c {
                        self.mover_panel(c);
                    }
                }
            }
            Oo::Revisar => self.abrir_panel(),
            Oo::Elegir(i) => {
                if let Some(p) = &mut self.orto.panel {
                    p.elegida = i as usize;
                }
            }
            Oo::Cerrar => {
                self.orto.panel = None;
                self.orto.palabra = None;
            }
        }
        None
    }
    /// Changes a misspelled word, as an edit that can be undone.
    fn cambiar_palabra(&mut self, donde: &Donde, w: &str, nueva: &str) -> Result<(), String> {
        match donde {
            Donde::Word { pag, errata } => {
                self.preparar_word()?;
                let f = &mut self.fuentes;
                match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    Some(Vista::Word(v)) => v.cambiar_errata(f, *pag, errata, nueva),
                    _ => Ok(()),
                }
            }
            _ => self.cambiar_otra(donde, w, nueva),
        }
    }
    /// Where the panel goes on from, after a word (and `d` more bytes if it changed).
    fn posicion_tras(&mut self, donde: &Donde, d: isize) -> Option<(usize, usize, usize)> {
        match donde {
            Donde::Word { .. } => self.vista_word().and_then(|v| v.donde_cursor()),
            _ => {
                let (a, b, c) = clave(donde);
                let fin = match donde {
                    Donde::Celda { a, b, .. } | Donde::Notas { a, b, .. } => c + (b - a),
                    Donde::Diapo { errata, .. } if errata.a.0 == errata.b.0 => c + (errata.b.1 - errata.a.1),
                    _ => c + 1,
                };
                Some((a, b, (fin as isize + d).max(0) as usize))
            }
        }
    }

    // ---------- F7 panel ----------

    fn abrir_panel(&mut self) {
        if !self.orto_revisable() {
            return;
        }
        if self.editando() && !self.confirmar_celda(0, 0) {
            return;
        }
        let _ = self.preparar_word();
        self.enganchar_ortografia();
        // Asking for the check turns it on.
        {
            let mut r = self.rev();
            if !r.activa {
                r.activa = true;
                r.version += 1;
            }
        }
        let inicio = match self.vista() {
            Some(Vista::Word(_)) => self.vista_word().and_then(|v| v.donde_cursor()).unwrap_or_default(),
            _ => self.inicio_otra(),
        };
        self.orto.panel = Some(Panel { desde: inicio, inicio, vuelta: inicio == (0, 0, 0), elegida: 0, mensaje: None });
        self.buscar_en_panel();
    }
    fn mover_panel(&mut self, desde: (usize, usize, usize)) {
        if let Some(p) = &mut self.orto.panel {
            p.desde = desde;
            p.elegida = 0;
        }
        self.buscar_en_panel();
    }
    /// Next misspelled word from a point up to another (or the end). `Err` while a
    /// dictionary is loading.
    fn siguiente_para_panel(&mut self, desde: (usize, usize, usize), hasta: Option<(usize, usize, usize)>) -> Result<Option<(Donde, String, String)>, ()> {
        match self.vista() {
            Some(Vista::Word(_)) => {
                let Some(v) = self.vista_word() else { return Ok(None) };
                Ok(v.siguiente_errata(desde, hasta)?.map(|(pag, e)| {
                    let (w, i) = (e.palabra.clone(), e.idioma.clone());
                    (Donde::Word { pag, errata: e }, w, i)
                }))
            }
            _ => self.siguiente_otra(desde, hasta),
        }
    }
    /// Looks for the next unknown word and selects it in the document.
    fn buscar_en_panel(&mut self) {
        let id = self.pestanas.get(self.actual).map_or(0, |p| p.id);
        let Some(p) = &self.orto.panel else { return };
        let (desde, inicio, vuelta) = (p.desde, p.inicio, p.vuelta);
        if !self.orto_revisable() {
            self.orto.panel = None;
            return;
        }
        // First up to the end; then from the beginning up to where it started.
        let tope = |vuelta: bool| (vuelta && inicio != (0, 0, 0)).then_some(inicio);
        let mut r = self.siguiente_para_panel(desde, tope(vuelta));
        let mut dio_vuelta = false;
        if matches!(r, Ok(None)) && !vuelta && inicio != (0, 0, 0) {
            dio_vuelta = true;
            r = self.siguiente_para_panel((0, 0, 0), tope(true));
        }
        let (palabra, mensaje) = match r {
            Ok(Some((donde, w, idioma))) => {
                let donde = self.elegir_palabra(donde);
                (Some(Palabra { pestana: id, donde, palabra: w, idioma, sug: None }), None)
            }
            Ok(None) => (None, Some(TERMINADO)),
            Err(()) => (None, Some(CARGANDO)),
        };
        if let Some(p) = &mut self.orto.panel {
            p.mensaje = mensaje;
            p.vuelta |= dio_vuelta;
            if dio_vuelta {
                p.desde = (0, 0, 0);
            }
        }
        self.orto.palabra = palabra;
        self.orto.en_menu = None;
        self.sugerir();
    }
    /// Shows the word in the document, chosen; returns it with what was learnt on the way.
    fn elegir_palabra(&mut self, donde: Donde) -> Donde {
        if let Donde::Word { pag, errata } = &donde {
            if let Some(v) = self.vista_word() {
                v.elegir_errata(*pag, errata);
            }
            return donde;
        }
        self.elegir_otra(donde)
    }
    /// The word of the panel is still what is chosen in the document.
    fn palabra_elegida(&mut self) -> bool {
        let Some(p) = &self.orto.palabra else { return false };
        let donde = p.donde.clone();
        match (&donde, self.pestanas.get(self.actual).map(|p| &p.vista)) {
            (Donde::Word { pag, errata }, Some(Vista::Word(v))) => v.errata_elegida(*pag, errata),
            _ => self.elegida_otra(&donde),
        }
    }
    /// After typing a space or a punctuation mark: autocorrection (see `autocorreccion`).
    pub(super) fn autocorregir(&mut self, escrito: &str) {
        self.autocorregir_word(escrito, false);
        self.completar_word(escrito);
    }
    pub(super) fn orto_panel_cerrado(&self) -> bool {
        self.orto.panel.is_none()
    }
    /// Keys while the panel is open. Returns whether they were its own.
    pub(super) fn tecla_orto(&mut self, k: Tecla) -> bool {
        if self.orto.panel.is_none() {
            return false;
        }
        // If focus went back to the document (another cursor), the keys are its own; Esc still closes.
        let en_panel = self.palabra_elegida();
        if k == Tecla::F7 && !en_panel {
            // Starts again from wherever the cursor is now.
            self.abrir_panel();
            return true;
        }
        if !en_panel && k != Tecla::Esc {
            return false;
        }
        let Some(p) = &mut self.orto.panel else { return false };
        let n = self.orto.palabra.as_ref().and_then(|p| p.sug.as_ref()).map_or(0, Vec::len);
        match k {
            Tecla::Esc => self.orto.panel = None,
            Tecla::Aba if n > 0 => p.elegida = (p.elegida + 1) % n,
            Tecla::Arr if n > 0 => p.elegida = (p.elegida + n - 1) % n,
            Tecla::Intro => {
                let i = p.elegida as u8;
                if n > 0 {
                    self.orden_orto(Oo::Cambiar(i));
                } else {
                    self.orden_orto(Oo::Ignorar);
                }
            }
            Tecla::F7 => {
                self.orden_orto(Oo::Ignorar);
            }
            _ => return false,
        }
        true
    }
    pub(super) fn pintar_orto(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        if !self.orto_revisable() {
            return;
        }
        let Some(p) = &self.orto.panel else { return };
        let (elegida, mensaje) = (p.elegida, p.mensaje);
        let pal = self.orto.palabra.as_ref().map(|p| (p.palabra.clone(), p.idioma.clone(), p.sug.clone()));
        let c = self.contenido;
        let n = pal.as_ref().and_then(|p| p.2.as_ref()).map_or(1, |s| s.len().max(1));
        let alto = if pal.is_some() { 170. + n as f32 * 24. } else { 96. };
        let (x, y) = ((c[0] + c[2] - ANCHO - 12.).max(c[0] + 2.), c[1] + 10.);
        // What lands on the panel does not reach the document.
        self.zonas.push(([x, y, ANCHO, alto], Accion::Orto(Oo::Nada)));
        o.push(Orden::Velo { x: x + 2., y: y + 3., w: ANCHO, h: alto, color: 0, alfa: 0.18 });
        o.push(Orden::Rect { x, y, w: ANCHO, h: alto, color: t.barra });
        o.extend(dibujo::marco(x, y, ANCHO, alto, 1., t.linea));
        let titulo = match &pal {
            Some((_, i, _)) => trf!("Ortografía: {}", nombre_idioma(i)),
            None => "Ortografía".into(),
        };
        self.recortado(o, &titulo, x + 12., y + 18., ANCHO - 50., TAM, t.texto);
        let q = [x + ANCHO - 28., y + 6., 22., 22.];
        if dentro(q, self.raton.0, self.raton.1) {
            o.push(Orden::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.linea });
        }
        Self::aspa(o, q[0] + 11., q[1] + 11., 4., t.tenue);
        self.zonas.push((q, Accion::Orto(Oo::Cerrar)));
        let Some((w, _, sug)) = pal else {
            self.rotulo(o, mensaje.unwrap_or(TERMINADO), x + 12., y + 50., TAM, t.tenue, false);
            self.boton(o, "Cerrar", x + ANCHO - 80., y + 62., 28., Accion::Orto(Oo::Cerrar), t);
            return;
        };
        self.rotulo(o, "No está en el diccionario:", x + 12., y + 44., 13., t.tenue, false);
        self.recortado(o, &format!("«{w}»"), x + 12., y + 64., ANCHO - 24., TAM + 1., ROJO_TEXTO);
        self.rotulo(o, "Sugerencias:", x + 12., y + 88., 13., t.tenue, false);
        let mut yy = y + 98.;
        match &sug {
            None => {
                self.rotulo(o, "Buscando…", x + 18., yy + 12., TAM, t.tenue, false);
                yy += 24.;
            }
            Some(s) if s.is_empty() => {
                self.rotulo(o, "(Sin sugerencias)", x + 18., yy + 12., TAM, t.tenue, false);
                yy += 24.;
            }
            Some(s) => {
                for (i, s) in s.iter().enumerate() {
                    let f = [x + 8., yy, ANCHO - 16., 24.];
                    if i == elegida {
                        o.push(Orden::Rect { x: f[0], y: f[1], w: f[2], h: f[3], color: t.cabecera_activa });
                    } else if dentro(f, self.raton.0, self.raton.1) {
                        o.push(Orden::Rect { x: f[0], y: f[1], w: f[2], h: f[3], color: t.encima });
                    }
                    self.recortado_crudo(o, s, x + 18., yy + 12., ANCHO - 36., TAM, t.texto);
                    self.zonas.push((f, Accion::Orto(Oo::Elegir(i as u8))));
                    yy += 24.;
                }
            }
        }
        let yb = yy + 6.;
        let hay = sug.as_ref().is_some_and(|s| !s.is_empty());
        let mut bx = x + 8.;
        if hay {
            bx += self.boton(o, "Cambiar", bx, yb, 28., Accion::Orto(Oo::Cambiar(elegida as u8)), t) + 2.;
        }
        bx += self.boton(o, "Ignorar", bx, yb, 28., Accion::Orto(Oo::Ignorar), t) + 2.;
        self.boton(o, "Ignorar todo", bx, yb, 28., Accion::Orto(Oo::IgnorarTodo), t);
        self.boton(o, "Añadir al diccionario", x + 8., yb + 30., 28., Accion::Orto(Oo::Anadir), t);
        let w = self.ancho("Cerrar", TAM, false) + 20.;
        self.boton(o, "Cerrar", x + ANCHO - w - 8., yb + 30., 28., Accion::Orto(Oo::Cerrar), t);
    }
    /// For screenshots: dictionaries or suggestions are on their way.
    pub fn revisando(&self) -> bool {
        self.rev().cargando()
    }
    /// For measuring: how long each dictionary took.
    pub fn informe_ortografia(&self) -> Option<String> {
        use crate::vista_word::ortografia::GASTO;
        use std::sync::atomic::Ordering::Relaxed;
        let r = self.rev();
        let mut v: Vec<String> = r.cargas.iter().map(|(c, t)| format!("{c} cargado en {t:.1?}")).collect();
        let (ns, n) = (GASTO[0].load(Relaxed), GASTO[1].load(Relaxed));
        if n > 0 {
            v.push(format!("{n} páginas mostradas, {:.1?} mirándolas en total", Duration::from_nanos(ns)));
        }
        (!v.is_empty()).then(|| v.join(", "))
    }
}

/// Order of a place in the document, for the F7 panel: page, text and byte in Writer;
/// sheet, cell and byte in Calc; slide, text (or the notes, after it) and byte in Impress.
fn clave(d: &Donde) -> (usize, usize, usize) {
    match d {
        Donde::Word { pag, errata } | Donde::Diapo { i: pag, errata, .. } => (*pag, errata.a.0, errata.a.1),
        Donde::Celda { hoja, f, c, a, .. } => (*hoja, (*f as usize) << 16 | *c as usize, *a),
        Donde::Notas { i, a, .. } => (*i, NOTAS, *a),
        Donde::Campo { a, .. } => (0, 0, *a),
    }
}
/// The notes come after every text of their slide.
const NOTAS: usize = 1 << 40;

const CARGANDO: &str = "Cargando el diccionario…";
const TERMINADO: &str = "No quedan palabras por revisar.";
const ROJO_TEXTO: u32 = 0xC42B1C;

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::Banco;
    use super::*;

    fn banco() -> Banco {
        let mut b = Banco::nuevo();
        b.app.orto.rev.lock().unwrap().con_diccionario("es-ES", crate::vista_word::ortografia::pruebas::diccionario());
        b.app.hacer(Accion::NuevoWord);
        b
    }
    fn vw(b: &mut Banco) -> &mut VistaWord {
        match b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) => v,
            _ => panic!("no es un documento"),
        }
    }
    fn teclea(b: &mut Banco, s: &str) {
        for c in s.chars() {
            b.app.tecla(Tecla::Letra(c), Mods::default(), Some(&c.to_string()));
        }
        b.pintar();
    }
    /// Right click and, if the suggestions did not arrive in time (busy machine), wait for them.
    fn derecho(b: &mut Banco, x: f32, y: f32) {
        b.app.pulsar_derecho(x, y);
        esperar_sug(b);
    }
    fn esperar_sug(b: &mut Banco) {
        while b.app.orto.palabra.as_ref().is_some_and(|p| p.sug.is_none()) {
            b.esperar_evento();
        }
    }
    fn texto(b: &mut Banco) -> String {
        b.app.hacer(Accion::Todo);
        let s = vw(b).copiar();
        vw(b).al_principio();
        s
    }

    #[test]
    fn menu_de_la_palabra_cambia_y_deshace() {
        let mut b = banco();
        teclea(&mut b, "hola camion mundo casaa");
        // The last one is still being typed, but it already counts as unknown.
        assert_eq!(vw(&mut b).marcadas(), ["camion", "casaa"]);
        let (x, y) = vw(&mut b).punto_errata(0).unwrap();
        derecho(&mut b, x, y);
        let Some(barra::Menu { que: barra::Lista::Opciones(v), .. }) = &b.app.menu else { panic!("sin menú") };
        assert_eq!(v[0].texto, "camión");
        assert!(v.iter().any(|o| o.texto == "Ignorar todo") && v.iter().any(|o| o.texto == "Añadir al diccionario"));
        b.accion(Accion::Orto(Oo::Cambiar(0)));
        assert_eq!(texto(&mut b), "hola camión mundo casaa");
        assert_eq!(vw(&mut b).marcadas(), ["casaa"]);
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(texto(&mut b), "hola camion mundo casaa");
        // Outside a marked word the usual menu appears.
        b.pintar();
        let c = b.app.contenido;
        b.app.pulsar_derecho(c[0] + 5., c[1] + c[3] - 5.);
        let Some(barra::Menu { que: barra::Lista::Opciones(v), .. }) = &b.app.menu else { panic!("sin menú") };
        assert_eq!(v[0].texto, "Cortar");
    }

    #[test]
    fn sugerencias_que_llegan_tarde() {
        let mut b = banco();
        teclea(&mut b, "hola camion ");
        let (x, y) = vw(&mut b).punto_errata(0).unwrap();
        derecho(&mut b, x, y);
        // As if they had not arrived in time: the menu says so and is rebuilt when they arrive.
        b.app.orto.palabra.as_mut().unwrap().sug = None;
        let (mx, my) = b.app.orto.en_menu.unwrap();
        b.app.abrir_menu(mx, my, b.app.opciones_palabra());
        let primera = |b: &Banco| match &b.app.menu {
            Some(barra::Menu { que: barra::Lista::Opciones(v), .. }) => v[0].texto.clone(),
            _ => String::new(),
        };
        assert_eq!(primera(&b), "Buscando sugerencias…");
        // They are already in the checker's memory: they arrive with the notification.
        b.app.ortografia_lista();
        assert_eq!(primera(&b), "camión");
        // If the menu was already closed, it does not open again.
        b.app.menu = None;
        b.app.orto.palabra.as_mut().unwrap().sug = None;
        b.app.ortografia_lista();
        assert!(b.app.menu.is_none());
    }

    #[test]
    fn ignorar_anadir_y_apagar() {
        let mut b = banco();
        teclea(&mut b, "xyzzy qwerty hola ");
        assert_eq!(vw(&mut b).marcadas(), ["xyzzy", "qwerty"]);
        let (x, y) = vw(&mut b).punto_errata(0).unwrap();
        derecho(&mut b, x, y);
        b.accion(Accion::Orto(Oo::IgnorarTodo));
        assert_eq!(vw(&mut b).marcadas(), ["qwerty"]);
        let (x, y) = vw(&mut b).punto_errata(0).unwrap();
        derecho(&mut b, x, y);
        b.accion(Accion::Orto(Oo::Anadir));
        assert!(vw(&mut b).marcadas().is_empty());
        let r = crate::vista_word::ortografia::pruebas::ruta_de_pruebas();
        assert!(std::fs::read_to_string(&r).unwrap().lines().any(|l| l == "qwerty"));
        let _ = std::fs::remove_dir_all(r.parent().unwrap());
        // Turning checking off removes the marks; the Tools menu says so.
        teclea(&mut b, "zzzq ");
        assert_eq!(vw(&mut b).marcadas(), ["zzzq"]);
        b.accion(Accion::Orto(Oo::Herramientas));
        b.accion(Accion::Orto(Oo::Activar));
        assert!(vw(&mut b).marcadas().is_empty());
        b.accion(Accion::Orto(Oo::Herramientas));
        let Some(barra::Menu { que: barra::Lista::Opciones(v), .. }) = &b.app.menu else { panic!("sin menú") };
        assert!(v.iter().any(|o| o.texto.ends_with("Revisar al escribir") && !o.texto.starts_with('✓')));
    }

    #[test]
    fn idioma_del_documento() {
        let mut b = banco();
        teclea(&mut b, "camion ");
        assert_eq!(vw(&mut b).marcadas(), ["camion"]);
        // With a language that has no dictionary nothing is marked.
        vw(&mut b).erratas.idioma = Some("qq-QQ".into());
        vw(&mut b).erratas.olvidar();
        assert!(vw(&mut b).marcadas().is_empty());
        b.app.orden_orto(Oo::Idioma(0));
        assert_eq!(vw(&mut b).marcadas(), ["camion"]);
        assert_eq!(nombre_idioma("es_ES"), "Español (España)");
        assert_eq!(nombre_idioma("ca-ES-valencia"), "Catalán (España)");
        assert_eq!(nombre_idioma("xx_YY"), "xx_YY");
    }

    #[test]
    fn autocorreccion_minima() {
        let mut b = banco();
        b.app.orden_orto(Oo::Autocorreccion);
        teclea(&mut b, "HOla mundo. que tal etc. y PCs ¿qué? ve a www.ejemplo.com. vale ");
        assert_eq!(texto(&mut b), "Hola mundo. Que tal etc. y PCs ¿qué? Ve a www.ejemplo.com. Vale ");
        // Undone separately from what was typed.
        let mut b = banco();
        b.app.orden_orto(Oo::Autocorreccion);
        teclea(&mut b, "HOla ");
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(texto(&mut b), "HOla ");
        let mut b = banco();
        teclea(&mut b, "HOla. que ");
        assert_eq!(texto(&mut b), "HOla. que ");
    }

    #[test]
    fn panel_de_f7() {
        let mut b = banco();
        teclea(&mut b, "uno camion dos casaa uno");
        vw(&mut b).al_principio();
        b.tecla(Tecla::F7, false);
        esperar_sug(&mut b);
        assert_eq!(b.app.orto.palabra.as_ref().map(|p| p.palabra.as_str()), Some("camion"));
        // The selection in the document is the word.
        assert_eq!(vw(&mut b).copiar(), "camion");
        b.tecla(Tecla::Intro, false);
        esperar_sug(&mut b);
        assert_eq!(b.app.orto.palabra.as_ref().map(|p| p.palabra.as_str()), Some("casaa"));
        b.accion(Accion::Orto(Oo::Ignorar));
        assert_eq!(b.app.orto.panel.as_ref().and_then(|p| p.mensaje), Some(TERMINADO));
        assert_eq!(texto(&mut b), "uno camión dos casaa uno");
        // Ignore once does not remove it from the document.
        assert_eq!(vw(&mut b).marcadas(), ["casaa"]);
        // With the cursor somewhere else, Enter belongs to the document.
        b.tecla(Tecla::F7, false);
        esperar_sug(&mut b);
        assert_eq!(b.app.orto.palabra.as_ref().map(|p| p.palabra.as_str()), Some("casaa"));
        vw(&mut b).al_principio();
        b.tecla(Tecla::Intro, false);
        assert_eq!(texto(&mut b), "\nuno camión dos casaa uno");
        b.tecla(Tecla::Esc, false);
        assert!(b.app.orto.panel.is_none());
    }
}
