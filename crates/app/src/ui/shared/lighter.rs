//! A copy of the document with lighter pictures, to send it: how many dots are enough, and what
//! the pictures take before and after; a presentation, also without what is not seen in it. The document that is open stays as it is.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use presentation::edit::{Editor, Strip};
use render::lighter::{lighter, Options, Report};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const DPI: u8 = 1;
const HIDDEN: u8 = 2;
/// Of a presentation, from here on: what of it goes too.
const STRIP: u8 = 3;
const RESOLUTIONS: [Option<u32>; 4] = [Some(220), Some(150), Some(96), None];

const NONE: &str = "Este documento no tiene imágenes";

type Shown = Vec<(Arc<Vec<u8>>, f64, f64)>;
/// The copy, its pictures, and the designs, hidden slides and notes that it does without.
pub type Outcome = Result<(Vec<u8>, Report, [usize; 3]), String>;

/// The document as it was when the dialog opened.
struct Source {
    bytes: Vec<u8>,
    /// The size on the sheet of the pictures of a workbook, in points.
    shown: Shown,
    /// It is a presentation.
    slides: bool,
}
impl Source {
    fn make(&self, o: &Options, strip: Strip) -> Outcome {
        make(&self.bytes, &self.shown, o, strip)
    }
}
fn make(b: &[u8], shown: &Shown, o: &Options, strip: Strip) -> Outcome {
    let (mut out, mut whole) = ([0; 3], None);
    if strip.any() {
        let mut e = Editor::new(b.to_vec())?;
        out = e.strip(strip)?;
        if out != [0; 3] {
            whole = Some(e.bytes()?);
        }
    }
    // A damaged picture must not bring the application down.
    catch_unwind(AssertUnwindSafe(|| {
        let mut q = ooxml::Package::from_bytes(whole.unwrap_or_else(|| b.to_vec()))?;
        let r = lighter(&mut q, o, shown)?;
        Ok((q.write()?, r, out))
    }))
    .unwrap_or_else(|_| Err(ooxml::Error::Corrupt("imagen".into())))
    .map_err(|e: ooxml::Error| e.to_string())
}

/// What was accepted, while the file for it is chosen.
pub struct Ready {
    tab: u64,
    source: Arc<Source>,
    options: Options,
    strip: Strip,
    bytes: Vec<u8>,
    report: Report,
    /// Something that is not a picture is out.
    without: bool,
}
impl Ready {
    /// The lighter form of a document that is about to be written. If it has changed since, it is
    /// made again.
    pub fn of(self, b: Vec<u8>) -> Result<Vec<u8>, String> {
        if b == self.source.bytes { Ok(self.bytes) } else { make(&b, &self.source.shown, &self.options, self.strip).map(|r| r.0) }
    }
}

