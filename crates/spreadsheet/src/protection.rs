//! Sheet and workbook protection, with or without a password, and what a protected sheet allows.
//!
//! In XLSX every flag of `sheetProtection` means "this is protected"; the ODS key of a document
//! that came from ODS travels in the `ro:` attributes, which Excel is told to ignore.
use crate::key::Keys;
use crate::edit::{err, Editor, R};
use crate::dump::{around, insert, ORDER};
use crate::{Workbook, Range};
use ooxml::tree::{Tree, Elem};
use ooxml::xml::Node;
use std::sync::Arc;

/// Namespace of RustyOffice's own attributes. Its declaration on the workbook marks a document
/// translated from ODS.
pub const NS: &str = "urn:rustyoffice:odf";
const NS_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// What a protected sheet still lets the user do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permissions(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    SelectLocked,
    SelectUnlocked,
    FormatCells,
    FormatColumns,
    FormatRows,
    InsertColumns,
    InsertRows,
    InsertHyperlinks,
    DeleteColumns,
    DeleteRows,
    Sort,
    Filter,
    PivotTables,
    Objects,
    Scenarios,
}
/// Every permission, its XLSX attribute and whether it is allowed when the attribute is missing.
pub const PERMISSIONS: [(Permission, &str, bool); 15] = [
    (Permission::SelectLocked, "selectLockedCells", true),
    (Permission::SelectUnlocked, "selectUnlockedCells", true),
    (Permission::FormatCells, "formatCells", false),
    (Permission::FormatColumns, "formatColumns", false),
    (Permission::FormatRows, "formatRows", false),
    (Permission::InsertColumns, "insertColumns", false),
    (Permission::InsertRows, "insertRows", false),
    (Permission::InsertHyperlinks, "insertHyperlinks", false),
    (Permission::DeleteColumns, "deleteColumns", false),
    (Permission::DeleteRows, "deleteRows", false),
    (Permission::Sort, "sort", false),
    (Permission::Filter, "autoFilter", false),
    (Permission::PivotTables, "pivotTables", false),
    (Permission::Objects, "objects", true),
    (Permission::Scenarios, "scenarios", true),
];
fn bit(p: Permission) -> u16 {
    1 << PERMISSIONS.iter().position(|x| x.0 == p).unwrap_or(0)
}
impl Default for Permissions {
    /// What Excel and Calc offer for a new protection: only selecting cells.
    fn default() -> Self {
        Permissions(bit(Permission::SelectLocked) | bit(Permission::SelectUnlocked))
    }
}
impl Permissions {
    pub fn allows(&self, p: Permission) -> bool {
        self.0 & bit(p) != 0
    }
    pub fn set(&mut self, p: Permission, on: bool) {
        if on {
            self.0 |= bit(p);
        } else {
            self.0 &= !bit(p);
        }
    }
    /// From the attributes of `sheetProtection`.
    pub fn read(attr: &dyn Fn(&str) -> Option<String>) -> Permissions {
        let mut p = Permissions(0);
        for (k, name, default) in PERMISSIONS {
            let is_protected = match attr(name).as_deref() {
                Some("1" | "true") => true,
                Some("0" | "false") => false,
                _ => !default,
            };
            p.set(k, !is_protected);
        }
        p
    }
}

/// Hashes from the attributes of `sheetProtection` or, with `workbook`, of `workbookProtection`.
pub fn read_keys(attr: &dyn Fn(&str) -> Option<String>, workbook: bool) -> Keys {
    Keys::read(attr, workbook)
}

/// Writes the hashes on the element. The `ro:` ones need the namespace on the root.
fn set_keys(e: &mut Elem, c: &Keys, workbook: bool) {
    for (k, v) in c.attributes(workbook) {
        e.set_attr(&k, &v);
    }
}
/// Declares the `ro:` namespace on the root and tells Excel to ignore it.
pub fn declare(root: &mut Elem) {
    if root.attr("xmlns:ro").is_none() {
        root.set_attr("xmlns:ro", NS);
    }
    let mc = match root.namespace(NS_MC) {
        Some(p) => p,
        None => {
            root.set_attr("xmlns:mc", NS_MC);
            "mc".into()
        }
    };
    let k = format!("{mc}:Ignorable");
    let v = root.attr(&k).unwrap_or_default();
    if !v.split_whitespace().any(|x| x == "ro") {
        root.set_attr(&k, v.split_whitespace().chain(["ro"]).collect::<Vec<_>>().join(" ").as_str());
    }
}

