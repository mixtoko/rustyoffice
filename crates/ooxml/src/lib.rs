//! Common base: OOXML ZIP package, relationships, XML, theme, number formats and charts.
mod allowance;
pub use allowance::Allowance;
pub mod fast_hash;
pub mod key;
pub mod light_sort;
mod linked;
pub mod listed;
pub mod image_map;
pub mod ink;
pub mod named_section;
pub mod note_signs;
pub mod odf_lines;
pub mod odf_tabs;
pub mod tree;
pub mod parts;
pub mod format;
pub mod format_local;
pub mod cell_pictures;
pub mod css;
pub mod chart;
pub mod shade;
pub mod shapes;
pub mod shown_dates;
pub mod smartart;
pub mod stand_in;
pub mod symbol_fonts;
pub mod theme;
pub mod paper;
pub mod header_pictures;
pub mod form_controls;
pub mod sheet_objects;
pub mod signature_line;
pub mod outside;
pub mod vml;
pub mod widths;
pub mod shared_parts;
pub mod periods;
pub mod picture;
pub mod properties;
pub mod protection;
pub mod regional;
pub mod word_art;
pub mod toc_entry;
pub mod word_fields;
pub mod bibliography;
pub mod condition;
pub mod connector;
pub mod contour;
pub mod custom;
pub mod dash;
pub mod decorative;
pub mod table_styles;
mod pack;
pub use pack::{Packed, Packer};
/// Apart, so that it is built for speed; the rest of this is built for size.
pub use ::xml;
pub use xml::Error;
pub mod text_changes;
pub mod lengths;
pub mod letter_fx;
pub mod letter_sizes;
pub mod text_edit;
mod text_language;
pub mod remarks;
pub mod when;
pub mod word_ends;
mod words;
pub mod diagram;
pub mod digits;
pub mod dos;
pub mod drawing_scale;
pub mod embedded;
pub mod font_features;
pub mod font_table;
pub mod groups;
pub mod link;
pub mod math_run;
pub mod private;
pub mod recent;
pub mod ruby;
pub mod salvage;
pub mod untyped;
pub use text_language::{in_text_language, set_text_language, text_language};
pub use words::{body_levels, numbered, set_words, title_line, word};

use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, Write};
use std::path::Path;
use std::sync::Arc;
use xml::{Node, Reader, TOO_LARGE_MARK};

/// The functions newer than an XLS, that names them with `_xlfn.`, which an XLSX saves without it. Some
/// programs leave it in the XLSX too, and there others do not know them so.
const NEEDLESS_PREFIX: [&str; 15] = [
    "IFERROR", "COUNTIFS", "SUMIFS", "AVERAGEIF", "AVERAGEIFS", "CUBEKPIMEMBER", "CUBEMEMBER", "CUBEMEMBERPROPERTY", "CUBERANKEDMEMBER", "CUBESET", "CUBESETCOUNT", "CUBEVALUE",
    "NETWORKDAYS.INTL", "WORKDAY.INTL", "ISO.CEILING",
];
/// The name of one of those functions without the prefix it should not have in an XLSX.
pub fn without_needless_prefix(name: &str) -> Option<&str> {
    let n = name.get(..6).filter(|p| p.eq_ignore_ascii_case("_xlfn.")).and(name.get(6..))?;
    NEEDLESS_PREFIX.iter().any(|x| x.eq_ignore_ascii_case(n)).then_some(n)
}

const MAX_PART: u64 = 512 << 20;
pub const MAX_TOTAL: u64 = 1 << 30;
/// Cells of all the sheets of a workbook, those of equal rows too: 45 whole columns. They take 16
/// bytes each, whatever the file takes. Whoever makes cells stops here, so that what is open can
/// always be saved and opened again. Fewer in debug builds and in the fuzzer, where they take minutes.
pub const MAX_CELLS: u64 = if cfg!(debug_assertions) { 6_000_000 } else { 48 << 20 };

// All that has been decompressed, of use or not.
#[cfg(test)]
thread_local!(static READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) });

struct Limited<'a, R> {
    r: R,
    remaining: u64,
    /// What is left for the whole file.
    total: &'a mut u64,
    /// And for other files too, with the last byte read.
    shared: Option<(&'a Allowance, u8)>,
}
impl<R: Read> Read for Limited<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.r.read(b)?;
        #[cfg(test)]
        READ.set(READ.get() + n as u64);
        self.remaining = self
            .remaining
            .checked_sub(n as u64)
            .ok_or_else(|| std::io::Error::other(TOO_LARGE_MARK))?;
        *self.total = self.total.checked_sub(n as u64).ok_or_else(|| std::io::Error::other(TOO_LARGE_MARK))?;
        if let Some((a, last)) = &mut self.shared {
            if !a.take_marks(n as u64, allowance::marks(&b[..n], last)) {
                return Err(std::io::Error::other(TOO_LARGE_MARK));
            }
        }
        Ok(n)
    }
}

/// What may still be read of the parts that hold the rows of a workbook. Their size says nothing: a
/// million rows take a gigabyte, that compressed is a few megabytes, and so does a file made to fill the
/// memory. So what is counted is what is not cells: each tag brings with it the bytes that one takes in the
/// longest cell, up to what all the cells there can be may take, and there is a gigabyte more for all of them.
/// Whoever keeps cells or texts has to count them ([`MAX_CELLS`]).
struct Fuel {
    bytes: u64,
    cells: u64,
    tags: u64,
}
/// Bytes that each tag brings with it, those of a cell, one with another, and its tags.
const TAG: u64 = 48;
const TAGS: u64 = 6;
const CELL: u64 = 192;
impl Default for Fuel {
    fn default() -> Self {
        Fuel { bytes: MAX_TOTAL, cells: MAX_CELLS * CELL, tags: MAX_CELLS * TAGS }
    }
}
impl Fuel {
    /// Counts what has been read; `false` if it is too much.
    fn take(&mut self, b: &[u8]) -> bool {
        let tags = (memchr::memchr_iter(b'<', b).count() as u64).min(self.tags);
        self.tags -= tags;
        let brought = (tags * TAG).min(b.len() as u64).min(self.cells);
        self.cells -= brought;
        let left = self.bytes.checked_sub(b.len() as u64 - brought);
        self.bytes = left.unwrap_or(0);
        left.is_some()
    }
}
struct Fueled<'a, R> {
    r: R,
    fuel: &'a mut Fuel,
}
impl<R: Read> Read for Fueled<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let n = self.r.read(b)?;
        #[cfg(test)]
        READ.set(READ.get() + n as u64);
        if self.fuel.take(&b[..n]) { Ok(n) } else { Err(std::io::Error::other(TOO_LARGE_MARK)) }
    }
}
/// Parts with the rows of a workbook, by their name in the index.
fn has_rows(k: &str) -> bool {
    k == "content.xml" || k == "xl/sharedstrings.xml" || k.starts_with("xl/worksheets/") && !k.starts_with("xl/worksheets/_rels/")
}

