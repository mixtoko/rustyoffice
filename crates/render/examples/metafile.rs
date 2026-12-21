//! Paints a WMF or EMF file to a PNG: `metafile FILE OUT.png [WIDTH]`.
use render::{metafile, Canvas, Command, Fonts, Painter};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = std::fs::read(&a[1]).expect("file");
    let (w, h) = metafile::size(&b).expect("not a metafile");
    let width: f32 = a.get(3).and_then(|w| w.parse().ok()).unwrap_or(w);
    let (pw, ph) = (width as usize, (width * h / w).max(1.) as usize);
    let n = metafile::read(&b, &mut Fonts::default(), pw as f32, ph as f32).map_or(0, |v| v.len());
    let mut px = vec![0xFF_FFFFu32; pw * ph];
    let t = std::time::Instant::now();
    let c = Command::Image { x: 0., y: 0., w: pw as f32, h: ph as f32, data: std::sync::Arc::new(b), clip: [0.; 4] };
    Painter::default().paint(&mut Canvas::new(&mut px, pw, ph), &[c], 1., 0., 0.);
    println!("{w}x{h}, {n} commands, painted in {:.1} ms", t.elapsed().as_secs_f64() * 1000.);
    let rgb: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
    image::save_buffer(&a[2], &rgb, pw as u32, ph as u32, image::ExtendedColorType::Rgb8).expect("png");
}
