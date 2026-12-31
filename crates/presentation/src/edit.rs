//! Editing of a presentation on top of its original XML: each slide is a tree changed in
//! place; saving rewrites only the parts touched and copies the rest.
use ooxml::theme::next::Kind;
use crate::text_edit::{self, with_body};
pub use crate::text::number_sample;
pub use crate::text_edit::{number_kind, whole, NewParagraph, ParaFormat, TextFormat, BodyPos, MAX_STOPS, NUMBERS, SIGNS};
use crate::template::{self, CT_SLIDE, CT_NOTES, CT_HANDOUT_MASTER, CT_NOTES_MASTER, CT_THEME, NS, REL};
use crate::transition::{self, Transition};
use crate::{ShapeView, Reader};
use render::{Fonts, Command};
use layout::Page;
use ooxml::tree::{insert, Tree, Elem, Child};
use ooxml::parts::rels_path;
use ooxml::{resolve, Package, Relationship, Relationships};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

pub mod accessibility;
#[cfg(test)]
mod at_once_tests;
mod animations;
mod arts;
mod animation_copy;
pub use animation_copy::AnimationCopy;
pub mod mend;
pub mod empty;
mod access;
mod carry_fonts;
mod stand_in;
pub use stand_in::Swapped;
mod page;
mod object_styles;
pub use object_styles::{ObjectStyle, LONGEST as LONGEST_STYLE, STYLES_UNSEEN};
mod master;
mod master_text;
mod readable;
mod show;
mod slide_names;
mod notes;
mod notes_master;
pub use show::{KIOSK_RESTART, MAX_PAUSE, MAX_RESTART, CustomShow, Pointer, ShowRange, ShowSettings};
mod outline;
pub(crate) mod media;
mod narration;
pub mod media_length;
mod charts;
mod diagram;
mod embedded;
pub mod sounds;
mod label;
mod sorter;
mod several;
pub mod quick_looks;
mod versions;
pub use versions::{Changes, Comparison, Difference};
pub(crate) mod sections;
mod zooms;
pub use zooms::Zoom;
pub use narration::{Recorded, Voice};
pub use media::{MediaClip, MediaCut, MediaPlay, MediaSound, MediaStart, ALL_SLIDES};
pub use outline::{OutlineSlide, MAX_LEVEL as MAX_OUTLINE_LEVEL};
mod footer;
mod stroke;
mod curves;
mod typefaces;
mod usual;
mod designs;
mod same_slides;
mod holders;
pub use holders::Holder;
mod strip;
pub use strip::Strip;
mod glue;
mod redact;
mod alone;
pub use alone::{content, Alone, Changed, NewLook};
mod insert;
mod new_table;
pub use new_table::{NewCell, MAX_TABLE, ROW_HEIGHT};
mod equations;
pub use equations::{change_in, equation_in, insert_in};
mod expand;
use crate::NotesPage;
pub use insert::{AlbumPicture, TextField};
pub(crate) use glue::points as glue_points;
pub use glue::{glue_site, Guide, FIXED};
mod transfer;
mod own_look;
#[cfg(test)]
mod own_look_tests;
pub use own_look::with_its_look;
pub use transfer::{is_clip, ClippedChart};
mod transfer_sheet;
pub use transfer_sheet::{shapes_of_a_text, SheetShape};
mod image_map;
mod ink;
mod resize;
pub(crate) mod page_size;
pub use ink::InkStroke;
mod frame;
mod fontwork;
pub use frame::{FrameChange, MAX_SIDE};
mod effects;
pub use effects::{fit_crop, MAX_CROP};
pub(crate) mod adjust;
pub(crate) mod layers;
mod inside;
mod slant;
mod lines;
pub(crate) mod locks;
pub use locks::{Lock, HELD, SIZED};
mod paint;
mod pictures_kept;
mod places;
pub use places::Place;
pub use curves::{StepLook, Steps};
pub use slant::{Slant, MAX_SLANT};
pub use paint::{LineChange, PicturePlace, CORNERS};
mod arrange;
pub use arrange::{Look, Series};
mod pane;
pub use pane::{Object, ObjectKind};
mod links;
mod said_fields;
mod refill;
mod text_clip;
pub use text_clip::TextClip;
pub(crate) mod comments;
mod conversations;
pub use comments::{now, Comment, MAX_COMMENTS, MAX_COMMENT_TEXT};
mod cells;
pub use cells::{Border, CellChange, CellRange, TableLook, LEAST_LINE, MOST_LINE};
pub use page::{Layer, MEASURE_AWAY};
pub use master::{Class as MasterKind, Background, MasterInfo, MASTER, THEMES};
pub use footer::{date_shown, today_date, FooterDate, Footer};
pub use stroke::{ConnectorKind, Leg, FillStyle, Union, ARROWHEADS, DASHES, HATCHES, HEAD_SIZES, LINE_CAPS, LINE_JOINS};

type R<T> = Result<T, String>;
fn err(e: ooxml::Error) -> String {
    e.to_string()
}
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMU: f32 = 12_700.;
const MAX_SLIDES: usize = 5000;
/// Bytes that what can be undone may take.
const MAX_WEIGHT: usize = 128 << 20;
/// Slide and relationship identifiers left free for what an editing session adds.
const ID_ROOM: u32 = 1 << 20;
const SPPR_ORDER: &[&str] = &["xfrm", "custGeom", "prstGeom", "noFill", "solidFill", "gradFill", "blipFill", "pattFill", "grpFill", "ln", "effectLst", "effectDag", "scene3d", "sp3d", "extLst"];
const LN_ORDER: &[&str] = &["noFill", "solidFill", "gradFill", "pattFill", "prstDash", "custDash", "round", "bevel", "miter", "headEnd", "tailEnd", "extLst"];
const SP_ORDER: &[&str] = &["nvSpPr", "nvCxnSpPr", "nvPicPr", "spPr", "style", "txBody", "extLst"];
/// Shapes that can be inserted: display name and geometry.
pub const SHAPES: [(&str, &str); 7] = [("Rectángulo", "rect"), ("Rectángulo redondeado", "roundRect"), ("Elipse", "ellipse"), ("Triángulo", "triangle"), ("Flecha", "rightArrow"), ("Línea", "line"), ("Conector con flecha", "straightConnector1")];

/// Where new notes are written.
const NOTES_DIR: &str = "ppt/notesSlides";

/// Slide: where it lives, its tree and what changed.
#[derive(Clone)]
struct Slide {
    part: String,
    sid: u32,
    rid: String,
    /// Tree and relationships; not read yet if it is as in the file.
    x: Option<Box<(Tree, Tree)>>,
    /// Notes written here, if they were changed.
    notes: Option<Arc<Tree>>,
    /// What the notes of a copy name (pictures, links), from `NOTES_DIR`, until they have a part.
    notes_rels: Option<Arc<Tree>>,
    /// Comments, if they were changed here.
    comments: Option<Arc<Vec<Comment>>>,
    /// Its shapes with equations as they came, if it has any.
    equations: Option<equations::Originals>,
    /// Its own size, when it is not that of the document (`page_size`).
    size: Option<(f32, f32)>,
    /// The section it is in.
    section: Option<Arc<sections::Section>>,
    fresh: bool,
    changed: bool,
    /// Changes with every change: used to know what has to be drawn again.
    show: u64,
}
#[derive(Clone, Default)]
struct State {
    slides: Vec<Arc<Slide>>,
    /// Masters, layouts and themes, edited as pseudo-slides from `MASTER` on.
    masters: Vec<Arc<Slide>>,
    /// What each of them is.
    infos: Arc<Vec<master::MasterInfo>>,
    /// The list of masters, once changed (`designs`).
    designs: Option<Arc<Vec<designs::Entry>>>,
    /// Bumped by every change to a master, layout or theme: every slide looks different then.
    generation: u64,
    /// Page size and layers changed here (`page`).
    doc: Option<Arc<page::Doc>>,
    /// Slide show settings, once changed.
    show: Option<Arc<show::Stored>>,
    /// The notes master, once changed.
    notes_master: Option<Arc<Tree>>,
    handout_master: Option<Arc<Tree>>,
    /// The embedded fonts brought with slides of other files (`carry_fonts`).
    fonts: Arc<Vec<Arc<carry_fonts::Family>>>,
}
impl Slide {
    fn weight(&self) -> usize {
        let trees = self.x.as_ref().map_or(0, |x| x.0.root.weight() + x.1.root.weight());
        std::mem::size_of::<Slide>() + trees + self.notes.as_ref().map_or(0, |n| n.root.weight())
    }
    fn same(&self, o: &Slide) -> bool {
        let read = match (&self.x, &o.x) {
            (Some(a), Some(b)) => a.0.root == b.0.root && a.1.root == b.1.root,
            (a, b) => a.is_none() && b.is_none(),
        };
        read && (&self.part, self.sid, &self.rid, self.size) == (&o.part, o.sid, &o.rid, o.size) && kept(&self.section, &o.section) && kept(&self.notes, &o.notes) && kept(&self.comments, &o.comments)
    }
}
fn kept<T>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    a.as_ref().map(Arc::as_ptr) == b.as_ref().map(Arc::as_ptr)
}
impl State {
    /// Bytes of its slides that `o` does not have.
    fn weight_without(&self, o: &State) -> usize {
        let alone = |a: &[Arc<Slide>], b: &[Arc<Slide>]| {
            let mut b_has = None;
            let mut n = 0;
            for (_, d) in a.iter().enumerate().filter(|(i, d)| !b.get(*i).is_some_and(|x| Arc::ptr_eq(x, d))) {
                // They moved: a slide that went in or out.
                let has = b_has.get_or_insert_with(|| b.iter().map(Arc::as_ptr).collect::<HashSet<_>>());
                if !has.contains(&Arc::as_ptr(d)) {
                    n += d.weight();
                }
            }
            n
        };
        alone(&self.slides, &o.slides) + alone(&self.masters, &o.masters)
    }
    /// Whether nothing is different, though something was written again.
    fn same(&self, o: &State) -> bool {
        let all = |a: &[Arc<Slide>], b: &[Arc<Slide>]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b) || a.same(b));
        kept(&self.designs, &o.designs)
            && kept(&self.doc, &o.doc)
            && kept(&self.show, &o.show)
            && kept(&self.notes_master, &o.notes_master)
            && kept(&self.handout_master, &o.handout_master)
            && Arc::ptr_eq(&self.infos, &o.infos)
            && Arc::ptr_eq(&self.fonts, &o.fonts)
            && all(&self.masters, &o.masters)
            && all(&self.slides, &o.slides)
    }
}
struct Step {
    id: u64,
    before: State,
    /// Typing in this body: what is typed next is merged.
    opened: Option<(u64, u32)>,
    /// Letters erased one by one: they are undone apart from those typed before and after.
    erased: bool,
    /// Bytes of what only it keeps: known when there is another step after it.
    weight: usize,
    /// Where the user was before it, and after it.
    from: Option<Box<Place>>,
    to: Option<Box<Place>>,
}
/// Master layout for new slides.
#[derive(Clone, Debug)]
pub struct Layout {
    pub part: String,
    pub name: String,
    /// Name of its master, or its place among them.
    master: String,
    /// What it is for, if it says it: `title`, `obj`, `secHead`…
    kind: String,
    bookmarks: Vec<(String, Option<String>)>,
    /// From where to where its title goes down the slide, in points.
    title: Option<[f32; 2]>,
}
/// Copied shapes, with the relationships they use.
#[derive(Clone)]
pub struct Clip {
    shapes: Vec<Elem>,
    rels: Relationships,
    pub text: String,
}
impl Clip {
    /// How many shapes there are.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.shapes.len()
    }
}

pub struct Editor {
    q: Package,
    /// Text of the notes that are as they were in the file, by their part: for looking in them.
    note_texts: std::collections::HashMap<String, Arc<str>>,
    /// What is being written is not read again: see [`Editor::copy_bytes`].
    unchecked: bool,
    /// The same of the SmartArts.
    art_said: std::collections::HashMap<String, Arc<Vec<ooxml::smartart::Text>>>,
    /// What the notes master says, and the one it was read from.
    notes_look: Option<([Option<Arc<Tree>>; 2], NotesPage)>,
    reader: Reader,
    /// Layer the new shapes of a drawing go to; `None` is the default one.
    pub active_layer: Option<String>,
    /// Slides brought from others keep their size, as the pages of a drawing, instead of being
    /// made to fit.
    pub own_sizes: bool,
    /// The group being edited from inside.
    inside: Option<inside::Inside>,
    pres_part: String,
    pres: Tree,
    pres_rels: Tree,
    pres_links: Option<PresLinks>,
    kinds: Tree,
    state: State,
    done: Vec<Step>,
    /// Where a link that was chosen is being written over, and in which text: what is typed there next is still in it.
    over_link: Option<(u32, BodyPos, bool)>,
    /// Inside operations made of several steps, one inside another.
    gathering: usize,
    /// Number of the first step of the group being gathered: those after it are not kept.
    group_from: Option<u64>,
    /// In the middle of `at_once`: nothing is kept of how things were on the way.
    whole: bool,
    undone: Vec<Step>,
    places: places::Places,
    next: u64,
    base: u64,
    /// Goes up with the file name or the author.
    names_version: u64,
    /// How many slides were read, and what they say.
    read: usize,
    read_says: crate::Says,
    /// The file or the author are not those there were on opening it.
    names_changed: bool,
    saved: u64,
    next_version: u64,
    next_sid: u32,
    next_rid: u32,
    layouts: Vec<Layout>,
    /// Parts added to the package with their content type (images, copies of charts).
    added: Vec<(String, String)>,
    /// Of them, the fonts.
    font_parts: Vec<String>,
    /// Parts of the charts that were made or replaced.
    charts: Vec<String>,
    /// The parts that what was last copied leads to.
    copied_parts: HashSet<String>,
    /// Part names already used, so none is repeated.
    used: HashSet<String>,
    /// How far those of the charts go: a deck may have thousands.
    chart_names: ooxml::chart::parts::Names,
    /// The first number that may be free for each kind of part.
    free: crate::HashMap<String, usize>,
    /// Names of the parts that are only made when saving, by what they are for: the same in each save.
    named: crate::HashMap<String, String>,
    /// Parts the save rewrites, which have to be cleaned up before saving again.
    written: Vec<String>,
    /// Parts that only lived in memory when it was opened (a new document): cleaning up after a
    /// save puts them back instead of losing them.
    en_memoria: ooxml::Changes,
    /// Slides there were when the file was opened.
    originals: Vec<String>,
    /// What each pseudo-slide from `MASTER` on was in the file.
    /// Listed the first time they are needed, so opening a file does not parse its masters.
    master_info: Vec<master::MasterInfo>,
    parsed_masters: bool,
    /// Every master, layout and theme there has been, and how many got a number.
    design_parts: HashSet<String>,
    /// Something brought from another presentation leads to a slide that did not come.
    leads_nowhere: bool,
    /// Parts of the slides to be mended, once they have been looked for.
    out_of_order: Arc<std::sync::OnceLock<Vec<String>>>,
    /// Some embedded font did not come with its slides, as its owner does not let it.
    fonts_left: bool,
    /// Some link of the slides brought went to one that did not come (`take_links_left`).
    links_left: bool,
    /// The master that another design took the place of had drawings of its own (`take_drawings_left`).
    drawings_left: bool,
    /// Some shape pasted from another window could not come (`take_shapes_left`).
    shapes_left: bool,
    /// The slides last copied here.
    copy: Option<same_slides::Copy>,
    /// It is only for the clipboard: nothing is left out until it is pasted.
    in_between: bool,
    /// Its links to slides that did not come are written, for whoever pastes it to know.
    says_gone: bool,
    next_master: u32,
    /// Version of each master, layout or theme last put in the package for drawing.
    sync_state: std::collections::HashMap<String, u64>,
    /// What the package had for each edited master, layout or theme (and its relations) before.
    previous: std::collections::HashMap<String, [Option<(String, Option<Arc<Vec<u8>>>)>; 2]>,
    /// Slide show settings as the file had them, read the first time they are needed.
    show_file: Option<show::Stored>,
    /// Comments of each slide as the file had them, once read.
    comments_read: std::collections::HashMap<String, Arc<Vec<Comment>>>,
    /// Letters the fonts of a PDF lack (`stand_in`).
    stand_in: stand_in::StandIns,
    /// Height of each row of the tables as last drawn, by slide and frame.
    drawn_rows: std::collections::HashMap<(u32, u32), Vec<f32>>,
    /// What is saved in the place of the shapes with equations for who does not know them.
    equation_pictures: equations::Pictures,
}

