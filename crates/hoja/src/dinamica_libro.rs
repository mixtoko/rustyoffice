//! Pivot tables inside the workbook: create, refresh, change, collapse and remove.
//! They are saved like Excel's, with their cache marked to be recalculated on opening.
use crate::dinamica::{calcular, campos, Calculo, Definicion, Funcion, Item, Marca};
use crate::edicion::{err, Contenido, Editor, R};
use crate::estructura::{quitar_parte, LIBRO};
use crate::volcar::insertar;
use crate::{Estilizar, Libro, Rango, Tipo, MAX_COLS, MAX_FILAS};
use ooxml::arbol::{escapar, Hijo};
use ooxml::partes::{anadir_parte, editar};
use ooxml::xml::Nodo;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::sync::Arc;

const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const TIPO: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
const CAB: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Destino {
    HojaNueva,
    /// Sheet, row and column of the corner.
    Celda(usize, u32, u32),
}

/// What is known about a table already saved.
struct Guardada {
    parte: String,
    cache: String,
    /// Rows of filters above the table.
    pag: u32,
    ubicacion: Rango,
    /// It can be rebuilt here.
    def: Result<Definicion, String>,
}

/// Value of a cache item.
fn item_cache(n: &Nodo) -> Item {
    match &*n.nombre {
        "n" => n.num::<f64>("v").map_or(Item::Vacio, Item::Num),
        "s" => Item::Txt(n.atr("v").unwrap_or("").into()),
        "b" => Item::Log(matches!(n.atr("v"), Some("1" | "true"))),
        "e" => Item::Error(crate::ERRORES.iter().position(|e| Some(e.0) == n.atr("v")).unwrap_or(2) as u8),
        "d" => Item::Txt(n.atr("v").unwrap_or("").into()),
        _ => Item::Vacio,
    }
}

impl Editor {
    /// Pivot table that holds that cell, by its number in the sheet.
    pub fn dinamica_en(l: &Libro, hoja: usize, f: u32, c: u32) -> Option<usize> {
        l.hojas.get(hoja)?.dinamicas.iter().position(|r| r.contiene(f, c))
    }
    fn guardada(&mut self, l: &Libro, hoja: usize, k: usize) -> R<Guardada> {
        let h = &l.hojas[hoja];
        let parte = h.partes_dinamicas.get(k).cloned().ok_or("No se encuentra la tabla dinámica")?;
        self.paquete.renovar();
        let t = self.paquete.xml(&parte).map_err(err)?;
        let cache = self.paquete.relaciones(&parte).values().find(|r| r.tipo == "pivotCacheDefinition").map(|r| r.destino.clone()).ok_or("La tabla dinámica no tiene caché")?;
        let loc = t.hijo("location");
        let ubicacion = loc.and_then(|x| Rango::leer(x.atr("ref")?)).ok_or("La tabla dinámica no dice dónde está")?;
        let pag = loc.and_then(|x| x.num::<u32>("rowPageCount")).unwrap_or(0);
        let pag = if pag > 0 { pag + 1 } else { 0 };
        let c = self.paquete.xml(&cache).map_err(err)?;
        let def = definicion(l, &t, &c);
        Ok(Guardada { parte, cache, pag, ubicacion, def })
    }
    /// What a table already in place summarizes, to change it.
    pub fn leer_dinamica(&mut self, l: &Libro, hoja: usize, k: usize) -> R<Definicion> {
        self.guardada(l, hoja, k)?.def
    }

