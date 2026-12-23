//! Letters copied from a text of a slide, with their format and that of their paragraphs.
use super::*;
use crate::text_edit;

#[derive(Clone, Debug)]
pub struct TextClip {
    /// One per paragraph, with only the runs that were chosen.
    paragraphs: Vec<Elem>,
    rels: Relationships,
    /// Those of the text and of the relationships.
    prefix: String,
    prefix_rels: String,
    /// The same as plain text.
    pub text: String,
}

/// Leaves in what comes from another slide only the links that can be followed from this one.
fn relate(e: &mut Elem, c: &TextClip, here: &mut Tree, dir: &str, rp: &str) {
    // Extensions may be in a namespace that is not declared here.
    e.walk_mut(&mut |x| {
        x.remove("extLst");
    });
    let prefixes = reference_prefixes(e, &c.prefix_rels);
    let mut wanted = vec![];
    e.walk_mut(&mut |x| wanted.extend(references(x, &prefixes).into_iter().map(|(n, v)| (x.id, n, v))));
    let known = if wanted.is_empty() { Default::default() } else { list_rels(here, dir) };
    let mut gone = vec![];
    for (id, n, v) in wanted {
        let local = format!("{rp}:{}", n.rsplit(':').next().unwrap_or(&n));
        // Jumps to the next slide and the like name no relationship.
        if v.is_empty() {
            if let Some(x) = e.find_mut(id).filter(|_| n != local) {
                x.remove_attr(&n);
                x.set_attr(&local, "");
            }
            continue;
        }
        let rel = c.rels.get(&v).filter(|r| r.external || known.get(&v).is_some_and(|k| k.kind == r.kind && k.target == r.target));
        match (rel, e.find_mut(id)) {
            (Some(r), Some(x)) => {
                let new = add_rel(here, dir, &r.kind, &r.target, r.external);
                x.remove_attr(&n);
                x.set_attr(&local, &new);
            }
            _ => gone.push(id),
        }
    }
    if !gone.is_empty() {
        e.walk_mut(&mut |x| {
            x.children.retain(|h| !matches!(h, Child::E(c) if gone.contains(&c.id) || c.is("buBlip") && c.elems().any(|b| gone.contains(&b.id))));
        });
    }
}

impl Editor {
    pub fn copy_text(&mut self, i: usize, body: u32, from: BodyPos, until: BodyPos) -> R<TextClip> {
        let rels = self.rels(i)?;
        let x = &self.xml(i)?.0;
        let prefix_rels = x.root.namespace(RNS).unwrap_or_default();
        let tx = x.root.find(body).ok_or("el texto ya no está")?;
        let (paragraphs, prefix) = text_edit::chosen(tx, from, until);
        Ok(TextClip { paragraphs, rels, prefix, prefix_rels, text: text_edit::text_between(tx, from, until) })
    }
    /// Pastes them over a range. What they do not say themselves is as in the place they go to.
    pub fn paste_text(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, c: &TextClip) -> R<(u32, BodyPos)> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.text_with(i, shape, body, false, |a, here, t, p| {
            if p != c.prefix {
                return text_edit::replace(a, t, from, until, &c.text, &[], p);
            }
            let rp = prefix(&mut a.root, RNS, "r");
            let v = c.paragraphs.iter().map(|x| {
                let mut x = a.copy(x);
                relate(&mut x, c, here, dir_of(&part), &rp);
                x
            }).collect();
            text_edit::paste(a, t, from, until, v, p)
        })
    }
}
