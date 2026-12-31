//! The box of a signature that is seen on a page of the PDF: where it goes, drawn with the mouse
//! over the page, and what it has (who signs, when, why and a picture).
use super::dialog::{Act, Control, Dialog};
use super::impress::Map;
use super::paper::{self, Job, Target};
use super::shared::image_map::{Board, BOARD};
use super::signing::Message;
use super::{App, Event, View};
use ::signatures::pades::{Drawing, Empty, Picture};
use layout::Page;
use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

const VISIBLE: u8 = 20;
pub(super) const PAGE: u8 = 21;
const PREVIOUS: u8 = 22;
const NEXT: u8 = 23;
/// The name, the date and the comment.
const WORDS: u8 = 24;
const CHOOSE: u8 = 27;
const REMOVE: u8 = 28;
/// The field of the form to sign, a new box or none.
const WHERE: u8 = 29;
/// Letters of the name of a field.
const MAX_FIELD: usize = 60;
/// Room for the page, and the pixels of its longest side.
const ROOM: (f32, f32) = (468., 300.);
const PIXELS: f32 = 900.;
/// The file of a picture, its pixels, and the longest side it is put with.
const MAX_FILE: u64 = 32 << 20;
const MAX_PIXELS: u64 = 100_000_000;
const MAX_SIDE: u32 = 1200;
/// Letters: in points, and how many of a comment.
const SIZES: (f64, f64) = (3., 12.);
const MAX_TEXT: usize = 300;

/// What is chosen in the dialog. It outlives it: the password may have to be asked for again.
pub(super) struct Placed {
    pub tab: u64,
    pub comment: String,
    on: bool,
    page: usize,
    count: usize,
    /// Of the page as it is seen, from 0 to 1.
    place: [f32; 4],
    board: Option<Rc<RefCell<Board>>>,
    /// The last page asked for: the others come late.
    asked: u64,
    words: [bool; 3],
    picture: Option<(String, Arc<Picture>)>,
    /// A file is being chosen for it.
    choosing: bool,
    /// The fields of the PDF that wait to be signed, and which of them is.
    fields: Vec<Empty>,
    field: Option<usize>,
}
/// The box, for the thread that signs.
pub struct Stamp {
    pub page: usize,
    pub place: [f64; 4],
    words: [bool; 3],
    picture: Option<Arc<Picture>>,
}
/// A page of the PDF, to see where the box goes.
pub struct Seen {
    asked: u64,
    count: usize,
    png: Vec<u8>,
    size: (f32, f32),
}

