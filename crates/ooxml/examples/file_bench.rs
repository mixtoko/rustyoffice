//! Creates the test files for the benchmark suite (`tools/banco.sh`).
//! Everything comes from here, deterministically: never the user's documents.
//! Usage: `cargo run --release --example banco_archivos -p ooxml -- CARPETA`
use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;

/// Change it if what is generated changes: the benchmark then regenerates its cache.
const VERSION: &str = "2";

const WORDS: &[&str] = &[
    "casa", "mesa", "informe", "trimestre", "ventas", "proyecto", "equipo", "cliente", "factura", "pedido", "almacén", "revisión",
    "presupuesto", "objetivo", "resultado", "también", "según", "después", "año", "señal", "pequeño", "acción", "comunicación",
    "durante", "entre", "sobre", "para", "con", "los", "las", "del", "que", "una", "por", "como", "más", "este", "esta", "cada",
    "nuevo", "anterior", "siguiente", "importante", "general", "datos", "tabla", "gráfico", "página", "capítulo", "sección",
];

/// Simple pseudo-random generator: the same output on every machine.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn until(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn word(&mut self) -> &'static str {
        WORDS[self.until(WORDS.len() as u64) as usize]
    }
    fn sentence(&mut self, n: usize) -> String {
        let mut s = String::new();
        for i in 0..n {
            if i > 0 {
                s.push(' ');
            }
            s.push_str(self.word());
        }
        s
    }
}

fn zip<S: AsRef<str>>(path: &Path, parts: &[(S, Vec<u8>)]) {
    let f = std::fs::File::create(path).expect("crear archivo");
    let mut z = zip::ZipWriter::new(std::io::BufWriter::new(f));
    let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, b) in parts {
        // Images are stored already compressed, as in Office files.
        let n = n.as_ref();
        let op = if n.ends_with(".jpeg") { op.compression_method(zip::CompressionMethod::Stored) } else { op };
        z.start_file(n, op).expect("parte");
        z.write_all(b).expect("escribir");
    }
    z.finish().expect("cerrar zip");
}

const RELS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn rels(v: &[(&str, &str, &str)]) -> Vec<u8> {
    let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"{PKG}\">");
    for (id, kind, target) in v {
        let _ = write!(s, "<Relationship Id=\"{id}\" Type=\"{RELS}/{kind}\" Target=\"{target}\"/>");
    }
    s.push_str("</Relationships>");
    s.into_bytes()
}

fn kinds(default: &[(&str, &str)], parts: &[(String, &str)]) -> Vec<u8> {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    for (e, t) in default {
        let _ = write!(s, "<Default Extension=\"{e}\" ContentType=\"{t}\"/>");
    }
    for (p, t) in parts {
        let _ = write!(s, "<Override PartName=\"/{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.{t}\"/>");
    }
    s.push_str("</Types>");
    s.into_bytes()
}

/// Excel column from a zero-based index: 0 → A, 26 → AA.
fn column(mut c: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Rows by columns, with a bold header, shared strings, numbers, dates and one formula per row.
fn xlsx(path: &Path, rows: usize, cols: usize) {
    let mut az = Rng(7);
    let mut shared: Vec<String> = (0..cols).map(|c| format!("Columna {}", c + 1)).collect();
    let base = shared.len();
    shared.extend((0..200).map(|_| az.sentence(2)));
    let mut h = String::with_capacity(rows * cols * 40);
    h.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"");
    h.push_str(RELS);
    let _ = write!(h, "\"><dimension ref=\"A1:{}{}\"/><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><cols><col min=\"1\" max=\"{cols}\" width=\"14\" customWidth=\"1\"/></cols><sheetData>", column(cols - 1), rows + 1);
    h.push_str("<row r=\"1\">");
    for c in 0..cols {
        let _ = write!(h, "<c r=\"{}1\" s=\"1\" t=\"s\"><v>{c}</v></c>", column(c));
    }
    h.push_str("</row>");
    for f in 2..rows + 2 {
        let _ = write!(h, "<row r=\"{f}\">");
        for c in 0..cols {
            let r = format!("{}{f}", column(c));
            match c % 5 {
                0 => {
                    let _ = write!(h, "<c r=\"{r}\" t=\"s\"><v>{}</v></c>", base + az.until(200) as usize);
                }
                1 => {
                    let _ = write!(h, "<c r=\"{r}\" s=\"2\"><v>{}</v></c>", 43000 + az.until(2000));
                }
                2 if c + 1 < cols => {
                    let a = column(c + 1);
                    let _ = write!(h, "<c r=\"{r}\" s=\"3\"><f>{a}{f}*2+1</f><v>0</v></c>");
                }
                _ => {
                    let _ = write!(h, "<c r=\"{r}\" s=\"3\"><v>{}.{:02}</v></c>", az.until(100_000), az.until(100));
                }
            }
        }
        h.push_str("</row>");
    }
    h.push_str("</sheetData><pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/></worksheet>");
    let mut ss = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{0}\" uniqueCount=\"{0}\">", shared.len());
    for s in &shared {
        let _ = write!(ss, "<si><t>{s}</t></si>");
    }
    ss.push_str("</sst>");
    let styles = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\"/></numFmts><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"4\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/><xf numFmtId=\"14\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/><xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/></cellXfs></styleSheet>";
    let workbook = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{RELS}\"><sheets><sheet name=\"Datos\" sheetId=\"1\" r:id=\"rId1\"/></sheets><calcPr calcId=\"191029\"/></workbook>");
    let kind = |p: &str, t: &'static str| (p.to_string(), t);
    zip(
        path,
        &[
            ("[Content_Types].xml", kinds(&[], &[kind("xl/workbook.xml", "spreadsheetml.sheet.main+xml"), kind("xl/worksheets/sheet1.xml", "spreadsheetml.worksheet+xml"), kind("xl/sharedStrings.xml", "spreadsheetml.sharedStrings+xml"), kind("xl/styles.xml", "spreadsheetml.styles+xml")])),
            ("_rels/.rels", rels(&[("rId1", "officeDocument", "xl/workbook.xml")])),
            ("xl/workbook.xml", workbook.into_bytes()),
            ("xl/_rels/workbook.xml.rels", rels(&[("rId1", "worksheet", "worksheets/sheet1.xml"), ("rId2", "sharedStrings", "sharedStrings.xml"), ("rId3", "styles", "styles.xml")])),
            ("xl/worksheets/sheet1.xml", h.into_bytes()),
            ("xl/sharedStrings.xml", ss.into_bytes()),
            ("xl/styles.xml", styles.as_bytes().to_vec()),
        ],
    );
}

