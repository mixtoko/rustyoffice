//! File > Compare with Another Presentation: the slides that were added, removed, moved or changed
//! in the other one, with how they look in both, and bringing the ones that are chosen. The other
//! file is read and compared in another thread, with a copy of the one that is open.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use presentation::edit::{Comparison, Difference};
use render::Painter;

const LIST: u8 = 10;
const BRING: u8 = 11;
const ALL: u8 = 12;
const DESIGN: u8 = 13;
/// Room for each of the two pictures.
const PICTURE: (f32, f32) = (300., 170.);
const WIDTH: f32 = 640.;

/// The other presentation, and what is different in it.
pub struct Found {
    from: Editor,
    comparison: Comparison,
    /// The titles of its slides.
    titles: Vec<String>,
}
/// What the thread that compares says: the tab, its number and the name of the other file.
pub struct Message {
    tab: u64,
    num: u64,
    name: String,
    r: Result<Found, String>,
}
impl Message {
    pub fn tab(&self) -> u64 {
        self.tab
    }
}
/// A comparison in progress.
pub(in crate::ui) struct Comparing {
    num: u64,
    /// The slides that were there: if they change, it has to be done again.
    versions: Vec<u64>,
    stop: Arc<AtomicBool>,
}
impl Drop for Comparing {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

struct Versus {
    name: String,
    found: Found,
    versions: Vec<u64>,
    /// The titles of the slides here.
    titles: Vec<String>,
    chosen: Vec<bool>,
    at: usize,
    design: bool,
    /// The slide in view, here and there, and of which row.
    pictures: Option<(usize, [Option<Arc<Vec<u8>>>; 2])>,
    painter: Painter,
}

fn read(path: &Path, mut here: Editor, stop: &AtomicBool) -> Result<Found, String> {
    let mut from = super::deck::read_import(path)?.0;
    if from.num() == 0 {
        return Err("esa presentación no tiene diapositivas".into());
    }
    let titles = (0..from.num()).map(|i| from.title(i)).collect();
    let comparison = here.compare(&mut from, &|| stop.load(Relaxed))?;
    Ok(Found { from, comparison, titles })
}
/// What is different in a slide, in words. Who added it or took it away is not known: any of the two may be the newer one.
fn what(d: &Difference) -> String {
    let t = crate::lang::tr;
    if d.there.is_none() {
        return t("Solo está aquí").into();
    }
    if d.here.is_none() {
        return t("Solo está en la otra").into();
    }
    let c = &d.changes;
    let v: Vec<&str> = [(c.text, "texto"), (c.look, "objetos o aspecto"), (c.notes, "notas"), (c.motion, "transición o animación"), (c.comments, "comentarios"), (c.hidden, "mostrada u oculta"), (c.layout, "diseño")].into_iter().filter(|x| x.0).map(|x| t(x.1)).collect();
    match (d.moved, v.is_empty()) {
        (true, true) => t("Movida").into(),
        (true, false) => trf!("Movida y cambiada: {}", v.join(", ")),
        _ => trf!("Cambiada: {}", v.join(", ")),
    }
}
/// A slide as a picture, twice as large as it is shown.
fn picture(e: &mut Editor, i: usize, f: &mut Fonts, painter: &mut Painter) -> Option<Arc<Vec<u8>>> {
    let p = catch_unwind(AssertUnwindSafe(|| e.draw(i, f))).ok()?.ok()?.0;
    let (w, h) = fitted((p.width, p.height));
    let (w, h) = ((w * 2.) as usize, (h * 2.) as usize);
    let m = Map::from_page(&p, w, h, 0xFFFFFF, painter);
    let rgba: Vec<u8> = m.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect();
    render::image_write::fast_png(&rgba, w as u32, h as u32).map(Arc::new)
}
/// The size a page takes in its place.
fn fitted((w, h): (f32, f32)) -> (f32, f32) {
    let k = (PICTURE.0 / w.max(1.)).min(PICTURE.1 / h.max(1.));
    ((w * k).max(1.), (h * k).max(1.))
}

impl App {
    /// Reads the other presentation and compares it, in another thread.
    pub(super) fn start_versus(&mut self, id: u64, path: PathBuf) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let name = super::deck::file_name(&path);
        let em = self.sender.clone();
        let Some(v) = self.slides() else { return };
        v.leave_text();
        let Some(e) = v.editor.as_mut() else { return };
        e.close_group();
        let Some(copy) = e.fork() else { return self.notify("no se ha podido leer la presentación") };
        let stop = Arc::new(AtomicBool::new(false));
        let num = v.extra.comparing.as_ref().map_or(0, |c| c.num) + 1;
        v.extra.comparing = Some(Comparing { num, versions: e.versions(), stop: stop.clone() });
        self.notify(trf!("Comparando con {}…", name));
        let thread = move || {
            let r = catch_unwind(AssertUnwindSafe(|| read(&path, copy, &stop))).unwrap_or_else(|_| Err("hay algo en ese archivo que no se puede comparar".into()));
            em(Event::Versus(Box::new(Message { tab: id, num, name, r })));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            if let Some(v) = self.slides() {
                v.extra.comparing = None;
            }
            self.notify("no se ha podido empezar");
        }
    }
    /// The other presentation is compared: what is different is seen, or said if it is nothing.
    pub(in crate::ui) fn versus_done(&mut self, m: Message) {
        let Some(i) = self.tabs.iter().position(|p| p.id == m.tab) else { return };
        let p = &mut self.tabs[i];
        let View::Slides(v) = &mut p.view else { return };
        if v.extra.comparing.as_ref().is_none_or(|c| c.num != m.num) {
            return;
        }
        let Some(mut c) = v.extra.comparing.take() else { return };
        let found = match m.r {
            Ok(f) => f,
            Err(e) => {
                p.note = Some(trf!("No se ha podido comparar con {}: {}", m.name, crate::lang::message(e.strip_prefix(crate::formats::FOREIGN).unwrap_or(&e))));
                return;
            }
        };
        if found.comparison.rows.is_empty() {
            p.note = Some(crate::lang::tr(if found.comparison.design { "Las diapositivas son las mismas; solo cambia el diseño de los patrones" } else { "Las dos presentaciones son iguales" }).into());
            return;
        }
        // Something else was started meanwhile: a dialog does not come up over it.
        if i != self.current || self.dialog.is_some() || self.show.is_some() {
            p.note = Some(crate::lang::tr("Las presentaciones ya están comparadas, pero hay otra cosa abierta: vuelve a pedirlo").into());
            return;
        }
        p.note = None;
        let Some(e) = v.editor.as_mut() else { return };
        let titles = (0..e.num()).map(|i| e.title(i)).collect();
        let n = found.comparison.rows.len();
        self.open_dialog(Box::new(Versus { name: m.name, found, versions: std::mem::take(&mut c.versions), titles, chosen: vec![false; n], at: 0, design: true, pictures: None, painter: Painter::default() }), vec![], LIST);
        if let Some(mut d) = self.dialog.take() {
            d.with_content(|q, d| q.touch(self, d, Act::Choose(LIST, 0)));
            self.dialog = Some(d);
        }
    }
}

