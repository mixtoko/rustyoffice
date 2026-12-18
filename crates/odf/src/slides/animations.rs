//! Object animations of a slide's main sequence, between PPTX (`p:timing`) and ODP (SMIL
//! `anim:` nodes): the common entrance and exit effects, pulse and spin, straight motion paths,
//! each with its start (on click, with or after the previous one), delay and duration. Effects
//! that are not one of these become the closest one, with a warning.
use super::dom::El;
use ooxml::xml::Nodo;
use std::collections::HashMap;
use std::fmt::Write;

/// At most this many effects per slide.
const MAX: usize = 2000;
/// Longest delay or duration kept, in milliseconds.
const MAX_MS: u32 = 600_000;

/// Side an effect comes from (or goes to).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Appear,
    Fade,
    Fly(Side),
    Wipe(Side),
    Zoom,
    Pulse,
    Spin,
    /// Straight motion path to this point, in thousandths of the slide's width and height.
    Path(i32, i32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Click,
    With,
    After,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anim {
    /// Model id of the shape (`Forma::id`).
    pub target: u32,
    pub kind: Kind,
    pub exit: bool,
    pub start: Start,
    pub delay_ms: u32,
    pub dur_ms: u32,
}
impl Kind {
    fn emphasis(self) -> bool {
        matches!(self, Kind::Pulse | Kind::Spin | Kind::Path(..))
    }
}

/// End point of a path (`M 0 0 L 0.25 0 E`), in thousandths.
fn path_end(d: &str) -> Option<(i32, i32)> {
    let n: Vec<f64> = d.split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse::<f64>().ok()).filter(|x| x.is_finite()).collect();
    let (x, y) = (n.get(n.len().checked_sub(2)?)?, n.last()?);
    let c = |v: f64| (v * 1000.).round().clamp(-30000., 30000.) as i32;
    Some((c(*x), c(*y)))
}
fn ms(v: f64) -> u32 {
    v.clamp(0., MAX_MS as f64) as u32
}

// ---------- PPTX ----------

fn ctn_delay(par: &Nodo) -> u32 {
    par.hijo("cTn").and_then(|c| c.ruta(&["stCondLst", "cond"])).and_then(|c| c.num::<f64>("delay")).map_or(0, ms)
}
/// Longest behaviour of an effect, twice if it goes back.
fn pptx_duration(ef: &Nodo) -> u32 {
    let mut fin = 0u32;
    if let Some(l) = ef.ruta(&["cTn", "childTnLst"]) {
        l.recorrer(&mut |e| {
            if e.es("cTn") {
                let d = e.num::<f64>("dur").map_or(0, ms) * if e.atr("autoRev") == Some("1") { 2 } else { 1 };
                let r = e.ruta(&["stCondLst", "cond"]).and_then(|c| c.num::<f64>("delay")).map_or(0, ms);
                fin = fin.max(d.saturating_add(r));
            }
        });
    }
    fin.min(MAX_MS)
}
fn pptx_side(sub: Option<u32>, default: Side) -> Side {
    match sub {
        Some(1) => Side::Top,
        Some(2) => Side::Right,
        Some(4) => Side::Bottom,
        Some(8) => Side::Left,
        _ => default,
    }
}
/// The kind of a PowerPoint effect (its `cTn`), whether it is an exit and whether it is exact.
fn pptx_kind(c: &Nodo) -> Option<(Kind, bool, bool)> {
    let exit = match c.atr("presetClass") {
        Some("entr") => false,
        Some("exit") => true,
        Some("emph") => {
            let mut gira = false;
            c.recorrer(&mut |e| gira |= e.es("animRot"));
            let exacta = matches!(c.num::<u32>("presetID"), Some(8 | 26));
            return Some((if gira { Kind::Spin } else { Kind::Pulse }, false, exacta));
        }
        Some("path") => {
            let mut fin = None;
            c.recorrer(&mut |e| {
                if fin.is_none() && e.es("animMotion") {
                    fin = e.atr("path").and_then(path_end);
                }
            });
            return fin.map(|(x, y)| (Kind::Path(x, y), false, true));
        }
        _ => return None,
    };
    let sub = c.num::<u32>("presetSubtype");
    Some(match c.num::<u32>("presetID") {
        Some(1) => (Kind::Appear, exit, true),
        Some(10) => (Kind::Fade, exit, true),
        Some(2) => (Kind::Fly(pptx_side(sub, Side::Bottom)), exit, true),
        Some(7 | 12) => (Kind::Fly(pptx_side(sub, Side::Bottom)), exit, false),
        Some(22) => (Kind::Wipe(pptx_side(sub, Side::Bottom)), exit, true),
        Some(23 | 53) => (Kind::Zoom, exit, true),
        Some(31) => (Kind::Zoom, exit, false),
        Some(9 | 16 | 17 | 18 | 3 | 4 | 5 | 6 | 8 | 13 | 14 | 21 | 26) => (Kind::Fade, exit, false),
        _ => (Kind::Appear, exit, false),
    })
}

