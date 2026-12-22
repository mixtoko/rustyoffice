//! Helpers of the tests: the test certificates and small packages made in code.
use crate::pkcs12::{self, Identity};
use crate::trust::Store;
use crate::x509::Certificate;
use std::io::Write;

pub fn data(n: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/data/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
pub fn cert(n: &str) -> Certificate {
    Certificate::from_pem(&String::from_utf8(data(n)).unwrap()).remove(0)
}
pub fn identity(n: &str) -> Identity {
    pkcs12::open(&data(n), "prueba").unwrap()
}
/// A store with the test root only.
pub fn store() -> Store {
    Store { roots: vec![cert("root.pem")], source: "test".into() }
}
/// A ZIP with these entries, the first one stored.
pub fn zip(parts: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (i, (n, b)) in parts.iter().enumerate() {
        let m = if i == 0 { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
        z.start_file(*n, zip::write::SimpleFileOptions::default().compression_method(m)).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}
/// The entries of a ZIP.
pub fn unzip(b: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut v = vec![];
            std::io::Read::read_to_end(&mut f, &mut v).unwrap();
            (f.name().unwrap().to_string(), v)
        })
        .collect()
}
/// The same ZIP with one entry changed (or added, or removed with `None`).
pub fn replace(b: &[u8], name: &str, new: Option<&[u8]>) -> Vec<u8> {
    let mut parts = unzip(b);
    match parts.iter().position(|p| p.0 == name) {
        Some(i) => match new {
            Some(n) => parts[i].1 = n.to_vec(),
            None => {
                parts.remove(i);
            }
        },
        None => parts.push((name.to_string(), new.unwrap_or_default().to_vec())),
    }
    let refs: Vec<(&str, &[u8])> = parts.iter().map(|(n, b)| (n.as_str(), b.as_slice())).collect();
    zip(&refs)
}

pub const CONTENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text><text:p>Hola firma</text:p></office:text></office:body></office:document-content>"#;
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">
 <manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="application/vnd.oasis.opendocument.text"/>
 <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
 <manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
 <manifest:file-entry manifest:full-path="Pictures/a b.png" manifest:media-type="image/png"/>
</manifest:manifest>"#;
const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" office:version="1.3"/>"#;

/// A small text document.
pub fn odt() -> Vec<u8> {
    zip(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("content.xml", CONTENT.as_bytes()),
        ("styles.xml", STYLES.as_bytes()),
        ("Pictures/a b.png", b"\x89PNG not really"),
        ("META-INF/manifest.xml", MANIFEST.as_bytes()),
    ])
}

pub const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Hola firma</w:t></w:r></w:p></w:body></w:document>"#;

/// A small Word document.
pub fn docx() -> Vec<u8> {
    zip(&[
        ("[Content_Types].xml", br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#),
        ("_rels/.rels", br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#),
        ("word/document.xml", DOCUMENT.as_bytes()),
        ("word/_rels/document.xml.rels", br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/a.png"/></Relationships>"#),
        ("word/media/a.png", b"\x89PNG not really"),
        ("docProps/core.xml", br#"<?xml version="1.0" encoding="UTF-8"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"/>"#),
    ])
}
