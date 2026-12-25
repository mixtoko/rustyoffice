//! Animation pane: the slide's main sequence, followed by its trigger sequences (effects started
//! by a click on a shape), as one flat list of effects, which can be reordered, removed, retimed
//! or changed, built paragraph by paragraph or moved to a trigger. Each effect keeps its own XML
//! (also the ones not understood here); only the click and group nodes around them, and the
//! trigger sequences, are rebuilt from the start of each effect (on click, with the previous one,
//! after the previous one).
use crate::animation::{click_xml, duration, effect_of, children_of, children_of_mut, primary, delay, targets_of, trigger_of, Call, Effect, Start, Texts, every_shape, own_id};
use crate::anim::options::{self, Options};
use ooxml::tree::{insert, Tree, Elem, Child};
use std::collections::{BTreeMap, BTreeSet, HashMap};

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
    /// Only this paragraph of the shape's text.
    pub para: Option<u32>,
    /// The shape whose click starts it (top-level tree id), if it is not one of the slide's clicks.
    pub trigger: Option<u32>,
    pub trigger_name: String,
    /// Its shape has text, so it can be built paragraph by paragraph.
    pub has_text: bool,
    /// Built paragraph by paragraph, grouped down to this level (1: each first-level paragraph
    /// with the ones under it).
    pub build_level: Option<u8>,
    /// Repeats, rewinding, smooth ends and text by words or letters.
    pub options: Options,
    /// Relationship id of its sound, and its name.
    pub sound: Option<(String, String)>,
    /// Its place in the slide, as in [`crate::animation::Animation`].
    pub node: u32,
}

/// One effect while the sequences are rebuilt.
pub(crate) struct Item {
    pub ef: Elem,
    pub start: Start,
    /// `cNvPr` id of the trigger shape.
    pub trig: Option<String>,
}

