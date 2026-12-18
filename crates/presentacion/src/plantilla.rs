//! Presentación nueva, hecha aquí: 16:9, un tema sencillo, su patrón y los diseños de siempre.
use ooxml::Paquete;

const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub(crate) const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
pub(crate) const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const CT_DIAPO: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
pub(crate) const CT_NOTAS: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
pub(crate) const CT_PATRON_NOTAS: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
pub(crate) const CT_TEMA: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
const ANCHO: i64 = 12_192_000;
const ALTO: i64 = 6_858_000;

pub(crate) fn rels(v: &[(&str, &str, &str)]) -> String {
    let r: String = v.iter().map(|(i, t, d)| format!("<Relationship Id=\"{i}\" Type=\"{REL}/{t}\" Target=\"{d}\"/>")).collect();
    format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{r}</Relationships>")
}

fn tema(nombre: &str) -> String {
    let c = |k: &str, v: &str| format!("<a:{k}><a:srgbClr val=\"{v}\"/></a:{k}>");
    let colores = [("dk1", "000000"), ("lt1", "FFFFFF"), ("dk2", "1F3864"), ("lt2", "E7E6E6"), ("accent1", "2F6FB3"), ("accent2", "E0782F"), ("accent3", "8A8F98"), ("accent4", "F2B632"), ("accent5", "4BA3C7"), ("accent6", "5FA854"), ("hlink", "0563C1"), ("folHlink", "954F72")].map(|(k, v)| c(k, v)).concat();
    let liso = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>";
    let ln = |w: u32| format!("<a:ln w=\"{w}\" cap=\"flat\" cmpd=\"sng\" algn=\"ctr\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:prstDash val=\"solid\"/><a:miter lim=\"800000\"/></a:ln>");
    let fuente = |f: &str| format!("<a:latin typeface=\"{f}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>");
    format!(
        "{CAB}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"{nombre}\"><a:themeElements><a:clrScheme name=\"Proyector\">{colores}</a:clrScheme><a:fontScheme name=\"Proyector\"><a:majorFont>{}</a:majorFont><a:minorFont>{}</a:minorFont></a:fontScheme><a:fmtScheme name=\"Proyector\"><a:fillStyleLst>{liso}{liso}{liso}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{liso}{liso}{liso}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        fuente("Calibri Light"),
        fuente("Calibri"),
        ln(6350),
        ln(12700),
        ln(19050)
    )
}

/// Marcador de posición; sin sitio, lo hereda.
fn ph(id: u32, nombre: &str, tipo: &str, idx: Option<u32>, sitio: Option<(i64, i64, i64, i64)>, mas: &str, texto: &str) -> String {
    let idx = idx.map_or(String::new(), |i| format!(" idx=\"{i}\""));
    let tipo = if tipo == "obj" { String::new() } else { format!(" type=\"{tipo}\"") };
    let xfrm = sitio.map_or(String::new(), |(x, y, w, h)| format!("<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm>"));
    let p = if texto.is_empty() { "<a:p><a:endParaRPr lang=\"es-ES\"/></a:p>".to_string() } else { format!("<a:p><a:r><a:rPr lang=\"es-ES\"/><a:t>{texto}</a:t></a:r></a:p>") };
    format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{nombre}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph{tipo}{idx}/></p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr{mas}/><a:lstStyle/>{p}</p:txBody></p:sp>")
}
pub(crate) fn arbol(nombre: &str, formas: &str) -> String {
    let n = if nombre.is_empty() { String::new() } else { format!(" name=\"{nombre}\"") };
    format!("<p:cSld{n}><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{formas}</p:spTree></p:cSld>")
}
fn pies() -> String {
    let y = ALTO - 365_125 - 270_000;
    ph(4, "Fecha", "dt", Some(10), Some((838_200, y, 2_743_200, 365_125)), "", "")
        + &ph(5, "Pie de página", "ftr", Some(11), Some((4_038_600, y, 4_114_800, 365_125)), "", "")
        + &ph(6, "Número de diapositiva", "sldNum", Some(12), Some((8_610_600, y, 2_743_200, 365_125)), "", "")
}

