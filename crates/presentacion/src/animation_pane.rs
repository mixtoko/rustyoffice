//! Animation pane: the slide's main sequence as one flat list of effects, which can be reordered,
//! removed, retimed or changed. Each effect keeps its own XML (also the ones not understood
//! here); only the click and group nodes around them are rebuilt, from the start of each effect
//! (on click, with the previous one, after the previous one).
use crate::animacion::{clic_xml, duracion, efecto_de, hijos_de, hijos_de_mut, principal, retraso, spids, Efecto, Inicio};
use ooxml::arbol::{insertar, Arbol, Elem, Hijo};
use std::collections::{BTreeMap, BTreeSet};

type R<T> = Result<T, String>;

/// At most this many effects are listed and edited per slide.
const MAX_EFFECTS: usize = 2000;
/// Longest delay or duration that can be set, in milliseconds.
pub const MAX_MS: u32 = 600_000;

const CANNOT: &str = "esta diapositiva tiene animaciones que aquí no se saben cambiar";

/// One effect of the main sequence, as the pane shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneEffect {
    /// Top-level shape tree id of its target, if it is one of the slide's shapes.
    pub shape: Option<u32>,
    /// Name of the target shape (`cNvPr name`).
    pub name: String,
    /// The effect, or `None` if it is not one of ours (it is kept as it is).
    pub efecto: Option<Efecto>,
    pub salida: bool,
    pub inicio: Inicio,
    /// Its own delay, from when it would start.
    pub delay_ms: u32,
    pub dur_ms: u32,
}

/// `cNvPr` id to (top-level shape tree id, name).
fn targets(raiz: &Elem) -> BTreeMap<String, (u32, String)> {
    let mut m = BTreeMap::new();
    let Some(t) = raiz.hijo("cSld").and_then(|c| c.hijo("spTree")) else { return m };
    for f in t.elems().filter(|e| !e.es("nvGrpSpPr") && !e.es("grpSpPr")) {
        let nombre = f.elems().next().and_then(|nv| nv.hijo("cNvPr")).and_then(|c| c.atr("name")).unwrap_or_default();
        f.recorrer(&mut |e| {
            if e.es("cNvPr") {
                if let Some(id) = e.atr("id") {
                    m.entry(id).or_insert((f.id, nombre.clone()));
                }
            }
        });
    }
    m
}

/// The effect `par` nodes of a main sequence list in order, with the start each one has by
/// where it is; `None` if the list is not clicks of groups of effects.
fn flat(lista: &Elem) -> Option<Vec<(&Elem, Inicio)>> {
    let mut v = vec![];
    for (k, clic) in lista.elems().enumerate() {
        if !clic.es("par") {
            return None;
        }
        let grupos = hijos_de(clic)?;
        for (g, grupo) in grupos.elems().enumerate() {
            if !grupo.es("par") {
                return None;
            }
            for (j, ef) in hijos_de(grupo)?.elems().enumerate() {
                if !ef.es("par") || ef.hijo("cTn").is_none() {
                    return None;
                }
                let inicio = match (g, j) {
                    (0, 0) if k == 0 => match ef.hijo("cTn").and_then(|c| c.atr("nodeType")).as_deref() {
                        // The very first one can start by itself when the slide comes in.
                        Some("withEffect") => Inicio::ConAnterior,
                        Some("afterEffect") => Inicio::TrasAnterior,
                        _ => Inicio::Clic,
                    },
                    (0, 0) => Inicio::Clic,
                    (_, 0) => Inicio::TrasAnterior,
                    _ => Inicio::ConAnterior,
                };
                v.push((ef, inicio));
                if v.len() > MAX_EFFECTS {
                    return None;
                }
            }
        }
    }
    Some(v)
}

/// The slide's effects in the order they play.
pub fn list(raiz: &Elem) -> Vec<PaneEffect> {
    let Some(lista) = principal(raiz).and_then(hijos_de) else { return vec![] };
    let Some(v) = flat(lista) else { return vec![] };
    let mapa = targets(raiz);
    v.into_iter()
        .map(|(ef, inicio)| {
            let c = ef.hijo("cTn");
            let (efecto, salida) = match c.and_then(efecto_de) {
                Some((e, s)) => (Some(e), s),
                None => (None, c.and_then(|c| c.atr("presetClass")).as_deref() == Some("exit")),
            };
            let t = spids(ef).into_iter().find_map(|s| mapa.get(&s).cloned());
            PaneEffect { shape: t.as_ref().map(|t| t.0), name: t.map(|t| t.1).unwrap_or_default(), efecto, salida, inicio, delay_ms: retraso(ef), dur_ms: duracion(ef) }
        })
        .collect()
}

