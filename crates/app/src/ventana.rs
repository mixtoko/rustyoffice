//! Connects the application with the window, the keyboard and the clipboard.
use crate::interfaz::{App, Cursor, Emisor, Evento, Mods, Orden2, Tecla};
use crate::lanzador::Lanzador;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, UserAttentionType, Window, WindowId};
use crate::componente::Componente;

type Superficie = softbuffer::Surface<Rc<Window>, Rc<Window>>;
mod x11;

/// What the window shows: a component with its tabs, or the launcher.
pub trait Pantalla {
    /// Wayland app_id and WM_CLASS: the desktop groups windows by it.
    fn id(&self) -> &'static str;
    /// Initial and minimum size, in logical pixels.
    fn tamano(&self) -> ((f64, f64), (f64, f64));
    fn pintar(&mut self, px: &mut [u32], w: usize, h: usize, e: f32);
    fn incompleto(&self) -> bool;
    fn titulo(&self) -> String;
    /// For `OFICINA_MEDIR`: `None` while there is nothing to see; then, whether everything is ready.
    fn medida(&self) -> Option<bool>;
    fn evento(&mut self, e: Evento) -> Option<Orden2>;
    fn comprobar(&mut self);
    fn mover(&mut self, x: f32, y: f32) -> (bool, Cursor);
    fn pulsar(&mut self, x: f32, y: f32, m: Mods, veces: u32) -> Option<Orden2>;
    fn soltar(&mut self, x: f32, y: f32) -> Option<Orden2>;
    fn pulsar_medio(&mut self, x: f32, y: f32);
    fn pulsar_derecho(&mut self, x: f32, y: f32);
    fn rueda(&mut self, dx: f64, dy: f64, m: Mods);
    fn tecla(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2>;
    fn pegar(&mut self, s: &str);
    fn coma_decimal(&self) -> bool;
    fn salir(&mut self) -> Option<Orden2>;
    /// On exit: drops the documents before closing the connection.
    fn vaciar(&mut self);
    /// The token requested with `Orden2::Testigo` is here (or cannot be had).
    fn con_testigo(&mut self) -> Option<Orden2> {
        None
    }
    /// A named command from `--guion` (`o:plantillas`…).
    fn orden(&mut self, _: &str) -> Option<Orden2> {
        None
    }
    /// Whether pasting here would use the clipboard's HTML.
    fn quiere_html(&self) -> bool {
        false
    }
    /// Pastes with the clipboard's HTML, when there is any.
    fn pegar_con(&mut self, s: &str, _html: Option<String>) {
        self.pegar(s)
    }
    /// HTML of what was just copied, to offer it next to the text.
    fn tomar_html(&mut self) -> Option<String> {
        None
    }
    /// The slide show got (or lost) its own window on another screen.
    fn pase_aparte(&mut self, _si: bool) {}
    fn pintar_aparte(&mut self, _px: &mut [u32], _w: usize, _h: usize, _e: f32) {}
    fn incompleto_aparte(&self) -> bool {
        false
    }
    fn mover_aparte(&mut self, _x: f32, _y: f32) -> bool {
        false
    }
    fn pulsar_aparte(&mut self, _x: f32, _y: f32, _derecho: bool) -> Option<Orden2> {
        None
    }
    fn rueda_aparte(&mut self, _dy: f64) {}
    fn terminar_pase(&mut self) -> Option<Orden2> {
        None
    }
    /// Hide the pointer over the slide show.
    fn cursor_oculto(&self) -> bool {
        false
    }
    /// When to wake up by itself (the presenter clock, hiding the pointer); `None` is never.
    fn proximo_tic(&self) -> Option<Instant> {
        None
    }
    /// The show and the console are to swap screens.
    fn tomar_cambio(&mut self) -> bool {
        false
    }
    /// PRIMARY selection and pasted images (X11), see `interfaz/clipboard.rs`.
    fn has_text_selection(&mut self) -> bool {
        false
    }
    fn primary_text(&mut self) -> Option<String> {
        None
    }
    fn place_for_primary_paste(&mut self, _x: f32, _y: f32) -> bool {
        false
    }
    fn paste_image(&mut self, _png: Vec<u8>) {}
}

impl Pantalla for App {
    fn id(&self) -> &'static str {
        self.suite.componente.id()
    }
    fn tamano(&self) -> ((f64, f64), (f64, f64)) {
        ((1180., 800.), (420., 300.))
    }
    fn orden(&mut self, s: &str) -> Option<Orden2> {
        if let Some(r) = self.orden_proyector(s) {
            return r;
        }
        self.orden_comun(s).or_else(|| self.orden_calc(s))
    }
    fn pintar(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        App::pintar(self, px, w, h, e)
    }
    fn incompleto(&self) -> bool {
        App::incompleto(self)
    }
    fn titulo(&self) -> String {
        App::titulo(self)
    }
    fn medida(&self) -> Option<bool> {
        let cargando = matches!(self.pestanas.first().map(|p| &p.vista), Some(crate::interfaz::Vista::Cargando));
        (!cargando).then(|| !self.leyendo())
    }
    fn evento(&mut self, e: Evento) -> Option<Orden2> {
        App::evento(self, e)
    }
    fn comprobar(&mut self) {
        App::comprobar(self)
    }
    fn mover(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        App::mover(self, x, y)
    }
    fn pulsar(&mut self, x: f32, y: f32, m: Mods, veces: u32) -> Option<Orden2> {
        App::pulsar(self, x, y, m, veces)
    }
    fn soltar(&mut self, x: f32, y: f32) -> Option<Orden2> {
        App::soltar(self, x, y)
    }
    fn pulsar_medio(&mut self, x: f32, y: f32) {
        App::pulsar_medio(self, x, y)
    }
    fn pulsar_derecho(&mut self, x: f32, y: f32) {
        App::pulsar_derecho(self, x, y)
    }
    fn rueda(&mut self, dx: f64, dy: f64, m: Mods) {
        App::rueda(self, dx, dy, m)
    }
    fn tecla(&mut self, k: Tecla, m: Mods, texto: Option<&str>) -> Option<Orden2> {
        App::tecla(self, k, m, texto)
    }
    fn pegar(&mut self, s: &str) {
        App::pegar(self, s)
    }
    fn quiere_html(&self) -> bool {
        App::quiere_html(self)
    }
    fn pegar_con(&mut self, s: &str, html: Option<String>) {
        App::pegar_con(self, s, html)
    }
    fn tomar_html(&mut self) -> Option<String> {
        App::tomar_html(self)
    }
    fn coma_decimal(&self) -> bool {
        App::coma_decimal(self)
    }
    fn salir(&mut self) -> Option<Orden2> {
        App::salir(self)
    }
    fn vaciar(&mut self) {
        self.pestanas.clear()
    }
    fn has_text_selection(&mut self) -> bool {
        App::has_text_selection(self)
    }
    fn primary_text(&mut self) -> Option<String> {
        App::primary_text(self)
    }
    fn place_for_primary_paste(&mut self, x: f32, y: f32) -> bool {
        App::place_for_primary_paste(self, x, y)
    }
    fn paste_image(&mut self, b: Vec<u8>) {
        App::paste_image(self, b)
    }
    fn pase_aparte(&mut self, si: bool) {
        App::pase_aparte(self, si)
    }
    fn pintar_aparte(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        App::pintar_aparte(self, px, w, h, e)
    }
    fn incompleto_aparte(&self) -> bool {
        App::incompleto_aparte(self)
    }
    fn mover_aparte(&mut self, x: f32, y: f32) -> bool {
        App::mover_aparte(self, x, y)
    }
    fn pulsar_aparte(&mut self, x: f32, y: f32, derecho: bool) -> Option<Orden2> {
        App::pulsar_aparte(self, x, y, derecho)
    }
    fn rueda_aparte(&mut self, dy: f64) {
        App::rueda_aparte(self, dy)
    }
    fn terminar_pase(&mut self) -> Option<Orden2> {
        App::terminar_pase(self)
    }
    fn cursor_oculto(&self) -> bool {
        App::cursor_oculto(self)
    }
    fn proximo_tic(&self) -> Option<Instant> {
        App::proximo_tic(self)
    }
    fn tomar_cambio(&mut self) -> bool {
        App::tomar_cambio(self)
    }
}

