//! Insert > Image with an SVG file: its shapes come in as editable shapes (see
//! `odf::slides::svg_import`), centred on the page and shrunk to fit it, as one undo step.
use super::*;

pub(in crate::ui) fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}
pub(in crate::ui) fn read(path: &Path) -> Result<Vec<u8>, String> {
    let m = std::fs::metadata(path).map_err(ooxml::why_not_read)?;
    if m.len() > 20 << 20 { Err("el SVG es demasiado grande".into()) } else { std::fs::read(path).map_err(ooxml::why_not_read) }
}

impl App {
    /// Imports `path` if it is an SVG. Says whether it was one.
    pub(in crate::ui) fn import_svg(&mut self, path: &Path) -> bool {
        self.import_svg_at(path, None)
    }
    /// The same, centred on a point of the slide if it is given.
    pub(in crate::ui) fn import_svg_at(&mut self, path: &Path, at: Option<(f32, f32)>) -> bool {
        if !is_svg(path) {
            return false;
        }
        self.put_svg(read(path), at, None);
        true
    }
    /// The shapes of an SVG, as one with a name if `whole` gives it.
    pub(in crate::ui) fn put_svg(&mut self, read: Result<Vec<u8>, String>, at: Option<(f32, f32)>, whole: Option<String>) {
        // In pixels, no larger than 90 % of the page.
        let most = self.slides().map(|v| v.sizes()).map(|(w, h)| (w as f64 * 0.9 / 0.75, h as f64 * 0.9 / 0.75));
        let fonts = &mut self.fonts;
        let r = read.and_then(|b| odf::slides::svg_import::import(&b, fonts, most)).and_then(|im| Ok((odf::slides::to_pptx(&im.odg).map_err(|e| e.to_string())?.bytes, im.skipped)));
        let (pptx, skipped) = match r {
            Ok(x) => x,
            Err(e) => {
                return self.notify(trf!("No se ha insertado: {}", e));
            }
        };
        let done = self.with_slides(|v, f| {
            v.leave_text();
            let mut origin = Editor::new(pptx)?;
            let shapes: Vec<(u32, [f32; 4])> = origin.draw(0, f)?.1.iter().map(|x| (x.id, x.bbox)).collect();
            let clip = origin.copy(0, &shapes)?;
            let (sw, sh) = v.sizes();
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let ids = e.group(|e| {
                let ids = e.paste(i, &clip)?;
                // Centred, and no larger than 90 % of the page.
                let b = shapes.iter().map(|x| x.1).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, c| [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0] + c[2]), b[3].max(c[1] + c[3])]);
                let (w, h) = ((b[2] - b[0]).max(1.), (b[3] - b[1]).max(1.));
                let k = (sw * 0.9 / w).min(sh * 0.9 / h).min(1.);
                let [ox, oy, ..] = super::placing::centred([0., 0., w * k, h * k], at.unwrap_or((sw / 2., sh / 2.)), (sw, sh));
                let bboxes: Vec<(u32, [f32; 4])> = ids.iter().zip(&shapes).map(|(id, (_, c))| (*id, [ox + (c[0] - b[0]) * k, oy + (c[1] - b[1]) * k, c[2] * k, c[3] * k])).collect();
                e.set_boxes(i, &bboxes)?;
                let Some(name) = whole else { return Ok(ids) };
                let id = if ids.len() > 1 { e.group_shapes(i, &bboxes)? } else { ids[0] };
                e.set_labels(i, id, &[name, String::new(), String::new()])?;
                Ok(vec![id])
            })?;
            v.sel = ids;
            Ok(())
        });
        if done.is_some() && skipped > 0 {
            self.notify(match skipped {
                1 => "Insertado; 1 elemento del SVG (imágenes…) no se ha podido importar".into(),
                n => trf!("Insertado; {} elementos del SVG (imágenes…) no se han podido importar", n),
            });
        }
    }
}
