//! A whole day with the program open: thousands of steps of somebody who works on a document and
//! opens, looks at and closes others meanwhile. With a seed, so that the same day can be lived
//! again. What it uses is measured by whoever runs it (see [`Watch`]).
//!
//! The document does not grow beyond a size, so that a step late in the day has the same to do
//! as one early in it.
use super::*;
mod chores;
pub use chores::{Chore, CHORES};

/// What a day is like.
pub struct Plan {
    /// Extension of the document worked on: docx, odt, rtf, xlsx, ods, csv, tsv, pptx, odp or odg.
    pub ext: String,
    pub seed: u64,
    pub steps: usize,
    /// It looks at what it uses each so many steps.
    pub every: usize,
    /// Entries of the menus are chosen too, whatever they do.
    pub menus: bool,
    /// The document is saved, closed and opened again each time that it looks, and gone on with; and the
    /// recovery copy is read.
    pub reopen: bool,
    /// Only the step of this name, to find which one costs.
    pub only: Option<String>,
    /// With it the day lasts so many minutes, whatever the steps, and it looks each so many. Each time the
    /// document is saved, closed and opened as [`Plan::reopen`] says, and the first one is begun
    /// again: at each look `fresh` there is the same open as at the first one.
    pub minutes: Option<(usize, usize)>,
    /// The document to work on, of a copy, instead of a small one.
    pub file: Option<PathBuf>,
}
/// Whoever measures.
pub trait Watch {
    /// A step is about to begin.
    fn begin(&mut self);
    /// It ended; its name, and what it did.
    fn end(&mut self, what: &str, did: &str);
    /// So many steps are done and nothing is waiting; what the document has.
    fn look(&mut self, step: usize, has: &str);
}

/// Changes repeated the same for the same seed.
struct Dice(std::cell::Cell<u64>);
impl Dice {
    fn below(&self, n: usize) -> usize {
        let mut x = self.0.get();
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0.set(x);
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as usize % n.max(1)
    }
    fn pick<'a, T: ?Sized>(&self, v: &[&'a T]) -> &'a T {
        v[self.below(v.len())]
    }
}

const WORDS: &[&str] = &[
    "report", "the", "a", "house", "canción", "niño", "with", "market", "Monday", "price", "river", "de", "la", "y", "mañana", "table", "12", "3,50", "2026", "work", "team", "über", "point", "letter", "green", "garçon", "window", "summer", "NASA",
    "Madrid", "reunión", "budget", "teh", "recieve", "qeu", "week", "quarter", "sales", "north", "south",
];
/// Of a menu, what does not come back here by itself or would not let the day go on: other
/// programs, windows and files, and what locks the document.
const NOT_CHOSEN: &[&str] = &[
    "Open)", "Quit", "Close", "Theme", "Windows", "UiLang", "Libreoffice", "Mail", "Recent", "FullScreen", "Protect", "Password", "Sign", "Modify", "Reload", "SaveAll", "Reader", "Preferences", "Templates", "Dictionaries", "Donate", "Help", "Compare",
    "DefaultApps", "Present", "SlideShow", "Track", "Save", "Print",
];
/// Paragraphs, slides, shapes of a slide and cells there can be before some go.
const MOST: (usize, usize, usize, usize) = (160, 10, 12, 2000);
/// Rows and columns that are written in.
const SHEET: (u32, u32) = (80, 12);

struct Day {
    d: Desk,
    px: Vec<u32>,
    r: Dice,
    dir: PathBuf,
    main: PathBuf,
    /// Documents to open besides, and pictures.
    others: Vec<PathBuf>,
    pictures: Vec<PathBuf>,
    menu: Vec<(String, Action)>,
    n: usize,
    /// What the last step did, to tell it if it fails.
    did: String,
    /// And which one it was.
    doing: &'static str,
    /// The document was given: it is not cut down to a size.
    large: bool,
}
type Do = fn(&mut Day);
/// If something goes wrong, what was being done.
impl Drop for Day {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("in step {}, {}: {}", self.n, self.doing, self.did);
        }
    }
}

