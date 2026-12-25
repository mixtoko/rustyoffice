//! The narration of a slide, as PowerPoint keeps it: a sound that starts by itself, marked as
//! narration in its picture (`p15:isNarration`) and in the slide's timing (`isNarration`); how long
//! the slide stays (`advTm`); and when each click came (`p14:showEvtLst`).
use super::*;
use crate::animation;

/// Extensions of a slide with what happened while it was recorded: its events, and the laser.
const EVENTS: &str = "{E180D4A7-C9FB-4DFB-919C-405C955672EB}";
const LASER: &str = "{3A86A75C-4F4B-4683-9AE1-C65F6400EC91}";
const P14: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";
/// That of the picture of a narration.
const IS_NARRATION: &str = "{42D2F446-02D8-4167-A562-619A0277C38B}";
const P15: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
/// Most clicks kept of a slide, and the longest time told, in milliseconds.
const MAX_CLICKS: usize = 2000;
const MAX_TIME: u32 = 24 * 3_600_000;
/// Side of the loudspeaker in the corner, in points.
const ICON: f32 = 24.;

/// What was recorded of a slide.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recorded {
    /// How long it was in view, in milliseconds.
    pub ms: u32,
    /// When each click of its effects came, from its beginning. What starts by itself is none.
    pub clicks: Vec<u32>,
    pub voice: Option<Voice>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Voice {
    pub wav: Vec<u8>,
    /// What is seen of it on the slide, a PNG.
    pub icon: Vec<u8>,
}

