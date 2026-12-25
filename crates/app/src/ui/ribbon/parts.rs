//! What the menus have together and the ribbon has apart, each in its button: the margins, the
//! orientation and the size of the paper, the indents and spaces of the paragraph with their
//! values in view, the steps of a mail merge, the functions by their kind and the designs.
use super::*;
use crate::ui::dialog::{Act, Open};
use crate::ui::mail_merge::{Oc, What};
use crate::ui::measures;
use crate::ui::writer_layout::Am;
use document::edit::ParaChange;
use ooxml::paper::Page;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Part {
    // Of the page.
    Margins,
    Turned,
    Paper,
    Columns,
    /// How much a sheet shrinks to fit in the pages.
    Fit,
    /// A measure of the paragraph: the list of usual ones, and one of them.
    Measure(Side),
    Set(Side, i16),
    /// The assistant with the functions of a kind.
    Functions(u8),
    // Of a mail merge.
    Recipients,
    Fields,
    Record(i8),
    Preview,
    Finish,
    Generate(What),
    /// One of the designs of a presentation, by its place.
    Design(u8),
    /// The usual sizes of a slide, and one of them.
    SlideSizes,
    SlideSize(u8),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Side {
    Left,
    Right,
    Before,
    After,
}
pub(in crate::ui) const fn part(p: Part) -> Action {
    Action::Ribbon(Op::Part(p))
}
/// The menus that are here in parts. Each of their orders is in some button; a test says so.
pub(super) const IN_PARTS: [Action; 3] = [Action::PageMenu, Action::Writer(writer::Extra::ColumnsMenu), Action::WriterLayout(Am::ReferencesMenu)];

impl Side {
    /// The usual ones, in points.
    fn usual(self) -> Vec<f32> {
        match self {
            Side::Before | Side::After => vec![0., 3., 6., 8., 10., 12., 18., 24., 30.],
            _ if measures::unit() == crate::settings::Units::Inches => [0., 0.25, 0.5, 0.75, 1., 1.5, 2.].map(|v| v * 72.).into(),
            _ => [0., 0.5, 1., 1.25, 1.5, 2., 2.5, 3., 4., 5.].map(|v| v * 72. / 2.54).into(),
        }
    }
    fn shown(self, v: f32) -> String {
        match self {
            Side::Before | Side::After => crate::regional::decimal(format!("{} pt", (v * 10.).round() / 10.)),
            _ => format!("{} {}", measures::show(v), measures::unit().symbol()),
        }
    }
    pub(super) fn name(self) -> &'static str {
        crate::lang::tr(match self {
            Side::Left => "Sangría izquierda",
            Side::Right => "Sangría derecha",
            Side::Before => "Espacio antes",
            Side::After => "Espacio después",
        })
    }
}

