//! What a Mac expects of an application besides its windows: the menu bar, the files the Finder
//! hands over (double click, «Open With», dropped on the icon), its recent documents, the icon of
//! each app in the Dock and asking before quitting from there. Cocoa through the Objective-C
//! runtime: no new crates. It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
use super::objc::*;
use crate::ui::menubar::{Item, Menu, Order, Role};
use crate::ui::{Event, EventSender};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

static SENDER: OnceLock<EventSender> = OnceLock::new();
/// There are changes that quitting would lose.
static UNSAVED: AtomicBool = AtomicBool::new(false);
/// The documents of the «Open Recent» menu, as it was last shown.
static RECENT: Mutex<Vec<PathBuf>> = Mutex::new(vec![]);

pub fn send(e: Event) {
    if let Some(em) = SENDER.get() {
        em(e);
    }
}
fn shared_app() -> Id {
    // SAFETY: a class message with no arguments.
    unsafe { message!(class(c"NSApplication"), c"sharedApplication"; Id) }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}
/// Where the pointer is in the window of a view, in points from its bottom left corner.
///
/// # Safety
/// `view` is a live NSView, on the main thread.
pub unsafe fn pointer_in(view: Id) -> Option<(f64, f64)> {
    let w = message!(view, c"window"; Id);
    if w.is_null() {
        return None;
    }
    let p = message!(w, c"mouseLocationOutsideOfEventStream"; Point);
    Some((p.x, p.y))
}

/// Moves the window of a view, or makes it smaller, if part of it is off the screen, under the
/// menu bar or under the Dock.
///
/// # Safety
/// As in `pointer_in`.
pub unsafe fn keep_inside(view: Id) {
    let w = message!(view, c"window"; Id);
    if w.is_null() {
        return;
    }
    // Still hidden, it can be on none.
    let screen = Some(message!(w, c"screen"; Id)).filter(|s| !s.is_null()).unwrap_or_else(|| message!(class(c"NSScreen"), c"mainScreen"; Id));
    if screen.is_null() {
        return;
    }
    let (now, free) = (rect(w, c"frame"), rect(screen, c"visibleFrame"));
    let [x, y, an, al] = super::rules::inside([now.x, now.y, now.w, now.h], [free.x, free.y, free.w, free.h]);
    let good = Rect { x, y, w: an, h: al };
    if good != now {
        message!(w, c"setFrame:display:", good => Rect, 0 => i8; ());
    }
}

