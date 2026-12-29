//! Charts between ODF and Office.
//!
//! ODF keeps each chart as a subdocument (`Object N/content.xml`, or inline in a flat file): the
//! `chart:chart` with its styles and a `local-table` with the data. Office keeps it as a DrawingML
//! chart part, which is what the engines read. Both directions walk one tree and write the other.
//!
//! In a spreadsheet the ranges point to its sheets, so the chart follows the cells. In a text
//! document or a presentation the data lives in the chart itself: the local table on one side, an
//! embedded workbook on the other.
use ooxml::xml::Node;
use ooxml::Package;

mod extras;
pub(crate) mod link;
mod read;
mod solid;
#[cfg(test)]
mod tests;
mod whole;
mod write;
#[cfg(test)]
pub(crate) use tests::{check_sample, sample_object, SAMPLE_STYLES};

#[cfg(test)]
pub(crate) use read::to_ooxml;
pub(crate) use whole::{give_back, keep, without_originals, Original};
pub(crate) use write::from_ooxml;

/// Charts read from one file, and the XML of all of them together. What limits them is what they
/// take: a book with a thousand small ones is as light as one with a few big ones.
pub(crate) const MAX_CHARTS: usize = 5_000;
const MAX_XML: usize = 512 << 20;
/// Of all the charts of a file, as they were.
const MAX_KEPT: usize = 24 << 20;
/// What they become, in all the frames that show one.
const MAX_MADE: usize = 64 << 20;
/// What the charts of ODF become, all together: a row that says to be repeated makes a big one out of
/// nothing. Past it they do not have a copy of what is in the cells, that is read from there, and
/// those with data of their own are not read: they stay in the file as they are.
const MAX_ROOM: usize = 128 << 20;
/// What may still be made past that.
const MAX_WITHOUT: usize = 64 << 20;
/// The parts of Office that are saved as ODF: more than what any ODF gives when it is opened, so that
/// what was read is not lost when it is saved.
const MAX_OFFICE: usize = 320 << 20;
/// Cells of a range that are read when a chart is drawn. Of more, what it shows is its copy.
const MAX_DRAWN: usize = 20_000;
pub(crate) const TOO_MANY: &str = "Hay demasiados gráficos: faltan algunos.";
/// A single chart: its XML, its series and the values kept in it.
const MAX_CHART_XML: usize = 16 << 20;
const MAX_SERIES: usize = 256;
const MAX_POINTS: usize = 400_000;
/// Those that may come only from rows that say to be repeated, which cost nothing to write: a series as
/// long as it can be, with its categories.
const MAX_REPEATED: usize = 2 * MAX_ROWS;
/// Local table, counting repetitions.
const MAX_ROWS: usize = 32_000;
const MAX_COLS: usize = 1_000;
const MAX_CELLS: usize = 400_000;

pub(crate) const NAMESPACE: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
pub(crate) const CONTENT_TYPE: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
pub(crate) const MEDIA_TYPE: &str = "application/vnd.oasis.opendocument.chart";

/// Where the data of a chart lives.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Data<'a> {
    /// In the cells of the spreadsheet that holds the chart. The name is that of the sheet the
    /// chart is on, for references without one.
    Sheets(&'a str),
    /// In the chart itself.
    Own,
}

