//! The document as a screen reader gets it: in RustyWriter the page with the cursor as text
//! (paragraphs and headings, cursor and selection); in RustyCalc the active cell with its
//! address, value and formula; in RustyImpress and RustyDraw the slide and the selected shape.
use super::text::{self, Line};
use super::*;

const DOC: NodeId = NodeId(6);

impl App {
    /// The document node and what has the focus in it.
    pub(super) fn access_document(&mut self, b: &mut Builder) -> Option<(NodeId, Option<NodeId>)> {
        match self.view()? {
            View::Word(_) => self.access_writer(b),
            View::Sheet(_) => self.access_calc(b),
            View::Slides(_) => self.access_slides(b),
            _ => None,
        }
    }

    fn access_writer(&mut self, b: &mut Builder) -> Option<(NodeId, Option<NodeId>)> {
        let tab = self.tabs.get(self.current)?;
        let (tab_id, title) = (tab.id, tab.title.clone());
        let View::Word(v) = &tab.view else { return None };
        let t = v.access_text()?;
        // Headings: the whole document is walked once per version, not once per frame.
        let version = v.version();
        let fresh = self.access.headings.as_ref().is_some_and(|h| h.0 == tab_id && h.1 == version && version.is_some());
        if !fresh {
            self.access.headings = Some((tab_id, version, v.heading_levels()));
        }
        let levels = self.access.headings.as_ref().map(|h| &h.2);
        let editable = t.editable;
        let mut doc = Node::new(if editable { Role::MultilineTextInput } else { Role::Document });
        doc.set_label(title);
        doc.set_description(trf!("Página {} de {}", t.page + 1, t.pages));
        if !editable {
            doc.set_read_only();
        }
        doc.add_action(Ax::Focus);
        doc.add_action(Ax::ShowContextMenu);
        let lines: Vec<Line> = t.lines.iter().map(|l| Line { text: l.text.clone(), rect: l.rect, newline: l.newline }).collect();
        let runs = text::runs(b, DOC, &lines);
        // Paragraphs: lines up to one that ends with a line break; a heading says its level.
        let mut children = vec![];
        let mut from = 0;
        for (i, l) in t.lines.iter().enumerate() {
            if !l.newline && i + 1 < t.lines.len() {
                continue;
            }
            let level = levels.and_then(|m| m.get(&t.lines[from].para)).copied();
            let mut p = Node::new(if level.is_some() { Role::Heading } else { Role::Paragraph });
            if let Some(n) = level {
                p.set_level(n as usize + 1);
            }
            let r = t.lines[from..=i].iter().fold(t.lines[from].rect, |a, l| union(a, l.rect));
            p.set_bounds(bounds(r));
            p.set_children(runs[from..=i].to_vec());
            let id = b.id(("paragraph", t.page, from));
            children.push(b.add(id, p));
            from = i + 1;
        }
        text::select(&mut doc, &runs, &lines, t.sel);
        doc.set_children(children);
        b.target(DOC, Target::Doc(self.content));
        b.add(DOC, doc);
        Some((DOC, Some(DOC)))
    }

