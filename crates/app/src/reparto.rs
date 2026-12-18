//! Takes each file to the component it belongs to: to its window if it is open, or by opening it.
use crate::componente::Componente;
use std::path::PathBuf;

/// What is passed instead of a path to ask for a new document.
/// Real paths arriving here are absolute: it cannot be mistaken for any of them.
pub const NUEVO: &str = "+nuevo";
/// Asks a component window for the template gallery (the launcher's «Desde plantilla…»).
pub const PLANTILLAS: &str = "+plantillas";

/// Groups by component, without changing the order. What is not recognised goes to `resto`.
pub fn agrupar(archivos: Vec<PathBuf>, resto: Componente) -> Vec<(Componente, Vec<PathBuf>)> {
    let mut g: Vec<(Componente, Vec<PathBuf>)> = vec![];
    for a in archivos {
        let c = Componente::de_ruta(&a).unwrap_or(resto);
        match g.iter_mut().find(|x| x.0 == c) {
            Some(x) => x.1.push(a),
            None => g.push((c, vec![a])),
        }
    }
    g
}

/// In tests nothing is opened: it is recorded here.
#[cfg(test)]
pub static PASADOS: std::sync::Mutex<Vec<(Componente, Vec<PathBuf>)>> = std::sync::Mutex::new(vec![]);

/// Hands the files to the component. It may take up to a couple of seconds if its window does not answer.
pub fn pasar(c: Componente, archivos: Vec<PathBuf>) -> Result<(), String> {
    #[cfg(test)]
    {
        PASADOS.lock().unwrap().push((c, archivos));
        Ok(())
    }
    #[cfg(not(test))]
    {
        // In a screenshot nothing is really opened.
        if !crate::EN_ESCRITORIO.load(std::sync::atomic::Ordering::Relaxed) {
            println!("se pasaría a {}: {}", c.nombre(), archivos.iter().map(|a| a.display().to_string()).collect::<Vec<_>>().join(", "));
            return Ok(());
        }
        if let Some(s) = crate::instancia::ruta(c) {
            if crate::instancia::enviar(&s, &archivos).is_ok() {
                return Ok(());
            }
        }
        lanzar(c, &archivos)
    }
}

#[cfg(not(test))]
fn lanzar(c: Componente, archivos: &[PathBuf]) -> Result<(), String> {
    use std::process::{Command, Stdio};
    // The same program, even if it was called through a link.
    let exe = std::env::current_exe().ok().filter(|p| p.exists()).unwrap_or_else(|| Componente::Oficina.id().into());
    let mut h = Command::new(exe)
        .arg("--componente")
        .arg(c.id())
        .args(archivos.iter().map(|a| match a.to_str() {
            Some(NUEVO) => "--nuevo".into(),
            Some(PLANTILLAS) => "--plantillas".into(),
            _ => a.as_os_str().to_owned(),
        }))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| trf!("no se puede abrir {}: {}", c.nombre(), e))?;
    // Collects its exit status so it is not left as a zombie while this window stays open.
    std::thread::spawn(move || h.wait());
    Ok(())
}

/// Dispatches and returns what belongs to `propio`.
pub fn quedarse(propio: Componente, archivos: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut mios = vec![];
    for (c, v) in agrupar(archivos, propio) {
        if c == propio {
            mios = v;
        } else if let Err(e) = pasar(c, v) {
            eprintln!("{}: {e}", propio.id());
        }
    }
    mios
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn agrupa_en_orden() {
        let v: Vec<PathBuf> = ["/a.xlsx", "/b.docx", "/c.csv", "/d.txt", "/e.odp", "/f.odt"].iter().map(PathBuf::from).collect();
        let g = agrupar(v, Componente::Folio);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0], (Componente::Abaco, vec!["/a.xlsx".into(), "/c.csv".into()]));
        assert_eq!(g[1], (Componente::Folio, vec!["/b.docx".into(), "/d.txt".into(), "/f.odt".into()]));
        assert_eq!(g[2], (Componente::Proyector, vec!["/e.odp".into()]));
    }
    #[test]
    fn se_queda_lo_suyo() {
        let v: Vec<PathBuf> = ["/a.xlsx", "/quedarse.docx", "/c.raro"].iter().map(PathBuf::from).collect();
        assert_eq!(quedarse(Componente::Abaco, v), vec![PathBuf::from("/a.xlsx"), "/c.raro".into()]);
        let p = PASADOS.lock().unwrap();
        assert!(p.contains(&(Componente::Folio, vec![PathBuf::from("/quedarse.docx")])));
        assert!(!p.iter().any(|x| x.1.contains(&PathBuf::from("/a.xlsx"))));
    }
}