/// A chart part of an Office file and the workbook with its data, if it has its own.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Part {
    pub xml: String,
    pub book: Option<Vec<u8>>,
    /// In a document, what it is if it is one of Office 2016: the other is what goes for the programs
    /// that do not know them.
    pub modern: Option<Box<ModernPart>>,
    /// The workbook outside the document that has its data. That of the part does not count then.
    pub link: Option<String>,
}
impl Part {
    fn len(&self) -> usize {
        self.xml.len() + self.book.as_ref().map_or(0, Vec::len) + self.modern.as_ref().map_or(0, |m| m.xml.len() + m.book.len())
    }
}
/// The part of a chart of Office 2016, that reads its workbook.
#[derive(Debug, Clone, PartialEq)]
pub struct ModernPart {
    pub kind: ooxml::chart::Modern,
    pub xml: String,
    pub book: Vec<u8>,
}
/// A part to write: its name in the folder of the document, its content type and what it has.
type Written = (String, Option<&'static str>, Vec<u8>);
/// The parts of the `n`-th chart of a document.
pub(crate) fn written(n: usize, xml: String, book: Option<Vec<u8>>, modern: Option<Box<ModernPart>>, link: Option<&str>) -> Vec<Written> {
    let mut v = vec![(format!("charts/chart{n}.xml"), Some(CONTENT_TYPE), xml.into_bytes())];
    if let Some(t) = link {
        let part = if modern.is_some() { format!("chartEx{n}") } else { format!("chart{n}") };
        v.push((format!("charts/_rels/{part}.xml.rels"), None, link_rels(t).into_bytes()));
    }
    let mut with = |part: String, n: String, b: Vec<u8>| {
        if link.is_some() {
            return;
        }
        v.push((format!("charts/_rels/{part}.xml.rels"), None, book_rels(&n).into_bytes()));
        v.push((format!("embeddings/{n}"), None, b));
    };
    if let Some(b) = book {
        with(format!("chart{n}"), book_name(n), b);
    }
    if let Some(m) = modern {
        with(format!("chartEx{n}"), format!("Microsoft_Excel_SheetEx{n}.xlsx"), m.book);
        v.push((format!("charts/chartEx{n}.xml"), Some(ooxml::chart::modern::CONTENT_TYPE), m.xml.into_bytes()));
    }
    v
}
/// What goes around the `a:graphic` of a chart: `drawing` makes it with that inside, and `rel` gives
/// the relationship to a part, of that kind. One of Office 2016 has two.
pub(crate) fn drawn(n: usize, modern: Option<&ModernPart>, mut rel: impl FnMut(&str, String) -> String, mut drawing: impl FnMut(&str) -> String) -> String {
    let graphic = |uri: &str, p: &str, id: &str| format!("<a:graphic><a:graphicData uri=\"{uri}\"><{p}:chart xmlns:{p}=\"{uri}\" r:id=\"{id}\"/></a:graphicData></a:graphic>");
    let id = rel("chart", format!("charts/chart{n}.xml"));
    let plain = drawing(&graphic(NAMESPACE, "c", &id));
    let Some(m) = modern else { return plain };
    let id = rel(ooxml::chart::modern::RELATIONSHIP, format!("charts/chartEx{n}.xml"));
    ooxml::chart::modern::either(&m.kind, &drawing(&graphic(ooxml::chart::modern::NAMESPACE, "cx", &id)), &plain)
}

/// The `content.xml` of a chart object, and the ranges of the sheets it reads.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Object {
    pub xml: String,
    pub ranges: Vec<String>,
    /// Its `styles.xml`, if it has one.
    pub styles: String,
    /// It is one of Office 2016 that does not fit: only the usual one it looks like goes.
    pub lessened: bool,
}

