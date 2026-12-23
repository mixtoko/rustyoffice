//! Insert > Envelope, and File > New labels and business cards: what is asked and a drawing of
//! the paper. The documents are built by `document::mailings`.
use super::super::measures;
use super::*;
use document::mailings::{lines, Envelope, Fill, Line, Sheet, A4, CARDS, ENVELOPES, LABELS, LETTER};

const LABEL_COLUMN: f32 = 130.;
const FIELD_COLUMN: f32 = 300.;
/// Lines seen of an address or a label.
const LINES: usize = 5;

/// Millimetres as they are typed.
/// Millimetres in the unit in use.
fn mm(v: f64) -> String {
    measures::show(v as f32 * measures::CM / 10.)
}
/// The lengths that were put in the fields, exact and in millimetres: the ones shown are rounded.
type Exact = Vec<(u8, f64)>;
/// Puts lengths in fields.
fn put(d: &mut Dialog, exact: &mut Exact, v: &[(u8, f64)]) {
    for (id, x) in v {
        d.set(*id, &mm(*x));
        exact.retain(|e| e.0 != *id);
        exact.push((*id, *x));
    }
}
fn tr(s: &str) -> String {
    crate::lang::tr(s).to_string()
}
/// Only a real window writes the settings, not captures or tests.
fn remember(f: impl FnOnce(&mut crate::settings::Settings)) {
    if crate::IN_DESKTOP_SESSION.load(Relaxed) {
        let _ = crate::settings::change(f);
    }
}

/// A sheet of paper to scale: boxes and lines of text, in millimetres.
pub(in super::super) struct Sketch {
    pub width: f32,
    pub height: f32,
    paper: (f64, f64),
    boxes: Vec<[f64; 4]>,
    lines: Vec<[f64; 3]>,
}
impl Sketch {
    pub(super) fn paint(&self, o: &mut Vec<Command>, x: f32, y: f32, t: &Theme) {
        let k = (self.width as f64 / self.paper.0).min(self.height as f64 / self.paper.1);
        if !k.is_finite() || k <= 0. {
            return;
        }
        let (w, h) = ((self.paper.0 * k) as f32, (self.paper.1 * k) as f32);
        let x = x + (self.width - w) / 2.;
        o.push(Command::Overlay { x: x + 2., y: y + 2., w, h, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w, h, color: 0xFFFFFF });
        o.push(Command::Clip { x, y, w, h });
        for b in &self.boxes {
            let [bx, by, bw, bh] = b.map(|v| (v * k) as f32);
            o.extend(render::frame(x + bx, y + by, bw, bh, 1., 0xB0B0B0));
        }
        for [lx, ly, lw] in &self.lines {
            o.push(Command::Rect { x: x + (lx * k) as f32, y: y + (ly * k) as f32, w: ((lw * k) as f32).max(1.), h: 1., color: 0x606060 });
        }
        o.push(Command::EndClip);
        o.extend(render::frame(x, y, w, h, 1., t.line));
    }
}
/// The label of a field with several lines, as high as it.
fn beside(s: &str) -> Vec<Control> {
    let room = Sketch { width: 0., height: LINES as f32 * LINE + 8., paper: (0., 0.), boxes: vec![], lines: vec![] };
    vec![Control::Column(LABEL_COLUMN, vec![vec![Control::Label(s.into())]]), Control::Paper(Box::new(room))]
}
/// Reads a measure, in millimetres; the message names the field.
fn measure(d: &Dialog, exact: &Exact, id: u8, what: &str) -> Result<f64, String> {
    let s = d.text(id).trim();
    if let Some(e) = exact.iter().find(|e| e.0 == id && mm(e.1) == s) {
        return Ok(e.1);
    }
    measures::read(s).map(|v| (v as f64 * 25.4 / 72. * 1000.).round() / 1000.).ok_or_else(|| trf!("{}: escribe un número", crate::lang::tr(what)))
}

// ---------- Envelope ----------

const SIZE_ID: u8 = 1;
const WIDTH: u8 = 2;
const HEIGHT_ID: u8 = 3;
const ORIENTATION: u8 = 4;
const TO: u8 = 5;
const FROM: u8 = 6;
const TO_X: u8 = 7;
const TO_Y: u8 = 8;
const FROM_X: u8 = 9;
const FROM_Y: u8 = 10;
const WHERE: u8 = 11;

