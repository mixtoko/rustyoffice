//! The list of tracked changes, in the panel on the right: who, when and what, filtered by author
//! or kind, to go to each one and accept or reject one, those marked or all those shown. It is made
//! once and then only the blocks that change are looked at again.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::ui::writer::short_date;
use document::edit::{ChangeKind, ChangeOf, ListedChange, MAX_LISTED};
use std::collections::HashSet;

/// Height of a change: who and when, and the text below.
const HEIGHT: f32 = 44.;
const KINDS: [(ChangeKind, &str); 4] = [(ChangeKind::Inserted, "Insertado"), (ChangeKind::Deleted, "Eliminado"), (ChangeKind::Moved, "Movido"), (ChangeKind::Format, "Formato")];

type Key = (u32, u32, u8);
#[derive(Default)]
pub(super) struct Panel {
    pub from: usize,
    list: Vec<ListedChange>,
    /// Which of the list pass the filters.
    shown: Vec<u32>,
    marked: HashSet<Key>,
    author: Option<String>,
    kind: Option<ChangeKind>,
    /// The one gone to last.
    here: Option<Key>,
    tab: u64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum ChangeOp {
    Toggle,
    /// These, by their place in the list.
    GoTo(u32),
    Mark(u32),
    One(u32, bool),
    /// Accepts or rejects those marked or, without any, all that are shown.
    Decide(bool),
    MarkAll,
    AuthorMenu,
    /// 0 is everybody.
    Author(u16),
    KindMenu,
    Kind(u8),
}
const fn order(c: ChangeOp) -> Action {
    Action::WriterLayout(Am::Changes(c))
}

impl Panel {
    fn filter(&mut self) {
        let passes = |c: &ListedChange| self.author.as_ref().is_none_or(|a| *a == c.author) && self.kind.is_none_or(|k| k == c.kind);
        self.shown = self.list.iter().enumerate().filter(|x| passes(x.1)).map(|x| x.0 as u32).collect();
    }
    fn authors(&self) -> Vec<String> {
        let mut v: Vec<String> = self.list.iter().map(|c| &c.author).collect::<HashSet<_>>().into_iter().cloned().collect();
        v.light_sort();
        v.truncate(u16::MAX as usize - 1);
        v
    }
    /// Marked and seen: what a filter hides is never decided on.
    fn chosen(&self) -> Vec<ListedChange> {
        let shown = || self.shown.iter().filter_map(|i| self.list.get(*i as usize));
        let v: Vec<ListedChange> = shown().filter(|c| self.marked.contains(&c.key())).cloned().collect();
        if v.is_empty() { shown().cloned().collect() } else { v }
    }
}
fn kind_name(k: ChangeKind) -> &'static str {
    KINDS.iter().find(|x| x.0 == k).map_or("", |x| x.1)
}
fn author_name(a: &str) -> String {
    if a.is_empty() { crate::lang::tr("Sin autor").to_string() } else { a.to_string() }
}

