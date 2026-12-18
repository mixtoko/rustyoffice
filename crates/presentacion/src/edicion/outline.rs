//! Outline: the title and the main text of each slide as lines with their levels, to read and
//! write them from the outline view. Paragraphs whose text and level do not change are kept as
//! they are, with all their formatting; a changed one takes the look of the one it replaces.
use super::*;
use crate::escritura::logico;

/// Deepest outline level (PowerPoint has nine, 0 to 8).
pub const MAX_LEVEL: u8 = 8;
/// Longest line kept.
const MAX_LINE: usize = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutlineSlide {
    /// Text of the title placeholder, on one line; `None` if the slide has none.
    pub title: Option<String>,
    /// Paragraphs of the main text placeholder with their level; `None` if it has none.
    pub body: Option<Vec<(u8, String)>>,
}

/// Whether a shape is the title (true) or a placeholder for the main text (false).
fn kind(f: &Elem) -> Option<(bool, bool)> {
    if !f.es("sp") {
        return None;
    }
    match marcador_de(f)?.0.as_str() {
        "title" | "ctrTitle" => Some((true, true)),
        "body" | "obj" => Some((false, true)),
        // A subtitle is the main text only if there is nothing better.
        "subTitle" => Some((false, false)),
        _ => None,
    }
}
/// Ids of the title shape and of the main text shape.
fn shapes(raiz: &Elem) -> (Option<u32>, Option<u32>) {
    let Some(t) = arbol_de(raiz) else { return (None, None) };
    let (mut title, mut body, mut sub) = (None, None, None);
    for f in t.elems() {
        match kind(f) {
            Some((true, _)) if title.is_none() => title = Some(f.id),
            Some((false, true)) if body.is_none() => body = Some(f.id),
            Some((false, false)) if sub.is_none() => sub = Some(f.id),
            _ => {}
        }
    }
    (title, body.or(sub))
}
fn level(p: &Elem) -> u8 {
    p.hijo("pPr").and_then(|x| x.atr("lvl")).and_then(|l| l.parse::<u8>().ok()).unwrap_or(0).min(MAX_LEVEL)
}
/// A paragraph as the outline shows it.
fn shown(p: &Elem) -> (u8, String) {
    (level(p), logico(p).replace(['\n', '\u{b}'], " "))
}
fn paragraphs(f: &Elem) -> Vec<(u8, String)> {
    let v: Vec<(u8, String)> = f.hijo("txBody").into_iter().flat_map(|t| t.elems()).filter(|e| e.es("p")).map(shown).collect();
    // A placeholder with one empty paragraph has no text.
    if v.len() == 1 && v[0].1.is_empty() {
        return vec![];
    }
    v
}
/// A new paragraph like `model`, at a level and with a text.
fn paragraph(a: &mut Arbol, pre: &str, model: Option<&Elem>, lvl: u8, s: &str) -> Elem {
    let mut p = a.de_texto(&format!("<{pre}:p/>"));
    let mut ppr = match model.and_then(|m| m.hijo("pPr")) {
        Some(x) => a.copia(x),
        None => a.nuevo(&format!("{pre}:pPr")),
    };
    match lvl {
        0 => ppr.quitar_atr("lvl"),
        l => ppr.poner_atr("lvl", &l.to_string()),
    }
    if lvl > 0 || !ppr.hijos.is_empty() || ppr.atr("algn").is_some() || ppr.atr("indent").is_some() || ppr.atr("marL").is_some() {
        p.hijos.push(Hijo::E(ppr));
    }
    // The look of the first run, or of the paragraph's end.
    let rpr = model.and_then(|m| m.elems().find(|e| e.es("r")).and_then(|r| r.hijo("rPr")).or_else(|| m.hijo("endParaRPr")));
    if !s.is_empty() {
        let mut r = a.de_texto(&format!("<{pre}:r><{pre}:t>{}</{pre}:t></{pre}:r>", ooxml::arbol::escapar(s)));
        if let Some(x) = rpr {
            let mut x = a.copia(x);
            x.nombre = format!("{pre}:rPr").into();
            r.hijos.insert(0, Hijo::E(x));
        }
        p.hijos.push(Hijo::E(r));
    }
    if let Some(x) = rpr {
        let mut x = a.copia(x);
        x.nombre = format!("{pre}:endParaRPr").into();
        x.hijos.clear();
        p.hijos.push(Hijo::E(x));
    }
    p
}
/// Writes the lines into a text body, keeping the paragraphs that stay the same.
fn write_lines(a: &mut Arbol, tx: &mut Elem, pre: &str, lines: &[(u8, String)]) {
    let old: Vec<Elem> = tx.elems().filter(|e| e.es("p")).cloned().collect();
    let mut usados = vec![false; old.len()];
    let mut j = 0;
    let mut nuevos = vec![];
    for (lvl, s) in lines {
        let s: String = s.chars().filter(|c| *c != '\n' && *c != '\r').take(MAX_LINE).collect();
        let lvl = (*lvl).min(MAX_LEVEL);
        if let Some(m) = (j..old.len()).find(|m| shown(&old[*m]) == (lvl, s.clone())) {
            usados[m] = true;
            nuevos.push(old[m].clone());
            j = m + 1;
            continue;
        }
        // Replaces the next paragraph not kept, or follows the last one.
        let model = old.get(j).or(old.last());
        nuevos.push(paragraph(a, pre, model, lvl, &s));
        if j < old.len() && !usados[j] {
            usados[j] = true;
            j += 1;
        }
    }
    if nuevos.is_empty() {
        nuevos.push(paragraph(a, pre, old.first(), 0, ""));
    }
    let k = tx.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("p"))).unwrap_or(tx.hijos.len());
    tx.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("p")));
    let k = k.min(tx.hijos.len());
    tx.hijos.splice(k..k, nuevos.into_iter().map(Hijo::E));
}