struct Marco<P: Pantalla> {
    app: P,
    emisor: Emisor,
    ventana: Option<(Rc<Window>, Superficie)>,
    portapapeles: crate::plataforma::Portapapeles,
    mods: Mods,
    raton: (f32, f32),
    clic: (Instant, (f32, f32), u32),
    boton: bool,
    cursor: CursorIcon,
    titulo: String,
    medir: Option<Instant>,
    /// Single-instance socket, removed on exit.
    socket: Option<PathBuf>,
    /// The slide show's own window on a second screen; the main one shows the presenter console.
    aparte: Option<(Rc<Window>, Superficie)>,
    raton_aparte: (f32, f32),
    /// The pointer is hidden over the show.
    oculto: bool,
}

/// Opens a component's window with its files.
pub fn componente(c: Componente, archivos: Vec<PathBuf>, oscuro: Option<bool>, inicio: Instant, socket: Option<PathBuf>, escucha: impl FnOnce(Emisor)) -> Result<(), String> {
    ejecutar(
        |em, oscuro| {
            let mut app = App::nueva(em, oscuro);
            app.suite.componente = c;
            app.iniciar_recuperacion();
            // Reading starts before the window exists.
            archivos.into_iter().for_each(|a| app.abrir(a));
            app
        },
        oscuro,
        inicio,
        socket,
        escucha,
    )
}
/// Opens the launcher.
pub fn lanzador(oscuro: Option<bool>, inicio: Instant, socket: Option<PathBuf>, escucha: impl FnOnce(Emisor)) -> Result<(), String> {
    ejecutar(Lanzador::nuevo, oscuro, inicio, socket, escucha)
}

