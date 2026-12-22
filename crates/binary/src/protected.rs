//! Legacy files with a password to open: where the encryption header is and which bytes are
//! encrypted in each format ([MS-DOC] 2.2.6, [MS-XLS] 2.2.10, [MS-PPT] 2.3.7).
//!
//! The ciphers are in the `encryption` crate, behind `Cipher`. Every scheme keeps the length of
//! the data, so the decrypted file is a copy of the same compound file with those bytes
//! replaced in their sectors and the marks of encryption cleared: the readers take it as any
//! other. Offsets and sizes come from the file: they are checked, and no byte is visited more
//! than a fixed number of times.
use ooxml::light_sort::LightSort as _;
use crate::cfb::Cfb;
use crate::reading::{u16_, u32_};
use crate::{doc, ppt, xls, Kind};

/// The parameters of the encryption, as they are in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Header {
    /// XOR obfuscation: the key and the verifier of the password. Excel and Word transform the
    /// bytes in different ways (methods 1 and 2).
    Xor { key: u16, verifier: u16 },
    /// RC4: the `EncryptionVersionInfo` and what follows it.
    Rc4(Vec<u8>),
}

/// Turns encrypted bytes into plain ones, in place.
pub trait Cipher {
    /// `data` starts at byte `offset` of the keystream of `block`. With XOR obfuscation the
    /// block is always 0 and only `offset % 16` matters.
    fn apply(&mut self, block: u32, offset: usize, data: &mut [u8]);
}

/// A legacy file that needs a password.
#[derive(Debug, Clone)]
pub struct Protected {
    pub kind: Kind,
    pub header: Header,
}

const FIB_CLEAR: usize = 0x44;
const DOC_BLOCK: usize = 512;
const XLS_BLOCK: usize = 1024;
/// A header is 52 bytes, or some 200 with the name of the provider.
const MAX_HEADER: usize = 4096;

/// Which kind of legacy file it is, if it is one with a password to open.
pub fn kind(b: &[u8]) -> Option<Kind> {
    if !b.starts_with(&crate::CFB_MAGIC) {
        return None;
    }
    kind_of(&Cfb::open(b).ok()?)
}

fn kind_of(c: &Cfb) -> Option<Kind> {
    if let Some(i) = c.find("Workbook").or_else(|| c.find("Book")) {
        return xls::encrypted(&c.read(i)?).then_some(Kind::Sheet);
    }
    if let Some(i) = c.find("WordDocument") {
        return doc::encrypted(&c.read(i)?).then_some(Kind::Text);
    }
    (c.find("PowerPoint Document").is_some() && ppt::encrypted(c)).then_some(Kind::Presentation)
}

/// The encryption header of a file with a password; an error if it is broken.
pub fn open(b: &[u8]) -> Result<Protected, String> {
    let c = Cfb::open(b)?;
    let kind = kind_of(&c).ok_or("not an encrypted legacy file")?;
    let header = match kind {
        Kind::Sheet => xls_header(&c),
        Kind::Text => doc_header(&c),
        _ => ppt_header(&c),
    };
    Ok(Protected { kind, header: header.ok_or("encryption header")? })
}

/// The same file without its encryption, with the cipher for its header and a password
/// already verified.
pub fn decrypt(b: &[u8], p: &Protected, cipher: &mut dyn Cipher) -> Result<Vec<u8>, String> {
    let c = Cfb::open(b)?;
    let mut out = b.to_vec();
    let xor = matches!(p.header, Header::Xor { .. });
    let done = match p.kind {
        Kind::Sheet => sheet(&c, &mut out, cipher, xor),
        Kind::Text => text(&c, &mut out, cipher, xor),
        _ => slides(&c, &mut out, cipher),
    };
    done.ok_or("streams")?;
    Ok(out)
}

