//! OLE compound file container (CFB, [MS-CFB]): our own small reader, with limits.
//!
//! The `cfb` crate is not used because it brings dependencies (uuid, fnv) and writing support
//! we do not need; here we only read streams, and every sector chain is bounded against loops.
use std::borrow::Cow;

/// End of chain and free or special sectors: anything that does not point to a sector.
const FIN: u32 = 0xFFFF_FFFA;
const MAX_ENTRADAS: usize = 100_000;

#[derive(Debug, Clone)]
pub struct Entrada {
    pub nombre: String,
    /// 1 storage, 2 stream, 5 root.
    pub tipo: u8,
    inicio: u32,
    pub tam: u64,
    izq: u32,
    der: u32,
    hijo: u32,
}

pub struct Cfb<'a> {
    b: &'a [u8],
    ss: usize,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    corte: u64,
    pub entradas: Vec<Entrada>,
    /// Mini stream (of the root), read when the first small stream is requested.
    mini: std::cell::OnceCell<Vec<u8>>,
}

fn u16_(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}
fn u32_(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

impl<'a> Cfb<'a> {
    pub fn abrir(b: &'a [u8]) -> Result<Cfb<'a>, String> {
        let mal = |d: &str| format!("El archivo está dañado ({d}).");
        if b.len() < 512 || !b.starts_with(&crate::FIRMA) {
            return Err(mal("no es un contenedor de Office"));
        }
        let ss = match u16_(b, 30) {
            9 => 512,
            12 => 4096,
            _ => return Err(mal("tamaño de sector")),
        };
        let total = (b.len().saturating_sub(ss)).div_ceil(ss) as u32;
        let sector = |n: u32| -> Option<&[u8]> {
            let i = (n as usize).checked_add(1)?.checked_mul(ss)?;
            // The last sector may be short: read whatever is there.
            b.get(i..(i + ss).min(b.len())).filter(|s| !s.is_empty())
        };
        // DIFAT: 109 entries in the header and then a chain of sectors.
        let mut difat: Vec<u32> = (0..109).map(|k| u32_(b, 76 + 4 * k)).filter(|&s| s < FIN).collect();
        let mut s = u32_(b, 68);
        let mut vistos = 0u32;
        while s < FIN {
            vistos += 1;
            if vistos > total {
                return Err(mal("cadena DIFAT en bucle"));
            }
            let Some(d) = sector(s) else { break };
            let n = ss / 4 - 1;
            difat.extend((0..n).map(|k| u32_(d, 4 * k)).filter(|&s| s < FIN));
            s = u32_(d, 4 * n);
        }
        let mut fat = Vec::with_capacity(difat.len() * ss / 4);
        for &d in difat.iter().take(total as usize + 1) {
            let Some(d) = sector(d) else { continue };
            fat.extend(d.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])));
        }
        let mut c = Cfb {
            b,
            ss,
            fat,
            minifat: vec![],
            corte: u32_(b, 56).max(1) as u64,
            entradas: vec![],
            mini: Default::default(),
        };
        let dir = c.cadena(u32_(b, 48), u64::MAX, false).ok_or_else(|| mal("directorio"))?;
        for e in dir.chunks_exact(128).take(MAX_ENTRADAS) {
            let largo = (u16_(e, 64) as usize).min(64);
            let nombre: Vec<u16> = (0..largo / 2).map(|k| u16_(e, 2 * k)).take_while(|&c| c != 0).collect();
            c.entradas.push(Entrada {
                nombre: String::from_utf16_lossy(&nombre),
                tipo: e[66],
                izq: u32_(e, 68),
                der: u32_(e, 72),
                hijo: u32_(e, 76),
                inicio: u32_(e, 116),
                // In version 3 the high part may contain garbage.
                tam: if ss == 512 { u32_(e, 120) as u64 } else { u32_(e, 120) as u64 | (u32_(e, 124) as u64) << 32 },
            });
        }
        if c.entradas.first().is_none_or(|r| r.tipo != 5) {
            return Err(mal("sin raíz"));
        }
        let mf = c.cadena(u32_(b, 60), u64::MAX, false).unwrap_or_default();
        c.minifat = mf.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(c)
    }

    /// Bytes of a sector chain, up to `tam`. If the sectors are contiguous it does not copy.
    fn cadena(&self, ini: u32, tam: u64, mini: bool) -> Option<Cow<'a, [u8]>> {
        let (tabla, ss) = if mini { (&self.minifat, 64) } else { (&self.fat, self.ss) };
        let limite = tam.min(self.b.len() as u64) as usize;
        let mut trozos: Vec<u32> = vec![];
        let mut s = ini;
        // A chain never has more links than there are sectors: that is how loops are cut.
        while s < FIN && trozos.len() * ss < limite {
            if trozos.len() > tabla.len() {
                return None;
            }
            trozos.push(s);
            s = *tabla.get(s as usize)?;
        }
        if mini {
            let m = self.mini.get_or_init(|| {
                let r = &self.entradas[0];
                self.cadena(r.inicio, r.tam, false).map(|c| c.into_owned()).unwrap_or_default()
            });
            let mut o = Vec::with_capacity(limite.min(trozos.len() * 64));
            for t in trozos {
                let i = t as usize * 64;
                o.extend_from_slice(m.get(i..(i + 64).min(m.len()))?);
            }
            o.truncate(limite);
            return Some(Cow::Owned(o));
        }
        let pos = |t: u32| (t as usize + 1) * ss;
        let seguidos = trozos.windows(2).all(|w| w[1] == w[0] + 1);
        if seguidos && !trozos.is_empty() {
            let i = pos(trozos[0]);
            let f = (i + (trozos.len() * ss).min(limite)).min(self.b.len());
            return self.b.get(i..f).map(Cow::Borrowed);
        }
        let mut o = Vec::with_capacity(limite.min(trozos.len() * ss));
        for t in trozos {
            let i = pos(t);
            o.extend_from_slice(self.b.get(i..(i + ss).min(self.b.len()))?);
        }
        o.truncate(limite);
        Some(Cow::Owned(o))
    }

    /// Indices of the children of a storage, walking its tree without repeating nodes.
    pub fn hijos(&self, almacen: usize) -> Vec<usize> {
        let mut o = vec![];
        let mut visto = vec![false; self.entradas.len()];
        let mut pila = vec![self.entradas.get(almacen).map_or(u32::MAX, |e| e.hijo)];
        while let Some(i) = pila.pop() {
            let i = i as usize;
            if i >= self.entradas.len() || visto[i] {
                continue;
            }
            visto[i] = true;
            o.push(i);
            pila.push(self.entradas[i].izq);
            pila.push(self.entradas[i].der);
        }
        o
    }

    /// Child entry of the root with that name (case-insensitive, like OLE).
    pub fn buscar(&self, nombre: &str) -> Option<usize> {
        self.buscar_en(0, nombre)
    }
    pub fn buscar_en(&self, almacen: usize, nombre: &str) -> Option<usize> {
        self.hijos(almacen).into_iter().find(|&i| self.entradas[i].nombre.eq_ignore_ascii_case(nombre))
    }

    /// Contents of a root stream.
    pub fn flujo(&self, nombre: &str) -> Option<Cow<'a, [u8]>> {
        self.leer(self.buscar(nombre)?)
    }
    pub fn leer(&self, i: usize) -> Option<Cow<'a, [u8]>> {
        let e = self.entradas.get(i).filter(|e| e.tipo == 2)?;
        // A size larger than the file is a lie: it is cut to whatever is there.
        let tam = e.tam.min(self.b.len() as u64);
        if tam == 0 {
            return Some(Cow::Borrowed(&[]));
        }
        self.cadena(e.inicio, tam, e.tam < self.corte)
    }
}

