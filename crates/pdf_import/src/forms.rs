//! The fields of a form (ISO 32000-2, 12.7): reading them, and filling them in as an update
//! added after the file, which stays as it was. Nothing of the file is run: the fields that a
//! script would calculate or format are only told.
use ooxml::light_sort::LightSort;
use crate::annots::{get, rect, text};
use crate::field_look::{clean, make, Fonts, Outlines, Show};
use crate::file::File;
use crate::object::{Dict, Obj, Stream};
use crate::write::Update;
use crate::{Document, Error};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

#[path = "dates.rs"]
mod dates;
pub use dates::dated;
#[path = "agreed.rs"]
mod agreed;
pub(crate) use agreed::agreed;

/// Deepest fields inside fields, and most fields and widgets looked at.
const MAX_DEPTH: usize = 16;
const MAX_VISITS: usize = 1 << 16;
/// Longest value, in bytes: a field with more is left as it is, and not offered.
const MAX_VALUE: usize = 200_000;
/// Most options of a list, and bytes of each.
const MAX_OPTIONS: usize = 5000;
const MAX_OPTION: usize = 2000;
/// Longest name of a state of a button.
const MAX_STATE: usize = 500;
/// Characters shown of a name.
const MAX_LABEL: usize = 200;
/// Bytes of texts and options of all the fields.
const MAX_TEXT: usize = 32 << 20;

/// What a field takes.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// `most`: longest text, in characters.
    Text { lines: bool, password: bool, most: Option<usize>, comb: bool },
    /// A box to tick.
    Check,
    /// One of several buttons. `none`: also none of them.
    Radio { options: Vec<String>, none: bool },
    /// One or some of a list. `free`: also a text that is not in it.
    List { options: Vec<String>, free: bool, several: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    On(bool),
    /// By their place among the options.
    Chosen(Vec<usize>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    /// The number of its object.
    pub id: u32,
    /// What it is called for whoever fills it in.
    pub label: String,
    pub kind: Kind,
    pub value: Value,
    pub required: bool,
    pub read_only: bool,
    /// It takes a date, written like this (`dd/mm/yyyy`: see `dated`).
    pub date: Option<String>,
    /// The page of its first box, from 0.
    pub page: usize,
}

/// The fields that can be seen, in the order of the pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Form {
    pub fields: Vec<Field>,
    /// Some fields are calculated, checked or formatted by scripts, which are not run.
    pub scripts: bool,
    /// Somebody has signed it, and whether what was signed forbids filling it in.
    pub signed: bool,
    pub locked: bool,
    /// The permissions of an encrypted file do not let it be filled in.
    pub forbidden: bool,
    /// It has a second description, which filling in the fields removes: it would be out of
    /// date.
    pub xfa: bool,
    /// Fields that cannot be filled in here.
    pub skipped: usize,
}

/// A field or a widget, and the field it is in.
struct Node {
    num: u32,
    gen: u16,
    obj: Rc<Obj>,
    up: Option<Rc<Node>>,
}
impl Node {
    fn dict(&self) -> &Dict {
        const NONE: &Dict = &Dict(vec![]);
        self.obj.as_dict().unwrap_or(NONE)
    }
    /// What it says, or the fields it is in: resolved.
    fn look(&self, f: &File, k: &[u8]) -> Option<Said> {
        let mut n = Some(self);
        while let Some(x) = n {
            if let Some(o) = x.dict().get(k) {
                return Some(match o {
                    Obj::Ref(r, _) => Said::Kept(f.get(*r)?),
                    _ => Said::In(x.obj.clone(), k.to_vec()),
                });
            }
            n = x.up.as_deref();
        }
        None
    }
    fn whole(&self, f: &File, k: &[u8]) -> i64 {
        self.look(f, k).and_then(|x| x.get().as_i64()).unwrap_or(0)
    }
}
/// A value inside an object, kept without copying it.
enum Said {
    Kept(Rc<Obj>),
    In(Rc<Obj>, Vec<u8>),
}
impl Said {
    fn get(&self) -> &Obj {
        match self {
            Said::Kept(o) => o,
            Said::In(o, k) => o.as_dict().and_then(|d| d.get(k)).unwrap_or(&Obj::Null),
        }
    }
}

