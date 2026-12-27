//! What the tabs of the transitions, the animations and the slide show have at hand, with its value
//! in view: the direction, the length and when it goes on, without opening their dialogs.
use super::*;
use crate::screens::Preference;
use crate::ui::measures;
use crate::ui::ribbon::parts::{part, Part};
use presentation::anim::presets;
use presentation::animation::{Effect, Start};
use presentation::animation_pane::PaneEffect;
use presentation::edit::quick_looks::SHAPE_COLORS;
use presentation::edit::{CellChange, CellRange, FrameChange};
use presentation::transition::By;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum AtHand {
    /// Where the transition comes from: the list, and one of them.
    Ways,
    Way(u8),
    /// The looks of the shapes or, with `true`, of the pictures: the list, and one of them (`quick_looks`).
    Looks(bool),
    Look(u8),
    /// How long it lasts: the list, and one, in hundredths of a second.
    Lengths,
    Length(u16),
    /// When the slide goes on by itself: the list, and one, in seconds (0, never).
    Stays,
    Stay(u16),
    /// A click goes on.
    Click,
    /// The options of the effect of the shape picked: the list, one of them, and how its text comes.
    Choices,
    Choice(u8),
    Build(u8),
    /// When it starts.
    Starts,
    Begin(u8),
    /// How long it lasts and how long it waits, in hundredths of a second.
    EffectLengths,
    EffectLength(u16),
    Delays,
    Delay(u16),
    /// Before the others, or after.
    Sooner(bool),
    /// What the slide show does: the console, the times, the voice and to begin again.
    Show(u8),
    /// Where the text is from top to bottom: the list, and one: at the top, in the middle or at the bottom.
    Anchors,
    Anchor(u8),
    /// The columns of a text: the list, and how many.
    Columns,
    InColumns(u8),
    /// The colour behind the letters, as a marker leaves it: the list, one of `MARKS` and the last one.
    Marks,
    Mark(u8),
    LastMark,
    /// Draws by hand: with the pencil, or with the marker.
    Pen(u8),
    /// The colour of the one in the hand: the list, and one.
    PenColors,
    PenColor(u8),
    /// Puts a font where another one is, in all of it.
    SwapFont,
    /// Whether shapes are aligned with the page, or one with another.
    ToPage(bool),
    /// The borders of the cells: the list, and one of `LINES`.
    Lines,
    Line(u8),
    /// The width of the column and, with `true`, the height of the row, to be changed with numbers.
    LineSize(bool),
    /// Chooses the row, the column or the whole table.
    Pick(u8),
}
const LENGTHS: [u16; 10] = [10, 25, 50, 70, 100, 150, 200, 300, 500, 1000];
const DELAYS: [u16; 8] = [0, 25, 50, 100, 150, 200, 300, 500];
const STAYS: [u16; 10] = [0, 1, 2, 3, 5, 10, 15, 20, 30, 60];

const ANCHORS: [&str; 3] = ["Arriba", "En el centro", "Abajo"];
/// The colour of one of `MARKS`; past them, none.
pub(in crate::ui) fn mark_color(k: u8) -> Option<u32> {
    MARKS.get(k as usize).map(|m| m.1)
}
const MARKS: [(&str, u32); 8] = [("Amarillo", 0xFFFF00), ("Verde claro", 0x92FF60), ("Turquesa", 0x60F0F0), ("Rosa", 0xFFA0E0), ("Naranja", 0xFFC000), ("Azul claro", 0xA0D0FF), ("Rojo", 0xFF6060), ("Gris claro", 0xD0D0D0)];
/// Borders of the cells: left, right, top and bottom, and between rows and columns.
const LINES: [(&str, [bool; 6]); 8] = [
    ("Todos los bordes", [true; 6]),
    ("Borde exterior", [true, true, true, true, false, false]),
    ("Bordes interiores", [false, false, false, false, true, true]),
    ("Borde superior", [false, false, true, false, false, false]),
    ("Borde inferior", [false, false, false, true, false, false]),
    ("Borde izquierdo", [true, false, false, false, false, false]),
    ("Borde derecho", [false, true, false, false, false, false]),
    ("Sin bordes", [true; 6]),
];

