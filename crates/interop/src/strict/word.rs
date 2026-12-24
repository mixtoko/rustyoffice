//! Text documents: what is referred to is there, and what is numbered is not there twice.
use super::tree::Element;
use super::{Bad, Book};
use std::collections::{HashMap, HashSet};

pub fn check(o: &Book, main: &str, doc: &Element, bad: &mut Bad) {
    let part = |kind: &'static str| o.of(main, kind).next();
    let (mut styles, mut numbers): (HashMap<&str, &str>, HashSet<&str>) = Default::default();
    if let Some((n, e)) = part("styles") {
        let v: Vec<&Element> = e.all("style").collect();
        bad.twice(n, "the style", v.iter().filter_map(|s| s.get("styleId")));
        bad.twice(n, "the name of style", v.iter().filter_map(|s| s.val("name")).map(str::to_lowercase));
        styles = v.iter().filter_map(|s| Some((s.get("styleId")?, s.get("type").unwrap_or("paragraph")))).collect();
        for kind in ["paragraph", "character", "table", "numbering"] {
            if v.iter().filter(|s| s.get("type") == Some(kind) && s.yes("default")).count() > 1 {
                bad.say(n, format!("two {kind} styles are the default"));
            }
        }
        for s in &v {
            for (k, same) in [("basedOn", true), ("next", false), ("link", false)] {
                let Some(to) = s.val(k) else { continue };
                match styles.get(to) {
                    None => bad.say(n, format!("a style has as {k} {to}, that is not there")),
                    Some(t) if same && Some(*t) != s.get("type") => bad.say(n, format!("a style is based on {to}, of another kind")),
                    _ => {}
                }
            }
        }
        // A chain of them that comes back never ends. The ones already looked at end.
        let base: HashMap<&str, &str> = v.iter().filter_map(|s| Some((s.get("styleId")?, s.val("basedOn")?))).collect();
        let mut done = HashSet::new();
        for s in v.iter().filter_map(|s| s.get("styleId")) {
            let (mut at, mut here) = (Some(s), HashSet::new());
            while let Some(b) = at.filter(|b| !done.contains(b)) {
                if !here.insert(b) {
                    bad.say(n, "a style is based on itself");
                    break;
                }
                at = base.get(b).copied();
            }
            done.extend(here);
        }
    }
    if let Some((n, e)) = part("numbering") {
        let kinds: Vec<&str> = e.all("abstractNum").filter_map(|a| a.get("abstractNumId")).collect();
        let known: HashSet<&str> = kinds.iter().copied().collect();
        for a in e.all("abstractNum") {
            bad.twice(n, "the level", a.all("lvl").filter_map(|l| l.get("ilvl")));
        }
        for x in e.all("num") {
            if !x.val("abstractNumId").is_some_and(|a| known.contains(a)) {
                bad.say(n, "a list is of a kind that is not there");
            }
        }
        bad.twice(n, "the kind of list", kinds);
        let v: Vec<&str> = e.all("num").filter_map(|a| a.get("numId")).collect();
        bad.twice(n, "the list", v.iter().copied());
        numbers = v.into_iter().collect();
    }
    let ids = |kind| part(kind).map_or(vec![], |(_, e)| e.children.iter().filter_map(|c| c.get("id")).collect::<Vec<_>>());
    let (feet, ends, comments) = (ids("footnotes"), ids("endnotes"), ids("comments"));
    for (kind, v) in [("footnotes", &feet), ("endnotes", &ends), ("comments", &comments)] {
        bad.twice(kind, "the identifier", v.iter().copied());
    }
    let [feet, ends, comments] = [feet, ends, comments].map(|v| v.into_iter().collect::<HashSet<&str>>());

    // The texts: they all share the bookmarks and the numbers of the drawings.
    let mut texts = vec![(main, doc)];
    for kind in ["header", "footer", "footnotes", "endnotes", "comments"] {
        texts.extend(o.of(main, kind));
    }
    // A header that is in two places is a single one.
    let mut seen = HashSet::new();
    texts.retain(|t| seen.insert(t.0));
    let (mut marks, mut names, mut drawings, mut fields, mut ends_of) = (vec![], vec![], vec![], vec![], vec![]);
    for (n, e) in &texts {
        for x in e.found("bookmarkStart") {
            marks.extend(x.get("id"));
            names.extend(x.get("name").map(str::to_lowercase));
            if x.get("name").is_some_and(|m| m.is_empty() || m.chars().count() > 40) {
                bad.say(n, "a bookmark without a name, or with one of more than 40 characters");
            }
        }
        ends_of.extend(e.found("bookmarkEnd").iter().filter_map(|x| x.get("id")));
        drawings.extend(e.found("docPr").iter().filter_map(|x| x.get("id")));
        fields.extend(e.found("sdtPr").iter().filter_map(|x| x.val("id")));
        text(n, e, &styles, &numbers, bad);
        for (tag, v) in [("footnoteReference", &feet), ("endnoteReference", &ends), ("commentReference", &comments), ("commentRangeStart", &comments), ("commentRangeEnd", &comments)] {
            let used: Vec<&str> = e.found(tag).iter().filter_map(|x| x.get("id")).collect();
            for id in used.iter().filter(|i| !v.contains(*i)) {
                bad.say(n, format!("<{tag}> {id} is not there"));
            }
            bad.twice(n, tag, used);
        }
        // They can only be in the text: neither Word nor LibreOffice opens a file with one elsewhere.
        // A comment can be in a note, for Word.
        let boxes = e.found("txbxContent");
        for tag in ["footnoteReference", "endnoteReference"] {
            if *n != main && !e.found(tag).is_empty() || boxes.iter().any(|x| !x.found(tag).is_empty()) {
                bad.say(n, format!("<{tag}> can only be in the text"));
            }
        }
        if matches!(e.name.as_str(), "hdr" | "ftr" | "comments") && !e.found("commentReference").is_empty() {
            bad.say(n, "<commentReference> can only be in the text");
        }
    }
    if part("settings").is_some_and(|(_, e)| e.found("compatSetting").iter().any(|x| x.get("name") == Some(ooxml::NOTES_ANYWHERE))) {
        bad.say(main, "it is only for this program: `for_word` has not seen it");
    }
    let (started, ended): (HashSet<&str>, HashSet<&str>) = (marks.iter().copied().collect(), ends_of.iter().copied().collect());
    for m in marks.iter().filter(|m| !ended.contains(*m)) {
        bad.say(main, format!("the bookmark {m} has no end"));
    }
    for m in ends_of.iter().filter(|m| !started.contains(*m)) {
        bad.say(main, format!("the bookmark {m} ends and does not start"));
    }
    bad.twice(main, "the number of bookmark", marks);
    bad.twice(main, "the bookmark", names);
    bad.twice(main, "the drawing", drawings);
    bad.twice(main, "the content control", fields);
}

