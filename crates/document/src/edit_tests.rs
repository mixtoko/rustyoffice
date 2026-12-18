use crate::edicion::*;
use crate::*;
use ooxml::Paquete;

fn con(cuerpo: &str) -> Editor {
    let mut q = crate::nuevo::plantilla();
    q.poner("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{cuerpo}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::nuevo(q.escribir().unwrap()).unwrap()
}
fn textos(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| v.push(p.logico()));
    }
    v
}
fn xml(e: &mut Editor) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Paquete::de_bytes(b).unwrap().parte("word/document.xml").unwrap().to_vec()).unwrap()
}
fn en(e: &Editor, p: usize, i: u32) -> Sitio {
    let mut s = e.inicio();
    for _ in 0..p {
        s.p = e.vecino(s.p, 1).unwrap();
    }
    Sitio { i, ..s }
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}

#[test]
fn escribir_borrar_y_deshacer() {
    let mut e = Editor::en_blanco();
    let mut s = (e.inicio(), e.inicio());
    for c in ["H", "o", "l", "a", " ", "ñ"] {
        s = e.escribir(s, c, &[]).unwrap();
    }
    assert_eq!(textos(&e), ["Hola ñ"]);
    s = e.partir(s).unwrap();
    s = e.escribir(s, "a\tb\nc", &[]).unwrap();
    assert_eq!(textos(&e), ["Hola ñ", "a\tb\nc"]);
    s = e.borrar_junto(s.1, -1, false).unwrap();
    s = e.borrar_junto(s.1, -1, false).unwrap();
    assert_eq!(textos(&e)[1], "a\tb");
    s = e.borrar_junto(Sitio { i: 0, ..s.1 }, -1, false).unwrap();
    assert_eq!(textos(&e), ["Hola ña\tb"]);
    assert_eq!(s.1.i, 7);
    let x = xml(&mut e);
    assert!(x.contains("<w:tab/>") && x.contains("xml:space") == x.contains("Hola ñ<") && e.cambiado());
    while e.deshacer(false).is_some() {}
    assert_eq!(textos(&e), [""]);
    assert!(!e.cambiado());
    while e.deshacer(true).is_some() {}
    assert_eq!(textos(&e), ["Hola ña\tb"]);
    // The first six letters are a single step.
    let mut n = 0;
    while e.deshacer(false).is_some() {
        n += 1;
    }
    assert!(n <= 6, "{n}");
}

#[test]
fn formato_parte_tiradas() {
    let mut e = con(&p("uno dos tres"));
    let s = (en(&e, 0, 4), en(&e, 0, 7));
    e.formatear(s, &[FormatoC::Negrita(true), FormatoC::Color(Some(0xFF0000)), FormatoC::Tam(20.)]).unwrap();
    assert_eq!(textos(&e), ["uno dos tres"]);
    let q = e.parrafo(s.0.p).unwrap();
    let v: Vec<_> = q.trozos.iter().map(|t| (matches!(&t.cont, Cont::Texto(x) if x == "dos"), t.prop.negrita, t.prop.tam)).collect();
    assert_eq!(v, [(false, false, 11.), (true, true, 20.), (false, false, 11.)]);
    // What is typed after inherits, and removing it leaves no trace in the rest.
    let t = e.escribir((s.1, s.1), "X", &[]).unwrap();
    assert!(e.parrafo(s.0.p).unwrap().trozos.iter().any(|t| matches!(&t.cont, Cont::Texto(x) if x == "dosX")));
    e.escribir(t, "Y", &[FormatoC::Negrita(false)]).unwrap();
    assert!(e.parrafo(s.0.p).unwrap().trozos.iter().any(|t| matches!(&t.cont, Cont::Texto(x) if x == "Y") && !t.prop.negrita));
    xml(&mut e);
}

#[test]
fn no_se_pierde_nada() {
    let raro = "<w:p w:rsidR=\"00AA\"><w:pPr><w:jc w:val=\"center\"/><w:cosaRara w:val=\"7\"/></w:pPr><w:bookmarkStart w:id=\"1\" w:name=\"aqui\"/><w:r><w:t>antes </w:t></w:r><w:hyperlink r:id=\"rId9\"><w:r><w:t>enlace</w:t></w:r></w:hyperlink><w:bookmarkEnd w:id=\"1\"/><w:r><w:t> después</w:t></w:r></w:p>";
    let mut e = con(raro);
    // At the end of a link, typing goes outside it.
    e.escribir((en(&e, 0, 12), en(&e, 0, 12)), "!", &[]).unwrap();
    let x = xml(&mut e);
    assert!(x.contains("cosaRara") && x.contains("aqui") && x.contains("00AA") && x.contains("<w:t>enlace</w:t>"), "{x}");
    assert_eq!(textos(&e), ["antes enlace! después"]);
    let s = e.partir((en(&e, 0, 8), en(&e, 0, 8))).unwrap();
    assert_eq!(textos(&e), ["antes en", "lace! después"]);
    assert_eq!(s.1, en(&e, 1, 0));
    let x = xml(&mut e);
    assert_eq!(x.matches("w:hyperlink r:id").count(), 2);
    assert_eq!(x.matches("bookmarkStart").count(), 1);
    e.borrar((en(&e, 0, 6), en(&e, 1, 4))).unwrap();
    assert_eq!(textos(&e), ["antes ! después"]);
    assert!(!xml(&mut e).contains("hyperlink"));
}

#[test]
fn secciones_y_tablas() {
    let t = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"100\"/><w:gridCol w:w=\"100\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>b</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let mut e = con(&format!("<w:p><w:pPr><w:sectPr/></w:pPr><w:r><w:t>primera</w:t></w:r></w:p>{}{t}{}", p("medio"), p("fin")));
    assert_eq!(e.doc.secciones.len(), 2);
    e.partir((en(&e, 0, 3), en(&e, 0, 3))).unwrap();
    assert_eq!((e.doc.secciones.len(), textos(&e)[..2].join("|")), (2, "pri|mera".into()));
    // Deleting across the whole table takes it away; between cells it only empties.
    let (a, b) = (en(&e, 3, 0), en(&e, 4, 1));
    e.borrar((a, b)).unwrap();
    assert_eq!(textos(&e), ["pri", "mera", "medio", "", "", "fin"]);
    e.deshacer(false);
    let c = en(&e, 3, 1);
    e.tabla(c, false, false).unwrap();
    e.tabla(c, true, false).unwrap();
    assert_eq!(textos(&e), ["pri", "mera", "medio", "a", "", "b", "", "", "", "fin"]);
    e.tabla(c, true, true).unwrap();
    e.tabla(en(&e, 4, 0), false, true).unwrap();
    assert_eq!(textos(&e).len(), 6);
    xml(&mut e);
    // Backspace after a table does not break it.
    let f = en(&e, 5, 0);
    assert_eq!(e.borrar_junto(f, -1, false).unwrap().1, f);
    e.borrar((en(&e, 2, 2), f)).unwrap();
    assert_eq!(textos(&e), ["pri", "mera", "mefin"]);
    xml(&mut e);
}

