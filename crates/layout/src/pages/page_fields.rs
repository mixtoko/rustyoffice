//! What says the number of its page, and is laid out before it is known which one that is: a paragraph
//! that goes on in the next page, the cells of a table, the notes that do not fit. When it gets to
//! another page, the lines that say it are written again, with the words they had.
use super::*;
use crate::table::Around;
use document::fields::LiveField;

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
    /// A row of a table inside a cell, and which one it is of those it is joined to.
    Row(Arc<Around>, Arc<Row>, usize),
    /// A table inside a cell with the text around, for this width, and its corner.
    Table(Arc<Table>, f32, (f32, f32)),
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
    fields: Arc<Fields>,
    atoms: Atoms,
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
/// A line whose text depends on its page, before it is drawn: which one, its atoms and its limits.
pub(super) struct Kept {
    pub line: usize,
    pub atoms: std::ops::Range<usize>,
    pub room: (f32, f32),
}
/// Atoms of a line: of all those of the paragraph, or a copy of its own.
#[derive(Clone, Debug)]
pub(super) struct Atoms(Arc<Vec<Atom>>, std::ops::Range<usize>);
impl Atoms {
    pub(super) fn of(v: Vec<Atom>) -> Self {
        let n = v.len();
        Self(Arc::new(v), 0..n)
    }
    /// Those of each line: all of them stay, not copied, if most of the lines are kept.
    pub(super) fn of_lines(all: Vec<Atom>, lines: &[Kept]) -> Vec<Self> {
        if lines.iter().map(|k| k.atoms.len()).sum::<usize>() * 2 < all.len() {
            return lines.iter().map(|k| Self::of(all[k.atoms.clone()].to_vec())).collect();
        }
        let all = Arc::new(all);
        lines.iter().map(|k| Self(all.clone(), k.atoms.clone())).collect()
    }
}

// Atoms gone through to write again what they say, and pieces of paragraphs to look for their fields.
#[cfg(test)]
thread_local! {
    pub(crate) static WRITTEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The number of a page is several words, not as many in each one.
    pub(crate) static IN_WORDS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
/// The fields of a paragraph that depend on the page: their places in the text, in order, and which of its
/// pieces they are. Looked for once, however many lines and pages it has.
#[derive(Debug)]
pub(super) struct Fields {
    v: Vec<(u32, usize)>,
    /// It has right-to-left text.
    levels: bool,
}
impl Fields {
    /// None in a paragraph that shows their codes, nor those with a guide over them.
    pub(super) fn of(p: &Paragraph, doc: &Document) -> Arc<Self> {
        #[cfg(test)]
        LOOKED.set(LOOKED.get() + p.chunks.len());
        let mut v = vec![];
        if doc.codes(p.id).is_empty() {
            let mut at = 0;
            for (k, r) in p.chunks.iter().enumerate() {
                if is_of_page(&r.content) && r.prop.ruby.is_none() {
                    v.push((at, k));
                }
                at += r.content.len() as u32;
            }
        }
        Arc::new(Self { levels: !v.is_empty() && crate::bidi_line::has_levels(p), v })
    }
    /// The piece of the paragraph an atom is of, if it is one of them.
    fn find(&self, p: &Paragraph, a: &Atom) -> Option<usize> {
        if !a.source.fixed || a.source.p != p.id {
            return None;
        }
        self.v.binary_search_by_key(&a.source.begin, |f| f.0).ok().map(|i| self.v[i].1)
    }
    /// Whether some of the atoms may show the page: of a field, or of an object with text.
    pub(super) fn in_atoms(&self, p: &Paragraph, at: &[Atom]) -> bool {
        at.iter().any(|a| matches!(&a.kind, Kind::Object(_)) || self.find(p, a).is_some())
    }
}
/// Two atoms of the same field.
fn together(a: &Atom, b: &Atom) -> bool {
    a.source.fixed && b.source.fixed && a.source.p == b.source.p && a.source.begin == b.source.begin
}
fn is_break(a: &Atom) -> bool {
    matches!(a.kind, Kind::LineBreak | Kind::PageBreak | Kind::ColumnBreak)
}
/// How much of a paragraph of the text says the page being filled. What comes after is written again when
/// a line gets near, so that each page only pays for its lines.
pub(super) struct Fresh {
    fields: Option<Arc<Fields>>,
    page: usize,
    /// The atoms before this one do; all of them if it is on the page where it was made.
    upto: usize,
    /// The first one of the page is of a field that began in the one before.
    begun: bool,
    /// How far a line from atom `from` may get: up to `until`, which are `wide`, in thousandths of a point.
    from: usize,
    until: usize,
    wide: i64,
    len: usize,
}
impl Fresh {
    pub(super) fn new(page: usize) -> Self {
        Self { fields: None, page, upto: usize::MAX, begun: false, from: 0, until: 0, wide: 0, len: 0 }
    }
    /// The next line is from atom `k`, in `w`: whether what it may get to is written again already.
    fn reaches(&mut self, at: &[Atom], k: usize, w: f32) -> bool {
        let wide = |a: &Atom| if matches!(a.kind, Kind::Space(_) | Kind::Tab | Kind::Hyphen(..)) { 0 } else { (a.width * 1000.) as i64 };
        // The words that a line cut are now more atoms.
        let more = at.len() - self.len;
        (self.len, self.upto, self.until) = (at.len(), self.upto + more, self.until + more);
        if k < self.from || k >= self.until {
            (self.from, self.until, self.wide) = (k, k, 0);
        }
        self.wide -= at[self.from..k].iter().map(wide).sum::<i64>();
        self.from = k;
        let most = (w.max(36.) * 2000.) as i64;
        while self.until < at.len() && self.wide <= most && (self.until == k || !is_break(&at[self.until - 1])) {
            self.wide += wide(&at[self.until]);
            self.until += 1;
        }
        self.until <= self.upto
    }
}
/// Takes the text there is in some blocks from what is `left`: whether there was enough.
fn spend(b: &[Block], left: &mut usize) -> bool {
    fn take(n: usize, left: &mut usize) -> bool {
        *left = left.saturating_sub(n);
        *left > 0
    }
    b.iter().all(|b| match b {
        Block::Paragraph(p) => p.chunks.iter().all(|r| take(if matches!(r.content, RunContent::Object(_)) { 256 } else { 4 + r.content.len() }, left)) && take(16, left),
        Block::Table(t) => t.rows.iter().all(|r| r.cells.iter().all(|c| take(16, left) && spend(&c.blocks, left))),
    })
}
/// Text that a row of a table inside a cell may have to be measured again: it is drawn whole, so that more
/// does not fit in a page.
const MOST_TEXT: usize = 64 << 10;
/// And rows it may be joined to.
const MOST_ROWS: usize = 50;
/// The rows of a table inside a cell that depend on the page, while they are drawn.
pub(super) struct Parts<'t> {
    table: &'t Table,
    w: f32,
    shown: Vec<&'t Row>,
    widths: Arc<[f32]>,
    /// The rows joined to the last one, and what is around each of them.
    last: Option<(std::ops::Range<usize>, Option<Arc<Around>>)>,
}
impl<'t> Parts<'t> {
    pub(super) fn new(table: &'t Table, w: f32) -> Self {
        Self { table, w, shown: vec![], widths: Arc::new([]), last: None }
    }
}

