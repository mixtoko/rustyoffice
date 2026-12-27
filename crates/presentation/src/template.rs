//! New presentation, made here: 16:9, a simple theme, its master and the usual layouts.
use ooxml::tree::{Child, Elem, Tree};
use ooxml::Package;

pub(crate) const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
pub(crate) const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
pub(crate) const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const CT_SLIDE: &str = "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
pub(crate) const CT_NOTES: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
pub(crate) const CT_NOTES_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
pub(crate) const CT_HANDOUT_MASTER: &str = "application/vnd.openxmlformats-officedocument.presentationml.handoutMaster+xml";
pub(crate) const CT_THEME: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
pub(crate) const WIDTH: i64 = 12_192_000;
pub(crate) const HEIGHT: i64 = 6_858_000;

pub(crate) fn rels(v: &[(&str, &str, &str)]) -> String {
    let r: String = v.iter().map(|(i, t, d)| format!("<Relationship Id=\"{i}\" Type=\"{REL}/{t}\" Target=\"{d}\"/>")).collect();
    format!("{HEADER}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{r}</Relationships>")
}

fn theme(name: &str) -> String {
    theme_with(name, &[0x000000, 0xFFFFFF, 0x1F3864, 0xE7E6E6, 0x2F6FB3, 0xE0782F, 0x8A8F98, 0xF2B632, 0x4BA3C7, 0x5FA854, 0x0563C1, 0x954F72], "Calibri Light", "Calibri")
}
pub(crate) use ooxml::theme::xml as theme_with;

/// Placeholder; with no place, it inherits it.
fn ph(id: u32, name: &'static str, kind: &str, idx: Option<u32>, position: Option<(i64, i64, i64, i64)>, more: &str, text: &str) -> String {
    let name = ooxml::word(name);
    let idx = idx.map_or(String::new(), |i| format!(" idx=\"{i}\""));
    let kind = if kind == "obj" { String::new() } else { format!(" type=\"{kind}\"") };
    let xfrm = position.map_or(String::new(), |(x, y, w, h)| format!("<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm>"));
    let p = if text.is_empty() { "<a:p><a:endParaRPr lang=\"es-ES\"/></a:p>".to_string() } else { format!("<a:p><a:r><a:rPr lang=\"es-ES\"/><a:t>{text}</a:t></a:r></a:p>") };
    format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph{kind}{idx}/></p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr><p:txBody><a:bodyPr{more}/><a:lstStyle/>{p}</p:txBody></p:sp>")
}
pub(crate) fn tree(name: &str, shapes: &str) -> String {
    let n = if name.is_empty() { String::new() } else { format!(" name=\"{name}\"") };
    format!("<p:cSld{n}><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>{shapes}</p:spTree></p:cSld>")
}
const NOTHING: &str = "<a:p><a:endParaRPr lang=\"es-ES\"/></a:p>";
/// The text of the placeholders of a master or of a layout, that only says what they are for.
fn told(shape: String, text: &str) -> String {
    shape.replace(NOTHING, text)
}
/// Date, footer and number: small and grey, at the left, centred and at the right.
fn footers() -> String {
    let y = HEIGHT - 365_125 - 270_000;
    let foot = |id, name, kind, idx, x, w, align| {
        let style = format!("<a:lstStyle><a:lvl1pPr algn=\"{align}\"><a:defRPr sz=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod val=\"65000\"/><a:lumOff val=\"35000\"/></a:schemeClr></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl1pPr></a:lstStyle>");
        let shape = ph(id, name, kind, Some(idx), Some((x, y, w, 365_125)), " anchor=\"ctr\"", "").replace("<a:lstStyle/>", &style);
        // LibreOffice shows the number of the master, not that of the slide: it has to have one.
        // The letters of the date and the footer it takes from what is written in those of the layout.
        let inside = if kind == "sldNum" { "<a:fld id=\"{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}\" type=\"slidenum\"><a:rPr lang=\"es-ES\"/><a:t>‹#›</a:t></a:fld>" } else { "<a:r><a:rPr lang=\"es-ES\"/><a:t> </a:t></a:r>" };
        shape.replace("<a:p>", &format!("<a:p>{inside}"))
    };
    foot(4, "Fecha", "dt", 10, 838_200, 2_743_200, "l") + &foot(5, "Pie de página", "ftr", 11, 4_038_600, 4_114_800, "ctr") + &foot(6, "Número de diapositiva", "sldNum", 12, 8_610_600, 2_743_200, "r")
}

