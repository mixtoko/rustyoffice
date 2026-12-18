//! Lista los registros BIFF del flujo `Workbook` de un .xls (tipo, largo y primeros bytes).
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("no se pudo leer");
    let c = binario::cfb::Cfb::abrir(&b).expect("no es CFB");
    for e in &c.entradas {
        eprintln!("entrada {:?} tipo {} tam {}", e.nombre, e.tipo, e.tam);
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
