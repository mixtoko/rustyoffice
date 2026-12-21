//! Masters, guides and own glue points go to ODF and back.
use presentation::edit::*;

fn masters(e: &mut Editor) -> Vec<String> {
    e.ensure_masters();
    e.masters().iter().filter(|m| m.class == MasterKind::Master).map(|m| m.name.clone()).collect()
}
pub fn sample() -> (Vec<u8>, u32) {
    let mut e = Editor::blank();
    e.ensure_masters();
    e.rename_master(MASTER, "First").unwrap();
    let second = e.new_master(false).unwrap();
    e.rename_master(second, "Second").unwrap();
    e.set_background(second, Background::Color(0xDDEEFF)).unwrap();
    let third = e.new_master(false).unwrap();
    e.rename_master(third, "Without slides").unwrap();
    // The second slide, with the second master.
    e.new_slide(Some(0), 7).unwrap();
    e.set_guides(vec![Guide { vertical: true, at: 100. }, Guide { vertical: false, at: 300. }]).unwrap();
    let a = e.insert_geometry(1, "a", "rect", [100., 100., 100., 100.]).unwrap();
    let b = e.insert_geometry(1, "b", "ellipse", [400., 300., 100., 100.]).unwrap();
    e.add_glue_point(1, a, (120., 170.)).unwrap();
    let g = e.draw(1, &mut render::Fonts::default()).unwrap().1.iter().find(|f| f.id == a).unwrap().glue[0];
    let ends = [Some(Union { shape: a, position: glue_site(0, g, (false, false)) }), Some(Union { shape: b, position: 1 })];
    let c = e.insertar_conector(1, (120., 170.), (400., 350.), ["none", "triangle"], ends, ConnectorKind::Straight).unwrap();
    (e.bytes().unwrap(), c)
}
#[test]
fn masters_guides_and_glue_points() {
    let (b, _) = sample();
    let odp = super::from_pptx(&b).unwrap().bytes;
    let back = super::to_pptx(&odp).unwrap().bytes;
    let mut e = Editor::new(back).unwrap();
    assert_eq!(masters(&mut e), ["First", "Second", "Without slides"]);
    let g = e.guides();
    assert!(g.len() == 2 && g[0].vertical && (g[0].at - 100.).abs() < 0.2 && (g[1].at - 300.).abs() < 0.2, "{g:?}");
    let v = e.draw(1, &mut render::Fonts::default()).unwrap().1;
    let a = v.iter().find(|f| !f.glue.is_empty()).unwrap();
    assert!((a.glue[0].0 - 0.2).abs() < 0.01 && (a.glue[0].1 - 0.7).abs() < 0.01);
    let joined: Vec<_> = v.iter().map(|f| e.joins(1, f.id)[0]).collect();
    assert!(joined.contains(&Some(Union { shape: a.id, position: 5 })), "{joined:?}");
    // The names do not grow each time it is saved.
    let odp = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let mut e = Editor::new(super::to_pptx(&odp).unwrap().bytes).unwrap();
    assert_eq!(masters(&mut e), ["First", "Second", "Without slides"]);
}
/// Files to look at in LibreOffice, in the folder `DESIGN_SAMPLES`.
#[test]
#[ignore]
fn write_samples() {
    let Ok(d) = std::env::var("DESIGN_SAMPLES") else { return };
    let (b, _) = sample();
    std::fs::write(format!("{d}/designs.odp"), super::from_pptx(&b).unwrap().bytes).unwrap();
    std::fs::write(format!("{d}/designs.odg"), super::from_pptx_drawing(&b).unwrap().bytes).unwrap();
    std::fs::write(format!("{d}/designs.pptx"), b).unwrap();
}
