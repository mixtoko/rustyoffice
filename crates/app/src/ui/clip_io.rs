//! What copying hands the clipboard besides text (HTML tables, PNG images, shapes), made only
//! when another program asks, and pasting that takes the best format the place understands:
//! tables into RustyCalc cells, shapes and images onto slides, images into documents.
use super::paste_look::Took;
use super::writer_clip::for_others;
use super::*;
use crate::clip::{self, Render, Source};
use render::{Canvas, Command, Painter};

/// Copied cells: the HTML table is written when someone asks for it.
pub(super) struct Cells(pub ::spreadsheet::clip_table::Table);
impl Render for Cells {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::HTML]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        (mime == clip::HTML).then(|| self.0.html().into_bytes())
    }
}
/// The same of many cells, which are looked for then in the workbook as it was.
pub(super) struct CellsLater(pub Arc<::spreadsheet::Workbook>, pub usize, pub ::spreadsheet::Range);
impl Render for CellsLater {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::HTML]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        let h = self.0.sheets.get(self.1).filter(|_| mime == clip::HTML)?;
        Some(::spreadsheet::clip_table::Table::copy(&self.0, h, self.2).html().into_bytes())
    }
}
/// Copied text of a document, as HTML and RTF with its tables.
pub(super) struct Prose(pub document::edit::Excerpt);
impl Render for Prose {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::HTML, clip::RTF]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        match mime {
            _ if self.0.is_empty() => None,
            clip::HTML => Some(self.0.html().into_bytes()),
            clip::RTF => Some(self.0.rtf().into_bytes()),
            _ => None,
        }
    }
}
/// A picture copied as it is, and as PNG for programs that only take that.
pub(super) struct Image(pub Arc<Vec<u8>>);
impl Image {
    fn mime(&self) -> Option<&'static str> {
        Some(match render::image_size(&self.0)?.2 {
            "png" => clip::PNG,
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => return None,
        })
    }
}
impl Render for Image {
    fn formats(&self) -> Vec<&'static str> {
        let mut v = vec![clip::PNG];
        v.extend(self.mime().filter(|m| *m != clip::PNG));
        v
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        if mime == clip::PNG {
            clip::to_png(&self.0)
        } else {
            (self.mime() == Some(mime)).then(|| self.0.to_vec())
        }
    }
}
/// Something drawn (shapes, a chart): painted into a PNG when it is asked for.
pub(crate) struct Picture {
    pub commands: Vec<Command>,
    /// What to paint, in the units of the commands.
    pub area: [f32; 4],
    /// How many of those units go in an inch.
    pub ppi: f32,
}
impl Render for Picture {
    fn formats(&self) -> Vec<&'static str> {
        vec![clip::PNG]
    }
    fn render(&self, mime: &str) -> Option<Vec<u8>> {
        (mime == clip::PNG).then(|| paint_png(&self.commands, self.area, self.ppi)).flatten()
    }
}

/// Paints commands at twice their size (sharp on today's screens, 4096 pixels at most a side)
/// with their transparency.
pub(crate) fn paint_png(commands: &[Command], area: [f32; 4], ppi: f32) -> Option<Vec<u8>> {
    let [x, y, w, h] = area;
    if !(w > 0. && h > 0. && w.is_finite() && h.is_finite()) {
        return None;
    }
    let k = 2f32.min(4096. / w).min(4096. / h);
    let (pw, ph) = (((w * k).ceil() as usize).max(1), ((h * k).ceil() as usize).max(1));
    let mut painter = Painter::default();
    let mut paint = |background: u32| {
        let mut px = vec![background; pw * ph];
        let mut c = Canvas::new(&mut px, pw, ph);
        painter.paint(&mut c, commands, k, -x * k, -y * k);
        px
    };
    let (black, white) = (paint(0), paint(0xFFFFFF));
    clip::png_from_two_backgrounds(&black, &white, pw, ph).map(|b| clip::with_resolution(b, ppi * k))
}

/// A small picture of what is drawn, on white, for a preview of at most `room`: with twice its points and no more.
pub(crate) fn paint_preview(commands: &[Command], area: [f32; 4], room: (f32, f32)) -> Option<Vec<u8>> {
    let [x, y, w, h] = area;
    if !(w > 0. && h > 0. && w.is_finite() && h.is_finite()) {
        return None;
    }
    let k = 2. * (room.0 / w).min(room.1 / h);
    let (pw, ph) = (((w * k).ceil() as usize).clamp(1, 4096), ((h * k).ceil() as usize).clamp(1, 4096));
    let mut px = vec![0xFFFFFF; pw * ph];
    Painter::default().paint(&mut Canvas::new(&mut px, pw, ph), commands, k, -x * k, -y * k);
    clip::png_from_two_backgrounds(&px, &px, pw, ph)
}

