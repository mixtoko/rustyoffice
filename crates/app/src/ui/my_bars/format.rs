//! The format bar in the order that is wanted, and with other orders among its buttons. Which of
//! its own buttons are out is in the same file; it was in the settings before.
use super::*;
use crate::ui::shared::buttons::Bar;

/// A piece of the bar as it is written: one of its buttons, by the name of its order, another
/// order (with a `+`) or a separator.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Piece {
    Line,
    Added(usize),
    Button(String),
}
/// What goes in each place: something of the bar that is being painted, an order of the catalog
/// or a separator.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Slot {
    Item(usize),
    Own(usize),
    Line,
}
impl Slot {
    /// What it takes, if it is not of the bar itself.
    pub fn width(self) -> f32 {
        if self == Slot::Line { LINE } else { WIDE }
    }
}
const WIDE: f32 = 29.;
const LINE: f32 = 7.;
const ADDED: char = '+';

pub(super) fn added(key: &str) -> String {
    format!("{ADDED}{key}")
}
pub(super) fn pieces(k: Kind, v: &[String]) -> Vec<Piece> {
    let mut o: Vec<Piece> = vec![];
    for x in v {
        let p = match (x.as_str(), x.strip_prefix(ADDED)) {
            (file::LINE, _) => Piece::Line,
            (_, Some(key)) => match by_key(k, key) {
                Some(i) => Piece::Added(i),
                None => continue,
            },
            _ => Piece::Button(x.clone()),
        };
        if p == Piece::Line || !o.contains(&p) {
            o.push(p);
        }
    }
    o
}
/// The pieces with the buttons that there are. A button that the list does not have, such as one
/// of a later version, goes after the one that it follows in the bar.
pub(super) fn arrange(list: &[Piece], here: &[Option<String>]) -> Vec<Slot> {
    let mut placed = vec![false; here.len()];
    let mut v = vec![];
    for p in list {
        match p {
            Piece::Line => v.push(Slot::Line),
            Piece::Added(i) => v.push(Slot::Own(*i)),
            Piece::Button(s) => {
                if let Some(i) = here.iter().position(|h| h.as_ref() == Some(s)).filter(|i| !placed[*i]) {
                    placed[i] = true;
                    v.push(Slot::Item(i));
                }
            }
        }
    }
    for i in 0..here.len() {
        if here[i].is_none() || placed[i] {
            continue;
        }
        let before = (0..i).rev().find(|j| placed[*j]).and_then(|j| v.iter().position(|s| *s == Slot::Item(j)));
        v.insert(before.map_or(0, |p| p + 1), Slot::Item(i));
        placed[i] = true;
    }
    v
}
/// The kind of the program that each bar is of.
fn kind(b: Bar) -> Kind {
    KINDS[b as usize % KINDS.len()]
}
/// All the buttons of a bar, also those that are only there while something is chosen; `None` is a
/// separator.
pub(super) fn factory(k: Kind) -> &'static [Option<Action>] {
    static MADE: [OnceLock<Vec<Option<Action>>>; 4] = [const { OnceLock::new() }; 4];
    MADE.get(k as usize).map_or(&[], |m| m.get_or_init(|| match k {
        Kind::Impress => impress::bar_buttons(false),
        Kind::Draw => impress::bar_buttons(true),
        _ => text_or_sheet(k == Kind::Calc),
    }))
}
fn text_or_sheet(sheet: bool) -> Vec<Option<Action>> {
    use crate::ui::letters::Op as Lt;
    let direction = |left| Action::WriterLayout(writer_layout::Am::Direction(left));
    let mut v = vec![Some(Action::Undo), Some(Action::Redo), Some(Action::Letters(Lt::Brush)), None];
    v.extend([Action::StylesMenu, Action::FontsMenu, Action::Size(-1), Action::MenuSize, Action::Size(1)].map(Some));
    v.push(None);
    v.extend([Action::Bold, Action::Italic, Action::Underline, Action::MenuColor(false), Action::MenuColor(true), Action::Letters(Lt::Menu)].map(Some));
    if sheet {
        v.push(Some(Action::BordersMenu));
    }
    v.push(None);
    v.extend([0, 1, 2, 3].map(|i| Some(Action::HAlign(i))));
    if !sheet {
        v.extend([Some(direction(false)), Some(direction(true)), None]);
    }
    let menu = if sheet { impress::objects::obj(impress::OpO::ListMenu) } else { Action::Lists(lists::Op::Menu) };
    let lists = [Action::ListText(false), Action::ListText(true), menu, Action::Indent(-1), Action::Indent(1), Action::LineSpacingMenu].map(Some);
    if sheet {
        v.extend([Some(Action::WrapText), Some(Action::Merge), None]);
        v.extend([Action::FormatMenu, Action::Format(3), Action::Format(5), Action::Decimals(-1), Action::Decimals(1)].map(Some));
        v.push(None);
        v.extend([Action::Sum, Action::Sort(false), Action::Sort(true), Action::ChartMenu].map(Some));
        // Those of the text of a shape.
        v.push(None);
    }
    v.extend(lists);
    v
}
pub(super) fn name(a: Action) -> String {
    format!("{a:?}")
}
/// What a button is called, in the language of the interface.
pub(super) fn label(a: Action) -> &'static str {
    crate::lang::tr(crate::ui::shared::buttons::label(a))
}
/// Those that are out of a bar: now they are kept with the bars.
pub(super) fn out_of(b: &file::Bars, k: Kind) -> Vec<String> {
    match &b.bar_without {
        Some(v) => v.clone(),
        None => crate::settings::current().value(old_key(k)).unwrap_or("").split(';').filter(|s| !s.is_empty()).map(String::from).collect(),
    }
}
/// Where they were in the settings.
pub(super) fn old_key(k: Kind) -> &'static str {
    match k {
        Kind::Calc => "botones_fuera_hojas",
        Kind::Impress => "botones_fuera_presentaciones",
        Kind::Draw => "botones_fuera_dibujo",
        _ => "botones_fuera_texto",
    }
}
/// The whole bar as it would be written: what it has now, without what is out.
pub(super) fn whole(k: Kind, b: &file::Bars) -> Vec<String> {
    let all = factory(k);
    let out = out_of(b, k);
    let names: Vec<Option<String>> = all.iter().map(|a| a.map(name)).collect();
    let is_out = |i: usize| names[i].as_ref().is_some_and(|n| out.contains(n));
    let Some(list) = &b.bar else {
        return names.iter().enumerate().filter(|(i, _)| !is_out(*i)).map(|(_, n)| n.clone().unwrap_or(file::LINE.into())).collect();
    };
    arrange(&pieces(k, list), &names).into_iter().filter_map(|s| match s {
        Slot::Line => Some(file::LINE.into()),
        Slot::Own(i) => Some(added(&catalog(k)[i].key)),
        Slot::Item(i) => names[i].clone().filter(|_| !is_out(i)),
    }).collect()
}

