//! Spelling in the three applications: menu of an underlined word, Tools menu and
//! checking with F7. What is specific to RustyCalc and RustyImpress is in `others`.
use super::*;
use crate::sheet_view::spelling::SheetMisspellings;
use ::spreadsheet::shape_words::InShape;
use crate::word_view::spelling::{twice, SharedStr, Misspelling, SpellService};
use std::time::Duration;

mod dictionaries;
mod others;
mod slide_words;
mod own_words;
#[cfg(test)]
mod shapes_tests;

const MAX_SUGG: usize = 5;
/// Longest wait for the suggestions before opening the menu without them.
const WAIT: Duration = Duration::from_millis(30);
const WIDTH: f32 = 300.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Oo {
    /// Replace with the suggestion at that index.
    Change(u8),
    /// The one chosen in the panel, in the whole text.
    ChangeAll,
    /// Which one a word is always corrected with, from now on.
    AlwaysMenu,
    Always(u8),
    /// The second of two words that are the same.
    RemoveRepeated,
    IgnoreAll,
    Add,
    Tools,
    Activate,
    LangMenu,
    /// 0: each text's own; otherwise, one of the installed dictionaries.
    Lang(u8),
    /// Opens the F7 panel.
    Check,
    /// This time, in the panel.
    Ignore,
    Choose(u8),
    Close,
    Autocorrect,
    /// The AutoCorrect options dialog.
    AutocorrectOptions,
    /// Tools > Languages and Dictionaries.
    Dictionaries,
    /// Those of the personal dictionary.
    OwnWords,
    Nothing,
}

/// Where a misspelled word is, in each kind of document.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::ui) enum Place {
    Word { page_idx: usize, misspelling: Misspelling },
    /// Bytes of a cell's text.
    Cell { sheet: usize, f: u32, c: u32, a: usize, b: usize },
    /// The cell being edited, or the notes being written.
    TextField { a: usize, b: usize },
    /// Text of a slide (positions in its page), and once known, its shape and paragraph.
    Slide { i: usize, misspelling: Misspelling, pos: Option<(u32, u32, presentation::edit::BodyPos, presentation::edit::BodyPos)> },
    Notes { i: usize, a: usize, b: usize },
    /// Text of a shape of a sheet.
    Shape(InShape),
}

impl Place {
    /// It is well written, but twice.
    fn repeated(&self) -> bool {
        matches!(self, Place::Word { misspelling, .. } if misspelling.repeated)
    }
}

/// Word of the menu or the panel.
pub(super) struct Word {
    tab: u64,
    place: Place,
    word: String,
    /// Code of the dictionary it was checked with.
    lang: String,
    /// Not computed yet.
    sugg: Option<Vec<String>>,
}
struct Panel {
    /// Where it is, where it started, and whether it has already wrapped around the document.
    from: (usize, usize, usize),
    start: (usize, usize, usize),
    roundtrip: bool,
    selected: usize,
    message: Option<&'static str>,
    /// The language of the document, if it could not be checked.
    unchecked: Option<String>,
}

pub(super) struct Spelling {
    pub rev: SharedStr,
    word: Option<Word>,
    /// Position of the word's menu.
    in_menu: Option<(f32, f32)>,
    panel: Option<Panel>,
    pub autocorrect: bool,
    pub auto: super::autocorrect::Auto,
    langs: Vec<String>,
    /// Checks the text fields: the cell being edited and the speaker notes.
    fields: SheetMisspellings,
    /// Underlined words of those fields in the last frame, for the right click.
    seen: Vec<(Rect, Place, String)>,
}

impl Spelling {
    pub fn fresh(sender: EventSender) -> Spelling {
        let (check, auto, rules) = read_settings();
        let rev = SpellService::shared(Some(sender));
        if let Ok(mut r) = rev.lock() {
            (r.active, r.extra) = (check, read_extra());
        }
        let mut fields = SheetMisspellings::default();
        fields.rev = Some(rev.clone());
        let mut auto_ = super::autocorrect::Auto::default();
        auto_.rules = rules;
        Spelling { rev, word: None, in_menu: None, panel: None, autocorrect: auto, auto: auto_, langs: vec![], fields, seen: vec![] }
    }
}

impl Spelling {
    /// With the dictionaries of another window: each is loaded once, and a word ignored or added
    /// in one is so in all.
    pub fn share(&mut self, o: &Spelling) {
        self.rev = o.rev.clone();
        self.fields.rev = Some(o.rev.clone());
        self.autocorrect = o.autocorrect;
    }
}

/// `$XDG_CONFIG_HOME/rustyoffice/ortografia`, next to the theme. In tests, none.
fn settings() -> Option<PathBuf> {
    #[cfg(test)]
    return crate::settings::HERE.with_borrow(|d| d.as_ref().map(|d| d.join("ortografia")));
    #[cfg(not(test))]
    ::spellcheck::Personal::default_path().map(|p| p.with_file_name("ortografia"))
}
/// Check while typing, autocorrection and its rules; all on unless they were turned off.
/// In tests of other parts autocorrection is absent, so what is typed stays as it is.
fn read_settings() -> (bool, bool, ::spellcheck::autocorrect::Options) {
    let t = settings().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut rules = ::spellcheck::autocorrect::Options::default();
    rules.read(&t);
    (!t.lines().any(|l| l.trim() == "revisar=no"), (!cfg!(test) || settings().is_some()) && !t.lines().any(|l| l.trim() == "autocorreccion=no"), rules)
}

/// What is checked besides the usual: nothing unless it was asked for.
fn read_extra() -> ::spellcheck::Extra {
    let t = settings().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let on = |k: &str| t.lines().any(|l| l.trim().strip_prefix(k).is_some_and(|v| v == "=si"));
    ::spellcheck::Extra { capitals: on("mayusculas"), numbers: on("con_numeros") }
}

/// `es_ES` → «Español (España)».
pub(super) fn lang_name(c: &str) -> String {
    let n = ::spellcheck::normalize(c);
    let mut p = n.split('_');
    let language = match p.next().unwrap_or("") {
        "es" => "Español",
        "ca" => "Catalán",
        "en" => "Inglés",
        "fr" => "Francés",
        "de" => "Alemán",
        "it" => "Italiano",
        "pt" => "Portugués",
        "gl" => "Gallego",
        "eu" => "Euskera",
        "nl" => "Neerlandés",
        "pl" => "Polaco",
        "ast" => "Asturiano",
        "an" => "Aragonés",
        other => {
            let l = match other {
                "cs" => "Checo",
                "da" => "Danés",
                "el" => "Griego",
                "hr" => "Croata",
                "hu" => "Húngaro",
                "nb" | "no" => "Noruego (bokmål)",
                "nn" => "Noruego (nynorsk)",
                "oc" => "Occitano",
                "ro" => "Rumano",
                "ru" => "Ruso",
                "sk" => "Eslovaco",
                "sl" => "Esloveno",
                "sv" => "Sueco",
                "uk" => "Ucraniano",
                "tr" => "Turco",
                "fi" => "Finés",
                "ar" => "Árabe",
                "he" | "iw" => "Hebreo",
                _ => return n,
            };
            return crate::lang::tr(l).into();
        }
    };
    let country = match p.next() {
        Some("ES") => "España",
        Some("US") => "Estados Unidos",
        Some("GB") => "Reino Unido",
        Some("MX") => "México",
        Some("AR") => "Argentina",
        Some("FR") => "Francia",
        Some("DE") => "Alemania",
        Some("IT") => "Italia",
        Some("PT") => "Portugal",
        Some("BR") => "Brasil",
        Some("CO") => "Colombia",
        Some("AT") => "Austria",
        Some("CH") => "Suiza",
        Some("AU") => "Australia",
        Some("CA") => "Canadá",
        // Written alike wherever it is spoken.
        None | Some("NL" | "PL") => return crate::lang::tr(language).into(),
        Some(o) => return format!("{} ({o})", crate::lang::tr(language)),
    };
    format!("{} ({})", crate::lang::tr(language), crate::lang::tr(country))
}

