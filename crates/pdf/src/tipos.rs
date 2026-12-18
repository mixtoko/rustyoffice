//! Fuentes dentro del PDF: solo los glifos que se usan.
use crate::{comprimido, n, Escritor};
use dibujo::Cara;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;
use swash::scale::{image::Content, Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Command, PathData};
use swash::{tag_from_bytes, FontRef};

/// Cómo se guarda una fuente.
enum Clase {
    /// TrueType: cada código es el número de glifo.
    TrueType,
    /// Las demás se dibujan glifo a glifo, en grupos de 256.
    Dibujada { orden: Vec<u16>, codigos: HashMap<u16, (usize, u8)> },
}
pub struct Fuente {
    cara: Arc<Cara>,
    clase: Clase,
    usados: BTreeMap<u16, String>,
    /// Glyphs that already have their text in `usados`: asked once per letter.
    con_texto: Vec<bool>,
    /// Advance per glyph; negative until looked up.
    anchos: Vec<f32>,
    /// Objetos reservados: uno por grupo.
    pub objetos: Vec<usize>,
}

/// Código de glifo en hexadecimal, sin reservar memoria: se pide una vez por letra.
pub struct Hex([u8; 4], usize);
impl Hex {
    fn de(v: u32, cifras: usize) -> Hex {
        let mut b = [0u8; 4];
        for (i, c) in b[..cifras].iter_mut().enumerate() {
            *c = b"0123456789ABCDEF"[(v >> (4 * (cifras - 1 - i)) & 15) as usize];
        }
        Hex(b, cifras)
    }
    pub fn como_str(&self) -> &str {
        std::str::from_utf8(&self.0[..self.1]).unwrap_or("")
    }
}

fn tabla<'a>(f: &FontRef<'a>, t: &[u8; 4]) -> Option<&'a [u8]> {
    f.table(tag_from_bytes(t)).filter(|t| !t.is_empty())
}
const DE_COLOR: [&[u8; 4]; 4] = [b"COLR", b"CBDT", b"sbix", b"SVG "];

