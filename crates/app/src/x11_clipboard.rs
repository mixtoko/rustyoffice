//! X11 clipboard without external tools: the CLIPBOARD and PRIMARY selections, plain text,
//! HTML and images, large transfers in pieces (INCR) both ways, and the hand-over to the
//! clipboard manager on exit, so what was copied outlives the window.
//!
//! It has its own X connection: winit reads every event of its own, and the selection requests
//! sent to one of its windows would be lost there. A single thread sleeps on the socket and only
//! wakes for selection traffic, so being idle costs nothing. Nothing is opened until the first
//! copy, paste or selection (see `Lazy`).
use crate::clip::{self, Offer};
use crate::ui::{EventSender, Event};
use std::collections::HashMap;
use std::ffi::CString;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Property, PropertyNotifyEvent, SelectionClearEvent, SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass, PROPERTY_NOTIFY_EVENT, SELECTION_CLEAR_EVENT, SELECTION_NOTIFY_EVENT, SELECTION_REQUEST_EVENT};
use x11rb::x11_utils::TryParse;
use x11rb::xcb_ffi::XCBConnection;
use x11rb::{CURRENT_TIME, NONE};

/// The most that is read from another program (images included).
const MAX_READ: usize = 64 << 20;
/// How long another program may stay silent before a paste gives up.
const PATIENCE: Duration = Duration::from_millis(1000);
/// The most one read may take in all, however the owner trickles its pieces.
const READ_LIMIT: Duration = Duration::from_secs(4);
/// A transfer in pieces nobody asks to continue is dropped after this.
const STALE: Duration = Duration::from_secs(10);

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        TIMESTAMP,
        MULTIPLE,
        INCR,
        ATOM_PAIR,
        UTF8_STRING,
        TEXT,
        CLIPBOARD_MANAGER,
        SAVE_TARGETS,
        TEXT_PLAIN_UTF8: b"text/plain;charset=utf-8",
        TEXT_PLAIN: b"text/plain",
        HTML: b"text/html",
        RTF: b"text/rtf",
        PNG: b"image/png",
        JPEG: b"image/jpeg",
        GIF: b"image/gif",
        BMP: b"image/bmp",
        SHAPES: b"application/x-rustyoffice-shapes",
        TRANSFER: b"_RUSTYOFFICE_SELECTION",
        STAMP: b"_RUSTYOFFICE_TIMESTAMP",
    }
}

/// The two selections people use: Ctrl+C/Ctrl+V and select/middle click.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Selection {
    Clipboard,
    Primary,
}
impl Selection {
    fn index(self) -> usize {
        self as usize
    }
}

/// What is offered on a selection.
#[derive(Clone, Debug)]
pub enum Content {
    Data(Arc<Offer>),
    /// The window's current selection: the text is asked for only when another program wants it,
    /// so selecting costs nothing however long the selection is.
    Deferred,
}

/// The formats another program offers, asked once per paste.
#[derive(Debug, Default)]
pub struct Available {
    text: Option<Atom>,
    targets: Vec<Atom>,
    /// What we offer ourselves, read without going through the server.
    own: Option<Content>,
}
impl Available {
    #[cfg(test)]
    fn has_text(&self) -> bool {
        self.text.is_some() || matches!(&self.own, Some(Content::Data(o)) if !o.text.is_empty())
    }
}

struct Owned {
    content: Content,
    time: u32,
}
struct Read {
    selection: Atom,
    incr: bool,
    kind: Atom,
    data: Vec<u8>,
    last: Instant,
    done: Option<Option<(Atom, Vec<u8>)>>,
}
/// A transfer in pieces to another program.
struct Sending {
    window: Window,
    property: Atom,
    kind: Atom,
    data: Vec<u8>,
    pos: usize,
    last: Instant,
}
#[derive(Default)]
struct State {
    owned: [Option<Owned>; 2],
    /// Waiting for a server timestamp to take the selection.
    claims: [Option<Content>; 2],
    read: Option<Read>,
    sending: Vec<Sending>,
    deferred: Vec<(SelectionRequestEvent, Instant)>,
}

