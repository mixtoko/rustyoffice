//! RustyDraw: export the chosen shapes, not the whole page, as PNG or SVG, cropped to them.
use super::*;

/// Room around the shapes, in points, for line widths and arrowheads.
const MARGIN: f32 = 6.;
/// PNG resolution: 300 dpi, within the usual limit of the exports.
const SCALE: f32 = 300. / 72.;
const MAX_PX: f32 = 8000.;

impl App {
    /// Asks where to save the chosen shapes as an image.
    pub(super) fn ask_export_selection(&mut self, svg: bool) -> Option<Orden2> {
        let v = self.laminas()?;
        if v.sel.is_empty() {
            self.anotar("Elige antes las formas que quieres exportar");
            return None;
        }
        let sel = v.sel.clone();
        v.dib.as_mut()?.export_sel = sel;
        let p = self.pestanas.get(self.actual)?;
        let base = p.titulo.rsplit_once('.').map_or(p.titulo.as_str(), |x| x.0);
        let carpeta = p.ruta.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        let nombre = format!("{base}-{}.{}", crate::idioma::tr("seleccion"), if svg { "svg" } else { "png" });
        Some(Orden2::GuardarComo { id: p.id, nombre, carpeta, pdf: false })
    }
    /// Writes the pending selection export, if there is one. Says whether it did.
    pub(in crate::interfaz) fn export_selection(&mut self, ruta: &Path) -> bool {
        let fuentes = &mut self.fuentes;
        let Some(Vista::Laminas(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) else { return false };
        let Some(ids) = v.dib.as_mut().map(|d| std::mem::take(&mut d.export_sel)).filter(|s| !s.is_empty()) else { return false };
        let i = v.actual;
        let Some(e) = v.editor.as_mut() else { return false };
        let r = match e.dibujar(i, fuentes) {
            Ok((p, formas)) => crop(&p, &formas, &ids).ok_or_else(|| "las formas ya no están".to_string()),
            Err(e) => Err(e),
        };
        let svg = ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
        let r = r.and_then(|p| {
            if svg {
                ooxml::guardar_atomico(ruta, super::svg::de_pagina(&p).as_bytes()).map_err(|e| e.to_string())
            } else {
                let k = SCALE.min(MAX_PX / p.ancho.max(p.alto).max(1.));
                let (w, h) = (((p.ancho * k).round() as usize).max(1), ((p.alto * k).round() as usize).max(1));
                super::mas::guardar_png(&Mapa::de(&p, w, h, 0xFFFFFF, &mut self.pintor), ruta)
            }
        });
        let nombre = ruta.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match r {
            Ok(()) => self.anotar(trf!("Exportada la selección a {}", nombre)),
            Err(e) => self.anotar(trf!("No se ha exportado: {}", e)),
        }
        true
    }
}

/// Box of a shape as drawn, rotation included.
fn extent(f: &FormaVista) -> [f32; 4] {
    let [x, y, w, h] = f.caja;
    if f.giro == 0. {
        return [x, y, x + w, y + h];
    }
    let pts = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|p| pintar::girar(p, f, f.giro));
    let (xs, ys) = (pts.map(|p| p.0), pts.map(|p| p.1));
    [xs.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max), ys.iter().copied().fold(f32::MIN, f32::max)]
}

/// A page with only those shapes, cropped to them.
pub(in crate::interfaz) fn crop(p: &Pagina, formas: &[FormaVista], ids: &[u32]) -> Option<Pagina> {
    let elegidas: Vec<&FormaVista> = formas.iter().filter(|f| ids.contains(&f.id)).collect();
    let b = elegidas.iter().map(|f| extent(f)).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    let (x0, y0) = (b[0] - MARGIN, b[1] - MARGIN);
    let (w, h) = ((b[2] - b[0] + 2. * MARGIN).max(1.), (b[3] - b[1] + 2. * MARGIN).max(1.));
    let mut q = Pagina { ancho: w, alto: h, ..Default::default() };
    q.ordenes.push(Orden::Recorte { x: 0., y: 0., w, h });
    // In page order, so what is in front stays in front.
    for f in formas.iter().filter(|f| ids.contains(&f.id)) {
        for o in p.ordenes.get(f.ordenes.0..f.ordenes.1).unwrap_or_default() {
            let mut o = o.clone();
            maquetacion::mover(&mut o, -x0, -y0);
            q.ordenes.push(o);
        }
    }
    q.ordenes.push(Orden::FinRecorte);
    Some(q)
}
