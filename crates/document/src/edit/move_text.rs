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
        let mut clip = self.copy((a, b)).filter(|_| self.cell_block(a.p, b.p).is_none()).ok_or("esa selección no se puede arrastrar: córtala y pégala")?;
        self.as_one(|e| {
            let mut to = target;
            if !copies {
                // Where what followed it is now.
                let next = if e.doc.track_changes {
                    // It is still there, crossed out, but what the author had just written.
                    let rest = e.len(b.p).saturating_sub(b.i);
                    let end = e.step((a, b), false, |e| e.delete_tracked((a, b)).map(|x| (x.1, x.1)))?.1;
                    if e.order.contains_key(&b.p) { TextPos { p: b.p, i: e.len(b.p).saturating_sub(rest) } } else { end }
                } else {
                    e.delete((a, b))?;
                    // In another cell they are not one paragraph now.
                    if a.p != b.p && e.order.contains_key(&b.p) { TextPos { p: b.p, i: 0 } } else { a }
                };
                if to.p == b.p && to.i >= b.i {
                    to = TextPos { p: next.p, i: next.i + to.i - b.i };
                }
                if !e.exists(to) || to.i > e.len(to.p) {
                    return Err("ahí no se puede soltar".into());
                }
            }
            if !copies {
                e.names_to_move(&mut clip.0, true);
            }
            let k = e.order.get(&to.p).copied();
            let end = e.paste((to, to), &clip)?.1;
            // An empty paragraph has been left to what goes in its place.
            if !e.exists(to) {
                to = k.and_then(|k| e.ids.get(k)).map_or(end, |p| TextPos { p: *p, i: 0 });
            }
            // Chosen still, to go on with it.
            Ok((to, end))
        })
    }
}