fn text(n: &str, e: &Element, styles: &HashMap<&str, &str>, numbers: &HashSet<&str>, bad: &mut Bad) {
    let mut paragraphs = vec![];
    let mut depth = 0;
    e.seen(&mut |x| {
        for (tag, kind) in [("pStyle", "paragraph"), ("rStyle", "character"), ("tblStyle", "table")] {
            if let Some(s) = x.val(tag) {
                match styles.get(s) {
                    None => bad.say(n, format!("the {kind} style {s} is not there")),
                    Some(k) if *k != kind => bad.say(n, format!("{s} is used as a {kind} style and it is a {k} one")),
                    _ => {}
                }
            }
        }
        match x.name.as_str() {
            "numPr" => {
                if let Some(k) = x.val("numId").filter(|k| *k != "0" && !numbers.contains(k)) {
                    bad.say(n, format!("the list {k} is not there"));
                }
            }
            "p" => paragraphs.extend(x.get("paraId")),
            // A cell ends in a paragraph, and a row has cells: without them Word does not open it.
            "tc" if last(x) != Some("p") => bad.say(n, "a cell does not end in a paragraph"),
            "tr" if x.ns.contains("wordprocessingml") && x.found("tc").is_empty() => bad.say(n, "a row without cells"),
            "tbl" if x.ns.contains("wordprocessingml") => table(n, x, bad),
            "txbxContent" | "comment" | "hdr" | "ftr" if last(x) != Some("p") => bad.say(n, format!("<{}> does not end in a paragraph", x.name)),
            "footnote" | "endnote" if last(x) != Some("p") => bad.say(n, format!("<{}> does not end in a paragraph", x.name)),
            "del" if !x.found("t").is_empty() => bad.say(n, "<t> in what is deleted, that has <delText>"),
            "ins" if x.found("del").is_empty() && !x.found("delText").is_empty() => bad.say(n, "<delText> in what is not deleted"),
            "fldChar" => match x.get("fldCharType") {
                Some("begin") => depth += 1,
                Some("end") => depth -= 1,
                _ if depth == 0 => bad.say(n, "a piece of a field that did not begin"),
                _ => {}
            },
            _ => {}
        }
        if depth < 0 {
            bad.say(n, "a field ends and did not begin");
            depth = 0;
        }
    });
    if depth > 0 {
        bad.say(n, "a field has no end");
    }
    for p in paragraphs.iter().filter(|p| u32::from_str_radix(p, 16).is_ok_and(|x| x == 0 || x >= 0x8000_0000)) {
        bad.say(n, format!("the paragraph {p} has a number that is not allowed"));
    }
    bad.twice(n, "the paragraph", paragraphs);
}

/// The last thing that can be seen: marks can go after it, and a control can have it inside.
fn last(e: &Element) -> Option<&str> {
    let x = e.children.iter().rev().find(|c| !c.name.ends_with("Start") && !c.name.ends_with("End"))?;
    match x.name.as_str() {
        "sdt" => last(x.child("sdtContent")?),
        n => Some(n),
    }
}

fn table(n: &str, t: &Element, bad: &mut Bad) {
    let columns = t.under("tblGrid").iter().filter(|c| c.name == "gridCol").count() as i64;
    if columns > 63 {
        bad.say(n, "a table of more than 63 columns");
    }
    for r in t.all("tr") {
        let of = |k: &str| r.child("trPr").and_then(|p| p.val(k)).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let w: i64 = r.all("tc").map(|c| c.child("tcPr").and_then(|p| p.val("gridSpan")).and_then(|v| v.parse().ok()).unwrap_or(1)).sum();
        let w = w + of("gridBefore") + of("gridAfter");
        // Without a grid, Word makes it.
        if columns > 0 && w > columns {
            bad.say(n, format!("a row of {w} columns in a table of {columns}"));
        }
    }
}