impl Placed {
    pub fn new(tab: u64) -> Placed {
        Placed { tab, comment: String::new(), on: false, page: 0, count: 1, place: [0.55, 0.84, 0.4, 0.1], board: None, asked: 0, words: [true; 3], picture: None, choosing: false, fields: vec![], field: None }
    }
    /// The same for a PDF with fields to be signed: the first that can be is what is offered.
    pub fn with_fields(self, fields: Vec<Empty>) -> Placed {
        let mut p = Placed { fields, ..self };
        if !p.fields.is_empty() {
            p.choose(p.fields.iter().position(|f| f.problem.is_none()).unwrap_or(0));
        }
        p
    }
    /// One of the fields, a new box or, after it, none.
    fn choose(&mut self, k: usize) {
        self.field = (k < self.fields.len()).then_some(k);
        self.on = match self.chosen() {
            Some(f) => f.place.is_some(),
            None => k == self.fields.len(),
        };
        self.page = self.chosen().and_then(|f| f.page).unwrap_or(self.page);
    }
    fn chosen(&self) -> Option<&Empty> {
        self.fields.get(self.field?)
    }
    /// The number of the field to sign.
    pub fn object(&self) -> Option<u32> {
        self.chosen().map(|f| f.object)
    }
    /// What the form asks for and is not there yet, before the key is opened.
    pub fn missing(&self, comment: &str) -> Option<String> {
        let f = self.chosen()?;
        if let Some(p) = f.problem {
            return Some(said(p));
        }
        (!f.allows(comment)).then(|| match f.choice() {
            Some(v) => trf!("El comentario tiene que ser uno de estos: {}", listed(v)),
            None => crate::lang::tr("Ese campo no admite comentario").to_string(),
        })
    }
    /// The places of the fields on the page that is seen, left, top, width and height.
    fn marks(&self) -> Vec<([f32; 4], bool)> {
        self.fields.iter().enumerate().filter(|(_, f)| f.page == Some(self.page)).filter_map(|(i, f)| Some((f.place?.map(|v| v as f32), self.field == Some(i)))).map(|([l, t, r, b], on)| ([l, t, r - l, b - t], on)).collect()
    }
    fn where_rows(&self) -> Vec<Vec<Control>> {
        let mut options: Vec<String> = self.fields.iter().map(|f| {
            let name = if f.name.trim().is_empty() { crate::lang::tr("sin nombre").to_string() } else { cut(&f.name, MAX_FIELD) };
            match f.page {
                Some(n) => trf!("Campo «{}» (página {})", name, n + 1),
                None => trf!("Campo «{}»", name),
            }
        }).collect();
        options.extend(["Un recuadro nuevo", "Sin recuadro"].map(|s| crate::lang::tr(s).to_string()));
        let selected = self.field.unwrap_or(self.fields.len() + !self.on as usize);
        let mut v = vec![vec![Control::Label("Firmar en".into()), Control::Dropdown { id: WHERE, width: 340., options, selected }]];
        if let Some(f) = self.chosen() {
            match (f.problem, f.choice()) {
                (Some(p), _) => v.push(vec![Control::Muted(said(p))]),
                (None, None) => v.push(vec![Control::Muted("Ese campo no admite comentario".into())]),
                (None, Some([])) => {}
                (None, Some(r)) => v.push(vec![Control::Muted(trf!("El comentario tiene que ser uno de estos: {}", listed(r)))]),
            }
            if f.place.is_none() {
                v.push(vec![Control::Muted("Ese campo no tiene un recuadro que se vea: la firma no se verá en la página.".into())]);
            }
        }
        v
    }
    /// The page, from 1.
    pub fn number(&self) -> String {
        (self.page + 1).to_string()
    }
    pub fn rows(&self) -> Vec<Vec<Control>> {
        let mut v = if self.fields.is_empty() { vec![vec![Control::Checkbox { id: VISIBLE, text: "Mostrar la firma en una página".into(), on: self.on }]] } else { self.where_rows() };
        if !self.on {
            return v;
        }
        let mut row = vec![Control::Label("Página".into()), Control::TextField { id: PAGE, width: 50. }, Control::Label(trf!("de {}", self.count))];
        if self.count > 1 {
            for (id, text, more) in [(PREVIOUS, "Anterior", self.page > 0), (NEXT, "Siguiente", self.page + 1 < self.count)] {
                row.push(if more { Control::Button { id, text: text.into() } } else { Control::Idle(text.into()) });
            }
        }
        if self.field.is_none() {
            v.push(row);
        }
        match &self.board {
            Some(b) => {
                v.push(vec![Control::Board(b.clone())]);
                if self.field.is_none() {
                    v.push(vec![Control::Muted("Arrastra sobre la página para dibujar el recuadro, o muévelo.".into())]);
                } else if self.marks().len() > 1 {
                    v.push(vec![Control::Muted("Pulsa sobre otro campo de la página para firmar en él.".into())]);
                }
            }
            None => v.push(vec![Control::Muted("Preparando la página…".into())]),
        }
        let names = ["Nombre", "Fecha", "Comentario"];
        v.push(names.iter().zip(self.words).zip(WORDS..).map(|((t, on), id)| Control::Checkbox { id, text: t.to_string(), on }).collect());
        v.push(match &self.picture {
            Some((name, _)) => vec![Control::Button { id: REMOVE, text: "Quitar la imagen".into() }, Control::Muted(name.clone())],
            None => vec![Control::Button { id: CHOOSE, text: "Añadir una imagen…".into() }],
        });
        v
    }
    /// What to sign with, if a box is wanted.
    pub fn stamp(&self) -> Result<Option<Stamp>, String> {
        if !self.on {
            return Ok(None);
        }
        if self.board.is_none() {
            return Err("Espera a que se vea la página".into());
        }
        if self.picture.is_none() && !self.words[0] && !self.words[1] && !(self.words[2] && !self.comment.trim().is_empty()) {
            return Err("El recuadro de la firma no tiene nada: elige qué se ve en él".into());
        }
        let [x, y, w, h] = self.place.map(f64::from);
        let place = [x.clamp(0., 1.), y.clamp(0., 1.), (x + w).clamp(0., 1.), (y + h).clamp(0., 1.)];
        Ok(Some(Stamp { page: self.page, place, words: self.words, picture: self.picture.as_ref().map(|p| p.1.clone()) }))
    }
}