#[derive(Debug, Clone)]
pub struct Relationship {
    /// Last segment of the type: `image`, `worksheet`, `hyperlink`...
    pub kind: String,
    /// Path inside the package, or the address if it is external.
    pub target: String,
    pub external: bool,
}
/// By Id: a damaged file may have several of a kind, and each look at them has to find the same one.
pub type Relationships = std::collections::BTreeMap<String, Relationship>;

/// Where a package is read from: one kind for all, so that the code that reads them is there once.
pub trait Font: Read + Seek + Send {}
impl<T: Read + Seek + Send> Font for T {}
/// A ZIP file read from anywhere.
pub type Archive<'a> = zip::ZipArchive<Box<dyn Font + 'a>>;
/// The ZIP file in `b`.
pub fn archive(b: &[u8]) -> zip::result::ZipResult<Archive<'_>> {
    zip::ZipArchive::new(Box::new(Cursor::new(b)))
}

/// The size a part says it has, unless it cannot be: deflating makes nothing more than 1,032 times
/// smaller. In a damaged file what there is gets read, and never more than any other part.
fn believed(says: u64, compressed: u64) -> u64 {
    says.min(compressed.saturating_mul(1040).saturating_add(1024))
}

/// Changed or new parts: name as written and content; with no content, deleted.
pub type Changes = std::collections::BTreeMap<String, (String, Option<Arc<Vec<u8>>>)>;

/// The `w:compatSetting` of a new DOCX: without them Word opens it in compatibility mode, as one of
/// Word 2007, and the text is laid out by the rules of then.
pub const WORD_NOW: &str = "<w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/>\
<w:compatSetting w:name=\"overrideTableStyleFontSizeAndJustification\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"1\"/>\
<w:compatSetting w:name=\"enableOpenTypeFeatures\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"1\"/>\
<w:compatSetting w:name=\"doNotFlipMirrorIndents\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"1\"/>\
<w:compatSetting w:name=\"differentiateMultirowTableHeaders\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"1\"/>";

/// In the settings (`w:compatSetting`) of a DOCX that is only for this program, made from a file that
/// can have notes and comments anywhere: they are where they were. `document::edit::for_word` moves
/// them for the DOCX that go out.
pub const NOTES_ANYWHERE: &str = "notesAnywhere";

/// Counts the times that a list (of sheets, of slides) goes back to a part that it already had. Only
/// damaged files do, and each time takes the memory of a whole sheet or slide: a few KB of list
/// must not take gigabytes.
#[derive(Debug, Default)]
pub struct Repeats {
    seen: std::collections::HashSet<String>,
    times: usize,
}
impl Repeats {
    /// How many are read all the same.
    pub const MAX: usize = 20;

    /// Whether `part`, the next one of the list, is one repetition too many.
    pub fn too_many(&mut self, part: &str) -> bool {
        let repeated = !self.seen.insert(normal(part));
        self.times += usize::from(repeated);
        repeated && self.times > Self::MAX
    }
}

/// Not all of it could be read: what closes more than it opens ends before its end.
pub const CUT: &str = "El archivo está dañado y le falta contenido: solo se muestra lo que se ha podido leer.";

/// See [`Package::write_filling`]: the name of a part and what it has.
pub type Fill<'a> = &'a mut dyn FnMut(&str, &[u8]) -> Option<Result<Packed, Error>>;

pub struct Package {
    zip: Option<Archive<'static>>,
    /// The file, if it is in memory: another package can be made on it.
    file: Option<Arc<Vec<u8>>>,
    index: HashMap<String, usize>,
    max_part: u64,
    remaining: u64,
    /// The same of the parts with rows, all together.
    fuel: Fuel,
    /// The workbook has been read whole, and its rows are no longer than this.
    max_rows: u64,
    pub changes: Changes,
    /// Where the document is and who wrote it, for the fields that say it. The author is read
    /// from the properties the first time it is needed.
    pub path: Option<Arc<str>>,
    pub author: Option<String>,
    /// Its table of fonts once read, and the mark of the part it came from.
    fonts: Option<(u64, Arc<font_table::FontTable>)>,
    /// The pictures put in since it began to be edited.
    recent: Option<recent::Recent>,
    /// The last relationships read, by their file and what it had been changed to: those of a
    /// document are asked for with every letter typed.
    last_rels: Option<(String, Option<Arc<Vec<u8>>>, Relationships)>,
    /// A part read with `xml` closes more than it opens: what follows has not been read.
    pub cut: bool,
    /// It is read to write another file, and nobody will see it in a window: what only a window shows is not made.
    pub unseen: bool,
    /// See [`outside`].
    linked: outside::Linked,
    allowance: Option<Arc<Allowance>>,
    /// See `note`.
    noted: HashMap<String, u8>,
}

