//! The header and the footer of each section, written on the page: which one is being written, and
//! whether it is that of the section before. And the kinds of section break.
use super::*;
use document::edit::header_text::Pages;
use document::edit::{Editor, TextPos};
use document::Start;

/// The section breaks that are not the usual one, with how each is called.
pub(super) const BREAKS: [(&str, Start); 3] = [("Salto de sección continuo", Start::Continuous), ("Salto de sección en página par", Start::EvenPage), ("Salto de sección en página impar", Start::OddPage)];

/// A header or footer of the document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Edge {
    pub section: usize,
    pub footer: bool,
    pub pages: Pages,
}
impl Edge {
    /// What a page shows.
    fn of_page(v: &WordView, page: usize, footer: bool) -> Option<Edge> {
        let (section, first, even) = v.pages.get(page)?.head.place();
        let d = v.document()?;
        let pages = if first && d.sections.get(section)?.title_page {
            Pages::First
        } else if even && d.even_and_odd_headers {
            Pages::Even
        } else {
            Pages::Usual
        };
        Some(Edge { section, footer, pages })
    }
    /// What it is called above its box, if there are several.
    pub fn name(&self, v: &WordView) -> String {
        use crate::lang::tr;
        let mut s = tr(match (self.footer, self.pages) {
            (false, Pages::First) => "Encabezado de la primera página",
            (true, Pages::First) => "Pie de la primera página",
            (false, Pages::Even) => "Encabezado de las páginas pares",
            (true, Pages::Even) => "Pie de las páginas pares",
            (false, Pages::Usual) => "Encabezado",
            (true, Pages::Usual) => "Pie de página",
        })
        .to_string();
        if v.document().is_some_and(|d| d.sections.len() > 1) {
            s += &format!(" · {}", trf!("sección {}", self.section + 1));
            if self.follows(v) == Some(true) {
                s += &format!(" · {}", tr("igual que la anterior"));
            }
        }
        s
    }
    pub fn follows(&self, v: &WordView) -> Option<bool> {
        v.editor()?.follows_previous(self.section, self.footer, self.pages)
    }
}

impl WordView {
    /// The header or footer of the box that is drawn in a page.
    pub(super) fn edge_of(&self, page: usize, footer: bool) -> Option<Edge> {
        Edge::of_page(self, page, footer)
    }
    /// The one being written.
    pub(super) fn edge_here(&self) -> Option<Edge> {
        let s = self.current_selection().filter(|_| self.editing_story())?;
        let page = self.cursor_page().checked_sub(1)?;
        let d = self.document()?;
        let footer = d.sections.iter().any(|x| {
            let mut here = false;
            x.footers.iter().flatten().for_each(|b| document::paragraphs(b, &mut |p| here |= p.id == s.1.p));
            here
        });
        Edge::of_page(self, page, footer)
    }
}

