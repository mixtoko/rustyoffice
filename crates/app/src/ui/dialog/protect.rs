//! Protect and unprotect a sheet or the workbook structure, with an optional password.
use super::*;
use ::spreadsheet::protection::{Permission, Permissions};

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

impl App {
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
            "proteger-libro" => Open::Protect(None),
            "nombres" => Open::Names,
            "filtro-estandar" => Open::Standard(u16::MAX),
            "impresion-hoja" => Open::SheetPrint,
            _ => return self.calc_order(s),
        };
        self.dialog_action(Act::Open(a));
        None
    }
}