/// They are made one at a time, and only the last one asked for: each may take hundreds of MB.
#[derive(Default)]
struct Turn {
    last: AtomicU64,
    one: Mutex<()>,
}
struct Ask {
    tab: u64,
    turn: Arc<Turn>,
    source: Arc<Source>,
    dpi: usize,
    drop_hidden: bool,
    strip: Strip,
    /// Result for the options of now; `None` while it is being made.
    outcome: Option<Outcome>,
    /// Number of the last one asked for: the others come late.
    number: u64,
}
impl Ask {
    fn options(&self) -> Options {
        Options { dpi: RESOLUTIONS[self.dpi], drop_hidden: self.drop_hidden }
    }
    fn start(&mut self, app: &mut App) {
        app.shared.lighter_number += 1;
        self.number = app.shared.lighter_number;
        self.outcome = None;
        self.turn.last.store(self.number, Ordering::Relaxed);
        let (source, turn, options, strip, number, send) = (self.source.clone(), self.turn.clone(), self.options(), self.strip, self.number, app.sender.clone());
        std::thread::spawn(move || {
            let _one = turn.one.lock().unwrap_or_else(|e| e.into_inner());
            if turn.last.load(Ordering::Relaxed) != number {
                return;
            }
            let r = source.make(&options, strip);
            send(Event::Shared(Message::Lighter(number, Box::new(r))));
        });
    }
}
impl Drop for Ask {
    fn drop(&mut self) {
        // Nobody waits for those that have not begun.
        self.turn.last.store(0, Ordering::Relaxed);
    }
}
/// `3,8 MB`, with the decimal sign of the user.
fn size(b: u64) -> String {
    let mb = b as f64 / 1_048_576.;
    if mb < 0.1 { format!("{} KB", b.div_ceil(1024)) } else { format!("{mb:.1} MB").replace('.', ooxml::regional::current().decimal.to_string().as_str()) }
}
impl Content for Ask {
    fn title(&self) -> String {
        "Guardar una copia más ligera".into()
    }
    fn button(&self) -> Option<&'static str> {
        Some("Guardar una copia…")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = ["220 puntos por pulgada (para imprimir)", "150 puntos por pulgada (para la pantalla)", "96 puntos por pulgada (para el correo)", "Dejar la que tienen"].map(String::from).to_vec();
        let (before, after) = match &self.outcome {
            None => (String::new(), "Calculando…".to_string()),
            Some(Err(e)) => (String::new(), e.clone()),
            Some(Ok((_, r, _))) if r.pictures == 0 => (String::new(), NONE.into()),
            Some(Ok((_, r, _))) if r.changed == 0 => (size(r.before), "Las imágenes no se pueden aligerar más con estas opciones".into()),
            Some(Ok((_, r, _))) => (size(r.before), trf!("{} (cambian {} de {})", size(r.after), r.changed, r.pictures)),
        };
        let label = |s: &str| Control::Column(170., vec![vec![Control::Label(s.into())]]);
        let mut v = vec![
            vec![label("Resolución de las imágenes"), Control::Dropdown { id: DPI, width: 260., options, selected: self.dpi }],
            vec![Control::Checkbox { id: HIDDEN, text: "Quitar lo que está recortado".into(), on: self.drop_hidden }],
        ];
        if self.source.slides {
            for (id, (text, on)) in (STRIP..).zip([("Quitar los patrones y diseños sin usar", self.strip.masters), ("Quitar las diapositivas ocultas", self.strip.hidden), ("Quitar las notas del orador", self.strip.notes)]) {
                v.push(vec![Control::Checkbox { id, text: text.into(), on }]);
            }
        }
        v.extend([
            vec![label("Las imágenes ocupan"), Control::Muted(before)],
            vec![label("En la copia ocuparán"), Control::Muted(after)],
        ]);
        if let (true, Some(Ok((b, _, [designs, hidden, notes])))) = (self.strip.any(), &self.outcome) {
            v.push(vec![label("Se quitan"), Control::Muted(trf!("{0} patrones y diseños, {1} diapositivas ocultas y las notas de {2}", designs, hidden, notes))]);
            v.push(vec![label("El archivo entero"), Control::Muted(trf!("pasa de {0} a {1}", size(self.source.bytes.len() as u64), size(b.len() as u64)))]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(DPI, i) => self.dpi = (i as usize).min(RESOLUTIONS.len() - 1),
            Act::Toggle(HIDDEN) => self.drop_hidden = !self.drop_hidden,
            Act::Toggle(k) if self.source.slides && (STRIP..STRIP + 3).contains(&k) => {
                let on = match k - STRIP {
                    0 => &mut self.strip.masters,
                    1 => &mut self.strip.hidden,
                    _ => &mut self.strip.notes,
                };
                *on = !*on;
            }
            _ => return,
        }
        self.start(app);
    }
    fn receive(&mut self, _: &mut App, _: &mut Dialog, x: Box<dyn std::any::Any>) {
        if let Ok(m) = x.downcast::<(u64, Box<Outcome>)>() {
            if m.0 == self.number {
                self.outcome = Some(*m.1);
            }
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        match self.outcome.take() {
            None => Err("Aún se está calculando".into()),
            Some(Ok((bytes, report, out))) if report.changed > 0 || out != [0; 3] => {
                app.shared.lighter = Some(Ready { tab: self.tab, source: self.source.clone(), options: self.options(), strip: self.strip, bytes, report, without: out != [0; 3] });
                app.shared.chosen = Some(Action::Shared(Cmd::File(files::Op::SaveLighter)));
                Ok(())
            }
            o => {
                let e = match &o {
                    Some(Err(e)) => e.clone(),
                    Some(Ok(_)) if self.strip.any() => "No hay nada que quitar con estas opciones".into(),
                    Some(Ok((_, r, _))) if r.pictures == 0 => NONE.into(),
                    _ => "Las imágenes no se pueden aligerar más con estas opciones".into(),
                };
                self.outcome = o;
                Err(e)
            }
        }
    }
}

impl App {
    pub(super) fn ask_lighter(&mut self) {
        if !self.confirm_cell(0, 0) || !self.load_editing() {
            return;
        }
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let mut shown = vec![];
        let b = match &mut p.view {
            View::Word(v) => v.bytes(),
            View::Slides(v) => v.bytes(),
            View::Sheet(v) => {
                for h in &v.workbook.sheets {
                    for o in &h.objects {
                        if let ::spreadsheet::Content::Image(i) = &o.content {
                            let c = ::spreadsheet::objects::bbox(h, &o.anchor);
                            shown.push((i.data.clone(), c[2] * 0.75, c[3] * 0.75));
                        }
                    }
                }
                p.editor.as_mut().ok_or_else(|| "no hay nada que guardar".to_string()).and_then(|e| e.bytes(&v.workbook))
            }
            _ => return,
        };
        let tab = p.id;
        let slides = matches!(&p.view, View::Slides(v) if v.drawing.is_none());
        match b {
            // The text of a CSV.
            Ok(b) if !b.starts_with(b"PK") => self.notify(NONE),
            Ok(bytes) => {
                let mut a = Ask { tab, turn: Default::default(), source: Arc::new(Source { bytes, shown, slides }), dpi: 1, drop_hidden: true, strip: Strip::default(), outcome: None, number: 0 };
                a.start(self);
                self.open_dialog(Box::new(a), vec![], DPI);
            }
            Err(e) => self.notify(e),
        }
    }
    pub(super) fn lighter_done(&mut self, number: u64, r: Box<Outcome>) {
        if let Some(mut d) = self.dialog.take() {
            d.with_content(|q, d| q.receive(self, d, Box::new((number, r))));
            self.dialog = Some(d);
        }
    }
    /// No file was chosen for it.
    pub(in crate::ui) fn forget_lighter(&mut self) {
        self.shared.lighter = None;
    }
    /// The file chosen for the copy.
    pub(in crate::ui) fn save_lighter_to(&mut self, id: u64, path: PathBuf) -> Option<WindowCommand> {
        let ready = self.shared.lighter.take().filter(|r| r.tab == id)?;
        let r = ready.report;
        let (without, whole) = (ready.without, [ready.source.bytes.len(), ready.bytes.len()].map(|n| size(n as u64)));
        self.shared.files.lighter = Some(ready);
        self.shared.files.lightened = None;
        let o = self.save_copy_to(id, path.clone());
        self.shared.files.lighter = None;
        let note = match self.shared.files.lightened.take() {
            Some(true) if without => trf!("Copia guardada en {0}: el archivo pasa de {1} a {2}", path.file_name().unwrap_or_default().to_string_lossy(), whole[0], whole[1]),
            Some(true) => trf!("Copia guardada en {0}: las imágenes pasan de {1} a {2}", path.file_name().unwrap_or_default().to_string_lossy(), size(r.before), size(r.after)),
            Some(false) => "Copia guardada, pero en ese formato las imágenes no se aligeran".into(),
            // The reason is said already.
            None => return o,
        };
        self.notify(note);
        o
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    /// Noise, which no format makes small.
    fn photo() -> Vec<u8> {
        let mut s = 7u32;
        let px: Vec<u8> = (0..1200 * 800 * 3).map(|_| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (s >> 25) as u8
        }).collect();
        render::image_write::jpeg(&px, 1200, 800, image::ExtendedColorType::Rgb8, 95).unwrap()
    }
    /// Until the last one asked for has come.
    fn wait(b: &mut Bench) {
        let n = b.app.shared.lighter_number;
        b.wait_for(|e| matches!(e, Event::Shared(Message::Lighter(m, _)) if *m == n));
    }
    fn largest(f: &std::path::Path) -> (String, (u32, u32)) {
        let mut q = ooxml::Package::from_bytes(std::fs::read(f).unwrap()).unwrap();
        let n = q.names().find(|n| n.contains("media/")).unwrap().to_string();
        let b = q.part(&n).unwrap();
        (n, render::image_read::dimensions(&b).unwrap())
    }

