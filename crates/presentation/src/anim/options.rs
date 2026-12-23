//! Timing options of an effect that go on its own `cTn`: repeating, rewinding, going back,
//! smooth start and end, and text by words or letters (`p:iterate`).
use ooxml::tree::{insert, Child, Elem, Tree};

/// How many times an effect plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Once,
    /// Thousandths of a time, as in the file.
    Times(u32),
    UntilClick,
    UntilSlideEnd,
}
/// How the text of a shape comes in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextBy {
    #[default]
    All,
    Word,
    Letter,
}
/// What becomes of a shape after its effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct After {
    /// It takes this colour (`animation::THEME` if it is not a plain one); `None`: it is hidden.
    pub dim: Option<u32>,
    /// With the next click, and not as soon as the effect ends.
    pub next: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub repeat: Repeat,
    /// Goes back to how it was when it ends.
    pub rewind: bool,
    /// Plays forwards and then backwards.
    pub auto_reverse: bool,
    pub smooth_start: bool,
    pub smooth_end: bool,
    pub text: TextBy,
    /// Wait between words or letters, in per cent of the effect's length.
    pub gap: u32,
    pub after: Option<After>,
}
/// Wait between words or letters unless another is chosen, as in PowerPoint.
pub const GAP: u32 = 10;
/// Most words or letters of a text that come in one by one.
pub const MAX_ITEMS: usize = 2000;

pub(crate) const CTN_ORDER: [&str; 6] = ["stCondLst", "endCondLst", "endSync", "iterate", "childTnLst", "subTnLst"];

pub(crate) fn yes(e: &Elem, k: &str) -> bool {
    matches!(e.attr(k).as_deref(), Some("1" | "true"))
}
/// A fraction written in hundred-thousandths.
pub(crate) fn fraction(e: &Elem, k: &str) -> f32 {
    e.attr(k).and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).map_or(0., |v| (v / 100_000.).clamp(0., 1.))
}
pub(crate) fn repeat_of(c: &Elem) -> Repeat {
    match c.attr("repeatCount").as_deref() {
        Some("indefinite") => {
            let click = c.child("endCondLst").is_some_and(|l| l.elems().any(|x| x.attr("evt").as_deref() == Some("onNext")));
            if click { Repeat::UntilClick } else { Repeat::UntilSlideEnd }
        }
        Some(n) => match n.parse::<u32>() {
            Ok(n) if n != 1000 && n > 0 => Repeat::Times(n.min(1_000_000)),
            _ => Repeat::Once,
        },
        None => Repeat::Once,
    }
}
/// Words or letters, and the wait between them in milliseconds for an effect of that length.
pub(crate) fn iterate_of(c: &Elem, dur_ms: u32) -> Option<(TextBy, f32)> {
    let it = c.child("iterate")?;
    let by = match it.attr("type").as_deref() {
        Some("wd") => TextBy::Word,
        Some("lt") => TextBy::Letter,
        _ => return None,
    };
    let num = |n: &str| it.child(n).and_then(|e| e.attr("val")).and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()).filter(|v| v.is_finite());
    let ms = num("tmAbs").or_else(|| num("tmPct").map(|p| p / 100_000. * dur_ms as f32)).unwrap_or(0.);
    Some((by, ms.clamp(0., 600_000.)))
}

/// The behaviour of a `subTnLst` that says what becomes of the shape, if this is one.
fn after_node(e: &Elem) -> Option<After> {
    let b = e.child("cBhvr")?;
    let dim = match e.local() {
        "animClr" => {
            let rgb = e.child("to")?.child("srgbClr").filter(|c| c.elems().next().is_none()).and_then(|c| c.attr("val")).and_then(|v| u32::from_str_radix(&v, 16).ok());
            Some(rgb.map_or(crate::animation::THEME, |c| c & 0xFF_FFFF))
        }
        "set" => {
            let what = b.child("attrNameLst")?.elems().next()?.text();
            let to = e.child("to")?.elems().next()?.attr("val")?;
            (what.trim() == "style.visibility" && to == "hidden").then_some(None)?
        }
        _ => return None,
    };
    Some(After { dim, next: b.child("cTn").and_then(|c| c.attr("masterRel")).as_deref() == Some("nextClick") })
}
/// What becomes of the shape after an effect (its `cTn`), and where it is said.
pub(crate) fn after_of(c: &Elem) -> Option<(After, &Elem)> {
    c.child("subTnLst")?.elems().find_map(|e| Some((after_node(e)?, e)))
}
fn write_after(tree: &mut Tree, c: &mut Elem, p: &str, new: Option<After>) {
    if let Some(l) = c.child_mut("subTnLst") {
        l.children.retain(|h| !matches!(h, Child::E(e) if after_node(e).is_some()));
        if l.elems().next().is_none() {
            c.remove("subTnLst");
        }
    }
    let Some(new) = new else { return };
    // On what the effect itself acts.
    let mut target = None;
    c.walk(&mut |e| {
        if target.is_none() && e.is("tgtEl") && e.child("spTgt").is_some() {
            target = Some(tree.copy(e));
        }
    });
    let Some(target) = target else { return };
    let own = c.attr("id").unwrap_or_default();
    let (rel, wait) = match new.next {
        true => ("nextClick", "/>".to_string()),
        false => ("sameClick", format!("><{p}:stCondLst><{p}:cond evt=\"end\" delay=\"0\"><{p}:tn val=\"{}\"/></{p}:cond></{p}:stCondLst></{p}:cTn>", ooxml::tree::escape(&own))),
    };
    let (open, attr, end) = match new.dim {
        Some(rgb) => (
            format!("<{p}:animClr clrSpc=\"rgb\" dir=\"cw\">"),
            "ppt_c",
            format!("<{p}:to><a:srgbClr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" val=\"{:06X}\"/></{p}:to></{p}:animClr>", rgb & 0xFF_FFFF),
        ),
        None => (format!("<{p}:set>"), "style.visibility", format!("<{p}:to><{p}:strVal val=\"hidden\"/></{p}:to></{p}:set>")),
    };
    let mut l = tree.from_text(&format!("<{p}:subTnLst>{open}<{p}:cBhvr override=\"childStyle\"><{p}:cTn dur=\"1\" fill=\"hold\" display=\"0\" masterRel=\"{rel}\" afterEffect=\"1\"{wait}<{p}:attrNameLst><{p}:attrName>{attr}</{p}:attrName></{p}:attrNameLst></{p}:cBhvr>{end}</{p}:subTnLst>"));
    let mut target = Some(target);
    l.walk_mut(&mut |e| {
        if e.is("cBhvr") {
            if let Some(t) = target.take() {
                insert(e, t, &["cTn", "tgtEl", "attrNameLst"]);
            }
        }
    });
    match c.child_mut("subTnLst") {
        // Before the sound, as PowerPoint writes them.
        Some(old) => _ = old.children.splice(0..0, l.children),
        None => insert(c, l, &CTN_ORDER),
    }
}