fn bad_key(c: &Keys, key: &str) -> R<()> {
    match c.opener(key) {
        Some(true) => Ok(()),
        Some(false) => Err("La contraseña no es correcta".into()),
        None => Err("Esta protección usa un cifrado que RustyOffice no conoce: quítala en Excel o Calc".into()),
    }
}

impl Editor {
    /// Translated from ODS: new passwords get the ODS hash too.
    fn from_odf(&mut self) -> bool {
        let p = self.workbook_part.clone();
        self.package.part(&p).is_ok_and(|b| {
            let n = b.len().min(4096);
            String::from_utf8_lossy(&b[..n]).contains(NS)
        })
    }
    fn edit_sheet(&mut self, l: &Workbook, i: usize, f: impl FnOnce(&mut Tree, &str)) -> R<()> {
        self.dump(l)?;
        let part = self.parts[i].clone();
        let x = crate::chunks::text(&self.package.part(&part).map_err(err)?).map_err(err)?;
        let (n, ()) = around(
            &x,
            |a, pre| {
                f(a, pre);
                Ok(())
            },
            |f, _, o| {
                o.push_str(f);
                Ok(())
            },
        )
        .map_err(err)?;
        self.package.set(&part, n.into_bytes());
        Ok(())
    }

    /// Protects the sheet; an empty password protects it without one.
    pub fn protect_sheet(&mut self, l: &mut Workbook, i: usize, key: &str, permissions: Permissions) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no se puede proteger".into());
        }
        if l.sheets.get(i).ok_or("No existe esa hoja")?.protected {
            return Err("La hoja ya está protegida".into());
        }
        let keys = Keys::new_items(key, self.from_odf());
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.edit_sheet(l, i, |a, pre| {
                a.root.remove("sheetProtection");
                let mut p = a.new(&format!("{pre}sheetProtection"));
                set_keys(&mut p, &keys, false);
                p.set_attr("sheet", "1");
                for (k, name, default) in PERMISSIONS {
                    if permissions.allows(k) != default {
                        p.set_attr(name, if permissions.allows(k) { "0" } else { "1" });
                    }
                }
                if keys.odf.is_some() {
                    declare(&mut a.root);
                }
                insert(&mut a.root, p, ORDER);
            })?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            (h.protected, h.permissions, h.keys) = (true, permissions, keys);
            Ok(())
        })
    }

    /// Removes the protection if `key` opens it (any text, when it has no password).
    pub fn unprotect_sheet(&mut self, l: &mut Workbook, i: usize, key: &str) -> R<()> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        if !h.protected {
            return Ok(());
        }
        bad_key(&h.keys, key)?;
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.edit_sheet(l, i, |a, _| {
                a.root.remove("sheetProtection");
            })?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            (h.protected, h.permissions, h.keys) = (false, Permissions::default(), Keys::default());
            Ok(())
        })
    }

    /// Locks the structure of the workbook: no sheet can be added, removed, renamed, moved or hidden.
    pub fn protect_workbook(&mut self, l: &mut Workbook, key: &str) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no se puede proteger".into());
        }
        if l.structure {
            return Err("La estructura del libro ya está protegida".into());
        }
        let keys = Keys::new_items(key, self.from_odf());
        self.whole(l, (l.active, Range::single(0, 0)), |s, l| {
            s.workbook_xml(|a| {
                let pre = match a.root.prefix() {
                    "" => String::new(),
                    p => format!("{p}:"),
                };
                a.root.remove("workbookProtection");
                let mut p = a.new(&format!("{pre}workbookProtection"));
                set_keys(&mut p, &keys, true);
                p.set_attr("lockStructure", "1");
                if keys.odf.is_some() {
                    declare(&mut a.root);
                }
                insert(&mut a.root, p, crate::tabs::WORKBOOK);
            })?;
            (l.structure, l.workbook_keys) = (true, keys);
            Ok(())
        })
    }

    pub fn unprotect_workbook(&mut self, l: &mut Workbook, key: &str) -> R<()> {
        if !l.structure {
            return Ok(());
        }
        bad_key(&l.workbook_keys, key)?;
        self.whole(l, (l.active, Range::single(0, 0)), |s, l| {
            s.workbook_xml(|a| {
                a.root.remove("workbookProtection");
            })?;
            (l.structure, l.workbook_keys) = (false, Keys::default());
            Ok(())
        })
    }

    /// Refuses a change of the sheets when the structure is locked.
    pub(crate) fn structure_unlocked(&self, l: &Workbook) -> R<()> {
        if l.structure {
            return Err("La estructura del libro está protegida".into());
        }
        Ok(())
    }
}

