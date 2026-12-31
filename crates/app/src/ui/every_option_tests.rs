//! Every control of every dialog that the menus open, changed one at a time: accepted, what it says is
//! there when it is opened again, also from the file; accepted without touching anything, nothing changes
//! and there is nothing to undo; cancelled, neither; undone and done again, the document is exactly that;
//! and what cannot be is refused or said, and never closes the program or spoils the file.
use super::*;
use crate::ui::dialog::{Act, Is, Told};
use std::collections::{BTreeSet, HashSet};

#[derive(Clone, PartialEq, Debug)]
enum Do {
    Page(u8, u16),
    Press(u8),
    Toggle(u8),
    Choose(u8, u16),
    Color(u8, Option<u32>),
    Write(u8, String),
}
impl Do {
    fn id(&self) -> u8 {
        match self {
            Do::Page(i, _) | Do::Press(i) | Do::Toggle(i) | Do::Choose(i, _) | Do::Color(i, _) | Do::Write(i, _) => *i,
        }
    }
}
/// A way through a dialog: whether each step only leads to other controls.
type Path = Vec<(Do, bool)>;

struct Shown {
    title: String,
    told: Vec<Told>,
    numbers: HashSet<u8>,
    note: Option<String>,
    accepts: bool,
}
fn front(w: &Walk) -> Option<Shown> {
    let d = w.app.dialog.as_ref().or_else(|| w.app.shown_form())?;
    Some(Shown { title: d.title_text(), told: d.told.clone(), numbers: d.told.iter().map(|t| t.id).filter(|i| d.asks_number(*i)).collect(), note: d.note.clone(), accepts: d.content().button().is_some() })
}
/// Whether the control is there to be done that.
fn act(w: &mut Walk, x: &Do) -> bool {
    let Some(s) = front(w) else { return false };
    if !s.told.iter().any(|t| t.id == x.id()) {
        return false;
    }
    match x {
        Do::Page(i, k) | Do::Choose(i, k) => w.app.dialog_action(Act::Choose(*i, *k)),
        Do::Press(i) => w.app.dialog_action(Act::Button(*i)),
        Do::Toggle(i) => w.app.dialog_action(Act::Toggle(*i)),
        Do::Color(i, c) if w.app.dialog.is_some() => w.app.dialog_action(Act::Color(*i, *c)),
        Do::Color(i, c) => w.app.dialog_cmd(crate::ui::writer_layout::Am::Color(*i, *c)),
        Do::Write(i, t) => {
            match &mut w.app.dialog {
                Some(d) => d.focus_on(*i),
                None => w.app.focus_form(*i),
            }
            w.paint(1.);
            w.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
            w.app.key(Key::Delete, Mods::default(), None);
            w.typed(t);
        }
    }
    w.settle();
    true
}
/// What opens a dialog that no menu gives as it is, in the place of the order.
type Opener = fn(&mut App);
thread_local! {
    static OPENER: std::cell::Cell<Option<Opener>> = const { std::cell::Cell::new(None) };
}
fn order(w: &mut Walk, a: Action) {
    match OPENER.get() {
        Some(f) => f(&mut w.app),
        None => {
            w.app.open_without_button(a);
        }
    }
    w.settle();
}
/// Those of the right button, of the panels and of what has to be chosen with the mouse.
const NAMED: &[(&str, Opener)] = {
    use crate::ui::data::DataAction;
    use crate::ui::data_tools::Tool;
    use crate::ui::shared::Cmd;
    &[
        ("effects", |a| _ = a.make(Action::Shared(Cmd::Filter))),
        ("recolor", |a| _ = a.make(Action::Shared(Cmd::Recolor))),
        ("map", |a| _ = a.make(Action::Shared(Cmd::ImageMap))),
        ("cut-out", |a| _ = a.make(Action::Shared(Cmd::CutOut))),
        ("media", |a| _ = a.make(crate::ui::impress::OUT_OF_MENUS[0])),
        ("blend", |a| _ = a.make(crate::ui::impress::OUT_OF_MENUS[1])),
        ("slant", |a| _ = a.make(crate::ui::impress::OUT_OF_MENUS[2])),
        ("pivot-design", |a| _ = a.make(Action::Data(DataAction::DDesign))),
        ("slicer-settings", |a| _ = a.make(Action::Data(DataAction::Tool(Tool::SlicerSettings)))),
        ("slicers", |a| _ = a.make(Action::Data(DataAction::Tool(Tool::Slicers)))),
        ("timelines", |a| _ = a.make(Action::Data(DataAction::Tool(Tool::Timelines)))),
        ("paste", |a| {
            if let Some((c, of)) = a.internal.as_ref().map(|c| (c.1.clone(), c.2)) {
                a.open_paste_special(c, of);
            }
        }),
        ("style", |a| _ = a.make(Action::WriterLayout(crate::ui::writer_layout::Am::ShownStyle(1, false)))),
    ]
};
/// The dialog of an order, there where a way leads.
fn to(w: &mut Walk, a: Action, p: &[(Do, bool)]) -> Option<Shown> {
    order(w, a);
    for (x, _) in p {
        if !act(w, x) {
            return None;
        }
    }
    front(w)
}
/// Only the steps that lead there.
fn only_way(p: &[(Do, bool)]) -> Path {
    p.iter().filter(|x| x.1).cloned().collect()
}
/// Accepts the dialog and those under it. What it says, if it does not want to.
fn accept(w: &mut Walk) -> Result<(), String> {
    for _ in 0..4 {
        let Some(s) = front(w) else { return Ok(()) };
        w.app.dialog_action(if s.accepts { Act::Accept } else { Act::Cancel });
        w.settle();
        if let Some(n) = front(w) {
            if n.title == s.title {
                return Err(n.note.unwrap_or_else(|| "says nothing".into()));
            }
        }
    }
    if front(w).is_some() { Err("does not close".into()) } else { Ok(()) }
}
fn cancel(w: &mut Walk) {
    for _ in 0..8 {
        if !w.app.modal() {
            break;
        }
        w.keys("Esc");
    }
}
fn changes(t: &Told) -> Vec<Do> {
    match t.kind {
        Is::Check => vec![Do::Toggle(t.id)],
        Is::Choice | Is::List => {
            let mut v: Vec<usize> = if t.options <= 6 { (0..t.options).collect() } else { vec![0, 1, 2, t.options / 2, t.options - 1] };
            v.retain(|k| *k != t.at);
            v.into_iter().map(|k| Do::Choose(t.id, k as u16)).collect()
        }
        Is::Color => vec![Do::Color(t.id, Some(0x123456)), Do::Color(t.id, None)],
        Is::Text | Is::Lines => match figure(&t.now) {
            Some(n) => [n + 1., (n * 1.5 + 0.35).min(99.)].map(|n| Do::Write(t.id, format!("{}{}", format!("{n:.2}").trim_end_matches('0').trim_end_matches('.').replace('.', ","), t.now.trim_start_matches(|c: char| c.is_ascii_digit() || ",.-".contains(c))))).into(),
            None => vec![Do::Write(t.id, "3".into()), Do::Write(t.id, "Año «1» & <b>".into())],
        },
        Is::Button | Is::Tabs => vec![],
    }
}
/// The number a text begins with, if all the rest is a unit.
fn figure(s: &str) -> Option<f64> {
    let s = s.trim();
    let n = s.find(|c: char| !(c.is_ascii_digit() || ",.-".contains(c))).unwrap_or(s.len());
    let unit = s[n..].trim();
    (unit.is_empty() || ["cm", "mm", "pt", "%", "°", "\"", "s", "px"].contains(&unit)).then(|| s[..n].replace(',', ".").parse().ok()).flatten()
}
fn same(a: &str, b: &str) -> bool {
    a == b || matches!((figure(a), figure(b)), (Some(x), Some(y)) if (x - y).abs() < 0.021)
}
/// What is not there as it was left.
fn apart(want: &[Told], got: &[Told]) -> Vec<String> {
    let mut o = vec![];
    for w in want.iter().filter(|w| !matches!(w.kind, Is::Button | Is::Tabs | Is::List)) {
        match got.iter().find(|g| g.id == w.id && g.kind == w.kind) {
            Some(g) if same(&w.now, &g.now) => {}
            Some(g) => o.push(format!("{} {:?} «{}» → «{}»", w.id, w.name, w.now, g.now)),
            None => o.push(format!("{} {:?} «{}» gone", w.id, w.name, w.now)),
        }
    }
    o
}
/// Every part of the file but what says when it was saved: with the styles, the settings and the lists.
fn whole(b: &[u8]) -> Parts {
    parts(b).into_iter().filter(|(n, _)| !["docProps", "docprops", "_rels", "[Content", "[content"].iter().any(|s| n.contains(s))).map(|(n, b)| if n.ends_with(".xml") { let t = plain(&String::from_utf8_lossy(&b)).into_bytes(); (n, t) } else { (n, b) }).collect()
}
/// What each cell, row and column wears, in the place of its number in the list of formats: two files may have
/// them in another order.
fn worn(b: &[u8]) -> Parts {
    let mut m = said(b);
    let all = parts(b);
    let Some(styles) = all.iter().find(|p| p.0 == "xl/styles.xml").and_then(|(_, b)| ooxml::xml::Node::read(b).ok()) else { return m };
    let list = |k: &str| -> Vec<&ooxml::xml::Node> { styles.child(k).map(|l| l.children.iter().collect()).unwrap_or_default() };
    let (fonts, fills, borders, numbers) = (list("fonts"), list("fills"), list("borders"), list("numFmts"));
    let looks: Vec<String> = list("cellXfs").iter().map(|x| {
        let n = |k: &str| x.attr(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        let code = numbers.iter().find(|f| f.attr("numFmtId") == x.attr("numFmtId")).and_then(|f| f.attr("formatCode")).map_or_else(|| n("numFmtId").to_string(), str::to_string);
        let of = |v: &[&ooxml::xml::Node], k: &str| v.get(n(k)).map(|e| format!("{e:?}")).unwrap_or_default();
        format!("{} {} {} {code} {:?}", of(&fonts, "fontId"), of(&fills, "fillId"), of(&borders, "borderId"), x.children).replace(['"', '<', '>'], "'")
    }).collect();
    for (_, b) in m.iter_mut().filter(|(n, _)| n.starts_with("xl/worksheets/sheet")) {
        let t = String::from_utf8_lossy(b);
        let mut o = String::new();
        for x in t.split_inclusive('>') {
            let key = if x.starts_with("<c ") || x.starts_with("<row ") { " s=\"" } else if x.starts_with("<col ") { " style=\"" } else { "\0" };
            match x.find(key).map(|i| i + key.len()).and_then(|i| Some((i, i + x[i..].find('"')?))) {
                Some((i, j)) => {
                    let look = x[i..j].parse::<usize>().ok().and_then(|n| looks.get(n));
                    o.extend([&x[..i], look.map_or(&x[i..j], |l| l.as_str()), &x[j..]]);
                }
                None => o.push_str(x),
            }
        }
        *b = o.into_bytes();
    }
    m
}
/// Every detail of the format of each cell, by its name.
fn details(b: &[u8]) -> BTreeMap<String, BTreeMap<String, String>> {
    fn into(o: &mut BTreeMap<String, String>, at: &str, n: &ooxml::xml::Node) {
        o.extend(n.attributes().map(|(k, v)| (format!("{at}@{k}"), v.to_string())));
        for (k, c) in n.children.iter().enumerate() {
            // Those that go one after another, by their place; the rest have a name of their own.
            let same = n.children.iter().filter(|x| x.name == c.name).count() > 1;
            let at = if same { format!("{at}/{}{k}", c.name) } else { format!("{at}/{}", c.name) };
            o.insert(at.clone(), String::new());
            into(o, &at, c);
        }
    }
    let all = parts(b);
    let read = |n: &str| all.iter().find(|p| p.0 == n).and_then(|(_, b)| ooxml::xml::Node::read(b).ok());
    let (Some(styles), Some(sheet)) = (read("xl/styles.xml"), read("xl/worksheets/sheet1.xml")) else { return Default::default() };
    let look = |s: usize| {
        let mut o = BTreeMap::new();
        let Some(x) = styles.child("cellXfs").and_then(|l| l.children.get(s)) else { return o };
        for (list, id) in [("fonts", "fontId"), ("fills", "fillId"), ("borders", "borderId")] {
            let k = x.attr(id).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            if let Some(n) = styles.child(list).and_then(|l| l.children.get(k)) {
                into(&mut o, list, n);
            }
        }
        let id = x.attr("numFmtId").unwrap_or("0");
        let code = styles.child("numFmts").and_then(|l| l.children.iter().find(|f| f.attr("numFmtId") == Some(id))).and_then(|f| f.attr("formatCode")).unwrap_or(id);
        o.insert("number".into(), code.into());
        for c in &x.children {
            into(&mut o, &c.name, c);
        }
        o
    };
    let rows = sheet.child("sheetData").map(|d| d.children.iter()).into_iter().flatten();
    rows.flat_map(|r| r.children.iter()).filter_map(|c| Some((c.attr("r")?.to_string(), look(c.attr("s").and_then(|s| s.parse().ok()).unwrap_or(0))))).collect()
}
/// What several cells had changed at once that one by one was left as it was, or came out in another way.
fn beyond(was: &[u8], ones: &[u8], once: &[u8]) -> Vec<String> {
    let (was, ones, once) = (details(was), details(ones), details(once));
    let none = BTreeMap::new();
    let changed = |to: &BTreeMap<String, BTreeMap<String, String>>, cell: &str| -> Vec<String> {
        let (a, b) = (was.get(cell).unwrap_or(&none), to.get(cell).unwrap_or(&none));
        a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k)).cloned().collect()
    };
    let known: BTreeSet<String> = ones.keys().flat_map(|c| changed(&ones, c)).collect();
    let mut o = vec![];
    for cell in once.keys() {
        let show = |m: &BTreeMap<String, BTreeMap<String, String>>, k: &str| m.get(cell).and_then(|x| x.get(k)).cloned();
        for k in changed(&once, cell) {
            if !known.contains(&k) {
                o.push(format!("MORE {cell} {k}: {:?} → {:?}", show(&was, &k), show(&once, &k)));
            }
        }
        for k in known.iter().filter(|k| show(&ones, k) != show(&once, k)) {
            o.push(format!("OTHER {cell} {k}: was {:?}, one by one {:?}, at once {:?}", show(&was, k), show(&ones, k), show(&once, k)));
        }
    }
    o.dedup();
    o
}
/// What is typed in the fields for numbers.
const ODD: &[&str] = &["", "0", "-5", "99999999999", "1e30", "1,5", "1.5", "2 cm", "10 pt", "50%", "abc", "nan"];

