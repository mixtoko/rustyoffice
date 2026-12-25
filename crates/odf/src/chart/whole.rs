//! The chart as the ODF file had it, kept inside its Office part: most of what LibreOffice says of
//! one (its spaces, its lights, where each thing is…) has no word in Office. It goes back as it was
//! while what the part says is the same.
use super::{from_ooxml, is_chart, Data, Object};
use crate::sound::is_sound;
use ooxml::theme::Theme;
use ooxml::tree::{Child, Tree};
use ooxml::xml::Node;
use std::borrow::Cow;

const URI: &str = ooxml::chart::ODF_URI;
/// The longest one that is kept, with its styles.
const MAX: usize = 256 << 10;

/// The content and the styles of a chart object.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Original {
    pub content: String,
    pub styles: String,
}

/// Nothing that runs, that is outside or that needs another file goes from one file to another.
fn is_plain(x: &str) -> bool {
    let own = |l: &str| l.starts_with("=\"..\"") || l.starts_with("=\".\"") || l.starts_with("=\"\"");
    !["<!", "event-listener", ":scripts", ":script ", "<script", "script-data", "fill-image", "<draw:image", "<image", ":object", "<object"].iter().any(|k| x.contains(k)) && x.split(":href").skip(1).all(own)
}

impl Original {
    /// That of the object whose `content.xml` is at `path`. `start` gives the first bytes of a part.
    pub fn at(content: &[u8], path: &str, start: &mut dyn FnMut(&str, usize) -> Option<Vec<u8>>) -> Option<Original> {
        if content.len() > MAX {
            return None;
        }
        Original::new(content, start(&format!("{}styles.xml", path.strip_suffix("content.xml")?), MAX + 1)?)
    }
    fn new(content: &[u8], styles: Vec<u8>) -> Option<Original> {
        if content.len() + styles.len() > MAX {
            return None;
        }
        let o = Original { content: std::str::from_utf8(content).ok()?.to_string(), styles: String::from_utf8(styles).ok()? };
        // It is written as it came: a broken one would not be read by others.
        let good = |x: &str| is_plain(x) && is_sound(x);
        (good(&o.content) && (o.styles.is_empty() || good(&o.styles))).then_some(o)
    }
}

/// The table with the values of the chart, from its first letter to the one after the last.
fn table(x: &str) -> Option<std::ops::Range<usize>> {
    let from = x.find("<table:table ")?;
    let end = "</table:table>";
    let to = x.rfind(end)? + end.len();
    (from < to).then_some(from..to)
}
/// What a chart part says: a number that is another one if something in it changes. The values that
/// are in the cells of a sheet do not count, and it also says whether they are there.
fn stamp(part: &Node, data: Data) -> Option<(String, bool)> {
    let data = if matches!(data, Data::Own) { data } else { Data::Sheets("") };
    let mut points = Points { all: FIRST, across: FIRST };
    // Writing thousands of points only to hash them is most of the work: they are hashed as they are.
    let light = without_points(part, &mut points);
    let o = from_ooxml(light.as_ref().unwrap_or(part), &Theme::default(), data, (400., 300.))?;
    let from_cells = !o.ranges.is_empty();
    let mut h = FIRST;
    if light.is_some() {
        hash(&mut h, &if from_cells { points.across } else { points.all }.to_le_bytes());
    }
    let hide = table(&o.xml).filter(|_| from_cells).unwrap_or(0..0);
    hash(&mut h, &o.xml.as_bytes()[..hide.start]);
    hash(&mut h, &o.xml.as_bytes()[hide.end..]);
    Some((format!("{h:016x}"), from_cells))
}
const FIRST: u64 = 0xcbf2_9ce4_8422_2325;
fn hash(h: &mut u64, b: &[u8]) {
    for b in b {
        *h = (*h ^ *b as u64).wrapping_mul(0x100_0000_01b3);
    }
}
/// What the points that were taken out said.
struct Points {
    /// All of them.
    all: u64,
    /// With cells, what is seen of them out of the table: whether the X of a series are numbers.
    across: u64,
}
/// The same chart without the points of its series. `None` if something else is made from them: the
/// texts of its labels, the slices that go apart, or another kind of chart.
fn without_points(part: &Node, points: &mut Points) -> Option<Node> {
    if ooxml::chart::modern::is_modern(part) {
        return None;
    }
    let area = part.path(&["chart", "plotArea"])?;
    let labels = |s: &Node| s.child("dLbls").is_some_and(|l| l.child("dLbl").is_some());
    if area.children.iter().any(|g| matches!(&*g.name, "surfaceChart" | "surface3DChart" | "ofPieChart") || g.all_items("ser").any(labels)) {
        return None;
    }
    let mut n = part.clone();
    fn inside<'a>(n: &'a mut Node, name: &str) -> Option<&'a mut Node> {
        n.children.iter_mut().find(|c| c.is(name))
    }
    let area = inside(inside(&mut n, "chart")?, "plotArea")?;
    for s in area.children.iter_mut().flat_map(|g| &mut g.children).filter(|s| s.is("ser")) {
        for x in s.children.iter_mut().filter(|x| matches!(&*x.name, "cat" | "val" | "xVal" | "yVal" | "bubbleSize")) {
            if x.is("xVal") {
                hash(&mut points.across, &[super::write::only_texts(x) as u8]);
            }
            hash(&mut points.all, x.name.as_bytes());
            points.take(x);
        }
    }
    Some(n)
}
impl Points {
    fn take(&mut self, n: &mut Node) {
        let h = &mut self.all;
        if n.is("lvl") || n.child("ptCount").is_some() || n.points().next().is_some() {
            for (k, v) in [("formatCode", n.child("formatCode").map(|f| &*f.text)), ("ptCount", n.child("ptCount").and_then(|c| c.attr("val")))] {
                hash(h, k.as_bytes());
                hash(h, v.unwrap_or("").as_bytes());
            }
            for (i, v) in n.points() {
                hash(h, &(i as u64).to_le_bytes());
                // The same number may be written in two ways.
                match v.trim().parse::<f64>() {
                    Ok(v) => hash(h, &v.to_bits().to_le_bytes()),
                    _ => hash(h, v.as_bytes()),
                }
                hash(h, &[0xFF]);
            }
            n.text = String::new();
            n.children.retain(|c| !c.is("pt") && !c.is("ptCount"));
        }
        n.children.iter_mut().for_each(|c| self.take(c));
    }
}

