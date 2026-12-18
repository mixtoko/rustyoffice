//! Sheet and workbook protection, with or without a password, and what a protected sheet allows.
//!
//! In XLSX every flag of `sheetProtection` means "this is protected"; the ODS key of a document
//! that came from ODS travels in the `ro:` attributes, which Excel is told to ignore.
use crate::clave::Claves;
use crate::edicion::{err, Editor, R};
use crate::volcar::{alrededor, insertar, ORDEN};
use crate::{Libro, Rango};
use ooxml::arbol::{Arbol, Elem};
use std::sync::Arc;

/// Namespace of RustyOffice's own attributes. Its declaration on the workbook marks a document
/// translated from ODS.
pub const NS: &str = "urn:rustyoffice:odf";
const NS_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// What a protected sheet still lets the user do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permisos(pub u16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permiso {
    SeleccionBloqueadas,
    SeleccionLibres,
    FormatoCeldas,
    FormatoColumnas,
    FormatoFilas,
    InsertarColumnas,
    InsertarFilas,
    InsertarEnlaces,
    BorrarColumnas,
    BorrarFilas,
    Ordenar,
    Filtro,
    Dinamicas,
    Objetos,
    Escenarios,
}
/// Every permission, its XLSX attribute and whether it is allowed when the attribute is missing.
pub const PERMISOS: [(Permiso, &str, bool); 15] = [
    (Permiso::SeleccionBloqueadas, "selectLockedCells", true),
    (Permiso::SeleccionLibres, "selectUnlockedCells", true),
    (Permiso::FormatoCeldas, "formatCells", false),
    (Permiso::FormatoColumnas, "formatColumns", false),
    (Permiso::FormatoFilas, "formatRows", false),
    (Permiso::InsertarColumnas, "insertColumns", false),
    (Permiso::InsertarFilas, "insertRows", false),
    (Permiso::InsertarEnlaces, "insertHyperlinks", false),
    (Permiso::BorrarColumnas, "deleteColumns", false),
    (Permiso::BorrarFilas, "deleteRows", false),
    (Permiso::Ordenar, "sort", false),
    (Permiso::Filtro, "autoFilter", false),
    (Permiso::Dinamicas, "pivotTables", false),
    (Permiso::Objetos, "objects", true),
    (Permiso::Escenarios, "scenarios", true),
];
fn bit(p: Permiso) -> u16 {
    1 << PERMISOS.iter().position(|x| x.0 == p).unwrap_or(0)
}
impl Default for Permisos {
    /// What Excel and Calc offer for a new protection: only selecting cells.
    fn default() -> Self {
        Permisos(bit(Permiso::SeleccionBloqueadas) | bit(Permiso::SeleccionLibres))
    }
}
impl Permisos {
    pub fn permite(&self, p: Permiso) -> bool {
        self.0 & bit(p) != 0
    }
    pub fn poner(&mut self, p: Permiso, si: bool) {
        if si {
            self.0 |= bit(p);
        } else {
            self.0 &= !bit(p);
        }
    }
    /// From the attributes of `sheetProtection`.
    pub fn leer(atr: &dyn Fn(&str) -> Option<String>) -> Permisos {
        let mut p = Permisos(0);
        for (k, nombre, defecto) in PERMISOS {
            let protegido = match atr(nombre).as_deref() {
                Some("1" | "true") => true,
                Some("0" | "false") => false,
                _ => !defecto,
            };
            p.poner(k, !protegido);
        }
        p
    }
}

/// Hashes from the attributes of `sheetProtection` or, with `libro`, of `workbookProtection`.
pub fn leer_claves(atr: &dyn Fn(&str) -> Option<String>, libro: bool) -> Claves {
    Claves::leer(atr, libro)
}

/// Writes the hashes on the element. The `ro:` ones need the namespace on the root.
fn poner_claves(e: &mut Elem, c: &Claves, libro: bool) {
    for (k, v) in c.atributos(libro) {
        e.poner_atr(&k, &v);
    }
}
/// Declares the `ro:` namespace on the root and tells Excel to ignore it.
pub fn declarar(raiz: &mut Elem) {
    if raiz.atr("xmlns:ro").is_none() {
        raiz.poner_atr("xmlns:ro", NS);
    }
    let mc = match raiz.nombre_espacio(NS_MC) {
        Some(p) => p,
        None => {
            raiz.poner_atr("xmlns:mc", NS_MC);
            "mc".into()
        }
    };
    let k = format!("{mc}:Ignorable");
    let v = raiz.atr(&k).unwrap_or_default();
    if !v.split_whitespace().any(|x| x == "ro") {
        raiz.poner_atr(&k, v.split_whitespace().chain(["ro"]).collect::<Vec<_>>().join(" ").as_str());
    }
}

