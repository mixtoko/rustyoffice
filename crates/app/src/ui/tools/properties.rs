//! File > Properties: title, subject, author, keywords, comments and category, with the
//! dates and the statistics. Edits wait in the tab and are written with the next save, into
//! `docProps/core.xml` or `meta.xml` (see `ooxml::properties`).
use super::super::dialog::{Content, Control, Dialog};
use super::*;
use ooxml::properties::{self as props, Properties};
use ooxml::Package;

/// The fields, with their control ids.
const FIELDS: [(u8, &str); 6] = [(1, "Título"), (2, "Asunto"), (3, "Autor"), (4, "Palabras clave"), (5, "Comentarios"), (6, "Categoría")];

struct PropertiesDialog {
    before: Properties,
    data: Vec<String>,
}

fn value(p: &Properties, id: u8) -> &str {
    match id {
        1 => &p.title,
        2 => &p.subject,
        3 => &p.author,
        4 => &p.words,
        5 => &p.comments,
        _ => &p.category,
    }
}
/// `2020-01-02T03:04:05Z` → `2020-01-02 03:04`.
fn date(s: &str) -> String {
    let s = s.trim().trim_end_matches('Z');
    let (d, h) = s.split_once('T').unwrap_or((s, ""));
    format!("{d} {}", h.get(..5).unwrap_or(h)).trim().to_string()
}

/// The properties a tab has now: its pending edits, or those of its file.
pub(in crate::ui) fn from_tab(p: &Tab) -> Properties {
    if let Some(x) = &p.props {
        return x.0.clone();
    }
    from_file(&p.path)
}
fn from_file(r: &Path) -> Properties {
    if r.as_os_str().is_empty() || crate::formats::read_only(r) {
        return Properties::default();
    }
    if crate::formats::own_rtf(r) {
        return crate::formats::package(r).map(|(mut q, _)| props::read(&mut q)).unwrap_or_default();
    }
    Package::open(r).map(|mut q| props::read(&mut q)).unwrap_or_default()
}

/// What to write in `target`: like `formats::for_saving`, with the properties. Those of an
/// OpenDocument file go on even if nobody touched them: the translation only carries a few.
pub(in crate::ui) fn for_saving(target: &Path, own: &Path, pending_items: Option<&Properties>, ooxml: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    let era_odf = crate::formats::odf(own).is_some();
    let ext = target.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let to_odf = matches!(ext.as_str(), "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg") || target == own && era_odf;
    let font = pending_items.cloned().or_else(|| era_odf.then(|| from_file(own)));
    let mut warnings = vec![];
    let no_van = "las propiedades del documento no se han podido guardar";
    let ooxml = match &font {
        Some(p) => match props::set_in_ooxml(ooxml.clone(), p) {
            Ok(b) => b,
            Err(_) => {
                warnings.push(no_van.to_string());
                ooxml
            }
        },
        None => ooxml,
    };
    // To OpenDocument: all of them, from the document itself if nothing else says.
    let for_odf = match (&font, to_odf) {
        (Some(p), true) => Some(p.clone()),
        (None, true) => Package::from_bytes(ooxml.clone()).ok().map(|mut q| props::read(&mut q)),
        _ => None,
    };
    let (mut b, mut lost) = crate::formats::for_saving(target, own, ooxml)?;
    if let Some(p) = for_odf.filter(|_| odf::kind(&b).is_some()) {
        match props::set_in_odf(b.clone(), &p) {
            Ok(x) => b = x,
            Err(_) => warnings.push(no_van.to_string()),
        }
    }
    lost.extend(warnings);
    Ok((b, lost))
}

impl App {
    pub(in crate::ui) fn open_properties(&mut self) {
        let Some(p) = self.tabs.get(self.current) else { return };
        if !matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_)) || p.is_loading {
            return;
        }
        let before = from_tab(p);
        let mut data = vec![];
        if !before.created.is_empty() {
            data.push(trf!("Creado: {}", date(&before.created)));
        }
        if !before.modified.is_empty() {
            let by = if before.last.is_empty() { String::new() } else { trf!(" por {}", before.last) };
            data.push(trf!("Modificado: {}", date(&before.modified)) + &by);
        }
        if let Ok(m) = std::fs::metadata(&p.path) {
            let kb = m.len().div_ceil(1024);
            data.push(trf!("Tamaño: {} KB", kb) + "    " + &p.path.display().to_string());
        }
        // They go in the file with who made them and what there was before.
        if let View::Sheet(v) = &p.view {
            if let Some(n) = v.workbook.changes.as_ref().map(|t| t.list().len()).filter(|n| *n > 0) {
                data.push(trf!("Cambios registrados, con su autor y lo que había antes: {}", n));
            }
        }
        let stats = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) => {
                let pages = if v.pages.len() == 1 { crate::lang::tr("1 página").to_string() } else { trf!("{} páginas", v.pages.len()) };
                // Only the totals: a selection would change the count.
                v.word_count().filter(|r| !r.contains('/')).map_or(pages.clone(), |r| format!("{pages}, {r}"))
            }
            Some(View::Sheet(v)) => {
                let n = v.workbook.sheets.len();
                let cells = v.sheet().map_or(0, |h| h.num_cells());
                let sheets = if n == 1 { crate::lang::tr("1 hoja").to_string() } else { trf!("{} hojas", n) };
                format!("{sheets}, {}", trf!("{} celdas con datos en esta", cells))
            }
            Some(View::Slides(v)) => {
                let n = v.num();
                match (v.is_drawing(), n) {
                    (true, 1) => crate::lang::tr("1 página").to_string(),
                    (true, n) => trf!("{} páginas", n),
                    (false, 1) => crate::lang::tr("1 diapositiva").to_string(),
                    (false, n) => trf!("{} diapositivas", n),
                }
            }
            _ => String::new(),
        };
        data.push(trf!("Estadísticas: {}", stats));
        let fields = FIELDS.iter().map(|(id, _)| (*id, value(&before, *id).to_string())).collect();
        self.open_dialog(Box::new(PropertiesDialog { before, data }), fields, 1);
    }
}

