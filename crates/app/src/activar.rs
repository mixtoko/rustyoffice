//! Trae al frente una ventana ya abierta con el testigo de quien pidió el archivo
//! (xdg-activation). winit no lo ofrece: en Wayland su `focus_window` no hace nada.
use std::ffi::c_void;
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

struct Nada;
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Nada {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
wayland_client::delegate_noop!(Nada: ignore XdgActivationV1);

/// Prefijo del testigo entre las rutas que llegan por el socket: nunca es una ruta absoluta.
pub const PREFIJO: &str = "+testigo:";

/// Separa el testigo, si lo hay, de las rutas recibidas.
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

/// # Safety
/// `pantalla` y `superficie` son el `wl_display` y el `wl_surface` vivos de la ventana.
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
