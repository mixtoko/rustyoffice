//! PowerPoint 97-2003 (.ppt) a PPTX: diapositivas con sus formas OfficeArt (posición,
//! tamaño, relleno, línea), texto con estilo básico, imágenes del flujo `Pictures`, fondos,
//! patrones y notas. Lo demás (animaciones, transiciones, objetos incrustados) va a avisos.
use crate::cfb::Cfb;
use crate::lectura::{i32_, u16_, u32_};
use crate::{Resultado, CIFRADO};
use std::collections::HashMap;

mod salida;

const MAX_DIAPOSITIVAS: usize = 5000;
const MAX_FORMAS: usize = 50_000;
/// Profundidad de grupos dentro de grupos.
const MAX_NIVEL: usize = 16;
/// EMU por unidad maestra (576 por pulgada).
const EMU: f64 = 914_400.0 / 576.0;

/// Traduce un .ppt a PPTX en memoria.
pub fn a_pptx(b: &[u8]) -> Resultado {
    let c = Cfb::abrir(b)?;
    let w = c.flujo("PowerPoint Document").ok_or("No es una presentación de PowerPoint.")?;
    let usuario = c.flujo("Current User");
    let fotos = c.flujo("Pictures");
    let d = leer(&w, usuario.as_deref(), fotos.as_deref().unwrap_or(&[]))?;
    salida::pptx(&d)
}

/// ¿Está cifrada? Lo dice el usuario actual o la última edición.
pub(crate) fn cifrado(c: &Cfb) -> bool {
    let Some(u) = c.flujo("Current User") else { return false };
    if u32_(&u, 12) == 0xF3D1C4DF {
        return true;
    }
    let Some(w) = c.flujo("PowerPoint Document") else { return false };
    let p = u32_(&u, 16) as usize;
    matches!(registro(&w, p), Some((_, 0x0FF5, d)) if d.len() >= 32 && u32_(d, 28) != 0)
}

/// Registro en `p`: versión e instancia, tipo y datos (recortados a lo que hay).
fn registro(w: &[u8], p: usize) -> Option<(u16, u16, &[u8])> {
    let cab = w.get(p..p.checked_add(8)?)?;
    let largo = u32_(cab, 4) as usize;
    let ini = p + 8;
    let fin = ini.saturating_add(largo).min(w.len());
    Some((u16_(cab, 0), u16_(cab, 2), &w[ini..fin]))
}

/// Registros seguidos de un contenedor: (instancia, tipo, datos).
struct Hijos<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> Iterator for Hijos<'a> {
    type Item = (u16, u16, &'a [u8]);
    fn next(&mut self) -> Option<Self::Item> {
        let (vi, t, d) = registro(self.b, self.p)?;
        self.p = self.p.saturating_add(8 + u32_(self.b, self.p + 4) as usize);
        Some((vi >> 4, t, d))
    }
}
fn hijos(b: &[u8]) -> Hijos<'_> {
    Hijos { b, p: 0 }
}
fn hijo(b: &[u8], tipo: u16) -> Option<&[u8]> {
    hijos(b).find(|h| h.1 == tipo).map(|h| h.2)
}

/// Propiedades de párrafo (TextPFException); `None` = sin decir.
#[derive(Clone, Default, Debug)]
pub(crate) struct Pf {
    pub vineta: Option<bool>,
    pub vineta_fuente: Option<bool>,
    pub vineta_color_propio: Option<bool>,
    pub vineta_tam_propio: Option<bool>,
    pub caracter: Option<u16>,
    pub fuente: Option<u16>,
    pub tam: Option<i16>,
    pub color: Option<u32>,
    pub alin: Option<u16>,
    pub interlinea: Option<i16>,
    pub antes: Option<i16>,
    pub despues: Option<i16>,
    pub margen: Option<i16>,
    pub sangria: Option<i16>,
}

/// Propiedades de carácter (TextCFException).
#[derive(Clone, Default, Debug)]
pub(crate) struct Cf {
    pub negrita: Option<bool>,
    pub cursiva: Option<bool>,
    pub subrayado: Option<bool>,
    pub fuente: Option<u16>,
    pub tam: Option<u16>,
    /// Color con la forma de OfficeArtCOLORREF (bit 0x08 del byte alto: del esquema).
    pub color: Option<u32>,
    pub pos: Option<i16>,
}