/// What is left to read of the charts of a file.
#[derive(Debug)]
pub(crate) struct Budget {
    charts: usize,
    bytes: usize,
    /// What may still be kept of them as they were.
    kept: usize,
    /// What may still come out of them.
    made: usize,
    /// The same of those that come from ODF, with a copy of their cells and without it.
    room: usize,
    without: usize,
    /// Whether the last one did not fit.
    missed: bool,
    /// The last one, as many frames may show the same: where it was, at what size and what came out.
    last_part: Option<(String, Part)>,
    last_object: Option<(String, (f64, f64), Object)>,
}
impl Default for Budget {
    fn default() -> Self {
        Budget { charts: MAX_CHARTS, bytes: MAX_XML, kept: MAX_KEPT, made: MAX_MADE, room: MAX_ROOM, without: MAX_WITHOUT, missed: false, last_part: None, last_object: None }
    }
}
impl Budget {
    /// That of a file of Office, on its way to ODF.
    pub fn of_office() -> Budget {
        Budget { bytes: MAX_OFFICE, ..Default::default() }
    }
    /// Whether another chart of `n` bytes fits.
    fn takes(&mut self, n: usize) -> bool {
        if self.charts == 0 || n > MAX_CHART_XML || n > self.bytes {
            return false;
        }
        self.charts -= 1;
        self.bytes -= n;
        true
    }
    /// The chart part of an ODF chart. `None` if it is not one, or if it does not fit.
    pub fn to_ooxml(&mut self, doc: &Node, data: Data) -> Option<Part> {
        // Without room, one with data of its own has nowhere to take it from.
        let mut p = if self.room == 0 && data == Data::Own { None } else { read::within(doc, data, &mut self.room) };
        // One this long would not be read to save it. There has to be room for how it was, too.
        let mut long = false;
        if p.as_ref().is_some_and(|p| p.xml.len() > MAX_CHART_XML - (1 << 20)) {
            p = read::within(doc, data, &mut 0).filter(|_| data != Data::Own);
            long = p.is_none();
        }
        let p = p.and_then(|p| {
            if self.room > 0 {
                self.room = self.room.saturating_sub(p.len()).max(1);
            } else {
                self.without = self.without.checked_sub(p.len())?;
            }
            Some(p)
        });
        self.missed = p.is_none() && (self.room == 0 || long);
        p
    }
    /// Whether the last chart was not read because of the ones before it.
    pub fn missed(&mut self) -> bool {
        std::mem::take(&mut self.missed)
    }
    /// The part of the chart at `path`, that `make` makes if it is not the last one.
    pub fn part(&mut self, path: &str, make: impl FnOnce(&mut Budget) -> Option<Part>) -> Option<Part> {
        let last = self.last_part.take().filter(|l| l.0 == path);
        // Those that are other ones have the limit of what is read; a copy costs nothing to ask for.
        if last.as_ref().is_some_and(|(_, p)| !self.again(p.len())) {
            self.last_part = last;
            return None;
        }
        let p = match last {
            Some(l) => l.1,
            None => make(self)?,
        };
        self.last_part = Some((path.into(), p.clone()));
        Some(p)
    }
    /// The same with an object drawn at `size`.
    pub fn drawn(&mut self, path: &str, size: (f64, f64), make: impl FnOnce(&mut Budget) -> Option<Object>) -> Option<Object> {
        let last = self.last_object.take().filter(|l| l.0 == path && l.1 == size);
        if last.as_ref().is_some_and(|(_, _, o)| !self.again(o.xml.len() + o.styles.len())) {
            self.last_object = last;
            return None;
        }
        let o = match last {
            Some(l) => l.2,
            None => make(self)?,
        };
        self.last_object = Some((path.into(), size, o.clone()));
        Some(o)
    }
    /// Whether one more of a chart of `n` bytes that was already made fits.
    fn again(&mut self, n: usize) -> bool {
        let (Some(charts), Some(left)) = (self.charts.checked_sub(1), self.made.checked_sub(n)) else { return false };
        (self.charts, self.made) = (charts, left);
        true
    }
    /// The XML of a chart part or object, if it fits.
    pub fn read(&mut self, b: &[u8]) -> Option<Node> {
        if !self.takes(b.len()) {
            self.missed = memchr::memmem::find(b, b"<office:chart").is_some();
            return None;
        }
        Node::read_chart(b).ok()
    }
    /// The subdocument of an embedded object of an ODF package, by its `xlink:href`, and how it was
    /// if it is a chart.
    pub fn object(&mut self, q: &mut Package, href: &str) -> Option<(Node, Option<Original>)> {
        let path = content_path(href, |p| q.exists(p))?;
        let b = q.part(&path).ok()?;
        let n = self.read(&b)?;
        let was = self.original(&n, &b, &path, &mut |p, most| q.start(p, most));
        Some((n, was))
    }
    /// How the chart of a `content.xml` was. Of its styles no more is read than what can be kept: many
    /// frames may have the same object, with huge ones.
    pub fn original(&mut self, n: &Node, content: &[u8], path: &str, start: &mut dyn FnMut(&str, usize) -> Option<Vec<u8>>) -> Option<Original> {
        if !is_chart(n) || content.len() > self.kept {
            return None;
        }
        // All that is read counts, of use or not.
        let mut read = content.len();
        let o = Original::at(content, path, &mut |p, most| start(p, most).inspect(|b| read += b.len()));
        let left = self.kept.checked_sub(read);
        self.kept = left.unwrap_or(0);
        o.filter(|_| left.is_some())
    }
}

