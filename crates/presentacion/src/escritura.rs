//! Text of shapes: typing, deleting, splitting and formatting on top of the original XML.
//! The work is done on a copy of the `txBody`, which is then put back in its place.
use ooxml::arbol::{insertar, Arbol, Elem, Hijo};

/// Position in the text of a shape: paragraph and byte of its logical text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PosT {
    pub p: usize,
    pub i: usize,
}
#[derive(Clone, Debug, PartialEq)]
pub enum FormatoT {
    Negrita(bool),
    Cursiva(bool),
    Subrayado(bool),
    Tachado(bool),
    Tam(f32),
    Fuente(String),
    Color(Option<u32>),
    /// A link: the attribute (`r:id` with the slide's prefix) and the relationship id;
    /// `None` removes it.
    Enlace(Option<(String, String)>),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FormatoP {
    /// 0 left, 1 centre, 2 right, 3 justified.
    Alin(u8),
    Nivel(i32),
    /// 0 none, 1 bullet, 2 number.
    Vineta(u8),
}

const ORDEN_RPR: &[&str] = &["ln", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "effectLst", "effectDag", "highlight", "uLnTx", "uLn", "uFillTx", "uFill", "latin", "ea", "cs", "sym", "hlinkClick", "hlinkMouseOver", "rtl", "extLst"];
const ORDEN_PPR: &[&str] = &["lnSpc", "spcBef", "spcAft", "buClrTx", "buClr", "buSzTx", "buSzPct", "buSzPts", "buFontTx", "buFont", "buNone", "buAutoNum", "buChar", "buBlip", "tabLst", "defRPr", "extLst"];
const RELLENOS: [&str; 6] = ["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"];
const VINETAS: [&str; 5] = ["buNone", "buAutoNum", "buChar", "buBlip", "buFont"];

/// Length of a paragraph child in the logical text.
fn largo_hijo(e: &Elem) -> usize {
    match e.local() {
        "r" | "fld" => e.hijo("t").map_or(0, |t| t.texto().len()),
        "br" => 1,
        _ => 0,
    }
}
pub fn logico(p: &Elem) -> String {
    let mut s = String::new();
    for e in p.elems() {
        match e.local() {
            "r" | "fld" => s.push_str(&e.hijo("t").map_or(String::new(), |t| t.texto())),
            "br" => s.push('\n'),
            _ => {}
        }
    }
    s
}
fn parrafos(tx: &Elem) -> Vec<usize> {
    tx.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(e) if e.es("p"))).map(|x| x.0).collect()
}
pub fn num_parrafos(tx: &Elem) -> usize {
    parrafos(tx).len()
}
fn par(tx: &Elem, p: usize) -> Option<&Elem> {
    tx.elems().filter(|e| e.es("p")).nth(p)
}
fn par_mut(tx: &mut Elem, p: usize) -> Option<&mut Elem> {
    tx.elems_mut().filter(|e| e.es("p")).nth(p)
}
/// The link at `pos` (the run it is in, or the one it ends): its relationship id and the
/// stretch of the paragraph the same link covers.
pub fn enlace_en(tx: &Elem, pos: PosT) -> Option<(String, PosT, PosT)> {
    let p = par(tx, pos.p)?;
    // `r:id` (by its local name: hlinkClick has no other `id`).
    let id = |k: usize| elem(p, k)?.hijo("rPr")?.hijo("hlinkClick")?.atr("id");
    let t: Vec<(usize, usize, usize)> = tramos(p).into_iter().filter(|(_, a, b)| a < b).collect();
    let j = t.iter().position(|(_, a, b)| *a <= pos.i && pos.i <= *b && (pos.i < *b || *a < pos.i))?;
    let r = id(t[j].0)?;
    let mut a = j;
    while a > 0 && id(t[a - 1].0).as_ref() == Some(&r) {
        a -= 1;
    }
    let mut b = j;
    while b + 1 < t.len() && id(t[b + 1].0).as_ref() == Some(&r) {
        b += 1;
    }
    Some((r, PosT { p: pos.p, i: t[a].1 }, PosT { p: pos.p, i: t[b].2 }))
}
pub fn largo(tx: &Elem, p: usize) -> usize {
    par(tx, p).map_or(0, |p| p.elems().map(largo_hijo).sum())
}
/// DrawingML prefix inside the body.
fn pre(tx: &Elem) -> String {
    tx.elems().find(|e| e.es("p") || e.es("bodyPr")).map_or("a".into(), |e| e.prefijo().to_string())
}
fn nombre(pre: &str, l: &str) -> String {
    if pre.is_empty() { l.into() } else { format!("{pre}:{l}") }
}
fn corte(s: &str, i: usize) -> usize {
    let mut i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
/// Child and start of each element of the paragraph.
fn tramos(p: &Elem) -> Vec<(usize, usize, usize)> {
    let mut v = vec![];
    let mut a = 0;
    for (k, h) in p.hijos.iter().enumerate() {
        if let Hijo::E(e) = h {
            let n = largo_hijo(e);
            v.push((k, a, a + n));
            a += n;
        }
    }
    v
}
fn es_trozo(e: &Elem) -> bool {
    matches!(e.local(), "r" | "br" | "fld")
}
fn elem(p: &Elem, k: usize) -> Option<&Elem> {
    match p.hijos.get(k) {
        Some(Hijo::E(e)) => Some(e),
        _ => None,
    }
}
fn elem_mut(p: &mut Elem, k: usize) -> Option<&mut Elem> {
    match p.hijos.get_mut(k) {
        Some(Hijo::E(e)) => Some(e),
        _ => None,
    }
}
/// Place for a new run: before `endParaRPr` and whatever goes at the end.
fn final_de(p: &Elem) -> usize {
    p.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("endParaRPr") || e.es("extLst"))).unwrap_or(p.hijos.len())
}
fn poner_t(r: &mut Elem, s: &str) {
    if let Some(t) = r.hijo_mut("t") {
        t.poner_texto(s);
    }
}
/// Format of a run made from the end-of-paragraph one.
fn rpr_de_fin(a: &mut Arbol, p: &Elem, pre: &str) -> Elem {
    match p.hijo("endParaRPr") {
        Some(e) => {
            let mut c = a.copia(e);
            c.nombre = nombre(pre, "rPr").into();
            c.quitar_atr("dirty");
            c
        }
        None => {
            let mut c = a.nuevo(&nombre(pre, "rPr"));
            c.poner_atr("lang", "es-ES");
            c
        }
    }
}
fn trozo(a: &mut Arbol, pre: &str, rpr: Elem, s: &str) -> Elem {
    let mut r = a.nuevo(&nombre(pre, "r"));
    let mut t = a.nuevo(&nombre(pre, "t"));
    t.poner_texto(s);
    r.hijos.push(Hijo::E(rpr));
    r.hijos.push(Hijo::E(t));
    r
}
/// Splits a text run at byte `k`; the second part ends up at `i + 1`.
fn partir_trozo(a: &mut Arbol, p: &mut Elem, i: usize, k: usize) {
    let Some(r) = elem(p, i).filter(|r| r.es("r")) else { return };
    let t = r.hijo("t").map_or(String::new(), |t| t.texto());
    let k = corte(&t, k);
    if k == 0 || k >= t.len() {
        return;
    }
    let mut b = a.copia(r);
    poner_t(&mut b, &t[k..]);
    if let Some(r) = elem_mut(p, i) {
        poner_t(r, &t[..k]);
    }
    p.hijos.insert(i + 1, Hijo::E(b));
}
/// Makes sure there is a boundary between runs at `i` and returns the child that starts there.
fn aislar(a: &mut Arbol, p: &mut Elem, i: usize) -> usize {
    for (k, s, e) in tramos(p) {
        if s < i && i < e && elem(p, k).is_some_and(|x| x.es("r")) {
            partir_trozo(a, p, k, i - s);
            return k + 1;
        }
        if s >= i && elem(p, k).is_some_and(es_trozo) {
            return k;
        }
    }
    final_de(p)
}

