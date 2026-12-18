//! Lista los registros de un archivo antiguo: los BIFF del flujo `Workbook` de un .xls
//! (tipo, largo y primeros bytes) o el árbol de registros de un .ppt.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("no se pudo leer");
    let c = binario::cfb::Cfb::abrir(&b).expect("no es CFB");
    for e in &c.entradas {
        eprintln!("entrada {:?} tipo {} tam {}", e.nombre, e.tipo, e.tam);
    }
    if c.flujo("PowerPoint Document").is_some() && a.get(2).is_none() {
        let w = c.flujo("PowerPoint Document").unwrap();
        arbol(&w, 0, 0);
        return;
    }
    let w = c.flujo(a.get(2).map_or("Workbook", |s| s.as_str())).expect("sin flujo");
    let mut p = 0;
    while p + 4 <= w.len() {
        let t = u16::from_le_bytes([w[p], w[p + 1]]);
        let n = u16::from_le_bytes([w[p + 2], w[p + 3]]) as usize;
        let d = &w[p + 4..(p + 4 + n).min(w.len())];
        let h: Vec<String> = d.iter().take(24).map(|x| format!("{x:02x}")).collect();
        println!("{p:8} {t:04x} {n:5} {}", h.join(" "));
        p += 4 + n;
    }
}

/// Registros de PowerPoint y OfficeArt: cabecera de 8 bytes; versión 0xF = contenedor.
fn arbol(w: &[u8], base: usize, nivel: usize) {
    let mut p = 0;
    while p + 8 <= w.len() && nivel < 12 {
        let vi = u16::from_le_bytes([w[p], w[p + 1]]);
        let t = u16::from_le_bytes([w[p + 2], w[p + 3]]);
        let n = u32::from_le_bytes([w[p + 4], w[p + 5], w[p + 6], w[p + 7]]) as usize;
        let d = &w[p + 8..(p + 8 + n).min(w.len())];
        if vi & 0xF == 0xF {
            println!("{:8} {}{t:04x} inst {} [{n}]", base + p, "  ".repeat(nivel), vi >> 4);
            arbol(d, base + p + 8, nivel + 1);
        } else {
            let h: Vec<String> = d.iter().take(32).map(|x| format!("{x:02x}")).collect();
            println!("{:8} {}{t:04x} inst {} [{n}] {}", base + p, "  ".repeat(nivel), vi >> 4, h.join(" "));
        }
        p += 8 + n;
    }
}