/// The ranges of `protectedRanges` that ask for nothing: not those with a password, nor those for
/// some users of a network.
pub(crate) fn open_ranges(n: &Node) -> Vec<Range> {
    /// More than these are not looked at: every cell written is looked for in them.
    const MOST: usize = 1000;
    let free = |r: &&Node| {
        let given = |k: &str| r.attr(k).is_some_and(|v| !v.is_empty());
        !["password", "hashValue", "algorithmName", "securityDescriptor"].iter().any(|k| given(k)) && r.child("securityDescriptor").is_none()
    };
    n.all_items("protectedRange").filter(free).filter_map(|r| r.attr("sqref")).flat_map(|s| s.split_whitespace()).take(MOST).filter_map(Range::read).collect()
}
impl Workbook {
    /// Whether the protection of `h` leaves that cell to be written, by its style or where it is.
    pub fn is_open(&self, h: &crate::Sheet, f: u32, c: u32) -> bool {
        !h.protected || self.is_open_as(h, f, c, h.style(f, c))
    }
    /// The same of a cell of a protected sheet whose style is known.
    pub fn is_open_as(&self, h: &crate::Sheet, f: u32, c: u32, style: u16) -> bool {
        self.styles.style(style).unlocked || h.open_ranges.iter().any(|r| r.contains(f, c))
    }
}

impl crate::Sheet {
    /// It is protected and does not let that be done.
    pub fn forbids(&self, p: Permission) -> bool {
        self.protected && !self.permissions.allows(p)
    }
}

