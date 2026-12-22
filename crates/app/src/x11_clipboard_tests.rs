//! The X11 tests need a server of their own: they run only when `RUSTYOFFICE_X11_TEST_DISPLAY`
//! names one (CI starts Xvfb for them), so they never touch the desktop the tests run in.
use super::*;
use x11rb::protocol::Event;
use x11rb::wrapper::ConnectionExt as _;

fn display() -> Option<String> {
    let d = std::env::var("RUSTYOFFICE_X11_TEST_DISPLAY").ok().filter(|d| !d.is_empty());
    if d.is_none() {
        eprintln!("skipped: RUSTYOFFICE_X11_TEST_DISPLAY is not set");
    }
    d
}
/// The tests share one server and its selections: one at a time.
fn serial() -> MutexGuard<'static, ()> {
    static M: Mutex<()> = Mutex::new(());
    lock(&M)
}
fn pair() -> Option<(Clipboard, Clipboard, MutexGuard<'static, ()>)> {
    let d = display()?;
    let g = serial();
    let a = Clipboard::connect(Some(&d)).expect("connects to the test display");
    let b = Clipboard::connect(Some(&d)).expect("connects to the test display");
    Some((a, b, g))
}
/// Ownership is taken on the event thread: waits until the server says so.
fn wait_owner(c: &Clipboard, s: Selection) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(20) {
        let o = c.0.conn.get_selection_owner(c.0.selection(s)).unwrap().reply().unwrap().owner;
        if o == c.0.window {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("never became the owner of {s:?}");
}
fn data(text: &str, html: Option<&str>, png: Option<Vec<u8>>) -> Content {
    use crate::clip::{Both, Ready, Render};
    let html: Option<Arc<dyn Render>> = html.map(|h| Arc::new(Ready(crate::clip::HTML, Arc::new(h.as_bytes().to_vec()))) as Arc<dyn Render>);
    let png: Option<Arc<dyn Render>> = png.map(|p| Arc::new(Ready(crate::clip::PNG, Arc::new(p))) as Arc<dyn Render>);
    let extra = match (html, png) {
        (Some(a), Some(b)) => Some(Arc::new(Both(a, b)) as Arc<dyn Render>),
        (a, b) => a.or(b),
    };
    Content::Data(Offer::new(text.into(), extra))
}

#[test]
fn startup_ids() {
    assert_eq!(startup_time("nautilus-123-host-rustywriter-1_TIME4567"), Some(4567));
    assert_eq!(startup_time("abc"), None);
    assert_eq!(startup_remove("a b\"c"), b"remove: ID=a\\ b\\\"c\0");
    assert_eq!(latin1("añ€"), b"a\xf1?");
}

#[test]
fn text_and_html_between_programs() {
    let Some((a, b, _g)) = pair() else { return };
    let t = "héllo ñ € ✓";
    a.set(Selection::Clipboard, data(t, Some("<b>héllo</b>"), None));
    wait_owner(&a, Selection::Clipboard);
    let av = b.available(Selection::Clipboard).expect("someone owns it");
    assert!(av.has_text() && b.has(&av, crate::clip::HTML) && !b.has(&av, crate::clip::PNG), "{av:?}");
    assert_eq!(b.text(Selection::Clipboard, &av).as_deref(), Some(t));
    assert_eq!(b.html(Selection::Clipboard, &av).as_deref(), Some("<b>héllo</b>"));
    // Old programs ask for Latin-1.
    let (kind, v) = b.0.convert(b.0.atoms.CLIPBOARD, AtomEnum::STRING.into(), PATIENCE).unwrap();
    assert_eq!((kind, v), (AtomEnum::STRING.into(), latin1(t)));
    let (_, v) = b.0.convert(b.0.atoms.CLIPBOARD, b.0.atoms.TIMESTAMP, PATIENCE).unwrap();
    assert_eq!(v.len(), 4);
    // The owner reads its own content without a round trip through the server.
    let own = a.available(Selection::Clipboard).unwrap();
    assert_eq!(a.text(Selection::Clipboard, &own).as_deref(), Some(t));
    a.clear(Selection::Clipboard);
    // Two connections are not ordered: the release must reach the server before b asks.
    a.0.conn.sync().unwrap();
    assert!(b.available(Selection::Clipboard).is_none());
}

#[test]
fn images_and_big_transfers_in_pieces() {
    let Some((a, b, _g)) = pair() else { return };
    // Far bigger than one request: goes with INCR both ways.
    let big: String = (0..400_000).map(|i| format!("line {i} ñ\n")).collect();
    let png: Vec<u8> = b"\x89PNG\r\n\x1a\n".iter().copied().chain((0..3_000_000u32).map(|i| (i * 7) as u8)).collect();
    assert!(big.len() > 4 * a.0.chunk && png.len() > a.0.chunk);
    a.set(Selection::Clipboard, data(&big, None, Some(png.clone())));
    wait_owner(&a, Selection::Clipboard);
    let av = b.available(Selection::Clipboard).unwrap();
    assert!(b.has(&av, crate::clip::PNG) && !b.has(&av, crate::clip::SHAPES));
    assert!(b.text(Selection::Clipboard, &av) == Some(big), "big text arrives whole");
    assert!(b.image(Selection::Clipboard, &av) == Some(png), "big image arrives whole");
    assert!(lock(&a.0.state).sending.is_empty(), "finished transfers are forgotten");
}

#[test]
fn primary_is_asked_for_only_when_needed() {
    let Some((a, b, _g)) = pair() else { return };
    let asked = Arc::new(Mutex::new(0));
    let (a2, n) = (a.clone(), asked.clone());
    a.on_deferred(move || {
        *lock(&n) += 1;
        a2.answer_deferred(Some("selected text"));
    });
    a.set(Selection::Primary, Content::Deferred);
    wait_owner(&a, Selection::Primary);
    assert!(a.owns(Selection::Primary) && !b.owns(Selection::Primary));
    assert_eq!(*lock(&asked), 0, "selecting asks for nothing");
    let av = b.available(Selection::Primary).unwrap();
    assert_eq!(b.text(Selection::Primary, &av).as_deref(), Some("selected text"));
    assert_eq!(*lock(&asked), 1);
    // The clipboard is a different selection.
    assert!(b.available(Selection::Clipboard).is_none_or(|av| b.text(Selection::Clipboard, &av).as_deref() != Some("selected text")));
    // Another program selecting takes it away.
    b.set(Selection::Primary, data("other", None, None));
    wait_owner(&b, Selection::Primary);
    let t = Instant::now();
    while a.owns(Selection::Primary) && t.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!a.owns(Selection::Primary));
    let av = a.available(Selection::Primary).unwrap();
    assert_eq!(a.text(Selection::Primary, &av).as_deref(), Some("other"));
}