fn insertar_en(a: &mut Arbol, p: &mut Elem, i: usize, s: &str, formato: &[FormatoT], pre: &str) {
    if s.is_empty() {
        return;
    }
    let ts = tramos(p);
    if formato.is_empty() {
        // Typing goes into the run that ends here or, failing that, the one that starts here.
        let antes = ts.iter().find(|(k, a0, e)| *a0 < i && i <= *e && elem(p, *k).is_some_and(|x| x.es("r")));
        let despues = ts.iter().find(|(k, a0, _)| *a0 == i && elem(p, *k).is_some_and(|x| x.es("r")));
        if let Some(&(k, a0, _)) = antes.or(despues) {
            let r = elem_mut(p, k).expect("trozo");
            let mut t = r.hijo("t").map_or(String::new(), |t| t.texto());
            let j = corte(&t, i - a0);
            t.insert_str(j, s);
            if r.hijo("t").is_none() {
                let n = a.nuevo(&nombre(pre, "t"));
                r.hijos.push(Hijo::E(n));
            }
            poner_t(r, &t);
            return;
        }
    }
    // New run, with the format of the neighbouring one or of the paragraph end.
    let vecino = ts.iter().rev().find(|(k, a0, _)| *a0 < i && elem(p, *k).is_some_and(|x| x.es("r") || x.es("fld"))).or_else(|| ts.iter().find(|(k, _, _)| elem(p, *k).is_some_and(|x| x.es("r") || x.es("fld")))).map(|x| x.0);
    let mut rpr = match vecino.and_then(|k| elem(p, k)).and_then(|r| r.hijo("rPr")) {
        Some(r) => a.copia(r),
        None => rpr_de_fin(a, p, pre),
    };
    for f in formato {
        aplicar(a, &mut rpr, f, pre);
    }
    let n = trozo(a, pre, rpr, s);
    let k = aislar(a, p, i);
    p.hijos.insert(k, Hijo::E(n));
}

