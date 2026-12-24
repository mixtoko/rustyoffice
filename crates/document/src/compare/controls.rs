//! Form controls whose value is a tracked change: what they say of it (that it is only the hint, or
//! that the box is ticked) is not tracked, and goes back with the value.
use super::resolve::{deletes, is_wrapper};
use crate::edit::forms::{glyph, on, SDT_ORDER};
use ooxml::tree::{insert, Child, Elem};
use std::collections::{HashMap, HashSet};

/// The style that Word gives to the hints.
pub(crate) const HINT_STYLE: &str = "PlaceholderText";

/// The runs with text of a control: those that stay as they were, inserted and deleted.
#[derive(Default)]
struct Runs<'a> {
    plain: Vec<&'a Elem>,
    new: Vec<&'a Elem>,
    gone: Vec<&'a Elem>,
    /// One of the marks, which goes when it is resolved.
    mark: Option<u32>,
}
fn runs_of(c: &Elem) -> Runs<'_> {
    fn go<'a>(e: &'a Elem, now: Option<bool>, v: &mut Runs<'a>) {
        for x in e.elems().filter(|x| !x.local().ends_with("Pr")) {
            if x.is("r") {
                match now {
                    None => v.plain.push(x),
                    Some(false) => v.new.push(x),
                    Some(true) => v.gone.push(x),
                }
            } else if is_wrapper(x) {
                v.mark = v.mark.or(Some(x.id));
                go(x, Some(deletes(x) || now == Some(true)), v);
            } else {
                go(x, now, v);
            }
        }
    }
    let mut v = Runs::default();
    go(c, None, &mut v);
    v
}
/// It is a hint, and not a value with a format of its own.
pub(crate) fn is_hint(r: &Elem, pr: &Elem) -> bool {
    let style = |r: Option<&Elem>| r.and_then(|q| q.child("rStyle")).and_then(|s| s.attr("val"));
    style(r.child("rPr")).is_some_and(|s| s.to_lowercase().contains("placeholder") || pr.child("placeholder").is_some() && style(pr.child("rPr")).as_ref() != Some(&s))
}

/// What has to be seen to when the changes of a control are resolved.
pub(crate) enum Swap {
    /// It had its hint, and has something else; the number of a mark.
    Hint(u32),
    /// It had a value, and has its hint.
    Value,
    Box,
    /// Nothing but how the hint is written.
    Other,
}
pub(crate) fn swap(e: &Elem) -> Option<Swap> {
    if !e.is("sdt") {
        return None;
    }
    let (pr, v) = (e.child("sdtPr")?, runs_of(e.child("sdtContent")?));
    let mark = v.mark?;
    if pr.child("checkbox").is_some() {
        return Some(Swap::Box);
    }
    // Those there were before.
    let old = v.plain.len() + v.gone.len();
    let hints = v.plain.iter().chain(&v.gone).filter(|r| is_hint(r, pr)).count();
    match pr.child("showingPlcHdr") {
        None if old > 0 && hints == old => Some(Swap::Hint(mark)),
        Some(_) if old > 0 && hints == 0 => Some(Swap::Value),
        _ => Some(Swap::Other),
    }
}
/// Once some of its changes are resolved, all of them if it has to do anything.
pub(crate) fn settle(e: &mut Elem, s: &Swap) {
    let (Some(pr), Some(c)) = (e.child("sdtPr"), e.child("sdtContent")) else { return };
    let v = runs_of(c);
    if v.mark.is_some() || v.plain.is_empty() {
        return;
    }
    let hints = v.plain.iter().filter(|r| is_hint(r, pr)).count();
    let all = hints == v.plain.len();
    let mut text = String::new();
    v.plain.iter().for_each(|r| r.elems().filter(|t| t.is("t")).for_each(|t| text += &t.text()));
    let Some(pr) = e.child_mut("sdtPr") else { return };
    let pre = pr.prefix().to_string();
    let named = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") };
    match s {
        Swap::Hint(id) if all => {
            if pr.child("showingPlcHdr").is_none() {
                insert(pr, Elem::new(*id, &named("showingPlcHdr")), SDT_ORDER);
            }
            // Of nothing chosen, nothing is said.
            for x in pr.elems_mut() {
                x.remove_attr(&named("fullDate"));
                x.remove_attr(&named("lastValue"));
            }
        }
        Swap::Value if hints == 0 => {
            pr.remove("showingPlcHdr");
        }
        Swap::Box => {
            let Some(b) = pr.child_mut("checkbox") else { return };
            let Some(ticked) = [true, false].into_iter().find(|k| glyph(b, *k) == text) else { return };
            let q = b.prefix().to_string();
            if let Some(m) = b.child_mut("checked").filter(|m| on(Some(m), true) != ticked) {
                m.set_attr(&if q.is_empty() { "val".into() } else { format!("{q}:val") }, if ticked { "1" } else { "0" });
            }
        }
        _ => {}
    }
    // Ours are known by their colour: the style was only to know them once struck out.
    if let Some(c) = e.child_mut("sdtContent").filter(|_| all) {
        c.walk_mut(&mut |r| {
            if r.is("rPr") && r.child("color").is_some() && r.child("rStyle").and_then(|s| s.attr("val")).as_deref() == Some(HINT_STYLE) {
                r.remove("rStyle");
            }
        });
    }
}
/// The controls of a paragraph that have something of this, and what.
pub(crate) fn swaps(e: &Elem) -> HashMap<u32, Swap> {
    let mut v = HashMap::new();
    e.walk(&mut |x| v.extend(swap(x).map(|s| (x.id, s))));
    v
}
/// It has text in it, though it is all struck out.
pub(crate) fn is_full(e: &Elem) -> bool {
    e.child("sdtContent").is_some_and(|c| {
        let v = runs_of(c);
        v.plain.len() + v.new.len() + v.gone.len() > 0
    })
}
/// The controls of a paragraph with text in them.
pub(crate) fn full(e: &Elem) -> HashSet<u32> {
    let mut v = HashSet::new();
    e.walk(&mut |x| if x.is("sdt") && is_full(x) { v.insert(x.id); });
    v
}
/// Takes out of a paragraph those of these with no text left.
pub(crate) fn drop_emptied(e: &mut Elem, had: &HashSet<u32>) {
    e.children.retain(|h| !matches!(h, Child::E(x) if had.contains(&x.id) && !is_full(x)));
    e.elems_mut().for_each(|x| drop_emptied(x, had));
}
