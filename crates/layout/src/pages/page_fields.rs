//! What says the number of its page, and is laid out before it is known which one that is: a paragraph
//! that goes on in the next page, the cells of a table, the notes that do not fit. When it gets to
//! another page, the lines that say it are written again, with the words they had.
use super::*;
use document::fields::LiveField;

/// Rows of a table inside a cell that are measured again to draw one of them: more stay as they are.
const MOST_ROWS: usize = 50;

/// How to lay out again a piece that depends on the number of its page.
#[derive(Clone, Debug)]
pub(crate) struct Paged {
    /// The open pages when it was, counting the last one.
    page: usize,
    how: How,
    over: Option<Color>,
    grid: f32,
    depth: usize,
}
#[derive(Clone, Debug)]
enum How {
    /// One of the pieces of a line, and the objects at the start of its paragraph that go round it.
    Line(Option<(Arc<LineOf>, usize)>, Option<Beside>),
    /// All of a turned cell.
    Turned(Arc<Cell>, f32, (bool, bool), f32),
    /// A row of a table inside a cell, for this width.
    Row(Arc<Table>, usize, f32),
}
/// Where the objects that a paragraph has beside its text are laid out: from where in the stack, the
/// space above its text and the width.
#[derive(Clone, Debug)]
pub(super) struct Beside {
    p: Arc<Paragraph>,
    start: f32,
    before: f32,
    w: f32,
}
#[derive(Clone, Debug)]
pub(super) struct LineOf {
    p: Arc<Paragraph>,
    atoms: Vec<Atom>,
    edges: Edges,
    /// The first and the last one of its paragraph.
    ends: (bool, bool),
    part: (f32, f32),
    /// The limits it had, and the width of its stack.
    room: (f32, f32),
    w: f32,
    /// Objects of the paragraph already drawn beside the text.
    done: usize,
}
/// The atoms of a line, before it is drawn, if what it says depends on its page.
pub(super) struct Kept {
    pub line: usize,
    pub atoms: Vec<Atom>,
    pub room: (f32, f32),
}

/// Whether what it shows is not the same on another page.
fn is_of_page(c: &RunContent) -> bool {
    match c {
        RunContent::PageNum => true,
        RunContent::Field(f) => matches!(f.kind, LiveField::PageAt { .. }),
        _ => false,
    }
}
/// Whether there may be text in a drawing.
pub(super) fn has_text(d: &Drawing) -> bool {
    match d {
        Drawing::Hidden | Drawing::Image { .. } | Drawing::Chart(_) | Drawing::Stub(_) | Drawing::Line { .. } | Drawing::Label(_) => false,
        Drawing::Rect { blocks, .. } => !blocks.is_empty(),
        Drawing::Art(a) => a.inside.as_deref().is_some_and(has_text),
        _ => true,
    }
}
/// The fields of a paragraph that depend on the page, by their place in the text.
fn fields_of(p: &Paragraph) -> impl Iterator<Item = (u32, &Run)> {
    p.chunks.iter().scan(0, |at, r| {
        let begin = *at;
        *at += r.content.len() as u32;
        Some((begin, r))
    }).filter(|(_, r)| is_of_page(&r.content))
}
/// Whether some of the atoms may show the page: of a field, or of an object with text.
pub(super) fn may_say(p: &Paragraph, at: &[Atom]) -> bool {
    at.iter().any(|a| matches!(&a.kind, Kind::Object(_)) || a.source.fixed && a.source.p == p.id && fields_of(p).any(|f| f.0 == a.source.begin))
}

impl<'a> Engine<'a> {
    /// The number of the page that is being filled, for the text.
    pub(super) fn say_page(&mut self) {
        let Some((num, sec)) = self.page_list.last().map(|p| (p.num, p.sec)) else { return };
        self.page_num = number(num, &self.doc.shape(sec).page_num_format);
        self.page_value = (num, sec);
    }
    /// What the text says of its page, now that it is on another one, from an atom of the paragraph on.
    pub(super) fn renew(&mut self, p: &Paragraph, at: &mut Vec<Atom>, from: usize) {
        let fields: Vec<(u32, &Run)> = fields_of(p).filter(|f| f.1.prop.ruby.is_none()).collect();
        if fields.is_empty() || !self.doc.codes(p.id).is_empty() {
            return;
        }
        let mut k = from;
        let outer = std::mem::replace(&mut self.bidi, crate::bidi_line::paragraph_levels(p));
        while k < at.len() {
            let source = at[k].source;
            let found = if source.fixed && source.p == p.id { fields.binary_search_by_key(&source.begin, |f| f.0).ok() } else { None };
            let Some(i) = found else {
                k += 1;
                continue;
            };
            let same = |a: &Atom| a.source.fixed && a.source.p == p.id && a.source.begin == source.begin;
            let n = at[k..].iter().take_while(|a| same(a)).count();
            // Its beginning stayed in the page before.
            if k == from && from > 0 && same(&at[from - 1]) {
                k += n;
                continue;
            }
            let run = fields[i].1;
            let text = match &run.content {
                RunContent::Field(f) => match &f.kind {
                    LiveField::PageAt { after, format } => self.page_at(*after, *format),
                    _ => f.cached.clone(),
                },
                _ => self.page_num.clone(),
            };
            let level = at[k].level;
            let mut v = vec![];
            self.text(&text, &run.prop, source, &mut v);
            v.iter_mut().for_each(|a| (a.source, a.level) = (source, level));
            let len = v.len();
            at.splice(k..k + n, v);
            k += len;
        }
        self.bidi = outer;
    }

