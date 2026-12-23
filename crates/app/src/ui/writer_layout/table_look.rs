//! Table Style of RustyWriter: the styles of the document and a set of our own, with a sample of
//! each and which of its parts are used.
use super::*;
use crate::ui::dialog::{Act, CellLook, Content, Control, Dialog};
use document::edit::{LookInfo, LookKind, TableLook, LOOK_KINDS};
use document::{Block, Table};

const STYLE: u8 = 1;
/// The six parts, in the order of `TableLook::parts`.
const PARTS: u8 = 10;
const NAMES: [&str; 6] = ["Fila de encabezado", "Fila de totales", "Primera columna", "Última columna", "Filas con bandas", "Columnas con bandas"];
const CLEAN: u8 = 20;
/// In the order of `LOOK_KINDS`.
const KINDS: [&str; 6] = ["Cuadrícula y encabezado", "Cuadrícula clara", "Bandas", "Relleno", "Cuadrícula", "Líneas horizontales"];

pub(in crate::ui) fn kind_name(k: LookKind, color: usize) -> String {
    let i = LOOK_KINDS.iter().position(|x| *x == k).unwrap_or(0);
    let kind = crate::lang::tr(KINDS[i]);
    match color {
        _ if matches!(k, LookKind::Plain | LookKind::Lines) => kind.to_string(),
        0 => format!("{kind} · {}", crate::lang::tr("Gris")),
        n => format!("{kind} · {}", trf!("Énfasis {}", n)),
    }
}

struct Choose {
    list: Vec<LookInfo>,
    names: Vec<String>,
    /// Of `list`, after the one for no style.
    at: usize,
    parts: [bool; 6],
    clean: bool,
    before: TableLook,
    sample: Vec<Vec<CellLook>>,
}
impl Choose {
    fn look(&self) -> TableLook {
        TableLook { style: self.at.checked_sub(1).and_then(|i| self.list.get(i)).map(|x| x.style.clone()).unwrap_or_default(), parts: self.parts }
    }
    fn draw(&mut self, app: &mut App) {
        let look = self.look();
        let t = app.vw_layout().and_then(|v| v.with_editor_mut(|e| e.sample_table(&look, 7, 5))).flatten();
        self.sample = t.map(|t| looks(&t)).unwrap_or_default();
    }
}
/// What a table read from a document looks like.
pub(in crate::ui) fn looks(t: &Table) -> Vec<Vec<CellLook>> {
    let line = |s: &Option<document::Side>| s.as_ref().map(|s| (s.thickness, s.color));
    let cell = |c: &document::Cell| {
        let letters = c.blocks.iter().find_map(|b| if let Block::Paragraph(p) = b { p.chunks.first() } else { None });
        CellLook { fill: c.background, borders: [line(&c.borders[0]), line(&c.borders[1]), line(&c.borders[2]), line(&c.borders[3])], color: letters.and_then(|l| l.prop.color), bold: letters.is_some_and(|l| l.prop.bold) }
    };
    t.rows.iter().map(|r| r.cells.iter().map(cell).collect()).collect()
}
impl Content for Choose {
    fn title(&self) -> String {
        "Estilo de tabla".into()
    }
    fn width(&self) -> f32 {
        580.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::List { id: STYLE, width: 270., rows: 9, options: self.names.clone(), selected: self.at }, Control::TableSample(self.sample.clone())]];
        for pair in [[0, 2], [1, 3], [4, 5]] {
            v.push(pair.iter().map(|k| Control::Column(278., vec![vec![Control::Checkbox { id: PARTS + *k as u8, text: NAMES[*k].into(), on: self.parts[*k] }]])).collect());
        }
        v.push(vec![Control::Checkbox { id: CLEAN, text: "Quitar los colores y bordes propios de las celdas".into(), on: self.clean }]);
        v
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(STYLE, i) => self.at = (i as usize).min(self.list.len()),
            Act::Toggle(CLEAN) => self.clean = !self.clean,
            Act::Toggle(k) if (PARTS..PARTS + 6).contains(&k) => self.parts[(k - PARTS) as usize] ^= true,
            _ => return,
        }
        self.draw(app);
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let (look, clean) = (self.look(), self.clean);
        // Without another style, what the cells have of their own is not touched.
        let clean = clean && look.style != self.before.style;
        if look != self.before {
            app.edit_word(|e, s| e.set_table_look(s, &look, clean));
        }
        Ok(())
    }
}
impl App {
    pub(super) fn open_table_look(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(v) = self.vw_layout() else { return };
        let Some(s) = v.current_selection() else { return };
        let Some(before) = v.with_editor(|e| e.table_look(s.1.p)).flatten() else {
            return self.notify(crate::lang::tr("Pon el cursor en una celda de una tabla"));
        };
        let list = v.with_editor_mut(|e| e.table_looks(&before.style)).unwrap_or_default();
        let names = std::iter::once(crate::lang::tr("Ninguno").to_string())
            .chain(list.iter().map(|x| {
                let name = x.own.map_or_else(|| x.name.clone(), |(k, c)| kind_name(k, c));
                if x.in_document { format!("{name}\t{}", crate::lang::tr("en el documento")) } else { name }
            }))
            .collect();
        let at = list.iter().position(|x| x.style == before.style).map_or(0, |i| i + 1);
        let mut c = Choose { list, names, at, parts: before.parts, clean: true, before, sample: vec![] };
        c.draw(self);
        self.open_dialog(Box::new(c), vec![], STYLE);
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn chosen_from_the_sample() {
        let mut b = Bench::new();
        b.action(Action::NewDocument);
        b.app.open_table_look();
        assert!(b.app.dialog.is_none());
        b.app.make(Action::Table(4, 3));
        b.paint();
        b.app.open_table_look();
        b.paint();
        let sample = |b: &Bench| {
            let d = b.app.dialog.as_ref().unwrap();
            let Control::TableSample(v) = d.content().rows(d).remove(0).remove(1) else { panic!() };
            v
        };
        let names = |b: &Bench| {
            let d = b.app.dialog.as_ref().unwrap();
            let Control::List { options, .. } = d.content().rows(d).remove(0).remove(0) else { panic!() };
            options
        };
        assert!(names(&b).len() > 20);
        let plain = sample(&b);
        let i = names(&b).iter().position(|n| *n == kind_name(LookKind::Grid, 2)).unwrap();
        b.app.dialog_action(Act::Choose(STYLE, i as u16));
        b.paint();
        let grid = sample(&b);
        assert!(grid != plain && grid[0][0].fill.is_some() && grid[0][1].bold && grid[1][1].fill != grid[2][1].fill);
        b.app.dialog_action(Act::Toggle(PARTS));
        assert!(sample(&b)[0][0].fill != grid[0][0].fill);
        b.app.dialog_action(Act::Toggle(PARTS));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        b.paint();
        let fill = |b: &mut Bench| {
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            v.document().unwrap().sections[0].blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t.rows[0].cells[0].background) } else { None }).unwrap()
        };
        assert_eq!(fill(&mut b), grid[0][0].fill);
        // It is now one of the document, and the one chosen.
        b.app.open_table_look();
        assert!(names(&b).iter().filter(|n| n.contains('\t')).count() == 1);
        b.app.dialog_action(Act::Choose(STYLE, 0));
        b.app.dialog_action(Act::Accept);
        assert_eq!(fill(&mut b), None);
    }
}
