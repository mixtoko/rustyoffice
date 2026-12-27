//! The other side of `job`: this process opens one document, says what it was asked and ends.
use super::json::{object, Json};
use super::look::{self, Doc};
use ooxml::regional::{self, Regional};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};

/// Memory that it may ask the system for. It is address space, and what is really used is less.
#[cfg(target_os = "linux")]
const MEMORY: u64 = 4 << 30;
const STACK: usize = 64 << 20;

/// What is asked for, in one line.
const LONGEST: u64 = 8 << 20;

fn limits() {
    #[cfg(target_os = "linux")]
    // SAFETY: two numbers that are read during the call. If it fails there is no limit, as before.
    unsafe {
        let of = |n: u64| libc::rlimit { rlim_cur: n as libc::rlim_t, rlim_max: n as libc::rlim_t };
        libc::setrlimit(libc::RLIMIT_AS, &of(MEMORY));
        // Nothing of a document is left in a file for whoever looks into failures.
        libc::setrlimit(libc::RLIMIT_CORE, &of(0));
    }
    #[cfg(windows)]
    crate::platform::limit_memory(3 << 30);
}

pub fn main() -> ! {
    limits();
    crate::settings::keep_in_memory();
    let mut line = String::new();
    let good = std::io::stdin().lock().take(LONGEST).read_line(&mut line).is_ok();
    let ask = Json::read(&line).unwrap_or(Json::Null);
    let dir = ask.get("folder").str().map(PathBuf::from);
    std::thread::spawn({
        let dir = dir.clone();
        move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            // Whoever asked is gone, and perhaps without time to clean.
            if let Some(d) = dir.filter(|d| ours(d)) {
                let _ = std::fs::remove_dir_all(d);
            }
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
    let _ = out.write_all(format!("\n{}\n", v.text()).as_bytes()).and_then(|()| out.flush());
    std::process::exit(0)
}
/// Whether it is a folder made for this: nothing else is ever deleted.
fn ours(d: &Path) -> bool {
    d.parent() == Some(&std::env::temp_dir()) && d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("rustyoffice-mcp-"))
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
    match crate::encrypted::prompt(&e) {
        Some((_, false)) => return "This document is protected with a password. Ask the user for it and pass it as password.".into(),
        Some((_, true)) => return "The password is not the right one for this document. Ask the user for it.".into(),
        None => {}
    }
    let e = crate::formats::foreign(&e).unwrap_or(e);
    crate::lang::sentence(&e)
}
