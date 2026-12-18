//! Formatted clipboard on Wayland: reads the HTML other applications leave and, when copying from
//! a document, offers HTML as well as text. Plain text still goes through smithay-clipboard.
//! Uses the same connection with its own queue, like `arrastre`.
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_data_device, wl_data_device::WlDataDevice, wl_data_device_manager::WlDataDeviceManager, wl_data_offer, wl_data_offer::WlDataOffer, wl_data_source, wl_data_source::WlDataSource, wl_keyboard, wl_keyboard::WlKeyboard, wl_pointer, wl_pointer::WlPointer, wl_registry, wl_seat, wl_seat::WlSeat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};

const HTML: &str = "text/html";
const TEXTOS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];
/// The most that is read from the clipboard.
const MAX: u64 = 8 << 20;

struct Comun {
    cx: Connection,
    cola: QueueHandle<Estado>,
    gestor: WlDataDeviceManager,
    disp: Mutex<Option<WlDataDevice>>,
    /// What is on the clipboard, if it carries HTML.
    oferta: Mutex<Option<WlDataOffer>>,
    /// Serial of the last key or button press: it is needed to take ownership of the clipboard.
    serie: Mutex<Option<u32>>,
    fuente: Mutex<Option<WlDataSource>>,
}
static COMUN: OnceLock<Arc<Comun>> = OnceLock::new();

struct Estado {
    c: Arc<Comun>,
    teclado: Option<WlKeyboard>,
    raton: Option<WlPointer>,
}
fn bloquear<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Estado {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlDataDeviceManager, ()> for Estado {
    fn event(_: &mut Self, _: &WlDataDeviceManager, _: <WlDataDeviceManager as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlSeat, ()> for Estado {
    fn event(s: &mut Self, seat: &WlSeat, e: wl_seat::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = e {
            if c.contains(wl_seat::Capability::Keyboard) && s.teclado.is_none() {
                s.teclado = Some(seat.get_keyboard(q, ()));
            }
            if c.contains(wl_seat::Capability::Pointer) && s.raton.is_none() {
                s.raton = Some(seat.get_pointer(q, ()));
            }
        }
    }
}
impl Dispatch<WlKeyboard, ()> for Estado {
    fn event(s: &mut Self, _: &WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        // The keymap descriptor closes itself when dropped.
        if let wl_keyboard::Event::Enter { serial, .. } | wl_keyboard::Event::Key { serial, .. } = e {
            *bloquear(&s.c.serie) = Some(serial);
        }
    }
}
impl Dispatch<WlPointer, ()> for Estado {
    fn event(s: &mut Self, _: &WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, .. } = e {
            *bloquear(&s.c.serie) = Some(serial);
        }
    }
}
impl Dispatch<WlDataOffer, Mutex<bool>> for Estado {
    fn event(_: &mut Self, _: &WlDataOffer, e: wl_data_offer::Event, d: &Mutex<bool>, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = e {
            if mime_type == HTML {
                *bloquear(d) = true;
            }
        }
    }
}
impl Dispatch<WlDataDevice, ()> for Estado {
    fn event(s: &mut Self, _: &WlDataDevice, e: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wl_data_device::Event as E;
        match e {
            E::Selection { id } => {
                let html = id.as_ref().is_some_and(|o| o.data::<Mutex<bool>>().is_some_and(|d| *bloquear(d)));
                let nueva = match id {
                    Some(o) if html => Some(o),
                    Some(o) => {
                        o.destroy();
                        None
                    }
                    None => None,
                };
                if let Some(v) = std::mem::replace(&mut *bloquear(&s.c.oferta), nueva) {
                    v.destroy();
                }
            }
            // Drag and drop is handled by `arrastre`.
            E::Enter { id: Some(o), .. } => o.destroy(),
            _ => {}
        }
    }
    event_created_child!(Estado, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, Mutex::new(false)),
    ]);
}
impl Dispatch<WlDataSource, Arc<(String, String)>> for Estado {
    fn event(s: &mut Self, f: &WlDataSource, e: wl_data_source::Event, d: &Arc<(String, String)>, _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_source::Event::Send { mime_type, fd } => {
                let b = if mime_type == HTML { d.1.as_bytes() } else { d.0.as_bytes() };
                // The reader may be slow: it is written separately so the queue does not stall.
                let b = b.to_vec();
                std::thread::spawn(move || {
                    let _ = std::fs::File::from(fd).write_all(&b);
                });
            }
            wl_data_source::Event::Cancelled => {
                let mut g = bloquear(&s.c.fuente);
                if g.as_ref() == Some(f) {
                    *g = None;
                }
                f.destroy();
            }
            _ => {}
        }
    }
}