/// `cNvPr` id to (tree id of its shape, name).
fn targets(root: &Elem) -> BTreeMap<String, (u32, String)> {
    let mut m = BTreeMap::new();
    for f in every_shape(root) {
        let name = f.elems().next().and_then(|nv| nv.child("cNvPr")).and_then(|c| c.attr("name")).unwrap_or_default();
        if f.is("grpSp") {
            if let Some(id) = own_id(f) {
                m.entry(id).or_insert((f.id, name));
            }
            continue;
        }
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

/// Sequences the pane understands: the main one, then those started by a click on a shape,
/// as (trigger `cNvPr` id, `seq` element, its list).
fn sequences(root: &Elem) -> Vec<(Option<String>, &Elem, &Elem)> {
    let mut v = vec![];
    if let Some(s) = primary(root) {
        if let Some(l) = children_of(s) {
            v.push((None, s, l));
        }
    }
    if let Some(t) = root.child("timing") {
        t.walk(&mut |e| {
            if e.is("seq") {
                if let (Some(trig), Some(l)) = (trigger_of(e), children_of(e)) {
                    if flat(l).is_some() && v.len() < 64 {
                        v.push((Some(trig), e, l));
                    }
                }
            }
        });
    }
    v
}

/// Level and whether it has text, for each paragraph of a shape (`cNvPr` id).
pub(crate) fn paragraphs_of(root: &Elem, spid: &str) -> Vec<(u8, bool)> {
    let shape = every_shape(root).into_iter().find(|f| own_id(f).as_deref() == Some(spid));
    let Some(body) = shape.and_then(|f| f.child("txBody")) else { return vec![] };
    body.elems()
        .filter(|p| p.is("p"))
        .take(10_000)
        .map(|p| {
            let lvl = p.child("pPr").and_then(|x| x.attr("lvl")).and_then(|l| l.parse::<u8>().ok()).unwrap_or(0).min(8);
            let mut text = false;
            p.walk(&mut |e| text |= e.is("t") && !e.text().trim().is_empty());
            (lvl, text)
        })
        .collect()
}

/// What identifies the effects of one build: shape, effect group and trigger.
fn block_key(ef: &Elem, trig: &Option<String>) -> Option<(String, String, Option<String>)> {
    let spid = targets_of(ef).into_iter().next()?.0;
    let grp = ef.child("cTn").and_then(|c| c.attr("grpId")).unwrap_or_default();
    Some((spid, grp, trig.clone()))
}

/// The slide's effects in the order they play.
pub fn list(root: &Elem) -> Vec<PaneEffect> {
    let mapping = targets(root);
    let mut out = vec![];
    let mut keys = vec![];
    for (trig, _, l) in sequences(root) {
        let Some(v) = flat(l) else { continue };
        let tr = trig.as_ref().and_then(|s| mapping.get(s).cloned());
        for (ef, start) in v {
            let c = ef.child("cTn");
            let (effect, output) = match c.and_then(effect_of) {
                Some((e, s)) => (Some(e), s),
                None => (None, c.and_then(|c| c.attr("presetClass")).as_deref() == Some("exit")),
            };
            let first = targets_of(ef).into_iter().next();
            let t = first.as_ref().and_then(|s| mapping.get(&s.0).cloned());
            let has_text = first.as_ref().is_some_and(|s| paragraphs_of(root, &s.0).iter().any(|p| p.1));
            keys.push(block_key(ef, &trig));
            out.push(PaneEffect {
                shape: t.as_ref().map(|t| t.0),
                name: t.map(|t| t.1).unwrap_or_default(),
                effect,
                output,
                start,
                delay_ms: delay(ef),
                dur_ms: duration(ef),
                para: first.and_then(|s| s.1),
                trigger: tr.as_ref().map(|t| t.0),
                trigger_name: tr.as_ref().map(|t| t.1.clone()).unwrap_or_default(),
                has_text,
                build_level: None,
                options: options::read(ef),
                sound: c.and_then(|c| c.child("subTnLst")).and_then(sound_target),
                node: ef.id,
            });
            if out.len() >= MAX_EFFECTS {
                return out;
            }
        }
    }
    // The level of a paragraph build: below its deepest paragraph that starts on its own.
    for k in 0..out.len() {
        let (Some(key), Some(_)) = (&keys[k], out[k].para) else { continue };
        let levels = paragraphs_of(root, &key.0);
        let mut deepest = 0u8;
        let mut first = true;
        for j in (0..out.len()).filter(|j| keys[*j].as_ref() == Some(key)) {
            if let Some(p) = out[j].para.filter(|_| first || out[j].start != Start::WithPrevious) {
                deepest = deepest.max(levels.get(p as usize).map_or(0, |l| l.0));
            }
            first = false;
        }
        out[k].build_level = Some(deepest + 1);
    }
    out
}

/// The slide's top-level shapes with their names and the start of what they say, which can start
/// effects.
pub fn shape_names(root: &Elem) -> Vec<(u32, String)> {
    every_shape(root)
        .into_iter()
        .filter_map(|f| {
            let c = f.elems().next()?.child("cNvPr")?;
            c.attr("id")?;
            let mut text = String::new();
            f.child("txBody").into_iter().for_each(|b| b.walk(&mut |e| match text.len() {
                0..200 if e.is("p") => text.push(' '),
                0..200 if e.is("t") => text += &e.text(),
                _ => {}
            }));
            let (text, name) = (text.split_whitespace().collect::<Vec<_>>().join(" "), c.attr("name").unwrap_or_default());
            let short: String = text.chars().take(30).collect();
            Some((f.id, match short.len() {
                0 => name,
                n => format!("{name}: {short}{}", if n < text.len() { "…" } else { "" }),
            }))
        })
        .collect()
}

/// The motion paths of the slide's own shapes, by tree id, in fractions of the slide.
pub fn motions(root: &Elem) -> Vec<(u32, crate::anim::path::Path)> {
    let mapping = targets(root);
    let mut v = vec![];
    if let Some(t) = root.child("timing") {
        t.walk(&mut |e| {
            if e.is("animMotion") && v.len() < MAX_EFFECTS {
                let id = targets_of(e).into_iter().next().and_then(|t| mapping.get(&t.0).map(|t| t.0));
                v.extend(id.zip(e.attr("path").and_then(|d| crate::anim::path::Path::parse(&d))));
            }
        });
    }
    v
}
/// The paths that move shape `id`, as they are written, in the order they play.
pub fn path_texts(root: &Elem, id: u32) -> Vec<String> {
    let mapping = targets(root);
    let mut v = vec![];
    if let Some(t) = root.child("timing") {
        t.walk(&mut |e| {
            if e.is("animMotion") && v.len() < MAX_EFFECTS && targets_of(e).into_iter().next().and_then(|t| mapping.get(&t.0)).is_some_and(|t| t.0 == id) {
                v.push(e.attr("path").unwrap_or_default());
            }
        });
    }
    v
}
/// How many paragraphs with something written shape `id` has.
pub fn written_paragraphs(root: &Elem, id: u32) -> usize {
    let own = targets(root).into_iter().find(|t| t.1 .0 == id).map(|t| t.0);
    own.map_or(0, |spid| paragraphs_of(root, &spid).iter().filter(|p| p.1).count())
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
        v.get_mut(k).ok_or("no hay ese efecto")?.start = start;
        Ok(())
    })
}

/// Its own delay and how long it lasts (`None` leaves the duration as it is).
pub fn set_timing(a: &mut Tree, k: usize, delay_ms: u32, dur_ms: Option<u32>) -> R<()> {
    edit(a, |v, _, _| {
        let ef = &mut v.get_mut(k).ok_or("no hay ese efecto")?.ef;
        set_delay(ef, delay_ms.min(MAX_MS));
        if let Some(d) = dur_ms {
            scale(ef, d.clamp(1, MAX_MS));
        }
        Ok(())
    })
}

