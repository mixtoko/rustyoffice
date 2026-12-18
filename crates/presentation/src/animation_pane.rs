//! Animation pane: the slide's main sequence as one flat list of effects, which can be reordered,
//! removed, retimed or changed. Each effect keeps its own XML (also the ones not understood
//! here); only the click and group nodes around them are rebuilt, from the start of each effect
//! (on click, with the previous one, after the previous one).
use crate::animation::{click_xml, duration, effect_of, children_of, children_of_mut, primary, delay, spids, Effect, Start};
use ooxml::tree::{insert, Tree, Elem, Child};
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
    pub effect: Option<Effect>,
    pub output: bool,
    pub start: Start,
    /// Its own delay, from when it would start.
    pub delay_ms: u32,
    pub dur_ms: u32,
}

/// `cNvPr` id to (top-level shape tree id, name).
fn targets(root: &Elem) -> BTreeMap<String, (u32, String)> {
    let mut m = BTreeMap::new();
    let Some(t) = root.child("cSld").and_then(|c| c.child("spTree")) else { return m };
    for f in t.elems().filter(|e| !e.is("nvGrpSpPr") && !e.is("grpSpPr")) {
        let name = f.elems().next().and_then(|nv| nv.child("cNvPr")).and_then(|c| c.attr("name")).unwrap_or_default();
        f.walk(&mut |e| {
            if e.is("cNvPr") {
                if let Some(id) = e.attr("id") {
                    m.entry(id).or_insert((f.id, name.clone()));
                }
            }
        });
    }
    m
}

/// The effect `para` nodes of a main sequence list in order, with the start each one has by
/// where it is; `None` if the list is not clicks of groups of effects.
fn flat(list: &Elem) -> Option<Vec<(&Elem, Start)>> {
    let mut v = vec![];
    for (k, click) in list.elems().enumerate() {
        if !click.is("par") {
            return None;
        }
        let groups = children_of(click)?;
        for (g, group) in groups.elems().enumerate() {
            if !group.is("par") {
                return None;
            }
            for (j, ef) in children_of(group)?.elems().enumerate() {
                if !ef.is("par") || ef.child("cTn").is_none() {
                    return None;
                }
                let start = match (g, j) {
                    (0, 0) if k == 0 => match ef.child("cTn").and_then(|c| c.attr("nodeType")).as_deref() {
                        // The very first one can start by itself when the slide comes in.
                        Some("withEffect") => Start::WithPrevious,
                        Some("afterEffect") => Start::AfterPrevious,
                        _ => Start::Click,
                    },
                    (0, 0) => Start::Click,
                    (_, 0) => Start::AfterPrevious,
                    _ => Start::WithPrevious,
                };
                v.push((ef, start));
                if v.len() > MAX_EFFECTS {
                    return None;
                }
            }
        }
    }
    Some(v)
}

/// The slide's effects in the order they play.
pub fn list(root: &Elem) -> Vec<PaneEffect> {
    let Some(list) = primary(root).and_then(children_of) else { return vec![] };
    let Some(v) = flat(list) else { return vec![] };
    let mapping = targets(root);
    v.into_iter()
        .map(|(ef, start)| {
            let c = ef.child("cTn");
            let (effect, output) = match c.and_then(effect_of) {
                Some((e, s)) => (Some(e), s),
                None => (None, c.and_then(|c| c.attr("presetClass")).as_deref() == Some("exit")),
            };
            let t = spids(ef).into_iter().find_map(|s| mapping.get(&s).cloned());
            PaneEffect { shape: t.as_ref().map(|t| t.0), name: t.map(|t| t.1).unwrap_or_default(), effect, output, start, delay_ms: delay(ef), dur_ms: duration(ef) }
        })
        .collect()
}

/// Whether the pane can change this slide's effects (or it has none).
pub fn editable(root: &Elem) -> bool {
    primary(root).and_then(children_of).is_none_or(|l| flat(l).is_some())
}