/// # Safety
/// `pantalla` must be a valid `wl_display` until the process ends.
pub unsafe fn escuchar(pantalla: *mut std::ffi::c_void) {
    let b = wayland_backend::client::Backend::from_foreign_display(pantalla.cast());
    let cx = Connection::from_backend(b);
    std::thread::spawn(move || {
        let Ok((g, mut cola)) = registry_queue_init::<Estado>(&cx) else { return };
        let q = cola.handle();
        let (Ok(gestor), Ok(seat)) = (g.bind::<WlDataDeviceManager, _, _>(&q, 1..=3, ()), g.bind::<WlSeat, _, _>(&q, 1..=5, ())) else { return };
        let c = Arc::new(Comun { cx: cx.clone(), cola: q.clone(), gestor: gestor.clone(), disp: Mutex::new(None), oferta: Mutex::new(None), serie: Mutex::new(None), fuente: Mutex::new(None) });
        *bloquear(&c.disp) = Some(gestor.get_data_device(&seat, &q, ()));
        let _ = COMUN.set(c.clone());
        let mut e = Estado { c, teclado: None, raton: None };
        while cola.blocking_dispatch(&mut e).is_ok() {}
    });
}

/// Takes ownership of the clipboard, offering text and HTML. Returns whether it could.
pub fn copiar(texto: String, html: String) -> bool {
    let Some(c) = COMUN.get() else { return false };
    let Some(serie) = *bloquear(&c.serie) else { return false };
    let disp = bloquear(&c.disp);
    let Some(d) = disp.as_ref() else { return false };
    let f = c.gestor.create_data_source(&c.cola, Arc::new((texto, html)));
    for t in TEXTOS.iter().chain([&HTML]) {
        f.offer(t.to_string());
    }
    d.set_selection(Some(&f), serie);
    if let Some(v) = bloquear(&c.fuente).replace(f) {
        v.destroy();
    }
    c.cx.flush().is_ok()
}

/// HTML of what is on the clipboard, if it carries any.
pub fn html() -> Option<String> {
    let c = COMUN.get()?;
    let (r, w) = std::io::pipe().ok()?;
    {
        let g = bloquear(&c.oferta);
        let o = g.as_ref()?;
        o.receive(HTML.into(), w.as_fd());
    }
    c.cx.flush().ok()?;
    drop(w);
    // If whoever offers it does not answer, it is pasted without formatting.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut v = vec![];
        let _ = r.take(MAX).read_to_end(&mut v);
        let _ = tx.send(v);
    });
    let v = rx.recv_timeout(Duration::from_millis(800)).ok()?;
    decodificar(&v)
}

/// Some browsers give it in UTF-16 with its byte order mark at the start.
pub(crate) fn decodificar(v: &[u8]) -> Option<String> {
    let s = match v {
        [0xFF, 0xFE, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xFE, 0xFF, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, r @ ..] => String::from_utf8_lossy(r).into_owned(),
        r => String::from_utf8_lossy(r).into_owned(),
    };
    let s = s.trim_matches('\0').to_string();
    (!s.trim().is_empty()).then_some(s)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn utf16_y_utf8() {
        let mut v = vec![0xFF, 0xFE];
        v.extend("<b>ñ</b>".encode_utf16().flat_map(|u| u.to_le_bytes()));
        assert_eq!(decodificar(&v).as_deref(), Some("<b>ñ</b>"));
        assert_eq!(decodificar(b"\xEF\xBB\xBF<p>a</p>\0").as_deref(), Some("<p>a</p>"));
        assert_eq!(decodificar(b"  "), None);
    }
}
