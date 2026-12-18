use super::*;
use crate::edicion::{Editor, Sitio};

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
fn docx(cuerpo: &str) -> Vec<u8> {
    let mut q = crate::nuevo::plantilla();
    q.poner("word/document.xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {NS}><w:body>{cuerpo}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:type w:val=\"continuous\"/></w:sectPr></w:body></w:document>").into_bytes());
    q.escribir().unwrap()
}
fn tabla(v: &[&[&str]]) -> Datos {
    Datos::nuevos(v.iter().map(|f| f.iter().map(|s| s.to_string()).collect()))
}
fn datos() -> Datos {
    tabla(&[&["Nombre", "Ciudad", "Dirección 2"], &["Ana", "Madrid", ""], &["", "", ""], &["Luis", "Vigo", "Piso 3"], &["Eva <&>", "Cádiz", ""]])
}
/// Texts of the paragraphs and number of sections.
fn leer(b: Vec<u8>) -> (Vec<String>, usize) {
    let mut q = Paquete::de_bytes(b).unwrap();
    let parte = q.principal().unwrap();
    let n = q.xml(&parte).unwrap();
    let d = Documento::leer(&mut q, &parte, &n, &mut Default::default()).unwrap();
    let mut v = vec![];
    for s in &d.secciones {
        parrafos(&s.bloques, &mut |p| v.push(p.texto()));
    }
    assert!(d.secciones.iter().skip(1).all(|s| s.inicio == Inicio::Pagina), "cada copia en su página");
    (v, d.secciones.len())
}
fn sigue(_: usize) -> bool {
    true
}

#[test]
fn lee_instrucciones() {
    let c = leer_campo(" MERGEFIELD  Nombre \\* MERGEFORMAT ").unwrap();
    assert_eq!((c.nombre.as_str(), c.mayus), ("Nombre", Mayus::Igual));
    let c = leer_campo("mergefield \"Primer apellido\" \\b \"Sr. \" \\f \",\" \\* Upper").unwrap();
    assert_eq!((c.nombre.as_str(), c.antes.as_str(), c.despues.as_str(), c.mayus), ("Primer apellido", "Sr. ", ",", Mayus::Mayusculas));
    assert_eq!(c.valor("pérez"), "Sr. PÉREZ,");
    assert_eq!(c.valor(""), "");
    assert_eq!(leer_campo(&instruccion("Dice \"hola\"")).unwrap().nombre, "Dice \"hola\"");
    assert!(leer_campo(" PAGE ").is_none() && leer_campo(" MERGEFIELD ").is_none() && leer_campo("").is_none());
    let c = leer_campo("MERGEFIELD x \\* Caps").unwrap();
    assert_eq!(c.valor("ana maría de la o"), "Ana María De La O");
}

#[test]
fn datos_con_cabecera() {
    let d = tabla(&[&["", "", ""], &["Nombre", "", "nombre", "  "], &["a", "b", "c", "d", "e"], &["x"]]);
    assert_eq!(d.campos, ["Nombre", "Campo2", "nombre 2"]);
    assert_eq!(d.filas(), 2);
    assert_eq!((d.celda(0, 2), d.celda(1, 0), d.celda(1, 1), d.celda(9, 9)), ("c", "x", "", ""));
    assert_eq!(datos().columna("dirección_2"), Some(2));
    assert_eq!(datos().filas(), 3);
    assert_eq!(Datos::nuevos(Vec::<Vec<String>>::new()).filas(), 0);
}