struct EnvelopeDialog {
    size: usize,
    portrait: bool,
    /// There is a document to put it in, and it was chosen.
    document: bool,
    here: bool,
    exact: Exact,
}
impl EnvelopeDialog {
    /// Width and height as it is printed.
    fn paper(&self, d: &Dialog) -> Result<(f64, f64), String> {
        let (w, h) = match ENVELOPES.get(self.size) {
            Some(e) => (e.1, e.2),
            None => (measure(d, &self.exact, WIDTH, "Ancho")?, measure(d, &self.exact, HEIGHT_ID, "Alto")?),
        };
        let (long, short) = (w.max(h), w.min(h));
        Ok(if self.portrait { (short, long) } else { (long, short) })
    }
    fn read(&self, d: &Dialog) -> Result<Envelope, String> {
        let (width, height) = self.paper(d)?;
        Ok(Envelope {
            width,
            height,
            to: d.text(TO).into(),
            from: d.text(FROM).into(),
            to_pos: (measure(d, &self.exact, TO_X, "Destinatario")?, measure(d, &self.exact, TO_Y, "Destinatario")?),
            from_pos: (measure(d, &self.exact, FROM_X, "Remitente")?, measure(d, &self.exact, FROM_Y, "Remitente")?),
        })
    }
    fn place(&mut self, d: &mut Dialog) {
        if let Ok((w, h)) = self.paper(d) {
            put(d, &mut self.exact, &positions(w, h));
        }
    }
}
fn positions(w: f64, h: f64) -> [(u8, f64); 4] {
    let (to, from) = Envelope::positions(w, h);
    [(TO_X, to.0), (TO_Y, to.1), (FROM_X, from.0), (FROM_Y, from.1)]
}
impl Content for EnvelopeDialog {
    fn title(&self) -> String {
        tr("Sobre")
    }
    fn width(&self) -> f32 {
        720.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let label = |s: &str| vec![Control::Label(s.into())];
        let field = |id: u8| Control::TextField { id, width: 64. };
        let mut names: Vec<String> = ENVELOPES.iter().map(|e| format!("{} ({} × {} {})", e.0, mm(e.1), mm(e.2), measures::name())).collect();
        names.push(tr("A medida"));
        let mut f = vec![vec![Control::Dropdown { id: SIZE_ID, width: 220., options: names, selected: self.size }]];
        let mut l = vec![label("Formato")];
        if self.size >= ENVELOPES.len() {
            l.push(label("Ancho y alto (mm)"));
            f.push(vec![field(WIDTH), field(HEIGHT_ID)]);
        }
        l.push(label("Orientación"));
        f.push(vec![Control::Dropdown { id: ORIENTATION, width: 220., options: vec![crate::lang::trc("papel", "Horizontal").to_string(), crate::lang::trc("papel", "Vertical").to_string()], selected: self.portrait as usize }]);
        l.push(beside("Destinatario"));
        f.push(vec![Control::Lines { id: TO, width: FIELD_COLUMN - 16., rows: LINES }]);
        l.push(beside("Remitente"));
        f.push(vec![Control::Lines { id: FROM, width: FIELD_COLUMN - 16., rows: LINES }]);
        l.push(label("Destinatario (mm)"));
        f.push(vec![field(TO_X), field(TO_Y), Control::Muted("desde la izquierda y arriba".into())]);
        l.push(label("Remitente (mm)"));
        f.push(vec![field(FROM_X), field(FROM_Y)]);
        if self.document {
            l.push(label("Poner en"));
            f.push(vec![Control::Dropdown { id: WHERE, width: 220., options: vec![tr("Este documento, al principio"), tr("Un documento nuevo")], selected: !self.here as usize }]);
        }
        let mut s = Sketch { width: 230., height: 230., paper: self.paper(d).unwrap_or((220., 110.)), boxes: vec![], lines: vec![] };
        if let Ok(e) = self.read(d) {
            for (t, p, step) in [(&e.to, e.to_pos, 5.2), (&e.from, e.from_pos, 4.3)] {
                s.lines.extend(t.trim_end().lines().take(12).enumerate().filter(|l| !l.1.trim().is_empty()).map(|(i, l)| [p.0, p.1 + step * (i as f64 + 0.7), l.chars().count().min(60) as f64 * step * 0.38]));
            }
        }
        vec![vec![Control::Column(LABEL_COLUMN, l), Control::Column(FIELD_COLUMN, f), Control::Paper(Box::new(s))]]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(SIZE_ID, i) => {
                let i = (i as usize).min(ENVELOPES.len());
                if i == ENVELOPES.len() && self.size < i {
                    // Starts from the one it was.
                    let e = ENVELOPES[self.size];
                    put(d, &mut self.exact, &[(WIDTH, e.1), (HEIGHT_ID, e.2)]);
                }
                self.size = i;
                self.place(d);
            }
            Act::Choose(ORIENTATION, i) => {
                self.portrait = i == 1;
                self.place(d);
            }
            Act::Choose(WHERE, i) => self.here = i == 0,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let e = self.read(d)?;
        if self.here {
            app.prepare_word()?;
            let tab = app.current;
            let mut r = Ok(());
            app.in_word(|v, f| {
                r = v.edit(f, |ed, s| ed.insert_envelope(s, &e));
                Ok(())
            });
            r?;
            if let Some(View::Word(v)) = app.tabs.get_mut(tab).map(|p| &mut p.view) {
                v.go_to_page(0);
            }
        } else {
            let mut q = e.document(crate::templates::blank_document(&crate::settings::current()))?;
            let title = app.free_title(&tr("Sobre"));
            app.tab_from_bytes(title, "docx", q.write().map_err(|e| e.to_string())?)?;
        }
        let name = ENVELOPES.get(self.size).map_or("", |e| e.0);
        remember(|a| {
            a.set_lines("remitente", &e.from);
            a.set("sobre", name);
        });
        Ok(())
    }
}

