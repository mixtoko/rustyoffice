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
                    Kind::Button => Ctl::Button,
                    Kind::Tabs => Ctl::Tabs,
                };
                Info { id, kind, value, options }
            })
            .collect();
        (v, self.focus)
    }
}
