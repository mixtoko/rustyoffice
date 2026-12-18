//! Like `pintar` in `maquetacion`, but translating the .doc (or the .ppt) first. For
//! `herramientas/comparar_word.py`, which requires the program to be called `pintar`, link it under
//! that name in another folder: `ln -s $PWD/target/release/examples/pintar_binario DIR/pintar`.
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("no se pudo leer");
    let t = Instant::now();
    if binario::tipo(&b) == Some(binario::Tipo::Presentacion) {
        return presentacion(&a, &b, t);
    }
    let c = match binario::doc::a_docx(&b) {
        Ok(c) => c,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let t0 = t.elapsed();
    let mut q = ooxml::Paquete::de_bytes(c.bytes).unwrap();
    let parte = q.principal().unwrap();
    let n = q.xml(&parte).unwrap();
    let d = match documento::Documento::leer(&mut q, &parte, &n, &mut Default::default()) {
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
    println!("{} páginas, traducir {t0:.1?}, lectura {t1:.1?}, total {t2:.1?}", p.len());
    c.avisos.iter().chain(&d.avisos).for_each(|a| println!("  aviso: {a}"));
    pintar(&a, &p);
}

/// Translates a .ppt and paints its slides.
fn presentacion(a: &[String], b: &[u8], t: Instant) {
    let c = match binario::ppt::a_pptx(b) {
        Ok(c) => c,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let t0 = t.elapsed();
    let mut q = ooxml::Paquete::de_bytes(c.bytes).unwrap();
    let mut f = dibujo::Fuentes::default();
    let p = match presentacion::leer(&mut q, &mut f, &mut |_| {}) {
        Ok(p) => p,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    println!("{} diapositivas, traducir {t0:.1?}, total {:.1?}", p.paginas.len(), t.elapsed());
    c.avisos.iter().chain(&p.avisos).for_each(|a| println!("  aviso: {a}"));
    for (i, n) in p.notas.iter().enumerate().filter(|n| !n.1.is_empty()) {
        println!("  notas {}: {} caracteres", i + 1, n.chars().count());
    }
    pintar(a, &p.paginas);
}

fn pintar(a: &[String], p: &[maquetacion::Pagina]) {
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
