//! Hyphenation options of the document (`w:settings`): hyphenation zone, most hyphens in a row
//! and whether words in capitals are split.
use super::typography_edit::BEFORE_HYPHENATION;
use super::*;
use crate::typography::HyphenOptions;

const OWN: [&str; 3] = ["consecutiveHyphenLimit", "hyphenationZone", "doNotHyphenateCaps"];

impl Editor {
    pub fn set_hyphen_options(&mut self, sel: Selection, o: HyphenOptions) -> R<Selection> {
        let i = self.settings_part()?;
        self.step(sel, false, |e| {
            let id = e.others[i].tree.root.id;
            // Out with the old ones, from the end so the positions hold.
            let old: Vec<usize> = e.others[i].tree.root.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if OWN.contains(&x.local()))).map(|(k, _)| k).collect();
            for k in old.into_iter().rev() {
                e.subst(id, k, 1, vec![]);
            }
            let r = &e.others[i].tree.root;
            let mut k = r.children.iter().rposition(|h| matches!(h, Child::E(x) if BEFORE_HYPHENATION.contains(&x.local()) || x.is("autoHyphenation"))).map_or(0, |k| k + 1);
            let mut new = vec![];
            if o.limit > 0 {
                new.push(e.e("consecutiveHyphenLimit", &[("val", &o.limit.min(99).to_string())]));
            }
            new.push(e.e("hyphenationZone", &[("val", &((o.zone.clamp(0., 200.) * 20.).round() as i32).to_string())]));
            if o.no_caps {
                new.push(e.e("doNotHyphenateCaps", &[]));
            }
            for x in new {
                e.subst(id, k, 0, vec![Child::E(x)]);
                k += 1;
            }
            Ok(sel)
        })
    }
}
