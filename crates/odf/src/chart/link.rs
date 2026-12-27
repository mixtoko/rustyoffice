//! Charts of a document that are linked to a workbook outside it. OpenDocument has no such thing, as the data of a chart
//! is in its object: the path and the references go next to it for this program, and the others see the chart with
//! what it had. Nothing of the workbook is read here.
use super::{Object, Part};
use ooxml::chart::{edit, link, Chart};
use ooxml::theme::Theme;
use ooxml::xml::Node;

const ATTR: &str = "ro:chartLink";
/// Letters of the attribute.
const MAX: usize = 1 << 20;
pub(crate) const UNSEEN: &str = "Los vínculos de los gráficos con su libro se guardan, pero otros programas no los ven: solo el gráfico con los datos que tiene.";

/// The workbook that a chart part at `path` is linked to. `read` gives the parts of its file.
pub(crate) fn of(part: &Node, path: &str, read: impl FnOnce(&str) -> Option<Vec<u8>>) -> Option<String> {
    let id = part.child("externalData").or_else(|| part.child("chartData")?.child("externalData"))?.rel("id")?;
    let rels = Node::read(&read(&ooxml::parts::rels_path(path))?).ok()?;
    let r = rels.all_items("Relationship").find(|r| r.attr("Id") == Some(id))?;
    let outside = r.attr("TargetMode") == Some("External") && r.attr("Type")?.rsplit('/').next() == Some(link::KIND);
    r.attr("Target").filter(|_| outside).map(String::from)
}

/// The references of a chart, one after another: those there are not, too.
fn refs(g: &mut Chart) -> Vec<&mut Option<String>> {
    let title = std::iter::once(&mut g.title_ref);
    title.chain(g.groups.iter_mut().flat_map(|q| &mut q.series).flat_map(|s| s.refs.iter_mut().chain([&mut s.size_ref, &mut s.label_ref]))).collect()
}
fn said(target: &str, g: &mut Chart) -> String {
    let word = |s: &str| s.replace('%', "%25").replace(' ', "%20").replace('\n', "%0A").replace('\r', "%0D").replace('\t', "%09");
    let mut o = word(target);
    for r in refs(g) {
        o.push(' ');
        o += &r.as_deref().map_or("-".into(), word);
    }
    o
}
fn heard(s: &str) -> impl Iterator<Item = Option<String>> + '_ {
    let word = |w: &str| w.replace("%20", " ").replace("%0A", "\n").replace("%0D", "\r").replace("%09", "\t").replace("%25", "%");
    s.split(' ').map(move |w| (w != "-").then(|| word(w)))
}

/// Says in the object where the chart is linked to, and only that: what it was may say another thing. `made` is the object
/// as it is made here.
pub(crate) fn put(part: &Node, theme: &Theme, target: Option<String>, made: Option<Object>, mut o: Object) -> Object {
    let start = " ro:chartLink=\"";
    while let Some(a) = o.xml.find(start) {
        let Some(n) = o.xml[a + start.len()..].find('"') else { break };
        o.xml.replace_range(a..a + start.len() + n + 1, "");
    }
    let Some(target) = target else { return o };
    let x = said(&target, &mut ooxml::chart::read(part, theme));
    if x.len() > MAX {
        return o;
    }
    if !o.xml.contains("<chart:chart ") {
        o = made.unwrap_or(o);
    }
    let ns = if o.xml.contains("xmlns:ro=\"urn:rustyoffice:odf\"") { "" } else { " xmlns:ro=\"urn:rustyoffice:odf\"" };
    o.xml = o.xml.replacen("<chart:chart ", &format!("<chart:chart{ns} {ATTR}=\"{}\" ", ooxml::tree::escape(&x)), 1);
    o
}

