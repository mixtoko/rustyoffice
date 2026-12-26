//! A shape of a text document alone in a drawing: what it looks like is seen and changed with all
//! that the shapes of a slide have, and only what changed goes back to it.
use super::*;
use ooxml::parts::add_part;

const SLIDE: &str = "ppt/slides/slide1.xml";
/// What of a shape goes back, by what replaces what: its fill, its line, its effects and its outline.
const GROUPS: [&[&str]; 4] = [&["noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill"], &["ln"], &["effectLst", "effectDag"], &["prstGeom", "custGeom"]];

pub struct Alone {
    pub editor: Editor,
    /// Its element, for the editor.
    pub id: u32,
    was: [Vec<String>; 4],
    /// The pictures it came with: their number here and there.
    known: Vec<(String, String)>,
}
/// One of those groups with what it has now: the elements that it had go away.
pub struct Changed {
    pub instead_of: &'static [&'static str],
    /// With the prefixes `a` and `r`, which it does not declare.
    pub xml: String,
}
/// What there is to change in the shape, and the pictures that are new: their number in the XML,
/// their extension and their bytes.
#[derive(Default)]
pub struct NewLook {
    pub parts: Vec<Changed>,
    pub pictures: Vec<(String, &'static str, Vec<u8>)>,
}

impl Alone {
    /// Its XML has the prefixes `p`, `a` and `r`, and does not declare them. `pictures`: the number
    /// each one has in it, its extension and its bytes. `theme`: the part with the colours it names.
    pub fn new(xml: &str, pictures: &[(String, String, Vec<u8>)], theme: Option<&[u8]>) -> Option<Alone> {
        let mut q = template::drawing();
        if let Some(t) = theme.filter(|t| Tree::read(t).is_ok_and(|t| t.root.is("theme"))) {
            q.set("ppt/theme/theme1.xml", t.to_vec());
        }
        let mut shape = Tree::read(format!("<x xmlns:p=\"{P}\" xmlns:a=\"{A}\" xmlns:r=\"{RNS}\">{xml}</x>").as_bytes()).ok()?.root;
        let mut known = vec![];
        for (i, (id, ext, b)) in pictures.iter().enumerate() {
            let ext = kind_of(ext)?;
            let new = add_part(&mut q, SLIDE, &format!("ppt/media/image{}.{ext}", i + 1), b.clone(), "image", content(ext)).ok()?;
            known.push((format!("own{i}"), id.clone(), new));
        }
        // By a name nobody has first: the numbers there and here are alike.
        for (from, to) in known.iter().map(|k| (&k.1, &k.0)).chain(known.iter().map(|k| (&k.0, &k.2))) {
            embedded(&mut shape, &mut |id| (id == from).then(|| to.clone()));
        }
        let mut body = String::new();
        shape.elems().next()?.write(&mut body);
        let slide = String::from_utf8(q.part(SLIDE).ok()?).ok()?;
        let at = slide.rfind("</p:spTree>")?;
        q.set(SLIDE, format!("{}{body}{}", &slide[..at], &slide[at..]).into_bytes());
        let mut editor = Editor::from_package(q).ok()?;
        let id = scoped(&editor.xml(0).ok()?.0)?.elems().rfind(|e| matches!(e.local(), "sp" | "cxnSp" | "pic"))?.id;
        let mut a = Alone { editor, id, was: Default::default(), known: known.into_iter().map(|k| (k.2, k.1)).collect() };
        a.was = a.now()?;
        Some(a)
    }
    /// It, as it is seen.
    pub fn view(&mut self, f: &mut render::Fonts) -> Option<ShapeView> {
        self.editor.draw(0, f).ok()?.1.into_iter().find(|s| s.id == self.id)
    }
    fn now(&mut self) -> Option<[Vec<String>; 4]> {
        let id = self.id;
        let x = self.editor.xml(0).ok()?;
        let p = scoped(&x.0)?.elems().find(|e| e.id == id)?.child("spPr")?;
        Some(GROUPS.map(|g| {
            let of = p.elems().filter(|e| g.contains(&e.local()));
            of.map(|e| {
                let mut s = String::new();
                e.write(&mut s);
                s
            })
            .collect()
        }))
    }
    /// What is not as it came.
    pub fn changes(&mut self) -> Option<NewLook> {
        let now = self.now()?;
        let mut c = NewLook::default();
        let part = self.editor.d(0)?.part.clone();
        let rels = list_rels(&self.editor.xml(0).ok()?.1, dir_of(&part));
        for (k, v) in now.iter().enumerate().filter(|(k, v)| **v != self.was[*k]) {
            let mut x = Tree::read(format!("<x xmlns:a=\"{A}\" xmlns:r=\"{RNS}\">{}</x>", v.concat()).as_bytes()).ok()?.root;
            let mut lost = false;
            let (known, q) = (&self.known, &mut self.editor.q);
            embedded(&mut x, &mut |id| {
                if let Some(k) = known.iter().find(|k| k.0 == id) {
                    return Some(k.1.clone());
                }
                let picture = rels.get(id).filter(|r| !r.external).and_then(|r| Some((kind_of(r.target.rsplit_once('.')?.1)?, q.part(&r.target).ok()?)));
                let Some((ext, b)) = picture else {
                    lost = true;
                    return None;
                };
                let name = format!("new{}", c.pictures.len());
                c.pictures.push((name.clone(), ext, b));
                Some(name)
            });
            if lost {
                return None;
            }
            let mut xml = String::new();
            x.elems().for_each(|e| e.write(&mut xml));
            c.parts.push(Changed { instead_of: GROUPS[k], xml });
        }
        Some(c)
    }
}
/// The numbers of the pictures inside, each changed for what `f` says.
fn embedded(x: &mut Elem, f: &mut dyn FnMut(&str) -> Option<String>) {
    x.walk_mut(&mut |e| {
        for k in ["r:embed", "r:link"] {
            if let Some(new) = e.attr(k).and_then(|v| f(&v)) {
                e.set_attr(k, &new);
            }
        }
    });
}
fn kind_of(ext: &str) -> Option<&'static str> {
    ["png", "jpg", "jpeg", "gif", "bmp", "svg", "webp", "tif", "tiff", "emf", "wmf"].into_iter().find(|k| ext.eq_ignore_ascii_case(k))
}
/// The content type of a picture with that extension.
pub fn content(ext: &str) -> &'static str {
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        _ => "image/png",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{FillLook, Gradient};
    use crate::Shadow;

    const SHAPE: &str = r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="a"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1270000" cy="635000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:schemeClr val="accent1"/></a:solidFill><a:ln w="12700"><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:ln></p:spPr></p:sp>"#;

    fn png(k: u8) -> Vec<u8> {
        render::image_write::fast_png(&[k; 16], 2, 2).unwrap()
    }
    #[test]
    fn only_what_changes_goes_back() {
        let theme = ooxml::theme::xml("x", &[1, 2, 3, 4, 0xABCDEF, 6, 7, 8, 9, 10, 11, 12], "Arial", "Arial");
        let mut a = Alone::new(SHAPE, &[], Some(theme.as_bytes())).unwrap();
        let v = a.view(&mut Default::default()).unwrap();
        assert_eq!((v.look.fill, v.bbox), (FillLook::Solid(0xABCDEF), [0., 0., 100., 50.]));
        assert!(a.changes().unwrap().parts.is_empty());
        let id = a.id;
        a.editor.set_shadow(0, &[id], Some(Shadow::default())).unwrap();
        let c = a.changes().unwrap();
        assert!(c.parts.len() == 1 && c.parts[0].instead_of.contains(&"effectLst") && c.parts[0].xml.starts_with("<a:effectLst><a:outerShdw "), "{}", c.parts[0].xml);
        a.editor.set_fill(0, &[id], &FillLook::Gradient(Gradient::two(1, 2)), 0.).unwrap();
        a.editor.change_line(0, &[id], &[], &LineChange { width: Some(3.), ..Default::default() }).unwrap();
        let c = a.changes().unwrap();
        assert_eq!(c.parts.iter().map(|p| p.xml[..5].to_string()).collect::<Vec<_>>(), ["<a:gr", "<a:ln", "<a:ef"]);
        assert!(c.parts[1].xml.contains("112233") && c.pictures.is_empty());
    }
    /// The pictures it had keep their number, whatever they have here; the new ones come with their bytes.
    #[test]
    fn pictures_there_and_back() {
        let shape = SHAPE.replace(r#"<a:solidFill><a:schemeClr val="accent1"/></a:solidFill>"#, r#"<a:blipFill><a:blip r:embed="rId1"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#);
        let mut a = Alone::new(&shape, &[("rId1".into(), "PNG".into(), png(9))], None).unwrap();
        assert_eq!(a.view(&mut Default::default()).unwrap().look.fill, FillLook::Picture);
        let id = a.id;
        a.editor.set_picture_place(0, &[(id, [0., 0., 100., 50.])], PicturePlace::Covering).unwrap();
        let c = a.changes().unwrap();
        assert!(c.parts.len() == 1 && c.pictures.is_empty() && c.parts[0].xml.contains("r:embed=\"rId1\"") && c.parts[0].xml.contains("srcRect"), "{}", c.parts[0].xml);
        a.editor.set_picture_fill(0, &[id], png(7), "png").unwrap();
        let c = a.changes().unwrap();
        assert_eq!((c.pictures.len(), c.pictures[0].1, c.pictures[0].2 == png(7)), (1, "png", true));
        assert!(c.parts[0].xml.contains(&format!("r:embed=\"{}\"", c.pictures[0].0)));
        // What is broken is not a shape.
        assert!(Alone::new("<p:sp>", &[], None).is_none() && Alone::new("", &[], None).is_none());
    }
}
