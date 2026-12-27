//! The name that a document never saved is offered with: what it says first, as in Office.
use super::*;

const LONGEST: usize = 60;

/// A name for a file from a text: its first words, without what a name cannot have.
fn from_text(s: &str) -> Option<String> {
    from_text_in(s, cfg!(windows))
}
fn from_text_in(s: &str, windows: bool) -> Option<String> {
    let s: String = s.chars().take(400).map(|c| if c.is_control() || crate::file_link::is_hidden_mark(c) || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let mut name = String::new();
    for w in s.split_whitespace() {
        if name.chars().count() + w.chars().count() >= LONGEST {
            break;
        }
        if !name.is_empty() {
            name.push(' ');
        }
        name.push_str(w);
    }
    let name = name.trim_matches(|c: char| ".,;-~ ".contains(c));
    name.contains(char::is_alphanumeric).then(|| crate::platform::rules::file_name(name, windows))
}

impl App {
    /// The name, without its extension, for the document in view if it is a new one that still has
    /// the title that all of them begin with.
    pub(super) fn proposed_name(&mut self) -> Option<String> {
        let p = self.tabs.get_mut(self.current)?;
        let (word, number) = p.title.rsplit_once(' ')?;
        let new = |s: String| s.trim_end() == word;
        if !p.path.as_os_str().is_empty() || number.parse::<u32>().is_err() || !new(trf!("Documento {}", "")) && !new(trf!("Presentación {}", "")) {
            return None;
        }
        match &mut p.view {
            View::Word(v) => {
                let (e, page) = (v.editor()?, v.pages.first()?);
                let mut last = 0;
                page.texts.iter().map(|t| t.source.p).filter(|p| *p != 0 && e.in_body(*p) && *p != std::mem::replace(&mut last, *p)).take(20).find_map(|p| from_text(&e.logical(p)))
            }
            View::Slides(v) if !v.is_drawing() => from_text(&v.editor.as_mut()?.title(0)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_text_gives_a_name() {
        let n = |s: &str| from_text(s);
        assert_eq!(n("Acta de la reunión: 3/4").as_deref(), Some("Acta de la reunión 3 4"));
        assert_eq!(n("Estimada señora,").as_deref(), Some("Estimada señora"));
        assert_eq!(n("../../etc").as_deref(), Some("etc"));
        assert_eq!(n(" \t…"), None);
        assert!(n(&"palabra ".repeat(100)).is_some_and(|s| s.chars().count() < LONGEST));
        assert_eq!(n(&"x".repeat(500)), None);
        for (s, windows, other) in [("CON", "_CON", "CON"), ("Aux", "_Aux", "Aux"), ("lpt1.", "_lpt1", "lpt1"), ("Con todo", "Con todo", "Con todo"), ("a: b?", "a b", "a b"), ("Acta 3.", "Acta 3", "Acta 3")] {
            assert_eq!((from_text_in(s, true).as_deref(), from_text_in(s, false).as_deref()), (Some(windows), Some(other)), "{s}");
        }
    }
}