impl Package {
    pub fn open(p: &Path) -> Result<Package, Error> {
        let f = File::open(p).map_err(|e| {
            Error::Io(match e.kind() {
                std::io::ErrorKind::NotFound => "no existe".into(),
                std::io::ErrorKind::PermissionDenied => "no tienes permiso".into(),
                _ => e.to_string(),
            })
        })?;
        Self::from_reader(Box::new(BufReader::new(f)))
    }
    /// On an in-memory copy: it does not depend on what happens to the file afterwards.
    pub fn from_bytes(b: Vec<u8>) -> Result<Package, Error> {
        Self::from_shared(Arc::new(b))
    }
    pub fn from_shared(b: Arc<Vec<u8>>) -> Result<Package, Error> {
        struct B(Arc<Vec<u8>>);
        impl AsRef<[u8]> for B {
            fn as_ref(&self) -> &[u8] {
                &self.0
            }
        }
        let mut q = Self::from_reader(Box::new(Cursor::new(B(b.clone()))))?;
        q.file = Some(b);
        Ok(q)
    }
    /// Another one that says the same, to be written in another thread while this one goes on
    /// changing. Nothing is copied: they share the file and the parts that have changed. `None` if
    /// the file is not in memory.
    pub fn fork(&self) -> Option<Package> {
        let mut q = match (&self.zip, &self.file) {
            (None, _) => Package::new(&[]),
            (Some(_), Some(b)) => Self::from_shared(b.clone()).ok()?,
            _ => return None,
        };
        q.changes.clone_from(&self.changes);
        q.max_part = self.max_part;
        q.max_rows = self.max_rows;
        q.path.clone_from(&self.path);
        q.author.clone_from(&self.author);
        q.linked.clone_from(&self.linked);
        q.allowance.clone_from(&self.allowance);
        q.refresh();
        Some(q)
    }
    /// New document, made only of in-memory parts.
    pub fn new(parts: &[(&str, &str)]) -> Package {
        let mut q = Package { zip: None, file: None, index: HashMap::new(), max_part: MAX_PART, remaining: u64::MAX, fuel: Fuel::default(), max_rows: 0, changes: Default::default(), path: None, author: None, fonts: None, recent: None, last_rels: None, cut: false, unseen: false, linked: Default::default(), allowance: None, noted: HashMap::new() };
        parts.iter().for_each(|(n, b)| q.set(n, b.as_bytes().to_vec()));
        q
    }
    fn from_reader(mut f: Box<dyn Font>) -> Result<Package, Error> {
        let mut m = [0u8; 8];
        let n = f.read(&mut m).map_err(|e| Error::Io(e.to_string()))?;
        if n == 8 && m == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
            return Err(Error::Protected);
        }
        f.rewind().map_err(|e| Error::Io(e.to_string()))?;
        let mut zip = zip::ZipArchive::new(f)
            .map_err(|_| Error::Corrupt("no es un documento de Office".into()))?;
        let mut index = HashMap::new();
        let (mut total, mut rows) = (0u64, 0u64);
        for i in 0..zip.len() {
            let e = zip.by_index_raw(i).map_err(|e| Error::Corrupt(e.to_string()))?;
            if e.encrypted() {
                return Err(Error::Protected);
            }
            let size = believed(e.size(), e.compressed_size());
            let name = e.name().ok().map(|n| normal(&n));
            // Those are counted as they are read.
            if name.as_deref().is_some_and(has_rows) {
                rows = rows.saturating_add(size.min(MAX_PART));
            } else {
                total = total.saturating_add(size);
            }
            if let Some(n) = name {
                index.insert(n, i);
            }
        }
        if total > MAX_TOTAL {
            return Err(Error::Large);
        }
        total = total.saturating_add(rows).min(MAX_TOTAL);
        // Each part may be read once, or a few times more: many sheets pointing at the same part do not get through.
        Ok(Package { zip: Some(zip), file: None, index, max_part: MAX_PART, remaining: total * 2 + (16 << 20), fuel: Fuel::default(), max_rows: 0, changes: Default::default(), path: None, author: None, fonts: None, recent: None, last_rels: None, cut: false, unseen: false, linked: Default::default(), allowance: None, noted: HashMap::new() })
    }

    pub fn exists(&self, n: &str) -> bool {
        match self.changes.get(&normal(n)) {
            Some(c) => c.1.is_some(),
            None => self.index.contains_key(&normal(n)),
        }
    }
    pub fn set(&mut self, n: &str, b: Vec<u8>) {
        self.set_shared(n, Arc::new(b));
    }
    /// The same without a copy.
    pub fn set_shared(&mut self, n: &str, b: Arc<Vec<u8>>) {
        let k = normal(n);
        if let Some(r) = &mut self.recent {
            r.note(&k, b.len());
        }
        self.changes.insert(k, (n.trim_start_matches('/').into(), Some(b)));
    }
    /// Bytes of all its parts, as they are counted when it is opened: more than `MAX_TOTAL` is not.
    pub fn weight(&mut self) -> u64 {
        let made: u64 = self.changes.values().filter_map(|c| c.1.as_ref()).map(|b| b.len() as u64).sum();
        let old: Vec<usize> = self.index.iter().filter(|(n, _)| !self.changes.contains_key(*n)).map(|x| *x.1).collect();
        let Some(z) = &mut self.zip else { return made };
        old.into_iter().filter_map(|i| z.by_index_raw(i).ok().map(|e| believed(e.size(), e.compressed_size()))).fold(made, u64::saturating_add)
    }
    /// Something found out by reading a part as it is in the file, not to read it again only for that.
    /// While it is changed to something else it is neither noted nor told.
    pub fn note(&mut self, n: &str, what: u8) {
        let k = normal(n);
        if !self.changes.contains_key(&k) {
            self.noted.insert(k, what);
        }
    }
    pub fn noted(&self, n: &str) -> Option<u8> {
        let k = normal(n);
        self.noted.get(&k).copied().filter(|_| !self.changes.contains_key(&k))
    }
    pub fn delete(&mut self, n: &str) {
        self.changes.insert(normal(n), (n.into(), None));
    }
    /// Allows reading the whole package again: every edit rereads parts.
    pub fn refresh(&mut self) {
        self.remaining = MAX_TOTAL * 2;
    }
    /// Writes the package: whatever did not change is copied as is, without recompressing.
    pub fn write(&mut self) -> Result<Vec<u8>, Error> {
        self.write_filling(&mut |_, _| None)
    }
    /// The same, where `fill` may give another content for each part that has changed: one so long that
    /// it is made as it is written.
    pub fn write_filling(&mut self, fill: Fill) -> Result<Vec<u8>, Error> {
        let bad = |e: &dyn fmt::Display| Error::Io(e.to_string());
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(false);
        let mut put = |z: &mut zip::ZipWriter<Cursor<Vec<u8>>>, n: &str, b: &[u8], op: zip::write::SimpleFileOptions| -> Result<(), Error> {
            let bad = |e: zip::result::ZipError| Error::Io(e.to_string());
            let made = fill(n, b).transpose()?;
            let b = match &made {
                Some(Packed::Zip(a)) => return z.raw_copy_file(archive(a).map_err(bad)?.by_index_raw(0).map_err(bad)?).map_err(bad),
                Some(Packed::Text(b)) => b,
                None => b,
            };
            put_part(z, n, b, op).map_err(bad)
        };
        fn put_part(z: &mut zip::ZipWriter<Cursor<Vec<u8>>>, n: &str, b: &[u8], op: zip::write::SimpleFileOptions) -> zip::result::ZipResult<()> {
            if pack::is_compressed(b) {
                z.start_file(n, op.compression_method(zip::CompressionMethod::Stored))?;
                return Ok(z.write_all(b)?);
            }
            // Big parts are compressed by several threads and copied in.
            if let Some(a) = Some(b).filter(|b| b.len() >= pack::LARGE).and_then(|b| pack::single(n, b)) {
                return z.raw_copy_file(archive(&a)?.by_index_raw(0)?);
            }
            z.start_file(n, op)?;
            Ok(z.write_all(b)?)
        }
        let mut written = std::collections::HashSet::new();
        if let Some(a) = &mut self.zip {
            for i in 0..a.len() {
                let e = a.by_index_raw(i).map_err(|e| bad(&e))?;
                let k = e.name().map(|n| normal(&n)).unwrap_or_default();
                match self.changes.get(&k) {
                    None => z.raw_copy_file(e).map_err(|e| bad(&e))?,
                    Some((_, None)) => {}
                    Some((_, Some(b))) => {
                        let n = e.name().map(|n| n.to_string()).unwrap_or_default();
                        drop(e);
                        // A name repeated in the ZIP is written only once.
                        if written.insert(k) {
                            put(&mut z, &n, b, op)?;
                        }
                    }
                }
            }
        }
        // `[Content_Types].xml` starts with a character that sorts before letters.
        for (k, (n, b)) in &self.changes {
            if let Some(b) = b.as_ref().filter(|_| !written.contains(k) && !self.index.contains_key(k)) {
                put(&mut z, n, b, op)?;
            }
        }
        Ok(z.finish().map_err(|e| bad(&e))?.into_inner())
    }

    /// No more than this is read from now on, all the parts together.
    pub fn limit(&mut self, bytes: u64) {
        self.remaining = self.remaining.min(bytes);
    }
    /// What may still be read.
    pub(crate) fn left(&self) -> u64 {
        self.remaining
    }
    /// Parts bigger than this are not read.
    pub fn limit_parts(&mut self, bytes: u64) {
        self.max_part = self.max_part.min(bytes);
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let removed = |k: &String| self.changes.get(k).is_some_and(|c| c.1.is_none());
        let new_items = self.changes.iter().filter(|(k, c)| c.1.is_some() && !self.index.contains_key(*k)).map(|(k, _)| k);
        self.index.keys().filter(move |k| !removed(k)).chain(new_items).map(|s| s.as_str())
    }

    pub fn with_part<T>(
        &mut self,
        n: &str,
        f: impl FnOnce(&mut dyn Read) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if let Some((_, b)) = self.changes.get(&normal(n)) {
            let b = b.as_ref().ok_or_else(|| Error::Corrupt(format!("falta {n}")))?;
            return f(&mut &b[..]);
        }
        let i = *self
            .index
            .get(&normal(n))
            .ok_or_else(|| Error::Corrupt(format!("falta {n}")))?;
        let shared = self.allowance.as_deref().map(|a| (a, 0));
        let zip = self.zip.as_mut().ok_or_else(|| Error::Corrupt(format!("falta {n}")))?;
        let e = zip.by_index(i).map_err(|e| Error::Corrupt(e.to_string()))?;
        if self.max_rows > self.max_part && has_rows(&normal(n)) {
            return f(&mut Limited { r: e, remaining: self.max_rows, total: &mut self.max_rows.clone(), shared });
        }
        if believed(e.size(), e.compressed_size()) > self.max_part {
            return Err(Error::Large);
        }
        f(&mut Limited { r: e, remaining: self.max_part, total: &mut self.remaining, shared })
    }
    /// The same for a part with rows, which `f` goes over without keeping its text: how long it is has no
    /// limit of its own, but the one that all of them have for what is not cells.
    pub fn with_rows<T>(&mut self, n: &str, f: impl FnOnce(&mut dyn Read) -> Result<T, Error>) -> Result<T, Error> {
        let k = normal(n);
        let Some(i) = self.index.get(&k).copied().filter(|_| has_rows(&k) && !self.changes.contains_key(&k)) else { return self.with_part(n, f) };
        let zip = self.zip.as_mut().ok_or_else(|| Error::Corrupt(format!("falta {n}")))?;
        let e = zip.by_index(i).map_err(|e| Error::Corrupt(e.to_string()))?;
        f(&mut Fueled { r: e, fuel: &mut self.fuel })
    }
    /// Its rows are going to be read from the beginning again.
    pub fn rows_again(&mut self) {
        self.fuel = Fuel::default();
    }
    /// All its rows have been read, here or in another package with the same file: from now on a part
    /// with rows may be read whole, up to these bytes.
    pub fn rows_known(&mut self, bytes: u64) {
        self.max_rows = self.max_rows.max(bytes);
    }

    /// Checksum and size of a part, without decompressing it: to tell whether two are the same.
    pub fn fingerprint(&mut self, n: &str) -> Option<u64> {
        let k = normal(n);
        let (crc, len) = match self.changes.get(&k) {
            Some((_, b)) => {
                let b = b.as_ref()?;
                return Some(fingerprint(b));
            }
            None => {
                let i = *self.index.get(&k)?;
                let e = self.zip.as_mut()?.by_index_raw(i).ok()?;
                (e.crc32(), e.size())
            }
        };
        Some((crc as u64) << 32 | (len & 0xFFFF_FFFF))
    }

    /// Its first bytes, without reading the rest.
    pub fn head(&mut self, n: &str, len: u64) -> Result<Vec<u8>, Error> {
        self.with_part(n, |r| {
            let mut v = Vec::new();
            r.take(len).read_to_end(&mut v).map_err(Error::from_io)?;
            Ok(v)
        })
    }
    pub fn part(&mut self, n: &str) -> Result<Vec<u8>, Error> {
        self.with_part(n, |r| {
            let mut v = Vec::new();
            r.read_to_end(&mut v).map_err(Error::from_io)?;
            Ok(v)
        })
    }

    /// A part as it is in the file, whatever it has been changed to.
    pub fn original(&mut self, n: &str) -> Result<Vec<u8>, Error> {
        let k = normal(n);
        let changed = self.changes.remove(&k);
        let b = self.part(n);
        if let Some(c) = changed {
            self.changes.insert(k, c);
        }
        b
    }
    /// What it has been changed to, if it has.
    pub fn changed(&self, n: &str) -> Option<Arc<Vec<u8>>> {
        self.changes.get(&normal(n))?.1.clone()
    }
    /// The same without a copy, if it has been changed.
    pub fn shared(&mut self, n: &str) -> Result<Arc<Vec<u8>>, Error> {
        if let Some((_, Some(b))) = self.changes.get(&normal(n)) {
            return Ok(b.clone());
        }
        self.part(n).map(Arc::new)
    }

    /// The first `most` bytes of a part, which may have more: none if it is not there.
    pub fn start(&mut self, n: &str, most: usize) -> Option<Vec<u8>> {
        let mut v = vec![];
        if !self.exists(n) {
            return Some(v);
        }
        self.with_part(n, |r| r.take(most as u64).read_to_end(&mut v).map_err(Error::from_io)).ok().map(|_| v)
    }
    /// Whether a part says that it has at most `most` bytes.
    pub(crate) fn fits(&mut self, n: &str, most: u64) -> bool {
        let i = self.index.get(&normal(n)).copied();
        i.zip(self.zip.as_mut()).and_then(|(i, z)| z.by_index_raw(i).ok()).is_some_and(|e| e.size() <= most)
    }
    /// A part of at most `most` bytes. All that is read is taken from `left`, of use or not.
    pub fn small_part(&mut self, n: &str, most: usize, left: &mut usize) -> Option<Vec<u8>> {
        let most = most.min(*left);
        let mut v = vec![];
        let read = self.with_part(n, |r| r.take(most as u64 + 1).read_to_end(&mut v).map_err(Error::from_io));
        *left -= v.len().min(*left);
        (read.is_ok() && v.len() <= most).then_some(v)
    }

    pub fn xml(&mut self, n: &str) -> Result<Node, Error> {
        self.tree(n, false)
    }
    /// The part of a chart, with its points together, as `chart::read` takes them.
    pub fn chart(&mut self, n: &str) -> Result<Node, Error> {
        self.tree(n, true)
    }
    fn tree(&mut self, n: &str, chart: bool) -> Result<Node, Error> {
        let (n, whole) = self.with_part(n, |r| {
            let mut l = Reader::new(r)?;
            if chart {
                l.join_points();
            }
            loop {
                match l.next()? {
                    xml::Ev::Open => {
                        let n = l.node()?;
                        // The lists of a package are read as far as they go.
                        let whole = n.is("Relationships") || n.is("Types") || !matches!(l.next(), Ok(xml::Ev::Open | xml::Ev::Close) | Err(Error::Corrupt(_)));
                        return Ok((n, whole));
                    }
                    xml::Ev::End => return Err(Error::Corrupt("XML vacío".into())),
                    _ => {}
                }
            }
        })?;
        self.cut |= !whole;
        Ok(n)
    }

    /// Relationships of a part; empty if it has none. `""` gives the package's own.
    pub fn relationships(&mut self, part: &str) -> Relationships {
        let k = normal(&parts::rels_path(part));
        let now = self.changes.get(&k).map(|c| c.1.clone());
        // Taken out of the package: there are none.
        if now == Some(None) {
            return Relationships::new();
        }
        let now = now.flatten();
        if let Some((_, _, m)) = self.last_rels.as_ref().filter(|(n, b, _)| *n == k && b.as_ref().map(Arc::as_ptr) == now.as_ref().map(Arc::as_ptr)) {
            return m.clone();
        }
        let mut m = Relationships::new();
        for (id, r) in self.relationship_list(part) {
            m.entry(id).or_insert(r);
        }
        if !m.is_empty() {
            self.last_rels = Some((k, now, m.clone()));
        }
        m
    }
    /// The same as they are in the file, with those that repeat an Id.
    fn relationship_list(&mut self, part: &str) -> Vec<(String, Relationship)> {
        let (dir, base) = part.rsplit_once('/').unwrap_or(("", part));
        let r = if dir.is_empty() { format!("_rels/{base}.rels") } else { format!("{dir}/_rels/{base}.rels") };
        let Ok(n) = self.xml(&r) else { return vec![] };
        // Only the attributes as the format writes them, and the first relationship of each Id:
        // what a signature of the package covers (see crate `signatures`).
        n.all_items("Relationship")
            .filter_map(|x| {
                let external = x.plain_attr("TargetMode") == Some("External");
                let d = x.plain_attr("Target")?;
                let kind = x.plain_attr("Type")?.rsplit('/').next()?;
                // A link to a place of the same file does not name a part.
                let as_it_is = external || kind == "hyperlink" && d.starts_with('#');
                Some((
                    x.plain_attr("Id")?.to_string(),
                    Relationship {
                        kind: kind.to_string(),
                        target: if as_it_is { d.into() } else { resolve(dir, d) },
                        external,
                    },
                ))
            })
            .collect()
    }

    /// Main part (`officeDocument`): the first one that is there, if the file has several.
    pub fn primary(&mut self) -> Result<String, Error> {
        let mut seen = std::collections::HashSet::new();
        let v: Vec<String> = self.relationship_list("").into_iter().filter(|x| seen.insert(x.0.clone()) && x.1.kind == "officeDocument").map(|x| x.1.target).collect();
        let there = v.iter().map(|t| normal(t)).position(|t| self.names().any(|n| n == t));
        v.into_iter().nth(there.unwrap_or(0)).ok_or_else(|| Error::Corrupt("falta el documento principal".into()))
    }

    pub fn theme(&mut self, rels: &Relationships) -> theme::Theme {
        rels.values()
            .find(|r| r.kind == "theme")
            .and_then(|r| self.xml(&r.target).ok())
            .map(|n| theme::Theme::read(&n))
            .unwrap_or_default()
    }
}

