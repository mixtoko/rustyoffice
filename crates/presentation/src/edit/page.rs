//! Document-wide settings of a drawing that live in `presentation.xml` and must be undoable: the
//! page size and the layer set. They are kept in the undo state (`State::doc`) and written into
//! `presentation.xml` only when saving. Also page names (`p:cSld name`).
use super::*;
use crate::layers::MARGINS_URI;
use ooxml::drawing_scale::{MeasureLook, Scale};

/// Extension URI and namespace of RustyOffice's ODF attributes (as in `odf::slides::extras`).
pub(crate) const ODF_URI: &str = "urn:rustyoffice:odf";
/// Smallest and largest page side, in points (as PowerPoint allows).
const MIN_SIDE: f32 = 72.;
const MAX_SIDE: f32 = 4032.;

pub(super) fn valid(w: f32, h: f32) -> bool {
    [w, h].iter().all(|v| v.is_finite() && (MIN_SIDE..=MAX_SIDE).contains(v))
}

/// A drawing layer: whether its shapes are shown, printed and can be changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub visible: bool,
    pub printable: bool,
    pub locked: bool,
    /// Its title and its description, which only LibreOffice Draw shows.
    pub says: [String; 2],
}

/// What changed in `presentation.xml`; `None` is "as in the file".
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Doc {
    pub size: Option<(f32, f32)>,
    pub layers: Option<Vec<Layer>>,
    pub scale: Option<Scale>,
    /// Left, top, right and bottom, in points.
    pub margins: Option<[f32; 4]>,
    pub guides: Option<Vec<Guide>>,
    /// Number of the first slide.
    pub first: Option<i64>,
    pub styles: Option<Arc<Vec<ObjectStyle>>>,
}