/// The options of an effect (its `par`).
pub fn read(ef: &Elem) -> Options {
    let Some(c) = ef.child("cTn") else { return Options::default() };
    let dur = crate::animation::duration(ef);
    let it = iterate_of(c, dur);
    Options {
        repeat: repeat_of(c),
        rewind: c.attr("fill").as_deref() == Some("remove"),
        auto_reverse: yes(c, "autoRev"),
        smooth_start: fraction(c, "accel") > 0.,
        smooth_end: fraction(c, "decel") > 0.,
        text: it.map_or(TextBy::All, |i| i.0),
        gap: it.map_or(GAP, |i| (i.1 / dur.max(1) as f32 * 100.).round() as u32),
        after: after_of(c).map(|a| a.0),
    }
}

/// Writes the options that change on an effect; the rest of its attributes stay.
pub fn write(tree: &mut Tree, ef: &mut Elem, new: &Options) {
    let old = read(ef);
    let p = ef.prefix().to_string();
    let Some(c) = ef.child_mut("cTn") else { return };
    if new.repeat != old.repeat {
        c.remove_attr("repeatCount");
        c.remove_attr("repeatDur");
        if let Some(l) = c.child_mut("endCondLst") {
            l.children.retain(|h| !matches!(h, Child::E(e) if e.attr("evt").as_deref() == Some("onNext")));
            if l.elems().next().is_none() {
                c.remove("endCondLst");
            }
        }
        match new.repeat {
            Repeat::Once => {}
            Repeat::Times(n) => c.set_attr("repeatCount", &n.clamp(100, 1_000_000).to_string()),
            Repeat::UntilClick | Repeat::UntilSlideEnd => c.set_attr("repeatCount", "indefinite"),
        }
        if new.repeat == Repeat::UntilClick {
            let cond = tree.from_text(&format!("<{p}:endCondLst><{p}:cond evt=\"onNext\" delay=\"0\"><{p}:tgtEl><{p}:sldTgt/></{p}:tgtEl></{p}:cond></{p}:endCondLst>"));
            if c.child("endCondLst").is_none() {
                insert(c, cond, &CTN_ORDER);
            }
        }
    }
    if new.rewind != old.rewind {
        c.set_attr("fill", if new.rewind { "remove" } else { "hold" });
    }
    if new.auto_reverse != old.auto_reverse {
        if new.auto_reverse { c.set_attr("autoRev", "1") } else { c.remove_attr("autoRev") }
    }
    for (k, was, on) in [("accel", old.smooth_start, new.smooth_start), ("decel", old.smooth_end, new.smooth_end)] {
        if was != on {
            if on { c.set_attr(k, "50000") } else { c.remove_attr(k) }
        }
    }
    if new.after != old.after {
        write_after(tree, c, &p, new.after);
    }
    if (new.text, new.gap) != (old.text, old.gap) {
        c.remove("iterate");
        let kind = match new.text {
            TextBy::All => return,
            TextBy::Word => "wd",
            TextBy::Letter => "lt",
        };
        let it = tree.from_text(&format!("<{p}:iterate type=\"{kind}\"><{p}:tmPct val=\"{}\"/></{p}:iterate>", new.gap.min(1000) * 1000));
        insert(c, it, &CTN_ORDER);
    }
}

/// Words or letters of a text, as the show counts them: blanks do not wait.
pub fn count_items(text: &str, by: TextBy) -> usize {
    match by {
        TextBy::All => 1,
        TextBy::Word => text.split_whitespace().take(MAX_ITEMS).count().max(1),
        TextBy::Letter => text.chars().filter(|c| !c.is_whitespace()).take(MAX_ITEMS).count().max(1),
    }
}

/// How long an effect keeps the ones after it waiting: with its words or letters (of `text`), its
/// repeats and the way back. One that never ends counts once.
pub fn whole_length(ef: &Elem, text: &str) -> u32 {
    let d = crate::animation::duration(ef);
    let Some(c) = ef.child("cTn") else { return d };
    let mut t = d as f64;
    if let Some((by, gap)) = iterate_of(c, d) {
        t += gap as f64 * (count_items(text, by) - 1) as f64;
    }
    if yes(c, "autoRev") {
        t *= 2.;
    }
    if let Repeat::Times(n) = repeat_of(c) {
        t *= n as f64 / 1000.;
    }
    t.min(3_600_000.) as u32
}
