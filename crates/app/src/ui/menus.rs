//! The menu bar, the same in the four apps: Archivo, Editar, Ver… `table` says what each menu
//! has, in order and with its names. The state of an entry (its check mark, whether it can be
//! done now, or a name that changes) comes from the menus that each part of the program already
//! builds, asked for when a menu opens and not before. Whatever they offer that the table does
//! not place is added where it says `Rest`, so nothing is lost by not being listed.
use ooxml::light_sort::LightSort;
use super::bar::{op, rule, Choice, List, Menu as Open, NO_MARK};
use super::dialog::data::SheetOp;
use super::*;
use crate::component::Component;
use ::document::edit::LetterCase;
use ::spreadsheet::sheet_extras::Shows;
use Row::*;
use Source::Menu;

pub(super) mod table;
#[cfg(test)]
mod tests;

/// Orders of the bar itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Go {
    /// A menu of the bar, by its place.
    Top(u8),
    /// One inside another: the place of the menu and of the row.
    Sub(u8, u8),
    /// The «»» with those that do not fit.
    More,
    Quit,
}
/// Which bar there is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Kind {
    Writer,
    Calc,
    Impress,
    Draw,
    Viewer,
    Empty,
}
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) const KINDS: [Kind; 6] = [Kind::Writer, Kind::Calc, Kind::Impress, Kind::Draw, Kind::Viewer, Kind::Empty];
impl Kind {
    /// The one an app starts with; the launcher has none.
    pub(super) fn of(c: Component) -> Option<Kind> {
        Some(match c {
            Component::Writer => Kind::Writer,
            Component::Calc => Kind::Calc,
            Component::Impress => Kind::Impress,
            Component::Draw => Kind::Draw,
            Component::Office => return None,
        })
    }
}
/// Its name (with the context of its translation, if it has one) and the letter that opens it
/// with Alt in each language.
pub(super) struct Title(&'static str, [char; 12]);
/// A menu: title, rows and where the state of its rows is found.
pub(super) struct Top(Title, &'static [Row], &'static [Source]);
#[derive(Clone, Copy)]
pub(super) enum Row {
    Line,
    /// Named here, with the check mark and state it has elsewhere; greyed out where it is missing.
    Do(&'static str, Action),
    /// As it is elsewhere, name included; not there at all when missing. The name here is for the
    /// bar of the Mac, which has none without it.
    Own(&'static str, Action),
    /// Always there: name, usual keys and order.
    Always(&'static str, &'static str, Action),
    /// A menu inside this one.
    Sub(&'static str, &'static [Row], &'static [Source]),
    /// What the sources have and no menu places.
    Rest,
}
/// Where the state of the rows comes from.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Source {
    /// The menu that this order opens.
    Menu(Action),
    /// The table at the cursor of a text.
    Table,
    /// The context menu of a cell, and that of the tab of the sheet.
    Cell,
    Sheet,
    /// The view of a drawing.
    Drawing,
    /// The windows of the program.
    Windows,
}

impl Row {
    /// As the table has it, with the context of its translation.
    pub(super) fn name(&self) -> Option<&'static str> {
        match *self {
            Do(s, _) | Own(s, _) | Always(s, ..) | Sub(s, ..) => Some(s),
            Line | Rest => None,
        }
    }
}
/// A row of the table, where its state comes from, and its place: the menu, and the row in it if
/// it is of the menu itself.
#[derive(Clone, Copy)]
pub(super) struct Found {
    pub row: Row,
    pub from: &'static [Source],
    pub place: (u8, Option<u8>),
}
/// Without the context of its translation.
fn bare(s: &'static str) -> &'static str {
    s.split_once("::").map_or(s, |p| p.1)
}
/// The row of an order in the menus of an app.
pub(super) fn row_of(k: Kind, a: Action) -> Option<Found> {
    let a = whole(a);
    let is = |r: &Row| matches!(*r, Do(_, b) | Own(_, b) | Always(_, _, b) if whole(b) == a);
    for (i, t) in table::bar(k).iter().enumerate() {
        for (j, r) in t.1.iter().enumerate() {
            match *r {
                Sub(_, v, from) => {
                    if let Some(r) = v.iter().find(|r| is(r)) {
                        return Some(Found { row: *r, from, place: (i as u8, None) });
                    }
                }
                _ if is(r) => return Some(Found { row: *r, from: t.2, place: (i as u8, Some(j as u8)) }),
                _ => {}
            }
        }
    }
    None
}
pub(super) fn row_at(k: Kind, menu: u8, row: u8) -> Found {
    let t = &table::bar(k)[menu as usize];
    Found { row: t.1[row as usize], from: t.2, place: (menu, Some(row)) }
}
/// A menu inside another, by its path in Spanish: `Formato/Texto`.
pub(super) fn sub_of(k: Kind, path: &str) -> Option<Found> {
    let (menu, name) = path.split_once('/')?;
    let i = table::bar(k).iter().position(|t| bare(t.0.0) == menu)?;
    let j = table::bar(k)[i].1.iter().position(|r| matches!(*r, Sub(s, ..) if bare(s) == name))?;
    Some(row_at(k, i as u8, j as u8))
}
/// What it has inside; `None` is a line.
pub(super) fn rows_in(k: Kind, path: &str) -> Vec<Option<Found>> {
    let Some(Found { row: Sub(_, v, from), place, .. }) = sub_of(k, path) else { return vec![] };
    v.iter().map(|r| (!matches!(r, Line)).then_some(Found { row: *r, from, place: (place.0, None) })).collect()
}
#[cfg(test)]
pub(super) fn count(k: Kind) -> u8 {
    table::bar(k).len() as u8
}
/// All the rows of a menu, by its title in Spanish.
pub(super) fn rows_of(k: Kind, menu: &'static str) -> impl Iterator<Item = Found> {
    let i = table::bar(k).iter().position(|t| bare(t.0.0) == menu);
    i.into_iter().flat_map(move |i| (0..table::bar(k)[i].1.len()).map(move |j| row_at(k, i as u8, j as u8)))
}
/// What an entry says, without its mark.
pub(super) fn named_text(s: &str) -> std::borrow::Cow<'static, str> {
    crate::lang::message(s.trim_start_matches("✓ ").trim_start()).into_owned().into()
}
pub(super) fn title_in_spanish(k: Kind, i: u8) -> &'static str {
    table::bar(k).get(i as usize).map_or("", |t| bare(t.0.0))
}
/// The rows of the menus, but for the first, with an order that is neither one of these nor in
/// one of these submenus.
pub(super) fn not_in(k: Kind, orders: &[Action], subs: &[(u8, u8)]) -> Vec<(u8, u8)> {
    let orders: Vec<Action> = orders.iter().map(|a| whole(*a)).collect();
    let mut inside = vec![];
    for (i, j) in subs {
        if let Sub(_, v, _) = table::bar(k)[*i as usize].1[*j as usize] {
            inside.extend(v.iter().filter_map(|r| if let Do(_, a) | Own(_, a) | Always(_, _, a) = *r { Some(whole(a)) } else { None }));
        }
    }
    let has = |a: Action| orders.contains(&whole(a)) || inside.contains(&whole(a));
    let mut o = vec![];
    for (i, t) in table::bar(k).iter().enumerate().skip(1) {
        for (j, r) in t.1.iter().enumerate() {
            let placed = match *r {
                Line => true,
                Rest => false,
                Do(_, a) | Own(_, a) | Always(_, _, a) => has(a),
                Sub(_, v, _) => subs.contains(&(i as u8, j as u8)) || v.iter().all(|r| match *r {
                    Do(_, a) | Own(_, a) | Always(_, _, a) => has(a),
                    r => matches!(r, Line),
                }),
            };
            if !placed {
                o.push((i as u8, j as u8));
            }
        }
    }
    o
}
/// The contrary of `whole`: the order for this sheet.
pub(super) fn for_sheet(a: Action, i: usize) -> Action {
    use super::dialog::{Act, Open::*};
    match a {
        Action::RemoveSheet(_) => Action::RemoveSheet(i),
        Action::RenameSheet(_) => Action::RenameSheet(i),
        Action::Dialog(Act::Open(MoveSheet(_))) => Action::Dialog(Act::Open(MoveSheet(i as _))),
        Action::Dialog(Act::Open(SheetColor(_))) => Action::Dialog(Act::Open(SheetColor(i as _))),
        Action::Dialog(Act::Open(Protect(Some(_)))) => Action::Dialog(Act::Open(Protect(Some(i as _)))),
        Action::Dialog(Act::Open(Unprotect(Some(_)))) => Action::Dialog(Act::Open(Unprotect(Some(i as _)))),
        Action::Dialog(Act::DoSheet(SheetOp::Hide(_))) => Action::Dialog(Act::DoSheet(SheetOp::Hide(i as _))),
        a => a,
    }
}

/// A name of the table in the language of the interface; some say in which context.
pub(super) fn named(s: &'static str) -> &'static str {
    match s.split_once("::") {
        // The names that the user gives (`my_bars::own`).
        Some(("propio", s)) => s,
        Some((context, s)) => crate::lang::trc(context, s),
        None => crate::lang::tr(s),
    }
}
impl Title {
    pub(super) fn text(&self) -> &'static str {
        named(self.0)
    }
    fn letter(&self) -> char {
        self.1[crate::lang::lang() as usize]
    }
}
/// An order without the sheet it is for. Two of them open the same panel.
pub(super) fn whole(a: Action) -> Action {
    use super::dialog::{Act, Open::*};
    match a {
        Action::RemoveSheet(_) => Action::RemoveSheet(0),
        Action::RenameSheet(_) => Action::RenameSheet(0),
        Action::Dialog(Act::Open(MoveSheet(_))) => Action::Dialog(Act::Open(MoveSheet(0))),
        Action::Dialog(Act::Open(SheetColor(_))) => Action::Dialog(Act::Open(SheetColor(0))),
        Action::Dialog(Act::Open(Protect(Some(_)))) => Action::Dialog(Act::Open(Protect(Some(0)))),
        Action::Dialog(Act::Open(Unprotect(Some(_)))) => Action::Dialog(Act::Open(Unprotect(Some(0)))),
        Action::Dialog(Act::DoSheet(SheetOp::Hide(_))) => Action::Dialog(Act::DoSheet(SheetOp::Hide(0))),
        Action::Writer(writer::Extra::SpecialChars) => Action::Herr(tools::Hr::SpecialChars),
        Action::Dialog(Act::Open(Series)) => super::calc_cells::order(super::calc_cells::CellsOp::Series),
        a => a,
    }
}
/// The same order, whatever sheet it is for.
fn same(a: Action, b: Action) -> bool {
    whole(a) == whole(b)
}
/// Whether the table of this app has a place for it.
fn placed(k: Kind, a: Action) -> bool {
    /// `a` is already without its sheet: a menu asks this of each of its entries.
    fn has(v: &[Row], a: Action) -> bool {
        v.iter().any(|r| match *r {
            Do(_, b) | Own(_, b) | Always(_, _, b) => a == whole(b),
            Sub(_, v, _) => has(v, a),
            Line | Rest => false,
        })
    }
    // Menus that are now in several pieces.
    let split = matches!(a, Action::Writer(writer::Extra::ReviewMenu) | Action::Letters(letters::Op::Menu)) || a == super::calc_more::order(super::calc_more::More::CellsMenu)
        || k == Kind::Calc && a == Action::Data(super::data::DataAction::Tool(super::data_tools::Tool::Menu(super::data_tools::Group::Arrange)));
    let a = whole(a);
    split || table::bar(k).iter().any(|t| has(t.1, a))
}
/// An order by its place in the menus of an app, in Spanish: `Insertar > Encabezado…`. The menu
/// that has it, the order and the same place in the language of the interface.
pub(super) fn find(k: Kind, path: &str) -> Option<(Go, Action, String)> {
    let mut p = path.split(" > ");
    let top = p.next()?;
    let (i, t) = table::bar(k).iter().enumerate().find(|t| bare(t.1.0.0) == top)?;
    let (mut menu, mut rows, mut shown) = (Go::Top(i as u8), t.1, t.0.text().to_string());
    for name in p {
        let (j, r) = rows.iter().enumerate().find(|r| matches!(r.1, Do(s, _) | Own(s, _) | Always(s, ..) | Sub(s, ..) if bare(s) == name))?;
        let (Do(s, _) | Own(s, _) | Always(s, ..) | Sub(s, ..)) = *r else { return None };
        shown = format!("{shown} > {}", named(s));
        match *r {
            Do(_, a) | Own(_, a) | Always(_, _, a) => return Some((menu, a, shown)),
            Sub(_, inside, _) => (menu, rows) = (Go::Sub(i as u8, j as u8), inside),
            Line | Rest => {}
        }
    }
    None
}
/// The orders under a menu, as `find` takes them.
fn paths(at: &str, v: &[Row]) -> Vec<String> {
    let bare = |s: &str| s.split_once("::").map_or(s, |p| p.1).to_string();
    let at = bare(at);
    v.iter()
        .flat_map(|r| match *r {
            Do(s, _) | Own(s, _) | Always(s, ..) => vec![format!("{at} > {}", bare(s))],
            Sub(s, inside, _) => paths(s, inside).into_iter().map(|p| format!("{at} > {p}")).collect(),
            Line | Rest => vec![],
        })
        .collect()
}
/// Every menu, submenu and order, as they are found in the language of the interface, with the
/// order it gives or, for a submenu, its path as `sub_of` takes it.
#[cfg(test)]
pub(super) fn places_shown(k: Kind) -> Vec<(Vec<String>, Result<Action, String>)> {
    fn walk(at: &[String], spanish: &str, v: &'static [Row], o: &mut Vec<(Vec<String>, Result<Action, String>)>) {
        for r in v {
            let (Do(s, _) | Own(s, _) | Always(s, ..) | Sub(s, ..)) = *r else { continue };
            let here: Vec<String> = at.iter().cloned().chain([named(s).to_string()]).collect();
            match *r {
                Do(_, a) | Own(_, a) | Always(_, _, a) if !s.is_empty() => o.push((here, Ok(a))),
                Sub(_, v, _) => {
                    let path = format!("{spanish}/{}", bare(s));
                    o.push((here.clone(), Err(path.clone())));
                    walk(&here, &path, v, o);
                }
                _ => {}
            }
        }
    }
    let mut o = vec![];
    for t in table::bar(k) {
        let at = vec![t.0.text().to_string()];
        o.push((at.clone(), Err(bare(t.0.0).to_string())));
        walk(&at, bare(t.0.0), t.1, &mut o);
    }
    o
}
/// Whether choosing it opens another menu.
pub(super) fn opens_menu(a: Action) -> bool {
    match a {
        Action::Menus(g) => g != Go::Quit,
        // The charts of a pivot table.
        Action::Data(super::data::DataAction::Tool(super::data_tools::Tool::Table(3 | 4))) => true,
        Action::RecentMenu(_) | Action::FontsMenu | Action::MenuColor(_) | Action::MenuSize => false,
        // They choose a colour, as the ones above.
        Action::WriterLayout(super::writer_layout::Am::PageColorMenu | super::writer_layout::Am::More(super::writer_layout::more_tools::More::ShadeMenu)) | Action::Impress(super::impress::Op::OutlineMenu) => false,
        _ => {
            let s = format!("{a:?}");
            s.split('(').any(|w| w == "Menu") || matches!(s.trim_end_matches(')').rsplit('(').next(), Some(l) if l.ends_with("Menu") || l == "MenuShow" || l == "Tools")
        }
    }
}

impl App {
    /// From `--script`: `o:Formato > Párrafo…`.
    pub fn menus_order(&mut self, s: &str) -> Option<WindowCommand> {
        match find(self.menus_kind(), s) {
            Some((menu, a, _)) => {
                // For the sheet in view, say.
                let a = self.ready(menu, a).unwrap_or(a);
                self.open_without_button(a)
            }
            None => {
                self.no_such_order = Some(table::bar(self.menus_kind()).iter().flat_map(|t| paths(t.0.0, t.1)).collect());
                None
            }
        }
    }
    pub(super) fn menus_kind(&self) -> Kind {
        match self.view() {
            Some(View::Sheet(_)) => Kind::Calc,
            Some(View::Word(v)) if v.slides.is_none() => Kind::Writer,
            Some(View::Word(_)) => Kind::Viewer,
            Some(View::Slides(v)) => if v.is_drawing() { Kind::Draw } else { Kind::Impress },
            // The bar does not change when the document arrives.
            Some(View::Loading) => Kind::of(self.suite.component).unwrap_or(Kind::Empty),
            _ => Kind::Empty,
        }
    }
    /// How many menus the bar has.
    pub(super) fn menus_count(&self) -> u8 {
        table::bar(self.menus_kind()).len() as u8
    }
    pub(super) fn menus_title(&self, i: u8) -> &'static str {
        table::bar(self.menus_kind()).get(i as usize).map_or("", |t| t.0.text())
    }
    /// What a menu is called: its title in the bar, or the entry that opened it.
    pub(super) fn menu_name(&self, m: &Open) -> Option<String> {
        let name = match (m.top, m.up.as_deref()) {
            (Some(Go::Top(i)), _) => self.menus_title(i).to_string(),
            (_, Some(Open { what: List::Options(v), which: Some(i), .. })) => crate::lang::tr(&v.get(*i)?.text).trim_start_matches(['✓', ' ']).to_string(),
            _ => return None,
        };
        Some(name)
    }
    /// The menu that Alt and this letter open.
    pub(super) fn menus_letter(&self, c: char) -> Option<u8> {
        table::bar(self.menus_kind()).iter().position(|t| t.0.letter() == c).map(|i| i as u8)
    }

    // ---------- The bar ----------

    /// The titles from the left and, in what is left at the right, the buttons used most.
    pub(super) fn paint_menu_bar(&mut self, o: &mut Vec<Command>, aw: f32, y: f32, h: f32, t: &Theme) {
        const PAD: f32 = 9.;
        let tops = table::bar(self.menus_kind());
        let widths: Vec<f32> = tops.iter().map(|m| self.raw_width(m.0.text(), SIZE, false) + 2. * PAD).collect();
        let room = aw - 8.;
        let mut fit = tops.len();
        if widths.iter().sum::<f32>() > room {
            while fit > 0 && widths[..fit].iter().sum::<f32>() + 30. > room {
                fit -= 1;
            }
        }
        // The keyboard is in the bar: the letters show.
        let root = self.menu.as_ref().map(Open::root);
        let letters = matches!(self.access.pane, Some((access::Pane::Top, _))) || root.is_some_and(|m| m.top.is_some() && m.which.is_some());
        let open = root.and_then(|m| m.top);
        let mut x = 4.;
        let title = |app: &mut App, o: &mut Vec<Command>, x: f32, w: f32, s: &str, letter: Option<char>, a: Action, on: bool| {
            let c = [x, y, w, h];
            if on || inside(c, app.mouse.0, app.mouse.1) {
                o.push(Command::Rect { x, y, w, h, color: if on { t.active_header } else { t.over } });
            }
            app.raw_label(o, s, x + PAD, y + h / 2., SIZE, t.text, false);
            if let Some((i, l)) = letter.and_then(|l| s.char_indices().find(|k| k.1.to_lowercase().eq([l]))) {
                let (from, wide) = (app.raw_width(&s[..i], SIZE, false), app.raw_width(&s[i..i + l.len_utf8()], SIZE, false));
                o.push(Command::Rect { x: x + PAD + from, y: y + h / 2. + SIZE * 0.5, w: wide, h: 1., color: t.text });
            }
            app.areas.push((c, a));
        };
        for (i, m) in tops[..fit].iter().enumerate() {
            title(self, o, x, widths[i], m.0.text(), letters.then(|| m.0.letter()), Action::Menus(Go::Top(i as u8)), open == Some(Go::Top(i as u8)));
            x += widths[i];
        }
        if fit < tops.len() {
            title(self, o, x, 28., "»", None, Action::Menus(Go::More), open == Some(Go::More));
            x += 28.;
        }
        if self.paint_busy(o, x, y, aw, h, t) {
            return;
        }
        let note = self.tabs.get(self.current).and_then(|p| p.note.clone());
        let mut end = aw - 6.;
        // What there is to say goes before the buttons, which are all in the menus as well.
        let note = note.map(|s| crate::lang::sentence(&s));
        let kept = note.as_ref().map_or(0., |s| self.raw_width(s, SIZE, false).min(260.) + 24.);
        let mut out: Vec<(f32, &'static str, Action)> = vec![];
        let left = end - x - 12. - kept;
        let mut used = 0.;
        for (place, s, a) in self.quick_buttons() {
            let w = self.width(s, SIZE, false) + 22.;
            // In this order: once one does not fit, neither do the rest.
            if used + w > left {
                break;
            }
            used += w;
            out.push((place, s, a));
        }
        out.light_sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, s, a) in out {
            let w = self.width(s, SIZE, false) + 20.;
            end -= w;
            self.button(o, s, end, y, h, a, t);
            end -= 2.;
        }
        if let Some(s) = note {
            self.paint_note(o, &s, [x + 12., y, (end - x - 20.).max(0.), h], t);
        }
    }
    /// What is being converted, from `x` up to `end`, with the button that stops it.
    pub(super) fn paint_busy(&mut self, o: &mut Vec<Command>, x: f32, y: f32, end: f32, h: f32, t: &Theme) -> bool {
        let busy = self.tabs.get(self.current).filter(|p| p.conversion.is_some()).map(|p| match p.filming {
            Some((k, n)) => trf!("Exportando la diapositiva {} de {}…", k, n),
            None if p.pdf => "Preparando el PDF…".into(),
            None => "Convirtiendo con LibreOffice…".into(),
        });
        let Some(s) = busy else { return false };
        let x = x + 16. + self.button(o, "Cancelar", x + 8., y, h, Action::Cancel, t);
        self.clipped(o, &s, x, y + h / 2., (end - x - 6.).max(0.), SIZE, t.muted);
        true
    }
    /// The buttons at the right of the bar, from the one that goes last in a narrow window to
    /// the first, each with its place from left to right.
    fn quick_buttons(&self) -> Vec<(f32, &'static str, Action)> {
        let mut v = vec![];
        match self.menus_kind() {
            Kind::Writer | Kind::Calc | Kind::Draw => v.push((2., "Guardar", Action::Save)),
            Kind::Impress => v.extend([(2., "Guardar", Action::Save), (3., "Presentar", Action::Present)]),
            Kind::Viewer => v.push((3., "Presentar", Action::Present)),
            Kind::Empty => {}
        }
        if self.donate.is_some() {
            v.push((5., crate::support::LABEL, Action::Help(help::Ay::Donate)));
        }
        v.push((1., "Abrir", Action::Open));
        v.push((4., if self.dark { "Tema claro" } else { "Tema oscuro" }, Action::Theme));
        v
    }

    // ---------- What each menu has ----------

    /// The entries of the menus that a source stands for.
    fn menus_source(&mut self, s: Source) -> Vec<Choice> {
        match s {
            Menu(a) => self.entries_of(a),
            Source::Table => if matches!(self.view(), Some(View::Word(v)) if v.in_table()) { word::table_options() } else { vec![] },
            Source::Cell => {
                let mut v = vec![];
                self.note_options(&mut v);
                let frozen = self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.frozen != (0, 0));
                v.extend([op(if frozen { "Movilizar filas y columnas" } else { "Inmovilizar hasta aquí" }, "", Action::Freeze), self.split_menu_entry()]);
                v
            }
            Source::Sheet => {
                let Some(i) = self.sheet_view().map(|v| v.idx) else { return vec![] };
                let mut v = vec![op("Cambiar nombre…", "", Action::RenameSheet(i)), op("Eliminar hoja", "", Action::RemoveSheet(i))];
                self.sheet_options(i, &mut v);
                v
            }
            Source::Windows => self.windows_options(),
            Source::Drawing => match self.view() {
                Some(View::Slides(v)) => impress::view_items(v),
                _ => vec![],
            },
        }
    }
    /// What the menu of an order has, without opening it.
    pub(super) fn entries_of(&mut self, a: Action) -> Vec<Choice> {
        let (pos, menu, note) = (self.menu_pos, self.menu.take(), self.tabs.get(self.current).and_then(|p| p.note.clone()));
        let before = std::mem::replace(&mut self.ribbon.looking, true);
        self.open_without_button(a);
        self.ribbon.looking = before;
        let v = match self.menu.take() {
            Some(Open { what: List::Options(v), .. }) => v,
            _ => vec![],
        };
        (self.menu_pos, self.menu) = (pos, menu);
        if let Some(p) = self.tabs.get_mut(self.current) {
            p.note = note;
        }
        v
    }
    /// An order of a menu as it is there now, if it can be done.
    pub(super) fn ready(&mut self, menu: Go, a: Action) -> Option<Action> {
        self.entries_of(Action::Menus(menu)).into_iter().filter(|c| !c.off).filter_map(|c| c.order).find(|b| same(*b, a))
    }
    /// Opens a menu whose button may not be in view.
    pub(super) fn open_without_button(&mut self, a: Action) -> Option<WindowCommand> {
        let n = self.areas.len();
        if !self.areas.iter().any(|z| z.1 == a) {
            self.areas.push(([self.menu_pos.0, self.menu_pos.1 - 1., 0., 0.], a));
        }
        let r = self.make(a);
        self.areas.truncate(n);
        r
    }
    /// Check mark of what is on or off, and whether it can be done, for what is always there.
    pub(super) fn menus_state(&mut self, a: Action, now: &mut Option<bar::Appearance>) -> (Option<bool>, bool) {
        let about_text = matches!(a, Action::Undo | Action::Redo | Action::Bold | Action::Italic | Action::Underline | Action::HAlign(_) | Action::VAlign(_) | Action::ListText(_) | Action::WrapText);
        if about_text && now.is_none() {
            *now = self.appearance();
        }
        let e = now.as_ref();
        match a {
            Action::Undo => (None, e.is_some_and(|e| e.can.0)),
            Action::Redo => (None, e.is_some_and(|e| e.can.1)),
            Action::Bold => (Some(e.is_some_and(|e| e.bold)), true),
            Action::Italic => (Some(e.is_some_and(|e| e.italic)), true),
            Action::Underline => (Some(e.is_some_and(|e| e.underline)), true),
            Action::HAlign(k) => (Some(e.is_some_and(|e| e.align == k)), true),
            Action::VAlign(k) => (Some(e.is_some_and(|e| e.v_align == Some(k))), true),
            Action::WriterLayout(writer_layout::Am::Cells(1, k)) => {
                let now = match self.view() {
                    Some(View::Word(v)) => v.with_editor(|e| v.cursor_pos().and_then(|s| e.cell_vertical(s.p))).flatten(),
                    _ => None,
                };
                (Some(now.is_some_and(|v| v as u8 == k)), true)
            }
            Action::ListText(numbers) => (Some(e.is_some_and(|e| e.list == 1 + numbers as u8)), true),
            Action::WrapText => (Some(e.is_some_and(|e| e.wrap_text)), true),
            Action::Theme => (Some(self.dark), true),
            Action::Shared(shared::Cmd::Pencil(c)) => self.pencil_state(c),
            Action::MailMerge(mail_merge::Oc::Shade) => (Some(matches!(self.view(), Some(View::Word(v)) if v.shades_merge())), true),
            Action::ObjectsPane(super::objects_pane::Pane::Toggle) => (Some(self.has_objects_pane()), true),
            a if a == calc_more::order(calc_more::More::Quick(calc_quick::Quick::Lock)) => (Some(self.locked_here()), true),
            Action::Letters(letters::Op::Brush) => (Some(self.brush.is_some()), self.can_copy_format()),
            Action::Letters(letters::Op::PasteLook) => (None, self.look_to_paste().is_some()),
            Action::Dialog(dialog::Act::Open(dialog::Open::Picture)) => (None, self.picture_chosen()),
            Action::Shared(shared::Cmd::ImageMap) => (None, self.look_chosen()),
            Action::Shared(shared::Cmd::CutOut | shared::Cmd::Recolor | shared::Cmd::Filter) => (None, self.picture_chosen()),
            Action::Impress(impress::Op::Extra(impress::OpX::Obj(impress::OpO::Paragraph))) => (None, !matches!(self.view(), Some(View::Sheet(_))) || self.about_shape_text()),
            Action::Impress(impress::Op::Extra(impress::OpX::MediaOptions)) => (None, self.clip_chosen()),
            Action::Impress(impress::Op::Tone(t)) => (Some(self.slides_tone() == Some(t)), true),
            a if a == calc_more::order(calc_more::More::FormulaBar) => (Some(self.has_formula_bar()), true),
            Action::Notes => (Some(matches!(self.view(), Some(View::Slides(v)) if !v.without_notes)), true),
            Action::Data(data::DataAction::Tool(data_tools::Tool::BreakView)) => (Some(self.sheet_view().is_some_and(|v| v.overlay.breaks)), true),
            Action::Data(data::DataAction::Tool(data_tools::Tool::PageView)) => (Some(self.sheet_view().is_some_and(|v| v.is_paged())), true),
            Action::WriterLayout(writer_layout::Am::Check(writer_layout::check_ui::CheckOp::Toggle)) => (Some(self.check_option().text.starts_with('✓')), true),
            Action::WriterLayout(writer_layout::Am::TableNumbers) => {
                let on = self.recognizes_numbers();
                (Some(on == Some(true)), on.is_some())
            }
            _ => (None, true),
        }
    }
    /// The entries of some rows. `at` is the place of their menu, for the menus inside it.
    fn menus_rows(&mut self, k: Kind, rows: &[Row], from: &[Source], at: u8) -> Vec<Choice> {
        let pool = self.menus_pool(from);
        self.menus_rows_of(k, rows, &pool, at)
    }
    /// Every entry that some sources have now.
    pub(super) fn menus_pool(&mut self, from: &[Source]) -> Vec<Choice> {
        from.iter().flat_map(|s| self.menus_source(*s)).filter(|c| c.order.is_some()).collect()
    }
    pub(super) fn menus_rows_of(&mut self, k: Kind, rows: &[Row], pool: &[Choice], at: u8) -> Vec<Choice> {
        let orders: Vec<Option<Action>> = pool.iter().map(|c| c.order.map(whole)).collect();
        let find = |a: Action| {
            let a = Some(whole(a));
            orders.iter().position(|b| *b == a).map(|i| &pool[i])
        };
        let mut now = None;
        let mut v: Vec<Choice> = vec![];
        for (i, r) in rows.iter().enumerate() {
            match *r {
                Line => v.push(rule()),
                Do(name, a) => v.push(match find(a) {
                    Some(c) => {
                        let mark = if c.text.starts_with("✓ ") { "✓ " } else if c.text.starts_with(NO_MARK) { NO_MARK } else { "" };
                        Choice { text: format!("{mark}{}", named(name)), ..c.clone() }
                    }
                    None => op(named(name), "", a).only_if(false),
                }),
                Own(_, a) => v.extend(find(a).cloned()),
                Always(name, keys, a) => {
                    let (on, can) = self.menus_state(a, &mut now);
                    let mark = on.map_or("", |on| if on { "✓ " } else { NO_MARK });
                    v.push(op(format!("{mark}{}", named(name)), keys, a).only_if(can));
                }
                Sub(name, inside, from) => {
                    // Without a table at the cursor there is nothing in them that can be done.
                    let can = from != [Source::Table] || self.menus_rows(k, inside, from, at).iter().any(|c| c.order.is_some() && !c.off);
                    v.push(op(named(name), "", Action::Menus(Go::Sub(at, i as u8))).only_if(can));
                }
                Rest => {
                    let mut seen: Vec<Action> = vec![];
                    for c in pool {
                        if let Some(a) = c.order.filter(|a| !placed(k, *a) && !seen.contains(a)) {
                            seen.push(a);
                            v.push(c.clone());
                        }
                    }
                }
            }
        }
        // Those that open another menu say so with an arrow, and not with dots.
        for c in &mut v {
            if let Some(Action::Sort(descending)) = c.order {
                c.text = crate::lang::tr(self.sort_name(descending)).to_string();
            }
            if c.order.is_some_and(|a| opens_menu(a) || a == Action::TableMenu) {
                c.shortcut = "›";
                c.text = crate::lang::tr(&c.text).trim_end_matches(['▸', '…', ' ']).to_string();
            }
        }
        // No lines at the ends, nor two together.
        v.dedup_by(|a, b| a.order.is_none() && b.order.is_none());
        while v.last().is_some_and(|c| c.order.is_none()) {
            v.pop();
        }
        if v.first().is_some_and(|c| c.order.is_none()) {
            v.remove(0);
        }
        v
    }
    pub(super) fn menus_cmd(&mut self, g: Go) -> Option<WindowCommand> {
        let k = self.menus_kind();
        let tops = table::bar(k);
        let place = |app: &App, g: Go| app.areas.iter().find(|z| z.1 == Action::Menus(g)).map(|z| (z.0[0], z.0[1] + z.0[3] + 1.));
        let v = match g {
            Go::Quit => return Some(WindowCommand::Leave),
            Go::More => (0..tops.len() as u8).filter(|i| place(self, Go::Top(*i)).is_none()).map(|i| op(self.menus_title(i), "›", Action::Menus(Go::Top(i)))).collect(),
            Go::Top(i) => {
                let m = tops.get(i as usize)?;
                let mut v = self.menus_rows(k, m.1, m.2, i);
                if i == 0 && self.has_ribbon() {
                    // As people who come to the ribbon look for them there.
                    let at = v.len().saturating_sub(1);
                    v.insert(at, op("Personalizar las barras…", "", my_bars::bars(my_bars::Op::Open(my_bars::Which::Quick))));
                    v.insert(at, op("Preferencias…", "", Action::Common(common::Op::Preferences)));
                }
                v
            }
            Go::Sub(i, j) => {
                let Some(Sub(_, rows, from)) = tops.get(i as usize)?.1.get(j as usize) else { return None };
                self.menus_rows(k, rows, from, i)
            }
        };
        let (x, y) = place(self, g).unwrap_or(self.menu_pos);
        self.open_menu(x, y, v);
        if let Some(m) = self.menu.as_mut().filter(|_| !matches!(g, Go::Sub(..))) {
            m.top = Some(g);
        }
        None
    }
    /// Opens a menu of the bar from the keyboard, with its first entry chosen: in a narrow window
    /// it may hang from the «»».
    pub(super) fn open_top(&mut self, i: u8) -> Option<WindowCommand> {
        self.menu = None;
        let a = Action::Menus(Go::Top(i));
        let seen = |app: &App, a: Action| app.areas.iter().any(|z| z.1 == a);
        if !seen(self, a) && seen(self, Action::Menus(Go::More)) {
            self.make(Action::Menus(Go::More));
            let more = self.menu.take();
            let r = self.menu_choice(more, a);
            self.first_entry();
            return r;
        }
        let r = self.make(a);
        self.first_entry();
        r
    }

    // ---------- Menus inside menus ----------

    /// The keyboard goes to the first entry of the open menu.
    pub(super) fn first_entry(&mut self) {
        if let Some(Open { what: List::Options(v), which, .. }) = &mut self.menu {
            *which = v.iter().position(|o| o.order.is_some() && !o.off);
        } else if let Some(Open { what: List::Grid, which: which @ None, .. }) = &mut self.menu {
            *which = Some(0);
        }
    }
    /// Runs an entry of `from`, the menu it was chosen in. If it opens another, `from` stays
    /// open behind it.
    pub(super) fn menu_choice(&mut self, from: Option<Open>, a: Action) -> Option<WindowCommand> {
        let r = self.make(a);
        let Some(m) = &mut self.menu else { return r };
        let mut from = from;
        while let Some(mut p) = from {
            let List::Options(v) = &p.what else {
                // Another page of the same gallery.
                from = p.up.take().map(|u| *u);
                continue;
            };
            if let Some(i) = v.iter().position(|c| c.order == Some(a)) {
                if matches!(&m.what, List::Options(w) if w.get(i).is_some_and(|c| c.order == Some(a))) {
                    // The same list, with other marks: it takes the place of the one that was open.
                    (m.x, m.y, m.which, m.top, m.up) = (p.x, p.y, Some(i), p.top, p.up.take());
                    break;
                }
                p.which = Some(i);
                m.up = Some(Box::new(p));
                break;
            }
            from = p.up.take().map(|u| *u);
        }
        r
    }
    /// With a menu of the bar open, the mouse goes from one to another without clicking.
    /// `was` is where the mouse was. Returns whether something changed.
    pub(super) fn menu_hover(&mut self, was: (f32, f32)) -> bool {
        let Some(top) = self.menu.as_ref().and_then(|m| m.root().top) else { return false };
        let (x, y) = self.mouse;
        let Some(k) = self.areas.iter().rposition(|z| inside(z.0, x, y)) else { return false };
        let a = self.areas[k].1;
        let first = self.menu_levels.first().map_or(usize::MAX, |l| l.0);
        if k < first {
            let Action::Menus(g @ (Go::Top(_) | Go::More)) = a else { return false };
            if g == top || self.slow_menu(a) {
                return false;
            }
            self.menu = None;
            self.make(a);
            return true;
        }
        let Some(level) = self.menu_levels.iter().rposition(|l| l.0 <= k) else { return false };
        let last = self.menu_levels.len() - 1;
        // On the way to the menu that is open beside it, what is crossed does not close it.
        if let Some(&(_, c)) = self.menu_levels.get(level + 1) {
            let (dx, dy) = (x - was.0, y - was.1);
            let here = self.menu_levels[level].1;
            let towards = if c[0] > here[0] { dx } else { -dx };
            if towards > 0. && dy.abs() < towards * 4. {
                return false;
            }
        }
        // Already open.
        if level < last && self.opened_by(level) == Some(a) {
            return false;
        }
        let mut m = self.menu.take();
        for _ in level..last {
            m = m.and_then(|m| m.up).map(|u| *u);
        }
        let shut = |m: Option<Open>| m.map(|m| Open { which: None, ..m });
        if a == Action::MenuOff || !(opens_menu(a) || a == Action::TableMenu) || self.slow_menu(a) {
            // A choice, or a gap: only what hangs from this menu closes.
            self.menu = if level < last { shut(m) } else { m };
            return level < last;
        }
        self.menu_choice(m, a);
        true
    }
    /// The entry of the menu at this level that opened the next one.
    fn opened_by(&self, level: usize) -> Option<Action> {
        let mut m = self.menu.as_ref();
        let mut chain = vec![];
        while let Some(x) = m {
            chain.push(x);
            m = x.up.as_deref();
        }
        chain.reverse();
        let m = chain.get(level)?;
        match &m.what {
            List::Options(v) => v.get(m.which?)?.order,
            _ => None,
        }
    }
    /// Menus that need the document ready to edit, which in a long one may take: only by clicking.
    pub(super) fn slow_menu(&self, a: Action) -> bool {
        let Some(View::Word(v)) = self.view() else { return false };
        if v.is_editing() {
            return false;
        }
        let review = match a {
            Action::Menus(Go::Sub(i, j)) => matches!(table::bar(self.menus_kind()).get(i as usize).and_then(|t| t.1.get(j as usize)), Some(Sub(_, _, s)) if s.contains(&Menu(Action::Writer(writer::Extra::ReviewMenu)))),
            _ => false,
        };
        review || matches!(a, Action::PageMenu | Action::Writer(_) | Action::Letters(_) | Action::Lists(_))
    }

    // ---------- The bar of the Mac ----------

    /// Gives an order of the table, if it can be given now.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(super) fn order_now(&mut self, a: Action) -> Option<WindowCommand> {
        let k = self.menus_kind();
        let own = |v: &[Row]| v.iter().any(|r| matches!(*r, Do(_, b) | Own(_, b) | Always(_, _, b) if same(a, b)));
        let mut places = vec![];
        for (i, t) in table::bar(k).iter().enumerate() {
            if own(t.1) {
                places.push((t.1, t.2, i as u8));
            }
            for r in t.1 {
                if let Sub(_, rows, from) = *r {
                    if own(rows) {
                        places.push((rows, from, i as u8));
                    }
                }
            }
        }
        if places.is_empty() && self.may_ask() && my_bars::only_in_ribbon(k).any(|x| x.2 == a) {
            let mut now = None;
            self.menu_pos = (8., TAB_HEIGHT + BAR_HEIGHT);
            return self.order_state(a, None, None, &mut now).1.then(|| self.open_without_button(a)).flatten();
        }
        // As it is now: the one for this sheet, say.
        let now = places.into_iter().find_map(|(rows, from, i)| self.menus_rows(k, rows, from, i).iter().find_map(|c| c.order.filter(|b| same(a, *b) && !c.off)))?;
        // If it is a menu, under the bar.
        self.menu_pos = (8., TAB_HEIGHT + BAR_HEIGHT);
        self.open_without_button(now)
    }
}
/// Every order of the menus of an app, also those of its buttons, with the menu it is in; those
/// that open a menu inside another have its path, as `sub_of` takes it.
pub(super) fn placed_orders(k: Kind) -> Vec<(&'static str, Option<String>, Action)> {
    let mut o = vec![];
    for (i, t) in table::bar(k).iter().enumerate() {
        for (j, r) in t.1.iter().enumerate() {
            match *r {
                Do(_, a) | Own(_, a) | Always(_, _, a) => o.push((t.0.0, None, whole(a))),
                Sub(s, v, _) => {
                    o.push((t.0.0, Some(format!("{}/{}", bare(t.0.0), bare(s))), Action::Menus(Go::Sub(i as u8, j as u8))));
                    o.extend(v.iter().filter_map(|r| if let Do(_, a) | Own(_, a) | Always(_, _, a) = *r { Some((s, None, whole(a))) } else { None }));
                }
                Line | Rest => {}
            }
        }
    }
    o
}
/// Every order of the menus of an app that has a name there, with the menu it is in.
pub(super) fn named_orders(k: Kind) -> Vec<(&'static str, &'static str, Action)> {
    fn walk(menu: &'static str, v: &'static [Row], o: &mut Vec<(&'static str, &'static str, Action)>) {
        for r in v {
            match *r {
                Do(s, a) | Own(s, a) | Always(s, _, a) if !s.is_empty() => o.push((s, menu, a)),
                Sub(s, v, _) => walk(s, v, o),
                _ => {}
            }
        }
    }
    let mut o = vec![];
    for t in table::bar(k) {
        walk(t.0.0, t.1, &mut o);
    }
    o
}
/// The menus of an app for the bar of the Mac, which does not change with the document: titles,
/// and the names and orders in them. `None` is a line.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) enum Entry {
    Line,
    Order(&'static str, Action),
    Sub(&'static str, Vec<Entry>),
}
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) fn outline(k: Kind) -> Vec<(&'static str, Vec<Entry>)> {
    fn entries(v: &'static [Row]) -> Vec<Entry> {
        let mut o: Vec<Entry> = vec![];
        for r in v {
            match *r {
                Line => {
                    if !matches!(o.last(), None | Some(Entry::Line)) {
                        o.push(Entry::Line);
                    }
                }
                // The system has its own.
                Always(_, _, Action::Menus(_) | Action::Shared(shared::Cmd::FullScreen)) | Own("", _) | Rest => {}
                Do(s, a) | Own(s, a) | Always(s, _, a) => o.push(Entry::Order(s, a)),
                Sub(s, v, _) => o.push(Entry::Sub(s, entries(v))),
            }
        }
        while matches!(o.last(), Some(Entry::Line)) {
            o.pop();
        }
        o
    }
    table::bar(k).iter().map(|t| (t.0.text(), entries(t.1))).collect()
}

/// Every order of the menus of an app, with its name in Spanish.
#[cfg(feature = "typing")]
pub(super) fn every(k: Kind) -> Vec<(String, Action)> {
    fn of(v: &[Row], o: &mut Vec<(String, Action)>) {
        for r in v {
            match *r {
                Do(s, a) | Own(s, a) | Always(s, _, a) => o.push((s.into(), a)),
                Sub(_, v, _) => of(v, o),
                Line | Rest => {}
            }
        }
    }
    let mut o = vec![];
    table::bar(k).iter().for_each(|t| of(t.1, &mut o));
    o
}
