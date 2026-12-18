//! .xls files made with LibreOffice from a hand-written XLSX (`pruebas/generar.py`): they are
//! translated and what `hoja` sees and edits is checked.
use hoja::edicion::Editor;
use hoja::Libro;
use ooxml::Paquete;

const VARIADO: &[u8] = include_bytes!("../pruebas/variado.xls");

fn abrir(b: &[u8]) -> (Libro, Paquete, Vec<String>) {
    let c = binario::xls::a_xlsx(b).expect("se traduce");
    let mut q = Paquete::de_bytes(c.bytes).unwrap();
    let l = Libro::de_paquete(&mut q, &mut |_| {}).expect("hoja lo lee");
    (l, q, c.avisos)
}

#[test]
fn tipo_de_hoja() {
    assert_eq!(binario::tipo(VARIADO), Some(binario::Tipo::Hoja));
}

#[test]
fn valores_formulas_y_formato() {
    let (l, _, avisos) = abrir(VARIADO);
    assert!(avisos.is_empty(), "{avisos:?}");
    let n: Vec<(&str, bool)> = l.hojas.iter().map(|h| (h.nombre.as_str(), h.oculta)).collect();
    assert_eq!(n, [("Ventas", false), ("Datos", false), ("Hoja con espacios", false), ("Oculta", true)]);
    let h = &l.hojas[0];
    let v = |f, c| l.visible(h, f, c);
    // Shared text, with accents and characters that XML escapes.
    assert_eq!(v(0, 0), "Nombre");
    assert_eq!(v(2, 0), "Pera & uva <dulce>");
    assert_eq!(v(3, 0), "Ñandú cigüeña €");
    assert_eq!(v(0, 3), "Normal negrita roja");
    // Number formats: custom, date, percentage and thousands.
    assert_eq!(v(1, 1), "1,500");
    assert_eq!(v(1, 2), "01/01/2024");
    assert_eq!(v(2, 3), "12,50\u{a0}%");
    assert_eq!(v(2, 4), "1.234.567,89");
    assert_eq!(v(1, 3), "VERDADERO");
    // Formulas: English text and stored value.
    let f = |fi, c| h.formula(fi, c).unwrap_or_default();
    assert_eq!(f(5, 1), "SUM(B2:B4)");
    assert_eq!(f(5, 2), "IF(B6>0,\"positivo\",\"negativo\")");
    assert_eq!(v(5, 2), "negativo");
    assert_eq!(f(5, 3), "Datos!A1*2+Datos!B2");
    assert_eq!(v(5, 3), "42,21");
    assert_eq!(f(6, 0), "VLOOKUP(\"Pera & uva <dulce>\",A2:B4,2,FALSE)");
    assert_eq!(f(6, 1), "_xlfn.IFERROR(1/0,\"error\")");
    assert_eq!(f(6, 2), "Impuesto*B2");
    assert_eq!(f(6, 4), "AVERAGE(B:B)");
    assert_eq!(f(6, 5), "SUMPRODUCT({1,2;3,4},{1,1;1,1})");
    assert_eq!(f(7, 1), "'Hoja con espacios'!A1&\"!\"");
    assert_eq!(v(7, 1), "hola!");
    assert_eq!(f(12, 2), "B13+$A$10");
    // Structure: merged and hidden cells, heights, widths, links and comments.
    assert!(h.combinada(8, 0).is_some());
    assert_eq!(h.alto.tam(4), 0.);
    assert_eq!(h.ancho.tam(6), 0.);
    assert!(h.alto.tam(2) > h.alto.tam(1) * 1.5);
    assert!(h.ancho.tam(0) > h.ancho.tam(1) * 2.);
    assert_eq!(h.enlace(1, 5), Some("https://example.com/a?b=1"));
    assert!(h.enlace(2, 5).is_some_and(|e| e.contains("Datos")));
    assert_eq!(h.comentarios.get(&(1, 1)).map(|s| s.contains("Precio sin IVA")), Some(true));
    let nombres: Vec<&str> = l.nombres.iter().map(|n| n.nombre.as_str()).collect();
    assert!(nombres.contains(&"Impuesto") && nombres.contains(&"Lista"), "{nombres:?}");
}

#[test]
fn se_edita_y_se_guarda() {
    let (mut l, q, _) = abrir(VARIADO);
    let mut e = Editor::de_paquete(q).unwrap();
    e.escribir(&mut l, 0, vec![(20, 0, "=B2*4".into()), (20, 1, "hola".into())]).unwrap();
    assert_eq!(l.visible(&l.hojas[0], 20, 0), "6");
    let b = e.bytes(&l).unwrap();
    let m = Libro::de_paquete(&mut Paquete::de_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(m.visible(&m.hojas[0], 20, 1), "hola");
    assert_eq!(m.visible(&m.hojas[0], 5, 2), "negativo");
}

/// Corrupted variants: no panics or hangs, and whatever comes out is readable by `hoja`.
#[test]
fn archivos_rotos() {
    let mut s = 0x9E37_79B9_7F4A_7C15u64;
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
        let n = 1 + azar() % 12;
        for _ in 0..n {
            let i = (azar() as usize) % b.len();
            // More hits on the data stream (after the directory) than on the header.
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
        if let Ok(c) = binario::xls::a_xlsx(&b) {
            if k % 4 == 0 {
                if let Ok(mut q) = Paquete::de_bytes(c.bytes) {
                    if Libro::de_paquete(&mut q, &mut |_| {}).is_ok() {
                        leidos += 1;
                    }
                }
            }
        }
    }
    assert!(leidos > 50, "{leidos}");
    assert!(t.elapsed().as_secs() < 60);
}
