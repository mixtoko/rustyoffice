//! RustyOffice: a fast document suite. A single program for RustyWriter, RustyCalc, RustyImpress and the launcher.
//! Built as a library (optimised for size) that crates/rustyoffice links into the program.
#[macro_use]
mod lang;
mod activation;
mod a11y;
mod settings;
mod screens;
mod support;
#[cfg(all(unix, not(target_os = "macos")))]
mod dnd;
#[cfg(all(unix, not(target_os = "macos")))]
mod clipboard;
mod clip;
mod text_field;
mod typed_past;
mod component;
mod embedded;
mod encrypted;
mod file_link;
mod file_lock;
mod formats;
mod instance;
mod kept;
mod ui;
mod launcher;
mod libreoffice;
mod misnamed;
mod modify;
mod outside;
mod package;
mod pdf_open;
mod master;
#[cfg(not(feature = "typing"))]
mod mcp;
#[cfg(feature = "typing")]
pub mod mcp;
mod templates;
mod platform;
mod player;
mod recorder;
mod movie;
mod recent;
mod recovery;
mod regional;
mod rtf;
mod said_kind;
mod save_filters;
mod dispatch;
#[cfg(test)]
mod ui_symbols;
mod text;
#[cfg(not(feature = "typing"))]
mod updates;
#[cfg(feature = "typing")]
pub mod updates;
mod window;
#[cfg(all(unix, not(target_os = "macos")))]
mod x11_clipboard;
mod sheet_view;
mod speaker;
mod word_view;
#[cfg(feature = "typing")]
pub use ui::typing;

use component::Component;
use ui::{App, EventSender, Event};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// Prints to stdout, ignoring a closed pipe (`rustyoffice --help | head -2` must not panic).
macro_rules! say {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout().lock(), $($t)*);
    }};
}
/// Like `say!` without the newline.
macro_rules! say_raw {
    ($($t:tt)*) => {{
        use std::io::Write as _;
        let _ = write!(std::io::stdout().lock(), $($t)*);
    }};
}

/// x, y, width and height in logical pixels.
pub type Rect = [f32; 4];
pub fn inside(c: Rect, x: f32, y: f32) -> bool {
    x >= c[0] && x < c[0] + c[2] && y >= c[1] && y < c[1] + c[3]
}

pub struct Theme {
    pub background: u32,
    pub bar: u32,
    pub field: u32,
    pub over: u32,
    pub line: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    /// Behind white text: the main buttons.
    pub button: u32,
    pub workspace: u32,
    pub sheet_border: u32,
    pub active_header: u32,
    /// Handles of the scroll bars and edges of the fields.
    pub handle: u32,
    pub warning: u32,
}
pub const LIGHT: Theme = Theme {
    background: 0xDFE3E8,
    bar: 0xF5F6F8,
    field: 0xFFFFFF,
    over: 0xE3E7EC,
    line: 0xCBD0D7,
    text: 0x1F2328,
    muted: 0x5C646F,
    accent: 0x1A6FD4,
    button: 0x1A6FD4,
    workspace: 0xE6E8EB,
    sheet_border: 0xC3C8CE,
    active_header: 0xD3E3F8,
    handle: 0x898E95,
    warning: 0xFCE8B2,
};
pub const DARK: Theme = Theme {
    background: 0x15181C,
    bar: 0x22262B,
    field: 0x1A1D21,
    over: 0x31363D,
    line: 0x3B4149,
    text: 0xE6E9ED,
    muted: 0xA9B2BE,
    accent: 0x3E8EF0,
    button: 0x3476C8,
    workspace: 0x2B2F35,
    sheet_border: 0x15181C,
    active_header: 0x2C4566,
    handle: 0x67717E,
    warning: 0x5E4A14,
};

/// There is a real window: recent files are recorded, other components are opened and `outside` lets through.
/// Screenshots, PDF export and tests touch none of that.
pub static IN_DESKTOP_SESSION: AtomicBool = AtomicBool::new(false);

fn theme_setting_path() -> Option<PathBuf> {
    #[cfg(test)]
    return settings::HERE.with_borrow(|d| d.as_ref().map(|d| d.join("tema")));
    #[cfg(not(test))]
    platform::base_config().map(|d| component::folder(&d).join("tema"))
}
fn save_theme(dark: bool) {
    if let Some(p) = theme_setting_path() {
        // The file also keeps other settings (the donate banner): only this line changes.
        let Ok(old) = settings::kept_text(&p, 64 << 10) else { return };
        let _ = settings::write_atomic(&p, support::replace_setting(&old, |l| l == "oscuro" || l == "claro", if dark { "oscuro" } else { "claro" }).as_bytes());
    }
}
/// Reads the settings file once at startup: the theme, and whether the donate banner shows.
fn saved_theme() -> Option<bool> {
    let t = theme_setting_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    support::read_settings(&t);
    let a = settings::current();
    ui::offer::read_settings(&a);
    updates::read_settings(&a);
    t.lines().find_map(|l| match l.trim() {
        "oscuro" => Some(true),
        "claro" => Some(false),
        _ => None,
    })
}
/// Asks the desktop whether it prefers the dark theme.
fn system_theme() -> Option<bool> {
    platform::dark_theme()
}

const HELP_ES: &str = "Uso: rustyoffice [archivo...]
       rustywriter | rustycalc | rustyimpress | rustydraw [--new] [archivo...]