/// Whether a protected sheet allows `p`. An unprotected one allows everything.
pub(crate) fn allowed(h: &crate::Sheet, p: Permission) -> R<()> {
    if h.forbids(p) {
        return Err("La hoja está protegida".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        Workbook::from_package(&mut q, &mut |_| {}).unwrap()
    }
    fn workbook() -> (Workbook, Editor) {
        let mut q = crate::blank::template("A");
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (l, Editor::from_package(q).unwrap())
    }

    #[test]
    fn sheet_with_password() {
        let (mut l, mut e) = workbook();
        let mut p = Permissions::default();
        p.set(Permission::InsertRows, true);
        p.set(Permission::SelectLocked, false);
        e.protect_sheet(&mut l, 0, "clave", p).unwrap();
        assert!(e.write(&mut l, 0, vec![(0, 0, "x".into())]).is_err());
        let r = reread(&mut e, &l);
        let h = &r.sheets[0];
        assert!(h.protected && h.keys.xlsx.is_some() && h.keys.odf.is_none());
        assert_eq!(h.permissions, p);
        let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(!x.contains("clave") && x.contains("algorithmName=\"SHA-512\"") && x.contains("insertRows=\"0\"") && x.contains("selectLockedCells=\"1\""), "{x}");
        assert_eq!(e.unprotect_sheet(&mut l, 0, "mala").unwrap_err(), "La contraseña no es correcta");
        // Insert rows is allowed, delete is not.
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        assert!(e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, -1).is_err());
        e.unprotect_sheet(&mut l, 0, "clave").unwrap();
        e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
        assert!(!reread(&mut e, &l).sheets[0].protected);
        // Undo protects it again.
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert!(l.sheets[0].protected);
    }

    #[test]
    fn no_password_and_excel_one() {
        let (mut l, mut e) = workbook();
        e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
        assert!(!l.sheets[0].keys.any());
        e.unprotect_sheet(&mut l, 0, "").unwrap();
        // An old Excel file with the 16-bit hash.
        let mut q = crate::blank::template("H");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", "<sheetData/><sheetProtection password=\"83AF\" sheet=\"1\"/>").into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        assert!(e.unprotect_sheet(&mut l, 0, "Password").is_err());
        e.unprotect_sheet(&mut l, 0, "password").unwrap();
        assert!(!l.sheets[0].protected);
    }

    /// Excel lets anyone write in the ranges it gives permission for, unless they have a password.
    #[test]
    fn ranges_that_anyone_can_edit() {
        let mut q = crate::blank::template("H");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let ranges = "<protectedRange sqref=\"B2 D4:E5\" name=\"a\"/><protectedRange sqref=\"G1\" name=\"b\" password=\"83AF\"/><protectedRange algorithmName=\"SHA-512\" hashValue=\"AA==\" sqref=\"G2\" name=\"c\"/><protectedRange sqref=\"G3\" name=\"d\" securityDescriptor=\"O:WDG:WDD:(A;;CC;;;WD)\"/><protectedRange sqref=\"G4\" name=\"e\"><securityDescriptor>O:WDG:WDD:(A;;CC;;;WD)</securityDescriptor></protectedRange>";
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData/><sheetProtection sheet=\"1\" insertRows=\"0\" deleteRows=\"0\"/><protectedRanges>{ranges}</protectedRanges>")).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let open = |l: &Workbook| ["B2", "D4", "E5", "G1", "G2", "G3", "G4", "A1", "F5"].map(|a| crate::cell_ref(a).map(|(f, c)| l.is_open(&l.sheets[0], f, c)).unwrap());
        assert_eq!(open(&l), [true, true, true, false, false, false, false, false, false]);
        e.write(&mut l, 0, vec![(1, 1, "x".into()), (4, 4, "y".into())]).unwrap();
        assert!(e.write(&mut l, 0, vec![(1, 1, "x".into()), (0, 0, "y".into())]).is_err() && e.write(&mut l, 0, vec![(0, 6, "x".into())]).is_err());
        // They move with their cells, and are still there once saved.
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        assert_eq!((l.is_open(&l.sheets[0], 2, 1), l.is_open(&l.sheets[0], 1, 1)), (true, false));
        assert!(e.insert(&mut l, 0, crate::edit::Axis2::Rows, 2, -1).is_ok());
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(open(&reread(&mut e, &l)), open(&l));
        assert!(open(&l)[0]);
        // Without protection there is nothing to ask for.
        e.unprotect_sheet(&mut l, 0, "").unwrap();
        assert_eq!(open(&l), [true; 9]);
    }

    /// What is open goes with its cells however the rows and columns come and go, also while the sheet
    /// is not protected: it is what will be open when it is.
    #[test]
    fn open_ranges_move_before_protecting() {
        let ranges = "<protectedRanges><protectedRange sqref=\"B3 D4:E5\" name=\"a\"/></protectedRanges>";
        let looked = |l: &Workbook| (0..12).flat_map(|f| (0..9).map(move |c| (f, c))).filter(|p| l.is_open(&l.sheets[0], p.0, p.1)).collect::<Vec<_>>();
        for (axis, at, n) in [(crate::edit::Axis2::Rows, 0, 2), (crate::edit::Axis2::Rows, 3, 1), (crate::edit::Axis2::Rows, 1, -1), (crate::edit::Axis2::Columns, 0, 1), (crate::edit::Axis2::Columns, 1, -1)] {
            let mut q = crate::blank::template("H");
            let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
            let rows = (1..=6).map(|r| format!("<row r=\"{r}\"><c r=\"A{r}\"><v>{r}</v></c><c r=\"E{r}\"><v>{r}</v></c></row>")).collect::<String>();
            q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>{ranges}")).into_bytes());
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            e.insert(&mut l, 0, axis, at, n).unwrap();
            e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
            let (here, saved) = (looked(&l), looked(&reread(&mut e, &l)));
            assert!(!here.is_empty() && here == saved, "{at} {n}: {here:?} {saved:?}");
            // And in a copy of the sheet, and back where they were.
            e.undo(&mut l, false).unwrap();
            e.undo(&mut l, false).unwrap();
            e.protect_sheet(&mut l, 0, "", Permissions::default()).unwrap();
            assert_eq!(looked(&l), [(2, 1), (3, 3), (3, 4), (4, 3), (4, 4)]);
        }
    }

    #[test]
    fn workbook_structure() {
        let (mut l, mut e) = workbook();
        e.protect_workbook(&mut l, "x").unwrap();
        assert!(e.add_sheet(&mut l, 0).is_err());
        assert!(e.rename(&mut l, 0, "Otra").is_err());
        let r = reread(&mut e, &l);
        assert!(r.structure && r.workbook_keys.xlsx.is_some());
        assert!(e.unprotect_workbook(&mut l, "y").is_err());
        e.unprotect_workbook(&mut l, "x").unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        assert!(!reread(&mut e, &l).structure);
    }

    #[test]
    fn ods_document_keeps_ods_password() {
        let (mut l, mut e) = workbook();
        let p = e.workbook_part.clone();
        let w = String::from_utf8(e.package.part(&p).unwrap().to_vec()).unwrap();
        e.package.set(&p, w.replacen("<workbook ", &format!("<workbook xmlns:ro=\"{NS}\" "), 1).into_bytes());
        e.protect_sheet(&mut l, 0, "abc", Permissions::default()).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(x.contains("mc:Ignorable=\"ro\"") && x.contains(&crate::key::odf("abc")), "{x}");
        let r = reread(&mut e, &l);
        assert_eq!(r.sheets[0].keys.odf.as_ref().map(|o| o.1.as_str()), Some(crate::key::ODF_SHA256));
        assert_eq!(r.sheets[0].keys.opener("abc"), Some(true));
    }
}
