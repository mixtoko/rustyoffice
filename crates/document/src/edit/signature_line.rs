//! Lines to sign on (`o:signatureline`): they are a picture in an old drawing (VML), which is
//! arranged as the objects are, and say who has to sign.
use super::embedded::shape;
use super::*;
pub use ooxml::signature_line::SignatureLine;

pub(super) fn of(e: &Elem) -> Option<SignatureLine> {
    e.is("pict").then(|| shape(e)).flatten().and_then(SignatureLine::of_shape)
}

impl Editor {
    /// What the line to sign on at that drawing says, if it is one.
    pub fn signature_line(&self, id: u32) -> Option<SignatureLine> {
        self.root(id).find(id).and_then(of)
    }
    fn signature_picture(&mut self, from: &str, l: &SignatureLine) -> R<String> {
        self.q.refresh();
        let dir = self.part.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let part = (1..).map(|n| format!("{dir}/media/signature{n}.emf")).find(|p| !self.q.exists(p)).unwrap_or_default();
        let id = ooxml::parts::add_part(&mut self.q, from, &part, l.picture(), "image", "image/x-emf").map_err(err)?;
        // It goes when nothing uses it.
        self.embedded.push(part);
        Ok(id)
    }
    /// Puts one in the line, at the cursor.
    pub fn insert_signature_line(&mut self, sel: Selection, l: &SignatureLine) -> R<Selection> {
        let from = self.part_at(sel.1.p);
        let picture = self.signature_picture(&from, l)?;
        let n = self.embedded_objects().len() as u32 + self.max_docpr() + 1;
        self.insert_drawing(sel, &l.word(n, &picture, ooxml::signature_line::SIZE))
    }
    /// Changes what one says, and its picture.
    pub fn set_signature_line(&mut self, sel: Selection, id: u32, l: &SignatureLine) -> R<Selection> {
        let gone = "el espacio de firma ya no está en el documento";
        if self.signature_line(id).ok_or(gone)? == *l {
            return Ok(sel);
        }
        let from = self.part_at(id);
        let picture = self.signature_picture(&from, l)?;
        let p = self.paragraph_of(id).ok_or(gone)?;
        self.step(sel, false, |e| {
            let (pp, i, mut x) = e.place(p)?;
            open_alternate(&mut x, id);
            let s = x.find_mut(id).and_then(|o| o.elems_mut().find(|x| matches!(x.local(), "shape" | "rect"))).ok_or(gone)?;
            s.remove("signatureline");
            s.remove("imagedata");
            let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
            let image = e.tree.from_text(&format!("<v:imagedata xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:r=\"{rel}\" r:id=\"{picture}\" o:title=\"\"/>"));
            let line = e.tree.from_text(&l.vml());
            s.children.insert(0, Child::E(image));
            s.children.push(Child::E(line));
            e.set_paragraph(pp, i, x);
            Ok(sel)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: &str) -> SignatureLine {
        SignatureLine { name: name.into(), title: "Director".into(), instructions: "Read & sign".into(), comments: true, ..Default::default() }
    }
    fn drawings(e: &Editor) -> Vec<u32> {
        let mut v = vec![];
        e.tree.root.walk(&mut |x| if of(x).is_some() { v.push(x.id) });
        v
    }
    fn pictures(b: &[u8]) -> usize {
        Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| n.contains("media/")).count()
    }
    #[test]
    fn a_copy_is_another_line() {
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        let s = e.insert_signature_line(s, &line("Ann")).unwrap();
        let all = (TextPos { i: 0, ..s.0 }, s.1);
        let clip = e.copy(all).unwrap();
        e.paste((s.1, s.1), &clip).unwrap();
        let ids = |e: &Editor| drawings(e).into_iter().map(|d| e.signature_line(d).unwrap().id).collect::<Vec<_>>();
        let v = ids(&e);
        assert!(v.len() == 2 && v[0] != v[1], "{v:?}");
        // One that was cut is the same one.
        e.undo(false);
        let was = ids(&e);
        let s = e.delete(all).unwrap();
        e.paste(s, &clip).unwrap();
        assert_eq!(ids(&e), was);
    }
    #[test]
    fn put_change_arrange_and_undo() {
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        let s = e.write(s, "Signed: ", &[]).unwrap();
        let one = line("Ann");
        let s = e.insert_signature_line(s, &one).unwrap();
        let id = drawings(&e)[0];
        assert_eq!(e.object_at(TextPos { p: s.0.p, i: 8 }), Some(id));
        assert_eq!(e.signature_line(id), Some(one.clone()));
        let o = e.object_info(id).unwrap();
        assert!((o.width, o.height) == ooxml::signature_line::SIZE && !o.image);
        // Another size and another one to sign.
        let s = e.object_size(s, id, 240., 120.).unwrap();
        let two = SignatureLine { name: "Bob".into(), id: one.id.clone(), ..line("") };
        e.set_signature_line(s, id, &two).unwrap();
        let b = e.bytes().unwrap();
        assert_eq!(pictures(&b), 1);
        let again = Editor::new(b).unwrap();
        let k = drawings(&again)[0];
        assert_eq!((again.signature_line(k), again.object_info(k).unwrap().width), (Some(two), 240.));
        let blocks = format!("{:?}", again.doc.sections[0].blocks);
        assert!(blocks.contains("Image"), "{blocks}");
        for _ in 0..2 {
            e.undo(false);
        }
        assert_eq!(e.signature_line(drawings(&e)[0]), Some(one));
        e.undo(false);
        assert!(drawings(&e).is_empty() && pictures(&e.bytes().unwrap()) == 0);
    }
}