fn key(n: &str) -> String {
    n.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase()
}
fn dir_of(p: &str) -> &str {
    p.rsplit_once('/').map_or("", |d| d.0)
}
/// Path of `target` as seen from folder `dir`.
pub(crate) fn relative(dir: &str, target: &str) -> String {
    let a: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = target.split('/').filter(|s| !s.is_empty()).collect();
    let k = a.iter().zip(&b[..b.len().saturating_sub(1)]).take_while(|(x, y)| x == y).count();
    let mut s = "../".repeat(a.len() - k);
    s += &b[k..].join("/");
    s
}
fn empty_rels() -> Tree {
    Tree::read(template::rels(&[]).as_bytes()).expect("XML propio")
}
fn list_rels(a: &Tree, dir: &str) -> Relationships {
    a.root
        .elems()
        .filter_map(|x| {
            let external = x.attr("TargetMode").as_deref() == Some("External");
            let d = x.attr("Target")?;
            Some((x.attr("Id")?, Relationship { kind: x.attr("Type")?.rsplit('/').next()?.to_string(), target: if external { d } else { resolve(dir, &d) }, external }))
        })
        .collect()
}
/// Adds a relationship to a relationship tree; if an equal one exists, returns that one.
fn add_rel(a: &mut Tree, dir: &str, kind: &str, target: &str, external: bool) -> String {
    #[cfg(test)]
    at_once_tests::COPIES.set(at_once_tests::COPIES.get() + 1);
    let already = list_rels(a, dir).into_iter().find(|(_, r)| r.kind == kind && r.target == target && r.external == external).map(|r| r.0);
    if let Some(id) = already {
        return id;
    }
    let id = ooxml::parts::free_id(&a.root);
    push_rel(a, dir, &id, kind, target, external);
    id
}
/// To add many to the same tree, going over it once.
struct ManyRels {
    /// Of each one with its kind, target and whether it is external.
    ids: crate::HashMap<(String, String, bool), String>,
    /// The kind and the target of each one.
    known: crate::HashMap<String, (String, String)>,
    used: HashSet<String>,
    next: usize,
}
impl ManyRels {
    fn of(a: &Tree, dir: &str) -> ManyRels {
        let (mut ids, mut known) = (crate::HashMap::new(), crate::HashMap::new());
        for (id, r) in list_rels(a, dir) {
            known.insert(id.clone(), (r.kind.clone(), r.target.clone()));
            ids.entry((r.kind, r.target, r.external)).or_insert(id);
        }
        ManyRels { ids, known, used: ooxml::parts::used_ids(&a.root), next: 1 }
    }
    /// Whether the one with that id is of that kind and goes to the same place.
    fn is(&self, id: &str, r: &ooxml::Relationship) -> bool {
        self.known.get(id).is_some_and(|k| k.0 == r.kind && k.1 == r.target)
    }
    /// As [`add_rel`].
    fn add(&mut self, a: &mut Tree, dir: &str, r: &ooxml::Relationship) -> String {
        let k = (r.kind.clone(), r.target.clone(), r.external);
        if let Some(id) = self.ids.get(&k) {
            return id.clone();
        }
        let id = loop {
            let id = format!("rId{}", self.next);
            self.next += 1;
            if self.used.insert(id.clone()) {
                break id;
            }
        };
        push_rel(a, dir, &id, &r.kind, &r.target, r.external);
        self.known.insert(id.clone(), (k.0.clone(), k.1.clone()));
        self.ids.insert(k, id.clone());
        id
    }
}
fn push_rel(a: &mut Tree, dir: &str, id: &str, kind: &str, target: &str, external: bool) {
    let pre = a.root.prefix().to_string();
    let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
    e.set_attr("Id", id);
    let t = if kind.contains('/') { kind.to_string() } else if kind == "chartEx" { ooxml::chart::modern::RELATIONSHIP.to_string() } else { format!("{REL}/{kind}") };
    e.set_attr("Type", &t);
    e.set_attr("Target", &if external { target.to_string() } else { relative(dir, target) });
    if external {
        e.set_attr("TargetMode", "External");
    }
    a.root.children.push(Child::E(e));
}
/// The values of the attributes written there, and maybe others.
fn values(xml: &str) -> HashSet<&str> {
    let mut v = HashSet::new();
    let mut rest = xml;
    while let Some(i) = rest.find("=\"") {
        rest = &rest[i + 2..];
        let Some(n) = rest.find('"') else { break };
        // Not past the quote: in a text they do not go in pairs, and it may open a value.
        v.insert(&rest[..n]);
    }
    v
}
/// What a slide and its shapes ask of the presentation's own relationships.
struct PresLinks {
    /// How many there were: they are only added and taken away.
    len: usize,
    all: Arc<Relationships>,
    ids: HashSet<String>,
}
fn emu(v: f32) -> String {
    ((v * EMU).round().clamp(-2e12, 2e12) as i64).to_string()
}
fn tree_of(spt: &Elem) -> Option<&Elem> {
    spt.child("cSld")?.child("spTree")
}
fn tree_mut(root: &mut Elem) -> Option<&mut Elem> {
    root.child_mut("cSld")?.child_mut("spTree")
}
/// Where the shapes being edited are: the slide, or the group that was entered (`inside`).
fn scoped(x: &Tree) -> Option<&Elem> {
    x.scope.iter().try_fold(tree_of(&x.root)?, |e, id| e.elems().find(|f| f.id == *id))
}
fn scoped_mut(x: &mut Tree) -> Option<&mut Elem> {
    x.scope.iter().try_fold(tree_mut(&mut x.root)?, |e, id| e.elems_mut().find(|f| f.id == *id))
}
/// Prefix of a namespace on the root; if it is missing, it is declared.
fn prefix(root: &mut Elem, uri: &str, proposed: &str) -> String {
    if let Some(p) = root.namespace(uri) {
        return p;
    }
    let free = (0..).map(|i| if i == 0 { proposed.to_string() } else { format!("{proposed}{i}") }).find(|p| root.attr(&format!("xmlns:{p}")).is_none()).unwrap_or_default();
    root.set_attr(&format!("xmlns:{free}"), uri);
    free
}
/// The prefixes that something inside `e` can name relationships with: `own`, that of the slide,
/// and those declared on the way.
fn reference_prefixes(e: &Elem, own: &str) -> Vec<String> {
    use ooxml::light_sort::LightSort as _;
    let mut v = vec![own.to_string()];
    e.walk(&mut |x| v.extend(x.namespace(RNS)));
    v.light_sort();
    v.dedup();
    v
}
/// The attributes of an element that name a relationship, whatever they are called, and which one.
fn references(e: &Elem, prefixes: &[String]) -> Vec<(String, String)> {
    let named = |k: &str| k.split_once(':').is_some_and(|(p, _)| prefixes.iter().any(|q| q == p));
    e.list().into_iter().filter(|(k, v)| named(k) && !v.is_empty()).map(|(k, v)| (k.to_string(), ooxml::xml::unescape(v.as_bytes()).into_owned())).collect()
}
/// Shapes affected by a change of place: the shape itself, or both versions of an alternate content.
fn sites_mut(e: &mut Elem) -> Vec<&mut Elem> {
    if e.is("AlternateContent") {
        return e.elems_mut().filter_map(|c| c.elems_mut().next()).collect();
    }
    vec![e]
}
fn text_of(e: &Elem, o: &mut String) {
    if let Some(m) = ooxml::math_run::of_elem(e) {
        o.push_str(&crate::equation::said(&crate::equation::read(&m.to_node())));
        return;
    }
    if e.is("t") {
        o.push_str(&e.text());
    }
    if e.is("p") && !o.is_empty() && !o.ends_with('\n') {
        o.push('\n');
    }
    e.elems().for_each(|x| text_of(x, o));
}