/// Contents of a stream to change, and its place in the file.
struct Stream {
    data: Vec<u8>,
    places: Vec<std::ops::Range<usize>>,
}
impl Stream {
    fn read(c: &Cfb, name: &str) -> Option<Stream> {
        let i = c.find(name)?;
        Some(Stream { data: c.read(i)?.into_owned(), places: c.places(i)? })
    }
    fn write(self, out: &mut [u8]) {
        let mut rest = &self.data[..];
        for r in self.places {
            let n = r.len().min(rest.len());
            if let Some(d) = out.get_mut(r.start..r.start + n) {
                d.copy_from_slice(&rest[..n]);
            }
            rest = &rest[n..];
        }
    }
}

/// `data` is at `pos` of a stream encrypted in blocks of `size` bytes.
fn blocks(cipher: &mut dyn Cipher, size: usize, mut pos: usize, mut data: &mut [u8]) {
    while !data.is_empty() {
        let n = (size - pos % size).min(data.len());
        let (a, b) = data.split_at_mut(n);
        cipher.apply((pos / size) as u32, pos % size, a);
        pos += n;
        data = b;
    }
}

// Excel.

const FILEPASS: u16 = 0x002F;
const BOUNDSHEET: u16 = 0x0085;

fn workbook(c: &Cfb) -> Option<&'static str> {
    ["Workbook", "Book"].into_iter().find(|n| c.find(n).is_some())
}

fn xls_header(c: &Cfb) -> Option<Header> {
    let w = c.stream(workbook(c)?)?;
    let biff8 = u16_(&w, 4) >= 0x0600;
    let (_, d) = xls::Records::new(&w).take(10_000).find(|r| r.0 == FILEPASS)?;
    let xor = |d: &[u8]| (d.len() >= 4).then(|| Header::Xor { key: u16_(d, 0), verifier: u16_(d, 2) });
    match u16_(d, 0) {
        _ if !biff8 => xor(d),
        0 => xor(d.get(2..)?),
        _ => Some(Header::Rc4(d.get(2..)?[..].iter().copied().take(MAX_HEADER).collect())),
    }
}

/// Records whose contents are always in the clear ([MS-XLS] 2.2.10).
fn clear_record(t: u16) -> bool {
    matches!(t, 0x0809 | FILEPASS | 0x00E1 | 0x0138 | 0x0194 | 0x0195 | 0x0196)
}

fn sheet(c: &Cfb, out: &mut [u8], cipher: &mut dyn Cipher, xor: bool) -> Option<()> {
    let mut s = Stream::read(c, workbook(c)?)?;
    let w = &mut s.data;
    let mut p = 0usize;
    let mut on = false;
    // Record headers are in the clear, so the walk does not depend on the password.
    while p + 4 <= w.len() {
        let (t, n) = (u16_(w, p), u16_(w, p + 2) as usize);
        let begin = p + 4;
        let Some(d) = w.get_mut(begin..begin + n) else { break };
        if t == FILEPASS {
            on = true;
            // An unknown record of the same size in its place: readers skip it.
            d.fill(0);
            w[p..p + 2].fill(0xEE);
        } else if on && !clear_record(t) {
            // The position of the sheet's stream stays readable for programs without the key.
            let k = if t == BOUNDSHEET { 4.min(n) } else { 0 };
            if k == n {
                // Nothing encrypted in it.
            } else if xor {
                cipher.apply(0, begin + n + k, &mut d[k..]);
            } else {
                blocks(cipher, XLS_BLOCK, begin + k, &mut d[k..]);
            }
        }
        p = begin + n;
    }
    s.write(out);
    Some(())
}

// Word.

fn table_name(w: &[u8]) -> &'static str {
    if u16_(w, 0x0A) & 0x0200 != 0 {
        "1Table"
    } else {
        "0Table"
    }
}

