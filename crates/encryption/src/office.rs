//! Encrypted OOXML ([MS-OFFCRYPTO]): a compound file with `EncryptionInfo` and
//! `EncryptedPackage`, which holds the whole .docx, .xlsx or .pptx ZIP.
//!
//! Reads Agile encryption (Office 2010 and later: AES with SHA-1 to SHA-512, password key
//! encryptor, data integrity HMAC) and Standard encryption (Office 2007 and LibreOffice:
//! AES-ECB with SHA-1). Writes Agile AES-256 with SHA-512, as Office does today.
use crate::cfb_writer::{self, Node};
use crate::primitives::{base64_decode, base64_encode, fit, random, Aes, Hash, Secret};
use crate::{xml, Error, Result, MAX_SIZE};
use binary::cfb::Cfb;
use zeroize::Zeroizing;

/// Block keys of the Agile password key encryptor and data integrity ([MS-OFFCRYPTO] 2.3.4.11-14).
const VERIFIER_INPUT: [u8; 8] = [0xfe, 0xa7, 0xd2, 0x76, 0x3b, 0x4b, 0x9e, 0x79];
const VERIFIER_VALUE: [u8; 8] = [0xd7, 0xaa, 0x0f, 0x6d, 0x30, 0x61, 0x34, 0x4e];
const KEY_VALUE: [u8; 8] = [0x14, 0x6e, 0x0b, 0xe7, 0xab, 0xac, 0xd0, 0xd6];
const HMAC_KEY: [u8; 8] = [0x5f, 0xb2, 0xad, 0x01, 0x0c, 0xb9, 0xe1, 0xf6];
const HMAC_VALUE: [u8; 8] = [0xa0, 0x67, 0x7f, 0x02, 0xb2, 0x2c, 0x84, 0x33];
const SEGMENT: usize = 4096;
/// Office never goes beyond ten million; more would only be a way to hang the reader.
const MAX_SPIN: u32 = 10_000_000;
const SPIN: u32 = 100_000;

fn damaged(what: &str) -> Error {
    Error::Damaged(what.into())
}

/// Whether a compound file is an encrypted OOXML package (and not a legacy binary).
pub fn is_encrypted_package(b: &[u8]) -> bool {
    Cfb::open(b).is_ok_and(|c| c.find("EncryptedPackage").is_some() && c.find("EncryptionInfo").is_some())
}

fn utf16(password: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(password.encode_utf16().flat_map(|c| c.to_le_bytes()).collect())
}

/// How much the decryption could tell about changes to the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integrity {
    /// Agile encryption with its HMAC, which matched.
    Checked,
    /// Agile encryption without the `dataIntegrity` element: nothing tells a changed file.
    Missing,
    /// Standard encryption, which has no integrity check by design.
    NotInScheme,
}

/// The plain ZIP inside an encrypted OOXML file.
pub fn decrypt(b: &[u8], password: &str) -> Result<Vec<u8>> {
    decrypt_checked(b, password).map(|d| d.0)
}

/// The plain ZIP inside an encrypted OOXML file, and whether its integrity was checked.
pub fn decrypt_checked(b: &[u8], password: &str) -> Result<(Vec<u8>, Integrity)> {
    let c = Cfb::open(b).map_err(|_| damaged("compound file"))?;
    let info = c.stream("EncryptionInfo").ok_or_else(|| damaged("no EncryptionInfo"))?;
    let package = c.stream("EncryptedPackage").ok_or_else(|| damaged("no EncryptedPackage"))?;
    if info.len() < 8 || package.len() < 8 {
        return Err(damaged("short streams"));
    }
    let size = u64::from_le_bytes(package[..8].try_into().unwrap_or_default());
    if size > MAX_SIZE as u64 || size > package.len() as u64 {
        return Err(damaged("package size"));
    }
    let (major, minor) = (u16::from_le_bytes([info[0], info[1]]), u16::from_le_bytes([info[2], info[3]]));
    match (major, minor) {
        (4, 4) => agile(&info[8..], &package, size as usize, Secrets::Password(password)),
        (2..=4, 2) => standard(&info[8..], &package, size as usize, password).map(|v| (v, Integrity::NotInScheme)),
        (3 | 4, 3) => Err(Error::Unsupported("extensible encryption".into())),
        _ => Err(Error::Unsupported(format!("encryption version {major}.{minor}"))),
    }
}

