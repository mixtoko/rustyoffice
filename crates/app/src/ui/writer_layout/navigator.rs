//! Navigator (F5): headings, tables, images, comments and bookmarks of the body. It is
//! built once and then changed by blocks, as they are edited.
use super::*;
use crate::word_view::NavChanges;
use document::edit::{Entry, EntryKind};
use std::collections::HashSet;

pub(super) struct Nav {
    pub from: usize,
    entries: Vec<Entry>,
    /// Groups folded: headings, tables, objects, comments, bookmarks and sections.
    folded: [bool; 6],
    tab: u64,
}
const GROUPS: [&str; 6] = ["Títulos", "Tablas", "Imágenes y objetos", "Comentarios", "Marcadores", "Secciones"];

fn group(t: EntryKind) -> usize {
    match t {
        EntryKind::Title(_) => 0,
        EntryKind::Table => 1,
        EntryKind::Image => 2,
        EntryKind::Comment => 3,
        EntryKind::Bookmark => 4,
        EntryKind::Section => 5,
    }
}
enum Row {
    Group(usize, usize),
    Entry(usize),
}

impl App {
    pub(in crate::ui) fn toggle_nav(&mut self) {
        if self.writer_layout.nav.take().is_some() {
            return;
        }
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        self.writer_layout.nav = Some(Nav { from: 0, entries: vec![], folded: [false, true, true, true, true, true], tab: 0 });
    }
    /// Brings the list up to date with what changed since it was last drawn.
    fn refresh_nav(&mut self) {
        let id = self.layout_tab();
        let Some(mut n) = self.writer_layout.nav.take() else { return };
        if let Some(v) = self.vw_layout() {
            let c = if n.tab != id { NavChanges::All } else { v.nav_changes() };
            match c {
                NavChanges::Nothing => {}
                NavChanges::All => n.entries = v.with_editor(|e| e.outline()).unwrap_or_default(),
                NavChanges::Blocks(b) => {
                    for (s, k) in b {
                        if !Self::nav_block(v, &mut n.entries, s, k) {
                            n.entries = v.with_editor(|e| e.outline()).unwrap_or_default();
                            break;
                        }
                    }
                }
            }
            n.tab = id;
        }
        self.writer_layout.nav = Some(n);
    }
    /// Changes the entries of one block. `false` if numbers after it change (rebuild).
    fn nav_block(v: &WordView, entries: &mut Vec<Entry>, s: usize, k: usize) -> bool {
        v.with_editor(|e| {
            let Some((ids, _)) = e.block_outline(s, k, 0, 0) else { return false };
            let Some(first) = ids.iter().find_map(|i| e.order_of(*i)) else { return true };
            let ids: HashSet<u32> = ids.into_iter().collect();
            let a = entries.partition_point(|x| x.order < first);
            let count = |v: &[Entry], t: EntryKind| v.iter().filter(|x| x.kind == t).count();
            let (tables, images) = (count(&entries[..a], EntryKind::Table), count(&entries[..a], EntryKind::Image));
            let Some((_, new_items)) = e.block_outline(s, k, tables, images) else { return false };
            let old: Vec<Entry> = entries.iter().filter(|x| ids.contains(&x.position.p)).cloned().collect();
            if count(&old, EntryKind::Table) != count(&new_items, EntryKind::Table) || count(&old, EntryKind::Image) != count(&new_items, EntryKind::Image) {
                return false;
            }
            entries.retain(|x| !ids.contains(&x.position.p));
            let a = entries.partition_point(|x| x.order < first);
            entries.splice(a..a, new_items);
            true
        })
        .unwrap_or(false)
    }
    fn nav_rows(n: &Nav) -> Vec<Row> {
        let mut v = vec![];
        for g in 0..GROUPS.len() {
            let es: Vec<usize> = n.entries.iter().enumerate().filter(|x| group(x.1.kind) == g).map(|x| x.0).collect();
            if es.is_empty() {
                continue;
            }
            v.push(Row::Group(g, es.len()));
            if !n.folded[g] {
                v.extend(es.into_iter().map(Row::Entry));
            }
        }
        v
    }
    /// The heading the cursor is under.
    fn current_heading(&self, n: &Nav) -> Option<usize> {
        let Some(View::Word(v)) = self.view() else { return None };
        let s = v.cursor_pos()?;
        let o = v.with_editor(|e| e.order_of(s.p)).flatten()?;
        let k = n.entries.partition_point(|x| x.order <= o);
        n.entries[..k].iter().rposition(|x| matches!(x.kind, EntryKind::Title(_)))
    }
    pub(in crate::ui) fn paint_nav(&mut self, o: &mut Vec<Command>, c: Rect, t: &Theme) {
        self.refresh_nav();
        self.panel_header(o, c, "Navegador", Am::Navigator, t);
        let Some(n) = self.writer_layout.nav.take() else { return };
        let current = self.current_heading(&n);
        let mut y = c[1] + 32.;
        o.push(Command::Rect { x: c[0], y, w: c[2], h: 1. / self.e, color: t.line });
        y += 4.;
        let rows = Self::nav_rows(&n);
        if rows.is_empty() {
            self.label(o, "No hay títulos, tablas ni imágenes.", c[0] + 12., y + ROW_H / 2., 12., t.muted, false);
        }
        let fit = ((c[1] + c[3] - y) / ROW_H).floor().max(1.) as usize;
        let from = n.from.min(rows.len().saturating_sub(fit));
        for f in rows.iter().skip(from).take(fit) {
            let r = [c[0] + 2., y, c[2] - 4., ROW_H];
            let over = inside(r, self.mouse.0, self.mouse.1);
            match f {
                Row::Group(g, k) => {
                    if over {
                        o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
                    }
                    let s = format!("{} {} ({k})", if n.folded[*g] { "▸" } else { "▾" }, crate::lang::tr(GROUPS[*g]));
                    self.label(o, &s, c[0] + 8., y + ROW_H / 2., 13., t.muted, false);
                    self.areas.push((r, Action::WriterLayout(Am::Collapse(*g as u8))));
                }
                Row::Entry(i) => {
                    let e = &n.entries[*i];
                    let es = current == Some(*i);
                    if es {
                        o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.active_header });
                    } else if over {
                        o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
                    }
                    let indent = match e.kind {
                        EntryKind::Title(k) => 8. + 12. * k.min(6) as f32,
                        _ => 8.,
                    };
                    let buttons = if es { 102. } else { 0. };
                    self.raw_clipped(o, &e.text, c[0] + 12. + indent, y + ROW_H / 2., c[2] - 20. - indent - buttons, if matches!(e.kind, EntryKind::Title(0)) { SIZE } else { 13. }, t.text);
                    self.areas.push((r, Action::WriterLayout(Am::GoTo(*i as u32))));
                    if es {
                        // Move the whole chapter, or change its level.
                        let mut bx = c[0] + c[2] - 106.;
                        for (s, a) in [("◀", Am::ChapterLevel(true)), ("▶", Am::ChapterLevel(false)), ("▲", Am::Chapter(true)), ("▼", Am::Chapter(false))] {
                            let b = [bx, y + 1., 24., ROW_H - 2.];
                            if inside(b, self.mouse.0, self.mouse.1) {
                                o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.line });
                            }
                            self.label(o, s, b[0] + 12., b[1] + b[3] / 2., 11., t.text, true);
                            self.areas.push((b, Action::WriterLayout(a)));
                            bx += 26.;
                        }
                    }
                }
            }
            y += ROW_H;
        }
        self.writer_layout.nav = Some(Nav { from, ..n });
    }
    pub(in crate::ui) fn nav_cmd(&mut self, a: Am) {
        match a {
            Am::Collapse(g) => {
                if let Some(p) = self.writer_layout.nav.as_mut().and_then(|n| n.folded.get_mut(g as usize)) {
                    *p = !*p;
                }
            }
            Am::GoTo(i) => {
                let Some(s) = self.writer_layout.nav.as_ref().and_then(|n| n.entries.get(i as usize)).map(|e| e.position) else { return };
                if let Some(v) = self.vw_layout() {
                    v.go_to(s);
                }
            }
            Am::Chapter(up) | Am::ChapterLevel(up) => {
                let Some(n) = self.writer_layout.nav.take() else { return };
                let t = self.current_heading(&n).map(|i| n.entries[i].position);
                self.writer_layout.nav = Some(n);
                let Some(t) = t else { return };
                let d = if up { -1 } else { 1 };
                let mark = |v: Option<&mut WordView>| v.and_then(|v| v.editor()).map_or(0, |e| e.step_mark());
                let from = mark(self.vw_layout());
                self.edit_word(|e, s| if a == Am::Chapter(up) { e.move_chapter(s, t.p, d) } else { e.shift_chapter(s, t.p, d) });
                let moved = mark(self.vw_layout()) != from;
                // With tracking, the one that has moved is another paragraph.
                let t = self.vw_layout().and_then(|v| v.cursor_pos()).filter(|_| moved && a == Am::Chapter(up)).unwrap_or(t);
                if moved {
                    // «See clause 2» is no longer true; undoing takes both back.
                    self.edit_with_pages(|e, s, page| e.update_references(s, page));
                    if let Some(e) = self.vw_layout().and_then(|v| v.editor_mut()) {
                        e.merge_since(from);
                    }
                }
                // The cursor stays on the heading that moved.
                if let Some(v) = self.vw_layout() {
                    v.go_to(t);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
impl App {
    pub(super) fn nav_texts(&self) -> Vec<String> {
        self.writer_layout.nav.iter().flat_map(|n| &n.entries).map(|e| e.text.clone()).collect()
    }
}