/// Whether the pane can change this slide's effects (or it has none).
pub fn editable(raiz: &Elem) -> bool {
    principal(raiz).and_then(hijos_de).is_none_or(|l| flat(l).is_some())
}

/// Moves effect `de` so that it ends up at position `a`.
pub fn move_effect(a: &mut Arbol, de: usize, to: usize) -> R<()> {
    edit(a, |v, _, _| {
        if de >= v.len() {
            return Err("no hay ese efecto".into());
        }
        let x = v.remove(de);
        v.insert(to.min(v.len()), x);
        Ok(())
    })
}

/// Removes effect `k`.
pub fn delete(a: &mut Arbol, k: usize) -> R<()> {
    edit(a, |v, _, _| {
        if k >= v.len() {
            return Err("no hay ese efecto".into());
        }
        v.remove(k);
        Ok(())
    })
}

/// When effect `k` starts.
pub fn set_start(a: &mut Arbol, k: usize, inicio: Inicio) -> R<()> {
    edit(a, |v, _, _| {
        v.get_mut(k).ok_or("no hay ese efecto")?.1 = inicio;
        Ok(())
    })
}

/// Its own delay and how long it lasts (`None` leaves the duration as it is).
pub fn set_timing(a: &mut Arbol, k: usize, delay_ms: u32, dur_ms: Option<u32>) -> R<()> {
    edit(a, |v, _, _| {
        let ef = &mut v.get_mut(k).ok_or("no hay ese efecto")?.0;
        set_delay(ef, delay_ms.min(MAX_MS));
        if let Some(d) = dur_ms {
            scale(ef, d.clamp(1, MAX_MS));
        }
        Ok(())
    })
}

/// Replaces effect `k` by another one on the same shape, keeping its start, delay and duration
/// when the new effect can last.
pub fn set_effect(a: &mut Arbol, k: usize, efecto: Efecto, salida: bool) -> R<()> {
    let p = a.raiz.prefijo().to_string();
    edit(a, |v, arbol, n| {
        let viejo = &v.get(k).ok_or("no hay ese efecto")?.0;
        let spid = spids(viejo).into_iter().next().ok_or("ese efecto no anima ninguna forma")?;
        let (delay, dur) = (retraso(viejo), duracion(viejo));
        let clic = arbol.de_texto(&clic_xml(&p, &[spid], efecto, salida, n));
        let mut nuevo = extract_effect(clic).ok_or("no se puede")?;
        set_delay(&mut nuevo, delay);
        // An appearance has no length; going from it to something that moves keeps the default.
        if dur > 1 && duracion(&nuevo) > 1 {
            scale(&mut nuevo, dur);
        }
        v[k].0 = nuevo;
        Ok(())
    })
}

/// The effect of a click made by `clic_xml`.
fn extract_effect(mut clic: Elem) -> Option<Elem> {
    let grupo = hijos_de_mut(&mut clic)?.hijos.drain(..).find_map(|h| match h {
        Hijo::E(e) if e.es("par") => Some(e),
        _ => None,
    })?;
    let mut grupo = grupo;
    let ef = std::mem::take(&mut hijos_de_mut(&mut grupo)?.hijos).into_iter().find_map(|h| match h {
        Hijo::E(e) if e.es("par") => Some(e),
        _ => None,
    });
    ef
}

fn next_id(raiz: &Elem) -> u32 {
    let mut n = 1u32;
    if let Some(t) = raiz.hijo("timing") {
        t.recorrer(&mut |e| {
            if e.es("cTn") {
                n = n.max(e.atr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0).saturating_add(1));
            }
        });
    }
    n
}

/// Sets the delay of an effect on its own `cTn`.
fn set_delay(ef: &mut Elem, ms: u32) {
    let Some(c) = ef.hijo_mut("cTn") else { return };
    if let Some(cond) = c.hijo_mut("stCondLst").and_then(|l| l.hijo_mut("cond")) {
        cond.poner_atr("delay", &ms.to_string());
    }
}

