//! Envelopes, label sheets and business cards, built as plain OOXML.
//!
//! A sheet is a fixed table with rows of exact height. Measures are millimetres; every edge is
//! rounded to twips from the origin of the sheet, so rounding does not add up along it.
use ooxml::tree::escape;
use ooxml::Package;

/// Twips in a millimetre.
const K: f64 = 1440. / 25.4;
/// Height of the paragraph a table must have after it.
pub(crate) const TAIL: i64 = 20;
const MAX_CELLS: usize = 1000;
const MAX_TEXT: usize = 5000;
/// What a `NEXT` field shows: like merge fields, its name.
pub const NEXT_LABEL: &str = "«NEXT»";

fn tw(mm: f64) -> i64 {
    (mm * K).round() as i64
}

// ---------- Text ----------

/// A line of a label: one paragraph. `«Name»` inside it is a merge field.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    /// Points.
    pub size: f32,
    pub bold: bool,
}
/// Lines of a text, all alike, without the empty ones at the end.
pub fn lines(text: &str, size: f32) -> Vec<Line> {
    text.trim_end().lines().map(|l| Line { text: l.trim_end().to_string(), size, bold: false }).collect()
}
fn rpr(size: f32, bold: bool) -> String {
    let sz = (size * 2.).round().clamp(2., 400.) as i64;
    format!("<w:rPr>{}<w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/></w:rPr>", if bold { "<w:b/><w:bCs/>" } else { "" })
}
fn text_run(rpr: &str, s: &str) -> String {
    let s: String = s.chars().filter(|c| *c == '\t' || !c.is_control()).collect();
    let v: Vec<String> = s.split('\t').map(|x| if x.is_empty() { String::new() } else { format!("<w:t xml:space=\"preserve\">{}</w:t>", escape(x)) }).collect();
    let v = v.join("<w:tab/>");
    if v.is_empty() { v } else { format!("<w:r>{rpr}{v}</w:r>") }
}
fn next_field(rpr: &str) -> String {
    format!("<w:fldSimple w:instr=\" NEXT \"><w:r>{rpr}<w:t>{NEXT_LABEL}</w:t></w:r></w:fldSimple>")
}
/// Paragraphs of some lines, with an inner margin on both sides.
fn paragraphs(v: &[Line], left: i64, right: i64, next: bool) -> String {
    let default = [Line { text: String::new(), size: 11., bold: false }];
    let v = if v.is_empty() { &default[..] } else { v };
    let mut o = String::new();
    for (i, l) in v.iter().enumerate() {
        let r = rpr(l.size, l.bold);
        o += &format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/><w:ind w:left=\"{left}\" w:right=\"{right}\"/>{r}</w:pPr>");
        if next && i == 0 {
            o += &next_field(&r);
        }
        let mut rest = l.text.as_str();
        while let Some((a, b, name)) = rest.find('«').and_then(|a| {
            let b = a + rest[a..].find('»')?;
            // The innermost pair: a stray opening mark is text.
            let a = rest[..b].rfind('«')?;
            Some((a, b, rest[a + '«'.len_utf8()..b].trim()))
        }) {
            o += &text_run(&r, &rest[..a]);
            let all = &rest[a..b + '»'.len_utf8()];
            if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
                o += &text_run(&r, all);
            } else {
                o += &format!("<w:fldSimple w:instr=\"{}\"><w:r>{r}<w:t xml:space=\"preserve\">{}</w:t></w:r></w:fldSimple>", escape(&crate::merge::instruction(name)), escape(&crate::merge::label(name)));
            }
            rest = &rest[b + '»'.len_utf8()..];
        }
        o += &text_run(&r, rest);
        o += "</w:p>";
    }
    o
}
/// The paragraph after the table, one point high, with what it carries in its properties.
pub(crate) fn tail(sect: &str) -> String {
    format!("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{TAIL}\" w:lineRule=\"exact\"/><w:rPr><w:sz w:val=\"2\"/><w:szCs w:val=\"2\"/></w:rPr>{sect}</w:pPr></w:p>")
}
fn blank_cell(w: i64, span: usize) -> String {
    let span = if span > 1 { format!("<w:gridSpan w:val=\"{span}\"/>") } else { String::new() };
    format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/>{span}</w:tcPr>{}</w:tc>", tail(""))
}
fn row(h: i64, cells: &str) -> String {
    format!("<w:tr><w:trPr><w:cantSplit/><w:trHeight w:val=\"{h}\" w:hRule=\"exact\"/></w:trPr>{cells}</w:tr>")
}
fn table(grid: &[i64], rows: &str) -> String {
    let w: i64 = grid.iter().sum();
    let g: String = grid.iter().map(|w| format!("<w:gridCol w:w=\"{w}\"/>")).collect();
    format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"{w}\" w:type=\"dxa\"/><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"0\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"0\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>{g}</w:tblGrid>{rows}</w:tbl>"
    )
}
fn section(w: i64, h: i64, margin: [i64; 4], more: &str) -> String {
    let [t, r, b, l] = margin;
    let orient = if w > h { " w:orient=\"landscape\"" } else { "" };
    format!("<w:sectPr><w:pgSz w:w=\"{w}\" w:h=\"{h}\"{orient}/><w:pgMar w:top=\"{t}\" w:right=\"{r}\" w:bottom=\"{b}\" w:left=\"{l}\" w:header=\"0\" w:footer=\"0\" w:gutter=\"0\"/>{more}</w:sectPr>")
}
/// Puts a body in a blank document.
fn document(mut q: Package, body: &str) -> Result<Package, String> {
    let s = q.part("word/document.xml").map_err(|e| e.to_string())?;
    let s = String::from_utf8(s).map_err(|e| e.to_string())?;
    let (a, rest) = s.split_once("<w:body>").ok_or("el documento no tiene cuerpo")?;
    let (_, z) = rest.split_once("</w:body>").ok_or("el documento no tiene cuerpo")?;
    q.set("word/document.xml", format!("{a}<w:body>{body}</w:body>{z}").into_bytes());
    Ok(q)
}

