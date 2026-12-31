//! Recent documents: the pinned ones first, with the preview the file itself carries.
use ooxml::light_sort::LightSort as _;
use super::*;
use crate::component::Component;
use crate::recent;

const ROW: f32 = 40.;
const ROWS: usize = 11;
const PREVIEW: f32 = 210.;
/// Bigger pictures than these are no previews.
const MAX_BYTES: u64 = 2 << 20;
const MAX_SIDE: u32 = 2048;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Op {
    Nothing,
    Close,
    Open(u8),
    Pin(u8),
    Remove(u8),
    /// All but the pinned ones: the first time it only asks.
    Clear,
}
struct Row {
    path: PathBuf,
    pinned: bool,
    when: String,
    /// It is no longer in its place, as far as is known.
    gone: bool,
}
enum Preview {
    Waiting,
    None,
    Image(Arc<Vec<u8>>, f32, f32),
}
pub(in crate::ui) struct Panel {
    rows: Vec<Row>,
    at: usize,
    from: usize,
    /// Rows that fit in the window.
    shown: usize,
    preview: Option<(PathBuf, Preview)>,
    /// It has been asked whether to empty it.
    sure: bool,
}

/// The preview Office and LibreOffice save inside the file. Reads only that part of it.
fn thumbnail(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    if !path.is_file() {
        return None;
    }
    let mut q = ooxml::Package::open(path).ok()?;
    q.limit_parts(MAX_BYTES);
    ["Thumbnails/thumbnail.png", "docProps/thumbnail.jpeg", "docProps/thumbnail.jpg", "docProps/thumbnail.png"].into_iter().find_map(|n| {
        let b = q.part(n).ok()?;
        let (w, h, _) = render::image_size(&b)?;
        (w > 0 && h > 0 && w <= MAX_SIDE && h <= MAX_SIDE).then_some((b, w, h))
    })
}