/// Parameters of a `keyData` or `p:encryptedKey` element.
struct Params {
    hash: Hash,
    key_bytes: usize,
    block: usize,
    salt: Vec<u8>,
}

fn params(t: &xml::Tag) -> Result<Params> {
    let cipher = t.get("cipherAlgorithm").unwrap_or("AES");
    let chaining = t.get("cipherChaining").unwrap_or("ChainingModeCBC");
    if !cipher.eq_ignore_ascii_case("AES") || chaining != "ChainingModeCBC" {
        return Err(Error::Unsupported(format!("{cipher} {chaining}")));
    }
    let num = |n: &str| t.get(n).and_then(|v| v.trim().parse::<usize>().ok()).ok_or_else(|| damaged(n));
    let key_bits = num("keyBits")?;
    let block = num("blockSize")?;
    if !matches!(key_bits, 128 | 192 | 256) || block != 16 {
        return Err(Error::Unsupported(format!("AES-{key_bits}, block {block}")));
    }
    let salt = t.get("saltValue").and_then(base64_decode).filter(|s| !s.is_empty()).ok_or_else(|| damaged("saltValue"))?;
    Ok(Params { hash: Hash::from_office(t.get("hashAlgorithm").unwrap_or("SHA1"))?, key_bytes: key_bits / 8, block, salt })
}

/// Hash of salt and password, rehashed `spin` times ([MS-OFFCRYPTO] 2.3.4.11).
fn spun(hash: Hash, salt: &[u8], password: &str, spin: u32) -> Secret {
    let mut h = hash.digest(&[salt, &utf16(password)]);
    for i in 0..spin {
        h = hash.digest(&[&i.to_le_bytes(), &h]);
    }
    h
}

fn b64(t: &xml::Tag, n: &str) -> Result<Vec<u8>> {
    t.get(n).and_then(base64_decode).ok_or_else(|| damaged(n))
}