Sin archivos, rustyoffice abre el lanzador; con archivos, lleva cada uno a
su componente: RustyWriter (textos), RustyCalc (hojas de cálculo),
RustyImpress (presentaciones) o RustyDraw (dibujos). Todos son este mismo
programa.

  --component C
            rustywriter, rustycalc, rustyimpress, rustydraw o rustyoffice, en vez del
            nombre del programa
  --new     empieza con un documento en blanco
  --templates
            empieza con la galería de plantillas
  --pdf ARCHIVO SALIDA.pdf
            pasa un documento a PDF sin abrir la ventana
  --convert ARCHIVO SALIDA
            guarda un documento en el formato de la extensión de SALIDA (.odt,
            .xlsx, .csv, .pdf…; .mp4, .webm o .gif de una presentación) sin
            abrir la ventana
  --mcp [--folder CARPETA]... [--read-only]
            atiende por la entrada y la salida estándar a un agente de IA (Model
            Context Protocol), que solo llega a esas carpetas; con --read-only no
            puede escribir en ellas
  --version muestra la versión
  --help    muestra esto

Para desarrollo y paquetes:
  --screenshot ARCHIVO SALIDA.png [--component C] [--size ANxAL] [--scale E]
            [--zoom Z] [--sheet N] [--scroll PX] [--find TEXTO] [--dark]
            [--script PASOS] [--donation-banner] [--ribbon-offer] [--recover]
            [--updates ask|found|urgent|install]
            dibuja la ventana en una imagen sin abrirla (ARCHIVO puede ser
            +xlsx, +docx, +pptx u +odg, uno nuevo, o - para ninguno; con --component
            rustyoffice, el lanzador; --donation-banner enseña el aviso de
            donativos del arranque, --ribbon-offer la pregunta de la cinta, y --updates
            la de las versiones nuevas o el aviso de una)
  --desktop-entry C PROGRAMA
            escribe el .desktop del componente (lo usa install.sh)
  --components
            lista los componentes (lo usa install.sh)
  --package plist|inno|wix|extensions|metainfo [VERSIÓN]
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
  --convert FILE OUTPUT
            save a document in the format of OUTPUT's extension (.odt, .xlsx,
            .csv, .pdf…; .mp4, .webm or .gif of a presentation) without opening
            a window
  --mcp [--folder FOLDER]... [--read-only]
            serve an AI agent through standard input and output (Model Context
            Protocol); it only reaches those folders, and with --read-only it
            cannot write in them
  --version show the version
  --help    show this

For development and packaging:
  --screenshot FILE OUTPUT.png [--component C] [--size WxH] [--scale S]
            [--zoom Z] [--sheet N] [--scroll PX] [--find TEXT] [--dark]
            [--script STEPS] [--donation-banner] [--ribbon-offer] [--recover]
            [--updates ask|found|urgent|install]
            draw the window into an image without opening it (FILE can be
            +xlsx, +docx, +pptx or +odg for a new one, or - for none; with
            --component rustyoffice, the launcher; --donation-banner shows the
            donation banner, --ribbon-offer the question about the ribbon, and
            --updates the one about new versions or the notice of one)
  --desktop-entry C PROGRAM
            write the component's .desktop file (used by install.sh)
  --components
            list the components (used by install.sh)
  --package plist|inno|wix|extensions|metainfo [VERSION]
            metadata for the macOS, Windows and Linux packages";

/// Old Spanish spellings of the flags, still accepted: scripts, installed `.desktop` files and
/// the 0.1.0-alpha packages use them. `--help` shows only the English ones.
const FLAG_ALIASES: &[(&str, &str)] = &[
    ("--ayuda", "--help"),
    ("--captura", "--screenshot"),
    ("--componente", "--component"),
    ("--componentes", "--components"),
    ("--escritorio", "--desktop-entry"),
    ("--paquete", "--package"),
    ("--nuevo", "--new"),
    ("--plantillas", "--templates"),
    ("--tam", "--size"),
    ("--escala", "--scale"),
    ("--hoja", "--sheet"),
    ("--baja", "--scroll"),
    ("--buscar", "--find"),
    ("--oscuro", "--dark"),
    ("--guion", "--script"),
    ("--aviso", "--donation-banner"),
    ("--recuperar", "--recover"),
];
/// Replaces the Spanish flag spellings with the English ones, up to a `--`.
fn english_flags(a: Vec<OsString>) -> Vec<OsString> {
    let mut options = true;
    a.into_iter()
        .map(|s| {
            if !options {
                return s;
            }
            if s == "--" {
                options = false;
            }
            match FLAG_ALIASES.iter().find(|(es, _)| s == *es) {
                Some((_, en)) => (*en).into(),
                None => s,
            }
        })
        .collect()
}

fn without_component(n: &str) -> String {
    if lang::english() { format!("no component named {n}") } else { format!("no hay ningún componente {n}") }
}
/// Usage text in the interface language.
fn help() -> &'static str {
    if lang::english() { HELP } else { HELP_ES }
}

