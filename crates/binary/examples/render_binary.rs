//! Like `paint` in `layout`, but translating the .doc (or the .ppt) first. For
//! `tools/compare_word.py`, which requires the program to be called `paint`, link it under
//! that name in another folder: `ln -s $PWD/target/release/examples/pintar_binario DIR/pintar`.
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("no se pudo leer");
    let t = Instant::now();
    if binary::kind(&b) == Some(binary::Kind::Presentation) {
        return presentation(&a, &b, t);
    }
    let c = match binary::doc::to_docx(&b) {
        Ok(c) => c,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let t0 = t.elapsed();
    let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    let d = match document::Document::read(&mut q, &part, &n, &mut Default::default()) {
        Ok(d) => d,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let t1 = t.elapsed();
    let mut f = render::Fonts::default();
    let p = layout::layout(&d, &mut f);
    let t2 = t.elapsed();
    println!("{} páginas, traducir {t0:.1?}, lectura {t1:.1?}, total {t2:.1?}", p.len());
    c.warnings.iter().chain(&d.warnings).for_each(|a| println!("  aviso: {a}"));
    paint(&a, &p);
}

/// Translates a .ppt and paints its slides.
fn presentation(a: &[String], b: &[u8], t: Instant) {
    let c = match binary::ppt::to_pptx(b) {
        Ok(c) => c,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    let t0 = t.elapsed();
    let mut q = ooxml::Package::from_bytes(c.bytes).unwrap();
    let mut f = render::Fonts::default();
    let p = match presentation::read(&mut q, &mut f, &mut |_| {}) {
        Ok(p) => p,
        Err(e) => {
            println!("ERROR {e}");
            std::process::exit(1)
        }
    };
    println!("{} diapositivas, traducir {t0:.1?}, total {:.1?}", p.pages.len(), t.elapsed());
    c.warnings.iter().chain(&p.warnings).for_each(|a| println!("  aviso: {a}"));
    for (i, n) in p.notes.iter().enumerate().filter(|n| !n.1.text.is_empty()) {
        println!("  notas {}: {} caracteres", i + 1, n.text.chars().count());
    }
    paint(a, &p.pages);
}

fn paint(a: &[String], p: &[layout::Page]) {
    let Some(dir) = a.get(2) else { return };
    let e: f32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.);
    let mut painter = render::Painter::default();
    let mut text = String::new();
    for (i, g) in p.iter().enumerate() {
        text += &g.text();
        text.push('\u{c}');
        let (w, h) = ((g.width * e) as usize, (g.height * e) as usize);
        let mut px = vec![0xFFFFFFu32; w * h];
        painter.paint(&mut render::Canvas::new(&mut px, w, h), &g.commands, e, 0., 0.);
        let im = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
            let c = px[y as usize * w + x as usize].to_be_bytes();
            image::Rgb([c[1], c[2], c[3]])
        });
        im.save(format!("{dir}/p{:03}.png", i + 1)).unwrap();
    }
    std::fs::write(format!("{dir}/texto.txt"), text).unwrap();
}
