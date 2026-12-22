//! CSV import choosing separator, quotes, encoding and the type of each column,
//! and the options used when a sheet is saved as CSV.
use super::data::{DataAction, Panel, ROW_H};
use super::*;
use ::spreadsheet::csv::{self, Options, Output, ColumnKind, ENCODINGS};

pub(super) struct PanelCsv {
    pub tab: u64,
    pub focus: Option<u8>,
    /// Custom separator and first line, as typed.
    pub other: TextField,
    pub row: TextField,
    path: PathBuf,
    bytes: Vec<u8>,
    o: Options,
    /// Start of the file in the chosen encoding, for the preview.
    sample: String,
    view: Vec<Vec<String>>,
    column: usize,
    from_col: usize,
    /// Only the options to save as CSV.
    output: bool,
}
const WIDTH: f32 = 720.;
const HEIGHT: f32 = 500.;
const PREVIEW_ROWS: usize = 12;
const SEPARATORS: [(u8, &str); 4] = [(b',', "Coma"), (b';', "Punto y coma"), (b'\t', "Tabulador"), (b' ', "Espacio")];

impl PanelCsv {
    pub fn scroll(&mut self, d: f64) {
        let n = self.view.iter().map(Vec::len).max().unwrap_or(0);
        self.from_col = (self.from_col as i64 + d.signum() as i64).clamp(0, n.saturating_sub(1) as i64) as usize;
    }
    fn redo(&mut self, decode: bool) {
        if decode {
            let b = &self.bytes[..self.bytes.len().min(64 * 1024)];
            self.sample = csv::decode_with(b, self.o.code);
        }
        if let Some(c) = self.other.text.bytes().next().filter(|_| !SEPARATORS.iter().any(|s| s.0 == self.o.sep)) {
            if c.is_ascii() {
                self.o.sep = c;
            }
        }
        self.o.from = self.row.text.trim().parse::<u32>().map_or(0, |n| n.saturating_sub(1));
        self.view = csv::fields(&self.sample, &self.o, PREVIEW_ROWS);
        let n = self.view.iter().map(Vec::len).max().unwrap_or(0);
        self.column = self.column.min(n.saturating_sub(1));
    }
    fn change_kind(&mut self, c: usize) {
        if self.o.kinds.len() <= c {
            self.o.kinds.resize(c + 1, ColumnKind::Standard);
        }
        self.o.kinds[c] = self.o.kinds[c].next();
        self.column = c;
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
        let doubt = || {
            use std::io::Read;
            let mut b = vec![];
            let ok = std::fs::File::open(path).and_then(|f| f.take(64 * 1024).read_to_end(&mut b)).is_ok();
            ok && csv::detect(&b).1 && !(tabs && b.contains(&b'\t'))
        };
        if !requested && !doubt() {
            return false;
        }
        let Ok(bytes) = std::fs::read(path) else { return false };
        let (mut o, _) = csv::detect(&bytes);
        if tabs && bytes.contains(&b'\t') {
            o.sep = b'\t';
        }
        let other = TextField::new(&if SEPARATORS.iter().any(|x| x.0 == o.sep) { String::new() } else { (o.sep as char).to_string() });
        let row = TextField::new(&(o.from + 1).to_string());
        let mut p = PanelCsv { tab: self.current_tab(), focus: None, other, row, path: path.to_path_buf(), bytes, o, sample: String::new(), view: vec![], column: 0, from_col: 0, output: false };
        p.redo(true);
        self.data.panel = Some(Panel::Csv(Box::new(p)));
        true
    }
    /// Data > CSV options: how sheets are written when saved as CSV.
    pub(super) fn output_options(&mut self) {
        let s = self.data.output.clone();
        let o = Options { sep: s.sep, quotes: Some(b'"'), code: s.code, from: 0, point: s.always_quote, join: false, kinds: vec![] };
        let own = if SEPARATORS.iter().any(|x| x.0 == s.sep) { String::new() } else { (s.sep as char).to_string() };
        let other = TextField::new(&own);
        let p = PanelCsv { tab: self.current_tab(), focus: None, other, row: TextField::new("1"), path: PathBuf::new(), bytes: vec![], o, sample: String::new(), view: vec![], column: 0, from_col: 0, output: true };
        self.data.panel = Some(Panel::Csv(Box::new(p)));
    }
    pub(super) fn csv_action(&mut self, a: DataAction) {
        let Some(Panel::Csv(p)) = &mut self.data.panel else { return };
        p.focus = None;
        let mut decode = false;
        match a {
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
                let i = ENCODINGS.iter().position(|c| c.0 == p.o.code).unwrap_or(0);
                p.o.code = ENCODINGS[(i + 1) % ENCODINGS.len()].0;
                decode = true;
            }
            DataAction::CsvKind(c) => p.change_kind(c as usize),
            _ => {}
        }
        if !p.output {
            p.redo(decode);
        }
    }
    pub(super) fn accept_csv(&mut self) {
        let Some(Panel::Csv(p)) = &mut self.data.panel else { return };
        if !p.output {
            p.redo(false);
        }
        let other_sep_char = p.other.text.bytes().next();
        if p.o.sep == 0 {
            match other_sep_char.filter(u8::is_ascii) {
                Some(c) => p.o.sep = c,
                None => return self.notify("Escribe el separador, un solo carácter"),
            }
        }
        let Some(Panel::Csv(p)) = self.data.panel.take() else { return };
        if p.output {
            self.data.output = Output { sep: p.o.sep, code: p.o.code, always_quote: p.o.point };
            return self.notify("Las hojas se guardarán así como CSV");
        }
        let name = p.path.file_stem().map_or("Datos".into(), |n| n.to_string_lossy().into_owned());
        match csv::import(&p.bytes, &p.o, &name) {
            Ok((l, e)) => {
                let title = p.path.file_name().map_or(name.clone(), |n| n.to_string_lossy().into_owned());
                self.add_tab(title, View::Sheet(Box::new(SheetView::fresh(l))));
                if let Some(t) = self.tabs.last_mut() {
                    t.editor = Some(e);
                }
            }
            Err(e) => self.notify(e),
        }
    }
    pub(super) fn csv_key(&mut self, k: Key, m: Mods, text: Option<&str>) {
        let Some(Panel::Csv(p)) = &mut self.data.panel else { return };
        if let Some(i) = p.focus.filter(|_| !matches!(k, Key::Enter | Key::Esc | Key::Tab)) {
            let c = if i == 0 { &mut p.other } else { &mut p.row };
            c.key(k, m, text);
            if !p.output {
                p.redo(false);
            }
            return;
        }
        match k {
            Key::Esc if p.focus.is_some() => p.focus = None,
            Key::Esc => self.data.panel = None,
            Key::Enter => self.accept_csv(),
            Key::Tab => {
                p.focus = match p.focus {
                    None if !p.output => Some(1),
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
            if p.column < p.from_col {
                p.from_col = p.column;
            }
        }
    }
    pub(super) fn paint_csv(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Panel::Csv(p)) = &self.data.panel else { return };
        let (op, output, focus, other, row, view, column, from_col) = (p.o.clone(), p.output, p.focus, p.other.clone(), p.row.clone(), p.view.clone(), p.column, p.from_col);
        let title = if output { "Opciones al guardar como CSV".to_string() } else { trf!("Importar {}", p.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())) };
        let height = if output { 170. } else { HEIGHT };
        // Wide enough for the longest language.
        let code = ENCODINGS.iter().find(|c| c.0 == op.code).map_or("UTF-8", |c| c.1);
        let q = match op.quotes {
            Some(b'"') => "Dobles \"",
            Some(_) => "Simples '",
            None => "Ninguna",
        };
        let mut long = |v: &[&str], more: f32| v.iter().map(|s| self.width(s, SIZE, false)).sum::<f32>() + more;
        let separators = SEPARATORS.iter().map(|s| long(&[s.1], 34.)).sum::<f32>() + long(&["Separador:", "Otro"], 90.);
        let second = long(&["Codificación:", code, " ▸"], 68.) + if output { long(&["Comillas en todos los textos"], 46.) } else { long(&["Comillas:", q, " ▸", "Desde la fila:"], 132.) };
        let width = if output { 560f32 } else { WIDTH }.max(separators).max(second).min(aw - 8.);
        let (x, y) = self.panel_frame(o, aw, ah, width, height, &title, t);
        let mut yy = y + 36.;
        // Separators.
        let mut xx = x + 12.;
        xx += self.label(o, "Separador:", xx, yy + 11., SIZE, t.muted, false) + 10.;
        let other_sep = !SEPARATORS.iter().any(|s| s.0 == op.sep);
        for (i, (c, s)) in SEPARATORS.iter().enumerate() {
            xx += self.panel_option(o, xx, yy, s, op.sep == *c, Action::Data(DataAction::CsvSep(i as u8)), t);
        }
        xx += self.panel_option(o, xx, yy, "Otro", other_sep, Action::Data(DataAction::CsvSep(9)), t);
        self.panel_field(o, &other, [xx, yy - 1., 34., 24.], 0, focus == Some(0), t);
        yy += 30.;
        // Encoding and quotes.
        let mut xx = x + 12.;
        xx += self.label(o, "Codificación:", xx, yy + 11., SIZE, t.muted, false) + 8.;
        xx += self.button(o, &format!("{code} ▸"), xx, yy - 1., 24., Action::Data(DataAction::CsvEncoding), t) + 16.;
        if output {
            self.panel_checkbox(o, xx, yy, "Comillas en todos los textos", op.point, Action::Data(DataAction::CsvOption(2)), t);
        } else {
            xx += self.label(o, "Comillas:", xx, yy + 11., SIZE, t.muted, false) + 8.;
            xx += self.button(o, &format!("{q} ▸"), xx, yy - 1., 24., Action::Data(DataAction::CsvOption(1)), t) + 16.;
            xx += self.label(o, "Desde la fila:", xx, yy + 11., SIZE, t.muted, false) + 8.;
            self.panel_field(o, &row, [xx, yy - 1., 60., 24.], 1, focus == Some(1), t);
            yy += 30.;
            let mut xx = x + 12.;
            xx += self.panel_checkbox(o, xx, yy, "Juntar separadores", op.join, Action::Data(DataAction::CsvOption(0)), t);
            self.panel_checkbox(o, xx, yy, "Decimales con punto (1.5)", op.point, Action::Data(DataAction::CsvOption(2)), t);
            yy += 30.;
            self.csv_preview(o, x + 12., yy, width - 24., &op, &view, column, from_col, t);
            self.label(o, "Pulsa el título de una columna, o Espacio, para cambiar su tipo. ← → eligen columna.", x + 12., y + height - 52., 12., t.muted, false);
        }
        let w = self.button(o, "Aceptar", x + 8., y + height - 38., 30., Action::Data(DataAction::Accept), t);
        self.button(o, "Cancelar", x + 14. + w, y + height - 38., 30., Action::Data(DataAction::Cancel), t);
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
            self.clipped(o, &format!("{} · {}", ::spreadsheet::letters(c as u32), k.name()), header[0] + 4., header[1] + 11., cw - 10., 12., t.text);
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