macro_rules! encima {
    ($a:expr, $b:expr, $($c:ident),*) => {{ $( if $b.$c.is_some() { $a.$c = $b.$c; } )* }};
}
impl Pf {
    fn sobre(&mut self, o: &Pf) {
        encima!(self, o, vineta, vineta_fuente, vineta_color_propio, vineta_tam_propio, caracter, fuente, tam, color, alin, interlinea, antes, despues, margen, sangria);
    }
}
impl Cf {
    fn sobre(&mut self, o: &Cf) {
        encima!(self, o, negrita, cursiva, subrayado, fuente, tam, color, pos);
    }
}

/// Color de ColorIndexStruct (r, g, b, índice) pasado a la forma de OfficeArtCOLORREF.
fn color_indice(v: u32) -> Option<u32> {
    match v >> 24 {
        0xFE => Some(v & 0xFF_FFFF),
        i @ 0..=7 => Some(0x0800_0000 | i),
        _ => None,
    }
}

struct Lector<'a> {
    b: &'a [u8],
    p: usize,
}
impl Lector<'_> {
    fn u16(&mut self) -> u16 {
        let v = u16_(self.b, self.p);
        self.p += 2;
        v
    }
    fn u32(&mut self) -> u32 {
        let v = u32_(self.b, self.p);
        self.p += 4;
        v
    }
    fn fuera(&self) -> bool {
        self.p > self.b.len()
    }
    fn pf(&mut self) -> Pf {
        let m = self.u32();
        let mut f = Pf::default();
        if m & 0xF != 0 {
            let v = self.u16();
            let si = |b: u32, k: u16| (m & b != 0).then_some(v & k != 0);
            f.vineta = si(1, 1);
            f.vineta_fuente = si(2, 2);
            f.vineta_color_propio = si(4, 4);
            f.vineta_tam_propio = si(8, 8);
        }
        if m & 0x80 != 0 {
            f.caracter = Some(self.u16());
        }
        if m & 0x10 != 0 {
            f.fuente = Some(self.u16());
        }
        if m & 0x40 != 0 {
            f.tam = Some(self.u16() as i16);
        }
        if m & 0x20 != 0 {
            f.color = color_indice(self.u32());
        }
        if m & 0x800 != 0 {
            f.alin = Some(self.u16());
        }
        if m & 0x1000 != 0 {
            f.interlinea = Some(self.u16() as i16);
        }
        if m & 0x2000 != 0 {
            f.antes = Some(self.u16() as i16);
        }
        if m & 0x4000 != 0 {
            f.despues = Some(self.u16() as i16);
        }
        if m & 0x100 != 0 {
            f.margen = Some(self.u16() as i16);
        }
        if m & 0x400 != 0 {
            f.sangria = Some(self.u16() as i16);
        }
        if m & 0x8000 != 0 {
            self.p += 2;
        }
        if m & 0x10_0000 != 0 {
            let n = self.u16() as usize;
            self.p += 4 * n;
        }
        if m & 0x1_0000 != 0 {
            self.p += 2;
        }
        if m & 0xE_0000 != 0 {
            self.p += 2;
        }
        if m & 0x20_0000 != 0 {
            self.p += 2;
        }
        f
    }
    fn cf(&mut self) -> Cf {
        let m = self.u32();
        let mut f = Cf::default();
        if m & 0x0000_FFFF & !0x0000_C140 != 0 || m & 0x3C00 != 0 {
            let v = self.u16();
            let si = |b: u32, k: u16| (m & b != 0).then_some(v & k != 0);
            f.negrita = si(1, 1);
            f.cursiva = si(2, 2);
            f.subrayado = si(4, 4);
        }
        if m & 0x1_0000 != 0 {
            f.fuente = Some(self.u16());
        }
        for b in [0x20_0000, 0x40_0000, 0x80_0000] {
            if m & b != 0 {
                self.p += 2;
            }
        }
        if m & 0x2_0000 != 0 {
            f.tam = Some(self.u16());
        }
        if m & 0x4_0000 != 0 {
            f.color = color_indice(self.u32());
        }
        if m & 0x8_0000 != 0 {
            f.pos = Some(self.u16() as i16);
        }
        f
    }
}

