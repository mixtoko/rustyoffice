//! CSV import choosing separator, quotes, encoding and the type of each column,
//! and the options used when a sheet is saved as CSV.
use ooxml::light_sort::LightSort as _;
use super::data::{DataAction, Panel, ROW_H};
use super::csv_band::Band;
use super::*;
use ::spreadsheet::csv_reading::Reading;
use ::spreadsheet::csv::{self, Fit, Options, Output, ColumnKind, ENCODINGS};

pub(super) struct PanelCsv {
    pub tab: u64,
    pub focus: Option<u8>,
    /// Custom separator and first line, as typed.
    pub other: TextField,
    pub row: TextField,
    /// With fixed width, the letters where the columns start.
    cuts: TextField,
    path: PathBuf,
    /// The start of the file, which is what the preview needs, and its size.
    bytes: Vec<u8>,
    size: u64,
    pub(super) o: Options,
    /// Start of the file in the chosen encoding, for the preview.
    sample: String,
    view: Vec<Vec<String>>,
    /// The same lines, whole.
    lines: Vec<String>,
    column: usize,
    from_col: usize,
    /// Only the options to save as CSV.
    output: bool,
    /// The tab that already shows this file, if it is being read again.
    again: Option<u64>,
}
/// Its place among the separators, and width of a letter in its preview.
const FIXED: u8 = 8;
const LETTER: f32 = 8.;
const WIDTH: f32 = 720.;
const HEIGHT: f32 = 500.;
/// What is read of the file to show it, and how large it is when the rest is read by another thread.
const START: u64 = 64 * 1024;
const LARGE: u64 = 1 << 20;
const PREVIEW_ROWS: usize = 12;
const SEPARATORS: [(u8, &str); 4] = [(b',', "Coma"), (b';', "Punto y coma"), (b'\t', "Tabulador"), (b' ', "Espacio")];

impl PanelCsv {
    pub fn scroll(&mut self, w: &mut wheel::Wheel, d: f64) {
        let (n, per) = match self.o.cuts {
            Some(_) => (self.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0), 8),
            None => (self.view.iter().map(Vec::len).max().unwrap_or(0), 1),
        };
        self.from_col = (self.from_col as i64 + w.rows(("csv", per as usize), d, per)).clamp(0, n.saturating_sub(1) as i64) as usize;
    }
    fn redo(&mut self, decode: bool) {
        if decode {
            self.sample = csv::decode_with(&self.bytes, self.o.code);
        }
        if let Some(c) = self.other.text.bytes().next().filter(|_| !SEPARATORS.iter().any(|s| s.0 == self.o.sep)) {
            if c.is_ascii() {
                self.o.sep = c;
            }
        }
        self.o.from = self.row.text.trim().parse::<u32>().map_or(0, |n| n.saturating_sub(1));
        if self.o.cuts.is_some() && self.focus == Some(2) {
            let mut v: Vec<u32> = self.cuts.text.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).filter(|n| (1..=u16::MAX as u32).contains(n)).collect();
            v.light_sort();
            v.dedup();
            self.o.cuts = Some(v);
        }
        self.lines = match self.o.cuts {
            Some(_) => self.sample.lines().skip(self.o.from as usize).take(PREVIEW_ROWS).map(|l| l.chars().take(u16::MAX as usize).collect()).collect(),
            None => vec![],
        };
        self.view = csv::fields(&self.sample, &self.o, PREVIEW_ROWS);
        let n = self.view.iter().map(Vec::len).max().unwrap_or(0);
        self.column = self.column.min(n.saturating_sub(1));
    }
    pub fn field(&mut self, i: u8) -> &mut TextField {
        match i {
            0 => &mut self.other,
            1 => &mut self.row,
            _ => &mut self.cuts,
        }
    }
    #[cfg(test)]
    pub fn cuts_now(&self) -> Vec<u32> {
        self.o.cuts.clone().unwrap_or_default()
    }
    fn set_cuts(&mut self, v: Vec<u32>) {
        self.cuts = TextField::new(&v.iter().map(u32::to_string).collect::<Vec<_>>().join(", "));
        self.o.cuts = Some(v);
    }
    /// A column more or one less; the types stay with their columns.
    fn toggle_cut(&mut self, at: u32) {
        let mut v = self.o.cuts.clone().unwrap_or_default();
        match v.binary_search(&at) {
            Ok(i) => {
                v.remove(i);
                if self.o.kinds.len() > i + 1 {
                    self.o.kinds.remove(i + 1);
                }
            }
            Err(i) => {
                v.insert(i, at);
                if let Some(k) = self.o.kinds.get(i).copied() {
                    self.o.kinds.insert(i + 1, k);
                }
            }
        }
        self.set_cuts(v);
    }
    fn set_kind(&mut self, c: usize, k: ColumnKind) {
        if self.o.kinds.len() <= c {
            self.o.kinds.resize(c + 1, ColumnKind::Standard);
        }
        self.o.kinds[c] = k;
        self.column = c;
    }
    fn change_kind(&mut self, c: usize) {
        self.set_kind(c, self.o.kinds.get(c).copied().unwrap_or(ColumnKind::Standard).next());
    }
}

