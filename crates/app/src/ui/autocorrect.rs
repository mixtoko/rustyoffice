//! AutoCorrect while typing in RustyWriter, RustyCalc cells and RustyImpress text, its
//! settings (next to the spelling ones) and the «Opciones de autocorrección» dialog.
//! Nothing runs for ordinary letters: only a separator or a quote looks at the text.
use super::dialog::{Act, Content, Control, Dialog};
use super::*;
use ::spellcheck::autocorrect::{self as ac, Change, Place, Options, Table};
use std::collections::{BTreeSet, HashMap};

/// Languages whose replacement table can be edited, with their names.
const LANGUAGES: [(&str, &str); 8] = [("es", "Español"), ("en", "Inglés"), ("ca", "Catalán"), ("fr", "Francés"), ("de", "Alemán"), ("it", "Italiano"), ("pt", "Portugués"), ("gl", "Gallego")];
/// Shortest word that word completion collects, as in LibreOffice.
const MIN_COMPLETE: usize = 8;

#[derive(Default)]
pub(super) struct Auto {
    pub rules: Options,
    /// Replacement tables by language (`es`), read when first needed.
    tables: HashMap<String, Arc<Table>>,
    /// Long words of each tab, for word completion.
    words: HashMap<u64, BTreeSet<String>>,
    /// Completion on offer: tab and the rest of the word.
    pub suggested: Option<(u64, String)>,
    /// The text as the last typing left it: tab and version.
    typed: Option<(u64, u64)>,
}

impl Auto {
    /// The tab is closed, or goes to another window: its words are collected there again.
    pub fn forget_tab(&mut self, id: u64) {
        self.words.remove(&id);
    }
    /// The replacement tables are read again when next needed.
    pub fn forget_tables(&mut self) {
        self.tables.clear();
    }
}

/// `$XDG_CONFIG_HOME/rustyoffice/autocorreccion-es.txt`. None in tests.
fn table_path(language: &str) -> Option<PathBuf> {
    if cfg!(test) || !language.chars().all(|c| c.is_ascii_lowercase()) || language.is_empty() || language.len() > 3 {
        return None;
    }
    ::spellcheck::Personal::default_path().map(|p| p.with_file_name(format!("autocorreccion-{language}.txt")))
}
const MAX_TABLE: u64 = 4 << 20;
fn read_table(language: &str) -> Table {
    let read_back = table_path(language).filter(|p| p.exists()).and_then(|p| crate::settings::kept_text(&p, MAX_TABLE).ok());
    read_back.map_or_else(|| Table::default_value(language), |s| Table::from_text(&s))
}
/// Saves a whole table at once: the new file or the old one, never half.
fn save_table(language: &str, t: &Table) -> Result<(), String> {
    let Some(p) = table_path(language) else { return Ok(()) };
    let r = (|| {
        crate::settings::kept_text(&p, MAX_TABLE)?;
        crate::settings::write_atomic(&p, t.to_text().as_bytes())
    })();
    r.map_err(|e| trf!("no se ha podido guardar la tabla de reemplazo: {}", e))
}

/// Applies a change to a text field.
fn in_field(c: &mut TextField, x: &Change, base: usize) {
    let (a, b) = (base + x.from, base + x.until);
    if c.text.get(a..b).is_none() || c.cur != c.anchor {
        return;
    }
    let cur = c.cur;
    c.text.replace_range(a..b, &x.text);
    let n = (cur as i64 + x.text.len() as i64 - (b - a) as i64).max(0) as usize;
    c.set(n, false);
}
/// A separator or a quote was typed: the only keys that can correct anything.
fn fires(written: &str) -> bool {
    written.chars().next_back().is_some_and(|c| ac::separator(c) || c == '"' || c == '\'' || c == '>')
}

pub(super) fn format_of(x: &ac::Change) -> Vec<ooxml::text_edit::TextFormat> {
    use ooxml::text_edit::TextFormat;
    match x.style {
        Some(ac::Style::Bold) => vec![TextFormat::Bold(true)],
        Some(ac::Style::Underline) => vec![TextFormat::Underline(true)],
        None => vec![],
    }
}
impl App {
    fn auto_table(&mut self, lang: &str) -> Arc<Table> {
        let l = ac::language(lang);
        self.spell.auto.tables.entry(l.clone()).or_insert_with(|| Arc::new(read_table(&l))).clone()
    }
    /// A word is another one from now on, in its language, as it is written.
    pub(super) fn always_correct(&mut self, lang: &str, from: &str, to: &str) -> Result<(), String> {
        let l = ac::language(lang);
        let mut t = (*self.auto_table(lang)).clone();
        t.set(from, to)?;
        save_table(&l, &t)?;
        self.spell.auto.tables.insert(l, Arc::new(t));
        self.program.ask(windows::Ask::Settings(self.window));
        Ok(())
    }
    /// Spelling language of the tab (the one chosen, or the default).
    fn autocorrect_lang(&self) -> String {
        let selected = match self.view() {
            Some(View::Sheet(v)) => v.spell.lang.clone(),
            Some(View::Slides(v)) => v.misspellings.lang.clone(),
            Some(View::Word(v)) => v.misspellings.lang.clone(),
            _ => None,
        };
        selected.unwrap_or_else(|| self.usual_lang().to_string())
    }
    pub(super) fn auto_rules(&self, text: bool) -> Option<Options> {
        if !self.spell.autocorrect {
            return None;
        }
        let mut r = self.spell.auto.rules.clone();
        if !text {
            (r.bold_underline, r.links) = (false, false);
        }
        Some(r)
    }

