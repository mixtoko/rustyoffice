//! Word 97-2003 (.doc) a DOCX.
//!
//! El texto sale de la tabla de piezas (CLX); las propiedades, de las páginas FKP de carácter y
//! párrafo, de la hoja de estilos y de las listas. Todo se lee una vez y se escribe un DOCX
//! mínimo que entienden `documento` y `maquetacion`.
pub(crate) mod imagen;
mod prop;
mod salida;

use crate::cfb::Cfb;
use crate::lectura::{u16_, u32_, utf16};
use crate::Resultado;
use prop::{Car, Par, Sec};

/// Caracteres como mucho en todo el documento (unos 300 MB de texto en UTF-16).
const MAX_TEXTO: usize = 150 << 20;

/// Traduce un .doc a DOCX en memoria.
pub fn a_docx(b: &[u8]) -> Resultado {
    if b.len() > crate::MAX_ARCHIVO {
        return Err("El archivo es demasiado grande para abrirlo con seguridad.".into());
    }
    let c = Cfb::abrir(b)?;
    let w = c.flujo("WordDocument").ok_or("No es un documento de Word: le falta el texto.")?;
    if cifrado(&w) {
        return Err(crate::CIFRADO.into());
    }
    let fib = Fib::leer(&w)?;
    let t = c
        .flujo(if fib.tabla1 { "1Table" } else { "0Table" })
        .ok_or("El documento de Word está dañado: le falta la tabla.")?;
    let data = c.flujo("Data");
    let d = Doc::leer(&w, &t, data.as_deref().unwrap_or(&[]), fib)?;
    salida::docx(&d)
}

/// ¿Está cifrado? Bit `fEncrypted` de la cabecera del FIB.
pub fn cifrado(w: &[u8]) -> bool {
    w.get(0x0B).is_some_and(|b| b & 1 != 0)
}

pub(crate) struct Fib {
    pub tabla1: bool,
    /// Caracteres del texto principal, notas al pie, cabeceras, comentarios, notas al final y
    /// cuadros de texto.
    pub ccp: [u32; 6],
    fclcb: Vec<(u32, u32)>,
}