/// Moves effect `de` so that it ends up at position `a`.
pub fn move_effect(a: &mut Tree, de: usize, to: usize) -> R<()> {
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
pub fn delete(a: &mut Tree, k: usize) -> R<()> {
    edit(a, |v, _, _| {
        if k >= v.len() {
            return Err("no hay ese efecto".into());
        }
        v.remove(k);
        Ok(())
    })
}

/// When effect `k` starts.
pub fn set_start(a: &mut Tree, k: usize, start: Start) -> R<()> {
    edit(a, |v, _, _| {
        v.get_mut(k).ok_or("no hay ese efecto")?.1 = start;
        Ok(())
    })
}

/// Its own delay and how long it lasts (`None` leaves the duration as it is).
pub fn set_timing(a: &mut Tree, k: usize, delay_ms: u32, dur_ms: Option<u32>) -> R<()> {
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
pub fn set_effect(a: &mut Tree, k: usize, effect: Effect, output: bool) -> R<()> {
    let p = a.root.prefix().to_string();
    edit(a, |v, tree, n| {
        let old = &v.get(k).ok_or("no hay ese efecto")?.0;
        let spid = spids(old).into_iter().next().ok_or("ese efecto no anima ninguna forma")?;
        let (delay, dur) = (delay(old), duration(old));
        let click = tree.from_text(&click_xml(&p, &[spid], effect, output, n));
        let mut new = extract_effect(click).ok_or("no se puede")?;
        set_delay(&mut new, delay);
        // An appearance has no length; going from it to something that moves keeps the default.
        if dur > 1 && duration(&new) > 1 {
            scale(&mut new, dur);
        }
        v[k].0 = new;
        Ok(())
    })
}

/// The effect of a click made by `click_xml`.
fn extract_effect(mut click: Elem) -> Option<Elem> {
    let group = children_of_mut(&mut click)?.children.drain(..).find_map(|h| match h {
        Child::E(e) if e.is("par") => Some(e),
        _ => None,
    })?;
    let mut group = group;
    let ef = std::mem::take(&mut children_of_mut(&mut group)?.children).into_iter().find_map(|h| match h {
        Child::E(e) if e.is("par") => Some(e),
        _ => None,
    });
    ef
}

fn next_id(root: &Elem) -> u32 {
    let mut n = 1u32;
    if let Some(t) = root.child("timing") {
        t.walk(&mut |e| {
            if e.is("cTn") {
                n = n.max(e.attr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0).saturating_add(1));
            }
        });
    }
    n
}

/// Sets the delay of an effect on its own `cTn`.
fn set_delay(ef: &mut Elem, ms: u32) {
    let Some(c) = ef.child_mut("cTn") else { return };
    if let Some(cond) = c.child_mut("stCondLst").and_then(|l| l.child_mut("cond")) {
        cond.set_attr("delay", &ms.to_string());
    }
}

/// Stretches every behaviour of an effect so that the whole lasts `ms`.
fn scale(ef: &mut Elem, ms: u32) {
    let current = duration(ef);
    if current <= 1 {
        return;
    }
    let k = ms as f64 / current as f64;
    let Some(l) = ef.child_mut("cTn").and_then(|c| c.child_mut("childTnLst")) else { return };
    let num = |s: Option<String>| s.and_then(|x| x.parse::<u32>().ok());
    l.walk_mut(&mut |e| {
        if !e.is("cTn") {
            return;
        }
        // A one-millisecond `set` is a switch, not a length.
        if let Some(d) = num(e.attr("dur")).filter(|d| *d > 1) {
            e.set_attr("dur", &((d as f64 * k).round().clamp(2., MAX_MS as f64) as u32).to_string());
        }
        if let Some(c) = e.child_mut("stCondLst").and_then(|l| l.child_mut("cond")) {
            if let Some(d) = num(c.attr("delay")).filter(|d| *d > 0) {
                c.set_attr("delay", &((d as f64 * k).round().min(MAX_MS as f64) as u32).to_string());
            }
        }
    });
}

/// Takes the main sequence apart into its effects, lets `f` change them, and rebuilds the clicks
/// and groups around them. The build list follows; an empty sequence removes the timing.
fn edit(a: &mut Tree, f: impl FnOnce(&mut Vec<(Elem, Start)>, &mut Tree, &mut u32) -> R<()>) -> R<()> {
    let p = a.root.prefix().to_string();
    let seq_id = primary(&a.root).and_then(|s| s.child("cTn")).and_then(|c| c.attr("id")).ok_or("esta diapositiva no tiene animaciones")?;
    let list = primary(&a.root).and_then(children_of).ok_or(CANNOT)?;
    let starts: Vec<Start> = flat(list).ok_or(CANNOT)?.into_iter().map(|x| x.1).collect();
    let lista_id = list.id;
    let mut n = next_id(&a.root);
    // Out of the tree: clicks, then groups, then effects.
    let path = a.root.path(lista_id).ok_or(CANNOT)?;
    let clics: Vec<Elem> = a.root.at_path_mut(&path).ok_or(CANNOT)?.children.drain(..).filter_map(|h| match h {
        Child::E(e) => Some(e),
        _ => None,
    }).collect();
    let mut effects = vec![];
    for mut click in clics {
        for mut g in children_of_mut(&mut click).map(|l| std::mem::take(&mut l.children)).unwrap_or_default().into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }) {
            effects.extend(children_of_mut(&mut g).map(|l| std::mem::take(&mut l.children)).unwrap_or_default().into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }));
        }
    }
    let mut v: Vec<(Elem, Start)> = effects.into_iter().zip(starts).collect();
    let r = f(&mut v, a, &mut n);
    let new_ones = rebuild(a, &p, &seq_id, v, &mut n);
    if let Some(l) = a.root.at_path_mut(&path) {
        l.children.extend(new_ones.into_iter().map(Child::E));
    }
    r?;
    sync_build_list(a);
    let is_blank = primary(&a.root).and_then(children_of).is_none_or(|l| l.elems().next().is_none());
    if is_blank {
        // Nothing else in the timing (another sequence, sounds): it all goes.
        let another = a.root.child("timing").is_some_and(|t| {
            let mut k = 0;
            t.walk(&mut |e| k += e.is("seq") as usize);
            k > 1
        });
        if !another {
            a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("timing")));
        }
    }
    Ok(())
}

