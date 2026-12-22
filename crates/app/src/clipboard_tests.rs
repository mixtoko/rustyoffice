//! The Wayland tests need a compositor of their own: they run only when
//! `RUSTYOFFICE_WAYLAND_TEST_DISPLAY` names one (a socket in `XDG_RUNTIME_DIR` or a full path),
//! so they never touch the desktop they run in. `tools/wayland_clipboard_tests.sh` starts a
//! weston of its own with the kiosk shell, which gives the keyboard to the newest window (headless
//! with a fake seat, or before weston 15 on a private Xvfb), and runs them.
use super::*;
use crate::clip::{Ready, Render, Source};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use wayland_client::protocol::{wl_buffer, wl_compositor, wl_shm, wl_shm_pool, wl_surface};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

fn connect() -> Option<Connection> {
    let name = std::env::var("RUSTYOFFICE_WAYLAND_TEST_DISPLAY").ok().filter(|s| !s.is_empty())?;
    let path = if name.starts_with('/') { name.into() } else { std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join(name) };
    Some(Connection::from_socket(UnixStream::connect(path).expect("the test compositor answers")).unwrap())
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(20), "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A 1×1 window, so the compositor gives the program the keyboard (and with it, a serial).
struct Win {
    _base: xdg_wm_base::XdgWmBase,
    _surface: wl_surface::WlSurface,
    _top: xdg_toplevel::XdgToplevel,
}
struct WinState {
    shm: wl_shm::WlShm,
    surface: wl_surface::WlSurface,
    mapped: bool,
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WinState {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
macro_rules! quiet {
    ($($t:ty),*) => {$(
        impl Dispatch<$t, ()> for WinState {
            fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
        }
    )*};
}
quiet!(wl_compositor::WlCompositor, wl_shm::WlShm, wl_shm_pool::WlShmPool, wl_buffer::WlBuffer, wl_surface::WlSurface, xdg_toplevel::XdgToplevel);
impl Dispatch<xdg_wm_base::XdgWmBase, ()> for WinState {
    fn event(_: &mut Self, b: &xdg_wm_base::XdgWmBase, e: xdg_wm_base::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let xdg_wm_base::Event::Ping { serial } = e {
            b.pong(serial);
        }
    }
}
impl Dispatch<xdg_surface::XdgSurface, ()> for WinState {
    fn event(s: &mut Self, x: &xdg_surface::XdgSurface, e: xdg_surface::Event, _: &(), _: &Connection, q: &QueueHandle<Self>) {
        let xdg_surface::Event::Configure { serial } = e else { return };
        x.ack_configure(serial);
        if !s.mapped {
            // A memfd with one white pixel.
            let fd = rustix_memfd();
            let pool = s.shm.create_pool(fd.as_fd(), 4, q, ());
            let b = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Xrgb8888, q, ());
            s.surface.attach(Some(&b), 0, 0);
            s.mapped = true;
        }
        s.surface.commit();
    }
}
fn rustix_memfd() -> OwnedFd {
    use std::os::fd::FromRawFd;
    // SAFETY: memfd_create with a constant name; the descriptor is owned from here on.
    let fd = unsafe { libc::memfd_create(c"rusty-test".as_ptr(), libc::MFD_CLOEXEC) };
    assert!(fd >= 0);
    // SAFETY: just created.
    let f = unsafe { OwnedFd::from_raw_fd(fd) };
    std::fs::File::from(f.try_clone().unwrap()).write_all(&[255; 4]).unwrap();
    f
}
impl Win {
    fn open(cx: &Connection) -> Win {
        let (g, mut queue) = registry_queue_init::<WinState>(cx).unwrap();
        let q = queue.handle();
        let comp: wl_compositor::WlCompositor = g.bind(&q, 1..=4, ()).unwrap();
        let shm: wl_shm::WlShm = g.bind(&q, 1..=1, ()).unwrap();
        let base: xdg_wm_base::XdgWmBase = g.bind(&q, 1..=1, ()).unwrap();
        let surface = comp.create_surface(&q, ());
        let x = base.get_xdg_surface(&surface, &q, ());
        let top = x.get_toplevel(&q, ());
        top.set_title("rusty clipboard test".into());
        surface.commit();
        let mut s = WinState { shm, surface: surface.clone(), mapped: false };
        while !s.mapped {
            queue.blocking_dispatch(&mut s).unwrap();
        }
        // Pings keep coming; a thread answers them for as long as the test lasts.
        std::thread::spawn(move || while queue.blocking_dispatch(&mut s).is_ok() {});
        Win { _base: base, _surface: surface, _top: top }
    }
}

/// A program with its window and its clipboard, focused once it has a serial.
fn program() -> Option<(Wayland, Win, Connection)> {
    let cx = connect()?;
    let w = Wayland::start(cx.clone(), None);
    until("the globals", || w.ready());
    let win = Win::open(&cx);
    until("the keyboard", || w.c().is_some_and(|c| lock(&c.serial).is_some()));
    Some((w, win, cx))
}

/// Counts how often it is made.
struct Counted(AtomicUsize, Vec<u8>);
impl Render for Counted {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::PNG]
    }
    fn render(&self, _: &str) -> Option<Vec<u8>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Some(self.1.clone())
    }
}

