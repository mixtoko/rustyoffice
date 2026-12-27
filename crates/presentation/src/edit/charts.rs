//! Charts on slides: new ones, and changing those there are. Each change goes to a new part and
//! the frame points to it, so undoing it is undoing the slide.
use super::*;
use ooxml::chart::{modern, parts, Chart};
use ooxml::chart::parts::{Data, Linked};
use ooxml::theme::Theme;

/// What the package had for a part, by its key.
pub(super) type Had = Vec<(String, Option<(String, Option<Arc<Vec<u8>>>)>)>;

/// The frame of a shape, also of one that has another thing for old programs.
fn frame_of(f: &Elem) -> Option<&Elem> {
    if f.is("AlternateContent") { f.child("Choice")?.child("graphicFrame") } else { Some(f) }
}
fn chart_elem(f: &Elem) -> Option<&Elem> {
    frame_of(f)?.child("graphic")?.child("graphicData")?.child("chart")
}

/// The parts of a chart: its own, and that of the one that programs before Office 2016 show.
pub(super) struct Put {
    pub part: String,
    pub plain: Option<String>,
}
/// The kind of the relationship to the chart `g`.
pub(super) fn relationship(g: &Chart) -> &'static str {
    if g.modern.is_some() { "chartEx" } else { "chart" }
}
/// The shape `f` with the chart of the relationship `rel`; one of Office 2016 goes with another frame
/// for the programs that do not know them, that of `plain`. It is still the same shape.
pub(super) fn dressed(a: &mut Tree, f: &Elem, g: &Chart, rel: &str, plain: Option<&str>) -> Option<Elem> {
    let data = |a: &mut Tree, f: &mut Elem, g: &Chart, rel: &str| -> Option<()> {
        *f.child_mut("graphic")?.child_mut("graphicData")? = a.from_text(&parts::data_of(g, rel));
        Some(())
    };
    let mut shown = a.copy(frame_of(f)?);
    data(a, &mut shown, g, rel)?;
    let mut new = match (&g.modern, plain) {
        (Some(m), Some(plain)) => {
            let mut old = a.copy(&shown);
            data(a, &mut old, &g.plain(), plain)?;
            modern::choice(a, m, shown, old)
        }
        _ => shown,
    };
    new.id = f.id;
    Some(new)
}

