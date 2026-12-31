//! AutoText: pieces of text with a name, kept with their format for any document. Ctrl+F3 puts in
//! the one whose name was just typed, or shows them all; with something selected, it keeps it.
use ooxml::light_sort::LightSort as _;
use super::dialog::{Dialog, Listing, Target, Value};
use super::*;
use document::edit::TextPos;

const MAX_FILE: u64 = 8 << 20;
const MAX_ENTRY: usize = 1 << 20;
const MAX_ENTRIES: usize = 1000;
const MAX_NAME: usize = 60;

/// Between the name and the short one, in the file.
const APART: char = '\u{1f}';

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entry {
    pub name: String,
    /// Typed instead of the name, if there is one.
    pub short: String,
    pub html: String,
}
impl Entry {
    /// As the list shows it.
    fn shown(&self) -> String {
        if self.short.is_empty() { self.name.clone() } else { format!("{}  ({})", self.name, self.short) }
    }
}
/// By name.
pub(super) type Entries = Vec<Entry>;

/// In a test, only what it has put in its folder.
fn path() -> Option<PathBuf> {
    #[cfg(test)]
    return crate::settings::here("autotext.txt");
    #[cfg(not(test))]
    crate::settings::config_dir().map(|d| d.join("autotext.txt"))
}
/// One line for each: the name (and the short one), a tab and the HTML without line breaks.
fn from_text(s: &str) -> Entries {
    let of = |l: &str| {
        let (n, h) = l.split_once('\t')?;
        let (name, short) = n.split_once(APART).unwrap_or((n, ""));
        let fits = !name.is_empty() && [name, short].iter().all(|n| n.chars().count() <= MAX_NAME) && h.len() <= MAX_ENTRY;
        fits.then(|| Entry { name: name.into(), short: short.into(), html: h.replace("&#10;", "\n") })
    };
    let mut v: Entries = s.lines().filter_map(of).take(MAX_ENTRIES).collect();
    v.light_sort_by_key(|e| e.name.to_lowercase());
    v
}
fn to_text(v: &Entries) -> String {
    let apart = |e: &Entry| if e.short.is_empty() { String::new() } else { format!("{APART}{}", e.short) };
    v.iter().map(|e| format!("{}{}\t{}\n", e.name, apart(e), e.html.replace("\r\n", "\n").replace(['\n', '\r'], "&#10;"))).collect()
}

