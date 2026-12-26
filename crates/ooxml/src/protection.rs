//! What a DOCX lets be done to it (`w:documentProtection`), and the password that lifts it. The text
//! is not encrypted: it only asks whoever opens it to respect it.
use crate::key;

/// What may still be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allows {
    /// Filling in the fields of a form.
    Forms,
    Nothing,
    Comments,
    /// Changes, as long as they are tracked.
    Tracked,
}
const NAMES: [(Allows, &str); 4] = [(Allows::Forms, "forms"), (Allows::Nothing, "readOnly"), (Allows::Comments, "comments"), (Allows::Tracked, "trackedChanges")];

#[derive(Clone, Debug, PartialEq)]
pub struct Protection {
    pub allows: Allows,
    lock: Lock,
}
#[derive(Clone, Debug, Default, PartialEq)]
enum Lock {
    #[default]
    Open,
    /// The algorithm, the hash, the salt and how many times it is worked out again.
    Hash { algorithm: String, hash: Vec<u8>, salt: Vec<u8>, turns: u32 },
    /// It has a password that nobody can check here.
    Unknown,
}
/// The most turns the format allows: more would stop the window with a crafted file.
const MOST_TURNS: u32 = 5_000_000;
/// The longest salt or hash that is taken: those of the known functions are of 64 bytes at most.
const LONGEST: usize = 1024;

impl Protection {
    pub fn new(allows: Allows, password: &str) -> Protection {
        let lock = if password.is_empty() {
            Lock::Open
        } else {
            let salt = key::out();
            let hash = key::xlsx("SHA-512", &reduced(password), &salt, key::TURNS).unwrap_or_default();
            Lock::Hash { algorithm: "SHA-512".into(), hash, salt, turns: key::TURNS }
        };
        Protection { allows, lock }
    }
    /// From the attributes of `w:documentProtection`, by their names without prefix. `None` if it is not enforced.
    pub fn read<'a>(attr: &dyn Fn(&str) -> Option<&'a str>) -> Option<Protection> {
        if !matches!(attr("enforcement"), Some("1" | "true" | "on")) {
            return None;
        }
        let allows = match attr("edit")? {
            "none" => return None,
            // Of one that is not known, the strictest.
            e => NAMES.iter().find(|n| n.1 == e).map_or(Allows::Nothing, |n| n.0),
        };
        // The names of the standard, and those that Word writes.
        let any = |a: &str, b: &str| attr(a).or_else(|| attr(b)).map(str::trim).filter(|v| !v.is_empty());
        let algorithm = match (attr("algorithmName"), attr("cryptAlgorithmSid").map(str::trim)) {
            (Some(a), _) => ["SHA-1", "SHA-256", "SHA-384", "SHA-512"].into_iter().find(|k| *k == a).map(String::from),
            (_, Some("4")) => Some("SHA-1".into()),
            (_, Some("12")) => Some("SHA-256".into()),
            (_, Some("13")) => Some("SHA-384".into()),
            (_, Some("14")) => Some("SHA-512".into()),
            _ => None,
        };
        let bytes = |v: &str| Some(v).filter(|v| v.len() <= LONGEST).and_then(key::from_base64);
        let lock = match any("hashValue", "hash") {
            None => Lock::Open,
            Some(h) => (|| {
                let salt = any("saltValue", "salt").map_or(Some(vec![]), bytes)?;
                let turns = any("spinCount", "cryptSpinCount").map_or(Some(0), |v| v.parse().ok()).filter(|t| *t <= MOST_TURNS)?;
                Some(Lock::Hash { algorithm: algorithm?, hash: bytes(h).filter(|h| !h.is_empty())?, salt, turns })
            })()
            .unwrap_or(Lock::Unknown),
        };
        Some(Protection { allows, lock })
    }
    /// Those attributes, with the prefix of the file, as Word writes them.
    pub fn attributes(&self) -> Vec<(&'static str, String)> {
        let name = NAMES.iter().find(|n| n.0 == self.allows).map_or("readOnly", |n| n.1);
        let mut v = vec![("edit", name.to_string()), ("enforcement", "1".into())];
        if let Lock::Hash { algorithm, hash, salt, turns } = &self.lock {
            let sid = match algorithm.as_str() {
                "SHA-1" => "4",
                "SHA-256" => "12",
                "SHA-384" => "13",
                _ => "14",
            };
            v.extend([("cryptProviderType", if sid == "4" { "rsaFull" } else { "rsaAES" }.to_string()), ("cryptAlgorithmClass", "hash".into()), ("cryptAlgorithmType", "typeAny".into()), ("cryptAlgorithmSid", sid.into())]);
            v.extend([("cryptSpinCount", turns.to_string()), ("hash", key::base64(hash)), ("salt", key::base64(salt))]);
        }
        if self.lock == Lock::Unknown {
            // Nor can whoever reads it.
            v.extend([("cryptAlgorithmSid", "0".into()), ("hash", "AA==".into())]);
        }
        v
    }
    pub fn has_password(&self) -> bool {
        self.lock != Lock::Open
    }
    /// Whether this password lifts it; `None` if there is no way to know.
    pub fn opens(&self, password: &str) -> Option<bool> {
        match &self.lock {
            Lock::Open => Some(true),
            Lock::Unknown => None,
            Lock::Hash { algorithm, hash, salt, turns } => {
                // As Word does, and as the standard says.
                for p in [reduced(password), password.to_string()] {
                    if key::xlsx(algorithm, &p, salt, *turns)? == *hash {
                        return Some(true);
                    }
                }
                Some(false)
            }
        }
    }
}

