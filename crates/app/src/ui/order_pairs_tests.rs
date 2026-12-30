//! Orders of the menus given one after another, with undo and redo among them: two or three at random,
//! always the same ones for a seed, in the documents and places of `kept_orders`. Undoing goes back
//! through each state the document was in, doing it again goes forward through them, what is drawn is the
//! same both ways, and what is saved is what was on screen. What goes wrong is told with the fewest
//! orders that still make it happen; what one order does by itself is for `kept_orders`.
use super::*;

#[derive(Clone, Debug)]
enum Do {
    Order(Action, How),
    Keys(&'static str),
    Mouse(mouse_orders::Gesture),
    Undo,
    Redo,
}
impl Do {
    /// How it is written in `PAIRS_ONLY`.
    fn said(&self) -> String {
        match self {
            Do::Order(a, How::AsIs) => format!("{a:?}"),
            Do::Order(a, h) => format!("{a:?} {h:?}"),
            Do::Keys(k) => format!("Keys {k}"),
            Do::Mouse(g) => g.said(),
            d => format!("{d:?}"),
        }
    }
    fn read(s: &str, orders: &[(String, Action)]) -> Do {
        if let Some(k) = s.strip_prefix("Keys ") {
            return Do::Keys(k.to_string().leak());
        }
        if let Some(g) = mouse_orders::Gesture::read(s) {
            return Do::Mouse(g);
        }
        let hows = [How::AsIs, How::Type("3"), How::Type("Texto"), How::Type("\t2")];
        match s {
            "Undo" => Do::Undo,
            "Redo" => Do::Redo,
            _ => orders.iter().flat_map(|(_, a)| hows.iter().map(|h| Do::Order(*a, h.clone()))).find(|d| d.said() == s).unwrap_or_else(|| panic!("no order {s}")),
        }
    }
}

/// The same numbers for a seed in every machine.
struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn of<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.below(v.len())]
    }
}

/// A fault: of what kind, to compare it with those of fewer orders, and what is seen.
type Fault = (String, String);

/// What each number of orders costs at most, in seconds of processor, in one of these small documents.
const SLOW: f64 = 2.;