/// The letters of what is not a placeholder. They go in the master and in the presentation: PowerPoint
/// and LibreOffice look at the second for a text box, and without them it has another font.
fn other() -> String {
    let level = |i: u32| {
        format!(
            "<a:lvl{i}pPr marL=\"{}\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:defRPr sz=\"1800\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr></a:lvl{i}pPr>",
            (i - 1) * 457_200
        )
    };
    format!("<a:defPPr><a:defRPr lang=\"es-ES\"/></a:defPPr>{}", (1..=9).map(level).collect::<String>())
}

fn master(drawing: bool) -> String {
    let n = |sz: u32, b: &str| format!("<a:defRPr sz=\"{sz}\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"{b}\"/><a:ea typeface=\"+mn-ea\"/><a:cs typeface=\"+mn-cs\"/></a:defRPr>");
    let level = |i: u32, marl: u32, sz: u32| format!("<a:lvl{i}pPr marL=\"{marl}\" indent=\"-228600\" algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:lnSpc><a:spcPct val=\"90000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"1000\"/></a:spcBef><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>{}</a:lvl{i}pPr>", n(sz, "+mn-lt"));
    let body: String = [(1, 228_600, 2800), (2, 685_800, 2400), (3, 1_143_000, 2000), (4, 1_600_200, 1800), (5, 2_057_400, 1800)].map(|(i, m, s)| level(i, m, s)).concat();
    let shapes = told(ph(2, "Título", "title", None, Some((838_200, 365_125, 10_515_600, 1_325_563)), " vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\" anchor=\"ctr\"", ""), &ooxml::title_line())
        + &ph(3, "Texto", "body", Some(1), Some((838_200, 1_825_625, 10_515_600, 4_351_338)), " vert=\"horz\" lIns=\"91440\" tIns=\"45720\" rIns=\"91440\" bIns=\"45720\" rtlCol=\"0\"", "").replace("<a:p><a:endParaRPr lang=\"es-ES\"/></a:p>", &ooxml::body_levels())
        + &footers();
    // The letters get smaller when the text does not fit, as in PowerPoint and LibreOffice.
    let shapes = shapes.replace("rtlCol=\"0\" anchor=\"ctr\"/>", "rtlCol=\"0\" anchor=\"ctr\"><a:normAutofit/></a:bodyPr>").replace("rtlCol=\"0\"/>", "rtlCol=\"0\"><a:normAutofit/></a:bodyPr>");
    // A drawing page has no placeholders: everything on it is free shapes.
    let shapes = if drawing { String::new() } else { shapes };
    let n_layouts = if drawing { 1 } else { LAYOUTS.len() };
    let layouts: String = (1..=n_layouts).map(|i| format!("<p:sldLayoutId id=\"{}\" r:id=\"rId{i}\"/>", 2_147_483_648u64 + i as u64)).collect();
    format!(
        "{HEADER}<p:sldMaster {NS}>{}<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:sldLayoutIdLst>{layouts}</p:sldLayoutIdLst><p:txStyles><p:titleStyle><a:lvl1pPr algn=\"l\" defTabSz=\"914400\" rtl=\"0\" eaLnBrk=\"1\" latinLnBrk=\"0\" hangingPunct=\"1\"><a:lnSpc><a:spcPct val=\"90000\"/></a:lnSpc><a:spcBef><a:spcPct val=\"0\"/></a:spcBef><a:buNone/>{}</a:lvl1pPr></p:titleStyle><p:bodyStyle>{body}</p:bodyStyle><p:otherStyle>{}</p:otherStyle></p:txStyles></p:sldMaster>",
        tree("", &shapes).replace("<p:cSld>", "<p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg>"),
        n(4400, "+mj-lt"),
        other()
    )
}

/// Name, type and placeholders of each layout.
const LAYOUTS: [(&str, &str); 10] = [("Diapositiva de título", "title"), ("Título y objetos", "obj"), ("Encabezado de sección", "secHead"), ("Dos objetos", "twoObj"), ("Solo el título", "titleOnly"), ("En blanco", "blank"),
    ("Comparación", "twoTxTwoObj"), ("Objeto con texto", "objTx"), ("Imagen con texto", "picTx"), ("Cuatro objetos", "fourObj")];