    // ---------- RustyWriter ----------

    /// The text of a document as it is now, by its tab and its version.
    fn text_now(&self) -> Option<(u64, u64)> {
        let p = self.tabs.get(self.current)?;
        if let View::Word(v) = &p.view { Some((p.id, v.version()?)) } else { None }
    }
    pub(super) fn just_typed(&mut self) {
        self.spell.auto.typed = self.text_now();
    }
    /// Leaving a cell with Tab ends what was being typed in it. What was there is not touched.
    pub(super) fn autocorrect_cell_left(&mut self) {
        if self.spell.auto.typed.is_some() && self.spell.auto.typed == self.text_now() {
            self.autocorrect_word("", true);
        }
    }
    /// After typing in a text document. `enter`: the paragraph is about to end.
    pub(super) fn autocorrect_word(&mut self, written: &str, enter: bool) {
        if !enter && !fires(written) {
            return;
        }
        let Some(r) = self.auto_rules(true) else { return };
        let Some(a) = (match self.view() {
            Some(View::Word(v)) => v.before_cursor(),
            _ => None,
        }) else {
            return;
        };
        let table = self.auto_table(&a.lang);
        let text = if enter { format!("{}\n", a.text) } else { a.text.clone() };
        let Some(c) = ac::on_type(&text, &r, &table, &a.lang, Place::Text, a.start).filter(|c| c.until <= a.text.len()) else { return };
        let f = &mut self.fonts;
        if let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            let _ = v.apply_autocorrect(f, &a, &c);
        }
    }

    // ---------- Word completion (RustyWriter) ----------

    /// After a letter: offers the rest of a long word already in the document.
    pub(super) fn word_completion(&mut self, written: &str) {
        self.spell.auto.suggested = None;
        if !self.spell.autocorrect || !self.spell.auto.rules.complete || !written.chars().all(char::is_alphabetic) {
            return;
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        let id = p.id;
        let View::Word(v) = &p.view else { return };
        let Some(a) = v.before_cursor() else { return };
        if !self.spell.auto.words.contains_key(&id) {
            // Once per document, and only with completion on.
            let mut set = BTreeSet::new();
            for g in v.laid_out_pages() {
                ac::collect(&g.text(), MIN_COMPLETE, &mut set);
            }
            self.spell.auto.words.insert(id, set);
        }
        let set = self.spell.auto.words.get_mut(&id).expect("recién puesto");
        let w: String = a.text.chars().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
        // What was just finished joins the list.
        if let Some(before) = a.text[..a.text.len() - w.len()].split(|c: char| !c.is_alphabetic()).nth_back(1) {
            ac::collect(before, MIN_COMPLETE, set);
        }
        self.spell.auto.suggested = ac::complete(&w, set).map(|r| (id, r.to_string()));
    }
    /// Enter with a completion on offer takes it. Returns if it did.
    pub(super) fn accept_completion(&mut self) -> bool {
        let Some((id, r)) = self.spell.auto.suggested.take() else { return false };
        if self.tabs.get(self.current).map(|p| p.id) != Some(id) {
            return false;
        }
        self.in_word(|v, f| v.write(f, &r));
        true
    }
    /// The completion in grey after the cursor.
    pub(super) fn paint_completion(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some((id, r)) = self.spell.auto.suggested.clone() else { return };
        let Some(p) = self.tabs.get(self.current).filter(|p| p.id == id) else { return };
        let View::Word(v) = &p.view else { return };
        let Some((x, y, h, size)) = v.completion_point() else { return };
        let face = self.fonts.find("Carlito", false, true);
        let shape = self.fonts.shape_text(&face, &r);
        let w = shape.width * size;
        o.push(Command::Rect { x, y, w: w + 2., h, color: t.field });
        o.push(Command::Text { x: x + 1., y: y + h * 0.78, size, color: t.muted, shape, rotation: 0. });
    }

    // ---------- Text fields: RustyCalc cells and RustyImpress notes ----------

    /// After typing in the cell being edited.
    /// `written` is `\n` when Enter or Tab is about to confirm the cell.
    pub(super) fn autocorrect_cell(&mut self, written: &str) {
        if !fires(written) {
            return;
        }
        let end = written == "\n";
        let Some(mut r) = self.auto_rules(false) else { return };
        // The apostrophe of a name has to match the one in the data it is looked for in.
        r.single_quotes = false;
        let lang = self.autocorrect_lang();
        let table = self.auto_table(&lang);
        let Some(c) = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()) else { return };
        let all = c.field.text.trim_start();
        if all.starts_with(|x: char| x.is_ascii_digit() || "=+-@".contains(x)) {
            return;
        }
        let base = c.field.text[..c.field.cur].rfind('\n').map_or(0, |i| i + 1);
        let n = c.field.cur - base;
        let line = format!("{}{}", &c.field.text[base..c.field.cur], if end { "\n" } else { "" });
        // A cell is not a sentence: «kg» stays as it is, and only what follows a full stop starts one.
        if let Some(x) = ac::on_type(&line, &r, &table, &lang, Place::Cell, false).filter(|x| x.until <= n) {
            // What was typed is a step, and its correction another.
            self.follow_letters();
            if let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) {
                in_field(&mut c.field, &x, base);
            }
        }
    }
    /// After typing in the speaker notes.
    pub(super) fn autocorrect_notes(&mut self, written: &str) {
        if !fires(written) {
            return;
        }
        let Some(r) = self.auto_rules(false) else { return };
        let lang = self.autocorrect_lang();
        let table = self.auto_table(&lang);
        let Some(c) = self.slides().and_then(|v| v.notes_field.as_mut()) else { return };
        let base = c.text[..c.cur].rfind('\n').map_or(0, |i| i + 1);
        let line = &c.text[base..c.cur];
        if let Some(x) = ac::on_type(line, &r, &table, &lang, Place::Text, true) {
            in_field(c, &x, base);
        }
    }
    /// What is to be corrected in the text of a shape, before the cursor, after typing `written`: `\n`
    /// when its paragraph is about to end. `links`: addresses can be links there.
    pub(super) fn correction(&mut self, written: &str, before: &str, links: bool) -> Option<ac::Change> {
        if !fires(written) {
            return None;
        }
        let mut r = self.auto_rules(true)?;
        r.links &= links;
        let lang = self.autocorrect_lang();
        let table = self.auto_table(&lang);
        let ended = if written == "\n" { format!("{before}\n") } else { String::new() };
        let text = if ended.is_empty() { before } else { &ended };
        ac::on_type(text, &r, &table, &lang, Place::Text, true).filter(|c| c.until <= before.len())
    }

    // ---------- RustyImpress ----------

    /// After typing in a shape's text.
    pub(super) fn autocorrect_slides(&mut self, written: &str) {
        let Some(v) = self.slides() else { return };
        let Some(t) = v.text.clone().filter(|t| t.cur == t.anchor) else { return };
        let i = v.current;
        let Some(e) = v.editor.as_mut() else { return };
        let para = e.logical(i, t.body, t.cur.p);
        let Some(x) = para.get(..t.cur.i).and_then(|before| self.correction(written, before, true)) else { return };
        use presentation::edit::BodyPos;
        let format = format_of(&x);
        let (a, b) = (BodyPos { p: t.cur.p, i: x.from }, BodyPos { p: t.cur.p, i: x.until });
        if let Some(to) = &x.link {
            let there = self.slides().and_then(|v| v.editor.as_mut()?.link_range(i, t.body, BodyPos { i: x.from + 1, ..a }));
            if there.is_none() {
                self.in_text(|e, i, t| {
                    e.close_group();
                    let body = e.link(i, t.shape, t.body, a, b, Some(&presentation::ClickAction::Web(to.clone())))?;
                    e.close_group();
                    Ok((body, t.cur))
                });
            }
            return;
        }
        self.in_text(|e, i, t| {
            // Its own undo step, apart from the typing around it.
            e.correct(i, t.shape, t.body, (a, b), &x.text, &format, t.cur)
        });
    }

    // ---------- Options dialog ----------

    pub(super) fn open_autocorrect_options(&mut self) {
        let mut d = AutocorrectDialog { rules: self.spell.auto.rules.clone(), active: self.spell.autocorrect, page: 0, language: 0, tables: HashMap::new(), selected: 0, changed: Default::default(), capitals: false, exception: 0 };
        let l = ac::language(&self.autocorrect_lang());
        d.language = LANGUAGES.iter().position(|x| x.0 == l).unwrap_or(0);
        d.load(self);
        self.open_dialog(Box::new(d), vec![(FROM_FIELD, String::new()), (TO_FIELD, String::new()), (EXCEPTION, String::new())], TABS);
    }
}

