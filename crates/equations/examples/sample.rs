//! Draws formulas written in LibreOffice Math syntax into a PNG, to look at them.
//! `cargo run -p equations --example sample -- salida.png 'formula' 'otra' …`
use render::{Fonts, Canvas, Command, Painter};
use equations::{layout, syntax, Equation};

fn main() {
    let mut a = std::env::args().skip(1);
    let output = a.next().expect("falta la salida");
    let formulas: Vec<String> = a.collect();
    let mut f = Fonts::default();
    let (scale, size) = (2f32, 14f32);
    let mut every = vec![];
    let mut y = 10.;
    let mut width: f32 = 100.;
    for (i, s) in formulas.iter().enumerate() {
        let block = !s.starts_with('!');
        let s = s.trim_start_matches('!');
        let e = Equation::fresh(syntax::read(s), block);
        let d = layout(&e, size, 0, &mut f);
        y += d.height + 6.;
        let x = 10.;
        // Baseline in grey and box in blue, to check the measurements.
        every.push(Command::Line { x0: x - 4., y0: y, x1: x + d.width + 4., y1: y, thickness: 0.3, color: 0xC0C0C0, dash: render::Dash::Solid });
        every.extend(render::frame(x, y - d.height, d.width, d.height + d.depth, 0.3, 0x8080FF));
        for o in d.commands.iter() {
            let mut o = o.clone();
            move_to(&mut o, x, y);
            every.push(o);
        }
        width = width.max(d.width + 20.);
        y += d.depth + 6.;
        let _ = i;
    }
    let (w, h) = ((width * scale) as usize, ((y + 10.) * scale) as usize);
    let mut px = vec![0xFFFFFFu32; w * h];
    let mut l = Canvas::new(&mut px, w, h);
    Painter::default().paint(&mut l, &every, scale, 0., 0.);
    let im = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let p = px[y as usize * w + x as usize];
        image::Rgb([(p >> 16) as u8, (p >> 8) as u8, p as u8])
    });
    im.save(output).unwrap();
}

fn move_to(o: &mut Command, dx: f32, dy: f32) {
    match o {
        Command::Rect { x, y, .. } | Command::Text { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
        Command::Line { x0, y0, x1, y1, .. } => {
            *x0 += dx;
            *x1 += dx;
            *y0 += dy;
            *y1 += dy;
        }
        _ => {}
    }
}
