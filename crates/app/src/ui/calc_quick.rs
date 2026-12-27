//! Orders of RustyCalc that other spreadsheets have at hand and do one thing at once, without a
//! dialog: to turn the text, to merge by rows, to clear all, and the borders drawn the most.
use super::calc_more::{order, More};
use super::*;
use ::spreadsheet::merging::Keep;
use ::spreadsheet::styles::Stroke;
use ::spreadsheet::{quick, BorderSide, Range, Restyle};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Quick {
    /// Degrees, 255 for the letters one under another, 0 to leave it straight.
    Turn(i16),
    /// All the selected cells as one, or those of each row.
    Merge { rows: bool },
    MergeNow { rows: bool, joined: bool },
    Unmerge,
    ClearAll,
    ClearNotes,
    ClearLinks,
    /// Texts that say a number become numbers.
    ToNumbers,
    /// What to do with them, from the sign beside the cell; and leaving them without it.
    AsText,
    KeepTexts,
    /// The cells can be written, or not, when the sheet is protected.
    Lock,
    /// Goes to the next comment of the book, or to the one before.
    Comment(bool),
}

/// The list of borders, with the number that [`Action::Borders`] has for each.
pub(super) const BORDERS: [(&str, u8); 10] = [
    ("Borde inferior", 2),
    ("Borde superior", 3),
    ("Borde izquierdo", FIRST_BORDER),
    ("Borde derecho", 6),
    ("Sin bordes", 4),
    ("Todos los bordes", 0),
    ("Borde exterior", 1),
    ("Borde exterior grueso", 7),
    ("Borde inferior doble", 8),
    ("Borde superior e inferior", 9),
];
/// From this one on they are of [`App::more_borders`].
pub(super) const FIRST_BORDER: u8 = 5;

