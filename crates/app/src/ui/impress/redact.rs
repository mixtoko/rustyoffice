//! Redaction in RustyDraw, and so in the PDFs it opens: areas are marked by dragging, from the
//! chosen shapes or by looking for a text, and a new PDF is made without what is under them
//! (`pdf::redact`). The marks are shapes that hide nothing, so whatever takes them elsewhere warns.
use super::super::dialog::{Content, Control, Dialog};
use super::super::imposition::{Comments, Content as What};
use super::super::paper::{Choice, Job, Marks, Origin, Target};
use super::super::writer_layout::redact_ui::RedactOp;
use super::super::writer_layout::Am;
use super::place_shape::Shape;
use super::*;
use pdf::redact::Area;
use presentation::edit::MASTER;
use std::sync::OnceLock;

const TEXT: u8 = 10;
/// Said wherever the marks go with the drawing.
const HIDE_NOTHING: &str = "Las zonas marcadas para censurar no tapan nada: lo que hay debajo se ve y se puede copiar";

/// What a PDF is redacted of.
#[derive(Clone)]
pub(in crate::ui) enum Redaction {
    /// Done before the job: places covered, and pictures left.
    Made(usize, usize),
    /// Areas of its pages, for the job to do it.
    Areas(Arc<Plan>),
}
pub(in crate::ui) struct Plan {
    areas: Vec<Vec<Area>>,
    /// The number each page has in the drawing.
    numbers: Vec<usize>,
    /// The pages with marks go as pictures.
    whole: bool,
    said: OnceLock<String>,
}
impl Redaction {
    /// What to say once it is written.
    pub(in crate::ui) fn said(&self) -> String {
        match self {
            Redaction::Made(covered, seen) => counted(*covered, *seen),
            Redaction::Areas(p) => p.said.get().cloned().unwrap_or_default(),
        }
    }
}
fn counted(covered: usize, seen: usize) -> String {
    let mut s = format!(". {}", trf!("Sitios tapados: {}", covered));
    if seen > 0 {
        s += &format!(". {}", trf!("Imágenes sin marcar: {}; nadie ha mirado lo que se ve en ellas", seen));
    }
    s
}
/// The job without what has to be taken out of its pages, if it is of those.
pub(in crate::ui) fn applied(mut t: Job, cancel: &AtomicBool) -> Result<Job, String> {
    let Some(Redaction::Areas(plan)) = &t.redacted else { return Ok(t) };
    let mut pages = match &t.origin {
        Origin::Pages(p, _) => p.ready().filter(|p| p.len() == plan.areas.len()).ok_or("no se puede censurar")?.to_vec(),
        _ => return Err("no se puede censurar".into()),
    };
    let o = pdf::redact::redact(&mut pages, &plan.areas, plan.whole, cancel).ok_or("cancelado")?;
    let mut s = counted(o.covered, o.pictures);
    if !o.doubtful.is_empty() {
        let v: Vec<String> = o.doubtful.iter().filter_map(|i| plan.numbers.get(*i)).map(|n| (n + 1).to_string()).collect();
        s += &format!(". {}", trf!("Páginas que van como imagen, porque algo no se podía quitar con seguridad: {}", v.join(", ")));
    }
    if o.still > 0 {
        s += &format!(". {}", trf!("Lo tapado se sigue leyendo en otras líneas o enlaces: {}", o.still));
    }
    let _ = plan.said.set(s);
    t.origin = Origin::Pages(Arc::new(pages), vec![]);
    // Whatever else was asked for, nothing that is not on those pages.
    (t.marks, t.comments, t.bookmarks) = (Marks::Nothing, Comments::No, false);
    (t.notes, t.topics) = (Arc::default(), Arc::default());
    o.only_pages(&mut t.op);
    Ok(t)
}

const fn order(r: RedactOp) -> Action {
    Action::WriterLayout(Am::Redact(r))
}