const TABS: u8 = 1;
const ACTIVE: u8 = 2;
const CHECKBOXES: u8 = 10;
const LANGUAGE: u8 = 30;
const FROM_FIELD: u8 = 31;
const TO_FIELD: u8 = 32;
const SET: u8 = 33;
const REMOVE: u8 = 34;
const LIST: u8 = 35;
const RESTORE: u8 = 36;
const EXCEPTION: u8 = 37;
const KIND: u8 = 38;
const ADD: u8 = 39;
const FORGET: u8 = 40;
const EXCEPTIONS: u8 = 41;
const DOUBLE: u8 = 42;
const SINGLE: u8 = 43;

struct AutocorrectDialog {
    rules: Options,
    active: bool,
    page: usize,
    language: usize,
    /// Tables being edited, by language.
    tables: HashMap<&'static str, Table>,
    selected: usize,
    changed: std::collections::HashSet<&'static str>,
    /// Exceptions being looked at: words with two capitals, or abbreviations.
    capitals: bool,
    exception: usize,
}
impl AutocorrectDialog {
    fn key(&self) -> &'static str {
        LANGUAGES[self.language.min(LANGUAGES.len() - 1)].0
    }
    fn load(&mut self, app: &mut App) {
        let k = self.key();
        if !self.tables.contains_key(k) {
            let t = (*app.auto_table(k)).clone();
            self.tables.insert(k, t);
        }
    }
    fn exceptions(&self) -> Vec<String> {
        self.table().map(|t| if self.capitals { &t.capitals } else { &t.abbreviations }.iter().cloned().collect()).unwrap_or_default()
    }
    fn exception_rows(&self, f: &mut Vec<Vec<Control>>) {
        let of_language = ac::quotes(self.key());
        let list = |own: &[char], all: &[[char; 2]; 5]| -> Vec<String> { std::iter::once(trf!("Las del idioma ({} {})", own[0], own[1])).chain(all.iter().map(|q| format!("{} {}", q[0], q[1]))).collect() };
        let at = |q: Option<[char; 2]>, all: &[[char; 2]; 5]| q.and_then(|q| all.iter().position(|x| *x == q)).map_or(0, |i| i + 1);
        let (double, single) = self.table().map_or((None, None), |t| (t.double, t.single));
        f.push(vec![Control::Label("Comillas dobles".into()), Control::Dropdown { id: DOUBLE, width: 160., options: list(&of_language[..2], &ac::DOUBLE_QUOTES), selected: at(double, &ac::DOUBLE_QUOTES) }]);
        f.push(vec![Control::Label("Comillas simples".into()), Control::Dropdown { id: SINGLE, width: 160., options: list(&of_language[2..], &ac::SINGLE_QUOTES), selected: at(single, &ac::SINGLE_QUOTES) }]);
        let kinds = ["Abreviaturas: no empieza frase detrás", "Palabras con DOs MAyúsculas"].map(|x| crate::lang::tr(x).to_string()).to_vec();
        f.push(vec![Control::Dropdown { id: KIND, width: 300., options: kinds, selected: self.capitals as usize }]);
        f.push(vec![Control::TextField { id: EXCEPTION, width: 180. }, Control::Button { id: ADD, text: "Añadir".into() }, Control::Button { id: FORGET, text: "Eliminar".into() }]);
        let v = self.exceptions();
        let n = v.len();
        f.push(vec![Control::List { id: EXCEPTIONS, width: 480., rows: 6, options: v, selected: self.exception.min(n.saturating_sub(1)) }]);
    }
    fn table(&self) -> Option<&Table> {
        self.tables.get(self.key())
    }
}
impl Content for AutocorrectDialog {
    fn list_name(&self, id: u8) -> &'static str {
        match id {
            EXCEPTION => "Excepción",
            _ => "",
        }
    }
    fn title(&self) -> String {
        "Opciones de autocorrección".into()
    }
    fn width(&self) -> f32 {
        520.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut f = vec![vec![Control::Tabs { id: TABS, options: vec!["Opciones", "Reemplazar", "Comillas y excepciones"], selected: self.page }]];
        if self.page == 0 {
            f.push(vec![Control::Checkbox { id: ACTIVE, text: "Autocorrección al escribir".into(), on: self.active }]);
            for (i, (k, text)) in ac::KEYS.iter().enumerate() {
                f.push(vec![Control::Checkbox { id: CHECKBOXES + i as u8, text: format!("     {}", crate::lang::tr(text)), on: self.rules.value(k) }]);
            }
            f.push(vec![Control::Muted("Las direcciones, el completado y las listas son solo de RustyWriter; la negrita y el subrayado, de RustyWriter y RustyImpress.".into())]);
            return f;
        }
        let names = LANGUAGES.iter().map(|x| x.1.to_string()).collect();
        f.push(vec![Control::Label("Idioma".into()), Control::Dropdown { id: LANGUAGE, width: 160., options: names, selected: self.language }]);
        if self.page == 2 {
            self.exception_rows(&mut f);
            return f;
        }
        f.push(vec![Control::Label("Reemplazar".into()), Control::TextField { id: FROM_FIELD, width: 120. }, Control::Label("por".into()), Control::TextField { id: TO_FIELD, width: 180. }]);
        let list: Vec<String> = self.table().map(|t| t.list().into_iter().map(|(a, b)| format!("{a}   →   {b}")).collect()).unwrap_or_default();
        let n = list.len();
        f.push(vec![Control::List { id: LIST, width: 480., rows: 9, options: list, selected: self.selected.min(n.saturating_sub(1)) }]);
        f.push(vec![Control::Button { id: SET, text: "Añadir o cambiar".into() }, Control::Button { id: REMOVE, text: "Eliminar".into() }, Control::Button { id: RESTORE, text: "Restaurar la tabla".into() }]);
        f
    }
    fn enter(&self, d: &Dialog) -> Option<u8> {
        match d.focus {
            FROM_FIELD | TO_FIELD if d.typed_in(&[FROM_FIELD, TO_FIELD]) => Some(SET),
            EXCEPTION if d.typed_in(&[EXCEPTION]) && !d.text(EXCEPTION).trim().is_empty() => Some(ADD),
            _ => None,
        }
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(TABS, i) => self.page = i as usize % 3,
            Act::Toggle(ACTIVE) => self.active = !self.active,
            Act::Toggle(i) if (CHECKBOXES..CHECKBOXES + ac::KEYS.len() as u8).contains(&i) => {
                if let Some(b) = self.rules.field(ac::KEYS[(i - CHECKBOXES) as usize].0) {
                    *b = !*b;
                }
            }
            Act::Choose(LANGUAGE, i) => {
                self.language = i as usize % LANGUAGES.len();
                (self.selected, self.exception) = (0, 0);
                self.load(app);
            }
            Act::Choose(LIST, i) => {
                self.selected = i as usize;
                if let Some((a, b)) = self.table().and_then(|t| t.list().get(i as usize).map(|(a, b)| (a.to_string(), b.to_string()))) {
                    d.set(FROM_FIELD, &a);
                    d.set(TO_FIELD, &b);
                    d.kept();
                }
            }
            Act::Choose(i @ (DOUBLE | SINGLE), q) => {
                let k = self.key();
                if let Some(t) = self.tables.get_mut(k) {
                    let of = |all: &[[char; 2]; 5]| (q as usize).checked_sub(1).and_then(|q| all.get(q)).copied();
                    if i == DOUBLE {
                        t.double = of(&ac::DOUBLE_QUOTES);
                    } else {
                        t.single = of(&ac::SINGLE_QUOTES);
                    }
                    self.changed.insert(k);
                }
            }
            Act::Choose(KIND, i) => (self.capitals, self.exception) = (i == 1, 0),
            Act::Choose(EXCEPTIONS, i) => {
                self.exception = i as usize;
                if let Some(w) = self.exceptions().get(i as usize) {
                    d.set(EXCEPTION, w);
                    d.kept();
                }
            }
            Act::Button(ADD) => {
                let (k, w) = (self.key(), d.text(EXCEPTION).to_string());
                match self.tables.get_mut(k).map(|t| t.add_exception(self.capitals, &w)) {
                    Some(Ok(w)) => {
                        self.changed.insert(k);
                        self.exception = self.exceptions().iter().position(|x| *x == w).unwrap_or(0);
                        d.set(EXCEPTION, "");
                        d.kept();
                    }
                    Some(Err(e)) => d.note = Some(e),
                    None => {}
                }
            }
            Act::Button(FORGET) => {
                // What is typed, or the one that is marked.
                let v = self.exceptions();
                let typed = d.text(EXCEPTION).trim().trim_end_matches('.').to_string();
                let w = v.iter().find(|x| x.to_lowercase() == typed.to_lowercase()).or(v.get(self.exception).filter(|_| typed.is_empty()));
                let k = self.key();
                if let (Some(w), Some(t)) = (w, self.tables.get_mut(k)) {
                    if t.remove_exception(self.capitals, w) {
                        self.changed.insert(k);
                        d.set(EXCEPTION, "");
                    }
                }
            }
            Act::Button(SET) => {
                let (de, a) = (d.text(FROM_FIELD).to_string(), d.text(TO_FIELD).to_string());
                let k = self.key();
                if let Some(t) = self.tables.get_mut(k) {
                    match t.set(&de, &a) {
                        Ok(()) => {
                            self.changed.insert(k);
                            self.selected = t.list().iter().position(|x| x.0 == de.trim()).unwrap_or(0);
                            d.kept();
                        }
                        Err(e) => d.note = Some(e),
                    }
                }
            }
            Act::Button(REMOVE) => {
                let k = self.key();
                let de = d.text(FROM_FIELD).trim().to_string();
                if let Some(t) = self.tables.get_mut(k) {
                    if t.remove(&de) {
                        self.changed.insert(k);
                        d.set(FROM_FIELD, "");
                        d.set(TO_FIELD, "");
                    }
                }
            }
            Act::Button(RESTORE) => {
                let k = self.key();
                self.tables.insert(k, Table::default_value(k));
                self.changed.insert(k);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        for k in self.changed.iter() {
            if let Some(t) = self.tables.get(k) {
                save_table(k, t)?;
                app.spell.auto.tables.insert(k.to_string(), Arc::new(t.clone()));
            }
        }
        app.spell.auto.rules = self.rules.clone();
        app.spell.autocorrect = self.active;
        app.spell.auto.suggested = None;
        app.save_spell_settings();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn with_auto(b: &mut Bench) {
        b.app.spell.autocorrect = true;
    }
    fn word_text(b: &mut Bench) -> String {
        b.app.make(Action::All);
        let s = match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => v.copy(),
            _ => String::new(),
        };
        if let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
            v.at_end();
        }
        s
    }
    fn typed(b: &mut Bench, s: &str) {
        for c in s.chars() {
            let k = if c == '\n' { Key::Enter } else { Key::Char(c.to_lowercase().next().unwrap_or(c)) };
            b.app.key(k, Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }

    /// As 0.2.0 wrote it, without the rules that came later, and with a line of a version to come.
    #[test]
    fn rules_of_other_versions() {
        let d = testdir::TempDir::new("older-spelling");
        crate::settings::HERE.set(Some(d.to_path_buf()));
        let p = d.join("ortografia");
        std::fs::write(&p, "revisar=no\nautocorreccion=si\nmayuscula_frase=no\nguiones=no\nregla_futura=no\n").unwrap();
        let mut b = Bench::new();
        b.app.reread_spell_settings();
        let r = &b.app.spell.auto.rules;
        assert!(b.app.spell.autocorrect && !r.sentence_case && !r.dashes && r.arrows);
        b.app.spell.auto.rules.links = false;
        b.app.save_spell_settings();
        let t = std::fs::read_to_string(&p).unwrap();
        let has = |l: &str| t.lines().filter(|x| *x == l).count() == 1;
        assert!(has("guiones=no") && has("enlaces=no") && has("regla_futura=no") && t.matches("revisar=").count() == 1, "{t}");
        crate::settings::HERE.set(None);
    }
    #[test]
    fn word_all_rules_and_undo() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        with_auto(&mut b);
        typed(&mut b, "hola qeu tal. dijo \"si\" -> (c) uno - dos\nfin ");
        assert_eq!(word_text(&mut b), "Hola que tal. Dijo “si” → © uno – dos\nFin ");
        // Ctrl+Z right after a correction undoes only the correction.
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        with_auto(&mut b);
        typed(&mut b, "x qeu ");
        assert_eq!(word_text(&mut b), "X que ");
        b.key(Key::Char('z'), true);
        assert_eq!(word_text(&mut b), "X qeu ");
        // Off: nothing changes.
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        typed(&mut b, "hola qeu \"x\" ");
        assert_eq!(word_text(&mut b), "hola qeu \"x\" ");
    }

    /// Nothing is left chosen: what is typed next would take its place.
    #[test]
    fn writing_goes_on_after_a_correction_is_undone() {
        for (first, undone, then, all) in [
            ("a 1/2 ", 1, "b", "A 1/2 b"),
            ("a qeu ", 1, "b", "A qeu b"),
            ("a *b* ", 1, "c", "A *b* c"),
            ("a www.b.es ", 1, "c", "A www.b.es c"),
            ("a \"", 1, "b", "A \"b"),
            ("a -- b ", 1, "c", "A -- b c"),
            ("a qeu\n", 2, "s", "A qeus"),
            ("- ", 1, "b", "- b"),
            ("1. ", 1, "b", "1. b"),
            ("---\n", 1, "b", "---b"),
        ] {
            let mut b = Bench::new();
            b.app.make(Action::NewDocument);
            with_auto(&mut b);
            typed(&mut b, first);
            for _ in 0..undone {
                b.key(Key::Char('z'), true);
            }
            typed(&mut b, then);
            assert_eq!(word_text(&mut b), all, "{first}");
        }
        // Done again, too.
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        with_auto(&mut b);
        typed(&mut b, "a qeu ");
        b.key(Key::Char('z'), true);
        b.key(Key::Char('y'), true);
        typed(&mut b, "b");
        assert_eq!(word_text(&mut b), "A que b");
    }

    #[test]
    fn quotes_and_exceptions_of_ones_own() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        with_auto(&mut b);
        b.app.open_autocorrect_options();
        let es = LANGUAGES.iter().position(|x| x.0 == ac::language(&b.app.autocorrect_lang())).unwrap() as u16;
        b.app.dialog_action(Act::Choose(TABS, 2));
        b.app.dialog_action(Act::Choose(LANGUAGE, es));
        b.app.dialog_action(Act::Choose(DOUBLE, 2));
        for (kind, w) in [(0, "Admón."), (1, "MIes")] {
            b.app.dialog_action(Act::Choose(KIND, kind));
            b.app.dialog.as_mut().unwrap().set(EXCEPTION, w);
            b.app.dialog_action(Act::Button(ADD));
            b.paint();
        }
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        typed(&mut b, "la admón. de \"MIes\" y ANtes. bien ");
        assert_eq!(word_text(&mut b), "La admón. de «MIes» y Antes. Bien ");
    }

    #[test]
    fn word_bold_and_links() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        with_auto(&mut b);
        typed(&mut b, "Es *muy* bueno, ve a www.ejemplo.com hoy ");
        assert_eq!(word_text(&mut b), "Es muy bueno, ve a www.ejemplo.com hoy ");
        let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
        let xml = String::from_utf8_lossy(&v.document_bytes()).to_string();
        assert!(xml.contains("<w:b/>") || xml.contains("<w:b "), "{xml}");
        assert!(xml.contains("w:hyperlink"), "{xml}");
    }

    #[test]
    fn cell_corrects_and_keeps_formulas() {
        let mut b = Bench::new();
        b.action(Action::New);
        with_auto(&mut b);
        b.app.start_cell(Some("h"));
        typed(&mut b, "ola qeu (c) ");
        let text = |b: &Bench| b.app.tabs[b.app.current].cell.as_ref().unwrap().field.text.clone();
        assert_eq!(text(&b), "hola que © ");
        // Ctrl+Z takes back just the last correction.
        b.key(Key::Char('z'), true);
        assert_eq!(text(&b), "hola que (c) ");
        b.key(Key::Esc, false);
        // Enter corrects the last word before confirming the cell.
        b.app.start_cell(Some("b"));
        typed(&mut b, "ien qeu");
        b.key(Key::Enter, false);
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        assert_eq!(v.workbook.raw(&h, h.cell(0, 0).unwrap()), "bien que");
        b.app.start_cell(Some("="));
        typed(&mut b, "si(a1=\"qeu\";1;2) ");
        assert_eq!(text(&b), "=si(a1=\"qeu\";1;2) ");
        b.key(Key::Esc, false);
        b.app.start_cell(Some("1"));
        typed(&mut b, "/2 ");
        assert_eq!(text(&b), "1/2 ");
    }

    #[test]
    fn slides_text_and_notes() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        with_auto(&mut b);
        let v = b.app.slides().unwrap();
        let f = v.shapes()[0].clone();
        let c = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
        b.click(c.0, c.1);
        typed(&mut b, "hola qeu *tal* ");
        let text = |b: &mut Bench| {
            let v = b.app.slides().unwrap();
            let body = v.shape(f.id).and_then(|f| f.text.as_ref()).map(|t| t.body).unwrap();
            v.editor.as_mut().unwrap().logical(0, body, 0)
        };
        assert_eq!(text(&mut b), "Hola que tal ");
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "Hola que *tal* ");
        // What ends the paragraph too, in a step of its own.
        typed(&mut b, "y -- fin qeu\n");
        assert_eq!(text(&mut b), "Hola que *tal* y – fin que");
        b.key(Key::Char('z'), true);
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "Hola que *tal* y – fin qeu");
        typed(&mut b, "z");
        assert_eq!(text(&mut b), "Hola que *tal* y – fin qeuz");
        b.key(Key::Esc, false);
        // Speaker notes: a text field.
        let n = b.app.slides().unwrap().position.notes;
        b.click(n[0] + 30., n[1] + 20.);
        typed(&mut b, "dijo qeu ");
        let notes = |b: &mut Bench| b.app.slides().unwrap().notes_field.as_ref().map(|c| c.text.clone());
        assert_eq!(notes(&mut b).as_deref(), Some("Dijo que "));
        b.key(Key::Char('z'), true);
        assert_eq!(notes(&mut b).as_deref(), Some("Dijo qeu "));
    }

    #[test]
    fn addresses_typed_in_slides_are_links() {
        use presentation::{edit::BodyPos, ClickAction};
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        with_auto(&mut b);
        let v = b.app.slides().unwrap();
        let f = v.shapes()[0].clone();
        let c = v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.));
        b.click(c.0, c.1);
        let link = |b: &mut Bench, p: usize, i: usize| {
            let v = b.app.slides().unwrap();
            let body = v.shape(f.id).and_then(|f| f.text.as_ref()).map(|t| t.body).unwrap();
            let r = v.editor.as_mut().unwrap().link_range(0, body, BodyPos { p, i });
            r.map(|(c, a, b)| (c, a.i, b.i))
        };
        let web = |s: &str, a, b| Some((ClickAction::Web(s.into()), a, b));
        typed(&mut b, "Ve a www.ejemplo.com hoy");
        assert_eq!(link(&mut b, 0, 8), web("https://www.ejemplo.com", 5, 20));
        assert!(link(&mut b, 0, 3).is_none() && link(&mut b, 0, 23).is_none());
        // What ends with the paragraph, whose next one is not a link.
        typed(&mut b, " o ana@ejemplo.com\nmás");
        assert_eq!(link(&mut b, 0, 30), web("mailto:ana@ejemplo.com", 27, 42));
        assert!(link(&mut b, 1, 1).is_none());
        // A step of its own: undone, the text stays.
        for _ in 0..3 {
            b.key(Key::Char('z'), true);
        }
        let v = b.app.slides().unwrap();
        let body = v.shape(f.id).and_then(|f| f.text.as_ref()).map(|t| t.body).unwrap();
        assert_eq!(v.editor.as_mut().unwrap().logical(0, body, 0), "Ve a www.ejemplo.com hoy o ana@ejemplo.com");
        assert!(link(&mut b, 0, 30).is_none() && link(&mut b, 0, 8).is_some());
    }

    #[test]
    fn options_and_table_from_dialog() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.open_autocorrect_options();
        b.paint();
        // Turn AutoCorrect on and capitals off.
        b.app.dialog_action(Act::Toggle(ACTIVE));
        b.app.dialog_action(Act::Toggle(CHECKBOXES));
        b.app.dialog_action(Act::Choose(TABS, 1));
        b.paint();
        if let Some(d) = &mut b.app.dialog {
            d.set(FROM_FIELD, "xq");
            d.set(TO_FIELD, "porque");
        }
        b.app.dialog_action(Act::Button(SET));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        assert!(b.app.spell.autocorrect && !b.app.spell.auto.rules.sentence_case);
        typed(&mut b, "hola xq si ");
        assert_eq!(word_text(&mut b), "hola porque si ");
    }

    #[test]
    fn enter_adds_the_replacement_that_is_written() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.open_autocorrect_options();
        b.app.dialog_action(Act::Toggle(ACTIVE));
        b.app.dialog_action(Act::Choose(TABS, 1));
        b.paint();
        for (id, s) in [(FROM_FIELD, "xq"), (TO_FIELD, "porque")] {
            b.app.dialog.as_mut().unwrap().focus = id;
            for c in s.chars() {
                b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
            }
        }
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_some());
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        typed(&mut b, "hola xq si ");
        assert_eq!(word_text(&mut b), "Hola porque si ");
    }

    /// «Sehr geehrte Frau Müller,» and the letter goes on in lower case.
    #[test]
    fn after_a_greeting_in_german() {
        for (lang, gap, want) in [("de-DE", "\n", "hiermit "), ("de-DE", "\n\n", "hiermit "), ("en-GB", "\n", "Hiermit ")] {
            let mut b = Bench::new();
            b.app.make(Action::NewDocument);
            with_auto(&mut b);
            if let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
                v.misspellings.lang = Some(lang.into());
            }
            typed(&mut b, &format!("Sehr geehrte Frau Weiss,{gap}hiermit "));
            assert!(word_text(&mut b).ends_with(want), "{lang} {gap:?}: {}", word_text(&mut b));
            typed(&mut b, "bitte. danke ");
            assert!(word_text(&mut b).ends_with("Danke "));
        }
    }

    #[test]
    fn word_completion_in_word() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        with_auto(&mut b);
        b.app.spell.auto.rules.complete = true;
        b.app.spell.auto.rules.sentence_case = false;
        typed(&mut b, "extraordinario y extr");
        assert_eq!(b.app.spell.auto.suggested.as_ref().map(|s| s.1.as_str()), Some("aordinario"));
        typed(&mut b, "\n");
        assert_eq!(word_text(&mut b), "extraordinario y extraordinario");
        // Its words go with it.
        assert_eq!(b.app.spell.auto.words.len(), 1);
        b.app.close(b.app.current);
        assert!(b.app.spell.auto.words.is_empty());
        // Off by default: no offer.
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        with_auto(&mut b);
        typed(&mut b, "extraordinario y extr");
        assert!(b.app.spell.auto.suggested.is_none());
    }
}
