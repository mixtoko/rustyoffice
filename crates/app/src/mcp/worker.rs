//! The other side of `job`: this process opens one document, says what it was asked and ends.
use super::json::{object, Json};
use super::look::{self, Doc};
use ooxml::regional::{self, Regional};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};

/// Memory that it may ask the system for. It is address space, and what is really used is less.
#[cfg(any(target_os = "linux", target_os = "macos"))]
const MEMORY: u64 = 4 << 30;
const STACK: usize = 64 << 20;

/// The document has a password, and it was not given or it is another one. They are said as they are: there is
/// nothing of the document in them.
pub const LOCKED: &str = "This document is protected with a password. Ask the user for it and pass it as password.";
pub const WRONG: &str = "The password is not the right one for this document. Ask the user for it.";
pub const TOO_LARGE: &str = "The result is too large: more than 256 MB. Choose another format, or a smaller document.";

/// The largest file that it writes.
#[cfg(unix)]
fn largest() -> u64 {
    // For the tests, which do not fill the disk.
    #[cfg(debug_assertions)]
    if let Some(n) = std::env::var("RUSTYOFFICE_MCP_BYTES").ok().and_then(|s| s.parse().ok()) {
        return n;
    }
    super::folders::LARGEST
}
/// It has tried to write a file larger than it may.
#[cfg(unix)]
static TOO_MUCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(unix)]
extern "C" fn too_much(_: i32) {
    TOO_MUCH.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// What is asked for, in one line.
const LONGEST: u64 = 8 << 20;

fn limits() {
    #[cfg(unix)]
    // SAFETY: two numbers that are read during the call, and a function that only leaves a mark. If one fails
    // there is no limit, as before.
    unsafe {
        let of = |n: u64| libc::rlimit { rlim_cur: n as libc::rlim_t, rlim_max: n as libc::rlim_t };
        #[cfg(target_os = "linux")]
        libc::setrlimit(libc::RLIMIT_AS, &of(MEMORY));
        // Macs have much more address space in use from the beginning, and refuse the other one.
        #[cfg(target_os = "macos")]
        libc::setrlimit(libc::RLIMIT_DATA, &of(MEMORY));
        // Without the signal the process would end there, as if the document were wrong.
        libc::signal(libc::SIGXFSZ, too_much as *const () as libc::sighandler_t);
        libc::setrlimit(libc::RLIMIT_FSIZE, &of(largest()));
        // Nothing of a document is left in a file for whoever looks into failures.
        libc::setrlimit(libc::RLIMIT_CORE, &of(0));
    }
    #[cfg(windows)]
    crate::platform::limit_memory(3 << 30);
}

pub fn main() -> ! {
    limits();
    // It is started in the folder with the copy. It is known before anything is asked: whoever asks could be gone.
    let here = std::env::current_dir().ok().filter(|d| ours(d));
    crate::settings::keep_in_memory();
    let mut line = String::new();
    let good = std::io::stdin().lock().take(LONGEST).read_line(&mut line).is_ok();
    let ask = Json::read(&line).unwrap_or(Json::Null);
    let dir = ask.get("folder").str().map(PathBuf::from);
    // Windows does not remove the folder in which a process is.
    if let Some(p) = here.as_ref().and_then(|d| d.parent()) {
        let _ = std::env::set_current_dir(p);
    }
    // Whoever asked may be gone without time to clean. What is being written meanwhile may come back once.
    // If the system does not let, the next server takes it away.
    let clean = move || {
        let Some(d) = &here else { return };
        for _ in 0..20 {
            if std::fs::remove_dir_all(d).is_ok() || !d.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    };
    std::thread::spawn({
        let clean = clean.clone();
        move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            clean();
            std::process::exit(1);
        }
    });
    let answer = std::thread::Builder::new().stack_size(STACK).spawn(move || match dir.filter(|_| good) {
        Some(d) => done(&ask, &d),
        None => Err("nothing was asked".into()),
    });
    let r = answer.map_err(|e| e.to_string()).and_then(|h| h.join().unwrap_or_else(|_| Err("There is something in this document that RustyOffice cannot handle.".into())));
    let v = match r {
        Ok(v) => object! {"done": v},
        Err(e) => object! {"error": e},
    };
    let mut out = std::io::stdout().lock();
    if out.write_all(format!("\n{}\n", v.text()).as_bytes()).and_then(|()| out.flush()).is_err() {
        clean();
    }
    std::process::exit(0)
}
/// Whether it is a folder made for this: nothing else is ever deleted.
fn ours(d: &Path) -> bool {
    // Where the folder of temporary files is a link, one of them says it and the other does not.
    let temp = std::env::temp_dir();
    d.parent().is_some_and(|p| p == temp || temp.canonicalize().is_ok_and(|t| p == t)) && d.file_name().is_some_and(|n| n.to_string_lossy().starts_with(super::job::PRIVATE))
}

pub(super) fn done(ask: &Json, dir: &Path) -> Result<Json, String> {
    let name = ask.get("name").str().filter(|n| Path::new(n).file_name().is_some_and(|f| f == *n)).ok_or("no document")?;
    let (file, args) = (dir.join("in").join(name), ask.get("arguments"));
    if let Some(r) = ask.get("locale").str().and_then(Regional::from_code) {
        regional::set_global(r);
    }
    if let Some(p) = args.get("password").str() {
        let p = encryption::Password::take(&mut p.to_string());
        crate::encrypted::remember(&file, crate::encrypted::Protection::new(p, false));
    }
    let tool = ask.get("tool").str().unwrap_or_default();
    if tool == "view" || tool == "convert" {
        let out = dir.join("out").join(ask.get("output").str().filter(|n| Path::new(n).file_name().is_some_and(|f| f == *n)).ok_or("no output")?);
        if tool == "view" {
            return crate::ui::picture_of(&file, &out, args.get("page").int().unwrap_or(1) as usize, args.get("sheet").str(), args.get("range").str(), args.get("size").int().unwrap_or(1200) as f32)
                .map(|(pages, w, h)| object! {"pages": pages, "width": w, "height": h})
                .map_err(told);
        }
        let lost = crate::convert(&file, &out, false).map_err(told)?;
        let mut v = object! {"not_kept": look::messages(&lost)};
        // The formats that have no passwords leave the document open to anybody.
        if let (Json::Object(v), true) = (&mut v, args.get("password").str().is_some()) {
            // As somebody who does not know it.
            crate::encrypted::forget(&out);
            let has = crate::formats::package(&out).is_err_and(|e| crate::encrypted::prompt(&e).is_some());
            v.push(("copy_has_the_password".into(), has.into()));
        }
        return Ok(v);
    }
    let mut d = Doc::open(&file).map_err(told)?;
    // It has been read as the user does. It is told in the same way to all.
    regional::set_global(Regional::EnUs);
    match tool {
        "inspect" => Ok(d.inspect()),
        "read_text" => d.text(args),
        "read_cells" => d.cells(args),
        "read_slides" => d.slides(args),
        "search" => d.search(args),
        _ => Err("nothing was asked".into()),
    }
}
/// An error of the program, for a model.
fn told(e: String) -> String {
    #[cfg(unix)]
    if TOO_MUCH.load(std::sync::atomic::Ordering::SeqCst) {
        return TOO_LARGE.into();
    }
    match crate::encrypted::prompt(&e) {
        Some((_, false)) => return LOCKED.into(),
        Some((_, true)) => return WRONG.into(),
        None => {}
    }
    let e = crate::formats::foreign(&e).unwrap_or(e);
    crate::lang::sentence(&e)
}