const BLANK: usize = 5;
/// Whether it is the name of a layout of the presentations made here.
pub fn is_layout(name: &str) -> bool {
    LAYOUTS.iter().any(|l| l.0 == name)
}

/// A text of a layout with no bullets at any level.
fn plain(shape: &str, size: u32, bold: bool) -> String {
    let b = if bold { " b=\"1\"" } else { "" };
    let levels: String = (1..10).map(|n| format!("<a:lvl{n}pPr marL=\"{}\" indent=\"0\"><a:buNone/><a:defRPr sz=\"{}\"{b}/></a:lvl{n}pPr>", (n - 1) * 457_200, (size - 200 * (n - 1).min(2)).max(1000))).collect();
    shape.replace("<a:lstStyle/>", &format!("<a:lstStyle>{levels}</a:lstStyle>"))
}

fn layout(i: usize, drawing: bool) -> String {
    let (name, kind) = LAYOUTS[i];
    let center = " anchor=\"ctr\"";
    // With its words, LibreOffice takes from each one how a new slide with it is.
    let ph = |id, name, kind: &str, idx, position, more, text| {
        let line = if kind.ends_with("itle") && kind != "subTitle" { ooxml::title_line() } else { ooxml::body_levels() };
        told(ph(id, name, kind, idx, position, more, text), &line)
    };
    let shapes = match kind {
        "title" => {
            // The other levels of a subtitle are centred and without a bullet too.
            let levels: String = (2..10).map(|n| format!("<a:lvl{n}pPr marL=\"{}\" indent=\"0\" algn=\"ctr\"><a:buNone/><a:defRPr sz=\"{}\"/></a:lvl{n}pPr>", (n - 1) * 457_200, [2000, 1800, 1600][(n - 2).min(2)])).collect();
            ph(2, "Título", "ctrTitle", None, Some((1_524_000, 1_122_363, 9_144_000, 2_387_600)), " anchor=\"b\"", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr algn=\"ctr\"><a:defRPr sz=\"6000\"/></a:lvl1pPr></a:lstStyle>")
                + &ph(3, "Subtítulo", "subTitle", Some(1), Some((1_524_000, 3_602_038, 9_144_000, 1_655_762)), "", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr marL=\"0\" indent=\"0\" algn=\"ctr\"><a:buNone/><a:defRPr sz=\"2400\"/></a:lvl1pPr>LEVELS</a:lstStyle>").replace("LEVELS", &levels)
        }
        "obj" => ph(2, "Título", "title", None, None, "", "") + &ph(3, "Contenido", "obj", Some(1), None, "", ""),
        "secHead" => {
            ph(2, "Título", "title", None, Some((831_850, 1_709_738, 10_515_600, 2_852_737)), " anchor=\"b\"", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr><a:defRPr sz=\"6000\"/></a:lvl1pPr></a:lstStyle>")
                + &ph(3, "Texto", "body", Some(1), Some((831_850, 4_589_463, 10_515_600, 1_500_187)), "", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr marL=\"0\" indent=\"0\"><a:buNone/><a:defRPr sz=\"2400\"><a:solidFill><a:schemeClr val=\"tx1\"><a:tint val=\"75000\"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr></a:lstStyle>")
        }
        "twoObj" => ph(2, "Título", "title", None, None, "", "") + &ph(3, "Contenido izquierdo", "obj", Some(1), Some((838_200, 1_825_625, 5_181_600, 4_351_338)), "", "") + &ph(4, "Contenido derecho", "obj", Some(2), Some((6_172_200, 1_825_625, 5_181_600, 4_351_338)), "", ""),
        "twoTxTwoObj" => {
            let head = |id, name, idx, x| plain(&ph(id, name, "body", Some(idx), Some((x, 1_681_163, 5_157_787, 823_912)), " anchor=\"b\"", ""), 2400, true);
            ph(2, "Título", "title", None, None, "", "")
                + &head(3, "Texto izquierdo", 1, 839_788)
                + &ph(4, "Contenido izquierdo", "obj", Some(2), Some((839_788, 2_505_075, 5_157_787, 3_684_588)), "", "")
                + &head(5, "Texto derecho", 3, 6_172_200)
                + &ph(6, "Contenido derecho", "obj", Some(4), Some((6_172_200, 2_505_075, 5_183_188, 3_684_588)), "", "")
        }
        "objTx" | "picTx" => {
            let (name, what) = if kind == "picTx" { ("Imagen", "pic") } else { ("Contenido", "obj") };
            ph(2, "Título", "title", None, Some((839_788, 457_200, 3_932_237, 1_600_200)), " anchor=\"b\"", "").replace("<a:lstStyle/>", "<a:lstStyle><a:lvl1pPr><a:defRPr sz=\"3200\"/></a:lvl1pPr></a:lstStyle>")
                + &ph(3, name, what, Some(1), Some((5_183_188, 987_425, 6_172_200, 4_873_625)), "", "")
                + &plain(&ph(4, "Texto", "body", Some(2), Some((839_788, 2_057_400, 3_932_237, 3_811_588)), "", ""), 1600, false)
        }
        "fourObj" => {
            let one = |k: u32, x, y| ph(3 + k, "Contenido", "obj", Some(1 + k), Some((x, y, 5_181_600, 2_100_000)), "", "");
            ph(2, "Título", "title", None, None, "", "") + &one(0, 838_200, 1_825_625) + &one(1, 6_172_200, 1_825_625) + &one(2, 838_200, 4_076_963) + &one(3, 6_172_200, 4_076_963)
        }
        "titleOnly" => ph(2, "Título", "title", None, None, center, ""),
        _ => String::new(),
    };
    let footers = if drawing { String::new() } else { footers() };
    let footers = footers.replace("id=\"4\"", "id=\"17\"").replace("id=\"5\"", "id=\"18\"").replace("id=\"6\"", "id=\"19\"");
    format!("{HEADER}<p:sldLayout {NS} type=\"{kind}\" preserve=\"1\">{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>", tree(ooxml::word(name), &(shapes + &footers)))
}

