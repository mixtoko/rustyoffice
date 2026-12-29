//! Defined names: the Name Box left of the formula bar and the Manage Names dialog (Ctrl+F3).
//!
//! The Name Box shows the address of the selection, or its name if it has one. Typing a
//! reference or a name there goes to it; typing a new name defines it for the selection.
use super::*;
use ::spreadsheet::names;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Cmd {
    /// Click on the box: start typing in it.
    Rect,
    /// The arrow: the list of names.
    Menu,
    /// Go to a name of that list.
    GoTo(u16),
}
/// Names compared with the selection on every frame, at most.
const MAX_COMPARE: usize = 200;
const BOX_WIDTH: f32 = 126.;

const NAME: u8 = 1;
const REF: u8 = 2;
const SCOPE: u8 = 3;
const LIST: u8 = 10;
const ADD: u8 = 20;
const CHANGE: u8 = 21;
const REMOVE: u8 = 22;

/// What the list of the Name Box offers: the names of ranges and the tables.
fn box_names(l: &::spreadsheet::Workbook, here: usize) -> Vec<String> {
    let mut v: Vec<String> = names::visible(l).iter().filter(|n| names::range_of(l, &n.formula, n.sheet.unwrap_or(here)).is_some()).map(|n| n.name.clone()).collect();
    v.extend(l.table_names());
    v.truncate(60);
    v
}

