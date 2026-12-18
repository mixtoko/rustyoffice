//! Clipboard and PRIMARY selection on Wayland, on the window's connection with a queue and a
//! thread of their own, like `dnd`. What is copied is offered in every format it has (text, HTML,
//! PNG, shapes); each format is made only when another program asks for it, and written on a
//! thread of its own, so a big copy never stalls the window. Text selected here is offered as
//! PRIMARY and asked from the window only when another program wants it (`Event::PrimaryRequested`).
//! Nothing runs while nobody copies or pastes: the thread sleeps on the socket.
use crate::clip::{self, Offer};
use crate::ui::{Event, EventSender};
use std::io::Read;
use std::os::fd::{AsFd, AsRawFd, OwnedFd};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_data_device, wl_data_device::WlDataDevice, wl_data_device_manager::WlDataDeviceManager, wl_data_offer, wl_data_offer::WlDataOffer, wl_data_source, wl_data_source::WlDataSource, wl_keyboard, wl_keyboard::WlKeyboard, wl_pointer, wl_pointer::WlPointer, wl_registry, wl_seat, wl_seat::WlSeat};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::primary_selection::zv1::client::{
    zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1 as PrimaryManager, zwp_primary_selection_device_v1, zwp_primary_selection_device_v1::ZwpPrimarySelectionDeviceV1 as PrimaryDevice, zwp_primary_selection_offer_v1,
    zwp_primary_selection_offer_v1::ZwpPrimarySelectionOfferV1 as PrimaryOffer, zwp_primary_selection_source_v1, zwp_primary_selection_source_v1::ZwpPrimarySelectionSourceV1 as PrimarySource,
};

const TEXTS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];
/// How long another program may stay silent while it sends what is pasted.
const PATIENCE: Duration = Duration::from_millis(1000);
/// The most one read may take, however the other program trickles it…
const READ_LIMIT: Duration = Duration::from_secs(3);
/// …and all the reads of one paste together: the window waits for them.
const PASTE_LIMIT: Duration = Duration::from_secs(5);
/// How long a program that asked for what we copied has to take it.
const WRITE_LIMIT: Duration = Duration::from_secs(20);
/// Writes to other programs at the same time; more requests are refused (their pipe closed).
const MAX_WRITES: usize = 16;

/// Formats an offer of another program carries, as they arrive.
type Mimes = Mutex<Vec<String>>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct Common {
    cx: Connection,
    queue: QueueHandle<State>,
    manager: WlDataDeviceManager,
    device: WlDataDevice,
    primary: Option<(PrimaryManager, PrimaryDevice)>,
    /// Serial of the last key or button press: taking a selection needs one.
    serial: Mutex<Option<u32>>,
    /// What another program has on the clipboard and as PRIMARY.
    offer: Mutex<Option<WlDataOffer>>,
    primary_offer: Mutex<Option<PrimaryOffer>>,
    /// Ours, until another program takes it.
    source: Mutex<Option<(WlDataSource, Arc<Offer>)>>,
    primary_source: Mutex<Option<PrimarySource>>,
    /// Requests for our PRIMARY waiting for the window's text.
    waiting: Mutex<Vec<OwnedFd>>,
    sender: Option<EventSender>,
    /// Writes to other programs under way.
    writes: Arc<AtomicUsize>,
    /// Until when the paste under way may keep reading.
    paste_until: Mutex<Option<Instant>>,
}

