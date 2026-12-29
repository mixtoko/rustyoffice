//! Takes each file to the component it belongs to: to its window if it is open, or by opening it.
use crate::component::Component;
use std::path::PathBuf;

/// What is passed instead of a path to ask for a new document.
/// Real paths arriving here are absolute: it cannot be mistaken for any of them.
pub const NEW_DOC: &str = "+nuevo";
/// Asks a component window for the template gallery (the launcher's «Desde plantilla…»).
pub const TEMPLATES: &str = "+plantillas";

/// Groups by component, without changing the order. What is not recognised goes to `rest`.
pub fn group(files: Vec<PathBuf>, rest: Component) -> Vec<(Component, Vec<PathBuf>)> {
    let mut g: Vec<(Component, Vec<PathBuf>)> = vec![];
    for a in files {
        let c = Component::from_path(&a).unwrap_or(rest);
        match g.iter_mut().find(|x| x.0 == c) {
            Some(x) => x.1.push(a),
            None => g.push((c, vec![a])),
        }
    }
    g
}

/// In tests nothing is opened: it is recorded here.
#[cfg(test)]
pub static FORWARDED: std::sync::Mutex<Vec<(Component, Vec<PathBuf>)>> = std::sync::Mutex::new(vec![]);

/// Hands the files to the component. It may take up to a couple of seconds if its window does not answer.
pub fn forward(c: Component, files: Vec<PathBuf>) -> Result<(), String> {
    #[cfg(test)]
    {
        FORWARDED.lock().unwrap().push((c, files));
        Ok(())
    }
    #[cfg(not(test))]
    {
        // In a screenshot nothing is really opened.
        if !crate::IN_DESKTOP_SESSION.load(std::sync::atomic::Ordering::Relaxed) {
            println!("se pasaría a {}: {}", c.name(), files.iter().map(|a| a.display().to_string()).collect::<Vec<_>>().join(", "));
            return Ok(());
        }
        if let Some(s) = crate::instance::path(c) {
            if crate::instance::send(&s, &files).is_ok() {
                return Ok(());
            }
        }
        launch(c, &files)
    }
}

/// Whether a window of the component answers.
pub fn is_open(c: Component) -> bool {
    cfg!(test) || !crate::IN_DESKTOP_SESSION.load(std::sync::atomic::Ordering::Relaxed) || crate::instance::path(c).is_some_and(|s| crate::instance::send(&s, &[crate::embedded::RETURN.into()]).is_ok())
}
/// Hands something to a component that is open: it is not launched for it.
pub fn hand(c: Component, message: PathBuf) -> Result<(), String> {
    if cfg!(test) || !crate::IN_DESKTOP_SESSION.load(std::sync::atomic::Ordering::Relaxed) {
        return forward(c, vec![message]);
    }
    let s = crate::instance::path(c).ok_or("el documento que lo contiene ya no está abierto")?;
    crate::instance::send(&s, &[message]).map_err(|_| "el documento que lo contiene ya no está abierto".into())
}

#[cfg(not(test))]
/// This program, or the one that took its place in the disk while it was running.
fn own_program() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?;
    if p.exists() {
        return Some(p);
    }
    // What Linux says of a file that is no longer there.
    let p = PathBuf::from(p.to_str()?.strip_suffix(" (deleted)")?);
    p.exists().then_some(p)
}
#[cfg(not(test))]
fn launch(c: Component, files: &[PathBuf]) -> Result<(), String> {
    use std::process::{Command, Stdio};
    // The same program, even if it was called through a link.
    let exe = own_program().unwrap_or_else(|| Component::Office.id().into());
    let mut h = Command::new(exe)
        .arg("--component")
        .arg(c.id())
        .args(files.iter().map(|a| match a.to_str() {
            Some(NEW_DOC) => "--new".into(),
            Some(TEMPLATES) => "--templates".into(),
            _ => a.as_os_str().to_owned(),
        }))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        // When measuring (tools/measure.sh), the component's timings go where the launcher's would.
        .stderr(if std::env::var_os("RUSTYOFFICE_MEASURE").is_some() { Stdio::inherit() } else { Stdio::null() })
        .spawn()
        .map_err(|e| trf!("no se puede abrir {}: {}", c.name(), e))?;
    // Collects its exit status so it is not left as a zombie while this window stays open.
    std::thread::spawn(move || h.wait());
    Ok(())
}

/// Dispatches and returns what belongs to `own`.
pub fn keep_local(own: Component, files: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut mine = vec![];
    for (c, v) in group(files, own) {
        if c == own {
            mine = v;
        } else if let Err(e) = forward(c, v) {
            eprintln!("{}: {e}", own.id());
        }
    }
    mine
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups_in_order() {
        let v: Vec<PathBuf> = ["/a.xlsx", "/b.docx", "/c.csv", "/d.txt", "/e.odp", "/f.odt"].iter().map(PathBuf::from).collect();
        let g = group(v, Component::Writer);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0], (Component::Calc, vec!["/a.xlsx".into(), "/c.csv".into()]));
        assert_eq!(g[1], (Component::Writer, vec!["/b.docx".into(), "/d.txt".into(), "/f.odt".into()]));
        assert_eq!(g[2], (Component::Impress, vec!["/e.odp".into()]));
    }
    #[test]
    fn keeps_its_own() {
        let v: Vec<PathBuf> = ["/a.xlsx", "/quedarse.docx", "/c.raro"].iter().map(PathBuf::from).collect();
        assert_eq!(keep_local(Component::Calc, v), vec![PathBuf::from("/a.xlsx"), "/c.raro".into()]);
        let p = FORWARDED.lock().unwrap();
        assert!(p.contains(&(Component::Writer, vec![PathBuf::from("/quedarse.docx")])));
        assert!(!p.iter().any(|x| x.1.contains(&PathBuf::from("/a.xlsx"))));
    }
}
