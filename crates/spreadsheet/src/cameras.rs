//! Live pictures of cells, as those of the camera of Excel: a picture that has a reference, and shows those cells as
//! they are now. Its file has a picture too, for who does not know it.
//!
//! Excel writes one twice: in the drawing, with `a14:cameraTool` and in a pair that is empty for the other programs,
//! and in the VML drawing, which is all there was until 2007. When something is going to change, only the first one
//! stays, and out of its pair: so it is said once, and anybody sees its picture.
use crate::edit::{err, Editor, R};
use crate::objects::bbox;
use crate::objects_many::{put_anchor, Hold, DML};
use crate::structure::{fix, Op};
use crate::{names, Anchor, Axis, Content, Object, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::form_controls::well_formed;
use ooxml::parts::{add_part, add_parts, add_relationship, edit};
use ooxml::tree::{escape, Child, Elem, Tree};
use ooxml::xml::Node;
use ooxml::Package;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

const A14: &str = "http://schemas.microsoft.com/office/drawing/2010/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EXTENSION: &str = "{84589F7E-364E-4C9E-8A38-B11213B215E9}";
/// Letters of a reference.
const MAX_SOURCE: usize = 1000;
/// Those that are read of a VML drawing.
const MAX_OLD: usize = 500;
/// Pixels of a side of what is shown: more is not drawn, and the picture of the file is seen.
pub const MAX_SIDE: f64 = 12_000.;
/// Cells looked at to know if they are the same.
const MAX_LOOKED: usize = 100_000;
/// Cells that can be looked at for the cost of drawing one.
const LOOK: usize = 16;
/// Columns on the left whose text may come into the range.
const SPILL: u32 = 60;
/// Bytes of the pictures kept for the next save.
const MAX_MADE: usize = 32 << 20;
/// What a camera costs besides its cells, in cells.
const EACH: usize = 1000;
/// The most that one may cost: more is not drawn, and the picture of the file is seen.
const MOST_EACH: usize = 250_000;
/// What is painted in a save, with all of them, in cells: past it, those left keep the picture they had.
const MOST_SAVED: usize = if cfg!(test) { 60_000 } else { 1_500_000 };
/// One transparent pixel, until somebody paints it.
const EMPTY: &[u8] = b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x01\x00\x00\x00\x01\x08\x06\x00\x00\x00\x1f\x15\xc4\x89\x00\x00\x00\x0bIDATx\xdac`\x00\x02\x00\x00\x05\x00\x01\xe9\xfa\xdc\xd8\x00\x00\x00\x00IEND\xaeB`\x82";

const TOO_MANY: &str = "Son demasiadas celdas para una imagen";
/// What is said when they are saved in a format without them.
pub const STILL: &str = "las imágenes vinculadas a celdas se guardan como imágenes, que ya no cambian con ellas";

/// Said when some of them were too much to be painted again.
pub const BEHIND: &str = "quien no conozca las imágenes vinculadas a celdas verá algunas como estaban antes";

/// Draws some cells of a sheet of a workbook, as a PNG. It takes what it costs besides those cells from the last
/// number, in cells, and gives nothing if there is not enough.
pub type Painting<'a> = Box<dyn FnMut(usize, Range, &mut usize) -> Option<Vec<u8>> + 'a>;
/// Who draws, with what is good for many of the same workbook.
pub type Painter = for<'a> fn(&'a Workbook) -> Painting<'a>;
static PAINTER: OnceLock<Painter> = OnceLock::new();
/// Without anybody, the pictures of the file stay as they were.
pub fn paint_with(f: Painter) {
    let _ = PAINTER.set(f);
}
/// The pictures already made, by what they are of: for the next save too, also in another thread.
#[derive(Default)]
pub(crate) struct Kept {
    made: Vec<(u64, Arc<Vec<u8>>)>,
    /// In the last save some were left as they were.
    behind: bool,
}
pub(crate) type Made = Arc<Mutex<Kept>>;
/// The pictures of a workbook that are made at once.
struct Making<'a> {
    l: &'a Workbook,
    painting: Option<Painting<'a>>,
    /// What can still be done, in cells.
    left: usize,
    /// There was not enough for some.
    behind: bool,
    kept: Made,
}
impl<'a> Making<'a> {
    fn new(l: &'a Workbook, kept: &Made) -> Self {
        Making { l, painting: None, left: MOST_SAVED, behind: false, kept: kept.clone() }
    }
    /// The picture of some cells, or the one that was made of them when they looked the same.
    fn picture(&mut self, i: usize, r: Range) -> Option<Arc<Vec<u8>>> {
        self.l.size_seen(i, r)?;
        let kept = self.kept.clone();
        let look = self.l.look_of_cells(i, r, &mut self.left);
        if let Some(b) = look.and_then(|k| kept.lock().ok()?.made.iter().find(|x| x.0 == k).map(|x| x.1.clone())) {
            return Some(b);
        }
        let painter = PAINTER.get()?;
        let Some(b) = self.l.pay_for_cells(i, r, &mut self.left).then(|| self.painting.get_or_insert_with(|| painter(self.l))(i, r, &mut self.left)).flatten() else {
            self.behind = true;
            return None;
        };
        let b = Arc::new(b);
        if let Some((k, mut v)) = look.zip(kept.lock().ok()) {
            v.made.push((k, b.clone()));
            let mut all: usize = v.made.iter().map(|x| x.1.len()).sum();
            let first = v.made.iter().take_while(|x| {
                let more = all > MAX_MADE;
                all -= x.1.len();
                more
            });
            let n = first.count();
            v.made.drain(..n);
        }
        Some(b)
    }
}

/// What a picture shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// The cells, as a formula of its sheet says them, or a name.
    pub source: String,
}

// ---------- Reading ----------

