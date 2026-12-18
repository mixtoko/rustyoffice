//! Click animations: the common entrance, emphasis, exit and motion path effects are read for the
//! slideshow and can be added from the editor, starting on click, with the previous effect or
//! after it; deleting shapes drops the effects that pointed at them, because PowerPoint reports
//! as damaged a file that animates missing shapes.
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
    /// Emphasis: grows a little and back.
    Pulso,
    /// Emphasis: one full turn.
    Girar,
    /// Motion path in a straight line, in thousandths of the slide's width and height.
    Trayecto(i16, i16),
}
impl Efecto {
    /// Emphasis and motion paths: they do not show or hide the shape.
    pub fn enfasis(self) -> bool {
        matches!(self, Efecto::Pulso | Efecto::Girar | Efecto::Trayecto(..))
    }
    fn clase(self, salida: bool) -> &'static str {
        match self {
            Efecto::Pulso | Efecto::Girar => "emph",
            Efecto::Trayecto(..) => "path",
            _ if salida => "exit",
            _ => "entr",
        }
    }
}
/// When an effect starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inicio {
    #[default]
    Clic,
    ConAnterior,
    TrasAnterior,
}
/// One shape's effect within a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animo {
    /// Top-level shape tree id.
    pub id: u32,
    pub efecto: Efecto,
    /// Exit instead of entrance.
    pub salida: bool,
    pub inicio: Inicio,
    /// Within its click, how many "after previous" waits come before it.
    pub fase: u8,
    /// When it starts, in milliseconds from its click, and how long it lasts.
    pub ini_ms: u32,
    pub dur_ms: u32,
}
/// What happens on each click.
pub type Pasos = Vec<Vec<Animo>>;

