//! RustyOffice: a fast document suite. A single program for RustyWriter, RustyCalc, RustyImpress and the launcher.
// On Windows it is a window program: no console opens with it.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#[macro_use]
mod idioma;
mod activar;
mod ajustes;
mod apoyo;
#[cfg(all(unix, not(target_os = "macos")))]
mod arrastre;
#[cfg(all(unix, not(target_os = "macos")))]
mod portapapeles;
mod campo;
mod componente;
mod formatos;
mod instancia;
mod interfaz;
mod lanzador;
mod libreoffice;
mod paquete;
mod plantillas;
mod plataforma;
mod recientes;
mod recuperacion;
mod regional;
mod reparto;
#[cfg(test)]
mod simbolos_interfaz;
mod texto;
mod ventana;
#[cfg(all(unix, not(target_os = "macos")))]
mod x11_clipboard;
mod vista_hoja;
mod vista_word;

use componente::Componente;
use interfaz::{App, Emisor, Evento};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// x, y, width and height in logical pixels.
pub type Caja = [f32; 4];
pub fn dentro(c: Caja, x: f32, y: f32) -> bool {
    x >= c[0] && x < c[0] + c[2] && y >= c[1] && y < c[1] + c[3]
}

pub struct Tema {
    pub fondo: u32,
    pub barra: u32,
    pub campo: u32,
    pub encima: u32,
    pub linea: u32,
    pub texto: u32,
    pub tenue: u32,
    pub acento: u32,
    pub mesa: u32,
    pub borde_hoja: u32,
    pub cabecera_activa: u32,
    pub tirador: u32,
    pub aviso: u32,
}
pub const CLARO: Tema = Tema {
    fondo: 0xDFE3E8,
    barra: 0xF5F6F8,
    campo: 0xFFFFFF,
    encima: 0xE3E7EC,
    linea: 0xCBD0D7,
    texto: 0x1F2328,
    tenue: 0x626B76,
    acento: 0x1A6FD4,
    mesa: 0xE6E8EB,
    borde_hoja: 0xC3C8CE,
    cabecera_activa: 0xD3E3F8,
    tirador: 0xB4BBC4,
    aviso: 0xFCE8B2,
};
pub const OSCURO: Tema = Tema {
    fondo: 0x15181C,
    barra: 0x22262B,
    campo: 0x1A1D21,
    encima: 0x31363D,
    linea: 0x3B4149,
    texto: 0xE6E9ED,
    tenue: 0x9BA4AF,
    acento: 0x3D8BEB,
    mesa: 0x2B2F35,
    borde_hoja: 0x15181C,
    cabecera_activa: 0x2C4566,
    tirador: 0x565E69,
    aviso: 0x5E4A14,
};

/// There is a real window: recent files are recorded and other components are opened.
/// Screenshots, PDF export and tests touch none of that.
pub static EN_ESCRITORIO: AtomicBool = AtomicBool::new(false);

fn ajuste_tema() -> Option<PathBuf> {
    plataforma::base_config().map(|d| componente::carpeta(&d).join("tema"))
}
fn guardar_tema(oscuro: bool) {
    if let Some(p) = ajuste_tema() {
        // The file also keeps other settings (the donate banner): only this line changes.
        let viejo = std::fs::read_to_string(&p).unwrap_or_default();
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(p, apoyo::cambiar_ajuste(&viejo, |l| l == "oscuro" || l == "claro", if oscuro { "oscuro" } else { "claro" }));
    }
}
/// Reads the settings file once at startup: the theme, and whether the donate banner shows.
fn tema_guardado() -> Option<bool> {
    let t = ajuste_tema().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    apoyo::leer_ajustes(&t);
    t.lines().find_map(|l| match l.trim() {
        "oscuro" => Some(true),
        "claro" => Some(false),
        _ => None,
    })
}
/// Asks the desktop whether it prefers the dark theme.
fn tema_del_sistema() -> Option<bool> {
    plataforma::tema_oscuro()
}

const AYUDA: &str = "Uso: rustyoffice [archivo...]
       rustywriter | rustycalc | rustyimpress | rustydraw [--nuevo] [archivo...]
Sin archivos, rustyoffice abre el lanzador; con archivos, lleva cada uno a
su componente: RustyWriter (textos), RustyCalc (hojas de cálculo),
RustyImpress (presentaciones) o RustyDraw (dibujos). Todos son este mismo
programa.

  --componente C
            rustywriter, rustycalc, rustyimpress, rustydraw o rustyoffice, en vez del
            nombre del programa
  --nuevo   empieza con un documento en blanco
  --plantillas
            empieza con la galería de plantillas
  --pdf ARCHIVO SALIDA.pdf
            pasa un documento a PDF sin abrir la ventana
  --version muestra la versión
  --ayuda   muestra esto