/// A field as it is in the file, with its boxes and the states of its buttons.
struct Found {
    node: Rc<Node>,
    widgets: Vec<Rc<Node>>,
    /// Of each box, what it is called when it is on; without `/AP`, what it will be called.
    states: Vec<Vec<u8>>,
    /// The options of a button group, without those repeated.
    groups: Vec<Vec<u8>>,
    /// The value of each option of a list.
    exports: Vec<Vec<u8>>,
    field: Field,
}

struct Read {
    form: Form,
    found: Vec<Found>,
    /// All the fields, also those that are not seen.
    every: Vec<Rc<Node>>,
    /// Those with a name of their own that only have other fields below.
    branches: Vec<Rc<Node>>,
    /// The form in the catalog, or its object.
    acro: Dict,
    acro_at: Option<(u32, u16)>,
}

/// The name for whoever reads it: `/TU`, or those of the fields it is in.
fn label(f: &File, n: &Node) -> String {
    let of = |d: &Dict, k: &[u8]| get(f, d, k).and_then(|x| x.as_str().map(|s| text(s, MAX_LABEL))).map(|s| clean(&s).replace('\n', " ")).filter(|s| !s.trim().is_empty());
    if let Some(s) = of(n.dict(), b"TU") {
        return s;
    }
    let (mut parts, mut x) = (vec![], Some(n));
    while let Some(n) = x {
        parts.extend(of(n.dict(), b"T"));
        x = n.up.as_deref();
    }
    parts.reverse();
    parts.join(".").chars().take(MAX_LABEL).collect()
}

/// What a box is called when it is on.
fn on_state(f: &File, d: &Dict) -> Option<Vec<u8>> {
    let state = |n: &[u8]| (n != b"Off" && !n.is_empty() && n.len() <= MAX_STATE).then(|| n.to_vec());
    let ap = get(f, d, b"AP");
    let looks = ap.as_ref().and_then(|a| get(f, a.as_dict()?, b"N"));
    let own = looks.as_ref().and_then(|n| match &**n {
        Obj::Dict(d) => d.0.iter().take(16).find_map(|(k, _)| state(k)),
        _ => None,
    });
    own.or_else(|| state(get(f, d, b"AS")?.as_name()?))
}

/// Flags of a box that is not seen on a screen.
const HIDDEN: i64 = 2 | 32;

