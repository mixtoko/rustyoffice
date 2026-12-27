//! The standard security handler of PDF 2.0 (ISO 32000-2, 7.6.4), revision 6: AES-256 with a
//! random file key, and one entry per password that gives it back. Only for writing.
use crate::primitives::{random, Aes, Hash, Secret};
use crate::{Error, Password, Result};
use zeroize::Zeroizing;

/// Longest password the format takes, in bytes of UTF-8.
pub const MAX_PASSWORD: usize = 127;

/// What someone who only has the password to open may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permissions {
    pub print: Print,
    pub modify: bool,
    /// Comments and filling in forms.
    pub annotate: bool,
    /// Copy text and pictures. Screen readers are always let in.
    pub copy: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Print {
    No,
    /// As a low-resolution image.
    Draft,
    Full,
}
impl Permissions {
    pub const ALL: Permissions = Permissions { print: Print::Full, modify: true, annotate: true, copy: true };
    /// The `/P` entry: bits counted from 1 in the specification.
    fn flags(self) -> i32 {
        let bit = |n: u32, on: bool| (on as u32) << (n - 1);
        let v = 0xFFFF_F0C0u32
            | bit(3, self.print != Print::No)
            | bit(12, self.print == Print::Full)
            | bit(4, self.modify)
            | bit(11, self.modify)
            | bit(5, self.copy)
            | bit(6, self.annotate)
            | bit(9, self.annotate)
            | bit(10, true);
        v as i32
    }
}

/// Everything needed to encrypt one file. Zeroed when dropped.
pub struct Keys {
    file: Secret,
    aes: Aes,
    dictionary: String,
    asks: bool,
    /// As the format wants it.
    owner: Password,
}

/// Password as the format wants it. Of SASLprep, the part that does not need Unicode tables:
/// odd spaces become plain ones, what is invisible goes away and control characters are refused.
pub(crate) fn prepare(p: &str) -> Result<Secret> {
    let mut o = Zeroizing::new(Vec::with_capacity(p.len()));
    for c in p.chars() {
        let c = match c {
            '\u{ad}' | '\u{34f}' | '\u{1806}' | '\u{180b}'..='\u{180d}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' => continue,
            '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => ' ',
            c if c.is_control() => return Err(Error::Unsupported("control characters in the password".into())),
            c => c,
        };
        o.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    if o.len() > MAX_PASSWORD {
        return Err(Error::Unsupported("password over 127 bytes".into()));
    }
    Ok(o)
}

/// Algorithm 2.B: the hash of a password, a salt and, for the owner, the user entry.
pub(crate) fn hash(password: &[u8], salt: &[u8], user: &[u8]) -> Result<Secret> {
    let mut k = Hash::Sha256.digest(&[password, salt, user]);
    let mut round = 0usize;
    loop {
        round += 1;
        let one = password.len() + k.len() + user.len();
        let mut e: Secret = Zeroizing::new(Vec::with_capacity(one * 64));
        for _ in 0..64 {
            e.extend_from_slice(password);
            e.extend_from_slice(&k);
            e.extend_from_slice(user);
        }
        Aes::new(&k[..16])?.cbc_encrypt(&k[16..32], &mut e);
        // The first 16 bytes as a number, modulo 3: 256 is 1 modulo 3, so the sum will do.
        let kind = match e[..16].iter().map(|b| *b as u32).sum::<u32>() % 3 {
            0 => Hash::Sha256,
            1 => Hash::Sha384,
            _ => Hash::Sha512,
        };
        k = kind.digest(&[&e]);
        if round >= 64 && e.last().is_some_and(|b| *b as usize + 32 <= round) {
            k.truncate(32);
            return Ok(k);
        }
    }
}

fn hex(b: &[u8]) -> String {
    use std::fmt::Write;
    b.iter().fold(String::with_capacity(b.len() * 2 + 2), |mut s, x| {
        let _ = write!(s, "{x:02X}");
        s
    })
}

impl std::fmt::Debug for Keys {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Keys(…)")
    }
}