    fn access_calc(&mut self, b: &mut Builder) -> Option<(NodeId, Option<NodeId>)> {
        let tab = self.tabs.get(self.current)?;
        let tab_id = tab.id;
        let View::Sheet(v) = &tab.view else { return None };
        let (h, (r, (f, c))) = (v.sheet()?, v.selection()?);
        let (f, c) = h.merged_at(f, c).map_or((f, c), |m| (m.f0, m.c0));
        let address = format!("{}{}", ::spreadsheet::letters(c), f + 1);
        let shown = v.workbook.visible(&h, f, c);
        let formula = super::super::arrays::shown(&v.workbook, &h, f, c).0;
        let single = r.f0 == r.f1 && r.c0 == r.c1 || h.merged_at(f, c) == Some(r);
        let one = ::spreadsheet::Range { f0: f, c0: c, f1: f, c1: c };
        let cell_rect = v.bbox(h.merged_at(f, c).unwrap_or(one));
        let mut grid = Node::new(Role::Grid);
        grid.set_label(h.name.clone());
        grid.set_description(trf!("Hoja {} de {}", v.idx + 1, v.workbook.sheets.len()));
        grid.set_bounds(bounds(self.content));
        let mut n = Node::new(Role::Cell);
        n.set_label(address.clone());
        n.set_value(shown);
        n.set_row_index(f as usize);
        n.set_column_index(c as usize);
        n.set_row_index_text((f + 1).to_string());
        n.set_column_index_text(::spreadsheet::letters(c));
        n.set_bounds(bounds(cell_rect));
        n.add_action(Ax::Focus);
        n.add_action(Ax::ShowContextMenu);
        n.set_selected(true);
        let mut about = vec![];
        if formula.starts_with('=') {
            about.push(trf!("Fórmula {}", formula));
        }
        if !single {
            about.push(trf!("Selección {}{}:{}{}", ::spreadsheet::letters(r.c0), r.f0 + 1, ::spreadsheet::letters(r.c1), r.f1 + 1));
        }
        if !about.is_empty() {
            n.set_description(about.join(". "));
        }
        // A new node for each cell: moving is a change of focus, which the reader announces.
        let id = b.id(("cell", tab_id, v.idx, f, c));
        b.target(id, Target::Doc(cell_rect));
        b.add(id, n);
        grid.set_children(vec![id]);
        b.target(DOC, Target::Doc(self.content));
        b.add(DOC, grid);
        Some((DOC, Some(id)))
    }

    fn access_slides(&mut self, b: &mut Builder) -> Option<(NodeId, Option<NodeId>)> {
        let tab = self.tabs.get_mut(self.current)?;
        let tab_id = tab.id;
        let View::Slides(v) = &mut tab.view else { return None };
        let (master, s) = (v.master_status(), v.access_slide());
        let mut slide = Node::new(Role::Group);
        let what = if let Some(m) = master { m } else if s.drawing { trf!("Página {} de {}", s.index + 1, s.count) } else { trf!("Diapositiva {} de {}", s.index + 1, s.count) };
        slide.set_label(if s.title.is_empty() { what } else { format!("{what}: {}", s.title) });
        slide.set_bounds(bounds(s.rect));
        slide.add_action(Ax::Focus);
        slide.add_action(Ax::ShowContextMenu);
        // Each slide its own node, so going to another one is announced.
        let slide_id = b.id(("slide", tab_id, s.index));
        let mut focus = slide_id;
        if let Some(f) = s.shape {
            let editing = f.sel.is_some();
            let lines: Vec<Line> = f.lines.iter().enumerate().map(|(i, l)| Line { text: l.0.clone(), rect: f.rect, newline: l.1 && i + 1 < f.lines.len() }).collect();
            let mut n = Node::new(if editing { Role::MultilineTextInput } else if lines.is_empty() { Role::Image } else { Role::Group });
            let name = if f.name.is_empty() { crate::lang::tr("Forma").to_string() } else { f.name.clone() };
            n.set_label(if f.selected > 1 { trf!("{} y {} más", name, f.selected - 1) } else { name });
            n.set_bounds(bounds(f.rect));
            n.set_selected(true);
            n.add_action(Ax::Focus);
            n.add_action(Ax::ShowContextMenu);
            let id = b.id(("shape", tab_id, s.index, f.id));
            if !lines.is_empty() {
                if editing {
                    let runs = text::runs(b, id, &lines);
                    text::select(&mut n, &runs, &lines, f.sel);
                    n.set_children(runs);
                } else {
                    let mut t = Node::new(Role::Label);
                    t.set_value(f.lines.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join("\n"));
                    t.set_bounds(bounds(f.rect));
                    let tid = b.id(("shape text", tab_id, s.index, f.id));
                    n.set_children(vec![b.add(tid, t)]);
                }
            }
            b.target(id, Target::Doc(f.rect));
            b.add(id, n);
            slide.set_children(vec![id]);
            focus = id;
        }
        b.target(slide_id, Target::Doc(s.rect));
        b.add(slide_id, slide);
        Some((slide_id, Some(focus)))
    }
}