#[test]
fn formats_go_to_another_program_only_when_asked() {
    let Some((mut a, _wa, _ca)) = program() else { return };
    let png: Vec<u8> = b"\x89PNG\r\n\x1a\n".iter().copied().chain((0..3_000_000u32).map(|i| (i * 7) as u8)).collect();
    let r = Arc::new(Counted(AtomicUsize::new(0), png.clone()));
    let html: Arc<dyn Render> = Arc::new(Ready(clip::HTML, Arc::new(b"<b>h\xc3\xa9llo</b>".to_vec())));
    let t = "héllo ñ € ✓\nsecond line";
    assert!(a.copy(Offer::new(t.into(), Some(Arc::new(clip::Both(html, r.clone()))))));
    // Its own copy is read without the compositor.
    assert_eq!(a.text().as_deref(), Some(t));
    // Another program comes forward and finds every format.
    let Some((mut b, _wb, _cb)) = program() else { return };
    until("the offer", || b.has(clip::PNG));
    assert!(b.has(clip::HTML) && !b.has(clip::SHAPES));
    assert_eq!(r.0.load(Ordering::SeqCst), 0, "nothing made before it is asked for");
    assert_eq!(b.text().as_deref(), Some(t));
    assert_eq!(b.html().as_deref(), Some("<b>héllo</b>"));
    assert!(b.read(clip::PNG) == Some(png.clone()), "a big picture arrives whole");
    assert!(b.read(clip::PNG) == Some(png), "and again");
    assert_eq!(r.0.load(Ordering::SeqCst), 1, "made once, however often it is asked");
    // The second program copies: the first one's offer is over.
    assert!(b.copy(Offer::text("other")));
    until("the cancel", || a.own().is_none());
    assert_eq!(b.text().as_deref(), Some("other"));
}

#[test]
fn a_big_copy_does_not_wait_for_the_reader() {
    let Some((a, _wa, _ca)) = program() else { return };
    let big: String = (0..1_000_000).map(|i| format!("line {i} ñ\n")).collect();
    let n = big.len();
    let t = Instant::now();
    assert!(a.copy(Offer::text(big)));
    assert!(t.elapsed() < Duration::from_secs(2), "copying does not wait");
    let Some((mut b, _wb, _cb)) = program() else { return };
    until("the offer", || b.has("text/plain;charset=utf-8"));
    assert_eq!(b.text().map(|s| s.len()), Some(n));
}

#[test]
fn an_image_from_another_program_is_pasted() {
    let Some((a, _wa, _ca)) = program() else { return };
    let png = clip::encode_png(&image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]))).unwrap();
    assert!(a.copy(Offer::new(String::new(), Some(Arc::new(Ready("image/png", Arc::new(png.clone())))))));
    let Some((mut b, _wb, _cb)) = program() else { return };
    until("the offer", || b.has(clip::PNG));
    assert_eq!(b.text(), None, "no text offered");
    assert_eq!(b.image(), Some(png));
}