/// Stretches every behaviour of an effect so that the whole lasts `ms`.
fn scale(ef: &mut Elem, ms: u32) {
    let actual = duracion(ef);
    if actual <= 1 {
        return;
    }
    let k = ms as f64 / actual as f64;
    let Some(l) = ef.hijo_mut("cTn").and_then(|c| c.hijo_mut("childTnLst")) else { return };
    let num = |s: Option<String>| s.and_then(|x| x.parse::<u32>().ok());
    l.recorrer_mut(&mut |e| {
        if !e.es("cTn") {
            return;
        }
        // A one-millisecond `set` is a switch, not a length.
        if let Some(d) = num(e.atr("dur")).filter(|d| *d > 1) {
            e.poner_atr("dur", &((d as f64 * k).round().clamp(2., MAX_MS as f64) as u32).to_string());
        }
        if let Some(c) = e.hijo_mut("stCondLst").and_then(|l| l.hijo_mut("cond")) {
            if let Some(d) = num(c.atr("delay")).filter(|d| *d > 0) {
                c.poner_atr("delay", &((d as f64 * k).round().min(MAX_MS as f64) as u32).to_string());
            }
        }
    });
}

/// Takes the main sequence apart into its effects, lets `f` change them, and rebuilds the clicks
/// and groups around them. The build list follows; an empty sequence removes the timing.
fn edit(a: &mut Arbol, f: impl FnOnce(&mut Vec<(Elem, Inicio)>, &mut Arbol, &mut u32) -> R<()>) -> R<()> {
    let p = a.raiz.prefijo().to_string();
    let seq_id = principal(&a.raiz).and_then(|s| s.hijo("cTn")).and_then(|c| c.atr("id")).ok_or("esta diapositiva no tiene animaciones")?;
    let lista = principal(&a.raiz).and_then(hijos_de).ok_or(CANNOT)?;
    let inicios: Vec<Inicio> = flat(lista).ok_or(CANNOT)?.into_iter().map(|x| x.1).collect();
    let lista_id = lista.id;
    let mut n = next_id(&a.raiz);
    // Out of the tree: clicks, then groups, then effects.
    let camino = a.raiz.camino(lista_id).ok_or(CANNOT)?;
    let clics: Vec<Elem> = a.raiz.en_mut(&camino).ok_or(CANNOT)?.hijos.drain(..).filter_map(|h| match h {
        Hijo::E(e) => Some(e),
        _ => None,
    }).collect();
    let mut efectos = vec![];
    for mut clic in clics {
        for mut g in hijos_de_mut(&mut clic).map(|l| std::mem::take(&mut l.hijos)).unwrap_or_default().into_iter().filter_map(|h| if let Hijo::E(e) = h { Some(e) } else { None }) {
            efectos.extend(hijos_de_mut(&mut g).map(|l| std::mem::take(&mut l.hijos)).unwrap_or_default().into_iter().filter_map(|h| if let Hijo::E(e) = h { Some(e) } else { None }));
        }
    }
    let mut v: Vec<(Elem, Inicio)> = efectos.into_iter().zip(inicios).collect();
    let r = f(&mut v, a, &mut n);
    let nuevos = rebuild(a, &p, &seq_id, v, &mut n);
    if let Some(l) = a.raiz.en_mut(&camino) {
        l.hijos.extend(nuevos.into_iter().map(Hijo::E));
    }
    r?;
    sync_build_list(a);
    let vacia = principal(&a.raiz).and_then(hijos_de).is_none_or(|l| l.elems().next().is_none());
    if vacia {
        // Nothing else in the timing (another sequence, sounds): it all goes.
        let otra = a.raiz.hijo("timing").is_some_and(|t| {
            let mut k = 0;
            t.recorrer(&mut |e| k += e.es("seq") as usize);
            k > 1
        });
        if !otra {
            a.raiz.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("timing")));
        }
    }
    Ok(())
}