impl Versus {
    fn see(&mut self, app: &mut App) {
        if self.pictures.as_ref().is_some_and(|p| p.0 == self.at) {
            return;
        }
        let d = self.found.comparison.rows[self.at];
        let there = d.there.and_then(|j| picture(&mut self.found.from, j, &mut app.fonts, &mut self.painter));
        let mut fonts = std::mem::take(&mut app.fonts);
        let here = d.here.and_then(|i| picture(app.slides()?.editor.as_mut()?, i, &mut fonts, &mut self.painter));
        app.fonts = fonts;
        self.pictures = Some((self.at, [here, there]));
    }
}
impl Content for Versus {
    fn title(&self) -> String {
        "Comparar presentaciones".into()
    }
    fn width(&self) -> f32 {
        WIDTH
    }
    fn button(&self) -> Option<&'static str> {
        Some("Traer lo marcado")
    }
    fn cancel_button(&self) -> &'static str {
        "Cerrar"
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let c = &self.found.comparison;
        let name = |t: &str| if t.is_empty() { crate::lang::tr("Sin título").to_string() } else { t.to_string() };
        let options = c
            .rows
            .iter()
            .zip(&self.chosen)
            .map(|(d, on)| {
                let (n, t) = match (d.here, d.there) {
                    (Some(i), Some(j)) if i != j => (format!("{} → {}", i + 1, j + 1), &self.titles[i]),
                    (Some(i), _) => ((i + 1).to_string(), &self.titles[i]),
                    (None, j) => (format!("→ {}", j.unwrap_or(0) + 1), &self.found.titles[j.unwrap_or(0)]),
                };
                format!("{}{n}. {} — {}", if *on { "✓ " } else { "     " }, name(t), what(d))
            })
            .collect();
        let row = &c.rows[self.at];
        let [here, there] = self.pictures.as_ref().map(|p| p.1.clone()).unwrap_or_default();
        let side = |title: &str, png: Option<Arc<Vec<u8>>>, there: bool| {
            let none = if there { "" } else { "No está" };
            Control::Column(PICTURE.0 + 8., vec![vec![Control::Label(title.into())], vec![Control::Picture { png, size: PICTURE, none }]])
        };
        let n = self.chosen.iter().filter(|c| **c).count();
        let mut v = vec![
            vec![Control::Muted(trf!("{}. Diferencias: {}. Diapositivas iguales: {}", self.name, c.rows.len(), c.same))],
            vec![Control::List { id: LIST, width: WIDTH - 32., rows: 8, options, selected: self.at }],
            vec![side("Aquí", here, row.here.is_some()), side("En la otra", there, row.there.is_some())],
            vec![
                Control::Checkbox { id: BRING, text: if row.there.is_none() { "Quitarla de aquí" } else { "Traer este cambio" }.into(), on: self.chosen[self.at] },
                Control::Button { id: ALL, text: if n == c.rows.len() { "Desmarcar todas" } else { "Marcar todas" }.into() },
                Control::Muted(trf!("{} de {}", n, c.rows.len())),
            ],
            vec![Control::Checkbox { id: DESIGN, text: "Conservar su diseño".into(), on: self.design }],
        ];
        if c.design {
            v.push(vec![Control::Muted("También cambia el diseño de los patrones.".into())]);
        }
        v
    }
    fn mark(&self, id: u8) -> Option<Act> {
        (id == LIST).then_some(Act::Toggle(BRING))
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, k) => {
                let k = (k as usize).min(self.chosen.len() - 1);
                self.at = k;
                self.see(app);
            }
            Act::Toggle(BRING) => self.chosen[self.at] = !self.chosen[self.at],
            Act::Toggle(DESIGN) => self.design = !self.design,
            Act::Button(ALL) => {
                let on = self.chosen.contains(&false);
                self.chosen.fill(on);
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let chosen: Vec<usize> = (0..self.chosen.len()).filter(|k| self.chosen[*k]).collect();
        if chosen.is_empty() {
            return Err("Marca antes lo que quieras traer".into());
        }
        let (found, design, versions) = (&mut self.found, self.design, &self.versions);
        app.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            if e.versions() != *versions {
                return Err("la presentación ha cambiado: compárala otra vez".into());
            }
            let made = catch_unwind(AssertUnwindSafe(|| e.bring(&mut found.from, &found.comparison, &chosen, design))).unwrap_or_else(|_| Err("no se ha podido hacer".into()))?;
            let near = v.current.min(v.num() - 1);
            v.show_new(if made.is_empty() { vec![near] } else { made });
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())?;
        if app.fonts_left() {
            if let Some(p) = app.tabs.get_mut(app.current) {
                p.warnings.push(crate::lang::tr(super::deck::FONTS_LEFT).into());
            }
        }
        app.notify(trf!("Cambios traídos: {}", chosen.len()));
        Ok(())
    }
}

#[cfg(test)]
#[path = "versus_tests.rs"]
mod tests;