impl App {
    /// Data > Import CSV: the next file chosen opens with the dialog.
    pub(super) fn request_csv(&mut self) -> Option<WindowCommand> {
        self.data.import = true;
        Some(WindowCommand::Dialog)
    }
    /// A CSV that is going to be opened: with the dialog if it was asked for or the guess is doubtful.
    pub(super) fn open_csv(&mut self, path: &Path) -> bool {
        let requested = std::mem::take(&mut self.data.import);
        if class(path) != Class::Csv {
            return false;
        }
        let already = self.tabs.iter().any(|p| p.path == path);
        if already && !requested {
            return false;
        }
        let Ok(m) = std::fs::metadata(path) else { return false };
        if m.len() > 512 << 20 {
            return false;
        }
        let tabs = csv::prefers_tabs(path);
        let mut bytes = vec![];
        {
            use std::io::Read;
            if std::fs::File::open(path).and_then(|f| f.take(START).read_to_end(&mut bytes)).is_err() {
                return false;
            }
        }
        let (mut o, doubt) = csv::detect(&bytes);
        if !requested && (!doubt || tabs && bytes.contains(&b'\t')) {
            return false;
        }
        if tabs && bytes.contains(&b'\t') {
            o.sep = b'\t';
        }
        self.csv_dialog(path.to_path_buf(), bytes, m.len(), o, None);
        true
    }
    fn csv_dialog(&mut self, path: PathBuf, bytes: Vec<u8>, size: u64, o: Options, again: Option<u64>) {
        let other = TextField::new(&if SEPARATORS.iter().any(|x| x.0 == o.sep) { String::new() } else { (o.sep as char).to_string() });
        let row = TextField::new(&(o.from + 1).to_string());
        let cuts = TextField::new(&o.cuts.iter().flatten().map(u32::to_string).collect::<Vec<_>>().join(", "));
        let mut p = PanelCsv { tab: self.current_tab(), focus: None, other, row, cuts, path, bytes, size, o, sample: String::new(), view: vec![], lines: vec![], column: 0, from_col: 0, output: false, again };
        p.redo(true);
        self.data.panel = Some(Panel::Csv(Box::new(p)));
    }
    /// The dialog to read again the file of the tab in view.
    pub(super) fn reread_csv(&mut self) {
        let Some((t, b)) = self.tabs.get(self.current).and_then(|t| Some((t, t.csv.as_ref()?))) else { return };
        let (id, path, o) = (t.id, b.path.clone(), b.reading.suggested.clone());
        let head = || {
            use std::io::Read;
            let f = std::fs::File::open(&path)?;
            let (size, mut v) = (f.metadata()?.len(), vec![]);
            f.take(START).read_to_end(&mut v)?;
            Ok::<_, std::io::Error>((v, size))
        };
        match head() {
            Ok((v, size)) => self.csv_dialog(path, v, size, o, Some(id)),
            Err(e) => self.notify(trf!("No se puede volver a leer el archivo: {}", e)),
        }
    }
    /// Data > CSV options: how sheets are written when saved as CSV.
    pub(super) fn output_options(&mut self) {
        let s = self.data.output.clone();
        let o = Options { sep: s.sep, quotes: Some(b'"'), code: s.code, from: 0, point: s.always_quote, join: false, kinds: vec![], cuts: None };
        let own = if SEPARATORS.iter().any(|x| x.0 == s.sep) { String::new() } else { (s.sep as char).to_string() };
        let other = TextField::new(&own);
        let p = PanelCsv { tab: self.current_tab(), focus: None, other, row: TextField::new("1"), cuts: TextField::new(""), path: PathBuf::new(), bytes: vec![], size: 0, o, sample: String::new(), view: vec![], lines: vec![], column: 0, from_col: 0, output: true, again: None };
        self.data.panel = Some(Panel::Csv(Box::new(p)));
    }
    pub(super) fn csv_action(&mut self, a: DataAction) {
        if let DataAction::CsvKind(c) = a {
            let place = self.areas.iter().find(|z| z.1 == Action::Data(a)).map(|z| z.0);
            let Some(Panel::Csv(p)) = &mut self.data.panel else { return };
            p.column = c as usize;
            let now = p.o.kinds.get(c as usize).copied().unwrap_or(ColumnKind::Standard);
            let mark = |k: ColumnKind| format!("{}{}", if k == now { "✓ " } else { "     " }, crate::lang::tr(k.name()));
            let v = ColumnKind::ALL.iter().enumerate().map(|(i, k)| op(mark(*k), "", Action::Data(DataAction::CsvKindIs(c, i as u8)))).collect();
            if let Some(b) = place {
                self.open_menu(b[0], b[1] + b[3] + 1., v);
            }
            return;
        }
        let Some(Panel::Csv(p)) = &mut self.data.panel else { return };
        p.focus = None;
        let mut decode = false;
        if matches!(a, DataAction::CsvSep(i) if i != FIXED) && p.o.cuts.take().is_some() {
            (p.o.kinds, p.column, p.from_col) = (vec![], 0, 0);
        }
        match a {
            DataAction::CsvSep(FIXED) => {
                if p.o.cuts.is_none() {
                    let v = csv::suggest_cuts(&p.sample, p.o.from);
                    p.set_cuts(v);
                    // The columns are others.
                    (p.o.kinds, p.column, p.from_col) = (vec![], 0, 0);
                }
            }
            DataAction::CsvCut(at) => p.toggle_cut(at as u32),
            DataAction::CsvKindIs(c, k) => p.set_kind(c as usize, ColumnKind::ALL[k as usize % ColumnKind::ALL.len()]),
            DataAction::CsvSep(i) => match SEPARATORS.get(i as usize) {
                Some(s) => p.o.sep = s.0,
                None => {
                    p.o.sep = 0;
                    p.focus = Some(0);
                    p.other.all();
                }
            },
            DataAction::CsvOption(0) => p.o.join = !p.o.join,
            DataAction::CsvOption(1) => {
                p.o.quotes = match p.o.quotes {
                    Some(b'"') => Some(b'\''),
                    Some(_) => None,
                    None => Some(b'"'),
                }
            }
            // For the save options, the same box means quoting every text.
            DataAction::CsvOption(_) => p.o.point = !p.o.point,
            DataAction::CsvEncoding => {
                let now = ENCODINGS.iter().position(|c| c.0 == p.o.code).unwrap_or(0);
                let v = ENCODINGS.iter().enumerate().map(|(i, c)| op(c.1, "", Action::Data(DataAction::CsvEncodingIs(i as u8)))).collect();
                return self.open_below(Action::Data(DataAction::CsvEncoding), v, now);
            }
            DataAction::CsvEncodingIs(i) => {
                p.o.code = ENCODINGS[(i as usize).min(ENCODINGS.len() - 1)].0;
                decode = true;
            }
            _ => {}
        }
        if !p.output {
            p.redo(decode);
        }
    }
    pub fn accept_csv(&mut self) {
        let Some(Panel::Csv(p)) = &mut self.data.panel else { return };
        if !p.output {
            p.redo(false);
        }
        // One of its own is what the field says now, whole.
        if p.o.cuts.is_none() && !SEPARATORS.iter().any(|x| x.0 == p.o.sep) {
            let mut typed = p.other.text.chars();
            match (typed.next(), typed.next()) {
                (Some(c), None) if c.is_ascii() && c != '"' => p.o.sep = c as u8,
                _ => return self.notify("Escribe el separador, un solo carácter"),
            }
        }
        let row = p.row.text.trim();
        if !p.output && row.parse::<u32>().map_or(true, |n| n == 0) {
            let e = trf!("«{}» no es un valor posible: va de {} a {}", row, 1, u32::MAX);
            return self.notify(e);
        }
        let Some(Panel::Csv(p)) = self.data.panel.take() else { return };
        if p.output {
            self.data.output = Output { sep: p.o.sep, code: p.o.code, always_quote: p.o.point };
            return self.notify("Las hojas se guardarán así como CSV");
        }
        let large = p.size > LARGE;
        let first = (p.size <= START).then_some(p.bytes);
        self.bring_csv(p.path, first, large, p.o, p.again, Fit::Seen);
    }
    /// Reads the file again as it was read, with the rows that do not fit in other sheets or without them.
    pub(super) fn fit_csv(&mut self, sheets: bool) {
        let Some((t, b)) = self.tabs.get(self.current).and_then(|t| Some((t, t.csv.as_ref()?))) else { return };
        let (id, path, o) = (t.id, b.path.clone(), b.reading.options.clone());
        self.bring_csv(path, None, true, o, Some(id), if sheets { Fit::Sheets } else { Fit::Keep });
    }
    /// The same with these options.
    pub(super) fn reread_csv_as(&mut self, id: u64, path: PathBuf, o: Options) {
        let large = std::fs::metadata(&path).is_ok_and(|m| m.len() > LARGE);
        self.bring_csv(path, None, large, o, Some(id), Fit::Seen);
    }
    /// Reads a CSV into a new tab, that takes the place of `again`. `first`: all of it, if it is short.
    fn bring_csv(&mut self, path: PathBuf, first: Option<Vec<u8>>, large: bool, o: Options, again: Option<u64>, fit: Fit) {
        let name = path.file_stem().map_or("Datos".into(), |n| n.to_string_lossy().into_owned());
        let title = path.file_name().map_or(name.clone(), |n| n.to_string_lossy().into_owned());
        self.add_tab(title, View::Loading);
        let again = again.and_then(|id| Some((id, self.tabs.iter().find(|t| t.id == id)?.is_modified())));
        let Some(t) = self.tabs.last_mut() else { return };
        t.csv = Some(Box::new(Band { reading: Reading::chosen(&o), path: path.clone(), sheet: String::new(), again }));
        t.part_of = (fit != Fit::Seen).then(|| path.clone());
        t.is_loading = true;
        let (id, closed, em) = (t.id, t.closed.clone(), self.sender.clone());
        let read = move || {
            // A strange file must never bring the application down.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let b = first.map_or_else(|| std::fs::read(&path).map_err(ooxml::why_not_read), Ok)?;
                csv::import_fitting(b, &o, &name, fit, &closed).map(Box::new)
            }));
            r.unwrap_or_else(|_| Err("El archivo tiene algo que RustyOffice no sabe leer.".into()))
        };
        if !large {
            let r = read();
            return self.imported(id, r);
        }
        let thread = move || {
            em(Event::Imported(id, read()));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            self.imported(id, Err("No hay memoria para abrir el archivo.".into()));
        }
    }
    /// The file is read: its sheet takes the place of the empty tab.
    pub(super) fn imported(&mut self, id: u64, r: Result<Box<(::spreadsheet::Workbook, ::spreadsheet::edit::Editor)>, String>) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        t.is_loading = false;
        let again = t.csv.as_mut().and_then(|b| b.again.take());
        let r = match (r, again) {
            // What there was stays as it was.
            (Err(e), Some(old)) => return self.not_read_again(id, old.0, e),
            (r, _) => r,
        };
        match r {
            Ok(x) => {
                let (l, e) = *x;
                t.warnings = l.sheets.iter().flat_map(|h| h.warnings.iter().cloned()).collect();
                // What does not fit in a sheet would be lost: it is only seen, as when it is opened without asking.
                t.editor = Some(e).filter(|_| l.sheets.iter().all(|h| !h.truncated));
                t.view = View::Sheet(Box::new(SheetView::fresh(l)));
                super::csv_band::name_sheet(t);
            }
            Err(e) => t.view = View::Error(e),
        }
        if let Some(old) = again {
            self.replace_tab(id, old);
        }
    }
    pub(super) fn csv_key(&mut self, k: Key, m: Mods, text: Option<&str>) {
        let Some(Panel::Csv(p)) = &mut self.data.panel else { return };
        if let Some(i) = p.focus.filter(|_| !matches!(k, Key::Enter | Key::Esc | Key::Tab)) {
            p.field(i).key(k, m, text);
            if !p.output {
                p.redo(false);
            }
            return;
        }
        match k {
            Key::Esc if p.focus.is_some() => p.focus = None,
            Key::Esc => self.close_data(),
            Key::Enter => self.accept_csv(),
            Key::Tab => {
                p.focus = match p.focus {
                    None if !p.output => Some(1),
                    Some(1) if p.o.cuts.is_some() => Some(2),
                    _ => None,
                }
            }
            Key::Left => p.column = p.column.saturating_sub(1),
            Key::Right => p.column += 1,
            Key::Char(' ') if !p.output => {
                let c = p.column;
                p.change_kind(c);
            }
            _ => {}
        }
        if let Some(Panel::Csv(p)) = &mut self.data.panel {
            let n = p.view.iter().map(Vec::len).max().unwrap_or(1);
            p.column = p.column.min(n.saturating_sub(1));
            if p.column < p.from_col && p.o.cuts.is_none() {
                p.from_col = p.column;
            }
        }
    }
    pub(super) fn paint_csv(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Panel::Csv(p)) = &self.data.panel else { return };
        let (cuts, lines) = (p.cuts.clone(), p.lines.clone());
        let (op, output, focus, other, row, view, column, from_col) = (p.o.clone(), p.output, p.focus, p.other.clone(), p.row.clone(), p.view.clone(), p.column, p.from_col);
        let title = if output { "Opciones al guardar como CSV".to_string() } else { trf!("Importar {}", p.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())) };
        let code = ENCODINGS.iter().find(|c| c.0 == op.code).map_or("UTF-8", |c| c.1);
        let q = match op.quotes {
            Some(b'"') => "Dobles \"",
            Some(_) => "Simples '",
            None => "Ninguna",
        };
        let by_width = op.cuts.is_some();
        // What each row has, and what goes together: with less room it takes more lines.
        let long = |a: &mut App, s: &str, more: f32| a.width(s, SIZE, false) + more;
        let mut first = vec![long(self, "Separador:", 10.)];
        first.extend(SEPARATORS.map(|s| long(self, s.1, 38.)));
        first.push(long(self, "Otro", 38. + 46.));
        if !output {
            first.push(long(self, "Ancho fijo", 38.));
        }
        let mut second = vec![long(self, "Codificación:", 8. + 50.) + long(self, code, 0.)];
        let mut third = vec![];
        if output {
            second.push(long(self, "Comillas en todos los textos", 34.));
        } else {
            if !by_width {
                second.push(long(self, "Comillas:", 8. + 36.) + long(self, q, 0.));
            }
            second.push(long(self, "Desde la fila:", 8. + 68.));
            third.push(if by_width { long(self, "Columnas en las letras:", 8. + 196.) } else { long(self, "Juntar separadores", 34.) });
            third.push(long(self, "Decimales con punto (1.5)", 34.));
        }
        // Wide enough for the longest language.
        let most = [&first, &second, &third].iter().map(|v| v.iter().sum::<f32>()).fold(0., f32::max) + 24.;
        let width = if output { 560f32 } else { WIDTH }.max(most).min(aw - 4.);
        let mut from = 44.;
        let mut place = |v: &[f32]| {
            let (mut at, mut x) = (vec![], 12.);
            for w in v {
                if x > 12. && x + w > width - 8. {
                    (x, from) = (12., from + 28.);
                }
                at.push((x, from));
                x += w;
            }
            from += 30.;
            at
        };
        let (first, second, third) = (place(&first), place(&second), if output { vec![] } else { place(&third) });
        let more = from - if output { 104. } else { 134. };
        let height = if output { 164. } else { HEIGHT + 8. } + more;
        let (x, y) = self.panel_frame(o, aw, ah, width, height, &title, t);
        // Separators.
        self.label(o, "Separador:", x + 12., y + first[0].1 + 11., SIZE, t.muted, false);
        let other_sep = !by_width && !SEPARATORS.iter().any(|s| s.0 == op.sep);
        for (i, ((c, s), (dx, dy))) in SEPARATORS.iter().zip(&first[1..]).enumerate() {
            self.panel_option(o, x + dx, y + dy, s, !by_width && op.sep == *c, Action::Data(DataAction::CsvSep(i as u8)), t);
        }
        let (dx, dy) = first[SEPARATORS.len() + 1];
        let xx = x + dx + self.panel_option(o, x + dx, y + dy, "Otro", other_sep, Action::Data(DataAction::CsvSep(9)), t);
        self.panel_field(o, &other, [xx, y + dy - 1., 34., 24.], 0, focus == Some(0), t);
        if let Some((dx, dy)) = first.get(SEPARATORS.len() + 2) {
            self.panel_option(o, x + dx, y + dy, "Ancho fijo", by_width, Action::Data(DataAction::CsvSep(FIXED)), t);
        }
        // Encoding and quotes.
        let mut second = second.into_iter().map(|(dx, dy)| (x + dx, y + dy));
        let mut next = || second.next().unwrap_or((x, y));
        let (mut xx, yy) = next();
        xx += self.label(o, "Codificación:", xx, yy + 11., SIZE, t.muted, false) + 8.;
        let cw = self.width(code, SIZE, false) + 34.;
        self.dropdown(o, code, xx, yy - 2., cw, Action::Data(DataAction::CsvEncoding), t);
        if output {
            let (xx, yy) = next();
            self.panel_checkbox(o, xx, yy, "Comillas en todos los textos", op.point, Action::Data(DataAction::CsvOption(2)), t);
        } else {
            if !by_width {
                let (mut xx, yy) = next();
                xx += self.label(o, "Comillas:", xx, yy + 11., SIZE, t.muted, false) + 8.;
                self.framed_button(o, q, xx, yy - 1., 24., Action::Data(DataAction::CsvOption(1)), t);
            }
            let (mut xx, yy) = next();
            xx += self.label(o, "Desde la fila:", xx, yy + 11., SIZE, t.muted, false) + 8.;
            self.panel_field(o, &row, [xx, yy - 1., 60., 24.], 1, focus == Some(1), t);
            let (mut xx, yy) = (x + third[0].0, y + third[0].1);
            if by_width {
                xx += self.label(o, "Columnas en las letras:", xx, yy + 11., SIZE, t.muted, false) + 8.;
                self.panel_field(o, &cuts, [xx, yy - 1., 180., 24.], 2, focus == Some(2), t);
            } else {
                self.panel_checkbox(o, xx, yy, "Juntar separadores", op.join, Action::Data(DataAction::CsvOption(0)), t);
            }
            self.panel_checkbox(o, x + third[1].0, y + third[1].1, "Decimales con punto (1.5)", op.point, Action::Data(DataAction::CsvOption(2)), t);
            let yy = y + from;
            let help = if by_width {
                self.width_preview(o, [x + 12., yy, width - 24.], &op, &lines, column, from_col, t);
                "Pulsa entre dos letras para poner o quitar una columna, y su título para elegir el tipo."
            } else {
                self.csv_preview(o, x + 12., yy, width - 24., &op, &view, column, from_col, t);
                "Pulsa el título de una columna para elegir su tipo. Con el teclado, ← → y Espacio."
            };
            let lines = self.lines(crate::lang::tr(help), width - 24., 12., 2);
            for (i, l) in lines.iter().enumerate() {
                self.raw_label(o, l, x + 12., y + height - 54. - (lines.len() - 1 - i) as f32 * 14., 12., t.muted, false);
            }
        }
        self.foot_buttons(o, x + width - 12., y + height - 42., &[("Aceptar", Action::Data(DataAction::Accept)), ("Cancelar", Action::Data(DataAction::Cancel))], t);
    }
    /// The first lines with every letter in its place, and where each column starts.
    #[allow(clippy::too_many_arguments)]
    fn width_preview(&mut self, o: &mut Vec<Command>, [x, y, w]: [f32; 3], op: &Options, lines: &[String], column: usize, from: usize, t: &Theme) {
        let h = (PREVIEW_ROWS + 1) as f32 * ROW_H + 4.;
        o.push(Command::Rect { x, y, w, h, color: t.field });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        o.push(Command::Clip { x, y, w, h });
        let shown = (w / LETTER) as usize + 1;
        let px = |n: usize| x + 4. + (n as f32 - from as f32) * LETTER;
        let cuts = op.cuts.as_deref().unwrap_or_default();
        let kind = |c: usize| op.kinds.get(c).copied().unwrap_or(ColumnKind::Standard);
        // The letters in view.
        let seen: Vec<Vec<char>> = lines.iter().map(|l| l.chars().skip(from).take(shown).collect()).collect();
        // Each gap between two letters.
        for n in (from + 1..from + shown).filter(|n| *n <= u16::MAX as usize) {
            self.areas.push(([px(n) - LETTER / 2., y + 2. + ROW_H, LETTER, h - ROW_H - 4.], Action::Data(DataAction::CsvCut(n as u16))));
        }
        for c in 0..=cuts.len() {
            let a = if c == 0 { 0 } else { cuts[c - 1] as usize };
            let b = cuts.get(c).map_or(from + shown, |z| *z as usize);
            if b <= from || a > from + shown {
                continue;
            }
            let (xa, xb) = (px(a).max(x + 2.), px(b).min(x + w - 2.));
            let k = kind(c);
            o.push(Command::Rect { x: xa, y: y + 2., w: xb - xa - 1., h: ROW_H, color: if c == column { t.active_header } else { t.bar } });
            self.clipped(o, &format!("{} · {}", ::spreadsheet::letters(c as u32), crate::lang::tr(k.name())), xa + 3., y + 13., (xb - xa - 5.).max(0.), 12., t.text);
            access::row([xa, y + 2., xb - xa - 1., ROW_H], c == column);
            self.areas.push(([xa, y + 2., xb - xa - 1., ROW_H], Action::Data(DataAction::CsvKind(c.min(u16::MAX as usize) as u16))));
            for (i, l) in seen.iter().enumerate() {
                let color = if k == ColumnKind::Hide { t.muted } else { t.text };
                for (n, s) in l.iter().enumerate().map(|(n, s)| (n + from, s)).skip(a.max(from) - from).take(b.min(from + shown) - a.max(from)) {
                    if !s.is_whitespace() {
                        self.label(o, s.encode_utf8(&mut [0; 4]), px(n), y + 13. + (i + 1) as f32 * ROW_H, 12., color, false);
                    }
                }
            }
            if c > 0 && a > from {
                o.push(Command::Rect { x: px(a) - 1., y: y + 2., w: 1., h: h - 4., color: t.accent });
            }
        }
        if lines.is_empty() {
            self.label(o, "No hay nada que leer con estas opciones", x + 8., y + 14., SIZE, t.muted, false);
        }
        o.push(Command::EndClip);
    }
    /// Preview of the first lines, with the type of each column on top.
    #[allow(clippy::too_many_arguments)]
    fn csv_preview(&mut self, o: &mut Vec<Command>, x: f32, y: f32, w: f32, op: &Options, view: &[Vec<String>], column: usize, from: usize, t: &Theme) {
        let h = (PREVIEW_ROWS + 1) as f32 * ROW_H + 4.;
        o.push(Command::Rect { x, y, w, h, color: t.field });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        let n = view.iter().map(Vec::len).max().unwrap_or(0);
        let kind = |c: usize| op.kinds.get(c).copied().unwrap_or(ColumnKind::Standard);
        o.push(Command::Clip { x, y, w, h });
        let mut cx = x + 2.;
        for c in from..n {
            if cx > x + w {
                break;
            }
            // Width from the longest of the first lines.
            let len = view.iter().filter_map(|f| f.get(c)).map(|s| s.chars().count()).max().unwrap_or(0);
            let cw = (len as f32 * 7. + 14.).clamp(70., 220.);
            let k = kind(c);
            let header = [cx, y + 2., cw - 2., ROW_H];
            o.push(Command::Rect { x: header[0], y: header[1], w: header[2], h: header[3], color: if c == column { t.active_header } else { t.bar } });
            self.clipped(o, &format!("{} · {}", ::spreadsheet::letters(c as u32), crate::lang::tr(k.name())), header[0] + 4., header[1] + 11., cw - 10., 12., t.text);
            access::row(header, c == column);
            self.areas.push((header, Action::Data(DataAction::CsvKind(c as u16))));
            for (i, f) in view.iter().enumerate() {
                let fy = y + 2. + (i + 1) as f32 * ROW_H;
                let s = f.get(c).map_or("", String::as_str).replace(['\n', '\r'], " ");
                let color = if k == ColumnKind::Hide { t.muted } else { t.text };
                self.clipped(o, &s, cx + 4., fy + 11., cw - 8., 12., color);
            }
            o.push(Command::Rect { x: cx + cw - 1., y: y + 2., w: 1., h: h - 4., color: t.line });
            cx += cw;
        }
        if view.is_empty() {
            self.label(o, "No hay nada que leer con estas opciones", x + 8., y + 14., SIZE, t.muted, false);
        }
        o.push(Command::EndClip);
    }
}

/// Bytes of a sheet saved as CSV with the chosen options.
pub(super) fn export(l: &::spreadsheet::Workbook, i: usize, s: &Output) -> Vec<u8> {
    csv::export_with(l, i, s)
}
