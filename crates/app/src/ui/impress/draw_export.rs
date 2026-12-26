//! RustyDraw: export the chosen shapes, not the whole page, as PNG or SVG, cropped to them.
use super::*;

/// Room around the shapes, in points, for line widths and arrowheads.
const MARGIN: f32 = 6.;
/// PNG resolution: 300 dpi, within the usual limit of the exports.
const SCALE: f32 = 300. / 72.;
const MAX_PX: f32 = 8000.;

impl App {
    /// Asks where to save the chosen shapes as an image.
    pub(super) fn ask_export_selection(&mut self, svg: bool) -> Option<WindowCommand> {
        let v = self.slides()?;
        if v.sel.is_empty() {
            self.notify("Elige antes las formas que quieres exportar");
            return None;
        }
        let sel = v.sel.clone();
        v.drawing.as_mut()?.export_sel = sel;
        let p = self.tabs.get(self.current)?;
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
        let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        let name = format!("{base}-{}.{}", crate::lang::tr("seleccion"), if svg { "svg" } else { "png" });
        Some(WindowCommand::SaveAs { id: p.id, name, folder, pdf: false, purpose: SavePurpose::Export(if svg { "svg" } else { "png" }) })
    }
    /// Writes the pending selection export, if there is one. Says whether it did.
    pub(in crate::ui) fn export_selection(&mut self, path: &Path) -> bool {
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        let Some(ids) = v.drawing.as_mut().map(|d| std::mem::take(&mut d.export_sel)).filter(|s| !s.is_empty()) else { return false };
        let i = v.current;
        let Some(e) = v.editor.as_mut() else { return false };
        let r = match e.draw(i, fonts) {
            Ok((p, shapes)) => crop(&p, &shapes, &ids).ok_or_else(|| "las formas ya no están".to_string()),
            Err(e) => Err(e),
        };
        let svg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let r = r.and_then(|p| {
            if svg {
                ooxml::save_atomic(path, super::svg::from_page(&p).as_bytes()).map_err(|e| e.to_string())
            } else {
                let k = SCALE.min(MAX_PX / p.width.max(p.height).max(1.));
                let (w, h) = (((p.width * k).round() as usize).max(1), ((p.height * k).round() as usize).max(1));
                // As in LibreOffice, only the shapes: a logo goes over any colour.
                super::draw_image::save_clear(&p, (w, h), &mut self.painter, path)
            }
        });
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match r {
            Ok(()) => self.notify(trf!("Exportada la selección a {}", name)),
            Err(e) => self.notify(trf!("No se ha exportado: {}", e)),
        }
        true
    }
}

/// Box of a shape as drawn, rotation included.
pub(in crate::ui) fn extent(f: &ShapeView) -> [f32; 4] {
    let [x, y, w, h] = f.bbox;
    if f.rotation == 0. {
        return [x, y, x + w, y + h];
    }
    let pts = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|p| paint::rotate(p, f, f.rotation));
    let (xs, ys) = (pts.map(|p| p.0), pts.map(|p| p.1));
    [xs.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max), ys.iter().copied().fold(f32::MIN, f32::max)]
}

/// A page with only those shapes, cropped to them.
pub(in crate::ui) fn crop(p: &Page, shapes: &[ShapeView], ids: &[u32]) -> Option<Page> {
    let selected: Vec<&ShapeView> = shapes.iter().filter(|f| ids.contains(&f.id)).collect();
    let b = selected.iter().map(|f| extent(f)).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    let (x0, y0) = (b[0] - MARGIN, b[1] - MARGIN);
    let (w, h) = ((b[2] - b[0] + 2. * MARGIN).max(1.), (b[3] - b[1] + 2. * MARGIN).max(1.));
    let mut q = Page { width: w, height: h, ..Default::default() };
    q.commands.push(Command::Clip { x: 0., y: 0., w, h });
    // In page order, so what is in front stays in front.
    for f in shapes.iter().filter(|f| ids.contains(&f.id)) {
        for o in p.commands.get(f.commands.0..f.commands.1).unwrap_or_default() {
            let mut o = o.clone();
            layout::translate(&mut o, -x0, -y0);
            q.commands.push(o);
        }
    }
    q.commands.push(Command::EndClip);
    Some(q)
}