impl App {
    pub(super) fn quick(&mut self, q: Quick) {
        if let Quick::Comment(next) = q {
            return self.go_to_comment(next);
        }
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let v = self.ranges();
        let cells = self.cells_in(&v);
        match q {
            Quick::Turn(g) => {
                let Some((_, _, (f, c))) = self.active() else { return };
                let now = self.sheet_view().and_then(|v| Some(v.workbook.styles.style(v.sheet()?.style(f, c)).rotation)).unwrap_or(0);
                // Again, back to straight.
                let g = if g == now { 0 } else { g };
                self.stylize(move |_, _, _| vec![Restyle::Rotation(g)]);
            }
            Quick::Merge { rows } => {
                if self.several() {
                    return;
                }
                let Some((_, r, _)) = self.active() else { return };
                let lose = self.sheet_view().is_some_and(|v| v.chosen_sheets().iter().any(|i| v.workbook.sheets.get(*i).is_some_and(|h| quick::would_lose(&v.workbook, h, r, rows))));
                if lose {
                    let now = |joined| order(More::Quick(Quick::MergeNow { rows, joined }));
                    self.prompt = Some(file::Prompt {
                        de: Some(self.tabs[self.current].id),
                        text: "Varias de esas celdas tienen datos".into(),
                        detail: if rows { "Al combinarlas queda una sola celda en cada fila." } else { "Al combinarlas queda una sola celda." }.into(),
                        buttons: vec![("Dejar solo el primero", now(false)), ("Juntar los textos", now(true)), ("Cancelar", Action::Cancelled)],
                    });
                    return;
                }
                self.quick(Quick::MergeNow { rows, joined: false });
            }
            Quick::MergeNow { rows, joined } => {
                let Some((_, r, _)) = self.active() else { return };
                let keep = if joined { Keep::Joined } else { Keep::First };
                self.edit_group_apart(cells, move |e, l, i| e.merge_plain(l, i, r, rows, keep), |_, _| ());
            }
            Quick::Unmerge => {
                self.edit_group_apart(cells, move |e, l, i| e.unmerge(l, i, &v), |app, n| {
                    if n == 0 {
                        app.notify("No hay celdas combinadas en la selección");
                    }
                });
            }
            Quick::ClearAll => {
                self.edit_group_apart(cells, move |e, l, i| e.clear_all(l, i, &v), |_, _| ());
            }
            Quick::ClearNotes => {
                self.edit_group_apart(cells, move |e, l, i| e.clear_notes(l, i, &v), |_, _| ());
            }
            Quick::Comment(_) => {}
            Quick::ToNumbers => {
                self.edit_group_apart(cells, move |e, l, i| e.texts_to_numbers(l, i, &v), |app, n| match n {
                    0 => app.notify("No hay textos que digan un número en la selección"),
                    1 => app.notify("1 texto convertido en número"),
                    n => app.notify(trf!("{} textos convertidos en números", n)),
                });
            }
            Quick::AsText => {
                let Some(b) = self.areas.iter().find(|z| z.1 == order(More::Quick(Quick::AsText))).map(|z| z.0) else { return };
                let entry = |s, q| op(s, "", order(More::Quick(q)));
                self.open_menu(b[0], b[1] + b[3] + 1., vec![op("Número guardado como texto", "", Action::MenuOff).only_if(false), rule(), entry("Convertir en número", Quick::ToNumbers), entry("Dejarlo como texto", Quick::KeepTexts)]);
            }
            Quick::KeepTexts => {
                self.edit_group_apart(cells, move |e, l, i| e.keep_text_numbers(l, i, &v), |_, _| ());
            }
            Quick::Lock => {
                let on = !self.locked_here();
                self.stylize(move |_, _, _| vec![Restyle::Locked(on)]);
            }
            Quick::ClearLinks => {
                self.edit_group_apart(cells, move |e, l, i| e.clear_links(l, i, &v), |app, n| {
                    if n == 0 {
                        app.notify("No hay hipervínculos en la selección");
                    }
                });
            }
        }
    }
    /// Whether the active cell cannot be written when the sheet is protected.
    pub(super) fn locked_here(&mut self) -> bool {
        let Some((_, _, (f, c))) = self.active() else { return true };
        self.sheet_view().and_then(|v| Some(!v.workbook.styles.style(v.sheet()?.style(f, c)).unlocked)).unwrap_or(true)
    }
    /// The sign beside the active cell, if it has a number kept as a text.
    pub(super) fn paint_text_number(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if self.menu.is_some() || self.dialog.is_some() || self.filter.is_some() || self.prompt.is_some() || self.is_editing() {
            return;
        }
        let Some(View::Sheet(v)) = self.view() else { return };
        let (Some(h), Some((_, (f, c)))) = (v.sheet(), v.selection()) else { return };
        if !h.cell(f, c).is_some_and(|x| v.workbook.number_as_text(&h, f, x)) {
            return;
        }
        let (b, body) = (v.bbox(h.merged_at(f, c).unwrap_or(Range::single(f, c))), v.cells_area());
        let s = b[3].clamp(14., 20.);
        // On its left, where nothing else goes, unless it is the first one there.
        let x = if b[0] - s - 2. >= body[0] { b[0] - s - 2. } else { b[0] + b[2] + 3. };
        let q = [x, b[1] + (b[3] - s) / 2., s, s];
        if q[0] < body[0] || q[1] < body[1] - 2. || q[0] + s > body[0] + body[2] || q[1] + s > body[1] + body[3] {
            return;
        }
        o.push(Command::Rect { x: q[0], y: q[1], w: s, h: s, color: t.field });
        o.extend(render::frame(q[0], q[1], s, s, 1., if inside(q, self.mouse.0, self.mouse.1) { t.accent } else { t.line }));
        let (cx, cy) = (q[0] + s / 2., q[1] + s / 2.);
        o.push(Command::Rect { x: cx - 1., y: cy - s * 0.28, w: 2., h: s * 0.34, color: 0xC77700 });
        o.push(Command::Rect { x: cx - 1., y: cy + s * 0.16, w: 2., h: 2., color: 0xC77700 });
        self.areas.push((q, order(More::Quick(Quick::AsText))));
    }
    /// Chooses the next cell with a comment, by rows and then in the sheets that follow; after the last, the first.
    fn go_to_comment(&mut self, next: bool) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let Some((_, _, at)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let (n, own) = (v.workbook.sheets.len(), v.idx);
        let found = (0..=n).find_map(|k| {
            let i = if next { (own + k) % n } else { (own + n - k % n) % n };
            let h = v.workbook.sheets.get(i).filter(|h| !h.hidden)?;
            use std::ops::Bound::*;
            let p = match (k, next) {
                (0, true) => h.comments.range((Excluded(at), Unbounded)).next(),
                (0, false) => h.comments.range(..at).next_back(),
                (_, true) => h.comments.first_key_value(),
                (_, false) => h.comments.last_key_value(),
            };
            Some((i, *p?.0))
        });
        let Some((i, (f, c))) = found else { return self.notify("El libro no tiene comentarios") };
        if i != own {
            self.make(Action::Sheet(i));
        }
        if let Some(v) = self.sheet_view() {
            v.choose_pasted(Range::single(f, c));
        }
    }
    /// The borders of [`BORDERS`] that are only of some sides, or thicker.
    pub(super) fn more_borders(&mut self, k: u8) {
        use BorderSide::*;
        let v = self.ranges();
        self.stylize(move |n, f, c| {
            let r: Range = v[n];
            let (left, right, up, down) = (c == r.c0, c == r.c1, f == r.f0, f == r.f1);
            let sides: &[(BorderSide, bool, Stroke)] = match k {
                FIRST_BORDER => &[(Left, left, Stroke::Thin)],
                6 => &[(Right, right, Stroke::Thin)],
                7 => &[(Left, left, Stroke::Medium), (Right, right, Stroke::Medium), (Up, up, Stroke::Medium), (Down, down, Stroke::Medium)],
                8 => &[(Down, down, Stroke::Double)],
                9 => &[(Up, up, Stroke::Thin), (Down, down, Stroke::Thin)],
                _ => &[],
            };
            sides.iter().filter(|s| s.1).map(|s| Restyle::Border(s.0, Some((s.2, 0)))).collect()
        });
    }
    /// An address that has just been typed leads there. Undoing it once leaves the text alone.
    pub(super) fn link_typed(&mut self, sheet: usize, at: (u32, u32), text: &str) {
        let Some(to) = quick::address(text) else { return };
        let fits = self.sheet_view().is_some_and(|v| {
            let l = &v.workbook;
            !l.csv && l.sheets.get(sheet).is_some_and(|h| h.link(at.0, at.1).is_none() && !h.forbids(::spreadsheet::protection::Permission::InsertHyperlinks))
        });
        if fits {
            self.edit_group(|e, l, i| e.link(l, i, at, Some(to.clone()), None));
        }
    }
}
