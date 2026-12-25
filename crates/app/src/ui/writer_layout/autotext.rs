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

/// Name and HTML of each one, by name.
pub(super) type Entries = Vec<(String, String)>;

/// None in tests.
fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    crate::settings::config_dir().map(|d| d.join("autotext.txt"))
}
/// One line for each: the name, a tab and the HTML without line breaks.
fn from_text(s: &str) -> Entries {
    let mut v: Entries = s.lines().filter_map(|l| l.split_once('\t')).filter(|(n, h)| !n.is_empty() && n.chars().count() <= MAX_NAME && h.len() <= MAX_ENTRY).take(MAX_ENTRIES).map(|(n, h)| (n.into(), h.replace("&#10;", "\n"))).collect();
    v.light_sort_by_key(|e| e.0.to_lowercase());
    v
}
fn to_text(v: &Entries) -> String {
    v.iter().map(|(n, h)| format!("{n}\t{}\n", h.replace("\r\n", "\n").replace(['\n', '\r'], "&#10;"))).collect()
}

impl App {
    /// They are read the first time they are needed.
    fn autotexts(&mut self) -> &mut Entries {
        self.writer_layout.autotext.get_or_insert_with(|| {
            let read = path().filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() <= MAX_FILE)).and_then(|p| std::fs::read_to_string(p).ok());
            read.map(|s| from_text(&s)).unwrap_or_default()
        })
    }
    fn keep_autotexts(&mut self, v: Entries) -> Result<(), String> {
        let text = to_text(&v);
        if text.len() as u64 > MAX_FILE || v.len() > MAX_ENTRIES {
            return Err(crate::lang::tr("No caben más textos automáticos").into());
        }
        if let Some(p) = path() {
            crate::settings::write_atomic(&p, text.as_bytes()).map_err(|e| trf!("No se han podido guardar los textos automáticos: {}", e))?;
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
            let fields = vec![("Nombre", Value::Text(TextField::new("")))];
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
        let items = self.autotexts().iter().enumerate().map(|(i, e)| (i as u32, e.0.clone())).collect();
        let fields = vec![("Texto", Value::List(Listing::new(items))), ("Qué hacer", Value::Choose(0, ["Insertar", "Eliminar de la lista"].map(String::from).to_vec()))];
        self.open_layout_dialog(Dialog::new("Texto automático", Target::AutoText, fields, tab));
    }
    /// The text of the name that ends there comes instead of it: the longest that fits.
    fn expand_name(&mut self, at: TextPos, before: &str) -> bool {
        let found = self
            .autotexts()
            .iter()
            .filter(|(n, _)| before.ends_with(&**n) && !before[..before.len() - n.len()].ends_with(char::is_alphanumeric))
            .max_by_key(|e| e.0.len())
            .cloned();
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
            let mut v = self.autotexts().clone();
            v.retain(|e| e.0 != name);
            v.push((name.clone(), html.clone()));
            v.light_sort_by_key(|e| e.0.to_lowercase());
            self.keep_autotexts(v)?;
            self.notify(trf!("Guardado: escribe {} y pulsa Ctrl+F3 para ponerlo", name));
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
        if let Some((_, html)) = v.get(i) {
            self.edit_word(|e, s| e.paste_html(s, html));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kept_one_to_a_line() {
        let v: Entries = vec![("firma".into(), "<p>Un\nsaludo</p>".into()), ("Zeta".into(), "<p>\tz</p>".into())];
        let s = to_text(&v);
        assert_eq!((s.lines().count(), from_text(&s)), (2, v));
        assert!(from_text("sin tabulador\n\tsin nombre\n").is_empty());
    }
}