/// `-[NSApplicationDelegate application:openURLs:]`: Finder's "Open" and "Open With".
extern "C" fn open_urls(_: Id, _: Sel, _: Id, urls: Id) {
    let mut v = vec![];
    // SAFETY: `urls` is an NSArray of NSURL, as the method's contract says.
    unsafe {
        let n = message!(urls, c"count"; usize);
        for i in 0..n.min(1000) {
            let u = message!(urls, c"objectAtIndex:", i => usize; Id);
            if u.is_null() || message!(u, c"isFileURL"; i8) == 0 {
                continue;
            }
            let r = message!(u, c"fileSystemRepresentation"; *const c_char);
            if !r.is_null() {
                v.push(path_from(CStr::from_ptr(r)));
            }
        }
    }
    if !v.is_empty() {
        send(Event::Open(v));
    }
}
fn path_from(s: &CStr) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(s.to_bytes()).into()
    }
    #[cfg(not(unix))]
    s.to_string_lossy().into_owned().into()
}
/// `-applicationShouldTerminate:`: Quit in the Dock, or the session ending. With unsaved changes
/// it is put off (0 = NSTerminateCancel) and the window asks, as it does with Command-Q.
extern "C" fn should_terminate(_: Id, _: Sel, _: Id) -> usize {
    if UNSAVED.load(Relaxed) {
        send(Event::Quit);
        return 0;
    }
    1
}
/// Adds to winit's application delegate the methods it does not have.
/// Must run after the event loop exists and before it runs, so the first files are not lost.
pub fn external_documents(em: EventSender) {
    if SENDER.set(em).is_err() {
        return;
    }
    // SAFETY: winit registers this class when it creates the event loop; the types match the
    // functions (Q is an unsigned 64-bit integer).
    unsafe {
        let c = objc_getClass(c"WinitApplicationDelegate".as_ptr());
        let added = !c.is_null()
            && class_addMethod(c, sel(c"application:openURLs:"), open_urls as *const c_void, c"v@:@@".as_ptr()) != 0
            && class_addMethod(c, sel(c"applicationShouldTerminate:"), should_terminate as *const c_void, c"Q@:@".as_ptr()) != 0;
        if !added {
            eprintln!("the files opened from the Finder will not arrive: winit's delegate has changed");
        }
        let pool = message!(message!(class(c"NSAutoreleasePool"), c"alloc"; Id), c"init"; Id);
        // AppKit looks at what the delegate answers to when it is set: once more, now that it
        // answers to more. winit keeps it alive meanwhile.
        let app = shared_app();
        let delegate = message!(app, c"delegate"; Id);
        if !delegate.is_null() {
            message!(app, c"setDelegate:", std::ptr::null_mut() => Id; ());
            message!(app, c"setDelegate:", delegate => Id; ());
        }
        // A key held down repeats, as in any editor, instead of offering its accents, which
        // would need a system text field. Only a default: the user's own choice wins.
        let no = message!(class(c"NSNumber"), c"numberWithBool:", 0 => i8; Id);
        let d = message!(class(c"NSDictionary"), c"dictionaryWithObject:forKey:", no => Id, ns_string("ApplePressAndHoldEnabled") => Id; Id);
        let defaults = message!(class(c"NSUserDefaults"), c"standardUserDefaults"; Id);
        if !defaults.is_null() && !d.is_null() {
            message!(defaults, c"registerDefaults:", d => Id; ());
        }
        message!(pool, c"drain"; ());
    }
}
pub fn set_unsaved(on: bool) {
    UNSAVED.store(on, Relaxed);
}

/// Adds a document to the system's recent ones (Apple menu and Dock). Only on the main thread.
pub fn note_recent(p: &Path) {
    let Ok(s) = CString::new(p.as_os_str().as_encoded_bytes()) else { return };
    // SAFETY: AppKit messages with their documented signatures; the path is NUL-terminated.
    unsafe {
        if message!(class(c"NSThread"), c"isMainThread"; i8) == 0 {
            return;
        }
        let u = message!(class(c"NSURL"), c"fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:",
            s.as_ptr() => *const c_char, 0 => i8, std::ptr::null_mut() => Id; Id);
        let c = message!(class(c"NSDocumentController"), c"sharedDocumentController"; Id);
        if !u.is_null() && !c.is_null() {
            message!(c, c"noteNewRecentDocumentURL:", u => Id; ());
        }
    }
}

