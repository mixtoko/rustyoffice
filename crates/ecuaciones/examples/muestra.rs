//! Dibuja fórmulas escritas en la sintaxis de LibreOffice Math en un PNG, para mirarlas.
//! `cargo run -p ecuaciones --example muestra -- salida.png 'formula' 'otra' …`
use dibujo::{Fuentes, Lienzo, Orden, Pintor};
use ecuaciones::{maquetar, sintaxis, Ecuacion};

fn main() {
    let mut a = std::env::args().skip(1);
    let salida = a.next().expect("falta la salida");
    let formulas: Vec<String> = a.collect();
    let mut f = Fuentes::default();
    let (escala, tam) = (2f32, 14f32);
    let mut todas = vec![];
    let mut y = 10.;
    let mut ancho: f32 = 100.;
    for (i, s) in formulas.iter().enumerate() {
        let bloque = !s.starts_with('!');
        let s = s.trim_start_matches('!');
        let e = Ecuacion::nueva(sintaxis::leer(s), bloque);
        let d = maquetar(&e, tam, 0, &mut f);
        y += d.alto + 6.;
        let x = 10.;
        // Línea base en gris y caja en azul, para comprobar las medidas.
        todas.push(Orden::Linea { x0: x - 4., y0: y, x1: x + d.ancho + 4., y1: y, grosor: 0.3, color: 0xC0C0C0, patron: dibujo::Patron::Continuo });
        todas.extend(dibujo::marco(x, y - d.alto, d.ancho, d.alto + d.prof, 0.3, 0x8080FF));
        for o in d.ordenes.iter() {
            let mut o = o.clone();
            mover(&mut o, x, y);
            todas.push(o);
        }
        ancho = ancho.max(d.ancho + 20.);
        y += d.prof + 6.;
        let _ = i;
    }
    let (w, h) = ((ancho * escala) as usize, ((y + 10.) * escala) as usize);
    let mut px = vec![0xFFFFFFu32; w * h];
    let mut l = Lienzo::nuevo(&mut px, w, h);
    Pintor::default().pintar(&mut l, &todas, escala, 0., 0.);
    let im = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let p = px[y as usize * w + x as usize];
        image::Rgb([(p >> 16) as u8, (p >> 8) as u8, p as u8])
    });
    im.save(salida).unwrap();
}

fn mover(o: &mut Orden, dx: f32, dy: f32) {
    match o {
        Orden::Rect { x, y, .. } | Orden::Texto { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        Orden::Linea { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *x1 += dx;
            *y0 += dy;
            *y1 += dy;
        }
        _ => {}
    }
}