/// The main sequence of a PowerPoint slide; the flag says some effect was approximated or left out.
pub fn from_pptx(sld: &Nodo) -> (Vec<Anim>, bool) {
    let mut v = vec![];
    let mut aprox = false;
    let Some(t) = sld.hijo("timing") else { return (v, aprox) };
    let mut seqs = vec![];
    t.recorrer(&mut |e| {
        if e.es("seq") {
            seqs.push((e.hijo("cTn").and_then(|c| c.atr("nodeType")) == Some("mainSeq"), e));
        }
    });
    // Triggers and other sequences have no place here.
    aprox |= seqs.iter().any(|s| !s.0);
    let Some(lista) = seqs.iter().find(|s| s.0).and_then(|s| s.1.ruta(&["cTn", "childTnLst"])) else { return (v, aprox) };
    for (k, clic) in lista.todos("par").enumerate() {
        for (g, grupo) in clic.ruta(&["cTn", "childTnLst"]).into_iter().flat_map(|l| l.todos("par")).enumerate() {
            for (j, ef) in grupo.ruta(&["cTn", "childTnLst"]).into_iter().flat_map(|l| l.todos("par")).enumerate() {
                let Some(c) = ef.hijo("cTn") else { continue };
                let Some((kind, exit, exacta)) = pptx_kind(c) else {
                    aprox = true;
                    continue;
                };
                aprox |= !exacta;
                let start = match (k, g, j) {
                    (0, 0, 0) => match c.atr("nodeType") {
                        Some("withEffect") => Start::With,
                        Some("afterEffect") => Start::After,
                        _ => Start::Click,
                    },
                    (_, 0, 0) => Start::Click,
                    (_, _, 0) => Start::After,
                    _ => Start::With,
                };
                let mut target = None;
                ef.recorrer(&mut |e| {
                    if target.is_none() && e.es("spTgt") {
                        target = e.num::<u32>("spid");
                    }
                });
                let Some(target) = target else { continue };
                if v.len() < MAX {
                    v.push(Anim { target, kind, exit, start, delay_ms: ctn_delay(ef), dur_ms: pptx_duration(ef) });
                }
            }
        }
    }
    (v, aprox)
}

fn pptx_sub(s: Side) -> u32 {
    match s {
        Side::Top => 1,
        Side::Right => 2,
        Side::Bottom => 4,
        Side::Left => 8,
    }
}