fn ejecutar<P: Pantalla>(crear: impl FnOnce(Emisor, bool) -> P, oscuro: Option<bool>, inicio: Instant, socket: Option<PathBuf>, escucha: impl FnOnce(Emisor)) -> Result<(), String> {
    let mut b = EventLoop::<Evento>::with_user_event();
    let bucle = crate::plataforma::preparar_bucle(&mut b).build().map_err(|e| format!("no hay escritorio gráfico: {e}"))?;
    bucle.set_control_flow(ControlFlow::Wait);
    let p = std::sync::Mutex::new(bucle.create_proxy());
    let emisor: Emisor = Arc::new(move |e| {
        let _ = p.lock().unwrap_or_else(|e| e.into_inner()).send_event(e);
    });
    let app = crear(emisor.clone(), oscuro.unwrap_or(false));
    escucha(emisor.clone());
    crate::plataforma::documentos_de_fuera(emisor.clone());
    if oscuro.is_none() {
        let em = emisor.clone();
        std::thread::spawn(move || {
            if let Some(o) = crate::tema_del_sistema() {
                em(Evento::Oscuro(o))
            }
        });
    }
    let mut m = Marco {
        app,
        emisor,
        ventana: None,
        portapapeles: Default::default(),
        mods: Mods::default(),
        raton: (-1., -1.),
        clic: (inicio, (-9., -9.), 0),
        boton: false,
        cursor: CursorIcon::Default,
        titulo: String::new(),
        medir: std::env::var_os("OFICINA_MEDIR").map(|_| inicio),
        socket,
        aparte: None,
        raton_aparte: (-1., -1.),
        oculto: false,
    };
    bucle.run_app(&mut m).map_err(|e| e.to_string())
}

