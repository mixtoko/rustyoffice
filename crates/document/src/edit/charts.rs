//! Charts: new ones, and changing those there are. Each change goes to a new part and the drawing
//! points to it, so undoing it is undoing the paragraph.
use super::*;
use ooxml::chart::{carry, parts, Chart};
use std::collections::HashSet;

const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
/// Size of a new one, in points.
const SIZE: (f32, f32) = (432., 252.);

/// `c:chart` of a drawing.
fn chart_elem(d: &Elem) -> Option<&Elem> {
    d.elems().find(|x| x.is("inline") || x.is("anchor"))?.child("graphic")?.child("graphicData")?.child("chart")
}

impl Editor {
    pub(super) fn theme(&mut self) -> ooxml::theme::Theme {
        let rels = self.q.relationships(&self.part);
        self.q.theme(&rels)
    }
    /// Part of the document a drawing is in, and that of its chart.
    fn chart_parts(&mut self, id: u32) -> Option<(String, String)> {
        let r = self.root(id).find(id).filter(|e| e.is("drawing")).and_then(chart_elem)?.attr("id")?;
        let from = self.part_of_id(id).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone());
        let r = self.q.relationships(&from).remove(&r).filter(|r| !r.external)?;
        Some((from, r.target))
    }
    pub fn is_chart(&self, id: u32) -> bool {
        self.root(id).find(id).filter(|e| e.is("drawing")).and_then(chart_elem).is_some()
    }
    /// The chart of a drawing, and the workbook with its data.
    pub fn chart(&mut self, id: u32) -> Option<(Chart, Option<Vec<u8>>)> {
        self.q.refresh();
        let part = self.chart_parts(id)?.1;
        let theme = self.theme();
        Some((parts::chart_of(&mut self.q, &part, &theme)?, parts::book_of(&mut self.q, &part)))
    }
    /// Writes a chart in new parts. Returns the id of the relationship.
    fn put_chart(&mut self, from: &str, old: Option<&str>, g: &Chart, book: Option<Vec<u8>>) -> R<String> {
        self.q.refresh();
        let theme = self.theme();
        self.place_chart(from, old, |q, dir, free| parts::put(q, dir, old, g, book, &theme, free))
    }
    #[allow(clippy::type_complexity)]
    fn place_chart(&mut self, from: &str, old: Option<&str>, put: impl FnOnce(&mut Package, &str, &mut dyn FnMut(&Package, &str, &str, &str) -> String) -> Result<parts::Placed, ooxml::Error>) -> R<String> {
        self.q.refresh();
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let mut free = |q: &Package, dir: &str, base: &str, ext: &str| (1..).map(|n| format!("{dir}/{base}{n}.{ext}")).find(|p| !q.exists(p)).unwrap_or_default();
        let new = put(&mut self.q, &dir, &mut free).map_err(err)?;
        for (p, t) in &new.types[1..] {
            ooxml::parts::add_type(&mut self.q, p, t).map_err(err)?;
        }
        let b = self.q.part(&new.part).map_err(err)?;
        self.charts.push(new.part.clone());
        self.charts.extend(old.map(String::from));
        ooxml::parts::add_part(&mut self.q, from, &new.part, b.to_vec(), "chart", &new.types[0].1).map_err(err)
    }
    /// Puts a chart in the line, at the cursor.
    pub fn insert_chart(&mut self, sel: Selection, g: &Chart, book: Vec<u8>) -> R<Selection> {
        let from = self.part_of_id(sel.1.p).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone());
        let rel = self.put_chart(&from, None, g, Some(book))?;
        self.chart_in_line(sel, &rel, SIZE, None)
    }
    /// The same with one that came from somewhere else, at the size (in points) it had there if
    /// it fits.
    pub fn paste_chart(&mut self, sel: Selection, xml: &[u8], book: &[u8], size: (f32, f32), description: Option<&str>) -> R<Selection> {
        self.q.refresh();
        let theme = self.theme();
        let (xml, _, book) = carry::received(xml, book, &theme).ok_or("el gráfico copiado no se entiende")?;
        let from = self.part_of_id(sel.1.p).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone());
        let rel = self.place_chart(&from, None, |q, dir, free| parts::put_xml(q, dir, None, xml, Some(book), free))?;
        self.chart_in_line(sel, &rel, size, description)
    }
    /// The chart of a drawing to take it somewhere else: its part and its workbook.
    pub fn copy_chart(&mut self, id: u32) -> Option<(Vec<u8>, Vec<u8>)> {
        let (g, book) = self.chart(id)?;
        let part = self.chart_parts(id)?.1;
        let xml = self.q.part(&part).ok()?;
        match book {
            Some(b) => Some((xml, b)),
            None => {
                let theme = self.theme();
                carry::detached(Some(&xml), &g, &theme).ok()
            }
        }
    }
    fn chart_in_line(&mut self, sel: Selection, rel: &str, (w, h): (f32, f32), description: Option<&str>) -> R<Selection> {
        let max = self.text_width(sel.1.p).max(72.);
        let k = (max / w.max(1.)).min(1.);
        let (cx, cy) = (objects::emu(w.max(1.) * k), objects::emu(h.max(1.) * k));
        let n = self.max_docpr() + 1;
        let descr = description.filter(|d| !d.is_empty()).map(|d| format!(" descr=\"{}\"", ooxml::tree::escape(d))).unwrap_or_default();
        let called = ooxml::word("Gráfico");
        self.insert_drawing(
            sel,
            &format!("<w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{n}\" name=\"{called} {n}\"{descr}/><wp:cNvGraphicFramePr/><a:graphic xmlns:a=\"{D}/main\"><a:graphicData uri=\"{D}/chart\">{}</a:graphicData></a:graphic></wp:inline></w:drawing>", parts::reference(rel)),
        )
    }
    /// Leaves the chart as `g` says. Without a workbook, the one it had stays.
    pub fn set_chart(&mut self, sel: Selection, id: u32, g: &Chart, book: Option<Vec<u8>>) -> R<Selection> {
        let (from, old) = self.chart_parts(id).ok_or("no se encuentra el gráfico")?;
        let rel = self.put_chart(&from, Some(&old), g, book)?;
        self.with_drawing(sel, id, |_, d| {
            let c = d.elems_mut().find(|x| x.is("inline") || x.is("anchor")).and_then(|m| m.child_mut("graphic")).and_then(|g| g.child_mut("graphicData")).and_then(|g| g.child_mut("chart"));
            c.ok_or("no se encuentra el gráfico")?.set_attr("r:id", &rel);
            Ok(())
        })
    }
    /// Takes out of the package, to write it, the charts that are no longer in the document.
    /// Returns what there was, to put it back: undoing may need them. In a damaged file they
    /// stay: tidying up never stops it from being saved.
    pub(super) fn without_old_charts(&mut self) -> Option<ooxml::Changes> {
        if self.charts.is_empty() {
            return None;
        }
        let before = self.q.changes.clone();
        if self.take_charts_out().is_err() {
            self.q.changes = before;
            return None;
        }
        Some(before)
    }
    fn take_charts_out(&mut self) -> R<()> {
        let mut live = HashSet::new();
        let trees = std::iter::once((&self.part, &self.tree)).chain(self.others.iter().map(|p| (&p.name, &p.tree)));
        for (name, tree) in trees {
            let rels = self.q.relationships(name);
            if !rels.values().any(|r| r.kind == "chart") {
                continue;
            }
            let mut used = HashSet::new();
            tree.root.walk(&mut |e| {
                if e.is("chart") {
                    used.extend(e.attr("id"));
                }
            });
            live.extend(rels.iter().filter(|(i, r)| r.kind == "chart" && used.contains(*i)).map(|r| r.1.target.to_lowercase()));
            if rels.iter().any(|(i, r)| r.kind == "chart" && !used.contains(i)) {
                ooxml::parts::edit(&mut self.q, &ooxml::parts::rels_path(name), |a| {
                    a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Type").is_some_and(|t| t.ends_with("/chart")) && e.attr("Id").is_some_and(|i| !used.contains(&i))));
                    Ok(())
                })
                .map_err(err)?;
            }
        }
        let gone = parts::prune(&mut self.q, &self.charts, &live);
        let types = self.q.part("[Content_Types].xml").and_then(|b| parts::without_types(&b, &gone)).map_err(err)?;
        self.q.set("[Content_Types].xml", types);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::chart::{data, preset};

    fn sample(kind: usize) -> (Chart, Vec<u8>) {
        let g = preset::sample(kind, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let b = data::book(&data::table(&g).rows).unwrap();
        (g, b)
    }
    fn blank() -> (Editor, Selection) {
        let mut e = Editor::new(crate::blank::template().write().unwrap()).unwrap();
        let s = e.start();
        let s = e.write((s, s), "Antes ", &[]).unwrap();
        (e, s)
    }
    fn only(e: &Editor) -> u32 {
        let mut v = vec![];
        e.tree.root.walk(&mut |x| if x.is("drawing") { v.push(x.id) });
        assert_eq!(v.len(), 1);
        v[0]
    }
    fn names(b: &[u8]) -> Vec<String> {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
        let mut v: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().to_string()).filter(|n| n.contains("chart") || n.contains("embed")).collect();
        v.sort();
        v
    }

    #[test]
    fn insert_change_undo_and_save() {
        let (mut e, s) = blank();
        let (g, book) = sample(preset::COLUMNS);
        let s = e.insert_chart(s, &g, book.clone()).unwrap();
        let id = only(&e);
        assert!(e.is_chart(id));
        let (mut g, b) = e.chart(id).unwrap();
        assert_eq!((b.as_ref(), g.series().count()), (Some(&book), 3));
        let b1 = e.bytes().unwrap();
        assert_eq!(names(&b1), ["word/charts/_rels/chart1.xml.rels", "word/charts/chart1.xml", "word/embeddings/Microsoft_Excel_Sheet1.xlsx"]);

        let colors = |b: Vec<u8>| String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/charts/chart1.xml").unwrap()).unwrap();
        assert!(colors(b1).contains("schemeClr val=\"accent1\""));
        // In a document without a theme, colours by the name they have in it would be drawn black.
        let mut q = crate::blank::template();
        q.delete("word/theme/theme1.xml");
        let mut bare = Editor::new(q.write().unwrap()).unwrap();
        let start = bare.start();
        bare.insert_chart((start, start), &sample(preset::COLUMNS).0, book.clone()).unwrap();
        let x = colors(bare.bytes().unwrap());
        assert!(x.contains("srgbClr val=\"4472C4\"") && !x.contains("schemeClr"), "{x}");

        // Another kind, title and data.
        preset::set_kind(&mut g, preset::LINES);
        g.title = Some("Nuevo".into());
        g.groups[0].series[0].values[0] = Some(99.);
        let other = data::book(&data::table(&g).rows).unwrap();
        e.set_chart(s, id, &g, Some(other.clone())).unwrap();
        let now = |e: &mut Editor| {
            let id = only(e);
            e.chart(id).unwrap()
        };
        let (n, b) = now(&mut e);
        assert_eq!((n.title.as_deref(), preset::kind_of(&n), n.groups[0].series[0].values[0], b), (Some("Nuevo"), preset::LINES, Some(99.), Some(other)));
        // The version before does not stay in the file, nor its data.
        let b2 = e.bytes().unwrap();
        assert_eq!(names(&b2), ["word/charts/_rels/chart2.xml.rels", "word/charts/chart2.xml", "word/embeddings/Microsoft_Excel_Sheet2.xlsx"]);
        let mut f = Editor::new(b2.clone()).unwrap();
        assert_eq!(now(&mut f).0.title.as_deref(), Some("Nuevo"));
        assert!(!String::from_utf8_lossy(&Package::from_bytes(b2).unwrap().part("[Content_Types].xml").unwrap()).contains("chart1.xml"));
        // One step back, also after saving; and forward.
        e.undo(false).unwrap();
        assert_eq!((now(&mut e).0.title, now(&mut e).1), (None, Some(book)));
        assert_eq!(names(&e.bytes().unwrap()).len(), 3);
        e.undo(true).unwrap();
        assert_eq!(now(&mut e).0.title.as_deref(), Some("Nuevo"));
        // Without the chart nothing of it is left.
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        assert!(names(&e.bytes().unwrap()).is_empty());
    }
}
