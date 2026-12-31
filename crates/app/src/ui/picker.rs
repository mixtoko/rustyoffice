//! Drop-down with a field to type in, for fonts, sizes and colours, the same in the format bar
//! and in the dialogs: the list of every installed font (searched while typing, the ones used
//! lately on top), any size, and any colour as `#RRGGBB`, `r, g, b` or from the spectrum, with
//! those of the theme of the document above: what takes one of these follows the theme.
//!
//! The installed fonts are read in another thread the first time a list of fonts opens.
use ooxml::light_sort::LightSort as _;
use super::impress::side_panel::{Section, SideAct};
use super::*;
use crate::lang::tr;
use crate::settings;
use ooxml::theme::picked::{of_theme, plain};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Kind {
    Font,
    Size,
    /// `true` for fills: «Sin relleno» instead of «Automático».
    Color(bool),
}
/// Who gets what is chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Target {
    /// The selection, as the commands of the format bar.
    Command,
    /// A control of the open dialog.
    Dialog(u8),
    /// The same, in the panel of properties.
    Side(Section, u8),
    /// A field of the open RustyWriter form.
    Form(u8),
    /// Font and size of new documents, in Preferences.
    Preference,
    /// The background of the chosen cells of a table in a document.
    Cells,
    /// The pages of a document.
    Page,
    /// Behind the chosen paragraphs of a document.
    Paragraph,
    /// The outline of the chosen shapes of a slide.
    Outline,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Op {
    /// A click on the panel itself.
    Nothing,
    Close,
    Row(u16),
    /// A click on the spectrum: the colour under the mouse goes to the field.
    Spectrum,
    Accept,
    /// The colour of the next click on the slide.
    Dropper,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    /// Name, and whether it is installed.
    Font(&'static str, bool),
    Size(f32),
}
pub(super) struct Picker {
    kind: Kind,
    pub target: Target,
    /// The button it drops from.
    at: Rect,
    pub field: TextField,
    /// Something was typed: the list shows what matches.
    typed: bool,
    rows: Vec<Row>,
    /// How many of the first rows are the recent fonts.
    recent: usize,
    which: Option<usize>,
    from: usize,
    /// The installed fonts were not read yet when the rows were made.
    waiting: bool,
    /// What was typed makes no sense.
    wrong: bool,
    /// Fonts opened to show each name in its own; they go away with the list.
    fonts: Fonts,
    samples: HashMap<&'static str, Option<Arc<render::Shape>>>,
    /// Some names are still drawn in the interface font.
    pending: bool,
    /// The colours of the theme of the document, each with its lighter and darker ones.
    theme: Option<[[u32; 6]; 10]>,
}
#[derive(Default)]
pub(super) struct State {
    pub open: Option<Box<Picker>>,
    loading: bool,
    /// Read from the settings when first needed.
    fonts: Option<Vec<&'static str>>,
    colors: Option<Vec<u32>>,
    /// What was picked last for the letters and for what is behind them; `Some(None)`, none.
    last: [Option<Option<u32>>; 2],
    /// The one of the markers of a slide, by its place in their list.
    pub mark: u8,
}

/// What the button of a colour takes in a format bar, with its arrow.
pub(super) const COLOR_BUTTON: f32 = 39.;
const ROW_H: f32 = 24.;
const FIELD_H: f32 = 28.;
const WIDTH: f32 = 300.;
const MAX_ROWS: usize = 15;
const MAX_RECENT_FONTS: usize = 8;
const MAX_RECENT_COLORS: usize = 10;
const FONTS_KEY: &str = "fuentes_recientes";
const COLORS_KEY: &str = "colores_recientes";
/// Height of the colours of the theme with their title.
const THEME_H: f32 = 126.;
/// Spectrum: columns, rows and side of each cell.
const SPECTRUM: (usize, usize, f32) = (36, 11, 6.);
/// Time per frame to open fonts for their samples.
const SAMPLE_TIME: Duration = Duration::from_millis(8);
/// Sizes a font can have, as Word and LibreOffice accept them.
pub(super) const SIZE_RANGE: std::ops::RangeInclusive<f32> = 1. ..=1638.;

static FAMILIES: OnceLock<Vec<&'static str>> = OnceLock::new();

/// A font name that lives as long as the program: actions are copied around and cannot own it.
/// Names are few (those chosen by the user), so nothing is ever given back.
fn intern(name: &str) -> &'static str {
    static OTHERS: Mutex<Vec<&'static str>> = Mutex::new(vec![]);
    let same = |v: &[&'static str]| v.iter().copied().find(|f| f.eq_ignore_ascii_case(name));
    if let Some(f) = same(&sheet::FONTS).or_else(|| same(FAMILIES.get().map_or(&[], |v| v))) {
        return f;
    }
    let mut v = OTHERS.lock().unwrap_or_else(|e| e.into_inner());
    same(&v).unwrap_or_else(|| {
        let f: &'static str = Box::leak(name.into());
        v.push(f);
        f
    })
}
/// Installed fonts plus the usual ones, that other programs have, sorted.
fn every_font() -> Vec<Row> {
    let Some(v) = FAMILIES.get() else { return sheet::FONTS.iter().map(|f| Row::Font(f, true)).collect() };
    let mut o: Vec<Row> = v.iter().map(|f| Row::Font(f, true)).collect();
    for f in sheet::FONTS {
        let key = f.to_lowercase();
        if let Err(i) = v.binary_search_by_key(&key, |x| x.to_lowercase()) {
            // The ones already added before it move it on.
            let i = o[i.min(o.len())..].iter().position(|r| matches!(r, Row::Font(x, _) if x.to_lowercase() > key)).map_or(o.len(), |k| i + k);
            o.insert(i, Row::Font(f, false));
        }
    }
    o
}
/// How well `name` answers to what was typed (both in lower case); smaller is better.
fn rank(name: &str, typed: &str) -> Option<u8> {
    if name.starts_with(typed) {
        return Some(0);
    }
    let mut starts = true;
    for w in typed.split_whitespace() {
        let i = name.find(w)?;
        starts &= i == 0 || name[..i].ends_with([' ', '-']);
    }
    Some(if starts { 1 } else { 2 })
}

/// A size typed by hand, with its decimals and maybe «pt».
pub(super) fn read_size(s: &str) -> Option<f32> {
    let s = s.trim().to_lowercase();
    let v = s.strip_suffix("pt").unwrap_or(&s).trim().replace(',', ".").parse::<f32>().ok()?;
    SIZE_RANGE.contains(&v).then(|| (v * 10.).round() / 10.)
}
pub(super) fn size_text(v: f32) -> String {
    crate::regional::decimal(format!("{}", (v * 10.).round() / 10.))
}
/// `#RRGGBB`, `RRGGBB`, `#RGB` or three numbers from 0 to 255.
pub(super) fn read_color(s: &str) -> Option<u32> {
    let s = s.trim();
    let n: Vec<&str> = s.split([',', ';', ' ']).filter(|x| !x.is_empty()).collect();
    if n.len() == 3 {
        let v = n.iter().map(|x| x.parse::<u8>().ok()).collect::<Option<Vec<u8>>>()?;
        return Some((v[0] as u32) << 16 | (v[1] as u32) << 8 | v[2] as u32);
    }
    let h = s.strip_prefix('#').unwrap_or(s);
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(v),
        3 => Some([v >> 8, v >> 4 & 15, v & 15].iter().fold(0, |a, x| a << 8 | x * 17)),
        _ => None,
    }
}
pub(super) fn color_text(c: u32) -> String {
    format!("#{:06X}", c & 0xFFFFFF)
}
/// How a colour of the theme is called, if it was picked as one.
pub(super) fn theme_name(c: u32) -> Option<String> {
    let (slot, tone) = of_theme(c)?;
    let base = match slot {
        0 => tr("Texto 1").to_string(),
        1 => tr("Fondo 1").to_string(),
        2 => tr("Texto 2").to_string(),
        3 => tr("Fondo 2").to_string(),
        10 => tr("Hipervínculo").to_string(),
        11 => tr("Hipervínculo visitado").to_string(),
        k => trf!("Énfasis {}", k - 3),
    };
    Some(match tone {
        0 => base,
        1.. => trf!("{}, más claro {} %", base, tone),
        _ => trf!("{}, más oscuro {} %", base, -tone),
    })
}
/// Colour of a cell of the spectrum: hue across, from light to dark down; the last column is grey.
fn spectrum(column: usize, row: usize) -> u32 {
    let (cols, rows, _) = SPECTRUM;
    let light = 1. - (row as f32 + 1.) / (rows as f32 + 1.);
    let hue = column as f32 / (cols - 1) as f32 * 6.;
    let sat = if column + 1 == cols { 0. } else { 1. };
    let c = (1. - (2. * light - 1.).abs()) * sat;
    let x = c * (1. - (hue % 2. - 1.).abs());
    let (r, g, b) = match hue as u32 {
        0 => (c, x, 0.),
        1 => (x, c, 0.),
        2 => (0., c, x),
        3 => (0., x, c),
        4 => (x, 0., c),
        _ => (c, 0., x),
    };
    let m = light - c / 2.;
    [r, g, b].iter().fold(0, |a, v| a << 8 | ((v + m) * 255.).round() as u32)
}