struct Inner {
    conn: XCBConnection,
    window: Window,
    root: Window,
    atoms: Atoms,
    /// Bigger than this goes in INCR pieces of this size.
    chunk: usize,
    state: Mutex<State>,
    changed: Condvar,
    /// One read at a time: they share the transfer property.
    reading: Mutex<()>,
    on_deferred: OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// Formats of other programs asked for by name.
    names: Mutex<HashMap<String, Atom>>,
}

/// Result of converting our content to a target.
enum Conv {
    Done(Atom, u8, Vec<u8>),
    Later,
    No,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn atoms32(v: &[Atom]) -> Vec<u8> {
    v.iter().flat_map(|a| a.to_ne_bytes()).collect()
}
/// STRING is Latin-1; what does not fit becomes `?`.
fn latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?')).collect()
}

/// A connection to the X server that serves and reads selections.
#[derive(Clone)]
pub struct Clipboard(Arc<Inner>);

impl Clipboard {
    /// Connects to `display`, or to `DISPLAY` with `None`, and starts the thread that answers.
    pub fn connect(display: Option<&str>) -> Option<Clipboard> {
        let name = match display {
            Some(d) => Some(CString::new(d).ok()?),
            None => None,
        };
        let (conn, screen) = XCBConnection::connect(name.as_deref()).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let window = conn.generate_id().ok()?;
        // Never mapped: it only carries the selections and their properties.
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        conn.create_window(0, window, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).ok()?;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        let chunk = (conn.maximum_request_bytes() / 4).clamp(4096, 1 << 20) & !3;
        let i = Arc::new(Inner { conn, window, root, atoms, chunk, state: Mutex::default(), changed: Condvar::new(), reading: Mutex::new(()), on_deferred: OnceLock::new(), names: Mutex::default() });
        let w = i.clone();
        std::thread::Builder::new()
            .name("x11-clipboard".into())
            .spawn(move || {
                // Blocks on the socket: no timer, no CPU while nothing happens.
                while let Ok(e) = w.conn.wait_for_raw_event() {
                    w.handle(&e);
                }
            })
            .ok()?;
        Some(Clipboard(i))
    }

    /// Takes the selection with this content.
    pub fn set(&self, s: Selection, c: Content) {
        let i = &self.0;
        lock(&i.state).claims[s.index()] = Some(c);
        // A zero-length append comes back as PropertyNotify with a server timestamp
        // (ICCCM 2.1): ownership is taken with it on the event thread.
        let _ = i.conn.change_property(PropMode::APPEND, i.window, i.atoms.STAMP, AtomEnum::STRING, 8, 0, &[]);
        let _ = i.conn.flush();
    }
    /// Gives the selection up, if it is ours.
    pub fn clear(&self, s: Selection) {
        let i = &self.0;
        let mut st = lock(&i.state);
        st.claims[s.index()] = None;
        if let Some(o) = st.owned[s.index()].take() {
            let _ = i.conn.set_selection_owner(NONE, i.selection(s), o.time);
            let _ = i.conn.flush();
        }
    }
    /// Whether the selection is ours (or about to be).
    pub fn owns(&self, s: Selection) -> bool {
        let st = lock(&self.0.state);
        st.owned[s.index()].is_some() || st.claims[s.index()].is_some()
    }
    /// Called on the event thread when another program asks for the deferred content; the
    /// answer goes through `answer_deferred`.
    pub fn on_deferred(&self, f: impl Fn() + Send + Sync + 'static) {
        let _ = self.0.on_deferred.set(Box::new(f));
    }
    /// The text of the deferred selection, now that it was asked for (`None`: nothing selected).
    pub fn answer_deferred(&self, text: Option<&str>) {
        let i = &self.0;
        let v = std::mem::take(&mut lock(&i.state).deferred);
        let o = Content::Data(Offer::text(text.unwrap_or_default()));
        for (r, _) in v {
            i.answer(&r, &o, CURRENT_TIME);
        }
        let _ = i.conn.flush();
    }