impl App {
    fn rev(&self) -> std::sync::MutexGuard<'_, SpellService> {
        // A panic while the checker is taken must not leave it unusable.
        self.spell.rev.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn reread_spell_settings(&mut self) {
        let (_, auto, rules) = read_settings();
        self.spell.autocorrect = auto;
        self.spell.auto.rules = rules;
        self.spell.auto.forget_tables();
    }
    pub(super) fn save_spell_settings(&self) {
        self.program.ask(windows::Ask::Settings(self.window));
        if let Some(p) = settings() {
            let on = |b: bool| if b { "si" } else { "no" };
            let (active, extra) = { let r = self.rev(); (r.active, r.extra) };
            let mut t = format!("revisar={}\nmayusculas={}\ncon_numeros={}\nautocorreccion={}\n{}", on(active), on(extra.capitals), on(extra.numbers), on(self.spell.autocorrect), self.spell.auto.rules.write());
            // The lines that this version does not know are of a later one, and stay for it.
            let Ok(old) = crate::settings::kept_text(&p, 64 << 10) else { return };
            let key = |l: &str| l.split('=').next().unwrap_or("").trim().to_string();
            let own: Vec<String> = t.lines().map(key).collect();
            old.lines().filter(|l| !l.trim().is_empty() && !own.contains(&key(l))).for_each(|l| t.extend([l, "\n"]));
            let _ = crate::settings::write_atomic(&p, t.as_bytes());
        }
    }
    fn word_view(&mut self) -> Option<&mut WordView> {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.slides.is_none() => Some(v),
            _ => None,
        }
    }
    /// The tab can be spell checked: a text document, a workbook or a presentation.
    fn spell_checkable(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.slides.is_none()) || matches!(self.view(), Some(View::Sheet(_) | View::Slides(_)))
    }
    /// Before drawing: the document in view uses the application's checker.
    pub(super) fn hook_spelling(&mut self) {
        self.spell.seen.clear();
        let r = self.spell.rev.clone();
        match self.tabs.get_mut(self.current).map(|p| (&mut p.view, &p.guess)) {
            Some((View::Word(v), guess)) if v.slides.is_none() => {
                v.misspellings.suppose(guess);
                v.misspellings.repeats = true;
                v.misspellings.rev.get_or_insert(r);
            }
            Some((View::Sheet(v), guess)) => {
                v.spell.suppose(guess);
                v.spell.rev.get_or_insert(r);
            }
            Some((View::Slides(v), guess)) => {
                v.misspellings.suppose(guess);
                v.misspellings.rev.get_or_insert(r);
            }
            _ => {}
        }
    }
    /// Something finished in another thread: dictionaries or suggestions.
    pub(super) fn spelling_ready(&mut self) {
        if dictionaries::take_changes() {
            self.dictionaries_changed();
        }
        self.rev().collect();
        // The panel was waiting for a dictionary (and so has no word yet).
        if self.spell.panel.as_ref().is_some_and(|p| p.message == Some(LOADING_MSG)) {
            self.find_in_panel();
            return;
        }
        let Some(p) = &self.spell.word else { return };
        if p.sugg.is_some() {
            return;
        }
        let s = self.rev().cached_suggestions(&p.lang, &p.word);
        if let Some(p) = &mut self.spell.word {
            p.sugg = s;
        }
        if self.spell.word.as_ref().is_some_and(|p| p.sugg.is_some()) {
            if let (Some((x, y)), Some(m)) = (self.spell.in_menu, &self.menu) {
                if (m.x, m.y) == (x, y) {
                    self.open_menu(x, y, self.word_options());
                }
            }
        }
    }
    /// Suggestions right away if they come quickly; otherwise they arrive later through `spelling_ready`.
    fn suggest(&mut self) {
        let Some(p) = &mut self.spell.word else { return };
        if p.place.repeated() {
            p.sugg = Some(vec![]);
            return;
        }
        let (lang, w) = (p.lang.clone(), p.word.clone());
        let already = self.rev().cached_suggestions(&lang, &w);
        let s = already.or_else(|| {
            let rx = self.rev().request_suggestions(&lang, &w, MAX_SUGG)?;
            rx.recv_timeout(WAIT).ok()
        });
        if let Some(p) = &mut self.spell.word {
            p.sugg = s;
        }
    }
    /// Right click on an underlined word: its menu. Returns whether it was one.
    pub(super) fn word_menu(&mut self, x: f32, y: f32) -> bool {
        let id = self.tabs.get(self.current).map_or(0, |p| p.id);
        let found = match self.view() {
            Some(View::Word(_)) => self.word_doc_word_at(x, y),
            Some(View::Sheet(v)) if v.is_writing() => self.shape_word_at(self.sheet_x(x, y), y),
            Some(View::Sheet(_) | View::Slides(_)) => self.other_word_at(self.sheet_x(x, y), y),
            _ => None,
        };
        let Some((place, word, lang)) = found else { return false };
        self.spell.word = Some(Word { tab: id, place, word, lang, sugg: None });
        self.suggest();
        self.spell.in_menu = Some((x, y));
        self.open_menu(x, y, self.word_options());
        true
    }
    fn word_doc_word_at(&mut self, x: f32, y: f32) -> Option<(Place, String, String)> {
        let v = self.word_view()?;
        v.misspelling_at(x, y)?;
        v.press(x, y, false, 1);
        // May re-lay out the pages: the word is looked up again.
        let _ = self.prepare_word();
        let (page_idx, misspelling) = self.word_view().and_then(|v| v.misspelling_at(x, y))?;
        let (w, i) = (misspelling.word.clone(), misspelling.lang.clone());
        Some((Place::Word { page_idx, misspelling }, w, i))
    }
    fn word_options(&self) -> Vec<bar::Choice> {
        let Some(p) = &self.spell.word else { return vec![] };
        if p.place.repeated() {
            let v = [op("Quitar la repetida", "", Action::Spell(Oo::RemoveRepeated)), op("Ignorar todo", "", Action::Spell(Oo::IgnoreAll)), rule(), op("Ortografía…", "F7", Action::Spell(Oo::Check))];
            return v.into_iter().chain(self.misspelled_link()).collect();
        }
        let mut v = match &p.sugg {
            None => vec![op("Buscando sugerencias…", "", Action::Spell(Oo::Nothing))],
            Some(s) if s.is_empty() => vec![op("(Sin sugerencias)", "", Action::Spell(Oo::Nothing))],
            Some(s) => s.iter().enumerate().map(|(i, s)| op(s.clone(), "", Action::Spell(Oo::Change(i as u8)))).collect(),
        };
        if p.sugg.as_ref().is_some_and(|s| !s.is_empty()) {
            v.extend([rule(), op("Corregir siempre ▸", "", Action::Spell(Oo::AlwaysMenu))]);
        }
        v.extend([rule(), op("Ignorar todo", "", Action::Spell(Oo::IgnoreAll)), op("Añadir al diccionario", "", Action::Spell(Oo::Add)), rule(), op("Ortografía…", "F7", Action::Spell(Oo::Check))]);
        v.extend(self.misspelled_link());
        v
    }
    /// The chosen word, if it still belongs to the tab in view.
    fn word_here(&self) -> Option<&Word> {
        let id = self.tabs.get(self.current)?.id;
        self.spell.word.as_ref().filter(|p| p.tab == id)
    }
    fn tools_options(&self) -> Vec<bar::Choice> {
        let (active, auto) = (self.rev().active, self.spell.autocorrect);
        let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
        let mut v = vec![];
        // Spell checking in texts, workbooks and presentations; mail merge in texts;
        // preferences are for everything.
        if self.spell_checkable() {
            v = vec![
                op(mark(false, "Ortografía…"), "F7", Action::Spell(Oo::Check)),
                op(mark(active, "Revisar al escribir"), "", Action::Spell(Oo::Activate)),
                op(mark(false, "Idioma del documento…"), "", Action::Spell(Oo::LangMenu)),
                op(mark(false, "Idiomas y diccionarios…"), "", Action::Spell(Oo::Dictionaries)),
                op(mark(false, "Palabras añadidas…"), "", Action::Spell(Oo::OwnWords)),
                rule(),
                op(mark(auto, "Autocorrección al escribir"), "", Action::Spell(Oo::Autocorrect)),
                op(mark(false, "Opciones de autocorrección…"), "", Action::Spell(Oo::AutocorrectOptions)),
            ];
        }
        v.extend(self.mail_merge_options(&mark));
        v.extend(self.calc_tools_entries(&mark));
        v.extend(self.tools_menu(&mark));
        if !v.is_empty() {
            v.push(rule());
        }
        v.extend(self.order_options(&mark));
        v.push(rule());
        v.extend(self.common_options());
        v
    }
    /// Spell checker switches, for the Preferences dialog.
    pub(super) fn spelling_active(&self) -> (bool, bool) {
        (self.rev().active, self.spell.autocorrect)
    }
    pub(super) fn spelling_extra(&self) -> ::spellcheck::Extra {
        self.rev().extra
    }
    pub(super) fn set_spelling(&mut self, check: bool, extra: ::spellcheck::Extra, auto: bool) {
        {
            let mut r = self.rev();
            if (r.active, r.extra) != (check, extra) {
                (r.active, r.extra) = (check, extra);
                r.version += 1;
            }
        }
        self.spell.autocorrect = auto;
        self.save_spell_settings();
    }
    /// The language of what does not say one in the tab in view.
    pub(super) fn usual_lang(&self) -> Arc<str> {
        self.tabs.get(self.current).and_then(|p| p.guess.clone()).unwrap_or_else(crate::word_view::spelling::default_lang)
    }
    /// Language chosen for the whole document, if any.
    fn chosen_lang(&mut self) -> Option<Option<String>> {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.slides.is_none() => Some(v.misspellings.lang.clone()),
            Some(View::Sheet(v)) => Some(v.spell.lang.clone()),
            Some(View::Slides(v)) => Some(v.misspellings.lang.clone()),
            _ => None,
        }
    }
    fn choose_lang(&mut self, selected: Option<String>) {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.slides.is_none() => {
                v.misspellings.lang = selected;
                v.misspellings.forget();
            }
            Some(View::Sheet(v)) => {
                v.spell.lang = selected;
                v.spell.forget();
            }
            Some(View::Slides(v)) => {
                v.misspellings.lang = selected;
                v.misspellings.forget();
            }
            _ => {}
        }
        self.spell.fields.forget();
    }
    pub(super) fn spell_cmd(&mut self, o: Oo) -> Option<WindowCommand> {
        match o {
            Oo::Nothing => {}
            Oo::Tools => {
                let c = self.areas.iter().find(|z| z.1 == Action::Spell(Oo::Tools)).map(|z| z.0).unwrap_or([self.menu_pos.0, self.menu_pos.1, 0., 0.]);
                self.menu_pos = (c[0], c[1] + c[3] + 1.);
                self.open_menu(self.menu_pos.0, self.menu_pos.1, self.tools_options());
            }
            Oo::Activate | Oo::Autocorrect => {
                if o == Oo::Activate {
                    let mut r = self.rev();
                    r.active = !r.active;
                    r.version += 1;
                } else {
                    self.spell.autocorrect = !self.spell.autocorrect;
                    self.spell.auto.suggested = None;
                }
                self.save_spell_settings();
            }
            Oo::AutocorrectOptions => self.open_autocorrect_options(),
            Oo::Dictionaries => self.open_dictionaries(),
            Oo::OwnWords => self.open_own_words(),
            Oo::LangMenu => {
                self.spell.langs = ::spellcheck::available();
                let current = self.chosen_lang().unwrap_or_default();
                let mark = |on: bool, s: String| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(&s));
                let first = if matches!(self.view(), Some(View::Word(_))) { "El de cada texto".to_string() } else { trf!("El predeterminado ({})", lang_name(&self.usual_lang())) };
                let mut v = vec![op(mark(current.is_none(), first), "", Action::Spell(Oo::Lang(0)))];
                if !self.spell.langs.is_empty() {
                    v.push(rule());
                }
                for (i, c) in self.spell.langs.iter().enumerate().take(200) {
                    let on = current.as_deref().is_some_and(|a| ::spellcheck::normalize(a) == *c);
                    v.push(op(mark(on, lang_name(c)), "", Action::Spell(Oo::Lang(i as u8 + 1))));
                }
                if self.spell.langs.is_empty() {
                    v.push(op("No hay diccionarios instalados", "", Action::Spell(Oo::Nothing)));
                }
                self.open_menu(self.menu_pos.0, self.menu_pos.1, v);
            }
            Oo::Lang(i) => {
                let selected = (i as usize).checked_sub(1).and_then(|i| self.spell.langs.get(i)).map(|c| c.replace('_', "-"));
                self.choose_lang(selected);
            }
            Oo::Change(i) => {
                let Some(p) = self.word_here() else { return None };
                let Some(fresh) = p.sugg.as_ref().and_then(|s| s.get(i as usize)).cloned() else { return None };
                let (place, w) = (p.place.clone(), p.word.clone());
                self.spell.word = None;
                if let Err(e) = self.change_word(&place, &w, &fresh) {
                    self.notify(e);
                }
                if self.spell.panel.is_some() {
                    if let Some(c) = self.position_after(&place, fresh.len() as isize - w.len() as isize) {
                        self.move_panel(c);
                    }
                }
            }
            Oo::ChangeAll => self.change_all(),
            Oo::AlwaysMenu => {
                let Some(p) = self.word_here() else { return None };
                let v: Vec<_> = p.sugg.iter().flatten().enumerate().map(|(i, s)| op(s.clone(), "", Action::Spell(Oo::Always(i as u8)))).collect();
                let (x, y) = self.spell.in_menu.unwrap_or(self.menu_pos);
                self.open_menu(x, y, v);
            }
            Oo::Always(i) => {
                let Some(p) = self.word_here() else { return None };
                let Some(fresh) = p.sugg.as_ref().and_then(|s| s.get(i as usize)).cloned() else { return None };
                let (w, lang) = (p.word.clone(), p.lang.clone());
                // As a sentence begins: it is the same word in lower case.
                let small = lowercase(&w).zip(lowercase(&fresh)).filter(|x| self.rev().inspect(&lang, &x.1) == crate::word_view::spelling::Verdict::Bien);
                let (from, to) = small.unwrap_or_else(|| (w.clone(), fresh.clone()));
                self.spell_cmd(Oo::Change(i));
                match self.always_correct(&lang, &from, &to) {
                    Err(e) => self.notify(e),
                    Ok(()) if !self.spell.autocorrect || !self.spell.auto.rules.replace => self.notify("Guardado, pero ahora no se corrige al escribir: está desactivado en las opciones de autocorrección"),
                    Ok(()) => self.notify(trf!("Desde ahora, «{}» se corrige a «{}» al escribir", from, to)),
                }
            }
            Oo::RemoveRepeated => {
                let Some(p) = self.word_here() else { return None };
                let place = p.place.clone();
                self.spell.word = None;
                let Place::Word { page_idx, misspelling } = &place else { return None };
                let r = self.prepare_word();
                let f = &mut self.fonts;
                let r = r.and_then(|_| match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    Some(View::Word(v)) => v.remove_repeated(f, *page_idx, misspelling),
                    _ => Ok(()),
                });
                if let Err(e) = r {
                    self.notify(e);
                }
                if self.spell.panel.is_some() {
                    if let Some(c) = self.position_after(&place, 0) {
                        self.move_panel(c);
                    }
                }
            }
            Oo::IgnoreAll | Oo::Add | Oo::Ignore => {
                let Some(p) = self.word_here() else { return None };
                let (w, place) = (if p.place.repeated() { twice(&p.word) } else { p.word.clone() }, p.place.clone());
                match o {
                    Oo::IgnoreAll => self.rev().ignore(&w),
                    Oo::Add => {
                        let r = self.rev().add(&w);
                        if let Err(x) = r {
                            self.notify(x);
                        }
                    }
                    _ => {}
                }
                self.spell.word = None;
                if self.spell.panel.is_some() {
                    // Ignore once moves on past the word; the rest removes it everywhere.
                    let c = match &place {
                        Place::Word { page_idx, misspelling } if o == Oo::Ignore => Some((*page_idx, misspelling.b.0, misspelling.b.1)),
                        _ if o == Oo::Ignore => self.position_after(&place, 0),
                        _ => Some(key(&place)),
                    };
                    if let Some(c) = c {
                        self.move_panel(c);
                    }
                }
            }
            Oo::Check => self.open_panel(),
            Oo::Choose(i) => {
                if let Some(p) = &mut self.spell.panel {
                    p.selected = i as usize;
                }
            }
            Oo::Close => {
                self.spell.panel = None;
                self.spell.word = None;
            }
        }
        None
    }
    /// Changes a misspelled word, as an edit that can be undone.
    fn change_word(&mut self, place: &Place, w: &str, fresh: &str) -> Result<(), String> {
        match place {
            Place::Word { page_idx, misspelling } => {
                self.prepare_word()?;
                let f = &mut self.fonts;
                match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
                    Some(View::Word(v)) => v.change_misspelling(f, *page_idx, misspelling, fresh),
                    _ => Ok(()),
                }
            }
            _ => self.change_other(place, w, fresh),
        }
    }
    /// The word of the panel, with what is chosen there, wherever it is in the text.
    fn change_all(&mut self) {
        let k = self.spell.panel.as_ref().map_or(0, |p| p.selected);
        let Some(p) = self.word_here() else { return };
        let Some(fresh) = p.sugg.as_ref().and_then(|s| s.get(k)).cloned() else { return };
        let place = p.place.clone();
        let Place::Word { page_idx, misspelling } = &place else { return };
        self.spell.word = None;
        let r = self.prepare_word();
        let f = &mut self.fonts;
        let r = r.and_then(|_| match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => v.change_everywhere(f, *page_idx, misspelling, &fresh),
            _ => Ok(0),
        });
        match r {
            Ok(1) => self.notify("1 palabra cambiada"),
            Ok(n) => self.notify(trf!("{} palabras cambiadas", n)),
            Err(e) => self.notify(e),
        }
        if let Some(c) = self.position_after(&place, 0) {
            self.move_panel(c);
        }
    }
    /// Where the panel goes on from, after a word (and `d` more bytes if it changed).
    fn position_after(&mut self, place: &Place, d: isize) -> Option<(usize, usize, usize)> {
        match place {
            Place::Word { .. } => self.word_view().and_then(|v| v.cursor_spot()),
            _ => {
                let (a, b, c) = key(place);
                let end = match place {
                    Place::Cell { a, b, .. } | Place::Notes { a, b, .. } => c + (b - a),
                    Place::Shape(x) => c + (x.b.i - x.a.i),
                    Place::Slide { misspelling, .. } if misspelling.a.0 == misspelling.b.0 => c + (misspelling.b.1 - misspelling.a.1),
                    _ => c + 1,
                };
                Some((a, b, (end as isize + d).max(0) as usize))
            }
        }
    }

    // ---------- F7 panel ----------

    fn open_panel(&mut self) {
        if !self.spell_checkable() {
            return;
        }
        if self.is_editing() && !self.confirm_cell(0, 0) {
            return;
        }
        let _ = self.prepare_word();
        self.hook_spelling();
        // Asking for the check turns it on.
        {
            let mut r = self.rev();
            if !r.active {
                r.active = true;
                r.version += 1;
            }
        }
        let start = match self.view() {
            Some(View::Word(_)) => self.word_view().and_then(|v| v.cursor_spot()).unwrap_or_default(),
            _ => self.other_start(),
        };
        self.spell.panel = Some(Panel { from: start, start, roundtrip: start == (0, 0, 0), selected: 0, message: None, unchecked: None });
        self.find_in_panel();
    }
    fn move_panel(&mut self, from: (usize, usize, usize)) {
        if let Some(p) = &mut self.spell.panel {
            p.from = from;
            p.selected = 0;
        }
        self.find_in_panel();
    }
    /// Next misspelled word from a point up to another (or the end). `Err` while a
    /// dictionary is loading.
    fn next_for_panel(&mut self, from: (usize, usize, usize), until: Option<(usize, usize, usize)>) -> Result<Option<(Place, String, String)>, ()> {
        match self.view() {
            Some(View::Word(_)) => {
                let Some(v) = self.word_view() else { return Ok(None) };
                Ok(v.next_misspelling(from, until)?.map(|(page_idx, e)| {
                    let (w, i) = (e.word.clone(), e.lang.clone());
                    (Place::Word { page_idx, misspelling: e }, w, i)
                }))
            }
            _ => self.next_other(from, until),
        }
    }
    /// The language of the document (that of most of it, or of the text at the cursor) if there
    /// is no dictionary for it: without one, nothing it says is right.
    fn without_dictionary(&mut self) -> Option<String> {
        let mut langs: Vec<String> = self.chosen_lang().flatten().into_iter().collect();
        if langs.is_empty() {
            if let Some(v) = self.word_view() {
                let at = v.cursor_pos().and_then(|p| v.editor()?.language_at(p));
                langs.extend(v.document().and_then(document::lang::main_language));
                langs.extend(at.map(|l| l.to_string()));
            }
        }
        if langs.is_empty() {
            langs.push(self.usual_lang().to_string());
        }
        let r = self.rev();
        langs.into_iter().find(|l| r.lacks(l))
    }
    /// Looks for the next unknown word and selects it in the document.
    fn find_in_panel(&mut self) {
        let id = self.tabs.get(self.current).map_or(0, |p| p.id);
        let Some(p) = &self.spell.panel else { return };
        let (from, start, roundtrip) = (p.from, p.start, p.roundtrip);
        if !self.spell_checkable() {
            self.spell.panel = None;
            return;
        }
        // First up to the end; then from the beginning up to where it started.
        let cap = |roundtrip: bool| (roundtrip && start != (0, 0, 0)).then_some(start);
        let mut r = self.next_for_panel(from, cap(roundtrip));
        let mut wrapped = false;
        if matches!(r, Ok(None)) && !roundtrip && start != (0, 0, 0) {
            wrapped = true;
            r = self.next_for_panel((0, 0, 0), cap(true));
        }
        let (word, message) = match r {
            Ok(Some((place, w, lang))) => {
                let place = self.select_word(place);
                (Some(Word { tab: id, place, word: w, lang, sugg: None }), None)
            }
            Ok(None) => (None, Some(FINISHED)),
            Err(()) => (None, Some(LOADING_MSG)),
        };
        let unchecked = if message == Some(FINISHED) { self.without_dictionary() } else { None };
        let message = if unchecked.is_some() { Some(UNCHECKED) } else { message };
        if let Some(p) = &mut self.spell.panel {
            p.message = message;
            p.unchecked = unchecked;
            p.roundtrip |= wrapped;
            if wrapped {
                p.from = (0, 0, 0);
            }
        }
        self.spell.word = word;
        self.spell.in_menu = None;
        self.suggest();
    }
    /// Shows the word in the document, chosen; returns it with what was learnt on the way.
    fn select_word(&mut self, place: Place) -> Place {
        if let Place::Word { page_idx, misspelling } = &place {
            if let Some(v) = self.word_view() {
                v.select_misspelling(*page_idx, misspelling);
            }
            return place;
        }
        self.select_other(place)
    }
    /// The word of the panel is still what is chosen in the document.
    fn word_selected(&mut self) -> bool {
        let Some(p) = &self.spell.word else { return false };
        let place = p.place.clone();
        match (&place, self.tabs.get(self.current).map(|p| &p.view)) {
            (Place::Word { page_idx, misspelling }, Some(View::Word(v))) => v.misspelling_selected(*page_idx, misspelling),
            _ => self.other_selected(&place),
        }
    }
    /// After typing a space or a punctuation mark: autocorrection (see `autocorrect`).
    pub(super) fn autocorrect(&mut self, written: &str) {
        self.autocorrect_word(written, false);
        self.just_typed();
        self.word_completion(written);
    }
    pub(super) fn spell_panel_closed(&self) -> bool {
        self.spell.panel.is_none()
    }
    /// Keys while the panel is open. Returns whether they were its own.
    pub(super) fn spell_key(&mut self, k: Key) -> bool {
        if self.spell.panel.is_none() {
            return false;
        }
        // If focus went back to the document (another cursor), the keys are its own; Esc still closes.
        let in_panel = self.word_selected();
        if k == Key::F7 && !in_panel {
            // Starts again from wherever the cursor is now.
            self.open_panel();
            return true;
        }
        if !in_panel && k != Key::Esc {
            return false;
        }
        let Some(p) = &mut self.spell.panel else { return false };
        let n = self.spell.word.as_ref().and_then(|p| p.sugg.as_ref()).map_or(0, Vec::len);
        match k {
            Key::Esc => self.spell.panel = None,
            Key::Down if n > 0 => p.selected = (p.selected + 1) % n,
            Key::Up if n > 0 => p.selected = (p.selected + n - 1) % n,
            Key::Enter => {
                let i = p.selected as u8;
                if self.spell.word.as_ref().is_some_and(|w| w.place.repeated()) {
                    self.spell_cmd(Oo::RemoveRepeated);
                } else if n > 0 {
                    self.spell_cmd(Oo::Change(i));
                } else {
                    self.spell_cmd(Oo::Ignore);
                }
            }
            Key::F7 => {
                self.spell_cmd(Oo::Ignore);
            }
            _ => return false,
        }
        true
    }
    /// About where the word the panel asks for is, with some room around it.
    fn word_box(&mut self, word: &str) -> Rect {
        if let Some(View::Slides(v)) = self.view() {
            if let Some([x, y, w, h]) = v.chosen_text_box() {
                return [x - 6., y - 4., w + 12., h + 8.];
            }
        }
        let (x, y) = self.keyboard_point();
        if matches!(self.view(), Some(View::Sheet(_))) {
            return [x - 60., y - 14., 120., 28.];
        }
        // The cursor is at its end.
        let w = self.raw_width(word, SIZE * 1.4, false);
        [x - w - 6., y - 18., w + 12., 36.]
    }
    pub(super) fn paint_spell(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if !self.spell_checkable() {
            return;
        }
        let Some(p) = &self.spell.panel else { return };
        let (selected, message, unchecked) = (p.selected, p.message, p.unchecked.clone());
        let repeated = self.spell.word.as_ref().is_some_and(|p| p.place.repeated());
        let word = self.spell.word.as_ref().map(|p| (p.word.clone(), p.lang.clone(), p.sugg.clone()));
        let text = matches!(self.view(), Some(View::Word(_)));
        let c = self.content;
        // Under the find box.
        let find = if self.query.is_none() { 0. } else if self.replacement.is_some() { 80. } else { 46. };
        let n = word.as_ref().and_then(|p| p.2.as_ref()).map_or(1, |s| s.len().max(1));
        let change_all = text && word.as_ref().and_then(|p| p.2.as_ref()).is_some_and(|s| !s.is_empty());
        let height = if repeated { 152. } else if word.is_some() { 176. + n as f32 * 24. + if change_all { 34. } else { 0. } } else { 96. };
        let (right, top) = ((c[0] + c[2] - WIDTH - 12.).max(c[0] + 2.), c[1] + 10. + find);
        let (left, low) = (c[0] + 12., c[1] + c[3] - height - 10.);
        // In the corner that leaves the word in sight.
        let seen = word.as_ref().map(|w| self.word_box(&w.0));
        let free = |(x, y): (f32, f32)| x >= c[0] && y >= top && seen.is_none_or(|s| s[0] >= x + WIDTH || s[0] + s[2] <= x || s[1] >= y + height || s[1] + s[3] <= y);
        let (x, y) = [(right, top), (right, low), (left, top), (left, low)].into_iter().find(|p| free(*p)).unwrap_or((right, top));
        // What lands on the panel does not reach the document.
        self.areas.push(([x, y, WIDTH, height], Action::Spell(Oo::Nothing)));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: WIDTH, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: WIDTH, h: height, color: t.bar });
        o.extend(render::frame(x, y, WIDTH, height, 1., t.line));
        let title = match word.as_ref().map(|w| &w.1).or(unchecked.as_ref()) {
            Some(i) => trf!("Ortografía: {}", lang_name(i)),
            None => "Ortografía".into(),
        };
        self.clipped(o, &title, x + 12., y + 18., WIDTH - 50., SIZE, t.text);
        let q = [x + WIDTH - 28., y + 6., 22., 22.];
        if inside(q, self.mouse.0, self.mouse.1) {
            o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
        }
        Self::cross(o, q[0] + 11., q[1] + 11., 4., t.muted);
        self.areas.push((q, Action::Spell(Oo::Close)));
        let Some((w, _, sugg)) = word else {
            self.label(o, message.unwrap_or(FINISHED), x + 12., y + 50., SIZE, t.muted, false);
            if unchecked.is_some() {
                self.framed_button(o, "Idiomas y diccionarios…", x + 12., y + 62., 28., Action::Spell(Oo::Dictionaries), t);
            }
            self.framed_button(o, "Cerrar", x + WIDTH - 80., y + 62., 28., Action::Spell(Oo::Close), t);
            return;
        };
        if repeated {
            self.label(o, "Palabra repetida:", x + 12., y + 44., 13., t.muted, false);
            self.clipped(o, &format!("«{}»", twice(&w)), x + 12., y + 64., WIDTH - 24., SIZE + 1., self.wrong_color());
            let bx = x + 8. + self.framed_button(o, "Quitar la repetida", x + 8., y + 82., 28., Action::Spell(Oo::RemoveRepeated), t) + 6.;
            self.framed_button(o, "Ignorar", bx, y + 82., 28., Action::Spell(Oo::Ignore), t);
            self.framed_button(o, "Ignorar todo", x + 8., y + 116., 28., Action::Spell(Oo::IgnoreAll), t);
            let w = self.width("Cerrar", SIZE, false) + 20.;
            self.framed_button(o, "Cerrar", x + WIDTH - w - 8., y + 116., 28., Action::Spell(Oo::Close), t);
            return;
        }
        self.label(o, "No está en el diccionario:", x + 12., y + 44., 13., t.muted, false);
        self.clipped(o, &format!("«{w}»"), x + 12., y + 64., WIDTH - 24., SIZE + 1., self.wrong_color());
        self.label(o, "Sugerencias:", x + 12., y + 88., 13., t.muted, false);
        let mut yy = y + 98.;
        match &sugg {
            None => {
                self.label(o, "Buscando…", x + 18., yy + 12., SIZE, t.muted, false);
                yy += 24.;
            }
            Some(s) if s.is_empty() => {
                self.label(o, "(Sin sugerencias)", x + 18., yy + 12., SIZE, t.muted, false);
                yy += 24.;
            }
            Some(s) => {
                for (i, s) in s.iter().enumerate() {
                    let f = [x + 8., yy, WIDTH - 16., 24.];
                    if i == selected {
                        o.push(Command::Rect { x: f[0], y: f[1], w: f[2], h: f[3], color: t.active_header });
                    } else if inside(f, self.mouse.0, self.mouse.1) {
                        o.push(Command::Rect { x: f[0], y: f[1], w: f[2], h: f[3], color: t.over });
                    }
                    self.raw_clipped(o, s, x + 18., yy + 12., WIDTH - 36., SIZE, t.text);
                    self.areas.push((f, Action::Spell(Oo::Choose(i as u8))));
                    yy += 24.;
                }
            }
        }
        let mut yb = yy + 6.;
        let any = sugg.as_ref().is_some_and(|s| !s.is_empty());
        let mut bx = x + 8.;
        if any {
            bx += self.framed_button(o, "Cambiar", bx, yb, 28., Action::Spell(Oo::Change(selected as u8)), t) + 6.;
        }
        bx += self.framed_button(o, "Ignorar", bx, yb, 28., Action::Spell(Oo::Ignore), t) + 6.;
        if change_all {
            self.framed_button(o, "Cambiar todo", bx, yb, 28., Action::Spell(Oo::ChangeAll), t);
            yb += 34.;
            bx = x + 8.;
        }
        self.framed_button(o, "Ignorar todo", bx, yb, 28., Action::Spell(Oo::IgnoreAll), t);
        self.framed_button(o, "Añadir al diccionario", x + 8., yb + 34., 28., Action::Spell(Oo::Add), t);
        let w = self.width("Cerrar", SIZE, false) + 20.;
        self.framed_button(o, "Cerrar", x + WIDTH - w - 8., yb + 34., 28., Action::Spell(Oo::Close), t);
    }
    /// For screenshots: dictionaries or suggestions are on their way.
    pub fn checking(&self) -> bool {
        self.rev().loading()
    }
    /// For measuring: how long each dictionary took.
    pub fn spelling_report(&self) -> Option<String> {
        use crate::word_view::spelling::SPENT;
        use std::sync::atomic::Ordering::Relaxed;
        let r = self.rev();
        let mut v: Vec<String> = r.loads.iter().map(|(c, t)| format!("{c} loaded in {t:.1?}")).collect();
        let (ns, n) = (SPENT[0].load(Relaxed), SPENT[1].load(Relaxed));
        if n > 0 {
            v.push(format!("{n} pages shown, {:.1?} looking at them in all", Duration::from_nanos(ns)));
        }
        (!v.is_empty()).then(|| v.join(", "))
    }
}

