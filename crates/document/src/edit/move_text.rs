//! The selected text taken to another place.
use super::*;

impl Editor {
    /// The text of a paragraph up to a place.
    pub fn text_before(&self, s: TextPos) -> String {
        self.logical(s.p).get(..s.i as usize).unwrap_or("").to_string()
    }
    /// Moves the selection, with its format, to `target`; with `copies` it stays here too.
    pub fn move_text(&mut self, sel: Selection, target: TextPos, copies: bool) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        if a == b || self.normalized((a, target)).0 == a && self.normalized((target, b)).0 == target {
            // Onto itself.
            return Ok(sel);
        }
        let clip = self.copy((a, b)).filter(|_| self.cell_block(a.p, b.p).is_none()).ok_or("esa selección no se puede arrastrar: córtala y pégala")?;
        self.as_one(|e| {
            let mut to = target;
            if !copies {
                e.delete((a, b))?;
                // What followed it now goes on from where it started; with changes tracked it is
                // still there, crossed out.
                if to.p == b.p && to.i >= b.i && !e.doc.track_changes {
                    to = TextPos { p: a.p, i: a.i + to.i - b.i };
                }
                if !e.exists(to) || to.i > e.len(to.p) {
                    return Err("ahí no se puede soltar".into());
                }
            }
            let end = e.paste((to, to), &clip)?.1;
            // Chosen still, to go on with it.
            Ok((to, end))
        })
    }
}
