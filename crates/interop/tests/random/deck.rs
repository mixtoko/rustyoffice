//! Presentations and drawings as people have them, and what people do with them, at random.
use interop::slides::put;
use interop::{wav, PNG};
use presentation::anim::options::{Options, Repeat, TextBy};
use presentation::animation::{Effect, Start, EFFECTS, EMPHASIS};
use presentation::boolean::BoolOp;
use presentation::edit::*;
use presentation::transition::{Direction, Kind, Transition};
use presentation::{ClickAction, FillLook, Gradient, Shadow, ShapeView, Way};
use render::Fonts;

type R<T = ()> = Result<T, String>;

pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64, more: u64) -> Dice {
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ more.wrapping_mul(0xD1B5_4A32_D192_ED03));
        d.roll(2);
        d.roll(2);
        d
    }
    pub fn roll(&mut self, k: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % k.max(1)
    }
    fn one<T: Clone>(&mut self, v: &[T]) -> T {
        v[self.roll(v.len())].clone()
    }
    fn yes(&mut self, one_in: usize) -> bool {
        self.roll(one_in) == 0
    }
    fn between(&mut self, a: usize, b: usize) -> f32 {
        (a + self.roll(b - a)) as f32
    }
}

/// What is being worked on, another document of the same kind to bring things from, and what was copied.
pub struct Desk {
    pub e: Editor,
    pub other: Editor,
    pub f: Fonts,
    pub drawing: bool,
    clip: Option<Clip>,
    carried: Option<Vec<u8>>,
    words: Option<TextClip>,
    look: Option<Look>,
    /// What was done, for telling it.
    pub said: Vec<String>,
}

const SLIDE_THINGS: [&str; 27] = [
    "letters", "paragraphs", "text-frame", "text-ways", "fields", "shapes", "shape-looks", "more-looks", "lines", "curves", "group", "pictures", "table", "chart", "wordart", "comments", "background", "picture-background", "bullets", "titles", "notes",
    "footer", "transition", "animations", "actions", "media", "hidden",
];
const DRAWING_THINGS: [&str; 20] = [
    "letters", "paragraphs", "text-frame", "text-ways", "shapes", "shape-looks", "more-looks", "lines", "curves", "group", "pictures", "table", "chart", "wordart", "background", "layers", "dimension", "page-name", "page-size", "guides-glue",
];
const WORDS: [&str; 14] = ["Reunión", "ventas de abril", " y ", "ñandú", "Plan B", "100 %", "a", "x", "¿Qué?", "<b>&", "Total: 1.234,50 €", " ", "muy importante", "fin."];

/// A document of `seed`, without the pieces that `skip` says.
pub fn made(seed: u64, drawing: bool, skip: &dyn Fn(usize) -> bool, said: &mut Vec<String>) -> Editor {
    let mut e = if drawing { Editor::blank_drawing() } else { Editor::blank() };
    let mut d = Dice::new(seed, 1);
    let mut k = 0;
    let mut piece = |e: &mut Editor, what: String, f: &mut dyn FnMut(&mut Editor) -> R| {
        k += 1;
        if !skip(k - 1) {
            let r = f(e);
            said.push(format!("  [{}] {what}{}", k - 1, r.err().map(|x| format!(" -> {x}")).unwrap_or_default()));
        }
    };
    if !drawing && d.yes(2) {
        let (k, c) = (d.roll(5), d.roll(3));
        piece(&mut e, format!("master with a logo, theme {k}, background {c}"), &mut |e| {
            e.ensure_masters();
            e.set_theme(k)?;
            match c {
                0 => e.set_background(MASTER, Background::Color(0xF4F0E0))?,
                1 => e.set_background(MASTER, Background::Image(PNG.to_vec(), "png".into()))?,
                _ => {}
            }
            let id = e.insert_image(MASTER, PNG.to_vec(), "png", 60, 60)?;
            e.set_boxes(MASTER, &[(id, [640., 10., 50., 50.])])?;
            e.insert_geometry(MASTER, "Banda", "rect", [0., 500., 720., 12.]).map(drop)
        });
    }
    let slides = 1 + d.roll(4);
    for i in 0..slides {
        let layout = if drawing { 0 } else { d.roll(8) };
        if i > 0 {
            piece(&mut e, format!("slide {i} with layout {layout}"), &mut |e| {
                let n = e.num() - 1;
                e.new_slide(Some(n), layout).map(drop)
            });
        }
        for _ in 0..1 + d.roll(3) {
            let w = if drawing { d.one(&DRAWING_THINGS) } else { d.one(&SLIDE_THINGS) };
            piece(&mut e, format!("slide {i}: {w}"), &mut |e| {
                let n = i.min(e.num() - 1);
                put(e, n, w)
            });
        }
    }
    if !drawing && d.yes(3) {
        let at = d.roll(slides);
        piece(&mut e, format!("sections, the second from {at}"), &mut |e| {
            e.add_section(0, "Primera", "Resto")?;
            let n = at.min(e.num() - 1);
            e.add_section(n, "Segunda & <2>", "Resto")
        });
    }
    if !drawing && d.yes(3) {
        piece(&mut e, "footer in all".into(), &mut |e| {
            let all: Vec<usize> = (0..e.num()).collect();
            e.set_footer(&all, &Footer { date: Some(FooterDate::Fixed("24 de mayo".into())), number: true, text: Some("Pie".into()) }, true)
        });
    }
    if !drawing && slides > 1 && d.yes(3) {
        piece(&mut e, "a link to another slide".into(), &mut |e| {
            let id = e.insert_shape(0, 1, [500., 400., 80., 40.])?;
            let last = e.num() - 1;
            e.set_click_action(0, &[id], Some(&ClickAction::Slide(last)))
        });
    }
    if !drawing && slides > 1 && d.yes(4) {
        piece(&mut e, "a show of its own".into(), &mut |e| {
            let last = e.num() - 1;
            e.set_show_settings(&ShowSettings { looping: true, range: ShowRange::Custom(0), custom: vec![CustomShow { name: "Corta".into(), slides: vec![last, 0] }], ..Default::default() })
        });
    }
    e
}

