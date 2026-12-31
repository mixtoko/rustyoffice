//! Somebody typing, without a window: what the `typing` target of the fuzzer does. Not in the
//! program (see the feature `typing`).
//!
//! A script is text, so that one that fails can be read and cut by hand. Its first line says the
//! new document, the language of the interface, how it is saved, whether a screen reader is on and
//! whether it begins with a file that says something: `docx es odt`, `xlsx en ods reader file`.
//! `csv es csv` and `tsv es tsv` always begin with one. Each of the others is a step:
//! `t:` types what follows, `k:` presses a key (`^` with Control, `+` with Shift, `!` with Alt),
//! `c:x,y` clicks, `m:n,x,y,drag` presses the mouse `n` times that far from the cursor and moves
//! it with the button held, `z:dx,dy` turns the wheel over the document (`z:^` with Control, `z:+`
//! with Shift), `a:` does what a button does (see `ACTIONS`), `p:` pastes cells (`|`
//! between rows), `f:` replaces everything found in a document (`f:what|by`, `f:/` with regular
//! expressions), `b:` draws a text box to type in and `s:` saves.
//!
//! At the end everything is undone, which leaves what there was, and redone, which leaves what
//! there is; and what is saved, read again, says what is on screen.
use super::impress::{Op, OpD};
use super::*;
use crate::clip;
use crate::lang::{self, Lang};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

#[cfg(feature = "typing")]
mod day;
#[cfg(feature = "typing")]
pub use day::{Chore, Plan, Watch, CHORES};

const SIZE: (usize, usize) = (760, 480);
/// Longest script, in steps, and longest text of one.
const MAX_STEPS: usize = 400;
const MAX_TEXT: usize = 400;
/// Undoing and redoing: more than the steps any editor keeps.
const MAX_UNDO: usize = 2000;
/// Steps from which an editor may have forgotten the first ones.
const KEPT: usize = 490;
/// What the CSV and TSV begin with, and the sheets that begin with a file.
const CELLS_FILE: &str = "zone;n;note\nSouth;2;a\nEast;7;b\nSouth;3;ñu\nWest;5;c\nEast;1;d\n";
/// The text of the other files.
const TEXT_FILE: &str = "Straße\nk:Enter\nt:€“ßx";
/// What `a:` does. Not here: what chooses files, prints, sends or opens other programs.
const ACTIONS: &[(&str, Action)] = &[
    ("rows", Action::Rows(1)),
    ("rows-below", Action::Rows(2)),
    ("no-rows", Action::Rows(-1)),
    ("columns", Action::Columns(1)),
    ("columns-right", Action::Columns(2)),
    ("no-columns", Action::Columns(-1)),
    ("sort", Action::Sort(false)),
    ("sort-down", Action::Sort(true)),
    ("sort-table", Action::SortNow(false, true)),
    ("sort-selected", Action::SortNow(false, false)),
    ("merge", Action::Merge),
    ("merge-first", Action::MergeNow(false)),
    ("merge-all", Action::MergeNow(true)),
    ("subtotals", Action::Data(data::DataAction::Subtotals)),
    ("sheet", Action::NewSheet),
    ("sum", Action::Sum),
    ("table", Action::Table(2, 3)),
    ("table-row", Action::TableCells(false, false)),
    ("table-column", Action::TableCells(true, false)),
    ("table-no-row", Action::TableCells(false, true)),
    ("table-no-column", Action::TableCells(true, true)),
    ("no-table", Action::RemoveTable),
    ("zoom+", Action::Zoom(1)),
    ("web", Action::WriterLayout(super::writer_layout::Am::WebView)),
    ("codes", Action::WriterLayout(super::writer_layout::Am::AllCodes)),
    ("date", Action::Writer(super::writer::Extra::TextField(2))),
    ("note", Action::Writer(super::writer::Extra::Note(false))),
    ("endnote", Action::Writer(super::writer::Extra::Note(true))),
    ("update", Action::WriterLayout(super::writer_layout::Am::UpdateAll)),
    ("zoom-", Action::Zoom(-1)),
];
/// Cells and text of a sheet looked at after it is read back.
const CELLS: (u32, u32) = (60, 30);

/// Cells of a book that is not gone on with.
const HUGE: usize = 200_000;