impl App {
    pub(in super::super) fn name_op(&mut self, a: Cmd) {
        match a {
            Cmd::Rect => {
                if !self.confirm_cell(0, 0) {
                    return;
                }
                let t = self.box_text().unwrap_or_default();
                let mut c = TextField::new(&t);
                c.all();
                self.data.bbox = Some(c);
                self.focus = Some(FieldId::Rect);
            }
            Cmd::Menu => {
                let Some(v) = self.sheet_view() else { return };
                let list = box_names(&v.workbook, v.idx);
                let mut o: Vec<bar::Choice> = list.into_iter().enumerate().map(|(i, n)| op(crate::lang::own(&n), "", Action::Dialog(Act::Name(Cmd::GoTo(i as u16))))).collect();
                if o.is_empty() {
                    o.push(op("(no hay nombres)", "", Action::Cancelled));
                }
                o.extend([rule(), op("Gestionar nombres…", "Ctrl+F3", Action::Dialog(Act::Open(Open::Names)))]);
                let y = TAB_HEIGHT + BAR_HEIGHT + self.format_height() + self.formula_height();
                self.open_menu(0., y, o);
            }
            Cmd::GoTo(i) => {
                let Some(v) = self.sheet_view() else { return };
                let n = box_names(&v.workbook, v.idx).into_iter().nth(i as usize);
                if let Some(n) = n {
                    let r = self.go_or_define(&n);
                    self.notify(r.unwrap_or_else(|e| e));
                }
            }
        }
    }
    /// The address of the selection, or the name that stands for exactly it.
    fn box_text(&self) -> Option<String> {
        let Some(View::Sheet(v)) = self.view() else { return None };
        let (r, _) = v.selection()?;
        let l = &v.workbook;
        if l.names.len() <= MAX_COMPARE {
            // Cheap enough for every frame: no sorting, no name lookups.
            let own = |n: &&::spreadsheet::Name| !n.name.starts_with('_') && n.sheet.is_none_or(|h| h == v.idx);
            if let Some(n) = l.names.iter().filter(own).find(|n| names::range_of_ref(l, &n.formula, v.idx) == Some((v.idx, r))) {
                return Some(n.name.clone());
            }
            let data = |t: &&::spreadsheet::Table| t.data().is_some_and(|(f0, f1)| ::spreadsheet::Range { f0, f1, ..t.range } == r);
            if let Some(t) = l.sheets.get(v.idx).and_then(|h| h.tables.iter().find(data)) {
                return Some(t.name.clone());
            }
        }
        None
    }
    /// Paints the Name Box: the field while typing, otherwise `cell` or the name.
    pub(in super::super) fn paint_box(&mut self, o: &mut Vec<Command>, cell: &str, y: f32, t: &Theme) {
        if self.data.bbox.is_some() && self.focus != Some(FieldId::Rect) {
            self.data.bbox = None;
        }
        let h = FORMULA_HEIGHT;
        let arrow_x = BOX_WIDTH - 18.;
        match self.data.bbox.clone() {
            Some(c) => {
                let bbox = [4., y + 2., arrow_x - 6., h - 4.];
                o.push(Command::Rect { x: bbox[0], y: bbox[1], w: bbox[2], h: bbox[3], color: t.field });
                o.extend(render::frame(bbox[0], bbox[1], bbox[2], bbox[3], 1., t.accent));
                let face = self.fonts.find("Carlito", false, false);
                let e = self.paint_field(o, &c, [bbox[0] + 4., bbox[1], bbox[2] - 8., bbox[3]], &face, SIZE, t.text, t);
                self.drawn_fields.push((FieldId::Rect, e));
                self.areas.push((bbox, Action::TextField(FieldId::Rect)));
            }
            None => {
                let s = self.box_text().unwrap_or_else(|| cell.to_string());
                self.raw_clipped(o, &s, 10., y + h / 2., arrow_x - 14., SIZE, t.text);
                self.areas.push(([0., y, arrow_x, h], Action::Dialog(Act::Name(Cmd::Rect))));
            }
        }
        arrow(o, arrow_x + 6., y + h / 2., t.muted);
        self.areas.push(([arrow_x, y, 18., h], Action::Dialog(Act::Name(Cmd::Menu))));
    }
    /// Keys while the Name Box has the focus; `None` if it does not.
    /// Also Ctrl+F3, which opens Manage Names.
    pub(in super::super) fn box_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        if self.focus != Some(FieldId::Rect) {
            if k == Key::F3 && m.ctrl && self.dialog.is_none() && matches!(self.view(), Some(View::Sheet(_))) {
                self.open_names();
                return Some(None);
            }
            return None;
        }
        let c = self.data.bbox.as_mut()?;
        match k {
            Key::Enter => {
                let t = c.text.clone();
                self.data.bbox = None;
                self.focus = None;
                match self.go_or_define(&t) {
                    Ok(s) if !s.is_empty() => self.notify(s),
                    Ok(_) => {}
                    Err(e) => self.notify(e),
                }
            }
            Key::Esc | Key::Tab => {
                self.data.bbox = None;
                self.focus = None;
            }
            Key::Char('v') if m.ctrl => return Some(Some(WindowCommand::Paste)),
            Key::Char('c') if m.ctrl => return Some(Some(WindowCommand::Copy(c.selected().to_string()))),
            _ => {
                c.key(k, m, text);
            }
        }
        Some(None)
    }
    pub(in super::super) fn paste_box(&mut self, s: &str) -> bool {
        match (self.focus, &mut self.data.bbox) {
            (Some(FieldId::Rect), Some(c)) => {
                c.insert(&s.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()).take(255).collect::<String>());
                true
            }
            _ => false,
        }
    }
    /// Goes to a name or reference; a new valid name is defined for the selection.
    fn go_or_define(&mut self, text: &str) -> Result<String, String> {
        let v = self.sheet_view().ok_or("")?;
        let at = v.selection().map_or((0, 0), |s| s.1);
        let t = &::spreadsheet::r1c1::reference(text.trim(), at);
        if t.is_empty() {
            return Ok(String::new());
        }
        if let Some((h, r)) = names::range_of(&v.workbook, t, v.idx) {
            if v.workbook.sheets.get(h).is_some_and(|h| h.hidden) {
                return Err("Está en una hoja oculta".into());
            }
            if h != v.idx {
                v.go_to_sheet(h);
            }
            v.go_to_cell(r.f0, r.c0);
            v.choose(r);
            return Ok(String::new());
        }
        // Several ranges of this sheet, as LibreOffice (`~`) or Excel (`,`) write them.
        if t.contains([';', ',', '~']) {
            let all: Option<Vec<_>> = t.split([';', ',', '~']).map(|x| names::range_of(&v.workbook, x.trim(), v.idx).filter(|r| r.0 == v.idx).map(|r| r.1)).collect();
            if let Some(all) = all {
                let last = all[all.len() - 1];
                v.go_to_cell(last.f0, last.c0);
                v.choose_many(&all);
                return Ok(String::new());
            }
        }
        if v.workbook.name(t, v.idx).is_some() {
            return Err(trf!("«{}» no se refiere a un rango", t));
        }
        names::valid(t).map_err(|_| trf!("«{}» no es una referencia ni un nombre válido", t))?;
        let (i, r, _) = self.active().ok_or("")?;
        let v = self.sheet_view().ok_or("")?;
        let cell_ref = names::absolute_ref(&v.workbook, i, r);
        self.edit(|e, v| e.define_name(&mut v.workbook, None, t, None, &cell_ref)).ok_or_else(|| conditional::note(self))?;
        Ok(trf!("Nombre «{}» definido para {}", t, ::spreadsheet::r1c1::shown_reference(&cell_ref)))
    }
    /// Opens Manage Names, ready to define one for the selection.
    pub(in super::super) fn open_names(&mut self) {
        if !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, r, _)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let cell_ref = format!("={}", names::absolute_ref(&v.workbook, i, r));
        let mut g = Manager { list: vec![], selected: usize::MAX, scope: 0, sheets: v.workbook.sheets.iter().map(|h| h.name.clone()).collect() };
        g.reread(&v.workbook);
        self.open_dialog(Box::new(g), vec![(NAME, String::new()), (REF, ::spreadsheet::r1c1::shown(cell_ref, (0, 0)))], NAME);
    }
}

