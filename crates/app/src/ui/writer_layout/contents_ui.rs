//! The dialog of the tables of contents: what they list, of which part of the document, and what each
//! entry is made of.
use super::dialog::{Dialog, Line, Target, Value};
use super::*;
use document::edit::{TocOptions, TocScope};
use ooxml::toc_entry::{self, Names, Part};

const LEADERS: [(&str, Option<char>); 4] = [("Puntos", Some('.')), ("Guiones", Some('-')), ("Línea", Some('_')), ("Nada", None)];
const LEVELS: usize = 1;
pub(super) const PAGES: usize = 2;
const LEADER: usize = 3;
const LINKS: usize = 4;
const STYLES: usize = 5;
const ADD_STYLE: usize = 6;
pub(super) const SCOPE: usize = 7;
pub(super) const LEVEL: usize = 8;
pub(super) const ENTRY: usize = 9;
pub(super) const ADD_PART: usize = 10;
/// Only if there is one already.
pub(super) const WHICH: usize = 11;
const LINES: &[Line] = &[Line::Of(&[0]), Line::Of(&[SCOPE]), Line::Of(&[LEVELS]), Line::Of(&[STYLES]), Line::Of(&[ADD_STYLE]), Line::Group("Cada entrada"), Line::Of(&[PAGES]), Line::Of(&[LINKS]), Line::Of(&[LEADER]), Line::Of(&[LEVEL]), Line::Of(&[ENTRY]), Line::Of(&[ADD_PART])];

/// What the dialog of the tables of contents is about.
pub(in crate::ui) struct Contents {
    options: TocOptions,
    /// The styles that can be listed: what the file calls them and what is seen.
    names: Vec<(String, String)>,
    /// That being changed; none if it is a new one.
    which: Option<usize>,
    /// The choice of the level and what the entry said, when it was last looked at.
    level: usize,
    entry: String,
}
/// Does something with the names of the parts of an entry, in the language of the interface.
fn named<T>(f: impl FnOnce(&Names) -> T) -> T {
    use crate::lang::trc;
    let show = |n: u16| measures::show(f32::from(n) / 20.);
    let read = |s: &str| measures::read(s).map(|p| (p * 20.).round()).filter(|n| (1. ..=31_680.).contains(n)).map(|n| n as u16);
    f(&Names { parts: [trc("entrada", "número"), trc("entrada", "texto"), trc("entrada", "tabulación"), trc("entrada", "página")], show: &show, read: &read })
}
/// The level that a choice stands for: none for all of them.
fn level_of(choice: usize) -> Option<usize> {
    choice.checked_sub(1)
}
/// The styles that a table of contents lists besides the headings, as they are typed.
fn said_styles(v: &[(String, u8)], names: &[(String, String)]) -> String {
    let shown = |n: &str| names.iter().find(|x| x.0.eq_ignore_ascii_case(n)).map_or(n.to_string(), |x| x.1.clone());
    v.iter().map(|(n, l)| format!("{}: {l}", shown(n))).collect::<Vec<_>>().join("; ")
}
/// `Subtítulo: 1; Anexo: 2`. Without a level, the first.
fn read_styles(s: &str, names: &[(String, String)]) -> Result<Vec<(String, u8)>, String> {
    let mut v = vec![];
    for p in s.split(';').map(str::trim).filter(|p| !p.is_empty()).take(50) {
        let (name, level) = match p.rsplit_once(':').map(|(n, l)| (n.trim(), l.trim().parse::<u8>())) {
            Some((n, Ok(l @ 1..=9))) => (n, l),
            Some((_, Ok(_))) => return Err(crate::lang::tr("El nivel va de 1 a 9").into()),
            _ => (p, 1),
        };
        let same = |a: &str| a.to_lowercase() == name.to_lowercase();
        let of = names.iter().find(|n| same(&n.1)).or_else(|| names.iter().find(|n| same(&n.0))).ok_or(trf!("No hay ningún estilo «{}»", name))?;
        v.push((of.0.clone(), level));
    }
    Ok(v)
}
/// Whether an index may list no heading at all: it has other things to list.
fn others(o: &TocOptions) -> bool {
    o.levels == 0 || o.marks.is_some() || !o.styles.is_empty()
}

