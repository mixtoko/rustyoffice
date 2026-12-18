//! Print and export-to-PDF dialogs. Nothing ever reaches a real printer: `lp` and `lpstat` are fakes.
use super::super::imprenta::pruebas::falsos;
use super::super::pruebas::Banco;
use super::*;
use std::time::{Duration, Instant};

fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oficina-imp-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// Opens a file that stays on disk (the PDF dialog reads it again for the headings).
fn abrir(b: &mut Banco, ruta: &Path) {
    b.app.abrir(ruta.to_path_buf());
    b.esperar();
}
/// Handles events until `listo` holds.
fn hasta(b: &mut Banco, listo: impl Fn(&App) -> bool) {
    let t = Instant::now();
    while !listo(&b.app) {
        assert!(t.elapsed() < Duration::from_secs(30), "no llega");
        b.esperar_evento();
        b.pintar();
    }
}
fn dialogo(b: &Banco) -> &Dialogo {
    b.app.imp.dialogo.as_deref().expect("diálogo abierto")
}
fn tecla(b: &mut Banco, k: Tecla, mayus: bool, texto: Option<&str>) -> Option<Orden2> {
    let r = b.app.tecla(k, Mods { mayus, ..Default::default() }, texto);
    b.pintar();
    r
}
fn teclea(b: &mut Banco, s: &str) {
    for c in s.chars() {
        tecla(b, Tecla::Letra(c), false, Some(&c.to_string()));
    }
}
fn ir_a(b: &mut Banco, f: Fila) {
    let i = dialogo(b).filas.iter().position(|x| *x == f).unwrap();
    b.app.imp.dialogo.as_mut().unwrap().foco = i;
}
/// PDF string text as it is written (`<FEFF…>`).
fn hex(s: &str) -> String {
    s.encode_utf16().map(|u| format!("{u:04X}")).collect()
}
fn paginas_pdf(b: &[u8]) -> usize {
    String::from_utf8_lossy(b).matches("/Type/Page/").count()
}
/// Workbook with `n` sheets of 120 rows each.
fn libro(n: usize) -> Vec<u8> {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let rels = |v: Vec<(String, String)>| {
        let s: String = v.iter().enumerate().map(|(i, (t, d))| format!(r#"<Relationship Id="r{i}" Type="{R}/{t}" Target="{d}"/>"#)).collect();
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{s}</Relationships>"#)
    };
    let hojas: String = (0..n).map(|i| format!(r#"<sheet name="Hoja{}" sheetId="{}" r:id="r{i}"/>"#, i + 1, i + 1)).collect();
    let filas: String = (1..=120).map(|f| format!(r#"<row r="{f}"><c r="A{f}"><v>{f}</v></c><c r="B{f}"><v>{}</v></c></row>"#, f * 2)).collect();
    let hoja = format!(r#"<worksheet xmlns="{M}"><sheetData>{filas}</sheetData></worksheet>"#);
    let mut partes = vec![
        ("_rels/.rels".to_string(), rels(vec![("officeDocument".into(), "xl/workbook.xml".into())])),
        ("xl/workbook.xml".into(), format!(r#"<workbook xmlns="{M}" xmlns:r="{R}"><sheets>{hojas}</sheets></workbook>"#)),
        ("xl/_rels/workbook.xml.rels".into(), rels((0..n).map(|i| ("worksheet".to_string(), format!("worksheets/s{i}.xml"))).collect())),
    ];
    partes.extend((0..n).map(|i| (format!("xl/worksheets/s{i}.xml"), hoja.clone())));
    let v: Vec<(&str, &str)> = partes.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    ooxml::Paquete::nuevo(&v).escribir().unwrap()
}

#[test]
fn imprime_con_las_opciones_elegidas() {
    let d = dir("folio");
    let r = d.join("t.docx");
    std::fs::write(&r, super::super::esquema::pruebas::docx()).unwrap();
    let (cups, prog) = falsos("folio-lp", "Vieja\\nLaser\\n", "Laser");
    let mut b = Banco::nuevo();
    b.app.imp.programas = prog;
    abrir(&mut b, &r);
    let total = match b.app.vista() {
        Some(Vista::Word(v)) => v.paginas.len(),
        _ => panic!(),
    };
    assert_eq!(total, 2);
    assert!(b.tecla(Tecla::Letra('p'), true).is_none());
    // Both preview sheets: on a busy machine the second one may come later.
    hasta(&mut b, |a| a.imp.dialogo.as_ref().is_some_and(|d| d.impresoras.is_some() && d.hechas.len() >= 2));
    // The default printer comes first, and the preview has one sheet per page.
    assert_eq!(dialogo(&b).impresoras.as_ref().unwrap().lista[0].nombre, "Laser");
    assert_eq!((dialogo(&b).hojas_papel(), dialogo(&b).hechas.len()), (2, 2));
    // Three copies, not collated, page 2 only, short edge, two per sheet.
    ir_a(&mut b, Fila::Copias);
    teclea(&mut b, "3 ");
    ir_a(&mut b, Fila::Paginas);
    teclea(&mut b, "2");
    assert_eq!(dialogo(&b).alcance, Alcance::Intervalo);
    ir_a(&mut b, Fila::Caras);
    tecla(&mut b, Tecla::Der, false, None);
    tecla(&mut b, Tecla::Der, false, None);
    ir_a(&mut b, Fila::PorHoja);
    tecla(&mut b, Tecla::Der, false, None);
    assert_eq!(dialogo(&b).hojas_papel(), 1);
    assert!(tecla(&mut b, Tecla::Intro, false, None).is_none());
    assert!(b.app.imp.dialogo.is_none());
    hasta(&mut b, |a| a.pestanas[0].conversion.is_none());
    assert_eq!(b.app.pestanas[0].nota.as_deref(), Some("Enviado a Laser (trabajo Laser-42)"));
    let pedidos = std::fs::read_to_string(cups.join("pedidos.txt")).unwrap();
    let lp: Vec<&str> = pedidos.lines().filter(|l| !l.starts_with("lpstat")).collect();
    assert_eq!(&lp[..14], ["-d", "Laser", "-n", "3", "-t", "t.docx", "-o", "collate=false", "-o", "sides=two-sided-short-edge", "-o", "media=A4", "-o", "number-up=2"]);
    // Only the chosen page is in the PDF, and the temporary copy is gone.
    let pdf = std::fs::read(cups.join("ultimo.pdf")).unwrap();
    assert_eq!(paginas_pdf(&pdf), 1);
    assert!(!Path::new(lp[lp.len() - 2]).exists());
    let _ = std::fs::remove_dir_all(cups);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn sin_impresoras_lo_dice_y_un_intervalo_mal_no_cierra() {
    let (cups, prog) = falsos("vacio", "", "");
    let mut b = Banco::nuevo();
    b.app.imp.programas = prog;
    b.app.hacer(Accion::NuevoWord);
    b.app.hacer(Accion::Imprimir);
    hasta(&mut b, |a| a.imp.dialogo.as_ref().is_some_and(|d| d.impresoras.is_some()));
    // The main button offers the PDF viewer, and there is no separate one.
    assert!(b.app.zonas.iter().all(|z| z.1 != Accion::Impresion(Pulsa::Visor)));
    ir_a(&mut b, Fila::Paginas);
    teclea(&mut b, "7");
    assert!(dialogo(&b).error.as_deref().unwrap().contains("entre 1 y 1"));
    assert!(tecla(&mut b, Tecla::Intro, false, None).is_none());
    assert!(b.app.imp.dialogo.is_some() && b.app.pestanas[0].conversion.is_none());
    tecla(&mut b, Tecla::Borrar, false, None);
    teclea(&mut b, "1");
    assert!(dialogo(&b).error.is_none());
    tecla(&mut b, Tecla::Esc, false, None);
    assert!(b.app.imp.dialogo.is_none());
    let _ = std::fs::remove_dir_all(cups);
}

#[test]
fn exporta_con_marcadores_metadatos_y_paginas() {
    let d = dir("pdf");
    let r = d.join("t.docx");
    std::fs::write(&r, super::super::esquema::pruebas::docx()).unwrap();
    let mut b = Banco::nuevo();
    abrir(&mut b, &r);
    b.app.hacer(Accion::ExportarPdf);
    hasta(&mut b, |a| a.imp.dialogo.as_ref().is_some_and(|d| d.esquema.is_some()));
    assert_eq!(dialogo(&b).esquema.as_ref().unwrap().titulos.len(), 3);
    ir_a(&mut b, Fila::Autor);
    teclea(&mut b, "Ana");
    ir_a(&mut b, Fila::Imagenes);
    tecla(&mut b, Tecla::Der, false, None);
    let Some(Orden2::GuardarComo { id, pdf: true, .. }) = tecla(&mut b, Tecla::Intro, false, None) else { panic!("pide el archivo") };
    let salida = d.join("t.pdf");
    b.app.evento(Evento::Guardar(id, Some(salida.clone())));
    hasta(&mut b, |a| a.pestanas[0].conversion.is_none());
    let pdf = std::fs::read(&salida).unwrap();
    let t = String::from_utf8_lossy(&pdf);
    assert!(t.contains("/Outlines") && t.contains(&hex("Primero")) && t.contains(&hex("En tabla")));
    assert!(t.contains(&format!("/Author <FEFF{}>", hex("Ana"))));
    assert_eq!(paginas_pdf(&pdf), 2);
    // The options are remembered; now only page 2 and no bookmarks.
    b.app.hacer(Accion::ExportarPdf);
    assert_eq!(dialogo(&b).calidad, 1);
    ir_a(&mut b, Fila::Marcadores);
    tecla(&mut b, Tecla::Letra(' '), false, Some(" "));
    ir_a(&mut b, Fila::Paginas);
    teclea(&mut b, "2");
    let Some(Orden2::GuardarComo { id, .. }) = tecla(&mut b, Tecla::Intro, false, None) else { panic!() };
    b.app.evento(Evento::Guardar(id, Some(salida.clone())));
    hasta(&mut b, |a| a.pestanas[0].conversion.is_none());
    let pdf = std::fs::read(&salida).unwrap();
    assert_eq!(paginas_pdf(&pdf), 1);
    assert!(!String::from_utf8_lossy(&pdf).contains("/Outlines"));
    // Without bookmarks, the index links still jump to their heading.
    b.app.hacer(Accion::ExportarPdf);
    b.app.imp.dialogo.as_mut().unwrap().alcance = Alcance::Todas;
    let Some(Orden2::GuardarComo { id, .. }) = tecla(&mut b, Tecla::Intro, false, None) else { panic!() };
    b.app.evento(Evento::Guardar(id, Some(salida.clone())));
    hasta(&mut b, |a| a.pestanas[0].conversion.is_none());
    let t = String::from_utf8_lossy(&std::fs::read(&salida).unwrap()).into_owned();
    assert!(!t.contains("/Outlines") && t.contains("/Dest["), "salto interno sin marcadores");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn libro_hojas_como_marcadores_y_seleccion() {
    let d = dir("abaco");
    let r = d.join("l.xlsx");
    std::fs::write(&r, libro(3)).unwrap();
    let mut b = Banco::nuevo();
    abrir(&mut b, &r);
    // PDF: the whole book by default, one bookmark per sheet.
    b.app.hacer(Accion::ExportarPdf);
    assert_eq!(dialogo(&b).que, 2);
    let Some(Orden2::GuardarComo { id, .. }) = tecla(&mut b, Tecla::Intro, false, None) else { panic!() };
    let salida = d.join("l.pdf");
    b.app.evento(Evento::Guardar(id, Some(salida.clone())));
    hasta(&mut b, |a| a.pestanas[0].conversion.is_none());
    let t = String::from_utf8_lossy(&std::fs::read(&salida).unwrap()).into_owned();
    let nombres: Vec<String> = match b.app.vista() {
        Some(Vista::Hoja(v)) => v.libro.hojas.iter().map(|h| h.nombre.clone()).collect(),
        _ => panic!(),
    };
    assert_eq!(nombres.len(), 3);
    assert!(nombres.iter().all(|n| t.contains(&hex(n))), "{nombres:?}");
    // Printing a selection: the preview has fewer pages than the whole sheet.
    let (cups, prog) = falsos("abaco-lp", "Laser\\n", "Laser");
    b.app.imp.programas = prog;
    b.app.hacer(Accion::Imprimir);
    hasta(&mut b, |a| a.imp.dialogo.as_ref().is_some_and(|d| d.fuente.is_some()));
    let hoja = dialogo(&b).fuente.as_ref().unwrap().len();
    tecla(&mut b, Tecla::Esc, false, None);
    if let Vista::Hoja(v) = &mut b.app.pestanas[0].vista {
        v.elegir(::hoja::Rango { f0: 0, c0: 0, f1: 3, c1: 0 });
    }
    b.app.hacer(Accion::Imprimir);
    assert_eq!(dialogo(&b).que, 1);
    hasta(&mut b, |a| a.imp.dialogo.as_ref().is_some_and(|d| d.fuente.is_some()));
    assert!(hoja > 1 && dialogo(&b).fuente.as_ref().unwrap().len() == 1);
    tecla(&mut b, Tecla::Esc, false, None);
    let _ = std::fs::remove_dir_all(cups);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn diapositivas_con_notas_y_folletos() {
    let mut b = Banco::nuevo();
    b.app.hacer(Accion::NuevoWord);
    let id = b.app.pestanas[0].id;
    let pag = |i: u32| {
        let mut p = Pagina { ancho: 720., alto: 405., ..Default::default() };
        p.ordenes.push(Orden::Rect { x: 0., y: 0., w: 720., h: 405., color: i });
        p
    };
    let p = presentacion::Presentacion { paginas: (0..7).map(pag).collect(), ocultas: vec![false; 7], notas: (0..7).map(|i| format!("Nota {i}")).collect(), avisos: vec![], transiciones: vec![] };
    b.app.evento(Evento::Laminas(id, p));
    b.pintar();
    let (cups, prog) = falsos("laminas-lp", "Laser\\n", "Laser");
    b.app.imp.programas = prog;
    b.app.hacer(Accion::Imprimir);
    hasta(&mut b, |a| a.imp.dialogo.as_ref().is_some_and(|d| d.impresoras.is_some()));
    assert!(dialogo(&b).apaisado, "las diapositivas salen apaisadas");
    assert!(matches!(b.app.vista(), Some(Vista::Laminas(_))));
    assert_eq!(dialogo(&b).notas[3], "Nota 3");
    ir_a(&mut b, Fila::Contenido);
    tecla(&mut b, Tecla::Der, false, None);
    assert_eq!(dialogo(&b).hojas_papel(), 7);
    tecla(&mut b, Tecla::Der, false, None);
    tecla(&mut b, Tecla::Der, false, None);
    assert_eq!(dialogo(&b).contenido, Contenido::Folleto(6));
    assert!(!dialogo(&b).apaisado, "los folletos van en vertical");
    assert_eq!(dialogo(&b).hojas_papel(), 2);
    tecla(&mut b, Tecla::Intro, false, None);
    hasta(&mut b, |a| a.pestanas[0].conversion.is_none());
    let pdf = std::fs::read(cups.join("ultimo.pdf")).unwrap();
    assert_eq!(paginas_pdf(&pdf), 2);
    let _ = std::fs::remove_dir_all(cups);
}

/// Timing on a real-sized file: `OFICINA_MEDIR=doc.docx cargo test -p app medir_exportar -- --ignored --nocapture`.
#[test]
#[ignore]
fn medir_exportar() {
    let Some(r) = std::env::var_os("OFICINA_MEDIR").map(PathBuf::from) else { return };
    let mut b = Banco::nuevo();
    abrir(&mut b, &r);
    for opciones in [false, true] {
        let t = Instant::now();
        b.app.hacer(Accion::ExportarPdf);
        if opciones {
            hasta(&mut b, |a| a.imp.dialogo.as_ref().is_some_and(|d| d.esquema.is_some()));
            ir_a(&mut b, Fila::Autor);
            teclea(&mut b, "Ana");
        } else {
            ir_a(&mut b, Fila::Marcadores);
            tecla(&mut b, Tecla::Letra(' '), false, Some(" "));
            ir_a(&mut b, Fila::Enlaces);
            tecla(&mut b, Tecla::Letra(' '), false, Some(" "));
        }

        let esquema = t.elapsed();
        let Some(Orden2::GuardarComo { id, .. }) = tecla(&mut b, Tecla::Intro, false, None) else { panic!() };
        let salida = std::env::temp_dir().join(format!("oficina-medir-{}.pdf", std::process::id()));
        let t = Instant::now();
        b.app.evento(Evento::Guardar(id, Some(salida.clone())));
        hasta(&mut b, |a| a.pestanas[0].conversion.is_none());
        let n = std::fs::metadata(&salida).map(|m| m.len()).unwrap_or(0);
        eprintln!("opciones={opciones}: esquema {esquema:?}, exportar {:?}, {n} bytes, marcadores {}", t.elapsed(), String::from_utf8_lossy(&std::fs::read(&salida).unwrap()).matches("/Title").count());
        let _ = std::fs::remove_file(salida);
        // The next pass starts from the default options.
        b.app.imp.recuerdo = None;
    }
}