    #[test]
    fn a_lighter_copy_of_everything() {
        let d = testdir::TempDir::new("lighter");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.jpg"), photo()).unwrap();
        for (new, ext, odf) in [(Action::NewDocument, "docx", "odt"), (Action::New, "xlsx", "ods"), (Action::Impress(crate::ui::impress::Op::NewPresentation), "pptx", "odp")] {
            let mut b = Bench::new();
            b.app.make(new);
            let id = b.app.tabs[0].id;
            // Without pictures there is nothing to do, and it says so.
            b.app.make(Action::Shared(Cmd::File(files::Op::Lighter)));
            wait(&mut b);
            b.app.dialog_action(Act::Accept);
            assert_eq!(b.app.dialog.as_ref().and_then(|d| d.note.as_deref()), Some(NONE), "{ext}");
            b.app.dialog_action(Act::Cancel);
            b.app.handle_event(Event::Image(id, d.join("a.jpg")));
            for (e, dpi) in [(ext, 2u16), (odf, 2)] {
                b.app.make(Action::Shared(Cmd::File(files::Op::Lighter)));
                b.app.dialog_action(Act::Choose(DPI, dpi));
                wait(&mut b);
                b.paint();
                let c = b.action(Action::Dialog(Act::Accept));
                let Some(WindowCommand::SaveAs { purpose, id, .. }) = c else { panic!("{e}: {:?}", b.app.dialog.as_ref().map(|d| d.note.clone())) };
                let f = d.join(format!("b.{e}"));
                b.app.handle_event(purpose.answer(id, Some(f.clone())));
                let p = &b.app.tabs[0];
                assert!(p.note.as_ref().is_some_and(|n| n.contains(" a ") && n.contains("MB")), "{e}: {:?}", p.note);
                assert!(p.is_modified() && p.path.as_os_str().is_empty(), "the tab goes on with its own");
                assert!(std::fs::metadata(&f).unwrap().len() < photo().len() as u64 / 2, "{e}");
                if e == ext {
                    assert!(largest(&f).1 .0 < 1000, "{e}: {:?}", largest(&f));
                }
                // It opens.
                b.app.open(f);
                b.wait();
                let n = b.app.tabs.len();
                assert_eq!(n, 2);
                b.app.close(1);
            }
            // A normal copy, later, has it whole.
            let f = d.join(format!("c.{ext}"));
            b.app.handle_event(SavePurpose::Copy.answer(id, Some(f.clone())));
            assert_eq!(largest(&f).1, (1200, 800));
        }
    }
    #[test]
    fn a_presentation_without_what_is_not_seen() {
        let d = testdir::TempDir::new("lighter-slides");
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        e.new_slide(Some(0), 1).unwrap();
        e.set_notes(0, "only for me").unwrap();
        e.hide(1, true).unwrap();
        b.app.make(Action::Shared(Cmd::File(files::Op::Lighter)));
        for k in STRIP..STRIP + 3 {
            b.app.dialog_action(Act::Toggle(k));
        }
        wait(&mut b);
        b.paint();
        // There are no pictures, and still there is something to do.
        let c = b.action(Action::Dialog(Act::Accept));
        let Some(WindowCommand::SaveAs { purpose, id, .. }) = c else { panic!("{:?}", b.app.dialog.as_ref().map(|d| d.note.clone())) };
        let f = d.join("b.pptx");
        b.app.handle_event(purpose.answer(id, Some(f.clone())));
        let mut o = Editor::new(std::fs::read(&f).unwrap()).unwrap();
        assert_eq!((o.num(), o.notes(0).as_str()), (1, ""));
        // The one that is open has it all.
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        assert_eq!((e.num(), e.notes(0).as_str()), (2, "only for me"));
    }
    #[test]
    fn what_comes_late_is_not_used() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.make(Action::Shared(Cmd::File(files::Op::Lighter)));
        let n = b.app.shared.lighter_number;
        b.app.dialog_action(Act::Toggle(HIDDEN));
        b.app.lighter_done(n, Box::new(Err("tarde".into())));
        b.app.dialog_action(Act::Accept);
        assert_ne!(b.app.dialog.as_ref().and_then(|d| d.note.as_deref()), Some("tarde"));
        // Nobody waits for it.
        b.app.dialog_action(Act::Cancel);
        b.app.lighter_done(n + 1, Box::new(Err("tarde".into())));
        assert!(b.app.dialog.is_none());
    }
}