#[test]
fn inserta_y_genera_tres() {
    let mut e = Editor::en_blanco();
    let mut s = (e.inicio(), e.inicio());
    s = e.escribir(s, "Hola ", &[]).unwrap();
    s = e.insertar_campo_combinar(s, "Nombre").unwrap();
    s = e.escribir(s, ", de ", &[]).unwrap();
    s = e.insertar_campo_combinar(s, "Ciudad").unwrap();
    s = e.escribir(s, ".", &[]).unwrap();
    let p = e.parrafo(s.1.p).unwrap().logico();
    assert_eq!(p, "Hola «Nombre», de «Ciudad».");
    let v = e.campos_combinar();
    assert_eq!(v.iter().map(|c| (c.a, c.b, c.campo.nombre.as_str())).collect::<Vec<_>>(), [(5, 15, "Nombre"), (20, 30, "Ciudad")]);
    // Typing inside the paragraph of a field does not force reading everything.
    e.tomar_cambio();
    e.escribir((Sitio { i: 0, ..s.1 }, Sitio { i: 0, ..s.1 }), "¡", &[]).unwrap();
    assert_eq!(e.tomar_cambio(), crate::edicion::Cambio::Parrafo(0, 0));
    let fin = Sitio { i: e.largo(s.1.p), ..s.1 };
    let s = e.partir((fin, fin)).unwrap();
    e.escribir(s, "Adiós", &[]).unwrap();
    let b = e.bytes().unwrap();
    let x = String::from_utf8(Paquete::de_bytes(b.clone()).unwrap().parte("word/document.xml").unwrap()).unwrap();
    assert!(x.contains("<w:fldSimple w:instr=\" MERGEFIELD Nombre \"><w:r><w:t>«Nombre»</w:t></w:r></w:fldSimple>"), "{x}");
    let p = e.plantilla_combinar().unwrap();
    assert_eq!(p.nombres(), ["Nombre", "Ciudad"]);
    let mut vistos = vec![];
    let r = p.generar(&datos(), &[0, 1, 2], &mut |n| {
        vistos.push(n);
        true
    });
    let (t, n) = leer(r.unwrap());
    assert_eq!(t, ["¡Hola Ana, de Madrid.", "Adiós", "¡Hola Luis, de Vigo.", "Adiós", "¡Hola Eva <&>, de Cádiz.", "Adiós"]);
    assert_eq!(n, 3);
    assert_eq!(vistos, [0, 1, 2, 3]);
    // It is still the same document, and it can be opened and merged again.
    let p2 = Plantilla::de_docx(b).unwrap();
    assert_eq!(leer(p2.generar(&datos(), &[2], &mut sigue).unwrap()).0[0], "¡Hola Eva <&>, de Cádiz.");
    assert!(p.generar(&datos(), &[], &mut sigue).is_err());
    assert_eq!(p.generar(&datos(), &[0, 1], &mut |n| n == 0).unwrap_err(), "cancelado");
}

