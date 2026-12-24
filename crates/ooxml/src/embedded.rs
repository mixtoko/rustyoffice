//! Documents inside others: a sheet in a text, a drawing in a presentation. What one is comes
//! from its content, never from the name or the program the file says it is of.
use crate::tree::{escape, Elem};
use crate::xml::Node;
use crate::{Package, Relationships};
use std::collections::HashSet;

/// The biggest one that is read or put.
pub const MAX_BYTES: usize = 64 << 20;
/// More than these in one document are left as pictures.
pub const MAX_OBJECTS: usize = 1000;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Sheet,
    Slides,
    Drawing,
}
/// How a document that can be inside another is named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub kind: Kind,
    pub ext: &'static str,
    pub content: &'static str,
    /// The program, as OLE calls it.
    pub prog: &'static str,
}
const fn f(kind: Kind, ext: &'static str, content: &'static str, prog: &'static str) -> Format {
    Format { kind, ext, content, prog }
}
/// The first of each kind in OOXML and in ODF is the usual one.
pub const FORMATS: &[Format] = &[
    f(Kind::Text, "docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", "Word.Document.12"),
    f(Kind::Sheet, "xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "Excel.Sheet.12"),
    f(Kind::Slides, "pptx", "application/vnd.openxmlformats-officedocument.presentationml.presentation", "PowerPoint.Show.12"),
    f(Kind::Text, "docm", "application/vnd.ms-word.document.macroEnabled.12", "Word.DocumentMacroEnabled.12"),
    f(Kind::Sheet, "xlsm", "application/vnd.ms-excel.sheet.macroEnabled.12", "Excel.SheetMacroEnabled.12"),
    f(Kind::Slides, "pptm", "application/vnd.ms-powerpoint.presentation.macroEnabled.12", "PowerPoint.ShowMacroEnabled.12"),
    f(Kind::Text, "odt", "application/vnd.oasis.opendocument.text", "Word.OpenDocumentText.12"),
    f(Kind::Sheet, "ods", "application/vnd.oasis.opendocument.spreadsheet", "Excel.OpenDocumentSpreadsheet.12"),
    f(Kind::Slides, "odp", "application/vnd.oasis.opendocument.presentation", "PowerPoint.OpenDocumentPresentation.12"),
    f(Kind::Drawing, "odg", "application/vnd.oasis.opendocument.graphics", "opendocument.DrawDocument.1"),
];
pub fn by_ext(ext: &str) -> Option<Format> {
    FORMATS.iter().copied().find(|f| f.ext == ext)
}
impl Format {
    pub fn is_odf(&self) -> bool {
        self.ext.starts_with("od")
    }
}

/// What a document of ours is, by its content. A compound file (OLE) is not looked at here.
pub fn format(b: &[u8]) -> Option<Format> {
    if !b.starts_with(b"PK") || b.len() > MAX_BYTES {
        return None;
    }
    let mut q = Package::from_bytes(b.to_vec()).ok()?;
    if let Ok(m) = q.head("mimetype", 100) {
        let m = String::from_utf8_lossy(&m);
        let m = m.trim().trim_end_matches("-template");
        return FORMATS.iter().copied().find(|f| f.content == m);
    }
    let part = q.primary().ok()?;
    let types = q.xml("[Content_Types].xml").ok()?;
    let path = |n: &Node, k: &str| n.attr(k).map(|p| p.trim_start_matches('/').to_lowercase());
    let own = types.all_items("Override").find(|o| path(o, "PartName").as_deref() == Some(&part.to_lowercase())).and_then(|o| o.attr("ContentType"))?.to_lowercase();
    let kind = [("wordprocessingml", Kind::Text), ("ms-word", Kind::Text), ("spreadsheetml", Kind::Sheet), ("ms-excel", Kind::Sheet), ("presentationml", Kind::Slides), ("ms-powerpoint", Kind::Slides)].into_iter().find(|(k, _)| own.contains(k))?.1;
    let macros = own.contains("macroenabled");
    FORMATS.iter().copied().find(|f| f.kind == kind && !f.is_odf() && f.ext.ends_with('m') == macros)
}

/// What a document says of an object it has inside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// The program it is of, as the file says.
    pub prog: String,
    /// Part with its content. `None` if it is a link to a file.
    pub part: Option<String>,
    /// The file it is a link to.
    pub link: Option<String>,
}
/// From its element: `o:OLEObject`, `w:objectEmbed`, `p:oleObj` or `oleObject`.
pub fn said(e: &Elem, rels: &Relationships) -> Option<Said> {
    let prog = ["ProgID", "progId"].iter().find_map(|k| e.attr(k)).unwrap_or_default();
    // Its own `id` may be other than that of the relationship.
    let rel = e.list().into_iter().filter(|(k, _)| k.ends_with(":id")).find_map(|(_, v)| rels.get(v))?;
    let (part, link) = if rel.external { (None, Some(rel.target.clone())) } else { (Some(rel.target.clone()), None) };
    Some(Said { prog, part, link })
}
/// Whether an element is the one that says what the object is.
pub fn is_reference(e: &Elem) -> bool {
    matches!(e.local(), "OLEObject" | "objectEmbed" | "objectLink" | "oleObj" | "oleObject")
}