/// Input steps for screenshots: `c:x,y` click, `d:` double click, `T:` triple click, `r:` right click, `m:` move,
/// `t:text`, `k:Key` or `k:^z` (`+` is Shift; key names in English, the old Spanish ones also work), `w:ms` (wait for background work), separated by `|`; `s:x,y` is a Shift click, `+:x,y` a Ctrl click
/// and `a:x,y,x2,y2` drags (`A:` with Shift, `C:` with Ctrl, `L:` with Alt, `M:` with Shift and Alt); `l:x,y` is an Alt click. `o:templates`, `o:preferences` or
/// `o:save-template` open the common dialogs; `o:compare=FILE` and `o:combine=FILE` do it with a file.
/// `z:dy` or `z:dx,dy` turns the wheel where the mouse is, in pixels (down is positive; `z:^` with Ctrl, `z:+` with Shift).
/// `n:NAME` clicks what a screen reader calls so (`N:`, the last one); `n:?` says what there is to
/// click, and `o:File > ?` the orders of all the menus (a menu that exists, by its Spanish name);
/// `f:FILE` answers the file dialog that the last step asked for (or opens the file, with none;
/// several with `;`), `P:FILE`
/// saves the window as it is now, `h:FILE` leaves in the clipboard a web page as a browser would
/// (its plain text, in the same name with `.txt`), and `V:FILE` the slide show's own window, as with a second screen.
///
/// Returns how many steps asked for something that is not there; each is told as it is found.
fn script<P: window::Screen>(app: &mut P, g: &str, paint: &mut dyn FnMut(&mut P, Option<(&str, bool)>) -> Option<ui::WindowCommand>) -> usize {
    use ui::{Mods, Key, WindowCommand};
    let n = Mods::default();
    // `n:` needs what a screen reader sees.
    a11y::set_on(g.contains("n:") || g.contains("N:"));
    // A fake clipboard with every format, to test copy and paste.
    let mut clipboard = clip::Memory::default();
    // The file dialog somebody is waiting for.
    let mut dialog = None::<WindowCommand>;
    // Latency of each step until it is drawn, for the bench (tools/bench.sh).
    let mut lat: Vec<std::time::Duration> = vec![];
    let mut t = None::<std::time::Instant>;
    let mut missed = 0;
    for (i, p) in g.split('|').enumerate() {
        let mut miss = |what: String| {
            missed += 1;
            eprintln!("step {}, {p:?}: {what}", i + 1);
        };
        let Some((k, v)) = p.split_once(':') else {
            // A bar at the end leaves an empty one.
            if !p.trim().is_empty() {
                miss("a step is a letter, a colon and what goes with it".into());
            }
            continue;
        };
        let xy = v.split_once(',').and_then(|(a, b)| Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?)));
        if let Some(o) = paint(app, None) {
            // Asked for by work that ended in the background.
            say!("asks for {o:?}");
            dialog = Some(o);
        }
        lat.extend(t.map(|t| t.elapsed()));
        t = Some(std::time::Instant::now());
        let o = match (k.trim(), xy) {
            ("c" | "d" | "T", Some((x, y))) => {
                app.move_to(x, y);
                let o = app.press(x, y, n, match k.trim() {
                    "T" => 3,
                    "d" => 2,
                    _ => 1,
                });
                o.or(app.release(x, y))
            }
            ("r", Some((x, y))) => {
                app.right_click(x, y);
                None
            }
            ("o", _) => {
                let o = app.order(v);
                if let Some(names) = app.unknown_order() {
                    if v.ends_with('?') {
                        names.iter().for_each(|n| say!("order: {n}"));
                        continue;
                    }
                    miss(format!("there is no such order here{}", nearest(v, names.into_iter())));
                }
                o
            }
            ("n" | "N", _) => {
                // By the name a screen reader says; `N` is the last one with it.
                let t = app.access_tree();
                if v == "?" {
                    for (_, n) in t.nodes.iter().filter(|n| n.1.bounds().is_some()) {
                        let b = n.bounds().unwrap_or_default();
                        say!("control: {:?}\t{}\t{}\t{:.0},{:.0},{:.0},{:.0}", n.role(), n.label().unwrap_or_default(), n.value().unwrap_or_default(), b.x0, b.y0, b.x1, b.y1);
                    }
                    continue;
                }
                let named = |n: &&(accesskit::NodeId, accesskit::Node)| n.1.label().or(n.1.value()).is_some_and(|l| l.trim_start_matches(['✓', ' ']) == v || l.rsplit_once(": ").is_some_and(|x| x.1 == v));
                let mut found = t.nodes.iter().filter(named).filter_map(|n| n.1.bounds());
                match if k.trim() == "N" { found.last() } else { found.next() } {
                    Some(r) => {
                        let (x, y) = (((r.x0 + r.x1) / 2.) as f32, ((r.y0 + r.y1) / 2.) as f32);
                        app.move_to(x, y);
                        let o = app.press(x, y, n, 1);
                        o.or(app.release(x, y))
                    }
                    None => {
                        let names = t.nodes.iter().filter_map(|n| n.1.label().or(n.1.value())).map(|l| l.trim_start_matches(['✓', ' ']).to_string());
                        miss(format!("nothing is called {v:?}{}", nearest(v, names)));
                        None
                    }
                }
            }
            ("f", _) => {
                let f = std::path::PathBuf::from(v);
                app.handle_event(match dialog.take() {
                    Some(WindowCommand::SaveAs { id, purpose, .. }) => purpose.answer(id, Some(f)),
                    Some(WindowCommand::Image(id)) => ui::Event::Image(id, f),
                    Some(WindowCommand::Media(id) | WindowCommand::Sound(id)) => ui::Event::Media(id, f),
                    Some(WindowCommand::Files(id, what)) => ui::Event::Files(id, what, v.split(';').map(Into::into).collect()),
                    Some(WindowCommand::Certificate { id, .. }) => ui::Event::Signatures(id, ui::signing::Message::Certificate(f)),
                    Some(WindowCommand::Merge(r)) => ui::merge_file(r, f),
                    Some(WindowCommand::Compare { id, task, .. }) => ui::compare_file(id, task, f),
                    _ => ui::Event::Open(vec![f]),
                })
            }
            ("P" | "V", _) => {
                paint(app, Some((v, k.trim() == "V")));
                None
            }
            ("h", _) => {
                let text = std::fs::read_to_string(PathBuf::from(v).with_extension("txt")).unwrap_or_default();
                let page = clip::Ready(clip::HTML, Arc::new(std::fs::read(v).unwrap_or_default()));
                clipboard = clip::Memory(Some(clip::Offer::new(text, Some(Arc::new(page)))));
                None
            }
            ("s", Some((x, y))) => {
                app.move_to(x, y);
                let o = app.press(x, y, Mods { shift: true, ..n }, 1);
                o.or(app.release(x, y))
            }
            ("+", Some((x, y))) => {
                app.move_to(x, y);
                let o = app.press(x, y, Mods { ctrl: true, ..n }, 1);
                o.or(app.release(x, y))
            }
            ("l", Some((x, y))) => {
                app.move_to(x, y);
                let o = app.press(x, y, Mods { alt: true, ..n }, 1);
                o.or(app.release(x, y))
            }
            ("a" | "A" | "C" | "L" | "M", _) => {
                let v: Vec<f32> = v.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                if let [x0, y0, x1, y1] = v[..] {
                    app.move_to(x0, y0);
                    let k = k.trim();
                    app.press(x0, y0, Mods { shift: matches!(k, "A" | "M"), ctrl: k == "C", alt: matches!(k, "L" | "M") }, 1);
                    for i in 1..=8 {
                        let t = i as f32 / 8.;
                        app.move_to(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                    }
                    app.release(x1, y1)
                } else {
                    miss("it takes four numbers: from x,y to x,y".into());
                    None
                }
            }
            ("m", Some((x, y))) => {
                app.move_to(x, y);
                None
            }
            ("z", _) => {
                let d = v.trim_start_matches(['^', '+', '!']);
                let mods = &v[..v.len() - d.len()];
                let (dx, dy) = d.split_once(',').unwrap_or(("0", d));
                if let (Ok(dx), Ok(dy)) = (dx.trim().parse(), dy.trim().parse()) {
                    app.wheel(dx, dy, Mods { ctrl: mods.contains('^'), shift: mods.contains('+'), alt: mods.contains('!') });
                }
                None
            }
            ("w", _) => {
                std::thread::sleep(std::time::Duration::from_millis(v.trim().parse().unwrap_or(200).min(10_000)));
                // As the window does with what waits for the pointer to rest.
                app.rested();
                None
            }
            ("t", _) => v.chars().fold(None, |o, c| app.key(Key::Char(c.to_lowercase().next().unwrap_or(c)), n, Some(&c.to_string())).or(o)),
            ("k", _) => {
                let (ctrl, shift) = (v.contains('^'), v.contains('+'));
                // `!` before the key: with Alt.
                let alt = v.starts_with('!') || v.starts_with("^!") || v.starts_with("+!");
                let name = v.trim_start_matches(['^', '+', '!']);
                match key_named(name) {
                    Some(t) => app.key(t, Mods { ctrl, shift, alt }, None),
                    None => {
                        miss(format!("there is no such key{}", nearest(name, KEYS.iter().map(|k| k.0.to_string()))));
                        None
                    }
                }
            }
            ("c" | "d" | "T" | "r" | "s" | "+" | "l" | "m", None) => {
                miss("it takes two numbers: x,y".into());
                None
            }
            _ => {
                miss("there is no such step: they are c d T r s + l m a A C L M z w t k o n N f h P V".into());
                None
            }
        };
        match o {
            Some(WindowCommand::Copy(s)) => {
                let extra = app.take_extra();
                if !s.is_empty() || extra.is_some() {
                    clipboard = clip::Memory(Some(clip::Offer::new(s, extra)));
                }
            }
            Some(WindowCommand::Paste) => app.paste_from(&mut clipboard),
            Some(WindowCommand::ActivationToken) => {
                app.with_token();
            }
            Some(o) => {
                say!("asks for {o:?}");
                dialog = Some(o);
            }
            None => {}
        }
    }
    if let Some(t) = t {
        paint(app, None);
        lat.push(t.elapsed());
        let ms = |d: std::time::Duration| d.as_secs_f64() * 1e3;
        let max = lat.iter().copied().max().unwrap_or_default();
        say!("steps {}, mean {:.2} ms, max {:.2} ms", lat.len(), lat.iter().map(|d| ms(*d)).sum::<f64>() / lat.len() as f64, ms(max));
        // Every step, to find the slow one.
        if std::env::var_os("RUSTYOFFICE_SCRIPT_STEPS").or_else(|| std::env::var_os("GUION_PASOS")).is_some() {
            say!("each step (ms): {}", lat.iter().map(|d| format!("{:.2}", ms(*d))).collect::<Vec<_>>().join(" "));
        }
    }
    missed
}
/// What a script that asked for something that is not there ends with, once the image is written.
fn script_ended(missed: usize) -> Result<(), String> {
    if missed == 0 { Ok(()) } else { Err(format!("steps of the script that did nothing: {missed}")) }
}
/// The keys that have a name in a script; the others are their letter.
const KEYS: &[(&str, ui::Key)] = {
    use ui::Key::*;
    &[
        ("Enter", Enter), ("Intro", Enter), ("Tab", Tab), ("Esc", Esc), ("Left", Left), ("Izq", Left), ("Right", Right), ("Der", Right), ("Up", Up), ("Arr", Up), ("Down", Down), ("Aba", Down),
        ("Home", Home), ("Inicio", Home), ("End", End), ("Fin", End), ("Backspace", Backspace), ("Borrar", Backspace), ("Delete", Delete), ("Supr", Delete), ("PageDown", PageDown), ("AvPag", PageDown),
        ("PageUp", PageUp), ("RePag", PageUp), ("Menu", ContextMenu), ("Insert", Insert), ("F1", F1), ("F2", F2), ("F3", F3), ("F4", F4), ("F5", F5), ("F6", F6), ("F7", F7), ("F8", F8), ("F9", F9), ("F10", F10), ("F11", F11), ("F12", F12),
    ]
};
fn key_named(s: &str) -> Option<ui::Key> {
    let mut c = s.chars();
    match (c.next(), c.next()) {
        (Some(c), None) => Some(ui::Key::Char(c)),
        _ => KEYS.iter().find(|k| k.0 == s).map(|k| k.1),
    }
}
/// The name that looks most like one that is not there, to say it.
fn nearest(s: &str, names: impl Iterator<Item = String>) -> String {
    let s: Vec<char> = s.trim().to_lowercase().chars().take(200).collect();
    let far = |t: &str| {
        let mut row: Vec<usize> = (0..=s.len()).collect();
        for (i, c) in t.to_lowercase().chars().take(200).enumerate() {
            let mut before = std::mem::replace(&mut row[0], i + 1);
            for (j, d) in s.iter().enumerate() {
                let here = row[j + 1];
                row[j + 1] = (before + (c != *d) as usize).min(here + 1).min(row[j] + 1);
                before = here;
            }
        }
        row[s.len()]
    };
    names.filter(|n| !n.trim().is_empty()).min_by_key(|n| far(n)).map_or(String::new(), |n| format!("; the nearest is {n:?}"))
}

