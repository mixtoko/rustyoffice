//! Every order of the menus, in documents that have one thing of each kind that can be put in them, from
//! several places. Undoing it leaves the document as it was, doing it again leaves it as it was after the
//! order, another order over it goes away too, and what is saved, in the formats of both families, is
//! what was on screen when it is opened again.
use super::orders_text::parts;
use super::*;
use crate::ui::paper::{Origin, Target};
use layout::Page;
use std::collections::BTreeMap;

const SIZE: (usize, usize) = (1180, 900);

/// Where each order is given: the program, a document of `interop` and the keys that lead there.
/// And the few orders that are looked at each time that the tests run, one of each kind of change.
const PLACES: &[(&str, &str, &str, &[&str])] = &[
    ("writer", "table", "^Home Down Down Right", &["Writer(ColumnBreak)", "PageBreak"]),
    ("writer", "group", "^Home Down ^Right ^+Right", &["ListText(true)"]),
    ("writer", "header-picture", "^a", &["Page(Paper(5))"]),
    ("writer", "cover", "^a", &["LineRule(4)"]),
    ("writer", "cover", "^Home Down ^Right ^+Right", &["Writer(SectionBreakOf(0))", "Writer(ColumnBreak)"]),
    ("writer", "envelope", "^a", &["WriterLayout(EvenOdd)"]),
    ("calc", "diagrams", "^Home Right ^Space", &["Hide(true, true)"]),
    ("calc", "table", "^Home Down Right", &["Data(Pivot)", "Rows(1)", "Bold"]),
    ("calc", "chart-looks", "^Home Down +Right +Down +Down", &["Columns(-1)"]),
    ("calc", "outline", "^Home Down Right", &["Chart(8)"]),
    ("impress", "footer", "^a", &["HAlign(2)", "Letters(DoubleUnderline)"]),
    ("impress", "bullets", "", &["Impress(Extra(Obj(Deck(Reset))))", "Impress(Layout(4))", "Impress(Master(Background(Some(0))))"]),
    ("impress", "bullets", "Tab F2 ^Home ^+Right", &["WriterLayout(Direction(true))", "Impress(Extra(Obj(Deck(Field(4)))))"]),
    ("impress", "lines", "^a", &["Impress(Drawing(Tool(LineDialog)))", "Impress(Drawing(Flip(true)))"]),
    ("draw", "letters", "Tab", &["Impress(Drawing(Flip(false)))"]),
    ("draw", "shape-looks", "^a", &["Impress(Drawing(Tool(AreaDialog)))"]),
];
/// With how many ways of answering their dialogs those are given: as they are, and with a number.
const FEW: usize = 2;

type Parts = BTreeMap<String, Vec<u8>>;
thread_local! {
    /// Whether the styles of a text are part of it, for what changes nothing else.
    static WITH_STYLES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// What of a file says what the document is: not when it was saved, nor lists, styles and pictures that
/// nothing uses any more.
fn said(b: &[u8]) -> Parts {
    let mut m: Parts = parts(b).into_iter().filter(|(n, _)| WITH_STYLES.get() && n.contains("word/styles") || !["word/numbering", "word/styles", "word/theme", "word/fontTable", "[content", "customxml/", "word/settings", "xl/styles", "xl/theme", "xl/calcChain", "_rels", "[Content", "media/", "docProps", "customXml/", "ppt/presProps"].iter().any(|s| n.contains(s))).collect();
    for b in m.values_mut() {
        *b = plain(&String::from_utf8_lossy(b)).into_bytes();
    }
    m
}
/// The same XML written in the same way: with its attributes in order, without the names of the spaces,
/// which are said when first used, the cells chosen and up to where there are cells.
fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        o.push_str(&rest[..i]);
        let end = rest[i..].find('>').map_or(rest.len(), |e| i + e + 1);
        let tag = &rest[i..end];
        rest = &rest[end..];
        let name = tag.split([' ', '>', '/']).find(|n| n.len() > 1).unwrap_or(tag).trim_start_matches('<');
        if ["dimension", "selection", "calcPr"].contains(&name) {
            continue;
        }
        // Nothing inside, said in two tags.
        if let Some(t) = tag.strip_prefix("</") {
            let open = o.rfind('<').filter(|j| o.ends_with('>') && !o.ends_with("/>") && o[*j + 1..].trim_end_matches('>').split(' ').next() == Some(t.trim_end_matches('>')));
            if open.is_some() {
                o.pop();
                o.push_str("/>");
                continue;
            }
        }
        let mut at: Vec<&str> = vec![];
        let mut inner = &tag[(1 + name.len()).min(tag.len())..];
        while let Some(q) = inner.find('"').and_then(|a| inner[a + 1..].find('"').map(|b| a + b + 2)) {
            at.push(inner[..q].trim());
            inner = &inner[q..];
        }
        if at.is_empty() {
            o.push_str(tag);
            continue;
        }
        at.retain(|a| !["xmlns", "topLeftCell", "w14:paraId", "w14:textId", "mc:Ignorable"].iter().any(|x| a.starts_with(x)));
        at.sort();
        o.push('<');
        o.push_str(name);
        for a in at {
            o.push(' ');
            o.push_str(a);
        }
        o.push_str(inner.trim_start());
    }
    o.push_str(rest);
    o
}
fn unlike(a: &Parts, b: &Parts) -> Option<String> {
    let mut v = vec![];
    for (n, x) in a {
        match b.get(n) {
            None => v.push(format!("-{n}")),
            Some(y) if y != x => {
                let i = x.iter().zip(y).position(|(a, b)| a != b).unwrap_or(x.len().min(y.len()));
                let cut = |s: &[u8]| String::from_utf8_lossy(&s[i.saturating_sub(70).min(s.len())..(i + 100).min(s.len())]).replace('\n', " ");
                v.push(format!("{n}: «{}» / «{}»", cut(x), cut(y)));
            }
            _ => {}
        }
    }
    v.extend(b.keys().filter(|n| !a.contains_key(*n)).map(|n| format!("+{n}")));
    (!v.is_empty()).then(|| v.join("; "))
}

