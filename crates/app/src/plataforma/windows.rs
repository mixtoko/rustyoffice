//! Windows: %APPDATA% and %LOCALAPPDATA%, the registry, ShellExecute, the clipboard and
//! a loopback TCP channel with a secret token for the single instance (Rust's standard
//! library has no Unix sockets or named pipes there). Win32 is called directly: no new crates.
use crate::interfaz::Emisor;
use std::borrow::Cow;
use std::ffi::{c_void, OsStr};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowAttributes};

type Handle = *mut c_void;
#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(proceso: u32) -> i32;
    fn GlobalAlloc(banderas: u32, bytes: usize) -> Handle;
    fn GlobalLock(h: Handle) -> *mut c_void;
    fn GlobalUnlock(h: Handle) -> i32;
    fn GlobalFree(h: Handle) -> Handle;
    fn GlobalSize(h: Handle) -> usize;
    fn OpenProcess(acceso: u32, heredar: i32, pid: u32) -> Handle;
    fn GetExitCodeProcess(h: Handle, codigo: *mut u32) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetUserDefaultLocaleName(nombre: *mut u16, largo: i32) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(ventana: Handle) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(formato: u32, h: Handle) -> Handle;
    fn GetClipboardData(formato: u32) -> Handle;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(ventana: Handle, op: *const u16, archivo: *const u16, parametros: *const u16, carpeta: *const u16, mostrar: i32) -> Handle;
    fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(clave: Handle, subclave: *const u16, valor: *const u16, banderas: u32, tipo: *mut u32, datos: *mut c_void, tam: *mut u32) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reservado: *mut c_void, modo: u32) -> i32;
}
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// UTF-16 ending in NUL, as Win32 wants it.
fn ancho(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn carpeta_de(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}
/// Settings roam with the user.
pub fn base_config() -> Option<PathBuf> {
    carpeta_de("APPDATA")
}
/// Recent documents and the single-instance port belong to this machine.
pub fn base_estado() -> Option<PathBuf> {
    carpeta_de("LOCALAPPDATA")
}
pub fn base_cache() -> Option<PathBuf> {
    carpeta_de("LOCALAPPDATA")
}
pub fn casa() -> Option<PathBuf> {
    carpeta_de("USERPROFILE")
}

/// The program has no console of its own (it is a window program): `--ayuda`, `--pdf`
/// and `--captura` write to the one they were started from, if any.
pub fn al_empezar() {
    // SAFETY: no preconditions; it fails harmlessly when there is no parent console.
    unsafe { AttachConsole(u32::MAX) };
}
pub fn soltar_memoria() {}
pub fn al_salir() {}

pub fn bytes_de_ruta(p: &Path) -> Option<Cow<'_, [u8]>> {
    p.to_str().map(|s| Cow::Borrowed(s.as_bytes()))
}
pub fn ruta_de_bytes(b: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(b).ok().filter(|s| !s.contains('\0')).map(PathBuf::from)
}
/// Under %LOCALAPPDATA% only the user can read: nothing else to do.
pub fn carpeta_privada(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(p)
}
pub fn privado(_: &Path) {}
pub fn ejecutable(p: &Path) -> bool {
    p.is_file()
}
/// `file:///C:/…` address of an absolute path.
pub fn url_archivo(p: &Path) -> String {
    let mut s = String::from("file:///");
    let t = p.to_string_lossy();
    let t = t.strip_prefix(r"\\?\").unwrap_or(&t);
    for b in t.bytes() {
        match b {
            b'\\' => s.push('/'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => s.push(b as char),
            _ => s += &format!("%{b:02X}"),
        }
    }
    s
}

/// No console window flashes, and the child's tree can be killed with `taskkill /T`.
pub fn grupo_propio(c: &mut Command) -> &mut Command {
    c.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
}
/// The user's language and region, such as `es-ES`.
pub fn idioma() -> Option<String> {
    let mut b = [0u16; 85];
    // SAFETY: the buffer is as long as we say (LOCALE_NAME_MAX_LENGTH).
    let n = unsafe { GetUserDefaultLocaleName(b.as_mut_ptr(), b.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1]))
}
/// The account's user name.
pub fn nombre_usuario() -> Option<String> {
    std::env::var("USERNAME").ok()
}
/// Whether a process with this number is running (for the recovery copies of other windows).
pub fn proceso_vivo(pid: u32) -> bool {
    const CONSULTA_LIMITADA: u32 = 0x1000;
    const SIGUE: u32 = 259;
    // SAFETY: the handle is checked and closed; the exit code is written to a local.
    unsafe {
        let h = OpenProcess(CONSULTA_LIMITADA, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut c = 0;
        let vivo = GetExitCodeProcess(h, &mut c) != 0 && c == SIGUE;
        CloseHandle(h);
        vivo
    }
}
pub fn matar_grupo(h: &mut Child) {
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &h.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = h.kill();
}

/// `AppsUseLightTheme` is 0 when the user chose dark apps.
pub fn tema_oscuro() -> Option<bool> {
    let (sub, valor) = (ancho(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), ancho("AppsUseLightTheme"));
    let (mut d, mut n) = (0u32, 4u32);
    // SAFETY: HKEY_CURRENT_USER is a predefined key; the buffer is a DWORD and says so.
    let r = unsafe { RegGetValueW(0x8000_0001usize as Handle, sub.as_ptr(), valor.as_ptr(), 0x10, std::ptr::null_mut(), (&mut d as *mut u32).cast(), &mut n) };
    (r == 0).then_some(d == 0)
}

/// Opens with the default program (ShellExecute), in another thread so nothing waits.
pub fn abrir_fuera(que: &OsStr) -> Result<(), String> {
    let que = ancho(que);
    std::thread::spawn(move || {
        // SAFETY: plain Win32 calls with NUL-terminated strings that outlive them.
        unsafe {
            // Some handlers are COM objects. 0x2 | 0x4: apartment threaded, without OLE1 DDE.
            CoInitializeEx(std::ptr::null_mut(), 0x6);
            ShellExecuteW(std::ptr::null_mut(), ancho("open").as_ptr(), que.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
        }
    });
    Ok(())
}

/// LibreOffice: in the PATH or where its installer leaves it.
pub fn soffice() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join("soffice.exe")).collect()).unwrap_or_default();
    for (var, sub) in [("ProgramFiles", r"LibreOffice\program"), ("ProgramFiles(x86)", r"LibreOffice\program"), ("LOCALAPPDATA", r"Programs\LibreOffice\program")] {
        if let Some(d) = carpeta_de(var) {
            v.push(d.join(sub).join("soffice.exe"));
        }
    }
    v.into_iter().find(|f| f.is_absolute() && ejecutable(f))
}

