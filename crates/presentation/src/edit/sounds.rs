//! Sounds of effects and transitions: WAV files embedded in the presentation, as PowerPoint and
//! Impress keep them.
use super::{add_rel, Editor, R};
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
    /// Every slide comes in like slide `i`, sound included.
    pub fn transition_to_all(&mut self, i: usize) -> R<()> {
        let t = self.transition(i);
        let sound = self.transition_sound(i).and_then(|(r, n)| Some((self.sound(i, &r)?, n)));
        let others: Vec<usize> = (0..self.num()).filter(|k| *k != i).collect();
        self.group(|e| {
            others.iter().try_for_each(|k| e.set_transition(*k, t))?;
            // The ones that have no sound to lose are left alone.
            let others: Vec<usize> = others.into_iter().filter(|k| sound.is_some() || e.transition_sound(*k).is_some()).collect();
            e.set_transition_sound(&others, sound)
        })
    }
    /// The sound slide `i` comes in with: relationship id and name.
    pub fn transition_sound(&mut self, i: usize) -> Option<(String, String)> {
        self.xml(i).ok().and_then(|x| transition::sound(&x.0.root.to_node()))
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