impl Editor {
    pub fn new(b: Vec<u8>) -> R<Editor> {
        Self::from_package(Package::from_bytes(b).map_err(err)?)
    }
    pub fn blank() -> Editor {
        Self::from_package(template::fresh()).expect("plantilla propia")
    }
    pub fn from_package(mut q: Package) -> R<Editor> {
        let pres_part = q.primary().map_err(err)?;
        let pres = Tree::read(&q.part(&pres_part).map_err(err)?).map_err(err)?;
        if !pres.root.is("presentation") || pres.root.prefix().is_empty() {
            return Err("esta presentación usa una variante de formato que aquí solo se puede ver".into());
        }
        let pres_rels = Tree::read(&q.part(&rels_path(&pres_part)).map_err(err)?).map_err(err)?;
        let kinds = Tree::read(&q.part("[Content_Types].xml").map_err(err)?).map_err(err)?;
        let rels = list_rels(&pres_rels, dir_of(&pres_part));
        let reader = Reader::new(&mut q, &pres.root.to_node(), &rels);
        let mut slides = vec![];
        let mut next_sid = 255;
        let rp = pres.root.namespace(RNS).unwrap_or("r".into());
        let list = pres.root.child("sldIdLst");
        for s in list.into_iter().flat_map(|l| l.elems()).filter(|e| e.is("sldId")) {
            let (Some(sid), Some(rid)) = (s.attr("id").and_then(|i| i.parse::<u32>().ok()), s.attr(&format!("{rp}:id"))) else {
                return Err("la lista de diapositivas está dañada".into());
            };
            let Some(r) = rels.get(&rid).filter(|r| !r.external && q.exists(&r.target)) else { return Err("falta una diapositiva".into()) };
            next_sid = next_sid.max(sid);
            slides.push(Arc::new(Slide { part: r.target.clone(), sid, rid, x: None, notes: None, notes_rels: None, comments: None, equations: None, section: None, size: page_size::of_sld_id(&s.to_node()).filter(|t| *t != (reader.width, reader.height)), fresh: false, changed: false, show: slides.len() as u64 + 1 }));
        }
        sections::read(&pres, &mut slides);
        if slides.len() > MAX_SLIDES {
            return Err("tiene demasiadas diapositivas para editarla".into());
        }
        let next_rid = pres_rels.root.elems().filter_map(|e| e.attr("Id")?.strip_prefix("rId")?.parse::<u32>().ok()).max().unwrap_or(0);
        // Identifiers at the top of the range leave none for new slides (only in damaged files).
        if next_sid > u32::MAX - ID_ROOM || next_rid > u32::MAX - ID_ROOM {
            return Err("la lista de diapositivas está dañada".into());
        }
        let next_rid = next_rid + 1;
        let used = q.names().map(key).collect();
        let originals = slides.iter().map(|d| d.part.clone()).collect();
        let n = slides.len() as u64;
        let mut e = Editor {
            notes_look: None,
            q,
            reader,
            active_layer: None,
            own_sizes: false,
            note_texts: Default::default(),
            unchecked: false,
            art_said: Default::default(),
            inside: None,
            pres_part,
            pres,
            pres_rels,
            pres_links: None,
            kinds,
            state: State { slides, ..Default::default() },
            done: vec![],
            over_link: None,
            gathering: 0,
            group_from: None,
            whole: false,
            undone: vec![],
            places: Default::default(),
            next: 1,
            base: 0,
            names_version: 0,
            read: n as usize,
            read_says: Default::default(),
            names_changed: false,
            saved: 0,
            next_version: n + 1,
            next_sid: next_sid + 1,
            next_rid,
            layouts: vec![],
            added: vec![],
            font_parts: vec![],
            charts: vec![],
            copied_parts: Default::default(),
            used,
            chart_names: Default::default(),
            free: crate::HashMap::new(),
            named: crate::HashMap::new(),
            written: vec![],
            en_memoria: Default::default(),
            originals,
            master_info: vec![],
            parsed_masters: false,
            design_parts: Default::default(),
            leads_nowhere: false,
            out_of_order: Default::default(),
            fonts_left: false,
            links_left: false,
            drawings_left: false,
            shapes_left: false,
            copy: None,
            in_between: false,
            says_gone: false,
            next_master: 0,
            sync_state: Default::default(),
            previous: Default::default(),
            show_file: None,
            comments_read: Default::default(),
            stand_in: Default::default(),
            drawn_rows: Default::default(),
            equation_pictures: Default::default(),
        };
        e.layouts = e.read_layouts();
        e.en_memoria = e.q.changes.clone();
        e.q.watch_media();
        Ok(e)
    }
    fn read_layouts(&mut self) -> Vec<Layout> {
        let title = |x: &ooxml::xml::Node| {
            let of = |s: &&ooxml::xml::Node| s.path(&["nvSpPr", "nvPr", "ph"]).is_some_and(|p| matches!(p.attr("type"), Some("title" | "ctrTitle")));
            let f = x.path(&["cSld", "spTree"])?.children.iter().find(of)?.path(&["spPr", "xfrm"])?;
            let n = |k: &str, a: &str| f.child(k)?.attr(a)?.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v / 12700.);
            let (y, h) = (n("off", "y")?, n("ext", "cy")?);
            Some([y, y + h])
        };
        let mut v = vec![];
        for (n, p) in self.entries().into_iter().map(|d| d.part).enumerate() {
            let Ok(x) = self.q.xml(&p) else { continue };
            let master = x.child("cSld").and_then(|c| c.attr("name")).filter(|n| !n.is_empty()).map_or_else(|| (n + 1).to_string(), String::from);
            let rp = self.q.relationships(&p);
            let above = title(&x);
            for l in x.child("sldLayoutIdLst").into_iter().flat_map(|l| l.all_items("sldLayoutId")).filter_map(|l| rp.get(l.rel("id")?)).take(100) {
                let Ok(d) = self.q.xml(&l.target) else { continue };
                let name = d.child("cSld").and_then(|c| c.attr("name")).unwrap_or("Diseño").to_string();
                let bookmarks = d
                    .path(&["cSld", "spTree"])
                    .into_iter()
                    .flat_map(|t| t.children.iter())
                    .filter_map(|s| s.children.iter().find(|h| h.name.starts_with("nv"))?.child("nvPr")?.child("ph"))
                    .map(|p| (p.attr("type").unwrap_or("obj").to_string(), p.attr("idx").map(String::from)))
                    .filter(|m| !matches!(m.0.as_str(), "dt" | "ftr" | "sldNum" | "hdr"))
                    .collect();
                let kind = d.attr("type").unwrap_or_default().to_string();
                v.push(Layout { part: l.target.clone(), name, master: master.clone(), kind, bookmarks, title: title(&d).or(above) });
            }
        }
        v
    }

    // ---------- Queries ----------

    pub fn num(&self) -> usize {
        self.state.slides.len()
    }
    pub fn version(&self, i: usize) -> u64 {
        self.d(i).map_or(0, |d| self.version_of(d, i))
    }
    fn version_of(&self, d: &Slide, i: usize) -> u64 {
        let (now, read) = (self.reader.says(), self.read_says);
        // Adding a slide changes those that say how many there are.
        let total = if now.total || read.total && self.num() != self.read { (self.num() as u64) << 50 } else { 0 };
        // Another file name or author, those that say it.
        let names = if now.names || read.names && self.names_changed { self.names_version << 44 } else { 0 };
        // And another place, those that say which one they are. Where it was read it is as it was read.
        let place = if (now.number || read.number) && i < MASTER && i as u64 + 1 != d.show { (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) } else { 0 };
        (d.show + (self.state.generation << 32) + total).wrapping_add(names).wrapping_add(place)
    }
    /// What the pages that were read say, which are shown until something changes in them.
    pub fn set_says(&mut self, s: crate::Says) {
        self.read_says = s;
    }
    /// Whether something drawn says what its slide is called: with another title it is no longer as it was.
    pub fn title_is_said(&self) -> bool {
        self.reader.says().title || self.read_says.title
    }
    /// End of the text of a body.
    pub fn text_end(&mut self, i: usize, body: u32) -> BodyPos {
        let l = self.long(i, body);
        BodyPos { p: l.len().saturating_sub(1), i: l.last().copied().unwrap_or(0) }
    }
    /// The pictures outside of the document that it names.
    pub fn linked_names(&mut self) -> Vec<String> {
        self.q.linked_names()
    }
    /// Shows those that have been read: everything is drawn again, and nothing has changed.
    pub fn show_linked(&mut self, l: ooxml::outside::Linked) {
        self.q.set_linked(l);
        for d in self.state.slides.iter_mut().chain(&mut self.state.masters) {
            Arc::make_mut(d).show = self.next_version;
            self.next_version += 1;
        }
    }
    pub fn versions(&self) -> Vec<u64> {
        let masters = self.state.masters.iter().enumerate().map(|(k, d)| (MASTER + k, d));
        self.state.slides.iter().enumerate().chain(masters).map(|(i, d)| self.version_of(d, i)).collect()
    }
    pub fn layouts(&self) -> Vec<String> {
        let several = self.layouts.windows(2).any(|p| p[0].master != p[1].master);
        self.layouts.iter().map(|d| if several { format!("{} · {}", d.master, d.name) } else { d.name.clone() }).collect()
    }
    /// A slide, or a master, layout or theme from `MASTER` on.
    fn d(&self, i: usize) -> Option<&Arc<Slide>> {
        match i.checked_sub(MASTER) {
            Some(k) => self.state.masters.get(k),
            None => self.state.slides.get(i),
        }
    }
    fn d_mut(&mut self, i: usize) -> &mut Arc<Slide> {
        match i.checked_sub(MASTER) {
            Some(k) => &mut self.state.masters[k],
            None => &mut self.state.slides[i],
        }
    }
    fn load(&mut self, i: usize) -> R<()> {
        let d = self.d(i).ok_or("no existe esa diapositiva")?;
        if d.x.is_some() {
            return Ok(());
        }
        let part = d.part.clone();
        // A master read from the package must be the original, not an edit put there to draw it.
        if i >= MASTER && self.sync_state.contains_key(&part) {
            self.restore(&part);
            self.reader.forget(&part);
        }
        self.q.refresh();
        let mut a = Tree::read(&self.q.part(&part).map_err(err)?).map_err(err)?;
        let root_ok = if i >= MASTER { a.root.is("sldMaster") || a.root.is("sldLayout") || a.root.is("theme") } else { a.root.is("sld") };
        if !root_ok || (!a.root.is("theme") && tree_of(&a.root).is_none()) {
            return Err("la diapositiva está dañada".into());
        }
        let r = self.q.part(&rels_path(&part)).ok().and_then(|b| Tree::read(&b).ok()).unwrap_or_else(empty_rels);
        let mut n = (**self.d(i).expect("existe")).clone();
        if i < MASTER {
            n.changed |= mend::put_in_order(&mut a.root);
            n.equations = equations::straighten(&mut a.root);
        }
        n.x = Some(Box::new((a, r)));
        *self.d_mut(i) = Arc::new(n);
        Ok(())
    }
    fn xml(&mut self, i: usize) -> R<&(Tree, Tree)> {
        self.load(i)?;
        Ok(self.d(i).expect("existe").x.as_deref().expect("cargada"))
    }
    /// Slide about to be changed.
    fn touch(&mut self, i: usize) -> R<&mut (Tree, Tree)> {
        self.load(i)?;
        let v = self.next_version;
        self.next_version += 1;
        if i >= MASTER {
            self.state.generation += 1;
        }
        let d = Arc::make_mut(self.d_mut(i));
        d.changed = true;
        d.show = v;
        Ok(d.x.as_deref_mut().expect("cargada"))
    }
    pub fn hidden(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| matches!(x.0.root.attr("show").as_deref(), Some("0" | "false")))
    }
    /// Entrance and exit animations of a slide, in click order.
    pub fn effects(&mut self, i: usize) -> crate::animation::Steps {
        self.xml(i).map(|x| crate::animation::effects(&x.0.root)).unwrap_or_default()
    }
    /// Milliseconds after which slide `i` goes on by itself, if it does.
    pub fn advance(&mut self, i: usize) -> Option<u32> {
        self.xml(i).ok().and_then(|x| transition::advance(&x.0.root.to_node()))
    }
    pub fn set_advance(&mut self, slides: &[usize], ms: Option<u32>) -> R<()> {
        let n = self.num();
        let v: Vec<usize> = slides.iter().copied().filter(|i| *i < n).collect();
        self.group(|e| {
            for i in v {
                e.make(None, |e| {
                    transition::set_advance(&mut e.touch(i)?.0, ms);
                    Ok(())
                })?;
            }
            Ok(())
        })
    }
    /// Whether a click goes on from a slide.
    pub fn by_click(&mut self, i: usize) -> bool {
        self.xml(i).map_or(true, |x| transition::by_click(&x.0.root.to_node()))
    }
    pub fn set_by_click(&mut self, slides: &[usize], on: bool) -> R<()> {
        let n = self.num();
        let v: Vec<usize> = slides.iter().copied().filter(|i| *i < n).collect();
        self.group(|e| {
            for i in v {
                if e.by_click(i) != on {
                    e.make(None, |e| {
                        transition::set_by_click(&mut e.touch(i)?.0, on);
                        Ok(())
                    })?;
                }
            }
            Ok(())
        })
    }
    /// The tree of a slide.
    pub(crate) fn slide_root(&mut self, i: usize) -> R<&Elem> {
        self.xml(i).map(|x| &x.0.root)
    }
    /// The parts that some relationships of a slide point to.
    pub(crate) fn parts_of(&mut self, i: usize, ids: &std::collections::HashSet<String>) -> std::collections::HashMap<String, String> {
        self.rels(i).map(|r| r.into_iter().filter(|r| ids.contains(&r.0)).map(|(id, r)| (id, r.target)).collect()).unwrap_or_default()
    }
    pub fn transition(&mut self, i: usize) -> Transition {
        self.xml(i).map(|x| transition::read(&x.0.root.to_node())).unwrap_or_default()
    }
    fn notes_part(&mut self, i: usize) -> Option<String> {
        let part = self.d(i)?.part.clone();
        let x = self.xml(i).ok()?;
        list_rels(&x.1, dir_of(&part)).into_values().find(|r| r.kind == "notesSlide" && !r.external).map(|r| r.target)
    }
    /// Text of the slide's title placeholder, on one line.
    pub fn title(&mut self, i: usize) -> String {
        let Ok(x) = self.xml(i) else { return String::new() };
        let Some(t) = tree_of(&x.0.root) else { return String::new() };
        let mut s = String::new();
        for f in t.elems() {
            if placeholder_of(f).is_some_and(|m| m.0 == "title" || m.0 == "ctrTitle") {
                text_of(f, &mut s);
                break;
            }
        }
        s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
    }
    /// Layout a slide uses.
    pub fn layout_of(&mut self, i: usize) -> Option<usize> {
        let part = self.d(i)?.part.clone();
        let x = self.xml(i).ok()?;
        let d = list_rels(&x.1, dir_of(&part)).into_values().find(|r| r.kind == "slideLayout")?.target;
        self.layouts.iter().position(|x| x.part == d)
    }
    fn rels(&mut self, i: usize) -> R<Relationships> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        Ok(list_rels(&self.xml(i)?.1, dir_of(&part)))
    }

    // ---------- Drawing ----------

    pub fn draw(&mut self, i: usize, f: &mut Fonts) -> R<(Page, Vec<ShapeView>)> {
        self.synchronize();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.root.to_node();
        self.reader.scope = self.xml(i)?.0.scope.clone();
        self.draw_size(i);
        let (p, v, _) = self.reader.draw(&mut self.q, f, n, rels, number(i), true, None);
        self.keep_rows(i, &v);
        Ok((p, v))
    }
    /// The same with the shapes inside groups too, each with the group it is in.
    pub fn draw_every(&mut self, i: usize, f: &mut Fonts) -> R<(Page, Vec<ShapeView>)> {
        self.reader.every = true;
        let r = self.draw(i, f);
        self.reader.every = false;
        r
    }
    /// Only one shape, with what surrounds it: to type without laying out the slide again.
    pub fn draw_shape(&mut self, i: usize, id: u32, f: &mut Fonts) -> R<(Vec<Command>, ShapeView)> {
        self.draw_shape_and_texts(i, id, f).map(|(o, fv, _)| (o, fv))
    }
    /// Same, with the shape's texts as placed on the page (for spell checking).
    pub fn draw_shape_and_texts(&mut self, i: usize, id: u32, f: &mut Fonts) -> R<(Vec<Command>, ShapeView, Vec<layout::PageText>)> {
        self.synchronize();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.root.to_node();
        self.reader.scope = self.xml(i)?.0.scope.clone();
        self.draw_size(i);
        let (p, v, _) = self.reader.draw(&mut self.q, f, n, rels, number(i), true, Some(id));
        self.keep_rows(i, &v);
        let mut fv = v.into_iter().next().ok_or("la forma ya no está")?;
        let o = p.commands.get(fv.commands.0..fv.commands.1).map(|s| s.to_vec()).unwrap_or_default();
        fv.commands = (0, o.len());
        Ok((o, fv, p.texts))
    }
    /// The page of a slide as it is shown.
    pub fn page(&mut self, i: usize, f: &mut Fonts) -> R<Page> {
        self.synchronize();
        let rels = self.rels(i)?;
        let n = self.xml(i)?.0.root.to_node();
        self.draw_size(i);
        Ok(self.reader.draw(&mut self.q, f, n, rels, number(i), false, None).0)
    }

    // ---------- Undo ----------

    /// Saves how everything was before a change. `opened`: typing goes into that body.
    fn step(&mut self, opened: Option<(usize, u32)>) {
        let key = opened.and_then(|(i, c)| Some((self.d(i)?.sid as u64, c)));
        self.undone.clear();
        if let Some(u) = self.done.last_mut().filter(|u| key.is_some() && u.opened == key) {
            (u.id, u.to) = (self.next, None);
            self.next += 1;
            return;
        }
        self.push_step(Step { id: self.next, before: self.state.clone(), opened: key, erased: false, weight: 0, from: self.places.here(), to: None });
        self.next += 1;
        self.forget_old_steps(MAX_WEIGHT);
    }
    fn push_step(&mut self, p: Step) {
        if let Some(u) = self.done.last_mut() {
            u.weight = u.before.weight_without(&p.before);
        }
        self.done.push(p);
    }
    /// Many slides and many steps take room, and so do slides with a lot in them: fewer steps are
    /// kept. In the middle of an operation all are: it may have to be undone.
    fn forget_old_steps(&mut self, most: usize) {
        if self.gathering > 0 {
            return;
        }
        let max = (200_000 / self.state.slides.len().max(1)).clamp(20, 500);
        let mut total: usize = self.done.iter().map(|p| p.weight).sum();
        let old = self.done.iter().enumerate().take_while(|(i, p)| {
            let more = self.done.len() - i > max || total > most && i + 1 < self.done.len();
            total -= p.weight;
            more
        });
        let n = old.count();
        if let Some(p) = self.done.drain(..n).last() {
            self.base = p.id;
        }
    }
    /// Makes a whole change; if it fails, everything stays as it was.
    fn make<T>(&mut self, opened: Option<(usize, u32)>, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let mut out = None;
        self.make_boxed(opened, Box::new(|e| {
            out = Some(f(e)?);
            Ok(())
        }))?;
        out.ok_or_else(Default::default)
    }
    /// One copy of the code for the many changes there are.
    fn make_boxed(&mut self, opened: Option<(usize, u32)>, f: Box<dyn FnOnce(&mut Self) -> R<()> + '_>) -> R<()> {
        if self.whole {
            return f(self);
        }
        let before = self.state.clone();
        #[cfg(test)]
        at_once_tests::COPIES.set(at_once_tests::COPIES.get() + 1);
        let next_version = self.next_version;
        match f(self) {
            // As it was (a dialog accepted untouched): nothing to undo or to save.
            Ok(()) if opened.is_none() && self.inside.is_none() && self.state.same(&before) => {
                self.state = before;
                Ok(())
            }
            Ok(()) => {
                let mut before = before;
                if self.inside.is_some() {
                    let raw = self.raw_state();
                    self.fit_groups(&before);
                    before = raw.unwrap_or(before);
                }
                // Of a group only how it was before the first one counts: thousands of copies of a
                // slide do not fit in memory.
                let from = self.group_from;
                if let Some(u) = self.done.last_mut().filter(|u| from.is_some_and(|n| u.id >= n)) {
                    self.undone.clear();
                    (u.id, u.opened) = (self.next, None);
                    self.next += 1;
                    return Ok(());
                }
                let e = std::mem::replace(&mut self.state, before);
                self.step(opened);
                self.state = e;
                self.forget_old_pictures(MAX_WEIGHT);
                Ok(())
            }
            Err(e) => {
                (self.state, self.next_version) = (before, next_version.max(self.next_version));
                Err(e)
            }
        }
    }
    /// Several changes undone at once.
    pub fn group<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        self.close_group();
        // By their number: how many there are does not change once the oldest ones go.
        let mark = self.next;
        if self.gathering == 0 {
            self.group_from = Some(mark);
        }
        self.gathering += 1;
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self)));
        self.gathering -= 1;
        if self.gathering == 0 {
            self.group_from = None;
        }
        let r = r.unwrap_or_else(|p| std::panic::resume_unwind(p));
        if let (Some(first), Some(last)) = (self.done.iter().position(|p| p.id >= mark), self.done.last().map(|p| p.id)) {
            self.done.truncate(first + 1);
            self.done[first].id = last;
        }
        self.forget_old_steps(MAX_WEIGHT);
        self.forget_old_pictures(MAX_WEIGHT);
        self.close_group();
        r
    }
    /// A group of changes that go all together: if one fails, none is left, so they are not to be
    /// tried one by one. The slide is copied once, however many there are.
    pub fn at_once<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        if self.whole {
            return self.group(f);
        }
        self.group(|e| {
            e.make(None, |e| {
                e.whole = true;
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(e)));
                e.whole = false;
                r.unwrap_or_else(|p| std::panic::resume_unwind(p))
            })
        })
    }
    /// A group that leaves nothing done if it fails.
    pub fn all_or_nothing(&mut self, f: impl FnOnce(&mut Self) -> R<()>) -> R<()> {
        // Among changes that go all together there is no step of its own to undo.
        if self.whole {
            let before = self.state.clone();
            let r = f(self);
            if r.is_err() {
                self.state = before;
            }
            return r;
        }
        let n = self.done.len();
        let last = self.done.last().map(|p| p.id);
        // With its own steps, also in the middle of another one.
        let from = self.group_from.take();
        let r = self.group(f);
        self.group_from = from;
        if r.is_err() && (self.done.len() > n || self.done.last().map(|p| p.id) != last) {
            self.undo(false);
            self.undone.pop();
        }
        r
    }
    /// What was done after `step` is undone with it: a number that goes on changing is one change.
    pub fn join_to(&mut self, step: u64) {
        let Some(k) = self.done.iter().position(|p| p.id == step).filter(|_| self.gathering == 0) else { return };
        let Some(last) = self.done.drain(k + 1..).next_back() else { return };
        (self.done[k].id, self.done[k].to, self.done[k].opened) = (last.id, last.to, None);
    }
    /// Corrects what has just been written before the cursor, in a step of its own. A link that was being written over
    /// goes on being it. Where the cursor is then.
    pub fn correct(&mut self, i: usize, shape: u32, body: u32, (from, until): (BodyPos, BodyPos), s: &str, format: &[TextFormat], cur: BodyPos) -> R<(u32, BodyPos)> {
        let over = self.over_link.is_some_and(|l| (l.0, l.1) == (body, cur));
        self.close_group();
        let (body, _) = self.write(i, shape, body, from, until, s, format)?;
        self.close_group();
        let at = BodyPos { i: (cur.i + s.len()).saturating_sub(until.i - from.i), ..cur };
        self.over_link = over.then_some((body, at, true));
        Ok((body, at))
    }
    pub fn close_group(&mut self) {
        self.over_link = None;
        if let Some(p) = self.done.last_mut() {
            p.opened = None;
        }
    }
    /// The last step that can be undone.
    pub fn last_step(&self) -> Option<u64> {
        self.done.last().map(|p| p.id)
    }
    /// Deletes a shape that was put in at `step` and came to nothing. If all is then as before it,
    /// there is nothing left to undo.
    pub fn take_back(&mut self, i: usize, id: u32, step: Option<u64>) -> R<()> {
        self.delete_shapes(i, &[id])?;
        let at = self.done.iter().position(|p| Some(p.id) == step).filter(|k| self.inside.is_none() && self.state.same(&self.done[*k].before));
        if let Some(p) = at.and_then(|k| self.done.drain(k..).next()) {
            self.state = p.before;
        }
        Ok(())
    }
    pub fn undo(&mut self, redo: bool) -> bool {
        let Some(p) = (if redo { self.undone.pop() } else { self.done.pop() }) else { return false };
        let now = self.raw_state();
        let state = std::mem::replace(&mut self.state, p.before);
        let other = Step { id: p.id, before: now.unwrap_or(state), opened: None, erased: false, weight: 0, from: p.from, to: p.to };
        self.places.went(if redo { &other.to } else { &other.from });
        self.sync_doc();
        self.sync_scope();
        // A step from before the masters were listed has none: they were as in the file.
        self.complete_masters();
        if !Arc::ptr_eq(&other.before.infos, &self.state.infos) {
            self.designs_changed();
        }
        if !Arc::ptr_eq(&other.before.fonts, &self.state.fonts) {
            self.reread_fonts();
        }
        // The step saves the state of the other side and keeps its number.
        if redo {
            self.push_step(other);
        } else {
            self.undone.push(other);
        }
        true
    }
    fn current_id(&self) -> u64 {
        self.done.last().map_or(self.base, |p| p.id)
    }
    pub fn is_modified(&self) -> bool {
        self.current_id() != self.saved
    }
    /// What is in the file is that version, and something may have changed since.
    pub fn mark_saved_at(&mut self, version: u64) {
        self.saved = version;
    }
    pub fn mark_saved(&mut self) {
        self.close_group();
        self.saved = self.current_id();
    }
    /// Changes with every edit (for recovery copies).
    pub fn current_version(&self) -> u64 {
        self.current_id()
    }
    /// Unsaved even without edits (a recovered copy).
    pub fn unsaved(&mut self) {
        self.saved = u64::MAX;
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.done.is_empty(), !self.undone.is_empty())
    }

    /// How many changes can be undone.
    pub fn undo_steps(&self) -> usize {
        self.done.len()
    }

    // ---------- Slides ----------

    fn free_part(&mut self, dir: &str, base: &str, ext: &str) -> String {
        let from = self.free.entry(format!("{dir}/{base}.{ext}")).or_insert(1);
        loop {
            let n = format!("{dir}/{base}{from}.{ext}");
            *from += 1;
            if self.used.insert(key(&n)) {
                return n;
            }
        }
    }
    /// A name for a part that is made when saving, the same one each time for `owner`.
    fn saved_part(&mut self, owner: &str, dir: &str, base: &str, ext: &str) -> String {
        let k = format!("{owner} {base}");
        if let Some(n) = self.named.get(&k) {
            return n.clone();
        }
        // There is one of those in `ppt`, and it has no number.
        let one = format!("{dir}/{base}.{ext}");
        let n = if dir == "ppt" && self.used.insert(key(&one)) { one } else { self.free_part(dir, base, ext) };
        self.named.insert(k, n.clone());
        n
    }
    fn new_rid(&mut self) -> String {
        loop {
            let r = format!("rId{}", self.next_rid);
            self.next_rid += 1;
            if !self.pres_links().ids.contains(&r) {
                return r;
            }
        }
    }
    /// The relationships of the presentation, one for each slide: they are not read again for each.
    fn pres_links(&mut self) -> &PresLinks {
        let len = self.pres_rels.root.children.len();
        if self.pres_links.as_ref().is_some_and(|x| x.len != len) {
            self.pres_links = None;
        }
        self.pres_links.get_or_insert_with(|| {
            #[cfg(test)]
            at_once_tests::COPIES.set(at_once_tests::COPIES.get() + 1);
            PresLinks { len, all: Arc::new(list_rels(&self.pres_rels, dir_of(&self.pres_part))), ids: ooxml::parts::used_ids(&self.pres_rels.root) }
        })
    }
    fn new_slide_xml(&mut self, xml: Tree, rels: Tree, notes: Option<Arc<Tree>>) -> Slide {
        let part = self.free_part("ppt/slides", "slide", "xml");
        let rid = self.new_rid();
        let (sid, show) = (self.next_sid, self.next_version);
        self.next_sid += 1;
        self.next_version += 1;
        Slide { part, sid, rid, x: Some(Box::new((xml, rels))), notes, notes_rels: None, comments: None, equations: None, section: None, size: None, fresh: true, changed: true, show }
    }
    /// Empty slide with a layout, after `following` (or at the beginning). Returns its position.
    pub fn new_slide(&mut self, following: Option<usize>, layout: usize) -> R<usize> {
        let footer = self.footer_around(following);
        self.group(|e| {
            let i = e.bare_slide(following, layout)?;
            e.follow_footer(i, footer)?;
            Ok(i)
        })
    }
    fn bare_slide(&mut self, following: Option<usize>, layout: usize) -> R<usize> {
        // Edited layouts may have other placeholders now.
        if self.state.generation > 0 {
            self.synchronize();
            self.layouts = self.read_layouts();
        }
        let d = self.layouts.get(layout).cloned().or_else(|| self.layouts.first().cloned()).ok_or("la presentación no tiene diseños")?;
        self.make(None, |e| {
            let xml = Tree::read(template::slide(&d.bookmarks).as_bytes()).map_err(err)?;
            let mut rels = empty_rels();
            let i = following.map_or(0, |t| t + 1).min(e.num());
            let mut fresh = e.new_slide_xml(xml, Tree::read(b"<a/>").map_err(err)?, None);
            // As large as the one it goes after.
            fresh.size = e.own_size(e.size_of(following.unwrap_or(0)));
            add_rel(&mut rels, dir_of(&fresh.part), "slideLayout", &d.part, false);
            if let Some(x) = fresh.x.as_deref_mut() {
                x.1 = rels;
            }
            e.state.slides.insert(i, Arc::new(fresh));
            e.settle(i..i + 1, false);
            Ok(i)
        })
    }
    /// Copies a part with its relationships, under another name in the same folder.
    fn copy_part(&mut self, p: &str) -> R<String> {
        self.q.refresh();
        let b = self.q.part(p).map_err(err)?;
        let (dir, name) = p.rsplit_once('/').unwrap_or(("", p));
        let (base, ext) = name.rsplit_once('.').unwrap_or((name, "xml"));
        let base = base.trim_end_matches(|c: char| c.is_ascii_digit());
        let n = self.free_part(dir, base, ext);
        let kind = self.kind_of(p).unwrap_or_else(|| "application/xml".into());
        if let Ok(r) = self.q.part(&rels_path(p)) {
            self.q.set(&rels_path(&n), r);
        }
        self.q.set(&n, b);
        // It shares its workbook: when it is on no slide any more it has to go too.
        if kind.ends_with("drawingml.chart+xml") || kind == ooxml::chart::modern::CONTENT_TYPE {
            self.charts.push(n.clone());
        }
        self.added.push((n.clone(), kind));
        Ok(n)
    }
    fn kind_of(&self, p: &str) -> Option<String> {
        let k = key(p);
        // Those put in since it was opened are not in the list yet.
        if let Some((_, t)) = self.added.iter().rev().find(|a| key(&a.0) == k) {
            return Some(t.clone());
        }
        let ext = k.rsplit('.').next().unwrap_or("");
        let t = &self.kinds.root;
        t.elems().find(|e| e.is("Override") && e.attr("PartName").is_some_and(|n| key(&n) == k)).or_else(|| t.elems().find(|e| e.is("Default") && e.attr("Extension").is_some_and(|x| x.eq_ignore_ascii_case(ext)))).and_then(|e| e.attr("ContentType"))
    }
    /// Relationships of a copy: what cannot be shared between slides is copied.
    /// `dir` is the folder of the original, and `to` that of the copy: other programs do not put them in the same one.
    fn rels_for_copy(&mut self, rels: &Tree, dir: &str, to: &str, c: &mut designs::Copied) -> R<Tree> {
        let mut r = rels.clone();
        let remove: Vec<u32> = r.root.elems().filter(|e| e.attr("Type").is_some_and(|t| t.ends_with("/notesSlide") || comments::is_classic(&t))).map(|e| e.id).collect();
        r.root.children.retain(|h| !matches!(h, Child::E(e) if remove.contains(&e.id)));
        let shared = ["slideLayout", "image", "hyperlink", "media", "video", "audio", "track", "slide", "tags", "vmlDrawing"];
        let mut changes = std::collections::HashMap::new();
        for (id, x) in list_rels(&r, dir) {
            if !x.external && !x.target.is_empty() && !dir.eq_ignore_ascii_case(to) {
                changes.insert(id.clone(), x.target.clone());
            }
            if !x.external && !shared.contains(&x.kind.as_str()) && self.q.exists(&x.target) {
                changes.insert(id, self.copy_once(&x.target, c)?);
            }
        }
        for e in r.root.elems_mut() {
            if let Some(n) = e.attr("Id").and_then(|i| changes.get(&*i)) {
                e.set_attr("Target", &relative(to, n));
            }
        }
        Ok(r)
    }
    pub fn duplicate(&mut self, i: usize) -> R<usize> {
        self.duplicate_within(i, &mut Default::default())
    }
    /// The same, with what was copied before in the same operation.
    fn duplicate_within(&mut self, i: usize, c: &mut designs::Copied) -> R<usize> {
        c.map.clear();
        let done = self.duplicate_with(i, c);
        if done.is_err() {
            self.drop_copied(c);
        }
        done
    }
    fn duplicate_with(&mut self, i: usize, c: &mut designs::Copied) -> R<usize> {
        self.load(i)?;
        let (notes, notes_rels) = self.notes_copy(i).unzip();
        let comments = self.comments_copy(i);
        self.make(None, |e| {
            let d = e.state.slides[i].clone();
            let (mut xml, rels) = d.x.as_deref().cloned().ok_or("sin leer")?;
            xml.scope.clear();
            let mut fresh = e.new_slide_xml(xml, empty_rels(), notes);
            fresh.size = d.size;
            fresh.equations = d.equations.clone();
            fresh.section = d.section.clone();
            fresh.comments = comments;
            let r = e.rels_for_copy(&rels, dir_of(&d.part), dir_of(&fresh.part), c)?;
            if let Some(x) = fresh.x.as_deref_mut() {
                x.1 = r;
            }
            if let Some((r, dir)) = notes_rels {
                fresh.notes_rels = Some(Arc::new(e.rels_for_copy(&r, &dir, NOTES_DIR, c)?));
            }
            e.state.slides.insert(i + 1, Arc::new(fresh));
            Ok(i + 1)
        })
    }
    pub fn delete_slide(&mut self, i: usize) -> R<()> {
        if self.num() <= 1 {
            return Err("una presentación necesita al menos una diapositiva".into());
        }
        self.make(None, |e| {
            e.state.slides.remove(i);
            Ok(())
        })
    }
    pub fn hide(&mut self, i: usize, hidden: bool) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            if hidden {
                x.0.root.set_attr("show", "0");
            } else {
                x.0.root.remove_attr("show");
            }
            Ok(())
        })
    }
    /// Whether what its master and layout have is seen on the slide.
    pub fn shows_master(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| !matches!(x.0.root.attr("showMasterSp").as_deref(), Some("0" | "false")))
    }
    pub fn show_master(&mut self, i: usize, on: bool) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            if on {
                x.0.root.remove_attr("showMasterSp");
            } else {
                x.0.root.set_attr("showMasterSp", "0");
            }
            Ok(())
        })
    }
    /// Moves slide `de` to position `a`.
    pub fn move_slide(&mut self, de: usize, a: usize) -> R<()> {
        if de >= self.num() || de == a {
            return Ok(());
        }
        self.make(None, |e| {
            let d = e.state.slides.remove(de);
            let a = a.min(e.num());
            e.state.slides.insert(a, d);
            e.settle(a..a + 1, a < de);
            Ok(())
        })
    }
    /// Adds a click that brings in (or takes out) these shapes; `None` removes their effects.
    pub fn set_effect(&mut self, i: usize, ids: &[u32], e: Option<(crate::animation::Effect, bool)>) -> R<()> {
        self.make(None, |ed| {
            let x = ed.touch(i)?;
            match e {
                Some((ef, output)) => crate::animation::add(&mut x.0, ids, ef, output),
                None => {
                    crate::animation::remove(&mut x.0, ids);
                    Ok(())
                }
            }
        })
    }
    /// When the last effect of a shape starts.
    pub fn set_start(&mut self, i: usize, id: u32, start: crate::animation::Start) -> R<()> {
        self.make(None, |ed| crate::animation::set_start(&mut ed.touch(i)?.0, id, start))
    }
    pub fn set_transition(&mut self, i: usize, t: Transition) -> R<()> {
        self.make(None, |e| {
            transition::set(&mut e.touch(i)?.0, t);
            Ok(())
        })
    }

    // ---------- Shapes ----------

    fn shape_mut(x: &mut Tree, id: u32) -> R<&mut Elem> {
        // What is changed for the whole slide, such as its layout, is out of the group entered.
        let within = scoped(x).and_then(|t| t.child_at(id));
        let at = within.or_else(|| tree_of(&x.root)?.child_at(id));
        let t = if within.is_some() { scoped_mut(x) } else { tree_mut(&mut x.root) };
        t.and_then(|t| t.at_path_mut(&[at?])).ok_or_else(|| "la forma ya no está".into())
    }
    /// Sets the place of each shape, in points. Works for moving and for resizing.
    pub fn set_boxes(&mut self, i: usize, bboxes: &[(u32, [f32; 4])]) -> R<()> {
        self.free_for(i, bboxes)?;
        let loose = self.let_go(i, bboxes);
        if loose.is_empty() {
            return self.put_boxes(i, bboxes);
        }
        self.at_once(|e| {
            e.unglue(i, &loose)?;
            e.put_boxes(i, bboxes)
        })
    }
    /// The same, also for what is protected.
    fn put_boxes(&mut self, i: usize, bboxes: &[(u32, [f32; 4])]) -> R<()> {
        let sid = self.d(i).map_or(0, |d| d.sid);
        let rows: Vec<Vec<f32>> = bboxes.iter().map(|b| self.drawn_rows.get(&(sid, b.0)).cloned().unwrap_or_default()).collect();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for ((id, c), rows) in bboxes.iter().zip(&rows) {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                zooms::fit_summary(&mut f, *c);
                for s in sites_mut(&mut f) {
                    set_xfrm(&mut x.0, s, *c, &pa);
                    frame::scale_table(s, *c, rows);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            // Connectors glued to what moved follow it.
            stroke::reconnect(&mut x.0);
            Ok(())
        })
    }
    pub fn delete_shapes(&mut self, i: usize, ids: &[u32]) -> R<()> {
        self.free_to_move(i, ids)?;
        self.take_out(i, ids)
    }
    /// The same, also for what is protected: an empty placeholder that something else replaces.
    pub fn take_out(&mut self, i: usize, ids: &[u32]) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let removed = crate::animation::ids_of(t, ids);
            t.children.retain(|h| !matches!(h, Child::E(f) if ids.contains(&f.id)));
            crate::animation::prune(&mut x.0.root, &removed);
            stroke::reconnect(&mut x.0);
            e.forget_charts(i)
        })
    }
    /// To the front or to the back, in the order they are in.
    pub fn z_order(&mut self, i: usize, ids: &[u32], front: bool) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let mut v = vec![];
            t.children.retain(|h| match h {
                Child::E(f) if ids.contains(&f.id) => {
                    v.push(h.clone());
                    false
                }
                _ => true,
            });
            let k = if front {
                t.children.iter().position(|h| matches!(h, Child::E(f) if f.is("extLst"))).unwrap_or(t.children.len())
            } else {
                t.children.iter().position(|h| matches!(h, Child::E(f) if !f.is("nvGrpSpPr") && !f.is("grpSpPr"))).unwrap_or(t.children.len())
            };
            t.children.splice(k..k, v);
            Ok(())
        })
    }
    /// Fill colour (`None`, no fill) or outline colour of the shapes.
    pub fn set_color(&mut self, i: usize, ids: &[u32], shape_outline: bool, c: Option<u32>) -> R<()> {
        self.color_sites(i, ids, &|_| Some(shape_outline), c)
    }
    /// The same, asking of each shape whether it is its outline (`true`), its fill, or neither.
    fn color_sites(&mut self, i: usize, ids: &[u32], which: &dyn Fn(&Elem) -> Option<bool>, c: Option<u32>) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let n = |l: &str| format!("{pa}:{l}");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    if !matches!(s.local(), "sp" | "cxnSp" | "pic") {
                        continue;
                    }
                    let Some(shape_outline) = which(s) else { continue };
                    let pre = s.prefix().to_string();
                    if s.child("spPr").is_none() {
                        let sp = x.0.new(&if pre.is_empty() { "spPr".into() } else { format!("{pre}:spPr") });
                        insert(s, sp, SP_ORDER);
                    }
                    let mut sp = s.child("spPr").cloned().expect("spPr");
                    let fill = match c {
                        Some(c) => text_edit::solid(&mut x.0, &pa, c),
                        None => x.0.new(&n("noFill")),
                    };
                    if shape_outline {
                        if sp.child("ln").is_none() {
                            let mut ln = x.0.new(&n("ln"));
                            ln.set_attr("w", "19050");
                            insert(&mut sp, ln, SPPR_ORDER);
                        }
                        let ln = sp.child_mut("ln").expect("ln");
                        for k in ["noFill", "solidFill", "gradFill", "pattFill"] {
                            ln.remove(k);
                        }
                        insert(ln, fill, LN_ORDER);
                    } else {
                        for k in ["noFill", "solidFill", "gradFill", "pattFill", "grpFill"] {
                            sp.remove(k);
                        }
                        if !s.is("pic") {
                            sp.remove("blipFill");
                        }
                        insert(&mut sp, fill, SPPR_ORDER);
                        s.remove_attr("useBgFill");
                    }
                    *s.child_mut("spPr").expect("spPr") = sp;
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    pub fn copy(&mut self, i: usize, shapes: &[(u32, [f32; 4])]) -> R<Clip> {
        let rels = self.rels(i)?;
        let x = &self.xml(i)?.0;
        let t = scoped(x).ok_or("diapositiva sin formas")?;
        let mut v = vec![];
        let mut text = String::new();
        let mut a = x.clone();
        let pa = a.root.namespace(A).unwrap_or("a".into());
        for (id, bbox) in shapes {
            let Some(f) = t.child_at(*id).and_then(|k| t.at_path(&[k])) else { continue };
            let mut c = f.clone();
            // Any other namespace may not be declared where it goes.
            c.declare_from(&x.root, &[P, A, RNS]);
            // With its place written: on another slide the inherited one would be different.
            for s in sites_mut(&mut c) {
                if matches!(s.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame") && xfrm_of(s).is_none() {
                    set_xfrm(&mut a, s, *bbox, &pa);
                }
            }
            let mut s = String::new();
            text_of(&c, &mut s);
            if !s.trim().is_empty() {
                text += s.trim_end();
                text.push('\n');
            }
            v.push(c);
        }
        if v.is_empty() {
            return Err("no hay nada que copiar".into());
        }
        let c = Clip { shapes: v, rels, text: text.trim_end().to_string() };
        self.keep_for(&c);
        Ok(c)
    }
    /// Pastes copied shapes. Returns the new ones. A title or a content goes in the placeholder for it that
    /// the slide has empty.
    pub fn paste(&mut self, i: usize, r: &Clip) -> R<Vec<u32>> {
        self.load(i)?;
        let inside = i >= MASTER || self.inside_of().is_some();
        let places = if inside { vec![] } else { refill::places(&self.xml(i)?.0.root, &r.shapes) };
        self.paste_in(i, r, places)
    }
    /// The same, but nothing goes in what is empty.
    fn paste_apart(&mut self, i: usize, r: &Clip) -> R<Vec<u32>> {
        self.paste_in(i, r, vec![])
    }
    /// `places`: which child of the slide each one takes the place of, if any.
    fn paste_in(&mut self, i: usize, r: &Clip, places: Vec<Option<usize>>) -> R<Vec<u32>> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.load(i)?;
        // What is not shared between slides is copied first, if these shapes use it: the slide may
        // have more (its notes, comments, the charts of others).
        let mut xml = String::new();
        r.shapes.iter().for_each(|f| f.write(&mut xml));
        let asked = values(&xml);
        let mut copies = std::collections::HashMap::new();
        let mut c = designs::Copied::default();
        for (id, x) in &r.rels {
            if !asked.contains(&*ooxml::tree::escape(id)) {
                continue;
            }
            if !x.external && !["image", "hyperlink", "media", "video", "audio", "track", "slide", "slideLayout"].contains(&x.kind.as_str()) && self.q.exists(&x.target) {
                match self.copy_once(&x.target, &mut c) {
                    Ok(n) => drop(copies.insert(id.clone(), n)),
                    Err(e) => {
                        self.drop_copied(&c);
                        return Err(e);
                    }
                }
            }
        }
        let busy: Vec<(String, Option<String>)> = tree_of(&self.xml(i)?.0.root).into_iter().flat_map(|t| t.elems()).filter_map(placeholder_of).collect();
        // A repeated placeholder stops being one.
        let repeated = |f: &Elem| placeholder_of(f).is_some_and(|m| busy.contains(&m));
        let place = |k: usize| places.get(k).copied().flatten();
        let mut freed: Vec<Elem> = r.shapes.iter().enumerate().filter(|(k, f)| i < MASTER && place(*k).is_none() && repeated(f)).map(|x| x.1.clone()).collect();
        self.on_their_own(i, &mut freed);
        let mut freed = freed.into_iter();
        let inherited = self.inherited_places(i);
        self.make(None, |e| {
            let x = e.touch(i)?;
            let rp = prefix(&mut x.0.root, RNS, "r");
            let mut next = next_cnv(&x.0.root);
            let (mut new_ones, mut filled_ones) = (vec![], vec![]);
            let mut numbers: Vec<(String, String)> = vec![];
            let mut rels = ManyRels::of(&x.1, dir_of(&part));
            let t = scoped(&x.0).ok_or("diapositiva sin formas")?;
            let end = t.children.iter().position(|h| matches!(h, Child::E(f) if f.is("extLst"))).unwrap_or(t.children.len());
            let mut at = end;
            for (k, f) in r.shapes.iter().enumerate() {
                let filled = place(k);
                let freed = if filled.is_none() && repeated(f) { freed.next() } else { None };
                let mut c = x.0.copy(freed.as_ref().unwrap_or(f));
                let mut pending_items = vec![];
                let prefixes = reference_prefixes(&c, &rp);
                c.walk_mut(&mut |el| {
                    if el.is("cNvPr") {
                        numbers.extend(el.attr("id").map(|old| (old, next.to_string())));
                        el.set_attr("id", &next.to_string());
                        next += 1;
                    }
                    pending_items.extend(references(el, &prefixes).into_iter().map(|(n, v)| (el.id, n, v)));
                });
                for (eid, n, v) in pending_items {
                    let Some(rel) = r.rels.get(&v) else { continue };
                    let target = copies.get(&v).unwrap_or(&rel.target).clone();
                    let nid = rels.add(&mut x.1, dir_of(&part), &ooxml::Relationship { target, ..rel.clone() });
                    if let Some(el) = c.find_mut(eid) {
                        el.set_attr(&n, &nid);
                    }
                }
                if let Some(k) = filled {
                    let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
                    let Some(Child::E(empty)) = t.children.get_mut(k) else { return Err("diapositiva sin formas".into()) };
                    let was = c.elems().find_map(|h| h.child("cNvPr")).and_then(|n| n.attr("id"));
                    refill::settle(&mut c, empty);
                    let is = c.elems().find_map(|h| h.child("cNvPr")).and_then(|n| n.attr("id"));
                    // The number it was given is not that of the placeholder, which it has now.
                    if let (Some(was), Some(is)) = (was, is) {
                        numbers.iter_mut().filter(|n| n.1 == was).for_each(|n| n.1.clone_from(&is));
                    }
                    filled_ones.push(c.id);
                    new_ones.push(c.id);
                    *empty = c;
                    continue;
                }
                if repeated(&c) {
                    c.walk_mut(&mut |el| {
                        if el.is("nvPr") {
                            el.remove("ph");
                        }
                    });
                }
                // In a master it stays in its pair: only those of the slides are put in one on saving.
                if i >= MASTER && ooxml::math_run::inside(&c) {
                    c = ooxml::math_run::wrapped(&mut x.0, c, None);
                }
                new_ones.push(c.id);
                let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
                t.children.insert(at.min(t.children.len()), Child::E(c));
                at += 1;
            }
            let loose: Vec<u32> = new_ones.iter().filter(|n| !filled_ones.contains(n)).copied().collect();
            arrange::step_aside(&mut x.0, &loose, &inherited);
            // Connectors copied with what they join, join the copies. What was not copied may not be here, or
            // be something else with its number.
            let mut renamed = std::collections::HashMap::new();
            for (old, new) in numbers {
                renamed.entry(old).or_insert(new);
            }
            for id in &new_ones {
                Self::shape_mut(&mut x.0, *id)?.walk_mut(&mut |el| {
                    let new = |id: &Option<String>| renamed.get(id.as_ref()?).cloned();
                    el.children.retain_mut(|h| match h {
                        Child::E(u) if matches!(u.local(), "stCxn" | "endCxn") => new(&u.attr("id")).map(|n| u.set_attr("id", &n)).is_some(),
                        _ => true,
                    });
                    if let Some(v) = Some(&*el).filter(|e| e.is("odf")).and_then(|e| e.attr("ends")) {
                        let new = v.split(',').map(|e| e.split_once(':').and_then(|(id, k)| Some(format!("{}:{k}", new(&Some(id.to_string()))?))).unwrap_or_default());
                        el.set_attr("ends", &new.collect::<Vec<_>>().join(","));
                    }
                });
            }
            Ok(new_ones)
        })
    }
    /// Inserts a shape made from its own XML in front. Returns its identifier.
    fn put(&mut self, i: usize, make: impl FnOnce(&str, &str, &str, u32) -> String) -> R<u32> {
        let active = self.drawn_on();
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pp = x.0.root.prefix().to_string();
            let pa = prefix(&mut x.0.root, A, "a");
            let rp = prefix(&mut x.0.root, RNS, "r");
            let n = next_cnv(&x.0.root);
            let s = make(&pp, &pa, &rp, n);
            let mut f = x.0.from_text(&s);
            layers::assign(&mut x.0, &mut f, &pp, active.as_deref());
            let id = f.id;
            let t = scoped_mut(&mut x.0).ok_or("diapositiva sin formas")?;
            let k = t.children.iter().position(|h| matches!(h, Child::E(f) if f.is("extLst"))).unwrap_or(t.children.len());
            t.children.insert(k, Child::E(f));
            Ok(id)
        })
    }
    pub fn insert_text_box(&mut self, i: usize, c: [f32; 4]) -> R<u32> {
        let lang = crate::text_language();
        let xf = xfrm_xml(c);
        self.put_usual(i, Kind::Text, |e| e.put(i, |p, a, _, n| {
            let called = ooxml::word("Cuadro de texto");
            format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{called} {n}\"/><{p}:cNvSpPr txBox=\"1\"/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom><{a}:noFill/></{p}:spPr><{p}:txBody><{a}:bodyPr wrap=\"square\" rtlCol=\"0\"><{a}:spAutoFit/></{a}:bodyPr><{a}:lstStyle/><{a}:p><{a}:endParaRPr lang=\"{lang}\" dirty=\"0\"/></{a}:p></{p}:txBody></{p}:sp>", xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:")))
        }))
    }
    /// `k` is the position in `SHAPES`.
    pub fn insert_shape(&mut self, i: usize, k: usize, c: [f32; 4]) -> R<u32> {
        let lang = crate::text_language();
        let (name, geo) = SHAPES[k.min(SHAPES.len() - 1)];
        let name = ooxml::word(name);
        let line = matches!(geo, "line" | "straightConnector1");
        let c = if line { [c[0], c[1] + c[3] / 2., c[2], 0.] } else { c };
        let xf = xfrm_xml(c);
        self.put_usual(i, if line { Kind::Line } else { Kind::Shape }, |e| e.put(i, |p, a, _, n| {
            let xf = xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:"));
            let style = |ln: u32, fill: u32, letter: &str| format!("<{p}:style><{a}:lnRef idx=\"{ln}\"><{a}:schemeClr val=\"accent1\">{}</{a}:schemeClr></{a}:lnRef><{a}:fillRef idx=\"{fill}\"><{a}:schemeClr val=\"accent1\"/></{a}:fillRef><{a}:effectRef idx=\"0\"><{a}:schemeClr val=\"accent1\"/></{a}:effectRef><{a}:fontRef idx=\"minor\"><{a}:schemeClr val=\"{letter}\"/></{a}:fontRef></{p}:style>", if ln == 2 { format!("<{a}:shade val=\"50000\"/>") } else { String::new() });
            if line {
                let arrowhead = if geo == "straightConnector1" { format!("<{a}:ln w=\"19050\"><{a}:tailEnd type=\"triangle\"/></{a}:ln>") } else { format!("<{a}:ln w=\"19050\"/>") };
                format!("<{p}:cxnSp><{p}:nvCxnSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvCxnSpPr/><{p}:nvPr/></{p}:nvCxnSpPr><{p}:spPr>{xf}<{a}:prstGeom prst=\"{geo}\"><{a}:avLst/></{a}:prstGeom>{arrowhead}</{p}:spPr>{}</{p}:cxnSp>", style(1, 0, "tx1"))
            } else {
                format!("<{p}:sp><{p}:nvSpPr><{p}:cNvPr id=\"{n}\" name=\"{name} {n}\"/><{p}:cNvSpPr/><{p}:nvPr/></{p}:nvSpPr><{p}:spPr>{xf}<{a}:prstGeom prst=\"{geo}\"><{a}:avLst/></{a}:prstGeom></{p}:spPr>{}<{p}:txBody><{a}:bodyPr rtlCol=\"0\" anchor=\"ctr\"/><{a}:lstStyle/><{a}:p><{a}:pPr algn=\"ctr\"/><{a}:endParaRPr lang=\"{lang}\" dirty=\"0\"/></{a}:p></{p}:txBody></{p}:sp>", style(2, 1, "lt1"))
            }
        }))
    }
    /// Centred image, no larger than two thirds of the slide.
    pub fn insert_image(&mut self, i: usize, b: Vec<u8>, ext: &str, w: u32, h: u32) -> R<u32> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        let ext = if ext == "jpeg" { "jpg" } else { ext };
        let media = self.free_part("ppt/media", "imagen", ext);
        let kind = if ext == "jpg" { "image/jpeg".to_string() } else { format!("image/{ext}") };
        self.q.set(&media, b);
        self.added.push((media.clone(), kind));
        let (sw, sh) = self.size_of(i);
        let (aw, ah) = (w.max(1) as f32 * 0.75, h.max(1) as f32 * 0.75);
        let k = (sw * 2. / 3. / aw).min(sh * 2. / 3. / ah).min(1.);
        let (cw, ch) = (aw * k, ah * k);
        let xf = xfrm_xml([(sw - cw) / 2., (sh - ch) / 2., cw, ch]);
        self.load(i)?;
        // The relationship and the image are undone together.
        self.group(|e| {
            let rid = e.make(None, |e| Ok(add_rel(&mut e.touch(i)?.1, dir_of(&part), "image", &media, false)))?;
            e.put(i, |p, a, r, n| {
                let xf = xf.replace("<a:", &format!("<{a}:")).replace("</a:", &format!("</{a}:"));
                let called = ooxml::word("Imagen");
                format!("<{p}:pic><{p}:nvPicPr><{p}:cNvPr id=\"{n}\" name=\"{called} {n}\"/><{p}:cNvPicPr><{a}:picLocks noChangeAspect=\"1\"/></{p}:cNvPicPr><{p}:nvPr/></{p}:nvPicPr><{p}:blipFill><{a}:blip {r}:embed=\"{rid}\"/><{a}:stretch><{a}:fillRect/></{a}:stretch></{p}:blipFill><{p}:spPr>{xf}<{a}:prstGeom prst=\"rect\"><{a}:avLst/></{a}:prstGeom></{p}:spPr></{p}:pic>")
            })
        })
    }

    // ---------- Text ----------

    /// Text body of a shape; created if it has none.
    fn body(x: &mut Tree, shape: u32, body: u32) -> R<u32> {
        let lang = crate::text_language();
        if body != 0 && x.root.find(shape).and_then(|s| s.find(body)).or_else(|| x.root.find(body)).is_some_and(|c| c.is("txBody")) {
            return Ok(body);
        }
        let pa = prefix(&mut x.root, A, "a");
        let f = Self::shape_mut(x, shape)?;
        if f.is("cxnSp") && glue::attr(f, "measure").is_none() {
            label::write_on(x, shape, &pa)?;
        }
        let f = Self::shape_mut(x, shape)?;
        if !f.is("sp") {
            return Err("en esta forma no se puede escribir".into());
        }
        if let Some(t) = f.child("txBody") {
            return Ok(t.id);
        }
        let label = if label::is_connector(f) { label::BODY } else { "" };
        let pre = f.prefix().to_string();
        let s = format!("<{pre}:txBody><{pa}:bodyPr{label} rtlCol=\"0\" anchor=\"ctr\"/><{pa}:lstStyle/><{pa}:p><{pa}:pPr algn=\"ctr\"/><{pa}:endParaRPr lang=\"{lang}\" dirty=\"0\"/></{pa}:p></{pre}:txBody>");
        let t = x.from_text(&s);
        let id = t.id;
        let f = Self::shape_mut(x, shape)?;
        insert(f, t, SP_ORDER);
        Ok(id)
    }
    /// Changes the text of a shape. Returns the body (which may be new) and whatever `op` gives.
    pub fn text<T>(&mut self, i: usize, shape: u32, body: u32, typed: bool, op: impl FnOnce(&mut Tree, &mut Elem, &str) -> T) -> R<(u32, T)> {
        self.text_with(i, shape, body, typed, |a, _, t, p| op(a, t, p))
    }
    /// The same with the relationships of the slide, the second of what `op` gets.
    fn text_with<T>(&mut self, i: usize, shape: u32, body: u32, typed: bool, op: impl FnOnce(&mut Tree, &mut Tree, &mut Elem, &str) -> T) -> R<(u32, T)> {
        self.load(i)?;
        let opened = (typed && body != 0).then_some((i, body));
        self.make(opened, |e| {
            let before = e.body_of_pdf(i, shape, body);
            let x = e.touch(i)?;
            let c = Self::body(&mut x.0, shape, body)?;
            let rels = &mut x.1;
            let r = text_edit::with_body_of(&mut x.0, shape, c, |a, t, p| op(a, rels, t, p)).ok_or("el texto ya no está")?;
            if let Ok(f) = Self::shape_mut(&mut x.0, shape) {
                if label::is_connector(f) {
                    label::place(f);
                }
            }
            e.complete_fonts(i, shape, c, before);
            Ok((c, r))
        })
    }
    pub fn write(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, s: &str, format: &[TextFormat]) -> R<(u32, BodyPos)> {
        let few = !s.contains('\n') && s.chars().count() <= 2;
        if self.erasing() {
            let over = self.over_link;
            self.close_group();
            self.over_link = over;
        }
        let mark = self.next;
        let key = self.d(i).map(|d| (d.sid as u64, body));
        // A link that was chosen and is being written over goes on being it.
        let over_link = few && from == until && format.is_empty() && self.over_link.is_some_and(|(b, at, fixed)| (b, at) == (body, from) && (fixed || self.done.last().is_some_and(|u| u.opened.is_some() && u.opened == key)));
        let (body, (end, in_it)) = self.text(i, shape, body, few && from == until, |a, t, p| {
            let end = if over_link {
                text_edit::write_in_link(a, t, from, s, p)
            } else if from != until {
                text_edit::replace(a, t, from, until, s, format, p)
            } else {
                text_edit::write(a, t, from, s, format, p)
            };
            (end, (over_link || few && from != until) && text_edit::ends_link(t, end))
        })?;
        let r = (body, end);
        self.over_link = in_it.then_some((r.0, r.1, false));
        // The letter that takes the place of what was selected is undone with those after it.
        if few && from != until && self.gathering == 0 {
            let key = self.d(i).map(|d| (d.sid as u64, r.0));
            if let Some(u) = self.done.last_mut().filter(|u| u.id >= mark) {
                u.opened = key;
            }
        }
        Ok(r)
    }
    pub fn delete_text(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos) -> R<(u32, BodyPos)> {
        // A word, or what was being typed: undoing it brings back only that.
        let letter = from.p == until.p && until.i.abs_diff(from.i) <= char::MAX.len_utf8();
        let over = letter && self.over_link.is_some_and(|l| (l.0, l.1) == (body, until));
        if !letter || !self.erasing() {
            self.close_group();
        }
        let mark = self.next;
        let r = self.text(i, shape, body, letter, |a, t, p| {
            let end = text_edit::delete(a, t, from, until, p);
            (end, over && text_edit::ends_link(t, end))
        });
        let r = r.map(|(b, (end, in_it))| {
            // What is typed next goes on in the link that was being written over.
            self.over_link = in_it.then_some((b, end, true));
            (b, end)
        });
        if let Some(u) = self.done.last_mut().filter(|u| u.id >= mark) {
            u.erased = letter;
        }
        r
    }
    fn erasing(&self) -> bool {
        self.done.last().is_some_and(|u| u.erased)
    }
    pub fn split(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos) -> R<(u32, BodyPos)> {
        self.text(i, shape, body, false, |a, t, p| {
            let d = text_edit::delete(a, t, from, until, p);
            text_edit::split(a, t, d, p)
        })
    }
    /// A line break without a new paragraph.
    pub fn line_break(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos) -> R<(u32, BodyPos)> {
        self.text(i, shape, body, false, |a, t, p| {
            let d = text_edit::delete(a, t, from, until, p);
            text_edit::line_break(a, t, d, p)
        })
    }
    pub fn format_value(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, f: &TextFormat) -> R<u32> {
        self.text(i, shape, body, false, |a, t, p| text_edit::format_value(a, t, from, until, f, p)).map(|r| r.0)
    }
    /// Several formats of the same letters.
    pub fn format_values(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, v: &[TextFormat]) -> R<u32> {
        let own = |e: &mut Self| e.text(i, shape, body, false, |a, t, p| v.iter().for_each(|f| text_edit::format_value(a, t, from, until, f, p))).map(|r| r.0);
        if i < MASTER {
            return own(self);
        }
        self.at_once(|e| {
            let c = own(e)?;
            e.inherited_letters(i, shape, c, from.p.min(until.p), from.p.max(until.p), v)?;
            Ok(c)
        })
    }
    /// Its own formats for each piece of a text, in order.
    pub fn format_pieces(&mut self, i: usize, shape: u32, body: u32, v: &[(BodyPos, BodyPos, Vec<TextFormat>)]) -> R<u32> {
        let own = |e: &mut Self| e.text(i, shape, body, false, |a, t, p| text_edit::format_pieces(a, t, v, p)).map(|r| r.0);
        if i < MASTER {
            return own(self);
        }
        self.at_once(|e| {
            let c = own(e)?;
            // The level is as the first letters of its paragraph.
            let mut last = None;
            for (a, _, f) in v.iter().filter(|x| last.replace(x.0.p) != Some(x.0.p)) {
                e.inherited_letters(i, shape, c, a.p, a.p, f)?;
            }
            Ok(c)
        })
    }
    /// Changes the case of some letters. Returns the body and where they end now.
    pub fn letter_case(&mut self, i: usize, shape: u32, body: u32, from: BodyPos, until: BodyPos, case: document::edit::LetterCase) -> R<(u32, BodyPos)> {
        self.text(i, shape, body, false, |_, t, _| text_edit::letter_case(t, from, until, &|t, a, b| case.apply(t, a, b)))
    }
    /// Whether a shape is the title of its slide.
    pub fn is_title(&mut self, i: usize, shape: u32) -> bool {
        let title = |e: &Elem| placeholder_of(e).is_some_and(|p| matches!(p.0.as_str(), "title" | "ctrTitle"));
        self.xml(i).is_ok_and(|x| x.0.root.find(shape).is_some_and(title))
    }
    /// `current`: level and bullet shown now in each paragraph of the range.
    pub fn paragraphs(&mut self, i: usize, shape: u32, body: u32, from: usize, until: usize, f: ParaFormat, current: &[(usize, u8)]) -> R<u32> {
        // A title has no levels: those of its style are for nothing, and its text would lose its look.
        if matches!(f, ParaFormat::Level(_)) {
            self.load(i)?;
            if self.is_title(i, shape) {
                return Ok(body);
            }
        }
        let own = |e: &mut Self| e.text(i, shape, body, false, |a, t, p| text_edit::paragraphs_with(a, t, from, until, f.clone(), current, p)).map(|r| r.0);
        if i < MASTER {
            return own(self);
        }
        self.at_once(|e| {
            let c = own(e)?;
            e.inherited_paragraphs(i, shape, c, from.min(until), from.max(until), &f, current)?;
            Ok(c)
        })
    }
    /// Text between two positions of a body.
    pub fn text_between(&mut self, i: usize, body: u32, from: BodyPos, until: BodyPos) -> String {
        self.xml(i).ok().and_then(|x| x.0.root.find(body)).map_or(String::new(), |t| crate::equation::told(t, from, until))
    }
    /// Text of each paragraph of a body, if it is still there.
    pub fn lines_of(&mut self, i: usize, body: u32) -> Option<Vec<String>> {
        let x = self.xml(i).ok()?;
        Some(x.0.root.find(body)?.elems().filter(|e| e.is("p")).map(text_edit::logical).collect())
    }
    /// Paragraphs and the length of each.
    pub fn long(&mut self, i: usize, body: u32) -> Vec<usize> {
        let Some(t) = self.xml(i).ok().and_then(|x| x.0.root.find(body)) else { return vec![0] };
        (0..text_edit::para_count(t).max(1)).map(|p| text_edit::len(t, p)).collect()
    }
    pub fn logical(&mut self, i: usize, body: u32, p: usize) -> String {
        self.xml(i).ok().and_then(|x| x.0.root.find(body)).and_then(|t| t.elems().filter(|e| e.is("p")).nth(p)).map(text_edit::logical).unwrap_or_default()
    }

    // ---------- Save ----------

    /// Takes out of the package what the last save put in it: what is read from now on is the
    /// original again (undoing goes back to it).
    fn clean_up(&mut self) {
        for n in std::mem::take(&mut self.written) {
            match self.en_memoria.get(&key(&n)) {
                Some(c) => self.q.changes.insert(key(&n), c.clone()),
                None => self.q.changes.remove(&key(&n)),
            };
        }
    }
    /// Another editor with the same to save, for doing it in another thread while this one goes on
    /// changing: they share the slides. It cannot undo. `None` if it cannot be made.
    /// Every field is written here: of a new one it has to be decided whether what is saved needs it.
    pub fn fork(&self) -> Option<Editor> {
        // What was read to draw is not needed.
        let reader = Reader { width: self.reader.width, height: self.reader.height, first: self.reader.first, total: self.reader.total, layers: self.reader.layers.clone(), ..Default::default() };
        Some(Editor {
            q: self.q.fork()?,
            note_texts: Default::default(),
            unchecked: false,
            art_said: Default::default(),
            notes_look: None,
            reader,
            active_layer: self.active_layer.clone(),
            own_sizes: self.own_sizes,
            inside: None,
            pres_part: self.pres_part.clone(),
            pres: self.pres.clone(),
            pres_rels: self.pres_rels.clone(),
            pres_links: None,
            kinds: self.kinds.clone(),
            state: self.state.clone(),
            done: vec![],
            over_link: None,
            gathering: 0,
            group_from: None,
            whole: self.whole,
            undone: vec![],
            places: Default::default(),
            next: self.next,
            base: self.base,
            names_version: self.names_version,
            read: self.read,
            read_says: self.read_says,
            names_changed: self.names_changed,
            saved: self.saved,
            next_version: self.next_version,
            next_sid: self.next_sid,
            next_rid: self.next_rid,
            layouts: self.layouts.clone(),
            added: self.added.clone(),
            font_parts: self.font_parts.clone(),
            charts: self.charts.clone(),
            copied_parts: Default::default(),
            used: self.used.clone(),
            chart_names: self.chart_names.clone(),
            free: self.free.clone(),
            named: self.named.clone(),
            written: self.written.clone(),
            en_memoria: self.en_memoria.clone(),
            originals: self.originals.clone(),
            master_info: self.master_info.clone(),
            parsed_masters: self.parsed_masters,
            design_parts: self.design_parts.clone(),
            leads_nowhere: self.leads_nowhere,
            out_of_order: self.out_of_order.clone(),
            fonts_left: self.fonts_left,
            links_left: self.links_left,
            drawings_left: self.drawings_left,
            shapes_left: self.shapes_left,
            copy: None,
            in_between: self.in_between,
            says_gone: self.says_gone,
            next_master: self.next_master,
            sync_state: self.sync_state.clone(),
            previous: self.previous.clone(),
            show_file: self.show_file.clone(),
            comments_read: self.comments_read.clone(),
            stand_in: Default::default(),
            drawn_rows: Default::default(),
            equation_pictures: self.equation_pictures.clone(),
        })
    }
    /// The whole presentation, checked before it is accepted.
    pub fn bytes(&mut self) -> R<Vec<u8>> {
        self.unchecked = false;
        // In the tests, whatever is saved has to be the same from another thread.
        #[cfg(test)]
        let other = self.fork().map(|mut e| e.made());
        let b = self.made();
        #[cfg(test)]
        assert!(other.is_none_or(|o| o == b), "another file from a fork");
        b
    }
    /// The same for a copy to be recovered, or of what cannot be saved: it is better than none though it does not
    /// have every slide, if it can be opened.
    pub fn copy_bytes(&mut self) -> R<Vec<u8>> {
        self.unchecked = true;
        let b = self.made();
        self.unchecked = false;
        let b = Arc::new(b?);
        Editor::from_package(Package::from_shared(b.clone()).map_err(err)?)?;
        Ok(Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
    }
    /// Breaks a slide that has been changed, for the tests of whoever saves: there should be no other way to have a
    /// file that is not right.
    #[doc(hidden)]
    pub fn spoil(&mut self, i: usize) {
        if let Some(x) = &mut Arc::make_mut(&mut self.state.slides[i]).x {
            x.0.root = x.0.from_text("<p:other/>");
        }
    }
    fn made(&mut self) -> R<Vec<u8>> {
        self.note_texts.clear();
        self.art_said.clear();
        self.q.refresh();
        self.clean_up();
        // Edited masters, layouts and themes are already in the package, as they are drawn.
        self.synchronize();
        self.load_out_of_order()?;
        let mut written: Vec<String> = vec![];
        let mut pres = self.pres.clone();
        self.apply_doc(&mut pres);
        let mut pres_rels = self.pres_rels.clone();
        let mut kinds = self.kinds.clone();
        let pp = pres.root.prefix().to_string();
        let rp = pres.root.namespace(RNS).unwrap_or_else(|| prefix(&mut pres.root, RNS, "r"));
        let pdir = dir_of(&self.pres_part).to_string();
        let current: HashSet<String> = self.state.slides.iter().map(|d| key(&d.part)).collect();
        let mut new_ct: Vec<(String, String)> = self.added.clone();
        let mut deleted: Vec<String> = vec![];
        self.load_dead_links()?;
        let (mut authors, mut people) = (None, None);
        // Slides that are no longer there, with their notes and comments.
        for p in self.originals.clone() {
            if current.contains(&key(&p)) {
                continue;
            }
            let own: Vec<String> = self.q.relationships(&p).into_values().filter(|r| matches!(r.kind.as_str(), "notesSlide" | "comments") && !r.external).map(|r| r.target).collect();
            for n in [p.clone()].into_iter().chain(own) {
                deleted.push(n.clone());
                self.q.delete(&n);
                written.push(n.clone());
                if self.q.exists(&rels_path(&n)) {
                    self.q.delete(&rels_path(&n));
                    written.push(rels_path(&n));
                }
            }
        }
        self.write_designs(&mut pres, &mut pres_rels);
        let mut orphans = self.orphan_designs();
        orphans.extend(self.orphan_fonts());
        // Relationships of the presentation: deleted ones out, new ones in.
        let rels_p = list_rels(&pres_rels, &pdir);
        let known: HashSet<String> = self.originals.iter().map(|p| key(p)).collect();
        let remove: Vec<String> = rels_p.iter().filter(|(_, r)| r.kind == "slide" && !current.contains(&key(&r.target)) && known.contains(&key(&r.target))).map(|r| r.0.clone()).collect();
        pres_rels.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Id").is_some_and(|i| remove.contains(&i))));
        // Before anything else takes their identifiers.
        for d in self.state.slides.iter().filter(|d| d.fresh) {
            let mut e = pres_rels.new(&{
                let pre = pres_rels.root.prefix();
                if pre.is_empty() { "Relationship".to_string() } else { format!("{pre}:Relationship") }
            });
            e.set_attr("Id", &d.rid);
            e.set_attr("Type", &format!("{REL}/slide"));
            e.set_attr("Target", &relative(&pdir, &d.part));
            pres_rels.root.children.push(Child::E(e));
            new_ct.push((d.part.clone(), CT_SLIDE.into()));
        }
        self.write_fonts(&mut pres, &mut pres_rels);
        // Notes master, if new notes are needed and there is none.
        let new_notes = self.state.slides.iter().any(|d| d.notes.is_some()) || self.state.notes_master.is_some();
        let mut notes_master = rels_p.values().find(|r| r.kind == "notesMaster").map(|r| r.target.clone());
        if new_notes && notes_master.is_none() {
            let pn = self.saved_part("", "ppt/notesMasters", "notesMaster", "xml");
            let tn = self.saved_part("", "ppt/theme", "theme", "xml");
            put(&mut self.q, &mut written, &pn, template::notes_master().into_bytes());
            put(&mut self.q, &mut written, &tn, template::notes_theme().into_bytes());
            put(&mut self.q, &mut written, &rels_path(&pn), template::rels(&[("rId1", "theme", &relative(dir_of(&pn), &tn))]).into_bytes());
            new_ct.push((pn.clone(), CT_NOTES_MASTER.into()));
            new_ct.push((tn, CT_THEME.into()));
            let rid = add_rel(&mut pres_rels, &pdir, "notesMaster", &pn, false);
            let mut l = pres.new(&format!("{pp}:notesMasterIdLst"));
            let mut m = pres.new(&format!("{pp}:notesMasterId"));
            m.set_attr(&format!("{rp}:id"), &rid);
            l.children.push(Child::E(m));
            insert(&mut pres.root, l, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
            notes_master = Some(pn);
        }
        if let (Some(t), Some(p)) = (&self.state.notes_master, &notes_master) {
            put(&mut self.q, &mut written, p, t.write());
        }
        if let Some(t) = self.state.handout_master.clone() {
            let part = rels_p.values().find(|r| r.kind == "handoutMaster").map(|r| r.target.clone()).unwrap_or_else(|| {
                let pn = self.saved_part("", "ppt/handoutMasters", "handoutMaster", "xml");
                let tn = self.saved_part("", "ppt/theme", "theme", "xml");
                put(&mut self.q, &mut written, &tn, template::notes_theme().into_bytes());
                put(&mut self.q, &mut written, &rels_path(&pn), template::rels(&[("rId1", "theme", &relative(dir_of(&pn), &tn))]).into_bytes());
                new_ct.push((pn.clone(), CT_HANDOUT_MASTER.into()));
                new_ct.push((tn, CT_THEME.into()));
                let rid = add_rel(&mut pres_rels, &pdir, "handoutMaster", &pn, false);
                let l = pres.from_text(&format!("<{pp}:handoutMasterIdLst><{pp}:handoutMasterId {rp}:id=\"{rid}\"/></{pp}:handoutMasterIdLst>"));
                insert(&mut pres.root, l, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz", "smartTags", "embeddedFontLst", "custShowLst", "photoAlbum", "custDataLst", "kinsoku", "defaultTextStyle", "modifyVerifier", "extLst"]);
                pn
            });
            put(&mut self.q, &mut written, &part, t.write());
        }
        // The list of slides, in order.
        let mut list = pres.new(&format!("{pp}:sldIdLst"));
        let document = self.sizes();
        let (places, named) = self.zoom_places();
        for (i, d) in self.state.slides.clone().into_iter().enumerate() {
            // `set_attr` would confuse `id` with `r:id`.
            let s = pres.from_text(&format!("<{pp}:sldId id=\"{}\" {rp}:id=\"{}\">{}</{pp}:sldId>", d.sid, d.rid, self.size_ext(&d, &pp, document)));
            list.children.push(Child::E(s));
            let Some((xml, rels)) = d.x.as_deref() else { continue };
            let mut rels = rels.clone();
            let mut xml = std::borrow::Cow::Borrowed(xml);
            if let Some(x) = zooms::settle(&xml, &mut rels, dir_of(&d.part), &places, &named) {
                xml = std::borrow::Cow::Owned(x);
            }
            let gone = !self.says_gone && list_rels(&rels, dir_of(&d.part)).values().any(|r| r.kind == "slide" && !r.external && !current.contains(&key(&r.target))) && links::drop_dead_links(xml.to_mut(), &mut rels, dir_of(&d.part), &current);
            if let Some(c) = &d.comments {
                self.write_comments(&d.part, c, &mut rels, &mut authors, &mut pres_rels, &mut new_ct, &mut written, &mut deleted)?;
                self.write_conversations(&d, c, &mut xml, &mut rels, &mut people, &mut pres_rels, &mut new_ct, &mut written, &mut deleted)?;
            }
            if let Some(tree) = &d.notes {
                let dir = dir_of(&d.part).to_string();
                let existing = list_rels(&rels, &dir).into_values().find(|r| r.kind == "notesSlide").map(|r| r.target).filter(|n| self.q.exists(n) && !deleted.contains(n));
                match existing {
                    Some(n) => put(&mut self.q, &mut written, &n, tree.write()),
                    None => {
                        let n = self.saved_part(&d.part, NOTES_DIR, "notesSlide", "xml");
                        put(&mut self.q, &mut written, &n, tree.write());
                        let pn = notes_master.clone().ok_or("falta el patrón de notas")?;
                        let nd = dir_of(&n).to_string();
                        let own = match d.notes_rels.as_deref().cloned() {
                            Some(mut r) => {
                                add_rel(&mut r, &nd, "notesMaster", &pn, false);
                                add_rel(&mut r, &nd, "slide", &d.part, false);
                                r.write()
                            }
                            None => template::rels(&[("rId1", "notesMaster", &relative(&nd, &pn)), ("rId2", "slide", &relative(&nd, &d.part))]).into_bytes(),
                        };
                        put(&mut self.q, &mut written, &rels_path(&n), own);
                        new_ct.push((n.clone(), CT_NOTES.into()));
                        add_rel(&mut rels, &dir, "notesSlide", &n, false);
                    }
                }
            }
            if d.changed || d.fresh || d.notes.is_some() || d.comments.is_some() || gone {
                self.write_equations(i, &d, &mut xml, &mut rels, &mut new_ct, &mut written)?;
                put(&mut self.q, &mut written, &d.part, xml.write());
                put(&mut self.q, &mut written, &rels_path(&d.part), rels.write());
            }
        }
        for (p, a) in authors.into_iter().chain(people) {
            put(&mut self.q, &mut written, &p, a.write());
        }
        pres.root.remove("sldIdLst");
        if !list.children.is_empty() {
            insert(&mut pres.root, list, &["sldMasterIdLst", "notesMasterIdLst", "handoutMasterIdLst", "sldIdLst", "sldSz", "notesSz"]);
        }
        self.write_sections(&mut pres);
        self.write_show(&mut pres, &mut pres_rels, &mut new_ct, &mut written)?;
        self.write_table_styles(&mut pres_rels, &mut new_ct, &mut written)?;
        // Content types.
        let tp = kinds.root.prefix().to_string();
        let name = |l: &str| if tp.is_empty() { l.to_string() } else { format!("{tp}:{l}") };
        let outside: HashSet<String> = deleted.iter().chain(&orphans).map(|b| key(b)).collect();
        kinds.root.children.retain(|h| !matches!(h, Child::E(e) if e.is("Override") && e.attr("PartName").is_some_and(|n| outside.contains(&key(&n)))));
        // Every picture there has been is here: the list is looked at once, not for each.
        let by_ext: HashSet<(String, String)> = kinds.root.elems().filter(|e| e.is("Default")).filter_map(|e| Some((e.attr("Extension")?.to_ascii_lowercase(), e.attr("ContentType")?))).collect();
        let mut own: HashSet<String> = kinds.root.elems().filter(|e| e.is("Override")).filter_map(|e| Some(key(&e.attr("PartName")?))).collect();
        for (p, t) in new_ct {
            if outside.contains(&key(&p)) {
                continue;
            }
            let ext = p.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            if !by_ext.contains(&(ext, t.clone())) && own.insert(key(&p)) {
                let mut e = kinds.new(&name("Override"));
                e.set_attr("PartName", &format!("/{p}"));
                e.set_attr("ContentType", &t);
                kinds.root.children.push(Child::E(e));
            }
        }
        let pres_part = self.pres_part.clone();
        put(&mut self.q, &mut written, &pres_part, pres.write());
        put(&mut self.q, &mut written, &rels_path(&pres_part), pres_rels.write());
        put(&mut self.q, &mut written, "[Content_Types].xml", kinds.write());
        self.written = written;
        let had = self.without_old_charts();
        // Masters no longer in the list stay out of the file, but undoing may ask for them.
        let mut aside = vec![];
        for n in orphans.iter().flat_map(|p| [p.clone(), rels_path(p)]) {
            aside.push((key(&n), self.q.changes.get(&key(&n)).cloned()));
            self.q.delete(&n);
        }
        if !self.says_gone && (!deleted.is_empty() || self.leads_nowhere) {
            self.without_dead_links(&current, &mut aside);
        }
        self.say_fields(&mut aside);
        // If the list cannot be put right, the file is as good as it was.
        let _ = ooxml::untyped::say_types(&mut self.q);
        let b = self.q.write_linked().map_err(err);
        for (n, before) in aside {
            match before {
                Some(c) => self.q.changes.insert(n, c),
                None => self.q.changes.remove(&n),
            };
        }
        self.clean_up();
        self.restore_charts(had);
        let b = Arc::new(b?);
        if !self.unchecked {
            self.check(&b)?;
        }
        if let Some(b) = slide_names::in_order(&b) {
            return Ok(b);
        }
        Ok(Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
    }
    /// Reads back what was written: the slide list must come out the same and each slide must read.
    fn check(&self, b: &Arc<Vec<u8>>) -> R<()> {
        let bad = || "al comprobar el archivo no salía lo mismo; no se ha tocado el original".to_string();
        let bad_in = |i: usize| format!("al comprobar el archivo no salía lo mismo en la diapositiva {}; no se ha guardado nada", i + 1);
        let mut q = Package::from_shared(b.clone()).map_err(err)?;
        let p = q.primary().map_err(err)?;
        let x = q.xml(&p).map_err(err)?;
        let rels = q.relationships(&p);
        let parts: Vec<String> = x.child("sldIdLst").into_iter().flat_map(|l| l.all_items("sldId")).filter_map(|s| rels.get(s.rel("id")?)).map(|r| r.target.clone()).collect();
        if parts.len() != self.num() || parts.iter().zip(&self.state.slides).any(|(a, d)| key(a) != key(&d.part)) {
            return Err(bad());
        }
        for (i, d) in self.state.slides.iter().enumerate().filter(|(_, d)| d.changed || d.fresh) {
            let a = q.part(&d.part).ok().and_then(|b| Tree::read(&b).ok()).ok_or_else(|| bad_in(i))?;
            if !a.root.is("sld") {
                return Err(bad_in(i));
            }
        }
        Ok(())
    }
}

/// Position used for the slide number field: masters and layouts show the first.
fn number(i: usize) -> usize {
    if i >= MASTER { 0 } else { i }
}
fn put(q: &mut Package, written: &mut Vec<String>, n: &str, b: Vec<u8>) {
    q.set(n, b);
    written.push(n.to_string());
}
/// Next free shape identifier (`cNvPr`) on a slide.
fn next_cnv(root: &Elem) -> u32 {
    let mut m = 1;
    root.walk(&mut |e| {
        if e.is("cNvPr") {
            m = m.max(e.attr("id").and_then(|i| i.parse::<u32>().ok()).unwrap_or(0).min(1 << 30));
        }
    });
    m + 1
}
fn placeholder_of(e: &Elem) -> Option<(String, Option<String>)> {
    let ph = e.elems().find(|h| h.local().starts_with("nv"))?.child("nvPr")?.child("ph")?;
    Some((ph.attr("type").unwrap_or("obj".into()), ph.attr("idx")))
}
fn xfrm_of(s: &Elem) -> Option<&Elem> {
    match s.local() {
        "graphicFrame" => s.child("xfrm"),
        "grpSp" => s.child("grpSpPr")?.child("xfrm"),
        _ => s.child("spPr")?.child("xfrm"),
    }
}
fn xfrm_xml(c: [f32; 4]) -> String {
    format!("<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", emu(c[0]), emu(c[1]), emu(c[2].max(0.)), emu(c[3].max(0.)))
}
/// Writes the place of a shape, creating its `xfrm` if it was inherited.
fn set_xfrm(a: &mut Tree, s: &mut Elem, [x, y, w, h]: [f32; 4], pa: &str) {
    let pre = s.prefix().to_string();
    let n = |p: &str, l: &str| if p.is_empty() { l.to_string() } else { format!("{p}:{l}") };
    let group = s.is("grpSp");
    let content = match s.local() {
        "graphicFrame" => None,
        "grpSp" => Some("grpSpPr"),
        "sp" | "cxnSp" | "pic" => Some("spPr"),
        _ => return,
    };
    let parent: &mut Elem = match content {
        Some(c) => {
            if s.child(c).is_none() {
                let e = a.new(&n(&pre, c));
                insert(s, e, &["nvSpPr", "nvCxnSpPr", "nvPicPr", "nvGrpSpPr", "spPr", "grpSpPr", "style", "txBody", "extLst"]);
            }
            s.child_mut(c).expect("contenedor")
        }
        None => s,
    };
    if parent.child("xfrm").is_none() {
        let p = if content.is_none() { pre.clone() } else { pa.to_string() };
        let mut xf = a.new(&n(&p, "xfrm"));
        for k in ["off", "ext"].into_iter().chain(if group { ["chOff", "chExt"].as_slice() } else { [].as_slice() }.iter().copied()) {
            let e = a.new(&n(pa, k));
            xf.children.push(Child::E(e));
        }
        if group {
            // Without a place of its own, its shapes were in slide measurements.
            for (k, v) in [("chOff", [x, y]), ("chExt", [w, h])] {
                if let Some(e) = xf.child_mut(k) {
                    let (a1, a2) = if k == "chOff" { ("x", "y") } else { ("cx", "cy") };
                    e.set_attr(a1, &emu(v[0]));
                    e.set_attr(a2, &emu(v[1]));
                }
            }
        }
        if content.is_some() {
            insert(parent, xf, SPPR_ORDER);
        } else {
            insert(parent, xf, &["nvGraphicFramePr", "xfrm", "graphic", "extLst"]);
        }
    }
    let xf = parent.child_mut("xfrm").expect("xfrm");
    if xf.child("off").is_none() {
        let e = a.new(&n(pa, "off"));
        xf.children.insert(0, Child::E(e));
    }
    if xf.child("ext").is_none() {
        let e = a.new(&n(pa, "ext"));
        let k = xf.children.iter().position(|h| matches!(h, Child::E(e) if e.is("off"))).map_or(0, |k| k + 1);
        xf.children.insert(k, Child::E(e));
    }
    let off = xf.child_mut("off").expect("off");
    off.set_attr("x", &emu(x));
    off.set_attr("y", &emu(y));
    let ext = xf.child_mut("ext").expect("ext");
    ext.set_attr("cx", &emu(w.max(0.)));
    ext.set_attr("cy", &emu(h.max(0.)));
    if content.is_none() {
        embedded::picture_follows(s, [x, y, w, h]);
    }
}
#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;

#[path = "edit_extra.rs"]
mod more;
pub use more::{look_changes, Match, Table};