/// What there is of one in `xdr:pic`.
pub(crate) fn of(pic: &Node) -> Option<Arc<Camera>> {
    let t = pic.path(&["nvPicPr", "cNvPicPr", "extLst"])?.children.iter().find_map(|e| e.child("cameraTool"))?;
    let source = clean(t.attr("cellRange")?)?;
    Some(Arc::new(Camera { source }))
}
fn clean(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('=').trim();
    (!s.is_empty() && s.len() <= MAX_SOURCE).then(|| s.to_string())
}
/// The anchor of one that is written for who knows it.
pub(crate) fn unpaired(a: &Node) -> Option<&Node> {
    let choice = a.child("Choice").filter(|c| a.is("AlternateContent") && c.attr("Requires") == Some("a14"))?;
    match choice.children.as_slice() {
        [x] if x.name.ends_with("Anchor") && x.find("cameraTool").is_some() => Some(x),
        _ => None,
    }
}
/// Whether some of it goes out of its pair before it changes, or it says the number of a VML shape.
pub(crate) fn is_old(a: &Node) -> bool {
    unpaired(a).is_some() || a.find("cameraTool").is_some_and(|t| t.attr("spid").is_some_and(|s| s != "0"))
}
/// One that is only in the VML drawing.
struct Loose {
    id: String,
    source: String,
    picture: Option<String>,
    anchor: [u32; 8],
    hold: Hold,
    /// It has a background, and a border.
    painted: (bool, bool),
}
fn has(b: &[u8], k: &[u8]) -> bool {
    memchr::memmem::find(b, k).is_some()
}
/// Those of a VML drawing that the drawing of the sheet does not say.
fn loose(b: Vec<u8>, known: &HashSet<String>) -> Vec<Loose> {
    if !has(&b, b"FmlaPict") {
        return vec![];
    }
    let Ok(n) = Node::read(&well_formed(b)) else { return vec![] };
    let one = |e: &Node| {
        let d = e.child("ClientData").filter(|d| d.attr("ObjectType") == Some("Pict"))?;
        let id = e.attr("id").filter(|i| !known.contains(*i))?;
        let on = |k: &str| d.child(k).is_some_and(|x| !matches!(x.text.trim(), "False" | "false" | "f" | "0"));
        // An object that is a document has the cells of its icon there, and is not a camera.
        if !on("Camera") {
            return None;
        }
        let v: Vec<u32> = d.child("Anchor")?.text.split(',').filter_map(|x| x.trim().parse::<i64>().ok()).map(|x| x.clamp(0, 1 << 20) as u32).collect();
        Some(Loose {
            id: id.into(),
            source: clean(&d.child("FmlaPict")?.text)?,
            picture: e.child("imagedata").and_then(|i| i.attr("relid")).map(String::from),
            anchor: v.try_into().ok()?,
            painted: (matches!(e.attr("filled"), Some("t" | "true")), matches!(e.attr("stroked"), Some("t" | "true"))),
            hold: if on("MoveWithCells") { Hold::Nothing } else if on("SizeWithCells") { Hold::Moves } else { Hold::Cells },
        })
    };
    n.all_items("shape").filter_map(one).take(MAX_OLD).collect()
}
/// White behind and a thin black line around, as the camera of Excel makes them.
fn frame(fill: bool, border: bool) -> Option<Arc<crate::shapes::Shape>> {
    (fill || border).then(|| crate::shapes::Shape { fill: fill.then_some(0xFFFFFF), border: border.then_some(0), width: 1., ..crate::shapes::Shape::new("rect") }.into())
}
fn frame_xml(fill: bool, border: bool) -> String {
    let paint = |c: &str| format!("<a:solidFill><a:srgbClr val=\"{c}\"/></a:solidFill>");
    format!("{}{}", if fill { paint("FFFFFF") } else { String::new() }, if border { format!("<a:ln w=\"9525\">{}</a:ln>", paint("000000")) } else { String::new() })
}
impl Loose {
    fn place(&self, h: &Sheet) -> Anchor {
        let p = |k: usize| crate::Point { col: self.anchor[k].min(MAX_COLS - 1), dx: self.anchor[k + 1].into(), row: self.anchor[k + 2].min(MAX_ROWS - 1), dy: self.anchor[k + 3].into() };
        let [x, y, w, t] = bbox(h, &Anchor::TwoCell(p(0), p(4)));
        Anchor::like(self.hold, h, [x, y, w.max(1.), t.max(1.)])
    }
}
/// Adds those that only the VML drawing has. `drawn` is what the drawing of the sheet has, and `cache` gives a part.
pub(crate) fn read_old(p: &mut Package, vml: &str, drawn: Option<&str>, data: &mut dyn FnMut(&mut Package, &str) -> Option<Arc<Vec<u8>>>, h: &mut Sheet) {
    let Ok(b) = p.part(vml) else { return };
    if !has(&b, b"FmlaPict") {
        return;
    }
    let drawing = drawn.and_then(|d| p.xml(d).ok());
    let mut known = HashSet::new();
    if let Some(n) = &drawing {
        n.walk(&mut |t| if t.is("cameraTool") {
            known.extend(t.attr("spid").map(String::from));
        });
    }
    let count = drawing.map_or(0, |n| n.children.len());
    let v = loose(b, &known);
    if v.is_empty() || count + v.len() > 5000 {
        return;
    }
    let rels = p.relationships(vml);
    for (k, c) in v.into_iter().enumerate() {
        let part = c.picture.as_ref().and_then(|i| rels.get(i)).filter(|r| !r.external).map(|r| r.target.clone());
        let picture = crate::Picture { camera: Some(Arc::new(Camera { source: c.source.clone() })), frame: frame(c.painted.0, c.painted.1), ..crate::Picture::new(part.and_then(|t| data(p, &t)).unwrap_or_default()) };
        h.objects.push(Object { anchor: c.place(h), content: Content::Image(picture), n: count + k, art: false, hidden: false });
    }
    h.old_cameras = true;
}