impl Read {
    /// `b`: the file and its password, to know whether whoever signed it lets it be changed.
    fn new(doc: &Document, b: Option<(&[u8], Option<&str>)>) -> Read {
        let f = &doc.file;
        let mut out = Read { form: Form::default(), found: vec![], every: vec![], branches: vec![], acro: Dict::default(), acro_at: None };
        let cat = f.catalog();
        let Some(a) = cat.get(b"AcroForm") else { return out };
        if let Obj::Ref(n, g) = a {
            out.acro_at = Some((*n, *g));
        }
        let Some(acro) = f.resolve(a).as_dict().cloned() else { return out };
        out.form.xfa = acro.get(b"XFA").is_some();
        out.form.scripts = get(f, &acro, b"CO").is_some_and(|x| x.as_array().is_some_and(|a| !a.is_empty()));
        // The pages of these are made by the program that opens them.
        if get(f, &cat, b"NeedsRendering").is_some_and(|x| *x == Obj::Bool(true)) {
            return out;
        }
        let mut ends: Vec<(Rc<Node>, Vec<Rc<Node>>)> = vec![];
        let mut seen: HashSet<u32> = HashSet::new();
        let mut stack: Vec<(Rc<Node>, usize)> = vec![];
        let node = |o: &Obj, up: Option<&Rc<Node>>, seen: &mut HashSet<u32>| match o {
            Obj::Ref(n, g) if seen.insert(*n) => f.get(*n).filter(|o| o.as_dict().is_some()).map(|obj| Rc::new(Node { num: *n, gen: *g, obj, up: up.cloned() })),
            _ => None,
        };
        let mut left = MAX_VISITS;
        // The objects of a list, those that are not repeated.
        let mut kids = |o: &Obj, up: Option<&Rc<Node>>, seen: &mut HashSet<u32>, skipped: &mut usize| -> Vec<Rc<Node>> {
            let o = f.resolve(o);
            let a = o.as_array().unwrap_or_default();
            let n = a.len().min(left);
            if n < a.len() || !f.spend(n * 64) {
                *skipped += 1;
            }
            left -= n;
            let v: Vec<_> = a[..n].iter().filter_map(|x| node(x, up, seen)).collect();
            *skipped += a[..n].iter().filter(|x| matches!(x, Obj::Dict(_))).count();
            v
        };
        if let Some(x) = acro.get(b"Fields") {
            stack.extend(kids(x, None, &mut seen, &mut out.form.skipped).into_iter().map(|n| (n, 0)));
        }
        while let Some((n, depth)) = stack.pop() {
            let below = match n.dict().get(b"Kids") {
                Some(k) if depth < MAX_DEPTH => kids(k, Some(&n), &mut seen, &mut out.form.skipped),
                Some(_) => {
                    out.form.skipped += 1;
                    continue;
                }
                None => vec![],
            };
            let (fields, widgets): (Vec<_>, Vec<_>) = below.into_iter().partition(|k| k.dict().get(b"T").is_some() || k.dict().get(b"Kids").is_some());
            if !fields.is_empty() {
                // Boxes among them are of a field that is not read.
                out.form.skipped += widgets.len();
                if n.dict().get(b"T").is_some() {
                    out.branches.push(n.clone());
                }
                stack.extend(fields.into_iter().map(|k| (k, depth + 1)));
                continue;
            }
            let widgets = if n.dict().get(b"Kids").is_none() { vec![n.clone()] } else { widgets };
            ends.push((n, widgets));
        }
        // Where the boxes are: the page, and the place in it.
        let wanted: HashSet<u32> = ends.iter().flat_map(|e| e.1.iter().map(|w| w.num)).collect();
        let mut places: HashMap<u32, (usize, usize)> = HashMap::new();
        for (p, page) in doc.pages.iter().enumerate() {
            let Some(list) = &page.annots else { continue };
            let list = f.resolve(list);
            let list = list.as_array().unwrap_or_default();
            let list = &list[..list.len().min(crate::annots::MAX_ANNOTS)];
            if !f.spend(list.len() * 64 + 64) {
                break;
            }
            for (k, a) in list.iter().enumerate() {
                if let Obj::Ref(n, _) = a {
                    if wanted.contains(n) {
                        places.entry(*n).or_insert((p, k));
                    }
                }
            }
        }
        out.acro = acro;
        out.every = ends.iter().map(|e| e.0.clone()).collect();
        let mut text_left = MAX_TEXT;
        let mut order = vec![];
        for (n, widgets) in ends {
            let ft = n.look(f, b"FT");
            if ft.as_ref().and_then(|x| x.get().as_name()) == Some(b"Sig") {
                out.form.signed |= n.look(f, b"V").is_some_and(|v| v.get().as_dict().is_some());
                continue;
            }
            let shown = |w: &Rc<Node>| get(f, w.dict(), b"F").and_then(|x| x.as_i64()).unwrap_or(0) & HIDDEN == 0;
            let Some(at) = widgets.iter().filter(|w| shown(w)).filter_map(|w| places.get(&w.num)).min().copied() else { continue };
            let mut date = None;
            if let Some(aa) = n.look(f, b"AA") {
                let scripts: Vec<&Obj> = aa.get().as_dict().map(|d| [&b"K"[..], b"F", b"V", b"C"].iter().filter_map(|k| d.get(k)).collect()).unwrap_or_default();
                date = scripts.first().and_then(|a| picture(f, a));
                // Two that say another thing are not known.
                if scripts.iter().any(|a| date.is_none() || picture(f, a) != date) {
                    (date, out.form.scripts) = (None, true);
                }
            }
            match found(f, n, widgets, at.0, &mut text_left) {
                Ok(Some(mut x)) => {
                    x.field.date = date.filter(|_| matches!(x.field.kind, Kind::Text { .. }));
                    order.push(at);
                    out.found.push(x);
                }
                // A button that only does something.
                Ok(None) => {}
                Err(()) => out.form.skipped += 1,
            }
        }
        let mut both: Vec<_> = order.into_iter().zip(std::mem::take(&mut out.found)).collect();
        both.light_sort_by_key(|x| x.0);
        out.found = both.into_iter().map(|x| x.1).collect();
        out.form.fields = out.found.iter().map(|x| x.field.clone()).collect();
        if let (true, Some((b, password))) = (out.form.signed, b) {
            out.form.locked = crate::signed::fields(b, password).map_or(true, |s| s.fields.iter().any(|x| x.locks));
        }
        out
    }
}