impl Editor {
    pub fn outline(&mut self, i: usize) -> OutlineSlide {
        let Ok(x) = self.xml(i) else { return OutlineSlide::default() };
        let (t, b) = shapes(&x.0.raiz);
        let r = &x.0.raiz;
        OutlineSlide {
            title: t.and_then(|t| r.buscar(t)).map(|f| paragraphs(f).into_iter().map(|p| p.1).collect::<Vec<_>>().join(" ")),
            body: b.and_then(|b| r.buscar(b)).map(paragraphs),
        }
    }
    /// Writes a slide's outline; `typing` joins the change with the previous typing in this slide.
    /// A part the slide has no placeholder for is left out.
    pub fn set_outline(&mut self, i: usize, o: &OutlineSlide, typing: bool) -> R<()> {
        let ahora = self.outline(i);
        if ahora == *o {
            return Ok(());
        }
        let (t, b) = shapes(&self.xml(i)?.0.raiz);
        // The same slide's typing is one undo step; the key cannot be a body id.
        let abierto = typing.then_some((i, u32::MAX));
        self.hacer(abierto, |e| {
            let x = &mut e.tocar(i)?.0;
            if let (Some(t), Some(s)) = (t, o.title.as_ref().filter(|s| Some(*s) != ahora.title.as_ref())) {
                let c = Self::cuerpo(x, t, 0)?;
                con_cuerpo(x, c, |a, tx, pre| write_lines(a, tx, pre, &[(0, s.clone())])).ok_or("el título ya no está")?;
            }
            if let (Some(b), Some(v)) = (b, o.body.as_ref().filter(|v| Some(*v) != ahora.body.as_ref())) {
                let c = Self::cuerpo(x, b, 0)?;
                con_cuerpo(x, c, |a, tx, pre| write_lines(a, tx, pre, v)).ok_or("el texto ya no está")?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
