//! The list of what a version has, with the sum of each file, and its signature. The list comes from the
//! same place as the files: only the signature, made with a key that is not there, says who wrote it.
//! What it is asked for has the version in its name, so the list of an older one is of no use.
use signatures::crypto::{Hash, PublicKey, Scheme};
use signatures::der::{self, Reader};

pub const LIST: &str = "SHA256SUMS";
/// ECDSA P-256 over the SHA-256 of the list, as `openssl dgst -sha256 -sign` writes it.
pub const SIGNATURE: &str = "SHA256SUMS.sig";
/// More than any of the two has.
pub const LONGEST_LIST: u64 = 64 << 10;
pub const LONGEST_SIGNATURE: u64 = 256;

/// Whoever may sign a version: public keys (SubjectPublicKeyInfo, base64). More than one, to be able to
/// change them. Without any, nothing is installed from here, and the page is offered.
pub const KEYS: &[&str] = &["MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEZ8hnof0aaPyKneGD6XJ87ErdJhx8eobJGVnNGcSRfzF3fQ+AnIysfH3mORMAdXdQjBkIfb77G3VuOXgiexIa4A=="];

/// Whether one of the keys signed exactly this.
fn is_signed(list: &[u8], signature: &[u8], keys: &[&str]) -> bool {
    let digest = Hash::Sha256.digest(list);
    keys.iter().any(|k| {
        let Some(k) = signatures::base64::decode(k) else { return false };
        let Ok(k) = Reader::new(&k).expect(der::SEQUENCE).and_then(|t| PublicKey::from_spki(&t)) else { return false };
        matches!(k, PublicKey::P256(_)) && k.verify(Scheme::Ecdsa(Hash::Sha256), &digest, signature, true)
    })
}

