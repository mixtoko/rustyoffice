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

/// The size a `p:sldId` says its page has.
pub(crate) fn of_sld_id(s: &ooxml::xml::Node) -> Option<(f32, f32)> {
    let e = s.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(page::ODF_URI))?.child("page")?;
    let side = |k: &str| e.num::<f32>(k).map(|v| v / EMU).filter(|v| *v > 1.).map(|v| v.min(5000.));
    Some((side("cx")?, side("cy")?))
}

#[cfg(test)]
#[path = "page_size_tests.rs"]
mod tests;