/// What `Package::fingerprint` says of a part with these bytes.
pub fn fingerprint(b: &[u8]) -> u64 {
    fingerprint_of(&[b])
}
/// The same, with the bytes in several pieces.
pub fn fingerprint_of(v: &[&[u8]]) -> u64 {
    (crc32(v) as u64) << 32 | (v.iter().map(|b| b.len() as u64).sum::<u64>() & 0xFFFF_FFFF)
}
/// The checksum ZIP uses.
fn crc32(v: &[&[u8]]) -> u32 {
    const T: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !v.iter().fold(!0, |c, b| b.iter().fold(c, |c, x| c >> 8 ^ T[((c ^ *x as u32) & 0xFF) as usize]))
}

/// Seconds to add to universal time to get local time.
#[cfg(unix)]
pub fn local_utc_offset(s: i64) -> i64 {
    // SAFETY: `tm` is a plain struct that `localtime_r` fills in.
    unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&s, &mut t).is_null() { 0 } else { t.tm_gmtoff as i64 }
    }
}
/// Windows does not give the offset: it is computed from the local time at that instant.
#[cfg(windows)]
pub fn local_utc_offset(s: i64) -> i64 {
    // SAFETY: `tm` is a plain struct that `localtime_s` fills in.
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        if libc::localtime_s(&mut t, &s) != 0 {
            return 0;
        }
        t
    };
    let days = days_since_1970(t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64);
    days * 86400 + t.tm_hour as i64 * 3600 + t.tm_min as i64 * 60 + t.tm_sec as i64 - s
}
/// Days since 1970-01-01 for a date (month 1 to 12). Howard Hinnant's algorithm.
fn days_since_1970(a: i64, m: i64, d: i64) -> i64 {
    let a = a - i64::from(m <= 2);
    let era = a.div_euclid(400);
    let already = a - era * 400;
    let day = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + already * 365 + already / 4 - already / 100 + day - 719468
}

