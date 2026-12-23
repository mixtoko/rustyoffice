//! Sorting paragraphs, by all their text or by the parts it has, and the rows of a table.
use super::data::sort_dialog::{key_rows, touch_key, Keys};
use super::data::KEYS;
use super::*;
use document::edit::SortBy;

const HEADER: u8 = 1;
const NUMERIC: u8 = 2;
const CASE: u8 = 3;
const BETWEEN: u8 = 4;
/// The most parts or columns that are offered.
const PARTS: usize = 63;
const BETWEENS: [(&str, char); 5] = [("Tabulación", '\t'), ("Punto y coma", ';'), ("Coma", ','), ("Espacio", ' '), ("Barra vertical", '|')];

struct Sort {
    /// Rows of a table, with the first cells; if not, the text of some paragraphs.
    table: bool,
    texts: Vec<String>,
    keys: Keys,
    header: bool,
    numeric: bool,
    case: bool,
    between: usize,
    /// Changes are being recorded, and this one is not.
    recording: bool,
}
impl App {
    /// For the rows of the table with the cursor, or for the chosen paragraphs.
    pub(in super::super) fn open_sort_text(&mut self, table: bool) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let found = match self.view() {
            Some(View::Word(v)) => v.current_selection().and_then(|s| v.with_editor(|e| if table { (e.table_columns(s.1.p), e.column_of(s.1.p).unwrap_or(0)) } else { (e.first_texts(s), 0) })),
            _ => None,
        };
        let Some((texts, column)) = found else { return self.notify("Pon el cursor en el texto del documento") };
        if table && texts.is_empty() {
            return self.notify("El cursor no está en una tabla");
        }
        let mut keys = [(0, false); KEYS];
        keys[0].0 = if table { column.min(PARTS - 1) + 1 } else { 1 };
        // What most of them have.
        let half = texts.len().div_ceil(2).max(1);
        let between = if table { 0 } else { [0, 1, 4].into_iter().find(|b| texts.iter().filter(|t| t.contains(BETWEENS[*b].1)).count() >= half).unwrap_or(0) };
        let recording = matches!(self.view(), Some(View::Word(v)) if v.editor().is_some_and(|e| e.doc.track_changes));
        self.open_dialog(Box::new(Sort { table, texts, keys, header: table, numeric: table, case: false, between, recording }), vec![], HEADER);
    }
}
impl Sort {
    /// What it can be sorted by, after «none».
    fn names(&self) -> Vec<String> {
        let mut v = vec![crate::lang::tr("(ninguna)").to_string()];
        let short = |t: &str| t.trim().chars().take(24).collect::<String>();
        let name = |i: usize, t: &str| {
            let n = if self.table { trf!("Columna {}", i + 1) } else { trf!("Parte {}", i + 1) };
            if self.header && !t.trim().is_empty() { format!("{} ({})", short(t), i + 1) } else { n }
        };
        if self.table {
            v.extend(self.texts.iter().take(PARTS).enumerate().map(|(i, t)| name(i, t)));
        } else {
            v.push(crate::lang::tr("Todo el párrafo").to_string());
            let c = BETWEENS[self.between].1;
            let count = self.texts.iter().map(|t| t.split(c).count()).max().unwrap_or(1).min(PARTS);
            if count > 1 {
                let first: Vec<&str> = self.texts.first().map(|t| t.split(c).collect()).unwrap_or_default();
                v.extend((0..count).map(|i| name(i, first.get(i).copied().unwrap_or(""))));
            }
        }
        v
    }
}
impl Content for Sort {
    fn title(&self) -> String {
        if self.table { "Ordenar filas" } else { "Ordenar párrafos" }.into()
    }
    fn width(&self) -> f32 {
        460.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let check = |id: u8, s: &str, on: bool| vec![Control::Checkbox { id, text: s.into(), on }];
        let mut v = vec![];
        if !self.table {
            v.push(vec![Control::Label("Separación entre las partes".into()), Control::Dropdown { id: BETWEEN, width: 150., options: BETWEENS.iter().map(|b| b.0.into()).collect(), selected: self.between }]);
        }
        v.push(check(HEADER, if self.table { "La primera fila es la cabecera" } else { "El primer párrafo es el encabezado" }, self.header));
        v.extend(key_rows(&self.names(), &self.keys));
        v.push(check(NUMERIC, "Por los números del principio", self.numeric));
        v.push(check(CASE, "Distinguir mayúsculas y minúsculas", self.case));
        if self.recording {
            v.push(vec![Control::Muted("El orden nuevo no queda en el registro de cambios.".into())]);
        }
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(HEADER) => self.header = !self.header,
            Act::Toggle(NUMERIC) => self.numeric = !self.numeric,
            Act::Toggle(CASE) => self.case = !self.case,
            Act::Choose(BETWEEN, i) => {
                self.between = i as usize % BETWEENS.len();
                // The parts are others.
                self.keys = [(0, false); KEYS];
                self.keys[0].0 = 1;
            }
            a => {
                touch_key(&mut self.keys, &a);
            }
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        // The first one of a text is all of it.
        let which = |c: usize| if self.table { Some(c - 1) } else { c.checked_sub(2) };
        let keys = self.keys.iter().filter(|k| k.0 > 0).map(|k| (which(k.0), k.1)).collect();
        let how = SortBy { keys, between: BETWEENS[self.between].1, numeric: self.numeric, match_case: self.case, header: self.header };
        let table = self.table;
        app.edit_word(|e, s| if table { e.sort_table(s.1, &how) } else { e.sort_paragraphs(s, &how) });
        Ok(())
    }
}