fn csv(path: &Path, rows: usize, cols: usize) {
    let mut az = Rng(11);
    let mut s = String::with_capacity(rows * cols * 10);
    s.push_str(&(1..=cols).map(|c| format!("Columna {c}")).collect::<Vec<_>>().join(","));
    s.push('\n');
    for _ in 0..rows {
        for c in 0..cols {
            if c > 0 {
                s.push(',');
            }
            match c % 3 {
                0 => s.push_str(&az.sentence(2)),
                1 => {
                    let _ = write!(s, "{}", az.until(1_000_000));
                }
                _ => {
                    let _ = write!(s, "{}.{:02}", az.until(10_000), az.until(100));
                }
            }
        }
        s.push('\n');
    }
    std::fs::write(path, s).expect("csv");
}

/// Paragraphs of running text with headings every few paragraphs and the odd word in bold.
fn docx(path: &Path, paragraphs: usize) {
    let mut az = Rng(3);
    let mut d = String::with_capacity(paragraphs * 800);
    let _ = write!(d, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"{RELS}\"><w:body>");
    for i in 0..paragraphs {
        if i % 12 == 0 {
            let _ = write!(d, "<w:p><w:pPr><w:pStyle w:val=\"Ttulo1\"/></w:pPr><w:r><w:t>Capítulo {}: {}</w:t></w:r></w:p>", i / 12 + 1, az.sentence(3));
        }
        let _ = write!(d, "<w:p><w:pPr><w:jc w:val=\"both\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{} </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space=\"preserve\">{} </w:t></w:r><w:r><w:t>{}.</w:t></w:r></w:p>", az.sentence(40), az.sentence(2), az.sentence(50));
    }
    d.push_str("<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1701\" w:bottom=\"1417\" w:left=\"1701\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");
    let styles = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"Ttulo1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Cambria\" w:hAnsi=\"Cambria\"/><w:b/><w:color w:val=\"2F5496\"/><w:sz w:val=\"32\"/></w:rPr></w:style></w:styles>";
    let kind = |p: &str, t: &'static str| (p.to_string(), t);
    zip(
        path,
        &[
            ("[Content_Types].xml", kinds(&[], &[kind("word/document.xml", "wordprocessingml.document.main+xml"), kind("word/styles.xml", "wordprocessingml.styles+xml")])),
            ("_rels/.rels", rels(&[("rId1", "officeDocument", "word/document.xml")])),
            ("word/document.xml", d.into_bytes()),
            ("word/_rels/document.xml.rels", rels(&[("rId1", "styles", "styles.xml")])),
            ("word/styles.xml", styles.as_bytes().to_vec()),
        ],
    );
}

/// Synthetic photo: gradients and noise, so the JPEG weighs as much as a real photo.
fn snapshot(seed: u64, w: u32, h: u32) -> Vec<u8> {
    let mut az = Rng(seed);
    let (r0, g0, b0) = (az.until(200) as f32, az.until(200) as f32, az.until(200) as f32);
    let im = image::RgbImage::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
        let noise = (az.until(40)) as f32;
        let wave = ((u * 12. + v * 7.).sin() * 30.) + noise;
        image::Rgb([(r0 + u * 55. + wave).min(255.) as u8, (g0 + v * 55. + wave).min(255.) as u8, (b0 + (1. - u) * 55.).min(255.) as u8])
    });
    let mut o = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut o, 85).encode_image(&im).expect("jpeg");
    o
}