fn patron(dibujo: bool) -> String {
    let n = |sz: u32, b: &str| format!("<a:defRPr sz=\"{sz}\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"{b}\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr>");
    let nivel = |i: u32, marl: u32, sz: u32| format!("<a:lvl{i}pPr marL=\"{marl}\" indent=\"-228600\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:lnSpc><a:spcPct val=\"90000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"1000\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>{}</a:lvl{i}pPr>", n(sz, "+mn-lt"));
    let cuerpo: String = [(1, 228_600, 2800), (2, 685_800, 2400), (3, 1_143_000, 2000), (4, 1_600_200, 1800), (5, 2_057_400, 1800)].map(|(i, m, s)| nivel(i, m, s)).concat();
    let otro = "<a:defPPr><a:defRPr lang=\"es-ES\"/></a:defPPr><a:lvl1pPr marL=\"0\" algn=\"l\" defTabSz=\"914400\"><a:defRPr sz=\"1800\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl1pPr>";
    let formas = ph(2, "Título", "title", None, Some((838_200, 365_125, 10_515_600, 1_325_563)), " vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\" anchor=\"ctr\"", "")
        + &ph(3, "Texto", "body", Some(1), Some((838_200, 1_825_625, 10_515_600, 4_351_338)), " vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"", "")
        + &pies();
    // A drawing page has no placeholders: everything on it is free shapes.
    let formas = if dibujo { String::new() } else { formas };
    let n_disenos = if dibujo { 1 } else { DISENOS.len() };
    let disenos: String = (1..=n_disenos).map(|i| format!("<p:sldLayoutId id=\"{}\" r:id=\"rId{i}\"/>", 2_147_483_648u64 + i as u64)).collect();
    format!(
        "{CAB}<p:sldMaster {NS}>{}<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst>{disenos}</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:lnSpc><a:spcPct val=\"90000\"/></a:lnSpc><a:spcBef><a:spcPct val=\"0\"/></a:spcBef><a:buNone/>{}</a:lvl1pPr></p:titleStyle><p:bodyStyle>{cuerpo}</p:bodyStyle><p:otherStyle>{otro}</p:otherStyle></p:txStyles></p:sldMaster>",
        arbol("", &formas).replace("<p:cSld>", "<p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg>"),
        n(4400, "+mj-lt")
    )
}

/// Nombre, tipo y marcadores de cada diseño.
const DISENOS: [(&str, &str); 6] = [("Diapositiva de título", "title"), ("Título y objetos", "obj"), ("Encabezado de sección", "secHead"), ("Dos objetos", "twoObj"), ("Solo el título", "titleOnly"), ("En blanco", "blank")];

fn diseno(i: usize, dibujo: bool) -> String {
    let (nombre, tipo) = DISENOS[i];
    let centro = " anchor=\"ctr\"";
    let formas = match tipo {
        "title" => {
            ph(2, "Título", "ctrTitle", None, Some((1_524_000, 1_122_363, 9_144_000, 2_387_600)), " anchor=\"b\"", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr algn=\"ctr\"><a:defRPr sz=\"6000\"/></a:lvl1pPr></a:lstStyle>")
                + &ph(3, "Subtítulo", "subTitle", Some(1), Some((1_524_000, 3_602_038, 9_144_000, 1_655_762)), "", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr marL=\"0\" indent=\"0\" algn=\"ctr\"><a:buNone/><a:defRPr sz=\"2400\"/></a:lvl1pPr></a:lstStyle>")
        }
        "obj" => ph(2, "Título", "title", None, None, "", "") + &ph(3, "Contenido", "obj", Some(1), None, "", ""),
        "secHead" => {
            ph(2, "Título", "title", None, Some((831_850, 1_709_738, 10_515_600, 2_852_737)), " anchor=\"b\"", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr><a:defRPr sz=\"6000\"/></a:lvl1pPr></a:lstStyle>")
                + &ph(3, "Texto", "body", Some(1), Some((831_850, 4_589_463, 10_515_600, 1_500_187)), "", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr marL=\"0\" indent=\"0\"><a:buNone/><a:defRPr sz=\"2400\"><a:solidFill><a:schemeClr val=\"tx1\"><a:tint val=\"75000\"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>")
        }
        "twoObj" => ph(2, "Título", "title", None, None, "", "") + &ph(3, "Contenido izquierdo", "obj", Some(1), Some((838_200, 1_825_625, 5_181_600, 4_351_338)), "", "") + &ph(4, "Contenido derecho", "obj", Some(2), Some((6_172_200, 1_825_625, 5_181_600, 4_351_338)), "", ""),
        "titleOnly" => ph(2, "Título", "title", None, None, centro, ""),
        _ => String::new(),
    };
    let pies = if dibujo { String::new() } else { pies() };
    let pies = pies.replace("id=\"4\"", "id=\"7\"").replace("id=\"5\"", "id=\"8\"").replace("id=\"6\"", "id=\"9\"");
    format!("{CAB}<p:sldLayout {NS} type=\"{tipo}\" preserve=\"1\">{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>", arbol(nombre, &(formas + &pies)))
}

/// Patrón de las notas del orador, que hace falta para poder escribirlas.
pub(crate) fn patron_notas() -> String {
    let formas = ph(2, "Imagen de la diapositiva", "sldImg", Some(2), Some((685_800, 1_143_000, 5_486_400, 3_086_100)), "", "").replace("<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"es-ES\"/></a:p></p:txBody>", "")
        + &ph(3, "Notas", "body", Some(3), Some((685_800, 4_400_550, 5_486_400, 3_600_450)), "", "");
    let nivel = "<a:lvl1pPr marL=\"0\" algn=\"l\" defTabSz=\"914400\"><a:defRPr sz=\"1200\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr>";
    format!("{CAB}<p:notesMaster {NS}>{}<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:notesStyle>{nivel}</p:notesStyle></p:notesMaster>", arbol("", &formas))
}
pub(crate) fn tema_notas() -> String {
    tema("Notas")
}

/// Diapositiva vacía con los marcadores de un diseño. `marcadores`: tipo e índice.
pub(crate) fn diapositiva(marcadores: &[(String, Option<String>)]) -> String {
    let mut formas = String::new();
    for (k, (t, idx)) in marcadores.iter().enumerate() {
        let id = k as u32 + 2;
        let nombre = match t.as_str() {
            "title" | "ctrTitle" => "Título",
            "subTitle" => "Subtítulo",
            "pic" => "Imagen",
            _ => "Contenido",
        };
        let idx = idx.as_ref().map_or(String::new(), |i| format!(" idx=\"{i}\""));
        let tipo = if t == "obj" { String::new() } else { format!(" type=\"{t}\"") };
        let cuerpo = if matches!(t.as_str(), "pic" | "chart" | "tbl" | "dgm" | "media" | "clipArt") { String::new() } else { "<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"es-ES\"/></a:p></p:txBody>".into() };
        formas += &format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{nombre} {}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph{tipo}{idx}/></p:nvPr></p:nvSpPr><p:spPr/>{cuerpo}</p:sp>", id - 1);
    }
    format!("{CAB}<p:sld {NS}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>", arbol("", &formas))
}

/// Paquete de una presentación nueva con una diapositiva de título.
pub fn nueva() -> Paquete {
    construir(ANCHO, ALTO, false)
}

/// A new drawing: one blank A4 landscape page, a master without placeholders and a single
/// blank layout, so that every new page is blank too.
pub fn dibujo() -> Paquete {
    construir(10_692_000, 7_560_000, true)
}

fn construir(ancho: i64, alto: i64, dibujo: bool) -> Paquete {
    // Index in `DISENOS` of each layout written.
    let disenos: Vec<usize> = if dibujo { vec![DISENOS.len() - 1] } else { (0..DISENOS.len()).collect() };
    let mut tipos = String::from("<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Default Extension=\"bmp\" ContentType=\"image/bmp\"/>");
    let ov = |p: &str, t: &str| format!("<Override PartName=\"/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.{t}\"/>");
    tipos += &ov("ppt/presentation.xml", "presentationml.presentation.main+xml");
    tipos += &ov("ppt/slideMasters/slideMaster1.xml", "presentationml.slideMaster+xml");
    for i in 1..=disenos.len() {
        tipos += &ov(&format!("ppt/slideLayouts/slideLayout{i}.xml"), "presentationml.slideLayout+xml");
    }
    tipos += &ov("ppt/slides/slide1.xml", "presentationml.slide+xml");
    tipos += &ov("ppt/notesMasters/notesMaster1.xml", "presentationml.notesMaster+xml");
    tipos += &ov("ppt/theme/theme1.xml", "theme+xml");
    tipos += &ov("ppt/theme/theme2.xml", "theme+xml");
    tipos += &ov("ppt/presProps.xml", "presentationml.presProps+xml");
    tipos += &ov("ppt/viewProps.xml", "presentationml.viewProps+xml");
    tipos += &ov("ppt/tableStyles.xml", "presentationml.tableStyles+xml");
    tipos += "<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>";
    let tipos = format!("{CAB}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">{tipos}</Types>");
    let pres = format!(
        "{CAB}<p:presentation {NS} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id=\"rId3\"/></p:notesMasterIdLst><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst><p:sldSz cx=\"{ancho}\" cy=\"{alto}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/><p:defaultTextStyle><a:defPPr><a:defRPr lang=\"es-ES\"/></a:defPPr></p:defaultTextStyle></p:presentation>"
    );
    let pres_rels = rels(&[("rId1", "slideMaster", "slideMasters/slideMaster1.xml"), ("rId2", "slide", "slides/slide1.xml"), ("rId3", "notesMaster", "notesMasters/notesMaster1.xml"), ("rId4", "presProps", "presProps.xml"), ("rId5", "viewProps", "viewProps.xml"), ("rId6", "theme", "theme/theme1.xml"), ("rId7", "tableStyles", "tableStyles.xml")]);
    let mut pat_rels: Vec<(String, &str, String)> = (1..=disenos.len()).map(|i| (format!("rId{i}"), "slideLayout", format!("../slideLayouts/slideLayout{i}.xml"))).collect();
    pat_rels.push((format!("rId{}", disenos.len() + 1), "theme", "../theme/theme1.xml".into()));
    let pat_rels = rels(&pat_rels.iter().map(|(a, b, c)| (a.as_str(), *b, c.as_str())).collect::<Vec<_>>());
    let dis_rels = rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]);
    let primera = if dibujo { diapositiva(&[]) } else { diapositiva(&[("ctrTitle".into(), None), ("subTitle".into(), Some("1".into()))]) };
    let app = format!("{CAB}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Proyector</Application><Slides>1</Slides></Properties>");
    let core = format!("{CAB}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title></dc:title></cp:coreProperties>");
    let mut v: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), tipos),
        ("_rels/.rels".into(), rels(&[("rId1", "officeDocument", "ppt/presentation.xml"), ("rId2", "extended-properties", "docProps/app.xml")]).replace("</Relationships>", "<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>")),
        ("docProps/app.xml".into(), app),
        ("docProps/core.xml".into(), core),
        ("ppt/presentation.xml".into(), pres),
        ("ppt/_rels/presentation.xml.rels".into(), pres_rels),
        ("ppt/slideMasters/slideMaster1.xml".into(), patron(dibujo)),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), pat_rels),
        ("ppt/slides/slide1.xml".into(), primera),
        ("ppt/slides/_rels/slide1.xml.rels".into(), rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")])),
        ("ppt/notesMasters/notesMaster1.xml".into(), patron_notas()),
        ("ppt/notesMasters/_rels/notesMaster1.xml.rels".into(), rels(&[("rId1", "theme", "../theme/theme2.xml")])),
        ("ppt/theme/theme1.xml".into(), tema("Proyector")),
        ("ppt/theme/theme2.xml".into(), tema_notas()),
        ("ppt/presProps.xml".into(), format!("{CAB}<p:presentationPr {NS}/>")),
        ("ppt/viewProps.xml".into(), format!("{CAB}<p:viewPr {NS}><p:normalViewPr><p:restoredLeft sz=\"15620\"/><p:restoredTop sz=\"94660\"/></p:normalViewPr><p:gridSpacing cx=\"72008\" cy=\"72008\"/></p:viewPr>")),
        ("ppt/tableStyles.xml".into(), format!("{CAB}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\"/>")),
    ];
    for (i, k) in disenos.iter().enumerate() {
        v.push((format!("ppt/slideLayouts/slideLayout{}.xml", i + 1), diseno(*k, dibujo)));
        v.push((format!("ppt/slideLayouts/_rels/slideLayout{}.xml.rels", i + 1), dis_rels.clone()));
    }
    let r: Vec<(&str, &str)> = v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    Paquete::nuevo(&r)
}
