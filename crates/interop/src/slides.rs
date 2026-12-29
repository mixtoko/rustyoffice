//! Presentations and drawings: everything RustyImpress and RustyDraw can put in one.
use crate::{wav, Sample, PNG};
use ooxml::drawing_scale::{MeasureLook, MeasurePlace, Unit};
use presentation::animation::{Effect, Start};
use presentation::edit::*;
use presentation::transition::{Direction, Kind, Transition};
use presentation::{ClickAction, FillLook, Gradient, Shadow, Shine, Spread, Way};
use render::Fonts;

type R = Result<(), String>;
type Feature = (&'static str, &'static [(&'static str, usize)], &'static [&'static str], fn(&mut Editor, usize) -> R);

const BOX: [f32; 4] = [100., 100., 200., 100.];
const P0: BodyPos = BodyPos { p: 0, i: 0 };

/// Writes in a shape and gives back its body, that is another once it has text.
fn write(e: &mut Editor, i: usize, id: u32, t: &str, f: &[TextFormat]) -> Result<u32, String> {
    let body = body_of(e, i, id)?;
    let z = e.text_end(i, body);
    e.write(i, id, body, z, z, t, f).map(|x| x.0)
}
fn body_of(e: &mut Editor, i: usize, id: u32) -> Result<u32, String> {
    let (_, v) = e.draw(i, &mut Fonts::default())?;
    v.iter().find(|s| s.id == id).ok_or("no shape")?.text.as_ref().map(|t| t.body).ok_or_else(|| "no text".into())
}
fn text(e: &mut Editor, i: usize, t: &str) -> Result<(u32, u32), String> {
    let id = e.insert_text_box(i, BOX)?;
    let b = write(e, i, id, t, &[])?;
    Ok((id, b))
}
fn rects(e: &mut Editor, i: usize, n: usize) -> Result<Vec<(u32, [f32; 4])>, String> {
    (0..n)
        .map(|k| {
            let c = [60. + 130. * k as f32, 80., 100., 60.];
            let id = e.insert_shape(i, k % SHAPES.len(), c)?;
            Ok((id, c))
        })
        .collect()
}

/// What goes both in slides and in drawings.
const BOTH: &[Feature] = &[
    ("letters", &[("fo:font-weight=\"bold\"", 1), ("line-through", 1), ("xlink:href=\"https://example.org/?a=1&amp;b=2\"", 1)], &["Texto", "negrita"], |e, i| {
        let (id, mut b) = text(e, i, "Texto & <más> \"x\"\u{1} ")?;
        for (t, f) in [
            ("negrita", vec![TextFormat::Bold(true)]),
            ("cursiva", vec![TextFormat::Italic(true)]),
            ("subrayado", vec![TextFormat::Underline(true)]),
            ("tachado", vec![TextFormat::Strike(true)]),
            ("ondas", vec![TextFormat::UnderlineKind(Some(document::Underline::Wave), Some(0xFF0000))]),
            ("alto", vec![TextFormat::Baseline(1)]),
            ("versal", vec![TextFormat::Caps(1)]),
            ("ancho", vec![TextFormat::Spacing(4.)]),
            ("color", vec![TextFormat::Color(Some(0xCC0000)), TextFormat::Highlight(Some(0xFFFF00)), TextFormat::Size(30.), TextFormat::Font("Liberation Serif".into())]),
        ] {
            b = write(e, i, id, t, &f)?;
            write(e, i, id, " ", &[TextFormat::Clear])?;
        }
        e.link(i, id, b, P0, BodyPos { p: 0, i: 5 }, Some(&ClickAction::Web("https://example.org/?a=1&b=2".into()))).map(drop)
    }),
    ("paragraphs", &[("<text:list", 1), ("fo:text-align=\"center\"|fo:text-align=\"end\"", 1)], &["primero", "tercero"], |e, i| {
        let (id, b) = text(e, i, "primero\nsegundo\ntercero\ncuarto")?;
        let b = e.paragraphs(i, id, b, 0, 0, ParaFormat::Bullet(1), &[])?;
        let b = e.paragraphs(i, id, b, 1, 1, ParaFormat::Number(NUMBERS[0].1, 3), &[])?;
        let b = e.paragraphs(i, id, b, 2, 2, ParaFormat::Align(1), &[])?;
        e.paragraphs(i, id, b, 3, 3, ParaFormat::Sign('✓'), &[]).map(drop)
    }),
    ("paragraph-look", &[("fo:margin-right=\"1", 1), ("<style:tab-stop ", 4), ("style:type=\"center\"", 1), ("style:type=\"right\"", 1), ("style:type=\"char\"", 1), ("text:bullet-char=\"✿\"", 1), ("fo:font-size=\"150%\"", 1), ("fo:color=\"#cc0000\"", 1)], &["con viñeta", "2,5"], |e, i| {
        let (id, b) = text(e, i, "con viñeta\n\ta\tb\t1\t2,5\nderecha\njustificada, con texto para que haya varias líneas y se vea en ellas")?;
        let b = e.paragraphs(i, id, b, 0, 0, ParaFormat::Sign('✿'), &[])?;
        let b = e.paragraphs(i, id, b, 0, 0, ParaFormat::SignLook { color: Some(Some(0xCC0000)), size: Some(1.5) }, &[])?;
        let b = e.paragraphs(i, id, b, 1, 1, ParaFormat::Tabs(vec![(40., 0), (80., 1), (130., 2), (170., 3)].into()), &[])?;
        let b = e.paragraphs(i, id, b, 2, 2, ParaFormat::Align(2), &[])?;
        let b = e.paragraphs(i, id, b, 3, 3, ParaFormat::Align(3), &[])?;
        e.paragraphs(i, id, b, 3, 3, ParaFormat::Right(28.35), &[]).map(drop)
    }),
    ("text-frame", &[("fo:column-count=\"2\"", 1)], &["columnas"], |e, i| {
        let (id, _) = text(e, i, "en dos columnas de texto")?;
        e.set_text_frame(i, &[id], FrameChange { insets: [Some(10.); 4], fit: Some(presentation::Fit::Shrink), wrap: Some(true), anchor: Some(1), columns: Some(2), gap: Some(12.), ..Default::default() })
    }),
    ("text-ways", &[("style:writing-mode=\"tb-rl\"|style:rotation-angle=|bt-lr", 1)], &["girado"], |e, i| {
        for way in [Way::Down, Way::Up, Way::Stacked] {
            let (id, _) = text(e, i, "girado")?;
            e.set_text_frame(i, &[id], FrameChange { way: Some(way), centered: Some(true), ..Default::default() })?;
        }
        Ok(())
    }),
    ("fields", &[("<text:page-number", 1), ("<text:date|<presentation:date-time", 1), ("<text:page-count", 1), ("<text:time", 1), ("<text:file-name", 1), ("<text:author-name|<text:initial-creator|<text:creator", 1)], &["Campos"], |e, i| {
        let (id, mut b) = text(e, i, "Campos ")?;
        for (_, f) in TextField::ALL {
            let z = e.text_end(i, b);
            b = e.insert_field(i, id, b, z, z, f, &[])?.0;
        }
        Ok(())
    }),
    ("shapes", &[("<draw:custom-shape ", 7), ("Dentro", 5)], &["Dentro"], |e, i| {
        for k in 0..SHAPES.len() {
            let id = e.insert_shape(i, k, [20. + 90. * k as f32, 100., 80., 60.])?;
            if body_of(e, i, id).is_ok() {
                write(e, i, id, "Dentro & <x>", &[])?;
            }
        }
        for (k, p) in ["star5", "wedgeRoundRectCallout", "flowChartDecision", "cloud", "leftRightArrow", "cube", "can", "smileyFace", "curvedRightArrow", "chord"].into_iter().enumerate() {
            e.insert_geometry(i, p, p, [20. + 60. * k as f32, 250., 50., 50.])?;
        }
        Ok(())
    }),
    ("shape-looks", &[("draw:fill=\"gradient\"", 1), ("draw:fill=\"hatch\"", 1), ("draw:fill=\"bitmap\"", 1), ("draw:shadow=\"visible\"", 1), ("draw:opacity=", 1), ("draw:stroke=\"dash\"", 1)], &[], |e, i| {
        let v = rects(e, i, 5)?;
        let id = |k: usize| [v[k].0];
        e.set_fill(i, &id(0), &FillLook::Gradient(Gradient { angle: 30., ..Gradient::two(0xFF0000, 0x0000FF) }), 0.)?;
        e.set_fill(i, &id(1), &FillLook::Gradient(Gradient { spread: Spread::Radial, ..Gradient::two(0xFF0000, 0x0000FF) }), 0.2)?;
        e.set_fill(i, &id(2), &FillLook::Hatch { color: 0x00AA00, back: Some(0xFFFFEE), angle: 45., distance: 6., lines: 2 }, 0.)?;
        e.set_picture_fill(i, &id(3), PNG.to_vec(), "png")?;
        e.set_transparency(i, &id(4), 50)?;
        e.set_shadow(i, &id(0), Some(Shadow { color: 0x102030, opacity: 0.5, blur: 6., distance: 10., angle: 45. }))?;
        e.set_corner(i, &[v[1]], 12.)?;
        let c = LineChange { on: Some(true), width: Some(3.), color: Some(0xAA0000), transparency: Some(0.3), dash: Some("dashDot"), cap: Some("rnd"), join: Some("bevel"), ..Default::default() };
        e.change_line(i, &id(4), &[(v[4].0, 1.)], &c)?;
        e.rotate_shapes(i, &[(v[2].0, v[2].1, 33.)])?;
        e.flip_shapes(i, &id(3), true)
    }),
    ("more-looks", &[("draw:style=\"axial\"|<loext:gradient-stop", 1), ("draw:style=\"rectangular\"|draw:style=\"square\"", 1), ("draw:fill=\"bitmap\"", 1), ("glow-radius=", 1), ("softedge-radius=", 1)], &[], |e, i| {
        let v = rects(e, i, 5)?;
        let id = |k: usize| [v[k].0];
        e.set_fill(i, &id(0), &FillLook::Gradient(Gradient { spread: Spread::Mirrored, angle: 90., ..Gradient::two(0xFF0000, 0x0000FF) }), 0.)?;
        e.set_fill(i, &id(1), &FillLook::Gradient(Gradient { spread: Spread::Rectangular, focus: [0.25, 0.75, 0.25, 0.75], ..Gradient::two(0xFF0000, 0x0000FF) }), 0.)?;
        e.set_fill(i, &id(2), &FillLook::Pattern { prst: "lgCheck", front: 0x00AA00, back: 0xFFFFEE }, 0.)?;
        e.set_picture_fill(i, &id(3), PNG.to_vec(), "png")?;
        e.set_picture_place(i, &[v[3]], PicturePlace::Tiled { size: [50., 100.], corner: 4, moved: [0.; 2] })?;
        e.set_shine(i, &[(v[4].0, None)], Shine { glow: Some((0xFFAA00, 0.6, 8.)), soft: Some(4.), mirror: false }, [true; 3])
    }),
    ("lines", &[("<draw:connector |<draw:line ", 4), ("draw:marker-end=", 1), ("draw:start-shape=", 1)], &[], |e, i| {
        let v = rects(e, i, 3)?;
        e.insert_line(i, (10., 10.), (200., 60.), ["oval", "triangle"], [None, None])?;
        for (k, kind) in ConnectorKind::ALL.into_iter().enumerate() {
            let joins = [Some(Union { shape: v[0].0, position: 3 }), Some(Union { shape: v[1 + k % 2].0, position: 1 })];
            e.insertar_conector(i, (0., 0.), (1., 1.), ["none", ARROWHEADS[1 + k].1], joins, kind)?;
        }
        Ok(())
    }),
    ("curves", &[("<draw:path |<draw:polyline |<draw:polygon |<draw:custom-shape ", 3)], &[], |e, i| {
        e.insert_freeform(i, &[(10., 300.), (60., 350.), (90., 310.), (150., 380.)], false)?;
        e.insert_freeform(i, &[(200., 300.), (260., 350.), (290., 310.)], true)?;
        let v = rects(e, i, 2)?;
        e.to_curves(i, &[v[0].0])?;
        e.insert_ink(&[(i, vec![InkStroke { points: vec![(10., 10.), (50., 60.), (90., 20.)], color: 0xE03131, width: 3., opacity: 0.5 }])])
    }),
    ("diagrams", &[("<draw:connector ", 6), ("<draw:g ", 5)], &["Dirección", "Ventas & más"], |e, i| {
        use ooxml::diagram::{from_lines, Diagram, Kind};
        let (w, h) = e.size_of(i);
        for (k, kind) in Kind::ALL.into_iter().enumerate() {
            let at = [w * (0.02 + 0.33 * (k % 3) as f32), h * (0.05 + 0.48 * (k / 3) as f32), w * 0.3, h * 0.42];
            e.put_diagram(i, None, &Diagram { kind, items: from_lines(crate::LIST) }, at, 20., &mut Fonts::default(), None)?;
        }
        Ok(())
    }),
    ("group", &[("<draw:g", 2)], &["agrupada"], |e, i| {
        let v = rects(e, i, 3)?;
        write(e, i, v[0].0, "agrupada", &[])?;
        let g = e.group_shapes(i, &v[..2])?;
        e.group_shapes(i, &[(g, [60., 80., 230., 60.]), v[2]]).map(drop)
    }),
    ("pictures", &[("<draw:image", 1), ("<svg:title>Título & <1></svg:title>|<svg:title>Título &amp; &lt;1&gt;</svg:title>", 1), ("<svg:desc>Un gato", 1), ("loext:decorative=\"true\"", 1)], &[], |e, i| {
        let r = rects(e, i, 1)?;
        e.set_decorative(i, r[0].0, true)?;
        let id = e.insert_image(i, PNG.to_vec(), "png", 200, 150)?;
        e.set_labels(i, id, &["Foto & <1>".into(), "Título & <1>".into(), "Un gato \"gris\"".into()])?;
        e.set_crop(i, id, [0.1, 0.1, 0.2, 0.], [100., 100., 200., 150.])
    }),
    ("table", &[("<table:table>|<table:table ", 1), ("celda", 3), ("table:number-columns-spanned=\"2\"", 1)], &["celda"], |e, i| {
        let c = |t: &str| NewCell { text: t.into(), bold: true, italic: false, color: Some(0xAA0000), fill: Some(0xFFFFCC), align: "ctr", ..Default::default() };
        let id = e.insert_cells(i, &[vec![c("celda <1>"), c("celda & 2")], vec![c("celda 3"), c("")], vec![c("x"), c("y")]])?;
        e.merge_cells(i, id, CellRange { row: 2, col: 0, last_row: 2, last_col: 1 })?;
        let b: Border = Some((2., 0x0000AA, 0));
        e.set_cells(i, id, CellRange { row: 0, col: 0, last_row: 0, last_col: 1 }, CellChange { fill: Some(Some(0xDDDDFF)), outside: [Some(b); 4], ..Default::default() })
    }),
    ("chart", &[("<chart:chart ", 1)], &["serieA"], |e, i| {
        let g = ooxml::chart::preset::sample(0, &["serieA", "serieB", "serieC"], &["a", "b", "c", "d"], &Default::default());
        let b = ooxml::chart::data::book(&ooxml::chart::data::table(&g).rows).map_err(|e| e.to_string())?;
        e.insert_chart(i, &g, b, &mut Fonts::default()).map(drop)
    }),
    ("wordart", &[("draw:type=\"fontwork|draw:type=\"mso-spt|draw:type=\"ooxml-text", 1)], &["Rótulo"], |e, i| e.insert_fontwork(i, &render::fontwork::GALLERY[3], "Rótulo", BOX).map(drop)),
    ("comments", &[("<officeooo:annotation |<office:annotation ", 2)], &["Un comentario"], |e, i| {
        e.add_comment(i, "Ana <a> & co", "Un comentario\ncon <dos> & líneas", (30., 30.))?;
        e.add_comment(i, "Luis", "Otro", (60., 30.)).map(drop)
    }),
    ("background", &[("draw:fill=\"solid\"", 1)], &[], |e, i| e.set_background(i, Background::Color(0xDDEEFF))),
    ("picture-background", &[("draw:fill=\"bitmap\"", 1)], &[], |e, i| e.set_background(i, Background::Image(PNG.to_vec(), "png".into()))),
];

const SLIDES: &[Feature] = &[
    ("bullets", &[("presentation:class=\"title\"", 1)], &["Reunión de abril", "Punto 9"], |e, i| {
        // More text than fits: the letters are made smaller.
        let (_, v) = e.draw(i, &mut Fonts::default())?;
        let v: Vec<u32> = v.iter().filter(|s| s.placeholder.is_some() && s.text.is_some()).map(|s| s.id).collect();
        let points: Vec<String> = (1..=9).map(|k| format!("Punto {k} de la reunión, con lo que se acordó en la anterior y lo que queda por hacer")).collect();
        for (id, t) in v.iter().zip(["Reunión de abril", &points.join("\n")]) {
            write(e, i, *id, t, &[])?;
            e.refit(i, *id, &mut Fonts::default())?;
        }
        Ok(())
    }),
    ("titles", &[("presentation:class=\"title\"", 1), ("presentation:class=\"outline\"|presentation:class=\"subtitle\"", 1)], &["El título", "El punto"], |e, i| {
        let (_, v) = e.draw(i, &mut Fonts::default())?;
        let v: Vec<u32> = v.iter().filter(|s| s.placeholder.is_some() && s.text.is_some()).map(|s| s.id).collect();
        for (id, t) in v.iter().zip(["El título", "El punto"]) {
            write(e, i, *id, t, &[])?;
        }
        Ok(())
    }),
    ("notes", &[("<presentation:notes", 1)], &["Decir esto"], |e, i| e.set_notes(i, "Decir esto & <aquello>\ny más")),
    ("footer", &[("<presentation:footer-decl|Pie", 1), ("<text:page-number", 1)], &["Pie"], |e, i| e.set_footer(&[i], &Footer { date: Some(FooterDate::Fixed("1 de mayo".into())), number: true, text: Some("Pie & <más>".into()) }, false)),
    ("transition", &[("presentation:transition-speed|smil:type=|presentation:transition-type", 1), ("presentation:duration=", 1), ("<presentation:sound ", 1)], &[], |e, i| {
        e.set_transition(i, Transition { kind: Kind::Push, dir: Direction::Up, ms: 700 })?;
        e.set_advance(&[i], Some(4000))?;
        e.set_transition_sound(&[i], Some((wav(), "golpe & más.wav".into())))
    }),
    ("animations", &[("<anim:par ", 10), ("<anim:animateMotion ", 1), ("<anim:audio ", 1)], &[], |e, i| {
        use presentation::anim::options::{Options, Repeat, TextBy};
        let all = [(Effect::Appear, false), (Effect::Fade, false), (Effect::FlyIn(Direction::Left), false), (Effect::Wipe(Direction::Up), true), (Effect::Zoom, false), (Effect::Pulse, false), (Effect::Rotate, false), (Effect::MotionPath(250, -100), false), (Effect::Path(1), false)];
        let mut first = 0;
        for (k, x) in all.into_iter().enumerate() {
            let id = e.insert_shape(i, 0, [20. + 70. * k as f32, 100., 60., 60.])?;
            write(e, i, id, "Uno dos", &[])?;
            e.set_effect(i, &[id], Some(x))?;
            first = if k == 0 { id } else { first };
        }
        e.set_animation_start(i, 2, Start::WithPrevious)?;
        e.set_animation_start(i, 3, Start::AfterPrevious)?;
        e.set_animation_timing(i, 4, 500, Some(1500))?;
        e.set_animation_options(i, 1, &Options { repeat: Repeat::Times(3000), text: TextBy::Letter, gap: 20, ..Default::default() })?;
        e.set_animation_sound(i, 1, Some((wav(), "a.wav".into())))?;
        e.set_animation_trigger(i, 6, Some(first))?;
        let id = e.insert_shape(i, 0, [300., 300., 60., 60.])?;
        e.add_drawn_path(i, id, &[(0., 0.), (0.1, 0.05), (0.2, 0.), (0.3, 0.2)])
    }),
    ("actions", &[("xlink:href=\"https://example.org/x\"", 1), ("presentation:action=\"next-page\"", 1), ("<presentation:event-listener ", 2)], &[], |e, i| {
        let v = rects(e, i, 3)?;
        e.set_click_action(i, &[v[0].0], Some(&ClickAction::Web("https://example.org/x".into())))?;
        e.set_click_action(i, &[v[1].0], Some(&ClickAction::Jump(0)))?;
        e.set_click_action(i, &[v[2].0], Some(&ClickAction::Slide(0)))
    }),
    ("media", &[("<draw:plugin ", 2)], &[], |e, i| {
        e.insert_media(i, b"\x00\x00\x00\x18ftypmp42 a video".to_vec(), "mp4", "video/mp4", "viaje <1> & más.mp4", PNG.to_vec(), (320., 180.))?;
        e.insert_media(i, b"ID3 a song".to_vec(), "mp3", "audio/mpeg", "canción.mp3", PNG.to_vec(), (200., 120.)).map(drop)
    }),
    ("hidden", &[("presentation:visibility=\"hidden\"", 1)], &[], |e, i| e.hide(i, true)),
    ("show", &[("<presentation:settings", 1), ("<presentation:show ", 1), ("presentation:endless=\"true\"", 1)], &[], |e, i| {
        e.set_show_settings(&ShowSettings { looping: true, pause: 30, use_timings: false, narration: false, kiosk: Some(60_000), window: false, by_click: false, pointer: Pointer::Always, range: ShowRange::Custom(0), custom: vec![CustomShow { name: "Corta & <1>".into(), slides: vec![i, 0] }] })
    }),
    ("master", &[("<style:master-page ", 2)], &[], |e, i| {
        e.ensure_masters();
        e.copy_master(MASTER)?;
        e.set_theme(2)?;
        e.show_master(i, false)
    }),
];

const DRAWING: &[Feature] = &[
    ("layers", &[("<draw:layer ", 6), ("draw:layer=\"Capa &amp; &lt;1&gt;\"", 1)], &[], |e, i| {
        let v = rects(e, i, 2)?;
        let mut l = e.layers();
        l.push(Layer { name: "Capa & <1>".into(), visible: true, printable: false, locked: true, says: Default::default() });
        e.poner_capas(l)?;
        e.poner_capa(i, &[v[0].0], Some("Capa & <1>"))
    }),
    ("dimension", &[("<draw:measure ", 1), ("draw:line-distance=\"1cm\"", 1), ("draw:measure-vertical-align=\"below\"", 1)], &[], |e, i| {
        let id = e.insertar_cota(i, (100., 100.), (300., 100.))?;
        e.change_line(i, &[id], &[], &LineChange { sizes: [Some("sm"), None], ..Default::default() })?;
        e.set_measure(i, &[id], &MeasureLook { decimals: 1, unit: Some(Unit::Mm), show_unit: false, place: MeasurePlace::Below, distance: 72. / 2.54 })
    }),
    ("page-name", &[("draw:name=\"Plano &amp; &lt;1&gt;\"", 1)], &[], |e, i| e.poner_nombre_pagina(i, "Plano & <1>")),
    ("page-size", &[("fo:page-width=\"2", 1)], &["Página grande"], |e, i| {
        text(e, i, "Página grande")?;
        e.set_page_size(&[i], 600., 400.)
    }),
    ("guides-glue", &[("<draw:glue-point ", 1)], &[], |e, i| {
        let v = rects(e, i, 1)?;
        e.add_glue_point(i, v[0].0, (0.25, 0.75))?;
        e.set_guides(vec![Guide { vertical: true, at: 100. }, Guide { vertical: false, at: 250.5 }])
    }),
];

fn fill(e: &mut Editor, layout: usize, all: &[Feature]) -> R {
    for (k, (name, _, _, f)) in all.iter().enumerate() {
        let i = if k == 0 { 0 } else { e.new_slide(Some(e.num() - 1), layout)? };
        f(e, i).map_err(|x| format!("{name}: {x}"))?;
    }
    Ok(())
}
fn made(mut e: Editor, layout: usize, all: &[Feature]) -> Result<Vec<u8>, String> {
    fill(&mut e, layout, all)?;
    e.bytes()
}
fn all(more: &[Feature], new: fn() -> Editor, layout: usize) -> Vec<Sample> {
    let v: Vec<Feature> = BOTH.iter().chain(more).copied().collect();
    crate::gather(v.iter().map(|f| (f.0, f.1, f.2)).collect(), &|k| match k {
        Some(k) => made(new(), layout, &v[k..=k]),
        None => made(new(), layout, &v),
    })
}
/// One presentation per feature, and one with all of them, each in its slide.
pub fn samples() -> Vec<Sample> {
    all(SLIDES, Editor::blank, 1)
}
/// The presentation with everything, not saved yet: its parts are only in the editor.
pub fn unsaved() -> Editor {
    let v: Vec<Feature> = BOTH.iter().chain(SLIDES).copied().collect();
    let mut e = Editor::blank();
    fill(&mut e, 1, &v).unwrap();
    e
}
/// The same for drawings.
pub fn drawings() -> Vec<Sample> {
    all(DRAWING, Editor::blank_drawing, 0)
}
/// Puts one of the things above in a slide that is already there.
pub fn put(e: &mut Editor, i: usize, name: &str) -> R {
    let f = BOTH.iter().chain(SLIDES).chain(DRAWING).find(|f| f.0 == name).ok_or("no such thing")?;
    (f.3)(e, i)
}
