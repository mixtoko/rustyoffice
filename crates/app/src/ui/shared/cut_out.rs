//! «Quitar el fondo…»: the object of a photo, told apart from what is behind it. What goes is seen
//! tinted, and is corrected with two brushes. It is all worked out in a thread of its own, which lives
//! as long as the dialog.
use super::image_map::{Board, BOARD};
use super::points::{Points, ONLY_PIXELS};
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog, ACCEPT};
use render::cut_out::{Fault, Photo};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};

const KEEP: u8 = 2;
const REMOVE: u8 = 3;
const WIDTH: u8 = 4;
const BACK: u8 = 5;
const RESTART: u8 = 6;
const RESULT: u8 = 7;
/// Of the brushes, in pixels of the dialog, and what they paint with.
const WIDTHS: [(&str, f32); 3] = [("Fino", 4.), ("Medio", 10.), ("Grueso", 24.)];
const GREEN: u32 = 0x1E9E46;
const RED: u32 = 0xD03A1C;

/// What the thread is asked for.
enum Ask {
    /// A line, its radius as a part of the longest side, and whether what it goes over is kept.
    Line(Vec<[f32; 2]>, f32, bool),
    Back,
    Restart,
    /// Whether what goes is seen tinted.
    Tinted(bool),
    Done,
}
/// What it answers.
pub enum Reply {
    /// The picture of the dialog, how many lines can be undone, whether something stays and something
    /// goes, and the size there was and there will be if they are not the same.
    Seen { png: Vec<u8>, lines: usize, sides: (bool, bool), smaller: Option<[(u32, u32); 2]>, answers: usize },
    Failed(&'static str),
    Done(Option<Vec<u8>>),
}
struct CutOut {
    points: Points,
    board: Rc<RefCell<Board>>,
    keep: bool,
    width: usize,
    tinted: bool,
    number: u64,
    ask: Sender<Ask>,
    stop: Arc<AtomicBool>,
    /// What was asked for and has not been answered yet.
    waits: usize,
    /// The first proposal is there.
    ready: bool,
    finishing: bool,
    lines: usize,
    sides: (bool, bool),
    smaller: Option<[(u32, u32); 2]>,
    failed: Option<&'static str>,
}
impl Drop for CutOut {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl App {
    pub(in crate::ui) fn cut_out_choice() -> bar::Choice {
        op("Quitar el fondo…", "", Action::Shared(Cmd::CutOut))
    }
    pub(super) fn open_cut_out(&mut self) {
        let Some(points) = self.picture_file() else { return };
        let Some(tab) = self.tabs.get(self.current).map(|p| p.id) else { return };
        // The larger, the better it is marked: what the window leaves.
        let (w, h) = (self.content[0] + self.content[2], self.content[1] + self.content[3]);
        let room = ((w - 50.).clamp(260., 760.), (h - 260.).clamp(150., 480.));
        let blank = render::image_write::fast_png(&[255; 4], 1, 1).unwrap_or_default();
        let mut board = Board::to_see(blank, points.size, room);
        board.set_brush(GREEN, WIDTHS[1].1);
        let board = Rc::new(RefCell::new(board));
        self.shared.board = Some(board.clone());
        self.shared.cut_out_number += 1;
        let (number, stop, (ask, asked)) = (self.shared.cut_out_number, Arc::new(AtomicBool::new(false)), channel::<Ask>());
        let (data, clip, size, stopped, send) = (points.data.clone(), points.clip, points.on_paper(), stop.clone(), self.sender.clone());
        std::thread::spawn(move || {
            let reply = |r| send(Event::Shared(Message::CutOut(tab, number, r)));
            // A damaged picture must not bring the application down.
            let work = catch_unwind(AssertUnwindSafe(|| {
                let mut photo = match Photo::open(&data, clip, size, &stopped) {
                    Ok(p) => p,
                    Err(Fault::Stopped) => return,
                    Err(Fault::TooLarge) => return reply(Reply::Failed("La imagen es demasiado grande para quitarle el fondo")),
                    Err(Fault::NotPixels) => return reply(Reply::Failed(ONLY_PIXELS)),
                };
                drop(data);
                let (mut tinted, mut answers) = (true, 1);
                loop {
                    let smaller = (photo.size() != photo.was).then_some([photo.was, photo.size()]);
                    let Some(png) = photo.seen(tinted) else { return };
                    reply(Reply::Seen { png, lines: photo.cut().marked(), sides: photo.cut().sides(), smaller, answers });
                    answers = 0;
                    // Those that came in the meantime, all at once.
                    let mut next = asked.recv().ok();
                    while let Some(a) = next {
                        if stopped.load(Ordering::Relaxed) {
                            return;
                        }
                        answers += 1;
                        match a {
                            Ask::Line(v, r, keep) => photo.cut().mark(&v, r, keep),
                            Ask::Back => {
                                photo.cut().back();
                            }
                            Ask::Restart => photo.cut().restart(),
                            Ask::Tinted(t) => tinted = t,
                            Ask::Done => reply(Reply::Done(photo.done())),
                        }
                        next = asked.try_recv().ok();
                    }
                    if answers == 0 || stopped.load(Ordering::Relaxed) {
                        return;
                    }
                }
            }));
            if work.is_err() {
                reply(Reply::Failed("No se ha podido leer la imagen"));
            }
        });
        let c = CutOut { points, board, keep: true, width: 1, tinted: true, number, ask, stop, waits: 1, ready: false, finishing: false, lines: 0, sides: (true, true), smaller: None, failed: None };
        // Enter is for what is seen, and not for the first of the brushes.
        self.open_dialog(Box::new(c), vec![], ACCEPT);
    }
}

impl CutOut {
    fn ask(&mut self, a: Ask) {
        if self.ask.send(a).is_ok() {
            self.waits += 1;
        }
    }
    fn take_brush(&mut self) {
        self.board.borrow_mut().set_brush(if self.keep { GREEN } else { RED }, WIDTHS[self.width].1);
    }
    /// What is going on, or what can be done.
    fn said(&self) -> &'static str {
        match () {
            _ if self.finishing => "Quitando el fondo…",
            _ if self.failed.is_some() => "",
            _ if !self.ready => "Buscando lo que hay delante…",
            _ if !self.sides.0 => "No queda nada: pinta encima de lo que se conserva.",
            _ if !self.sides.1 => "No se quita nada: pinta encima de lo que sobra.",
            _ if self.tinted => "Lo que se va a quitar está teñido. Si algo no está bien, elige un pincel y píntalo por encima.",
            _ => "Así queda. Si algo no está bien, elige un pincel y píntalo por encima.",
        }
    }
}
impl Content for CutOut {
    fn title(&self) -> String {
        "Quitar el fondo".into()
    }
    fn width(&self) -> f32 {
        (self.board.borrow().size.0 + 32.).max(560.)
    }
    fn button(&self) -> Option<&'static str> {
        Some("Quitar el fondo")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let button = |id, on: bool, s: &str| Control::Button { id, text: if on { format!("✓ {}", crate::lang::tr(s)) } else { s.into() } };
        let if_any = |id, s: &str| if self.lines > 0 { Control::Button { id, text: s.into() } } else { Control::Idle(s.into()) };
        let mut v = vec![
            vec![Control::Board(self.board.clone())],
            vec![Control::Muted(self.failed.unwrap_or(self.said()).into())],
            vec![
                button(KEEP, self.keep, "Conservar"),
                button(REMOVE, !self.keep, "Quitar"),
                Control::Label("Pincel".into()),
                Control::Dropdown { id: WIDTH, width: 100., options: WIDTHS.iter().map(|w| crate::lang::tr(w.0).to_string()).collect(), selected: self.width },
            ],
            vec![if_any(BACK, "Deshacer el trazo"), if_any(RESTART, "Empezar de nuevo"), Control::Checkbox { id: RESULT, text: "Ver cómo queda".into(), on: !self.tinted }],
        ];
        if let Some([(a, b), (c, d)]) = self.smaller {
            v.push(vec![Control::Muted(trf!("Se guardará con {0} × {1} puntos, los que se ven a su tamaño. Ahora tiene {2} × {3}.", c, d, a, b))]);
        }
        v.push(vec![Control::Muted(if self.points.clip.iter().any(|c| *c > 0.) { "Lo que se quita, también lo que está recortado, no se guarda: solo vuelve con Deshacer." } else { "Lo que se quita no se guarda: solo vuelve con Deshacer." }.into())]);
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if self.finishing {
            self.board.borrow_mut().lines.clear();
            return;
        }
        match a {
            Act::Button(KEEP) => self.keep = true,
            Act::Button(REMOVE) => self.keep = false,
            Act::Choose(WIDTH, k) => self.width = (k as usize).min(WIDTHS.len() - 1),
            Act::Button(BACK) => self.ask(Ask::Back),
            Act::Button(RESTART) => self.ask(Ask::Restart),
            Act::Toggle(RESULT) => {
                self.tinted = !self.tinted;
                self.ask(Ask::Tinted(self.tinted));
            }
            Act::Button(BOARD) => {
                let new = {
                    let mut b = self.board.borrow_mut();
                    if !self.ready {
                        b.lines.clear();
                    }
                    // Those that are there already were asked for before.
                    let long = b.size.0.max(b.size.1).max(1.);
                    let line = b.fresh();
                    line.map(|(v, _, thick)| (v, thick / 2. / long))
                };
                if let Some((v, r)) = new {
                    self.ask(Ask::Line(v, r, self.keep));
                }
                return;
            }
            _ => return,
        }
        self.take_brush();
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(m) = x.downcast::<(u64, Reply)>() else { return };
        if m.0 != self.number {
            return;
        }
        match m.1 {
            Reply::Seen { png, lines, sides, smaller, answers } => {
                self.waits = self.waits.saturating_sub(answers);
                (self.ready, self.lines, self.sides, self.smaller) = (true, lines, sides, smaller);
                let mut b = self.board.borrow_mut();
                b.data = Arc::new(png);
                if self.waits == 0 {
                    b.lines.clear();
                }
            }
            Reply::Failed(e) => (self.failed, self.finishing) = (Some(e), false),
            Reply::Done(None) => {
                self.finishing = false;
                d.note = Some(self.said().into());
            }
            Reply::Done(Some(b)) => {
                app.put_points(&self.points, b, "png");
                app.shared.board = None;
                d.close = true;
            }
        }
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        app.shared.board = None;
    }
    /// It is made in its thread, and the dialog closes when it is there.
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        if let Some(e) = self.failed {
            return Err(e.into());
        }
        if !self.ready {
            return Err("Aún se está calculando".into());
        }
        if !self.finishing {
            self.finishing = true;
            self.ask(Ask::Done);
        }
        Err(String::new())
    }
}

#[cfg(test)]
#[path = "cut_out_tests.rs"]
mod tests;
