//! A page of a text, or of a sheet as it is printed, as a picture. A copy: the document stays as it was.
use super::*;
use crate::sheet_view::pages::SheetPages;
use crate::ui::impress::more::save_page;
use std::sync::atomic::AtomicBool;

/// Pixels in a point, for 200 to the inch.
const SCALE: f32 = 200. / 72.;
const MOST: f32 = 8000.;

impl App {
    /// The save dialog for the picture: the answer goes through Save As.
    pub(super) fn request_page_image(&mut self) -> Option<WindowCommand> {
        let p = self.tabs.get(self.current).filter(|p| !p.is_loading)?;
        let n = match &p.view {
            View::Word(v) if v.slides.is_none() => v.shown_page() + 1,
            View::Sheet(_) => 1,
            _ => return None,
        };
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
        let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        Some(WindowCommand::SaveAs { id: p.id, name: format!("{base}-{n}.png"), folder, pdf: false, purpose: SavePurpose::Export("png") })
    }
    /// Writes the page in sight, or the first one of the sheet or of what is selected in it.
    pub(in crate::ui) fn export_page_image(&mut self, path: PathBuf) {
        self.as_printed();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let Some(p) = self.tabs.get(self.current) else { return };
        let (page, i, all) = match &p.view {
            View::Word(v) => {
                let i = v.shown_page();
                (v.pages.get(i).cloned(), i, v.pages.len())
            }
            View::Sheet(v) => {
                let one = |r: &::spreadsheet::Range| r.f0 == r.f1 && r.c0 == r.c1 || v.sheet().is_some_and(|h| h.merged_at(r.f0, r.c0) == Some(*r));
                let only = v.selection().map(|s| s.0).filter(|r| !one(r));
                let (book, edited, idx, title) = (v.workbook.clone(), p.editor.is_some(), v.idx, p.title.clone());
                let drawn = catch_unwind(AssertUnwindSafe(|| {
                    let l = SheetPages::new(book, edited, &[idx], &title, &AtomicBool::new(false), only);
                    (layout::PageList::page(&l, 0).map(|g| g.into_owned()), layout::PageList::len(&l))
                }));
                let (g, all) = drawn.unwrap_or_default();
                (g, 0, all)
            }
            _ => return,
        };
        let r = match page {
            None => Err(crate::lang::tr("no hay ninguna página").to_string()),
            Some(g) => {
                let k = SCALE.min(MOST / g.width.max(g.height).max(1.));
                let side = |v: f32| (v * k).round().max(1.) as usize;
                save_page(&g, (side(g.width), side(g.height)), &path, &mut self.painter)
            }
        };
        self.notify(match r {
            Ok(()) if all > 1 => trf!("Exportada la página {} de {} a {}", i + 1, all, name),
            Ok(()) => trf!("Exportada la página {} a {}", i + 1, name),
            Err(e) => trf!("No se ha exportado: {}", e),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn dark(p: &Path) -> (u32, u32, usize) {
        let m = image::load_from_memory(&std::fs::read(p).unwrap()).unwrap().to_luma8();
        (m.width(), m.height(), m.pixels().filter(|x| x.0[0] < 100).count())
    }
    #[test]
    fn pages_of_a_text_and_of_a_sheet() {
        let d = testdir::TempDir::new("page-image");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Bench::new();
        b.app.new_document();
        "hola".chars().for_each(|c| { b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string())); });
        let id = b.app.tabs[0].id;
        let Some(WindowCommand::SaveAs { name, .. }) = b.app.make(Action::Shared(Cmd::File(files::Op::PageImage))) else { panic!("asks where") };
        assert!(name.ends_with("-1.png"), "{name}");
        for n in ["a.png", "a.jpg", "a.svg"] {
            b.app.save_to(id, d.join(n));
        }
        // The document is still a new one, with its changes.
        assert!(b.app.tabs[0].path.as_os_str().is_empty() && b.app.tabs[0].is_modified());
        let (w, h, ink) = dark(&d.join("a.png"));
        assert!(h > w && w > 1500 && ink > 100 && ink < 20_000, "{w} x {h}, {ink}");
        assert_eq!(dark(&d.join("a.jpg")).0, w);
        assert!(std::fs::read_to_string(d.join("a.svg")).unwrap().contains("<svg"));
        let mut b = Bench::new();
        b.app.new_workbook();
        b.app.key(Key::Char('7'), Mods::default(), Some("7"));
        b.key(Key::Enter, false);
        let id = b.app.tabs[0].id;
        b.app.save_to(id, d.join("b.png"));
        assert!(dark(&d.join("b.png")).2 > 20, "{:?}", b.app.tabs[0].note);
    }
}
