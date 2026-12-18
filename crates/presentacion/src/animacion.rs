//! Entrance animations: the simple ones are read for the slideshow, and deleting shapes drops
//! the effects that pointed at them, because PowerPoint reports as damaged a file that animates missing shapes.
use ooxml::arbol::{Elem, Hijo};
use std::collections::{BTreeMap, BTreeSet};

/// At most this many click steps per slide.
const MAX_PASOS: usize = 500;

/// What appears on each click: (top-level shape tree id, whether it fades in).
pub type Pasos = Vec<Vec<(u32, bool)>>;

/// `cNvPr` ids inside each top-level shape, mapped to that shape's tree id.
fn formas(raiz: &Elem) -> BTreeMap<String, u32> {
    let mut m = BTreeMap::new();
    let Some(t) = raiz.hijo("cSld").and_then(|c| c.hijo("spTree")) else { return m };
    for f in t.elems().filter(|e| !e.es("nvGrpSpPr") && !e.es("grpSpPr")) {
        f.recorrer(&mut |e| {
            if e.es("cNvPr") {
                if let Some(id) = e.atr("id") {
                    m.entry(id).or_insert(f.id);
                }
            }
        });
    }
    m
}

fn spids(e: &Elem) -> Vec<String> {
    let mut v = vec![];
    e.recorrer(&mut |x| {
        if x.es("spTgt") {
            v.extend(x.atr("spid"));
        }
    });
    v
}

/// Main sequence: the one that advances on clicks.
fn principal(raiz: &Elem) -> Option<&Elem> {
    let mut r = None;
    raiz.hijo("timing")?.recorrer(&mut |e| {
        if r.is_none() && e.es("seq") && e.hijo("cTn").is_some_and(|c| c.atr("nodeType").as_deref() == Some("mainSeq")) {
            r = Some(e);
        }
    });
    r
}

/// Entrances in click order. Anything else (emphasis, exit, motion paths) is ignored.
pub fn entradas(raiz: &Elem) -> Pasos {
    let Some(seq) = principal(raiz) else { return vec![] };
    let mapa = formas(raiz);
    let Some(lista) = seq.hijo("cTn").and_then(|c| c.hijo("childTnLst")) else { return vec![] };
    let mut vistas = BTreeSet::new();
    let mut pasos = vec![];
    for clic in lista.elems().filter(|e| e.es("par")).take(MAX_PASOS) {
        let mut paso = vec![];
        clic.recorrer(&mut |e| {
            let Some(c) = e.hijo("cTn").filter(|_| e.es("par")) else { return };
            if c.atr("presetClass").as_deref() != Some("entr") {
                return;
            }
            let fundido = c.atr("presetID").as_deref() == Some("10");
            for s in spids(e) {
                if let Some(id) = mapa.get(&s) {
                    if vistas.insert(*id) {
                        paso.push((*id, fundido));
                    }
                }
            }
        });
        if !paso.is_empty() {
            pasos.push(paso);
        }
    }
    pasos
}

/// `cNvPr` ids of some shapes, including what they contain.
pub(crate) fn ids_de(t: &Elem, formas: &[u32]) -> BTreeSet<String> {
    let mut s = BTreeSet::new();
    for f in t.elems().filter(|f| formas.contains(&f.id)) {
        f.recorrer(&mut |e| {
            if e.es("cNvPr") {
                s.extend(e.atr("id"));
            }
        });
    }
    s
}

/// Removes effects and build entries of shapes that are gone, and whatever is left empty.
pub(crate) fn podar(raiz: &mut Elem, quitadas: &BTreeSet<String>) {
    if quitadas.is_empty() {
        return;
    }
    let Some(t) = raiz.hijo_mut("timing") else { return };
    if spids(t).iter().all(|s| !quitadas.contains(s)) {
        return;
    }
    poda(t, quitadas, 0);
    let vacio = t.hijo("tnLst").is_none_or(|l| l.elems().next().is_none());
    if vacio {
        raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("timing")));
    }
}

/// Returns whether `e` must be removed.
fn poda(e: &mut Elem, q: &BTreeSet<String>, nivel: usize) -> bool {
    if nivel > 64 {
        return false;
    }
    let toca = |e: &Elem| e.atr("spid").is_some_and(|s| q.contains(&s));
    if e.es("par") && e.hijo("cTn").is_some_and(|c| c.atr("presetClass").is_some()) && spids(e).iter().any(|s| q.contains(s)) {
        return true;
    }
    if matches!(e.local(), "bldP" | "bldGraphic" | "bldOleChart" | "bldDgm") && toca(e) {
        return true;
    }
    let tenia: Vec<String> = e.elems().map(|h| h.local().to_string()).collect();
    e.hijos.retain_mut(|h| match h {
        Hijo::E(x) => !poda(x, q, nivel + 1),
        _ => true,
    });
    let perdio = |n: &str, e: &Elem| tenia.iter().any(|t| t == n) && e.hijo(n).is_none();
    match e.local() {
        "childTnLst" | "tnLst" | "bldLst" => e.elems().next().is_none(),
        "cTn" => perdio("childTnLst", e),
        "par" | "seq" | "excl" => perdio("cTn", e),
        _ => false,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use ooxml::arbol::Arbol;

    const DIAPO: &str = r#"<p:sld xmlns:p="p"><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/><p:sp><p:nvSpPr><p:cNvPr id="2" name="a"/></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="b"/></p:nvSpPr></p:sp></p:spTree></p:cSld><p:timing><p:tnLst><p:par><p:cTn id="1" nodeType="tmRoot"><p:childTnLst><p:seq><p:cTn id="2" nodeType="mainSeq"><p:childTnLst><p:par><p:cTn id="3"><p:childTnLst><p:par><p:cTn id="4" presetID="1" presetClass="entr" nodeType="clickEffect"><p:childTnLst><p:set><p:cBhvr><p:tgtEl><p:spTgt spid="2"/></p:tgtEl></p:cBhvr></p:set></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par><p:par><p:cTn id="5"><p:childTnLst><p:par><p:cTn id="6" presetID="10" presetClass="entr" nodeType="clickEffect"><p:childTnLst><p:animEffect><p:cBhvr><p:tgtEl><p:spTgt spid="3"/></p:tgtEl></p:cBhvr></p:animEffect></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst><p:bldLst><p:bldP spid="2" grpId="0"/><p:bldP spid="3" grpId="0"/></p:bldLst></p:timing></p:sld>"#;

    #[test]
    fn entradas_en_orden_de_clic() {
        let a = Arbol::leer(DIAPO.as_bytes()).unwrap();
        let t = a.raiz.hijo("cSld").unwrap().hijo("spTree").unwrap();
        let ids: Vec<u32> = t.elems().filter(|e| e.es("sp")).map(|e| e.id).collect();
        assert_eq!(entradas(&a.raiz), vec![vec![(ids[0], false)], vec![(ids[1], true)]]);
    }

    #[test]
    fn al_borrar_se_quita_su_animacion() {
        let mut a = Arbol::leer(DIAPO.as_bytes()).unwrap();
        podar(&mut a.raiz, &["3".to_string()].into());
        let s = String::from_utf8(a.escribir()).unwrap();
        assert!(!s.contains("spid=\"3\"") && s.contains("spid=\"2\"") && !s.contains("cTn id=\"5\""), "{s}");
        assert_eq!(entradas(&a.raiz).len(), 1);
        podar(&mut a.raiz, &["2".to_string()].into());
        assert!(!String::from_utf8(a.escribir()).unwrap().contains("timing"));
    }
}