#[test]
fn listas_estilos_y_tablas_nuevas() {
    let mut e = Editor::en_blanco();
    let s = (e.inicio(), e.inicio());
    let s = e.escribir(s, "Título", &[]).unwrap();
    let k = e.estilos().into_iter().find(|x| x.1 == "Título 1").unwrap().0;
    let s = e.parrafos_con(s, &FormatoP::Estilo(k)).unwrap();
    assert_eq!(e.parrafo(s.1.p).unwrap().fin.tam, 18.);
    let s = e.partir(s).unwrap();
    assert_eq!(e.parrafo(s.1.p).unwrap().fin.tam, 11.);
    let s = e.escribir(s, "uno", &[]).unwrap();
    let s = e.parrafos_con(s, &FormatoP::Lista(Some(true))).unwrap();
    let s = e.partir(s).unwrap();
    let s = e.escribir(s, "dos", &[]).unwrap();
    assert_eq!(e.parrafo(s.1.p).unwrap().marca.as_ref().unwrap().texto, "2.");
    let s = e.parrafos_con(s, &FormatoP::Nivel(1)).unwrap();
    assert_eq!(e.parrafo(s.1.p).unwrap().marca.as_ref().unwrap().texto, "a.");
    let s = e.partir(s).unwrap();
    let s = e.partir(s).unwrap();
    assert!(e.parrafo(s.1.p).unwrap().marca.is_none());
    let s = e.parrafos_con(s, &FormatoP::Alin(Alin::Centro)).unwrap();
    let s = e.insertar_tabla(s, 2, 3).unwrap();
    assert!(e.en_tabla(s.1.p));
    let s = e.escribir(s, "celda", &[]).unwrap();
    let s = e.insertar_imagen(s, b"\x89PNG\r\n\x1a\nnada".to_vec(), "png", 100, 50).unwrap();
    assert_eq!(e.logico(s.1.p), "celda\u{1}");
    let b = e.bytes().unwrap();
    let mut f = Editor::nuevo(b).unwrap();
    assert_eq!(textos(&f), textos(&e));
    assert!(f.estilos().iter().any(|x| x.1 == "Título 1" && !x.0.starts_with('+')));
    f.quitar_tabla(en(&f, 5, 0)).unwrap();
    xml(&mut f);
}

#[test]
fn pegar_y_reemplazar() {
    let mut e = con(&format!("{}{}", p("Casa casa"), p("otra <w:b/>").replace("<w:b/>", "CASA")));
    let s = e.pegar_texto((en(&e, 0, 4), en(&e, 0, 4)), "1\r\n2\n3").unwrap();
    assert_eq!(textos(&e), ["Casa1", "2", "3 casa", "otra CASA"]);
    assert_eq!(s.1, en(&e, 2, 1));
    let (n, _) = e.reemplazar("casa", "piso", None, s).unwrap();
    assert_eq!((n, textos(&e).join("|")), (3, "piso1|2|3 piso|otra piso".into()));
    let r = e.copiar((en(&e, 0, 4), en(&e, 2, 1))).unwrap();
    let s = e.pegar((en(&e, 3, 5), en(&e, 3, 5)), &r).unwrap();
    assert_eq!(textos(&e).join("|"), "piso1|2|3 piso|otra 1|2|3piso");
    assert_eq!(s.1, en(&e, 5, 1));
    let r = e.copiar((en(&e, 0, 0), en(&e, 0, 2))).unwrap();
    let s = e.pegar((en(&e, 4, 1), en(&e, 4, 1)), &r).unwrap();
    assert_eq!((textos(&e)[4].as_str(), s.1.i), ("2pi", 3));
    xml(&mut e);
}

#[test]
fn saltos_de_palabra() {
    assert_eq!(saltar("hola mundo", 10, -1, true), 5);
    assert_eq!(saltar("hola mundo", 0, 1, true), 5);
    assert_eq!(saltar("e\u{301}a", 0, 1, false), 3);
    assert_eq!(saltar("ae\u{301}", 4, -1, false), 1);
    assert_eq!(buscar_en("ÁRBOL árbol", "árbol"), [(0, 6), (7, 13)]);
}

