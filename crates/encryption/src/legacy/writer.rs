//! Encrypts legacy files, only for the tests and the seeds of the fuzzer (LibreOffice writes
//! just one of the schemes). RustyOffice never saves these formats. The layout is worked out
//! here on its own, not with the walk of `binary::protected` that it tests.
use ooxml::light_sort::LightSort as _;
use super::{single_byte, utf16, BlockKey, Rc4Info, XorKey};
use crate::cfb_writer::{self, Node};
use crate::primitives::{md5, Hash};
use binary::cfb::Cfb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Xor,
    /// Office binary RC4.
    Binary,
    /// RC4 CryptoAPI with this key size in bits (0 stands for 40).
    Api(u32),
}

const SALT: [u8; 16] = *b"salt for tests!!";
const VERIFIER: [u8; 16] = [7; 16];

fn u16_(b: &[u8], i: usize) -> usize {
    u16::from_le_bytes([b[i], b[i + 1]]) as usize
}
fn u32_(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize
}
fn put(b: &mut [u8], i: usize, v: usize) {
    b[i..i + 4].copy_from_slice(&(v as u32).to_le_bytes());
}

/// Header and keys of an RC4 scheme.
fn rc4(scheme: Scheme, password: &str) -> (Vec<u8>, BlockKey) {
    let bits = if let Scheme::Api(b) = scheme { Some(b) } else { None };
    let info = Rc4Info { api: bits.map(|b| if b == 0 { 5 } else { b as usize / 8 }), salt: SALT, verifier: vec![] };
    let key = info.key(&utf16(password)[0]);
    let mut v = VERIFIER.to_vec();
    v.extend_from_slice(&if bits.is_some() { Hash::Sha1.digest(&[&VERIFIER]) } else { md5(&[&VERIFIER]) });
    key.block(0).apply(&mut v);
    let mut h = vec![];
    let mut words = |w: &[u32]| w.iter().for_each(|x| h.extend_from_slice(&x.to_le_bytes()));
    if let Some(bits) = bits {
        words(&[0x0002_0004, 4, 34, 4, 0, 0x6801, 0x8004, bits, 1, 0, 0]);
        h.extend_from_slice(&[0, 0, 16, 0, 0, 0]);
        h.extend_from_slice(&SALT);
        h.extend_from_slice(&v[..16]);
        h.extend_from_slice(&[20, 0, 0, 0]);
        h.extend_from_slice(&v[16..]);
    } else {
        words(&[0x0001_0001]);
        h.extend_from_slice(&SALT);
        h.extend_from_slice(&v);
    }
    (h, key)
}

/// Encrypts `b[from..to]`, at its place in a stream with a key for each `size` bytes.
fn rc4_range(key: &BlockKey, size: usize, b: &mut [u8], from: usize, to: usize) {
    let mut p = from;
    while p < to {
        let end = ((p / size + 1) * size).min(to);
        let mut c = key.block((p / size) as u32);
        c.skip(p % size);
        c.apply(&mut b[p..end]);
        p = end;
    }
}

/// The legacy file `b` (valid, and without a password) encrypted. `None` if it is not one, or
/// the format does not have the scheme.
pub fn protect(b: &[u8], scheme: Scheme, password: &str) -> Option<Vec<u8>> {
    let c = Cfb::open(b).ok()?;
    let mut streams: Vec<(String, Vec<u8>)> = vec![];
    for i in c.children(0) {
        if c.entries[i].kind == 2 {
            streams.push((c.entries[i].name.clone(), c.read(i)?.into_owned()));
        }
    }
    let at = |v: &[(String, Vec<u8>)], n: &str| v.iter().position(|s| s.0 == n);
    if let Some(i) = at(&streams, "Workbook") {
        streams[i].1 = xls(&streams[i].1, scheme, password);
    } else if let Some(i) = at(&streams, "WordDocument") {
        doc(&mut streams, i, scheme, password)?;
    } else {
        let Scheme::Api(_) = scheme else { return None };
        ppt(&mut streams, scheme, password)?;
    }
    let nodes: Vec<Node> = streams.iter().map(|(n, d)| Node::Stream(n, d)).collect();
    Some(cfb_writer::write(&nodes))
}

fn xor_key(password: &str) -> XorKey {
    // In Windows-1252 when it can be.
    let p = single_byte(password);
    XorKey::new(&p[p.len() - 1])
}

