//! Pages of a drawing on their own, also of a PDF opened in it: some of them in a PDF or in another
//! drawing, all of them shared out among several PDF files, and pages turned a quarter.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::paper::{self, Choice, Job, Origin, Target};
use super::deck::parse_range;
use super::*;
use presentation::edit::Editor;

const RANGE: u8 = 10;
const HOW: u8 = 11;
const EVERY: u8 = 12;
const GROUPS: u8 = 13;
const WHERE: u8 = 14;
/// Most files made at once.
const MAX_FILES: usize = 1000;

/// Pages chosen for a file, or for several, waiting for its name or their folder.
pub(in crate::ui) enum PagesOut {
    One(Vec<usize>),
    Several(Vec<Vec<usize>>),
    /// The folder has been asked for.
    Asked(Vec<Vec<usize>>),
}
/// The files a drawing was split into.
pub(crate) struct Parts {
    done: usize,
    total: usize,
    dir: PathBuf,
    /// Why it stopped before the last one.
    failed: Option<String>,
}
const MARKED: &str = "Hay zonas marcadas para censurar: exporta antes un PDF censurado, y saca las páginas de ese";

struct Extract {
    n: usize,
    /// To another drawing, not to a PDF.
    drawing: bool,
    secret: bool,
}
struct Split {
    n: usize,
    /// By groups, not every so many pages.
    groups: bool,
    secret: bool,
}
const WRONG: &str = "Escribe números de página, como 1-3, 5";

impl Split {
    fn parts(&self, d: &Dialog) -> Result<Vec<Vec<usize>>, String> {
        let v: Vec<Vec<usize>> = if self.groups {
            d.text(GROUPS).split([',', ';']).map(str::trim).filter(|g| !g.is_empty()).map(|g| parse_range(g, self.n).ok_or_else(|| WRONG.to_string())).collect::<Result<_, _>>()?
        } else {
            let k: usize = d.text(EVERY).trim().parse().ok().filter(|k| *k > 0).ok_or("Escribe cuántas páginas lleva cada archivo")?;
            (0..self.n).collect::<Vec<_>>().chunks(k).map(<[usize]>::to_vec).collect()
        };
        if v.is_empty() {
            return Err(WRONG.into());
        }
        if v.len() > MAX_FILES {
            return Err(trf!("Salen demasiados archivos: como mucho, {}", MAX_FILES));
        }
        Ok(v)
    }
}
fn plain_note(secret: bool) -> Option<Vec<Control>> {
    secret.then(|| vec![Control::Muted("Los PDF quedarán sin contraseña".into())])
}
impl Content for Extract {
    fn title(&self) -> String {
        "Extraer páginas".into()
    }
    fn width(&self) -> f32 {
        460.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(110., vec![vec![Control::Label(s.into())]]);
        let mut v = vec![
            vec![tag("Páginas"), Control::TextField { id: RANGE, width: 160. }, Control::Muted(trf!("de {}", self.n))],
            vec![tag("Van a"), Control::Dropdown { id: WHERE, width: 220., options: ["Un PDF nuevo", "Otro dibujo"].map(|s| crate::lang::tr(s).to_string()).to_vec(), selected: usize::from(self.drawing) }],
            vec![Control::Muted("Este dibujo se queda con todas.".into())],
        ];
        v.extend(plain_note(self.secret && !self.drawing));
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(WHERE, k) = a {
            self.drawing = k == 1;
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let v = self.chosen(d)?;
        if self.drawing {
            return app.pages_in_a_drawing(&v);
        }
        app.slides().ok_or("no se puede editar")?.extra.pages_out = Some(PagesOut::One(v));
        Ok(())
    }
}
impl Extract {
    fn chosen(&self, d: &Dialog) -> Result<Vec<usize>, String> {
        parse_range(d.text(RANGE), self.n).filter(|v| !v.is_empty()).ok_or_else(|| WRONG.into())
    }
}
impl Content for Split {
    fn title(&self) -> String {
        "Dividir en varios PDF".into()
    }
    fn width(&self) -> f32 {
        460.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Elegir la carpeta…")
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Label("Un archivo".into()), Control::Dropdown { id: HOW, width: 260., options: ["Cada cierto número de páginas", "Por cada grupo de páginas"].map(|s| crate::lang::tr(s).to_string()).to_vec(), selected: usize::from(self.groups) }]];
        v.push(if self.groups { vec![Control::Label("Grupos".into()), Control::TextField { id: GROUPS, width: 260. }] } else { vec![Control::Label("Páginas en cada uno".into()), Control::TextField { id: EVERY, width: 70. }] });
        v.push(vec![Control::Muted(match self.parts(d).map(|p| p.len()) {
            Ok(1) => "Sale 1 archivo".into(),
            Ok(k) => trf!("Salen {} archivos", k),
            Err(e) => e,
        })]);
        v.extend(plain_note(self.secret));
        v
    }
    fn example(&self, id: u8) -> Option<String> {
        (id == GROUPS).then(|| "1-3, 4, 5-8".into())
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        if let Act::Choose(HOW, k) = a {
            self.groups = k == 1;
            d.focus = if self.groups { GROUPS } else { EVERY };
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let v = self.parts(d)?;
        app.slides().ok_or("no se puede editar")?.extra.pages_out = Some(PagesOut::Several(v));
        Ok(())
    }
}

