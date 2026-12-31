//! Export as a picture, chosen in a dialog: this page, all of them or what is chosen; PNG, JPG or
//! SVG; how large, how compressed and with the paper or without it.
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::draw_cmds::DrawCmd;
use super::objects::trim;
use super::*;
use crate::ui::numbered::{self, Numbered};

const WHAT: u8 = 10;
const FORMAT: u8 = 11;
const BY: u8 = 12;
const SIZE: u8 = 13;
const QUALITY: u8 = 14;
const CLEAR: u8 = 15;
/// Most pixels on a side (as `Map::from_page`) and in all.
const MAX_SIDE: f32 = 8000.;
const MAX_PIXELS: f32 = 40e6;
const FORMATS: [&str; 3] = ["png", "jpg", "svg"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Page,
    All,
    Selection,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui::impress) enum Measure {
    /// Pixels per inch.
    Resolution(f32),
    Width(f32),
    Height(f32),
}
/// An export already chosen, waiting for the name of the file.
#[derive(Clone, Debug)]
pub(in crate::ui) struct Job {
    what: What,
    ids: Vec<u32>,
    format: usize,
    measure: Measure,
    quality: u8,
    clear: bool,
    /// The file chooser still has to open.
    ask: bool,
}

struct ImageDialog {
    whats: Vec<What>,
    what: usize,
    ids: Vec<u32>,
    format: usize,
    by: usize,
    clear: bool,
    page: (f32, f32),
    selection: (f32, f32),
    drawing: bool,
}

/// Pixels of a page of that many points.
pub(in crate::ui::impress) fn pixels((w, h): (f32, f32), m: Measure) -> (usize, usize) {
    let (w, h) = (w.max(1.), h.max(1.));
    let k = match m {
        Measure::Resolution(r) => r / 72.,
        Measure::Width(x) => x / w,
        Measure::Height(x) => x / h,
    };
    let k = k.min(MAX_SIDE / w.max(h)).min((MAX_PIXELS / (w * h)).sqrt()).max(1e-4);
    (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1))
}

impl ImageDialog {
    fn measure(&self, d: &Dialog) -> Option<Measure> {
        let n = number(d.text(SIZE)).filter(|n| (1. ..=8000.).contains(n))? as f32;
        Some(match self.by {
            0 => Measure::Resolution(n),
            1 => Measure::Width(n),
            _ => Measure::Height(n),
        })
    }
    fn points(&self) -> (f32, f32) {
        if self.whats[self.what] == What::Selection { self.selection } else { self.page }
    }
}

impl App {
    /// The dialog, for the slide or page in view or for `all` of them. It changes nothing, so
    /// what is open only to read has it too.
    pub(in crate::ui::impress) fn open_image_dialog(&mut self, all: bool) {
        let ids = self.affected();
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        let i = v.current;
        let (page, drawing) = (v.sizes(), v.is_drawing());
        let selection = v.editor.as_mut().filter(|_| !ids.is_empty()).and_then(|e| e.draw(i, fonts).ok()).and_then(|(p, s)| draw_export::crop(&p, &s, &ids)).map(|p| (p.width, p.height));
        let mut whats = vec![What::Page];
        if v.num() > 1 {
            whats.push(What::All);
        }
        if selection.is_some() {
            whats.push(What::Selection);
        }
        // A page is of a size in centimetres; a slide is for a screen, and is asked for in pixels.
        let (by, size) = if drawing { (0, "150".to_string()) } else { (1, crate::ui::impress::more::PNG_WIDTH.to_string()) };
        let d = ImageDialog { what: usize::from(all && v.num() > 1), whats, ids, format: 0, by, clear: false, page, selection: selection.unwrap_or(page), drawing };
        self.open_dialog(Box::new(d), vec![(SIZE, size), (QUALITY, "90".into())], WHAT);
    }
    /// The file chooser of an export chosen in the dialog, once.
    pub(in crate::ui) fn ask_image(&mut self) -> Option<WindowCommand> {
        if let Some(c) = self.ask_page_files() {
            return Some(c);
        }
        let v = self.slides()?;
        let i = v.current;
        let j = v.extra.export.as_mut().filter(|j| j.ask)?;
        j.ask = false;
        let (what, ext) = (j.what, FORMATS[j.format]);
        let p = self.tabs.get(self.current)?;
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
        let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        let name = match what {
            What::Page => format!("{base}-{}.{ext}", i + 1),
            What::All => format!("{base}-1.{ext}"),
            What::Selection => format!("{base}-{}.{ext}", crate::lang::tr("seleccion")),
        };
        Some(WindowCommand::SaveAs { id: p.id, name, folder, pdf: false, purpose: SavePurpose::Export(ext) })
    }
    /// Writes the export chosen in the dialog, if there is one. Says whether it did.
    pub(in crate::ui) fn export_job(&mut self, path: &Path) -> bool {
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return false };
        let Some(j) = v.extra.export.take().filter(|j| !j.ask) else { return false };
        let (ext, slides) = (written(path), !v.is_drawing());
        let named = if j.what == What::All { unnumbered(path, v.num()) } else { path.to_path_buf() };
        let path = named.as_path();
        let mut one = |p: &Page, to: &Path| -> Result<(), String> {
            if ext == "svg" {
                return ooxml::save_atomic(to, super::svg::from_page(p).as_bytes()).map_err(|e| e.to_string());
            }
            let size = pixels((p.width, p.height), j.measure);
            if j.clear && ext == "png" {
                return save_clear(p, size, &mut self.painter, to);
            }
            save(&Map::from_page(p, size.0, size.1, 0xFFFFFF, &mut self.painter), to, j.quality)
        };
        let r: Result<usize, String> = match j.what {
            What::Page => match v.page(v.current, fonts) {
                Some(p) => one(&p, path).map(|_| 1),
                None => return true,
            },
            What::Selection => {
                let i = v.current;
                match v.editor.as_mut().map(|e| e.draw(i, fonts)) {
                    Some(Ok((p, s))) => draw_export::crop(&p, &s, &j.ids).ok_or_else(|| "las formas ya no están".to_string()).and_then(|p| one(&p, path)).map(|_| 1),
                    Some(Err(e)) => Err(e),
                    None => return true,
                }
            }
            What::All => {
                (0..v.num()).try_fold(0, |n, i| {
                    let Some(p) = v.page(i, fonts) else { return Ok(n) };
                    one(&p, &numbered::name(path, i, 0, &ext)).map(|_| n + 1)
                })
            }
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match r {
            Ok(1) if j.what == What::All && slides => self.notify(trf!("Exportada 1 diapositiva junto a {}", name)),
            Ok(1) if j.what == What::All => self.notify(trf!("Exportada 1 página junto a {}", name)),
            Ok(n) if j.what == What::All && slides => self.notify(trf!("Exportadas {} diapositivas junto a {}", n, name)),
            Ok(n) if j.what == What::All => self.notify(trf!("Exportadas {} páginas junto a {}", n, name)),
            Ok(_) => self.notify(trf!("Exportada la imagen {}", name)),
            Err(e) => self.notify(trf!("No se ha exportado: {}", e)),
        }
        true
    }
}

