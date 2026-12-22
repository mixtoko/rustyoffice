//! Somebody typing, without a window: what the `typing` target of the fuzzer does. Not in the
//! program (see the feature `typing`).
//!
//! A script is text, so that one that fails can be read and cut by hand. Its first line says the
//! new document, the language of the interface, how it is saved and whether a screen reader is on:
//! `docx es odt`, `xlsx en xlsx reader`. Each of the others is a step:
//! `t:` types what follows, `k:` presses a key (`^` with Control, `+` with Shift, `!` with Alt),
//! `c:x,y` clicks, `b:` draws a text box to type in and `s:` saves.
use super::impress::{Op, OpD};
use super::*;
use crate::clip;
use crate::lang::{self, Lang};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

const SIZE: (usize, usize) = (760, 480);
/// Longest script, in steps, and longest text of one.
const MAX_STEPS: usize = 400;
const MAX_TEXT: usize = 400;
/// Cells and text of a sheet looked at after it is read back.
const CELLS: (u32, u32) = (60, 30);

/// Keeps from one script to the next what is slow to load.
#[derive(Default)]
pub struct Typist {
    fonts: Fonts,
    px: Vec<u32>,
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
        if !matches!((kind, ext), ("docx", "docx" | "odt") | ("xlsx", "xlsx" | "ods") | ("pptx", "pptx" | "odp") | ("odg", "odg")) {
            return false;
        }
        crate::settings::keep_in_memory();
        lang::set_global(language);
        crate::a11y::set_on(head.get(3) == Some(&"reader"));
        let path = dir.join(format!("typed.{ext}"));
        // The one of the script before.
        let _ = std::fs::remove_file(&path);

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
        for (i, s) in lines.take(MAX_STEPS).enumerate() {
            // Not every key is drawn, as when somebody types fast; what is clicked has been.
            if i % 3 == 0 || s.starts_with(['b', 'c']) {
                d.paint(&mut self.px);
            }
            d.step(s, &path);
        }
        d.paint(&mut self.px);
        d.save(&path);
        d.paint(&mut self.px);
        let before = d.said();
        self.fonts = std::mem::take(&mut d.app.fonts);
        drop(d);

        let mut d = Desk::new(std::mem::take(&mut self.fonts));
        d.app.open(path.clone());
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
        let after = d.said();
        if let Some((i, (a, b))) = before.iter().zip(&after).enumerate().find(|(_, (a, b))| a != b) {
            panic!("line {i} was {a:?} and is read as {b:?}");
        }
        if before.len() != after.len() {
            panic!("{} lines were saved and {} are read", before.len(), after.len());
        }
        // And it can be gone on with.
        d.step("k:End", &path);
        d.step("t:x", &path);
        d.paint(&mut self.px);
        self.fonts = std::mem::take(&mut d.app.fonts);
        let _ = std::fs::remove_file(&path);
        true
    }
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
                if let Some((k, m)) = key(v) {
                    let o = self.app.key(k, m, None);
                    self.answer(o);
                }
            }
            "c" => {
                if let Some((x, y)) = xy(v) {
                    self.click(x, y);
                }
            }
            "b" => self.text_box(),
            "s" => self.save(path),
            _ => {}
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
    fn click_shape(&mut self, i: usize) {
        let Some(v) = self.app.slides() else { return };
        let Some(f) = v.shapes().get(i).cloned() else { return };
        let (x, y) = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
        self.click(x, y);
    }
    fn text_box(&mut self) {
        if self.app.slides().is_none() {
            return;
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
    fn said(&mut self) -> Vec<String> {
        let _ = match self.app.view() {
            Some(View::Word(_)) => self.app.load_word(),
            Some(View::Slides(_)) => self.app.load_slides(),
            _ => Ok(()),
        };
        let current = self.app.current;
        match self.app.tabs.get_mut(current).map(|t| &mut t.view) {
            Some(View::Word(v)) => {
                let Some(d) = v.document() else { panic!("the document cannot be edited") };
                let (t, _) = document::plain::from_document(d, document::plain::Format::Text, None, "");
                // A page break (`\f`) is not text in ODF, but something of the paragraph after it:
                // there may be an empty one more, or less.
                String::from_utf8_lossy(&t).split(['\u{c}', '\n']).filter(|l| !l.is_empty()).map(str::to_string).collect()
            }
            Some(View::Sheet(v)) => v
                .workbook
                .sheets
                .iter()
                .flat_map(|h| (0..CELLS.0).map(move |r| (h, r)))
                .map(|(h, r)| (0..CELLS.1).map(|c| v.workbook.visible(h, r, c)).collect::<Vec<_>>().join("\t").trim_end_matches('\t').to_string())
                .collect(),
            Some(View::Slides(v)) => {
                let ids: Vec<u32> = v.shapes().iter().map(|f| f.id).collect();
                let i = v.current;
                let Some(e) = v.editor.as_mut() else { panic!("the slides cannot be edited") };
                // Of the others only that they are there: the shapes known are those in view.
                let mut o = vec![format!("{} slides", e.num())];
                if i == 0 {
                    o.extend(ids.iter().filter_map(|id| e.lines_of(i, *id)).flatten());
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
    // Nothing is printed, nor are files chosen: that is not of the document.
    if m.ctrl && matches!(name.to_ascii_lowercase().as_str(), "o" | "p" | "s" | "g") {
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
    fn short_words_in_every_document() {
        for kind in ["docx es docx", "docx en odt", "xlsx es xlsx", "xlsx de ods", "pptx fr pptx", "pptx es odp", "odg es odg"] {
            run(&format!("{kind}\nb:\nt:Plan B y \nk:Enter\nt:HOla  \"mundo\" 1/2 (c) - x\nk:+Home\nk:^c\nk:End\nk:^v\nk:^z\nk:^y\ns:\nk:Backspace"));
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