impl Content for PropertiesDialog {
    fn title(&self) -> String {
        crate::lang::tr("Propiedades del documento").to_string()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut f: Vec<Vec<Control>> = FIELDS
            .iter()
            .map(|(id, s)| vec![Control::Column(130., vec![vec![Control::Label(s.to_string())]]), Control::TextField { id: *id, width: 390. }])
            .collect();
        f.extend(self.data.iter().map(|s| vec![Control::Muted(s.clone())]));
        f.push(vec![Control::Muted(crate::lang::tr("Los cambios se guardan con el documento.").to_string())]);
        f
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let t = |id: u8| d.text(id).trim().to_string();
        let new = Properties { title: t(1), subject: t(2), author: t(3), words: t(4), comments: t(5), category: t(6), ..self.before.clone() };
        if new == self.before {
            return Ok(());
        }
        app.check_lock()?;
        let p = app.tabs.get_mut(app.current).ok_or("no hay documento")?;
        p.props = Some(Box::new((new, true)));
        super::super::impress::names::tell(p);
        App::tell_word(p, &mut app.fonts);
        p.note = Some(crate::lang::tr("Propiedades cambiadas: se guardan con el documento").to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(date("2020-01-02T03:04:05Z"), "2020-01-02 03:04");
        assert_eq!(date("2020-01-02"), "2020-01-02");
    }

    #[test]
    fn edited_and_saved() {
        let d = testdir::TempDir::new("properties");
        std::fs::create_dir_all(&d).unwrap();
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.key(Key::Char('h'), Mods::default(), Some("h"));
        b.app.open_properties();
        assert!(b.app.dialog.is_some());
        b.paint();
        for c in "Mi informe".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        // Tab to the keywords.
        for _ in 0..3 {
            b.app.key(Key::Tab, Mods::default(), None);
            b.paint();
        }
        for c in "uno, dos".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.dialog.is_none());
        let p = &b.app.tabs[b.app.current];
        assert!(p.is_modified());
        assert_eq!(p.props.as_ref().map(|x| x.0.title.as_str()), Some("Mi informe"));
        // Saved as DOCX and as ODT, they are in the file; saved again, they stay.
        for n in ["a.docx", "a.docx", "a.odt", "a.odt"] {
            let r = d.join(n);
            b.app.save_to(b.app.tabs[b.app.current].id, r.clone());
            let mut q = Package::open(&r).unwrap();
            let x = props::read(&mut q);
            assert_eq!((x.title.as_str(), x.words.as_str()), ("Mi informe", "uno, dos"), "{n}");
            assert!(!b.app.tabs[b.app.current].is_modified(), "{n}");
        }
        // Reading it back, the dialog shows them.
        b.app.open_properties();
        assert_eq!(b.app.dialog.as_ref().map(|d| d.text(4).to_string()), Some("uno, dos".into()));
        b.app.key(Key::Esc, Mods::default(), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn opendocument_keeps_its_own() {
        let d = testdir::TempDir::new("properties-odt");
        std::fs::create_dir_all(&d).unwrap();
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), "Hola", &[]).unwrap();
        let odt = odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes;
        let p = Properties { title: "T".into(), subject: "S".into(), words: "k1, k2".into(), comments: "C".into(), category: "Acta & más".into(), ..Default::default() };
        // Twice, and it is there only once.
        let odt = props::set_in_odf(odt, &p).unwrap();
        let r = d.join("x.odt");
        std::fs::write(&r, props::set_in_odf(odt, &p).unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.open(r.clone());
        b.wait();
        b.app.key(Key::Char('a'), Mods::default(), Some("a"));
        b.app.save_to(b.app.tabs[b.app.current].id, r.clone());
        let x = props::read(&mut Package::open(&r).unwrap());
        assert_eq!((x.title, x.subject, x.words, x.comments, x.category), ("T".into(), "S".into(), "k1, k2".into(), "C".into(), "Acta & más".into()));
        let meta = String::from_utf8(Package::open(&r).unwrap().part("meta.xml").unwrap()).unwrap();
        assert_eq!(meta.matches("meta:name=\"Category\"").count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