/// The part of a chart that was linked: with its references again, and where they lead. It comes from outside, like
/// anything else: if it is not whole, the chart stays with its data.
pub(crate) fn take(ch: &Node, p: &mut Part) -> Option<()> {
    let x = ch.attr(ATTR).filter(|x| x.len() <= MAX)?;
    let mut all = heard(x);
    let target = all.next()?.filter(|t| t.len() <= link::MAX_TARGET)?;
    let xml = p.modern.as_ref().map_or(&p.xml, |m| &m.xml);
    let theme = Theme::default();
    let mut g = ooxml::chart::read(&Node::read_chart(xml.as_bytes()).ok()?, &theme);
    let mut places = refs(&mut g);
    let all: Vec<_> = all.take(places.len() + 1).collect();
    if all.len() != places.len() || all.iter().flatten().any(|r| r.len() > link::MAX_TARGET || r.chars().any(char::is_control)) {
        return None;
    }
    places.iter_mut().zip(all).for_each(|(r, new)| **r = new);
    let xml = edit::update(xml.as_bytes(), &g, &theme).and_then(|b| edit::link(&b, "rId1")).ok()?;
    let xml = String::from_utf8(xml).ok()?;
    match &mut p.modern {
        Some(m) => m.xml = xml,
        None => (p.xml, p.book) = (xml, None),
    }
    p.link = Some(target);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::super::{Data, NAMESPACE};
    use super::*;
    use ooxml::chart::preset;

    const TARGET: &str = "file:///home/ana/a%20&%22b.xlsx";
    fn object() -> Object {
        let mut g = preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        link::name_book(&mut g, "a &\"b.xlsx", "Hoja 1");
        for (i, s) in g.series_mut().enumerate() {
            s.refs[2] = Some(format!("'[a &\"b.xlsx]Hoja 1'!$B${}", i + 1));
        }
        let part = Node::read(ooxml::chart::write::write(&g, None).as_bytes()).unwrap();
        let o = super::super::from_ooxml(&part, &Theme::default(), Data::Own, (400., 300.)).unwrap();
        put(&part, &Theme::default(), Some(TARGET.into()), None, o)
    }
    fn part(x: &str) -> Option<Part> {
        super::super::to_ooxml(&Node::read(x.as_bytes()).unwrap(), Data::Own)
    }

    #[test]
    fn the_link_goes_next_to_the_chart_and_comes_back() {
        let o = object();
        let p = part(&o.xml).unwrap();
        assert_eq!((p.link.as_deref(), p.book.is_none()), (Some(TARGET), true));
        assert!(p.xml.contains(NAMESPACE) && p.xml.contains("externalData") && p.xml.contains("Hoja 1'!$B$2"), "{}", p.xml);
        let written = super::super::written(3, p.xml, p.book, p.modern, p.link.as_deref());
        assert_eq!(written.iter().map(|w| w.0.as_str()).collect::<Vec<_>>(), ["charts/chart3.xml", "charts/_rels/chart3.xml.rels"]);
        let n = Node::read(&written[0].2).unwrap();
        assert_eq!(of(&n, "word/charts/chart3.xml", |_| Some(written[1].2.clone())).as_deref(), Some(TARGET));
        // Another workbook, and none: nothing of the first one is left.
        let again = put(&n, &Theme::default(), Some("file:///c.xlsx".into()), None, o.clone());
        assert!(again.xml.contains("file:///c.xlsx") && !again.xml.contains("ana") && again.xml.matches(ATTR).count() == 1);
        assert!(!put(&n, &Theme::default(), None, None, o).xml.contains(ATTR));
        // One that was written with other prefixes goes as it is made here.
        let theirs = Object { xml: "<c:chart/>".into(), ..Default::default() };
        assert!(put(&n, &Theme::default(), Some("file:///c.xlsx".into()), Some(object()), theirs).xml.contains("file:///c.xlsx"));
    }
    #[test]
    fn what_is_not_whole_leaves_the_chart_with_its_data() {
        let x = object().xml;
        let a = x.find(ATTR).unwrap() + ATTR.len() + 2;
        let b = a + x[a..].find('"').unwrap();
        let huge = format!("file:///{} -", "a".repeat(5000));
        for bad in ["", "file:///a.xlsx", "file:///a.xlsx - -", &huge, &format!("{} Hoja!A1", &x[a..b]), &"- ".repeat(2000)] {
            let p = part(&format!("{}{bad}{}", &x[..a], &x[b..])).unwrap();
            assert_eq!((p.link, p.book.is_some()), (None, true), "{bad}");
        }
    }
}
