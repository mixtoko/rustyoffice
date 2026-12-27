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
            of_sheets = SheetPages::new(workbook.clone(), *edited, &[i], &name, &AtomicBool::new(false), only);
            &of_sheets
        }
    };
    let all = pages.len();
    if n == 0 || n > all {
        return Err(if all == 0 { "There is nothing to see there.".into() } else { format!("There is no such page: the last one is {all}.") });
    }
    let page = pages.page(n - 1).ok_or("There is nothing to see there.")?;
    let k = size / page.width.max(page.height).max(1.);
    let (w, h) = (((page.width * k).round() as u32).max(1), ((page.height * k).round() as u32).max(1));
    let mut px = vec![0xFFFFFFu32; w as usize * h as usize];
    let mut l = Canvas::new(&mut px, w as usize, h as usize);
    render::canvas::Painter::default().paint(&mut l, &page.commands, k, 0., 0.);
    let b = render::image_write::png(&render::canvas::rgb8(&px), w, h, image::ExtendedColorType::Rgb8).ok_or("There is no memory for that picture.")?;
    std::fs::write(output, b).map_err(|e| e.to_string())?;
    Ok((all, w, h))
}
