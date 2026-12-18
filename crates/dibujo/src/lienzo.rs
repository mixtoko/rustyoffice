//! CPU painting onto 0x00RRGGBB pixels.
use crate::{Cara, Color, Figura, Orden, Patron, Pintura};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Arc;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Angle, Format, Transform, Vector};

const MAX_GLIFOS: usize = 8 << 20;
const MAX_IMAGENES: usize = 48 << 20;
const MAX_PIXELES: u64 = 64_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Caja {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}
impl Caja {
    fn cortar(self, o: Caja) -> Caja {
        Caja { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    fn vacia(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
}

pub struct Lienzo<'a> {
    px: &'a mut [u32],
    pub ancho: usize,
    pub alto: usize,
    recorte: Caja,
    pila: Vec<Caja>,
    /// Reused between shapes of the same frame.
    cob: Vec<f32>,
}

#[inline]
fn mezcla(d: u32, s: u32, a: u32) -> u32 {
    // a: 0..=255, mapped to 0..=256
    let a = a + (a >> 7);
    let i = 256 - a;
    let rb = ((d & 0xFF00FF) * i + (s & 0xFF00FF) * a) >> 8 & 0xFF00FF;
    let g = ((d & 0x00FF00) * i + (s & 0x00FF00) * a) >> 8 & 0x00FF00;
    rb | g
}
fn red(v: f32) -> i32 {
    v.round().clamp(-1e6, 1e6) as i32
}

impl<'a> Lienzo<'a> {
    pub fn nuevo(px: &'a mut [u32], ancho: usize, alto: usize) -> Lienzo<'a> {
        assert!(px.len() >= ancho * alto);
        let recorte = Caja { x0: 0, y0: 0, x1: ancho as i32, y1: alto as i32 };
        Lienzo { px, ancho, alto, recorte, pila: vec![], cob: vec![] }
    }
    fn fila(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let b = y as usize * self.ancho;
        &mut self.px[b + x0 as usize..b + x1 as usize]
    }
    pub fn meter_recorte(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.pila.push(self.recorte);
        self.recorte = self.recorte.cortar(Caja { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
    }
    pub fn sacar_recorte(&mut self) {
        if let Some(r) = self.pila.pop() {
            self.recorte = r;
        }
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let c = self.recorte.cortar(Caja { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
        if c.vacia() {
            return;
        }
        for y in c.y0..c.y1 {
            self.fila(y, c.x0, c.x1).fill(color);
        }
    }
    pub fn velo(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color, alfa: f32) {
        let c = self.recorte.cortar(Caja { x0: red(x), y0: red(y), x1: red(x + w), y1: red(y + h) });
        if c.vacia() {
            return;
        }
        let a = (alfa.clamp(0., 1.) * 255.) as u32;
        for y in c.y0..c.y1 {
            for p in self.fila(y, c.x0, c.x1) {
                *p = mezcla(*p, color, a);
            }
        }
    }
    /// Copies an already drawn image of `w`×`h` points with its corner at (x, y).
    pub fn volcar(&mut self, x: i32, y: i32, w: usize, h: usize, src: &[u32]) {
        self.mezclar(x, y, w, h, src, 1.);
    }
    /// The same, over what is there with opacity `alfa`: this is how two images are blended.
    pub fn mezclar(&mut self, x: i32, y: i32, w: usize, h: usize, src: &[u32], alfa: f32) {
        if src.len() < w * h || w > i32::MAX as usize || h > i32::MAX as usize {
            return;
        }
        let c = self.recorte.cortar(Caja { x0: x, y0: y, x1: x.saturating_add(w as i32), y1: y.saturating_add(h as i32) });
        if c.vacia() || alfa <= 0. {
            return;
        }
        let a = (alfa.min(1.) * 255.) as u32;
        for yy in c.y0..c.y1 {
            let o = (yy - y) as usize * w + (c.x0 - x) as usize;
            let s = &src[o..o + (c.x1 - c.x0) as usize];
            let d = self.fila(yy, c.x0, c.x1);
            if a >= 255 {
                d.copy_from_slice(s);
            } else {
                d.iter_mut().zip(s).for_each(|(d, s)| *d = mezcla(*d, *s, a));
            }
        }
    }
    pub fn linea(&mut self, a: (f32, f32), b: (f32, f32), grosor: f32, color: Color, p: Patron) {
        let g = grosor.max(1.).round();
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let trozo = match p {
            Patron::Continuo => 0.,
            Patron::Puntos => g.max(1.),
            Patron::Rayas => g * 3.,
        };
        if dx == 0. || dy == 0. {
            // Lines aligned with the pixels: sharp.
            let d = (g / 2.).floor();
            let h = dy == 0.;
            let (i, f) = if h { (a.0.min(b.0), a.0.max(b.0)) } else { (a.1.min(b.1), a.1.max(b.1)) };
            let mut pon = |i: f32, f: f32| {
                if h {
                    self.rect(i.round(), a.1.round() - d, f.round() - i.round(), g, color)
                } else {
                    self.rect(a.0.round() - d, i.round(), g, f.round() - i.round(), color)
                }
            };
            if trozo == 0. {
                pon(i, f + 1.);
            } else {
                // Only what falls on screen, so huge lines are not walked.
                let lim = self.recorte;
                let (lo, hi) = if h { (lim.x0, lim.x1) } else { (lim.y0, lim.y1) };
                let mut k = i + ((lo as f32 - i) / (trozo * 2.)).floor().max(0.) * trozo * 2.;
                let f = f.min(hi as f32);
                while k < f {
                    let fin = (k + trozo).min(f);
                    if h {
                        self.rect(k.round(), a.1.round() - d, fin.round() - k.round(), g, color)
                    } else {
                        self.rect(a.0.round() - d, k.round(), g, fin.round() - k.round(), color)
                    }
                    k += trozo * 2.;
                }
            }
            return;
        }
        let l = dx.hypot(dy);
        if !l.is_finite() || l > 1e5 {
            return;
        }
        let (nx, ny) = (-dy / l * grosor.max(1.) / 2., dx / l * grosor.max(1.) / 2.);
        let mut tramo = |t0: f32, t1: f32| {
            let p = |t: f32| (a.0 + dx * t, a.1 + dy * t);
            let (p, q) = (p(t0), p(t1));
            self.poligono(&[(p.0 + nx, p.1 + ny), (q.0 + nx, q.1 + ny), (q.0 - nx, q.1 - ny), (p.0 - nx, p.1 - ny)], color);
        };
        if trozo == 0. {
            tramo(0., 1.);
        } else {
            let mut k = 0.;
            while k < l {
                tramo(k / l, ((k + trozo) / l).min(1.));
                k += trozo * 2.;
            }
        }
    }
    /// Antialiased fill: 4 scanlines per pixel and exact horizontal coverage.
    pub fn poligono(&mut self, p: &[(f32, f32)], color: Color) {
        self.cubrir(&[p], false, |_, _, d, a| *d = mezcla(*d, color, a));
    }
    /// Walks the covered pixels. With `no_cero`, overlaps do not leave holes.
    fn cubrir(&mut self, c: &[&[(f32, f32)]], no_cero: bool, mut pon: impl FnMut(i32, i32, &mut u32, u32)) {
        const S: i32 = 4;
        let r = self.recorte;
        let (mut y0, mut y1) = (f32::MAX, f32::MIN);
        // Edges that cross some row: top, bottom, x at the top, slope and direction.
        let mut lados: Vec<(f32, f32, f32, f32, i32)> = vec![];
        for p in c {
            if p.len() < 3 {
                continue;
            }
            for i in 0..p.len() {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) {
                    return;
                }
                if a.1 == b.1 {
                    continue;
                }
                let (u, v, s) = if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) };
                lados.push((u.1, v.1, u.0, (v.0 - u.0) / (v.1 - u.1), s));
                y0 = y0.min(u.1);
                y1 = y1.max(v.1);
            }
        }
        let y0 = (y0.floor().max(r.y0 as f32)) as i32;
        let y1 = (y1.ceil().min(r.y1 as f32)) as i32;
        if r.vacia() || y0 >= y1 {
            return;
        }
        lados.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = (r.x1 - r.x0) as usize;
        // Coverage of one row, as wide as the clip: only the touched stretch is cleared after
        // each row, not the whole width (small shapes on a wide window cost a lot otherwise).
        let mut cob = std::mem::take(&mut self.cob);
        cob.clear();
        cob.resize(n + 1, 0.);
        let mut xs: Vec<(f32, i32)> = vec![];
        let (mut activos, mut sig): (Vec<usize>, usize) = (vec![], 0);
        for y in y0..y1 {
            while sig < lados.len() && lados[sig].0 < (y + 1) as f32 {
                activos.push(sig);
                sig += 1;
            }
            activos.retain(|i| lados[*i].1 > y as f32);
            if activos.is_empty() {
                continue;
            }
            let (mut mn, mut mx) = (n, 0);
            for s in 0..S {
                let yy = y as f32 + (s as f32 + 0.5) / S as f32;
                xs.clear();
                xs.extend(activos.iter().map(|i| &lados[*i]).filter(|l| l.0 <= yy && l.1 > yy).map(|l| (l.2 + (yy - l.0) * l.3, l.4)));
                xs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (mut vueltas, mut desde) = (0, 0f32);
                for (x, s) in &xs {
                    let antes = vueltas != 0;
                    vueltas = if no_cero { vueltas + s } else { 1 - vueltas };
                    if !antes {
                        desde = *x;
                        continue;
                    }
                    if vueltas != 0 {
                        continue;
                    }
                    let a = (desde - r.x0 as f32).clamp(0., n as f32);
                    let b = (x - r.x0 as f32).clamp(0., n as f32);
                    if b <= a {
                        continue;
                    }
                    let (i, j) = (a as usize, (b as usize).min(n - 1));
                    mn = mn.min(i);
                    mx = mx.max(j + 1);
                    if i >= j {
                        cob[i.min(n - 1)] += b - a;
                    } else {
                        cob[i] += (i + 1) as f32 - a;
                        cob[i + 1..j].iter_mut().for_each(|c| *c += 1.);
                        cob[j] += b - j as f32;
                    }
                }
            }
            if mn < mx {
                let x0 = r.x0;
                let f = self.fila(y, x0 + mn as i32, x0 + mx.min(n) as i32);
                for (k, (d, c)) in f.iter_mut().zip(&cob[mn..]).enumerate() {
                    let a = (c * 255. / S as f32).min(255.) as u32;
                    if a > 0 {
                        pon(x0 + (mn + k) as i32, y, d, a);
                    }
                }
                // Every write of this row falls inside mn..mx.
                cob[mn..mx].fill(0.);
            }
        }
        self.cob = cob;
    }
    fn mascara(&mut self, g: &Mapa, m: &[u8], x: i32, y: i32, color: Color) {
        let c = self.recorte.cortar(Caja { x0: x, y0: y, x1: x + g.w, y1: y + g.h });
        if c.vacia() {
            return;
        }
        for yy in c.y0..c.y1 {
            let i = ((yy - y) * g.w + c.x0 - x) as usize;
            let d = self.fila(yy, c.x0, c.x1);
            if g.color {
                for (k, p) in d.iter_mut().enumerate() {
                    let q = &m[(i + k) * 4..(i + k) * 4 + 4];
                    let s = (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32;
                    *p = mezcla(*p, s, q[3] as u32);
                }
            } else {
                for (p, a) in d.iter_mut().zip(&m[i..]) {
                    match *a {
                        0 => {}
                        255 => *p = color,
                        a => *p = mezcla(*p, color, a as u32),
                    }
                }
            }
        }
    }
    fn mapa_bits(&mut self, im: &Escalada, x: i32, y: i32) {
        let c = self.recorte.cortar(Caja { x0: x, y0: y, x1: x + im.w, y1: y + im.h });
        if c.vacia() {
            return;
        }
        for yy in c.y0..c.y1 {
            let i = ((yy - y) * im.w + c.x0 - x) as usize;
            let d = self.fila(yy, c.x0, c.x1);
            let s = &im.px[i..i + d.len()];
            if im.opaca {
                for (p, s) in d.iter_mut().zip(s) {
                    *p = s & 0xFFFFFF;
                }
            } else {
                for (p, s) in d.iter_mut().zip(s) {
                    *p = mezcla(*p, s & 0xFFFFFF, s >> 24);
                }
            }
        }
    }
}

struct Mapa {
    ini: usize,
    w: i32,
    h: i32,
    izq: i32,
    arr: i32,
    color: bool,
}
struct Escalada {
    w: i32,
    h: i32,
    /// 0xAARRGGBB
    px: Vec<u32>,
    opaca: bool,
    uso: u64,
}
type ClaveGlifo = (u64, u16, u32, u8, i16);
type ClaveImagen = (usize, usize, i32, i32, [u32; 4]);

/// Paints commands and keeps the glyphs and images already prepared.
#[derive(Default)]
pub struct Pintor {
    cx: ScaleContext,
    glifos: HashMap<ClaveGlifo, Mapa>,
    bits: Vec<u8>,
    imagenes: HashMap<ClaveImagen, Option<Escalada>>,
    uso: u64,
}

/// Formats that can be shown.
pub fn imagen_compatible(b: &[u8]) -> bool {
    image::guess_format(b).is_ok_and(|f| f.reading_enabled())
}
/// Width, height and file extension of an image Word can open.
pub fn medir_imagen(b: &[u8]) -> Option<(u32, u32, &'static str)> {
    use image::ImageFormat::*;
    let e = match image::guess_format(b).ok()? {
        Png => "png",
        Jpeg => "jpg",
        Gif => "gif",
        Bmp => "bmp",
        _ => return None,
    };
    let (w, h) = image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok()?;
    Some((w, h, e))
}

/// Changes the colours according to the lightness of each pixel.
pub fn recolorear(b: &[u8], tabla: &[Color; 256]) -> Option<Vec<u8>> {
    let (w, h) = medidas_imagen(b)?;
    if w as u64 * h as u64 > MAX_PIXELES {
        return None;
    }
    let mut l = image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(512 << 20);
    l.limits(lim);
    let mut im = l.decode().ok()?;
    // It is for backgrounds and decorations: more detail is not noticeable and costs memory.
    if w > 1920 || h > 1920 {
        im = im.thumbnail(1920, 1920);
    }
    let mut p = im.into_rgba8();
    for q in p.pixels_mut() {
        let y = (q[0] as u32 * 54 + q[1] as u32 * 183 + q[2] as u32 * 19) >> 8;
        let c = tabla[y.min(255) as usize];
        (q[0], q[1], q[2]) = ((c >> 16) as u8, (c >> 8) as u8, c as u8);
    }
    let mut o = vec![];
    p.write_to(&mut Cursor::new(&mut o), image::ImageFormat::Png).ok()?;
    Some(o)
}

/// Image turned a quarter of a turn, as JPEG if it was one (photos) and PNG otherwise.
pub fn girar_imagen(b: &[u8], derecha: bool) -> Option<(Vec<u8>, &'static str)> {
    let (w, h) = medidas_imagen(b)?;
    if w as u64 * h as u64 > MAX_PIXELES {
        return None;
    }
    let mut l = image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?;
    let jpeg = l.format() == Some(image::ImageFormat::Jpeg);
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(512 << 20);
    l.limits(lim);
    let im = l.decode().ok()?;
    let im = if derecha { im.rotate90() } else { im.rotate270() };
    let mut o = vec![];
    if jpeg {
        let im = image::DynamicImage::ImageRgb8(im.into_rgb8());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut Cursor::new(&mut o), 92).encode_image(&im).ok()?;
        Some((o, "jpeg"))
    } else {
        im.write_to(&mut Cursor::new(&mut o), image::ImageFormat::Png).ok()?;
        Some((o, "png"))
    }
}

pub fn medidas_imagen(b: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok()
}

fn escalar(b: &[u8], w: i32, h: i32, r: [f32; 4]) -> Option<Escalada> {
    let (iw, ih) = medidas_imagen(b)?;
    if iw as u64 * ih as u64 > MAX_PIXELES || iw == 0 || ih == 0 {
        return None;
    }
    let mut l = image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(512 << 20);
    l.limits(lim);
    let im = l.decode().ok()?;
    let k = |v: f32, n: u32| (v.clamp(0., 0.99) * n as f32) as u32;
    let (x, y) = (k(r[0], iw), k(r[1], ih));
    let (cw, ch) = ((iw - x).saturating_sub(k(r[2], iw)).max(1), (ih - y).saturating_sub(k(r[3], ih)).max(1));
    let im = if (x, y, cw, ch) == (0, 0, iw, ih) { im } else { im.crop_imm(x, y, cw, ch) };
    let (w2, h2) = (w as u32, h as u32);
    let im = if (w2, h2) == (cw, ch) {
        im
    } else if w2 <= cw && h2 <= ch {
        im.thumbnail_exact(w2, h2)
    } else {
        im.resize_exact(w2, h2, image::imageops::FilterType::Triangle)
    };
    let opaca = !im.color().has_alpha();
    let px = im.into_rgba8().pixels().map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])).collect();
    Some(Escalada { w, h, px, opaca, uso: 0 })
}

impl Pintor {
    /// Paints with `escala` pixels per unit and the origin shifted.
    pub fn pintar(&mut self, l: &mut Lienzo, ordenes: &[Orden], e: f32, dx: f32, dy: f32) {
        let base = l.pila.len();
        for o in ordenes {
            match o {
                Orden::Rect { x, y, w, h, color } => l.rect(x * e + dx, y * e + dy, w * e, h * e, *color),
                Orden::Velo { x, y, w, h, color, alfa } => l.velo(x * e + dx, y * e + dy, w * e, h * e, *color, *alfa),
                Orden::Linea { x0, y0, x1, y1, grosor, color, patron } => {
                    l.linea((x0 * e + dx, y0 * e + dy), (x1 * e + dx, y1 * e + dy), grosor * e, *color, *patron)
                }
                Orden::Poligono { puntos, color } => {
                    let p: Vec<_> = puntos.iter().map(|p| (p.0 * e + dx, p.1 * e + dy)).collect();
                    l.poligono(&p, *color)
                }
                Orden::Figura(g) => self.figura(l, g, e, dx, dy),
                Orden::Texto { x, y, tam, color, forma, giro } => {
                    let (x, y, t) = (x * e + dx, y * e + dy, tam * e);
                    let fuera = *giro == 0.
                        && (y + t < l.recorte.y0 as f32
                            || y - 1.5 * t > l.recorte.y1 as f32
                            || x > l.recorte.x1 as f32
                            || x + (forma.ancho + 1.) * t < l.recorte.x0 as f32);
                    if t < 1. || fuera {
                        continue;
                    }
                    let (s, c) = giro.to_radians().sin_cos();
                    for g in &forma.glifos {
                        let (gx, gy) = (g.x * t, g.y * t);
                        let px = x + gx * c - gy * s;
                        let py = y - gx * s - gy * c;
                        self.glifo(l, &forma.caras[g.cara as usize], g.id, t, px, py, *color, *giro);
                    }
                }
                Orden::Imagen { x, y, w, h, datos, recorte } => {
                    let (x0, y0) = (red(x * e + dx), red(y * e + dy));
                    let (w, h) = (red(x * e + dx + w * e) - x0, red(y * e + dy + h * e) - y0);
                    self.imagen(l, datos, x0, y0, w, h, *recorte);
                }
                Orden::Recorte { x, y, w, h } => l.meter_recorte(x * e + dx, y * e + dy, w * e, h * e),
                Orden::FinRecorte => {
                    if l.pila.len() > base {
                        l.sacar_recorte()
                    }
                }
            }
        }
        while l.pila.len() > base {
            l.sacar_recorte();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn glifo(&mut self, l: &mut Lienzo, c: &Arc<Cara>, id: u16, t: f32, x: f32, y: f32, color: Color, giro: f32) {
        if !(x.abs() < 1e6 && y.abs() < 1e6) || t > 2000. {
            return;
        }
        let (fx, sub) = if giro == 0. {
            let q = (x * 4.).round() as i32;
            (q.div_euclid(4), q.rem_euclid(4) as u8)
        } else {
            (x.round() as i32, 0)
        };
        let k = (c.clave, id, (t * 32.).round() as u32, sub, giro as i16);
        if !self.glifos.contains_key(&k) {
            if self.bits.len() > MAX_GLIFOS {
                self.bits = Vec::new();
                self.glifos.clear();
            }
            let mut s = self.cx.builder(c.fuente()).size(t).hint(false).variations(c.variaciones()).build();
            let fuentes = [
                Source::ColorOutline(0),
                Source::ColorBitmap(StrikeWith::BestFit),
                Source::Outline,
            ];
            let mut r = Render::new(&fuentes);
            r.format(Format::Alpha).offset(Vector::new(sub as f32 / 4., 0.));
            if c.negrita_falsa {
                r.embolden(t / 40.);
            }
            let mut tr = None;
            if c.cursiva_falsa {
                tr = Some(Transform::skew(Angle::from_degrees(12.), Angle::from_degrees(0.)));
            }
            if giro != 0. {
                let g = Transform::rotation(Angle::from_degrees(giro));
                tr = Some(tr.map_or(g, |s| s.then(&g)));
            }
            r.transform(tr);
            let m = match r.render(&mut s, id) {
                Some(im) => {
                    let ini = self.bits.len();
                    self.bits.extend_from_slice(&im.data);
                    Mapa {
                        ini,
                        w: im.placement.width as i32,
                        h: im.placement.height as i32,
                        izq: im.placement.left,
                        arr: im.placement.top,
                        color: im.content == swash::scale::image::Content::Color,
                    }
                }
                None => Mapa { ini: 0, w: 0, h: 0, izq: 0, arr: 0, color: false },
            };
            self.glifos.insert(k, m);
        }
        let m = &self.glifos[&k];
        if m.w > 0 {
            l.mascara(m, &self.bits[m.ini..], fx + m.izq, y.round() as i32 - m.arr, color);
        }
    }

    fn figura(&mut self, l: &mut Lienzo, g: &Figura, e: f32, dx: f32, dy: f32) {
        let mut g2;
        let g = if (e, dx, dy) == (1., 0., 0.) {
            g
        } else {
            g2 = g.clone();
            g2.transformar(&|p| (p.0 * e + dx, p.1 * e + dy));
            if let Some(Pintura::Radial { radio, .. }) = &mut g2.relleno {
                *radio *= e;
            }
            &g2
        };
        let c: Vec<&[(f32, f32)]> = g.contornos.iter().map(|c| &c.0[..]).collect();
        let op = |a: f32| (a.clamp(0., 1.) * 256.) as u32;
        // Gradients are looked up in a table of 256 colours.
        let tabla = |v: &[crate::figura::Parada]| -> Vec<(u32, u32)> {
            (0..256).map(|i| { let (c, a) = crate::figura::en_parada(v, i as f32 / 255.); (c, op(a)) }).collect()
        };
        match &g.relleno {
            None => {}
            Some(Pintura::Liso(color, alfa)) => {
                let k = op(*alfa);
                l.cubrir(&c, false, |_, _, d, a| *d = mezcla(*d, *color, a * k >> 8));
            }
            Some(Pintura::Lineal { a, b, paradas }) => {
                let t = tabla(paradas);
                let (vx, vy) = (b.0 - a.0, b.1 - a.1);
                let q = 255. / (vx * vx + vy * vy).max(1e-6);
                l.cubrir(&c, false, |x, y, d, cob| {
                    let k = ((x as f32 + 0.5 - a.0) * vx + (y as f32 + 0.5 - a.1) * vy) * q;
                    let (c, a) = t[k.clamp(0., 255.) as usize];
                    *d = mezcla(*d, c, cob * a >> 8);
                });
            }
            Some(Pintura::Radial { centro, radio, paradas }) => {
                let t = tabla(paradas);
                let q = 255. / radio.max(1e-3);
                l.cubrir(&c, false, |x, y, d, cob| {
                    let k = (x as f32 + 0.5 - centro.0).hypot(y as f32 + 0.5 - centro.1) * q;
                    let (c, a) = t[k.clamp(0., 255.) as usize];
                    *d = mezcla(*d, c, cob * a >> 8);
                });
            }
            Some(Pintura::Imagen { datos, recorte, m, alfa }) => {
                let (w, h) = (red(m[0].hypot(m[1])).max(1), red(m[2].hypot(m[3])).max(1));
                let det = m[0] * m[3] - m[1] * m[2];
                if det == 0. {
                    return;
                }
                let k = op(*alfa);
                let im = self.preparar(datos, w, h, *recorte);
                l.cubrir(&c, false, |x, y, d, cob| {
                    let Some(im) = im else {
                        *d = mezcla(*d, 0xE8E8E8, cob);
                        return;
                    };
                    let (px, py) = (x as f32 + 0.5 - m[4], y as f32 + 0.5 - m[5]);
                    let u = (px * m[3] - py * m[2]) / det;
                    let v = (py * m[0] - px * m[1]) / det;
                    if !(-0.02..=1.02).contains(&u) || !(-0.02..=1.02).contains(&v) {
                        return;
                    }
                    let (i, j) = (((u * im.w as f32) as i32).clamp(0, im.w - 1), ((v * im.h as f32) as i32).clamp(0, im.h - 1));
                    let s = im.px[(j * im.w + i) as usize];
                    let a = if im.opaca { 255 } else { s >> 24 };
                    *d = mezcla(*d, s & 0xFFFFFF, (cob * a / 255) * k >> 8);
                });
            }
        }
        if let Some(t) = &g.trazo {
            let k = op(t.alfa);
            // The thinnest strokes get lighter instead of thinner.
            let g2 = t.grosor.max(1.);
            let v = crate::figura::contorno_de_trazo(&g.contornos, g2, t.patron);
            let c: Vec<&[(f32, f32)]> = v.iter().map(|c| &c[..]).collect();
            l.cubrir(&c, true, |_, _, d, a| *d = mezcla(*d, t.color, a * k >> 8));
        }
    }

    /// The image at its on-screen size, from the cache if it is there.
    fn preparar(&mut self, d: &Arc<Vec<u8>>, w: i32, h: i32, r: [f32; 4]) -> Option<&Escalada> {
        if w <= 0 || h <= 0 || w > 16_000 || h > 16_000 || w as i64 * h as i64 > MAX_PIXELES as i64 {
            return None;
        }
        self.uso += 1;
        let k = (Arc::as_ptr(d) as usize, d.len(), w, h, r.map(f32::to_bits));
        if !self.imagenes.contains_key(&k) {
            let n = escalar(d, w, h, r);
            let nuevo = n.as_ref().map_or(0, |n| n.px.len() * 4);
            let mut total: usize = self.imagenes.values().flatten().map(|i| i.px.len() * 4).sum();
            while total + nuevo > MAX_IMAGENES {
                let Some(v) = self
                    .imagenes
                    .iter()
                    .filter_map(|(k, i)| i.as_ref().map(|i| (i.uso, *k, i.px.len() * 4)))
                    .min_by_key(|x| x.0)
                else {
                    break;
                };
                self.imagenes.remove(&v.1);
                total -= v.2;
            }
            self.imagenes.insert(k, n);
        }
        let uso = self.uso;
        self.imagenes.get_mut(&k)?.as_mut().map(|i| {
            i.uso = uso;
            &*i
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn imagen(&mut self, l: &mut Lienzo, d: &Arc<Vec<u8>>, x: i32, y: i32, w: i32, h: i32, r: [f32; 4]) {
        let visible = l.recorte.cortar(Caja { x0: x, y0: y, x1: x.saturating_add(w), y1: y.saturating_add(h) });
        if visible.vacia() || w > 16_000 || h > 16_000 || w as i64 * h as i64 > MAX_PIXELES as i64 {
            return;
        }
        match self.preparar(d, w, h, r) {
            Some(i) => l.mapa_bits(i, x, y),
            _ => {
                l.rect(x as f32, y as f32, w as f32, h as f32, 0xE8E8E8);
                l.linea((x as f32, y as f32), ((x + w) as f32, (y + h) as f32), 1., 0xB0B0B0, Patron::Continuo);
                l.linea(((x + w) as f32, y as f32), (x as f32, (y + h) as f32), 1., 0xB0B0B0, Patron::Continuo);
            }
        }
    }

    /// Forgets prepared images, for example when a document is closed.
    pub fn vaciar_imagenes(&mut self) {
        self.imagenes = HashMap::new();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn recorte_respetado() {
        let mut px = vec![0u32; 100];
        let mut l = Lienzo::nuevo(&mut px, 10, 10);
        l.meter_recorte(2., 2., 3., 3.);
        l.rect(-5., -5., 100., 100., 7);
        l.poligono(&[(-50., -50.), (50., -50.), (50., 50.), (-50., 50.)], 9);
        l.sacar_recorte();
        l.sacar_recorte();
        assert_eq!(px.iter().filter(|p| **p != 0).count(), 9);
        assert_eq!((px[22], px[44], px[55]), (9, 9, 0));
    }
    #[test]
    fn volcar_y_mezclar() {
        let mut px = vec![0u32; 100];
        let mut l = Lienzo::nuevo(&mut px, 10, 10);
        let src = vec![0xFF00FF; 16];
        // Half outside: only what falls inside.
        l.volcar(8, 8, 4, 4, &src);
        l.mezclar(0, 0, 4, 4, &src, 0.5);
        l.volcar(0, 0, 4, 4, &src[..3]);
        assert_eq!(px.iter().filter(|p| **p == 0xFF00FF).count(), 4);
        assert_eq!(px[99], 0xFF00FF);
        assert!(px[0] > 0x700070 && px[0] < 0x900090 && px[0] & 0xFF00 == 0, "{:X}", px[0]);
    }
    #[test]
    fn poligono_suave() {
        let mut px = vec![0u32; 100];
        Lienzo::nuevo(&mut px, 10, 10).poligono(&[(1.5, 1.), (4., 1.), (4., 4.), (1.5, 4.)], 0xFFFFFF);
        assert!((0x70..0x90).contains(&(px[11] & 255)), "{:x}", px[11]);
        assert_eq!((px[12], px[14], px[42]), (0xFFFFFF, 0, 0));
    }
    #[test]
    fn valores_extremos() {
        let mut px = vec![0u32; 100];
        let mut l = Lienzo::nuevo(&mut px, 10, 10);
        for v in [f32::NAN, f32::INFINITY, -1e30, 1e30, 0.] {
            l.rect(v, v, v, v, 1);
            l.linea((v, 0.), (3., v), v, 1, Patron::Rayas);
            l.linea((v, 1.), (3., 1.), 1., 1, Patron::Puntos);
            l.poligono(&[(v, 0.), (3., v), (v, v)], 1);
        }
    }
    #[test]
    fn pinta_texto_e_imagen() {
        let mut f = crate::Fuentes::default();
        let c = f.buscar("Carlito", false, false);
        let forma = f.formar(&c, "Hola");
        let mut px = vec![0xFFFFFFu32; 100 * 40];
        let mut p = Pintor::default();
        let mut l = Lienzo::nuevo(&mut px, 100, 40);
        p.pintar(&mut l, &[Orden::Texto { x: 2., y: 30., tam: 24., color: 0, forma, giro: 0. }], 1., 0., 0.);
        assert!(px.iter().filter(|p| **p == 0).count() > 50);
        let mut png = vec![];
        image::RgbImage::from_pixel(4, 4, image::Rgb([255, 0, 0]))
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let mut l = Lienzo::nuevo(&mut px, 100, 40);
        let im = |d: Vec<u8>| Orden::Imagen { x: 0., y: 0., w: 10., h: 10., datos: Arc::new(d), recorte: [0.; 4] };
        p.pintar(&mut l, &[im(png), im(vec![1, 2, 3])], 2., 40., 0.);
        assert!(px[45 + 500] != 0xFFFFFF);
    }
}

#[cfg(test)]
mod pruebas_girar {
    #[test]
    fn girar_cambia_ancho_y_alto() {
        let im = image::RgbImage::from_fn(30, 10, |x, _| image::Rgb([x as u8 * 8, 0, 0]));
        let mut b = vec![];
        image::DynamicImage::ImageRgb8(im).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        let (g, ext) = super::girar_imagen(&b, true).unwrap();
        assert_eq!((super::medidas_imagen(&g), ext), (Some((10, 30)), "png"));
        assert!(super::girar_imagen(b"nada", false).is_none());
    }
}