/// `1,3-5` for those pages in their order, with as many digits as the last page of all: of many apart from each
/// other, the first ones. Any system takes it in the name of a file.
fn said(v: &[usize], n: usize) -> String {
    const LONG: usize = 40;
    let digits = n.to_string().len();
    let (mut o, mut k) = (String::new(), 0);
    while k < v.len() {
        // Pages that go one after another, forwards or backwards.
        let run = |up: bool| v[k..].windows(2).take_while(|w| if up { w[1] == w[0] + 1 } else { w[1] + 1 == w[0] }).count();
        let long = run(true).max(run(false));
        let (a, b) = (v[k] + 1, v[k + long] + 1);
        let one = if long == 0 { format!("{a:0digits$}") } else { format!("{a:0digits$}-{b:0digits$}") };
        if !o.is_empty() {
            if o.len() + one.len() >= LONG {
                return o + "…";
            }
            o.push(',');
        }
        o += &one;
        k += long + 1;
    }
    o
}
/// The name of a file with some pages of another: they are said even if that of the other is very long.
fn name_of(base: &str, v: &[usize], n: usize) -> String {
    let pages = said(v, n);
    let end = (0..=base.len().min(230 - pages.len())).rev().find(|i| base.is_char_boundary(*i)).unwrap_or(0);
    format!("{} {pages}", &base[..end])
}
/// Creates a file nobody has, whose name ends so if that one is taken: what appears meanwhile is not touched.
fn create_free(name: impl Fn(usize) -> PathBuf) -> Result<PathBuf, String> {
    for k in 1.. {
        let f = name(k);
        match std::fs::File::options().write(true).create_new(true).open(&f) {
            Ok(_) => return Ok(f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && k < 100_000 => {}
            Err(e) => return Err(trf!("no se ha guardado: {}", e)),
        }
    }
    Err("no se ha podido hacer".into())
}
/// One of the files: it is made whole apart, and takes its name when it is there.
fn write_part(mut t: Job, title: &str, dir: &Path, base: &str, stop: &AtomicBool) -> Result<PathBuf, String> {
    let apart = create_free(|k| dir.join(format!(".rustyoffice-{}-{k}.pdf", std::process::id())))?;
    t.target = Target::File(apart.clone());
    let made = catch_unwind(AssertUnwindSafe(|| paper::compose(t, title, stop))).unwrap_or_else(|_| Err("hay algo en el archivo que no se puede pasar a PDF".into()));
    let r = made.and_then(|_| {
        let base = crate::platform::rules::file_name(base, cfg!(windows));
        let to = create_free(|k| dir.join(if k == 1 { format!("{base}.pdf") } else { format!("{base} ({k}).pdf") }))?;
        std::fs::rename(&apart, &to).map(|_| to.clone()).map_err(|e| {
            // The empty one just made.
            let _ = std::fs::remove_file(&to);
            trf!("no se ha guardado: {}", e)
        })
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&apart);
    }
    r
}

impl App {
    /// The pages picked a quarter to a side, with what they have.
    pub(super) fn turn_pages(&mut self, right: bool) {
        if !self.slides().is_some_and(|v| v.is_drawing() && !v.in_master()) {
            return self.notify("Esto se hace en las páginas de un dibujo");
        }
        let upright = self.with_slides(|v, f| {
            v.leave_text();
            v.sel.clear();
            let p = v.picked();
            v.editor.as_mut().ok_or("no se puede editar")?.turn_pages(&p, right, f)
        });
        if upright == Some(true) {
            self.notify("Página girada. Las tablas y los gráficos no se pueden girar: se han quedado derechos");
        }
    }
    pub(super) fn open_page_files(&mut self, split: bool) {
        let secret = self.tabs.get(self.current).is_some_and(|p| p.password.is_some());
        let Some(v) = self.slides() else { return };
        let n = v.num();
        if v.in_master() || n == 0 {
            return self.notify("Esto se hace en las páginas de un dibujo");
        }
        let picked = v.picked();
        if split {
            let d = Split { n, groups: false, secret };
            return self.open_dialog(Box::new(d), vec![(EVERY, "1".into()), (GROUPS, String::new())], EVERY);
        }
        self.open_dialog(Box::new(Extract { n, drawing: false, secret }), vec![(RANGE, super::deck::write_range(&picked))], RANGE);
    }
    fn pages_in_a_drawing(&mut self, picked: &[usize]) -> Result<(), String> {
        let from = self.tabs.get(self.current).ok_or("no se puede editar")?.id;
        let b = self.slides().and_then(|v| v.editor.as_mut()).ok_or("no se puede editar")?.slides_bytes(picked)?;
        let mut e = Editor::new(b)?;
        e.own_sizes = true;
        // It is in no file yet: closing it asks.
        e.mark_saved_at(u64::MAX);
        self.new_drawing_with(e);
        // It has what one with a password had: it is not saved, nor kept to recover it, in the clear.
        self.password_inherit(from);
        Ok(())
    }
    /// The file or folder chooser for the pages chosen in the dialog, once.
    pub(super) fn ask_page_files(&mut self) -> Option<WindowCommand> {
        let v = self.slides()?;
        let (n, out) = (v.num(), v.extra.pages_out.take()?);
        let id = self.tabs.get(self.current)?.id;
        match out {
            PagesOut::Asked(_) => {
                self.slides()?.extra.pages_out = Some(out);
                None
            }
            PagesOut::Several(v) => {
                self.slides()?.extra.pages_out = Some(PagesOut::Asked(v));
                Some(WindowCommand::Files(id, FilesFor::Parts))
            }
            PagesOut::One(v) => {
                self.signing.plain_export();
                self.pdf_saves = None;
                self.forget_export();
                if self.has_redaction_marks() {
                    self.notify(MARKED);
                    return None;
                }
                let mut t = self.job_of_all()?;
                t.choice = Choice::List(v.clone());
                let mut r = self.choose_pdf();
                if let Some(WindowCommand::SaveAs { name, .. }) = &mut r {
                    *name = format!("{}.pdf", name_of(name.strip_suffix(".pdf").unwrap_or(name), &v, n));
                    self.imp.pending = Some((id, t));
                }
                r
            }
        }
    }
    /// A job with every page, also the hidden ones: the ones chosen come out, whatever they are.
    fn job_of_all(&mut self) -> Option<Job> {
        let mut t = self.basic_job(Target::File(PathBuf::new()))?;
        let noted = self.tabs.get(self.current).is_some_and(|p| crate::formats::pdf(&p.path));
        let (v, f) = self.slides_view()?;
        let all: Vec<usize> = (0..v.num()).collect();
        if v.shown().len() < all.len() {
            let mut pages = v.pages_of(&all, false, f);
            if noted && crate::ui::print::extras::with_comments(v, &mut pages, &all) {
                t.comments = crate::ui::imposition::Comments::Notes;
            }
            t.op.show = crate::ui::print::extras::shows(v, &all);
            t.notes = Arc::new(all.iter().map(|i| v.rich_notes_of(*i)).collect());
            t.origin = Origin::Pages(Arc::new(pages), vec![]);
        }
        // A page that cannot be drawn would leave the rest with the place of another.
        if matches!(&t.origin, Origin::Pages(p, _) if p.len() != all.len()) {
            self.notify("Alguna página no se puede pasar a PDF: no se ha hecho nada");
            return None;
        }
        Some(t)
    }
    /// The folder is chosen: a PDF for each group, made in another thread. None is written over.
    pub(super) fn write_parts(&mut self, id: u64, dir: PathBuf) {
        let Some(PagesOut::Asked(groups)) = self.slides().and_then(|v| v.extra.pages_out.take()) else { return };
        if self.has_redaction_marks() {
            return self.notify(MARKED);
        }
        let Some(p) = self.tabs.get(self.current).filter(|p| p.id == id) else { return };
        if p.is_loading || p.conversion.is_some() {
            return self.notify("Espera a que termine la exportación anterior");
        }
        let title = p.title.clone();
        let base = title.rsplit_once('.').map_or(title.as_str(), |x| x.0).to_string();
        let n = self.slides().map_or(0, |v| v.num());
        let Some(first) = self.job_of_all() else { return };
        let Origin::Pages(pages, _) = &first.origin else { return };
        let jobs: Vec<(Job, String)> = groups
            .iter()
            .map(|g| (Job {
                origin: Origin::Pages(pages.clone(), vec![]),
                choice: Choice::List(g.clone()),
                odd: None,
                content: first.content,
                notes: first.notes.clone(),
                notes_page: Default::default(),
                redacted: None,
                topics: first.topics.clone(),
                marks: paper::Marks::Nothing,
                comments: first.comments,
                bookmarks: false,
                op: first.op.clone(),
                sheets: None,
                target: Target::File(PathBuf::new()),
                protected: false,
                show_it: false,
                speech: false,
                sign: None,
            }, name_of(&base, g, n)))
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let em = self.sender.clone();
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        (p.conversion, p.note, p.pdf) = (Some(stop.clone()), None, true);
        let thread = move || {
            let mut parts = Parts { done: 0, total: jobs.len(), dir, failed: None };
            for (t, base) in jobs {
                match write_part(t, &title, &parts.dir, &base, &stop) {
                    Ok(_) => parts.done += 1,
                    Err(e) => {
                        parts.failed = Some(e);
                        break;
                    }
                }
            }
            em(Event::Parts(id, parts));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            (p.conversion, p.note) = (None, Some("no se ha podido empezar".into()));
        }
    }
    pub(in crate::ui) fn parts_written(&mut self, id: u64, r: Parts) {
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) else { return };
        p.conversion = None;
        let dir = r.dir.file_name().map_or_else(|| r.dir.to_string_lossy(), |n| n.to_string_lossy());
        p.note = Some(match r.failed {
            None => trf!("{} PDF guardados en {}", r.done, dir),
            Some(e) => trf!("PDF: {}. Guardados: {} de {}, en {}", crate::lang::message(&e), r.done, r.total, dir),
        });
    }
}

#[cfg(test)]
#[path = "page_files_tests.rs"]
mod tests;
