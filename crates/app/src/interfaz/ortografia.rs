//! Ortografía en Folio: menú de una palabra subrayada, menú Herramientas y revisión con F7.
use super::*;
use crate::vista_word::ortografia::{Compartido, Errata, Revisor};
use std::time::Duration;

const MAX_SUG: usize = 5;
/// Lo más que se esperan las sugerencias antes de abrir el menú sin ellas.
const ESPERA: Duration = Duration::from_millis(30);
const ANCHO: f32 = 300.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Oo {
    /// Sustituir por la sugerencia tal.
    Cambiar(u8),
    IgnorarTodo,
    Anadir,
    Herramientas,
    Activar,
    MenuIdioma,
    /// 0: el de cada texto; si no, uno de los diccionarios instalados.
    Idioma(u8),
    /// Abre el panel de F7.
    Revisar,
    /// Esta vez, en el panel.
    Ignorar,
    Elegir(u8),
    Cerrar,
    Autocorreccion,
    Nada,
}

/// Palabra del menú o del panel.
struct Palabra {
    pestana: u64,
    pag: usize,
    errata: Errata,
    /// Sin calcular todavía.
    sug: Option<Vec<String>>,
}
struct Panel {
    /// Por dónde va, dónde empezó, y si ya dio la vuelta al documento.
    desde: (usize, usize, usize),
    inicio: (usize, usize, usize),
    vuelta: bool,
    elegida: usize,
    mensaje: Option<&'static str>,
}

pub(super) struct Ortografia {
    pub rev: Compartido,
    palabra: Option<Palabra>,
    /// Posición del menú de la palabra.
    en_menu: Option<(f32, f32)>,
    panel: Option<Panel>,
    pub autocorreccion: bool,
    idiomas: Vec<String>,
}

impl Ortografia {
    pub fn nueva(emisor: Emisor) -> Ortografia {
        let (revisar, auto) = leer_ajustes();
        let rev = Revisor::compartido(Some(emisor));
        if let Ok(mut r) = rev.lock() {
            r.activa = revisar;
        }
        Ortografia { rev, palabra: None, en_menu: None, panel: None, autocorreccion: auto, idiomas: vec![] }
    }
}