const COMMON: &[(usize, &str, Do)] = &[
    (30, "type", Day::sentence),
    (8, "undo", Day::undo),
    (4, "save", Day::save),
    (4, "copy", Day::copy_kept),
    (6, "find", Day::find),
    (3, "replace", Day::replace),
    (6, "wheel", Day::wheel),
    (6, "click", Day::click_somewhere),
    (3, "zoom", Day::zoom),
    (3, "other", Day::other),
    (2, "picture", Day::picture),
    (6, "paste", Day::paste),
    (1, "pdf", Day::pdf),
    (2, "dialog", Day::dialog),
];
const TEXT: &[(usize, &str, Do)] = &[(10, "format", Day::format), (3, "table", Day::table), (4, "delete", Day::delete), (3, "comment", Day::comment), (3, "move", Day::move_about)];
const CELLS_DO: &[(usize, &str, Do)] =
    &[(30, "cells", Day::cells), (10, "formula", Day::formula), (8, "format", Day::format), (4, "rows", Day::rows), (3, "sheet", Day::sheet), (4, "delete", Day::delete), (2, "chart", Day::chart), (2, "sort", Day::sort)];
/// A CSV has one sheet and only what it says.
const NOT_IN_CSV: [&str; 2] = ["sheet", "chart"];
const SLIDES_DO: &[(usize, &str, Do)] = &[(8, "format", Day::format), (6, "slide", Day::slide), (8, "shape", Day::shape), (4, "delete", Day::delete), (2, "show", Day::show), (6, "drag", Day::drag)];

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}")
}

impl Typist {
    /// Lives a day in `dir`. It panics if something goes wrong, saying at which step.
    pub fn day(&mut self, p: &Plan, dir: &Path, w: &mut dyn Watch) {
        crate::settings::keep_in_memory();
        lang::set_global(Lang::Es);
        let kind = match p.ext.as_str() {
            "docx" | "odt" | "rtf" => "docx",
            "xlsx" | "ods" => "xlsx",
            "csv" | "tsv" => "csv",
            "pptx" | "odp" => "pptx",
            _ => "odg",
        };
        let main = dir.join(format!("main.{}", p.ext));
        let first = match &p.file {
            Some(f) => std::fs::read(f).expect("the document is read"),
            None => self.file(if p.ext == "tsv" { "tsv" } else { kind }, &p.ext, dir),
        };
        std::fs::write(&main, &first).expect("the document is written");
        let others = [("docx", "docx"), ("docx", "odt"), ("xlsx", "xlsx"), ("xlsx", "ods"), ("pptx", "pptx"), ("pptx", "odp"), ("odg", "odg"), ("csv", "csv")].into_iter().map(|(k, e)| {
            let f = dir.join(format!("other.{e}"));
            let _ = std::fs::write(&f, self.file(k, e, dir));
            f
        });
        let others = others.collect();
        let pictures = (0..6).map(|i| {
            let f = dir.join(format!("picture{i}.bmp"));
            let _ = std::fs::write(&f, bitmap(320 + i * 40, 200, i as u32));
            f
        });
        let pictures = pictures.collect();
        let mut d = self.open(&main);
        d.app.start_recovery_with(crate::recovery::Store::new(dir.join("recovery")));
        let menu = menus::every(d.app.menus_kind()).into_iter().filter(|(_, a)| !NOT_CHOSEN.iter().any(|x| format!("{a:?})").contains(x))).collect();
        let mut y = Day { d, px: vec![], r: Dice((p.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1).into()), dir: dir.into(), main, others, pictures, menu, n: 0, did: String::new(), doing: "", large: p.file.is_some() };
        let own = match kind {
            "docx" => TEXT,
            "xlsx" | "csv" => CELLS_DO,
            _ => SLIDES_DO,
        };
        let mut all: Vec<(usize, &str, Do)> = COMMON.iter().chain(own).copied().collect();
        if kind == "csv" {
            all.retain(|x| !NOT_IN_CSV.contains(&x.1));
        }
        if p.menus {
            all.push((12, "menu", Day::any_menu));
        }
        if let Some(o) = &p.only {
            all.retain(|x| o.split(',').any(|o| o == x.1));
            assert!(!all.is_empty(), "there is no step {o}");
        }
        let total: usize = all.iter().map(|x| x.0).sum();
        y.quiet();
        y.look(w);
        let began = Instant::now();
        let mut looked = 0;
        for n in 1.. {
            let minute = began.elapsed().as_secs() as usize / 60;
            if p.minutes.map_or(n > p.steps, |m| minute >= m.0) {
                break;
            }
            y.n = n;
            let mut k = y.r.below(total);
            let (_, name, f) = *all.iter().find(|x| if k < x.0 { true } else { k -= x.0; false }).unwrap_or(&all[0]);
            y.did.clear();
            y.doing = name;
            w.begin();
            f(&mut y);
            y.paint();
            w.end(name, &y.did);
            y.back();
            if n % 7 == 0 {
                w.begin();
                y.autosave();
                w.end("recovery", "");
            }
            y.trim(w);
            if let Some((_, each)) = p.minutes {
                if minute / each.max(1) > looked {
                    looked = minute / each.max(1);
                    y.quiet();
                    y.look(w);
                    y.undone_and_redone(w);
                    y.copy_read();
                    y.reopened();
                    y.close_this();
                    std::fs::write(&y.main, &first).expect("the document is written");
                    y.d.app.open(y.main.clone());
                    y.d.app.accept_csv();
                    y.quiet();
                    let has = y.has();
                    w.look(n, &format!("{has}, fresh at minute {minute}"));
                }
                continue;
            }
            if n % p.every == 0 {
                y.quiet();
                y.look(w);
            }
            if n % (p.every * 3) == 0 {
                y.undone_and_redone(w);
            }
            if p.reopen && n % p.every == 0 {
                y.copy_read();
                y.reopened();
                y.back();
            }
        }
        y.reopened();
        y.all_closed(w);
        self.fonts = std::mem::take(&mut y.d.app.fonts);
    }
}