impl Fuente {
    pub fn nueva(c: &Arc<Cara>, w: &mut Escritor) -> Fuente {
        let f = c.fuente();
        let tt = [b"glyf", b"loca", b"head", b"hhea", b"hmtx", b"maxp"].iter().all(|t| tabla(&f, t).is_some());
        let clase = if tt && tabla(&f, b"fvar").is_none() && DE_COLOR.iter().all(|t| tabla(&f, t).is_none()) { Clase::TrueType } else { Clase::Dibujada { orden: vec![], codigos: HashMap::new() } };
        let objetos = if matches!(clase, Clase::TrueType) { vec![w.reservar()] } else { vec![] };
        Fuente { cara: c.clone(), clase, usados: BTreeMap::new(), con_texto: vec![], anchos: vec![], objetos }
    }
    pub fn dibujada(&self) -> bool {
        matches!(self.clase, Clase::Dibujada { .. })
    }
    pub fn cara(&self) -> &Cara {
        &self.cara
    }
    /// Apunta que se usa un glifo. Devuelve su grupo y su código en hexadecimal.
    pub fn usar(&mut self, g: u16, texto: &str, w: &mut Escritor) -> (usize, Hex) {
        let i = g as usize;
        if !self.con_texto.get(i).copied().unwrap_or(false) {
            let t = self.usados.entry(g).or_default();
            if t.is_empty() {
                t.push_str(texto);
            }
            if !t.is_empty() {
                if self.con_texto.len() <= i {
                    self.con_texto.resize(i + 1, false);
                }
                self.con_texto[i] = true;
            }
        }
        match &mut self.clase {
            Clase::TrueType => (0, Hex::de(g as u32, 4)),
            Clase::Dibujada { orden, codigos } => {
                let (k, c) = *codigos.entry(g).or_insert_with(|| {
                    orden.push(g);
                    ((orden.len() - 1) / 256, ((orden.len() - 1) % 256) as u8)
                });
                while self.objetos.len() <= k {
                    self.objetos.push(w.reservar());
                }
                (k, Hex::de(c as u32, 2))
            }
        }
    }
    /// Avance en cuerpos.
    pub fn ancho(&mut self, g: u16) -> f32 {
        let i = g as usize;
        if let Some(a) = self.anchos.get(i).filter(|a| **a >= 0.) {
            return *a;
        }
        let c = &self.cara;
        let f = c.fuente();
        let coords: Vec<_> = f.variations().normalized_coords(c.variaciones()).collect();
        let m = f.glyph_metrics(&coords);
        let a = (m.advance_width(g) / f.metrics(&[]).units_per_em.max(1) as f32 * 1000.).round() / 1000.;
        if self.anchos.len() <= i {
            self.anchos.resize(i + 1, -1.);
        }
        // A negative advance (odd fonts) is just recomputed each time, with the same result.
        self.anchos[i] = a;
        a
    }
    pub fn escribir(&mut self, w: &mut Escritor) {
        match &self.clase {
            Clase::TrueType => self.truetype(w),
            Clase::Dibujada { orden, .. } => {
                let orden = orden.clone();
                for (k, g) in orden.chunks(256).enumerate() {
                    self.tipo3(k, g, w);
                }
            }
        }
    }
    fn truetype(&mut self, w: &mut Escritor) {
        let f = self.cara.fuente();
        let usados: Vec<u16> = self.usados.keys().copied().collect();
        let datos = recortar(&f, &usados);
        let archivo = w.flujo(&format!("/Length1 {}", datos.len()), &datos);
        let m = f.metrics(&[]);
        let k = 1000. / m.units_per_em.max(1) as f32;
        // Nombre con prefijo: es un subconjunto de la fuente.
        let mut p = self.cara.clave;
        let pre: String = (0..6).map(|_| { let c = (b'A' + (p % 26) as u8) as char; p /= 26; c }).collect();
        let fam: String = self.cara.familia.chars().filter(char::is_ascii_alphanumeric).collect();
        let nombre = format!("{pre}+{}", if fam.is_empty() { "Fuente" } else { &fam });
        let desc = w.objeto(&format!(
            "<</Type/FontDescriptor/FontName/{nombre}/Flags 4/FontBBox[{} {} {} {}]/ItalicAngle 0/Ascent {}/Descent {}/CapHeight {}/StemV 80/FontFile2 {archivo} 0 R>>",
            -500, n(-m.descent * k), 1500, n(m.ascent * k), n(m.ascent * k), n(-m.descent * k), n(m.cap_height * k)
        ));
        let mut anchos = String::new();
        for g in &usados {
            let a = self.ancho(*g) * 1000.;
            let _ = write!(anchos, "{g}[{}]", n(a));
        }
        let cid = w.objeto(&format!("<</Type/Font/Subtype/CIDFontType2/BaseFont/{nombre}/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/FontDescriptor {desc} 0 R/CIDToGIDMap/Identity/DW 0/W[{anchos}]>>"));
        let uni = unicode(self.usados.iter().map(|(g, t)| (format!("{g:04X}"), t.as_str())), 2, w);
        w.poner(self.objetos[0], &format!("<</Type/Font/Subtype/Type0/BaseFont/{nombre}/Encoding/Identity-H/DescendantFonts[{cid} 0 R]/ToUnicode {uni} 0 R>>"));
    }
    fn tipo3(&mut self, k: usize, glifos: &[u16], w: &mut Escritor) {
        let mut cx = ScaleContext::new();
        let (mut procs, mut dif, mut anchos, mut imagenes) = (String::new(), String::new(), String::new(), String::new());
        for (i, g) in glifos.iter().enumerate() {
            let a = self.ancho(*g) * 1000.;
            let _ = write!(anchos, "{} ", n(a));
            let _ = write!(dif, "/g{i}");
            let c = &self.cara;
            let color = DE_COLOR.iter().any(|t| tabla(&c.fuente(), t).is_some());
            let mut s = String::new();
            if color {
                const T: f32 = 160.;
                let mut e = cx.builder(c.fuente()).size(T).build();
                let im = Render::new(&[Source::ColorOutline(0), Source::ColorBitmap(StrikeWith::BestFit)]).render(&mut e, *g);
                if let Some(im) = im.filter(|i| i.content == Content::Color && i.placement.width > 0 && i.placement.height > 0) {
                    let p = im.placement;
                    let o = w.imagen_rgba(p.width, p.height, &im.data, None);
                    let _ = write!(imagenes, "/i{i} {o} 0 R");
                    let z = 1000. / T;
                    let _ = write!(s, "{} 0 d0 q {} 0 0 {} {} {} cm /i{i} Do Q", n(a), n(p.width as f32 * z), n(p.height as f32 * z), n(p.left as f32 * z), n((p.top as f32 - p.height as f32) * z));
                }
            }
            if s.is_empty() {
                let mut e = cx.builder(c.fuente()).size(1000.).hint(false).variations(c.variaciones()).build();
                let _ = write!(s, "{} 0 -1000 -1000 3000 2000 d1 ", n(a));
                if let Some(o) = e.scale_outline(*g) {
                    camino(&mut s, o.path().commands());
                    s += if c.negrita_falsa { "40 w B" } else { "f" };
                }
            }
            let o = w.flujo("", s.as_bytes());
            let _ = write!(procs, "/g{i} {o} 0 R");
        }
        let uni = unicode(glifos.iter().enumerate().map(|(i, g)| (format!("{i:02X}"), self.usados[g].as_str())), 1, w);
        w.poner(
            self.objetos[k],
            &format!(
                "<</Type/Font/Subtype/Type3/FontBBox[-1000 -1000 3000 2000]/FontMatrix[.001 0 0 .001 0 0]/CharProcs<<{procs}>>/Encoding<</Type/Encoding/Differences[0{dif}]>>/FirstChar 0/LastChar {}/Widths[{anchos}]/Resources<</XObject<<{imagenes}>>>>/ToUnicode {uni} 0 R>>",
                glifos.len() - 1
            ),
        );
    }
}