/// The last effect of a shape: the first and the last of its places among those of the slide, for a
/// text that comes paragraph by paragraph has one each; what it is, and how many there are.
type Here = ((usize, usize), PaneEffect, usize);
/// That of the shape picked, and of which it was.
pub(in crate::ui) type Effects = Option<((u64, usize, u64, Option<u32>), Option<Here>)>;

fn value(name: &str, v: String) -> String {
    format!("{}: {v}", crate::lang::tr(name))
}
fn lasts(ms: u32) -> String {
    format!("{} s", animation_pane::seconds(ms))
}
fn entry(on: bool, s: String, a: AtHand) -> bar::Choice {
    op(format!("{}{s}", if on { "✓ " } else { bar::NO_MARK }), "", at_hand(a))
}
pub(in crate::ui) const fn at_hand(a: AtHand) -> Action {
    part(Part::Slides(a))
}
/// It opens a list under it.
pub(in crate::ui) fn drops(a: AtHand) -> bool {
    matches!(a, AtHand::Looks(_) | AtHand::Ways | AtHand::Lengths | AtHand::Stays | AtHand::Choices | AtHand::Starts | AtHand::EffectLengths | AtHand::Delays | AtHand::Anchors | AtHand::Columns | AtHand::Marks | AtHand::PenColors | AtHand::Lines)
}
/// It says whether it is on with a box.
pub(in crate::ui) fn ticks(a: AtHand) -> bool {
    matches!(a, AtHand::Click | AtHand::Show(_))
}
/// The ways a transition can go, by their names, and which one it has.
fn ways(t: Transition) -> (Vec<&'static str>, usize) {
    match t.kind {
        Kind::Wheel(n) => (transition_options::SPOKES.map(|s| s.1).into(), transition_options::SPOKES.iter().position(|s| s.0 == n).unwrap_or(3)),
        Kind::Morph(by) => (By::ALL.iter().map(|b| b.2).collect(), by as usize),
        k => {
            let v = k.directions();
            (v.iter().map(|w| w.1).collect(), v.iter().position(|w| w.0 == t.dir).unwrap_or(0))
        }
    }
}

/// The transition, the milliseconds that the slide stays and whether it goes on by a click.
type Coming = (Transition, Option<u32>, bool);
/// It, with the tab, the slide and the version of it that they were read from.
pub(in crate::ui) type Read = ((u64, usize, u64), Coming);

