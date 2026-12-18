//! Une la aplicación con la ventana, el teclado y el portapapeles.
use crate::interfaz::{App, Cursor, Emisor, Evento, Mods, Orden2, Tecla};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::{CursorIcon, UserAttentionType, Window, WindowId};

type Superficie = softbuffer::Surface<Rc<Window>, Rc<Window>>;

struct Marco {
    app: App,
    emisor: Emisor,
    ventana: Option<(Rc<Window>, Superficie)>,
    portapapeles: Option<smithay_clipboard::Clipboard>,
    mods: Mods,
    raton: (f32, f32),
    clic: (Instant, (f32, f32), u32),
    boton: bool,
    cursor: CursorIcon,
    titulo: String,
    medir: Option<Instant>,
}

pub fn ejecutar(archivos: Vec<PathBuf>, oscuro: Option<bool>, inicio: Instant, escucha: impl FnOnce(Emisor)) -> Result<(), String> {
    let bucle = EventLoop::<Evento>::with_user_event().build().map_err(|e| format!("no hay escritorio gráfico: {e}"))?;
    bucle.set_control_flow(ControlFlow::Wait);
    let p = std::sync::Mutex::new(bucle.create_proxy());
    let emisor: Emisor = Arc::new(move |e| {
        let _ = p.lock().unwrap_or_else(|e| e.into_inner()).send_event(e);
    });
    let mut app = App::nueva(emisor.clone(), oscuro.unwrap_or(false));
    // La lectura empieza antes de que exista la ventana.
    archivos.into_iter().for_each(|a| app.abrir(a));
    escucha(emisor.clone());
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
        portapapeles: None,
        mods: Mods::default(),
        raton: (-1., -1.),
        clic: (inicio, (-9., -9.), 0),
        boton: false,
        cursor: CursorIcon::Default,
        titulo: String::new(),
        medir: std::env::var_os("OFICINA_MEDIR").map(|_| inicio),
    };
    bucle.run_app(&mut m).map_err(|e| e.to_string())
}

impl Marco {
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
        if let Some(t) = self.medir {
            let cargando = matches!(self.app.pestanas.first().map(|p| &p.vista), Some(crate::interfaz::Vista::Cargando));
            if !cargando {
                eprintln!("{} ms{}", t.elapsed().as_millis(), if self.app.leyendo() { " (primer contenido)" } else { " (completo)" });
                if !self.app.leyendo() {
                    self.medir = None;
                }
            }
        }
    }
    fn repintar(&self) {
        if let Some((w, _)) = &self.ventana {
            w.request_redraw();
        }
    }
    fn cumplir(&mut self, e: &ActiveEventLoop, o: Option<Orden2>) {
        match o {
            Some(Orden2::Dialogo) => {
                let em = self.emisor.clone();
                std::thread::spawn(move || {
                    let d = rfd::FileDialog::new()
                        .set_title("Abrir")
                        .add_filter("Documentos", &["xlsx", "xlsm", "xltx", "docx", "docm", "dotx", "pptx", "pptm", "ppsx", "csv", "tsv", "xls", "doc", "ods", "odt", "ppt", "odp", "rtf"])
                        .add_filter("Todos los archivos", &["*"])
                        .pick_files();
                    if let Some(v) = d {
                        em(Evento::Abrir(v))
                    }
                });
            }
            Some(Orden2::Copiar(s)) => {
                // De un documento se copia también con formato.
                let html = self.app.tomar_html().filter(|_| self.portapapeles.is_some());
                if !html.is_some_and(|h| crate::portapapeles::copiar(s.clone(), h)) {
                    match &self.portapapeles {
                        Some(p) => p.store(s),
                        None => copiar_x11(s),
                    }
                }
            }
            Some(Orden2::Pegar) => {
                if let Some(s) = self.portapapeles.as_ref().and_then(|p| p.load().ok()) {
                    let h = if self.app.quiere_html() { crate::portapapeles::html() } else { None };
                    self.app.pegar_con(&s, h);
                }
            }
            Some(Orden2::Fuera(d)) => {
                let _ = crate::libreoffice::abrir_fuera(std::ffi::OsStr::new(&d));
            }
            Some(Orden2::GuardarComo { id, nombre, carpeta, pdf }) => {
                let em = self.emisor.clone();
                std::thread::spawn(move || {
                    let mut d = rfd::FileDialog::new().set_title(if pdf { "Exportar a PDF" } else { "Guardar como" }).set_file_name(&nombre);
                    let ext = nombre.rsplit_once('.').map_or("", |x| x.1).to_string();
                    d = match ext.as_str() {
                        "pdf" => d.add_filter("PDF", &["pdf"]),
                        "docx" => d.add_filter("Documento de Word", &["docx"]).add_filter("Texto sin formato", &["txt"]).add_filter("Página web", &["html"]),
                        "xlsx" => d.add_filter("Libro de Excel", &["xlsx"]).add_filter("CSV (solo esta hoja)", &["csv"]),
                        "csv" => d.add_filter("CSV", &["csv"]).add_filter("Libro de Excel", &["xlsx"]),
                        e => d.add_filter("Mismo formato", &[e]),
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
                    if let Some(r) = rfd::FileDialog::new().set_title("Insertar imagen").add_filter("Imágenes", &["png", "jpg", "jpeg", "gif", "bmp"]).pick_file() {
                        em(Evento::Imagen(id, r))
                    }
                });
            }
            Some(Orden2::Completa(b)) => {
                if let Some((w, _)) = &self.ventana {
                    w.set_fullscreen(b.then_some(winit::window::Fullscreen::Borderless(None)));
                }
            }
            Some(Orden2::Salir) => e.exit(),
            None => {}
        }
        self.repintar();
    }
}