fn mal_clave(c: &Claves, clave: &str) -> R<()> {
    match c.abre(clave) {
        Some(true) => Ok(()),
        Some(false) => Err("La contraseña no es correcta".into()),
        None => Err("Esta protección usa un cifrado que RustyOffice no conoce: quítala en Excel o Calc".into()),
    }
}

impl Editor {
    /// Translated from ODS: new passwords get the ODS hash too.
    fn de_odf(&mut self) -> bool {
        let p = self.parte_libro.clone();
        self.paquete.parte(&p).is_ok_and(|b| {
            let n = b.len().min(4096);
            String::from_utf8_lossy(&b[..n]).contains(NS)
        })
    }
    fn editar_hoja(&mut self, l: &Libro, i: usize, f: impl FnOnce(&mut Arbol, &str)) -> R<()> {
        self.volcar(l)?;
        let parte = self.partes[i].clone();
        let x = crate::trozos::texto(&self.paquete.parte(&parte).map_err(err)?).map_err(err)?;
        let (n, ()) = alrededor(
            &x,
            |a, pre| {
                f(a, pre);
                Ok(())
            },
            |f, _| Ok(f.to_string()),
        )
        .map_err(err)?;
        self.paquete.poner(&parte, n.into_bytes());
        Ok(())
    }

    /// Protects the sheet; an empty password protects it without one.
    pub fn proteger_hoja(&mut self, l: &mut Libro, i: usize, clave: &str, permisos: Permisos) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no se puede proteger".into());
        }
        if l.hojas.get(i).ok_or("No existe esa hoja")?.protegida {
            return Err("La hoja ya está protegida".into());
        }
        let claves = Claves::nuevas(clave, self.de_odf());
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            s.editar_hoja(l, i, |a, pre| {
                a.raiz.quitar("sheetProtection");
                let mut p = a.nuevo(&format!("{pre}sheetProtection"));
                poner_claves(&mut p, &claves, false);
                p.poner_atr("sheet", "1");
                for (k, nombre, defecto) in PERMISOS {
                    if permisos.permite(k) != defecto {
                        p.poner_atr(nombre, if permisos.permite(k) { "0" } else { "1" });
                    }
                }
                if claves.odf.is_some() {
                    declarar(&mut a.raiz);
                }
                insertar(&mut a.raiz, p, ORDEN);
            })?;
            let h = Arc::make_mut(&mut l.hojas[i]);
            (h.protegida, h.permisos, h.claves) = (true, permisos, claves);
            Ok(())
        })
    }

    /// Removes the protection if `clave` opens it (any text, when it has no password).
    pub fn desproteger_hoja(&mut self, l: &mut Libro, i: usize, clave: &str) -> R<()> {
        let h = l.hojas.get(i).ok_or("No existe esa hoja")?;
        if !h.protegida {
            return Ok(());
        }
        mal_clave(&h.claves, clave)?;
        self.entero(l, (i, Rango::una(0, 0)), |s, l| {
            s.editar_hoja(l, i, |a, _| {
                a.raiz.quitar("sheetProtection");
            })?;
            let h = Arc::make_mut(&mut l.hojas[i]);
            (h.protegida, h.permisos, h.claves) = (false, Permisos::default(), Claves::default());
            Ok(())
        })
    }

    /// Locks the structure of the workbook: no sheet can be added, removed, renamed, moved or hidden.
    pub fn proteger_libro(&mut self, l: &mut Libro, clave: &str) -> R<()> {
        if self.es_csv() {
            return Err("Un CSV no se puede proteger".into());
        }
        if l.estructura {
            return Err("La estructura del libro ya está protegida".into());
        }
        let claves = Claves::nuevas(clave, self.de_odf());
        self.entero(l, (l.activa, Rango::una(0, 0)), |s, l| {
            s.libro_xml(|a| {
                let pre = match a.raiz.prefijo() {
                    "" => String::new(),
                    p => format!("{p}:"),
                };
                a.raiz.quitar("workbookProtection");
                let mut p = a.nuevo(&format!("{pre}workbookProtection"));
                poner_claves(&mut p, &claves, true);
                p.poner_atr("lockStructure", "1");
                if claves.odf.is_some() {
                    declarar(&mut a.raiz);
                }
                insertar(&mut a.raiz, p, crate::pestanas::LIBRO);
            })?;
            (l.estructura, l.claves_libro) = (true, claves);
            Ok(())
        })
    }

    pub fn desproteger_libro(&mut self, l: &mut Libro, clave: &str) -> R<()> {
        if !l.estructura {
            return Ok(());
        }
        mal_clave(&l.claves_libro, clave)?;
        self.entero(l, (l.activa, Rango::una(0, 0)), |s, l| {
            s.libro_xml(|a| {
                a.raiz.quitar("workbookProtection");
            })?;
            (l.estructura, l.claves_libro) = (false, Claves::default());
            Ok(())
        })
    }

    /// Refuses a change of the sheets when the structure is locked.
    pub(crate) fn estructura_libre(&self, l: &Libro) -> R<()> {
        if l.estructura {
            return Err("La estructura del libro está protegida".into());
        }
        Ok(())
    }
}