/// Why a file could not be read. What the system says is in its language, or in English.
pub fn why_not_read(e: std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "no tienes permiso para leer ese archivo".into(),
        std::io::ErrorKind::NotFound => "el archivo ya no está en su sitio".into(),
        std::io::ErrorKind::IsADirectory => "es una carpeta, y no un archivo".into(),
        _ => e.to_string(),
    }
}
/// Why a file could not be written.
pub fn why_not_written(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "no tienes permiso para escribir en esa carpeta".into(),
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => "no queda espacio en el disco".into(),
        std::io::ErrorKind::ReadOnlyFilesystem => "ese disco es de solo lectura".into(),
        std::io::ErrorKind::NotFound => "la carpeta ya no está en su sitio".into(),
        std::io::ErrorKind::InvalidFilename => "el nombre es demasiado largo o tiene algo que ese disco no admite".into(),
        _ => e.to_string(),
    }
}

/// A number that no other program has, now or before, for the names of its temporary files. That of the
/// process is not enough: a sandbox counts its own from one, so two that are open may have the same.
pub fn own_number() -> u64 {
    static N: std::sync::LazyLock<u64> = std::sync::LazyLock::new(new_number);
    *N
}
/// Another one each time. Larger than any process number.
pub fn new_number() -> u64 {
    use std::hash::{BuildHasher, RandomState};
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    // The state has keys of the random source of the system.
    RandomState::new().hash_one((std::process::id(), when)) | 1 << 63
}