#[test]
fn a_silent_owner_does_not_hang_the_paste() {
    let Some(d) = display() else { return };
    let _g = serial();
    let b = Clipboard::connect(Some(&d)).unwrap();
    // A program that owns the clipboard and never answers.
    let (c, s) = XCBConnection::connect(Some(&CString::new(d).unwrap())).unwrap();
    let w = c.generate_id().unwrap();
    c.create_window(0, w, c.setup().roots[s].root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new()).unwrap();
    c.set_selection_owner(w, b.0.atoms.CLIPBOARD, CURRENT_TIME).unwrap();
    c.sync().unwrap();
    let t = Instant::now();
    let av = b.available(Selection::Clipboard).unwrap();
    assert_eq!(b.text(Selection::Clipboard, &av), None);
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
}

/// An owner that starts a transfer in pieces and then sends one byte every half second.
#[test]
fn a_trickling_owner_does_not_hang_the_paste() {
    let Some(d) = display() else { return };
    let _g = serial();
    let b = Clipboard::connect(Some(&d)).unwrap();
    let (c, s) = XCBConnection::connect(Some(&CString::new(d).unwrap())).unwrap();
    let w = c.generate_id().unwrap();
    c.create_window(0, w, c.setup().roots[s].root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new()).unwrap();
    let at = |n: &[u8]| c.intern_atom(false, n).unwrap().reply().unwrap().atom;
    let (incr, utf8) = (at(b"INCR"), at(b"UTF8_STRING"));
    c.set_selection_owner(w, b.0.atoms.CLIPBOARD, CURRENT_TIME).unwrap();
    c.sync().unwrap();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s2 = stop.clone();
    let owner = std::thread::spawn(move || {
        while !s2.load(std::sync::atomic::Ordering::SeqCst) {
            let Ok(Some(e)) = c.poll_for_event() else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            let Event::SelectionRequest(r) = e else { continue };
            if r.target != utf8 {
                // TARGETS: only text.
                c.change_property32(PropMode::REPLACE, r.requestor, r.property, AtomEnum::ATOM, &[utf8]).unwrap();
            } else {
                c.change_property32(PropMode::REPLACE, r.requestor, r.property, incr, &[1 << 20]).unwrap();
            }
            let n = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property: r.property };
            c.send_event(false, r.requestor, EventMask::NO_EVENT, n).unwrap();
            c.flush().unwrap();
            if r.target == utf8 {
                while !s2.load(std::sync::atomic::Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(500));
                    let _ = c.change_property8(PropMode::REPLACE, r.requestor, r.property, utf8, b"x");
                    let _ = c.flush();
                }
            }
        }
    });
    let t = Instant::now();
    let av = b.available(Selection::Clipboard).unwrap();
    assert_eq!(b.text(Selection::Clipboard, &av), None);
    assert!(t.elapsed() < READ_LIMIT + Duration::from_secs(2), "{:?}", t.elapsed());
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    owner.join().unwrap();
}

