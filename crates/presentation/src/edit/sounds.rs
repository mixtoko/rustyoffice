//! Sounds of effects and transitions: WAV files embedded in the presentation, as PowerPoint and
//! Impress keep them.
use super::links::{cnvpr, NO_ACTION};
use super::{add_rel, insert, prefix, scoped, sites_mut, Child, Editor, A, R, RNS};
use crate::{animation_pane as pane, transition};

/// Biggest sound that goes in a file or is played.
pub const MAX_SOUND: usize = 50 << 20;

/// Whether these bytes are a WAV sound that can be embedded and played.
pub fn is_wav(b: &[u8]) -> bool {
    b.len() > 44 && b.len() <= MAX_SOUND && b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WAVE")
}
/// A name fit for the file, from the one the sound had on disk.
fn clean(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_control()).take(120).collect();
    if s.trim().is_empty() { "sound.wav".into() } else { s }
}

impl Editor {
    /// Puts a sound in the package and gives its part.
    fn sound_part(&mut self, wav: Vec<u8>) -> R<String> {
        if !is_wav(&wav) {
            return Err("solo se pueden usar sonidos WAV de hasta 50 MB".into());
        }
        let part = self.free_part("ppt/media", "audio", "wav");
        self.q.set(&part, wav);
        self.added.push((part.clone(), "audio/wav".into()));
        Ok(part)
    }
    fn sound_rel(&mut self, i: usize, part: &str) -> R<String> {
        let dir = super::dir_of(&self.d(i).ok_or("no existe esa diapositiva")?.part).to_string();
        Ok(add_rel(&mut self.touch(i)?.1, &dir, "audio", part, false))
    }
    /// The sound effect `k` of slide `i` starts with: its bytes and name (`None` takes it away).
    pub fn set_animation_sound(&mut self, i: usize, k: usize, sound: Option<(Vec<u8>, String)>) -> R<()> {
        let sound = sound.map(|(b, n)| Ok::<_, String>((self.sound_part(b)?, clean(&n)))).transpose()?;
        self.make(None, |e| {
            let sound = sound.map(|(part, n)| Ok::<_, String>((e.sound_rel(i, &part)?, n))).transpose()?;
            pane::set_sound(&mut e.touch(i)?.0, k, sound.as_ref().map(|s| (s.0.as_str(), s.1.as_str())))
        })
    }
    /// The sound some slides come in with; all of them share it. One step to undo.
    pub fn set_transition_sound(&mut self, slides: &[usize], sound: Option<(Vec<u8>, String)>) -> R<()> {
        let sound = sound.map(|(b, n)| Ok::<_, String>((self.sound_part(b)?, clean(&n)))).transpose()?;
        self.group(|e| {
            for i in slides {
                e.make(None, |e| {
                    let sound = match &sound {
                        Some((part, n)) => Some((e.sound_rel(*i, part)?, n.clone())),
                        None => None,
                    };
                    transition::set_sound(&mut e.touch(*i)?.0, sound.as_ref().map(|s| (s.0.as_str(), s.1.as_str())));
                    Ok(())
                })?;
            }
            Ok(())
        })
    }
    /// Every slide comes in like slide `i`, sound included, and goes on when it does.
    pub fn transition_to_all(&mut self, i: usize) -> R<()> {
        let t = self.transition(i);
        let sound = self.transition_sound(i).and_then(|(r, n)| Some((self.sound(i, &r)?, n)));
        let loops = self.transition_sound_loops(i);
        let (after, click) = (self.advance(i), self.by_click(i));
        let others: Vec<usize> = (0..self.num()).filter(|k| *k != i).collect();
        self.group(|e| {
            others.iter().try_for_each(|k| e.set_transition(*k, t))?;
            let timed: Vec<usize> = others.iter().copied().filter(|k| e.advance(*k) != after).collect();
            e.set_advance(&timed, after)?;
            e.set_by_click(&others, click)?;
            // The ones that have no sound to lose are left alone.
            let others: Vec<usize> = others.into_iter().filter(|k| sound.is_some() || e.transition_sound(*k).is_some()).collect();
            e.set_transition_sound(&others, sound)?;
            e.set_transition_sound_loops(&others, loops)
        })
    }
    /// Whether the sound slide `i` comes in with starts again until another one comes.
    pub fn transition_sound_loops(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| transition::sound_loops(&x.0.root.to_node()))
    }
    pub fn set_transition_sound_loops(&mut self, slides: &[usize], on: bool) -> R<()> {
        self.group(|e| {
            for i in slides {
                if e.transition_sound_loops(*i) != on && e.transition_sound(*i).is_some() {
                    e.make(None, |e| {
                        transition::set_sound_loops(&mut e.touch(*i)?.0, on);
                        Ok(())
                    })?;
                }
            }
            Ok(())
        })
    }
    /// Whether slide `i` silences the sound that was playing.
    pub fn stops_sound(&mut self, i: usize) -> bool {
        self.xml(i).is_ok_and(|x| transition::stops_sound(&x.0.root.to_node()))
    }
    /// The parts of the file that slide `i` may be heard with: sounds, and videos.
    pub fn sound_parts(&mut self, i: usize) -> Vec<String> {
        let kinds = ["audio", "video", "media"];
        self.rels(i).map_or(vec![], |r| r.into_values().filter(|r| !r.external && kinds.contains(&r.kind.as_str())).map(|r| r.target).collect())
    }
    /// The sound slide `i` comes in with: relationship id and name.
    pub fn transition_sound(&mut self, i: usize) -> Option<(String, String)> {
        self.xml(i).ok().and_then(|x| transition::sound(&x.0.root.to_node()))
    }
    /// The sound a click on a shape makes in the show: relationship id and name.
    pub fn click_sound(&mut self, i: usize, id: u32) -> Option<(String, String)> {
        self.click_sounds(i).into_iter().find(|s| s.0 == id).map(|s| s.1)
    }
    /// The shapes of a slide that make a sound with a click.
    pub fn click_sounds(&mut self, i: usize) -> Vec<(u32, (String, String))> {
        let Ok(x) = self.xml(i) else { return vec![] };
        let of = |e: &ooxml::tree::Elem| {
            let mut s = e.clone();
            let h = cnvpr(sites_mut(&mut s).into_iter().next()?)?.child("hlinkClick")?;
            // That of a video plays it.
            if h.attr("action").is_some_and(|a| a.starts_with("ppaction://media")) {
                return None;
            }
            let snd = h.child("snd")?;
            Some((e.id, (snd.attr("embed")?, snd.attr("name").unwrap_or_default())))
        };
        let has = |e: &ooxml::tree::Elem| {
            let mut any = false;
            e.walk(&mut |e| any |= e.is("snd"));
            any
        };
        scoped(&x.0).into_iter().flat_map(|t| t.elems()).filter(|e| has(e)).filter_map(of).collect()
    }
    /// The sound a click on these shapes makes in the show (`None` takes it away); where it leads stays.
    pub fn set_click_sound(&mut self, i: usize, ids: &[u32], sound: Option<(Vec<u8>, String)>) -> R<()> {
        let sound = sound.map(|(b, n)| Ok::<_, String>((self.sound_part(b)?, clean(&n)))).transpose()?;
        self.make(None, |e| {
            let sound = sound.map(|(part, n)| Ok::<_, String>((e.sound_rel(i, &part)?, n))).transpose()?;
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            let r = prefix(&mut x.0.root, RNS, "r");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    let Some(c) = cnvpr(s) else { continue };
                    let mut h = match (c.child("hlinkClick").cloned(), &sound) {
                        (Some(h), _) => h,
                        (None, None) => continue,
                        (None, Some(_)) => {
                            let mut h = x.0.new(&format!("{pa}:hlinkClick"));
                            h.set_attr(&format!("{r}:id"), "");
                            h.set_attr("action", NO_ACTION);
                            h
                        }
                    };
                    if h.attr("action").is_some_and(|a| a.starts_with("ppaction://media")) {
                        return Err("el vídeo y el sonido ya usan el clic para reproducirse".into());
                    }
                    h.remove("snd");
                    if let Some((rel, name)) = &sound {
                        let mut s = x.0.new(&format!("{pa}:snd"));
                        s.set_attr(&format!("{r}:embed"), rel);
                        s.set_attr("name", name);
                        h.children.insert(0, Child::E(s));
                    }
                    c.remove("hlinkClick");
                    if sound.is_some() || h.attr("action").as_deref() != Some(NO_ACTION) {
                        insert(c, h, &["hlinkClick", "hlinkHover", "extLst"]);
                    }
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// A sound of slide `i` by its relationship, if it is inside the file and really is one.
    pub fn sound(&mut self, i: usize, rel: &str) -> Option<Vec<u8>> {
        let part = self.rels(i).ok()?.get(rel).filter(|r| !r.external)?.target.clone();
        self.q.part(&part).ok().filter(|b| is_wav(b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::Effect;

    pub fn wav() -> Vec<u8> {
        let mut b = b"RIFF\x64\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x40\0\0\0".to_vec();
        b.extend([128; 64]);
        b
    }

    #[test]
    fn a_transition_sound_goes_on() {
        let mut e = Editor::blank();
        e.duplicate(0).unwrap();
        // Without a sound there is nothing to repeat.
        e.set_transition_sound_loops(&[0], true).unwrap();
        assert!(!e.transition_sound_loops(0));
        e.set_transition_sound(&[0], Some((wav(), "in.wav".into()))).unwrap();
        e.set_transition_sound_loops(&[0], true).unwrap();
        e.transition_to_all(0).unwrap();
        let mut f = Editor::new(e.bytes().unwrap()).unwrap();
        assert!(f.transition_sound_loops(0) && f.transition_sound_loops(1));
        f.set_transition_sound_loops(&[1], false).unwrap();
        assert!(f.transition_sound(1).is_some() && !f.transition_sound_loops(1));
    }
    #[test]
    fn all_go_on_when_the_first_one_does() {
        let mut e = Editor::blank();
        e.duplicate(0).unwrap();
        e.duplicate(0).unwrap();
        e.set_advance(&[2], Some(9000)).unwrap();
        e.set_advance(&[0], Some(3000)).unwrap();
        e.set_by_click(&[0], false).unwrap();
        e.transition_to_all(0).unwrap();
        let mut f = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!([0, 1, 2].map(|i| (f.advance(i), f.by_click(i))), [(Some(3000), false); 3]);
        // One step, and one that waits for the click makes the others wait.
        e.undo(false);
        assert_eq!([0, 1, 2].map(|i| (e.advance(i), e.by_click(i))), [(Some(3000), false), (None, true), (Some(9000), true)]);
        e.transition_to_all(1).unwrap();
        assert_eq!([0, 1, 2].map(|i| (e.advance(i), e.by_click(i))), [(None, true); 3]);
    }
    #[test]
    fn a_click_makes_a_sound() {
        use crate::ClickAction;
        let mut e = Editor::blank();
        e.duplicate(0).unwrap();
        let id = e.insert_shape(0, 0, [0., 0., 50., 50.]).unwrap();
        e.set_click_sound(0, &[id], Some((wav(), "a<b.wav".into()))).unwrap();
        assert_eq!((e.click_action(0, id), e.click_sounds(0).len()), (None, 1));
        // Where it leads and what it says change without losing it, and the other way round.
        e.set_click_action_and_tip(0, &[id], Some(&ClickAction::Slide(1)), Some("go")).unwrap();
        let mut e = Editor::new(e.bytes().unwrap()).unwrap();
        let id = e.click_sounds(0)[0].0;
        let (rel, name) = e.click_sound(0, id).unwrap();
        assert_eq!((name.as_str(), e.sound(0, &rel)), ("a<b.wav", Some(wav())));
        e.set_click_action(0, &[id], None).unwrap();
        assert!(e.click_action(0, id).is_none() && e.click_sound(0, id).is_some());
        e.undo(false);
        e.set_click_sound(0, &[id], None).unwrap();
        assert_eq!((e.click_action(0, id), e.click_sound(0, id), e.click_tip(0, id).as_deref()), (Some(ClickAction::Slide(1)), None, Some("go")));
        // Alone, it goes with everything.
        e.set_click_action(0, &[id], None).unwrap();
        e.set_click_sound(0, &[id], Some((wav(), "x.wav".into()))).unwrap();
        e.set_click_sound(0, &[id], None).unwrap();
        assert!(!String::from_utf8(e.xml(0).unwrap().0.write()).unwrap().contains("hlinkClick"));
        assert!(e.set_click_sound(0, &[id], Some((b"not a sound".to_vec(), "x".into()))).is_err());
    }
    #[test]
    fn sounds_are_embedded_and_come_back() {
        let mut e = Editor::blank();
        let id = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
        e.set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
        assert!(e.set_animation_sound(0, 0, Some((b"ID3 not a wav, whatever its name says; long enough".to_vec(), "a.wav".into()))).is_err());
        e.set_animation_sound(0, 0, Some((wav(), "golpe & más.wav".into()))).unwrap();
        e.set_transition_sound(&[0], Some((wav(), "in.wav".into()))).unwrap();
        // Everything that changes around them leaves them there.
        e.set_animation_effect(0, 0, Effect::Zoom, false).unwrap();
        e.set_animation_timing(0, 0, 100, Some(900)).unwrap();
        let mut f = Editor::new(e.bytes().unwrap()).unwrap();
        let (rel, name) = f.animation_list(0)[0].sound.clone().unwrap();
        assert_eq!(name, "golpe & más.wav");
        assert_eq!(f.sound(0, &rel).unwrap(), wav());
        let (rel, name) = f.transition_sound(0).unwrap();
        assert_eq!((f.sound(0, &rel).unwrap(), name.as_str()), (wav(), "in.wav"));
        f.set_animation_sound(0, 0, None).unwrap();
        f.set_transition_sound(&[0], None).unwrap();
        assert!(f.animation_list(0)[0].sound.is_none() && f.transition_sound(0).is_none());
        f.undo(false);
        assert!(f.transition_sound(0).is_some());
    }
}
