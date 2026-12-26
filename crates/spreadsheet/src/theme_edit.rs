//! The colours and the letters of the whole workbook: those of its theme, and what the formats of
//! the cells take from them. The cells themselves are not read again.
use crate::edit::{err, Editor, R};
use crate::rich::RunFont;
use crate::{Range, Workbook};
use ooxml::theme::{change::change, Theme};
use std::collections::HashMap;
use std::sync::Arc;

/// The twelve colours, the letters of the headings and those of the text.
pub type ColorsAndFonts = ([u32; 12], String, String);

/// Which letters of a theme something says to be of.
fn of_scheme<'a>(scheme: Option<&str>, heading: &'a str, body: &'a str) -> Option<&'a str> {
    match scheme? {
        "major" => Some(heading),
        "minor" => Some(body),
        _ => None,
    }
}

impl Editor {
    /// Those in use now. In a workbook where nothing says to have the letters of the theme, those of
    /// the text are the ones of its cells.
    pub fn colors_and_fonts(&mut self, l: &Workbook) -> ColorsAndFonts {
        let t = &l.styles.theme;
        let usual = &l.styles.font(l.styles.style(0)).name;
        let body = if self.says_schemes() { &t.minor } else { usual };
        (t.colors, t.major.clone(), body.clone())
    }
    /// Some of the letters of the cells are those of the theme.
    fn says_schemes(&mut self) -> bool {
        self.table_styles().is_ok_and(|t| {
            let mut any = false;
            t.tree.root.walk(&mut |e| any = any || e.is("font") && e.child("scheme").is_some());
            any
        })
    }
    /// Changes the colours and the letters of the whole workbook. What has a colour or letters of its
    /// own, given by hand, keeps them.
    pub fn set_colors_and_fonts(&mut self, l: &mut Workbook, name: &str, colors: [u32; 12], heading: &str, body: &str) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda formatos: guárdalo como Excel".into());
        }
        let old = self.colors_and_fonts(l);
        if (&old.0, old.1.as_str(), old.2.as_str()) == (&colors, heading, body) {
            return Ok(());
        }
        let marked = self.says_schemes();
        // Letters that are not those of the theme do not change it unless others are asked for.
        let minor = if !marked && body == old.2 { l.styles.theme.minor.clone() } else { body.to_string() };
        self.whole(l, (l.active, Range::single(0, 0)), |s, l| {
            // The texts of the cells are in their parts from here on.
            s.dump(l)?;
            s.with_theme()?;
            let from = s.workbook_part.clone();
            let part = s.package.relationships(&from).into_values().find(|r| r.kind == "theme" && !r.external).ok_or("el tema está dañado")?.target;
            ooxml::parts::edit(&mut s.package, &part, |t| change(t, name, colors, heading, &minor)).map_err(err)?;
            let first = (!marked && body != old.2).then_some(old.2.as_str());
            s.letters_of_the_theme(l, first, heading, &minor)?;
            // Nothing that is computed changes.
            s.wait_graph(l);
            let (graph, compute, stale) = (s.graph.take(), s.compute, s.stale.clone());
            s.reread(l)?;
            (s.graph, s.compute, s.stale) = (graph, compute, stale);
            Ok(())
        })
    }
    /// Gives their name to the letters that say to be those of the theme. `own`: those with this
    /// name are from now on.
    fn letters_of_the_theme(&mut self, l: &mut Workbook, own: Option<&str>, heading: &str, body: &str) -> R<()> {
        let t = self.table_styles()?;
        let pre = t.tree.root.prefix().to_string();
        let tag = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") };
        let mut any = false;
        let (name, scheme) = (t.tree.new(&tag("name")), t.tree.new(&tag("scheme")));
        t.tree.root.walk_mut(&mut |f| {
            if !f.is("font") {
                return;
            }
            let now = f.child("name").and_then(|n| n.attr("val"));
            if own.is_some() && now.as_deref() == own && f.child("scheme").is_none() {
                let mut x = scheme.clone();
                x.set_attr("val", "minor");
                ooxml::tree::insert(f, x, crate::stylize::FONT);
            }
            let Some(new) = of_scheme(f.child("scheme").and_then(|s| s.attr("val")).as_deref(), heading, body) else { return };
            if now.as_deref() == Some(new) {
                return;
            }
            any = true;
            for k in ["name", "family", "charset"] {
                f.remove(k);
            }
            let mut x = name.clone();
            x.set_attr("val", new);
            ooxml::tree::insert(f, x, crate::stylize::FONT);
        });
        if any {
            t.forget_said();
            t.is_modified = false;
            let (part, b) = (t.part.clone(), t.tree.write());
            self.package.set(&part, b);
        }
        self.runs_of_the_theme(l, heading, body)
    }
    /// The same in the texts with several formats, that also keep the colour they are seen with.
    fn runs_of_the_theme(&mut self, l: &mut Workbook, heading: &str, body: &str) -> R<()> {
        if l.texts.is_plain() {
            return Ok(());
        }
        let theme = self.package.relationships(&self.workbook_part.clone());
        let mut styles = crate::styles::Styles::basic(self.package.theme(&theme));
        styles.indexed = l.styles.indexed.clone();
        let mut named = false;
        // Thousands of runs share a few letters.
        let mut done: HashMap<*const RunFont, Option<Arc<RunFont>>> = HashMap::new();
        let mut new: HashMap<u32, Vec<crate::rich::Run>> = HashMap::new();
        for (k, runs) in &l.texts.rich_runs {
            let mut changed = None;
            for (i, r) in runs.iter().enumerate() {
                let f = done.entry(Arc::as_ptr(&r.font)).or_insert_with(|| {
                    let (f, n) = r.font.in_theme(&styles, |s| of_scheme(Some(s), heading, body))?;
                    named |= n;
                    Some(Arc::new(f))
                });
                if let Some(f) = f {
                    changed.get_or_insert_with(|| runs.clone())[i].font = f.clone();
                }
            }
            if let Some(v) = changed {
                new.insert(*k, v);
            }
        }
        if new.is_empty() {
            return Ok(());
        }
        Arc::make_mut(&mut l.texts).rich_runs.extend(new);
        if !named {
            return Ok(());
        }
        // The names are also in the parts: those of the shared texts and of the cells with their own.
        let from = self.workbook_part.clone();
        let shared = self.package.relationships(&from).into_values().find(|r| r.kind == "sharedStrings" && !r.external).map(|r| r.target);
        for p in shared.into_iter().chain(self.parts.clone()) {
            let Ok(b) = self.package.shared(&p) else { continue };
            let Some(s) = std::str::from_utf8(&b).ok().and_then(|s| named_runs(s, heading, body)) else { continue };
            self.package.set(&p, s.into_bytes());
        }
        Ok(())
    }
}