/// The same when `b` is `a` undone: a part of notes or comments that has none may stay.
fn left_by(a: &Parts, b: &Parts) -> Option<String> {
    let mut b = b.clone();
    b.retain(|n, _| a.contains_key(n) || !["word/footnotes", "word/endnotes", "word/comments", "xl/persons", "xl/featurepropertybag", "ppt/commentauthors"].iter().any(|s| n.to_lowercase().starts_with(s)));
    unlike(a, &b)
}

/// Each page as it is drawn, and its words.
#[derive(Clone)]
struct Drawn {
    pages: Vec<Page>,
}
impl Drawn {
    fn commands(&self) -> Vec<Vec<String>> {
        self.pages.iter().map(|p| p.commands.iter().map(|c| match c {
            Command::Image { x, y, w, h, data, clip } => format!("Image {x:.1} {y:.1} {w:.1} {h:.1} {clip:?} {}", data.len()),
            Command::Text { x, y, size, color, shape, rotation } => format!("Text {x:.1} {y:.1} {size} {color:x} {rotation} {:.1} {:?}", shape.width, shape.text),
            Command::ScreenOnly(_) => String::new(),
            c => format!("{c:?}").chars().take(300).collect(),
        }).collect()).collect()
    }
    fn words(&self) -> Vec<String> {
        self.pages.iter().flat_map(|p| p.commands.iter()).filter_map(|c| if let Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None }).flat_map(|s| s.split_whitespace().map(String::from).collect::<Vec<_>>()).collect()
    }
    /// What is not the same in another, if anything.
    fn other(&self, o: &Drawn) -> Option<String> {
        if self.pages.len() != o.pages.len() {
            return Some(format!("{} pages / {}", self.pages.len(), o.pages.len()));
        }
        let (a, b) = (self.commands(), o.commands());
        for (i, (a, b)) in a.iter().zip(&b).enumerate() {
            if a != b {
                let k = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
                let c = |v: &[String]| v.get(k).map_or("nothing".into(), |s| s.chars().take(160).collect::<String>());
                // The same drawn: one that is painted in another order, or two pieces that are one.
                if apart(&self.pages[i], &o.pages[i]) == 0 {
                    continue;
                }
                return Some(format!("page {}: {} / {}", i + 1, c(a), c(b)));
            }
        }
        None
    }
    /// How far the farthest page is, in ten thousandths, and the words that only one of them has.
    fn far(&self, o: &Drawn) -> (usize, usize, Vec<String>) {
        let far = self.pages.iter().zip(&o.pages).map(|(a, b)| apart(a, b)).max().unwrap_or(0);
        let (a, b) = (self.words(), o.words());
        let only = |a: &[String], b: &[String], k: char| {
            let mut left = b.to_vec();
            a.iter().filter(|w| left.iter().position(|x| x == *w).map(|i| left.swap_remove(i)).is_none()).map(|s| format!("{k}{s}")).collect::<Vec<_>>()
        };
        let mut v = only(&a, &b, '-');
        v.extend(only(&b, &a, '+'));
        (far, self.pages.len().abs_diff(o.pages.len()), v)
    }
}
fn pixels(p: &Page) -> (Vec<u32>, usize) {
    let k = 700. / p.width.max(p.height).max(1.);
    // The same size said in points and in centimetres is not the same by a hair.
    let k = if (p.width - p.width.round()).abs() < 0.6 { k * p.width.max(p.height) / p.width.round().max(p.height.round()).max(1.) } else { k };
    let (w, h) = ((p.width.round() * k).round() as usize + 1, (p.height.round() * k).round() as usize + 1);
    let mut px = vec![0xffffffu32; w * h];
    let mut c = p.commands.clone();
    render::for_paper(&mut c);
    render::Painter::default().paint(&mut render::Canvas::new(&mut px, w, h), &c, k, 0., 0.);
    (px, w)
}
/// How many of each ten thousand pixels have nothing like them around in the other.
fn apart(a: &Page, b: &Page) -> usize {
    let ((a, wa), (b, wb)) = (pixels(a), pixels(b));
    if wa != wb || a.len() != b.len() {
        return 10_000;
    }
    let n = (0..a.len()).filter(|i| super::orders_text::far(&a, &b, wa, i % wa, i / wa) || super::orders_text::far(&b, &a, wa, i % wa, i / wa)).count();
    (n * 10_000).div_ceil(a.len())
}