fn doc_header(c: &Cfb) -> Option<Header> {
    let w = c.stream("WordDocument")?;
    let key = u32_(&w, 0x0E);
    // The size of an RC4 header never reaches the high half, which holds the XOR key.
    if u16_(&w, 0x0A) & 0x8000 != 0 || key >> 16 != 0 {
        return Some(Header::Xor { key: (key >> 16) as u16, verifier: key as u16 });
    }
    let t = c.stream(table_name(&w))?;
    Some(Header::Rc4(t.get(..(key as usize).min(MAX_HEADER).min(t.len()))?.to_vec()))
}

fn text(c: &Cfb, out: &mut [u8], cipher: &mut dyn Cipher, xor: bool) -> Option<()> {
    let mut w = Stream::read(c, "WordDocument")?;
    let table = table_name(&w.data);
    let mut whole = |d: &mut [u8], from: usize| {
        let Some(d) = d.get_mut(from..) else { return };
        if xor {
            cipher.apply(0, from, d);
        } else {
            blocks(cipher, DOC_BLOCK, from, d);
        }
    };
    whole(&mut w.data, FIB_CLEAR);
    // fEncrypted, fObfuscated and lKey.
    *w.data.get_mut(0x0B)? &= !0x81;
    w.data.get_mut(0x0E..0x12)?.fill(0);
    w.write(out);
    for name in [table, "Data"] {
        if let Some(mut s) = Stream::read(c, name) {
            whole(&mut s.data, 0);
            s.write(out);
        }
    }
    Some(())
}

// PowerPoint.

fn ppt_header(c: &Cfb) -> Option<Header> {
    let w = c.stream("PowerPoint Document")?;
    let i = ppt::Index::read(&w, ppt::last_edit(c)?);
    let (_, t, d) = ppt::record(&w, *i.objects.get(&i.session?)? as usize)?;
    (t == ppt::CRYPT_SESSION).then(|| Header::Rc4(d[..d.len().min(MAX_HEADER)].to_vec()))
}

/// Where the encrypted objects start, in order and without repeating, each with the most it
/// can take: up to the next one.
fn regions(mut v: Vec<(usize, u32)>, len: usize) -> Vec<(usize, usize, u32)> {
    v.retain(|x| x.0 < len);
    v.light_sort();
    v.dedup_by_key(|x| x.0);
    (0..v.len()).map(|k| (v[k].0, v.get(k + 1).map_or(len, |n| n.0), v[k].1)).collect()
}

fn slides(c: &Cfb, out: &mut [u8], cipher: &mut dyn Cipher) -> Option<()> {
    let mut s = Stream::read(c, "PowerPoint Document")?;
    let w = &mut s.data;
    let index = ppt::Index::read(w, ppt::last_edit(c)?);
    let objects = index.objects.iter().filter(|o| Some(*o.0) != index.session).map(|(&id, &p)| (p as usize, id)).collect();
    for (a, b, id) in regions(objects, w.len()) {
        // The header is encrypted too: it tells how much there is.
        if b - a < 8 {
            continue;
        }
        cipher.apply(id, 0, &mut w[a..a + 8]);
        let end = (a + 8).saturating_add(u32_(w, a + 4) as usize).min(b);
        cipher.apply(id, 8, &mut w[a + 8..end]);
    }
    for &p in &index.edits {
        w.get_mut(p + 8 + 28..p + 8 + 32)?.fill(0);
    }
    if let Some(mut f) = Stream::read(c, "Pictures") {
        let places = ppt::picture_places(w, &index).into_iter().map(|p| (p as usize, 0)).collect();
        for (a, b, _) in regions(places, f.data.len()) {
            picture(&mut f.data[a..b], cipher);
        }
        f.write(out);
    }
    s.write(out);
    let mut u = Stream::read(c, "Current User")?;
    u.data.get_mut(12..16)?.copy_from_slice(&ppt::CLEAR_TOKEN.to_le_bytes());
    u.write(out);
    Some(())
}