/// The text looks like an address or a file, as programs that copy an image often add.
fn just_a_link(t: &str) -> bool {
    let t = t.trim();
    !t.contains(char::is_whitespace) && (t.contains("://") || t.starts_with("data:") || t.starts_with('/'))
}

impl App {
    /// The formats of the last copy besides text, taken by the window with the text.
    pub fn take_extra(&mut self) -> Option<Arc<dyn Render>> {
        self.outgoing.take()
    }
    pub(super) fn offer(&mut self, r: impl Render + 'static) {
        self.outgoing = Some(Arc::new(r));
    }
    /// Nothing over the document and no field or cell being typed in: a paste goes to the
    /// grid, the slide or the page.
    fn pastes_on_document(&mut self) -> bool {
        self.nothing_over() && self.focus.is_none() && self.sheet_name.is_none() && !self.is_editing() && !self.writes_in_shape() && self.common_field().is_none()
    }
    /// Whatever another program put there, a bug reading it never ends the program.
    pub(super) fn paste_guarded(&mut self, c: &mut dyn Source) {
        let objects = |a: &App| if let Some(View::Sheet(v)) = a.view() { v.sheet().map_or(0, |h| h.objects.len()) } else { 0 };
        let before = objects(self);
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.paste_from_unguarded(c))).is_err() {
            self.notify(crate::lang::tr("No se ha podido hacer"));
        }
        if std::mem::take(&mut self.paste_lacks) {
            self.notify("Ocupa demasiado para llevarlo entero a otra ventana");
        }
        // What goes in a cell scrolled out of sight is seen when it is pasted.
        if objects(self) > before {
            if let Some(v) = self.sheet_view() {
                let (cell, body) = (v.selection().map(|s| v.bbox(::spreadsheet::Range::single(s.1 .0, s.1 .1))), v.cells_area());
                if let (Some(k), Some(false)) = (v.selected, cell.map(|c| inside(body, c[0] + 1., c[1] + 1.))) {
                    v.reveal_object(k);
                }
            }
        }
    }
    fn paste_from_unguarded(&mut self, c: &mut dyn Source) {
        if std::mem::take(&mut self.shared.as_sheet) {
            return self.paste_as_sheet(c);
        }
        if std::mem::take(&mut self.shared.as_picture) {
            return self.paste_as_picture(c);
        }
        if let Some(s) = self.shared.special.take() {
            return if matches!(self.view(), Some(View::Word(_))) { self.paste_special_in_text(s, c) } else { self.paste_special(s, c) };
        }
        let mut text = c.text();
        // Only a page, without its text beside it. A sheet takes it as it is, and with a picture that is what was copied.
        if text.is_none() && !matches!(self.view(), Some(View::Sheet(_))) && ![clip::SHAPES].iter().chain(&clip::IMAGES).any(|m| c.has(m)) {
            text = c.html_as_text();
        }
        if self.pastes_on_document() {
            // The slide behind the outline is not seen: what is copied goes to the lines.
            if let Some(s) = text.as_deref().filter(|s| !s.trim().is_empty() && self.in_outline()) {
                self.values_only = false;
                return self.outline_paste(s);
            }
            let done = match self.view() {
                Some(View::Sheet(_)) => self.paste_cells_from(text.as_deref(), c),
                Some(View::Slides(_)) => self.paste_shapes_from(text.as_deref(), c),
                Some(View::Word(v)) if v.slides.is_none() => self.paste_picture_from(text.as_deref(), c),
                _ => false,
            };
            if done {
                return;
            }
        }
        if self.paste_letters(text.as_deref(), c) || self.paste_prose(text.as_deref(), c) || self.paste_in_shape_with_look(text.as_deref(), c) {
            return;
        }
        match text {
            Some(s) => {
                let h = if self.wants_html() { c.html().or_else(|| c.rtf_as_html()) } else { None };
                if h.is_some() {
                    self.pasting.took = Some(Took::Page);
                }
                self.paste_with(&s, h);
            }
            None => match c.image() {
                Some(b) => self.paste_image(b),
                // Something of ours that has no place here.
                None if c.has(clip::SHAPES) && !self.paste_lacks && self.nothing_over() && self.focus.is_none() => self.notify("Lo copiado no se puede pegar aquí"),
                None => {}
            },
        }
    }
    /// An image where the text is only its address, or no text at all.
    fn paste_picture_from(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        // What a document gave goes whole in another one.
        if matches!(self.view(), Some(View::Word(_))) && (text.is_none() || !self.values_only) && c.has(clip::SHAPES) && c.read(clip::SHAPES).is_some_and(|b| self.paste_writer(&b, text.is_some())) {
            self.values_only = false;
            return true;
        }
        // Shapes of ours go as they look, not as the text in them (which "without format" gives).
        // A table of a slide is one in a document too, and not a picture of it.
        let table = |c: &mut dyn Source| text.is_some() && c.has(clip::HTML);
        let shapes = !self.values_only && c.has(clip::SHAPES) && !(matches!(self.view(), Some(View::Word(_))) && table(c));
        if !shapes && !text.is_none_or(just_a_link) {
            return false;
        }
        let here = matches!(self.view(), Some(View::Word(_) | View::Sheet(_)));
        if shapes && here && c.read(clip::SHAPES).and_then(for_others).is_some_and(|b| self.paste_loose(b, true)) {
            return true;
        }
        self.pasting.took = None;
        match c.image() {
            Some(b) => {
                self.values_only = false;
                self.paste_image(b);
                true
            }
            None => false,
        }
    }
    /// Objects, charts or shapes copied in any of the programs, in a document or a sheet.
    fn paste_loose(&mut self, b: Vec<u8>, any: bool) -> bool {
        if any && self.paste_object(&b) || self.paste_picks(&b) {
            return true;
        }
        let b = self.looking(b);
        self.paste_chart(&b) || self.paste_sheet_drawing(&b) || any && self.paste_drawing(&b)
    }
    /// Shapes copied in RustyImpress or RustyDraw, as shapes in the line of the text. False if some
    /// of them cannot be: then they go as a picture, whole.
    fn paste_drawing(&mut self, b: &[u8]) -> bool {
        use document::edit::NewGraphic;
        if !matches!(self.view(), Some(View::Word(_))) {
            return false;
        }
        let Some(q) = clip::guarded(|| presentation::edit::Editor::clip_as_drawing(b).ok()) else { return false };
        if self.prepare_word().is_err() {
            return false;
        }
        let Some(room) = self.tabs.get(self.current).and_then(|p| if let View::Word(v) = &p.view { Some(v.editor()?.room_in_line(v.selection().ok()?.1)) } else { None }).map(|r| r.map(|v| (v * 12700.) as i64)) else { return false };
        let Some(d) = clip::guarded(|| odf::slides::to_writer::for_writer(&q, room[0], room[1]).ok()) else { return false };
        let pictures = d.pictures.into_iter().map(|p| (p.data, p.ext, p.kind)).collect();
        let g = NewGraphic { graphic: &d.graphic, name: &d.name, description: d.description.as_deref(), size: (d.width, d.height), pictures, charts: d.charts, names: odf::slides::to_writer::NAME };
        self.edit_word(|e, s| e.insert_graphic(s, &g));
        true
    }
    /// A table from another program (spreadsheet, web page, RustyWriter) goes into cells with
    /// its values and format; what was copied here keeps its own way (formulas, paste special).
    fn paste_cells_from(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        let id = self.tabs.get(self.current).map(|p| p.id);
        let clean = |s: &str| s.replace("\r\n", "\n").trim_end().to_string();
        if let Some(t) = text {
            if self.internal.as_ref().is_some_and(|x| Some(x.0) == id && clean(&x.1.text) == clean(t)) {
                return false;
            }
        }
        // Pictures of a text with nothing written: the page only says that there are some.
        if text.is_none() && c.has(clip::SHAPES) {
            return self.paste_picture_from(None, c);
        }
        if !c.has(clip::HTML) {
            // Copied from a slide, a chart has some text to tell it apart.
            if text.is_some() && !self.values_only && c.has(clip::SHAPES) {
                return c.read(clip::SHAPES).and_then(for_others).is_some_and(|b| self.paste_loose(b, false));
            }
            return text.is_none() && self.paste_picture_from(None, c);
        }
        if let Some(v) = if self.values_only { None } else { super::prose::only_equations(c) } {
            if self.can_edit() {
                self.put_equation_boxes(&v);
            }
            return true;
        }
        let Some(t) = c.html().and_then(|h| clip::guarded(|| ::spreadsheet::clip_table::read_html_page(&h))) else { return false };
        self.pasting.took = Some(Took::Fixed);
        let values = std::mem::take(&mut self.values_only) || self.takes_look_here();
        if !self.can_edit() {
            return true;
        }
        let Some((_, _, a)) = self.active() else { return true };
        // A page too big for the sheet does not take its first table with it.
        let first = if t.fits(a) { None } else { c.html().and_then(|h| clip::guarded(|| ::spreadsheet::clip_table::read_html(&h))) };
        let cut = t.cut || first.as_ref().is_some_and(|f| f.rows.len() < t.rows.len());
        let pictures = t.pictures;
        let t = first.unwrap_or(t);
        let cells = t.rows.iter().map(|r| r.len() as u64).sum::<u64>().saturating_mul(5);
        self.internal = None;
        self.edit_group_apart(cells, move |e, l, i| e.paste_table(l, i, a, &t, !values), move |app, r| {
            if let Some(v) = app.sheet_view() {
                v.choose_pasted(r);
            }
            app.grow_columns(&[r]);
            if cut {
                app.notify("Lo copiado no cabe en la hoja: se ha pegado solo una parte");
            } else if pictures {
                app.notify(super::calc_more::NO_PICTURES);
            }
        });
        self.mark();
        true
    }
    /// Shapes copied in another RustyImpress or RustyDraw window keep being shapes; an image
    /// becomes a picture on the slide.
    pub(super) fn paste_shapes_from(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        let Some(v) = self.slides() else { return false };
        // Shapes with nothing to say in a text go in the slide.
        if v.notes_field.is_some() || v.text.is_some() && !text.is_some_and(super::impress::clip::only_shapes) {
            return false;
        }
        if let (Some(t), Some(r)) = (text, v.copied_text()) {
            if r.trim_end() == t.replace("\r\n", "\n").trim_end() {
                return false;
            }
        }
        if c.has(clip::SHAPES) {
            if let Some(b) = c.read(clip::SHAPES).and_then(for_others) {
                if self.paste_object(&b) {
                    return true;
                }
                let b = self.looking(b);
                if self.paste_foreign_shapes(&b) {
                    return true;
                }
                self.pasting.took = None;
            }
        }
        // In a box of its size, as one made here.
        if let Some([f]) = if self.values_only || text.is_none() || !c.has(clip::HTML) { None } else { super::prose::only_equations(c) }.as_deref() {
            if self.can_edit() && self.prepare_slides().is_ok() && self.slides().and_then(|v| v.editor.as_ref().map(|e| e.takes_equations(v.current))) == Some(true) {
                self.put_slide_equation(super::equation::Of::New, f);
                return true;
            }
        }
        self.paste_table_on_slide(text, c) || self.paste_picture_from(text, c)
    }
    /// Cells copied from a spreadsheet are a table on the slide, not lines with tabs. When there
    /// is more than the table (a piece of a web page) nothing is left out: it goes as text.
    pub(super) fn paste_table_on_slide(&mut self, text: Option<&str>, c: &mut dyn Source) -> bool {
        use presentation::edit::{NewCell, MAX_TABLE, ROW_HEIGHT};
        let Some(text) = text.filter(|t| t.contains('\t')) else { return false };
        if !c.has(clip::HTML) || !self.can_edit() {
            return false;
        }
        let Some(html) = c.html() else { return false };
        let Some(t) = clip::guarded(|| ::spreadsheet::clip_table::read_html(&html)) else { return false };
        let mut cells: Vec<Vec<NewCell>> = t
            .rows
            .into_iter()
            .map(|r| {
                r.into_iter()
                    .map(|c| {
                        let Some(c) = c else { return NewCell::default() };
                        use ::spreadsheet::styles::HAlign::{Center, Left, Right};
                        let align = match c.look.align {
                            Some(Left) => "l",
                            Some(Center) => "ctr",
                            Some(Right) => "r",
                            _ if c.number.is_some() => "r",
                            _ => "l",
                        };
                        NewCell { text: c.text, bold: c.look.bold, italic: c.look.italic, color: c.look.color, fill: c.look.fill, align, span: (1, 1) }
                    })
                    .collect()
            })
            .collect();
        let bare = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        let all: String = cells.iter().flatten().map(|c| bare(&c.text)).collect();
        if cells.len() > MAX_TABLE.0 || cells.iter().any(|r| r.len() > MAX_TABLE.1) || all != bare(text) {
            return false;
        }
        merge_as_in(&html, &mut cells);
        let high = ROW_HEIGHT * cells.len() as f32;
        self.with_slides(|v, l| {
            v.leave_text();
            v.ensure(l);
            // As wide as the place where it goes, so that its columns are right for it.
            let width = v.object_place(None).map(|p| p.1[2]);
            v.insert_object(l, super::impress::placing::Fit::Width(high), |e, i, _| e.insert_cells_in(i, &cells, width))
        }).is_some()
    }

    /// Ctrl+C on a chart or picture of a sheet: the picture as it is, or the chart drawn.
    pub(super) fn copy_sheet_object(&mut self, cut: bool) -> Option<Option<WindowCommand>> {
        if let Some(r) = self.copy_picks(cut) {
            return Some(r);
        }
        if self.chart_in_sheet() {
            self.copy_sheet_chart()?;
            if cut {
                self.sheet_cmd(Action::RemoveObject);
            }
            return Some(Some(WindowCommand::Copy(String::new())));
        }
        let v = self.sheet_view()?;
        let i = v.selected?;
        let picture = match &v.sheet()?.objects.get(i)?.content {
            ::spreadsheet::Content::Image(d) => Some(d.data.clone()),
            _ => None,
        };
        match picture {
            Some(d) => self.offer(Image(d)),
            None if self.copy_sheet_shape(i, cut) => {}
            None => {
                self.notify("Este objeto no se puede copiar");
                return Some(None);
            }
        }
        if cut {
            self.sheet_cmd(Action::RemoveObject);
        }
        Some(Some(WindowCommand::Copy(String::new())))
    }
}

