//! Pages with a size of their own, in a drawing. PPTX has one size for all the slides
//! (`p:sldSz`): that of a page that differs goes in an extension of its `p:sldId`, where it is
//! known without reading the slide.
use super::*;

impl Editor {
    /// Size of a page, in points; of a master or layout, that of the document.
    pub fn size_of(&self, i: usize) -> (f32, f32) {
        match self.state.slides.get(i) {
            Some(d) => d.size.unwrap_or((self.reader.width, self.reader.height)),
            None => self.sizes(),
        }
    }
    /// Size of the document: that of all its pages or, if they differ, the one it had.
    pub fn sizes(&self) -> (f32, f32) {
        let document = (self.reader.width, self.reader.height);
        let first = self.state.slides.first().and_then(|d| d.size);
        match first {
            Some(s) if self.state.slides.iter().all(|d| d.size == first) => s,
            _ => document,
        }
    }
    /// Whether not all the pages are of the same size.
    pub fn mixed_sizes(&self) -> bool {
        self.state.slides.windows(2).any(|p| p[0].size != p[1].size)
    }
    /// The size a page of `size` keeps as its own: nothing if it is that of the document.
    pub(super) fn own_size(&self, size: (f32, f32)) -> Option<(f32, f32)> {
        Some(size).filter(|s| *s != (self.reader.width, self.reader.height))
    }
    /// Changes the size of some pages, in points; shapes stay where they are.
    pub fn set_page_size(&mut self, pages: &[usize], w: f32, h: f32) -> R<()> {
        if !page::valid(w, h) {
            return Err("ese tamaño de página no vale".into());
        }
        let v: Vec<usize> = pages.iter().copied().filter(|i| *i < self.num() && self.size_of(*i) != (w, h)).collect();
        if v.is_empty() {
            return Ok(());
        }
        self.make(None, |e| {
            let size = e.own_size((w, h));
            for i in v {
                let show = e.next_version;
                e.next_version += 1;
                let d = Arc::make_mut(&mut e.state.slides[i]);
                (d.size, d.show) = (size, show);
            }
            Ok(())
        })
    }
    /// Turns some pages a quarter, with all that is in them, also what is protected or hidden.
    /// Returns whether there was some table: other programs show it upright.
    pub fn turn_pages(&mut self, pages: &[usize], right: bool, f: &mut Fonts) -> R<bool> {
        let v: Vec<usize> = pages.iter().copied().filter(|i| *i < self.num()).collect();
        self.group(|e| {
            let mut tables = false;
            for i in v {
                tables |= e.turn_page(i, right, f)?;
            }
            Ok(tables)
        })
    }
    fn turn_page(&mut self, i: usize, right: bool, f: &mut Fonts) -> R<bool> {
        let (w, h) = self.size_of(i);
        // Where a point goes.
        let at = |x: f64, y: f64| if right { (h as f64 - y, x) } else { (y, w as f64 - x) };
        // Placeholders may have the place of their layout.
        let bare = tree_of(&self.xml(i)?.0.root).is_some_and(|t| t.elems().any(|s| matches!(s.local(), "sp" | "pic") && xfrm_of(s).is_none() || is_table(s)));
        let inherited: Vec<(u32, [f32; 4])> = if bare { self.draw(i, f)?.1.iter().map(|s| (s.id, s.bbox)).collect() } else { vec![] };
        let notes: Vec<(f32, f32)> = self.comments(i).iter().map(|c| c.at).collect();
        self.set_page_size(&[i], h, w)?;
        let mut tables = false;
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let ids: Vec<u32> = tree_of(&x.0.root).ok_or("diapositiva sin formas")?.elems().map(|s| s.id).collect();
            for id in ids {
                let Some(mut s) = tree_of(&x.0.root).and_then(|t| t.elems().find(|s| s.id == id)).cloned() else { continue };
                for s in sites_mut(&mut s) {
                    if xfrm_of(s).is_none() {
                        let Some(b) = inherited.iter().find(|b| b.0 == id) else { continue };
                        set_xfrm(&mut x.0, s, b.1, &pa);
                    }
                    // A table is as tall as its rows, and that is what turns.
                    let tall = is_table(s).then(|| inherited.iter().find(|b| b.0 == id)).flatten().map(|b| b.1[3]);
                    s.walk(&mut |e| tables |= is_table(e));
                    let frame = s.is("graphicFrame");
                    if let Some(xf) = turned_xfrm(s) {
                        if let (Some(h), Some(e)) = (tall, xf.child_mut("ext")) {
                            e.set_attr("cy", &emu(h));
                        }
                        turn_xfrm(xf, at, if right { 5_400_000 } else { -5_400_000 });
                    }
                    if !frame {
                        fills_turn(s);
                    }
                }
                if let Some(t) = tree_mut(&mut x.0.root).and_then(|t| t.elems_mut().find(|s| s.id == id)) {
                    *t = s;
                }
            }
            Ok(())
        })?;
        for (k, (x, y)) in notes.into_iter().enumerate() {
            let (x, y) = at(x as f64, y as f64);
            self.move_comment(i, k, (x as f32, y as f32))?;
        }
        Ok(tables)
    }
    /// The page about to be drawn is of its size.
    pub(super) fn draw_size(&mut self, i: usize) {
        self.reader.page = Some(self.size_of(i));
    }
    /// What goes inside the `p:sldId` of a page, given the size of the document in the file.
    pub(super) fn size_ext(&self, d: &Slide, pp: &str, document: (f32, f32)) -> String {
        let (w, h) = d.size.unwrap_or((self.reader.width, self.reader.height));
        if (w, h) == document {
            return String::new();
        }
        let uri = page::ODF_URI;
        format!("<{pp}:extLst><{pp}:ext uri=\"{uri}\"><ro:page xmlns:ro=\"{uri}\" cx=\"{}\" cy=\"{}\"/></{pp}:ext></{pp}:extLst>", emu(w), emu(h))
    }
}

