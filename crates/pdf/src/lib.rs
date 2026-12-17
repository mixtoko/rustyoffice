//! Escribe páginas ya compuestas en un PDF con texto que se puede buscar y copiar.
mod tipos;
use dibujo::{Orden, Patron};
use maquetacion::Pagina;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::io::{Cursor, Write as _};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use tipos::Fuente;

/// Número corto para el PDF.
fn n(x: f32) -> String {
    if !x.is_finite() {
        return "0".into();
    }
    let s = format!("{:.2}", x.clamp(-1e6, 1e6));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.into() }
}
fn comprimido(b: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    // En memoria no puede fallar.
    let _ = z.write_all(b);
    z.finish().unwrap_or_default()
}

pub struct Escritor {
    o: Vec<u8>,
    /// Dónde empieza cada objeto. Cero si solo está reservado.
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
    fn imagen_rgba(&mut self, w: u32, h: u32, d: &[u8]) -> usize {
        let opaca = d.chunks_exact(4).all(|p| p[3] == 255);
        let mut dic = format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8");
        if !opaca {
            let a: Vec<u8> = d.chunks_exact(4).map(|p| p[3]).collect();
            let m = self.flujo(&format!("{dic}/ColorSpace/DeviceGray"), &a);
            let _ = write!(dic, "/SMask {m} 0 R");
        }
        let c: Vec<u8> = d.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        self.flujo(&format!("{dic}/ColorSpace/DeviceRGB"), &c)
    }
}

type ClaveImagen = (usize, [u32; 4], u32, u32);
struct Estado {
    w: Escritor,
    fuentes: Vec<Fuente>,
    por_clave: HashMap<u64, usize>,
    imagenes: HashMap<ClaveImagen, Option<(usize, bool)>>,
}

/// Texto para el diccionario de información.
fn cadena(s: &str) -> String {
    let h: String = s.encode_utf16().map(|u| format!("{u:04X}")).collect();
    format!("<FEFF{h}>")
}

/// `None` si se cancela.
pub fn crear(pags: &[Pagina], titulo: &str, cancelar: &AtomicBool) -> Option<Vec<u8>> {
    let mut e = Estado { w: Escritor { o: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(), sitios: vec![] }, fuentes: vec![], por_clave: HashMap::new(), imagenes: HashMap::new() };
    let catalogo = e.w.reservar();
    let raiz = e.w.reservar();
    let mut hijas = vec![];
    for p in pags {
        if cancelar.load(Relaxed) {
            return None;
        }
        hijas.push(e.pagina(p, raiz));
    }
    let Estado { mut w, mut fuentes, .. } = e;
    fuentes.iter_mut().for_each(|f| f.escribir(&mut w));
    let lista: String = hijas.iter().map(|h| format!("{h} 0 R ")).collect();
    w.poner(raiz, &format!("<</Type/Pages/Count {}/Kids[{lista}]>>", hijas.len()));
    w.poner(catalogo, &format!("<</Type/Catalog/Pages {raiz} 0 R/Lang(es-ES)/ViewerPreferences<</DisplayDocTitle true>>>>"));
    let info = w.objeto(&format!("<</Title {}/Producer(Oficina)>>", cadena(titulo)));
    let fin = w.o.len();
    let _ = write!(w.o, "xref\n0 {}\n0000000000 65535 f \n", w.sitios.len() + 1);
    for s in &w.sitios {
        let _ = write!(w.o, "{s:010} 00000 n \n");
    }
    let _ = write!(w.o, "trailer\n<</Size {}/Root {catalogo} 0 R/Info {info} 0 R>>\nstartxref\n{fin}\n%%EOF\n", w.sitios.len() + 1);
    Some(w.o)
}