impl Walk {
    /// Presses keys as they are called: `^+Right`, `F2`, `'text`; `@0,2` chooses those objects.
    pub(super) fn keys(&mut self, s: &str) {
        for k in s.split_whitespace() {
            if let Some(t) = k.strip_prefix('\'') {
                self.typed(t);
                continue;
            }
            if let Some(v) = k.strip_prefix('@') {
                self.choose(&v.split(',').map(|n| n.parse().unwrap()).collect::<Vec<usize>>());
                continue;
            }
            // Those slides chosen in the panel, the last one in front.
            if let Some(v) = k.strip_prefix("Slides:") {
                let v: Vec<usize> = v.split(',').map(|n| n.parse().unwrap()).collect();
                if let Some(View::Slides(s)) = self.app.tabs.get_mut(0).map(|t| &mut t.view) {
                    s.current = *v.last().unwrap();
                    s.extra.picked = v;
                }
                self.settle();
                assert!(self.app.slides().unwrap().picked().len() > 1);
                continue;
            }
            let name = k.trim_start_matches(['^', '+', '!']);
            let mods = Mods { ctrl: k[..k.len() - name.len()].contains('^'), shift: k[..k.len() - name.len()].contains('+'), alt: k[..k.len() - name.len()].contains('!'), ..Default::default() };
            let key = match name {
                "Home" => Key::Home,
                "End" => Key::End,
                "Up" => Key::Up,
                "Down" => Key::Down,
                "Left" => Key::Left,
                "Right" => Key::Right,
                "PageDown" => Key::PageDown,
                "PageUp" => Key::PageUp,
                "Tab" => Key::Tab,
                "Enter" => Key::Enter,
                "Esc" => Key::Esc,
                "Delete" => Key::Delete,
                "F2" => Key::F2,
                "Space" => Key::Char(' '),
                c => Key::Char(c.chars().next().unwrap()),
            };
            self.app.key(key, mods, None);
        }
        self.settle();
    }
    /// Chooses those of the objects there are, by their place.
    fn choose(&mut self, which: &[usize]) {
        self.settle();
        let i = self.app.current;
        let ids: Vec<u32> = match &mut self.app.tabs[i].view {
            View::Sheet(v) => return v.pick(which.iter().map(|k| ::spreadsheet::objects_many::Item::Object(*k)).collect()),
            View::Slides(v) => {
                v.sel = which.iter().filter_map(|k| v.shapes().get(*k)).map(|s| s.id).collect();
                return;
            }
            View::Word(v) => v.with_editor(|e| (0..5000).filter(|id| e.object_info(*id).is_some()).collect()).unwrap_or_default(),
            _ => return,
        };
        for id in which.iter().filter_map(|k| ids.get(*k)) {
            self.app.choose_object(*id);
        }
        self.settle();
    }
    fn drawn(&mut self) -> Result<Drawn, String> {
        for _ in 0..3 {
            self.app.key(Key::Esc, Mods::default(), None);
        }
        self.settle();
        // As wide as on screen in both families: Excel prints its columns a bit wider.
        self.app.measured_columns();
        let job = self.app.basic_job(Target::File("x.pdf".into())).ok_or("no pages")?;
        let of_sheets;
        let pages: &dyn layout::PageList = match &job.origin {
            Origin::Pages(p, _) => &**p,
            Origin::Workbook { workbook, edited, sheets, only } => {
                of_sheets = crate::sheet_view::pages::SheetPages::new(workbook.clone(), *edited, sheets, "x", &std::sync::atomic::AtomicBool::new(false), *only);
                &of_sheets
            }
        };
        Ok(Drawn { pages: (0..pages.len().min(40)).filter_map(|i| pages.page(i).map(|p| p.into_owned())).collect() })
    }
}

