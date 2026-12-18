//! Adding and changing parts of a package.
use crate::arbol::{Arbol, Hijo};
use crate::{Error, Paquete};
use std::collections::BTreeSet;

pub fn editar<T>(q: &mut Paquete, parte: &str, f: impl FnOnce(&mut Arbol) -> Result<T, Error>) -> Result<T, Error> {
    let mut a = Arbol::leer(&q.parte(parte)?)?;
    let r = f(&mut a)?;
    q.poner(parte, a.escribir());
    Ok(r)
}
pub fn rels_de(parte: &str) -> String {
    let (d, n) = parte.rsplit_once('/').unwrap_or(("", parte));
    if d.is_empty() { format!("_rels/{n}.rels") } else { format!("{d}/_rels/{n}.rels") }
}
/// New part, with its content type and its relationship. Returns the relationship id.
pub fn anadir_parte(q: &mut Paquete, desde: &str, parte: &str, b: Vec<u8>, tipo: &str, contenido: &str) -> Result<String, Error> {
    q.poner(parte, b);
    editar(q, "[Content_Types].xml", |a| {
        let pre = a.raiz.prefijo().to_string();
        let mut e = a.nuevo(&if pre.is_empty() { "Override".into() } else { format!("{pre}:Override") });
        e.poner_atr("PartName", &format!("/{parte}"));
        e.poner_atr("ContentType", contenido);
        a.raiz.hijos.push(Hijo::E(e));
        Ok(())
    })?;
    let r = rels_de(desde);
    if !q.existe(&r) {
        q.poner(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
    }
    editar(q, &r, |a| {
        let usados: BTreeSet<String> = a.raiz.elems().filter_map(|e| e.atr("Id")).collect();
        let id = (1..).map(|i| format!("rId{i}")).find(|i| !usados.contains(i)).unwrap_or_default();
        let pre = a.raiz.prefijo().to_string();
        let mut e = a.nuevo(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
        e.poner_atr("Id", &id);
        e.poner_atr("Type", &format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/{tipo}"));
        e.poner_atr("Target", &format!("/{parte}"));
        a.raiz.hijos.push(Hijo::E(e));
        Ok(id)
    })
}