/// Whether what a `content.xml` begins with is that of a chart.
pub(crate) fn begins(head: &[u8]) -> bool {
    [&b"<office:chart"[..], b"style:family=\"chart\""].iter().any(|k| memchr::memmem::find(head, k).is_some())
}
/// The `content.xml` that an `xlink:href` points to, inside the package.
pub(crate) fn content_path(href: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let h = href.trim().trim_start_matches("./").trim_end_matches('/');
    if h.is_empty() || h.contains("://") || h.starts_with('/') || h.split('/').any(|p| p == "..") {
        return None;
    }
    let plain = format!("{h}/content.xml");
    if exists(&plain) {
        return Some(plain);
    }
    let decoded = format!("{}/content.xml", unquote(h));
    exists(&decoded).then_some(decoded)
}

/// Undoes the `%20` of an address.
fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(x), Some(y)) => {
                o.push((x * 16 + y) as u8);
                i += 3;
            }
            (c, ..) => {
                o.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// Whether the `content.xml` of an object is a chart (and not, for example, a formula).
pub(crate) fn is_chart(doc: &Node) -> bool {
    doc.path(&["body", "chart", "chart"]).is_some()
}

/// What a part is, if it is a chart of those that Office added in 2016.
pub(crate) fn modern(part: &str) -> Option<ooxml::chart::Modern> {
    let head = part.get(..part.find("chartSpace")? + 2_000).unwrap_or(part);
    if !head.contains(ooxml::chart::modern::NAMESPACE) {
        return None;
    }
    let n = Node::read_chart(part.as_bytes()).ok().filter(ooxml::chart::modern::is_modern)?;
    ooxml::chart::read(&n, &Default::default()).modern
}

/// What a surface is, in an attribute: whether it is only its lines, from where it is seen and the
/// colours of its bands.
fn surface_said(q: &ooxml::chart::Group) -> String {
    let wire = q.kind == ooxml::chart::Kind::Surface { wire: true };
    let bands: String = q.bands.iter().map(|(i, c)| format!(";{i};{c:06x}")).collect();
    format!("{};{};{}{bands}", wire as u8, q.tilt.unwrap_or(15.), q.angle)
}
/// Leaves the lines of a chart as that surface.
fn surface_heard(g: &mut ooxml::chart::Chart, said: &str) -> Option<()> {
    let v: Vec<&str> = said.split(';').take(403).collect();
    let [wire, tilt, angle, bands @ ..] = &v[..] else { return None };
    let degrees = |s: &str, most: f32| s.parse::<f32>().ok().filter(|v| (0. ..=most).contains(v));
    let (tilt, angle) = (degrees(tilt, 90.)?, degrees(angle, 360.)?);
    let [q] = &mut g.groups[..] else { return None };
    if q.kind != ooxml::chart::Kind::Lines {
        return None;
    }
    (q.kind, q.tilt, q.angle) = (ooxml::chart::Kind::Surface { wire: *wire == "1" }, Some(tilt), angle);
    q.bands = bands.chunks(2).filter_map(|b| Some((b[0].parse().ok().filter(|i| *i < 1000)?, u32::from_str_radix(b.get(1)?, 16).ok()? & 0xFF_FFFF))).collect();
    Some(())
}

/// Kinds of chart that both formats have.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Bar,
    Line,
    Area,
    Pie,
    Ring,
    Scatter,
    Bubble,
    Radar,
    FilledRadar,
    Stock,
}
impl Kind {
    /// Drawn with a line, so the colour of the series is the one of the line.
    fn is_line(self) -> bool {
        matches!(self, Kind::Line | Kind::Scatter | Kind::Radar | Kind::Stock)
    }
    fn is_round(self) -> bool {
        matches!(self, Kind::Pie | Kind::Ring)
    }
    /// With numbers on both axes.
    fn is_xy(self) -> bool {
        matches!(self, Kind::Scatter | Kind::Bubble)
    }
}

