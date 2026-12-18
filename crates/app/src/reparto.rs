//! Lleva cada archivo al componente que toca: a su ventana si está abierta, o abriéndola.
use crate::componente::Componente;
use std::path::PathBuf;

/// Lo que se pasa en lugar de una ruta para pedir un documento nuevo.
/// Las rutas de verdad que llegan aquí son absolutas: no se confunde con ninguna.
pub const NUEVO: &str = "+nuevo";
/// Asks a component window for the template gallery (the launcher's «Desde plantilla…»).
pub const PLANTILLAS: &str = "+plantillas";

/// Agrupa por componente, sin cambiar el orden. Lo que no se reconoce va a `resto`.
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

/// En las pruebas no se abre nada: se apunta aquí.
#[cfg(test)]
pub static PASADOS: std::sync::Mutex<Vec<(Componente, Vec<PathBuf>)>> = std::sync::Mutex::new(vec![]);

/// Entrega los archivos al componente. Puede tardar hasta un par de segundos si su ventana no responde.
pub fn pasar(c: Componente, archivos: Vec<PathBuf>) -> Result<(), String> {
    #[cfg(test)]
    {
        PASADOS.lock().unwrap().push((c, archivos));
        Ok(())
    }
    #[cfg(not(test))]
    {
        // En una captura no se abre nada de verdad.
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
    // El mismo programa, aunque lo hayan llamado por un enlace.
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
        .map_err(|e| format!("no se puede abrir {}: {e}", c.nombre()))?;
    // Recoge su salida para que no quede como zombi si esta ventana sigue abierta.
    std::thread::spawn(move || h.wait());
    Ok(())
}

/// Reparte y devuelve lo que es de `propio`.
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