/// A placeholder of the master of a new presentation, inside of something; `bare`, with nothing but what it
/// is, for a layout that takes the rest from its master.
pub(crate) fn holder(kind: &str, bare: bool) -> Option<Elem> {
    let mut t = Tree::read(master(false).as_bytes()).ok()?.root;
    let shapes = t.child_mut("cSld")?.child_mut("spTree")?;
    let of = |f: &Elem| f.child("nvSpPr").and_then(|n| n.child("nvPr")?.child("ph")?.attr("type")).as_deref() == Some(kind);
    shapes.children.retain(|c| matches!(c, Child::E(f) if of(f)));
    if bare {
        for f in shapes.elems_mut() {
            f.child_mut("spPr")?.children.clear();
            let text = f.child_mut("txBody")?;
            for k in ["bodyPr", "lstStyle"] {
                let e = text.child_mut(k)?;
                *e = Elem::new(e.id, &e.name);
            }
        }
    }
    shapes.elems().next()?;
    Some(shapes.clone())
}
/// Its place in a page of that size, in points.
pub(crate) fn scale_to(f: &mut Elem, w: f32, h: f32) {
    let (kx, ky) = (w as f64 * 12_700. / WIDTH as f64, h as f64 * 12_700. / HEIGHT as f64);
    f.walk_mut(&mut |e| {
        for (k, by) in [("x", kx), ("cx", kx), ("y", ky), ("cy", ky)] {
            if let Some(v) = e.attr(k).filter(|_| e.is("off") || e.is("ext")).and_then(|v| v.parse::<f64>().ok()) {
                e.set_attr(k, &((v * by).round() as i64).to_string());
            }
        }
    });
}

/// Speaker notes master, needed to be able to write them.
pub(crate) fn notes_master() -> String {
    let shapes = ph(2, "Imagen de la diapositiva", "sldImg", Some(2), Some((685_800, 1_143_000, 5_486_400, 3_086_100)), "", "").replace("<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"es-ES\"/></a:p></p:txBody>", "")
        + &ph(3, "Notas", "body", Some(3), Some((685_800, 4_400_550, 5_486_400, 3_600_450)), "", "");
    let level = "<a:lvl1pPr marL=\"0\" algn=\"l\" defTabSz=\"914400\"><a:defRPr sz=\"1200\" kern=\"1200\"><a:solidFill><a:schemeClr val=\"tx1\"/></a:solidFill><a:latin typeface=\"+mn-lt\"/></a:defRPr></a:lvl1pPr>";
    crate::in_text_language(format!("{HEADER}<p:notesMaster {NS}>{}<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/><p:notesStyle>{level}</p:notesStyle></p:notesMaster>", tree("", &shapes)))
}
/// Master of the handouts, with nothing written yet.
pub(crate) fn handout_master() -> String {
    format!("{HEADER}<p:handoutMaster {NS}>{}<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/></p:handoutMaster>", tree("", ""))
}
pub(crate) fn notes_theme() -> String {
    theme(ooxml::word("Notas"))
}