#[test]
fn campo_complejo_vacio_y_dibujos() {
    let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let complejo = format!(
        "{}<w:r><w:instrText xml:space=\"preserve\"> MERGEFIELD Nombre \\b \"Sra. \" \\* Upper </w:instrText></w:r>{}<w:r><w:rPr><w:b/></w:rPr><w:t>«Nombre»</w:t></w:r>{}",
        fc("begin"),
        fc("separate"),
        fc("end")
    );
    let cuerpo = format!(
        "<w:p w14:paraId=\"1A2B3C4D\" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"><w:bookmarkStart w:id=\"0\" w:name=\"_GoBack\"/><w:r><w:t xml:space=\"preserve\">Para </w:t></w:r>{complejo}<w:bookmarkEnd w:id=\"0\"/></w:p>\
         <w:p><w:fldSimple w:instr=\" MERGEFIELD Dirección_2 \"><w:r><w:t>«Dirección_2»</w:t></w:r></w:fldSimple></w:p>\
         <w:p><w:r><w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><wp:extent cx=\"10\" cy=\"10\"/><wp:docPr id=\"7\" name=\"x\"/></wp:inline></w:drawing></w:r></w:p>\
         <w:tbl><w:tr><w:tc><w:p><w:r><w:t>fin</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"
    );
    let p = Plantilla::de_docx(docx(&cuerpo)).unwrap();
    assert_eq!(p.nombres(), ["Nombre", "Dirección_2"]);
    let b = p.generar(&datos(), &[0, 1], &mut sigue).unwrap();
    let x = String::from_utf8(Paquete::de_bytes(b.clone()).unwrap().parte("word/document.xml").unwrap()).unwrap();
    // No repeated bookmarks or identifiers, and with the format of the result.
    assert!(!x.contains("_GoBack") && !x.contains("paraId") && !x.contains("fldChar") && !x.contains("continuous"), "{x}");
    assert!(x.contains("<w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">Sra. ANA</w:t></w:r>"), "{x}");
    assert!(x.contains("docPr id=\"100000\"") && x.contains("docPr id=\"100001\"") && !x.contains("id=\"7\""));
    assert_eq!(x.matches("<w:sectPr>").count(), 2);
    let (t, n) = leer(b);
    // The empty address does not leave a blank paragraph.
    assert_eq!(t, ["Para Sra. ANA", "", "fin", "", "Para Sra. LUIS", "Piso 3", "", "fin"]);
    assert_eq!(n, 2);
}

#[test]
fn sustituye_para_la_vista_previa() {
    let pr = Arc::new(PropC::default());
    let negrita = Arc::new(PropC { negrita: true, ..PropC::default() });
    let p = Parrafo {
        trozos: vec![
            Trozo { prop: pr.clone(), cont: Cont::Texto("Hola «No".into()) },
            Trozo { prop: negrita.clone(), cont: Cont::Texto("mbre»".into()) },
            Trozo { prop: pr.clone(), cont: Cont::Tab },
            Trozo { prop: pr.clone(), cont: Cont::Texto("«C»!".into()) },
        ],
        ..Default::default()
    };
    assert_eq!(p.logico(), "Hola «Nombre»\t«C»!");
    let n = sustituir(&p, &[(5, 15, "Ana".into()), (16, 21, String::new())]);
    assert_eq!(n.logico(), "Hola Ana\t!");
    assert!(!n.trozos[1].prop.negrita);
    let n = sustituir(&p, &[(0, 23, "x".into())]);
    assert_eq!(n.logico(), "x");
    assert_eq!(sustituir(&p, &[]).logico(), p.logico());
    let n = sustituir(&p, &[(5, 15, "a\nb\tc".into())]);
    assert_eq!(n.logico(), "Hola a\nb\tc\t«C»!");
    // Inside a table, by paragraph id.
    let celda = Celda { columnas: 1, union: UnionV::No, bloques: vec![Bloque::Parrafo(Parrafo { id: 7, ..p.clone() })], fondo: None, bordes: [None; 4], margen: [0.; 4], vertical: Vertical::Arriba, ancho: None };
    let mut b = vec![Bloque::Tabla(Tabla { rejilla: vec![], filas: vec![Fila { celdas: vec![celda], ..Default::default() }], alin: Alin::Izquierda, sangria: 0., ancho: AnchoT::Auto, fija: false })];
    sustituir_bloques(&mut b, &[(7, vec![(5, 15, "Eva".to_string())])].into_iter().collect());
    let mut v = vec![];
    parrafos(&b, &mut |p| v.push(p.logico()));
    assert_eq!(v, ["Hola Eva\t«C»!"]);
}

#[test]
fn origen_en_los_ajustes() {
    let mut e = Editor::en_blanco();
    assert_eq!(e.origen_combinar(), None);
    assert!(!e.cambiado());
    let o = Origen { ruta: "/tmp/datos de prueba/clientes ñ.xlsx".into(), hoja: Some("Hoja 1".into()) };
    e.poner_origen_combinar(Some(&o)).unwrap();
    assert!(e.cambiado());
    assert_eq!(e.origen_combinar().as_ref(), Some(&o));
    let b = e.bytes().unwrap();
    let mut q = Paquete::de_bytes(b.clone()).unwrap();
    let x = String::from_utf8(q.parte("word/settings.xml").unwrap()).unwrap();
    assert!(x.contains("<w:mailMerge><w:mainDocumentType w:val=\"formLetters\"/>") && x.contains("SELECT * FROM `Hoja 1$`"), "{x}");
    let r = String::from_utf8(q.parte("word/_rels/settings.xml.rels").unwrap()).unwrap();
    assert!(r.contains("Target=\"file:///tmp/datos%20de%20prueba/clientes%20%C3%B1.xlsx\" TargetMode=\"External\""), "{r}");
    let mut e = Editor::nuevo(b).unwrap();
    assert_eq!(e.origen_combinar().as_ref(), Some(&o));
    let csv = Origen { ruta: "/tmp/d.csv".into(), hoja: None };
    e.poner_origen_combinar(Some(&csv)).unwrap();
    assert_eq!(e.origen_combinar().as_ref(), Some(&csv));
    // What was generated is no longer linked to the data.
    let p = e.plantilla_combinar().unwrap();
    let mut g = Paquete::de_bytes(p.generar(&datos(), &[0], &mut sigue).unwrap()).unwrap();
    assert!(!String::from_utf8(g.parte("word/settings.xml").unwrap()).unwrap().contains("mailMerge"));
    assert_eq!(leer_origen(&mut g, "word/document.xml"), None);
    // As Word writes it, with Windows paths: it is read, even though it does not exist here.
    let mut q = Paquete::nuevo(&[
        ("word/_rels/document.xml.rels", "<Relationships><Relationship Id=\"rId1\" Type=\"x/settings\" Target=\"settings.xml\"/></Relationships>"),
        ("word/settings.xml", "<w:settings xmlns:w=\"w\"><w:mailMerge><w:mainDocumentType w:val=\"formLetters\"/><w:connectString w:val=\"Provider=Microsoft.ACE.OLEDB.12.0;User ID=Admin;Data Source=C:\\datos.xlsx;Mode=Read\"/><w:query w:val=\"SELECT * FROM `Clientes$`\"/></w:mailMerge></w:settings>"),
    ]);
    assert_eq!(leer_origen(&mut q, "word/document.xml"), Some(Origen { ruta: "C:\\datos.xlsx".into(), hoja: Some("Clientes".into()) }));
}

#[test]
fn caracteres_reservados_y_basura() {
    assert!(Plantilla::de_docx(docx("<w:p><w:r><w:t>a\u{E000}0\u{E001}</w:t></w:r></w:p>")).is_err());
    assert!(Plantilla::de_docx(b"no es un zip".to_vec()).is_err());
    // An unclosed field breaks nothing.
    let p = Plantilla::de_docx(docx("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>MERGEFIELD x</w:instrText></w:r><w:r><w:t>y</w:t></w:r></w:p>")).unwrap();
    assert!(p.campos.is_empty());
    assert_eq!(leer(p.generar(&datos(), &[0], &mut sigue).unwrap()).1, 1);
}
