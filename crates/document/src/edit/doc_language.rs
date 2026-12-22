//! The language of the whole document: the one of the text that does not say another.
use super::*;

/// The child with that name, made if it is missing.
fn child_or_new<'a>(e: &'a mut Elem, new: Elem, order: &[&str]) -> &'a mut Elem {
    let n = new.local().to_string();
    if e.child(&n).is_none() {
        insert(e, new, order);
    }
    e.child_mut(&n).expect("just put there")
}

impl Editor {
    /// `tag` is like `es-ES`. Text with a language of its own keeps it.
    pub fn set_document_language(&mut self, sel: Selection, tag: &str) -> R<Selection> {
        let ok = (2..=35).contains(&tag.len()) && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if !ok {
            return Err("ese idioma no vale".into());
        }
        self.step(sel, false, |e| {
            let i = e.styles_part()?;
            let r = &e.others[i].tree.root;
            let (id, pre) = (r.id, r.prefix().to_string());
            let at = r.children.iter().position(|h| matches!(h, Child::E(x) if x.is("docDefaults")));
            let old = at.and_then(|k| if let Child::E(x) = &r.children[k] { Some(x.clone()) } else { None });
            let [mut d, dr, rpr, l] = ["docDefaults", "rPrDefault", "rPr", "lang"].map(|n| e.tree.new(&format!("{pre}:{n}")));
            let n = old.is_some() as usize;
            if let Some(x) = old {
                d = x;
            }
            let x = child_or_new(&mut d, dr, &["rPrDefault", "pPrDefault"]);
            let x = child_or_new(x, rpr, &[]);
            child_or_new(x, l, R_ORDER).set_attr(&format!("{pre}:val"), tag);
            e.subst(id, at.unwrap_or(0), n, vec![Child::E(d)]);
            e.pending.all = true;
            Ok(sel)
        })
    }
}
