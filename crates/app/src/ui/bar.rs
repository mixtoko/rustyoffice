//! Format bar, menus, questions and text fields.
use super::shared::buttons::Bar;
use super::my_bars::Slot;
use super::impress::layout_menu;
use super::*;
use render::{Face, Dash};

pub(super) const FORMAT_BAR_HEIGHT: f32 = 34.;
const ROW_H: f32 = 26.;

#[derive(Clone, Debug, Default)]
pub(super) struct Choice {
    pub text: String,
    pub shortcut: &'static str,
    /// Without a command it is a separator line.
    pub order: Option<Action>,
    /// Nothing to do it on: seen, but not chosen.
    pub off: bool,
}
impl Choice {
    /// Greyed out unless it can be done.
    pub fn only_if(self, can: bool) -> Choice {
        Choice { off: !can, ..self }
    }
}
#[derive(Clone, Debug)]
pub(super) enum List {
    Options(Vec<Choice>),
    /// Size of a new table.
    Grid,
    /// RustyDraw's shape gallery, on a group.
    Gallery(u8),
    /// The looks of the shapes of a slide or, with `true`, of its pictures.
    Looks(bool),
}
/// Under the squares of the grid of a new table: a table of any other size.
const GRID_MORE: usize = 64;
const NEW_TABLE: Action = Action::Dialog(super::dialog::Act::Open(super::dialog::Open::NewTable));
#[derive(Clone, Debug)]
pub(super) struct Menu {
    pub x: f32,
    pub y: f32,
    pub what: List,
    /// Option highlighted with the keyboard, or the one that has another menu open.
    pub which: Option<usize>,
    /// The menu this one was opened from, which is still seen behind it.
    pub up: Option<Box<Menu>>,
    /// Which one of the menu bar it is.
    pub top: Option<super::menus::Go>,
}
impl Menu {
    pub fn new(x: f32, y: f32, what: List) -> Menu {
        Menu { x, y, what, which: None, up: None, top: None }
    }
    /// The first of those that are open.
    pub fn root(&self) -> &Menu {
        self.up.as_ref().map_or(self, |m| m.root())
    }
}
/// Before the entries that can have a check mark, while they do not.
pub(super) const NO_MARK: &str = "     ";
pub(super) fn op(text: impl Into<String>, shortcut: &'static str, order: Action) -> Choice {
    Choice { text: text.into(), shortcut, order: Some(order), off: false }
}
pub(super) fn rule() -> Choice {
    Choice::default()
}
/// A menu laid out: its box, and its entries in columns of `by`.
#[derive(Default)]
struct MenuBox {
    c: Rect,
    v: Vec<Choice>,
    ws: Vec<f32>,
    by: usize,
    /// Room for the check marks in the entries that have none.
    indent: f32,
    squeezed: bool,
}
impl MenuBox {
    fn row(&self, i: usize) -> Rect {
        let (Some(q), n) = (self.v.get(i), i / self.by.max(1)) else { return self.c };
        // A line that would open a column takes no room, so that all begin at the same height.
        let skipped = if n > 0 && i % self.by > 0 && self.v[n * self.by].order.is_none() { row_height(&self.v[n * self.by]) } else { 0. };
        let y = self.v[n * self.by..i].iter().map(row_height).sum::<f32>() - skipped;
        [self.c[0] + self.ws[..n].iter().sum::<f32>() + 3., self.c[1] + 4. + y, self.ws[n] - 6., row_height(q)]
    }
}
fn row_height(x: &Choice) -> f32 {
    if layout_menu::of(x.order).is_some() { layout_menu::ROW } else if x.order.is_some() { ROW_H } else { 9. }
}
fn marked(x: &Choice) -> bool {
    x.text.starts_with(NO_MARK) || x.text.starts_with("✓ ")
}
/// Menus and boxes whose text comes from the document (style and font names, synonyms): not translated.
pub(super) fn is_document_cmd(a: Option<Action>) -> bool {
    matches!(a, Some(Action::Style(_) | Action::Font(_) | Action::StylesMenu | Action::FontsMenu | Action::WriterLayout(super::writer_layout::Am::Synonym(_))))
}
/// N, K, S on the bold, italic and underline buttons: their initials in each language.
pub(super) fn format_letter(s: &'static str, a: Action) -> &'static str {
    crate::ui::locale_ui::format_letter(s, a)
}

pub(super) const COLORS: [u32; 40] = [
    0x000000, 0x404040, 0x7F7F7F, 0xA6A6A6, 0xD9D9D9, 0xF2F2F2, 0xFFFFFF, 0x1F3864, 0x833C0B, 0x385623, //
    0xC00000, 0xFF0000, 0xFFC000, 0xFFFF00, 0x92D050, 0x00B050, 0x00B0F0, 0x0070C0, 0x002060, 0x7030A0, //
    0xF4B6B6, 0xFAD7AC, 0xFFF2CC, 0xFFFFCC, 0xE2EFDA, 0xC6E0B4, 0xDDEBF7, 0xBDD7EE, 0xD9E1F2, 0xE4DFEC, //
    0xE06666, 0xF6B26B, 0xFFD966, 0xFFF176, 0xA9D08E, 0x63BE7B, 0x9BC2E6, 0x5B9BD5, 0x8EA9DB, 0xB4A7D6,
];

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Icon {
    Undo,
    Redo,
    Left,
    Center,
    Right,
    Justify,
    Fit,
    Merge,
    Borders,
    Fill(Option<u32>),
    Char(Option<u32>),
    Bullets,
    Numbers,
    Indent(bool),
    LineRule,
    Chart,
    Brush,
}
fn line(o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), g: f32, color: u32) {
    o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: g, color, dash: Dash::Solid });
}