/// `--pdf` and `--convert`.
fn to_file(a: &[String], pdf: bool) -> Result<(), String> {
    let (file, output) = (a.first().ok_or(help())?, a.get(1).ok_or(help())?);
    if pdf {
        keeps_documents(output, &[b"%PDF"])?;
    }
    remember_fonts(true);
    let lost = convert(file.as_ref(), output.as_ref(), pdf)?;
    if !lost.is_empty() {
        eprintln!("{}", trf!("Puede faltar algo: {}", formats::joined(&lost)));
    }
    Ok(())
}

/// A document in a window that nobody sees, read whole, and where what it does afterwards is told.
fn opened(file: &std::path::Path) -> Result<(App, std::sync::mpsc::Receiver<Event>), String> {
    settings::keep_in_memory();
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let em: EventSender = Arc::new(move |e| {
        let _ = tx.lock().map(|t| t.send(e));
    });
    let mut app = App::fresh(em, false);
    app.unseen = true;
    app.open(file.into());
    // Nobody can be asked how to read a CSV that leaves doubts: it is read as it seems to be.
    app.accept_csv();
    while app.is_loading() {
        let _ = app.handle_event(rx.recv().map_err(|e| e.to_string())?);
    }
    match app.tabs.first().map(|p| &p.view) {
        Some(ui::View::Error(e) | ui::View::Foreign(e)) => Err(e.clone()),
        Some(_) => Ok((app, rx)),
        None => Err("No se ha podido abrir".into()),
    }
}
/// Writes a file in the format of `output`: a PDF goes through the print engine, the rest through
/// Save As. Returns what that format could not take.
pub fn convert(file: &std::path::Path, output: &std::path::Path, pdf: bool) -> Result<Vec<String>, String> {
    converted(file, output, pdf, false)
}
/// A PDF with the columns of a workbook as wide as on screen. LibreOffice prints them so, and Excel
/// somewhat wider; and with no form fields, whose text is not in the page: this is to compare the pages of both programs.
pub fn pdf_as_on_screen(file: &std::path::Path, output: &std::path::Path) -> Result<Vec<String>, String> {
    converted(file, output, true, true)
}
fn converted(file: &std::path::Path, output: &std::path::Path, pdf: bool, on_screen: bool) -> Result<Vec<String>, String> {
    let output = std::path::absolute(output).map_err(|e| e.to_string())?;
    // Before a presentation is drawn whole to be a video, and in words that say what happens.
    if let Some(d) = output.parent().filter(|d| !d.is_dir()) {
        return Err(trf!("No existe la carpeta {}", d.display()));
    }
    let pdf = pdf || output.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let (mut app, rx) = opened(file)?;
    wait_signatures(&mut app, &rx);
    if let Some(s) = app.signatures_summary() {
        eprintln!("{s}");
    }
    if !pdf {
        return app.convert_to(&output);
    }
    if app.has_redaction_marks() {
        eprintln!("{}", lang::tr("Aviso: el documento tiene texto marcado para censurar, y en este PDF no se tapa"));
    }
    if on_screen {
        app.measured_columns();
    }
    app.export(output.clone(), !on_screen);
    while app.is_loading() {
        let _ = app.handle_event(rx.recv().map_err(|e| e.to_string())?);
    }
    if let Some(n) = app.export_was_cut() {
        eprintln!("{n}");
    }
    app.result().map(|_| vec![])
}

