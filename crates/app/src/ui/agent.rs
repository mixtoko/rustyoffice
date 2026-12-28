//! A page as a picture, for who looks at a document without a window (`mcp`). It is what a PDF of it would
//! have: the same pages, from the same place.
use super::paper::{Origin, Target};
use super::*;
use crate::sheet_view::pages::SheetPages;
use layout::PageList;

/// Paints page `n`, from 1, of `file` in the PNG `output`, with `size` pixels on its longest side. Of a
/// workbook, a page of a sheet or only of a part of it. Returns how many pages there are and the size.
pub fn picture_of(file: &Path, output: &Path, n: usize, sheet: Option<&str>, range: Option<&str>, size: f32) -> Result<(usize, u32, u32), String> {
    let (mut app, _rx) = crate::opened(file)?;
    let job = app.basic_job(Target::File(output.into())).ok_or("No se ha podido abrir")?;
    let of_sheets;
    let pages: &dyn PageList = match &job.origin {
        Origin::Pages(..) if sheet.or(range).is_some() => return Err("sheet and range are only for workbooks.".into()),
        Origin::Pages(p, _) => &**p,
        Origin::Workbook { workbook, edited, .. } => {
            let only = range.map(crate::mcp::range).transpose()?;
            let i = crate::mcp::sheet(workbook, sheet)?;
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut l = workbook.clone();
            if only.is_some() {
                // Not as it would be printed: what is asked for whole, as far as it can be read.
                let p = &mut std::sync::Arc::make_mut(&mut l.sheets[i]).print;
                *p = spreadsheet::Print { paper: PART, gridlines: p.gridlines, headings: p.headings, without: p.without, ..Default::default() };
            }
            of_sheets = SheetPages::new(l, *edited, &[i], &name, &AtomicBool::new(false), only);
            &of_sheets
        }
    };
    let all = pages.len();
    if n == 0 || n > all {
        return Err(if all == 0 { "There is nothing to see there.".into() } else { format!("There is no such page: the last one is {all}.") });
    }
    let page = pages.page(n - 1).ok_or("There is nothing to see there.")?;
    let mut painter = render::canvas::Painter::default();
    let mut paint = |[x, y, width, height]: [f32; 4], size: f32| {
        let k = size / width.max(height).max(1.);
        let (w, h) = (((width * k).round() as u32).max(1), ((height * k).round() as u32).max(1));
        let mut px = vec![WHITE; w as usize * h as usize];
        painter.paint(&mut Canvas::new(&mut px, w as usize, h as usize), &page.commands, k, -x * k, -y * k);
        (px, w, h, k)
    };
    let mut part = [0., 0., page.width, page.height];
    if range.is_some() {
        let (px, w, _, k) = paint(part, 700.);
        part = inked(&px, w as usize, k).unwrap_or(part);
    }
    let (px, w, h, _) = paint(part, size);
    let b = render::image_write::png(&render::canvas::rgb8(&px), w, h, image::ExtendedColorType::Rgb8).ok_or("There is no memory for that picture.")?;
    std::fs::write(output, b).map_err(|e| e.to_string())?;
    Ok((all, w, h))
}

use super::impress::placing::Fit;
use super::pictures::Picture;

/// A document that an agent changes, without a window: the editors that the window has, and its way of saving.
pub(crate) struct Open {
    app: App,
    /// What the pictures that it may use are called here.
    pictures: Vec<(String, PathBuf)>,
    _events: std::sync::mpsc::Receiver<Event>,
}
/// A shape: its id, its text and the cells (row, column, text) if it is a table.
pub(crate) type Shape = (u32, Option<u32>, Vec<(usize, usize, u32)>);