struct State {
    c: Arc<Common>,
    keyboard: Option<WlKeyboard>,
    mouse: Option<WlPointer>,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlDataDeviceManager, ()> for State {
    fn event(_: &mut Self, _: &WlDataDeviceManager, _: <WlDataDeviceManager as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<PrimaryManager, ()> for State {
    fn event(_: &mut Self, _: &PrimaryManager, _: <PrimaryManager as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}
impl Dispatch<WlSeat, ()> for State {
    fn event(s: &mut Self, seat: &WlSeat, e: wl_seat::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(c) } = e {
            if c.contains(wl_seat::Capability::Keyboard) && s.keyboard.is_none() {
                s.keyboard = Some(seat.get_keyboard(q, ()));
            }
            if c.contains(wl_seat::Capability::Pointer) && s.mouse.is_none() {
                s.mouse = Some(seat.get_pointer(q, ()));
            }
        }
    }
}
impl Dispatch<WlKeyboard, ()> for State {
    fn event(s: &mut Self, _: &WlKeyboard, e: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        // The keymap descriptor closes itself when dropped.
        if let wl_keyboard::Event::Enter { serial, .. } | wl_keyboard::Event::Key { serial, .. } = e {
            *lock(&s.c.serial) = Some(serial);
        }
    }
}
impl Dispatch<WlPointer, ()> for State {
    fn event(s: &mut Self, _: &WlPointer, e: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_pointer::Event::Button { serial, .. } = e {
            *lock(&s.c.serial) = Some(serial);
        }
    }
}
impl Dispatch<WlDataOffer, Mimes> for State {
    fn event(_: &mut Self, _: &WlDataOffer, e: wl_data_offer::Event, d: &Mimes, _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = e {
            let mut v = lock(d);
            if v.len() < 256 {
                v.push(mime_type);
            }
        }
    }
}
impl Dispatch<PrimaryOffer, Mimes> for State {
    fn event(_: &mut Self, _: &PrimaryOffer, e: zwp_primary_selection_offer_v1::Event, d: &Mimes, _: &Connection, _: &QueueHandle<Self>) {
        if let zwp_primary_selection_offer_v1::Event::Offer { mime_type } = e {
            let mut v = lock(d);
            if v.len() < 256 {
                v.push(mime_type);
            }
        }
    }
}
impl Dispatch<WlDataDevice, ()> for State {
    fn event(s: &mut Self, _: &WlDataDevice, e: wl_data_device::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        use wl_data_device::Event as E;
        match e {
            E::Selection { id } => {
                if let Some(v) = std::mem::replace(&mut *lock(&s.c.offer), id) {
                    v.destroy();
                }
            }
            // Drag and drop is handled by `dnd`.
            E::Enter { id: Some(o), .. } => o.destroy(),
            _ => {}
        }
    }
    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, Mutex::new(vec![])),
    ]);
}
impl Dispatch<PrimaryDevice, ()> for State {
    fn event(s: &mut Self, _: &PrimaryDevice, e: zwp_primary_selection_device_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let zwp_primary_selection_device_v1::Event::Selection { id } = e {
            if let Some(v) = std::mem::replace(&mut *lock(&s.c.primary_offer), id) {
                v.destroy();
            }
        }
    }
    event_created_child!(State, PrimaryDevice, [
        zwp_primary_selection_device_v1::EVT_DATA_OFFER_OPCODE => (PrimaryOffer, Mutex::new(vec![])),
    ]);
}
impl Dispatch<WlDataSource, Arc<Offer>> for State {
    fn event(s: &mut Self, f: &WlDataSource, e: wl_data_source::Event, o: &Arc<Offer>, _: &Connection, _: &QueueHandle<Self>) {
        match e {
            wl_data_source::Event::Send { mime_type, fd } => {
                // Made and written apart: the reader may be slow, and making it may take a while.
                let o = o.clone();
                let text = TEXTS.contains(&mime_type.as_str());
                send(fd, &s.c.writes, move || if text { Some(Bytes::Text(o)) } else { o.get(&mime_type).map(Bytes::Made) });
            }
            wl_data_source::Event::Cancelled => {
                let mut g = lock(&s.c.source);
                if g.as_ref().is_some_and(|x| &x.0 == f) {
                    *g = None;
                }
                f.destroy();
            }
            _ => {}
        }
    }
}
impl Dispatch<PrimarySource, ()> for State {
    fn event(s: &mut Self, f: &PrimarySource, e: zwp_primary_selection_source_v1::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match e {
            zwp_primary_selection_source_v1::Event::Send { fd, .. } => {
                let mut w = lock(&s.c.waiting);
                // Whoever asked so many times without an answer is not waiting any more.
                if w.len() < 32 {
                    w.push(fd);
                }
                drop(w);
                if let Some(em) = &s.c.sender {
                    em(Event::PrimaryRequested);
                }
            }
            zwp_primary_selection_source_v1::Event::Cancelled => {
                let mut g = lock(&s.c.primary_source);
                if g.as_ref() == Some(f) {
                    *g = None;
                }
                f.destroy();
            }
            _ => {}
        }
    }
}

