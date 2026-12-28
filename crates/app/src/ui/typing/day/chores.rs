//! The same thing done again and again, thousands of times: what a day has only some of. Whoever
//! runs it sees whether the last time costs what the first one did, and what stays held.
use super::*;

/// One of [`CHORES`], how many times and where to look.
pub struct Chore {
    pub name: String,
    /// What it is done in: a file, or a folder of them for `files` and `tabs`.
    pub file: Option<PathBuf>,
    /// Extension of the new document, without a file.
    pub ext: String,
    pub times: usize,
    pub every: usize,
}
type Turn = fn(&mut Day, usize);
/// What there is to do, and how many times if it is not said.
pub const CHORES: &[(&str, usize)] = &[("letters", 100_000), ("cells", 20_000), ("objects", 5000), ("scroll", 100), ("find", 500), ("files", 200), ("tabs", 5), ("paste", 1000), ("picture", 1000), ("pdf", 100), ("preview", 100), ("scale", 200)];

impl Typist {
    /// Does a chore in `dir`. It panics if something goes wrong; false if there is no such chore.
    pub fn chore(&mut self, c: &Chore, dir: &Path, w: &mut dyn Watch) -> bool {
        crate::settings::keep_in_memory();
        lang::set_global(Lang::Es);
        let turn: Turn = match c.name.as_str() {
            "letters" => Day::letters,
            "cells" => Day::cells_and_sums,
            "objects" => Day::object,
            "scroll" => Day::end_to_end,
            "find" => |y, _| y.find(),
            "files" => Day::one_file,
            "tabs" => Day::all_files,
            "paste" => Day::pasted,
            "picture" => Day::big_picture,
            "pdf" => |y, _| y.pdf(),
            "preview" => Day::preview,
            "scale" => Day::other_scale,
            _ => return false,
        };
        let folder = c.file.as_ref().filter(|f| f.is_dir());
        let main = match c.file.as_ref().filter(|f| f.is_file()) {
            Some(f) => {
                // Saved over: not the one it was given.
                let to = dir.join("main").with_extension(f.extension().unwrap_or_default());
                std::fs::copy(f, &to).expect("the document is copied");
                to
            }
            None => {
                let kind = match c.ext.as_str() {
                    "odt" => "docx",
                    "ods" => "xlsx",
                    "odp" => "pptx",
                    e => e,
                };
                let to = dir.join(format!("main.{}", c.ext));
                std::fs::write(&to, self.file(kind, &c.ext, dir)).expect("the document is written");
                to
            }
        };
        let mut others: Vec<PathBuf> = folder.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().filter_map(|e| Some(e.ok()?.path())).filter(|p| p.is_file()).collect();
        others.sort_unstable();
        let mut d = self.open(&main);
        d.app.start_recovery_with(crate::recovery::Store::new(dir.join("recovery")));
        let mut y = Day { d, px: vec![], r: Dice(0x9E37_79B9_7F4A_7C15.into()), dir: dir.into(), main, others, pictures: vec![], menu: vec![], n: 0, did: String::new(), doing: "", large: true };
        y.quiet();
        y.look(w);
        for n in 1..=c.times {
            y.n = n;
            w.begin();
            turn(&mut y, n - 1);
            y.paint();
            w.end(&c.name, &y.did);
            if n % (c.every / 5).max(1) == 0 && !matches!(c.name.as_str(), "files" | "tabs") {
                w.begin();
                y.autosave();
                w.end("recovery", "");
            }
            if n % c.every == 0 {
                y.d.finish_cell();
                y.quiet();
                y.look(w);
            }
        }
        y.all_closed(w);
        self.fonts = std::mem::take(&mut y.d.app.fonts);
        true
    }
}