/// The kind of relationship a content needs.
pub fn relationship(b: &[u8]) -> &'static str {
    if b.starts_with(b"PK") { "package" } else { "oleObject" }
}

/// `w:dxaOrig` and `w:dyaOrig`, in twips, of an object that is `w` by `h` points at its own size.
/// LibreOffice shows that much of a sheet, in columns and rows of the usual size and rounded to the
/// nearest one, so it hid the last ones: as many as are needed.
pub fn own_size(prog: &str, (w, h): (f32, f32)) -> (i64, i64) {
    let sheet = FORMATS.iter().any(|f| f.prog == prog && f.kind == Kind::Sheet);
    let up = |v: f32, cell: f32| if sheet { (v / cell - 0.02).ceil().max(1.) * cell } else { v };
    ((up(w, 64.) * 20.).round() as i64, (up(h, 12.8) * 20.).round() as i64)
}
/// An object as Word writes it, in points: how big it is seen, and how big it is. `n` is a number
/// no other has.
pub fn word_object(n: u32, prog: &str, picture: &str, data: &str, (w, h): (f32, f32), whole: (f32, f32)) -> String {
    let (dx, dy) = own_size(prog, whole);
    let shape = format!("_x0000_i{}", 1024 + n);
    format!(
        "<w:object w:dxaOrig=\"{dx}\" w:dyaOrig=\"{dy}\"><v:shapetype xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"_x0000_t75\" coordsize=\"21600,21600\" o:spt=\"75\" o:preferrelative=\"t\" path=\"m@4@5l@4@11@9@11@9@5xe\" filled=\"f\" stroked=\"f\"><v:stroke joinstyle=\"miter\"/><v:formulas><v:f eqn=\"if lineDrawn pixelLineWidth 0\"/><v:f eqn=\"sum @0 1 0\"/><v:f eqn=\"sum 0 0 @1\"/><v:f eqn=\"prod @2 1 2\"/><v:f eqn=\"prod @3 21600 pixelWidth\"/><v:f eqn=\"prod @3 21600 pixelHeight\"/><v:f eqn=\"sum @0 0 1\"/><v:f eqn=\"prod @6 1 2\"/><v:f eqn=\"prod @7 21600 pixelWidth\"/><v:f eqn=\"sum @8 21600 0\"/><v:f eqn=\"prod @7 21600 pixelHeight\"/><v:f eqn=\"sum @10 21600 0\"/></v:formulas><v:path o:extrusionok=\"f\" gradientshapeok=\"t\" o:connecttype=\"rect\"/><o:lock v:ext=\"edit\" aspectratio=\"t\"/></v:shapetype><v:shape xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" id=\"{shape}\" type=\"#_x0000_t75\" style=\"width:{w:.2}pt;height:{h:.2}pt\" o:ole=\"\"><v:imagedata xmlns:r=\"{REL}\" r:id=\"{}\" o:title=\"\"/></v:shape><o:OLEObject xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:r=\"{REL}\" Type=\"Embed\" ProgID=\"{}\" ShapeID=\"{shape}\" DrawAspect=\"Content\" ObjectID=\"_{}\" r:id=\"{}\"/></w:object>",
        escape(picture),
        escape(prog),
        1_400_000_000 + n,
        escape(data)
    )
}

