//! Pictures written many at a time from one name: `name-1.png`, `name-2.png`… The file chooser
//! has only asked about `name.png`, so those that are there already are asked about here.
use super::file::{Prompt, OVER};
use super::*;
use std::collections::{BTreeSet, HashSet};

/// Where page `k` goes, after `click` clicks if there are any: `name-3.png`, `name-3-2.png`.
pub(super) fn name(path: &Path, k: usize, click: usize, ext: &str) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let step = if click == 0 { String::new() } else { format!("-{click}") };
    path.with_file_name(format!("{stem}-{}{step}.{ext}", k + 1))
}
/// What is going to be written with those names.
pub(super) struct Numbered {
    pub path: PathBuf,
    pub ext: String,
    pub pages: Vec<usize>,
    /// Also one after each click.
    pub clicks: bool,
}
impl Numbered {
    /// The ones that there are already: which page and after how many clicks. The folder is read
    /// once, and nothing is drawn.
    fn there(&self) -> BTreeSet<(usize, usize)> {
        let pages: HashSet<usize> = self.pages.iter().copied().collect();
        // Whether two names are the same file is for the disk to say.
        let is = |x: &(usize, usize)| pages.contains(&x.0) && name(&self.path, x.0, x.1, &self.ext).symlink_metadata().is_ok();
        let folder = self.path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let Ok(files) = std::fs::read_dir(folder) else {
            return pages.iter().map(|k| (*k, 0)).filter(is).collect();
        };
        let number = |s: &str| s.parse::<usize>().ok().filter(|n| *n > 0);
        let mut found = BTreeSet::new();
        for f in files.flatten() {
            let f = f.file_name();
            let f = f.to_string_lossy();
            let Some((stem, last)) = f.rsplit_once('.').filter(|x| x.1.eq_ignore_ascii_case(&self.ext)).and_then(|x| x.0.rsplit_once('-')) else { continue };
            let Some(last) = number(last) else { continue };
            found.extend(Some((last - 1, 0)).filter(is));
            let page = stem.rsplit_once('-').and_then(|x| number(x.1)).filter(|_| self.clicks);
            found.extend(page.map(|k| (k - 1, last)).filter(is));
        }
        found
    }
}

impl App {
    /// The pictures that are about to be written from the name chosen, if it is not only one.
    fn numbered(&self, id: u64, purpose: SavePurpose, asked: &Path) -> Option<Numbered> {
        let View::Slides(v) = &self.tabs.iter().find(|p| p.id == id)?.view else { return None };
        match purpose {
            SavePurpose::Film => v.film_pictures(asked),
            SavePurpose::Plain if !self.wants_pdf => v.all_as_pictures(asked),
            SavePurpose::Export(ext) => v.all_as_pictures(&super::password::exported(asked, ext)),
            _ => None,
        }
    }
    /// Some of those pictures are there already, and nobody has been asked about them: asks. `None`:
    /// it is only one file, that has to be asked about in its own way.
    pub(super) fn asks_numbered(&mut self, id: u64, purpose: SavePurpose, asked: &Path) -> Option<bool> {
        let n = self.numbered(id, purpose, asked)?;
        let mut there = n.there();
        // The chooser did ask about this one.
        there.retain(|x| name(&n.path, x.0, x.1, &n.ext) != asked);
        if let Some(View::Slides(v)) = self.tabs.iter_mut().find(|p| p.id == id).map(|p| &mut p.view) {
            // No slide has a picture for more clicks than it has.
            there.retain(|x| x.1 == 0 || v.editor.as_mut().is_none_or(|e| x.1 <= e.effects(x.0).len()));
        }
        if there.is_empty() {
            return Some(false);
        }
        let beside = asked.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.shared.files.over = Some((id, purpose, asked.to_path_buf()));
        let (text, detail) = match there.len() {
            1 => (trf!("Ya hay un archivo con uno de esos nombres junto a {}. ¿Reemplazarlo?", beside), "Si lo reemplazas, se pierde lo que tiene."),
            n => (trf!("Ya hay {} archivos con esos nombres junto a {}. ¿Reemplazarlos?", n, beside), "Si los reemplazas, se pierde lo que tienen."),
        };
        self.prompt = Some(Prompt {
            de: Some(id),
            text,
            detail: detail.into(),
            buttons: vec![("Cancelar", Action::Cancelled), ("Reemplazar", OVER)],
        });
        Some(true)
    }
}

#[cfg(test)]
#[path = "numbered_tests.rs"]
mod tests;
