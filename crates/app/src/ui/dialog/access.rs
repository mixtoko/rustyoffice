//! What a screen reader is told about the controls of a keyboard dialog (`ui::access`).
use super::{Control, Dialog, Kind};

/// Kind of control, as a screen reader names it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Ctl {
    Text,
    /// A field that shows dots: its text is never told.
    Password,
    Check,
    Combo,
    List,
    Color,
    Button,
    Tabs,
}
pub(in crate::ui) struct Info {
    pub id: u8,
    pub kind: Ctl,
    /// Current choice (on or off for a check box) and how many options there are.
    pub value: usize,
    pub options: usize,
}

impl Dialog {
    pub(in crate::ui) fn access_title(&self) -> String {
        self.what.title()
    }
    /// What a list without a text of its own next to it is called.
    pub(in crate::ui) fn access_list(&self, id: u8) -> &'static str {
        self.what.list_name(id)
    }
    pub(in crate::ui) fn access_follows(&self) -> Option<u8> {
        self.what.follows(self)
    }
    /// The controls that take focus, as last painted, and which has it.
    pub(in crate::ui) fn access_controls(&self) -> (Vec<Info>, u8) {
        let mut keys = vec![];
        fn find(v: &[Vec<Control>], keys: &mut Vec<u8>) {
            for c in v.iter().flatten() {
                match c {
                    Control::Key { id, .. } => keys.push(*id),
                    Control::Column(_, r) => find(r, keys),
                    _ => {}
                }
            }
        }
        find(&self.what.rows(self), &mut keys);
        let v = self
            .order
            .iter()
            .map(|&(id, k, value, options)| {
                let kind = match k {
                    Kind::TextField if keys.contains(&id) => Ctl::Password,
                    Kind::TextField | Kind::Lines | Kind::Grid => Ctl::Text,
                    Kind::Checkbox => Ctl::Check,
                    Kind::Options => Ctl::Combo,
                    Kind::List => Ctl::List,
                    Kind::Color => Ctl::Color,
                    Kind::Button | Kind::Cuts => Ctl::Button,
                    Kind::Tabs => Ctl::Tabs,
                };
                Info { id, kind, value, options }
            })
            .collect();
        (v, self.focus)
    }
}
#[cfg(test)]
impl Dialog {
    /// Every control that has a value, with the one it shows and what it can have.
    pub(in crate::ui) fn values(&self) -> Vec<Value> {
        fn all(d: &Dialog, v: &[Vec<Control>], to: &mut Vec<Value>) {
            for c in v.iter().flatten() {
                let (id, kind, now, options) = match c {
                    Control::Checkbox { id, on, .. } => (*id, Ctl::Check, on.to_string(), 2),
                    Control::Dropdown { id, options, selected, .. } => (*id, Ctl::Combo, options.get(*selected).cloned().unwrap_or_default(), options.len()),
                    Control::Color { id, color } => (*id, Ctl::Color, format!("{:06x?}", color.map(|c| c & 0xFF_FFFF)), 0),
                    Control::TextField { id, .. } | Control::Lines { id, .. } | Control::Combo { id, .. } => (*id, Ctl::Text, d.text(*id).to_string(), 0),
                    Control::Column(_, r) => {
                        all(d, r, to);
                        continue;
                    }
                    _ => continue,
                };
                to.push(Value { id, kind, now, options });
            }
        }
        let mut to = vec![];
        all(self, &self.what.rows(self), &mut to);
        to
    }
}
#[cfg(test)]
#[derive(Clone, PartialEq, Debug)]
pub(in crate::ui) struct Value {
    pub id: u8,
    pub kind: Ctl,
    pub now: String,
    pub options: usize,
}
/// A control as it is painted: its name is the text before it, or its own.
#[cfg(test)]
#[derive(Clone, PartialEq, Debug)]
pub(in crate::ui) struct Told {
    pub id: u8,
    pub kind: Is,
    pub name: String,
    pub now: String,
    /// Which one is chosen of how many.
    pub at: usize,
    pub options: usize,
}
#[cfg(test)]
impl Dialog {
    /// Whether that field was seen to be for a number.
    pub(in crate::ui) fn asks_number(&self, id: u8) -> bool {
        self.numbers.contains_key(&id)
    }
}
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Is {
    Text,
    Lines,
    Check,
    /// One of a list that drops, one of a list in view, one of several squares.
    Choice,
    List,
    Color,
    Button,
    Tabs,
}
#[cfg(test)]
impl Dialog {
    pub(super) fn was_painted(&mut self, rows: &[Vec<Control>]) {
        fn all(d: &Dialog, v: &[Vec<Control>], name: &mut String, to: &mut Vec<Told>) {
            for c in v.iter().flatten() {
                let one = |v: &[String], k: usize| v.get(k).cloned().unwrap_or_default();
                let (id, kind, now, at, options) = match c {
                    Control::Label(s) => {
                        *name = s.clone();
                        continue;
                    }
                    Control::Heading(s) => {
                        *name = s.to_string();
                        continue;
                    }
                    Control::Checkbox { id, on, text } => {
                        to.push(Told { id: *id, kind: Is::Check, name: text.clone(), now: on.to_string(), at: *on as usize, options: 2 });
                        continue;
                    }
                    Control::Button { id, text } => {
                        to.push(Told { id: *id, kind: Is::Button, name: text.clone(), now: String::new(), at: 0, options: 0 });
                        continue;
                    }
                    Control::Dropdown { id, options, selected, .. } => (*id, Is::Choice, one(options, *selected), *selected, options.len()),
                    Control::List { id, options, selected, .. } => (*id, Is::List, one(options, *selected), *selected, options.len()),
                    Control::Slides(g) => (g.id, Is::List, one(&g.names, g.selected), g.selected, g.names.len()),
                    Control::Swatches { id, colors, selected } => (*id, Is::Choice, format!("{:06x?}", colors.get(*selected)), *selected, colors.len()),
                    Control::Color { id, color } => (*id, Is::Color, format!("{:06x?}", color.map(|c| c & 0xFF_FFFF)), 0, 0),
                    Control::TextField { id, .. } | Control::Combo { id, .. } | Control::Key { id, .. } => (*id, Is::Text, d.text(*id).to_string(), 0, 0),
                    Control::Lines { id, .. } => (*id, Is::Lines, d.text(*id).to_string(), 0, 0),
                    Control::Tabs { id, options, selected } | Control::Folded { id, options, selected, .. } => (*id, Is::Tabs, options.get(*selected).map_or(String::new(), |s| s.to_string()), *selected, options.len()),
                    Control::Column(_, r) => {
                        all(d, r, name, to);
                        continue;
                    }
                    _ => continue,
                };
                to.push(Told { id, kind, name: name.clone(), now, at, options });
            }
        }
        let mut to = vec![];
        all(self, rows, &mut String::new(), &mut to);
        self.told = to;
    }
}