/// One effect `par` of PowerPoint for shape `spid`.
fn pptx_effect(a: &Anim, spid: u32, tipo: &str, n: &mut u32) -> String {
    let mut sig = || {
        *n += 1;
        *n - 1
    };
    let dur = a.dur_ms.max(1);
    let tgt = format!("<p:tgtEl><p:spTgt spid=\"{spid}\"/></p:tgtEl>");
    let exit = a.exit && !a.kind.emphasis();
    let vis = if exit { "hidden" } else { "visible" };
    let set = |id: u32, delay: u32| format!("<p:set><p:cBhvr><p:cTn id=\"{id}\" dur=\"1\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{delay}\"/></p:stCondLst></p:cTn>{tgt}<p:attrNameLst><p:attrName>style.visibility</p:attrName></p:attrNameLst></p:cBhvr><p:to><p:strVal val=\"{vis}\"/></p:to></p:set>");
    let anim = |attr: &str, de: &str, al: &str, id: u32| format!("<p:anim calcmode=\"lin\" valueType=\"num\"><p:cBhvr additive=\"base\"><p:cTn id=\"{id}\" dur=\"{dur}\" fill=\"hold\"/>{tgt}<p:attrNameLst><p:attrName>{attr}</p:attrName></p:attrNameLst></p:cBhvr><p:tavLst><p:tav tm=\"0\"><p:val><p:strVal val=\"{de}\"/></p:val></p:tav><p:tav tm=\"100000\"><p:val><p:strVal val=\"{al}\"/></p:val></p:tav></p:tavLst></p:anim>");
    let filtro = |f: &str, id: u32| format!("<p:animEffect transition=\"{}\" filter=\"{f}\"><p:cBhvr><p:cTn id=\"{id}\" dur=\"{dur}\"/>{tgt}</p:cBhvr></p:animEffect>", if exit { "out" } else { "in" });
    // Exits hide the shape at the end, entrances show it at the start.
    let fin = if exit { dur.saturating_sub(1) } else { 0 };
    let envolver = |cuerpo: String, set: String| if exit { format!("{cuerpo}{set}") } else { format!("{set}{cuerpo}") };
    let (preset, sub, cuerpo) = match a.kind {
        Kind::Appear => (1, 0, set(sig(), 0)),
        Kind::Fade => {
            let f = filtro("fade", sig());
            (10, 0, envolver(f, set(sig(), fin)))
        }
        Kind::Fly(s) => {
            let fuera = match s {
                Side::Left => ("ppt_x", "0-#ppt_w/2"),
                Side::Right => ("ppt_x", "1+#ppt_w/2"),
                Side::Top => ("ppt_y", "0-#ppt_h/2"),
                Side::Bottom => ("ppt_y", "1+#ppt_h/2"),
            };
            let (otro, quieto) = if fuera.0 == "ppt_x" { ("ppt_y", "#ppt_y") } else { ("ppt_x", "#ppt_x") };
            let mio = format!("#{}", fuera.0);
            let (de, al) = if exit { (mio.as_str(), fuera.1) } else { (fuera.1, mio.as_str()) };
            let m = format!("{}{}", anim(fuera.0, de, al, sig()), anim(otro, quieto, quieto, sig()));
            (2, pptx_sub(s), envolver(m, set(sig(), fin)))
        }
        Kind::Wipe(s) => {
            let f = match s {
                Side::Left => "wipe(left)",
                Side::Right => "wipe(right)",
                Side::Top => "wipe(up)",
                Side::Bottom => "wipe(down)",
            };
            let f = filtro(f, sig());
            (22, pptx_sub(s), envolver(f, set(sig(), fin)))
        }
        Kind::Zoom => {
            let (w, h) = if exit { (("#ppt_w", "0"), ("#ppt_h", "0")) } else { (("0", "#ppt_w"), ("0", "#ppt_h")) };
            let m = format!("{}{}{}", anim("ppt_w", w.0, w.1, sig()), anim("ppt_h", h.0, h.1, sig()), filtro("fade", sig()));
            (53, 16, envolver(m, set(sig(), fin)))
        }
        Kind::Pulse => (26, 0, format!("<p:animScale><p:cBhvr><p:cTn id=\"{}\" dur=\"{}\" autoRev=\"1\" fill=\"hold\"/>{tgt}</p:cBhvr><p:by x=\"105000\" y=\"105000\"/></p:animScale>", sig(), (dur / 2).max(1))),
        Kind::Spin => (8, 0, format!("<p:animRot by=\"21600000\"><p:cBhvr><p:cTn id=\"{}\" dur=\"{dur}\" fill=\"hold\"/>{tgt}<p:attrNameLst><p:attrName>r</p:attrName></p:attrNameLst></p:cBhvr></p:animRot>", sig())),
        Kind::Path(x, y) => (
            42,
            0,
            format!(
                "<p:animMotion origin=\"layout\" path=\"M 0 0 L {} {} E\" pathEditMode=\"relative\" ptsTypes=\"\"><p:cBhvr><p:cTn id=\"{}\" dur=\"{dur}\" fill=\"hold\"/>{tgt}<p:attrNameLst><p:attrName>ppt_x</p:attrName><p:attrName>ppt_y</p:attrName></p:attrNameLst></p:cBhvr><p:rCtr x=\"{}\" y=\"{}\"/></p:animMotion>",
                x as f32 / 1000.,
                y as f32 / 1000.,
                sig(),
                x * 50,
                y * 50
            ),
        ),
    };
    let (clase, grp) = match a.kind {
        Kind::Pulse | Kind::Spin => ("emph", 2),
        Kind::Path(..) => ("path", 3),
        _ if exit => ("exit", 1),
        _ => ("entr", 0),
    };
    format!("<p:par><p:cTn id=\"{}\" presetID=\"{preset}\" presetClass=\"{clase}\" presetSubtype=\"{sub}\" fill=\"hold\" grpId=\"{grp}\" nodeType=\"{tipo}\"><p:stCondLst><p:cond delay=\"{}\"/></p:stCondLst><p:childTnLst>{cuerpo}</p:childTnLst></p:cTn></p:par>", sig(), a.delay_ms.min(MAX_MS))
}