impl App {
    /// They are read the first time they are needed.
    fn autotexts(&mut self) -> &mut Entries {
        self.writer_layout.autotext.get_or_insert_with(|| {
            path().and_then(|p| crate::settings::kept_text(&p, MAX_FILE).ok()).map(|s| from_text(&s)).unwrap_or_default()
        })
    }
    fn keep_autotexts(&mut self, v: Entries) -> Result<(), String> {
        let text = to_text(&v);
        if text.len() as u64 > MAX_FILE || v.len() > MAX_ENTRIES {
            return Err(crate::lang::tr("No caben más textos automáticos").into());
        }
        if let Some(p) = path() {
            let now = crate::settings::kept_text(&p, MAX_FILE);
            now.and_then(|_| crate::settings::write_atomic(&p, text.as_bytes())).map_err(|e| trf!("No se han podido guardar los textos automáticos: {}", e))?;
        }
        self.writer_layout.autotext = Some(v);
        Ok(())
    }
    pub(super) fn autotext_cmd(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let tab = self.layout_tab();
        let Some(v) = self.vw_layout() else { return };
        let Some(s) = v.current_selection() else {
            return self.notify(crate::lang::tr("Pon el cursor en el texto del documento"));
        };
        if s.0 != s.1 {
            let html = v.with_editor(|e| e.html_of(s)).unwrap_or_default();
            if html.is_empty() || html.len() > MAX_ENTRY {
                return self.notify(crate::lang::tr("Esa selección no se puede guardar como texto automático"));
            }
            let fields = vec![("Nombre", Value::Text(TextField::new(""))), ("Nombre corto (opcional)", Value::Text(TextField::new("")))];
            return self.open_layout_dialog(Dialog::new("Guardar como texto automático", Target::NewAutoText(html), fields, tab));
        }
        // The name just typed: the longest that fits, as a whole word.
        let before = v.with_editor(|e| e.text_before(s.1)).unwrap_or_default();
        if self.expand_name(s.1, &before) {
            return;
        }
        if self.autotexts().is_empty() {
            return self.notify(crate::lang::tr("No hay textos automáticos: selecciona un texto y repite para guardarlo"));
        }
        let items = self.autotexts().iter().enumerate().map(|(i, e)| (i as u32, e.shown())).collect();
        let fields = vec![("Texto", Value::List(Listing::new(items))), ("Qué hacer", Value::Choose(0, ["Insertar", "Eliminar de la lista"].map(String::from).to_vec()))];
        self.open_layout_dialog(Dialog::new("Texto automático", Target::AutoText, fields, tab));
    }
    /// The text of the name that ends there comes instead of it: the longest that fits.
    fn expand_name(&mut self, at: TextPos, before: &str) -> bool {
        let found = self
            .autotexts()
            .iter()
            .flat_map(|e| [(&e.name, &e.html), (&e.short, &e.html)])
            .filter(|(n, _)| !n.is_empty() && before.ends_with(&***n) && !before[..before.len() - n.len()].ends_with(char::is_alphanumeric))
            .max_by_key(|e| e.0.len())
            .map(|(n, h)| (n.clone(), h.clone()));
        let Some((name, html)) = found else { return false };
        let from = TextPos { i: at.i - name.len() as u32, ..at };
        self.edit_word(|e, _| e.paste_html((from, at), &html));
        true
    }
    /// F3: the name that was just typed becomes its text, or it is said that there is none.
    pub(in crate::ui) fn expand_autotext(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(v) = self.vw_layout() else { return };
        let Some(at) = v.current_selection().map(|s| s.1) else { return };
        let before = v.with_editor(|e| e.text_before(at)).unwrap_or_default();
        if !self.expand_name(at, &before) {
            self.notify("No hay ningún texto automático con el nombre que está antes del cursor");
        }
    }
    pub(super) fn accept_autotext(&mut self, d: &Dialog) -> Result<(), String> {
        if let Target::NewAutoText(html) = &d.para {
            let name = d.text(0).trim().to_string();
            if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
                return Err(trf!("Escribe un nombre de hasta {} letras", MAX_NAME));
            }
            let short = d.text(1).trim().to_string();
            if short.chars().count() > MAX_NAME || short.chars().any(char::is_control) {
                return Err(trf!("Escribe un nombre de hasta {} letras", MAX_NAME));
            }
            let mut v = self.autotexts().clone();
            v.retain(|e| e.name != name);
            // What is typed has to say only one.
            if let Some(e) = v.iter().find(|e| !short.is_empty() && (e.name == short || e.short == short) || e.short == name) {
                return Err(trf!("Ese nombre ya es el de «{}»", e.name));
            }
            let typed = if short.is_empty() { name.clone() } else { short.clone() };
            v.push(Entry { name, short, html: html.clone() });
            v.light_sort_by_key(|e| e.name.to_lowercase());
            self.keep_autotexts(v)?;
            self.notify(trf!("Guardado: escribe {} y pulsa Ctrl+F3 para ponerlo", typed));
            return Ok(());
        }
        let i = d.listed(0).ok_or_else(|| crate::lang::tr("Elige un texto automático").to_string())? as usize;
        let mut v = self.autotexts().clone();
        if d.selected(1) == 1 {
            if i < v.len() {
                v.remove(i);
            }
            return self.keep_autotexts(v);
        }
        if let Some(x) = v.get(i) {
            self.edit_word(|e, s| e.paste_html(s, &x.html));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kept_one_to_a_line() {
        let v: Entries = vec![Entry { name: "firma".into(), short: "f".into(), html: "<p>Un\nsaludo</p>".into() }, Entry { name: "Zeta".into(), short: String::new(), html: "<p>\tz</p>".into() }];
        let s = to_text(&v);
        assert_eq!((s.lines().count(), from_text(&s)), (2, v));
        // As they were kept before.
        assert_eq!(from_text("a b\t<p>x</p>\n")[0].shown(), "a b");
        assert!(from_text("sin tabulador\n\tsin nombre\n").is_empty());
    }
}