/// If it is not known whether it is signed, it could be, and saving would take the signatures away.
fn known(app: &App) -> Result<(), String> {
    if app.signatures_pending() {
        return Err("It has taken too long to know whether the document is signed. Nothing has been changed. Try again.".into());
    }
    Ok(())
}
impl Open {
    pub fn new(file: &Path, pictures: Vec<(String, PathBuf)>) -> Result<Open, String> {
        let (mut app, rx) = crate::opened(file)?;
        crate::wait_signatures(&mut app, &rx);
        known(&app)?;
        let mut o = Open { app, pictures, _events: rx };
        o.ready()?;
        Ok(o)
    }
    /// A blank one: `workbook`, `slides` or `text`.
    pub fn blank(kind: &str) -> Result<Open, String> {
        crate::settings::keep_in_memory();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        let mut app = App::fresh(Arc::new(move |e| drop(tx.lock().map(|t| t.send(e)))), false);
        app.unseen = true;
        match kind {
            "workbook" => app.new_workbook(),
            "slides" => app.new_presentation(),
            _ => app.new_document(),
        }
        let mut o = Open { app, pictures: vec![], _events: rx };
        o.ready()?;
        Ok(o)
    }
    fn ready(&mut self) -> Result<(), String> {
        self.app.check_lock()?;
        if self.app.load_editing() { Ok(()) } else { Err(self.said()) }
    }
    /// Why the last thing was not done.
    fn said(&mut self) -> String {
        self.app.tabs.first_mut().and_then(|p| p.note.take()).unwrap_or_else(|| "This document cannot be edited.".into())
    }
    pub fn kind(&self) -> &'static str {
        match self.app.tabs.first().map(|p| &p.view) {
            Some(View::Sheet(_)) => "workbook",
            Some(View::Slides(_)) => "slides",
            _ => "text",
        }
    }
    fn other(&self) -> String {
        let (what, tool) = match self.kind() {
            "workbook" => ("a workbook", "edit_cells"),
            "slides" => ("a presentation", "edit_slides"),
            _ => ("a text document", "edit_text"),
        };
        format!("This is {what}: use {tool}.")
    }
    pub fn text(&mut self) -> Result<&mut document::edit::Editor, String> {
        let e = self.other();
        match &mut self.app.tabs[0].view {
            View::Word(v) => v.editor_mut().ok_or(e),
            _ => Err(e),
        }
    }
    pub fn workbook(&mut self) -> Result<(&mut spreadsheet::edit::Editor, &mut spreadsheet::Workbook), String> {
        let e = self.other();
        let p = &mut self.app.tabs[0];
        match (&mut p.view, &mut p.editor) {
            (View::Sheet(v), Some(x)) => Ok((x, &mut v.workbook)),
            _ => Err(e),
        }
    }
    pub fn presentation(&mut self) -> Result<&mut presentation::edit::Editor, String> {
        let e = self.other();
        match &mut self.app.tabs[0].view {
            View::Slides(v) if !v.is_drawing() => v.editor.as_mut().ok_or(e),
            View::Slides(_) => Err("This is a drawing: these tools do not change it.".into()),
            _ => Err(e),
        }
    }
    pub fn picture(&mut self, name: &str) -> Result<Picture, String> {
        let p = self.pictures.iter().find(|p| p.0 == name).ok_or("There is no such picture.")?;
        super::pictures::from_file(&p.1, &mut self.app.fonts)
    }
    /// The table of contents, with the pages where the headings are.
    pub fn contents(&mut self, at: document::edit::TextPos, title: Option<&str>) -> Result<(), String> {
        let mut o = self.text()?.toc_options().unwrap_or_default();
        if let Some(t) = title {
            o.title = t.into();
        }
        let App { tabs, fonts, .. } = &mut self.app;
        let View::Word(v) = &mut tabs[0].view else { return Ok(()) };
        // Twice, for it moves what is after it.
        for _ in 0..2 {
            v.relayout(fonts);
            v.as_printed(fonts);
            v.finish_layout();
            let (pages, labels) = (v.paragraph_pages(), v.page_labels());
            let e = v.editor_mut().ok_or("no se puede editar")?;
            e.lend_page_labels(labels);
            // An empty paragraph gives it its place.
            let at = if e.exists(at) { at } else { e.start() };
            e.put_toc((at, at), &o, &|p| pages.get(&p).copied())?;
        }
        Ok(())
    }
    /// The columns as wide as what they have.
    pub fn fit_columns(&mut self, i: usize, c0: u32, c1: u32) -> Result<(), String> {
        let App { tabs, fonts, .. } = &mut self.app;
        let p = &mut tabs[0];
        let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return Err("This is not a workbook.".into()) };
        let c1 = c1.min(v.workbook.sheets[i].used.1.max(1) - 1);
        let was = std::mem::replace(&mut v.idx, i);
        let w: Vec<(u32, u32, f32)> = (c0..=c1).map(|c| (c, c, v.autofit_width(c, fonts))).collect();
        v.idx = was;
        e.fitted_widths(&mut v.workbook, i, &w)
    }
    pub fn shapes(&mut self, i: usize) -> Result<Vec<Shape>, String> {
        self.presentation()?;
        let App { tabs, fonts, .. } = &mut self.app;
        let View::Slides(v) = &mut tabs[0].view else { return Ok(vec![]) };
        let v = v.editor.as_mut().ok_or("no se puede editar")?.draw(i, fonts)?.1;
        Ok(v.into_iter().map(|s| (s.id, s.text.map(|t| t.body), s.cells.iter().map(|c| (c.row, c.col, c.text.body)).collect())).collect())
    }
    /// The first colour of the theme, for the head of a table.
    pub fn accent(&mut self, i: usize) -> Result<u32, String> {
        self.presentation()?;
        let App { tabs, fonts, .. } = &mut self.app;
        let View::Slides(v) = &mut tabs[0].view else { return Ok(0) };
        let t = v.editor.as_mut().ok_or("no se puede editar")?.chart_theme(i, fonts)?;
        Ok(t.colors[4])
    }
    /// Puts something new in a slide: in that box or, without one, where the window would put it.
    pub fn put(&mut self, i: usize, to: Option<[f32; 4]>, fit: Fit, put: impl FnOnce(&mut presentation::edit::Editor, usize, &mut Fonts) -> Result<u32, String>) -> Result<u32, String> {
        self.presentation()?;
        let App { tabs, fonts, .. } = &mut self.app;
        let View::Slides(v) = &mut tabs[0].view else { return Ok(0) };
        let Some(to) = to else { return v.insert_apart(fonts, i, fit, put) };
        let e = v.editor.as_mut().ok_or("no se puede editar")?;
        let id = put(e, i, fonts)?;
        e.set_boxes(i, &[(id, to)])?;
        Ok(id)
    }
    pub fn is_signed(&self) -> bool {
        self.app.signatures_summary().is_some()
    }
    /// Saves it there, in the format of its name and without signatures. What that format could not take.
    pub fn save(&mut self, to: &Path) -> Result<Vec<String>, String> {
        let App { tabs, fonts, .. } = &mut self.app;
        if let View::Word(v) = &mut tabs[0].view {
            v.relayout(fonts);
        }
        self.app.leave_signatures();
        let lost = self.app.convert_to(to)?;
        // Over itself, what is not saved for a reason that would be asked or said in the window is an error here.
        match self.app.tabs.first() {
            Some(p) if p.path == to && p.is_modified() => Err(p.note.clone().unwrap_or_else(|| "The document could not be saved.".into())),
            _ => Ok(lost),
        }
    }
}

