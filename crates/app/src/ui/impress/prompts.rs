//! What the slide shows besides its orders, each thing in its place of the stack: the prompts of the
//! empty placeholders and the red lines of the spelling, under what covers them.
use ooxml::light_sort::LightSort as _;
use super::*;

/// Something painted among the orders of a page: before which one, and what.
pub(super) type Extra = (usize, Vec<Command>);
/// A stretch of a page: whether it is what moves, and its orders, in pieces.
pub(super) struct Stretch<'a> {
    pub moves: bool,
    pieces: Vec<&'a [Command]>,
}
impl Stretch<'_> {
    pub(super) fn with<T>(&self, f: impl FnOnce(&[Command]) -> T) -> T {
        match self.pieces[..] {
            [one] => f(one),
            // All at once: what clips the page starts before them and ends after them.
            _ => f(&self.pieces.concat()),
        }
    }
}
/// The prompts of a slide: with the shape they are of, those that stay and those that move.
#[derive(Default)]
pub(super) struct Prompts {
    pub still: Vec<Extra>,
    pub moving: Vec<((usize, usize), Vec<Command>)>,
}
/// The orders from `a` on, with what moves (`moved`, sorted) and the extras in their places.
pub(super) fn stretches<'a>(cmds: &'a [Command], a: usize, moved: &[(usize, usize)], still: &'a [Extra], moving: &'a [((usize, usize), Vec<Command>)]) -> Vec<Stretch<'a>> {
    let mut v: Vec<Stretch> = vec![];
    let mut add = |moves: bool, piece: &'a [Command]| match v.last_mut() {
        _ if piece.is_empty() => {}
        Some(l) if l.moves == moves => l.pieces.push(piece),
        _ => v.push(Stretch { moves, pieces: vec![piece] }),
    };
    let mut order: Vec<usize> = (0..still.len()).collect();
    order.light_sort_by_key(|k| (still[*k].0, *k));
    let mut order = order.into_iter().map(|k| &still[k]).peekable();
    let mut a = a.min(cmds.len());
    let ends = (cmds.len(), cmds.len());
    for (k, m) in moved.iter().chain([&ends]).enumerate() {
        let (i0, i1) = (m.0.clamp(a, cmds.len()), m.1.clamp(a, cmds.len()));
        let last = k == moved.len();
        while let Some((at, c)) = order.next_if(|x| last || x.0 <= i0) {
            let at = (*at).clamp(a, i0);
            add(false, &cmds[a..at]);
            add(false, c);
            a = at;
        }
        add(false, &cmds[a..i0]);
        add(true, &cmds[i0..i1]);
        if !last {
            moving.iter().filter(|x| x.0 == *m).for_each(|x| add(true, &x.1));
        }
        a = i1;
    }
    v
}

impl App {
    /// A slide just read with an empty placeholder: the editor says what goes there, without waiting for a click.
    pub(in crate::ui) fn say_prompts(&mut self) {
        let Some(p) = self.tabs.get(self.current).filter(|p| !p.is_loading && !p.modify.locked) else { return };
        let View::Slides(v) = &p.view else { return };
        if v.editor.is_none() && v.read_only.is_none() && v.unfilled.contains(&v.current) {
            // If it cannot be edited there is nothing to say, and trying it does not repeat.
            if self.load_slides().is_err() {
                if let Some(v) = self.slides() {
                    v.unfilled.clear();
                }
            }
        }
    }
}