/// `-order:`, the action of our entries: their number is in the tag.
extern "C" fn order(_: Id, _: Sel, item: Id) {
    // SAFETY: AppKit passes the NSMenuItem that was chosen.
    unsafe {
        let Ok(tag) = u16::try_from(message!(item, c"tag"; isize)) else { return };
        // With a panel in front (the one to save, say) its fields take the usual orders and the
        // document behind gets none.
        let window = message!(shared_app(), c"keyWindow"; Id);
        if !window.is_null() && message!(window, c"isKindOfClass:", class(c"NSPanel") => Id; i8) != 0 {
            if let Some(s) = crate::ui::menubar::standard(Order(tag)) {
                message!(shared_app(), c"sendAction:to:from:", sel(s) => Sel, std::ptr::null_mut() => Id, item => Id; i8);
            }
            return;
        }
        send(Event::Menu(Order(tag)));
    }
}
/// `-recent:`, a document of the list.
extern "C" fn recent(_: Id, _: Sel, item: Id) {
    // SAFETY: as above.
    let tag = unsafe { message!(item, c"tag"; isize) };
    let p = usize::try_from(tag).ok().and_then(|i| RECENT.lock().unwrap_or_else(|e| e.into_inner()).get(i).cloned());
    if let Some(p) = p {
        send(Event::Open(vec![p]));
    }
}
/// `-menuNeedsUpdate:`: the list of recent documents is read when it is about to be seen.
extern "C" fn fill_recent(target: Id, _: Sel, menu: Id) {
    let v: Vec<PathBuf> = crate::recent::read().into_iter().map(|r| r.path).take(15).collect();
    // SAFETY: `menu` is the NSMenu whose delegate is `target`.
    unsafe {
        message!(menu, c"removeAllItems"; ());
        for (i, p) in v.iter().enumerate() {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            add(menu, &name, Some(c"recent:"), target, i as isize, None);
        }
    }
    *RECENT.lock().unwrap_or_else(|e| e.into_inner()) = v;
}
/// The object our entries call, made once and kept.
fn target() -> Id {
    static TARGET: OnceLock<usize> = OnceLock::new();
    *TARGET.get_or_init(|| {
        // SAFETY: a subclass of NSObject with the three methods, made once.
        unsafe {
            let c = objc_allocateClassPair(class(c"NSObject"), c"RustyOfficeMenuTarget".as_ptr(), 0);
            if c.is_null() {
                return 0;
            }
            class_addMethod(c, sel(c"order:"), order as *const c_void, c"v@:@".as_ptr());
            class_addMethod(c, sel(c"recent:"), recent as *const c_void, c"v@:@".as_ptr());
            class_addMethod(c, sel(c"menuNeedsUpdate:"), fill_recent as *const c_void, c"v@:@".as_ptr());
            objc_registerClassPair(c);
            let o = message!(c, c"alloc"; Id);
            message!(o, c"init"; Id) as usize
        }
    }) as Id
}