Para desarrollo y paquetes:
  --captura ARCHIVO SALIDA.png [--componente C] [--tam ANxAL] [--escala E]
            [--zoom Z] [--hoja N] [--baja PX] [--buscar TEXTO] [--oscuro]
            [--guion PASOS] [--aviso]
            dibuja la ventana en una imagen sin abrirla (ARCHIVO puede ser
            +xlsx, +docx, +pptx u +odg, uno nuevo, o - para ninguno; con --componente
            rustyoffice, el lanzador; --aviso enseña el aviso de donativos
            del arranque)
  --escritorio C PROGRAMA
            escribe el .desktop del componente (lo usa instalar.sh)
  --componentes
            lista los componentes (lo usa instalar.sh)
  --paquete plist|inno|metainfo [VERSIÓN]
            datos para los paquetes de macOS, Windows y Linux";

const HELP: &str = "Usage: rustyoffice [file...]
       rustywriter | rustycalc | rustyimpress | rustydraw [--new] [file...]
Without files, rustyoffice opens the launcher; with files, it sends each one
to its app: RustyWriter (text), RustyCalc (spreadsheets), RustyImpress
(presentations) or RustyDraw (drawings). They are all this same program.

  --component C
            rustywriter, rustycalc, rustyimpress, rustydraw or rustyoffice, instead
            of the program's name
  --new     start with a blank document
  --templates
            start with the template gallery
  --pdf FILE OUTPUT.pdf
            convert a document to PDF without opening a window
  --version show the version
  --help    show this

For development and packaging:
  --captura FILE OUTPUT.png [--component C] [--tam WxH] [--escala S]
            [--zoom Z] [--hoja N] [--baja PX] [--buscar TEXT] [--oscuro]
            [--guion STEPS] [--aviso]
            draw the window into an image without opening it (FILE can be
            +xlsx, +docx, +pptx or +odg for a new one, or - for none; with
            --component rustyoffice, the launcher; --aviso shows the donation
            banner)
  --escritorio C PROGRAM
            write the component's .desktop file (used by the install script)
  --componentes
            list the components (used by the install script)
  --paquete plist|inno|metainfo [VERSION]
            metadata for the macOS, Windows and Linux packages";

fn sin_componente(n: &str) -> String {
    if idioma::ingles() { format!("no component named {n}") } else { format!("no hay ningún componente {n}") }
}
/// Usage text in the interface language.
fn ayuda() -> &'static str {
    if idioma::ingles() { HELP } else { AYUDA }
}

