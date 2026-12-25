use super::*;
use crate::ui::tests::Bench;
use presentation::animation::Effect;

fn wav() -> Vec<u8> {
    let mut w = b"RIFF\x64\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x40\0\0\0".to_vec();
    w.extend([128; 64]);
    w
}
fn with_shape() -> (Bench, u32) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.paint();
    let v = b.app.slides().unwrap();
    let id = v.editor.as_mut().unwrap().insert_shape(0, 0, [200., 200., 100., 80.]).unwrap();
    v.sel = vec![id];
    b.paint();
    (b, id)
}
fn list(b: &mut Bench) -> Vec<PaneEffect> {
    b.app.slides().unwrap().editor.as_mut().unwrap().animation_list(0)
}

#[test]
fn any_effect_can_be_added_and_its_options_changed() {
    let (mut b, id) = with_shape();
    b.app.make(Action::Impress(Op::Extra(OpX::AddEffect)));
    b.paint();
    b.app.dialog_action(Act::Choose(NEW_CLASS, 3));
    b.app.dialog_action(Act::Choose(NEW_EFFECT, 6));
    b.paint();
    b.app.dialog_action(Act::Accept);
    let l = list(&mut b);
    assert_eq!((l[0].shape, l[0].effect), (Some(id), Some(Effect::Path(37))));

    let tmp = testdir::TempDir::new("effect-sound");
    let file = tmp.join("golpe.wav");
    std::fs::write(&file, wav()).unwrap();
    b.app.make(Action::Impress(Op::Extra(OpX::AnimationPane)));
    b.app.dialog_action(Act::Button(26));
    b.app.dialog_action(Act::Choose(REPEAT, 6));
    b.app.dialog_action(Act::Toggle(REVERSE));
    b.app.dialog_action(Act::Button(CHOOSE));
    b.paint();
    // The chooser is asked for once, and what comes back is for the dialog, not a new clip.
    let Some(WindowCommand::Sound(tab)) = b.app.show_command() else { panic!("asks for a file") };
    assert!(b.app.show_command().is_none());
    std::fs::write(tmp.join("no.wav"), b"RIFF nothing").unwrap();
    b.app.slides_media(tab, tmp.join("no.wav"));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog_action(Act::Button(CHOOSE));
    b.app.show_command();
    b.app.slides_media(tab, file);
    b.paint();
    b.app.dialog_action(Act::Accept);
    let l = list(&mut b);
    assert_eq!((l[0].options.repeat, l[0].options.auto_reverse), (Repeat::UntilClick, true));
    assert_eq!(l[0].sound.as_ref().map(|s| s.1.as_str()), Some("golpe.wav"));
    // Back in the pane; the options and the sound are one step.
    assert!(b.app.dialog.is_some());
    b.app.close_dialog();
    b.app.make(Action::Undo);
    let l = list(&mut b);
    assert!(l[0].sound.is_none() && l[0].options.repeat == Repeat::Once);
}

#[test]
fn a_path_is_drawn_with_the_mouse() {
    let (mut b, id) = with_shape();
    b.app.make(Action::Impress(Op::Extra(OpX::DrawPath)));
    let s = b.app.slides().unwrap().position;
    let p = |x: f32, y: f32| (s.ox + x * s.k, s.oy + y * s.k);
    let (x, y) = p(250., 240.);
    b.app.slides_click(x, y, Mods { ctrl: false, shift: false, alt: false }, 1);
    for k in 1..20 {
        let (x, y) = p(250. + 10. * k as f32, 240. + if k > 10 { 5. * (k - 10) as f32 } else { 0. });
        b.app.slides_drag(x, y);
    }
    b.paint();
    b.app.slides_release(x, y);
    let l = list(&mut b);
    assert_eq!((l[0].shape, l[0].effect), (Some(id), Some(Effect::Path(0))));
    let v = b.app.slides().unwrap();
    assert!(v.extra.path.is_none() && v.sel == [id]);
    // It is seen with the shape picked, and only then.
    let lines = |b: &mut Bench| {
        let (mut o, t) = (vec![], b.app.theme());
        b.app.slides().unwrap().motion_layer(&mut o, &t);
        o.len()
    };
    let with = lines(&mut b);
    assert!(with > 3);
    b.app.slides().unwrap().sel.clear();
    assert_eq!(lines(&mut b), 0);
    b.app.slides().unwrap().sel = vec![id];
    assert_eq!(lines(&mut b), with);
    // Esc drops it.
    b.app.make(Action::Impress(Op::Extra(OpX::DrawPath)));
    b.app.key(Key::Esc, Mods { ctrl: false, shift: false, alt: false }, None);
    assert!(b.app.slides().unwrap().extra.path.is_none());
}

#[test]
fn what_comes_after_an_effect_is_chosen() {
    let (mut b, id) = with_shape();
    b.app.slides().unwrap().editor.as_mut().unwrap().set_effect(0, &[id], Some((Effect::Fade, false))).unwrap();
    let mut choose = |acts: &[Act]| {
        b.app.make(Action::Impress(Op::Extra(OpX::AnimationPane)));
        b.app.dialog_action(Act::Button(26));
        for a in acts {
            b.app.dialog_action(a.clone());
            b.paint();
        }
        b.app.dialog_action(Act::Accept);
        b.app.close_dialog();
        list(&mut b)[0].options.after
    };
    assert_eq!(choose(&[Act::Choose(AFTER, 1)]), Some(After { dim: Some(DIMMED), next: true }));
    assert_eq!(choose(&[Act::Color(DIM, Some(0x102030))]), Some(After { dim: Some(0x102030), next: true }));
    assert_eq!(choose(&[]), Some(After { dim: Some(0x102030), next: true }));
    assert_eq!(choose(&[Act::Choose(AFTER, 2)]), Some(After { dim: None, next: false }));
    assert_eq!(choose(&[Act::Choose(AFTER, 3)]), Some(After { dim: None, next: true }));
    assert_eq!(choose(&[Act::Choose(AFTER, 0)]), None);
}
