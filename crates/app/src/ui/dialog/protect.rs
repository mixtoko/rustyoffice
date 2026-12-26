//! Protect and unprotect a sheet or the workbook structure, with an optional password.
use super::*;
use ::spreadsheet::allowed_ranges::{Allowed, Lock};
use ::spreadsheet::protection::{Permission, Permissions};
use ::spreadsheet::Range;

/// The options of the dialog, as LibreOffice and Excel name them.
const OPTIONS: [(Permission, &str); 12] = [
    (Permission::SelectLocked, "Seleccionar celdas protegidas"),
    (Permission::SelectUnlocked, "Seleccionar celdas sin proteger"),
    (Permission::FormatCells, "Dar formato a las celdas"),
    (Permission::FormatColumns, "Cambiar el ancho de las columnas"),
    (Permission::FormatRows, "Cambiar el alto de las filas"),
    (Permission::InsertColumns, "Insertar columnas"),
    (Permission::InsertRows, "Insertar filas"),
    (Permission::InsertHyperlinks, "Insertar hipervínculos"),
    (Permission::DeleteColumns, "Eliminar columnas"),
    (Permission::DeleteRows, "Eliminar filas"),
    (Permission::Sort, "Ordenar"),
    (Permission::Filter, "Usar el filtro automático"),
];
const KEY: u8 = 1;
const OTHER: u8 = 2;