/// Replaces effect `k` by another one on the same shape, keeping its start, delay and duration
/// when the new effect can last. A text built paragraph by paragraph changes as a whole.
pub fn set_effect(a: &mut Tree, k: usize, effect: Effect, output: bool) -> R<()> {
    let p = a.root.prefix().to_string();
    edit(a, |v, tree, n| {
        let old = &v.get(k).ok_or("no hay ese efecto")?.ef;
        if matches!(old.child("cTn").and_then(effect_of), Some((Effect::Media(_), _))) {
            return Err(CANNOT.into());
        }
        let key = block_key(old, &v[k].trig);
        let paragraphs = targets_of(old).into_iter().next().is_some_and(|t| t.1.is_some());
        let todos: Vec<usize> = if paragraphs { (0..v.len()).filter(|j| block_key(&v[*j].ef, &v[*j].trig) == key).collect() } else { vec![k] };
        for j in todos {
            let old = &tree.copy(&v[j].ef);
            let (spid, para) = targets_of(old).into_iter().next().ok_or("ese efecto no anima ninguna forma")?;
            let (delay, dur) = (delay(old), duration(old));
            let click = tree.from_text(&click_xml(&p, &[spid], effect, output, n));
            let mut new = extract_effect(click).ok_or("no se puede")?;
            set_delay(&mut new, delay);
            // An appearance has no length; going from it to something that moves keeps the default.
            if dur > 1 && duration(&new) > 1 {
                scale(&mut new, dur);
            }
            if let Some(para) = para {
                set_paragraph(&mut new, Some(para), tree);
            }
            keep_options(tree, old, &mut new);
            v[j].ef = new;
        }
        Ok(())
    })
}

/// What was chosen for the old effect stays with the new one: its options, and with its sound what
/// becomes of the shape after it.
fn keep_options(tree: &mut Tree, old: &Elem, new: &mut Elem) {
    let (was, now) = (options::read(old), options::read(new));
    // How smooth a path is by itself says nothing about the next effect, and the other way round.
    let path = |e: &Elem| e.child("cTn").and_then(|c| c.attr("presetClass")).as_deref() == Some("path");
    let ends = if path(old) == path(new) { was } else { now };
    options::write(tree, new, &Options { smooth_start: ends.smooth_start, smooth_end: ends.smooth_end, after: None, ..was });
    let own = new.child("cTn").and_then(|c| c.attr("id")).unwrap_or_default();
    if let Some(mut s) = old.child("cTn").and_then(|c| c.child("subTnLst")).map(|s| tree.copy(s)) {
        let was = old.child("cTn").and_then(|c| c.attr("id"));
        s.walk_mut(&mut |e| {
            if e.is("tn") && e.attr("val") == was {
                e.set_attr("val", &own);
            }
        });
        if let Some(c) = new.child_mut("cTn") {
            insert(c, s, &options::CTN_ORDER);
        }
    }
}

/// Builds the text of effect `k`'s shape as one object (`None`) or paragraph by paragraph,
/// each paragraph above `level` starting on its own and the deeper ones with it, as PowerPoint
/// and LibreOffice do. The effects of that build are replaced by the new ones where the first
/// of them was.
pub fn set_text_build(a: &mut Tree, k: usize, level: Option<u8>) -> R<()> {
    let x = list(&a.root).into_iter().nth(k).ok_or("no hay ese efecto")?;
    if x.effect.is_none() && level.is_some() {
        return Err(CANNOT.into());
    }
    // The paragraphs of its shape, read before the sequences are taken apart.
    let spid = {
        let seqs = sequences(&a.root);
        let mut all = seqs.iter().filter_map(|s| flat(s.2)).flatten();
        all.nth(k).and_then(|e| targets_of(e.0).into_iter().next()).map(|t| t.0).ok_or("ese efecto no anima ninguna forma")?
    };
    let paragraphs = paragraphs_of(&a.root, &spid);
    edit(a, |v, tree, n| {
        let template = v.get(k).ok_or("no hay ese efecto")?;
        let key = block_key(&template.ef, &template.trig).ok_or("ese efecto no anima ninguna forma")?;
        if !paragraphs.iter().any(|p| p.1) {
            return Err("esa forma no tiene texto".into());
        }
        let block: Vec<usize> = (0..v.len()).filter(|j| block_key(&v[*j].ef, &v[*j].trig).as_ref() == Some(&key)).collect();
        let first = block[0];
        let (start, del, dur) = (v[first].start, delay(&v[first].ef), duration(&v[k].ef));
        let trig = v[first].trig.clone();
        let new = built(&v[k].ef, level, &paragraphs, (start, del, dur), &trig, tree, n);
        for j in block.iter().rev() {
            v.remove(*j);
        }
        let at = first.min(v.len());
        v.splice(at..at, new);
        Ok(())
    })
}

