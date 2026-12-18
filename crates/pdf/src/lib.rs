//! Writes already laid-out pages into a PDF with text that can be searched and copied.
mod opciones;
mod tipos;
pub use opciones::{Calidad, Imagenes, Marcador, Nota, Opciones};
use dibujo::{Figura, Orden, Patron, Pintura};
use maquetacion::Pagina;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::io::{Cursor, Write as _};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use tipos::Fuente;

/// Short number for the PDF.
fn n(x: f32) -> String {
    let mut s = String::new();
    cifra(&mut s, x);
    s
}
/// Writes the number with two decimals at most and no extra zeros, without going through
/// `format!`: it is what repeats most when exporting.
fn cifra(s: &mut String, x: f32) {
    if !x.is_finite() {
        s.push('0');
        return;
    }
    // An f32 times 100 fits exactly in an f64: it rounds the same as `{:.2}`, ties to even.
    let c = (x.clamp(-1e6, 1e6) as f64 * 100.).round_ties_even() as i64;
    if c < 0 {
        s.push('-');
    }
    let (e, d) = (c.unsigned_abs() / 100, c.unsigned_abs() % 100);
    let mut b = [0u8; 24];
    let mut i = b.len();
    if d != 0 {
        let (d1, d2) = (d / 10, d % 10);
        if d2 != 0 {
            i -= 1;
            b[i] = b'0' + d2 as u8;
        }
        i -= 2;
        b[i] = b'.';
        b[i + 1] = b'0' + d1 as u8;
    }
    let mut e = e;
    loop {
        i -= 1;
        b[i] = b'0' + (e % 10) as u8;
        e /= 10;
        if e == 0 {
            break;
        }
    }
    // Only digits, point and sign: it is always UTF-8.
    s.push_str(std::str::from_utf8(&b[i..]).unwrap_or("0"));
}
/// Several numbers, each followed by a space.
fn cifras(s: &mut String, v: &[f32]) {
    for x in v {
        cifra(s, *x);
        s.push(' ');
    }
}
fn comprimido(b: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    // It cannot fail in memory.
    let _ = z.write_all(b);
    z.finish().unwrap_or_default()
}

pub struct Escritor {
    o: Vec<u8>,
    /// Where each object starts. Zero if it is only reserved.
    sitios: Vec<usize>,
}
impl Escritor {
    fn reservar(&mut self) -> usize {
        self.sitios.push(0);
        self.sitios.len()
    }
    fn poner(&mut self, id: usize, s: &str) {
        self.sitios[id - 1] = self.o.len();
        let _ = write!(self.o, "{id} 0 obj\n{s}\nendobj\n");
    }
    fn objeto(&mut self, s: &str) -> usize {
        let id = self.reservar();
        self.poner(id, s);
        id
    }
    fn flujo_hecho(&mut self, dic: &str, b: &[u8]) -> usize {
        let id = self.reservar();
        self.sitios[id - 1] = self.o.len();
        let _ = write!(self.o, "{id} 0 obj\n<<{dic}/Length {}>>\nstream\n", b.len());
        self.o.extend_from_slice(b);
        self.o.extend_from_slice(b"\nendstream\nendobj\n");
        id
    }
    fn flujo(&mut self, dic: &str, b: &[u8]) -> usize {
        self.flujo_hecho(&format!("{dic}/Filter/FlateDecode"), &comprimido(b))
    }
    /// With `calidad`, colour goes as JPEG; transparency is always lossless.
    fn imagen_rgba(&mut self, w: u32, h: u32, d: &[u8], calidad: Option<u8>) -> usize {
        let opaca = d.chunks_exact(4).all(|p| p[3] == 255);
        let mut dic = format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8");
        if !opaca {
            let a: Vec<u8> = d.chunks_exact(4).map(|p| p[3]).collect();
            let m = self.flujo(&format!("{dic}/ColorSpace/DeviceGray"), &a);
            let _ = write!(dic, "/SMask {m} 0 R");
        }
        let c: Vec<u8> = d.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        if let Some(q) = calidad {
            let mut j = vec![];
            let e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, q.clamp(1, 100));
            if image::ImageEncoder::write_image(e, &c, w, h, image::ExtendedColorType::Rgb8).is_ok() {
                return self.flujo_hecho(&format!("{dic}/ColorSpace/DeviceRGB/Filter/DCTDecode"), &j);
            }
        }
        self.flujo(&format!("{dic}/ColorSpace/DeviceRGB"), &c)
    }
}