impl Estado {
    fn pagina(&mut self, p: &Pagina, raiz: usize) -> usize {
        let h = p.alto;
        let mut s = String::new();
        // Color de relleno y de trazo en curso, y los de fuera de cada recorte.
        let mut col: (Option<u32>, Option<u32>) = (None, None);
        let mut pila = vec![];
        let (mut letras, mut velos, mut dibujos): (BTreeMap<String, usize>, BTreeMap<u32, f32>, BTreeMap<usize, ()>) = Default::default();
        let rgb = |c: u32| [c >> 16, c >> 8, c].map(|x| n(((x & 255) as f32 / 255. * 1000.).round() / 1000.)).join(" ");
        fn relleno(s: &mut String, col: &mut (Option<u32>, Option<u32>), c: u32, v: String) {
            if col.0 != Some(c) {
                let _ = writeln!(s, "{v} rg");
                col.0 = Some(c);
            }
        }
        fn trazo(s: &mut String, col: &mut (Option<u32>, Option<u32>), c: u32, v: String) {
            if col.1 != Some(c) {
                let _ = writeln!(s, "{v} RG");
                col.1 = Some(c);
            }
        }
        for o in &p.ordenes {
            match o {
                Orden::Rect { x, y, w, h: a, color } => {
                    relleno(&mut s, &mut col, *color, rgb(*color));
                    let _ = writeln!(s, "{} {} {} {} re f", n(*x), n(h - y - a), n(*w), n(*a));
                }
                Orden::Velo { x, y, w, h: a, color, alfa } => {
                    let k = (alfa.clamp(0., 1.) * 100.).round() as u32;
                    velos.insert(k, k as f32 / 100.);
                    let _ = writeln!(s, "q /V{k} gs {} rg {} {} {} {} re f Q", rgb(*color), n(*x), n(h - y - a), n(*w), n(*a));
                }
                Orden::Linea { x0, y0, x1, y1, grosor, color, patron } => {
                    trazo(&mut s, &mut col, *color, rgb(*color));
                    let g = grosor.max(0.25);
                    let raya = match patron {
                        Patron::Continuo => None,
                        Patron::Puntos => Some(g.max(1.)),
                        Patron::Rayas => Some(g * 3.),
                    };
                    if let Some(r) = raya {
                        let _ = write!(s, "[{}] 0 d ", n(r));
                    }
                    let _ = writeln!(s, "{} w {} {} m {} {} l S", n(g), n(*x0), n(h - y0), n(*x1), n(h - y1));
                    if raya.is_some() {
                        s += "[] 0 d\n";
                    }
                }
                Orden::Poligono { puntos, color } if puntos.len() > 2 => {
                    relleno(&mut s, &mut col, *color, rgb(*color));
                    for (i, q) in puntos.iter().enumerate() {
                        let _ = write!(s, "{} {} {} ", n(q.0), n(h - q.1), if i == 0 { "m" } else { "l" });
                    }
                    s += "h f\n";
                }
                Orden::Poligono { .. } => {}
                Orden::Texto { x, y, tam, color, forma, giro } => {
                    relleno(&mut s, &mut col, *color, rgb(*color));
                    if forma.caras.iter().any(|c| c.negrita_falsa) {
                        trazo(&mut s, &mut col, *color, rgb(*color));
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
                        // La imagen va completa: se agranda y se tapa lo que sobra.
                        recorta = format!("{} {} {} {} re W n ", n(q[0]), n(q[1]), n(q[2]), n(q[3]));
                        let (fw, fh) = (w / (1. - r[0] - r[2]).max(0.01), a / (1. - r[1] - r[3]).max(0.01));
                        q = [x - r[0] * fw, h - y - a - r[3] * fh, fw, fh];
                    }
                    let _ = writeln!(s, "q {recorta}{} 0 0 {} {} {} cm /I{id} Do Q", n(q[2]), n(q[3]), n(q[0]), n(q[1]));
                }
                Orden::Imagen { .. } => {}
                Orden::Recorte { x, y, w, h: a } => {
                    pila.push(col);
                    let _ = writeln!(s, "q {} {} {} {} re W n", n(*x), n(h - y - a), n(w.max(0.)), n(a.max(0.)));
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
        for l in p.enlaces.iter().filter(|l| ooxml::enlace_seguro(&l.destino)) {
            let [x, y, w, a] = l.caja;
            // La dirección solo lleva los caracteres que admite.
            let d: String = l.destino.bytes().map(|b| if b.is_ascii_graphic() && !b"()\\<>".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
            let _ = write!(enlaces, "<</Type/Annot/Subtype/Link/Border[0 0 0]/Rect[{} {} {} {}]/A<</S/URI/URI({d})>>>>", n(x), n(h - y - a), n(x + w), n(h - y));
        }
        let f: String = letras.iter().map(|(k, v)| format!("/{k} {v} 0 R")).collect();
        let g: String = velos.iter().map(|(k, v)| format!("/V{k}<</ca {}>>", n(*v))).collect();
        let i: String = dibujos.keys().map(|i| format!("/I{i} {i} 0 R")).collect();
        self.w.objeto(&format!(
            "<</Type/Page/Parent {raiz} 0 R/MediaBox[0 0 {} {}]/Contents {contenido} 0 R/Resources<</Font<<{f}>>/ExtGState<<{g}>>/XObject<<{i}>>>>/Annots[{enlaces}]>>",
            n(p.ancho), n(h)
        ))
    }
    fn texto(&mut self, s: &mut String, letras: &mut BTreeMap<String, usize>, (x, y): (f32, f32), tam: f32, forma: &dibujo::Forma, giro: f32) {
        if tam <= 0. || forma.glifos.is_empty() {
            return;
        }
        let (sn, cs) = giro.to_radians().sin_cos();
        s.push_str("BT ");
        // Fuente, grupo, altura y avance esperado de la tirada abierta.
        let mut abierta: Option<(usize, usize, f32, f32)> = None;
        for (i, g) in forma.glifos.iter().enumerate() {
            let cara = &forma.caras[g.cara as usize];
            let k = *self.por_clave.entry(cara.clave).or_insert_with(|| {
                self.fuentes.push(Fuente::nueva(cara, &mut self.w));
                self.fuentes.len() - 1
            });
            // Lo que abarca hasta el siguiente glifo de otro carácter.
            let a = g.byte as usize;
            let repetido = i > 0 && forma.glifos[i - 1].byte == g.byte;
            let b = forma.glifos.iter().map(|o| o.byte as usize).filter(|o| *o > a).min().unwrap_or(forma.texto.len());
            let t = if repetido { "" } else { forma.texto.get(a..b).unwrap_or("") };
            let fu = &mut self.fuentes[k];
            let (grupo, codigo) = fu.usar(g.id, t, &mut self.w);
            let ancho = fu.ancho(g.id);
            match &mut abierta {
                Some((f, q, alto, fin)) if (*f, *q) == (k, grupo) && *alto == g.y => {
                    let d = ((*fin - g.x) * 1000.).round();
                    if d != 0. {
                        let _ = write!(s, ">{}<", n(d));
                    }
                    s.push_str(&codigo);
                    *fin = g.x + ancho - if d == 0. { g.x - *fin } else { 0. };
                }
                _ => {
                    if abierta.is_some() {
                        s.push_str(">]TJ ");
                    }
                    let nombre = format!("F{k}x{grupo}");
                    letras.insert(nombre.clone(), fu.objetos[grupo]);
                    let c = fu.cara();
                    let inclina = if c.cursiva_falsa { 12f32.to_radians().tan() } else { 0. };
                    let (px, py) = (x + (g.x * cs - g.y * sn) * tam, y + (g.x * sn + g.y * cs) * tam);
                    let m = |v: f32| if giro == 0. { n(v) } else { format!("{v:.5}") };
                    let gordo = if c.negrita_falsa && !fu.dibujada() { format!("2 Tr {} w", n(tam / 25.)) } else { "0 Tr".into() };
                    let _ = write!(s, "/{nombre} {} Tf {gordo} {} {} {} {} {} {} Tm [<{codigo}", n(tam), m(cs), m(sn), m(cs * inclina - sn), m(sn * inclina + cs), n(px), n(py));
                    abierta = Some((k, grupo, g.y, g.x + ancho));
                }
            }
        }
        s.push_str(">]TJ ET\n");
    }
    /// Objeto de la imagen, y si va entera.
    fn imagen(&mut self, d: &Arc<Vec<u8>>, r: [f32; 4], w: f32, h: f32) -> Option<(usize, bool)> {
        let directo = d.starts_with(&[0xFF, 0xD8]);
        // Más de 300 puntos por pulgada no se nota.
        let (pw, ph) = ((w / 72. * 300.).clamp(1., 6000.) as u32, (h / 72. * 300.).clamp(1., 6000.) as u32);
        let k = if directo { (Arc::as_ptr(d) as usize, [0; 4], 0, 0) } else { (Arc::as_ptr(d) as usize, r.map(f32::to_bits), pw, ph) };
        if let Some(i) = self.imagenes.get(&k) {
            return *i;
        }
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
        if directo {
            let p = im.into_rgba8();
            return Some((self.w.imagen_rgba(iw, ih, &p), true));
        }
        let c = |v: f32, n: u32| (v * n as f32) as u32;
        let (x, y) = (c(r[0], iw), c(r[1], ih));
        let (cw, ch) = ((iw - x).saturating_sub(c(r[2], iw)).max(1), (ih - y).saturating_sub(c(r[3], ih)).max(1));
        let mut im: DynamicImage = if (x, y, cw, ch) == (0, 0, iw, ih) { im } else { im.crop_imm(x, y, cw, ch) };
        if cw > pw && ch > ph {
            im = im.thumbnail_exact(pw, ph);
        }
        let p = im.into_rgba8();
        Some((self.w.imagen_rgba(p.width(), p.height(), &p), false))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn numeros() {
        assert_eq!([n(1.), n(-0.001), n(2.5), n(f32::NAN), n(100.)], ["1", "0", "2.5", "0", "100"]);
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
        // Cada objeto está donde dice el índice.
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