impl Day {
    /// A letter; of each 400, the second half takes away the first one.
    fn letters(&mut self, i: usize) {
        match i % 400 {
            k if k >= 200 => self.key("Backspace"),
            k if k % 60 == 59 => self.key("Enter"),
            k if k % 6 == 5 => self.typed(" "),
            k => self.typed(["a", "e", "n", "s", "ó", "t", "r"][(k + i / 400) % 7]),
        }
    }
    /// A number in the first column or a sum that depends on those before it.
    fn cells_and_sums(&mut self, i: usize) {
        let (r, c) = ((i / 4 % 2000) as u32, (i % 4) as u32);
        if let Some(View::Sheet(v)) = self.d.app.tabs.get_mut(0).map(|t| &mut t.view) {
            v.go_to_cell(r, c);
        }
        let s = match c {
            0 => format!("{}", i % 977),
            1 if r > 0 => format!("=B{r}+A{}", r + 1),
            2 => format!("=SUMA(A1:A{})", r + 1),
            _ => format!("=SI(C{}>100;\"x\";A{})", r + 1, r + 1),
        };
        self.typed(&s);
        self.key("Enter");
    }
    /// A shape chosen, dragged, turned and painted.
    fn object(&mut self, i: usize) {
        if i % 50 == 49 {
            self.key("PageDown");
            self.paint();
        }
        self.key("Esc");
        let k = self.d.app.slides().map_or(0, |v| v.shapes().len());
        if k < 4 {
            return self.act(Action::Impress(Op::Shape((i % 6) as u8)));
        }
        self.drag();
        let _ = match i % 4 {
            0 => self.d.app.make(Action::Impress(Op::Rotate(15))),
            1 => self.d.app.make(Action::Color(false, Some((i * 7919 % 0xFFFFFF) as u32))),
            2 => self.d.app.make(Action::Impress(Op::ToFront(i % 8 == 2))),
            _ => self.d.app.make(Action::Impress(Op::Outline(Some(0xC00000)))),
        };
    }
    /// The whole document, down and up again.
    fn end_to_end(&mut self, _: usize) {
        for d in [700., -700.] {
            let mut last = f64::NAN;
            for _ in 0..20_000 {
                self.d.app.wheel(0., d, Mods::default());
                self.paint();
                let at = self.offset();
                if at == last {
                    break;
                }
                last = at;
            }
        }
    }
    fn offset(&self) -> f64 {
        match self.d.app.view() {
            Some(View::Word(v)) => v.bar(true).0,
            Some(View::Slides(v)) => v.current as f64,
            Some(View::Sheet(v)) => v.bar(true).0,
            _ => 0.,
        }
    }
    fn opened(&mut self, f: PathBuf) {
        self.did = f.display().to_string();
        self.d.app.open(f);
        self.d.app.accept_csv();
        while self.d.app.is_loading() {
            let Ok(e) = self.d.rx.recv_timeout(Duration::from_secs(60)) else { panic!("it is not read: {}", self.did) };
            self.d.app.handle_event(e);
        }
        self.paint();
    }
    /// Another file is opened, gone over, changed and closed.
    fn one_file(&mut self, i: usize) {
        let Some(f) = self.others.get(i % self.others.len().max(1)).cloned() else { return };
        self.opened(f);
        (0..6).for_each(|_| {
            self.d.app.wheel(0., 300., Mods::default());
            self.paint();
        });
        if i % 2 == 0 {
            self.sentence();
            self.d.app.confirm_cell(0, 0);
            self.autosave();
        }
        self.paint();
        self.back();
    }
    /// All the files open at once, each one looked at, and closed.
    fn all_files(&mut self, _: usize) {
        for f in self.others.clone() {
            self.opened(f);
        }
        for k in 0..self.d.app.tabs.len() {
            self.act(Action::Tab(k));
        }
        self.quiet();
        self.back();
    }
    fn pasted(&mut self, i: usize) {
        if i % 50 == 0 {
            self.keys(&["^a", "Delete"]);
        }
        self.typed("ab cd");
        self.keys(&["Enter", "+Up", "^c", "Right", "^v"]);
    }
    /// A picture of a screenshot's size, pasted and taken away.
    fn big_picture(&mut self, i: usize) {
        let b = Arc::new(clip::insertable_image(bitmap(1600, 900, i as u32)).expect("a picture"));
        self.d.app.paste_from(&mut clip::Memory(Some(clip::Offer::new(String::new(), Some(Arc::new(clip::Ready(clip::PNG, b)))))));
        self.paint();
        // In a text the cursor is after it.
        let text = matches!(self.d.app.view(), Some(View::Word(_)));
        self.key(if text { "Backspace" } else { "Delete" });
        self.key("Esc");
    }
    fn preview(&mut self, _: usize) {
        self.act(Action::Print);
        self.quiet();
        (0..3).for_each(|_| {
            self.key("PageDown");
            self.paint();
        });
        self.quiet();
        self.key("Esc");
        self.back();
    }
    /// The window goes to a screen with another scale.
    fn other_scale(&mut self, i: usize) {
        let e = [1., 1.25, 1.5, 1.75, 2., 3.][i % 6];
        let (w, h) = ((SIZE.0 as f32 * e) as usize, (SIZE.1 as f32 * e) as usize);
        let mut px = vec![0; w * h];
        self.d.app.paint(&mut px, w, h, e);
        self.d.app.wheel(0., 40., Mods::default());
        self.d.app.paint(&mut px, w, h, e);
    }
}