/// Functions, names and sheets that there are not, or that have been misspelt.
const MISSING: &[&str] = &["PRICE(1)", "PRICE(A1:A3)", "PRICE()", "xSUM(1)", "my.udf(A1)", "NEW.FUNCTION(\"x\")", "SUMM(A1:A3)", "notthere", "Sheet9!A1", "Sheet9!A1:A3", "'No sheet'!B2", "SUM(PRICE(1))", "PRICE(NA())"];
/// What fills several cells.
const MANY: &[&str] = &["A1:A3", "B1:C3", "SEQUENCE(3)", "SEQUENCE(2;3)", "{1;2;3}", "UNIQUE(A1:A5)", "SORT(A1:A3)", "TRANSPOSE(A1:C1)", "OFFSET(A1;0;0;3;1)"];
/// `N` is what fills cells, `M` what there is not.
const ARRAYS: &[&str] = &[
    "N*M", "M*N", "N&M", "N^M", "N+M/0", "N/(N-1)*M", "N/0+M", "SQRT(-N)*M", "IF(N>1;M;0)", "IF(N>1;M;1/0)", "IFERROR(N*M;0)", "N*NA()+M", "FILTER(N;M)", "SORT(N*M)", "UNIQUE(N)+M", "TRANSPOSE(M)", "LET(x;N;x*M)",
    "LET(x;N;y*2)", "MAP(N;LAMBDA(x;x*M))", "BYROW(N;LAMBDA(r;M))", "VSTACK(N;M)", "HSTACK(N;\"x\";M)", "XLOOKUP(N;B1:B3;M)", "TODAY()+N*M", "@N*M", "SUM(N*M)", "N*VLOOKUP(\"zz\";A1:C3;2;0)+M", "N", "M",
];
/// A formula that fills several cells with something in it that does not exist: a book has to be saved with
/// it too. `below` gives a number less than another.
pub fn array_formula(below: &mut dyn FnMut(usize) -> usize, separator: char) -> String {
    let whole = ARRAYS[below(ARRAYS.len())];
    let (many, missing) = (MANY[below(MANY.len())], MISSING[below(MISSING.len())]);
    let mut o = String::from("=");
    for w in whole.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let (word, sign) = w.split_at(w.trim_end_matches(|c: char| !c.is_alphanumeric()).len());
        o.push_str(match word {
            "N" => many,
            "M" => missing,
            w => w,
        });
        o.push_str(sign);
    }
    // The rows of a constant have the same sign everywhere.
    let mut inside = false;
    o.chars().map(|c| {
        inside = c == '{' || inside && c != '}';
        if c == ';' && !inside { separator } else { c }
    }).collect()
}

/// Keeps from one script to the next what is slow to load.
#[derive(Default)]
pub struct Typist {
    fonts: Fonts,
    px: Vec<u32>,
    /// The files to begin with, by extension.
    files: HashMap<String, Vec<u8>>,
    /// The text being typed has page breaks.
    breaks: bool,
}

struct Desk {
    app: App,
    rx: Receiver<Event>,
    clipboard: clip::Memory,
}