mod save;
pub use save::{fits, keep, save_atomic};
#[cfg(unix)]
pub use save::{keep_origin, mark_origin, origin_of, Origin};

fn normal(n: &str) -> String {
    n.trim_start_matches('/').replace('\\', "/").to_ascii_lowercase()
}

/// The extension of an `autoFilter` with the conditions that are joined by OR across columns, which
/// Excel has no words for. The conversions from and to ODS use it too.
pub const FILTER_ANY: &str = "urn:rustyoffice:filter";

/// The extension of the body of a text box that says that it grows with its text and is never lower than
/// it was drawn. Word and LibreOffice only have boxes as high as their text (`spAutoFit`), that shrink to
/// it, or of a fixed height (`noAutofit`): one or the other is written, as it looks when it is saved.
pub const GROWS: &str = "urn:rustyoffice:grows";
/// The body properties, after their fit, that say so. An extension has to have an element inside.
pub fn grows_mark() -> String {
    format!("<a:extLst><a:ext uri=\"{GROWS}\"><ro:grows xmlns:ro=\"{GROWS}\"/></a:ext></a:extLst>")
}

pub fn resolve(dir: &str, target: &str) -> String {
    let d = target.split('#').next().unwrap_or("").replace('\\', "/");
    let mut v: Vec<&str> = if d.starts_with('/') { vec![] } else { dir.split('/').collect() };
    for t in d.split('/') {
        match t {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            t => v.push(t),
        }
    }
    v.retain(|t| !t.is_empty());
    v.join("/")
}

/// Only web and mail addresses are opened, and always at the user's request.
pub fn is_safe_link(u: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|p| l.starts_with(p))
        && !u.chars().any(|c| c.is_control())
}
/// The target of a link that names a file, with or without its folder. It is only kept: whoever
/// opens it checks where it leads.
pub fn is_file_link(u: &str) -> bool {
    let u = u.trim();
    if u.is_empty() || u.len() > 4096 || u.starts_with(['#', '?']) || u.chars().any(|c| c.is_control()) {
        return false;
    }
    if u.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:")) {
        return u.len() > 5;
    }
    // Any other scheme is not a file, but a drive (`C:`) is.
    match u.split(['/', '\\', '#', '?']).next().unwrap_or("").split_once(':') {
        Some((drive, rest)) => drive.len() == 1 && drive.as_bytes()[0].is_ascii_alphabetic() && rest.is_empty() && u.len() > 3,
        None => true,
    }
}

/// Some words of the first text that is not the same in what was read as in what was `wanted`, from a little before
/// what changes, for whoever has to find it. If nothing is seen there, of the last one before it where something is.
pub fn first_difference(wanted: &[String], read: &[String]) -> Option<String> {
    const MOST: usize = 40;
    let i = (0..wanted.len().max(read.len())).find(|i| wanted.get(*i) != read.get(*i))?;
    let said = |t: &str, from: usize| {
        let cut: String = t.chars().skip(from).take(MOST * 4).map(|c| if c < ' ' { ' ' } else { c }).collect();
        let words = cut.split_whitespace().collect::<Vec<_>>().join(" ");
        let short: String = words.chars().take(MOST).collect();
        (!short.is_empty()).then(|| format!("{}{short}{}", if from > 0 { "…" } else { "" }, if t.chars().count() > from + MOST { "…" } else { "" }))
    };
    let same = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|x| x.0 == x.1).count();
    if let Some(t) = wanted.get(i) {
        let from = same(t, read.get(i).map_or("", |r| r)).saturating_sub(MOST / 2);
        if let Some(s) = said(t, from) {
            return Some(s);
        }
    }
    wanted[..i.min(wanted.len())].iter().rev().find_map(|t| said(t, 0))
}
/// The name of a typeface, as much of it as one may have: it goes in each run of the text, and one as long as a page
/// makes a file that cannot be opened.
pub fn typeface(name: &str) -> &str {
    name.char_indices().nth(400).map_or(name, |(i, _)| &name[..i])
}

/// Whether something turned these degrees lies on its side: from there on, Excel says its cells as if
/// it had been turned a quarter.
pub fn on_its_side(degrees: f64) -> bool {
    (45. ..135.).contains(&degrees.rem_euclid(180.))
}
/// Whether the cells of something turned that lies on its side are those of before turning it, as our
/// versions before 0.5.1 said them: then they are as wide and as tall as `own`, the size it keeps. It
/// is not enough that both are wide: with more columns under it, what stands up gets wide.
pub fn as_not_turned(seen: (f64, f64), own: (f64, f64)) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= 2. + b.abs() * 0.05;
    near(seen.0, own.0) && near(seen.1, own.1) && (own.0 - own.1) * (seen.0 - seen.1) > 0.
}
/// The whole box of something turned whose cells begin at the edge of the sheet because it goes over
/// it: they say only what is inside. `seen` is the box of those cells and `own` the one that it keeps
/// from before turning, both as left, top, width and height. If they have nothing to do with each
/// other, as after changing the size of the cells, it is what the cells say.
pub fn past_the_edge(mut seen: [f64; 4], own: [f64; 4], degrees: f64) -> [f64; 4] {
    let [x, y, w, t] = own;
    let own = if on_its_side(degrees) { [x + (w - t) / 2., y + (t - w) / 2., t, w] } else { own };
    for k in 0..2 {
        let end = seen[k] + seen[k + 2];
        // The columns of other programs are a little wider or narrower.
        if seen[k].abs() < 0.5 && own[k] < -0.5 && (own[k] + own[k + 2] - end).abs() <= 2. + end * 0.03 {
            (seen[k], seen[k + 2]) = (own[k], end - own[k]);
        }
    }
    seen
}

