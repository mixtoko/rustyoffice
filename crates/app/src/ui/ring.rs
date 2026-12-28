//! The keyboard in the panels that do not have a control in focus of their own (`dialog` does): Tab goes
//! through what is painted over the last one that covers the window, in that order, and Space presses it.
use super::*;

/// Which panel is in front.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Front {
    Data,
    Filter,
    Equation,
    Characters,
    Print,
    /// Preferences, templates and recovery.
    Common,
    /// Of colours; the one of fonts and sizes is a field and its list.
    Colors,
}
/// Something that is not a field and has the keyboard.
pub(super) struct Ring(Front, Action);

/// A stop of Tab.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Stop {
    Field(Action),
    /// A list whose rows are gone through by the keys of its panel.
    List(Action),
    Press(Action),
}
impl Stop {
    fn action(self) -> Action {
        let (Stop::Field(a) | Stop::List(a) | Stop::Press(a)) = self;
        a
    }
}
/// The rows of the same list are the same stop: what an action is without its numbers.
pub(super) fn kind(a: Action) -> String {
    let mut s = format!("{a:?}");
    if let Some(i) = s.find(|c: char| c.is_ascii_digit() || matches!(c, '\'' | '"' | '-')) {
        s.truncate(i);
    }
    s
}
/// The rows that the arrows go through in its panel, once it has the keyboard.
fn own_list(a: Action) -> bool {
    use data::DataAction as Da;
    matches!(a, Action::Data(Da::DField(_) | Da::DItem(Some(_)) | Da::SColumn(_) | Da::CsvKind(_)) | Action::Herr(tools::Hr::Character(_)) | Action::Common(common::Op::Builtin(_) | common::Op::Own(_)))
}
/// Options, that Enter does not change: it accepts the panel.
fn option(a: Action) -> bool {
    use common::Op;
    use data::DataAction as Da;
    if let Action::Common(o) = a {
        return matches!(o, Op::PrefAuto | Op::PrefsCheck | Op::PrefsCapitals | Op::PrefsNumbers | Op::PrefsAutocorrect | Op::PrefsMini | Op::PrefsTheme(_) | Op::PrefsContrast | Op::PrefsRibbon(_) | Op::PrefsBackup | Op::PrefsPrivate | Op::PrefsUpdates | Op::PrefEnglish | Op::PrefR1c1 | Op::PrefExtend | Op::PrefsTab(_));
    }
    matches!(a, Action::Data(Da::SOption(_) | Da::DOption(_) | Da::CsvSep(_) | Da::CsvOption(_) | Da::DItem(_)) | Action::FilterMark(_) | Action::FilterDates(super::filter_tree::DateOp::Mark(_)))
}
/// From this many, those of a kind in a row are one stop, with the arrows inside.
const MANY: usize = 5;

