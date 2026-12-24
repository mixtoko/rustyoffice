//! Several floating objects chosen at once (Shift and a click on each), to group them, and a
//! group to take it apart.
use ooxml::light_sort::LightSort as _;
use super::*;

impl App {
    /// Shift and a click on another floating object of the same page: it is also chosen, or no
    /// longer. `false` if the click is one like any other.
    pub(super) fn choose_also(&mut self, ov: ObjectView) -> bool {
        let Some(first) = self.refreshed_selection() else { return false };
        if !first.floating || !ov.floating || ov.page_idx != first.page_idx {
            return false;
        }
        let Some(s) = &mut self.writer_layout.object else { return false };
        if first.id == ov.id {
            // The next one takes its place.
            if !s.more.is_empty() {
                s.ov = s.more.remove(0);
            }
        } else if let Some(i) = s.more.iter().position(|o| o.id == ov.id) {
            s.more.remove(i);
        } else {
            s.more.push(ov);
        }
        true
    }
    /// All that is chosen, the first one before, where it is now.
    pub(in crate::ui) fn all_chosen(&mut self) -> Vec<ObjectView> {
        let Some(ov) = self.refreshed_selection() else { return vec![] };
        let mut all = self.more_chosen();
        all.insert(0, ov);
        all
    }
    /// Leaves these chosen, or none.
    pub(in crate::ui) fn leave_chosen(&mut self, mut all: Vec<ObjectView>) {
        let tab = self.layout_tab();
        self.writer_layout.object = (!all.is_empty()).then(|| super::objects::Selected { tab, ov: all.remove(0), more: all });
    }
    /// The others that are chosen, with their places brought up to date.
    pub(super) fn more_chosen(&mut self) -> Vec<ObjectView> {
        let v = match &self.writer_layout.object {
            Some(s) if !s.more.is_empty() && s.tab == self.layout_tab() => s.more.clone(),
            _ => return vec![],
        };
        let v: Vec<ObjectView> = v.into_iter().filter_map(|o| self.vw_layout().and_then(|w| w.object_now(o))).collect();
        if let Some(s) = &mut self.writer_layout.object {
            s.more.clone_from(&v);
        }
        v
    }
    /// What a menu offers about groups, for the object chosen.
    pub(super) fn group_options(&mut self) -> Vec<bar::Choice> {
        let several = !self.more_chosen().is_empty();
        let group = self.selected_object_id().is_some_and(|id| self.vw_layout().and_then(|v| v.with_editor(|e| e.is_group(id))).unwrap_or(false));
        let mut v = vec![];
        if several {
            v.push(op("Agrupar", "", Action::WriterLayout(Am::Group)));
        }
        if group {
            v.push(op("Desagrupar", "", Action::WriterLayout(Am::Ungroup)));
        }
        v
    }
    pub(super) fn group_cmd(&mut self, group: bool) {
        let mut all = self.all_chosen();
        let Some(ov) = all.first().copied() else { return };
        if !group {
            all.truncate(1);
        }
        let Some(v) = self.vw_layout() else { return };
        let page = ov.page_idx;
        if group && all.iter().any(|o| o.page_idx != page) {
            return self.notify(crate::lang::tr("Los objetos tienen que estar en la misma página").to_string());
        }
        // From the lowest to the one on top.
        let Some(g) = v.pages.get(page) else { return };
        let order = |o: &ObjectView| g.objects.iter().position(|x| (x.source.p, x.source.begin) == (o.position.p, o.position.i));
        all.light_sort_by_key(order);
        let corner = |k: usize| all.iter().map(|o| o.bbox[k]).fold(f32::MAX, f32::min);
        let (x, y) = (corner(0), corner(1));
        // It hangs from the paragraph next to it, like when it is moved.
        let at = v.to_screen(page, [x.clamp(0., g.width - 1.), y.clamp(0., g.height - 1.), 0., 0.]);
        let own = || g.texts.iter().filter(|t| t.source.p == ov.position.p).map(|t| t.y).reduce(f32::min).map(|top| (ov.position.p, top));
        let Some((target, top)) = v.paragraph_at(at[0], at[1]).map(|(s, top)| (s.p, top)).or_else(own) else {
            return self.notify(crate::lang::tr("No hay ningún párrafo en esa página del que colgarlos").to_string());
        };
        let items: Vec<(u32, [f32; 4])> = all.iter().map(|o| (o.id, o.bbox)).collect();
        let mut ids = vec![];
        self.edit_word(|e, s| {
            if group {
                let (s, id) = e.group_objects(s, &items, target, top)?;
                ids.push(id);
                return Ok(s);
            }
            let (s, v) = e.ungroup_object(s, ov.id, (x, y), target, top)?;
            ids = v;
            Ok(s)
        });
        // Those that were made are chosen: they are looked for by their elements.
        let mut new = ids.into_iter().map(|id| ObjectView { id, position: document::edit::TextPos { p: 0, i: u32::MAX }, floating: true, ..ov });
        if let (Some(ov), Some(s)) = (new.next(), &mut self.writer_layout.object) {
            s.ov = ov;
            s.more = new.collect();
        }
    }
}