/// An effect for the whole text, or one for each paragraph down to a level. `(start, delay, length)`
/// are those of the first one.
fn built(model: &Elem, level: Option<u8>, paragraphs: &[(u8, bool)], (start, del, dur): (Start, u32, u32), trig: &Option<String>, tree: &mut Tree, n: &mut u32) -> Vec<Item> {
    let mut new = vec![];
    let fresh = |para: Option<u32>, start: Start, del: u32, tree: &mut Tree, n: &mut u32| {
        let mut e = tree.copy(model);
        renumber(&mut e, n);
        set_paragraph(&mut e, para, tree);
        set_delay(&mut e, del);
        if dur > 1 {
            scale(&mut e, dur);
        }
        Item { ef: e, start, trig: trig.clone() }
    };
    match level {
        None => new.push(fresh(None, start, del, tree, n)),
        Some(l) => {
            for (i, (lvl, _)) in paragraphs.iter().enumerate().filter(|(_, p)| p.1) {
                let s = match (new.is_empty(), *lvl < l.max(1)) {
                    (true, _) => start,
                    (false, true) if start == Start::Click => Start::Click,
                    (false, true) => start,
                    (false, false) => Start::WithPrevious,
                };
                let d = if new.is_empty() { del } else { 0 };
                new.push(fresh(Some(i as u32), s, d, tree, n));
            }
        }
    }
    new
}

/// Gives shapes these effects, with the path of those that move them, at the end of what the slide
/// plays by itself. All of them at once: each change goes over the whole slide.
pub(crate) fn append(a: &mut Tree, shapes: &[u32], effects: &[(PaneEffect, Option<String>)]) -> R<()> {
    let p = a.root.prefix().to_string();
    let own: HashMap<u32, String> = every_shape(&a.root).into_iter().filter_map(|f| Some((f.id, own_id(f)?))).collect();
    let spids: Vec<&String> = shapes.iter().filter_map(|id| own.get(id)).collect();
    if spids.is_empty() {
        return Err("elige una forma para animarla".into());
    }
    let by_paragraphs = effects.iter().any(|x| x.0.build_level.is_some());
    let paragraphs: Vec<Vec<(u8, bool)>> = spids.iter().map(|s| if by_paragraphs { paragraphs_of(&a.root, s) } else { vec![] }).collect();
    // Something has to play for there to be where to put them.
    let seeded = a.root.child_mut("timing").and_then(crate::animation::root_list).is_none();
    if seeded {
        crate::animation::add(a, &shapes[..1], Effect::Appear, false)?;
    }
    edit(a, |v, tree, n| {
        if seeded {
            v.clear();
        }
        for (spid, paragraphs) in spids.iter().zip(&paragraphs) {
            for (x, path) in effects {
                let Some(effect) = x.effect else { continue };
                let click = tree.from_text(&click_xml(&p, &[spid.to_string()], effect, x.output, n));
                let mut ef = extract_effect(click).ok_or("no se puede")?;
                if let Some(d) = path {
                    write_path(&mut ef, d);
                }
                options::write(tree, &mut ef, &x.options);
                let level = x.build_level.filter(|_| paragraphs.iter().any(|p| p.1));
                v.extend(built(&ef, level, paragraphs, (x.start, x.delay_ms.min(MAX_MS), x.dur_ms.min(MAX_MS)), &None, tree, n));
            }
        }
        if v.len() > MAX_EFFECTS {
            return Err("son demasiados efectos para una diapositiva".into());
        }
        Ok(())
    })
}

/// Moves effect `k` (with the rest of its paragraph build) to the sequence started by a click on
/// `trigger` (a shape's tree id), or back to the slide's clicks.
pub fn set_trigger(a: &mut Tree, k: usize, trigger: Option<u32>) -> R<()> {
    let spid = match trigger {
        Some(t) => Some(crate::animation::own_ids(&a.root, &[t]).into_iter().next().ok_or("esa forma no se puede usar")?),
        None => None,
    };
    edit(a, |v, _, _| {
        let key = block_key(&v.get(k).ok_or("no hay ese efecto")?.ef, &v[k].trig);
        let block: Vec<usize> = (0..v.len()).filter(|j| block_key(&v[*j].ef, &v[*j].trig) == key).collect();
        let mut moved = vec![];
        for j in block.iter().rev() {
            moved.push(v.remove(*j));
        }
        moved.reverse();
        for (i, m) in moved.iter_mut().enumerate() {
            m.trig = spid.clone();
            // A trigger's first effect is what its click plays.
            if i == 0 {
                m.start = Start::Click;
            }
        }
        // At the end of the sequence it goes to.
        let at = v.iter().rposition(|x| x.trig == spid).map_or(if spid.is_none() { v.iter().position(|x| x.trig.is_some()).unwrap_or(v.len()) } else { v.len() }, |p| p + 1);
        v.splice(at..at, moved);
        Ok(())
    })
}