impl App {
    /// Puts the cursor in the header or the footer of a page, or of that of the cursor, making it
    /// with `create`. Whether there is one.
    pub(super) fn enter_edge_of(&mut self, page: Option<usize>, footer: bool, create: bool) -> bool {
        self.in_word(|v, f| {
            // It has none without pages.
            if v.is_web() {
                let d = v.document().ok_or("sin editor")?;
                if !create && d.sections.iter().all(|s| (if footer { &s.footers } else { &s.headers }).iter().all(Option::is_none)) {
                    return Ok(false);
                }
                v.set_web(false);
                v.as_on_screen(f, 0.);
            }
            let page = match page {
                Some(p) => p,
                None => {
                    v.current_selection().ok_or("Pon el cursor en el texto del documento")?;
                    v.cursor_page().saturating_sub(1)
                }
            };
            let edge = Edge::of_page(v, page, footer).ok_or("sin editor")?;
            let find = |v: &WordView| v.editor().and_then(|e| e.story_start(edge.section, footer, edge.pages));
            if find(v).is_none() {
                if !create {
                    return Ok(false);
                }
                v.edit(f, |e, s| {
                    e.begin_edge(edge.section, footer, edge.pages).map(|_| s)
                })?;
            }
            let at = find(v).ok_or("no se ha podido crear")?;
            v.enter_story();
            v.go_to_page_pos(page, at);
            Ok(true)
        })
        // What went wrong is already said.
        .unwrap_or(true)
    }
    /// The header or footer being written becomes that of the section before, or stops being it.
    pub(super) fn follow_previous(&mut self) {
        let Some(View::Word(v)) = self.view() else { return };
        let Some(edge) = v.edge_here() else { return self.notify("Entra primero en el encabezado o en el pie, con un doble clic") };
        let Some(on) = edge.follows(v) else { return self.notify("Es la primera sección: no hay ninguna anterior") };
        let page = v.cursor_page().saturating_sub(1);
        // The cursor stays at the same place of the text that there is now.
        let was = v.current_selection().zip(v.editor()).and_then(|(s, e)| Some((e.story_paragraphs(edge.section, edge.footer, edge.pages).iter().position(|p| *p == s.1.p)?, s.1.i)));
        let place = move |e: &Editor| {
            let all = e.story_paragraphs(edge.section, edge.footer, edge.pages);
            let (k, i) = was.unwrap_or_default();
            let k = k.min(all.len().checked_sub(1)?);
            let text = e.logical(all[k]);
            Some(TextPos { p: all[k], i: text.floor_char_boundary(i as usize) as u32 })
        };
        self.in_word(|v, f| {
            v.edit(f, |e, _| {
                e.follow_previous(edge.section, edge.footer, edge.pages, !on)?;
                // None before has one, and it goes on being written there.
                if e.story_start(edge.section, edge.footer, edge.pages).is_none() {
                    e.begin_edge(edge.section, edge.footer, edge.pages)?;
                }
                let at = place(e).unwrap_or(e.start());
                Ok((at, at))
            })?;
            match v.editor().and_then(place) {
                Some(at) => v.go_to_page_pos(page, at),
                // The one before has none.
                None => v.leave_story(),
            }
            Ok(())
        });
    }
    /// The first page of the section that is seen has its own header and footer, or stops having them.
    pub(super) fn different_first(&mut self) {
        let Some(View::Word(v)) = self.view() else { return };
        let here = v.edge_here();
        let page = v.cursor_page().saturating_sub(1);
        let section = here.map(|e| e.section);
        let on = match section {
            Some(k) => v.document().and_then(|d| d.sections.get(k)).is_some_and(|s| s.title_page),
            None => v.section().is_some_and(|s| s.title_page),
        };
        self.edit_word(|e, s| {
            let at = match section {
                Some(k) => (e.at_section(k)?, e.at_section(k)?),
                None => s,
            };
            e.title_page(at, !on).map(|_| s)
        });
        if let Some(e) = here {
            self.stay_in_edge(page, e.footer);
        }
    }
    /// The even pages have their own headers and footers, or stop having them.
    pub(super) fn even_and_odd(&mut self) {
        let Some(View::Word(v)) = self.view() else { return };
        let on = v.document().is_some_and(|d| d.even_and_odd_headers);
        match (v.edge_here(), v.cursor_page().saturating_sub(1)) {
            (Some(here), page) => {
                self.edit_word(|e, s| e.even_and_odd_headers(s, !on));
                self.stay_in_edge(page, here.footer);
            }
            _ => _ = self.edit_in_background(|e, s| e.even_and_odd_headers(s, !on)),
        }
    }
    /// What is written goes on in the header or footer that the page shows now: the one that the
    /// cursor was in may be that of other pages.
    fn stay_in_edge(&mut self, page: usize, footer: bool) {
        let shown = matches!(self.view(), Some(View::Word(v)) if v.edge_here().is_some_and(|e| Some(e) == v.edge_of(page, footer) && v.editor().zip(v.current_selection()).is_some_and(|(d, s)| d.story_start(e.section, footer, e.pages).is_some_and(|p| d.same_text(p.p, s.1.p)))));
        if !shown {
            self.enter_edge_of(Some(page), footer, true);
        }
    }
}

#[cfg(test)]
#[path = "page_edges_tests.rs"]
mod tests;