impl App {
    /// Icon centred on (x, y), about 16 pixels across.
    pub(super) fn icon(&mut self, o: &mut Vec<Command>, i: Icon, x: f32, y: f32, color: u32, t: &Theme) {
        let mut rows = |v: [(f32, f32); 4]| v.iter().enumerate().for_each(|(k, (a, b))| line(o, (x + a, y - 6. + k as f32 * 4.), (x + b, y - 6. + k as f32 * 4.), 1.4, color));
        match i {
            Icon::Left => rows([(-7., 7.), (-7., 2.), (-7., 7.), (-7., 0.)]),
            Icon::Center => rows([(-7., 7.), (-4., 4.), (-7., 7.), (-3., 3.)]),
            Icon::Right => rows([(-7., 7.), (-2., 7.), (-7., 7.), (0., 7.)]),
            Icon::Justify => rows([(-7., 7.); 4]),
            Icon::Chart => {
                line(o, (x - 7., y + 6.5), (x + 7., y + 6.5), 1.4, color);
                for (a, al, c) in [(-5.5, 6., color), (-1.5, 11., t.accent), (2.5, 8., color)] {
                    o.push(Command::Rect { x: x + a, y: y + 5. - al, w: 3., h: al, color: c });
                }
            }
            Icon::Bullets => {
                rows([(-2., 7.), (-2., -2.), (-2., 7.), (-2., 7.)]);
                o.truncate(o.len() - 4);
                for k in [-5., 0., 5.] {
                    line(o, (x - 2., y + k), (x + 7., y + k), 1.4, color);
                    o.push(Command::Rect { x: x - 7., y: y + k - 1.2, w: 2.6, h: 2.6, color });
                }
            }
            Icon::Numbers => {
                for (n, k) in [("1", -5.), ("2", 0.), ("3", 5.)] {
                    line(o, (x - 1., y + k), (x + 7., y + k), 1.4, color);
                    self.label(o, n, x - 5., y + k, 8., color, true);
                }
            }
            Icon::Indent(more) => {
                line(o, (x - 7., y - 6.), (x + 7., y - 6.), 1.4, color);
                line(o, (x, y - 2.), (x + 7., y - 2.), 1.4, color);
                line(o, (x, y + 2.), (x + 7., y + 2.), 1.4, color);
                line(o, (x - 7., y + 6.), (x + 7., y + 6.), 1.4, color);
                let (a, b) = if more { (-7., -3.) } else { (-3., -7.) };
                o.push(Command::Polygon { points: vec![(x + a, y - 3.), (x + b, y), (x + a, y + 3.)], color });
            }
            Icon::LineRule => {
                for k in [-5., 0., 5.] {
                    line(o, (x - 1., y + k), (x + 7., y + k), 1.4, color);
                }
                line(o, (x - 5., y - 4.), (x - 5., y + 4.), 1.2, color);
                for s in [-1., 1.] {
                    o.push(Command::Polygon { points: vec![(x - 7.5, y + s * 3.), (x - 2.5, y + s * 3.), (x - 5., y + s * 7.)], color });
                }
            }
            Icon::Brush => {
                line(o, (x + 6., y - 7.), (x + 1.5, y - 1.5), 2.6, color);
                line(o, (x - 2.5, y - 3.), (x + 3.5, y + 2.), 1.8, color);
                o.push(Command::Polygon { points: vec![(x - 3.5, y - 1.8), (x + 2.2, y + 3.), (x - 3., y + 7.5), (x - 8., y + 4.)], color: t.accent });
            }
            Icon::Undo | Icon::Redo => {
                let s = if i == Icon::Undo { 1. } else { -1. };
                let p = [(-6., -2.), (2., -2.), (5.5, 0.), (6.5, 3.), (5., 6.), (1., 6.5)];
                for w in p.windows(2) {
                    line(o, (x + s * w[0].0, y + w[0].1), (x + s * w[1].0, y + w[1].1), 1.5, color);
                }
                line(o, (x - s * 6., y - 2.), (x - s * 2., y - 6.), 1.5, color);
                line(o, (x - s * 6., y - 2.), (x - s * 2., y + 2.), 1.5, color);
            }
            Icon::Fit => {
                line(o, (x - 7., y - 5.), (x + 7., y - 5.), 1.4, color);
                line(o, (x - 7., y), (x + 5., y), 1.4, color);
                line(o, (x + 5., y), (x + 6.5, y + 2.5), 1.4, color);
                line(o, (x + 6.5, y + 2.5), (x + 5., y + 5.), 1.4, color);
                line(o, (x + 5., y + 5.), (x, y + 5.), 1.4, color);
                line(o, (x, y + 5.), (x + 2.5, y + 2.7), 1.4, color);
                line(o, (x, y + 5.), (x + 2.5, y + 7.3), 1.4, color);
                line(o, (x - 7., y + 5.), (x - 4., y + 5.), 1.4, color);
            }
            Icon::Merge => {
                o.extend(render::frame(x - 8., y - 6., 16., 12., 1.2, color));
                line(o, (x - 5., y), (x + 5., y), 1.3, color);
                for s in [-1., 1.] {
                    line(o, (x + s * 1.5, y), (x + s * 4., y - 2.5), 1.3, color);
                    line(o, (x + s * 1.5, y), (x + s * 4., y + 2.5), 1.3, color);
                }
            }
            Icon::Borders => {
                o.extend(render::frame(x - 7., y - 7., 14., 14., 1.4, color));
                line(o, (x, y - 6.), (x, y + 6.), 1., t.muted);
                line(o, (x - 6., y), (x + 6., y), 1., t.muted);
            }
            Icon::Fill(c) => {
                o.push(Command::Polygon { points: vec![(x - 6., y - 1.), (x, y - 7.), (x + 6., y - 1.), (x, y + 4.)], color });
                o.push(Command::Polygon { points: vec![(x + 6.5, y - 1.), (x + 8.5, y + 3.), (x + 5., y + 3.)], color });
                o.push(Command::Rect { x: x - 8., y: y + 5., w: 16., h: 3.5, color: c.unwrap_or(t.line) });
            }
            Icon::Char(c) => {
                self.label(o, "A", x, y - 2.5, 15., color, true);
                o.push(Command::Rect { x: x - 8., y: y + 5., w: 16., h: 3.5, color: c.unwrap_or(color) });
                o.extend(c.map(|_| render::frame(x - 8., y + 5., 16., 3.5, 0.5, t.line)).into_iter().flatten());
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn checkbox(&mut self, o: &mut Vec<Command>, x: f32, w: f32, active: bool, a: Action, t: &Theme) -> Rect {
        let c = [x, TAB_HEIGHT + BAR_HEIGHT + 4., w, FORMAT_BAR_HEIGHT - 8.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        if active || over {
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if active { t.active_header } else { t.over } });
        }
        if over {
            self.help = Some((help(a), x, c[1] + c[3]));
            self.help_keys = self.keys_of(a);
        }
        super::access::pressed(c, active);
        self.areas.push((c, a));
        c
    }
    pub(super) fn format(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let y = TAB_HEIGHT + BAR_HEIGHT;
        o.push(Command::Rect { x: 0., y, w: aw, h: FORMAT_BAR_HEIGHT, color: t.bar });
        o.push(Command::Rect { x: 0., y: y + FORMAT_BAR_HEIGHT - 1. / self.e, w: aw, h: 1. / self.e, color: t.line });
        let Some(e) = self.appearance() else { return };
        let m = y + FORMAT_BAR_HEIGHT / 2.;
        let mut x = 6.;
        enum B {
            I(Icon, bool, Action),
            T(&'static str, bool, Action),
            /// Text with its fixed width and an arrow.
            L(String, f32, Action),
            /// Arrow of the button before it.
            More(Action),
            /// The last colour, and an arrow for another: of what is behind the letters or theirs.
            C(bool),
            Separator,
        }
        use B::*;
        // The text of a shape over the cells, and not a cell.
        let shape = e.paragraph.is_none() && self.about_shape_text();
        let comma = ::ooxml::regional::current().decimal == ',';
        let mut v = vec![I(Icon::Undo, false, Action::Undo), I(Icon::Redo, false, Action::Redo)];
        if self.can_copy_format() {
            v.push(I(Icon::Brush, self.brush.is_some(), Action::Letters(letters::Op::Brush)));
        }
        v.push(Separator);
        if let Some(n) = &e.paragraph {
            v.push(L(n.clone(), 120., Action::StylesMenu));
        } else if let Some(n) = self.cell_style_label().filter(|_| aw >= 1120.) {
            v.push(L(n, 122., Action::StylesMenu));
        }
        v.push(L(e.font.clone(), 120., Action::FontsMenu));
        v.extend([
            T("−", false, Action::Size(-1)),
            L(if e.size > 0. { crate::regional::decimal(format!("{}", (e.size * 10.).round() / 10.)) } else { String::new() }, 44., Action::MenuSize),
            T("+", false, Action::Size(1)),
            Separator,
            T("N", e.bold, Action::Bold),
            T("K", e.italic, Action::Italic),
            T("S", e.underline, Action::Underline),
            C(false),
            C(true),
        ]);
        if self.has_letters_menu() {
            v.push(T("x²", e.position != 0, Action::Letters(letters::Op::Menu)));
        }
        if self.editing_letters() {
            // In the place of the borders, which are of the whole cell.
            v.push(T("x²", e.position != 0, Action::Letters(letters::Op::Menu)));
        } else if e.paragraph.is_none() && !shape {
            v.push(I(Icon::Borders, false, Action::BordersMenu));
        }
        v.extend([Separator, I(Icon::Left, e.align == 0, Action::HAlign(0)), I(Icon::Center, e.align == 1, Action::HAlign(1)), I(Icon::Right, e.align == 2, Action::HAlign(2))]);
        if e.paragraph.is_some() || shape {
            v.push(I(Icon::Justify, e.align == 3, Action::HAlign(3)));
            if !shape {
                v.extend(super::writer_layout::direction::buttons(e.rtl).map(|(s, on, a)| T(s, on, a)));
            }
            let menu = if shape { impress::objects::obj(impress::OpO::ListMenu) } else { Action::Lists(lists::Op::Menu) };
            v.extend([Separator, I(Icon::Bullets, e.list == 1, Action::ListText(false)), I(Icon::Numbers, e.list == 2, Action::ListText(true)), More(menu), I(Icon::Indent(false), false, Action::Indent(-1)), I(Icon::Indent(true), false, Action::Indent(1)), I(Icon::LineRule, false, Action::LineSpacingMenu)]);
        } else {
            v.extend([
                I(Icon::Fit, e.wrap_text, Action::WrapText),
                I(Icon::Merge, e.merged_at, Action::Merge),
                Separator,
                L(e.format.clone(), 104., Action::FormatMenu),
                T(::ooxml::regional::current().currency, false, Action::Format(3)),
                T("%", false, Action::Format(5)),
                T(if comma { ",0−" } else { ".0−" }, false, Action::Decimals(-1)),
                T(if comma { ",0+" } else { ".0+" }, false, Action::Decimals(1)),
                Separator,
                T("Σ", false, Action::Sum),
                T("A↓Z", false, Action::Sort(false)),
                T("Z↓A", false, Action::Sort(true)),
                I(Icon::Chart, false, Action::ChartMenu),
            ]);
        }
        // In a narrow window the longest boxes shrink, so the menus at the end still fit.
        if aw < 1120. {
            for b in &mut v {
                if let L(_, w, Action::StylesMenu | Action::FontsMenu) = b {
                    *w = 90.;
                }
            }
        }
        for b in &mut v {
            if let L(s, w, a) = b {
                if !is_document_cmd(Some(*a)) {
                    *w = w.max(self.width(s, SIZE, false) + 26.);
                }
            }
        }
        // What does not fit goes into a «»» menu, from the end.
        let widths: Vec<f32> = v
            .iter()
            .map(|b| match b {
                I(..) => 29.,
                C(_) => picker::COLOR_BUTTON,
                T(s, _, a) => (self.width(format_letter(s, *a), SIZE, false) + 14.).max(26.) + 1.,
                L(_, w, _) => w + 2.,
                More(_) => 14.,
                Separator => 7.,
            })
            .collect();
        let what: Vec<Option<(Action, bool)>> = v
            .iter()
            .map(|b| match b {
                I(_, on, a) | T(_, on, a) => Some((*a, *on)),
                L(_, _, a) | More(a) => Some((*a, false)),
                C(fill) => Some((Action::MenuColor(*fill), false)),
                Separator => None,
            })
            .collect();
        let bar = if matches!(self.view(), Some(View::Sheet(_))) { Bar::Sheet } else { Bar::Text };
        let mut v: Vec<Option<B>> = v.into_iter().map(Some).collect();
        for s in self.fit_bar(bar, &widths, &what, aw) {
            let Some(b) = self.paint_slot(o, &mut x, s, t).and_then(|i| v[i].take()) else { continue };
            match b {
                Separator => {
                    o.push(Command::Rect { x: x + 3., y: y + 8., w: 1. / self.e, h: FORMAT_BAR_HEIGHT - 16., color: t.line });
                    x += 7.;
                }
                I(i, active, a) => {
                    let c = self.checkbox(o, x, 28., active, a, t);
                    let gray = matches!(a, Action::Undo) && !e.can.0 || matches!(a, Action::Redo) && !e.can.1;
                    self.icon(o, i, c[0] + 14., m, if gray { t.line } else { t.text }, t);
                    x += 29.;
                }
                C(fill) => {
                    self.color_button(o, x, fill, t);
                    x += picker::COLOR_BUTTON;
                }
                T(s, active, a) => {
                    let s = format_letter(s, a);
                    let w = (self.width(s, SIZE, false) + 14.).max(26.);
                    let c = self.checkbox(o, x, w, active, a, t);
                    match a {
                        Action::Bold | Action::Italic => {
                            let face = self.fonts.find("Carlito", a == Action::Bold, a == Action::Italic);
                            let shape = self.fonts.shape_text(&face, s);
                            o.push(Command::Text { x: c[0] + (w - shape.width * 15.) / 2., y: m + 5., size: 15., color: t.text, shape, rotation: 0. });
                        }
                        _ => {
                            self.label(o, s, c[0] + w / 2., m, 15., t.text, true);
                            if a == Action::Underline {
                                line(o, (c[0] + w / 2. - 5., m + 8.), (c[0] + w / 2. + 5., m + 8.), 1.3, t.text);
                            }
                        }
                    }
                    x += w + 1.;
                }
                More(a) => {
                    self.checkbox(o, x - 1., 14., false, a, t);
                    line(o, (x + 3., m - 1.5), (x + 6., m + 1.5), 1.3, t.muted);
                    line(o, (x + 6., m + 1.5), (x + 9., m - 1.5), 1.3, t.muted);
                    x += 14.;
                }
                L(s, w, a) => {
                    let c = self.checkbox(o, x, w, false, a, t);
                    o.extend(render::frame(c[0], c[1], c[2], c[3], 1. / self.e, t.line));
                    if a == Action::StylesMenu {
                        self.middle_clipped(o, &s, x + 6., m, w - 20., SIZE, t.text);
                    } else if is_document_cmd(Some(a)) {
                        self.raw_clipped(o, &s, x + 6., m, w - 20., SIZE, t.text);
                    } else {
                        self.clipped(o, &s, x + 6., m, w - 20., SIZE, t.text);
                    }
                    let fx = x + w - 9.;
                    line(o, (fx - 3., m - 1.5), (fx, m + 1.5), 1.3, t.muted);
                    line(o, (fx, m + 1.5), (fx + 3., m - 1.5), 1.3, t.muted);
                    x += w + 2.;
                }
            }
        }
        self.more_buttons(o, x, m, t);
        if let Some(a) = self.help.as_mut().filter(|a| a.0 == "Estilo del párrafo" && e.paragraph.is_none()) {
            a.0 = "Estilo de la celda";
        }
    }
    /// Which buttons of a bar do not fit, from the end: they are kept for its "»" menu, which takes
    /// 30 points. The ones that were taken out of it are not there either.
    pub(super) fn fit_bar(&mut self, bar: Bar, widths: &[f32], what: &[Option<(Action, bool)>], aw: f32) -> Vec<Slot> {
        let (slots, changed) = self.bar_slots(bar, what);
        let widths: Vec<f32> = slots.iter().map(|s| if let Slot::Item(i) = s { widths[*i] } else { s.width() }).collect();
        let what: Vec<Option<(Action, bool)>> = slots.iter().map(|s| match s {
            Slot::Item(i) => what[*i],
            Slot::Own(i) => Some((App::slot_order(bar, *i), false)),
            Slot::Line => None,
        }).collect();
        let added = changed.then(|| slots.iter().map(|s| matches!(s, Slot::Own(_))).collect());
        let mut out = self.shared.buttons.without(bar, &what, added);
        let seen = |out: &[bool]| slots.iter().zip(out).filter(|x| !x.1).map(|x| *x.0).collect();
        let mut used: f32 = widths.iter().zip(&out).filter(|x| !x.1).map(|x| x.0).sum();
        let gone = out.clone();
        self.hidden.clear();
        if used <= aw - 12. {
            return seen(&out);
        }
        for i in (0..widths.len()).rev() {
            if used <= aw - 12. - 30. {
                break;
            }
            if !out[i] {
                out[i] = true;
                used -= widths[i];
            }
        }
        self.hidden = (0..widths.len()).filter(|i| out[*i] && !gone[*i]).filter_map(|i| what[i]).collect();
        seen(&out)
    }
    /// The "»" of a bar, if something did not fit.
    pub(super) fn more_buttons(&mut self, o: &mut Vec<Command>, x: f32, m: f32, t: &Theme) {
        if !self.hidden.is_empty() {
            let c = self.checkbox(o, x, 28., false, Action::HiddenButtons, t);
            self.label(o, "»", c[0] + 14., m, 16., t.text, true);
        }
    }
    /// The buttons outside the toolbar that only show a sign say what they do too.
    pub(super) fn help_of_signs(&mut self, ah: f32) {
        if self.help.is_some() || self.modal() {
            return;
        }
        let Some((c, a)) = self.areas.iter().rev().find(|z| inside(z.0, self.mouse.0, self.mouse.1)).copied() else { return };
        let name = matches!(a, Action::Dialog(super::dialog::Act::Name(_)));
        let sign = a == super::calc_more::order(super::calc_more::More::Quick(super::calc_quick::Quick::AsText));
        if name || sign || matches!(a, Action::Close(_) | Action::TabList | Action::Zoom(_) | Action::Shared(super::shared::Cmd::Zoom(_) | super::shared::Cmd::Aloud(_)) | Action::NewSheet | Action::ScrollSheetTabs(_) | Action::WriterLayout(super::writer_layout::Am::RulerTab)) {
            let y = c[1] + c[3];
            // Those at the foot of the window have it above.
            self.help = Some((super::access::tooltip(a), c[0], if y + 32. > ah { c[1] - 34. } else { y }));
            self.help_keys = self.keys_of(a);
        }
    }
    /// What the button under the mouse does.
    pub(super) fn paint_help(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let keys = std::mem::take(&mut self.help_keys);
        if self.still == Some(self.mouse) {
            self.help = None;
            return;
        }
        let name = self.tab_name_under().filter(|_| self.menu.is_none() && !self.modal());
        let (s, x, y) = if let Some((s, x)) = name {
            self.help = None;
            (s, x, TAB_HEIGHT - 6.)
        } else {
            let Some((s, x, y)) = self.help.take().filter(|a| !a.0.is_empty() && self.menu.is_none()) else { return };
            let s = crate::lang::tr(s);
            (if keys.is_empty() { s.to_string() } else { format!("{s} ({})", crate::lang::shortcut(keys)) }, x, y)
        };
        // The name of a file can be longer than the window.
        let w = (self.raw_width(&s, 13., false) + 14.).min(aw - 6.);
        let x = x.min(aw - w - 4.).max(2.);
        #[cfg(test)]
        {
            self.help_box = Some([x, y + 8., w, 22.]);
        }
        o.push(Command::Rect { x, y: y + 8., w, h: 22., color: t.text });
        self.raw_clipped(o, &s, x + 7., y + 19., w - 13., 13., t.bar);
    }

    // ---------- Menus ----------

    pub(super) fn open_menu(&mut self, x: f32, y: f32, v: Vec<Choice>) {
        self.menu = Some(Menu::new(x, y, List::Options(v)));
        // Whatever drops down from it opens in the same place.
        self.menu_pos = (x, y);
    }
    /// Opens a button's menu, just below it.
    pub(super) fn drop_down(&mut self, a: Action) {
        // These come out of another menu, in the same place.
        let continues = matches!(a, Action::TableMenu | Action::PageMenu | Action::ChartMenu);
        let Some(c) = self.areas.iter().find(|z| z.1 == a).map(|z| z.0).or(continues.then_some([0.; 4])) else { return };
        // The chart button of the toolbar has its own place.
        let button = c[3] > 0. && a == Action::ChartMenu && c[1] < TAB_HEIGHT + BAR_HEIGHT + FORMAT_BAR_HEIGHT && (inside(c, self.mouse.0, self.mouse.1) || self.menu_pos == (0., 0.));
        // Asked for without the mouse and out of no menu: under its button or, if it is not in view, over the document.
        let alone = a == Action::TableMenu && self.by_key;
        let (x, y) = if alone && c[3] <= 0. { (self.content[0] + 12., self.content[1] + 12.) } else if continues && !button && !alone { self.menu_pos } else { (c[0], c[1] + c[3] + 1.) };
        self.menu_pos = (x, y);
        let any = matches!(self.view(), Some(View::Sheet(_) | View::Word(_)));
        // The styles of a text just opened are not known until it is prepared to be changed.
        if a == Action::StylesMenu && matches!(self.view(), Some(View::Word(_))) {
            if let Err(e) = self.prepare_word() {
                return self.notify(e);
            }
        }
        let v = match a {
            Action::FileMenu => {
                let mut v = self.new_options();
                v.insert(1, op("Nuevo desde plantilla…", "", Action::Common(super::common::Op::Templates)));
                v.splice(2..2, self.mailing_options());
                if self.is_current_drawing() {
                    v.extend(super::impress::drawing_file_menu());
                } else if self.is_presentation() {
                    v.extend([rule(), op("Guardar", "Ctrl+S", Action::Save), op("Guardar como…", "Ctrl+Mayús+S", Action::SaveAs), op("Presentar", "F5", Action::Present), op("Exportar a PDF…", "", Action::ExportPdf), op("Exportar diapositiva como imagen…", "", Action::Impress(super::impress::Op::ExportPng)), op("Exportar todas como imágenes…", "", Action::Impress(super::impress::Op::Master(super::impress::OpP::PngAll))), op("Exportar como vídeo…", "", Action::Impress(super::impress::Op::Master(super::impress::OpP::Video))), op("Exportar como GIF o imágenes…", "", Action::Impress(super::impress::Op::Master(super::impress::OpP::Film))), op("Exportar diapositiva como SVG…", "", Action::Impress(super::impress::Op::Drawing(super::impress::OpD::Export(true)))), op("Imprimir…", "Ctrl+P", Action::Print)]);
                } else if any {
                    v.extend([rule(), op("Guardar", "Ctrl+S", Action::Save), op("Guardar como…", "Ctrl+Mayús+S", Action::SaveAs)]);
                }
                self.file_options(&mut v);
                if matches!(self.view(), Some(View::Sheet(_) | View::Word(_) | View::Slides(_))) && !self.is_current_drawing() {
                    v.push(op("Guardar como plantilla…", "", Action::Common(super::common::Op::SaveTemplate)));
                }
                if matches!(self.view(), Some(View::Sheet(_) | View::Word(_))) {
                    v.extend([op("Configurar página…", "", Action::PageMenu), op("Encabezado…", "", Action::OpenHeaderFooter(false)), op("Pie y número de página…", "", Action::OpenHeaderFooter(true)), op("Exportar a PDF…", "", Action::ExportPdf), op("Imprimir…", "Ctrl+P", Action::Print)]);
                }
                v.extend(self.tools_file_menu());
                v.extend(self.password_menu());
                v.extend(self.signing_menu());
                v.extend(self.form_menu());
                if !self.tabs.is_empty() {
                    v.extend([rule(), op("Ver con LibreOffice", "", Action::Libreoffice), op("Cerrar", "Ctrl+W", Action::CloseCurrent)]);
                    v.extend(self.close_options());
                }
                v
            }
            Action::FontsMenu | Action::MenuSize | Action::MenuColor(_) => return self.pick_for_command(a),
            Action::HiddenButtons => {
                let k = self.menus_kind();
                let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { NO_MARK }, crate::lang::tr(s));
                self.hidden.iter().map(|(a, on)| op(mark(*on, hidden_label(*a, k)), "", *a)).collect()
            }
            // The text goes last, as it does everywhere.
            Action::FormatMenu => (0..=8).chain([10, 11, 9]).map(|i| op(super::sheet::format_label(i), "", Action::Format(if i == 5 { super::sheet::TWO_DECIMALS } else { i as u8 }))).chain([rule(), op("Más formatos de número…", "", Action::Dialog(super::dialog::Act::Open(super::dialog::Open::Format)))]).collect(),
            Action::BordersMenu => super::calc_quick::BORDERS.iter().map(|(s, k)| op(*s, "", Action::Borders(*k))).chain([rule(), op("Más bordes…", "", Action::Dialog(super::dialog::Act::Open(super::dialog::Open::Borders)))]).collect(),
            Action::ChartMenu => [op("Gráficos recomendados…", "", Action::Data(super::data::DataAction::Advised)), rule()].into_iter().chain(::spreadsheet::objects::CHARTS.iter().chain(&::spreadsheet::objects::MODERN).enumerate().map(|(i, s)| op(*s, "", Action::Chart(i as u8)))).collect(),
            Action::StylesMenu => match self.view() {
                Some(View::Word(v)) => v.styles().into_iter().enumerate().map(|(i, s)| op(s, "", Action::Style(i as u16))).collect(),
                Some(View::Sheet(_)) => self.cell_style_menu(),
                _ => return,
            },
            Action::LineSpacingMenu => super::word::LINE_SPACINGS.iter().enumerate().map(|(i, f)| op(crate::regional::decimal(format!("{f}")), "", Action::LineRule(i as u8))).chain(self.spacing_options()).chain(self.is_writer().then(|| op("Opciones de interlineado…", "", Action::Writer(super::writer::Extra::Spacing)))).chain((self.about_shape_text() || matches!(self.view(), Some(View::Slides(_)))).then(|| op("Párrafo…", "", impress::objects::obj(impress::OpO::Paragraph)))).collect(),
            Action::InsertMenu => {
                let mut v = vec![op("Tabla…", "", Action::TableMenu), op("Imagen…", "", Action::Image), op("Código QR…", "", Action::Shared(super::shared::Cmd::Qr)), op("Ecuación…", "", Action::Equation), op("Salto de página", "Ctrl+Intro", Action::PageBreak)];
                v.extend(self.writer_insert_menu());
                if matches!(self.view(), Some(View::Word(_))) {
                    v.insert(2, super::dialog::new_chart());
                    v.insert(6, Self::line_option());
                    v.extend(self.layout_insert_options());
                    v.push(self.envelope_option());
                }
                if matches!(self.view(), Some(View::Word(v)) if v.in_table()) {
                    v.extend(super::word::table_options());
                }
                v
            }
            Action::PageMenu => self.page_options(),
            Action::TableMenu => {
                self.menu = Some(Menu::new(x, y, List::Grid));
                return;
            }
            _ => return,
        };
        self.open_menu(x, y, v);
    }
    pub(super) fn page_options(&mut self) -> Vec<Choice> {
        use ooxml::paper::{self, Page, PAPERS};
        if matches!(self.view(), Some(View::Word(_))) {
            if let Err(e) = self.prepare_word() {
                self.notify(e);
                return vec![];
            }
        }
        let (w, h, m, excel) = match self.view() {
            Some(View::Sheet(v)) => {
                let Some(h) = v.sheet() else { return vec![] };
                let (p, m) = (h.print.paper, h.print.margin);
                (p.0, p.1, [m[2], m[1], m[3], m[0]], Some((h.print.fit, h.print.scale, h.print.gridlines)))
            }
            Some(View::Word(v)) => {
                let Some(s) = v.section() else { return vec![] };
                (s.width, s.height, s.margin, None)
            }
            _ => return vec![],
        };
        let o = |on: bool, t: &str, p: Page| op(format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(t)), "", Action::Page(p));
        let mut v = vec![o(w <= h, crate::lang::trc("papel", "Vertical"), Page::Rotated(false)), o(w > h, crate::lang::trc("papel", "Horizontal"), Page::Rotated(true)), rule()];
        v.extend(PAPERS.iter().enumerate().map(|(i, p)| o(paper::paper(w, h) == Some(i as u8), p.0, Page::Paper(i as u8))));
        v.push(rule());
        v.extend(paper::margin_presets(excel.is_some()).iter().enumerate().map(|(i, p)| o(paper::margins(m, excel.is_some()) == Some(i as u8), p.0, Page::Margins(i as u8))));
        v.extend(self.layout_page_options());
        if let Some((a, e, c)) = excel {
            v.push(rule());
            for (t, x) in [("Tamaño real", None), ("Ajustar las columnas a una página", Some((1, 0))), ("Ajustar la hoja a una página", Some((1, 1)))] {
                v.push(o(a == x && (x.is_some() || e == 1.), t, Page::Fit(x)));
            }
            v.extend([rule(), o(c, "Imprimir las líneas de la cuadrícula", Page::Gridlines(!c)), rule()]);
            v.push(op("     Formato de página…", "", Action::Dialog(super::dialog::Act::Open(super::dialog::Open::SheetPaper))));
        }
        v
    }
    pub(super) fn paint_menu(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        self.menu_levels.clear();
        let Some(menu) = self.menu.take() else { return };
        // Clicking outside closes it.
        let under = self.areas.len();
        self.areas.push(([0., 0., aw, ah], Action::CloseMenu));
        // The menus of the bar do not go over it, where there is room.
        let from = menu.root();
        let top = if from.top.is_some() && ah - from.y > 150. { from.y } else { 2. };
        let mut chain = vec![&menu];
        while let Some(m) = chain[chain.len() - 1].up.as_deref() {
            chain.push(m);
        }
        chain.reverse();
        // Each goes beside the entry that opened it or, without room there, over its menu.
        let mut lists: Vec<(MenuBox, bool)> = vec![];
        for (i, m) in chain.iter().enumerate() {
            let mut b = self.measure_menu(m, aw, ah, top);
            let mut over = false;
            if let Some(((p, _), which)) = lists.last().zip(chain.get(i.wrapping_sub(1)).and_then(|m| m.which)) {
                let row = p.row(which);
                let [_, _, w, h] = b.c;
                let y = (row[1] - 4.).min(ah - h - 2.).max(top.min(ah - h - 2.)).max(2.);
                let right = p.c[0] + p.c[2] - 2.;
                let x = if right + w <= aw { right } else if p.c[0] - w + 2. >= 0. { p.c[0] - w + 2. } else { over = true; (aw - w - 4.).min(row[0] + 24.).max(2.) };
                b.c = [x, y, w, h];
            }
            // One that would be half covered is not shown, and one it covers whole neither.
            let covers = |a: Rect| a[0] < b.c[0] + b.c[2] - 2.5 && b.c[0] < a[0] + a[2] - 2.5 && a[1] < b.c[1] + b.c[3] && b.c[1] < a[1] + a[3];
            for l in &mut lists {
                l.1 &= !over && !covers(l.0.c);
            }
            lists.push((b, true));
        }
        if menu.root().top.is_some() {
            // The other titles of the menu bar, to go from one to another.
            let free = |c: Rect| lists.iter().all(|(l, seen)| !seen || c[1] + c[3] <= l.c[1] || l.c[1] + l.c[3] <= c[1] || c[0] + c[2] <= l.c[0] || l.c[0] + l.c[2] <= c[0]);
            let titles: Vec<(Rect, Action)> = self.areas[..under].iter().filter(|z| matches!(z.1, Action::Menus(_)) && free(z.0)).copied().collect();
            self.areas.extend(titles);
        }
        for (i, (m, (b, seen))) in chain.iter().zip(lists).enumerate() {
            if !seen {
                continue;
            }
            self.menu_levels.push((self.areas.len(), b.c));
            if i > 0 && matches!(m.what, List::Options(_)) {
                // Its edges are not those of the menu under it.
                self.areas.push((b.c, Action::MenuOff));
            }
            self.draw_menu(o, m, b, i + 1 == chain.len(), aw, ah, t);
        }
        self.menu = Some(menu);
    }
    /// How a menu is laid out, where it was opened.
    fn measure_menu(&mut self, m: &Menu, aw: f32, ah: f32, top: f32) -> MenuBox {
        let v = match &m.what {
            List::Options(v) => v,
            List::Grid => return MenuBox { c: [m.x.min(aw - 196.).max(2.), m.y.min(ah - 244.).max(2.), 192., 242.], ..Default::default() },
            List::Looks(p) => return MenuBox { c: self.quick_frame(*p, (m.x, m.y), (aw, ah)), ..Default::default() },
            List::Gallery(k) => return MenuBox { c: super::impress::gallery_frame(m.x, m.y, *k, aw, ah), ..Default::default() },
        };
        let mut v = v.clone();
        // The real shortcuts, in this language.
        for x in &mut v {
            x.shortcut = self.shown_keys(x.order, x.shortcut);
        }
        // With check marks, the entries that cannot have one line up with those that can.
        let indent = if v.iter().any(marked) { self.raw_width(NO_MARK, SIZE, false) } else { 0. };
        let mut widths: Vec<f32> = v
            .iter()
            .map(|x| {
                let a = if x.shortcut.is_empty() { 0. } else { self.width(&crate::lang::shortcut(x.shortcut), 13., false) + 24. };
                let tw = if is_document_cmd(x.order) { self.raw_width(&x.text, SIZE, false) } else { self.width(&x.text, SIZE, false) };
                tw + a + 32. + if marked(x) { 0. } else { indent } + if layout_menu::of(x.order).is_some() { layout_menu::ROOM } else { 0. }
            })
            .collect();
        let h: f32 = v.iter().map(row_height).sum::<f32>() + 8.;
        // In two columns if it does not fit vertically.
        let room = ah - top - 6.;
        let mut cols = (h / room).ceil().max(1.);
        let (by, h) = loop {
            let by = ((v.len() as f32 / cols).ceil() as usize).max(1);
            let h = v.chunks(by).map(|c| c.iter().map(row_height).sum::<f32>()).fold(0., f32::max) + 8.;
            // The lines are not as high as the entries: with few of them, a column is higher than the others.
            if h <= room || by == 1 || cols >= 4. {
                break (by, h);
            }
            cols += 1.;
        };
        let columns = |widths: &[f32]| -> Vec<f32> { widths.chunks(by).map(|c| c.iter().copied().fold(120., f32::max)).collect() };
        let mut ws = columns(&widths);
        // Wider than the window: without the shortcuts and, if that is not enough, squeezed.
        if ws.iter().sum::<f32>() > aw - 6. {
            for (x, w) in v.iter_mut().zip(&mut widths) {
                if !x.shortcut.is_empty() {
                    *w -= self.width(&crate::lang::shortcut(x.shortcut), 13., false) + 24.;
                    x.shortcut = "";
                }
            }
            ws = columns(&widths);
        }
        let squeeze = ((aw - 6.) / ws.iter().sum::<f32>()).min(1.);
        ws.iter_mut().for_each(|w| *w *= squeeze);
        let whole: f32 = ws.iter().sum();
        let c = [m.x.min(aw - whole - 4.).max(2.), if m.y + h > ah { (ah - h - 2.).max(2.) } else { m.y }, whole, h];
        MenuBox { c, v, ws, by, indent, squeezed: squeeze < 1. }
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_menu(&mut self, o: &mut Vec<Command>, m: &Menu, b: MenuBox, last: bool, aw: f32, ah: f32, t: &Theme) {
        let frame = |o: &mut Vec<Command>, c: Rect| {
            o.push(Command::Overlay { x: c[0] + 2., y: c[1] + 3., w: c[2], h: c[3], color: 0, alpha: 0.18 });
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.bar });
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        };
        match &m.what {
            List::Options(_) => {
                frame(o, b.c);
                for (i, q) in b.v.iter().enumerate() {
                    let c = b.row(i);
                    let (x, w, yy) = (c[0] - 3., c[2] + 6., c[1]);
                    let Some(a) = q.order else {
                        // At the edge of a column it would part nothing.
                        if i % b.by > 0 && i % b.by + 1 < b.by && i + 1 < b.v.len() {
                            o.push(Command::Rect { x: x + 8., y: yy + 4., w: w - 16., h: 1. / self.e, color: t.line });
                        }
                        continue;
                    };
                    if !q.off && (inside(c, self.mouse.0, self.mouse.1) || m.which == Some(i)) {
                        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
                    }
                    // The keyboard's entry, visible as such.
                    if last && m.which == Some(i) {
                        o.extend(render::frame(c[0], c[1], c[2], c[3], 1.5, t.accent));
                    }
                    // Off, but still to be read.
                    let off = half(t.line, t.muted);
                    let color = if q.off { off } else { t.text };
                    let mut tx = x + 14. + if marked(q) { 0. } else { b.indent };
                    let middle = yy + c[3] / 2.;
                    if let Some(k) = layout_menu::of(q.order) {
                        self.paint_layout_entry(o, k, (tx, yy), t);
                        tx += layout_menu::ROOM;
                    }
                    if b.squeezed {
                        let s = if is_document_cmd(q.order) { q.text.as_ref() } else { crate::lang::tr(&q.text) }.to_string();
                        self.raw_clipped(o, &s, tx, middle, x + w - 8. - tx, SIZE, color);
                    } else if is_document_cmd(q.order) {
                        self.raw_label(o, &q.text, tx, middle, SIZE, color, false);
                    } else {
                        self.label(o, &q.text, tx, middle, SIZE, color, false);
                    }
                    if !q.shortcut.is_empty() {
                        let k = crate::lang::shortcut(q.shortcut);
                        let a = self.width(&k, 13., false);
                        self.label(o, &k, x + w - a - 12., middle, 13., if q.off { off } else { t.muted }, false);
                    }
                    self.areas.push((c, if q.off { Action::MenuOff } else { a }));
                }
            }
            List::Grid => {
                let c = b.c;
                frame(o, c);
                let mut size = (0, 0);
                for f in 0..8u8 {
                    for k in 0..8u8 {
                        let q = [c[0] + 8. + k as f32 * 22., c[1] + 30. + f as f32 * 22., 22., 22.];
                        if inside(q, self.mouse.0, self.mouse.1) {
                            size = (f + 1, k + 1);
                        }
                        self.areas.push((q, Action::Table(f + 1, k + 1)));
                    }
                }
                // Chosen with the keyboard.
                if let (0, Some(w)) = (size.0, m.which.filter(|w| *w < GRID_MORE)) {
                    size = ((w / 8 + 1) as u8, (w % 8 + 1) as u8);
                }
                for f in 0..8u8 {
                    for k in 0..8u8 {
                        let (x, y) = (c[0] + 9. + k as f32 * 22., c[1] + 31. + f as f32 * 22.);
                        let on = f < size.0 && k < size.1;
                        o.push(Command::Rect { x, y, w: 19., h: 19., color: if on { t.active_header } else { t.field } });
                        o.extend(render::frame(x, y, 19., 19., 1., if on { t.accent } else { t.line }));
                    }
                }
                let k = [c[0] + 6., c[1] + 210., c[2] - 12., 26.];
                if inside(k, self.mouse.0, self.mouse.1) || m.which == Some(GRID_MORE) {
                    o.push(Command::Rect { x: k[0], y: k[1], w: k[2], h: k[3], color: t.over });
                    if m.which == Some(GRID_MORE) {
                        o.extend(render::frame(k[0], k[1], k[2], k[3], 1.5, t.accent));
                    }
                }
                self.label(o, "Más…", k[0] + 6., k[1] + 13., SIZE, t.text, false);
                self.areas.push((k, NEW_TABLE));
                let s = if size.0 > 0 { crate::ui::rows_and_columns(size.0 as usize, size.1 as usize) } else { "Tamaño de la tabla".into() };
                self.label(o, &s, c[0] + 10., c[1] + 16., SIZE, t.text, false);
            }
            List::Looks(p) => {
                frame(o, b.c);
                self.paint_quick_list(o, *p, m.which, b.c, t);
            }
            List::Gallery(k) => self.paint_shape_gallery(o, b.c[0], b.c[1], (*k, m.which), aw, ah, t),
        }
    }
    /// Pressing outside a list that has dropped down closes it; if that is on another button, the
    /// button is pressed as well. Returns what is pressed.
    pub(super) fn under_list(&mut self, a: Option<Action>, x: f32, y: f32) -> Option<Action> {
        let picker = Action::Picker(super::picker::Op::Close);
        let opener = match a {
            Some(Action::CloseMenu) => self.menu.as_ref().map(|m| m.root()).map_or(self.menu_pos, |m| (m.x, m.y)),
            Some(o) if o == picker => self.picker.below().unwrap_or((0., 0.)),
            _ => return a,
        };
        let Some(k) = self.areas.iter().position(|z| Some(z.1) == a) else { return a };
        let Some(&(c, under)) = self.areas[..k].iter().rev().find(|z| inside(z.0, x, y)) else { return a };
        // Its own button only closes it, and so does the document.
        // The arrow of a button is where the whole of it ends.
        let arrow = a == Some(picker) && matches!(under, Action::MenuColor(_)) && self.picker.is_under(c);
        if (c[0], c[1] + c[3] + 1.) == opener || arrow || self.dialog.is_none() && inside(self.content, x, y) {
            return a;
        }
        self.menu = None;
        self.areas.truncate(k);
        Some(under)
    }
    /// Keys while a menu is open. Returns the chosen command; the menu is still there.
    pub(super) fn menu_key(&mut self, k: Key) -> Option<Action> {
        let m = self.menu.as_mut()?;
        let List::Options(v) = &m.what else {
            if matches!(m.what, List::Grid) {
                // A size, row by row, and what is under them.
                let w = m.which;
                match (k, w) {
                    (Key::Down, None) | (Key::Right, None) => m.which = Some(0),
                    (Key::Up, None) => m.which = Some(GRID_MORE),
                    (Key::Down, Some(i)) => m.which = Some((i + 8).min(GRID_MORE)),
                    (Key::Up, Some(GRID_MORE)) => m.which = Some(GRID_MORE - 8),
                    (Key::Up, Some(i)) if i >= 8 => m.which = Some(i - 8),
                    (Key::Right, Some(i)) if i < GRID_MORE && i % 8 < 7 => m.which = Some(i + 1),
                    (Key::Left, Some(i)) if i < GRID_MORE && i % 8 > 0 => m.which = Some(i - 1),
                    (Key::Enter, Some(GRID_MORE)) => return Some(NEW_TABLE),
                    (Key::Enter, Some(i)) => return Some(Action::Table((i / 8 + 1) as u8, (i % 8 + 1) as u8)),
                    (Key::Esc | Key::Left, _) => self.menu = m.up.take().map(|u| *u),
                    _ => {}
                }
                return None;
            }
            if let (List::Looks(p), false) = (&m.what, k == Key::Esc) {
                let p = *p;
                return self.quick_key(p, k);
            }
            if let (List::Gallery(cat), false) = (&m.what, k == Key::Esc) {
                let cat = *cat;
                return self.shape_gallery_key(cat, k);
            }
            if matches!(k, Key::Esc | Key::Left) {
                self.menu = m.up.take().map(|u| *u);
            }
            return None;
        };
        let n = v.len() as i32;
        let step = |i: i32, d: i32| (1..=n).map(|k| (i + d * k).rem_euclid(n)).find(|i| v[*i as usize].order.is_some() && !v[*i as usize].off).map(|i| i as usize);
        // Of a list to choose one from, the arrows start at the one there is.
        let now = m.which.or_else(|| {
            let mut on = v.iter().enumerate().filter(|x| x.1.text.starts_with("✓ ")).map(|x| x.0);
            on.next().filter(|_| on.next().is_none() && v.iter().all(marked))
        });
        match k {
            Key::Down => m.which = step(now.map_or(-1, |c| c as i32), 1),
            Key::Up => m.which = step(now.map_or(n, |c| c as i32), -1),
            Key::Home => m.which = step(-1, 1),
            Key::End => m.which = step(n, -1),
            Key::Enter => {
                return m.which.and_then(|i| v[i].order);
            }
            // Back to the menu it came from.
            Key::Esc => self.menu = m.up.take().map(|u| *u),
            _ => {}
        }
        None
    }