impl App {
    fn signing_placed(&self, id: u64) -> Option<Rc<RefCell<Placed>>> {
        self.signing.placed.clone().filter(|p| p.borrow().tab == id)
    }
    /// Whether the picture just chosen is for the box of a signature.
    pub(super) fn signing_picture(&mut self, id: u64, path: &Path) -> bool {
        let Some(p) = self.signing_placed(id).filter(|p| p.borrow().choosing) else { return false };
        p.borrow_mut().choosing = false;
        match picture(path) {
            Ok(im) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().chars().take(60).collect();
                p.borrow_mut().picture = Some((name, Arc::new(im)));
            }
            Err(e) => {
                if let Some(d) = self.dialog.as_mut() {
                    d.note = Some(e);
                }
            }
        }
        true
    }
    /// Asks for the picture of the page the box is on, which another thread makes.
    fn see_page(&mut self, p: &Rc<RefCell<Placed>>) {
        let (id, page, asked) = {
            let mut p = p.borrow_mut();
            p.asked += 1;
            p.board = None;
            (p.tab, p.page, p.asked)
        };
        self.shared.board = None;
        let (em, failed) = (self.sender.clone(), self.sender.clone());
        let failed = move || failed(Event::Signatures(id, Message::Page(None)));
        let show = move |count: usize, page: Option<&Page>| {
            let s = page.and_then(painted).map(|(png, size)| Seen { asked, count, png, size });
            em(Event::Signatures(id, Message::Page(s)));
        };
        if let Some((_, job)) = self.signing.job.as_ref().filter(|j| j.0 == id) {
            // The pages that will come out, with everything chosen for them.
            let job = job.to_look(page, Box::new(show));
            away(move || paper::compose(job, "", &AtomicBool::new(false)).is_ok(), failed);
            return;
        }
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        if let View::Slides(v) = &mut self.tabs[i].view {
            let (n, made) = (v.num(), v.pages_of(&[page], false, &mut self.fonts));
            away(move || {
                show(n, made.first());
                true
            }, failed);
        }
    }
    /// The page is there.
    pub(super) fn signing_page(&mut self, id: u64, s: Option<Seen>) {
        let Some(p) = self.signing_placed(id) else { return };
        let Some(s) = s else {
            if let Some(d) = self.dialog.as_mut() {
                d.note = Some("Esa página no se puede mostrar".into());
            }
            return;
        };
        let mut p = p.borrow_mut();
        if s.asked != p.asked || !p.on {
            return;
        }
        p.count = s.count.max(1);
        // The box of a field is where the form has it.
        let mut board = if p.field.is_some() { Board::to_see(s.png, s.size, ROOM) } else { Board::to_place(s.png, s.size, ROOM, p.place) };
        board.marks = p.marks();
        let board = Rc::new(RefCell::new(board));
        p.board = Some(board.clone());
        self.shared.board = Some(board);
    }
    /// A control of the box was used. `true`: a picture is to be chosen.
    pub(super) fn signing_touch(&mut self, p: &Rc<RefCell<Placed>>, d: &mut Dialog, a: Act) -> bool {
        let (page, count) = (p.borrow().page, p.borrow().count);
        match a {
            Act::Toggle(VISIBLE) => {
                let on = !p.borrow().on;
                p.borrow_mut().on = on;
                d.set(PAGE, &(page + 1).to_string());
                if on {
                    self.see_page(p);
                } else {
                    self.shared.board = None;
                    p.borrow_mut().board = None;
                }
            }
            Act::Toggle(k) if (WORDS..WORDS + 3).contains(&k) => p.borrow_mut().words[(k - WORDS) as usize] ^= true,
            Act::Button(k @ (PREVIOUS | NEXT)) => {
                let to = if k == NEXT { page + 1 } else { page.saturating_sub(1) }.min(count - 1);
                d.set(PAGE, &(to + 1).to_string());
                self.signing_typed(p, d);
            }
            Act::Choose(WHERE, k) => self.signing_field(p, d, k as usize),
            Act::Button(BOARD) if p.borrow().field.is_some() => {
                let at = p.borrow().board.as_ref().and_then(|b| b.borrow().picked);
                let other = at.and_then(|[x, y]| {
                    let p = p.borrow();
                    p.fields.iter().position(|f| f.page == Some(p.page) && f.place.is_some_and(|[l, t, r, b]| (l..=r).contains(&x.into()) && (t..=b).contains(&y.into())))
                });
                if let Some(k) = other {
                    self.signing_field(p, d, k);
                }
            }
            Act::Button(BOARD) => {
                let place = p.borrow().board.as_ref().and_then(|b| b.borrow().placed());
                if let Some(c) = place {
                    p.borrow_mut().place = c;
                }
            }
            Act::Button(REMOVE) => p.borrow_mut().picture = None,
            Act::Button(CHOOSE) => {
                p.borrow_mut().choosing = true;
                return true;
            }
            _ => {}
        }
        false
    }
    /// Another field was chosen, or a new box.
    fn signing_field(&mut self, p: &Rc<RefCell<Placed>>, d: &mut Dialog, k: usize) {
        let (page, was) = (p.borrow().page, p.borrow().field);
        p.borrow_mut().choose(k);
        d.set(PAGE, &p.borrow().number());
        let (now, on) = (p.borrow().field, p.borrow().on);
        let board = p.borrow().board.clone().filter(|_| p.borrow().page == page && was.is_some() && now.is_some());
        match board {
            // The page is the same: only which one matters changes.
            Some(b) if on => b.borrow_mut().marks = p.borrow().marks(),
            _ if on => self.see_page(p),
            _ => {
                self.shared.board = None;
                p.borrow_mut().board = None;
            }
        }
    }
    /// Another page was typed.
    pub(super) fn signing_typed(&mut self, p: &Rc<RefCell<Placed>>, d: &Dialog) {
        let to = d.text(PAGE).trim().parse::<usize>().ok().filter(|n| (1..=p.borrow().count).contains(n)).map(|n| n - 1);
        if let Some(to) = to.filter(|n| *n != p.borrow().page) {
            p.borrow_mut().page = to;
            self.see_page(p);
        }
    }
    /// The dialog closes.
    pub(super) fn signing_closed(&mut self, p: &Rc<RefCell<Placed>>) {
        self.shared.board = None;
        let mut p = p.borrow_mut();
        (p.board, p.choosing) = (None, false);
    }
    /// The dialog opens again as it was.
    pub(super) fn signing_again(&mut self, p: &Rc<RefCell<Placed>>) {
        if p.borrow().on {
            self.see_page(p);
        }
    }
}