/// When each effect of a list starts within its click: (new click, new group).
fn grouping(v: &[Anim]) -> Vec<(bool, bool)> {
    v.iter().enumerate().map(|(k, a)| {
        let clic = k == 0 || a.start == Start::Click;
        (clic, clic || a.start == Start::After)
    }).collect()
}

/// `p:timing` of a slide, with its shapes renamed by `ids` (model id to `cNvPr` id); empty if
/// there is nothing to animate.
pub fn to_pptx(v: &[Anim], ids: &HashMap<u32, u32>) -> String {
    let v: Vec<(Anim, u32)> = v.iter().filter_map(|a| Some((*a, *ids.get(&a.target)?))).take(MAX).collect();
    if v.is_empty() {
        return String::new();
    }
    let anims: Vec<Anim> = v.iter().map(|x| x.0).collect();
    let mut n = 3u32;
    let mut clics: Vec<Vec<(u32, String)>> = vec![];
    let (mut ini, mut fin) = (0u32, 0u32);
    for ((a, spid), (clic, grupo)) in v.iter().zip(grouping(&anims)) {
        let tipo = match (a.start, clic) {
            (Start::With, _) => "withEffect",
            (Start::After, _) => "afterEffect",
            _ => "clickEffect",
        };
        if clic {
            clics.push(vec![]);
            (ini, fin) = (0, 0);
        }
        let c = clics.last_mut().expect("click");
        if grupo {
            ini = if clic { 0 } else { fin };
            c.push((ini, String::new()));
        }
        fin = fin.max(ini.saturating_add(a.delay_ms.min(MAX_MS)).saturating_add(a.dur_ms.min(MAX_MS)));
        let e = pptx_effect(a, *spid, tipo, &mut n);
        if let Some(g) = c.last_mut() {
            g.1 += &e;
        }
    }
    let mut s = String::from("<p:timing><p:tnLst><p:par><p:cTn id=\"1\" dur=\"indefinite\" restart=\"never\" nodeType=\"tmRoot\"><p:childTnLst><p:seq concurrent=\"1\" nextAc=\"seek\"><p:cTn id=\"2\" dur=\"indefinite\" nodeType=\"mainSeq\"><p:childTnLst>");
    for (k, c) in clics.into_iter().enumerate() {
        let auto = if k == 0 && anims[0].start != Start::Click { "<p:cond evt=\"onBegin\" delay=\"0\"><p:tn val=\"2\"/></p:cond>" } else { "" };
        let _ = write!(s, "<p:par><p:cTn id=\"{}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"indefinite\"/>{auto}</p:stCondLst><p:childTnLst>", n);
        n += 1;
        for (ini, g) in c {
            let _ = write!(s, "<p:par><p:cTn id=\"{n}\" fill=\"hold\"><p:stCondLst><p:cond delay=\"{ini}\"/></p:stCondLst><p:childTnLst>{g}</p:childTnLst></p:cTn></p:par>");
            n += 1;
        }
        s += "</p:childTnLst></p:cTn></p:par>";
    }
    s += "</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt=\"onPrev\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst><p:nextCondLst><p:cond evt=\"onNext\" delay=\"0\"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq></p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>";
    s
}

// ---------- ODP ----------