/// A clipboard manager as the freedesktop spec describes it, written with plain requests:
/// asked for SAVE_TARGETS, it reads the formats with MULTIPLE and answers.
#[test]
fn the_clipboard_manager_keeps_a_copy_on_exit() {
    let Some((a, _b, _g)) = pair() else { return };
    let d = display().unwrap();
    let (m, s) = XCBConnection::connect(Some(&CString::new(d).unwrap())).unwrap();
    let w = m.generate_id().unwrap();
    m.create_window(0, w, m.setup().roots[s].root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE)).unwrap();
    let at = |n: &[u8]| m.intern_atom(false, n).unwrap().reply().unwrap().atom;
    let (manager, save, multiple, pair_, utf8, html, clip) = (at(b"CLIPBOARD_MANAGER"), at(b"SAVE_TARGETS"), at(b"MULTIPLE"), at(b"ATOM_PAIR"), at(b"UTF8_STRING"), at(b"text/html"), at(b"CLIPBOARD"));
    let (p1, p2, pm) = (at(b"_TEST_P1"), at(b"_TEST_P2"), at(b"_TEST_PM"));
    m.set_selection_owner(w, manager, CURRENT_TIME).unwrap();
    m.sync().unwrap();
    let saved = std::thread::spawn(move || {
        let next = |default_mark: &dyn Fn(&Event) -> bool| -> Event {
            let t = Instant::now();
            loop {
                if let Some(e) = m.poll_for_event().unwrap() {
                    if default_mark(&e) {
                        return e;
                    }
                } else if t.elapsed() > Duration::from_secs(3) {
                    panic!("the manager waited in vain");
                } else {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        };
        let Event::SelectionRequest(r) = next(&|e| matches!(e, Event::SelectionRequest(_))) else { unreachable!() };
        assert_eq!((r.selection, r.target), (manager, save));
        // Two formats in one request.
        m.change_property(PropMode::REPLACE, w, pm, pair_, 32, 4, &atoms32(&[utf8, p1, html, p2])).unwrap();
        m.convert_selection(w, clip, multiple, pm, CURRENT_TIME).unwrap();
        m.flush().unwrap();
        let Event::SelectionNotify(n) = next(&|e| matches!(e, Event::SelectionNotify(_))) else { unreachable!() };
        assert_eq!(n.property, pm);
        let get = |p| m.get_property(true, w, p, AtomEnum::ANY, 0, 1 << 20).unwrap().reply().unwrap().value;
        let pairs: Vec<u32> = m.get_property(false, w, pm, AtomEnum::ANY, 0, 64).unwrap().reply().unwrap().value32().unwrap().collect();
        let got = (String::from_utf8(get(p1)).unwrap(), String::from_utf8(get(p2)).unwrap(), pairs);
        let ev = SelectionNotifyEvent { response_type: SELECTION_NOTIFY_EVENT, sequence: 0, time: r.time, requestor: r.requestor, selection: r.selection, target: r.target, property: r.property };
        m.send_event(false, r.requestor, EventMask::NO_EVENT, ev).unwrap();
        // A server may drop what a client sent just before it disconnects.
        m.sync().unwrap();
        got
    });
    a.set(Selection::Clipboard, data("kept", Some("<i>kept</i>"), None));
    wait_owner(&a, Selection::Clipboard);
    let t = Instant::now();
    a.hand_over();
    assert!(t.elapsed() < Duration::from_millis(1500), "returns as soon as the manager answers: {:?}", t.elapsed());
    let (text, html, pairs) = saved.join().unwrap();
    assert_eq!((text.as_str(), html.as_str()), ("kept", "<i>kept</i>"));
    assert_eq!(pairs, [utf8, p1, a.0.atoms.HTML, p2], "no conversion failed");
}