    /// Writes the cells of the table at `ancla`, clearing whatever was in `antes`. Returns its location without the filters.
    fn poner_celdas(&mut self, l: &mut Libro, i: usize, ancla: (u32, u32), antes: Option<(usize, Rango)>, calc: &Calculo, d: &Definicion) -> R<Rango> {
        let (propia, antes) = (antes.map(|a| a.0), antes.map(|a| a.1));
        let alto = calc.pag + calc.alto.max(1);
        let ancho = calc.ancho.max(1);
        if ancla.0 as u64 + alto as u64 > MAX_FILAS as u64 || ancla.1 as u64 + ancho as u64 > MAX_COLS as u64 {
            return Err("La tabla dinámica no cabe ahí".into());
        }
        let todo = Rango { f0: ancla.0, c0: ancla.1, f1: ancla.0 + alto - 1, c1: ancla.1 + ancho - 1 };
        let h = &l.hojas[i];
        let cruza = |a: &Rango, b: &Rango| a.f0 <= b.f1 && a.f1 >= b.f0 && a.c0 <= b.c1 && a.c1 >= b.c0;
        if i == d.hoja && cruza(&todo, &d.origen) {
            return Err("La tabla dinámica no puede pisar sus datos de origen".into());
        }
        if h.dinamicas.iter().enumerate().any(|(j, r)| Some(j) != propia && cruza(r, &todo)) {
            return Err("Ahí ya hay otra tabla dinámica".into());
        }
        if h.tablas.iter().any(|t| cruza(&t.rango, &todo)) || h.combinadas.iter().any(|m| cruza(m, &todo)) || h.matrices.iter().any(|m| cruza(m, &todo)) {
            return Err("Ahí hay una tabla o celdas combinadas: elige otro sitio".into());
        }
        let viejo = |f: u32, c: u32| antes.is_some_and(|a| a.contiene(f, c));
        if h.en_rango(todo).any(|(f, c)| c.tipo != Tipo::Vacia && !viejo(f, c.col as u32)) {
            return Err("El sitio de la tabla dinámica no está vacío: elige otra celda".into());
        }
        // Styles: bold and the number format of each source field.
        let fuente = l.hojas[d.hoja].clone();
        let formatos: HashMap<usize, String> = calc
            .celdas
            .iter()
            .filter_map(|x| x.3.formato)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|campo| {
                let c = d.origen.c0 + campo as u32;
                let x = (d.origen.f0 + 1..=d.origen.f1.min(d.origen.f0 + 200)).find_map(|f| fuente.celda(f, c).filter(|x| x.tipo == Tipo::Num))?;
                let k = l.estilos.formato(x.estilo).codigo().to_string();
                (!k.eq_ignore_ascii_case("general") && !k.is_empty()).then_some((campo, k))
            })
            .collect();
        let mut estilos: HashMap<Marca, u16> = HashMap::new();
        let mut v: BTreeMap<(u32, u32), (Contenido, u16)> = BTreeMap::new();
        if let Some(a) = antes {
            for (f, c) in l.hojas[i].en_rango(a).map(|(f, c)| (f, c.col as u32)).collect::<Vec<_>>() {
                v.insert((f, c), (Contenido::vacio(), 0));
            }
        }
        for (f, c, x, m) in &calc.celdas {
            let e = match estilos.get(m) {
                Some(e) => *e,
                None => {
                    let mut e = 0;
                    if let Some(k) = m.formato.and_then(|c| formatos.get(&c)) {
                        e = self.derivar(l, e, &Estilizar::Formato(k.clone()))?;
                    }
                    if m.negrita {
                        e = self.derivar(l, e, &Estilizar::Negrita(true))?;
                    }
                    estilos.insert(*m, e);
                    e
                }
            };
            v.insert((ancla.0 + f, ancla.1 + c), (Contenido::de(x.clone()), e));
        }
        // The table's cells cannot be changed by hand: they are unlocked while being written.
        let h = Arc::make_mut(&mut l.hojas[i]);
        let guardadas = std::mem::take(&mut h.dinamicas);
        let r = self.cambiar_sin_apuntar(l, vec![(i, v.into_iter().map(|((f, c), (x, e))| (f, c, Some(x), Some(e))).collect())]);
        Arc::make_mut(&mut l.hojas[i]).dinamicas = guardadas;
        r?;
        Ok(Rango { f0: todo.f0 + calc.pag, ..todo })
    }

    /// Creates a pivot table. Returns the sheet and the cell where it ends up.
    pub fn crear_dinamica(&mut self, l: &mut Libro, d: &Definicion, destino: Destino) -> R<(usize, Rango)> {
        if self.es_csv() {
            return Err("Guarda antes el CSV como Excel para hacer tablas dinámicas".into());
        }
        comprobar(l, d)?;
        let calc = calcular(l, d)?;
        let foco = match destino {
            Destino::HojaNueva => (d.hoja + 1, Rango::una(0, 0)),
            Destino::Celda(h, f, c) => (h, Rango::una(f, c)),
        };
        self.entero(l, foco, |s, l| {
            let (i, ancla) = match destino {
                Destino::HojaNueva => (s.sin_apuntar(|s| s.hoja_nueva(l, d.hoja))?, (0, 0)),
                Destino::Celda(h, f, c) => (h, (f, c)),
            };
            let ubic = s.poner_celdas(l, i, ancla, None, &calc, d)?;
            if destino == Destino::HojaNueva {
                // A new sheet gets columns wide enough for the labels, like Calc does.
                let mut anchos: BTreeMap<u32, usize> = BTreeMap::new();
                for (_, c, x, _) in &calc.celdas {
                    if let crate::evaluar::Valor::Txt(t) = x {
                        let n = anchos.entry(*c).or_default();
                        *n = (*n).max(t.chars().count());
                    }
                }
                for (c, n) in anchos {
                    let w = (n as f32 * 7. + 14.).min(320.);
                    if w > l.hojas[i].ancho.tam(c) as f32 {
                        s.sin_apuntar(|s| s.ancho(l, i, c, c, w))?;
                    }
                }
            }
            let base = crate::rotulos::rotulo("TablaDinámica");
            let nombre = (1..).map(|n| format!("{base}{n}")).find(|n| !s.nombres_dinamicas().contains(n)).unwrap_or_default();
            let (cache, id) = s.nueva_cache(l, d, &calc)?;
            let parte = libre(&s.paquete, "xl/pivotTables/pivotTable");
            let x = xml_tabla(&nombre, id, d, &campos(l, d), &calc, ubic);
            let hoja = s.partes[i].clone();
            anadir_parte(&mut s.paquete, &hoja, &parte, x.into_bytes(), "pivotTable", &format!("{TIPO}.pivotTable+xml")).map_err(err)?;
            relacionar(&mut s.paquete, &parte, &cache, "pivotCacheDefinition")?;
            let h = Arc::make_mut(&mut l.hojas[i]);
            h.dinamicas.push(ubic);
            h.partes_dinamicas.push(parte);
            Ok((i, ubic))
        })
    }
    /// Names of all the pivot tables of the workbook.
    fn nombres_dinamicas(&mut self) -> BTreeSet<String> {
        let partes: Vec<String> = self.paquete.nombres().filter(|n| n.starts_with("xl/pivottables/") && n.ends_with(".xml")).map(String::from).collect();
        partes.iter().filter_map(|p| self.paquete.xml(p).ok()?.atr("name").map(String::from)).collect()
    }
    /// New cache with its entry in the workbook. Returns its part and its number.
    fn nueva_cache(&mut self, l: &Libro, d: &Definicion, calc: &Calculo) -> R<(String, u32)> {
        let libro = self.parte_libro.clone();
        let parte = libre(&self.paquete, "xl/pivotCache/pivotCacheDefinition");
        let registros = libre(&self.paquete, "xl/pivotCache/pivotCacheRecords");
        let w = self.paquete.xml(&libro).map_err(err)?;
        let id = w.hijo("pivotCaches").map_or(0, |p| p.todos("pivotCache").filter_map(|c| c.num::<u32>("cacheId")).max().map_or(0, |m| m + 1)).max(1);
        anadir_parte(&mut self.paquete, &libro, &parte, Vec::new(), "pivotCacheDefinition", &format!("{TIPO}.pivotCacheDefinition+xml")).map_err(err)?;
        let rid = self.paquete.relaciones(&libro).iter().find(|(_, r)| r.destino.eq_ignore_ascii_case(&parte)).map(|(k, _)| k.clone()).unwrap_or_default();
        let rr = anadir_parte(&mut self.paquete, &parte, &registros, format!("{CAB}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{RNS}\" count=\"0\"/>").into_bytes(), "pivotCacheRecords", &format!("{TIPO}.pivotCacheRecords+xml")).map_err(err)?;
        self.paquete.poner(&parte, xml_cache(l, d, calc, &rr).into_bytes());
        editar(&mut self.paquete, &libro, |a| {
            let pre = a.raiz.prefijo().to_string();
            let n = |x: &str| if pre.is_empty() { x.to_string() } else { format!("{pre}:{x}") };
            if a.raiz.hijo("pivotCaches").is_none() {
                let e = a.nuevo(&n("pivotCaches"));
                insertar(&mut a.raiz, e, LIBRO);
            }
            let r = a.raiz.nombre_espacio(RNS);
            let mut e = a.nuevo(&n("pivotCache"));
            e.poner_atr("cacheId", &id.to_string());
            match r {
                Some(r) => e.poner_atr(&format!("{r}:id"), &rid),
                None => {
                    e.poner_atr("xmlns:r", RNS);
                    e.poner_atr("r:id", &rid);
                }
            }
            if let Some(p) = a.raiz.hijo_mut("pivotCaches") {
                p.hijos.push(Hijo::E(e));
            }
            Ok(())
        })
        .map_err(err)?;
        Ok((parte, id))
    }

    /// Computes the table again from its source.
    pub fn actualizar_dinamica(&mut self, l: &mut Libro, hoja: usize, k: usize) -> R<()> {
        let g = self.guardada(l, hoja, k)?;
        let d = g.def.clone()?;
        comprobar(l, &d)?;
        let calc = calcular(l, &d)?;
        let antes = Rango { f0: g.ubicacion.f0.saturating_sub(g.pag), ..g.ubicacion };
        self.entero(l, (hoja, g.ubicacion), |s, l| {
            let ubic = s.poner_celdas(l, hoja, (antes.f0, antes.c0), Some((k, antes)), &calc, &d)?;
            editar(&mut s.paquete, &g.parte, |a| {
                for n in ["rowItems", "colItems"] {
                    a.raiz.quitar(n);
                }
                if let Some(x) = a.raiz.hijo_mut("location") {
                    ubicar(x, ubic, &calc);
                }
                Ok(())
            })
            .map_err(err)?;
            editar(&mut s.paquete, &g.cache, |a| {
                a.raiz.poner_atr("refreshOnLoad", "1");
                Ok(())
            })
            .map_err(err)?;
            Arc::make_mut(&mut l.hojas[hoja]).dinamicas[k] = ubic;
            Ok(())
        })
    }
    /// Changes the fields of a table already in place.
    pub fn cambiar_dinamica(&mut self, l: &mut Libro, hoja: usize, k: usize, d: &Definicion) -> R<()> {
        let g = self.guardada(l, hoja, k)?;
        comprobar(l, d)?;
        let calc = calcular(l, d)?;
        let antes = Rango { f0: g.ubicacion.f0.saturating_sub(g.pag), ..g.ubicacion };
        // Another table with the same cache needs it as it is.
        let compartida = l.hojas.iter().flat_map(|h| h.partes_dinamicas.clone()).filter(|p| *p != g.parte).any(|p| self.paquete.relaciones(&p).values().any(|r| r.destino.eq_ignore_ascii_case(&g.cache)));
        self.entero(l, (hoja, g.ubicacion), |s, l| {
            let ubic = s.poner_celdas(l, hoja, (antes.f0, antes.c0), Some((k, antes)), &calc, d)?;
            let nombres = campos(l, d);
            let cache = if compartida {
                let (c, id) = s.nueva_cache(l, d, &calc)?;
                editar(&mut s.paquete, &g.parte, |a| {
                    a.raiz.poner_atr("cacheId", &id.to_string());
                    Ok(())
                })
                .map_err(err)?;
                editar(&mut s.paquete, &ooxml::partes::rels_de(&g.parte), |a| {
                    for e in a.raiz.elems_mut() {
                        if e.atr("Type").is_some_and(|t| t.ends_with("/pivotCacheDefinition")) {
                            e.poner_atr("Target", &format!("/{c}"));
                        }
                    }
                    Ok(())
                })
                .map_err(err)?;
                c
            } else {
                // The previous one is rebuilt, and its records are left empty.
                let viejos = s.paquete.relaciones(&g.cache).into_iter().find(|r| r.1.tipo == "pivotCacheRecords");
                let rid = match viejos {
                    Some((id, r)) => {
                        s.paquete.poner(&r.destino, format!("{CAB}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{RNS}\" count=\"0\"/>").into_bytes());
                        id
                    }
                    None => {
                        let p = libre(&s.paquete, "xl/pivotCache/pivotCacheRecords");
                        anadir_parte(&mut s.paquete, &g.cache, &p, format!("{CAB}<pivotCacheRecords xmlns=\"{M}\" xmlns:r=\"{RNS}\" count=\"0\"/>").into_bytes(), "pivotCacheRecords", &format!("{TIPO}.pivotCacheRecords+xml")).map_err(err)?
                    }
                };
                s.paquete.poner(&g.cache, xml_cache(l, d, &calc, &rid).into_bytes());
                g.cache.clone()
            };
            let _ = cache;
            editar(&mut s.paquete, &g.parte, |a| {
                let pre = a.raiz.prefijo().to_string();
                for n in ["pivotFields", "rowFields", "rowItems", "colFields", "colItems", "pageFields", "dataFields", "formats", "conditionalFormats", "chartFormats", "pivotHierarchies", "filters", "rowHierarchiesUsage", "colHierarchiesUsage"] {
                    while a.raiz.quitar(n) {}
                }
                let x = campos_xml(d, &nombres, &calc);
                let x = if pre.is_empty() { x } else { con_prefijo(&x, &pre) };
                let e = a.de_texto(&format!("<r xmlns=\"{M}\">{x}</r>"));
                let orden = ["location", "pivotFields", "rowFields", "rowItems", "colFields", "colItems", "pageFields", "dataFields", "formats", "conditionalFormats", "chartFormats", "pivotHierarchies", "pivotTableStyleInfo", "filters", "rowHierarchiesUsage", "colHierarchiesUsage", "extLst"];
                for h in e.hijos {
                    if let Hijo::E(h) = h {
                        insertar(&mut a.raiz, h, &orden);
                    }
                }
                raiz_tabla(&mut a.raiz, d);
                if let Some(x) = a.raiz.hijo_mut("location") {
                    ubicar(x, ubic, &calc);
                }
                Ok(())
            })
            .map_err(err)?;
            Arc::make_mut(&mut l.hojas[hoja]).dinamicas[k] = ubic;
            Ok(())
        })
    }
    /// Collapses or expands the item in that cell.
    pub fn plegar_dinamica(&mut self, l: &mut Libro, hoja: usize, f: u32, c: u32) -> R<()> {
        let k = Self::dinamica_en(l, hoja, f, c).ok_or("Ahí no hay ninguna tabla dinámica")?;
        let g = self.guardada(l, hoja, k)?;
        let mut d = g.def.clone()?;
        let calc = calcular(l, &d)?;
        let esquina = (g.ubicacion.f0 - g.pag, g.ubicacion.c0);
        let (campo, clave) = calc.etiquetas.get(&(f - esquina.0, c - esquina.1)).cloned().ok_or("Elige un elemento de las filas o de las columnas")?;
        let ultimo = d.filas.last() == Some(&campo) || d.columnas.last() == Some(&campo);
        if ultimo && !d.plegados.get(&campo).is_some_and(|s| s.contains(&clave)) {
            return Err("Ese elemento no tiene más detalle".into());
        }
        let s = d.plegados.entry(campo).or_default();
        if !s.remove(&clave) {
            s.insert(clave);
        }
        self.cambiar_dinamica(l, hoja, k, &d)
    }
    /// Removes the table and what it wrote.
    pub fn quitar_dinamica(&mut self, l: &mut Libro, hoja: usize, k: usize) -> R<()> {
        let g = self.guardada(l, hoja, k)?;
        let todo = Rango { f0: g.ubicacion.f0.saturating_sub(g.pag), ..g.ubicacion };
        let compartida = l.hojas.iter().flat_map(|h| h.partes_dinamicas.clone()).filter(|p| *p != g.parte).any(|p| self.paquete.relaciones(&p).values().any(|r| r.destino.eq_ignore_ascii_case(&g.cache)));
        self.entero(l, (hoja, Rango::una(todo.f0, todo.c0)), |s, l| {
            let h = Arc::make_mut(&mut l.hojas[hoja]);
            h.dinamicas.remove(k);
            h.partes_dinamicas.remove(k);
            let v: Vec<(u32, u32, Option<Contenido>, Option<u16>)> = l.hojas[hoja].en_rango(todo).map(|(f, c)| (f, c.col as u32, Some(Contenido::vacio()), Some(0))).collect();
            s.cambiar_sin_apuntar(l, vec![(hoja, v)])?;
            let parte_hoja = s.partes[hoja].clone();
            quitar_parte(&mut s.paquete, &parte_hoja, &g.parte).map_err(err)?;
            let rels = ooxml::partes::rels_de(&g.parte);
            if s.paquete.existe(&rels) {
                s.paquete.borrar(&rels);
            }
            if !compartida {
                if let Some((_, r)) = s.paquete.relaciones(&g.cache).into_iter().find(|r| r.1.tipo == "pivotCacheRecords") {
                    quitar_parte(&mut s.paquete, &g.cache, &r.destino).map_err(err)?;
                }
                let libro = s.parte_libro.clone();
                let rid = s.paquete.relaciones(&libro).into_iter().find(|r| r.1.destino.eq_ignore_ascii_case(&g.cache)).map(|r| r.0);
                quitar_parte(&mut s.paquete, &libro, &g.cache).map_err(err)?;
                let rels = ooxml::partes::rels_de(&g.cache);
                if s.paquete.existe(&rels) {
                    s.paquete.borrar(&rels);
                }
                editar(&mut s.paquete, &libro, |a| {
                    if let Some(p) = a.raiz.hijo_mut("pivotCaches") {
                        p.hijos.retain(|h| !matches!(h, Hijo::E(e) if rid.is_some() && e.atr("id") == rid));
                    }
                    if a.raiz.hijo("pivotCaches").is_some_and(|p| p.elems().next().is_none()) {
                        a.raiz.quitar("pivotCaches");
                    }
                    Ok(())
                })
                .map_err(err)?;
            }
            Ok(())
        })
    }
}

