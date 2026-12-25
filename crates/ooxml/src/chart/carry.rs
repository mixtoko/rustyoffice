//! A chart on its own, to take it from one file to another: its part without what it had around
//! it, and a workbook with its data. What is read here may come from another program.
use super::{data, edit, read, write, Chart};
use crate::theme::Theme;
use crate::tree::{Child, Tree};
use crate::xml::{unescape, Node};
use crate::{Error, Package};

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Largest chart that is taken: with every point of its data written, one is far smaller.
pub const MAX_XML: usize = 16 << 20;
/// Largest workbook that goes with one.
pub const MAX_BOOK: usize = 32 << 20;

/// The part with nothing that points outside it. `None` if it is not a chart, or if something in
/// the middle of it (a picture that fills a bar) does.
pub fn clean(part: &[u8]) -> Option<Vec<u8>> {
    if part.len() > MAX_XML {
        return None;
    }
    let mut a = Tree::read(part).ok().filter(Tree::is_well_formed)?;
    if !a.root.is("chartSpace") || a.root.child("chart")?.child("plotArea").is_none() {
        return None;
    }
    // Its workbook gets another reference, and the rest belongs to the file it was in.
    let around = |c: &Child| matches!(c, Child::E(e) if ["externalData", "userShapes", "pivotSource"].iter().any(|n| e.is(n)));
    a.root.children.retain(|c| !around(c));
    if let Some(d) = a.root.child_mut("chartData") {
        d.children.retain(|c| !around(c));
    }
    let mut prefixes = vec![];
    a.root.walk(&mut |e| {
        for (k, v) in e.list() {
            if let Some(p) = k.strip_prefix("xmlns:").filter(|_| unescape(v.as_bytes()) == REL) {
                prefixes.push(p.to_string());
            }
        }
    });
    let mut out = false;
    a.root.walk(&mut |e| out |= e.list().iter().any(|(k, _)| k.split_once(':').is_some_and(|(p, _)| prefixes.iter().any(|x| x == p))));
    (!out).then(|| a.write())
}

/// A chart with a workbook of its own, made from what it shows. `part` is where it was, for what
/// is in it and is not known.
pub fn detached(part: Option<&[u8]>, g: &Chart, theme: &Theme) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let t = data::table(g);
    let xml = with_data(part, g, &t, data::SHEET, theme);
    Ok((xml, data::book(&t.rows)?))
}
/// The same, that says already that its workbook is the relationship `rel`.
pub fn linked(part: &[u8], g: &Chart, theme: &Theme, rel: &str) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let (xml, book) = detached(Some(part), g, theme)?;
    Ok((edit::link(&xml, rel)?, book))
}
/// The part with its data in the cells of `sheet`, from A1 on.
pub fn with_data(part: Option<&[u8]>, g: &Chart, t: &data::Table, sheet: &str, theme: &Theme) -> Vec<u8> {
    let mut g = g.clone();
    data::apply(&mut g, t, sheet);
    // The title stays as it reads: its cell does not come along.
    g.title_ref = None;
    let kept = part.and_then(clean).and_then(|p| edit::update(&p, &g, theme).ok());
    kept.unwrap_or_else(|| if g.modern.is_some() { super::modern::write(&g) } else { write::write(&g, None) }.into_bytes())
}