/// What is written to another program: the copied text (kept once, in the offer) or a format.
enum Bytes {
    Text(Arc<Offer>),
    Made(Arc<Vec<u8>>),
}
impl Bytes {
    fn get(&self) -> &[u8] {
        match self {
            Bytes::Text(o) => o.text.as_bytes(),
            Bytes::Made(v) => v,
        }
    }
}
/// Writes to a program that asked, on a thread of its own, giving up after `WRITE_LIMIT`: one
/// that never reads costs a thread for a while, not forever. Past `MAX_WRITES` at once, or if no
/// thread can be had, the request is refused by closing its pipe.
fn send(fd: OwnedFd, writes: &Arc<AtomicUsize>, make: impl FnOnce() -> Option<Bytes> + Send + 'static) {
    if writes.fetch_add(1, Ordering::SeqCst) >= MAX_WRITES {
        writes.fetch_sub(1, Ordering::SeqCst);
        return;
    }
    let w = writes.clone();
    let done = w.clone();
    let r = std::thread::Builder::new().name("clipboard-write".into()).spawn(move || {
        if let Some(b) = make() {
            write_until(&fd, b.get(), Instant::now() + WRITE_LIMIT);
        }
        done.fetch_sub(1, Ordering::SeqCst);
    });
    if r.is_err() {
        w.fetch_sub(1, Ordering::SeqCst);
    }
}
/// Writes without blocking past `until`.
fn write_until(fd: &OwnedFd, mut b: &[u8], until: Instant) {
    let raw = fd.as_raw_fd();
    // SAFETY: flags of a descriptor we own.
    unsafe {
        let f = libc::fcntl(raw, libc::F_GETFL);
        if f >= 0 {
            libc::fcntl(raw, libc::F_SETFL, f | libc::O_NONBLOCK);
        }
    }
    while !b.is_empty() {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        let mut p = libc::pollfd { fd: raw, events: libc::POLLOUT, revents: 0 };
        // SAFETY: one valid descriptor, borrowed for the call.
        let n = unsafe { libc::poll(&mut p, 1, left.as_millis().min(i32::MAX as u128) as i32) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n <= 0 || p.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 && p.revents & libc::POLLOUT == 0 {
            return;
        }
        // SAFETY: the slice is valid for its length.
        let k = unsafe { libc::write(raw, b.as_ptr().cast(), b.len().min(1 << 20)) };
        if k < 0 {
            let e = std::io::Error::last_os_error().kind();
            if e == std::io::ErrorKind::Interrupted || e == std::io::ErrorKind::WouldBlock {
                continue;
            }
            return;
        }
        b = &b[k as usize..];
    }
}

/// Reads what another program sends through a pipe, giving up if it stays silent or takes past
/// `until` in all.
fn drain(r: std::io::PipeReader, until: Instant) -> Option<Vec<u8>> {
    let mut v = vec![];
    let mut buf = vec![0u8; 64 << 10];
    let mut r = r;
    loop {
        let left = until.saturating_duration_since(Instant::now()).min(PATIENCE);
        if left.is_zero() {
            return None;
        }
        let mut p = libc::pollfd { fd: r.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid descriptor, borrowed for the call.
        let n = unsafe { libc::poll(&mut p, 1, left.as_millis() as i32) };
        if n == 0 {
            return None;
        }
        if n < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return None;
        }
        match r.read(&mut buf) {
            Ok(0) => return Some(v),
            Ok(k) if v.len() + k <= clip::MAX_READ => v.extend_from_slice(&buf[..k]),
            Ok(_) => return None,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// The Wayland clipboard of the window.
#[derive(Clone, Default)]
pub struct Wayland(Arc<OnceLock<Arc<Common>>>);

impl Wayland {
    /// # Safety
    /// `screen` must be a valid `wl_display` until the process ends.
    pub unsafe fn listen(screen: *mut std::ffi::c_void, sender: EventSender) -> Wayland {
        let b = wayland_backend::client::Backend::from_foreign_display(screen.cast());
        Self::start(Connection::from_backend(b), Some(sender))
    }
    /// Binds the globals on a thread of its own and stays there answering.
    pub fn start(cx: Connection, sender: Option<EventSender>) -> Wayland {
        let w = Wayland::default();
        let cell = w.0.clone();
        std::thread::Builder::new()
            .name("wayland-clipboard".into())
            .spawn(move || {
                let Ok((g, mut queue)) = registry_queue_init::<State>(&cx) else { return };
                let q = queue.handle();
                let (Ok(manager), Ok(seat)) = (g.bind::<WlDataDeviceManager, _, _>(&q, 1..=3, ()), g.bind::<WlSeat, _, _>(&q, 1..=5, ())) else { return };
                let device = manager.get_data_device(&seat, &q, ());
                let primary = g.bind::<PrimaryManager, _, _>(&q, 1..=1, ()).ok().map(|m| {
                    let d = m.get_device(&seat, &q, ());
                    (m, d)
                });
                let c = Arc::new(Common {
                    cx: cx.clone(),
                    queue: q.clone(),
                    manager,
                    device,
                    primary,
                    serial: Mutex::new(None),
                    offer: Mutex::new(None),
                    primary_offer: Mutex::new(None),
                    source: Mutex::new(None),
                    primary_source: Mutex::new(None),
                    waiting: Mutex::new(vec![]),
                    sender,
                    writes: Arc::default(),
                    paste_until: Mutex::new(None),
                });
                let _ = cell.set(c.clone());
                let mut e = State { c, keyboard: None, mouse: None };
                while queue.blocking_dispatch(&mut e).is_ok() {}
            })
            .ok();
        w
    }
    fn c(&self) -> Option<&Arc<Common>> {
        self.0.get()
    }
    /// The globals are bound (tests wait for it).
    #[cfg(test)]
    fn ready(&self) -> bool {
        self.c().is_some()
    }

    /// Takes the clipboard with what was copied. Returns whether it could.
    pub fn copy(&self, o: Arc<Offer>) -> bool {
        let Some(c) = self.c() else { return false };
        let Some(serial) = *lock(&c.serial) else { return false };
        let f = c.manager.create_data_source(&c.queue, o.clone());
        if o.has_text() {
            for t in TEXTS {
                f.offer(t.into());
            }
        }
        for m in o.formats() {
            f.offer(m.into());
        }
        c.device.set_selection(Some(&f), serial);
        if let Some(v) = lock(&c.source).replace((f, o)) {
            v.0.destroy();
        }
        c.cx.flush().is_ok()
    }
    /// What we have on the clipboard, while nobody else takes it.
    fn own(&self) -> Option<Arc<Offer>> {
        lock(&self.c()?.source).as_ref().map(|x| x.1.clone())
    }
    fn mimes_of(o: &WlDataOffer) -> Vec<String> {
        o.data::<Mimes>().map(|d| lock(d).clone()).unwrap_or_default()
    }
    fn receive(&self, mime: &str, primary: bool) -> Option<Vec<u8>> {
        let c = self.c()?;
        let (r, w) = std::io::pipe().ok()?;
        if primary {
            let g = lock(&c.primary_offer);
            g.as_ref()?.receive(mime.into(), w.as_fd());
        } else {
            let g = lock(&c.offer);
            g.as_ref()?.receive(mime.into(), w.as_fd());
        }
        c.cx.flush().ok()?;
        drop(w);
        let now = Instant::now();
        let until = lock(&c.paste_until).filter(|u| *u > now).map_or(now + READ_LIMIT, |u| u.min(now + READ_LIMIT));
        drain(r, until)
    }
    /// A paste (or a middle click) starts: its reads share `PASTE_LIMIT`.
    fn start_paste(&self) {
        if let Some(c) = self.c() {
            *lock(&c.paste_until) = Some(Instant::now() + PASTE_LIMIT);
        }
    }
    fn offered(&self, primary: bool) -> Vec<String> {
        let Some(c) = self.c() else { return vec![] };
        if primary {
            lock(&c.primary_offer).as_ref().and_then(|o| o.data::<Mimes>().map(|d| lock(d).clone())).unwrap_or_default()
        } else {
            lock(&c.offer).as_ref().map(Self::mimes_of).unwrap_or_default()
        }
    }
    fn text_of(&self, primary: bool) -> Option<String> {
        let m = self.offered(primary);
        let t = TEXTS.iter().find(|t| m.iter().any(|x| x == *t))?;
        let v = self.receive(t, primary)?;
        let s = if *t == "STRING" { v.iter().map(|&b| char::from(b)).collect() } else { String::from_utf8_lossy(&v).into_owned() };
        let s = s.trim_end_matches('\0');
        (!s.is_empty()).then(|| s.to_string())
    }

    // ---------- PRIMARY ----------

    /// The window's selection is now empty or not: PRIMARY follows it.
    pub fn selection_changed(&self, has: bool) {
        let Some(c) = self.c() else { return };
        let Some((m, d)) = &c.primary else { return };
        let mut g = lock(&c.primary_source);
        match (has, g.is_some()) {
            (true, false) => {
                let Some(serial) = *lock(&c.serial) else { return };
                let f = m.create_source(&c.queue, ());
                for t in TEXTS {
                    f.offer(t.into());
                }
                d.set_selection(Some(&f), serial);
                *g = Some(f);
            }
            (false, true) => {
                if let Some(serial) = *lock(&c.serial) {
                    d.set_selection(None, serial);
                }
                if let Some(f) = g.take() {
                    f.destroy();
                }
            }
            _ => return,
        }
        let _ = c.cx.flush();
    }
    /// Whether the compositor has a PRIMARY selection (weston, for one, has none).
    pub fn has_primary(&self) -> bool {
        self.c().is_some_and(|c| c.primary.is_some())
    }
    pub fn owns_primary(&self) -> bool {
        self.c().is_some_and(|c| lock(&c.primary_source).is_some())
    }
    /// What another program has selected.
    pub fn read_primary(&self) -> Option<String> {
        self.start_paste();
        self.text_of(true)
    }
    /// The window's selected text, now that another program asked for it.
    pub fn answer_primary(&self, text: Option<String>) {
        let Some(c) = self.c() else { return };
        let fds = std::mem::take(&mut *lock(&c.waiting));
        if fds.is_empty() {
            return;
        }
        // Each reader on its own: one that does not read does not hold up the others.
        let b = Arc::new(text.unwrap_or_default().into_bytes());
        for fd in fds {
            let b = b.clone();
            send(fd, &c.writes, move || Some(Bytes::Made(b)));
        }
    }
}

impl clip::Source for Wayland {
    fn text(&mut self) -> Option<String> {
        // A paste starts here.
        self.start_paste();
        if let Some(o) = self.own() {
            return o.has_text().then(|| o.text.clone());
        }
        self.text_of(false)
    }
    fn has(&mut self, mime: &str) -> bool {
        match self.own() {
            Some(o) => o.has(mime),
            None => self.offered(false).iter().any(|m| m == mime),
        }
    }
    fn read(&mut self, mime: &str) -> Option<Vec<u8>> {
        match self.own() {
            Some(o) => o.get(mime).map(|v| v.to_vec()),
            None => self.receive(mime, false).filter(|v| !v.is_empty()),
        }
    }
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