impl Picker {
    /// What is looked for in its field.
    pub(super) fn field_name(&self) -> &'static str {
        match self.kind {
            Kind::Font => "Fuente",
            Kind::Size => "Tamaño",
            Kind::Color(_) => "Color",
        }
    }
    pub(super) fn is_of_colors(&self) -> bool {
        matches!(self.kind, Kind::Color(_))
    }
    #[cfg(test)]
    pub(super) fn theme_offered(&self) -> Option<[[u32; 6]; 10]> {
        self.theme
    }
    fn fill_rows(&mut self, recent: &[&'static str]) {
        self.rows.clear();
        self.recent = 0;
        match self.kind {
            Kind::Color(_) => {}
            Kind::Size => self.rows.extend(sheet::SIZES.iter().map(|v| Row::Size(*v))),
            Kind::Font => {
                self.waiting = FAMILIES.get().is_none();
                let all = every_font();
                let typed = self.field.text.trim().to_lowercase();
                if self.typed && !typed.is_empty() {
                    let mut v: Vec<(u8, Row)> = all.into_iter().filter_map(|r| match r {
                        Row::Font(f, _) => rank(&f.to_lowercase(), &typed).map(|k| (k, r)),
                        _ => None,
                    }).collect();
                    v.light_sort_by_key(|x| x.0);
                    self.rows.extend(v.into_iter().map(|x| x.1));
                } else {
                    let installed = |f: &str| all.iter().any(|r| matches!(r, Row::Font(x, true) if x.eq_ignore_ascii_case(f)));
                    self.rows.extend(recent.iter().map(|f| Row::Font(f, self.waiting || installed(f))));
                    self.recent = self.rows.len();
                    self.rows.extend(all);
                }
            }
        }
        let text = self.field.text.trim();
        let same = |r: &Row| match r {
            Row::Font(f, _) => f.eq_ignore_ascii_case(text),
            Row::Size(v) => read_size(text) == Some(*v),
        };
        // The current one, in the whole list rather than among the recent.
        self.which = self.rows.iter().skip(self.recent).position(same).map(|i| i + self.recent);
        if self.which.is_none() && self.typed && self.kind == Kind::Font && !self.rows.is_empty() && !text.is_empty() {
            self.which = Some(0);
        }
        self.from = if self.typed { 0 } else { self.which.filter(|i| *i >= MAX_ROWS).map_or(0, |i| i - MAX_ROWS / 2) };
        self.show_chosen();
    }
    fn show_chosen(&mut self) {
        if let Some(i) = self.which {
            self.from = self.from.clamp((i + 1).saturating_sub(MAX_ROWS), i);
        }
        self.from = self.from.min(self.rows.len().saturating_sub(MAX_ROWS));
    }
    pub(super) fn chosen_row(&self) -> Option<usize> {
        self.which
    }
    fn step(&mut self, d: i64) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() as i64 - 1;
        let i = match self.which {
            Some(i) => (i as i64 + d).clamp(0, last),
            None if self.kind == Kind::Size => {
                // From a size between two of the list, to the next one.
                let v = read_size(&self.field.text).unwrap_or(0.);
                let up = self.rows.iter().position(|r| matches!(r, Row::Size(x) if *x > v)).map_or(last, |i| i as i64);
                if d > 0 { up } else { (up - 1).max(0) }
            }
            None => if d > 0 { 0 } else { last },
        } as usize;
        self.which = Some(i);
        self.field = TextField::new(&match self.rows[i] {
            Row::Font(f, _) => f.to_string(),
            Row::Size(v) => size_text(v),
        });
        self.field.all();
        self.show_chosen();
    }
}