/// Random edits: the text comes out as in a simple model, everything can be undone and it saves well.
#[test]
fn azar() {
    let trozos = ["<w:r><w:t>hola </w:t></w:r>", "<w:hyperlink r:id=\"x\"><w:r><w:rPr><w:b/></w:rPr><w:t>enlace ñ</w:t></w:r></w:hyperlink>", "<w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/></w:r>", "<w:ins w:id=\"1\"><w:r><w:t>nuevo</w:t></w:r></w:ins>", "<w:sdt><w:sdtPr><w:id w:val=\"5\"/></w:sdtPr><w:sdtContent><w:r><w:t>control</w:t></w:r></w:sdtContent></w:sdt>", "<w:r><w:t></w:t></w:r>"];
    for semilla in 1..200u64 {
        let mut x = semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut r = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n.max(1) as u64) as usize
        };
        let cuerpo: String = (0..4).map(|_| format!("<w:p>{}</w:p>", (0..r(5)).map(|_| trozos[r(6)]).collect::<String>())).collect();
        let mut e = con(&cuerpo);
        let inicial = textos(&e);
        let mut hist = vec![];
        for _ in 0..40 {
            let t = textos(&e);
            let mut sitio = || {
                let p = r(t.len());
                let c: Vec<usize> = t[p].char_indices().map(|c| c.0).chain([t[p].len()]).collect();
                (p, c[r(c.len())])
            };
            let (mut a, mut b) = (sitio(), sitio());
            if b < a {
                std::mem::swap(&mut a, &mut b);
            }
            let s = (en(&e, a.0, a.1 as u32), en(&e, b.0, b.1 as u32));
            let mut quiero = t.clone();
            let nuevo = ["Z", "q w", "t\tu", "ñ\n"][r(4)];
            let cola = quiero[b.0][b.1..].to_string();
            quiero[a.0].truncate(a.1);
            quiero.drain(a.0 + 1..=b.0);
            let op = r(6);
            let d = match op {
                0 => {
                    quiero[a.0] += &cola;
                    e.borrar(s)
                }
                1 => {
                    quiero.insert(a.0 + 1, cola);
                    e.partir(s)
                }
                2 => {
                    quiero = t.clone();
                    e.formatear(s, &[FormatoC::Cursiva(true)])
                }
                3 => {
                    let z = &mut quiero[a.0];
                    *z += "uno";
                    quiero.insert(a.0 + 1, format!("dos{cola}"));
                    e.pegar_texto(s, "uno\ndos")
                }
                4 => {
                    quiero = t.clone();
                    let c = e.copiar(s).unwrap();
                    let v: Vec<String> = if a.0 == b.0 { vec![t[a.0][a.1..b.1].into()] } else { (a.0..=b.0).map(|k| if k == a.0 { t[k][a.1..].into() } else if k == b.0 { t[k][..b.1].into() } else { t[k].clone() }).collect() };
                    let w = &mut quiero[a.0];
                    let resto = w.split_off(a.1);
                    let n = v.len();
                    *w += &v[0];
                    for (k, l) in v.into_iter().enumerate().skip(1) {
                        quiero.insert(a.0 + k, l);
                    }
                    quiero[a.0 + n - 1] += &resto;
                    e.pegar((s.0, s.0), &c)
                }
                _ => {
                    quiero[a.0] += &format!("{nuevo}{cola}");
                    e.escribir(s, nuevo, if op == 5 { &[] } else { &[FormatoC::Negrita(true)] })
                }
            };
            let d = d.unwrap_or_else(|m| panic!("{semilla} op {op}: {m}"));
            assert_eq!(textos(&e), quiero, "semilla {semilla} op {op} {a:?} {b:?}");
            assert!(e.existe(d.1));
            hist.push(quiero);
            if r(8) == 0 {
                e.bytes().unwrap();
            }
        }
        e.bytes().unwrap();
        while e.deshacer(false).is_some() {}
        assert_eq!(textos(&e), inicial, "semilla {semilla}");
        while e.deshacer(true).is_some() {}
        assert_eq!(&textos(&e), hist.last().unwrap());
    }
}
#[test]
fn papel_por_secciones() {
    use ooxml::papel::Pagina;
    let mut e = con("<w:p><w:pPr><w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\" w:code=\"1\"/></w:sectPr></w:pPr><w:r><w:t>uno</w:t></w:r></w:p><w:p><w:r><w:t>dos</w:t></w:r></w:p>");
    let s = e.final_();
    assert_eq!(e.seccion_de(e.inicio().p), 0);
    assert_eq!(e.seccion_de(s.p), 1);
    e.pagina((s, s), Pagina::Papel(0)).unwrap();
    e.pagina((s, s), Pagina::Girada(true)).unwrap();
    e.pagina((s, s), Pagina::Margenes(1)).unwrap();
    let m = |e: &Editor, i: usize| { let s = &e.doc.secciones[i]; (s.ancho.round(), s.alto.round(), s.margen[0]) };
    assert_eq!(m(&e, 0), (612., 792., 72.));
    assert_eq!(m(&e, 1), (842., 595., 36.));
    let i = e.inicio();
    e.pagina((i, i), Pagina::Papel(2)).unwrap();
    assert_eq!(m(&e, 0), (420., 595., 72.));
    let otro = Editor::nuevo(e.bytes().unwrap()).unwrap();
    assert_eq!((m(&otro, 0), m(&otro, 1)), (m(&e, 0), m(&e, 1)));
    for _ in 0..4 {
        e.deshacer(false).unwrap();
    }
    assert_eq!(m(&e, 0), (612., 792., 72.));
}
#[test]
fn encabezado_y_pie_nuevos() {
    let mut e = con("<w:p><w:r><w:t>uno</w:t></w:r></w:p>");
    let i = e.inicio();
    assert_eq!(e.zona(i.p, true), (String::new(), false, false));
    e.poner_zona((i, i), false, "Informe <2026> & más", false).unwrap();
    e.poner_zona((i, i), true, "Pie", true).unwrap();
    let otro = Editor::nuevo(e.bytes().unwrap()).unwrap();
    for e in [&e, &otro] {
        let p = e.inicio().p;
        assert_eq!(e.zona(p, false), ("Informe <2026> & más".into(), false, false));
        assert_eq!(e.zona(p, true), ("Pie".into(), true, false));
    }
    e.poner_zona((i, i), true, "", false).unwrap();
    assert_eq!(e.zona(i.p, true), (String::new(), false, false));
    e.deshacer(false).unwrap();
    assert_eq!(e.zona(i.p, true).0, "Pie");
    e.bytes().unwrap();
}
#[test]
fn junto_a_un_campo_se_escribe_fuera() {
    let campo = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> SAVEDATE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>hoy</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let uno = "<w:r><w:fldChar w:fldCharType=\"begin\"/><w:instrText> SAVEDATE </w:instrText><w:fldChar w:fldCharType=\"separate\"/><w:t>hoy</w:t><w:fldChar w:fldCharType=\"end\"/></w:r>";
    let simple = "<w:fldSimple w:instr=\"SAVEDATE\"><w:r><w:t>hoy</w:t></w:r></w:fldSimple>";
    for (k, c) in [campo, uno, simple].iter().enumerate() {
        for (antes, tras) in [("", ""), ("<w:r><w:t>A</w:t></w:r>", "<w:r><w:t>B</w:t></w:r>"), ("<w:r><w:tab/></w:r>", "")] {
            for s in ["x", "x\ty"] {
                let mut e = con(&format!("<w:p>{antes}{c}{tras}</w:p>"));
                let p = e.inicio().p;
                let n = if antes.is_empty() { 0 } else { 1 };
                let en = |i| (Sitio { p, i }, Sitio { p, i });
                e.escribir(en(n + 3), s, &[]).unwrap();
                e.escribir(en(n), s, &[]).unwrap();
                let a = match n { 0 => "", _ if antes.contains("tab") => "\t", _ => "A" };
                let b = if tras.is_empty() { "" } else { "B" };
                assert_eq!(e.logico(p), format!("{a}{s}hoy{s}{b}"), "{k} {antes}");
                // Without the field, everything else must remain.
                let x = xml(&mut e);
                let (ini, fin) = if k == 2 { ("<w:fldSimple", "</w:fldSimple>") } else { ("<w:fldChar w:fldCharType=\"begin\"/>", "<w:fldChar w:fldCharType=\"end\"/>") };
                let dentro = &x[x.find(ini).unwrap()..x.find(fin).unwrap()];
                assert!(!dentro.contains(">x"), "{k} {dentro}");
                // It can be split right there and everything undone.
                e.escribir(en(n + s.len() as u32 + 3), "", &[]).unwrap();
                while e.puede().0 {
                    e.deshacer(false);
                }
                assert_eq!(e.logico(p), format!("{a}hoy{b}"));
            }
        }
        let mut e = con(&format!("<w:p><w:r><w:t>A</w:t></w:r>{c}<w:r><w:t>B</w:t></w:r></w:p>"));
        let p = e.inicio().p;
        let s = e.escribir((Sitio { p, i: 1 }, Sitio { p, i: 4 }), "ayer", &[]).unwrap();
        assert_eq!(e.logico(p), "AayerB");
        assert!(!xml(&mut e).contains("DATE"), "{k}");
        e.partir(s).unwrap();
        e.deshacer(false);
        e.deshacer(false);
        e.borrar((Sitio { p, i: 0 }, Sitio { p, i: 5 })).unwrap();
        assert!(!xml(&mut e).contains("fld"), "{k}");
        e.deshacer(false);
        e.partir((Sitio { p, i: 4 }, Sitio { p, i: 4 })).unwrap();
        let x = xml(&mut e);
        assert!(x.find("B</w:t>").unwrap() > x.rfind("<w:p>").unwrap() && (k == 2 || x.rfind("\"end\"").unwrap() < x.rfind("<w:p>").unwrap()), "{x}");
    }
}
#[test]
fn junto_a_un_emoji_de_word() {
    let ac = "<w:r><mc:AlternateContent xmlns:mc=\"m\"><mc:Choice Requires=\"w16se\"><w16se:symEx xmlns:w16se=\"s\"/></mc:Choice><mc:Fallback><w:t>😀</w:t></mc:Fallback></mc:AlternateContent></w:r>";
    let mut e = con(&format!("<w:p>{ac}</w:p>"));
    let f = e.final_();
    e.escribir((f, f), " yo", &[]).unwrap();
    let i = e.inicio();
    e.escribir((i, i), "y ", &[]).unwrap();
    assert_eq!(e.logico(i.p), "y 😀 yo");
    let x = xml(&mut e);
    assert!(x.contains("<w:t>😀</w:t></mc:Fallback>") && x.contains("symEx"), "{x}");
    e.borrar((Sitio { p: i.p, i: 2 }, Sitio { p: i.p, i: 6 })).unwrap();
    assert_eq!(e.logico(i.p), "y  yo");
    assert!(!xml(&mut e).contains("AlternateContent"));
}
#[test]
fn control_enlazado_se_suelta() {
    let pr = "<w:sdtPr><w:alias w:val=\"T\"/><w:showingPlcHdr/><w:dataBinding w:xpath=\"x\"/></w:sdtPr>";
    let mut e = con(&format!("<w:sdt>{pr}<w:sdtContent><w:p><w:r><w:t>viejo</w:t></w:r></w:p></w:sdtContent></w:sdt><w:p><w:sdt>{pr}<w:sdtContent><w:r><w:t>otro</w:t></w:r></w:sdtContent></w:sdt><w:r><w:t>fuera</w:t></w:r></w:p>"));
    let (a, b) = (e.inicio(), e.final_());
    e.escribir((b, b), "x", &[]).unwrap();
    assert_eq!(xml(&mut e).matches("dataBinding").count(), 2);
    e.escribir((a, a), "x", &[]).unwrap();
    assert_eq!(xml(&mut e).matches("dataBinding").count(), 1);
    let d = Sitio { p: b.p, i: 2 };
    e.escribir((d, d), "x", &[]).unwrap();
    let x = xml(&mut e);
    assert!(!x.contains("dataBinding") && !x.contains("showingPlcHdr") && x.contains("alias"));
    while e.puede().0 {
        e.deshacer(false);
    }
    assert_eq!(xml(&mut e).matches("dataBinding").count(), 2);
}
#[test]
fn deshacer_hasta_el_tope_sigue_cambiado() {
    let mut e = con("<w:p/>");
    for _ in 0..MAX_PASOS + 5 {
        let f = e.final_();
        e.partir((f, f)).unwrap();
    }
    while e.puede().0 {
        e.deshacer(false);
    }
    assert!(e.cambiado());
}

