//! The other side of `job`: this process opens one document, says what it was asked and ends.
use super::json::{object, Json};
use super::look::{self, Doc};
use crate::ui::Open;
use ooxml::regional::{self, Regional};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};

/// Memory that it may take. On Linux it is address space, and what is really used is less.
pub const MEMORY: u64 = 4 << 30;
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
        // Macs do not take a limit of memory: there it is who has started this that looks at it (`job::taken`).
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
    let good = std::io::stdin().lock().take(LONGEST).read_line(&mut line).is_ok_and(|n| n > 0);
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
    // Whoever started this ended before asking: there is nothing to answer, and the copy goes away before this does.
    if !good {
        clean();
        std::process::exit(1);
    }
    let answer = std::thread::Builder::new().stack_size(STACK).spawn(move || match dir {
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
    let name = named(ask, "name").unwrap_or_default();
    let (file, args) = (dir.join("in").join(name), ask.get("arguments"));
    if let Some(r) = ask.get("locale").str().and_then(Regional::from_code) {
        regional::set_global(r);
    }
    if let Some(p) = args.get("password").str() {
        let p = encryption::Password::take(&mut p.to_string());
        crate::encrypted::remember(&file, crate::encrypted::Protection::new(p, false));
    }
    let tool = ask.get("tool").str().unwrap_or_default();
    if let Some(kind) = ask.get("make").str() {
        return made(ask, kind, dir).map_err(told);
    }
    if tool == "view" || tool == "convert" {
        let out = dir.join("out").join(named(ask, "output").ok_or("no output")?);
        if tool == "view" {
            return crate::ui::picture_of(&file, &out, args.get("page").int().unwrap_or(1) as usize, args.get("sheet").str(), args.get("range").str(), args.get("size").int().unwrap_or(1200) as f32)
                .map(|(pages, w, h)| object! {"pages": pages, "width": w, "height": h})
                .map_err(told);
        }
        let lost = crate::convert(&file, &out, false).map_err(told)?;
        let mut v = object! {"not_kept": look::messages(&lost)};
        if let (Json::Object(v), Some(x)) = (&mut v, look::like_formulas(&out)) {
            v.push(("texts_like_formulas".into(), x));
        }
        // The formats that have no passwords leave the document open to anybody.
        if let (Json::Object(v), true) = (&mut v, args.get("password").str().is_some()) {
            // As somebody who does not know it.
            crate::encrypted::forget(&out);
            let has = crate::formats::package(&out).is_err_and(|e| crate::encrypted::prompt(&e).is_some());
            v.push(("copy_has_the_password".into(), has.into()));
        }
        return Ok(v);
    }
    if tool.starts_with("edit_") {
        return edited(ask, tool, &file, dir).map_err(told);
    }
    let mut d = Doc::open(&file).map_err(told)?;
    let losses = if ["inspect", "read_text"].contains(&tool) { look::rewriting(&file) } else { None };
    // It has been read as the user does. It is told in the same way to all.
    regional::set_global(Regional::EnUs);
    let mut said = match tool {
        "inspect" => Ok(d.inspect()),
        "read_text" => d.text(args),
        "read_cells" => d.cells(args),
        "read_slides" => d.slides(args),
        "search" => d.search(args),
        _ => Err("nothing was asked".into()),
    };
    if let (Ok(Json::Object(v)), true) = (&mut said, ["inspect", "read_cells"].contains(&tool)) {
        v.extend(d.going_out());
    }
    if let (Ok(Json::Object(v)), Some(l)) = (&mut said, losses) {
        v.push(("lost_if_changed_here".into(), l.into_iter().map(Json::from).collect::<Vec<_>>().into()));
    }
    said
}
/// A name of a file, and only a name.
fn named<'a>(ask: &'a Json, k: &str) -> Option<&'a str> {
    ask.get(k).str().filter(|n| Path::new(n).file_name().is_some_and(|f| f == *n))
}
/// While it is changed, everything is said in English; it is saved as the user does.
fn in_english<T>(f: impl FnOnce() -> T) -> T {
    let own = Regional::from_code(regional::current().code);
    regional::set_global(Regional::EnUs);
    let r = f();
    own.into_iter().for_each(regional::set_global);
    r
}
/// It is saved beside the one that was read, so what it says of other files is still so. From there to `out`.
fn saved(o: &mut Open, ask: &Json, dir: &Path, said: Json) -> Result<Json, String> {
    let name = named(ask, "output").ok_or("no output")?;
    let new = dir.join("in").join(name);
    let signed = o.is_signed();
    let lost = o.save(&new)?;
    std::fs::rename(&new, dir.join("out").join(name)).map_err(|e| e.kind().to_string())?;
    let mut v = object! {"not_kept": look::messages(&lost), "signatures_removed": signed.then_some(true)};
    if let (Json::Object(v), Json::Object(said)) = (&mut v, said) {
        v.extend(said);
    }
    Ok(v)
}
fn edited(ask: &Json, tool: &str, file: &Path, dir: &Path) -> Result<Json, String> {
    // Saving one of these over itself would lose what is not understood of it.
    if named(ask, "output") == named(ask, "name") && crate::formats::read_only(file) {
        return Err("A document of this kind is not changed where it is. Give output, with the name of a new DOCX, XLSX or PPTX.".into());
    }
    if named(ask, "output") == named(ask, "name") && ask.get("arguments").get("accept_losses").bool() != Some(true) {
        if let Some(v) = look::rewriting(file) {
            return Err(format!("This page or Markdown is written again whole when it is changed, and it has things that would be lost or changed: {}. Give output, with the name of a new file or of a DOCX, or tell the user what would be lost and, if it is accepted, call again with accept_losses true. Nothing has been changed.", v.join("; ")));
        }
    }
    let pictures = ask.get("pictures").list().unwrap_or_default().iter().filter_map(|p| Some((p.get("path").str()?.to_string(), dir.join("pictures").join(named(p, "name")?)))).collect();
    let mut o = Open::new(file, pictures)?;
    if o.is_signed() && named(ask, "output") == named(ask, "name") {
        return Err("The document has digital signatures, and they would be lost if it is changed. Give output to leave the result in a new file, without them.".into());
    }
    let out = PathBuf::from(named(ask, "output").ok_or("no output")?);
    let said = in_english(|| super::edit::run(&mut o, tool, ask.get("arguments"), &out))?;
    saved(&mut o, ask, dir, said)
}
/// A new document of that kind.
fn made(ask: &Json, kind: &str, dir: &Path) -> Result<Json, String> {
    let text = ask.get("arguments").get("text").str();
    let mut o = match text {
        Some(t) if kind == "text" => {
            let (b, _) = document::plain::to_docx(t.as_bytes(), document::plain::Format::Markdown)?;
            let p = dir.join("in").join("new document.docx");
            std::fs::write(&p, b).map_err(|e| e.kind().to_string())?;
            Open::new(&p, vec![])?
        }
        _ => Open::blank(kind)?,
    };
    let out = PathBuf::from(named(ask, "output").ok_or("no output")?);
    in_english(|| super::edit::begin(&mut o, text.unwrap_or_default(), &out))?;
    saved(&mut o, ask, dir, object! {})
}
/// The errors of the system for lack of room, by their number: a Mac does not always give the signal of a file that
/// is larger than it may be.
fn no_room(e: &str) -> Option<&'static str> {
    const ROOM: &str = "There is no room on the disk for the result.";
    let n: i32 = e.rsplit_once("(os error ")?.1.split(')').next()?.parse().ok()?;
    #[cfg(unix)]
    match n {
        libc::EFBIG => Some(TOO_LARGE),
        libc::ENOSPC | libc::EDQUOT => Some(ROOM),
        _ => None,
    }
    // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL and ERROR_DISK_QUOTA_EXCEEDED.
    #[cfg(not(unix))]
    [39, 112, 1295].contains(&n).then_some(ROOM)
}
#[cfg(all(test, unix))]
#[test]
fn lack_of_room_is_said() {
    let of = |n| told(std::io::Error::from_raw_os_error(n).to_string());
    assert_eq!(of(libc::EFBIG), TOO_LARGE);
    assert!([libc::ENOSPC, libc::EDQUOT].iter().all(|n| of(*n).contains("no room")) && !of(libc::EACCES).contains("room"));
}
/// An error of the program, for a model.
fn told(e: String) -> String {
    #[cfg(unix)]
    if TOO_MUCH.load(std::sync::atomic::Ordering::SeqCst) {
        return TOO_LARGE.into();
    }
    if let Some(t) = no_room(&e) {
        return t.into();
    }
    match crate::encrypted::prompt(&e) {
        Some((_, false)) => return LOCKED.into(),
        Some((_, true)) => return WRONG.into(),
        None => {}
    }
    // Said by a document that was going to be opened in the window.
    for (said, told) in [(crate::encrypted::NEEDS_TEXT, LOCKED), (crate::encrypted::WRONG_TEXT, WRONG)] {
        if e == said || e == crate::lang::tr(said) {
            return told.into();
        }
    }
    let e = crate::formats::foreign(&e).unwrap_or(e);
    crate::lang::sentence(&e)
}