impl Fib {
    fn leer(w: &[u8]) -> Result<Fib, String> {
        if u16_(w, 0) != 0xA5EC {
            return Err("No es un documento de Word válido.".into());
        }
        let nfib = u16_(w, 2);
        if nfib < 0x00C1 && nfib != 0 {
            return Err("Es un documento de Word 95 o anterior: Oficina solo abre los de Word 97 en adelante.".into());
        }
        let flags = u16_(w, 0x0A);
        // FibRgLw97: después de csw (2), fibRgW (28) y cslw (2).
        let lw = 0x22 + 2 * u16_(w, 0x20) as usize + 2;
        let l = |i: usize| u32_(w, lw + 4 * i);
        let ccp = [l(3), l(4), l(5), l(7), l(8), l(9)];
        let pos = lw + 4 * u16_(w, lw - 2) as usize;
        let n = u16_(w, pos) as usize;
        let fclcb = (0..n).map(|k| (u32_(w, pos + 2 + 8 * k), u32_(w, pos + 6 + 8 * k))).collect();
        Ok(Fib { tabla1: flags & 0x0200 != 0, ccp, fclcb })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Pieza {
    pub cp: u32,
    pub fin: u32,
    /// Posición en bytes del primer carácter dentro de WordDocument.
    pub fc: u32,
    pub ancho: u32,
    pub prm: u16,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Estilo {
    pub nombre: String,
    pub sti: u16,
    /// 1 párrafo, 2 carácter, 3 tabla, 4 lista.
    pub tipo: u8,
    pub base: Option<u16>,
    pub siguiente: Option<u16>,
    pub papx: Vec<u8>,
    pub chpx: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Nivel {
    pub inicio: i32,
    pub formato: u8,
    pub alineacion: u8,
    pub texto: String,
    pub sigue: u8,
    pub papx: Vec<u8>,
    pub chpx: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Lista {
    pub id: i32,
    pub niveles: Vec<Nivel>,
}

pub(crate) struct Doc<'a> {
    pub w: &'a [u8],
    pub data: &'a [u8],
    pub fib: Fib,
    pub texto: Vec<u16>,
    pub piezas: Vec<Pieza>,
    prc: Vec<&'a [u8]>,
    /// Tramos de carácter y de párrafo por posición (FC) en WordDocument, ordenados.
    chpx: Vec<(u32, u32, &'a [u8])>,
    papx: Vec<(u32, u32, u16, &'a [u8])>,
    pub estilos: Vec<Option<Estilo>>,
    pub fuente_defecto: u16,
    pub fuentes: Vec<String>,
    pub listas: Vec<Lista>,
    /// Listas en uso (LFO): identificador de su lista.
    pub lfo: Vec<i32>,
    /// Secciones: primer carácter, último y propiedades.
    pub secciones: Vec<(u32, u32, Sec)>,
    pub historias: Vec<(u32, u32)>,
    /// Notas: posición de la llamada en el texto y su texto, al pie y al final.
    pub notas: [Vec<(u32, (u32, u32))>; 2],
    pub pares: bool,
    pub tab: u16,
    pub avisos: Vec<String>,
}

fn trozo(t: &[u8], (fc, lcb): (u32, u32)) -> &[u8] {
    let i = fc as usize;
    t.get(i..i.saturating_add(lcb as usize).min(t.len())).unwrap_or(&[])
}

/// Lista de posiciones de 4 bytes (PLC sin datos).
fn posiciones(b: &[u8]) -> Vec<u32> {
    (0..b.len() / 4).map(|k| u32_(b, 4 * k)).collect()
}

/// PLC: `n+1` posiciones de 4 bytes y `n` datos de `tam` bytes.
fn plc(b: &[u8], tam: usize) -> (Vec<u32>, Vec<&[u8]>) {
    if b.len() < 4 {
        return (vec![], vec![]);
    }
    let n = (b.len() - 4) / (4 + tam);
    let cps = (0..=n).map(|k| u32_(b, 4 * k)).collect();
    let d = (0..n).map(|k| &b[4 * (n + 1) + tam * k..4 * (n + 1) + tam * (k + 1)]).collect();
    (cps, d)
}

impl<'a> Doc<'a> {
    pub(crate) fn fc(&self, i: usize) -> (u32, u32) {
        self.fib.fclcb.get(i).copied().unwrap_or((0, 0))
    }

    fn leer(w: &'a [u8], t: &'a [u8], data: &'a [u8], fib: Fib) -> Result<Doc<'a>, String> {
        let mut d = Doc {
            w,
            data,
            fib,
            texto: vec![],
            piezas: vec![],
            prc: vec![],
            chpx: vec![],
            papx: vec![],
            estilos: vec![],
            fuente_defecto: 0,
            fuentes: vec![],
            listas: vec![],
            lfo: vec![],
            secciones: vec![],
            historias: vec![],
            notas: [vec![], vec![]],
            pares: false,
            tab: 720,
            avisos: vec![],
        };
        d.piezas(trozo(t, d.fc(33)))?;
        d.fkp(trozo(t, d.fc(12)), false);
        d.fkp(trozo(t, d.fc(13)), true);
        d.estilos(trozo(t, d.fc(1)));
        d.fuentes(trozo(t, d.fc(15)));
        d.listas(t);
        // Secciones.
        let (cps, seds) = plc(trozo(t, d.fc(6)), 12);
        for (k, s) in seds.iter().enumerate() {
            let mut sec = Sec::default();
            let fc = u32_(s, 2) as usize;
            if fc != 0xFFFF_FFFF {
                let n = u16_(w, fc) as usize;
                sec.aplicar(w.get(fc + 2..fc + 2 + n).unwrap_or(&[]));
            }
            d.secciones.push((cps[k], cps[k + 1], sec));
        }
        let texto = d.fib.ccp[0];
        if d.secciones.is_empty() {
            d.secciones.push((0, texto, Sec::default()));
        }
        // Cabeceras y pies: historias seguidas tras el texto y las notas al pie.
        // Posiciones del archivo: se suman sin desbordar (uno roto puede traer cualquier cosa).
        let base = texto.saturating_add(d.fib.ccp[1]);
        d.historias = posiciones(trozo(t, d.fc(11)))
            .windows(2).map(|v| (base.saturating_add(v[0]), base.saturating_add(v[1]))).collect();
        // Notas al pie y al final.
        for (k, (r, x, base)) in [(2, 3, texto), (46, 47, d.fib.ccp[..4].iter().fold(0u32, |a, b| a.saturating_add(*b)))].into_iter().enumerate() {
            let (refs, _) = plc(trozo(t, d.fc(r)), 2);
            let txt = posiciones(trozo(t, d.fc(x)));
            for (i, &cp) in refs.iter().take(refs.len().saturating_sub(1)).enumerate() {
                if let (Some(&a), Some(&b)) = (txt.get(i), txt.get(i + 1)) {
                    d.notas[k].push((cp, (base.saturating_add(a), base.saturating_add(b))));
                }
            }
        }
        let dop = trozo(t, d.fc(31));
        d.pares = dop.first().is_some_and(|b| b & 1 != 0);
        d.tab = Some(u16_(dop, 10)).filter(|t| (36..=4320).contains(t)).unwrap_or(720);
        if d.fib.ccp[3] > 0 {
            d.avisos.push("los comentarios no se traducen".into());
        }
        if d.fib.ccp[5] > 0 {
            d.avisos.push("los cuadros de texto no se traducen".into());
        }
        Ok(d)
    }

    fn piezas(&mut self, clx: &'a [u8]) -> Result<(), String> {
        let mal = || "El documento de Word está dañado: no se encuentra su texto.".to_string();
        let mut i = 0;
        let pcd = loop {
            match clx.get(i) {
                Some(1) => {
                    let n = u16_(clx, i + 1) as usize;
                    self.prc.push(clx.get(i + 3..i + 3 + n).unwrap_or(&[]));
                    i += 3 + n;
                }
                Some(2) => {
                    let n = u32_(clx, i + 1) as usize;
                    break clx.get(i + 5..(i + 5).saturating_add(n).min(clx.len())).ok_or_else(mal)?;
                }
                _ => return Err(mal()),
            }
        };
        let (cps, ds) = plc(pcd, 8);
        let mut total = 0usize;
        for (k, x) in ds.iter().enumerate() {
            let (cp, fin) = (cps[k], cps[k + 1]);
            if fin <= cp {
                continue;
            }
            let bruto = u32_(x, 2);
            let comprimido = bruto & 0x4000_0000 != 0;
            let fc = if comprimido { (bruto & 0x3FFF_FFFF) / 2 } else { bruto & 0x3FFF_FFFF };
            let ancho = if comprimido { 1 } else { 2 };
            total += (fin - cp) as usize;
            if total > MAX_TEXTO {
                return Err("El documento de Word es demasiado grande para abrirlo con seguridad.".into());
            }
            self.piezas.push(Pieza { cp, fin, fc, ancho, prm: u16_(x, 6) });
        }
        self.piezas.sort_by_key(|p| p.cp);
        let fin = self.piezas.last().map_or(0, |p| p.fin) as usize;
        self.texto = vec![0; fin];
        for p in &self.piezas {
            let n = (p.fin - p.cp) as usize;
            let ini = p.fc as usize;
            let dst = &mut self.texto[p.cp as usize..p.fin as usize];
            if p.ancho == 1 {
                let b = self.w.get(ini..ini + n).unwrap_or(&[]);
                for (d, &c) in dst.iter_mut().zip(b) {
                    *d = comprimido(c);
                }
            } else {
                let b = self.w.get(ini..ini + 2 * n).unwrap_or(&[]);
                for (d, c) in dst.iter_mut().zip(b.chunks_exact(2)) {
                    *d = u16::from_le_bytes([c[0], c[1]]);
                }
            }
        }
        Ok(())
    }

    /// Páginas FKP (512 bytes) de carácter (`par` falso) o de párrafo.
    fn fkp(&mut self, plcf: &[u8], par: bool) {
        let (_, pns) = plc(plcf, 4);
        let w = self.w;
        for pn in pns {
            let pn = (u32_(pn, 0) & 0x3F_FFFF) as usize;
            let Some(p) = w.get(pn * 512..pn * 512 + 512) else { continue };
            let n = p[511] as usize;
            let fcs: Vec<u32> = (0..=n).map(|k| u32_(p, 4 * k)).collect();
            for k in 0..n {
                let (a, b) = (fcs[k], fcs.get(k + 1).copied().unwrap_or(fcs[k]));
                if par {
                    let off = p.get(4 * (n + 1) + 13 * k).copied().unwrap_or(0) as usize * 2;
                    let (istd, g) = if off == 0 || off >= 511 {
                        (0, &[][..])
                    } else {
                        let cb = p[off] as usize;
                        let (ini, largo) = if cb == 0 { (off + 2, 2 * p.get(off + 1).copied().unwrap_or(0) as usize) } else { (off + 1, 2 * cb - 1) };
                        let x = p.get(ini..(ini + largo).min(511)).unwrap_or(&[]);
                        (u16_(x, 0), x.get(2..).unwrap_or(&[]))
                    };
                    self.papx.push((a, b, istd, g));
                } else {
                    let off = p.get(4 * (n + 1) + k).copied().unwrap_or(0) as usize * 2;
                    let g = if off == 0 || off >= 511 {
                        &[][..]
                    } else {
                        let cb = p[off] as usize;
                        p.get(off + 1..(off + 1 + cb).min(511)).unwrap_or(&[])
                    };
                    self.chpx.push((a, b, g));
                }
            }
        }
        self.chpx.sort_by_key(|x| x.0);
        self.papx.sort_by_key(|x| x.0);
    }

    fn estilos(&mut self, s: &[u8]) {
        let cb = u16_(s, 0) as usize;
        let shi = s.get(2..2 + cb).unwrap_or(&[]);
        let n = u16_(shi, 0) as usize;
        let base = u16_(shi, 2) as usize;
        self.fuente_defecto = u16_(shi, 12);
        let mut p = 2 + cb;
        for _ in 0..n.min(4096) {
            let largo = u16_(s, p) as usize;
            let st = s.get(p + 2..p + 2 + largo).unwrap_or(&[]);
            p += 2 + largo;
            if st.len() < 10 {
                self.estilos.push(None);
                continue;
            }
            let tipo = (u16_(st, 2) & 0xF) as u8;
            let b = u16_(st, 2) >> 4;
            let cupx = (u16_(st, 4) & 0xF) as usize;
            let sig = u16_(st, 4) >> 4;
            let mut i = base;
            let cch = u16_(st, i) as usize;
            let nombre = utf16(st.get(i + 2..i + 2 + 2 * cch).unwrap_or(&[]));
            i += 2 + 2 * cch + 2;
            let mut upx = vec![];
            for _ in 0..cupx {
                let n = u16_(st, i) as usize;
                upx.push(st.get(i + 2..i + 2 + n).unwrap_or(&[]));
                i += 2 + n + (n & 1);
            }
            let u = |k: usize| upx.get(k).copied().unwrap_or(&[]);
            let (papx, chpx) = match tipo {
                1 => (u(0).get(2..).unwrap_or(&[]), u(1)),
                2 => (&[][..], u(0)),
                3 => (u(1).get(2..).unwrap_or(&[]), u(2)),
                _ => (u(0).get(2..).unwrap_or(&[]), &[][..]),
            };
            self.estilos.push(Some(Estilo {
                nombre,
                sti: u16_(st, 0) & 0xFFF,
                tipo,
                base: (b != 0xFFF).then_some(b),
                siguiente: (sig != 0xFFF).then_some(sig),
                papx: papx.to_vec(),
                chpx: chpx.to_vec(),
            }));
        }
    }

    fn fuentes(&mut self, s: &[u8]) {
        let n = u16_(s, 0) as usize;
        let mut p = 4;
        for _ in 0..n {
            let Some(&cb) = s.get(p) else { break };
            let f = s.get(p + 1..p + 1 + cb as usize).unwrap_or(&[]);
            let nombre = utf16(f.get(39..).unwrap_or(&[]));
            self.fuentes.push(nombre.split('\0').next().unwrap_or("").to_string());
            p += 1 + cb as usize;
        }
    }

    fn listas(&mut self, t: &[u8]) {
        let (fc, lcb) = self.fc(73);
        let s = trozo(t, (fc, lcb));
        let n = u16_(s, 0) as usize;
        let mut ls: Vec<(i32, bool)> = vec![];
        for k in 0..n {
            let Some(x) = s.get(2 + 28 * k..30 + 28 * k) else { break };
            ls.push((u32_(x, 0) as i32, x[26] & 1 != 0));
        }
        // Los niveles van justo detrás de la tabla de listas, fuera de su tamaño.
        let mut p = fc as usize + 2 + 28 * ls.len();
        for (id, simple) in ls {
            let mut l = Lista { id, niveles: vec![] };
            for _ in 0..if simple { 1 } else { 9 } {
                let Some(v) = t.get(p..p + 28) else { break };
                let (cc, cp) = (v[24] as usize, v[25] as usize);
                p += 28;
                let papx = t.get(p..p + cp).unwrap_or(&[]).to_vec();
                p += cp;
                let chpx = t.get(p..p + cc).unwrap_or(&[]).to_vec();
                p += cc;
                let n = u16_(t, p) as usize;
                let texto = utf16(t.get(p + 2..p + 2 + 2 * n).unwrap_or(&[]));
                p += 2 + 2 * n;
                l.niveles.push(Nivel { inicio: u32_(v, 0) as i32, formato: v[4], alineacion: v[5] & 3, texto, sigue: v[15], papx, chpx });
            }
            self.listas.push(l);
        }
        let s = trozo(t, self.fc(74));
        let n = u32_(s, 0) as usize;
        for k in 0..n.min(s.len() / 16) {
            self.lfo.push(u32_(s, 4 + 16 * k) as i32);
        }
    }

    /// Posición en WordDocument del carácter `cp`.
    pub fn fc_de(&self, cp: u32) -> Option<(u32, &Pieza)> {
        let i = self.piezas.partition_point(|p| p.fin <= cp);
        let p = self.piezas.get(i).filter(|p| p.cp <= cp)?;
        Some((p.fc.saturating_add((cp - p.cp).saturating_mul(p.ancho)), p))
    }

    /// Tramos de igual formato de carácter en `[a, b)`: inicio, fin y grpprl (y el de la pieza).
    pub fn tramos(&self, a: u32, b: u32) -> Vec<(u32, u32, &'a [u8], &'a [u8])> {
        let mut o = vec![];
        let mut cp = a;
        while cp < b {
            let Some((fc, p)) = self.fc_de(cp) else { break };
            let prm = self.prm(p.prm);
            let i = self.chpx.partition_point(|x| x.1 <= fc);
            let (g, hasta) = match self.chpx.get(i).filter(|x| x.0 <= fc) {
                Some(x) => (x.2, x.1),
                None => (&[][..], self.chpx.get(i).map_or(u32::MAX, |x| x.0)),
            };
            // Fin del tramo: lo que acabe antes, la pieza o la propiedad.
            let resto = (hasta.saturating_sub(fc)).div_ceil(p.ancho);
            let fin = b.min(p.fin).min(cp.saturating_add(resto.max(1)));
            o.push((cp, fin, g, prm));
            cp = fin;
        }
        o
    }

    /// grpprl de una pieza (Prm1): índice en la lista de RgPrc.
    fn prm(&self, prm: u16) -> &'a [u8] {
        if prm & 1 == 1 {
            self.prc.get((prm >> 1) as usize).copied().unwrap_or(&[])
        } else {
            &[]
        }
    }

    /// Propiedades del párrafo que termina en `cp` (su marca).
    pub fn parrafo(&self, cp: u32) -> Par {
        let mut p = Par::default();
        if let Some((fc, pz)) = self.fc_de(cp) {
            let i = self.papx.partition_point(|x| x.1 <= fc);
            if let Some(x) = self.papx.get(i).filter(|x| x.0 <= fc) {
                p.estilo = x.2;
                p.aplicar(x.3);
            }
            p.aplicar(self.prm(pz.prm));
        }
        p
    }

    /// Propiedades de carácter de un estilo, con las de sus antecesores.
    pub fn car_estilo(&self, i: u16) -> Car {
        let mut cadena = vec![];
        let mut k = Some(i);
        while let Some(x) = k {
            if cadena.len() > 16 || cadena.contains(&x) {
                break;
            }
            let Some(Some(e)) = self.estilos.get(x as usize) else { break };
            cadena.push(x);
            k = e.base;
        }
        let mut c = Car::default();
        for x in cadena.iter().rev() {
            if let Some(Some(e)) = self.estilos.get(*x as usize) {
                let antes = c.conm;
                c.aplicar(&e.chpx);
                for (k, v) in c.conm.iter_mut().enumerate() {
                    *v = match *v {
                        prop::Conmuta::Contrario => {
                            if antes[k].sobre(false) {
                                prop::Conmuta::No
                            } else {
                                prop::Conmuta::Si
                            }
                        }
                        prop::Conmuta::Nada => antes[k],
                        v => v,
                    };
                }
            }
        }
        c
    }
}

/// Texto «comprimido» de Word: un byte por carácter, en Windows-1252.
fn comprimido(c: u8) -> u16 {
    match c {
        0x80..=0x9F => crate::lectura::cp1252(&[c]).chars().next().map_or(c as u16, |c| c as u16),
        c => c as u16,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn rechaza_lo_que_no_es() {
        assert!(a_docx(b"nada").is_err());
        let f = crate::cfb::pruebas::crear(&[("WordDocument", &[0u8; 600])]);
        assert!(a_docx(&f).is_err());
        let mut w = vec![0u8; 600];
        w[0] = 0xEC;
        w[1] = 0xA5;
        w[2] = 0x65;
        let f = crate::cfb::pruebas::crear(&[("WordDocument", &w)]);
        assert!(a_docx(&f).unwrap_err().contains("Word 95"));
    }
}