impl Typist {
    /// Types a script in a new document and saves it in `dir`, then opens it again. False if it
    /// is not a script. It panics if the file is not written, not read or says something else.
    pub fn run(&mut self, script: &str, dir: &Path) -> bool {
        let mut lines = script.lines();
        let head: Vec<&str> = lines.next().unwrap_or_default().split(' ').collect();
        let [kind, language, ext, ..] = head[..] else { return false };
        let Some(language) = Lang::ALL.into_iter().find(|l| l.code() == language) else { return false };
        if !matches!((kind, ext), ("docx", "docx" | "odt") | ("xlsx", "xlsx" | "ods") | ("pptx", "pptx" | "odp") | ("odg", "odg") | ("csv", "csv" | "xlsx" | "ods") | ("tsv", "tsv" | "xlsx" | "ods")) {
            return false;
        }
        let from_file = head[3..].contains(&"file") || matches!(kind, "csv" | "tsv");
        crate::settings::keep_in_memory();
        lang::set_global(language);
        crate::a11y::set_on(head[3..].contains(&"reader"));
        let path = dir.join(format!("typed.{ext}"));
        // The one of the script before.
        let _ = std::fs::remove_file(&path);

        let mut d = if from_file {
            let b = self.file(kind, ext, dir);
            // A CSV may be saved as something else.
            let from = if matches!(kind, "csv" | "tsv") { path.with_extension(kind) } else { path.clone() };
            if std::fs::write(&from, b).is_err() {
                return false;
            }
            self.open(&from)
        } else {
            self.new_one(kind)
        };
        let (start, read) = (d.state(), d.reading());
        for (i, s) in lines.take(MAX_STEPS).enumerate() {
            // Not every key is drawn, as when somebody types fast; what is clicked has been.
            if i % 3 == 0 || s.starts_with(['a', 'b', 'c', 'm', 'z']) {
                d.paint(&mut self.px);
            }
            d.step(s, &path);
            if d.is_huge() {
                break;
            }
        }
        d.paint(&mut self.px);
        d.finish_cell();
        let end = d.state();
        let n = d.undo_all(false, MAX_UNDO);
        // Read again with other separators, it is another file.
        if n < KEPT && read == d.reading() {
            same("undone", &start, &d.state());
        }
        d.paint(&mut self.px);
        // Not what the script left undone.
        d.undo_all(true, n);
        same("redone", &end, &d.state());
        d.paint(&mut self.px);
        if d.is_huge() {
            self.fonts = std::mem::take(&mut d.app.fonts);
            return true;
        }
        d.save(&path);
        d.paint(&mut self.px);
        let (before, notes) = (d.said(), d.notes_from());
        let chosen = Some(d.reading()).filter(|x| *x != read);
        self.breaks = ext == "odt" && d.breaks();
        self.fonts = std::mem::take(&mut d.app.fonts);
        drop(d);

        let mut d = self.open(&path);
        d.paint(&mut self.px);
        let after = d.said();
        let (before, after) = if ext == "odt" { (notes_alone(before, notes), notes_alone(after, d.notes_from())) } else { (before, after) };
        // The carriage return that a formula gives, as `CHAR(13)`, is not seen, and reading leaves it out.
        let seen = |v: Vec<String>| v.into_iter().map(|s| if s.contains('\r') { s.replace('\r', "") } else { s }).collect::<Vec<_>>();
        let (before, after) = (seen(before), seen(after));
        if matches!(ext, "csv" | "tsv") && chosen.is_some_and(|x| x != d.reading()) {
            // The file does not say how somebody chose to read it: opened again, it is guessed.
        } else if matches!(ext, "csv" | "tsv") {
            // A CSV does not say what is a number: `2.5` typed as text is read as one, and shown
            // with the comma of the language. And one with many digits is written whole, though
            // the cell shows it rounded.
            // The room that the format of an amount leaves before it is not read back: ` 7.00 €`.
            let amount = |s: &str| s.contains(|c: char| c.is_ascii_digit()) && s.contains(['€', '$', '£', '¥']) && s.chars().all(|c| c.is_ascii_digit() || " \u{a0}\u{202f}.,'-()€$£¥".contains(c));
            let text = |s: &str| if amount(s) { s.trim() } else { s.trim_end() }.to_string();
            // `4218 1/2` is read as 4218.5, and shown so.
            let fraction = |s: &str| {
                let (whole, part) = s.trim().rsplit_once(' ').unwrap_or(("0", s.trim()));
                let (n, d) = part.split_once('/')?;
                let (w, n, d) = (whole.trim().parse::<f64>().ok()?, n.parse::<u32>().ok()?, d.parse::<u32>().ok().filter(|d| *d > 0)?);
                Some(w + n as f64 / d as f64 * if whole.trim_start().starts_with('-') { -1. } else { 1. })
            };
            // `8007-` typed is a text, and in a file it is a negative, as other programs export them;
            // `8007 -` too, as in the statements of some banks.
            let after_it = |s: &str| s.trim().strip_suffix('-').filter(|x| x.starts_with(|c: char| c.is_ascii_digit()))?.trim_end().parse::<f64>().ok().map(|x| -x);
            // And `20€-`, an amount, or `1.234,56-`: they come back as `-20€` and `-1.234,56`.
            let grouped = |s: &str| s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || " \u{a0}\u{202f}.,'-".contains(c));
            let owed = |s: &str| (amount(s) || grouped(s.trim())).then(|| s.trim().strip_suffix('-').map(|x| format!("-{}", x.trim()))).flatten();
            let round = |s: &str| s.trim().parse::<f64>().ok().or_else(|| after_it(s)).or_else(|| fraction(s)).filter(|x| x.is_finite()).map_or_else(|| owed(s).unwrap_or_else(|| text(s)), |x| format!("{x:.8e}"));
            let plain = |v: Vec<String>| v.iter().map(|s| s.replace(',', ".").split('\t').map(round).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>();
            // The cell shows as many figures as fit in it: `0.00041132` for 10/12/2026 divided.
            let shown = |a: &str, b: &str| {
                let (Ok(x), Ok(y)) = (a.trim().replace(',', ".").parse::<f64>(), b.trim().replace(',', ".").parse::<f64>()) else { return false };
                let figures = a.split(['e', 'E']).next().unwrap_or("").trim_start_matches(['-', '0', '.', ',']).bytes().filter(u8::is_ascii_digit).count();
                figures > 3 && format!("{x:.*e}", figures - 1) == format!("{y:.*e}", figures - 1)
            };
            let after: Vec<String> = after.iter().enumerate().map(|(i, r)| {
                // The same row of the sheet that came from the file.
                let was = before.get(i).map_or(vec![], |b| b.split('\t').collect::<Vec<_>>());
                r.split('\t').enumerate().map(|(k, c)| was.get(k).filter(|w| shown(w, c)).copied().unwrap_or(c)).collect::<Vec<_>>().join("\t")
            }).collect();
            let (before, after) = (plain(before), plain(after));
            // It holds one sheet, as the program says before saving it: the one that came from a file,
            // though others are put before or after it.
            let sheets = before.chunks(CELLS.0 as usize);
            same("read", sheets.clone().find(|h| *h == after).or(sheets.clone().next()).unwrap_or(&before), &after);
        } else if self.breaks {
            // In ODF a page break ends its paragraph.
            let words = |v: Vec<String>| v.iter().flat_map(|s| s.split_whitespace()).map(str::to_string).collect::<Vec<_>>();
            same("read", &words(before), &words(after));
        } else {
            // The spaces of a formula that is only its text are not kept, and ODF writes in its own
            // way a reference to several sheets and the logical values.
            let one = |s: &str| match s.starts_with('=') {
                true if s.split_once('!').is_some_and(|x| x.0.contains(':')) => "=several sheets".to_string(),
                _ if s.contains('=') => s.replace("()", "").split(' ').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "),
                _ => s.to_string(),
            };
            let cells = matches!(kind, "xlsx" | "csv" | "tsv");
            // The carriage returns that a formula gives are not seen, and reading leaves them out.
            let formula = |v: Vec<String>| if cells { v.iter().map(|s| s.replace('\r', "").split('\t').map(one).collect::<Vec<_>>().join("\t")).collect() } else { v };
            // What follows a lost reference with nothing between them was never a formula: it may be read as one.
            // Nor a word stuck to a column in brackets: the names around it may come back in English.
            let never = |s: &str| s.starts_with('=') && (s.contains("REF!'") || s.split(']').skip(1).any(|x| x.starts_with(char::is_alphabetic)));
            let after: Vec<String> = after.iter().enumerate().map(|(i, r)| {
                let was: Vec<&str> = before.get(i).map_or(vec![], |b| b.split('\t').collect());
                r.split('\t').enumerate().map(|(k, c)| was.get(k).filter(|w| cells && never(w)).copied().unwrap_or(c)).collect::<Vec<_>>().join("\t")
            }).collect();
            same("read", &formula(before), &formula(after));
        }
        // And it can be gone on with.
        d.step("k:End", &path);
        d.step("t:x", &path);
        d.paint(&mut self.px);
        self.fonts = std::mem::take(&mut d.app.fonts);
        let _ = std::fs::remove_file(&path);
        true
    }
    fn new_one(&mut self, kind: &str) -> Desk {
        let mut d = Desk::new(std::mem::take(&mut self.fonts));
        match kind {
            "docx" => d.app.new_document(),
            "xlsx" => d.app.new_workbook(),
            "pptx" => d.app.new_presentation(),
            _ => d.app.new_drawing(),
        }
        d.paint(&mut self.px);
        if kind == "pptx" {
            // In the title.
            let _ = d.app.prepare_slides();
            d.paint(&mut self.px);
            d.click_shape(0);
        }
        d
    }
    fn open(&mut self, path: &Path) -> Desk {
        let mut d = Desk::new(std::mem::take(&mut self.fonts));
        d.app.open(path.to_path_buf());
        // It asks how to read a CSV whose lines are not alike.
        d.app.accept_csv();
        let since = Instant::now();
        while d.app.is_loading() && since.elapsed() < Duration::from_secs(60) {
            if let Ok(e) = d.rx.recv_timeout(Duration::from_secs(1)) {
                d.app.handle_event(e);
            }
        }
        match d.app.view() {
            Some(View::Error(e) | View::Foreign(e)) => panic!("what was saved is not read: {e}"),
            Some(View::Loading) | None => panic!("what was saved is not read"),
            _ => {}
        }
        d.paint(&mut self.px);
        if d.app.slides().is_some() {
            let _ = d.app.prepare_slides();
            d.paint(&mut self.px);
            // The first click chooses it and the second goes into its text.
            for _ in 0..2 {
                d.click_shape(0);
                d.paint(&mut self.px);
            }
        }
        d
    }
    /// A file that says something, to begin with it.
    fn file(&mut self, kind: &str, ext: &str, dir: &Path) -> Vec<u8> {
        match kind {
            "csv" => return CELLS_FILE.into(),
            "tsv" => return CELLS_FILE.replace(';', "\t").into(),
            _ => {}
        }
        if let Some(b) = self.files.get(ext) {
            return b.clone();
        }
        let path = dir.join(format!("first.{ext}"));
        let mut d = self.new_one(kind);
        if kind == "xlsx" {
            d.step(&format!("p:{}", CELLS_FILE.trim_end().replace(';', "\t").replace('\n', "|")), &path);
        } else {
            for s in format!("b:\nt:{TEXT_FILE}").lines() {
                d.paint(&mut self.px);
                d.step(s, &path);
            }
        }
        d.save(&path);
        self.fonts = std::mem::take(&mut d.app.fonts);
        let b = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(&path);
        self.files.insert(ext.into(), b.clone());
        b
    }
}