impl Keys {
    /// Whether a password is asked for to open the file.
    pub fn asks(&self) -> bool {
        self.asks
    }
    /// The password that opens the file with every right.
    pub fn owner(&self) -> &str {
        self.owner.as_str()
    }
    /// `open` is asked to open the file; `owner` lifts the restrictions. Without `open` anyone
    /// opens it. Without `owner` a random one is used, so opening it never gives full rights
    /// by accident.
    pub fn new(open: Option<&Password>, owner: Option<&Password>, may: Permissions) -> Result<Keys> {
        let open = prepare(open.map_or("", |p| p.as_str()))?;
        let owner = match owner {
            Some(p) => prepare(p.as_str())?,
            None => Zeroizing::new(hex(&random(32)?).into_bytes()),
        };
        let file: Secret = Zeroizing::new(random(32)?);
        let entry = |password: &[u8], user: &[u8]| -> Result<(Vec<u8>, Vec<u8>)> {
            let salts = random(16)?;
            let mut v = hash(password, &salts[..8], user)?.to_vec();
            v.extend_from_slice(&salts);
            let mut wrapped = file.to_vec();
            Aes::new(&hash(password, &salts[8..], user)?)?.cbc_encrypt(&[0; 16], &mut wrapped);
            Ok((v, wrapped))
        };
        let (u, ue) = entry(&open, &[])?;
        let (o, oe) = entry(&owner, &u)?;
        let aes = Aes::new(&file)?;
        let p = may.flags();
        let mut perms = [0xFFu8; 16];
        perms[..4].copy_from_slice(&p.to_le_bytes());
        perms[8..12].copy_from_slice(b"Tadb");
        perms[12..].copy_from_slice(&random(4)?);
        // One block with a zero vector is ECB.
        aes.cbc_encrypt(&[0; 16], &mut perms);
        let dictionary = format!(
            "<</Filter/Standard/V 5/R 6/Length 256/P {p}/U<{}>/UE<{}>/O<{}>/OE<{}>/Perms<{}>/EncryptMetadata true/CF<</StdCF<</Type/CryptFilter/CFM/AESV3/AuthEvent/DocOpen/Length 32>>>>/StmF/StdCF/StrF/StdCF>>",
            hex(&u),
            hex(&ue),
            hex(&o),
            hex(&oe),
            hex(&perms)
        );
        let mut owner = String::from_utf8_lossy(&owner).into_owned();
        Ok(Keys { file, aes, dictionary, asks: !open.is_empty(), owner: Password::take(&mut owner) })
    }
    /// The `/Encrypt` dictionary, which is written as it is.
    pub fn dictionary(&self) -> &str {
        &self.dictionary
    }
    /// A string or a stream encrypted: its own random vector and then the data, padded.
    pub fn seal(&self, data: &[u8]) -> Result<Vec<u8>> {
        seal(&self.aes, data)
    }
    /// The key of the file, for the tests of whoever writes with it.
    #[doc(hidden)]
    pub fn unseal(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        unseal(&self.file, sealed)
    }
}

pub(crate) fn seal(aes: &Aes, data: &[u8]) -> Result<Vec<u8>> {
    let pad = 16 - data.len() % 16;
    let mut v = Vec::with_capacity(16 + data.len() + pad);
    v.extend_from_slice(&random(16)?);
    v.extend_from_slice(data);
    v.resize(v.len() + pad, pad as u8);
    let (iv, body) = v.split_at_mut(16);
    aes.cbc_encrypt(iv, body);
    Ok(v)
}

