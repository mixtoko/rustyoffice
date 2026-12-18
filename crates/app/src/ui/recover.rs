//! Automatic recovery: every few minutes it copies what has not been saved and, on start-up
//! after an unexpected shutdown, offers to recover it.
//!
//! The timer is only armed when there are uncopied changes: at rest it does not wake the CPU. The copy
//! (turning the document into bytes) is made in the interface, but only when the user has not
//! touched anything for a while; writing it to disk happens in another thread.
use super::common::{Dialog, Op};
use super::*;
use crate::recovery::{Store, Orphan, Info};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// With nothing touched for this long, a copy can be made without getting in the way.
const IDLE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(crate) struct Recovery {
    /// Without a store nothing is copied (tests, `--screenshot`, `--pdf`).
    pub storage: Option<Store>,
    /// Copied version of each tab.
    copied: HashMap<u64, u64>,
    armed: bool,
    /// Last drawing: someone is using the application.
    pub activity: Option<Instant>,
    /// How long the last copy took to turn into bytes.
    pub last: Option<Duration>,
}

fn version(p: &Tab) -> Option<u64> {
    match &p.view {
        View::Word(v) => v.version(),
        View::Sheet(_) => p.editor.as_ref().map(|e| e.version()),
        // Not while a text box or the notes are being typed: copying would close them.
        View::Slides(v) if v.text.is_none() && v.notes_field.is_none() => v.editor.as_ref().map(|e| e.current_version()),
        _ => None,
    }
}
/// Extension of the copy: it says how to read it back.
fn copy_ext(p: &Tab) -> String {
    let e = p.path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let e = match &p.view {
        View::Word(_) if matches!(e.as_str(), "docm" | "dotx" | "dotm") => &e,
        View::Word(_) => "docx",
        View::Sheet(_) if p.editor.as_ref().is_some_and(|e| e.is_csv()) => "csv",
        View::Sheet(_) if matches!(e.as_str(), "xlsm" | "xltx" | "xltm") => &e,
        View::Slides(v) if v.is_drawing() => "odg",
        View::Slides(_) if matches!(e.as_str(), "pptm" | "potx" | "potm" | "ppsx" | "ppsm") => &e,
        View::Slides(_) => "pptx",
        _ => "xlsx",
    };
    e.to_string()
}
/// «hoy a las 10:32», «ayer a las…» or «el 17-12-2026 a las…».
fn when_text(s: u64) -> String {
    let local = |s: u64| s as i64 + ooxml::local_utc_offset(s as i64);
    let (l, today) = (local(s), local(crate::recovery::now()));
    let time = format!("{:02}:{:02}", l.rem_euclid(86_400) / 3600, l.rem_euclid(3600) / 60);
    match today.div_euclid(86_400) - l.div_euclid(86_400) {
        0 => trf!("de hoy a las {}", time),
        1 => trf!("de ayer a las {}", time),
        _ => {
            let (a, m, d) = crate::templates::civil(l.div_euclid(86_400));
            trf!("del {}-{}-{} a las {}", d, m, a, time)
        }
    }
}

