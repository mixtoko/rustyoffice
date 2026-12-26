//! What a DOCX has and OpenDocument, or this program when writing it, has not: it goes without it,
//! and this says so.
use super::dom::E;
use super::model::Doc;
use std::collections::{HashMap, HashSet};

const LOST: [&str; 15] = [
    "Los efectos de las letras (brillo, sombra de color, reflejo, contorno y degradado) no se guardan en ODT.",
    "Las animaciones de las letras no se guardan en ODT.",
    "El texto ajustado a un ancho se guarda en ODT con su ancho normal.",
    "Los bordes y las tabulaciones de barra no se guardan en ODT.",
    "Las sangrías que cambian de lado en las páginas pares se guardan en ODT como las de las impares.",
    "La alineación vertical de las letras en la línea no se guarda en ODT.",
    "Las diagonales de las celdas no se guardan en ODT.",
    "Las filas ocultas de las tablas se ven en ODT.",
    "La bandeja del papel no se guarda en ODT.",
    "La dirección del texto de la sección no se guarda en ODT.",
    "Los bordes de raya y punto, triples, ondulados y con relieve se guardan en ODT como continuos, dobles o de rayas.",
    "La numeración que pasa a cifras los niveles de encima se guarda en ODT con cada nivel a su manera.",
    "La numeración con un formato que ODT no tiene se guarda con cifras.",
    "Las viñetas con imagen se guardan en ODT con un punto.",
    "El nombre del archivo con su ruta se guarda en ODT sin ella.",
];
const EFFECTS: usize = 0;
const ANIMATED: usize = 1;
const FITTED: usize = 2;
const BAR: usize = 3;
const MIRRORED: usize = 4;
const ALIGNED: usize = 5;
const DIAGONAL: usize = 6;
const HIDDEN: usize = 7;
const TRAY: usize = 8;
const DIRECTION: usize = 9;
const BORDERS: usize = 10;
const LEGAL: usize = 11;
const NUMBERS: usize = 12;
const PICTURE: usize = 13;
const PATH: usize = 14;

#[derive(Default)]
pub(super) struct Unsaid {
    lost: u16,
    /// The styles and the lists that the text uses, and what is lost with each one.
    used: [HashSet<String>; 2],
    of: [HashMap<String, u16>; 2],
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
            _ => return None,
        },
        Some(n) => match n {
            "effect" if on(x) => ANIMATED,
            "fitText" => FITTED,
            "bar" if within == "w:pBdr" && on(x) => BAR,
            "tab" if within == "w:tabs" && val == Some("bar") => BAR,
            "mirrorIndents" if on(x) => MIRRORED,
            "textAlignment" if !matches!(val, None | Some("auto" | "baseline")) => ALIGNED,
            "tl2br" | "tr2bl" if on(x) => DIAGONAL,
            "hidden" if within == "w:trPr" && on(x) => HIDDEN,
            // Word says always the usual one of the printer: only another for the first page counts.
            "paperSrc" if x.attr("w:first") != x.attr("w:other") => TRAY,
            "textDirection" if within == "w:sectPr" && !matches!(val, None | Some("lrTb" | "lr")) => DIRECTION,
            "pgNumType" if x.attr("w:fmt").is_some_and(in_figures) => NUMBERS,
            "instrText" if with_path(&x.text()) => PATH,
            "fldSimple" if x.attr("w:instr").is_some_and(with_path) => PATH,
            "lvlPicBulletId" => PICTURE,
            "numFmt" if within == "w:lvl" && val.is_some_and(in_figures) => NUMBERS,
            "top" | "bottom" | "left" | "right" | "start" | "end" | "insideH" | "insideV" | "between" | "bdr" if val.is_some_and(uneven) => BORDERS,
            _ => return None,
        },
    })
}
/// Whether ODF has no such format for numbers, that are written in figures.
fn in_figures(format: &str) -> bool {
    matches!(format, "numberInDash" | "hex") || super::looks::odf_number(format).is_none()
}
fn with_path(field: &str) -> bool {
    let mut w = field.split_whitespace();
    w.next().is_some_and(|n| n.eq_ignore_ascii_case("FILENAME")) && w.any(|x| x.eq_ignore_ascii_case("\\p"))
}
fn uneven(v: &str) -> bool {
    v.starts_with("dotD") || v.starts_with("dashDot") || v.starts_with("threeD") || matches!(v, "triple" | "wave" | "doubleWave" | "inset" | "outset")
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
fn all(e: &E) -> u16 {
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
    pub(super) fn styles(&mut self, e: &E) {
        for s in e.children("w:style") {
            let Some(id) = s.attr("w:styleId") else { continue };
            let lost = all(s);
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
        let mut lists: HashMap<&str, u16> = HashMap::new();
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
