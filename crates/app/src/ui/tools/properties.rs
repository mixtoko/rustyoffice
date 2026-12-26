//! File > Properties: title, subject, author, keywords, comments and category, with the
//! dates and the statistics. Edits wait in the tab and are written with the next save, into
//! `docProps/core.xml` or `meta.xml` (see `ooxml::properties`).
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::shared::forms::{date_text, read_date};
use super::*;
use ooxml::custom::{self, Change, Kind, Property};
use ooxml::private::People;
use ooxml::properties::{self as props, Properties};
use ooxml::Package;
use std::sync::Arc;

/// The fields, with their control ids.
const FIELDS: [(u8, &str); 6] = [(1, "Título"), (2, "Asunto"), (3, "Autor"), (4, "Palabras clave"), (5, "Comentarios"), (6, "Categoría")];

const PAGE: u8 = 10;
const LIST: u8 = 11;
const NAME: u8 = 12;
const KIND: u8 = 13;
const VALUE: u8 = 14;
const YES: u8 = 15;
const PUT: u8 = 16;
const REMOVE: u8 = 17;
const KINDS: [(&str, Kind); 4] = [("Texto", Kind::Text), ("Número", Kind::Number), ("Fecha", Kind::Date), ("Sí o no", Kind::YesNo)];

struct PropertiesDialog {
    before: Properties,
    data: Vec<String>,
    /// Those that the document makes up: as its file has them, and as they are now. `None` if it cannot have any.
    file: Option<Vec<Property>>,
    own: Vec<Property>,
    custom: bool,
    at: usize,
    kind: usize,
    yes: bool,
}