// ---------- Track changes ----------

fn registrando(cuerpo: &str) -> Editor {
    let mut e = con(cuerpo);
    e.autor = "Ana".into();
    e.doc.registrar = true;
    e
}
fn cambios(e: &Editor) -> Vec<(String, TipoRev)> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| {
            for t in &p.trozos {
                if let (Some(c), Cont::Texto(x)) = (&t.prop.cambio, &t.cont) {
                    v.push((x.to_string(), c.tipo));
                }
            }
        });
    }
    v
}

#[test]
fn registrar_escritura_y_borrado() {
    let mut e = registrando(&p("Hola mundo"));
    let mut s = (en(&e, 0, 5), en(&e, 0, 5));
    for c in ["n", "u", "e", "v", "o", " "] {
        s = e.escribir(s, c, &[]).unwrap();
    }
    assert_eq!(textos(&e), ["Hola nuevo mundo"]);
    assert_eq!(cambios(&e), [("nuevo ".to_string(), TipoRev::Insertado)]);
    assert!(e.doc.hay_cambios);
    let x = xml(&mut e);
    assert!(x.contains("w:author=\"Ana\"") && x.matches("<w:ins ").count() == 1, "{x}");
    // Deleting your own text really removes it; earlier text is left struck through.
    s = e.borrar_junto(s.1, -1, false).unwrap();
    assert_eq!(textos(&e), ["Hola nuevomundo"]);
    let mut c = Sitio { i: 4, ..s.1 };
    for _ in 0..4 {
        c = e.borrar_junto(c, -1, false).unwrap().1;
    }
    assert_eq!(c.i, 0);
    assert_eq!(textos(&e), ["Hola nuevomundo"]);
    assert_eq!(cambios(&e), [("Hola".to_string(), TipoRev::Borrado), ("nuevo".to_string(), TipoRev::Insertado)]);
    let x = xml(&mut e);
    assert_eq!(x.matches("<w:del ").count(), 1, "los borrados seguidos van juntos: {x}");
    assert!(x.contains(">Hola</w:delText>"), "{x}");
    // Delete skips deleted text.
    let d = e.borrar_junto(Sitio { i: 10, ..c }, 1, false).unwrap();
    assert_eq!(d.1.i, 11);
    // Reading the saved file again gives the same.
    let b = e.bytes().unwrap();
    let mut otra = Editor::nuevo(b).unwrap();
    assert_eq!(textos(&otra), ["Hola nuevomundo"]);
    assert_eq!(cambios(&otra), cambios(&e));
    assert!(otra.doc.registrar, "el registro sigue activo al abrirlo");
    otra.doc.registrar = false;
    // Accepting everything leaves the text as it looks accepted.
    let s0 = (otra.inicio(), otra.inicio());
    otra.decidir_todos(s0, true).unwrap();
    assert_eq!(textos(&otra), [" nuevoundo"]);
    let x = xml(&mut otra);
    assert!(!x.contains("<w:ins") && !x.contains("<w:del") && !x.contains("delText"), "{x}");
    otra.deshacer(false).unwrap();
    otra.decidir_todos(s0, false).unwrap();
    assert_eq!(textos(&otra), ["Hola mundo"]);
    assert!(cambios(&otra).is_empty());
    while e.deshacer(false).is_some() {}
    assert_eq!(textos(&e), ["Hola mundo"]);
    assert!(!xml(&mut e).contains("<w:ins"));
}

