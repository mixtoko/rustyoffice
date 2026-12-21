//! A new message in the default mail program of Windows, with a file attached (Simple MAPI, the
//! one that programs like Outlook and Thunderbird answer to). `--cfg clip_check` type-checks it
//! on Linux too.
use std::ffi::c_void;
use std::path::Path;

type Handle = *mut c_void;

#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> *const c_void;
}

/// `MapiFileDescW`.
#[repr(C)]
struct File {
    reserved: u32,
    flags: u32,
    position: u32,
    path: *const u16,
    name: *const u16,
    kind: *const c_void,
}
/// `MapiMessageW`.
#[repr(C)]
struct Message {
    reserved: u32,
    subject: *const u16,
    text: *const u16,
    kind: *const u16,
    date: *const u16,
    conversation: *const u16,
    flags: u32,
    originator: *const c_void,
    recipient_count: u32,
    recipients: *const c_void,
    file_count: u32,
    files: *const File,
}
type SendMail = unsafe extern "system" fn(session: usize, window: usize, message: *const Message, flags: u32, reserved: u32) -> u32;

const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
const MAPI_LOGON_UI: u32 = 1;
/// The message is shown, and only the user sends it.
const MAPI_DIALOG: u32 = 8;
const USER_ABORT: u32 = 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// Waits until the message is closed, or passed to the mail program.
pub fn compose(f: &Path) -> Result<(), ()> {
    let path = wide(f.to_str().ok_or(())?);
    let name = wide(&f.file_name().ok_or(())?.to_string_lossy());
    let file = File { reserved: 0, flags: 0, position: u32::MAX, path: path.as_ptr(), name: name.as_ptr(), kind: std::ptr::null() };
    let none = std::ptr::null();
    let m = Message { reserved: 0, subject: name.as_ptr(), text: none, kind: none, date: none, conversation: none, flags: 0, originator: none.cast(), recipient_count: 0, recipients: none.cast(), file_count: 1, files: &file };
    // SAFETY: the library is the one in the system folder, the function has the signature of its
    // header, and everything it is given lives until it returns.
    let r = unsafe {
        let lib = LoadLibraryExW(wide("mapi32.dll").as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() {
            return Err(());
        }
        let p = GetProcAddress(lib, c"MAPISendMailW".as_ptr().cast());
        if p.is_null() {
            return Err(());
        }
        std::mem::transmute::<*const c_void, SendMail>(p)(0, 0, &m, MAPI_LOGON_UI | MAPI_DIALOG, 0)
    };
    if r == 0 || r == USER_ABORT { Ok(()) } else { Err(()) }
}
