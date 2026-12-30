//! Escape with the button of the mouse still down: what was being dragged stays where it was.
use super::*;

impl App {
    /// Whether the key was for that. What had been drawn of the drag goes, and letting the button go does nothing.
    pub(super) fn drop_held(&mut self) -> bool {
        let dnd = self.dnd;
        match dnd {
            Drag::Object { .. } => return self.drop_drag(),
            Drag::Impress => return self.drop_gesture(),
            Drag::WriterLayout => return self.drop_layout_drag(),
            Drag::Text => {
                for v in self.tabs.iter_mut().filter_map(|p| if let View::Word(v) = &mut p.view { Some(v) } else { None }) {
                    v.leave_drop();
                }
            }
            Drag::Fill(_) | Drag::Cells { .. } | Drag::Border { .. } | Drag::Split { .. } | Drag::Break | Drag::SheetTab(_) | Drag::Marquee { .. } | Drag::Time { .. } | Drag::Control { .. } => {
                self.calc.drop_place = false;
                // The key may have gone to another document.
                for v in self.tabs.iter_mut().filter_map(|p| if let View::Sheet(v) = &mut p.view { Some(v) } else { None }) {
                    (v.fill, v.ghost, v.division_tmp) = (None, None, None);
                    (v.overlay.dragged, v.timelines.ghost, v.held.sliding) = (None, None, None);
                }
            }
            // The brush would paint what is being chosen.
            Drag::Selection => return self.brush.take().is_some(),
            _ => return false,
        }
        self.dnd = Drag::No;
        true
    }
    /// What there is under what is dragged: once it is another document, sheet or slide, or that one has changed,
    /// what was held is no longer there. Nor is it what is dragged when something else has been chosen.
    pub(super) fn held_of(&mut self) -> Option<(Option<(u64, u64, usize)>, u64)> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        if matches!(self.dnd, Drag::No | Drag::Selection) {
            return None;
        }
        let mut h = DefaultHasher::new();
        match self.tabs.get(self.current).map(|p| &p.view) {
            Some(View::Sheet(v)) => format!("{:?} {:?}", v.selections(), v.picks()).hash(&mut h),
            Some(View::Slides(v)) => (&v.sel, v.picked()).hash(&mut h),
            Some(View::Word(v)) => format!("{:?}", v.current_selection()).hash(&mut h),
            _ => {}
        }
        if self.dnd == Drag::WriterLayout {
            self.all_chosen().iter().for_each(|o| o.id.hash(&mut h));
        }
        Some((self.pasted_at(), h.finish()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    /// Dragged from one place to another: given up with Escape nothing changes, neither then nor when the button is
    /// let go. Dropped, it does, or it would say nothing.
    fn given_up(b: &mut Bench, what: &str, from: (f32, f32), to: (f32, f32)) {
        b.paint();
        let before = recover::version(&b.app.tabs[0]);
        for esc in [true, false] {
            b.app.move_to(from.0, from.1);
            b.app.press(from.0, from.1, Mods::default(), 1);
            assert!(b.app.dnd != Drag::No, "{what}");
            b.app.move_to((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
            b.app.move_to(to.0, to.1);
            b.paint();
            if esc {
                b.key(Key::Esc, false);
                assert!(b.app.dnd == Drag::No, "{what}");
                b.app.move_to(to.0 + 1., to.1);
            }
            b.app.release(to.0, to.1);
            b.paint();
            assert_eq!(before == recover::version(&b.app.tabs[0]), esc, "{what}");
        }
        b.app.make(Action::Undo);
        b.paint();
    }
    #[test]
    fn a_drag_of_a_sheet_is_given_up() {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.paint();
        for c in "1234567".chars() {
            b.key(Key::Char(c), false);
        }
        b.key(Key::Enter, false);
        b.app.make(Action::NewSheet);
        b.app.make(Action::Sheet(0));
        b.paint();
        let r = ::spreadsheet::Range::single(0, 0);
        let c = b.app.sheet_view().unwrap();
        c.choose(r);
        let [x, y, w, h] = c.bbox(r);
        given_up(&mut b, "a range", (x + w / 2., y + h), (x + w * 1.5, y + h * 4.5));
        b.app.sheet_view().unwrap().choose(r);
        given_up(&mut b, "the fill", (x + w, y + h), (x + w / 2., y + h * 3.5));
        given_up(&mut b, "a width", (x + 2. * w, y - 8.), (x + 2.5 * w, y - 8.));
        given_up(&mut b, "a height", (x - 8., y + 2. * h), (x - 8., y + 3.5 * h));
        let tab = |b: &Bench, i| b.app.areas.iter().find(|a| a.1 == Action::Sheet(i)).unwrap().0;
        let (p, q) = (tab(&b, 0), tab(&b, 1));
        given_up(&mut b, "a sheet", (p[0] + 9., p[1] + 8.), (q[0] + q[2] - 2., q[1] + 8.));
        // A page break.
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(20, 1, "x".into())])).unwrap();
        b.app.edit(|e, v| e.page_break(&mut v.workbook, 0, true, 10, true)).unwrap();
        b.app.make(Action::Data(data::DataAction::Tool(data_tools::Tool::BreakView)));
        b.paint();
        let c = b.app.sheet_view().unwrap().bbox(::spreadsheet::Range::single(10, 0));
        given_up(&mut b, "a page break", (c[0] + 20., c[1] + 0.5), (c[0] + 20., c[1] + 2.5 * c[3]));
        b.app.make(Action::Data(data::DataAction::Tool(data_tools::Tool::BreakView)));
        b.app.calc_act(calc_tools::CalcAct::Split);
        b.paint();
        let c = b.app.content;
        if !b.app.sheet_view().unwrap().is_split() {
            panic!("not split");
        }
        let at = (c[1] as i32..(c[1] + c[3]) as i32).map(|y| y as f32).find(|y| b.app.sheet_view().unwrap().split_at(c[0] + 300., *y) == Some(true)).unwrap() + 4.;
        given_up(&mut b, "a split", (c[0] + 300., at), (c[0] + 300., at + 60.));
    }
    #[test]
    fn a_drag_of_a_text_is_given_up() {
        let mut b = Bench::new();
        b.app.new_document();
        b.wait();
        for c in "uno dos".chars() {
            b.key(Key::Char(c), false);
        }
        b.app.make(Action::Table(2, 2));
        b.paint();
        // Between its two columns.
        let c = b.app.content;
        let at = (0..c[2] as i32).step_by(2).flat_map(|x| (0..c[3] as i32).step_by(5).map(move |y| (x, y))).map(|p| (c[0] + p.0 as f32, c[1] + p.1 as f32)).filter(|p| b.app.vw_layout().unwrap().column_border(p.0, p.1).is_some_and(|b| b.k == 1)).nth(1).unwrap();
        given_up(&mut b, "a column", at, (at.0 + 50., at.1));
        b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
        b.app.key(Key::Right, Mods { ctrl: true, shift: true, ..Default::default() }, None);
        b.paint();
        let held: Vec<(f32, f32)> = (0..c[2] as i32).step_by(3).flat_map(|x| (0..c[3] as i32).step_by(4).map(move |y| (x, y))).map(|p| (c[0] + p.0 as f32, c[1] + p.1 as f32)).filter(|p| b.app.hold_text(p.0, p.1)).collect();
        let at = held[held.len() / 2];
        given_up(&mut b, "some words", at, (at.0 + 90., at.1));
    }
    #[test]
    fn a_drag_of_a_drawing_is_given_up() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.app.prepare_slides().unwrap();
        let id = b.app.with_slides(|v, _| {
            let e = v.editor.as_mut().unwrap();
            e.new_slide(Some(0), 0)?;
            let a = e.insert_geometry(0, "x", "rect", [100., 100., 60., 60.])?;
            let b = e.insert_geometry(0, "y", "rect", [200., 100., 60., 60.])?;
            e.group_shapes(0, &[(a, [100., 100., 60., 60.]), (b, [200., 100., 60., 60.])])
        }).unwrap();
        b.app.make(Action::Impress(impress::Op::Extra(impress::OpX::Obj(impress::OpO::Snap(impress::SnapCmd::Add(true))))));
        b.paint();
        let v = b.app.slides().unwrap();
        let (p, (w, _)) = (v.position, v.sizes());
        let at = |x: f32, y: f32| (p.ox + x * p.k, p.oy + y * p.k);
        given_up(&mut b, "a guide", at(w / 2., 20.), at(w / 2. + 40., 20.));
        b.app.slides().unwrap().sel = vec![id];
        given_up(&mut b, "a group", at(130., 130.), at(150., 190.));
        b.app.slides().unwrap().sel = vec![id];
        b.app.make(Action::Impress(impress::Op::Extra(impress::OpX::Obj(impress::OpO::EnterGroup))));
        b.paint();
        given_up(&mut b, "one of a group", at(130., 130.), at(150., 190.));
    }
    /// Held at one place, a key is pressed, and it is let go at the other. Says what is wrong.
    fn with_a_key(b: &mut Bench, from: (f32, f32), to: (f32, f32), k: Key, ctrl: bool) {
        b.paint();
        b.app.move_to(from.0, from.1);
        b.app.press(from.0, from.1, Mods::default(), 1);
        assert!(b.app.dnd != Drag::No);
        b.app.move_to((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
        b.paint();
        b.key(k, ctrl);
        b.app.move_to(to.0, to.1);
        b.app.release(to.0, to.1);
        b.paint();
    }
    fn said(b: &mut Bench, tab: usize, i: usize) -> String {
        let View::Sheet(v) = &b.app.tabs[tab].view else { panic!("not a sheet") };
        let h = &v.workbook.sheets[i];
        let cells: Vec<String> = (0..7).map(|r| v.workbook.visible(h, r, 0)).collect();
        format!("{cells:?} {:?} {:?}", h.width.list().collect::<Vec<_>>(), h.height.list().collect::<Vec<_>>())
    }
    #[test]
    fn a_drag_does_not_go_on_in_another_sheet() {
        for other_tab in [false, true] {
            let mut b = Bench::new();
            for t in if other_tab { &["mine", "yours"][..] } else { &["mine"] } {
                b.app.new_workbook();
                b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, (*t).into())])).unwrap();
            }
            if !other_tab {
                b.app.make(Action::NewSheet);
                b.app.edit(|e, v| e.write(&mut v.workbook, 1, vec![(0, 0, "yours".into())])).unwrap();
            }
            let (one, two) = if other_tab { ((0, 0), (1, 0)) } else { ((0, 0), (0, 1)) };
            let (was, theirs) = (said(&mut b, one.0, one.1), said(&mut b, two.0, two.1));
            let r = ::spreadsheet::Range::single(0, 0);
            for what in 0..4 {
                b.app.make(if other_tab { Action::Tab(0) } else { Action::Sheet(0) });
                b.paint();
                let c = b.app.sheet_view().unwrap();
                c.choose(r);
                let [x, y, w, h] = c.bbox(r);
                let (from, to) = [((x + w, y + h), (x + w / 2., y + h * 3.5)), ((x + w / 2., y + h), (x + w / 2., y + h * 4.5)), ((x + 3. * w, y - 8.), (x + 3.5 * w, y - 8.)), ((x - 8., y + 3. * h), (x - 8., y + 4.5 * h))][what];
                with_a_key(&mut b, from, to, if other_tab { Key::Tab } else { Key::PageDown }, true);
                assert_eq!((said(&mut b, one.0, one.1), said(&mut b, two.0, two.1)), (was.clone(), theirs.clone()), "{what} {other_tab}");
            }
        }
    }
    #[test]
    fn a_drag_does_not_go_on_with_another_object() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.app.prepare_slides().unwrap();
        let v = b.app.with_slides(|v, _| {
            let e = v.editor.as_mut().unwrap();
            e.new_slide(Some(0), 0)?;
            Ok((0..3).map(|k| e.insert_geometry(k / 2, "x", "rect", [100. + 100. * (k % 2) as f32, 100., 60., 60.]).unwrap()).collect::<Vec<_>>())
        }).unwrap();
        b.paint();
        for (k, ctrl) in [(Key::PageDown, false), (Key::Delete, false), (Key::Char('z'), true)] {
            let s = b.app.slides().unwrap();
            s.current = 0;
            s.sel = vec![v[0]];
            b.paint();
            let s = b.app.slides().unwrap();
            let (p, was) = (s.position, if k == Key::Char('z') { None } else { Some(s.editor.as_ref().unwrap().versions()[1]) });
            let at = |x: f32, y: f32| (p.ox + x * p.k, p.oy + y * p.k);
            with_a_key(&mut b, at(130., 130.), at(150., 190.), k, ctrl);
            let s = b.app.slides().unwrap();
            assert!(s.editor.as_ref().unwrap().versions().get(1).is_none_or(|v| was.is_none_or(|w| *v == w)), "{k:?}");
            s.current = 0;
            b.paint();
            let s = b.app.slides().unwrap();
            assert_eq!(s.shape(v[1]).map_or(200., |f| f.bbox[0]), 200., "{k:?}");
            assert_eq!(s.shape(v[0]).map_or(100., |f| f.bbox[1]), 100., "{k:?}");
            if k == Key::Delete {
                b.app.make(Action::Undo);
            }
        }
    }
    /// With Ctrl+A half way, all is chosen: it is not all that changes.
    #[test]
    fn what_is_chosen_half_way_is_not_what_is_dragged() {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.app.edit(|e, v| {
            for x in [300., 500.] {
                e.insert_shape(&mut v.workbook, 0, [x, 60., 80., 40.], &::spreadsheet::shapes::Shape::new("rect"))?;
            }
            Ok(())
        }).unwrap();
        b.paint();
        let high = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().height.pos(100);
        let was = high(&mut b);
        let r = ::spreadsheet::Range::single(0, 0);
        let v = b.app.sheet_view().unwrap();
        v.choose(r);
        let [x, y, _, h] = v.bbox(r);
        with_a_key(&mut b, (x - 8., y + 3. * h), (x - 8., y + 4.5 * h), Key::Char('a'), true);
        assert_eq!(high(&mut b), was);
        let boxes = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().objects.iter().map(|o| format!("{:?}", o.anchor)).collect::<Vec<_>>();
        let (was, z) = (boxes(&mut b), b.app.sheet_view().unwrap().zoom());
        let at = (x + 340. * z, y + 80. * z);
        with_a_key(&mut b, at, (at.0 + 60., at.1 + 70.), Key::Char('a'), true);
        let now = boxes(&mut b);
        assert_eq!(now[1], was[1]);
    }
}