/// Appends an entry and returns it. Without a target, the action goes to whoever has the focus.
///
/// # Safety
/// `menu` is an NSMenu; on the main thread with an autorelease pool.
unsafe fn add(menu: Id, text: &str, action: Option<&CStr>, target: Id, tag: isize, keys: Option<(char, usize)>) -> Id {
    let key = keys.map(|k| k.0.to_string()).unwrap_or_default();
    let i = message!(class(c"NSMenuItem"), c"alloc"; Id);
    let i = message!(i, c"initWithTitle:action:keyEquivalent:",
        ns_string(text) => Id, action.map_or(std::ptr::null(), sel) => Sel, ns_string(&key) => Id; Id);
    if i.is_null() {
        return i;
    }
    if let Some((_, mask)) = keys {
        message!(i, c"setKeyEquivalentModifierMask:", mask => usize; ());
    }
    message!(i, c"setTarget:", target => Id; ());
    message!(i, c"setTag:", tag => isize; ());
    message!(menu, c"addItem:", i => Id; ());
    // The menu keeps it.
    message!(i, c"release"; ());
    i
}
/// # Safety
/// As in `add`. The caller releases it.
unsafe fn new_menu(title: &str) -> Id {
    let m = message!(class(c"NSMenu"), c"alloc"; Id);
    message!(m, c"initWithTitle:", ns_string(title) => Id; Id)
}
/// Puts its entries in a menu.
///
/// # Safety
/// As in `add`.
unsafe fn fill(menu: Id, items: &[Item]) {
    let nil: Id = std::ptr::null_mut();
    for i in items {
        match i {
            Item::Rule => {
                let r = message!(class(c"NSMenuItem"), c"separatorItem"; Id);
                message!(menu, c"addItem:", r => Id; ());
            }
            Item::Order { text, order, keys } => {
                add(menu, text, Some(c"order:"), target(), order.0 as isize, *keys);
            }
            Item::System { text, selector, keys } => {
                add(menu, text, Some(selector), nil, 0, *keys);
            }
            Item::Recent { text } => {
                let e = add(menu, text, None, nil, 0, None);
                let sub = new_menu(text);
                message!(sub, c"setDelegate:", target() => Id; ());
                if !e.is_null() {
                    message!(e, c"setSubmenu:", sub => Id; ());
                }
                message!(sub, c"release"; ());
            }
            Item::Sub { text, items } => {
                let e = add(menu, text, None, nil, 0, None);
                let sub = new_menu(text);
                fill(sub, items);
                if !e.is_null() {
                    message!(e, c"setSubmenu:", sub => Id; ());
                }
                message!(sub, c"release"; ());
            }
        }
    }
}
/// Builds the bar.
///
/// # Safety
/// As in `add`. The caller releases it.
unsafe fn build(menus: &[Menu], app: Id) -> Id {
    let nil: Id = std::ptr::null_mut();
    let bar = new_menu("");
    for m in menus {
        let menu = new_menu(&m.title);
        fill(menu, &m.items);
        let e = add(bar, &m.title, None, nil, 0, None);
        if !e.is_null() {
            message!(e, c"setSubmenu:", menu => Id; ());
        }
        // The system adds to these the windows and the search of the help.
        match m.role {
            Role::Window => message!(app, c"setWindowsMenu:", menu => Id; ()),
            Role::Help => message!(app, c"setHelpMenu:", menu => Id; ()),
            Role::Plain => {}
        }
        message!(menu, c"release"; ());
    }
    bar
}
/// Puts the menu bar, and the icon of the app in the Dock: all of them are the same program.
/// Called from the event loop, on the main thread.
pub fn install_menu(menus: impl FnOnce() -> Vec<Menu>, id: &'static str) {
    let menus = menus();
    let app = shared_app();
    if app.is_null() {
        return;
    }
    // SAFETY: AppKit messages with their documented signatures.
    unsafe {
        let bar = build(&menus, app);
        message!(app, c"setMainMenu:", bar => Id; ());
        message!(bar, c"release"; ());
        let icon = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.parent()?.join("Resources").join(format!("{id}.icns")))).filter(|p| p.is_file());
        if let Some(p) = icon {
            let i = message!(class(c"NSImage"), c"alloc"; Id);
            let i = message!(i, c"initWithContentsOfFile:", ns_string(&p.to_string_lossy()) => Id; Id);
            if !i.is_null() {
                message!(app, c"setApplicationIconImage:", i => Id; ());
                message!(i, c"release"; ());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar as AppKit has it. Without a window, and without putting it in the application:
    /// tests do not run on the main thread, where that must be done.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_bar_is_what_was_asked_for() {
        let menus = crate::ui::menubar::basic(crate::component::Component::Writer);
        // SAFETY: menus of our own, with a pool, read back and released.
        unsafe {
            let pool = message!(message!(class(c"NSAutoreleasePool"), c"alloc"; Id), c"init"; Id);
            // Messages to nil do nothing: the application is not touched.
            let bar = build(&menus, std::ptr::null_mut());
            assert_eq!(message!(bar, c"numberOfItems"; isize), menus.len() as isize);
            for (i, m) in menus.iter().enumerate() {
                let e = message!(bar, c"itemAtIndex:", i as isize => isize; Id);
                let sub = message!(e, c"submenu"; Id);
                assert_eq!(rust_string(message!(sub, c"title"; Id)).as_deref(), Some(m.title.as_str()));
                assert_eq!(message!(sub, c"numberOfItems"; isize), m.items.len() as isize);
                for (k, x) in m.items.iter().enumerate() {
                    let e = message!(sub, c"itemAtIndex:", k as isize => isize; Id);
                    if let Item::Order { text, order, keys } = x {
                        assert_eq!(rust_string(message!(e, c"title"; Id)).as_ref(), Some(text));
                        assert_eq!(message!(e, c"tag"; isize), order.0 as isize);
                        let key = rust_string(message!(e, c"keyEquivalent"; Id)).unwrap_or_default();
                        assert_eq!(key, keys.map(|k| k.0.to_string()).unwrap_or_default());
                        if let Some((_, mask)) = keys {
                            assert_eq!(message!(e, c"keyEquivalentModifierMask"; usize), *mask);
                        }
                    }
                }
            }
            message!(bar, c"release"; ());
            message!(pool, c"drain"; ());
        }
    }
    #[test]
    fn quitting_waits_for_the_changes() {
        let nil = std::ptr::null_mut();
        assert_eq!(should_terminate(nil, std::ptr::null(), nil), 1);
        set_unsaved(true);
        assert_eq!(should_terminate(nil, std::ptr::null(), nil), 0);
        set_unsaved(false);
    }
}
