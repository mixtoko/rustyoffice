//! Writer for OLE compound files ([MS-CFB], version 3, 512-byte sectors): the container of an
//! encrypted OOXML package. Reading uses `binary::cfb`.
//!
//! Layout: FAT and DIFAT sectors first, then the mini FAT, the directory, the mini stream and
//! the large streams, each one contiguous. Streams under 4096 bytes go to the mini stream, as
//! the format requires.
use ooxml::light_sort::LightSort;

const SECTOR: usize = 512;
const MINI: usize = 64;
const CUTOFF: usize = 4096;
const FREE: u32 = 0xFFFF_FFFF;
const END: u32 = 0xFFFF_FFFE;
const FAT_SECTOR: u32 = 0xFFFF_FFFD;
const DIFAT_SECTOR: u32 = 0xFFFF_FFFC;
const NO_STREAM: u32 = 0xFFFF_FFFF;

pub enum Node<'a> {
    Stream(&'a str, &'a [u8]),
    Storage(&'a str, Vec<Node<'a>>),
}

struct Entry<'a> {
    name: &'a str,
    kind: u8,
    data: &'a [u8],
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: u64,
}

/// Order of siblings in the directory tree: shorter names first, then by upper case.
fn cfb_order(a: &str, b: &str) -> std::cmp::Ordering {
    let up = |s: &str| s.encode_utf16().map(|c| if (b'a' as u16..=b'z' as u16).contains(&c) { c - 32 } else { c }).collect::<Vec<u16>>();
    a.encode_utf16().count().cmp(&b.encode_utf16().count()).then_with(|| up(a).cmp(&up(b)))
}

/// Adds the children of a storage and returns the index of the root of their tree.
fn add_children<'a>(entries: &mut Vec<Entry<'a>>, children: &'a [Node<'a>]) -> u32 {
    let mut sorted: Vec<&Node> = children.iter().collect();
    let name = |n: &Node<'a>| match n {
        Node::Stream(s, _) | Node::Storage(s, _) => *s,
    };
    sorted.light_sort_by(|a, b| cfb_order(name(a), name(b)));
    let first = entries.len();
    for n in &sorted {
        let (kind, data) = match n {
            Node::Stream(_, d) => (2, *d),
            Node::Storage(..) => (1, &[][..]),
        };
        entries.push(Entry { name: name(n), kind, data, left: NO_STREAM, right: NO_STREAM, child: NO_STREAM, start: END, size: data.len() as u64 });
    }
    // A balanced binary tree over the sorted siblings (all black, which readers accept).
    fn link(entries: &mut [Entry], lo: usize, hi: usize) -> u32 {
        if lo >= hi {
            return NO_STREAM;
        }
        let mid = (lo + hi) / 2;
        let l = link(entries, lo, mid);
        let r = link(entries, mid + 1, hi);
        entries[mid].left = l;
        entries[mid].right = r;
        mid as u32
    }
    let root = link(entries, first, first + sorted.len());
    for (k, n) in sorted.iter().enumerate() {
        if let Node::Storage(_, c) = n {
            let child = add_children(entries, c);
            entries[first + k].child = child;
        }
    }
    root
}

