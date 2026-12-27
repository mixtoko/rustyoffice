//! Objects with a document inside (`w:object`): what they are, their content, another one in its
//! place and new ones. To move them, change their size or how the text goes around them they are
//! seen as a picture for a moment, and written back as the old drawing (VML) that Word expects.
use super::objects::{emu, frame, from_emu, WP};
use super::*;
use crate::{Place, RelativeTo, Wrap};
use ooxml::embedded::{self, Format, Said};

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

/// The shape of an object that holds its picture.
pub(super) fn shape(e: &Elem) -> Option<&Elem> {
    e.elems().find(|x| matches!(x.local(), "shape" | "rect"))
}
pub(super) fn is_object(e: &Elem) -> bool {
    e.is("object") && shape(e).is_some() && e.elems().any(embedded::is_reference)
}
/// What is in an old drawing and is arranged as a picture: an object, or a line to sign on.
pub(super) fn is_framed(e: &Elem) -> bool {
    is_object(e) || super::signature_line::of(e).is_some()
}
/// An object as if it were a picture: what `objects` reads and changes.
pub(super) fn as_drawing(e: &Elem) -> Option<Elem> {
    if !is_framed(e) {
        return None;
    }
    let s = shape(e)?;
    let (w, h, anchor, alt) = crate::reader::vml_place(&s.to_node());
    let rel = s.child("imagedata").and_then(|i| i.attr("r:id")).unwrap_or_default();
    let (cx, cy) = (emu(w), emu(h));
    let descr = if alt.is_empty() { String::new() } else { format!(" descr=\"{}\"", ooxml::tree::escape(&alt)) };
    let inside = format!(
        "<wp:docPr id=\"1\" name=\"\"{descr}/><wp:cNvGraphicFramePr/><a:graphic xmlns:a=\"{A}\"><a:graphicData uri=\"{PIC}\"><pic:pic xmlns:pic=\"{PIC}\"><pic:blipFill><a:blip xmlns:r=\"r\" r:embed=\"{}\"/></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm></pic:spPr></pic:pic></a:graphicData></a:graphic>",
        ooxml::tree::escape(&rel)
    );
    let extent = format!("<wp:extent cx=\"{cx}\" cy=\"{cy}\"/>");
    let xml = match anchor {
        None => format!("<wp:inline xmlns:wp=\"{WP}\">{extent}{inside}</wp:inline>"),
        Some(a) => {
            let axis = |n: &str, (rel, at): (RelativeTo, Place), text: &str| {
                let rel = if rel == RelativeTo::Text { text } else { rel.word(n == "positionV") };
                let names = if n == "positionH" { ["left", "center", "right"] } else { ["top", "center", "bottom"] };
                let at = match at {
                    Place::Offset(v) => format!("<wp:posOffset>{}</wp:posOffset>", emu(v)),
                    Place::Aligned(k) => format!("<wp:align>{}</wp:align>", names[(k * 2.).round().clamp(0., 2.) as usize]),
                };
                format!("<wp:{n} relativeFrom=\"{rel}\">{at}</wp:{n}>")
            };
            let wrap = match (a.fitting, s.child("wrap").and_then(|w| w.attr("type")).as_deref()) {
                (Wrap::Square, Some("tight" | "through")) => "<wp:wrapTight wrapText=\"bothSides\"/>",
                (Wrap::Square, _) => "<wp:wrapSquare wrapText=\"bothSides\"/>",
                (Wrap::TopAndBottom, _) => "<wp:wrapTopAndBottom/>",
                (Wrap::Nothing, _) => "<wp:wrapNone/>",
            };
            format!(
                "<wp:anchor xmlns:wp=\"{WP}\" relativeHeight=\"{}\" behindDoc=\"{}\">{}{}{extent}{wrap}{inside}</wp:anchor>",
                a.depth,
                a.behind as u8,
                axis("positionH", a.h, "column"),
                axis("positionV", a.v, "paragraph")
            )
        }
    };
    let mut t = Tree::read(format!("<w:drawing xmlns:w=\"w\">{xml}</w:drawing>").as_bytes()).ok()?.root;
    t.id = e.id;
    Some(t)
}