/// That the source has headers and data.
fn comprobar(l: &Libro, d: &Definicion) -> R<()> {
    if d.hoja >= l.hojas.len() {
        return Err("La hoja de origen ya no existe".into());
    }
    let o = d.origen;
    if o.f1 <= o.f0 {
        return Err("El origen necesita una fila de títulos y al menos una de datos".into());
    }
    if o.c1 - o.c0 + 1 > crate::dinamica::MAX_CAMPOS {
        return Err("El origen tiene demasiadas columnas".into());
    }
    let n = campos(l, d);
    let mut vistos = BTreeSet::new();
    for t in &n {
        if t.is_empty() || !vistos.insert(t.to_lowercase()) {
            return Err("Cada columna del origen necesita un título distinto en su primera fila".into());
        }
    }
    if d.filas.is_empty() && d.columnas.is_empty() && d.valores.is_empty() {
        return Err("Pon al menos un campo en filas, columnas o valores".into());
    }
    Ok(())
}

/// First free part with that prefix.
fn libre(q: &ooxml::Paquete, base: &str) -> String {
    (1..).map(|i| format!("{base}{i}.xml")).find(|p| !q.existe(p)).unwrap_or_default()
}
/// Relationship from one part to another that already exists.
fn relacionar(q: &mut ooxml::Paquete, desde: &str, a: &str, tipo: &str) -> R<String> {
    let r = ooxml::partes::rels_de(desde);
    if !q.existe(&r) {
        q.poner(&r, format!("{CAB}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>").into_bytes());
    }
    editar(q, &r, |x| {
        let usados: BTreeSet<String> = x.raiz.elems().filter_map(|e| e.atr("Id")).collect();
        let id = (1..).map(|i| format!("rId{i}")).find(|i| !usados.contains(i)).unwrap_or_default();
        let pre = x.raiz.prefijo().to_string();
        let mut e = x.nuevo(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
        e.poner_atr("Id", &id);
        e.poner_atr("Type", &format!("{RNS}/{tipo}"));
        e.poner_atr("Target", &format!("/{a}"));
        x.raiz.hijos.push(Hijo::E(e));
        Ok(id)
    })
    .map_err(err)
}

fn ubicar(x: &mut ooxml::arbol::Elem, u: Rango, calc: &Calculo) {
    x.poner_atr("ref", &u.a1());
    x.poner_atr("firstHeaderRow", &calc.cab.0.to_string());
    x.poner_atr("firstDataRow", &calc.cab.1.to_string());
    x.poner_atr("firstDataCol", &calc.cab.2.to_string());
    x.quitar_atr("rowPageCount");
    x.quitar_atr("colPageCount");
    if calc.pag > 0 {
        x.poner_atr("rowPageCount", &(calc.pag - 1).to_string());
        x.poner_atr("colPageCount", "1");
    }
}
/// Table attributes that depend on the definition.
fn raiz_tabla(e: &mut ooxml::arbol::Elem, d: &Definicion) {
    for (k, si) in [("rowGrandTotals", d.total_filas), ("colGrandTotals", d.total_columnas)] {
        if si {
            e.quitar_atr(k);
        } else {
            e.poner_atr(k, "0");
        }
    }
    // Tabular form, the one drawn here.
    e.poner_atr("compact", "0");
    e.poner_atr("compactData", "0");
    e.quitar_atr("dataOnRows");
    e.poner_atr("dataCaption", &e.atr("dataCaption").unwrap_or_else(|| crate::rotulos::rotulo("Valores").into()));
}
/// Puts a prefix on the tags of a piece of XML made here.
fn con_prefijo(x: &str, pre: &str) -> String {
    x.replace("</", "\u{1}").replace('<', &format!("<{pre}:")).replace('\u{1}', &format!("</{pre}:"))
}

/// Fields, axes and values of the table, in XML.
fn campos_xml(d: &Definicion, nombres: &[String], calc: &Calculo) -> String {
    let mut o = String::new();
    let _ = write!(o, "<pivotFields count=\"{}\">", nombres.len());
    for (i, _) in nombres.iter().enumerate() {
        let eje = if d.filas.contains(&i) {
            Some("axisRow")
        } else if d.columnas.contains(&i) {
            Some("axisCol")
        } else if d.filtros.contains(&i) {
            Some("axisPage")
        } else {
            None
        };
        o.push_str("<pivotField");
        if let Some(e) = eje {
            let _ = write!(o, " axis=\"{e}\"");
        }
        if d.valores.iter().any(|v| v.0 == i) {
            o.push_str(" dataField=\"1\"");
        }
        o.push_str(" compact=\"0\" outline=\"0\" showAll=\"0\"");
        if eje == Some("axisPage") {
            o.push_str(" multipleItemSelectionAllowed=\"1\"");
        }
        let items = calc.items.get(&i).filter(|_| eje.is_some());
        let sub = d.subtotales && eje != Some("axisPage");
        if items.is_some() && !sub {
            o.push_str(" defaultSubtotal=\"0\"");
        }
        match items {
            Some(v) => {
                let _ = write!(o, "><items count=\"{}\">", v.len() + sub as usize);
                for (k, it) in v.iter().enumerate() {
                    let _ = write!(o, "<item x=\"{k}\"");
                    let c = it.clave();
                    if d.ocultos.get(&i).is_some_and(|s| s.contains(&c)) {
                        o.push_str(" h=\"1\"");
                    }
                    if d.plegados.get(&i).is_some_and(|s| s.contains(&c)) {
                        o.push_str(" sd=\"0\"");
                    }
                    o.push_str("/>");
                }
                if sub {
                    o.push_str("<item t=\"default\"/>");
                }
                o.push_str("</items></pivotField>");
            }
            None => o.push_str("/>"),
        }
    }
    o.push_str("</pivotFields>");
    let lista = |o: &mut String, n: &str, v: &[i64]| {
        if !v.is_empty() {
            let _ = write!(o, "<{n} count=\"{}\">", v.len());
            v.iter().for_each(|x| {
                let _ = write!(o, "<field x=\"{x}\"/>");
            });
            let _ = write!(o, "</{n}>");
        }
    };
    lista(&mut o, "rowFields", &d.filas.iter().map(|x| *x as i64).collect::<Vec<_>>());
    let mut cols: Vec<i64> = d.columnas.iter().map(|x| *x as i64).collect();
    if d.valores.len() > 1 {
        cols.push(-2);
    }
    lista(&mut o, "colFields", &cols);
    if !d.filtros.is_empty() {
        let _ = write!(o, "<pageFields count=\"{}\">", d.filtros.len());
        for f in &d.filtros {
            let _ = write!(o, "<pageField fld=\"{f}\" hier=\"-1\"/>");
        }
        o.push_str("</pageFields>");
    }
    if !d.valores.is_empty() {
        let _ = write!(o, "<dataFields count=\"{}\">", d.valores.len());
        for (c, f) in &d.valores {
            let nombre = crate::rotulos::de(f.nombre(), &nombres[*c]);
            let _ = write!(o, "<dataField name=\"{}\" fld=\"{c}\"", escapar(&nombre));
            if *f != Funcion::Suma {
                let _ = write!(o, " subtotal=\"{}\"", f.xml());
            }
            o.push_str(" baseField=\"0\" baseItem=\"0\"/>");
        }
        o.push_str("</dataFields>");
    }
    o
}

fn xml_tabla(nombre: &str, cache: u32, d: &Definicion, nombres: &[String], calc: &Calculo, u: Rango) -> String {
    let mut o = String::from(CAB);
    let _ = write!(
        o,
        "<pivotTableDefinition xmlns=\"{M}\" name=\"{}\" cacheId=\"{cache}\" applyNumberFormats=\"0\" applyBorderFormats=\"0\" applyFontFormats=\"0\" applyPatternFormats=\"0\" applyAlignmentFormats=\"0\" applyWidthHeightFormats=\"1\" dataCaption=\"{}\" updatedVersion=\"6\" minRefreshableVersion=\"3\" useAutoFormatting=\"1\" itemPrintTitles=\"1\" createdVersion=\"6\" indent=\"0\" compact=\"0\" compactData=\"0\" outline=\"1\" outlineData=\"1\" multipleFieldFilters=\"0\"",
        escapar(nombre),
        crate::rotulos::rotulo("Valores")
    );
    if !d.total_filas {
        o.push_str(" rowGrandTotals=\"0\"");
    }
    if !d.total_columnas {
        o.push_str(" colGrandTotals=\"0\"");
    }
    let _ = write!(o, "><location ref=\"{}\" firstHeaderRow=\"{}\" firstDataRow=\"{}\" firstDataCol=\"{}\"", u.a1(), calc.cab.0, calc.cab.1, calc.cab.2);
    if calc.pag > 0 {
        let _ = write!(o, " rowPageCount=\"{}\" colPageCount=\"1\"", calc.pag - 1);
    }
    o.push_str("/>");
    o.push_str(&campos_xml(d, nombres, calc));
    o.push_str("<pivotTableStyleInfo name=\"PivotStyleLight16\" showRowHeaders=\"1\" showColHeaders=\"1\" showRowStripes=\"0\" showColStripes=\"0\" showLastColumn=\"1\"/></pivotTableDefinition>");
    o
}

/// Cache without records: Excel rebuilds it on opening, and LibreOffice reads the source.
fn xml_cache(l: &Libro, d: &Definicion, calc: &Calculo, registros: &str) -> String {
    let nombres = campos(l, d);
    let hoja = &l.hojas[d.hoja].nombre;
    let mut o = String::from(CAB);
    let _ = write!(o, "<pivotCacheDefinition xmlns=\"{M}\" xmlns:r=\"{RNS}\" r:id=\"{registros}\" refreshOnLoad=\"1\" createdVersion=\"6\" refreshedVersion=\"6\" minRefreshableVersion=\"3\" recordCount=\"0\">");
    let _ = write!(o, "<cacheSource type=\"worksheet\"><worksheetSource ref=\"{}\" sheet=\"{}\"/></cacheSource>", d.origen.a1(), escapar(hoja));
    let _ = write!(o, "<cacheFields count=\"{}\">", nombres.len());
    for (i, n) in nombres.iter().enumerate() {
        let _ = write!(o, "<cacheField name=\"{}\" numFmtId=\"0\">", escapar(n));
        match calc.items.get(&i) {
            Some(v) => {
                let nums: Vec<f64> = v.iter().filter_map(|x| if let Item::Num(n) = x { Some(*n) } else { None }).collect();
                let textos = v.iter().any(|x| matches!(x, Item::Txt(_) | Item::Log(_) | Item::Error(_)));
                let vacio = v.iter().any(|x| matches!(x, Item::Vacio));
                o.push_str("<sharedItems");
                if !nums.is_empty() {
                    if !textos {
                        if !vacio {
                            o.push_str(" containsSemiMixedTypes=\"0\"");
                        }
                        o.push_str(" containsString=\"0\"");
                    } else {
                        o.push_str(" containsMixedTypes=\"1\"");
                    }
                    o.push_str(" containsNumber=\"1\"");
                    if nums.iter().all(|x| x.fract() == 0.) {
                        o.push_str(" containsInteger=\"1\"");
                    }
                    let (a, b) = nums.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |m, x| (m.0.min(*x), m.1.max(*x)));
                    let _ = write!(o, " minValue=\"{a}\" maxValue=\"{b}\"");
                }
                if vacio {
                    o.push_str(" containsBlank=\"1\"");
                }
                let _ = write!(o, " count=\"{}\">", v.len());
                for x in v {
                    let _ = match x {
                        Item::Num(n) => write!(o, "<n v=\"{n}\"/>"),
                        Item::Txt(t) => write!(o, "<s v=\"{}\"/>", escapar(t)),
                        Item::Log(b) => write!(o, "<s v=\"{}\"/>", if *b { "VERDADERO" } else { "FALSO" }),
                        Item::Error(e) => write!(o, "<s v=\"{}\"/>", crate::ERRORES.get(*e as usize).map_or("#N/A", |x| x.0)),
                        Item::Vacio => write!(o, "<m/>"),
                    };
                }
                o.push_str("</sharedItems>");
            }
            None => o.push_str("<sharedItems/>"),
        }
        o.push_str("</cacheField>");
    }
    o.push_str("</cacheFields></pivotCacheDefinition>");
    o
}

