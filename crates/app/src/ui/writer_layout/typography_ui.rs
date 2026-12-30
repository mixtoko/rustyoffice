//! Drop caps, automatic hyphenation, line numbering and the thesaurus (Ctrl+F7) in RustyWriter.
use super::dialog::{length, Dialog, Target, Value};
use super::*;
use document::edit::{DropCapSettings, FieldKind, RubySettings};
use document::ruby::RubyAlign;
use document::typography::{LineNumbers, LineRestart};

const RUBY_ALIGNS: [(RubyAlign, &str); 5] = [
    (RubyAlign::Center, "Centrada"),
    (RubyAlign::Letters, "Repartida de lado a lado"),
    (RubyAlign::Spaces, "Repartida, con aire en los extremos"),
    (RubyAlign::Left, "Izquierda"),
    (RubyAlign::Right, "Derecha"),
];
const RESTARTS: [&str; 3] = ["Cada página", "Cada sección", "Continua"];
/// Fields of Insert > Field, after the three that were there (page, pages, date).
pub(in crate::ui) const MORE_FIELDS: [(&str, FieldKind); 5] =
    [("Hora", FieldKind::Time), ("Autor", FieldKind::Author), ("Título", FieldKind::Title), ("Asunto", FieldKind::Subject), ("Nombre del archivo", FieldKind::FileName)];
/// Synonyms shown at most.
const MAX_SYNONYMS: usize = 40;
/// And in the menu of the right button.
const MENU_SYNONYMS: usize = 5;

/// The synonyms of a word, with its capital letter.
fn synonyms_of(word: &str, lang: &str, most: usize) -> Vec<String> {
    let list = ::spellcheck::thesaurus::synonyms(lang, word, most);
    if !word.chars().next().is_some_and(char::is_uppercase) {
        return list;
    }
    let capital = |w: String| {
        let mut c = w.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    };
    list.into_iter().map(capital).collect()
}
fn text(s: String) -> Value {
    Value::Text(TextField::new(&s))
}

impl App {
    /// Tools menu entries of a text document.
    pub(in crate::ui) fn typography_tools(&self, mark: &dyn Fn(bool, &str) -> String) -> Vec<bar::Choice> {
        let synonyms = || bar::op(mark(false, "Sinónimos…"), "Ctrl+F7", Action::WriterLayout(Am::Thesaurus));
        let v = match self.view() {
            Some(View::Word(v)) => v,
            Some(View::Slides(_)) => return vec![rule(), synonyms(), super::tools::text_language(mark)],
            _ => return vec![],
        };
        if v.slides.is_some() {
            return vec![];
        }
        let on = v.document().is_some_and(|d| d.hyphenation);
        let here = v.with_editor(|e| e.paragraph(e.start().p).is_some()).unwrap_or(false);
        let mut o = vec![
            rule(),
            synonyms(),
            bar::op(mark(on, "Separación silábica automática"), "", Action::WriterLayout(Am::Hyphenation)),
            bar::op(mark(false, "Opciones de separación silábica…"), "", Action::WriterLayout(Am::HyphenOptions)),
        ];
        o.extend(Self::text_tools(mark));
        if here {
            let p = v.current_selection().and_then(|s| v.with_editor(|e| e.paragraph(s.1.p).map(|p| (p.prop.no_hyphenation, p.prop.no_line_numbers))).flatten());
            let (no_h, no_l) = p.unwrap_or((false, false));
            if on {
                o.push(bar::op(mark(!no_h, "Separar sílabas en este párrafo"), "", Action::WriterLayout(Am::ParagraphHyphenation)));
            }
            let numbered = v.section().is_some_and(|s| s.line_numbers.is_some());
            o.push(bar::op(mark(numbered, "Numeración de líneas…"), "", Action::WriterLayout(Am::LineNumbering)));
            if numbered {
                o.push(bar::op(mark(!no_l, "Numerar las líneas de este párrafo"), "", Action::WriterLayout(Am::ParagraphLineNumbers)));
            }
        }
        o
    }