/// Those of a list that this version does not have: they go on in it.
pub(super) fn unknown<'a>(k: Kind, v: &'a [String]) -> impl Iterator<Item = &'a String> {
    v.iter().filter(move |x| *x != file::LINE && match x.strip_prefix(ADDED) {
        Some(key) => by_key(k, key).is_none(),
        None => !factory(k).iter().flatten().any(|a| name(*a) == **x),
    })
}

/// Which are out of the bar, for its menu.
pub(in crate::ui) fn out(b: Bar) -> Vec<String> {
    let k = kind(b);
    match mine() {
        Some(m) => out_of(&m.all.of[k as usize], k),
        None => out_of(&file::Bars::default(), k),
    }
}

impl App {
    /// How a bar is, with the orders put in it: `what` is what the program would paint. Whether it
    /// was changed is told too.
    pub(in crate::ui) fn bar_slots(&mut self, b: Bar, what: &[Option<(Action, bool)>]) -> (Vec<Slot>, bool) {
        let k = kind(b);
        let as_is = || what.iter().enumerate().map(|(i, w)| if w.is_some() { Slot::Item(i) } else { Slot::Line }).collect();
        let Some(m) = mine() else { return (as_is(), false) };
        let Some(list) = m.bar(k) else { return (as_is(), false) };
        let names: Vec<Option<String>> = what.iter().map(|w| w.map(|w| name(w.0))).collect();
        (arrange(list, &names), true)
    }
    pub(in crate::ui) fn slot_order(b: Bar, i: usize) -> Action {
        catalog(kind(b))[i].order
    }
    /// Paints what is not of the bar itself; what is, is told to who asks. `x` goes on.
    pub(in crate::ui) fn paint_slot(&mut self, o: &mut Vec<Command>, x: &mut f32, s: Slot, t: &Theme) -> Option<usize> {
        let y = TAB_HEIGHT + BAR_HEIGHT;
        match s {
            Slot::Item(i) => return Some(i),
            Slot::Line => {
                o.push(Command::Rect { x: *x + 3., y: y + 8., w: 1. / self.e, h: bar::FORMAT_BAR_HEIGHT - 16., color: t.line });
                *x += LINE;
            }
            Slot::Own(i) => {
                let b = self.shared.buttons.bar();
                let Some(q) = catalog(kind(b)).get(i) else { return None };
                let mut now = self.appearance();
                let known = self.my_bars.states.iter().find(|s| s.0 == q.order).map(|s| s.1);
                let can = self.order_state(q.order, q.row, known, &mut now);
                let c = [*x, y + 4., WIDE - 1., bar::FORMAT_BAR_HEIGHT - 8.];
                let a = self.plain_button(o, c, q.order, q.icon, q.title(), can, now.as_ref(), t);
                self.my_bars.added.push((c, a, q.title()));
                *x += WIDE;
            }
        }
        None
    }
    /// Takes one of the orders that were put in the bar out of it.
    pub(in crate::ui) fn take_from_bar(&mut self, b: Bar, a: Action) {
        let k = kind(b);
        let Some(i) = by_order(k, a) else { return };
        let mut all = self.bars_now();
        if let Some(v) = &mut all.of[k as usize].bar {
            v.retain(|x| x.strip_prefix(ADDED).and_then(|key| by_key(k, key)) != Some(i));
        }
        self.set_bars(all);
    }
    /// Which buttons of the bar are out from now on.
    pub(in crate::ui) fn set_out(&mut self, b: Bar, v: Vec<String>) {
        let mut all = self.bars_now();
        all.of[kind(b) as usize].bar_without = Some(v);
        self.set_bars(all);
    }
}