fn xls(w: &[u8], scheme: Scheme, password: &str) -> Vec<u8> {
    let mut pass = vec![0x2F, 0, 0, 0];
    let (mut key, mut xor) = (None, None);
    if scheme == Scheme::Xor {
        let k = xor_key(password);
        pass.extend_from_slice(&[0, 0]);
        pass.extend_from_slice(&k.key.to_le_bytes());
        pass.extend_from_slice(&k.verifier.to_le_bytes());
        xor = Some(k);
    } else {
        let (h, k) = rc4(scheme, password);
        pass.extend_from_slice(&[1, 0]);
        pass.extend_from_slice(&h);
        key = Some(k);
    }
    pass[2] = (pass.len() - 4) as u8;
    let added = pass.len();
    // FILEPASS right after the first BOF.
    let first = 4 + u16_(w, 2);
    let mut o = w[..first].to_vec();
    o.extend_from_slice(&pass);
    o.extend_from_slice(&w[first..]);
    let mut p = first + added;
    while p + 4 <= o.len() && p + 4 + u16_(&o, p + 2) <= o.len() {
        let (t, n) = (u16_(&o, p), u16_(&o, p + 2));
        let (mut a, z) = (p + 4, p + 4 + n);
        if t == 0x85 {
            let pos = u32_(&o, a);
            put(&mut o, a, pos + added);
            a += 4;
        }
        if ![0x809, 0xE1].contains(&t) {
            if let Some(k) = &key {
                rc4_range(k, 1024, &mut o, a, z);
            }
            if let Some(k) = &xor {
                for i in a..z {
                    o[i] = o[i].rotate_left(5) ^ k.array[(i + n) % 16];
                }
            }
        }
        p = z;
    }
    o
}

fn doc(streams: &mut [(String, Vec<u8>)], main: usize, scheme: Scheme, password: &str) -> Option<()> {
    let table = if streams[main].1[0x0B] & 2 != 0 { "1Table" } else { "0Table" };
    let table = streams.iter().position(|s| s.0 == table)?;
    let data = streams.iter().position(|s| s.0 == "Data");
    streams[main].1[0x0B] |= 1;
    if scheme == Scheme::Xor {
        let k = xor_key(password);
        let w = &mut streams[main].1;
        w[0x0B] |= 0x80;
        put(w, 0x0E, (k.key as usize) << 16 | k.verifier as usize);
        for i in [Some(main), Some(table), data].into_iter().flatten() {
            let from = if i == main { 0x44 } else { 0 };
            for (p, x) in streams[i].1.iter_mut().enumerate().skip(from) {
                let y = *x ^ k.array[p % 16];
                if *x != 0 && y != 0 {
                    *x = y;
                }
            }
        }
        return Some(());
    }
    let (h, k) = rc4(scheme, password);
    // The header goes before the table: every position in it moves.
    let w = &mut streams[main].1;
    put(w, 0x0E, h.len());
    let lw = 0x22 + 2 * u16_(w, 0x20);
    let fc = lw + 2 + 4 * u16_(w, lw);
    for i in 0..u16_(w, fc) {
        let p = fc + 2 + 8 * i;
        if u32_(w, p + 4) != 0 {
            let v = u32_(w, p) + h.len();
            put(w, p, v);
        }
    }
    let n = w.len();
    rc4_range(&k, 512, w, 0x44, n);
    let t = &mut streams[table].1;
    let from = h.len();
    t.splice(0..0, h);
    let n = t.len();
    rc4_range(&k, 512, t, from, n);
    if let Some(d) = data.map(|i| &mut streams[i].1) {
        let n = d.len();
        rc4_range(&k, 512, d, 0, n);
    }
    Some(())
}

/// The presentation `b` (valid, with a single edit) with a password to modify.
pub fn ppt_to_modify(b: &[u8], password: &str) -> Option<Vec<u8>> {
    let c = Cfb::open(b).ok()?;
    let mut streams: Vec<(String, Vec<u8>)> = c.children(0).into_iter().filter(|&i| c.entries[i].kind == 2).filter_map(|i| Some((c.entries[i].name.clone(), c.read(i)?.into_owned()))).collect();
    let edit = u32_(&streams.iter().find(|s| s.0 == "Current User")?.1, 16);
    let w = &mut streams.iter_mut().find(|s| s.0 == "PowerPoint Document")?.1;
    let record = |head: u16, t: u16, d: &[u8]| [&head.to_le_bytes()[..], &t.to_le_bytes(), &(d.len() as u32).to_le_bytes(), d].concat();
    let text = |s: &str| s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect::<Vec<u8>>();
    // Before it, the atom of the author's rights, which is another string.
    let kept = [record(0x10, 0x0FBA, &text("Nadie")), record(0x30, 0x0FBA, &text(password))].concat();
    let tag = [record(0, 0x0FBA, &text("___PPT10")), record(0, 0x138B, &kept)].concat();
    let tags = record(0x0F, 0x1388, &record(0x0F, 0x138A, &tag));
    // Where the directory says that the document is.
    let (dir, id) = (u32_(w, edit + 8 + 12), u32_(w, edit + 8 + 16));
    let (mut p, end) = (dir + 8, dir + 8 + u32_(w, dir + 4));
    let place = loop {
        let (first, n) = (u32_(w, p) & 0xF_FFFF, u32_(w, p) >> 20);
        if (first..first + n).contains(&id) {
            break p + 4 + 4 * (id - first);
        }
        p += 4 + 4 * n;
        if p >= end {
            return None;
        }
    };
    let doc = u32_(w, place);
    let mut inside = w[doc + 8..doc + 8 + u32_(w, doc + 4)].to_vec();
    // In the list there is, or in a new one before the end of the document.
    let (mut p, mut list) = (0, None);
    while p + 8 <= inside.len() {
        match u16_(&inside, p + 2) {
            0x07D0 => {
                list = Some(p);
                break;
            }
            0x03EA => break,
            _ => p += 8 + u32_(&inside, p + 4),
        }
    }
    if let Some(p) = list {
        let n = u32_(&inside, p + 4);
        put(&mut inside, p + 4, n + tags.len());
        inside.splice(p + 8 + n..p + 8 + n, tags);
    } else {
        inside.splice(p..p, record(0x0F, 0x07D0, &tags));
    }
    let new = w.len();
    w.extend_from_slice(&record(0x0F, 0x03E8, &inside));
    put(w, place, new);
    let nodes: Vec<Node> = streams.iter().map(|(n, d)| Node::Stream(n, d)).collect();
    Some(cfb_writer::write(&nodes))
}

