//! The tabs of the open documents. With many they do not get narrower than a name needs: they
//! scroll with the wheel, and a button at the right lists them all.
use super::*;

/// Narrower than this, names cannot be told apart.
const LEAST: f32 = 140.;
const WIDEST: f32 = 230.;
/// The button with the list.
const LIST: f32 = 30.;

#[derive(Default)]
pub(super) struct Tabs {
    /// The first one in sight.
    first: usize,
    /// The tab in view and how many there were when last painted: it is only brought into sight
    /// when that changes, so that the wheel can take it out.
    seen: (usize, usize),
    /// Name under the mouse, if it is not whole in its tab, and where.
    name: Option<(String, f32)>,
}

impl App {
    /// Width of each, and how many fit.
    fn tab_sizes(&self, aw: f32) -> (f32, usize) {
        let (n, room) = (self.tabs.len().max(1), aw - 8. - self.quick_width(aw));
        if n as f32 * LEAST <= room || n == 1 {
            return ((room / n as f32).min(WIDEST), n);
        }
        let k = (((room - LIST) / LEAST) as usize).max(1);
        ((room - LIST) / k as f32, k)
    }
    pub(super) fn paint_tabs(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let n = self.tabs.len();
        let (w, k) = self.tab_sizes(aw);
        let now = (self.current, n);
        let b = &mut self.tab_bar;
        b.name = None;
        if b.seen != now {
            b.seen = now;
            b.first = b.first.clamp((self.current + 1).saturating_sub(k), self.current);
        }
        b.first = b.first.min(n.saturating_sub(k));
        let first = b.first;
        let left = 4. + self.quick_width(aw);
        for i in first..(first + k).min(n) {
            let x = left + (i - first) as f32 * w;
            let c = [x, 4., w - 2., TAB_HEIGHT - 4.];
            let over = inside(c, self.mouse.0, self.mouse.1);
            if i == self.current || over {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if i == self.current { t.bar } else { t.over } });
            }
            if i == self.current {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: 2., color: t.accent });
            }
            self.areas.push((c, Action::Tab(i)));
            let p = &self.tabs[i];
            let s = format!("{}{}", if p.is_modified() { "• " } else { "" }, p.title);
            let room = w - 40.;
            self.raw_clipped(o, &s, x + 10., 4. + c[3] / 2., room, SIZE, t.text);
            let q = [x + w - 26., 9., 20., 20.];
            let closing = inside(q, self.mouse.0, self.mouse.1);
            if closing {
                o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
            }
            Self::cross(o, q[0] + 10., q[1] + 10., 4., t.muted);
            self.areas.push((q, Action::Close(i)));
            if over && !closing && self.raw_width(&s, SIZE, false) > room {
                self.tab_bar.name = Some((s, x));
            }
        }
        if k < n {
            let c = [aw - LIST - 2., 5., LIST - 2., TAB_HEIGHT - 8.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
            o.push(Command::Polygon { points: vec![(x - 5., y - 2.5), (x + 5., y - 2.5), (x, y + 3.5)], color: t.text });
            self.areas.push((c, Action::TabList));
        }
    }
    /// The whole name of the tab under the mouse, for the help.
    pub(super) fn tab_name_under(&mut self) -> Option<(String, f32)> {
        self.tab_bar.name.take()
    }
    /// All of them, to go to one.
    pub(super) fn list_tabs(&mut self) {
        let Some(c) = self.areas.iter().find(|z| z.1 == Action::TabList).map(|z| z.0) else { return };
        let mark = |on: bool| if on { "✓ " } else { "     " };
        let v = self.tabs.iter().enumerate().map(|(i, p)| op(format!("{}{}{}", mark(i == self.current), if p.is_modified() { "• " } else { "" }, p.title), "", Action::Tab(i))).collect();
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    /// The wheel over the tabs. Returns whether it was there.
    pub(super) fn tabs_wheel(&mut self, d: f64) -> bool {
        if self.mouse.1 >= TAB_HEIGHT || self.tabs.len() < 2 {
            return false;
        }
        // Painting keeps it within what there is.
        self.tab_bar.first = (self.tab_bar.first as i64 + self.wheel.rows(("tabs", 0), d, 1)).max(0) as usize;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn in_sight(b: &Bench) -> Vec<usize> {
        b.app.areas.iter().filter_map(|z| if let Action::Tab(i) = z.1 { Some(i) } else { None }).collect()
    }
    #[test]
    fn many_tabs_can_be_read_and_reached() {
        let mut b = Bench::new();
        for _ in 0..3 {
            b.app.make(Action::NewDocument);
        }
        b.paint();
        assert_eq!(in_sight(&b), [0, 1, 2]);
        assert!(!b.app.areas.iter().any(|z| z.1 == Action::TabList));
        for _ in 3..20 {
            b.app.make(Action::NewDocument);
        }
        b.paint();
        // The new one is in sight, and none is narrower than its name.
        let v = in_sight(&b);
        assert!(v.contains(&19) && v.len() < 20, "{v:?}");
        assert!(b.app.areas.iter().filter(|z| matches!(z.1, Action::Tab(_))).all(|z| z.0[2] >= LEAST - 2.));
        // The wheel goes back to the first and stays there, and choosing brings its own.
        b.app.move_to(60., 10.);
        for _ in 0..30 {
            b.app.wheel(0., -50., Mods::default());
        }
        b.paint();
        b.paint();
        assert_eq!(in_sight(&b)[0], 0);
        b.app.make(Action::Tab(12));
        b.paint();
        assert!(in_sight(&b).contains(&12));
        // The list has them all.
        b.action(Action::TabList);
        let m = b.app.menu.clone().expect("the list");
        let bar::List::Options(v) = &m.what else { panic!() };
        assert_eq!((v.len(), v[12].text.starts_with('✓')), (20, true));
        b.action(Action::Tab(3));
        assert_eq!(b.app.current, 3);
        // Closing goes on working when the last ones go.
        while b.app.tabs.len() > 1 {
            b.app.close(b.app.tabs.len() - 1);
            b.paint();
            assert!(in_sight(&b).contains(&b.app.current));
        }
    }
    #[test]
    fn the_whole_name_under_the_mouse() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.make(Action::NewDocument);
        b.app.move_to(40., 15.);
        b.paint();
        assert!(b.app.help_box.is_none(), "it can be read already");
        b.app.tabs[0].title = "Un nombre de archivo larguísimo que no cabe en su pestaña.docx".into();
        b.paint();
        assert!(b.app.help_box.is_some_and(|c| c[2] > WIDEST));
    }
    #[test]
    fn the_menu_of_a_tab() {
        use super::super::shared::{files::Op, Cmd};
        let own = |o| Action::Shared(Cmd::File(o));
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        let on = |b: &Bench, o: Op| b.app.tab_options().iter().any(|c| c.order == Some(own(o)) && !c.off);
        // Without a file, nor others beside it.
        assert!(!on(&b, Op::Folder) && !on(&b, Op::CopyPath) && !on(&b, Op::CloseOthers));
        for _ in 0..3 {
            b.app.make(Action::NewDocument);
        }
        let d = testdir::shared_file("tab-menu");
        b.app.make(Action::Tab(1));
        b.app.tabs[1].path = d.join("a.docx");
        assert!(on(&b, Op::Folder) && on(&b, Op::CopyPath) && on(&b, Op::CloseOthers));
        assert_eq!(b.app.make(own(Op::Folder)), Some(WindowCommand::OpenExternal(d.to_string_lossy().into_owned())));
        assert_eq!(b.app.make(own(Op::CopyPath)), Some(WindowCommand::Copy(d.join("a.docx").to_string_lossy().into_owned())));
        // The one with changes is asked about, the rest close, and the one in view stays although it has some too.
        let id = b.app.tabs[1].id;
        for i in [1, 2] {
            b.app.make(Action::Tab(i));
            b.paint();
            b.key(Key::Char('a'), false);
        }
        b.app.make(Action::Tab(1));
        assert!(b.app.tabs[1].is_modified() && b.app.tabs[2].is_modified());
        b.app.make(own(Op::CloseOthers));
        assert!(b.app.prompt.is_some() && b.app.current == 2 && b.app.tabs.len() == 4);
        b.app.reply(Action::DontSave(super::super::file::After::CloseAll));
        assert_eq!(b.app.tabs.iter().map(|p| p.id).collect::<Vec<_>>(), [id]);
        assert!(b.app.prompt.is_none() && b.app.tabs[0].is_modified());
    }
}
