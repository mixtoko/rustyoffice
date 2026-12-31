//! What a DOCX has and OpenDocument has not: it is kept in it (`word_kept`), and this says that
//! others do not see it.
use super::dom::E;
use super::model::Doc;
use std::collections::{HashMap, HashSet};

const LOST: [&str; 25] = [
    "Los efectos de las letras (brillo, sombra de color, reflejo, contorno y degradado) se guardan en ODT, pero otros programas no los enseñan.",
    "Las animaciones de las letras se guardan en ODT, pero otros programas las enseñan como un parpadeo.",
    "El texto ajustado a un ancho se guarda en ODT, pero otros programas lo enseñan con su ancho normal.",
    "Los bordes y las tabulaciones de barra se guardan en ODT, pero otros programas no los enseñan.",
    "Las sangrías que cambian de lado en las páginas pares se guardan en ODT, pero otros programas las enseñan como las de las impares.",
    "Las diagonales de las celdas se guardan en ODT, pero otros programas no las enseñan.",
    "Las filas ocultas de las tablas se guardan en ODT, pero otros programas las enseñan.",
    "La bandeja del papel se guarda en ODT, pero otros programas no la usan.",
    "Los bordes triples y ondulados se guardan en ODT, pero otros programas los enseñan como continuos o dobles.",
    "La numeración que pasa a cifras los niveles de encima se guarda en ODT, pero otros programas enseñan cada nivel a su manera.",
    "La numeración con un formato que ODT no tiene se guarda, pero otros programas la enseñan con cifras.",
    "Los estilos de tabla se guardan en ODT como el formato de cada celda.",
    "Las imágenes y los cuadros de texto ocultos se guardan así en ODT, pero LibreOffice los enseña.",
    "Los controles de contenido que tienen una imagen, o filas o celdas de una tabla, se guardan en ODT como lo que tienen dentro.",
    "Los controles ActiveX se guardan en ODT como una imagen: allí ya no se pueden usar.",
    "Los vídeos de internet se guardan en ODT como su imagen, sin el vídeo.",
    "Los documentos que un documento maestro de Word tiene en otros archivos no se guardan en ODT.",
    "Los marcos de las ecuaciones se guardan en ODT, pero LibreOffice no los enseña.",
    "Los tachados y los marcos incompletos de las ecuaciones se guardan en ODT como un marco entero.",
    "La alineación de las columnas de las matrices no se guarda en ODT.",
    "Las macros, los textos de la barra de estado y otras opciones de los campos de formulario antiguos no se guardan en ODT.",
    "Las etiquetas XML y las etiquetas inteligentes puestas en el texto no se guardan en ODT, solo lo que tienen dentro.",
    "El texto movido con el control de cambios se guarda en ODT como eliminado de un sitio e insertado en otro.",
    "Las reacciones a los comentarios no se guardan en ODT.",
    "La tinta se guarda en ODT como una imagen: allí ya no se puede cambiar.",
];
/// Where the text of a page goes, and borders that are not in all of its pages.
pub(super) const UPRIGHT: &str = "La alineación vertical de la página se guarda en ODT, pero otros programas ponen el texto arriba.";
pub(super) const SOME_PAGES: &str = "Los bordes que solo están en la primera página de una sección, o en todas menos ella, se guardan en ODT, pero otros programas los enseñan en todas.";
pub(super) const OVER: &str = "Los encabezados y pies que van sobre el texto se guardan en ODT, pero otros programas apartan el texto.";
pub(super) const OTHER_HEADS: &str = "Los encabezados y pies de una sección que empieza a mitad de página se guardan en ODT, pero otros programas enseñan los de la sección anterior.";
/// What is said of an RTF, that has no place for what an ODT keeps.
const PAGE_IN_RTF: [(&str, &str); 2] = [
    (UPRIGHT, "La alineación vertical de la página no se guarda en RTF."),
    (SOME_PAGES, "Los bordes que solo están en la primera página de una sección, o en todas menos ella, se guardan en RTF en todas."),
];
const IN_RTF: [(usize, &str); 11] = [
    (EFFECTS, "Los efectos de las letras (brillo, sombra de color, reflejo, contorno y degradado) no se guardan en RTF."),
    (ANIMATED, "Las animaciones de las letras no se guardan en RTF."),
    (FITTED, "El texto ajustado a un ancho se guarda en RTF con su ancho normal."),
    (BAR, "Los bordes y las tabulaciones de barra no se guardan en RTF."),
    (MIRRORED, "Las sangrías que cambian de lado en las páginas pares se guardan en RTF como las de las impares."),
    (DIAGONAL, "Las diagonales de las celdas no se guardan en RTF."),
    (HIDDEN, "Las filas ocultas de las tablas se ven en RTF."),
    (TRAY, "La bandeja del papel no se guarda en RTF."),
    (NUMBERS, "La numeración con un formato que RTF no tiene se guarda con cifras."),
    (UNSEEN, "Las imágenes y los cuadros de texto ocultos se ven en RTF."),
    (BOXED, "Los marcos de las ecuaciones se guardan en RTF, pero LibreOffice no los enseña."),
];
/// What is said of an RTF instead of something that is said of an ODT. It has words for the borders that an ODT has not,
/// for the numbering all in figures and for the headers of each section.
pub(super) fn in_rtf(said: &str) -> Option<String> {
    if said == LOST[BORDERS] || said == LOST[LEGAL] || said == OTHER_HEADS || said == OVER {
        return None;
    }
    let own = IN_RTF.iter().find(|x| LOST[x.0] == said).map(|x| x.1).or_else(|| PAGE_IN_RTF.iter().find(|x| x.0 == said).map(|x| x.1));
    Some(own.or((said == super::separators::KEPT).then_some(super::separators::LOST)).map_or_else(|| said.replace("ODT", "RTF"), String::from))
}
const EFFECTS: usize = 0;
const ANIMATED: usize = 1;
const FITTED: usize = 2;
const BAR: usize = 3;
const MIRRORED: usize = 4;
const DIAGONAL: usize = 5;
const HIDDEN: usize = 6;
const TRAY: usize = 7;
const BORDERS: usize = 8;
const LEGAL: usize = 9;
const NUMBERS: usize = 10;
const TABLES: usize = 11;
const UNSEEN: usize = 12;
const HELD: usize = 13;
const ACTIVE: usize = 14;
const VIDEO: usize = 15;
const CHAPTERS: usize = 16;
const BOXED: usize = 17;
const CROSSED: usize = 18;
const COLUMNS: usize = 19;
const OLD_FORMS: usize = 20;
const TAGGED: usize = 21;
const MOVED: usize = 22;
const REACTIONS: usize = 23;
const INK: usize = 24;