/// The number in the field, when it is a page there is.
pub(super) fn wrong_page(p: &Placed, d: &Dialog) -> bool {
    p.on && p.field.is_none() && d.text(PAGE).trim().parse::<usize>().ok() != Some(p.page + 1)
}

fn cut(s: &str, most: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    match s.char_indices().nth(most) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s,
    }
}
/// A message of the engine as a sentence of its own.
fn said(p: &str) -> String {
    let s = crate::lang::message(p);
    let mut c = s.chars();
    c.next().map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
}
fn listed(v: &[String]) -> String {
    v.iter().take(8).map(|s| format!("«{}»", cut(s.trim(), MAX_FIELD))).collect::<Vec<_>>().join(", ")
}

/// Another thread does it; if it cannot, it is said.
fn away(f: impl FnOnce() -> bool + Send + 'static, failed: impl FnOnce() + Send + 'static) {
    let f = move || {
        if !std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(false) {
            failed();
        }
    };
    let _ = std::thread::Builder::new().stack_size(16 << 20).spawn(f);
}

impl Job {
    /// The same one, only to look at a page of the PDF it makes.
    fn to_look(&self, page: usize, f: Box<dyn Fn(usize, Option<&Page>) + Send>) -> Job {
        Job {
            origin: self.origin.clone(),
            choice: self.choice.clone(),
            odd: self.odd,
            content: self.content,
            notes: self.notes.clone(),
            notes_page: self.notes_page.clone(),
            redacted: self.redacted.clone(),
            topics: self.topics.clone(),
            marks: paper::Marks::Nothing,
            comments: self.comments,
            bookmarks: false,
            op: self.op.clone(),
            sheets: self.sheets.clone(),
            target: Target::Look(page, f),
            protected: self.protected,
            show_it: false,
            speech: false,
            sign: None,
        }
    }
}