/// Input steps for screenshots: `c:x,y` click, `d:` double click, `r:` right click, `m:` move,
/// `t:texto`, `k:Tecla` or `k:^z` (`+` is Shift), `w:ms` (wait for background work), separated by `|`; `s:x,y` is a Shift click
/// and `a:x,y,x2,y2` drags (`A:` with Shift). `o:plantillas`, `o:preferencias` or
/// `o:guardar-plantilla` open the common dialogs.
fn guion<P: ventana::Pantalla>(app: &mut P, g: &str, pintar: &mut dyn FnMut(&mut P)) {
    use interfaz::{Mods, Tecla};
    let n = Mods::default();
    // A fake clipboard, to test copy and paste.
    let mut pp = String::new();
    // Latency of each step until it is drawn, for the bench (herramientas/banco.sh).
    let mut lat: Vec<std::time::Duration> = vec![];
    let mut t = None::<std::time::Instant>;
    for p in g.split('|') {
        let Some((k, v)) = p.split_once(':') else { continue };
        let xy = v.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?)));
        pintar(app);
        lat.extend(t.map(|t| t.elapsed()));
        t = Some(std::time::Instant::now());
        match (k.trim(), xy) {
            ("c" | "d", Some((x, y))) => {
                app.mover(x, y);
                let o = app.pulsar(x, y, n, if k.trim() == "d" { 2 } else { 1 });
                app.soltar(x, y);
                if o == Some(interfaz::Orden2::Testigo) {
                    app.con_testigo();
                }
            }
            ("r", Some((x, y))) => app.pulsar_derecho(x, y),
            ("o", _) => {
                app.orden(v);
            }
            ("s", Some((x, y))) => {
                app.mover(x, y);
                app.pulsar(x, y, Mods { mayus: true, ..n }, 1);
                app.soltar(x, y);
            }
            ("a" | "A", _) => {
                let v: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                if let [x0, y0, x1, y1] = v[..] {
                    app.mover(x0, y0);
                    app.pulsar(x0, y0, Mods { mayus: k.trim() == "A", ..n }, 1);
                    for i in 1..=8 {
                        let t = i as f32 / 8.;
                        app.mover(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                    }
                    app.soltar(x1, y1);
                }
            }
            ("m", Some((x, y))) => {
                app.mover(x, y);
            }
            ("w", _) => std::thread::sleep(std::time::Duration::from_millis(v.trim().parse().unwrap_or(200).min(10_000))),
            ("t", _) => v.chars().for_each(|c| {
                app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap_or(c)), n, Some(&c.to_string()));
            }),
            ("k", _) => {
                let (ctrl, mayus) = (v.contains('^'), v.contains('+'));
                // `!` before the key: with Alt.
                let alt = v.starts_with('!') || v.starts_with("^!") || v.starts_with("+!");
                let t = match v.trim_start_matches(['^', '+', '!']) {
                    "Intro" => Tecla::Intro,
                    "Tab" => Tecla::Tab,
                    "Esc" => Tecla::Esc,
                    "F2" => Tecla::F2,
                    "Izq" => Tecla::Izq,
                    "Der" => Tecla::Der,
                    "Arr" => Tecla::Arr,
                    "Aba" => Tecla::Aba,
                    "Inicio" => Tecla::Inicio,
                    "Fin" => Tecla::Fin,
                    "Borrar" => Tecla::Borrar,
                    "Supr" => Tecla::Supr,
                    "F5" => Tecla::F5,
                    "F7" => Tecla::F7,
                    "F10" => Tecla::F10,
                    "F11" => Tecla::F11,
                    "AvPag" => Tecla::AvPag,
                    "RePag" => Tecla::RePag,
                    o => Tecla::Letra(o.chars().next().unwrap_or(' ')),
                };
                match app.tecla(t, Mods { ctrl, mayus, alt }, None) {
                    Some(interfaz::Orden2::Copiar(s)) => pp = s,
                    Some(interfaz::Orden2::Pegar) => app.pegar(&pp),
                    Some(interfaz::Orden2::Testigo) => {
                        app.con_testigo();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if let Some(t) = t {
        pintar(app);
        lat.push(t.elapsed());
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
        let max = lat.iter().copied().max().unwrap_or_default();
        println!("steps {}, mean {:.2} ms, max {:.2} ms", lat.len(), lat.iter().map(|d| ms(*d)).sum::<f64>() / lat.len() as f64, ms(max));
        // Every step, to find the slow one.
        if std::env::var_os("GUION_PASOS").is_some() {
            println!("each step (ms): {}", lat.iter().map(|d| format!("{:.2}", ms(*d))).collect::<Vec<_>>().join(" "));
        }
    }
}

fn a_pdf(a: &[String]) -> Result<(), String> {
    let (archivo, salida) = (a.first().ok_or(ayuda())?, a.get(1).ok_or(ayuda())?);
    let salida = std::path::absolute(salida).map_err(|e| e.to_string())?;
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let em: Emisor = Arc::new(move |e| {
        let _ = tx.lock().map(|t| t.send(e));
    });
    let mut app = App::nueva(em, false);
    app.abrir(archivo.into());
    let mut pedido = false;
    loop {
        while app.leyendo() {
            let _ = app.evento(rx.recv().map_err(|e| e.to_string())?);
        }
        if pedido {
            break;
        }
        match &app.pestanas[0].vista {
            interfaz::Vista::Error(e) => return Err(e.clone()),
            interfaz::Vista::Ajena(e) => return Err(e.clone()),
            _ => {}
        }
        app.exportar(salida.clone());
        pedido = true;
    }
    app.resultado()
}

fn guardar_png(px: &[u32], w: usize, h: usize, salida: &str) -> Result<(), String> {
    let b: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    image::save_buffer(salida, &b, w as u32, h as u32, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())
}

fn captura(a: &[String]) -> Result<(), String> {
    let (archivo, salida) = (a.first().ok_or(ayuda())?, a.get(1).ok_or(ayuda())?);
    let op = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).map(String::as_str);
    let num = |n: &str| op(n).and_then(|s| s.parse::<f32>().ok());
    let c = match op("--componente").or_else(|| op("--component")) {
        Some(s) => Componente::de_id(s).ok_or_else(|| sin_componente(s))?,
        None => Componente::Oficina,
    };
    let lanzador = c == Componente::Oficina && (op("--componente").is_some() || op("--component").is_some());
    let defecto = if lanzador { (760, 480) } else { (1180usize, 800usize) };
    let (w, h) = op("--tam").and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or(defecto);
    let (w, h) = (w.clamp(50, 8000), h.clamp(50, 8000));
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let em: Emisor = Arc::new(move |e| {
        let _ = tx.lock().map(|t| t.send(e));
    });
    let oscuro = a.iter().any(|x| x == "--oscuro");
    let e = num("--escala").unwrap_or(1.);
    // Off by default, so screenshots and click coordinates stay the same.
    apoyo::mostrar_al_empezar(a.iter().any(|x| x == "--aviso"));
    if lanzador {
        use ventana::Pantalla;
        let t = std::time::Instant::now();
        let mut l = lanzador::Lanzador::nuevo(em, oscuro);
        // Waits to learn which recent files are still in place.
        if let Ok(ev) = rx.recv_timeout(std::time::Duration::from_secs(5)) {
            l.evento(ev);
        }
        let mut px = vec![0u32; w * h];
        l.pintar(&mut px, w, h, e);
        println!("lanzador listo en {:.1?}", t.elapsed());
        if let Some(g) = op("--guion") {
            guion(&mut l, g, &mut |l| l.pintar(&mut px, w, h, e));
        }
        l.pintar(&mut px, w, h, e);
        return guardar_png(&px, w, h, salida);
    }
    let mut app = App::nueva(em, oscuro);
    app.suite.componente = c;
    if a.iter().any(|x| x == "--recuperar") {
        app.iniciar_recuperacion();
    }
    let ini = std::time::Instant::now();
    match archivo.as_str() {
        "+xlsx" => app.nuevo_libro(),
        "+docx" => app.nuevo_documento(),
        "+pptx" => app.nueva_presentacion(),
        "+odg" => app.nuevo_dibujo(),
        "-" => {}
        _ => app.abrir(archivo.into()),
    }
    while app.leyendo() {
        let _ = app.evento(rx.recv().map_err(|e| e.to_string())?);
    }
    let leido = ini.elapsed();
    let mut px = vec![0u32; w * h];
    app.pintar(&mut px, w, h, e);
    println!("read {leido:.1?}, first draw {:.1?}", ini.elapsed() - leido);
    app.preparar(num("--hoja").map(|n| (n as usize).saturating_sub(1)), num("--zoom"), num("--baja").unwrap_or(0.) as f64, op("--buscar"));
    while app.leyendo() {
        let _ = app.evento(rx.recv().map_err(|e| e.to_string())?);
    }
    // Spelling dictionaries are loaded in another thread while drawing.
    let esperar = |app: &mut App, px: &mut Vec<u32>| -> Result<(), String> {
        app.pintar(px, w, h, e);
        while app.revisando() {
            let _ = app.evento(rx.recv().map_err(|e| e.to_string())?);
            app.pintar(px, w, h, e);
        }
        Ok(())
    };
    esperar(&mut app, &mut px)?;
    if let Some(g) = op("--guion") {
        // Background results (previews, printers) arrive between steps.
        guion(&mut app, g, &mut |a| {
            while let Ok(ev) = rx.try_recv() {
                a.evento(ev);
            }
            // Waits for background work (e.g. reading mail merge data) between steps.
            while a.leyendo() {
                let Ok(x) = rx.recv() else { break };
                a.evento(x);
            }
            a.pintar(&mut px, w, h, e)
        });
        esperar(&mut app, &mut px)?;
        while let Ok(ev) = rx.try_recv() {
            app.evento(ev);
        }
    }
    let t = std::time::Instant::now();
    app.pintar(&mut px, w, h, e);
    let t1 = t.elapsed();
    while app.incompleto() {
        app.pintar(&mut px, w, h, e);
    }
    let t = std::time::Instant::now() - t1;
    app.pintar(&mut px, w, h, e);
    println!("dibujo {t1:.1?}, repetido {:.1?}", t.elapsed() - t1);
    if let Some(s) = app.informe_ortografia() {
        println!("ortografía: {s}");
    }
    if let Some(p) = app.pestanas.first() {
        match &p.vista {
            interfaz::Vista::Error(e) => println!("error: {e}"),
            interfaz::Vista::Ajena(_) => println!("sin vista propia"),
            _ => p.avisos.iter().for_each(|a| println!("aviso: {a}")),
        }
    }
    guardar_png(&px, w, h, salida)
}

/// Opens what was asked for: the launcher, the files in their components, or a component's window.
fn abrir(programa: &str, a: Vec<OsString>, inicio: std::time::Instant) -> Result<(), String> {
    let mut c = Componente::de_programa(programa);
    let aqui = std::env::current_dir().unwrap_or_default();
    let (mut v, mut nuevo, mut opciones) = (vec![], false, true);
    let mut plantillas = false;
    let mut a = a.into_iter();
    while let Some(s) = a.next() {
        match s.to_str().filter(|_| opciones) {
            Some("--") => opciones = false,
            Some("--nuevo" | "--new") => nuevo = true,
            Some("--plantillas" | "--templates") => plantillas = true,
            Some("--componente" | "--component") => {
                let n = a.next().unwrap_or_default();
                c = Componente::de_id(&n.to_string_lossy()).ok_or_else(|| sin_componente(&n.to_string_lossy()))?;
            }
            _ => v.push(aqui.join(s)),
        }
    }
    EN_ESCRITORIO.store(true, Relaxed);
    if c == Componente::Oficina {
        if !v.is_empty() {
            // Only dispatches: the launcher is not needed.
            for (k, g) in reparto::agrupar(v, Componente::Folio) {
                reparto::pasar(k, g)?;
            }
            return Ok(());
        }
        let papel = instancia::ruta(c).map_or(instancia::Papel::Suelta, |r| instancia::papel(&r, &[]));
        let socket = principal(&papel, c);
        return match papel {
            instancia::Papel::Enviado => Ok(()),
            p => ventana::lanzador(tema_guardado(), inicio, socket, |em| escuchar(p, em)),
        };
    }
    let dados = !v.is_empty();
    let mut v = reparto::quedarse(c, v);
    if dados && v.is_empty() && !nuevo && !plantillas {
        return Ok(());
    }
    if nuevo {
        v.push(reparto::NUEVO.into());
    }
    if plantillas {
        v.push(reparto::PLANTILLAS.into());
    }
    let papel = instancia::ruta(c).map_or(instancia::Papel::Suelta, |r| instancia::papel(&r, &v));
    let socket = principal(&papel, c);
    if matches!(papel, instancia::Papel::Enviado) {
        return Ok(());
    }
    std::thread::spawn(|| {
        if let Some(d) = libreoffice::cache() {
            libreoffice::limpiar(&d)
        }
    });
    ventana::componente(c, v, tema_guardado(), inicio, socket, |em| escuchar(papel, em))
}
/// Socket to remove on exit, if this is the main window.
fn principal(p: &instancia::Papel, c: Componente) -> Option<PathBuf> {
    matches!(p, instancia::Papel::Principal(_)).then(|| instancia::ruta(c)).flatten()
}
fn escuchar(p: instancia::Papel, em: Emisor) {
    if let instancia::Papel::Principal(l) = p {
        instancia::atender(l, move |v| {
            let (t, v) = activar::separar(v);
            em(Evento::Abrir(v));
            if let Some(t) = t {
                em(Evento::Activar(t));
            }
        });
    }
}

fn main() {
    let inicio = std::time::Instant::now();
    plataforma::al_empezar();
    let _ = presentacion::TRADUCIR.set(idioma::tr);
    regional::aplicar();
    let mut a = std::env::args_os();
    let programa = a.next().map(|s| plataforma::nombre_programa(&s)).unwrap_or_default();
    let a: Vec<OsString> = a.filter(|s| !plataforma::ajeno(s)).collect();
    let texto: Vec<String> = a.iter().map(|s| s.to_string_lossy().into_owned()).collect();
    let r = match texto.first().map(String::as_str) {
        Some("--ayuda" | "--help" | "-h") => {
            println!("{}", ayuda());
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("RustyOffice {}", apoyo::VERSION);
            Ok(())
        }
        Some("--captura") => captura(&texto[1..]),
        Some("--pdf") => a_pdf(&texto[1..]),
        Some("--componentes") => {
            componente::TODOS.iter().for_each(|c| println!("{}", c.id()));
            Ok(())
        }
        Some("--paquete") => paquete::generar(&texto[1..]),
        Some("--escritorio") => match (texto.get(1).and_then(|c| Componente::de_id(c)), texto.get(2)) {
            (Some(c), Some(p)) => {
                print!("{}", componente::escritorio(c, p));
                Ok(())
            }
            _ => Err(ayuda().into()),
        },
        _ => abrir(&programa, a, inicio),
    };
    plataforma::al_salir();
    if let Err(e) = r {
        eprintln!("{}: {e}", Componente::Oficina.id());
        std::process::exit(1);
    }
}