/// The picture of the date that an action asks for or writes, if that is all that it does.
fn picture(f: &File, action: &Obj) -> Option<String> {
    let a = f.resolve(action);
    let a = a.as_dict().filter(|d| d.get(b"S").and_then(Obj::as_name) == Some(b"JavaScript") && d.get(b"Next").is_none())?;
    let s = f.resolve(a.get(b"JS")?);
    let s = s.as_str().filter(|s| s.len() < 500)?;
    dates::picture(&text(s, 500))
}

/// A field with what it takes and what it has. `Err`: it cannot be filled in here.
fn found(f: &File, n: Rc<Node>, widgets: Vec<Rc<Node>>, page: usize, left: &mut usize) -> Result<Option<Found>, ()> {
    let flags = n.whole(f, b"Ff");
    let bit = |k: u32| flags & (1 << k) != 0;
    let v = n.look(f, b"V");
    let v = v.as_ref().map_or(&Obj::Null, |v| v.get());
    // Counted before it is read, and refused whole: what is cut would be lost on saving.
    let mut take = |b: &[u8], most: usize| -> Result<String, ()> {
        let cost = b.len().max(16);
        if b.len() > most || cost > *left || !f.spend(cost) {
            return Err(());
        }
        *left -= cost;
        Ok(text(b, b.len()).replace("\r\n", "\n").replace('\r', "\n"))
    };
    let ft = n.look(f, b"FT").ok_or(())?;
    let (mut states, mut groups, mut exports) = (vec![], vec![], vec![]);
    let (kind, value) = match ft.get().as_name() {
        Some(b"Tx") => {
            // The path of a file to send.
            if bit(20) {
                return Err(());
            }
            let s = match v {
                Obj::Str(s) => take(s, MAX_VALUE)?,
                Obj::Null => String::new(),
                _ => return Err(()),
            };
            let most = usize::try_from(n.whole(f, b"MaxLen")).ok().filter(|m| *m > 0);
            (Kind::Text { lines: bit(12), password: bit(13), most, comb: bit(24) && !bit(12) && !bit(13) && most.is_some_and(|m| m <= 1000) }, Value::Text(s))
        }
        Some(b"Btn") if bit(16) => return Ok(None),
        Some(b"Btn") => {
            for (k, w) in widgets.iter().enumerate() {
                let s = on_state(f, w.dict()).unwrap_or_else(|| if widgets.len() == 1 { b"Yes".to_vec() } else { k.to_string().into_bytes() });
                if !groups.contains(&s) {
                    groups.push(s.clone());
                }
                if groups.len() > 1000 || !f.spend(groups.len() * 16) {
                    return Err(());
                }
                states.push(s);
            }
            let on = match v {
                Obj::Name(s) => groups.iter().position(|g| g == s),
                // Said only by its boxes.
                _ => widgets.iter().find_map(|w| {
                    let s = get(f, w.dict(), b"AS")?;
                    let s = s.as_name()?;
                    groups.iter().position(|g| g == s)
                }),
            };
            if !bit(15) && groups.len() == 1 {
                (Kind::Check, Value::On(on.is_some()))
            } else {
                let opt = n.look(f, b"Opt");
                let opt = opt.as_ref().and_then(|o| o.get().as_array()).unwrap_or_default();
                let mut options = vec![];
                for g in &groups {
                    let k = states.iter().position(|s| s == g).unwrap_or(0);
                    let given = opt.get(k).map(|o| f.resolve(o));
                    let own = get(f, widgets[k].dict(), b"TU");
                    let s = given.as_ref().and_then(|o| o.as_str()).or(own.as_ref().and_then(|o| o.as_str()));
                    options.push(match s {
                        Some(s) => take(s, MAX_OPTION)?,
                        None => String::from_utf8_lossy(g).into_owned(),
                    });
                }
                (Kind::Radio { options, none: !bit(15) || !bit(14) }, Value::Chosen(on.into_iter().collect()))
            }
        }
        Some(b"Ch") => {
            let opt = n.look(f, b"Opt");
            let opt = opt.as_ref().and_then(|o| o.get().as_array()).unwrap_or_default();
            if opt.len() > MAX_OPTIONS {
                return Err(());
            }
            let mut options = vec![];
            for o in opt {
                let o = f.resolve(o);
                let (value, seen) = match &*o {
                    Obj::Array(p) if p.len() >= 2 => (f.resolve(&p[0]), f.resolve(&p[1])),
                    _ => (f.resolve(&o), f.resolve(&o)),
                };
                let (Some(value), Some(seen)) = (value.as_str(), seen.as_str()) else { return Err(()) };
                options.push(take(seen, MAX_OPTION)?);
                take(value, MAX_OPTION)?;
                exports.push(value.to_vec());
            }
            let (combo, several) = (bit(17), bit(21) && !bit(17));
            let given: Vec<Vec<u8>> = match v {
                Obj::Null => vec![],
                Obj::Str(s) if s.len() <= MAX_VALUE && f.spend(s.len()) => vec![s.clone()],
                Obj::Array(a) if a.len() <= MAX_OPTIONS && f.spend(a.len() * 16) => a.iter().map(|x| match &*f.resolve(x) {
                    Obj::Str(s) if s.len() <= MAX_OPTION && f.spend(s.len()) => Ok(s.clone()),
                    _ => Err(()),
                }).collect::<Result<_, _>>()?,
                _ => return Err(()),
            };
            if !f.spend(given.len().saturating_mul(exports.len()).saturating_mul(8)) {
                return Err(());
            }
            let texts = given.iter().map(|g| take(g, MAX_VALUE)).collect::<Result<Vec<_>, _>>()?;
            let mut chosen: Vec<usize> = given.iter().zip(&texts).filter_map(|(g, t)| exports.iter().position(|e| e == g).or_else(|| options.iter().position(|o| o == t))).collect();
            let free = combo && bit(18);
            let value = match &texts[..] {
                // A text that is not one of the options.
                [t] if chosen.is_empty() && !t.is_empty() => {
                    if !free {
                        return Err(());
                    }
                    Value::Text(t.clone())
                }
                _ => {
                    chosen.light_sort();
                    chosen.dedup();
                    Value::Chosen(chosen)
                }
            };
            (Kind::List { options, free, several }, value)
        }
        _ => return Err(()),
    };
    let field = Field { id: n.num, label: label(f, &n), kind, value, required: bit(1), read_only: bit(0), date: None, page };
    Ok(Some(Found { node: n, widgets, states, groups, exports, field }))
}