impl State {
    /// Where what is open drops down from: below its button.
    pub(super) fn below(&self) -> Option<(f32, f32)> {
        self.open.as_ref().map(|p| (p.at[0], p.at[1] + p.at[3] + 1.))
    }
    /// Whether it drops down from a button that ends with this one.
    pub(super) fn is_under(&self, c: Rect) -> bool {
        self.open.as_ref().is_some_and(|p| p.at[1] == c[1] && (p.at[0] + p.at[2] - c[0] - c[2]).abs() < 0.5)
    }
}
impl App {
    pub(super) fn picker_is_open(&self) -> bool {
        self.picker.open.is_some()
    }
    #[cfg(test)]
    pub(super) fn picker_place(&self) -> Option<Rect> {
        self.picker.open.as_ref().map(|p| p.at)
    }
    /// What the button of a colour puts at once: red letters and a yellow background until another
    /// is picked, as in Office.
    pub(super) fn last_color(&self, fill: bool) -> Option<u32> {
        self.picker.last[fill as usize].unwrap_or(Some(if fill { 0xFFFF00 } else { 0xFF0000 }))
    }
    /// The colour that stands for the last one, and it remembers the one that is asked for.
    pub(super) fn with_last_color(&mut self, a: Action) -> Action {
        match a {
            Action::LastColor(fill) => Action::Color(fill, self.last_color(fill)),
            Action::Color(fill, c) => {
                self.picker.last[fill as usize] = Some(c);
                a
            }
            _ => a,
        }
    }
    /// The button of a colour in a format bar: the drawing puts the last one, and the arrow opens the
    /// others. It takes [`COLOR_BUTTON`].
    pub(super) fn color_button(&mut self, o: &mut Vec<Command>, x: f32, fill: bool, t: &Theme) {
        let last = self.last_color(fill);
        let c = self.checkbox(o, x, 25., false, Action::LastColor(fill), t);
        let m = c[1] + c[3] / 2.;
        self.icon(o, if fill { bar::Icon::Fill(last) } else { bar::Icon::Char(last) }, x + 12.5, m, t.text, t);
        let x = x + 25.;
        self.checkbox(o, x, 13., false, Action::MenuColor(fill), t);
        for (a, b) in [((x + 3.5, m - 1.5), (x + 6.5, m + 1.5)), ((x + 6.5, m + 1.5), (x + 9.5, m - 1.5))] {
            o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1.3, color: t.muted, dash: render::Dash::Solid });
        }
    }
    /// Opens it for the command of a button of the format bar (or a menu entry in its place).
    pub(super) fn pick_for_command(&mut self, a: Action) {
        let (x, y) = self.mouse;
        // There may be two of them: the one that was pressed.
        let pressed = self.areas.iter().rev().find(|z| z.1 == a && inside(z.0, x, y));
        let mut at = pressed.or_else(|| self.areas.iter().find(|z| z.1 == a)).map_or([self.menu_pos.0, self.menu_pos.1, 120., 0.], |z| z.0);
        // Under the whole button, and not under its arrow.
        if let Action::MenuColor(fill) = a {
            if let Some(b) = self.areas.iter().find(|z| z.1 == Action::LastColor(fill) && z.0[1] == at[1] && (z.0[0] + z.0[2] - at[0]).abs() < 1.) {
                at = [b.0[0], at[1], b.0[2] + at[2], at[3]];
            }
        }
        let Some(e) = self.appearance() else { return };
        let (kind, text) = match a {
            Action::FontsMenu => (Kind::Font, e.font),
            Action::MenuSize => (Kind::Size, if e.size > 0. { size_text(e.size) } else { String::new() }),
            Action::MenuColor(fill) => (Kind::Color(fill), if fill { e.fill } else { e.color }.map(color_text).unwrap_or_default()),
            _ => return,
        };
        self.open_picker(kind, Target::Command, at, &text);
    }
    pub(super) fn open_picker(&mut self, kind: Kind, target: Target, at: Rect, text: &str) {
        self.menu = None;
        let mut field = TextField::new(text);
        field.all();
        let theme = if matches!(kind, Kind::Color(_)) { self.theme_swatches(target) } else { None };
        let mut p = Picker { theme, kind, target, at, field, typed: false, rows: vec![], recent: 0, which: None, from: 0, waiting: false, wrong: false, fonts: Fonts::default(), samples: HashMap::new(), pending: false };
        if kind == Kind::Font {
            self.read_families();
        }
        p.fill_rows(&self.recent_fonts());
        self.picker.open = Some(Box::new(p));
    }
    /// What it offers of the theme of the document, plain for what cannot follow it.
    fn theme_swatches(&mut self, target: Target) -> Option<[[u32; 6]; 10]> {
        if target == Target::Preference {
            return None;
        }
        let follows = !matches!(target, Target::Dialog(_)) || self.dialog.as_ref().is_some_and(|d| d.follows_theme());
        match self.view()? {
            View::Word(_) => self.prepare_word().ok()?,
            View::Slides(_) => self.prepare_slides().ok()?,
            _ => {}
        }
        let fonts = &mut self.fonts;
        let v = match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Sheet(v) => v.workbook.styles.theme.swatches(),
            View::Word(v) => v.with_editor_mut(|e| e.theme())?.swatches(),
            View::Slides(v) => {
                let i = v.current;
                v.editor.as_mut()?.chart_theme(i, fonts).ok()?.swatches()
            }
            _ => return None,
        };
        Some(if follows { v } else { v.map(|c| c.map(plain)) })
    }
    /// Starts reading the installed fonts, if nobody has yet.
    fn read_families(&mut self) {
        if FAMILIES.get().is_some() || std::mem::replace(&mut self.picker.loading, true) {
            return;
        }
        let em = self.sender.clone();
        let read = move || {
            FAMILIES.get_or_init(|| render::families().into_iter().map(|f| &*Box::leak(f.into_boxed_str())).collect());
            crate::platform::release_memory();
            em(Event::Fonts);
        };
        self.picker.loading = std::thread::Builder::new().spawn(read).is_ok();
    }
    /// Some font names are still to be drawn in their own font.
    pub(super) fn picker_pending(&self) -> bool {
        self.picker.open.as_ref().is_some_and(|p| p.pending)
    }

    // ---------- Recent ones ----------

    fn recent_fonts(&mut self) -> Vec<&'static str> {
        self.picker.fonts.get_or_insert_with(|| settings::current().value(FONTS_KEY).unwrap_or("").split('|').filter(|f| !f.trim().is_empty()).take(MAX_RECENT_FONTS).map(intern).collect()).clone()
    }
    #[cfg(test)]
    pub(super) fn picker_recent(&mut self) -> Vec<u32> {
        self.recent_colors()
    }
    fn recent_colors(&mut self) -> Vec<u32> {
        self.picker.colors.get_or_insert_with(|| settings::current().value(COLORS_KEY).unwrap_or("").split('|').filter_map(read_color).take(MAX_RECENT_COLORS).collect()).clone()
    }
    fn used_font(&mut self, f: &'static str) {
        let mut v = self.recent_fonts();
        if v.first() == Some(&f) {
            return;
        }
        v.retain(|x| *x != f);
        v.insert(0, f);
        v.truncate(MAX_RECENT_FONTS);
        let s = v.join("|");
        self.picker.fonts = Some(v);
        // Not being able to remember it is no reason to bother.
        let _ = settings::change(|a| a.set(FONTS_KEY, s));
    }
    fn used_color(&mut self, c: u32) {
        let mut v = self.recent_colors();
        // One of the theme is always above.
        if of_theme(c).is_some() || bar::COLORS.contains(&c) || v.first() == Some(&c) {
            return;
        }
        v.retain(|x| *x != c);
        v.insert(0, c);
        v.truncate(MAX_RECENT_COLORS);
        let s = v.iter().map(|c| color_text(*c)).collect::<Vec<_>>().join("|");
        self.picker.colors = Some(v);
        let _ = settings::change(|a| a.set(COLORS_KEY, s));
    }

    // ---------- Choosing ----------

    pub(super) fn picker_op(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::Nothing => {}
            Op::Close => self.picker.open = None,
            Op::Row(i) => {
                let p = self.picker.open.as_ref()?;
                let r = *p.rows.get(i as usize)?;
                return self.pick(r);
            }
            Op::Spectrum => {
                let c = self.areas.iter().find(|z| z.1 == Action::Picker(Op::Spectrum)).map(|z| z.0)?;
                let p = self.picker.open.as_mut()?;
                let cell = |m: f32, n: usize| ((m / SPECTRUM.2) as usize).min(n - 1);
                p.field = TextField::new(&color_text(spectrum(cell(self.mouse.0 - c[0], SPECTRUM.0), cell(self.mouse.1 - c[1], SPECTRUM.1))));
                p.wrong = false;
            }
            Op::Dropper => {
                let p = self.picker.open.take()?;
                self.start_dropper(p.target, matches!(p.kind, Kind::Color(true)));
            }
            Op::Accept => {
                let p = self.picker.open.as_mut()?;
                let text = p.field.text.trim().to_string();
                let r = match p.kind {
                    Kind::Color(fill) => {
                        let Some(c) = read_color(&text) else {
                            p.wrong = true;
                            return None;
                        };
                        self.used_color(c);
                        return self.pick_color(fill, Some(c));
                    }
                    Kind::Size => read_size(&text).map(Row::Size),
                    Kind::Font => match p.which {
                        Some(i) => p.rows.get(i).copied(),
                        // Documents may ask for a font that is not here.
                        None => (!text.is_empty()).then(|| Row::Font(intern(&text.chars().filter(|c| !c.is_control()).take(100).collect::<String>()), false)),
                    },
                };
                match r {
                    Some(r) => return self.pick(r),
                    None => self.picker.open.as_mut()?.wrong = true,
                }
            }
        }
        None
    }
    fn pick(&mut self, r: Row) -> Option<WindowCommand> {
        let p = self.picker.open.take()?;
        if let Row::Font(f, _) = r {
            self.used_font(f);
        }
        let text = match r {
            Row::Font(f, _) => f.to_string(),
            Row::Size(v) => size_text(v),
        };
        match p.target {
            Target::Command => {
                return self.make(match r {
                    Row::Font(f, _) => Action::Font(f),
                    Row::Size(v) => Action::SetSize((v * 10.).round() as u16),
                })
            }
            Target::Dialog(i) => self.dialog_picked(i, &text),
            Target::Side(s, i) => self.side_picked(s, i, &text),
            // Only colours.
            Target::Form(_) | Target::Cells | Target::Page | Target::Paragraph | Target::Outline => {}
            Target::Preference => match r {
                Row::Font(f, _) => self.pick_preference(Some(f), None),
                Row::Size(v) => self.pick_preference(None, Some(v)),
            },
        }
        None
    }
    /// What the dropper took goes where it was to go.
    pub(super) fn take_color(&mut self, target: Target, fill: bool, c: u32) -> Option<WindowCommand> {
        self.used_color(c);
        self.make(color_action(target, fill, Some(c)))
    }
    fn pick_color(&mut self, fill: bool, c: Option<u32>) -> Option<WindowCommand> {
        let p = self.picker.open.take()?;
        self.make(color_action(p.target, fill, c))
    }

    // ---------- Input ----------

    /// Whether a click goes on; one on anything that is not the list closes it.
    pub(super) fn picker_press(&mut self, a: Option<Action>) {
        if !matches!(a, Some(Action::Picker(_) | Action::TextField(FieldId::Picker))) {
            if let Some(Action::Color(_, Some(c)) | Action::Dialog(dialog::Act::Color(_, Some(c))) | Action::WriterLayout(writer_layout::Am::Shade(Some(c)) | writer_layout::Am::PageColor(Some(c)) | writer_layout::Am::More(writer_layout::more_tools::More::Shade(Some(c)))) | Action::Impress(super::impress::Op::Outline(Some(c)))) = a.filter(|_| self.picker.open.is_some()) {
                let of_theme = self.picker.open.iter().filter_map(|p| p.theme).flatten().any(|v| v.contains(&c));
                if !of_theme {
                    self.used_color(c);
                }
            }
            self.picker.open = None;
        }
    }
    pub(super) fn picker_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        let recent = self.recent_fonts_if_open()?;
        let p = self.picker.open.as_mut()?;
        match k {
            Key::Esc => self.picker.open = None,
            Key::Enter | Key::Tab => return Some(self.picker_op(Op::Accept)),
            Key::Up => p.step(-1),
            Key::Down => p.step(1),
            Key::PageUp => p.step(-(MAX_ROWS as i64)),
            Key::PageDown => p.step(MAX_ROWS as i64),
            Key::Char('v') if m.ctrl => return Some(Some(WindowCommand::Paste)),
            _ => {
                let before = p.field.text.clone();
                p.field.key(k, m, text);
                if p.field.text != before {
                    (p.typed, p.wrong) = (true, false);
                    p.fill_rows(&recent);
                }
            }
        }
        Some(None)
    }
    fn recent_fonts_if_open(&mut self) -> Option<Vec<&'static str>> {
        self.picker.open.is_some().then(|| self.recent_fonts())
    }
    pub(super) fn paste_picker(&mut self, s: &str) -> bool {
        let Some(recent) = self.recent_fonts_if_open() else { return false };
        let Some(p) = &mut self.picker.open else { return false };
        p.field.put(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(100).collect::<String>());
        (p.typed, p.wrong) = (true, false);
        p.fill_rows(&recent);
        true
    }
    pub(super) fn picker_wheel(&mut self, dy: f64) -> bool {
        let Some(p) = &mut self.picker.open else { return false };
        p.from = (p.from as i64 + self.wheel.rows(("picker", 0), dy, 3)).clamp(0, p.rows.len().saturating_sub(MAX_ROWS) as i64) as usize;
        true
    }

    // ---------- Drawing ----------

    pub(super) fn paint_picker(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let recent = self.recent_fonts_if_open();
        let Some(mut p) = self.picker.open.take() else { return };
        if p.waiting && FAMILIES.get().is_some() {
            p.fill_rows(&recent.unwrap_or_default());
        }
        // Clicking outside closes it.
        self.areas.push(([0., 0., aw, ah], Action::Picker(Op::Close)));
        match p.kind {
            Kind::Color(fill) => self.paint_colors(o, &p, fill, aw, ah, t),
            _ => self.paint_rows(o, &mut p, aw, ah, t),
        }
        self.picker.open = Some(p);
    }
    fn picker_frame(&mut self, o: &mut Vec<Command>, c: Rect, t: &Theme) {
        o.push(Command::Overlay { x: c[0] + 2., y: c[1] + 3., w: c[2], h: c[3], color: 0, alpha: 0.18 });
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.bar });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        self.areas.push((c, Action::Picker(Op::Nothing)));
    }
    fn picker_field(&mut self, o: &mut Vec<Command>, p: &Picker, c: Rect, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
        o.extend(render::frame(c[0], c[1], c[2], c[3], if p.wrong { 2. } else { 1. }, if p.wrong { self.wrong_color() } else { self.field_edge(t) }));
        let face = self.fonts.find("Carlito", false, false);
        let e = self.paint_field(o, &p.field, [c[0] + 7., c[1] + 1., c[2] - 14., c[3] - 2.], &face, SIZE, t.text, t);
        self.drawn_fields.push((FieldId::Picker, e));
        self.areas.push((c, Action::TextField(FieldId::Picker)));
    }
    fn paint_rows(&mut self, o: &mut Vec<Command>, p: &mut Picker, aw: f32, ah: f32, t: &Theme) {
        let w = if p.kind == Kind::Font { WIDTH.max(p.at[2]).min(aw - 4.) } else { 96f32.max(p.at[2]) };
        let fit = (((ah - FIELD_H - 24.) / ROW_H) as usize).clamp(1, MAX_ROWS);
        let n = p.rows.len().min(fit);
        let status = p.kind == Kind::Font && (p.waiting || p.rows.is_empty());
        let h = FIELD_H + 6. + n as f32 * ROW_H + if status { ROW_H } else { 0. } + 4.;
        let x = p.at[0].min(aw - w - 2.).max(2.);
        // Over its button, so that the field takes its place; higher if it does not fit.
        let y = p.at[1].min(ah - h - 2.).max(2.);
        self.picker_frame(o, [x, y, w, h], t);
        self.picker_field(o, p, [x, y, w, FIELD_H], t);
        let mut yy = y + FIELD_H + 4.;
        let begin = Instant::now();
        p.pending = false;
        p.from = p.from.min(p.rows.len().saturating_sub(n));
        for i in p.from..p.from + n {
            let c = [x + 3., yy, w - 6., ROW_H];
            if inside(c, self.mouse.0, self.mouse.1) || p.which == Some(i) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if p.which == Some(i) { t.active_header } else { t.over } });
            }
            match p.rows[i] {
                Row::Size(v) => {
                    self.raw_label(o, &size_text(v), x + 12., yy + ROW_H / 2., SIZE, t.text, false);
                }
                Row::Font(f, installed) => {
                    let color = if installed { t.text } else { t.muted };
                    if installed && !p.waiting && !p.samples.contains_key(f) {
                        if begin.elapsed() < SAMPLE_TIME {
                            let s = sample(&mut p.fonts, f);
                            p.samples.insert(f, s);
                        } else {
                            p.pending = true;
                        }
                    }
                    let note = if installed { "" } else { "no instalada" };
                    let wn = if installed { 0. } else { self.width(note, 12., false) + 12. };
                    match p.samples.get(f).cloned().flatten() {
                        Some(shape) => {
                            let size = SIZE + 1.;
                            access::text(f, c[0] + 9., yy + ROW_H / 2., shape.width * size, size, self.areas.len());
                            o.push(Command::Clip { x: c[0], y: c[1], w: c[2] - 8., h: c[3] });
                            o.push(Command::Text { x: c[0] + 9., y: yy + ROW_H / 2. + 5., size, color, shape, rotation: 0. });
                            o.push(Command::EndClip);
                        }
                        None => self.raw_clipped(o, f, c[0] + 9., yy + ROW_H / 2., c[2] - 18. - wn, SIZE, color),
                    }
                    if !installed {
                        self.label(o, note, c[0] + c[2] - wn, yy + ROW_H / 2., 12., t.muted, false);
                    }
                }
            }
            access::row(c, p.which == Some(i));
            self.areas.push((c, Action::Picker(Op::Row(i as u16))));
            yy += ROW_H;
            if p.recent > 0 && i + 1 == p.recent {
                o.push(Command::Rect { x: x + 6., y: yy - 0.5, w: w - 12., h: 1. / self.e, color: t.muted });
            }
        }
        if status {
            self.label(o, if p.waiting { "Leyendo las letras instaladas…" } else { "Ninguna instalada se llama así" }, x + 12., yy + ROW_H / 2., 12., t.muted, false);
        }
        if p.rows.len() > n {
            let track = n as f32 * ROW_H;
            let g = (track * n as f32 / p.rows.len() as f32).max(14.);
            let k = p.from as f32 / (p.rows.len() - n) as f32;
            o.push(Command::Rect { x: x + w - 6., y: y + FIELD_H + 4. + (track - g) * k, w: 3., h: g, color: t.muted });
        }
    }
    fn paint_colors(&mut self, o: &mut Vec<Command>, p: &Picker, fill: bool, aw: f32, ah: f32, t: &Theme) {
        let recent = self.recent_colors();
        let own = if recent.is_empty() { 0. } else { 28. };
        let spectrum_h = SPECTRUM.1 as f32 * SPECTRUM.2;
        let drops = self.can_drop(p.target);
        let below = drops || p.target == Target::Outline;
        let themed = if p.theme.is_some() { THEME_H } else { 0. };
        let (w, h) = (234., 26. + 10. + themed + 4. * 22. + own + 6. + spectrum_h + 10. + FIELD_H + 8. + if below { 30. } else { 0. });
        // In a low window, without the spectrum: any colour can still be written.
        let spectrum_h = if h > ah - 4. { 0. } else { spectrum_h };
        let h = if spectrum_h == 0. { h - SPECTRUM.1 as f32 * SPECTRUM.2 - 10. } else { h };
        let x = p.at[0].min(aw - w - 4.).max(2.);
        let y = (p.at[1] + p.at[3] + 1.).min(ah - h - 2.).max(2.);
        self.picker_frame(o, [x, y, w, h], t);
        let none = match p.target {
            Target::Command if fill => "Sin relleno",
            Target::Command => "Automático",
            Target::Outline => "Sin contorno",
            _ => "Sin color",
        };
        self.button(o, none, x + 5., y + 5., 26., color_action(p.target, fill, None), t);
        let mut yy = y + 36.;
        if let Some(v) = &p.theme {
            // Its name goes where the title is while the mouse is on one.
            let mut title = tr("Colores del tema").to_string();
            let edge = |over: bool| if over { t.accent } else { t.line };
            for (c, tones) in v.iter().enumerate() {
                let sx = x + 8. + c as f32 * 22.;
                // The tones of a colour go together, under it.
                let at = |r: usize| if r == 0 { [sx, yy + 20., 19., 19.] } else { [sx, yy + 43. + (r - 1) as f32 * 15., 19., 15.] };
                for (r, k) in tones.iter().enumerate() {
                    let q = at(r);
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: plain(*k) });
                    self.areas.push((q, color_action(p.target, fill, Some(*k))));
                }
                let q = at(0);
                o.extend(render::frame(q[0], q[1], q[2], q[3], 1., edge(false)));
                let q = [sx, yy + 43., 19., 75.];
                o.extend(render::frame(q[0], q[1], q[2], q[3], 1., edge(false)));
                if let Some(r) = (0..tones.len()).find(|r| inside(at(*r), self.mouse.0, self.mouse.1)) {
                    let q = at(r);
                    o.extend(render::frame(q[0], q[1], q[2], q[3], 2., edge(true)));
                    title = theme_name(tones[r]).unwrap_or_else(|| color_text(tones[r]));
                }
            }
            self.raw_clipped(o, &title, x + 8., yy + 8., w - 16., 13., t.muted);
            yy += themed;
        }
        let mut swatch = |s: &mut App, k: u32, sx: f32, sy: f32| {
            let q = [sx, sy, 19., 19.];
            let over = inside(q, s.mouse.0, s.mouse.1);
            o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: k });
            o.extend(render::frame(q[0], q[1], q[2], q[3], if over { 2. } else { 1. }, if over { t.accent } else { t.line }));
            s.areas.push((q, color_action(p.target, fill, Some(k))));
        };
        for (i, k) in bar::COLORS.iter().enumerate() {
            swatch(self, *k, x + 8. + (i % 10) as f32 * 22., yy + (i / 10) as f32 * 22.);
        }
        yy += 4. * 22.;
        for (i, k) in recent.iter().enumerate() {
            swatch(self, *k, x + 8. + i as f32 * 22., yy + 5.);
        }
        yy += own + 6.;
        let sx = x + 9.;
        for r in 0..if spectrum_h > 0. { SPECTRUM.1 } else { 0 } {
            for c in 0..SPECTRUM.0 {
                o.push(Command::Rect { x: sx + c as f32 * SPECTRUM.2, y: yy + r as f32 * SPECTRUM.2, w: SPECTRUM.2, h: SPECTRUM.2, color: spectrum(c, r) });
            }
        }
        if spectrum_h > 0. {
            self.areas.push(([sx, yy, SPECTRUM.0 as f32 * SPECTRUM.2, spectrum_h], Action::Picker(Op::Spectrum)));
            yy += spectrum_h + 10.;
        }
        let q = [x + 8., yy, 28., FIELD_H];
        match read_color(&p.field.text) {
            Some(k) => o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: k }),
            None => o.push(Command::Line { x0: q[0], y0: q[1] + q[3], x1: q[0] + q[2], y1: q[1], thickness: 1.2, color: 0xD03030, dash: render::Dash::Solid }),
        }
        o.extend(render::frame(q[0], q[1], q[2], q[3], 1., t.line));
        let bw = self.width("Aplicar", SIZE, false) + 20.;
        self.picker_field(o, p, [x + 42., yy, (w - 54. - bw).max(40.), FIELD_H], t);
        self.button(o, "Aplicar", x + w - bw - 6., yy, FIELD_H, Action::Picker(Op::Accept), t);
        if p.target == Target::Outline {
            self.button(o, "Línea…", x + 5., yy + 32., 26., Action::Impress(super::impress::Op::Drawing(super::impress::OpD::Tool(super::impress::DrawCmd::LineDialog))), t);
        }
        if drops {
            let side = if p.target == Target::Outline { self.width("Línea…", SIZE, false) + 30. } else { 5. };
            self.button(o, "Cuentagotas", x + side, yy + 32., 26., Action::Picker(Op::Dropper), t);
        }
    }
}
fn color_action(target: Target, fill: bool, c: Option<u32>) -> Action {
    match target {
        Target::Dialog(i) => Action::Dialog(dialog::Act::Color(i, c)),
        Target::Side(s, i) => Action::Side(SideAct::In(s, dialog::Act::Color(i, c))),
        Target::Form(i) => Action::WriterLayout(writer_layout::Am::Color(i, c)),
        Target::Cells => Action::WriterLayout(writer_layout::Am::Shade(c)),
        Target::Page => Action::WriterLayout(writer_layout::Am::PageColor(c)),
        Target::Paragraph => Action::WriterLayout(writer_layout::Am::More(writer_layout::more_tools::More::Shade(c))),
        Target::Outline => Action::Impress(super::impress::Op::Outline(c)),
        Target::Command | Target::Preference => Action::Color(fill, c),
    }
}
/// A font's name drawn with the font itself; `None` if it has no letters for it (symbols).
fn sample(fonts: &mut Fonts, name: &str) -> Option<Arc<render::Shape>> {
    let face = fonts.exact(name)?;
    let s: String = name.chars().take(60).collect();
    let shape = fonts.shape_text(&face, &s);
    (shape.width > 0. && shape.faces.len() == 1 && shape.glyphs.iter().all(|g| g.id != 0)).then_some(shape)
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c.to_lowercase().next().unwrap()), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    /// Opens the list of fonts, with the installed ones read.
    fn fonts(b: &mut Bench) {
        b.action(Action::FontsMenu);
        while FAMILIES.get().is_none() {
            b.wait_event();
        }
        b.paint();
    }
    fn current(b: &mut Bench) -> (String, f32, Option<u32>) {
        let e = b.app.appearance().unwrap();
        (e.font, e.size, e.color)
    }

    #[test]
    fn sizes_and_colors_as_text() {
        assert_eq!((read_size("13,5"), read_size(" 7.25 pt "), read_size("0"), read_size("2000"), read_size("x")), (Some(13.5), Some(7.3), None, None, None));
        for (s, c) in [("#1a2B3c", Some(0x1A2B3C)), ("1A2B3C", Some(0x1A2B3C)), ("#f80", Some(0xFF8800)), ("10, 20, 30", Some(0x0A141E)), ("10;20;300", None), ("", None), ("#12", None), ("rojo", None)] {
            assert_eq!(read_color(s), c, "{s}");
        }
        assert_eq!((spectrum(0, 5), spectrum(35, 5)), (0xFF0000, 0x808080));
        assert_eq!((rank("noto sans arabic", "noto s"), rank("noto sans arabic", "sans"), rank("noto sans arabic", "rab no"), rank("arial", "z")), (Some(0), Some(1), Some(2), None));
    }
    #[test]
    fn fonts_searched_while_typing() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        fonts(&mut b);
        let p = b.app.picker.open.as_ref().unwrap();
        let every = render::families().len();
        assert!(p.rows.len() >= every, "all the installed ones");
        assert!(matches!(p.rows[p.which.unwrap()], Row::Font("Calibri", true)), "the current one is chosen");
        // Only what is in view is drawn.
        assert!(b.app.areas.iter().filter(|z| matches!(z.1, Action::Picker(Op::Row(_)))).count() <= MAX_ROWS);
        write(&mut b, "calad");
        b.key(Key::Enter, false);
        assert!(b.app.picker.open.is_none());
        assert_eq!(current(&mut b).0, "Caladea");
        // One that is not installed is accepted as typed.
        fonts(&mut b);
        write(&mut b, "Fuente Inventada");
        assert!(b.app.picker.open.as_ref().unwrap().rows.is_empty());
        b.key(Key::Enter, false);
        assert_eq!(current(&mut b).0, "Fuente Inventada");
        // The last ones used come first.
        fonts(&mut b);
        let p = b.app.picker.open.as_ref().unwrap();
        assert_eq!((p.recent, p.rows[0], p.rows[1]), (2, Row::Font("Fuente Inventada", false), Row::Font("Caladea", true)));
        b.action(Action::Picker(Op::Row(1)));
        assert_eq!(current(&mut b).0, "Caladea");
        fonts(&mut b);
        b.key(Key::Esc, false);
        assert!(b.app.picker.open.is_none() && current(&mut b).0 == "Caladea");
    }
    #[test]
    fn with_a_list_open_another_button_works_at_once() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        let mut press = |a: Action| {
            b.action(a);
            (b.app.picker.open.is_some(), b.app.menu.is_some(), b.app.appearance().unwrap().bold)
        };
        assert_eq!(press(Action::MenuColor(false)), (true, false, false));
        assert_eq!(press(Action::Bold), (false, false, true));
        // From one list to another, and its own button closes it.
        assert_eq!(press(Action::MenuColor(false)), (true, false, true));
        assert_eq!(press(Action::LineSpacingMenu), (false, true, true));
        assert_eq!(press(Action::MenuColor(false)), (true, false, true));
        assert_eq!(press(Action::MenuColor(false)), (false, false, true));
        assert_eq!(press(Action::LineSpacingMenu), (false, true, true));
        assert_eq!(press(Action::LineSpacingMenu), (false, false, true));
    }
    #[test]
    fn any_size_and_color() {
        let mut b = Bench::new();
        for a in [Action::NewDocument, Action::New] {
            b.app.make(a);
            b.paint();
            b.action(Action::MenuSize);
            write(&mut b, "13,5");
            b.key(Key::Enter, false);
            assert_eq!(current(&mut b).1, 13.5);
            b.action(Action::MenuSize);
            b.key(Key::Down, false);
            b.key(Key::Enter, false);
            assert_eq!(current(&mut b).1, 14.);
            b.action(Action::MenuSize);
            write(&mut b, "nada");
            b.key(Key::Enter, false);
            assert!(b.app.picker.open.as_ref().is_some_and(|p| p.wrong), "it stays open");
            b.key(Key::Esc, false);
            b.action(Action::MenuColor(false));
            write(&mut b, "18,52,86");
            b.key(Key::Enter, false);
            assert_eq!(current(&mut b).2, Some(0x123456));
        }
        // Kept among the recent ones, also after pasting it.
        b.action(Action::MenuColor(false));
        b.app.paste("#ABCDEF\n");
        b.action(Action::Picker(Op::Accept));
        assert_eq!(b.app.picker.colors.as_deref(), Some(&[0xABCDEF, 0x123456][..]));
        b.action(Action::MenuColor(false));
        b.action(Action::Color(false, Some(0x123456)));
        assert_eq!(current(&mut b).2, Some(0x123456));
        b.action(Action::MenuColor(false));
        b.action(Action::Picker(Op::Spectrum));
        assert!(read_color(&b.app.picker.open.as_ref().unwrap().field.text).is_some());
    }
}