/// The sum that a signed list has for a file.
pub fn sum(list: &[u8], signature: &[u8], keys: &[&str], file: &str) -> Result<[u8; 32], String> {
    if list.len() as u64 > LONGEST_LIST || signature.len() as u64 > LONGEST_SIGNATURE || !is_signed(list, signature, keys) {
        return Err("La firma de la versión no es válida".into());
    }
    listed(list, file).ok_or_else(|| "La lista de la versión no tiene este paquete".into())
}
/// What a list says of a file: nothing if it is not there, or if it is there twice.
pub fn listed(list: &[u8], file: &str) -> Option<[u8; 32]> {
    let mut found = None;
    for l in std::str::from_utf8(list).ok()?.lines() {
        // `sha256sum` puts a space or an asterisk before the name.
        let Some((sum, name)) = l.split_once(' ') else { continue };
        if name.strip_prefix([' ', '*']) != Some(file) {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(hex(sum)?);
    }
    found
}
fn hex(s: &str) -> Option<[u8; 32]> {
    let b = s.as_bytes();
    if b.len() != 64 || !b.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut o = [0; 32];
    for (i, x) in o.iter_mut().enumerate() {
        *x = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(o)
}

/// A key for the tests, that anybody can work out: it signs nothing else.
#[cfg(test)]
pub mod testing {
    use signatures::crypto::{Hash, PrivateKey, PublicKey};
    use signatures::der::{self, write};

    const EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1];
    const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 3, 1, 7];
    pub struct Signer(PrivateKey, pub Vec<u8>);
    impl Signer {
        pub fn new(seed: u8) -> Signer {
            let key = write::seq(&[&write::unsigned(&[1]), &write::tlv(der::OCTET_STRING, &[seed; 32])]);
            let info = write::seq(&[&write::unsigned(&[0]), &write::seq(&[&write::oid(EC), &write::oid(P256)]), &write::tlv(der::OCTET_STRING, &key)]);
            Signer(PrivateKey::from_pkcs8(&info).unwrap(), info)
        }
        pub fn public(&self) -> String {
            let PublicKey::P256(k) = self.0.public() else { panic!() };
            let mut bits = vec![0];
            bits.extend_from_slice(k.to_sec1_point(false).as_bytes());
            signatures::base64::encode(&write::seq(&[&write::seq(&[&write::oid(EC), &write::oid(P256)]), &write::tlv(der::BIT_STRING, &bits)]))
        }
        pub fn sign(&self, b: &[u8]) -> Vec<u8> {
            self.0.sign(&Hash::Sha256.digest(b), true).unwrap()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Signer;
    use super::*;

    const LINE: &str = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d";

    #[test]
    fn only_what_was_signed() {
        let (ours, other) = (Signer::new(7), Signer::new(8));
        let (key, foreign) = (ours.public(), other.public());
        let list = format!("{LINE}  a.tar.gz\n").into_bytes();
        let s = ours.sign(&list);
        let get = |l: &[u8], s: &[u8], k: &[&str]| sum(l, s, k, "a.tar.gz");
        assert_eq!(get(&list, &s, &[&key]).unwrap()[..2], [0x2f, 0xca]);
        assert!(get(&list, &s, &[&foreign, &key]).is_ok(), "any of them");
        let mut changed = list.clone();
        changed[0] = b'3';
        let mut cut = s.clone();
        cut.pop();
        let mut long = s.clone();
        long.push(0);
        for (l, s, k) in [(&changed, &s, &key), (&list, &other.sign(&list), &key), (&list, &s, &foreign), (&list, &vec![], &key), (&list, &cut, &key), (&list, &long, &key), (&list, &s, &"x".to_string())] {
            assert!(get(l, s, &[k]).unwrap_err().contains("firma"));
        }
        assert!(get(&list, &s, &[]).is_err(), "without a key nobody signs");
        let huge = vec![b'\n'; LONGEST_LIST as usize + 1];
        assert!(get(&huge, &ours.sign(&huge), &[&key]).is_err());
        assert!(sum(&list, &s, &[&key], "b.tar.gz").unwrap_err().contains("paquete"));
    }
    /// The order with which a version is signed gives what is checked here.
    #[test]
    fn as_openssl_signs() {
        let d = testdir::TempDir::new("openssl-signs");
        let k = Signer::new(7);
        std::fs::create_dir_all(&*d).unwrap();
        let list = format!("{LINE}  a.tar.gz\n");
        std::fs::write(d.join(LIST), &list).unwrap();
        std::fs::write(d.join("key.pem"), format!("-----BEGIN {0}-----\n{1}\n-----END {0}-----\n", "PRIVATE KEY", signatures::base64::encode(&k.1))).unwrap();
        let run = |a: &[&str]| std::process::Command::new("openssl").args(a).current_dir(&*d).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
        if !run(&["version"]) {
            return;
        }
        assert!(run(&["dgst", "-sha256", "-sign", "key.pem", "-out", SIGNATURE, LIST]));
        assert!(run(&["pkey", "-in", "key.pem", "-pubout", "-outform", "DER", "-out", "public.der"]));
        let key = signatures::base64::encode(&std::fs::read(d.join("public.der")).unwrap());
        assert_eq!(key, k.public());
        assert!(sum(list.as_bytes(), &std::fs::read(d.join(SIGNATURE)).unwrap(), &[&key], "a.tar.gz").is_ok());
    }
    #[test]
    fn what_a_list_says() {
        let find = |s: &str| listed(s.as_bytes(), "a.tar.gz").is_some();
        assert!(find(&format!("x\n{LINE} *b\n{LINE} *a.tar.gz\r\n")));
        for s in [format!("{LINE}  xa.tar.gz"), format!("{LINE}  ../a.tar.gz"), format!("{LINE} a.tar.gz"), format!("{}  a.tar.gz", &LINE[1..]), format!("+{}  a.tar.gz", &LINE[1..]), format!("{LINE}  a.tar.gz\n{LINE}  a.tar.gz"), String::new()] {
            assert!(!find(&s), "{s}");
        }
        assert!(listed(b"\xff", "a").is_none());
    }
    /// The keys of the program, if there is any, are of the kind that is checked.
    #[test]
    fn the_keys_are_understood() {
        for k in KEYS {
            let k = signatures::base64::decode(k).unwrap();
            assert!(matches!(PublicKey::from_spki(&Reader::new(&k).expect(der::SEQUENCE).unwrap()), Ok(PublicKey::P256(_))));
        }
    }
}