impl<P: Pantalla> Marco<P> {
    fn dibujar(&mut self) {
        let Some((w, s)) = &mut self.ventana else { return };
        let z = w.inner_size();
        let (Some(an), Some(al)) = (NonZeroU32::new(z.width), NonZeroU32::new(z.height)) else { return };
        if s.resize(an, al).is_err() {
            return;
        }
        let Ok(mut b) = s.buffer_mut() else { return };
        self.app.pintar(&mut b, z.width as usize, z.height as usize, w.scale_factor() as f32);
        w.pre_present_notify();
        let _ = b.present();
        if self.app.incompleto() {
            w.request_redraw();
        }
        let t = self.app.titulo();
        if t != self.titulo {
            w.set_title(&t);
            self.titulo = t;
        }
        if let (Some(t), Some(completo)) = (self.medir, self.app.medida()) {
            eprintln!("{} ms{}", t.elapsed().as_millis(), if completo { " (completo)" } else { " (primer contenido)" });
            if completo {
                self.medir = None;
            }
        }
    }
    fn activar(&mut self, e: &ActiveEventLoop, t: String) {
        if self.activate_x11(&t) {
            return;
        }
        let Some((w, _)) = &self.ventana else { return };
        if crate::plataforma::activar(e, w, t) {
            return;
        }
        w.request_user_attention(Some(UserAttentionType::Informational));
    }
    fn repintar(&self) {
        if let Some((w, _)) = &self.ventana {
            w.request_redraw();
        }
        if let Some((w, _)) = &self.aparte {
            w.request_redraw();
        }
    }
    fn dibujar_aparte(&mut self) {
        let Some((w, s)) = &mut self.aparte else { return };
        let z = w.inner_size();
        let (Some(an), Some(al)) = (NonZeroU32::new(z.width), NonZeroU32::new(z.height)) else { return };
        if s.resize(an, al).is_err() {
            return;
        }
        let Ok(mut b) = s.buffer_mut() else { return };
        self.app.pintar_aparte(&mut b, z.width as usize, z.height as usize, w.scale_factor() as f32);
        w.pre_present_notify();
        let _ = b.present();
        if self.app.incompleto_aparte() {
            w.request_redraw();
        }
    }
    /// With a second screen the show opens its own full-screen window there, and the main
    /// window, full screen where it is, becomes the presenter console.
    fn abrir_aparte(&mut self, e: &ActiveEventLoop) {
        use winit::window::Fullscreen;
        let Some((w, _)) = &self.ventana else { return };
        let pantallas: Vec<_> = e.available_monitors().collect();
        if pantallas.len() < 2 {
            return;
        }
        let aqui = w.current_monitor().unwrap_or_else(|| pantallas[0].clone());
        let Some(otra) = pantallas.iter().find(|m| **m != aqui).cloned() else { return };
        let a = Window::default_attributes().with_title(self.app.titulo()).with_fullscreen(Some(Fullscreen::Borderless(Some(otra))));
        let v = e.create_window(a).map_err(|e| e.to_string()).and_then(|w| {
            let w = Rc::new(w);
            let c = softbuffer::Context::new(w.clone()).map_err(|e| e.to_string())?;
            let s = softbuffer::Surface::new(&c, w.clone()).map_err(|e| e.to_string())?;
            Ok((w, s))
        });
        if let Ok(v) = v {
            self.aparte = Some(v);
            self.app.pase_aparte(true);
        }
    }
    /// Swaps the screens of the show and of the console.
    fn cambiar_pantallas(&mut self) {
        use winit::window::Fullscreen;
        let (Some((w, _)), Some((a, _))) = (&self.ventana, &self.aparte) else { return };
        let (m1, m2) = (w.current_monitor(), a.current_monitor());
        if let (Some(m1), Some(m2)) = (m1, m2) {
            w.set_fullscreen(Some(Fullscreen::Borderless(Some(m2))));
            a.set_fullscreen(Some(Fullscreen::Borderless(Some(m1))));
        }
    }
    /// Shows or hides the pointer over the show as the app asks.
    fn poner_cursor(&mut self) {
        let o = self.app.cursor_oculto();
        if o != self.oculto {
            self.oculto = o;
            if let Some((w, _)) = self.aparte.as_ref().or(self.ventana.as_ref()) {
                w.set_cursor_visible(!o);
            }
        }
    }
    fn cumplir(&mut self, e: &ActiveEventLoop, o: Option<Orden2>) {
        match o {
            Some(Orden2::Dialogo) => {
                let em = self.emisor.clone();
                let c = Componente::de_id(self.app.id()).unwrap_or_default();
                std::thread::spawn(move || {
                    let mut d = rfd::FileDialog::new().set_title(crate::idioma::tr("Abrir"));
                    // Its own formats first; the rest can be chosen too and go to their component.
                    if c != Componente::Oficina {
                        d = d.add_filter(crate::idioma::tr(c.ficha().tipos), c.ficha().extensiones);
                    }
                    let d = d.add_filter(crate::idioma::tr("Todos los documentos"), &crate::componente::todas_las_extensiones()).add_filter(crate::idioma::tr("Todos los archivos"), &["*"]).pick_files();
                    if let Some(v) = d {
                        em(Evento::Abrir(v))
                    }
                });
            }
            Some(Orden2::Copiar(s)) => {
                // From a document, the formatting is copied too.
                let html = self.app.tomar_html().filter(|_| self.portapapeles.con_formato());
                self.portapapeles.copiar(s, html);
            }
            Some(Orden2::Pegar) => {
                if let Some(s) = self.portapapeles.pegar() {
                    let h = if self.app.quiere_html() { self.portapapeles.html() } else { None };
                    self.app.pegar_con(&s, h);
                } else {
                    self.paste_image();
                }
            }
            Some(Orden2::Fuera(d)) => {
                let _ = crate::libreoffice::abrir_fuera(std::ffi::OsStr::new(&d));
            }
            Some(Orden2::GuardarComo { id, nombre, carpeta, pdf }) => {
                let em = self.emisor.clone();
                std::thread::spawn(move || {
                    let mut d = rfd::FileDialog::new().set_title(crate::idioma::tr(if pdf { "Exportar a PDF" } else { "Guardar como" })).set_file_name(&nombre);
                    let ext = nombre.rsplit_once('.').map_or("", |x| x.1).to_string();
                    d = match ext.as_str() {
                        "pdf" => d.add_filter(crate::idioma::tr("PDF"), &["pdf"]),
                        "docx" => d.add_filter(crate::idioma::tr("Documento de Word"), &["docx"]).add_filter(crate::idioma::tr("Documento de texto ODF"), &["odt"]).add_filter(crate::idioma::tr("Texto sin formato"), &["txt"]).add_filter(crate::idioma::tr("Página web"), &["html"]).add_filter(crate::idioma::tr("Texto enriquecido (RTF)"), &["rtf"]),
                        "odt" => d.add_filter(crate::idioma::tr("Documento de texto ODF"), &["odt"]).add_filter(crate::idioma::tr("Documento de Word"), &["docx"]).add_filter(crate::idioma::tr("Texto sin formato"), &["txt"]).add_filter(crate::idioma::tr("Página web"), &["html"]).add_filter(crate::idioma::tr("Texto enriquecido (RTF)"), &["rtf"]),
                        "pptx" => d.add_filter(crate::idioma::tr("Presentación de PowerPoint"), &["pptx"]).add_filter(crate::idioma::tr("Presentación ODF"), &["odp"]),
                        "odp" => d.add_filter(crate::idioma::tr("Presentación ODF"), &["odp"]).add_filter(crate::idioma::tr("Presentación de PowerPoint"), &["pptx"]),
                        "xlsx" => d.add_filter(crate::idioma::tr("Libro de Excel"), &["xlsx"]).add_filter(crate::idioma::tr("Hoja de cálculo ODF"), &["ods"]).add_filter(crate::idioma::tr("CSV (solo esta hoja)"), &["csv"]),
                        "ods" => d.add_filter(crate::idioma::tr("Hoja de cálculo ODF"), &["ods"]).add_filter(crate::idioma::tr("Libro de Excel"), &["xlsx"]).add_filter(crate::idioma::tr("CSV (solo esta hoja)"), &["csv"]),
                        "csv" => d.add_filter(crate::idioma::tr("CSV"), &["csv"]).add_filter(crate::idioma::tr("Libro de Excel"), &["xlsx"]),
                        "odg" => d.add_filter(crate::idioma::tr("Dibujo ODF"), &["odg"]).add_filter(crate::idioma::tr("PDF"), &["pdf"]).add_filter(crate::idioma::tr("Imagen PNG (esta página)"), &["png"]).add_filter(crate::idioma::tr("Imagen SVG (esta página)"), &["svg"]),
                        "png" => d.add_filter(crate::idioma::tr("Imagen PNG"), &["png"]).add_filter(crate::idioma::tr("Imagen SVG"), &["svg"]),
                        "svg" => d.add_filter(crate::idioma::tr("Imagen SVG"), &["svg"]).add_filter(crate::idioma::tr("Imagen PNG"), &["png"]),
                        e => d.add_filter(crate::idioma::tr("Mismo formato"), &[e]),
                    };
                    if let Some(c) = carpeta {
                        d = d.set_directory(c);
                    }
                    em(Evento::Guardar(id, d.save_file()));
                });
            }
            Some(Orden2::Imagen(id)) => {
                let em = self.emisor.clone();
                std::thread::spawn(move || {
                    if let Some(r) = rfd::FileDialog::new().set_title(crate::idioma::tr("Insertar imagen")).add_filter(crate::idioma::tr("Imágenes"), &["png", "jpg", "jpeg", "gif", "bmp"]).pick_file() {
                        em(Evento::Imagen(id, r))
                    }
                });
            }
            Some(Orden2::Completa(b)) => {
                if b && self.aparte.is_none() {
                    self.abrir_aparte(e);
                } else if !b && self.aparte.take().is_some() {
                    self.oculto = false;
                }
                if let Some((w, _)) = &self.ventana {
                    w.set_fullscreen(b.then_some(winit::window::Fullscreen::Borderless(None)));
                    if !b {
                        w.set_cursor_visible(true);
                    }
                }
            }
            Some(Orden2::Combinar(p)) => crate::interfaz::dialogo_combinar(p, self.emisor.clone()),
            Some(Orden2::Salir) => e.exit(),
            Some(Orden2::Testigo) => {
                // The answer arrives in `ActivationTokenDone`.
                if self.ventana.as_ref().is_none_or(|(w, _)| !crate::plataforma::pedir_testigo(w)) {
                    let o = self.app.con_testigo();
                    return self.cumplir(e, o);
                }
            }
            None => {}
        }
        if self.app.tomar_cambio() {
            self.cambiar_pantallas();
        }
        self.poner_cursor();
        self.repintar();
    }
}