impl App {
    pub(in crate::ui) fn in_slides(&self) -> bool {
        matches!(self.tabs.get(self.current).map(|p| &p.view), Some(View::Slides(_)))
    }
    pub(in crate::ui) fn drawing_has_marks(&mut self) -> bool {
        // A drawing is always read to be exported; a presentation, only if it is being edited.
        self.load_drawing();
        self.slides().and_then(|v| v.editor.as_mut()).is_some_and(|e| e.marked_pages().is_ok_and(|v| !v.is_empty()))
    }
    pub(in crate::ui) fn redact_drawing(&mut self, r: RedactOp) -> Option<WindowCommand> {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return None;
        }
        if !matches!(r, RedactOp::Menu | RedactOp::Export | RedactOp::ExportWhole) && self.slides()?.in_master() {
            self.notify("Esto se hace en las diapositivas: cierra antes la vista de patrón");
            return None;
        }
        match r {
            RedactOp::Menu => {
                let v = vec![
                    op("Marcar zonas arrastrando", "", order(RedactOp::Drag)),
                    op("Marcar o desmarcar la selección", "", order(RedactOp::Toggle)),
                    op("Marcar un texto en todo el documento…", "", order(RedactOp::All)),
                    op("Ir a la marca siguiente", "", order(RedactOp::Next)),
                    op("Quitar todas las marcas", "", order(RedactOp::Clear)),
                    rule(),
                    op("Exportar un PDF censurado…", "", order(RedactOp::Export)),
                    op("Exportar un PDF censurado, con las páginas marcadas como imagen…", "", order(RedactOp::ExportWhole)),
                ];
                self.open_menu(self.menu_pos.0, self.menu_pos.1, v);
            }
            RedactOp::Drag => {
                let v = self.slides()?;
                if v.extra.mode != more::Mode::Normal {
                    self.impress_op(Op::Mode(0));
                }
                self.go_on_marking();
            }
            RedactOp::Toggle => self.mark_chosen(),
            RedactOp::All => {
                let v = self.slides()?;
                let chosen = v.text.clone().filter(|t| t.cur != t.anchor).and_then(|t| {
                    let (a, b) = t.range();
                    Some(v.editor.as_mut()?.text_between(v.current, t.body, a, b))
                });
                let text = chosen.filter(|s| !s.contains('\n') && s.chars().count() <= 200).unwrap_or_default();
                self.open_dialog(Box::new(MarkText), vec![(TEXT, text)], TEXT);
            }
            RedactOp::Next => {
                let v = self.slides()?;
                let (now, n) = (v.current, v.num());
                let pages = v.editor.as_mut()?.marked_pages().unwrap_or_default();
                match pages.iter().filter(|p| **p < n).min_by_key(|p| (**p + n - now - 1) % n).copied() {
                    Some(i) => {
                        v.leave_text();
                        if let Err(e) = v.go_to(i) {
                            self.notify(e);
                        }
                    }
                    None => self.notify("No hay nada marcado para censurar"),
                }
            }
            RedactOp::Clear => {
                let n = self.with_slides(|v, _| {
                    v.leave_text();
                    v.sel.clear();
                    let e = v.editor.as_mut().ok_or("no se puede editar")?;
                    e.leave_groups();
                    e.clear_marks()
                });
                if n == Some(0) {
                    self.notify("No hay nada marcado para censurar");
                }
            }
            RedactOp::Export | RedactOp::ExportWhole => return self.export_redacted(false, r == RedactOp::ExportWhole),
            RedactOp::Anyway | RedactOp::Merge | RedactOp::Mail => {}
        }
        None
    }
    /// The next drag marks an area, until Esc.
    fn go_on_marking(&mut self) {
        let Some(v) = self.slides() else { return };
        v.leave_text();
        v.sel.clear();
        v.extra.place = Some(Shape::Mark);
        self.notify("Arrastra sobre lo que hay que censurar; Esc para terminar");
    }
    pub(super) fn place_mark(&mut self, from: (f32, f32), until: (f32, f32)) {
        let k = self.slides().map_or(1., |v| v.position.k.max(0.01));
        let a = [from.0.min(until.0), from.1.min(until.1), from.0.max(until.0), from.1.max(until.1)];
        // A click marks nothing.
        if (a[2] - a[0]) * k >= 3. && (a[3] - a[1]) * k >= 3. && !self.put_marks(vec![(None, vec![a])]) {
            return;
        }
        self.go_on_marking();
    }
    /// Marks on some pages, or on the one in view.
    fn put_marks(&mut self, marks: Vec<(Option<usize>, Vec<Area>)>) -> bool {
        self.with_slides(|v, _| {
            v.leave_text();
            let marks: Vec<(usize, Vec<Area>)> = marks.into_iter().map(|(i, a)| (i.unwrap_or(v.current), a)).collect();
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.leave_groups();
            v.sel.clear();
            e.insert_marks(&marks, crate::lang::tr("Zona marcada para censurar: no tapa nada")).map(|_| ())
        })
        .is_some()
    }
    /// Marks the chosen shapes, or deletes them if marks are all there is.
    fn mark_chosen(&mut self) {
        let ids = self.affected();
        let Some(v) = self.slides() else { return };
        if ids.is_empty() {
            return self.notify("Elige antes una forma");
        }
        let i = v.current;
        if v.editor.as_mut().is_some_and(|e| ids.iter().all(|id| e.labels(i, *id).is_some_and(|l| presentation::redact::is_mark_name(&l[0])))) {
            self.impress_op(Op::DeleteShapes);
            return;
        }
        // Its line goes around its box.
        const AROUND: f32 = 3.;
        let areas: Vec<Area> = ids.iter().filter_map(|id| v.shape(*id)).map(stroke::extent).map(|b| [b[0] - AROUND, b[1] - AROUND, b[2] + AROUND, b[3] + AROUND]).collect();
        self.put_marks(vec![(None, areas)]);
    }
    /// Marks a text wherever it is seen.
    fn mark_text(&mut self, text: &str) -> Result<(), String> {
        let (mut n, mut pictures) = (0, false);
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return Err("no se puede editar".into()) };
        let e = v.editor.as_mut().ok_or("no se puede editar")?;
        let mut marks = vec![];
        for i in 0..e.num() {
            let there = e.marks(i, fonts)?;
            let p = e.unmarked(i, fonts)?;
            pictures |= p.commands.iter().any(|c| matches!(c, Command::Image { .. }) || matches!(c, Command::Figure(g) if matches!(g.fill, Some(render::Paint::Image { .. } | render::Paint::Tiled(_)))));
            let mut found = pdf::redact::find(&p.commands, text);
            found.extend(find_drawn(&p.texts, text));
            // What is marked already stays as it is.
            found.retain(|f| !f.iter().all(|a| there.iter().any(|m| a[0] >= m[0] - 0.1 && a[1] >= m[1] - 0.1 && a[2] <= m[2] + 0.1 && a[3] <= m[3] + 0.1)));
            n += found.len();
            if !found.is_empty() {
                marks.push((Some(i), found.into_iter().flatten().collect()));
            }
        }
        if n > 0 && !self.put_marks(marks) {
            return Err(self.tabs.get_mut(self.current).and_then(|p| p.note.take()).unwrap_or_default());
        }
        let mut s = trf!("Marcados: {}", n);
        if pictures {
            s += &format!(". {}", crate::lang::tr("El texto de las imágenes no se busca: márcalo arrastrando"));
        }
        self.notify(s);
        Ok(())
    }
    /// The PDF without what is under the marks, and the name it is offered with.
    pub(in crate::ui) fn redacted_drawing(&mut self, whole: bool) -> Result<(Job, String), String> {
        self.prepare_slides()?;
        let p = self.tabs.get_mut(self.current).ok_or("no hay nada que exportar")?;
        let (meta, protected) = (crate::ui::tools::properties::from_tab(p), p.password.is_some());
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0).to_string();
        let View::Slides(v) = &mut p.view else { return Err("no se puede censurar".into()) };
        v.leave_text();
        let numbers = v.shown();
        let e = v.editor.as_mut().ok_or("no se puede editar")?;
        if e.marked_pages()?.iter().any(|i| *i >= MASTER) {
            return Err("Hay marcas de censura en un patrón: quítalas de ahí y ponlas en las páginas".into());
        }
        let (mut pages, mut areas) = (vec![], vec![]);
        for i in &numbers {
            areas.push(e.marks(*i, &mut self.fonts)?);
            pages.push(e.unmarked(*i, &mut self.fonts)?);
        }
        if areas.iter().all(|a| a.is_empty()) {
            return Err("No hay nada marcado para censurar".into());
        }
        let secrets = pdf::redact::secrets(&pages, &areas);
        let safe = |t: &str| !secrets.touch(t) && !t.trim().is_empty();
        let generic = || crate::lang::tr("Documento censurado").to_string();
        let title = [meta.title.trim(), &base].into_iter().find(|t| safe(t)).map_or_else(generic, |t| t.to_string());
        let mut o = pdf::Options::with_title(&title);
        o.created = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|t| t.as_secs());
        o.only_seen = true;
        let name = format!("{} ({}).pdf", if safe(&base) { base } else { generic() }, crate::lang::tr("censurado"));
        let job = Job {
            origin: Origin::Pages(Arc::new(pages), vec![]),
            choice: Choice::All,
            odd: None,
            content: What::Pages,
            notes: Arc::default(),
            topics: Arc::default(),
            marks: Marks::Nothing,
            comments: Comments::No,
            bookmarks: false,
            op: o,
            sheets: None,
            target: Target::Visor,
            protected,
            sign: None,
            show_it: false,
            speech: false,
            notes_page: Default::default(),
            redacted: Some(Redaction::Areas(Arc::new(Plan { areas, numbers, whole, said: OnceLock::new() }))),
        };
        Ok((job, name))
    }
    /// Whether what is about to be copied has marks: the shapes chosen, or the pages.
    pub(super) fn copies_marks(&mut self) -> bool {
        let Some(v) = self.slides() else { return false };
        if v.text.is_some() {
            return false;
        }
        let (i, sel) = (v.current, v.sel.clone());
        v.editor.as_mut().is_some_and(|e| if sel.is_empty() { e.marked_pages().is_ok_and(|v| !v.is_empty()) } else { e.are_marks(i, &sel) })
    }
    pub(super) fn copied_marks(&mut self) {
        self.notify(HIDE_NOTHING);
    }
}
/// Where a text is among those drawn as figures (fontwork, and what is stretched to its frame): all of
/// its shape, as it is not known where each letter is.
fn find_drawn(texts: &[layout::PageText], want: &str) -> Vec<Vec<Area>> {
    let of = |t: &layout::PageText| [t.x, t.y, t.x + t.w, t.y + t.h];
    let mut o = vec![];
    for v in texts.chunk_by(|a, b| a.turn == b.turn && of(a) == of(b)).filter(|v| v[0].turn == layout::DRAWN) {
        let (mut x, mut y) = (0., 0.);
        let mut line = vec![];
        for t in v {
            line.push(Command::Text { x, y, size: t.size, color: 0, shape: t.shape.clone(), rotation: 0. });
            x += t.shape.width * t.size;
            if t.following != layout::After::Nothing {
                (x, y) = (0., y + t.size * 1.2);
            }
        }
        if !pdf::redact::find(&line, want).is_empty() {
            o.push(vec![of(&v[0])]);
        }
    }
    o
}
/// Added to what is said of a file just written, if it has marks.
pub(in crate::ui) fn warned(p: &mut Tab, s: String) -> String {
    let View::Slides(v) = &mut p.view else { return s };
    if v.editor.as_mut().is_some_and(|e| e.marked_pages().is_ok_and(|v| !v.is_empty())) {
        format!("{s}. {}", crate::lang::tr(HIDE_NOTHING))
    } else {
        s
    }
}

struct MarkText;
impl Content for MarkText {
    fn title(&self) -> String {
        "Censurar un texto".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Column(70., vec![vec![Control::Label("Texto".into())]]), Control::TextField { id: TEXT, width: 340. }],
            vec![Control::Muted("El texto de las imágenes no se busca: márcalo arrastrando".into())],
        ]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let text = d.text(TEXT).to_string();
        if text.trim().is_empty() {
            return Err("escribe el texto que hay que censurar".into());
        }
        app.mark_text(&text)
    }
}

#[cfg(test)]
#[path = "redact_tests.rs"]
mod tests;