/// Deletes `a..b` from a paragraph. If it is left with no text, the format moves to the paragraph end.
fn borrar_en(ar: &mut Arbol, p: &mut Elem, a: usize, b: usize, pre: &str) {
    if a >= b {
        return;
    }
    let mut quitar = vec![];
    let mut ultimo = None;
    for (k, s, e) in tramos(p) {
        if e <= a || s >= b || s == e {
            continue;
        }
        let Some(x) = elem_mut(p, k) else { continue };
        match x.local() {
            "r" => {
                let t = x.hijo("t").map_or(String::new(), |t| t.texto());
                let (i, j) = (corte(&t, a.max(s) - s), corte(&t, b.min(e) - s));
                let n = format!("{}{}", &t[..i], &t[j..]);
                if n.is_empty() {
                    ultimo = x.hijo("rPr").cloned();
                    quitar.push(k);
                } else {
                    poner_t(x, &n);
                }
            }
            _ if a <= s && e <= b => quitar.push(k),
            _ => {}
        }
    }
    for k in quitar.into_iter().rev() {
        p.hijos.remove(k);
    }
    if !p.elems().any(es_trozo) && p.hijo("endParaRPr").is_none() {
        if let Some(r) = ultimo {
            let mut c = ar.copia(&r);
            c.nombre = nombre(pre, "endParaRPr").into();
            let k = p.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("extLst"))).unwrap_or(p.hijos.len());
            p.hijos.insert(k, Hijo::E(c));
        }
    }
}

