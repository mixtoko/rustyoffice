//! Keeps the screen on during a slide show, as nobody touches the keyboard while a slide is being
//! explained: idle-inhibit on Wayland, and what each system has elsewhere. It ends when the
//! value is dropped, and by itself if the program dies.
use std::process::Child;
use winit::window::Window;

/// While it lives, the screen stays on.
#[allow(dead_code)] // Only to be dropped.
pub enum Awake {
    /// A program that keeps it on until its input ends.
    Program(Child),
    #[cfg(all(unix, not(target_os = "macos")))]
    Wayland(wayland::Inhibitor),
    #[cfg(any(windows, clip_check))]
    Thread(Windows),
}
impl Drop for Awake {
    fn drop(&mut self) {
        if let Awake::Program(c) = self {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Keeps the screen on for the show in this window. It is dropped before the window.
pub fn keep(w: &Window) -> Option<Awake> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
        if let (Ok(RawDisplayHandle::Wayland(d)), Ok(RawWindowHandle::Wayland(s))) = (w.display_handle().map(|d| d.as_raw()), w.window_handle().map(|h| h.as_raw())) {
            // SAFETY: the display and the surface are this window's, which is still alive.
            if let Some(i) = unsafe { wayland::inhibit(d.display.as_ptr(), s.surface.as_ptr()) } {
                return Some(Awake::Wayland(i));
            }
        }
        let why = "--why=Slide show";
        // Each desktop listens to its own; `cat` ends with this program, as its input does.
        let all: [(&str, &[&str]); 3] = [("gnome-session-inhibit", &["--inhibit", "idle", "cat"]), ("kde-inhibit", &["--power", "--screenSaver", "cat"]), ("systemd-inhibit", &["--what=idle", "--who=RustyImpress", why, "cat"])];
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let skip = if desktop.contains("GNOME") { 0 } else if desktop.contains("KDE") { 1 } else { 2 };
        all[skip..].iter().find_map(|(p, a)| program(p, a))
    }
    #[cfg(target_os = "macos")]
    {
        let _ = w;
        // It ends with this program.
        program("/usr/bin/caffeinate", &["-d", "-w", &std::process::id().to_string()])
    }
    #[cfg(windows)]
    {
        let _ = w;
        Some(Awake::Thread(Windows::keep()))
    }
}
#[cfg(unix)]
fn program(p: &str, a: &[&str]) -> Option<Awake> {
    use std::process::{Command, Stdio};
    // They speak to the desktop: not from the tests or a command without a window.
    if !crate::outside::is_open() {
        return None;
    }
    Command::new(p).args(a).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok().map(Awake::Program)
}

#[cfg(any(windows, clip_check))]
pub struct Windows(());
#[cfg(any(windows, clip_check))]
#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
}
#[cfg(any(windows, clip_check))]
#[cfg_attr(not(windows), allow(dead_code))]
impl Windows {
    fn keep() -> Windows {
        // SAFETY: it only takes flags. ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED,
        // for this thread, the one of the windows.
        unsafe { SetThreadExecutionState(0x8000_0003) };
        Windows(())
    }
}
#[cfg(any(windows, clip_check))]
impl Drop for Windows {
    fn drop(&mut self) {
        // SAFETY: as above; ES_CONTINUOUS alone takes back what was asked.
        unsafe { SetThreadExecutionState(0x8000_0000) };
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod wayland {
    use std::ffi::c_void;
    use wayland_backend::client::{Backend, ObjectId};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_registry, wl_surface::WlSurface};
    use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
    use wayland_protocols::wp::idle_inhibit::zv1::client::{zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1};

    struct Nothing;
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Nothing {
        fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
    }
    wayland_client::delegate_noop!(Nothing: ignore ZwpIdleInhibitManagerV1);
    wayland_client::delegate_noop!(Nothing: ignore ZwpIdleInhibitorV1);

    pub struct Inhibitor {
        inhibitor: ZwpIdleInhibitorV1,
        cx: Connection,
    }
    impl Drop for Inhibitor {
        fn drop(&mut self) {
            self.inhibitor.destroy();
            let _ = self.cx.flush();
        }
    }
    /// # Safety
    /// `screen` and `surface` are the window's live `wl_display` and `wl_surface`, and the display
    /// outlives what is returned.
    pub unsafe fn inhibit(screen: *mut c_void, surface: *mut c_void) -> Option<Inhibitor> {
        let cx = Connection::from_backend(Backend::from_foreign_display(screen.cast()));
        let (g, mut queue) = registry_queue_init::<Nothing>(&cx).ok()?;
        let q = queue.handle();
        let m: ZwpIdleInhibitManagerV1 = g.bind(&q, 1..=1, ()).ok()?;
        let id = ObjectId::from_ptr(WlSurface::interface(), surface.cast()).ok()?;
        let inhibitor = m.create_inhibitor(&WlSurface::from_id(&cx, id).ok()?, &q, ());
        m.destroy();
        let i = Inhibitor { inhibitor, cx };
        queue.roundtrip(&mut Nothing).ok()?;
        Some(i)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::{Read, Write};
        use std::os::unix::net::UnixStream;
        use std::sync::mpsc::Sender;
        use wayland_client::protocol::wl_compositor::WlCompositor;
        wayland_client::delegate_noop!(Nothing: ignore WlCompositor);
        wayland_client::delegate_noop!(Nothing: ignore WlSurface);

        const GLOBALS: [&str; 2] = ["wl_compositor", "zwp_idle_inhibit_manager_v1"];

        /// As much of a compositor as this needs, with its first `n` globals. It says when the
        /// screen is kept on, by which surface, and when it is not.
        fn compositor(mut c: UnixStream, n: usize, say: Sender<(bool, u32)>) {
            let word = |v: &[u8], i: usize| u32::from_ne_bytes(v[i * 4..i * 4 + 4].try_into().unwrap());
            let mut kinds = std::collections::HashMap::from([(1u32, "display")]);
            let event = |c: &mut UnixStream, id: u32, op: u32, body: &[u8]| {
                let mut m = [id.to_ne_bytes(), ((8 + body.len() as u32) << 16 | op).to_ne_bytes()].concat();
                m.extend(body);
                let _ = c.write_all(&m);
            };
            let mut head = [0; 8];
            while c.read_exact(&mut head).is_ok() {
                let (id, op) = (word(&head, 0), word(&head, 1) & 0xFFFF);
                let mut b = vec![0; (word(&head, 1) >> 16) as usize - 8];
                c.read_exact(&mut b).unwrap();
                match (kinds.get(&id).copied(), op) {
                    // sync: the answer, and its object is free again.
                    (Some("display"), 0) => {
                        event(&mut c, word(&b, 0), 0, &[0; 4]);
                        event(&mut c, 1, 1, &b[..4]);
                    }
                    (Some("display"), 1) => {
                        kinds.insert(word(&b, 0), "registry");
                        for (k, g) in GLOBALS.iter().take(n).enumerate() {
                            let mut m = [(k as u32).to_ne_bytes(), (g.len() as u32 + 1).to_ne_bytes()].concat();
                            m.extend(g.bytes());
                            m.resize(8 + (g.len() + 4) / 4 * 4, 0);
                            m.extend(1u32.to_ne_bytes());
                            event(&mut c, word(&b, 0), 0, &m);
                        }
                    }
                    (Some("registry"), 0) => _ = kinds.insert(word(&b, b.len() / 4 - 1), GLOBALS[word(&b, 0) as usize]),
                    (Some("zwp_idle_inhibit_manager_v1"), 1) => {
                        kinds.insert(word(&b, 0), "inhibitor");
                        let _ = say.send((true, word(&b, 1)));
                    }
                    (Some("inhibitor"), 0) => _ = say.send((false, 0)),
                    _ => {}
                }
            }
        }
        /// What the compositor was told, by a window that keeps the screen on for a while.
        fn told(globals: usize) -> Option<(bool, u32, Vec<(bool, u32)>)> {
            let (ours, theirs) = UnixStream::pair().unwrap();
            let (say, heard) = std::sync::mpsc::channel();
            let server = std::thread::spawn(move || compositor(theirs, globals, say));
            // Without the Wayland library there is nothing to test.
            let cx = Connection::from_socket(ours).ok()?;
            let (g, mut queue) = registry_queue_init::<Nothing>(&cx).unwrap();
            let q = queue.handle();
            let surface = g.bind::<WlCompositor, _, _>(&q, 1..=1, ()).unwrap().create_surface(&q, ());
            // SAFETY: the connection and the surface outlive the inhibitor.
            let i = unsafe { inhibit(cx.backend().display_ptr().cast(), surface.id().as_ptr().cast()) };
            let kept = i.is_some();
            drop(i);
            queue.roundtrip(&mut Nothing).unwrap();
            let id = surface.id().protocol_id();
            drop((q, g, queue, surface, cx));
            server.join().unwrap();
            Some((kept, id, heard.iter().collect()))
        }
        #[test]
        fn keeps_the_screen_on_and_lets_go() {
            let Some((kept, id, v)) = told(2) else { return };
            assert!(kept);
            assert_eq!(v, [(true, id), (false, 0)]);
            // A compositor that cannot is told nothing.
            assert_eq!(told(1).map(|t| (t.0, t.2)), Some((false, vec![])));
        }
    }
}