/// A copied shape for another window: a chart goes as its frame alone, that is dressed again there.
pub(super) fn undressed(f: &mut Elem) {
    if let Some(mut x) = Some(&*f).filter(|f| f.is("AlternateContent") && chart_elem(f).is_some()).and_then(frame_of).cloned() {
        x.id = f.id;
        *f = x;
        if let Some(d) = f.child_mut("graphic").and_then(|g| g.child_mut("graphicData")) {
            d.set_attr("uri", ooxml::chart::write::NAMESPACE);
        }
    } else if f.is("grpSp") {
        f.elems_mut().for_each(undressed);
    }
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
    /// Writes a chart in new parts and returns that of the chart, and for one of Office 2016, that of
    /// the one that looks the same.
    fn put_chart(&mut self, old: Option<&str>, g: &Chart, book: impl Into<Data>, theme: &Theme) -> R<Put> {
        let part = self.place_chart(old, |q, free| parts::put(q, "ppt", old, g, book, theme, free))?;
        self.with_plain(part, g, theme)
    }
    fn with_plain(&mut self, part: String, g: &Chart, theme: &Theme) -> R<Put> {
        let plain = match &g.modern {
            Some(_) => Some(self.place_chart(None, |q, free| parts::put(q, "ppt", None, &g.plain(), Data::Same, theme, free))?),
            None => None,
        };
        Ok(Put { part, plain })
    }
    /// One that came from somewhere else, as `carry::received` gives it.
    pub(super) fn put_carried(&mut self, xml: Vec<u8>, g: &Chart, data: Data, theme: &Theme) -> R<Put> {
        let part = self.place_chart(None, |q, free| parts::put_xml(q, "ppt", None, xml, data, free))?;
        self.with_plain(part, g, theme)
    }
    #[allow(clippy::type_complexity)]
    fn place_chart(&mut self, old: Option<&str>, put: impl FnOnce(&mut Package, &mut dyn FnMut(&Package, &str, &str, &str) -> String) -> Result<parts::Placed, ooxml::Error>) -> R<String> {
        self.q.refresh();
        let (used, names) = (&mut self.used, &mut self.chart_names);
        let mut free = |_: &Package, dir: &str, base: &str, ext: &str| {
            let n = names.free(dir, base, ext, |p| used.contains(&key(p)));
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
            let (rel, plain) = e.make(None, |e| {
                let rels = &mut e.touch(i)?.1;
                Ok((add_rel(rels, dir_of(&slide), relationship(g), &part.part, false), part.plain.as_ref().map(|p| add_rel(rels, dir_of(&slide), "chart", p, false))))
            })?;
            let chart = parts::reference(&rel);
            let id = e.put(i, |p, a, _, n| {
                let called = ooxml::word("Gráfico");
                format!(
                    "<{p}:graphicFrame><{p}:nvGraphicFramePr><{p}:cNvPr id=\"{n}\" name=\"{called} {n}\"/><{p}:cNvGraphicFramePr/><{p}:nvPr/></{p}:nvGraphicFramePr><{p}:xfrm><{a}:off x=\"{}\" y=\"{}\"/><{a}:ext cx=\"{}\" cy=\"{}\"/></{p}:xfrm><{a}:graphic><{a}:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">{chart}</{a}:graphicData></{a}:graphic></{p}:graphicFrame>",
                    emu(c[0]),
                    emu(c[1]),
                    emu(c[2]),
                    emu(c[3])
                )
            })?;
            if g.modern.is_some() {
                e.make(None, |e| {
                    let x = e.touch(i)?;
                    let f = x.0.root.find(id).cloned().ok_or("no se encuentra el gráfico")?;
                    let new = dressed(&mut x.0, &f, g, &rel, plain.as_deref()).ok_or("no se encuentra el gráfico")?;
                    *x.0.root.find_mut(id).ok_or("no se encuentra el gráfico")? = new;
                    Ok(())
                })?;
            }
            Ok(id)
        })
    }
    /// Leaves the chart as `g` says. Without a workbook, the one it had stays.
    pub fn set_chart(&mut self, i: usize, shape: u32, g: &Chart, book: impl Into<Data>, f: &mut Fonts) -> R<()> {
        let (id, old) = self.chart_part(i, shape).ok_or("no se encuentra el gráfico")?;
        let slide = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let theme = self.chart_theme(i, f)?;
        let part = self.put_chart(Some(&old), g, book, &theme)?;
        self.close_group();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let rel = add_rel(&mut x.1, dir_of(&slide), relationship(g), &part.part, false);
            let f = x.0.root.find(shape).cloned().ok_or("no se encuentra el gráfico")?;
            let mut ids = vec![id];
            f.walk(&mut |e| ids.extend(e.attr("id").filter(|_| e.is("chart"))));
            if g.modern.is_some() || f.is("AlternateContent") {
                let plain = part.plain.as_ref().map(|p| add_rel(&mut x.1, dir_of(&slide), "chart", p, false));
                let new = dressed(&mut x.0, &f, g, &rel, plain.as_deref()).ok_or("no se encuentra el gráfico")?;
                *x.0.root.find_mut(shape).ok_or("no se encuentra el gráfico")? = new;
            } else {
                let c = x.0.root.find_mut(shape).and_then(|f| f.child_mut("graphic")).and_then(|g| g.child_mut("graphicData")).and_then(|g| g.child_mut("chart"));
                c.ok_or("no se encuentra el gráfico")?.set_attr("r:id", &rel);
            }
            // A copy of the frame may still show the one before.
            let mut used = HashSet::new();
            x.0.root.walk(&mut |e| used.extend(e.attr("id").filter(|_| e.is("chart"))));
            ids.retain(|i| !used.contains(i));
            x.1.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| ids.contains(&i))));
            Ok(())
        })
    }
    /// The workbook that a chart is linked to, as the file says it.
    pub fn chart_link(&mut self, i: usize, shape: u32) -> Option<String> {
        let part = self.chart_part(i, shape)?.1;
        self.q.refresh();
        parts::link_of(&mut self.q, &part)
    }
    /// All the linked charts: their slide and their shape.
    pub fn linked_charts(&mut self) -> Vec<(usize, u32, Linked)> {
        fn frames(e: &Elem, v: &mut Vec<(u32, String)>) {
            for f in e.elems() {
                match chart_elem(f) {
                    Some(c) => v.extend(c.attr("id").map(|r| (f.id, r))),
                    None => frames(f, v),
                }
            }
        }
        self.q.refresh();
        let mut all = vec![];
        for i in 0..self.state.slides.len() {
            let Ok(rels) = self.rels(i) else { continue };
            if !rels.values().any(|r| matches!(r.kind.as_str(), "chart" | "chartEx")) {
                continue;
            }
            let mut v = vec![];
            if let Ok(x) = self.xml(i) {
                frames(&x.0.root, &mut v);
            }
            for (f, id) in v {
                let Some(r) = rels.get(&id).filter(|r| !r.external) else { continue };
                all.extend(parts::link_of(&mut self.q, &r.target).map(|target| (i, f, Linked { part: r.target.clone(), target })));
            }
        }
        all
    }
    /// The charts of those parts, as `linked_charts` says them; nothing for those that do not fit in what is `left`.
    pub fn charts_of(&mut self, v: &[(usize, u32, Linked)], left: &mut usize, f: &mut Fonts) -> Vec<Option<Chart>> {
        self.q.refresh();
        let mut last: Option<(usize, Theme)> = None;
        v.iter().map(|(i, _, l)| {
            // It is that of the slide, and they come one slide after another.
            if last.as_ref().is_none_or(|t| t.0 != *i) {
                last = Some((*i, self.chart_theme(*i, f).ok()?));
            }
            parts::chart_within(&mut self.q, &l.part, &last.as_ref()?.1, left)
        }).collect()
    }
    /// Several charts at once, as one step. Each slide and its list of parts are gone over once, and not for each
    /// chart. If one cannot be, none is.
    pub fn set_charts(&mut self, v: Vec<(usize, u32, Chart, Data)>, f: &mut Fonts) -> R<()> {
        let mut slides: Vec<(usize, Vec<(u32, Chart, Data)>)> = vec![];
        let mut at: crate::HashMap<usize, usize> = Default::default();
        for (i, shape, g, data) in v {
            let k = *at.entry(i).or_insert(slides.len());
            if k == slides.len() {
                slides.push((i, vec![]));
            }
            slides[k].1.push((shape, g, data));
        }
        self.at_once(|e| {
            for (i, v) in slides {
                e.set_charts_of(i, v, f)?;
            }
            Ok(())
        })
    }
    fn set_charts_of(&mut self, i: usize, v: Vec<(u32, Chart, Data)>, f: &mut Fonts) -> R<()> {
        const LOST: &str = "no se encuentra el gráfico";
        let slide = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let theme = self.chart_theme(i, f)?;
        let rels = self.rels(i)?;
        let mut new = Vec::with_capacity(v.len());
        for (shape, g, data) in v {
            let old = chart_elem(self.xml(i)?.0.root.find(shape).ok_or(LOST)?).and_then(|c| rels.get(&c.attr("id")?)).filter(|r| !r.external).ok_or(LOST)?;
            let part = self.put_chart(Some(&old.target), &g, data, &theme)?;
            new.push((shape, g, part));
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let mut many = ManyRels::of(&x.1, dir_of(&slide));
            let mut gone = HashSet::new();
            for (shape, g, part) in new {
                let mut add = |kind: &str, target: &str| many.add(&mut x.1, dir_of(&slide), &ooxml::Relationship { kind: kind.into(), target: target.into(), external: false });
                let rel = add(relationship(&g), &part.part);
                let plain = part.plain.as_ref().map(|p| add("chart", p));
                let f = x.0.root.find(shape).ok_or(LOST)?;
                f.walk(&mut |e| gone.extend(e.attr("id").filter(|_| e.is("chart"))));
                if g.modern.is_some() || f.is("AlternateContent") {
                    let f = f.clone();
                    let new = dressed(&mut x.0, &f, &g, &rel, plain.as_deref()).ok_or(LOST)?;
                    *x.0.root.find_mut(shape).ok_or(LOST)? = new;
                } else {
                    let c = x.0.root.find_mut(shape).and_then(|f| f.child_mut("graphic")).and_then(|g| g.child_mut("graphicData")).and_then(|g| g.child_mut("chart"));
                    c.ok_or(LOST)?.set_attr("r:id", &rel);
                }
            }
            // A copy of a frame may still show the one before.
            x.0.root.walk(&mut |e| if e.is("chart") { e.attr("id").map(|i| gone.remove(&i)); });
            x.1.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| gone.contains(&i))));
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
        let gone: Vec<_> = all.into_iter().filter(|(id, r)| !r.external && (matches!(r.kind.as_str(), "chart" | "chartEx") && !used.contains(id) || embedded::is_content(r) && !objects.contains(id))).collect();
        rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| gone.iter().any(|g| g.0 == i))));
        self.charts.extend(gone.into_iter().map(|g| g.1.target));
        self.forget_picture_links(i)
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
        let ours: HashSet<String> = self.charts.iter().chain(&slides).map(|c| c.trim_start_matches('/').to_ascii_lowercase()).collect();
        for p in others {
            if !ours.contains(&p.to_ascii_lowercase()) {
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
    /// Those of Office 2016 are made, changed, moved, copied and saved as the rest.
    #[test]
    fn modern_ones_too() {
        use ooxml::chart::modern::{self, Modern};
        let mut f = Fonts::default();
        for k in 0..modern::COUNT {
            let g = preset::sample(preset::COUNT + k, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
            let book = data::book(&data::table(&g).rows).unwrap();
            let mut e = Editor::blank();
            let id = e.insert_chart(0, &g, book.clone(), &mut f).unwrap();
            let seen = |e: &mut Editor, f: &mut Fonts, i: usize| e.draw(i, f).unwrap().1.iter().map(|s| (s.id, s.bbox.map(|v| v.round() as i32))).collect::<Vec<_>>();
            let first = seen(&mut e, &mut f, 0);
            assert!(first.iter().any(|s| s.0 == id), "{k} {first:?}");
            let slide = |b: &[u8]| String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
            let b = e.bytes().unwrap();
            testdir::package::check("modern chart", &b);
            let x = slide(&b);
            assert_eq!((x.matches("<mc:Choice").count(), x.matches("graphicFrame>").count()), (1, 4), "{x}");
            // Read again, changed, resized.
            let mut o = Editor::new(b.clone()).unwrap();
            let all = seen(&mut o, &mut f, 0);
            let id = all.iter().find(|s| o.is_chart(0, s.0)).unwrap().0;
            let (mut n, had) = o.chart(0, id, &mut f).unwrap();
            assert_eq!((n.modern.as_ref(), had.as_ref()), (g.modern.as_ref(), Some(&book)));
            n.title = Some("T".into());
            o.set_chart(0, id, &n, None, &mut f).unwrap();
            o.set_boxes(0, &[(id, [10., 20., 200., 100.])]).unwrap();
            assert!(seen(&mut o, &mut f, 0).contains(&(id, [10, 20, 200, 100])));
            let x = slide(&o.bytes().unwrap());
            assert_eq!(x.matches("<a:ext cx=\"2540000\" cy=\"1270000\"/>").count(), 2, "{x}");
            let (m, now) = o.chart(0, id, &mut f).unwrap();
            assert_eq!((m.title.as_deref(), now.as_ref()), (Some("T"), Some(&book)));
            // A copy here, and one from another window.
            let clip = o.copy(0, &[(id, [10., 20., 200., 100.])]).unwrap();
            let bytes = o.clip_bytes(0, &clip).unwrap();
            let other = o.paste(0, &clip).unwrap()[0];
            assert_eq!(o.chart(0, other, &mut f).unwrap().0.modern, g.modern);
            testdir::package::check("modern chart", &o.bytes().unwrap());
            let mut w = Editor::blank();
            let there = w.paste_bytes(0, &bytes).unwrap()[0];
            let (c, with) = w.chart(0, there, &mut f).unwrap();
            assert_eq!((c.modern.as_ref(), c.title.as_deref(), with.is_some()), (g.modern.as_ref(), Some("T"), true));
            testdir::package::check("modern chart", &w.bytes().unwrap());
            // One of the usual ones, and nothing is left of what it was.
            o.delete_shapes(0, &[other]).unwrap();
            let mut c = m.clone();
            preset::set_kind(&mut c, preset::LINES);
            o.set_chart(0, id, &c, None, &mut f).unwrap();
            let b = o.bytes().unwrap();
            testdir::package::check("modern chart", &b);
            assert!(!slide(&b).contains("AlternateContent") && names(&b).iter().all(|n| !n.contains("chartEx")) && o.chart(0, id, &mut f).unwrap().1.is_some(), "{:?}", names(&b));
            assert!(o.undo(false));
            assert_eq!(o.chart(0, id, &mut f).unwrap().0, m);
            assert!(!matches!(m.modern, None | Some(Modern::Waterfall { links: false, .. })));
        }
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
