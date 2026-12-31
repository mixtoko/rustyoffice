//! Pictures from a file: PNG, JPEG, GIF and BMP as they are; WebP and TIFF as PNG; SVG with a PNG of
//! its shapes, which is what programs without SVG show.
use super::*;

/// What the dialog to choose a picture offers.
pub(crate) const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "svg"];
const MAX_FILE: u64 = 50 << 20;

pub(crate) struct Picture {
    pub bytes: Vec<u8>,
    pub svg: Option<Vec<u8>>,
    pub ext: &'static str,
    /// In pixels of 1/96 inch, as its resolution says.
    pub size: (u32, u32),
    /// What does not look the same.
    pub note: Option<String>,
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let m = std::fs::metadata(path).map_err(ooxml::why_not_read)?;
    if m.len() > MAX_FILE {
        return Err("la imagen es demasiado grande".into());
    }
    let mut v = vec![];
    std::fs::File::open(path).and_then(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, MAX_FILE), &mut v)).map_err(|e| e.to_string())?;
    Ok(v)
}
fn image(b: Vec<u8>) -> Result<(Vec<u8>, u32, u32, &'static str), String> {
    // A damaged file must not bring the application down.
    let b = crate::clip::guarded(|| crate::clip::insertable_image(b));
    let sized = |b: Vec<u8>| {
        let (w, h, e) = render::image_size(&b)?;
        let (w, h) = crate::clip::own_size(&b, (w, h));
        Some((b, w, h, e))
    };
    b.and_then(sized).ok_or_else(|| "ese archivo no es una imagen PNG, JPEG, GIF, BMP, WebP o TIFF".into())
}
/// A picture that is not an SVG: its bytes, width, height and extension. The size, as in `Picture`.
pub(super) fn plain_image(path: &Path) -> Result<(Vec<u8>, u32, u32, &'static str), String> {
    image(read(path)?)
}
pub(super) fn from_file(path: &Path, f: &mut Fonts) -> Result<Picture, String> {
    let b = read(path)?;
    if crate::formats::extension(path) == "svg" {
        return catch_unwind(AssertUnwindSafe(|| from_svg(b, f))).unwrap_or_else(|_| Err("el SVG está dañado".into()));
    }
    let (bytes, w, h, ext) = image(b)?;
    Ok(Picture { bytes, svg: None, ext, size: (w, h), note: None })
}

/// With a PNG of it, with transparency.
fn from_svg(b: Vec<u8>, f: &mut Fonts) -> Result<Picture, String> {
    let d = render::svg::read(&b)?;
    let side = |x: f32| x.round().clamp(1., 20_000.) as u32;
    let (w, h) = render::metafile::size(&b).ok_or("el SVG está vacío")?;
    let bytes = render::metafile::fallback(&b, f).ok_or("el SVG está vacío")?;
    // It has more pixels than the SVG measures, and says so.
    let ppi = render::image_size(&bytes).map_or(96., |s| s.0 as f32 * 96. / w.max(1.));
    let bytes = crate::clip::with_resolution(bytes, ppi);
    let note = (d.skipped > 0).then(|| match d.skipped {
        1 => crate::lang::tr("Insertado; aquí no se ve 1 elemento del SVG (textos, imágenes…), que se conserva en el archivo").to_string(),
        n => trf!("Insertado; aquí no se ven {} elementos del SVG (textos, imágenes…), que se conservan en el archivo", n),
    });
    Ok(Picture { bytes, svg: Some(b), ext: "png", size: (side(w), side(h)), note })
}

/// The page for a picture of that many pixels, in points, and where the picture goes: all the
/// page, unless it is so long and narrow that the page has to be wider than it.
fn page_for((w, h): (f32, f32)) -> ([f32; 2], [f32; 4]) {
    // At 96 ppi; no side under an inch, which is the least a page takes, nor over that of an A4.
    let k = 0.75f32.max(72. / w.min(h)).min(841.89 / w.max(h));
    let (iw, ih) = (w * k, h * k);
    let (pw, ph) = (iw.max(72.), ih.max(72.));
    ([pw, ph], [(pw - iw) / 2., (ph - ih) / 2., iw, ih])
}
/// By its name: what `open_picture` takes.
pub(crate) fn is_picture(path: &Path) -> bool {
    IMAGE_EXTENSIONS.contains(&crate::formats::extension(path).as_str())
}