/// Our extension of `p:presentation`.
fn own_ext(pres: &Elem) -> Option<&Elem> {
    pres.child("extLst")?.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(ODF_URI))?.child("layers")
}
/// The extensions of `p:presentation`, made if there are none.
pub(super) fn ext_list(pres: &mut Tree) -> &mut Elem {
    if pres.root.child("extLst").is_none() {
        let pp = pres.root.prefix().to_string();
        let e = pres.new(&if pp.is_empty() { "extLst".to_string() } else { format!("{pp}:extLst") });
        insert(&mut pres.root, e, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
    }
    pres.root.child_mut("extLst").expect("it is there")
}
/// Layers carried in it.
pub(crate) fn layers_in(pres: &Elem) -> Vec<Layer> {
    let Some(e) = own_ext(pres) else { return vec![] };
    e.elems().filter(|l| l.is("layer")).take(256).filter_map(|l| Some(Layer { name: l.attr("name").filter(|n| !n.is_empty())?, visible: l.attr("visible").as_deref() != Some("0"), printable: l.attr("printable").as_deref() != Some("0"), locked: l.attr("locked").as_deref() == Some("1"), says: ["title", "desc"].map(|k| l.attr(k).unwrap_or_default()) })).collect()
}

fn write_margins(pres: &mut Tree, m: [f32; 4]) {
    let pp = pres.root.prefix().to_string();
    let n = |l: &str| if pp.is_empty() { l.to_string() } else { format!("{pp}:{l}") };
    if pres.root.child("extLst").is_none() {
        let e = pres.new(&n("extLst"));
        pres.root.children.push(Child::E(e));
    }
    let of = m.map(emu).join(" ");
    let ext = pres.from_text(&format!("<{}><ro:margins xmlns:ro=\"{ODF_URI}\" of=\"{of}\"/></{}>", n(&format!("ext uri=\"{MARGINS_URI}\"")), n("ext")));
    let Some(l) = pres.root.child_mut("extLst") else { return };
    l.children.retain(|h| !matches!(h, Child::E(e) if e.is("ext") && e.attr("uri").as_deref() == Some(MARGINS_URI)));
    if m != [0.; 4] {
        l.children.push(Child::E(ext));
    }
    if l.children.is_empty() {
        pres.root.remove("extLst");
    }
}

/// How far a new dimension line is from what it measures: 8 mm.
pub const MEASURE_AWAY: f32 = 0.8 * 72. / 2.54;

impl Editor {
    /// Page size as in the file, in points.
    fn file_size(&self) -> (f32, f32) {
        let s = self.pres.root.child("sldSz");
        let v = |k: &str| s.and_then(|s| s.attr(k)).and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 1.).map(|v| (v / EMU).min(5000.));
        (v("cx").unwrap_or(960.), v("cy").unwrap_or(540.))
    }
    /// After undo or redo: the reader draws at the size of the state.
    pub(crate) fn sync_doc(&mut self) {
        let (w, h) = self.state.doc.as_ref().and_then(|d| d.size).unwrap_or_else(|| self.file_size());
        (self.reader.width, self.reader.height) = (w, h);
        self.reader.first = self.state.doc.as_ref().and_then(|d| d.first).unwrap_or_else(|| self.pres.root.attr("firstSlideNum").and_then(|v| v.parse().ok()).unwrap_or(1));
        let l = self.layers();
        self.reader.layers = crate::LayerState { hidden: l.iter().filter(|l| !l.visible).map(|l| l.name.clone()).collect(), locked: l.iter().filter(|l| l.locked).map(|l| l.name.clone()).collect(), scale: self.scale(), margins: self.margins(), no_marks: false, paper: false };
    }
    /// Writes the state's settings into a copy of `presentation.xml` that is being saved.
    pub(crate) fn apply_doc(&self, pres: &mut Tree) {
        // Also when all the pages have ended up with another size.
        let size = Some(self.sizes()).filter(|s| self.state.doc.as_ref().is_some_and(|d| d.size.is_some()) || *s != (self.reader.width, self.reader.height));
        if let Some((w, h)) = size {
            if let Some(s) = pres.root.child_mut("sldSz") {
                s.set_attr("cx", &emu(w));
                s.set_attr("cy", &emu(h));
                // A custom size: PowerPoint's names (A4, letter…) no longer apply.
                s.remove_attr("type");
            }
        }
        let Some(d) = self.state.doc.as_deref() else { return };
        match d.first {
            Some(1) => pres.root.remove_attr("firstSlideNum"),
            Some(n) => pres.root.set_attr("firstSlideNum", &n.to_string()),
            None => {}
        }
        if let Some(v) = &d.guides {
            glue::write_guides(pres, v);
        }
        if let Some(m) = d.margins {
            write_margins(pres, m);
        }
        let pp = pres.root.prefix().to_string();
        self.write_object_styles(pres, &|l| if pp.is_empty() { l.to_string() } else { format!("{pp}:{l}") });
        if d.layers.is_some() || d.scale.is_some() {
            let (layers, scale) = (self.layers(), self.scale());
            let pp = pres.root.prefix().to_string();
            let n = |l: &str| if pp.is_empty() { l.to_string() } else { format!("{pp}:{l}") };
            let xml_escape = ooxml::tree::escape;
            let kept = scale != Scale::default();
            let scale = if kept { format!(" scale=\"{}\"", scale.written()) } else { String::new() };
            let v: String = layers.iter().map(|l| format!("<ro:layer name=\"{}\" visible=\"{}\" printable=\"{}\" locked=\"{}\"{}/>", xml_escape(&l.name), l.visible as u8, l.printable as u8, l.locked as u8, [" title", " desc"].iter().zip(&l.says).filter(|x| !x.1.is_empty()).map(|(k, v)| format!("{k}=\"{}\"", xml_escape(v))).collect::<String>())).collect();
            let ext = pres.from_text(&format!("<{}><ro:layers xmlns:ro=\"{ODF_URI}\"{scale}>{v}</ro:layers></{}>", n("ext uri=\"urn:rustyoffice:odf\""), n("ext")));
            let l = ext_list(pres);
            l.children.retain(|h| !matches!(h, Child::E(e) if e.is("ext") && e.attr("uri").as_deref() == Some(ODF_URI)));
            if !layers.is_empty() || kept {
                l.children.push(Child::E(ext));
            }
        }
    }
    pub(super) fn change_doc(&mut self, f: impl FnOnce(&mut Doc)) -> R<()> {
        self.make(None, |e| {
            let mut d = e.state.doc.as_deref().cloned().unwrap_or_default();
            f(&mut d);
            e.state.doc = Some(Arc::new(d));
            // Every page looks different.
            e.state.generation += 1;
            Ok(())
        })?;
        self.sync_doc();
        Ok(())
    }
    /// Changes the size of every page, in points; shapes stay where they are.
    pub fn poner_tamano(&mut self, w: f32, h: f32) -> R<()> {
        if !valid(w, h) {
            return Err("ese tamaño de página no vale".into());
        }
        if (w, h) == self.sizes() && !self.mixed_sizes() {
            return Ok(());
        }
        self.make(None, |e| {
            let mut d = e.state.doc.as_deref().cloned().unwrap_or_default();
            d.size = Some((w, h));
            e.state.doc = Some(Arc::new(d));
            e.state.generation += 1;
            // None has its own any more.
            for s in e.state.slides.iter_mut().filter(|s| s.size.is_some()) {
                Arc::make_mut(s).size = None;
            }
            Ok(())
        })?;
        self.sync_doc();
        Ok(())
    }
    /// The drawing's layers that are not standard ones with their usual settings.
    pub fn layers(&self) -> Vec<Layer> {
        match self.state.doc.as_ref().and_then(|d| d.layers.clone()) {
            Some(v) => v,
            None => layers_in(&self.pres.root),
        }
    }
    /// Scale of the drawing, and the unit of its dimension lines.
    pub fn scale(&self) -> Scale {
        self.state.doc.as_ref().and_then(|d| d.scale).unwrap_or_else(|| own_ext(&self.pres.root).and_then(|e| Scale::read(&e.attr("scale")?)).unwrap_or_default())
    }
    pub fn set_scale(&mut self, s: Scale) -> R<()> {
        if s == self.scale() {
            return Ok(());
        }
        self.change_doc(|d| d.scale = Some(s))
    }
    /// The margins of the pages of a drawing, in points: left, top, right and bottom.
    pub fn margins(&self) -> [f32; 4] {
        let own = || crate::layers::margins_of(self.pres.root.child("extLst").and_then(|l| l.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(MARGINS_URI))?.child("margins")?.attr("of")).as_deref());
        self.state.doc.as_ref().and_then(|d| d.margins).unwrap_or_else(own)
    }
    /// They have to leave some of every page.
    pub fn set_margins(&mut self, m: [f32; 4]) -> R<()> {
        if m == self.margins() {
            return Ok(());
        }
        let ok = m.iter().all(|v| v.is_finite() && *v >= 0.) && (0..self.num().max(1)).all(|i| {
            let (w, h) = self.size_of(i);
            m[0] + m[2] < w && m[1] + m[3] < h
        });
        if !ok {
            return Err("los márgenes no dejan sitio en la página".into());
        }
        self.change_doc(|d| d.margins = Some(m))
    }
    pub fn poner_capas(&mut self, layers: Vec<Layer>) -> R<()> {
        self.change_doc(|d| d.layers = Some(layers))
    }
    /// Name of a page, if it has its own.
    pub fn nombre_pagina(&mut self, i: usize) -> Option<String> {
        let x = self.xml(i).ok()?;
        x.0.root.child("cSld")?.attr("name").filter(|n| !n.trim().is_empty())
    }
    /// Names a page; an empty name takes it away.
    pub fn poner_nombre_pagina(&mut self, i: usize, name: &str) -> R<()> {
        let name: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
        let name = name.trim();
        if self.nombre_pagina(i).unwrap_or_default() == name {
            return Ok(());
        }
        let another = (0..self.num()).filter(|k| *k != i).find(|k| !name.is_empty() && self.nombre_pagina(*k).as_deref() == Some(name));
        if another.is_some() {
            return Err("ya hay otra página con ese nombre".into());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let c = x.0.root.child_mut("cSld").ok_or("la página está dañada")?;
            if name.is_empty() {
                c.remove_attr("name");
            } else {
                c.set_attr("name", name);
            }
            Ok(())
        })
    }
}