#[test]
fn registrar_parrafos_y_decidir_uno() {
    let mut e = registrando(&format!("{}{}", p("uno"), p("dos")));
    let s = (en(&e, 0, 3), en(&e, 0, 3));
    let s = e.partir(s).unwrap();
    e.escribir(s, "medio", &[]).unwrap();
    assert_eq!(textos(&e), ["uno", "medio", "dos"]);
    assert!(xml(&mut e).contains("<w:rPr><w:ins "));
    // Deleting between paragraphs marks the paragraph mark as deleted.
    e.borrar((en(&e, 1, 5), en(&e, 2, 1))).unwrap();
    assert_eq!(textos(&e), ["uno", "medio", "dos"]);
    assert!(xml(&mut e).contains("<w:rPr><w:del "));
    // Next change from the beginning: the inserted paragraph break.
    let c = e.siguiente_cambio(e.inicio(), 1).unwrap();
    assert_eq!((c.0.i, c.1.i), (3, 3));
    let c2 = e.siguiente_cambio(c.1, 1).unwrap();
    assert_eq!((c2.0.i, c2.1.i), (0, 5));
    // Rejecting the paragraph insertion joins the first two.
    e.decidir(c, false).unwrap();
    assert_eq!(textos(&e), ["unomedio", "dos"]);
    // Accepting the deletion of the mark joins with the next one.
    e.decidir_todos((e.inicio(), e.inicio()), true).unwrap();
    assert_eq!(textos(&e), ["unomedioos"]);
    e.deshacer(false).unwrap();
    e.deshacer(false).unwrap();
    assert_eq!(textos(&e), ["uno", "medio", "dos"]);
}

#[test]
fn escribir_junto_a_lo_borrado_sin_registrar() {
    let mut e = con("<w:p><w:r><w:t>ab</w:t></w:r><w:del w:id='1' w:author='Luis'><w:r><w:delText>XY</w:delText></w:r></w:del><w:r><w:t>cd</w:t></w:r></w:p>");
    assert_eq!(textos(&e), ["abXYcd"]);
    // Typed right after deleted text is not left deleted.
    e.escribir((en(&e, 0, 4), en(&e, 0, 4)), "z", &[]).unwrap();
    e.escribir((en(&e, 0, 3), en(&e, 0, 3)), "q", &[]).unwrap();
    assert_eq!(textos(&e), ["abXqYzcd"]);
    assert_eq!(cambios(&e).iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["X", "Y"]);
    e.decidir_todos((e.inicio(), e.inicio()), true).unwrap();
    assert_eq!(textos(&e), ["abqzcd"]);
}

#[test]
fn copiar_sin_lo_borrado() {
    let e = con("<w:p><w:r><w:t>ab</w:t></w:r><w:del w:id='1' w:author='Luis'><w:r><w:delText>XY</w:delText></w:r></w:del><w:ins w:id='2' w:author='Luis'><w:r><w:t>cd</w:t></w:r></w:ins></w:p>");
    let r = e.copiar((e.inicio(), e.final_())).unwrap();
    let mut o = String::new();
    r.0[0].escribir(&mut o);
    assert!(!o.contains("XY") && !o.contains("ins") && o.contains("cd"), "{o}");
}

// ---------- Comments, notes, links, bookmarks, table of contents and paragraph ----------

fn parte(e: &mut Editor, n: &str) -> String {
    let b = e.bytes().unwrap();
    Paquete::de_bytes(b).unwrap().parte(n).map(|x| String::from_utf8(x.to_vec()).unwrap()).unwrap_or_default()
}

