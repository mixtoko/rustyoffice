use super::*;
use dibujo::Fuentes;
use std::path::PathBuf;

/// ODP hecho por LibreOffice a partir de `pruebas/hacer_pptx.py`.
fn fijo(n: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pruebas").join(n)).unwrap()
}

fn temporal(n: &str, b: &[u8]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oficina-odf-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let p = d.join(n);
    std::fs::write(&p, b).unwrap();
    p
}

fn abrir(b: &[u8], n: &str) -> presentacion::Presentacion {
    // Para mirarlo a mano: ODF_VOLCAR=carpeta cargo test.
    if let Ok(d) = std::env::var("ODF_VOLCAR") {
        let _ = std::fs::write(PathBuf::from(d).join(n), b);
    }
    let p = temporal(n, b);
    let r = presentacion::abrir(&p, &mut Fuentes::default(), &mut |_| {}).unwrap();
    let _ = std::fs::remove_file(p);
    r
}

#[test]
fn odp_de_libreoffice_a_pptx() {
    let c = a_pptx(&fijo("laminas.odp")).unwrap();
    let p = abrir(&c.bytes, "a.pptx");
    assert_eq!(p.paginas.len(), 6, "{:?}", c.avisos);
    let textos: Vec<String> = p.paginas.iter().map(|g| g.texto()).collect();
    for (i, t) in textos.iter().enumerate() {
        eprintln!("--- {i}\n{t}");
    }
    assert!(textos[0].contains("Presentación de prueba") && textos[0].contains("ñandú"));
    assert!(textos[1].contains("Segundo nivel") && textos[1].contains("negrita"));
    assert_eq!(p.ocultas, [false, false, false, true, false, false]);
    assert_eq!(p.notas[1], "Notas del orador uno");
    eprintln!("{:?} {:?}", c.avisos, p.avisos);
}
