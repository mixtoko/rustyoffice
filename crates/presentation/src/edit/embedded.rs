//! Objects with a document inside (`p:oleObj`): what they are, their content, another one in its
//! place and new ones. As with charts, each change goes to new parts and the frame points to
//! them, so undoing it is undoing the slide.
use super::*;
use ooxml::embedded::{self, Format, Said};

fn inside(f: &Elem) -> Option<&Elem> {
    let d = f.child("graphic").filter(|_| f.is("graphicFrame"))?.child("graphicData")?;
    // By itself, or with what is there for those who do not know about it.
    let one = |e: &Elem| e.is("oleObj");
    d.elems().any(|e| one(e) || e.is("AlternateContent") && e.elems().any(|c| c.elems().any(one))).then_some(d)
}
/// Whether a relationship leads to what an object has inside.
pub(super) fn is_content(r: &Relationship) -> bool {
    matches!(r.kind.as_str(), "package" | "oleObject")
}
/// The picture of an object says its place too: that of its frame.
pub(super) fn picture_follows(f: &mut Elem, [x, y, w, h]: [f32; 4]) {
    if inside(f).is_none() {
        return;
    }
    f.walk_mut(&mut |e| {
        if !e.is("pic") {
            return;
        }
        let Some(xf) = e.child_mut("spPr").and_then(|s| s.child_mut("xfrm")) else { return };
        if let Some(o) = xf.child_mut("off") {
            o.set_attr("x", &emu(x));
            o.set_attr("y", &emu(y));
        }
        if let Some(o) = xf.child_mut("ext") {
            o.set_attr("cx", &emu(w.max(0.)));
            o.set_attr("cy", &emu(h.max(0.)));
        }
    });
}