    fn paged(&mut self, how: How) -> Option<Box<Paged>> {
        self.any_paged = true;
        Some(Box::new(Paged { page: self.page_list.len(), how, over: self.over, grid: self.grid, depth: self.depth }))
    }
    /// Remembers how to lay out again the pieces `v` of a line.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn keep_line(&mut self, p: &Arc<Paragraph>, kept: Kept, edges: &Edges, ends: (bool, bool), part: (f32, f32), w: f32, done: usize, v: &mut [Piece]) {
        let line = Arc::new(LineOf { p: p.clone(), atoms: kept.atoms, edges: edges.clone(), ends, part, room: kept.room, w, done });
        for (k, z) in v.iter_mut().enumerate() {
            z.page = self.paged(How::Line(Some((line.clone(), k)), None));
        }
    }
    /// And the objects that are drawn with the first piece of a paragraph.
    pub(super) fn keep_beside(&mut self, p: &Arc<Paragraph>, start: f32, before: f32, w: f32, z: &mut Piece) {
        let b = Beside { p: p.clone(), start, before, w };
        match &mut z.page {
            Some(x) => if let How::Line(_, beside) = &mut x.how {
                *beside = Some(b);
            },
            None => z.page = self.paged(How::Line(None, Some(b))),
        }
    }
    pub(crate) fn keep_turned(&mut self, c: &Cell, room: f32, said: (bool, bool), across: f32, z: &mut Piece) {
        z.page = self.paged(How::Turned(Arc::new(c.clone()), room, said, across));
    }
    /// The table of a row that is drawn already, for `keep_row`, if some of it depends on the page.
    pub(super) fn table_to_keep(&self, t: &Table) -> Option<Arc<Table>> {
        (self.says_page && t.rows.len() <= MOST_ROWS).then(|| Arc::new(t.clone()))
    }
    pub(super) fn keep_row(&mut self, t: &Arc<Table>, row: usize, w: f32, z: &mut Piece) {
        z.page = self.paged(How::Row(t.clone(), row, w));
    }

    /// Whether it says the number of another page.
    pub(crate) fn is_of_another(&self, z: &Piece) -> bool {
        z.page.as_ref().is_some_and(|x| x.page != self.page_list.len()) || z.row.as_ref().is_some_and(|t| t.rows.iter().any(|r| r.pieces().any(|z| self.is_of_another(z))))
    }
    /// A piece that is placed on the page being filled, with what it says there. It is as tall as it was.
    pub(crate) fn on_this_page(&mut self, mut z: Piece) -> Piece {
        if !self.any_paged {
            return z;
        }
        if let Some(t) = &mut z.row {
            t.rows.iter_mut().for_each(|r| self.row_on_this_page(r));
        }
        let Some(x) = z.page.take() else { return z };
        if x.page == self.page_list.len() {
            z.page = Some(x);
            return z;
        }
        let outside = (self.over, self.grid, self.depth, self.hyphen_run, self.says_page);
        (self.over, self.grid, self.depth) = (x.over, x.grid, x.depth);
        let new = match &x.how {
            How::Line(line, beside) => {
                let mut new = line.as_ref().and_then(|(l, k)| self.line_again(l).into_iter().nth(*k)).map(|z| z.d).unwrap_or_default();
                if let Some(b) = beside {
                    let text = std::mem::take(&mut new);
                    let v = self.stack_floats(&b.p, b.start, b.before, b.w, &mut vec![]);
                    v.into_iter().for_each(|(d, x, y)| new.put(d, x, y));
                    new.put(text, 0., 0.);
                }
                Some(new)
            }
            How::Turned(c, room, said, across) => Some(self.turned_cell(c, *room, *said, *across).d),
            How::Row(t, i, w) => {
                let mut t = self.measure_table(t, *w);
                (*i < t.rows.len()).then(|| {
                    let (mut d, mut borders) = (DrawList::default(), vec![]);
                    Engine::paint_row(&mut t, *i, &mut d, &mut borders, &mut vec![], 0., false);
                    d.cmds.append(&mut borders);
                    d
                })
            }
        };
        (self.over, self.grid, self.depth, self.hyphen_run, self.says_page) = outside;
        z.d = new.unwrap_or(z.d);
        z.page = Some(Box::new(Paged { page: self.page_list.len(), ..*x }));
        z
    }
    pub(crate) fn row_on_this_page(&mut self, r: &mut crate::table::LaidRow) {
        for z in r.pieces_mut().filter(|z| z.page.is_some() || z.row.is_some()) {
            *z = self.on_this_page(std::mem::take(z));
        }
    }
    /// The same words, on a line of the same height: one that is now too long has narrower spaces.
    fn line_again(&mut self, l: &LineOf) -> Vec<Piece> {
        let mut at = l.atoms.clone();
        self.renew(&l.p, &mut at, 0);
        // A line that is not the first one begins after something.
        let i = !l.ends.0 as usize;
        if let Some(a) = at.first().filter(|_| i > 0).cloned() {
            at.insert(0, a);
        }
        self.whole_line = Some(l.ends.1);
        let (line, _) = self.line(&l.p, &mut at, i, l.room.0, l.room.1, l.w);
        self.whole_line = None;
        let (mut v, mut done) = (vec![], l.done);
        self.stack_line(&l.p, line, &l.edges, l.ends, l.part, l.w, &mut done, &mut v);
        v
    }
}
