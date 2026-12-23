//! Charts: their axes, their series, and where their labels can be.
use super::tree::Element;
use super::{Bad, Book};
use std::collections::HashSet;

pub fn check(o: &Book, bad: &mut Bad) {
    for (n, e) in o.parts.iter().filter(|p| p.1.name == "chartSpace" && p.1.ns.contains("/2006/chart")) {
        let Some(area) = e.child("chart").and_then(|c| c.child("plotArea")) else {
            bad.say(n, "a chart without its area");
            continue;
        };
        let axes: Vec<&Element> = area.children.iter().filter(|a| a.name.ends_with("Ax")).collect();
        let ids: Vec<&str> = axes.iter().filter_map(|a| a.val("axId")).collect();
        for a in &axes {
            if !a.val("crossAx").is_some_and(|c| ids.contains(&c)) {
                bad.say(n, "an axis crosses one that is not there");
            }
        }
        bad.twice(n, "the axis", ids.iter().copied());
        let mut used = HashSet::new();
        let mut series = vec![];
        for p in area.children.iter().filter(|p| p.name.ends_with("Chart")) {
            for a in p.all("axId").filter_map(|a| a.get("val")) {
                if !used.insert(a) && !ids.contains(&a) || !ids.contains(&a) {
                    bad.say(n, format!("the axis {a} is not there"));
                }
            }
            series.extend(p.all("ser"));
            labels(n, p, bad);
        }
        for a in ids.iter().filter(|a| !used.contains(*a)) {
            bad.say(n, format!("nothing uses the axis {a}"));
        }
        for k in ["idx", "order"] {
            bad.twice(n, &format!("the series of {k}"), series.iter().filter_map(|s| s.val(k)));
        }
        for c in ["strCache", "numCache", "strLit", "numLit", "lvl"].iter().flat_map(|k| e.found(k)) {
            let points: Vec<i64> = c.all("pt").filter_map(|p| p.num("idx")).collect();
            if let Some(count) = c.val("ptCount").and_then(|v| v.parse::<i64>().ok()) {
                if points.iter().any(|p| *p >= count) {
                    bad.say(n, "a point beyond the number of them");
                }
            }
            if c.name.starts_with("num") && c.all("pt").any(|p| !p.child("v").is_some_and(|v| v.text.trim().parse::<f64>().is_ok_and(f64::is_finite))) {
                bad.say(n, "a value that is not a number");
            }
            bad.twice(n, "the point", points);
        }
        if e.child("externalData").is_some_and(|x| !x.rel("id").is_some_and(|i| o.rels.get(n).is_some_and(|r| r.contains_key(i)))) {
            bad.say(n, "its workbook is not there");
        }
    }
}

/// Each kind of chart has its places for the labels. With any other, the file is not opened.
fn labels(n: &str, p: &Element, bad: &mut Bad) {
    let stacked = matches!(p.val("grouping"), Some("stacked" | "percentStacked"));
    let places: &[&str] = match p.name.as_str() {
        "barChart" if stacked => &["ctr", "inBase", "inEnd"],
        "barChart" => &["ctr", "inBase", "inEnd", "outEnd"],
        "lineChart" | "scatterChart" | "bubbleChart" | "stockChart" => &["b", "ctr", "l", "r", "t"],
        "pieChart" | "pie3DChart" | "ofPieChart" => &["bestFit", "ctr", "inEnd", "outEnd"],
        "radarChart" => &["outEnd"],
        _ => &[],
    };
    for x in p.found("dLblPos").iter().filter_map(|x| x.get("val")).filter(|x| !places.contains(x)) {
        bad.say(n, format!("a label in {x}, that a {}{} does not have", if stacked { "stacked " } else { "" }, p.name));
    }
}