/// Estilos del patrón por tipo de texto (0..9) y nivel (0..5).
pub(crate) type Estilos = Vec<[Option<(Pf, Cf)>; 5]>;

fn estilos_vacios() -> Estilos {
    vec![Default::default(); 9]
}

fn leer_estilo(e: &mut Estilos, inst: u16, d: &[u8]) {
    let Some(t) = e.get_mut(inst as usize) else { return };
    let mut l = Lector { b: d, p: 0 };
    let n = l.u16().min(5);
    for k in 0..n as usize {
        let nivel = if inst >= 5 { l.u16() as usize } else { k };
        let pf = l.pf();
        let cf = l.cf();
        if l.fuera() {
            break;
        }
        if let Some(x) = t.get_mut(nivel) {
            *x = Some((pf, cf));
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Texto {
    pub tipo: u32,
    pub chars: Vec<u16>,
    /// Tramos de párrafo: caracteres, nivel y propiedades.
    pub pf: Vec<(u32, u16, Pf)>,
    pub cf: Vec<(u32, Cf)>,
    /// Campos (número de diapositiva, fecha) por posición.
    pub campos: Vec<(u32, &'static str)>,
}

/// Texto de una secuencia de registros (cuadro de texto o lista de texto del esquema).
fn textos<'a>(regs: impl Iterator<Item = (u16, u16, &'a [u8])>) -> Vec<Texto> {
    let mut v: Vec<Texto> = vec![];
    for (_, t, d) in regs {
        match t {
            0x0F9F => v.push(Texto { tipo: u32_(d, 0), ..Default::default() }),
            0x0FA0 | 0x0FA8 => {
                if let Some(x) = v.last_mut() {
                    x.chars = if t == 0x0FA0 { d.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() } else { d.iter().map(|&c| c as u16).collect() };
                }
            }
            0x0FA1 => {
                if let Some(x) = v.last_mut() {
                    estilo_texto(x, d);
                }
            }
            0x0FF8 | 0x0FF7 | 0x0FF9 => {
                if let Some(x) = v.last_mut() {
                    x.campos.push((u32_(d, 0), if t == 0x0FF8 { "slidenum" } else { "datetime" }));
                }
            }
            _ => {}
        }
    }
    v
}

fn estilo_texto(x: &mut Texto, d: &[u8]) {
    let total = x.chars.len() as u32 + 1;
    let mut l = Lector { b: d, p: 0 };
    let mut n = 0;
    while n < total && !l.fuera() && l.p < d.len() {
        let c = l.u32();
        let nivel = l.u16();
        let pf = l.pf();
        if c == 0 || l.fuera() {
            break;
        }
        x.pf.push((c, nivel.min(4), pf));
        n = n.saturating_add(c);
    }
    let mut n = 0;
    while n < total && l.p < d.len() {
        let c = l.u32();
        let cf = l.cf();
        if c == 0 || l.fuera() {
            break;
        }
        x.cf.push((c, cf));
        n = n.saturating_add(c);
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) enum Relleno {
    #[default]
    Nada,
    Color(u32),
    Imagen(u32),
}

#[derive(Clone, Default)]
pub(crate) struct Forma {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub tipo: u16,
    pub voltea: (bool, bool),
    pub giro: i32,
    pub relleno: Relleno,
    /// Color y grosor (EMU) de la línea.
    pub linea: Option<(u32, i64)>,
    pub imagen: Option<u32>,
    pub texto: Option<Texto>,
    pub marcador: Option<u8>,
    pub ancla: u32,
    pub margenes: [i64; 4],
    pub sin_ajuste: bool,
}

/// Propiedades OfficeArt que se usan, sin decir = `None`.
#[derive(Clone, Copy, Default)]
struct Props {
    relleno_tipo: Option<u32>,
    relleno_color: Option<u32>,
    relleno_imagen: Option<u32>,
    relleno: Option<bool>,
    linea_color: Option<u32>,
    linea_ancho: Option<u32>,
    linea: Option<bool>,
    imagen: Option<u32>,
    giro: Option<i32>,
    margenes: [Option<u32>; 4],
    ajuste: Option<u32>,
    ancla: Option<u32>,
}
impl Props {
    fn leer(&mut self, n: u16, d: &[u8]) {
        for k in 0..n as usize {
            let i = k * 6;
            if i + 6 > d.len() {
                break;
            }
            let id = u16_(d, i) & 0x3FFF;
            let v = u32_(d, i + 2);
            match id {
                0x0004 => self.giro = Some(v as i32),
                0x0081..=0x0084 => self.margenes[(id - 0x81) as usize] = Some(v),
                0x0085 => self.ajuste = Some(v),
                0x0087 => self.ancla = Some(v),
                0x0104 => self.imagen = Some(v),
                0x0180 => self.relleno_tipo = Some(v),
                0x0181 => self.relleno_color = Some(v),
                0x0186 => self.relleno_imagen = Some(v),
                0x01BF if v & 0x10_0000 != 0 => self.relleno = Some(v & 0x10 != 0),
                0x01C0 => self.linea_color = Some(v),
                0x01CB => self.linea_ancho = Some(v),
                0x01FF if v & 0x8_0000 != 0 => self.linea = Some(v & 0x8 != 0),
                _ => {}
            }
        }
    }
}

pub(crate) struct Patron {
    pub id: u32,
    pub estilos: Estilos,
    pub esquema: [u32; 8],
    pub formas: Vec<Forma>,
    pub fondo: Relleno,
}

pub(crate) struct Diapo {
    pub patron: usize,
    pub esquema: [u32; 8],
    pub formas: Vec<Forma>,
    pub fondo: Option<Relleno>,
    pub oculta: bool,
    pub ver_patron: bool,
    pub notas: String,
}

pub(crate) struct Doc<'a> {
    pub ancho: i64,
    pub alto: i64,
    pub fuentes: Vec<String>,
    /// Imágenes del almacén: (posición en `Pictures`, imagen incrustada en el FBSE).
    pub blips: Vec<(u32, &'a [u8])>,
    pub fotos: &'a [u8],
    pub patrones: Vec<Patron>,
    pub diapos: Vec<Diapo>,
    pub avisos: Vec<String>,
}

const ESQUEMA: [u32; 8] = [0xFFFFFF, 0x000000, 0x808080, 0x000000, 0xBBE0E3, 0x333399, 0x009999, 0x99CC00];

fn esquema(c: &[u8]) -> Option<[u32; 8]> {
    let d = hijos(c).find(|h| h.1 == 0x07F0 && h.0 == 1)?.2;
    if d.len() < 32 {
        return None;
    }
    let mut e = [0; 8];
    for (k, x) in e.iter_mut().enumerate() {
        let v = u32_(d, k * 4);
        *x = ((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF);
    }
    Some(e)
}

/// Color OfficeArtCOLORREF a RGB (0xRRGGBB) con el esquema de la diapositiva.
pub(crate) fn rgb(v: u32, e: &[u32; 8]) -> Option<u32> {
    let f = v >> 24;
    if f & 0x08 != 0 {
        return e.get((v & 0xFF) as usize).copied();
    }
    if f & 0x10 != 0 {
        return None;
    }
    Some(((v & 0xFF) << 16) | (v & 0xFF00) | ((v >> 16) & 0xFF))
}

fn aviso(v: &mut Vec<String>, a: &str) {
    if !v.iter().any(|x| x == a) {
        v.push(a.into());
    }
}

fn leer<'a>(w: &'a [u8], usuario: Option<&[u8]>, fotos: &'a [u8]) -> Result<Doc<'a>, String> {
    // Directorio de objetos: de la última edición hacia atrás; manda lo más nuevo.
    let mut edicion = usuario.map(|u| u32_(u, 16) as usize).filter(|&p| matches!(registro(w, p), Some((_, 0x0FF5, _))));
    if usuario.is_some_and(|u| u32_(u, 12) == 0xF3D1C4DF) {
        return Err(CIFRADO.into());
    }
    if edicion.is_none() {
        // Sin usuario actual válido: la última edición que haya en el flujo.
        let mut p = 0;
        for _ in 0..1_000_000 {
            let Some((_, t, d)) = registro(w, p) else { break };
            if t == 0x0FF5 {
                edicion = Some(p);
            }
            p = p.saturating_add(8 + d.len());
        }
    }
    let mut p = edicion.ok_or("La presentación está dañada: no se encuentra su índice.")?;
    let mut objetos: HashMap<u32, u32> = HashMap::new();
    let mut doc_id = None;
    for _ in 0..256 {
        let Some((_, 0x0FF5, d)) = registro(w, p) else { break };
        if d.len() >= 32 && u32_(d, 28) != 0 {
            return Err(CIFRADO.into());
        }
        doc_id.get_or_insert(u32_(d, 16));
        if let Some((_, 0x1772, dir)) = registro(w, u32_(d, 12) as usize) {
            let mut i = 0;
            while i + 4 <= dir.len() {
                let e = u32_(dir, i);
                let (id, n) = (e & 0xF_FFFF, (e >> 20) as usize);
                for k in 0..n {
                    let o = u32_(dir, i + 4 + 4 * k);
                    objetos.entry(id + k as u32).or_insert(o);
                }
                i += 4 + 4 * n;
            }
        }
        let antes = u32_(d, 8) as usize;
        if antes == 0 || antes >= p {
            break;
        }
        p = antes;
    }
    let obj = |id: u32| objetos.get(&id).and_then(|&o| registro(w, o as usize));
    let Some((_, 0x03E8, docu)) = doc_id.and_then(obj) else {
        return Err("La presentación está dañada o es de una versión anterior a PowerPoint 97.".into());
    };
    let mut d = Doc { ancho: 9_144_000, alto: 6_858_000, fuentes: vec![], blips: vec![], fotos, patrones: vec![], diapos: vec![], avisos: vec![] };
    if let Some(a) = hijo(docu, 0x03E9) {
        let (x, y) = (i32_(a, 0) as i64, i32_(a, 4) as i64);
        if (100..=1_000_000).contains(&x) && (100..=1_000_000).contains(&y) {
            d.ancho = (x as f64 * EMU) as i64;
            d.alto = (y as f64 * EMU) as i64;
        }
    }
    let mut base = estilos_vacios();
    if let Some(env) = hijo(docu, 0x03F2) {
        if let Some(f) = hijo(env, 0x07D5) {
            d.fuentes = hijos(f).filter(|h| h.1 == 0x0FB7).map(|h| crate::lectura::utf16(&h.2[..h.2.len().min(64)]).trim_end_matches('\0').split('\0').next().unwrap_or("").to_string()).collect();
        }
        for (i, t, x) in hijos(env) {
            if t == 0x0FA3 {
                leer_estilo(&mut base, i, x);
            }
        }
    }
    let mut defecto = Props::default();
    if let Some(dgg) = hijo(docu, 0x040B).and_then(|g| hijo(g, 0xF000)) {
        for (i, t, x) in hijos(dgg) {
            if t == 0xF001 {
                d.blips = hijos(x).filter(|h| h.1 == 0xF007).map(|h| (if h.2.len() >= 36 { u32_(h.2, 28) } else { u32::MAX }, h.2)).collect();
            } else if t == 0xF00B {
                defecto.leer(i, x);
            }
        }
    }
    // Listas de diapositivas, patrones y notas: (objeto, identificador, textos de esquema).
    let mut listas: [Vec<(u32, u32, Vec<Texto>)>; 3] = Default::default();
    for (i, t, x) in hijos(docu) {
        if t != 0x0FF0 || i > 2 {
            continue;
        }
        let l = &mut listas[i as usize];
        let mut regs = hijos(x).peekable();
        while let Some((_, t, a)) = regs.next() {
            if t != 0x03F3 || l.len() >= MAX_DIAPOSITIVAS {
                continue;
            }
            let mut propios = vec![];
            while let Some(r) = regs.next_if(|r| r.1 != 0x03F3) {
                propios.push(r);
            }
            l.push((u32_(a, 0), u32_(a, 12), textos(propios.into_iter())));
        }
    }
    let mut ctx = Contexto { defecto, avisos: vec![], formas: 0 };
    for (obj_id, id, _) in &listas[1] {
        let Some((_, t, c)) = obj(*obj_id) else { continue };
        if t != 0x03F8 && t != 0x03EE {
            continue;
        }
        let mut estilos = base.clone();
        for (i, t, x) in hijos(c) {
            if t == 0x0FA3 {
                leer_estilo(&mut estilos, i, x);
            }
        }
        let mut p = Patron { id: *id, estilos, esquema: esquema(c).unwrap_or(ESQUEMA), formas: vec![], fondo: Relleno::Color(0xFFFFFF) };
        let (formas, fondo) = ctx.dibujo(c, &[], true);
        p.formas = formas;
        if let Some(f) = fondo {
            p.fondo = f;
        }
        d.patrones.push(p);
    }
    if d.patrones.is_empty() {
        d.patrones.push(Patron { id: 0, estilos: base, esquema: ESQUEMA, formas: vec![], fondo: Relleno::Color(0xFFFFFF) });
    }
    // Notas por el identificador de su diapositiva.
    let mut notas: HashMap<u32, String> = HashMap::new();
    for (obj_id, _, txt) in &listas[2] {
        let Some((_, 0x03F0, c)) = obj(*obj_id) else { continue };
        let diapo = hijo(c, 0x03F1).map_or(0, |a| u32_(a, 0));
        let (formas, _) = ctx.dibujo(c, txt, false);
        let t: Vec<String> = formas.iter().filter(|f| f.marcador == Some(0x0C) || f.texto.as_ref().is_some_and(|t| t.tipo == 2)).filter_map(|f| f.texto.as_ref()).map(|t| plano(&t.chars)).filter(|t| !t.is_empty()).collect();
        if !t.is_empty() {
            notas.insert(diapo, t.join("\n"));
        }
    }
    for (obj_id, id, txt) in &listas[0] {
        let Some((_, 0x03EE, c)) = obj(*obj_id) else {
            aviso(&mut ctx.avisos, "alguna diapositiva está dañada");
            continue;
        };
        let atomo = hijo(c, 0x03EF).unwrap_or(&[]);
        let banderas = u16_(atomo, 20);
        let patron = d.patrones.iter().position(|p| p.id == u32_(atomo, 12)).unwrap_or(0);
        let esq = if banderas & 2 != 0 { None } else { esquema(c) }.unwrap_or(d.patrones[patron].esquema);
        let (formas, fondo) = ctx.dibujo(c, txt, true);
        let oculta = hijo(c, 0x03F9).is_some_and(|s| s.get(10).is_some_and(|b| b & 4 != 0));
        d.diapos.push(Diapo {
            patron,
            esquema: esq,
            formas,
            fondo: if banderas & 4 != 0 { None } else { fondo },
            oculta,
            ver_patron: banderas & 1 != 0 || atomo.is_empty(),
            notas: notas.remove(id).unwrap_or_default(),
        });
    }
    if ctx.formas >= MAX_FORMAS {
        aviso(&mut ctx.avisos, "la presentación tiene demasiadas formas: no se ven todas");
    }
    d.avisos = ctx.avisos;
    Ok(d)
}

fn plano(c: &[u16]) -> String {
    char::decode_utf16(c.iter().map(|&c| if c == 13 || c == 11 { 10 } else { c })).map(|c| c.unwrap_or('\u{FFFD}')).collect::<String>().trim().to_string()
}

struct Contexto {
    defecto: Props,
    avisos: Vec<String>,
    formas: usize,
}

/// Transformación afín de coordenadas de grupo a EMU de la diapositiva.
#[derive(Clone, Copy)]
struct Tr {
    ox: f64,
    sx: f64,
    oy: f64,
    sy: f64,
}

impl Contexto {
    /// Formas y fondo del dibujo de una diapositiva, patrón o notas. `esquema_txt`: los textos
    /// guardados aparte (OutlineTextRefAtom apunta a ellos).
    fn dibujo(&mut self, c: &[u8], esquema_txt: &[Texto], avisar: bool) -> (Vec<Forma>, Option<Relleno>) {
        let mut v = vec![];
        let mut fondo = None;
        let Some(dg) = hijo(c, 0x040C).and_then(|p| hijo(p, 0xF002)) else { return (v, fondo) };
        for (_, t, x) in hijos(dg) {
            if t == 0xF003 {
                self.grupo(x, Tr { ox: 0., sx: EMU, oy: 0., sy: EMU }, esquema_txt, 0, &mut v, avisar);
            } else if t == 0xF004 {
                // La forma del fondo va suelta en el dibujo.
                let mut f = Forma::default();
                let mut p = self.defecto;
                if self.forma(x, &mut p, &mut f, None, esquema_txt, avisar).1 {
                    fondo = Some(match p.relleno_tipo {
                        Some(2 | 3) => p.relleno_imagen.map_or(Relleno::Nada, Relleno::Imagen),
                        _ => p.relleno_color.map_or(Relleno::Color(0xFFFFFF), Relleno::Color),
                    });
                }
            }
        }
        (v, fondo)
    }

    fn grupo(&mut self, g: &[u8], tr: Tr, txt: &[Texto], nivel: usize, v: &mut Vec<Forma>, avisar: bool) {
        if nivel > MAX_NIVEL {
            return;
        }
        let mut primero = true;
        let mut tr_hijos = tr;
        for (_, t, x) in hijos(g) {
            if self.formas >= MAX_FORMAS {
                return;
            }
            match t {
                0xF004 if primero => {
                    // La primera forma describe el grupo: su rectángulo propio y dónde va.
                    primero = false;
                    let Some(r) = hijo(x, 0xF009) else { continue };
                    let gr = [i32_(r, 0) as f64, i32_(r, 4) as f64, i32_(r, 8) as f64, i32_(r, 12) as f64];
                    let Some(a) = ancla(x) else { continue };
                    let (gw, gh) = (gr[2] - gr[0], gr[3] - gr[1]);
                    let (kx, ky) = (if gw != 0. { (a[2] - a[0]) / gw } else { 1. }, if gh != 0. { (a[3] - a[1]) / gh } else { 1. });
                    tr_hijos = Tr { ox: tr.ox + tr.sx * (a[0] - gr[0] * kx), sx: tr.sx * kx, oy: tr.oy + tr.sy * (a[1] - gr[1] * ky), sy: tr.sy * ky };
                }
                0xF004 => {
                    primero = false;
                    self.formas += 1;
                    let mut f = Forma::default();
                    let mut p = self.defecto;
                    if self.forma(x, &mut p, &mut f, Some(tr_hijos), txt, avisar).0 {
                        v.push(f);
                    }
                }
                0xF003 => {
                    primero = false;
                    self.grupo(x, tr_hijos, txt, nivel + 1, v, avisar);
                }
                _ => {}
            }
        }
    }

    /// Lee una forma. Devuelve (¿se dibuja?, ¿es el fondo?).
    fn forma(&mut self, x: &[u8], p: &mut Props, f: &mut Forma, tr: Option<Tr>, txt: &[Texto], avisar: bool) -> (bool, bool) {
        let mut banderas = 0;
        // Lo que dice la propia forma, aparte de lo heredado del dibujo.
        let mut propias = Props::default();
        let mut anclaje = None;
        for (i, t, d) in hijos(x) {
            match t {
                0xF00A => {
                    f.tipo = i;
                    banderas = u32_(d, 4);
                }
                0xF00B | 0xF122 => {
                    p.leer(i, d);
                    propias.leer(i, d);
                }
                0xF011 => {
                    if let Some(a) = hijo(d, 0x0BC3) {
                        f.marcador = a.get(4).copied();
                    }
                }
                0xF00D => {
                    let mut t = textos(hijos(d));
                    if let Some(r) = hijo(d, 0x0F9E) {
                        if let Some(x) = txt.get(u32_(r, 0) as usize) {
                            t.push(x.clone());
                        }
                    }
                    f.texto = t.into_iter().next();
                }
                0xF010 | 0xF00F => anclaje = ancla(x),
                0xF00E => {
                    if avisar {
                        aviso(&mut self.avisos, "los objetos incrustados (OLE) no se ven");
                    }
                }
                _ => {}
            }
        }
        if banderas & 0x400 != 0 {
            return (false, true);
        }
        if banderas & 0x8 != 0 || banderas & 0x1 != 0 {
            return (false, false);
        }
        let (Some(a), Some(tr)) = (anclaje, tr) else { return (false, false) };
        let (x0, y0) = (tr.ox + tr.sx * a[0], tr.oy + tr.sy * a[1]);
        let (x1, y1) = (tr.ox + tr.sx * a[2], tr.oy + tr.sy * a[3]);
        f.x = x0.min(x1) as i64;
        f.y = y0.min(y1) as i64;
        f.w = (x1 - x0).abs() as i64;
        f.h = (y1 - y0).abs() as i64;
        f.voltea = (banderas & 0x40 != 0, banderas & 0x80 != 0);
        if let Some(g) = p.giro {
            let grados = (g as f64 / 65536.).rem_euclid(360.);
            // Entre 45 y 135 grados (y su opuesto) el ancla se guarda ya girada.
            if (45. ..135.).contains(&grados) || (225. ..315.).contains(&grados) {
                let (cx, cy) = (f.x + f.w / 2, f.y + f.h / 2);
                std::mem::swap(&mut f.w, &mut f.h);
                f.x = cx - f.w / 2;
                f.y = cy - f.h / 2;
            }
            f.giro = (grados * 60000.) as i32;
        }
        // Marcadores y cuadros de texto no se rellenan si no lo dicen; el resto, como OfficeArt.
        let vacio = f.marcador.is_some() || f.tipo == 202 || f.tipo == 75;
        let relleno = propias.relleno.unwrap_or(!vacio && p.relleno.unwrap_or(true));
        let tipo_relleno = p.relleno_tipo.unwrap_or(0);
        f.relleno = if !relleno {
            Relleno::Nada
        } else if matches!(tipo_relleno, 2 | 3) {
            p.relleno_imagen.map_or(Relleno::Nada, Relleno::Imagen)
        } else {
            if tipo_relleno >= 4 && avisar {
                aviso(&mut self.avisos, "los degradados se ven como color liso");
            }
            Relleno::Color(p.relleno_color.unwrap_or(0xFFFFFF))
        };
        if propias.linea.unwrap_or(!vacio && p.linea.unwrap_or(true)) {
            f.linea = Some((p.linea_color.unwrap_or(0), p.linea_ancho.unwrap_or(9525) as i64));
        }
        if f.tipo == 75 {
            f.imagen = p.imagen;
        }
        f.ancla = p.ancla.unwrap_or(if f.texto.as_ref().is_some_and(|t| t.tipo == 0 || t.tipo == 6) { 1 } else { 0 });
        let m = [91440, 45720, 91440, 45720];
        for k in 0..4 {
            f.margenes[k] = p.margenes[k].map_or(m[k], |v| v as i64);
        }
        f.sin_ajuste = p.ajuste == Some(2);
        if f.tipo == 0 && avisar && f.texto.is_none() {
            aviso(&mut self.avisos, "las formas libres se ven como rectángulos");
        }
        (true, false)
    }
}

/// Ancla de una forma: [izquierda, arriba, derecha, abajo] en las unidades de su grupo.
fn ancla(x: &[u8]) -> Option<[f64; 4]> {
    for (_, t, d) in hijos(x) {
        match (t, d.len()) {
            (0xF010, 8) => {
                let v = |i| u16_(d, i) as i16 as f64;
                return Some([v(2), v(0), v(4), v(6)]);
            }
            (0xF010, 16..) => {
                let v = |i| i32_(d, i) as f64;
                return Some([v(4), v(0), v(8), v(12)]);
            }
            (0xF00F, 16..) => {
                let v = |i| i32_(d, i) as f64;
                return Some([v(0), v(4), v(8), v(12)]);
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn propiedades_de_texto() {
        // Párrafo centrado de 5 caracteres y un tramo en negrita de 16 puntos.
        let mut d = vec![];
        d.extend(5u32.to_le_bytes());
        d.extend(0u16.to_le_bytes());
        d.extend(0x800u32.to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend(5u32.to_le_bytes());
        d.extend(0x2_0001u32.to_le_bytes());
        d.extend(1u16.to_le_bytes());
        d.extend(16u16.to_le_bytes());
        let mut t = Texto { chars: "Hola".encode_utf16().collect(), ..Default::default() };
        estilo_texto(&mut t, &d);
        assert_eq!(t.pf.len(), 1);
        assert_eq!(t.pf[0].2.alin, Some(1));
        assert_eq!(t.cf[0].1.negrita, Some(true));
        assert_eq!(t.cf[0].1.tam, Some(16));
        // Esquema: índice 3 del esquema; RGB directo.
        let e = [0, 1, 2, 0x112233, 4, 5, 6, 7];
        assert_eq!(rgb(0x0800_0003, &e), Some(0x112233));
        assert_eq!(rgb(0x0033_2211, &e), Some(0x112233));
        assert_eq!(color_indice(0xFE33_2211), Some(0x33_2211));
    }

    #[test]
    fn rechaza_lo_que_no_es() {
        assert!(a_pptx(b"hola").is_err());
        assert!(leer(&[0; 64], None, &[]).is_err());
    }
}
