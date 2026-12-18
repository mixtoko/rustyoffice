//! Insert > Image with an SVG file: its shapes come in as editable shapes (see
//! `odf::laminas::svg_import`), centred on the page and shrunk to fit it, as one undo step.
use super::*;

impl App {
    /// Imports `ruta` if it is an SVG. Says whether it was one.
    pub(in crate::interfaz) fn import_svg(&mut self, ruta: &Path) -> bool {
        if !ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            return false;
        }
        let leido = std::fs::metadata(ruta).map_err(|e| e.to_string()).and_then(|m| if m.len() > 20 << 20 { Err("el SVG es demasiado grande".into()) } else { std::fs::read(ruta).map_err(|e| e.to_string()) });
        let r = leido.and_then(|b| odf::laminas::svg_import::import(&b)).and_then(|im| Ok((odf::laminas::a_pptx(&im.odg).map_err(|e| e.to_string())?.bytes, im.skipped)));
        let (pptx, skipped) = match r {
            Ok(x) => x,
            Err(e) => {
                self.anotar(trf!("No se ha insertado: {}", e));
                return true;
            }
        };
        let hecho = self.en_laminas(|v, f| {
            v.dejar_texto();
            let mut origen = Editor::nuevo(pptx)?;
            let formas: Vec<(u32, [f32; 4])> = origen.dibujar(0, f)?.1.iter().map(|x| (x.id, x.caja)).collect();
            let recorte = origen.copiar(0, &formas)?;
            let (sw, sh) = v.medidas();
            let i = v.actual;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let ids = e.agrupar(|e| {
                let ids = e.pegar(i, &recorte)?;
                // Centred, and no larger than 90 % of the page.
                let b = formas.iter().map(|x| x.1).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, c| [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0] + c[2]), b[3].max(c[1] + c[3])]);
                let (w, h) = ((b[2] - b[0]).max(1.), (b[3] - b[1]).max(1.));
                let k = (sw * 0.9 / w).min(sh * 0.9 / h).min(1.);
                let (ox, oy) = ((sw - w * k) / 2., (sh - h * k) / 2.);
                let cajas: Vec<(u32, [f32; 4])> = ids.iter().zip(&formas).map(|(id, (_, c))| (*id, [ox + (c[0] - b[0]) * k, oy + (c[1] - b[1]) * k, c[2] * k, c[3] * k])).collect();
                e.poner_cajas(i, &cajas)?;
                Ok(ids)
            })?;
            v.sel = ids;
            Ok(())
        });
        if hecho.is_some() && skipped > 0 {
            self.anotar(trf!("Insertado; {} elementos del SVG (textos, imágenes…) no se han podido importar", skipped));
        }
        true
    }
}