/// Waits, a minute at most, for the check of the signatures of the files just read.
fn wait_signatures(app: &mut App, rx: &std::sync::mpsc::Receiver<ui::Event>) {
    while app.signatures_pending() {
        match rx.recv_timeout(std::time::Duration::from_secs(60)) {
            Ok(e) => {
                let _ = app.handle_event(e);
            }
            Err(_) => break,
        }
    }
}

fn save_png(px: &[u32], w: usize, h: usize, output: &str) -> Result<(), String> {
    let b = render::canvas::rgb8(px);
    let kind = image::ExtendedColorType::Rgb8;
    let jpeg = [".jpg", ".jpeg"].iter().any(|e| output.to_ascii_lowercase().ends_with(e));
    let b = if jpeg { render::image_write::jpeg(&b, w as u32, h as u32, kind, 75) } else { render::image_write::png(&b, w as u32, h as u32, kind) };
    std::fs::write(output, b.unwrap_or_default()).map_err(|e| e.to_string())
}

/// Whether `output` can be written: with the two files the other way round, a document would be lost
/// under its own picture. Over nothing, an empty file or one that starts as `kinds` do, it can.
fn keeps_documents(output: &str, kinds: &[&[u8]]) -> Result<(), String> {
    use std::io::Read;
    if !std::fs::metadata(output).is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Ok(());
    }
    let mut b = vec![];
    let _ = std::fs::File::open(output).and_then(|f| f.take(8).read_to_end(&mut b));
    if kinds.iter().any(|k| b.starts_with(k)) {
        return Ok(());
    }
    Err(trf!("{} ya existe y es otra clase de archivo: no se sobrescribe. El documento va primero y el resultado después.", output))
}