/// `Hola` → `hola`, if only its first letter is a capital.
fn lowercase(w: &str) -> Option<String> {
    let mut c = w.chars();
    (c.next()?.is_uppercase() && c.all(|x| !x.is_uppercase())).then(|| w.to_lowercase())
}

/// Order of a place in the document, for the F7 panel: page, text and byte in Writer;
/// sheet, cell and byte in Calc; slide, text (or the notes, after it) and byte in Impress.
fn key(d: &Place) -> (usize, usize, usize) {
    match d {
        Place::Word { page_idx, misspelling } | Place::Slide { i: page_idx, misspelling, .. } => (*page_idx, misspelling.a.0, misspelling.a.1),
        Place::Cell { sheet, f, c, a, .. } => (*sheet, (*f as usize) << 16 | *c as usize, *a),
        Place::Notes { i, a, .. } => (*i, NOTES, *a),
        Place::TextField { a, .. } => (0, 0, *a),
        Place::Shape(x) => (x.sheet, SHAPES | x.object << 16 | x.member, x.a.p << 32 | x.a.i),
    }
}
/// The notes come after every text of their slide.
const NOTES: usize = 1 << 40;
/// The shapes come after every cell of their sheet.
const SHAPES: usize = 1 << 50;

const LOADING_MSG: &str = "Cargando el diccionario…";
const FINISHED: &str = "No quedan palabras por revisar.";
const UNCHECKED: &str = "No hay un diccionario de este idioma.";

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn bench() -> Bench {
        let mut b = Bench::new();
        b.app.spell.rev.lock().unwrap().with_dictionary("es-ES", crate::word_view::spelling::tests::dictionary());
        b.app.make(Action::NewDocument);
        b
    }
    fn vw(b: &mut Bench) -> &mut WordView {
        match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => v,
            _ => panic!("no es un documento"),
        }
    }
    fn typed(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    /// Right click and, if the suggestions did not arrive in time (busy machine), wait for them.
    fn right_click(b: &mut Bench, x: f32, y: f32) {
        b.app.right_click(x, y);
        wait_sugg(b);
    }
    fn wait_sugg(b: &mut Bench) {
        while b.app.spell.word.as_ref().is_some_and(|p| p.sugg.is_none()) {
            b.wait_event();
        }
    }
    fn text(b: &mut Bench) -> String {
        b.app.make(Action::All);
        let s = vw(b).copy();
        vw(b).to_start();
        s
    }

    #[test]
    fn word_menu_replaces_and_undoes() {
        let mut b = bench();
        typed(&mut b, "hola camion mundo casaa");
        // The last one is still being typed, but it already counts as unknown.
        assert_eq!(vw(&mut b).marked(), ["camion", "casaa"]);
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("sin menú") };
        assert_eq!(v[0].text, "camión");
        assert!(v.iter().any(|o| o.text == "Ignorar todo") && v.iter().any(|o| o.text == "Añadir al diccionario"));
        b.action(Action::Spell(Oo::Change(0)));
        assert_eq!(text(&mut b), "hola camión mundo casaa");
        assert_eq!(vw(&mut b).marked(), ["casaa"]);
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "hola camion mundo casaa");
        // One that is a link can still be followed, copied and removed.
        let link = |b: &Bench| {
            let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("sin menú") };
            v.iter().any(|o| o.order == Some(Action::Writer(super::super::writer::Extra::CopyLink)))
        };
        b.paint();
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        assert!(!link(&b));
        b.app.menu = None;
        b.app.make(Action::All);
        b.app.edit_word(|e, s| e.set_link(s, "https://example.org", ""));
        b.paint();
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        assert!(link(&b));
        b.app.menu = None;
        b.app.make(Action::Undo);
        // Outside a marked word the usual menu appears.
        b.paint();
        let c = b.app.content;
        b.app.right_click(c[0] + 5., c[1] + c[3] - 5.);
        let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("sin menú") };
        assert_eq!(v[0].text, "Cortar");
    }

    fn options(b: &Bench) -> Vec<String> {
        match &b.app.menu {
            Some(bar::Menu { what: bar::List::Options(v), .. }) => v.iter().map(|o| o.text.clone()).collect(),
            _ => vec![],
        }
    }
    #[test]
    fn a_word_written_twice() {
        let mut b = bench();
        typed(&mut b, "la la casa  casa de con casaa casaa ");
        assert_eq!(vw(&mut b).marked(), ["la", "casa", "casaa", "casaa"]);
        let (x, y) = vw(&mut b).misspelling_point(1).unwrap();
        right_click(&mut b, x, y);
        assert_eq!(options(&b)[..2], ["Quitar la repetida", "Ignorar todo"]);
        b.action(Action::Spell(Oo::RemoveRepeated));
        assert_eq!(text(&mut b), "la la casa de con casaa casaa ");
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "la la casa  casa de con casaa casaa ");
        // From the panel: Enter takes it away, and ignoring it is only for twice.
        b.paint();
        b.key(Key::F7, false);
        b.paint();
        assert_eq!(b.app.spell.word.as_ref().map(|w| w.word.as_str()), Some("la"));
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Spell(Oo::RemoveRepeated)));
        b.key(Key::Enter, false);
        assert_eq!(b.app.spell.word.as_ref().map(|w| w.word.as_str()), Some("casa"));
        b.app.spell_cmd(Oo::IgnoreAll);
        assert_eq!(b.app.spell.word.as_ref().map(|w| w.word.as_str()), Some("casaa"));
        assert_eq!(text(&mut b), "la casa  casa de con casaa casaa ");
        assert_eq!(vw(&mut b).marked(), ["casaa", "casaa"]);
        // With the changes tracked, it is struck out.
        let mut b = bench();
        typed(&mut b, "la la casa ");
        b.app.make(Action::Writer(super::super::writer::Extra::Track));
        b.paint();
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        b.action(Action::Spell(Oo::RemoveRepeated));
        b.paint();
        assert_eq!(vw(&mut b).marked(), [""; 0]);
        let e = vw(&mut b).editor().unwrap();
        assert_eq!(e.logical(e.start().p), "la la casa ");
        assert!(e.doc.has_changes);
    }
    #[test]
    fn a_word_changed_in_the_whole_text() {
        let mut b = bench();
        typed(&mut b, "camion Camion hola camion camiones camion de camion ");
        vw(&mut b).to_start();
        b.key(Key::F7, false);
        b.paint();
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Spell(Oo::ChangeAll)));
        // The second one, so there is one before.
        b.app.spell_cmd(Oo::Ignore);
        b.app.spell_cmd(Oo::Ignore);
        wait_sugg(&mut b);
        assert_eq!(b.app.spell.word.as_ref().map(|w| w.word.as_str()), Some("camion"));
        b.app.spell_cmd(Oo::ChangeAll);
        assert_eq!(b.app.spell.word.as_ref().map(|w| w.word.as_str()), Some("camiones"));
        assert_eq!(text(&mut b), "camión Camion hola camión camiones camión de camión ");
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "camion Camion hola camion camiones camion de camion ");
    }
    #[test]
    fn a_word_corrected_always() {
        let mut b = bench();
        typed(&mut b, "Camion ");
        b.app.spell.autocorrect = true;
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        assert!(options(&b).iter().any(|o| o == "Corregir siempre ▸"));
        b.action(Action::Spell(Oo::AlwaysMenu));
        assert_eq!(options(&b)[0], "Camión");
        b.action(Action::Spell(Oo::Always(0)));
        vw(&mut b).at_end();
        typed(&mut b, "camion Camion ");
        assert_eq!(text(&mut b), "Camión camión Camión ");
    }
    #[test]
    fn capitals_and_numbers_if_they_are_asked_for() {
        let mut b = bench();
        typed(&mut b, "CAMION h0la 25 CAMI0N hola ");
        assert_eq!(vw(&mut b).marked(), [""; 0]);
        for (capitals, numbers, marked) in [(true, false, &["CAMION"][..]), (false, true, &["h0la"]), (true, true, &["CAMION", "h0la", "CAMI0N"]), (false, false, &[])] {
            b.app.set_spelling(true, ::spellcheck::Extra { capitals, numbers }, false);
            assert_eq!(vw(&mut b).marked(), marked);
        }
    }

    #[test]
    fn late_suggestions() {
        let mut b = bench();
        typed(&mut b, "hola camion ");
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        // As if they had not arrived in time: the menu says so and is rebuilt when they arrive.
        b.app.spell.word.as_mut().unwrap().sugg = None;
        let (mx, my) = b.app.spell.in_menu.unwrap();
        b.app.open_menu(mx, my, b.app.word_options());
        let first_line = |b: &Bench| match &b.app.menu {
            Some(bar::Menu { what: bar::List::Options(v), .. }) => v[0].text.clone(),
            _ => String::new(),
        };
        assert_eq!(first_line(&b), "Buscando sugerencias…");
        // They are already in the checker's memory: they arrive with the notification.
        b.app.spelling_ready();
        assert_eq!(first_line(&b), "camión");
        // If the menu was already closed, it does not open again.
        b.app.menu = None;
        b.app.spell.word.as_mut().unwrap().sugg = None;
        b.app.spelling_ready();
        assert!(b.app.menu.is_none());
    }

    #[test]
    fn ignore_add_and_turn_off() {
        let mut b = bench();
        typed(&mut b, "xyzzy qwerty hola ");
        assert_eq!(vw(&mut b).marked(), ["xyzzy", "qwerty"]);
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        b.action(Action::Spell(Oo::IgnoreAll));
        assert_eq!(vw(&mut b).marked(), ["qwerty"]);
        let (x, y) = vw(&mut b).misspelling_point(0).unwrap();
        right_click(&mut b, x, y);
        b.action(Action::Spell(Oo::Add));
        assert!(vw(&mut b).marked().is_empty());
        let r = crate::word_view::spelling::tests::test_dict_path();
        assert!(std::fs::read_to_string(&r).unwrap().lines().any(|l| l == "qwerty"));
        let _ = std::fs::remove_dir_all(r.parent().unwrap());
        // Turning checking off removes the marks; the Tools menu says so.
        typed(&mut b, "zzzq ");
        assert_eq!(vw(&mut b).marked(), ["zzzq"]);
        b.action(Action::Spell(Oo::Tools));
        b.action(Action::Spell(Oo::Activate));
        assert!(vw(&mut b).marked().is_empty());
        b.action(Action::Spell(Oo::Tools));
        let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("sin menú") };
        assert!(v.iter().any(|o| o.text.ends_with("Revisar al escribir") && !o.text.starts_with('✓')));
    }

    #[test]
    fn a_language_without_dictionary_is_said() {
        let mut b = bench();
        b.app.spell.rev.lock().unwrap().without_dictionary("de-DE");
        typed(&mut b, "Das ist Quatsch ");
        b.app.choose_lang(Some("de-DE".into()));
        b.paint();
        b.key(Key::F7, false);
        b.paint();
        assert_eq!(b.app.spell.panel.as_ref().and_then(|p| p.message), Some(UNCHECKED));
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Spell(Oo::Dictionaries)));
        b.app.choose_lang(Some("es-ES".into()));
        b.paint();
        b.key(Key::F7, false);
        assert_eq!(b.app.spell.word.as_ref().map(|p| p.word.as_str()), Some("Das"));
        assert_eq!((lang_name("sv-SE"), lang_name("ar_EG")), ("Sueco".into(), "Árabe".into()));
    }

    /// What is only written to another file, without a window, is not looked at for its spelling, nor for the
    /// gallery of styles.
    #[test]
    fn a_conversion_makes_nothing_for_the_window() {
        let dir = testdir::TempDir::new("spelling-unseen");
        let p = dir.path().join("a.txt");
        let t = "The committee met on Tuesday to discuss the plans for the new school, and the members agreed that it would be better to wait.";
        std::fs::write(&p, t).unwrap();
        for unseen in [false, true] {
            let mut b = bench();
            b.app.unseen = unseen;
            b.app.open(p.clone());
            b.wait();
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            assert_eq!((b.app.tabs[b.app.current].guess.is_none(), v.first_looks.is_empty()), (unseen, unseen));
        }
    }

    /// A text file says no language: it is checked in the one it is in, and it is not changed for that.
    #[test]
    fn the_language_of_a_text_that_does_not_say_it() {
        let dir = testdir::TempDir::new("spelling-guess");
        let en = "The committee met on Tuesday to discuss the plans for the new school, and the members agreed that it would be better to wait.";
        for (name, text, lang) in [("a.txt", en.to_string(), "en"), ("b.csv", format!("School,\"{en}\"\n"), "en"), ("c.txt", "El comité se reunió el martes para hablar de los planes de la escuela.".into(), "es")] {
            let p = dir.path().join(name);
            std::fs::write(&p, &text).unwrap();
            let mut b = bench();
            b.app.open(p.clone());
            b.wait();
            b.paint();
            assert!(b.app.usual_lang().starts_with(lang), "{name}: {}", b.app.usual_lang());
            match b.app.view() {
                Some(View::Word(v)) => assert!(v.misspellings.usual().starts_with(lang)),
                Some(View::Sheet(v)) => assert!(v.spell.code().starts_with(lang)),
                _ => panic!("{name}"),
            }
            assert!(!b.app.tabs[b.app.current].is_modified(), "{name}");
            // Whoever chooses one is right.
            b.app.choose_lang(Some("fr-FR".into()));
            assert_eq!(b.app.chosen_lang().flatten().unwrap(), "fr-FR");
        }
    }

    #[test]
    fn document_lang() {
        let mut b = bench();
        typed(&mut b, "camion ");
        assert_eq!(vw(&mut b).marked(), ["camion"]);
        // With a language that has no dictionary nothing is marked.
        vw(&mut b).misspellings.lang = Some("qq-QQ".into());
        vw(&mut b).misspellings.forget();
        assert!(vw(&mut b).marked().is_empty());
        b.app.spell_cmd(Oo::Lang(0));
        assert_eq!(vw(&mut b).marked(), ["camion"]);
        assert_eq!(lang_name("es_ES"), "Español (España)");
        assert_eq!(lang_name("ca-ES-valencia"), "Catalán (España)");
        assert_eq!(lang_name("xx_YY"), "xx_YY");
    }

    #[test]
    fn minimal_autocorrect() {
        let mut b = bench();
        b.app.spell_cmd(Oo::Autocorrect);
        typed(&mut b, "HOla mundo. que tal etc. y PCs ¿qué? ve a www.ejemplo.com. vale ");
        assert_eq!(text(&mut b), "Hola mundo. Que tal etc. y PCs ¿qué? Ve a www.ejemplo.com. Vale ");
        // Undone separately from what was typed.
        let mut b = bench();
        b.app.spell_cmd(Oo::Autocorrect);
        typed(&mut b, "HOla ");
        b.key(Key::Char('z'), true);
        assert_eq!(text(&mut b), "HOla ");
        let mut b = bench();
        typed(&mut b, "HOla. que ");
        assert_eq!(text(&mut b), "HOla. que ");
    }

    /// A link that is written over goes on being it after a correction, that is undone alone.
    #[test]
    fn autocorrect_over_a_link() {
        for (then, after) in [("tienda nueva de ", "Tienda nueva de "), ("HOla que tal ", "Hola que tal "), ("Ve -- qeu bien ", "Ve – que bien ")] {
            let mut b = bench();
            typed(&mut b, "web");
            b.app.edit_word(|e, s| e.set_link((document::edit::TextPos { i: 0, ..s.0 }, s.1), "https://example.org/", ""));
            b.app.spell_cmd(Oo::Autocorrect);
            b.key(Key::Char('a'), true);
            typed(&mut b, then);
            assert_eq!(text(&mut b), after);
            b.app.edit_word(|e, s| {
                assert!((0..after.trim_end().len()).filter(|i| after.is_char_boundary(*i)).all(|i| e.link_at(document::edit::TextPos { i: i as u32, ..s.0 }).is_some()), "{then}");
                Ok(s)
            });
        }
    }

    /// The letters that were there stay, struck out: the cursor does not lose its place.
    #[test]
    fn autocorrect_with_the_changes_tracked() {
        for (there, then, after) in [("delta", "new words ", "Deltanew words "), ("uno", " dos. tres ", "Uno dos. Tres "), ("HOla", " que tal ", "Hola que tal ")] {
            let mut b = bench();
            typed(&mut b, there);
            b.app.spell_cmd(Oo::Autocorrect);
            b.action(Action::Writer(crate::ui::writer::Extra::Track));
            typed(&mut b, then);
            b.action(Action::Writer(crate::ui::writer::Extra::DecideAll(true)));
            assert_eq!(text(&mut b), after, "{there:?} {then:?}");
        }
    }

    /// What is struck out is not part of what is being typed: neither its letters nor its place.
    #[test]
    fn autocorrect_does_not_look_at_what_is_struck_out() {
        for (there, letters, then, after, rejected) in [("alpha beta", 5, "new day ", "New day  beta", "alpha beta"), ("alpha", 5, "new day ", "New day ", "alpha"), ("alpha", 1, "o ", "O lpha", "alpha"), ("Uno. dos", 0, "yo. ", "Yo. Uno. dos", "Uno. dos")] {
            let mut b = bench();
            typed(&mut b, there);
            b.app.spell_cmd(Oo::Autocorrect);
            b.action(Action::Writer(crate::ui::writer::Extra::Track));
            vw(&mut b).to_start();
            for _ in 0..letters {
                b.app.key(Key::Right, Mods { shift: true, ..Default::default() }, None);
            }
            typed(&mut b, then);
            b.action(Action::Writer(crate::ui::writer::Extra::DecideAll(true)));
            assert_eq!(text(&mut b), after, "{there:?} {then:?}");
            b.action(Action::Undo);
            b.action(Action::Writer(crate::ui::writer::Extra::DecideAll(false)));
            assert_eq!(text(&mut b), rejected, "{there:?} {then:?}");
        }
    }

    #[test]
    fn the_panel_leaves_the_word_in_sight() {
        let mut b = bench();
        b.app.new_presentation();
        b.paint();
        b.app.make(Action::Impress(crate::ui::impress::Op::New(1)));
        b.paint();
        // The last word of a line of the title, by the right edge of the slide.
        typed(&mut b, "uno dos uno dos uno dos uno casaa");
        b.key(Key::F7, false);
        wait_sugg(&mut b);
        b.paint();
        assert_eq!(b.app.spell.word.as_ref().map(|p| p.word.as_str()), Some("casaa"));
        let word = b.app.slides().unwrap().chosen_text_box().unwrap();
        let c = b.app.content;
        let panel = b.app.areas.iter().find(|a| a.1 == Action::Spell(Oo::Nothing)).unwrap().0;
        assert!(word[0] + word[2] > c[0] + c[2] - WIDTH - 12., "the corner of always would cover it: {word:?} {c:?}");
        assert!(panel[0] >= word[0] + word[2] || panel[0] + panel[2] <= word[0] || panel[1] >= word[1] + word[3] || panel[1] + panel[3] <= word[1], "{panel:?} {word:?}");
        assert!(panel[0] >= c[0] && panel[1] + panel[3] <= c[1] + c[3]);
    }
    #[test]
    fn f7_panel() {
        let mut b = bench();
        typed(&mut b, "uno camion dos casaa uno");
        vw(&mut b).to_start();
        b.key(Key::F7, false);
        wait_sugg(&mut b);
        assert_eq!(b.app.spell.word.as_ref().map(|p| p.word.as_str()), Some("camion"));
        // The selection in the document is the word.
        assert_eq!(vw(&mut b).copy(), "camion");
        b.key(Key::Enter, false);
        wait_sugg(&mut b);
        assert_eq!(b.app.spell.word.as_ref().map(|p| p.word.as_str()), Some("casaa"));
        b.action(Action::Spell(Oo::Ignore));
        assert_eq!(b.app.spell.panel.as_ref().and_then(|p| p.message), Some(FINISHED));
        assert_eq!(text(&mut b), "uno camión dos casaa uno");
        // Ignore once does not remove it from the document.
        assert_eq!(vw(&mut b).marked(), ["casaa"]);
        // With the cursor somewhere else, Enter belongs to the document.
        b.key(Key::F7, false);
        wait_sugg(&mut b);
        assert_eq!(b.app.spell.word.as_ref().map(|p| p.word.as_str()), Some("casaa"));
        vw(&mut b).to_start();
        b.key(Key::Enter, false);
        assert_eq!(text(&mut b), "\nuno camión dos casaa uno");
        b.key(Key::Esc, false);
        assert!(b.app.spell.panel.is_none());
    }
}
