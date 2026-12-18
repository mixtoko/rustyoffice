//! Bookmarks, links, notes, metadata and images, checked by reading the PDF.
use super::*;
use maquetacion::EnlacePag;

/// Minimal reader: each object by its number, according to the table at the end.
struct Leido {
    b: Vec<u8>,
    sitios: Vec<usize>,
}
impl Leido {
    fn nuevo(b: Vec<u8>) -> Leido {
        let t = String::from_utf8_lossy(&b).into_owned();
        let x: usize = t.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        let tabla = String::from_utf8_lossy(&b[x..]).into_owned();
        let sitios: Vec<usize> = tabla.lines().skip(3).take_while(|l| l.ends_with("n ")).map(|l| l[..10].parse().unwrap()).collect();
        for (i, s) in sitios.iter().enumerate() {
            assert!(b[*s..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "objeto {}", i + 1);
        }
        Leido { b, sitios }
    }
    fn obj(&self, id: usize) -> String {
        let s = self.sitios[id - 1];
        let t = &self.b[s..];
        let fin = t.windows(6).position(|w| w == b"endobj").unwrap();
        String::from_utf8_lossy(&t[..fin]).into_owned()
    }
    /// Number that follows a key: `/First 12 0 R` gives 12.
    fn refe(o: &str, k: &str) -> Option<usize> {
        let i = o.find(&format!("{k} "))? + k.len() + 1;
        o[i..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    }
    fn todos(&self) -> Vec<String> {
        (1..=self.sitios.len()).map(|i| self.obj(i)).collect()
    }
    fn catalogo(&self) -> String {
        self.todos().into_iter().find(|o| o.contains("/Type/Catalog")).unwrap()
    }
}
/// Text of a `<FEFF…>` string.
fn texto(o: &str, k: &str) -> String {
    let i = o.find(&format!("{k} <FEFF")).unwrap() + k.len() + 6;
    let h = &o[i..i + o[i..].find('>').unwrap()];
    let u: Vec<u16> = (0..h.len()).step_by(4).map(|j| u16::from_str_radix(&h[j..j + 4], 16).unwrap()).collect();
    String::from_utf16(&u).unwrap()
}

fn paginas(n: usize) -> Vec<Pagina> {
    let mut f = dibujo::Fuentes::default();
    let c = f.buscar("Carlito", false, false);
    (0..n)
        .map(|i| {
            let mut p = Pagina { ancho: 300., alto: 400., ..Default::default() };
            p.ordenes.push(Orden::Texto { x: 20., y: 40., tam: 12., color: 0, forma: f.formar(&c, &format!("Página {}", i + 1)), giro: 0. });
            p
        })
        .collect()
}
fn crear_ya(p: &[Pagina], op: &Opciones) -> Leido {
    Leido::nuevo(crear_con(p, op, &AtomicBool::new(false)).unwrap())
}
/// Passes the PDF to a poppler or qpdf program, if installed.
fn herramienta(nombre: &str, b: &[u8], args: &[&str]) -> Option<String> {
    let d = std::env::temp_dir().join(format!("oficina-pdf-{}-{nombre}-{:p}.pdf", std::process::id(), b.as_ptr()));
    std::fs::write(&d, b).unwrap();
    let r = std::process::Command::new(nombre).args(args).arg(&d).args(if nombre == "pdftotext" { &["-"][..] } else { &[] }).env("LC_ALL", "C").output().ok();
    let _ = std::fs::remove_file(&d);
    r.map(|o| String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
}

#[test]
fn metadatos() {
    let op = Opciones { titulo: "Informe".into(), autor: "Ana Pérez".into(), asunto: "Cuentas".into(), ..Default::default() };
    let l = crear_ya(&paginas(1), &op);
    let info = l.todos().into_iter().find(|o| o.contains("/Producer")).unwrap();
    assert_eq!([texto(&info, "/Title"), texto(&info, "/Author"), texto(&info, "/Subject")], ["Informe", "Ana Pérez", "Cuentas"]);
    // Without an author the key is not written.
    let l = crear_ya(&paginas(1), &Opciones::con_titulo("x"));
    assert!(!l.todos().iter().any(|o| o.contains("/Author")));
    if let Some(s) = herramienta("pdfinfo", &crear_con(&paginas(1), &op, &AtomicBool::new(false)).unwrap(), &[]) {
        assert!(s.contains("Author:") && s.contains("Subject:") && s.contains("Cuentas"), "{s}");
    }
}

#[test]
fn marcadores_anidados() {
    let m = |t: &str, nivel, pagina| Marcador { titulo: t.into(), nivel, pagina, y: 50. };
    let op = Opciones { marcadores: vec![m("Uno", 1, 0), m("Uno.a", 2, 0), m("Uno.b", 3, 1), m("Dos", 1, 2), m("Fuera", 1, 9), m(" ", 1, 0)], ..Default::default() };
    let l = crear_ya(&paginas(3), &op);
    let cat = l.catalogo();
    assert!(cat.contains("/PageMode/UseOutlines"));
    let raiz = l.obj(Leido::refe(&cat, "/Outlines").unwrap());
    // Two at the first level; those pointing outside or without a title are left out.
    assert!(raiz.contains("/Count 2"), "{raiz}");
    let uno = l.obj(Leido::refe(&raiz, "/First").unwrap());
    assert_eq!(texto(&uno, "/Title"), "Uno");
    let dos = l.obj(Leido::refe(&uno, "/Next").unwrap());
    assert_eq!(texto(&dos, "/Title"), "Dos");
    assert!(!dos.contains("/Next") && !dos.contains("/First"));
    let a = l.obj(Leido::refe(&uno, "/First").unwrap());
    assert_eq!(texto(&a, "/Title"), "Uno.a");
    let b = l.obj(Leido::refe(&a, "/First").unwrap());
    assert_eq!(texto(&b, "/Title"), "Uno.b");
    // Leads to the second page, 50 points below the top edge.
    let pag2: usize = b.split("/Dest[").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(l.obj(pag2).contains("/Type/Page/"));
    assert!(b.contains("/XYZ null 350 null"), "{b}");
    // Without bookmarks, no outline.
    assert!(!crear_ya(&paginas(1), &Opciones::default()).catalogo().contains("/Outlines"));
    if let Some(s) = herramienta("qpdf", &crear_con(&paginas(3), &op, &AtomicBool::new(false)).unwrap(), &["--check"]) {
        assert!(s.contains("No syntax or stream encoding errors"), "{s}");
    }
}

#[test]
fn enlaces_internos_externos_y_notas() {
    let mut p = paginas(2);
    let e = |d: &str, x: f32| EnlacePag { caja: [x, 100., 50., 12.], destino: d.into() };
    p[0].enlaces = vec![e("https://ejemplo.org/a b", 10.), e("#_Toc1", 70.), e("#sin_sitio", 130.), e("file:///etc/passwd", 190.)];
    let mut op = Opciones { notas: vec![Nota { pagina: 1, caja: [10., 100., 50., 12.], texto: "Ana: revisar esto".into() }], ..Default::default() };
    op.destinos.insert("#_Toc1".into(), (1, 200.));
    let l = crear_ya(&p, &op);
    let t = l.todos().join("\n");
    assert_eq!(t.matches("/Subtype/Link").count(), 2, "solo la web y el salto que existe");
    assert!(t.contains("/URI(https://ejemplo.org/a%20b)"));
    let paginas: Vec<String> = l.todos().into_iter().filter(|o| o.contains("/Type/Page/")).collect();
    let id2 = (1..=l.sitios.len()).find(|i| l.obj(*i) == paginas[1]).unwrap();
    assert!(t.contains(&format!("/Dest[{id2} 0 R/XYZ null 200 null]")), "{t}");
    let nota = paginas[1].split("/Subtype/Text").nth(1).unwrap();
    assert_eq!(texto(nota, "/Contents"), "Ana: revisar esto");
    // No links or notes.
    let l = crear_ya(&p, &Opciones { enlaces: false, notas: vec![], ..op.clone() });
    let t = l.todos().join("\n");
    assert!(!t.contains("/Subtype/Link") && !t.contains("/Subtype/Text"));
    if let Some(s) = herramienta("pdftotext", &crear_con(&p, &op, &AtomicBool::new(false)).unwrap(), &["-enc", "UTF-8", "-f", "2", "-l", "2"]) {
        assert!(s.contains("Página 2") && !s.contains("Página 1"), "{s}");
    }
}

#[test]
fn imagenes_jpeg_y_resolucion() {
    let mut png = vec![];
    let im = image::RgbaImage::from_fn(1000, 1000, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 90, 255]));
    im.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut jpg = vec![];
    image::DynamicImage::ImageRgba8(im).into_rgb8().write_to(&mut Cursor::new(&mut jpg), image::ImageFormat::Jpeg).unwrap();
    let pag = |d: &Vec<u8>| {
        let mut p = Pagina { ancho: 300., alto: 300., ..Default::default() };
        // One inch per side.
        p.ordenes.push(Orden::Imagen { x: 0., y: 0., w: 72., h: 72., datos: Arc::new(d.clone()), recorte: [0.; 4] });
        p
    };
    let ver = |d: &Vec<u8>, imagenes: Imagenes| {
        let l = crear_ya(&[pag(d)], &Opciones { imagenes, ..Default::default() });
        let o = l.todos().into_iter().find(|o| o.contains("/Subtype/Image")).unwrap();
        (Leido::refe(&o, "/Width").unwrap(), o.contains("/DCTDecode"), l.b.len())
    };
    let sin = Imagenes::default();
    assert_eq!(ver(&png, sin).0, 300, "a 300 ppp como siempre");
    assert_eq!(ver(&png, Imagenes { ppp: 150, ..sin }).0, 150);
    let j = Imagenes { calidad: Calidad::Jpeg(80), ppp: 150 };
    let (w, dct, peso) = ver(&png, j);
    assert!(w == 150 && dct);
    assert!(peso < ver(&png, Imagenes { ppp: 150, ..sin }).2);
    // The lossless JPEG passes through untouched; as JPEG at 150 dpi it is downscaled.
    assert_eq!(ver(&jpg, sin).0, 1000);
    let (w, dct, _) = ver(&jpg, j);
    assert!(w == 150 && dct);
    // If it is already small, it is not recompressed.
    assert_eq!(ver(&jpg, Imagenes { calidad: Calidad::Jpeg(80), ppp: 1200 }).0, 1000);
}