/// A picture of its own colours, as a BMP.
fn bitmap(w: usize, h: usize, seed: u32) -> Vec<u8> {
    let row = (w * 3).div_ceil(4) * 4;
    let mut b = b"BM".to_vec();
    b.extend(((54 + row * h) as u32).to_le_bytes());
    b.extend([0; 4]);
    b.extend(54u32.to_le_bytes());
    b.extend(40u32.to_le_bytes());
    b.extend((w as u32).to_le_bytes());
    b.extend((h as u32).to_le_bytes());
    b.extend([1, 0, 24, 0]);
    b.extend([0; 24]);
    b.extend((0..row * h).map(|i| (i as u32).wrapping_mul(seed + 3).wrapping_add(i as u32 >> 9) as u8));
    b
}

impl Day {
    fn paint(&mut self) {
        self.d.paint(&mut self.px);
    }
    fn key(&mut self, k: &str) {
        self.d.step(&format!("k:{k}"), &PathBuf::new());
    }
    fn keys(&mut self, v: &[&str]) {
        v.iter().for_each(|k| self.key(k));
    }
    fn typed(&mut self, s: &str) {
        self.d.step(&format!("t:{s}"), &PathBuf::new());
    }
    fn act(&mut self, a: Action) {
        let o = self.d.app.make(a);
        self.d.answer(o);
        self.paint();
    }
    fn words(&mut self, n: usize) -> String {
        (0..n).map(|_| self.r.pick(WORDS)).collect::<Vec<_>>().join(" ")
    }
    fn is(&self) -> menus::Kind {
        self.d.app.menus_kind()
    }
    fn sheet_now(&self) -> bool {
        self.is() == menus::Kind::Calc
    }
    fn slides_now(&self) -> bool {
        matches!(self.is(), menus::Kind::Impress | menus::Kind::Draw)
    }
    /// Waits for what other threads are doing.
    fn quiet(&mut self) {
        let since = Instant::now();
        loop {
            let mut told = false;
            while let Ok(e) = self.d.rx.recv_timeout(Duration::from_millis(20)) {
                let o = self.d.app.handle_event(e);
                self.d.answer(o);
                told = true;
            }
            // As in the program, which does not paint again while nobody tells it anything.
            if told || self.d.app.partial() || !self.d.app.is_loading() {
                self.paint();
            }
            if !self.d.app.is_loading() && !self.d.app.partial() {
                break;
            }
            assert!(since.elapsed() < Duration::from_secs(120), "step {}: something never ends", self.n);
        }
        if let Some(s) = &self.d.app.common.recovery.storage {
            s.borrow_mut().wait(Duration::from_secs(60));
        }
    }
    fn look(&mut self, w: &mut dyn Watch) {
        let has = self.has();
        // Nobody touches anything: nothing asks to be painted or to wake up.
        assert!(!self.d.app.partial(), "step {}: it goes on painting", self.n);
        assert!(self.d.app.next_tick().is_none(), "step {}: it wakes up by itself", self.n);
        let n = self.n;
        w.look(n, &has);
    }
    fn has(&self) -> String {
        match self.d.app.view() {
            Some(View::Word(v)) => plural(v.document().map_or(0, |d| d.sections.iter().map(|s| s.blocks.len()).sum::<usize>()), "blocks"),
            Some(View::Sheet(v)) => plural(v.workbook.sheets.iter().map(|h| h.num_cells()).sum(), "cells"),
            Some(View::Slides(v)) => plural(v.num(), "slides"),
            _ => String::new(),
        }
    }
    /// Leaves whatever is open, back in the document with nothing chosen.
    fn back(&mut self) {
        for _ in 0..12 {
            let a = &self.d.app;
            if a.prompt.is_none() && a.menu.is_none() && a.dialog.is_none() && a.show.is_none() && !a.is_editing() && a.imp.dialog.is_none() {
                break;
            }
            if a.prompt.is_some() {
                self.d.app.prompt = None;
                let _ = self.d.app.make(Action::Cancelled);
            }
            self.key("Esc");
            self.paint();
        }
        self.keys(&["Esc", "Esc"]);
        if self.slides_now() {
            let _ = self.d.app.make(Action::Impress(Op::Mode(0)));
        }
        // Only the document it began with.
        while self.d.app.tabs.len() > 1 {
            self.d.app.current = self.d.app.tabs.len() - 1;
            self.close_this();
        }
        self.paint();
    }
    fn close_this(&mut self) {
        let _ = self.d.app.make(Action::DontSave(After::Nothing));
        self.paint();
    }