/// Where the table was. The values that are in cells are not kept: they may have changed since.
const NO_TABLE: &str = "<table:table/>";

/// What goes before and after what it was, at the end of the part.
fn around() -> (String, &'static str) {
    (format!("<c:extLst><c:ext uri=\"{URI}\" xmlns:ro=\"{URI}\"><ro:original "), "</ro:original></c:ext></c:extLst></c:chartSpace>")
}

/// Puts it in the chart part made from it.
pub(crate) fn keep(part: &mut String, o: &Original, data: Data) {
    let end = "</c:chartSpace>";
    let Some((k, from_cells)) = Node::read_chart(part.as_bytes()).ok().and_then(|n| stamp(&n, data)) else { return };
    let mut content = Cow::Borrowed(o.content.as_str());
    if from_cells {
        let Some(r) = table(&content) else { return };
        content.to_mut().replace_range(r, NO_TABLE);
    }
    if !part.ends_with(end) || part.ends_with(&format!("</c:extLst>{end}")) {
        return;
    }
    part.truncate(part.len() - end.len());
    let text = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\r', "&#13;");
    let (before, after) = around();
    part.push_str(&format!("{before}stamp=\"{k}\"><ro:content xml:space=\"preserve\">{}</ro:content><ro:styles xml:space=\"preserve\">{}</ro:styles>{after}", text(&content), text(&o.styles)));
}

/// The object as it was, if the part still says what it said; with the values it has now.
pub(crate) fn give_back(part: &Node, data: Data, o: Object) -> Object {
    let was = || {
        let x = part.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(URI))?.child("original")?;
        let (k, from_cells) = stamp(part, data)?;
        if x.attr("stamp") != Some(&k) {
            return None;
        }
        let of = |k: &str| x.child(k).map_or("", |n| &n.text);
        let mut was = Original::new(of("content").as_bytes(), of("styles").as_bytes().to_vec())?;
        if from_cells {
            let at = was.content.find(NO_TABLE)?;
            was.content.replace_range(at..at + NO_TABLE.len(), &o.xml[table(&o.xml)?]);
            // Our table goes by the prefixes that the other one had.
            is_sound(&was.content).then_some(())?;
        }
        let read = |x: &str| Node::read(x.as_bytes()).ok();
        (is_chart(&read(&was.content)?) && (was.styles.is_empty() || read(&was.styles)?.is("document-styles"))).then_some(was)
    };
    match was() {
        Some(w) => Object { xml: w.content, styles: w.styles, ..o },
        None => o,
    }
}

