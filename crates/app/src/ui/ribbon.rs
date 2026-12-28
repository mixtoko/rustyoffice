//! The ribbon: instead of the menus and the format bar, tabs with groups of buttons, laid out as
//! people who come from other suites expect. It is chosen in the preferences or in the View menu.
//!
//! What there is and where is in `menus::table::ribbon`; the names, the keys and the state of
//! each order, in the table of the menus. Here it is laid out and painted: when it does not fit,
//! the groups get smaller by steps, those that matter least first, until each is one button.
use super::bar::{op, rule, Appearance, Choice};
use super::menus::{self, table::ribbon as places, Go, Kind, Row, Source};
use super::*;
use ooxml::light_sort::LightSort;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

pub(super) mod icons;
mod chart_looks;
pub(super) use chart_looks::Dress;
mod kept;
pub(super) mod mini_bar;
pub(super) mod table_looks;
pub(super) mod quick_looks;
mod tips;
pub(super) mod parts;
pub mod offer;
#[cfg(test)]
mod tests;
use icons::{Icon, Paint};

/// Orders of the ribbon itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// The ribbon, or the menus with `false`.
    Use(bool),
    Tab(u8),
    /// The «»» with the tabs that do not fit.
    TabsMenu,
    /// What drops down from a button: tab, group, item and place in the item. The group [`REST`]
    /// is that of the orders without a place, and its item the menu they come from.
    ListMenu(u8, u8, u8, u8),
    /// A group that is only a button shows what it has.
    Group(u8),
    /// Hides the groups, or shows them again.
    Fold,
    Close,
    /// What else can be done with the chosen object: the menu of the right button.
    ObjectMenu,
    /// Leaves the shortcuts of LibreOffice in Spanish.
    OtherKeys,
    /// A paragraph style of a text not got ready to be changed yet.
    Style(u8),
    /// What the menus have together and is here apart.
    Part(parts::Part),
    /// Of the chosen chart, without its dialog.
    Chart(dialog::OfChart),
}
#[derive(Clone, Copy)]
pub(super) struct Tab {
    pub name: &'static str,
    pub when: When,
    pub groups: &'static [Group],
}
/// What must be chosen for a tab to be there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum When {
    Always,
    /// The cursor in a table.
    Table,
    /// Writing in the header or the footer of a page.
    Edge,
    /// The master of the slides in view.
    Master,
    /// In a table of a sheet, or in a pivot table.
    SheetTable,
    Pivot,
    Picture,
    Shape,
    Chart,
    Slicer,
    Diagram,
}
#[derive(Clone, Copy)]
pub(super) struct Group {
    pub name: &'static str,
    /// Of its button, when it is only one.
    pub icon: Icon,
    /// The most important keep their size longer.
    pub keep: u8,
    /// The dialog with everything, in the corner.
    pub corner: Option<Action>,
    pub items: &'static [Item],
}
/// The names left empty are those of the menus.
#[derive(Clone, Copy)]
pub(super) enum Item {
    Big(Icon, &'static str, Action),
    BigList(Icon, &'static str, &'static [Entry]),
    /// A button and, under it, its list.
    Both(Icon, &'static str, Action, &'static [Entry]),
    Small(Icon, &'static str, Action),
    SmallList(Icon, &'static str, &'static [Entry]),
    SmallBoth(Icon, &'static str, Action, &'static [Entry]),
    /// Two rows of small buttons without text.
    Two(&'static [Mini], &'static [Mini]),
    /// The paragraph styles.
    Styles,
    /// What a menu has, in view, or the designs: the menu, and how many when there is room.
    Gallery(Action, u8),
    /// The styles of a table, and the dialog with all of them.
    Tables(Action),
    /// The looks of the shapes or, with `true`, those of the pictures.
    Quick(bool),
}
#[derive(Clone, Copy)]
pub(super) enum Mini {
    Icon(Icon, Action),
    /// One that the menus do not have.
    Named(Icon, &'static str, Action),
    /// A sign or a letter: bold, percentage…
    Letter(Action),
    /// A box that shows what there is, with its list.
    Combo(f32, Action),
    /// The same for a measure, with its icon.
    Measure(Icon, parts::Side),
    /// The same for something that says what it is: how wide, its name and what it changes.
    Value(f32, &'static str, Action),
    List(Icon, &'static str, &'static [Entry]),
    /// Does something, and its arrow has more of the same.
    Both(Icon, Action, &'static [Entry]),
    /// Left out when there is little room; without an icon, its sign.
    Spare(Icon, Action),
    Gap,
}
/// What a list has.
#[derive(Clone, Copy)]
pub(super) enum Entry {
    Order(Action),
    /// One that the menus do not have.
    Named(&'static str, Action),
    Bar,
    /// The rows of a submenu of the table, by its path: `Formato/Texto`.
    Inside(&'static str),
    /// That submenu, as one entry.
    Under(&'static str),
    /// What a menu shows besides its own rows.
    Rest(&'static str),
    /// A whole menu.
    All(&'static str),
}

/// The group of what has no place.
const REST: u8 = u8::MAX;
/// The button of the groups that do not fit even as buttons.
const OVER: u8 = u8::MAX - 1;
pub(super) const HEIGHT: f32 = 97.;
/// Lower than this, the groups would leave no room for the document.
const LOW: f32 = 400.;
const PAD: f32 = 5.;
const LABEL: f32 = 13.;
const SMALL: f32 = 12.;
/// Three small buttons, one over another, take as much as a big one.
const ROW: f32 = 24.;
const TOP: f32 = 4.;
const BIG: f32 = 3. * ROW;

const fn ribbon(o: Op) -> Action {
    Action::Ribbon(o)
}

// ---------- Which interface there is ----------

const KEY: &str = "interfaz";
const FOLDED: &str = "cinta_plegada";
/// 0 not read yet; then a bit for each: read, ribbon, folded. The same for all the windows.
static HOW: AtomicU8 = AtomicU8::new(0);
#[cfg(test)]
thread_local! {
    /// Tests run in parallel threads: each has its own.
    static IN_TEST: std::cell::Cell<u8> = const { std::cell::Cell::new(1) };
}
/// The ribbon or the menus, in this test.
#[cfg(test)]
pub(super) fn in_test(ribbon: bool) {
    IN_TEST.set(if ribbon { 3 } else { 1 });
}
fn known(ribbon: bool, folded: bool) -> u8 {
    1 | ribbon as u8 * 2 | folded as u8 * 4
}
fn written(a: &crate::settings::Settings) -> u8 {
    known(a.value(KEY) == Some("cinta"), a.value(FOLDED) == Some("si"))
}
fn how() -> u8 {
    #[cfg(test)]
    return IN_TEST.get();
    #[cfg(not(test))]
    match HOW.load(Relaxed) {
        0 => {
            let v = written(&crate::settings::current());
            HOW.store(v, Relaxed);
            v
        }
        v => v,
    }
}
fn set_how(bit: u8, on: bool) {
    let v = how() & !bit | if on { bit } else { 0 };
    #[cfg(test)]
    IN_TEST.set(v);
    HOW.store(v, Relaxed);
}
/// Whether the ribbon was chosen.
pub(super) fn on() -> bool {
    how() & 2 != 0
}
/// Writes the choice in the settings.
pub(super) fn write(a: &mut crate::settings::Settings, ribbon: bool) {
    if ribbon {
        a.set(KEY, "cinta");
    } else {
        a.remove(KEY);
    }
}

// ---------- Laid out ----------

/// How a button looks.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Look {
    /// A look for a shape or a picture (`quick_looks`).
    Quick(u16),
    Big,
    /// The lower half of a big one, with its text.
    BigList,
    Small,
    Icon,
    Letter,
    Combo,
    /// Only the arrow of a list.
    Arrow,
    Corner,
    /// A group that is only a button.
    Folded,
    /// A paragraph style, by its place in the list.
    Style(u16),
    /// An entry of a gallery, by its place in the menu.
    Pick(u16),
    /// One of the designs of a presentation.
    Design(u16),
    /// A style of the chosen chart, and some colours for it.
    ChartStyle(u16),
    ChartColors(u16),
    /// One of the styles of a table.
    Table(u16),
}
#[derive(Clone)]
struct Button {
    c: Rect,
    look: Look,
    icon: Icon,
    /// One or two lines, and where each begins.
    text: [Option<(String, f32)>; 2],
    /// It drops something down: where its arrow goes.
    arrow: Option<(f32, f32)>,
    a: Action,
    /// What it is called whole, already in the language of the interface.
    name: &'static str,
    /// Its row in the menus, to know whether it can be done.
    row: Option<menus::Found>,
}
struct Laid {
    key: (Kind, u8, u32, crate::lang::Lang),
    buttons: Vec<Button>,
    /// Name, where it starts and how wide it is.
    groups: Vec<(&'static str, f32, f32)>,
    /// The groups behind the last button.
    hidden: Vec<u8>,
}
/// What is over the document until something is chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Fly {
    /// The groups of the tab, while they are folded.
    Tab,
    Group(u8),
}
/// Whether it is on, if that means something, and whether it can be done.
pub(super) type Can = (Option<bool>, bool);
#[derive(Default)]
pub(super) struct State {
    /// The tab of each app, by its kind.
    tab: [u8; 4],
    /// The one by a text chosen with the mouse.
    mini: mini_bar::Mini,
    /// What a menu has is being looked at, to know which buttons can be pressed: nothing is touched.
    pub(in crate::ui) looking: bool,
    /// The window is too low for the groups.
    low: bool,
    fly: Option<Fly>,
    /// Something was done from what flies over: it closes.
    acted: bool,
    laid: Option<Laid>,
    /// Group in view, laid out whole, while it flies.
    group: Option<(Laid, f32)>,
    /// Which of the commands of this frame are the groups, and how they were left in the last.
    drawn: Option<(usize, usize)>,
    kept: Option<kept::Kept>,
    /// The state of the buttons that ask a menu for it, and what it was asked for.
    states: Vec<(Action, Can)>,
    asked: Option<Asked>,
    /// The letters of the paragraph styles in view: of which document, and which they are.
    looks: Option<(u64, Vec<String>, Vec<Option<Letters>>)>,
    /// What each gallery has now.
    galleries: Vec<(Action, Vec<Choice>)>,
    /// What the chosen chart wears, while its styles are in view.
    dress: Option<chart_looks::Dress>,
    /// Which tabs of those that come and go are there.
    now: Vec<When>,
    /// The styles of the table of the cursor, and a count that grows when they may look different.
    tables: table_looks::Shelf,
    tables_at: u32,
    quick: quick_looks::Colors,
    /// The version of the document in the last frame.
    version: Option<u64>,
    /// The tab that came by itself with what was inserted, and the one there was before.
    came: Option<(Kind, When, u8)>,
    /// The states have to be asked for again.
    ask: bool,
    /// Something other than writing happened since.
    stale: bool,
    /// Alt is down and nothing else was done with it.
    alt: bool,
    /// The letters of the keyboard are in view.
    letters: Option<tips::Letters>,
    /// The orders of the menus that no tab places: menu and row.
    rest: Option<(Kind, Vec<(u8, u8)>)>,
}
/// How a paragraph style looks.
#[derive(Clone)]
struct Letters {
    font: std::sync::Arc<str>,
    size: f32,
    bold: bool,
    italic: bool,
    color: Option<u32>,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Asked(Kind, u64, [u32; 6]);

fn folded_text(s: &str) -> &str {
    s.trim_end_matches(['…', ' '])
}
/// A text in two lines as even as they can be.
fn two_lines(s: &str) -> (String, Option<String>) {
    let n = s.chars().count();
    if n < 9 {
        return (s.into(), None);
    }
    let half = s.len() as i64 / 2;
    match s.match_indices(' ').map(|m| m.0).min_by_key(|i| (*i as i64 - half).abs()) {
        Some(i) => (s[..i].into(), Some(s[i + 1..].into())),
        None => (s.into(), None),
    }
}
/// It opens something under it.
fn drops(a: Action) -> bool {
    menus::opens_menu(a) || matches!(a, Action::MenuColor(_) | Action::TableMenu | Action::Ribbon(Op::ListMenu(..) | Op::Chart(dialog::OfChart::Kinds | dialog::OfChart::Elements | dialog::OfChart::Styles | dialog::OfChart::Palettes | dialog::OfChart::Parts))) || matches!(a, Action::Ribbon(Op::Part(p)) if parts::drops(p))
}

/// Whether the gallery of styles is seen as soon as a document is opened.
pub(super) fn shows_looks() -> bool {
    on() && how() & 4 == 0
}
impl App {
    /// Whether the ribbon is in the place of the bars.
    pub(super) fn has_ribbon(&self) -> bool {
        on() && !matches!(self.menus_kind(), Kind::Viewer | Kind::Empty)
    }
    /// How much the format bar takes, or the groups of the ribbon.
    pub(super) fn format_height(&self) -> f32 {
        if self.has_ribbon() {
            return if self.is_folded() { 0. } else { HEIGHT };
        }
        let any = matches!(self.view(), Some(View::Sheet(_) | View::Slides(_))) || matches!(self.view(), Some(View::Word(v)) if v.slides.is_none());
        if any { bar::FORMAT_BAR_HEIGHT } else { 0. }
    }
    fn is_folded(&self) -> bool {
        self.ribbon.low || how() & 4 != 0
    }
    pub(super) fn ribbon_begins(&mut self, ah: f32) {
        self.ribbon.low = ah < LOW;
        if self.ribbon.fly.is_some() && (!self.has_ribbon() || self.is_full() || self.ribbon.acted && self.menu.is_none() && !self.picker.open.is_some()) {
            self.ribbon.fly = None;
        }
        if self.ribbon.fly.is_none() {
            self.ribbon.group = None;
        }
        if self.has_ribbon() {
            let version = self.tabs.get(self.current).and_then(recover::version);
            let changed = std::mem::replace(&mut self.ribbon.version, version) != version;
            let asked = self.asked();
            if (self.ribbon.stale || self.ribbon.asked != Some(asked)) && self.may_ask() {
                self.ribbon.asked = Some(asked);
                let now = self.whens(asked.0);
                self.bring_tab(asked.0, &now, changed);
                self.ribbon.now = now;
                (self.ribbon.stale, self.ribbon.ask) = (false, true);
            }
        }
    }
    /// The tab in view: the first, if the one chosen came with something that is no longer chosen.
    fn ribbon_tab(&self) -> u8 {
        let k = self.menus_kind();
        let i = self.ribbon.tab.get(k as usize).copied().unwrap_or(0);
        if my_bars::tabs(k).get(i as usize).is_some_and(|t| self.is_there(t)) { i } else { 0 }
    }
    /// What was just inserted brings its tab, and so does going to a header. When it is no longer
    /// chosen, the tab there was comes back.
    fn bring_tab(&mut self, k: Kind, now: &[When], changed: bool) {
        let tabs = my_bars::tabs(k);
        let here = self.ribbon_tab();
        let place = |w: When| tabs.iter().position(|t| t.when == w).map(|i| i as u8);
        if let Some((_, w, back)) = self.ribbon.came.filter(|c| c.0 == k && !now.contains(&c.1)) {
            self.ribbon.came = None;
            if place(w) == Some(here) {
                self.ribbon.tab[k as usize] = back;
            }
        }
        let inserting = changed && tabs.get(here as usize).is_some_and(|t| t.name == "Insertar");
        let new = now.iter().find(|w| !self.ribbon.now.contains(w) && (inserting || matches!(w, When::Edge | When::Master))).copied();
        if let Some((w, i)) = new.and_then(|w| Some((w, place(w)?))) {
            self.ribbon.came = Some((k, w, here));
            self.ribbon.tab[k as usize] = i;
        }
    }
    fn is_there(&self, t: &Tab) -> bool {
        t.when == When::Always || self.ribbon.now.contains(&t.when)
    }
    /// What is chosen that has a tab.
    fn whens(&mut self, k: Kind) -> Vec<When> {
        let mut v = vec![];
        if !my_bars::tabs(k).iter().any(|t| t.when != When::Always) {
            return v;
        }
        match self.view() {
            Some(View::Word(w)) => {
                if w.editing_story() {
                    v.push(When::Edge);
                }
                if w.in_table() {
                    v.push(When::Table);
                }
                if !self.object_selected() {
                    return v;
                }
            }
            Some(View::Slides(w)) => {
                if w.in_master() {
                    v.push(When::Master);
                }
                let Some(&id) = w.sel.first().or(w.text.as_ref().map(|t| &t.shape)) else { return v };
                if w.shape(id).is_some_and(|s| !s.cells.is_empty()) {
                    v.push(When::Table);
                    return v;
                }
            }
            Some(View::Sheet(_)) => {
                if self.pivot_here().is_some() {
                    v.push(When::Pivot);
                }
                let here = self.active().zip(self.sheet_view());
                if here.is_some_and(|((i, _, (f, c)), v)| v.workbook.table_at(i, f, c).is_some()) {
                    v.push(When::SheetTable);
                }
                if self.chosen_slicer().is_some() {
                    v.push(When::Slicer);
                    return v;
                }
                let Some(w) = self.sheet_view() else { return v };
                let Some(i) = w.selected else { return v };
                if w.sheet().is_some_and(|h| h.only_chart(i).is_some()) {
                    v.push(When::Chart);
                    return v;
                }
            }
            _ => return v,
        }
        v.push(if self.chosen_chart() {
            When::Chart
        } else if self.diagram_choice().is_some() {
            When::Diagram
        } else if self.picture_chosen() || self.clip_chosen() {
            When::Picture
        } else {
            When::Shape
        });
        v
    }
    /// The ribbon or the menus, from the next frame and in every window.
    pub(super) fn change_interface(&mut self, ribbon: bool) {
        if on() != ribbon {
            set_how(2, ribbon);
            self.access.pane = None;
            self.ribbon = State::default();
        }
    }
    /// Its tables changed: nothing of what was laid out serves.
    pub(super) fn ribbon_changed(&mut self) {
        if self.has_ribbon() {
            self.access.pane = None;
        }
        self.ribbon = State { tab: self.ribbon.tab, now: std::mem::take(&mut self.ribbon.now), ..State::default() };
    }
    /// Something was done, which may change the state of any button.
    pub(super) fn ribbon_noted(&mut self, a: Action) {
        (self.ribbon.stale, self.my_bars.stale) = (true, true);
        self.ribbon.acted = !matches!(a, Action::Ribbon(o) if !matches!(o, Op::Part(_) | Op::Chart(_)));
        if matches!(a, Action::Undo | Action::Redo | Action::Dialog(_) | Action::WriterLayout(_)) {
            self.ribbon.looks = None;
            self.ribbon.tables_at = self.ribbon.tables_at.wrapping_add(1);
        }
    }
    pub(super) fn ribbon_op(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::Use(ribbon) => {
                self.change_interface(ribbon);
                let r = crate::settings::change(|a| write(a, ribbon));
                if let Err(e) = r {
                    self.notify(e);
                }
                if ribbon {
                    self.offer_keys();
                }
            }
            Op::OtherKeys => self.other_keys(),
            Op::Tab(i) => {
                let k = self.menus_kind();
                let same = self.ribbon_tab() == i;
                if let Some(t) = self.ribbon.tab.get_mut(k as usize) {
                    *t = i;
                }
                if self.is_folded() {
                    self.ribbon.fly = if same && self.ribbon.fly == Some(Fly::Tab) { None } else { Some(Fly::Tab) };
                }
            }
            Op::TabsMenu => {
                let c = self.areas.iter().find(|z| z.1 == ribbon(Op::TabsMenu)).map(|z| z.0)?;
                let seen = |a: &App, i: u8| a.areas.iter().any(|z| z.1 == ribbon(Op::Tab(i)));
                let v = my_bars::tabs(self.menus_kind()).iter().enumerate().filter(|(i, t)| self.is_there(t) && !seen(self, *i as u8)).map(|(i, t)| op(tab_name(t), "", ribbon(Op::Tab(i as u8)))).collect();
                self.open_menu(c[0], c[1] + c[3] + 1., v);
            }
            Op::ListMenu(t, g, i, s) => {
                let v = self.ribbon_list(t, g, i, s);
                let (x, y) = self.areas.iter().find(|z| z.1 == ribbon(o)).map_or(self.menu_pos, |z| (z.0[0], z.0[1] + z.0[3] + 1.));
                // A list with only another list in it: that one.
                if let [one] = &v[..] {
                    if let Some(a) = one.order.filter(|a| !one.off && drops(*a)) {
                        self.menu_pos = (x, y);
                        return self.make(a);
                    }
                }
                self.open_menu(x, y, v);
            }
            Op::Group(g) => self.ribbon.fly = if self.ribbon.fly == Some(Fly::Group(g)) { self.is_folded().then_some(Fly::Tab) } else { Some(Fly::Group(g)) },
            Op::Fold => {
                let fold = how() & 4 == 0;
                set_how(4, fold);
                self.ribbon.fly = None;
                self.access.pane = None;
                let r = crate::settings::change(|a| if fold { a.set(FOLDED, "si") } else { a.remove(FOLDED) });
                if let Err(e) = r {
                    self.notify(e);
                }
            }
            Op::Close => self.ribbon.fly = None,
            Op::ObjectMenu => self.whole_object_menu(),
            Op::Part(p) => return self.part_op(p),
            Op::Chart(o) => self.of_chart(o),
            Op::Style(i) => {
                // Now it is known which styles there are.
                let name = self.style_names_here().into_iter().nth(i as usize)?;
                if let Err(e) = self.load_word() {
                    self.notify(e);
                    return None;
                }
                let Some(View::Word(v)) = self.view() else { return None };
                let i = v.styles().iter().position(|s| *s == name)?;
                return self.make(Action::Style(i as u16));
            }
        }
        None
    }
    /// What a button opens is under it. A double click on a tab folds the ribbon.
    pub(super) fn ribbon_press(&mut self, a: Option<Action>, times: u32) -> bool {
        let (x, y) = self.mouse;
        let in_ribbon = self.has_ribbon() && (y < TAB_HEIGHT + BAR_HEIGHT + self.format_height() || self.ribbon.fly.is_some());
        if a.is_some() && self.menu.is_none() && (in_ribbon || self.is_mini_bar_at(x, y)) {
            if let Some(z) = self.areas.iter().rev().find(|z| Some(z.1) == a && inside(z.0, x, y)) {
                // Under the whole button, and not under its arrow.
                let whole = a.and_then(last_of).and_then(|a| self.areas.iter().find(|b| b.1 == a && b.0[1] == z.0[1] && (b.0[0] + b.0[2] - z.0[0]).abs() < 1.));
                self.menu_pos = (whole.unwrap_or(z).0[0], z.0[1] + z.0[3] + 1.);
            }
        }
        self.quick_pressed(a);
        if times != 2 || !matches!(a, Some(Action::Ribbon(Op::Tab(_)))) {
            return false;
        }
        self.ribbon_op(Op::Fold);
        true
    }
    /// The keys that are for the ribbon.
    pub(super) fn ribbon_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if !self.has_ribbon() || self.modal() {
            return None;
        }
        if k == Key::F1 && m.ctrl && !m.shift && !m.alt {
            self.ribbon_op(Op::Fold);
            return Some(None);
        }
        if let Some(r) = self.tips_key(k, m) {
            return Some(r);
        }
        // What the keyboard is in takes Esc first, and closes with it.
        (k == Key::Esc && self.ribbon.fly.take().is_some()).then(|| {
            self.access.pane = None;
            None
        })
    }

    // ---------- What the lists have ----------

    /// The menu entries of some rows of the table, wherever each comes from.
    fn ribbon_rows(&mut self, k: Kind, rows: &[Line]) -> Vec<Choice> {
        let mut v: Vec<Choice> = vec![];
        let mut pools: Vec<(&'static [Source], Vec<Choice>)> = vec![];
        for r in rows {
            let f = match r {
                Line::Row(f) => f,
                Line::Bar => {
                    if v.last().is_some_and(|c| c.order.is_some()) {
                        v.push(rule());
                    }
                    continue;
                }
                Line::Own(c) => {
                    v.push(c.clone());
                    continue;
                }
            };
            if let (Row::Sub(name, ..), Some(j)) = (f.row, f.place.1) {
                v.push(op(menus::named(name), "›", Action::Menus(Go::Sub(f.place.0, j))));
                continue;
            }
            let i = pools.iter().position(|p| p.0 == f.from).unwrap_or_else(|| {
                let pool = self.menus_pool(f.from);
                pools.push((f.from, pool));
                pools.len() - 1
            });
            v.extend(self.menus_rows_of(k, &[f.row], &pools[i].1, f.place.0));
        }
        while v.last().is_some_and(|c| c.order.is_none()) {
            v.pop();
        }
        // With check marks in some, all line up.
        v
    }
    fn ribbon_list(&mut self, t: u8, g: u8, i: u8, s: u8) -> Vec<Choice> {
        let k = self.menus_kind();
        if g == REST {
            let rows: Vec<Line> = self.ribbon_rest(k).iter().filter(|r| r.0 == i).map(|r| Line::Row(menus::row_at(k, r.0, r.1))).collect();
            return self.ribbon_rows(k, &rows);
        }
        let Some(item) = my_bars::tabs(k).get(t as usize).and_then(|t| t.groups.get(g as usize)).and_then(|g| g.items.get(i as usize)) else { return vec![] };
        let list = match item {
            Item::BigList(_, _, v) | Item::SmallList(_, _, v) | Item::Both(_, _, _, v) | Item::SmallBoth(_, _, _, v) => v,
            Item::Two(a, b) => match a.iter().chain(*b).nth(s as usize) {
                Some(Mini::List(_, _, v) | Mini::Both(_, _, v)) => v,
                _ => return vec![],
            },
            _ => return vec![],
        };
        let mut rows = vec![];
        for e in *list {
            match *e {
                Entry::Order(a) => rows.extend(menus::row_of(k, a).map(Line::Row)),
                Entry::Named(name, a) => rows.push(Line::Own(op(menus::named(name), "", a))),
                Entry::Bar => rows.push(Line::Bar),
                Entry::Inside(path) => rows.extend(menus::rows_in(k, path).into_iter().map(|r| r.map_or(Line::Bar, Line::Row))),
                Entry::Under(path) => rows.extend(menus::sub_of(k, path).map(Line::Row)),
                Entry::Rest(menu) => {
                    rows.push(Line::Bar);
                    rows.extend(menus::rows_of(k, menu).filter(|f| matches!(f.row, Row::Rest)).map(Line::Row));
                }
                Entry::All(menu) => rows.extend(menus::rows_of(k, menu).map(|f| if matches!(f.row, Row::Line) { Line::Bar } else { Line::Row(f) })),
            }
        }
        self.ribbon_rows(k, &rows)
    }
    /// What the ribbon shows of a menu because it has no other place.
    #[cfg(test)]
    pub(super) fn rest_of(&mut self, menu: &'static str) -> Vec<String> {
        let k = self.menus_kind();
        let rows: Vec<Line> = menus::rows_of(k, menu).filter(|f| matches!(f.row, Row::Rest)).map(Line::Row).collect();
        self.ribbon_rows(k, &rows).into_iter().map(|c| c.text.to_string()).collect()
    }
    /// The menu of the chosen object, as with the right button on its middle.
    fn whole_object_menu(&mut self) {
        let c = match self.view() {
            Some(View::Slides(v)) => v.sel.first().and_then(|id| v.shape(*id)).map(|s| s.bbox).map(|b| {
                v.to_screen(None, (b[0] + b[2] / 2., b[1] + b[3] / 2.))
            }),
            Some(View::Word(_)) => self.chosen_middle(),
            Some(View::Sheet(v)) => v.selected.and_then(|i| v.object_box(i)).map(|b| (b[0] + b[2] / 2., b[1] + b[3] / 2.)),
            _ => None,
        };
        let at = self.areas.iter().find(|z| z.1 == ribbon(Op::ObjectMenu)).map(|z| (z.0[0], z.0[1] + z.0[3] + 1.));
        let Some((x, y)) = c else { return };
        // What cannot be seen is not under the mouse.
        let [cx, cy, cw, ch] = self.content;
        let (x, y) = (x.clamp(cx + 1., (cx + cw - 2.).max(cx + 1.)), y.clamp(cy + 1., (cy + ch - 2.).max(cy + 1.)));
        if !self.object_menu(x, y) {
            self.content_menu(x, y);
        }
        if let (Some((x, y)), Some(menu)) = (at, self.menu.take()) {
            if let bar::List::Options(v) = menu.what {
                self.open_menu(x, y, v);
            }
        }
    }
    /// What the menus have, the first aside, and the tabs do not.
    fn ribbon_rest(&mut self, k: Kind) -> Vec<(u8, u8)> {
        match &self.ribbon.rest {
            Some((now, v)) if *now == k => v.clone(),
            _ => {
                let v = without_place(k);
                self.ribbon.rest = Some((k, v.clone()));
                v
            }
        }
    }

    // ---------- Laying out ----------

    /// A button for an order: its whole name and its row.
    fn ribbon_order(&self, k: Kind, name: &'static str, a: Action) -> (&'static str, Option<menus::Found>) {
        let row = menus::row_of(k, a);
        let own = row.and_then(|r| r.row.name()).filter(|s| !s.is_empty()).map(menus::named);
        let name = own.or((!name.is_empty()).then(|| menus::named(name))).unwrap_or_else(|| crate::lang::tr(access::tooltip(a)));
        (name, row)
    }
    /// The buttons of a group from (0, 0) and its width. `level` 0 is whole, 1 with only its first
    /// button big, 2 without texts where there is an icon and 3 a single button.
    fn lay_group(&mut self, k: Kind, t: u8, g: u8, level: u8) -> (Vec<Button>, f32) {
        let tabs = my_bars::tabs(k);
        let set = &tabs[t as usize].groups[g as usize];
        let title = menus::named(set.name);
        let mut v: Vec<Button> = vec![];
        if level == 3 {
            let w = self.big_button(&mut v, PAD, title, Button { look: Look::Folded, icon: set.icon, arrow: Some((0., 0.)), ..plain(ribbon(Op::Group(g)), title) });
            return (v, w + 2. * PAD);
        }
        let mut x = PAD;
        // The small ones pile up in columns of three.
        let mut pile: Vec<Button> = vec![];
        let mut big = 0;
        for (i, item) in set.items.iter().enumerate() {
            let list = |s: usize| ribbon(Op::ListMenu(t, g, i as u8, s as u8));
            // As it would be drawn small.
            let (icon, name, a, more) = match *item {
                Item::Big(ic, s, a) | Item::Small(ic, s, a) => (ic, s, a, None),
                Item::BigList(ic, s, _) | Item::SmallList(ic, s, _) => (ic, s, list(0), None),
                Item::Both(ic, s, a, _) | Item::SmallBoth(ic, s, a, _) => (ic, s, a, Some(list(0))),
                Item::Two(above, below) => {
                    x = self.lay_pile(&mut v, &mut pile, x, level);
                    let mut wide = x;
                    let mut s = 0;
                    for (row, y) in [(above, 6.), (below, 41.)] {
                        let mut mx = x;
                        for m in row {
                            mx = self.lay_mini(&mut v, k, m, list(s), mx, y, level);
                            s += 1;
                        }
                        wide = wide.max(mx);
                    }
                    x = wide + 1.;
                    continue;
                }
                Item::Styles => {
                    x = self.lay_pile(&mut v, &mut pile, x, level);
                    x = lay_styles(&mut v, x, [4, 3, 2][level as usize]);
                    continue;
                }
                Item::Tables(a) => {
                    x = self.lay_pile(&mut v, &mut pile, x, level);
                    x = lay_tables(&mut v, x, [table_looks::MOST as u16, 5, 3][level as usize], a, crate::lang::tr("Estilos de tabla"));
                    continue;
                }
                Item::Quick(pictures) => {
                    x = self.lay_pile(&mut v, &mut pile, x, level);
                    x = quick_looks::lay(&mut v, x, [quick_looks::MOST as u16, 5, 3][level as usize], pictures);
                    continue;
                }
                Item::Gallery(a, n) => {
                    x = self.lay_pile(&mut v, &mut pile, x, level);
                    if a == chart_looks::STYLES || a == chart_looks::PALETTES {
                        x = chart_looks::lay(&mut v, x, (n as u16).saturating_sub(level as u16 * 2).max(2), a);
                        continue;
                    }
                    let name = self.ribbon_order(k, "", a).0;
                    x = lay_gallery(&mut v, x, (n as u16).saturating_sub(level as u16 * 3).max(2), a, name);
                    continue;
                }
            };
            let (whole, row) = if matches!(a, Action::Ribbon(_)) { (menus::named(name), None) } else { self.ribbon_order(k, name, a) };
            let text = folded_text(if name.is_empty() { whole } else { menus::named(name) });
            let b = Button { icon, row, ..plain(a, whole) };
            if matches!(item, Item::Big(..) | Item::BigList(..) | Item::Both(..)) && (level == 0 || big == 0) {
                big += 1;
                x = self.lay_pile(&mut v, &mut pile, x, level);
                let arrow = (more.is_some() || drops(a)).then_some((0., 0.));
                let w = self.big_button(&mut v, x, text, Button { look: Look::Big, arrow, ..b });
                if let Some(more) = more {
                    // The upper half does it and the lower one asks.
                    let whole = v.last_mut().expect("just laid");
                    let low = Button { c: [x, TOP + 40., w, BIG - 40.], look: Look::BigList, icon: "", text: std::mem::take(&mut whole.text), arrow: whole.arrow.take(), ..plain(more, whole.name) };
                    whole.c[3] = 40.;
                    v.push(low);
                }
                x += w + 2.;
                continue;
            }
            pile.push(Button { look: Look::Small, text: [Some((text.into(), 0.)), None], arrow: (more.is_some() || drops(a)).then_some((0., 0.)), ..b });
            if let Some(more) = more {
                // Under the button, as its arrow, once it has its place.
                let b = pile.last_mut().expect("just added");
                b.text[1] = Some((String::new(), 0.));
                let name = b.name;
                pile.push(Button { look: Look::Arrow, arrow: Some((0., 0.)), ..plain(more, name) });
            }
            if pile.iter().filter(|b| b.look == Look::Small).count() == 3 {
                x = self.lay_pile(&mut v, &mut pile, x, level);
            }
        }
        x = self.lay_pile(&mut v, &mut pile, x, level);
        let least = self.raw_width(title, SMALL, false) + if set.corner.is_some() { 38. } else { 10. };
        let w = (x + PAD - 1.).max(least);
        if let Some(a) = set.corner {
            let (name, row) = self.ribbon_order(k, "", a);
            v.push(Button { c: [w - 19., HEIGHT - 19., 16., 16.], look: Look::Corner, icon: icons::CORNER, row, ..plain(a, name) });
        }
        (v, w)
    }
    /// Lays a big button at `x` and returns its width.
    fn big_button(&mut self, v: &mut Vec<Button>, x: f32, text: &str, mut b: Button) -> f32 {
        let (one, two) = two_lines(text);
        let arrow = if b.arrow.is_some() { 11. } else { 0. };
        let (w1, w2) = (self.raw_width(&one, LABEL, false), two.as_ref().map_or(0., |s| self.raw_width(s, LABEL, false)));
        let w = (w1.max(w2 + if two.is_some() { arrow } else { 0. }) + 10.).max(46.);
        let second = w2 + arrow;
        if b.arrow.is_some() {
            b.arrow = Some((x + (w + second) / 2. - 5., TOP + 62.));
        }
        b.c = [x, TOP, w, BIG];
        b.text = [Some((one, x + (w - w1) / 2.)), two.map(|s| (s, x + (w - second) / 2.))];
        v.push(b);
        w
    }
    /// The pile of small buttons, in a column from `x`; returns where the next goes.
    fn lay_pile(&mut self, v: &mut Vec<Button>, pile: &mut Vec<Button>, x: f32, level: u8) -> f32 {
        if pile.is_empty() {
            return x;
        }
        let bare = level == 2;
        let mut wide = 0f32;
        for b in pile.iter().filter(|b| b.look == Look::Small) {
            let s = b.text[0].as_ref().map_or("", |t| &t.0);
            wide = wide.max(26. + if bare { 0. } else { self.raw_width(s, LABEL, false) + 6. } + if b.arrow.is_some() { 12. } else { 0. });
        }
        // One or two are spread over the height.
        let n = pile.iter().filter(|b| b.look == Look::Small).count();
        let (step, first) = match n {
            1 => (ROW, ROW),
            2 => (ROW + 9., 7.),
            _ => (ROW, 0.),
        };
        let mut i = 0.;
        for mut b in pile.drain(..) {
            let y = TOP + first + i * step;
            if b.look == Look::Arrow {
                b.c = [x + wide - 14., y - step, 14., ROW];
                b.arrow = Some((x + wide - 7., y - step + ROW / 2.));
                v.push(b);
                continue;
            }
            // With its own list, the arrow is another button.
            let both = b.text[1].take().is_some();
            b.c = [x, y, if both { wide - 14. } else { wide }, ROW];
            b.arrow = b.arrow.filter(|_| !both).map(|_| (x + wide - 7., y + ROW / 2.));
            if bare {
                b.look = Look::Icon;
                b.text[0] = None;
            } else if let Some(t) = &mut b.text[0] {
                t.1 = x + 24.;
            }
            v.push(b);
            i += 1.;
        }
        x + wide + 2.
    }
    #[allow(clippy::too_many_arguments)]
    fn lay_mini(&mut self, v: &mut Vec<Button>, k: Kind, m: &Mini, list: Action, x: f32, y: f32, level: u8) -> f32 {
        const H: f32 = 28.;
        let mut b = match *m {
            Mini::Gap => {
                return x + 6.;
            }
            Mini::Spare(..) if level == 2 => return x,
            Mini::Measure(icon, s) => Button { look: Look::Combo, icon, ..plain(parts::part(parts::Part::Measure(s)), s.name()) },
            Mini::Value(_, name, a) => Button { look: Look::Combo, ..plain(a, menus::named(name)) },
            Mini::List(icon, name, _) => Button { look: Look::Icon, icon, ..plain(list, menus::named(name)) },
            Mini::Icon(_, a) | Mini::Named(_, _, a) | Mini::Letter(a) | Mini::Combo(_, a) | Mini::Both(_, a, _) | Mini::Spare(_, a) => {
                let (name, row) = self.ribbon_order(k, if let Mini::Named(_, s, _) = m { s } else { "" }, a);
                let (look, icon) = match *m {
                    Mini::Icon(icon, _) | Mini::Named(icon, ..) | Mini::Both(icon, ..) => (Look::Icon, icon),
                    Mini::Spare(icon, _) if !icon.is_empty() => (Look::Icon, icon),
                    Mini::Combo(..) => (Look::Combo, ""),
                    _ => (Look::Letter, ""),
                };
                Button { look, icon, row, ..plain(a, name) }
            }
        };
        let w = match (*m, b.look) {
            (Mini::Measure(..), _) => {
                let w = [94., 88., 82.][level as usize];
                b.arrow = Some((x + w - 9., y + H / 2.));
                w
            }
            (Mini::Value(w, ..), _) => {
                b.arrow = Some((x + w - 9., y + H / 2.));
                w
            }
            (Mini::Combo(w, a), _) => {
                let w = if a == Action::MenuSize { w } else { [w, w * 0.8, w * 0.66][level as usize] };
                b.arrow = Some((x + w - 9., y + H / 2.));
                w
            }
            (_, Look::Letter) => {
                let s = sign(b.a);
                let w = (self.raw_width(s, 15., false) + 13.).max(27.);
                b.text[0] = Some((s.into(), x + w / 2.));
                w
            }
            // Its other half is the arrow.
            _ if last_of(b.a).is_some() => 24.,
            _ if drops(b.a) => {
                b.arrow = Some((x + 30., y + H / 2.));
                37.
            }
            _ => 27.,
        };
        b.c = [x, y, w, H];
        let name = b.name;
        // The last colour at once, and the arrow for another.
        if let (Some(last), Look::Icon) = (last_of(b.a), b.look) {
            let (row, list) = (b.row, b.a);
            v.push(Button { a: last, ..b });
            v.push(Button { c: [x + w, y, 13., H], look: Look::Arrow, arrow: Some((x + w + 6., y + H / 2.)), row, ..plain(list, name) });
            return x + w + 14.;
        }
        v.push(b);
        if let Mini::Both(..) = m {
            v.push(Button { c: [x + w, y, 13., H], look: Look::Arrow, arrow: Some((x + w + 6., y + H / 2.)), ..plain(list, name) });
            return x + w + 14.;
        }
        x + w + 1.
    }
    /// The row of groups for a width: those that matter least get smaller first.
    fn lay_ribbon(&mut self, aw: f32) {
        let (k, t) = (self.menus_kind(), self.ribbon_tab());
        let key = (k, t, aw.to_bits(), crate::lang::lang());
        if self.ribbon.laid.as_ref().is_some_and(|l| l.key == key) {
            return;
        }
        let tab = &my_bars::tabs(k)[t as usize];
        let n = tab.groups.len();
        let rest = self.lay_rest(k, t);
        let room = aw - 6. - rest.1;
        let mut now: Vec<(u8, (Vec<Button>, f32))> = (0..n).map(|g| (0, self.lay_group(k, t, g as u8, 0))).collect();
        let mut order: Vec<usize> = (0..n).collect();
        order.light_sort_by(|a, b| (tab.groups[*a].keep, b).cmp(&(tab.groups[*b].keep, a)));
        let wide = |now: &[(u8, (Vec<Button>, f32))]| now.iter().map(|g| g.1.1 + 1.).sum::<f32>();
        'all: for level in 1..=3 {
            for g in &order {
                if wide(&now) <= room {
                    break 'all;
                }
                let next = self.lay_group(k, t, *g as u8, level);
                if next.1 < now[*g].1.1 - 0.5 {
                    now[*g] = (level, next);
                }
            }
        }
        // The last ones, behind a button if there is no other way.
        let (mut seen, mut last) = (n, rest.1);
        if wide(&now) > room {
            const LAST: f32 = 34.;
            last = LAST;
            while seen > 0 && wide(&now[..seen]) > aw - 6. - LAST {
                seen -= 1;
            }
        }
        let mut l = Laid { key, buttons: vec![], groups: vec![], hidden: (seen as u8..n as u8).collect() };
        let mut x = 3.;
        for (g, (level, (v, w))) in now.into_iter().enumerate().take(seen) {
            l.push(if level == 3 { "" } else { menus::named(tab.groups[g].name) }, v, x, w);
            x += w + 1.;
        }
        if last != rest.1 {
            let b = Button { c: [2., TOP, 30., BIG], look: Look::Icon, icon: icons::DOTS, ..plain(ribbon(Op::Group(OVER)), menus::named("cinta::Más")) };
            l.push("", vec![b], x, last);
        } else if !rest.0.is_empty() {
            l.push(menus::named("cinta::Más"), rest.0, x, rest.1);
        }
        self.ribbon.laid = Some(l);
        self.ribbon.ask = true;
    }
    /// The groups that are not in the row, each as a button.
    fn lay_hidden(&mut self, key: (Kind, u8, u32, crate::lang::Lang)) -> (Laid, f32) {
        let mut l = Laid { key, buttons: vec![], groups: vec![], hidden: vec![] };
        let mut x = 0.;
        for g in self.ribbon.laid.as_ref().map_or(vec![], |l| l.hidden.clone()) {
            let (v, w) = self.lay_group(key.0, key.1, g, 3);
            l.push("", v, x, w);
            x += w + 1.;
        }
        let rest = self.lay_rest(key.0, key.1);
        if !rest.0.is_empty() {
            l.push(menus::named("cinta::Más"), rest.0, x, rest.1);
            x += rest.1;
        }
        (l, x)
    }
    /// A button for each menu with something that no tab places.
    fn lay_rest(&mut self, k: Kind, t: u8) -> (Vec<Button>, f32) {
        let here = my_bars::tabs(k)[t as usize].name;
        let mut menus: Vec<u8> = self.ribbon_rest(k).into_iter().map(|r| r.0).filter(|i| places::goes_to(k, menus::title_in_spanish(k, *i)) == here).collect();
        menus.dedup();
        let (mut v, mut x) = (vec![], PAD);
        for i in menus {
            let name = self.menus_title(i);
            x += 2. + self.big_button(&mut v, x, name, Button { look: Look::Big, icon: icons::DOTS, arrow: Some((0., 0.)), ..plain(ribbon(Op::ListMenu(t, REST, i, 0)), name) });
        }
        let w = if v.is_empty() { 0. } else { x + PAD };
        (v, w)
    }

    // ---------- What can be done ----------

    /// The state of a button: whether it is on, if that means something, and whether it can be done.
    fn button_state(&mut self, b: &Button, now: &mut Option<Appearance>) -> Can {
        self.order_state(b.a, b.row, self.ribbon.states.iter().find(|s| s.0 == b.a).map(|s| s.1), now)
    }
    /// The same for an order of any bar; `known` is what its menu said, if it was asked.
    pub(super) fn order_state(&mut self, a: Action, row: Option<menus::Found>, known: Option<Can>, now: &mut Option<Appearance>) -> Can {
        let e = now.as_ref();
        let has = |f: fn(&Appearance) -> bool| (Some(e.is_some_and(f)), true);
        match a {
            Action::Ribbon(Op::Part(parts::Part::Slides(a))) => return self.at_hand_state(a),
            Action::Ribbon(Op::Part(p)) => return (self.part_on(p), true),
            Action::Ribbon(_) => return (None, true),
            Action::Strike => return has(|e| e.strike),
            Action::Merge => return has(|e| e.merged_at),
            Action::Writer(writer::Extra::LinkPrevious) => {
                let linked = if let Some(View::Word(v)) = self.view() { v.edge_here().and_then(|e| e.follows(v)) } else { None };
                return (Some(linked == Some(true)), linked.is_some());
            }
            Action::Writer(writer::Extra::DifferentFirst) => {
                let Some(View::Word(v)) = self.view() else { return (None, false) };
                let s = match v.edge_here() {
                    Some(e) => v.document().and_then(|d| d.sections.get(e.section)),
                    None => v.section(),
                };
                return (Some(s.is_some_and(|s| s.title_page)), true);
            }
            Action::WriterLayout(writer_layout::Am::EvenOdd) => return (Some(matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.even_and_odd_headers))), true),
            Action::Letters(letters::Op::Position(p)) => return (Some(e.is_some_and(|e| e.position == p)), true),
            Action::WriterLayout(writer_layout::Am::Direction(left)) => return (Some(e.is_some_and(|e| e.rtl == Some(left))), true),
            Action::Impress(impress::Op::Drawing(d)) => {
                if let Some(on) = self.tool_held(d) {
                    return (Some(on), true);
                }
            }
            _ => {}
        }
        match row {
            Some(r) if !matches!(r.row, Row::Always(..)) => known.unwrap_or((None, true)),
            _ => self.menus_state(a, now),
        }
    }
    /// What the state of the buttons depends on besides the orders given: what is chosen.
    pub(super) fn asked(&self) -> Asked {
        let id = self.tabs.get(self.current).map_or(0, |p| p.id);
        let at = match self.view() {
            Some(View::Word(v)) => [v.in_table() as u32, v.is_editing() as u32, v.has_selection() as u32, self.object_selected() as u32, self.selected_object_id().unwrap_or(0), v.editing_story() as u32],
            Some(View::Sheet(v)) => v.selection().map_or([0; 6], |(r, (f, c))| [v.idx as u32, f, c, r.f1 - r.f0, r.c1 - r.c0, v.selected.map_or(0, |i| i as u32 + 1)]),
            Some(View::Slides(v)) => [v.sel.len() as u32, v.sel.first().copied().unwrap_or(0), v.text.as_ref().map_or(0, |t| t.shape + 1), v.current as u32, 0, 0],
            _ => [0; 6],
        };
        Asked(self.menus_kind(), id, at)
    }
    /// Asking a menu puts an end to what is half done: not in the middle of something.
    pub(super) fn may_ask(&self) -> bool {
        self.dnd == Drag::No && !self.modal() && self.picker.open.is_none() && self.in_place.is_none() && !self.is_editing() && !self.writes_in_shape() && !self.draws_over() && self.tabs.iter().all(|p| p.saving.is_none())
    }
    /// Asks the menus whether what the buttons do can be done, if anything may have changed.
    fn ask_states(&mut self, l: &Laid) {
        if !self.ribbon.ask || !self.may_ask() {
            return;
        }
        let (acted, stale, quick) = (self.ribbon.acted, self.ribbon.stale, self.my_bars.stale);
        self.ribbon.galleries.clear();
        for b in l.buttons.iter().filter(|b| b.look == Look::Pick(0)) {
            let mut v: Vec<Choice> = self.entries_of(b.a).into_iter().filter(|c| c.order.and_then(effect_icon).is_some()).collect();
            if v.is_empty() && b.a == Action::Impress(impress::Op::AnimationMenu) {
                // Without anything chosen, what there would be.
                v = impress::entrance_names().map(|(k, n)| op(n, "", Action::Impress(impress::Op::Effect(k, false))).only_if(false)).collect();
            }
            self.ribbon.galleries.push((b.a, v));
        }
        if l.buttons.iter().any(|b| matches!(b.look, Look::ChartStyle(0) | Look::ChartColors(0))) {
            self.ribbon.dress = self.chart_dress();
        }
        let rows: Vec<(Action, menus::Found)> = l.buttons.iter().filter_map(|b| Some((b.a, b.row.filter(|r| !matches!(r.row, Row::Always(..)))?))).collect();
        self.ribbon.states = self.ask_rows(l.key.0, &rows);
        // Asking the menus is not doing anything.
        (self.ribbon.stale, self.ribbon.acted, self.ribbon.ask, self.my_bars.stale) = (stale, acted, false, quick);
    }
    /// How the orders of these rows are now, as their menus have them.
    pub(super) fn ask_rows(&mut self, k: Kind, rows: &[(Action, menus::Found)]) -> Vec<(Action, Can)> {
        let (acted, stale, quick) = (self.ribbon.acted, self.ribbon.stale, self.my_bars.stale);
        let mut states = vec![];
        let mut pools: Vec<(&'static [Source], Vec<Choice>)> = vec![];
        for (a, f) in rows {
            // Not worth getting a long document ready for this.
            if f.from.iter().any(|s| matches!(s, Source::Menu(a) if self.slow_menu(*a))) {
                // What is recorded is known without it.
                let on = match (a, self.view()) {
                    (Action::Writer(writer::Extra::Track), Some(View::Word(v))) => v.tracks(),
                    (Action::Writer(writer::Extra::ShowChanges), _) => true,
                    _ => continue,
                };
                states.push((*a, (Some(on), true)));
                continue;
            }
            let i = pools.iter().position(|p| p.0 == f.from).unwrap_or_else(|| {
                let pool = self.menus_pool(f.from);
                pools.push((f.from, pool));
                pools.len() - 1
            });
            let c = self.menus_rows_of(k, &[f.row], &pools[i].1, f.place.0);
            let state = c.first().map_or((None, false), |c| (if c.text.starts_with("✓ ") { Some(true) } else { c.text.starts_with(bar::NO_MARK).then_some(false) }, !c.off));
            states.push((*a, state));
        }
        (self.ribbon.stale, self.ribbon.acted, self.my_bars.stale) = (stale, acted, quick);
        states
    }

    // ---------- Painting ----------

    /// The titles of the tabs, where the menu bar goes.
    pub(super) fn paint_ribbon_tabs(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        const GAP: f32 = 9.;
        let (y, h) = (TAB_HEIGHT, BAR_HEIGHT);
        let k = self.menus_kind();
        let tabs = my_bars::tabs(k);
        let file = self.menus_title(0);
        // By their place; the first is the file menu.
        let there: Vec<Option<u8>> = std::iter::once(None).chain((0..tabs.len() as u8).filter(|i| self.is_there(&tabs[*i as usize])).map(Some)).collect();
        let names: Vec<&'static str> = there.iter().map(|i| i.map_or(file, |i| tab_name(&tabs[i as usize]))).collect();
        let widths: Vec<f32> = names.iter().map(|s| self.raw_width(s, SIZE, false) + 2. * GAP).collect();
        // At the right, to look for an order and to fold.
        let search = Action::Shared(shared::Cmd::Palette);
        let ask = crate::lang::tr("Buscar una orden…");
        let ask_w = self.raw_width(ask, LABEL, false) + 34.;
        let total: f32 = widths.iter().sum::<f32>() + 8.;
        let long = total + ask_w + 36. <= aw;
        let end = aw - 34. - if long { ask_w } else { 30. };
        let mut fit = names.len();
        if total > end {
            while fit > 1 && widths[..fit].iter().sum::<f32>() + 34. > end {
                fit -= 1;
            }
        }
        let current = self.ribbon_tab();
        let menu = self.menu.as_ref().map(bar::Menu::root).and_then(|m| m.top);
        let shown = !self.is_folded() || self.ribbon.fly == Some(Fly::Tab);
        let mut x = 4.;
        for (i, s) in names[..fit].iter().enumerate() {
            let c = [x, y + 3., widths[i], h - 6.];
            let a = there[i].map_or(Action::Menus(Go::Top(0)), |i| ribbon(Op::Tab(i)));
            // Those that come and go stand out.
            let color = if there[i].is_some_and(|i| tabs[i as usize].when != When::Always) { t.accent } else { t.text };
            if inside(c, self.mouse.0, self.mouse.1) || i == 0 && menu == Some(Go::Top(0)) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            self.raw_label(o, s, x + GAP, y + h / 2., SIZE, color, false);
            if there[i].is_some() {
                access::pressed(c, there[i] == Some(current));
            }
            if there[i] == Some(current) && shown {
                o.push(Command::Rect { x: x + GAP - 3., y: y + h - 5., w: c[2] - 2. * GAP + 6., h: 2.5, color: t.accent });
            }
            self.areas.push((c, a));
            x += widths[i];
        }
        if fit < names.len() {
            let c = [x, y + 3., 28., h - 6.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            self.raw_label(o, "»", x + 14., y + h / 2., SIZE, t.text, true);
            if there[fit..].contains(&Some(current)) && shown {
                o.push(Command::Rect { x: x + 6., y: y + h - 5., w: 16., h: 2.5, color: t.accent });
            }
            self.areas.push((c, ribbon(Op::TabsMenu)));
            x += 28.;
        }
        let paint = Paint { main: t.muted, accent: t.muted, pale: t.line, paper: t.bar, given: None };
        // Folding, at the end.
        let c = [aw - 32., y + 5., 28., h - 10.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        if over {
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
        }
        if !self.ribbon.low {
            let folded = self.is_folded();
            self.draw_icon(o, if folded { icons::DOWN } else { icons::UP }, (c[0] + 14., y + h / 2.), 14., &paint);
            if over {
                self.help = Some((crate::lang::tr(if folded { "Mostrar siempre la cinta" } else { "Contraer la cinta" }), c[0], c[1] + c[3]));
                self.help_keys = "Ctrl+F1";
            }
            self.areas.push((c, ribbon(Op::Fold)));
        }
        // The search.
        let c = if long { [end - 2., y + 5., ask_w - 4., h - 10.] } else { [end, y + 5., 28., h - 10.] };
        let over = inside(c, self.mouse.0, self.mouse.1);
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if over { t.over } else if long { t.field } else { t.bar } });
        if long {
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1. / self.e, t.line));
            self.raw_label(o, ask, c[0] + 25., y + h / 2., LABEL, t.muted, false);
        }
        if over {
            self.help = Some((ask, c[0], c[1] + c[3]));
            self.help_keys = self.keys_of(search);
        }
        self.draw_icon(o, icons::FIND, (c[0] + 14., y + h / 2.), 13., &paint);
        self.areas.push((c, search));
        // What there is to say.
        x += 12.;
        let room = (end - x - 14.).max(0.);
        if !self.paint_busy(o, x, y + 4., end - 8., h - 8., t) {
            if let Some(s) = self.tabs.get(self.current).and_then(|p| p.note.as_ref()).map(|s| crate::lang::sentence(s)) {
                self.paint_note(o, &s, [x, y + 4., room, h - 8.], t);
            }
        }
    }
    /// The groups of the tab, in the place of the format bar.
    pub(super) fn paint_ribbon(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        if self.is_folded() {
            return;
        }
        let y = TAB_HEIGHT + BAR_HEIGHT;
        let from = o.len();
        o.push(Command::Rect { x: 0., y: y - 1., w: aw, h: HEIGHT + 1., color: t.bar });
        o.push(Command::Rect { x: 0., y: y + HEIGHT - 1. / self.e, w: aw, h: 1. / self.e, color: t.line });
        self.paint_groups(o, aw, t);
        self.ribbon.drawn = Some((from, o.len()));
    }
    fn paint_groups(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        // Nothing to do it on until the document is here.
        if self.appearance().is_none() {
            return;
        }
        self.lay_ribbon(aw);
        let Some(l) = self.ribbon.laid.take() else { return };
        self.ask_tables(&l);
        self.ask_look_colors(&l);
        self.ask_states(&l);
        self.paint_laid(o, &l, 0., TAB_HEIGHT + BAR_HEIGHT, aw, t);
        self.ribbon.laid = Some(l);
    }
    fn paint_laid(&mut self, o: &mut Vec<Command>, l: &Laid, ox: f32, oy: f32, right: f32, t: &Theme) {
        for (i, (name, x, w)) in l.groups.iter().enumerate() {
            if !name.is_empty() {
                let corner = l.buttons.iter().any(|b| b.look == Look::Corner && b.c[0] > *x && b.c[0] < x + w);
                let mid = ox + x + (w - if corner { 14. } else { 0. }) / 2.;
                self.raw_label(o, name, mid, oy + HEIGHT - 11., SMALL, t.muted, true);
            }
            if i + 1 < l.groups.len() || ox + x + w + 8. < right {
                o.push(Command::Rect { x: ox + x + w, y: oy + 6., w: 1. / self.e, h: HEIGHT - 14., color: t.line });
            }
        }
        let mut now = self.appearance();
        let styles = if l.buttons.iter().any(|b| matches!(b.look, Look::Style(_))) { self.style_names_here() } else { vec![] };
        if !styles.is_empty() {
            self.ask_looks(&styles);
        }
        for b in &l.buttons {
            self.paint_button(o, b, (ox, oy), &mut now, &styles, t);
        }
    }
    fn paint_button(&mut self, o: &mut Vec<Command>, b: &Button, (ox, oy): (f32, f32), now: &mut Option<Appearance>, styles: &[String], t: &Theme) {
        let c = [b.c[0] + ox, b.c[1] + oy, b.c[2], b.c[3]];
        let (mut on, can) = self.button_state(b, now);
        let e = now.as_ref();
        let style = if let Look::Style(i) = b.look { styles.get(i as usize) } else { None };
        if matches!(b.look, Look::Style(_)) {
            if style.is_none() {
                return;
            }
            on = Some(e.and_then(|e| e.paragraph.as_ref()) == style);
        }
        if let (Look::ChartStyle(i) | Look::ChartColors(i), Some(d)) = (b.look, &self.ribbon.dress) {
            on = Some(if matches!(b.look, Look::ChartStyle(_)) { d.style } else { d.palette } == Some(i as usize));
        }
        let mut pick = None;
        let mut a = b.a;
        if let Look::Pick(i) = b.look {
            pick = self.ribbon.galleries.iter().find(|g| g.0 == b.a).and_then(|g| g.1.get(i as usize)).cloned();
            let Some(Choice { order: Some(o), off, text, .. }) = &pick else { return };
            (a, on) = (*o, Some(text.starts_with("✓ ")));
            if *off {
                a = Action::MenuOff;
            }
        }
        if let (Look::Folded | Look::Icon, Action::Ribbon(Op::Group(g))) = (b.look, b.a) {
            on = Some(self.ribbon.fly == Some(Fly::Group(g)));
        }
        if let Look::Table(i) = b.look {
            let Some(now) = self.paint_table_look(o, i as usize, c, t) else { return };
            on = Some(now);
        }
        if let (Look::Quick(_), Action::Ribbon(Op::Part(parts::Part::Slides(impress::at_hand::AtHand::Look(k))))) = (b.look, b.a) {
            self.paint_look_sample(o, k, c, t);
        }
        // These say what they are with a box, as in a dialog.
        let ticked = matches!(b.a, Action::Ribbon(Op::Part(p)) if parts::ticks(p)).then_some(on == Some(true));
        let over = inside(c, self.mouse.0, self.mouse.1);
        let lit = if matches!(b.look, Look::Table(_) | Look::Quick(_)) {
            None
        } else if on == Some(true) && ticked.is_none() { Some(t.active_header) } else { (over && can).then_some(t.over) };
        if let Some(color) = lit {
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color });
        }
        if over && (on != Some(true) || b.look != Look::Folded) {
            // Under the whole ribbon, so that it covers no other button.
            if !matches!(b.look, Look::Pick(_)) {
                self.help = Some((b.name, c[0], oy + HEIGHT - 6.));
                self.help_keys = self.keys_of(b.a);
            }
        }
        access::pressed(c, on == Some(true));
        let off = bar::half(t.line, t.muted);
        let color = if can { t.text } else { off };
        let given = match b.a {
            Action::LastColor(fill) => self.last_color(fill).or((!fill).then_some(color)),
            LAST_MARK => impress::at_hand::mark_color(self.picker.mark),
            _ => given_color(b.a, e, color),
        };
        let paint = Paint { main: color, accent: if can { t.accent } else { off }, pale: t.muted, paper: t.field, given };
        let middle = c[1] + c[3] / 2.;
        match b.look {
            Look::Big | Look::Folded => self.draw_order(o, b.a, b.icon, b.name, (c[0] + c[2] / 2., c[1] + 21.), 30., &paint),
            Look::Small | Look::Icon if ticked.is_some() => {
                let (x, y, w) = (c[0] + 5., middle - 6.5, 13.);
                o.push(Command::Rect { x, y, w, h: w, color: if ticked == Some(true) { paint.accent } else { t.field } });
                if ticked == Some(true) {
                    self.draw_icon(o, icons::CHECK, (x + w / 2., middle), 12., &Paint { main: t.field, accent: t.field, ..paint });
                } else {
                    o.extend(render::frame(x, y, w, w, 1. / self.e, t.muted));
                }
            }
            Look::Small => self.draw_order(o, b.a, b.icon, b.name, (c[0] + 12., middle), 16., &paint),
            Look::Icon => self.draw_order(o, b.a, b.icon, b.name, (c[0] + if b.c[2] < 27. { 12. } else if b.arrow.is_none() { b.c[2] / 2. } else { 14. }, middle), 16., &paint),
            Look::Corner => self.draw_icon(o, b.icon, (c[0] + 8., middle), 10., &Paint { main: t.muted, accent: t.muted, ..paint }),
            Look::Letter => self.paint_sign(o, b, c, color),
            Look::Combo => {
                let icon = if b.icon.is_empty() { 0. } else { 17. };
                o.push(Command::Rect { x: c[0], y: c[1] + 1., w: c[2], h: c[3] - 2., color: if over { t.over } else { t.field } });
                o.extend(render::frame(c[0], c[1] + 1., c[2], c[3] - 2., 1. / self.e, t.line));
                let s = match (b.a, e) {
                    (Action::FontsMenu, Some(e)) => e.font.clone(),
                    (Action::MenuSize, Some(e)) if e.size > 0. => crate::regional::decimal(format!("{}", (e.size * 10.).round() / 10.)),
                    (Action::Ribbon(Op::Part(parts::Part::Measure(s))), _) => self.measure_text(s),
                    (Action::Ribbon(Op::Part(parts::Part::Slides(a))), _) => self.at_hand_text(a),
                    (Action::FormatMenu, Some(e)) => crate::lang::tr(&e.format).to_string(),
                    _ => String::new(),
                };
                if !b.icon.is_empty() {
                    self.draw_icon(o, b.icon, (c[0] + 12., middle), 14., &paint);
                }
                self.raw_clipped(o, &s, c[0] + 6. + icon, middle, c[2] - 20. - icon, SIZE, color);
            }
            Look::Style(_) | Look::Pick(_) | Look::Design(_) | Look::ChartStyle(_) | Look::ChartColors(_) | Look::Table(_) | Look::Quick(_) => {
                let current = on == Some(true);
                if let Look::Design(i) = b.look {
                    self.paint_design_slide(o, i as usize, c);
                }
                self.paint_chart_look(o, b.look, c);
                let edge = if current || over && matches!(b.look, Look::Design(_) | Look::ChartStyle(_) | Look::ChartColors(_) | Look::Table(_) | Look::Quick(_)) { t.accent } else { t.line };
                o.extend(render::frame(c[0], c[1], c[2], c[3], if current { 1.5 } else { 1. / self.e }, edge));
                if let (Look::Style(i), Some(s)) = (b.look, style) {
                    self.paint_style(o, s, i as usize, c, t);
                }
                if let Some(p) = &pick {
                    self.paint_effect(o, p, c, t);
                }
            }
            Look::BigList | Look::Arrow => {}
        }
        for (i, (s, x)) in b.text.iter().enumerate().filter(|_| b.look != Look::Letter).filter_map(|(i, x)| Some((i, x.as_ref()?))) {
            let y = if b.look == Look::Small { middle } else { oy + TOP + 48. + i as f32 * 14. };
            let sorts = if let Action::Sort(descending) = b.a { self.sort_name_short(descending) } else { None };
            self.raw_label(o, sorts.map_or(s, |s| crate::lang::tr(s)), ox + x, y, LABEL, color, false);
        }
        if let Some((x, y)) = b.arrow {
            let (x, y) = (x + ox, y + oy);
            for (p, q) in [((x - 3., y - 1.5), (x, y + 1.5)), ((x, y + 1.5), (x + 3., y - 1.5))] {
                o.push(Command::Line { x0: p.0, y0: p.1, x1: q.0, y1: q.1, thickness: 1.3, color: if can { t.muted } else { off }, dash: render::Dash::Solid });
            }
        }
        self.areas.push((c, if can { self.order_here(a) } else { Action::MenuOff }));
    }
    /// Bold, percentage and the like.
    fn paint_sign(&mut self, o: &mut Vec<Command>, b: &Button, c: Rect, color: u32) {
        let s = sign(b.a);
        let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        if matches!(b.a, Action::Bold | Action::Italic) {
            let face = self.fonts.find("Carlito", b.a == Action::Bold, b.a == Action::Italic);
            let shape = self.fonts.shape_text(&face, s);
            o.push(Command::Text { x: x - shape.width * 8., y: y + 5., size: 16., color, shape, rotation: 0. });
            return;
        }
        self.raw_label(o, s, x, y, 15., color, true);
        if b.a == Action::Underline {
            o.push(Command::Rect { x: x - 5., y: y + 7.5, w: 10., h: 1.3, color });
        }
    }
    /// The name of a paragraph style, with its letters.
    fn paint_style(&mut self, o: &mut Vec<Command>, s: &str, i: usize, c: Rect, t: &Theme) {
        let Some(l) = self.ribbon.looks.as_ref().and_then(|l| l.2.get(i)?.clone()) else {
            return self.middle_clipped(o, s, c[0] + 7., c[1] + c[3] / 2., c[2] - 12., SIZE, t.text);
        };
        let face = self.fonts.find(&l.font, l.bold, l.italic);
        let shape = self.fonts.shape_text(&face, s);
        // As big as they are, but for what the box takes.
        let size = l.size.clamp(11., 19.).min((c[2] - 10.) / shape.width.max(0.1));
        if size < 10. {
            return self.middle_clipped(o, s, c[0] + 7., c[1] + c[3] / 2., c[2] - 12., SIZE, t.text);
        }
        let color = l.color.filter(|k| light(*k).abs_diff(light(t.bar)) > 90).unwrap_or(t.text);
        o.push(Command::Text { x: c[0] + 5., y: c[1] + c[3] / 2. + size * 0.32, size, color, shape, rotation: 0. });
    }
    /// A transition or an effect: what it does, drawn, and its name.
    fn paint_effect(&mut self, o: &mut Vec<Command>, p: &Choice, c: Rect, t: &Theme) {
        let Some((icon, leaves)) = p.order.and_then(effect_icon) else { return };
        let off = bar::half(t.line, t.muted);
        let (main, accent) = if p.off { (off, off) } else { (t.text, if leaves { t.muted } else { t.accent }) };
        self.draw_icon(o, icon, (c[0] + c[2] / 2., c[1] + 19.), 26., &Paint { main, accent, pale: t.muted, paper: t.field, given: None });
        let said = match p.order {
            Some(Action::Impress(impress::Op::Transition(k))) if k as usize == presentation::transition::Kind::Black.index() => menus::named("cinta::Desvanecer a negro").into(),
            _ => menus::named_text(&p.text),
        };
        let (one, two) = two_lines(&said);
        let first = c[1] + if two.is_some() { 42. } else { 49. };
        for (i, s) in std::iter::once(one).chain(two).enumerate() {
            let w = self.raw_width(&s, SMALL, false).min(c[2] - 4.);
            self.raw_clipped(o, &s, c[0] + (c[2] - w) / 2., first + i as f32 * 14., c[2] - 4. + 0.1, SMALL, if p.off { off } else { t.text });
        }
    }
    /// The styles have just been read.
    pub(super) fn forget_looks(&mut self) {
        self.ribbon.looks = None;
    }
    /// How the styles of the row look, if it is not known.
    fn ask_looks(&mut self, names: &[String]) {
        let id = self.tabs.get(self.current).map_or(0, |p| p.id);
        if self.ribbon.looks.as_ref().is_some_and(|l| l.0 == id && l.1 == names) {
            return;
        }
        let Some(View::Word(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let known = if v.is_editing() { v.style_letters(names.len()) } else { v.first_looks.iter().map(|l| Some(l.1.clone())).collect() };
        // They are not known yet, and later their names may be the same.
        if known.is_empty() {
            return self.ribbon.looks = None;
        }
        let looks = known.into_iter().map(|c| c.map(|c| Letters { font: c.font, size: c.size, bold: c.bold, italic: c.italic, color: c.color })).collect();
        self.ribbon.looks = Some((id, names.to_vec(), looks));
    }
    /// The same order for the sheet in view.
    pub(super) fn order_here(&self, a: Action) -> Action {
        match self.view() {
            Some(View::Sheet(v)) => menus::for_sheet(a, v.idx),
            Some(View::Word(v)) if !v.is_editing() => if let Action::Style(i) = a { ribbon(Op::Style(i as u8)) } else { a },
            _ => a,
        }
    }
    /// The name of one of the paragraph styles in view, for a screen reader.
    pub(super) fn ribbon_style(&self, i: usize) -> String {
        self.style_names_here().into_iter().nth(i).unwrap_or_default()
    }
    /// The names of the first paragraph styles. Those of a text just opened are not known until it
    /// is got ready to be changed: then, those that all have.
    fn style_names_here(&self) -> Vec<String> {
        const USUAL: [&str; 8] = ["Normal", "Título 1", "Título 2", "Título 3", "Título 4", "Título 5", "Título 6", "Título"];
        let Some(View::Word(v)) = self.view() else { return vec![] };
        if !v.is_editing() && !v.first_looks.is_empty() {
            return v.first_looks.iter().map(|l| crate::lang::style_name(l.0, false)).collect();
        }
        if !v.is_editing() {
            return USUAL.map(|s| crate::lang::style_name(s, false)).into();
        }
        v.first_styles(8)
    }
    /// What flies over the document: the groups of a folded ribbon, or those of a group that is
    /// only a button.
    pub(super) fn paint_fly(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(f) = self.ribbon.fly else { return self.paint_tips(o, aw, t) };
        let y = TAB_HEIGHT + BAR_HEIGHT;
        // The tabs and the groups still answer.
        let bars: Vec<(Rect, Action)> = self.areas.iter().filter(|z| z.0[1] + z.0[3] <= y + self.format_height()).copied().collect();
        self.areas.push(([0., 0., aw, ah], ribbon(Op::Close)));
        self.areas.extend(bars);
        let shadow = |o: &mut Vec<Command>, c: Rect| {
            o.push(Command::Overlay { x: c[0] + 2., y: c[1] + 3., w: c[2], h: c[3], color: 0, alpha: 0.18 });
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.bar });
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        };
        // Under a group of a folded ribbon, the others are still there.
        if self.is_folded() {
            shadow(o, [0., y, aw, HEIGHT]);
            self.paint_groups(o, aw, t);
        }
        match f {
            Fly::Tab => {}
            Fly::Group(g) => {
                let button = |a: &App, g| a.areas.iter().find(|z| z.1 == ribbon(Op::Group(g))).map(|z| z.0);
                let Some(c) = button(self, g).or_else(|| button(self, OVER)) else {
                    self.ribbon.fly = None;
                    return;
                };
                let (k, tab) = (self.menus_kind(), self.ribbon_tab());
                let key = (k, tab, g as u32, crate::lang::lang());
                let (l, w) = match self.ribbon.group.take() {
                    Some(l) if l.0.key == key => l,
                    _ => {
                        if g == OVER {
                            self.lay_hidden(key)
                        } else {
                        let mut level = 0;
                        let (mut v, mut w) = self.lay_group(k, tab, g, 0);
                        while w > aw - 6. && level < 2 {
                            level += 1;
                            (v, w) = self.lay_group(k, tab, g, level);
                        }
                        let mut l = Laid { key, buttons: vec![], groups: vec![], hidden: vec![] };
                        l.push(menus::named(my_bars::tabs(k)[tab as usize].groups[g as usize].name), v, 0., w);
                        self.ribbon.ask = true;
                        (l, w)
                        }
                    }
                };
                self.ask_states(&l);
                let x = c[0].min(aw - w - 4.).max(2.);
                let below = c[1] + c[3] + 16.;
                shadow(o, [x, below, w, HEIGHT]);
                self.areas.push(([x, below, w, HEIGHT], Action::MenuOff));
                self.paint_laid(o, &l, x, below, 0., t);
                self.ribbon.group = Some((l, w));
            }
        }
        self.paint_tips(o, aw, t);
    }
    /// The order of the button there, also if it cannot be given now; `None` if there is no ribbon there.
    pub(super) fn ribbon_order_at(&self, x: f32, y: f32) -> Option<Option<Action>> {
        let top = TAB_HEIGHT + BAR_HEIGHT;
        if !self.has_ribbon() || y < TAB_HEIGHT {
            return None;
        }
        if y < top {
            return Some(None);
        }
        let find = |l: &Laid, ox: f32, oy: f32| l.buttons.iter().find(|b| inside([b.c[0] + ox, b.c[1] + oy, b.c[2], b.c[3]], x, y)).map(|b| match b.a {
            Action::LastColor(fill) => Action::MenuColor(fill),
            LAST_MARK => MARKS,
            a => a,
        });
        // A group that flies is over what there is under it.
        if let (Some(Fly::Group(_)), Some((l, w))) = (self.ribbon.fly, &self.ribbon.group) {
            if let Some(c) = self.areas.iter().rev().find(|z| z.1 == Action::MenuOff && z.0[3] == HEIGHT && z.0[2] == *w).map(|z| z.0).filter(|c| inside(*c, x, y)) {
                return Some(find(l, c[0], c[1]));
            }
        }
        let shown = !self.is_folded() || self.ribbon.fly.is_some();
        (shown && y < top + HEIGHT).then(|| self.ribbon.laid.as_ref().and_then(|l| find(l, 0., top)))
    }
    pub(super) fn fold_entry(&self) -> Choice {
        op(if how() & 4 != 0 { "Mostrar siempre la cinta" } else { "Contraer la cinta" }, "Ctrl+F1", ribbon(Op::Fold)).only_if(!self.ribbon.low)
    }
    /// The name of a button that only shows an icon, for a screen reader.
    pub(super) fn ribbon_name(&self, a: Action, r: Rect) -> Option<&'static str> {
        if let Some(name) = self.quick_name(a, r).map(|q| q.0).or_else(|| self.added_name(a, r)) {
            return Some(name);
        }
        if !self.has_ribbon() {
            return None;
        }
        let y = TAB_HEIGHT + BAR_HEIGHT;
        let l = self.ribbon.laid.iter().chain(self.ribbon.group.iter().map(|g| &g.0)).flat_map(|l| &l.buttons);
        l.into_iter().find(|b| r[1] >= y && (b.a == a || self.order_here(b.a) == a) && (b.c[2] - r[2]).abs() < 0.5).map(|b| b.name)
    }
}
impl Laid {
    fn push(&mut self, name: &'static str, v: Vec<Button>, x: f32, w: f32) {
        self.groups.push((name, x, w));
        self.buttons.extend(v.into_iter().map(|mut b| {
            b.c[0] += x;
            b.text.iter_mut().flatten().for_each(|t| t.1 += x);
            b.arrow = b.arrow.map(|p| (p.0 + x, p.1));
            b
        }));
    }
}
/// A line of a list of the ribbon.
enum Line {
    Row(menus::Found),
    Own(Choice),
    Bar,
}
fn plain(a: Action, name: &'static str) -> Button {
    Button { c: [0.; 4], look: Look::Big, icon: "", text: [None, None], arrow: None, a, name, row: None }
}
/// The first paragraph styles, in two rows, and the button that opens all of them.
fn lay_styles(v: &mut Vec<Button>, x: f32, n: u16) -> f32 {
    const WIDE: f32 = 104.;
    for i in 0..n * 2 {
        let c = [x + (i % n) as f32 * (WIDE + 3.), TOP + 3. + (i / n) as f32 * 35., WIDE, 31.];
        v.push(Button { c, look: Look::Style(i), ..plain(Action::Style(i), "") });
    }
    lay_more(v, x + n as f32 * (WIDE + 3.), Action::StylesMenu, crate::lang::tr("Estilo del párrafo"))
}
/// Room for some of what a menu has, each with its drawing.
fn lay_gallery(v: &mut Vec<Button>, x: f32, n: u16, menu: Action, name: &'static str) -> f32 {
    let designs = menu == places::DESIGNS;
    let (wide, high) = if designs { (103., 58.) } else { (82., BIG - 4.) };
    for i in 0..n {
        let c = [x + i as f32 * (wide + 3.), TOP + (BIG - high) / 2., wide, high];
        v.push(if designs { Button { c, look: Look::Design(i), ..plain(parts::part(parts::Part::Design(i as u8)), impress::design_name(i as usize)) } } else { Button { c, look: Look::Pick(i), ..plain(menu, "") } });
    }
    lay_more(v, x + n as f32 * (wide + 3.), menu, name)
}
/// The styles of a table, each drawn small, and the button that opens all of them.
fn lay_tables(v: &mut Vec<Button>, x: f32, n: u16, all: Action, name: &'static str) -> f32 {
    const WIDE: f32 = 64.;
    for i in 0..n {
        let c = [x + i as f32 * (WIDE + 4.), TOP + 9., WIDE, 50.];
        v.push(Button { c, look: Look::Table(i), ..plain(parts::part(parts::Part::TableStyle(i as u8)), "") });
    }
    lay_more(v, x + n as f32 * (WIDE + 4.), all, name)
}
fn lay_more(v: &mut Vec<Button>, x: f32, menu: Action, name: &'static str) -> f32 {
    v.push(Button { c: [x, TOP + 3., 16., 66.], look: Look::Arrow, arrow: Some((x + 8., TOP + 36.)), ..plain(menu, name) });
    x + 17.
}
/// How light a colour is, from 0 to 255.
fn light(c: u32) -> u32 {
    ((c >> 16 & 255) * 299 + (c >> 8 & 255) * 587 + (c & 255) * 114) / 1000
}
/// The drawing of a transition or of an effect, and whether it is to go out.
fn effect_icon(a: Action) -> Option<(Icon, bool)> {
    let Action::Impress(o) = a else { return None };
    match o {
        impress::Op::Transition(k) => Some((icons::TRANSITIONS.get(k as usize)?, false)),
        impress::Op::Effect(k, leaves) => Some((icons::SHAPE_EFFECTS.get(k as usize)?, leaves)),
        impress::Op::Master(impress::OpP::Emphasis(k)) => Some((icons::EMPHASIS.get(k as usize)?, false)),
        _ => None,
    }
}
const MARKS: Action = impress::at_hand::at_hand(impress::at_hand::AtHand::Marks);
const LAST_MARK: Action = impress::at_hand::at_hand(impress::at_hand::AtHand::LastMark);
/// What the button of a list of colours does without its arrow: it puts the last one.
fn last_of(a: Action) -> Option<Action> {
    match a {
        Action::MenuColor(fill) => Some(Action::LastColor(fill)),
        MARKS => Some(LAST_MARK),
        _ => None,
    }
}
/// The colour that the button of a colour would give.
pub(super) fn given_color(a: Action, e: Option<&Appearance>, color: u32) -> Option<u32> {
    match a {
        Action::MenuColor(false) => Some(e.and_then(|e| e.color).unwrap_or(color)),
        Action::MenuColor(true) => e.and_then(|e| e.fill),
        _ => None,
    }
}
/// What a button of a sign says.
pub(super) fn sign(a: Action) -> &'static str {
    let comma = ::ooxml::regional::current().decimal == ',';
    match a {
        Action::Bold => bar::format_letter("N", a),
        Action::Italic => bar::format_letter("K", a),
        Action::Underline => bar::format_letter("S", a),
        Action::Format(3) => ::ooxml::regional::current().currency,
        Action::Format(1) => "000",
        Action::Format(_) => "%",
        Action::Decimals(-1) => if comma { ",0−" } else { ".0−" },
        Action::Decimals(_) => if comma { ",0+" } else { ".0+" },
        _ => "",
    }
}
fn tab_name(t: &Tab) -> &'static str {
    menus::named(t.name)
}