impl App {
    pub(super) fn open_recent(&mut self) {
        let c = self.suite.component;
        let pinned = recent::pinned();
        self.open_recent_with(pinned, recent::read(), |p| c == Component::Office || Component::from_extension(p) == Some(c));
    }
    fn open_recent_with(&mut self, pinned: Vec<PathBuf>, list: Vec<recent::Recent>, own: impl Fn(&Path) -> bool) {
        // Only by extension: looking inside each file would delay the panel.
        let date = |p: &Path| list.iter().find(|r| r.path == p).map(|r| recent::local_date(r.when_text)).unwrap_or_default();
        let mut rows: Vec<Row> = pinned.iter().filter(|p| own(p)).map(|p| Row { path: p.clone(), pinned: true, when: date(p), gone: false }).collect();
        rows.extend(list.iter().filter(|r| own(&r.path) && !pinned.contains(&r.path)).map(|r| Row { path: r.path.clone(), pinned: false, when: recent::local_date(r.when_text), gone: false }));
        self.menu = None;
        let (all, em): (Vec<PathBuf>, _) = (rows.iter().map(|r| r.path.clone()).collect(), self.sender.clone());
        if !all.is_empty() {
            // In another thread: a folder of the network may take long.
            std::thread::spawn(move || em(Event::Shared(Message::Gone(all.into_iter().filter(|p| !p.exists()).collect()))));
        }
        self.shared.recent = Some(Panel { rows, at: 0, from: 0, shown: ROWS, preview: None, sure: false });
        self.preview_recent();
    }
    /// Asks for the preview of the chosen one, in another thread: a network drive may take long.
    fn preview_recent(&mut self) {
        let Some(p) = &mut self.shared.recent else { return };
        let Some(path) = p.rows.get(p.at).map(|r| r.path.clone()) else {
            p.preview = None;
            return;
        };
        if p.preview.as_ref().is_some_and(|x| x.0 == path) {
            return;
        }
        p.preview = Some((path.clone(), Preview::Waiting));
        let em = self.sender.clone();
        std::thread::spawn(move || {
            let t = catch_unwind(AssertUnwindSafe(|| thumbnail(&path))).unwrap_or(None);
            em(Event::Shared(Message::Preview(path, t)));
        });
    }
    pub(super) fn recent_gone(&mut self, gone: Vec<PathBuf>) {
        if let Some(p) = &mut self.shared.recent {
            p.rows.iter_mut().for_each(|r| r.gone = gone.contains(&r.path));
        }
    }
    pub(super) fn preview_ready(&mut self, path: PathBuf, t: Option<(Vec<u8>, u32, u32)>) {
        if let Some(x) = self.shared.recent.as_mut().and_then(|p| p.preview.as_mut()).filter(|x| x.0 == path) {
            x.1 = t.map_or(Preview::None, |(b, w, h)| Preview::Image(Arc::new(b), w as f32, h as f32));
        }
    }
    pub(super) fn recent_op(&mut self, o: Op) {
        let Some(p) = &mut self.shared.recent else { return };
        let sure = std::mem::replace(&mut p.sure, o == Op::Clear);
        match o {
            Op::Nothing => {}
            Op::Clear if !sure => {}
            Op::Clear => {
                let gone: Vec<PathBuf> = p.rows.iter().filter(|r| !r.pinned).map(|r| r.path.clone()).collect();
                p.rows.retain(|r| r.pinned);
                (p.at, p.from, p.sure) = (0, 0, false);
                recent::clear(&gone);
            }
            Op::Close => self.shared.recent = None,
            Op::Open(i) => {
                let Some(path) = p.rows.get(i as usize).map(|r| r.path.clone()) else { return };
                self.shared.recent = None;
                self.open(path);
            }
            Op::Pin(i) => {
                let i = i as usize;
                let full = p.rows.iter().filter(|r| r.pinned).count() >= recent::MAX_PINNED;
                let Some(r) = p.rows.get_mut(i).filter(|r| r.pinned || !full) else { return };
                r.pinned = !r.pinned;
                recent::pin(&r.path, r.pinned);
                // It stays chosen in its new place: pinned ones go first.
                let path = r.path.clone();
                p.rows.light_sort_by_key(|r| !r.pinned);
                p.at = p.rows.iter().position(|r| r.path == path).unwrap_or(0);
                self.reveal_recent();
            }
            Op::Remove(i) => {
                if (i as usize) < p.rows.len() {
                    let r = p.rows.remove(i as usize);
                    p.at = p.at.min(p.rows.len().saturating_sub(1));
                    recent::remove(&r.path);
                    if r.pinned {
                        recent::pin(&r.path, false);
                    }
                    self.reveal_recent();
                }
            }
        }
        self.preview_recent();
    }
    fn reveal_recent(&mut self) {
        if let Some(p) = &mut self.shared.recent {
            p.from = p.from.min(p.at).max((p.at + 1).saturating_sub(p.shown)).min(p.rows.len().saturating_sub(p.shown));
        }
    }
    pub(super) fn recent_key(&mut self, k: Key) {
        let Some(p) = &mut self.shared.recent else { return };
        let n = p.rows.len();
        let (at, shown) = (p.at as u8, p.shown);
        let mut to = |i: usize| p.at = i.min(n.saturating_sub(1));
        match k {
            Key::Esc => return self.recent_op(Op::Close),
            Key::Enter => return self.recent_op(Op::Open(at)),
            Key::Delete => return self.recent_op(Op::Remove(at)),
            Key::Char(' ') => return self.recent_op(Op::Pin(at)),
            Key::Down => to(at as usize + 1),
            Key::Up => to((at as usize).saturating_sub(1)),
            Key::PageDown => to(at as usize + shown),
            Key::PageUp => to((at as usize).saturating_sub(shown)),
            Key::Home => to(0),
            Key::End => to(n),
            _ => return,
        }
        self.reveal_recent();
        self.preview_recent();
    }
    pub(super) fn recent_wheel(&mut self, dy: f64) {
        if let Some(p) = &mut self.shared.recent {
            p.from = (p.from as i64 + self.wheel.rows(("recent", 0), dy, 2)).clamp(0, p.rows.len().saturating_sub(p.shown) as i64) as usize;
        }
    }
    pub(super) fn paint_recent(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(mut p) = self.shared.recent.take() else { return };
        let fit = (((ah - 126.) / ROW) as usize).clamp(1, ROWS);
        if fit != p.shown {
            p.shown = fit;
            p.from = p.from.min(p.at).max((p.at + 1).saturating_sub(fit)).min(p.rows.len().saturating_sub(fit));
        }
        let own = |o| Action::Shared(Cmd::Recent(o));
        o.push(Command::Overlay { x: 0., y: 0., w: aw, h: ah, color: 0, alpha: 0.12 });
        self.areas.push(([0., 0., aw, ah], own(Op::Nothing)));
        let w = 760f32.min(aw - 8.);
        let list = if w > 560. { w - PREVIEW - 44. } else { w - 32. };
        let (x, y) = self.dialog_frame(o, aw, ah, w, 60. + p.shown as f32 * ROW + 58., "Documentos recientes", t);
        let y0 = y + 48.;
        if p.rows.is_empty() {
            self.label(o, "No hay documentos recientes", x + 20., y0 + 20., SIZE, t.muted, false);
        }
        for (i, r) in p.rows.iter().enumerate().skip(p.from).take(p.shown) {
            let yy = y0 + (i - p.from) as f32 * ROW;
            let c = [x + 12., yy, list, ROW];
            let over = inside(c, self.mouse.0, self.mouse.1);
            if i == p.at || over {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if i == p.at { t.active_header } else { t.over } });
            }
            self.areas.push((c, own(Op::Open(i as u8))));
            let name = r.path.file_name().map_or_else(|| r.path.display().to_string(), |n| n.to_string_lossy().into_owned());
            self.raw_clipped(o, &name, x + 46., yy + 13., list - 180., SIZE, if r.gone { t.muted } else { t.text });
            let folder = crate::ui::suite::short(&recent::folder(&r.path), 60);
            let folder = if r.gone { trf!("No está · {}", folder) } else { folder };
            self.raw_clipped(o, &folder, x + 46., yy + 29., list - 76., 12., t.muted);
            let dw = self.raw_width(&r.when, 12., false);
            self.raw_label(o, &r.when, c[0] + c[2] - dw - 34., yy + 13., 12., t.muted, false);
            // The pin: filled when it is on.
            let q = [x + 16., yy + 8., 24., 24.];
            let hot = inside(q, self.mouse.0, self.mouse.1);
            if hot {
                o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
                self.help = Some((if r.pinned { "Quitar de los fijados" } else { "Fijar en la lista (espacio)" }, q[0], q[1] + q[3]));
            }
            if r.pinned || over || i == p.at {
                let color = if r.pinned { t.accent } else { t.muted };
                crate::launcher::pin(o, q[0] + 12., q[1] + 11., color);
            }
            access::named_of(q, if r.pinned { "Quitar de los fijados" } else { "Fijar en la lista" }, &name);
            self.areas.push((q, own(Op::Pin(i as u8))));
            if over || i == p.at {
                let q = [c[0] + c[2] - 28., yy + 9., 22., 22.];
                Self::cross(o, q[0] + 11., q[1] + 11., 4., t.muted);
                if inside(q, self.mouse.0, self.mouse.1) {
                    self.help = Some(("Quitar de la lista (Supr)", q[0], q[1] + q[3]));
                }
                access::named_of(q, "Quitar de la lista", &name);
                self.areas.push((q, own(Op::Remove(i as u8))));
            }
        }
        if list < w - 40. {
            let c = [x + w - PREVIEW - 16., y0, PREVIEW, (PREVIEW * 1.35).min(p.shown as f32 * ROW)];
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.workspace });
            match p.preview.as_ref().map(|x| &x.1) {
                Some(Preview::Image(data, iw, ih)) => {
                    let k = ((c[2] - 16.) / iw).min((c[3] - 16.) / ih);
                    let (iw, ih) = (iw * k, ih * k);
                    let (ix, iy) = (c[0] + (c[2] - iw) / 2., c[1] + (c[3] - ih) / 2.);
                    o.push(Command::Rect { x: ix, y: iy, w: iw, h: ih, color: 0xFFFFFF });
                    o.push(Command::Image { x: ix, y: iy, w: iw, h: ih, data: data.clone(), clip: [0.; 4] });
                    o.extend(render::frame(ix, iy, iw, ih, 1., t.line));
                }
                Some(Preview::None) => {
                    self.label(o, "Sin vista previa", c[0] + c[2] / 2., c[1] + c[3] / 2., SIZE, t.muted, true);
                }
                _ => {}
            }
        }
        let bw = self.width("Cerrar", SIZE, false) + 28.;
        self.dialog_button(o, "Cerrar", x + w - bw - 16., y0 + p.shown as f32 * ROW + 14., false, own(Op::Close), t);
        if p.rows.iter().any(|r| !r.pinned) {
            let s = if p.sure { "¿Quitar todos menos los fijados?" } else { "Vaciar la lista" };
            self.dialog_button(o, s, x + 16., y0 + p.shown as f32 * ROW + 14., p.sure, own(Op::Clear), t);
        }
        self.shared.recent = Some(p);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn reads_the_preview_inside() {
        let d = testdir::TempDir::new("thumb");
        std::fs::create_dir_all(&d).unwrap();
        let mut q = ooxml::Package::new(&[("a.xml", "<a/>")]);
        let png = include_bytes!("../../../tests/fixtures/thumbnail.png");
        q.set("Thumbnails/thumbnail.png", png.to_vec());
        std::fs::write(d.join("a.odt"), q.write().unwrap()).unwrap();
        let (b, w, h) = thumbnail(&d.join("a.odt")).unwrap();
        assert_eq!((b.len(), w, h), (png.len(), 4, 3));
        std::fs::write(d.join("b.docx"), b"PK nothing").unwrap();
        assert!(thumbnail(&d.join("b.docx")).is_none() && thumbnail(&d.join("no.docx")).is_none() && thumbnail(&d).is_none());
    }
    #[test]
    fn pins_first_and_opens() {
        let mut b = Bench::new();
        let abs = |n: &str| testdir::shared_file(n);
        let list = ["a.docx", "b.docx", "c.docx"].map(|n| recent::Recent { path: abs(n), when_text: 1_700_000_000 }).to_vec();
        b.app.open_recent_with(vec![abs("z.docx")], list, |_| true);
        b.paint();
        b.action(Action::Shared(Cmd::Recent(Op::Pin(2))));
        let p = b.app.shared.recent.as_ref().unwrap();
        let names: Vec<_> = p.rows.iter().map(|r| (r.path.file_name().unwrap().to_string_lossy().rsplit('-').next().unwrap().to_string(), r.pinned)).collect();
        assert_eq!(names, [("z.docx".into(), true), ("b.docx".into(), true), ("a.docx".into(), false), ("c.docx".into(), false)]);
        assert_eq!(p.at, 1);
        // Those that are not in their place are told apart.
        let last = b.app.shared.recent.as_ref().unwrap().rows[3].path.clone();
        b.app.recent_gone(vec![last]);
        assert_eq!(b.app.shared.recent.as_ref().unwrap().rows.iter().map(|r| r.gone).collect::<Vec<_>>(), [false, false, false, true]);
        b.paint();
        b.key(Key::Delete, false);
        assert_eq!(b.app.shared.recent.as_ref().unwrap().rows.len(), 3);
        b.key(Key::Down, false);
        // Emptying it asks first, and leaves the pinned ones.
        b.paint();
        b.action(Action::Shared(Cmd::Recent(Op::Clear)));
        assert_eq!(b.app.shared.recent.as_ref().unwrap().rows.len(), 3);
        b.action(Action::Shared(Cmd::Recent(Op::Pin(0))));
        b.action(Action::Shared(Cmd::Recent(Op::Clear)));
        assert_eq!(b.app.shared.recent.as_ref().unwrap().rows.len(), 3, "something else was done meanwhile");
        b.app.recent_op(Op::Pin(b.app.shared.recent.as_ref().unwrap().rows.iter().position(|r| !r.pinned).unwrap() as u8));
        let left = b.app.shared.recent.as_ref().unwrap().rows.iter().filter(|r| r.pinned).count();
        assert!(left < 3);
        b.action(Action::Shared(Cmd::Recent(Op::Clear)));
        b.action(Action::Shared(Cmd::Recent(Op::Clear)));
        let p = b.app.shared.recent.as_ref().unwrap();
        assert!(p.rows.len() == left && p.rows.iter().all(|r| r.pinned));
        b.app.recent_op(Op::Open(0));
        assert!(b.app.shared.recent.is_none() && b.app.tabs.len() == 1);
    }
}