const FIRST: [u16; 15] = [0xE1F0, 0x1D0F, 0xCC9C, 0x84C0, 0x110C, 0x0E10, 0xF1CE, 0x313E, 0x1872, 0xE139, 0xD40F, 0x84F9, 0x280C, 0xA96A, 0x4EC3];
const BITS: [[u16; 7]; 15] = [
    [0xAEFC, 0x4DD9, 0x9BB2, 0x2745, 0x4E8A, 0x9D14, 0x2A09],
    [0x7B61, 0xF6C2, 0xFDA5, 0xEB6B, 0xC6F7, 0x9DCF, 0x2BBF],
    [0x4563, 0x8AC6, 0x05AD, 0x0B5A, 0x16B4, 0x2D68, 0x5AD0],
    [0x0375, 0x06EA, 0x0DD4, 0x1BA8, 0x3750, 0x6EA0, 0xDD40],
    [0xD849, 0xA0B3, 0x5147, 0xA28E, 0x553D, 0xAA7A, 0x44D5],
    [0x6F45, 0xDE8A, 0xAD35, 0x4A4B, 0x9496, 0x390D, 0x721A],
    [0xEB23, 0xC667, 0x9CEF, 0x29FF, 0x53FE, 0xA7FC, 0x5FD9],
    [0x47D3, 0x8FA6, 0x0F6D, 0x1EDA, 0x3DB4, 0x7B68, 0xF6D0],
    [0xB861, 0x60E3, 0xC1C6, 0x93AD, 0x377B, 0x6EF6, 0xDDEC],
    [0x45A0, 0x8B40, 0x06A1, 0x0D42, 0x1A84, 0x3508, 0x6A10],
    [0xAA51, 0x4483, 0x8906, 0x022D, 0x045A, 0x08B4, 0x1168],
    [0x76B4, 0xED68, 0xCAF1, 0x85C3, 0x1BA7, 0x374E, 0x6E9C],
    [0x3730, 0x6E60, 0xDCC0, 0xA9A1, 0x4363, 0x86C6, 0x1DAD],
    [0x3331, 0x6662, 0xCCC4, 0x89A9, 0x0373, 0x06E6, 0x0DCC],
    [0x1021, 0x2042, 0x4084, 0x8108, 0x1231, 0x2462, 0x48C4],
];
/// What Word makes of a password before the hash: that of its older formats, of fifteen letters at most, written out.
fn reduced(password: &str) -> String {
    let b: Vec<u8> = password.encode_utf16().take(15).map(|c| if c as u8 != 0 { c as u8 } else { (c >> 8) as u8 }).collect();
    let Some(last) = b.len().checked_sub(1) else { return "00000000".into() };
    let mut high = FIRST[last];
    for (c, row) in b.iter().zip(&BITS[14 - last..]) {
        for (k, x) in row.iter().enumerate() {
            if c >> k & 1 == 1 {
                high ^= x;
            }
        }
    }
    let turn = |h: u16| h >> 14 & 1 | h << 1 & 0x7FFF;
    let low = turn(b.iter().rev().fold(0, |h, c| turn(h) ^ *c as u16)) ^ b.len() as u16 ^ 0xCE4B;
    [low, high].iter().flat_map(|w| w.to_le_bytes()).map(|x| format!("{x:02X}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of the standard (ISO/IEC 29500-4, `documentProtection`).
    #[test]
    fn a_password_is_reduced_as_in_word() {
        assert_eq!(reduced("Example"), "7EEDCE64");
        assert_eq!(reduced("a longer password than fifteen"), reduced("a longer passwo"));
    }
    fn read(v: &[(&str, &str)]) -> Option<Protection> {
        Protection::read(&|k| v.iter().find(|x| x.0 == k).map(|x| x.1))
    }
    #[test]
    fn what_is_written_is_read_and_opens_with_its_password() {
        let p = Protection::new(Allows::Comments, "Clavé");
        let v = p.attributes();
        let back = read(&v.iter().map(|x| (x.0, x.1.as_str())).collect::<Vec<_>>()).unwrap();
        assert_eq!(back, p);
        assert!(p.has_password() && p.opens("Clavé") == Some(true) && p.opens("clavé") == Some(false) && p.opens("") == Some(false));
        let p = Protection::new(Allows::Nothing, "");
        assert!(!p.has_password() && p.opens("") == Some(true) && p.attributes().len() == 2);
    }
    #[test]
    fn what_cannot_be_checked_stays_shut() {
        let on = ("enforcement", "1");
        assert_eq!(read(&[("edit", "readOnly")]), None);
        assert_eq!(read(&[("edit", "none"), on]), None);
        assert_eq!(read(&[("edit", "x"), on]).unwrap().allows, Allows::Nothing);
        let long = "A".repeat(LONGEST + 4);
        for v in [
            vec![("hash", "AAAA")],
            vec![("hash", "AAAA"), ("cryptAlgorithmSid", "99")],
            vec![("hash", "?"), ("cryptAlgorithmSid", "14")],
            vec![("hash", &long), ("cryptAlgorithmSid", "14")],
            vec![("hash", "AAAA"), ("salt", &long), ("cryptAlgorithmSid", "14")],
            vec![("hash", "AAAA"), ("cryptAlgorithmSid", "14"), ("cryptSpinCount", "5000001")],
            vec![("hashValue", "AAAA"), ("algorithmName", "WHIRLPOOL")],
        ] {
            let p = read(&[vec![("edit", "readOnly"), on], v.clone()].concat()).unwrap();
            assert!(p.has_password() && p.opens("").is_none() && p.opens("x").is_none(), "{v:?}");
            let v = p.attributes();
            assert_eq!(read(&v.iter().map(|x| (x.0, x.1.as_str())).collect::<Vec<_>>()), Some(p));
        }
    }
}