    // ---------- Steps ----------

    fn sentence(&mut self) {
        let n = 1 + self.r.below(9);
        let s = self.words(n);
        self.did = s.clone();
        if self.slides_now() && self.d.app.slides().is_some_and(|v| v.text.is_none()) {
            let k = self.d.app.slides().map_or(0, |v| v.shapes().len());
            let i = self.r.below(k);
            (0..2).for_each(|_| {
                self.d.click_shape(i);
                self.paint();
            });
        }
        for (i, w) in s.split(' ').enumerate() {
            self.typed(&format!("{}{w}", if i > 0 { " " } else { "" }));
            self.paint();
        }
        let e = self.r.pick(&["Enter", "Enter", "Tab", "End", "Backspace"]);
        self.key(e);
    }
    fn undo(&mut self) {
        let (n, m) = (1 + self.r.below(6), self.r.below(6));
        for i in 0..n + m {
            self.key(if i < n { "^z" } else { "^y" });
            self.paint();
        }
    }
    fn save(&mut self) {
        let p = self.main.clone();
        self.d.save(&p);
    }
    /// The timer of the recovery copies goes off with nobody touching anything.
    fn autosave(&mut self) {
        if self.d.app.timer_set() {
            self.d.app.common.recovery.activity = None;
            self.d.app.recovery_tick();
        }
    }
    fn copy_kept(&mut self) {
        self.select();
        self.key(["^c", "^c", "^x"][self.r.below(3)]);
        self.move_about();
        self.key("^v");
    }
    fn select(&mut self) {
        let k = self.r.pick(&["+Up", "+Down", "+Left", "^+Left", "+Home", "+Right"]);
        (0..1 + self.r.below(4)).for_each(|_| self.key(k));
    }
    fn move_about(&mut self) {
        let k = self.r.pick(&["Up", "Down", "^Home", "^End", "PageUp", "PageDown", "Left", "Right", "Home", "End"]);
        (0..1 + self.r.below(5)).for_each(|_| self.key(k));
    }
    fn find(&mut self) {
        let s = self.r.pick(WORDS);
        self.act(Action::Find);
        for c in s.chars() {
            self.typed(&c.to_string());
            self.paint();
        }
        self.quiet_search();
        self.keys(&["Enter", "Enter"]);
        self.paint();
        self.act(Action::CloseSearch);
    }
    fn quiet_search(&mut self) {
        while self.d.app.searching.is_some() {
            let Ok(e) = self.d.rx.recv_timeout(Duration::from_secs(60)) else { panic!("the search does not end") };
            self.d.app.handle_event(e);
        }
    }
    fn replace(&mut self) {
        let (a, b) = (self.r.pick(WORDS), self.r.pick(WORDS));
        self.did = format!("{a} by {b}");
        self.act(Action::Find);
        self.d.app.query = Some(TextField::new(a));
        self.d.app.replacement = Some(TextField::new(b));
        self.d.app.find_again();
        self.quiet_search();
        let all = self.r.below(3) == 0;
        self.act(Action::Replace(all));
        self.act(Action::CloseSearch);
        self.d.app.replacement = None;
    }
    fn wheel(&mut self) {
        let down = if self.r.below(2) == 0 { 60. } else { -60. };
        for _ in 0..1 + self.r.below(8) {
            self.d.app.wheel(0., down, Mods::default());
            self.paint();
        }
    }
    fn click_somewhere(&mut self) {
        let [x, y, w, h] = self.d.app.content;
        let p = (x + 40. + self.r.below(w as usize - 60) as f32, y + 30. + self.r.below(h as usize - 40) as f32);
        self.did = format!("{p:?}");
        self.d.click(p.0, p.1);
    }
    fn drag(&mut self) {
        let k = self.d.app.slides().map_or(0, |v| v.shapes().len());
        let Some(f) = (k > 0).then(|| self.r.below(k)) else { return };
        let Some(v) = self.d.app.slides() else { return };
        let Some(f) = v.shapes().get(f).cloned() else { return };
        let (x, y) = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + 2.));
        let _ = self.d.app.press(x, y, Mods::default(), 1);
        let by = self.r.below(60) as f32 - 30.;
        for i in 1..6 {
            self.d.app.move_to(x + by * i as f32 / 5., y + by * i as f32 / 5.);
            self.paint();
        }
        let _ = self.d.app.release(x + by, y + by);
    }
    fn zoom(&mut self) {
        let d = if self.r.below(2) == 0 { 1 } else { -1 };
        self.act(Action::Zoom(d));
        self.act(Action::Zoom(-d));
    }
    /// Another document is opened, looked at, perhaps changed, and closed; back to the first one
    /// in the middle.
    fn other(&mut self) {
        let k = self.r.below(self.others.len());
        let f = self.others[k].clone();
        // What a menu made in another thread, a new document, comes before.
        self.quiet();
        self.back();
        self.did = f.display().to_string();
        self.d.app.open(f);
        self.d.app.accept_csv();
        while self.d.app.is_loading() {
            let Ok(e) = self.d.rx.recv_timeout(Duration::from_secs(60)) else { panic!("it is not read") };
            self.d.app.handle_event(e);
        }
        self.paint();
        self.wheel();
        self.act(Action::Tab(0));
        self.act(Action::Tab(1));
        if self.r.below(2) == 0 {
            self.sentence();
            self.d.app.confirm_cell(0, 0);
            if self.r.below(2) == 0 {
                self.key("^z");
            }
        }
        self.paint();
        self.close_this();
        assert_eq!(self.d.app.tabs.len(), 1, "step {}: it is not closed: {}, {:?}", self.n, self.did, self.d.app.tabs.iter().map(|t| &t.title).collect::<Vec<_>>());
    }
    fn picture(&mut self) {
        let k = self.r.below(self.pictures.len());
        let (id, f) = (self.d.app.tabs[0].id, self.pictures[k].clone());
        self.d.app.handle_event(Event::Image(id, f));
        self.paint();
        // Those of a sheet would pile up: `trim` does not see them.
        if self.sheet_now() {
            self.key("Delete");
        }
    }
    fn paste(&mut self) {
        let s = match self.r.below(3) {
            0 => (0..4).map(|_| self.words(3).replace(' ', "\t")).collect::<Vec<_>>().join("\n"),
            1 => (0..3).map(|_| self.words(8)).collect::<Vec<_>>().join("\n"),
            _ => self.words(3),
        };
        self.d.app.paste_from(&mut clip::Memory(Some(clip::Offer::new(s, None))));
    }
    fn pdf(&mut self) {
        let _ = self.d.app.export_pdf(self.dir.join("out.pdf"));
        self.quiet();
    }
    fn dialog(&mut self) {
        let v: Vec<Action> = self.menu.iter().filter(|x| x.0.ends_with('…')).map(|x| x.1).collect();
        if v.is_empty() {
            return;
        }
        let a = v[self.r.below(v.len())];
        self.did = format!("{a:?}");
        self.act(a);
        self.key("Tab");
        self.paint();
        self.key("Esc");
    }
    /// Whatever a menu has, accepted or not.
    fn any_menu(&mut self) {
        if self.menu.is_empty() {
            return;
        }
        let k = self.r.below(self.menu.len());
        let (name, a) = self.menu[k].clone();
        self.did = name;
        self.act(a);
        match self.r.below(3) {
            0 => {
                self.typed("3");
                self.key("Enter");
            }
            1 => self.key("Enter"),
            _ => {}
        }
        self.paint();
    }
    fn format(&mut self) {
        self.select();
        let a = [
            Action::Bold,
            Action::Italic,
            Action::Underline,
            Action::Size(1),
            Action::Size(-1),
            Action::Color(true, Some(0xC02020)),
            Action::Color(false, Some(0xFFFF80)),
            Action::HAlign(1),
            Action::HAlign(0),
            Action::Font("Caladea"),
            Action::Font("Carlito"),
            Action::ClearFormat,
        ][self.r.below(12)];
        self.did = format!("{a:?}");
        self.act(a);
        if self.is() == menus::Kind::Writer && self.r.below(2) == 0 {
            self.act([Action::Style(1), Action::ListText(false), Action::ListText(true), Action::Style(0)][self.r.below(4)]);
        }
    }
    fn table(&mut self) {
        // At the end more often than not: otherwise they all go inside others.
        self.key(["^End", "^End", "End"][self.r.below(3)]);
        self.act(Action::Table(2, 3));
        for _ in 0..4 {
            let s = self.words(1);
            self.typed(&s);
            self.key("Tab");
        }
        self.act(Action::TableCells(self.r.below(2) == 0, self.r.below(3) == 0));
        if self.r.below(2) == 0 {
            self.act(Action::RemoveTable);
        }
    }
    fn delete(&mut self) {
        self.select();
        self.key(["Delete", "Backspace"][self.r.below(2)]);
    }
    fn comment(&mut self) {
        self.act(Action::Writer(writer::Extra::Comment));
        let s = self.words(4);
        self.typed(&s);
        self.act(Action::Writer(writer::Extra::Accept));
    }
    fn go_to_cell(&mut self) {
        let (r, c) = (self.r.below(SHEET.0 as usize) as u32, self.r.below(SHEET.1 as usize) as u32);
        if let Some(View::Sheet(v)) = self.d.app.tabs.get_mut(0).map(|t| &mut t.view) {
            v.go_to_cell(r, c);
        }
        self.paint();
    }
    fn cells(&mut self) {
        self.go_to_cell();
        for _ in 0..1 + self.r.below(5) {
            let s = if self.r.below(3) == 0 { self.words(2) } else { format!("{},{}", self.r.below(9000), self.r.below(100)) };
            self.typed(&s);
            self.key(["Enter", "Tab"][self.r.below(2)]);
            self.paint();
        }
    }
    fn formula(&mut self) {
        self.go_to_cell();
        let (a, b) = (1 + self.r.below(20), 21 + self.r.below(50));
        let s = if self.r.below(4) == 0 { array_formula(&mut |n| self.r.below(n), ';') } else { [format!("=SUMA(A{a}:C{b})"), format!("=B{a}*2+C{b}"), format!("=SI(D{a}>3;\"x\";E{b})"), format!("=CONTAR(A1:L{b})")][self.r.below(4)].clone() };
        self.did = s.clone();
        self.typed(&s);
        self.key("Enter");
        if self.d.app.is_editing() {
            self.d.app.cancel_cell();
        }
    }
    fn rows(&mut self) {
        self.go_to_cell();
        let a = [Action::Rows(1), Action::Rows(-1), Action::Columns(1), Action::Columns(-1)][self.r.below(4)];
        self.act(a);
    }
    fn sheet(&mut self) {
        let Some(n) = self.d.app.sheet_view().map(|v| v.workbook.sheets.len()) else { return };
        if n < 4 {
            self.act(Action::NewSheet);
            self.cells();
        }
        let k = self.r.below(n);
        self.act(Action::Sheet(k));
    }
    fn chart(&mut self) {
        self.go_to_cell();
        self.keys(&["+Down", "+Down", "+Down", "+Right"]);
        self.act(Action::Chart(self.r.below(3) as u8));
        self.act(Action::RemoveObject);
    }
    fn sort(&mut self) {
        self.go_to_cell();
        self.act(Action::SortNow(self.r.below(2) == 0, false));
    }
    fn slide(&mut self) {
        let a = [Op::New(1), Op::New(0), Op::Duplicate][self.r.below(3)];
        self.act(Action::Impress(a));
        self.key(["PageUp", "PageDown"][self.r.below(2)]);
    }
    fn shape(&mut self) {
        let k = self.r.below(6) as u8;
        self.act(Action::Impress(Op::Shape(k)));
        if self.r.below(2) == 0 {
            self.d.text_box();
            let s = self.words(3);
            self.typed(&s);
        }
    }
    fn show(&mut self) {
        if self.is() != menus::Kind::Impress {
            return;
        }
        self.act(Action::Present);
        for _ in 0..3 {
            self.key("Right");
            self.paint();
        }
        self.key("Esc");
        self.paint();
    }

    // ---------- What is looked at ----------

    /// Takes away what is more than there was to be.
    fn trim(&mut self, w: &mut dyn Watch) {
        if self.large {
            return;
        }
        let a = &mut self.d.app;
        match a.tabs.first().map(|t| &t.view) {
            Some(View::Word(v)) => {
                if v.document().is_some_and(|d| d.sections.iter().map(|s| s.blocks.len()).sum::<usize>() > MOST.0) {
                    w.begin();
                    self.key("^Home");
                    (0..MOST.0 / 2).for_each(|_| self.key("Down"));
                    self.key("^+End");
                    self.key("Delete");
                    self.paint();
                    w.end("trim", "");
                }
            }
            Some(View::Sheet(v)) if v.workbook.sheets.iter().map(|h| h.num_cells()).sum::<usize>() > MOST.3 => {
                for k in 0..v.workbook.sheets.len() {
                    self.act(Action::Sheet(k));
                    self.keys(&["^a", "Delete"]);
                }
            }
            Some(View::Slides(v)) => {
                if v.shapes().len() > MOST.2 {
                    self.key("^a");
                    self.key("Delete");
                    self.paint();
                }
                while self.d.app.slides().is_some_and(|v| v.num() > MOST.1) {
                    self.act(Action::Impress(Op::DeleteSlide));
                }
            }
            _ => {}
        }
    }
    fn said(&mut self) -> Vec<String> {
        self.d.finish_cell();
        if self.sheet_now() { self.d.state() } else { self.d.said() }
    }
    /// All that can be undone, and done again, is as it was.
    fn undone_and_redone(&mut self, w: &mut dyn Watch) {
        let before = self.said();
        w.begin();
        let n = self.d.undo_all(false, MAX_UNDO);
        w.end("undo all", "");
        self.paint();
        w.begin();
        self.d.undo_all(true, n);
        w.end("redo all", "");
        self.paint();
        same(&format!("step {}, redone", self.n), &before, &self.said());
    }
    /// What is saved is what is seen.
    fn reopened(&mut self) {
        self.d.finish_cell();
        self.save();
        self.quiet();
        assert!(!self.d.app.tabs[0].is_modified(), "step {}: it is not saved: {:?}", self.n, self.d.app.tabs[0].note);
        let mut before = self.all_said();
        self.close_this();
        self.d.app.open(self.main.clone());
        self.d.app.accept_csv();
        self.quiet();
        let after = self.all_said();
        // Of a book, a CSV keeps the sheet that it had, wherever it is now; the program says so before saving.
        if self.is_text_file() {
            let alike = |c: &&[String]| c.iter().zip(&after).filter(|(a, b)| !b.is_empty() && a.to_lowercase() == b.to_lowercase()).count();
            before = before.chunks(CELLS.0 as usize).rev().max_by_key(alike).unwrap_or_default().to_vec();
        }
        self.compared("read", before, after);
    }
    /// The recovery copy says what is seen, as it is before it is saved.
    fn copy_read(&mut self) {
        self.d.finish_cell();
        self.back();
        self.d.app.copy_only(0);
        self.quiet();
        let id = self.d.app.tabs[0].id;
        let Some(s) = self.d.app.common.recovery.storage.clone() else { return };
        let ext = recover::copy_ext(&self.d.app.tabs[0]);
        let b = std::fs::read(s.borrow().name(id, &ext)).unwrap_or_else(|e| panic!("step {}: there is no copy: {e}", self.n));
        let before = self.all_said();
        self.d.app.tab_from_bytes("copy".into(), &ext, super::unaccepted::take(b).0).unwrap_or_else(|e| panic!("step {}: the copy is not read: {e}", self.n));
        self.quiet();
        let after = self.all_said();
        self.close_this();
        self.compared("copy", before, after);
    }
    fn all_said(&mut self) -> Vec<String> {
        if self.sheet_now() && !self.is_text_file() { self.d.state() } else { self.d.said() }
    }
    fn is_text_file(&self) -> bool {
        self.main.extension().is_some_and(|e| e == "csv" || e == "tsv")
    }
    fn compared(&self, what: &str, before: Vec<String>, after: Vec<String>) {
        let words = |v: Vec<String>| v.iter().flat_map(|s| s.split_whitespace()).map(str::to_string).collect::<Vec<_>>();
        let what = format!("step {}, {what}", self.n);
        if self.main.extension().is_some_and(|e| e == "odt" || e == "rtf") {
            same(&what, &words(before), &words(after));
        } else if self.is_text_file() {
            // A text that happens to say `#¡VaLOR!` is read as that error.
            let small = |v: Vec<String>| v.iter().map(|s| s.to_lowercase()).collect::<Vec<_>>();
            // And a number that is seen with few decimals is saved with all of them.
            let number = |s: &str| s.replace(',', ".").parse::<f64>().ok();
            let seen = |a: &str, b: &str| {
                let decimals = a.split_once(',').map_or(0, |x| x.1.len()) as i32;
                matches!((number(a), number(b)), (Some(x), Some(y)) if (x - y).abs() <= 0.51 * 10f64.powi(-decimals))
            };
            let (mut before, after) = (small(before), small(after));
            for (a, b) in before.iter_mut().zip(&after) {
                if a.split('\t').count() == b.split('\t').count() && a.split('\t').zip(b.split('\t')).all(|(a, b)| a == b || seen(a, b)) {
                    a.clone_from(b);
                }
            }
            same(&what, &before, &after);
        } else if self.main.extension().is_some_and(|e| e == "ods") {
            // An error that is only the value of a cell can only be a formula in ODF.
            let only_error = |s: &String| s.split_once(' ').is_some_and(|(at, f)| at.split_once(',').is_some_and(|(r, c)| r.parse::<u32>().is_ok() && c.parse::<u32>().is_ok()) && (f == "NA()" || f.starts_with('#') && !f.contains(['(', ' ', '*', ','])));
            let rest = |v: Vec<String>| v.into_iter().filter(|s| !only_error(s)).collect::<Vec<_>>();
            same(&what, &rest(before), &rest(after));
        } else {
            same(&what, &before, &after);
        }
    }
    fn all_closed(&mut self, w: &mut dyn Watch) {
        while !self.d.app.tabs.is_empty() {
            self.close_this();
        }
        let a = &mut self.d.app;
        a.query = None;
        a.herr = Default::default();
        self.d.clipboard = Default::default();
        self.quiet();
        w.look(self.n, "closed");
    }
}