/// File with the port and the token of the component's single window.
pub fn ruta_instancia(id: &str) -> Option<PathBuf> {
    base_estado().map(|b| crate::componente::carpeta(&b).join(format!("{id}.puerto")))
}
pub type Flujo = TcpStream;
pub struct Escucha {
    l: TcpListener,
    testigo: String,
}
const ESPERA: Duration = Duration::from_secs(2);
pub fn conectar(s: &Path) -> std::io::Result<Flujo> {
    let t = std::fs::read_to_string(s)?;
    let (p, k) = t.trim().split_once(' ').ok_or(std::io::ErrorKind::InvalidData)?;
    let p: u16 = p.parse().map_err(|_| std::io::ErrorKind::InvalidData)?;
    let mut c = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, p).into(), ESPERA)?;
    c.set_write_timeout(Some(ESPERA))?;
    c.write_all(format!("{k}\n").as_bytes())?;
    Ok(c)
}
/// Listens on a free loopback port and writes it, with a new token, where the others look.
pub fn ligar(s: &Path) -> std::io::Result<Escucha> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let testigo = super::testigo_nuevo();
    if let Some(d) = s.parent() {
        std::fs::create_dir_all(d)?;
    }
    let t = s.with_extension("nuevo");
    std::fs::write(&t, format!("{} {testigo}\n", l.local_addr()?.port()))?;
    std::fs::rename(&t, s)?;
    Ok(Escucha { l, testigo })
}
/// Only those who know the token get through: other users can reach a loopback port too.
pub fn aceptar(e: &Escucha) -> std::io::Result<Flujo> {
    loop {
        let (mut c, _) = e.l.accept()?;
        c.set_read_timeout(Some(ESPERA))?;
        let mut k = vec![0; e.testigo.len() + 1];
        if c.read_exact(&mut k).is_ok() && k[..e.testigo.len()] == *e.testigo.as_bytes() && k[e.testigo.len()] == b'\n' {
            return Ok(c);
        }
    }
}