/// The part of the texts, or of a sheet, with the names of the letters that are of the theme.
/// `None`: it has none, or they are those.
fn named_runs(s: &str, heading: &str, body: &str) -> Option<String> {
    let mut o = String::new();
    let (mut from, mut at) = (0, 0);
    while let Some(i) = memchr::memmem::find(&s.as_bytes()[at..], b"rPr>").map(|i| at + i) {
        at = i + 4;
        // An opening tag, with its prefix or without it: not a closing one, nor a text that says so.
        let before = &s.as_bytes()[i.saturating_sub(64)..i];
        let open = before.iter().rposition(|c| *c == b'<').is_some_and(|k| before[k + 1..].iter().all(|c| c.is_ascii_alphanumeric() || b":_-.".contains(c)));
        if !open {
            continue;
        }
        let Some(end) = memchr::memmem::find(&s.as_bytes()[at..], b"rPr>").map(|k| at + k) else { break };
        let inside = &s[at..end];
        // Where each element is, and what it says.
        let find = |name: &str| {
            let mut k = 0;
            while let Some(a) = inside[k..].find('<').map(|a| a + k) {
                let b = inside[a..].find('>').map(|b| b + a)?;
                let t = inside[a + 1..b].trim_end_matches('/');
                let (n, attrs) = t.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((t, ""));
                if n.rsplit(':').next() == Some(name) {
                    let v = crate::chunks::attributes(attrs).find(|x| x.0 == "val")?.1;
                    let place = at + (v.as_ptr() as usize - inside.as_ptr() as usize);
                    return Some((place..place + v.len(), v));
                }
                k = b;
            }
            None
        };
        if let (Some((_, scheme)), Some((place, was))) = (find("scheme"), find("rFont")) {
            if let Some(new) = of_scheme(Some(scheme), heading, body).map(ooxml::tree::escape).filter(|n| n != was) {
                o.push_str(&s[from..place.start]);
                o.push_str(&new);
                from = place.end;
            }
        }
        at = end + 4;
    }
    (from > 0).then(|| o + &s[from..])
}

/// The theme of a new workbook, with the letters of its text.
pub fn new_theme(body: &str) -> String {
    let t = Theme::default();
    let body = ooxml::tree::escape(body);
    ooxml::theme::xml("Office", &t.colors, if body == t.minor { &t.major } else { &body }, &body)
}

#[cfg(test)]
#[path = "theme_edit_tests.rs"]
mod tests;