fn screenshot(a: &[String]) -> Result<(), String> {
    let (file, output) = (a.first().ok_or(help())?, a.get(1).ok_or(help())?);
    keeps_documents(output, &[b"\x89PNG", b"\xff\xd8\xff"])?;
    settings::keep_in_memory();
    let op = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).map(String::as_str);
    let num = |n: &str| op(n).and_then(|s| s.parse::<f32>().ok());
    let c = match op("--component") {
        Some(s) => Component::from_id(s).ok_or_else(|| without_component(s))?,
        None => Component::Office,
    };
    let launcher = c == Component::Office && op("--component").is_some();
    let default = if launcher { (760, 480) } else { (1180usize, 800usize) };
    let (w, h) = op("--size").and_then(|s| s.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))).unwrap_or(default);
    let (w, h) = (w.clamp(50, 8000), h.clamp(50, 8000));
    let (tx, rx) = std::sync::mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let em: EventSender = Arc::new(move |e| {
        let _ = tx.lock().map(|t| t.send(e));
    });
    let dark = a.iter().any(|x| x == "--dark");
    let e = num("--scale").unwrap_or(1.) * settings::ui_scale();
    // Off by default, so screenshots and click coordinates stay the same.
    support::show_at_start(a.iter().any(|x| x == "--donation-banner"));
    updates::show_at_start(op("--updates"));
    ui::offer::show_at_start(a.iter().any(|x| x == "--ribbon-offer"));
    if launcher {
        use window::Screen;
        let t = std::time::Instant::now();
        let mut l = launcher::Launcher::new(em, dark);
        // Waits to learn which recent files are still in place.
        if let Ok(ev) = rx.recv_timeout(std::time::Duration::from_secs(5)) {
            l.handle_event(ev);
        }
        let mut px = vec![0u32; w * h];
        l.paint(&mut px, w, h, e);
        say!("launcher ready in {:.1?}", t.elapsed());
        let mut missed = 0;
        if let Some(g) = op("--script") {
            missed = script(&mut l, g, &mut |l, _| {
                l.paint(&mut px, w, h, e);
                None
            });
        }
        l.paint(&mut px, w, h, e);
        save_png(&px, w, h, output)?;
        return script_ended(missed);
    }
    let mut app = App::fresh(em, dark);
    app.suite.component = c;
    if a.iter().any(|x| x == "--recover") {
        app.start_recovery();
    }
    if let Some(s) = updates::example_sign() {
        app.updates_sign(s);
        app.updates_sign_due();
    }
    let begin = std::time::Instant::now();
    match file.as_str() {
        "+xlsx" => app.new_workbook(),
        "+docx" => app.new_document(),
        "+pptx" => app.new_presentation(),
        "+odg" => app.new_drawing(),
        "-" => {}
        _ => app.open(file.into()),
    }
    while app.is_loading() {
        let _ = app.handle_event(rx.recv().map_err(|e| e.to_string())?);
    }
    let read = begin.elapsed();
    let mut px = vec![0u32; w * h];
    app.paint(&mut px, w, h, e);
    say!("read {read:.1?}, first draw {:.1?}", begin.elapsed() - read);
    app.prepare(num("--sheet").map(|n| (n as usize).saturating_sub(1)), num("--zoom"), num("--scroll").unwrap_or(0.) as f64, op("--find"));
    while app.is_loading() {
        let _ = app.handle_event(rx.recv().map_err(|e| e.to_string())?);
    }
    // What the signatures of the file are worth comes after it is shown, in the bar.
    wait_signatures(&mut app, &rx);
    // Spelling dictionaries are loaded in another thread while drawing.
    let wait = |app: &mut App, px: &mut Vec<u32>| -> Result<(), String> {
        app.paint(px, w, h, e);
        while app.checking() {
            let _ = app.handle_event(rx.recv().map_err(|e| e.to_string())?);
            app.paint(px, w, h, e);
        }
        Ok(())
    };
    wait(&mut app, &mut px)?;
    let mut missed = 0;
    if let Some(g) = op("--script") {
        // Background results (previews, printers) arrive between steps.
        missed = script(&mut app, g, &mut |a, shot| {
            let mut asked = None;
            while let Ok(ev) = rx.try_recv() {
                asked = a.handle_event(ev).or(asked);
            }
            // What a dialog asks of the window: a file, or where to leave one.
            asked = asked.or_else(|| a.show_command().filter(|o| !matches!(o, ui::WindowCommand::Fullscreen(_) | ui::WindowCommand::WindowShow)));
            // Waits for background work (e.g. reading mail merge data) between steps.
            while a.is_loading() {
                let Ok(x) = rx.recv() else { break };
                asked = a.handle_event(x).or(asked);
            }
            if matches!(shot, Some((_, true))) {
                a.separate_show(true);
                a.paint_separate(&mut px, w, h, e);
            } else {
                a.paint(&mut px, w, h, e);
            }
            if let Some(e) = shot.and_then(|(f, _)| save_png(&px, w, h, f).err()) {
                say!("{e}");
            }
            asked
        });
        wait(&mut app, &mut px)?;
        while let Ok(ev) = rx.try_recv() {
            app.handle_event(ev);
        }
    }
    let t = std::time::Instant::now();
    app.paint(&mut px, w, h, e);
    let t1 = t.elapsed();
    while app.partial() {
        app.paint(&mut px, w, h, e);
    }
    let t = std::time::Instant::now() - t1;
    app.paint(&mut px, w, h, e);
    say!("drawing {t1:.1?}, again {:.1?}", t.elapsed() - t1);
    if let Some(s) = app.spelling_report() {
        say!("spelling: {s}");
    }
    if let Some(p) = app.tabs.first() {
        match &p.view {
            ui::View::Error(e) => say!("error: {}", lang::message(e)),
            ui::View::Foreign(_) => say!("sin vista propia"),
            _ => p.warnings.iter().for_each(|a| say!("aviso: {}", lang::message(a))),
        }
    }
    save_png(&px, w, h, output)?;
    script_ended(missed)
}