    // ---------- Questions ----------

    pub(super) fn paint_prompt(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        self.tell_lost();
        let at = self.prompt_button();
        let Some(p) = self.prompt.take() else {
            // The next question begins at its first button, also when it says the same.
            self.prompt_at = None;
            return;
        };
        // Nothing under it can be clicked.
        self.areas.iter_mut().for_each(|z| *z = ([0.; 4], Action::Dialog(super::dialog::Act::Nothing)));
        self.areas.push(([0., 0., aw, ah], Action::Dialog(super::dialog::Act::Nothing)));
        o.push(Command::Overlay { x: 0., y: 0., w: aw, h: ah, color: 0, alpha: 0.12 });
        let widths: Vec<f32> = p.buttons.iter().map(|b| self.width(b.0, SIZE, false) + 32.).collect();
        let w = (self.width(&p.text, 17., false) + 48.).max(p.detail.lines().map(|s| self.width(s, SIZE, false)).fold(0., f32::max) + 48.).max(widths.iter().sum::<f32>() + 60.).clamp(320f32.min(aw - 10.), (aw - 10.).max(320f32.min(aw)));
        // What does not fit goes in more lines, and the buttons in more rows.
        let title = self.lines(crate::lang::tr(&p.text), w - 48., 17., 4);
        let detail: Vec<String> = crate::lang::tr(&p.detail).lines().flat_map(|s| if s.is_empty() { vec![String::new()] } else { self.lines(s, w - 48., SIZE, 6) }).collect();
        let mut places = vec![(0., 0.); widths.len()];
        let (mut bx, mut row) = (w - 20., 0.);
        for i in (0..widths.len()).rev() {
            if bx < w - 20. && bx - widths[i] < 12. {
                (bx, row) = (w - 20., row + 1.);
            }
            bx -= widths[i];
            places[i] = (bx, row);
            bx -= 8.;
        }
        let more = title.len().saturating_sub(1) as f32 * 22.;
        let h = 138. + more + detail.len().saturating_sub(1) as f32 * 20. + row * 38.;
        let (x, y) = ((aw - w) / 2., ((ah - h) / 2.).max(2.));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w, h, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w, h, color: t.bar });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        for (i, s) in title.iter().enumerate() {
            self.raw_label(o, s, x + 24., y + 32. + i as f32 * 22., 17., t.text, false);
        }
        for (i, s) in detail.iter().enumerate() {
            self.raw_label(o, s, x + 24., y + 60. + more + i as f32 * 20., SIZE, t.muted, false);
        }
        for (i, (s, a)) in p.buttons.iter().enumerate().rev() {
            let bx = x + places[i].0;
            let c = [bx, y + h - 46. - places[i].1 * 38., widths[i], 30.];
            let over = inside(c, self.mouse.0, self.mouse.1);
            let color = if i == 0 { t.accent } else if over { t.over } else { t.field };
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color });
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if over { t.text } else { t.line }));
            self.label(o, s, bx + widths[i] / 2., c[1] + 15., SIZE, if i == 0 { 0xFFFFFF } else { t.text }, true);
            if at == Some(i) {
                o.extend(render::frame(c[0] - 3., c[1] - 3., c[2] + 6., c[3] + 6., 2., t.accent));
            }
            self.areas.push((c, *a));
        }
        self.prompt = Some(p);
    }

    // ---------- Text fields ----------

    /// Draws an editable text with its selection and cursor. Returns how far it scrolled.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_field(&mut self, o: &mut Vec<Command>, c: &TextField, bbox: Rect, face: &Arc<Face>, size: f32, color: u32, t: &Theme) -> DrawnField {
        let [x, y, w, h] = bbox;
        let step = face.height() * size;
        let lines: Vec<&str> = c.text.split('\n').collect();
        let single = lines.len() == 1;
        let shapes: Vec<_> = lines.iter().map(|l| self.fonts.shape_line(face, l, None)).collect();
        // Line and position of the cursor.
        let position = |i: usize| {
            let l = c.text[..i].matches('\n').count();
            let begin = c.text[..i].rfind('\n').map_or(0, |k| k + 1);
            (l, shapes[l].x_of(i - begin) * size + from_right(&shapes[l], w, size))
        };
        let (lc, xc) = position(c.cur);
        let dx = (xc - w + 4.).max(0.);
        let y0 = if single { y + (h - step) / 2. } else { y + 1. - ((lc + 1) as f32 * step - h + 2.).max(0.) };
        o.push(Command::Clip { x: x - 1., y, w: w + 2., h });
        let (a, b) = c.range();
        if a != b {
            let mut begin = 0;
            for (l, (f, s)) in shapes.iter().zip(&lines).enumerate() {
                let end = begin + s.len();
                if a <= end && b >= begin {
                    let left = x + from_right(f, w, size) - dx;
                    let mut mark = |p: f32, q: f32| o.push(Command::Overlay { x: left + p, y: y0 + l as f32 * step, w: q - p, h: step, color: t.accent, alpha: 0.3 });
                    for (p, q) in f.spans(a.max(begin) - begin, b.min(end) - begin) {
                        mark(p * size, q * size);
                    }
                    // The line break, where the line ends.
                    if b > end {
                        let (p, q) = if f.rtl { (-size * 0.3, 0.) } else { (f.width * size, (f.width + 0.3) * size) };
                        mark(p, q);
                    }
                }
                begin = end + 1;
            }
        }
        for (l, f) in shapes.iter().enumerate() {
            let base = y0 + l as f32 * step + (face.ascent + face.line_gap) * size;
            if base > y - step && base < y + h + step {
                let left = x - dx + from_right(f, w, size);
                let begin = lines[..l].iter().map(|s| s.len() + 1).sum::<usize>();
                for (shape, color) in super::formula_refs::pieces(&self.tints, f, begin, ((x - 1. - left) / size, (x + w + 1. - left) / size), color) {
                    o.push(Command::Text { x: left, y: base, size, color, shape, rotation: 0. });
                }
            }
        }
        if !self.ring_shown {
            o.push(Command::Rect { x: x + xc - dx, y: y0 + lc as f32 * step, w: 1.3, h: step, color });
        }
        o.push(Command::EndClip);
        self.compose.field = Some([(x + xc - dx).clamp(x, x + w), y0 + lc as f32 * step, 1.3, step]);
        super::access::field(bbox, &c.text);
        DrawnField { bbox, dx, y0, step, size, face: face.clone(), wrap: vec![], rich: None }
    }
    /// Position in the text under the mouse.
    pub(super) fn byte_at(&mut self, c: &TextField, e: &DrawnField, x: f32, y: f32) -> usize {
        if !e.wrap.is_empty() {
            return super::impress::wrap::byte_at(&mut self.fonts, &c.text, e, x, y);
        }
        let l = ((y - e.y0) / e.step).floor().max(0.) as usize;
        let mut begin = 0;
        let n = c.text.matches('\n').count();
        for (k, s) in c.text.split('\n').enumerate() {
            if k == l.min(n) {
                let f = self.fonts.shape_line(&e.face, s, None);
                return begin + f.byte_at((x - e.bbox[0] + e.dx - from_right(&f, e.bbox[2], e.size)) / e.size).min(s.len());
            }
            begin += s.len() + 1;
        }
        c.text.len()
    }
}
/// How far from the left edge of a field `w` wide a line starts: text that begins right to left
/// leans on the right one, as long as it fits.
pub(super) fn from_right(s: &render::Shape, w: f32, size: f32) -> f32 {
    if s.rtl { (w - 2. - s.width * size).max(0.) } else { 0. }
}
/// How a field was drawn, to know where a click lands.
#[derive(Clone)]
pub(super) struct DrawnField {
    pub bbox: Rect,
    pub dx: f32,
    pub y0: f32,
    pub step: f32,
    pub size: f32,
    pub face: Arc<Face>,
    /// Where its rows start when wrapped; empty, one row per line.
    pub wrap: Vec<usize>,
    /// The same rows when their letters do not all look the same.
    pub rich: Option<Arc<super::impress::rich::Rich>>,
}

