//! Compression of the big parts of a package with several threads. The text of a sheet with
//! 100,000 rows or of a long document took most of the time of a save in one thread.
use crate::light_sort::LightSort as _;
use crate::Error;
use flate2::{Compress, Compression, FlushCompress, Status};

/// Text compressed by each thread at a time. Every piece starts without knowing the previous
/// one, so small pieces would compress worse; at this size it is under 1 %.
const PIECE: usize = 1 << 20;
/// From this size it is worth starting threads.
pub(crate) const LARGE: usize = 2 * PIECE;

/// Whether it would take the same after compressing it, as the photos: they took most of the time
/// of a save. It is seen in a few pieces of it.
pub(crate) fn is_compressed(b: &[u8]) -> bool {
    const SAMPLE: usize = 8 << 10;
    if b.len() < 8 * SAMPLE {
        return false;
    }
    let far = b.len() - SAMPLE;
    // The first one that gets smaller is enough: the text of a document does it at once.
    [far / 2, far / 5, far].iter().all(|i| deflate(&b[*i..][..SAMPLE], true, Compression::default()).is_some_and(|d| d.len() > SAMPLE / 100 * 95))
}

/// One piece as raw deflate, ended at a byte boundary so that the next can follow it.
fn deflate(b: &[u8], last: bool, level: Compression) -> Option<Vec<u8>> {
    let mut c = Compress::new(level, false);
    let flush = if last { FlushCompress::Finish } else { FlushCompress::Sync };
    let mut o = Vec::with_capacity(b.len() / 6 + 1024);
    loop {
        let r = c.compress_vec(&b[c.total_in() as usize..], &mut o, flush).ok()?;
        let read = c.total_in() as usize == b.len();
        if if last { r == Status::StreamEnd } else { read && o.len() < o.capacity() } {
            return Some(o);
        }
        o.reserve(o.capacity().max(1024));
    }
}

/// How many threads compress at once.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8)
}
/// The pieces compressed by several threads; the last one ends the text if `last`.
fn deflate_all(pieces: &[&[u8]], last: bool, level: Compression) -> Option<Vec<Vec<u8>>> {
    let threads = threads().min(pieces.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut v = vec![];
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(p) = pieces.get(i) else { return Some(v) };
            v.push((i, deflate(p, last && i + 1 == pieces.len(), level)?));
        }
    };
    if threads < 2 {
        return work().map(|v| v.into_iter().map(|x| x.1).collect());
    }
    let v: Option<Vec<_>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        hs.into_iter().map(|h| h.join().ok().flatten()).collect()
    });
    let mut v: Vec<(usize, Vec<u8>)> = v?.into_iter().flatten().collect();
    v.light_sort_by_key(|p| p.0);
    Some(v.into_iter().map(|x| x.1).collect())
}