/// Clicks and groups around the effects, in order.
fn rebuild(a: &mut Tree, p: &str, seq_id: &str, v: Vec<(Elem, Start)>, n: &mut u32) -> Vec<Elem> {
    let mut next = || {
        *n += 1;
        *n - 1
    };
    let mut clics: Vec<Elem> = vec![];
    // When the current group started and when its effects are over, from the click.
    let (mut ini_grupo, mut fin_grupo) = (0u32, 0u32);
    for (k, (mut ef, start)) in v.into_iter().enumerate() {
        let nuevo_clic = clics.is_empty() || start == Start::Click;
        let nuevo_grupo = nuevo_clic || start == Start::AfterPrevious;
        let kind = match start {
            Start::Click => "clickEffect",
            Start::WithPrevious => "withEffect",
            Start::AfterPrevious => "afterEffect",
        };
        if let Some(c) = ef.child_mut("cTn") {
            c.set_attr("nodeType", kind);
        }
        if nuevo_clic {
            // The first effect can start by itself when the slide begins.
            let auto = if k == 0 && start != Start::Click { format!("<{p}:cond evt=\"onBegin\" delay=\"0\"><{p}:tn val=\"{seq_id}\"/></{p}:cond>") } else { String::new() };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"indefinite\"/>{auto}</{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par>", next());
            clics.push(a.from_text(&s));
            (ini_grupo, fin_grupo) = (0, 0);
        }
        if nuevo_grupo {
            ini_grupo = if nuevo_clic { 0 } else { fin_grupo };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"{ini_grupo}\"/></{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par>", next());
            let g = a.from_text(&s);
            if let Some(l) = clics.last_mut().and_then(children_of_mut) {
                l.children.push(Child::E(g));
            }
        }
        fin_grupo = fin_grupo.max(ini_grupo.saturating_add(delay(&ef)).saturating_add(duration(&ef)));
        let group = clics.last_mut().and_then(children_of_mut).and_then(|l| l.elems_mut().last());
        if let Some(l) = group.and_then(children_of_mut) {
            l.children.push(Child::E(ef));
        }
    }
    clics
}

/// The build list names the shapes with text that are animated, once per effect group id.
fn sync_build_list(a: &mut Tree) {
    let p = a.root.prefix().to_string();
    let Some(t) = a.root.child("timing") else { return };
    let mut used: BTreeSet<(String, String)> = BTreeSet::new();
    if let Some(l) = t.child("tnLst") {
        l.walk(&mut |e| {
            if e.is("par") {
                if let Some(g) = e.child("cTn").filter(|c| c.attr("presetClass").is_some()).and_then(|c| c.attr("grpId")) {
                    for s in spids(e) {
                        used.insert((s, g.clone()));
                    }
                }
            }
        });
    }
    let with_text: BTreeSet<String> = a.root.child("cSld").and_then(|c| c.child("spTree")).into_iter().flat_map(|t| t.elems()).filter(|f| f.is("sp") && f.child("txBody").is_some()).filter_map(|f| f.elems().next()?.child("cNvPr")?.attr("id")).collect();
    let already: BTreeSet<(String, String)> = t.child("bldLst").into_iter().flat_map(|l| l.elems()).filter_map(|b| Some((b.attr("spid")?, b.attr("grpId")?))).collect();
    let missing: Vec<(String, String)> = used.iter().filter(|u| with_text.contains(&u.0) && !already.contains(*u)).cloned().collect();
    let new_ones: Vec<Elem> = missing.iter().map(|(s, g)| a.from_text(&format!("<{p}:bldP spid=\"{s}\" grpId=\"{g}\" animBg=\"1\"/>"))).collect();
    let list = a.new(&format!("{p}:bldLst"));
    let Some(t) = a.root.child_mut("timing") else { return };
    if t.child("bldLst").is_none() && !new_ones.is_empty() {
        insert(t, list, &["tnLst", "bldLst", "extLst"]);
    }
    if let Some(l) = t.child_mut("bldLst") {
        // Entries of shapes no effect animates any more would make PowerPoint repair the file.
        l.children.retain(|h| match h {
            Child::E(b) if b.is("bldP") => b.attr("spid").zip(b.attr("grpId")).is_some_and(|x| used.contains(&x)),
            _ => true,
        });
        l.children.extend(new_ones.into_iter().map(Child::E));
        if l.elems().next().is_none() {
            t.remove("bldLst");
        }
    }
}

#[cfg(test)]
#[path = "animation_pane_tests.rs"]
mod tests;