/// The other way round: what XML does not allow goes as `_x0001_`, and a text that already looks like
/// that as `_x005F_x0001_`, so that it is not taken for an escape. It still has to be escaped as XML.
pub fn escape_x(s: &str) -> std::borrow::Cow<'_, str> {
    let control = |c: char| (c as u32) < 32 && c != '\n' && c != '\t' || matches!(c, '\u{FFFE}' | '\u{FFFF}');
    if !s.contains("_x") && !s.contains(control) {
        return s.into();
    }
    let mut o = String::with_capacity(s.len() + 8);
    let b = s.as_bytes();
    for (i, c) in s.char_indices() {
        if c == '_' && b.get(i + 1) == Some(&b'x') && b.get(i + 6) == Some(&b'_') && b[i + 2..i + 6].iter().all(u8::is_ascii_hexdigit) {
            o.push_str("_x005F_");
        } else if control(c) {
            o.push_str(&format!("_x{:04X}_", c as u32));
        } else {
            o.push(c);
        }
    }
    o.into()
}

/// Undoes the `_x000D_` escapes that Excel writes in the text of its cells.
pub fn unescape(s: &mut String) {
    if !s.contains("_x") {
        return;
    }
    let mut o = String::with_capacity(s.len());
    let mut r = s.as_str();
    while let Some(i) = r.find("_x") {
        o.push_str(&r[..i]);
        let h = r.get(i + 2..i + 6).filter(|_| r.as_bytes().get(i + 6) == Some(&b'_'));
        match h.and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32) {
            Some(c) => {
                if c != '\r' {
                    o.push(c);
                }
                r = &r[i + 7..];
            }
            None => {
                o.push_str("_x");
                r = &r[i + 2..];
            }
        }
    }
    o.push_str(r);
    *s = o;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn what_closes_too_much_is_cut_and_padding_is_not() {
        for (x, cut) in [("<a><b/></a>\n", false), ("<a/><!-- <c/> -->\r\n<?y z?>", false), ("<a/>\0\0\0", false), ("<a/>", false), ("<a/><b/>", true), ("<a><b/></a></a>", true), ("<Types/></Types>", false)] {
            let mut q = Package::from_bytes(zip1()).unwrap();
            q.set("x.xml", x.as_bytes().to_vec());
            assert!(q.xml("x.xml").is_ok(), "{x:?}");
            assert_eq!(q.cut, cut, "{x:?}");
        }
    }
    /// The one that is there, and always the same one, whatever the file says first.
    #[test]
    fn several_main_parts() {
        let r = |id: &str, to: &str| format!("<Relationship Id=\"{id}\" Type=\"http://x/officeDocument\" Target=\"{to}\"/>");
        for (rels, main) in [
            (r("b", "GONE") + &r("a", "w/one.xml") + &r("c", "w/two.xml"), "w/one.xml"),
            (r("z", "/W/Two.xml") + &r("a", "w/one.xml"), "W/Two.xml"),
            (r("a", "w/two.xml") + &r("a", "w/one.xml"), "w/two.xml"),
            (r("a", "GONE") + &r("b", "GONE2"), "GONE"),
        ] {
            let b = Package::new(&[("_rels/.rels", &format!("<Relationships>{rels}</Relationships>")), ("w/one.xml", "<a/>"), ("w/two.xml", "<a/>")]).write().unwrap();
            let mut q = Package::from_bytes(b).unwrap();
            assert_eq!(q.primary().unwrap(), main);
        }
    }
    #[test]
    fn relationships_are_read_as_written() {
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="t/hyperlink" Target="https://good.example/" TargetMode="External"/><x:Relationship xmlns:x="urn:x" Id="rId1" Type="t/hyperlink" Target="https://evil.example/" TargetMode="External"/><Relationship xmlns:x="urn:x" x:Id="rId2" x:Type="t/hyperlink" x:Target="https://evil.example/"/></Relationships>"#;
        let mut p = Package::new(&[("[Content_Types].xml", "<T/>"), ("word/_rels/document.xml.rels", rels)]);
        let r = p.relationships("word/document.xml");
        assert_eq!(r.len(), 1);
        assert_eq!(r["rId1"].target, "https://good.example/");
    }
    /// Asked for again and again, they are those of now.
    #[test]
    fn relationships_kept_are_those_of_now() {
        let rels = |t: &str| format!("<Relationships><Relationship Id=\"a\" Type=\"t/image\" Target=\"{t}\"/></Relationships>");
        let mut p = Package::new(&[("w/_rels/d.xml.rels", &rels("1.png")), ("w/_rels/e.xml.rels", &rels("2.png"))]);
        let at = |p: &mut Package, n: &str| p.relationships(n).get("a").map(|r| r.target.clone());
        for _ in 0..2 {
            assert_eq!((at(&mut p, "w/d.xml"), at(&mut p, "w/e.xml")), (Some("w/1.png".into()), Some("w/2.png".into())));
        }
        p.set("w/_rels/e.xml.rels", rels("3.png").into_bytes());
        assert_eq!(at(&mut p, "w/e.xml").unwrap(), "w/3.png");
        p.delete("w/_rels/e.xml.rels");
        assert_eq!(at(&mut p, "w/e.xml"), None);
    }
    #[test]
    fn days_of_a_date() {
        assert_eq!(days_since_1970(1970, 1, 1), 0);
        assert_eq!(days_since_1970(2000, 3, 1), 11017);
        assert_eq!(days_since_1970(2026, 12, 18), 20805);
        assert_eq!(days_since_1970(1969, 12, 31), -1);
        // The local time offset is never more than a day.
        assert!(local_utc_offset(1_766_000_000).abs() <= 14 * 3600);
    }

    fn tmp(n: &str, b: &[u8]) -> std::path::PathBuf {
        let p = testdir::shared_file(&format!("ooxml-{n}"));
        std::fs::write(&p, b).unwrap();
        p
    }
    fn zip1() -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        z.start_file("xl/A.xml", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&vec![b' '; 100_000]).unwrap();
        z.finish().unwrap().into_inner()
    }
    #[test]
    fn changes_and_saves() {
        let mut q = Package::from_bytes(zip1()).unwrap();
        let before: Vec<String> = { let mut v: Vec<_> = q.names().map(String::from).collect(); v.sort(); v };
        q.set("nueva/Parte.xml", b"<a/>".to_vec());
        let b = q.write().unwrap();
        let p = tmp("guardado", b"viejo");
        save_atomic(&p, &b).unwrap();
        let mut r = Package::open(&p).unwrap();
        assert_eq!(r.part("nueva/parte.xml").unwrap(), b"<a/>");
        for n in &before {
            assert_eq!(r.part(n).unwrap(), q.part(n).unwrap());
        }
        q.delete(&before[0]);
        assert!(!q.exists(&before[0]) && q.part(&before[0]).is_err());
        let r = Package::from_bytes(q.write().unwrap()).unwrap();
        assert!(!r.exists(&before[0]) && r.exists("nueva/parte.xml"));
        std::fs::remove_file(p).unwrap();
        let mut n = Package::new(&[("[Content_Types].xml", "<T/>"), ("a.xml", "<a/>")]);
        assert_eq!(Package::from_bytes(n.write().unwrap()).unwrap().part("a.xml").unwrap(), b"<a/>");
        assert!(save_atomic(Path::new("/no/existe/x"), b"").is_err());
    }
    #[test]
    fn resolves_relative_and_absolute_paths() {
        assert_eq!(resolve("xl/worksheets", "../media/a.png"), "xl/media/a.png");
        assert_eq!(resolve("xl", "/xl/worksheets/h.xml"), "xl/worksheets/h.xml");
        assert_eq!(resolve("", "word/document.xml"), "word/document.xml");
        assert_eq!(resolve("a", "../../../b"), "b");
    }
    #[test]
    fn truncated_file_is_corrupt() {
        let z = zip1();
        let p = tmp("t", &z[..z.len() / 2]);
        assert!(matches!(Package::open(&p), Err(Error::Corrupt(_))));
    }
    #[test]
    fn ole_is_encrypted() {
        let p = tmp("o", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0]);
        assert!(matches!(Package::open(&p), Err(Error::Protected)));
    }
    #[test]
    fn a_part_that_says_an_impossible_size_is_read() {
        let mut z = zip1();
        // The size in the directory, after its signature, versions, flags, method, time, checksum and compressed size.
        let i = z.windows(4).position(|w| w == b"PK\x01\x02").unwrap() + 24;
        z[i..i + 4].copy_from_slice(&3_000_000_000u32.to_le_bytes());
        let mut q = Package::open(&tmp("s", &z)).unwrap();
        assert_eq!(q.part("xl/a.xml").unwrap().len(), 100_000);
        assert_eq!((believed(100, 10), believed(1 << 40, 10)), (100, 11_424));
    }
    #[test]
    fn huge_part_is_too_large() {
        let p = tmp("g", &zip1());
        let mut q = Package::open(&p).unwrap();
        assert_eq!(q.part("/XL/a.xml").unwrap().len(), 100_000);
        q.max_part = 1000;
        assert!(matches!(q.part("xl/a.xml"), Err(Error::Large)));
    }
    /// A million rows are read, however long their text is; what is not cells has a limit, the same for
    /// all the parts with rows.
    #[test]
    fn rows_bring_their_own_room() {
        let mut fuel = Fuel { bytes: 1000, cells: 1 << 20, tags: 4000 };
        let mut read = |b: &[u8]| std::io::copy(&mut Fueled { r: b, fuel: &mut fuel }, &mut std::io::sink()).is_ok();
        let cells = "<c r=\"ABC1048576\" s=\"12\"><v>12345.678901234567</v></c>".repeat(900);
        assert!(read(cells.as_bytes()));
        assert!(read(&[b' '; 700]) && !read(&[b' '; 700]));
        // And so have the cells.
        assert!(!read(cells.as_bytes()));
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for n in ["xl/worksheets/sheet1.xml", "xl/drawings/drawing1.xml"] {
            z.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(cells.as_bytes()).unwrap();
        }
        let mut q = Package::from_bytes(z.finish().unwrap().into_inner()).unwrap();
        q.max_part = 1000;
        let all = |q: &mut Package, n: &str| q.with_rows(n, |r| std::io::copy(r, &mut std::io::sink()).map_err(Error::from_io));
        assert_eq!(all(&mut q, "xl/worksheets/sheet1.xml").unwrap(), cells.len() as u64);
        assert!(matches!(all(&mut q, "xl/drawings/drawing1.xml"), Err(Error::Large)));
        // Whole, only when the workbook has been read.
        assert!(matches!(q.part("xl/worksheets/sheet1.xml"), Err(Error::Large)));
        q.rows_known(1 << 20);
        assert_eq!(q.part("xl/worksheets/sheet1.xml").unwrap().len(), cells.len());
    }
    #[test]
    fn where_two_texts_part() {
        let v = |t: &[&str]| t.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let first = |a: &[&str], b: &[&str]| first_difference(&v(a), &v(b));
        assert_eq!(first(&["a", "b"], &["a", "b"]), None);
        assert_eq!(first(&["a", "one\ttwo\n three"], &["a", "one"]).as_deref(), Some("one two three"));
        // Of a long one, what is around it; and in one where nothing is seen, the last one before it.
        let long = "word ".repeat(200) + "é end";
        assert_eq!(first(&[&long], &[&long.replace('é', "e")]).as_deref(), Some("…word word word word é end"));
        assert_eq!(first(&["title", "", "\u{1}"], &["title", ""]).as_deref(), Some("title"));
        assert_eq!(first(&["title"], &["title", "more"]).as_deref(), Some("title"));
        assert_eq!(first(&[""], &[]), None);
        assert_eq!(first(&[&"x".repeat(100)], &[]), Some("x".repeat(40) + "…"));
    }
    #[test]
    fn links() {
        assert!(is_safe_link("https://a.es") && is_safe_link("mailto:a@b.es"));
        for t in ["a.pdf", "../x/a b.odt", "file:///home/a.pdf", "C:\\x\\a.docx", "/home/a.pdf", "a.pdf#page=2"] {
            assert!(is_file_link(t), "{t}");
        }
        for t in ["", " ", "#x", "file:", "https://a.es", "mailto:a@b.es", "javascript:x", "smb://a/b", "C:x", "a\nb.pdf"] {
            assert!(!is_file_link(t), "{t:?}");
        }
        assert!(!is_safe_link("file:///etc/passwd") && !is_safe_link("javascript:x") && !is_safe_link("-x"));
    }
}
