//! The orders that change a document, in the process that has its copy. Each one is what somebody would do in
//! the window: they go to the same editors, so they can do the same and refuse the same. If one of them fails
//! nothing is saved.
use super::json::{object, Json};
use super::look;
use crate::ui::Open;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod cells;
mod chart;
mod slides;
mod text;

type R<T> = Result<T, String>;

/// Some words of who asks, to say them again.
fn short(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(60).collect()
}
/// A colour: `None` if it is not said, `Some(None)` if it is none or the automatic one.
#[allow(clippy::option_option)]
fn color(a: &Json, k: &str) -> R<Option<Option<u32>>> {
    let Some(s) = a.get(k).str() else { return Ok(None) };
    if ["auto", "none"].contains(&s) {
        return Ok(Some(None));
    }
    let n = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|h| u32::from_str_radix(h, 16).ok());
    n.map(|n| Some(Some(n))).ok_or_else(|| format!("{k} must be like #1F4E79."))
}
fn grid<'a>(a: &'a Json, k: &str) -> Vec<&'a [Json]> {
    a.get(k).list().unwrap_or_default().iter().map(|r| r.list().unwrap_or_default()).collect()
}
/// Who the changes are said to be of. Always with its mark: they are not of the person whose name is given.
fn signed(name: Option<&str>) -> String {
    let n = short(name.unwrap_or_default());
    let n = n.trim().trim_end_matches(MARK).trim();
    if n.is_empty() { "AI agent".into() } else { format!("{n} {MARK}") }
}
const MARK: &str = "(AI agent)";
/// The formats that can say who changed what.
fn tracks(ext: &str) -> bool {
    ["docx", "docm", "dotx", "dotm", "odt", "ott", "rtf"].contains(&ext)
}

/// Does what is asked for and leaves the document in `out`. What is said of it.
pub fn run(o: &mut Open, tool: &str, args: &Json, out: &Path) -> R<Json> {
    let kind = match tool {
        "edit_text" => o.text().map(drop),
        "edit_cells" => o.workbook().map(drop),
        _ => o.presentation().map(drop),
    };
    kind?;
    let edits = args.get("edits").list().unwrap_or_default();
    let ext = out.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let tracked = tool == "edit_text" && args.get("track_changes").bool().unwrap_or(true) && tracks(&ext);
    let author = &signed(args.get("author").str());
    let mut was = None;
    match tool {
        "edit_text" => was = Some(text::begin(o.text()?, tracked, author)),
        "edit_cells" => o.workbook()?.0.sign_as(author),
        _ => {}
    }
    let (others, mut outward, mut raw) = (if tool == "edit_cells" { cells::others(o.workbook()?.1) } else { 0 }, 0, BTreeMap::new());
    let values = ["csv", "tsv"].contains(&&*ext);
    if tool == "edit_cells" {
        let l = o.workbook()?.1;
        outward = cells::outward(l);
        if values {
            raw = cells::raw(l);
        }
    }
    let (mut results, mut written) = (vec![], BTreeSet::new());
    for (i, a) in edits.iter().enumerate() {
        let name = a.get("action").str().unwrap_or_default();
        let r = match tool {
            "edit_text" => text::one(o, name, a),
            "edit_cells" => cells::one(o, name, a, &mut written),
            _ => slides::one(o, name, a, author),
        };
        let r = match r {
            Ok(_) if tool == "edit_cells" && cells::others(o.workbook()?.1) > others => Err(cells::OTHERS.into()),
            // Those that take formulas somewhere else.
            Ok(_) if ["fill", "copy_sheet"].contains(&name) && tool == "edit_cells" && cells::outward(o.workbook()?.1) > outward => Err(cells::COPIED.into()),
            r => r,
        };
        if tool == "edit_cells" && outward > 0 {
            // Taking one away does not make room for another.
            outward = outward.min(cells::outward(o.workbook()?.1));
        }
        match r {
            Ok(Json::Object(mut v)) => {
                v.insert(0, ("edit".into(), i.into()));
                results.push(Json::Object(v));
            }
            Ok(_) => {}
            Err(e) => {
                let e = crate::lang::sentence(if e.is_empty() { "It cannot be done there." } else { &e });
                let end = if e.ends_with(['.', '!', '?']) { "" } else { "." };
                return Err(format!("edits[{i}] ({name}): {e}{end} Nothing has been changed."));
            }
        }
    }
    if tool == "edit_cells" {
        let l = o.workbook()?.1;
        if cells::outward(l) > outward {
            return Err(format!("{} Nothing has been changed.", cells::COPIED));
        }
        if values {
            cells::no_more_raw(l, &raw).map_err(|e| format!("{e} Nothing has been changed."))?;
        }
    }
    let mut v = object! {"edits_done": edits.len(), "results": results};
    let Json::Object(o_) = &mut v else { return Ok(Json::Null) };
    if tool == "edit_cells" {
        o_.extend(cells::after(o, &written)?);
        o_.extend(super::look::going_out(o.workbook()?.1));
    }
    if let Some(was) = was {
        let e = o.text()?;
        o_.push(("tracked".into(), e.doc.track_changes.into()));
        if e.doc.track_changes && std::mem::take(&mut e.unrecorded) {
            o_.push(("not_tracked".into(), "Some of the changes are of a kind that is not noted down as a tracked change: tell the user which ones you have made.".into()));
        }
        e.doc.track_changes = was;
        if std::mem::take(&mut e.unlinked) {
            o_.push(("unlinked".into(), "A field that took its value from the data of the document now only has the text written in it, and those data are the same as before: tell the user.".into()));
        }
    }
    Ok(v)
}

/// A new document, blank or with something in it.
pub fn begin(o: &mut Open, text: &str, out: &Path) -> R<()> {
    match o.kind() {
        "workbook" => {
            cells::from_csv(o, text)?;
            let values = out.extension().is_some_and(|e| e.eq_ignore_ascii_case("csv") || e.eq_ignore_ascii_case("tsv"));
            if values { cells::no_more_raw(o.workbook()?.1, &BTreeMap::new()) } else { Ok(()) }
        }
        "slides" => slides::from_outline(o, text),
        _ => Ok(()),
    }
}