// ---------- What it shows ----------

impl Workbook {
    /// The cells that a camera of sheet `i` shows. A name may give them with a formula.
    pub fn seen_by(&self, i: usize, c: &Camera) -> Option<(usize, Range)> {
        let h = self.sheets.get(i)?;
        let (j, r) = names::range_of(self, &c.source, i).or_else(|| {
            let e = crate::parse::parse(&c.source)?;
            match crate::eval::Ctx::new(self, h, (0, 0), (0, 0)).listed(&e)? {
                crate::eval::Listed::Cells(h, r) => Some((self.sheets.iter().position(|x| std::ptr::eq(&**x, h))?, r)),
                _ => None,
            }
        })?;
        // Whole columns or rows go as far as there is something.
        let h = self.sheets.get(j).filter(|h| h.loaded)?;
        let end = |last: u32, max: u32, used: u32, from: u32| if last + 1 >= max { used.max(1) - 1 } else { last }.max(from);
        Some((j, Range { f1: end(r.f1, MAX_ROWS, h.used.0, r.f0), c1: end(r.c1, MAX_COLS, h.used.1, r.c0), ..r }))
    }
    /// Pixels of the sheet that some cells take, if they are not too many to be shown.
    pub fn size_seen(&self, i: usize, r: Range) -> Option<(f64, f64)> {
        let h = self.sheets.get(i)?;
        let (w, t) = (h.width.pos(r.c1 + 1) - h.width.pos(r.c0), h.height.pos(r.f1 + 1) - h.height.pos(r.f0));
        (w > 0. && t > 0. && w <= MAX_SIDE && t <= MAX_SIDE).then_some((w, t))
    }
    /// Takes from `left` what drawing some cells costs. If there is not enough, or it is too much for
    /// one, `false`: only that it was looked at.
    pub fn pay_for_cells(&self, i: usize, r: Range, left: &mut usize) -> bool {
        let Some(h) = self.sheets.get(i) else { return false };
        // Where there is nothing the lines and the backgrounds are looked at all the same.
        let grid = shown(&h.height, r.f0, r.f1).saturating_mul(shown(&h.width, r.c0, r.c1)) / 4;
        let n = grid.saturating_add(EACH + self.sheets.len() / 8);
        let most = MOST_EACH.min(*left);
        let n = n + if n > most { 0 } else { h.in_range(r).take(most).count() };
        let enough = n <= most;
        *left = left.saturating_sub(if enough { n } else { EACH });
        enough
    }
    /// Whether some sheet has one.
    pub fn has_cameras(&self) -> bool {
        self.sheets.iter().any(|h| h.has_cameras())
    }
    /// A number that changes when those cells look different. `None` if there is something in them whose look also
    /// depends on others, and it cannot be told. What it costs to know goes out of `left`, in cells drawn.
    pub fn look_of_cells(&self, i: usize, r: Range, left: &mut usize) -> Option<u64> {
        let h = self.sheets.get(i)?;
        let rows = (h.rows.partition_point(|x| x.num < r.f0), h.rows.partition_point(|x| x.num <= r.f1));
        let many = h.conditional.len() + h.pivots.len() + h.tables.len() + h.sparklines.len() + h.objects.len() + h.controls.len() + h.merged.len() + rows.1.saturating_sub(rows.0) + 100;
        *left = left.checked_sub(many / LOOK)?;
        let near = |x: &Range| x.f0 <= r.f1 && x.f1 >= r.f0 && x.c0 <= r.c1 && x.c1 >= r.c0;
        let cell = |f: u32, c: u32| near(&Range::single(f, c));
        if h.show_formulas || h.conditional.iter().any(|c| c.ranges.iter().any(near)) || h.pivots.iter().any(near) || h.tables.iter().any(|t| near(&t.range)) || h.sparklines.iter().any(|s| cell(s.cell.0, s.cell.1)) {
            return None;
        }
        // The rows and columns before the range move what is over it.
        let (x0, y0, x1, y1) = (h.width.pos(r.c0), h.height.pos(r.f0), h.width.pos(r.c1 + 1), h.height.pos(r.f1 + 1));
        let over = |[x, y, w, t]: [f64; 4]| {
            // Turned, it may take as much as its diagonal.
            let more = w.max(t);
            x - more < x1 && x + w + more > x0 && y - more < y1 && y + t + more > y0
        };
        if h.objects.iter().any(|o| over(bbox(h, &o.anchor))) || h.controls.iter().any(|c| over(crate::controls::place(h, c))) {
            return None;
        }
        let mut s = DefaultHasher::new();
        (r.f0, r.c0, r.f1, r.c1, h.gridlines, h.zeros, h.rtl, self.f1904, self.measured).hash(&mut s);
        for (e, a, b) in [(&h.width, r.c0.saturating_sub(SPILL), r.c1), (&h.height, r.f0, r.f1)] {
            e.default.to_bits().hash(&mut s);
            runs(e, a, b).for_each(|(a, b, t)| (a, b, t.to_bits()).hash(&mut s));
        }
        for m in h.merged.iter().filter(|m| near(m)) {
            (m.f0, m.c0, m.f1, m.c1).hash(&mut s);
        }
        let mut styles: HashMap<u16, u64> = HashMap::new();
        let mut look = |k: u16| {
            *styles.entry(k).or_insert_with(|| {
                let (all, mut s) = (&self.styles, DefaultHasher::new());
                let e = all.style(k);
                format!("{e:?}{:?}{:?}{:?}", all.font(e), all.border(e), all.format(k)).hash(&mut s);
                s.finish()
            })
        };
        look(0).hash(&mut s);
        for (a, b, k) in h.col_styles.iter().filter(|x| x.0 <= r.c1 && x.1 >= r.c0) {
            (a, b, look(*k)).hash(&mut s);
        }
        for row in &h.rows[rows.0..rows.1.max(rows.0)] {
            (row.num, row.style().map(&mut look)).hash(&mut s);
        }
        let mut n = 0;
        // A long text on the right of the range comes into it too, if it is aligned so.
        for (f, c) in h.in_range(Range { c0: r.c0.saturating_sub(SPILL), c1: (r.c1 + SPILL).min(MAX_COLS - 1), ..r }) {
            n += 1;
            if n > MAX_LOOKED || *left == 0 {
                return None;
            }
            *left -= (n % LOOK == 0) as usize;
            (f, c.col, look(c.style), c.kind as u8).hash(&mut s);
            match c.kind {
                crate::Kind::Num | crate::Kind::Bool => c.datum.hash(&mut s),
                crate::Kind::Blank => {}
                _ => self.raw(h, c).hash(&mut s),
            }
            if let Some(v) = self.rich_runs(c) {
                format!("{v:?}").hash(&mut s);
            }
        }
        Some(s.finish())
    }
}
/// The sizes of its own that an axis has from `a` to `b`, both included.
fn runs(e: &Axis, a: u32, b: u32) -> impl Iterator<Item = (u32, u32, f32)> + '_ {
    let first = e.runs.partition_point(|t| t.1 <= a);
    e.runs[first..].iter().take_while(move |t| t.0 <= b).map(move |t| (t.0.max(a), t.1.min(b + 1), t.2))
}
/// How many rows or columns are not hidden from `a` to `b`, both included.
fn shown(e: &Axis, a: u32, b: u32) -> usize {
    let (own, seen) = runs(e, a, b).fold((0, 0), |n, t| (n.0 + t.1 - t.0, n.1 + if t.2 > 0. { t.1 - t.0 } else { 0 }));
    (seen + if e.default > 0. { (b + 1).saturating_sub(a + own) } else { 0 }) as usize
}
/// The pictures of an object, also those of a group.
fn each<'a>(c: &'a Content, f: &mut dyn FnMut(&'a crate::Picture)) {
    match c {
        Content::Image(p) => f(p),
        Content::Group(g) => g.members.iter().for_each(|m| each(&m.1, f)),
        _ => {}
    }
}
/// Changes what the cameras in some content say.
fn say(c: &mut Content, f: &dyn Fn(&str) -> Option<String>) {
    match c {
        Content::Image(p) => {
            if let Some(source) = p.camera.as_ref().and_then(|c| f(&c.source)) {
                p.camera = Some(Arc::new(Camera { source }));
            }
        }
        Content::Group(g) => Arc::make_mut(g).members.iter_mut().for_each(|m| say(&mut m.1, f)),
        _ => {}
    }
}
/// The same source with another name in the place of one. `None` if it does not have it.
fn with_name(source: &str, old: &str, new: &str) -> Option<String> {
    use crate::functions::Token;
    let v = crate::functions::tokens(source);
    let old = old.to_lowercase();
    // Not the name of a function, a sheet or a table, nor one of another sheet.
    let is = |k: usize| matches!(&v[k], Token::Ident(t) if t.to_lowercase() == old) && !matches!(v.get(k + 1), Some(Token::Op("(" | "!" | "["))) && !(k > 0 && v[k - 1] == Token::Op("!"));
    (0..v.len()).any(is).then(|| (0..v.len()).map(|k| if is(k) { new } else { v[k].text() }).collect())
}
/// The sheets with cameras that say a name of the workbook, `was` with its scope.
pub(crate) fn by_name(l: &Workbook, was: (&str, Option<usize>)) -> Vec<usize> {
    let own = |j: usize| l.name(was.0, j).is_some_and(|n| n.sheet == was.1);
    (0..l.sheets.len()).filter(|j| l.sheets[*j].cameras().any(|c| with_name(&c.source, was.0, was.0).is_some()) && own(*j)).collect()
}
impl Sheet {
    pub fn has_cameras(&self) -> bool {
        self.cameras().next().is_some()
    }
    fn cameras(&self) -> impl Iterator<Item = &Arc<Camera>> {
        self.objects.iter().filter(|o| matches!(o.content, Content::Image(_) | Content::Group(_))).flat_map(|o| {
            let mut v = vec![];
            each(&o.content, &mut |p| v.extend(&p.camera));
            v
        })
    }
}