#[test]
fn comentarios_responder_resolver_y_borrar() {
    let mut e = con(&p("Hola mundo cruel"));
    e.autor = "Ana Pi".into();
    let s = (en(&e, 0, 5), en(&e, 0, 10));
    e.comentar(s, "Revisar\nesto").unwrap();
    assert_eq!(textos(&e), ["Hola mundo cruel"]);
    assert_eq!(e.doc.comentarios.len(), 1);
    let c = &e.doc.comentarios[0];
    assert_eq!((c.autor.as_str(), c.texto.as_str(), c.iniciales.as_str()), ("Ana Pi", "Revisar\nesto", "AP"));
    assert_eq!(e.comentario_en(en(&e, 0, 7)), Some(0));
    assert_eq!(e.comentario_en(en(&e, 0, 12)), None);
    // With nothing selected, the word at the cursor.
    e.comentar((en(&e, 0, 13), en(&e, 0, 13)), "otro").unwrap();
    assert_eq!(e.comentario_en(en(&e, 0, 12)), Some(1));
    let s0 = (e.inicio(), e.inicio());
    e.responder(s0, 0, "De acuerdo").unwrap();
    assert_eq!(e.doc.comentarios.len(), 3);
    let r = e.doc.comentarios.iter().position(|c| c.texto == "De acuerdo").unwrap();
    assert_eq!(e.doc.comentarios[r].padre, Some(0));
    e.resolver_comentario(s0, 0, true).unwrap();
    assert!(e.doc.comentarios[0].resuelto);
    e.cambiar_comentario(s0, 0, "Revisado").unwrap();
    assert_eq!(e.doc.comentarios[0].texto, "Revisado");
    assert!(e.doc.comentarios[0].resuelto, "cambiar el texto no pierde lo resuelto");
    // After saving and opening again everything is still there.
    let b = e.bytes().unwrap();
    let mut o = Editor::nuevo(b).unwrap();
    let v: Vec<(String, Option<usize>, bool)> = o.doc.comentarios.iter().map(|c| (c.texto.clone(), c.padre, c.resuelto)).collect();
    assert_eq!(v.len(), 3);
    assert!(v.contains(&("Revisado".into(), None, true)) && v.contains(&("De acuerdo".into(), Some(0), false)));
    let x = parte(&mut o, "word/_rels/document.xml.rels");
    assert!(x.contains("commentsExtended") && x.contains("schemas.microsoft.com/office/2011"), "{x}");
    // Deleting the first one takes its reply and its marks.
    o.borrar_comentario((o.inicio(), o.inicio()), 0).unwrap();
    assert_eq!(o.doc.comentarios.len(), 1);
    assert_eq!(o.doc.comentarios[0].texto, "otro");
    let x = xml(&mut o);
    assert_eq!(x.matches("commentRangeStart").count(), 1, "{x}");
    assert_eq!(x.matches("commentReference").count(), 1, "{x}");
    assert_eq!(textos(&o), ["Hola mundo cruel"]);
    while o.deshacer(false).is_some() {}
    assert_eq!(o.doc.comentarios.len(), 3);
    while e.deshacer(false).is_some() {}
    assert!(e.doc.comentarios.is_empty());
    assert!(!xml(&mut e).contains("comment"));
}

#[test]
fn notas_al_pie_y_al_final() {
    let mut e = con(&format!("{}{}", p("Primero"), p("Segundo")));
    let s = e.insertar_nota((en(&e, 0, 7), en(&e, 0, 7)), false).unwrap();
    assert_eq!(e.doc.notas.len(), 1);
    assert_eq!(e.doc.notas[0].marca, "1");
    // The cursor ends up in the note, and typing goes into it.
    assert!(!e.en_cuerpo(s.1.p));
    e.escribir(s, "Fuente: yo", &[]).unwrap();
    assert_eq!(e.referencia_de_nota(s.1.p).map(|r| r.i), Some(8));
    let t = |e: &Editor| e.doc.notas.iter().map(|n| { let mut v = vec![]; parrafos(&n.bloques, &mut |p| v.push(p.texto())); v.join("|") }).collect::<Vec<_>>();
    assert_eq!(t(&e), ["1 Fuente: yo"]);
    e.insertar_nota((en(&e, 0, 0), en(&e, 0, 0)), false).unwrap();
    // The numbering follows the order of the text.
    assert_eq!(e.doc.notas.iter().map(|n| n.marca.as_str()).collect::<Vec<_>>().len(), 2);
    e.insertar_nota((en(&e, 1, 7), en(&e, 1, 7)), true).unwrap();
    assert!(e.doc.notas.iter().any(|n| n.final_));
    let b = e.bytes().unwrap();
    let o = Editor::nuevo(b).unwrap();
    assert_eq!(o.doc.notas.len(), 3);
    assert!(t(&o).iter().any(|x| x.ends_with("Fuente: yo")));
    while e.deshacer(false).is_some() {}
    assert!(e.doc.notas.is_empty());
}

#[test]
fn enlaces_marcadores_y_referencias() {
    let mut e = con(&format!("{}{}", p("Ver la web de antes"), p("Aquí")));
    e.poner_enlace((en(&e, 0, 4), en(&e, 0, 10)), "ejemplo.org", "").unwrap();
    assert_eq!(e.enlace_en(en(&e, 0, 5)).as_deref(), Some("https://ejemplo.org"));
    assert_eq!(textos(&e)[0], "Ver la web de antes");
    assert!(e.poner_enlace((en(&e, 0, 0), en(&e, 0, 2)), "javascript:alert(1)", "").is_err());
    // Change the target from the cursor.
    e.poner_enlace((en(&e, 0, 6), en(&e, 0, 6)), "https://otro.es", "").unwrap();
    assert_eq!(e.enlace_en(en(&e, 0, 5)).as_deref(), Some("https://otro.es"));
    e.quitar_enlace((en(&e, 0, 6), en(&e, 0, 6))).unwrap();
    assert_eq!(e.enlace_en(en(&e, 0, 5)), None);
    assert!(!xml(&mut e).contains("hyperlink"));
    // New link with nothing selected: types the text.
    e.poner_enlace((en(&e, 1, 5), en(&e, 1, 5)), "ana@correo.es", "").unwrap();
    assert_eq!(textos(&e)[1], "Aquíana@correo.es");
    assert_eq!(e.enlace_en(en(&e, 1, 8)).as_deref(), Some("mailto:ana@correo.es"));
    e.poner_marcador((en(&e, 0, 0), en(&e, 0, 3)), "inicio del texto").unwrap();
    assert_eq!(e.marcadores().iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["inicio_del_texto"]);
    assert!(e.poner_marcador((en(&e, 0, 0), en(&e, 0, 0)), "inicio del texto").is_err());
    e.insertar_referencia((en(&e, 1, 0), en(&e, 1, 0)), "inicio_del_texto", None).unwrap();
    assert!(textos(&e)[1].starts_with("Ver la web de antes"));
    e.insertar_referencia((en(&e, 1, 0), en(&e, 1, 0)), "inicio_del_texto", Some(7)).unwrap();
    assert!(textos(&e)[1].starts_with("7Ver"));
    let x = xml(&mut e);
    assert!(x.contains("PAGEREF inicio_del_texto") && x.contains("REF inicio_del_texto"));
    e.insertar_campo((en(&e, 1, 0), en(&e, 1, 0)), CampoNuevo::Paginas, 3, 12).unwrap();
    assert!(textos(&e)[1].starts_with("\u{1}7Ver"), "{:?}", textos(&e));
}