    pub(super) fn typography_order(&mut self, a: Am) {
        match a {
            Am::DropCap => self.drop_cap_dialog(),
            Am::Ruby => self.ruby_dialog(),
            Am::Hyphenation => {
                let on = matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.hyphenation));
                self.edit_in_background(|e, s| e.set_hyphenation(s, !on));
                // Without its rules nothing would change, and nobody would know why.
                let lang = match self.view() {
                    Some(View::Word(v)) if !on => v.document().and_then(document::lang::main_language).unwrap_or_else(|| ::spellcheck::hyphen::default_language().to_string()),
                    _ => return,
                };
                if ::spellcheck::hyphen::for_language(&lang).is_none() {
                    self.notify(trf!("No hay reglas de separación silábica para {}: descárgalas en Herramientas > Idioma", crate::ui::spelling::lang_name(&lang)));
                }
            }
            Am::ParagraphHyphenation => {
                let no = self.paragraph_flags().0;
                self.edit_word(|e, s| e.set_paragraph_hyphenation(s, no));
            }
            Am::ParagraphLineNumbers => {
                let no = self.paragraph_flags().1;
                self.edit_word(|e, s| e.set_paragraph_line_numbers(s, no));
            }
            Am::LineNumbering => self.line_numbering_dialog(),
            Am::Thesaurus => self.thesaurus_dialog(),
            Am::Synonym(i) => self.put_synonym(i),
            Am::PictureWatermark => self.picture_watermark_dialog(),
            _ => {}
        }
    }
    fn paragraph_flags(&self) -> (bool, bool) {
        let Some(View::Word(v)) = self.view() else { return (false, false) };
        let Some(s) = v.current_selection() else { return (false, false) };
        v.with_editor(|e| e.paragraph(s.1.p).map(|p| (p.prop.no_hyphenation, p.prop.no_line_numbers))).flatten().unwrap_or((false, false))
    }

    fn drop_cap_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let Some(s) = v.current_selection() else { return };
        let now = v.with_editor(|e| e.drop_cap_at(s.1.p)).flatten();
        let d = now.unwrap_or(DropCapSettings { lines: 3, letters: 1, distance: 0. });
        let fields = vec![
            ("Letra capital", Value::Check(true)),
            (crate::lang::trc("texto", "Líneas"), text(d.lines.to_string())),
            ("Letras", text(d.letters.to_string())),
            ("Distancia al texto (cm)", length(d.distance)),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Letra capital", Target::DropCap, fields, tab));
    }

    /// The phonetic guide of what is chosen, or of the word at the cursor.
    fn ruby_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let Some(s) = v.current_selection() else { return };
        let Some(p) = v.with_editor(|e| e.ruby_at(s)).flatten() else {
            return self.notify(crate::lang::message("selecciona una palabra o unas letras de un párrafo para ponerles una guía fonética"));
        };
        let there = p.now.is_some();
        let r = p.now.unwrap_or(RubySettings { text: String::new(), each: false, align: RubyAlign::Center, size: p.usual_size });
        let mut base: String = p.base.chars().take(24).collect();
        if base.len() < p.base.len() {
            base.push('…');
        }
        let kinds = RUBY_ALIGNS.iter().map(|a| crate::lang::tr(a.1).to_string()).collect();
        let over = trf!("Guía de «{}»", base);
        let mut fields = vec![
            (over.as_str(), text(r.text)),
            ("Una para cada letra, separadas por espacios", Value::Check(r.each)),
            ("Alineación", Value::Choose(RUBY_ALIGNS.iter().position(|a| a.0 == r.align).unwrap_or(0), kinds)),
            ("Tamaño (pt)", text(crate::regional::decimal(format!("{}", (r.size * 10.).round() / 10.)))),
        ];
        if there {
            fields.push(("Quitar la guía", Value::Check(false)));
        }
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Guía fonética", Target::Ruby(there), fields, tab));
    }

    fn line_numbering_dialog(&mut self) {
        let Some(s) = self.current_section() else { return };
        let l = s.line_numbers.unwrap_or(LineNumbers { count_by: 1, ..Default::default() });
        let restart = match l.restart {
            LineRestart::Page => 0,
            LineRestart::Section => 1,
            LineRestart::Continuous => 2,
        };
        let fields = vec![
            ("Numerar las líneas", Value::Check(true)),
            ("Mostrar cada (líneas)", text(l.count_by.to_string())),
            ("Empezar en", text(l.start.to_string())),
            ("Distancia al texto (cm, 0: automática)", length(l.distance)),
            ("Volver a empezar", Value::Choose(restart, RESTARTS.iter().map(|s| s.to_string()).collect())),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Numeración de líneas", Target::LineNumbering, fields, tab));
    }

    fn picture_watermark_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.view() else { return };
        let now = v.with_editor(|e| e.picture_watermark()).flatten();
        let fields = vec![
            ("Archivo de la imagen", text(String::new())),
            ("Desvaída", Value::Check(now.unwrap_or(true))),
            ("Quitar la marca de agua", Value::Check(false)),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Marca de agua con imagen", Target::PictureWatermark, fields, tab));
    }

    fn thesaurus_dialog(&mut self) {
        if matches!(self.view(), Some(View::Slides(_))) {
            return self.slide_synonyms();
        }
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some((sel, word, lang)) = self.word_with_language() else {
            return self.notify("Pon el cursor en una palabra");
        };
        self.offer_synonyms(word, lang, |list| Target::Thesaurus(sel, list));
    }
    /// The word at the cursor of the text, and its language if it says one.
    fn word_with_language(&self) -> Option<(document::edit::Selection, String, Option<String>)> {
        let Some(View::Word(v)) = self.view() else { return None };
        let s = v.current_selection()?;
        v.with_editor(|e| {
            let lang = e.paragraph(s.1.p).and_then(|p| p.chunks.iter().find(|t| t.prop.lang != 0)).map(|t| t.prop.lang).and_then(document::lang::name);
            e.word_at(s.1).map(|(at, w)| (at, w, lang.map(|l| l.to_string())))
        })?
    }
    /// In the menu of the right button, the first synonyms of the word at the cursor and the way to
    /// the others. The thesaurus is read the first time that one is asked for.
    pub(in crate::ui) fn synonym_entries(&mut self) -> Vec<bar::Choice> {
        let more = |s| bar::op(s, "Ctrl+F7", Action::WriterLayout(Am::Thesaurus));
        self.writer_layout.synonyms = None;
        let chosen = match self.view() {
            Some(View::Word(v)) => v.current_selection(),
            _ => None,
        };
        // With more than a word chosen, which one it would be is not seen.
        let word = self.word_with_language().filter(|(at, ..)| chosen.is_some_and(|(a, b)| a == b || (a, b) == *at || (b, a) == *at));
        let Some((at, word, lang)) = word else { return vec![more("Sinónimos…")] };
        let list = synonyms_of(&word, lang.as_deref().unwrap_or(&::spellcheck::hyphen::default_language()), MENU_SYNONYMS);
        if list.is_empty() {
            return vec![more("Sinónimos…")];
        }
        let mut v = vec![rule()];
        v.extend(list.iter().enumerate().map(|(i, s)| bar::op(s.clone(), "", Action::WriterLayout(Am::Synonym(i as u8)))));
        v.push(more("Más sinónimos…"));
        self.writer_layout.synonyms = Some((at, list));
        v
    }
    fn put_synonym(&mut self, i: u8) {
        let Some((at, list)) = self.writer_layout.synonyms.take() else { return };
        if let Some(w) = list.get(i as usize) {
            self.edit_word(|e, _| e.write(at, w, &[]));
        }
    }
    /// The dialog with the synonyms of a word, or why there are none.
    pub(in crate::ui) fn offer_synonyms(&mut self, word: String, lang: Option<String>, target: impl FnOnce(Vec<String>) -> Target) {
        let lang = lang.unwrap_or_else(|| ::spellcheck::hyphen::default_language().to_string());
        let list = synonyms_of(&word, &lang, MAX_SYNONYMS);
        if list.is_empty() {
            if ::spellcheck::thesaurus::for_language(&lang).is_some() {
                return self.notify(trf!("No hay sinónimos de «{}»", word));
            }
            self.prompt = Some(crate::ui::file::Prompt {
                de: self.layout_tab().into(),
                text: trf!("No hay diccionario de sinónimos para {}", crate::ui::spelling::lang_name(&lang)),
                detail: "Los diccionarios de LibreOffice que se instalan en «Idiomas y diccionarios» traen también los sinónimos de su idioma.".into(),
                buttons: vec![("Idiomas y diccionarios…", Action::Spell(crate::ui::spelling::Oo::Dictionaries)), ("Cerrar", Action::Cancelled)],
            });
            return;
        }
        let fields = vec![("Palabra", text(word)), ("Sinónimos", Value::Choose(0, list.clone()))];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Sinónimos", target(list), fields, tab);
        d.focus = 1;
        self.open_layout_dialog(d);
    }

    pub(super) fn accept_typography(&mut self, d: &Dialog) -> Result<(), String> {
        let num = |i: usize, what: &str| number(&d.text(i)).ok_or(trf!("{}: escribe un número", crate::lang::tr(what)));
        match &d.para {
            Target::DropCap => {
                let s = if d.is_checked(0) {
                    let lines = num(1, crate::lang::trc("texto", "Líneas"))?;
                    let letters = num(2, "Letras")?;
                    if !d.is_same(1) && !(2. ..=10.).contains(&lines) {
                        return Err("La letra capital ocupa de 2 a 10 líneas".into());
                    }
                    if !d.is_same(2) && !(1. ..=20.).contains(&letters) {
                        return Err("La letra capital tiene de 1 a 20 letras".into());
                    }
                    crate::ui::dialog::whole(lines.into()).and(crate::ui::dialog::whole(letters.into()))?;
                    let distance = d.length(3, 0. ..=200.)?;
                    Some(DropCapSettings { lines: lines as u8, letters: letters as u8, distance })
                } else {
                    None
                };
                self.edit_word(|e, sel| e.set_drop_cap(sel, s));
            }
            Target::Ruby(there) => {
                let s = if *there && d.is_checked(4) {
                    None
                } else {
                    let align = RUBY_ALIGNS.get(d.selected(2)).map(|a| a.0).unwrap_or_default();
                    Some(RubySettings { text: d.text(0), each: d.is_checked(1), align, size: num(3, "Tamaño (pt)")? as f32 })
                };
                let mut why = None;
                self.edit_word(|e, sel| e.set_ruby(sel, s).inspect_err(|m| why = Some(m.clone())));
                if let Some(m) = why {
                    self.tabs[self.current].note = None;
                    return Err(m);
                }
            }
            Target::LineNumbering => {
                let l = if d.is_checked(0) {
                    let count_by = num(1, "Mostrar cada")?;
                    let start = num(2, "Empezar en")?;
                    if !d.is_same(1) && !(1. ..=100.).contains(&count_by) || !d.is_same(2) && !(1. ..=100_000.).contains(&start) {
                        return Err("Escribe un número de 1 a 100 y un comienzo de 1 a 100000".into());
                    }
                    let restart = [LineRestart::Page, LineRestart::Section, LineRestart::Continuous][d.selected(4).min(2)];
                    Some(LineNumbers { count_by: count_by as u32, start: start as u32, distance: d.length(3, 0. ..=200.)?, restart })
                } else {
                    None
                };
                if !self.edit_in_background(|e, s| e.set_line_numbers(s, l)) {
                    let note = self.tabs.get(self.current).and_then(|p| p.note.clone());
                    return Err(note.unwrap_or_else(|| "No se pudo cambiar la numeración".into()));
                }
            }
            Target::PictureWatermark => {
                let pic = if d.is_checked(2) {
                    None
                } else {
                    let path = d.text(0);
                    let path = path.trim();
                    if path.is_empty() {
                        return Err("Escribe dónde está la imagen".into());
                    }
                    let p = crate::ui::pictures::from_file(std::path::Path::new(path), &mut self.fonts)?;
                    let (bytes, ext, (width, height)) = (p.bytes, p.ext, p.size);
                    Some(document::edit::PictureWatermark { bytes, ext, width, height, washout: d.is_checked(1) })
                };
                if !self.edit_in_background(|e, s| e.set_picture_watermark(s, pic)) {
                    let note = self.tabs.get(self.current).and_then(|p| p.note.clone());
                    return Err(note.unwrap_or_else(|| "No se pudo poner la marca de agua".into()));
                }
            }
            Target::SlideThesaurus(place, word, list) => {
                let Some(w) = list.get(d.selected(1)) else { return Ok(()) };
                self.change_slide_word(place, word, w)?;
            }
            Target::Thesaurus(sel, list) => {
                let Some(w) = list.get(d.selected(1)).cloned() else { return Ok(()) };
                let sel = *sel;
                self.edit_word(|e, _| e.write(sel, &w, &[]));
            }
            _ => {}
        }
        Ok(())
    }

    /// Insert > Field: the fields after page, pages and date.
    pub(in crate::ui) fn insert_more_field(&mut self, k: FieldKind) {
        self.as_printed();
        let (page, pages) = match self.view() {
            Some(View::Word(v)) => (v.cursor_page(), v.pages.len()),
            _ => (1, 1),
        };
        if self.prepare_word().is_ok() {
            App::tell_word(&mut self.tabs[self.current], &mut self.fonts);
        }
        self.edit_word(|e, s| e.paste_in_gap(s, |e| e.insert_field_of_kind(s, k, page, pages)));
    }
}