type ClaveImagen = (usize, [u32; 4], u32, u32);
struct Estado<'a> {
    w: Escritor,
    op: &'a Opciones,
    /// Object and height of each page, reserved in advance for internal links.
    paginas: Vec<(usize, f32)>,
    fuentes: Vec<Fuente>,
    por_clave: HashMap<u64, usize>,
    imagenes: HashMap<ClaveImagen, Option<(usize, bool)>>,
}

fn rgb(c: u32) -> String {
    let mut s = String::new();
    rgb_en(&mut s, c);
    s
}
/// The three components from 0 to 1, from a table: there are only 256 possible values.
fn rgb_en(s: &mut String, c: u32) {
    static TABLA: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let t = TABLA.get_or_init(|| (0..256).map(|x| format!("{:.3}", x as f32 / 255.).replace(".000", "")).collect());
    for (i, x) in [c >> 16, c >> 8, c].into_iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(&t[(x & 255) as usize]);
    }
}
/// Text for the info dictionary.
fn cadena(s: &str) -> String {
    let h: String = s.encode_utf16().map(|u| format!("{u:04X}")).collect();
    format!("<FEFF{h}>")
}

/// `None` if cancelled.
pub fn crear(pags: &[Pagina], titulo: &str, cancelar: &AtomicBool) -> Option<Vec<u8>> {
    crear_con(pags, &Opciones::con_titulo(titulo), cancelar)
}

/// Like `crear`, with bookmarks, metadata and whatever else is chosen.
pub fn crear_con(pags: &[Pagina], op: &Opciones, cancelar: &AtomicBool) -> Option<Vec<u8>> {
    let w = Escritor { o: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(), sitios: vec![] };
    let mut e = Estado { w, op, paginas: vec![], fuentes: vec![], por_clave: HashMap::new(), imagenes: HashMap::new() };
    let catalogo = e.w.reservar();
    let raiz = e.w.reservar();
    e.paginas = pags.iter().map(|p| (e.w.reservar(), p.alto)).collect();
    for (i, p) in pags.iter().enumerate() {
        if cancelar.load(Relaxed) {
            return None;
        }
        e.pagina(p, i, raiz);
    }
    let Estado { mut w, mut fuentes, paginas, .. } = e;
    fuentes.iter_mut().for_each(|f| f.escribir(&mut w));
    let lista: String = paginas.iter().map(|h| format!("{} 0 R ", h.0)).collect();
    w.poner(raiz, &format!("<</Type/Pages/Count {}/Kids[{lista}]>>", paginas.len()));
    let indice = match opciones::esquema(&mut w, &op.marcadores, &paginas) {
        Some(i) => format!("/Outlines {i} 0 R/PageMode/UseOutlines"),
        None => String::new(),
    };
    w.poner(catalogo, &format!("<</Type/Catalog/Pages {raiz} 0 R{indice}/Lang(es-ES)/ViewerPreferences<</DisplayDocTitle true>>>>"));
    let info = w.objeto(&opciones::info(op));
    let fin = w.o.len();
    let _ = write!(w.o, "xref\n0 {}\n0000000000 65535 f \n", w.sitios.len() + 1);
    for s in &w.sitios {
        let _ = write!(w.o, "{s:010} 00000 n \n");
    }
    let _ = write!(w.o, "trailer\n<</Size {}/Root {catalogo} 0 R/Info {info} 0 R>>\nstartxref\n{fin}\n%%EOF\n", w.sitios.len() + 1);
    Some(w.o)
}

