//! Mail merge: a panel to the right of a document to pick the data, insert fields, preview each
//! record and generate the letters.
mod blocks;
mod mail;
mod threads;
use super::dialog::form::{Form, Item};
use super::*;
use document::merge::{Data, Origin};
pub(crate) use threads::dialog;

const WIDTH: f32 = 330.;
const ROW_H: f32 = 22.;
const SOUGHT: u8 = 1;

/// Panel commands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Oc {
    Nothing,
    Open,
    Close,
    Choose,
    Sheet(i8),
    Insert(u16),
    /// The address of who a letter is for, and how it starts.
    Address,
    Greeting,
    /// All the copies in a document, and the dialog to print it.
    Print,
    /// Copies the first label of the sheet to the others.
    CopyLabel,
    FilterMenu,
    FilterField(u16),
    Toggle(u32),
    All(bool),
    Preview,
    Record(i8),
    /// Asks for a text and shows the next record that has it.
    Find,
    /// The fields are seen with a background, on screen only.
    Shade,
    Generate(What),
    NameMenu,
    FieldName(u16),
    Cancel,
}
/// What to pick or generate.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Data,
    /// A new, unsaved document.
    Document,
    Pdf,
    /// One PDF per record in a folder.
    Folder,
    /// One e-mail draft per record in a folder.
    Mail,
}
/// Dialog the window has to open.
#[derive(Clone, PartialEq, Debug)]
pub struct Request {
    pub id: u64,
    pub what: What,
    pub name: String,
    pub folder: Option<PathBuf>,
}
/// The answer to a request without its dialog.
pub(crate) fn chosen(r: Request, f: PathBuf) -> Event {
    Event::Merge(Message::Selected(r.id, r.what, f))
}
/// The fields of a file of data.
pub struct Names {
    pub path: PathBuf,
    pub names: Result<Vec<String>, String>,
}
pub enum Message {
    /// For the dialog open in that tab.
    Names(u64, Names),
    Data { tab: u64, num: u64, r: Result<threads::Loaded, String> },
    Selected(u64, What, PathBuf),
    /// The e-mail dialog was accepted: the folder is what is left.
    Folder(u64),
    Progress(u64, usize, usize),
    Done(u64, Result<threads::Done, String>),
}

struct Job {
    stop: Arc<AtomicBool>,
    done: usize,
    total: usize,
    what: What,
}
pub(super) struct Panel {
    tab: u64,
    origin: Option<Origin>,
    sheets: Vec<String>,
    data: Option<Arc<Data>>,
    /// Data read in progress: only the latest one counts.
    num: u64,
    loading: bool,
    marked: Vec<bool>,
    filter_field: usize,
    pub filter: TextField,
    /// Rows that pass the filter, and the ticked ones among them.
    passing: Vec<u32>,
    selected: Vec<u32>,
    from: usize,
    /// Index in `selected` of the previewed record.
    record: usize,
    /// The last recipient that was looked for.
    sought: String,
    field_name: usize,
    /// What was last asked for the e-mail drafts.
    mail: Option<mail::Mail>,
    work: Option<Job>,
    note: Option<String>,
    /// What was asked for before the data were there: it is done when they are.
    waiting: Option<Oc>,
    list: Rect,
    /// The document that is being made is to be printed.
    print: bool,
}
impl Panel {
    #[cfg(test)]
    pub(super) fn of(&self) -> u64 {
        self.tab
    }
    fn new(tab: u64) -> Panel {
        Panel {
            tab,
            origin: None,
            sheets: vec![],
            data: None,
            num: 0,
            loading: false,
            marked: vec![],
            filter_field: 0,
            filter: TextField::default(),
            passing: vec![],
            selected: vec![],
            from: 0,
            record: 0,
            sought: String::new(),
            field_name: 0,
            mail: None,
            work: None,
            note: None,
            waiting: None,
            list: [0.; 4],
            print: false,
        }
    }
    /// Reapplies the filter and ticks. Only after a change, never while drawing.
    fn refilter(&mut self) {
        let Some(d) = &self.data else { return };
        let needle = self.filter.text.trim().to_lowercase();
        let c = self.filter_field.min(d.fields.len().saturating_sub(1));
        self.passing = (0..d.rows() as u32).filter(|f| needle.is_empty() || d.cell(*f as usize, c).to_lowercase().contains(&needle)).collect();
        self.rehighlight();
    }
    fn rehighlight(&mut self) {
        self.selected = self.passing.iter().copied().filter(|f| self.marked.get(*f as usize).copied().unwrap_or(false)).collect();
        self.record = self.record.min(self.selected.len().saturating_sub(1));
        self.from = self.from.min(self.passing.len().saturating_sub(1));
    }
    /// Row text in the list: its first non-empty values.
    fn summary(d: &Data, f: usize) -> String {
        let v: Vec<&str> = (0..d.fields.len()).map(|c| d.cell(f, c).trim()).filter(|s| !s.is_empty()).take(3).collect();
        let s = v.join(" · ").replace(['\n', '\t'], " ");
        if s.is_empty() { "(vacía)".into() } else { s }
    }
}
fn name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

