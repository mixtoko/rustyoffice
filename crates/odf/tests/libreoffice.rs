//! LibreOffice abre lo que se escribe y ve el mismo texto. Se salta si no está instalado.
use std::path::{Path, PathBuf};
use std::process::Command;

const HTML: &str = r#"<html><head><meta charset="utf-8"><title>Prueba</title></head><body>
<h1>Título del documento</h1>
<p>Un párrafo con <b>negrita</b>, <i>cursiva</i>, <u>subrayado</u> y <a href="https://ejemplo.org/">un enlace</a>.</p>
<p style="text-align:center">Centrado   con  espacios</p>
<ol><li>uno</li><li>dos<ol><li>dos punto uno</li></ol></li><li>tres</li></ol>
<ul><li>viñeta</li><li>otra viñeta</li></ul>
<table border="1"><tr><th>Cabecera A</th><th>Cabecera B</th></tr><tr><td colspan="2">combinada</td></tr><tr><td>c1</td><td>c2</td></tr></table>
<h2>Segundo título</h2>
<p>Último párrafo con acentos: áéíóú ñ ç €.</p>
</body></html>"#;

fn soffice() -> Option<PathBuf> {
    let p = Path::new("/usr/bin/soffice");
    p.exists().then(|| p.to_path_buf())
}

/// Convierte con un perfil propio y devuelve las rutas de salida.
fn convertir(dir: &Path, filtro: &str, archivos: &[&Path]) -> Vec<PathBuf> {
    let html = archivos.iter().all(|a| a.extension().is_some_and(|e| e == "html"));
    let perfil = dir.join("perfil");
    let salida = dir.join(format!("salida-{}", filtro.split(':').next().unwrap()));
    std::fs::create_dir_all(&salida).unwrap();
    let st = Command::new("timeout")
        .arg("120")
        .arg(soffice().unwrap())
        .arg(format!("-env:UserInstallation=file://{}", perfil.display()))
        .args(["--headless", "--norestore"])
        .args(if html { &["--infilter=HTML (StarWriter)"][..] } else { &[] })
        .args(["--convert-to", filtro, "--outdir"])
        .arg(&salida)
        .args(archivos)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(st.success(), "soffice falló con {filtro}: {st:?}");
    let ext = filtro.split(':').next().unwrap();
    archivos.iter().map(|a| salida.join(a.with_extension(ext).file_name().unwrap())).collect()
}

fn lineas(p: &Path) -> Vec<String> {
    let t = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    t.trim_start_matches('\u{feff}').lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect()
}

#[test]
fn libreoffice_lee_lo_que_se_escribe() {
    if soffice().is_none() {
        eprintln!("sin LibreOffice: se salta");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("odf-lo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let html = dir.join("origen.html");
    std::fs::write(&html, HTML).unwrap();
    // LibreOffice hace un ODT y un DOCX de verdad a partir del HTML.
    let odt = dir.join("lo.odt");
    std::fs::rename(convertir(&dir, "odt:writer8", &[&html]).remove(0), &odt).unwrap();
    let docx = dir.join("lo_word.docx");
    std::fs::rename(convertir(&dir, "docx:MS Word 2007 XML", &[&html]).remove(0), &docx).unwrap();

    // ODT de LibreOffice → DOCX propio, y DOCX de LibreOffice → ODT propio.
    let propio_docx = dir.join("propio_docx.docx");
    std::fs::write(&propio_docx, odf::texto::a_docx(&std::fs::read(&odt).unwrap()).unwrap().bytes).unwrap();
    let propio_odt = dir.join("propio_odt.odt");
    std::fs::write(&propio_odt, odf::texto::de_docx(&std::fs::read(&docx).unwrap()).unwrap().bytes).unwrap();
    // Y la vuelta completa: ODT → DOCX → ODT.
    let vuelta = dir.join("vuelta.odt");
    let d = odf::texto::a_docx(&std::fs::read(&odt).unwrap()).unwrap().bytes;
    std::fs::write(&vuelta, odf::texto::de_docx(&d).unwrap().bytes).unwrap();

    let txt = convertir(&dir, "txt:Text (encoded):UTF8", &[&odt, &docx, &propio_docx, &propio_odt, &vuelta]);
    let (a, b) = (lineas(&txt[0]), lineas(&txt[1]));
    assert!(a.iter().any(|l| l.contains("Título del documento")), "{a:?}");
    assert_eq!(lineas(&txt[2]), a, "DOCX propio frente al ODT de LibreOffice");
    assert_eq!(lineas(&txt[3]), b, "ODT propio frente al DOCX de LibreOffice");
    assert_eq!(lineas(&txt[4]), a, "ida y vuelta");
    let _ = std::fs::remove_dir_all(&dir);
}