/// A ZIP with only the part `name`, to be copied as it is into the package. `None` if something
/// fails or it is empty: then it is written the usual way.
pub(crate) fn single(name: &str, b: &[u8]) -> Option<Vec<u8>> {
    if b.is_empty() {
        return None;
    }
    let (parts, crc) = pieces(b)?;
    alone(name, parts, crc, b.len() as u64)
}
/// Something that is not empty, compressed in pieces that go one after another, and its checksum.
pub(crate) fn pieces(b: &[u8]) -> Option<(Vec<Vec<u8>>, u32)> {
    let pieces: Vec<&[u8]> = b.chunks(PIECE).collect();
    let mut crc = flate2::Crc::new();
    let parts = std::thread::scope(|s| {
        let h = s.spawn(|| deflate_all(&pieces, true, Compression::default()));
        crc.update(b);
        h.join().ok().flatten()
    });
    Some((parts?, crc.sum()))
}
/// The ZIP with a part already compressed.
fn alone(name: &str, parts: Vec<Vec<u8>>, crc: u32, size: u64) -> Option<Vec<u8>> {
    let len = u16::try_from(name.len()).ok()?;
    let packed: usize = parts.iter().map(Vec::len).sum();
    // What does not fit in the headers goes in an extra field.
    let wide = size.max(packed as u64) >= u32::MAX as u64;
    let short = |x: u64| if wide { u32::MAX } else { x as u32 };
    let mut extra = vec![];
    if wide {
        extra.extend([1, 0, 16, 0]);
        extra.extend(size.to_le_bytes());
        extra.extend((packed as u64).to_le_bytes());
    }
    // Fields common to the local header and the central directory: version, flags (UTF-8 name),
    // deflate, 1980-01-01, checksum, sizes, name length and that of the extra fields.
    let mut common = vec![if wide { 45 } else { 20 }, 0];
    common.extend((if name.is_ascii() { 0u16 } else { 0x800 }).to_le_bytes());
    common.extend([8, 0, 0, 0, 0x21, 0]);
    for x in [crc, short(packed as u64), short(size)] {
        common.extend(x.to_le_bytes());
    }
    common.extend(len.to_le_bytes());
    common.extend((extra.len() as u16).to_le_bytes());
    let mut z = Vec::with_capacity(packed + 2 * (name.len() + extra.len()) + 128);
    z.extend(b"PK\x03\x04");
    z.extend(&common);
    z.extend(name.as_bytes());
    z.extend(&extra);
    parts.into_iter().for_each(|p| z.extend(p));
    let directory = u32::try_from(z.len()).ok()?;
    z.extend(b"PK\x01\x02\x2D\x03");
    z.extend(&common);
    // No comment, first disk, no internal attributes, permissions rw-r--r--, header at zero.
    z.extend([0; 6]);
    z.extend((0o100644u32 << 16).to_le_bytes());
    z.extend([0; 4]);
    z.extend(name.as_bytes());
    z.extend(&extra);
    let end = u32::try_from(z.len()).ok()? - directory;
    z.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    z.extend(end.to_le_bytes());
    z.extend(directory.to_le_bytes());
    z.extend([0, 0]);
    Some(z)
}