/// In ODF the number of a note is not in its text, but always at its start and with a space after it: what
/// was typed before that number, in the same paragraph, in others or in a table, comes back after it. The
/// notes, that go after the text, from line `from`, are told as one, without spaces and without what a number
/// is made of.
fn notes_alone(mut v: Vec<String>, from: usize) -> Vec<String> {
    let of_number = |c: char| c.is_ascii_digit() || "ivxlc[]".contains(c);
    if from < v.len() {
        let notes: String = v.drain(from..).collect();
        v.push(notes.chars().filter(|c| !c.is_whitespace() && !of_number(*c)).collect());
    }
    v
}

#[track_caller]
fn same(what: &str, before: &[String], after: &[String]) {
    if let Some((i, (a, b))) = before.iter().zip(after).enumerate().find(|(_, (a, b))| a != b) {
        // With what is around it, to find it in the document.
        let near = |v: &[String]| v[i.saturating_sub(12)..v.len().min(i + 12)].join(" / ");
        panic!("{what}: line {i} was {a:?} and is {b:?}\nwas: {}\nis:  {}", near(before), near(after));
    }
    if before.len() != after.len() {
        panic!("{what}: there were {} lines and there are {}", before.len(), after.len());
    }
}

/// The text of a document, without the empty lines.
fn lines_of(d: &document::Document) -> Vec<String> {
    let (t, _) = document::plain::from_document(d, document::plain::Format::Text, None, "");
    // A page break (`\f`) is not text in ODF, but something of the paragraph after it:
    // there may be an empty one more, or less.
    String::from_utf8_lossy(&t).split(['\u{c}', '\n']).filter(|l| !l.is_empty()).map(str::to_string).collect()
}

