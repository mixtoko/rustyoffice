//! macOS: ~/Library folders, `open`, `defaults`, the general pasteboard and the
//! "open documents" message Finder sends instead of passing the files as arguments.
//! Cocoa is reached through the Objective-C runtime that winit already links: no new crates.
use crate::interfaz::{Emisor, Evento};
use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowAttributes};

fn biblioteca(sub: &str) -> Option<PathBuf> {
    super::casa().map(|h| h.join("Library").join(sub))
}
pub fn base_config() -> Option<PathBuf> {
    biblioteca("Application Support")
}
pub fn base_estado() -> Option<PathBuf> {
    biblioteca("Application Support")
}
pub fn base_cache() -> Option<PathBuf> {
    biblioteca("Caches")
}
pub fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|c| c.is_absolute() && c != Path::new("/"))
}

pub fn al_empezar() {}
pub fn soltar_memoria() {}
pub fn al_salir() {}

/// `defaults` only knows the key when the dark appearance is on.
/// Apps started from the Finder get no LANG: the user's region (`es_ES`) is asked for.
pub fn idioma() -> Option<String> {
    let s = Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLocale"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let l = String::from_utf8_lossy(&s.stdout).trim().to_string();
    (s.status.success() && !l.is_empty()).then_some(l)
}
pub fn tema_oscuro() -> Option<bool> {
    let s = Command::new("/usr/bin/defaults").args(["read", "-g", "AppleInterfaceStyle"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(s.status.success() && String::from_utf8_lossy(&s.stdout).trim().eq_ignore_ascii_case("dark"))
}

/// Opens with the default program, without waiting.
pub fn abrir_fuera(que: &std::ffi::OsStr) -> Result<(), String> {
    let mut h = Command::new("/usr/bin/open")
        .arg(que)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo abrir: {e}"))?;
    std::thread::spawn(move || h.wait());
    Ok(())
}

/// LibreOffice: in the PATH (Homebrew) or where its installer leaves it.
pub fn soffice() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join("soffice")).collect()).unwrap_or_default();
    v.push("/Applications/LibreOffice.app/Contents/MacOS/soffice".into());
    if let Some(h) = casa() {
        v.push(h.join("Applications/LibreOffice.app/Contents/MacOS/soffice"));
    }
    v.into_iter().find(|f| f.is_absolute() && super::ejecutable(f))
}

/// There is no XDG_RUNTIME_DIR: the per-user temporary folder ($TMPDIR) is private too.
pub fn ruta_instancia(id: &str) -> Option<PathBuf> {
    let t = std::env::temp_dir();
    t.is_absolute().then(|| t.join(format!("{id}.sock")))
}

/// Without winit's default menu: its Quit would end the program without asking to save.
/// Command-Q then arrives as a key, and the app asks as it does with Control-Q elsewhere.
pub fn preparar_bucle(b: &mut winit::event_loop::EventLoopBuilder<Evento>) -> &mut winit::event_loop::EventLoopBuilder<Evento> {
    use winit::platform::macos::EventLoopBuilderExtMacOS;
    b.with_default_menu(false)
}
pub fn atributos(a: WindowAttributes, _: &ActiveEventLoop, _: &'static str) -> WindowAttributes {
    a
}
pub fn pedir_testigo(_: &Window) -> bool {
    false
}
pub fn testigo_recibido(_: winit::window::ActivationToken) {}
pub fn activar(_: &ActiveEventLoop, w: &Window, _: String) -> bool {
    w.focus_window();
    true
}
/// Command does what Control does elsewhere.
pub fn ctrl(m: ModifiersState) -> bool {
    m.control_key() || m.super_key()
}

// The Objective-C runtime.
type Id = *mut c_void;
type Sel = *const c_void;
#[link(name = "objc")]
extern "C" {
    fn objc_getClass(nombre: *const c_char) -> Id;
    fn sel_registerName(nombre: *const c_char) -> Sel;
    fn class_addMethod(clase: Id, sel: Sel, imp: *const c_void, tipos: *const c_char) -> i8;
    fn objc_msgSend();
}
#[link(name = "AppKit", kind = "framework")]
extern "C" {
    static NSPasteboardTypeString: Id;
}
fn sel(n: &CStr) -> Sel {
    // SAFETY: the name is a valid C string.
    unsafe { sel_registerName(n.as_ptr()) }
}
/// `objc_msgSend` with the real signature of each message, as Apple requires on arm64.
macro_rules! mensaje {
    ($o:expr, $s:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $r = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($o, sel($s) $(, $a)*)
    }};
}

