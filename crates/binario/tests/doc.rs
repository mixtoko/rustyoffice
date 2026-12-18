//! .doc made with LibreOffice from a hand-written DOCX (`pruebas/generar.py`): it is translated
//! and what `documento` and `maquetacion` read is checked.
use documento::{Bloque, Cont, Dibujo, Documento, Parrafo};
use ooxml::Paquete;

const VARIADO: &[u8] = include_bytes!("../pruebas/variado.doc");

fn abrir(b: &[u8]) -> (Documento, Vec<String>) {
    let c = binario::doc::a_docx(b).expect("se traduce");
    let mut q = Paquete::de_bytes(c.bytes).unwrap();
    let parte = q.principal().unwrap();
    let n = q.xml(&parte).unwrap();
    let d = Documento::leer(&mut q, &parte, &n, &mut Default::default()).expect("documento lo lee");
    (d, c.avisos)
}

fn parrafos(b: &[Bloque]) -> Vec<&Parrafo> {
    let mut v = vec![];
    documento::parrafos(b, &mut |p| v.push(p));
    v
}

#[test]
fn tipo_de_texto() {
    assert_eq!(binario::tipo(VARIADO), Some(binario::Tipo::Texto));
}

#[test]
fn texto_formato_y_estructura() {
    let (d, avisos) = abrir(VARIADO);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(d.secciones.len(), 2);
    let s = &d.secciones[0];
    let ps = parrafos(&s.bloques);
    let t: Vec<String> = ps.iter().map(|p| p.texto()).collect();
    assert_eq!(t[0], "Título del documento");
    assert_eq!(ps[0].prop.estilo, "Heading1");
    let p1 = ps[1];
    let trozo = |txt: &str| p1.trozos.iter().find(|t| matches!(&t.cont, Cont::Texto(s) if s == txt)).unwrap_or_else(|| panic!("{txt}"));
    assert!(trozo("negrita").prop.negrita);
    assert!(trozo("cursiva").prop.cursiva);
    assert!(trozo("subrayado").prop.subrayado.is_some());
    assert!(trozo("tachado").prop.tachado);
    assert_eq!(trozo("rojo grande").prop.tam, 16.);
    assert_eq!(&*trozo("Arial").prop.fuente, "Arial");
    assert!(trozo("estilo propio").prop.cursiva);
    assert!(p1.trozos.iter().any(|t| matches!(t.cont, Cont::Nota(_))));
    // Alignment, indentation and lists.
    let p = |x: &str| *ps.iter().find(|p| p.texto().starts_with(x)).unwrap();
    assert_eq!(format!("{:?}", p("Centrado").prop.alin), "Centro");
    assert!(p("Justificado").prop.izq > 30. && p("Justificado").prop.primera > 20.);
    assert!(p("Primer punto").marca.is_some());
    assert_eq!(p("Dos a").marca.as_ref().map(|m| m.texto.as_str()), Some("2.a)"));
    // 3×3 table with a merged cell.
    let tabla = s.bloques.iter().find_map(|b| if let Bloque::Tabla(t) = b { Some(t) } else { None }).expect("tabla");
    assert_eq!(tabla.filas.len(), 3);
    assert_eq!(tabla.filas[1].celdas[0].columnas, 2);
    assert!(tabla.filas[0].celdas[0].fondo.is_some());
    // Inline image, page break, header and footer with page number.
    assert!(ps.iter().any(|p| p.trozos.iter().any(|t| matches!(&t.cont, Cont::Objeto(o) if matches!(o.dibujo, Dibujo::Imagen { .. })))));
    // LibreOffice stores the break as "page break before" on the next paragraph.
    assert!(p("Página nueva").prop.salto_antes);
    let cab = s.cabeceras[0].as_ref().expect("encabezado");
    assert_eq!(parrafos(cab)[0].texto(), "Encabezado de prueba");
    let pie = s.pies[0].as_ref().expect("pie");
    assert!(parrafos(pie)[0].trozos.iter().any(|t| matches!(t.cont, Cont::NumPagina)));
    // Footnotes and endnotes.
    assert_eq!(d.notas.len(), 2);
    assert!(d.notas.iter().any(|n| n.final_));
    // Second section in landscape with two columns.
    let s2 = &d.secciones[1];
    assert!(s2.ancho > s2.alto);
    assert_eq!(s2.columnas, 2);
    let mut f = dibujo::Fuentes::default();
    assert_eq!(maquetacion::maquetar(&d, &mut f).len(), 3);
}

/// Corrupted variants: no panics or hangs, and whatever comes out is readable by `documento`.
#[test]
fn archivos_rotos() {
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    let mut azar = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let t = std::time::Instant::now();
    let mut leidos = 0;
    let n: usize = std::env::var("BINARIO_ESTROPEAR").ok().and_then(|n| n.parse().ok()).unwrap_or(3000);
    for k in 0..n {
        let mut b = VARIADO.to_vec();
        for _ in 0..1 + azar() % 12 {
            let i = (azar() as usize) % b.len();
            let i = if k % 3 == 0 { i % 512 } else { i };
            b[i] = match azar() % 4 {
                0 => 0xFF,
                1 => 0,
                _ => azar() as u8,
            };
        }
        if k % 10 == 0 {
            b.truncate((azar() as usize) % b.len());
        }
        let _ = binario::tipo(&b);
        if let Ok(c) = binario::doc::a_docx(&b) {
            if k % 4 == 0 {
                let mut q = Paquete::de_bytes(c.bytes).unwrap();
                let parte = q.principal().unwrap();
                let n = q.xml(&parte).expect("XML bien formado");
                if Documento::leer(&mut q, &parte, &n, &mut Default::default()).is_ok() {
                    leidos += 1;
                }
            }
        }
    }
    assert!(leidos > 50, "{leidos}");
    assert!(t.elapsed().as_secs() < 60);
}