impl Document {
    /// Whether there is something to fill in: enough to offer it, without reading it all.
    pub fn has_form(&self) -> bool {
        let f = &self.file;
        let cat = f.catalog();
        let Some(a) = cat.get(b"AcroForm").map(|a| f.resolve(a)) else { return false };
        let Some(fields) = a.as_dict().and_then(|d| get(f, d, b"Fields")) else { return false };
        // A signature is a field too, and a document that only has those is not a form.
        fields.as_array().unwrap_or_default().iter().take(1000).any(|x| f.resolve(x).as_dict().is_some_and(|d| d.get(b"FT").and_then(Obj::as_name) != Some(b"Sig")))
    }
}

/// The form of a PDF file.
pub fn read(b: &[u8], password: Option<&str>) -> Result<Form, Error> {
    let doc = Document::open(b.to_vec(), password)?;
    Ok(Form { forbidden: !doc.may_fill(), ..Read::new(&doc, Some((b, password))).form })
}

/// A text string as the file takes it.
fn string(s: &str) -> Obj {
    Obj::Str(if s.is_ascii() { s.as_bytes().to_vec() } else { [0xFE, 0xFF].into_iter().chain(s.encode_utf16().flat_map(u16::to_be_bytes)).collect() })
}

/// The objects that change, each read again to be sure that nothing of it is lost.
struct Edits<'a> {
    f: &'a File,
    dicts: BTreeMap<u32, (u16, Dict)>,
}
impl Edits<'_> {
    fn dict(&mut self, num: u32, gen: u16) -> Result<&mut Dict, Error> {
        if !self.dicts.contains_key(&num) {
            if !self.f.faithful(num) {
                return Err(Error::Damaged("un campo del formulario no se entiende entero y no se puede cambiar sin perder algo".into()));
            }
            self.dicts.insert(num, (gen, crate::write::dict_of(self.f, num)?));
        }
        self.dicts.get_mut(&num).map(|x| &mut x.1).ok_or(Error::TooLarge)
    }
}