struct Protect {
    /// The sheet, or `None` for the workbook structure.
    sheet: Option<usize>,
    name: String,
    permissions: Permissions,
}
impl Content for Protect {
    fn title(&self) -> String {
        match self.sheet {
            Some(_) => trf!("Proteger la hoja «{}»", self.name),
            None => "Proteger la estructura del libro".into(),
        }
    }
    fn width(&self) -> f32 {
        520.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let rot = |s: &str| vec![Control::Label(s.into())];
        let mut f = vec![
            vec![
                Control::Column(170., vec![rot("Contraseña"), rot("Repetir contraseña")]),
                Control::Column(250., vec![vec![Control::Key { id: KEY, width: 250. }], vec![Control::Key { id: OTHER, width: 250. }]]),
            ],
            vec![Control::Muted("Sin contraseña, cualquiera puede quitar la protección.".into())],
        ];
        match self.sheet {
            Some(_) => {
                f.push(vec![Control::Muted("Todos los usuarios de esta hoja pueden:".into())]);
                let column = |k: usize| OPTIONS.iter().enumerate().skip(k).step_by(2).map(|(j, (p, t))| vec![Control::Checkbox { id: 10 + j as u8, text: (*t).into(), on: self.permissions.allows(*p) }]).collect();
                f.push(vec![Control::Column(240., column(0)), Control::Column(240., column(1))]);
            }
            None => f.push(vec![Control::Muted("No se podrán añadir, eliminar, mover, ocultar ni renombrar hojas.".into())]),
        }
        f
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Toggle(k @ 10..=21) = a {
            let p = OPTIONS[(k - 10) as usize].0;
            self.permissions.set(p, !self.permissions.allows(p));
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let key = d.text(KEY).to_string();
        if key != d.text(OTHER) {
            d.set(OTHER, "");
            d.focus = OTHER;
            return Err("Las contraseñas no coinciden".into());
        }
        let p = self.permissions;
        let r = match self.sheet {
            Some(i) => app.edit(|e, v| e.protect_sheet(&mut v.workbook, i, &key, p)),
            None => app.edit(|e, v| e.protect_workbook(&mut v.workbook, &key)),
        };
        r.ok_or_else(|| conditional::note(app))?;
        app.notify(match self.sheet {
            Some(_) => "Hoja protegida: las celdas bloqueadas no se pueden cambiar",
            None => "Estructura del libro protegida",
        });
        Ok(())
    }
}

struct Unprotect {
    sheet: Option<usize>,
}
impl Content for Unprotect {
    fn title(&self) -> String {
        if self.sheet.is_some() { "Desproteger la hoja".into() } else { "Desproteger la estructura del libro".into() }
    }
    fn width(&self) -> f32 {
        400.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label(crate::lang::tr("Contraseña").to_string()), Control::Key { id: KEY, width: 260. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let key = d.text(KEY).to_string();
        let r = match self.sheet {
            Some(i) => app.edit(|e, v| e.unprotect_sheet(&mut v.workbook, i, &key)),
            None => app.edit(|e, v| e.unprotect_workbook(&mut v.workbook, &key)),
        };
        if r.is_none() {
            d.set(KEY, "");
            return Err(conditional::note(app));
        }
        app.notify(if self.sheet.is_some() { "Hoja desprotegida" } else { "Estructura del libro desprotegida" });
        Ok(())
    }
}

/// The ranges that will still be written when the sheet is protected.
struct Ranges {
    sheet: usize,
    list: Vec<Allowed>,
    selected: usize,
    /// No button has been used: accepting takes what is written as the first one.
    fresh: bool,
    /// The cursor.
    at: (u32, u32),
}
const LIST: u8 = 10;
const NAME: u8 = 11;
const AREAS: u8 = 12;
const ADD: u8 = 13;
const CHANGE: u8 = 14;
const DELETE: u8 = 15;
/// What the field of the password has while the range keeps the one it has: nobody knows which.
const SAME: &str = "\0\0\0\0\0\0";
impl Ranges {
    /// Puts in the fields those of the chosen one.
    fn fields(&self, d: &mut Dialog) {
        let Some(a) = self.list.get(self.selected) else { return };
        d.set(NAME, &a.name);
        d.set(AREAS, &a.areas.iter().map(|r| ::spreadsheet::r1c1::cells(*r)).collect::<Vec<_>>().join(" "));
        d.set(KEY, if matches!(a.lock, Lock::Key(_)) { SAME } else { "" });
    }
    /// The one that the fields say, on top of another.
    fn read(&self, d: &Dialog, on: Option<&Allowed>) -> Result<Allowed, String> {
        let name = d.text(NAME).trim().to_string();
        if name.is_empty() {
            return Err("Escribe un nombre".into());
        }
        let t = ::spreadsheet::r1c1::reference(d.text(AREAS), self.at).replace('$', "").to_uppercase();
        let areas = t.split([' ', ';', ',']).filter(|t| !t.is_empty()).map(Range::read).collect::<Option<Vec<_>>>().filter(|v| !v.is_empty());
        let areas = areas.ok_or("Escribe un rango, como A1:C10")?;
        let mut a = on.cloned().unwrap_or_else(|| Allowed::new(String::new(), vec![]));
        (a.name, a.areas) = (name, areas);
        // Something typed next to what stands for the one it has is a new one.
        let (typed, key) = (d.text(KEY), d.text(KEY).replace('\0', ""));
        let same = key.is_empty() && !typed.is_empty();
        if !same && !(key.is_empty() && a.lock == Lock::Users) {
            a.set_key(&key);
        }
        Ok(a)
    }
    fn is_taken(&self, name: &str, but: Option<usize>) -> bool {
        self.list.iter().enumerate().any(|(k, a)| Some(k) != but && a.name.to_lowercase() == name.to_lowercase())
    }
    fn put(&mut self, d: &Dialog, at: Option<usize>) -> Result<(), String> {
        let a = self.read(d, at.and_then(|k| self.list.get(k)))?;
        if self.is_taken(&a.name, at) {
            return Err("Ya hay un rango con ese nombre".into());
        }
        match at.and_then(|k| self.list.get_mut(k)) {
            Some(x) => *x = a,
            None => {
                self.list.push(a);
                self.selected = self.list.len() - 1;
            }
        }
        Ok(())
    }
}
impl Content for Ranges {
    fn title(&self) -> String {
        "Rangos editables de la hoja".into()
    }
    fn width(&self) -> f32 {
        470.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let rot = |s: &str| vec![Control::Label(s.into())];
        let line = |a: &Allowed| {
            let areas: String = a.areas.iter().take(20).map(|r| ::spreadsheet::r1c1::cells(*r)).collect::<Vec<_>>().join(" ").chars().take(40).collect();
            let more = match a.lock {
                Lock::None => String::new(),
                Lock::Key(_) => format!(" ({})", crate::lang::tr("con contraseña")),
                Lock::Users => format!(" ({})", crate::lang::tr("solo para algunos usuarios")),
            };
            format!("{}: {areas}{more}", a.name)
        };
        vec![
            vec![Control::Muted("Con la hoja protegida, aquí se podrá seguir escribiendo.".into())],
            vec![Control::List { id: LIST, width: 430., rows: 5, options: self.list.iter().map(line).collect(), selected: self.selected }],
            vec![
                Control::Column(150., vec![rot("Nombre"), rot("Celdas"), rot("Contraseña (opcional)")]),
                Control::Column(260., vec![vec![Control::TextField { id: NAME, width: 260. }], vec![Control::TextField { id: AREAS, width: 260. }], vec![Control::Key { id: KEY, width: 260. }]]),
            ],
            vec![Control::Button { id: ADD, text: "Añadir".into() }, Control::Button { id: CHANGE, text: "Cambiar rango".into() }, Control::Button { id: DELETE, text: "Quitar".into() }],
        ]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let r = match a {
            Act::Choose(LIST, k) => {
                self.selected = k as usize;
                self.fields(d);
                Ok(())
            }
            Act::Button(ADD) => {
                // The password that is not seen belongs to the other one.
                let key = d.text(KEY).replace('\0', "");
                d.set(KEY, &key);
                self.put(d, None)
            }
            Act::Button(CHANGE) if self.selected < self.list.len() => self.put(d, Some(self.selected)),
            Act::Button(DELETE) if self.selected < self.list.len() => {
                self.list.remove(self.selected);
                self.selected = self.selected.min(self.list.len().max(1) - 1);
                self.fields(d);
                Ok(())
            }
            _ => return,
        };
        self.fresh = false;
        d.note = r.err();
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if self.fresh {
            self.put(d, None)?;
            self.fresh = false;
        }
        let (i, v) = (self.sheet, self.list.clone());
        if app.sheet_view().and_then(|w| w.workbook.sheets.get(i).cloned()).is_some_and(|h| *h.allowed_ranges == *v) {
            return Ok(());
        }
        app.edit(|e, w| e.set_allowed_ranges(&mut w.workbook, i, v)).ok_or_else(|| conditional::note(app))
    }
}

/// Asks for the password of the range where something was going to be written.
struct RangeKey {
    sheet: usize,
    cell: (u32, u32),
}
impl Content for RangeKey {
    fn title(&self) -> String {
        "Este rango pide una contraseña".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label(crate::lang::tr("Contraseña").to_string()), Control::Key { id: KEY, width: 260. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let key = d.text(KEY).to_string();
        let (i, (f, c)) = (self.sheet, self.cell);
        let r = app.sheet_view().map_or(Ok(()), |v| v.workbook.open_range(i, f, c, &key));
        if r.is_err() {
            d.set(KEY, "");
        }
        r?;
        app.notify("Ya se puede escribir en este rango");
        Ok(())
    }
}

impl App {
    /// If a password would let that cell be written, asks for it.
    pub(in super::super) fn ask_range_key(&mut self, sheet: usize, cell: (u32, u32)) -> bool {
        let any = self.sheet_view().is_some_and(|v| v.workbook.asks_for_key(sheet, cell.0, cell.1));
        if any {
            self.open_dialog(Box::new(RangeKey { sheet, cell }), vec![(KEY, String::new())], KEY);
        }
        any
    }
    pub(super) fn open_allowed_ranges(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, r, at)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        if h.protected {
            return self.warn("Desprotege antes la hoja: sus rangos editables no se cambian mientras está protegida");
        }
        let d = Ranges { sheet, list: h.allowed_ranges.to_vec(), selected: 0, fresh: h.allowed_ranges.is_empty(), at };
        let name = (1..).map(|n| trf!("Rango{}", n)).find(|n| !d.is_taken(n, None)).unwrap_or_default();
        self.open_dialog(Box::new(d), vec![(NAME, name), (AREAS, ::spreadsheet::r1c1::cells(r)), (KEY, String::new())], NAME);
    }
    /// Menu entry that protects or unprotects sheet `i` (`None`: the workbook structure).
    pub(in super::super) fn protect_option(&mut self, i: Option<usize>) -> Option<bar::Choice> {
        let v = self.sheet_view()?;
        let opener = |a: Open| Action::Dialog(Act::Open(a));
        let k = i.map(|i| i.min(u16::MAX as usize) as u16);
        let protected = match i {
            Some(i) => v.workbook.sheets.get(i)?.protected,
            None => v.workbook.structure,
        };
        Some(match (i, protected) {
            (Some(_), false) => op("Proteger hoja…", "", opener(Open::Protect(k))),
            (Some(_), true) => op("Desproteger hoja…", "", opener(Open::Unprotect(k))),
            (None, false) => op("Proteger la estructura del libro…", "", opener(Open::Protect(None))),
            (None, true) => op("Desproteger la estructura del libro…", "", opener(Open::Unprotect(None))),
        })
    }
    /// Opens the dialog; unprotecting without a password needs none.
    pub(in super::super) fn open_protect(&mut self, i: Option<u16>, protect: bool) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let i = i.map(usize::from);
        let Some(v) = self.sheet_view() else { return };
        let (name, key) = match i {
            Some(i) => match v.workbook.sheets.get(i) {
                Some(h) => (h.name.clone(), h.keys.any()),
                None => return,
            },
            None => (String::new(), v.workbook.workbook_keys.any()),
        };
        if protect {
            let d = Protect { sheet: i, name, permissions: Permissions::default() };
            return self.open_dialog(Box::new(d), vec![(KEY, String::new()), (OTHER, String::new())], KEY);
        }
        if key {
            return self.open_dialog(Box::new(Unprotect { sheet: i }), vec![(KEY, String::new())], KEY);
        }
        let r = match i {
            Some(i) => self.edit(|e, v| e.unprotect_sheet(&mut v.workbook, i, "")),
            None => self.edit(|e, v| e.unprotect_workbook(&mut v.workbook, "")),
        };
        if r.is_some() {
            self.notify(if i.is_some() { "Hoja desprotegida" } else { "Estructura del libro desprotegida" });
        }
    }
}

impl App {
    /// Named commands of RustyCalc's sheet tools, for `--screenshot --script 'o:…'`.
    pub fn calc_cmd(&mut self, s: &str) -> Option<WindowCommand> {
        let a = match s.trim() {
            "proteger-hoja" => Open::Protect(self.sheet_view().map(|v| v.idx as u16)),
            "desproteger-hoja" => Open::Unprotect(self.sheet_view().map(|v| v.idx as u16)),
            "rangos-editables" => Open::AllowedRanges,
            "proteger-libro" => Open::Protect(None),
            "nombres" => Open::Names,
            "filtro-estandar" => Open::Standard(u32::MAX),
            "impresion-hoja" => Open::SheetPrint,
            _ => return self.calc_order(s),
        };
        self.dialog_action(Act::Open(a));
        None
    }
}