/// A picture of `Pictures`: each of its fields is encrypted from the start of block 0.
fn picture(d: &mut [u8], cipher: &mut dyn Cipher) {
    let mut p = 0usize;
    let mut field = |d: &mut [u8], n: usize| {
        let end = p.saturating_add(n).min(d.len());
        cipher.apply(0, 0, &mut d[p..end]);
        p = end;
    };
    field(d, 8);
    let (vi, t) = (u16_(d, 0), u16_(d, 2));
    let end = (u32_(d, 4) as usize).saturating_add(8).min(d.len());
    let d = &mut d[..end];
    // One or two digests, as the instance says; then a tag, or the header of a metafile.
    for _ in 0..1 + (vi >> 4 & 1) {
        field(d, 16);
    }
    field(d, if matches!(t, 0xF01A..=0xF01C) { 34 } else { 1 });
    field(d, usize::MAX);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfb::tests::create;

    /// Writes down what it is asked for, and inverts the bytes.
    #[derive(Default)]
    struct Log(Vec<(u32, usize, usize)>);
    impl Cipher for Log {
        fn apply(&mut self, block: u32, offset: usize, data: &mut [u8]) {
            self.0.push((block, offset, data.len()));
            data.iter_mut().for_each(|b| *b = !*b);
        }
    }

    #[test]
    fn xls_spans() {
        let mut w = vec![0x09, 0x08, 4, 0, 0, 6, 5, 0];
        w.extend_from_slice(&[0x2F, 0, 6, 0, 0, 0, 0x34, 0x12, 0x78, 0x56]);
        w.extend_from_slice(&[0x85, 0, 6, 0, 1, 2, 3, 4, 5, 6]);
        w.extend_from_slice(&[0x3C, 0, 0, 8]);
        w.extend_from_slice(&[7; 2048]);
        w.extend_from_slice(&[0x0A, 0, 0, 0]);
        let f = create(&[("Workbook", &w)]);
        let p = open(&f).unwrap();
        assert_eq!((p.kind, p.header.clone()), (Kind::Sheet, Header::Xor { key: 0x1234, verifier: 0x5678 }));
        let mut l = Log::default();
        let o = decrypt(&f, &p, &mut l).unwrap();
        // The offset of XOR: the position plus the size of the record.
        assert_eq!(l.0, [(0, 22 + 6 + 4, 2), (0, 32 + 2048, 2048)]);
        assert_eq!(crate::kind(&o), Some(Kind::Sheet));
        let c = Cfb::open(&o).unwrap();
        assert_eq!(&c.stream("Workbook").unwrap()[22..28], &[1, 2, 3, 4, !5, !6]);
        // RC4: cut at every 1024 bytes of the stream.
        w[12] = 1;
        let f = create(&[("Workbook", &w)]);
        let p = open(&f).unwrap();
        let mut l = Log::default();
        decrypt(&f, &p, &mut l).unwrap();
        assert_eq!(l.0, [(0, 26, 2), (0, 32, 992), (1, 0, 1024), (2, 0, 32)]);
    }

    #[test]
    fn doc_spans() {
        let mut w = vec![0u8; 600];
        w[..4].copy_from_slice(&[0xEC, 0xA5, 0xC1, 0]);
        w[0x0B] = 0x03;
        w[0x0E] = 52;
        let f = create(&[("WordDocument", &w), ("1Table", &[1, 0, 1, 0, 9]), ("0Table", b"x")]);
        let p = open(&f).unwrap();
        assert!(matches!(&p.header, Header::Rc4(h) if h.len() == 52 && h[..5] == [1, 0, 1, 0, 9]));
        let mut l = Log::default();
        let o = decrypt(&f, &p, &mut l).unwrap();
        assert_eq!(l.0[..2], [(0, 0x44, 512 - 0x44), (1, 0, 512)]);
        assert_eq!(l.0.len(), 16);
        assert_eq!(crate::kind(&o), Some(Kind::Text));
    }

    #[test]
    fn regions_do_not_overlap() {
        assert_eq!(regions(vec![(50, 1), (10, 2), (10, 3), (200, 4)], 100), [(10, 50, 2), (50, 100, 1)]);
    }
}