struct One<'a> {
    c: &'a Case,
    base: &'a Base,
    d: &'a std::path::Path,
    place: String,
    order: (String, Action),
    said: usize,
    /// The document as it was, whole.
    was: &'a Parts,
    /// The keys that choose each of the things chosen, one by one.
    singles: &'a [&'static str],
}
impl One<'_> {
    fn say(&mut self, title: &str, p: &[(Do, bool)], what: String) {
        self.said += 1;
        let p: Vec<String> = p.iter().map(|x| format!("{:?}", x.0)).collect();
        eprintln!("@@ [{}] {} | {title} | {} | {what}", self.place, self.order.0, p.join(" "));
    }
    fn name(&self, s: &Shown, x: &Do) -> String {
        s.told.iter().find(|t| t.id == x.id()).map_or(String::new(), |t| format!("{:?} was «{}»", t.name, t.now))
    }
    /// Goes that way, accepts, and looks at all that has to be so.
    fn check(&mut self, p: &[(Do, bool)]) {
        if !self.singles.is_empty() {
            return self.each(p);
        }
        let a = self.order.1;
        let mut w = self.c.open();
        let Some(want) = to(&mut w, a, p) else { return };
        let title = want.title.clone();
        let touched = p.iter().any(|x| !x.1);
        let of = p.last().map(|x| {
            let mut w = self.c.open();
            to(&mut w, a, &p[..p.len() - 1]).map_or(String::new(), |s| self.name(&s, &x.0))
        }).unwrap_or_default();
        // Cancelled.
        if touched {
            let mut w = self.c.open();
            to(&mut w, a, p);
            cancel(&mut w);
            match w.file() {
                Ok(b) => {
                    if let Some(l) = left_by(&self.base.parts, &said(&b)) {
                        self.say(&title, p, format!("CANCEL {of} {l}"));
                    }
                }
                Err(e) => self.say(&title, p, format!("SAVE CANCELLED {e}")),
            }
        }
        let refused = accept(&mut w).err();
        if let Some(e) = &refused {
            self.say(&title, p, format!("REFUSED {of} {e}"));
            cancel(&mut w);
        }
        let b = match w.file() {
            Ok(b) => b,
            Err(e) => return self.say(&title, p, format!("SAVE {of} {e}")),
        };
        let b1 = said(&b);
        let diff = unlike(&self.base.parts, &b1);
        let note = w.app.tabs[w.app.current].note.as_ref().map(|n| format!(" note {n:?}")).unwrap_or_default();
        if let Some(l) = unlike(self.was, &whole(&b)).filter(|_| diff.is_none()) {
            if !touched {
                self.say(&title, p, format!("UNTOUCHED {l}"));
            }
            return;
        }
        let can = w.app.appearance().is_some_and(|a| a.can.0);
        match &diff {
            None if can => self.say(&title, p, format!("EMPTY STEP {of}")),
            None if touched && refused.is_none() => self.say(&title, p, format!("NOTHING {of}{note}")),
            Some(l) if refused.is_some() => return self.say(&title, p, format!("REFUSED CHANGES {of} {l}")),
            Some(l) if !touched => self.say(&title, p, format!("UNTOUCHED {l}")),
            _ => {}
        }
        if diff.is_none() || w.app.tabs.len() != 1 {
            return;
        }
        // Opened again: it says the same, and going out leaves it so.
        let way = only_way(p);
        let mut saw = None;
        match to(&mut w, a, &way) {
            Some(got) if got.title == title => {
                let v = apart(&want.told, &got.told);
                if !v.is_empty() {
                    self.say(&title, p, format!("AGAIN {of}: {}", v.join("; ")));
                }
                if accept(&mut w).is_ok() {
                    match w.file().map(|b| unlike(&b1, &said(&b))) {
                        Ok(Some(l)) => self.say(&title, p, format!("TWICE {l}")),
                        Err(e) => self.say(&title, p, format!("SAVE TWICE {e}")),
                        _ => {}
                    }
                }
                saw = Some(got);
            }
            _ => {
                cancel(&mut w);
            }
        }
        // Undone and done again.
        let mut w = self.c.open();
        to(&mut w, a, p);
        let _ = accept(&mut w);
        // Its own: some orders give a number that is never the same.
        let b1 = w.file().map_or(b1, |b| said(&b));
        let turn = |w: &mut Walk, c: char| {
            w.app.key(Key::Char(c), Mods { ctrl: true, ..Default::default() }, None);
            w.settle();
        };
        turn(&mut w, 'z');
        match w.file().map(|b| left_by(&self.base.parts, &said(&b))) {
            Ok(Some(l)) => self.say(&title, p, format!("UNDO {of} {l}")),
            Err(e) => self.say(&title, p, format!("SAVE UNDONE {e}")),
            Ok(None) => {
                turn(&mut w, 'y');
                match w.file().map(|b| unlike(&b1, &said(&b))) {
                    Ok(Some(l)) => self.say(&title, p, format!("REDO {of} {l}")),
                    Err(e) => self.say(&title, p, format!("SAVE REDONE {e}")),
                    _ => {}
                }
            }
        }
        // Saved in each format: it looks the same and the dialog says the same.
        let live = match w.drawn() {
            Ok(d) => d,
            Err(e) => return self.say(&title, p, format!("PAGES {e}")),
        };
        let own = self.c.file.extension().unwrap().to_string_lossy().into_owned();
        for ext in others(&own) {
            let f = self.d.join("again").join(self.c.file.with_extension(ext).file_name().unwrap());
            let _ = std::fs::create_dir_all(self.d.join("again"));
            let _ = std::fs::remove_file(&f);
            let lost = match w.app.convert_to(&f) {
                Ok(l) => l,
                Err(e) => {
                    self.say(&title, p, format!("SAVE {ext} {of} {e}"));
                    continue;
                }
            };
            let told = if lost.is_empty() { String::new() } else { format!(" (told: {})", lost.join("; ")) };
            let c = Case { file: f.clone(), keys: self.c.keys };
            if let Some(saw) = &saw {
                let mut o = c.open();
                match to(&mut o, a, &way) {
                    Some(got) if got.title == title => {
                        let v = apart(&saw.told, &got.told);
                        if !v.is_empty() {
                            self.say(&title, p, format!("FILE {ext} {of}: {}{told}", v.join("; ")));
                        }
                    }
                    got => self.say(&title, p, format!("FILE {ext} {of}: the dialog is not there, but {:?}{told}", got.map(|g| g.title))),
                }
            }
            let mut o = Walk::new(|_| {}, SIZE, false);
            o.app.open(f.clone());
            o.settle();
            match o.drawn() {
                Err(e) => self.say(&title, p, format!("PAGES {ext} {e}")),
                Ok(o) => {
                    let (far, n, words) = live.far(&o);
                    let f = self.base.far.get(ext).cloned().unwrap_or_default();
                    let more: Vec<&String> = words.iter().filter(|w| !f.2.contains(w) && !w.contains(&own) && !w.contains(ext)).collect();
                    if n > f.1 || far > f.0 * 6 / 5 + 20 || !more.is_empty() {
                        self.say(&title, p, format!("LOOKS {ext} {of}: {far} (was {}) pages {} / {} words {:?}{told} {}", f.0, live.pages.len(), o.pages.len(), more.iter().take(12).collect::<Vec<_>>(), live.other(&o).unwrap_or_default()));
                    }
                }
            }
            let _ = std::fs::remove_file(f);
        }
    }
    /// Changed in several at once, each one is as if it were changed in it alone: what was not touched, as it was.
    fn each(&mut self, p: &[(Do, bool)]) {
        let a = self.order.1;
        let mut w = self.c.open();
        order(&mut w, a);
        // What each step leaves in its control.
        let mut left: Vec<Option<Told>> = vec![];
        for (x, _) in p {
            if !act(&mut w, x) {
                return;
            }
            left.push(front(&w).and_then(|s| s.told.into_iter().find(|t| t.id == x.id())));
        }
        let Some(s) = front(&w) else { return };
        let title = s.title;
        if let Err(e) = accept(&mut w) {
            return self.say(&title, p, format!("REFUSED {e}"));
        }
        let Ok(file) = w.file() else { return self.say(&title, p, "SAVE".into()) };
        let all = worn(&file);
        if p.iter().all(|x| x.1) {
            if let Some(l) = unlike(&self.base.parts, &said(&file)) {
                self.say(&title, p, format!("UNTOUCHED {l}"));
            }
            return;
        }
        let mut w = self.c.open();
        for keys in self.singles {
            for _ in 0..3 {
                w.app.key(Key::Esc, Mods::default(), None);
            }
            w.keys(keys);
            order(&mut w, a);
            for ((x, way), left) in p.iter().zip(&left) {
                let now = front(&w).and_then(|s| s.told.into_iter().find(|t| t.id == x.id()));
                let (Some(now), Some(left)) = (now, left) else { return cancel(&mut w) };
                if *way || matches!(x, Do::Press(_)) || now.now != left.now {
                    act(&mut w, x);
                }
                if !way && !matches!(x, Do::Press(_)) && front(&w).and_then(|s| s.told.into_iter().find(|t| t.id == x.id())).is_none_or(|t| !same(&t.now, &left.now)) {
                    return cancel(&mut w);
                }
            }
            if accept(&mut w).is_err() {
                return cancel(&mut w);
            }
        }
        // The mark of a paragraph chosen whole is one more letter of it, when others follow.
        let bare = |v: Parts| -> Parts {
            v.into_iter()
                .map(|(n, b)| {
                    let t = String::from_utf8_lossy(&b);
                    let mut o = String::new();
                    for (k, x) in t.split("<w:pPr>").enumerate() {
                        let (a, z) = x.split_at(if k > 0 { x.find("</w:pPr>").unwrap_or(0) } else { 0 });
                        o.push_str(if k > 0 { "<w:pPr>" } else { "" });
                        o.push_str(&a[..a.find("<w:rPr").unwrap_or(a.len())]);
                        o.push_str(z);
                    }
                    (n, o.replace("<w:pPr></w:pPr>", "").into_bytes())
                })
                .collect()
        };
        if let (Ok(ones), Ok(was)) = (w.file(), self.c.open().file()) {
            for l in beyond(&was, &ones, &file) {
                self.say(&title, p, l);
            }
        }
        match w.file().map(|b| unlike(&bare(worn(&b)), &bare(all))) {
            Ok(Some(l)) => self.say(&title, p, format!("SEVERAL (one by one / at once) {l}")),
            Err(e) => self.say(&title, p, format!("SAVE {e}")),
            _ => {}
        }
    }
    /// Something odd in the field `t`.
    fn odd(&mut self, p: &[(Do, bool)], t: &Told, s: &str) {
        let a = self.order.1;
        let mut w = self.c.open();
        let way: Path = p.iter().cloned().chain([(Do::Write(t.id, s.into()), false)]).collect();
        let Some(shown) = to(&mut w, a, &way) else { return };
        let had = format!("{:?} «{}» ← «{s}»", t.name, t.now);
        let line = match accept(&mut w) {
            Err(e) => {
                cancel(&mut w);
                match w.file().map(|b| unlike(&self.base.parts, &said(&b))) {
                    Ok(None) => format!("no: {e}"),
                    r => format!("ODD no, but {r:?}"),
                }
            }
            Ok(()) => match w.file() {
                Err(e) => format!("ODD SAVE {e}"),
                Ok(b) => {
                    let m = said(&b);
                    let changed = unlike(&self.base.parts, &m);
                    let bad = m.iter().find(|(_, b)| { let s = String::from_utf8_lossy(b); ["\"NaN", "\"inf", "\"-inf", ">NaN<", ">inf<"].iter().any(|x| s.contains(x)) }).map(|x| x.0.clone());
                    let note = w.app.tabs[w.app.current].note.as_ref().map(|n| format!(" note {n:?}")).unwrap_or_default();
                    let again = to(&mut w, a, &only_way(p)).filter(|g| g.title == shown.title).and_then(|g| g.told.into_iter().find(|g| g.id == t.id)).map(|g| g.now);
                    cancel(&mut w);
                    let own = self.c.file.extension().unwrap().to_string_lossy().into_owned();
                    let mut wrong = vec![];
                    if let Some(b) = bad {
                        wrong.push(format!("not a number in {b}"));
                    }
                    for ext in others(&own).iter().filter(|_| changed.is_some()) {
                        if let Err(e) = super::again(&mut w, ext, self.d) {
                            wrong.push(format!("{ext} {e}"));
                        }
                    }
                    let kept = changed.map_or("same document".into(), |_| format!("says {again:?}"));
                    if wrong.is_empty() { format!("{kept}{note}") } else { format!("ODD WRONG {wrong:?} {kept}{note}") }
                }
            },
        };
        let p: Vec<String> = p.iter().map(|x| format!("{:?}", x.0)).collect();
        eprintln!("%% [{}] {} | {} | {} | {had}: {line}", self.place, self.order.0, shown.title, p.join(" "));
    }
    fn alone(&mut self, title: &str, p: &[(Do, bool)], f: impl FnOnce(&mut Self)) {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self))).is_err() {
            self.say(title, p, "PANIC".into());
        }
    }
    /// All of the dialog that the order opens. How many controls it has, and how many were changed.
    fn all(&mut self, known: &mut HashSet<(String, u8, String)>) -> (usize, usize) {
        let mut queue: std::collections::VecDeque<Path> = [vec![]].into();
        let (mut n, mut done) = (0, 0);
        let a = self.order.1;
        while let Some(p) = queue.pop_front() {
            let Some(s) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| to(&mut self.c.open(), a, &p))).unwrap_or(None) else { continue };
            let new: Vec<Told> = s.told.iter().filter(|t| known.insert((s.title.clone(), t.id, t.name.clone()))).cloned().collect();
            if new.is_empty() {
                continue;
            }
            n += new.len();
            let title = s.title.clone();
            if p.iter().all(|x| x.1) {
                self.alone(&title, &p, |o| o.check(&p));
            }
            for t in new {
                eprintln!("## [{}] {} | {title} | {} {:?} {:?} «{}» {}/{}", self.place, self.order.0, t.id, t.kind, t.name, t.now, t.at, t.options);
                let mut tried = false;
                if t.kind == Is::Tabs {
                    queue.extend((0..t.options).filter(|k| *k != t.at).map(|k| p.iter().cloned().chain([(Do::Page(t.id, k as u16), true)]).collect()));
                    tried = true;
                }
                if t.kind == Is::Button && !QUIET.iter().any(|x| t.name.contains(x)) && p.iter().filter(|x| matches!(x.0, Do::Press(_))).count() < 2 {
                    let mut q = p.clone();
                    q.push((Do::Press(t.id), false));
                    let next = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| to(&mut self.c.open(), a, &q)));
                    match next {
                        Err(_) => self.say(&title, &q, "PANIC".into()),
                        Ok(Some(s)) => {
                            let leads = s.title != title;
                            q.last_mut().unwrap().1 = leads;
                            if !leads {
                                self.alone(&title, &q, |o| o.check(&q));
                            }
                            queue.push_back(q);
                        }
                        Ok(None) => {}
                    }
                    tried = true;
                }
                for x in changes(&t) {
                    let mut q = p.clone();
                    q.push((x, false));
                    self.alone(&title, &q, |o| o.check(&q));
                    let more = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| to(&mut self.c.open(), a, &q))).unwrap_or(None);
                    if more.is_some_and(|m| m.told.iter().any(|t| !known.contains(&(m.title.clone(), t.id, t.name.clone())))) && q.len() < 5 {
                        queue.push_back(q);
                    }
                    tried = true;
                }
                if self.singles.is_empty() && t.kind == Is::Text && (s.numbers.contains(&t.id) || figure(&t.now).is_some() || t.now.is_empty()) {
                    for x in ODD {
                        self.alone(&title, &p, |o| o.odd(&p, &t, x));
                    }
                }
                if !tried {
                    eprintln!("~~ [{}] {title} | {:?} {:?} «{}» {}", self.place, t.kind, t.name, t.now, if t.kind == Is::Button { "not to be pressed".into() } else { format!("{} to choose", t.options) });
                }
                done += tried as usize;
            }
        }
        (n, done)
    }
}
/// Buttons that sound, look for something outside or take long.
const QUIET: &[&str] = &["Escuchar", "Reproducir", "Grabar", "Descargar", "Imprimir", "Enviar"];
/// Orders of `LEAVES` that do open a dialog about the document.
const THESE: &[&str] = &["SheetPrint", "SheetPaper", "ShowSettings"];