/// The `ro:odf` element of a shape, made if it is not there.
pub(super) fn odf_ext_mut<'a>(a: &mut Tree, s: &'a mut Elem, pp: &str) -> Option<&'a mut Elem> {
    let nv = s.children.iter_mut().find_map(|h| match h {
        Child::E(e) if e.local().starts_with("nv") => Some(e),
        _ => None,
    })?;
    if nv.child("nvPr").is_none() {
        let e = a.new(&format!("{pp}:nvPr"));
        nv.children.push(Child::E(e));
    }
    let nvpr = nv.child_mut("nvPr")?;
    if nvpr.child("extLst").is_none() {
        let e = a.new(&format!("{pp}:extLst"));
        nvpr.children.push(Child::E(e));
    }
    let l = nvpr.child_mut("extLst")?;
    let has = l.elems().any(|e| e.is("ext") && e.attr("uri").as_deref() == Some(ODF_URI) && e.child("odf").is_some());
    if !has {
        l.children.retain(|h| !matches!(h, Child::E(e) if e.is("ext") && e.attr("uri").as_deref() == Some(ODF_URI)));
        let e = a.from_text(&format!("<{pp}:ext uri=\"{ODF_URI}\"><ro:odf xmlns:ro=\"{ODF_URI}\"/></{pp}:ext>"));
        l.children.push(Child::E(e));
    }
    l.elems_mut().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(ODF_URI))?.child_mut("odf")
}