/// Relationship id and name of the sound in a `subTnLst`.
fn sound_target(l: &Elem) -> Option<(String, String)> {
    let mut r = None;
    l.walk(&mut |e| {
        if r.is_none() && e.is("sndTgt") {
            r = e.attr("embed").map(|i| (i, e.attr("name").unwrap_or_default()));
        }
    });
    r
}

/// The effects that change together with `k`: a text built by paragraphs does as a whole.
fn block(v: &[Item], k: usize) -> R<Vec<usize>> {
    let x = v.get(k).ok_or("no hay ese efecto")?;
    let key = block_key(&x.ef, &x.trig);
    let paragraphs = targets_of(&x.ef).into_iter().next().is_some_and(|t| t.1.is_some());
    Ok(if paragraphs { (0..v.len()).filter(|j| block_key(&v[*j].ef, &v[*j].trig) == key).collect() } else { vec![k] })
}

/// The first effect of the slide's clicks that plays the clip `spid`: its position, start and
/// whether it is the one the slide comes in with.
pub(crate) fn plays(root: &Elem, spid: &str) -> Option<(usize, Start)> {
    let v = primary(root).and_then(children_of).and_then(flat)?;
    let k = v.iter().position(|(e, _)| e.child("cTn").and_then(effect_of).is_some_and(|x| x.0 == Effect::Media(Call::Play)) && targets_of(e).iter().any(|t| t.0 == spid))?;
    Some((k, v[k].1))
}
/// Plays the clip `spid`, of that length, in the slide's clicks: as the first thing (`first`) or
/// after what there is. The effect that already did goes (`None`: only that).
pub(crate) fn set_plays(a: &mut Tree, spid: &str, start: Option<(Start, bool)>, length: u32) -> R<()> {
    if !editable(&a.root) {
        return Err(CANNOT.into());
    }
    let was = plays(&a.root, spid);
    if was.is_none() && start.is_none() {
        return Ok(());
    }
    let p = a.root.prefix().to_string();
    let s = ooxml::tree::escape(spid);
    edit(a, |v, tree, n| {
        // Where it was, unless it has to be the first or no longer is.
        let old = was.map(|(k, _)| (k, v.remove(k)));
        let Some((start, first)) = start else { return Ok(()) };
        let main = v.iter().position(|x| x.trig.is_some()).unwrap_or(v.len());
        let at = match &old {
            _ if first => 0,
            Some((k, _)) if *k > 0 => (*k).min(main),
            _ => main,
        };
        let ef = match old {
            Some((_, x)) => x.ef,
            None => {
                let (a, b) = (*n, *n + 1);
                *n += 2;
                tree.from_text(&format!("<{p}:par><{p}:cTn id=\"{a}\" presetID=\"1\" presetClass=\"mediacall\" presetSubtype=\"0\" fill=\"hold\" nodeType=\"afterEffect\"><{p}:stCondLst><{p}:cond delay=\"0\"/></{p}:stCondLst><{p}:childTnLst><{p}:cmd type=\"call\" cmd=\"playFrom(0.0)\"><{p}:cBhvr><{p}:cTn id=\"{b}\" dur=\"{}\" fill=\"hold\"/><{p}:tgtEl><{p}:spTgt spid=\"{s}\"/></{p}:tgtEl></{p}:cBhvr></{p}:cmd></{p}:childTnLst></{p}:cTn></{p}:par>", length.max(1)))
            }
        };
        v.insert(at, Item { ef, start, trig: None });
        Ok(())
    })
}

/// Repeats, rewinding, smooth ends and text by words or letters of effect `k`.
pub fn set_options(a: &mut Tree, k: usize, o: &Options) -> R<()> {
    edit(a, |v, tree, _| {
        for j in block(v, k)? {
            options::write(tree, &mut v[j].ef, o);
        }
        Ok(())
    })
}

/// The path of effect `k`, which must be a motion path (`anim::path::drawn` makes one).
pub fn set_path(a: &mut Tree, k: usize, d: &str) -> R<()> {
    edit(a, |v, _, _| if write_path(&mut v.get_mut(k).ok_or("no hay ese efecto")?.ef, d) { Ok(()) } else { Err("ese efecto no es una trayectoria".into()) })
}
/// Whether the effect had one to change.
fn write_path(ef: &mut Elem, d: &str) -> bool {
    let mut done = false;
    ef.walk_mut(&mut |e| {
        if e.is("animMotion") && !done {
            e.set_attr("path", d);
            e.set_attr("ptsTypes", "");
            e.remove("rCtr");
            done = true;
        }
    });
    done
}