impl<'a> Engine<'a> {
    /// The number of the page that is being filled, for the text.
    pub(super) fn say_page(&mut self) {
        let Some((num, sec)) = self.page_list.last().map(|p| (p.num, p.sec)) else { return };
        self.page_num = number(num, &self.doc.shape(sec).page_num_format);
        self.page_value = (num, sec);
        #[cfg(test)]
        if IN_WORDS.get() {
            self.page_num = vec![num.to_string(); 1 + num as usize * 3 % 7].join(" ");
        }
    }
    /// Some atoms of a paragraph, with what those of its fields say on this page; not the field they begin
    /// with, if it is `begun`.
    fn say_again(&mut self, p: &Paragraph, fields: &Fields, at: &[Atom], begun: bool) -> Vec<Atom> {
        let mut v = Vec::with_capacity(at.len() + 1);
        let outer = self.bidi.take();
        let mut k = 0;
        while k < at.len() {
            #[cfg(test)]
            WRITTEN.set(WRITTEN.get() + 1);
            let Some(chunk) = fields.find(p, &at[k]) else {
                v.push(at[k].clone());
                k += 1;
                continue;
            };
            let n = at[k..].iter().take_while(|a| together(a, &at[k])).count();
            if k == 0 && begun {
                v.extend_from_slice(&at[..n]);
                k = n;
                continue;
            }
            let run = &p.chunks[chunk];
            let text = match &run.content {
                RunContent::Field(f) => match &f.kind {
                    LiveField::PageAt { after, format } => self.page_at(*after, *format),
                    _ => f.cached.clone(),
                },
                _ => self.page_num.clone(),
            };
            let (source, level, from) = (at[k].source, at[k].level, v.len());
            self.bidi = fields.levels.then(|| crate::bidi_line::ParaBidi::only(level));
            self.text(&text, &run.prop, source, &mut v);
            v[from..].iter_mut().for_each(|a| (a.source, a.level) = (source, level));
            k += n;
        }
        self.bidi = outer;
        v
    }
    /// Before the line from atom `k` of a paragraph, `i` being the first one of the page: what it may get to
    /// says the number of this page. It is written in the room of what was there or of what is already drawn,
    /// so as not to move all the rest: how far `i` and what follows it are now.
    pub(super) fn freshen(&mut self, p: &Paragraph, f: &mut Fresh, at: &mut Vec<Atom>, i: usize, k: usize, w: f32) -> isize {
        if f.page != self.page_list.len() {
            f.page = self.page_list.len();
            let before = i.checked_sub(1).map(|b| &at[b]);
            f.begun = before.zip(at.get(i)).is_some_and(|(a, b)| together(a, b));
            (f.upto, f.from, f.until, f.wide, f.len) = (i, k, k, 0, at.len());
        }
        if f.upto == usize::MAX || f.reaches(at, k, w) {
            return 0;
        }
        let fields = f.fields.get_or_insert_with(|| Fields::of(p, self.doc)).clone();
        // More each time, for those that have many lines in a page.
        let mut end = f.until.max(f.upto + (f.upto - i)).min(at.len());
        while end < at.len() && together(&at[end - 1], &at[end]) {
            end += 1;
        }
        let new = self.say_again(p, &fields, &at[f.upto..end], f.begun && f.upto == i);
        let (was, is) = (end - f.upto, new.len());
        let mut moved = 0;
        let mut i = i;
        if is != was && i == 0 {
            // It is still the first line: this happens once.
            at.splice(f.upto..end, new.iter().cloned());
            end = f.upto + is;
        } else if is < was {
            // What is left goes before the first one.
            at[i..end - is].rotate_right(was - is);
            moved = (was - is) as isize;
        } else if is > was {
            let more = is - was;
            if i <= more {
                let room = more + at.len() / 8;
                let blank = at[0].clone();
                at.splice(0..0, std::iter::repeat_n(blank, room));
                (i, f.upto, end, moved) = (i + room, f.upto + room, end + room, room as isize);
            }
            at[i - more..f.upto].rotate_left(more);
            moved -= more as isize;
        }
        for (a, new) in at[end - is..end].iter_mut().zip(new) {
            *a = new;
        }
        (f.upto, f.len) = (end, at.len());
        let k = k.saturating_add_signed(moved);
        (f.from, f.until, f.wide) = (k, k, 0);
        if self.hyphen_run.0 == p as *const Paragraph as usize {
            self.hyphen_run.1 = self.hyphen_run.1.saturating_add_signed(moved);
        }
        moved
    }