fn camino(s: &mut String, v: impl Iterator<Item = Command>) {
    let (mut x, mut y) = (0f32, 0f32);
    for c in v {
        match c {
            Command::MoveTo(p) => {
                let _ = write!(s, "{} {} m ", n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::LineTo(p) => {
                let _ = write!(s, "{} {} l ", n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::QuadTo(c, p) => {
                let t = |a: f32, b: f32| a + (b - a) * 2. / 3.;
                let _ = write!(s, "{} {} {} {} {} {} c ", n(t(x, c.x)), n(t(y, c.y)), n(t(p.x, c.x)), n(t(p.y, c.y)), n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::CurveTo(a, b, p) => {
                let _ = write!(s, "{} {} {} {} {} {} c ", n(a.x), n(a.y), n(b.x), n(b.y), n(p.x), n(p.y));
                (x, y) = (p.x, p.y);
            }
            Command::Close => s.push_str("h "),
        }
    }
}

/// Qué texto vale cada código, para poder buscar y copiar.
fn unicode<'a>(v: impl Iterator<Item = (String, &'a str)>, bytes: usize, w: &mut Escritor) -> usize {
    let fin = "F".repeat(bytes * 2);
    let mut s = format!("/CIDInit/ProcSet findresource begin 12 dict begin begincmap /CIDSystemInfo<</Registry(Adobe)/Ordering(UCS)/Supplement 0>>def /CMapName/Adobe-Identity-UCS def /CMapType 2 def 1 begincodespacerange <{}><{fin}> endcodespacerange\n", "0".repeat(bytes * 2));
    let v: Vec<_> = v.filter(|x| !x.1.is_empty()).collect();
    for g in v.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", g.len());
        for (c, t) in g {
            let h: String = t.encode_utf16().take(32).map(|u| format!("{u:04X}")).collect();
            let _ = writeln!(s, "<{c}><{h}>");
        }
        s += "endbfchar\n";
    }
    s += "endcmap CMapName currentdict/CMap defineresource pop end end";
    let z = comprimido(s.as_bytes());
    w.flujo_hecho("/Filter/FlateDecode", &z)
}

fn u16_en(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}
fn u32_en(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}
/// La fuente con los mismos números de glifo y sin el dibujo de los que no se usan.
fn recortar(f: &FontRef, usados: &[u16]) -> Vec<u8> {
    let t = |n: &[u8; 4]| tabla(f, n).unwrap_or(&[]);
    let (glyf, loca, mut head) = (t(b"glyf"), t(b"loca"), t(b"head").to_vec());
    let largo = u16_en(&head, 50) == 1;
    let num = u16_en(t(b"maxp"), 4) as usize;
    let sitio = |g: usize| if largo { u32_en(loca, g * 4) as usize } else { u16_en(loca, g * 2) as usize * 2 };
    let dibujo = |g: usize| if g < num { glyf.get(sitio(g)..sitio(g + 1)).unwrap_or(&[]) } else { &[] };
    // Los compuestos arrastran a sus partes.
    let mut todos: BTreeSet<usize> = [0].into();
    let mut cola: Vec<usize> = usados.iter().map(|g| *g as usize).collect();
    while let Some(g) = cola.pop() {
        if !todos.insert(g) && g != 0 {
            continue;
        }
        let d = dibujo(g);
        if d.len() < 10 || (u16_en(d, 0) as i16) >= 0 {
            continue;
        }
        let mut i = 10;
        while i + 4 <= d.len() {
            let b = u16_en(d, i);
            let parte = u16_en(d, i + 2) as usize;
            if !todos.contains(&parte) {
                cola.push(parte);
            }
            i += 4 + if b & 1 != 0 { 4 } else { 2 } + if b & 8 != 0 { 2 } else if b & 0x40 != 0 { 4 } else if b & 0x80 != 0 { 8 } else { 0 };
            if b & 0x20 == 0 {
                break;
            }
        }
    }
    let (mut g2, mut l2) = (vec![], Vec::with_capacity(num * 4 + 4));
    for g in 0..num {
        l2.extend((g2.len() as u32).to_be_bytes());
        if todos.contains(&g) {
            g2.extend_from_slice(dibujo(g));
            g2.resize(g2.len().next_multiple_of(4), 0);
        }
    }
    l2.extend((g2.len() as u32).to_be_bytes());
    if head.len() >= 54 {
        head[8..12].fill(0);
        head[50..52].copy_from_slice(&1u16.to_be_bytes());
    }
    let mut v: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"cvt ", t(b"cvt ").to_vec()), (b"fpgm", t(b"fpgm").to_vec()), (b"glyf", g2), (b"head", head), (b"hhea", t(b"hhea").to_vec()), (b"hmtx", t(b"hmtx").to_vec()), (b"loca", l2), (b"maxp", t(b"maxp").to_vec()), (b"prep", t(b"prep").to_vec())];
    v.retain(|x| !x.1.is_empty());
    let suma = |b: &[u8]| b.chunks(4).fold(0u32, |s, c| {
        let mut x = [0; 4];
        x[..c.len()].copy_from_slice(c);
        s.wrapping_add(u32::from_be_bytes(x))
    });
    let k = v.len() as u16;
    let pot = 1u16 << k.ilog2();
    let mut o = vec![0, 1, 0, 0];
    for x in [k, pot * 16, k.ilog2() as u16, (k - pot) * 16] {
        o.extend(x.to_be_bytes());
    }
    let mut pos = 12 + v.len() * 16;
    let mut cabeza = 0;
    for (n, d) in &v {
        if *n == b"head" {
            cabeza = pos;
        }
        o.extend_from_slice(*n);
        o.extend(suma(d).to_be_bytes());
        o.extend((pos as u32).to_be_bytes());
        o.extend((d.len() as u32).to_be_bytes());
        pos += d.len().next_multiple_of(4);
    }
    for (_, d) in &v {
        o.extend_from_slice(d);
        o.resize(o.len().next_multiple_of(4), 0);
    }
    let total = 0xB1B0AFBAu32.wrapping_sub(suma(&o));
    if let Some(c) = o.get_mut(cabeza + 8..cabeza + 12) {
        c.copy_from_slice(&total.to_be_bytes());
    }
    o
}