#[test]
fn indice_con_titulos() {
    let t = |n: u8, s: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"{n}\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
    let mut e = con(&format!("{}{}{}{}", p("Portada"), t(0, "Uno"), p("texto"), t(1, "Uno y medio")));
    let s = (en(&e, 0, 0), en(&e, 0, 0));
    e.insertar_indice(s, &|_| Some(4)).unwrap();
    let v = textos(&e);
    assert!(v.iter().any(|x| x.contains("Uno\t4")) && v.iter().any(|x| x.contains("Uno y medio\t4")), "{v:?}");
    let x = xml(&mut e);
    assert!(x.contains("Table of Contents") && x.contains("w:anchor=\"_Toc") && x.contains("w:leader=\"dot\""));
    let m = x.split("w:anchor=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let destino = e.ir_a_marcador(&m).unwrap();
    assert_eq!(e.logico(destino.p), "Uno");
    // Updating does not add another one: it changes the existing one.
    e.insertar_indice((e.inicio(), e.inicio()), &|_| Some(9)).unwrap();
    let v = textos(&e);
    assert!(v.iter().any(|x| x.contains("Uno\t9")) && !v.iter().any(|x| x.contains("\t4")), "{v:?}");
    assert_eq!(xml(&mut e).matches("Table of Contents").count(), 1);
    e.deshacer(false).unwrap();
    e.deshacer(false).unwrap();
    assert!(!xml(&mut e).contains("Table of Contents"));
}

#[test]
fn parrafo_columnas_y_secciones() {
    let mut e = con(&format!("{}{}", p("uno"), p("dos")));
    let d = DatosParrafo { izq: 36., der: 0., primera: -18., antes: 6., despues: 12., interlinea: Interlinea::Multiple(1.5), alin: Alin::Justificado, con_siguiente: true, viudas: false, borde: true, fondo: Some(0xFFEE00), juntas: true, salto_antes: false };
    e.parrafos_con((en(&e, 0, 1), en(&e, 0, 1)), &FormatoP::Datos(d.clone())).unwrap();
    let pr = &e.parrafo(en(&e, 0, 0).p).unwrap().prop;
    assert_eq!(DatosParrafo::de(pr), d);
    e.columnas((e.inicio(), e.inicio()), 2).unwrap();
    assert_eq!(e.doc.secciones[0].columnas, 2);
    e.salto_seccion((en(&e, 0, 3), en(&e, 0, 3))).unwrap();
    assert_eq!(e.doc.secciones.len(), 2);
    e.deshacer(false).unwrap();
    assert_eq!(e.doc.secciones.len(), 1);
    e.salto_columna((en(&e, 1, 1), en(&e, 1, 1))).unwrap();
    assert!(xml(&mut e).contains("w:type=\"column\""));
    e.primera_distinta((e.inicio(), e.inicio()), true).unwrap();
    assert!(e.doc.secciones[0].primera_distinta && e.doc.secciones[0].cabeceras[1].is_some());
}

#[test]
fn pegar_html_y_exportar() {
    let mut e = con(&p("Antes después"));
    let h = "<h2>Tema</h2><p>Texto <b>fuerte</b> y <a href='https://a.es'>web</a></p><ul><li>uno</li><li>dos</li></ul><table><tr><td>x</td><td>y</td></tr></table>";
    e.pegar_html((en(&e, 0, 6), en(&e, 0, 6)), h).unwrap();
    let v = textos(&e);
    assert_eq!(v[0], "Antes Tema");
    assert!(v.contains(&"Texto fuerte y web".to_string()) && v.contains(&"uno".to_string()) && v.contains(&"x".to_string()), "{v:?}");
    assert!(v.last().unwrap().ends_with("después"));
    let txt = crate::exportar::texto_plano(&e.doc);
    assert!(txt.contains("x\ty\n") && txt.contains("Texto fuerte y web\n"), "{txt}");
    let html = crate::exportar::html(&e.doc, "Prueba <1>");
    assert!(html.contains("<title>Prueba &lt;1&gt;</title>") && html.contains("<b>fuerte</b>") && html.contains("<a href=\"https://a.es\">web</a>") && html.contains("<ul>") && html.contains("<table"), "{html}");
    // Copy the selection as HTML.
    let k = v.iter().position(|x| x.starts_with("Texto")).unwrap();
    let c = e.html_de((en(&e, k, 6), en(&e, k, 12)));
    assert!(c.contains("<p><b>fuerte</b></p>"), "{c}");
    e.deshacer(false).unwrap();
    assert_eq!(textos(&e), ["Antes después"]);
}

/// Leaves documents with changes, comments, notes and a table of contents in `FOLIO_MUESTRAS` to open them with LibreOffice.
#[test]
#[ignore]
fn muestras_para_libreoffice() {
    let Ok(dir) = std::env::var("FOLIO_MUESTRAS") else { return };
    let t = |n: u8, s: &str| format!("<w:p><w:pPr><w:outlineLvl w:val=\"{n}\"/></w:pPr><w:r><w:t>{s}</w:t></w:r></w:p>");
    let mut e = con(&format!("{}{}{}{}", t(0, "Capítulo uno"), p("Hola mundo cruel y bello"), t(1, "Sección"), p("Otro párrafo")));
    e.autor = "Ana Pi".into();
    e.doc.registrar = true;
    let s = e.escribir((en(&e, 1, 5), en(&e, 1, 5)), "nuevo ", &[]).unwrap();
    e.borrar((en(&e, 1, 0), en(&e, 1, 4))).unwrap();
    let _ = s;
    e.partir((en(&e, 3, 5), en(&e, 3, 5))).unwrap();
    e.doc.registrar = false;
    e.comentar((en(&e, 1, 11), en(&e, 1, 16)), "Comentario de prueba").unwrap();
    e.responder((e.inicio(), e.inicio()), 0, "Respuesta").unwrap();
    let n = e.insertar_nota((en(&e, 1, 3), en(&e, 1, 3)), false).unwrap();
    e.escribir(n, "Texto de la nota", &[]).unwrap();
    e.insertar_nota((en(&e, 3, 2), en(&e, 3, 2)), true).unwrap();
    e.insertar_indice((e.inicio(), e.inicio()), &|_| Some(1)).unwrap();
    e.poner_enlace((en(&e, 0, 0), en(&e, 0, 0)), "https://ejemplo.org", "web").unwrap_or((e.inicio(), e.inicio()));
    let fin = e.ordenada((e.inicio(), e.inicio())).0;
    let _ = fin;
    let n = textos(&e).len();
    let l = e.largo(en(&e, n - 1, 0).p);
    let s = e.pegar_html((en(&e, n - 1, l), en(&e, n - 1, l)), "<p>Pegado <b>fuerte</b> <a href='https://a.es'>web</a></p><table><tr><td>a</td><td>b</td></tr></table>").unwrap();
    let s = e.insertar_campo(s, CampoNuevo::Paginas, 1, 1).unwrap();
    let s = e.primera_distinta(s, true).unwrap();
    e.columnas(s, 2).unwrap();
    std::fs::write(format!("{dir}/muestra.docx"), e.bytes().unwrap()).unwrap();
}

#[test]
fn nota_en_texto_borrado_y_comentarios_sin_recomponer() {
    let mut e = registrando(&p("Hola mundo"));
    e.borrar((en(&e, 0, 0), en(&e, 0, 4))).unwrap();
    e.doc.registrar = false;
    // Inside deleted text, the note goes after it.
    let s = e.insertar_nota((en(&e, 0, 2), en(&e, 0, 2)), false).unwrap();
    assert!(!e.en_cuerpo(s.1.p));
    assert_eq!(e.doc.notas.len(), 1);
    e.comentar((en(&e, 0, 6), en(&e, 0, 10)), "Uno").unwrap();
    e.tomar_cambio();
    // Changing the text of a comment does not move the document.
    e.cambiar_comentario((e.inicio(), e.inicio()), 0, "Dos").unwrap();
    assert_eq!(e.tomar_cambio(), Cambio::Comentarios);
    assert_eq!(e.doc.comentarios[0].texto, "Dos");
    e.resolver_comentario((e.inicio(), e.inicio()), 0, true).unwrap();
    assert_eq!(e.tomar_cambio(), Cambio::Comentarios);
    assert!(e.doc.comentarios[0].resuelto);
    e.deshacer(false).unwrap();
    assert!(!e.doc.comentarios[0].resuelto);
}

#[test]
fn buscar_con_opciones() {
    use crate::edicion::{buscar_con, Busqueda};
    let t = "Casa casas CASA, casa";
    assert_eq!(buscar_con(t, "casa", Busqueda::default()).len(), 4);
    assert_eq!(buscar_con(t, "casa", Busqueda { mayusculas: true, palabra: false, regex: false }).len(), 2);
    assert_eq!(buscar_con(t, "casa", Busqueda { mayusculas: false, palabra: true, regex: false }), [(0, 4), (11, 15), (17, 21)]);
    let mut e = con(&format!("{}{}", p("Casa casas casa"), p("casa")));
    e.busqueda = Busqueda { mayusculas: true, palabra: true, regex: false };
    let (n, _) = e.reemplazar("casa", "piso", None, (e.inicio(), e.inicio())).unwrap();
    assert_eq!(n, 2);
    assert_eq!(textos(&e), ["Casa casas piso", "piso"]);
    // Everything done at once is undone at once.
    e.deshacer(false).unwrap();
    assert_eq!(textos(&e), ["Casa casas casa", "casa"]);
    // With a regular expression each place gets its own replacement.
    e.busqueda = Busqueda { mayusculas: false, palabra: false, regex: true };
    let (n, _) = e.reemplazar("(c)(asa)", "$2-$1", None, (e.inicio(), e.inicio())).unwrap();
    assert_eq!(n, 4);
    assert_eq!(textos(&e), ["asa-C asa-cs asa-c", "asa-c"]);
    assert!(e.reemplazar("(", "x", None, (e.inicio(), e.inicio())).is_err());
}

#[test]
fn nota_tras_comentario_sin_comentario() {
    let mut e = con(&p("Hola mundo bonito"));
    e.comentar((en(&e, 0, 11), en(&e, 0, 17)), "Ojo").unwrap();
    let s = e.insertar_nota((en(&e, 0, 17), en(&e, 0, 17)), false).unwrap();
    e.escribir(s, "Cita", &[]).unwrap();
    let mut v = vec![];
    parrafos(&e.doc.notas[0].bloques, &mut |p| v.extend(p.trozos.iter().map(|t| t.prop.comentario.clone())));
    assert!(v.iter().all(|c| c.is_none()), "{v:?}");
}

#[test]
fn desde_el_encabezado() {
    let mut e = con(&p("Cuerpo"));
    let s = (e.inicio(), e.inicio());
    e.poner_zona(s, false, "Arriba", false).unwrap();
    let z = e.doc.secciones[0].cabeceras[0].clone().unwrap();
    let mut id = 0;
    parrafos(&z, &mut |p| id = p.id);
    assert!(e.en_zona(id));
    let s = (Sitio { p: id, i: 6 }, Sitio { p: id, i: 6 });
    // Fields, different first page and no page breaks in the header.
    let s = e.insertar_campo(s, CampoNuevo::Pagina, 3, 9).unwrap();
    assert!(e.escribir(s, "\u{c}", &[]).is_err());
    e.primera_distinta(s, true).unwrap();
    assert!(e.doc.secciones[0].primera_distinta);
    let o = Editor::nuevo(e.bytes().unwrap()).unwrap();
    assert!(o.doc.secciones[0].primera_distinta && o.doc.secciones[0].cabeceras[1].is_some());
}