/// Understands a saved table, if it is one of those that can be rebuilt.
fn definicion(l: &Libro, t: &Nodo, c: &Nodo) -> Result<Definicion, String> {
    let no = |m: &str| Err(format!("Esta tabla dinámica {m}: no se puede rehacer aquí"));
    let fuente = c.hijo("cacheSource").ok_or("La tabla dinámica no dice de dónde salen sus datos")?;
    if fuente.atr("type").is_some_and(|x| x != "worksheet") {
        return no("toma sus datos de fuera del libro");
    }
    let ws = fuente.hijo("worksheetSource").ok_or("La tabla dinámica no dice de dónde salen sus datos")?;
    let (hoja, origen) = match (ws.atr("ref").and_then(Rango::leer), ws.atr("name")) {
        (Some(r), _) => (ws.atr("sheet").and_then(|s| l.indice_hoja(s)).ok_or("La hoja de origen ya no existe")?, r),
        (None, Some(n)) => {
            if let Some((i, t)) = l.hojas.iter().enumerate().find_map(|(i, h)| h.tablas.iter().find(|t| t.nombre.eq_ignore_ascii_case(n)).map(|t| (i, t))) {
                (i, t.rango)
            } else {
                let nm = l.nombres.iter().find(|x| x.nombre.eq_ignore_ascii_case(n)).ok_or("El origen de la tabla dinámica ya no existe")?;
                let (h, r) = nm.formula.rsplit_once('!').ok_or("El origen de la tabla dinámica no es un rango")?;
                let h = crate::analizar::nombre_hoja(&format!("{h}!"));
                (l.indice_hoja(&h).ok_or("La hoja de origen ya no existe")?, Rango::leer(r).ok_or("El origen de la tabla dinámica no es un rango")?)
            }
        }
        _ => return Err("La tabla dinámica no dice de dónde salen sus datos".into()),
    };
    let cfs: Vec<&Nodo> = c.hijo("cacheFields").map(|x| x.todos("cacheField").collect()).unwrap_or_default();
    if cfs.iter().any(|f| f.atr("formula").is_some() || f.hijo("fieldGroup").is_some() || f.atr("databaseField") == Some("0")) {
        return no("tiene campos calculados o agrupados");
    }
    let mut d = Definicion::nueva(hoja, origen);
    // The fields of the cache have to be the columns of the source, by their header.
    let nombres = campos(l, &d);
    if cfs.len() != nombres.len() || cfs.iter().zip(&nombres).any(|(f, n)| !f.atr("name").unwrap_or("").trim().eq_ignore_ascii_case(n)) {
        return no("no coincide con los títulos de su origen");
    }
    let items: Vec<Vec<Item>> = cfs.iter().map(|f| f.hijo("sharedItems").map(|s| s.hijos.iter().map(item_cache).collect()).unwrap_or_default()).collect();
    let campos_t: Vec<&Nodo> = t.hijo("pivotFields").map(|x| x.todos("pivotField").collect()).unwrap_or_default();
    let eje = |n: &str| -> Vec<usize> { t.hijo(n).map(|x| x.todos("field").filter_map(|f| f.num::<i64>("x")).filter(|x| *x >= 0).map(|x| x as usize).filter(|x| *x < nombres.len()).collect()).unwrap_or_default() };
    d.filas = eje("rowFields");
    d.columnas = eje("colFields");
    let paginas: Vec<(usize, Option<usize>)> = t.hijo("pageFields").map(|x| x.todos("pageField").filter_map(|p| Some((p.num::<usize>("fld").filter(|f| *f < nombres.len())?, p.num::<usize>("item")))).collect()).unwrap_or_default();
    d.filtros = paginas.iter().map(|p| p.0).collect();
    for x in t.hijo("dataFields").map(|x| x.todos("dataField").collect::<Vec<_>>()).unwrap_or_default() {
        if x.atr("showDataAs").is_some_and(|s| s != "normal") {
            return no("enseña los valores como porcentajes o diferencias");
        }
        let f = x.num::<usize>("fld").filter(|f| *f < nombres.len()).ok_or("Un valor de la tabla dinámica usa un campo que no existe")?;
        let fun = x.atr("subtotal").map_or(Some(Funcion::Suma), Funcion::de_xml).ok_or_else(|| "Esta tabla dinámica usa una función que no se conoce aquí".to_string())?;
        d.valores.push((f, fun));
    }
    d.total_filas = !matches!(t.atr("rowGrandTotals"), Some("0" | "false"));
    d.total_columnas = !matches!(t.atr("colGrandTotals"), Some("0" | "false"));
    let mut sub = true;
    for (i, p) in campos_t.iter().enumerate() {
        let en_eje = d.filas.contains(&i) || d.columnas.contains(&i);
        if en_eje && matches!(p.atr("defaultSubtotal"), Some("0" | "false")) {
            sub = false;
        }
        let Some(lista) = p.hijo("items") else { continue };
        for it in lista.todos("item") {
            if it.atr("t").is_some_and(|t| t != "data") {
                continue;
            }
            let Some(x) = it.num::<usize>("x").and_then(|x| items.get(i)?.get(x)) else { continue };
            if matches!(it.atr("h"), Some("1" | "true")) {
                d.ocultos.entry(i).or_default().insert(x.clave());
            }
            if matches!(it.atr("sd"), Some("0" | "false")) && en_eje {
                d.plegados.entry(i).or_default().insert(x.clave());
            }
        }
    }
    d.subtotales = sub;
    // A filter with one item chosen leaves the others out.
    for (f, it) in paginas {
        let (Some(it), Some(campo)) = (it, campos_t.get(f)) else { continue };
        let lista: Vec<usize> = campo.hijo("items").map(|x| x.todos("item").filter_map(|i| i.num::<usize>("x")).collect()).unwrap_or_default();
        let Some(elegido) = lista.get(it).and_then(|x| items.get(f)?.get(*x)).map(|x| x.clave()) else { continue };
        let s = d.ocultos.entry(f).or_default();
        for x in &items[f] {
            if x.clave() != elegido {
                s.insert(x.clave());
            }
        }
    }
    d.ocultos.retain(|_, s| !s.is_empty());
    if d.filas.is_empty() && d.columnas.is_empty() && d.valores.is_empty() {
        return no("está vacía");
    }
    Ok(d)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::dinamica::pruebas::{libro, VENTAS};
    use ooxml::Paquete;

    fn releer(e: &mut Editor, l: &Libro) -> (Libro, Editor) {
        let b = e.bytes(l).unwrap();
        let l = Libro::de_paquete(&mut Paquete::de_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        (l, Editor::nuevo(b, false).unwrap())
    }
    fn ve(l: &Libro, i: usize, c: &str) -> String {
        let p = crate::referencia(c).unwrap();
        l.visible(&l.hojas[i], p.0, p.1)
    }
    fn def() -> Definicion {
        let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
        d.filas = vec![0];
        d.valores = vec![(2, Funcion::Suma)];
        d
    }
    #[test]
    fn crea_guarda_y_actualiza() {
        let (mut l, mut e) = libro(VENTAS);
        let (i, r) = e.crear_dinamica(&mut l, &def(), Destino::HojaNueva).unwrap();
        assert_eq!((i, r.a1()), (1, "A1:B5".to_string()));
        assert_eq!((ve(&l, 1, "A2"), ve(&l, 1, "B3"), ve(&l, 1, "B5")), ("Este".into(), "16".into(), "46".into()));
        assert!(e.escribir(&mut l, 1, vec![(1, 1, "3".into())]).is_err());
        let (mut l, mut e) = releer(&mut e, &l);
        assert_eq!(l.hojas[1].dinamicas, vec![r]);
        assert_eq!(e.leer_dinamica(&l, 1, 0).unwrap(), def());
        // Changes the source and refreshes.
        e.escribir(&mut l, 0, vec![(1, 2, "100".into())]).unwrap();
        e.actualizar_dinamica(&mut l, 1, 0).unwrap();
        assert_eq!(ve(&l, 1, "B3"), "106");
        // With another field in columns it grows; undo goes back.
        let mut d = def();
        d.columnas = vec![1];
        e.cambiar_dinamica(&mut l, 1, 0, &d).unwrap();
        assert_eq!((ve(&l, 1, "A2"), ve(&l, 1, "B2"), ve(&l, 1, "E2")), ("Región".into(), "Kiwis".into(), "Total general".into()));
        let (l2, mut e2) = releer(&mut e, &l);
        assert_eq!(e2.leer_dinamica(&l2, 1, 0).unwrap(), d);
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(ve(&l, 1, "B3"), "106");
        assert_eq!(l.hojas[1].dinamicas, vec![r]);
        // Collapsing without detail is not possible; removing it cleans up.
        assert!(e.plegar_dinamica(&mut l, 1, 1, 0).is_err());
        e.quitar_dinamica(&mut l, 1, 0).unwrap();
        assert_eq!(ve(&l, 1, "A2"), "");
        let (l3, _) = releer(&mut e, &l);
        assert!(l3.hojas[1].dinamicas.is_empty());
    }
    #[test]
    fn en_una_celda_y_plegar() {
        let (mut l, mut e) = libro(VENTAS);
        let mut d = def();
        d.filas = vec![0, 1];
        d.filtros = vec![3];
        assert!(e.crear_dinamica(&mut l, &d, Destino::Celda(0, 3, 2)).is_err());
        let (_, r) = e.crear_dinamica(&mut l, &d, Destino::Celda(0, 0, 6)).unwrap();
        assert_eq!(r.a1(), "G3:I12");
        assert_eq!((ve(&l, 0, "G1"), ve(&l, 0, "H1")), ("Unidades".into(), "(Todo)".into()));
        e.plegar_dinamica(&mut l, 0, 5, 6).unwrap();
        assert_eq!((ve(&l, 0, "G6"), ve(&l, 0, "H6"), ve(&l, 0, "I6")), ("Norte".into(), "".into(), "16".into()));
        let (l2, mut e2) = releer(&mut e, &l);
        assert_eq!(e2.leer_dinamica(&l2, 0, 0).unwrap().plegados.get(&0).unwrap().len(), 1);
    }
}

/// Leaves a workbook with pivot tables to open it with other programs:
/// `DINAMICA=ruta.xlsx cargo test -p hoja para_otros -- --ignored`.
#[cfg(test)]
#[test]
#[ignore]
fn para_otros() {
    use crate::dinamica::pruebas::{libro, VENTAS};
    let (mut l, mut e) = libro(VENTAS);
    let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
    d.filas = vec![0, 1];
    d.valores = vec![(2, Funcion::Suma), (3, Funcion::Cuenta)];
    d.filtros = vec![3];
    d.ocultos.insert(3, ["4".to_string()].into());
    e.crear_dinamica(&mut l, &d, Destino::HojaNueva).unwrap();
    let mut d = Definicion::nueva(0, Rango::leer("A1:D7").unwrap());
    d.filas = vec![1];
    d.columnas = vec![0];
    d.valores = vec![(2, Funcion::Promedio)];
    e.crear_dinamica(&mut l, &d, Destino::Celda(0, 9, 0)).unwrap();
    std::fs::write(std::env::var("DINAMICA").unwrap(), e.bytes(&l).unwrap()).unwrap();
}

/// `cargo test --release -p hoja tiempo_dinamica -- --ignored --nocapture`
#[cfg(test)]
#[test]
#[ignore]
fn tiempo_dinamica() {
    let reg = ["Norte", "Sur", "Este", "Oeste"];
    let prod = ["Peras", "Manzanas", "Uvas", "Kiwis", "Higos"];
    let mut filas = vec!["Región;Producto;Mes;Ventas;Unidades".to_string()];
    for i in 0..100_000u64 {
        let x = i.wrapping_mul(2654435761) % 1_000_003;
        filas.push(format!("{};{};{};{};{}", reg[(x % 4) as usize], prod[(x / 4 % 5) as usize], x % 12 + 1, x % 990 + 10, x % 50 + 1));
    }
    let v: Vec<&str> = filas.iter().map(|s| s.as_str()).collect();
    let (l, mut e) = crate::dinamica::pruebas::libro(&v);
    // As when opening it from disk: no pending changes.
    let b = e.bytes(&l).unwrap();
    let mut l = Libro::de_paquete(&mut ooxml::Paquete::de_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::nuevo(b, false).unwrap();
    let mut d = Definicion::nueva(0, Rango { f0: 0, c0: 0, f1: 100_000, c1: 4 });
    d.filas = vec![0, 1];
    d.columnas = vec![2];
    d.valores = vec![(3, Funcion::Suma), (4, Funcion::Promedio)];
    let t = std::time::Instant::now();
    let c = calcular(&l, &d).unwrap();
    println!("calcular: {:?} ({} celdas)", t.elapsed(), c.celdas.len());
    let t = std::time::Instant::now();
    e.crear_dinamica(&mut l, &d, Destino::HojaNueva).unwrap();
    println!("crear en hoja nueva: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    e.actualizar_dinamica(&mut l, 1, 0).unwrap();
    println!("actualizar: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    e.crear_dinamica(&mut l, &d, Destino::Celda(0, 0, 8)).unwrap();
    println!("crear en la misma hoja: {:?}", t.elapsed());
}

impl crate::Hoja {
    /// Where each pivot table of the sheet sits, without its filters.
    pub fn dinamicas(&self) -> &[Rango] {
        &self.dinamicas
    }
}