/// The sound effect `k` plays when it starts: relationship id and name.
pub fn set_sound(a: &mut Tree, k: usize, sound: Option<(&str, &str)>) -> R<()> {
    let p = a.root.prefix().to_string();
    edit(a, |v, tree, n| {
        let Some(c) = v.get_mut(k).ok_or("no hay ese efecto")?.ef.child_mut("cTn") else { return Err(CANNOT.into()) };
        if let Some(l) = c.child_mut("subTnLst") {
            l.children.retain(|h| !matches!(h, Child::E(e) if e.is("audio")));
            if l.elems().next().is_none() {
                c.remove("subTnLst");
            }
        }
        let Some((rel, name)) = sound else { return Ok(()) };
        let own = c.attr("id").unwrap_or_default();
        let (rel, name) = (ooxml::tree::escape(rel), ooxml::tree::escape(name));
        let audio = format!("<{p}:audio><{p}:cMediaNode><{p}:cTn id=\"{n}\" display=\"0\" masterRel=\"sameClick\"><{p}:stCondLst><{p}:cond evt=\"begin\" delay=\"0\"><{p}:tn val=\"{own}\"/></{p}:cond></{p}:stCondLst><{p}:endCondLst><{p}:cond evt=\"onStopAudio\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:endCondLst></{p}:cTn><{p}:tgtEl><{p}:sndTgt xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"{rel}\" name=\"{name}\"/></{p}:tgtEl></{p}:cMediaNode></{p}:audio>");
        *n += 1;
        let x = tree.from_text(&format!("<{p}:subTnLst>{audio}</{p}:subTnLst>"));
        match c.child_mut("subTnLst") {
            Some(l) => l.children.extend(x.children),
            None => insert(c, x, &options::CTN_ORDER),
        }
        Ok(())
    })
}

/// Gives new `cTn` ids to a copied effect; what refers to them (its sound) follows.
fn renumber(e: &mut Elem, n: &mut u32) {
    let mut new: BTreeMap<String, String> = BTreeMap::new();
    e.walk_mut(&mut |x| {
        if x.is("cTn") {
            if let Some(old) = x.attr("id") {
                new.insert(old, n.to_string());
                x.set_attr("id", &n.to_string());
                *n += 1;
            }
        }
    });
    e.walk_mut(&mut |x| {
        if x.is("tn") {
            if let Some(v) = x.attr("val").and_then(|v| new.get(&v)) {
                x.set_attr("val", v);
            }
        }
    });
}