fn yes(v: Option<String>) -> bool {
    matches!(v.as_deref(), Some("1" | "true"))
}
/// `cNvPr` ids of the sounds that are narration.
fn narrations(root: &Elem) -> Vec<String> {
    let list = root.child("timing").and_then(|t| t.child("tnLst")).and_then(|l| l.child("par")).and_then(animation::children_of);
    let mut v: Vec<String> = list.into_iter().flat_map(|l| l.elems()).filter(|e| yes(e.attr("isNarration"))).filter_map(animation::clip_of).collect();
    for f in animation::every_shape(root).into_iter().filter(|f| f.is("pic")) {
        let Some(nv) = f.child("nvPicPr") else { continue };
        let mut said = false;
        nv.walk(&mut |e| said |= e.is("isNarration") && yes(e.attr("val")));
        v.extend(nv.child("cNvPr").and_then(|c| c.attr("id")).filter(|id| said && !v.contains(id)));
    }
    v
}
fn clicks(root: &Elem) -> Vec<u32> {
    let mut v = vec![];
    if let Some(l) = root.child("extLst") {
        l.walk(&mut |e| {
            if e.is("triggerEvt") && e.attr("type").as_deref() == Some("onNext") && v.len() < MAX_CLICKS {
                v.extend(e.attr("time").and_then(|t| t.parse::<u32>().ok()).map(|t| t.min(MAX_TIME)));
            }
        });
    }
    v.sort_unstable();
    v
}
fn set_clicks(a: &mut Tree, times: &[u32]) {
    let p = a.root.prefix().to_string();
    if let Some(l) = a.root.child_mut("extLst") {
        l.children.retain(|h| !matches!(h, Child::E(e) if matches!(e.attr("uri").as_deref(), Some(EVENTS | LASER))));
        if l.elems().next().is_none() {
            a.root.remove("extLst");
        }
    }
    if times.is_empty() {
        return;
    }
    // They are of the whole slide, that is, of the tree of its shapes.
    let id = a.root.child("cSld").and_then(|c| c.child("spTree")).and_then(|t| t.child("nvGrpSpPr")).and_then(|n| n.child("cNvPr")).and_then(|c| c.attr("id")).and_then(|i| i.parse::<u32>().ok()).unwrap_or(1);
    let list: String = times.iter().take(MAX_CLICKS).map(|t| format!("<p14:triggerEvt type=\"onNext\" time=\"{t}\" objId=\"{id}\"/>")).collect();
    let e = a.from_text(&format!("<{p}:ext uri=\"{EVENTS}\"><p14:showEvtLst xmlns:p14=\"{P14}\">{list}</p14:showEvtLst></{p}:ext>"));
    if a.root.child("extLst").is_none() {
        let l = a.new(&format!("{p}:extLst"));
        insert(&mut a.root, l, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    }
    if let Some(l) = a.root.child_mut("extLst") {
        l.children.push(Child::E(e));
    }
}

impl Editor {
    /// The sounds of slide `i` that are its narration, by their shapes.
    pub fn narration(&mut self, i: usize) -> Vec<u32> {
        let Ok(x) = self.xml(i) else { return vec![] };
        let ids = narrations(&x.0.root);
        if ids.is_empty() {
            return vec![];
        }
        let shapes = animation::shapes(&x.0.root);
        ids.iter().filter_map(|id| shapes.get(id).copied()).collect()
    }
    /// When each click came while slide `i` was recorded.
    pub fn recorded_clicks(&mut self, i: usize) -> Vec<u32> {
        self.xml(i).map(|x| clicks(&x.0.root)).unwrap_or_default()
    }
    /// Bytes that can still be put in the file so that it can be opened again.
    pub fn room(&mut self) -> u64 {
        // The slides themselves grow a little too, and so does what is written of them.
        const SPARE: u64 = 64 << 20;
        ooxml::MAX_TOTAL.saturating_sub(self.q.weight()).saturating_sub(SPARE)
    }
    /// Puts what was recorded of slide `i` instead of what it had. Undone in one step; if it fails, it is left
    /// as it was.
    pub fn set_recorded(&mut self, i: usize, r: &Recorded) -> R<()> {
        self.all_or_nothing(|e| {
            e.remove_voice(i)?;
            e.make(None, |e| {
                let a = &mut e.touch(i)?.0;
                set_clicks(a, &r.clicks);
                transition::set_advance(a, Some(r.ms.clamp(1, MAX_TIME)));
                Ok(())
            })?;
            e.play_recorded()?;
            let Some(v) = &r.voice else { return Ok(()) };
            let id = e.insert_media(i, v.wav.clone(), "wav", "audio/wav", &ooxml::word("Narración"), v.icon.clone(), (ICON, ICON))?;
            let (w, h) = e.size_of(i);
            e.set_boxes(i, &[(id, [w - ICON * 1.5, h - ICON * 1.5, ICON, ICON])])?;
            e.make(None, |e| {
                let a = &mut e.touch(i)?.0;
                let spid = animation::own_ids(&a.root, &[id]).into_iter().next().ok_or("no se puede")?;
                // What comes after it does not wait until it ends.
                media::set_play(a, &spid, false, &MediaPlay { start: MediaStart::Auto, hide: true, ..Default::default() }, 1)?;
                mark(a, id, &spid)
            })
        })
    }
    fn remove_voice(&mut self, i: usize) -> R<()> {
        let v = self.narration(i);
        if v.is_empty() { Ok(()) } else { self.take_out(i, &v) }
    }
    /// Takes away the narration, the times and the clicks of those slides. How many had something.
    pub fn clear_recorded(&mut self, slides: &[usize]) -> R<usize> {
        let mut n = 0;
        self.group(|e| {
            for &i in slides {
                if e.narration(i).is_empty() && e.advance(i).is_none() && e.recorded_clicks(i).is_empty() {
                    continue;
                }
                e.remove_voice(i)?;
                e.make(None, |e| {
                    let a = &mut e.touch(i)?.0;
                    set_clicks(a, &[]);
                    transition::set_advance(a, None);
                    Ok(())
                })?;
                n += 1;
            }
            Ok(())
        })?;
        Ok(n)
    }
}
/// Says that a sound is narration, in its picture and in the timing.
fn mark(a: &mut Tree, id: u32, spid: &str) -> R<()> {
    let p = a.root.prefix().to_string();
    let ext = a.from_text(&format!("<{p}:ext uri=\"{IS_NARRATION}\"><p15:isNarration xmlns:p15=\"{P15}\" val=\"1\"/></{p}:ext>"));
    let list = a.root.child_mut("timing").and_then(animation::root_list).ok_or("no se puede")?;
    let node = list.elems_mut().find(|e| animation::clip_of(e).as_deref() == Some(spid)).ok_or("no se puede")?;
    node.set_attr("isNarration", "1");
    let t = scoped_mut(a).ok_or("diapositiva sin formas")?;
    let shape = t.elems_mut().find(|f| f.id == id).ok_or("no se puede")?;
    let l = shape.child_mut("nvPicPr").and_then(|n| n.child_mut("nvPr")).and_then(|n| n.child_mut("extLst")).ok_or("no se puede")?;
    l.children.push(Child::E(ext));
    Ok(())
}

#[cfg(test)]
#[path = "narration_tests.rs"]
mod tests;