#[test]
fn without_primary_in_the_compositor_nothing_is_offered() {
    let Some((w, _win, _cx)) = program() else { return };
    if w.has_primary() {
        // The compositor has it: selecting offers PRIMARY, and unselecting withdraws it.
        w.selection_changed(true);
        assert!(w.owns_primary());
        w.selection_changed(false);
        assert!(!w.owns_primary());
    } else {
        w.selection_changed(true);
        assert!(!w.owns_primary() && w.read_primary().is_none());
    }
}

/// wl-clipboard, the programs most scripts use, if it is installed.
fn wl(cmd: &str) -> Option<std::process::Command> {
    let name = std::env::var("RUSTYOFFICE_WAYLAND_TEST_DISPLAY").ok()?;
    let found = std::process::Command::new(cmd).arg("--version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok();
    found.then(|| {
        let mut c = std::process::Command::new(cmd);
        c.env("WAYLAND_DISPLAY", name).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        c
    })
}

#[test]
fn other_programs_read_and_give_formats() {
    let (Some(mut copy), Some(mut paste)) = (wl("wl-copy"), wl("wl-paste")) else { return };
    let Some((a, _wa, _ca)) = program() else { return };
    let html: Arc<dyn Render> = Arc::new(Ready(clip::HTML, Arc::new(b"<table><tr><td>1</td></tr></table>".to_vec())));
    assert!(a.copy(Offer::new("1".into(), Some(html))));
    let o = paste.arg("--list-types").output().unwrap();
    let types = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(types.lines().any(|l| l == "text/html") && types.lines().any(|l| l == "text/plain;charset=utf-8"), "{types}");
    let o = wl("wl-paste").unwrap().args(["--no-newline", "--type", "text/html"]).output().unwrap();
    assert_eq!(o.stdout, b"<table><tr><td>1</td></tr></table>");
    // And the other way: what wl-copy offers, in the format asked for.
    let mut child = copy.args(["--foreground", "--type", "text/html", "<b>from wl-copy</b>"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    until("wl-copy's offer", || a.own().is_none());
    let Some((mut b, _wb, _cb)) = program() else { return };
    until("the offer", || b.has(clip::HTML));
    let h = b.html();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(h.as_deref(), Some("<b>from wl-copy</b>"));
}

// ---------- Other programs that misbehave (security review of wave 6) ----------

#[test]
fn a_trickling_owner_cannot_hold_the_window() {
    // One byte every 0.5 s, forever: the silence limit alone would never end it.
    let (r, mut w) = std::io::pipe().unwrap();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s = stop.clone();
    let t = std::thread::spawn(move || {
        while !s.load(Ordering::SeqCst) && w.write_all(b"x").is_ok() {
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    let start = Instant::now();
    assert_eq!(drain(r, Instant::now() + Duration::from_millis(1500)), None);
    // Without a limit it would never return: the margin is for slow machines.
    assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    stop.store(true, Ordering::SeqCst);
    t.join().unwrap();
    // One that answers is read whole.
    let (r, mut w) = std::io::pipe().unwrap();
    w.write_all(b"hola").unwrap();
    drop(w);
    assert_eq!(drain(r, Instant::now() + READ_LIMIT).as_deref(), Some(&b"hola"[..]));
}

#[test]
fn a_reader_that_never_reads_is_given_up_and_capped() {
    // The write ends at its deadline, not when the reader decides.
    let (r, w) = std::io::pipe().unwrap();
    let start = Instant::now();
    write_until(&OwnedFd::from(w), &vec![7u8; 4 << 20], Instant::now() + Duration::from_millis(300));
    assert!(start.elapsed() < Duration::from_secs(10));
    drop(r);
    // At most MAX_WRITES at once; the rest are refused right away.
    let writes = Arc::new(AtomicUsize::new(0));
    let big = Arc::new(vec![1u8; 1 << 20]);
    let mut readers = vec![];
    for _ in 0..40 {
        let (r, w) = std::io::pipe().unwrap();
        readers.push(r);
        let b = big.clone();
        send(OwnedFd::from(w), &writes, move || Some(Bytes::Made(b)));
    }
    until("the writers to start", || writes.load(Ordering::SeqCst) == MAX_WRITES);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(writes.load(Ordering::SeqCst), MAX_WRITES);
    // Readers that go away free them.
    drop(readers);
    until("the writers to end", || writes.load(Ordering::SeqCst) == 0);
}