fn odp_time(s: Option<&str>) -> u32 {
    s.and_then(super::leer_odp::duracion_ms).unwrap_or(0).min(MAX_MS)
}
fn odp_side(sub: Option<&str>, default: Side) -> Side {
    match sub {
        Some("from-left") => Side::Left,
        Some("from-right") => Side::Right,
        Some("from-top") => Side::Top,
        Some("from-bottom") => Side::Bottom,
        _ => default,
    }
}
/// Kind of a LibreOffice preset, whether it is an exit and whether it is exact.
fn odp_kind(ef: &El) -> Option<(Kind, bool, bool)> {
    let id = ef.atr("presentation:preset-id").unwrap_or("");
    let sub = ef.atr("presentation:preset-sub-type");
    match ef.atr("presentation:preset-class") {
        Some("emphasis") => {
            let gira = id.contains("spin") || ef.elems().any(|b| b.es("anim:animateTransform") && b.atr("svg:type") == Some("rotate"));
            Some((if gira { Kind::Spin } else { Kind::Pulse }, false, matches!(id, "ooo-emphasis-spin" | "ooo-emphasis-flash-bulb")))
        }
        Some("motion-path") => {
            let d = ef.buscar("anim:animateMotion").and_then(|m| m.atr("svg:path")).and_then(path_end)?;
            Some((Kind::Path(d.0, d.1), false, true))
        }
        Some(c @ ("entrance" | "exit")) => {
            let exit = c == "exit";
            let nombre = id.strip_prefix(if exit { "ooo-exit-" } else { "ooo-entrance-" }).unwrap_or(id);
            Some(match nombre {
                "appear" | "disappear" => (Kind::Appear, exit, true),
                "fade-in" | "fade-out" => (Kind::Fade, exit, true),
                "fly-in" | "fly-out" => (Kind::Fly(odp_side(sub, Side::Bottom)), exit, true),
                "fly-in-slow" | "fly-out-slow" => (Kind::Fly(odp_side(sub, Side::Bottom)), exit, false),
                "wipe" => (Kind::Wipe(odp_side(sub, Side::Bottom)), exit, true),
                "zoom" | "fade-in-and-zoom" | "fade-out-and-zoom" => (Kind::Zoom, exit, true),
                n if n.contains("zoom") => (Kind::Zoom, exit, false),
                _ => (Kind::Fade, exit, false),
            })
        }
        _ => None,
    }
}

/// The main sequence of an ODP page, with its shapes named through `id`; the flag says some
/// effect was approximated or left out.
pub fn from_odp(page: &El, id: &dyn Fn(&str) -> u32) -> (Vec<Anim>, bool) {
    let mut v = vec![];
    let mut aprox = false;
    let Some(raiz) = page.todos("anim:par").find(|a| a.atr("presentation:node-type") == Some("timing-root")) else { return (v, aprox) };
    for s in raiz.elems().filter(|e| e.es("anim:seq")) {
        if s.atr("presentation:node-type") != Some("main-sequence") {
            aprox = true;
            continue;
        }
        for clic in s.todos("anim:par") {
            for (g, grupo) in clic.todos("anim:par").enumerate() {
                for (j, ef) in grupo.todos("anim:par").enumerate() {
                    let Some((kind, exit, exacta)) = odp_kind(ef) else {
                        aprox = true;
                        continue;
                    };
                    aprox |= !exacta;
                    let start = match ef.atr("presentation:node-type") {
                        Some("with-previous") => Start::With,
                        Some("after-previous") => Start::After,
                        Some("on-click") => Start::Click,
                        // By where it is, when it does not say.
                        _ if g == 0 && j == 0 => Start::Click,
                        _ if j == 0 => Start::After,
                        _ => Start::With,
                    };
                    let mut dur = 0u32;
                    let mut target = None;
                    for b in ef.elems() {
                        let d = odp_time(b.atr("smil:dur")) * if b.atr("smil:autoReverse") == Some("true") { 2 } else { 1 };
                        dur = dur.max(odp_time(b.atr("smil:begin")).saturating_add(d));
                        target = target.or(b.atr("smil:targetElement"));
                    }
                    let Some(t) = target else { continue };
                    if v.len() < MAX {
                        v.push(Anim { target: id(t), kind, exit, start, delay_ms: odp_time(ef.atr("smil:begin")), dur_ms: dur.min(MAX_MS) });
                    }
                }
            }
        }
    }
    (v, aprox)
}

