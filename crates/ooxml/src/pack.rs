//! Compression of the big parts of a package with several threads. The text of a sheet with
//! 100,000 rows or of a long document took most of the time of a save in one thread.
use crate::light_sort::LightSort as _;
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
    [far / 2, far / 5, far].iter().all(|i| deflate(&b[*i..][..SAMPLE], true).is_some_and(|d| d.len() > SAMPLE / 100 * 95))
}

/// One piece as raw deflate, ended at a byte boundary so that the next can follow it.
fn deflate(b: &[u8], last: bool) -> Option<Vec<u8>> {
    let mut c = Compress::new(Compression::default(), false);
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

/// A ZIP with only the part `name`, to be copied as it is into the package. `None` if something
/// fails, it is empty or it does not fit in the headers: then it is written the usual way.
pub(crate) fn single(name: &str, b: &[u8]) -> Option<Vec<u8>> {
    let size = u32::try_from(b.len()).ok()?;
    let len = u16::try_from(name.len()).ok()?;
    if b.is_empty() {
        return None;
    }
    let pieces: Vec<&[u8]> = b.chunks(PIECE).collect();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8).min(pieces.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut v = vec![];
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(p) = pieces.get(i) else { return Some(v) };
            v.push((i, deflate(p, i + 1 == pieces.len())?));
        }
    };
    let (parts, crc) = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        let mut crc = flate2::Crc::new();
        crc.update(b);
        let v: Option<Vec<_>> = hs.into_iter().map(|h| h.join().ok().flatten()).collect();
        (v, crc.sum())
    });
    let mut parts: Vec<(usize, Vec<u8>)> = parts?.into_iter().flatten().collect();
    parts.light_sort_by_key(|p| p.0);
    let packed = u32::try_from(parts.iter().map(|p| p.1.len()).sum::<usize>()).ok()?;

    // Fields common to the local header and the central directory: version, flags (UTF-8 name),
    // deflate, 1980-01-01, checksum, sizes and name length, without extra fields.
    let mut common = vec![20, 0];
    common.extend((if name.is_ascii() { 0u16 } else { 0x800 }).to_le_bytes());
    common.extend([8, 0, 0, 0, 0x21, 0]);
    for x in [crc, packed, size] {
        common.extend(x.to_le_bytes());
    }
    common.extend(len.to_le_bytes());
    common.extend([0, 0]);
    let mut z = Vec::with_capacity(packed as usize + 2 * name.len() + 128);
    z.extend(b"PK\x03\x04");
    z.extend(&common);
    z.extend(name.as_bytes());
    parts.iter().for_each(|p| z.extend(&p.1));
    drop(parts);
    let directory = u32::try_from(z.len()).ok()?;
    z.extend(b"PK\x01\x02\x14\x03");
    z.extend(&common);
    // No comment, first disk, no internal attributes, permissions rw-r--r--, header at zero.
    z.extend([0; 6]);
    z.extend((0o100644u32 << 16).to_le_bytes());
    z.extend([0; 4]);
    z.extend(name.as_bytes());
    let end = u32::try_from(z.len()).ok()? - directory;
    z.extend(b"PK\x05\x06\0\0\0\0\x01\0\x01\0");
    z.extend(end.to_le_bytes());
    z.extend(directory.to_le_bytes());
    z.extend([0, 0]);
    Some(z)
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
}