impl App {
    pub(super) fn part_op(&mut self, p: Part) -> Option<WindowCommand> {
        let (x, y) = self.menu_pos;
        let entry = |on: bool, s: String, p: Part| op(format!("{}{s}", if on { "✓ " } else { bar::NO_MARK }), "", part(p));
        match p {
            Part::Margins | Part::Turned | Part::Paper | Part::Columns | Part::Fit => {
                let mine = |a: &Action| match a {
                    Action::Page(Page::Margins(_)) => p == Part::Margins,
                    Action::Page(Page::Rotated(_)) => p == Part::Turned,
                    Action::Page(Page::Paper(_)) => p == Part::Paper,
                    Action::WriterLayout(Am::Columns(_) | Am::ColumnsDialog | Am::ColumnLine) => p == Part::Columns,
                    Action::Page(Page::Fit(_) | Page::Gridlines(_)) => p == Part::Fit,
                    _ => false,
                };
                let mut v: Vec<Choice> = self.page_options().into_iter().filter(|c| c.order.as_ref().is_some_and(mine)).collect();
                if v.is_empty() {
                    return None;
                }
                if p == Part::Margins || p == Part::Paper {
                    let own = if matches!(self.view(), Some(View::Sheet(_))) { Action::Dialog(Act::Open(Open::SheetPaper)) } else { Action::WriterLayout(Am::PageFormat) };
                    v.extend([rule(), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", own)]);
                }
                self.open_menu(x, y, v);
            }
            Part::Measure(s) => {
                let now = self.measure_now(s);
                let is = |v: f32| now.is_some_and(|n| (n - v).abs() < 0.2);
                let mut v: Vec<Choice> = s.usual().into_iter().map(|v| entry(is(v), s.shown(v), Part::Set(s, (v * 20.).round() as i16))).collect();
                v.extend([rule(), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", Action::Writer(writer::Extra::Paragraph))]);
                self.open_menu(x, y, v);
            }
            Part::Set(s, v) => {
                let v = Some(v as f32 / 20.);
                let mut c = ParaChange::default();
                match s {
                    Side::Left => c.left = v,
                    Side::Right => c.right = v,
                    Side::Before => c.before = v,
                    Side::After => c.after = v,
                }
                self.edit_word(|e, s| e.paragraph_format(s, &c, None));
            }
            Part::Functions(k) => self.open_functions_of(k as usize),
            Part::Recipients => {
                let r = self.merge_cmd(Oc::Open);
                return if r.is_some() || self.merge.is_none() { r } else { self.merge_cmd(Oc::Choose) };
            }
            // Without data yet, the panel says what has to be done first.
            Part::Fields => {
                if self.merge_origin().is_none() {
                    return self.merge_cmd(Oc::Open);
                }
                let v = self.merge_names().into_iter().take(200).enumerate().map(|(i, s)| op(s, "", Action::MailMerge(Oc::Insert(i as u16)))).collect();
                self.open_menu(x, y, v);
            }
            Part::Preview | Part::Record(_) | Part::Generate(_) => {
                if self.merge_origin().is_none() {
                    return self.merge_cmd(Oc::Open);
                }
                return self.merge_cmd(match p {
                    Part::Record(d) => Oc::Record(d),
                    Part::Generate(q) => Oc::Generate(q),
                    _ => Oc::Preview,
                });
            }
            Part::Finish => {
                let v = [("Documento", What::Document), ("PDF…", What::Pdf), ("PDF por registro…", What::Folder), ("Borradores de correo…", What::Mail)];
                self.open_menu(x, y, v.into_iter().map(|(s, q)| op(s, "", part(Part::Generate(q)))).collect());
            }
            Part::Design(i) => self.use_design(i as usize),
            Part::SlideSizes => {
                let (now, names) = self.slide_sizes();
                let mut v: Vec<Choice> = names.into_iter().enumerate().map(|(i, s)| entry(now == i, crate::lang::tr(s).to_string(), Part::SlideSize(i as u8))).collect();
                v.extend([rule(), op(format!("{}{}", bar::NO_MARK, crate::lang::tr("Personalizar…")), "", menus::table::ribbon::SLIDE_PROPERTIES)]);
                self.open_menu(x, y, v);
            }
            Part::SlideSize(i) => self.put_slide_size(i as usize),
        }
        None
    }
    fn measure_now(&self, s: Side) -> Option<f32> {
        let Some(View::Word(v)) = self.view() else { return None };
        let at = v.current_selection()?.1.p;
        v.with_editor(|e| e.paragraph(at).map(|p| [p.prop.left, p.prop.right, p.prop.before, p.prop.after][s as usize])).flatten()
    }
    /// What the box of a measure says.
    pub(super) fn measure_text(&self, s: Side) -> String {
        self.measure_now(s).map_or(String::new(), |v| s.shown(v))
    }
}
/// It opens a list under it.
pub(super) fn drops(p: Part) -> bool {
    matches!(p, Part::Margins | Part::Turned | Part::Paper | Part::Columns | Part::Fit | Part::Measure(_) | Part::Fields | Part::Finish | Part::SlideSizes)
}