impl App {
    pub(in crate::ui) fn change_list_option(&self) -> bar::Choice {
        op(format!("{}{}", if self.writer_layout.changes.is_some() { "✓ " } else { "" }, crate::lang::tr("Lista de cambios")), "", order(ChangeOp::Toggle))
    }
    fn refresh_changes(&mut self) {
        let id = self.layout_tab();
        let Some(mut p) = self.writer_layout.changes.take() else { return };
        if let Some(v) = self.vw_layout() {
            if p.tab != id {
                p = Panel { tab: id, ..Default::default() };
                v.review_again();
            }
            let mut again = false;
            match v.review_news() {
                Some(b) if b.is_empty() => {}
                Some(b) => {
                    again = true;
                    if !b.into_iter().all(|(s, k)| Self::block_of_changes(v, &mut p.list, s, k)) {
                        p.list = v.with_editor(|e| e.list_changes()).unwrap_or_default();
                    }
                }
                None => {
                    again = true;
                    p.list = v.with_editor(|e| e.list_changes()).unwrap_or_default();
                }
            }
            if again {
                if !p.marked.is_empty() {
                    let all: HashSet<Key> = p.list.iter().map(|c| c.key()).collect();
                    p.marked.retain(|k| all.contains(k));
                }
                // Nobody would know why the list is empty.
                if p.author.as_ref().is_some_and(|a| !p.list.iter().any(|c| c.author == *a)) {
                    p.author = None;
                }
                p.filter();
            }
        }
        self.writer_layout.changes = Some(p);
    }
    /// Puts the changes of one block in the list. `false` if it has to be made again.
    fn block_of_changes(v: &WordView, list: &mut Vec<ListedChange>, s: usize, k: usize) -> bool {
        v.with_editor(|e| {
            let Some((ids, new)) = e.block_changes(s, k) else { return false };
            if list.is_empty() && new.is_empty() {
                return true;
            }
            let ids: HashSet<u32> = ids.into_iter().collect();
            // Without order, it is a paragraph that is no longer there.
            list.retain(|c| !ids.contains(&c.paragraph()) && e.order_of(c.paragraph()).is_some());
            if let Some(first) = new.first().and_then(|c| e.order_of(c.paragraph())) {
                let at = list.partition_point(|c| e.order_of(c.paragraph()).is_some_and(|o| o < first));
                list.splice(at..at, new);
                list.truncate(MAX_LISTED);
            }
            true
        })
        .unwrap_or(false)
    }
    pub(super) fn paint_changes(&mut self, o: &mut Vec<Command>, c: Rect, t: &Theme) {
        self.refresh_changes();
        self.panel_header(o, c, "Cambios registrados", Am::Changes(ChangeOp::Toggle), t);
        let Some(p) = self.writer_layout.changes.take() else { return };
        let x = c[0] + 6.;
        let mut y = c[1] + 32.;
        let author = match &p.author {
            Some(a) => trf!("Autor: {} ▾", author_name(a)),
            None => crate::lang::tr("Autor: todos ▾").to_string(),
        };
        let kind = match p.kind {
            Some(k) => trf!("Tipo: {} ▾", crate::lang::tr(kind_name(k))),
            None => crate::lang::tr("Tipo: todos ▾").to_string(),
        };
        for (s, a) in [(author, ChangeOp::AuthorMenu), (kind, ChangeOp::KindMenu)] {
            let r = [x, y, c[2] - 12., 24.];
            if inside(r, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
            }
            self.raw_clipped(o, &s, x + 10., y + 12., r[2] - 20., SIZE, t.text);
            self.areas.push((r, order(a)));
            y += 25.;
        }
        let marked = p.shown.iter().filter(|i| p.list.get(**i as usize).is_some_and(|c| p.marked.contains(&c.key()))).count();
        if !p.shown.is_empty() {
            let (yes, no) = if marked > 0 { (trf!("Aceptar {}", marked), trf!("Rechazar {}", marked)) } else { (crate::lang::tr("Aceptar todos").to_string(), crate::lang::tr("Rechazar todos").to_string()) };
            let w = self.button(o, &yes, x, y, 26., order(ChangeOp::Decide(true)), t);
            self.button(o, &no, x + w + 4., y, 26., order(ChangeOp::Decide(false)), t);
            y += 28.;
            let all = marked == p.shown.len();
            self.change_box(o, [x, y, 24., 20.], all, order(ChangeOp::MarkAll), t);
            let many = if p.list.len() >= MAX_LISTED { "+" } else { "" };
            let s = if p.shown.len() == p.list.len() { if p.list.len() == 1 { crate::lang::tr("1 cambio").into() } else { trf!("{} cambios", format!("{}{many}", p.list.len())) } } else { trf!("{} de {} cambios", p.shown.len(), format!("{}{many}", p.list.len())) };
            self.raw_label(o, &s, x + 26., y + 10., 12., t.muted, false);
            y += 24.;
        } else {
            self.label(o, if p.list.is_empty() { "No hay cambios registrados" } else { "Ningún cambio es de esos" }, x + 10., y + 14., 12., t.muted, false);
            y += 28.;
        }
        o.push(Command::Rect { x: c[0], y, w: c[2], h: 1. / self.e, color: t.line });
        y += 1.;
        let fit = ((c[1] + c[3] - y) / HEIGHT).floor().max(1.) as usize;
        let from = p.from.min(p.shown.len().saturating_sub(fit));
        for i in p.shown.iter().skip(from).take(fit) {
            let Some(ch) = p.list.get(*i as usize) else { continue };
            let r = [c[0] + 2., y, c[2] - 4., HEIGHT];
            let over = inside(r, self.mouse.0, self.mouse.1);
            if p.here == Some(ch.key()) {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.active_header });
            } else if over {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
            }
            o.push(Command::Rect { x: r[0], y: r[1] + 4., w: 3., h: r[3] - 8., color: layout::author_color(&ch.author) });
            self.areas.push((r, order(ChangeOp::GoTo(*i))));
            self.change_box(o, [x, y + 2., 24., 20.], p.marked.contains(&ch.key()), order(ChangeOp::Mark(*i)), t);
            let buttons = if over { 50. } else { 0. };
            let date = short_date(&ch.date);
            let who = author_name(&ch.author);
            let s = match (date.is_empty(), ch.date.get(11..16)) {
                (true, _) => who,
                (_, Some(h)) => format!("{who} · {date} {h}"),
                _ => format!("{who} · {date}"),
            };
            self.raw_clipped(o, &s, x + 26., y + 12., c[2] - 42. - buttons, 12., t.muted);
            let what = crate::lang::tr(kind_name(ch.kind));
            let text = match (&ch.text[..], ch.of) {
                (s, ChangeOf::Row) => trf!("{} (fila): {}", what, s),
                (s, ChangeOf::Column) => trf!("{} (columna): {}", what, s),
                (_, ChangeOf::Table) => trf!("{} (tabla)", what),
                ("", _) => format!("{what}: ¶"),
                (s, _) => format!("{what}: {s}"),
            };
            self.raw_clipped(o, &text, x + 26., y + 30., c[2] - 42., 13., t.text);
            if over {
                let mut bx = c[0] + c[2] - 54.;
                for (s, yes) in [("✓", true), ("×", false)] {
                    let b = [bx, y + 2., 22., 20.];
                    if inside(b, self.mouse.0, self.mouse.1) {
                        o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: t.line });
                    }
                    self.raw_label(o, s, b[0] + 11., b[1] + 10., SIZE, t.text, true);
                    self.areas.push((b, order(ChangeOp::One(*i, yes))));
                    bx += 24.;
                }
            }
            y += HEIGHT;
        }
        self.writer_layout.changes = Some(Panel { from, ..p });
    }
    pub(in crate::ui) fn change_box(&mut self, o: &mut Vec<Command>, r: Rect, on: bool, a: Action, t: &Theme) {
        let (x, y) = (r[0] + r[2] / 2. - 6., r[1] + r[3] / 2. - 6.);
        o.push(Command::Rect { x, y, w: 12., h: 12., color: if on { t.accent } else { t.muted } });
        if !on {
            o.push(Command::Rect { x: x + 1., y: y + 1., w: 10., h: 10., color: t.background });
        } else {
            self.raw_label(o, "✓", x + 6., y + 6., 10., t.background, true);
        }
        self.areas.push((r, a));
    }
    pub(super) fn changes_cmd(&mut self, c: ChangeOp) {
        if c == ChangeOp::Toggle {
            if self.writer_layout.changes.take().is_some() {
                return;
            }
            if let Err(e) = self.prepare_word() {
                return self.notify(e);
            }
            self.writer_layout.close_right_panel();
            self.writer_layout.changes = Some(Panel::default());
            return self.refresh_changes();
        }
        // The orders name places of the list that was painted.
        let id = self.layout_tab();
        let Some(p) = self.writer_layout.changes.as_mut().filter(|p| p.tab == id) else { return };
        let menu = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s));
        match c {
            ChangeOp::Toggle => {}
            ChangeOp::Mark(i) => {
                if let Some(k) = p.list.get(i as usize).map(|c| c.key()) {
                    if !p.marked.remove(&k) {
                        p.marked.insert(k);
                    }
                }
            }
            ChangeOp::MarkAll => {
                let keys: Vec<Key> = p.shown.iter().filter_map(|i| p.list.get(*i as usize)).map(|c| c.key()).collect();
                if keys.iter().all(|k| p.marked.contains(k)) {
                    p.marked.clear();
                } else {
                    p.marked = keys.into_iter().collect();
                }
            }
            ChangeOp::GoTo(i) => {
                let Some((k, s)) = p.list.get(i as usize).map(|c| (c.key(), c.sel)) else { return };
                p.here = Some(k);
                if let Some(v) = self.vw_layout() {
                    v.go_to_pos(s);
                }
            }
            ChangeOp::One(i, accept) => {
                let Some(ch) = p.list.get(i as usize).cloned() else { return };
                self.edit_word(|e, s| e.resolve_changes(s, &[ch], accept));
            }
            ChangeOp::Decide(accept) => {
                let v = p.chosen();
                if v.is_empty() {
                    return;
                }
                // Everything there is: the whole document in one pass, also what the list left out.
                let all = v.len() == p.list.len();
                p.marked.clear();
                self.edit_in_background(|e, s| if all { e.resolve_all_changes(s, accept) } else { e.resolve_changes(s, &v, accept) });
            }
            ChangeOp::AuthorMenu => {
                let mut v = vec![op(menu(p.author.is_none(), crate::lang::tr("Todos los autores")), "", order(ChangeOp::Author(0)))];
                v.extend(p.authors().iter().enumerate().map(|(i, a)| op(menu(p.author.as_ref() == Some(a), &author_name(a)), "", order(ChangeOp::Author(i as u16 + 1)))));
                self.open_menu(self.mouse.0, self.mouse.1, v);
            }
            ChangeOp::Author(i) => {
                p.author = (i as usize).checked_sub(1).and_then(|i| p.authors().get(i).cloned());
                p.from = 0;
                p.filter();
            }
            ChangeOp::KindMenu => {
                let mut v = vec![op(menu(p.kind.is_none(), crate::lang::tr("Todos los tipos")), "", order(ChangeOp::Kind(0)))];
                v.extend(KINDS.iter().enumerate().map(|(i, k)| op(menu(p.kind == Some(k.0), crate::lang::tr(k.1)), "", order(ChangeOp::Kind(i as u8 + 1)))));
                self.open_menu(self.mouse.0, self.mouse.1, v);
            }
            ChangeOp::Kind(i) => {
                p.kind = (i as usize).checked_sub(1).and_then(|i| KINDS.get(i)).map(|k| k.0);
                p.from = 0;
                p.filter();
            }
        }
    }
}

#[cfg(test)]
impl App {
    pub(super) fn change_texts(&self) -> Vec<String> {
        self.writer_layout.changes.iter().flat_map(|p| p.shown.iter().map(|i| &p.list[*i as usize])).map(|c| format!("{}:{}:{}", c.author, kind_name(c.kind), c.text)).collect()
    }
}