// ---------- The file ----------

/// The part of one in the `cNvPicPr` of its picture.
fn extension(source: &str) -> String {
    format!("<a:extLst xmlns:a=\"{DML}/main\"><a:ext uri=\"{EXTENSION}\"><a14:cameraTool xmlns:a14=\"{A14}\" cellRange=\"{}\"/></a:ext></a:extLst>", escape(source))
}
/// Out of its pair, with what the pair declared.
fn alone(pair: &Elem) -> Option<Elem> {
    let choice = pair.child("Choice").filter(|c| pair.is("AlternateContent") && c.attr("Requires").as_deref() == Some("a14"))?;
    let mut all = choice.elems();
    let a = all.next().filter(|a| a.local().ends_with("Anchor") && holds(a))?;
    if all.next().is_some() {
        return None;
    }
    let mut a = a.clone();
    for (k, v) in pair.list().into_iter().chain(choice.list()).filter(|(k, _)| k.starts_with("xmlns:")) {
        if a.attr(k).is_none() {
            a.set_attr(k, &ooxml::xml::unescape(v.as_bytes()));
        }
    }
    a.id = pair.id;
    Some(a)
}
fn holds(e: &Elem) -> bool {
    e.is("cameraTool") || e.elems().any(holds)
}
/// The pictures with a camera, in the order of the file.
fn pictures(e: &mut Elem, f: &mut dyn FnMut(&mut Elem)) {
    e.walk_mut(&mut |x| if x.is("pic") && x.child("nvPicPr").is_some_and(holds) {
        f(x);
    });
}
fn source_of(pic: &Elem) -> Option<String> {
    fn find(e: &Elem) -> Option<String> {
        if e.is("cameraTool") { clean(&e.attr("cellRange")?) } else { e.elems().find_map(find) }
    }
    pic.child("nvPicPr").and_then(find)
}
/// Takes away what makes a picture a camera.
pub(crate) fn put_out(e: &mut Elem) {
    e.walk_mut(&mut |x| {
        if x.is("extLst") {
            x.children.retain(|c| !matches!(c, Child::E(x) if x.is("ext") && x.child("cameraTool").is_some()));
        }
    });
    e.walk_mut(&mut |x| if x.is("cNvPicPr") && x.child("extLst").is_some_and(|l| l.elems().next().is_none()) {
        x.remove("extLst");
    });
}
/// Changes what the cameras in something say. `None` leaves it as a picture.
pub(crate) fn rewrite(e: &mut Elem, f: &dyn Fn(&str) -> Option<String>) {
    let mut out = false;
    e.walk_mut(&mut |t| if t.is("cameraTool") {
        match t.attr("cellRange").and_then(|s| f(&s)) {
            Some(s) => t.set_attr("cellRange", &s),
            None => out = true,
        }
    });
    if out {
        // Those that go are few: it is seen again which ones.
        e.walk_mut(&mut |x| if x.is("pic") && source_of(x).is_some_and(|s| f(&s).is_none()) {
            put_out(x);
        });
    }
}