/// A part that is compressed as it is made: the text of a sheet with a million rows takes many times what
/// the sheet does. What could not be read again is not made.
pub struct Packer {
    level: Compression,
    waiting: Vec<u8>,
    done: Vec<Vec<u8>>,
    /// The checksum of all of it, and its size.
    crc: flate2::Crc,
    size: u64,
    /// What reading it would leave.
    fuel: crate::Fuel,
}
/// So that it can be read, whatever comes at once and with what other parts have.
const MARGIN: u64 = 32 << 20;
/// What there is of each part is counted by pieces shorter than those that are read.
const LOOK: usize = 4 << 10;
/// What a [`Packer`] has made.
pub enum Packed {
    /// A short text, as it is.
    Text(Vec<u8>),
    /// A ZIP with that part and nothing else.
    Zip(Vec<u8>),
}
impl Default for Packer {
    fn default() -> Self {
        Packer::new(6)
    }
}
impl Packer {
    pub fn new(level: u32) -> Packer {
        Packer { level: Compression::new(level), waiting: vec![], done: vec![], crc: flate2::Crc::new(), size: 0, fuel: Default::default() }
    }
    /// How long the text is until now.
    pub fn len(&self) -> u64 {
        self.size + self.waiting.len() as u64
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// The checksum of ZIP of all the text.
    pub fn checksum(&self) -> u32 {
        let mut c = flate2::Crc::new();
        c.combine(&self.crc);
        c.update(&self.waiting);
        c.sum()
    }
    /// What [`crate::fingerprint_of`] says of it.
    pub fn fingerprint(&self) -> u64 {
        (self.checksum() as u64) << 32 | self.len() & 0xFFFF_FFFF
    }
    pub fn push(&mut self, mut b: &[u8]) -> Result<(), Error> {
        let most = threads() * PIECE;
        // The last piece waits for the end, that is marked in it.
        while self.waiting.len() + b.len() > most {
            let (now, rest) = b.split_at(most - self.waiting.len());
            self.waiting.extend_from_slice(now);
            b = rest;
            self.pack(false)?;
        }
        self.waiting.extend_from_slice(b);
        Ok(())
    }
    /// What `o` has goes after this.
    pub fn append(&mut self, mut o: Packer) -> Result<(), Error> {
        if o.done.is_empty() {
            return self.push(&o.waiting);
        }
        self.pack(false)?;
        self.done.append(&mut o.done);
        self.crc.combine(&o.crc);
        self.size += o.size;
        let (a, b, all) = (&mut self.fuel, &o.fuel, crate::Fuel::default());
        for (x, y, z) in [(&mut a.bytes, b.bytes, all.bytes), (&mut a.cells, b.cells, all.cells), (&mut a.tags, b.tags, all.tags)] {
            *x = x.saturating_sub(z - y);
        }
        self.push(&o.waiting)
    }
    fn pack(&mut self, last: bool) -> Result<(), Error> {
        let pieces: Vec<&[u8]> = if self.waiting.is_empty() && last { vec![&[]] } else { self.waiting.chunks(PIECE).collect() };
        let parts = deflate_all(&pieces, last, self.level).ok_or_else(|| Error::Write("deflate".into()))?;
        self.done.extend(parts);
        self.crc.update(&self.waiting);
        self.size += self.waiting.len() as u64;
        let fits = self.waiting.chunks(LOOK).all(|b| self.fuel.take(b));
        self.waiting.clear();
        if fits && self.fuel.bytes > MARGIN { Ok(()) } else { Err(Error::Write("El libro tendría demasiadas celdas: repártelas en varios archivos".into())) }
    }
    pub fn finish(mut self, name: &str) -> Result<Packed, Error> {
        if self.done.is_empty() && self.waiting.len() < LARGE {
            return Ok(Packed::Text(self.waiting));
        }
        self.pack(true)?;
        self.waiting = vec![];
        alone(name, self.done, self.crc.sum(), self.size).map(Packed::Zip).ok_or(Error::Large)
    }
}
impl std::fmt::Write for Packer {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.push(s.as_bytes()).map_err(|_| std::fmt::Error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::io::Read;

    #[test]
    fn pieces_come_back_as_one_part() {
        // Repeated text, noise that does not compress, and lengths at the edge of a piece.
        let mut x = 7u64;
        let mut noise = |n: usize| -> Vec<u8> {
            (0..n)
                .map(|_| {
                    x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                    (x >> 33) as u8
                })
                .collect()
        };
        assert!(!is_compressed(b"") && is_compressed(&noise(100_000)) && !is_compressed(&noise(100)));
        // A picture without compressing inside something else, and one that is only noise at the end.
        assert!(!is_compressed(&[noise(50_000), vec![0; 50_000]].concat()) && !is_compressed(&[vec![0; 50_000], noise(50_000)].concat()));
        let text = b"<c r=\"A1\"><v>12</v></c>".repeat(200_000);
        assert!(single("a", b"").is_none() && !is_compressed(&text));
        for b in [b"a".to_vec(), text[..PIECE].to_vec(), text[..PIECE + 1].to_vec(), text, noise(2 * PIECE), noise(3 * PIECE + 77)] {
            for name in ["xl/worksheets/sheet1.xml", "año/ñ.xml"] {
                let z = single(name, &b).unwrap();
                let mut z = zip::ZipArchive::new(Cursor::new(&z[..])).unwrap();
                let mut o = zip::ZipWriter::new(Cursor::new(vec![]));
                o.raw_copy_file(z.by_index_raw(0).unwrap()).unwrap();
                let mut z = zip::ZipArchive::new(o.finish().unwrap()).unwrap();
                let mut f = z.by_name(name).unwrap();
                let mut back = vec![];
                // Reading to the end also checks the checksum.
                f.read_to_end(&mut back).unwrap();
                assert!(back == b, "{} {name}", b.len());
            }
        }
    }

    fn read(z: &[u8], name: &str) -> Vec<u8> {
        let mut o = zip::ZipWriter::new(Cursor::new(vec![]));
        o.raw_copy_file(crate::archive(z).unwrap().by_index_raw(0).unwrap()).unwrap();
        let mut z = zip::ZipArchive::new(o.finish().unwrap()).unwrap();
        let mut back = vec![];
        z.by_name(name).unwrap().read_to_end(&mut back).unwrap();
        back
    }
    /// Made little by little it is the same, byte by byte.
    #[test]
    fn packed_as_it_is_made() {
        let text = (0..700_000).map(|i| format!("<c>{i}</c>")).collect::<String>().into_bytes();
        for (len, step) in [(0, 1), (10, 3), (LARGE - 1, 100_000), (LARGE, 7_000), (text.len(), 77_777), (PIECE * 8, PIECE), (text.len(), text.len())] {
            let mut p = Packer::default();
            text[..len].chunks(step).for_each(|x| p.push(x).unwrap());
            assert_eq!((p.len(), p.checksum()), (len as u64, crate::crc32(&[&text[..len]])));
            match p.finish("a.xml").unwrap() {
                Packed::Text(t) => assert!(t == text[..len] && len < LARGE),
                Packed::Zip(z) => assert!(z == single("a.xml", &text[..len]).unwrap(), "{len} {step}"),
            }
        }
        // One after another.
        let (mut a, mut b) = (Packer::new(1), Packer::new(1));
        a.push(b"<a>").unwrap();
        b.push(&text).unwrap();
        b.push(&text).unwrap();
        a.append(b).unwrap();
        a.push(b"</a>").unwrap();
        let Packed::Zip(z) = a.finish("a.xml").unwrap() else { panic!("it is long") };
        assert!(read(&z, "a.xml") == [b"<a>", &text[..], &text[..], b"</a>"].concat());
    }
    /// What could not be read again is not written, also when it is put together with another.
    #[test]
    fn too_long_to_be_read() {
        let long = [b"<c>".to_vec(), vec![b'a'; 1000], b"</c>".to_vec()].concat().repeat(1000);
        let filled = |n: usize| {
            let mut p = Packer::new(1);
            p.fuel.bytes = MARGIN + (PIECE * n) as u64;
            for _ in 0..12 {
                p.push(&long)?;
            }
            Ok::<_, Error>(p)
        };
        assert!(filled(13).and_then(|p| p.finish("a")).is_ok());
        assert!(matches!(filled(4).and_then(|p| p.finish("a")), Err(Error::Write(_))));
        let (mut a, mut b) = (filled(20).unwrap(), Packer::new(1));
        b.pack(false).unwrap();
        b.fuel.bytes -= 12 << 20;
        b.done.push(vec![]);
        assert!(a.append(b).and_then(|()| a.finish("a")).is_err());
    }
    /// The sizes that do not fit in the headers.
    #[test]
    fn more_than_four_gigabytes() {
        let (n, block) = (4097u64, vec![b' '; PIECE]);
        let (one, last) = (deflate(&block, false, Compression::fast()).unwrap(), deflate(b"", true, Compression::fast()).unwrap());
        let parts = (0..n).map(|_| one.clone()).chain([last]).collect();
        let z = alone("a.xml", parts, 7, n << 20).unwrap();
        let mut a = crate::archive(&z).unwrap();
        let one = a.by_index_raw(0).unwrap();
        assert_eq!((one.size(), one.crc32()), (n << 20, 7));
        drop(one);
        let mut o = zip::ZipWriter::new(Cursor::new(vec![]));
        o.raw_copy_file(a.by_index_raw(0).unwrap()).unwrap();
        let mut z = zip::ZipArchive::new(o.finish().unwrap()).unwrap();
        assert_eq!(z.by_index_raw(0).unwrap().size(), n << 20);
    }
}
