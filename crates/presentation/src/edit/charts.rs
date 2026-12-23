//! Charts on slides: new ones, and changing those there are. Each change goes to a new part and
//! the frame points to it, so undoing it is undoing the slide.
use super::*;
use ooxml::chart::{parts, Chart};
use ooxml::theme::Theme;

/// What the package had for a part, by its key.
pub(super) type Had = Vec<(String, Option<(String, Option<Arc<Vec<u8>>>)>)>;

fn chart_elem(f: &Elem) -> Option<&Elem> {
    f.child("graphic")?.child("graphicData")?.child("chart")
}

impl Editor {
    /// The colours and letters a chart of the slide goes with.
    pub fn chart_theme(&mut self, i: usize, f: &mut Fonts) -> R<Theme> {
        self.synchronize();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.root.to_node();
        self.q.refresh();
        Ok(self.reader.theme(&mut self.q, f, &n, rels))
    }
    pub fn is_chart(&mut self, i: usize, shape: u32) -> bool {
        self.xml(i).is_ok_and(|x| x.0.root.find(shape).and_then(chart_elem).is_some())
    }
    /// Relationship and part of the chart of a frame.
    fn chart_part(&mut self, i: usize, shape: u32) -> Option<(String, String)> {
        let id = chart_elem(self.xml(i).ok()?.0.root.find(shape)?)?.attr("id")?;
        let r = self.rels(i).ok()?.remove(&id).filter(|r| !r.external)?;
        Some((id, r.target))
    }
    /// The chart of a frame, and the workbook with its data.
    pub fn chart(&mut self, i: usize, shape: u32, f: &mut Fonts) -> Option<(Chart, Option<Vec<u8>>)> {
        let part = self.chart_part(i, shape)?.1;
        let theme = self.chart_theme(i, f).ok()?;
        self.q.refresh();
        Some((parts::chart_of(&mut self.q, &part, &theme)?, parts::book_of(&mut self.q, &part)))
    }
    /// Writes a chart in new parts and returns that of the chart.
    fn put_chart(&mut self, old: Option<&str>, g: &Chart, book: Option<Vec<u8>>, theme: &Theme) -> R<String> {
        self.place_chart(old, |q, free| parts::put(q, "ppt", old, g, book, theme, free))
    }
    /// One that came from somewhere else, as `carry::received` gives it.
    pub(super) fn put_carried(&mut self, xml: Vec<u8>, book: Vec<u8>) -> R<String> {
        self.place_chart(None, |q, free| parts::put_xml(q, "ppt", None, xml, Some(book), free))
    }
    #[allow(clippy::type_complexity)]
    fn place_chart(&mut self, old: Option<&str>, put: impl FnOnce(&mut Package, &mut dyn FnMut(&Package, &str, &str, &str) -> String) -> Result<parts::Placed, ooxml::Error>) -> R<String> {
        self.q.refresh();
        let used = &mut self.used;
        let mut free = |_: &Package, dir: &str, base: &str, ext: &str| {
            let n = (1..).map(|n| format!("{dir}/{base}{n}.{ext}")).find(|p| !used.contains(&key(p))).unwrap_or_default();
            used.insert(key(&n));
            n
        };
        let new = put(&mut self.q, &mut free).map_err(err)?;
        self.added.extend(new.types);
        self.charts.push(new.part.clone());
        self.charts.extend(old.map(String::from));
        Ok(new.part)
    }
    /// A chart in the middle of the slide.
    pub fn insert_chart(&mut self, i: usize, g: &Chart, book: Vec<u8>, f: &mut Fonts) -> R<u32> {
        let slide = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let theme = self.chart_theme(i, f)?;
        let part = self.put_chart(None, g, Some(book), &theme)?;
        let (sw, sh) = self.size_of(i);
        let (w, h) = (sw * 0.7, sh * 0.62);
        let c = [(sw - w) / 2., (sh - h) / 2., w, h];
        self.group(|e| {
            let rel = e.make(None, |e| Ok(add_rel(&mut e.touch(i)?.1, dir_of(&slide), "chart", &part, false)))?;
            let chart = parts::reference(&rel);
            e.put(i, |p, a, _, n| {
                let called = ooxml::word("Gráfico");
                format!(
                    "<{p}:graphicFrame><{p}:nvGraphicFramePr><{p}:cNvPr id=\"{n}\" name=\"{called} {n}\"/><{p}:cNvGraphicFramePr/><{p}:nvPr/></{p}:nvGraphicFramePr><{p}:xfrm><{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/></{p}:xfrm><{a}:graphic><{a}:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">{chart}</{a}:graphicData></{a}:graphic></{p}:graphicFrame>",
                    emu(c[0]),
                    emu(c[1]),
                    emu(c[2]),
                    emu(c[3])
                )
            })
        })
    }
    /// Leaves the chart as `g` says. Without a workbook, the one it had stays.
    pub fn set_chart(&mut self, i: usize, shape: u32, g: &Chart, book: Option<Vec<u8>>, f: &mut Fonts) -> R<()> {
        let (id, old) = self.chart_part(i, shape).ok_or("no se encuentra el gráfico")?;
        let slide = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let theme = self.chart_theme(i, f)?;
        let part = self.put_chart(Some(&old), g, book, &theme)?;
        self.close_group();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let rel = add_rel(&mut x.1, dir_of(&slide), "chart", &part, false);
            let c = x.0.root.find_mut(shape).and_then(|f| f.child_mut("graphic")).and_then(|g| g.child_mut("graphicData")).and_then(|g| g.child_mut("chart"));
            c.ok_or("no se encuentra el gráfico")?.set_attr("r:id", &rel);
            // A copy of the frame may still show the one before.
            let mut used = false;
            x.0.root.walk(&mut |e| used |= e.is("chart") && e.attr("id").as_ref() == Some(&id));
            if !used {
                x.1.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").as_ref() == Some(&id)));
            }
            Ok(())
        })
    }
    /// The charts a slide no longer shows stop being its own, and with that they leave the file.
    /// The same with what was inside its objects.
    pub(super) fn forget_charts(&mut self, i: usize) -> R<()> {
        let dir = dir_of(&self.d(i).ok_or("no existe esa diapositiva")?.part).to_string();
        let (xml, rels) = self.touch(i)?;
        let mut used = HashSet::new();
        xml.root.walk(&mut |e| used.extend(e.attr("id").filter(|_| e.is("chart"))));
        let mut objects = HashSet::new();
        let all = list_rels(rels, &dir);
        if all.values().any(|r| embedded::is_content(r)) {
            ooxml::embedded::used_relationships(&xml.root, &mut objects);
        }
        let gone: Vec<_> = all.into_iter().filter(|(id, r)| !r.external && (r.kind == "chart" && !used.contains(id) || embedded::is_content(r) && !objects.contains(id))).collect();
        rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| gone.iter().any(|g| g.0 == i))));
        self.charts.extend(gone.into_iter().map(|g| g.1.target));
        Ok(())
    }
    /// Takes out of the package, just before writing it, the charts that are on no slide.
    pub(super) fn without_old_charts(&mut self) -> Had {
        if self.charts.is_empty() {
            return vec![];
        }
        let slides: Vec<String> = self.state.slides.iter().chain(&self.state.masters).map(|d| d.part.clone()).chain(self.layouts.iter().map(|l| l.part.clone())).collect();
        let mut live: HashSet<String> = slides.iter().flat_map(|p| self.q.relationships(p).into_values()).filter(|r| !r.external).map(|r| r.target.to_lowercase()).collect();
        // The rest of the file may point to them too: old drawings, to the picture of an object.
        let others: Vec<String> = self.q.names().filter_map(|n| n.replace("_rels/", "").strip_suffix(".rels").map(String::from)).collect();
        for p in others {
            if !self.charts.iter().chain(&slides).any(|c| c.trim_start_matches('/').eq_ignore_ascii_case(&p)) {
                live.extend(self.q.relationships(&p).into_values().filter(|r| !r.external).map(|r| r.target.to_lowercase()));
            }
        }
        let before = self.q.changes.clone();
        let gone = parts::prune(&mut self.q, &self.charts, &live);
        if let Ok(t) = self.q.part("[Content_Types].xml").and_then(|b| parts::without_types(&b, &gone)) {
            self.q.set("[Content_Types].xml", t);
        }
        let all = gone.iter().flat_map(|p| [p.clone(), rels_path(p)]);
        all.map(|p| key(&p)).map(|k| (k.clone(), before.get(&k).cloned())).collect()
    }
    /// Undoing may need them.
    pub(super) fn restore_charts(&mut self, had: Had) {
        for (k, c) in had {
            match c {
                Some(c) => self.q.changes.insert(k, c),
                None => self.q.changes.remove(&k),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::chart::{data, preset};

    fn names(b: &[u8]) -> Vec<String> {
        let q = Package::from_bytes(b.to_vec()).unwrap();
        let all = ["charts/chart1.xml", "charts/chart2.xml", "charts/chart3.xml", "embeddings/Microsoft_Excel_Sheet1.xlsx", "embeddings/Microsoft_Excel_Sheet2.xlsx"];
        all.iter().filter(|n| q.exists(&format!("ppt/{n}"))).map(|n| n.to_string()).collect()
    }
    #[test]
    fn insert_change_undo_and_save() {
        let mut f = Fonts::default();
        let mut e = Editor::blank();
        let g = preset::sample(preset::RING, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
        let book = data::book(&data::table(&g).rows).unwrap();
        let id = e.insert_chart(0, &g, book.clone(), &mut f).unwrap();
        assert!(e.is_chart(0, id));
        let (mut g, b) = e.chart(0, id, &mut f).unwrap();
        assert_eq!((preset::kind_of(&g), b), (preset::RING, Some(book)));
        assert_eq!(names(&e.bytes().unwrap()), ["charts/chart1.xml", "embeddings/Microsoft_Excel_Sheet1.xlsx"]);
        // Only looks: the same workbook.
        g.title = Some("T".into());
        e.set_chart(0, id, &g, None, &mut f).unwrap();
        let b = e.bytes().unwrap();
        assert_eq!(names(&b), ["charts/chart2.xml", "embeddings/Microsoft_Excel_Sheet1.xlsx"]);
        let mut o = Editor::new(b).unwrap();
        let shape = o.xml(0).unwrap().0.root.clone();
        let mut frames = vec![];
        shape.walk(&mut |e| if e.is("graphicFrame") { frames.push(e.id) });
        let (n, k) = o.chart(0, frames[0], &mut f).unwrap();
        assert_eq!((n.title.as_deref(), k.is_some()), (Some("T"), true));
        // It is drawn.
        let (p, _) = e.draw(0, &mut f).unwrap();
        assert!(p.commands.iter().filter(|c| matches!(c, Command::Polygon { .. })).count() >= 12);
        e.undo(false);
        assert_eq!(e.chart(0, id, &mut f).unwrap().0.title, None);
        assert_eq!(names(&e.bytes().unwrap()), ["charts/chart1.xml", "embeddings/Microsoft_Excel_Sheet1.xlsx"]);
        e.undo(true);
        assert_eq!(e.chart(0, id, &mut f).unwrap().0.title.as_deref(), Some("T"));
        // A slide copied with its chart: each one its own.
        e.undo(false);
        e.undo(false);
        assert!(!e.is_chart(0, id) && names(&e.bytes().unwrap()).is_empty());
    }
}