/// En X11 se usa `xclip`, si está.
fn copiar_x11(s: String) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    std::thread::spawn(move || {
        let h = Command::new("xclip").args(["-selection", "clipboard"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        if let Ok(mut h) = h {
            if let Some(mut i) = h.stdin.take() {
                let _ = i.write_all(s.as_bytes());
            }
            let _ = h.wait();
        }
    });
}

impl ApplicationHandler<Evento> for Marco {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.ventana.is_some() {
            return;
        }
        use winit::platform::wayland::WindowAttributesExtWayland;
        let a = Window::default_attributes()
            .with_title(self.app.titulo())
            .with_inner_size(winit::dpi::LogicalSize::new(1180., 800.))
            .with_min_inner_size(winit::dpi::LogicalSize::new(420., 300.))
            .with_name("oficina", "oficina");
        let s = e.create_window(a).map_err(|e| e.to_string()).and_then(|w| {
            let w = Rc::new(w);
            let c = softbuffer::Context::new(w.clone()).map_err(|e| e.to_string())?;
            let s = softbuffer::Surface::new(&c, w.clone()).map_err(|e| e.to_string())?;
            Ok((w, s))
        });
        match s {
            Ok(v) => self.ventana = Some(v),
            Err(m) => {
                eprintln!("oficina: no se puede crear la ventana: {m}");
                std::process::exit(1);
            }
        }
        if let Ok(RawDisplayHandle::Wayland(d)) = e.display_handle().map(|d| d.as_raw()) {
            // SAFETY: la conexión vive hasta `exiting`, que termina el proceso.
            unsafe {
                self.portapapeles = Some(smithay_clipboard::Clipboard::new(d.display.as_ptr()));
                crate::arrastre::escuchar(d.display.as_ptr(), self.emisor.clone());
                crate::portapapeles::escuchar(d.display.as_ptr());
            }
        }
        self.repintar();
    }
    fn user_event(&mut self, e: &ActiveEventLoop, ev: Evento) {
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
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.app.pestanas.clear();
        if let Some(r) = crate::instancia::ruta() {
            if crate::ES_PRINCIPAL.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = std::fs::remove_file(r);
            }
        }
        // Termina antes de que se cierre la conexión que usan los otros hilos.
        self.portapapeles = None;
        std::process::exit(0);
    }
    fn window_event(&mut self, e: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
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
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.repintar(),
            WindowEvent::DroppedFile(p) => {
                self.app.evento(Evento::Abrir(vec![p]));
                self.repintar();
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.mods = Mods { ctrl: s.control_key(), mayus: s.shift_key(), alt: s.alt_key() };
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
                    }
                    (MouseButton::Middle, ElementState::Pressed) => {
                        self.app.pulsar_medio(x, y);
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
            }
            _ => {}
        }
    }
}