/// Whether a protected sheet allows `p`. An unprotected one allows everything.
pub(crate) fn permitido(h: &crate::Hoja, p: Permiso) -> R<()> {
    if h.protegida && !h.permisos.permite(p) {
        return Err("La hoja está protegida".into());
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    fn releer(e: &mut Editor, l: &Libro) -> Libro {
        let mut q = ooxml::Paquete::de_bytes(e.bytes(l).unwrap()).unwrap();
        Libro::de_paquete(&mut q, &mut |_| {}).unwrap()
    }
    fn libro() -> (Libro, Editor) {
        let mut q = crate::nuevo::plantilla("A");
        let l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        (l, Editor::de_paquete(q).unwrap())
    }

    #[test]
    fn hoja_con_contrasena() {
        let (mut l, mut e) = libro();
        let mut p = Permisos::default();
        p.poner(Permiso::InsertarFilas, true);
        p.poner(Permiso::SeleccionBloqueadas, false);
        e.proteger_hoja(&mut l, 0, "clave", p).unwrap();
        assert!(e.escribir(&mut l, 0, vec![(0, 0, "x".into())]).is_err());
        let r = releer(&mut e, &l);
        let h = &r.hojas[0];
        assert!(h.protegida && h.claves.xlsx.is_some() && h.claves.odf.is_none());
        assert_eq!(h.permisos, p);
        let x = String::from_utf8(ooxml::Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap().parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(!x.contains("clave") && x.contains("algorithmName=\"SHA-512\"") && x.contains("insertRows=\"0\"") && x.contains("selectLockedCells=\"1\""), "{x}");
        assert_eq!(e.desproteger_hoja(&mut l, 0, "mala").unwrap_err(), "La contraseña no es correcta");
        // Insert rows is allowed, delete is not.
        e.insertar(&mut l, 0, crate::edicion::Eje2::Filas, 0, 1).unwrap();
        assert!(e.insertar(&mut l, 0, crate::edicion::Eje2::Filas, 0, -1).is_err());
        e.desproteger_hoja(&mut l, 0, "clave").unwrap();
        e.escribir(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
        assert!(!releer(&mut e, &l).hojas[0].protegida);
        // Undo protects it again.
        e.deshacer(&mut l, false).unwrap();
        e.deshacer(&mut l, false).unwrap();
        assert!(l.hojas[0].protegida);
    }

    #[test]
    fn sin_contrasena_y_la_de_excel() {
        let (mut l, mut e) = libro();
        e.proteger_hoja(&mut l, 0, "", Permisos::default()).unwrap();
        assert!(!l.hojas[0].claves.hay());
        e.desproteger_hoja(&mut l, 0, "").unwrap();
        // An old Excel file with the 16-bit hash.
        let mut q = crate::nuevo::plantilla("H");
        let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        q.poner("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", "<sheetData/><sheetProtection password=\"83AF\" sheet=\"1\"/>").into_bytes());
        let mut l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::de_paquete(q).unwrap();
        assert!(e.desproteger_hoja(&mut l, 0, "Password").is_err());
        e.desproteger_hoja(&mut l, 0, "password").unwrap();
        assert!(!l.hojas[0].protegida);
    }

    #[test]
    fn estructura_del_libro() {
        let (mut l, mut e) = libro();
        e.proteger_libro(&mut l, "x").unwrap();
        assert!(e.hoja_nueva(&mut l, 0).is_err());
        assert!(e.renombrar(&mut l, 0, "Otra").is_err());
        let r = releer(&mut e, &l);
        assert!(r.estructura && r.claves_libro.xlsx.is_some());
        assert!(e.desproteger_libro(&mut l, "y").is_err());
        e.desproteger_libro(&mut l, "x").unwrap();
        e.hoja_nueva(&mut l, 0).unwrap();
        assert!(!releer(&mut e, &l).estructura);
    }

    #[test]
    fn documento_de_ods_lleva_la_clave_de_ods() {
        let (mut l, mut e) = libro();
        let p = e.parte_libro.clone();
        let w = String::from_utf8(e.paquete.parte(&p).unwrap().to_vec()).unwrap();
        e.paquete.poner(&p, w.replacen("<workbook ", &format!("<workbook xmlns:ro=\"{NS}\" "), 1).into_bytes());
        e.proteger_hoja(&mut l, 0, "abc", Permisos::default()).unwrap();
        let mut q = ooxml::Paquete::de_bytes(e.bytes(&l).unwrap()).unwrap();
        let x = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(x.contains("mc:Ignorable=\"ro\"") && x.contains(&crate::clave::odf("abc")), "{x}");
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].claves.odf.as_ref().map(|o| o.1.as_str()), Some(crate::clave::ODF_SHA256));
        assert_eq!(r.hojas[0].claves.abre("abc"), Some(true));
    }
}