fn painted(p: &Page) -> Option<(Vec<u8>, (f32, f32))> {
    let k = PIXELS / p.width.max(p.height).max(1.);
    let (w, h) = (((p.width * k) as usize).max(1), ((p.height * k) as usize).max(1));
    let m = Map::from_page(p, w, h, 0xFFFFFF, &mut render::Painter::default());
    let png = render::image_write::png(&render::canvas::rgb8(&m.px), w as u32, h as u32, image::ExtendedColorType::Rgb8);
    png.map(|b| (b, (p.width, p.height)))
}

/// A picture for the box, no larger than it needs.
fn picture(path: &Path) -> Result<Picture, String> {
    let m = std::fs::metadata(path).map_err(ooxml::why_not_read)?;
    if !m.is_file() || m.len() > MAX_FILE {
        return Err("La imagen es demasiado grande".into());
    }
    let b = std::fs::read(path).map_err(ooxml::why_not_read)?;
    let unknown = "RustyOffice no sabe leer esa imagen: usa una PNG o JPEG";
    let (w, h) = render::image_read::dimensions(&b).ok_or(unknown)?;
    if w as u64 * h as u64 > MAX_PIXELS {
        return Err("La imagen es demasiado grande".into());
    }
    let mut im = render::image_read::decode(&b).ok_or(unknown)?;
    let k = MAX_SIDE as f64 / im.width().max(im.height()).max(1) as f64;
    if k < 1. {
        let side = |n: u32| ((n as f64 * k) as u32).max(1);
        im = render::image_write::resized(im.clone(), side(im.width()), side(im.height()));
    }
    let im = im.into_rgba8();
    let (width, height) = im.dimensions();
    if width == 0 || height == 0 {
        return Err(unknown.into());
    }
    let alpha: Vec<u8> = im.pixels().map(|p| p.0[3]).collect();
    let rgb = im.pixels().flat_map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
    Ok(Picture { width, height, rgb, alpha: alpha.iter().any(|a| *a < 255).then_some(alpha) })
}