/// Applies a character format to some run properties.
pub(crate) fn aplicar(a: &mut Arbol, rpr: &mut Elem, f: &FormatoT, pre: &str) {
    let si = |b: bool| if b { "1" } else { "0" };
    match f {
        FormatoT::Negrita(b) => rpr.poner_atr("b", si(*b)),
        FormatoT::Cursiva(b) => rpr.poner_atr("i", si(*b)),
        FormatoT::Subrayado(b) => rpr.poner_atr("u", if *b { "sng" } else { "none" }),
        FormatoT::Tachado(b) => rpr.poner_atr("strike", if *b { "sngStrike" } else { "noStrike" }),
        FormatoT::Tam(t) => rpr.poner_atr("sz", &((t.clamp(1., 4000.) * 100.).round() as i64).to_string()),
        FormatoT::Fuente(n) => {
            rpr.quitar("latin");
            let mut l = a.nuevo(&nombre(pre, "latin"));
            l.poner_atr("typeface", n);
            insertar(rpr, l, ORDEN_RPR);
        }
        FormatoT::Enlace(e) => {
            rpr.quitar("hlinkClick");
            if let Some((atr, id)) = e {
                let mut h = a.nuevo(&nombre(pre, "hlinkClick"));
                h.poner_atr(atr, id);
                insertar(rpr, h, ORDEN_RPR);
            }
        }
        FormatoT::Color(c) => {
            for k in RELLENOS {
                rpr.quitar(k);
            }
            if let Some(c) = c {
                let s = solido(a, pre, *c);
                insertar(rpr, s, ORDEN_RPR);
            }
        }
    }
}
pub(crate) fn solido(a: &mut Arbol, pre: &str, c: u32) -> Elem {
    let mut s = a.nuevo(&nombre(pre, "solidFill"));
    let mut v = a.nuevo(&nombre(pre, "srgbClr"));
    v.poner_atr("val", &format!("{:06X}", c & 0xFFFFFF));
    s.hijos.push(Hijo::E(v));
    s
}

/// Change to a text body. Returns where the cursor ends up.
pub(crate) fn con_cuerpo<T>(a: &mut Arbol, cuerpo: u32, f: impl FnOnce(&mut Arbol, &mut Elem, &str) -> T) -> Option<T> {
    let mut tx = a.raiz.buscar(cuerpo)?.clone();
    let pre = pre(&tx);
    let r = f(a, &mut tx, &pre);
    *a.raiz.buscar_mut(cuerpo)? = tx;
    Some(r)
}

pub(crate) fn escribir(a: &mut Arbol, tx: &mut Elem, pos: PosT, s: &str, formato: &[FormatoT], pre: &str) -> PosT {
    let s = s.replace("\r\n", "\n").replace(['\r', '\u{2029}'], "\n").replace('\u{b}', " ");
    let mut pos = pos;
    for (k, linea) in s.split('\n').enumerate() {
        if k > 0 {
            pos = partir(a, tx, pos, pre);
        }
        let linea: String = linea.chars().filter(|c| *c == '\t' || !c.is_control()).collect();
        let Some(p) = par_mut(tx, pos.p) else { break };
        let mut p2 = p.clone();
        insertar_en(a, &mut p2, pos.i, &linea, formato, pre);
        *par_mut(tx, pos.p).expect("párrafo") = p2;
        pos.i += linea.len();
    }
    pos
}

