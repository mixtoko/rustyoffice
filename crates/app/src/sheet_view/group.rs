//! Several sheets chosen at once: what is done in the one in view is done in all of them.
use ooxml::light_sort::LightSort as _;
use super::SheetView;

impl SheetView {
    /// The chosen sheets, the one in view first.
    pub fn chosen_sheets(&self) -> Vec<usize> {
        std::iter::once(self.idx).chain(self.group.iter().copied()).collect()
    }
    /// Whether that sheet is chosen with others.
    pub fn in_group(&self, i: usize) -> bool {
        !self.group.is_empty() && (i == self.idx || self.group.contains(&i))
    }
    pub fn grouped(&self) -> usize {
        if self.group.is_empty() { 0 } else { self.group.len() + 1 }
    }
    /// Another sheet is about to be in view: one of the group leaves it as it is.
    pub(super) fn leave_group(&mut self, i: usize) {
        if let Some(k) = self.group.iter().position(|x| *x == i) {
            self.group[k] = self.idx;
            self.group.light_sort();
        } else if i != self.idx {
            self.group.clear();
        }
    }
    /// Ctrl and a click: that one enters the group or leaves it.
    pub fn toggle_sheet(&mut self, i: usize) {
        if self.workbook.sheets.get(i).is_none_or(|h| h.hidden) {
            return;
        }
        if i == self.idx {
            if let Some(k) = self.group.first().copied() {
                self.go_to_sheet(k);
                self.group.retain(|x| *x != i);
            }
        } else if let Some(k) = self.group.iter().position(|x| *x == i) {
            self.group.remove(k);
        } else {
            self.group.push(i);
            self.group.light_sort();
        }
    }
    /// Shift and a click: from the one in view up to that one.
    pub fn sheets_up_to(&mut self, i: usize) {
        let (a, b) = (self.idx.min(i), self.idx.max(i));
        self.group = self.visible_sheets().filter(|k| (a..=b).contains(k) && *k != self.idx).collect();
    }
    /// One more on that side, with the keyboard.
    pub fn more_sheets(&mut self, d: i32) {
        let far = if d > 0 { self.group.last().copied().filter(|k| *k > self.idx) } else { self.group.first().copied().filter(|k| *k < self.idx) }.unwrap_or(self.idx);
        let next = if d > 0 { self.visible_sheets().find(|k| *k > far) } else { self.visible_sheets().filter(|k| *k < far).last() };
        if let Some(k) = next.filter(|k| !self.group.contains(k)) {
            self.group.push(k);
            self.group.light_sort();
        }
    }
    pub fn choose_sheets(&mut self, all: bool) {
        self.group = if all { self.visible_sheets().filter(|k| *k != self.idx).collect() } else { vec![] };
    }
    /// Those of an edit that started before going to look at another sheet.
    pub fn restore_group(&mut self, v: &[usize]) {
        self.group = v.iter().copied().filter(|k| *k != self.idx && *k < self.workbook.sheets.len()).collect();
        self.group.light_sort();
    }
    fn visible_sheets(&self) -> impl Iterator<Item = usize> + '_ {
        self.workbook.sheets.iter().enumerate().filter(|h| !h.1.hidden).map(|h| h.0)
    }
}
