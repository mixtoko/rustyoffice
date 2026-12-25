//! Cross-references, the options of the table of contents, citations with their sources, and
//! bringing it all up to date (F9).
use super::dialog::{Dialog, Listing, Target, Value};
use super::*;
use document::edit::{CITATION_STYLES, Citation, RefKind, RefShow, RefTarget, Source, TocOptions, Updated};

/// Fields of the reference dialog.
const KIND: usize = 0;
const LIST: usize = 1;
const SHOW: usize = 2;
const LINK: usize = 3;

const LEADERS: [(&str, Option<char>); 4] = [("Puntos", Some('.')), ("Guiones", Some('-')), ("Línea", Some('_')), ("Nada", None)];
const SOURCE_KINDS: [&str; 8] = ["Libro", "Capítulo de un libro", "Artículo de revista", "Página web", "Ponencia de un congreso", "Informe", "Artículo de prensa", "Otro"];

type Pages<'a> = &'a dyn Fn(u32) -> Option<usize>;

/// The kinds of target there are, with the name of each one.
fn kinds(v: &[RefTarget]) -> Vec<(RefKind, String)> {
    let mut o: Vec<(RefKind, String)> = vec![];
    for t in v {
        if o.iter().any(|x| x.0 == t.kind) {
            continue;
        }
        let name = match &t.kind {
            RefKind::Heading => crate::lang::tr("Títulos").to_string(),
            RefKind::Numbered => crate::lang::tr("Párrafos numerados").to_string(),
            RefKind::Footnote => crate::lang::tr("Notas al pie").to_string(),
            RefKind::Endnote => crate::lang::tr("Notas al final").to_string(),
            RefKind::Caption(n) => n.replace('_', " "),
        };
        o.push((t.kind.clone(), name));
    }
    o
}
/// What can be shown of each kind.
fn shows(k: &RefKind) -> &'static [(&'static str, RefShow)] {
    match k {
        RefKind::Caption(_) => &[("Etiqueta y número", RefShow::Label), ("Número", RefShow::Number), ("Texto de la leyenda", RefShow::CaptionText), ("Leyenda completa", RefShow::Text), ("Página", RefShow::Page)],
        RefKind::Footnote | RefKind::Endnote => &[("Número", RefShow::Number), ("Página", RefShow::Page)],
        RefKind::Heading => &[("Texto", RefShow::Text), ("Página", RefShow::Page), ("Número", RefShow::Number), ("Número completo", RefShow::FullNumber)],
        RefKind::Numbered => &[("Número", RefShow::Number), ("Número completo", RefShow::FullNumber), ("Texto", RefShow::Text), ("Página", RefShow::Page)],
    }
}
fn targets_of(v: &[RefTarget], k: &RefKind) -> Vec<(u32, String)> {
    let kind = |t: &&(usize, &RefTarget)| t.1.kind == *k;
    let line = |t: &RefTarget| {
        let number = if matches!(t.kind, RefKind::Caption(_)) || t.number.is_empty() { String::new() } else { format!("{}  ", t.number) };
        format!("{}{number}{}", "    ".repeat(t.level.min(8) as usize), t.text)
    };
    v.iter().enumerate().collect::<Vec<_>>().iter().filter(kind).map(|(i, t)| (*i as u32, line(t))).collect()
}
fn source_line(s: &Source) -> String {
    let who = ooxml::bibliography::authors_text(s);
    [who.as_str(), &s.year, &s.title].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(", ")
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
/// A short name nobody has: the surname and the year.
fn new_tag(s: &Source, v: &[Source]) -> String {
    let who = s.authors.first().map_or(s.corporate.as_str(), |a| &a.0);
    let base: String = if who.is_empty() { &s.title } else { who }.chars().filter(|c| c.is_alphanumeric()).take(8).collect();
    let year: String = s.year.chars().filter(char::is_ascii_digit).collect();
    let base = format!("{}{}", if base.is_empty() { "Fuente" } else { &base }, year.get(year.len().saturating_sub(2)..).unwrap_or(""));
    let free = |t: &str| !v.iter().any(|x| x.tag.eq_ignore_ascii_case(t));
    if free(&base) { base } else { (2..).map(|n| format!("{base}_{n}")).find(|t| free(t)).unwrap_or_default() }
}

impl App {
    pub(super) fn reference_cmd(&mut self, a: Am) {
        if a == Am::ReferencesMenu {
            let am = |s: &'static str, k: &'static str, m: Am| op(s, k, Action::WriterLayout(m));
            let v = vec![
                am("Índice…", "", Am::Contents),
                am("Índice de ilustraciones…", "", Am::FiguresIndex),
                am("Índice alfabético…", "", Am::AlphabeticalIndex),
                am("Entrada de índice…", "", Am::IndexEntry),
                rule(),
                am("Referencia cruzada…", "", Am::Reference),
                am("Cita…", "", Am::Citation),
                am("Fuentes bibliográficas…", "", Am::Sources),
                am("Bibliografía", "", Am::Bibliography),
                am("Numeración de las notas…", "", Am::NotesDialog),
                am("Línea de las notas al pie…", "", Am::NoteLineDialog),
                rule(),
                am("Actualizar índices y referencias", "F9", Am::UpdateAll),
            ];
            return self.open_menu(self.menu_pos.0, self.menu_pos.1, v);
        }
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        match a {
            Am::Reference => self.reference_dialog(),
            Am::Contents => self.contents_dialog(),
            Am::UpdateAll => self.update_references(),
            Am::Citation => self.sources_dialog(true),
            Am::Sources => self.sources_dialog(false),
            Am::Bibliography => {
                let title = crate::lang::tr("Bibliografía");
                self.edit_word(|e, s| e.insert_bibliography(s, title));
            }
            _ => {}
        }
    }
    /// An operation that needs the page of each paragraph and may move them: it is done again
    /// with the new ones if they changed, all in one undo step.
    pub(in crate::ui) fn edit_with_pages<T>(&mut self, mut f: impl FnMut(&mut Editor, Selection, Pages) -> Result<(Selection, T), String>) -> Option<T> {
        self.in_word(|v, fonts| {
            // Those of the paper, however it is seen.
            v.as_printed(fonts);
            v.finish_layout();
            let mut out = None;
            let mut pages = (v.paragraph_pages(), v.page_labels());
            let from = v.editor().map_or(0, |e| e.step_mark());
            for _ in 0..2 {
                v.edit(fonts, |e, s| {
                    e.lend_page_labels(pages.1.clone());
                    let (s, x) = f(e, s, &|p| pages.0.get(&p).copied())?;
                    out.get_or_insert(x);
                    Ok(s)
                })?;
                let now = (v.paragraph_pages(), v.page_labels());
                if now == pages {
                    break;
                }
                pages = now;
            }
            if let Some(e) = v.editor_mut() {
                e.merge_since(from);
            }
            out.ok_or_else(String::new)
        })
    }
    fn update_references(&mut self) {
        // It does not matter where the cursor is; without one, at the start.
        if let Some(v) = self.vw_layout().filter(|v| v.current_selection().is_none()) {
            if let Some(s) = v.editor().map(|e| e.start()) {
                v.go_to_pos((s, s));
            }
        }
        let Some(u) = self.edit_with_pages(|e, s, page| e.update_all(s, page)) else { return };
        let Updated { fields, broken, indexes, foreign_style } = u;
        let s = match broken {
            0 if fields + indexes == 0 => crate::lang::tr("Todo estaba al día").to_string(),
            0 => trf!("Campos cambiados: {}. Índices: {}", fields, indexes),
            _ => trf!("Campos cambiados: {}. Índices: {}. Referencias a algo que ya no está: {}", fields, indexes, broken),
        };
        let s = foreign_style.map_or(s, |n| trf!("Las citas siguen como estaban: el estilo «{}» no se puede actualizar", n));
        self.notify(&s);
    }

    // ---------- Cross-references ----------

    fn reference_dialog(&mut self) {
        let Some(v) = self.vw_layout().and_then(|v| v.editor()).map(|e| e.reference_targets()) else { return };
        let k = kinds(&v);
        let Some((first, _)) = k.first().cloned() else {
            return self.notify("No hay títulos, leyendas, notas ni párrafos numerados a los que apuntar");
        };
        let fields = vec![
            ("Tipo", Value::Choose(0, k.into_iter().map(|x| x.1).collect())),
            ("Buscar", Value::List(Listing::new(targets_of(&v, &first)))),
            ("Mostrar", Value::Choose(0, shows(&first).iter().map(|x| x.0.to_string()).collect())),
            ("Con enlace al destino", Value::Check(true)),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Referencia cruzada", Target::Reference(v, 0), fields, tab);
        d.focus = LIST;
        self.open_layout_dialog(d);
    }
    /// Another kind of target: its list, and what can be shown of it.
    pub(super) fn refresh_reference_dialog(&mut self) {
        self.refresh_named_dialog();
        let Some(d) = &mut self.writer_layout.dialog else { return };
        let k = d.selected(KIND);
        let Target::Reference(v, shown) = &mut d.para else { return };
        if *shown == k {
            return;
        }
        *shown = k;
        let Some((kind, _)) = kinds(v).into_iter().nth(k) else { return };
        let list = targets_of(v, &kind);
        d.fields[LIST].1 = Value::List(Listing::new(list));
        d.fields[SHOW].1 = Value::Choose(0, shows(&kind).iter().map(|x| x.0.to_string()).collect());
    }
    pub(super) fn accept_reference(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::Reference(v, _) = &d.para else { return Ok(()) };
        let t = d.listed(LIST).and_then(|i| v.get(i as usize)).ok_or_else(|| crate::lang::tr("Elige un elemento de la lista").to_string())?;
        let show = shows(&t.kind).get(d.selected(SHOW)).map_or(RefShow::Text, |x| x.1);
        if matches!(show, RefShow::Number | RefShow::FullNumber) && t.number.is_empty() {
            return Err(crate::lang::tr("Ese título no está numerado").into());
        }
        let link = d.is_checked(LINK);
        self.edit_with_pages(|e, s, page| Ok((e.insert_cross_reference(s, t, show, link, page)?, ()))).map_or(Ok(()), Ok)
    }

    // ---------- Table of contents ----------

    fn contents_dialog(&mut self) {
        let Some(e) = self.vw_layout().and_then(|v| v.editor_mut()) else { return };
        let names = e.styles_to_list();
        let o = e.toc_options().unwrap_or_else(|| TocOptions { title: crate::lang::tr("Índice").into(), ..Default::default() });
        let leader = LEADERS.iter().position(|l| l.1 == o.leader).unwrap_or(0);
        let none = others(&o).then(|| crate::lang::tr("Ninguno").to_string());
        let levels = none.into_iter().chain((1..=9).map(|n| n.to_string())).collect();
        let fields = vec![
            ("Título", Value::Text(TextField::new(&o.title))),
            ("Niveles de título", Value::Choose(o.levels.min(9) as usize - usize::from(!others(&o)), levels)),
            ("Números de página", Value::Check(o.pages)),
            ("Relleno hasta el número", Value::Choose(leader, LEADERS.iter().map(|l| l.0.to_string()).collect())),
            ("Con enlace a cada título", Value::Check(o.links)),
            ("También los estilos (nombre: nivel)", Value::Text(TextField::new(&said_styles(&o.styles, &names)))),
            ("Añadir un estilo", Value::Choose(0, std::iter::once(String::new()).chain(names.iter().map(|n| n.1.clone())).collect())),
        ];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Índice", Target::Contents(Box::new(o), names), fields, tab));
    }
    /// The style chosen goes to the list of them.
    pub(super) fn refresh_contents_dialog(&mut self) {
        let Some(d) = self.writer_layout.dialog.as_mut().filter(|d| matches!(d.para, Target::Contents(..))) else { return };
        let Some((_, Value::Choose(k @ 1.., names))) = d.fields.get_mut(6) else { return };
        let name = names[*k].clone();
        *k = 0;
        let now = d.text(5);
        let now = now.trim().trim_end_matches(';').trim_end();
        d.fields[5].1 = Value::Text(TextField::new(&format!("{now}{}{name}: 1", if now.is_empty() { "" } else { "; " })));
        d.focus = 5;
    }
    pub(super) fn accept_contents(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::Contents(before, names) = &d.para else { return Ok(()) };
        let styles = if d.is_same(5) { before.styles.clone() } else { read_styles(&d.text(5), names)? };
        let o = TocOptions { title: d.text(0).trim().into(), levels: d.selected(1) as u8 + u8::from(!others(before)), pages: d.is_checked(2), leader: LEADERS[d.selected(3).min(3)].1, links: d.is_checked(4), styles, marks: before.marks.clone() };
        self.edit_with_pages(|e, s, page| Ok((e.put_toc(s, &o, page)?, ())));
        Ok(())
    }

    // ---------- Citations ----------

    /// The sources of the document, to cite one or to change them.
    fn sources_dialog(&mut self, cite: bool) {
        let Some((v, style)) = self.vw_layout().and_then(|v| v.editor_mut()).map(|e| (e.sources(), (e.citation_style(), e.foreign_citation_style()))) else { return };
        if v.is_empty() {
            return self.source_form(None, vec![], cite);
        }
        // One that is not written here is kept, unless another is chosen.
        let mut names: Vec<String> = CITATION_STYLES.iter().map(|s| s.1.to_string()).collect();
        let now = if style.1.is_some() { names.len() } else { CITATION_STYLES.iter().position(|s| s.0 == style.0).unwrap_or(0) };
        names.extend(style.1);
        let styles = Value::Choose(now, names);
        let list = std::iter::once((0, crate::lang::tr("Fuente nueva…").to_string())).chain(v.iter().enumerate().map(|(i, s)| (i as u32 + 1, source_line(s)))).collect();
        let mut l = Listing::new(list);
        l.sel = 1;
        let mut fields = vec![("Buscar", Value::List(l))];
        if cite {
            fields.push(("Páginas (opcional)", Value::Text(TextField::new(""))));
        } else {
            fields.push(("Qué hacer", Value::Choose(0, vec!["Modificar".into(), "Quitar".into(), "Solo cambiar el estilo".into()])));
            fields.push(("Estilo de las citas", styles));
        }
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new(if cite { "Cita" } else { "Fuentes bibliográficas" }, Target::Sources(v, cite), fields, tab));
    }
    pub(super) fn accept_sources(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::Sources(v, cite) = &d.para else { return Ok(()) };
        let chosen = d.listed(0);
        let source = chosen.and_then(|i| v.get((i as usize).checked_sub(1)?)).cloned();
        let what = if *cite { 0 } else { d.selected(1) };
        if chosen.is_none() && what != 2 {
            return Err(crate::lang::tr("Elige un elemento de la lista").into());
        }
        if *cite {
            match source {
                None => self.source_form(None, v.clone(), true),
                Some(s) => {
                    let c = Citation { items: vec![(s.tag, d.text(1).trim().into())] };
                    self.edit_word(|e, s| e.insert_citation(s, &c));
                }
            }
            return Ok(());
        }
        let style = CITATION_STYLES.get(d.selected(2)).map(|s| s.0);
        self.edit_word(|e, s| match style {
            Some(x) if e.citation_style() != x || e.foreign_citation_style().is_some() => e.set_citation_style(s, x),
            _ => Ok(s),
        });
        match (what, source) {
            (0, s) => self.source_form(s, v.clone(), false),
            (1, Some(s)) => self.edit_word(|e, sel| {
                e.as_one(|e| {
                    let sel = e.delete_source(sel, &s.tag)?;
                    Ok(e.update_citations(sel)?.0)
                })
            }),
            _ => {}
        }
        Ok(())
    }
    fn source_form(&mut self, s: Option<Source>, all: Vec<Source>, cite: bool) {
        let x = s.clone().unwrap_or_default();
        let kind = ooxml::bibliography::KINDS.iter().position(|k| k.0 == x.kind).unwrap_or(if s.is_some() { 7 } else { 0 });
        let t = |s: &str| Value::Text(TextField::new(s));
        let fields = vec![
            ("Tipo", Value::Choose(kind, SOURCE_KINDS.iter().map(|s| crate::lang::trc("obra", s).to_string()).collect())),
            ("Autores (apellido, nombre)", t(&ooxml::bibliography::authors_text(&x))),
            ("Título", t(&x.title)),
            ("Año", t(&x.year)),
            ("Revista, libro o sitio", t(&x.container)),
            ("Editorial", t(&x.publisher)),
            ("Ciudad", t(&x.city)),
            ("Edición", t(&x.edition)),
            ("Volumen", t(&x.volume)),
            ("Número", t(&x.issue)),
            ("Páginas", t(&x.pages)),
            ("Dirección web", t(&x.url)),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new(if s.is_some() { "Modificar la fuente" } else { "Fuente nueva" }, Target::Source(Box::new(s), all, cite), fields, tab);
        d.focus = 1;
        self.open_layout_dialog(d);
    }
    pub(super) fn accept_source(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::Source(before, all, cite) = &d.para else { return Ok(()) };
        let mut s = (**before).clone().unwrap_or_default();
        s.kind = ooxml::bibliography::KINDS[d.selected(0).min(7)].0.into();
        ooxml::bibliography::set_authors(&mut s, &d.text(1));
        for (i, x) in [&mut s.title, &mut s.year, &mut s.container, &mut s.publisher, &mut s.city, &mut s.edition, &mut s.volume, &mut s.issue, &mut s.pages, &mut s.url].into_iter().enumerate() {
            *x = d.text(i + 2).trim().to_string();
        }
        if s.title.is_empty() {
            return Err(crate::lang::tr("Escribe el título de la fuente").into());
        }
        if s.tag.is_empty() {
            s.tag = new_tag(&s, all);
        }
        self.edit_word(|e, sel| {
            e.as_one(|e| {
                let sel = e.set_source(sel, &s)?;
                if *cite {
                    return e.insert_citation(sel, &Citation { items: vec![(s.tag.clone(), String::new())] });
                }
                Ok(e.update_citations(sel)?.0)
            })
        });
        Ok(())
    }
}