pub(crate) fn borrar(a: &mut Arbol, tx: &mut Elem, desde: PosT, hasta: PosT, pre: &str) -> PosT {
    let (desde, hasta) = if desde <= hasta { (desde, hasta) } else { (hasta, desde) };
    if desde.p == hasta.p {
        if let Some(p) = par_mut(tx, desde.p) {
            let mut p2 = p.clone();
            borrar_en(a, &mut p2, desde.i, hasta.i, pre);
            *par_mut(tx, desde.p).expect("párrafo") = p2;
        }
        return desde;
    }
    let idx = parrafos(tx);
    let (Some(&kd), Some(&kh)) = (idx.get(desde.p), idx.get(hasta.p)) else { return desde };
    let Some(Hijo::E(mut ultimo)) = tx.hijos.get(kh).cloned() else { return desde };
    borrar_en(a, &mut ultimo, 0, hasta.i, pre);
    let Some(Hijo::E(mut primero)) = tx.hijos.get(kd).cloned() else { return desde };
    let n = largo_hijo_total(&primero);
    borrar_en(a, &mut primero, desde.i, n, pre);
    // What is left of the last one moves to the first one.
    let resto: Vec<Hijo> = ultimo.hijos.into_iter().filter(|h| matches!(h, Hijo::E(e) if es_trozo(e))).collect();
    let k = final_de(&primero);
    if !resto.is_empty() {
        primero.hijos.splice(k..k, resto);
    }
    tx.hijos[kd] = Hijo::E(primero);
    let quitar: Vec<usize> = idx[desde.p + 1..=hasta.p].to_vec();
    for k in quitar.into_iter().rev() {
        tx.hijos.remove(k);
    }
    desde
}
fn largo_hijo_total(p: &Elem) -> usize {
    p.elems().map(largo_hijo).sum()
}

pub(crate) fn partir(a: &mut Arbol, tx: &mut Elem, pos: PosT, pre: &str) -> PosT {
    let idx = parrafos(tx);
    let Some(&k) = idx.get(pos.p) else { return pos };
    let Some(Hijo::E(mut p)) = tx.hijos.get(k).cloned() else { return pos };
    let total = largo_hijo_total(&p);
    let i = pos.i.min(total);
    let corte = aislar(a, &mut p, i);
    let mut nuevo = a.nuevo(&p.nombre);
    if let Some(ppr) = p.hijo("pPr") {
        let c = a.copia(ppr);
        nuevo.hijos.push(Hijo::E(c));
    }
    let fin = final_de(&p).max(corte);
    let movidos: Vec<Hijo> = p.hijos.drain(corte..fin).filter(|h| matches!(h, Hijo::E(e) if es_trozo(e))).collect();
    nuevo.hijos.extend(movidos);
    // The new paragraph keeps the font of the end of the previous one.
    let ultimo = p.elems().filter(|e| e.es("r")).last().and_then(|r| r.hijo("rPr")).cloned();
    let fin_rpr = match (ultimo, p.hijo("endParaRPr")) {
        (Some(r), _) if !nuevo.elems().any(es_trozo) => {
            let mut c = a.copia(&r);
            c.nombre = nombre(pre, "endParaRPr").into();
            Some(c)
        }
        (_, Some(e)) => Some(a.copia(e)),
        _ => None,
    };
    if let Some(e) = fin_rpr {
        nuevo.hijos.push(Hijo::E(e));
    }
    if !p.elems().any(es_trozo) && p.hijo("endParaRPr").is_none() {
        if let Some(r) = nuevo.elems().find(|e| e.es("r")).and_then(|r| r.hijo("rPr")).cloned() {
            let mut c = a.copia(&r);
            c.nombre = nombre(pre, "endParaRPr").into();
            let f = final_de(&p);
            p.hijos.insert(f, Hijo::E(c));
        }
    }
    tx.hijos[k] = Hijo::E(p);
    tx.hijos.insert(k + 1, Hijo::E(nuevo));
    PosT { p: pos.p + 1, i: 0 }
}

