//! Document properties (File > Properties): title, subject, author, keywords, comments and
//! category, read from and written to `docProps/core.xml` (OOXML) or `meta.xml`
//! (OpenDocument). Writing changes only those elements: everything else in the part, and
//! every other part, stays byte for byte.
use crate::xml::Nodo;
use crate::Paquete;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Propiedades {
    pub titulo: String,
    pub asunto: String,
    pub autor: String,
    /// Separated by commas.
    pub palabras: String,
    pub comentarios: String,
    pub categoria: String,
    /// Read only: ISO 8601 dates, and who saved it last.
    pub creado: String,
    pub modificado: String,
    pub ultimo: String,
}

/// Longest text kept from a damaged or hostile file, per field.
const MAX_CAMPO: usize = 4000;
const CORE: &str = "docProps/core.xml";
const TIPO_CORE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const REL_CORE: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const NS: &[(&str, &str)] = &[
    ("cp", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties"),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("dcterms", "http://purl.org/dc/terms/"),
    ("meta", "urn:oasis:names:tc:opendocument:xmlns:meta:1.0"),
];

fn corto(s: &str) -> String {
    s.trim().chars().take(MAX_CAMPO).collect()
}
fn hijo(n: &Nodo, k: &str) -> String {
    n.hijo(k).map(|x| corto(&x.texto)).unwrap_or_default()
}

/// From the text of `docProps/core.xml`.
pub fn de_core(b: &[u8]) -> Propiedades {
    let Ok(n) = Nodo::leer(b) else { return Propiedades::default() };
    Propiedades {
        titulo: hijo(&n, "title"),
        asunto: hijo(&n, "subject"),
        autor: hijo(&n, "creator"),
        palabras: hijo(&n, "keywords"),
        comentarios: hijo(&n, "description"),
        categoria: hijo(&n, "category"),
        creado: hijo(&n, "created"),
        modificado: hijo(&n, "modified"),
        ultimo: hijo(&n, "lastModifiedBy"),
    }
}
/// From the text of an OpenDocument `meta.xml`.
pub fn de_meta(b: &[u8]) -> Propiedades {
    let Ok(n) = Nodo::leer(b) else { return Propiedades::default() };
    let Some(m) = n.hijo("meta") else { return Propiedades::default() };
    let palabras: Vec<String> = m.todos("keyword").map(|k| corto(&k.texto)).filter(|k| !k.is_empty()).take(200).collect();
    Propiedades {
        titulo: hijo(m, "title"),
        asunto: hijo(m, "subject"),
        autor: hijo(m, "initial-creator"),
        palabras: corto(&palabras.join(", ")),
        comentarios: hijo(m, "description"),
        categoria: String::new(),
        creado: hijo(m, "creation-date"),
        modificado: hijo(m, "date"),
        ultimo: hijo(m, "creator"),
    }
}
/// From a package of either kind.
pub fn leer(q: &mut Paquete) -> Propiedades {
    if let Some(r) = ruta_core(q) {
        if let Ok(b) = q.parte(&r) {
            return de_core(&b);
        }
    }
    match q.parte("meta.xml") {
        Ok(b) => de_meta(&b),
        Err(_) => Propiedades::default(),
    }
}

/// Where the package keeps its core properties, by its relationships.
fn ruta_core(q: &mut Paquete) -> Option<String> {
    let rels = String::from_utf8(q.parte("_rels/.rels").ok()?).ok()?;
    let mut i = 0;
    while let Some((a, fin, _, _)) = elemento(&rels, "Relationship", i) {
        let tag = &rels[a..fin];
        if atributo(tag, "Type").is_some_and(|t| t == REL_CORE) {
            let r = atributo(tag, "Target")?;
            return Some(r.trim_start_matches('/').to_string());
        }
        i = fin;
    }
    q.existe(CORE).then(|| CORE.to_string())
}

/// Writes the editable fields into an OOXML package (creating `core.xml` if it has none).
pub fn poner_en_ooxml(b: Vec<u8>, p: &Propiedades) -> Result<Vec<u8>, String> {
    let mut q = Paquete::de_bytes(b).map_err(|e| e.to_string())?;
    let ruta = match ruta_core(&mut q) {
        Some(r) => r,
        None => {
            anadir_relacion(&mut q)?;
            CORE.to_string()
        }
    };
    let mut x = match q.parte(&ruta) {
        Ok(b) => String::from_utf8(b).map_err(|_| "docProps/core.xml no es texto")?,
        Err(_) => "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\"></cp:coreProperties>".into(),
    };
    for (local, nombre, v) in [("title", "dc:title", &p.titulo), ("subject", "dc:subject", &p.asunto), ("creator", "dc:creator", &p.autor), ("keywords", "cp:keywords", &p.palabras), ("description", "dc:description", &p.comentarios), ("category", "cp:category", &p.categoria)] {
        x = poner(&x, None, local, nombre, v)?;
    }
    q.poner(&ruta, x.into_bytes());
    q.escribir().map_err(|e| e.to_string())
}
fn anadir_relacion(q: &mut Paquete) -> Result<(), String> {
    let rels = q.parte("_rels/.rels").ok().and_then(|b| String::from_utf8(b).ok()).ok_or("al paquete le faltan sus relaciones")?;
    let mut n = 1;
    while rels.contains(&format!("Id=\"rIdP{n}\"")) {
        n += 1;
    }
    let r = format!("<Relationship Id=\"rIdP{n}\" Type=\"{REL_CORE}\" Target=\"{CORE}\"/>");
    q.poner("_rels/.rels", antes_del_cierre(&rels, &r)?.into_bytes());
    let tipos = q.parte("[Content_Types].xml").ok().and_then(|b| String::from_utf8(b).ok()).ok_or("al paquete le faltan sus tipos")?;
    if !tipos.contains("PartName=\"/docProps/core.xml\"") {
        let o = format!("<Override PartName=\"/{CORE}\" ContentType=\"{TIPO_CORE}\"/>");
        q.poner("[Content_Types].xml", antes_del_cierre(&tipos, &o)?.into_bytes());
    }
    Ok(())
}

/// Writes the editable fields into an OpenDocument package's `meta.xml`.
pub fn poner_en_odf(b: Vec<u8>, p: &Propiedades) -> Result<Vec<u8>, String> {
    let mut q = Paquete::de_bytes(b).map_err(|e| e.to_string())?;
    let mut x = match q.parte("meta.xml") {
        Ok(b) => String::from_utf8(b).map_err(|_| "meta.xml no es texto")?,
        Err(_) => {
            let m = q.parte("META-INF/manifest.xml").ok().and_then(|b| String::from_utf8(b).ok()).ok_or("al paquete le falta su manifiesto")?;
            let e = "<manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>";
            q.poner("META-INF/manifest.xml", antes_del_cierre(&m, e)?.into_bytes());
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.3\"><office:meta></office:meta></office:document-meta>".into()
        }
    };
    if elemento(&x, "meta", 0).is_none() {
        x = antes_del_cierre(&x, "<office:meta></office:meta>")?;
    }
    for (local, nombre, v) in [("title", "dc:title", &p.titulo), ("subject", "dc:subject", &p.asunto), ("initial-creator", "meta:initial-creator", &p.autor), ("description", "dc:description", &p.comentarios)] {
        x = poner(&x, Some("meta"), local, nombre, v)?;
    }
    // One element per keyword.
    while let Some((a, fin, vacio, q)) = elemento(&x, "keyword", 0) {
        let b = if vacio { fin } else { x[fin..].find(&format!("</{q}>")).map(|k| fin + k + q.len() + 3).ok_or("meta.xml dañado")? };
        x.replace_range(a..b, "");
    }
    let palabras: String = p.palabras.split([',', ';']).map(str::trim).filter(|k| !k.is_empty()).map(|k| format!("<meta:keyword>{}</meta:keyword>", esc(k))).collect();
    if !palabras.is_empty() {
        x = dentro_de(&x, "meta", &palabras)?;
        x = declarar(&x, "meta");
    }
    q.poner("meta.xml", x.into_bytes());
    q.escribir().map_err(|e| e.to_string())
}

// ---------- Editing XML text in place ----------

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' => o += "&quot;",
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

/// The first element called `local` (any prefix) from byte `desde`: where its start tag
/// begins and ends, whether it is empty (`<a/>`), and its qualified name.
fn elemento(x: &str, local: &str, desde: usize) -> Option<(usize, usize, bool, String)> {
    let mut i = desde;
    while let Some(k) = x.get(i..)?.find('<') {
        let a = i + k;
        let resto = &x[a + 1..];
        let fin = a + x[a..].find('>')? + 1;
        if !resto.starts_with(['/', '?', '!']) {
            let n = resto.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(resto.len());
            let q = &resto[..n];
            if q.rsplit(':').next() == Some(local) {
                return Some((a, fin, x[..fin - 1].ends_with('/'), q.to_string()));
            }
        }
        i = fin;
    }
    None
}
fn atributo<'a>(tag: &'a str, n: &str) -> Option<&'a str> {
    let k = tag.find(&format!(" {n}=\""))? + n.len() + 3;
    let fin = tag[k..].find('"')?;
    Some(&tag[k..k + fin])
}
/// `s` just before the last closing tag (the root's).
fn antes_del_cierre(x: &str, s: &str) -> Result<String, String> {
    let k = x.rfind("</").ok_or("XML sin cierre")?;
    Ok(format!("{}{s}{}", &x[..k], &x[k..]))
}
/// `s` at the end of the element called `padre`.
fn dentro_de(x: &str, padre: &str, s: &str) -> Result<String, String> {
    let (a, fin, vacio, q) = elemento(x, padre, 0).ok_or("falta el elemento")?;
    if vacio {
        let abre = x[a..fin - 2].trim_end();
        return Ok(format!("{}{abre}>{s}</{q}>{}", &x[..a], &x[fin..]));
    }
    let k = fin + x[fin..].find(&format!("</{q}>")).ok_or("XML dañado")?;
    Ok(format!("{}{s}{}", &x[..k], &x[k..]))
}
/// Declares the namespace of `prefijo` on the root element if it is not there.
fn declarar(x: &str, prefijo: &str) -> String {
    let Some(uri) = NS.iter().find(|n| n.0 == prefijo).map(|n| n.1) else { return x.into() };
    let mut i = 0;
    while let Some(k) = x[i..].find('<') {
        let a = i + k;
        if x[a + 1..].starts_with(['?', '!']) {
            i = a + 1;
            continue;
        }
        let Some(fin) = x[a..].find('>').map(|f| a + f) else { return x.into() };
        if x[a..fin].contains(&format!("xmlns:{prefijo}=")) {
            return x.into();
        }
        let k = if x[..fin].ends_with('/') { fin - 1 } else { fin };
        return format!("{} xmlns:{prefijo}=\"{uri}\"{}", &x[..k], &x[k..]);
    }
    x.into()
}
/// Sets the text of the element `local`, inside `padre` if given. An element that does not
/// exist is only created for a value that is not empty.
fn poner(x: &str, padre: Option<&str>, local: &str, nombre: &str, valor: &str) -> Result<String, String> {
    let v = esc(valor.trim());
    let desde = match padre {
        Some(p) => elemento(x, p, 0).map_or(0, |e| e.1),
        None => 0,
    };
    match elemento(x, local, desde) {
        Some((a, fin, true, q)) => {
            let abre = x[a..fin - 2].trim_end();
            Ok(format!("{}{abre}>{v}</{q}>{}", &x[..a], &x[fin..]))
        }
        Some((_, fin, false, q)) => {
            let k = fin + x[fin..].find(&format!("</{q}>")).ok_or("XML dañado")?;
            Ok(format!("{}{v}{}", &x[..fin], &x[k..]))
        }
        None if v.is_empty() => Ok(x.into()),
        None => {
            let e = format!("<{nombre}>{v}</{nombre}>");
            let x = match padre {
                Some(p) => dentro_de(x, p, &e)?,
                None => antes_del_cierre(x, &e)?,
            };
            Ok(declarar(&x, nombre.split(':').next().unwrap_or("")))
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn paquete(partes: &[(&str, &str)]) -> Vec<u8> {
        Paquete::nuevo(partes).escribir().unwrap()
    }
    fn parte(b: &[u8], n: &str) -> String {
        String::from_utf8(Paquete::de_bytes(b.to_vec()).unwrap().parte(n).unwrap()).unwrap()
    }
    const RELS: &str = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    const TIPOS: &str = "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"></Types>";

    #[test]
    fn core_existente_cambia_solo_lo_suyo() {
        let core = "<?xml version=\"1.0\"?><cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\"><dc:title>Viejo</dc:title><dc:subject/><dc:creator>Ana</dc:creator><cp:revision>7</cp:revision><dcterms:created>2020-01-02T03:04:05Z</dcterms:created><dc:language>es-ES</dc:language></cp:coreProperties>";
        let rels = RELS.replace("</Relationships>", &format!("<Relationship Id=\"rId9\" Type=\"{REL_CORE}\" Target=\"docProps/core.xml\"/></Relationships>"));
        let b = paquete(&[("_rels/.rels", &rels), ("[Content_Types].xml", TIPOS), (CORE, core), ("word/document.xml", "<w:document/>")]);
        let mut q = Paquete::de_bytes(b.clone()).unwrap();
        let p = leer(&mut q);
        assert_eq!((p.titulo.as_str(), p.autor.as_str(), p.creado.as_str()), ("Viejo", "Ana", "2020-01-02T03:04:05Z"));
        let n = Propiedades { titulo: "Nuevo & <bueno>".into(), asunto: "Cuentas".into(), palabras: "a, b".into(), ..p.clone() };
        let b2 = poner_en_ooxml(b, &n).unwrap();
        let x = parte(&b2, CORE);
        assert!(x.contains("<dc:title>Nuevo &amp; &lt;bueno&gt;</dc:title><dc:subject>Cuentas</dc:subject>"), "{x}");
        // What is not ours stays.
        assert!(x.contains("<cp:revision>7</cp:revision>") && x.contains("<dc:language>es-ES</dc:language>"));
        assert!(x.contains("<cp:keywords>a, b</cp:keywords>"));
        assert!(!x.contains("description") && !x.contains("category"), "empty fields are not created");
        assert_eq!(parte(&b2, "word/document.xml"), "<w:document/>");
        let mut q = Paquete::de_bytes(b2).unwrap();
        assert_eq!(leer(&mut q), Propiedades { modificado: String::new(), ultimo: String::new(), ..n });
    }

    #[test]
    fn sin_core_se_crea_con_su_relacion() {
        let b = paquete(&[("_rels/.rels", RELS), ("[Content_Types].xml", TIPOS), ("word/document.xml", "<w:document/>")]);
        let p = Propiedades { titulo: "T".into(), comentarios: "Dos\nlíneas".into(), categoria: "Informe".into(), ..Default::default() };
        let b2 = poner_en_ooxml(b, &p).unwrap();
        assert!(parte(&b2, "_rels/.rels").contains(REL_CORE));
        assert!(parte(&b2, "[Content_Types].xml").contains("PartName=\"/docProps/core.xml\""));
        let mut q = Paquete::de_bytes(b2.clone()).unwrap();
        assert_eq!(leer(&mut q), p);
        // A second time it is changed in place, not added again.
        let b3 = poner_en_ooxml(b2, &Propiedades { titulo: "U".into(), ..p }).unwrap();
        assert_eq!(parte(&b3, "_rels/.rels").matches(REL_CORE).count(), 1);
        assert_eq!(parte(&b3, CORE).matches("dc:title>").count(), 2);
    }

    #[test]
    fn meta_de_opendocument() {
        let meta = "<?xml version=\"1.0\"?><office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.3\"><office:meta><meta:generator xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\">LO</meta:generator><dc:title>Antes</dc:title><meta:keyword xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\">x</meta:keyword></office:meta></office:document-meta>";
        let b = paquete(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("meta.xml", meta), ("content.xml", "<c/>"), ("META-INF/manifest.xml", "<manifest:manifest></manifest:manifest>")]);
        let mut q = Paquete::de_bytes(b.clone()).unwrap();
        assert_eq!((leer(&mut q).titulo.as_str(), leer(&mut q).palabras.as_str()), ("Antes", "x"));
        let p = Propiedades { titulo: "Después".into(), autor: "Luis".into(), palabras: "uno; dos, tres".into(), comentarios: "c".into(), ..Default::default() };
        let b2 = poner_en_odf(b, &p).unwrap();
        let x = parte(&b2, "meta.xml");
        assert!(x.contains("<meta:generator") && x.contains("LO</meta:generator>"), "{x}");
        assert_eq!(x.matches("<meta:keyword>").count(), 3);
        assert!(x.contains("xmlns:meta="), "the prefix is declared on the root");
        let mut q = Paquete::de_bytes(b2).unwrap();
        let l = leer(&mut q);
        assert_eq!((l.titulo.as_str(), l.autor.as_str(), l.palabras.as_str(), l.comentarios.as_str()), ("Después", "Luis", "uno, dos, tres", "c"));
        // Without meta.xml: created, and listed in the manifest.
        let b = paquete(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("content.xml", "<c/>"), ("META-INF/manifest.xml", "<manifest:manifest></manifest:manifest>")]);
        let b2 = poner_en_odf(b, &p).unwrap();
        assert!(parte(&b2, "META-INF/manifest.xml").contains("full-path=\"meta.xml\""));
        assert_eq!(leer(&mut Paquete::de_bytes(b2).unwrap()).titulo, "Después");
    }

    #[test]
    fn datos_rotos_no_fallan() {
        assert_eq!(de_core(b"<no"), Propiedades::default());
        assert_eq!(de_meta(b""), Propiedades::default());
        let largo = format!("<cp:coreProperties><dc:title>{}</dc:title></cp:coreProperties>", "x".repeat(100_000));
        assert_eq!(de_core(largo.as_bytes()).titulo.len(), MAX_CAMPO);
        assert!(poner("<a><b>sin cierre", None, "b", "b", "x").is_err());
    }
}