impl Desk {
    fn new(fonts: Fonts) -> Desk {
        let (tx, rx) = channel();
        let tx = std::sync::Mutex::new(tx);
        let em: EventSender = Arc::new(move |e| {
            let _ = tx.lock().map(|t| t.send(e));
        });
        let mut app = App::fresh(em, false);
        app.fonts = fonts;
        Desk { app, rx, clipboard: Default::default() }
    }
    fn paint(&mut self, px: &mut Vec<u32>) {
        while let Ok(e) = self.rx.try_recv() {
            self.app.handle_event(e);
        }
        px.resize(SIZE.0 * SIZE.1, 0);
        self.app.paint(px, SIZE.0, SIZE.1, 1.);
        if crate::a11y::on() {
            let _ = self.app.access_tree();
        }
    }
    fn step(&mut self, s: &str, path: &Path) {
        let Some((what, v)) = s.split_once(':') else { return };
        let xy = |v: &str| v.split_once(',').and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))).filter(|p| p.0.is_finite() && p.1.is_finite());
        match what {
            "t" => {
                for c in v.chars().take(MAX_TEXT) {
                    let o = self.app.key(Key::Char(c.to_lowercase().next().unwrap_or(c)), Mods::default(), Some(c.encode_utf8(&mut [0; 4])));
                    self.answer(o);
                }
            }
            "k" => {
                // In slides it begins the show, where there is nothing to type nor to read.
                if let Some((k, m)) = key(v).filter(|k| k.0 != Key::F5 || self.app.slides().is_none()) {
                    let o = self.app.key(k, m, None);
                    self.answer(o);
                }
            }
            "c" => {
                if let Some((x, y)) = xy(v) {
                    self.click(x, y);
                }
            }
            "m" => {
                let n: Vec<f32> = v.split(',').map_while(|x| x.parse().ok()).filter(|x: &f32| x.is_finite()).collect();
                if let [times, dx, dy, drag] = n[..] {
                    self.mouse_near(times.clamp(1., 3.) as u32, (dx, dy), drag);
                }
            }
            "z" => {
                let d = v.trim_start_matches(['^', '+']);
                let mods = &v[..v.len() - d.len()];
                if let Some((dx, dy)) = xy(d) {
                    let [x, y, w, h] = self.app.content;
                    self.app.move_to(x + w / 2., y + h / 2.);
                    self.app.wheel(dx.clamp(-1e5, 1e5) as f64, dy.clamp(-1e5, 1e5) as f64, Mods { ctrl: mods.contains('^'), shift: mods.contains('+'), alt: false });
                }
            }
            "a" => {
                if let Some((_, a)) = ACTIONS.iter().find(|a| a.0 == v) {
                    // The question that a button of these answers.
                    self.app.prompt = None;
                    let o = self.app.make(*a);
                    self.answer(o);
                    if v == "subtotals" {
                        self.app.key(Key::Enter, Mods::default(), None);
                    }
                }
            }
            "p" => {
                let mut c = clip::Memory(Some(clip::Offer::new(v.replace('|', "\n"), None)));
                self.app.paste_from(&mut c);
            }
            "f" => {
                if let (Some((what, by)), Some(View::Word(_))) = (v.split_once('|'), self.app.view()) {
                    self.app.herr.options.regex = what.starts_with('/');
                    self.app.query = Some(TextField::new(what.trim_start_matches('/')));
                    self.app.replacement = Some(TextField::new(by));
                    self.app.find_again();
                    self.app.make(Action::Replace(true));
                    (self.app.query, self.app.replacement) = (None, None);
                }
            }
            "b" => self.text_box(),
            "s" => self.save(path),
            _ => {}
        }
        self.settle();
        // Something may not be possible, but nothing that is done to a good document makes of it a broken file.
        if let Some(n) = self.app.tabs.iter().filter_map(|t| t.note.as_ref()).find(|n| n.contains("dañado")) {
            panic!("a change says: {n}");
        }
    }
    /// Some keys fill whole columns: a book like that is only undone, or there would be time for nothing else.
    fn is_huge(&mut self) -> bool {
        matches!(self.app.view(), Some(View::Sheet(v)) if v.workbook.sheets.iter().map(|h| h.num_cells()).sum::<usize>() > HUGE)
    }
    /// Waits for a change that another thread makes: in a slow machine even a short one is.
    fn settle(&mut self) {
        let since = Instant::now();
        while self.app.tabs.iter().any(|t| t.is_loading) && since.elapsed() < Duration::from_secs(60) {
            if let Ok(e) = self.rx.recv_timeout(Duration::from_secs(1)) {
                self.app.handle_event(e);
            }
        }
    }
    /// What the window would do: of all of it, only the clipboard, that is one of its own here.
    fn answer(&mut self, o: Option<WindowCommand>) {
        match o {
            Some(WindowCommand::Copy(s)) => {
                let extra = self.app.take_extra();
                if !s.is_empty() || extra.is_some() {
                    self.clipboard = clip::Memory(Some(clip::Offer::new(s, extra)));
                }
            }
            Some(WindowCommand::Paste) => self.app.paste_from(&mut self.clipboard),
            // Nobody gives a name.
            Some(WindowCommand::SaveAs { .. }) => self.app.wants_pdf = false,
            _ => {}
        }
    }
    fn click(&mut self, x: f32, y: f32) {
        self.app.move_to(x, y);
        let o = self.app.press(x, y, Mods::default(), 1);
        self.answer(o);
        let o = self.app.release(x, y);
        self.answer(o);
    }
    /// Where the cursor is, or the cell chosen.
    fn cursor(&mut self) -> Option<(f32, f32)> {
        if self.app.is_editing() {
            let c = self.app.tabs.get(self.app.current)?.cell.as_ref()?.field.clone();
            let [x, y, w, h] = self.app.drawn_fields.iter().find(|e| matches!(e.0, FieldId::Cell | FieldId::Formula)).map(|e| e.1.bbox)?;
            let before = c.text[..c.cur].chars().count() as f32 * 7.;
            return Some((x + before.min(w), y + h / 2.));
        }
        match self.app.tabs.get(self.app.current).map(|t| &t.view)? {
            View::Word(v) => v.cursor_screen(),
            View::Sheet(_) => {
                let (_, r, _) = self.app.active()?;
                let [x, y, w, h] = self.app.sheet_view()?.bbox(r);
                Some((x + w / 2., y + h / 2.))
            }
            View::Slides(v) => {
                let t = v.text.as_ref()?;
                let f = v.shape(t.shape)?;
                let (x, y, h) = text_moves::cursor_pos(v.current_text_view()?, t.cur)?;
                Some(v.to_screen(Some(f), (x, y + h / 2.)))
            }
            _ => None,
        }
    }
    fn mouse_near(&mut self, times: u32, by: (f32, f32), drag: f32) {
        let Some((x, y)) = self.cursor() else { return };
        let (x, y) = (x + by.0, y + by.1);
        // On the document: the buttons have their own steps.
        let [x0, y0, w, h] = self.app.content;
        if !(x0..x0 + w).contains(&x) || !(y0..y0 + h).contains(&y) {
            return;
        }
        self.app.move_to(x, y);
        for n in 1..=times {
            let o = self.app.press(x, y, Mods::default(), n);
            self.answer(o);
            if n == times && drag != 0. {
                self.app.move_to(x + drag / 2., y);
                self.app.move_to(x + drag, y);
            }
            let o = self.app.release(if n == times { x + drag } else { x }, y);
            self.answer(o);
        }
    }
    /// The cell being written is left as with Enter, or as it was if that is not a formula.
    fn finish_cell(&mut self) {
        self.app.prompt = None;
        self.app.confirm_cell(0, 0);
        if self.app.is_editing() {
            self.app.cancel_cell();
        }
        self.settle();
    }
    /// Undoes or redoes everything there is, or so many steps; how many.
    fn undo_all(&mut self, redo: bool, steps: usize) -> usize {
        for n in 0..steps {
            let Some(t) = self.app.tabs.get(self.app.current) else { return n };
            let can = match &t.view {
                View::Sheet(_) => t.editor.as_ref().map(|e| e.can()),
                View::Word(v) => v.editor().map(|e| e.can()),
                View::Slides(v) => v.editor.as_ref().map(|e| e.can()),
                _ => None,
            };
            if !can.is_some_and(|c| if redo { c.1 } else { c.0 }) {
                return n;
            }
            self.app.make(if redo { Action::Redo } else { Action::Undo });
            self.settle();
        }
        assert!(steps < MAX_UNDO);
        steps
    }
    /// What it says, and of a sheet its formulas and merged cells too.
    fn state(&mut self) -> Vec<String> {
        let mut o = self.said();
        if let Some(View::Sheet(v)) = self.app.view() {
            for h in &v.workbook.sheets {
                o.push(format!("{} {:?}", h.name, h.merged));
                o.extend((0..CELLS.0).flat_map(|r| (0..CELLS.1).filter_map(move |c| Some(format!("{r},{c} {}", h.formula(r, c)?)))));
            }
        }
        o
    }
    /// How a CSV has been read, and in which tab: read again after saving it, there is nothing to undo.
    fn reading(&self) -> Option<String> {
        self.app.tabs.get(self.app.current).and_then(|t| Some((t.id, t.csv.as_ref()?))).map(|(id, b)| format!("{id} {:?}", b.reading))
    }
    fn breaks(&mut self) -> bool {
        match self.app.view() {
            Some(View::Word(v)) => v.document().is_some_and(|d| document::plain::from_document(d, document::plain::Format::Text, None, "").0.contains(&0xc)),
            _ => false,
        }
    }
    fn click_shape(&mut self, i: usize) {
        let Some(v) = self.app.slides() else { return };
        let Some(f) = v.shapes().get(i).cloned() else { return };
        let (x, y) = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
        self.click(x, y);
    }
    fn text_box(&mut self) {
        match self.app.slides() {
            None => return,
            Some(v) if v.drawing.is_none() => {
                self.app.make(Action::Impress(Op::TextBox));
                return;
            }
            Some(_) => {}
        }
        self.app.make(Action::Impress(Op::Drawing(OpD::Herr(8))));
        let [x, y, w, h] = self.app.content;
        let (a, b) = ((x + w * 0.4, y + h * 0.3), (x + w * 0.7, y + h * 0.5));
        self.app.move_to(a.0, a.1);
        self.app.press(a.0, a.1, Mods::default(), 1);
        self.app.move_to(b.0, b.1);
        self.app.release(b.0, b.1);
    }
    fn save(&mut self, path: &Path) {
        if let Err(e) = self.app.convert_to(path) {
            panic!("it is not saved: {e}");
        }
    }
    /// What the document says: its paragraphs, its cells or the texts of its slides.
    /// The first line of the notes in what [`Self::said`] gives: how many the text has.
    fn notes_from(&self) -> usize {
        let Some(View::Word(v)) = self.app.view() else { return usize::MAX };
        let Some(mut d) = v.document().filter(|d| !d.notes.is_empty()).cloned() else { return usize::MAX };
        d.notes.iter_mut().for_each(|n| n.blocks.clear());
        lines_of(&d).len()
    }
    fn said(&mut self) -> Vec<String> {
        // During a show the shapes known are not those of the slide asked for.
        self.app.end_show();
        let loaded = match self.app.view() {
            Some(View::Word(_)) => self.app.load_word(),
            Some(View::Slides(_)) => self.app.load_slides(),
            _ => Ok(()),
        };
        let current = self.app.current;
        match self.app.tabs.get_mut(current).map(|t| &mut t.view) {
            Some(View::Word(v)) => {
                let Some(d) = v.document() else { panic!("the document cannot be edited: {loaded:?}, {:?}", self.app.tabs[current].warnings) };
                lines_of(d)
            }
            Some(View::Sheet(v)) => v
                .workbook
                .sheets
                .iter()
                .flat_map(|h| (0..CELLS.0).map(move |r| (h, r)))
                .map(|(h, r)| (0..CELLS.1).map(|c| v.workbook.visible(h, r, c)).collect::<Vec<_>>().join("\t").trim_end_matches('\t').to_string())
                .collect(),
            Some(View::Slides(v)) => {
                // Always the same one: the texts read are those of the slide in view.
                if v.current != 0 {
                    v.leave_text();
                    v.current = 0;
                }
                self.paint(&mut vec![]);
                let Some(View::Slides(v)) = self.app.tabs.get_mut(current).map(|t| &mut t.view) else { return vec![] };
                let bodies: Vec<u32> = v.shapes().iter().flat_map(|f| f.text.iter().chain(f.cells.iter().map(|c| &c.text))).map(|t| t.body).filter(|b| *b != 0).collect();
                let i = v.current;
                let Some(e) = v.editor.as_mut() else { panic!("the slides cannot be edited: {loaded:?}") };
                // Of the others only that they are there: the shapes known are those in view.
                let mut o = vec![format!("{} slides", e.num())];
                if i == 0 {
                    o.extend(bodies.iter().filter_map(|b| e.lines_of(i, *b)).flatten().filter(|l| !l.is_empty()));
                }
                o
            }
            _ => vec![],
        }
    }
}