/// Slides with a title, bullets and, if `photos`, one image each.
fn pptx(path: &Path, n: usize, photos: bool) {
    let mut az = Rng(5);
    let mut parts: Vec<(String, Vec<u8>)> = vec![];
    let mut content_types: Vec<(String, &str)> = vec![("ppt/presentation.xml".into(), "presentationml.presentation.main+xml")];
    let mut list = String::new();
    let mut rp: Vec<(String, String, String)> = vec![];
    for i in 1..=n {
        let _ = write!(list, "<p:sldId id=\"{}\" r:id=\"rId{i}\"/>", 255 + i);
        rp.push((format!("rId{i}"), "slide".into(), format!("slides/slide{i}.xml")));
        content_types.push((format!("ppt/slides/slide{i}.xml"), "presentationml.slide+xml"));
        let mut bullets = String::new();
        for _ in 0..4 {
            let _ = write!(bullets, "<a:p><a:pPr marL=\"285750\" indent=\"-285750\"><a:buChar char=\"•\"/></a:pPr><a:r><a:rPr lang=\"es-ES\" sz=\"2000\"/><a:t>{}</a:t></a:r></a:p>", az.sentence(6));
        }
        let text_width = if photos { 5_000_000 } else { 10_800_000 };
        let mut s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{RELS}\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>");
        let _ = write!(s, "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Título\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"700000\" y=\"400000\"/><a:ext cx=\"10800000\" cy=\"1100000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang=\"es-ES\" sz=\"4000\" b=\"1\"><a:solidFill><a:srgbClr val=\"1F3864\"/></a:solidFill></a:rPr><a:t>Diapositiva {i}: {}</a:t></a:r></a:p></p:txBody></p:sp>", az.sentence(3));
        let _ = write!(s, "<p:sp><p:nvSpPr><p:cNvPr id=\"3\" name=\"Texto\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"700000\" y=\"1700000\"/><a:ext cx=\"{text_width}\" cy=\"4500000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>{bullets}</p:txBody></p:sp>");
        let _ = write!(s, "<p:sp><p:nvSpPr><p:cNvPr id=\"4\" name=\"Forma\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"700000\" y=\"6300000\"/><a:ext cx=\"10800000\" cy=\"150000\"/></a:xfrm><a:prstGeom prst=\"roundRect\"><a:avLst/></a:prstGeom><a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"4472C4\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"ED7D31\"/></a:gs></a:gsLst><a:lin ang=\"0\"/></a:gradFill><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"2F528F\"/></a:solidFill></a:ln></p:spPr></p:sp>");
        let mut rels_d: Vec<(String, String, String)> = vec![];
        if photos {
            let _ = write!(s, "<p:pic><p:nvPicPr><p:cNvPr id=\"5\" name=\"Imagen\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rIdF\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x=\"6000000\" y=\"1700000\"/><a:ext cx=\"5500000\" cy=\"3093750\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>");
            rels_d.push(("rIdF".into(), "image".into(), format!("../media/image{i}.jpeg")));
            parts.push((format!("ppt/media/image{i}.jpeg"), snapshot(i as u64, 1280, 720)));
        }
        s.push_str("</p:spTree></p:cSld></p:sld>");
        parts.push((format!("ppt/slides/slide{i}.xml"), s.into_bytes()));
        let r: Vec<(&str, &str, &str)> = rels_d.iter().map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str())).collect();
        parts.push((format!("ppt/slides/_rels/slide{i}.xml.rels"), rels(&r)));
    }
    let pres = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{RELS}\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:sldIdLst>{list}</p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>");
    let r: Vec<(&str, &str, &str)> = rp.iter().map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str())).collect();
    let mut all: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), kinds(&[("jpeg", "image/jpeg")], &content_types)),
        ("_rels/.rels".into(), rels(&[("rId1", "officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml".into(), pres.into_bytes()),
        ("ppt/_rels/presentation.xml.rels".into(), rels(&r)),
    ];
    all.extend(parts);
    zip(path, &all);
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "target/banco".into());
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).expect("carpeta");
    let mark = dir.join("version");
    if std::fs::read_to_string(&mark).is_ok_and(|v| v.trim() == VERSION) {
        return;
    }
    let p = |n: &str| dir.join(n);
    xlsx(&p("pequeno.xlsx"), 30, 6);
    xlsx(&p("grande.xlsx"), 100_000, 10);
    csv(&p("pequeno.csv"), 30, 6);
    csv(&p("grande.csv"), 100_000, 10);
    docx(&p("pequeno.docx"), 6);
    docx(&p("grande.docx"), 1700);
    pptx(&p("pequeno.pptx"), 3, false);
    pptx(&p("grande.pptx"), 50, true);
    std::fs::write(mark, VERSION).expect("marca");
}
