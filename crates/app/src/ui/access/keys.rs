//! The window without a mouse, as in LibreOffice: F6 and Shift+F6 go round the tabs, the bars,
//! the formula bar, the panels, the status bar and the document; inside a bar the arrows (and Tab) go from
//! button to button, Enter or Space presses it and Esc goes back to the document; Shift+F10 and
//! the Menu key open the context menu where the cursor is. The button with the keyboard is
//! outlined.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Pane {
    Tabs,
    Top,
    Format,
    Formula,
    /// The properties beside a slide, which keep the keyboard themselves.
    Side,
    /// Whatever else is beside the document: styles, index, changes, objects…
    Panel,
    Footer,
}
const ORDER: [Pane; 7] = [Pane::Tabs, Pane::Top, Pane::Format, Pane::Formula, Pane::Side, Pane::Panel, Pane::Footer];

impl App {
    /// Something on top takes the keys: a menu, a question, a dialog or a panel.
    pub(in crate::ui) fn modal(&self) -> bool {
        self.menu.is_some() || self.covered()
    }
    /// The same without the menus, whose bar does answer to the mouse.
    pub(in crate::ui) fn covered(&self) -> bool {
        self.prompt.is_some()
            || self.dialog.is_some()
            || self.imp.dialog.is_some()
            || self.common.dialog.is_some()
            || self.writer.dialog.is_some()
            || self.writer_layout.dialog.is_some()
            || self.equation.is_some()
            || self.data.opened()
            || self.herr.special_chars.is_some()
            || self.filter.is_some()
            || self.show.is_some()
            || self.shared.open()
    }
    /// The buttons of a bar as painted last, from left to right.
    fn pane_items(&self, p: Pane) -> Vec<(Rect, Action)> {
        if self.is_full() {
            return vec![];
        }
        let top = TAB_HEIGHT + BAR_HEIGHT;
        let format_end = top + self.format_height();
        let formula_end = format_end + self.formula_height();
        let whole = self.whole();
        let footer = whole[1] + whole[3] + SCROLLBAR_WIDTH;
        let (y0, y1) = match p {
            Pane::Tabs => (0., TAB_HEIGHT),
            Pane::Top => (TAB_HEIGHT, top),
            Pane::Format => (top, format_end),
            Pane::Formula => (format_end, formula_end),
            Pane::Side => return vec![],
            Pane::Panel => return self.panel_items(),
            Pane::Footer if self.tabs.is_empty() => return vec![],
            Pane::Footer => (footer, f32::MAX),
        };
        if p == Pane::Format && self.ribbon_flies() {
            return self.flying_items();
        }
        // Only what is under no backdrop: the window's own bars.
        let end = self.areas.iter().position(|z| z.0[0] <= 0. && z.0[1] <= 0. && z.0[2] >= whole[2] && z.0[3] >= whole[1] + whole[3]).unwrap_or(self.areas.len());
        let mut v: Vec<(Rect, Action)> = vec![];
        for &(r, a) in &self.areas[..end] {
            let y = r[1] + r[3] / 2.;
            if y >= y0 && y < y1 && !ignored(a) && !v.iter().any(|x| x.1 == a) {
                v.push((r, a));
            }
        }
        v.light_sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        v
    }
    /// The area under all that a panel over or beside the document has: F6 goes to what is painted on it from here on.
    pub(in crate::ui) fn panel(&mut self, c: Rect, a: Action) {
        self.access.panels.push(self.areas.len());
        self.areas.push((c, a));
    }
    fn panels(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        self.access.panels.iter().filter_map(|&i| Some((i, self.areas.get(i)?.0)))
    }
    /// What there is in the panels, from top to bottom; the cross of each one, after the rest.
    fn panel_items(&self) -> Vec<(Rect, Action)> {
        let mut v: Vec<(Rect, Action)> = vec![];
        for (i, c) in self.panels() {
            let mut own: Vec<(Rect, Action)> = vec![];
            for &(r, a) in &self.areas[i + 1..] {
                let (x, y) = centre(r);
                if crate::inside(c, x, y) && r[2] * r[3] < c[2] * c[3] && !ignored(a) && !matches!(a, Action::Side(_)) && !own.iter().chain(&v).any(|x| x.1 == a) {
                    own.push((r, a));
                }
            }
            own.light_sort_by(|a, b| ((centre(a.0).1 / 8.) as i32, a.0[0]).partial_cmp(&((centre(b.0).1 / 8.) as i32, b.0[0])).unwrap_or(std::cmp::Ordering::Equal));
            if own.first().is_some_and(|x| x.0[1] < c[1] + 8. && x.0[0] + 40. > c[0] + c[2]) {
                own.rotate_left(1);
            }
            v.extend(own);
        }
        v
    }
    /// The keyboard goes to a button or a field of a pane; one of the fields has what is typed only while it is there.
    fn go_to_pane(&mut self, to: Option<(Pane, Action)>) {
        let field = match to {
            Some((Pane::Panel, Action::TextField(f))) => Some(f),
            _ => None,
        };
        if field.is_none() && self.typed_in().is_some() {
            self.focus = None;
        }
        if field.is_some() && field != self.focus && self.confirm_cell(0, 0) {
            self.focus = field;
        }
        self.access.pane = to;
    }
    /// An order done from a pane has put the keyboard in a field: the pane is that of the field.
    fn follow_field(&mut self) {
        if let Some(f) = self.typed_in().filter(|_| self.access.pane.is_some()) {
            self.access.pane = Some((Pane::Panel, Action::TextField(f)));
        }
    }
    /// The field of a panel that has what is typed.
    fn typed_in(&self) -> Option<FieldId> {
        self.focus.filter(|f| matches!(f, FieldId::Search | FieldId::ReplaceField | FieldId::Merge))
    }
    /// F6 forwards (or backwards): the next bar with buttons, and after the last, the document.
    fn next_pane(&mut self, back: bool) {
        let n = ORDER.len() as i32;
        let inside = self.in_side_panel();
        self.side_leave();
        let field = self.access.pane.is_none() && self.typed_in().is_some();
        let mut i = match self.access.pane {
            None if field => ORDER.iter().position(|x| *x == Pane::Panel).map_or(-1, |i| i as i32),
            None if inside => ORDER.iter().position(|x| *x == Pane::Side).map_or(-1, |i| i as i32),
            Some((p, _)) => ORDER.iter().position(|x| *x == p).map_or(-1, |i| i as i32),
            None if back => n,
            None => -1,
        };
        loop {
            i += if back { -1 } else { 1 };
            if i < 0 || i >= n {
                self.go_to_pane(None);
                return;
            }
            let p = ORDER[i as usize];
            if p == Pane::Side && self.side_enter(back) {
                self.access.pane = None;
                return;
            }
            if let Some(&(_, a)) = self.pane_items(p).first() {
                self.go_to_pane(Some((p, a)));
                return;
            }
        }
    }
    /// Keys for the bars and the context menu; `None` when they are not for them.
    pub(in crate::ui) fn access_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if self.modal() {
            return None;
        }
        if k == Key::ContextMenu || k == Key::F10 && m.shift && !m.ctrl && !m.alt {
            return Some(self.keyboard_context_menu());
        }
        if k == Key::F6 && !m.alt {
            if m.ctrl {
                self.access.pane = None;
            } else if !self.key_to_pane(m.shift) {
                let bars = self.access.pane.is_some();
                self.next_pane(m.shift);
                if bars && self.access.pane.is_none() {
                    self.first_pane(m.shift);
                }
            }
            return Some(None);
        }
        self.follow_field();
        let (p, a) = self.access.pane?;
        if p == Pane::Panel && matches!(a, Action::TextField(_)) {
            self.go_to_pane(Some((p, a)));
        }
        if m.ctrl || m.alt {
            // Shortcuts still work; the keyboard goes back to the document.
            self.access.pane = None;
            return None;
        }
        let v = self.pane_items(p);
        if v.is_empty() {
            self.access.pane = None;
            return None;
        }
        let i = v.iter().position(|x| x.1 == a).unwrap_or(0);
        let n = v.len();
        let go = |i: usize| Some((p, v[i].1));
        if p == Pane::Panel {
            let typing = matches!(a, Action::TextField(f) if self.focus == Some(f));
            let to = match k {
                Key::Tab if m.shift => i + n - 1,
                Key::Up => i + n - 1,
                Key::Tab | Key::Down if typing || k == Key::Tab || !opens_menu(a) => i + 1,
                Key::Esc if typing => {
                    self.access.pane = None;
                    return None;
                }
                // What is typed is for the field.
                _ if typing => return None,
                Key::Right => i + 1,
                Key::Left => i + n - 1,
                Key::Home => 0,
                Key::End => n - 1,
                _ => usize::MAX,
            };
            if to != usize::MAX {
                self.go_to_pane(go(to % n));
                return Some(None);
            }
        }
        // The ribbon has its tabs over its buttons, and these in rows.
        if self.has_ribbon() && (k == Key::Up || k == Key::Down && !opens_menu(v[i].1)) && matches!(p, Pane::Top | Pane::Format) {
            let next = if p == Pane::Format { beside(&v, i, k == Key::Down) } else { None };
            self.access.pane = match (next, p, k) {
                (Some(j), ..) => go(j),
                (None, Pane::Top, Key::Down) => self.pane_items(Pane::Format).first().map(|x| (Pane::Format, x.1)).or(go(i)),
                (None, Pane::Format, Key::Up) => Some((Pane::Top, self.ribbon_tab_action())),
                _ => go(i),
            };
            return Some(None);
        }
        match k {
            Key::Right | Key::Down if k == Key::Right || !opens_menu(a) => self.access.pane = go((i + 1) % n),
            Key::Tab if !m.shift => self.access.pane = go((i + 1) % n),
            Key::Left | Key::Up => self.access.pane = go((i + n - 1) % n),
            Key::Tab => self.access.pane = go((i + n - 1) % n),
            Key::Home => self.access.pane = go(0),
            Key::End => self.access.pane = go(n - 1),
            Key::Esc => self.access.pane = None,
            // What a long list does not show.
            Key::PageUp | Key::PageDown if p == Pane::Panel => {
                let (x, y) = centre(v[i].0);
                self.move_to(x, y);
                self.wheel(0., if k == Key::PageUp { -200. } else { 200. }, Mods::default());
            }
            Key::Enter | Key::Char(' ') | Key::Down => {
                let (x, y) = centre(v[i].0);
                self.move_to(x, y);
                let r = self.press(x, y, Mods::default(), 1).or(self.release(x, y));
                // A menu that opens has its first entry ready for the arrows.
                self.first_entry();
                return Some(r);
            }
            _ => {}
        }
        Some(None)
    }
    /// Where the cursor is: the text cursor, the active cell, the selected shape.
    pub(in crate::ui) fn keyboard_point(&mut self) -> (f32, f32) {
        let c = self.content;
        let middle = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        let inside = |p: (f32, f32)| if crate::inside(c, p.0, p.1) { p } else { middle };
        match self.tabs.get_mut(self.current).map(|t| &mut t.view) {
            Some(View::Word(v)) => inside(v.access_text().and_then(|t| t.caret).unwrap_or(middle)),
            Some(View::Sheet(v)) => {
                let Some((_, (f, k))) = v.selection() else { return middle };
                inside(centre(v.bbox(::spreadsheet::Range { f0: f, c0: k, f1: f, c1: k })))
            }
            Some(View::Slides(v)) => {
                if let Some(b) = v.chosen_text_box() {
                    return inside((b[0] + b[2], b[1] + b[3] / 2.));
                }
                let s = v.access_slide();
                inside(centre(s.shape.map_or(s.rect, |f| f.rect)))
            }
            _ => middle,
        }
    }
    /// Shift+F10 or the Menu key: the context menu there, with its first entry ready.
    fn keyboard_context_menu(&mut self) -> Option<WindowCommand> {
        // On the button that the keyboard is on, if it is in a bar.
        let button = self.access.pane.take().and_then(|(p, a)| self.pane_items(p).into_iter().find(|x| x.1 == a)).map(|x| centre(x.0));
        let (x, y) = button.unwrap_or_else(|| self.keyboard_point());
        self.right_click(x, y);
        if let Some(m) = &mut self.menu {
            if let bar::List::Options(o) = &m.what {
                m.which = o.iter().position(|x| x.order.is_some());
            }
        }
        None
    }
    /// The button with the keyboard, outlined so that it is seen.
    pub(in crate::ui) fn paint_access(&mut self, o: &mut Vec<Command>, t: &Theme) {
        self.follow_field();
        let Some((p, a)) = self.access.pane else { return };
        if self.modal() {
            return;
        }
        let v = self.pane_items(p);
        let Some(&(r, a)) = v.iter().find(|x| x.1 == a).or(v.first()) else {
            self.access.pane = None;
            return;
        };
        self.access.pane = Some((p, a));
        o.extend(render::frame(r[0] - 1., r[1] - 1., r[2] + 2., r[3] + 2., 2., t.accent));
    }
}
/// The nearest of `v` over the one at `i`, or under it.
fn beside(v: &[(Rect, Action)], i: usize, down: bool) -> Option<usize> {
    let (x, y) = centre(v[i].0);
    let far = |r: Rect| {
        let (a, b) = centre(r);
        let along = if down { b - y } else { y - b };
        let across = (a - x).abs();
        (along > 8. && across < 60.).then_some(along + across)
    };
    (0..v.len()).filter_map(|j| Some((j, far(v[j].0)?))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}