fn cbc_decrypt(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Secret> {
    let mut v = Zeroizing::new(data.to_vec());
    let n = v.len() / 16 * 16;
    v.truncate(n);
    Aes::new(key)?.cbc_decrypt(iv, &mut v);
    Ok(v)
}

/// What opens an Agile package: the password, or the key it was just encrypted with.
enum Secrets<'a> {
    Password(&'a str),
    Key(&'a Key),
}

fn agile(xml_bytes: &[u8], package: &[u8], size: usize, with: Secrets) -> Result<(Vec<u8>, Integrity)> {
    let text = std::str::from_utf8(xml_bytes).map_err(|_| damaged("descriptor"))?;
    let tags: Vec<xml::Tag> = xml::tags(text).collect();
    let key_data = params(tags.iter().find(|t| t.name == "keyData" && !t.closing).ok_or_else(|| damaged("keyData"))?)?;
    let enc = tags
        .iter()
        .find(|t| t.name == "encryptedKey" && t.get("spinCount").is_some())
        .ok_or_else(|| Error::Unsupported("no password key encryptor".into()))?;
    let p = params(enc)?;
    let spin: u32 = enc.get("spinCount").and_then(|s| s.trim().parse().ok()).filter(|s| *s <= MAX_SPIN).ok_or_else(|| damaged("spinCount"))?;
    let h = match with {
        Secrets::Password(password) => spun(p.hash, &p.salt, password, spin),
        Secrets::Key(k) => k.hash.clone(),
    };
    let iv = fit(&p.salt, p.block, 0);
    let key_for = |block_key: &[u8]| fit(&p.hash.digest(&[&h, block_key]), p.key_bytes, 0x36);

    let input = cbc_decrypt(&key_for(&VERIFIER_INPUT), &iv, &b64(enc, "encryptedVerifierHashInput")?)?;
    let value = cbc_decrypt(&key_for(&VERIFIER_VALUE), &iv, &b64(enc, "encryptedVerifierHashValue")?)?;
    let salt_size = enc.get("saltSize").and_then(|s| s.parse::<usize>().ok()).unwrap_or(16).min(input.len());
    let expected = p.hash.digest(&[&input[..salt_size]]);
    if value.len() < expected.len() || value[..expected.len()] != expected[..] {
        return Err(Error::WrongPassword);
    }
    let secret = cbc_decrypt(&key_for(&KEY_VALUE), &iv, &b64(enc, "encryptedKeyValue")?)?;
    if secret.len() < key_data.key_bytes {
        return Err(damaged("encryptedKeyValue"));
    }
    let secret = fit(&secret, key_data.key_bytes, 0);

    // Data integrity: an HMAC of the whole stream, so a tampered package is not opened.
    let di = tags.iter().find(|t| t.name == "dataIntegrity");
    let integrity = if di.is_some() { Integrity::Checked } else { Integrity::Missing };
    if let Some(di) = di {
        let kd = &key_data;
        let block_iv = |k: &[u8]| fit(&kd.hash.digest(&[&kd.salt, k]), kd.block, 0);
        let hmac_key = cbc_decrypt(&secret, &block_iv(&HMAC_KEY), &b64(di, "encryptedHmacKey")?)?;
        let hmac_value = cbc_decrypt(&secret, &block_iv(&HMAC_VALUE), &b64(di, "encryptedHmacValue")?)?;
        let n = kd.hash.size();
        if hmac_key.len() < n || hmac_value.len() < n {
            return Err(damaged("dataIntegrity"));
        }
        if kd.hash.hmac(&hmac_key[..n], package) != hmac_value[..n] {
            return Err(Error::Damaged("the integrity check failed: the file was changed or is damaged".into()));
        }
    }

    let aes = Aes::new(&secret)?;
    let data = &package[8..];
    let mut out = Vec::with_capacity(data.len());
    for (i, segment) in data.chunks(SEGMENT).enumerate() {
        let iv = fit(&key_data.hash.digest(&[&key_data.salt, &(i as u32).to_le_bytes()]), key_data.block, 0);
        let start = out.len();
        out.extend_from_slice(&segment[..segment.len() / 16 * 16]);
        aes.cbc_decrypt(&iv, &mut out[start..]);
    }
    if out.len() < size {
        return Err(damaged("truncated package"));
    }
    out.truncate(size);
    Ok((out, integrity))
}

fn standard(info: &[u8], package: &[u8], size: usize, password: &str) -> Result<Vec<u8>> {
    let u32_at = |i: usize| info.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| damaged("EncryptionInfo"));
    // After the version and flags: header size, the header, then the verifier.
    let header_size = u32_at(0)? as usize;
    let h = 4;
    let alg = u32_at(h + 8)?;
    let alg_hash = u32_at(h + 12)?;
    let key_bits = u32_at(h + 16)?;
    let key_bytes = match (alg, key_bits) {
        (0x660E, _) => 16,
        (0x660F, _) => 24,
        (0x6610, _) => 32,
        // Some writers leave AlgID empty and give only the size.
        (0, 128 | 192 | 256) => key_bits as usize / 8,
        (0x6801, _) => return Err(Error::Unsupported("RC4 CryptoAPI".into())),
        _ => return Err(Error::Unsupported(format!("algorithm {alg:#x}"))),
    };
    if alg_hash != 0x8004 && alg_hash != 0 {
        return Err(Error::Unsupported(format!("hash {alg_hash:#x}")));
    }
    let v = h.checked_add(header_size).ok_or_else(|| damaged("header size"))?;
    let salt_size = u32_at(v)? as usize;
    if salt_size != 16 {
        return Err(damaged("salt size"));
    }
    let salt = info.get(v + 4..v + 20).ok_or_else(|| damaged("salt"))?;
    let verifier = info.get(v + 20..v + 36).ok_or_else(|| damaged("verifier"))?;
    let verifier_hash = info.get(v + 40..v + 72).ok_or_else(|| damaged("verifier hash"))?;
    let key = standard_key(salt, password, key_bytes);
    let aes = Aes::new(&key)?;
    let mut plain_verifier = Zeroizing::new(verifier.to_vec());
    aes.ecb_decrypt(&mut plain_verifier);
    let mut vh = Zeroizing::new(verifier_hash.to_vec());
    aes.ecb_decrypt(&mut vh);
    if Hash::Sha1.digest(&[&plain_verifier])[..] != vh[..20] {
        return Err(Error::WrongPassword);
    }
    let data = &package[8..];
    let mut out = data[..data.len() / 16 * 16].to_vec();
    aes.ecb_decrypt(&mut out);
    if out.len() < size {
        return Err(damaged("truncated package"));
    }
    out.truncate(size);
    Ok(out)
}

/// Key of Standard encryption ([MS-OFFCRYPTO] 2.3.4.7): 50,000 SHA-1 rounds and the
/// CryptDeriveKey expansion.
fn standard_key(salt: &[u8], password: &str, key_bytes: usize) -> Secret {
    let h = spun(Hash::Sha1, salt, password, 50_000);
    let last = Hash::Sha1.digest(&[&h, &0u32.to_le_bytes()]);
    let mut b1 = Zeroizing::new([0x36u8; 64]);
    let mut b2 = Zeroizing::new([0x5Cu8; 64]);
    for (k, x) in last.iter().enumerate() {
        b1[k] ^= x;
        b2[k] ^= x;
    }
    let mut x = Hash::Sha1.digest(&[&b1[..]]);
    x.extend_from_slice(&Hash::Sha1.digest(&[&b2[..]]));
    fit(&x, key_bytes, 0)
}

/// The costly half of a password: hashed with its own salt, once. Files encrypted with it share
/// that salt, and each has its own package key.
pub struct Key {
    salt: Vec<u8>,
    hash: Secret,
    spin: u32,
}

impl Key {
    pub fn new(password: &str) -> Result<Key> {
        Key::with_spin(password, SPIN)
    }
    fn with_spin(password: &str, spin: u32) -> Result<Key> {
        let salt = random(16)?;
        Ok(Key { hash: spun(Hash::Sha512, &salt, password, spin), salt, spin })
    }
}

/// Encrypts an OOXML package with Agile AES-256 and SHA-512, like Office.
pub fn encrypt(package: &[u8], password: &str) -> Result<Vec<u8>> {
    encrypt_with(package, &Key::new(password)?)
}

/// Like `encrypt`, with a key already derived. The result is decrypted again with it: a
/// package that would not open is never returned.
pub fn encrypt_with_key(package: &[u8], key: &Key) -> Result<Vec<u8>> {
    let out = encrypt_with(package, key)?;
    let c = Cfb::open(&out).map_err(|_| damaged("compound file"))?;
    let (info, sealed) = (c.stream("EncryptionInfo").unwrap_or_default(), c.stream("EncryptedPackage").unwrap_or_default());
    let info = info.get(8..).ok_or_else(|| damaged("EncryptionInfo"))?;
    if sealed.len() < 8 || agile(info, &sealed, package.len(), Secrets::Key(key))?.0 != package {
        return Err(damaged("the encrypted package does not open"));
    }
    Ok(out)
}

/// Like `encrypt`, with `spin` rounds instead of Office's 100,000: cheap files for the fuzzer
/// and the tests. Never for files a user keeps.
#[doc(hidden)]
pub fn encrypt_with_spin(package: &[u8], password: &str, spin: u32) -> Result<Vec<u8>> {
    encrypt_with(package, &Key::with_spin(password, spin)?)
}

fn encrypt_with(package: &[u8], key: &Key) -> Result<Vec<u8>> {
    let hash = Hash::Sha512;
    let (key_bytes, block) = (32, 16);
    let secret: Secret = Zeroizing::new(random(key_bytes)?);
    let key_salt = random(16)?;
    let (pw_salt, spin, h) = (&key.salt, key.spin, &key.hash);

    let mut stream = Vec::with_capacity(8 + package.len().div_ceil(16) * 16);
    stream.extend_from_slice(&(package.len() as u64).to_le_bytes());
    let aes = Aes::new(&secret)?;
    for (i, segment) in package.chunks(SEGMENT).enumerate() {
        let iv = fit(&hash.digest(&[&key_salt, &(i as u32).to_le_bytes()]), block, 0);
        let start = stream.len();
        stream.extend_from_slice(segment);
        stream.resize(start + segment.len().div_ceil(16) * 16, 0);
        aes.cbc_encrypt(&iv, &mut stream[start..]);
    }
    let cbc = |key: &[u8], iv: &[u8], plain: &[u8]| -> Result<String> {
        let mut v = Zeroizing::new(plain.to_vec());
        let n = v.len().div_ceil(16) * 16;
        v.resize(n, 0);
        Aes::new(key)?.cbc_encrypt(iv, &mut v);
        Ok(base64_encode(&v))
    };
    let block_iv = |k: &[u8]| fit(&hash.digest(&[&key_salt, k]), block, 0);
    let hmac_key: Secret = Zeroizing::new(random(hash.size())?);
    let hmac_value = hash.hmac(&hmac_key, &stream);
    let enc_hmac_key = cbc(&secret, &block_iv(&HMAC_KEY), &hmac_key)?;
    let enc_hmac_value = cbc(&secret, &block_iv(&HMAC_VALUE), &hmac_value)?;

    let key_for = |block_key: &[u8]| fit(&hash.digest(&[h, block_key]), key_bytes, 0x36);
    let iv = fit(pw_salt, block, 0);
    let verifier: Secret = Zeroizing::new(random(16)?);
    let enc_input = cbc(&key_for(&VERIFIER_INPUT), &iv, &verifier)?;
    let enc_value = cbc(&key_for(&VERIFIER_VALUE), &iv, &hash.digest(&[&verifier]))?;
    let enc_key = cbc(&key_for(&KEY_VALUE), &iv, &secret)?;

    let common = format!(
        r#"saltSize="16" blockSize="16" keyBits="256" hashSize="{}" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="{}""#,
        hash.size(),
        hash.office_name()
    );
    let descriptor = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
<encryption xmlns=\"http://schemas.microsoft.com/office/2006/encryption\" xmlns:p=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\" xmlns:c=\"http://schemas.microsoft.com/office/2006/keyEncryptor/certificate\">\
<keyData {common} saltValue=\"{}\"/>\
<dataIntegrity encryptedHmacKey=\"{enc_hmac_key}\" encryptedHmacValue=\"{enc_hmac_value}\"/>\
<keyEncryptors><keyEncryptor uri=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\">\
<p:encryptedKey spinCount=\"{spin}\" {common} saltValue=\"{}\" encryptedVerifierHashInput=\"{enc_input}\" encryptedVerifierHashValue=\"{enc_value}\" encryptedKeyValue=\"{enc_key}\"/>\
</keyEncryptor></keyEncryptors></encryption>",
        base64_encode(&key_salt),
        base64_encode(pw_salt),
    );
    let mut info = vec![4, 0, 4, 0, 0x40, 0, 0, 0];
    info.extend_from_slice(descriptor.as_bytes());

    let ds = data_spaces();
    Ok(cfb_writer::write(&[
        Node::Stream("EncryptionInfo", &info),
        Node::Stream("EncryptedPackage", &stream),
        Node::Storage(
            "\u{6}DataSpaces",
            vec![
                Node::Stream("Version", &ds.version),
                Node::Stream("DataSpaceMap", &ds.map),
                Node::Storage("DataSpaceInfo", vec![Node::Stream("StrongEncryptionDataSpace", &ds.info)]),
                Node::Storage("TransformInfo", vec![Node::Storage("StrongEncryptionTransform", vec![Node::Stream("\u{6}Primary", &ds.primary)])]),
            ],
        ),
    ]))
}