impl App {
    /// The last effect of the first shape picked.
    pub(super) fn effect_at_hand(&mut self) -> Option<Here> {
        let id = self.affected().first().copied();
        let tab = self.tabs.get(self.current)?.id;
        let v = self.slides()?;
        let key = (tab, v.current, v.show(v.current), id);
        if let Some((k, e)) = &v.extra.one_effect {
            if *k == key {
                return e.clone();
            }
        }
        let found = id.and_then(|id| {
            let i = v.current;
            let all = v.editor.as_mut()?.animation_list(i);
            let k = all.iter().rposition(|e| e.shape == Some(id))?;
            let e = all.get(k)?;
            let one = |x: &PaneEffect| e.para.is_some() && x.para.is_some() && (x.shape, x.output, x.effect) == (e.shape, e.output, e.effect);
            let first = k - all[..k].iter().rev().take_while(|x| one(x)).count();
            Some(((first, k), e.clone(), all.len()))
        });
        v.extra.one_effect = Some((key, found.clone()));
        found
    }
    /// Changes it, with the place of each of its paragraphs.
    fn with_effect(&mut self, f: impl Fn(&mut presentation::edit::Editor, usize, usize, &PaneEffect) -> Result<(), String>) {
        let Some((k, x, _)) = self.effect_at_hand() else { return self.notify("Elige una forma con animación") };
        self.with_slides(|v, _| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| (k.0..=k.1).try_for_each(|k| f(e, i, k, &x)))
        });
    }
    /// Changes the transition of the slides picked that have one.
    fn with_transitions(&mut self, f: impl Fn(&mut Transition)) {
        self.with_slides(|v, _| {
            let mut new: Vec<(usize, Transition)> = v.picked().into_iter().map(|i| (i, v.transition(i))).filter(|t| t.1.kind != Kind::Nothing).collect();
            new.iter_mut().for_each(|t| f(&mut t.1));
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| new.into_iter().try_for_each(|(i, t)| e.set_transition(i, t)))
        });
    }
    fn transition_here(&mut self) -> Transition {
        self.coming_here().map_or(Transition { kind: Kind::Nothing, dir: Direction::Left, ms: 0 }, |c| c.0)
    }
    /// How the slide comes, when it goes on by itself and whether a click does it: read once, as they are asked
    /// for in every frame.
    fn coming_here(&mut self) -> Option<Coming> {
        let tab = self.tabs.get(self.current)?.id;
        let v = self.slides()?;
        let i = v.current;
        let key = (tab, i, v.show(i));
        if let Some((_, c)) = v.extra.coming.filter(|c| c.0 == key) {
            return Some(c);
        }
        let c = (v.transition(i), v.advance(i), v.editor.as_mut().is_none_or(|e| e.by_click(i)));
        v.extra.coming = Some((key, c));
        Some(c)
    }
    pub(in crate::ui) fn at_hand_op(&mut self, a: AtHand) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let (x, y) = self.menu_pos;
        let mine = |a: OpX| op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", Action::Impress(Op::Extra(a)));
        match a {
            AtHand::Ways => {
                let (names, now) = ways(self.transition_here());
                let v = names.into_iter().enumerate().map(|(k, n)| entry(k == now, crate::lang::tr(n).to_string(), AtHand::Way(k as u8))).collect::<Vec<_>>();
                if v.is_empty() {
                    return self.notify("Esta transición no tiene opciones");
                }
                self.open_menu(x, y, v);
            }
            AtHand::Looks(pictures) => {
                self.menu = Some(bar::Menu::new(x, y, bar::List::Looks(pictures)));
            }
            AtHand::Look(k) => {
                self.with_slides(|v, _| {
                    let (i, ids) = (v.current, v.dressed());
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    match k.checked_sub(crate::ui::ribbon::quick_looks::PICTURES) {
                        Some(k) => e.put_picture_look(i, &ids, k as usize),
                        None => e.put_shape_look(i, &ids, k as usize / SHAPE_COLORS, k as usize % SHAPE_COLORS),
                    }
                });
            }
            AtHand::Way(k) => {
                let kind = self.transition_here().kind.index();
                self.with_transitions(|t| {
                    if t.kind.index() != kind {
                        return;
                    }
                    match t.kind {
                        Kind::Wheel(_) => t.kind = Kind::Wheel(transition_options::SPOKES.get(k as usize).map_or(4, |s| s.0)),
                        Kind::Morph(_) => t.kind = Kind::Morph(By::ALL.get(k as usize).map_or(By::Object, |b| b.0)),
                        x => t.dir = x.directions().get(k as usize).map_or(t.dir, |w| w.0),
                    }
                });
            }
            AtHand::Lengths => {
                let now = self.transition_here().ms;
                let mut v: Vec<_> = LENGTHS.iter().map(|c| entry(now == *c as u32 * 10, lasts(*c as u32 * 10), AtHand::Length(*c))).collect();
                v.extend([rule(), mine(OpX::TransitionOptions)]);
                self.open_menu(x, y, v);
            }
            AtHand::Length(c) => self.with_transitions(|t| t.ms = c as u32 * 10),
            AtHand::Stays => {
                let now = self.coming_here().and_then(|c| c.1).map_or(0, |ms| ms.max(1));
                let mut v: Vec<_> = STAYS.iter().map(|s| entry(now == *s as u32 * 1000, if *s == 0 { crate::lang::tr("No pasa sola").to_string() } else { format!("{s} s") }, AtHand::Stay(*s))).collect();
                v.extend([rule(), mine(OpX::TransitionOptions)]);
                self.open_menu(x, y, v);
            }
            AtHand::Stay(s) => {
                self.with_slides(|v, _| {
                    let slides = v.picked();
                    v.editor.as_mut().ok_or("no se puede editar")?.set_advance(&slides, (s > 0).then_some(s as u32 * 1000))
                });
            }
            AtHand::Click => {
                self.with_slides(|v, _| {
                    let (i, slides) = (v.current, v.picked());
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let on = !e.by_click(i);
                    e.set_by_click(&slides, on)
                });
            }
            AtHand::Choices => {
                let Some((_, e, _)) = self.effect_at_hand() else { return self.notify("Elige una forma con animación") };
                let mut v = vec![];
                if let Some(f) = e.effect {
                    let now = presets::choice(f);
                    v.extend(presets::choices(f).iter().enumerate().map(|(k, c)| entry(c.0 == now, crate::lang::tr(c.1).to_string(), AtHand::Choice(k as u8))));
                }
                if e.has_text && e.effect.is_some() {
                    if !v.is_empty() {
                        v.push(rule());
                    }
                    v.extend(animation_pane::BUILDS.iter().enumerate().map(|(k, b)| entry(b.1 == e.build_level.map(|l| l.min(3)), crate::lang::tr(b.0).to_string(), AtHand::Build(k as u8))));
                }
                if !v.is_empty() {
                    v.push(rule());
                }
                v.push(mine(OpX::AnimationPane));
                self.open_menu(x, y, v);
            }
            AtHand::Choice(c) => self.with_effect(|ed, i, k, x| {
                let Some((e, c)) = x.effect.and_then(|e| Some((e, presets::choices(e).get(c as usize)?))) else { return Ok(()) };
                ed.set_animation_effect(i, k, presets::with_choice(e, c.0), x.output)
            }),
            AtHand::Build(b) => {
                let Some(((_, k), ..)) = self.effect_at_hand() else { return };
                self.with_slides(|v, _| {
                    let i = v.current;
                    v.editor.as_mut().ok_or("no se puede editar")?.set_text_build(i, k, animation_pane::BUILDS.get(b as usize).and_then(|b| b.1))
                });
            }
            AtHand::Starts => {
                let now = self.effect_at_hand().map(|e| e.1.start);
                let v = animation_pane::STARTS.iter().enumerate().map(|(k, s)| entry(now == Some(s.1), crate::lang::tr(s.0).to_string(), AtHand::Begin(k as u8))).collect();
                self.open_menu(x, y, v);
            }
            AtHand::Begin(s) => self.with_effect(|ed, i, k, _| ed.set_animation_start(i, k, animation_pane::STARTS.get(s as usize).map_or(Start::Click, |s| s.1))),
            AtHand::EffectLengths | AtHand::Delays => {
                let Some((_, e, _)) = self.effect_at_hand() else { return self.notify("Elige una forma con animación") };
                let mut v: Vec<_> = if a == AtHand::Delays {
                    DELAYS.iter().map(|c| entry(e.delay_ms == *c as u32 * 10, lasts(*c as u32 * 10), AtHand::Delay(*c))).collect()
                } else {
                    LENGTHS.iter().map(|c| entry(e.dur_ms == *c as u32 * 10, lasts(*c as u32 * 10), AtHand::EffectLength(*c))).collect()
                };
                v.extend([rule(), mine(OpX::AnimationPane)]);
                self.open_menu(x, y, v);
            }
            AtHand::EffectLength(c) => self.with_effect(|ed, i, k, x| ed.set_animation_timing(i, k, x.delay_ms, Some(c as u32 * 10))),
            AtHand::Delay(c) => self.with_effect(|ed, i, k, _| ed.set_animation_timing(i, k, c as u32 * 10, None)),
            AtHand::Sooner(up) => {
                let Some(((a, b), _, n)) = self.effect_at_hand() else { return };
                // The one beside it goes to the other side.
                let (from, to) = if up { (a.wrapping_sub(1), b) } else { (b + 1, a) };
                if from < n {
                    self.with_slides(|v, _| {
                        let i = v.current;
                        v.editor.as_mut().ok_or("no se puede editar")?.move_animation(i, from, to)
                    });
                }
            }
            AtHand::Show(0) => {
                let mut p = Preference::current();
                p.console = !p.console;
                if let Err(e) = crate::settings::change(|s| p.write(s)) {
                    self.notify(e);
                }
            }
            AtHand::Show(k) => {
                self.with_slides(|v, _| {
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    let mut s = e.show_settings();
                    match k {
                        1 => s.use_timings = !s.use_timings,
                        2 => s.narration = !s.narration,
                        // A kiosk always begins again.
                        _ => {
                            s.looping = !s.looping;
                            s.kiosk = s.kiosk.filter(|_| s.looping);
                        }
                    }
                    e.set_show_settings(&s)
                });
            }
            AtHand::Anchors => {
                let now = self.frame_at_hand().map(|f| f.anchor);
                let v = ANCHORS.iter().enumerate().map(|(k, s)| entry(now == Some(k as u8), crate::lang::tr(s).to_string(), AtHand::Anchor(k as u8))).collect();
                self.open_menu(x, y, v);
            }
            AtHand::Anchor(k) => {
                if !self.on_cells(|e, i, id, g| e.set_cells(i, id, g, CellChange { anchor: Some(k), ..Default::default() })) {
                    self.change_frames(FrameChange { anchor: Some(k), ..Default::default() });
                }
            }
            AtHand::Columns => {
                let now = self.frame_at_hand().map(|f| f.columns);
                let names = ["Una columna", "Dos columnas", "Tres columnas"];
                let mut v: Vec<_> = names.iter().enumerate().map(|(k, s)| entry(now == Some(k as u8 + 1), crate::lang::tr(s).to_string(), AtHand::InColumns(k as u8 + 1))).collect();
                v.extend([rule(), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", super::objects::obj(OpO::Format(1)))]);
                self.open_menu(x, y, v);
            }
            AtHand::InColumns(n) => {
                // Some room between them, if there was none.
                let gap = self.frame_at_hand().filter(|f| n > 1 && f.gap < 1.).map(|_| 14.);
                self.change_frames(FrameChange { columns: Some(n), gap, ..Default::default() });
            }
            AtHand::Marks => {
                let mut v: Vec<_> = MARKS.iter().enumerate().map(|(k, m)| op(m.0, "", at_hand(AtHand::Mark(k as u8)))).collect();
                v.extend([rule(), op("Sin resaltado", "", at_hand(AtHand::Mark(u8::MAX)))]);
                self.open_menu(x, y, v);
            }
            AtHand::Mark(k) => {
                self.picker.mark = k;
                self.text_formats(vec![TextFormat::Highlight(mark_color(k))]);
            }
            AtHand::LastMark => self.at_hand_op(AtHand::Mark(self.picker.mark)),
            AtHand::Pen(k) => self.hold_pen(k == 1),
            AtHand::PenColors => self.pen_colors((x, y)),
            AtHand::PenColor(k) => self.pen_color(k),
            AtHand::SwapFont => self.open_swap_font(),
            AtHand::ToPage(on) => {
                if let Some(v) = self.slides() {
                    v.extra.to_page = on;
                }
                self.drawing_op(super::stroke::OpD::AlignMenu);
            }
            AtHand::Lines => {
                let mut v: Vec<_> = LINES.iter().enumerate().map(|(k, l)| op(l.0, "", at_hand(AtHand::Line(k as u8)))).collect();
                v.extend([rule(), op("Más bordes…", "", super::objects::obj(OpO::TableDialog(1)))]);
                self.open_menu(x, y, v);
            }
            AtHand::Line(k) => {
                let Some((_, sides)) = LINES.get(k as usize) else { return };
                let line = (k as usize + 1 < LINES.len()).then_some((1., 0, 0));
                let side = |j: usize| sides[j].then_some(line);
                let c = CellChange { outside: [0, 1, 2, 3].map(side), inside: [4, 5].map(side), ..Default::default() };
                if !self.on_cells(|e, i, id, g| e.set_cells(i, id, g, c)) {
                    self.notify("Pulsa antes en una celda de la tabla");
                }
            }
            AtHand::LineSize(rows) => self.open_line_sizes(rows),
            AtHand::Pick(k) => {
                let Some(v) = self.slides() else { return };
                let Some(id) = v.a_table() else { return };
                if k == 2 {
                    v.leave_text();
                    (v.extra.cells, v.sel) = (None, vec![id]);
                    return;
                }
                let Some((_, g)) = v.table_target().filter(|_| v.text.is_some()) else { return self.notify("Pulsa antes en una celda de la tabla") };
                let end = v.shape(id).map_or((0, 0), |s| s.cells.iter().fold((0, 0), |m, c| (m.0.max(c.row), m.1.max(c.col))));
                let (from, to) = if k == 0 { ((g.row, 0), (g.last_row, end.1)) } else { ((0, g.col), (end.0, g.last_col)) };
                v.extra.cells = Some(cells::ChosenCells { shape: id, from, to });
                if let Some(t) = &mut v.text {
                    t.cur = t.anchor;
                }
            }
        }
    }
    /// How the text sits in the shape chosen, or in the cell.
    fn frame_at_hand(&mut self) -> Option<presentation::TextFrame> {
        let id = self.affected().first().copied()?;
        let v = self.slides()?;
        let at = v.table_target().map(|t| (t.1.row, t.1.col));
        let s = v.shape(id)?;
        if s.cells.is_empty() {
            return s.text.as_ref().map(|t| t.frame);
        }
        s.cells.iter().find(|c| at.is_none_or(|a| a == (c.row, c.col))).map(|c| c.text.frame)
    }
    /// Changes the cells chosen, or all of them if the table is chosen whole. False if it is not a table.
    fn on_cells(&mut self, f: impl FnOnce(&mut presentation::edit::Editor, usize, u32, CellRange) -> Result<(), String>) -> bool {
        let Some((id, g)) = self.slides().and_then(|v| {
            let all = CellRange { last_row: usize::MAX, last_col: usize::MAX, ..Default::default() };
            Some((v.a_table()?, v.table_target().filter(|_| v.text.is_some()).map_or(all, |t| t.1)))
        }) else { return false };
        self.with_slides(|v, _| {
            let i = v.current;
            f(v.editor.as_mut().ok_or("no se puede editar")?, i, id, g)
        });
        true
    }
    fn change_frames(&mut self, c: FrameChange) {
        let ids = self.affected();
        if ids.is_empty() {
            return self.notify("elige un cuadro con texto");
        }
        self.with_slides(|v, f| {
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.set_text_frame(i, &ids, c)?;
            for id in ids {
                e.refit(i, id, f)?;
            }
            Ok(())
        });
    }
    /// What the box of a value says.
    pub(in crate::ui) fn at_hand_text(&mut self, a: AtHand) -> String {
        const NONE: &str = "—";
        match a {
            AtHand::Lengths => {
                let t = self.transition_here();
                value("Duración", if t.kind == Kind::Nothing { NONE.into() } else { lasts(t.ms) })
            }
            AtHand::Stays => {
                let now = self.coming_here().and_then(|c| c.1);
                value("Pasar sola", now.map_or(crate::lang::tr("No").into(), lasts))
            }
            AtHand::LineSize(rows) => {
                let size = self.slides().and_then(|v| v.line_sizes()).and_then(|s| s.2[rows as usize]);
                value(if rows { "Alto" } else { "Ancho" }, size.map_or(NONE.into(), |s| format!("{} {}", measures::show(s), measures::name())))
            }
            _ => {
                let e = self.effect_at_hand().map(|e| e.1);
                let said = |f: fn(&PaneEffect) -> String| e.as_ref().map_or(NONE.into(), f);
                match a {
                    AtHand::Starts => value("Empieza", said(|e| crate::lang::tr(animation_pane::STARTS.iter().find(|s| s.1 == e.start).map_or(NONE, |s| s.0)).to_lowercase())),
                    AtHand::EffectLengths => value("Duración", said(|e| if e.dur_ms > 1 { lasts(e.dur_ms) } else { NONE.into() })),
                    AtHand::Delays => value("Retraso", said(|e| lasts(e.delay_ms))),
                    _ => String::new(),
                }
            }
        }
    }
    /// Whether it is on, if that means something, and whether it can be done.
    pub(in crate::ui) fn at_hand_state(&mut self, a: AtHand) -> (Option<bool>, bool) {
        match a {
            AtHand::Ways => (None, !ways(self.transition_here()).0.is_empty()),
            AtHand::Lengths => (None, self.transition_here().kind != Kind::Nothing),
            AtHand::Click => (Some(self.coming_here().is_none_or(|c| c.2)), true),
            AtHand::Choices | AtHand::Starts | AtHand::Delays => (None, self.effect_at_hand().is_some()),
            AtHand::EffectLengths => (None, self.effect_at_hand().is_some_and(|e| e.1.dur_ms > 1 && !matches!(e.1.effect, Some(Effect::Media(_))))),
            AtHand::Sooner(up) => (None, self.effect_at_hand().is_some_and(|((a, b), _, n)| if up { a > 0 } else { b + 1 < n })),
            AtHand::Show(0) => (Some(Preference::current().console), true),
            AtHand::Show(k) => {
                let s = self.slides().and_then(|v| Some(v.editor.as_mut()?.show_ticks())).unwrap_or([true, true, false]);
                (Some(s[(k as usize - 1).min(2)]), true)
            }
            AtHand::Pen(k) => (Some(self.slides().is_some_and(|v| v.extra.pens.marker == Some(k == 1))), true),
            AtHand::Anchors | AtHand::Columns => (None, self.frame_at_hand().is_some()),
            AtHand::LineSize(_) => (None, self.slides().is_some_and(|v| v.a_table().is_some())),
            AtHand::Anchor(k) => (self.frame_at_hand().map(|f| f.anchor == k), true),
            _ => (None, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn bench(slides: usize) -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        for i in 1..slides {
            b.app.slides().unwrap().editor.as_mut().unwrap().new_slide(Some(i - 1), 1).unwrap();
        }
        b.paint();
        b
    }
    fn editor(b: &mut Bench) -> &mut presentation::edit::Editor {
        b.app.slides().unwrap().editor.as_mut().unwrap()
    }

    #[test]
    fn a_transition_for_the_slides_picked() {
        let mut b = bench(3);
        (b.app.slides().unwrap().extra.picked, b.app.slides().unwrap().current) = (vec![0, 2], 2);
        assert!(!b.app.at_hand_state(AtHand::Ways).1 && !b.app.at_hand_state(AtHand::Lengths).1);
        b.app.make(Action::Impress(Op::Transition(Kind::Push.index() as u8)));
        b.app.make(at_hand(AtHand::Way(1)));
        b.app.make(at_hand(AtHand::Length(150)));
        b.app.make(at_hand(AtHand::Stay(5)));
        b.app.make(at_hand(AtHand::Click));
        let want = Transition { kind: Kind::Push, dir: Kind::Push.directions()[1].0, ms: 1500 };
        let v = b.app.slides().unwrap();
        assert_eq!([0, 1, 2].map(|i| v.transition(i).kind != Kind::Nothing), [true, false, true]);
        assert_eq!((v.transition(0), v.transition(2)), (want, want));
        let e = editor(&mut b);
        assert_eq!([0, 1, 2].map(|i| (e.advance(i), e.by_click(i))), [(Some(5000), false), (None, true), (Some(5000), false)]);
        assert!(b.app.at_hand_text(AtHand::Lengths).ends_with(&format!("{} s", animation_pane::seconds(1500))));
        assert_eq!(b.app.at_hand_state(AtHand::Click).0, Some(false));
        // Each one is a step to undo, with all its slides.
        b.app.make(Action::Undo);
        let e = editor(&mut b);
        assert_eq!([0, 2].map(|i| (e.advance(i), e.by_click(i))), [(Some(5000), true); 2]);
        // The background and the layout go to them too.
        b.app.make(Action::Impress(Op::Master(OpP::Background(Some(0x112233)))));
        b.app.make(Action::Impress(Op::Layout(3)));
        let e = editor(&mut b);
        assert_eq!([0, 1, 2].map(|i| (e.background_color(i), e.layout_of(i) == Some(3))), [(Some(0x112233), true), (None, false), (Some(0x112233), true)]);
    }
    #[test]
    fn the_effect_of_a_list() {
        let mut b = bench(2);
        b.app.slides().unwrap().go_to(1).unwrap();
        b.paint();
        let v = b.app.slides().unwrap();
        let (id, body) = v.shapes().iter().rev().find_map(|s| Some((s.id, s.text.as_ref()?.body))).unwrap();
        editor(&mut b).write(1, id, body, BodyPos::default(), BodyPos::default(), "uno\ndos\ntres", &[]).unwrap();
        b.app.slides().unwrap().sel = vec![id];
        assert!(!b.app.at_hand_state(AtHand::Starts).1);
        b.app.make(Action::Impress(Op::Effect(1, false)));
        // It comes paragraph by paragraph, and what is changed is of all of them.
        let list = editor(&mut b).animation_list(1);
        assert!(list.len() == 3 && list.iter().all(|e| e.build_level == Some(1)), "{list:?}");
        b.app.make(at_hand(AtHand::EffectLength(200)));
        b.app.make(at_hand(AtHand::Delay(50)));
        b.app.make(at_hand(AtHand::Begin(2)));
        assert!(editor(&mut b).animation_list(1).iter().all(|e| (e.dur_ms, e.delay_ms, e.start) == (2000, 500, Start::AfterPrevious)));
        assert_eq!(b.app.at_hand_state(AtHand::Sooner(true)), (None, false));
        // Another before it: the three go together to the front.
        let title = b.app.slides().unwrap().shapes().iter().find(|s| s.id != id).unwrap().id;
        editor(&mut b).set_effect(1, &[title], Some((Effect::Appear, false))).unwrap();
        b.app.make(at_hand(AtHand::Sooner(false)));
        let of = |b: &mut Bench| editor(b).animation_list(1).iter().map(|e| e.shape == Some(id)).collect::<Vec<_>>();
        assert_eq!(of(&mut b), [false, true, true, true]);
        b.app.make(at_hand(AtHand::Sooner(true)));
        assert_eq!(of(&mut b), [true, true, true, false]);
        b.app.make(at_hand(AtHand::Build(0)));
        assert_eq!(of(&mut b), [true, false]);
        // A second effect of the same one is whole, as the user left it.
        b.app.make(Action::Impress(Op::Effect(0, true)));
        assert!(editor(&mut b).animation_list(1).iter().all(|e| e.build_level.is_none()));
    }
    #[test]
    fn how_the_text_sits() {
        let mut b = bench(1);
        let id = editor(&mut b).insert_text_box(0, [50., 50., 200., 100.]).unwrap();
        b.app.slides().unwrap().sel = vec![id];
        b.paint();
        b.app.make(at_hand(AtHand::Anchor(2)));
        b.app.make(at_hand(AtHand::InColumns(2)));
        b.paint();
        let f = b.app.frame_at_hand().unwrap();
        assert_eq!((f.anchor, f.columns, f.gap > 10.), (2, 2, true));
        assert_eq!(b.app.at_hand_state(AtHand::Anchor(2)).0, Some(true));
        // In a table, the cells chosen.
        let id = editor(&mut b).insert_table(0, 3, 3).unwrap();
        b.paint();
        let v = b.app.slides().unwrap();
        let body = v.shape(id).unwrap().cells[4].text.body;
        v.write_cell(id, body, BodyPos::default());
        b.app.make(at_hand(AtHand::Pick(1)));
        b.app.make(at_hand(AtHand::Anchor(1)));
        b.app.make(at_hand(AtHand::Line(0)));
        b.paint();
        let v = b.app.slides().unwrap();
        assert_eq!(v.chosen_cells().map(|c| c.1), Some(CellRange { row: 0, col: 1, last_row: 2, last_col: 1 }));
        assert!(v.shape(id).unwrap().cells.iter().all(|c| (c.text.frame.anchor == 1) == (c.col == 1)));
        b.app.make(at_hand(AtHand::Pick(2)));
        b.app.make(at_hand(AtHand::Anchor(2)));
        b.paint();
        let v = b.app.slides().unwrap();
        assert!(v.text.is_none() && v.shape(id).unwrap().cells.iter().all(|c| c.text.frame.anchor == 2));
    }
    #[test]
    fn what_the_show_does() {
        let mut b = bench(1);
        for k in 1..4 {
            let was = b.app.at_hand_state(AtHand::Show(k)).0;
            b.app.make(at_hand(AtHand::Show(k)));
            assert_eq!(b.app.at_hand_state(AtHand::Show(k)).0, was.map(|x| !x));
        }
        let s = editor(&mut b).show_settings();
        assert_eq!((s.use_timings, s.narration, s.looping), (false, false, true));
    }
    #[test]
    fn every_list_opens() {
        let mut b = bench(1);
        b.app.make(Action::Impress(Op::Transition(Kind::Wheel(4).index() as u8)));
        let v = b.app.slides().unwrap();
        v.sel = vec![v.shapes()[0].id];
        b.app.make(Action::Impress(Op::Effect(2, false)));
        for a in [AtHand::Ways, AtHand::Lengths, AtHand::Stays, AtHand::Choices, AtHand::Starts, AtHand::EffectLengths, AtHand::Delays, AtHand::Anchors, AtHand::Columns, AtHand::Marks, AtHand::Lines] {
            assert!(drops(a), "{a:?}");
            b.app.make(at_hand(a));
            b.paint();
            assert!(b.app.menu.take().is_some(), "{a:?}");
        }
    }
}