impl App {
    fn ring_front(&self) -> Option<Front> {
        if self.prompt.is_some() || self.menu.is_some() {
            return None;
        }
        if let Some(p) = &self.picker.open {
            return p.is_of_colors().then_some(Front::Colors);
        }
        if self.herr.special_chars.is_some() {
            return Some(Front::Characters);
        }
        if self.imp.dialog.is_some() {
            return Some(Front::Print);
        }
        if self.common.dialog.is_some() {
            return Some(Front::Common);
        }
        if self.dialog.is_some() || self.shared.open() {
            return None;
        }
        if self.equation.is_some() {
            return Some(Front::Equation);
        }
        if self.writer.dialog.is_some() || self.shown_form().is_some() {
            return None;
        }
        if self.data.opened() {
            return Some(Front::Data);
        }
        self.filter.is_some().then_some(Front::Filter)
    }
    /// What there is to press in the panel in front, in the order it is painted; the last one of those
    /// that do the same.
    fn ring_items(&self, f: Front) -> Vec<(Rect, Stop)> {
        let size = |r: Rect| r[2] * r[3];
        let window = self.areas.iter().map(|z| size(z.0)).fold(0., f32::max);
        let Some(from) = self.areas.iter().rposition(|z| size(z.0) >= window) else { return vec![] };
        let mut v: Vec<(Rect, Stop)> = vec![];
        for &(r, a) in &self.areas[from + 1..] {
            use data::DataAction as Da;
            let stop = match a {
                Action::Data(Da::Focus(u8::MAX)) | Action::PrintDialog(print::Press::Nothing) | // The spectrum is for the mouse: with the keyboard, the number is typed.
                Action::Picker(picker::Op::Nothing | picker::Op::Spectrum) | Action::Herr(tools::Hr::Nothing) => continue,
                // The rows of printing have their own keys: here, what is out of them.
                Action::PrintDialog(p) if !matches!(p, print::Press::Accept | print::Press::Visor | print::Press::Cancel) => continue,
                Action::TextField(_) if f == Front::Print => continue,
                Action::TextField(FieldId::Data(i)) => Stop::Field(Action::Data(Da::Focus(i))),
                Action::TextField(_) | Action::Data(Da::Focus(_)) => Stop::Field(a),
                _ if own_list(a) => Stop::List(a),
                _ => Stop::Press(a),
            };
            v.retain(|x| x.1 != stop);
            v.push((r, stop));
        }
        v
    }
    /// Those that Tab stops at: the first of each list.
    fn ring_stops(items: &[(Rect, Stop)]) -> Vec<Stop> {
        let mut v: Vec<Stop> = vec![];
        let mut i = 0;
        while i < items.len() {
            let s = items[i].1;
            let k = kind(s.action());
            let n = items[i..].iter().take_while(|x| kind(x.1.action()) == k).count();
            let one = matches!(s, Stop::List(_)) || matches!(s, Stop::Press(_)) && n >= MANY;
            v.extend(items[i..].iter().take(if one { 1 } else { n }).map(|x| x.1));
            i += n;
        }
        v
    }
    /// Keys of what is not a field in the panel in front; `None` if they are for the panel.
    pub(super) fn ring_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        let f = self.ring_front()?;
        let items = self.ring_items(f);
        let at = self.ring.as_ref().filter(|r| r.0 == f).map(|r| r.1).filter(|a| items.iter().any(|x| x.1.action() == *a));
        if k == Key::Tab && !m.ctrl {
            return self.ring_tab(f, &items, at, m.shift);
        }
        // The next tab, wherever the keyboard is.
        if f == Front::Common && m.ctrl && matches!(k, Key::PageUp | Key::PageDown | Key::Tab) {
            return None;
        }
        let a = at?;
        if own_list(a) {
            if f == Front::Characters && matches!(k, Key::Left | Key::Right) {
                return Some(self.special_chars_key(k, Mods { ctrl: true, ..m }, None).flatten());
            }
            return None;
        }
        // The arrows, through those of its kind.
        if let Key::Up | Key::Down | Key::Left | Key::Right = k {
            let i = items.iter().position(|x| x.1.action() == a)?;
            let same: Vec<&(Rect, Stop)> = items.iter().filter(|x| kind(x.1.action()) == kind(a)).collect();
            if same.len() < MANY {
                return Some(None);
            }
            let to = beside(items[i].0, k, &same);
            return match to {
                // A tab is seen as soon as it is reached.
                Some(a @ Action::Common(common::Op::PrefsTab(_))) => {
                    let r = self.make(a);
                    self.ring = Some(Ring(f, a));
                    Some(r)
                }
                Some(a) => {
                    self.ring = Some(Ring(f, a));
                    Some(None)
                }
                // At the end of what is seen of a list, it moves.
                None if f == Front::Filter => None,
                None => Some(None),
            };
        }
        match k {
            Key::Esc => {
                self.ring = None;
                None
            }
            Key::Enter if option(a) => None,
            Key::Enter | Key::Char(' ') => {
                let r = self.make(a);
                self.first_entry();
                Some(r)
            }
            _ => Some(None),
        }
    }
    fn ring_tab(&mut self, f: Front, items: &[(Rect, Stop)], at: Option<Action>, back: bool) -> Option<Option<WindowCommand>> {
        let stops = Self::ring_stops(items);
        let n = stops.len();
        let kind_of = |a: Action| stops.iter().position(|s| s.action() == a).or_else(|| stops.iter().position(|s| kind(s.action()) == kind(a)));
        let now = match at {
            Some(a) => kind_of(a),
            // Before its first row and after its last one.
            None if f == Front::Print && !self.print_ends(back) => return None,
            None => self.ring_field(f).and_then(kind_of),
        };
        // The rows of printing and the field to look for characters are not among the stops.
        let outside = matches!(f, Front::Print | Front::Characters);
        let to = match (now, back) {
            (Some(i), false) if i + 1 == n && outside => None,
            (Some(0), true) if outside => None,
            (Some(i), _) => Some((i + if back { n - 1 } else { 1 }) % n),
            (None, _) => (n > 0).then_some(if back { n - 1 } else { 0 }),
        };
        let Some(s) = to.map(|i| stops[i]) else {
            self.ring = None;
            self.print_from_the(back);
            return Some(None);
        };
        // Of the tabs, the one that is seen.
        let s = match (s, &self.common.dialog) {
            (Stop::Press(Action::Common(common::Op::PrefsTab(_))), Some(common::Dialog::Preferences(p))) => Stop::Press(Action::Common(common::Op::PrefsTab(p.tab))),
            _ => s,
        };
        self.ring = None;
        match s {
            Stop::Field(a) => {
                if let Action::Data(_) = a {
                    self.make(a);
                }
            }
            Stop::List(a) | Stop::Press(a) => {
                if f == Front::Data {
                    self.make(Action::Data(data::DataAction::Focus(u8::MAX)));
                }
                self.ring = Some(Ring(f, a));
            }
        }
        Some(None)
    }
    /// The keyboard goes to something of the panel in front.
    pub(super) fn ring_to(&mut self, a: Action) {
        if let Some(f) = self.ring_front() {
            self.ring = Some(Ring(f, a));
        }
    }
    /// The field with the keyboard in the panel in front.
    fn ring_field(&self, f: Front) -> Option<Action> {
        let field = |c| Some(Action::TextField(c));
        match f {
            Front::Data => self.data_focused().map(|i| Action::Data(data::DataAction::Focus(i))),
            Front::Filter => field(FieldId::Filter),
            Front::Equation => field(FieldId::Equation),
            Front::Common if matches!(&self.common.dialog, Some(common::Dialog::Preferences(p)) if p.tab > 0) => None,
            Front::Common => field(FieldId::Common),
            Front::Colors => field(FieldId::Picker),
            Front::Characters | Front::Print => None,
        }
    }
    /// Whether something that is not a field has the keyboard, so that no field shows where it is typed.
    pub(super) fn ring_is_on(&self) -> bool {
        self.ring_front().is_some_and(|f| self.ring.as_ref().is_some_and(|r| r.0 == f))
    }
    pub(super) fn ring_has(&self, a: Action) -> bool {
        self.ring.as_ref().is_some_and(|r| r.1 == a) && self.ring_is_on()
    }
    #[cfg(test)]
    pub(super) fn ring_name(&self) -> Option<Front> {
        self.ring_front()
    }
    /// What Tab has to get to in the panel in front, and what has the keyboard.
    #[cfg(test)]
    pub(super) fn ring_controls(&self) -> std::collections::BTreeSet<String> {
        self.ring_front().map_or_else(Default::default, |f| Self::ring_stops(&self.ring_items(f)).into_iter().map(|s| format!("{:?}", s.action())).collect())
    }
    #[cfg(test)]
    pub(super) fn ring_at(&self) -> Option<String> {
        let f = self.ring_front()?;
        let on = self.ring.as_ref().filter(|r| r.0 == f).map(|r| r.1);
        let a = on.or_else(|| self.ring_field(f))?;
        let v = Self::ring_stops(&self.ring_items(f));
        let is = |s: &&Stop| s.action() == a;
        v.iter().find(is).or_else(|| v.iter().find(|s| kind(s.action()) == kind(a))).map(|s| format!("{:?}", s.action()))
    }
    /// The edge of the field of a panel: marked while it is where one types.
    pub(super) fn field_edge(&self, t: &Theme) -> u32 {
        if self.ring_shown { t.line } else { t.accent }
    }
    pub(super) fn paint_ring(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(f) = self.ring_front() else {
            // It is not there the next time; under a menu or a dialog it is still in its place.
            if self.menu.is_none() && self.prompt.is_none() && self.dialog.is_none() && self.picker.open.is_none() {
                self.ring = None;
            }
            return;
        };
        let Some(Ring(of, a)) = &self.ring else { return };
        let (of, a) = (*of, *a);
        if of != f {
            return;
        }
        let items = self.ring_items(f);
        let list = own_list(a);
        let mine = items.iter().filter(|x| x.1.action() == a || list && kind(x.1.action()) == kind(a)).map(|x| x.0);
        let Some([x0, y0, x1, y1]) = mine.map(|r| [r[0], r[1], r[0] + r[2], r[1] + r[3]]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) else { return };
        o.extend(render::frame(x0 - 2., y0 - 2., x1 - x0 + 4., y1 - y0 + 4., 1.5, t.accent));
    }
}
/// The one that an arrow goes to from `r`: the nearest in its row or its column, or the next one.
fn beside(r: Rect, k: Key, v: &[&(Rect, Stop)]) -> Option<Action> {
    let middle = |r: Rect| (r[0] + r[2] / 2., r[1] + r[3] / 2.);
    let (x, y) = middle(r);
    let far = |q: Rect| {
        let (a, b) = middle(q);
        let (dx, dy) = (a - x, b - y);
        let (along, across) = match k {
            Key::Left => (-dx, dy),
            Key::Right => (dx, dy),
            Key::Up => (-dy, dx),
            _ => (dy, dx),
        };
        (along > 1. && across.abs() <= along.max(r[2].min(r[3]) / 2.)).then_some(along + across.abs() * 4.)
    };
    v.iter().filter_map(|q| Some((far(q.0)?, q.1.action()))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}