fn undo(w: &mut Walk) {
    w.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    w.settle();
}
fn redo(w: &mut Walk) {
    w.app.key(Key::Char('y'), Mods { ctrl: true, ..Default::default() }, None);
    w.settle();
}
/// Leaves no dialog nor cell half written.
fn calm(w: &mut Walk) {
    let cell = |w: &Walk| w.app.tabs.get(w.app.current).is_some_and(|t| t.cell.is_some());
    if cell(w) {
        w.keys("Enter");
    }
    for _ in 0..4 {
        if w.app.modal() || cell(w) || w.app.sheet_name.is_some() {
            w.keys("Esc");
        }
    }
}
fn same(a: &Parts, b: &Parts) -> bool {
    left(a, b).is_none()
}
/// What is not the same when `b` is `a` undone: lists and looks of cells that nothing uses any more may stay.
fn left(a: &Parts, b: &Parts) -> Option<String> {
    let mut b = b.clone();
    for n in ["word/numbering.xml", "xl/styles.xml"] {
        let pieces = |p: &Parts| -> Vec<String> {
            let x = p.get(n).map(|x| String::from_utf8_lossy(x).into_owned()).unwrap_or_default();
            // How many there are changes with them.
            let x = x.replace("<w:abstractNum ", "\0<w:abstractNum ").replace("<w:num ", "\0<w:num ").replace("</w:numbering>", "\0").replace('<', if n.starts_with("xl") { "\0<" } else { "<" });
            x.split('\0').filter(|s| !s.contains(" count=") && !s.starts_with("</")).map(String::from).collect()
        };
        let there: std::collections::HashSet<String> = pieces(&b).into_iter().collect();
        if pieces(a).iter().all(|l| there.contains(l)) {
            b.remove(n);
            b.extend(a.get_key_value(n).map(|(n, x)| (n.clone(), x.clone())));
        }
    }
    left_by(a, &b)
}
/// What of a file says what the document is, the look of its styles, lists and settings too, which an order may change
/// and nothing else.
fn all_said(b: &[u8]) -> Parts {
    let mut m: Parts = parts(b).into_iter().filter(|(n, _)| ["word/numbering", "word/styles", "word/settings", "xl/styles", "customXml/item"].iter().any(|s| n.starts_with(s))).collect();
    for b in m.values_mut() {
        // That changes are being tracked is of who writes, not undone in other programs either.
        *b = plain(&String::from_utf8_lossy(b)).replace("<w:trackRevisions/>", "").into_bytes();
    }
    m.extend(said(b));
    // The layout of each slide.
    for (n, b) in parts(b).into_iter().filter(|(n, _)| n.starts_with("ppt/slides/_rels/")) {
        let s = String::from_utf8_lossy(&b).into_owned();
        m.insert(n, s.split('"').filter(|t| t.contains("slideLayouts/")).collect::<String>().into_bytes());
    }
    for (n, b) in m.iter_mut() {
        if n.starts_with("ppt/") || n.starts_with("xl/worksheets/") {
            *b = columns_together(&settled(&String::from_utf8_lossy(b))).into_bytes();
        }
    }
    // Which sheet is in front, and which piece of a split one.
    for (n, b) in m.iter_mut().filter(|x| x.0.starts_with("xl/w")) {
        let s = ["topLeft", "topRight", "bottomLeft", "bottomRight"].iter().fold(String::from_utf8_lossy(b).replace(" tabSelected=\"1\"", ""), |s, k| s.replace(&format!(" activePane=\"{k}\""), ""));
        let at = if n == "xl/workbook.xml" { s.find(" activeTab=\"") } else { None };
        let end = at.and_then(|k| s[k + 12..].find('"').map(|e| k + 13 + e));
        *b = at.zip(end).map_or(s.clone(), |(a, e)| s[..a].to_string() + &s[e..]).into_bytes();
    }
    m
}
/// Columns side by side that say the same, as one: they may be written in one piece or in several, and with a last
/// decimal that is not the same.
fn columns_together(s: &str) -> String {
    let Some((before, cols, after)) = s.split_once("<cols>").and_then(|(a, r)| r.split_once("</cols>").map(|(b, c)| (a, b, c))) else { return s.to_string() };
    let number = |c: &str, n: &str| c.split_once(n).and_then(|x| x.1.split('"').next()?.parse::<u32>().ok()).unwrap_or(0);
    let mut v: Vec<(u32, u32, String)> = vec![];
    for c in cols.split_inclusive("/>") {
        let (a, b) = (number(c, " min=\""), number(c, " max=\""));
        let mut rest = c.replace(&format!(" min=\"{a}\""), "").replace(&format!(" max=\"{b}\""), "");
        let width = rest.split_once(" width=\"").and_then(|x| x.1.split('"').next()).unwrap_or("").to_string();
        if let Ok(n) = width.parse::<f64>() {
            rest = rest.replace(&format!(" width=\"{width}\""), &format!(" width=\"{n:.2}\""));
        }
        match v.last_mut() {
            Some(l) if l.1 + 1 == a && l.2 == rest => l.1 = b,
            _ => v.push((a, b, rest)),
        }
    }
    let cols: String = v.iter().map(|(a, b, c)| format!("{a}-{b}{c}")).collect();
    format!("{before}<cols>{cols}</cols>{after}")
}
/// Without what is worked out again as it is drawn, in the order that comes next: the height of a box that
/// grows with its text and the text of a field. Nor the rows that say nothing.
fn settled(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for (i, shape) in s.split("<p:sp>").enumerate() {
        if i > 0 {
            o.push_str("<p:sp>");
        }
        let grows = shape.find("<a:spAutoFit").and(shape.find("<a:ext cx=")).and_then(|k| Some((k + shape[k..].find(" cy=")?, k + shape[k..].find("/>")?)));
        let (a, b) = grows.filter(|(a, b)| a < b).map_or((shape, ""), |(a, b)| (&shape[..a], &shape[b..]));
        o.push_str(a);
        o.push_str(b);
    }
    let mut v: Vec<&str> = vec![];
    let mut field = false;
    for t in o.split_inclusive('<') {
        let named = |n: &str| t.strip_prefix(n).is_some_and(|r| r.starts_with([' ', '>', '/']));
        if t.strip_prefix("row r=\"").and_then(|r| r.strip_suffix("\"/><")).is_some_and(|r| r.parse::<u32>().is_ok()) {
            continue;
        }
        field = named("a:fld") || field && !t.starts_with("/a:fld");
        v.push(if field && named("a:t") { "a:t><" } else { t });
    }
    v.concat()
}
/// Does them all and looks at everything. `None` if they cannot be done.
fn follow(c: &Case, base: &Base, seq: &[Do], d: &std::path::Path, exts: &[&'static str]) -> Option<Vec<Fault>> {
    let mut bad: Vec<Fault> = vec![];
    let mut w = c.open();
    let trace = std::env::var_os("PAIRS_TRACE").is_some();
    let mut last = base.parts.clone();
    let mut state = |w: &mut Walk| {
        let p = all_said(&w.file()?);
        if trace {
            eprintln!("   now {}", unlike(&last, &p).unwrap_or("the same".into()));
            last = p.clone();
        }
        Ok::<_, String>(p)
    };
    // The states there have been, and how many times to undo from each one to the one before.
    let mut been: Vec<Parts> = vec![base.parts.clone()];
    let mut undone: Vec<usize> = vec![];
    for s in seq {
        let t = testdir::CpuTimer::start();
        if trace {
            eprintln!("-- {} (focus {:?} modal {} menu {} dialogs {:?})", s.said(), w.app.focus, w.app.modal(), w.app.menu.is_some(), (w.app.dialog.is_some(), w.app.imp.dialog.is_some(), w.app.common.dialog.is_some(), w.app.writer.dialog.is_some(), w.app.writer_layout.dialog.is_some(), w.app.query.is_some()));
        }
        match s {
            Do::Order(a, how) => {
                // One that opens no dialog, or whose dialog does not take that, is done as it is.
                give(&mut w, *a, how);
            }
            Do::Keys(k) => w.keys(k),
            Do::Mouse(g) => {
                bad.extend(g.make(&mut w));
            }
            Do::Undo => {
                let Some(before) = been.len().checked_sub(2) else { continue };
                let mut n = 0;
                let mut first = None;
                loop {
                    undo(&mut w);
                    n += 1;
                    match state(&mut w) {
                        Err(e) => return Some(vec![("SAVE UNDONE".into(), e)]),
                        Ok(p) if same(&been[before], &p) => break,
                        Ok(p) => {
                            let l = first.get_or_insert_with(|| left(&been[before], &p).unwrap_or_default());
                            if seq.iter().any(|s| matches!(s, Do::Mouse(g) if g.undoes())) {
                                return Some(bad);
                            }
                            if n == 8 {
                                bad.push(("UNDO ONE".into(), format!("{l} AND IN THE END {}", left(&been[before], &p).unwrap_or_default())));
                                return Some(bad);
                            }
                        }
                    }
                }
                been.pop();
                undone.push(n);
                continue;
            }
            Do::Redo => {
                for _ in 0..undone.pop().unwrap_or(0) {
                    redo(&mut w);
                }
            }
        }
        calm(&mut w);
        let t = t.elapsed().as_secs_f64();
        if t > SLOW {
            bad.push((format!("SLOW {}", s.said()), format!("{t:.1} s")));
        }
        if w.app.tabs.len() != 1 {
            return None;
        }
        match state(&mut w) {
            Err(e) => return Some(vec![("SAVE".into(), e)]),
            Ok(p) => {
                if let (Do::Mouse(g), Some(l)) = (s, left(been.last()?, &p)) {
                    if g.leaves_nothing() {
                        bad.push((format!("LEFT {}", g.kind()), l));
                    }
                }
                if !matches!(s, Do::Redo) && !same(been.last()?, &p) {
                    undone.clear();
                }
                if !same(been.last()?, &p) {
                    been.push(p);
                }
            }
        }
    }
    if been.len() < 2 || seq.iter().any(|s| matches!(s, Do::Mouse(g) if g.undoes())) {
        return Some(bad);
    }
    let end = been.last()?.clone();
    let live = match w.drawn() {
        Ok(p) => p,
        Err(e) => return Some(vec![("PAGES".into(), e)]),
    };
    if state(&mut w).ok().is_none_or(|p| !same(&end, &p)) {
        // What Escape leaves is another thing: not of these orders.
        return Some(bad);
    }
    // One undone and done again, and then all of them.
    for all in [false, true] {
        let to = if all { 0 } else { been.len() - 2 };
        let mut want = been.len() - 2;
        let mut times = 0;
        // What is not the same after the first of the steps that should have got there.
        let mut first: Option<(usize, String)> = None;
        loop {
            undo(&mut w);
            times += 1;
            let p = match state(&mut w) {
                Ok(p) => p,
                Err(e) => return Some(vec![("SAVE UNDONE".into(), e)]),
            };
            if same(&been[want], &p) {
                if want == to {
                    break;
                }
                want -= 1;
                continue;
            }
            if let Some(k) = (0..want).rev().find(|k| same(&been[*k], &p)) {
                // Letters typed one after another go away together.
                if !seq.iter().any(|s| matches!(s, Do::Keys(_))) {
                    let passed = first.take().map(|f| format!(", and what is passed is not {}: {}", f.0, f.1)).unwrap_or_default();
                    bad.push(("TOGETHER".into(), format!("one undo goes from state {} to {k}{passed}", want + 1)));
                }
                if k <= to {
                    break;
                }
                want = k - 1;
                continue;
            }
            if first.as_ref().is_none_or(|f| f.0 != want) {
                first = Some((want, left(&been[want], &p).unwrap_or_default()));
            }
            if times > 8 * been.len() {
                let l = first.map(|f| f.1).unwrap_or_default();
                bad.push(("UNDO".into(), format!("to state {want}: {l} AND IN THE END {}", left(&been[want], &p).unwrap_or_default())));
                return Some(bad);
            }
        }
        if all {
            match w.drawn() {
                Ok(p) => {
                    if let Some(l) = base.drawn.other(&p) {
                        bad.push(("UNDONE LOOKS".into(), l));
                    }
                }
                Err(e) => bad.push(("PAGES".into(), e)),
            }
            if !base.written.is_empty() {
                let own = c.file.extension()?.to_string_lossy().into_owned();
                match written(&mut w, &own, d) {
                    Ok(mut p) => {
                        // Neither here: that changes are recorded, when there are none, nor how the columns are put together.
                        let less = |p: &mut Parts| {
                            for b in p.values_mut() {
                                let s = String::from_utf8_lossy(b).replace("<text:tracked-changes/>", "").replace(" text:track-changes=\"false\"", "").replace("<table:tracked-changes/>", "");
                                *b = s.split_inclusive('>').filter(|t| !(own == "ods" && t.starts_with("<table:table-column "))).collect::<String>().into_bytes();
                            }
                        };
                        let mut was = base.written.clone();
                        less(&mut was);
                        less(&mut p);
                        bad.extend(written_again(&was, &p).map(|l| ("WRITTEN".into(), l)))
                    }
                    Err(e) => bad.push(("SAVE UNDONE".into(), e)),
                }
            }
        }
        for _ in 0..times {
            redo(&mut w);
        }
        match state(&mut w) {
            Ok(p) => {
                if let Some(l) = left(&end, &p) {
                    bad.push(("REDO".into(), l));
                    return Some(bad);
                }
            }
            Err(e) => return Some(vec![("SAVE REDONE".into(), e)]),
        }
    }
    match w.drawn() {
        Ok(p) => bad.extend(live.other(&p).map(|l| ("REDONE LOOKS".into(), l))),
        Err(e) => bad.push(("PAGES".into(), e)),
    }
    for ext in exts {
        match again(&mut w, ext, d) {
            Err(e) => bad.push((format!("SAVE {ext}"), e)),
            Ok((o, lost)) => {
                let f = base.far.get(ext).cloned().unwrap_or_default();
                let (far, n, words) = live.far(&o);
                let more: Vec<&String> = words.iter().filter(|w| !f.2.contains(w) && ![".od", ".docx", ".xlsx", ".pptx"].iter().any(|x| w.contains(x))).collect();
                // The same letters in other pieces.
                let of = |k: char| more.iter().filter(|w| w.starts_with(k)).map(|w| &w[1..]).collect::<String>();
                let more = if of('-') == of('+') { vec![] } else { more };
                if n > f.1 || far > f.0 * 6 / 5 + 60 || !more.is_empty() {
                    let told = if lost.is_empty() { String::new() } else { format!(" (told: {})", lost.join("; ")) };
                    bad.push((format!("AGAIN {ext}"), format!("{far} (was {}) pages {} / {} words {:?}{told} {}", f.0, live.pages.len(), o.pages.len(), more.iter().take(12).collect::<Vec<_>>(), live.other(&o).unwrap_or_default())));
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
    Some(bad)
}
thread_local! {
    static PANICS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(vec![]) };
}
fn tried(c: &Case, base: &Base, seq: &[Do], d: &std::path::Path, exts: &[&'static str]) -> Option<Vec<Fault>> {
    PANICS.with(|p| p.borrow_mut().clear());
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| follow(c, base, seq, d, exts))) {
        Ok(v) => v,
        Err(_) => Some(vec![("PANIC".into(), PANICS.with(|p| p.borrow().join(" | ")))]),
    }
}
/// The fewest of them that go wrong in the same way.
fn fewest(c: &Case, base: &Base, seq: &[Do], kind: &str, d: &std::path::Path, alone: &mut HashMap<String, Vec<Fault>>) -> (Vec<Do>, Option<String>) {
    let exts: Vec<&'static str> = ["docx", "odt", "xlsx", "ods", "pptx", "odp", "odg"].into_iter().filter(|e| kind.ends_with(&format!(" {e}"))).collect();
    let mut some: Vec<u32> = (1..(1u32 << seq.len()) - 1).collect();
    some.sort_by_key(|m| m.count_ones());
    for m in some {
        let less: Vec<Do> = (0..seq.len()).filter(|i| m >> i & 1 == 1).map(|i| seq[i].clone()).collect();
        let key = format!("{kind} {}", less.iter().map(Do::said).collect::<Vec<_>>().join(" ;; "));
        if !alone.contains_key(&key) {
            let r = tried(c, base, &less, d, &exts).unwrap_or_default();
            alone.insert(key.clone(), r);
        }
        if let Some(f) = alone[&key].iter().find(|f| f.0 == kind) {
            return (less, Some(f.1.clone()));
        }
    }
    (seq.to_vec(), None)
}

/// What is done with the keyboard between orders.
const KEYS: &[(&str, &[&str])] = &[
    ("writer", &["'zq", "Enter", "Delete", "^x ^v", "^c ^End ^v", "^x ^Down ^v", "^Down", "^a", "^Right ^+Right", "Down", "Tab"]),
    ("calc", &["'12", "'=1+1", "'zq", "Delete", "^x Down ^v", "^c Right ^v", "Down", "+Down +Right", "^a", "^Home", "Right"]),
    ("impress", &["'zq", "Enter", "Delete", "^x ^v", "^c ^v", "Tab", "^a", "Right", "PageDown", "PageUp", "F2 ^a"]),
    ("draw", &["'zq", "Enter", "Delete", "^x ^v", "^c ^v", "Tab", "^a", "Right", "F2 ^a"]),
];
/// What opens a menu, or changes how the document is looked at and not the document.
const LOOKS: &[&str] = &["Menu", "Zoom(", "Pencil", "Properties)", "InsertDocument", "Tone(", "Mode(", "Rulers", "Snap(Grid", "Palette", "Navigator", "WordCount", "Thesaurus", "Compare(", "FormulaBar", "ToPage(", "ShowChanges", "Protect)", "Reading(", "PageView", "EnterGroup", "LeaveGroup"];
/// Orders that touch the same things: one of the pieces is in what the order is called.
const TOGETHER: &[(&str, &[&str])] = &[
    ("writer", &["Track", "Decide", "TableCells", "Cells(", "Merge", "Divide", "RemoveTable", "Table", "Split", "Sort"]),
    ("writer", &["Track", "Decide", "ListText", "Lists(", "Indent", "PageBreak", "Style", "Note(", "ClearFormat"]),
    ("writer", &["Section", "Columns", "ColumnBreak", "Page(", "PageBreak", "HeaderFooter", "EvenOdd", "DifferentFirst", "LineNumbering", "Cover", "BlankPage", "Watermark"]),
    ("writer", &["ListText", "Lists(", "Style", "Indent", "HAlign", "DropCap", "LineRule", "Direction", "ClearFormat", "Paragraph", "SortText", "Caps"]),
    ("writer", &["Note", "Comment", "Cut", "Paste", "TextToTable", "TableToText", "Citation", "Reference", "Legend", "Field", "Contents", "Index", "UpdateAll", "Bookmarks"]),
    ("calc", &["Hide(", "Filter", "Rows(", "Columns(", "Sort", "Group", "Outline", "Detail", "Subtotals", "AllRows", "Reapply", "Duplicates", "Optimal"]),
    ("calc", &["Merge", "Sort", "Rows(", "Columns(", "Cells(Delete", "Cells(Insert", "Cells(Fill", "FlashFill", "Unmerge", "WrapText", "Transpose", "Table("]),
    ("calc", &["Chart(", "Pivot", "Sheet", "Rows(", "Columns(", "Names", "Hide(", "Validation", "Conditional", "Sparklines", "DataTable", "Refresh"]),
    ("calc", &["ApplyStyle", "NewCellStyle", "UpdateStyle", "Format(", "Decimals", "Bold", "Borders", "ClearFormat", "Merge", "Clear", "PasteAs", "Letters", "Autoformat"]),
    ("calc", &["Changes(", "Rows(", "Columns(", "Cells(", "Note", "Protect", "Thread", "Quick("]),
    ("impress", &["Group", "Effect", "AddEffect", "Animation", "Duplicate", "DeleteShapes", "ToFront", "Step(", "Combine", "ToPicture", "ToCurve", "JoinTexts"]),
    ("impress", &["Duplicate)", "DeleteSlide", "MoveOne", "MoveTo", "Section(", "Layout(", "New(", "Expand", "Summary", "Hide", "Transition", "Versus", "Shows"]),
    ("impress", &["Master(", "Background", "Layout(", "Reset", "Footer", "Field(", "Emphasis", "Designs", "Colors", "Start("]),
    ("impress", &["ListText", "Number(", "Sign(", "NoList", "Indent", "HAlign", "Paragraph", "Direction", "JoinTexts", "Fontwork", "Size("]),
    ("draw", &["Group", "Flip", "Rotate", "Align(", "Distribute", "Combine", "ToCurve", "Slant", "Connector", "ToFront", "Duplicate", "DeleteShapes", "SameSize", "Together", "Apart"]),
    ("draw", &["NewPage", "DeleteSlide", "Layers", "MoveTo", "Split", "Extract", "TurnPage", "PageDialog", "Background", "Footer", "Duplicate", "ToPage"]),
    ("draw", &["Fill", "Width", "DashStyle", "Arrowheads", "Style", "Brush", "PasteLook", "ChangeShape", "UsualShape", "Fontwork", "Measure", "Area", "Line"]),
];

fn order(dice: &mut Dice, orders: &[(String, Action)], among: Option<&[&str]>) -> Option<Do> {
    // First which kind of order, and then one of them: there are more colours than anything else.
    let kind = |a: &Action| format!("{a:?}").chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    let of: Vec<(String, &(String, Action))> = orders.iter().map(|o| (kind(&o.1), o)).filter(|(k, _)| among.is_none_or(|v| v.iter().any(|s| k.contains(s)))).collect();
    let mut kinds: Vec<&String> = of.iter().map(|x| &x.0).collect();
    kinds.sort();
    kinds.dedup();
    if kinds.is_empty() {
        return None;
    }
    let k = (*dice.of(&kinds)).clone();
    let these: Vec<&(String, Action)> = of.iter().filter(|x| x.0 == k).map(|x| x.1).collect();
    let (_, a) = *dice.of(&these);
    let how = [How::AsIs, How::AsIs, How::AsIs, How::Type("3"), How::Type("Texto"), How::Type("\t2")][dice.below(6)].clone();
    Some(Do::Order(*a, how))
}
fn sequence(kind: &str, dice: &mut Dice, orders: &[(String, Action)]) -> Vec<Do> {
    let keys = KEYS.iter().find(|k| k.0 == kind).unwrap().1;
    let near: Vec<&[&str]> = TOGETHER.iter().filter(|t| t.0 == kind).map(|t| t.1).collect();
    let among = (dice.below(3) > 0 && !near.is_empty()).then(|| *dice.of(&near));
    let mut v: Vec<Do> = vec![];
    for i in 0..2 + usize::from(dice.below(3) == 0) {
        if i > 0 && dice.below(4) == 0 {
            v.push(Do::Keys(dice.of(keys)));
        }
        let d = order(dice, orders, among).or_else(|| order(dice, orders, None));
        v.extend(d);
        match dice.below(8) {
            0 => v.extend([Do::Undo, Do::Redo]),
            1 if i > 0 => v.push(Do::Undo),
            _ => {}
        }
    }
    v
}
fn opened(d: &std::path::Path, kind: &str, sample: &str, keys: &'static str, odf: bool) -> Case {
    let own = match kind { "writer" => "docx", "calc" => "xlsx", "impress" => "pptx", _ => "odg" };
    let mut file = d.join(format!("{kind}-{sample}.{own}"));
    let alone = if kind == "writer" { interop::writer::alone(sample) } else { None };
    let b = alone.unwrap_or_else(|| samples(kind).into_iter().find(|s| s.name == sample).unwrap_or_else(|| panic!("no {sample}")).ooxml);
    let b = if own == "odg" { ::odf::slides::from_pptx_drawing(&b).unwrap().bytes } else { b };
    std::fs::write(&file, b).unwrap();
    if odf && own != "odg" {
        let to = file.with_extension(others(own)[1]);
        Case { file: file.clone(), keys: "" }.open().app.convert_to(&to).unwrap();
        file = to;
    }
    Case { file, keys }
}
fn base(c: &Case, d: &std::path::Path) -> Base {
    let mut w = c.open();
    let (parts, drawn) = (all_said(&w.file().unwrap()), w.drawn().unwrap());
    let own = c.file.extension().unwrap().to_string_lossy().into_owned();
    let w = if own.starts_with("od") { written(&mut c.open(), &own, d).unwrap() } else { Parts::new() };
    let mut far = HashMap::new();
    for ext in others(&own) {
        far.insert(*ext, drawn.far(&again(&mut c.open(), ext, d).unwrap().0));
    }
    Base { written: w, parts, drawn, far }
}

/// `KEPT_DIR=` where to write, `KEPT_PLACES=` as in `kept_orders`, `PAIRS_SEED=` and `PAIRS=` how many in each place,
/// `KEPT_ODF=1` with the document in OpenDocument, `PAIRS_ONLY="order ;; order"` only those, `PAIRS_LIST=1` what orders there are.
#[test]
#[ignore = "run apart, with an empty home"]
fn order_pairs() {
    let Some(d) = std::env::var_os("KEPT_DIR").map(PathBuf::from) else { return };
    let Some(home) = std::env::var_os(ALONE) else { return };
    assert!(["HOME", "PATH", "XDG_RUNTIME_DIR"].iter().all(|k| std::env::var_os(k).as_ref() == Some(&home)), "not on its own");
    std::fs::create_dir_all(&d).unwrap();
    let num = |n: &str, or: u64| std::env::var(n).ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(or);
    std::panic::set_hook(Box::new(|i| PANICS.with(|p| p.borrow_mut().push(i.to_string().replace('\n', " ")))));
    let asked: &'static str = std::env::var("KEPT_PLACES").unwrap_or_default().leak();
    let odf = std::env::var_os("KEPT_ODF").is_some();
    for (at, p) in asked.split(';').enumerate() {
        let t = std::time::Instant::now();
        let mut i = p.splitn(3, '/');
        let (kind, sample, keys) = (i.next().unwrap(), i.next().unwrap(), i.next().unwrap_or(""));
        let c = opened(&d, kind, sample, keys, odf);
        let place = format!("{kind}/{sample}/{keys}");
        let orders: Vec<(String, Action)> = c.open().orders().into_iter().filter(|(_, a)| !matches!(a, Action::Open | Action::Image | Action::Find) && !LEAVES.iter().chain(LOOKS).any(|x| format!("{a:?}").contains(x))).collect();
        if std::env::var_os("PAIRS_LIST").is_some() {
            orders.iter().for_each(|(n, a)| println!("{kind}\t{a:?}\t{n}"));
            continue;
        }
        let base = base(&c, &d);
        let exts = others(&c.file.extension().unwrap().to_string_lossy());
        let seed = num("PAIRS_SEED", 1);
        let name = |v: &[Do]| v.iter().map(Do::said).collect::<Vec<_>>().join(" ;; ");
        let only = std::env::var("PAIRS_ONLY").ok().map(|s| s.split(" ;; ").map(|s| Do::read(s, &orders)).collect::<Vec<_>>());
        let (mut n, mut bad) = (0, 0);
        let mut known: HashMap<String, Vec<Fault>> = HashMap::new();
        let mut told = std::collections::HashSet::new();
        for k in 0..if only.is_some() { 1 } else { num("PAIRS", 100) } {
            // Each one has its own numbers, so that one can be done again by itself.
            let mut dice = Dice(seed.wrapping_mul(1_000_003).wrapping_add(k).wrapping_add((at as u64) << 40) ^ place.bytes().fold(0, |h: u64, b| h.wrapping_mul(31).wrapping_add(b as u64)));
            let seq = only.clone().unwrap_or_else(|| sequence(kind, &mut dice, &orders));
            let Some(v) = tried(&c, &base, &seq, &d, exts) else { continue };
            n += 1;
            for (what, l) in v {
                let (less, m) = if only.is_some() { (seq.clone(), None) } else { fewest(&c, &base, &seq, &what, &d, &mut known) };
                if told.insert((what.clone(), name(&less))) {
                    bad += usize::from(less.len() > 1);
                    eprintln!("{} [{place}] {what} | {} | {}", if less.len() > 1 || only.is_some() { "@@" } else { "##" }, name(&less), m.unwrap_or(l));
                }
            }
        }
        eprintln!("== [{place}] seed {seed}: {n} done, {bad} to look at, {:.0?}", t.elapsed());
    }
}

/// Where the short one looks, a few in each application, always the same ones.
#[cfg(target_os = "linux")]
const SHORT: &[&str] = &["writer/table/^Home Down ^Right ^+Right", "writer/lists/^Home Down ^Right ^+Right", "writer/changes/^Home Down", "calc/filter/^Home Right", "calc/merged/^Home Right", "impress/shapes/Tab", "impress/group/^a", "draw/shapes/Tab"];

/// A few of them, on their own.
#[cfg(target_os = "linux")]
#[test]
fn a_few_pairs_of_orders() {
    a_few("order_pairs", SHORT, 8);
}
/// Does that test in those places, so many times in each, in a process with nothing of the user.
#[cfg(target_os = "linux")]
fn a_few(test: &str, places: &[&str], times: usize) {
    let d = testdir::TempDir::new("order-pairs");
    let mut c = std::process::Command::new(std::env::current_exe().unwrap());
    c.args([&format!("ui::sweep::kept_orders::order_pairs::{test}"), "--exact", "--ignored", "--nocapture"]).env_clear().env("KEPT_DIR", d.join("out")).env("LANG", "es_ES.UTF-8");
    for k in [ALONE, "HOME", "PATH", "TMPDIR", "XDG_RUNTIME_DIR"] {
        c.env(k, &*d);
    }
    c.env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/none", d.display()));
    c.env("KEPT_PLACES", places.join(";")).env("PAIRS_SEED", "1").env("PAIRS", times.to_string());
    let o = c.output().unwrap();
    let said = String::from_utf8_lossy(&o.stderr);
    let bad: Vec<&str> = said.lines().filter(|l| l.starts_with("@@")).collect();
    assert!(o.status.success() && bad.is_empty() && said.matches("== [").count() == places.len(), "{}\n{bad:#?}\n{}", o.status, said.lines().rev().take(5).collect::<Vec<_>>().join("\n"));
}

#[path = "mouse_orders_tests.rs"]
mod mouse_orders;