pub fn write(root: &[Node]) -> Vec<u8> {
    let mut entries = vec![Entry { name: "Root Entry", kind: 5, data: &[], left: NO_STREAM, right: NO_STREAM, child: NO_STREAM, start: END, size: 0 }];
    let child = add_children(&mut entries, root);
    entries[0].child = child;

    // Mini stream: small streams one after another, each padded to 64 bytes.
    let mut minifat: Vec<u32> = vec![];
    let mut mini_stream: Vec<u8> = vec![];
    for e in entries.iter_mut().filter(|e| e.kind == 2 && !e.data.is_empty() && e.data.len() < CUTOFF) {
        let n = e.data.len().div_ceil(MINI);
        let first = minifat.len() as u32;
        e.start = first;
        minifat.extend((1..=n as u32).map(|k| if k < n as u32 { first + k } else { END }));
        mini_stream.extend_from_slice(e.data);
        mini_stream.resize(mini_stream.len().div_ceil(MINI) * MINI, 0);
    }
    let sectors = |bytes: usize| bytes.div_ceil(SECTOR);
    let n_minifat = sectors(minifat.len() * 4);
    let n_dir = sectors(entries.len() * 128);
    let n_mini = sectors(mini_stream.len());
    let big: usize = entries.iter().filter(|e| e.kind == 2 && e.data.len() >= CUTOFF).map(|e| sectors(e.data.len())).sum();
    let rest = n_minifat + n_dir + n_mini + big;
    // The FAT also covers its own sectors and the DIFAT ones: grow until it fits.
    let (mut n_fat, mut n_difat) = (1usize, 0usize);
    loop {
        let need = (rest + n_fat + n_difat).div_ceil(SECTOR / 4);
        let difat = need.saturating_sub(109).div_ceil(SECTOR / 4 - 1);
        if need <= n_fat && difat <= n_difat {
            break;
        }
        n_fat = need.max(n_fat);
        n_difat = difat.max(n_difat);
    }
    let mut fat = vec![FREE; n_fat * SECTOR / 4];
    let mut next = 0usize;
    let mut chain = |fat: &mut Vec<u32>, n: usize, mark: Option<u32>| -> u32 {
        let first = next;
        for k in 0..n {
            fat[next + k] = mark.unwrap_or(if k + 1 < n { (next + k + 1) as u32 } else { END });
        }
        next += n;
        if n == 0 {
            END
        } else {
            first as u32
        }
    };
    let fat_start = chain(&mut fat, n_fat, Some(FAT_SECTOR));
    let difat_start = chain(&mut fat, n_difat, Some(DIFAT_SECTOR));
    let minifat_start = chain(&mut fat, n_minifat, None);
    let dir_start = chain(&mut fat, n_dir, None);
    let mini_start = chain(&mut fat, n_mini, None);
    entries[0].start = if mini_stream.is_empty() { END } else { mini_start };
    entries[0].size = mini_stream.len() as u64;
    for i in 0..entries.len() {
        if entries[i].kind == 2 && entries[i].data.len() >= CUTOFF {
            entries[i].start = chain(&mut fat, sectors(entries[i].data.len()), None);
        }
    }

    let mut out = vec![0u8; SECTOR];
    let h = &mut out;
    h[..8].copy_from_slice(&binary::CFB_MAGIC);
    let put16 = |h: &mut Vec<u8>, i: usize, v: u16| h[i..i + 2].copy_from_slice(&v.to_le_bytes());
    let put32 = |h: &mut Vec<u8>, i: usize, v: u32| h[i..i + 4].copy_from_slice(&v.to_le_bytes());
    put16(h, 24, 0x3E);
    put16(h, 26, 3);
    put16(h, 28, 0xFFFE);
    put16(h, 30, 9);
    put16(h, 32, 6);
    put32(h, 44, n_fat as u32);
    put32(h, 48, dir_start);
    put32(h, 56, CUTOFF as u32);
    put32(h, 60, if n_minifat == 0 { END } else { minifat_start });
    put32(h, 64, n_minifat as u32);
    put32(h, 68, if n_difat == 0 { END } else { difat_start });
    put32(h, 72, n_difat as u32);
    let fat_sectors: Vec<u32> = (0..n_fat as u32).map(|k| fat_start + k).collect();
    for k in 0..109 {
        put32(h, 76 + 4 * k, *fat_sectors.get(k).unwrap_or(&FREE));
    }
    let words = |out: &mut Vec<u8>, w: &[u32]| {
        for v in w {
            out.extend_from_slice(&v.to_le_bytes());
        }
    };
    words(&mut out, &fat);
    // DIFAT sectors: 127 FAT sector numbers and the next DIFAT sector.
    let extra = fat_sectors.get(109..).unwrap_or(&[]);
    for k in 0..n_difat {
        let mut w: Vec<u32> = extra.iter().skip(k * 127).take(127).copied().collect();
        w.resize(127, FREE);
        w.push(if k + 1 < n_difat { difat_start + k as u32 + 1 } else { END });
        words(&mut out, &w);
    }
    let pad = |out: &mut Vec<u8>| out.resize(out.len().div_ceil(SECTOR) * SECTOR, 0);
    let mut mf = minifat.clone();
    mf.resize(n_minifat * SECTOR / 4, FREE);
    words(&mut out, &mf);
    for e in &entries {
        let mut d = [0u8; 128];
        let name: Vec<u16> = e.name.encode_utf16().take(31).collect();
        for (k, c) in name.iter().enumerate() {
            d[2 * k..2 * k + 2].copy_from_slice(&c.to_le_bytes());
        }
        d[64..66].copy_from_slice(&((name.len() as u16 + 1) * 2).to_le_bytes());
        d[66] = e.kind;
        d[67] = 1;
        d[68..72].copy_from_slice(&e.left.to_le_bytes());
        d[72..76].copy_from_slice(&e.right.to_le_bytes());
        d[76..80].copy_from_slice(&e.child.to_le_bytes());
        d[116..120].copy_from_slice(&e.start.to_le_bytes());
        d[120..128].copy_from_slice(&e.size.to_le_bytes());
        out.extend_from_slice(&d);
    }
    // Unused directory slots: empty entries with no siblings.
    while out.len() % SECTOR != 0 {
        let mut d = [0u8; 128];
        d[68..80].fill(0xFF);
        out.extend_from_slice(&d);
    }
    out.extend_from_slice(&mini_stream);
    pad(&mut out);
    for e in entries.iter().filter(|e| e.kind == 2 && e.data.len() >= CUTOFF) {
        out.extend_from_slice(e.data);
        pad(&mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use binary::cfb::Cfb;

    #[test]
    fn written_files_read_back() {
        let big: Vec<u8> = (0..70_000u32).map(|i| (i * 7) as u8).collect();
        let small = b"EncryptionInfo bytes".to_vec();
        let f = write(&[
            Node::Stream("EncryptionInfo", &small),
            Node::Stream("EncryptedPackage", &big),
            Node::Storage("\u{6}DataSpaces", vec![Node::Stream("Version", b"v1"), Node::Storage("TransformInfo", vec![Node::Stream("\u{6}Primary", &[1; 200])])]),
            Node::Stream("Empty", b""),
        ]);
        assert_eq!(f.len() % 512, 0);
        let c = Cfb::open(&f).unwrap();
        assert_eq!(&c.stream("EncryptionInfo").unwrap()[..], &small[..]);
        assert_eq!(&c.stream("EncryptedPackage").unwrap()[..], &big[..]);
        assert_eq!(c.stream("Empty").unwrap().len(), 0);
        let ds = c.find("\u{6}DataSpaces").unwrap();
        assert_eq!(&c.read(c.find_in(ds, "Version").unwrap()).unwrap()[..], b"v1");
        let ti = c.find_in(ds, "TransformInfo").unwrap();
        assert_eq!(c.read(c.find_in(ti, "\u{6}Primary").unwrap()).unwrap().len(), 200);
    }

    #[test]
    fn large_files_use_the_difat() {
        // More than 109 FAT sectors: about 7 MB.
        let big = vec![0x5Au8; 8 << 20];
        let f = write(&[Node::Stream("EncryptedPackage", &big), Node::Stream("EncryptionInfo", b"x")]);
        let c = Cfb::open(&f).unwrap();
        assert!(c.stream("EncryptedPackage").unwrap()[..] == big[..]);
        assert_eq!(&c.stream("EncryptionInfo").unwrap()[..], b"x");
    }
}