impl Editor {
    pub fn is_embedded(&mut self, i: usize, shape: u32) -> bool {
        self.xml(i).is_ok_and(|x| x.0.root.find(shape).and_then(inside).is_some())
    }
    /// What an object has inside, as the presentation says.
    pub fn embedded(&mut self, i: usize, shape: u32) -> Option<Said> {
        let rels = self.rels(i).ok()?;
        let d = inside(self.xml(i).ok()?.0.root.find(shape)?)?;
        // The one with a picture is the newest of the two there may be.
        let mut found = None;
        d.walk(&mut |e| if e.is("oleObj") { found = embedded::said(e, &rels).or(found.take()) });
        found
    }
    /// Its content.
    pub fn embedded_data(&mut self, i: usize, shape: u32) -> Option<Vec<u8>> {
        let part = self.embedded(i, shape)?.part?;
        self.q.refresh();
        self.q.part(&part).ok().filter(|b| b.len() <= embedded::MAX_BYTES)
    }
    /// The picture it is seen with.
    pub fn embedded_picture(&mut self, i: usize, shape: u32) -> Option<Vec<u8>> {
        let rels = self.rels(i).ok()?;
        let d = inside(self.xml(i).ok()?.0.root.find(shape)?)?;
        let mut id = None;
        d.walk(&mut |e| if e.is("blip") { id = e.attr("embed").or(id.take()) });
        let r = rels.get(&id?).filter(|r| !r.external)?;
        self.q.refresh();
        self.q.part(&r.target).ok()
    }
    /// What there is in copied shapes (by `clip_bytes`) that are only an object: its content, its
    /// picture and its size in points.
    pub fn object_of_clip(b: &[u8]) -> Option<(Vec<u8>, Vec<u8>, (f32, f32))> {
        const NAME: &[u8] = b"oleObj";
        if !super::transfer::is_clip(b) || !b.windows(NAME.len()).any(|w| w == NAME) {
            return None;
        }
        let mut e = Editor::from_package(super::template::drawing()).ok()?;
        let (ids, 1) = e.paste_counting(0, b).ok()? else { return None };
        let id = *ids.first()?;
        let (data, picture) = (e.embedded_data(0, id)?, e.embedded_picture(0, id)?);
        let x = &e.xml(0).ok()?.0;
        let ext = x.root.find(id)?.child("xfrm")?.child("ext")?;
        let side = |k: &str| ext.attr(k)?.parse::<f32>().ok().map(|v| v / EMU).filter(|v| *v > 0.);
        Some((data, picture, (side("cx")?, side("cy")?)))
    }
    /// What tells an object apart while the document is open, whatever changes around it.
    pub fn embedded_mark(&self, i: usize, shape: u32) -> Option<String> {
        self.d(i).map(|d| format!("{} {} {shape}", d.part, d.sid))
    }
    /// The objects of a slide.
    pub fn embedded_objects(&mut self, i: usize) -> Vec<u32> {
        let mut v = vec![];
        if let Ok(x) = self.xml(i) {
            x.0.root.walk(&mut |e| if inside(e).is_some() { v.push(e.id) });
        }
        v.truncate(embedded::MAX_OBJECTS);
        v
    }
    fn embedded_parts(&mut self, b: Vec<u8>, f: &Format, png: Vec<u8>) -> R<(String, String, &'static str)> {
        if b.len() > embedded::MAX_BYTES {
            return Err("el objeto es demasiado grande".into());
        }
        let picture = self.free_part("ppt/media", "objeto", "png");
        let part = self.free_part("ppt/embeddings", "objeto", f.ext);
        let kind = embedded::relationship(&b);
        self.q.set(&picture, png);
        self.q.set(&part, b);
        self.added.extend([(picture.clone(), "image/png".to_string()), (part.clone(), f.content.to_string())]);
        self.charts.extend([picture.clone(), part.clone()]);
        Ok((picture, part, kind))
    }
    /// Puts an object in the middle of the slide. Its size, in points, is made to fit.
    pub fn insert_embedded(&mut self, i: usize, b: Vec<u8>, f: &Format, png: Vec<u8>, (w, h): (f32, f32)) -> R<u32> {
        let slide = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let (picture, part, kind) = self.embedded_parts(b, f, png)?;
        let (sw, sh) = self.size_of(i);
        let (w, h) = (w.max(4.), h.max(4.));
        let k = (sw * 0.8 / w).min(sh * 0.8 / h).min(1.);
        let (w, h) = (w * k, h * k);
        let c = [(sw - w) / 2., (sh - h) / 2., w, h];
        self.load(i)?;
        self.group(|e| {
            let (image, data) = e.make(None, |e| {
                let rels = &mut e.touch(i)?.1;
                Ok((add_rel(rels, dir_of(&slide), "image", &picture, false), add_rel(rels, dir_of(&slide), kind, &part, false)))
            })?;
            let prog = f.prog;
            e.put(i, |p, a, r, n| {
                let [x, y, w, h] = c.map(emu);
                let called = ooxml::word("Objeto");
                let object = format!("<{p}:oleObj name=\"\" {r}:id=\"{data}\" imgW=\"{w}\" imgH=\"{h}\" progId=\"{prog}\"><{p}:embed/>");
                format!(
                    "<{p}:graphicFrame><{p}:nvGraphicFramePr><{p}:cNvPr id=\"{n}\" name=\"{called} {n}\"/><{p}:cNvGraphicFramePr><{a}:graphicFrameLocks noChangeAspect=\"1\"/></{p}:cNvGraphicFramePr><{p}:nvPr/></{p}:nvGraphicFramePr><{p}:xfrm><{a}:off x=\"{x}\" y=\"{y}\"/><{a}:ext cx=\"{w}\" cy=\"{h}\"/></{p}:xfrm><{a}:graphic><{a}:graphicData uri=\"http://schemas.openxmlformats.org/presentationml/2006/ole\"><mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:v=\"urn:schemas-microsoft-com:vml\" Requires=\"v\">{object}</{p}:oleObj></mc:Choice><mc:Fallback>{object}<{p}:pic><{p}:nvPicPr><{p}:cNvPr id=\"0\" name=\"\"/><{p}:cNvPicPr/><{p}:nvPr/></{p}:nvPicPr><{p}:blipFill><{a}:blip {r}:embed=\"{image}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch></{p}:blipFill><{p}:spPr><{a}:xfrm><{a}:off x=\"{x}\" y=\"{y}\"/><{a}:ext cx=\"{w}\" cy=\"{h}\"/></{a}:xfrm><{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom></{p}:spPr></{p}:pic></{p}:oleObj></mc:Fallback></mc:AlternateContent></{a}:graphicData></{a}:graphic></{p}:graphicFrame>"
                )
            })
        })
    }
    /// Another content for an object, with its picture; its size too, if it changes.
    pub fn set_embedded(&mut self, i: usize, shape: u32, b: Vec<u8>, f: &Format, png: Vec<u8>, size: Option<(f32, f32)>) -> R<()> {
        let gone = "el objeto ya no está en el documento";
        if !self.is_embedded(i, shape) {
            return Err(gone.into());
        }
        let slide = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        // Its picture until now goes with it, unless something else shows it.
        let rels = self.rels(i)?;
        let mut old = HashSet::new();
        self.xml(i)?.0.root.find(shape).ok_or(gone)?.walk(&mut |e| if e.is("blip") { old.extend(e.attr("embed")) });
        let (picture, part, kind) = self.embedded_parts(b, f, png)?;
        self.close_group();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let image = add_rel(&mut x.1, dir_of(&slide), "image", &picture, false);
            let data = add_rel(&mut x.1, dir_of(&slide), kind, &part, false);
            let pa = prefix(&mut x.0.root, A, "a");
            let rp = prefix(&mut x.0.root, RNS, "r");
            let frame = x.0.root.find_mut(shape).ok_or(gone)?;
            let (pp, mut pictures) = (frame.prefix().to_string(), 0);
            frame.walk_mut(&mut |e| {
                if e.is("oleObj") {
                    e.set_attr("progId", f.prog);
                    e.set_attr(&format!("{rp}:id"), &data);
                    e.remove_attr("spid");
                    // It said it was a link, or shown as an icon.
                    e.remove_attr("showAsIcon");
                } else if e.is("blip") {
                    e.set_attr(&format!("{rp}:embed"), &image);
                    e.children.clear();
                    pictures += 1;
                }
            });
            let place = frame.child("xfrm").and_then(|x| {
                let n = |c: &str, k: &str| x.child(c)?.attr(k)?.parse::<f32>().ok().map(|v| v / EMU);
                Some([n("off", "x")?, n("off", "y")?, n("ext", "cx")?, n("ext", "cy")?])
            });
            if let Some([px, py, pw, ph]) = place {
                let (w, h) = size.map_or((pw, ph), |(w, h)| (w.clamp(4., 4000.), h.clamp(4., 4000.)));
                let mut f = frame.clone();
                if pictures == 0 {
                    // Only the old drawing, somewhere else, showed it.
                    let c = [px, py, w, h].map(emu);
                    let pic = x.0.from_text(&format!("<{pp}:pic><{pp}:nvPicPr><{pp}:cNvPr id=\"0\" name=\"\"/><{pp}:cNvPicPr/><{pp}:nvPr/></{pp}:nvPicPr><{pp}:blipFill><{pa}:blip {rp}:embed=\"{image}\"/><{pa}:stretch><{pa}:fillRect/></{pa}:stretch></{pp}:blipFill><{pp}:spPr><{pa}:xfrm><{pa}:off x=\"{}\" y=\"{}\"/><{pa}:ext cx=\"{}\" cy=\"{}\"/></{pa}:xfrm><{pa}:prstGeom prst=\"rect\"><{pa}:avLst/></{pa}:prstGeom></{pp}:spPr></{pp}:pic>", c[0], c[1], c[2], c[3]));
                    let mut last = 0;
                    f.walk(&mut |e| if e.is("oleObj") { last = e.id });
                    f.find_mut(last).ok_or(gone)?.children.push(Child::E(pic));
                }
                set_xfrm(&mut x.0, &mut f, [px, py, w, h], &pa);
                *x.0.root.find_mut(shape).ok_or(gone)? = f;
            }
            let mut used = HashSet::new();
            embedded::used_relationships(&x.0.root, &mut used);
            // A damaged file may call a picture what is not: a layout goes nowhere.
            old.retain(|id| !used.contains(id) && rels.get(id).is_some_and(|r| r.kind == "image"));
            x.1.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| old.contains(&i))));
            e.charts.extend(old.iter().filter_map(|id| rels.get(id)).filter(|r| !r.external).map(|r| r.target.clone()));
            e.forget_charts(i)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(b: &[u8]) -> Vec<String> {
        let mut v: Vec<String> = Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| n.contains("media") || n.contains("embed")).map(String::from).collect();
        v.sort();
        v
    }
    fn png() -> Vec<u8> {
        b"\x89PNG\r\n\x1a\n".to_vec()
    }

    #[test]
    fn put_change_undo_save_and_copy() {
        let mut fonts = Fonts::default();
        let xlsx = embedded::by_ext("xlsx").unwrap();
        let mut e = Editor::blank();
        let id = e.insert_embedded(0, b"PKuno".to_vec(), &xlsx, png(), (200., 100.)).unwrap();
        assert!(e.is_embedded(0, id));
        assert_eq!(e.embedded(0, id).unwrap().prog, "Excel.Sheet.12");
        assert_eq!(names(&e.bytes().unwrap()), ["ppt/embeddings/objeto1.xlsx", "ppt/media/objeto1.png"]);
        let picture = |e: &mut Editor, f: &mut Fonts| e.draw(0, f).unwrap().0.commands.iter().find_map(|c| if let Command::Image { x, y, w, h, .. } = c { Some([*x, *y, *w, *h]) } else { None }).unwrap();
        let at = picture(&mut e, &mut fonts);
        assert!((at[2] - 200.).abs() < 0.1 && (at[3] - 100.).abs() < 0.1, "{at:?}");

        e.set_boxes(0, &[(id, [10., 20., 90., 45.])]).unwrap();
        let at = picture(&mut e, &mut fonts);
        assert!((at[0] - 10.).abs() < 0.1 && (at[2] - 90.).abs() < 0.1, "{at:?}");
        e.set_embedded(0, id, b"PKdos".to_vec(), &xlsx, png(), Some((60., 30.))).unwrap();
        assert_eq!(e.embedded_data(0, id).unwrap(), b"PKdos");
        assert!((picture(&mut e, &mut fonts)[2] - 60.).abs() < 0.1);
        let b = e.bytes().unwrap();
        assert_eq!(names(&b), ["ppt/embeddings/objeto2.xlsx", "ppt/media/objeto2.png"]);
        e.undo(false);
        assert_eq!(e.embedded_data(0, id).unwrap(), b"PKuno");
        assert_eq!(names(&e.bytes().unwrap()), ["ppt/embeddings/objeto1.xlsx", "ppt/media/objeto1.png"]);
        e.undo(true);
        assert_eq!(e.embedded_data(0, id).unwrap(), b"PKdos");

        // To another presentation, with what it has inside.
        let mut from = Editor::new(b).unwrap();
        let shape = from.embedded_objects(0)[0];
        let clip = from.copy(0, &[(shape, [0., 0., 60., 30.])]).unwrap();
        let bytes = from.clip_bytes(0, &clip).unwrap();
        let mut to = Editor::blank();
        let new = to.paste_bytes(0, &bytes).unwrap()[0];
        assert_eq!(to.embedded_data(0, new).unwrap(), b"PKdos");
        to.delete_shapes(0, &[new]).unwrap();
        assert!(!names(&to.bytes().unwrap()).iter().any(|n| n.contains("embeddings")));
    }

    /// Objects as PowerPoint 2007 left them: their picture is in an old drawing, elsewhere.
    #[test]
    fn one_without_a_picture_gets_it() {
        let mut e = Editor::blank();
        let xlsx = embedded::by_ext("xlsx").unwrap();
        let id = e.insert_embedded(0, b"PKuno".to_vec(), &xlsx, png(), (200., 100.)).unwrap();
        let x = e.touch(0).unwrap();
        x.0.root.walk_mut(&mut |e| if e.is("graphicData") {
            let mut o = e.child("AlternateContent").and_then(|a| a.child("Choice")).and_then(|a| a.child("oleObj")).unwrap().clone();
            o.set_attr("spid", "_x0000_s1026");
            e.children = vec![Child::E(o)];
        });
        assert!(e.is_embedded(0, id));
        e.set_embedded(0, id, b"PKdos".to_vec(), &xlsx, png(), None).unwrap();
        assert!(e.draw(0, &mut Fonts::default()).unwrap().0.commands.iter().any(|c| matches!(c, Command::Image { .. })));
        Editor::new(e.bytes().unwrap()).unwrap();
    }

    /// A damaged file may say that the picture of an object is a layout, and an old drawing may
    /// show the same picture: neither is taken away with the object.
    #[test]
    fn what_others_use_stays() {
        let xlsx = embedded::by_ext("xlsx").unwrap();
        let mut e = Editor::blank();
        e.insert_embedded(0, b"PKuno".to_vec(), &xlsx, png(), (200., 100.)).unwrap();
        let b = e.bytes().unwrap();
        let slide = e.d(0).unwrap().part.clone();
        let rels = Package::from_bytes(b.clone()).unwrap().relationships(&slide);
        let of = |k: &str| rels.iter().find(|r| r.1.kind == k).map(|r| (r.0.clone(), r.1.target.clone())).unwrap();
        let ((image, picture), (layout, part)) = (of("image"), of("slideLayout"));

        let mut q = Package::from_bytes(b.clone()).unwrap();
        let x = String::from_utf8(q.part(&slide).unwrap()).unwrap();
        q.set(&slide, x.replace(&format!("embed=\"{image}\""), &format!("embed=\"{layout}\"")).into_bytes());
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let id = e.embedded_objects(0)[0];
        e.set_embedded(0, id, b"PKdos".to_vec(), &xlsx, png(), None).unwrap();
        let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        assert!(q.exists(&part));
        assert!(q.relationships(&part).values().all(|r| r.external || q.exists(&r.target)));

        let mut q = Package::from_bytes(b).unwrap();
        q.set("ppt/drawings/vmlDrawing1.vml", b"<xml/>".to_vec());
        q.set("ppt/drawings/_rels/vmlDrawing1.vml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{RNS}/image\" Target=\"/{picture}\"/></Relationships>").into_bytes());
        ooxml::parts::edit(&mut q, &rels_path(&slide), |a| {
            let r = a.from_text(&format!("<Relationship Id=\"old\" Type=\"{RNS}/vmlDrawing\" Target=\"/ppt/drawings/vmlDrawing1.vml\"/>"));
            a.root.children.push(Child::E(r));
            Ok(())
        })
        .unwrap();
        let mut e = Editor::new(q.write().unwrap()).unwrap();
        let id = e.embedded_objects(0)[0];
        e.set_embedded(0, id, b"PKdos".to_vec(), &xlsx, png(), None).unwrap();
        assert!(names(&e.bytes().unwrap()).contains(&picture));
    }
}