/// The name proposed for all the pages ends in the number of the first: that goes. A larger
/// number (a year) is part of the name.
fn unnumbered(path: &Path, pages: usize) -> PathBuf {
    let base = path.file_stem().unwrap_or_default().to_string_lossy();
    match base.rsplit_once('-').filter(|x| !x.0.is_empty() && x.1.parse::<usize>().is_ok_and(|n| (1..=pages).contains(&n))) {
        Some((base, _)) => {
            let mut name = std::ffi::OsString::from(base);
            if let Some(e) = path.extension() {
                name.push(".");
                name.push(e);
            }
            path.with_file_name(name)
        }
        None => path.into(),
    }
}
/// The extension written rules: it may have been changed in the file chooser.
fn written(path: &Path) -> String {
    let e = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if e == "jpeg" { "jpg".into() } else { e }
}
impl SlidesView {
    /// The pictures of an export of all the pages, by either of its two ways.
    pub(in crate::ui) fn all_as_pictures(&self, asked: &Path) -> Option<Numbered> {
        let ext = Some(written(asked)).filter(|e| FORMATS.contains(&e.as_str()))?;
        let pages = (0..self.num()).collect();
        self.extra.export.as_ref().filter(|j| !j.ask && j.what == What::All).map(|_| Numbered { path: unnumbered(asked, self.num()), ext, pages, clicks: false })
    }
}
impl App {
    /// The file chooser was closed: the next picture is not one of those.
    pub(in crate::ui) fn forget_pictures(&mut self, id: u64) {
        if let Some(View::Slides(v)) = self.tabs.iter_mut().find(|p| p.id == id).map(|p| &mut p.view) {
            v.extra.export = None;
        }
    }
}

