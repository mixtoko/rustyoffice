//! Oficina: visor rápido de documentos de Word y Excel.
mod arrastre;
mod campo;
mod instancia;
mod interfaz;
mod libreoffice;
mod texto;
mod ventana;
mod vista_hoja;
mod vista_word;

use interfaz::{App, Emisor, Evento};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// x, y, ancho y alto en píxeles lógicos.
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

pub static ES_PRINCIPAL: AtomicBool = AtomicBool::new(false);

fn ajuste_tema() -> Option<PathBuf> {
    let d = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    d.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).map(|d| d.join("oficina/tema"))
}
fn guardar_tema(oscuro: bool) {
    if let Some(p) = ajuste_tema() {
        let _ = p.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(p, if oscuro { "oscuro\n" } else { "claro\n" });
    }
}
fn tema_guardado() -> Option<bool> {
    match std::fs::read_to_string(ajuste_tema()?).ok()?.trim() {
        "oscuro" => Some(true),
        "claro" => Some(false),
        _ => None,
    }
}
/// Pregunta al escritorio si prefiere el tema oscuro.
fn tema_del_sistema() -> Option<bool> {
    let s = std::process::Command::new("busctl")
        .args(["--user", "--timeout=2", "call", "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop"])
        .args(["org.freedesktop.portal.Settings", "Read", "ss", "org.freedesktop.appearance", "color-scheme"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&s.stdout);
    Some(t.split_whitespace().last()? == "1")
}

const AYUDA: &str = "Uso: oficina [archivo...]
Abre y edita documentos de Word (.docx) y Excel (.xlsx, .csv), y enseña
presentaciones de PowerPoint (.pptx).

  --captura ARCHIVO SALIDA.png [--tam ANxAL] [--escala E] [--zoom Z] [--hoja N]
            [--baja PX] [--buscar TEXTO] [--oscuro] [--guion PASOS]
            dibuja la ventana en una imagen sin abrirla
            (ARCHIVO puede ser +xlsx, +docx o +pptx, uno nuevo)
  --pdf ARCHIVO SALIDA.pdf
            pasa un documento a PDF sin abrir la ventana
  --ayuda   muestra esto";

/// Pulsaciones para las capturas: `c:x,y` clic, `d:` doble, `r:` derecho, `m:` mover,
/// `t:texto`, `k:Tecla` o `k:^z` (`+` es Mayús), separadas por `|`; `s:x,y` es clic con Mayús
/// y `a:x,y,x2,y2` arrastra (`A:` con Mayús).
fn guion(app: &mut App, g: &str, pintar: &mut dyn FnMut(&mut App)) {
    use interfaz::{Mods, Tecla};
    let n = Mods::default();
    for p in g.split('|') {
        let Some((k, v)) = p.split_once(':') else { continue };
        let xy = v.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?)));
        pintar(app);
        match (k.trim(), xy) {
            ("c" | "d", Some((x, y))) => {
                app.mover(x, y);
                app.pulsar(x, y, n, if k.trim() == "d" { 2 } else { 1 });
                app.soltar(x, y);
            }
            ("r", Some((x, y))) => app.pulsar_derecho(x, y),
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
            ("t", _) => v.chars().for_each(|c| {
                app.tecla(Tecla::Letra(c.to_lowercase().next().unwrap_or(c)), n, Some(&c.to_string()));
            }),
            ("k", _) => {
                let (ctrl, mayus) = (v.contains('^'), v.contains('+'));
                let t = match v.trim_start_matches(['^', '+']) {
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
                    "AvPag" => Tecla::AvPag,
                    "RePag" => Tecla::RePag,
                    o => Tecla::Letra(o.chars().next().unwrap_or(' ')),
                };
                app.tecla(t, Mods { ctrl, mayus, ..n }, None);
            }
            _ => {}
        }
    }
}

fn a_pdf(a: &[String]) -> Result<(), String> {
    let (archivo, salida) = (a.first().ok_or(AYUDA)?, a.get(1).ok_or(AYUDA)?);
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

fn captura(a: &[String]) -> Result<(), String> {
    let (archivo, salida) = (a.first().ok_or(AYUDA)?, a.get(1).ok_or(AYUDA)?);
    let op = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).map(String::as_str);
    let num = |n: &str| op(n).and_then(|s| s.parse::<f32>().ok());
    let (w, h) = op("--tam").and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or((1180usize, 800usize));
    let (w, h) = (w.clamp(50, 8000), h.clamp(50, 8000));
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let em: Emisor = Arc::new(move |e| {
        let _ = tx.lock().map(|t| t.send(e));
    });
    let mut app = App::nueva(em, a.iter().any(|x| x == "--oscuro"));
    match archivo.as_str() {
        "+xlsx" => app.nuevo_libro(),
        "+docx" => app.nuevo_documento(),
        "+pptx" => app.nueva_presentacion(),
        _ => app.abrir(archivo.into()),
    }
    while app.leyendo() {
        let _ = app.evento(rx.recv().map_err(|e| e.to_string())?);
    }
    let mut px = vec![0u32; w * h];
    let e = num("--escala").unwrap_or(1.);
    app.pintar(&mut px, w, h, e);
    app.preparar(num("--hoja").map(|n| (n as usize).saturating_sub(1)), num("--zoom"), num("--baja").unwrap_or(0.) as f64, op("--buscar"));
    while app.leyendo() {
        let _ = app.evento(rx.recv().map_err(|e| e.to_string())?);
    }
    if let Some(g) = op("--guion") {
        guion(&mut app, g, &mut |a| a.pintar(&mut px, w, h, e));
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
    let p = &app.pestanas[0];
    match &p.vista {
        interfaz::Vista::Error(e) => println!("error: {e}"),
        interfaz::Vista::Ajena(_) => println!("sin vista propia"),
        _ => p.avisos.iter().for_each(|a| println!("aviso: {a}")),
    }
    let b: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    image::save_buffer(salida, &b, w as u32, h as u32, image::ExtendedColorType::Rgb8).map_err(|e| e.to_string())
}

fn main() {
    let inicio = std::time::Instant::now();
    // SAFETY: todavía no hay otros hilos. Pocas arenas: menos memoria retenida.
    unsafe { libc::mallopt(libc::M_ARENA_MAX, 2) };
    let a: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let texto: Vec<String> = a.iter().map(|s| s.to_string_lossy().into_owned()).collect();
    let r = match texto.first().map(String::as_str) {
        Some("--ayuda" | "--help" | "-h") => {
            println!("{AYUDA}");
            Ok(())
        }
        Some("--captura") => captura(&texto[1..]),
        Some("--pdf") => a_pdf(&texto[1..]),
        _ => {
            let aqui = std::env::current_dir().unwrap_or_default();
            let v: Vec<PathBuf> = a.iter().filter(|s| *s != "--").map(|s| aqui.join(s)).collect();
            let papel = instancia::ruta().map_or(instancia::Papel::Suelta, |r| instancia::papel(&r, &v));
            if matches!(papel, instancia::Papel::Enviado) {
                return;
            }
            std::thread::spawn(|| {
                if let Some(d) = libreoffice::cache() {
                    libreoffice::limpiar(&d)
                }
            });
            ventana::ejecutar(v, tema_guardado(), inicio, |em| {
                if let instancia::Papel::Principal(l) = papel {
                    ES_PRINCIPAL.store(true, Relaxed);
                    instancia::atender(l, move |v| em(Evento::Abrir(v)));
                }
            })
        }
    };
    if let Err(e) = r {
        eprintln!("oficina: {e}");
        std::process::exit(1);
    }
}