/// Those of the series that do not say theirs, in the order they are drawn.
const AUTOMATIC: [&str; 9] = ["diamond", "square", "arrow-up", "x", "asterisk", "circle", "plus", "circle", "horizontal-bar"];
/// Names of the same thing in ODF and in DrawingML.
const SYMBOLS: &[(&str, &str)] = &[
    ("square", "square"),
    ("diamond", "diamond"),
    ("arrow-up", "triangle"),
    ("circle", "circle"),
    ("x", "x"),
    ("asterisk", "star"),
    ("plus", "plus"),
    ("horizontal-bar", "dash"),
    // Without an equivalent: the closest one.
    ("arrow-down", "triangle"),
    ("arrow-left", "triangle"),
    ("arrow-right", "triangle"),
    ("bow-tie", "x"),
    ("hourglass", "x"),
    ("star", "star"),
    ("vertical-bar", "plus"),
    ("circle", "dot"),
];
const TRENDS: &[(&str, &str)] = &[
    ("linear", "linear"),
    ("logarithmic", "log"),
    ("exponential", "exp"),
    ("power", "power"),
    ("polynomial", "poly"),
    ("moving-average", "movingAvg"),
];
const BLANKS: &[(&str, &str)] = &[("leave-gap", "gap"), ("use-zero", "zero"), ("ignore", "span")];
fn to_right(t: &[(&str, &'static str)], k: &str) -> Option<&'static str> {
    t.iter().find(|x| x.0 == k).map(|x| x.1)
}
fn to_left(t: &[(&'static str, &str)], k: &str) -> Option<&'static str> {
    t.iter().find(|x| x.1 == k).map(|x| x.0)
}

/// A number as XML writes it, without an exponent or a trailing `.0`.
fn number(v: f64) -> String {
    format!("{v}")
}
/// `chart:minimum`, `c:max`…: only finite numbers.
fn finite(s: Option<&str>) -> Option<f64> {
    s?.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Mark of what only ODF has, for the way back: `uri` of an extension of the chart part.
const URI: &str = "urn:rustyoffice:odf";

/// Name of the workbook with the data of the `n`-th chart of a document, beside the `charts` folder.
pub(crate) fn book_name(n: usize) -> String {
    format!("Microsoft_Excel_Sheet{n}.xlsx")
}
/// Relationships of the chart part, which look for that workbook.
pub(crate) fn book_rels(book: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/package\" Target=\"../embeddings/{book}\"/></Relationships>")
}
fn link_rels(target: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{}\" Target=\"{}\" TargetMode=\"External\"/></Relationships>", ooxml::chart::link::KIND, ooxml::tree::escape(target))
}
/// Content type of those workbooks.
pub(crate) const BOOK_TYPE: &str = "<Default Extension=\"xlsx\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\"/>";

/// Manifest entries of a chart object.
pub(crate) fn manifest(folder: &str, styles: bool) -> String {
    let more = if styles { format!("<manifest:file-entry manifest:full-path=\"{folder}/styles.xml\" manifest:media-type=\"text/xml\"/>") } else { String::new() };
    format!("<manifest:file-entry manifest:full-path=\"{folder}/\" manifest:version=\"1.3\" manifest:media-type=\"{MEDIA_TYPE}\"/><manifest:file-entry manifest:full-path=\"{folder}/content.xml\" manifest:media-type=\"text/xml\"/>{more}")
}