fn inside(s: &str, d: &mut Dice) -> usize {
    let v: Vec<usize> = s.char_indices().map(|c| c.0).chain([s.len()]).collect();
    d.one(&v)
}
/// A shape with text, one of its bodies, and two places of it in order.
type Place = (u32, u32, BodyPos, BodyPos);

impl Desk {
    pub fn new(e: Editor, other: Editor, drawing: bool) -> Desk {
        Desk { e, other, f: Fonts::default(), drawing, clip: None, carried: None, words: None, look: None, said: vec![] }
    }
    fn views(&mut self, i: usize) -> R<Vec<ShapeView>> {
        self.e.draw(i, &mut self.f).map(|x| x.1)
    }
    /// One to three shapes.
    fn some(&mut self, i: usize, d: &mut Dice) -> R<Vec<ShapeView>> {
        let mut v = self.views(i)?;
        if v.is_empty() {
            return Err("nothing there".into());
        }
        let n = 1 + d.roll(3);
        while v.len() > n {
            let k = d.roll(v.len());
            v.remove(k);
        }
        Ok(v)
    }
    fn place(&mut self, i: usize, d: &mut Dice) -> R<Place> {
        let v: Vec<ShapeView> = self.views(i)?.into_iter().filter(|s| (s.text.is_some() || !s.cells.is_empty()) && !matches!(s.placeholder.as_deref(), Some("dt" | "ftr" | "sldNum"))).collect();
        if v.is_empty() {
            return Err("no text there".into());
        }
        let s = d.one(&v);
        let body = if s.cells.is_empty() { s.text.as_ref().map_or(0, |t| t.body) } else { d.one(&s.cells).text.body };
        let lines = self.e.lines_of(i, body).unwrap_or_else(|| vec![String::new()]);
        let one = |d: &mut Dice| {
            let p = d.roll(lines.len());
            BodyPos { p, i: inside(lines.get(p).map_or("", |s| s), d) }
        };
        let (a, b) = (one(d), one(d));
        let (a, b) = if (a.p, a.i) <= (b.p, b.i) { (a, b) } else { (b, a) };
        Ok((s.id, body, a, b))
    }
    /// One thing that somebody does. An error is that it could not be done.
    pub fn step(&mut self, seed: u64, k: u64) {
        let mut d = Dice::new(seed, 1000 + k);
        let i = d.roll(self.e.num());
        let what = d.roll(100);
        let r = if what < 24 {
            self.typing(i, &mut d)
        } else if what < 62 {
            self.shapes(i, &mut d)
        } else if what < 70 {
            self.table(i, &mut d)
        } else if what < 84 {
            if self.drawing { self.pages(i, &mut d) } else { self.slides(i, &mut d) }
        } else if what < 92 {
            if self.drawing { self.shapes(i, &mut d) } else { self.animations(i, &mut d) }
        } else if what < 95 {
            self.within(i, &mut d)
        } else {
            let (a, b) = (1 + d.roll(4), d.roll(4));
            let a = (0..a).filter(|_| self.e.undo(false)).count();
            let b = (0..b).filter(|_| self.e.undo(true)).count();
            Ok(format!("undo {a}, redo {b}"))
        };
        self.said.push(match r {
            Ok(s) => format!("  {k}: on {i}: {s}"),
            Err(e) => format!("  {k}: on {i}: ({what}) not done: {e}"),
        });
        self.e.close_group();
    }
    fn typing(&mut self, i: usize, d: &mut Dice) -> R<String> {
        if d.yes(12) {
            return self.replace(d);
        }
        let (id, body, a, b) = self.place(i, d)?;
        let e = &mut self.e;
        let at = format!("in {body} {}:{}..{}:{}", a.p, a.i, b.p, b.i);
        Ok(match d.roll(20) {
            0..=2 => {
                let w = d.one(&WORDS);
                let f = d.one(&[vec![], vec![TextFormat::Bold(true)], vec![TextFormat::Color(Some(0xAA00AA))]]);
                e.write(i, id, body, a, a, w, &f)?;
                format!("write {w:?} {at}")
            }
            3 => {
                let mut at = (body, a);
                for c in "hola, ñu".chars() {
                    at = e.write(i, id, at.0, at.1, at.1, &c.to_string(), &[])?;
                }
                format!("type letter by letter in {body}")
            }
            4 => {
                // In the place of a title they would not fit, and LibreOffice makes them smaller.
                let titled = e.draw(i, &mut Fonts::default()).unwrap().1.iter().any(|s| s.id == id && s.placeholder.is_some());
                e.write(i, id, body, a, b, if titled { "otro" } else { "uno\ndos\n\ntres" }, &[])?;
                format!("write lines over {at}")
            }
            5 | 6 => {
                e.delete_text(i, id, body, a, b)?;
                format!("delete {at}")
            }
            7 => {
                e.split(i, id, body, a, b)?;
                format!("enter {at}")
            }
            8 => {
                e.line_break(i, id, body, a, b)?;
                format!("line break {at}")
            }
            9..=11 => {
                let f = d.one(&[
                    TextFormat::Bold(true),
                    TextFormat::Italic(true),
                    TextFormat::Underline(true),
                    TextFormat::Strike(true),
                    TextFormat::Size(33.),
                    TextFormat::Color(Some(0x00AA44)),
                    TextFormat::Highlight(Some(0xFFFF00)),
                    TextFormat::Baseline(30),
                    TextFormat::Font("Liberation Serif".into()),
                    TextFormat::Clear,
                    TextFormat::Language("en-US".into()),
                    TextFormat::Language("zxx".into()),
                    TextFormat::Caps(2),
                    TextFormat::Bold(false),
                ]);
                e.format_value(i, id, body, a, b, &f)?;
                format!("format {f:?} {at}")
            }
            12..=14 => {
                let f = d.one(&[
                    ParaFormat::Align(1),
                    ParaFormat::Align(2),
                    ParaFormat::Level(1),
                    ParaFormat::Level(-1),
                    ParaFormat::Bullet(0),
                    ParaFormat::Bullet(1),
                    ParaFormat::Bullet(2),
                    ParaFormat::Sign('★'),
                    ParaFormat::Number("romanUcPeriod", 4),
                    ParaFormat::Indent { left: Some(40.), first: Some(-20.) },
                ]);
                e.paragraphs(i, id, body, a.p, b.p, f.clone(), &[])?;
                format!("paragraphs {f:?} {at}")
            }
            15 => {
                let c = d.one(&[ClickAction::Web("https://example.org/a?b=1&c=2".into()), ClickAction::Slide(0), ClickAction::Jump(1)]);
                if a == b || self.drawing && !matches!(c, ClickAction::Web(_)) {
                    return Err("nothing to link".into());
                }
                e.link(i, id, body, a, b, Some(&c))?;
                format!("link {c:?} {at}")
            }
            16 => {
                let f = d.one(&TextField::ALL).1;
                e.insert_field(i, id, body, a, b, f, &[])?;
                format!("field {f:?} {at}")
            }
            17 => {
                if a == b {
                    return Err("nothing to copy".into());
                }
                self.words = Some(e.copy_text(i, body, a, b)?);
                format!("copy text {at}")
            }
            18 => {
                let c = self.words.clone().ok_or("no text copied")?;
                e.paste_text(i, id, body, a, b, &c, false)?;
                format!("paste text {at}")
            }
            _ => {
                e.letter_case(i, id, body, a, b, document::edit::LetterCase::Upper)?;
                format!("capitals {at}")
            }
        })
    }
    fn replace(&mut self, d: &mut Dice) -> R<String> {
        let (what, by) = (d.one(&["a", "Texto", "punto", "e", "o"]), d.one(&["", "XX", "é", "dos palabras"]));
        let v = self.e.find(what, false);
        if v.is_empty() {
            return Err(format!("no {what:?}"));
        }
        let v = if d.yes(2) { vec![d.one(&v)] } else { v };
        let n = self.e.replace(&v, by)?;
        Ok(format!("replace {n} {what:?} by {by:?}"))
    }
    fn shapes(&mut self, i: usize, d: &mut Dice) -> R<String> {
        let c = [d.between(0, 500), d.between(0, 350), d.between(20, 260), d.between(20, 180)];
        let what = d.roll(46);
        // What needs nothing chosen.
        match what {
            0 => return self.e.insert_text_box(i, c).and_then(|id| self.e.write(i, id, 0, BodyPos::default(), BodyPos::default(), "Texto nuevo", &[]).or_else(|_| Ok((0, BodyPos::default())))).map(|_| format!("text box {c:?}")),
            1 => {
                let k = d.roll(SHAPES.len());
                return self.e.insert_shape(i, k, c).map(|id| format!("insert {} as {id}", SHAPES[k].0));
            }
            2 => {
                let p = d.one(&["star5", "cloud", "wedgeRoundRectCallout", "homePlate", "donut", "leftRightArrow", "cube"]);
                return self.e.insert_geometry(i, p, p, c).map(|id| format!("insert {p} as {id}"));
            }
            3 => return self.e.insert_image(i, PNG.to_vec(), "png", 160, 120).map(|id| format!("insert picture {id}")),
            4 => return self.e.insert_table(i, 2 + d.roll(3), 2 + d.roll(3)).map(|id| format!("insert table {id}")),
            5 => {
                let ends = [(c[0], c[1]), (c[0] + c[2], c[1] + c[3])];
                return self.e.insert_line(i, ends[0], ends[1], ["none", "triangle"], [None, None]).map(|id| format!("insert line {id}"));
            }
            6 | 7 => {
                let s = self.clip.clone().ok_or("nothing copied")?;
                return self.e.paste(i, &s).map(|v| format!("paste {v:?}"));
            }
            8 => {
                let b = self.carried.clone().ok_or("nothing copied to take elsewhere")?;
                return self.e.paste_bytes(i, &b).map(|v| format!("paste as from another window {v:?}"));
            }
            9 => {
                let k = d.roll(self.other.num());
                let v = self.other.draw(k, &mut self.f)?.1;
                let v: Vec<(u32, [f32; 4])> = v.iter().map(|s| (s.id, s.bbox)).collect();
                let s = self.other.copy(k, &v)?;
                let b = self.other.clip_bytes(k, &s)?;
                return self.e.paste_bytes(i, &b).map(|n| format!("paste {n:?}, all of slide {k} of the other document"));
            }
            _ => {}
        }
        let v = self.some(i, d)?;
        let ids: Vec<u32> = v.iter().map(|s| s.id).collect();
        let boxes: Vec<(u32, [f32; 4])> = v.iter().map(|s| (s.id, s.bbox)).collect();
        let turned: Vec<(u32, [f32; 4], f32)> = v.iter().map(|s| (s.id, s.bbox, s.rotation)).collect();
        let by = (d.between(0, 160) - 80., d.between(0, 160) - 80.);
        let e = &mut self.e;
        Ok(match what {
            10..=12 => {
                let b: Vec<_> = boxes.iter().map(|(id, b)| (*id, [b[0] + by.0, b[1] + by.1, b[2], b[3]])).collect();
                e.set_boxes(i, &b)?;
                format!("move {ids:?} by {by:?}")
            }
            13 | 14 => {
                let k = d.one(&[0.5, 1.5, 0.8, 2.]);
                let b: Vec<_> = boxes.iter().map(|(id, b)| (*id, [b[0], b[1], b[2] * k, b[3]])).collect();
                e.set_boxes(i, &b)?;
                format!("stretch {ids:?} {k}")
            }
            15 | 16 => {
                let a = d.one(&[15., 45., 90., 180., 270., 333.]);
                let t: Vec<_> = turned.iter().map(|(id, b, r)| (*id, *b, (r + a) % 360.)).collect();
                e.rotate_shapes(i, &t)?;
                format!("turn {ids:?} {a}")
            }
            17 | 18 => {
                let h = d.yes(2);
                e.flip_shapes(i, &ids, h)?;
                format!("flip {ids:?} {}", if h { "sideways" } else { "upside down" })
            }
            19 | 20 => format!("group {ids:?} as {}", e.group_shapes(i, &boxes)?),
            21..=23 => {
                let v = self.views(i)?;
                let g: Vec<u32> = v.iter().filter(|s| s.group).map(|s| s.id).collect();
                if g.is_empty() {
                    return Err("no groups".into());
                }
                let g = d.one(&g);
                format!("ungroup {g} into {:?}", self.e.ungroup(i, g)?)
            }
            24 => {
                let front = d.yes(2);
                e.z_order(i, &ids, front)?;
                format!("{ids:?} to the {}", if front { "front" } else { "back" })
            }
            25 => {
                let x = boxes.iter().map(|b| b.1[0]).fold(f32::MAX, f32::min);
                let b: Vec<_> = boxes.iter().map(|(id, b)| (*id, [x, b[1], b[2], b[3]])).collect();
                e.set_boxes(i, &b)?;
                format!("align {ids:?}")
            }
            26 | 27 => {
                self.clip = Some(e.copy(i, &boxes)?);
                self.carried = self.clip.clone().and_then(|c| e.clip_bytes(i, &c).ok());
                format!("copy {ids:?}")
            }
            28 | 29 => {
                self.clip = Some(e.copy(i, &boxes)?);
                self.carried = self.clip.clone().and_then(|c| e.clip_bytes(i, &c).ok());
                e.delete_shapes(i, &ids)?;
                format!("cut {ids:?}")
            }
            30 | 31 => {
                e.delete_shapes(i, &ids)?;
                format!("delete {ids:?}")
            }
            32 => format!("duplicate {ids:?} as {:?}", e.duplicate_shapes(i, &turned, 1 + d.roll(2), (18., 18.), d.one(&[0., 0., 30.]))?),
            33 => {
                let c = d.one(&[Some(0x3366CC), None, Some(0xFFFFFF)]);
                let line = d.yes(2);
                e.set_color(i, &ids, line, c)?;
                format!("colour {ids:?} {c:?} line {line}")
            }
            34 => {
                let k = d.roll(3);
                let l = [FillLook::Gradient(Gradient { angle: 45., ..Gradient::two(0xFFEE00, 0x0055AA) }), FillLook::Hatch { color: 0x00AA00, back: None, angle: 45., distance: 6., lines: 1 }, FillLook::Solid(0x883311)];
                e.set_fill(i, &ids, &l[k], if d.yes(2) { 0.4 } else { 0. })?;
                format!("fill {ids:?} {k}")
            }
            35 => {
                e.set_shadow(i, &ids, Some(Shadow { color: 0x102030, opacity: 0.5, blur: 6., distance: 10., angle: 45. }))?;
                format!("shadow {ids:?}")
            }
            36 => {
                let w = v.iter().filter_map(|s| Some((s.id, s.look.line.as_ref()?.width))).collect::<Vec<_>>();
                e.change_line(i, &ids, &w, &LineChange { on: Some(true), width: Some(3.), color: Some(0xAA0000), dash: Some("dash"), ends: [None, Some("triangle")], ..Default::default() })?;
                format!("line {ids:?}")
            }
            37..=39 => {
                let v: Vec<ShapeView> = self.views(i)?.into_iter().filter(|s| !s.line).collect();
                if v.len() < 2 {
                    return Err("nothing to join".into());
                }
                let (a, b) = (d.one(&v).id, d.one(&v).id);
                let join = |shape, position| Some(Union { shape, position });
                if d.yes(3) {
                    let lines: Vec<u32> = self.views(i)?.into_iter().filter(|s| s.line).map(|s| s.id).collect();
                    if lines.is_empty() {
                        return Err("no lines".into());
                    }
                    let l = d.one(&lines);
                    self.e.set_ends(i, l, (c[0], c[1]), (c[0] + 90., c[1] + 40.), [join(a, 2), None])?;
                    return Ok(format!("join {l} to {a}"));
                }
                let kind = d.one(&ConnectorKind::ALL);
                format!("connector {} from {a} to {b}", self.e.insertar_conector(i, (c[0], c[1]), (c[0] + c[2], c[1] + c[3]), ["none", "triangle"], [join(a, d.roll(4) as u8), join(b, d.roll(4) as u8)], kind)?)
            }
            40 => {
                e.set_labels(i, ids[0], &["Nombre & <1>".into(), "Título".into(), "Descripción".into()])?;
                format!("name {}", ids[0])
            }
            41 => match self.look.clone() {
                Some(l) if d.yes(2) => {
                    e.put_look(i, &ids, &l)?;
                    format!("paste look on {ids:?}")
                }
                _ => {
                    self.look = Some(e.pick_look(i, ids[0], None, None, None)?);
                    format!("copy look of {}", ids[0])
                }
            },
            42 => {
                let c = d.one(&[
                    FrameChange { columns: Some(2), gap: Some(12.), ..Default::default() },
                    FrameChange { way: Some(Way::Down), ..Default::default() },
                    FrameChange { anchor: Some(2), insets: [Some(3.); 4], ..Default::default() },
                    FrameChange { fit: Some(presentation::Fit::Shrink), wrap: Some(true), ..Default::default() },
                ]);
                e.set_text_frame(i, &ids, c)?;
                format!("text of {ids:?} {c:?}")
            }
            43 => {
                let op = d.one(&[BoolOp::Merge, BoolOp::Subtract, BoolOp::Intersect]);
                if d.yes(2) {
                    format!("{} of {ids:?} to curves", e.to_curves(i, &ids)?)
                } else {
                    format!("{op:?} {ids:?} as {}", e.combine_shapes(i, &ids, op)?)
                }
            }
            44 => {
                let c = d.one(&[Some(ClickAction::Web("https://example.org/".into())), Some(ClickAction::Slide(0)), Some(ClickAction::Jump(0)), None]);
                if self.drawing && !matches!(c, Some(ClickAction::Web(_)) | None) {
                    return Err("only links in drawings".into());
                }
                e.set_click_action(i, &ids, c.as_ref())?;
                format!("action of {ids:?} {c:?}")
            }
            _ => {
                let v: Vec<ShapeView> = self.views(i)?.into_iter().filter(|s| self.e.image_data(i, s.id).is_some()).collect();
                if v.is_empty() {
                    return Err("no pictures".into());
                }
                let s = d.one(&v);
                self.e.set_crop(i, s.id, [0.1, 0., 0.25, 0.1], s.bbox)?;
                format!("crop {}", s.id)
            }
        })
    }
    fn table(&mut self, i: usize, d: &mut Dice) -> R<String> {
        let v: Vec<ShapeView> = self.views(i)?.into_iter().filter(|s| !s.cells.is_empty()).collect();
        if v.is_empty() {
            return Err("no tables".into());
        }
        let t = d.one(&v);
        let (rows, cols) = (t.cells.iter().map(|c| c.row + c.rows).max().unwrap_or(1), t.cells.iter().map(|c| c.col + c.cols).max().unwrap_or(1));
        let cell = |d: &mut Dice| (d.roll(rows), d.roll(cols));
        let (a, b) = (cell(d), cell(d));
        let (id, e) = (t.id, &mut self.e);
        Ok(match d.roll(9) {
            0..=3 => {
                let by_rows = d.yes(2);
                let k = d.one(&[0, 1, 2, 2]);
                let n = if by_rows { a.0 } else { a.1 };
                e.table(i, id, by_rows, n, [Table::Before, Table::Behind, Table::Remove][k])?;
                format!("table {id}: {} {} {n}", ["insert before", "insert after", "remove"][k], if by_rows { "row" } else { "column" })
            }
            4 | 5 => {
                e.merge_cells(i, id, CellRange::new(a, b))?;
                format!("table {id}: merge {a:?} {b:?}")
            }
            6 => {
                let (r, c) = d.one(&[(1, 2), (2, 1), (2, 2), (1, 1)]);
                e.split_cell(i, id, a, r, c)?;
                format!("table {id}: split {a:?} in {r} and {c}")
            }
            7 => {
                let b: Border = Some((2., 0xAA00AA, 2));
                e.set_cells(i, id, CellRange::new(a, a), CellChange { fill: Some(Some(0xDDFFDD)), outside: [Some(b); 4], anchor: Some(1), ..Default::default() })?;
                format!("table {id}: look of {a:?}")
            }
            _ => {
                e.even_lines(i, id, true, (0, rows - 1))?;
                format!("table {id}: even rows")
            }
        })
    }
    fn slides(&mut self, i: usize, d: &mut Dice) -> R<String> {
        let n = self.e.num();
        let e = &mut self.e;
        Ok(match d.roll(30) {
            0 | 1 => {
                let l = d.roll(e.layouts().len());
                format!("new slide {} with layout {l}", e.new_slide(Some(i), l)?)
            }
            2..=4 => format!("duplicate slide as {}", e.duplicate(i)?),
            5..=7 => {
                e.delete_slide(i)?;
                "delete slide".into()
            }
            8 | 9 => {
                let to = d.roll(n);
                e.move_slide(i, to)?;
                format!("move slide to {to}")
            }
            10 => {
                let h = !e.hidden(i);
                e.hide(i, h)?;
                format!("hidden: {h}")
            }
            11 | 12 => {
                let l = d.roll(e.layouts().len());
                e.change_layout(i, l)?;
                format!("layout {l}")
            }
            13 => {
                let k = d.roll(5);
                e.set_theme(k)?;
                format!("theme {k}")
            }
            14 => {
                let b = d.one(&[Background::Color(0x223344), Background::Inherited, Background::Image(PNG.to_vec(), "png".into())]);
                let kind = match &b {
                    Background::Inherited => "inherited",
                    Background::Color(_) => "a colour",
                    _ => "a picture",
                };
                e.set_background(i, b)?;
                format!("background {kind}")
            }
            15 => {
                let (w, h, fit) = d.one(&[(720., 540., true), (960., 540., false), (595., 842., true)]);
                e.set_slide_size(w, h, fit)?;
                format!("size {w} x {h} fit {fit}")
            }
            16 => {
                let kind = d.one(&[Kind::Fade, Kind::Push, Kind::Nothing, Kind::Wheel(4), Kind::Blinds]);
                e.set_transition(i, Transition { kind, dir: Direction::Up, ms: 900 })?;
                format!("transition {kind:?}")
            }
            17 => {
                e.set_transition_sound(&[i], Some((wav(), "a.wav".into())))?;
                "transition sound".into()
            }
            18 => {
                e.set_notes(i, "Notas nuevas\ncon dos líneas")?;
                "notes".into()
            }
            19 => {
                let p = Footer { date: d.one(&[None, Some(FooterDate::Fixed("hoy".into()))]), number: d.yes(2), text: d.one(&[None, Some("Otro pie".into())]) };
                let all: Vec<usize> = if d.yes(2) { vec![i] } else { (0..n).collect() };
                e.set_footer(&all, &p, false)?;
                format!("footer of {all:?}: {p:?}")
            }
            20 => {
                e.add_section(i, "Sección nueva", "Lo de antes")?;
                "new section".into()
            }
            21 => {
                e.remove_section(i)?;
                "remove section".into()
            }
            22 => {
                format!("move section to {}", e.move_section(i, d.yes(2))?)
            }
            23 | 24 => {
                let k = d.roll(self.other.num());
                let design = d.yes(2);
                format!("bring slide {k} of the other, its design {design}: {:?}", e.import_slides(&mut self.other, &[k], i + 1, design)?)
            }
            25 => {
                e.add_comment(i, "Ana", "Nuevo comentario", (20., 20.))?;
                "comment".into()
            }
            26 => {
                e.delete_comment(i, 0)?;
                "delete comment".into()
            }
            27 => {
                e.ensure_masters();
                let m = MASTER + d.roll(e.masters().len());
                if d.yes(2) {
                    format!("copy master {}: {}", m - MASTER, e.copy_master(m)?)
                } else {
                    e.delete_master(m)?;
                    format!("delete master {}", m - MASTER)
                }
            }
            28 => {
                e.ensure_masters();
                let id = e.insert_geometry(MASTER, "Adorno", "ellipse", [10., 10., 30., 30.])?;
                format!("draw {id} on the master")
            }
            _ => {
                e.apply_design(&mut self.other, if d.yes(2) { None } else { Some(&[0]) })?;
                "design of the other".into()
            }
        })
    }
    fn pages(&mut self, i: usize, d: &mut Dice) -> R<String> {
        let n = self.e.num();
        let e = &mut self.e;
        Ok(match d.roll(12) {
            0 => format!("new page {}", e.new_slide(Some(i), 0)?),
            1 | 2 => format!("duplicate page as {}", e.duplicate(i)?),
            3 => {
                e.delete_slide(i)?;
                "delete page".into()
            }
            4 => {
                let to = d.roll(n);
                e.move_slide(i, to)?;
                format!("move page to {to}")
            }
            5 => {
                let (w, h) = d.one(&[(595., 842.), (842., 595.), (300., 300.)]);
                e.set_page_size(&[i], w, h)?;
                format!("size {w} x {h}")
            }
            6 => {
                e.poner_nombre_pagina(i, "Alzado")?;
                "page name".into()
            }
            7 | 8 => {
                let mut l = e.layers();
                let last = l.last().map(|l| l.name.clone());
                if d.yes(2) {
                    let name = format!("Capa {}", l.len());
                    l.push(Layer { name: name.clone(), visible: true, printable: true, locked: false, says: Default::default() });
                    e.change_layers(l, &[])?;
                    let ids: Vec<u32> = self.some(i, d)?.iter().map(|s| s.id).collect();
                    self.e.poner_capa(i, &ids, Some(&name))?;
                    return Ok(format!("layer {name} for {ids:?}"));
                }
                l.pop();
                let last = last.ok_or("no layers")?;
                e.change_layers(l, &[(last.clone(), None)])?;
                format!("remove layer {last}")
            }
            9 | 10 => format!("dimension {}", e.insertar_cota(i, (50., 60.), (50. + d.between(20, 300), 90.))?),
            _ => {
                e.set_background(i, Background::Color(0xEEEEFF))?;
                "background".into()
            }
        })
    }
    fn animations(&mut self, i: usize, d: &mut Dice) -> R<String> {
        let n = self.e.animation_list(i).len();
        let what = d.roll(14);
        if what < 4 {
            let ids: Vec<u32> = self.some(i, d)?.iter().map(|s| s.id).collect();
            let x = if d.yes(3) { d.one(&EMPHASIS) } else { d.one(&EFFECTS) };
            let out = d.yes(4) && !x.1.emphasis() && !x.1.moves();
            self.e.set_effect(i, &ids, Some((x.1, out)))?;
            return Ok(format!("effect {} for {ids:?}, exit {out}", x.0));
        }
        if what == 4 {
            let ids: Vec<u32> = self.some(i, d)?.iter().map(|s| s.id).collect();
            self.e.set_effect(i, &ids, None)?;
            return Ok(format!("no effects for {ids:?}"));
        }
        if n == 0 {
            return Err("no effects".into());
        }
        let k = d.roll(n);
        let e = &mut self.e;
        Ok(match what {
            5 => {
                let to = d.roll(n);
                e.move_animation(i, k, to)?;
                format!("effect {k} to {to}")
            }
            6 => {
                e.delete_animation(i, k)?;
                format!("delete effect {k}")
            }
            7 | 8 => {
                let s = d.one(&[Start::Click, Start::WithPrevious, Start::AfterPrevious]);
                e.set_animation_start(i, k, s)?;
                format!("effect {k} starts {s:?}")
            }
            9 => {
                e.set_animation_timing(i, k, 300, Some(1200))?;
                format!("timing of effect {k}")
            }
            10 => {
                e.set_animation_effect(i, k, Effect::Wipe(Direction::Up), false)?;
                format!("effect {k} is a wipe")
            }
            11 => {
                e.set_animation_options(i, k, &Options { repeat: Repeat::Times(2000), text: d.one(&[TextBy::Word, TextBy::All]), gap: 10, ..Default::default() })?;
                format!("options of effect {k}")
            }
            12 => {
                let l = d.one(&[Some(1), None]);
                e.set_text_build(i, k, l)?;
                format!("text of effect {k} by paragraphs {l:?}")
            }
            _ => {
                let v = self.views(i)?;
                let t = d.one(&v).id;
                self.e.set_animation_trigger(i, k, Some(t))?;
                format!("effect {k} when {t} is clicked")
            }
        })
    }
    /// Some changes inside of a group.
    fn within(&mut self, i: usize, d: &mut Dice) -> R<String> {
        let g: Vec<u32> = self.views(i)?.iter().filter(|s| s.group).map(|s| s.id).collect();
        if g.is_empty() {
            return Err("no groups".into());
        }
        let g = d.one(&g);
        self.e.enter_group(i, g)?;
        let mut said = vec![];
        for _ in 0..1 + d.roll(3) {
            let r = match d.roll(3) {
                0 => self.typing(i, d),
                _ => self.shapes(i, d),
            };
            said.push(r.unwrap_or_else(|e| format!("not done: {e}")));
        }
        self.e.leave_groups();
        Ok(format!("inside of {g}: {}", said.join("; ")))
    }
}