impl App {
    /// A picture file opens as a new drawing with it on a page of its proportions, A4 at most
    /// in the long side. The file itself is never written over. `false` if it is not a picture.
    pub(super) fn open_picture(&mut self, path: &Path) -> bool {
        if !is_picture(path) || !path.is_file() {
            return false;
        }
        let svg = crate::formats::extension(path) == "svg";
        let p = from_file(path, &mut self.fonts).and_then(|p| if !svg && render::image_size(&p.bytes).is_some_and(|(w, h, _)| w as u64 * h as u64 > render::canvas::MAX_PIXELS) { Err("la imagen es demasiado grande".into()) } else { Ok(p) });
        let p = match p {
            Ok(p) => p,
            Err(e) => {
                if self.tabs.is_empty() {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    self.add_tab(name, View::Error(e.clone()));
                    self.picture_failed(path, e);
                } else {
                    self.notify(trf!("No se ha abierto: {}", crate::lang::tr(&e)));
                }
                return true;
            }
        };
        let ([w, h], bbox) = page_for((p.size.0.max(1) as f32, p.size.1.max(1) as f32));
        self.new_drawing();
        // Saving offers its name, as ODG.
        if let (Some(t), Some(n)) = (self.tabs.last_mut(), path.file_stem()) {
            t.title = n.to_string_lossy().into_owned();
        }
        self.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.set_slide_size(w, h, false)?;
            if svg {
                return Ok(());
            }
            let id = e.insert_image(0, p.bytes, p.ext, p.size.0, p.size.1)?;
            e.set_boxes(0, &[(id, bbox)])
        });
        // Its shapes, each one on its own.
        if svg {
            self.import_svg(path);
        } else if let Some(n) = p.note {
            self.notify(n);
        }
        if let Some(e) = crate::misnamed::really(path) {
            self.notify(trouble::other_kind(path, e));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    #[test]
    fn a_picture_file_opens_as_a_drawing_of_its_proportions() {
        let dir = std::env::temp_dir().join(format!("picture-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (good, bad) = (dir.join("plano.png"), dir.join("rota.png"));
        std::fs::write(&good, crate::clip::encode_png(&image::RgbaImage::from_pixel(40, 20, image::Rgba([10, 80, 160, 255]))).unwrap()).unwrap();
        std::fs::write(&bad, b"\x89PNG\r\n\x1a\n rota").unwrap();
        let mut b = Bench::new();
        b.app.open(good.clone());
        b.paint();
        let v = b.app.slides().unwrap();
        let (w, h) = v.sizes();
        assert!(v.is_drawing() && (w - 2. * h).abs() < 0.1, "{w} {h}");
        assert_eq!(v.shapes().len(), 1);
        let c = v.shapes()[0].bbox;
        assert!(c[0].abs() < 0.1 && (c[2] - w).abs() < 0.1 && (c[3] - h).abs() < 0.1, "{c:?}");
        // It is a new drawing: saving asks for a name.
        assert!(b.app.tabs[0].path.as_os_str().is_empty());
        assert_eq!(b.app.tabs[0].title, "plano");
        b.app.open(bad);
        assert_eq!(b.app.tabs.len(), 1);
        assert!(b.app.tabs[0].note.as_ref().unwrap().contains("No se ha abierto"));
        // The size is in the header: one that could not be drawn is refused, and said.
        let mut b2 = Bench::new();
        let huge = dir.join("enorme.png");
        std::fs::write(&huge, HUGE).unwrap();
        b2.app.open(huge);
        assert!(matches!(&b2.app.tabs[0].view, View::Error(e) if e.contains("demasiado grande")));
        // An SVG comes as its shapes, not as one picture.
        let svg = dir.join("mapa.SVG");
        std::fs::write(&svg, SVG).unwrap();
        b.app.open(svg);
        b.paint();
        let v = b.app.slides().unwrap();
        let (w, h) = v.sizes();
        assert!(v.is_drawing() && (w - 2. * h).abs() < 0.1, "{w} {h}");
        let s = &v.shapes()[0].bbox;
        assert!(v.shapes().len() == 1 && s[2] < w * 0.95, "{s:?} {w}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_picture_is_never_stretched_on_its_page() {
        for (w, h) in [(4000., 3000.), (16., 16.), (30_000., 1.), (1., 500.), (800., 20.)] {
            let ([pw, ph], [x, y, iw, ih]) = page_for((w, h));
            assert!((iw * h - ih * w).abs() <= 0.001 * iw * h, "{w} {h}: {iw} {ih}");
            assert!(pw.min(ph) >= 72. && pw.max(ph) < 842.);
            assert!(x >= 0. && y >= 0. && x + iw <= pw + 0.01 && y + ih <= ph + 0.01);
        }
        assert_eq!(page_for((4000., 2000.)).1[..2], [0., 0.]);
    }

    /// A PNG that says it has 60000 × 60000 pixels.
    const HUGE: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\xea\x60\x00\x00\xea\x60\x08\x02\x00\x00\x00\x0f\xb0\xe2\x15\x00\x00\x00\x0c\x49\x44\x41\x54\x78\x9c\x63\x60\xa0\x3d\x00\x00\x00\x64\x00\x01\x86\x64\x3c\x35\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";
    const SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40" viewBox="0 0 40 20"><rect x="10" y="5" width="20" height="10" fill="#ff0000"/><unknown/></svg>"##;

    #[test]
    fn svg_is_painted_where_it_is() {
        let d = testdir::TempDir::new("pictures");
        let p = d.join("a.svg");
        std::fs::write(&p, SVG).unwrap();
        let x = from_file(&p, &mut Fonts::default()).unwrap();
        assert_eq!((x.size, x.ext, x.svg.as_deref(), x.note.is_some()), ((80, 40), "png", Some(SVG), true));
        assert_eq!(crate::clip::own_points(&x.bytes), Some((60., 30.)));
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
    /// What the system says is in English, or in its own language.
    #[test]
    fn a_picture_that_is_gone_says_so() {
        let e = plain_image(Path::new("/there/is/none.png")).unwrap_err();
        assert_eq!(e, "el archivo ya no está en su sitio");
        assert_eq!(crate::lang::in_language(crate::lang::Lang::En, &e), "the file is no longer in its place");
    }
}