    /// What the owner of the selection offers. `None` if nobody owns it.
    pub fn available(&self, s: Selection) -> Option<Available> {
        let i = &self.0;
        // Copied a moment ago and still waiting for its timestamp: it is ours already.
        if let Some(c) = &lock(&i.state).claims[s.index()] {
            return Some(Available { own: Some(c.clone()), ..Default::default() });
        }
        let sel = i.selection(s);
        let owner = i.conn.get_selection_owner(sel).ok()?.reply().ok()?.owner;
        if owner == NONE {
            return None;
        }
        if owner == i.window {
            let own = lock(&i.state).owned[s.index()].as_ref().map(|o| o.content.clone());
            return Some(Available { own, ..Default::default() });
        }
        let a = &i.atoms;
        let Some((_, t)) = i.convert(sel, a.TARGETS, PATIENCE) else {
            // Very old programs do not answer TARGETS: try the usual text.
            return Some(Available { text: Some(a.UTF8_STRING), ..Default::default() });
        };
        let t: Vec<Atom> = t.chunks_exact(4).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]])).take(1024).collect();
        let text = [a.UTF8_STRING, a.TEXT_PLAIN_UTF8, AtomEnum::STRING.into(), a.TEXT, a.TEXT_PLAIN].into_iter().find(|x| t.contains(x));
        Some(Available { text, targets: t, own: None })
    }
    /// Whether the selection carries a format (a MIME type such as `text/html`).
    pub fn has(&self, av: &Available, mime: &str) -> bool {
        match &av.own {
            Some(Content::Data(o)) => o.has(mime),
            Some(Content::Deferred) => false,
            None => self.0.atom(mime).is_some_and(|x| av.targets.contains(&x)),
        }
    }
    /// The data of a format of the selection.
    pub fn read(&self, s: Selection, av: &Available, mime: &str) -> Option<Vec<u8>> {
        if let Some(c) = &av.own {
            return match c {
                Content::Data(o) => o.get(mime).map(|v| v.to_vec()),
                Content::Deferred => None,
            };
        }
        let i = &self.0;
        let x = i.atom(mime).filter(|x| av.targets.contains(x))?;
        let (_, v) = i.convert(i.selection(s), x, PATIENCE)?;
        (!v.is_empty()).then_some(v)
    }
    /// Plain text of the selection.
    pub fn text(&self, s: Selection, av: &Available) -> Option<String> {
        if let Some(c) = &av.own {
            return match c {
                Content::Data(o) => (!o.text.is_empty()).then(|| o.text.clone()),
                Content::Deferred => None,
            };
        }
        let i = &self.0;
        let (kind, v) = i.convert(i.selection(s), av.text?, PATIENCE)?;
        let s = if kind == AtomEnum::STRING.into() || kind == i.atoms.TEXT_PLAIN {
            v.iter().map(|&b| char::from(b)).collect()
        } else {
            String::from_utf8_lossy(&v).into_owned()
        };
        let s = s.trim_end_matches('\0');
        (!s.is_empty()).then(|| s.to_string())
    }
    /// HTML of the selection, if it carries any.
    #[cfg(test)]
    pub fn html(&self, s: Selection, av: &Available) -> Option<String> {
        clip::decode_text(&self.read(s, av, clip::HTML)?)
    }
    /// The image of the selection, in the first format the owner offers.
    #[cfg(test)]
    pub fn image(&self, s: Selection, av: &Available) -> Option<Vec<u8>> {
        clip::IMAGES.iter().find(|m| self.has(av, m)).and_then(|m| self.read(s, av, m))
    }

    /// On exit: if a clipboard manager runs, it takes a copy of what was copied here
    /// (freedesktop clipboard manager specification).
    pub fn hand_over(&self) {
        let i = &self.0;
        if !matches!(lock(&i.state).owned[0], Some(Owned { content: Content::Data(_), .. })) {
            return;
        }
        let a = &i.atoms;
        if i.conn.get_selection_owner(a.CLIPBOARD_MANAGER).ok().and_then(|c| c.reply().ok()).is_none_or(|r| r.owner == NONE) {
            return;
        }
        // The manager asks for the formats meanwhile; the event thread answers.
        let _ = i.convert(a.CLIPBOARD_MANAGER, a.SAVE_TARGETS, Duration::from_secs(2));
    }

    /// Sends `_NET_ACTIVE_WINDOW` for `window` with the time the user asked for it, and ends
    /// the launch feedback of `startup_id` (the second process exits without a window).
    pub fn activate(&self, window: u32, startup_id: &str) {
        let i = &self.0;
        let time = startup_time(startup_id).unwrap_or(CURRENT_TIME);
        let atom = |n: &[u8]| i.conn.intern_atom(false, n).ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
        if let Some(active) = atom(b"_NET_ACTIVE_WINDOW") {
            // Source 1: an application acting on the user's request, with its timestamp.
            let ev = x11rb::protocol::xproto::ClientMessageEvent::new(32, window, active, [1, time, 0, 0, 0]);
            let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
            let _ = i.conn.send_event(false, i.root, mask, ev);
        }
        if let (Some(begin), Some(more)) = (atom(b"_NET_STARTUP_INFO_BEGIN"), atom(b"_NET_STARTUP_INFO")) {
            for (n, piece) in startup_remove(startup_id).chunks(20).enumerate() {
                let mut d = [0u8; 20];
                d[..piece.len()].copy_from_slice(piece);
                let ev = x11rb::protocol::xproto::ClientMessageEvent::new(8, i.window, if n == 0 { begin } else { more }, d);
                let _ = i.conn.send_event(false, i.root, EventMask::PROPERTY_CHANGE, ev);
            }
        }
        let _ = i.conn.flush();
    }
}