/// The relationships that a tree names, whatever the attribute.
pub fn used_relationships(root: &Elem, used: &mut HashSet<String>) {
    root.walk(&mut |e| used.extend(e.list().into_iter().filter(|(k, _)| k.contains(':') && !k.starts_with("xmlns")).map(|(_, v)| v.to_string())));
}

/// A name to show or to offer for a file, from one that comes in a document: only its last part,
/// without what a system does not take in a name.
pub fn clean_name(s: &str) -> String {
    let last = s.rsplit(['/', '\\']).next().unwrap_or("");
    let s: String = last.chars().filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(120).collect();
    // Systems count the length of a name in bytes, and there is something to put before and after.
    let end = s.char_indices().map(|(i, c)| i + c.len_utf8()).take_while(|e| *e <= 180).last().unwrap_or(0);
    s[..end].trim_matches(['.', ' ']).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::Tree;

    #[test]
    fn what_it_is_comes_from_the_content() {
        let make = |part: &str, content: &str| {
            Package::new(&[
                ("[Content_Types].xml", &format!("<Types xmlns=\"t\"><Override PartName=\"/{part}\" ContentType=\"{content}\"/></Types>")),
                ("_rels/.rels", &format!("<Relationships xmlns=\"r\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"{part}\"/></Relationships>")),
                (part, "<x/>"),
            ])
            .write()
            .unwrap()
        };
        for (c, ext) in [("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml", "xlsx"), ("application/vnd.ms-excel.sheet.macroEnabled.main+xml", "xlsm"), ("application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml", "docx"), ("application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml", "pptm")] {
            assert_eq!(format(&make("x/y.xml", c)).map(|f| f.ext), Some(ext), "{c}");
        }
        let odf = |m: &str| Package::new(&[("mimetype", m)]).write().unwrap();
        assert_eq!(format(&odf("application/vnd.oasis.opendocument.spreadsheet")).unwrap().ext, "ods");
        assert_eq!(format(&odf("application/vnd.oasis.opendocument.graphics-template")).unwrap().kind, Kind::Drawing);
        assert_eq!(format(&odf("application/x-other")), None);
        assert_eq!(format(b"PK not a zip"), None);
        assert_eq!(format(b""), None);
    }
    #[test]
    fn names_from_a_document_are_only_names() {
        assert_eq!(clean_name("C:\\Users\\a\\..\\factura.exe"), "factura.exe");
        assert_eq!(clean_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_name("a\u{202e}fdp.exe\n"), "afdp.exe");
        assert_eq!(clean_name(".."), "");
        assert!(clean_name(&"x".repeat(5000)).len() == 120);
        assert_eq!(clean_name(&"日".repeat(200)).len(), 180);
    }
    #[test]
    fn the_reference_of_word() {
        let x = word_object(3, "Excel.Sheet.12", "rId1", "rId2", (100., 50.), (130., 50.)).replace("<w:object", "<w:object xmlns:w=\"w\"");
        let t = Tree::read(x.as_bytes()).unwrap();
        let mut rels = Relationships::new();
        rels.insert("rId2".into(), crate::Relationship { kind: "package".into(), target: "word/embeddings/a.xlsx".into(), external: false });
        let mut all = vec![];
        t.root.walk(&mut |e| if is_reference(e) { all.extend(said(e, &rels)) });
        assert_eq!(all, [Said { prog: "Excel.Sheet.12".into(), part: Some("word/embeddings/a.xlsx".into()), link: None }]);
        assert_eq!((t.root.attr("dxaOrig").unwrap(), t.root.attr("dyaOrig").unwrap()), ("3840".into(), "1024".into()));
        assert_eq!((own_size("Excel.Sheet.12", (128., 25.6)), own_size("Word.Document.12", (130., 50.))), ((2560, 512), (2600, 1000)));
        let mut used = HashSet::new();
        used_relationships(&t.root, &mut used);
        assert!(used.contains("rId1") && used.contains("rId2"));
    }
}