impl Stamp {
    /// What is written: the name first, larger.
    fn lines(&self, signer: &str, time: &str, comment: &str) -> Vec<(String, bool)> {
        let cut = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect::<String>();
        let (signer, comment) = (cut(signer), cut(comment));
        let mut v = vec![];
        if self.words[0] && !signer.is_empty() {
            v.push((trf!("Firmado por {}", signer), true));
        }
        if self.words[1] {
            v.push((trf!("Fecha: {}", time), false));
        }
        if self.words[2] && !comment.is_empty() {
            v.push((trf!("Motivo: {}", comment), false));
        }
        v
    }
    /// The box in a rectangle of `w` by `h` points: the picture on the left and the text next to it,
    /// as paths, so that it needs no font.
    pub fn draw(&self, (w, h): (f64, f64), signer: &str, time: &str, comment: &str) -> Option<Drawing> {
        let lines = self.lines(signer, time, comment);
        let edge = (w.min(h) * 0.06).clamp(1., 5.);
        let mut o = format!("q 0.45 G 0.5 w 0.25 0.25 {:.3} {:.3} re S Q\n", w - 0.5, h - 0.5);
        let (mut x, mut room) = (edge, w - 2. * edge);
        let tall = h - 2. * edge;
        if let Some(p) = &self.picture {
            let most = if lines.is_empty() { room } else { room * 0.4 };
            let k = (most / p.width as f64).min(tall / p.height as f64);
            let (pw, ph) = (p.width as f64 * k, p.height as f64 * k);
            let left = if lines.is_empty() { x + (room - pw) / 2. } else { x };
            let _ = writeln!(o, "q {pw:.3} 0 0 {ph:.3} {left:.3} {:.3} cm /Im0 Do Q", (h - ph) / 2.);
            x += pw + edge;
            room -= pw + edge;
        }
        if !lines.is_empty() {
            let mut f = render::Fonts::default();
            let (size, v) = fitted(&mut f, &lines, room, tall)?;
            let mut y = h / 2. + v.len() as f64 * size * 0.6;
            o.push_str("0 g\n");
            for (text, bold) in v {
                y -= size * 1.2;
                let (_, paths) = outline(&mut f, &text, bold)?;
                let _ = writeln!(o, "q {size:.3} 0 0 {size:.3} {x:.3} {:.3} cm", y + size * 0.28);
                for (points, _) in paths {
                    for (i, (x, y)) in points.iter().enumerate() {
                        let _ = write!(o, "{x:.3} {y:.3} {} ", if i == 0 { "m" } else { "l" });
                    }
                    o.push_str("h\n");
                }
                o.push_str("f Q\n");
            }
        }
        Some(Drawing { content: o, picture: self.picture.as_deref().cloned() })
    }
}

type Paths = Vec<(Vec<(f32, f32)>, bool)>;
/// A line as paths; what is in no font shows as a question mark.
fn outline(f: &mut render::Fonts, s: &str, bold: bool) -> Option<(f32, Paths)> {
    const FAMILY: &str = "Liberation Sans";
    render::fontwork::text_outline(f, FAMILY, bold, false, s).or_else(|| {
        let s: String = s.chars().map(|c| if render::fontwork::text_outline(f, FAMILY, bold, false, &c.to_string()).is_some() { c } else { '?' }).collect();
        render::fontwork::text_outline(f, FAMILY, bold, false, &s)
    })
}

/// The largest letters the lines fit with, and how they are cut then.
fn fitted(f: &mut render::Fonts, lines: &[(String, bool)], w: f64, h: f64) -> Option<(f64, Vec<(String, bool)>)> {
    // Of each line, its words and how wide they are at size 1.
    let mut words = vec![];
    for (s, bold) in lines {
        let mut v = vec![];
        for p in s.split(' ') {
            v.push((p.to_string(), outline(f, p, *bold)?.0 as f64));
        }
        words.push((v, *bold));
    }
    let space = outline(f, "a a", false)?.0 as f64 - 2. * outline(f, "a", false)?.0 as f64;
    let cut = |size: f64| {
        let most = w / size;
        let (mut out, mut fits): (Vec<(String, bool)>, bool) = (vec![], true);
        for (v, bold) in &words {
            let (mut line, mut wide) = (String::new(), 0.);
            for (p, n) in v {
                fits &= *n <= most;
                if !line.is_empty() && wide + space + n > most {
                    out.push((std::mem::take(&mut line), *bold));
                    wide = 0.;
                }
                if !line.is_empty() {
                    line.push(' ');
                    wide += space;
                }
                line += p;
                wide += n;
            }
            out.push((line, *bold));
        }
        let fits = fits && out.len() as f64 * size * 1.2 <= h;
        (out, fits)
    };
    let mut size = SIZES.1;
    while size > SIZES.0 {
        let (v, fits) = cut(size);
        if fits {
            return Some((size, v));
        }
        size -= 0.25;
    }
    // Too small a box: what is out of it is not seen.
    Some((SIZES.0, cut(SIZES.0).0))
}

#[cfg(test)]
#[path = "signing_box_tests.rs"]
mod tests;