impl Estado<'_> {
    fn pagina(&mut self, p: &Pagina, num: usize, raiz: usize) {
        let h = p.alto;
        let mut s = String::new();
        // Current fill and stroke colours, and the ones outside each clip.
        let mut col: (Option<u32>, Option<u32>) = (None, None);
        let mut pila = vec![];
        let (mut letras, mut velos, mut dibujos): (BTreeMap<String, usize>, BTreeMap<u32, f32>, BTreeMap<usize, ()>) = Default::default();
        let mut sombras: Vec<usize> = vec![];
        fn relleno(s: &mut String, col: &mut (Option<u32>, Option<u32>), c: u32) {
            if col.0 != Some(c) {
                rgb_en(s, c);
                s.push_str(" rg\n");
                col.0 = Some(c);
            }
        }
        fn trazo(s: &mut String, col: &mut (Option<u32>, Option<u32>), c: u32) {
            if col.1 != Some(c) {
                rgb_en(s, c);
                s.push_str(" RG\n");
                col.1 = Some(c);
            }
        }
        for o in &p.ordenes {
            match o {
                Orden::Rect { x, y, w, h: a, color } => {
                    relleno(&mut s, &mut col, *color);
                    cifras(&mut s, &[*x, h - y - a, *w, *a]);
                    s.push_str("re f\n");
                }
                Orden::Velo { x, y, w, h: a, color, alfa } => {
                    let k = (alfa.clamp(0., 1.) * 100.).round() as u32;
                    velos.insert(k, k as f32 / 100.);
                    let _ = write!(s, "q /V{k} gs ");
                    rgb_en(&mut s, *color);
                    s.push_str(" rg ");
                    cifras(&mut s, &[*x, h - y - a, *w, *a]);
                    s.push_str("re f Q\n");
                }
                Orden::Linea { x0, y0, x1, y1, grosor, color, patron } => {
                    trazo(&mut s, &mut col, *color);
                    let g = grosor.max(0.25);
                    let raya = match patron {
                        Patron::Continuo => None,
                        Patron::Puntos => Some(g.max(1.)),
                        Patron::Rayas => Some(g * 3.),
                    };
                    if let Some(r) = raya {
                        s.push('[');
                        cifra(&mut s, r);
                        s.push_str("] 0 d ");
                    }
                    cifra(&mut s, g);
                    s.push_str(" w ");
                    cifras(&mut s, &[*x0, h - y0]);
                    s.push_str("m ");
                    cifras(&mut s, &[*x1, h - y1]);
                    s.push_str("l S\n");
                    if raya.is_some() {
                        s += "[] 0 d\n";
                    }
                }
                Orden::Poligono { puntos, color } if puntos.len() > 2 => {
                    relleno(&mut s, &mut col, *color);
                    for (i, q) in puntos.iter().enumerate() {
                        cifras(&mut s, &[q.0, h - q.1]);
                        s.push_str(if i == 0 { "m " } else { "l " });
                    }
                    s += "h f\n";
                }
                Orden::Poligono { .. } => {}
                Orden::Texto { x, y, tam, color, forma, giro } => {
                    relleno(&mut s, &mut col, *color);
                    if forma.caras.iter().any(|c| c.negrita_falsa) {
                        trazo(&mut s, &mut col, *color);
                    }
                    self.texto(&mut s, &mut letras, (*x, h - y), *tam, forma, *giro);
                }
                Orden::Imagen { x, y, w, h: a, datos, recorte } if *w > 0. && *a > 0. => {
                    let r = recorte.map(|v| v.clamp(0., 0.99));
                    let Some((id, entera)) = self.imagen(datos, r, *w, *a) else {
                        let _ = writeln!(s, "q .91 .91 .91 rg {} {} {} {} re f Q", n(*x), n(h - y - a), n(*w), n(*a));
                        continue;
                    };
                    dibujos.insert(id, ());
                    let (mut q, mut recorta) = ([*x, h - y - a, *w, *a], String::new());
                    if entera && r != [0.; 4] {
                        // The image is embedded whole: it is scaled up and the excess is clipped.
                        recorta = format!("{} {} {} {} re W n ", n(q[0]), n(q[1]), n(q[2]), n(q[3]));
                        let (fw, fh) = (w / (1. - r[0] - r[2]).max(0.01), a / (1. - r[1] - r[3]).max(0.01));
                        q = [x - r[0] * fw, h - y - a - r[3] * fh, fw, fh];
                    }
                    let _ = writeln!(s, "q {recorta}{} 0 0 {} {} {} cm /I{id} Do Q", n(q[2]), n(q[3]), n(q[0]), n(q[1]));
                }
                Orden::Imagen { .. } => {}
                Orden::Figura(g) => self.figura(&mut s, g, h, &mut velos, &mut dibujos, &mut sombras),
                Orden::Recorte { x, y, w, h: a } => {
                    pila.push(col);
                    s.push_str("q ");
                    cifras(&mut s, &[*x, h - y - a, w.max(0.), a.max(0.)]);
                    s.push_str("re W n\n");
                }
                Orden::FinRecorte => {
                    if let Some(c) = pila.pop() {
                        col = c;
                        s += "Q\n";
                    }
                }
            }
        }
        pila.iter().for_each(|_| s += "Q\n");
        let contenido = self.w.flujo("", s.as_bytes());
        let mut enlaces = String::new();
        for l in p.enlaces.iter().filter(|_| self.op.enlaces) {
            let [x, y, w, a] = l.caja;
            let accion = if ooxml::enlace_seguro(&l.destino) {
                // The address only carries the characters it allows.
                let d: String = l.destino.bytes().map(|b| if b.is_ascii_graphic() && !b"()\\<>".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                format!("/A<</S/URI/URI({d})>>")
            } else {
                match self.op.destinos.get(&*l.destino).and_then(|d| opciones::destino(&self.paginas, d.0, d.1)) {
                    Some(d) => format!("/Dest{d}"),
                    None => continue,
                }
            };
            let _ = write!(enlaces, "<</Type/Annot/Subtype/Link/Border[0 0 0]/Rect[{} {} {} {}]{accion}>>", n(x), n(h - y - a), n(x + w), n(h - y));
        }
        for c in self.op.notas.iter().filter(|c| c.pagina == num).take(500) {
            enlaces += &opciones::nota(c.caja, &c.texto, h);
        }
        let f: String = letras.iter().map(|(k, v)| format!("/{k} {v} 0 R")).collect();
        let g: String = velos.iter().map(|(k, v)| format!("/V{k}<</ca {}>>", n(*v))).collect();
        let sh: String = sombras.iter().map(|i| format!("/S{i} {i} 0 R")).collect();
        let i: String = dibujos.keys().map(|i| format!("/I{i} {i} 0 R")).collect();
        self.w.poner(self.paginas[num].0, &format!(
            "<</Type/Page/Parent {raiz} 0 R/MediaBox[0 0 {} {}]/Contents {contenido} 0 R/Resources<</Font<<{f}>>/ExtGState<<{g}>>/XObject<<{i}>>/Shading<<{sh}>>>>/Annots[{enlaces}]>>",
            n(p.ancho), n(h)
        ));
    }
    #[allow(clippy::too_many_arguments)]
    fn figura(&mut self, s: &mut String, g: &Figura, h: f32, velos: &mut BTreeMap<u32, f32>, dibujos: &mut BTreeMap<usize, ()>, sombras: &mut Vec<usize>) {
        let camino = |s: &mut String| {
            for (v, cierra) in &g.contornos {
                for (i, q) in v.iter().enumerate() {
                    cifras(s, &[q.0, h - q.1]);
                    s.push_str(if i == 0 { "m " } else { "l " });
                }
                if *cierra {
                    s.push_str("h ");
                }
            }
        };
        let mut velo = |s: &mut String, a: f32| {
            let k = (a.clamp(0., 1.) * 100.).round() as u32;
            if k < 100 {
                velos.insert(k, k as f32 / 100.);
                let _ = write!(s, "/V{k} gs ");
            }
        };
        if g.contornos.iter().all(|c| c.0.len() < 2) {
            return;
        }
        match &g.relleno {
            None => {}
            Some(Pintura::Liso(c, a)) => {
                s.push_str("q ");
                velo(s, *a);
                let _ = write!(s, "{} rg ", rgb(*c));
                camino(s);
                s.push_str("f* Q\n");
            }
            Some(p @ (Pintura::Lineal { paradas, .. } | Pintura::Radial { paradas, .. })) if !paradas.is_empty() => {
                s.push_str("q ");
                camino(s);
                s.push_str("W* n ");
                // If the opacity changes, one band with its own opacity per slice.
                let igual = paradas.iter().all(|q| q.2 == paradas[0].2);
                let bandas = if igual { 1 } else { 32 };
                for i in 0..bandas {
                    let (t0, t1) = (i as f32 / bandas as f32, (i + 1) as f32 / bandas as f32);
                    let v: Vec<_> = if igual { paradas.clone() } else { [(0., t0), (1., t1)].map(|(k, t)| { let (c, a) = dibujo::figura::en_parada(paradas, t); (k, c, a) }).to_vec() };
                    let funcion = self.funcion(&v);
                    let (tipo, sitio) = match p {
                        Pintura::Lineal { a, b, .. } => {
                            let e = |t: f32| format!("{} {}", n(a.0 + (b.0 - a.0) * t), n(h - a.1 - (b.1 - a.1) * t));
                            (2, format!("{} {}", e(t0), e(t1)))
                        }
                        Pintura::Radial { centro, radio, .. } => {
                            let c = format!("{} {}", n(centro.0), n(h - centro.1));
                            (3, format!("{c} {} {c} {}", n(radio * t0), n(radio * t1)))
                        }
                        _ => continue,
                    };
                    let o = self.w.objeto(&format!("<</ShadingType {tipo}/ColorSpace/DeviceRGB/Coords[{sitio}]/Function {funcion}/Extend[{} {}]>>", i == 0 && tipo == 2 || igual, i + 1 == bandas));
                    sombras.push(o);
                    s.push_str("q ");
                    velo(s, (v[0].2 + v[v.len() - 1].2) / 2.);
                    let _ = write!(s, "/S{o} sh Q ");
                }
                s.push_str("Q\n");
            }
            Some(Pintura::Imagen { datos, recorte, m, alfa }) => {
                let (w, a) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
                let r = recorte.map(|v| v.clamp(0., 0.99));
                if let Some((id, entera)) = self.imagen(datos, r, w, a) {
                    dibujos.insert(id, ());
                    // With a crop, the unit square is only part of the whole image.
                    let (kx, ky) = if entera { (1. / (1. - r[0] - r[2]).max(0.01), 1. / (1. - r[1] - r[3]).max(0.01)) } else { (1., 1.) };
                    let (ox, oy) = if entera { (-r[0] * kx, -r[1] * ky) } else { (0., 0.) };
                    let e = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], h - (m[1] * u + m[3] * v + m[5]));
                    let (o, x, y) = (e(ox, oy + ky), e(ox + kx, oy + ky), e(ox, oy));
                    s.push_str("q ");
                    velo(s, *alfa);
                    camino(s);
                    let _ = writeln!(s, "W* n {} {} {} {} {} {} cm /I{id} Do Q", n(x.0 - o.0), n(x.1 - o.1), n(y.0 - o.0), n(y.1 - o.1), n(o.0), n(o.1));
                }
            }
            Some(_) => {}
        }
        if let Some(t) = &g.trazo {
            s.push_str("q ");
            velo(s, t.alfa);
            let g2 = t.grosor.max(0.25);
            let raya = match t.patron {
                Patron::Continuo => String::new(),
                Patron::Puntos => format!("[{}] 0 d ", n(g2)),
                Patron::Rayas => format!("[{} {}] 0 d ", n(g2 * 4.), n(g2 * 3.)),
            };
            let _ = write!(s, "{} RG {} w {raya}", rgb(t.color), n(g2));
            camino(s);
            s.push_str("S Q\n");
        }
    }
    /// Colour function of a gradient.
    fn funcion(&mut self, v: &[dibujo::figura::Parada]) -> String {
        let una = |a: u32, b: u32| format!("<</FunctionType 2/Domain[0 1]/N 1/C0[{}]/C1[{}]>>", rgb(a), rgb(b));
        if v.len() < 2 {
            return una(v[0].1, v[0].1);
        }
        let mut v = v.to_vec();
        if v[0].0 > 0. {
            v.insert(0, (0., v[0].1, v[0].2));
        }
        let u = v[v.len() - 1];
        if u.0 < 1. {
            v.push((1., u.1, u.2));
        }
        // The bounds must increase.
        for i in 1..v.len() {
            v[i].0 = v[i].0.max(v[i - 1].0 + 0.01);
        }
        let f = v[v.len() - 1].0;
        v.iter_mut().for_each(|p| p.0 /= f);
        let trozos: String = v.windows(2).map(|p| una(p[0].1, p[1].1)).collect();
        let lim: String = v[1..v.len() - 1].iter().map(|p| format!("{:.4} ", p.0)).collect();
        format!("<</FunctionType 3/Domain[0 1]/Functions[{trozos}]/Bounds[{lim}]/Encode[{}]>>", "0 1 ".repeat(v.len() - 1))
    }
    fn texto(&mut self, s: &mut String, letras: &mut BTreeMap<String, usize>, (x, y): (f32, f32), tam: f32, forma: &dibujo::Forma, giro: f32) {
        if tam <= 0. || forma.glifos.is_empty() {
            return;
        }
        let (sn, cs) = giro.to_radians().sin_cos();
        s.push_str("BT ");
        // Font, group, height and expected advance of the open run.
        let mut abierta: Option<(usize, usize, f32, f32)> = None;
        // Start byte of each glyph, sorted, to find the next one without walking them all.
        let mut inicios: Vec<u32> = forma.glifos.iter().map(|g| g.byte).collect();
        inicios.sort_unstable();
        // Font of the previous glyph: almost always the same one.
        let mut ultima = (u64::MAX, 0);
        for (i, g) in forma.glifos.iter().enumerate() {
            let cara = &forma.caras[g.cara as usize];
            let k = if ultima.0 == cara.clave {
                ultima.1
            } else {
                let k = *self.por_clave.entry(cara.clave).or_insert_with(|| {
                    self.fuentes.push(Fuente::nueva(cara, &mut self.w));
                    self.fuentes.len() - 1
                });
                ultima = (cara.clave, k);
                k
            };
            // What it spans up to the next glyph of another character.
            let a = g.byte as usize;
            let repetido = i > 0 && forma.glifos[i - 1].byte == g.byte;
            let b = inicios.get(inicios.partition_point(|o| *o <= g.byte)).map_or(forma.texto.len(), |o| *o as usize);
            let t = if repetido { "" } else { forma.texto.get(a..b).unwrap_or("") };
            let fu = &mut self.fuentes[k];
            let (grupo, codigo) = fu.usar(g.id, t, &mut self.w);
            let ancho = fu.ancho(g.id);
            match &mut abierta {
                Some((f, q, alto, fin)) if (*f, *q) == (k, grupo) && *alto == g.y => {
                    let d = ((*fin - g.x) * 1000.).round();
                    if d != 0. {
                        s.push('>');
                        cifra(s, d);
                        s.push('<');
                    }
                    s.push_str(codigo.como_str());
                    *fin = g.x + ancho - if d == 0. { g.x - *fin } else { 0. };
                }
                _ => {
                    if abierta.is_some() {
                        s.push_str(">]TJ ");
                    }
                    let ini = s.len();
                    let _ = write!(s, "/F{k}x{grupo}");
                    if !letras.contains_key(&s[ini + 1..]) {
                        letras.insert(s[ini + 1..].to_string(), fu.objetos[grupo]);
                    }
                    let c = fu.cara();
                    let inclina = if c.cursiva_falsa { 12f32.to_radians().tan() } else { 0. };
                    let (px, py) = (x + (g.x * cs - g.y * sn) * tam, y + (g.x * sn + g.y * cs) * tam);
                    s.push(' ');
                    cifra(s, tam);
                    s.push_str(" Tf ");
                    if c.negrita_falsa && !fu.dibujada() {
                        s.push_str("2 Tr ");
                        cifra(s, tam / 25.);
                        s.push_str(" w ");
                    } else {
                        s.push_str("0 Tr ");
                    }
                    for v in [cs, sn, cs * inclina - sn, sn * inclina + cs] {
                        if giro == 0. {
                            cifra(s, v);
                        } else {
                            let _ = write!(s, "{v:.5}");
                        }
                        s.push(' ');
                    }
                    cifras(s, &[px, py]);
                    s.push_str("Tm [<");
                    s.push_str(codigo.como_str());
                    abierta = Some((k, grupo, g.y, g.x + ancho));
                }
            }
        }
        s.push_str(">]TJ ET\n");
    }
    /// Object of the image, and whether it is embedded whole.
    fn imagen(&mut self, d: &Arc<Vec<u8>>, r: [f32; 4], w: f32, h: f32) -> Option<(usize, bool)> {
        let jpeg = d.starts_with(&[0xFF, 0xD8]);
        let ppp = self.op.imagenes.ppp.clamp(36, 1200) as f32;
        let (pw, ph) = ((w / 72. * ppp).clamp(1., 6000.) as u32, (h / 72. * ppp).clamp(1., 6000.) as u32);
        let tal_cual = jpeg && self.op.imagenes.calidad == Calidad::SinPerdidas;
        let k = if tal_cual { (Arc::as_ptr(d) as usize, [0; 4], 0, 0) } else { (Arc::as_ptr(d) as usize, r.map(f32::to_bits), pw, ph) };
        if let Some(i) = self.imagenes.get(&k) {
            return *i;
        }
        // A JPEG that is not oversized is not recompressed: it would lose quality for nothing.
        let cabe = || dibujo::lienzo::medidas_imagen(d).is_some_and(|(iw, ih)| iw as f32 * (1. - r[0] - r[2]) <= pw as f32 * 1.1 && ih as f32 * (1. - r[1] - r[3]) <= ph as f32 * 1.1);
        let directo = tal_cual || jpeg && cabe();
        let i = self.imagen_nueva(d, r, pw, ph, directo);
        self.imagenes.insert(k, i);
        i
    }
    fn imagen_nueva(&mut self, d: &[u8], r: [f32; 4], pw: u32, ph: u32, directo: bool) -> Option<(usize, bool)> {
        use image::{DynamicImage, ExtendedColorType as C, ImageDecoder};
        let (iw, ih) = dibujo::lienzo::medidas_imagen(d)?;
        if iw == 0 || ih == 0 || iw as u64 * ih as u64 > 100_000_000 {
            return None;
        }
        let lector = || image::ImageReader::new(Cursor::new(d)).with_guessed_format().ok();
        if directo {
            let dec = lector()?.into_decoder().ok()?;
            let espacio = match dec.original_color_type() {
                // A print JPEG (CMYK) is shown as RGB, but it is not RGB inside.
                _ if !matches!(componentes_jpeg(d), Some(1 | 3)) => None,
                C::Rgb8 => Some("DeviceRGB"),
                C::L8 => Some("DeviceGray"),
                _ => None,
            };
            if let Some(e) = espacio {
                return Some((self.w.flujo_hecho(&format!("/Type/XObject/Subtype/Image/Width {iw}/Height {ih}/BitsPerComponent 8/ColorSpace/{e}/Filter/DCTDecode"), d), true));
            }
        }
        let mut l = lector()?;
        let mut lim = image::Limits::default();
        lim.max_alloc = Some(512 << 20);
        l.limits(lim);
        let im = l.decode().ok()?;
        let calidad = match self.op.imagenes.calidad {
            Calidad::Jpeg(q) => Some(q),
            Calidad::SinPerdidas => None,
        };
        if directo {
            let p = im.into_rgba8();
            return Some((self.w.imagen_rgba(iw, ih, &p, calidad), true));
        }
        let c = |v: f32, n: u32| (v * n as f32) as u32;
        let (x, y) = (c(r[0], iw), c(r[1], ih));
        let (cw, ch) = ((iw - x).saturating_sub(c(r[2], iw)).max(1), (ih - y).saturating_sub(c(r[3], ih)).max(1));
        let mut im: DynamicImage = if (x, y, cw, ch) == (0, 0, iw, ih) { im } else { im.crop_imm(x, y, cw, ch) };
        if cw > pw && ch > ph {
            im = im.thumbnail_exact(pw, ph);
        }
        let p = im.into_rgba8();
        Some((self.w.imagen_rgba(p.width(), p.height(), &p, calidad), false))
    }
}

