//! Dropping files on the window under Wayland. winit does not offer it yet.
//! Uses the same connection with its own queue, as smithay-clipboard does.
use crate::ui::{EventSender, Event};
use std::io::Read;
use std::os::fd::AsFd;
use std::path::PathBuf;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_data_device::*, wl_data_device_manager::*, wl_data_offer::*, wl_registry, wl_seat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};

const KIND: &str = "text/uri-list";

struct State {
    sender: EventSender,
    offer: Option<WlDataOffer>,
    /// Where the pointer is, in the surface.
    at: (f32, f32),
    cx: Connection,
}

/// Local paths from a `text/uri-list` list.
pub fn paths(s: &[u8]) -> Vec<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    s.split(|b| *b == b'\n')
        .filter_map(|l| {
            let l = l.strip_suffix(b"\r").unwrap_or(l);
            let r = l.strip_prefix(b"file://")?;
            let r = &r[r.iter().position(|b| *b == b'/')?..];
            let mut v = Vec::with_capacity(r.len());
            let mut i = 0;
            while i < r.len() {
                let hex = (r[i] == b'%')
                    .then(|| r.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()))
                    .flatten();
                v.push(hex.unwrap_or(r[i]));
                i += if hex.is_some() { 3 } else { 1 };
            }
            (!v.contains(&0)).then(|| PathBuf::from(std::ffi::OsString::from_vec(v)))
        })
        .take(50)
        .collect()
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(_: &mut Self, _: &wl_seat::WlSeat, _: wl_seat::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlDataDeviceManager, ()> for State {
    fn event(_: &mut Self, _: &WlDataDeviceManager, _: <WlDataDeviceManager as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlDataOffer, std::sync::Mutex<bool>> for State {
    fn event(_: &mut Self, _: &WlDataOffer, e: <WlDataOffer as Proxy>::Event, d: &std::sync::Mutex<bool>, _: &Connection, _: &QueueHandle<Self>) {
        if let wayland_client::protocol::wl_data_offer::Event::Offer { mime_type } = e {
            if mime_type == KIND {
                *d.lock().unwrap_or_else(|e| e.into_inner()) = true;
            }
        }
    }
}
impl Dispatch<WlDataDevice, ()> for State {
    fn event(s: &mut Self, _: &WlDataDevice, e: <WlDataDevice as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wayland_client::protocol::wl_data_device::Event as E;
        match e {
            E::Enter { serial, id: Some(o), x, y, .. } => {
                s.at = (x as f32, y as f32);
                let accepted = o.data::<std::sync::Mutex<bool>>().is_some_and(|d| *d.lock().unwrap_or_else(|e| e.into_inner()));
                if accepted {
                    o.accept(serial, Some(KIND.into()));
                    if o.version() >= 3 {
                        o.set_actions(DndAction::Copy, DndAction::Copy);
                    }
                    (s.sender)(Event::Dragging(true));
                    s.offer = Some(o);
                } else {
                    o.accept(serial, None);
                    o.destroy();
                }
            }
            E::Motion { x, y, .. } => s.at = (x as f32, y as f32),
            E::Leave => {
                if let Some(o) = s.offer.take() {
                    o.destroy();
                    (s.sender)(Event::Dragging(false));
                }
            }
            E::Drop => {
                let Some(o) = s.offer.take() else { return };
                let v = std::io::pipe().ok().and_then(|(r, w)| {
                    o.receive(KIND.into(), w.as_fd());
                    s.cx.flush().ok()?;
                    drop(w);
                    let mut v = vec![];
                    r.take(1 << 20).read_to_end(&mut v).ok()?;
                    Some(v)
                });
                if o.version() >= 3 {
                    o.finish();
                }
                o.destroy();
                (s.sender)(Event::Dropped(paths(&v.unwrap_or_default()), Some(s.at)));
            }
            // Clipboard: smithay-clipboard handles it.
            E::Selection { id: Some(o) } => o.destroy(),
            _ => {}
        }
    }
    event_created_child!(State, WlDataDevice, [
        EVT_DATA_OFFER_OPCODE => (WlDataOffer, std::sync::Mutex::new(false)),
    ]);
}

/// # Safety
/// `screen` must be a valid `wl_display` until the process ends.
pub unsafe fn listen(screen: *mut std::ffi::c_void, sender: EventSender) {
    let b = wayland_backend::client::Backend::from_foreign_display(screen.cast());
    let cx = Connection::from_backend(b);
    std::thread::spawn(move || {
        let Ok((g, mut queue)) = registry_queue_init::<State>(&cx) else { return };
        let q = queue.handle();
        let (Ok(m), Ok(a)) = (g.bind::<WlDataDeviceManager, _, _>(&q, 1..=3, ()), g.bind::<wl_seat::WlSeat, _, _>(&q, 1..=1, ())) else {
            return;
        };
        let _d = m.get_data_device(&a, &q, ());
        let mut e = State { sender, offer: None, at: (0., 0.), cx };
        while queue.blocking_dispatch(&mut e).is_ok() {}
    });
    let _ = WEnum::Value(DndAction::Copy);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_list() {
        let v = paths(b"# c\r\nfile:///a%20b/%C3%B1.docx\r\nhttps://x/y\r\nfile://equipo/c%.xlsx\n");
        assert_eq!(v, [PathBuf::from("/a b/ñ.docx"), PathBuf::from("/c%.xlsx")]);
        assert!(paths(b"file:///a%00b").is_empty());
    }
}
