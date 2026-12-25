//! The animation of a shape taken to others, as the animation painter of PowerPoint does.
use super::{Editor, R};
use crate::animation::Effect;
use crate::animation_pane::{self as pane, PaneEffect};

/// The effects of a shape, in order, and the path of those that move it. Sounds stay behind.
#[derive(Clone, Debug, Default)]
pub struct AnimationCopy(Vec<(PaneEffect, Option<String>)>);

impl Editor {
    /// The animation of shape `id`; `None` if it has none that can be taken to another one.
    pub fn copy_animation(&mut self, i: usize, id: u32) -> Option<AnimationCopy> {
        let root = &self.xml(i).ok()?.0.root;
        let mut paths = pane::path_texts(root, id).into_iter();
        let mut v: Vec<(PaneEffect, Option<String>)> = vec![];
        for x in pane::list(root).into_iter().filter(|x| x.shape == Some(id)) {
            let Some(e) = x.effect.filter(|e| !matches!(e, Effect::Media(_))) else { continue };
            let path = matches!(e, Effect::Path(_) | Effect::MotionPath(..)).then(|| paths.next()).flatten();
            // A text that comes by paragraphs is one effect, not one for each.
            if x.para.is_some() && v.iter().any(|(y, _)| y.para.is_some() && y.effect == x.effect && y.output == x.output) {
                continue;
            }
            v.push((x, path));
        }
        (!v.is_empty()).then_some(AnimationCopy(v))
    }
    /// Gives these shapes that animation instead of theirs, after what the slide already plays.
    pub fn paste_animation(&mut self, i: usize, ids: &[u32], from: &AnimationCopy) -> R<()> {
        if ids.is_empty() {
            return Err("elige una forma para animarla".into());
        }
        self.make(None, |ed| {
            let t = &mut ed.touch(i)?.0;
            crate::animation::remove(t, ids);
            pane::append(t, ids, &from.0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::Start;

    #[test]
    fn the_animation_goes_to_another_shape() {
        let mut e = Editor::from_package(crate::template::drawing()).unwrap();
        let ids: Vec<u32> = (0..3).map(|k| e.insert_shape(0, 0, [20. + 100. * k as f32, 20., 80., 60.]).unwrap()).collect();
        assert!(e.copy_animation(0, ids[0]).is_none());
        let fade = Effect::Fade;
        e.set_effect(0, &ids[..1], Some((fade, false))).unwrap();
        e.add_drawn_path(0, ids[0], &[(0.1, 0.1), (0.4, 0.3), (0.6, 0.1), (0.8, 0.5)]).unwrap();
        e.set_animation_timing(0, 0, 250, Some(1500)).unwrap();
        e.set_animation_start(0, 1, Start::WithPrevious).unwrap();
        // The other one had its own, which goes away.
        e.set_effect(0, &ids[1..2], Some((fade, true))).unwrap();
        let c = e.copy_animation(0, ids[0]).unwrap();
        e.paste_animation(0, &ids[1..], &c).unwrap();
        let v = e.animation_list(0);
        let of = |id: u32| v.iter().filter(|x| x.shape == Some(id)).map(|x| (x.effect, x.output, x.start, x.delay_ms, x.dur_ms)).collect::<Vec<_>>();
        assert_eq!(of(ids[0]).len(), 2);
        assert!(of(ids[1]) == of(ids[0]) && of(ids[2]) == of(ids[0]), "{v:#?}");
        let paths = |e: &mut Editor, id| pane::path_texts(&e.xml(0).unwrap().0.root, id);
        assert!(paths(&mut e, ids[0]).len() == 1 && paths(&mut e, ids[0]) == paths(&mut e, ids[2]));
        e.undo(false);
        assert_eq!(e.animation_list(0).len(), 3);
    }
    /// Also onto a slide where nothing is played yet, and by paragraphs.
    #[test]
    fn a_text_by_paragraphs() {
        let mut e = Editor::from_package(crate::template::drawing()).unwrap();
        let ids: Vec<u32> = (0..2).map(|k| e.insert_text_box(0, [20. + 200. * k as f32, 20., 150., 60.]).unwrap()).collect();
        for (id, s) in ids.iter().zip(["One\nTwo", "Three\nFour\nFive"]) {
            e.write(0, *id, 0, Default::default(), Default::default(), s, &[]).unwrap();
        }
        e.set_effect(0, &ids[..1], Some((Effect::Fade, false))).unwrap();
        e.set_by_paragraphs(0, &ids[..1], true).unwrap();
        let c = e.copy_animation(0, ids[0]).unwrap();
        assert_eq!(c.0.len(), 1);
        e.set_effect(0, &ids[..1], None).unwrap();
        assert!(e.animation_list(0).is_empty());
        e.paste_animation(0, &ids[1..], &c).unwrap();
        let v = e.animation_list(0);
        assert!(v.len() == 3 && v.iter().enumerate().all(|(k, x)| x.shape == Some(ids[1]) && x.para == Some(k as u32) && x.effect == Some(Effect::Fade) && x.start == Start::Click), "{v:#?}");
    }
    #[test]
    fn to_many_shapes_in_a_moment() {
        let mut e = Editor::from_package(crate::template::drawing()).unwrap();
        let ids: Vec<u32> = (0..301).map(|k| e.insert_shape(0, 0, [20. + 2. * k as f32, 20., 80., 60.]).unwrap()).collect();
        for x in [Effect::Fade, Effect::Pulse, Effect::Rotate] {
            e.make(None, |e| crate::animation::add(&mut e.touch(0)?.0, &ids[..1], x, false)).unwrap();
        }
        let c = e.copy_animation(0, ids[0]).unwrap();
        assert_eq!(c.0.len(), 3);
        let t = testdir::CpuTimer::start();
        e.paste_animation(0, &ids[1..], &c).unwrap();
        println!("{:?}", t.elapsed());
        assert_eq!(e.animation_list(0).len(), 903);
        assert!(t.elapsed().as_secs_f32() < 2., "{:?}", t.elapsed());
    }
}