/// One edit with every object, and the header as one more.
fn ppt(streams: &mut [(String, Vec<u8>)], scheme: Scheme, password: &str) -> Option<()> {
    let find = |n: &str| streams.iter().position(|s| s.0 == n);
    let (main, user, photos) = (find("PowerPoint Document")?, find("Current User")?, find("Pictures"));
    let (h, k) = rc4(scheme, password);
    let edit = u32_(&streams[user].1, 16);
    let w = &mut streams[main].1;
    // The files of the tests have a single edit.
    let dir = u32_(w, edit + 8 + 12);
    let (mut p, end) = (dir + 8, dir + 8 + u32_(w, dir + 4));
    let mut objects = vec![];
    while p < end {
        let (id, n) = (u32_(w, p) & 0xF_FFFF, u32_(w, p) >> 20);
        objects.extend((0..n).map(|i| (id + i, u32_(w, p + 4 + 4 * i))));
        p += 4 + 4 * n;
    }
    let mut atom = w[edit + 8..edit + 36].to_vec();
    // The positions of the pictures, while they can be read.
    let doc = objects.iter().find(|o| o.0 == u32_(w, edit + 8 + 16))?.1;
    let mut pictures = vec![];
    let mut stack = vec![(doc, doc + 8 + u32_(w, doc + 4))];
    while let Some((mut p, end)) = stack.pop() {
        while p + 8 <= end {
            let (t, next) = (u16_(w, p + 2), p + 8 + u32_(w, p + 4));
            match t {
                0x03E8 | 0x040B | 0xF000 | 0xF001 => stack.push((p + 8, next)),
                0xF007 => pictures.push(u32_(w, p + 8 + 28)),
                _ => {}
            }
            p = next;
        }
    }
    let session = objects.iter().map(|o| o.0).max()? + 1;
    for &(id, p) in &objects {
        let end = p + 8 + u32_(w, p + 4);
        k.block(id as u32).apply(&mut w[p..end]);
    }
    let record = |w: &mut Vec<u8>, version: u8, t: u16, d: &[u8]| {
        let p = w.len();
        w.extend_from_slice(&[version, 0]);
        w.extend_from_slice(&t.to_le_bytes());
        w.extend_from_slice(&(d.len() as u32).to_le_bytes());
        w.extend_from_slice(d);
        p
    };
    objects.push((session, record(w, 0x0F, 0x2F14, &h)));
    // As PowerPoint does, one entry for each run of identifiers.
    objects.light_sort();
    let runs = objects.chunk_by(|a, b| a.0 + 1 == b.0);
    let list: Vec<u8> = runs.flat_map(|r| std::iter::once(r[0].0 | r.len() << 20).chain(r.iter().map(|o| o.1))).flat_map(|v| (v as u32).to_le_bytes()).collect();
    let dir = record(w, 0, 0x1772, &list);
    put(&mut atom, 8, 0);
    put(&mut atom, 12, dir);
    atom.extend_from_slice(&(session as u32).to_le_bytes());
    let edit = record(w, 0, 0x0FF5, &atom);
    let u = &mut streams[user].1;
    put(u, 12, 0xF3D1_C4DF);
    put(u, 16, edit);
    if let Some(d) = photos.map(|i| &mut streams[i].1) {
        pictures.light_sort();
        pictures.dedup();
        pictures.retain(|p| p + 8 <= d.len());
        for p in pictures {
            let (vi, t, end) = (u16_(d, p), u16_(d, p + 2), p + 8 + u32_(d, p + 4));
            let mut sizes = vec![8, 16];
            if vi >> 4 & 1 != 0 {
                sizes.push(16);
            }
            sizes.push(if (0xF01A..=0xF01C).contains(&t) { 34 } else { 1 });
            let mut p = p;
            for n in sizes {
                k.block(0).apply(&mut d[p..p + n]);
                p += n;
            }
            k.block(0).apply(&mut d[p..end]);
        }
    }
    Some(())
}
