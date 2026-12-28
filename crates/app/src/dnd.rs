//! Dropping files on the windows under Wayland. winit does not offer it yet.
//! Uses the same connection with its own queue, as smithay-clipboard does.
use crate::ui::Event;
use std::io::Read;
use std::os::fd::AsFd;
use std::path::PathBuf;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_data_device::*, wl_data_device_manager::*, wl_data_offer::*, wl_registry, wl_seat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};

const KIND: &str = "text/uri-list";

struct State {
    /// Gets the surface the files are over (its `wl_surface`) and what happens. The compositor
    /// tells it for every window of the program.
    sender: Box<dyn Fn(usize, Event)>,
    surface: usize,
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
            E::Enter { serial, surface, id: Some(o), x, y } => {
                s.surface = surface.id().as_ptr() as usize;
                s.at = (x as f32, y as f32);
                let accepted = o.data::<std::sync::Mutex<bool>>().is_some_and(|d| *d.lock().unwrap_or_else(|e| e.into_inner()));
                if accepted {
                    o.accept(serial, Some(KIND.into()));
                    if o.version() >= 3 {
                        o.set_actions(DndAction::Copy, DndAction::Copy);
                    }
                    (s.sender)(s.surface, Event::Dragging(true));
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
                    (s.sender)(s.surface, Event::Dragging(false));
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
                (s.sender)(s.surface, Event::Dropped(paths(&v.unwrap_or_default()), Some(s.at)));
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
pub unsafe fn listen(screen: *mut std::ffi::c_void, sender: impl Fn(usize, Event) + Send + 'static) {
    let b = wayland_backend::client::Backend::from_foreign_display(screen.cast());
    let cx = Connection::from_backend(b);
    std::thread::spawn(move || {
        let Ok((g, mut queue)) = registry_queue_init::<State>(&cx) else { return };
        let q = queue.handle();
        let (Ok(m), Ok(a)) = (g.bind::<WlDataDeviceManager, _, _>(&q, 1..=3, ()), g.bind::<wl_seat::WlSeat, _, _>(&q, 1..=1, ())) else {
            return;
        };
        let _d = m.get_data_device(&a, &q, ());
        let mut e = State { sender: Box::new(sender), surface: 0, offer: None, at: (0., 0.), cx };
        while queue.blocking_dispatch(&mut e).is_ok() {}
    });
    let _ = WEnum::Value(DndAction::Copy);
}

/// The compositor takes the program for gone, with all its windows. The connection stays, although nothing
/// goes through it any more: the threads that listen to it, those of the clipboard too, get an error and end.
/// # Safety
/// `screen` must be a valid `wl_display`.
pub unsafe fn hang_up(screen: *mut std::ffi::c_void) -> bool {
    use std::os::fd::AsRawFd;
    let b = wayland_backend::client::Backend::from_foreign_display(screen.cast());
    libc::shutdown(b.poll_fd().as_raw_fd(), libc::SHUT_RDWR) == 0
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

    /// A compositor with nothing but what files are dropped with. Once there are two surfaces and
    /// someone listens, files pass over the first one and are dropped on the second.
    fn compositor(mut s: std::os::unix::net::UnixStream) -> Option<()> {
        use std::io::Write;
        fn word(b: &[u8], i: usize) -> u32 {
            u32::from_ne_bytes(b[i..i + 4].try_into().unwrap())
        }
        fn string(v: &mut Vec<u8>, t: &str) {
            v.extend((t.len() as u32 + 1).to_ne_bytes());
            v.extend(t.as_bytes());
            v.resize(v.len() + 4 - t.len() % 4, 0);
        }
        let mut input = s.try_clone().ok()?;
        let mut out = |object: u32, code: u32, args: &[u8]| {
            let mut v = object.to_ne_bytes().to_vec();
            v.extend(((args.len() as u32 + 8) << 16 | code).to_ne_bytes());
            v.extend(args);
            s.write_all(&v).ok()
        };
        let words = |v: &[u32]| v.iter().flat_map(|x| x.to_ne_bytes()).collect::<Vec<u8>>();
        let mut kinds = std::collections::HashMap::from([(1, "wl_display".to_string())]);
        let mut surfaces = vec![];
        loop {
            let mut head = [0; 8];
            input.read_exact(&mut head).ok()?;
            let (object, size, code) = (word(&head, 0), (word(&head, 4) >> 16) as usize, word(&head, 4) & 0xffff);
            let mut b = vec![0; size - 8];
            input.read_exact(&mut b).ok()?;
            match (kinds.get(&object).map_or("", |k| k.as_str()), code) {
                ("wl_display", 0) => {
                    out(word(&b, 0), 0, &words(&[1]))?;
                    out(1, 1, &b[..4])?;
                }
                ("wl_display", 1) => {
                    kinds.insert(word(&b, 0), "wl_registry".into());
                    for (n, name, version) in [(1, "wl_compositor", 4), (2, "wl_seat", 1), (3, "wl_data_device_manager", 3)] {
                        let mut v = words(&[n]);
                        string(&mut v, name);
                        v.extend(words(&[version]));
                        out(word(&b, 0), 0, &v)?;
                    }
                }
                ("wl_registry", 0) => {
                    let k = ["wl_compositor", "wl_seat", "wl_data_device_manager"][word(&b, 0) as usize - 1];
                    kinds.insert(word(&b, b.len() - 4), k.into());
                }
                ("wl_compositor", 0) => surfaces.push(word(&b, 0)),
                ("wl_data_device_manager", 1) => {
                    let device = word(&b, 0);
                    for (i, end) in [(0, 2), (1, 4)] {
                        let offer = 0xff00_0000 + i;
                        out(device, 0, &words(&[offer]))?;
                        let mut v = vec![];
                        string(&mut v, KIND);
                        out(offer, 0, &v)?;
                        out(device, 1, &words(&[7, surfaces[i as usize], 30 << 8, 40 << 8, offer]))?;
                        out(device, end, &[])?;
                    }
                }
                _ => {}
            }
        }
    }
    struct Quiet;
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Quiet {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    wayland_client::delegate_noop!(Quiet: ignore wayland_client::protocol::wl_compositor::WlCompositor);
    wayland_client::delegate_noop!(Quiet: ignore wayland_client::protocol::wl_surface::WlSurface);
    /// The other side sees the end, and the threads that listened end too, with the connection still there.
    #[test]
    fn hung_up() {
        use std::io::Read;
        let (here, mut there) = std::os::unix::net::UnixStream::pair().unwrap();
        // Without libwayland on the machine there is nothing to try.
        let Ok(cx) = Connection::from_socket(here) else { return };
        there.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        // SAFETY: the connection lives until the end of the test.
        unsafe { listen(cx.backend().display_ptr().cast(), move |_, _| drop(tx.send(()))) };
        // It is waiting for the answer to what it asked.
        there.read_exact(&mut [0; 12]).unwrap();
        // SAFETY: as before.
        assert!(unsafe { hang_up(cx.backend().display_ptr().cast()) });
        there.read_to_end(&mut vec![]).unwrap();
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(20)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected));
        assert!(cx.roundtrip().is_err());
    }
    /// Each window hears only of the files over it, though the compositor tells it all together.
    #[test]
    fn files_over_one_of_two_windows() {
        let (here, there) = std::os::unix::net::UnixStream::pair().unwrap();
        // Without libwayland on the machine there is nothing to try.
        let Ok(cx) = Connection::from_socket(here) else { return };
        std::thread::spawn(move || compositor(there));
        let (g, mut queue) = registry_queue_init::<Quiet>(&cx).unwrap();
        let q = queue.handle();
        let c = g.bind::<wayland_client::protocol::wl_compositor::WlCompositor, _, _>(&q, 1..=4, ()).unwrap();
        let windows = [c.create_surface(&q, ()), c.create_surface(&q, ())];
        queue.roundtrip(&mut Quiet).unwrap();
        let [one, two] = windows.each_ref().map(|w| w.id().as_ptr() as usize);
        let (tx, rx) = std::sync::mpsc::channel();
        // SAFETY: the connection lives until the end of the test, and the thread only answers to it.
        unsafe { listen(cx.backend().display_ptr().cast(), move |s, e| drop(tx.send((s, e)))) };
        let next = || rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        assert!(matches!(next(), (s, Event::Dragging(true)) if s == one));
        assert!(matches!(next(), (s, Event::Dragging(false)) if s == one));
        assert!(matches!(next(), (s, Event::Dragging(true)) if s == two));
        assert!(matches!(next(), (s, Event::Dropped(_, Some(at))) if s == two && at == (30., 40.)));
        // The thread keeps using the connection.
        std::mem::forget((cx, queue));
    }
}