/// Clicks and groups around the effects, in order.
fn rebuild(a: &mut Arbol, p: &str, seq_id: &str, v: Vec<(Elem, Inicio)>, n: &mut u32) -> Vec<Elem> {
    let mut sig = || {
        *n += 1;
        *n - 1
    };
    let mut clics: Vec<Elem> = vec![];
    // When the current group started and when its effects are over, from the click.
    let (mut ini_grupo, mut fin_grupo) = (0u32, 0u32);
    for (k, (mut ef, inicio)) in v.into_iter().enumerate() {
        let nuevo_clic = clics.is_empty() || inicio == Inicio::Clic;
        let nuevo_grupo = nuevo_clic || inicio == Inicio::TrasAnterior;
        let tipo = match inicio {
            Inicio::Clic => "clickEffect",
            Inicio::ConAnterior => "withEffect",
            Inicio::TrasAnterior => "afterEffect",
        };
        if let Some(c) = ef.hijo_mut("cTn") {
            c.poner_atr("nodeType", tipo);
        }
        if nuevo_clic {
            // The first effect can start by itself when the slide begins.
            let auto = if k == 0 && inicio != Inicio::Clic { format!("<{p}:cond evt=\"onBegin\" delay=\"0\"><{p}:tn val=\"{seq_id}\"/></{p}:cond>") } else { String::new() };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"indefinite\"/>{auto}</{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par>", sig());
            clics.push(a.de_texto(&s));
            (ini_grupo, fin_grupo) = (0, 0);
        }
        if nuevo_grupo {
            ini_grupo = if nuevo_clic { 0 } else { fin_grupo };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"{ini_grupo}\"/></{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par>", sig());
            let g = a.de_texto(&s);
            if let Some(l) = clics.last_mut().and_then(hijos_de_mut) {
                l.hijos.push(Hijo::E(g));
            }
        }
        fin_grupo = fin_grupo.max(ini_grupo.saturating_add(retraso(&ef)).saturating_add(duracion(&ef)));
        let grupo = clics.last_mut().and_then(hijos_de_mut).and_then(|l| l.elems_mut().last());
        if let Some(l) = grupo.and_then(hijos_de_mut) {
            l.hijos.push(Hijo::E(ef));
        }
    }
    clics
}

/// The build list names the shapes with text that are animated, once per effect group id.
fn sync_build_list(a: &mut Arbol) {
    let p = a.raiz.prefijo().to_string();
    let Some(t) = a.raiz.hijo("timing") else { return };
    let mut usados: BTreeSet<(String, String)> = BTreeSet::new();
    if let Some(l) = t.hijo("tnLst") {
        l.recorrer(&mut |e| {
            if e.es("par") {
                if let Some(g) = e.hijo("cTn").filter(|c| c.atr("presetClass").is_some()).and_then(|c| c.atr("grpId")) {
                    for s in spids(e) {
                        usados.insert((s, g.clone()));
                    }
                }
            }
        });
    }
    let con_texto: BTreeSet<String> = a.raiz.hijo("cSld").and_then(|c| c.hijo("spTree")).into_iter().flat_map(|t| t.elems()).filter(|f| f.es("sp") && f.hijo("txBody").is_some()).filter_map(|f| f.elems().next()?.hijo("cNvPr")?.atr("id")).collect();
    let ya: BTreeSet<(String, String)> = t.hijo("bldLst").into_iter().flat_map(|l| l.elems()).filter_map(|b| Some((b.atr("spid")?, b.atr("grpId")?))).collect();
    let faltan: Vec<(String, String)> = usados.iter().filter(|u| con_texto.contains(&u.0) && !ya.contains(*u)).cloned().collect();
    let nuevos: Vec<Elem> = faltan.iter().map(|(s, g)| a.de_texto(&format!("<{p}:bldP spid=\"{s}\" grpId=\"{g}\" animBg=\"1\"/>"))).collect();
    let lista = a.nuevo(&format!("{p}:bldLst"));
    let Some(t) = a.raiz.hijo_mut("timing") else { return };
    if t.hijo("bldLst").is_none() && !nuevos.is_empty() {
        insertar(t, lista, &["tnLst", "bldLst", "extLst"]);
    }
    if let Some(l) = t.hijo_mut("bldLst") {
        // Entries of shapes no effect animates any more would make PowerPoint repair the file.
        l.hijos.retain(|h| match h {
            Hijo::E(b) if b.es("bldP") => b.atr("spid").zip(b.atr("grpId")).is_some_and(|x| usados.contains(&x)),
            _ => true,
        });
        l.hijos.extend(nuevos.into_iter().map(Hijo::E));
        if l.elems().next().is_none() {
            t.quitar("bldLst");
        }
    }
}

#[cfg(test)]
#[path = "animation_pane_tests.rs"]
mod tests;
