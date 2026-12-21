//! OLE compound file container (CFB, [MS-CFB]): our own small reader, with limits.
//!
//! The `cfb` crate is not used because it brings dependencies (uuid, fnv) and writing support
//! we do not need; here we only read streams, and every sector chain is bounded against loops.
use std::borrow::Cow;

/// End of chain and free or special sectors: anything that does not point to a sector.
const END: u32 = 0xFFFF_FFFA;
const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    /// 1 storage, 2 stream, 5 root.
    pub kind: u8,
    start: u32,
    pub size: u64,
    left: u32,
    right: u32,
    child: u32,
}

pub struct Cfb<'a> {
    b: &'a [u8],
    ss: usize,
    fat: Vec<u32>,
    minifat: Vec<u32>,
    cut: u64,
    pub entries: Vec<Entry>,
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
    pub fn open(b: &'a [u8]) -> Result<Cfb<'a>, String> {
        let bad = |d: &str| format!("El archivo está dañado ({d}).");
        if b.len() < 512 || !b.starts_with(&crate::CFB_MAGIC) {
            return Err(bad("no es un contenedor de Office"));
        }
        let ss = match u16_(b, 30) {
            9 => 512,
            12 => 4096,
            _ => return Err(bad("tamaño de sector")),
        };
        let total = (b.len().saturating_sub(ss)).div_ceil(ss) as u32;
        let sector = |n: u32| -> Option<&[u8]> {
            let i = (n as usize).checked_add(1)?.checked_mul(ss)?;
            // The last sector may be short: read whatever is there.
            b.get(i..(i + ss).min(b.len())).filter(|s| !s.is_empty())
        };
        // DIFAT: 109 entries in the header and then a chain of sectors.
        let mut difat: Vec<u32> = (0..109).map(|k| u32_(b, 76 + 4 * k)).filter(|&s| s < END).collect();
        let mut s = u32_(b, 68);
        let mut seen = 0u32;
        while s < END {
            seen += 1;
            if seen > total {
                return Err(bad("cadena DIFAT en bucle"));
            }
            let Some(d) = sector(s) else { break };
            let n = ss / 4 - 1;
            difat.extend((0..n).map(|k| u32_(d, 4 * k)).filter(|&s| s < END));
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
            cut: u32_(b, 56).max(1) as u64,
            entries: vec![],
            mini: Default::default(),
        };
        let dir = c.string(u32_(b, 48), u64::MAX, false).ok_or_else(|| bad("directorio"))?;
        for e in dir.chunks_exact(128).take(MAX_ENTRIES) {
            let len = (u16_(e, 64) as usize).min(64);
            let name: Vec<u16> = (0..len / 2).map(|k| u16_(e, 2 * k)).take_while(|&c| c != 0).collect();
            c.entries.push(Entry {
                name: String::from_utf16_lossy(&name),
                kind: e[66],
                left: u32_(e, 68),
                right: u32_(e, 72),
                child: u32_(e, 76),
                start: u32_(e, 116),
                // In version 3 the high part may contain garbage.
                size: if ss == 512 { u32_(e, 120) as u64 } else { u32_(e, 120) as u64 | (u32_(e, 124) as u64) << 32 },
            });
        }
        if c.entries.first().is_none_or(|r| r.kind != 5) {
            return Err(bad("sin raíz"));
        }
        let mf = c.string(u32_(b, 60), u64::MAX, false).unwrap_or_default();
        c.minifat = mf.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(c)
    }

    /// Sectors (or mini sectors) of a chain, enough for `limit` bytes.
    fn chain(&self, begin: u32, limit: usize, mini: bool) -> Option<Vec<u32>> {
        let (table, ss) = if mini { (&self.minifat, 64) } else { (&self.fat, self.ss) };
        let mut chunks: Vec<u32> = vec![];
        let mut s = begin;
        // A chain never has more links than there are sectors: that is how loops are cut.
        while s < END && chunks.len() * ss < limit {
            if chunks.len() > table.len() {
                return None;
            }
            chunks.push(s);
            s = *table.get(s as usize)?;
        }
        Some(chunks)
    }

    /// Bytes of a sector chain, up to `size`. If the sectors are contiguous it does not copy.
    fn string(&self, begin: u32, size: u64, mini: bool) -> Option<Cow<'a, [u8]>> {
        let ss = if mini { 64 } else { self.ss };
        let limit = size.min(self.b.len() as u64) as usize;
        let chunks = self.chain(begin, limit, mini)?;
        if mini {
            let m = self.mini.get_or_init(|| {
                let r = &self.entries[0];
                self.string(r.start, r.size, false).map(|c| c.into_owned()).unwrap_or_default()
            });
            let mut o = Vec::with_capacity(limit.min(chunks.len() * 64));
            for t in chunks {
                let i = t as usize * 64;
                o.extend_from_slice(m.get(i..(i + 64).min(m.len()))?);
            }
            o.truncate(limit);
            return Some(Cow::Owned(o));
        }
        let pos = |t: u32| (t as usize + 1) * ss;
        let consecutive = chunks.windows(2).all(|w| w[1] == w[0] + 1);
        if consecutive && !chunks.is_empty() {
            let i = pos(chunks[0]);
            let f = (i + (chunks.len() * ss).min(limit)).min(self.b.len());
            return self.b.get(i..f).map(Cow::Borrowed);
        }
        let mut o = Vec::with_capacity(limit.min(chunks.len() * ss));
        for t in chunks {
            let i = pos(t);
            o.extend_from_slice(self.b.get(i..(i + ss).min(self.b.len()))?);
        }
        o.truncate(limit);
        Some(Cow::Owned(o))
    }

    /// Indices of the children of a storage, walking its tree without repeating nodes.
    pub fn children(&self, storage: usize) -> Vec<usize> {
        let mut o = vec![];
        let mut seen = vec![false; self.entries.len()];
        let mut stack = vec![self.entries.get(storage).map_or(u32::MAX, |e| e.child)];
        while let Some(i) = stack.pop() {
            let i = i as usize;
            if i >= self.entries.len() || seen[i] {
                continue;
            }
            seen[i] = true;
            o.push(i);
            stack.push(self.entries[i].left);
            stack.push(self.entries[i].right);
        }
        o
    }

    /// Child entry of the root with that name (case-insensitive, like OLE).
    pub fn find(&self, name: &str) -> Option<usize> {
        self.find_in(0, name)
    }
    pub fn find_in(&self, storage: usize, name: &str) -> Option<usize> {
        self.children(storage).into_iter().find(|&i| self.entries[i].name.eq_ignore_ascii_case(name))
    }

    /// Contents of a root stream.
    pub fn stream(&self, name: &str) -> Option<Cow<'a, [u8]>> {
        self.read(self.find(name)?)
    }
    pub fn read(&self, i: usize) -> Option<Cow<'a, [u8]>> {
        let e = self.entries.get(i).filter(|e| e.kind == 2)?;
        // A size larger than the file is a lie: it is cut to whatever is there.
        let size = e.size.min(self.b.len() as u64);
        if size == 0 {
            return Some(Cow::Borrowed(&[]));
        }
        self.string(e.start, size, e.size < self.cut)
    }

    /// Where in the file the bytes of a stream are, in order: those `read` gives, for changing
    /// them in place.
    pub fn places(&self, i: usize) -> Option<Vec<std::ops::Range<usize>>> {
        let e = self.entries.get(i).filter(|e| e.kind == 2)?;
        let mut left = e.size.min(self.b.len() as u64) as usize;
        let mini = e.size < self.cut;
        let root = &self.entries[0];
        let host = if mini { self.chain(root.start, root.size.min(self.b.len() as u64) as usize, false)? } else { vec![] };
        let mut o: Vec<std::ops::Range<usize>> = vec![];
        for s in self.chain(e.start, left, mini)? {
            let (start, n) = if mini {
                // The mini sector, inside a sector of the mini stream.
                let at = s as usize * 64;
                ((*host.get(at / self.ss)? as usize + 1) * self.ss + at % self.ss, 64)
            } else {
                ((s as usize + 1) * self.ss, self.ss)
            };
            let end = (start + n.min(left)).min(self.b.len());
            if start > end {
                return None;
            }
            left -= end - start;
            match o.last_mut() {
                Some(r) if r.end == start => r.end = end,
                _ => o.push(start..end),
            }
        }
        Some(o)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// Writes a minimal CFB (version 3) with streams in the root, for the tests.
    pub fn create(streams: &[(&str, &[u8])]) -> Vec<u8> {
        let ss = 512;
        // Everything goes to the normal FAT: streams are padded to 4096 so the mini stream is not used.
        let mut data: Vec<Vec<u8>> = vec![];
        for (_, b) in streams {
            let mut v = b.to_vec();
            v.resize(v.len().max(4096).div_ceil(ss) * ss, 0);
            data.push(v);
        }
        let n_dir = (streams.len() + 1).div_ceil(4);
        let n_data: usize = data.iter().map(|d| d.len() / ss).sum();
        let n_fat = (n_dir + n_data + 1).div_ceil(128);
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
        let mut starts = vec![];
        for d in &data {
            let n = d.len() / ss;
            starts.push(s);
            for k in 0..n {
                fat[s + k] = if k + 1 < n { (s + k + 1) as u32 } else { 0xFFFF_FFFE };
            }
            s += n;
        }
        let mut h = vec![0u8; 512];
        h[..8].copy_from_slice(&crate::CFB_MAGIC);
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
        let input = |d: &mut [u8], name: &str, kind: u8, child: u32, right: u32, begin: u32, size: u32| {
            let u: Vec<u16> = name.encode_utf16().collect();
            for (k, c) in u.iter().enumerate() {
                d[2 * k..2 * k + 2].copy_from_slice(&c.to_le_bytes());
            }
            d[64..66].copy_from_slice(&((u.len() as u16 + 1) * 2).to_le_bytes());
            d[66] = kind;
            d[68..72].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            d[72..76].copy_from_slice(&right.to_le_bytes());
            d[76..80].copy_from_slice(&child.to_le_bytes());
            d[116..120].copy_from_slice(&begin.to_le_bytes());
            d[120..124].copy_from_slice(&size.to_le_bytes());
        };
        let child = if streams.is_empty() { 0xFFFF_FFFF } else { 1 };
        input(&mut dir[..128], "Root Entry", 5, child, 0xFFFF_FFFF, 0xFFFF_FFFE, 0);
        for (k, (n, b)) in streams.iter().enumerate() {
            let right = if k + 1 < streams.len() { k as u32 + 2 } else { 0xFFFF_FFFF };
            let d = &mut dir[(k + 1) * 128..(k + 2) * 128];
            input(d, n, 2, 0xFFFF_FFFF, right, starts[k] as u32, b.len().max(4096) as u32);
            // Real size: the padding up to 4096 shows in the data, not in the entry.
            d[120..124].copy_from_slice(&(b.len().max(4096) as u32).to_le_bytes());
        }
        o.extend_from_slice(&dir);
        for d in &data {
            o.extend_from_slice(d);
        }
        o
    }

    use super::*;
    #[test]
    fn reads_streams_and_survives_loops() {
        let a: Vec<u8> = (0..5000u32).map(|i| i as u8).collect();
        let f = create(&[("Workbook", &a), ("Otro", b"hola")]);
        let c = Cfb::open(&f).unwrap();
        assert_eq!(&c.stream("workbook").unwrap()[..], &a[..]);
        assert_eq!(&c.stream("Otro").unwrap()[..4], b"hola");
        assert!(c.stream("Nada").is_none());
        let at: Vec<u8> = c.places(c.find("Workbook").unwrap()).unwrap().into_iter().flat_map(|r| f[r].to_vec()).collect();
        assert_eq!(at, a);
        // A chain that points to itself does not hang.
        let mut g = f.clone();
        let fat0 = 512;
        let begin = u32_(&g, 512 + 512 + 128 + 116) as usize;
        g[fat0 + 4 * begin..fat0 + 4 * begin + 4].copy_from_slice(&(begin as u32).to_le_bytes());
        let c = Cfb::open(&g).unwrap();
        let _ = c.stream("Workbook");
        // Broken headers: errors, not panics.
        for k in 0..600 {
            let mut h = f.clone();
            h[k % 512] ^= 0x5A;
            if let Ok(c) = Cfb::open(&h) {
                let _ = c.stream("Workbook");
            }
        }
    }
}