/// Effects offered in the editor: name, effect.
pub const EFECTOS: [(&str, Efecto); 5] = [("Aparecer", Efecto::Aparecer), ("Desvanecer", Efecto::Desvanecer), ("Volar", Efecto::Volar(Dir::Aba)), ("Barrido", Efecto::Barrido(Dir::Izq)), ("Zoom", Efecto::Zoom)];
/// Emphasis and motion paths offered in the editor.
pub const ENFASIS: [(&str, Efecto); 6] = [
    ("Pulso", Efecto::Pulso),
    ("Girar", Efecto::Girar),
    ("Trayectoria a la derecha", Efecto::Trayecto(250, 0)),
    ("Trayectoria a la izquierda", Efecto::Trayecto(-250, 0)),
    ("Trayectoria hacia abajo", Efecto::Trayecto(0, 250)),
    ("Trayectoria hacia arriba", Efecto::Trayecto(0, -250)),
];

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
/// End point of a motion path (`M 0 0 L 0.25 0 E`), in thousandths of the slide.
fn fin_de_camino(d: &str) -> Option<(i16, i16)> {
    let n: Vec<f32> = d.split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse::<f32>().ok()).filter(|x| x.is_finite()).collect();
    let (x, y) = (n.get(n.len().checked_sub(2)?)?, n.last()?);
    let c = |v: f32| (v * 1000.).round().clamp(-30000., 30000.) as i16;
    Some((c(*x), c(*y)))
}
/// The effect of a preset, or `None` for what is not one of ours.
pub(crate) fn efecto_de(c: &Elem) -> Option<(Efecto, bool)> {
    let salida = match c.atr("presetClass").as_deref() {
        Some("entr") => false,
        Some("exit") => true,
        Some("emph") => {
            // By what it does: a turn, or else a pulse (its look in the show).
            let mut gira = false;
            c.recorrer(&mut |e| gira |= e.es("animRot"));
            return Some((if gira { Efecto::Girar } else { Efecto::Pulso }, false));
        }
        Some("path") => {
            let mut fin = None;
            c.recorrer(&mut |e| {
                if fin.is_none() && e.es("animMotion") {
                    fin = e.atr("path").and_then(|d| fin_de_camino(&d));
                }
            });
            return fin.map(|(x, y)| (Efecto::Trayecto(x, y), false));
        }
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
pub(crate) fn formas(raiz: &Elem) -> BTreeMap<String, u32> {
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

pub(crate) fn spids(e: &Elem) -> Vec<String> {
    let mut v = vec![];
    e.recorrer(&mut |x| {
        if x.es("spTgt") {
            v.extend(x.atr("spid"));
        }
    });
    v
}

/// Main sequence: the one that advances on clicks.
pub(crate) fn principal(raiz: &Elem) -> Option<&Elem> {
    let mut r = None;
    raiz.hijo("timing")?.recorrer(&mut |e| {
        if r.is_none() && e.es("seq") && e.hijo("cTn").is_some_and(|c| c.atr("nodeType").as_deref() == Some("mainSeq")) {
            r = Some(e);
        }
    });
    r
}

/// Effects in click order.
pub fn efectos(raiz: &Elem) -> Pasos {
    let Some(seq) = principal(raiz) else { return vec![] };
    let mapa = formas(raiz);
    let Some(lista) = seq.hijo("cTn").and_then(|c| c.hijo("childTnLst")) else { return vec![] };
    let mut vistas = BTreeSet::new();
    let mut pasos = vec![];
    for clic in lista.elems().filter(|e| e.es("par")).take(MAX_PASOS) {
        let mut paso = vec![];
        let mut fase = 0u8;
        // Groups of the click, each starting at its own delay; a click without them is one group.
        let grupos: Vec<&Elem> = hijos_de(clic).map(|l| hijos_par(l).collect()).filter(|v: &Vec<&Elem>| !v.is_empty()).unwrap_or_else(|| vec![clic]);
        for g in grupos {
            let base = if std::ptr::eq(g, clic) { 0 } else { retraso(g) };
            g.recorrer(&mut |e| {
                let Some(c) = e.hijo("cTn").filter(|_| e.es("par")) else { return };
                let Some((efecto, salida)) = efecto_de(c) else { return };
                let inicio = match c.atr("nodeType").as_deref() {
                    Some("withEffect") => Inicio::ConAnterior,
                    Some("afterEffect") => Inicio::TrasAnterior,
                    _ => Inicio::Clic,
                };
                if inicio == Inicio::TrasAnterior && !paso.is_empty() {
                    fase = fase.saturating_add(1).min(20);
                }
                let ini_ms = if std::ptr::eq(e, g) { base } else { base.saturating_add(retraso(e)) };
                let dur_ms = duracion(e);
                for s in spids(e) {
                    if let Some(id) = mapa.get(&s) {
                        // One entrance and one exit per shape: later ones would contradict them.
                        if efecto.enfasis() || vistas.insert((*id, salida)) {
                            paso.push(Animo { id: *id, efecto, salida, inicio, fase, ini_ms, dur_ms });
                        }
                    }
                }
            });
        }
        if !paso.is_empty() {
            pasos.push(paso);
        }
    }
    pasos
}

/// Delay of a timing node (`par` or `cTn` holder), in milliseconds, if it is a number.
pub(crate) fn retraso(par: &Elem) -> u32 {
    par.hijo("cTn").and_then(|c| c.hijo("stCondLst")).and_then(|c| c.hijo("cond")).and_then(|c| c.atr("delay")).and_then(|d| d.parse::<u32>().ok()).unwrap_or(0).min(600_000)
}
/// How long an effect lasts once started: its longest behaviour (twice if it goes back).
pub(crate) fn duracion(ef: &Elem) -> u32 {
    let Some(l) = ef.hijo("cTn").and_then(|c| c.hijo("childTnLst")) else { return 0 };
    let num = |e: &Elem, k: &str| e.atr(k).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0).min(600_000);
    let mut fin = 0u32;
    l.recorrer(&mut |e| {
        if e.es("cTn") {
            let d = num(e, "dur") * if e.atr("autoRev").as_deref() == Some("1") { 2 } else { 1 };
            let r = e.hijo("stCondLst").and_then(|c| c.hijo("cond")).map_or(0, |c| num(c, "delay"));
            fin = fin.max(d + r);
        }
    });
    fin
}

/// Whether a shape is visible after `clic` clicks of these steps.
pub fn visible(pasos: &Pasos, id: u32, clic: usize) -> bool {
    pasos.iter().enumerate().all(|(j, p)| p.iter().filter(|a| a.id == id && !a.efecto.enfasis()).all(|a| if a.salida { j >= clic } else { j < clic }))
}
/// Where the motion paths of the first `clic` clicks have taken a shape, in thousandths.
pub fn desplazamiento(pasos: &Pasos, id: u32, clic: usize) -> (i32, i32) {
    let mut d = (0, 0);
    for a in pasos.iter().take(clic).flatten().filter(|a| a.id == id) {
        if let Efecto::Trayecto(x, y) = a.efecto {
            d = (d.0 + x as i32, d.1 + y as i32);
        }
    }
    d
}

/// XML of one click with one effect per shape. `ids`: `cNvPr` ids; `n`: first free `cTn` id.
pub(crate) fn clic_xml(p: &str, ids: &[String], efecto: Efecto, salida: bool, n: &mut u32) -> String {
    let mut sig = || {
        *n += 1;
        *n - 1
    };
    let (raiz, grupo) = (sig(), sig());
    let mut dentro = String::new();
    let clase = efecto.clase(salida);
    let vis = if salida { "hidden" } else { "visible" };
    let (preset, sub) = match efecto {
        Efecto::Pulso => (26, 0),
        Efecto::Girar => (8, 0),
        Efecto::Trayecto(..) => (42, 0),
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
            Efecto::Pulso => format!("<{p}:animScale><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"250\" autoRev=\"1\" fill=\"hold\"/>{tgt}</{p}:cBhvr><{p}:by x=\"105000\" y=\"105000\"/></{p}:animScale>", sig()),
            Efecto::Girar => format!("<{p}:animRot by=\"21600000\"><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"2000\" fill=\"hold\"/>{tgt}<{p}:attrNameLst><{p}:attrName>r</{p}:attrName></{p}:attrNameLst></{p}:cBhvr></{p}:animRot>", sig()),
            Efecto::Trayecto(x, y) => format!(
                "<{p}:animMotion origin=\"layout\" path=\"M 0 0 L {} {} E\" pathEditMode=\"relative\" ptsTypes=\"\"><{p}:cBhvr><{p}:cTn id=\"{}\" dur=\"2000\" fill=\"hold\"/>{tgt}<{p}:attrNameLst><{p}:attrName>ppt_x</{p}:attrName><{p}:attrName>ppt_y</{p}:attrName></{p}:attrNameLst></{p}:cBhvr><{p}:rCtr x=\"{}\" y=\"{}\"/></{p}:animMotion>",
                x as f32 / 1000.,
                y as f32 / 1000.,
                sig(),
                x as i32 * 50,
                y as i32 * 50
            ),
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
                // The filter names the side it comes from, as PowerPoint and LibreOffice read it.
                let f = match d {
                    Dir::Izq => "wipe(left)",
                    Dir::Der => "wipe(right)",
                    Dir::Arr => "wipe(up)",
                    Dir::Aba => "wipe(down)",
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
        let grp = match clase {
            "entr" => 0,
            "exit" => 1,
            "emph" => 2,
            _ => 3,
        };
        dentro += &format!("<{p}:par><{p}:cTn id=\"{}\" presetID=\"{preset}\" presetClass=\"{clase}\" presetSubtype=\"{sub}\" fill=\"hold\" grpId=\"{grp}\" nodeType=\"{tipo}\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst>{cuerpo}</{p}:childTnLst></{p}:cTn></{p}:par>", sig());
    }
    format!("<{p}:par><{p}:cTn id=\"{raiz}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"indefinite\"/></{p}:stCondLst><{p}:childTnLst><{p}:par><{p}:cTn id=\"{grupo}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst>{dentro}</{p}:childTnLst></{p}:cTn></{p}:par></{p}:childTnLst></{p}:cTn></{p}:par>")
}

/// Adds a click at the end of the main sequence that brings in (or takes out, or emphasises)
/// these shapes, replacing the entrance (or exit) they already had.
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
    // A shape comes in and goes out once; emphasis and paths add up.
    if !efecto.enfasis() {
        quitar_clase(&mut a.raiz, &quitar, Some(efecto.clase(salida)));
    }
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
    let grp = match efecto.clase(salida) {
        "entr" => "0",
        "exit" => "1",
        "emph" => "2",
        _ => "3",
    };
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

/// Changes when the last effect of a shape starts: on its own click, with the effect before it
/// or after it. Joining the previous effect moves it to the end of that click.
pub(crate) fn poner_inicio(a: &mut Arbol, forma: u32, inicio: Inicio) -> Result<(), String> {
    let p = a.raiz.prefijo().to_string();
    let t = a.raiz.hijo("cSld").and_then(|c| c.hijo("spTree")).ok_or("diapositiva sin formas")?;
    let cid = ids_de(t, &[forma]);
    let mut n = 1u32;
    a.raiz.hijo("timing").ok_or("esa forma no tiene animación")?.recorrer(&mut |e| {
        if e.es("cTn") {
            n = n.max(e.atr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0) + 1);
        }
    });
    let lista = lista_principal(&mut a.raiz).ok_or("esta diapositiva tiene animaciones que aquí no se saben cambiar")?;
    // The last effect of the shape: click, group and effect positions.
    let mut sitio = None;
    for (k, clic) in hijos_par(lista).enumerate() {
        for (g, grupo) in hijos_de(clic).into_iter().flat_map(hijos_par).enumerate() {
            for (j, ef) in hijos_de(grupo).into_iter().flat_map(hijos_par).enumerate() {
                if ef.hijo("cTn").is_some_and(|c| c.atr("presetClass").is_some()) && spids(ef).iter().any(|s| cid.contains(s)) {
                    sitio = Some((k, g, j));
                }
            }
        }
    }
    let (k, g, j) = sitio.ok_or("esa forma no tiene animación")?;
    let primero = g == 0 && j == 0;
    if inicio != Inicio::Clic && primero && k == 0 {
        return Err("es el primer efecto: no hay otro antes".into());
    }
    // Take it out, and whatever is left empty.
    let ef = {
        let clic = nth_par_mut(lista, k).ok_or("no se puede")?;
        let grupo = nth_par_mut(hijos_de_mut(clic).ok_or("no se puede")?, g).ok_or("no se puede")?;
        let l = hijos_de_mut(grupo).ok_or("no se puede")?;
        quitar_par(l, j).ok_or("no se puede")?
    };
    let clic = nth_par_mut(lista, k).ok_or("no se puede")?;
    let grupos = hijos_de_mut(clic).ok_or("no se puede")?;
    if nth_par_mut(grupos, g).and_then(hijos_de_mut).is_some_and(|l| hijos_par(l).next().is_none()) {
        quitar_par(grupos, g);
    }
    let clic_vacio = hijos_par(grupos).next().is_none();
    if clic_vacio {
        quitar_par(lista, k);
    }
    let tipo = match inicio {
        Inicio::Clic => "clickEffect",
        Inicio::ConAnterior => "withEffect",
        Inicio::TrasAnterior => "afterEffect",
    };
    let mut ef = ef;
    if let Some(c) = ef.hijo_mut("cTn") {
        c.poner_atr("nodeType", tipo);
    }
    let mut sig = || {
        n += 1;
        n - 1
    };
    match inicio {
        Inicio::Clic => {
            let destino = if clic_vacio { k } else { k + 1 };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"indefinite\"/></{p}:stCondLst><{p}:childTnLst><{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par></{p}:childTnLst></{p}:cTn></{p}:par>", sig(), sig());
            let mut nuevo = a.de_texto(&s);
            meter_en_grupo(&mut nuevo, ef);
            let lista = lista_principal(&mut a.raiz).ok_or("no se puede")?;
            insertar_par(lista, destino, nuevo);
        }
        Inicio::ConAnterior | Inicio::TrasAnterior => {
            // The click before it: the previous one if it opened its own click.
            let destino = if primero { k - 1 } else { k };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par>", sig());
            let mut grupo_nuevo = a.de_texto(&s);
            let lista = lista_principal(&mut a.raiz).ok_or("no se puede")?;
            let clic = nth_par_mut(lista, destino).ok_or("no se puede")?;
            let grupos = hijos_de_mut(clic).ok_or("no se puede")?;
            let ultimo = hijos_par(grupos).count().checked_sub(1);
            match (inicio, ultimo) {
                (Inicio::ConAnterior, Some(u)) => {
                    let l = nth_par_mut(grupos, u).and_then(hijos_de_mut).ok_or("no se puede")?;
                    l.hijos.push(Hijo::E(ef));
                }
                _ => {
                    // After the previous group ends.
                    let fin = ultimo.and_then(|u| nth_par_mut(grupos, u)).map_or(0, |g| fin_de_grupo(g));
                    if let Some(c) = grupo_nuevo.hijo_mut("cTn").and_then(|c| c.hijo_mut("stCondLst")).and_then(|c| c.hijo_mut("cond")) {
                        c.poner_atr("delay", &fin.to_string());
                    }
                    meter_en_grupo(&mut grupo_nuevo, ef);
                    // Wrapped in the group directly: `meter_en_grupo` expects a click.
                    grupos.hijos.push(Hijo::E(grupo_nuevo));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn lista_principal(raiz: &mut Elem) -> Option<&mut Elem> {
    let id = principal(raiz)?.hijo("cTn")?.hijo("childTnLst")?.id;
    let c = raiz.camino(id)?;
    raiz.en_mut(&c)
}
pub(crate) fn hijos_par(l: &Elem) -> impl Iterator<Item = &Elem> {
    l.elems().filter(|e| e.es("par"))
}
pub(crate) fn hijos_de(par: &Elem) -> Option<&Elem> {
    par.hijo("cTn")?.hijo("childTnLst")
}
pub(crate) fn hijos_de_mut(par: &mut Elem) -> Option<&mut Elem> {
    par.hijo_mut("cTn")?.hijo_mut("childTnLst")
}
pub(crate) fn nth_par_mut(l: &mut Elem, k: usize) -> Option<&mut Elem> {
    l.elems_mut().filter(|e| e.es("par")).nth(k)
}
/// Takes out the `k`-th `par` of a list.
pub(crate) fn quitar_par(l: &mut Elem, k: usize) -> Option<Elem> {
    let pos = l.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(e) if e.es("par"))).nth(k)?.0;
    match l.hijos.remove(pos) {
        Hijo::E(e) => Some(e),
        _ => None,
    }
}
/// Puts a `par` so that it becomes the `k`-th of the list (or the last).
pub(crate) fn insertar_par(l: &mut Elem, k: usize, e: Elem) {
    let pos = l.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(e) if e.es("par"))).nth(k).map_or(l.hijos.len(), |x| x.0);
    l.hijos.insert(pos, Hijo::E(e));
}
/// Puts an effect into the innermost empty list of a new click or group.
pub(crate) fn meter_en_grupo(nuevo: &mut Elem, ef: Elem) {
    let mut ef = Some(ef);
    nuevo.recorrer_mut(&mut |e| {
        if ef.is_some() && e.es("childTnLst") && e.elems().next().is_none() {
            e.hijos.extend(ef.take().map(Hijo::E));
        }
    });
}
/// When a group of effects ends, in milliseconds from its click: its delay and its longest
/// behaviour (twice if it goes back).
pub(crate) fn fin_de_grupo(g: &Elem) -> u32 {
    let num = |e: &Elem, k: &str| e.atr(k).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    let retraso = g.hijo("cTn").and_then(|c| c.hijo("stCondLst")).and_then(|c| c.hijo("cond")).map_or(0, |c| num(c, "delay"));
    let mut fin = 0u32;
    g.recorrer(&mut |e| {
        if e.es("cTn") {
            let d = num(e, "dur").min(600_000) * if e.atr("autoRev").as_deref() == Some("1") { 2 } else { 1 };
            let r = e.hijo("stCondLst").and_then(|c| c.hijo("cond")).map_or(0, |c| num(c, "delay")).min(600_000);
            fin = fin.max(d + r);
        }
    });
    retraso.saturating_add(fin)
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
        let a0 = Animo { id: ids[0], efecto: Efecto::Aparecer, salida: false, inicio: Inicio::Clic, fase: 0, ini_ms: 0, dur_ms: 0 };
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
        assert_eq!(p[0], vec![Animo { id: ids[0], efecto: Efecto::Volar(Dir::Aba), salida: false, inicio: Inicio::Clic, fase: 0, ini_ms: 0, dur_ms: 500 }]);
        assert_eq!(p[1][0].efecto, Efecto::Zoom);
        assert_eq!(p[2], vec![Animo { id: ids[0], efecto: Efecto::Barrido(Dir::Izq), salida: true, inicio: Inicio::Clic, fase: 0, ini_ms: 0, dur_ms: 500 }]);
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

    fn sin_timing() -> (Arbol, Vec<u32>) {
        let mut a = Arbol::leer(DIAPO.as_bytes()).unwrap();
        a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("timing")));
        let t = a.raiz.hijo("cSld").unwrap().hijo("spTree").unwrap();
        let ids: Vec<u32> = t.elems().filter(|e| e.es("sp")).map(|e| e.id).collect();
        (a, ids)
    }
    fn ctn_unicos(a: &Arbol) {
        let x = String::from_utf8(a.escribir()).unwrap();
        let mut vistos = BTreeSet::new();
        for t in x.split("<p:cTn id=\"").skip(1) {
            assert!(vistos.insert(t.split('"').next().unwrap().to_string()), "repeated cTn id in {x}");
        }
    }

    #[test]
    fn enfasis_y_trayectorias() {
        let (mut a, ids) = sin_timing();
        anadir(&mut a, &[ids[0]], Efecto::Aparecer, false).unwrap();
        anadir(&mut a, &[ids[0]], Efecto::Pulso, false).unwrap();
        anadir(&mut a, &[ids[0]], Efecto::Girar, false).unwrap();
        anadir(&mut a, &[ids[1]], Efecto::Trayecto(250, -100), false).unwrap();
        let p = efectos(&a.raiz);
        let e: Vec<Efecto> = p.iter().flatten().map(|x| x.efecto).collect();
        assert_eq!(e, [Efecto::Aparecer, Efecto::Pulso, Efecto::Girar, Efecto::Trayecto(250, -100)]);
        // Emphasis does not hide or show; the path moves the shape from its click on.
        assert!(visible(&p, ids[0], 1) && visible(&p, ids[0], 3));
        assert!(visible(&p, ids[1], 0));
        assert_eq!(desplazamiento(&p, ids[1], 3), (0, 0));
        assert_eq!(desplazamiento(&p, ids[1], 4), (250, -100));
        let x = String::from_utf8(a.escribir()).unwrap();
        assert!(x.contains("presetClass=\"emph\"") && x.contains("<p:animRot by=\"21600000\"") && x.contains("path=\"M 0 0 L 0.25 -0.1 E\""), "{x}");
        ctn_unicos(&a);
    }

    #[test]
    fn con_la_anterior_y_despues_de_la_anterior() {
        let (mut a, ids) = sin_timing();
        anadir(&mut a, &[ids[0]], Efecto::Desvanecer, false).unwrap();
        anadir(&mut a, &[ids[1]], Efecto::Volar(Dir::Izq), false).unwrap();
        assert!(poner_inicio(&mut a, ids[0], Inicio::ConAnterior).is_err(), "the first has nothing before it");
        poner_inicio(&mut a, ids[1], Inicio::ConAnterior).unwrap();
        let p = efectos(&a.raiz);
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!((p[0][1].id, p[0][1].inicio, p[0][1].fase), (ids[1], Inicio::ConAnterior, 0));
        poner_inicio(&mut a, ids[1], Inicio::TrasAnterior).unwrap();
        let p = efectos(&a.raiz);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0][1].inicio, p[0][1].fase, p[0][1].ini_ms, p[0][1].dur_ms), (Inicio::TrasAnterior, 1, 500, 500));
        let x = String::from_utf8(a.escribir()).unwrap();
        assert!(x.contains("<p:cond delay=\"500\"/>") && x.contains("nodeType=\"afterEffect\""), "starts when the fade ends: {x}");
        // Back to its own click.
        poner_inicio(&mut a, ids[1], Inicio::Clic).unwrap();
        let p = efectos(&a.raiz);
        assert_eq!(p.len(), 2);
        assert_eq!(p[1][0].inicio, Inicio::Clic);
        ctn_unicos(&a);
        // Removing the shape that was alone in its click leaves no empty click.
        quitar(&mut a, &[ids[1]]);
        assert_eq!(efectos(&a.raiz).len(), 1);
    }
}
