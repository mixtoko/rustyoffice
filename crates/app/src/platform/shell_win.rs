//! Recent documents of Windows: the Jump List of each app (the one under its button of the
//! taskbar) and File Explorer. It also builds (unlinked) on other systems with `--cfg clip_check`.
#![cfg_attr(not(windows), allow(dead_code))]
use std::ffi::c_void;
use std::path::Path;

type Object = *mut *const [usize; 3];
#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
/// IShellItem.
const SHELL_ITEM: Guid = Guid(0x43826d1e, 0xe718, 0x42ee, [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe]);
#[repr(C)]
struct AppIdInfo {
    item: Object,
    app: *const u16,
}
#[cfg_attr(windows, link(name = "shell32"))]
extern "system" {
    fn SHCreateItemFromParsingName(path: *const u16, context: *mut c_void, kind: *const Guid, out: *mut Object) -> i32;
    fn SHAddToRecentDocs(flags: u32, what: *const c_void);
}
#[cfg_attr(windows, link(name = "ole32"))]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, mode: u32) -> i32;
    fn CoUninitialize();
}

#[cfg_attr(windows, link(name = "user32"))]
extern "system" {
    fn GetCursorPos(p: *mut [i32; 2]) -> i32;
    fn ScreenToClient(window: *mut c_void, p: *mut [i32; 2]) -> i32;
}
/// Where the pointer is in a window of this program, in pixels.
pub fn pointer_in(window: *mut c_void) -> Option<(f64, f64)> {
    let mut p = [0i32; 2];
    // SAFETY: `p` is as a POINT, two 32-bit integers; a window that no longer exists only fails.
    let done = unsafe { GetCursorPos(&mut p) != 0 && ScreenToClient(window, &mut p) != 0 };
    done.then_some((p[0] as f64, p[1] as f64))
}

/// Name of the app a document belongs to, the one its windows and shortcuts carry.
fn app_id(p: &Path) -> String {
    format!("RustyOffice.{}", crate::component::Component::from_path(p).unwrap_or(crate::component::Component::Writer).id())
}
/// In a thread of its own, as a disconnected drive can take seconds to answer.
pub fn note_recent(p: &Path) {
    let Some(path) = p.to_str().map(|s| super::rules::plain_path(s).into_owned()) else { return };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (path, app) = (wide(&path), wide(&app_id(p)));
    std::thread::spawn(move || {
        // SAFETY: NUL-terminated strings that outlive the calls; the item is only used, and
        // released (the third function of any COM object), if it was made. 0x6: apartment
        // threaded without DDE. 4 = SHARD_APPIDINFO.
        unsafe {
            let com = CoInitializeEx(std::ptr::null_mut(), 0x6) >= 0;
            let mut item: Object = std::ptr::null_mut();
            if SHCreateItemFromParsingName(path.as_ptr(), std::ptr::null_mut(), &SHELL_ITEM, &mut item) >= 0 && !item.is_null() {
                let info = AppIdInfo { item, app: app.as_ptr() };
                SHAddToRecentDocs(4, (&info as *const AppIdInfo).cast());
                let release: extern "system" fn(Object) -> u32 = std::mem::transmute((**item)[2]);
                release(item);
            }
            if com {
                CoUninitialize();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_document_in_the_list_of_its_app() {
        assert_eq!(app_id("a.xlsx".as_ref()), "RustyOffice.rustycalc");
        assert_eq!(app_id("a.docx".as_ref()), "RustyOffice.rustywriter");
        // The installer gives its shortcuts the same names.
        assert!(crate::package::inno().contains(&format!("AppUserModelID: \"{}\"", app_id("a.pptx".as_ref()))));
    }
}