/// What arrived, checked: the part to write, the chart it is and its workbook. A workbook that is
/// not one, or none, is made again.
pub fn received(part: &[u8], book: &[u8], theme: &Theme) -> Option<(Vec<u8>, Chart, Vec<u8>)> {
    if part.len() > MAX_XML {
        return None;
    }
    let g = read(&Node::read(part).ok()?, theme);
    if g.series().next().is_none() {
        return None;
    }
    let good = book.len() <= MAX_BOOK && Package::from_bytes(book.to_vec()).and_then(|mut q| q.primary()).is_ok();
    match clean(part).filter(|_| good) {
        Some(xml) => Some((xml, g, book.to_vec())),
        None => {
            let (xml, book) = detached(Some(part), &g, theme).ok()?;
            Some((xml, g, book))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::preset;
    use super::*;

    #[test]
    fn nothing_points_outside() {
        let theme = Theme::default();
        let g = preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let xml = write::write(&g, None);
        assert!(clean(xml.as_bytes()).is_some());
        let around = xml.replace("</c:chartSpace>", &format!("<c:externalData xmlns:r=\"{REL}\" r:id=\"rId1\"/><c:userShapes xmlns:r=\"{REL}\" r:id=\"rId2\"/></c:chartSpace>"));
        let c = String::from_utf8(clean(around.as_bytes()).unwrap()).unwrap();
        assert!(!c.contains("rId") && !c.contains("userShapes"), "{c}");
        // Whatever the prefix is called, and however its name is written.
        for uri in [REL.to_string(), REL.replace("http", "&#104;ttp")] {
            let within = xml.replacen("<c:plotArea>", &format!("<c:plotArea xmlns:z=\"{uri}\"><c:x z:embed=\"rId3\"/>"), 1);
            assert_ne!(within, xml);
            assert!(clean(within.as_bytes()).is_none());
            let (out, h, book) = received(within.as_bytes(), b"not a workbook", &theme).unwrap();
            assert!(!String::from_utf8(out).unwrap().contains("rId3"));
            assert_eq!(h.series().count(), 3);
            assert!(Package::from_bytes(book).is_ok());
        }
        for bad in [&b""[..], b"<a/>", b"<c:chartSpace xmlns:c=\"x\"/>"] {
            assert!(clean(bad).is_none() && received(bad, b"", &theme).is_none());
        }
    }
    #[test]
    fn the_usual_colours_are_those_of_where_it_goes() {
        let g = preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let xml = write::write(&g, None);
        let mut q = Package::new(&[]);
        let here = |q: &Package, x: &str| String::from_utf8(super::super::parts::arriving(q, x.as_bytes()).into_owned()).unwrap();
        // Where there is no theme there is nothing to call them by.
        assert_eq!(here(&q, &xml), xml);
        q.set("ppt/theme/theme1.xml", b"<a/>".to_vec());
        let new = here(&q, &xml);
        assert!(["accent1", "accent2", "accent3", "tx1"].iter().all(|c| new.contains(&format!("schemeClr val=\"{c}\""))) && !new.contains("4472C4"), "{new}");
        // One that already knew of a theme has the colours someone gave it.
        let own = xml.replacen("<a:srgbClr val=\"4472C4\"/>", "<a:schemeClr val=\"accent6\"/>", 1);
        assert_eq!(here(&q, &own), own);
        // Letters that say nothing of their own do not take the colour of what comes after.
        let fill = "<c:x><a:defRPr sz=\"900\"/><a:srgbClr val=\"595959\"/><a:defRPr><a:srgbClr val=\"595959\"/></a:defRPr></c:x>";
        let new = here(&q, fill);
        assert_eq!((new.matches("595959").count(), new.matches("tx1").count()), (1, 1), "{new}");
        // As long as it can be, it is still done in one go.
        let long = "<a:defRPr><a:srgbClr val=\"595959\"/></a:defRPr>".repeat(MAX_XML / 50);
        let clock = testdir::CpuTimer::start();
        assert_eq!(here(&q, &long).matches("tx1").count(), MAX_XML / 50);
        assert!(clock.elapsed().as_secs_f32() < 4., "{:?}", clock.elapsed());
    }
    #[test]
    fn the_data_goes_along() {
        let theme = Theme::default();
        for kind in 0..preset::COUNT {
            let mut g = preset::sample(kind, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
            g.title = Some("T".into());
            g.title_ref = Some("'x'!$A$1".into());
            let part = write::write(&g, None);
            let (xml, book) = detached(Some(part.as_bytes()), &g, &theme).unwrap();
            let h = read(&Node::read(&xml).unwrap(), &theme);
            assert_eq!((h.title.as_deref(), h.title_ref.as_deref()), (Some("T"), None));
            assert!(g.series().zip(h.series()).all(|(a, b)| a.values == b.values && b.refs[2].as_deref().is_some_and(|r| r.starts_with("Sheet1!"))), "{kind}");
            assert_eq!(received(&xml, &book, &theme).map(|r| (r.0 == xml, r.2 == book)), Some((true, true)));
        }
    }
}