/// The same with pictures that have something in them: a colour that the sweep chooses, and others.
fn coloured(b: Vec<u8>) -> Vec<u8> {
    let all: Vec<String> = parts(&b).into_iter().map(|p| p.0).filter(|n| n.contains("/media/") && n.ends_with(".png")).collect();
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let im = image::RgbaImage::from_fn(60, 40, |x, y| image::Rgba(if (10..40).contains(&x) && (8..30).contains(&y) { [0x12, 0x34, 0x56, 255] } else { [200 + (x % 50) as u8, 220, 4 * y as u8, 255] }));
    let png = crate::clip::encode_png(&im).unwrap();
    for n in all {
        q.set(&n, png.clone());
    }
    q.write().unwrap()
}

/// `KEPT_DIR=`, `KEPT_PLACES=` and `KEPT_NAME=` as in `kept_orders`; `OPTION_KNOWN=` a folder with what other
/// places have already gone through, not to do it again.
#[test]
#[ignore = "run apart, with an empty home"]
fn every_option() {
    let Some(d) = std::env::var_os("KEPT_DIR").map(PathBuf::from) else { return };
    let Some(alone) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&alone)), "not on its own");
    std::fs::create_dir_all(&d).unwrap();
    let named = std::env::var("KEPT_NAME").unwrap_or_default();
    std::panic::set_hook(Box::new(|i| eprintln!("@@ PANIC {}", i.to_string().replace('\n', " "))));
    for p in std::env::var("KEPT_PLACES").unwrap().leak().split(';') {
        let t = std::time::Instant::now();
        let mut i = p.splitn(3, '/');
        let (kind, sample, keys) = (i.next().unwrap(), i.next().unwrap(), i.next().unwrap_or(""));
        let own = match kind { "writer" => "docx", "calc" => "xlsx", "impress" => "pptx", _ => "odg" };
        let file = d.join(format!("{kind}-{sample}.{own}"));
        let alone = if kind == "writer" { interop::writer::alone(sample) } else { None };
        let b = alone.unwrap_or_else(|| samples(kind).into_iter().find(|s| s.name == sample).unwrap_or_else(|| panic!("no {sample}")).ooxml);
        let b = if own == "odg" { odf::slides::from_pptx_drawing(&b).unwrap().bytes } else { b };
        let b = if std::env::var_os("OPTION_NAMED").is_some() { coloured(b) } else { b };
        std::fs::write(&file, b).unwrap();
        let c = Case { file, keys };
        let was = whole(&c.open().file().unwrap());
        let (parts, drawn) = base_of(&mut c.open()).unwrap();
        let mut base = Base { written: Parts::new(), parts, drawn, far: HashMap::new() };
        for ext in others(own) {
            let (o, _) = again(&mut c.open(), ext, &d).unwrap();
            let f = base.drawn.far(&o);
            base.far.insert(ext, f);
        }
        let mut known = HashSet::new();
        let (mut n, mut done, mut said) = (0, 0, 0);
        for (name, a) in c.open().orders() {
            let s = format!("{a:?}");
            if std::env::var_os("OPTION_NAMED").is_some() || !name.contains(&named) && !s.contains(&named) || LEAVES.iter().any(|x| s.contains(x)) && !THESE.iter().any(|x| s.contains(x)) {
                continue;
            }
            // A mark once for each dialog, among those that run at a time.
            let mut w = c.open();
            let Ok(Some(f)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| to(&mut w, a, &[]))) else { continue };
            if let Some(k) = std::env::var_os("OPTION_KNOWN").map(PathBuf::from) {
                let ids: Vec<String> = f.told.iter().map(|t| format!("{}{:?}", t.id, t.kind)).collect();
                let mark: String = format!("{kind} {} {}", f.title, ids.join(",")).chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(150).collect();
                if std::fs::OpenOptions::new().write(true).create_new(true).open(k.join(mark)).is_err() {
                    continue;
                }
            }
            let mut one = One { c: &c, base: &base, d: &d, place: p.into(), order: (format!("{name} ({s})"), a), said: 0, was: &was, singles: &[] };
            let r = one.all(&mut known);
            eprintln!("-- [{p}] {name} ({s}) «{}»: {} controls, {} changed, {} to look at, {:.0?}", f.title, r.0, r.1, one.said, t.elapsed());
            (n, done, said) = (n + r.0, done + r.1, said + one.said);
        }
        for (name, f) in NAMED.iter().filter(|_| std::env::var_os("OPTION_NAMED").is_some()) {
            OPENER.set(Some(*f));
            WITH_STYLES.set(*name == "style");
            let base = Base { written: Parts::new(), parts: super::said(&c.open().file().unwrap()), drawn: base.drawn.clone(), far: base.far.clone() };
            let a = Action::Undo;
            let mut w = c.open();
            if let Ok(Some(f)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| to(&mut w, a, &[]))) {
                let mut one = One { c: &c, base: &base, d: &d, place: p.into(), order: (name.to_string(), a), said: 0, was: &was, singles: &[] };
                let r = one.all(&mut known);
                eprintln!("-- [{p}] {name} «{}»: {} controls, {} changed, {} to look at, {:.0?}", f.title, r.0, r.1, one.said, t.elapsed());
                (n, done, said) = (n + r.0, done + r.1, said + one.said);
            } else {
                eprintln!("-- [{p}] {name}: none {:?}", w.app.tabs[w.app.current].note);
            }
            OPENER.set(None);
            WITH_STYLES.set(false);
        }
        eprintln!("== [{p}] {n} controls, {done} changed, {said} to look at, {:.0?}", t.elapsed());
    }
}

