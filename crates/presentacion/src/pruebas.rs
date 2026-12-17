use super::*;

const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Presentación mínima con una diapositiva, su diseño y su patrón.
fn hacer(formas: &str, mas: &str) -> Presentacion {
    let rel = |v: &[(&str, &str)]| {
        let r: String = v.iter().enumerate().map(|(i, (t, d))| format!("<Relationship Id='r{i}' Type='{RELS}/{t}' Target='{d}'/>")).collect();
        format!("<Relationships>{r}</Relationships>")
    };
    let arbol = |s: &str| format!("<p:cSld xmlns:p='p' xmlns:a='a'><p:spTree>{s}</p:spTree></p:cSld>");
    let ph = |t: &str, idx: &str, cuerpo: &str| format!("<p:sp><p:nvSpPr><p:cNvPr id='1' name='x'/><p:cNvSpPr/><p:nvPr><p:ph type='{t}' {idx}/></p:nvPr></p:nvSpPr>{cuerpo}</p:sp>");
    let xfrm = |x: i32, y: i32, w: i32, h: i32| format!("<p:spPr><a:xfrm><a:off x='{x}' y='{y}'/><a:ext cx='{w}' cy='{h}'/></a:xfrm></p:spPr>");
    let patron = format!(
        "<p:sldMaster xmlns:p='p' xmlns:a='a'>{}<p:clrMap bg1='dk1' tx1='lt1' bg2='dk2' tx2='lt2'/><p:txStyles><p:titleStyle><a:lvl1pPr algn='ctr'><a:defRPr sz='4400'/></a:lvl1pPr></p:titleStyle><p:bodyStyle><a:lvl1pPr marL='342900' indent='-342900'><a:buChar char='•'/><a:defRPr sz='2000'/></a:lvl1pPr></p:bodyStyle></p:txStyles></p:sldMaster>",
        arbol(&(ph("title", "", &xfrm(0, 0, 6350000, 1270000)) + &ph("body", "idx='1'", &xfrm(0, 1270000, 6350000, 2540000)) + "<p:sp><p:nvSpPr><p:cNvPr id='9' name='y'/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='12700' cy='12700'/></a:xfrm><a:solidFill><a:schemeClr val='bg1'/></a:solidFill></p:spPr></p:sp>"))
    );
    let diseno = format!("<p:sldLayout xmlns:p='p' xmlns:a='a'>{}</p:sldLayout>", arbol(&ph("body", "idx='1'", &format!("<p:spPr/><p:txBody><a:bodyPr anchor='b'/><a:p><a:r><a:t>Pulsa aquí</a:t></a:r></a:p></p:txBody>"))));
    let mut q = Paquete::nuevo(&[
        ("_rels/.rels", &rel(&[("officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", "<p:presentation xmlns:p='p' xmlns:r='r'><p:sldIdLst><p:sldId id='1' r:id='r0'/></p:sldIdLst><p:sldSz cx='6350000' cy='3810000'/></p:presentation>"),
        ("ppt/_rels/presentation.xml.rels", &rel(&[("slide", "slides/s1.xml")])),
        ("ppt/slides/s1.xml", &format!("<p:sld xmlns:p='p' xmlns:a='a' {mas}>{}</p:sld>", arbol(formas))),
        ("ppt/slides/_rels/s1.xml.rels", &rel(&[("slideLayout", "../d.xml")])),
        ("ppt/d.xml", &diseno),
        ("ppt/_rels/d.xml.rels", &rel(&[("slideMaster", "m.xml")])),
        ("ppt/m.xml", &patron),
    ]);
    leer(&mut q, &mut Fuentes::default(), &mut |_| {}).unwrap()
}
fn forma(ph: &str, xfrm: &str, texto: &str) -> String {
    format!("<p:sp><p:nvSpPr><p:cNvPr id='2' name='x'/><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr/>{texto}</p:txBody></p:sp>")
}
fn xf(atr: &str) -> String {
    format!("<a:xfrm {atr}><a:off x='1270000' y='1270000'/><a:ext cx='2540000' cy='1270000'/></a:xfrm>")
}

#[test]
fn hereda_sitio_letra_y_color() {
    let s = forma("<p:ph type='title'/>", "", "<a:p><a:r><a:t>Hola</a:t></a:r></a:p>") + &forma("<p:ph idx='1'/>", "", "<a:p><a:r><a:t>Uno</a:t></a:r></a:p>");
    let p = hacer(&s, "");
    let g = &p.paginas[0];
    assert_eq!((g.ancho, g.alto), (500., 300.));
    // Viñeta incluida; lo del diseño para rellenar no sale.
    assert_eq!(g.texto(), "Hola\n•\tUno\n");
    let t = &g.textos[0];
    assert_eq!(t.tam, 44.);
    assert!((t.x + t.w / 2. - 250.).abs() < 1., "centrado por el patrón");
    let u = g.textos.last().unwrap();
    assert!(u.tam == 20. && (u.x - 34.2).abs() < 0.2, "{u:?}");
    assert!(u.y > 250., "abajo por el diseño: {}", u.y);
    // El mapa de colores del patrón cambia claro por oscuro.
    let blanco = g.ordenes.iter().any(|o| matches!(o, Orden::Texto { color: 0xFFFFFF, .. }));
    assert!(blanco);
    assert!(g.ordenes.iter().any(|o| matches!(o, Orden::Rect { w, color: 0, .. } if *w == 1.)), "la forma suelta del patrón sí sale");
}
#[test]
fn giros_y_grupos() {
    let t = "<a:p><a:r><a:t>Giro</a:t></a:r></a:p>";
    let p = hacer(&forma("", &xf("rot='5400000'"), t), "");
    let Some(Orden::Texto { giro, x, y, .. }) = p.paginas[0].ordenes.iter().find(|o| matches!(o, Orden::Texto { .. })) else { panic!() };
    assert_eq!(*giro, 270.);
    // La esquina de arriba a la izquierda pasa arriba a la derecha.
    assert!((200. ..250.).contains(x) && (50. ..70.).contains(y), "{x} {y}");
    let g = format!("<p:grpSp><p:nvGrpSpPr/><p:grpSpPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='1270000' cy='1270000'/><a:chOff x='1270000' y='1270000'/><a:chExt cx='2540000' cy='1270000'/></a:xfrm></p:grpSpPr>{}</p:grpSp>", forma("", &(xf("") + "<a:solidFill><a:srgbClr val='FF0000'/></a:solidFill>"), t));
    let p = hacer(&g, "");
    assert!(p.paginas[0].ordenes.iter().any(|o| matches!(o, Orden::Rect { x: 0., y: 0., w: 100., h: 100., color: 0xFF0000 })));
}
#[test]
fn listas_numeradas_tabla_y_oculta() {
    let pp = |l: u8, t: &str| format!("<a:p><a:pPr lvl='{l}'><a:buAutoNum type='arabicPeriod'/></a:pPr><a:r><a:t>{t}</a:t></a:r></a:p>");
    let s = forma("", &xf(""), &(pp(0, "a") + &pp(1, "b") + &pp(0, "c") + &pp(1, "d")));
    let tc = |a: &str, t: &str| format!("<a:tc {a}><a:txBody><a:bodyPr/><a:p><a:r><a:t>{t}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>");
    let tabla = format!(
        "<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id='4' name='t'/></p:nvGraphicFramePr><p:xfrm><a:off x='0' y='0'/><a:ext cx='2540000' cy='254000'/></p:xfrm><a:graphic><a:graphicData><a:tbl><a:tblPr firstRow='1' bandRow='1'><a:tableStyleId>{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}</a:tableStyleId></a:tblPr><a:tblGrid><a:gridCol w='1270000'/><a:gridCol w='1270000'/></a:tblGrid><a:tr h='1'>{}{}</a:tr><a:tr h='1'>{}{}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>",
        tc("gridSpan='2'", "cab"), tc("hMerge='1'", "no"), tc("", "x"), tc("", "y")
    );
    let p = hacer(&(s + &tabla), "show='0'");
    assert_eq!(p.paginas[0].texto(), "1.\ta\n1.\tb\n2.\tc\n1.\td\ncab\nx\ny\n");
    assert_eq!(p.ocultas, [true]);
    let cab = p.paginas[0].ordenes.iter().find_map(|o| match o { Orden::Rect { w, h, color: 0x4472C4, .. } => Some((*w, *h)), _ => None }).unwrap();
    assert!(cab.0 == 200. && cab.1 > 20., "la fila crece con su texto: {cab:?}");
}