/// How it is placed, without its size or what it shows.
fn place(d: &Elem) -> String {
    let mut o = String::new();
    if let Some(m) = frame(d) {
        let mut m = m.clone();
        m.children.retain(|h| matches!(h, Child::E(e) if e.local().starts_with("position") || e.local().starts_with("wrap")));
        m.write(&mut o);
    }
    o
}
/// Writes in the object what was changed in it as a picture.
pub(super) fn put_back(a: &mut Tree, e: &mut Elem, was: &Elem, now: &Elem) -> R<()> {
    let bad = "ese objeto no se puede cambiar aquí";
    let (m0, m) = (frame(was).ok_or(bad)?, frame(now).ok_or(bad)?);
    let size = |m: &Elem| m.child("extent").map(|x| (from_emu(x, "cx"), from_emu(x, "cy")));
    let alt = |m: &Elem| m.child("docPr").and_then(|d| d.attr("descr"));
    let k = e.children.iter().position(|h| matches!(h, Child::E(x) if matches!(x.local(), "shape" | "rect"))).ok_or(bad)?;
    let Child::E(s) = &mut e.children[k] else { return Err(bad.into()) };
    if alt(m0) != alt(m) {
        match alt(m) {
            Some(t) => s.set_attr("alt", &t),
            None => s.remove_attr("alt"),
        }
    }
    let mut style: Vec<(String, String)> = s.attr("style").unwrap_or_default().split(';').filter_map(|p| p.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let mut set = |k: &str, v: Option<String>| {
        let at = style.iter().position(|x| x.0 == k);
        match (at, v) {
            (Some(i), Some(v)) => style[i].1 = v,
            (None, Some(v)) => style.push((k.into(), v)),
            (Some(i), None) => drop(style.remove(i)),
            _ => {}
        }
    };
    let pt = |v: f32| format!("{}pt", (v * 100.).round() / 100.);
    if size(m0) != size(m) {
        let (w, h) = size(m).ok_or(bad)?;
        set("width", Some(pt(w)));
        set("height", Some(pt(h)));
    }
    if place(was) != place(now) {
        let floats = m.is("anchor");
        set("position", floats.then(|| "absolute".into()));
        let depth: i64 = m.attr("relativeHeight").and_then(|v| v.parse().ok()).unwrap_or(0).clamp(0, 0x7FFF_FFFF);
        let behind = matches!(m.attr("behindDoc").as_deref(), Some("1" | "true"));
        set("z-index", floats.then(|| if behind { -depth.max(1) } else { depth }.to_string()));
        for (n, margin, key) in [("positionH", "margin-left", "mso-position-horizontal"), ("positionV", "margin-top", "mso-position-vertical")] {
            let p = m.child(n).filter(|_| floats);
            let align = p.and_then(|p| p.child("align")).map(|a| a.text().trim().to_string());
            let offset = p.and_then(|p| p.child("posOffset")).and_then(|o| o.text().trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(0.) / 12700.;
            let rel = p.and_then(|p| p.attr("relativeFrom")).map(|r| RelativeTo::of_word(&r).vml(n == "positionV"));
            set(margin, p.map(|_| pt(offset)));
            set(key, align);
            set(&format!("{key}-relative"), rel.map(String::from));
        }
        let kind = m.elems().find_map(|x| match x.local() {
            "wrapSquare" => Some("square"),
            "wrapTight" | "wrapThrough" => Some("tight"),
            "wrapTopAndBottom" => Some("topAndBottom"),
            _ => None,
        });
        s.remove("wrap");
        if let Some(kind) = kind.filter(|_| floats) {
            s.children.push(Child::E(a.from_text(&format!("<w10:wrap xmlns:w10=\"urn:schemas-microsoft-com:office:word\" type=\"{kind}\"/>"))));
        }
    }
    let Child::E(s) = &mut e.children[k] else { return Err(bad.into()) };
    let text: Vec<String> = style.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    s.set_attr("style", &text.join(";"));
    Ok(())
}

impl Editor {
    pub fn is_embedded(&self, id: u32) -> bool {
        self.root(id).find(id).is_some_and(is_object)
    }
    /// What an object has inside, as the document says.
    pub fn embedded(&mut self, id: u32) -> Option<Said> {
        let part = self.part_at(id);
        let rels = self.q.relationships(&part);
        let e = self.root(id).find(id).filter(|e| is_object(e))?;
        embedded::said(e.elems().find(|x| embedded::is_reference(x))?, &rels)
    }
    /// Its content.
    pub fn embedded_data(&mut self, id: u32) -> Option<Vec<u8>> {
        let part = self.embedded(id)?.part?;
        self.q.refresh();
        self.q.part(&part).ok().filter(|b| b.len() <= embedded::MAX_BYTES)
    }
    /// The picture it shows.
    pub fn embedded_picture(&mut self, id: u32) -> Option<Vec<u8>> {
        let part = self.part_at(id);
        let rels = self.q.relationships(&part);
        let e = self.root(id).find(id).filter(|e| is_object(e))?;
        let r = rels.get(&shape(e)?.child("imagedata")?.attr("r:id")?).filter(|r| !r.external)?;
        self.q.part(&r.target).ok()
    }
    /// The objects there are, in the order of the document.
    pub fn embedded_objects(&self) -> Vec<u32> {
        let mut v = vec![];
        for t in std::iter::once(&self.tree).chain(self.others.iter().map(|p| &p.tree)) {
            t.root.walk(&mut |e| if is_object(e) { v.push(e.id) });
        }
        v.truncate(embedded::MAX_OBJECTS);
        v
    }
    /// New parts for a content and its picture (PNG). Returns their relationships.
    fn embedded_parts(&mut self, from: &str, b: Vec<u8>, f: &Format, png: Vec<u8>) -> R<(String, String)> {
        if b.len() > embedded::MAX_BYTES {
            return Err("el objeto es demasiado grande".into());
        }
        self.q.refresh();
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let free = |q: &Package, base: &str, ext: &str| (1..).map(|n| format!("{dir}/{base}{n}.{ext}")).find(|p| !q.exists(p)).unwrap_or_default();
        let picture = free(&self.q, "media/objeto", "png");
        let part = free(&self.q, "embeddings/objeto", f.ext);
        let kind = embedded::relationship(&b);
        let before = self.q.changes.clone();
        let image = ooxml::parts::add_part(&mut self.q, from, &picture, png, "image", "image/png").map_err(err)?;
        let data = ooxml::parts::add_part(&mut self.q, from, &part, b, kind, f.content).map_err(|e| {
            self.q.changes = before;
            err(e)
        })?;
        self.embedded.extend([picture, part]);
        Ok((image, data))
    }
    /// Puts an object in the line, at the cursor. Its size, in points, is made to fit.
    pub fn insert_embedded(&mut self, sel: Selection, b: Vec<u8>, f: &Format, png: Vec<u8>, (w, h): (f32, f32)) -> R<Selection> {
        let from = self.part_at(sel.1.p);
        let (image, data) = self.embedded_parts(&from, b, f, png)?;
        let (w, h) = (w.max(4.), h.max(4.));
        let k = (self.text_width(sel.1.p).max(36.) / w).min(600. / h).min(1.);
        let n = self.embedded_objects().len() as u32 + self.max_docpr() + 1;
        self.insert_drawing(sel, &embedded::word_object(n, f.prog, &image, &data, (w * k, h * k), (w, h)))
    }
    /// Another content for an object, with its picture; its size too, if it changes.
    pub fn set_embedded(&mut self, sel: Selection, id: u32, b: Vec<u8>, f: &Format, png: Vec<u8>, size: Option<(f32, f32)>) -> R<Selection> {
        let from = self.part_at(id);
        let gone = "el objeto ya no está en el documento";
        // They go when nothing uses them, as the file is written.
        let rels = self.q.relationships(&from);
        let old = self.root(id).find(id).filter(|e| is_object(e)).ok_or(gone)?;
        let mut used = HashSet::new();
        embedded::used_relationships(old, &mut used);
        let old: Vec<String> = used.iter().filter_map(|i| rels.get(i)).filter(|r| !r.external && matches!(r.kind.as_str(), "image" | "package" | "oleObject" | "aFChunk")).map(|r| r.target.clone()).collect();
        let (image, data) = self.embedded_parts(&from, b, f, png)?;
        self.embedded.extend(old);
        let p = self.paragraph_of(id).ok_or(gone)?;
        self.step(sel, false, |e| {
            let (pp, i, mut x) = e.place(p)?;
            open_alternate(&mut x, id);
            let o = x.find_mut(id).ok_or(gone)?;
            let shape = o.elems_mut().find(|x| matches!(x.local(), "shape" | "rect")).ok_or(gone)?;
            if shape.child("imagedata").is_none() {
                shape.children.insert(0, Child::E(e.tree.from_text("<v:imagedata xmlns:v=\"urn:schemas-microsoft-com:vml\"/>")));
            }
            if let Some(d) = shape.child_mut("imagedata") {
                d.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
                d.set_attr("r:id", &image);
            }
            let r = o.elems_mut().find(|x| embedded::is_reference(x)).ok_or(gone)?;
            r.set_attr("ProgID", f.prog);
            r.set_attr("xmlns:r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships");
            r.set_attr("r:id", &data);
            if let Some((w, h)) = size {
                // Its own size changes as much as the one it is seen at.
                let mut seen = None;
                e.change_drawing(o, |_, d| {
                    seen = super::objects::frame_mut(d).and_then(|m| m.child("extent")).map(|x| (from_emu(x, "cx"), from_emu(x, "cy")));
                    Ok(())
                })?;
                let own = |k| o.attr(k).and_then(|v| v.parse::<f32>().ok()).map(|v| v / 20.).filter(|v| *v > 0. && *v < 1e5);
                if let (Some((sw, sh)), Some(ow), Some(oh)) = (seen.filter(|s| s.0 > 0. && s.1 > 0.), own("dxaOrig"), own("dyaOrig")) {
                    // The one kept is rounded up to whole cells. Growing from it, an object would be a
                    // cell bigger with each change, and smaller in LibreOffice.
                    let plain = embedded::own_size(f.prog, (sw, sh));
                    let twips = |v: f32| (v * 20.).round() as i64;
                    let side = |new: f32, seen: f32, own: f32, plain: i64| if (twips(own) - plain).abs() < 2 { new } else { new * own / seen };
                    let (dx, dy) = embedded::own_size(f.prog, (side(w, sw, ow, plain.0), side(h, sh, oh, plain.1)));
                    // Seen as big as before, it is as big as before.
                    let dx = if (w - sw).abs() < 0.05 { twips(ow) } else { dx };
                    let dy = if (h - sh).abs() < 0.05 { twips(oh) } else { dy };
                    let pre = o.prefix().to_string();
                    o.set_attr(&format!("{pre}:dxaOrig"), &dx.to_string());
                    o.set_attr(&format!("{pre}:dyaOrig"), &dy.to_string());
                }
                e.change_drawing(o, |_, d| {
                    if let Some(x) = super::objects::frame_mut(d).and_then(|m| m.child_mut("extent")) {
                        x.set_attr("cx", &emu(w.clamp(4., 4000.)));
                        x.set_attr("cy", &emu(h.clamp(4., 4000.)));
                    }
                    Ok(())
                })?;
            }
            e.set_paragraph(pp, i, x);
            Ok(sel)
        })
    }
    /// Takes out of the package, to write it, the contents of objects that are no longer in the
    /// document. Returns what there was, to put it back: undoing may need them. In a damaged file
    /// they stay: tidying up never stops it from being saved.
    pub(super) fn without_old_objects(&mut self) -> Option<ooxml::Changes> {
        let ours: HashSet<String> = self.embedded.iter().map(|p| p.to_lowercase()).collect();
        let may_go = |r: &ooxml::Relationship| !r.external && (matches!(r.kind.as_str(), "package" | "oleObject") || ours.contains(&r.target.to_lowercase()));
        let names: Vec<String> = std::iter::once(self.part.clone()).chain(self.others.iter().map(|p| p.name.clone())).collect();
        let (mut unused, mut live) = (vec![], HashSet::new());
        for (i, name) in names.iter().enumerate() {
            let rels = self.q.relationships(name);
            if !rels.values().any(may_go) {
                continue;
            }
            let mut used = HashSet::new();
            embedded::used_relationships(if i == 0 { &self.tree.root } else { &self.others[i - 1].tree.root }, &mut used);
            let (stay, go): (Vec<_>, Vec<_>) = rels.into_iter().partition(|(id, r)| used.contains(id) || !may_go(r));
            live.extend(stay.into_iter().map(|r| r.1.target.to_lowercase()));
            if !go.is_empty() {
                unused.push((name, go));
            }
        }
        if unused.is_empty() {
            return None;
        }
        let before = self.q.changes.clone();
        if self.take_out(&names, unused, live).is_err() {
            self.q.changes = before;
            return None;
        }
        Some(before)
    }
    /// Those relationships of each part, and what nothing else points to.
    fn take_out(&mut self, names: &[String], unused: Vec<(&String, Vec<(String, ooxml::Relationship)>)>, mut live: HashSet<String>) -> R<()> {
        // What is pointed to from elsewhere (a chart and its workbook) stays.
        let parts: Vec<String> = self.q.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
        for r in parts {
            let Some(from) = r.replace("_rels/", "").strip_suffix(".rels").map(String::from) else { continue };
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&from)) {
                live.extend(self.q.relationships(&from).into_values().map(|r| r.target.to_lowercase()));
            }
        }
        let mut gone: Vec<String> = vec![];
        for (name, go) in unused {
            ooxml::parts::edit(&mut self.q, &ooxml::parts::rels_path(name), |a| {
                a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| go.iter().any(|g| g.0 == i))));
                Ok(())
            })
            .map_err(err)?;
            for (_, r) in go {
                if !live.contains(&r.target.to_lowercase()) && !gone.contains(&r.target) {
                    self.q.delete(&r.target);
                    gone.push(r.target);
                }
            }
        }
        let types = self.q.part("[Content_Types].xml").and_then(|b| ooxml::chart::parts::without_types(&b, &gone)).map_err(err)?;
        self.q.set("[Content_Types].xml", types);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::objects::Wrapper;
    use super::*;

    fn sheet() -> Format {
        embedded::by_ext("xlsx").unwrap()
    }
    fn with_object() -> (Editor, Selection, u32) {
        let mut e = Editor::blank();
        let s = e.start();
        let s = e.write((s, s), "Antes ", &[]).unwrap();
        let s = e.insert_embedded(s, b"PKuno".to_vec(), &sheet(), b"\x89PNG1".to_vec(), (200., 100.)).unwrap();
        let id = e.embedded_objects()[0];
        (e, s, id)
    }
    fn parts(b: &[u8]) -> Vec<String> {
        let mut v: Vec<String> = Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| n.contains("media") || n.contains("embed")).map(String::from).collect();
        v.sort();
        v
    }

    #[test]
    fn put_change_undo_and_save() {
        let (mut e, s, id) = with_object();
        assert_eq!(e.object_at(TextPos { p: s.1.p, i: s.1.i - 1 }), Some(id));
        let said = e.embedded(id).unwrap();
        assert_eq!((said.prog.as_str(), said.link.is_none()), ("Excel.Sheet.12", true));
        assert_eq!(e.embedded_data(id).unwrap(), b"PKuno");
        assert_eq!(parts(&e.bytes().unwrap()), ["word/embeddings/objeto1.xlsx", "word/media/objeto1.png"]);

        e.set_embedded(s, id, b"PKdos".to_vec(), &sheet(), b"\x89PNG2".to_vec(), Some((100., 50.))).unwrap();
        assert_eq!(e.embedded_data(id).unwrap(), b"PKdos");
        let i = e.object_info(id).unwrap();
        assert_eq!((i.width, i.height, i.image, i.wrapper), (100., 50., false, Wrapper::Inline));
        let own = |e: &Editor| e.root(id).find(id).map(|x| ["dxaOrig", "dyaOrig"].map(|k| x.attr(k).unwrap())).unwrap();
        assert_eq!(own(&e), ["2560", "1024"]);
        // What there was before does not stay in the file.
        let b = e.bytes().unwrap();
        assert_eq!(parts(&b), ["word/embeddings/objeto2.xlsx", "word/media/objeto2.png"]);
        let mut again = Editor::new(b).unwrap();
        let other = again.embedded_objects()[0];
        assert_eq!(again.embedded_data(other).unwrap(), b"PKdos");
        // Undoing brings it back, also after saving.
        e.undo(false).unwrap();
        assert_eq!(e.embedded_data(id).unwrap(), b"PKuno");
        assert_eq!(parts(&e.bytes().unwrap()), ["word/embeddings/objeto1.xlsx", "word/media/objeto1.png"]);
        e.undo(true).unwrap();
        assert_eq!(e.embedded_data(id).unwrap(), b"PKdos");
        e.delete_object(s, id).unwrap();
        assert!(e.embedded_objects().is_empty());
        assert!(parts(&e.bytes().unwrap()).is_empty());
    }

    /// One that is made smaller to fit the page still says how big it is: LibreOffice shows that much.
    #[test]
    fn a_wide_sheet_says_its_own_size() {
        let mut e = Editor::blank();
        let s = e.start();
        e.insert_embedded((s, s), b"PKuno".to_vec(), &sheet(), b"\x89PNG1".to_vec(), (1280., 256.)).unwrap();
        let id = e.embedded_objects()[0];
        assert!(e.object_info(id).unwrap().width < 600.);
        let x = e.root(id).find(id).unwrap();
        assert_eq!(["dxaOrig", "dyaOrig"].map(|k| x.attr(k).unwrap()), ["25600", "5120"]);
    }

    /// Rounded up to whole cells each time, it grew with every change and LibreOffice showed it smaller.
    #[test]
    fn its_own_size_does_not_grow_with_each_change() {
        let (mut e, s, id) = with_object();
        let own = |e: &Editor| e.root(id).find(id).map(|x| ["dxaOrig", "dyaOrig"].map(|k| x.attr(k).unwrap())).unwrap();
        for size in [(192., 75.), (192., 75.), (240., 90.), (192., 75.)] {
            e.set_embedded(s, id, b"PKdos".to_vec(), &sheet(), b"\x89PNG2".to_vec(), Some(size)).unwrap();
        }
        assert_eq!(own(&e), ["3840", "1536"]);
        // Nor when it is seen at another size than its own.
        e.object_size(s, id, 96., 37.5).unwrap();
        for _ in 0..4 {
            e.set_embedded(s, id, b"PKtres".to_vec(), &sheet(), b"\x89PNG3".to_vec(), Some((96., 37.5))).unwrap();
        }
        assert_eq!(own(&e), ["3840", "1536"]);
    }

    #[test]
    fn it_moves_and_grows_as_a_picture_and_word_still_finds_it() {
        let (mut e, s, id) = with_object();
        e.object_size(s, id, 150., 75.).unwrap();
        e.set_alt_text(s, id, "Ventas & más").unwrap();
        e.wrap(s, id, Wrapper::Square).unwrap();
        let i = e.object_info(id).unwrap();
        assert_eq!((i.width, i.height, i.wrapper, i.alt_text.as_str()), (150., 75., Wrapper::Square, "Ventas & más"));
        e.move_object(s, id, 90., s.1.p, 33.).unwrap();
        for w in [Wrapper::Behind, Wrapper::InFront, Wrapper::TopAndBottom, Wrapper::Narrow] {
            e.wrap(s, id, w).unwrap();
            assert_eq!(e.object_info(id).unwrap().wrapper, w);
        }
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        let id = again.embedded_objects()[0];
        let x = again.root(id).find(id).unwrap();
        assert!(x.is("object") && x.elems().any(|x| x.is("OLEObject")));
        let mut found = None;
        crate::paragraphs(&again.doc.sections[0].blocks, &mut |p| found = p.chunks.iter().find_map(|c| if let RunContent::Object(o) = &c.content { Some(o.clone()) } else { None }).or(found.take()));
        let o = found.unwrap();
        let a = o.anchor.clone().unwrap();
        assert_eq!((a.h, a.v, o.width, o.alt.as_str()), ((RelativeTo::Page, Place::Offset(90.)), (RelativeTo::Text, Place::Offset(33.)), 150., "Ventas & más"));
        again.wrap(s, id, Wrapper::Inline).unwrap();
        assert_eq!(again.object_info(id).unwrap().wrapper, Wrapper::Inline);
        assert_eq!(again.embedded_data(id).unwrap(), b"PKuno");
        assert!(again.object_border(s, id, Some((1., 0))).is_err());
    }

    #[test]
    fn a_copy_shares_the_content_until_it_changes() {
        let (mut e, s, id) = with_object();
        let all = (e.start(), s.1);
        let c = e.copy(all).unwrap();
        let s = e.paste((s.1, s.1), &c).unwrap();
        let v = e.embedded_objects();
        assert_eq!(v.len(), 2);
        let copy = *v.iter().find(|x| **x != id).unwrap();
        e.set_embedded(s, copy, b"PKotro".to_vec(), &sheet(), b"\x89PNG".to_vec(), None).unwrap();
        assert_eq!((e.embedded_data(id).unwrap(), e.embedded_data(copy).unwrap()), (b"PKuno".to_vec(), b"PKotro".to_vec()));
        assert_eq!(parts(&e.bytes().unwrap()).len(), 4);
    }

    /// A file with one of its parts changed.
    fn altered(b: Vec<u8>, part: &str, f: impl FnOnce(String) -> String) -> Vec<u8> {
        let mut q = Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part(part).unwrap()).unwrap();
        q.set(part, f(x).into_bytes());
        q.write().unwrap()
    }

    /// Without a list of types or of relationships that can be read, the object does not change,
    /// nothing is left halfway, and the document is saved all the same.
    #[test]
    fn a_damaged_file_is_saved_as_it_was() {
        let (mut e, ..) = with_object();
        let b = e.bytes().unwrap();
        for (part, end) in [("[Content_Types].xml", "</Types>"), ("word/_rels/document.xml.rels", "</Relationships>")] {
            let b = altered(b.clone(), part, |x| x.replace(end, ""));
            let mut e = Editor::new(b.clone()).unwrap();
            let s = (e.start(), e.start());
            for id in e.embedded_objects() {
                assert!(e.set_embedded(s, id, b"PKdos".to_vec(), &sheet(), b"\x89PNG2".to_vec(), None).is_err(), "{part}");
            }
            assert!(e.insert_embedded(s, b"PKdos".to_vec(), &sheet(), b"\x89PNG2".to_vec(), (20., 20.)).is_err(), "{part}");
            assert_eq!(parts(&e.bytes().unwrap()), parts(&b), "{part}");
            // Neither does what is no longer used stop it.
            for id in e.embedded_objects() {
                e.delete_object(s, id).unwrap();
            }
            e.write(s, "Hola", &[]).unwrap();
            Editor::new(e.bytes().unwrap()).unwrap();
        }
    }
    /// An object that says that its picture is the styles does not take them with it.
    #[test]
    fn what_is_not_of_the_object_stays() {
        let (mut e, ..) = with_object();
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b.clone()).unwrap();
        let rels = q.relationships("word/document.xml");
        let id = |k: &str| rels.iter().find(|r| r.1.kind == k).unwrap().0.clone();
        let (image, styles) = (format!("r:id=\"{}\"", id("image")), format!("r:id=\"{}\"", id("styles")));
        let b = altered(b, "word/document.xml", |x| x.replace(&image, &styles));
        let mut e = Editor::new(b).unwrap();
        let (s, id) = ((e.start(), e.start()), e.embedded_objects()[0]);
        e.set_embedded(s, id, b"PKdos".to_vec(), &sheet(), b"\x89PNG2".to_vec(), None).unwrap();
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        assert!(q.exists("word/styles.xml") && q.relationships("word/document.xml").values().any(|r| r.kind == "styles"));
    }
}
