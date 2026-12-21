//! Pictures from a file: PNG, JPEG, GIF and BMP as they are; WebP and TIFF as PNG; SVG with a PNG of
//! its shapes, which is what programs without SVG show.
use super::*;

/// What the dialog to choose a picture offers.
pub(crate) const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "svg"];
const MAX_FILE: u64 = 50 << 20;

pub(super) struct Picture {
    pub bytes: Vec<u8>,
    pub svg: Option<Vec<u8>>,
    pub ext: &'static str,
    /// In pixels.
    pub size: (u32, u32),
    /// What does not look the same.
    pub note: Option<String>,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let m = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if m.len() > MAX_FILE {
        return Err("la imagen es demasiado grande".into());
    }
    std::fs::read(path).map_err(|e| e.to_string())
}
fn image(b: Vec<u8>) -> Result<(Vec<u8>, u32, u32, &'static str), String> {
    // A damaged file must not bring the application down.
    let b = crate::clip::guarded(|| crate::clip::insertable_image(b));
    b.and_then(|b| render::image_size(&b).map(|(w, h, e)| (b, w, h, e))).ok_or_else(|| "ese archivo no es una imagen PNG, JPEG, GIF, BMP, WebP o TIFF".into())
}
/// A picture that is not an SVG: its bytes, width, height and extension.
pub(super) fn plain_image(path: &Path) -> Result<(Vec<u8>, u32, u32, &'static str), String> {
    image(read(path)?)
}
pub(super) fn from_file(path: &Path, f: &mut Fonts) -> Result<Picture, String> {
    let b = read(path)?;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return catch_unwind(AssertUnwindSafe(|| from_svg(b, f))).unwrap_or_else(|_| Err("el SVG está dañado".into()));
    }
    let (bytes, w, h, ext) = image(b)?;
    Ok(Picture { bytes, svg: None, ext, size: (w, h), note: None })
}

/// Its shapes, painted in a PNG with transparency.
fn from_svg(b: Vec<u8>, f: &mut Fonts) -> Result<Picture, String> {
    const PX: f32 = 0.75;
    let im = odf::slides::svg_import::import(&b)?;
    let pptx = odf::slides::to_pptx(&im.odg).map_err(|e| e.to_string())?.bytes;
    let (page, shapes) = presentation::edit::Editor::new(pptx)?.draw(0, f)?;
    let area = match im.view {
        Some(v) => v.map(|x| x as f32 * PX),
        None => {
            let b = shapes.iter().map(|x| x.bbox).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, c| [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[0] + c[2]), b[3].max(c[1] + c[3])]);
            [b[0], b[1], (b[2] - b[0]).max(PX), (b[3] - b[1]).max(PX)]
        }
    };
    let bytes = super::clip_io::paint_png(&page.commands, area).ok_or("el SVG está vacío")?;
    let side = |x: f32| (x / PX).round().clamp(1., 20_000.) as u32;
    let note = (im.skipped > 0).then(|| trf!("Insertado; aquí no se ven {} elementos del SVG (textos, imágenes…), que se conservan en el archivo", im.skipped));
    Ok(Picture { bytes, svg: Some(b), ext: "png", size: (side(area[2]), side(area[3])), note })
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40" viewBox="0 0 40 20"><rect x="10" y="5" width="20" height="10" fill="#ff0000"/><text x="1" y="2">t</text></svg>"##;

    #[test]
    fn svg_is_painted_where_it_is() {
        let d = testdir::TempDir::new("pictures");
        let p = d.join("a.svg");
        std::fs::write(&p, SVG).unwrap();
        let x = from_file(&p, &mut Fonts::default()).unwrap();
        assert_eq!((x.size, x.ext, x.svg.as_deref(), x.note.is_some()), ((80, 40), "png", Some(SVG), true));
        let im = image::load_from_memory(&x.bytes).unwrap().into_rgba8();
        let at = |fx: f32, fy: f32| im.get_pixel((im.width() as f32 * fx) as u32, (im.height() as f32 * fy) as u32).0;
        assert_eq!(at(0.5, 0.5), [255, 0, 0, 255]);
        assert_eq!((at(0.1, 0.5)[3], at(0.5, 0.1)[3]), (0, 0));
        std::fs::write(&p, b"<svg").unwrap();
        assert!(from_file(&p, &mut Fonts::default()).is_err());
    }

    /// Parts of the pictures of the file, after inserting them all and saving.
    fn inserted(new: fn(&mut App), ext: &str) -> Vec<String> {
        let d = testdir::TempDir::new("pictures-in");
        let im = image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9]));
        let mut files = vec![];
        for (n, f) in [("a.webp", image::ImageFormat::WebP), ("a.tiff", image::ImageFormat::Tiff)] {
            let mut b = std::io::Cursor::new(vec![]);
            im.write_to(&mut b, f).unwrap();
            std::fs::write(d.join(n), b.into_inner()).unwrap();
            files.push(d.join(n));
        }
        std::fs::write(d.join("a.svg"), SVG).unwrap();
        files.push(d.join("a.svg"));
        let mut b = Bench::new();
        new(&mut b.app);
        let id = b.app.tabs[0].id;
        assert!(b.app.can_edit());
        for f in files {
            b.app.handle_event(Event::Image(id, f));
        }
        b.paint();
        let to = d.join(format!("x.{ext}"));
        b.app.handle_event(Event::Save(id, Some(to.clone())));
        let q = ooxml::Package::open(&to).unwrap_or_else(|e| panic!("{e}: {:?}", b.app.tabs[0].note));
        let mut v: Vec<String> = q.names().filter(|n| n.contains("/media/") || n.starts_with("Pictures/")).map(|n| n.rsplit('.').next().unwrap().to_string()).collect();
        v.sort();
        v
    }
    #[test]
    fn webp_tiff_and_svg_go_in_everywhere() {
        assert_eq!(inserted(App::new_document, "docx"), ["png", "png", "png", "svg"]);
        assert_eq!(inserted(App::new_workbook, "xlsx"), ["png", "png", "png", "svg"]);
        // In slides and drawings the SVG becomes shapes.
        assert_eq!(inserted(App::new_presentation, "pptx"), ["png", "png"]);
    }
}