/// `$XDG_CONFIG_HOME/rustyoffice/ortografia`, junto al tema. En las pruebas, ninguno.
fn ajustes() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    ::ortografia::Personal::ruta_por_defecto().map(|p| p.with_file_name("ortografia"))
}
/// Revisar al escribir y autocorrección; las dos encendidas salvo que se apagaran.
/// En las pruebas de otras partes la autocorrección no está, para que lo tecleado quede tal cual.
fn leer_ajustes() -> (bool, bool) {
    let t = ajustes().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    (!t.lines().any(|l| l.trim() == "revisar=no"), !cfg!(test) && !t.lines().any(|l| l.trim() == "autocorreccion=no"))
}
fn guardar_ajustes(revisar: bool, auto: bool) {
    if let Some(p) = ajustes() {
        let _ = p.parent().map(std::fs::create_dir_all);
        let si = |b: bool| if b { "si" } else { "no" };
        let _ = std::fs::write(p, format!("revisar={}\nautocorreccion={}\n", si(revisar), si(auto)));
    }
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
        // Un pánico con el revisor tomado no debe dejarlo inservible.
        self.orto.rev.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn vista_word(&mut self) -> Option<&mut VistaWord> {
        match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) if v.laminas.is_none() => Some(v),
            _ => None,
        }
    }
    /// Antes de dibujar: el documento a la vista usa el revisor de la aplicación.
    pub(super) fn enganchar_ortografia(&mut self) {
        let r = self.orto.rev.clone();
        if let Some(v) = self.vista_word() {
            v.erratas.rev.get_or_insert(r);
        }
    }
    /// Ha terminado algo en otro hilo: diccionarios o sugerencias.
    pub(super) fn ortografia_lista(&mut self) {
        self.rev().recoger();
        let Some(p) = &self.orto.palabra else { return };
        if p.sug.is_some() {
            return;
        }
        let s = self.rev().sugerencias_ya(&p.errata.idioma, &p.errata.palabra);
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
        if self.orto.panel.as_ref().is_some_and(|p| p.mensaje == Some(CARGANDO)) {
            self.buscar_en_panel();
        }
    }
    /// Sugerencias al momento si salen pronto; si no, llegan luego por `ortografia_lista`.
    fn sugerir(&mut self) {
        let Some(p) = &self.orto.palabra else { return };
        let (idioma, w) = (p.errata.idioma.clone(), p.errata.palabra.clone());
        let ya = self.rev().sugerencias_ya(&idioma, &w);
        let s = ya.or_else(|| {
            let rx = self.rev().pedir_sugerencias(&idioma, &w, MAX_SUG)?;
            rx.recv_timeout(ESPERA).ok()
        });
        if let Some(p) = &mut self.orto.palabra {
            p.sug = s;
        }
    }
    /// Clic derecho sobre una palabra subrayada: su menú. Devuelve si lo era.
    pub(super) fn menu_palabra(&mut self, x: f32, y: f32) -> bool {
        let id = self.pestanas.get(self.actual).map(|p| p.id);
        let Some(v) = self.vista_word() else { return false };
        if v.errata_en(x, y).is_none() {
            return false;
        }
        v.pulsar(x, y, false, 1);
        // Puede recomponer las páginas: la palabra se busca otra vez.
        let _ = self.preparar_word();
        let Some((pag, errata)) = self.vista_word().and_then(|v| v.errata_en(x, y)) else { return false };
        self.orto.palabra = Some(Palabra { pestana: id.unwrap_or(0), pag, errata, sug: None });
        self.sugerir();
        self.orto.en_menu = Some((x, y));
        self.abrir_menu(x, y, self.opciones_palabra());
        true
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
    /// La palabra elegida, si sigue siendo de la pestaña que se ve.
    fn palabra_aqui(&self) -> Option<&Palabra> {
        let id = self.pestanas.get(self.actual)?.id;
        self.orto.palabra.as_ref().filter(|p| p.pestana == id)
    }
    fn opciones_herramientas(&self) -> Vec<barra::Opcion> {
        let (activa, auto) = (self.rev().activa, self.orto.autocorreccion);
        let marca = |si: bool, s: &str| format!("{}{s}", if si { "✓ " } else { "     " });
        let mut v = vec![];
        // Spell checking and mail merge are for texts only; preferences are for everything.
        if matches!(self.vista(), Some(Vista::Word(w)) if w.laminas.is_none()) {
            v = vec![
                op(marca(false, "Ortografía…"), "F7", Accion::Orto(Oo::Revisar)),
                op(marca(activa, "Revisar al escribir"), "", Accion::Orto(Oo::Activar)),
                op(marca(false, "Idioma del documento…"), "", Accion::Orto(Oo::MenuIdioma)),
                raya(),
                op(marca(auto, "Autocorrección al escribir"), "", Accion::Orto(Oo::Autocorreccion)),
            ];
        }
        v.extend(self.opciones_correspondencia(&marca));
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
        guardar_ajustes(revisar, auto);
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
                let activa = {
                    let mut r = self.rev();
                    if o == Oo::Activar {
                        r.activa = !r.activa;
                        r.version += 1;
                    }
                    r.activa
                };
                if o == Oo::Autocorreccion {
                    self.orto.autocorreccion = !self.orto.autocorreccion;
                }
                guardar_ajustes(activa, self.orto.autocorreccion);
            }
            Oo::MenuIdioma => {
                self.orto.idiomas = ::ortografia::disponibles();
                let actual = self.vista_word().map(|v| v.erratas.idioma.clone()).unwrap_or_default();
                let marca = |si: bool, s: String| format!("{}{s}", if si { "✓ " } else { "     " });
                let mut v = vec![op(marca(actual.is_none(), "El de cada texto".into()), "", Accion::Orto(Oo::Idioma(0)))];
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
                if let Some(v) = self.vista_word() {
                    v.erratas.idioma = elegido;
                    v.erratas.olvidar();
                }
            }
            Oo::Cambiar(i) => {
                let Some(p) = self.palabra_aqui() else { return None };
                let (pag, e) = (p.pag, p.errata.clone());
                let Some(nueva) = p.sug.as_ref().and_then(|s| s.get(i as usize)).cloned() else { return None };
                self.orto.palabra = None;
                let r = self.preparar_word();
                let f = &mut self.fuentes;
                let r = match self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
                    Some(Vista::Word(v)) => r.and_then(|_| v.cambiar_errata(f, pag, &e, &nueva)),
                    _ => Ok(()),
                };
                if let Err(e) = r {
                    self.anotar(e);
                }
                if self.orto.panel.is_some() {
                    if let Some(c) = self.vista_word().and_then(|v| v.donde_cursor()) {
                        self.mover_panel(c);
                    }
                }
            }
            Oo::IgnorarTodo | Oo::Anadir | Oo::Ignorar => {
                let Some(p) = self.palabra_aqui() else { return None };
                let e = p.errata.clone();
                let pag = p.pag;
                match o {
                    Oo::IgnorarTodo => self.rev().ignorar(&e.palabra),
                    Oo::Anadir => {
                        let r = self.rev().anadir(&e.palabra);
                        if let Err(x) = r {
                            self.anotar(x);
                        }
                    }
                    _ => {}
                }
                self.orto.palabra = None;
                if self.orto.panel.is_some() {
                    self.mover_panel(if o == Oo::Ignorar { (pag, e.b.0, e.b.1) } else { (pag, e.a.0, e.a.1) });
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

    // ---------- Panel de F7 ----------

    fn abrir_panel(&mut self) {
        if self.vista_word().is_none() {
            return;
        }
        let _ = self.preparar_word();
        self.enganchar_ortografia();
        // Pedir la revisión la enciende.
        {
            let mut r = self.rev();
            if !r.activa {
                r.activa = true;
                r.version += 1;
            }
        }
        let inicio = self.vista_word().and_then(|v| v.donde_cursor()).unwrap_or_default();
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
    /// Busca la siguiente palabra desconocida y la elige en el documento.
    fn buscar_en_panel(&mut self) {
        let id = self.pestanas.get(self.actual).map_or(0, |p| p.id);
        let Some(p) = &self.orto.panel else { return };
        let (desde, inicio, vuelta) = (p.desde, p.inicio, p.vuelta);
        let Some(v) = self.vista_word() else {
            self.orto.panel = None;
            return;
        };
        // Primero hasta el final; luego desde el principio hasta donde se empezó.
        let tope = |vuelta: bool| (vuelta && inicio != (0, 0, 0)).then_some(inicio);
        let mut r = v.siguiente_errata(desde, tope(vuelta));
        let mut dio_vuelta = false;
        if matches!(r, Ok(None)) && !vuelta && inicio != (0, 0, 0) {
            dio_vuelta = true;
            r = v.siguiente_errata((0, 0, 0), tope(true));
        }
        let (palabra, mensaje) = match r {
            Ok(Some((pag, e))) => {
                v.elegir_errata(pag, &e);
                (Some(Palabra { pestana: id, pag, errata: e, sug: None }), None)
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
    /// Tras escribir un espacio o un signo: dos mayúsculas iniciales y principio de frase.
    pub(super) fn autocorregir(&mut self, escrito: &str) {
        let cierra = escrito.chars().last().is_some_and(|c| c.is_whitespace() || ",.;:!?)»\"".contains(c));
        if !self.orto.autocorreccion || !cierra {
            return;
        }
        let f = &mut self.fuentes;
        if let Some(Vista::Word(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            let _ = v.autocorregir(f);
        }
    }
    pub(super) fn orto_panel_cerrado(&self) -> bool {
        self.orto.panel.is_none()
    }
    /// Teclas con el panel abierto. Devuelve si eran suyas.
    pub(super) fn tecla_orto(&mut self, k: Tecla) -> bool {
        if self.orto.panel.is_none() {
            return false;
        }
        // Si se ha vuelto al documento (otro cursor), las teclas son suyas; Esc cierra igual.
        let en_panel = match (&self.orto.palabra, self.pestanas.get(self.actual).map(|p| &p.vista)) {
            (Some(p), Some(Vista::Word(v))) => v.errata_elegida(p.pag, &p.errata),
            _ => false,
        };
        if k == Tecla::F7 && !en_panel {
            // Empieza otra vez desde donde esté ahora el cursor.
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
        if self.vista_word().is_none() {
            return;
        }
        let Some(p) = &self.orto.panel else { return };
        let (elegida, mensaje) = (p.elegida, p.mensaje);
        let pal = self.orto.palabra.as_ref().map(|p| (p.errata.palabra.clone(), p.errata.idioma.clone(), p.sug.clone()));
        let c = self.contenido;
        let n = pal.as_ref().and_then(|p| p.2.as_ref()).map_or(1, |s| s.len().max(1));
        let alto = if pal.is_some() { 170. + n as f32 * 24. } else { 96. };
        let (x, y) = ((c[0] + c[2] - ANCHO - 12.).max(c[0] + 2.), c[1] + 10.);
        // Lo que cae en el panel no llega al documento.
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
    /// Para las capturas: hay diccionarios o sugerencias en camino.
    pub fn revisando(&self) -> bool {
        self.rev().cargando()
    }
    /// Para medir: lo que tardó cada diccionario.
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
    /// Clic derecho y, si las sugerencias no llegaron a tiempo (máquina cargada), se esperan.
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
        // La última se está escribiendo, pero ya cuenta como desconocida.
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
        // Fuera de una palabra marcada sale el menú de siempre.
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
        // Como si no hubieran llegado a tiempo: el menú lo dice y se rehace al llegar.
        b.app.orto.palabra.as_mut().unwrap().sug = None;
        let (mx, my) = b.app.orto.en_menu.unwrap();
        b.app.abrir_menu(mx, my, b.app.opciones_palabra());
        let primera = |b: &Banco| match &b.app.menu {
            Some(barra::Menu { que: barra::Lista::Opciones(v), .. }) => v[0].texto.clone(),
            _ => String::new(),
        };
        assert_eq!(primera(&b), "Buscando sugerencias…");
        // Ya están en la memoria del revisor: llegan con el aviso.
        b.app.ortografia_lista();
        assert_eq!(primera(&b), "camión");
        // Si el menú ya se cerró, no se vuelve a abrir.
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
        // Apagar la revisión quita las marcas; el menú Herramientas lo dice.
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
        // Con un idioma sin diccionario no se marca nada.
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
        // Se deshace aparte de lo escrito.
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
        assert_eq!(b.app.orto.palabra.as_ref().map(|p| p.errata.palabra.as_str()), Some("camion"));
        // Lo elegido en el documento es la palabra.
        assert_eq!(vw(&mut b).copiar(), "camion");
        b.tecla(Tecla::Intro, false);
        esperar_sug(&mut b);
        assert_eq!(b.app.orto.palabra.as_ref().map(|p| p.errata.palabra.as_str()), Some("casaa"));
        b.accion(Accion::Orto(Oo::Ignorar));
        assert_eq!(b.app.orto.panel.as_ref().and_then(|p| p.mensaje), Some(TERMINADO));
        assert_eq!(texto(&mut b), "uno camión dos casaa uno");
        // Ignorar una vez no la quita del documento.
        assert_eq!(vw(&mut b).marcadas(), ["casaa"]);
        // Con el cursor en otro sitio, Intro es del documento.
        b.tecla(Tecla::F7, false);
        esperar_sug(&mut b);
        assert_eq!(b.app.orto.palabra.as_ref().map(|p| p.errata.palabra.as_str()), Some("casaa"));
        vw(&mut b).al_principio();
        b.tecla(Tecla::Intro, false);
        assert_eq!(texto(&mut b), "\nuno camión dos casaa uno");
        b.tecla(Tecla::Esc, false);
        assert!(b.app.orto.panel.is_none());
    }
}