/// Character format on a range. Without a range, it only counts in an empty paragraph.
pub(crate) fn formatear(a: &mut Arbol, tx: &mut Elem, desde: PosT, hasta: PosT, f: &FormatoT, pre: &str) {
    let (desde, hasta) = if desde <= hasta { (desde, hasta) } else { (hasta, desde) };
    for pi in desde.p..=hasta.p {
        let Some(p) = par_mut(tx, pi) else { break };
        let mut p2 = p.clone();
        let n = largo_hijo_total(&p2);
        let i0 = if pi == desde.p { desde.i.min(n) } else { 0 };
        let i1 = if pi == hasta.p { hasta.i.min(n) } else { n };
        if i0 < i1 {
            aislar(a, &mut p2, i1);
            aislar(a, &mut p2, i0);
            let dentro: Vec<usize> = tramos(&p2).into_iter().filter(|(_, s, e)| *s >= i0 && *e <= i1 && e > s).map(|t| t.0).collect();
            for k in dentro {
                let Some(x) = elem_mut(&mut p2, k).filter(|x| x.es("r") || x.es("fld")) else { continue };
                if x.hijo("rPr").is_none() {
                    let r = a.nuevo(&nombre(pre, "rPr"));
                    x.hijos.insert(0, Hijo::E(r));
                }
                let mut r = x.hijo("rPr").cloned().expect("rPr");
                aplicar(a, &mut r, f, pre);
                *x.hijo_mut("rPr").expect("rPr") = r;
            }
        }
        // The same for what is typed at the end.
        if i1 == n && (i0 < i1 || n == 0) {
            if p2.hijo("endParaRPr").is_none() {
                let mut e = a.nuevo(&nombre(pre, "endParaRPr"));
                e.poner_atr("lang", "es-ES");
                let k = final_de(&p2);
                p2.hijos.insert(k, Hijo::E(e));
            }
            let mut r = p2.hijo("endParaRPr").cloned().expect("fin");
            aplicar(a, &mut r, f, pre);
            *p2.hijo_mut("endParaRPr").expect("fin") = r;
        }
        *par_mut(tx, pi).expect("párrafo") = p2;
    }
}

/// Format of the paragraphs of a range. `nivel` and `vineta` are what is shown now.
pub(crate) fn parrafos_con(a: &mut Arbol, tx: &mut Elem, desde: usize, hasta: usize, f: FormatoP, actual: &[(usize, u8)], pre: &str) {
    for pi in desde.min(hasta)..=hasta.max(desde) {
        let Some(p) = par_mut(tx, pi) else { break };
        let mut p2 = p.clone();
        if p2.hijo("pPr").is_none() {
            let e = a.nuevo(&nombre(pre, "pPr"));
            let k = p2.hijos.iter().position(|h| matches!(h, Hijo::E(_))).unwrap_or(p2.hijos.len());
            p2.hijos.insert(k, Hijo::E(e));
        }
        let mut ppr = p2.hijo("pPr").cloned().expect("pPr");
        let (nivel, vin) = actual.get(pi - desde.min(hasta)).copied().unwrap_or((0, 0));
        match f {
            FormatoP::Alin(k) => ppr.poner_atr("algn", ["l", "ctr", "r", "just"][k as usize % 4]),
            FormatoP::Nivel(d) => {
                let n = (nivel as i32 + d).clamp(0, 8);
                if n == 0 {
                    ppr.quitar_atr("lvl");
                } else {
                    ppr.poner_atr("lvl", &n.to_string());
                }
                // An indent of the previous level's own no longer applies.
                if ppr.atr("marL").is_some() && vin > 0 {
                    ppr.poner_atr("marL", &(342_900 + 457_200 * n as i64).to_string());
                }
            }
            FormatoP::Vineta(k) => {
                for v in VINETAS {
                    ppr.quitar(v);
                }
                let nuevos: Vec<Elem> = match k {
                    0 => {
                        ppr.poner_atr("marL", "0");
                        ppr.poner_atr("indent", "0");
                        vec![a.nuevo(&nombre(pre, "buNone"))]
                    }
                    _ => {
                        let m = 342_900 + 457_200 * nivel as i64;
                        ppr.poner_atr("marL", &m.to_string());
                        ppr.poner_atr("indent", "-342900");
                        if k == 2 {
                            let mut n = a.nuevo(&nombre(pre, "buAutoNum"));
                            n.poner_atr("type", "arabicPeriod");
                            vec![n]
                        } else {
                            let mut fu = a.nuevo(&nombre(pre, "buFont"));
                            fu.poner_atr("typeface", "Arial");
                            let mut c = a.nuevo(&nombre(pre, "buChar"));
                            c.poner_atr("char", "•");
                            vec![fu, c]
                        }
                    }
                };
                for n in nuevos {
                    insertar(&mut ppr, n, ORDEN_PPR);
                }
            }
        }
        *p2.hijo_mut("pPr").expect("pPr") = ppr;
        *par_mut(tx, pi).expect("párrafo") = p2;
    }
}