/// What it says, as it is written here.
fn shown(p: &Property) -> String {
    match p.kind {
        Kind::Number => crate::regional::decimal(p.value.clone()),
        Kind::YesNo => crate::lang::tr(if p.value == "true" { "Sí" } else { "No" }).into(),
        Kind::Date => custom::date(&p.value).and_then(|(y, m, d)| document::fields::days(y, m, d)).map_or_else(|| p.value.clone(), date_text),
        Kind::Text => p.value.clone(),
    }
}
/// What has to change for those of `from` to be those of `to`.
fn changes(from: &[Property], to: &[Property]) -> Vec<Change> {
    let gone = from.iter().filter(|p| !to.iter().any(|x| custom::same(&x.name, &p.name))).map(|p| Change { name: p.name.clone(), to: None });
    gone.chain(to.iter().filter(|p| !from.contains(p)).map(|p| Change { name: p.name.clone(), to: Some(p.clone()) })).collect()
}
fn own_of_tab(p: &mut Tab) -> Option<Vec<Property>> {
    if let View::Word(v) = &mut p.view {
        if let Some(e) = v.editor_mut() {
            return (!crate::formats::own_rtf(&p.path) && crate::formats::plain(&p.path).is_none()).then(|| e.custom_data().properties);
        }
    }
    if p.path.as_os_str().is_empty() {
        return Some(vec![]);
    }
    if crate::formats::read_only(&p.path) || crate::formats::own_rtf(&p.path) {
        return None;
    }
    Package::open(&p.path).ok().map(|mut q| props::own(&mut q))
}
impl PropertiesDialog {
    fn show(&mut self, d: &mut Dialog) {
        let p = self.own.get(self.at).cloned().unwrap_or_default();
        self.kind = KINDS.iter().position(|k| k.1 == p.kind).unwrap_or(0);
        self.yes = p.value == "true";
        d.set(NAME, &p.name);
        d.set(VALUE, &if p.kind == Kind::YesNo { String::new() } else { shown(&p) });
    }
    /// Puts the one that is written, in place of the one that there was with that name.
    fn put(&mut self, d: &Dialog) -> Result<(), String> {
        let name = custom::name(d.text(NAME));
        if name.is_empty() {
            return Err("Escribe un nombre".into());
        }
        let old = self.own.iter().position(|p| custom::same(&p.name, &name));
        let kind = KINDS[self.kind].1;
        let text = d.text(VALUE).trim();
        // Without touching it, a date keeps its time and a number all its digits.
        if old.is_some_and(|k| self.own[k].name == name && self.own[k].kind == kind && if kind == Kind::YesNo { (self.own[k].value == "true") == self.yes } else { shown(&self.own[k]) == text }) {
            return Ok(());
        }
        if old.is_none() && self.own.len() >= custom::MAX {
            return Err("No caben más propiedades".into());
        }
        let value = match kind {
            Kind::Text => text.to_string(),
            Kind::YesNo => self.yes.to_string(),
            Kind::Number => ooxml::word_fields::parse_number(text).filter(|_| !text.ends_with('%')).ok_or_else(|| trf!("«{}» no es un número", text))?.to_string(),
            Kind::Date => {
                let days = read_date(text).ok_or_else(|| trf!("«{}» no es una fecha", text))?;
                let (y, m, d) = document::fields::civil(days);
                format!("{y:04}-{m:02}-{d:02}")
            }
        };
        let p = Property::new(&name, kind, &value).ok_or("Escribe un nombre")?;
        self.at = old.unwrap_or(self.own.len());
        self.own.splice(self.at..self.at + old.is_some() as usize, [p]);
        Ok(())
    }
    fn page(&self) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(70., vec![vec![Control::Label(s.into())]]);
        let list = self.own.iter().map(|p| format!("{} = {}", p.name, shown(p).chars().take(60).collect::<String>().replace('\n', " "))).collect();
        let value = if KINDS[self.kind].1 == Kind::YesNo {
            Control::Dropdown { id: YES, width: 110., options: ["Sí", "No"].map(|s| crate::lang::tr(s).to_string()).to_vec(), selected: !self.yes as usize }
        } else {
            Control::TextField { id: VALUE, width: 190. }
        };
        let form = vec![
            vec![tag("Nombre"), Control::TextField { id: NAME, width: 190. }],
            vec![tag("Tipo"), Control::Dropdown { id: KIND, width: 110., options: KINDS.map(|k| crate::lang::tr(k.0).to_string()).to_vec(), selected: self.kind }],
            vec![tag("Valor"), value],
            vec![Control::Button { id: PUT, text: "Poner".into() }, Control::Button { id: REMOVE, text: "Quitar".into() }],
        ];
        vec![vec![Control::List { id: LIST, width: 240., rows: 7, options: list, selected: self.at }, Control::Column(270., form)]]
    }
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
/// Those that go in a PDF of the tab: without the author when personal data is taken out, as the settings or the
/// file itself say. The author of a text is also known without a file.
pub(in crate::ui) fn for_pdf(p: &Tab) -> Properties {
    let mut x = from_tab(p);
    if x.author.trim().is_empty() {
        if let View::Word(v) = &p.view {
            x.author = v.document().map(|d| d.field_data.author.clone()).unwrap_or_default();
        }
    }
    let asks = || !p.path.as_os_str().is_empty() && !crate::formats::read_only(&p.path) && Package::open(&p.path).is_ok_and(|mut q| ooxml::private::asked(&mut q).is_some());
    if !x.author.is_empty() && (crate::settings::private() || asks()) {
        x.author.clear();
    }
    x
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

/// The people that go out of what is being saved: always, or because the file itself asks for it.
pub(in crate::ui) struct Leaving {
    people: People,
    by_file: bool,
}
/// Takes the personal data out of a package of either kind, if the settings (`always`) or the file itself ask for it.
/// `who` is what is known from another look of the same saving, and is there afterwards if there was something to do.
pub(in crate::ui) fn without_people(b: Vec<u8>, always: bool, who: &mut Option<Leaving>, warnings: &mut Vec<String>) -> Vec<u8> {
    let b = Arc::new(b);
    if who.is_none() {
        let dates = if always { Some(true) } else { Package::from_shared(b.clone()).ok().and_then(|mut q| ooxml::private::asked(&mut q)) };
        *who = dates.map(|d| Leaving { people: People::new(d), by_file: !always });
    }
    let new = who.as_mut().and_then(|w| {
        let new = w.people.remove(&b);
        let told = [
            (w.by_file && new.is_some(), "los nombres de sus autores: el propio archivo pide quitarlos al guardar"),
            (w.people.failed, crate::formats::STILL_THERE),
            (w.people.unseen, crate::formats::UNSEEN),
            (w.people.paths, crate::formats::PATHS),
        ];
        for (_, t) in told.into_iter().filter(|t| t.0) {
            if !warnings.iter().any(|w| w == t) {
                warnings.push(t.into());
            }
        }
        new
    });
    new.unwrap_or_else(|| Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
}
/// For what leaves by other ways than Save: a template, a chapter, an attachment. As the settings say.
pub(crate) fn outgoing(b: Vec<u8>) -> (Vec<u8>, Vec<String>) {
    let (mut warnings, always) = (vec![], crate::settings::private());
    // Of other formats nothing is taken out.
    if !b.starts_with(b"PK") {
        if always && may_say_who(&b) {
            warnings.push(crate::formats::STILL_THERE.into());
        }
        return (b, warnings);
    }
    let b = without_people(b, always, &mut None, &mut warnings);
    (b, warnings)
}
/// The same, or nothing if somebody would go in it: it is for others, and there may be nobody looking.
pub(crate) fn outgoing_or_none(b: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    let (b, warnings) = outgoing(b);
    if warnings.iter().any(|w| w == crate::formats::STILL_THERE) { Err(crate::formats::STILL_THERE.into()) } else { Ok((b, warnings)) }
}
/// For a copy of the file of a tab as it is on the disk: what to write instead, encrypted again if it was, and what
/// to say. `None`: as it is, because there is nobody in it or, and then it is said, because it is signed or cannot be read.
pub(in crate::ui) fn outgoing_file(path: &Path, b: &[u8], key: Option<&crate::encrypted::Protection>) -> (Option<Vec<u8>>, Vec<String>) {
    let still = || vec![crate::formats::STILL_THERE.to_string()];
    let open = match key {
        None => Ok(b.to_vec()),
        Some(_) => crate::encrypted::open_office(path, b).map(|r| r.map(|x| x.0)).unwrap_or_else(|| crate::encrypted::open_odf(path, b.to_vec())),
    };
    let Ok(open) = open else { return (None, if crate::settings::private() { still() } else { vec![] }) };
    let (new, told) = outgoing(open.clone());
    if new == open {
        return (None, told);
    }
    // Without them its signatures would not be good any more.
    match (!::signatures::is_signed(&open)).then(|| crate::encrypted::seal(key, new)) {
        Some(Ok(new)) => (Some(new), told),
        _ => (None, still()),
    }
}
/// Whether a file that is not a package may have names: for sure it is not known of all. Those that this program
/// writes without them do not.
fn may_say_who(b: &[u8]) -> bool {
    let has = |v: &[&[u8]]| v.iter().any(|w| memchr::memmem::find(b, w).is_some());
    let nobody = |t: &[u8]| t.starts_with(b"Author") || t.starts_with(b"Unknown");
    if b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return true;
    }
    if b.starts_with(b"{\\rtf") {
        let changes = memchr::memmem::find(b, b"\\revtbl").map(|i| &b[i + 7..]).and_then(|t| Some(&t[..memchr::memmem::find(t, b"}}")?]));
        return has(&[b"\\author", b"\\operator", b"\\manager", b"\\company"])
            || memchr::memmem::find_iter(b, b"\\atnauthor").any(|i| !nobody(b[i + 10..].trim_ascii_start()))
            || changes.is_some_and(|t| t.split(|c| *c == b'{').skip(1).any(|t| !nobody(t.trim_ascii_start())));
    }
    if memchr::memmem::find(&b[..b.len().min(1024)], b"%PDF-").is_some() {
        // Its properties may be compressed.
        return has(&[b"/Author", b"/ObjStm", b"/Encrypt", b"/Annots", b"creator"]);
    }
    // OpenDocument in a single file, and pages.
    b.trim_ascii_start().starts_with(b"<") && has(&[b"creator>", b"\"author\"", b"'author'", b"=author", b"\"Author\""])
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
    let mut who = None;
    let ooxml = without_people(ooxml, crate::settings::private(), &mut who, &mut warnings);
    // Without who wrote it.
    let font = if who.is_some() { font.map(|p| Properties { author: String::new(), last: String::new(), ..p }) } else { font };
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
    // What an OpenDocument file has of its own: who, its versions.
    if who.is_some() && odf::kind(&b).is_some() {
        b = without_people(b, false, &mut who, &mut warnings);
    }
    lost.extend(warnings);
    Ok((b, lost))
}

impl App {
    pub(in crate::ui) fn open_properties(&mut self) {
        // The words of a text are known once it can be written in. One that cannot has only its pages.
        if matches!(self.view(), Some(View::Word(v)) if !v.is_editing()) {
            let _ = self.load_word();
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        if !matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_)) || p.is_loading {
            return;
        }
        let before = from_tab(p);
        let Some(file) = self.tabs.get_mut(self.current).map(own_of_tab) else { return };
        let mut own = file.clone().unwrap_or_default();
        for c in &before.own {
            own.retain(|p| !custom::same(&p.name, &c.name));
            own.extend(c.to.clone());
        }
        let Some(p) = self.tabs.get(self.current) else { return };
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
        self.as_printed();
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
                let cells = if cells == 1 { crate::lang::tr("1 celda con datos en esta").to_string() } else { trf!("{} celdas con datos en esta", cells) };
                format!("{sheets}, {cells}")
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
        let mut fields: Vec<(u8, String)> = FIELDS.iter().map(|(id, _)| (*id, value(&before, *id).to_string())).collect();
        fields.extend([(NAME, String::new()), (VALUE, String::new())]);
        self.open_dialog(Box::new(PropertiesDialog { before, data, file, own, custom: false, at: 0, kind: 0, yes: true }), fields, 1);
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
        let tabs = self.file.is_some().then(|| vec![Control::Tabs { id: PAGE, options: vec![crate::lang::trc("ficha", "General"), "Personalizadas"], selected: self.custom as usize }]);
        if self.custom {
            return tabs.into_iter().chain(self.page()).collect();
        }
        let fields = FIELDS
            .iter()
            .map(|(id, s)| vec![Control::Column(130., vec![vec![Control::Label(s.to_string())]]), Control::TextField { id: *id, width: 390. }]);
        let mut f: Vec<Vec<Control>> = tabs.into_iter().chain(fields).collect();
        f.extend(self.data.iter().map(|s| vec![Control::Muted(s.clone())]));
        f.push(vec![Control::Muted(crate::lang::tr("Los cambios se guardan con el documento.").to_string())]);
        f
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(PAGE, k) => {
                self.custom = k == 1;
                d.focus = if self.custom { NAME } else { 1 };
                if self.custom && d.text(NAME).is_empty() {
                    self.show(d);
                }
            }
            Act::Choose(LIST, k) => {
                self.at = k as usize;
                self.show(d);
            }
            Act::Choose(KIND, k) => self.kind = k as usize % KINDS.len(),
            Act::Choose(YES, k) => self.yes = k == 0,
            Act::Button(PUT) => d.note = self.put(d).err(),
            Act::Button(REMOVE) if self.at < self.own.len() => {
                self.own.remove(self.at);
                self.at = self.at.min(self.own.len().saturating_sub(1));
                self.show(d);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        // One that was written and not put.
        if self.custom && !d.text(NAME).trim().is_empty() {
            self.put(d)?;
        }
        let mut own = changes(self.file.as_deref().unwrap_or_default(), &self.own);
        if !own.is_empty() && matches!(app.tabs.get(app.current).map(|p| &p.view), Some(View::Word(_))) {
            // In a document they can be undone, and its fields show them.
            app.prepare_word()?;
            let own = std::mem::take(&mut own);
            app.edit_word(move |e, s| e.change_properties(s, &own));
        }
        let t = |id: u8| d.text(id).trim().to_string();
        let new = Properties { title: t(1), subject: t(2), author: t(3), words: t(4), comments: t(5), category: t(6), own, ..self.before.clone() };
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

    /// Those of a text say its words, also before writing anything in it.
    #[test]
    fn a_text_just_opened_says_its_words() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        for c in "uno dos tres".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        let d = testdir::TempDir::new("words");
        std::fs::create_dir_all(&d).unwrap();
        b.app.save_to(b.app.tabs[b.app.current].id, d.join("a.docx"));
        let mut b = Bench::new();
        b.open("a.docx", &std::fs::read(d.join("a.docx")).unwrap());
        crate::lang::take_drawn();
        b.app.open_properties();
        b.paint();
        let v = crate::lang::take_drawn();
        assert!(v.iter().any(|s| s.contains("3 palabras")), "{v:?}");
    }
    /// They go in the PDF, chosen in its dialog or straight away, and the author only if personal data is not taken out.
    #[test]
    fn they_go_in_the_pdf() {
        use crate::ui::paper::Target;
        use crate::ui::print::Mode;
        for new in [Action::NewDocument, Action::New, Action::Impress(crate::ui::impress::Op::NewPresentation), Action::NewCustom] {
            let mut b = Bench::new();
            if new == Action::NewCustom {
                b.app.new_drawing();
            } else {
                b.app.make(new);
            }
            b.paint();
            let i = b.app.current;
            b.app.tabs[i].props = Some(Box::new((Properties { title: "Solar".into(), subject: "Growth".into(), author: "Ann".into(), words: "sun, wind".into(), ..Default::default() }, false)));
            for private in [false, true] {
                crate::settings::PRIVATE_HERE.set(private);
                let author = if private { "" } else { "Ann" };
                let t = b.app.basic_job(Target::File("x.pdf".into())).unwrap();
                assert_eq!([&t.op.title, &t.op.author, &t.op.subject, &t.op.keywords], ["Solar", author, "Growth", "sun, wind"], "{new:?}");
                b.app.open_print(Mode::Pdf);
                assert_eq!(b.app.pdf_metadata(), ["Solar", author, "Growth", "sun, wind"], "{new:?}");
                b.app.key(Key::Esc, Mods::default(), None);
            }
            crate::settings::PRIVATE_HERE.set(false);
            b.app.tabs[i].props = None;
            let t = b.app.basic_job(Target::File("x.pdf".into())).unwrap();
            assert!(!t.op.title.is_empty() && t.op.subject.is_empty());
        }
    }
    /// In each program, in both formats, and once it has been opened again.
    #[test]
    fn properties_of_its_own() {
        type Make = fn(&mut App);
        let d = testdir::TempDir::new("properties-own");
        for (make, exts) in [(App::new_document as Make, ["docx", "odt"]), (App::new_workbook, ["xlsx", "ods"]), (App::new_presentation, ["pptx", "odp"])] {
            for ext in exts {
                let mut b = Bench::new();
                make(&mut b.app);
                b.paint();
                b.app.open_properties();
                b.app.dialog_action(Act::Choose(PAGE, 1));
                for (name, kind, v) in [("Cliente", 0, "Ñandú & Cía"), ("Copias", 1, "3"), ("Vence", 2, "2026-12-24")] {
                    b.app.dialog_action(Act::Choose(KIND, kind));
                    let x = b.app.dialog.as_mut().unwrap();
                    x.set(NAME, name);
                    x.set(VALUE, v);
                    b.app.dialog_action(Act::Button(PUT));
                }
                b.app.dialog_action(Act::Choose(KIND, 3));
                b.app.dialog_action(Act::Choose(YES, 0));
                b.app.dialog.as_mut().unwrap().set(NAME, "Pagado");
                b.app.dialog_action(Act::Accept);
                assert!(b.app.dialog.is_none(), "{ext}");
                let r = d.path().join(format!("a.{ext}"));
                b.app.save_to(b.app.tabs[b.app.current].id, r.clone());
                let of = |r: &Path| props::own(&mut Package::open(r).unwrap()).iter().map(|p| (p.name.clone(), p.kind, p.value.chars().take(10).collect())).collect::<Vec<(String, Kind, String)>>();
                let t = |n: &str, k, v: &str| (n.to_string(), k, v.to_string());
                let all = vec![t("Cliente", Kind::Text, "Ñandú & Cí"), t("Copias", Kind::Number, "3"), t("Vence", Kind::Date, "2026-12-24"), t("Pagado", Kind::YesNo, "true")];
                assert_eq!(of(&r), all, "{ext}");
                // Something else of the dialog leaves them; one is removed and another one changed.
                let mut b = Bench::new();
                b.app.open(r.clone());
                b.wait();
                b.app.open_properties();
                b.app.dialog.as_mut().unwrap().set(1, "T");
                b.app.dialog_action(Act::Accept);
                b.app.open_properties();
                b.app.dialog_action(Act::Choose(PAGE, 1));
                b.app.dialog_action(Act::Button(REMOVE));
                b.app.dialog.as_mut().unwrap().set(VALUE, "4");
                b.app.dialog_action(Act::Accept);
                assert!(b.app.dialog.is_none(), "{ext}");
                b.app.save_to(b.app.tabs[b.app.current].id, r.clone());
                let mut now = of(&r);
                now.sort_by_key(|p| all.iter().position(|x| x.0 == p.0));
                assert_eq!(now, [t("Copias", Kind::Number, "4"), all[2].clone(), all[3].clone()], "{ext}");
                assert_eq!(props::read(&mut Package::open(&r).unwrap()).title, "T", "{ext}");
            }
        }
    }
    /// Excel and LibreOffice let anyone make one called so, of any kind: it is not the category.
    #[test]
    fn one_called_category_that_is_not_text() {
        type Make = fn(&mut App);
        let d = testdir::TempDir::new("properties-category");
        for (make, exts) in [(App::new_document as Make, ["docx", "odt"]), (App::new_workbook, ["xlsx", "ods"]), (App::new_presentation, ["pptx", "odp"])] {
            for ext in exts {
                for own in [Property::new("Category", Kind::Number, "7.5").unwrap(), Property::new("Category", Kind::Date, "2026-12-24").unwrap()] {
                    let mut b = Bench::new();
                    make(&mut b.app);
                    b.paint();
                    let r = d.path().join(format!("a.{ext}"));
                    b.app.save_to(b.app.tabs[b.app.current].id, r.clone());
                    let p = Properties { own: vec![Change { name: "Category".into(), to: Some(own.clone()) }], ..Default::default() };
                    let bytes = std::fs::read(&r).unwrap();
                    let odf = ext.starts_with('o');
                    std::fs::write(&r, if odf { props::set_in_odf(bytes, &p) } else { props::set_in_ooxml(bytes, &p) }.unwrap()).unwrap();
                    for category in ["", "Acta"] {
                        let mut b = Bench::new();
                        b.app.open(r.clone());
                        b.wait();
                        b.app.open_properties();
                        let x = b.app.dialog.as_mut().unwrap();
                        assert_eq!(x.text(6), "", "{ext}");
                        x.set(1, "T");
                        x.set(6, category);
                        b.app.dialog_action(Act::Accept);
                        b.app.save_to(b.app.tabs[b.app.current].id, r.clone());
                        let mut q = Package::open(&r).unwrap();
                        assert_eq!(props::read(&mut q).title, "T", "{ext}");
                        // OpenDocument keeps the category under that name: written, it is it.
                        if category.is_empty() || !odf {
                            let now = props::own(&mut q);
                            assert!(now.len() == 1 && now[0].kind == own.kind && now[0].value.starts_with(&own.value), "{ext}: {now:?}");
                        }
                        if !odf {
                            assert_eq!(props::read(&mut q).category, category);
                        }
                    }
                }
            }
        }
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