/// Windows and macOS: what the fonts of the system are called is kept for the next time.
/// `wait` if the program ends by itself.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(unused_variables))]
fn remember_fonts(wait: bool) {
    #[cfg(any(windows, target_os = "macos"))]
    if let Some(d) = libreoffice::cache() {
        render::remember_fonts_in(d, wait);
    }
}

/// Opens what was asked for: the launcher, the files in their components, or a component's window.
fn open(program: &str, a: Vec<OsString>, start: std::time::Instant) -> Result<(), String> {
    let mut c = Component::from_program(program);
    let here = std::env::current_dir().unwrap_or_default();
    let (mut v, mut new, mut options) = (vec![], false, true);
    let mut templates = false;
    let mut a = a.into_iter();
    while let Some(s) = a.next() {
        match s.to_str().filter(|_| options) {
            Some("--") => options = false,
            Some("--new") => new = true,
            Some("--templates") => templates = true,
            Some("--component") => {
                let n = a.next().unwrap_or_default();
                c = Component::from_id(&n.to_string_lossy()).ok_or_else(|| without_component(&n.to_string_lossy()))?;
            }
            _ => v.push(here.join(s)),
        }
    }
    IN_DESKTOP_SESSION.store(true, Relaxed);
    remember_fonts(false);
    if c == Component::Office {
        if !v.is_empty() {
            // Only dispatches: the launcher is not needed.
            for (k, g) in dispatch::group(v, Component::Writer) {
                dispatch::forward(k, g)?;
            }
            return Ok(());
        }
        let paper = instance::path(c).map_or(instance::Paper::Standalone, |r| instance::paper(&r, &[]));
        let socket = main_socket(&paper, c);
        return match paper {
            instance::Paper::Client => Ok(()),
            p => window::launcher(saved_theme(), start, socket, |em| listen(p, em)),
        };
    }
    let given = !v.is_empty();
    let mut v = dispatch::keep_local(c, v);
    if given && v.is_empty() && !new && !templates {
        return Ok(());
    }
    if new {
        v.push(dispatch::NEW_DOC.into());
    }
    if templates {
        v.push(dispatch::TEMPLATES.into());
    }
    let paper = instance::path(c).map_or(instance::Paper::Standalone, |r| instance::paper(&r, &v));
    let socket = main_socket(&paper, c);
    if matches!(paper, instance::Paper::Client) {
        return Ok(());
    }
    std::thread::spawn(move || {
        if let Some(d) = libreoffice::cache() {
            libreoffice::clear(&d)
        }
        embedded::clear(c);
    });
    window::component(c, v, saved_theme(), start, socket, |em| listen(paper, em))
}
/// Socket to remove on exit, if this is the main window.
fn main_socket(p: &instance::Paper, c: Component) -> Option<PathBuf> {
    matches!(p, instance::Paper::Main(_)).then(|| instance::path(c)).flatten()
}
fn listen(p: instance::Paper, em: EventSender) {
    if let instance::Paper::Main(l) = p {
        instance::serve(l, move |v| {
            let (t, v) = activation::split_apart(v);
            em(Event::Open(v));
            if let Some(t) = t {
                em(Event::Activate(t));
            }
        });
    }
}

