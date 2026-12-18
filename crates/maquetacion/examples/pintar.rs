//! Paints the pages of a Word file to PNG and dumps their text, to compare it with LibreOffice.
use std::{path::Path, time::Instant};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let d = match documento::Documento::abrir(Path::new(&a[1])) {
        Ok(d) => d,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let t1 = t.elapsed();
    let mut f = dibujo::Fuentes::default();
    let p = maquetacion::maquetar(&d, &mut f);
    let t2 = t.elapsed();
    let pss = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let pss: u32 = pss.lines().find(|l| l.starts_with("Pss:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()).unwrap_or(0);
    println!("{} páginas, lectura {t1:.1?}, total {t2:.1?}, {} MB", p.len(), pss / 1024);
    d.avisos.iter().for_each(|a| println!("  aviso: {a}"));
    f.sustituidas.iter().for_each(|s| println!("  fuente: {} -> {}", s.0, s.1));
    let Some(dir) = a.get(2) else { return };
    let e: f32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.);
    let mut pintor = dibujo::Pintor::default();
    let mut texto = String::new();
    for (i, g) in p.iter().enumerate() {
        texto += &g.texto();
        texto.push('\u{c}');
        let (w, h) = ((g.ancho * e) as usize, (g.alto * e) as usize);
        let mut px = vec![0xFFFFFFu32; w * h];
        pintor.pintar(&mut dibujo::Lienzo::nuevo(&mut px, w, h), &g.ordenes, e, 0., 0.);
        let im = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
            let c = px[y as usize * w + x as usize].to_be_bytes();
            image::Rgb([c[1], c[2], c[3]])
        });
        im.save(format!("{dir}/p{:03}.png", i + 1)).unwrap();
    }
    std::fs::write(format!("{dir}/texto.txt"), texto).unwrap();
}
