//! Click animations: the common entrance and exit effects are read for the slideshow and can be
//! added from the editor; deleting shapes drops the effects that pointed at them, because
//! PowerPoint reports as damaged a file that animates missing shapes.
use crate::transicion::Dir;
use ooxml::arbol::{insertar, Arbol, Elem, Hijo};
use std::collections::{BTreeMap, BTreeSet};

/// At most this many click steps per slide.
const MAX_PASOS: usize = 500;

/// How a shape comes in or goes out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Efecto {
    #[default]
    Aparecer,
    Desvanecer,
    /// Flies in from that side (or out towards it).
    Volar(Dir),
    /// Uncovered from that side.
    Barrido(Dir),
    Zoom,
}
/// One shape's effect within a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animo {
    /// Top-level shape tree id.
    pub id: u32,
    pub efecto: Efecto,
    /// Exit instead of entrance.
    pub salida: bool,
}
/// What happens on each click.
pub type Pasos = Vec<Vec<Animo>>;

/// Effects offered in the editor: name, effect.
pub const EFECTOS: [(&str, Efecto); 5] = [("Aparecer", Efecto::Aparecer), ("Desvanecer", Efecto::Desvanecer), ("Volar", Efecto::Volar(Dir::Aba)), ("Barrido", Efecto::Barrido(Dir::Izq)), ("Zoom", Efecto::Zoom)];

/// Side from a PowerPoint preset subtype (1 top, 2 right, 4 bottom, 8 left).
fn lado(sub: Option<&str>, defecto: Dir) -> Dir {
    match sub.and_then(|s| s.parse::<u32>().ok()) {
        Some(1) => Dir::Arr,
        Some(2) => Dir::Der,
        Some(4) => Dir::Aba,
        Some(8) => Dir::Izq,
        _ => defecto,
    }
}
fn subtipo(d: Dir) -> u32 {
    match d {
        Dir::Arr => 1,
        Dir::Der => 2,
        Dir::Aba => 4,
        Dir::Izq => 8,
    }
}
/// The effect of a preset, or `None` for what is not an entrance or exit.
fn efecto_de(c: &Elem) -> Option<(Efecto, bool)> {
    let salida = match c.atr("presetClass").as_deref() {
        Some("entr") => false,
        Some("exit") => true,
        _ => return None,
    };
    let sub = c.atr("presetSubtype");
    let e = match c.atr("presetID").and_then(|p| p.parse::<u32>().ok()) {
        Some(2 | 7 | 12) => Efecto::Volar(lado(sub.as_deref(), Dir::Aba)),
        Some(22) => Efecto::Barrido(lado(sub.as_deref(), Dir::Izq)),
        Some(23 | 53 | 31) => Efecto::Zoom,
        Some(10 | 9 | 16 | 17 | 18 | 3 | 4 | 5 | 6 | 8 | 13 | 14 | 21 | 26) => Efecto::Desvanecer,
        _ => Efecto::Aparecer,
    };
    Some((e, salida))
}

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