/// Empty slide with the placeholders of a layout. `bookmarks`: type and index.
pub(crate) fn slide(bookmarks: &[(String, Option<String>)]) -> String {
    let mut shapes = String::new();
    for (k, (t, idx)) in bookmarks.iter().enumerate() {
        let id = k as u32 + 2;
        let name = match t.as_str() {
            "title" | "ctrTitle" => "Título",
            "subTitle" => "Subtítulo",
            "pic" => "Imagen",
            _ => "Contenido",
        };
        let name = ooxml::word(name);
        let idx = idx.as_ref().map_or(String::new(), |i| format!(" idx=\"{i}\""));
        let kind = if t == "obj" { String::new() } else { format!(" type=\"{t}\"") };
        let body = if matches!(t.as_str(), "pic" | "chart" | "tbl" | "dgm" | "media" | "clipArt") { String::new() } else { "<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang=\"es-ES\"/></a:p></p:txBody>".into() };
        shapes += &format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name} {}\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph{kind}{idx}/></p:nvPr></p:nvSpPr><p:spPr/>{body}</p:sp>", id - 1);
    }
    crate::in_text_language(format!("{HEADER}<p:sld {NS}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>", tree("", &shapes)))
}

/// Package of a new presentation with a title slide.
pub fn fresh() -> Package {
    build(WIDTH, HEIGHT, false)
}

/// A new drawing: one blank A4 landscape page, a master without placeholders and a single
/// blank layout, so that every new page is blank too.
pub fn drawing() -> Package {
    let (w, h) = if ooxml::paper::is_letter() { (10_058_400, 7_772_400) } else { (10_692_000, 7_560_000) };
    build(w, h, true)
}