/// Merges the cells of a table as the page that it comes from says.
fn merge_as_in(html: &str, cells: &mut [Vec<presentation::edit::NewCell>]) {
    use document::html::{HtmlBlock, Merge};
    let Some(v) = clip::guarded(|| Some(document::html::read(html))) else { return };
    let Some(rows) = v.into_iter().find_map(|b| if let HtmlBlock::Table(rows, _) = b { Some(rows) } else { None }) else { return };
    let merge = |r: usize, c: usize| rows.get(r).and_then(|r| r.get(c)).map_or(Merge::Alone, |c| c.merge);
    for r in 0..cells.len() {
        for c in 0..cells[r].len() {
            let Merge::First(wide, below) = merge(r, c) else { continue };
            let high = if below { 1 + (r + 1..cells.len()).take_while(|k| merge(*k, c) == Merge::Up(wide)).count() } else { 1 };
            let wide = wide.min(presentation::edit::MAX_TABLE.1 as u16);
            // Never over something that says something.
            let covered = (r..r + high).flat_map(|i| (c..c + wide as usize).map(move |j| (i, j))).filter(|p| *p != (r, c));
            if covered.into_iter().all(|(i, j)| cells.get(i).and_then(|r| r.get(j)).is_none_or(|x| x.text.is_empty())) {
                cells[r][c].span = (high, wide as usize);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;
    use crate::clip::{Memory, Offer, Ready};

    fn copy(b: &mut Bench) -> Arc<Offer> {
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
        Offer::new(s, b.app.take_extra())
    }
    fn sheet() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        b.paint();
        b
    }
    fn type_in(b: &mut Bench, t: &str) {
        for c in t.chars() {
            if c == '\n' {
                b.app.key(Key::Enter, Mods::default(), None);
            } else if c == '\t' {
                b.app.key(Key::Tab, Mods::default(), None);
            } else {
                b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
            }
        }
    }
    fn cell(b: &mut Bench, f: u32, c: u32) -> String {
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        let h = v.sheet().unwrap();
        v.workbook.visible(&h, f, c)
    }
    fn png() -> Vec<u8> {
        clip::encode_png(&image::RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255]))).unwrap()
    }

    #[test]
    fn a_table_of_a_page_keeps_its_merged_cells_on_a_slide() {
        let html = "<table><tr><th colspan=\"2\">Quarter</th><th rowspan=\"2\">Total</th></tr><tr><td>Jan</td><td>Feb</td></tr><tr><td>1</td><td>2</td><td>3</td></tr></table>";
        let paste = |html: &str, text: &str| {
            let mut b = Bench::new();
            b.app.new_presentation();
            b.app.prepare_slides().unwrap();
            b.paint();
            b.app.paste_from(&mut Memory(Some(Offer::new(text.into(), Some(Arc::new(Ready(clip::HTML, Arc::new(html.as_bytes().to_vec()))))))));
            b.paint();
            let v = b.app.slides().unwrap();
            let t = v.shapes().into_iter().find(|f| !f.cells.is_empty()).expect("a table");
            let seen = t.cells.iter().map(|c| (c.row, c.col, c.rows, c.cols)).collect::<Vec<_>>();
            b.app.make(Action::Undo);
            b.paint();
            assert!(b.app.slides().unwrap().shapes().iter().all(|f| f.cells.is_empty()), "one step");
            seen
        };
        assert_eq!(paste(html, "Quarter\t\tTotal\nJan\tFeb\t\n1\t2\t3\n"), [(0, 0, 1, 2), (0, 2, 2, 1), (1, 0, 1, 1), (1, 1, 1, 1), (2, 0, 1, 1), (2, 1, 1, 1), (2, 2, 1, 1)]);
        // What a page says that it takes, and is not there.
        let v = paste("<table><tr><td rowspan=60000 colspan=30>a</td></tr><tr><td>b</td></tr></table>", "a\tb\n");
        assert!(v.iter().map(|c| c.2 * c.3).sum::<usize>() <= 4000, "{v:?}");
    }
    #[test]
    fn cells_are_a_table_on_a_slide() {
        let mut b = sheet();
        type_in(&mut b, "Zona\t2,5\n");
        b.app.key(Key::Home, Mods::default(), None);
        type_in(&mut b, "Norte\t3\n");
        b.app.make(Action::All);
        let o = copy(&mut b);
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        b.app.paste_from(&mut Memory(Some(o)));
        b.paint();
        let Some(View::Slides(v)) = b.app.view() else { panic!() };
        let t = v.shapes().iter().find(|f| !f.cells.is_empty()).expect("a table");
        assert_eq!(t.cells.len(), 4);
        assert!(v.text.is_none());
    }
    #[test]
    fn cells_go_out_as_text_and_an_html_table() {
        let mut b = sheet();
        type_in(&mut b, "uno\t2,5\n");
        b.app.key(Key::Home, Mods::default(), None);
        type_in(&mut b, "alto\t3\n");
        b.app.make(Action::All);
        let o = copy(&mut b);
        assert_eq!(o.text, "uno\t2,5\nalto\t3\n");
        assert_eq!(o.formats().collect::<Vec<_>>(), [clip::HTML]);
        let h = o.html().unwrap();
        assert!(h.contains("<td>uno</td><td sdval=\"2.5\" x:num=\"2.5\" style=\"text-align:right;\">2,5</td>"), "{h}");
    }

    #[test]
    fn an_html_table_from_another_program_becomes_cells() {
        let mut b = sheet();
        let html = "<table><tr><td><b>Mes</b></td><td sdval=\"1234.5\">1.234,50</td></tr><tr><td>abril</td><td style=\"color:#FF0000\">7</td></tr></table>";
        let mut m = Memory(Some(Offer::new("Mes\t1.234,50\nabril\t7".into(), Some(Arc::new(Ready(clip::HTML, Arc::new(html.as_bytes().to_vec())))))));
        b.app.paste_from(&mut m);
        assert_eq!((cell(&mut b, 0, 0), cell(&mut b, 0, 1), cell(&mut b, 1, 1)), ("Mes".into(), "1.234,50".into(), "7".into()));
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        let h = v.sheet().unwrap();
        let e = v.workbook.styles.style(h.style(0, 0));
        assert!(v.workbook.styles.font(e).bold);
        assert_eq!(v.workbook.styles.font(v.workbook.styles.style(h.style(1, 1))).color, Some(0xFF0000));
        // Copied here, it pastes as before (formulas and all), not from the HTML.
        b.app.make(Action::All);
        let o = copy(&mut b);
        b.app.key(Key::Down, Mods::default(), None);
        let mut m = Memory(Some(o));
        b.app.paste_from(&mut m);
        assert!(b.app.internal.is_some(), "own copy kept for paste special");
        // Text without a table still goes in by tabs.
        let mut t = Memory(Some(Offer::text("a\tb")));
        b.app.paste_from(&mut t);
    }

    /// Nothing was pasted, and nothing was said.
    #[test]
    fn a_page_without_its_text_beside_it() {
        let page = || Memory(Some(Offer::new(String::new(), Some(Arc::new(Ready(clip::HTML, Arc::new(b"<p>and <b>bold</b></p>".to_vec())))))));
        let mut b = Bench::new();
        b.app.new_document();
        b.paint();
        b.app.paste_from(&mut page());
        b.paint();
        let k = b.app.current;
        let Some(View::Word(v)) = b.app.tabs.get_mut(k).map(|p| &mut p.view) else { panic!() };
        let saved = v.editor_mut().unwrap().bytes().unwrap();
        let x = String::from_utf8(ooxml::Package::from_bytes(saved).unwrap().part("word/document.xml").unwrap()).unwrap();
        assert!(x.contains("and ") && x.contains("<w:b "), "{x}");
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.paint();
        b.app.paste_from(&mut page());
        b.paint();
        let t = b.app.slides().unwrap().current_text_view().unwrap().clone();
        assert_eq!(t.checkpoints.iter().filter(|h| h.letter.bold).map(|h| h.log.clone()).collect::<String>(), "bold");
    }
    #[test]
    fn a_chart_is_copied_as_a_picture() {
        let mut b = sheet();
        type_in(&mut b, "1\n2\n3\n");
        b.app.key(Key::Up, Mods::default(), None);
        b.app.make(Action::Chart(0));
        b.paint();
        let o = copy(&mut b);
        assert!(o.text.is_empty());
        let p = o.get(clip::PNG).expect("drawn when asked");
        let im = image::load_from_memory(&p).unwrap();
        assert!(im.width() > 100 && im.height() > 50, "{}x{}", im.width(), im.height());
        // An image pasted into a sheet with no text.
        let mut m = Memory(Some(Offer::new(String::new(), Some(Arc::new(Ready(clip::PNG, Arc::new(png())))))));
        b.app.key(Key::Esc, Mods::default(), None);
        let v = b.app.sheet_view().unwrap();
        v.selected = None;
        let before = v.workbook.sheets[v.idx].objects.len();
        b.app.paste_from(&mut m);
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        assert_eq!(v.workbook.sheets[v.idx].objects.len(), before + 1);
    }

    #[test]
    fn writer_copies_tables_as_html_and_takes_images_without_text() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.paste_with("x", Some("<p>antes</p><table><tr><td>a</td><td>b</td></tr></table><p>después</p>".into()));
        b.paint();
        b.app.make(Action::All);
        let o = copy(&mut b);
        let h = o.html().unwrap();
        assert!(h.contains("<table") && h.contains("<td><p>a</p></td><td><p>b</p></td>"), "{h}");
        let mut m = Memory(Some(Offer::new("https://example.com/a.png".into(), Some(Arc::new(Ready(clip::PNG, Arc::new(png())))))));
        b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
        b.app.paste_from(&mut m);
        let bytes = b.app.tabs[b.app.current].bytes().unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("media/") || bytes.windows(4).any(|w| w == b"\x89PNG"), "the image went in");
    }

    #[test]
    fn a_page_too_big_for_a_sheet_leaves_its_first_table() {
        let page = format!("<table><tr><td>a</td><td>2</td></tr></table>{}<table><tr>{}</tr></table>", "<p>x</p>".repeat(1_000), "<td>y</td>".repeat(1_500));
        let mut b = sheet();
        b.app.paste_from(&mut Memory(Some(Offer::new("a\t2".into(), Some(Arc::new(Ready(clip::HTML, Arc::new(page.into_bytes()))))))));
        b.paint();
        assert_eq!([cell(&mut b, 0, 0), cell(&mut b, 0, 1), cell(&mut b, 1, 0)], ["a", "2", ""]);
    }

    #[test]
    fn a_table_of_a_document_just_opened_goes_into_cells() {
        let rows: String = (1..=120).map(|i| format!("<tr><td>Item {i}</td><td>1.441,39 €</td><td>28/12/2026</td></tr>")).collect();
        let html = format!("<p>List</p><table><thead><tr><th>Name</th><th>Price</th><th>Day</th></tr></thead><tbody>{rows}</tbody></table>");
        let d = testdir::TempDir::new("table-just-opened");
        let f = d.join("list.html");
        std::fs::write(&f, html).unwrap();
        let mut w = Bench::new();
        w.app.open(f);
        w.wait();
        w.paint();
        w.app.make(Action::All);
        let o = copy(&mut w);
        // The titles that come again on each page are not one more row, and each row is a line.
        let lines: Vec<&str> = o.text.trim_end().lines().collect();
        assert_eq!(lines.len(), 122, "{:?}", &lines[..5]);
        assert_eq!((lines[0], lines[1], lines[121]), ("List", "Name\tPrice\tDay", "Item 120\t1.441,39 €\t28/12/2026"));
        let mut b = sheet();
        b.app.paste_from(&mut Memory(Some(o)));
        b.paint();
        let v: Vec<String> = (0..3).map(|c| cell(&mut b, 121, c)).collect();
        assert_eq!(v[0], "Item 120", "{v:?}");
        // Dates and amounts are seen, not `####`.
        let Some(View::Sheet(v)) = b.app.view() else { panic!() };
        let h = v.sheet().unwrap();
        assert!(h.width.size(2) > h.width.size(9), "{} {}", h.width.size(2), h.width.size(9));
    }

    #[test]
    fn cells_from_rustycalc_become_a_table_in_rustywriter() {
        let mut c = sheet();
        type_in(&mut c, "uno\t2,5\n");
        c.app.key(Key::Home, Mods::default(), None);
        type_in(&mut c, "alto\t3\n");
        c.app.make(Action::All);
        let o = copy(&mut c);
        let mut w = Bench::new();
        w.app.make(Action::NewDocument);
        w.paint();
        w.app.paste_from(&mut Memory(Some(o)));
        w.paint();
        let bytes = w.app.tabs[w.app.current].bytes().unwrap();
        let mut p = ooxml::Package::from_bytes(bytes).unwrap();
        let x = String::from_utf8(p.part("word/document.xml").unwrap()).unwrap();
        assert_eq!(x.matches("<w:tr").count(), 2, "{x}");
        assert_eq!(x.matches("<w:tc>").count() + x.matches("<w:tc ").count(), 4, "{x}");
        assert!(x.contains(">2,5<") && x.contains(">alto<"));
    }

    #[test]
    fn a_picture_chosen_in_rustywriter_is_copied_as_a_picture() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        b.app.paste_image(png());
        b.paint();
        let c = {
            let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
            let o = v.pages[0].objects[0].bbox;
            v.to_screen(0, o)
        };
        let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        b.app.move_to(x, y);
        b.app.press(x, y, Mods::default(), 1);
        b.app.release(x, y);
        b.paint();
        assert!(b.app.object_selected());
        let o = copy(&mut b);
        assert!(o.text.is_empty());
        assert_eq!(o.get(clip::PNG).as_deref(), Some(&png()));
        // Cutting takes it out of the document.
        let Some(WindowCommand::Copy(_)) = b.app.make(Action::Cut) else { panic!("nothing cut") };
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        assert!(v.pages[0].objects.is_empty());
    }

    /// A clipboard whose reader breaks, as a parser bug would.
    struct Broken;
    impl Source for Broken {
        fn text(&mut self) -> Option<String> {
            Some("a\tb".into())
        }
        fn has(&mut self, _: &str) -> bool {
            true
        }
        fn read(&mut self, _: &str) -> Option<Vec<u8>> {
            panic!("a parser bug")
        }
    }

    #[test]
    fn hostile_pastes_never_end_the_program() {
        let mut b = sheet();
        // The 79 bytes that used to panic in the table reader.
        let html = "<style>/* <table> */ .x{}</style><table><tr><td class=x>a</td></tr></table>";
        b.app.paste_from(&mut Memory(Some(Offer::new("a".into(), Some(Arc::new(Ready(clip::HTML, Arc::new(html.as_bytes().to_vec()))))))));
        assert_eq!(cell(&mut b, 0, 0), "a");
        // Whatever breaks while reading, the paste is given up and the window lives on.
        for mut v in [sheet(), deck_bench(), {
            let mut w = Bench::new();
            w.app.make(Action::NewDocument);
            w
        }] {
            v.app.paste_from(&mut Broken);
            v.paint();
        }
    }
    /// What is left out of a page is said.
    #[test]
    fn a_page_that_does_not_fit() {
        let paste = |more: &str| {
            let mut b = sheet();
            let html = format!("<table><tr><td>a</td></tr></table>{more}<table><tr>{}</tr></table>", "<td>y</td>".repeat(1_500));
            b.app.paste_from(&mut Memory(Some(Offer::new("a".into(), Some(Arc::new(Ready(clip::HTML, Arc::new(html.into_bytes()))))))));
            b.wait();
            assert_eq!(cell(&mut b, 0, 0), "a");
            b.app.tabs[b.app.current].note.clone().unwrap_or_default()
        };
        assert!(!paste("").contains("solo una parte"));
        assert!(paste(&"<p>x</p>".repeat(1_000)).contains("solo una parte"));
    }
    fn deck_bench() -> Bench {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        b
    }

    #[test]
    fn pictures_keep_their_transparency() {
        let c = vec![Command::Rect { x: 1., y: 1., w: 2., h: 2., color: 0xFF0000 }];
        let p = paint_png(&c, [0., 0., 4., 4.], 96.).unwrap();
        let im = image::load_from_memory(&p).unwrap().into_rgba8();
        assert_eq!(im.dimensions(), (8, 8));
        assert_eq!(im.get_pixel(0, 0).0[3], 0, "around the shape there is nothing");
        assert_eq!(im.get_pixel(4, 4).0, [255, 0, 0, 255]);
        assert!(paint_png(&c, [0., 0., 0., 4.], 96.).is_none());
        assert!(just_a_link("https://a.es/x.png") && !just_a_link("dos palabras"));
    }
}