#[derive(Default)]
pub(super) struct Unsaid {
    lost: u32,
    /// The styles and the lists that the text uses, and what is lost with each one.
    used: [HashSet<String>; 2],
    of: [HashMap<String, u32>; 2],
}

fn on(x: &E) -> bool {
    !matches!(x.attr("w:val"), Some("0" | "false" | "off" | "none" | "nil"))
}
/// What is lost with an element alone; `within` is the one it is in.
fn of(x: &E, within: &str) -> Option<usize> {
    let val = x.attr("w:val");
    let something = |x: &E| x.elems().any(|f| !f.n.ends_with(":noFill"));
    Some(match x.n.strip_prefix("w:") {
        None => match x.n.as_str() {
            "w14:glow" | "w14:shadow" | "w14:reflection" | "w14:props3d" | "w14:scene3d" => EFFECTS,
            "w14:textOutline" if something(x) => EFFECTS,
            "w14:textFill" if x.child("w14:gradFill").is_some() => EFFECTS,
            "wp:anchor" if veiled(x) => UNSEEN,
            "wp15:webVideoPr" => VIDEO,
            "w14:contentPart" => INK,
            "m:borderBox" => match x.child("m:borderBoxPr") {
                Some(p) if p.elems().any(|k| (k.n.starts_with("m:hide") || k.n.starts_with("m:strike")) && !matches!(k.attr("m:val"), Some("0" | "false" | "off"))) => CROSSED,
                _ => BOXED,
            },
            "m:mcJc" if x.attr("m:val").is_some_and(|v| v != "center") => COLUMNS,
            _ => return None,
        },
        Some(n) => match n {
            "effect" if on(x) => ANIMATED,
            "fitText" => FITTED,
            "bar" if within == "w:pBdr" && on(x) => BAR,
            "tab" if within == "w:tabs" && val == Some("bar") => BAR,
            "mirrorIndents" if on(x) => MIRRORED,
            "tl2br" | "tr2bl" if on(x) => DIAGONAL,
            "hidden" if within == "w:trPr" && on(x) => HIDDEN,
            "picture" if within == "w:sdtPr" => HELD,
            // Only a table and a row have them loose.
            "tr" | "tc" if within == "w:sdtContent" => HELD,
            "control" if within == "w:object" || within == "w:pict" => ACTIVE,
            "subDoc" => CHAPTERS,
            "entryMacro" | "exitMacro" | "statusText" if within == "w:ffData" && val != Some("") => OLD_FORMS,
            "calcOnExit" if within == "w:ffData" && on(x) => OLD_FORMS,
            "enabled" if within == "w:ffData" && !on(x) => OLD_FORMS,
            "customXml" | "smartTag" => TAGGED,
            "moveFrom" | "moveTo" => MOVED,
            // Word says always the usual one of the printer: only another for the first page counts.
            "paperSrc" if x.attr("w:first") != x.attr("w:other") => TRAY,
            "pgNumType" if x.attr("w:fmt").is_some_and(in_figures) => NUMBERS,
            "numFmt" if within == "w:lvl" && val.is_some_and(in_figures) => NUMBERS,
            "top" | "bottom" | "left" | "right" | "start" | "end" | "insideH" | "insideV" | "between" | "bdr" if val.is_some_and(uneven) => BORDERS,
            _ => return None,
        },
    })
}
/// A hidden picture or box of text: what LibreOffice has as a frame, and not as a shape.
fn veiled(x: &E) -> bool {
    let mut frame = false;
    if x.child("wp:docPr").is_some_and(|d| matches!(d.attr("hidden"), Some("1" | "true"))) {
        each(x, &mut |y, _| frame |= matches!(y.n.as_str(), "pic:pic" | "wps:txbx" | "c:chart"));
    }
    frame
}
/// Whether ODF has no such format for numbers, that are written in figures.
pub(super) fn in_figures(format: &str) -> bool {
    matches!(format, "numberInDash" | "hex") || super::looks::odf_number(format).is_none()
}
fn uneven(v: &str) -> bool {
    matches!(v, "triple" | "wave" | "doubleWave")
}
/// Everything inside an element, without going deeper into the stack.
fn each<'e>(e: &'e E, f: &mut dyn FnMut(&'e E, &'e str)) {
    let mut left = vec![(e, "")];
    while let Some((x, within)) = left.pop() {
        f(x, within);
        // What was there before a tracked change of format is not lost: it is not there.
        if !x.n.ends_with("Change") {
            left.extend(x.elems().map(|y| (y, x.n.as_str())));
        }
    }
}
fn all(e: &E) -> u32 {
    let mut v = 0;
    each(e, &mut |x, within| v |= of(x, within).map_or(0, |i| 1 << i));
    v
}

