//! Presentations: the numbers of the slides and of their shapes, and what refers to them.
use super::tree::Element;
use super::{Bad, Book};
use std::collections::HashSet;

pub fn check(o: &Book, main: &str, p: &Element, bad: &mut Bad) {
    let slides = p.under("sldIdLst");
    bad.twice(main, "the slide", slides.iter().filter_map(|s| s.attributes.iter().find(|a| a.1 == "id" && a.0.is_empty()).map(|a| &a.2)));
    let own = |e: &Element| e.attributes.iter().find(|a| a.1 == "id" && a.0.is_empty()).and_then(|a| a.2.parse::<u32>().ok());
    if slides.iter().any(|s| !own(s).is_some_and(|n| (256..1 << 31).contains(&n))) {
        bad.say(main, "the number of a slide is not from 256 to 2147483647");
    }
    // Masters and layouts share their numbers.
    let mut numbers = vec![];
    let mut themes = vec![];
    for m in p.under("sldMasterIdLst") {
        numbers.extend(own(m));
        let Some((n, e)) = m.rel("id").and_then(|id| o.to(main, id)) else { continue };
        themes.extend(o.of(n, "theme").map(|t| t.0));
        if o.of(n, "theme").count() != 1 {
            bad.say(n, "a master has one theme");
        }
        let list = e.under("sldLayoutIdLst");
        numbers.extend(list.iter().filter_map(own));
        let listed: HashSet<&str> = list.iter().filter_map(|l| o.to(n, l.rel("id")?)).map(|l| l.0).collect();
        for (l, _) in o.of(n, "slideLayout").filter(|l| !listed.contains(l.0)) {
            bad.say(n, format!("{l} is not in its list"));
        }
        for l in listed {
            if !o.of(l, "slideMaster").any(|x| x.0 == n) {
                bad.say(l, "its master is another");
            }
        }
    }
    for (n, _) in o.of(main, "notesMaster").chain(o.of(main, "handoutMaster")) {
        themes.extend(o.of(n, "theme").map(|t| t.0));
    }
    if numbers.iter().any(|n| *n < 1 << 31) {
        bad.say(main, "the number of a master or of a layout is below 2147483648");
    }
    bad.twice(main, "the master or layout", numbers);
    bad.twice(main, "the theme of two masters", themes);
    if p.under("notesMasterIdLst").is_empty() && o.of(main, "slide").any(|s| o.of(s.0, "notesSlide").next().is_some()) {
        bad.say(main, "there are notes and no master of notes");
    }

    // What names slides: shows and sections.
    let ids: HashSet<&str> = slides.iter().filter_map(|s| s.rel("id")).collect();
    let shows: Vec<&Element> = p.under("custShowLst").iter().collect();
    bad.twice(main, "the show", shows.iter().filter_map(|s| s.get("id")));
    if shows.iter().flat_map(|s| s.under("sldLst")).any(|s| !s.rel("id").is_some_and(|i| ids.contains(i))) {
        bad.say(main, "a show has a slide that is not there");
    }
    let numbers: Vec<u32> = slides.iter().filter_map(own).collect();
    let sections = p.found("section");
    if !sections.is_empty() {
        let inside: Vec<u32> = sections.iter().flat_map(|s| s.under("sldIdLst")).filter_map(own).collect();
        if inside.iter().any(|n| !numbers.contains(n)) || numbers.iter().any(|n| !inside.contains(n)) {
            bad.say(main, "the slides of the sections are not those of the presentation");
        }
        bad.twice(main, "the slide of the sections", inside);
        bad.twice(main, "the section", sections.iter().filter_map(|s| s.get("id")));
    }

    let authors: HashSet<&str> = o.of(main, "commentAuthors").flat_map(|a| &a.1.children).filter_map(|a| a.get("id")).collect();
    for (n, e) in &o.parts {
        match e.name.as_str() {
            "sld" | "sldLayout" | "sldMaster" | "notes" | "notesMaster" | "handoutMaster" => slide(o, n, e, bad),
            "cmLst" if e.ns.contains("presentationml") => {
                for c in e.children.iter().filter(|c| !c.get("authorId").is_some_and(|a| authors.contains(a))) {
                    bad.say(n, format!("the author {:?} of a comment is not there", c.get("authorId")));
                }
                bad.twice(n, "the comment", e.children.iter().map(|c| format!("{:?} {:?}", c.get("authorId"), c.get("idx"))));
            }
            _ => {}
        }
    }
}

fn slide(o: &Book, n: &str, e: &Element, bad: &mut Bad) {
    let one = match e.name.as_str() {
        "sld" => "slideLayout",
        "sldLayout" => "slideMaster",
        "notes" => "notesMaster",
        _ => "theme",
    };
    if o.of(n, one).count() != 1 {
        bad.say(n, format!("it has to have one {one}"));
    }
    let shapes: Vec<&str> = e.found("cNvPr").iter().filter_map(|c| c.get("id")).collect();
    for tag in ["spTgt", "bldP", "bldGraphic", "inkTgt"] {
        for x in e.found(tag) {
            if !x.get("spid").is_some_and(|s| shapes.contains(&s)) {
                bad.say(n, format!("an animation of the shape {:?}, that is not there", x.get("spid")));
            }
        }
    }
    for x in e.found("stCxn").into_iter().chain(e.found("endCxn")) {
        if !x.get("id").is_some_and(|s| shapes.contains(&s)) {
            bad.say(n, "a connector is joined to a shape that is not there");
        }
    }
    bad.twice(n, "the shape", shapes);
    let steps: Vec<&str> = e.found("cTn").iter().filter_map(|c| c.get("id")).collect();
    if e.found("tn").iter().any(|t| !t.get("val").is_some_and(|v| steps.contains(&v))) {
        bad.say(n, "an animation waits for another that is not there");
    }
    bad.twice(n, "the step", steps);
    for t in e.found("tbl") {
        let columns = t.under("tblGrid").len();
        for r in t.all("tr") {
            let cells: Vec<&Element> = r.all("tc").collect();
            if cells.len() != columns {
                bad.say(n, format!("a row of {} cells in a table of {columns} columns", cells.len()));
            }
            if cells.iter().enumerate().any(|(k, c)| c.num("gridSpan").is_some_and(|s| k + s as usize > columns)) {
                bad.say(n, "a cell goes out of its table");
            }
        }
    }
    for b in e.found("txBody") {
        if b.child("bodyPr").is_none() || b.child("p").is_none() {
            bad.say(n, "a text without paragraphs or without its properties");
        }
    }
}