fn key(v: &str) -> Option<(Key, Mods)> {
    let name = v.trim_start_matches(['^', '+', '!']);
    let mods = &v[..v.len() - name.len()];
    let m = Mods { ctrl: mods.contains('^'), shift: mods.contains('+'), alt: mods.contains('!') };
    // Nothing is printed, nor are files chosen, nor another document made or this one closed: that
    // is not of the document.
    if m.ctrl && matches!(name.to_ascii_lowercase().as_str(), "o" | "p" | "s" | "g" | "n" | "w" | "Tab" | "tab") {
        return None;
    }
    Some((
        match name {
            "Enter" => Key::Enter,
            "Tab" => Key::Tab,
            "Esc" => Key::Esc,
            "Backspace" => Key::Backspace,
            "Delete" => Key::Delete,
            "Left" => Key::Left,
            "Right" => Key::Right,
            "Up" => Key::Up,
            "Down" => Key::Down,
            "Home" => Key::Home,
            "End" => Key::End,
            "PageUp" => Key::PageUp,
            "PageDown" => Key::PageDown,
            "F2" => Key::F2,
            "F5" => Key::F5,
            "Insert" => Key::Insert,
            s => Key::Char(s.chars().next().filter(|c| s.len() == c.len_utf8())?),
        },
        m,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &str) {
        let dir = testdir::TempDir::new("typing");
        assert!(Typist::default().run(s, dir.path()), "{s}");
    }

    #[test]
    fn replaced_from_one_paragraph_to_another() {
        for ext in ["docx", "odt"] {
            run(&format!("docx es {ext}\nt:uno dos\nk:Enter\nk:Enter\nt:tres\nf:/^$|\nf:/ |\\n\nf:^p|x^p\ns:\nf:/(\\w)\\n(\\w)|$2\\n$1\nk:^z\nf:/\\n|-\nt:fin"));
        }
    }
    #[test]
    fn short_words_in_every_document() {
        for kind in ["docx es docx", "docx en odt", "xlsx es xlsx", "xlsx de ods", "pptx fr pptx", "pptx es odp", "odg es odg"] {
            run(&format!("{kind}\nb:\nt:Plan B y \nk:Enter\nt:HOla  \"mundo\" 1/2 (c) - x\nk:+Home\nk:^c\nk:End\nk:^v\nk:^z\nk:^y\ns:\nk:Backspace"));
        }
    }
    #[test]
    fn undone_and_redone() {
        for kind in ["csv es csv", "tsv es tsv", "xlsx es xlsx file", "xlsx es ods file", "xlsx es xlsx"] {
            run(&format!("{kind}\np:x\ty|3\t4\na:rows\nk:^z\na:rows\na:sort\na:merge-all\nk:^z\na:columns\na:subtotals\nk:^z\nk:^y\na:no-rows"));
        }
        for kind in ["docx es docx file", "docx es odt file", "pptx es pptx file", "pptx es odp file", "odg es odg file"] {
            run(&format!("{kind}\nt:año\nk:Enter\nm:2,-8,0,0\nt:é\na:zoom+\nm:3,-4,0,0\nk:^z\nm:1,-30,0,25\nk:Delete\nk:^y"));
        }
    }
    #[test]
    fn a_csv_read_in_another_way() {
        // Spaces press the buttons of the dialog that asks how to read it.
        run("tsv pt tsv\nt: \nc:302,144\nt:       \nk:+Enter");
        // Saved, and read again from there in the same way.
        run("csv de csv\nt: \nk:Tab\ns:\nc:273,140\nk:Enter");
    }
    #[test]
    fn wheel_and_mouse() {
        for kind in ["docx es docx file", "docx es odt file", "xlsx es xlsx file", "csv es csv", "pptx es pptx file", "odg es odg file"] {
            run(&format!("{kind}\nz:0,300\nc:300,300\nt:año\nz:^0,-90\nz:^0,-90\nz:0,-120\nm:2,-8,0,30\nz:+0,200\nk:+Down\nz:40,-900\nc:200,200\nt:x\nk:^z"));
        }
    }
    /// Each closed the program or hung it.
    #[test]
    fn found_before() {
        for s in [
            // The cursor went back from the header to where it had been, inside a letter now.
            "docx es docx\nt:abcdefghij 12345\nm:2,-20,-49,0\nk:^Home\nt:año\nk:Esc\nm:1,-8,0,0\nt:»»»»»»»\nk:+Home\nk:+Enter",
            "docx gl docx\nt:o中14\nc:317,160\nt:===col·l(6\nm:3,-36,-49,0\nk:Enter\nk:^Home\nt:I.e. =>domingob;»i.e.\nm:2,-134,0,-101\nk:+Home\nk:^+End\nk:+Enter",
            // A filter on columns without anything.
            "xlsx es xlsx\nk:Enter\nt:*\nk:Right\na:columns\nk:^z\nk:^+l",
            // The cells of a CSV were lost when its first change was undone.
            "csv es ods\na:no-rows\nk:^z",
            "csv it xlsx\na:rows\nk:^z\na:rows",
            // A separator in the only column there is.
            "csv it csv\nk:^a\na:merge-all\nt:l\nt:,",
            "tsv pt tsv\nk:^a\na:merge-first\nt:-\nt:;",
            // What a merged range covers.
            "xlsx fr ods\nk:+Right\na:merge\np:a\tb|1\t2",
            "docx es odt\nt:1) a\nk:Enter\nk:Up\nk:Enter\nk:Tab\nk:^+Home\nk:Backspace",
            "pptx es odp\nt: a ",
            "xlsx pl ods\nt:=1/0:n",
            "csv de ods\nt:=E:A!A1",
            // Another sheet, which a TSV does not keep.
            "tsv it tsv\nc:65,457",
            "tsv it tsv\nc:65,457\nt:x\nk:Enter",
        ] {
            run(s);
        }
    }
    /// Rows put through an array whose first cell has an error.
    #[test]
    fn rows_through_an_array_with_an_error() {
        run("xlsx es xlsx\nt:zona\nk:Enter\nt:5\nk:Enter\nk:^Home\nk:Right\nt:=A1:A2*2\nk:Enter\na:rows\nk:^z\na:rows");
    }
    /// A shape duplicated and the letters of the other one changed before the window is painted: both are seen.
    #[test]
    fn two_changes_before_painting() {
        crate::settings::keep_in_memory();
        lang::set_global(Lang::En);
        let mut d = Typist::default().new_one("pptx");
        let mut px = vec![];
        d.paint(&mut px);
        let here = Path::new("/nowhere");
        ["k:Enter", "t:h"].iter().for_each(|s| d.step(s, here));
        d.paint(&mut px);
        let seen = |d: &mut Desk| d.app.slides().unwrap().shapes().len();
        let was = seen(&mut d);
        ["k:Esc", "k:^d", "k:Tab", "k:^i"].iter().for_each(|s| d.step(s, here));
        d.paint(&mut px);
        assert_eq!(seen(&mut d), was + 1);
    }
    /// Each kind of array, with something that does not exist, over cells with something and with room or without it.
    #[test]
    fn arrays_with_what_does_not_exist() {
        for ext in ["xlsx", "ods"] {
            for k in 0..ARRAYS.len() {
                // Another thing each time, and always the same ones.
                let mut n = k * 7 + 3;
                let mut asked = 0;
                let mut below = |most: usize| {
                    asked += 1;
                    n = n * 31 + 17;
                    if asked == 1 { k } else { n % most }
                };
                let f = array_formula(&mut below, ';');
                for taken in ["", "k:Down\nt:7\nk:Up\nk:Up\n"] {
                    run(&format!("xlsx es {ext}\np:1\t2\ta|2\t3\tb|3\t4\tc\nk:^Home\nk:Right\nk:Right\nk:Right\nk:Right\n{taken}t:{f}\nk:Enter\nk:Esc\ns:\nk:Down"));
                }
            }
        }
    }
    #[test]
    fn not_a_script() {
        let mut t = Typist::default();
        for s in ["", "docx", "docx es pdf", "docx xx docx", "txt es txt"] {
            assert!(!t.run(s, Path::new("/nowhere")));
        }
    }
}