static EMISOR: OnceLock<Emisor> = OnceLock::new();

/// `-[NSApplicationDelegate application:openURLs:]`: Finder's "Open" and "Open With".
extern "C" fn abrir_urls(_: Id, _: Sel, _: Id, urls: Id) {
    let mut v = vec![];
    // SAFETY: `urls` is an NSArray of NSURL, as the method's contract says.
    unsafe {
        let n = mensaje!(urls, c"count"; usize);
        for i in 0..n.min(1000) {
            let u = mensaje!(urls, c"objectAtIndex:", i => usize; Id);
            if u.is_null() || mensaje!(u, c"isFileURL"; i8) == 0 {
                continue;
            }
            let r = mensaje!(u, c"fileSystemRepresentation"; *const c_char);
            if !r.is_null() {
                v.extend(super::ruta_de_bytes(CStr::from_ptr(r).to_bytes()));
            }
        }
    }
    if let (Some(em), false) = (EMISOR.get(), v.is_empty()) {
        em(Evento::Abrir(v));
    }
}
/// Adds `application:openURLs:` to winit's application delegate, which does not have it.
/// Must run after the event loop exists and before it runs, so the first files are not lost.
pub fn documentos_de_fuera(em: Emisor) {
    if EMISOR.set(em).is_err() {
        return;
    }
    // SAFETY: winit registers this class when it creates the event loop; the types match `abrir_urls`.
    unsafe {
        let c = objc_getClass(c"WinitApplicationDelegate".as_ptr());
        if !c.is_null() {
            class_addMethod(c, sel(c"application:openURLs:"), abrir_urls as *const c_void, c"v@:@@".as_ptr());
        }
    }
}

/// The general pasteboard. Only used from the main thread, in the event loop.
#[derive(Default)]
pub struct Portapapeles;
impl Portapapeles {
    pub fn conectar(&mut self, _: &ActiveEventLoop, _: &Window, _: Emisor) {}
    /// Only text for now.
    pub fn con_formato(&self) -> bool {
        false
    }
    pub fn html(&mut self) -> Option<String> {
        None
    }
    pub fn copiar(&mut self, s: String, _: Option<String>) {
        // SAFETY: AppKit messages with their documented signatures; the string is released afterwards.
        unsafe {
            let pb = mensaje!(objc_getClass(c"NSPasteboard".as_ptr()), c"generalPasteboard"; Id);
            if pb.is_null() {
                return;
            }
            let t = mensaje!(objc_getClass(c"NSString".as_ptr()), c"alloc"; Id);
            // 4 = NSUTF8StringEncoding.
            let t = mensaje!(t, c"initWithBytes:length:encoding:", s.as_ptr() => *const u8, s.len() => usize, 4usize => usize; Id);
            if t.is_null() {
                return;
            }
            mensaje!(pb, c"clearContents"; isize);
            mensaje!(pb, c"setString:forType:", t => Id, NSPasteboardTypeString => Id; i8);
            mensaje!(t, c"release"; ());
        }
    }
    pub fn pegar(&mut self) -> Option<String> {
        // SAFETY: as above; the string returned is autoreleased by the event loop's pool.
        unsafe {
            let pb = mensaje!(objc_getClass(c"NSPasteboard".as_ptr()), c"generalPasteboard"; Id);
            if pb.is_null() {
                return None;
            }
            let t = mensaje!(pb, c"stringForType:", NSPasteboardTypeString => Id; Id);
            if t.is_null() {
                return None;
            }
            let c = mensaje!(t, c"UTF8String"; *const c_char);
            (!c.is_null()).then(|| CStr::from_ptr(c).to_string_lossy().into_owned())
        }
    }
    pub fn soltar(&mut self) {}
}