/// A document opened and the cursor in its place.
struct Case {
    file: PathBuf,
    keys: &'static str,
}
impl Case {
    fn open(&self) -> Walk {
        let mut w = Walk::new(|_| {}, SIZE, false);
        w.app.open(self.file.clone());
        w.settle();
        w.app.load_editing();
        w.app.prepare_slides().ok();
        w.settle();
        w.keys(self.keys);
        w
    }
}
/// With what the dialogs that open are answered.
#[derive(Clone, Debug, PartialEq)]
enum How {
    AsIs,
    Type(&'static str),
    Press(usize),
}
/// Gives the order and accepts what it asks. `false` if it was not possible that way.
fn give(w: &mut Walk, a: Action, how: &How) -> bool {
    w.app.open_without_button(a);
    w.settle();
    match how {
        How::AsIs => {}
        // Letters in a menu are other orders.
        _ if !w.app.modal() || w.app.menu.is_some() => return false,
        How::Type(s) => w.typed(s),
        How::Press(k) => {
            let v = w.presses();
            let Some(a) = v.get(*k) else { return false };
            let s = format!("{a:?}");
            if ["Cancel", "Close", "Nothing", "Pick", "File"].iter().any(|x| s.contains(x)) || LEAVES.iter().any(|x| s.contains(x)) {
                return false;
            }
            w.step(&Step::Press(*a));
        }
    }
    for _ in 0..3 {
        if w.app.modal() {
            w.keys("Enter");
        }
    }
    let ok = !w.app.modal();
    for _ in 0..4 {
        if w.app.modal() {
            w.keys("Esc");
        }
    }
    ok || matches!(how, How::AsIs)
}
/// What leaves the document, asks for a file, or uses something outside.
const LEAVES: &[&str] = &["Undo", "Redo", "Libreoffice", "Print", "Mail", "Menus(", "Windows(", "Help(", "Theme", "CloseCurrent", "Export", "Save", "Reload", "Open(Open", "Record(true)", "Record(false)", "Rehearse", "Aloud", "Present", "Video", "Film", "Png", "FromWeb", "Updates", "Preferences", "Keys(", "Ribbon(Use", "Versions", "Templates", "OutlineTo", "NotesTo", "ToText(", "MyBars", "FullScreen", "Spell(", "RecentMenu", "Lighter", "CloseAll", "Agents", "Image)", "FromFile", "InWindow", "Random", "Shuffle", "SpecialChars"];

fn base_of(w: &mut Walk) -> Result<(Parts, Drawn), String> {
    let b = w.file()?;
    Ok((said(&b), w.drawn()?))
}
struct Base {
    /// Saved in its own format, if it is one of OpenDocument.
    written: Parts,
    parts: Parts,
    drawn: Drawn,
    /// How far each format of the other family is without doing anything.
    far: HashMap<&'static str, (usize, usize, Vec<String>)>,
}
fn others(ext: &str) -> &'static [&'static str] {
    match ext {
        "docx" | "odt" => &["docx", "odt"],
        "xlsx" | "ods" => &["xlsx", "ods"],
        "odg" => &["odg"],
        _ => &["pptx", "odp"],
    }
}
/// The document saved as `ext` and opened again.
fn again(w: &mut Walk, ext: &str, d: &std::path::Path) -> Result<(Drawn, Vec<String>), String> {
    // With its name, which the document may say.
    let f = d.join("again").join(w.app.tabs[0].path.with_extension(ext).file_name().unwrap());
    let _ = std::fs::create_dir_all(d.join("again"));
    let _ = std::fs::remove_file(&f);
    let lost = w.app.convert_to(&f)?;
    let mut o = Walk::new(|_| {}, SIZE, false);
    o.app.open(f.clone());
    o.settle();
    let r = o.drawn();
    if std::env::var_os("KEEP").is_none() && std::env::var_os("KEPT_SAVED").is_none() {
        let _ = std::fs::remove_file(f);
    }
    Ok((r?, lost))
}
/// The parts of the document saved in its own format, for one of OpenDocument, which is written from what is in memory.
fn written(w: &mut Walk, own: &str, d: &std::path::Path) -> Result<Parts, String> {
    let _ = std::fs::create_dir_all(d.join("undone"));
    let f = d.join("undone").join(w.app.tabs[0].path.file_name().unwrap()).with_extension(own);
    let _ = std::fs::remove_file(&f);
    w.app.convert_to(&f)?;
    let mut p = said(&std::fs::read(&f).map_err(|e| e.to_string())?);
    p.retain(|n, _| ["content.xml", "styles.xml", "META-INF/manifest.xml"].contains(&n.as_str()) || n.ends_with("/content.xml"));
    for b in p.values_mut() {
        // When it was saved.
        let t = String::from_utf8_lossy(b).into_owned();
        // That all is to be worked out again on opening it.
        let t = t.replace("&lt;calcPr fullCalcOnLoad=&quot;1&quot;/&gt;", "").replace(" ro:excel=\"&lt;workbook&gt;&lt;/workbook&gt;\"", "");
        *b = t.split_inclusive('<').filter(|t| !t.starts_with("dc:date") && !t.starts_with("text:date") && !t.starts_with("text:time")).collect::<String>().into_bytes();
    }
    Ok(p)
}
/// What is not the same once undone: a list that nothing uses any more may stay.
fn written_again(a: &Parts, b: &Parts) -> Option<String> {
    let mut b = b.clone();
    if let (Some(x), Some(y)) = (a.get("styles.xml"), b.get_mut("styles.xml")) {
        let (x, t) = (String::from_utf8_lossy(x), String::from_utf8_lossy(y).into_owned());
        let mut o = String::new();
        for (i, p) in t.split("<text:list-style ").enumerate() {
            let (list, rest) = p.split_once("</text:list-style>").unwrap_or(("", p));
            let list = format!("<text:list-style {list}</text:list-style>");
            match i {
                0 => o.push_str(p),
                _ => o.push_str(&(if x.contains(&list) { list } else { String::new() } + rest)),
            }
        }
        *y = o.into_bytes();
    }
    unlike(a, &b)
}
/// Whether an order is one of those whose files are left for LibreOffice: one of each `KEPT_SAMPLE`.
fn sampled(name: &str) -> bool {
    use std::hash::{Hash, Hasher};
    let Some(n) = std::env::var("KEPT_SAMPLE").ok().and_then(|s| s.parse::<u64>().ok()) else { return false };
    let mut h = std::hash::DefaultHasher::new();
    name.hash(&mut h);
    h.finish().is_multiple_of(n.max(1))
}
/// Leaves the file that was just saved, and the words seen in each page of it, in `KEPT_SAVED`.
fn leave(place: &str, order: &str, ext: &str, d: &std::path::Path, seen: &Drawn, told: &[String]) {
    use std::hash::{Hash, Hasher};
    let Some(to) = std::env::var_os("KEPT_SAVED").map(PathBuf::from) else { return };
    let mut h = std::hash::DefaultHasher::new();
    (place, order).hash(&mut h);
    let name = format!("{}{:016x}", if order.is_empty() { "base-" } else { "" }, h.finish());
    let from = std::fs::read_dir(d.join("again")).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == ext));
    if let Some(from) = from {
        let _ = std::fs::copy(&from, to.join(format!("{name}.{ext}")));
        let pages: Vec<String> = seen.pages.iter().map(|p| Drawn { pages: vec![p.clone()] }.words().join(" ")).collect();
        let _ = std::fs::write(to.join(format!("{name}.{ext}.txt")), format!("{place}\n{order}\n{}\n{}", told.join("; "), pages.join("\u{c}")));
    }
}
/// What is wrong with an order.
fn check(c: &Case, base: &Base, a: Action, how: &How, d: &std::path::Path, place: &str, order: &str) -> Vec<String> {
    let mut wrong = vec![];
    let own = c.file.extension().unwrap().to_string_lossy().into_owned();
    let sample = sampled(&format!("{place}{order}"));
    let only_leave = std::env::var_os("KEPT_LEAVE").is_some();
    if only_leave && !sample {
        return wrong;
    }
    let mut w = c.open();
    if !give(&mut w, a, how) || w.app.tabs.len() != 1 {
        return wrong;
    }
    let b1 = match w.file() {
        Ok(b) => said(&b),
        Err(e) => return vec![format!("SAVE {e}")],
    };
    if unlike(&base.parts, &b1).is_none() {
        return wrong;
    }
    if c.keys.starts_with("Slides:") {
        let v: Vec<&String> = b1.iter().filter(|(n, b)| base.parts.get(*n) != Some(*b)).map(|x| x.0).chain(base.parts.keys().filter(|n| !b1.contains_key(*n))).collect();
        eprintln!("%% [{place}] {order}: {v:?}");
    }
    if only_leave {
        if let Ok((o, lost)) = again(&mut w, &own, d) {
            leave(place, order, &own, d, &o, &lost);
        }
        return wrong;
    }
    // Undone, before anything else is touched.
    let undo = |w: &mut Walk| w.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    let redo = |w: &mut Walk| w.app.key(Key::Char('y'), Mods { ctrl: true, ..Default::default() }, None);
    let mut steps = 0;
    let mut left = None;
    while steps < 4 {
        undo(&mut w);
        w.settle();
        steps += 1;
        match w.file() {
            Ok(b) => left = left_by(&base.parts, &said(&b)),
            Err(e) => return vec![format!("SAVE UNDONE {e}")],
        }
        if left.is_none() {
            break;
        }
    }
    if let Some(l) = &left {
        wrong.push(format!("UNDO {l}"));
    } else if steps > 1 {
        wrong.push(format!("STEPS {steps}"));
    }
    if left.is_none() && !base.written.is_empty() {
        match written(&mut w, &own, d) {
            Ok(p) => {
                if let Some(l) = written_again(&base.written, &p) {
                    wrong.push(format!("WRITTEN {l}"));
                }
            }
            Err(e) => wrong.push(format!("SAVE UNDONE {own} {e}")),
        }
    }
    if left.is_none() {
        for _ in 0..steps {
            redo(&mut w);
        }
        w.settle();
        match w.file() {
            Ok(b) => {
                if let Some(l) = unlike(&b1, &said(&b)) {
                    wrong.push(format!("REDO {l}"));
                }
            }
            Err(e) => wrong.push(format!("SAVE REDONE {e}")),
        }
        // Another order over it.
        w.app.open_without_button(Action::Bold);
        w.typed("zq");
        w.settle();
        if w.app.tabs[w.app.current].cell.is_some() {
            w.keys("Enter");
        }
        // What the cell does not take is asked about.
        for _ in 0..3 {
            if w.app.modal() || w.app.tabs[w.app.current].cell.is_some() {
                w.keys("Esc");
            }
        }
        for n in 0.. {
            undo(&mut w);
            w.settle();
            match w.file().map(|b| left_by(&base.parts, &said(&b))) {
                Ok(None) => break,
                Ok(Some(_)) if n < steps + 5 => {}
                Ok(Some(l)) | Err(l) => {
                    wrong.push(format!("OVER {l}"));
                    break;
                }
            }
        }
        match w.drawn() {
            Ok(p) => {
                if let Some(l) = base.drawn.other(&p) {
                    wrong.push(format!("UNDONE LOOKS {l}"));
                }
            }
            Err(e) => wrong.push(format!("PAGES {e}")),
        }
    }
    // Saved and opened.
    let mut w = c.open();
    give(&mut w, a, how);
    let live = match w.drawn() {
        Ok(d) => d,
        Err(e) => return [wrong, vec![format!("PAGES {e}")]].concat(),
    };
    for ext in others(&own) {
        if std::env::var_os("KEPT_OWN").is_some() && *ext != own {
            continue;
        }
        let mut w = c.open();
        give(&mut w, a, how);
        match again(&mut w, ext, d) {
            Err(e) => wrong.push(format!("SAVE {ext} {e}")),
            Ok((o, lost)) => {
                if sample {
                    leave(place, order, ext, d, &o, &lost);
                }
                let told = if lost.is_empty() { String::new() } else { format!(" (told: {})", lost.join("; ")) };
                let f = base.far.get(ext).cloned().unwrap_or_default();
                let (far, n, words) = live.far(&o);
                let more: Vec<&String> = words.iter().filter(|w| !f.2.contains(w) && !w.contains(".odt") && !w.contains(".ods") && !w.contains(".odp") && !w.contains(".docx") && !w.contains(".xlsx") && !w.contains(".pptx")).collect();
                if n > f.1 || far > f.0 * 11 / 10 + 5 || !more.is_empty() {
                    wrong.push(format!("{} {ext} {far} (was {}) pages {} / {} words {:?}{told} {}", if n > f.1 || !more.is_empty() || far > f.0 * 6 / 5 + 60 { "AGAIN" } else { "ALMOST" }, f.0, live.pages.len(), o.pages.len(), more.iter().take(12).collect::<Vec<_>>(), live.other(&o).unwrap_or_default()));
                    if std::env::var_os("KEEP").is_some() {
                        for (n, p) in [("live", &live), ("again", &o)] {
                            for (i, p) in p.pages.iter().enumerate() {
                                let (px, w) = pixels(p);
                                let _ = crate::save_png(&px, w, px.len() / w, &d.join(format!("{ext}-{n}-{i}.png")).to_string_lossy());
                            }
                        }
                    }
                }
            }
        }
    }
    wrong
}