// ---------- Envelopes ----------

/// Envelope sizes: name, width and height in millimetres, landscape.
pub const ENVELOPES: [(&str, f64, f64); 6] = [("DL", 220., 110.), ("C6", 162., 114.), ("C6/C5", 229., 114.), ("C5", 229., 162.), ("C4", 324., 229.), ("#10", 241.3, 104.775)];

#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    pub width: f64,
    pub height: f64,
    pub to: String,
    pub from: String,
    /// Distance from the left and from the top.
    pub to_pos: (f64, f64),
    pub from_pos: (f64, f64),
}
impl Envelope {
    /// Where LibreOffice puts them: the sender at 1 cm, the addressee from the middle.
    pub fn positions(width: f64, height: f64) -> ((f64, f64), (f64, f64)) {
        ((width / 2., height / 2.), (10., 10.))
    }
    /// Table with both addresses, and the section that goes with it.
    pub(crate) fn parts(&self, more: &str) -> Result<(String, String), String> {
        let ok = |v: f64, a: f64, b: f64| v.is_finite() && (a..=b).contains(&v);
        if !ok(self.width, 50., 1000.) || !ok(self.height, 50., 1000.) {
            return Err("el sobre tiene que medir entre 50 y 1000 mm de lado".into());
        }
        for (x, y) in [self.to_pos, self.from_pos] {
            if !ok(x, 0., self.width - 20.) || !ok(y, 0., self.height - 10.) {
                return Err("las direcciones no caben en el sobre".into());
            }
        }
        if self.to_pos.1 < self.from_pos.1 + 5. {
            return Err("el destinatario tiene que ir debajo del remitente".into());
        }
        if self.to.len() > MAX_TEXT || self.from.len() > MAX_TEXT {
            return Err("el texto es demasiado largo".into());
        }
        let (w, h) = (tw(self.width), tw(self.height));
        let (to, from) = ((tw(self.to_pos.0), tw(self.to_pos.1)), (tw(self.from_pos.0), tw(self.from_pos.1)));
        let left = to.0.min(from.0);
        let right = tw(5.);
        let cw = w - left - right;
        let cell = |v: &[Line], x: i64| format!("<w:tc><w:tcPr><w:tcW w:w=\"{cw}\" w:type=\"dxa\"/></w:tcPr>{}</w:tc>", paragraphs(v, x - left, 0, false));
        let rows = [row(to.1 - from.1, &cell(&lines(&self.from, 10.), from.0)), row(h - to.1 - 2 * TAIL, &cell(&lines(&self.to, 12.), to.0))].concat();
        Ok((table(&[cw], &rows), section(w, h, [from.1, right, 0, left], more)))
    }
    /// As a document of its own, on the styles of `blank`.
    pub fn document(&self, blank: Package) -> Result<Package, String> {
        let (t, s) = self.parts("")?;
        document(blank, &format!("{t}{}{s}", tail("")))
    }
    /// Table and paragraph with its section, to go before the rest of a document. It is page 0:
    /// the document still starts at 1.
    pub(crate) fn first_section(&self) -> Result<(String, String), String> {
        let (t, s) = self.parts("<w:pgNumType w:start=\"0\"/>")?;
        Ok((t, tail(&s)))
    }
}

// ---------- Label sheets ----------

/// A sheet of labels, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub name: &'static str,
    pub paper: (f64, f64),
    pub cols: usize,
    pub rows: usize,
    /// Size of a label.
    pub width: f64,
    pub height: f64,
    /// From the start of a label to the start of the next.
    pub pitch: (f64, f64),
    /// Left and top margins of the paper.
    pub left: f64,
    pub top: f64,
}
pub const A4: (f64, f64) = (210., 297.);
pub const LETTER: (f64, f64) = (215.9, 279.4);