/// The same file with the pictures of the cameras, and nothing that says that they are. `None` if it has none.
pub(crate) fn as_pictures(q: &mut Package) -> R<Option<Vec<u8>>> {
    let parts: Vec<String> = q.names().filter(|n| n.starts_with("xl/drawings/") && (n.ends_with(".xml") || n.ends_with(".vml"))).map(String::from).collect();
    if !parts.iter().any(|p| q.part(p).is_ok_and(|b| has(&b, b"cameraTool") || has(&b, b"FmlaPict"))) {
        return Ok(None);
    }
    let mut l = Workbook::from_package(q, &mut |_| {}).map_err(err)?;
    if !l.has_cameras() {
        return Ok(None);
    }
    let mut e = Editor::from_package(Package::from_bytes(q.write().map_err(err)?).map_err(err)?).map_err(err)?;
    e.settle_cameras(&mut l);
    for (_, d) in e.drawings_with_cameras() {
        edit(&mut e.package, &d, |t| {
            put_out(&mut t.root);
            Ok(())
        })
        .map_err(err)?;
    }
    // If something of it could not be changed, it goes as it is.
    let mut again = Package::from_bytes(e.package.write().map_err(err)?).map_err(err)?;
    let left = Workbook::from_package(&mut again, &mut |_| {}).map_err(err)?.has_cameras();
    if left { Ok(None) } else { again.write().map(Some).map_err(err) }
}