/// The rows of the menus, by menu and place, whose orders no tab has. The file menu is a tab.
fn without_place(k: Kind) -> Vec<(u8, u8)> {
    let (mut orders, mut subs): (Vec<Action>, Vec<(u8, u8)>) = (my_bars::QUICK_FACTORY.into_iter().chain(parts::IN_PARTS).collect(), vec![]);
    // Menus whose other rows, or all, are somewhere.
    let (mut rests, mut all): (Vec<&str>, Vec<&str>) = (vec![], vec![]);
    // It says which buttons the format bar has, which is not there.
    orders.push(Action::Shared(shared::Cmd::Buttons));
    let mut list = |v: &[Entry], orders: &mut Vec<Action>| {
        for e in v {
            match *e {
                Entry::Order(a) => orders.push(a),
                Entry::Bar | Entry::Named(..) => {}
                Entry::Rest(m) => rests.push(m),
                Entry::All(m) => all.push(m),
                Entry::Inside(p) | Entry::Under(p) => subs.extend(menus::sub_of(k, p).and_then(|f| Some((f.place.0, f.place.1?)))),
            }
        }
    };
    for g in places::tabs(k).iter().flat_map(|t| t.groups) {
        orders.extend(g.corner);
        for i in g.items {
            match *i {
                Item::Big(_, _, a) | Item::Small(_, _, a) => orders.push(a),
                Item::BigList(_, _, v) | Item::SmallList(_, _, v) => list(v, &mut orders),
                Item::Both(_, _, a, v) | Item::SmallBoth(_, _, a, v) => {
                    orders.push(a);
                    list(v, &mut orders);
                }
                Item::Two(a, b) => {
                    for m in a.iter().chain(b) {
                        match *m {
                            Mini::Icon(_, a) | Mini::Named(_, _, a) | Mini::Letter(a) | Mini::Combo(_, a) | Mini::Spare(_, a) => orders.push(a),
                            Mini::List(_, _, v) => list(v, &mut orders),
                            Mini::Both(_, a, v) => {
                                orders.push(a);
                                list(v, &mut orders);
                            }
                            Mini::Gap | Mini::Measure(..) | Mini::Value(..) => {}
                        }
                    }
                }
                Item::Styles => orders.push(Action::StylesMenu),
                Item::Gallery(a, _) | Item::Tables(a) => orders.push(a),
                Item::Quick(_) => {}
            }
        }
    }
    let mut v = menus::not_in(k, &orders, &subs);
    v.retain(|(i, j)| {
        let menu = menus::title_in_spanish(k, *i);
        !all.contains(&menu) && !(rests.contains(&menu) && matches!(menus::row_at(k, *i, *j).row, Row::Rest))
    });
    v
}