fn secs(ms: u32) -> String {
    let s = format!("{:.3}", ms as f64 / 1000.);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}s")
}
fn odp_sub(s: Side) -> &'static str {
    match s {
        Side::Left => "from-left",
        Side::Right => "from-right",
        Side::Top => "from-top",
        Side::Bottom => "from-bottom",
    }
}

/// One effect of LibreOffice, as it writes its presets.
fn odp_effect(a: &Anim, t: &str, start: &str) -> String {
    let dur = secs(a.dur_ms.max(1));
    let exit = a.exit && !a.kind.emphasis();
    let vis = |begin: &str| format!("<anim:set smil:begin=\"{begin}\" smil:dur=\"0.001s\" smil:fill=\"hold\" smil:targetElement=\"{t}\" smil:attributeName=\"visibility\" smil:to=\"{}\"/>", if exit { "hidden" } else { "visible" });
    let al_final = secs(a.dur_ms.saturating_sub(1));
    let envolver = |cuerpo: String| if exit { format!("{cuerpo}{}", vis(&al_final)) } else { format!("{}{cuerpo}", vis("0s")) };
    let animate = |attr: &str, valores: &str| format!("<anim:animate smil:dur=\"{dur}\" smil:fill=\"hold\" smil:targetElement=\"{t}\" smil:attributeName=\"{attr}\" smil:values=\"{valores}\" smil:keyTimes=\"0;1\"/>");
    let modo = if exit { " smil:mode=\"out\"" } else { "" };
    let filtro = |tipo: &str, sub: &str, reves: bool| format!("<anim:transitionFilter smil:dur=\"{dur}\" smil:targetElement=\"{t}\" smil:type=\"{tipo}\" smil:subtype=\"{sub}\"{modo}{}/>", if reves { " smil:direction=\"reverse\"" } else { "" });
    let (clase, preset, sub, cuerpo): (&str, String, Option<&str>, String) = match a.kind {
        Kind::Appear => ("", if exit { "disappear" } else { "appear" }.into(), None, envolver(String::new())),
        Kind::Fade => ("", if exit { "fade-out" } else { "fade-in" }.into(), None, envolver(filtro("fade", "crossfade", false))),
        Kind::Fly(s) => {
            let fuera = match s {
                Side::Left => "0-width/2",
                Side::Right => "1+width/2",
                Side::Top => "0-height/2",
                Side::Bottom => "1+height/2",
            };
            let (mueve, quieto) = if matches!(s, Side::Left | Side::Right) { ("x", "y") } else { ("y", "x") };
            let valores = if exit { format!("{mueve};{fuera}") } else { format!("{fuera};{mueve}") };
            let m = format!("{}{}", animate(mueve, &valores), animate(quieto, &format!("{quieto};{quieto}")));
            ("", if exit { "fly-out" } else { "fly-in" }.into(), Some(odp_sub(s)), envolver(m))
        }
        Kind::Wipe(s) => {
            let (sub, reves) = match s {
                Side::Left => ("leftToRight", false),
                Side::Right => ("leftToRight", true),
                Side::Top => ("topToBottom", false),
                Side::Bottom => ("topToBottom", true),
            };
            ("", "wipe".into(), Some(odp_sub(s)), envolver(filtro("barWipe", sub, reves)))
        }
        Kind::Zoom => {
            let (w, h) = if exit { ("width;0", "height;0") } else { ("0;width", "0;height") };
            let m = format!("{}{}{}", animate("width", w), animate("height", h), filtro("fade", "crossfade", false));
            ("", if exit { "fade-out-and-zoom" } else { "fade-in-and-zoom" }.into(), Some("in"), envolver(m))
        }
        Kind::Pulse => ("emphasis", "ooo-emphasis-flash-bulb".into(), None, format!("<anim:animateTransform smil:dur=\"{}\" smil:fill=\"hold\" smil:autoReverse=\"true\" smil:targetElement=\"{t}\" smil:by=\"0.05,0.05\" smil:attributeName=\"transform\" svg:type=\"scale\"/>", secs((a.dur_ms / 2).max(1)))),
        Kind::Spin => ("emphasis", "ooo-emphasis-spin".into(), None, format!("<anim:animateTransform smil:dur=\"{dur}\" smil:fill=\"hold\" smil:targetElement=\"{t}\" smil:by=\"360\" smil:attributeName=\"transform\" svg:type=\"rotate\"/>")),
        Kind::Path(x, y) => {
            let lado = if x.abs() >= y.abs() { if x < 0 { "left" } else { "right" } } else if y < 0 { "up" } else { "down" };
            ("motion-path", format!("ooo-motionpath-{lado}"), None, format!("<anim:animateMotion smil:dur=\"{dur}\" smil:fill=\"hold\" smil:targetElement=\"{t}\" svg:path=\"M 0 0 L {} {}\"/>", x as f64 / 1000., y as f64 / 1000.))
        }
    };
    let (clase, preset) = match clase {
        "" if exit => ("exit", format!("ooo-exit-{preset}")),
        "" => ("entrance", format!("ooo-entrance-{preset}")),
        c => (c, preset),
    };
    let sub = sub.map(|s| format!(" presentation:preset-sub-type=\"{s}\"")).unwrap_or_default();
    format!("<anim:par smil:begin=\"{}\" smil:fill=\"hold\" presentation:node-type=\"{start}\" presentation:preset-class=\"{clase}\" presentation:preset-id=\"{preset}\"{sub}>{cuerpo}</anim:par>", secs(a.delay_ms.min(MAX_MS)))
}