/// The text between two positions, with line breaks between paragraphs.
pub fn texto_entre(tx: &Elem, desde: PosT, hasta: PosT) -> String {
    let (desde, hasta) = if desde <= hasta { (desde, hasta) } else { (hasta, desde) };
    let mut o = String::new();
    for (k, p) in tx.elems().filter(|e| e.es("p")).enumerate().skip(desde.p).take(hasta.p + 1 - desde.p) {
        let s = logico(p);
        let a = if k == desde.p { corte(&s, desde.i) } else { 0 };
        let b = if k == hasta.p { corte(&s, hasta.i) } else { s.len() };
        if k > desde.p {
            o.push('\n');
        }
        o.push_str(&s[a..b.max(a)]);
    }
    o
}
#[cfg(test)]
pub fn texto(tx: &Elem) -> String {
    let n = num_parrafos(tx);
    texto_entre(tx, PosT::default(), PosT { p: n.saturating_sub(1), i: usize::MAX })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn cuerpo(s: &str) -> Arbol {
        Arbol::leer(format!("<p:txBody xmlns:p='p' xmlns:a='a'><a:bodyPr/><a:lstStyle/>{s}</p:txBody>").as_bytes()).unwrap()
    }
    fn xml(a: &Arbol) -> String {
        let s = String::from_utf8(a.escribir()).unwrap();
        s[s.find("<a:lstStyle/>").unwrap() + 13..s.len() - 11].to_string()
    }
    fn con(a: &mut Arbol, f: impl FnOnce(&mut Arbol, &mut Elem, &str) -> PosT) -> PosT {
        let id = a.raiz.id;
        con_cuerpo(a, id, f).unwrap()
    }
    const P: &str = "<a:p><a:r><a:rPr lang='es-ES' b='1'/><a:t>Hola </a:t></a:r><a:r><a:rPr lang='es-ES'/><a:t>mundo</a:t></a:r><a:endParaRPr lang='es-ES'/></a:p>";

    #[test]
    fn escribe_y_borra() {
        let mut a = cuerpo(P);
        let r = con(&mut a, |a, t, p| escribir(a, t, PosT { p: 0, i: 5 }, "gran ", &[], p));
        assert_eq!(r, PosT { p: 0, i: 10 });
        assert_eq!(texto(&a.raiz), "Hola gran mundo");
        // What is typed follows the run before it, in bold.
        assert!(xml(&a).contains("<a:t>Hola gran </a:t>"));
        con(&mut a, |a, t, p| borrar(a, t, PosT { p: 0, i: 3 }, PosT { p: 0, i: 12 }, p));
        assert_eq!(texto(&a.raiz), "Holndo");
        con(&mut a, |a, t, p| borrar(a, t, PosT { p: 0, i: 0 }, PosT { p: 0, i: 6 }, p));
        assert_eq!(texto(&a.raiz), "");
        assert_eq!(xml(&a), "<a:p><a:endParaRPr lang='es-ES'/></a:p>");
        con(&mut a, |a, t, p| escribir(a, t, PosT::default(), "Nuevo\nDos", &[FormatoT::Cursiva(true)], p));
        assert_eq!(texto(&a.raiz), "Nuevo\nDos");
        assert!(xml(&a).contains("<a:rPr lang=\"es-ES\" i=\"1\"/><a:t>Nuevo</a:t>"), "{}", xml(&a));
    }
    #[test]
    fn parte_y_une_parrafos() {
        let mut a = cuerpo(&P.replace("<a:p>", "<a:p><a:pPr algn='ctr'/>"));
        let r = con(&mut a, |a, t, p| partir(a, t, PosT { p: 0, i: 2 }, p));
        assert_eq!(r, PosT { p: 1, i: 0 });
        assert_eq!(texto(&a.raiz), "Ho\nla mundo");
        assert_eq!(xml(&a).matches("algn='ctr'").count(), 2, "{}", xml(&a));
        con(&mut a, |a, t, p| partir(a, t, PosT { p: 1, i: 8 }, p));
        assert_eq!(texto(&a.raiz), "Ho\nla mundo\n");
        let r = con(&mut a, |a, t, p| borrar(a, t, PosT { p: 0, i: 2 }, PosT { p: 1, i: 0 }, p));
        assert_eq!((r, texto(&a.raiz)), (PosT { p: 0, i: 2 }, "Hola mundo\n".into()));
        con(&mut a, |a, t, p| borrar(a, t, PosT { p: 0, i: 1 }, PosT { p: 1, i: 0 }, p));
        assert_eq!(texto(&a.raiz), "H");
        assert_eq!(num_parrafos(&a.raiz), 1);
    }
    #[test]
    fn formato_por_tramos() {
        let mut a = cuerpo(P);
        con(&mut a, |a, t, p| {
            formatear(a, t, PosT { p: 0, i: 2 }, PosT { p: 0, i: 7 }, &FormatoT::Color(Some(0xFF0000)), p);
            PosT::default()
        });
        assert_eq!(texto(&a.raiz), "Hola mundo");
        let s = xml(&a);
        assert!(s.contains("<a:t>Ho</a:t>") && s.contains("<a:t>la </a:t>") && s.contains("<a:t>mu</a:t>") && s.contains("<a:t>ndo</a:t>"), "{s}");
        assert_eq!(s.matches("FF0000").count(), 2, "{s}");
        con(&mut a, |a, t, p| {
            formatear(a, t, PosT { p: 0, i: 0 }, PosT { p: 0, i: 10 }, &FormatoT::Tam(32.), p);
            parrafos_con(a, t, 0, 0, FormatoP::Vineta(1), &[(0, 0)], p);
            parrafos_con(a, t, 0, 0, FormatoP::Alin(1), &[(0, 1)], p);
            PosT::default()
        });
        let s = xml(&a);
        assert_eq!(s.matches("sz=\"3200\"").count(), 5, "también el final: {s}");
        assert!(s.starts_with("<a:p><a:pPr marL=\"342900\" indent=\"-342900\" algn=\"ctr\"><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/></a:pPr>"), "{s}");
        assert_eq!(texto_entre(&a.raiz, PosT { p: 0, i: 3 }, PosT { p: 0, i: 6 }), "a m");
    }
    #[test]
    fn saltos_y_campos_cuentan() {
        let mut a = cuerpo("<a:p><a:r><a:t>uno</a:t></a:r><a:br/><a:fld type='slidenum'><a:t>7</a:t></a:fld></a:p>");
        assert_eq!(texto(&a.raiz), "uno\n7");
        con(&mut a, |a, t, p| escribir(a, t, PosT { p: 0, i: 4 }, "n.º ", &[], p));
        assert_eq!(texto(&a.raiz), "uno\nn.º 7");
        con(&mut a, |a, t, p| borrar(a, t, PosT { p: 0, i: 2 }, PosT { p: 0, i: 5 }, p));
        assert_eq!(texto(&a.raiz), "un.º 7");
        // Garbage: out-of-place positions break nothing.
        con(&mut a, |a, t, p| escribir(a, t, PosT { p: 9, i: 99 }, "x", &[], p));
        con(&mut a, |a, t, p| borrar(a, t, PosT { p: 0, i: 99 }, PosT { p: 5, i: 0 }, p));
        con(&mut a, |a, t, p| partir(a, t, PosT { p: 0, i: 999 }, p));
    }
}