impl<P: Pantalla> Marco<P> {
    /// Pointer and window events of the show's own window. False for the keyboard, which goes
    /// through the main path.
    fn evento_aparte(&mut self, e: &ActiveEventLoop, ev: &WindowEvent) -> bool {
        let escala = self.aparte.as_ref().map_or(1., |v| v.0.scale_factor() as f32);
        match ev {
            WindowEvent::RedrawRequested => self.dibujar_aparte(),
            WindowEvent::CloseRequested => {
                let o = self.app.terminar_pase();
                self.cumplir(e, o);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.repintar(),
            WindowEvent::CursorMoved { position: p, .. } => {
                if self.app.mover_aparte(p.x as f32 / escala, p.y as f32 / escala) {
                    self.repintar();
                }
                self.poner_cursor();
                self.raton_aparte = (p.x as f32 / escala, p.y as f32 / escala);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                let (x, y) = self.raton_aparte;
                let o = match button {
                    MouseButton::Left => self.app.pulsar_aparte(x, y, false),
                    MouseButton::Right => self.app.pulsar_aparte(x, y, true),
                    _ => None,
                };
                self.cumplir(e, o);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -*y as f64 * 60.,
                    MouseScrollDelta::PixelDelta(p) => -p.y / escala as f64,
                };
                self.app.rueda_aparte(dy);
                self.cumplir(e, None);
            }
            WindowEvent::KeyboardInput { .. } | WindowEvent::ModifiersChanged(_) => return false,
            _ => {}
        }
        true
    }
}