fn remove(d: &mut Dict, k: &[u8]) {
    d.0.retain(|x| x.0 != k);
}

/// The file with those fields changed (by the number of their object), added after it.
/// `shapes` draws the letters that no font of the form has. What is added to an encrypted file
/// is encrypted as the rest.
pub fn fill(b: &[u8], password: Option<&str>, changes: &[(u32, Value)], shapes: Outlines) -> Result<Vec<u8>, Error> {
    if !b.starts_with(b"%PDF-") {
        return Err(Error::Unsupported("hay datos antes del principio del PDF".into()));
    }
    let doc = Document::open(b.to_vec(), password)?;
    let f = &doc.file;
    if !f.may_fill() {
        return Err(Error::Unsupported("los permisos del PDF no dejan rellenar el formulario".into()));
    }
    let mut up = Update::new(b, f)?;
    let read = Read::new(&doc, Some((b, password)));
    if read.form.locked {
        return Err(Error::Unsupported("quien firmó el PDF no permite cambiarlo".into()));
    }
    let given = get(f, &read.acro, b"DR").and_then(|dr| get(f, dr.as_dict()?, b"Font").and_then(|x| x.as_dict().cloned()));
    let mut fonts = Fonts::new(given);
    let form_da = fonts.da(f);
    // As it will be read again: a typed text that is an option is that option.
    let changes: Vec<(u32, Value)> = changes.iter().map(|(id, v)| (*id, match (v, read.found.iter().find(|x| x.field.id == *id)) {
        (Value::Text(s), Some(x)) => {
            let s: String = s.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
            match &x.field.kind {
                Kind::List { options, .. } => {
                    let k = options.iter().position(|o| *o == s).or_else(|| x.exports.iter().position(|e| text(e, MAX_OPTION) == s));
                    if s.is_empty() || k.is_some() { Value::Chosen(k.into_iter().collect()) } else { Value::Text(s) }
                }
                _ => Value::Text(s),
            }
        }
        (Value::Chosen(c), _) => Value::Chosen(c.iter().copied().collect::<std::collections::BTreeSet<_>>().into_iter().collect()),
        _ => v.clone(),
    })).collect();
    let mut edits = Edits { f, dicts: BTreeMap::new() };
    let wrong = || Error::Unsupported("ese valor no es para ese campo".into());
    for (id, value) in &changes {
        let x = read.found.iter().find(|x| x.field.id == *id).ok_or_else(wrong)?;
        if x.field.read_only {
            return Err(wrong());
        }
        let n = &x.node;
        // What is written, what is shown in each box and, of a button, what is on.
        let mut chosen: Option<Vec<usize>> = None;
        let mut seen = String::new();
        let mut state: Option<&[u8]> = None;
        let v = match (&x.field.kind, value) {
            (Kind::Text { most, lines, .. }, Value::Text(s)) => {
                if most.is_some_and(|m| s.chars().count() > m) || s.len() > MAX_VALUE / 2 || !lines && s.contains('\n') {
                    return Err(wrong());
                }
                seen = clean(s);
                string(s)
            }
            (Kind::Check, Value::On(on)) => {
                state = on.then(|| &x.groups[0][..]);
                Obj::Name(state.unwrap_or(b"Off").to_vec())
            }
            (Kind::Radio { none, .. }, Value::Chosen(c)) => {
                state = match c[..] {
                    [] if *none => None,
                    [k] => Some(x.groups.get(k).ok_or_else(wrong)?),
                    _ => return Err(wrong()),
                };
                Obj::Name(state.unwrap_or(b"Off").to_vec())
            }
            (Kind::List { free: true, .. }, Value::Text(s)) if s.len() <= MAX_VALUE / 2 && !s.contains('\n') => {
                seen = clean(s);
                string(s)
            }
            (Kind::List { options, several, .. }, Value::Chosen(c)) => {
                let c = c.clone();
                if c.len() > 1 && !several || c.iter().any(|k| *k >= options.len()) {
                    return Err(wrong());
                }
                let mut v: Vec<Obj> = c.iter().map(|k| Obj::Str(x.exports[*k].clone())).collect();
                seen = c.first().map(|k| clean(&options[*k])).unwrap_or_default();
                chosen = Some(c);
                match v.len() {
                    0 => Obj::Null,
                    1 => v.remove(0),
                    _ => Obj::Array(v),
                }
            }
            _ => return Err(wrong()),
        };
        let d = edits.dict(n.num, n.gen)?;
        remove(d, b"RV");
        remove(d, b"I");
        if v == Obj::Null && n.up.is_none() {
            remove(d, b"V");
        } else {
            d.insert(b"V", v);
        }
        if let Some(c) = chosen.as_ref().filter(|c| !c.is_empty()) {
            d.insert(b"I", Obj::Array(c.iter().map(|k| Obj::Int(*k as i64)).collect()));
        }
        let list = matches!(x.field.kind, Kind::List { .. }) && n.whole(f, b"Ff") & (1 << 17) == 0;
        let rows: Vec<String> = match &x.field.kind {
            Kind::List { options, .. } if list => options.iter().map(|s| clean(s).replace('\n', " ")).collect(),
            _ => vec![],
        };
        for (k, w) in x.widgets.iter().enumerate() {
            let own = w.look(f, b"DA").and_then(|x| x.get().as_str().map(<[u8]>::to_vec));
            let da = own.as_deref().unwrap_or(&form_da);
            let q = match w.look(f, b"Q") {
                Some(q) => q.get().as_i64().unwrap_or(0),
                None => get(f, &read.acro, b"Q").and_then(|x| x.as_i64()).unwrap_or(0),
            };
            let r = rect(f, w.dict());
            let mut draw = |show: &Show| -> Result<Option<Stream>, Error> {
                match r.filter(|r| r[2] - r[0] > 0.1 && r[3] - r[1] > 0.1) {
                    // Without a place there is nothing to see.
                    None => Ok(None),
                    Some(r) => make(f, w.dict(), r, da, q, &mut fonts, show, shapes).map(Some).ok_or_else(|| Error::Unsupported("no hay letras para escribir ese texto en el formulario".into())),
                }
            };
            let mut looks: Vec<(Vec<u8>, Stream)> = vec![];
            let mut ap = get(f, w.dict(), b"AP").and_then(|a| a.as_dict().cloned()).unwrap_or_default();
            let as_state = match &x.field.kind {
                Kind::Check | Kind::Radio { .. } => {
                    let radio = n.whole(f, b"Ff") & (1 << 15) != 0;
                    let old = ap.get(b"N").map(|o| f.resolve(o)).and_then(|o| o.as_dict().filter(|_| o.as_stream().is_none()).cloned());
                    let mut states = old.unwrap_or_default();
                    let mine = &x.states[k];
                    if states.get(mine).is_none_or(|o| f.resolve(o).as_stream().is_none()) {
                        for (name, on) in [(&mine[..], true), (b"Off", false)] {
                            if states.get(name).is_none() || on {
                                if let Some(s) = draw(&Show::Mark(on, radio))? {
                                    looks.push((name.to_vec(), s));
                                }
                            }
                        }
                        for (name, s) in looks {
                            states.insert(&name, Obj::Ref(up.add_sealed(&Obj::Stream(Rc::new(s)))?, 0));
                        }
                        ap.insert(b"N", Obj::Dict(states));
                    }
                    Some(if state == Some(&mine[..]) { mine.clone() } else { b"Off".to_vec() })
                }
                kind => {
                    let hidden: String;
                    let show = match kind {
                        Kind::Text { password: true, .. } => {
                            hidden = "*".repeat(seen.chars().count());
                            Show::Line(&hidden)
                        }
                        Kind::Text { lines: true, .. } => Show::Lines(&seen),
                        Kind::Text { comb: true, most: Some(m), .. } => Show::Comb(&seen, *m),
                        _ if list => Show::List(&rows, chosen.as_deref().unwrap_or_default()),
                        _ => Show::Line(&seen),
                    };
                    // Those for the pointer over it would still show the old text.
                    ap = Dict::default();
                    if let Some(s) = draw(&show)? {
                        ap.insert(b"N", Obj::Ref(up.add_sealed(&Obj::Stream(Rc::new(s)))?, 0));
                    }
                    None
                }
            };
            let d = edits.dict(w.num, w.gen)?;
            if w.num != n.num {
                for k in [&b"V"[..], b"RV", b"I"] {
                    remove(d, k);
                }
            }
            match as_state {
                Some(s) => d.insert(b"AS", Obj::Name(s)),
                None => remove(d, b"AS"),
            }
            if ap.0.is_empty() {
                remove(d, b"AP");
            } else {
                d.insert(b"AP", Obj::Dict(ap));
            }
        }
    }
    if read.form.xfa {
        // The other description of the form keeps the old values, and some programs only look
        // at that one.
        match read.acro_at {
            Some((n, g)) => remove(edits.dict(n, g)?, b"XFA"),
            None => {
                let (n, g) = up.root;
                let d = edits.dict(n, g)?;
                let mut acro = read.acro.clone();
                remove(&mut acro, b"XFA");
                d.insert(b"AcroForm", Obj::Dict(acro));
            }
        }
    }
    for (n, (g, d)) in edits.dicts {
        up.set(n, g, &Obj::Dict(d))?;
    }
    let (out, _) = up.finish("form")?;
    // Read again: what was asked for is there, and the rest is as it was.
    let after = crate::forms::read(&out, password)?;
    let same = after.fields.len() == read.form.fields.len() && after.fields.iter().zip(&read.form.fields).all(|(a, b)| {
        let want = changes.iter().rev().find(|c| c.0 == b.id).map_or(&b.value, |c| &c.1);
        a.id == b.id && a.kind == b.kind && a.value == *want
    });
    if !same {
        return Err(Error::Damaged("el formulario no queda como se ha rellenado".into()));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "forms_tests.rs"]
mod tests;
