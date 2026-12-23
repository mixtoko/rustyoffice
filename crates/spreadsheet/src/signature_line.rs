//! Lines to sign on over the cells. In the file they are a picture of the VML drawing that says
//! who has to sign; here, one kind of what is over the cells ([`Kind::Signature`]), which moves,
//! is chosen and goes as the objects do.
use crate::controls::{corners, spot, Control, Kind};
use crate::controls_edit::CANNOT;
use crate::controls_move::shape_id;
use crate::edit::{err, Editor, R};
use crate::Workbook;
use ooxml::form_controls::{well_formed, MAX};
use ooxml::parts::{add_part};
use ooxml::sheet_objects as so;
use ooxml::tree::{Child, Tree};
use std::sync::Arc;

pub use ooxml::signature_line::SignatureLine;

const GONE: &str = "el espacio de firma ya no está en el documento";

impl Editor {
    /// The picture of a line, related to the drawing, and how the relationship is called.
    fn signature_picture(&mut self, drawing: &str, b: &[u8]) -> R<String> {
        let part = (1..).map(|n| format!("xl/media/signature{n}.emf")).find(|p| !self.package.exists(p)).unwrap_or_default();
        add_part(&mut self.package, drawing, &part, b.to_vec(), "image", "image/x-emf").map_err(err)
    }
    /// Puts one over the cells, in that box in pixels of the sheet. Returns its place in the list.
    pub fn insert_signature_line(&mut self, l: &mut Workbook, i: usize, at: [f64; 4], line: &SignatureLine) -> R<usize> {
        self.takes_controls(l, i)?;
        if l.sheets[i].controls.len() >= MAX {
            return Err("No caben más objetos".into());
        }
        let picture = line.picture();
        let mut c = Control { kind: Kind::Signature, anchor: corners(&l.sheets[i], at), signature: Some(Box::new(line.clone())), ..Default::default() };
        self.whole(l, (i, spot(&c)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let drawing = match s.control_drawing(l, i) {
                Some(d) => d,
                None => s.new_control_drawing(i)?,
            };
            let shown = s.signature_picture(&drawing, &picture)?;
            let number = s.new_shape(i, &drawing, ("_x0000_t75", so::SHAPE_TYPE), |id, z| so::signature_shape(&c, id, &shown, (at[2] * 0.75, at[3] * 0.75), z))?;
            (c.id, c.picture) = (shape_id(&number.to_string()), Some(Arc::new(picture)));
            let v = Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls);
            v.push(c);
            Ok(v.len() - 1)
        })
    }
    /// Changes what one says, and its picture.
    pub fn set_signature_line(&mut self, l: &mut Workbook, i: usize, k: usize, line: &SignatureLine) -> R<()> {
        self.takes_controls(l, i)?;
        let old = l.sheets[i].controls.get(k).filter(|c| c.kind == Kind::Signature).ok_or(GONE)?.clone();
        if old.signature.as_deref() == Some(line) {
            return Ok(());
        }
        let picture = line.picture();
        self.whole(l, (i, spot(&old)), |s, l| {
            s.dump(l)?;
            s.package.refresh();
            let drawing = s.control_drawing(l, i).ok_or(CANNOT)?;
            let rels = s.package.relationships(&drawing);
            let shown = s.signature_picture(&drawing, &picture)?;
            let mut a = Tree::read(&well_formed(s.package.part(&drawing).map_err(err)?)).map_err(|_| CANNOT)?;
            let image = a.from_text(&format!("<v:imagedata xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" o:relid=\"{shown}\" o:title=\"\"/>"));
            let says = a.from_text(&line.vml());
            let e = a.root.elems_mut().find(|e| e.is("shape") && e.attr("id").as_deref() == Some(&old.id)).ok_or(GONE)?;
            let was = e.child("imagedata").and_then(|i| i.attr("relid")).and_then(|i| rels.get(&i)).filter(|r| !r.external && r.kind == "image").map(|r| r.target.clone());
            e.remove("imagedata");
            e.remove("signatureline");
            e.children.splice(0..0, [Child::E(image), Child::E(says)]);
            s.package.set(&drawing, a.write());
            s.let_go(&[Some(drawing)], &was.into_iter().collect::<Vec<_>>())?;
            let c = &mut Arc::make_mut(&mut Arc::make_mut(&mut l.sheets[i]).controls)[k];
            (c.signature, c.picture) = (Some(Box::new(line.clone())), Some(Arc::new(picture)));
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects_many::Item;

    fn media(b: &[u8]) -> usize {
        ooxml::Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| n.contains("media/")).count()
    }
    #[test]
    fn put_change_move_copy_and_remove() {
        let mut q = crate::blank::template("One");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let ann = SignatureLine { name: "Ann <A>".into(), title: "Director".into(), show_date: false, ..Default::default() };
        assert_eq!(e.insert_signature_line(&mut l, 0, [100., 40., 256., 128.], &ann).unwrap(), 0);
        let bob = SignatureLine { name: "Bob".into(), ..ann.clone() };
        e.set_signature_line(&mut l, 0, 0, &bob).unwrap();
        let (new, left) = e.duplicate_items(&mut l, 0, &[Item::Control(0)], (300., 0.)).unwrap();
        assert_eq!((new, left), (vec![Item::Control(1)], 0));
        let b = e.bytes(&l).unwrap();
        assert_eq!(media(&b), 2);
        assert!(testdir::package::problems(&b).is_empty(), "{:?}", testdir::package::problems(&b));
        let again = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        let v = &again.sheets[0].controls;
        assert_eq!((v.len(), v[0].kind, v[0].signature.as_deref()), (2, Kind::Signature, Some(&bob)));
        assert_eq!((v[0].anchor, v[0].picture.as_deref()), (l.sheets[0].controls[0].anchor, Some(&bob.picture())));
        assert!(v[1].signature.as_ref().is_some_and(|s| s.name == "Bob" && s.id != bob.id));
        e.remove_control(&mut l, 0, 1).unwrap();
        e.remove_control(&mut l, 0, 0).unwrap();
        assert_eq!(media(&e.bytes(&l).unwrap()), 0);
        for _ in 0..4 {
            e.undo(&mut l, false);
        }
        assert_eq!(l.sheets[0].controls[0].signature.as_deref(), Some(&ann));
    }
}
