//! OLE compound files (CFB) for the fuzzer: take the root streams out of one, write them back,
//! and break the container itself (header, FAT chains, directory entries).
use crate::mutate::{self, INTERESTING_32};
use crate::rng::Rng;
use binary::cfb::Cfb;

const SS: usize = 512;
const FREE: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;
const FAT_SECTOR: u32 = 0xFFFF_FFFD;

/// The streams directly under the root, in directory order, or `None` if it is not a CFB.
pub fn streams(b: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let c = Cfb::open(b).ok()?;
    let mut o = vec![];
    for i in c.children(0) {
        if c.entries[i].kind == 2 {
            o.push((c.entries[i].name.clone(), c.read(i)?.into_owned()));
        }
    }
    Some(o)
}

/// A version 3 compound file with `streams` in the root. Streams shorter than the mini stream
/// cutoff are padded to it, so that everything lives in the normal FAT.
pub fn write(streams: &[(String, Vec<u8>)]) -> Vec<u8> {
    let data: Vec<Vec<u8>> = streams
        .iter()
        .map(|(_, b)| {
            let mut v = b.clone();
            v.resize(v.len().max(4096).div_ceil(SS) * SS, 0);
            v
        })
        .collect();
    let n_dir = (streams.len() + 1).div_ceil(4);
    let n_data: usize = data.iter().map(|d| d.len() / SS).sum();
    // Each FAT sector maps 128 sectors, itself included.
    let mut n_fat = 1;
    while n_fat * 128 < n_fat + n_dir + n_data {
        n_fat += 1;
    }
    let n_fat = n_fat.min(109);
    let mut fat = vec![FREE; n_fat * 128];
    let mut set = |i: usize, v: u32| {
        if let Some(x) = fat.get_mut(i) {
            *x = v;
        }
    };
    for k in 0..n_fat {
        set(k, FAT_SECTOR);
    }
    let mut s = n_fat;
    let dir0 = s;
    let chain = |s: usize, n: usize, set: &mut dyn FnMut(usize, u32)| {
        for k in 0..n {
            set(s + k, if k + 1 < n { (s + k + 1) as u32 } else { END });
        }
    };
    chain(s, n_dir, &mut set);
    s += n_dir;
    let mut starts = vec![];
    for d in &data {
        let n = d.len() / SS;
        starts.push(s);
        chain(s, n, &mut set);
        s += n;
    }
    let mut h = vec![0u8; SS];
    h[..8].copy_from_slice(&binary::CFB_MAGIC);
    h[24..26].copy_from_slice(&0x3Eu16.to_le_bytes());
    h[26..28].copy_from_slice(&3u16.to_le_bytes());
    h[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    h[30..32].copy_from_slice(&9u16.to_le_bytes());
    h[32..34].copy_from_slice(&6u16.to_le_bytes());
    h[44..48].copy_from_slice(&(n_fat as u32).to_le_bytes());
    h[48..52].copy_from_slice(&(dir0 as u32).to_le_bytes());
    h[56..60].copy_from_slice(&4096u32.to_le_bytes());
    h[60..64].copy_from_slice(&END.to_le_bytes());
    h[68..72].copy_from_slice(&END.to_le_bytes());
    for k in 0..109 {
        let v = if k < n_fat { k as u32 } else { FREE };
        h[76 + 4 * k..80 + 4 * k].copy_from_slice(&v.to_le_bytes());
    }
    let mut o = h;
    for v in &fat {
        o.extend_from_slice(&v.to_le_bytes());
    }
    let mut dir = vec![0u8; n_dir * SS];
    let entry = |d: &mut [u8], name: &str, kind: u8, child: u32, right: u32, start: u32, size: u32| {
        let u: Vec<u16> = name.encode_utf16().take(31).collect();
        for (k, c) in u.iter().enumerate() {
            d[2 * k..2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
        d[64..66].copy_from_slice(&((u.len() as u16 + 1) * 2).to_le_bytes());
        d[66] = kind;
        d[67] = 1;
        d[68..72].copy_from_slice(&FREE.to_le_bytes());
        d[72..76].copy_from_slice(&right.to_le_bytes());
        d[76..80].copy_from_slice(&child.to_le_bytes());
        d[116..120].copy_from_slice(&start.to_le_bytes());
        d[120..124].copy_from_slice(&size.to_le_bytes());
    };
    let child = if streams.is_empty() { FREE } else { 1 };
    entry(&mut dir[..128], "Root Entry", 5, child, FREE, END, 0);
    for (k, (n, _)) in streams.iter().enumerate() {
        let right = if k + 1 < streams.len() { k as u32 + 2 } else { FREE };
        entry(&mut dir[(k + 1) * 128..(k + 2) * 128], n, 2, FREE, right, starts[k] as u32, streams[k].1.len().max(4096) as u32);
    }
    o.extend_from_slice(&dir);
    for d in &data {
        o.extend_from_slice(d);
    }
    o
}

fn put32(b: &mut [u8], i: usize, v: u32) {
    if let Some(s) = b.get_mut(i..i + 4) {
        s.copy_from_slice(&v.to_le_bytes());
    }
}
fn get32(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// A value for a sector number or a size: special marks, out of range, itself, a neighbour.
fn sector_value(r: &mut Rng, own: u32, total: u32) -> u32 {
    match r.below(6) {
        0 => *r.pick(&[FREE, END, FAT_SECTOR, 0xFFFF_FFFC, 0xFFFF_FFFA, 0xFFFF_FFF9]),
        1 => own,
        2 => r.below(total as usize + 2) as u32,
        3 => own.wrapping_add(1),
        _ => *r.pick(INTERESTING_32),
    }
}

/// Breaks the container in place: header fields, a FAT entry, a directory entry or the
/// DIFAT. The streams' bytes are left alone (other mutators take care of them).
pub fn mutate_raw(r: &mut Rng, b: &mut Vec<u8>) {
    if b.len() < SS {
        return mutate::bytes(r, b, &[]);
    }
    let ss = if get32(b, 30) & 0xFFFF == 12 { 4096 } else { SS };
    let total = (b.len() / ss) as u32;
    let sector_at = |n: u32| (n as usize + 1) * ss;
    match r.below(6) {
        // Header: sector shift, counts, first sectors, mini cutoff.
        0 => {
            let field = *r.pick(&[30usize, 32, 40, 44, 48, 56, 60, 64, 68, 72]);
            if field == 30 || field == 32 {
                let v = *r.pick(&[0u16, 1, 7, 9, 12, 15, 16, 31, 0xFFFF]);
                b[field..field + 2].copy_from_slice(&v.to_le_bytes());
            } else {
                let own = get32(b, field);
                put32(b, field, sector_value(r, own, total));
            }
        }
        // DIFAT entry in the header.
        1 => {
            let k = 76 + 4 * r.below(109);
            let own = get32(b, k);
            put32(b, k, sector_value(r, own, total));
        }
        // A FAT entry: loops, chains into the header or out of the file, early ends.
        2 => {
            let fat0 = get32(b, 76);
            if fat0 < total {
                let i = sector_at(fat0) + 4 * r.below(ss / 4);
                let own = (i - sector_at(fat0)) as u32 / 4;
                put32(b, i, sector_value(r, own, total));
            }
        }
        // A directory entry: kind, tree links, start and size.
        3 | 4 => {
            let d = get32(b, 48);
            if d < total {
                let e = sector_at(d) + 128 * r.below(ss / 128);
                let field = *r.pick(&[64usize, 66, 68, 72, 76, 116, 120, 124]);
                match field {
                    64 => {
                        let v = *r.pick(&[0u16, 1, 2, 63, 64, 65, 0xFFFF]);
                        if let Some(s) = b.get_mut(e + 64..e + 66) {
                            s.copy_from_slice(&v.to_le_bytes());
                        }
                    }
                    66 => {
                        if let Some(x) = b.get_mut(e + 66) {
                            *x = *r.pick(&[0u8, 1, 2, 3, 4, 5, 6, 0xFF]);
                        }
                    }
                    120 if r.one_in(2) => {
                        let v = *r.pick(&[0u32, 1, 4095, 4096, 4097, 0x7FFF_FFFF, 0xFFFF_FFFF]);
                        put32(b, e + 120, v);
                    }
                    _ => {
                        let own = get32(b, e + field);
                        let v = if field >= 68 && field <= 76 { *r.pick(&[0u32, 1, 2, 3, FREE, 0x7FFF_FFFF]) } else { sector_value(r, own, total) };
                        put32(b, e + field, v);
                    }
                }
            }
        }
        // Cut it, or append a stray sector.
        _ => {
            if r.one_in(2) {
                let n = SS + r.below(b.len() - SS + 1);
                b.truncate(n);
            } else {
                let mut s = vec![0u8; ss];
                for x in s.iter_mut() {
                    *x = r.next() as u8;
                }
                b.extend_from_slice(&s);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn streams_come_back() {
        let big: Vec<u8> = (0..70_000u32).map(|i| i as u8).collect();
        let v = vec![("Workbook".to_string(), b"hola".to_vec()), ("Otro".into(), big.clone())];
        let f = write(&v);
        let s = streams(&f).unwrap();
        assert_eq!(s.len(), 2);
        let w = s.iter().find(|x| x.0 == "Workbook").unwrap();
        assert_eq!(&w.1[..4], b"hola");
        assert!(s.iter().find(|x| x.0 == "Otro").unwrap().1 == big);
        let mut r = Rng::new(1);
        for _ in 0..300 {
            let mut g = f.clone();
            mutate_raw(&mut r, &mut g);
            let _ = streams(&g);
        }
    }
}
