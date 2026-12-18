//! Brings an already open window to the front with the token of whoever asked for the file
//! (xdg-activation). winit does not offer it: on Wayland its `focus_window` does nothing.
// Wayland only exists on Linux and the BSDs; elsewhere only the token handling remains.
#[cfg(all(unix, not(target_os = "macos")))]
use {
    std::ffi::c_void,
    wayland_backend::client::{Backend, ObjectId},
    wayland_client::globals::{registry_queue_init, GlobalListContents},
    wayland_client::protocol::{wl_registry, wl_surface::WlSurface},
    wayland_client::{Connection, Dispatch, Proxy, QueueHandle},
    wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1,
};

#[cfg(all(unix, not(target_os = "macos")))]
struct Nada;
#[cfg(all(unix, not(target_os = "macos")))]
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Nada {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
#[cfg(all(unix, not(target_os = "macos")))]
wayland_client::delegate_noop!(Nada: ignore XdgActivationV1);

/// Prefix of the token among the paths that arrive through the socket: it is never an absolute path.
pub const PREFIJO: &str = "+testigo:";

/// Splits off the token, if there is one, from the paths received.
pub fn separar(v: Vec<std::path::PathBuf>) -> (Option<String>, Vec<std::path::PathBuf>) {
    let mut t = None;
    let v = v
        .into_iter()
        .filter(|p| match p.to_str().and_then(|s| s.strip_prefix(PREFIJO)) {
            Some(s) => {
                t = Some(s.to_string());
                false
            }
            None => true,
        })
        .collect();
    (t, v)
}

#[cfg(all(unix, not(target_os = "macos")))]
/// # Safety
/// `pantalla` and `superficie` are the window's live `wl_display` and `wl_surface`.
pub unsafe fn activar(pantalla: *mut c_void, superficie: *mut c_void, testigo: String) -> Option<()> {
    let cx = Connection::from_backend(Backend::from_foreign_display(pantalla.cast()));
    let (g, mut cola) = registry_queue_init::<Nada>(&cx).ok()?;
    let q = cola.handle();
    let a: XdgActivationV1 = g.bind(&q, 1..=1, ()).ok()?;
    let id = ObjectId::from_ptr(WlSurface::interface(), superficie.cast()).ok()?;
    let s = WlSurface::from_id(&cx, id).ok()?;
    a.activate(testigo, &s);
    a.destroy();
    cola.roundtrip(&mut Nada).ok()?;
    Some(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;
    #[test]
    fn separa_el_testigo() {
        let v = vec![PathBuf::from("/a.docx"), PathBuf::from("+testigo:abc_123"), PathBuf::from("/b.docx")];
        assert_eq!(separar(v), (Some("abc_123".into()), vec![PathBuf::from("/a.docx"), "/b.docx".into()]));
        assert_eq!(separar(vec![PathBuf::from("/+testigo:x")]).0, None);
    }
}