/// Format of the selection, for the bar.
#[derive(Clone, Debug, Default)]
pub(crate) struct Appearance {
    pub font: String,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Superscript (1) or subscript (-1).
    pub position: i8,
    pub color: Option<u32>,
    pub fill: Option<u32>,
    /// 0 left, 1 centre, 2 right, 3 justified.
    pub align: u8,
    /// 0 top, 1 middle, 2 bottom, in a cell or in a shape of a sheet.
    pub v_align: Option<u8>,
    pub wrap_text: bool,
    pub merged_at: bool,
    pub format: String,
    /// Paragraph style, only in Word.
    pub paragraph: Option<String>,
    pub list: u8,
    pub can: (bool, bool),
    /// Direction of the paragraph, where right-to-left text is about (it shows its buttons).
    pub rtl: Option<bool>,
}

/// The colour between two.
pub(super) fn half(a: u32, b: u32) -> u32 {
    ((a >> 1) & 0x7F7F7F) + ((b >> 1) & 0x7F7F7F)
}
pub(super) fn help(a: Action) -> &'static str {
    match a {
        Action::WriterLayout(super::writer_layout::Am::RulerTab) => "Tipo de tabulación que pone la regla",
        Action::WriterLayout(super::writer_layout::Am::Direction(false)) => "De izquierda a derecha",
        Action::WriterLayout(super::writer_layout::Am::Direction(true)) => "De derecha a izquierda",
        Action::Undo => "Deshacer",
        Action::PastedMenu => "Opciones de pegado",
        Action::PasteAs(l) | Action::PastedAs(l) => super::paste_look::name(l),
        Action::Redo => "Rehacer",
        Action::Bold => "Negrita",
        Action::Italic => "Cursiva",
        Action::Underline => "Subrayado",
        Action::MenuColor(false) | Action::LastColor(false) => "Color de la letra",
        Action::MenuColor(true) | Action::LastColor(true) => "Color de fondo",
        Action::BordersMenu => "Bordes",
        Action::ChartMenu => "Insertar gráfico",
        Action::HAlign(0) => "Alinear a la izquierda",
        Action::HAlign(1) => "Centrar",
        Action::HAlign(2) => "Alinear a la derecha",
        Action::HAlign(_) => "Justificar",
        Action::WrapText => "Ajustar el texto a la celda",
        Action::Merge => "Combinar o separar celdas",
        Action::HiddenButtons => "Más menús",
        Action::TabList => "Todos los documentos abiertos",
        Action::Image => "Insertar imagen",
        Action::FormatMenu => "Formato de número",
        Action::Format(3) if ::ooxml::regional::current().currency != "€" => "Moneda",
        Action::Format(3) => "Euros",
        Action::Format(5) => "Porcentaje",
        Action::Format(1) => "Estilo millares",
        Action::Decimals(1) => "Más decimales",
        Action::Decimals(_) => "Menos decimales",
        Action::Sum => "Sumar (Alt+=)",
        Action::Sort(false) => "Ordenar de menor a mayor",
        Action::Sort(true) => "Ordenar de mayor a menor",
        Action::Size(1) => "Letra más grande",
        Action::Size(_) | Action::MenuSize => "Tamaño de la letra",
        Action::FontsMenu => "Tipo de letra",
        Action::StylesMenu => "Estilo del párrafo",
        Action::ListText(false) => "Lista con viñetas",
        Action::ListText(true) => "Lista numerada",
        Action::Lists(_) => "Elegir la lista",
        Action::Indent(-1) => "Menos sangría",
        Action::Indent(_) => "Más sangría",
        Action::LineSpacingMenu => "Espacio entre líneas",
        Action::InsertMenu => "Insertar tabla, imagen o salto",
        Action::Letters(letters::Op::Menu) => "Más formato de las letras",
        Action::Letters(letters::Op::Brush) => "Copiar formato (doble clic: varias veces)",
        _ => "",
    }
}

/// What a button that does not fit is called: some only have a name in the bar.
fn hidden_label(a: Action, k: super::menus::Kind) -> &'static str {
    let s = super::impress::hidden_name(a).unwrap_or(help(a));
    if s.is_empty() { super::my_bars::title_of(k, a) } else { s }
}

#[cfg(test)]
mod column_tests {
    use super::*;
    /// The columns of a menu begin at the same height, also one that opens with a line.
    #[test]
    fn columns_begin_alike() {
        let entry = || op("Uno", "", Action::Save);
        let m = MenuBox { c: [0., 0., 200., 100.], v: vec![entry(), entry(), rule(), entry()], ws: vec![100., 100.], by: 2, ..Default::default() };
        assert_eq!(m.row(3)[1], m.row(0)[1]);
        assert!(m.row(1)[1] > m.row(0)[1]);
    }
}