/// The time of the click that launched the program, which window managers trust to give focus.
fn startup_time(id: &str) -> Option<u32> {
    id.rsplit_once("_TIME")?.1.parse().ok()
}
/// The startup notification message that ends a launch, NUL-terminated as the spec asks.
fn startup_remove(id: &str) -> Vec<u8> {
    let mut v = b"remove: ID=".to_vec();
    for c in id.bytes() {
        if matches!(c, b' ' | b'"' | b'\\') {
            v.push(b'\\');
        }
        v.push(c);
    }
    v.push(0);
    v
}

impl Inner {
    /// The atom of a format name, asked to the server once.
    fn atom(&self, name: &str) -> Option<Atom> {
        let a = &self.atoms;
        let known = [(clip::HTML, a.HTML), (clip::RTF, a.RTF), (clip::PNG, a.PNG), (clip::SHAPES, a.SHAPES), ("image/jpeg", a.JPEG), ("image/gif", a.GIF), ("image/bmp", a.BMP)];
        if let Some(k) = known.iter().find(|k| k.0 == name) {
            return Some(k.1);
        }
        if let Some(x) = lock(&self.names).get(name) {
            return Some(*x);
        }
        let x = self.conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom;
        lock(&self.names).insert(name.to_string(), x);
        Some(x)
    }
    /// The format name of an atom we offer.
    fn mime(&self, x: Atom) -> Option<&'static str> {
        let a = &self.atoms;
        [(a.HTML, clip::HTML), (a.RTF, clip::RTF), (a.PNG, clip::PNG), (a.SHAPES, clip::SHAPES), (a.JPEG, "image/jpeg"), (a.GIF, "image/gif"), (a.BMP, "image/bmp")].into_iter().find(|k| k.0 == x).map(|k| k.1)
    }
    fn selection(&self, s: Selection) -> Atom {
        match s {
            Selection::Clipboard => self.atoms.CLIPBOARD,
            Selection::Primary => AtomEnum::PRIMARY.into(),
        }
    }
    fn index(&self, a: Atom) -> Option<usize> {
        if a == self.atoms.CLIPBOARD {
            Some(0)
        } else if a == Atom::from(AtomEnum::PRIMARY) {
            Some(1)
        } else {
            None
        }
    }

    /// Asks the owner of `selection` for `target` and waits for it, as long as the owner keeps
    /// sending within `patience`.
    fn convert(&self, selection: Atom, target: Atom, patience: Duration) -> Option<(Atom, Vec<u8>)> {
        self.convert_until(selection, target, patience, Instant::now() + READ_LIMIT)
    }
    fn convert_until(&self, selection: Atom, target: Atom, patience: Duration, end: Instant) -> Option<(Atom, Vec<u8>)> {
        let _one = lock(&self.reading);
        lock(&self.state).read = Some(Read { selection, incr: false, kind: NONE, data: vec![], last: Instant::now(), done: None });
        let sent = self.conn.delete_property(self.window, self.atoms.TRANSFER).is_ok() && self.conn.convert_selection(self.window, selection, target, self.atoms.TRANSFER, CURRENT_TIME).is_ok() && self.conn.flush().is_ok();
        let mut st = lock(&self.state);
        loop {
            let r = st.read.as_mut()?;
            if let Some(d) = r.done.take().filter(|_| sent) {
                st.read = None;
                return d;
            }
            let left = patience.saturating_sub(r.last.elapsed()).min(end.saturating_duration_since(Instant::now()));
            if !sent || left.is_zero() {
                st.read = None;
                return None;
            }
            st = self.changed.wait_timeout(st, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
    fn finish(&self, st: &mut State, d: Option<(Atom, Vec<u8>)>) {
        if let Some(r) = &mut st.read {
            r.done = Some(d);
        }
        self.changed.notify_all();
    }

    /// Only the four selection events are parsed: the generic parser would bring in every
    /// extension's events, which this thread never sees.
    fn handle(&self, e: &[u8]) {
        match e.first().map(|t| t & 0x7f) {
            Some(SELECTION_REQUEST_EVENT) => {
                if let Ok((r, _)) = SelectionRequestEvent::try_parse(e) {
                    self.request(r);
                }
            }
            Some(SELECTION_CLEAR_EVENT) => {
                let Ok((c, _)) = SelectionClearEvent::try_parse(e) else { return };
                let mut st = lock(&self.state);
                if let Some(i) = self.index(c.selection) {
                    // An older loss arriving after a new claim does not count.
                    if st.owned[i].as_ref().is_some_and(|o| c.time >= o.time) {
                        st.owned[i] = None;
                    }
                }
            }
            Some(SELECTION_NOTIFY_EVENT) => match SelectionNotifyEvent::try_parse(e) {
                Ok((n, _)) if n.requestor == self.window => self.notified(n),
                _ => {}
            },
            Some(PROPERTY_NOTIFY_EVENT) => match PropertyNotifyEvent::try_parse(e) {
                Ok((p, _)) if p.window == self.window => {
                    if p.atom == self.atoms.STAMP && p.state == Property::NEW_VALUE {
                        self.take_ownership(p.time);
                    } else if p.atom == self.atoms.TRANSFER && p.state == Property::NEW_VALUE {
                        self.piece();
                    }
                }
                Ok((p, _)) if p.state == Property::DELETE => self.send_next(p.window, p.atom),
                _ => {}
            },
            _ => {}
        }
    }

    fn take_ownership(&self, time: u32) {
        let mut taken = vec![];
        {
            let mut st = lock(&self.state);
            for (i, s) in [Selection::Clipboard, Selection::Primary].into_iter().enumerate() {
                if let Some(c) = st.claims[i].take() {
                    let _ = self.conn.set_selection_owner(self.window, self.selection(s), time);
                    st.owned[i] = Some(Owned { content: c, time });
                    taken.push((i, s));
                }
            }
        }
        // Somebody with a later timestamp may have won.
        for (i, s) in taken {
            let owner = self.conn.get_selection_owner(self.selection(s)).ok().and_then(|c| c.reply().ok()).map(|r| r.owner);
            if owner != Some(self.window) {
                let mut st = lock(&self.state);
                if st.owned[i].as_ref().is_some_and(|o| o.time == time) {
                    st.owned[i] = None;
                }
            }
        }
    }

    // ---------- Serving ----------

    fn request(&self, r: SelectionRequestEvent) {
        let content = {
            let st = lock(&self.state);
            self.index(r.selection).and_then(|i| st.owned[i].as_ref()).filter(|o| r.time == CURRENT_TIME || r.time >= o.time).map(|o| (o.content.clone(), o.time))
        };
        match content {
            Some((c, time)) => self.answer(&r, &c, time),
            None => self.reply(&r, NONE),
        }
        let _ = self.conn.flush();
    }
    fn answer(&self, r: &SelectionRequestEvent, c: &Content, time: u32) {
        // Obsolete clients leave the property out: the target names it then (ICCCM 2.2).
        let property = if r.property == NONE { r.target } else { r.property };
        if r.target == self.atoms.MULTIPLE {
            let ok = r.property != NONE && self.multiple(r, c, time);
            return self.reply(r, if ok { property } else { NONE });
        }
        match self.conv(c, time, r.target) {
            Conv::Done(kind, format, data) => {
                self.write(r.requestor, property, kind, format, data);
                self.reply(r, property);
            }
            Conv::Later => {
                {
                    let mut st = lock(&self.state);
                    // Whoever asked long ago has given up.
                    st.deferred.retain(|(r, t)| {
                        let fresh = t.elapsed() < STALE;
                        if !fresh {
                            self.reply(r, NONE);
                        }
                        fresh
                    });
                    if st.deferred.len() < 32 {
                        st.deferred.push((*r, Instant::now()));
                    } else {
                        self.reply(r, NONE);
                    }
                }
                if let Some(f) = self.on_deferred.get() {
                    f();
                }
            }
            Conv::No => self.reply(r, NONE),
        }
    }
    /// Several targets in one request: pairs of (target, property) in an ATOM_PAIR property.
    fn multiple(&self, r: &SelectionRequestEvent, c: &Content, time: u32) -> bool {
        let Some(p) = self.conn.get_property(false, r.requestor, r.property, AtomEnum::ANY, 0, 1024).ok().and_then(|c| c.reply().ok()) else { return false };
        let Some(v) = p.value32() else { return false };
        let mut v: Vec<u32> = v.collect();
        for pair in v.chunks_exact_mut(2) {
            match self.conv(c, time, pair[0]) {
                Conv::Done(kind, format, data) if pair[1] != NONE && pair[0] != self.atoms.MULTIPLE => self.write(r.requestor, pair[1], kind, format, data),
                // A failed conversion is marked with None in place of its property.
                _ => pair[1] = NONE,
            }
        }
        self.conn.change_property(PropMode::REPLACE, r.requestor, r.property, p.type_, 32, v.len() as u32, &atoms32(&v)).is_ok()
    }
    fn conv(&self, c: &Content, time: u32, target: Atom) -> Conv {
        let a = &self.atoms;
        let string: Atom = AtomEnum::STRING.into();
        let texts = [a.UTF8_STRING, a.TEXT_PLAIN_UTF8, string, a.TEXT, a.TEXT_PLAIN];
        let text = match c {
            Content::Data(o) => o.has_text(),
            Content::Deferred => true,
        };
        if target == a.TARGETS {
            let mut v = vec![a.TARGETS, a.TIMESTAMP, a.MULTIPLE];
            if text {
                v.extend(texts);
            }
            if let Content::Data(o) = c {
                // Only the formats this side knows by atom: nothing is asked of the server here.
                v.extend(o.formats().filter_map(|m| [(clip::HTML, a.HTML), (clip::RTF, a.RTF), (clip::PNG, a.PNG), (clip::SHAPES, a.SHAPES)].into_iter().find(|k| k.0 == m).map(|k| k.1)));
            }
            return Conv::Done(AtomEnum::ATOM.into(), 32, atoms32(&v));
        }
        if target == a.TIMESTAMP {
            return Conv::Done(AtomEnum::INTEGER.into(), 32, time.to_ne_bytes().to_vec());
        }
        let Content::Data(o) = c else {
            return if texts.contains(&target) { Conv::Later } else { Conv::No };
        };
        if text && (target == a.UTF8_STRING || target == a.TEXT) {
            Conv::Done(a.UTF8_STRING, 8, o.text.as_bytes().to_vec())
        } else if text && target == a.TEXT_PLAIN_UTF8 {
            Conv::Done(target, 8, o.text.as_bytes().to_vec())
        } else if text && (target == string || target == a.TEXT_PLAIN) {
            Conv::Done(target, 8, latin1(&o.text))
        } else if let Some(d) = self.mime(target).filter(|m| o.has(m)).and_then(|m| o.get(m)) {
            // Made now, the first time someone asks.
            Conv::Done(target, 8, d.to_vec())
        } else {
            Conv::No
        }
    }
    /// Puts the data on the requestor's property, in pieces if it is big (INCR).
    fn write(&self, window: Window, property: Atom, kind: Atom, format: u8, data: Vec<u8>) {
        if data.len() <= self.chunk {
            let n = data.len() as u32 / (u32::from(format) / 8);
            let _ = self.conn.change_property(PropMode::REPLACE, window, property, kind, format, n, &data);
            return;
        }
        let mut st = lock(&self.state);
        st.sending.retain(|s| !(s.window == window && s.property == property) && s.last.elapsed() < STALE);
        let len = data.len() as u32;
        st.sending.push(Sending { window, property, kind, data, pos: 0, last: Instant::now() });
        // The requestor deleting the property asks for the next piece.
        let _ = self.conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE));
        let _ = self.conn.change_property(PropMode::REPLACE, window, property, self.atoms.INCR, 32, 1, &len.to_ne_bytes());
    }
    fn send_next(&self, window: Window, property: Atom) {
        let mut st = lock(&self.state);
        let Some(i) = st.sending.iter().position(|s| s.window == window && s.property == property) else { return };
        let s = &mut st.sending[i];
        let end = (s.pos + self.chunk).min(s.data.len());
        let piece = &s.data[s.pos..end];
        let _ = self.conn.change_property(PropMode::REPLACE, window, property, s.kind, 8, piece.len() as u32, piece);
        if piece.is_empty() {
            // The empty piece ends it.
            st.sending.remove(i);
            if !st.sending.iter().any(|s| s.window == window) {
                let _ = self.conn.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT));
            }
        } else {
            s.pos = end;
            s.last = Instant::now();
        }
        let _ = self.conn.flush();
    }
    fn reply(&self, r: &SelectionRequestEvent, property: Atom) {
        let ev = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property };
        let _ = self.conn.send_event(false, r.requestor, EventMask::NO_EVENT, ev);
    }

    // ---------- Reading ----------

    fn waiting(&self, selection: Atom) -> bool {
        lock(&self.state).read.as_ref().is_some_and(|r| r.selection == selection && r.done.is_none() && !r.incr)
    }
    fn notified(&self, n: SelectionNotifyEvent) {
        if !self.waiting(n.selection) {
            return;
        }
        if n.property == NONE {
            return self.finish(&mut lock(&self.state), None);
        }
        let p = self.conn.get_property(true, self.window, n.property, AtomEnum::ANY, 0, (MAX_READ / 4) as u32).ok().and_then(|c| c.reply().ok());
        let mut st = lock(&self.state);
        match p {
            Some(p) if p.type_ == self.atoms.INCR => {
                // Deleting the property (done above) asks for the first piece.
                if let Some(r) = &mut st.read {
                    r.incr = true;
                    r.last = Instant::now();
                }
            }
            Some(p) if p.bytes_after == 0 => self.finish(&mut st, Some((p.type_, p.value))),
            _ => self.finish(&mut st, None),
        }
    }
    /// A piece of an INCR transfer has arrived.
    fn piece(&self) {
        if !lock(&self.state).read.as_ref().is_some_and(|r| r.incr && r.done.is_none()) {
            return;
        }
        let p = self.conn.get_property(true, self.window, self.atoms.TRANSFER, AtomEnum::ANY, 0, (MAX_READ / 4) as u32).ok().and_then(|c| c.reply().ok());
        let _ = self.conn.flush();
        let mut st = lock(&self.state);
        let Some(r) = st.read.as_mut() else { return };
        match p {
            Some(p) if p.value.is_empty() => {
                let d = (r.kind, std::mem::take(&mut r.data));
                self.finish(&mut st, Some(d));
            }
            Some(p) if r.data.len() + p.value.len() <= MAX_READ => {
                r.kind = p.type_;
                r.data.extend_from_slice(&p.value);
                r.last = Instant::now();
            }
            _ => self.finish(&mut st, None),
        }
    }
}