impl App {
    /// Turns on recovery copies and looks for those of a session that ended badly.
    pub fn start_recovery(&mut self) {
        if let Some(a) = Store::default_value() {
            self.start_recovery_with(a);
        }
    }
    pub(crate) fn start_recovery_with(&mut self, a: Store) {
        // Each component offers its own documents; a window without one, all of them.
        let own = match self.suite.component {
            crate::component::Component::Writer => Some(crate::templates::Kind::Writer),
            crate::component::Component::Calc => Some(crate::templates::Kind::Calc),
            crate::component::Component::Impress => Some(crate::templates::Kind::Impress),
            crate::component::Component::Office | crate::component::Component::Draw => None,
        };
        // A drawing's copy is its PPTX tagged `odg`: only RustyDraw and the launcher offer it.
        let drawing = self.suite.component == crate::component::Component::Draw;
        let kind = |e: &str| if e == "csv" { Some(crate::templates::Kind::Calc) } else { crate::templates::Kind::from_ext(e) };
        let h: Vec<Orphan> = a.orphans().into_iter().filter(|h| if drawing { h.info.ext == "odg" } else { own.is_none() || kind(&h.info.ext) == own }).collect();
        self.common.recovery.storage = Some(a);
        if !h.is_empty() {
            self.common.dialog = Some(Dialog::Recover(h));
        }
    }
    /// Needs a new copy, or removing the one it has.
    fn pending(&self, p: &Tab) -> bool {
        let r = &self.common.recovery;
        let Some(a) = &r.storage else { return false };
        // A protected document is never copied in the clear.
        if p.is_loading || p.password.is_some() {
            return false;
        }
        if p.is_modified() {
            version(p) != r.copied.get(&p.id).copied()
        } else {
            a.has(p.id)
        }
    }
    /// After each drawing: if there are uncopied changes, arms the timer.
    pub(super) fn watch_recovery(&mut self) {
        let r = &mut self.common.recovery;
        if r.storage.is_none() {
            return;
        }
        r.activity = Some(Instant::now());
        if r.armed || !self.tabs.iter().any(|p| self.pending(p)) {
            return;
        }
        let a = crate::settings::current();
        let m = match a.minutes() {
            0 if !a.autosave() => return,
            0 => crate::settings::DEFAULT_MINUTES,
            m => m,
        };
        self.arm(Duration::from_secs(u64::from(m) * 60));
    }
    fn arm(&mut self, wait: Duration) {
        let em = self.sender.clone();
        let h = std::thread::Builder::new().name("reloj".into()).stack_size(64 << 10).spawn(move || {
            std::thread::sleep(wait);
            em(Event::Recover);
        });
        self.common.recovery.armed = h.is_ok();
    }
    /// The timer went off: copies (or saves) one document, and moves on to the next if there are more.
    pub(super) fn recovery_tick(&mut self) {
        self.common.recovery.armed = false;
        if self.common.recovery.storage.is_none() {
            return;
        }
        // With the user in the middle of something, it waits for them to stop.
        let busy = self.prompt.is_some() || self.menu.is_some() || self.dnd != Drag::No;
        if busy || self.common.recovery.activity.is_some_and(|t| t.elapsed() < IDLE) {
            return self.arm(IDLE);
        }
        let Some(i) = self.tabs.iter().position(|p| self.pending(p)) else { return };
        self.copy_tab(i);
        if self.tabs.iter().any(|p| self.pending(p)) {
            // Whatever the user did in the meantime goes first in the queue.
            self.arm(Duration::ZERO);
        }
    }
    fn copy_tab(&mut self, i: usize) {
        let p = &self.tabs[i];
        let id = p.id;
        if !p.is_modified() {
            return self.forget_copy(id);
        }
        let named = !p.path.as_os_str().is_empty() && p.cell.is_none() && matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_));
        if named && crate::settings::autosave_enabled() && stamp(&p.path) == p.stamp {
            let (before, path) = (self.current, p.path.clone());
            self.current = i;
            self.write_to(path);
            self.current = before;
            if self.tabs.get(i).is_some_and(|p| p.id == id && !p.is_modified()) {
                return;
            }
        }
        let p = &mut self.tabs[i];
        let v = version(p);
        let t = Instant::now();
        let b = p.bytes();
        self.common.recovery.last = Some(t.elapsed());
        let info = Info { path: p.path.clone(), title: p.title.clone(), ext: copy_ext(p), date: crate::recovery::now(), stamp: p.stamp };
        // If it cannot, it waits for the next change: never in a loop.
        self.common.recovery.copied.insert(id, v.unwrap_or(0));
        match (b, self.common.recovery.storage.as_mut()) {
            (Ok(b), Some(a)) => a.save(id, info, b),
            (Err(e), _) => self.tabs[i].note = Some(trf!("No se ha podido hacer la copia de recuperación: {}", e)),
            _ => {}
        }
    }
    /// The document has been saved or closed: its copy is no longer needed.
    pub(super) fn forget_copy(&mut self, id: u64) {
        let r = &mut self.common.recovery;
        r.copied.remove(&id);
        if let Some(a) = &mut r.storage {
            a.delete(id);
        }
    }
    /// Normal shutdown: no copy is left.
    pub(super) fn finish_recovery(&mut self) {
        if let Some(a) = &mut self.common.recovery.storage {
            a.finalize();
        }
        self.common.recovery.copied.clear();
    }

    pub(super) fn answer_recovery(&mut self, o: Op) -> Option<WindowCommand> {
        let Some(Dialog::Recover(v)) = &self.common.dialog else { return None };
        let every = v.clone();
        let (remove, order): (Vec<usize>, Option<WindowCommand>) = match o {
            Op::Recover(i) | Op::SaveIn(i) => {
                let h = every.get(i as usize)?;
                let another = matches!(o, Op::SaveIn(_));
                match self.recover(h, another) {
                    Ok(()) => (vec![i as usize], if another { self.save_as() } else { None }),
                    Err(e) => {
                        self.notify(trf!("No se ha recuperado «{}»: {}", h.info.title, e));
                        (vec![], None)
                    }
                }
            }
            Op::Discard(i) => {
                let h = every.get(i as usize)?;
                if let Some(a) = &self.common.recovery.storage {
                    a.discard(h);
                }
                (vec![i as usize], None)
            }
            Op::RecoverAll => {
                let mut bad = vec![];
                for h in &every {
                    if let Err(e) = self.recover(h, false) {
                        bad.push(format!("«{}»: {e}", h.info.title));
                    }
                }
                if !bad.is_empty() {
                    self.notify(format!("No se ha recuperado {}", bad.join(", ")));
                }
                ((0..every.len()).collect(), None)
            }
            Op::DiscardAll => {
                if let Some(a) = &self.common.recovery.storage {
                    every.iter().for_each(|h| a.discard(h));
                }
                ((0..every.len()).collect(), None)
            }
            _ => ((0..every.len()).collect(), None),
        };
        if let Some(Dialog::Recover(v)) = &mut self.common.dialog {
            let mut k = 0;
            v.retain(|_| {
                k += 1;
                !remove.contains(&(k - 1))
            });
            if v.is_empty() {
                self.common.dialog = None;
            }
        }
        order
    }
    /// Opens the copy as a document with unsaved changes, pointing at its original file
    /// (or untitled, to save it elsewhere).
    fn recover(&mut self, h: &Orphan, elsewhere: bool) -> Result<(), String> {
        let b = Store::read(h)?;
        let title = if elsewhere || h.info.path.as_os_str().is_empty() {
            self.free_title(h.info.title.rsplit_once('.').map_or(h.info.title.as_str(), |x| x.0))
        } else {
            h.info.title.clone()
        };
        let id = self.tab_from_bytes(title, &h.info.ext, b)?;
        let i = self.tabs.iter().position(|p| p.id == id).ok_or("no se ha abierto")?;
        // From now on it belongs to this session: nobody else will offer it, and it stays protected until it is saved.
        let r = self.common.recovery.storage.as_mut().ok_or("sin carpeta de recuperación").and_then(|a| a.adopt(h, id).map_err(|_| "otra ventana ya la ha recuperado"));
        if let Err(e) = r {
            self.close(i);
            return Err(e.into());
        }
        let p = &mut self.tabs[i];
        if !elsewhere && !h.info.path.as_os_str().is_empty() {
            p.path = h.info.path.clone();
            // If the original changed after the copy, saving will ask before overwriting it.
            p.stamp = h.info.stamp;
        }
        match &mut p.view {
            View::Word(v) => v.unsaved(),
            View::Slides(v) => {
                if let Some(e) = &mut v.editor {
                    e.unsaved()
                }
            }
            _ => {
                if let Some(e) = &mut p.editor {
                    e.unsaved()
                }
            }
        }
        p.note = Some(trf!("Recuperado de la copia {}: revísalo y guárdalo", when_text(h.info.date)));
        let v = version(p).unwrap_or(0);
        self.common.recovery.copied.insert(id, v);
        Ok(())
    }

    pub(super) fn paint_recovery(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Dialog::Recover(v)) = &self.common.dialog else { return };
        const ROW_H: f32 = 58.;
        let n = v.len();
        let fit = (((ah - 190.) / ROW_H).floor().max(1.) as usize).min(6);
        let rows: Vec<(String, String, String)> = v
            .iter()
            .take(fit)
            .map(|h| {
                let place = if h.info.path.as_os_str().is_empty() { "Documento nuevo, nunca guardado".to_string() } else { h.info.path.display().to_string() };
                (h.info.title.clone(), place, format!("copia {}", when_text(h.info.date)))
            })
            .collect();
        let w = 700f32.min(aw - 16.);
        let height = 150. + rows.len() as f32 * ROW_H + if n > fit { 22. } else { 0. };
        let (x, y) = self.dialog_frame(o, aw, ah, w, height, "Recuperar documentos", t);
        let warning = trf!("{} no se cerró bien. Tenías estos cambios sin guardar:", self.suite.component.name());
        self.label(o, &warning, x + 20., y + 56., SIZE, t.muted, false);
        let bold = self.fonts.find("Carlito", true, false);
        for (i, (title, place, date)) in rows.iter().enumerate() {
            let y0 = y + 72. + i as f32 * ROW_H;
            o.push(Command::Rect { x: x + 12., y: y0 + ROW_H - 1., w: w - 24., h: 1. / self.e, color: t.line });
            let mut bx = x + w - 20.;
            for (s, a) in [("Descartar", Op::Discard(i as u16)), ("Guardar en…", Op::SaveIn(i as u16)), ("Recuperar", Op::Recover(i as u16))] {
                bx -= self.width(s, SIZE, false) + 28.;
                self.dialog_button(o, s, bx, y0 + 14., false, Action::Common(a), t);
                bx -= 6.;
            }
            let width = (bx - x - 30.).max(20.);
            let shape = self.fonts.shape_text(&bold, title);
            o.push(Command::Clip { x: x + 20., y: y0, w: width, h: ROW_H });
            o.push(Command::Text { x: x + 20., y: y0 + 20., size: SIZE, color: t.text, shape, rotation: 0. });
            o.push(Command::EndClip);
            self.clipped(o, place, x + 20., y0 + 34., width, 12.5, t.muted);
            self.clipped(o, date, x + 20., y0 + 49., width, 12.5, t.muted);
        }
        if n > fit {
            self.label(o, &trf!("y {} más: aparecerán al recuperar o descartar estos", n - fit), x + 20., y + 72. + fit as f32 * ROW_H + 10., 13., t.muted, false);
        }
        let yb = y + height - 46.;
        let mut bx = x + w - 20.;
        for (s, a, p) in [("Más tarde", Op::Later, false), ("Descartar todos", Op::DiscardAll, false), ("Recuperar todos", Op::RecoverAll, true)] {
            bx -= self.width(s, SIZE, false) + 28.;
            self.dialog_button(o, s, bx, yb, p, Action::Common(a), t);
            bx -= 8.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn folder(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oficina-ui-recup-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    fn tic(b: &mut Bench) {
        b.app.common.recovery.activity = None;
        b.app.handle_event(Event::Recover);
        b.app.common.recovery.storage.as_mut().unwrap().wait(Duration::from_secs(5));
    }
    fn copies(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn copies_only_changes_and_deletes_on_close() {
        let d = folder("cerrar");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_document();
        b.paint();
        // Without changes there is nothing to copy and no timer.
        assert!(!b.app.common.recovery.armed);
        tic(&mut b);
        assert!(copies(&d).is_empty());
        b.app.key(Key::Char('h'), Mods::default(), Some("hola"));
        b.paint();
        assert!(b.app.common.recovery.armed, "un cambio arma el reloj");
        // While the user is typing, it waits.
        b.app.handle_event(Event::Recover);
        assert!(copies(&d).is_empty());
        tic(&mut b);
        let pid = std::process::id();
        let id = b.app.tabs[0].id;
        assert_eq!(copies(&d), [format!("{pid}-{id}.docx"), format!("{pid}-{id}.info"), format!("sesion-{pid}")]);
        let before = std::fs::metadata(d.join(format!("{pid}-{id}.docx"))).unwrap().modified().unwrap();
        // With no more changes it is neither copied again nor armed.
        b.paint();
        assert!(!b.app.common.recovery.armed);
        assert!(b.app.common.recovery.last.is_some());
        // Closing without saving deletes it.
        b.app.request_close(0);
        b.app.make(Action::DontSave(After::Close));
        b.app.common.recovery.storage.as_mut().unwrap().wait(Duration::from_secs(5));
        assert!(copies(&d).is_empty(), "{:?}", copies(&d));
        let _ = before;
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn save_deletes_copy_and_quit_leaves_nothing() {
        let d = folder("guardar");
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.app.new_workbook();
        b.app.new_document();
        b.app.key(Key::Char('a'), Mods::default(), Some("a"));
        b.app.choose(0);
        b.app.key(Key::Char('7'), Mods::default(), Some("7"));
        b.app.key(Key::Enter, Mods::default(), None);
        b.paint();
        tic(&mut b);
        tic(&mut b);
        assert_eq!(copies(&d).len(), 5, "{:?}", copies(&d));
        // Saving the sheet removes its copy.
        let f = d.join("libro.xlsx");
        let id = b.app.tabs[0].id;
        b.app.save_to(id, f.clone());
        assert!(!b.app.tabs[0].is_modified());
        b.app.common.recovery.storage.as_mut().unwrap().wait(Duration::from_secs(5));
        assert_eq!(copies(&d).len(), 4, "{:?}", copies(&d));
        // Quitting with the document discarded leaves nothing from the session.
        b.app.choose(1);
        b.app.make(Action::DontSave(After::Quit));
        assert_eq!(b.app.quit(), Some(WindowCommand::Quit));
        assert_eq!(copies(&d), ["libro.xlsx"]);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn unexpected_shutdown_and_recover() {
        let d = folder("recuperar");
        std::fs::create_dir_all(&d).unwrap();
        let original = d.join("carta.docx");
        // Session cut off without closing: its process no longer exists.
        let dead = {
            let mut h = std::process::Command::new("true").spawn().unwrap();
            let p = h.id();
            h.wait().unwrap();
            p
        };
        {
            let mut b = Bench::new();
            b.app.start_recovery_with(Store::with_pid(d.clone(), dead, 1));
            b.app.new_document();
            b.app.key(Key::Char('x'), Mods::default(), Some("Texto recuperado"));
            b.app.save_to(b.app.tabs[0].id, original.clone());
            b.app.key(Key::Char('x'), Mods::default(), Some(" y sin guardar"));
            b.app.new_workbook();
            b.app.key(Key::Char('5'), Mods::default(), Some("5"));
            b.app.key(Key::Enter, Mods::default(), None);
            b.paint();
            tic(&mut b);
            tic(&mut b);
            // The application dies here: there is no `quit()` or `close()`.
            std::mem::forget(b);
        }
        let saved = std::fs::read(&original).unwrap();
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        let Some(Dialog::Recover(v)) = &b.app.common.dialog else { panic!("no se ofrece recuperar") };
        assert_eq!(v.len(), 2);
        b.paint();
        // The panel is shown, with its buttons.
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Common(Op::Recover(1))));
        b.action(Action::Common(Op::RecoverAll));
        assert!(b.app.common.dialog.is_none());
        assert_eq!(b.app.tabs.len(), 2);
        let w = b.app.tabs.iter().find(|p| matches!(p.view, View::Word(_))).unwrap();
        assert_eq!(w.path, original);
        assert_eq!(w.title, "carta.docx");
        assert!(w.is_modified());
        let View::Word(v) = &w.view else { unreachable!() };
        let all: String = v.pages.iter().flat_map(|p| &p.texts).map(|t| &*t.shape.text).collect();
        assert!(all.contains("y sin guardar"), "lleva lo no guardado: {all}");
        let h = b.app.tabs.iter().find(|p| matches!(p.view, View::Sheet(_))).unwrap();
        assert!(h.path.as_os_str().is_empty() && h.is_modified());
        // The original stays as it was until it is saved.
        assert_eq!(std::fs::read(&original).unwrap(), saved);
        let i = b.app.tabs.iter().position(|p| p.path == original).unwrap();
        b.app.choose(i);
        assert_eq!(b.app.save(After::Nothing), None);
        assert!(!b.app.tabs[i].is_modified());
        assert_ne!(std::fs::read(&original).unwrap(), saved);
        // Nothing from the dead session.
        b.app.common.recovery.storage.as_mut().unwrap().wait(Duration::from_secs(5));
        assert!(!copies(&d).iter().any(|n| n.contains(&dead.to_string())), "{:?}", copies(&d));
        assert!(Store::new(d.clone()).orphans().is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn discard_and_save_elsewhere() {
        let d = folder("descartar");
        let dead = {
            let mut h = std::process::Command::new("true").spawn().unwrap();
            let p = h.id();
            h.wait().unwrap();
            p
        };
        let mut former = Store::with_pid(d.clone(), dead, 1);
        for (id, t) in [(1, "uno.xlsx"), (2, "dos.xlsx")] {
            let b = crate::templates::builtin(crate::templates::Sketch::Expenses, &Default::default());
            former.save(id, Info { path: d.join(t), title: t.into(), ext: "xlsx".into(), date: crate::recovery::now(), stamp: None }, b);
        }
        former.wait(Duration::from_secs(5));
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.clone()));
        b.paint();
        b.action(Action::Common(Op::Discard(0)));
        let Some(Dialog::Recover(v)) = &b.app.common.dialog else { panic!() };
        assert_eq!(v.len(), 1);
        let r = b.action(Action::Common(Op::SaveIn(0)));
        assert!(matches!(r, Some(WindowCommand::SaveAs { .. })), "{r:?}");
        assert!(b.app.common.dialog.is_none());
        assert!(b.app.tabs[0].path.as_os_str().is_empty());
        assert!(b.app.tabs[0].is_modified());
        assert!(Store::new(d.clone()).orphans().is_empty());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn readable_dates() {
        let now = crate::recovery::now();
        assert!(when_text(now).starts_with("de hoy a las "));
        assert!(when_text(now - 86_400).starts_with("de ayer a las "));
        assert!(when_text(1_000_000_000).starts_with("del 9-9-2001 a las "));
    }
}