pub fn preparar_bucle(b: &mut winit::event_loop::EventLoopBuilder<crate::interfaz::Evento>) -> &mut winit::event_loop::EventLoopBuilder<crate::interfaz::Evento> {
    b
}
/// Each component is its own app for the taskbar, though they are the same program.
pub fn atributos(a: WindowAttributes, _: &ActiveEventLoop, id: &'static str) -> WindowAttributes {
    let id = ancho(format!("RustyOffice.{id}"));
    // SAFETY: NUL-terminated string; it must be set before the first window appears.
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    a
}
pub fn pedir_testigo(_: &Window) -> bool {
    false
}
pub fn testigo_recibido(_: winit::window::ActivationToken) {}
pub fn activar(_: &ActiveEventLoop, w: &Window, _: String) -> bool {
    w.focus_window();
    w.has_focus()
}
pub fn ctrl(m: ModifiersState) -> bool {
    m.control_key()
}
pub fn documentos_de_fuera(_: Emisor) {}

/// The Windows clipboard, owned by the window.
#[derive(Default)]
pub struct Portapapeles(usize);
impl Portapapeles {
    pub fn conectar(&mut self, _: &ActiveEventLoop, w: &Window, _: Emisor) {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) {
            self.0 = h.hwnd.get() as usize;
        }
    }
    fn abrir(&self) -> bool {
        // Another program may be holding it for a moment.
        for _ in 0..10 {
            // SAFETY: the handle is our window's, or null.
            if unsafe { OpenClipboard(self.0 as Handle) } != 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
    /// Only text for now.
    pub fn con_formato(&self) -> bool {
        false
    }
    pub fn html(&mut self) -> Option<String> {
        None
    }
    pub fn copiar(&mut self, s: String, _: Option<String>) {
        let t: Vec<u16> = s.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
        if !self.abrir() {
            return;
        }
        // SAFETY: the memory is ours until SetClipboardData takes it; if that fails, it is freed.
        unsafe {
            EmptyClipboard();
            // 2 = GMEM_MOVEABLE, as the clipboard requires.
            let h = GlobalAlloc(2, t.len() * 2);
            let p = if h.is_null() { std::ptr::null_mut() } else { GlobalLock(h) };
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(t.as_ptr(), p.cast(), t.len());
                GlobalUnlock(h);
                // 13 = CF_UNICODETEXT.
                if SetClipboardData(13, h).is_null() {
                    GlobalFree(h);
                }
            } else if !h.is_null() {
                GlobalFree(h);
            }
            CloseClipboard();
        }
    }
    pub fn pegar(&mut self) -> Option<String> {
        if !self.abrir() {
            return None;
        }
        // SAFETY: the clipboard owns the memory; it is only read while locked and open.
        let r = unsafe {
            let h = GetClipboardData(13);
            let p = if h.is_null() { std::ptr::null_mut() } else { GlobalLock(h) as *mut u16 };
            let r = (!p.is_null()).then(|| {
                let v = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
                let n = v.iter().position(|c| *c == 0).unwrap_or(v.len());
                String::from_utf16_lossy(&v[..n])
            });
            if !p.is_null() {
                GlobalUnlock(h);
            }
            CloseClipboard();
            r
        };
        r.map(|s| s.replace("\r\n", "\n"))
    }
    pub fn soltar(&mut self) {}
}