const RUN: [&str; 4] = [
    r#"<w:rPr><w:rFonts w:ascii="Carlito" w:hAnsi="Carlito"/><w:b/><w:color w:val="FF0000"/><w:sz w:val="28"/><w:u w:val="wave" w:color="00FF00"/></w:rPr>"#,
    r#"<w:rPr><w:rFonts w:ascii="Caladea" w:hAnsi="Caladea"/><w:i/><w:smallCaps/><w:strike/><w:spacing w:val="20"/><w:position w:val="4"/><w:sz w:val="17"/><w:highlight w:val="yellow"/><w:lang w:val="en-GB"/></w:rPr>"#,
    r#"<w:rPr><w:caps/><w:dstrike/><w:color w:val="0000FF"/><w:w w:val="80"/><w:sz w:val="40"/><w:bdr w:val="single" w:sz="4" w:space="0" w:color="00AA00"/><w:em w:val="dot"/></w:rPr>"#,
    "",
];
const PARA: [&str; 4] = [
    r#"<w:pPr><w:keepNext/><w:pBdr><w:top w:val="single" w:sz="12" w:space="3" w:color="FF0000"/></w:pBdr><w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/><w:spacing w:before="120" w:after="60" w:line="360" w:lineRule="auto"/><w:ind w:left="567" w:right="284" w:firstLine="283"/><w:jc w:val="center"/></w:pPr>"#,
    r#"<w:pPr><w:pageBreakBefore/><w:widowControl w:val="0"/><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="5000"/></w:tabs><w:spacing w:before="0" w:after="240" w:line="400" w:lineRule="exact"/><w:ind w:left="1134" w:hanging="567"/><w:jc w:val="both"/><w:outlineLvl w:val="2"/></w:pPr>"#,
    r#"<w:pPr><w:keepLines/><w:suppressLineNumbers/><w:suppressAutoHyphens/><w:pBdr><w:left w:val="double" w:sz="6" w:space="7" w:color="0000FF"/><w:bottom w:val="dashed" w:sz="24" w:space="1" w:color="00AA00"/></w:pBdr><w:spacing w:line="300" w:lineRule="atLeast"/><w:contextualSpacing/><w:jc w:val="right"/></w:pPr>"#,
    "",
];
/// A document with things that are not alike, the keys that choose them all, and those of each one.
fn unalike(kind: &str) -> (&'static str, Vec<u8>, &'static str, Vec<&'static str>) {
    let word = |body: String| {
        let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
        let (a, z) = (x.find("<w:body>").unwrap() + 8, x.find("<w:sectPr").unwrap());
        q.set("word/document.xml", format!("{}{body}{}", &x[..a], &x[z..]).into_bytes());
        q.write().unwrap()
    };
    let text = |k: usize| format!("<w:p>{}<w:r>{}<w:t>Text{k}</w:t></w:r></w:p>", PARA[k], RUN[k]);
    match kind {
        "writer" => ("docx", word((0..4).map(text).collect()), "^Home +Down +Down +Down +End", vec!["^Home +End", "^Home Down +End", "^Home Down Down +End", "^Home Down Down Down +End"]),
        // The cells of a column, each with its own look.
        "cells" => {
            let look = [r##"<w:tcBorders><w:top w:val="double" w:sz="6" w:space="0" w:color="FF0000"/></w:tcBorders><w:shd w:val="clear" w:color="auto" w:fill="FFFF00"/><w:tcMar><w:left w:w="300" w:type="dxa"/></w:tcMar><w:vAlign w:val="center"/>"##, r#"<w:shd w:val="pct25" w:color="FF0000" w:fill="00FF00"/><w:tcMar><w:top w:w="100" w:type="dxa"/></w:tcMar><w:vAlign w:val="bottom"/>"#, ""];
            let rows: String = (0..3).map(|k| format!(r#"<w:tr><w:trPr><w:trHeight w:val="{}" w:hRule="{}"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/>{}</w:tcPr>{}</w:tc><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>b{k}</w:t></w:r></w:p></w:tc></w:tr>"#, 600 + 200 * k, if k == 1 { "exact" } else { "atLeast" }, look[k], text(k).replace("<w:pageBreakBefore/>", ""))).collect();
            ("docx", word(format!(r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="2000"/></w:tblGrid>{rows}</w:tbl><w:p/>"#)), "^Home +Down +Down", vec!["^Home +End", "^Home Down +End", "^Home Down Down +End"])
        }
        "calc" => {
            let mut q = ::spreadsheet::blank::template("Hoja1");
            let sheet = r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"/></sheetViews><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="20" customWidth="1"/></cols><sheetData><row r="1" ht="33.75" customHeight="1"><c r="A1" s="1"><v>45999.5</v></c></row><row r="2"><c r="A2" s="2" t="inlineStr"><is><t>web</t></is></c></row><row r="3" ht="20" customHeight="1"><c r="A3" s="3"><v>3</v></c></row><row r="4"><c r="A4"><v>0.5</v></c></row></sheetData><dataValidations count="2"><dataValidation type="whole" allowBlank="1" showInputMessage="1" showErrorMessage="1" errorTitle="et" error="e" sqref="A1"><formula1>1</formula1><formula2>99999</formula2></dataValidation><dataValidation type="list" errorStyle="warning" showErrorMessage="1" promptTitle="pt" prompt="p" sqref="A3"><formula1>"3,4"</formula1></dataValidation></dataValidations></worksheet>"#;
            let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy\-mm\-dd"/></numFmts><fonts count="4"><font><sz val="11"/><name val="Calibri"/></font><font><b/><u val="double"/><sz val="13.5"/><color rgb="FFFF0000"/><name val="Cambria"/></font><font><i/><strike/><vertAlign val="superscript"/><sz val="8"/><name val="Arial"/></font><font><outline/><sz val="20"/><color theme="4"/><name val="Calibri"/></font></fonts><fills count="5"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFFFF00"/></patternFill></fill><fill><patternFill patternType="darkGrid"><fgColor rgb="FFFF0000"/><bgColor rgb="FF00FF00"/></patternFill></fill><fill><gradientFill degree="90"><stop position="0"><color rgb="FFFF0000"/></stop><stop position="1"><color rgb="FF0000FF"/></stop></gradientFill></fill></fills><borders count="3"><border><left/><right/><top/><bottom/><diagonal/></border><border><left style="mediumDashDot"><color rgb="FF00FF00"/></left><right/><top/><bottom/><diagonal/></border><border diagonalUp="1"><left/><right style="double"><color rgb="FF0000FF"/></right><top/><bottom/><diagonal style="thin"><color rgb="FF0000FF"/></diagonal></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="4"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="164" fontId="1" fillId="2" borderId="1" xfId="0" applyAlignment="1" applyProtection="1"><alignment horizontal="left" vertical="top" indent="3"/><protection locked="0"/></xf><xf numFmtId="49" fontId="2" fillId="3" borderId="2" xfId="0" applyAlignment="1"><alignment horizontal="right" vertical="center" wrapText="1"/></xf><xf numFmtId="10" fontId="3" fillId="4" borderId="0" xfId="0" applyAlignment="1" applyProtection="1"><alignment textRotation="45" shrinkToFit="1" readingOrder="2"/><protection hidden="1"/></xf></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;
            q.set("xl/worksheets/sheet1.xml", sheet.as_bytes().to_vec());
            q.set("xl/styles.xml", styles.as_bytes().to_vec());
            ("xlsx", q.write().unwrap(), "^Home +Down +Down +Down", vec!["^Home", "^Home Down", "^Home Down Down", "^Home Down Down Down"])
        }
        "slides" => {
            use presentation::edit::{Background, Editor, Footer, FooterDate};
            use presentation::transition::{Direction, Kind, Transition};
            let mut e = Editor::blank();
            for k in 0..3 {
                e.new_slide(Some(k), 1).unwrap();
            }
            e.set_background(1, Background::Color(0xDDEEFF)).unwrap();
            e.set_transition(1, Transition { kind: Kind::Push, dir: Direction::Up, ms: 700 }).unwrap();
            e.set_advance(&[1], Some(4000)).unwrap();
            e.set_transition(2, Transition { kind: Kind::Fade, dir: Direction::Left, ms: 1500 }).unwrap();
            e.set_footer(&[2], &Footer { date: Some(FooterDate::Fixed("1 de mayo".into())), number: true, text: Some("Pie".into()) }, false).unwrap();
            e.set_footer(&[3], &Footer { date: None, number: true, text: None }, false).unwrap();
            ("pptx", e.bytes().unwrap(), "Down +Down +Down", vec!["Down", "Down Down", "Down Down Down"])
        }
        // `impress/shape-looks` and the like: all of its shapes.
        place => {
            let (k, n) = place.split_once('/').unwrap();
            let b = samples(k).into_iter().find(|s| s.name == n).unwrap().ooxml;
            let (own, b) = if k == "draw" { ("odg", odf::slides::from_pptx_drawing(&b).unwrap().bytes) } else { ("pptx", b) };
            (own, b, "^a", vec![])
        }
    }
}

/// `KEPT_DIR=`, `KEPT_NAME=` and `OPTION_KIND=writer;cells;calc;slides;impress/shape-looks`: every control changed
/// with several things chosen that are not alike.
#[test]
#[ignore = "run apart, with an empty home"]
fn several_at_once() {
    let Some(d) = std::env::var_os("KEPT_DIR").map(PathBuf::from) else { return };
    let Some(alone) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&alone)), "not on its own");
    std::fs::create_dir_all(&d).unwrap();
    let named = std::env::var("KEPT_NAME").unwrap_or_default();
    std::panic::set_hook(Box::new(|i| eprintln!("@@ PANIC {}", i.to_string().replace('\n', " "))));
    for kind in std::env::var("OPTION_KIND").unwrap().split(';') {
        let t = std::time::Instant::now();
        let (own, b, keys, mut singles) = unalike(kind);
        let file = d.join(format!("{}.{own}", kind.replace('/', "-")));
        std::fs::write(&file, b).unwrap();
        let c = Case { file, keys };
        if singles.is_empty() {
            let n = c.open().app.slides().unwrap().sel.len();
            singles = (1..=n).map(|k| &*"Tab ".repeat(k).leak()).collect();
        }
        let b = c.open().file().unwrap();
        let base = Base { written: Parts::new(), parts: said(&b), drawn: Drawn { pages: vec![] }, far: HashMap::new() };
        let was = whole(&b);
        let mut known = HashSet::new();
        let (mut n, mut done, mut told) = (0, 0, 0);
        let mut w = c.open();
        for k in ["", "Esc"].into_iter().chain(singles.iter().copied()) {
            w.keys(k);
            if let Some(View::Word(v)) = w.app.view() {
                eprintln!("-- {k}: {:?}", v.current_selection());
            }
        }
        for (name, a) in c.open().orders() {
            let s = format!("{a:?}");
            if !name.contains(&named) && !s.contains(&named) || LEAVES.iter().any(|x| s.contains(x)) && !THESE.iter().any(|x| s.contains(x)) {
                continue;
            }
            // Not what puts something new, which is another thing done twice.
            let mut w = c.open();
            let Ok(Some(f)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| to(&mut w, a, &[]))) else { continue };
            if accept(&mut w).is_err() || w.app.tabs.len() != 1 || w.file().is_ok_and(|b| unlike(&base.parts, &said(&b)).is_some()) {
                eprintln!("-- [{kind}] {name} ({s}) «{}»: not as it is", f.title);
                continue;
            }
            let mut one = One { c: &c, base: &base, d: &d, place: kind.into(), order: (format!("{name} ({s})"), a), said: 0, was: &was, singles: &singles };
            let r = one.all(&mut known);
            eprintln!("-- [{kind}] {name} ({s}) «{}»: {} controls, {} changed, {} to look at, {:.0?}", f.title, r.0, r.1, one.said, t.elapsed());
            (n, done, told) = (n + r.0, done + r.1, told + one.said);
        }
        eprintln!("== [{kind}] {n} controls, {done} changed, {told} to look at, {:.0?}", t.elapsed());
    }
}

#[path = "never_hangs_tests.rs"]
mod never_hangs;