/// Writes a page as a PNG in which what has nothing is transparent.
pub(super) fn save_clear(p: &Page, (w, h): (usize, usize), painter: &mut Painter, to: &Path) -> Result<(), String> {
    write(to, &clear_pixels(p, (w, h), painter), w, h, image::ExtendedColorType::Rgba8, 100)
}
/// The red, green, blue and opacity of each pixel of a page.
pub(in crate::ui) fn clear_pixels(p: &Page, (w, h): (usize, usize), painter: &mut Painter) -> Vec<u8> {
    let mut over = |color: u32| Map::from_page(p, w, h, color, painter);
    let (light, dark) = (over(0xFFFFFF), over(0));
    render::clear::pixels(&light.px, &dark.px)
}
/// Writes a drawing as PNG or, if the name says so, as JPG of that quality.
pub(in crate::ui) fn save(m: &Map, path: &Path, quality: u8) -> Result<(), String> {
    write(path, &render::canvas::rgb8(&m.px), m.w, m.h, image::ExtendedColorType::Rgb8, quality)
}
fn write(path: &Path, px: &[u8], w: usize, h: usize, kind: image::ExtendedColorType, quality: u8) -> Result<(), String> {
    let jpg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let (w, h) = (w as u32, h as u32);
    let b = if jpg { render::image_write::jpeg(px, w, h, kind, quality.clamp(1, 100)) } else { render::image_write::png(px, w, h, kind) };
    let r = b.ok_or_else(|| "no se ha podido hacer".to_string()).and_then(|b| std::fs::write(&tmp, b).map_err(|e| e.to_string()));
    r.and_then(|_| std::fs::rename(&tmp, path).map_err(|e| e.to_string())).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

impl Content for ImageDialog {
    fn title(&self) -> String {
        "Exportar como imagen".into()
    }
    // Its row has no name: it is the size, said as the one over it says.
    fn list_name(&self, id: u8) -> &'static str {
        if id == SIZE { "Tamaño" } else { "" }
    }
    fn width(&self) -> f32 {
        440.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Exportar…")
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(170., vec![vec![Control::Label(s.into())]]);
        let list = |s: &[&str]| s.iter().map(|s| crate::lang::tr(s).to_string()).collect::<Vec<_>>();
        let whats: Vec<&str> = self.whats.iter().map(|w| match w {
            What::Page if self.drawing => "Esta página",
            What::All if self.drawing => "Todas las páginas",
            What::Page => "Esta diapositiva",
            What::All => "Todas las diapositivas",
            What::Selection => "Lo elegido",
        }).collect();
        let mut v = vec![
            vec![tag(if self.drawing { "Páginas" } else { "Diapositivas" }), Control::Dropdown { id: WHAT, width: 210., options: list(&whats), selected: self.what }],
            vec![tag("Formato"), Control::Dropdown { id: FORMAT, width: 210., options: list(&["PNG, sin pérdidas", "JPG, para fotos", "SVG, vectorial"]), selected: self.format }],
        ];
        if self.format < 2 {
            v.push(vec![tag("Tamaño"), Control::Dropdown { id: BY, width: 210., options: list(&["Por la resolución (ppp)", "Por el ancho (píxeles)", "Por el alto (píxeles)"]), selected: self.by }]);
            let size = self.measure(d).map(|m| pixels(self.points(), m));
            v.push(vec![tag(""), Control::TextField { id: SIZE, width: 70. }, Control::Muted(size.map_or(String::new(), |(w, h)| trf!("{} × {} píxeles", w, h)))]);
        }
        match self.format {
            0 => v.push(vec![tag(""), Control::Checkbox { id: CLEAR, text: "Fondo transparente".into(), on: self.clear }]),
            1 => v.push(vec![tag("Calidad (1 a 100)"), Control::TextField { id: QUALITY, width: 70. }]),
            _ => {}
        }
        v
    }
    fn touch(&mut self, _app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(WHAT, k) => {
                self.what = k as usize % self.whats.len();
                // Shapes alone have no page behind.
                self.clear = self.whats[self.what] == What::Selection;
            }
            Act::Choose(FORMAT, k) => self.format = k as usize % FORMATS.len(),
            Act::Choose(BY, k) => {
                // The same size, said the other way.
                if let Some((w, h)) = self.measure(d).map(|m| pixels(self.points(), m)) {
                    d.set(SIZE, &match k {
                        0 => trim((h as f32 / self.points().1.max(1.) * 72.).round()),
                        1 => w.to_string(),
                        _ => h.to_string(),
                    });
                }
                self.by = k as usize % 3;
            }
            Act::Toggle(CLEAR) => self.clear = !self.clear,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let no = |id: u8, lo: u32, hi: u32| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), lo, hi);
        let measure = if self.format < 2 { self.measure(d).ok_or_else(|| no(SIZE, 1, 8000))? } else { Measure::Resolution(72.) };
        let quality = if self.format == 1 { whole(number(d.text(QUALITY)).filter(|q| (1. ..=100.).contains(q)).ok_or_else(|| no(QUALITY, 1, 100))?)? as u8 } else { 90 };
        let v = app.slides().ok_or("no se puede exportar")?;
        v.extra.export = Some(Job { what: self.whats[self.what], ids: self.ids.clone(), format: self.format, measure, quality, clear: self.clear, ask: true });
        Ok(())
    }
}
/// The entry of the File menu that opens the dialog.
pub(super) fn entry() -> bar::Choice {
    op("Exportar como imagen…", "", Action::Impress(Op::Drawing(OpD::Tool(DrawCmd::ImageDialog))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_transparency() {
        assert_eq!(pixels((720., 360.), Measure::Resolution(144.)), (1440, 720));
        assert_eq!(pixels((720., 360.), Measure::Width(100.)), (100, 50));
        assert_eq!(pixels((720., 360.), Measure::Height(100.)), (200, 100));
        assert_eq!(pixels((720., 10.), Measure::Resolution(8000.)).0, 8000);
        let (w, h) = pixels((842., 595.), Measure::Resolution(1200.));
        assert!(w * h <= 40_100_000);
        // Nothing, opaque red, and half a black.
        assert_eq!(render::clear::pixels(&[0xFFFFFF, 0xFF0000, 0x808080], &[0, 0xFF0000, 0x000000]), [0, 0, 0, 0, 255, 0, 0, 255, 0, 0, 0, 127]);
    }
}