// ---------- Labels and cards ----------

const SHEET: u8 = 1;
const PAPER: u8 = 2;
const COLS: u8 = 3;
const ROWS: u8 = 4;
const LABEL_W: u8 = 5;
const LABEL_H: u8 = 6;
const LEFT: u8 = 7;
const TOP: u8 = 8;
const GAP_X: u8 = 9;
const GAP_Y: u8 = 10;
const FILL: u8 = 11;
const FILL_ROW: u8 = 12;
const FILL_COL: u8 = 13;
const TEXT: u8 = 14;
const EDGES: u8 = 15;
const FIELD: u8 = 16;
const DATA: u8 = 17;
/// Lines of a card: name, position, company, address, telephone, mail and web.
const CARD: u8 = 20;
/// Fields offered while there are no data to take them from.
const USUAL_FIELDS: [&str; 7] = ["Nombre", "Apellidos", "Dirección", "Código postal", "Ciudad", "Provincia", "País"];
const CARD_LINES: [&str; 7] = ["Nombre", "Cargo", "Empresa", "Dirección", "Teléfono", "Correo", "Web"];

struct LabelsDialog {
    cards: bool,
    sheet: usize,
    letter: bool,
    fill: usize,
    edges: bool,
    exact: Exact,
    /// The names of the fields, and the file chosen for them, if they come from one.
    names: Vec<String>,
    data: Option<PathBuf>,
    reading: bool,
    /// The line where a field goes: the last one written in.
    line: std::cell::Cell<u8>,
    /// There is a tab the file dialog can answer to.
    can_ask: bool,
}
impl LabelsDialog {
    /// Puts a field where the cursor was left.
    fn put_field(&self, d: &mut Dialog, name: &str) {
        let mark = format!("«{name}»");
        let f = d.fields.entry(self.line.get()).or_default();
        f.set(f.cur.max(f.anchor), false);
        // One after another on the same line, with a space between them.
        if f.text[..f.cur].ends_with(|c: char| !c.is_whitespace()) {
            f.insert(" ");
        }
        f.insert(&mark);
        d.focus = self.line.get();
    }
    fn sheets(&self) -> &'static [Sheet] {
        if self.cards { &CARDS } else { &LABELS }
    }
    fn read_sheet(&self, d: &Dialog) -> Result<Sheet, String> {
        if let Some(s) = self.sheets().get(self.sheet) {
            return Ok(*s);
        }
        let count = |id: u8, what: &str| -> Result<usize, String> { d.text(id).trim().parse::<usize>().map_err(|_| trf!("{}: escribe un número", crate::lang::tr(what))) };
        let (width, height) = (measure(d, &self.exact, LABEL_W, "Ancho")?, measure(d, &self.exact, LABEL_H, "Alto")?);
        Ok(Sheet {
            name: "",
            paper: if self.letter { LETTER } else { A4 },
            cols: count(COLS, crate::lang::trc("menú", "Columnas"))?,
            rows: count(ROWS, "Filas")?,
            width,
            height,
            pitch: (width + measure(d, &self.exact, GAP_X, "Separación")?, height + measure(d, &self.exact, GAP_Y, "Separación")?),
            left: measure(d, &self.exact, LEFT, "Margen izquierdo")?,
            top: measure(d, &self.exact, TOP, "Margen superior")?,
        })
    }
    fn fill(&self, d: &Dialog) -> Result<Fill, String> {
        let n = |id: u8| d.text(id).trim().parse::<usize>().ok().and_then(|n| n.checked_sub(1)).ok_or_else(|| "Escribe la fila y la columna de la etiqueta".to_string());
        Ok(match self.fill {
            0 => Fill::All,
            1 => Fill::One(n(FILL_ROW)?, n(FILL_COL)?),
            _ => Fill::Records,
        })
    }
    fn text(&self, d: &Dialog, s: &Sheet) -> Vec<Line> {
        if !self.cards {
            let v = lines(d.text(TEXT), s.text_size());
            return if v.is_empty() { vec![Line { text: String::new(), size: s.text_size(), bold: false }] } else { v };
        }
        (0..CARD_LINES.len() as u8)
            .map(|i| (i, d.text(CARD + i).trim()))
            .filter(|(_, t)| !t.is_empty())
            .map(|(i, t)| {
                let (size, bold) = match i {
                    0 => (13., true),
                    1 => (9., false),
                    2 => (10., true),
                    _ => (8., false),
                };
                Line { text: t.into(), size, bold }
            })
            .collect()
    }
}
fn sheet_lengths(s: &Sheet) -> [(u8, f64); 6] {
    [(LABEL_W, s.width), (LABEL_H, s.height), (LEFT, s.left), (TOP, s.top), (GAP_X, (s.pitch.0 - s.width).max(0.)), (GAP_Y, (s.pitch.1 - s.height).max(0.))]
}
impl Content for LabelsDialog {
    fn title(&self) -> String {
        tr(if self.cards { "Tarjetas de visita" } else { "Etiquetas" })
    }
    fn width(&self) -> f32 {
        700.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let label = |s: &str| vec![Control::Label(s.into())];
        let field = |id: u8| Control::TextField { id, width: 64. };
        let paper = |p: (f64, f64)| if p == A4 { "A4".to_string() } else { tr("Carta") };
        if d.focus == TEXT || (CARD..CARD + CARD_LINES.len() as u8).contains(&d.focus) {
            self.line.set(d.focus);
        }
        let mut names: Vec<String> = self.sheets().iter().map(|s| if s.name == "A4" { tr("A4, para recortar") } else { s.name.to_string() }).collect();
        names.push(tr("A medida"));
        let mut l = vec![label("Hoja")];
        let mut f = vec![vec![Control::Dropdown { id: SHEET, width: 220., options: names, selected: self.sheet }]];
        match self.sheets().get(self.sheet) {
            Some(s) => {
                l.push(vec![Control::Muted(String::new())]);
                f.push(vec![Control::Muted(trf!("{} × {} de {} × {} mm, {}", s.cols, s.rows, mm(s.width), mm(s.height), paper(s.paper)).replacen(" mm", &format!(" {}", measures::name()), 1))]);
            }
            None => {
                l.extend(["Papel", "Columnas y filas", "Ancho y alto (mm)", "Margen izq. y sup. (mm)", "Separación (mm)"].map(label));
                f.push(vec![Control::Dropdown { id: PAPER, width: 136., options: vec!["A4".into(), tr("Carta")], selected: self.letter as usize }]);
                f.extend([[COLS, ROWS], [LABEL_W, LABEL_H], [LEFT, TOP], [GAP_X, GAP_Y]].map(|p| vec![field(p[0]), field(p[1])]));
            }
        }
        if self.cards {
            for (i, n) in CARD_LINES.iter().enumerate() {
                l.push(label(n));
                f.push(vec![Control::TextField { id: CARD + i as u8, width: FIELD_COLUMN - 16. }]);
            }
        } else {
            l.push(beside("Texto"));
            f.push(vec![Control::Lines { id: TEXT, width: FIELD_COLUMN - 16., rows: LINES }]);
        }
        l.push(label("Contenido"));
        f.push(vec![Control::Dropdown { id: FILL, width: FIELD_COLUMN - 16., options: vec![tr("Todas iguales"), tr("Solo una"), tr("Un registro distinto en cada una")], selected: self.fill }]);
        match self.fill {
            1 => {
                l.push(label("Fila y columna"));
                f.push(vec![field(FILL_ROW), field(FILL_COL)]);
            }
            2 => {
                let mut names = vec![tr("Insertar un campo…")];
                names.extend(self.names.iter().cloned());
                l.push(label("Campos"));
                f.push(vec![Control::Dropdown { id: FIELD, width: FIELD_COLUMN - 16., options: names, selected: 0 }]);
                if self.can_ask {
                    l.push(label("Datos"));
                }
                let from = match &self.data {
                    _ if self.reading => tr("Leyendo…"),
                    Some(p) => p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()),
                    None => String::new(),
                };
                if self.can_ask {
                    f.push(vec![Control::Button { id: DATA, text: tr("Elegir archivo…") }, Control::Muted(from)]);
                }
            }
            _ => {}
        }
        l.push(label(""));
        f.push(vec![Control::Checkbox { id: EDGES, text: "Dibujar los bordes para recortar".into(), on: self.edges }]);
        let mut s = Sketch { width: 200., height: 260., paper: if self.letter { LETTER } else { A4 }, boxes: vec![], lines: vec![] };
        if let Ok(h) = self.read_sheet(d) {
            s.paper = h.paper;
            if h.check().is_ok() {
                let (text, fill) = (self.text(d, &h), self.fill(d));
                for r in 0..h.rows {
                    for c in 0..h.cols {
                        let (x, y) = (h.left + h.pitch.0 * c as f64, h.top + h.pitch.1 * r as f64);
                        s.boxes.push([x, y, h.width, h.height]);
                        if matches!(fill, Ok(Fill::One(a, b)) if (a, b) != (r, c)) || h.count() > 200 {
                            continue;
                        }
                        let total: f64 = text.iter().map(|l| l.size as f64 * 0.43).sum();
                        let mut at = y + (h.height - total) / 2.;
                        for l in &text {
                            let step = l.size as f64 * 0.43;
                            let w = (l.text.chars().count() as f64 * step * 0.38).min(h.width * 0.9);
                            if at > y && at + step < y + h.height && w > 0. {
                                s.lines.push([x + (h.width * 0.05).clamp(1., 4.), at + step * 0.7, w]);
                            }
                            at += step;
                        }
                    }
                }
            }
        }
        vec![vec![Control::Column(LABEL_COLUMN + 20., l), Control::Column(FIELD_COLUMN, f), Control::Paper(Box::new(s))]]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(FIELD, i) => {
                if let Some(n) = (i as usize).checked_sub(1).and_then(|i| self.names.get(i)).cloned() {
                    self.put_field(d, &n);
                }
            }
            Act::Button(DATA) => app.ask_labels_data(),
            Act::Choose(SHEET, i) => {
                let i = (i as usize).min(self.sheets().len());
                if let Some(s) = self.sheets().get(self.sheet).filter(|_| i == self.sheets().len()) {
                    self.letter = s.paper == LETTER;
                    d.set(COLS, &s.cols.to_string());
                    d.set(ROWS, &s.rows.to_string());
                    put(d, &mut self.exact, &sheet_lengths(s));
                }
                self.sheet = i;
            }
            Act::Choose(PAPER, i) => self.letter = i == 1,
            Act::Choose(FILL, i) => {
                self.fill = i as usize;
                // Straight to choosing the first field.
                if self.fill == 2 {
                    d.focus = FIELD;
                }
            }
            Act::Toggle(EDGES) => self.edges = !self.edges,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let s = self.read_sheet(d)?;
        let (text, fill) = (self.text(d, &s), self.fill(d)?);
        let mut q = s.document(crate::templates::blank_document(&crate::settings::current()), &text, fill, self.edges)?;
        let title = app.free_title(&self.title());
        app.tab_from_bytes(title, "docx", q.write().map_err(|e| e.to_string())?)?;
        let sheet = if s.name.is_empty() { format!("{};{};{};{};{};{};{};{};{}", self.letter as u8, s.cols, s.rows, s.width, s.height, s.left, s.top, s.pitch.0 - s.width, s.pitch.1 - s.height) } else { s.name.to_string() };
        let card: Vec<String> = (0..CARD_LINES.len() as u8).map(|i| d.text(CARD + i).trim().to_string()).collect();
        let cards = self.cards;
        remember(|a| {
            a.set(sheet_key(cards), sheet);
            if cards {
                a.set_lines("tarjeta", &card.join("\n"));
            }
        });
        if fill == Fill::Records {
            // What is left is choosing the data. A new document has none: no file dialog opens.
            app.merge_cmd(mail_merge::Oc::Open);
            if let Some(p) = self.data.take() {
                app.load_labels_data(p);
            }
        }
        Ok(())
    }
    /// The file chosen, and then the names of its fields.
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let x = match x.downcast::<PathBuf>() {
            Ok(p) => {
                self.reading = app.read_field_names(*p);
                return;
            }
            Err(x) => x,
        };
        let Ok(n) = x.downcast::<mail_merge::Names>() else { return };
        self.reading = false;
        match n.names {
            Ok(v) => (self.names, self.data) = (v, Some(n.path)),
            Err(e) => d.note = Some(e),
        }
    }
}
fn sheet_key(cards: bool) -> &'static str {
    if cards { "hoja_tarjetas" } else { "hoja_etiquetas" }
}
/// The custom sheet of the settings: whether it is Letter, and its fields.
fn custom_sheet(s: &str) -> Option<(bool, Sheet)> {
    let v: Vec<f64> = s.split(';').map(|x| x.parse::<f64>().ok().filter(|v| v.is_finite() && (0. ..=1000.).contains(v))).collect::<Option<_>>()?;
    let [letter, cols, rows, width, height, left, top, gx, gy] = v[..] else { return None };
    let letter = letter == 1.;
    Some((letter, Sheet { name: "", paper: if letter { LETTER } else { A4 }, cols: cols as usize, rows: rows as usize, width, height, pitch: (width + gx, height + gy), left, top }))
}