#[cfg(test)]
pub(crate) mod pruebas {
    /// Writes a minimal CFB (version 3) with streams in the root, for the tests.
    pub fn crear(flujos: &[(&str, &[u8])]) -> Vec<u8> {
        let ss = 512;
        // Everything goes to the normal FAT: streams are padded to 4096 so the mini stream is not used.
        let mut datos: Vec<Vec<u8>> = vec![];
        for (_, b) in flujos {
            let mut v = b.to_vec();
            v.resize(v.len().max(4096).div_ceil(ss) * ss, 0);
            datos.push(v);
        }
        let n_dir = (flujos.len() + 1).div_ceil(4);
        let n_datos: usize = datos.iter().map(|d| d.len() / ss).sum();
        let n_fat = (n_dir + n_datos + 1).div_ceil(128);
        let mut fat = vec![0xFFFF_FFFFu32; n_fat * 128];
        let mut s = 0usize;
        for k in 0..n_fat {
            fat[s + k] = 0xFFFF_FFFD;
        }
        s += n_fat;
        let dir0 = s;
        for k in 0..n_dir {
            fat[s + k] = if k + 1 < n_dir { (s + k + 1) as u32 } else { 0xFFFF_FFFE };
        }
        s += n_dir;
        let mut inicios = vec![];
        for d in &datos {
            let n = d.len() / ss;
            inicios.push(s);
            for k in 0..n {
                fat[s + k] = if k + 1 < n { (s + k + 1) as u32 } else { 0xFFFF_FFFE };
            }
            s += n;
        }
        let mut h = vec![0u8; 512];
        h[..8].copy_from_slice(&crate::FIRMA);
        h[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
        h[26..28].copy_from_slice(&3u16.to_le_bytes());
        h[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
        h[30..32].copy_from_slice(&9u16.to_le_bytes());
        h[32..34].copy_from_slice(&6u16.to_le_bytes());
        h[44..48].copy_from_slice(&(n_fat as u32).to_le_bytes());
        h[48..52].copy_from_slice(&(dir0 as u32).to_le_bytes());
        h[56..60].copy_from_slice(&4096u32.to_le_bytes());
        h[60..64].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
        h[68..72].copy_from_slice(&0xFFFF_FFFEu32.to_le_bytes());
        for k in 0..109 {
            let v = if k < n_fat { k as u32 } else { 0xFFFF_FFFF };
            h[76 + 4 * k..80 + 4 * k].copy_from_slice(&v.to_le_bytes());
        }
        let mut o = h;
        for v in &fat {
            o.extend_from_slice(&v.to_le_bytes());
        }
        let mut dir = vec![0u8; n_dir * ss];
        let entrada = |d: &mut [u8], nombre: &str, tipo: u8, hijo: u32, der: u32, ini: u32, tam: u32| {
            let u: Vec<u16> = nombre.encode_utf16().collect();
            for (k, c) in u.iter().enumerate() {
                d[2 * k..2 * k + 2].copy_from_slice(&c.to_le_bytes());
            }
            d[64..66].copy_from_slice(&((u.len() as u16 + 1) * 2).to_le_bytes());
            d[66] = tipo;
            d[68..72].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            d[72..76].copy_from_slice(&der.to_le_bytes());
            d[76..80].copy_from_slice(&hijo.to_le_bytes());
            d[116..120].copy_from_slice(&ini.to_le_bytes());
            d[120..124].copy_from_slice(&tam.to_le_bytes());
        };
        let hijo = if flujos.is_empty() { 0xFFFF_FFFF } else { 1 };
        entrada(&mut dir[..128], "Root Entry", 5, hijo, 0xFFFF_FFFF, 0xFFFF_FFFE, 0);
        for (k, (n, b)) in flujos.iter().enumerate() {
            let der = if k + 1 < flujos.len() { k as u32 + 2 } else { 0xFFFF_FFFF };
            let d = &mut dir[(k + 1) * 128..(k + 2) * 128];
            entrada(d, n, 2, 0xFFFF_FFFF, der, inicios[k] as u32, b.len().max(4096) as u32);
            // Real size: the padding up to 4096 shows in the data, not in the entry.
            d[120..124].copy_from_slice(&(b.len().max(4096) as u32).to_le_bytes());
        }
        o.extend_from_slice(&dir);
        for d in &datos {
            o.extend_from_slice(d);
        }
        o
    }

    use super::*;
    #[test]
    fn lee_flujos_y_resiste_bucles() {
        let a: Vec<u8> = (0..5000u32).map(|i| i as u8).collect();
        let f = crear(&[("Workbook", &a), ("Otro", b"hola")]);
        let c = Cfb::abrir(&f).unwrap();
        assert_eq!(&c.flujo("workbook").unwrap()[..], &a[..]);
        assert_eq!(&c.flujo("Otro").unwrap()[..4], b"hola");
        assert!(c.flujo("Nada").is_none());
        // A chain that points to itself does not hang.
        let mut g = f.clone();
        let fat0 = 512;
        let ini = u32_(&g, 512 + 512 + 128 + 116) as usize;
        g[fat0 + 4 * ini..fat0 + 4 * ini + 4].copy_from_slice(&(ini as u32).to_le_bytes());
        let c = Cfb::abrir(&g).unwrap();
        let _ = c.flujo("Workbook");
        // Broken headers: errors, not panics.
        for k in 0..600 {
            let mut h = f.clone();
            h[k % 512] ^= 0x5A;
            if let Ok(c) = Cfb::abrir(&h) {
                let _ = c.flujo("Workbook");
            }
        }
    }
}