#[allow(clippy::too_many_arguments)]
const fn sheet(name: &'static str, paper: (f64, f64), cols: usize, rows: usize, width: f64, height: f64, pitch: (f64, f64), left: f64, top: f64) -> Sheet {
    Sheet { name, paper, cols, rows, width, height, pitch, left, top }
}
/// The sheets everybody has. `closes` in the tests checks them against the paper.
pub const LABELS: [Sheet; 20] = [
    sheet("Avery L7159", A4, 3, 8, 64., 33.86, (66.54, 33.86), 6.46, 13.06),
    sheet("Avery L7160", A4, 3, 7, 63.5, 38.1, (66.04, 38.1), 7.21, 15.15),
    sheet("Avery L7161", A4, 3, 6, 63.5, 46.56, (66.04, 46.56), 7.21, 8.82),
    sheet("Avery L7162", A4, 2, 8, 99.06, 33.87, (101.6, 33.87), 4.67, 13.02),
    sheet("Avery L7163", A4, 2, 7, 99.06, 38.1, (101.6, 38.1), 4.67, 15.15),
    sheet("Avery L7164", A4, 3, 4, 63.5, 71.97, (66.04, 71.97), 7.21, 4.56),
    sheet("Avery L7165", A4, 2, 4, 99.06, 67.73, (101.6, 67.73), 4.67, 13.04),
    sheet("Avery L7166", A4, 2, 3, 99.06, 93.13, (101.6, 93.13), 4.67, 8.8),
    sheet("Avery L7167", A4, 1, 1, 199.6, 289.05, (199.6, 289.05), 5.2, 3.97),
    sheet("Avery L7168", A4, 1, 2, 199.6, 143.53, (199.6, 143.53), 5.2, 4.97),
    sheet("Avery L7173", A4, 2, 5, 99.06, 57., (101.6, 57.), 4.67, 6.),
    sheet("Avery L7651", A4, 5, 13, 38.1, 21.17, (40.64, 21.17), 4.67, 10.9),
    sheet("Avery 3422", A4, 3, 8, 70., 35., (70., 35.), 0., 8.5),
    sheet("Avery 3475", A4, 3, 8, 70., 36., (70., 36.), 0., 4.5),
    sheet("Avery 5160", LETTER, 3, 10, 66.675, 25.4, (69.85, 25.4), 4.7625, 12.7),
    sheet("Avery 5161", LETTER, 2, 10, 101.6, 25.4, (106.3625, 25.4), 3.96875, 12.7),
    sheet("Avery 5162", LETTER, 2, 7, 101.6, 33.8667, (106.3625, 33.8667), 3.96875, 21.1667),
    sheet("Avery 5163", LETTER, 2, 5, 101.6, 50.8, (106.3625, 50.8), 3.96875, 12.7),
    sheet("Avery 5164", LETTER, 2, 3, 101.6, 84.6667, (106.3625, 84.6667), 3.96875, 12.7),
    sheet("Avery 5167", LETTER, 4, 20, 44.45, 12.7, (52.3875, 12.7), 7.14375, 12.7),
];
pub const CARDS: [Sheet; 3] = [
    sheet("Avery L7414, L7415", A4, 2, 5, 90., 52., (90., 52.), 15., 18.5),
    sheet("Avery 5371, 8371", LETTER, 2, 5, 88.9, 50.8, (88.9, 50.8), 19.05, 12.7),
    // Plain paper, to cut by hand: the usual European card.
    sheet("A4", A4, 2, 5, 85., 55., (85., 55.), 20., 11.),
];