impl Editor {
    /// Leaves the cameras as they are written here: once, and with nothing in the VML drawing. The places of the
    /// objects are the same.
    pub fn settle_cameras(&mut self, l: &mut Workbook) {
        for i in 0..l.sheets.len() {
            if !l.sheets[i].old_cameras {
                continue;
            }
            let before = self.package.changes.clone();
            if self.settle(l, i).is_err() {
                self.package.changes = before;
            }
            // Once is enough, also if it could not be.
            Arc::make_mut(&mut l.sheets[i]).old_cameras = false;
        }
    }
    fn settle(&mut self, l: &Workbook, i: usize) -> R<()> {
        self.package.refresh();
        let mut gone: HashSet<String> = HashSet::new();
        if let Some(d) = self.drawing(i) {
            edit(&mut self.package, &d, |t| {
                for a in t.root.elems_mut() {
                    if let Some(x) = alone(a) {
                        *a = x;
                    }
                    a.walk_mut(&mut |e| if e.is("cameraTool") {
                        gone.extend(e.attr("spid"));
                        e.remove_attr("spid");
                    });
                }
                Ok(())
            })
            .map_err(err)?;
        }
        let Some(vml) = self.control_drawing(l, i) else { return Ok(()) };
        let b = self.package.part(&vml).map_err(err)?;
        let v = loose(b.clone(), &gone);
        if !v.is_empty() {
            let d = self.drawing_part(i)?;
            let rels = self.package.relationships(&vml);
            let mut ids = vec![];
            for c in &v {
                let part = c.picture.as_ref().and_then(|k| rels.get(k)).filter(|r| !r.external && self.package.exists(&r.target)).map(|r| r.target.clone());
                ids.push(match part {
                    Some(p) => add_relationship(&mut self.package, &d, &p, "image").map_err(err)?,
                    None => self.still(&d, EMPTY.to_vec())?,
                });
            }
            let h = &l.sheets[i];
            edit(&mut self.package, &d, |t| {
                let mut id = 1;
                t.root.walk(&mut |e| if e.is("cNvPr") { id = id.max(e.attr("id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0).saturating_add(1)) });
                for (c, rel) in v.iter().zip(&ids) {
                    let called = ooxml::word("Imagen");
                    let mut e = t.from_text(&format!(
                        "<xdr:twoCellAnchor xmlns:xdr=\"{DML}/spreadsheetDrawing\" xmlns:a=\"{DML}/main\" xmlns:r=\"{REL}\"><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"{id}\" name=\"{called} {id}\"/><xdr:cNvPicPr><a:picLocks noChangeAspect=\"1\"/>{}</xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{}</xdr:spPr></xdr:pic><xdr:clientData/></xdr:twoCellAnchor>",
                        extension(&c.source),
                        frame_xml(c.painted.0, c.painted.1)
                    ));
                    put_anchor(t, &mut e, &c.place(h), h, None);
                    t.root.children.push(Child::E(e));
                    id = id.saturating_add(1);
                }
                Ok(())
            })
            .map_err(err)?;
            gone.extend(v.into_iter().map(|c| c.id));
        }
        if !gone.is_empty() {
            let mut t = Tree::read(&well_formed(b)).map_err(err)?;
            let count = |t: &Tree| t.root.elems().count();
            let was = count(&t);
            t.root.children.retain(|c| !matches!(c, Child::E(e) if e.is("shape") && e.attr("id").is_some_and(|i| gone.contains(&i))));
            if count(&t) != was {
                self.package.set(&vml, t.write());
            }
        }
        Ok(())
    }
    /// Puts a picture in the file for a drawing.
    fn still(&mut self, drawing: &str, b: Vec<u8>) -> R<String> {
        self.package.refresh();
        let q = &mut self.package;
        let part = (1..).map(|k| format!("xl/media/image{k}.png")).find(|p| !q.exists(p)).unwrap_or_default();
        add_part(q, drawing, &part, b, "image", "image/png").map_err(err)
    }
    /// The cameras of all the sheets after a change in sheet `i`, called `name`.
    pub(crate) fn carry_cameras(&mut self, i: usize, name: &str, op: &Op) -> R<()> {
        if !self.cameras {
            return Ok(());
        }
        for (j, d) in self.drawings_with_cameras() {
            if j == i && matches!(op, Op::Remove { .. }) {
                continue;
            }
            let mut t = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
            let (mut changed, mut lost) = (false, vec![]);
            for (n, a) in t.root.elems_mut().enumerate() {
                let mut m = 0;
                pictures(a, &mut |p| {
                    m += 1;
                    let Some(old) = source_of(p) else { return };
                    let Some(new) = fix(&old, j == i, name, op) else { return };
                    if new.contains("#REF!") && !old.contains("#REF!") {
                        lost.push(((n, m), old));
                    }
                    p.walk_mut(&mut |e| if e.is("cameraTool") {
                        e.set_attr("cellRange", &new);
                    });
                    changed = true;
                });
            }
            if changed {
                self.package.set(&d, t.write());
            }
            if !lost.is_empty() {
                self.lost_cameras.push((self.parts[j].clone(), lost));
            }
        }
        Ok(())
    }
    /// Whether some camera looks at what is going to change.
    pub(crate) fn cameras_use(l: &Workbook, i: usize, op: &Op) -> bool {
        let name = &l.sheets[i].name;
        l.sheets.iter().enumerate().any(|(j, h)| h.cameras().any(|c| fix(&c.source, j == i, name, op).is_some()))
    }
    /// The cameras of those sheets that said the name `was` say the one it has now, where it is the one they would find.
    pub(crate) fn name_in_cameras(&mut self, l: &mut Workbook, sheets: &[usize], was: &str, now: &crate::Name) -> R<()> {
        let f = |s: &str| with_name(s, was, &now.name);
        for (j, d) in self.drawings_with_cameras() {
            if !sheets.contains(&j) || l.name(&now.name, j).is_none_or(|n| n.sheet != now.sheet) {
                continue;
            }
            edit(&mut self.package, &d, |t| {
                rewrite(&mut t.root, &|s| Some(f(s).unwrap_or_else(|| s.to_string())));
                Ok(())
            })
            .map_err(err)?;
            for o in &mut Arc::make_mut(&mut l.sheets[j]).objects {
                say(&mut o.content, &f);
            }
        }
        Ok(())
    }
    fn drawings_with_cameras(&mut self) -> Vec<(usize, String)> {
        let mut seen = HashSet::new();
        let mut v = vec![];
        for j in 0..self.parts.len() {
            let Some(d) = self.drawing(j).filter(|d| !seen.contains(d)) else { continue };
            if self.package.part(&d).is_ok_and(|b| has(&b, b"cameraTool")) {
                seen.insert(d.clone());
                v.push((j, d));
            }
        }
        v
    }
    /// Those whose cells have just gone keep the picture of when they were there. `before` is the workbook with its
    /// parts of then.
    pub(crate) fn keep_last_cameras(&mut self, l: &mut Workbook, before: (&Workbook, &[String])) -> R<()> {
        let mut making = Making::new(before.0, &self.shots);
        for (part, v) in std::mem::take(&mut self.lost_cameras) {
            let (Some(old), Some(now)) = (before.1.iter().position(|p| *p == part), self.parts.iter().position(|p| *p == part)) else { continue };
            let Some(d) = self.drawing(now) else { continue };
            let new: HashMap<(usize, usize), Arc<Vec<u8>>> = v
                .into_iter()
                .filter_map(|(at, source)| {
                    let (j, r) = before.0.seen_by(old, &Camera { source })?;
                    Some((at, making.picture(j, r)?))
                })
                .collect();
            if new.is_empty() {
                continue;
            }
            let mut t = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
            self.show_these(&d, &mut t, &new)?;
            let Some(h) = l.sheets.get_mut(now) else { continue };
            for o in &mut Arc::make_mut(h).objects {
                if let (Content::Image(p), Some(b)) = (&mut o.content, new.get(&(o.n, 1))) {
                    p.data = b.clone();
                }
            }
        }
        Ok(())
    }
    /// Other pictures for some of those of a drawing, by their anchor and their place in it, from 1.
    fn show_these(&mut self, d: &str, t: &mut Tree, new: &HashMap<(usize, usize), Arc<Vec<u8>>>) -> R<()> {
        self.package.refresh();
        let rels = self.package.relationships(d);
        // How many times each part and each relationship of this drawing are named.
        let lists: Vec<String> = self.package.names().filter_map(|n| Some(n.strip_suffix(".rels")?.replacen("_rels/", "", 1))).collect();
        let mut named: HashMap<String, usize> = HashMap::new();
        for n in &lists {
            for r in self.package.relationships(n).into_values().filter(|r| !r.external) {
                *named.entry(r.target.to_ascii_lowercase()).or_default() += 1;
            }
        }
        let mut ids: HashMap<String, usize> = HashMap::new();
        t.root.walk(&mut |e| for (k, v) in e.list() {
            if k.contains(':') && rels.contains_key(v) {
                *ids.entry(v.to_string()).or_default() += 1;
            }
        });
        let (mut fresh, mut old) = (vec![], vec![]);
        for (n, a) in t.root.elems_mut().enumerate() {
            let mut m = 0;
            pictures(a, &mut |p| {
                m += 1;
                let Some(b) = new.get(&(n, m)) else { return };
                let was = embedded(p).and_then(|id| Some((rels.get(&id).filter(|r| !r.external)?.target.clone(), id)));
                match was {
                    // If nobody else has it, the part is another one and nothing changes in the drawing.
                    Some((part, id)) if part.ends_with(".png") && ids.get(&id) == Some(&1) && named.get(&part.to_ascii_lowercase()) == Some(&1) && alone_in(p) => self.package.set(&part, b.to_vec()),
                    was => {
                        old.extend(was.map(|w| w.0));
                        fresh.push(((n, m), b.to_vec()));
                    }
                }
            });
        }
        if fresh.is_empty() {
            return Ok(());
        }
        let mut free = (1..).map(|k| format!("xl/media/image{k}.png"));
        let (at, parts): (Vec<_>, Vec<_>) = fresh.into_iter().map(|(at, b)| (at, (free.find(|p| !self.package.exists(p)).unwrap_or_default(), b, "image", "image/png"))).unzip();
        let ids: HashMap<(usize, usize), String> = at.into_iter().zip(add_parts(&mut self.package, d, parts).map_err(err)?).collect();
        for (n, a) in t.root.elems_mut().enumerate() {
            let mut m = 0;
            pictures(a, &mut |p| {
                m += 1;
                if let Some(id) = ids.get(&(n, m)) {
                    show(p, id);
                }
            });
        }
        self.package.set(d, t.write());
        self.package.refresh();
        // The parts that are no longer shown go, if nothing else does.
        self.let_go(&[Some(d.to_string())], &old)
    }
    /// Leaves in the file each camera as it is seen now, for the programs that only show its picture.
    pub(crate) fn refresh_cameras(&mut self, l: &Workbook) -> R<()> {
        if PAINTER.get().is_none() || !l.has_cameras() || self.stale.is_empty() {
            return Ok(());
        }
        let mut making = Making::new(l, &self.shots);
        for (i, d) in self.drawings_with_cameras() {
            let Ok(mut t) = Tree::read(&self.package.part(&d).map_err(err)?) else { continue };
            let rels = self.package.relationships(&d);
            let (mut new, mut seen) = (HashMap::new(), HashMap::new());
            for (n, a) in t.root.elems_mut().enumerate() {
                let mut m = 0;
                pictures(a, &mut |p| {
                    m += 1;
                    let Some(source) = source_of(p) else { return };
                    // The same cells are looked at once.
                    let Some(b) = seen.entry(source).or_insert_with_key(|source| {
                        let (j, r) = l.seen_by(i, &Camera { source: source.clone() })?;
                        making.picture(j, r)
                    }) else { return };
                    let now = embedded(p).and_then(|k| rels.get(&k)).filter(|r| !r.external).and_then(|r| self.package.shared(&r.target).ok());
                    if now.is_none_or(|n| *n != **b) {
                        new.insert((n, m), b.clone());
                    }
                });
            }
            if !new.is_empty() {
                self.show_these(&d, &mut t, &new)?;
            }
        }
        if let Ok(mut k) = self.shots.lock() {
            k.behind = making.behind;
        }
        Ok(())
    }
    /// Whether the last save, here or in another thread, left some as they were before: painting them all was too much.
    pub fn cameras_behind(&self) -> impl Fn() -> bool + Send + 'static {
        let kept = self.shots.clone();
        move || kept.lock().is_ok_and(|k| k.behind)
    }

    /// Puts a live picture of some cells on the cell `at`, as big as they are. `source` is what a formula of the
    /// sheet would say. Returns its number.
    pub fn insert_camera(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), source: &str) -> R<usize> {
        let (c, j, r) = Self::looked(l, i, source)?;
        let (w, h) = l.size_seen(j, r).ok_or(TOO_MANY)?;
        let b = Making::new(l, &self.shots).picture(j, r).map_or_else(|| EMPTY.to_vec(), |b| b.to_vec());
        self.whole(l, (i, Range::single(at.0, at.1)), |s, l| {
            s.unrecorded(|s| {
                let k = s.insert_image(l, i, at, b, "png", ((w as u32).max(1), (h as u32).max(1)))?;
                s.touch_object(l, i, k, |t, n, h| {
                    let e = t.from_text(&extension(&c.source));
                    let fill = t.from_text(&format!("<a:solidFill xmlns:a=\"{DML}/main\"><a:srgbClr val=\"FFFFFF\"/></a:solidFill>"));
                    let pic = t.root.elems_mut().nth(n)?.child_mut("pic")?;
                    pic.child_mut("nvPicPr")?.child_mut("cNvPicPr")?.children.push(Child::E(e));
                    pic.child_mut("spPr")?.children.push(Child::E(fill));
                    if let Content::Image(p) = &mut h.objects[k].content {
                        (p.camera, p.frame) = (Some(c.into()), frame(true, false));
                    }
                    Some(())
                })?;
                let [x, y, ..] = bbox(&l.sheets[i], &l.sheets[i].objects[k].anchor);
                s.move_object(l, i, k, [x, y, w, h])?;
                Ok(k)
            })
        })
    }
    /// A picture of some cells as they are now: it does not change with them.
    pub fn insert_cells_picture(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), (j, r): (usize, Range)) -> R<usize> {
        if j >= l.sheets.len() {
            return Err("Esa hoja ya no existe".into());
        }
        if !l.pay_for_cells(j, r, &mut MOST_EACH.clone()) {
            return Err(TOO_MANY.into());
        }
        let (w, h) = l.size_seen(j, r).ok_or(TOO_MANY)?;
        let b = Making::new(l, &self.shots).picture(j, r).ok_or(TOO_MANY)?;
        self.insert_image(l, i, at, b.to_vec(), "png", ((w as u32).max(1), (h as u32).max(1)))
    }
    /// What somebody has written as the cells of a camera.
    fn looked(l: &Workbook, i: usize, source: &str) -> R<(Camera, usize, Range)> {
        let source = clean(source).ok_or("Escribe las celdas que se verán, como A1:D8")?;
        let c = Camera { source };
        let (j, r) = l.seen_by(i, &c).ok_or("Escribe las celdas que se verán, como A1:D8")?;
        if !l.pay_for_cells(j, r, &mut MOST_EACH.clone()) {
            return Err(TOO_MANY.into());
        }
        // As Excel does: with dollars, and the sheet if it is another one. A name stays.
        let source = match names::range_of_ref(l, &c.source, i) {
            Some((j, r)) if l.name(&c.source, i).is_none() => said(l, i, j, r),
            _ => c.source,
        };
        Ok((Camera { source }, j, r))
    }
    /// How a picture is seen and, if it is a live one, other cells for it: one step.
    pub fn set_picture_and_cells(&mut self, l: &mut Workbook, i: usize, k: usize, new: &crate::Picture, source: Option<&str>) -> R<()> {
        let Some(source) = source else { return self.set_picture(l, i, k, new) };
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                s.set_picture(l, i, k, new)?;
                s.set_camera(l, i, k, source)
            })
        })
    }
    /// Other cells for a camera. It is shown at the same scale.
    pub fn set_camera(&mut self, l: &mut Workbook, i: usize, k: usize, source: &str) -> R<()> {
        let old = Self::picture(l, i, k).and_then(|p| p.camera.clone()).ok_or("eso no es una imagen")?;
        let (c, j, r) = Self::looked(l, i, source)?;
        if c == *old {
            return Ok(());
        }
        let size = l.size_seen(j, r).ok_or(TOO_MANY)?;
        let was = l.seen_by(i, &old).and_then(|(j, r)| l.size_seen(j, r));
        let b = Making::new(l, &self.shots).picture(j, r).map(|b| b.to_vec());
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.unrecorded(|s| {
                if let Some(b) = b {
                    s.repaint_picture(l, i, k, b, "png")?;
                }
                s.touch_object(l, i, k, |t, n, h| {
                    let p = t.root.elems_mut().nth(n)?.child_mut("pic")?;
                    p.walk_mut(&mut |e| if e.is("cameraTool") {
                        e.set_attr("cellRange", &c.source);
                    });
                    if let Content::Image(p) = &mut h.objects[k].content {
                        p.camera = Some(c.into());
                    }
                    Some(())
                })?;
                let Some(was) = was else { return Ok(()) };
                let [x, y, w, h] = bbox(&l.sheets[i], &l.sheets[i].objects[k].anchor);
                s.move_object(l, i, k, [x, y, w * size.0 / was.0, h * size.1 / was.1])
            })
        })
    }
}
/// How a formula of sheet `i` says some cells of sheet `j`.
pub fn said(l: &Workbook, i: usize, j: usize, r: Range) -> String {
    let all = names::absolute_ref(l, j, r);
    if i != j {
        return all;
    }
    all.rsplit_once('!').map_or(all.clone(), |x| x.1.to_string())
}
/// The same reference, for any sheet of the workbook. `None` if it is of nothing.
pub(crate) fn from_anywhere(l: &Workbook, i: usize, source: &str) -> Option<String> {
    if l.name(source, i).is_some_and(|n| n.sheet.is_none()) {
        return Some(source.into());
    }
    let (j, r) = names::range_of(l, source, i)?;
    Some(names::absolute_ref(l, j, r))
}
/// What [`from_anywhere`] gave, as sheet `i` says it.
pub(crate) fn from_there(l: &Workbook, i: usize, source: &str) -> Option<String> {
    l.seen_by(i, &Camera { source: source.into() })?;
    Some(match names::range_of_ref(l, source, i) {
        Some((j, r)) if l.name(source, i).is_none() => said(l, i, j, r),
        _ => source.into(),
    })
}
/// It has no other forms of its picture.
fn alone_in(pic: &Elem) -> bool {
    pic.child("blipFill").and_then(|b| b.child("blip")).is_some_and(|b| b.child("extLst").is_none())
}
fn embedded(pic: &Elem) -> Option<String> {
    let b = pic.child("blipFill")?.child("blip")?;
    b.list().into_iter().find(|a| a.0.ends_with(":embed")).map(|a| a.1.to_string())
}
/// Puts another picture in one. Returns the identifier of the one it had.
fn show(pic: &mut Elem, rel: &str) -> Option<String> {
    let was = embedded(pic);
    let b = pic.child_mut("blipFill")?.child_mut("blip")?;
    let name = b.list().into_iter().map(|a| a.0).find(|n| n.ends_with(":embed")).unwrap_or("r:embed").to_string();
    if name == "r:embed" && was.is_none() {
        b.set_attr("xmlns:r", REL);
    }
    b.set_attr(&name, rel);
    // The other forms of it were those of the old one.
    b.children.retain(|c| !matches!(c, Child::E(e) if e.is("extLst")));
    was.or_else(|| Some(String::new()))
}

#[cfg(test)]
#[path = "cameras_tests.rs"]
mod tests;