fn samples(kind: &str) -> Vec<interop::Sample> {
    match kind {
        "writer" => interop::writer::samples(),
        "calc" => interop::calc::samples(),
        "impress" => interop::slides::samples(),
        _ => interop::slides::drawings(),
    }
}

/// `KEPT_DIR=` where to write, `KEPT_PLACES="writer/table/^Home Down;…"`, `KEPT_NAME=` part of the name of
/// the order, `KEPT_ODF=1` with the document saved in the other family first, `KEPT_PRESS=n` buttons of each
/// dialog pressed one by one, `KEPT_HOWS=n` only the first ways of answering them, `KEPT_OWN=1` saved only
/// in its own format, `KEPT_SAMPLE=n` one file of each `n` left in `KEPT_SAVED=folder`, and with `KEPT_LEAVE=1`
/// nothing but that. Without places, those of `PLACES`.
#[test]
#[ignore = "run apart, with an empty home"]
fn kept_orders() {
    let Some(d) = std::env::var_os("KEPT_DIR").map(PathBuf::from) else { return };
    let Some(alone) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&alone)), "not on its own");
    std::fs::create_dir_all(&d).unwrap();
    let named = std::env::var("KEPT_NAME").unwrap_or_default();
    let num = |n: &str| std::env::var(n).ok().and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
    let asked = std::env::var("KEPT_PLACES").unwrap_or_default().leak();
    let few = asked.is_empty();
    let places: Vec<(&str, &str, &'static str, &[&str])> = if few { PLACES.to_vec() } else { asked.split(';').map(|p| { let mut i = p.splitn(3, '/'); (i.next().unwrap(), i.next().unwrap(), i.next().unwrap_or(""), &[][..]) }).collect() };
    std::panic::set_hook(Box::new(|i| eprintln!("@@ PANIC {}", i.to_string().replace('\n', " "))));
    for (kind, sample, keys, only) in places {
        let t = std::time::Instant::now();
        let own = match kind { "writer" => "docx", "calc" => "xlsx", "impress" => "pptx", _ => "odg" };
        let mut file = d.join(format!("{kind}-{sample}.{own}"));
        let alone = if kind == "writer" { interop::writer::alone(sample) } else { None };
        let b = alone.unwrap_or_else(|| samples(kind).into_iter().find(|s| s.name == sample).unwrap_or_else(|| panic!("no {sample}")).ooxml);
        let b = if own == "odg" { odf::slides::from_pptx_drawing(&b).unwrap().bytes } else { b };
        std::fs::write(&file, b).unwrap();
        // Only the documents, for another program to save them.
        if std::env::var_os("KEPT_ONLY_FILES").is_some() {
            continue;
        }
        if std::env::var_os("KEPT_ODF").is_some() && own != "odg" {
            let to = file.with_extension(others(own)[1]);
            let mut w = Case { file: file.clone(), keys: "" }.open();
            w.app.convert_to(&to).unwrap();
            file = to;
        }
        // The one that another program has saved: `KEPT_FILES=` its folder.
        if let Some(from) = std::env::var_os("KEPT_FILES").map(PathBuf::from) {
            let ext = others(&file.extension().unwrap().to_string_lossy()).last().unwrap().to_string();
            file.set_extension(&ext);
            std::fs::copy(from.join(file.file_name().unwrap()), &file).unwrap();
        }
        let c = Case { file, keys };
        let place = format!("{kind}/{sample}/{keys}");
        let mut w = c.open();
        let (p, v) = base_of(&mut w).unwrap();
        if let Some(l) = unlike(&p, &said(&c.open().file().unwrap())) {
            eprintln!("@@ [{place}] NOT TWICE THE SAME {l}");
        }
        let own = c.file.extension().unwrap().to_string_lossy().into_owned();
        let of_odf = own.starts_with("od");
        let first = if of_odf { written(&mut c.open(), &own, &d).unwrap() } else { Parts::new() };
        if let Some(l) = of_odf.then(|| unlike(&first, &written(&mut c.open(), &own, &d).unwrap())).flatten() {
            eprintln!("@@ [{place}] NOT TWICE WRITTEN THE SAME {l}");
        }
        let mut base = Base { written: first, parts: p, drawn: v, far: HashMap::new() };
        for ext in others(&c.file.extension().unwrap().to_string_lossy()) {
            let (o, lost) = again(&mut c.open(), ext, &d).unwrap();
            leave(&place, "", ext, &d, &o, &lost);
            let f = base.drawn.far(&o);
            eprintln!("[{place}] {ext}: {} {} {:?}", f.0, f.1, f.2);
            base.far.insert(ext, f);
        }
        let (mut n, mut bad) = (0, 0);
        let mut given = vec![];
        for (name, a) in c.open().orders() {
            let s = format!("{a:?}");
            if !name.contains(&named) && !s.contains(&named) || LEAVES.iter().any(|x| s.contains(x)) || few && !only.contains(&s.as_str()) {
                continue;
            }
            // The same order in several menus is only given once.
            if few && given.contains(&s) {
                continue;
            }
            given.push(s.clone());
            let mut hows = vec![How::AsIs, How::Type("3"), How::Type("Texto"), How::Type("\t2")];
            hows.extend((0..num("KEPT_PRESS")).map(How::Press));
            // Only some of them: `KEPT_HOWS=1`, as it is.
            hows.truncate(std::env::var("KEPT_HOWS").ok().and_then(|s| s.parse().ok()).unwrap_or(if few { FEW } else { 99 }));
            for how in hows {
                n += 1;
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&c, &base, a, &how, &d, &place, &format!("{name} ({s}) {how:?}"))));
                match r {
                    Ok(v) => {
                        bad += v.len();
                        v.into_iter().for_each(|l| eprintln!("@@ [{place}] {name} ({s}) {how:?}: {l}"))
                    }
                    Err(_) => eprintln!("@@ [{place}] {name} ({s}) {how:?}: PANIC"),
                }
            }
        }
        if few {
            assert!(only.iter().all(|o| given.iter().any(|g| g == o)), "[{place}] {only:?} not in its menus: {given:?}");
        }
        eprintln!("== [{place}] {n} tried, {bad} to look at, {:.0?}", t.elapsed());
    }
}

/// Those of `PLACES`, on their own.
#[cfg(target_os = "linux")]
#[test]
fn a_few_orders_are_kept() {
    let d = testdir::TempDir::new("kept-orders");
    let mut c = std::process::Command::new(std::env::current_exe().unwrap());
    c.args(["ui::sweep::kept_orders::kept_orders", "--exact", "--ignored", "--nocapture"]).env_clear().env("KEPT_DIR", d.join("out")).env("LANG", "es_ES.UTF-8");
    for k in [ALONE, "HOME", "PATH", "TMPDIR", "XDG_RUNTIME_DIR"] {
        c.env(k, &*d);
    }
    c.env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/none", d.display()));
    let o = c.output().unwrap();
    let said = String::from_utf8_lossy(&o.stderr);
    let bad: Vec<&str> = said.lines().filter(|l| l.starts_with("@@")).collect();
    assert!(o.status.success() && bad.is_empty() && said.matches("== [").count() == PLACES.len(), "{}\n{bad:#?}\n{}", o.status, said.lines().rev().take(5).collect::<Vec<_>>().join("\n"));
}

#[path = "every_option_tests.rs"]
mod every_option;
#[path = "order_pairs_tests.rs"]
mod order_pairs;