impl Unsaid {
    /// The text of the document, of a header or of the notes.
    pub(super) fn look(&mut self, e: &E) {
        each(e, &mut |x, within| {
            self.lost |= of(x, within).map_or(0, |i| 1 << i);
            let which = match x.n.as_str() {
                "w:pStyle" | "w:rStyle" | "w:tblStyle" => 0,
                "w:numId" => 1,
                _ => return,
            };
            if let Some(v) = x.attr("w:val").filter(|v| !self.used[which].contains(*v)) {
                self.used[which].insert(v.to_string());
            }
        });
    }
    /// `commentsExtensible.xml`.
    pub(super) fn reactions(&mut self, e: &E) {
        each(e, &mut |x, _| self.lost |= if x.n.rsplit(':').next() == Some("reactionInfo") { 1 << REACTIONS } else { 0 });
    }
    pub(super) fn styles(&mut self, e: &E) {
        for s in e.children("w:style") {
            let Some(id) = s.attr("w:styleId") else { continue };
            // One that dresses the first row, or one of every two.
            let lost = all(s) | if s.child("w:tblStylePr").is_some() { 1 << TABLES } else { 0 };
            // One that every paragraph has counts always.
            if matches!(s.attr("w:default"), Some("1" | "true" | "on")) {
                self.lost |= lost;
            } else if lost != 0 {
                self.of[0].insert(id.to_string(), lost);
            }
        }
    }
    pub(super) fn numbering(&mut self, e: &E) {
        let level = |l: &E| l.attr("w:ilvl").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let mut lists: HashMap<&str, u32> = HashMap::new();
        for a in e.children("w:abstractNum") {
            // The levels above one that is all in figures, if they are not.
            let figures = |l: &E| matches!(l.child("w:numFmt").and_then(|f| f.attr("w:val")), None | Some("decimal"));
            let legal = |l: &E| l.child("w:isLgl").is_some_and(on) && a.children("w:lvl").any(|o| level(o) < level(l) && !figures(o));
            let lost = all(a) | if a.children("w:lvl").take(9).any(legal) { 1 << LEGAL } else { 0 };
            if let Some(id) = a.attr("w:abstractNumId").filter(|_| lost != 0) {
                lists.insert(id, lost);
            }
        }
        for n in e.children("w:num") {
            let own = all(n) | n.child("w:abstractNumId").and_then(|a| lists.get(a.attr("w:val")?)).copied().unwrap_or(0);
            if let Some(id) = n.attr("w:numId").filter(|_| own != 0) {
                self.of[1].insert(id.to_string(), own);
            }
        }
    }
    pub(super) fn say(&self, d: &mut Doc) {
        let used = self.of.iter().zip(&self.used).flat_map(|(of, used)| of.iter().filter(|x| used.contains(x.0))).fold(self.lost, |a, x| a | x.1);
        LOST.iter().enumerate().filter(|(i, _)| used >> i & 1 == 1).for_each(|(_, t)| d.warn(t));
    }
}
/// Whether the glossary of a document has something that somebody saved in it: Word keeps there too the hints of the
/// content controls.
pub(super) fn building_blocks(glossary: &E) -> bool {
    let hint = |p: &E| p.path(&["w:docPartPr", "w:types"]).is_some_and(|t| t.children("w:type").any(|t| t.attr("w:val") == Some("bbPlcHdr")));
    glossary.child("w:docParts").is_some_and(|v| v.children("w:docPart").any(|p| !hint(p)))
}