fn is_table(s: &Elem) -> bool {
    s.is("graphicFrame") && s.child("graphic").and_then(|g| g.child("graphicData")).is_some_and(|d| d.child("tbl").is_some())
}
fn turned_xfrm(s: &mut Elem) -> Option<&mut Elem> {
    match s.local() {
        "graphicFrame" => s.child_mut("xfrm"),
        "grpSp" => s.child_mut("grpSpPr")?.child_mut("xfrm"),
        "sp" | "cxnSp" | "pic" => s.child_mut("spPr")?.child_mut("xfrm"),
        _ => None,
    }
}
/// The centre of a box goes where `at` says, in points, and its angle grows.
fn turn_xfrm(xf: &mut Elem, at: impl Fn(f64, f64) -> (f64, f64), by: i64) {
    let read = |e: Option<&Elem>, k: &str| e.and_then(|e| e.attr(k)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.);
    let (off, ext) = (xf.child("off"), xf.child("ext"));
    let (x, y, w, h) = (read(off, "x"), read(off, "y"), read(ext, "cx"), read(ext, "cy"));
    let k = EMU as f64;
    let (cx, cy) = at((x + w / 2.) / k, (y + h / 2.) / k);
    if let Some(o) = xf.child_mut("off") {
        for (n, v) in [("x", cx * k - w / 2.), ("y", cy * k - h / 2.)] {
            o.set_attr(n, &(v.round().clamp(-2e12, 2e12) as i64).to_string());
        }
    }
    if by != 0 {
        let now = xf.attr("rot").and_then(|r| r.parse::<i64>().ok()).unwrap_or(0) % 21_600_000;
        match (now + by).rem_euclid(21_600_000) {
            0 => xf.remove_attr("rot"),
            r => xf.set_attr("rot", &r.to_string()),
        }
    }
}
/// Its gradients, pictures and shadows go round with it from now on.
fn fills_turn(e: &mut Elem) {
    if matches!(e.local(), "gradFill" | "blipFill" | "outerShdw" | "reflection") && e.attr("rotWithShape").as_deref() == Some("0") {
        e.set_attr("rotWithShape", "1");
    }
    e.elems_mut().for_each(fills_turn);
}

/// The size a `p:sldId` says its page has.
pub(crate) fn of_sld_id(s: &ooxml::xml::Node) -> Option<(f32, f32)> {
    let e = s.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(page::ODF_URI))?.child("page")?;
    let side = |k: &str| e.num::<f32>(k).map(|v| v / EMU).filter(|v| *v > 1.).map(|v| v.min(5000.));
    Some((side("cx")?, side("cy")?))
}

#[cfg(test)]
#[path = "page_size_tests.rs"]
mod tests;