struct DataSpaces {
    version: Vec<u8>,
    map: Vec<u8>,
    info: Vec<u8>,
    primary: Vec<u8>,
}

/// UNICODE-LP-P4: byte length, UTF-16LE, padded to four bytes.
fn lp(o: &mut Vec<u8>, s: &str) {
    let u: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    o.extend_from_slice(&(u.len() as u32).to_le_bytes());
    o.extend_from_slice(&u);
    o.resize(o.len().div_ceil(4) * 4, 0);
}

/// The `\x06DataSpaces` storage Office expects next to an encrypted package ([MS-OFFCRYPTO] 2.1).
fn data_spaces() -> DataSpaces {
    let w32 = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
    let versions = |o: &mut Vec<u8>| (0..3).for_each(|_| o.extend_from_slice(&[1, 0, 0, 0]));
    let mut version = vec![];
    lp(&mut version, "Microsoft.Container.DataSpaces");
    versions(&mut version);
    let mut entry = vec![];
    w32(&mut entry, 1);
    w32(&mut entry, 0);
    lp(&mut entry, "EncryptedPackage");
    lp(&mut entry, "StrongEncryptionDataSpace");
    let mut map = vec![];
    w32(&mut map, 8);
    w32(&mut map, 1);
    w32(&mut map, entry.len() as u32 + 4);
    map.extend_from_slice(&entry);
    let mut info = vec![];
    w32(&mut info, 8);
    w32(&mut info, 1);
    lp(&mut info, "StrongEncryptionTransform");
    let mut primary = vec![];
    let id = "{FF9A3F03-56EF-4613-BDD5-5A41C1D07246}";
    w32(&mut primary, 12 + id.len() as u32 * 2);
    w32(&mut primary, 1);
    lp(&mut primary, id);
    lp(&mut primary, "Microsoft.Container.EncryptionTransform");
    versions(&mut primary);
    // EncryptionTransformInfo: no name, block size 0, cipher mode 0, reserved 4.
    for v in [0, 0, 0, 4] {
        w32(&mut primary, v);
    }
    DataSpaces { version, map, info, primary }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip_like() -> Vec<u8> {
        let mut v = b"PK\x03\x04".to_vec();
        v.extend((0..10_000u32).map(|i| (i % 251) as u8));
        v
    }

    #[test]
    fn agile_round_trip_and_wrong_password() {
        let plain = zip_like();
        let f = encrypt(&plain, "contraseña ñ").unwrap();
        assert!(is_encrypted_package(&f));
        assert!(binary::kind(&f) == Some(binary::Kind::Encrypted));
        assert_eq!(decrypt_checked(&f, "contraseña ñ").unwrap(), (plain.clone(), Integrity::Checked));
        assert_eq!(decrypt(&f, "contrasena n"), Err(Error::WrongPassword));
        // Without its dataIntegrity element it still opens, but says nothing was checked.
        let c = Cfb::open(&f).unwrap();
        let info = c.stream("EncryptionInfo").unwrap();
        let text = String::from_utf8_lossy(&info[8..]).into_owned();
        let (a, b) = (text.find("<dataIntegrity").unwrap(), text.find("<keyEncryptors").unwrap());
        let stripped = format!("{}{}", &text[..a], &text[b..]);
        let mut info2 = info[..8].to_vec();
        info2.extend_from_slice(stripped.as_bytes());
        let g = crate::cfb_writer::write(&[crate::cfb_writer::Node::Stream("EncryptionInfo", &info2), crate::cfb_writer::Node::Stream("EncryptedPackage", &c.stream("EncryptedPackage").unwrap())]);
        assert_eq!(decrypt_checked(&g, "contraseña ñ").unwrap(), (plain.clone(), Integrity::Missing));
        // A changed byte in the package is caught by the HMAC.
        let c = Cfb::open(&f).unwrap();
        let pkg = c.stream("EncryptedPackage").unwrap();
        let at = f.windows(64).position(|w| w == &pkg[100..164]).unwrap();
        let mut g = f.clone();
        g[at] ^= 1;
        assert!(matches!(decrypt(&g, "contraseña ñ"), Err(Error::Damaged(_))));
    }

    #[test]
    fn one_key_for_several_files() {
        let k = Key::new("clavé").unwrap();
        let (a, b) = (encrypt_with_key(&zip_like(), &k).unwrap(), encrypt_with_key(&zip_like(), &k).unwrap());
        assert!(a != b);
        for f in [a, b] {
            assert_eq!(decrypt_checked(&f, "clavé").unwrap(), (zip_like(), Integrity::Checked));
            assert_eq!(decrypt(&f, "clave"), Err(Error::WrongPassword));
        }
    }

    #[test]
    fn standard_round_trip() {
        // Build a Standard file the way LibreOffice does, with this module's own key derivation.
        let salt = [7u8; 16];
        let key = standard_key(&salt, "secret", 16);
        let aes = Aes::new(&key).unwrap();
        let verifier = [3u8; 16];
        let mut enc_ver = verifier;
        aes.ecb_encrypt(&mut enc_ver);
        let mut vh = Hash::Sha1.digest(&[&verifier]).to_vec();
        vh.resize(32, 0);
        aes.ecb_encrypt(&mut vh);
        let mut info = vec![3, 0, 2, 0, 0x24, 0, 0, 0];
        let mut header = vec![];
        for v in [0x24u32, 0, 0x660E, 0x8004, 128, 0x18, 0, 0] {
            header.extend_from_slice(&v.to_le_bytes());
        }
        header.extend_from_slice(&[0, 0]);
        info.extend_from_slice(&(header.len() as u32).to_le_bytes());
        info.extend_from_slice(&header);
        info.extend_from_slice(&16u32.to_le_bytes());
        info.extend_from_slice(&salt);
        info.extend_from_slice(&enc_ver);
        info.extend_from_slice(&20u32.to_le_bytes());
        info.extend_from_slice(&vh);
        let plain = zip_like();
        let mut data = plain.clone();
        data.resize(data.len().div_ceil(16) * 16, 0);
        aes.ecb_encrypt(&mut data);
        let mut pkg = (plain.len() as u64).to_le_bytes().to_vec();
        pkg.extend_from_slice(&data);
        let f = cfb_writer::write(&[Node::Stream("EncryptionInfo", &info), Node::Stream("EncryptedPackage", &pkg)]);
        assert_eq!(decrypt(&f, "secret").unwrap(), plain);
        assert_eq!(decrypt(&f, "Secret"), Err(Error::WrongPassword));
    }

    #[test]
    fn broken_files_do_not_panic() {
        let f = encrypt_with_spin(&zip_like(), "x", 1000).unwrap();
        let mut seed = 12345u32;
        for _ in 0..200 {
            let mut g = f.clone();
            for _ in 0..4 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let i = seed as usize % g.len();
                g[i] ^= (seed >> 16) as u8 | 1;
            }
            let _ = decrypt(&g, "x");
        }
        for n in [0, 8, 511, 512, 2000] {
            let _ = decrypt(&f[..n.min(f.len())], "x");
        }
    }
}