pub(crate) fn unseal(key: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < 32 || sealed.len() % 16 != 0 {
        return None;
    }
    let mut v = sealed[16..].to_vec();
    Aes::new(key).ok()?.cbc_decrypt(&sealed[..16], &mut v);
    let pad = *v.last()? as usize;
    ((1..=16).contains(&pad) && v[v.len() - pad..].iter().all(|b| *b as usize == pad)).then(|| {
        v.truncate(v.len() - pad);
        v
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn password(s: &str) -> Password {
        Password::take(&mut s.to_string())
    }
    fn value(d: &str, k: &str) -> Vec<u8> {
        let i = d.find(&format!("/{k}<")).unwrap() + k.len() + 2;
        let h = &d[i..i + d[i..].find('>').unwrap()];
        (0..h.len()).step_by(2).map(|j| u8::from_str_radix(&h[j..j + 2], 16).unwrap()).collect()
    }
    /// What a reader does with a password: the file key and whether it is the owner's.
    fn open(d: &str, p: &str) -> Option<(Vec<u8>, bool)> {
        let p = p.as_bytes();
        let (u, o) = (value(d, "U"), value(d, "O"));
        for (v, wrapped, extra, owner) in [(&o, "OE", &u[..], true), (&u, "UE", &[][..], false)] {
            if hash(p, &v[32..40], extra).unwrap()[..] == v[..32] {
                let mut k = value(d, wrapped);
                Aes::new(&hash(p, &v[40..48], extra).unwrap()).unwrap().cbc_decrypt(&[0; 16], &mut k);
                return Some((k, owner));
            }
        }
        None
    }

    #[test]
    fn each_password_gives_the_file_key() {
        let may = Permissions { print: Print::Draft, modify: false, annotate: false, copy: false };
        let k = Keys::new(Some(&password("abrir ñ")), Some(&password("dueña")), may).unwrap();
        let d = k.dictionary();
        assert_eq!((value(d, "U").len(), value(d, "O").len(), value(d, "UE").len(), value(d, "OE").len()), (48, 48, 32, 32));
        assert_eq!(open(d, "abrir ñ"), Some((k.file.to_vec(), false)));
        assert_eq!(open(d, "dueña"), Some((k.file.to_vec(), true)));
        assert_eq!(open(d, "otra"), None);
        assert_eq!(open(d, ""), None);
        // The permissions, also inside their encrypted copy.
        let mut perms = value(d, "Perms");
        k.aes.cbc_decrypt(&[0; 16], &mut perms);
        assert_eq!(&perms[8..12], b"Tadb");
        assert_eq!(i32::from_le_bytes(perms[..4].try_into().unwrap()), may.flags());
        assert!(d.contains(&format!("/P {}/", may.flags())));
        // Print in draft and nothing else but reading aloud.
        assert_eq!(may.flags() as u32 & 0xF3F, 0b0010_0000_0100);
        assert_eq!(Permissions::ALL.flags(), -4);
    }
    #[test]
    fn without_passwords_or_with_one() {
        let k = Keys::new(None, Some(&password("x")), Permissions::ALL).unwrap();
        assert_eq!(open(k.dictionary(), "").map(|x| x.1), Some(false));
        let k = Keys::new(Some(&password("x")), None, Permissions::ALL).unwrap();
        assert_eq!(open(k.dictionary(), "x").map(|x| x.1), Some(false));
        assert!(open(k.dictionary(), "").is_none());
    }
    #[test]
    fn nothing_repeats_and_everything_comes_back() {
        let p = password("a");
        let (a, b) = (Keys::new(Some(&p), None, Permissions::ALL).unwrap(), Keys::new(Some(&p), None, Permissions::ALL).unwrap());
        assert_ne!(a.dictionary(), b.dictionary());
        assert_ne!(a.file[..], b.file[..]);
        for n in [0, 1, 15, 16, 17, 1000] {
            let v = vec![7u8; n];
            let (x, y) = (a.seal(&v).unwrap(), a.seal(&v).unwrap());
            assert_ne!(x, y);
            assert_eq!(x.len() % 16, 0);
            assert_eq!(a.unseal(&x).unwrap(), v);
        }
        assert!(a.unseal(&[0; 16]).is_none());
    }
    #[test]
    fn password_rules() {
        assert_eq!(&prepare("a\u{a0}b\u{ad}c").unwrap()[..], b"a bc");
        assert!(prepare(&"ñ".repeat(64)).is_err());
        assert!(prepare(&"a".repeat(127)).is_ok());
        assert!(prepare("a\nb").is_err());
    }
}
