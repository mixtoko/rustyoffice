//! Parts saved without their content type. Up to 0.4.4 the copy of a chart, of a diagram or of
//! a slide master that was not in the file yet was saved as plain XML, and PowerPoint may not
//! open that. It is put right when the document is saved again, if there is no doubt.
use crate::tree::{Child, Tree};
use crate::{resolve, Error, Package};
use std::collections::HashMap;

const TYPE: &str = "application/vnd.openxmlformats-officedocument.";
const RELATIONS: [&str; 2] = ["http://schemas.openxmlformats.org/officeDocument/2006/relationships/", "http://purl.oclc.org/ooxml/officeDocument/relationships/"];

struct Kind {
    /// Of the relationships that point to the part.
    relation: &'static str,
    content: &'static str,
    /// The element it must have, and its namespace: the usual one and the strict one.
    root: &'static str,
    spaces: [&'static str; 2],
}
const CHART: [&str; 2] = ["http://schemas.openxmlformats.org/drawingml/2006/chart", "http://purl.oclc.org/ooxml/drawingml/chart"];
const DIAGRAM: [&str; 2] = ["http://schemas.openxmlformats.org/drawingml/2006/diagram", "http://purl.oclc.org/ooxml/drawingml/diagram"];
const SLIDES: [&str; 2] = ["http://schemas.openxmlformats.org/presentationml/2006/main", "http://purl.oclc.org/ooxml/presentationml/main"];
const DRAWING: [&str; 2] = ["http://schemas.openxmlformats.org/drawingml/2006/main", "http://purl.oclc.org/ooxml/drawingml/main"];
const KINDS: [Kind; 8] = [
    Kind { relation: "chart", content: "drawingml.chart+xml", root: "chartSpace", spaces: CHART },
    Kind { relation: "diagramData", content: "drawingml.diagramData+xml", root: "dataModel", spaces: DIAGRAM },
    Kind { relation: "diagramLayout", content: "drawingml.diagramLayout+xml", root: "layoutDef", spaces: DIAGRAM },
    Kind { relation: "diagramQuickStyle", content: "drawingml.diagramStyle+xml", root: "styleDef", spaces: DIAGRAM },
    Kind { relation: "diagramColors", content: "drawingml.diagramColors+xml", root: "colorsDef", spaces: DIAGRAM },
    Kind { relation: "slideLayout", content: "presentationml.slideLayout+xml", root: "sldLayout", spaces: SLIDES },
    Kind { relation: "slideMaster", content: "presentationml.slideMaster+xml", root: "sldMaster", spaces: SLIDES },
    Kind { relation: "theme", content: "theme+xml", root: "theme", spaces: DRAWING },
];

impl Kind {
    /// Whether the part is what its relationships say.
    fn is(&self, b: &[u8]) -> bool {
        let Ok(t) = Tree::read(b) else { return false };
        let declared = match t.root.prefix() {
            "" => "xmlns".to_string(),
            p => format!("xmlns:{p}"),
        };
        t.root.is(self.root) && t.is_well_formed() && t.root.list().iter().any(|a| a.0 == declared && self.spaces.contains(&a.1))
    }
}

/// Says what those parts are in `[Content_Types].xml`, and touches nothing else. Only those that
/// are plain XML by their extension: what the file does say of a part is never changed.
pub fn say_types(q: &mut Package) -> Result<(), Error> {
    const LIST: &str = "[Content_Types].xml";
    let mut t = Tree::read(&q.part(LIST)?)?;
    let xml: Vec<_> = t.root.elems().filter(|e| e.is("Default") && e.attr("Extension").is_some_and(|x| x.eq_ignore_ascii_case("xml"))).map(|e| e.attr("ContentType")).collect();
    if xml != [Some("application/xml".to_string())] {
        return Ok(());
    }
    let plain = |n: &str| n.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase();
    let said: Vec<String> = t.root.elems().filter(|e| e.is("Override")).filter_map(|e| e.attr("PartName")).map(|n| plain(&n)).collect();
    // What each one is by its relationships; `None` if they do not agree or are not known.
    let mut parts: HashMap<String, (String, Option<&Kind>)> = q.names().filter(|n| n.ends_with(".xml") && *n != "[content_types].xml").map(|n| (n.to_string(), (String::new(), None))).collect();
    said.iter().for_each(|n| drop(parts.remove(n)));
    if parts.is_empty() {
        return Ok(());
    }
    let owners: Vec<String> = q.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
    for r in owners {
        let (dir, _) = r.rsplit_once("_rels/").unwrap_or_default();
        for x in q.xml(&r)?.all_items("Relationship").filter(|x| x.attr("TargetMode") != Some("External")) {
            let target = x.attr("Target").unwrap_or_default();
            // Escaped, it may be the name of any part.
            if target.contains('%') {
                return Ok(());
            }
            let target = resolve(dir.trim_end_matches('/'), target);
            let Some((name, kind)) = parts.get_mut(&plain(&target)) else { continue };
            let of = x.attr("Type").and_then(|t| RELATIONS.iter().find_map(|r| t.strip_prefix(r))).and_then(|t| KINDS.iter().find(|k| k.relation == t));
            *kind = of.filter(|o| name.is_empty() || kind.is_some_and(|k| k.relation == o.relation));
            *name = target;
        }
    }
    let mut found: Vec<(String, &Kind)> = parts.into_values().filter_map(|(n, k)| Some((n, k?))).collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.retain(|(n, k)| q.part(n).is_ok_and(|b| k.is(&b)));
    if found.is_empty() {
        return Ok(());
    }
    let pre = t.root.prefix().to_string();
    for (n, k) in found {
        let mut e = t.new(&if pre.is_empty() { "Override".into() } else { format!("{pre}:Override") });
        e.set_attr("PartName", &format!("/{n}"));
        e.set_attr("ContentType", &format!("{TYPE}{}", k.content));
        t.root.children.push(Child::E(e));
    }
    q.set(LIST, t.write());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::rels_path;

    const R: &str = RELATIONS[0];
    const C: &str = "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/>";
    /// The list of types after it, for a chart in `a/chart1.xml` with these relationships.
    fn after(types: &str, rels: &[(&str, &str)], body: &str) -> (String, String) {
        let list = format!("<Types xmlns=\"t\"><Default Extension=\"rels\" ContentType=\"r\"/>{types}</Types>");
        let rels: String = rels.iter().enumerate().map(|(i, (kind, to))| format!("<Relationship Id=\"r{i}\" Type=\"{kind}\" Target=\"{to}\"/>")).collect();
        let rels = format!("<Relationships>{rels}</Relationships>");
        let b = Package::new(&[("[Content_Types].xml", &list), ("a/s.xml", "<s/>"), (&rels_path("a/s.xml"), &rels), ("a/Chart1.xml", body)]).write().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        say_types(&mut q).unwrap();
        // Nothing else is written.
        assert!(q.changes.keys().all(|k| k == "[content_types].xml"));
        (list, String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap())
    }

    #[test]
    fn a_chart_gets_its_type() {
        let xml = "<Default Extension=\"xml\" ContentType=\"application/xml\"/>";
        let chart = format!("{R}chart");
        for (rel, body) in [(chart.clone(), C.to_string()), (format!("{}chart", RELATIONS[1]), C.replace(CHART[0], CHART[1]).replace("c:", "").replace("xmlns:c", "xmlns"))] {
            assert_eq!(after(xml, &[(&rel, "../a/chart1.xml")], &body), after(xml, &[(&rel, "/a/chart1.xml")], &body));
            let (before, now) = after(xml, &[(&rel, "Chart1.xml"), (&rel, "/a/chart1.xml")], &body);
            let new = "<Override PartName=\"/a/chart1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>";
            assert_eq!(now, before.replace("</Types>", &format!("{new}</Types>")));
        }
        let o = |t: &str| format!("{xml}<Override PartName=\"/A/chart1.xml\" ContentType=\"{t}\"/>");
        let other = format!("{R}theme");
        for (types, rels, body, why) in [
            (o("application/xml"), vec![(chart.as_str(), "Chart1.xml")], C, "the file says what it is"),
            ("<Default Extension=\"xml\" ContentType=\"text/xml\"/>".into(), vec![(&chart, "Chart1.xml")], C, "another type by its extension"),
            (format!("{xml}{xml}"), vec![(&chart, "Chart1.xml")], C, "two types by its extension"),
            (String::new(), vec![(&chart, "Chart1.xml")], C, "no type by its extension"),
            (xml.into(), vec![], C, "nobody points to it"),
            (xml.into(), vec![(&chart, "Chart1.xml"), (&other, "Chart1.xml")], C, "two kinds"),
            (xml.into(), vec![(&other, "Chart1.xml"), (&chart, "Chart1.xml"), (&chart, "Chart1.xml")], C, "two kinds, in another order"),
            (xml.into(), vec![(&chart, "Chart1.xml"), ("http://x/chart", "Chart1.xml")], C, "one that is not known"),
            (xml.into(), vec![("http://x/chart", "Chart1.xml"), (&chart, "Chart1.xml")], C, "one that is not known, first"),
            (xml.into(), vec![("http://x/chart", "Chart1.xml")], C, "a relationship of others"),
            (xml.into(), vec![(&chart, "Chart1.xml"), (&other, "Chart%31.xml")], C, "a name that is escaped"),
            (xml.into(), vec![(&chart, "Chart1.xml")], "<c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/>", "another root"),
            (xml.into(), vec![(&chart, "Chart1.xml")], "<c:chartSpace xmlns:c=\"x\"/>", "another namespace"),
            (xml.into(), vec![(&chart, "Chart1.xml")], "<c:chartSpace xmlns:c=\"x\" xmlns:d=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/>", "the namespace of another prefix"),
            (xml.into(), vec![(&chart, "Chart1.xml")], "<c:chartSpace", "not XML"),
        ] {
            let (before, now) = after(&types, &rels, body);
            assert_eq!(before, now, "{why}");
        }
    }
}