/// The main sequence of an ODP page, with each shape named by `id`; empty if there is nothing.
pub fn to_odp(v: &[Anim], id: &dyn Fn(u32) -> Option<String>) -> String {
    let v: Vec<(Anim, String)> = v.iter().filter_map(|a| Some((*a, id(a.target)?))).take(MAX).collect();
    if v.is_empty() {
        return String::new();
    }
    let anims: Vec<Anim> = v.iter().map(|x| x.0).collect();
    let mut s = String::from("<anim:seq smil:dur=\"indefinite\" presentation:node-type=\"main-sequence\">");
    let (mut ini, mut fin) = (0u32, 0u32);
    let mut abierto = (false, false);
    for ((a, t), (clic, grupo)) in v.iter().zip(grouping(&anims)) {
        if grupo && abierto.1 {
            s += "</anim:par>";
        }
        if clic && abierto.0 {
            s += "</anim:par>";
        }
        if clic {
            // The first effects start with the slide when they do not wait for a click.
            let begin = if a.start == Start::Click { "next" } else { "0s" };
            let _ = write!(s, "<anim:par smil:begin=\"{begin}\" smil:fill=\"hold\">");
            (ini, fin) = (0, 0);
        }
        if grupo {
            ini = if clic { 0 } else { fin };
            let _ = write!(s, "<anim:par smil:begin=\"{}\" smil:fill=\"hold\">", secs(ini));
        }
        abierto = (true, true);
        fin = fin.max(ini.saturating_add(a.delay_ms.min(MAX_MS)).saturating_add(a.dur_ms.min(MAX_MS)));
        let start = match a.start {
            Start::Click => "on-click",
            Start::With => "with-previous",
            Start::After => "after-previous",
        };
        s += &odp_effect(a, t, start);
    }
    s += "</anim:par></anim:par></anim:seq>";
    s
}

#[cfg(test)]
#[path = "animations_tests.rs"]
mod tests;

/// Shapes (model ids) that some effect animates and that are on the slide.
pub fn targets(v: &[Anim], formas: &[super::modelo::Forma]) -> Vec<u32> {
    fn mete(v: &[super::modelo::Forma], s: &mut std::collections::HashSet<u32>) {
        for f in v {
            s.extend(f.id);
            if let super::modelo::Tipo::Grupo(h) = &f.tipo {
                mete(h, s);
            }
        }
    }
    if v.is_empty() {
        return vec![];
    }
    let mut hay = std::collections::HashSet::new();
    mete(formas, &mut hay);
    v.iter().map(|a| a.target).filter(|t| hay.contains(t)).collect()
}
