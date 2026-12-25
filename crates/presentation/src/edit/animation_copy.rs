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
            for id in ids {
                for (x, path) in &from.0 {
                    let Some(effect) = x.effect else { continue };
                    crate::animation::add(t, &[*id], effect, x.output)?;
                    // The new one is the last of the slide's own clicks.
                    let v = pane::list(&t.root);
                    let k = v.iter().rposition(|e| e.trigger.is_none()).ok_or("no se puede")?;
                    let text = v[k].has_text;
                    if let Some(d) = path {
                        pane::set_path(t, k, d)?;
                    }
                    pane::set_options(t, k, &x.options)?;
                    pane::set_timing(t, k, x.delay_ms, (x.dur_ms > 1).then_some(x.dur_ms))?;
                    pane::set_start(t, k, x.start)?;
                    if let Some(l) = x.build_level.filter(|_| text) {
                        pane::set_text_build(t, k, Some(l))?;
                    }
                }
            }
            Ok(())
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
}