impl Contents {
    fn said(&self) -> String {
        let v = self.options.entries.of(level_of(self.level).unwrap_or(0), self.options.pages);
        named(|n| toc_entry::write(&v, n))
    }
    /// Takes what is typed for the entries of the level there was.
    fn take(&mut self, typed: &str) -> Result<(), String> {
        if typed == self.entry {
            return Ok(());
        }
        let v = named(|n| toc_entry::read(typed, n).map_err(|bad| trf!("No se entiende «{}». Entre llaves van solo: {}", bad, n.parts.join(", "))))?;
        if !v.iter().any(|p| matches!(p, Part::Text | Part::Number | Part::Page)) {
            return Err(crate::lang::tr("Cada entrada necesita al menos el texto, el número o la página").into());
        }
        let level = level_of(self.level);
        let o = &mut self.options;
        // The usual ones do not say whether they have the page: the option does.
        let pages = (0..9).any(|l| if level.is_none_or(|x| x == l) { v.contains(&Part::Page) } else { o.entries.of(l, o.pages).contains(&Part::Page) });
        o.entries = o.entries.with(level, v, o.pages);
        o.pages = pages;
        self.entry = typed.into();
        Ok(())
    }
}

impl App {
    pub(super) fn contents_dialog(&mut self) {
        let Some(sel) = self.vw_layout().and_then(|v| v.selection().ok()) else { return };
        let which = self.vw_layout().and_then(|v| v.editor()).and_then(|e| e.toc_at(sel.1.p).or((e.toc_count() > 0).then_some(0)));
        self.contents_dialog_of(which);
    }
    fn contents_dialog_of(&mut self, which: Option<usize>) {
        use crate::lang::tr;
        let Some(e) = self.vw_layout().and_then(|v| v.editor_mut()) else { return };
        let names = e.styles_to_list();
        let titles: Vec<String> = (0..e.toc_count().min(200)).filter_map(|k| e.toc_options_of(k)).map(|o| o.title).collect();
        let o = which.and_then(|k| e.toc_options_of(k)).unwrap_or_else(|| TocOptions { title: tr("Índice").into(), ..Default::default() });
        let leader = LEADERS.iter().position(|l| l.1 == o.leader).unwrap_or(0);
        let none = others(&o).then(|| tr("Ninguno").to_string());
        let levels = none.into_iter().chain((1..=9).map(|n| n.to_string())).collect();
        let mut scopes = vec![tr("Todo el documento").to_string(), tr("Solo el capítulo en que está").into()];
        if let TocScope::Bookmark(n) = &o.scope {
            scopes.push(trf!("El marcador «{}»", n));
        }
        let scope = match o.scope {
            TocScope::All => 0,
            TocScope::Chapter => 1,
            TocScope::Bookmark(_) => 2,
        };
        let mut c = Contents { which, level: usize::from(!o.entries.alike()), entry: String::new(), names, options: o };
        c.entry = c.said();
        let o = &c.options;
        let parts = named(|n| n.parts.map(|p| p.to_string()));
        let mut fields = vec![
            ("Título", Value::Text(TextField::new(&o.title))),
            ("Niveles de título", Value::Choose(o.levels.min(9) as usize - usize::from(!others(o)), levels)),
            ("Números de página", Value::Check(o.pages)),
            ("Relleno hasta el número", Value::Choose(leader, LEADERS.iter().map(|l| l.0.to_string()).collect())),
            ("Con enlace a cada título", Value::Check(o.links)),
            ("También los estilos (nombre: nivel)", Value::Text(TextField::new(&said_styles(&o.styles, &c.names)))),
            ("Añadir un estilo", Value::Choose(0, std::iter::once(String::new()).chain(c.names.iter().map(|n| n.1.clone())).collect())),
            ("Qué recorre", Value::Choose(scope, scopes)),
            ("Nivel que se cambia", Value::Choose(c.level, std::iter::once(tr("Todos").to_string()).chain((1..=9).map(|n| n.to_string())).collect())),
            ("Partes de la entrada", Value::Text(TextField::new(&c.entry))),
            ("Añadir una parte", Value::Choose(0, std::iter::once(String::new()).chain(parts).collect())),
        ];
        if !titles.is_empty() {
            let new = titles.len();
            let shown = titles.iter().zip(1..).map(|(t, n)| if t.trim().is_empty() { format!("{n}") } else { format!("{n}. {t}") });
            fields.push(("Índice", Value::Choose(which.unwrap_or(new), shown.chain([tr("Otro nuevo, donde está el cursor").to_string()]).collect())));
        }
        let tab = self.layout_tab();
        let more = (!titles.is_empty()).then_some(Line::Of(&[WHICH]));
        let mut d = Dialog::new("Índice", Target::Contents(Box::new(c)), fields, tab);
        d.lines = more.into_iter().chain(LINES.iter().copied()).collect();
        if !titles.is_empty() {
            d.focus = WHICH;
        }
        self.open_layout_dialog(d);
    }
    /// What was chosen goes to where it is written, and each level shows its own.
    pub(super) fn refresh_contents_dialog(&mut self) {
        let Some(d) = self.writer_layout.dialog.as_mut() else { return };
        let Target::Contents(c) = &mut d.para else { return };
        let chosen = |d: &[(String, Value)], i: usize| if let Some((_, Value::Choose(k, _))) = d.get(i) { *k } else { 0 };
        // Another one, with its options.
        if d.fields.len() > WHICH {
            let k = chosen(&d.fields, WHICH);
            let Some((_, Value::Choose(_, v))) = d.fields.get(WHICH) else { return };
            let which = (k + 1 < v.len()).then_some(k);
            if which != c.which {
                self.contents_dialog_of(which);
                return;
            }
        }
        if let Some((_, Value::Choose(k @ 1.., names))) = d.fields.get_mut(ADD_STYLE) {
            let name = names[*k].clone();
            *k = 0;
            if let Some((_, Value::Text(t))) = d.fields.get_mut(STYLES) {
                let now = t.text.trim().trim_end_matches(';').trim_end();
                *t = TextField::new(&format!("{now}{}{name}: 1", if now.is_empty() { "" } else { "; " }));
            }
            d.focus = STYLES;
        }
        if let Some((_, Value::Choose(k @ 1.., parts))) = d.fields.get_mut(ADD_PART) {
            let part = format!("{{{}}}", parts[*k]);
            *k = 0;
            if let Some((_, Value::Text(t))) = d.fields.get_mut(ENTRY) {
                t.insert(&part);
            }
            d.focus = ENTRY;
        }
        let (level, checked) = (chosen(&d.fields, LEVEL), matches!(d.fields[PAGES].1, Value::Check(true)));
        let Some((_, Value::Text(t))) = d.fields.get(ENTRY) else { return };
        // While it is being typed it may not say anything yet.
        let turned = checked != c.options.pages;
        let taken = c.take(&t.text);
        if level != c.level {
            if let Err(e) = taken {
                d.error = Some(e);
                if let Some((_, Value::Choose(k, _))) = d.fields.get_mut(LEVEL) {
                    *k = c.level;
                }
                return;
            }
            d.error = None;
            c.level = level;
        } else if turned {
            c.options.entries = c.options.entries.set_pages(checked);
            c.options.pages = checked;
        } else {
            d.fields[PAGES].1 = Value::Check(c.options.pages);
            return;
        }
        c.entry = c.said();
        d.fields[ENTRY].1 = Value::Text(TextField::new(&c.entry));
    }
    pub(super) fn accept_contents(&mut self, d: &mut Dialog) -> Result<(), String> {
        let (typed, listed) = (d.text(ENTRY), d.text(STYLES));
        let same = d.is_same(STYLES);
        let (title, levels, leader, links, scope) = (d.text(0), d.selected(LEVELS), d.selected(LEADER), d.is_checked(LINKS), d.selected(SCOPE));
        let Target::Contents(c) = &mut d.para else { return Ok(()) };
        c.take(&typed)?;
        let before = &c.options;
        let styles = if same { before.styles.clone() } else { read_styles(&listed, &c.names)? };
        let o = TocOptions {
            title: title.trim().into(),
            levels: levels as u8 + u8::from(!others(before)),
            leader: LEADERS[leader.min(3)].1,
            links,
            styles,
            scope: match scope {
                0 => TocScope::All,
                1 => TocScope::Chapter,
                _ => before.scope.clone(),
            },
            ..before.clone()
        };
        let which = c.which;
        // It is done again once the pages are known: then the new one is there.
        let mut new = None;
        self.edit_with_pages(|e, s, page| {
            let at = which.or(new);
            let were = e.toc_marks();
            let s = e.put_toc_of(s, at, &o, page)?;
            if at.is_none() {
                new = e.toc_marks().iter().position(|x| !were.contains(x));
            }
            Ok((s, ()))
        });
        Ok(())
    }
}