const WHITE: u32 = 0xFFFFFF;
/// The paper for a part of a sheet, in points: what is larger goes in several.
const PART: (f32, f32) = (1400., 1400.);
/// Where there is something in a picture, at `k` pixels each point, with some white around it.
fn inked(px: &[u32], w: usize, k: f32) -> Option<[f32; 4]> {
    let rows = || px.chunks(w);
    let some = |r: &[u32]| r.iter().any(|p| *p != WHITE);
    let (top, end) = (rows().position(some)?, rows().rposition(some)?);
    let left = rows().filter_map(|r| r.iter().position(|p| *p != WHITE)).min()?;
    let right = rows().filter_map(|r| r.iter().rposition(|p| *p != WHITE)).max()?;
    let at = |n: usize| (n as f32 / k - AROUND).max(0.);
    let (x, y) = (at(left), at(top));
    Some([x, y, (right + 1) as f32 / k + AROUND - x, (end + 1) as f32 / k + AROUND - y])
}
const AROUND: f32 = 6.;

#[cfg(test)]
#[test]
fn signatures_that_are_not_known_stop_it() {
    let mut o = Open::blank("text").unwrap();
    assert_eq!(known(&o.app), Ok(()));
    let id = o.app.tabs[0].id;
    o.app.signing.expect(id);
    assert!(known(&o.app).unwrap_err().contains("signed"));
}