/// What goes on the labels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// The same on all of them.
    All,
    /// Only on one: row and column, from 0.
    One(usize, usize),
    /// A record of the mail merge on each one.
    Records,
}
impl Sheet {
    pub fn count(&self) -> usize {
        self.cols * self.rows
    }
    /// Letters that suit the height of a label.
    pub fn text_size(&self) -> f32 {
        match self.height {
            h if h < 18. => 7.,
            h if h < 24. => 8.,
            h if h < 32. => 9.,
            h if h < 45. => 11.,
            _ => 12.,
        }
    }
    /// Whether it can be printed. The message says which measure is wrong.
    pub fn check(&self) -> Result<(), String> {
        let ok = |v: f64, a: f64, b: f64| v.is_finite() && (a..=b).contains(&v);
        if !(1..=50).contains(&self.cols) || !(1..=50).contains(&self.rows) || self.count() > MAX_CELLS {
            return Err("las filas y las columnas van de 1 a 50, con 1000 etiquetas como mucho".into());
        }
        if !ok(self.paper.0, 50., 1000.) || !ok(self.paper.1, 50., 1000.) {
            return Err("el papel tiene que medir entre 50 y 1000 mm de lado".into());
        }
        if !ok(self.width, 5., 1000.) || !ok(self.height, 5., 1000.) {
            return Err("la etiqueta es demasiado pequeña".into());
        }
        if !ok(self.left, 0., 1000.) || !ok(self.top, 0., 1000.) || !ok(self.pitch.0 - self.width, -0.001, 1000.) || !ok(self.pitch.1 - self.height, -0.001, 1000.) {
            return Err("los márgenes y las separaciones no pueden ser negativos".into());
        }
        let (w, h) = (self.left + self.pitch.0 * (self.cols - 1) as f64 + self.width, self.top + self.pitch.1 * (self.rows - 1) as f64 + self.height);
        if w > self.paper.0 + 0.05 {
            return Err("las etiquetas no caben a lo ancho del papel".into());
        }
        if h > self.paper.1 + 0.05 {
            return Err("las etiquetas no caben a lo alto del papel".into());
        }
        Ok(())
    }
    /// Labels and gaps along one side, in twips: (length, is a label).
    fn tracks(origin: f64, pitch: f64, size: f64, n: usize) -> Vec<(i64, bool)> {
        let mut v = vec![];
        let mut at = tw(origin);
        for i in 0..n {
            let a = origin + pitch * i as f64;
            let (x, y) = (tw(a), tw(a + size));
            // Less than a tenth of a millimetre is not a gap.
            if x - at > 6 {
                v.push((x - at, false));
                at = x;
            }
            v.push((y - at, true));
            at = y;
        }
        v
    }
    /// The whole sheet as a document. `borders` draws the edges of the labels, to cut them.
    pub fn document(&self, blank: Package, text: &[Line], fill: Fill, borders: bool) -> Result<Package, String> {
        self.check()?;
        if text.iter().map(|l| l.text.len()).sum::<usize>() > MAX_TEXT {
            return Err("el texto es demasiado largo".into());
        }
        if matches!(fill, Fill::One(f, c) if f >= self.rows || c >= self.cols) {
            return Err("esa etiqueta no existe en la hoja".into());
        }
        let (w, h) = (tw(self.paper.0), tw(self.paper.1));
        let cols = Self::tracks(self.left, self.pitch.0, self.width, self.cols);
        let mut rows = Self::tracks(self.top, self.pitch.1, self.height, self.rows);
        // Room for the last paragraph on sheets without a bottom margin.
        let used = tw(self.top) + rows.iter().map(|r| r.0).sum::<i64>() + TAIL + 2;
        if let Some(l) = rows.last_mut().filter(|_| used > h) {
            l.0 -= used - h;
        }
        let grid: Vec<i64> = cols.iter().map(|c| c.0).collect();
        let inner = tw((self.width * 0.05).clamp(1., 4.)).min(tw(self.width / 4.));
        let side = |k: &str| format!("<w:{k} w:val=\"single\" w:sz=\"2\" w:space=\"0\" w:color=\"A6A6A6\"/>");
        let edges = if borders { format!("<w:tcBorders>{}</w:tcBorders>", ["top", "left", "bottom", "right"].map(side).concat()) } else { String::new() };
        // Nothing but the size on the empty ones: what is typed there matches.
        let size = text.first().map_or(self.text_size(), |l| l.size);
        let none = [Line { text: String::new(), size, bold: false }];
        let (plain, next, empty) = (paragraphs(text, inner, inner, false), paragraphs(text, inner, inner, true), paragraphs(&none, inner, inner, false));
        let mut o = String::new();
        let mut r = 0;
        for (rh, is_label) in &rows {
            if !is_label {
                o += &row(*rh, &blank_cell(grid.iter().sum(), grid.len()));
                continue;
            }
            let mut c = 0;
            let mut cells = String::new();
            for (cw, is_label) in &cols {
                if !is_label {
                    cells += &blank_cell(*cw, 1);
                    continue;
                }
                let x = match fill {
                    Fill::All => &plain,
                    Fill::Records if (r, c) == (0, 0) => &plain,
                    Fill::Records => &next,
                    Fill::One(f, k) if (r, c) == (f, k) => &plain,
                    Fill::One(..) => &empty,
                };
                cells += &format!("<w:tc><w:tcPr><w:tcW w:w=\"{cw}\" w:type=\"dxa\"/>{edges}<w:vAlign w:val=\"center\"/></w:tcPr>{x}</w:tc>");
                c += 1;
            }
            o += &row(*rh, &cells);
            r += 1;
        }
        let right = (w - tw(self.left) - grid.iter().sum::<i64>()).max(0);
        document(blank, &format!("{}{}{}", table(&grid, &o), tail(""), section(w, h, [tw(self.top), right, 0, tw(self.left)], "")))
    }
}