impl<P: Pantalla> ApplicationHandler<Evento> for Marco<P> {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.ventana.is_some() {
            return;
        }
        let ((w, h), (mw, mh)) = self.app.tamano();
        let id = self.app.id();
        let a = Window::default_attributes()
            .with_title(self.app.titulo())
            .with_inner_size(winit::dpi::LogicalSize::new(w, h))
            .with_min_inner_size(winit::dpi::LogicalSize::new(mw, mh));
        // Window name and the launcher's token, depending on the system.
        let a = crate::plataforma::atributos(a, e, id);
        let s = e.create_window(a).map_err(|e| e.to_string()).and_then(|w| {
            let w = Rc::new(w);
            let c = softbuffer::Context::new(w.clone()).map_err(|e| e.to_string())?;
            let s = softbuffer::Surface::new(&c, w.clone()).map_err(|e| e.to_string())?;
            Ok((w, s))
        });
        match s {
            Ok(v) => self.ventana = Some(v),
            Err(m) => {
                eprintln!("{}: no se puede crear la ventana: {m}", self.app.id());
                std::process::exit(1);
            }
        }
        if let Some((w, _)) = &self.ventana {
            self.portapapeles.conectar(e, w, self.emisor.clone());
        }
        self.repintar();
    }
    fn user_event(&mut self, e: &ActiveEventLoop, ev: Evento) {
        if let Evento::Activar(t) = ev {
            self.activar(e, t);
            return;
        }
        if let Evento::PrimaryRequested = ev {
            return self.answer_primary();
        }
        if matches!(&ev, Evento::Abrir(_)) {
            if let Some((w, _)) = &self.ventana {
                w.focus_window();
                if !w.has_focus() {
                    w.request_user_attention(Some(UserAttentionType::Informational));
                }
            }
        }
        let o = self.app.evento(ev);
        self.cumplir(e, o);
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        // Idle means no timer at all; the presenter console asks for one tick a second.
        e.set_control_flow(match self.app.proximo_tic() {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        });
    }
    fn new_events(&mut self, _: &ActiveEventLoop, c: winit::event::StartCause) {
        if let winit::event::StartCause::ResumeTimeReached { .. } = c {
            self.poner_cursor();
            if let Some((w, _)) = &self.ventana {
                w.request_redraw();
            }
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.app.vaciar();
        if let Some(r) = &self.socket {
            let _ = std::fs::remove_file(r);
        }
        // Ends before the connection the other threads use is closed.
        self.portapapeles.soltar();
        crate::plataforma::al_salir();
        std::process::exit(0);
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        if self.aparte.as_ref().is_some_and(|a| a.0.id() == id) && self.evento_aparte(e, &ev) {
            return;
        }
        let escala = self.ventana.as_ref().map_or(1., |v| v.0.scale_factor() as f32);
        match ev {
            WindowEvent::CloseRequested => {
                let o = self.app.salir();
                self.cumplir(e, o);
            }
            WindowEvent::Focused(true) => {
                self.app.comprobar();
                self.repintar();
            }
            WindowEvent::RedrawRequested => self.dibujar(),
            WindowEvent::ActivationTokenDone { token, .. } => {
                // The window that opens, or the one that receives the files, will use it to come to the front.
                crate::plataforma::testigo_recibido(token);
                let o = self.app.con_testigo();
                self.cumplir(e, o);
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.repintar(),
            WindowEvent::DroppedFile(p) => {
                self.app.evento(Evento::Arrastrando(false));
                self.app.evento(Evento::Abrir(vec![p]));
                self.repintar();
            }
            // Windows, macOS and X11 say when files are dragged over; Wayland goes through `arrastre`.
            WindowEvent::HoveredFile(_) | WindowEvent::HoveredFileCancelled => {
                self.app.evento(Evento::Arrastrando(matches!(ev, WindowEvent::HoveredFile(_))));
                self.repintar();
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.mods = Mods { ctrl: crate::plataforma::ctrl(s), mayus: s.shift_key(), alt: s.alt_key() };
            }
            WindowEvent::CursorMoved { position: p, .. } => {
                self.raton = (p.x as f32 / escala, p.y as f32 / escala);
                let (pinta, c) = self.app.mover(self.raton.0, self.raton.1);
                let c = match c {
                    Cursor::Flecha => CursorIcon::Default,
                    Cursor::Mano => CursorIcon::Pointer,
                    Cursor::Texto => CursorIcon::Text,
                    Cursor::Celda => CursorIcon::Cell,
                    Cursor::Ancho => CursorIcon::ColResize,
                    Cursor::Alto => CursorIcon::RowResize,
                    Cursor::Cruz => CursorIcon::Crosshair,
                };
                if c != self.cursor {
                    self.cursor = c;
                    if let Some((w, _)) = &self.ventana {
                        w.set_cursor(c);
                    }
                }
                if pinta {
                    self.repintar();
                }
                self.poner_cursor();
            }
            WindowEvent::CursorLeft { .. } => {
                if !self.boton && self.app.mover(-1., -1.).0 {
                    self.repintar();
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (x, y) = self.raton;
                match (button, state) {
                    (MouseButton::Left, ElementState::Pressed) => {
                        let (t, p, n) = self.clic;
                        let seguido = t.elapsed() < Duration::from_millis(400) && (p.0 - x).abs() < 4. && (p.1 - y).abs() < 4.;
                        self.clic = (Instant::now(), (x, y), if seguido { n % 3 + 1 } else { 1 });
                        self.boton = true;
                        let o = self.app.pulsar(x, y, self.mods, self.clic.2);
                        self.cumplir(e, o);
                    }
                    (MouseButton::Left, ElementState::Released) => {
                        self.boton = false;
                        let o = self.app.soltar(x, y);
                        self.cumplir(e, o);
                        self.selection_changed();
                    }
                    (MouseButton::Middle, ElementState::Pressed) => {
                        if !self.paste_primary(x, y) {
                            self.app.pulsar_medio(x, y);
                        }
                        self.repintar();
                    }
                    (MouseButton::Right, ElementState::Pressed) => {
                        self.app.pulsar_derecho(x, y);
                        self.repintar();
                    }
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (-x as f64 * 60., -y as f64 * 60.),
                    MouseScrollDelta::PixelDelta(p) => (-p.x / escala as f64, -p.y / escala as f64),
                };
                self.app.rueda(dx, dy, self.mods);
                self.repintar();
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let k = match &event.logical_key {
                    Key::Named(n) => match n {
                        NamedKey::ArrowLeft => Tecla::Izq,
                        NamedKey::ArrowRight => Tecla::Der,
                        NamedKey::ArrowUp => Tecla::Arr,
                        NamedKey::ArrowDown => Tecla::Aba,
                        NamedKey::PageUp => Tecla::RePag,
                        NamedKey::PageDown => Tecla::AvPag,
                        NamedKey::Home => Tecla::Inicio,
                        NamedKey::End => Tecla::Fin,
                        NamedKey::Enter => Tecla::Intro,
                        NamedKey::Escape => Tecla::Esc,
                        NamedKey::Backspace => Tecla::Borrar,
                        NamedKey::Delete => Tecla::Supr,
                        NamedKey::Tab => Tecla::Tab,
                        NamedKey::F2 => Tecla::F2,
                        NamedKey::F4 => Tecla::F4,
                        NamedKey::F3 => Tecla::F3,
                        NamedKey::F5 => Tecla::F5,
                        NamedKey::F7 => Tecla::F7,
                        NamedKey::F10 => Tecla::F10,
                        NamedKey::F11 => Tecla::F11,
                        NamedKey::Space => Tecla::Letra(' '),
                        _ => return,
                    },
                    Key::Character(s) => match s.chars().next() {
                        Some(c) => Tecla::Letra(c.to_lowercase().next().unwrap_or(c)),
                        None => return,
                    },
                    _ => return,
                };
                let numerico = event.physical_key == winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::NumpadDecimal);
                let texto = match event.text.as_deref() {
                    Some(".") if numerico && self.app.coma_decimal() => Some(","),
                    t => t,
                };
                let o = self.app.tecla(k, self.mods, texto);
                self.cumplir(e, o);
                self.selection_changed();
            }
            _ => {}
        }
    }
}