/// Points every target of an effect at one paragraph of its shape (or the whole shape).
fn set_paragraph(e: &mut Elem, para: Option<u32>, tree: &mut Tree) {
    let p = e.prefix().to_string();
    let mut ids = vec![];
    e.walk(&mut |x| {
        if x.is("spTgt") {
            ids.push(x.id);
        }
    });
    for id in ids {
        let el = para.map(|k| tree.from_text(&format!("<{p}:txEl><{p}:pRg st=\"{k}\" end=\"{k}\"/></{p}:txEl>")));
        if let Some(t) = e.find_mut(id) {
            t.children.retain(|h| !matches!(h, Child::E(x) if x.is("txEl") || x.is("bg") || x.is("subSp") || x.is("oleChartEl") || x.is("inkTgt")));
            t.children.extend(el.map(Child::E));
        }
    }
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

/// Takes the sequences apart into their effects, lets `f` change them, and rebuilds the clicks
/// and groups around them, and the trigger sequences. The build list follows; empty sequences
/// go, and the timing with them when nothing is left.
fn edit(a: &mut Tree, f: impl FnOnce(&mut Vec<Item>, &mut Tree, &mut u32) -> R<()>) -> R<()> {
    edit_boxed(a, Box::new(f))
}
/// Once for every change, not a copy for each.
fn edit_boxed(a: &mut Tree, f: Box<dyn FnOnce(&mut Vec<Item>, &mut Tree, &mut u32) -> R<()> + '_>) -> R<()> {
    let p = a.root.prefix().to_string();
    if !editable(&a.root) {
        return Err(CANNOT.into());
    }
    let seqs: Vec<(Option<String>, u32, u32, Vec<Start>)> = sequences(&a.root).into_iter().map(|(t, s, l)| (t, s.id, l.id, flat(l).map(|v| v.into_iter().map(|x| x.1).collect()).unwrap_or_default())).collect();
    if seqs.is_empty() && a.root.child_mut("timing").and_then(crate::animation::root_list).is_none() {
        return Err("esta diapositiva no tiene animaciones".into());
    }
    let main_seq = seqs.iter().find(|s| s.0.is_none()).map(|s| s.1);
    let seq_id = primary(&a.root).and_then(|s| s.child("cTn")).and_then(|c| c.attr("id")).unwrap_or_else(|| "2".into());
    let mut n = crate::animation::first_free_id(&a.root)?;
    // Out of the tree: clicks, then groups, then effects.
    let mut v = vec![];
    for (trig, _, list_id, starts) in &seqs {
        let Some(l) = a.root.find_mut(*list_id) else { continue };
        let clics: Vec<Elem> = l.children.drain(..).filter_map(|h| match h {
            Child::E(e) => Some(e),
            _ => None,
        }).collect();
        let mut effects = vec![];
        for mut click in clics {
            for mut g in children_of_mut(&mut click).map(|l| std::mem::take(&mut l.children)).unwrap_or_default().into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }) {
                effects.extend(children_of_mut(&mut g).map(|l| std::mem::take(&mut l.children)).unwrap_or_default().into_iter().filter_map(|h| if let Child::E(e) = h { Some(e) } else { None }));
            }
        }
        v.extend(effects.into_iter().zip(starts.iter().copied()).map(|(ef, start)| Item { ef, start, trig: trig.clone() }));
    }
    // The trigger sequences are written again from their effects.
    for (_, seq, _, _) in seqs.iter().filter(|s| s.0.is_some()) {
        remove_elem(&mut a.root, *seq);
    }
    let r = f(&mut v, a, &mut n);
    let (main, others): (Vec<Item>, Vec<Item>) = v.into_iter().partition(|x| x.trig.is_none());
    let main: Vec<(Elem, Start)> = main.into_iter().map(|x| (x.ef, x.start)).collect();
    let root_list = a.root.child("timing").and_then(|t| t.child("tnLst")).and_then(|l| l.child("par")).and_then(children_of).map(|l| l.id).ok_or(CANNOT)?;
    match main_seq {
        Some(s) if !main.is_empty() => {
            let new_ones = rebuild(a, &p, &seq_id, main, &mut n, false);
            if let Some(l) = a.root.find_mut(s).and_then(children_of_mut) {
                l.children.extend(new_ones.into_iter().map(Child::E));
            }
        }
        // An empty sequence is not valid: it goes.
        Some(s) => {
            remove_elem(&mut a.root, s);
        }
        None if !main.is_empty() => {
            let id = n;
            n += 1;
            let text = format!("<{p}:seq concurrent=\"1\" nextAc=\"seek\"><{p}:cTn id=\"{id}\" dur=\"indefinite\" nodeType=\"mainSeq\"><{p}:childTnLst/></{p}:cTn><{p}:prevCondLst><{p}:cond evt=\"onPrev\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:prevCondLst><{p}:nextCondLst><{p}:cond evt=\"onNext\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:nextCondLst></{p}:seq>");
            let mut seq = a.from_text(&text);
            let new_ones = rebuild(a, &p, &id.to_string(), main, &mut n, false);
            if let Some(l) = children_of_mut(&mut seq) {
                l.children.extend(new_ones.into_iter().map(Child::E));
            }
            if let Some(l) = a.root.find_mut(root_list) {
                l.children.insert(0, Child::E(seq));
            }
        }
        None => {}
    }
    // One sequence per trigger, in the order they come.
    let mut order: Vec<String> = vec![];
    for x in &others {
        if let Some(t) = x.trig.as_ref().filter(|t| !order.contains(t)) {
            order.push(t.clone());
        }
    }
    let mut others = others;
    for t in order {
        let (mine, rest): (Vec<Item>, Vec<Item>) = others.into_iter().partition(|x| x.trig.as_ref() == Some(&t));
        others = rest;
        let id = n;
        n += 1;
        let t = ooxml::tree::escape(&t);
        let cond = format!("<{p}:cond evt=\"onClick\" delay=\"0\"><{p}:tgtEl><{p}:spTgt spid=\"{t}\"/></{p}:tgtEl></{p}:cond>");
        let text = format!("<{p}:seq concurrent=\"1\" nextAc=\"seek\"><{p}:cTn id=\"{id}\" restart=\"whenNotActive\" fill=\"hold\" evtFilter=\"cancelBubble\" nodeType=\"interactiveSeq\"><{p}:stCondLst>{cond}</{p}:stCondLst><{p}:endSync evt=\"end\" delay=\"0\"><{p}:rtn val=\"all\"/></{p}:endSync><{p}:childTnLst/></{p}:cTn><{p}:nextCondLst>{cond}</{p}:nextCondLst></{p}:seq>");
        let mut seq = a.from_text(&text);
        let new_ones = rebuild(a, &p, &id.to_string(), mine.into_iter().map(|x| (x.ef, x.start)).collect(), &mut n, true);
        if let Some(l) = children_of_mut(&mut seq) {
            l.children.extend(new_ones.into_iter().map(Child::E));
        }
        if let Some(l) = a.root.find_mut(root_list) {
            l.children.push(Child::E(seq));
        }
    }
    r?;
    sync_build_list(a);
    // Nothing left in the timing (no sequence, no sound): it all goes.
    let is_blank = a.root.find(root_list).is_none_or(|l| l.elems().next().is_none());
    if is_blank {
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("timing")));
    }
    Ok(())
}

