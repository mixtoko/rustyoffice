//! Linux and the BSDs: XDG folders, glibc, the freedesktop portal, Wayland and X11.
use crate::interfaz::Emisor;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::{Window, WindowAttributes};

fn xdg(var: &str, defecto: &str) -> Option<PathBuf> {
    let d = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute());
    d.or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(defecto)))
}
/// Where the settings go (the suite's own folder is added by `componente::carpeta`).
pub fn base_config() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config")
}
/// Where the recent documents go.
pub fn base_estado() -> Option<PathBuf> {
    xdg("XDG_STATE_HOME", ".local/state")
}
/// What can be thrown away: the PDFs converted with LibreOffice.
pub fn base_cache() -> Option<PathBuf> {
    xdg("XDG_CACHE_HOME", ".cache")
}
/// The language comes from LANG and friends only.
pub fn idioma() -> Option<String> {
    None
}
/// The user's home, shown as `~`.
pub fn casa() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|c| c.is_absolute() && c != Path::new("/"))
}

/// Before anything else, while there is only one thread.
pub fn al_empezar() {
    // SAFETY: there are no other threads yet. Few arenas: less memory kept.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2)
    };
}
/// Before the process ends. Inside an AppImage the files live in a mount that disappears
/// when the first process ends: the windows it opened must end first.
pub fn al_salir() {
    if std::env::var_os("APPIMAGE").is_none() {
        return;
    }
    loop {
        // SAFETY: plain wait for any child; a null status pointer is allowed.
        let r = unsafe { libc::waitpid(-1, std::ptr::null_mut(), 0) };
        if r < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            break;
        }
    }
}
/// Gives back to the system the memory freed after reading or closing a document.
pub fn soltar_memoria() {
    // SAFETY: glibc function without preconditions.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0)
    };
}

/// Asks the desktop whether it prefers the dark theme.
pub fn tema_oscuro() -> Option<bool> {
    let s = Command::new("busctl")
        .args(["--user", "--timeout=2", "call", "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop"])
        .args(["org.freedesktop.portal.Settings", "Read", "ss", "org.freedesktop.appearance", "color-scheme"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&s.stdout);
    Some(t.split_whitespace().last()? == "1")
}

/// Opens with the default program, without waiting.
pub fn abrir_fuera(que: &std::ffi::OsStr) -> Result<(), String> {
    let mut h = Command::new("xdg-open")
        .arg(que)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| format!("no se pudo abrir: {e}"))?;
    std::thread::spawn(move || h.wait());
    Ok(())
}
use std::os::unix::process::CommandExt;

/// LibreOffice's `soffice`, if it is in the PATH.
pub fn soffice() -> Option<PathBuf> {
    let p = std::env::var_os("PATH")?;
    std::env::split_paths(&p).map(|d| d.join("soffice")).find(|f| f.is_absolute() && super::ejecutable(f))
}

/// Socket of the component's single window.
pub fn ruta_instancia(id: &str) -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()).map(|d| Path::new(&d).join(format!("{id}.sock")))
}

pub fn preparar_bucle(b: &mut winit::event_loop::EventLoopBuilder<crate::interfaz::Evento>) -> &mut winit::event_loop::EventLoopBuilder<crate::interfaz::Evento> {
    b
}
/// Window name (Wayland app_id, X11 WM_CLASS) and the launcher's activation token.
pub fn atributos(a: WindowAttributes, e: &ActiveEventLoop, id: &'static str) -> WindowAttributes {
    use winit::platform::startup_notify::{EventLoopExtStartupNotify, WindowAttributesExtStartupNotify};
    use winit::platform::wayland::WindowAttributesExtWayland;
    let mut a = a.with_name(id, id);
    // With the launcher's token the desktop gives the new window the focus.
    if let Some(t) = e.read_token_from_env() {
        winit::platform::startup_notify::reset_activation_token_env();
        a = a.with_activation_token(t);
    }
    a
}
/// Asks for a token to bring forward the window that will open; it arrives in `ActivationTokenDone`.
pub fn pedir_testigo(w: &Window) -> bool {
    use winit::platform::startup_notify::WindowExtStartupNotify;
    w.request_activation_token().is_ok()
}
/// The window that opens, or the one that gets the files, will use it to come forward.
pub fn testigo_recibido(t: winit::window::ActivationToken) {
    winit::platform::startup_notify::set_activation_token_env(t);
}
/// Brings the window forward with the token of whoever asked for the file (xdg-activation).
pub fn activar(e: &ActiveEventLoop, w: &Window, t: String) -> bool {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let (Ok(RawDisplayHandle::Wayland(d)), Ok(RawWindowHandle::Wayland(s))) = (e.display_handle().map(|d| d.as_raw()), w.window_handle().map(|h| h.as_raw())) {
        // SAFETY: the display and the surface are this window's, which is still alive.
        return unsafe { crate::activar::activar(d.display.as_ptr(), s.surface.as_ptr(), t) }.is_some();
    }
    false
}
/// Control, the key for shortcuts.
pub fn ctrl(m: ModifiersState) -> bool {
    m.control_key()
}
/// Files opened from outside arrive as arguments here.
pub fn documentos_de_fuera(_: Emisor) {}

/// Wayland clipboard; on X11, copying goes through `xclip`.
#[derive(Default)]
pub struct Portapapeles(Option<smithay_clipboard::Clipboard>);
impl Portapapeles {
    /// Once the window exists. Also listens for files dropped on it, which winit does not do on Wayland.
    pub fn conectar(&mut self, e: &ActiveEventLoop, _: &Window, emisor: Emisor) {
        if let Ok(RawDisplayHandle::Wayland(d)) = e.display_handle().map(|d| d.as_raw()) {
            // SAFETY: the connection lives until `exiting`, which ends the process.
            unsafe {
                self.0 = Some(smithay_clipboard::Clipboard::new(d.display.as_ptr()));
                crate::arrastre::escuchar(d.display.as_ptr(), emisor);
                crate::portapapeles::escuchar(d.display.as_ptr());
            }
        }
    }
    /// Can carry HTML as well as text (Wayland only).
    pub fn con_formato(&self) -> bool {
        self.0.is_some()
    }
    /// Copies the text, and the HTML with it when there is some.
    pub fn copiar(&mut self, s: String, html: Option<String>) {
        if html.is_some_and(|h| crate::portapapeles::copiar(s.clone(), h)) {
            return;
        }
        match &self.0 {
            Some(p) => p.store(s),
            None => copiar_x11(s),
        }
    }
    pub fn pegar(&mut self) -> Option<String> {
        self.0.as_ref().and_then(|p| p.load().ok())
    }
    /// The HTML another program left on the clipboard, if any.
    pub fn html(&mut self) -> Option<String> {
        crate::portapapeles::html()
    }
    /// Before the connection the other threads use is closed.
    pub fn soltar(&mut self) {
        self.0 = None;
    }
}

/// On X11, `xclip`, if it is there.
fn copiar_x11(s: String) {
    use std::io::Write;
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
