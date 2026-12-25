use super::*;
use crate::animation::{Effect, Start};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
fn wav(n: u32) -> Vec<u8> {
    let mut w = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data".to_vec();
    w.extend(n.to_le_bytes());
    w.resize(w.len() + n as usize, 128);
    w
}
fn slide(e: &mut Editor) -> String {
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap()
}

#[test]
fn it_is_kept_as_powerpoint_does() {
    let mut e = Editor::blank();
    let (a, b) = (e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap(), e.insert_shape(0, 0, [80., 10., 50., 50.]).unwrap());
    e.set_effect(0, &[a], Some((Effect::Fade, false))).unwrap();
    e.set_effect(0, &[b], Some((Effect::Fade, false))).unwrap();
    let r = Recorded { ms: 12_345, clicks: vec![1500, 4000], voice: Some(Voice { wav: wav(16_000), icon: PNG.to_vec() }) };
    e.set_recorded(0, &r).unwrap();
    let mut f = Editor::new(e.bytes().unwrap()).unwrap();
    let c = f.media(0);
    assert_eq!((c.len(), c[0].video, f.narration(0)), (1, false, vec![c[0].shape]));
    assert_eq!(f.media_play(0, c[0].shape), MediaPlay { start: MediaStart::Auto, hide: true, ..Default::default() });
    assert_eq!((f.advance(0), f.recorded_clicks(0)), (Some(12_345), vec![1500, 4000]));
    assert_eq!(f.media_bytes(&c[0].part).unwrap(), wav(16_000));
    // The clicks are the same ones, after what starts by itself.
    assert_eq!(f.effects(0).len(), 3);
    let x = slide(&mut f);
    assert!(x.contains("<p:audio isNarration=\"1\">") && x.contains("p15:isNarration") && x.contains("p14:showEvtLst"), "{x}");
    assert!(x.find("<p:timing").unwrap() < x.rfind("<p:extLst").unwrap(), "{x}");
    let mut q = Package::from_bytes(f.bytes().unwrap()).unwrap();
    let props = String::from_utf8(q.part("ppt/presProps.xml").unwrap()).unwrap();
    assert!(props.contains("showNarration=\"1\"") && !props.contains("useTimings"), "{props}");
    // Again, without a voice: nothing is left of the one before. One step each.
    f.set_recorded(0, &Recorded { ms: 2000, clicks: vec![], voice: None }).unwrap();
    assert_eq!((f.media(0).len(), f.advance(0), f.recorded_clicks(0), f.effects(0).len()), (0, Some(2000), vec![], 2));
    let x = slide(&mut f);
    assert!(!x.contains("cMediaNode") && !x.contains("showEvtLst"), "{x}");
    f.undo(false);
    assert_eq!((f.narration(0).len(), f.recorded_clicks(0).len(), f.advance(0)), (1, 2, Some(12_345)));
    assert_eq!(f.clear_recorded(&[0, 1]).unwrap(), 1);
    assert_eq!((f.media(0).len(), f.advance(0), f.recorded_clicks(0)), (0, None, vec![]));
    assert_eq!(f.clear_recorded(&[0]).unwrap(), 0);
    f.undo(false);
    assert_eq!(f.narration(0).len(), 1);
}
#[test]
fn what_comes_by_itself_does_not_wait_for_it() {
    let mut e = Editor::blank();
    let a = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    e.set_effect(0, &[a], Some((Effect::Fade, false))).unwrap();
    e.set_animation_start(0, 0, Start::AfterPrevious).unwrap();
    e.set_recorded(0, &Recorded { ms: 5000, clicks: vec![], voice: Some(Voice { wav: wav(40_000), icon: PNG.to_vec() }) }).unwrap();
    let s = e.effects(0);
    assert_eq!((s.len(), s[0].len()), (1, 2));
    assert!(s[0][1].ini_ms <= 1, "{s:?}");
}
/// Other sounds of the slide stay, and so does what others keep in the slide.
#[test]
fn only_the_narration_goes() {
    let mut e = Editor::blank();
    let song = e.insert_media(0, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", "song.mp3", PNG.to_vec(), (60., 60.)).unwrap();
    let a = &mut e.touch(0).unwrap().0;
    let l = a.from_text("<p:extLst><p:ext uri=\"{BB962C8B-B14F-4D97-AF65-F5344CB8AC3E}\"/></p:extLst>");
    insert(&mut a.root, l, &["cSld", "clrMapOvr", "transition", "timing", "extLst"]);
    e.set_recorded(0, &Recorded { ms: 900, clicks: vec![5], voice: Some(Voice { wav: wav(800), icon: PNG.to_vec() }) }).unwrap();
    assert_eq!((e.media(0).len(), e.narration(0).len()), (2, 1));
    e.clear_recorded(&[0]).unwrap();
    assert_eq!(e.media(0).iter().map(|c| c.shape).collect::<Vec<_>>(), [song]);
    assert!(slide(&mut e).contains("{BB962C8B"));
}
/// One slide that cannot have it does not take away the others, and it is left as it was.
#[test]
fn a_slide_that_fails_goes_alone() {
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    // Without shapes there is nowhere to put the sound: it fails when the times are already in.
    e.touch(1).unwrap().0.root.child_mut("cSld").unwrap().remove("spTree");
    let before = source(&mut e, 1);
    let steps = e.last_step();
    let r = Recorded { ms: 700, clicks: vec![5], voice: Some(Voice { wav: wav(800), icon: PNG.to_vec() }) };
    let mut failed = vec![];
    e.group(|e| {
        failed.extend((0..3).filter(|k| e.set_recorded(*k, &r).is_err()));
        Ok(())
    }).unwrap();
    assert_eq!(failed, [1]);
    assert_eq!((source(&mut e, 1), e.advance(1)), (before, None));
    assert_eq!([0, 2].map(|k| (e.narration(k).len(), e.advance(k))), [(1, Some(700)); 2]);
    // All of it is one step.
    e.undo(false);
    assert_eq!((e.last_step(), e.advance(0), e.advance(2)), (steps, None, None));
}
#[test]
fn how_much_fits() {
    let mut e = Editor::blank();
    let before = e.room();
    assert!(before > 900 << 20 && before < ooxml::MAX_TOTAL);
    e.set_recorded(0, &Recorded { ms: 700, clicks: vec![], voice: Some(Voice { wav: wav(1_000_000), icon: PNG.to_vec() }) }).unwrap();
    let after = e.room();
    assert!((1_000_000..1_010_000).contains(&(before - after)), "{}", before - after);
    // The same once it is in a file.
    let b = e.bytes().unwrap();
    assert!((before - Editor::new(b).unwrap().room()).abs_diff(1_000_000) < 60_000);
}
fn source(e: &mut Editor, i: usize) -> Vec<u8> {
    e.xml(i).unwrap().0.write()
}