impl App {
    fn merge_here(&self) -> bool {
        let Some(p) = &self.merge else { return false };
        self.tabs.get(self.current).is_some_and(|x| x.id == p.tab && matches!(&x.view, View::Word(v) if v.slides.is_none()))
    }
    /// Width the panel takes to the right of the document.
    pub(super) fn mail_merge_width(&self, aw: f32) -> f32 {
        if self.merge_here() && !self.is_reading() { WIDTH.min(aw * 0.45).floor() } else { 0. }
    }
    /// What stops the merge of a tab, if there is one under way.
    pub(super) fn merging(&self, id: u64) -> Option<Arc<AtomicBool>> {
        self.merge.as_ref().filter(|p| p.tab == id)?.work.as_ref().map(|t| t.stop.clone())
    }
    /// Something is being read or generated.
    pub(super) fn combining(&self) -> bool {
        self.merge.as_ref().is_some_and(|p| p.loading || p.work.is_some())
    }
    fn merge_view(&mut self, id: u64) -> Option<&mut WordView> {
        match self.tabs.iter_mut().find(|p| p.id == id).map(|p| &mut p.view) {
            Some(View::Word(v)) => Some(v),
            _ => None,
        }
    }
    fn merge_note(&mut self, s: impl Into<String>) {
        if let Some(p) = &mut self.merge {
            p.note = Some(s.into());
        }
    }