pub fn main() {
    let start = std::time::Instant::now();
    platform::at_start();
    updates::forget_where_it_unpacks();
    let mut own = std::env::args_os().skip(1);
    match own.next() {
        Some(s) if s == player::OPTION => player::main(&own.collect::<Vec<_>>()),
        Some(s) if s == speaker::OPTION => speaker::main(),
        Some(s) if s == movie::OPTION => movie::main(&own.collect::<Vec<_>>()),
        Some(s) if s == mcp::OPTION => mcp::main(&own.collect::<Vec<_>>()),
        _ => {}
    }
    let _ = presentation::TRANSLATE.set(lang::tr);
    sheet_view::equations::paint_for_others();
    let _ = document::alt_chunk::RTF.set(|b| binary::rtf::to_docx(b).ok().map(|c| c.bytes));
    sheet_view::cameras::paint_for_others();
    regional::apply();
    let mut a = std::env::args_os();
    let program = a.next().map(|s| platform::program_name(&s)).unwrap_or_default();
    let a = english_flags(a.filter(|s| !platform::is_system_arg(s)).collect());
    let text: Vec<String> = a.iter().map(|s| s.to_string_lossy().into_owned()).collect();
    let r = match text.first().map(String::as_str) {
        Some("--help" | "-h") => {
            say!("{}", help());
            Ok(())
        }
        Some("--version" | "-V") => {
            say!("RustyOffice {}", support::VERSION);
            Ok(())
        }
        Some("--screenshot") => screenshot(&text[1..]),
        Some("--pdf") => to_file(&text[1..], true),
        Some("--convert") => to_file(&text[1..], false),
        Some(mcp::DOCUMENT) => mcp::document(),
        Some("--components") => {
            component::ALL.iter().for_each(|c| say!("{}", c.id()));
            Ok(())
        }
        Some("--package") => package::generate(&text[1..]),
        Some("--desktop-entry") => match (text.get(1).and_then(|c| Component::from_id(c)), text.get(2)) {
            (Some(c), Some(p)) => {
                say_raw!("{}", component::desktop_entry(c, p));
                Ok(())
            }
            _ => Err(help().into()),
        },
        _ => open(&program, a, start),
    };
    ui::wait_for_the_last();
    platform::at_exit();
    if let Err(e) = r {
        eprintln!("{}: {}", Component::Office.id(), lang::message(&e));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spanish_flags_are_aliases() {
        let v = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(english_flags(v(&["--captura", "a.docx", "o.png", "--componente", "rustycalc", "--tam", "800x600"])), v(&["--screenshot", "a.docx", "o.png", "--component", "rustycalc", "--size", "800x600"]));
        assert_eq!(english_flags(v(&["--nuevo", "--", "--nuevo"])), v(&["--new", "--", "--nuevo"]));
        assert_eq!(english_flags(v(&["--new", "--dark"])), v(&["--new", "--dark"]));
    }

    #[test]
    fn a_doubtful_csv_is_converted_without_asking() {
        let d = testdir::TempDir::new("cli-csv");
        // Lines of different lengths and separators, and a byte that is not of any encoding for sure.
        for (i, b) in [&b"a;b\n1\xd3"[..], b"a;b,c\n1,2;3\n\"x;y\n", b"7"].iter().enumerate() {
            let (from, to) = (d.join(format!("{i}.csv")), d.join(format!("{i}.xlsx")));
            std::fs::write(&from, b).unwrap();
            convert(&from, &to, false).unwrap();
            assert!(std::fs::read(&to).unwrap().starts_with(b"PK"));
        }
        // And it leaves the other tests without what this one changes in the settings.
        let before = settings::current().value("a-test").map(str::to_owned);
        settings::change(|a| a.set("a-test", "1")).unwrap();
        assert_eq!(settings::current().value("a-test").map(str::to_owned), before);
    }

    #[test]
    fn nothing_is_made_for_a_folder_that_is_not_there() {
        let d = testdir::TempDir::new("cli-no-folder");
        let from = d.join("a.csv");
        std::fs::write(&from, "1").unwrap();
        let none = d.join("none");
        for (name, pdf) in [("a.xlsx", false), ("a.pdf", true), ("a.mp4", false)] {
            let e = convert(&from, &none.join(name), pdf).unwrap_err();
            assert!(e.contains(&*none.to_string_lossy()) && e.starts_with("No existe la carpeta"), "{e}");
        }
        assert!(!none.exists());
    }
    #[test]
    fn a_document_is_not_lost_under_its_picture() {
        let d = testdir::TempDir::new("cli-order");
        let path = |n: &str, b: &[u8]| {
            std::fs::write(d.join(n), b).unwrap();
            d.join(n).to_string_lossy().into_owned()
        };
        let (csv, png) = (path("a.csv", b"a,b\n1,2\n"), d.join("o.png").to_string_lossy().into_owned());
        for e in [screenshot(&[png.clone(), csv.clone()]), to_file(&[path("b.pdf", b"%PDF-1.7"), csv.clone()], true)] {
            assert!(e.is_err_and(|e| e.contains("a.csv")));
        }
        assert_eq!(std::fs::read(&csv).unwrap(), b"a,b\n1,2\n");
        for ok in [png, path("old.png", b"\x89PNG\r\n"), path("old.jpg", b"\xff\xd8\xff\xe0"), path("empty", b"")] {
            assert_eq!(keeps_documents(&ok, &[b"\x89PNG", b"\xff\xd8\xff"]), Ok(()));
        }
    }

    /// A step of a script that asks for something that is not there is an error, and the image is made all the same.
    #[test]
    fn a_script_says_what_is_not_there() {
        let d = testdir::TempDir::new("cli-script");
        let png = d.join("o.png").to_string_lossy().into_owned();
        let run = |c: &str, file: &str, s: &str| {
            let _ = std::fs::remove_file(&png);
            let r = screenshot(&[file, &png, "--component", c, "--size", "500x400", "--script", s].map(String::from));
            assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"), "{s}");
            r
        };
        let good = ["t:a|k:Enter|k:^z|k:x|k:Menu|k:Esc|", "o:Insertar > Hoja de trabajo que no está|k:Entre|n:Zzz|c:12|a:1,2|x:1|word", "o:sort|k:Esc", "o:Hoja > Filas > Insertar filas encima|w:1", "o:preferences|k:Esc|o:cells|k:Esc"];
        for (i, s) in good.iter().enumerate() {
            let r = run("rustycalc", "+xlsx", s);
            match i {
                1 => assert!(r.is_err_and(|e| e.ends_with(": 7"))),
                _ => assert_eq!(r, Ok(()), "{s}"),
            }
        }
        // One of slides is not there in a workbook, and is in slides.
        assert!(run("rustycalc", "+xlsx", "o:tema:2").is_err());
        assert_eq!(run("rustyimpress", "+pptx", "o:tema:2|o:esquema|o:normal|o:campo:0"), Ok(()));
        assert!(run("rustyoffice", "-", "k:Esc|o:sort").is_err());
        assert_eq!(nearest("Entre", KEYS.iter().map(|k| k.0.to_string())), "; the nearest is \"Enter\"");
        assert_eq!(nearest("a", std::iter::empty()), "");
    }
}
