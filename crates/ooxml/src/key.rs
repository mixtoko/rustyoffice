//! Password hashes for sheet and workbook protection. Only hashes are ever stored.
//!
//! XLSX: the legacy 16-bit hash (`password`) and the salted, spun hash Excel writes
//! (`algorithmName`, `hashValue`, `saltValue`, `spinCount`). ODS: the digest of the UTF-8
//! password (SHA-256 or SHA-1), the legacy Excel hash, and LibreOffice's SHA-1 of that hash.
//! SHA is written here: a few dozen lines instead of a dependency tree.

/// Spins Excel uses for new hashes.
pub const TURNS: u32 = 100_000;
/// Spins accepted when checking: more would freeze the window on a crafted file.
pub const MAX_SPINS: u32 = 10_000_000;

pub const ODF_SHA256: &str = "http://www.w3.org/2001/04/xmlenc#sha256";
pub const ODF_SHA1: &str = "http://www.w3.org/2000/09/xmldsig#sha1";
pub const ODF_LEGACY: &str = "http://docs.oasis-open.org/office/ns/table/legacy-hash-excel";

// ---------- SHA ----------

fn sha1(m: &[u8]) -> Vec<u8> {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    for b in fill_in(m, 64).chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut bb, mut c, mut d, mut e] = h;
        for (i, x) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((bb & c) | (!bb & d), 0x5A827999),
                20..=39 => (bb ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((bb & c) | (bb & d) | (c & d), 0x8F1BBCDC),
                _ => (bb ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*x);
            (e, d, c, bb, a) = (d, c, bb.rotate_left(30), a, t);
        }
        for (x, y) in h.iter_mut().zip([a, bb, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().flat_map(|x| x.to_be_bytes()).collect()
}

/// The message with its padding and bit length, for blocks of `n` bytes.
fn fill_in(m: &[u8], n: usize) -> Vec<u8> {
    let len = n / 8;
    let mut v = m.to_vec();
    v.push(0x80);
    while v.len() % n != n - len {
        v.push(0);
    }
    let bits = (m.len() as u128) * 8;
    v.extend_from_slice(&bits.to_be_bytes()[16 - len..]);
    v
}

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(m: &[u8]) -> Vec<u8> {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    for b in fill_in(m, 64).chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K256[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            v = [t1.wrapping_add(s0).wrapping_add(maj), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (x, y) in h.iter_mut().zip(v) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().flat_map(|x| x.to_be_bytes()).collect()
}

const K512: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc, 0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2, 0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65, 0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4, 0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df, 0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30, 0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8, 0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec, 0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178, 0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c, 0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

/// SHA-512, or SHA-384 with its own start and 48 bytes.
fn sha512(m: &[u8], short: bool) -> Vec<u8> {
    let mut h: [u64; 8] = if short {
        [0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939, 0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4]
    } else {
        [0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179]
    };
    for b in fill_in(m, 128).chunks(128) {
        let mut w = [0u64; 80];
        for i in 0..16 {
            w[i] = u64::from_be_bytes(b[8 * i..8 * i + 8].try_into().unwrap_or_default());
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..80 {
            let s1 = v[4].rotate_right(14) ^ v[4].rotate_right(18) ^ v[4].rotate_right(41);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K512[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(28) ^ v[0].rotate_right(34) ^ v[0].rotate_right(39);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            v = [t1.wrapping_add(s0).wrapping_add(maj), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for (x, y) in h.iter_mut().zip(v) {
            *x = x.wrapping_add(y);
        }
    }
    let mut r: Vec<u8> = h.iter().flat_map(|x| x.to_be_bytes()).collect();
    r.truncate(if short { 48 } else { 64 });
    r
}

/// The hash function named as XLSX names it.
fn function(name: &str) -> Option<fn(&[u8]) -> Vec<u8>> {
    Some(match name.to_ascii_uppercase().replace('-', "").as_str() {
        "SHA512" => |m| sha512(m, false),
        "SHA384" => |m| sha512(m, true),
        "SHA256" => sha256,
        "SHA1" => sha1,
        _ => return None,
    })
}

// ---------- Base64 ----------

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(b: &[u8]) -> String {
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            o.push(if k <= c.len() { B64[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    o
}
pub fn from_base64(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            o.push((n >> bits) as u8);
        }
    }
    Some(o)
}

// ---------- Hashes ----------

/// Excel's 16-bit hash of the password, `0` for none.
pub fn legacy(key: &str) -> u16 {
    // Excel hashes the bytes of the ANSI code page; whatever does not fit counts as '?'.
    let b: Vec<u8> = key.chars().map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect();
    if b.is_empty() || b.len() > u16::MAX as usize {
        return 0;
    }
    let mut h: u16 = 0;
    for c in b.iter().rev() {
        h = ((h >> 14) & 1) | ((h << 1) & 0x7FFF);
        h ^= *c as u16;
    }
    h = ((h >> 14) & 1) | ((h << 1) & 0x7FFF);
    h ^ 0xCE4B ^ b.len() as u16
}

/// The spun hash Excel writes: H(salt + UTF-16LE password), then H(hash + LE32 round).
pub fn xlsx(algorithm: &str, key: &str, out: &[u8], turns: u32) -> Option<Vec<u8>> {
    let f = function(algorithm)?;
    if turns > MAX_SPINS {
        return None;
    }
    let mut m = out.to_vec();
    m.extend(key.encode_utf16().flat_map(|u| u.to_le_bytes()));
    let mut h = f(&m);
    for i in 0..turns {
        h.extend_from_slice(&i.to_le_bytes());
        h = f(&h);
    }
    Some(h)
}

/// What LibreOffice writes in ODS for a new password: SHA-256 of the UTF-8 text.
pub fn odf(key: &str) -> String {
    base64(&sha256(key.as_bytes()))
}

/// Sixteen bytes that change every time, for the salt. They need not be secret, just new.
pub fn out() -> Vec<u8> {
    use std::hash::{BuildHasher, Hasher};
    let mut s = std::collections::hash_map::RandomState::new().build_hasher();
    s.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    s.write_usize(&s as *const _ as usize);
    let mut v = s.finish().to_le_bytes().to_vec();
    v.extend(sha256(&v)[..8].iter());
    v
}

/// The hashes that protect a sheet or the workbook, as they come in the file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keys {
    /// XLSX legacy hash.
    pub legacy: Option<u16>,
    /// XLSX: algorithm, hash, salt and spins.
    pub xlsx: Option<(String, String, String, u32)>,
    /// ODS: key in base64, algorithm and, for LibreOffice's double hash, the second one.
    pub odf: Option<(String, String, Option<String>)>,
}
/// `n` as it is named in `workbookProtection`: `workbookPassword`, `workbookHashValue`…
fn workbook_attr(n: &str, workbook: bool) -> String {
    if workbook { format!("workbook{}{}", n[..1].to_uppercase(), &n[1..]) } else { n.to_string() }
}
impl Keys {
    /// From the attributes of `sheetProtection` or, with `workbook`, of `workbookProtection`;
    /// the ODS key comes in RustyOffice's `ro:` attributes.
    pub fn read(attr: &dyn Fn(&str) -> Option<String>, workbook: bool) -> Keys {
        let k = |n: &str| attr(&workbook_attr(n, workbook));
        let legacy = k("password").and_then(|h| u16::from_str_radix(h.trim(), 16).ok()).filter(|h| *h != 0);
        let xlsx = match (k("algorithmName"), k("hashValue"), k("saltValue")) {
            (Some(a), Some(h), s) => Some((a, h, s.unwrap_or_default(), k("spinCount").map_or(0, |n| n.trim().parse().unwrap_or(u32::MAX)))),
            _ => None,
        };
        let odf = attr("odfKey").zip(attr("odfAlg")).map(|(c, a)| (c, a, attr("odfAlg2")));
        Keys { legacy, xlsx, odf }
    }
    /// The attributes for XLSX, `ro:` ones included.
    pub fn attributes(&self, workbook: bool) -> Vec<(String, String)> {
        let mut v = vec![];
        if let Some(h) = self.legacy {
            v.push((workbook_attr("password", workbook), format!("{h:04X}")));
        }
        if let Some((a, h, s, n)) = &self.xlsx {
            v.push((workbook_attr("algorithmName", workbook), a.clone()));
            v.push((workbook_attr("hashValue", workbook), h.clone()));
            v.push((workbook_attr("saltValue", workbook), s.clone()));
            v.push((workbook_attr("spinCount", workbook), n.to_string()));
        }
        if let Some((c, a, a2)) = &self.odf {
            v.push(("ro:odfKey".into(), c.clone()));
            v.push(("ro:odfAlg".into(), a.clone()));
            if let Some(a2) = a2 {
                v.push(("ro:odfAlg2".into(), a2.clone()));
            }
        }
        v
    }
    /// The ODS key, algorithm and second algorithm to write, if any can stand for these hashes.
    pub fn for_odf(&self) -> Option<(String, String, Option<String>)> {
        self.odf.clone().or_else(|| self.legacy.map(Keys::odf_from_legacy))
    }
    /// From the ODS key: the Excel hash when it is one, and the key itself in `ro:`.
    pub fn from_odf(k: &str, a: &str, a2: Option<&str>) -> Keys {
        Keys { legacy: Keys::legacy_from_odf(k, a, a2), xlsx: None, odf: Some((k.into(), a.into(), a2.map(String::from))) }
    }
    pub fn any(&self) -> bool {
        self.legacy.is_some() || self.xlsx.is_some() || self.odf.is_some()
    }
    /// New hashes for `key`; with `odf`, also the one LibreOffice writes.
    pub fn new_items(key: &str, odf: bool) -> Keys {
        if key.is_empty() {
            return Keys::default();
        }
        let s = out();
        let h = xlsx("SHA-512", key, &s, TURNS).unwrap_or_default();
        Keys { legacy: None, xlsx: Some(("SHA-512".into(), base64(&h), base64(&s), TURNS)), odf: odf.then(|| (self::odf(key), ODF_SHA256.into(), None)) }
    }
    /// Whether `key` opens it. `None` if no hash can be checked (unknown algorithm).
    pub fn opener(&self, key: &str) -> Option<bool> {
        self.opener_with(key, &mut |a, s, n| xlsx(a, key, s, n))
    }
    /// The same, with the hash that takes long worked out by `spun`, from the algorithm, the salt and the spins:
    /// for who tries the password in many places.
    pub fn opener_with(&self, key: &str, spun: &mut dyn FnMut(&str, &[u8], u32) -> Option<Vec<u8>>) -> Option<bool> {
        if !self.any() {
            return Some(true);
        }
        let mut knows = false;
        if let Some(h) = self.legacy {
            knows = true;
            if legacy(key) == h {
                return Some(true);
            }
        }
        if let Some((a, h, s, n)) = &self.xlsx {
            if let (Some(s), Some(h)) = (from_base64(s), from_base64(h)) {
                if let Some(x) = spun(a, &s, *n) {
                    knows = true;
                    if x == h {
                        return Some(true);
                    }
                }
            }
        }
        if let Some((k, a, a2)) = &self.odf {
            let k = from_base64(k).unwrap_or_default();
            let digest = |uri: &str, m: &[u8]| -> Option<Vec<u8>> {
                match uri {
                    u if u.ends_with("sha256") => Some(sha256(m)),
                    u if u.ends_with("sha1") => Some(sha1(m)),
                    _ => None,
                }
            };
            // The first algorithm on the password, the second on its result.
            let first = match a.as_str() {
                ODF_LEGACY => Some(legacy(key).to_be_bytes().to_vec()),
                u => digest(u, key.as_bytes()),
            };
            let total = match (first, a2) {
                (Some(p), Some(b)) => digest(b, &p),
                (p, None) => p,
                _ => None,
            };
            if let Some(t) = total {
                knows = true;
                if t == k {
                    return Some(true);
                }
            }
            // Old ODS files hashed SHA-1 of UTF-16.
            if a.ends_with("sha1") && a2.is_none() {
                let u: Vec<u8> = key.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
                if sha1(&u) == k {
                    return Some(true);
                }
            }
        }
        knows.then_some(false)
    }
    /// The legacy hash an ODS key stands for, when it is the Excel one (alone or under SHA-1).
    pub fn legacy_from_odf(k: &str, a: &str, a2: Option<&str>) -> Option<u16> {
        let k = from_base64(k)?;
        match (a, a2) {
            (ODF_LEGACY, None) if k.len() == 2 => Some(u16::from_be_bytes([k[0], k[1]])),
            (ODF_LEGACY, Some(b)) if b.ends_with("sha1") && k.len() == 20 => {
                // A workbook may have thousands of sheets: they are all worked out once.
                static ALL: std::sync::OnceLock<std::collections::HashMap<[u8; 20], u16>> = std::sync::OnceLock::new();
                let all = ALL.get_or_init(|| (0..=u16::MAX).filter_map(|h| Some((sha1(&h.to_be_bytes()).try_into().ok()?, h))).collect());
                all.get(&*k).copied()
            }
            _ => None,
        }
    }
    /// The ODS key that stands for an XLSX legacy hash, as LibreOffice writes it.
    pub fn odf_from_legacy(h: u16) -> (String, String, Option<String>) {
        (base64(&sha1(&h.to_be_bytes())), ODF_LEGACY.into(), Some(ODF_SHA1.into()))
    }
}

/// Whether a sheet or a workbook of XLSX is protected with a password that only comes as ODF has it.
pub fn only_odf(xml: &[u8]) -> bool {
    use memchr::memmem::{find, rfind};
    let Some(i) = find(xml, b" ro:odfKey=") else { return false };
    let from = rfind(&xml[..i], b"<").unwrap_or(0);
    let tag = &xml[from..i + find(&xml[i..], b">").unwrap_or(xml.len() - i)];
    ![&b"assword="[..], b"ashValue="].iter().any(|a| find(tag, a).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn too_many_spins_are_not_tried() {
        let read = |spins: &str| {
            let v = [("algorithmName", "SHA-1"), ("hashValue", "AAAA"), ("saltValue", "AAAA"), ("spinCount", spins)];
            Keys::read(&|k| v.iter().find(|x| x.0 == k).map(|x| x.1.to_string()), false).opener("a")
        };
        assert_eq!(read("100000"), Some(false));
        for n in ["10000001", "99999999999999", "-1"] {
            assert_eq!(read(n), None, "{n}");
        }
    }
    /// The hash of Excel inside the one of LibreOffice is looked for among all of them: once for every sheet there is.
    #[test]
    fn many_sheets_with_the_hash_of_excel() {
        let (k, a, b) = Keys::odf_from_legacy(0xC7F0);
        let t = testdir::CpuTimer::start();
        for _ in 0..10_000 {
            assert_eq!(Keys::legacy_from_odf(&k, &a, b.as_deref()), Some(0xC7F0));
        }
        assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    }
    #[test]
    fn a_password_only_odf_has() {
        let sheet = |a: &str| format!("<worksheet><sheetProtection{a} sheet=\"1\"/><x password=\"C7F0\"/></worksheet>");
        assert!(only_odf(sheet(" ro:odfKey=\"a\" ro:odfAlg=\"b\"").as_bytes()));
        for a in ["", " password=\"C7F0\" ro:odfKey=\"a\"", " ro:odfKey=\"a\" hashValue=\"a\""] {
            assert!(!only_odf(sheet(a).as_bytes()), "{a}");
        }
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
    #[test]
    fn reference_sha() {
        assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(&hex(&sha512(b"abc", false))[..32], "ddaf35a193617abacc417349ae204131");
        assert_eq!(&hex(&sha512(b"abc", true))[..32], "cb00753f45a35e8bb5a03d699ac65007");
        // Two blocks.
        let len = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(hex(&sha256(len)), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        assert_eq!(hex(&sha1(len)), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    }
    #[test]
    fn base64_round_trip() {
        for b in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            assert_eq!(from_base64(&base64(b)).unwrap(), b);
        }
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert!(from_base64("ab$c").is_none());
    }
    #[test]
    fn excel_and_libreoffice_hashes() {
        assert_eq!(legacy("password"), 0x83AF);
        assert_eq!(legacy("abc"), 0xCC1A);
        assert_eq!(legacy(""), 0);
        // Made with Python's hashlib following ECMA-376: salt 00..0F, 100,000 spins.
        let out: Vec<u8> = (0..16).collect();
        assert_eq!(base64(&xlsx("SHA-512", "abc", &out, 100_000).unwrap()), "E+7WSo8ql36+mbRSswi0jStn04gb6wOl3GVVHieEBBEoJ6G9sK9buWFYny49QfapUc8X8oHbcezpHjM8M/y8uw==");
        // LibreOffice turned password="CC1A" into this key.
        assert_eq!(Keys::odf_from_legacy(0xCC1A).0, "4JNY3MAx69V+qfkjRipnoRWyILo=");
        assert_eq!(Keys::legacy_from_odf("4JNY3MAx69V+qfkjRipnoRWyILo=", ODF_LEGACY, Some(ODF_SHA1)), Some(0xCC1A));
        assert_eq!(odf("abc"), "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=");
    }
    #[test]
    fn check_passwords() {
        let c = Keys::new_items("secreta", true);
        assert_eq!((c.opener("secreta"), c.opener("otra")), (Some(true), Some(false)));
        let only_odf = Keys { odf: c.odf.clone(), ..Default::default() };
        assert_eq!((only_odf.opener("secreta"), only_odf.opener("x")), (Some(true), Some(false)));
        let l = Keys { legacy: Some(0x83AF), ..Default::default() };
        assert_eq!((l.opener("password"), l.opener("Password")), (Some(true), Some(false)));
        let lo = Keys { odf: Some(Keys::odf_from_legacy(0xCC1A)), ..Default::default() };
        assert_eq!(lo.opener("abc"), Some(true));
        let unusual = Keys { xlsx: Some(("MD5".into(), "AA==".into(), "AA==".into(), 1)), ..Default::default() };
        assert_eq!(unusual.opener("x"), None);
        assert_eq!(Keys::default().opener("x"), Some(true));
        assert_ne!(out(), out());
    }
}