/// The clipboard of the window on X11: opened on first use, never at startup.
#[derive(Default)]
pub struct Lazy {
    on: bool,
    clip: Option<Clipboard>,
    sender: Option<EventSender>,
    /// Formats of the paste in progress: the text is read first, then HTML or the image.
    paste: Option<Available>,
}
impl Lazy {
    /// The window is on X11.
    pub fn enable(&mut self, sender: EventSender) {
        self.on = true;
        self.sender = Some(sender);
    }
    pub fn on(&self) -> bool {
        self.on
    }
    fn get(&mut self) -> Option<&Clipboard> {
        if self.clip.is_none() && self.on {
            self.clip = Clipboard::connect(None);
            match (&self.clip, &self.sender) {
                (Some(c), Some(em)) => {
                    let em = em.clone();
                    c.on_deferred(move || em(Event::PrimaryRequested));
                }
                // Without a server there is nothing to retry.
                (None, _) => self.on = false,
                _ => {}
            }
        }
        self.clip.as_ref()
    }
    pub fn copy(&mut self, o: Arc<Offer>) {
        if let Some(c) = self.get() {
            c.set(Selection::Clipboard, Content::Data(o));
        }
    }
    /// The formats of the clipboard, asked once per paste (on the first question).
    fn formats(&mut self) -> Option<(Clipboard, &Available)> {
        let c = self.get()?.clone();
        if self.paste.is_none() {
            self.paste = c.available(Selection::Clipboard);
        }
        Some((c, self.paste.as_ref()?))
    }
    /// The window's selection is now empty or not: PRIMARY follows it, as in other X11 programs.
    pub fn selection_changed(&mut self, has: bool) {
        if !self.on || (!has && self.clip.is_none()) {
            return;
        }
        let Some(c) = self.get() else { return };
        match (has, c.owns(Selection::Primary)) {
            (true, false) => c.set(Selection::Primary, Content::Deferred),
            (false, true) => c.clear(Selection::Primary),
            _ => {}
        }
    }
    pub fn owns_primary(&self) -> bool {
        self.clip.as_ref().is_some_and(|c| c.owns(Selection::Primary))
    }
    /// What another program has selected.
    pub fn read_primary(&mut self) -> Option<String> {
        let c = self.get()?.clone();
        let av = c.available(Selection::Primary)?;
        c.text(Selection::Primary, &av)
    }
    pub fn answer_primary(&mut self, text: Option<String>) {
        if let Some(c) = &self.clip {
            c.answer_deferred(text.as_deref());
        }
    }
    pub fn hand_over(&mut self) {
        if let Some(c) = &self.clip {
            c.hand_over();
        }
    }
    pub fn activate(&mut self, window: u32, startup_id: &str) {
        if let Some(c) = self.get() {
            c.activate(window, startup_id);
        }
    }
}

impl clip::Source for Lazy {
    fn text(&mut self) -> Option<String> {
        // A paste starts here: what the clipboard has is asked anew.
        self.paste = None;
        let (c, av) = self.formats()?;
        c.text(Selection::Clipboard, av)
    }
    fn has(&mut self, mime: &str) -> bool {
        self.formats().is_some_and(|(c, av)| c.has(av, mime))
    }
    fn read(&mut self, mime: &str) -> Option<Vec<u8>> {
        let (c, av) = self.formats()?;
        c.read(Selection::Clipboard, av, mime)
    }
}

#[cfg(test)]
#[path = "x11_clipboard_tests.rs"]
mod tests;