/// Takes an element out of the tree, wherever it is.
fn remove_elem(root: &mut Elem, id: u32) -> Option<Elem> {
    let path = root.path(id)?;
    let (last, up) = path.split_last()?;
    let parent = root.at_path_mut(up)?;
    match parent.children.remove(*last) {
        Child::E(e) => Some(e),
        _ => None,
    }
}

/// Clicks and groups around the effects, in order.
fn rebuild(a: &mut Tree, p: &str, seq_id: &str, v: Vec<(Elem, Start)>, n: &mut u32, interactive: bool) -> Vec<Elem> {
    let mut next = || {
        *n += 1;
        *n - 1
    };
    let texts = Texts::of(&a.root);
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
            let auto = if k == 0 && start != Start::Click && !interactive { format!("<{p}:cond evt=\"onBegin\" delay=\"0\"><{p}:tn val=\"{seq_id}\"/></{p}:cond>") } else { String::new() };
            // A trigger's clicks play as soon as the shape is clicked.
            let wait = if interactive { "0" } else { "indefinite" };
            let s = format!("<{p}:par><{p}:cTn id=\"{}\" fill=\"hold\"><{p}:stCondLst><{p}:cond delay=\"{wait}\"/>{auto}</{p}:stCondLst><{p}:childTnLst/></{p}:cTn></{p}:par>", next());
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
        fin_grupo = fin_grupo.max(ini_grupo.saturating_add(texts.end(&ef)));
        let group = clics.last_mut().and_then(children_of_mut).and_then(|l| l.elems_mut().last());
        if let Some(l) = group.and_then(children_of_mut) {
            l.children.push(Child::E(ef));
        }
    }
    clics
}

/// The build list names the shapes with text that are animated, once per effect group id.
pub(crate) fn sync_build_list(a: &mut Tree) {
    let p = a.root.prefix().to_string();
    let Some(t) = a.root.child("timing") else { return };
    let mut used: BTreeSet<(String, String)> = BTreeSet::new();
    // Those built paragraph by paragraph.
    let mut by_para: BTreeSet<(String, String)> = BTreeSet::new();
    if let Some(l) = t.child("tnLst") {
        l.walk(&mut |e| {
            if e.is("par") {
                if let Some(g) = e.child("cTn").filter(|c| c.attr("presetClass").is_some()).and_then(|c| c.attr("grpId")) {
                    for (s, para) in targets_of(e) {
                        if para.is_some() {
                            by_para.insert((s.clone(), g.clone()));
                        }
                        used.insert((s, g.clone()));
                    }
                }
            }
        });
    }
    let with_text: BTreeSet<String> = every_shape(&a.root).into_iter().filter(|f| f.is("sp") && f.child("txBody").is_some()).filter_map(own_id).collect();
    let already: BTreeSet<(String, String)> = t.child("bldLst").into_iter().flat_map(|l| l.elems()).filter_map(|b| Some((b.attr("spid")?, b.attr("grpId")?))).collect();
    let missing: Vec<(String, String)> = used.iter().filter(|u| with_text.contains(&u.0) && !already.contains(*u)).cloned().collect();
    let new_ones: Vec<Elem> = missing.iter().map(|u| {
        let how = if by_para.contains(u) { "build=\"p\"" } else { "animBg=\"1\"" };
        a.from_text(&format!("<{p}:bldP spid=\"{}\" grpId=\"{}\" {how}/>", u.0, u.1))
    }).collect();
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
        // An entry says whether the text comes in paragraph by paragraph or as one piece.
        for b in l.elems_mut().filter(|b| b.is("bldP")) {
            let Some(u) = b.attr("spid").zip(b.attr("grpId")) else { continue };
            let p = b.attr("build").as_deref() == Some("p");
            if by_para.contains(&u) && !p {
                b.set_attr("build", "p");
                b.remove_attr("animBg");
            } else if !by_para.contains(&u) && p {
                b.remove_attr("build");
                b.remove_attr("bldLvl");
                b.set_attr("animBg", "1");
            }
        }
        l.children.extend(new_ones.into_iter().map(Child::E));
        if l.elems().next().is_none() {
            t.remove("bldLst");
        }
    }
}

#[cfg(test)]
#[path = "animation_pane_tests.rs"]
mod tests;
