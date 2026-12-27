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