fn build(width: i64, height: i64, drawing: bool) -> Package {
    // Index in `LAYOUTS` of each layout written.
    let layouts: Vec<usize> = if drawing { vec![BLANK] } else { (0..LAYOUTS.len()).collect() };
    let mut kinds = String::from("<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"jpg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/><Default Extension=\"bmp\" ContentType=\"image/bmp\"/>");
    let ov = |p: &str, t: &str| format!("<Override PartName=\"/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.{t}\"/>");
    kinds += &ov("ppt/presentation.xml", "presentationml.presentation.main+xml");
    kinds += &ov("ppt/slideMasters/slideMaster1.xml", "presentationml.slideMaster+xml");
    for i in 1..=layouts.len() {
        kinds += &ov(&format!("ppt/slideLayouts/slideLayout{i}.xml"), "presentationml.slideLayout+xml");
    }
    kinds += &ov("ppt/slides/slide1.xml", "presentationml.slide+xml");
    kinds += &ov("ppt/notesMasters/notesMaster1.xml", "presentationml.notesMaster+xml");
    kinds += &ov("ppt/theme/theme1.xml", "theme+xml");
    kinds += &ov("ppt/theme/theme2.xml", "theme+xml");
    kinds += &ov("ppt/presProps.xml", "presentationml.presProps+xml");
    kinds += &ov("ppt/viewProps.xml", "presentationml.viewProps+xml");
    kinds += &ov("ppt/tableStyles.xml", "presentationml.tableStyles+xml");
    kinds += "<Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>";
    let kinds = format!("{HEADER}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">{kinds}</Types>");
    let pres = format!(
        "{HEADER}<p:presentation {NS} saveSubsetFonts=\"1\"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id=\"rId3\"/></p:notesMasterIdLst><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId2\"/></p:sldIdLst><p:sldSz cx=\"{width}\" cy=\"{height}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/><p:defaultTextStyle>{}</p:defaultTextStyle></p:presentation>",
        other()
    );
    let pres_rels = rels(&[("rId1", "slideMaster", "slideMasters/slideMaster1.xml"), ("rId2", "slide", "slides/slide1.xml"), ("rId3", "notesMaster", "notesMasters/notesMaster1.xml"), ("rId4", "presProps", "presProps.xml"), ("rId5", "viewProps", "viewProps.xml"), ("rId6", "theme", "theme/theme1.xml"), ("rId7", "tableStyles", "tableStyles.xml")]);
    let mut master_rels: Vec<(String, &str, String)> = (1..=layouts.len()).map(|i| (format!("rId{i}"), "slideLayout", format!("../slideLayouts/slideLayout{i}.xml"))).collect();
    master_rels.push((format!("rId{}", layouts.len() + 1), "theme", "../theme/theme1.xml".into()));
    let master_rels = rels(&master_rels.iter().map(|(a, b, c)| (a.as_str(), *b, c.as_str())).collect::<Vec<_>>());
    let layout_rels = rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]);
    let first_line = if drawing { slide(&[]) } else { slide(&[("ctrTitle".into(), None), ("subTitle".into(), Some("1".into()))]) };
    let app = format!("{HEADER}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>RustyOffice</Application><Slides>1</Slides></Properties>");
    let core = format!("{HEADER}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title></dc:title></cp:coreProperties>");
    let mut v: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), kinds),
        ("_rels/.rels".into(), rels(&[("rId1", "officeDocument", "ppt/presentation.xml"), ("rId2", "extended-properties", "docProps/app.xml")]).replace("</Relationships>", "<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>")),
        ("docProps/app.xml".into(), app),
        ("docProps/core.xml".into(), core),
        ("ppt/presentation.xml".into(), crate::in_text_language(pres)),
        ("ppt/_rels/presentation.xml.rels".into(), pres_rels),
        ("ppt/slideMasters/slideMaster1.xml".into(), crate::in_text_language(master(drawing))),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels".into(), master_rels),
        ("ppt/slides/slide1.xml".into(), first_line),
        ("ppt/slides/_rels/slide1.xml.rels".into(), rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")])),
        ("ppt/notesMasters/notesMaster1.xml".into(), notes_master()),
        ("ppt/notesMasters/_rels/notesMaster1.xml.rels".into(), rels(&[("rId1", "theme", "../theme/theme2.xml")])),
        ("ppt/theme/theme1.xml".into(), theme("RustyOffice")),
        ("ppt/theme/theme2.xml".into(), notes_theme()),
        ("ppt/presProps.xml".into(), format!("{HEADER}<p:presentationPr {NS}/>")),
        ("ppt/viewProps.xml".into(), format!("{HEADER}<p:viewPr {NS}><p:normalViewPr><p:restoredLeft sz=\"15620\"/><p:restoredTop sz=\"94660\"/></p:normalViewPr><p:gridSpacing cx=\"72008\" cy=\"72008\"/></p:viewPr>")),
        ("ppt/tableStyles.xml".into(), format!("{HEADER}<a:tblStyleLst xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" def=\"{{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}}\"/>")),
    ];
    for (i, k) in layouts.iter().enumerate() {
        v.push((format!("ppt/slideLayouts/slideLayout{}.xml", i + 1), crate::in_text_language(layout(*k, drawing))));
        v.push((format!("ppt/slideLayouts/_rels/slideLayout{}.xml.rels", i + 1), layout_rels.clone()));
    }
    let r: Vec<(&str, &str)> = v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    Package::new(&r)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_slide_number_is_at_the_right_edge() {
        let mut e = crate::edit::Editor::blank();
        let f = crate::edit::Footer { number: true, ..Default::default() };
        e.set_footer(&[0], &f, false).unwrap();
        let (_, v) = e.draw(0, &mut render::Fonts::default()).unwrap();
        let n = v.last().unwrap();
        let (b, h) = (n.bbox, n.text.as_ref().unwrap().checkpoints.first().unwrap_or_else(|| panic!("{n:?}")));
        assert_eq!(super::footers().matches("type=\"slidenum\"").count(), 1);
        assert!(h.size == 12. && h.x > b[0] + b[2] * 0.9, "{b:?} {}", h.x);
    }
    /// A box of text has no other place to take its font from: without it LibreOffice puts one of its own.
    #[test]
    fn a_box_has_the_font_of_the_theme() {
        let b = crate::edit::Editor::blank().bytes().unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part("ppt/presentation.xml").unwrap().to_vec()).unwrap();
        let d = &x[x.find("<p:defaultTextStyle>").unwrap()..];
        assert_eq!(d.matches("typeface=\"+mn-lt\"").count(), 9, "{d}");
    }
}