/// Colour channels of a JPEG, according to its header.
fn componentes_jpeg(d: &[u8]) -> Option<u8> {
    let mut i = 2;
    loop {
        while *d.get(i)? != 0xFF {
            i += 1;
        }
        let m = *d.get(i + 1)?;
        if m == 0xFF || m == 0 || m == 1 || (0xD0..=0xD8).contains(&m) {
            i += if m == 0xFF { 1 } else { 2 };
            continue;
        }
        if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
            return d.get(i + 9).copied();
        }
        i += 2 + u16::from_be_bytes([*d.get(i + 2)?, *d.get(i + 3)?]) as usize;
    }
}

#[cfg(test)]
mod pruebas_opciones;
#[cfg(test)]
mod pruebas {
    #[test]
    fn canales_de_jpeg() {
        let j = |m: u8, n: u8| [&[0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2, 0xFF, m, 0, 11, 8, 0, 1, 0, 1, n][..]].concat();
        assert_eq!([j(0xC0, 4), j(0xC2, 3), j(0xC4, 1)].map(|d| componentes_jpeg(&d)), [Some(4), Some(3), None]);
        assert_eq!(componentes_jpeg(b"\xFF\xD8\xFF"), None);
    }
    use super::*;
    #[test]
    fn numeros() {
        assert_eq!([n(1.), n(-0.001), n(2.5), n(f32::NAN), n(100.)], ["1", "0", "2.5", "0", "100"]);
        // The same as with `format!`, which is how it used to be done: ties, signs, limits and random values.
        let antes = |x: f32| {
            if !x.is_finite() {
                return "0".to_string();
            }
            let s = format!("{:.2}", x.clamp(-1e6, 1e6));
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" || s.is_empty() { "0".into() } else { s.to_string() }
        };
        let mut v: Vec<f32> = (-5000..5000).map(|i| i as f32 / 1000.).collect();
        v.extend((-4000..4000).map(|i| i as f32 / 800.));
        v.extend([0.125, -0.125, 0.375, 0.005, -0.005, 1e6, -1e6, 2e7, -2e7, 999999.99, 0.0049, -0.0049, f32::MIN_POSITIVE, f32::INFINITY]);
        let mut a = 0x12345678u32;
        for _ in 0..200_000 {
            a ^= a << 13;
            a ^= a >> 17;
            a ^= a << 5;
            v.push(f32::from_bits(a));
            v.push((a % 2_000_000_000) as f32 / 1000. - 1e6);
        }
        for x in v {
            assert_eq!(n(x), antes(x), "{x:e}");
        }
        for c in [0, 0xFFFFFF, 0x123456, 0x808080, 0x010203] {
            let antes = [c >> 16, c >> 8, c].map(|x| format!("{:.3}", (x & 255) as f32 / 255.)).join(" ").replace(".000", "");
            assert_eq!(rgb(c), antes);
        }
    }
    #[test]
    fn estructura_valida() {
        let mut f = dibujo::Fuentes::default();
        let mut p = Pagina { ancho: 200., alto: 100., ..Default::default() };
        for (i, (c, t)) in [("Carlito", "Hola ñ fi"), ("Liberation Serif", "Otra 😀 €")].iter().enumerate() {
            let c = f.buscar(c, i == 1, i == 1);
            p.ordenes.push(Orden::Texto { x: 10., y: 20. + 30. * i as f32, tam: 12., color: 0xFF, forma: f.formar(&c, t), giro: 30. * i as f32 });
        }
        p.ordenes.push(Orden::Recorte { x: 0., y: 0., w: 5., h: 5. });
        p.ordenes.push(Orden::Velo { x: 0., y: 0., w: 9., h: 9., color: 1, alfa: 0.5 });
        let mut png = vec![];
        image::RgbaImage::from_pixel(3, 3, image::Rgba([1, 2, 3, 128])).write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        p.ordenes.push(Orden::Imagen { x: 0., y: 0., w: 9., h: 9., datos: Arc::new(png), recorte: [0., 0.5, 0., 0.] });
        let b = crear(&[p.clone(), p], "Título", &AtomicBool::new(false)).unwrap();
        // Each object is where the index says.
        let t = String::from_utf8_lossy(&b).into_owned();
        let x: usize = t.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        let tabla = std::str::from_utf8(&b[x..]).unwrap();
        for (i, l) in tabla.lines().skip(3).take_while(|l| l.ends_with("n ")).enumerate() {
            let s: usize = l[..10].parse().unwrap();
            assert!(b[s..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objeto {}", i + 1);
        }
        assert!(crear(&[], "", &AtomicBool::new(true)).is_some());
    }
}