/// Entrances and exits in click order. Emphasis and motion paths are ignored.
pub fn efectos(raiz: &Elem) -> Pasos {
    let Some(seq) = principal(raiz) else { return vec![] };
    let mapa = formas(raiz);
    let Some(lista) = seq.hijo("cTn").and_then(|c| c.hijo("childTnLst")) else { return vec![] };
    let mut vistas = BTreeSet::new();
    let mut pasos = vec![];
    for clic in lista.elems().filter(|e| e.es("par")).take(MAX_PASOS) {
        let mut paso = vec![];
        clic.recorrer(&mut |e| {
            let Some(c) = e.hijo("cTn").filter(|_| e.es("par")) else { return };
            let Some((efecto, salida)) = efecto_de(c) else { return };
            for s in spids(e) {
                if let Some(id) = mapa.get(&s) {
                    // One entrance and one exit per shape: later ones would contradict them.
                    if vistas.insert((*id, salida)) {
                        paso.push(Animo { id: *id, efecto, salida });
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

/// Whether a shape is visible after `clic` clicks of these steps.
pub fn visible(pasos: &Pasos, id: u32, clic: usize) -> bool {
    pasos.iter().enumerate().all(|(j, p)| p.iter().filter(|a| a.id == id).all(|a| if a.salida { j >= clic } else { j < clic }))
}

/// XML of one click with one effect per shape. `ids`: `cNvPr` ids; `n`: first free `cTn` id.
fn clic_xml(p: &str, ids: &[String], efecto: Efecto, salida: bool, n: &mut u32) -> String {
    let mut sig = || {
        *n += 1;
        *n - 1
    };
    let (raiz, grupo) = (sig(), sig());
    let mut dentro = String::new();
    let (clase, vis) = if salida { ("exit", "hidden") } else { ("entr", "visible") };
    let (preset, sub) = match efecto {
        Efecto::Aparecer => (1, 0),
        Efecto::Desvanecer => (10, 0),
        Efecto::Volar(d) => (2, subtipo(d)),
        Efecto::Barrido(d) => (22, subtipo(d)),
        Efecto::Zoom => (53, 16),
    };
    for (k, s) in ids.iter().enumerate() {
        let tgt = format!("<{p}:tgtEl><{p}:spTgt spid=\"{s}\"/></{p}:tgtEl>");
        // Exits hide the shape at the end; entrances show it at the start.
        let retraso = if salida && efecto != Efecto::Aparecer { 499 } else { 0 };
        let set = format!("<{p}:set><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"1\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"{retraso}\"/></{p}:stCondLst></{p}:cTn>{tgt}<{p}:attrNameLst><{p}:attrName>style.visibility</{p}:attrName></{p}:attrNameLst></{p}:cBhvr><{p}:to><{p}:strVal val=\"{vis}\"/></{p}:to></{p}:set>", sig());
        let anim = |attr: &str, de: &str, a: &str, id: u32| format!("<{p}:anim calcmode=\"lin\" valueType=\"num\"><{p}:cBhvr additive=\"base\"><{p}:cTn id=\"{id}\" dur=\"500\" fill=\"hold\"/>{tgt}<{p}:attrNameLst><{p}:attrName>{attr}</{p}:attrName></{p}:attrNameLst></{p}:cBhvr><{p}:tavLst><{p}:tav tm=\"0\"><{p}:val><{p}:strVal val=\"{de}\"/></{p}:val></{p}:tav><{p}:tav tm=\"100000\"><{p}:val><{p}:strVal val=\"{a}\"/></{p}:val></{p}:tav></{p}:tavLst></{p}:anim>");
        let filtro = |f: &str, id: u32| format!("<{p}:animEffect transition=\"{}\" filter=\"{f}\"><{p}:cBhvr><{p}:cTn id=\"{id}\" dur=\"500\"/>{tgt}</{p}:cBhvr></{p}:animEffect>", if salida { "out" } else { "in" });
        let cuerpo = match efecto {
            Efecto::Aparecer => set.clone(),
            Efecto::Desvanecer => {
                let f = filtro("fade", sig());
                if salida { format!("{f}{set}") } else { format!("{set}{f}") }
            }
            Efecto::Volar(d) => {
                let fuera = match d {
                    Dir::Izq => ("ppt_x", "0-#ppt_w/2"),
                    Dir::Der => ("ppt_x", "1+#ppt_w/2"),
                    Dir::Arr => ("ppt_y", "0-#ppt_h/2"),
                    Dir::Aba => ("ppt_y", "1+#ppt_h/2"),
                };
                let (otro, quieto) = if fuera.0 == "ppt_x" { ("ppt_y", "#ppt_y") } else { ("ppt_x", "#ppt_x") };
                let mio = format!("#{}", fuera.0);
                let (a, b) = if salida { (mio.as_str(), fuera.1) } else { (fuera.1, mio.as_str()) };
                let m = format!("{}{}", anim(fuera.0, a, b, sig()), anim(otro, quieto, quieto, sig()));
                if salida { format!("{m}{set}") } else { format!("{set}{m}") }
            }
            Efecto::Barrido(d) => {
                // The filter names the direction the edge travels.
                let f = match d {
                    Dir::Izq => "wipe(right)",
                    Dir::Der => "wipe(left)",
                    Dir::Arr => "wipe(down)",
                    Dir::Aba => "wipe(up)",
                };
                let f = filtro(f, sig());
                if salida { format!("{f}{set}") } else { format!("{set}{f}") }
            }
            Efecto::Zoom => {
                let (a, b) = if salida { (("#ppt_w", "0"), ("#ppt_h", "0")) } else { (("0", "#ppt_w"), ("0", "#ppt_h")) };
                let m = format!("{}{}{}", anim("ppt_w", a.0, a.1, sig()), anim("ppt_h", b.0, b.1, sig()), filtro("fade", sig()));
                if salida { format!("{m}{set}") } else { format!("{set}{m}") }
            }
        };
        let tipo = if k == 0 { "clickEffect" } else { "withEffect" };
        let grp = if salida { 1 } else { 0 };
        dentro += &format!("<{p}:par><{p}:cTn id=\"{}\" presetID=\"{preset}\" presetClass=\"{clase}\" presetSubtype=\"{sub}\" fill=\"hold\" grpId=\"{grp}\" nodeType=\"{tipo}\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst>{cuerpo}</{p}:childTnLst></{p}:cTn></{p}:par>", sig());
    }
    format!("<{p}:par><{p}:cTn id=\"{raiz}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"indefinite\"/></{p}:stCondLst><{p}:childTnLst><{p}:par><{p}:cTn id=\"{grupo}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst>{dentro}</{p}:childTnLst></{p}:cTn></{p}:par></{p}:childTnLst></{p}:cTn></{p}:par>")
}

/// Adds a click at the end of the main sequence that brings in (or takes out) these shapes,
/// replacing any entrance (or exit) they already had.
pub(crate) fn anadir(a: &mut Arbol, formas_ids: &[u32], efecto: Efecto, salida: bool) -> Result<(), String> {
    let p = a.raiz.prefijo().to_string();
    let t = a.raiz.hijo("cSld").and_then(|c| c.hijo("spTree")).ok_or("diapositiva sin formas")?;
    // cNvPr id and whether it is a shape with text, for the build list.
    let mut ids = vec![];
    for f in t.elems().filter(|f| formas_ids.contains(&f.id)) {
        let c = f.elems().next().and_then(|nv| nv.hijo("cNvPr")).and_then(|c| c.atr("id"));
        if let Some(c) = c {
            ids.push((c, f.es("sp") && f.hijo("txBody").is_some()));
        }
    }
    if ids.is_empty() {
        return Err("elige una forma para animarla".into());
    }
    let quitar: BTreeSet<String> = ids.iter().map(|x| x.0.clone()).collect();
    quitar_clase(&mut a.raiz, &quitar, Some(if salida { "exit" } else { "entr" }));
    let mut n = 1;
    if let Some(tm) = a.raiz.hijo("timing") {
        tm.recorrer(&mut |e| {
            if e.es("cTn") {
                n = n.max(e.atr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0) + 1);
            }
        });
    }
    let solo: Vec<String> = ids.iter().map(|x| x.0.clone()).collect();
    if a.raiz.hijo("timing").is_none() {
        let mut n = n.max(3);
        let clic = clic_xml(&p, &solo, efecto, salida, &mut n);
        let s = format!("<{p}:timing><{p}:tnLst><{p}:par><{p}:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><{p}:childTnLst><{p}:seq concurrent=\"1\" nextAc=\"seek\"><{p}:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><{p}:childTnLst>{clic}</{p}:childTnLst></{p}:cTn><{p}:prevCondLst><{p}:cond evt=\"onPrev\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:prevCondLst><{p}:nextCondLst><{p}:cond evt=\"onNext\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:nextCondLst></{p}:seq></{p}:childTnLst></{p}:cTn></{p}:par></{p}:tnLst></{p}:timing>");
        let e = a.de_texto(&s);
        insertar(&mut a.raiz, e, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    } else {
        let nuevo = a.de_texto(&clic_xml(&p, &solo, efecto, salida, &mut n));
        let tm = a.raiz.hijo_mut("timing").ok_or("no se puede")?;
        let mut nuevo = Some(nuevo);
        tm.recorrer_mut(&mut |e| {
            if nuevo.is_none() || !e.es("seq") || !e.hijo("cTn").is_some_and(|c| c.atr("nodeType").as_deref() == Some("mainSeq")) {
                return;
            }
            if let Some(l) = e.hijo_mut("cTn").and_then(|c| c.hijo_mut("childTnLst")) {
                l.hijos.extend(nuevo.take().map(Hijo::E));
            }
        });
        if nuevo.is_some() {
            return Err("esta diapositiva tiene animaciones que aquí no se saben cambiar".into());
        }
    }
    // Shapes with text are built as one piece, as PowerPoint writes them.
    let tm = a.raiz.hijo("timing").ok_or("no se puede")?;
    let ya: BTreeSet<(String, String)> = tm.hijo("bldLst").into_iter().flat_map(|l| l.elems()).filter_map(|b| Some((b.atr("spid")?, b.atr("grpId")?))).collect();
    let grp = if salida { "1" } else { "0" };
    let faltan: Vec<Elem> = ids
        .iter()
        .filter(|x| x.1 && !ya.contains(&(x.0.clone(), grp.to_string())))
        .map(|x| a.de_texto(&format!("<{p}:bldP spid=\"{}\" grpId=\"{grp}\" animBg=\"1\"/>", x.0)))
        .collect();
    if !faltan.is_empty() {
        let lista = a.nuevo(&format!("{p}:bldLst"));
        let tm = a.raiz.hijo_mut("timing").ok_or("no se puede")?;
        if tm.hijo("bldLst").is_none() {
            insertar(tm, lista, &["tnLst", "bldLst", "extLst"]);
        }
        let l = tm.hijo_mut("bldLst").ok_or("no se puede")?;
        l.hijos.extend(faltan.into_iter().map(Hijo::E));
    }
    Ok(())
}

/// Removes every effect of these shapes (`ids` are tree ids).
pub(crate) fn quitar(a: &mut Arbol, formas_ids: &[u32]) {
    let Some(t) = a.raiz.hijo("cSld").and_then(|c| c.hijo("spTree")) else { return };
    let q = ids_de(t, formas_ids);
    podar(&mut a.raiz, &q);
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
    quitar_clase(raiz, quitadas, None);
}

/// Removes the effects of some shapes (`cNvPr` ids), only those of a preset class if given.
fn quitar_clase(raiz: &mut Elem, quitadas: &BTreeSet<String>, clase: Option<&str>) {
    if quitadas.is_empty() {
        return;
    }
    let Some(t) = raiz.hijo_mut("timing") else { return };
    if spids(t).iter().all(|s| !quitadas.contains(s)) {
        return;
    }
    poda(t, quitadas, clase, 0);
    // Build entries go with the last effect of their shape.
    let quedan: BTreeSet<String> = t.hijo("tnLst").map(spids).unwrap_or_default().into_iter().collect();
    let fuera: BTreeSet<String> = quitadas.iter().filter(|s| !quedan.contains(*s)).cloned().collect();
    if let Some(l) = t.hijo_mut("bldLst") {
        l.hijos.retain(|h| !matches!(h, Hijo::E(b) if b.atr("spid").is_some_and(|s| fuera.contains(&s))));
        if l.elems().next().is_none() {
            t.quitar("bldLst");
        }
    }
    let vacio = t.hijo("tnLst").is_none_or(|l| l.elems().next().is_none());
    if vacio {
        raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("timing")));
    }
}

/// Returns whether `e` must be removed.
fn poda(e: &mut Elem, q: &BTreeSet<String>, clase: Option<&str>, nivel: usize) -> bool {
    if nivel > 64 {
        return false;
    }
    let es_clase = |c: &Elem| c.atr("presetClass").is_some_and(|k| clase.is_none_or(|x| x == k));
    if e.es("par") && e.hijo("cTn").is_some_and(es_clase) && spids(e).iter().any(|s| q.contains(s)) {
        return true;
    }
    if e.es("bldLst") {
        return false;
    }
    let tenia: Vec<String> = e.elems().map(|h| h.local().to_string()).collect();
    e.hijos.retain_mut(|h| match h {
        Hijo::E(x) => !poda(x, q, clase, nivel + 1),
        _ => true,
    });
    let perdio = |n: &str, e: &Elem| tenia.iter().any(|t| t == n) && e.hijo(n).is_none();
    match e.local() {
        "childTnLst" | "tnLst" => e.elems().next().is_none(),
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
        let a0 = Animo { id: ids[0], efecto: Efecto::Aparecer, salida: false };
        assert_eq!(efectos(&a.raiz), vec![vec![a0], vec![Animo { id: ids[1], efecto: Efecto::Desvanecer, ..a0 }]]);
    }

    #[test]
    fn al_borrar_se_quita_su_animacion() {
        let mut a = Arbol::leer(DIAPO.as_bytes()).unwrap();
        podar(&mut a.raiz, &["3".to_string()].into());
        let s = String::from_utf8(a.escribir()).unwrap();
        assert!(!s.contains("spid=\"3\"") && s.contains("spid=\"2\"") && !s.contains("cTn id=\"5\""), "{s}");
        assert_eq!(efectos(&a.raiz).len(), 1);
        podar(&mut a.raiz, &["2".to_string()].into());
        assert!(!String::from_utf8(a.escribir()).unwrap().contains("timing"));
    }

    #[test]
    fn se_anaden_entradas_y_salidas_que_se_vuelven_a_leer() {
        let mut a = Arbol::leer(DIAPO.as_bytes()).unwrap();
        a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("timing")));
        let t = a.raiz.hijo("cSld").unwrap().hijo("spTree").unwrap();
        let ids: Vec<u32> = t.elems().filter(|e| e.es("sp")).map(|e| e.id).collect();
        anadir(&mut a, &[ids[0]], Efecto::Volar(Dir::Aba), false).unwrap();
        anadir(&mut a, &[ids[1]], Efecto::Zoom, false).unwrap();
        anadir(&mut a, &[ids[0]], Efecto::Barrido(Dir::Izq), true).unwrap();
        let p = efectos(&a.raiz);
        assert_eq!(p.len(), 3, "{p:?}");
        assert_eq!(p[0], vec![Animo { id: ids[0], efecto: Efecto::Volar(Dir::Aba), salida: false }]);
        assert_eq!(p[1][0].efecto, Efecto::Zoom);
        assert_eq!(p[2], vec![Animo { id: ids[0], efecto: Efecto::Barrido(Dir::Izq), salida: true }]);
        // Visible between its entrance and its exit.
        assert!(!visible(&p, ids[0], 0) && visible(&p, ids[0], 1) && visible(&p, ids[0], 2) && !visible(&p, ids[0], 3));
        // Replacing an entrance keeps the exit; the cTn ids stay unique.
        anadir(&mut a, &[ids[0]], Efecto::Desvanecer, false).unwrap();
        let p = efectos(&a.raiz);
        assert_eq!(p.len(), 3);
        assert!(p.iter().flatten().any(|x| x.id == ids[0] && x.salida) && p.iter().flatten().any(|x| x.id == ids[0] && !x.salida && x.efecto == Efecto::Desvanecer));
        let x = String::from_utf8(a.escribir()).unwrap();
        let mut vistos = BTreeSet::new();
        for t in x.split("<p:cTn id=\"").skip(1) {
            assert!(vistos.insert(t.split('"').next().unwrap().to_string()), "repeated cTn id in {x}");
        }
        assert!(x.find("</p:cSld>").unwrap() < x.find("<p:timing>").unwrap() && x.contains("<p:bldLst>") == false);
        // Removing everything leaves no timing at all.
        quitar(&mut a, &ids);
        assert!(!String::from_utf8(a.escribir()).unwrap().contains("timing"));
    }
}