    fn paged(&mut self, how: How) -> Option<Box<Paged>> {
        self.any_paged = true;
        Some(Box::new(Paged { page: self.page_list.len(), how, over: self.over, grid: self.grid, depth: self.depth }))
    }
    /// Remembers how to lay out again the pieces `v` of a line.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn keep_line(&mut self, p: &(Arc<Paragraph>, Arc<Fields>), (atoms, room): (Atoms, (f32, f32)), edges: &Edges, ends: (bool, bool), part: (f32, f32), w: f32, done: usize, v: &mut [Piece]) {
        let line = Arc::new(LineOf { p: p.0.clone(), fields: p.1.clone(), atoms, edges: edges.clone(), ends, part, room, w, done });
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
    pub(super) fn keep_around(&mut self, t: &Table, w: f32, at: (f32, f32), z: &mut Piece) {
        let mut left = MOST_TEXT;
        if t.rows.iter().all(|r| r.cells.iter().all(|c| spend(&c.blocks, &mut left))) {
            z.page = self.paged(How::Table(Arc::new(t.clone()), w, at));
        }
    }
    /// Before row `i` of a table inside a cell is drawn: how to do it again on another page.
    pub(super) fn part_of(&mut self, parts: &mut Parts, laid: &crate::table::LaidTable, i: usize) -> Option<Box<Paged>> {
        if !self.any_paged || !laid.rows[i].pieces().any(|z| z.page.is_some() || z.row.is_some()) {
            return None;
        }
        if parts.shown.is_empty() {
            parts.shown = parts.table.rows.iter().filter(|r| self.doc.show_changes || !r.deleted).collect();
            parts.widths = parts.table.column_widths(parts.w).into();
        }
        let mut left = MOST_TEXT;
        if !parts.shown[i].cells.iter().all(|c| spend(&c.blocks, &mut left)) {
            return None;
        }
        if !parts.last.as_ref().is_some_and(|l| l.0.contains(&i)) {
            let joined = crate::table::joined(&parts.shown, i);
            let around = (joined.len() <= MOST_ROWS).then(|| Arc::new(Around::new(&parts.shown, joined.clone(), laid, parts.widths.clone())));
            parts.last = Some((joined, around));
        }
        let (joined, around) = parts.last.as_ref()?;
        let how = How::Row(around.clone()?, Arc::new(parts.shown[i].clone()), i - joined.start);
        self.paged(how)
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
            How::Table(t, w, (x, y)) => {
                let mut t = self.measure_table(t, *w);
                t.x = 0.;
                let mut d = DrawList::default();
                d.put(Engine::whole_table(&mut t).0, *x, *y);
                Some(d)
            }
            How::Row(around, row, i) => {
                let (mut t, i) = around.measure(self, row, *i);
                let (mut d, mut borders) = (DrawList::default(), vec![]);
                Engine::paint_row(&mut t, i, &mut d, &mut borders, &mut vec![], 0., false);
                d.cmds.append(&mut borders);
                Some(d)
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
        let mut at = self.say_again(&l.p, &l.fields, &l.atoms.0[l.atoms.1.clone()], false);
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