impl Editor {
    /// Layer of a shape; `None` is the default one.
    pub fn capa_de(&mut self, i: usize, id: u32) -> Option<String> {
        let x = self.xml(i).ok()?;
        let s = scoped(&x.0)?.elems().find(|e| e.id == id)?;
        let nv = s.elems().find(|e| e.local().starts_with("nv"))?;
        let ext = nv.child("nvPr")?.child("extLst")?.elems().find(|e| e.is("ext") && e.attr("uri").as_deref() == Some(ODF_URI))?;
        ext.child("odf")?.attr("layer").filter(|l| !l.is_empty())
    }
    /// A dimension line from `a` to `b`, in points: arrows at both ends, its length drawn along
    /// it, 8 mm away from what it measures and on the `measurelines` layer, as in LibreOffice, but
    /// while another one is being drawn on. One undo step.
    pub fn insertar_cota(&mut self, i: usize, a: (f32, f32), b: (f32, f32)) -> R<u32> {
        self.insert_dimension(i, a, b, MEASURE_AWAY)
    }
    /// The same so far away from what it measures, on the other side if it is negative.
    pub fn insert_dimension(&mut self, i: usize, a: (f32, f32), b: (f32, f32), distance: f32) -> R<u32> {
        let layer = self.drawn_on().unwrap_or_else(|| "measurelines".into());
        self.group(|e| {
            let id = e.insert_line(i, a, b, ["triangle", "triangle"], [None, None])?;
            e.make(None, |e| {
                let x = e.touch(i)?;
                let pp = x.0.root.prefix().to_string();
                let mut f = Self::shape_mut(&mut x.0, id)?.clone();
                f.walk_mut(&mut |c| {
                    if c.is("cNvPr") {
                        c.set_attr("name", ooxml::word("Cota"));
                    }
                });
                let o = odf_ext_mut(&mut x.0, &mut f, &pp).ok_or("la forma está dañada")?;
                o.set_attr("measure", &MeasureLook { distance, ..Default::default() }.written());
                o.set_attr("layer", &layer);
                *Self::shape_mut(&mut x.0, id)? = f;
                Ok(())
            })?;
            Ok(id)
        })
    }
    /// How the dimension lines among these shapes say their length.
    pub fn set_measure(&mut self, i: usize, ids: &[u32], look: &MeasureLook) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                match odf_ext_mut(&mut x.0, &mut f, &pp) {
                    Some(o) if o.attr("measure").is_some() => o.set_attr("measure", &look.written()),
                    _ => continue,
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// Moves shapes to a layer (`None`: the default one).
    pub fn poner_capa(&mut self, i: usize, ids: &[u32], layer: Option<&str>) -> R<()> {
        if ids.is_empty() {
            return Err("elige antes una forma".into());
        }
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                let o = odf_ext_mut(&mut x.0, &mut f, &pp).ok_or("la forma está dañada")?;
                match layer {
                    Some(c) => o.set_attr("layer", c),
                    None => o.remove_attr("layer"),
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pres_xml(b: Vec<u8>) -> String {
        let mut q = Package::from_bytes(b).unwrap();
        String::from_utf8(q.part("ppt/presentation.xml").unwrap()).unwrap()
    }

    #[test]
    fn page_size_names_and_layers_undo_and_save() {
        let mut e = Editor::blank_drawing();
        let (w, h) = e.sizes();
        let v0 = e.version(0);
        e.poner_tamano(h, w).unwrap();
        assert_eq!(e.sizes(), (h, w));
        assert_ne!(e.version(0), v0, "the page is drawn again");
        let mut f = render::Fonts::default();
        let p = e.page(0, &mut f).unwrap();
        assert_eq!((p.width, p.height), (h, w));
        assert!(e.poner_tamano(10., 10.).is_err());
        e.poner_nombre_pagina(0, " Plano  ").unwrap();
        assert_eq!(e.nombre_pagina(0).as_deref(), Some("Plano"));
        let i = e.new_slide(Some(0), 0).unwrap();
        assert!(e.poner_nombre_pagina(i, "Plano").is_err());
        e.poner_capas(vec![Layer { name: "Notas <1>".into(), visible: false, printable: true, locked: false, says: Default::default() }]).unwrap();
        let s = pres_xml(e.bytes().unwrap());
        assert!(s.contains(&format!("cx=\"{}\"", emu(h))) && s.contains("<ro:layer name=\"Notas &lt;1&gt;\" visible=\"0\""), "{s}");
        // Read back from the file.
        let mut another = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(another.sizes(), (h, w));
        assert_eq!(another.layers().len(), 1);
        assert_eq!(another.nombre_pagina(0).as_deref(), Some("Plano"));
        // Undo, step by step.
        assert!(e.undo(false));
        assert!(e.layers().is_empty());
        e.undo(false);
        e.undo(false);
        assert_eq!(e.nombre_pagina(0), None);
        e.undo(false);
        assert_eq!(e.sizes(), (w, h));
        assert!(e.undo(true));
        assert_eq!(e.sizes(), (h, w));
        // Removing the name.
        another.poner_nombre_pagina(0, "").unwrap();
        assert_eq!(another.nombre_pagina(0), None);
    }

    /// A new document only lives in memory: saving, undoing and saving again keeps every part.
    #[test]
    fn saving_after_undo_keeps_new_documents_whole() {
        for mut e in [Editor::blank(), Editor::blank_drawing()] {
            e.insert_geometry(0, "R", "rect", [1., 1., 10., 10.]).unwrap();
            e.bytes().unwrap();
            e.undo(false);
            let b = e.bytes().unwrap();
            assert!(Package::from_bytes(b.clone()).unwrap().part("ppt/slides/slide1.xml").is_ok());
            assert!(Editor::new(b).is_ok());
        }
    }

    #[test]
    fn hidden_layers_are_not_drawn_and_locked_ones_not_offered() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_geometry(0, "A", "rect", [10., 10., 50., 50.]).unwrap();
        let b = e.insert_geometry(0, "B", "ellipse", [100., 10., 50., 50.]).unwrap();
        let mut f = render::Fonts::default();
        e.poner_capa(0, &[a], Some("Notas")).unwrap();
        e.poner_capa(0, &[b], Some("Fijas")).unwrap();
        assert_eq!(e.capa_de(0, a).as_deref(), Some("Notas"));
        // Twice: the extension is reused.
        e.poner_capa(0, &[a], Some("Notas")).unwrap();
        let x = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        assert_eq!(x.matches("<ro:odf ").count(), 2, "{x}");
        let n = e.page(0, &mut f).unwrap().commands.len();
        e.poner_capas(vec![Layer { name: "Notas".into(), visible: false, printable: true, locked: false, says: Default::default() }, Layer { name: "Fijas".into(), visible: true, printable: true, locked: true, says: Default::default() }]).unwrap();
        let (p, v) = e.draw(0, &mut f).unwrap();
        assert!(p.commands.len() < n, "the hidden shape is not drawn");
        assert!(v.is_empty(), "neither is offered: one hidden, one locked");
        // Back to the default layer.
        e.poner_capa(0, &[b], None).unwrap();
        assert_eq!(e.capa_de(0, b), None);
        assert_eq!(e.draw(0, &mut f).unwrap().1.len(), 1);
        e.undo(false);
        e.undo(false);
        assert_eq!(e.draw(0, &mut f).unwrap().1.len(), 2);
    }

    #[test]
    fn dimension_lines_show_their_length() {
        let mut e = Editor::blank_drawing();
        let id = e.insertar_cota(0, (100., 100.), (100. + 72. / 2.54 * 4., 100.)).unwrap();
        let x = String::from_utf8(e.xml(0).unwrap().0.write()).unwrap();
        assert!(x.contains("name=\"Cota\"") && x.contains(" layer=\"measurelines\""), "{x}");
        let p = e.page(0, &mut render::Fonts::default()).unwrap();
        assert!(p.commands.iter().any(|o| matches!(o, Command::Text { shape, y, .. } if &*shape.text == "4 cm" && (y - 100. + 24.7).abs() < 3.)));
        // Moving an end changes the length.
        e.set_ends(0, id, (100., 100.), (100., 100. + 72. / 2.54 * 2.5), [None, None]).unwrap();
        let p = e.page(0, &mut render::Fonts::default()).unwrap();
        assert!(p.commands.iter().any(|o| matches!(o, Command::Text { shape, rotation, .. } if &*shape.text == "2,5 cm" && (rotation - 90.).abs() < 0.1)));
        assert!(e.undo(false) && e.undo(false));
        assert!(!e.undo(false), "one step to insert it");
    }
    #[test]
    fn the_scale_is_kept_with_the_layers() {
        let mut e = Editor::blank_drawing();
        let s = Scale::read("1:50 m").unwrap();
        e.set_scale(s).unwrap();
        let r = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!((r.scale(), r.layers().len(), r.reader.layers.scale), (s, 0, s));
        e.poner_capas(vec![Layer { name: "A".into(), visible: false, printable: true, locked: false, says: Default::default() }]).unwrap();
        let mut r = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!((r.scale(), r.layers().len()), (s, 1));
        r.set_scale(Scale::default()).unwrap();
        let r = Editor::new(r.bytes().unwrap()).unwrap();
        assert_eq!((r.scale(), r.layers().len()), (Scale::default(), 1));
        assert!(e.undo(false) && e.undo(false));
        assert_eq!(e.scale(), Scale::default());
    }
}