/// Manage Names: the list, and the name, reference and scope being edited.
struct Manager {
    /// Name, scope and what it refers to, in Spanish.
    list: Vec<(String, Option<usize>, String)>,
    selected: usize,
    /// 0 is the workbook; k is sheet k - 1.
    scope: usize,
    sheets: Vec<String>,
}
impl Manager {
    fn reread(&mut self, l: &::spreadsheet::Workbook) {
        self.list = names::visible(l).iter().map(|n| (n.name.clone(), n.sheet, ::spreadsheet::r1c1::shown(format!("={}", l.books.local(&n.formula)), (0, 0)))).collect();
    }
    fn scope(&self, h: Option<usize>) -> String {
        match h {
            None => crate::lang::tr("Libro").to_string(),
            Some(h) => self.sheets.get(h).cloned().unwrap_or_default(),
        }
    }
    fn make(&mut self, app: &mut App, d: &mut Dialog, b: u8) -> Result<(), String> {
        let (name, cell_ref) = (d.text(NAME).trim().to_string(), ::spreadsheet::r1c1::reference(d.text(REF), (0, 0)));
        let sheet = self.scope.checked_sub(1);
        let before = self.list.get(self.selected).map(|x| (x.0.clone(), x.1));
        let r = match b {
            ADD => app.edit(|e, v| {
                // Cells without their sheet are of the one that is seen.
                v.workbook.active = v.idx;
                e.define_name(&mut v.workbook, None, &name, sheet, &cell_ref)
            }),
            CHANGE => {
                let (n, h) = before.clone().ok_or("Elige en la lista el nombre que quieres cambiar")?;
                app.edit(|e, v| {
                    v.workbook.active = v.idx;
                    e.define_name(&mut v.workbook, Some((&n, h)), &name, sheet, &cell_ref)
                })
            }
            _ => {
                let (n, h) = before.clone().ok_or("Elige en la lista el nombre que quieres eliminar")?;
                app.edit(|e, v| e.remove_name(&mut v.workbook, &n, h))
            }
        };
        r.ok_or_else(|| conditional::note(app))?;
        d.kept();
        if let Some(v) = app.sheet_view() {
            self.reread(&v.workbook);
        }
        self.selected = match b {
            REMOVE => {
                d.set(NAME, "");
                usize::MAX
            }
            _ => self.list.iter().position(|x| x.0.eq_ignore_ascii_case(&name) && x.1 == sheet).unwrap_or(usize::MAX),
        };
        Ok(())
    }
}
impl Content for Manager {
    fn title(&self) -> String {
        "Gestionar nombres".into()
    }
    fn width(&self) -> f32 {
        620.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn enter(&self, d: &Dialog) -> Option<u8> {
        if !matches!(d.focus, NAME | REF) || !d.typed_in(&[NAME, REF]) || d.text(NAME).trim().is_empty() {
            return None;
        }
        // Another name is one more: the chosen one is not lost.
        let same = self.list.get(self.selected).is_some_and(|x| x.0.eq_ignore_ascii_case(d.text(NAME).trim()));
        Some(if same { CHANGE } else { ADD })
    }
    fn points(&self, id: u8) -> Points {
        match id {
            REF => Points::Name,
            _ => Points::No,
        }
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options: Vec<String> = if self.list.is_empty() {
            vec![crate::lang::tr("(no hay nombres)").to_string()]
        } else {
            self.list.iter().map(|(n, h, r)| format!("{n}   ·   {}   ·   {r}", self.scope(*h))).collect()
        };
        let mut scopes = vec![crate::lang::tr("Libro").to_string()];
        scopes.extend(self.sheets.iter().map(|h| crate::lang::own(h)));
        let rot = |s: &str| vec![Control::Label(s.into())];
        vec![
            vec![Control::List { id: LIST, width: 580., rows: 7, options, selected: self.selected.min(self.list.len()) }],
            vec![
                Control::Column(110., vec![rot("Nombre"), rot("Se refiere a"), rot("Ámbito")]),
                Control::Column(
                    470.,
                    vec![
                        vec![Control::TextField { id: NAME, width: 300. }],
                        vec![Control::TextField { id: REF, width: 460. }],
                        vec![Control::Dropdown { id: SCOPE, width: 220., options: scopes, selected: self.scope }],
                    ],
                ),
            ],
            vec![Control::Button { id: ADD, text: "Añadir".into() }, Control::Button { id: CHANGE, text: "Modificar".into() }, Control::Button { id: REMOVE, text: "Eliminar".into() }],
        ]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, i) if (i as usize) < self.list.len() => {
                self.selected = i as usize;
                let (n, h, r) = self.list[i as usize].clone();
                d.set(NAME, &n);
                d.set(REF, &r);
                d.kept();
                self.scope = h.map_or(0, |h| h + 1);
            }
            Act::Choose(SCOPE, i) => self.scope = (i as usize).min(self.sheets.len()),
            Act::Button(b @ (ADD | CHANGE | REMOVE)) => {
                d.note = self.make(app, d, b).err();
            }
            _ => {}
        }
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}