    /// Entry in the Tools menu, for text documents only.
    pub(super) fn mail_merge_options(&self, mark: &dyn Fn(bool, &str) -> String) -> Vec<bar::Choice> {
        if !matches!(self.view(), Some(View::Word(v)) if v.slides.is_none()) {
            return vec![];
        }
        vec![rule(), op(mark(self.merge_here(), "Combinar correspondencia…"), "", Action::MailMerge(Oc::Open))]
    }
    pub(super) fn merge_cmd(&mut self, o: Oc) -> Option<WindowCommand> {
        match o {
            Oc::Nothing => {}
            Oc::Open => return self.open_merge(),
            Oc::Close => self.close_merge(),
            Oc::Choose => {
                let id = self.merge.as_ref()?.tab;
                let folder = self.merge.as_ref()?.origin.as_ref().and_then(|o| o.path.parent().map(Path::to_path_buf));
                return Some(WindowCommand::Merge(Request { id, what: What::Data, name: String::new(), folder }));
            }
            Oc::Sheet(d) => {
                let p = self.merge.as_ref()?;
                let o = p.origin.clone()?;
                let n = p.sheets.len() as i32;
                let i = p.sheets.iter().position(|h| Some(h) == o.sheet.as_ref()).unwrap_or(0) as i32;
                if n > 1 {
                    let h = p.sheets[(i + d as i32).rem_euclid(n) as usize].clone();
                    self.load_merge(o.path, Some(h));
                }
            }
            Oc::Insert(i) => {
                let n = self.merge.as_ref()?.data.as_ref()?.fields.get(i as usize)?.clone();
                self.edit_word(|e, s| e.insert_merge_field(s, &n));
            }
            Oc::Address | Oc::Greeting => self.merge_block(o == Oc::Greeting),
            Oc::Print => {
                self.merge.as_mut()?.print = true;
                return self.request_merge(What::Document);
            }
            Oc::CopyLabel => {
                self.edit_word(|e, s| e.copy_first_label(s));
            }
            Oc::FilterMenu | Oc::NameMenu => {
                let d = self.merge.as_ref()?.data.clone()?;
                let c = self.areas.iter().find(|z| z.1 == Action::MailMerge(o)).map(|z| z.0)?;
                let f = |i: usize| if o == Oc::FilterMenu { Oc::FilterField(i as u16) } else { Oc::FieldName(i as u16) };
                let v = d.fields.iter().enumerate().take(200).map(|(i, c)| op(c.clone(), "", Action::MailMerge(f(i)))).collect();
                self.open_menu(c[0], c[1] + c[3] + 1., v);
            }
            Oc::FilterField(i) => {
                let p = self.merge.as_mut()?;
                p.filter_field = i as usize;
                p.refilter();
                self.focus = Some(FieldId::Merge);
                self.on_records_changed();
            }
            Oc::FieldName(i) => self.merge.as_mut()?.field_name = i as usize,
            Oc::Toggle(f) => {
                let p = self.merge.as_mut()?;
                if let Some(m) = p.marked.get_mut(f as usize) {
                    *m = !*m;
                }
                p.rehighlight();
                self.on_records_changed();
            }
            Oc::All(on) => {
                let p = self.merge.as_mut()?;
                for f in p.passing.clone() {
                    p.marked[f as usize] = on;
                }
                p.rehighlight();
                self.on_records_changed();
            }
            Oc::Preview => {
                let id = self.merge.as_ref()?.tab;
                if self.merge_view(id)?.preview_row().is_some() {
                    self.merge_view(id)?.exit_preview();
                } else {
                    if let Err(e) = self.prepare_word() {
                        self.merge_note(e);
                        return None;
                    }
                    self.fill_labels();
                    self.show_merge_record();
                }
            }
            Oc::Record(d) => {
                let p = self.merge.as_mut()?;
                let n = p.selected.len();
                p.record = (p.record as i64 + d as i64).clamp(0, n.saturating_sub(1) as i64) as usize;
                // Keep it visible in the list.
                if let Some(f) = p.selected.get(p.record) {
                    let k = p.passing.partition_point(|x| x < f);
                    let rows = (p.list[3] / ROW_H).floor().max(1.) as usize;
                    if k < p.from || k >= p.from + rows {
                        p.from = k.saturating_sub(rows / 2);
                    }
                }
                self.on_records_changed();
            }
            Oc::Find => {
                if !self.merge_here() {
                    let asks = self.open_merge();
                    if asks.is_some() || !self.merge_here() {
                        return asks;
                    }
                }
                match self.merge.as_ref().map(|p| (p.data.is_some(), p.loading, p.sought.clone())) {
                    Some((true, _, sought)) => {
                        let mut f = Form::new("Buscar destinatario", vec![Item::Text(SOUGHT, "Buscar:", 230., "Nombre, dirección…")], Box::new(|app, v| app.find_recipient(v.text(SOUGHT))));
                        (f.width, f.labels, f.button) = (380., 90., Some("Buscar siguiente"));
                        self.open_dialog(Box::new(f), vec![(SOUGHT, sought)], SOUGHT);
                    }
                    Some((_, false, _)) => self.merge_note("Primero elige los datos"),
                    _ => {}
                }
            }
            Oc::Shade => {
                if let Err(e) = self.prepare_word() {
                    self.notify(e);
                    return None;
                }
                if let Some(v) = self.vw_layout() {
                    v.shade_merge();
                }
            }
            Oc::Generate(q) => return self.request_merge(q),
            Oc::Cancel => {
                if let Some(t) = self.merge.as_ref().and_then(|p| p.work.as_ref()) {
                    t.stop.store(true, Relaxed);
                }
            }
        }
        None
    }
    /// What the ribbon asks for. The document may know its data, but they are not read until they are
    /// needed: it is done as soon as they are.
    pub(super) fn merge_with_data(&mut self, o: Oc) -> Option<WindowCommand> {
        if self.merge_origin().is_some() {
            return self.merge_cmd(o);
        }
        let r = self.merge_cmd(Oc::Open);
        let tab = self.tabs.get(self.current).map(|p| p.id);
        if let Some(p) = self.merge.as_mut().filter(|p| p.loading && Some(p.tab) == tab) {
            p.waiting = Some(o);
        }
        r
    }
    fn open_merge(&mut self) -> Option<WindowCommand> {
        if !matches!(self.view(), Some(View::Word(v)) if v.slides.is_none()) {
            self.notify("Combinar correspondencia es para documentos de texto");
            return None;
        }
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        let id = self.tabs[self.current].id;
        if self.merge.as_ref().is_some_and(|p| p.tab == id) {
            return None;
        }
        self.close_merge();
        let origin = self.merge_view(id)?.merge_source();
        self.merge = Some(Box::new(Panel::new(id)));
        let o = origin?;
        if o.path.is_file() {
            self.load_merge(o.path, o.sheet);
            return None;
        }
        // The document was linked to data that is gone: ask for it again.
        self.merge_note(trf!("No se encuentra {}: elige dónde están los datos", name(&o.path)));
        let folder = o.path.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
        Some(WindowCommand::Merge(Request { id, what: What::Data, name: String::new(), folder }))
    }
    fn close_merge(&mut self) {
        let Some(p) = self.merge.take() else { return };
        if let Some(t) = &p.work {
            t.stop.store(true, Relaxed);
        }
        if let Some(v) = self.merge_view(p.tab) {
            v.exit_preview();
        }
        if self.focus == Some(FieldId::Merge) {
            self.focus = None;
        }
    }
    /// The data for the document that the labels dialog has just made.
    pub(super) fn load_labels_data(&mut self, from: Origin) {
        self.load_merge(from.path, from.sheet);
    }
    /// Where the data chosen for the current document come from.
    pub(super) fn merge_origin(&self) -> Option<Origin> {
        let tab = self.tabs.get(self.current).map(|p| p.id);
        self.merge.as_ref().filter(|p| Some(p.tab) == tab && p.data.is_some())?.origin.clone()
    }
    /// Reads the names of the fields of a file for the dialog that is open, in another thread.
    pub(super) fn read_field_names(&mut self, path: PathBuf) -> bool {
        let em = self.sender.clone();
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return false };
        let thread = move || {
            let r = catch_unwind(AssertUnwindSafe(|| threads::load(&path, None))).unwrap_or_else(|_| Err("no se ha podido leer ese archivo".into()));
            em(Event::Merge(Message::Names(tab, Names { path, names: r.map(|c| c.data.fields.clone()) })));
        };
        std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_ok()
    }
    fn load_merge(&mut self, path: PathBuf, sheet: Option<String>) {
        let em = self.sender.clone();
        let Some(p) = &mut self.merge else { return };
        p.num += 1;
        (p.loading, p.note) = (true, None);
        let (tab, num) = (p.tab, p.num);
        let thread = move || {
            let r = catch_unwind(AssertUnwindSafe(|| threads::load(&path, sheet.as_deref()))).unwrap_or_else(|_| Err("no se ha podido leer ese archivo".into()));
            em(Event::Merge(Message::Data { tab, num, r }));
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            p.loading = false;
        }
    }
    /// The names of the data chosen for the current document.
    pub(super) fn merge_names(&self) -> Vec<String> {
        let tab = self.tabs.get(self.current).map(|p| p.id);
        self.merge.as_ref().filter(|p| Some(p.tab) == tab).and_then(|p| p.data.as_ref()).map(|d| d.fields.clone()).unwrap_or_default()
    }
    /// After the chosen records change, the preview stays on one of them.
    fn on_records_changed(&mut self) {
        let Some(id) = self.merge.as_ref().map(|p| p.tab) else { return };
        if self.merge_view(id).is_some_and(|v| v.preview_row().is_some()) {
            self.show_merge_record();
        }
    }
    /// The next chosen record with that text in any of its fields, from the one that is seen on, and
    /// after the last one, from the first.
    fn find_recipient(&mut self, sought: &str) -> Result<(), String> {
        let Some((id, d)) = self.merge.as_ref().and_then(|p| Some((p.tab, p.data.clone()?))) else { return Err("Primero elige los datos".into()) };
        let needle = sought.to_lowercase();
        if needle.is_empty() {
            return Err("Escribe qué quieres buscar".into());
        }
        let seen = self.merge_view(id).is_some_and(|v| v.preview_row().is_some());
        let Some(p) = self.merge.as_mut() else { return Ok(()) };
        p.sought = sought.to_string();
        let has = |f: usize| (0..d.fields.len()).any(|c| d.cell(f, c).to_lowercase().contains(&needle));
        let n = p.selected.len();
        let from = p.record + usize::from(seen);
        let Some(k) = (0..n).map(|i| (from + i) % n).find(|k| has(p.selected[*k] as usize)) else {
            let out = (0..d.rows()).any(has);
            return Err(if out { trf!("«{}» solo está en registros que no has elegido", sought) } else { trf!("Ningún registro tiene «{}»", sought) });
        };
        let only = seen && k == p.record;
        p.record = k;
        p.note = None;
        self.merge_cmd(Oc::Record(0));
        if only {
            self.merge_note(trf!("No hay más registros con «{}»", sought));
        } else if !seen {
            self.merge_cmd(Oc::Preview);
        }
        Ok(())
    }
    fn show_merge_record(&mut self) {
        let Some(p) = &self.merge else { return };
        let (id, d) = (p.tab, p.data.clone());
        // The current one, and those after it for the other labels of the sheet.
        let rows: Vec<usize> = p.selected.iter().skip(p.record).take(1000).map(|f| *f as usize).collect();
        let r = match (d, rows.first()) {
            (Some(d), Some(_)) => match self.tabs.iter_mut().find(|p| p.id == id).map(|p| &mut p.view) {
                Some(View::Word(v)) => v.set_preview(&mut self.fonts, &d, &rows),
                _ => Ok(()),
            },
            (None, _) => Err("Primero elige los datos".to_string()),
            (_, None) => Err("No hay registros elegidos".to_string()),
        };
        if let Err(e) = r {
            self.merge_note(e);
        }
    }
    /// Only the first label was written: the others get the same before using them.
    fn fill_labels(&mut self) {
        let Some(id) = self.merge.as_ref().map(|p| p.tab) else { return };
        if self.tabs.get(self.current).is_some_and(|x| x.id == id) && self.merge_view(id).and_then(|v| v.editor()).is_some_and(|e| e.labels_pending()) {
            self.edit_word(|e, s| e.copy_first_label(s));
        }
    }
    fn request_merge(&mut self, q: What) -> Option<WindowCommand> {
        let p = self.merge.as_ref()?;
        if p.work.is_some() {
            return None;
        }
        if p.data.is_none() {
            self.merge_note("Primero elige los datos");
            return None;
        }
        if p.selected.is_empty() {
            self.merge_note("No hay registros elegidos");
            return None;
        }
        let id = p.tab;
        self.fill_labels();
        if matches!(q, What::Pdf | What::Folder | What::Mail) && (self.password_asks_merge(id, q) || self.marks_ask_merge(id, q)) {
            return None;
        }
        let t = self.tabs.iter().find(|x| x.id == id)?;
        let base = t.title.rsplit_once('.').map_or(t.title.as_str(), |x| x.0).to_string();
        let folder = t.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        match q {
            What::Document => {
                self.generate_merge(q, None);
                None
            }
            What::Pdf | What::Folder => Some(WindowCommand::Merge(Request { id, what: q, name: trf!("{} combinado.pdf", base), folder })),
            What::Mail => {
                self.open_mail_dialog(&base);
                None
            }
            What::Data => None,
        }
    }
    fn generate_merge(&mut self, q: What, path: Option<PathBuf>) {
        let Some(p) = &self.merge else { return };
        let (id, d, rows, field) = (p.tab, p.data.clone(), p.selected.iter().map(|f| *f as usize).collect::<Vec<_>>(), p.field_name);
        let Some(d) = d else { return };
        let title = self.tabs.iter().find(|x| x.id == id).map(|x| x.title.rsplit_once('.').map_or(x.title.clone(), |t| t.0.to_string())).unwrap_or_default();
        let template = match self.merge_view(id).map(|v| v.merge_template()) {
            Some(Ok(x)) => x,
            Some(Err(e)) => return self.merge_note(trf!("No se puede combinar: {}", e)),
            None => return,
        };
        if template.fields.is_empty() {
            self.merge_note("Aviso: el documento no tiene campos, todas las copias serán iguales");
        }
        let target = match (q, path) {
            (What::Document, _) => threads::Target::Document,
            (What::Pdf, Some(r)) => threads::Target::Pdf(r),
            (What::Folder, Some(r)) => threads::Target::Folder(r, d.fields.get(field).cloned().unwrap_or_default()),
            (What::Mail, Some(r)) => match self.merge.as_ref().and_then(|p| p.mail.clone()) {
                Some(m) => threads::Target::Mail(r, m),
                None => return,
            },
            _ => return,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let total = rows.len();
        threads::generate(id, template, d, rows, target, title, stop.clone(), self.sender.clone());
        if let Some(p) = &mut self.merge {
            p.work = Some(Job { stop, done: 0, total, what: q });
            if !empty_template_warned(&p.note) {
                p.note = None;
            }
        }
    }

    pub(super) fn merge_event(&mut self, m: Message) -> Option<WindowCommand> {
        match m {
            Message::Names(tab, n) => self.give_dialog(tab, Box::new(n)),
            Message::Data { tab, num, r } => {
                let p = self.merge.as_mut().filter(|p| p.tab == tab && p.num == num)?;
                p.loading = false;
                let waiting = p.waiting.take();
                match r {
                    Ok(c) => {
                        p.marked = vec![true; c.data.rows()];
                        (p.record, p.from, p.filter_field, p.field_name) = (0, 0, 0, 0);
                        p.filter = TextField::default();
                        p.note = c.warning.clone();
                        p.mail = None;
                        p.sheets = c.sheets;
                        p.data = Some(c.data);
                        p.origin = Some(c.origin.clone());
                        p.refilter();
                        // Linked like Word does: reopening it finds the data again.
                        let v = self.merge_view(tab)?;
                        let preview = v.preview_row().is_some();
                        v.exit_preview();
                        if let Err(e) = v.set_merge_source(Some(&c.origin)) {
                            self.merge_note(trf!("No se ha podido enlazar: {}", e));
                        }
                        if preview {
                            self.show_merge_record();
                        }
                        // Not if another document is being seen by now.
                        if let Some(o) = waiting.filter(|_| self.merge_origin().is_some()) {
                            return self.merge_cmd(o);
                        }
                    }
                    Err(e) => p.note = Some(e),
                }
            }
            Message::Selected(id, q, path) => {
                if self.merge.as_ref().is_none_or(|p| p.tab != id) {
                    return None;
                }
                match q {
                    What::Data => self.load_merge(path, None),
                    q => self.generate_merge(q, Some(path)),
                }
            }
            Message::Folder(id) => {
                self.merge.as_ref().filter(|p| p.tab == id && p.mail.is_some())?;
                let folder = self.tabs.iter().find(|t| t.id == id)?.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
                return Some(WindowCommand::Merge(Request { id, what: What::Mail, name: String::new(), folder }));
            }
            Message::Progress(id, n, total) => {
                if let Some(t) = self.merge.as_mut().filter(|p| p.tab == id).and_then(|p| p.work.as_mut()) {
                    (t.done, t.total) = (n, total);
                }
            }
            Message::Done(id, r) => {
                let what = self.merge.as_mut().filter(|p| p.tab == id).and_then(|p| p.work.take()).map(|t| t.what);
                let done = r.is_ok();
                let print = self.merge.as_mut().is_some_and(|p| std::mem::take(&mut p.print)) && matches!(r, Ok(threads::Done::Document(..)));
                match r {
                    Ok(threads::Done::Document(ed, n)) => {
                        let k = (1..).find(|k| !self.tabs.iter().any(|p| p.title == trf!("Combinado {}", k))).unwrap_or(1);
                        let mut v = WordView::fresh(vec![]);
                        v.set_editor(*ed, &mut self.fonts);
                        self.add_tab(trf!("Combinado {}", k), View::Word(Box::new(v)));
                        self.password_inherit(id);
                        self.modify_inherit(id);
                        let s = if n == 1 { crate::lang::tr("1 copia").to_string() } else { trf!("{} copias", n) };
                        self.notify(trf!("Documento combinado con {}: guárdalo donde quieras", s));
                        self.merge_note(trf!("Hecho: «Combinado {}», {}", k, s));
                    }
                    Ok(threads::Done::Pdf(r, 1)) => self.merge_note(trf!("PDF de 1 página guardado en {}", name(&r))),
                    Ok(threads::Done::Pdf(r, n)) => self.merge_note(trf!("PDF de {} páginas guardado en {}", n, name(&r))),
                    Ok(threads::Done::Folder(d, n)) => self.merge_note(trf!("{} PDF guardados en {}", n, name(&d))),
                    Ok(threads::Done::Mail(d, w)) => self.merge_note(mail::note(&d, &w)),
                    Err(e) if e == "cancelado" => self.merge_note("Cancelado"),
                    Err(e) => {
                        let e = crate::lang::message(&e).into_owned();
                        self.merge_note(if matches!(what, Some(What::Document | What::Mail)) { trf!("No se ha podido combinar: {}", e) } else { trf!("No se ha podido hacer el PDF: {}", e) })
                    },
                }
                if print {
                    return self.make(Action::Print);
                }
                return self.print_ended(id, done);
            }
        }
        None
    }

    // ---------- Input ----------

    pub(super) fn merge_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        match k {
            Key::Esc | Key::Enter | Key::Tab => self.focus = None,
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                let p = self.merge.as_mut()?;
                let before = p.filter.text.clone();
                p.filter.key(k, m, text);
                if p.filter.text != before {
                    p.from = 0;
                    p.refilter();
                    self.on_records_changed();
                }
            }
        }
        None
    }
    /// Pastes into the filter when it has focus.
    pub(super) fn paste_merge(&mut self, s: &str) -> bool {
        if self.focus != Some(FieldId::Merge) {
            return false;
        }
        if let Some(p) = &mut self.merge {
            p.filter.put(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect::<String>());
            p.refilter();
        }
        self.on_records_changed();
        true
    }
    /// The wheel over the panel scrolls its list, not the document.
    pub(super) fn merge_wheel(&mut self, dy: f64) -> bool {
        let (x, y) = self.mouse;
        if !self.merge_here() {
            return false;
        }
        let border = self.content[0] + self.content[2] + SCROLLBAR_WIDTH;
        let Some(p) = self.merge.as_mut() else { return false };
        if inside(p.list, x, y) {
            let rows = (p.list[3] / ROW_H).floor().max(1.) as usize;
            let max = p.passing.len().saturating_sub(rows);
            p.from = (p.from as i64 + self.wheel.rows(("merge", 0), dy, 3)).clamp(0, max as i64) as usize;
            return true;
        }
        x >= border && y >= self.whole()[1]
    }

    // ---------- Drawing ----------

    pub(super) fn paint_merge(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let w = self.mail_merge_width(aw);
        let Some(p) = self.merge.as_ref().filter(|_| w > 0.) else { return };
        let y0 = self.whole()[1];
        let (x0, height) = (aw - w, (ah - FOOTER_HEIGHT - y0).max(0.));
        // What is needed, copied out of the panel so drawing can borrow self.
        let data = p.data.clone();
        let (filter, focus) = (p.filter.clone(), self.focus == Some(FieldId::Merge));
        let (loading, note, sheets, file) = (p.loading, p.note.clone(), p.sheets.len(), p.origin.as_ref().map(|o| (name(&o.path), o.sheet.clone().unwrap_or_default())));
        let (n_passing, n_selected, record, from) = (p.passing.len(), p.selected.len(), p.record, p.from);
        let work = p.work.as_ref().map(|t| (t.done, t.total, t.what));
        let (filter_field, field_name) = (p.filter_field, p.field_name);
        let preview = self.merge_view(self.merge.as_ref().map_or(0, |p| p.tab)).and_then(|v| v.preview_row());
        let shown_row = self.merge.as_ref().and_then(|p| p.selected.get(record)).copied();

        o.push(Command::Rect { x: x0, y: y0, w, h: height, color: t.bar });
        o.push(Command::Rect { x: x0, y: y0, w: 1. / self.e, h: height, color: t.line });
        self.areas.push(([x0, y0, w, height], Action::MailMerge(Oc::Nothing)));
        let (xi, wi) = (x0 + 12., w - 24.);
        let mut y = y0 + 6.;
        self.label(o, "Combinar correspondencia", xi, y + 12., 15., t.text, false);
        self.button(o, "×", x0 + w - 32., y, 24., Action::MailMerge(Oc::Close), t);
        y += 30.;
        let section = |s: &mut Self, o: &mut Vec<Command>, txt: &str, y: f32| {
            s.label(o, txt, xi, y + 8., 12., t.muted, false);
            o.push(Command::Rect { x: xi + s.width(txt, 12., false) + 6., y: y + 8., w: (wi - s.width(txt, 12., false) - 6.).max(0.), h: 1. / s.e, color: t.line });
        };
        // Data.
        section(self, o, "Datos", y);
        y += 20.;
        let bw = self.button(o, "Elegir…", xi, y, 26., Action::MailMerge(Oc::Choose), t);
        o.extend(render::frame(xi, y, bw, 26., 1. / self.e, t.line));
        match &file {
            Some((a, _)) => self.clipped(o, a, xi + bw + 8., y + 13., wi - bw - 8., SIZE, t.text),
            // Below the button if it does not fit beside it.
            None if self.width("Excel, ODS o CSV", SIZE, false) > wi - bw - 8. => {
                y += 26.;
                self.clipped(o, "Excel, ODS o CSV", xi, y + 9., wi, SIZE, t.muted);
            }
            None => self.clipped(o, "Excel, ODS o CSV", xi + bw + 8., y + 13., wi - bw - 8., SIZE, t.muted),
        }
        y += 30.;
        if sheets > 1 {
            let h = file.as_ref().map(|a| a.1.clone()).unwrap_or_default();
            let a = self.button(o, "‹", xi, y, 24., Action::MailMerge(Oc::Sheet(-1)), t);
            self.clipped(o, &trf!("Hoja: {}", h), xi + a + 4., y + 12., wi - 2. * a - 8., SIZE, t.text);
            self.button(o, "›", xi + wi - a, y, 24., Action::MailMerge(Oc::Sheet(1)), t);
            y += 26.;
        }
        let state = match (&data, loading) {
            (_, true) => "Leyendo los datos…".to_string(),
            (Some(d), _) => trf!("Registros: {}, elegidos: {}", d.rows(), n_selected),
            (None, _) => "La primera fila da los nombres de los campos".to_string(),
        };
        let lines = self.lines(crate::lang::tr(&state), wi, 13., 2);
        for l in &lines {
            self.raw_clipped(o, l, xi, y + 9., wi, 13., t.muted);
            y += 16.;
        }
        y += 6.;
        let Some(d) = data.filter(|_| !loading) else {
            let foot = self.merge_foot(note, wi);
            self.merge_footer(o, &foot, xi, wi, y0 + height, t);
            return;
        };
        // Fields: clicking one inserts it at the cursor.
        section(self, o, "Campos (se ponen en el cursor)", y);
        y += 20.;
        let mut x = xi;
        let mut lines = 1;
        for (i, c) in d.fields.iter().enumerate() {
            let s = document::merge::label(c);
            let cw = (self.width(&s, 13., false) + 12.).min(wi);
            if x + cw > xi + wi && x > xi {
                if lines == 4 {
                    break;
                }
                (x, y, lines) = (xi, y + 24., lines + 1);
            }
            let bbox = [x, y, cw, 21.];
            o.push(Command::Rect { x, y, w: cw, h: 21., color: if inside(bbox, self.mouse.0, self.mouse.1) { t.over } else { t.field } });
            o.extend(render::frame(x, y, cw, 21., 1. / self.e, t.line));
            self.clipped(o, &s, x + 6., y + 10.5, cw - 10., 13., t.text);
            self.areas.push((bbox, Action::MailMerge(Oc::Insert(i as u16))));
            x += cw + 5.;
        }
        y += 30.;
        if self.merge_view(self.merge.as_ref().map_or(0, |p| p.tab)).and_then(|v| v.editor()).is_some_and(|e| e.label_count().is_some()) {
            let bw = self.button(o, "Copiar a todas las etiquetas", xi, y - 2., 26., Action::MailMerge(Oc::CopyLabel), t);
            o.extend(render::frame(xi, y - 2., bw, 26., 1. / self.e, t.line));
            y += 32.;
        }
        // Records, with their filter.
        section(self, o, "Registros", y);
        y += 20.;
        let field = d.fields.get(filter_field).cloned().unwrap_or_default();
        let lw = (wi * 0.4).floor();
        let c = [xi, y, lw, 24.];
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1. / self.e, t.line));
        self.clipped(o, &field, xi + 6., y + 12., lw - 20., 13., t.text);
        self.label(o, "▾", xi + lw - 12., y + 12., 11., t.muted, false);
        self.areas.push((c, Action::MailMerge(Oc::FilterMenu)));
        let c = [xi + lw + 6., y, wi - lw - 6., 24.];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
        if filter.text.is_empty() && !focus {
            self.label(o, "Filtrar…", c[0] + 6., y + 12., 13., t.muted, false);
        } else {
            let face = self.fonts.find("Carlito", false, false);
            let mut v = vec![];
            let e = self.paint_field(&mut v, &filter, [c[0] + 5., c[1] + 1., c[2] - 10., c[3] - 2.], &face, 13., t.text, t);
            if !focus {
                v.remove(v.len() - 2);
            }
            o.extend(v);
            self.drawn_fields.push((FieldId::Merge, e));
        }
        self.areas.push((c, Action::TextField(FieldId::Merge)));
        y += 30.;
        // Fixed at the bottom: preview and generate, and what there is to say.
        let foot = self.merge_foot(note, wi);
        let bottom = 210. + if work.is_some() { 28. } else { 0. } + foot.len() as f32 * 18. + if foot.is_empty() { 0. } else { 4. };
        // Three rows at least, if that only leaves out the last two lines.
        let end = y0 + height - bottom;
        let list_end = end.max((y + 3. * ROW_H + 28.).min(end + 62.)).max(y + ROW_H + 28.);
        let rows = ((list_end - 28. - y) / ROW_H).floor().max(1.) as usize;
        let list = [xi, y, wi, rows as f32 * ROW_H];
        o.push(Command::Rect { x: list[0], y: list[1], w: list[2], h: list[3], color: t.field });
        o.extend(render::frame(list[0], list[1], list[2], list[3], 1. / self.e, t.line));
        let show: Vec<(u32, bool, String)> = {
            let p = self.merge.as_ref().expect("panel");
            p.passing.iter().skip(from).take(rows).map(|f| (*f, p.marked.get(*f as usize).copied().unwrap_or(false), Panel::summary(&d, *f as usize))).collect()
        };
        for (k, (f, on, s)) in show.iter().enumerate() {
            let fy = y + k as f32 * ROW_H;
            let bbox = [xi, fy, wi, ROW_H];
            if preview.is_some() && shown_row == Some(*f) {
                o.push(Command::Rect { x: xi + 1., y: fy, w: wi - 2., h: ROW_H, color: t.active_header });
            } else if inside(bbox, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: xi + 1., y: fy, w: wi - 2., h: ROW_H, color: t.over });
            }
            self.paint_check(o, [xi + 6., fy + 4., 14., 14.], *on, t);
            let n = format!("{}", f + 1);
            self.label(o, &n, xi + 26., fy + 11., 12., t.muted, false);
            self.clipped(o, s, xi + 60., fy + 11., wi - 66., 13., t.text);
            self.areas.push((bbox, Action::MailMerge(Oc::Toggle(*f))));
        }
        if n_passing == 0 {
            self.label(o, "Ningún registro coincide", xi + 8., y + 11., 13., t.muted, false);
        }
        if let Some(p) = self.merge.as_mut() {
            p.list = list;
        }
        y += list[3] + 3.;
        let a = self.button(o, "Todos", xi, y, 24., Action::MailMerge(Oc::All(true)), t);
        self.button(o, "Ninguno", xi + a + 4., y, 24., Action::MailMerge(Oc::All(false)), t);
        if n_passing > rows {
            let s = trf!("{}–{} de {}", from + 1, (from + rows).min(n_passing), n_passing);
            let sw = self.width(&s, 12., false);
            self.label(o, &s, xi + wi - sw, y + 12., 12., t.muted, false);
        }
        y = list_end;
        // Preview.
        section(self, o, "Vista previa", y);
        y += 20.;
        self.paint_check(o, [xi, y + 5., 14., 14.], preview.is_some(), t);
        self.label(o, "Ver con datos", xi + 20., y + 12., SIZE, t.text, false);
        self.areas.push(([xi - 4., y, 120., 24.], Action::MailMerge(Oc::Preview)));
        if n_selected > 0 {
            let s = trf!("{} de {}", record + 1, n_selected);
            let sw = self.width(&s, SIZE, false);
            let b = self.button(o, "›", xi + wi - 24., y, 24., Action::MailMerge(Oc::Record(1)), t);
            self.label(o, &s, xi + wi - b - 6. - sw, y + 12., SIZE, t.text, false);
            self.button(o, "‹", xi + wi - b - 12. - sw - 24., y, 24., Action::MailMerge(Oc::Record(-1)), t);
        }
        y += 28.;
        let shaded = self.merge_view(self.merge.as_ref().map_or(0, |p| p.tab)).is_some_and(|v| v.shades_merge());
        self.paint_check(o, [xi, y + 5., 14., 14.], shaded, t);
        self.label(o, "Resaltar los campos", xi + 20., y + 12., SIZE, t.text, false);
        let bw = self.width("Buscar…", SIZE, false) + 20.;
        self.areas.push(([xi - 4., y, (wi - bw).max(20.), 24.], Action::MailMerge(Oc::Shade)));
        self.button(o, "Buscar…", xi + wi - bw, y, 24., Action::MailMerge(Oc::Find), t);
        y += 32.;
        // Generate.
        section(self, o, "Generar", y);
        y += 20.;
        let mut x = xi;
        for (s, q) in [("Documento", What::Document), ("PDF…", What::Pdf), ("PDF por registro…", What::Folder)] {
            let bw = self.button(o, s, x, y, 26., Action::MailMerge(Oc::Generate(q)), t);
            o.extend(render::frame(x, y, bw, 26., 1. / self.e, t.line));
            x += bw + 5.;
        }
        y += 32.;
        // In a low window, what comes next is only in the ribbon.
        let fits = y + 58. <= y0 + height;
        if fits {
            self.label(o, "Nombre de cada PDF:", xi, y + 12., 13., t.muted, false);
            let nx = xi + self.width("Nombre de cada PDF:", 13., false) + 8.;
            let c = [nx, y, (xi + wi - nx).max(40.), 24.];
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1. / self.e, t.line));
            self.clipped(o, d.fields.get(field_name).map_or("", |s| s.as_str()), c[0] + 6., y + 12., c[2] - 22., 13., t.text);
            self.label(o, "▾", c[0] + c[2] - 12., y + 12., 11., t.muted, false);
            self.areas.push((c, Action::MailMerge(Oc::NameMenu)));
            y += 32.;
            let bw = self.button(o, "Borradores de correo…", xi, y, 26., Action::MailMerge(Oc::Generate(What::Mail)), t);
            o.extend(render::frame(xi, y, bw, 26., 1. / self.e, t.line));
            y += 30.;
        }
        if let Some((h, total, _)) = work {
            let bw = self.width("Cancelar", SIZE, false) + 20.;
            let bx = [xi, y + 8., wi - bw - 8., 8.];
            o.push(Command::Rect { x: bx[0], y: bx[1], w: bx[2], h: bx[3], color: t.field });
            o.push(Command::Rect { x: bx[0], y: bx[1], w: bx[2] * h as f32 / total.max(1) as f32, h: bx[3], color: t.accent });
            o.extend(render::frame(bx[0], bx[1], bx[2], bx[3], 1. / self.e, t.line));
            self.button(o, "Cancelar", xi + wi - bw, y, 24., Action::MailMerge(Oc::Cancel), t);
            let s = if h >= total { "Componiendo las páginas…".to_string() } else { trf!("{} de {}", h, total) };
            self.clipped(o, &s, xi, y + 22., wi - bw, 12., t.muted);
        }
        self.merge_footer(o, &foot, xi, wi, y0 + height, t);
    }
    /// A message, in as many lines as it takes.
    fn merge_foot(&mut self, note: Option<String>, w: f32) -> Vec<String> {
        note.map_or(vec![], |n| self.lines(&crate::lang::sentence(&n), w, 13., 3))
    }
    fn merge_footer(&mut self, o: &mut Vec<Command>, lines: &[String], xi: f32, wi: f32, bottom: f32, t: &Theme) {
        for (i, s) in lines.iter().rev().enumerate() {
            self.clipped(o, s, xi, bottom - 12. - i as f32 * 18., wi, 13., t.text);
        }
    }
}
fn empty_template_warned(n: &Option<String>) -> bool {
    n.as_deref().is_some_and(|n| n.starts_with("Aviso:"))
}

#[cfg(test)]
#[path = "mail_merge_tests.rs"]
mod tests;