/// Documents inside others that are looked into, and all that is read of them.
const MAX_DEPTH: usize = 4;
const MAX_INSIDE: usize = 256 << 20;

/// The file of Office without them, if it has any, also in the files inside it. They are only for
/// this program, while the file is open: nobody else sees them there, so nobody else has to get them
/// without knowing.
pub(crate) fn without_originals(b: &[u8]) -> Option<Vec<u8>> {
    without(b, MAX_DEPTH, &mut { MAX_INSIDE })
}
fn without(b: &[u8], depth: usize, left: &mut usize) -> Option<Vec<u8>> {
    // Without opening anything, nearly all of them have neither charts nor files.
    let chart = |n: &str| n.contains("chart") && n.ends_with(".xml");
    let file = |n: &str| n.contains("embeddings/") && n.rsplit('.').next().is_some_and(|e| matches!(e, "docx" | "docm" | "dotx" | "xlsx" | "xlsm" | "xltx" | "pptx" | "pptm" | "potx"));
    let parts: Vec<String> = ooxml::archive(b).ok()?.file_names().filter_map(|n| n.ok()).map(|n| n.to_ascii_lowercase()).filter(|n| chart(n) || depth > 0 && file(n)).collect();
    if parts.is_empty() {
        return None;
    }
    let mut q = ooxml::Package::from_bytes(b.to_vec()).ok()?;
    let mut any = false;
    for n in parts {
        let Ok(x) = q.part(&n) else { continue };
        let new = if file(&n) {
            // What is beyond the limit goes as it is.
            let Some(l) = left.checked_sub(x.len()) else { continue };
            *left = l;
            without(&x, depth - 1, left)
        } else {
            chart_without(&x)
        };
        if let Some(x) = new {
            q.set(&n, x);
            any = true;
        }
    }
    any.then(|| q.write().ok())?
}
fn chart_without(x: &[u8]) -> Option<Vec<u8>> {
    memchr::memmem::find(x, URI.as_bytes())?;
    // As it is put there, it is the end of the part: the rest, which may be long, is not read.
    let (before, after) = around();
    if let Some(i) = x.strip_suffix(after.as_bytes()).and_then(|x| memchr::memmem::rfind(x, before.as_bytes())) {
        // One alone: what it has is text, without tags of its own.
        if memchr::memmem::find(&x[i + before.len()..x.len() - after.len()], b"</ro:original>").is_none() {
            return Some([&x[..i], b"</c:chartSpace>"].concat());
        }
    }
    without_by_tree(x)
}
fn without_by_tree(x: &[u8]) -> Option<Vec<u8>> {
    let mut t = Tree::read(x).ok()?;
    let l = t.root.child_mut("extLst")?;
    let before = l.children.len();
    l.children.retain(|h| !matches!(h, Child::E(x) if x.child("original").is_some()));
    if l.children.len() == before {
        return None;
    }
    if l.elems().next().is_none() {
        t.root.remove("extLst");
    }
    Some(t.write())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut from the end or taken from its tree, what is left is the same.
    #[test]
    fn the_original_goes_in_both_ways() {
        let g = ooxml::chart::preset::sample(0, &["A", "B", "C"], &["a", "original", "</ro:original>", "d"], &Default::default());
        let part = ooxml::chart::write::write(&g, None);
        let o = from_ooxml(&Node::read(part.as_bytes()).unwrap(), &Theme::default(), Data::Own, (400., 300.)).unwrap();
        let mut with = part.clone();
        keep(&mut with, &Original { content: o.xml, styles: String::new() }, Data::Own);
        assert!(with.len() > part.len());
        assert_eq!(chart_without(with.as_bytes()).as_deref(), Some(part.as_bytes()));
        assert_eq!(without_by_tree(with.as_bytes()).as_deref(), Some(part.as_bytes()));
        // With something after it, or without it.
        let more = with.replace("</c:extLst>", "<c:ext uri=\"x\"/></c:extLst>");
        assert_eq!(chart_without(more.as_bytes()), Some(part.replace("</c:chartSpace>", "<c:extLst><c:ext uri=\"x\"/></c:extLst></c:chartSpace>").into_bytes()));
        assert_eq!(chart_without(part.as_bytes()), None);
    }
}