impl App {
    /// Insert > Envelope: the addressee is the selected text, or the envelope the document has.
    pub(in super::super) fn open_envelope(&mut self) {
        let document = matches!(self.view(), Some(View::Word(v)) if v.slides.is_none());
        if document {
            if let Err(e) = self.prepare_word() {
                return self.notify(e);
            }
        }
        let a = crate::settings::current();
        let (mut to, mut from) = (String::new(), a.lines("remitente").unwrap_or_else(|| a.name()));
        if let Some(View::Word(v)) = self.view().filter(|_| document) {
            if v.has_selection() {
                to = v.copy().trim().lines().map(str::trim).filter(|l| !l.is_empty()).take(8).map(|l| l.chars().take(200).collect::<String>()).collect::<Vec<_>>().join("\n");
            } else if let Some(e) = v.editor().and_then(|e| e.envelope()) {
                (to, from) = e;
            }
        }
        let size = a.value("sobre").and_then(|n| ENVELOPES.iter().position(|e| e.0 == n)).unwrap_or(0);
        let e = ENVELOPES[size];
        let mut fields = vec![(TO, to), (FROM, from)];
        let mut exact = vec![(WIDTH, e.1), (HEIGHT_ID, e.2)];
        exact.extend(positions(e.1, e.2));
        fields.extend(exact.iter().map(|x| (x.0, mm(x.1))));
        self.open_free_dialog(Box::new(EnvelopeDialog { size, portrait: false, document, here: document, exact }), fields, TO);
    }
    /// `o:envelope`, `o:labels` and `o:cards` of a script.
    pub(in super::super) fn open_mailing(&mut self, s: &str) {
        match s {
            "envelope" => self.open_envelope(),
            s => self.open_labels(s == "cards"),
        }
    }
    pub(in super::super) fn open_labels(&mut self, cards: bool) {
        let a = crate::settings::current();
        let names = Some(self.merge_names()).filter(|v| !v.is_empty()).unwrap_or_else(|| USUAL_FIELDS.map(tr).to_vec());
        let mut w = LabelsDialog { cards, sheet: if cards { 0 } else { 1 }, letter: false, fill: 0, edges: false, exact: vec![], names, data: None, reading: false, line: std::cell::Cell::new(if cards { CARD } else { TEXT }), can_ask: !self.tabs.is_empty() };
        let saved = a.value(sheet_key(cards)).unwrap_or("");
        let mut base = w.sheets()[w.sheet];
        if let Some(i) = w.sheets().iter().position(|s| s.name == saved) {
            (w.sheet, base) = (i, w.sheets()[i]);
        } else if let Some((letter, s)) = custom_sheet(saved) {
            (w.sheet, w.letter, base) = (w.sheets().len(), letter, s);
        }
        w.exact = sheet_lengths(&base).to_vec();
        let mut fields: Vec<(u8, String)> = w.exact.iter().map(|x| (x.0, mm(x.1))).collect();
        fields.extend([(COLS, base.cols.to_string()), (ROWS, base.rows.to_string()), (FILL_ROW, "1".to_string()), (FILL_COL, "1".to_string())]);
        if cards {
            let v = a.lines("tarjeta").unwrap_or_else(|| a.name());
            fields.extend(v.split('\n').take(CARD_LINES.len()).enumerate().map(|(i, s)| (CARD + i as u8, s.to_string())));
        }
        self.open_free_dialog(Box::new(w), fields, if cards { CARD } else { TEXT });
    }
    /// Field with several lines.
    pub(super) fn dialog_lines(&mut self, o: &mut Vec<Command>, d: &Dialog, id: u8, c: Rect, t: &Theme) {
        let focus = d.focus == id;
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., if focus { t.accent } else { t.line }));
        let field = d.fields.get(&id).cloned().unwrap_or_default();
        let bbox = [c[0] + 6., c[1] + 3., c[2] - 12., c[3] - 6.];
        let face = self.fonts.find("Carlito", false, false);
        if focus {
            let mut v = vec![];
            // One line would go in the middle, as in ordinary fields: here it goes at the top.
            let b = if field.text.contains('\n') { bbox } else { [bbox[0], bbox[1], bbox[2], face.height() * SIZE + 2.] };
            let e = self.paint_field(&mut v, &field, b, &face, SIZE, t.text, t);
            o.extend(v);
            self.drawn_fields.push((FieldId::Dialog(id), e));
        } else {
            let step = face.height() * SIZE;
            for (i, l) in field.text.split('\n').take((bbox[3] / step) as usize).enumerate() {
                self.raw_clipped(o, l, bbox[0], bbox[1] + 1. + step * (i as f32 + 0.5), bbox[2], SIZE, t.text);
            }
        }
        self.areas.push((c, Action::TextField(FieldId::Dialog(id))));
    }
    /// Entries of the File menu, after the new documents.
    pub(in super::super) fn mailing_options(&self) -> Vec<bar::Choice> {
        use crate::component::Component;
        if !matches!(self.suite.component, Component::Writer | Component::Office) {
            return vec![];
        }
        vec![op("Nuevas etiquetas…", "", Action::Dialog(Act::Open(Open::Labels))), op("Nuevas tarjetas de visita…", "", Action::Dialog(Act::Open(Open::Cards)))]
    }
    pub(in super::super) fn envelope_option(&self) -> bar::Choice {
        op("Sobre…", "", Action::Dialog(Act::Open(Open::Envelope)))
    }
}

#[cfg(test)]
#[path = "mailings_tests.rs"]
mod tests;