impl SlidesView {
    /// The prompts of the empty placeholders, but for the one that is written in.
    pub(super) fn prompts(&self, page: &Page, moves: bool) -> Prompts {
        let mut p = Prompts::default();
        let shapes = self.shapes();
        let written = self.text.as_ref().map(|t| t.shape);
        for (k, f) in shapes.iter().enumerate().filter(|(_, f)| !f.track.is_empty() && Some(f.id) != written) {
            if hidden(f, &shapes[k + 1..], &page.commands) {
                continue;
            }
            if moves && self.sel.contains(&f.id) {
                p.moving.push((f.commands, f.track.clone()));
            } else {
                p.still.push((f.commands.1, f.track.clone()));
            }
        }
        p
    }
}
/// Whether a prompt is all behind a table or a picture: they may have no fill, and both would be read at once.
fn hidden(f: &ShapeView, above: &[ShapeView], cmds: &[Command]) -> bool {
    let mut across = (f32::MAX, f32::MIN);
    let mut down = across;
    for c in &f.track {
        if let Command::Text { x, y, size, shape, .. } = c {
            across = (across.0.min(*x), across.1.max(x + shape.width * size));
            down = (down.0.min(y - size * 0.7), down.1.max(*y));
        }
    }
    across.0 <= across.1
        && above.iter().any(|g| {
            let [x, y, w, h] = g.bbox;
            let over = x <= across.0 && x + w >= across.1 && y <= down.0 && y + h >= down.1;
            over && (!g.cells.is_empty() || cmds.get(g.commands.0..g.commands.1).is_some_and(|c| c.iter().any(|c| matches!(c, Command::Image { .. }))))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn cmds(n: usize) -> Vec<Command> {
        (0..n).map(|k| Command::Rect { x: k as f32, y: 0., w: 1., h: 1., color: 0 }).collect()
    }
    fn at(x: f32) -> Vec<Command> {
        vec![Command::Rect { x, y: 0., w: 1., h: 1., color: 0 }]
    }
    fn seen(v: &[Stretch]) -> Vec<(bool, Vec<f32>)> {
        v.iter().map(|s| (s.moves, s.with(|c| c.iter().map(|c| if let Command::Rect { x, .. } = c { *x } else { -1. }).collect()))).collect()
    }
    #[test]
    fn each_thing_in_its_place() {
        let c = cmds(5);
        assert_eq!(seen(&stretches(&c, 0, &[], &[], &[])), [(false, vec![0., 1., 2., 3., 4.])]);
        // Out of order, beyond the end, and two in the same place.
        let still = [(9, at(90.)), (2, at(20.)), (0, at(10.)), (2, at(21.))];
        assert_eq!(seen(&stretches(&c, 0, &[], &still, &[])), [(false, vec![10., 0., 1., 20., 21., 2., 3., 4., 90.])]);
        let moving = [((1, 2), at(15.)), ((3, 3), at(35.))];
        assert_eq!(
            seen(&stretches(&c, 0, &[(1, 2), (3, 3)], &still, &moving)),
            [(false, vec![10., 0.]), (true, vec![1., 15.]), (false, vec![20., 21., 2.]), (true, vec![35.]), (false, vec![3., 4., 90.])]
        );
        // Inside of a group, from its first order on.
        assert_eq!(seen(&stretches(&c[..4], 2, &[], &still[1..2], &[])), [(false, vec![20., 2., 3.])]);
    }
    /// What is put over an empty title is over its prompt, also while something is dragged.
    #[test]
    fn a_shape_is_over_the_prompt() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        let title = b.app.slides().unwrap().shapes().iter().find(|f| !f.track.is_empty()).unwrap().bbox;
        let (w, h) = (1180usize, 800usize);
        let dark = |b: &mut Bench| {
            let mut px = vec![0u32; w * h];
            b.app.paint(&mut px, w, h, 1.);
            let v = b.app.slides().unwrap();
            let (a, z) = (v.to_screen(None, (title[0] + 6., title[1] + 6.)), v.to_screen(None, (title[0] + title[2] - 6., title[1] + title[3] - 6.)));
            let first = px[a.1 as usize * w + a.0 as usize];
            (a.1 as usize..z.1 as usize).any(|y| (a.0 as usize..z.0 as usize).any(|x| px[y * w + x] != first))
        };
        b.app.slides().unwrap().sel.clear();
        assert!(dark(&mut b));
        b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_geometry(0, "x", "rect", title).map(|_| ()));
        b.app.slides().unwrap().sel.clear();
        assert!(!dark(&mut b));
    }
    /// A file with empty placeholders says what goes in them as it is opened, without being changed.
    #[test]
    fn they_are_there_without_a_click() {
        let tmp = testdir::TempDir::new("prompts");
        let mut b = Bench::new();
        for (name, empty) in [("empty.pptx", true), ("full.pptx", false)] {
            let mut e = ::presentation::edit::Editor::blank();
            if !empty {
                let ids: Vec<u32> = e.draw(0, &mut b.app.fonts).unwrap().1.iter().map(|f| f.id).collect();
                e.take_out(0, &ids).unwrap();
            }
            let p = tmp.join(name);
            std::fs::write(&p, e.bytes().unwrap()).unwrap();
            b.app.open(p);
            b.wait();
            b.paint();
            b.paint();
            let v = b.app.slides().unwrap();
            assert_eq!(v.shapes().iter().any(|f| !f.track.is_empty()), empty, "{name}");
            // Nothing is made for one that has none.
            assert_eq!(v.editor.is_some(), empty, "{name}");
            assert!(!b.app.tabs[b.app.current].is_modified());
        }
    }
}
