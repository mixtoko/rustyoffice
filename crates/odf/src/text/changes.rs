//! Tracked changes inside others, and what a document would be with all of them accepted or
//! rejected, to know if one that was saved keeps them.
use super::deletions::{insertion_goes_on, outside};
use super::model::*;

/// What LibreOffice puts in a whole row that was inserted or deleted with nothing in it: a row with
/// no text of its own could not say it.
pub const NOTHING: &str = "\u{200D}";
/// Said when what was saved would not be the same.
pub const NOT_THE_SAME: &str = "Algún cambio registrado no se puede guardar igual en este formato: al aceptarlos o rechazarlos todos, el documento no quedaría como ahora.";

/// What LibreOffice puts before and after a floating object that was inserted or deleted.
const HOLDER: char = '\u{200B}';
/// The floating object written from there on, inserted or deleted, as LibreOffice writes it: at a
/// character and between two that are not seen. It loses it otherwise when the deletion is rejected,
/// and keeps it when the insertion is.
pub fn hold_floating(o: &mut String, from: usize) {
    const PLACE: &str = "text:anchor-type=\"";
    let Some(k) = o[from..].find(PLACE).map(|k| from + k + PLACE.len()) else { return };
    let Some(end) = o[k..].find('"').map(|e| k + e) else { return };
    match &o[k..end] {
        "paragraph" => o.replace_range(k..end, "char"),
        "char" => {}
        _ => return,
    }
    o.insert(from, HOLDER);
    o.push(HOLDER);
}
/// Without what `hold_floating` puts. `open`: the paragraph begins inside a change.
pub fn free_floating(ins: &mut Vec<Ins>, open: bool) {
    let floats = |i: &Ins| match i {
        Ins::Image(x) => x.anchor.is_some(),
        Ins::Chart(x) => x.anchor.is_some(),
        Ins::TextBox(x) => x.anchor.is_some(),
        Ins::Label(x) => x.anchor.is_some(),
        Ins::Figure(x) => x.anchor.is_some(),
        _ => false,
    };
    let mut depth = usize::from(open);
    let mut any = false;
    for k in 0..ins.len() {
        match &ins[k] {
            Ins::ChangeStart { .. } => depth += 1,
            Ins::ChangeEnd(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 || !floats(&ins[k]) {
            continue;
        }
        // What an embedded object has inside goes just before its picture.
        let before = k.checked_sub(1).map(|j| if matches!(ins[j], Ins::Object(_)) { j.saturating_sub(1) } else { j });
        let Some(j) = before.filter(|j| matches!(&ins[*j], Ins::Text { t, .. } if t.ends_with(HOLDER))) else { continue };
        if !matches!(ins.get(k + 1), Some(Ins::Text { t, .. }) if t.starts_with(HOLDER)) {
            continue;
        }
        any = true;
        if let Ins::Text { t, .. } = &mut ins[j] {
            t.pop();
        }
        if let Ins::Text { t, .. } = &mut ins[k + 1] {
            t.remove(0);
        }
    }
    if any {
        ins.retain(|i| !matches!(i, Ins::Text { t, .. } if t.is_empty()));
    }
}
fn is_cut(i: &Ins) -> bool {
    matches!(i, Ins::Break(Break::Page | Break::Column, _))
}
/// What is in a change that is in another: something inserted that was deleted later is both things.
fn within(around: &Mark, m: Mark) -> Mark {
    let who = |m: &Mark| Some(Box::new((m.author.clone(), m.date.clone())));
    match (around.kind, m.kind) {
        (ChangeKind::Insertion, ChangeKind::Deleted) => Mark { inserted: m.inserted.or_else(|| who(around)), ..m },
        (ChangeKind::Deleted, ChangeKind::Insertion) => Mark { inserted: who(&m), ..around.clone() },
        (ChangeKind::Deleted, ChangeKind::Deleted) => Mark { inserted: m.inserted.or_else(|| around.inserted.clone()), ..m },
        (ChangeKind::Insertion, ChangeKind::Insertion) => m,
    }
}
/// The changes one after another, none inside another, and the page breaks in one of their own:
/// the paragraph is cut at them. `around` are those that were open before.
pub fn flat(ins: Vec<Ins>, around: &[(usize, Mark)]) -> Vec<Ins> {
    let mut depth = around.len();
    let simple = ins.iter().all(|i| {
        match i {
            Ins::ChangeStart { .. } => depth += 1,
            Ins::ChangeEnd(_) => depth = depth.saturating_sub(1),
            _ => return depth == 0 || !is_cut(i),
        }
        depth < 2
    });
    // Word writes each piece of a field in a change of its own, and the field is one thing here.
    let empty = |x: &[Ins]| matches!(x, [Ins::ChangeStart { .. }, Ins::ChangeEnd(_)]);
    if simple && !ins.windows(2).any(empty) {
        return ins;
    }
    fn start(v: &mut Vec<Ins>, x: Option<&(usize, Mark)>) {
        v.extend(x.map(|(id, m)| m.start(*id)));
    }
    fn end(v: &mut Vec<Ins>, x: Option<&(usize, Mark)>) {
        let Some((id, _)) = x else { return };
        if matches!(v.last(), Some(Ins::ChangeStart { id: k, .. }) if k == id) {
            v.pop();
        } else {
            v.push(Ins::ChangeEnd(*id));
        }
    }
    let mut stack = around.to_vec();
    let mut v = Vec::with_capacity(ins.len() + 8);
    for i in ins {
        match i {
            Ins::ChangeStart { id, .. } => {
                let Some(m) = super::deletions::change(&i) else { continue };
                end(&mut v, stack.last());
                let m = match stack.last() {
                    Some((_, a)) => within(a, m),
                    None => m,
                };
                stack.push((id, m));
                start(&mut v, stack.last());
            }
            Ins::ChangeEnd(id) => match stack.iter().rposition(|x| x.0 == id) {
                Some(k) if k + 1 == stack.len() => {
                    end(&mut v, stack.last());
                    stack.pop();
                    start(&mut v, stack.last());
                }
                Some(k) => drop(stack.remove(k)),
                None => v.push(i),
            },
            i if is_cut(&i) => {
                end(&mut v, stack.last());
                start(&mut v, stack.last());
                v.push(i);
                v.extend(stack.last().map(|x| Ins::ChangeEnd(x.0)));
                start(&mut v, stack.last());
            }
            i => v.push(i),
        }
    }
    v
}

/// Every list of blocks there is, the inner ones first.
fn lists(b: &mut [Block], f: &mut dyn FnMut(&mut [Block])) {
    for x in b.iter_mut() {
        match x {
            Block::T(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| lists(&mut c.blocks, f)),
            Block::Index(x) => {
                lists(&mut x.title, f);
                lists(&mut x.blocks, f);
            }
            Block::P(p) => p.ins.iter_mut().for_each(|i| match i {
                Ins::Note { body, .. } => lists(body, f),
                Ins::TextBox(b) => lists(&mut b.blocks, f),
                Ins::Figure(b) => b.texts.iter_mut().for_each(|t| lists(&mut t.1, f)),
                _ => {}
            }),
            Block::Open(_) | Block::Close(_) => {}
        }
    }
    f(b);
}
impl Doc {
    /// Word can say that the last paragraph of a text was inserted. Here there has to be another one
    /// after the end that was: it is the one before all that came with it.
    pub fn ends_before(&mut self) {
        for s in &mut self.sections {
            lists(&mut s.blocks, &mut |b| {
                let mut without = None;
                (0..b.len()).for_each(|k| end_before(b, k, &mut without));
            });
        }
    }
    /// What there would be with everything accepted or rejected: each paragraph with text, and each
    /// row and cell.
    pub fn decided(&self, accept: bool) -> Vec<String> {
        let mut w = Decided { accept, ..Default::default() };
        self.sections.iter().for_each(|s| w.blocks(&s.blocks));
        w.end();
        w.out
    }
    pub fn has_changes(&self) -> bool {
        self.sections.iter().any(|s| any(&s.blocks))
    }
}
/// `without` is the last one that had none before it, with its change: another with the same looks no
/// further back than that.
fn end_before(b: &mut [Block], k: usize, without: &mut Option<(usize, Mark)>) {
    let whole = |b: &Block, m: &Mark| match b {
        Block::P(p) => p.mark.as_deref() == Some(m) && !outside(&p.ins, ChangeKind::Insertion),
        Block::T(t) => t.float.is_none() && t.rows.iter().all(|r| r.mark.as_deref() == Some(m)),
        _ => false,
    };
    let Block::P(p) = &b[k] else { return };
    let Some(m) = p.mark.as_deref().filter(|m| m.kind == ChangeKind::Insertion).cloned() else { return };
    if matches!(b.get(k + 1), Some(Block::P(_))) || !whole(&b[k], &m) || insertion_goes_on(b, k) {
        return;
    }
    let from = without.as_ref().filter(|w| w.1 == m).map_or(0, |w| w.0);
    let before = b[from..k].iter().rposition(|x| !whole(x, &m)).map(|j| from + j);
    let Some(j) = before.filter(|j| matches!(&b[*j], Block::P(p) if p.mark.is_none())) else {
        *without = Some((k, m));
        return;
    };
    if let Block::P(p) = &mut b[k] {
        p.mark = None;
    }
    if let Block::P(p) = &mut b[j] {
        p.mark = Some(Box::new(m));
    }
}
/// Said of the breaks that go in what comes after them, where there is no place for a change.
pub const BREAKS: &str = "Los saltos de página, de columna o de sección insertados o eliminados con el control de cambios se guardan sin marcar.";
/// Said of an RTF that begins with a line break with a tracked change: it is well written, but
/// LibreOffice reads nothing of what follows it.
pub const FIRST_BREAK: &str = "Otros programas pueden no leer un RTF que empieza por un salto de línea insertado o eliminado con el control de cambios.";
impl Doc {
    /// If the first thing of the text is a line break with a tracked change.
    pub fn begins_with_changed_break(&self) -> bool {
        let Some(Block::P(p)) = self.sections.first().and_then(|s| s.blocks.first()) else { return false };
        let mut changed = false;
        for i in &p.ins {
            match i {
                Ins::ChangeStart { .. } => changed = true,
                Ins::ChangeEnd(_) => changed = false,
                Ins::Break(Break::Line, _) => return changed,
                Ins::FormatStart(_) | Ins::FormatEnd => {}
                _ => return false,
            }
        }
        false
    }
    /// If some section break has a tracked change or, with `pages`, some page or column break.
    pub fn changed_breaks(&self, pages: bool) -> bool {
        let n = self.sections.len().saturating_sub(1);
        self.sections[..n].iter().any(|s| matches!(s.blocks.last(), Some(Block::P(p)) if p.mark.is_some())) || pages && self.sections.iter().any(|s| cuts(&s.blocks))
    }
}
fn cuts(b: &[Block]) -> bool {
    b.iter().any(|b| match b {
        Block::P(p) => p.ins.windows(3).any(|x| matches!(&x[0], Ins::ChangeStart { .. }) && is_cut(&x[1])),
        Block::T(t) => t.rows.iter().flat_map(|r| &r.cells).any(|c| cuts(&c.blocks)),
        Block::Index(x) => cuts(&x.title) || cuts(&x.blocks),
        Block::Open(_) | Block::Close(_) => false,
    })
}
/// If there is some change of text, of an end of paragraph or of a row.
fn any(b: &[Block]) -> bool {
    b.iter().any(|b| match b {
        Block::P(p) => {
            p.mark.is_some()
                || p.ins.iter().any(|i| match i {
                    Ins::ChangeStart { .. } | Ins::DeletedBreak(_) => true,
                    Ins::Note { body, .. } => any(body),
                    Ins::TextBox(b) => any(&b.blocks),
                    Ins::Figure(b) => b.texts.iter().any(|t| any(&t.1)),
                    _ => false,
                })
        }
        Block::T(t) => t.rows.iter().any(|r| r.mark.is_some() || r.cells.iter().any(|c| any(&c.blocks))),
        Block::Index(x) => any(&x.title) || any(&x.blocks),
        Block::Open(_) | Block::Close(_) => false,
    })
}
#[derive(Default)]
struct Decided {
    accept: bool,
    out: Vec<String>,
    now: String,
    /// The change that is open takes away what is in it.
    gone: bool,
}
impl Decided {
    fn goes(&self, m: &Mark) -> bool {
        if self.accept { m.kind == ChangeKind::Deleted } else { m.kind == ChangeKind::Insertion || m.inserted.is_some() }
    }
    fn end(&mut self) {
        if !self.now.is_empty() {
            self.out.push(std::mem::take(&mut self.now));
        }
    }
    fn apart(&mut self, b: &[Block]) {
        let (now, gone) = (std::mem::take(&mut self.now), std::mem::take(&mut self.gone));
        self.blocks(b);
        self.end();
        (self.now, self.gone) = (now, gone);
    }
    fn blocks(&mut self, b: &[Block]) {
        for x in b {
            match x {
                Block::P(p) => {
                    self.inside(&p.ins);
                    if !p.mark.as_ref().is_some_and(|m| self.goes(m)) {
                        self.end();
                    }
                }
                Block::T(t) => {
                    for r in &t.rows {
                        if r.mark.as_ref().is_some_and(|m| self.goes(m)) {
                            continue;
                        }
                        self.end();
                        self.out.push("row".into());
                        for c in r.cells.iter().filter(|c| c.vmerge != VMerge::Continue) {
                            self.out.push("cell".into());
                            self.apart(&c.blocks);
                        }
                    }
                }
                Block::Index(x) => {
                    self.blocks(&x.title);
                    self.blocks(&x.blocks);
                }
                Block::Open(_) | Block::Close(_) => {}
            }
        }
    }
    fn inside(&mut self, ins: &[Ins]) {
        for i in ins {
            match i {
                Ins::ChangeStart { .. } => self.gone = super::deletions::change(i).is_some_and(|m| self.goes(&m)),
                Ins::ChangeEnd(_) => self.gone = false,
                Ins::DeletedBreak(b) => {
                    if !b.bare && !self.goes(&b.mark) {
                        self.end();
                    }
                    let gone = std::mem::take(&mut self.gone);
                    if !self.goes(&b.mark) {
                        self.blocks(&b.between);
                    }
                    self.gone = gone;
                }
                _ if self.gone => {}
                Ins::Text { t, .. } => self.now.push_str(t),
                Ins::Tab { .. } => self.now.push('\t'),
                Ins::Break(Break::Line, _) => self.now.push('\n'),
                Ins::Break(..) => self.end(),
                Ins::Note { body, .. } => self.apart(body),
                Ins::TextBox(b) => self.apart(&b.blocks),
                Ins::Figure(b) => b.texts.iter().for_each(|t| self.apart(&t.1)),
                _ => {}
            }
        }
    }
}

/// A row whose mark is not that of the first change in it, with something that says it.
pub fn told(r: &Row) -> Option<Row> {
    let m = r.mark.as_deref()?;
    if super::deletions::of_row(r).as_deref() == Some(m) {
        return None;
    }
    let mut r = r.clone();
    let p = r.cells.iter_mut().filter(|c| c.vmerge != VMerge::Continue).flat_map(|c| &mut c.blocks).find_map(|b| if let Block::P(p) = b { Some(p) } else { None })?;
    p.ins.splice(0..0, [m.start(0), Ins::Text { t: NOTHING.into(), style: None, pc: Default::default() }, Ins::ChangeEnd(0)]);
    // With something in it that is not in that change, nothing says it.
    super::deletions::of_row(&r).is_some().then_some(r)
}
/// And without it, once it has been read.
pub fn untold(r: &mut Row) {
    for b in r.cells.iter_mut().flat_map(|c| &mut c.blocks) {
        let Block::P(p) = b else { continue };
        if let Some(k) = p.ins.iter().position(|i| matches!(i, Ins::Text { t, .. } if t == NOTHING)) {
            if k > 0 && matches!((&p.ins[k - 1], p.ins.get(k + 1)), (Ins::ChangeStart { .. }, Some(Ins::ChangeEnd(_)))) {
                p.ins.drain(k - 1..k + 2);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(kind: ChangeKind, author: &str) -> Mark {
        Mark { kind, author: author.into(), date: String::new(), inserted: None }
    }
    fn text(t: &str) -> Ins {
        Ins::Text { t: t.into(), style: None, pc: PropC::default() }
    }
    /// Each piece of text with who inserted it and who deleted it.
    fn told(ins: &[Ins]) -> String {
        let mut now = String::new();
        let mut o = String::new();
        for i in ins {
            match i {
                Ins::ChangeStart { kind, author, inserted, .. } => {
                    assert!(now.is_empty(), "one inside another");
                    now = match kind {
                        ChangeKind::Insertion => format!("+{author}"),
                        ChangeKind::Deleted => inserted.as_ref().map(|x| format!("+{}", x.0)).unwrap_or_default() + "-" + author,
                    };
                }
                Ins::ChangeEnd(_) => now.clear(),
                Ins::Text { t, .. } => o += &format!("{t}{now} "),
                _ => o += &format!("/{now} "),
            }
        }
        o
    }
    #[test]
    fn changes_one_inside_another() {
        let (ana, luis) = (mark(ChangeKind::Insertion, "Ana"), mark(ChangeKind::Deleted, "Luis"));
        let v = vec![ana.start(1), text("a"), luis.start(2), text("b"), Ins::Break(Break::Page, None), text("c"), Ins::ChangeEnd(2), text("d"), Ins::ChangeEnd(1), text("e")];
        assert_eq!(told(&flat(v, &[])), "a+Ana b+Ana-Luis /+Ana-Luis c+Ana-Luis d+Ana e ");
        // One that began in another paragraph is still open at the end.
        let mut v = flat(vec![text("a"), luis.start(2), text("b"), Ins::ChangeEnd(2), text("c")], &[(1, ana.clone())]);
        assert!(matches!(v[1], Ins::ChangeEnd(1)));
        v.insert(0, ana.start(1));
        assert_eq!(told(&v), "a+Ana b+Ana-Luis c+Ana ");
        let v = vec![luis.start(1), ana.start(2), text("a"), Ins::ChangeEnd(2), Ins::ChangeEnd(1), luis.start(3), Ins::ChangeEnd(3)];
        assert_eq!(told(&flat(v, &[])), "a+Ana-Luis ");
    }
}
