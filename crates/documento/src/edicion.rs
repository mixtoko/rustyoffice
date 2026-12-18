//! Edición de un documento sobre su XML original: solo cambia lo que se toca.
use crate::*;
use ooxml::arbol::{insertar, Arbol, Elem, Hijo};
use ooxml::Paquete;
use std::collections::{HashMap, HashSet};
mod combinar;

mod cambios;
mod comentarios;
mod enlaces;
mod formulas;
mod notas;
mod parrafo;
mod portapapeles;
pub use cambios::ahora;
mod esquema;
mod estilos_doc;
mod objetos;
mod pagina_maq;
mod disposicion;
mod leyendas;
pub use leyendas::nombre_secuencia;
pub use disposicion::{DatosPagina, MarcaAgua, FORMATOS_NUMERO};
mod tablas_maq;
pub use esquema::{Entrada, TipoEntrada};
pub use estilos_doc::{nombre_visible, DatosEstilo, InfoEstilo};
pub use objetos::{Envoltura, FormaNueva, InfoObjeto, TipoForma};
pub use tablas_maq::{BordesCelda, PropCeldas};
pub use enlaces::{destino_valido, nombre_marcador, CampoNuevo};
pub use parrafo::DatosParrafo;

type R<T> = Result<T, String>;
fn err(e: Error) -> String {
    e.to_string()
}
pub(crate) const MAX_PASOS: usize = 500;

/// Posición en un párrafo, en bytes de `Parrafo::logico`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Sitio {
    pub p: u32,
    pub i: u32,
}
/// Punto de partida y cursor.
pub type Seleccion = (Sitio, Sitio);

#[derive(Clone, Debug, PartialEq)]
pub enum FormatoC {
    Negrita(bool),
    Cursiva(bool),
    Subrayado(bool),
    Tachado(bool),
    Tam(f32),
    Fuente(String),
    Color(Option<u32>),
    Fondo(Option<u32>),
    Limpiar,
}
#[derive(Clone, Debug, PartialEq)]
pub enum FormatoP {
    Alin(Alin),
    /// Clave de `Editor::estilos`.
    Estilo(String),
    /// Con viñetas o numerada; sin valor, ninguna.
    Lista(Option<bool>),
    Nivel(i32),
    Interlineado(f32),
    /// Todo lo del diálogo de párrafo.
    Datos(DatosParrafo),
}

/// Cambio de unos hijos por otros. Aplicarlo da el contrario.
struct Sust {
    padre: u32,
    i: usize,
    n: usize,
    nuevos: Vec<Hijo>,
}
struct Paso {
    id: u64,
    cambios: Vec<Sust>,
    antes: Seleccion,
    despues: Seleccion,
    /// Lo siguiente que se teclee a continuación se junta con este paso.
    abierto: bool,
}
/// Párrafos copiados con su formato.
#[derive(Clone, Debug)]
pub struct Recorte(pub(crate) Vec<Elem>);

/// Otra parte que se edita junto al documento: notas, comentarios, encabezados y pies.
/// Sus elementos llevan identificadores del mismo árbol principal, para no repetirlos.
pub(crate) struct Parte {
    pub nombre: String,
    pub arbol: Arbol,
    /// Cambiada desde que se escribió en el paquete.
    pub sucia: bool,
}

pub struct Editor {
    pub(crate) q: Paquete,
    pub(crate) parte: String,
    pub(crate) arbol: Arbol,
    pub(crate) otras: Vec<Parte>,
    /// Grupo de cada párrafo editable: los movimientos no pasan del cuerpo a una nota.
    grupos: HashMap<u32, u32>,
    /// Autor de los cambios registrados.
    pub autor: String,
    /// Opciones de buscar y reemplazar.
    pub busqueda: Busqueda,
    /// Siguiente identificador de cambio o comentario; 0 si aún no se ha buscado.
    sig_rev: u64,
    /// Prefijo de los elementos de Word.
    pre: String,
    imagenes: Imagenes,
    pub doc: Documento,
    /// Párrafos editables, en orden.
    ids: Vec<u32>,
    orden: HashMap<u32, usize>,
    /// Hay controles con su valor en otra parte, o con un texto de relleno.
    enlazados: bool,
    curso: Vec<Sust>,
    hechos: Vec<Paso>,
    deshechos: Vec<Paso>,
    sig: u64,
    /// Estado en el que queda el documento al deshacerlo todo.
    base: u64,
    guardado: u64,
    tocados: HashSet<u32>,
    /// Lo cambiado desde la última lectura.
    pend: Pendiente,
    /// Lo cambiado desde la última vez que se preguntó.
    cambio: Cambio,
}
/// Párrafos sustituidos (antes y después) desde la última lectura, si no hay más cambios.
#[derive(Default)]
struct Pendiente {
    todo: bool,
    /// Solo ha cambiado el texto o el estado de algún comentario.
    comentarios: bool,
    parrafos: Vec<(Elem, Elem)>,
    /// A paragraph cut in two (Enter): before, and the two halves.
    partidos: Vec<(Elem, Elem, Elem)>,
}
/// Qué parte del documento hay que volver a componer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cambio {
    Nada,
    /// Un solo párrafo del cuerpo: sección y bloque.
    Parrafo(usize, usize),
    /// A body paragraph (section and block) cut in two: it and the next block are new.
    Partido(usize, usize),
    /// Solo los comentarios, que no mueven el texto.
    Comentarios,
    Todo,
}
/// Lo que depende de lo que hay antes en el documento, o influye en lo de después.
fn depende(e: &Elem) -> bool {
    // Un campo de combinación enseña siempre lo mismo.
    if e.es("fldSimple") && e.atr("instr").is_some_and(|i| crate::combinar::leer_campo(&i).is_some()) {
        return e.elems().any(depende);
    }
    matches!(
        e.local(),
        "fldChar" | "instrText" | "fldSimple" | "footnoteReference" | "endnoteReference" | "footnoteRef" | "endnoteRef" | "drawing" | "pict" | "object" | "sectPr" | "AlternateContent" | "sdt" | "oMath" | "oMathPara" | "commentRangeStart" | "commentRangeEnd"
    ) || e.elems().any(depende)
}

const ORDEN_R: &[&str] = &[
    "rStyle", "rFonts", "b", "bCs", "i", "iCs", "caps", "smallCaps", "strike", "dstrike", "outline", "shadow", "emboss", "imprint", "noProof", "snapToGrid", "vanish",
    "webHidden", "color", "spacing", "w", "kern", "position", "sz", "szCs", "highlight", "u", "effect", "bdr", "shd", "fitText", "vertAlign", "rtl", "cs", "em", "lang",
    "eastAsianLayout", "specVanish", "oMath", "rPrChange",
];
const ORDEN_P: &[&str] = &[
    "pStyle", "keepNext", "keepLines", "pageBreakBefore", "framePr", "widowControl", "numPr", "suppressLineNumbers", "pBdr", "shd", "tabs", "suppressAutoHyphens", "kinsoku",
    "wordWrap", "overflowPunct", "topLinePunct", "autoSpaceDE", "autoSpaceDN", "bidi", "adjustRightInd", "snapToGrid", "spacing", "ind", "contextualSpacing", "mirrorIndents",
    "suppressOverlap", "jc", "textDirection", "textAlignment", "textboxTightWrap", "outlineLvl", "divId", "cnfStyle", "rPr", "sectPr", "pPrChange",
];
/// Nombre interno, nombre a la vista, y propiedades si hay que crearlo.
const ESTILOS: [(&str, &str, &str, &str); 8] = [
    ("normal", "Normal", "", ""),
    ("heading 1", "Título 1", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"360\" w:after=\"80\"/><w:outlineLvl w:val=\"0\"/>", "<w:color w:val=\"1F4E79\"/><w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/>"),
    ("heading 2", "Título 2", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"240\" w:after=\"80\"/><w:outlineLvl w:val=\"1\"/>", "<w:color w:val=\"1F4E79\"/><w:sz w:val=\"30\"/><w:szCs w:val=\"30\"/>"),
    ("heading 3", "Título 3", "<w:keepNext/><w:keepLines/><w:spacing w:before=\"200\" w:after=\"60\"/><w:outlineLvl w:val=\"2\"/>", "<w:b/><w:bCs/><w:color w:val=\"1F4E79\"/><w:sz w:val=\"25\"/><w:szCs w:val=\"25\"/>"),
    ("title", "Título", "<w:spacing w:after=\"120\"/><w:contextualSpacing/>", "<w:sz w:val=\"56\"/><w:szCs w:val=\"56\"/>"),
    ("subtitle", "Subtítulo", "<w:spacing w:after=\"160\"/>", "<w:color w:val=\"595959\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/>"),
    ("caption", "Leyenda", "<w:spacing w:before=\"60\" w:after=\"200\"/>", "<w:i/><w:iCs/><w:color w:val=\"44546A\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/>"),
    ("quote", "Cita", "<w:spacing w:before=\"160\" w:after=\"160\"/><w:ind w:left=\"567\" w:right=\"567\"/>", "<w:i/><w:iCs/><w:color w:val=\"404040\"/>"),
];
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

// ---------- Sobre un párrafo suelto ----------

/// Segmentos con su principio.
fn tramos(f: &[Fuente]) -> impl Iterator<Item = (u32, Fuente)> + '_ {
    f.iter().scan(0, |p, x| {
        let a = *p;
        *p += x.largo;
        Some((a, *x))
    })
}
fn largo(f: &[Fuente]) -> u32 {
    f.iter().map(|x| x.largo).sum()
}
fn poner_t(e: &mut Elem, s: &str) {
    e.poner_texto(s);
    if s.starts_with(' ') || s.ends_with(' ') || s.contains("  ") {
        e.poner_atr("xml:space", "preserve");
    }
}
/// Sin nada dentro más que sus propiedades.
fn hueco(e: &Elem) -> bool {
    matches!(e.local(), "r" | "hyperlink" | "smartTag" | "ins" | "moveTo" | "del" | "moveFrom" | "Choice" | "AlternateContent" | "fldSimple")
        && e.elems().all(|h| matches!(h.local(), "rPr" | "smartTagPr" | "Fallback" | "bookmarkStart" | "bookmarkEnd" | "proofErr"))
        && e.elems().all(|h| !h.local().starts_with("bookmark"))
}
/// Quita un elemento y lo que se quede vacío a su alrededor.
fn quitar(e: &mut Elem, id: u32) -> bool {
    let Some(i) = e.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.buscar(id).is_some())) else { return false };
    let Hijo::E(x) = &mut e.hijos[i] else { return false };
    if x.id == id || quitar(x, id) && hueco(x) {
        e.hijos.remove(i);
    }
    true
}
// Un campo (fecha, referencia, índice…) guarda su último resultado, que se pierde al actualizarlo.
// Lo que se escribe en sus bordes va fuera.
#[derive(Default)]
struct Campo {
    /// Marcas de principio y de final, si están en el párrafo.
    ini: Option<u32>,
    fin: Option<u32>,
    simple: bool,
    dentro: HashSet<u32>,
    /// Marcas e instrucciones.
    marcas: Vec<u32>,
}
/// Campos de un párrafo, sin contar los que van dentro de otros.
fn campos(p: &Elem) -> Vec<Campo> {
    struct Est {
        v: Vec<Campo>,
        hondo: u32,
        vistos: HashSet<u32>,
    }
    fn mirar(e: &Elem, z: &mut Est) {
        for x in e.elems().filter(|x| !matches!(x.local(), "txbxContent" | "pPr" | "rPr")) {
            match x.local() {
                "fldSimple" if z.hondo == 0 => {
                    let mut c = Campo { ini: Some(x.id), fin: Some(x.id), simple: true, ..Default::default() };
                    x.recorrer(&mut |y| {
                        c.dentro.insert(y.id);
                    });
                    z.v.push(c);
                    continue;
                }
                "fldChar" => match x.atr("fldCharType").as_deref() {
                    Some("begin") => {
                        if z.hondo == 0 {
                            z.v.push(Campo { ini: Some(x.id), ..Default::default() });
                        }
                        z.hondo += 1;
                    }
                    Some("end") => {
                        if z.hondo == 0 {
                            // Empezó en otro párrafo.
                            z.v.push(Campo { dentro: z.vistos.clone(), ..Default::default() });
                        }
                        z.hondo = z.hondo.saturating_sub(1);
                        if let Some(c) = z.v.last_mut().filter(|_| z.hondo == 0) {
                            c.fin = Some(x.id);
                            c.marcas.push(x.id);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
            z.vistos.insert(x.id);
            if z.hondo > 0 {
                if let Some(c) = z.v.last_mut() {
                    c.dentro.insert(x.id);
                    if matches!(x.local(), "fldChar" | "instrText" | "delInstrText") {
                        c.marcas.push(x.id);
                    }
                }
            }
            mirar(x, z);
        }
    }
    let mut z = Est { v: vec![], hondo: 0, vistos: HashSet::new() };
    mirar(p, &mut z);
    z.v
}
/// Si la posición está justo en el borde de un campo, dónde cortar para quedar fuera de él.
fn borde(p: &Elem, f: &[Fuente], i: u32) -> Option<(Vec<usize>, Corte)> {
    let v = campos(p);
    if v.is_empty() {
        return None;
    }
    let en = |x: Option<(u32, Fuente)>| x.and_then(|x| v.iter().position(|c| c.dentro.contains(&x.1.id)));
    let izq = tramos(f).find(|(a, x)| i > *a && i <= a + x.largo);
    if izq.is_some_and(|(a, x)| i < a + x.largo) {
        return None;
    }
    let (ci, cd) = (en(izq), en(tramos(f).find(|(a, x)| *a == i && x.largo > 0)));
    if ci == cd {
        return None;
    }
    if let Some(c) = ci.map(|c| &v[c]).filter(|c| c.fin.is_some()) {
        return Some((p.camino(c.fin?)?, Corte::Tras));
    }
    let c = cd.map(|c| &v[c])?;
    Some((p.camino(c.ini?)?, Corte::Antes))
}
/// Abre hueco en un punto, partiendo la tirada si hace falta. Devuelve el padre y el sitio.
fn separar(a: &mut Arbol, p: &mut Elem, c: &[usize], m: Corte) -> Option<(Vec<usize>, usize)> {
    let r = c.len() - 1;
    if !p.en(&c[..r])?.es("r") {
        return Some((c[..r].to_vec(), c[r] + matches!(m, Corte::Tras) as usize));
    }
    let padre = c[..r - 1].to_vec();
    let e = p.en_mut(&c[..r])?;
    let n = cortar(a, e, &c[r..], m);
    let sobra = hueco(e);
    let x = p.en_mut(&padre)?;
    let mut k = c[r - 1];
    if sobra {
        x.hijos.remove(k);
    } else {
        k += 1;
    }
    if !hueco(&n) {
        x.hijos.insert(k, Hijo::E(n));
    }
    Some((padre, k))
}
/// Camino hasta la alternativa (`AlternateContent`) en la que está un elemento.
fn alternativa(p: &Elem, id: u32) -> Option<(Vec<usize>, usize)> {
    let c = p.camino(id)?;
    let n = (0..c.len()).find(|n| p.en(&c[..*n]).is_some_and(|e| e.es("AlternateContent")))?;
    Some((c[..n].to_vec(), c[n]))
}
/// Deja solo la versión que se ve: cambiar una y no la otra enseñaría cosas distintas en cada programa.
fn abrir_alternativa(p: &mut Elem, id: u32) {
    let Some((c, rama)) = alternativa(p, id) else { return };
    let Some((k, padre)) = c.split_last() else { return };
    let Some(x) = p.en_mut(padre) else { return };
    let Some(Hijo::E(e)) = x.hijos.get_mut(*k) else { return };
    let Some(Hijo::E(r)) = e.hijos.get_mut(rama) else { return };
    let v = std::mem::take(&mut r.hijos);
    x.hijos.splice(*k..*k + 1, v);
}
/// Lo mismo, si la posición cae en mitad de un texto con alternativas.
fn abrir_en(p: &mut Elem, f: &[Fuente], i: u32) {
    if let Some((_, x)) = tramos(f).find(|(a, x)| x.id != 0 && x.texto && i > *a && i < a + x.largo) {
        abrir_alternativa(p, x.id);
    }
}
fn borrar_en(p: &mut Elem, f: &[Fuente], a: u32, b: u32) {
    let rpr = formato_en(p, f, a + 1);
    // Sin resultado, el campo entero se va.
    let mut marcas = vec![];
    for c in campos(p).into_iter().filter(|c| !c.simple && c.ini.is_some() && c.fin.is_some()) {
        let mut v = tramos(f).filter(|(_, x)| x.largo > 0 && c.dentro.contains(&x.id)).peekable();
        if v.peek().is_some() && v.all(|(i, x)| i >= a && i + x.largo <= b) {
            marcas.extend(c.marcas);
        }
    }
    for (_, x) in tramos(f).filter(|(i, x)| x.id != 0 && a.max(*i) < b.min(i + x.largo)) {
        // Los dibujos se quitan con sus dos versiones; un texto, o lo que venga de la de repuesto, se abre.
        if x.texto || alternativa(p, x.id).is_some_and(|(c, k)| p.en(&c).and_then(|e| e.hijos.get(k)).is_some_and(|h| matches!(h, Hijo::E(e) if e.es("Fallback")))) {
            abrir_alternativa(p, x.id);
        }
    }
    for (ini, x) in tramos(f) {
        let fin = ini + x.largo;
        let (d, h) = (a.max(ini), b.min(fin));
        if x.id == 0 || d >= h {
            continue;
        }
        if d == ini && h == fin {
            quitar(p, x.id);
        } else if x.texto {
            if let Some(t) = p.buscar_mut(x.id) {
                let mut s = t.texto();
                s.replace_range((d - ini) as usize..(h - ini) as usize, "");
                poner_t(t, &s);
            }
        }
    }
    marcas.into_iter().for_each(|m| {
        quitar(p, m);
    });
    if a == 0 && b >= largo(f) {
        poner_marca(p, rpr);
    }
}
/// Deja solo el texto que se ve al aceptar los cambios.
fn limpiar_cambios(e: &mut Elem) {
    let mut i = 0;
    while i < e.hijos.len() {
        match &mut e.hijos[i] {
            Hijo::E(x) if matches!(x.local(), "del" | "moveFrom") => {
                e.hijos.remove(i);
            }
            Hijo::E(x) if matches!(x.local(), "ins" | "moveTo") => {
                let v = std::mem::take(&mut x.hijos);
                e.hijos.splice(i..i + 1, v);
            }
            Hijo::E(x) => {
                if matches!(x.local(), "rPr" | "pPr") {
                    x.hijos.retain(|h| !matches!(h, Hijo::E(y) if matches!(y.local(), "ins" | "del" | "rPrChange" | "pPrChange")));
                }
                limpiar_cambios(x);
                i += 1;
            }
            _ => i += 1,
        }
    }
}
/// Formato con el que se escribirá en el párrafo vacío.
fn poner_marca(p: &mut Elem, rpr: Option<Elem>) {
    let (Some(r), Some(pp)) = (rpr, p.hijo_mut("pPr")) else { return };
    pp.quitar("rPr");
    insertar(pp, r, ORDEN_P);
}
/// Camino hasta un elemento, sin bajar más allá de los hijos de su tirada.
fn camino(p: &Elem, id: u32) -> Option<Vec<usize>> {
    let mut c = p.camino(id)?;
    let corta = (0..c.len()).rev().find(|n| p.en(&c[..*n]).is_some_and(|e| e.es("r")))?;
    c.truncate(corta + 1);
    Some(c)
}
fn en_enlace(p: &Elem, id: u32) -> bool {
    p.camino(id).is_some_and(|c| (0..c.len()).any(|n| p.en(&c[..n]).is_some_and(|e| e.es("hyperlink"))))
}
fn limpia_rpr(e: &Elem) -> Elem {
    let mut e = e.clone();
    for n in ["ins", "del", "moveFrom", "moveTo", "rPrChange"] {
        e.quitar(n);
    }
    e
}
/// Formato de lo que se escriba en esa posición.
fn formato_en(p: &Elem, f: &[Fuente], i: u32) -> Option<Elem> {
    let cerca = tramos(f).filter(|(_, x)| x.id != 0).min_by_key(|(a, x)| {
        // Mejor lo de la izquierda.
        if i > *a && i <= a + x.largo { 0 } else if i <= *a { (a - i) * 2 + 1 } else { (i - a - x.largo) * 2 }
    });
    if let Some((_, x)) = cerca {
        let c = camino(p, x.id)?;
        return p.en(&c[..c.len() - 1])?.hijo("rPr").map(limpia_rpr);
    }
    p.hijo("pPr")?.hijo("rPr").map(limpia_rpr)
}
#[derive(Clone, Copy)]
enum Corte {
    Antes,
    Tras,
    Dentro(usize),
}
/// Parte un elemento en dos por un punto. Devuelve la segunda mitad.
fn cortar(a: &mut Arbol, e: &mut Elem, c: &[usize], m: Corte) -> Elem {
    let i = c[0];
    let mut der: Vec<Hijo>;
    if c.len() == 1 {
        let k = match m {
            Corte::Antes => i,
            _ => i + 1,
        };
        der = e.hijos.split_off(k.min(e.hijos.len()));
        if let (Corte::Dentro(b), Some(Hijo::E(t))) = (m, e.hijos.get_mut(i)) {
            let s = t.texto();
            let mut n = a.copia(t);
            poner_t(t, &s[..b]);
            poner_t(&mut n, &s[b..]);
            der.insert(0, Hijo::E(n));
        }
    } else {
        der = e.hijos.split_off(i + 1);
        if let Some(Hijo::E(x)) = e.hijos.get_mut(i) {
            let d = cortar(a, x, &c[1..], m);
            let vacio = hueco(x);
            if !hueco(&d) {
                der.insert(0, Hijo::E(d));
            }
            if vacio {
                e.hijos.remove(i);
            }
        }
    }
    let mut n = e.clone();
    n.hijos.clear();
    n.id = a.nuevo_id();
    for h in e.elems().filter(|h| matches!(h.local(), "rPr" | "smartTagPr" | "pPr" | "sdtPr")) {
        let mut h = a.copia(h);
        if h.es("sdtPr") {
            h.quitar("id");
        }
        n.hijos.push(Hijo::E(h));
    }
    // Las propiedades ya están: no se repiten si el corte las dejó a la derecha.
    der.retain(|h| !matches!(h, Hijo::E(x) if matches!(x.local(), "rPr" | "pPr" | "sdtPr") && n.hijo(x.local()).is_some()));
    n.hijos.append(&mut der);
    n
}
/// Dónde cortar para separar lo que hay antes y después de una posición.
fn punto(p: &Elem, f: &[Fuente], i: u32) -> Option<(Vec<usize>, Corte)> {
    for (a, x) in tramos(f).filter(|x| x.1.id != 0) {
        if i > a && i < a + x.largo && x.texto {
            return Some((camino(p, x.id)?, Corte::Dentro((i - a) as usize)));
        }
    }
    let izq = tramos(f).filter(|(a, x)| x.id != 0 && a + x.largo == i).last();
    if let Some((_, x)) = izq {
        return Some((camino(p, x.id)?, Corte::Tras));
    }
    let der = tramos(f).find(|(a, x)| x.id != 0 && *a >= i);
    der.and_then(|(_, x)| Some((camino(p, x.id)?, Corte::Antes)))
}
/// Separa las tiradas para que una posición quede justo entre dos.
fn aislar(a: &mut Arbol, p: &mut Elem, f: &mut Vec<Fuente>, i: u32) {
    abrir_en(p, f, i);
    let Some((c, m)) = punto(p, f, i) else { return };
    if let Corte::Dentro(b) = m {
        let k = tramos(f).position(|(x, y)| i > x && i < x + y.largo).unwrap_or(0);
        let t = f[k];
        let r = c.len() - 1;
        let Some(e) = p.en_mut(&c[..r]) else { return };
        let n = cortar(a, e, &c[r..], m);
        let nuevo = n.elems().find(|e| e.es("t")).map_or(0, |e| e.id);
        f[k].largo = b as u32;
        f.insert(k + 1, Fuente { id: nuevo, largo: t.largo - b as u32, texto: true, borrado: t.borrado });
        meter_tras(p, &c[..r], n);
    } else {
        let r = c.len() - 1;
        let Some(e) = p.en_mut(&c[..r]) else { return };
        let n = cortar(a, e, &c[r..], m);
        let sobra = hueco(e);
        if !hueco(&n) {
            meter_tras(p, &c[..r], n);
        }
        if sobra {
            if let Some(x) = p.en_mut(&c[..r - 1]) {
                x.hijos.remove(c[r - 1]);
            }
        }
    }
}
fn meter_tras(p: &mut Elem, c: &[usize], n: Elem) {
    if let Some(x) = p.en_mut(&c[..c.len() - 1]) {
        x.hijos.insert(c[c.len() - 1] + 1, Hijo::E(n));
    }
}
fn tras_ppr(p: &Elem) -> usize {
    p.hijos.iter().position(|h| matches!(h, Hijo::E(e) if e.es("pPr"))).map_or(0, |i| i + 1)
}

fn medida(t: &Elem, k: &str) -> f64 {
    t.atr(k).and_then(|v| v.parse().ok()).unwrap_or(0.)
}
fn apaisado(t: &Elem) -> bool {
    medida(t, "w") > medida(t, "h")
}
/// Pone el papel de pie o tumbado.
fn girar(t: &mut Elem, tumbado: bool) {
    let p = t.prefijo().to_string();
    if apaisado(t) != tumbado {
        let (w, h) = (t.atr("w").unwrap_or_default(), t.atr("h").unwrap_or_default());
        t.poner_atr(&format!("{p}:w"), &h);
        t.poner_atr(&format!("{p}:h"), &w);
    }
    t.quitar_atr("orient");
    if tumbado {
        t.poner_atr(&format!("{p}:orient"), "landscape");
    }
}

/// Control cuyo contenido volvería a su valor anterior al abrirlo.
fn suelto(pr: &Elem) -> bool {
    pr.elems().any(|x| matches!(x.local(), "dataBinding" | "showingPlcHdr"))
}
fn soltar(pr: &mut Elem) {
    pr.hijos.retain(|h| !matches!(h, Hijo::E(x) if matches!(x.local(), "dataBinding" | "showingPlcHdr")));
}
fn textos(e: &Elem, o: &mut String) {
    if matches!(e.local(), "t" | "tab" | "br" | "drawing" | "p") {
        o.push_str(e.local());
        o.push_str(&if e.es("t") { e.texto() } else { String::new() });
    }
    e.elems().for_each(|x| textos(x, o));
}

impl Editor {
    pub fn nuevo(b: Vec<u8>) -> R<Editor> {
        Self::de_paquete(Paquete::de_bytes(b).map_err(err)?)
    }
    pub fn en_blanco() -> Editor {
        Self::de_paquete(crate::nuevo::plantilla()).expect("plantilla propia")
    }
    pub fn de_paquete(mut q: Paquete) -> R<Editor> {
        let parte = q.principal().map_err(err)?;
        let arbol = Arbol::leer(&q.parte(&parte).map_err(err)?).map_err(err)?;
        let pre = arbol.raiz.prefijo().to_string();
        if pre.is_empty() || !arbol.raiz.es("document") {
            return Err("este documento usa una variante de formato que aquí solo se puede ver".into());
        }
        let rels = q.relaciones(&parte);
        if let Some(r) = rels.values().find(|r| r.tipo == "settings") {
            let aj = q.xml(&r.destino).unwrap_or_default();
            let on = |v: Option<&str>| matches!(v, Some("1" | "true" | "on"));
            if aj.hijo("documentProtection").is_some_and(|p| on(p.atr("enforcement"))) {
                return Err("el documento está protegido contra cambios".into());
            }
        }
        let mut e = Editor {
            q,
            parte,
            arbol,
            otras: vec![],
            grupos: HashMap::new(),
            autor: autor_del_sistema(),
            busqueda: Busqueda::default(),
            sig_rev: 0,
            pre,
            imagenes: Default::default(),
            doc: Documento::default(),
            ids: vec![],
            orden: HashMap::new(),
            enlazados: false,
            curso: vec![],
            hechos: vec![],
            deshechos: vec![],
            sig: 1,
            base: 0,
            guardado: 0,
            tocados: HashSet::new(),
            pend: Pendiente { todo: true, ..Default::default() },
            cambio: Cambio::Todo,
        };
        e.arbol.raiz.recorrer(&mut |x| e.enlazados |= x.es("sdtPr") && suelto(x));
        e.cargar_partes();
        e.releer()?;
        if e.ids.is_empty() {
            return Err("no hay texto que editar".into());
        }
        Ok(e)
    }
    /// Qué ha cambiado desde la última llamada.
    /// La próxima vez hay que componerlo todo: ha cambiado cómo se enseña.
    pub fn forzar_todo(&mut self) {
        self.cambio = Cambio::Todo;
    }
    pub fn tomar_cambio(&mut self) -> Cambio {
        std::mem::replace(&mut self.cambio, Cambio::Nada)
    }
    /// Relee un solo párrafo si no influye en el resto. Al teclear, lo normal.
    fn releer_parrafo(&mut self, viejo: &Elem, nuevo: &Elem) -> Option<(usize, usize)> {
        let pp = |e: &Elem| e.hijo("pPr").map(|p| format!("{:?}", p.a_nodo()));
        if depende(viejo) || depende(nuevo) || pp(viejo) != pp(nuevo) {
            return None;
        }
        let (s, b) = self.doc.secciones.iter().enumerate().find_map(|(i, s)| Some((i, s.bloques.iter().position(|b| matches!(b, Bloque::Parrafo(p) if p.id == nuevo.id))?)))?;
        let mut raiz = self.arbol.raiz.sin_hijos();
        let mut cuerpo = self.arbol.raiz.hijo("body")?.sin_hijos();
        cuerpo.hijos = vec![Hijo::E(viejo.clone()), Hijo::E(nuevo.clone())];
        raiz.hijos.push(Hijo::E(cuerpo));
        let mut d = Documento::leer(&mut self.q, &self.parte, &raiz.a_nodo(), &mut self.imagenes).ok()?;
        let mut v = std::mem::take(&mut d.secciones.first_mut()?.bloques).into_iter();
        let (Some(Bloque::Parrafo(mut a)), Some(Bloque::Parrafo(mut n)), None) = (v.next(), v.next(), v.next()) else { return None };
        let Bloque::Parrafo(actual) = &mut self.doc.secciones[s].bloques[b] else { return None };
        // Solo vale si leído a solas sale lo mismo que leído en su sitio.
        a.marca = actual.marca.clone();
        if format!("{a:?}") != format!("{actual:?}") {
            return None;
        }
        n.marca = actual.marca.take();
        *actual = n;
        self.doc.hay_cambios |= d.hay_cambios;
        Some((s, b))
    }
    /// Reads only the two halves of a paragraph cut by Enter, if nothing else depends on them.
    /// Reading the whole document again took most of the time of an Enter in a long one.
    fn releer_partido(&mut self, viejo: &Elem, a: &Elem, b: &Elem) -> Option<(usize, usize)> {
        let pp = |e: &Elem| e.hijo("pPr").map(|p| format!("{:?}", p.a_nodo()));
        if depende(viejo) || depende(a) || depende(b) || pp(viejo) != pp(a) || self.grupos.get(&viejo.id) != Some(&0) {
            return None;
        }
        let (s, k) = self.doc.secciones.iter().enumerate().find_map(|(i, s)| Some((i, s.bloques.iter().position(|b| matches!(b, Bloque::Parrafo(p) if p.id == viejo.id))?)))?;
        let mut raiz = self.arbol.raiz.sin_hijos();
        let mut cuerpo = self.arbol.raiz.hijo("body")?.sin_hijos();
        cuerpo.hijos = vec![Hijo::E(viejo.clone()), Hijo::E(a.clone()), Hijo::E(b.clone())];
        raiz.hijos.push(Hijo::E(cuerpo));
        let mut d = Documento::leer(&mut self.q, &self.parte, &raiz.a_nodo(), &mut self.imagenes).ok()?;
        let mut v = std::mem::take(&mut d.secciones.first_mut()?.bloques).into_iter();
        let (Some(Bloque::Parrafo(mut v0)), Some(Bloque::Parrafo(pa)), Some(Bloque::Parrafo(pb)), None) = (v.next(), v.next(), v.next(), v.next()) else { return None };
        let Bloque::Parrafo(actual) = &self.doc.secciones[s].bloques[k] else { return None };
        // Lists count from what comes before: their marks need the whole document.
        if actual.marca.is_some() || pa.marca.is_some() || pb.marca.is_some() || actual.prop.num.is_some() || pb.prop.num.is_some() {
            return None;
        }
        // Only valid if read alone it comes out as read in its place.
        v0.marca = None;
        if format!("{v0:?}") != format!("{actual:?}") || self.grupos.contains_key(&pb.id) {
            return None;
        }
        let (ida, idb) = (pa.id, pb.id);
        let bl = &mut self.doc.secciones[s].bloques;
        bl[k] = Bloque::Parrafo(pa);
        bl.insert(k + 1, Bloque::Parrafo(pb));
        self.doc.hay_cambios |= d.hay_cambios;
        let i = *self.orden.get(&ida)?;
        self.ids.insert(i + 1, idb);
        self.grupos.insert(idb, 0);
        for (j, p) in self.ids.iter().enumerate().skip(i + 1) {
            self.orden.insert(*p, j);
        }
        Some((s, k))
    }
    /// Notas, comentarios, encabezados y pies, para editarlos con el documento.
    fn cargar_partes(&mut self) {
        let rels = self.q.relaciones(&self.parte);
        let mut v: Vec<String> = rels
            .values()
            .filter(|r| !r.externa && matches!(r.tipo.as_str(), "footnotes" | "endnotes" | "comments" | "commentsExtended" | "header" | "footer"))
            .map(|r| r.destino.clone())
            .collect();
        v.sort();
        v.dedup();
        for n in v {
            self.cargar_parte(&n);
        }
    }
    pub(crate) fn cargar_parte(&mut self, n: &str) -> Option<usize> {
        if let Some(i) = self.otras.iter().position(|p| p.nombre == n) {
            return Some(i);
        }
        let mut a = Arbol::leer(&self.q.parte(n).ok()?).ok()?;
        a.raiz = self.arbol.copia(&a.raiz);
        self.otras.push(Parte { nombre: n.to_string(), arbol: a, sucia: false });
        Some(self.otras.len() - 1)
    }
    /// Parte en la que está un elemento; `None` si es el documento.
    pub(crate) fn parte_de_id(&self, id: u32) -> Option<usize> {
        self.otras.iter().position(|p| p.arbol.raiz.buscar(id).is_some())
    }
    /// Raíz del árbol en el que está un elemento.
    pub(crate) fn raiz(&self, id: u32) -> &Elem {
        match self.parte_de_id(id) {
            Some(i) => &self.otras[i].arbol.raiz,
            None => &self.arbol.raiz,
        }
    }
    fn elem_mut(&mut self, id: u32) -> Option<&mut Elem> {
        match self.parte_de_id(id) {
            Some(i) => {
                self.otras[i].sucia = true;
                self.otras[i].arbol.raiz.buscar_mut(id)
            }
            None => self.arbol.raiz.buscar_mut(id),
        }
    }
    /// Las otras partes, con sus identificadores, para leerlas.
    fn partes_leidas(&mut self) -> crate::lector::Partes {
        let mut m = crate::lector::Partes::new();
        for p in &mut self.otras {
            if std::mem::take(&mut p.sucia) {
                self.q.poner(&p.nombre, p.arbol.escribir());
            }
            m.insert(p.nombre.clone(), p.arbol.raiz.a_nodo());
        }
        m
    }
    fn releer(&mut self) -> R<()> {
        self.q.renovar();
        let p = std::mem::take(&mut self.pend);
        if !p.todo && p.parrafos.is_empty() && p.partidos.is_empty() {
            if p.comentarios {
                // El texto no se mueve: basta con leer otra vez los comentarios.
                let x = self.partes_leidas();
                self.doc.comentarios = Documento::comentarios_con(&mut self.q, &self.parte, &x);
                #[cfg(debug_assertions)]
                {
                    let d = Documento::leer_con(&mut self.q, &self.parte, &self.arbol.raiz.a_nodo(), &mut self.imagenes, &x).map_err(err)?;
                    assert!(d.comentarios == self.doc.comentarios, "comentarios distintos");
                }
                self.cambio = if matches!(self.cambio, Cambio::Nada | Cambio::Comentarios) { Cambio::Comentarios } else { Cambio::Todo };
            }
            return Ok(());
        }
        if let (false, false, [], [(v, a, b)]) = (p.todo, p.comentarios, &p.parrafos[..], &p.partidos[..]) {
            if let Some((s, k)) = self.releer_partido(v, a, b) {
                #[cfg(debug_assertions)]
                {
                    let x = self.partes_leidas();
                    let d = Documento::leer_con(&mut self.q, &self.parte, &self.arbol.raiz.a_nodo(), &mut self.imagenes, &x).map_err(err)?;
                    assert!(format!("{:?}", d.secciones) == format!("{:?}", self.doc.secciones), "lectura rápida distinta al partir");
                }
                self.cambio = if self.cambio == Cambio::Nada { Cambio::Partido(s, k) } else { Cambio::Todo };
                return Ok(());
            }
        }
        if let (false, false, [(a, n)], []) = (p.todo, p.comentarios, &p.parrafos[..], &p.partidos[..]) {
            if let Some((s, b)) = self.releer_parrafo(a, n) {
                // En las pruebas, el atajo tiene que dar lo mismo que leerlo todo.
                #[cfg(debug_assertions)]
                {
                    let x = self.partes_leidas();
                    let d = Documento::leer_con(&mut self.q, &self.parte, &self.arbol.raiz.a_nodo(), &mut self.imagenes, &x).map_err(err)?;
                    assert!(format!("{:?}", d.secciones) == format!("{:?}", self.doc.secciones), "lectura rápida distinta");
                }
                let c = Cambio::Parrafo(s, b);
                self.cambio = if self.cambio == Cambio::Nada || self.cambio == c { c } else { Cambio::Todo };
                return Ok(());
            }
        }
        self.cambio = Cambio::Todo;
        let n = self.arbol.raiz.a_nodo();
        let x = self.partes_leidas();
        let (ver, registrar) = (self.doc.ver_cambios, self.doc.registrar);
        let primera = self.doc.secciones.is_empty();
        self.doc = Documento::leer_con(&mut self.q, &self.parte, &n, &mut self.imagenes, &x).map_err(err)?;
        if !primera {
            (self.doc.ver_cambios, self.doc.registrar) = (ver, registrar);
        }
        self.ids.clear();
        self.grupos.clear();
        let (ids, grupos) = (&mut self.ids, &mut self.grupos);
        let mut poner = |g: u32, b: &[Bloque]| {
            parrafos(b, &mut |p| {
                if p.id != 0 && grupos.insert(p.id, g).is_none() {
                    ids.push(p.id)
                }
            })
        };
        for s in &self.doc.secciones {
            poner(0, &s.bloques);
        }
        for (i, n) in self.doc.notas.iter().enumerate() {
            poner(1 + i as u32, &n.bloques);
        }
        let mut g = 1 + self.doc.notas.len() as u32;
        for s in &self.doc.secciones {
            for z in s.cabeceras.iter().chain(&s.pies).flatten() {
                poner(g, z);
                g += 1;
            }
        }
        self.orden = self.ids.iter().enumerate().map(|(i, p)| (*p, i)).collect();
        Ok(())
    }
    pub fn parrafo(&self, id: u32) -> Option<&Parrafo> {
        let mut r = None;
        todos_los_parrafos(&self.doc, &mut |p| {
            if p.id == id && r.is_none() {
                r = Some(p)
            }
        });
        r
    }
    /// Si el párrafo es del cuerpo del documento, y no de una nota, un encabezado o un pie.
    pub fn en_cuerpo(&self, p: u32) -> bool {
        self.grupos.get(&p) == Some(&0)
    }
    /// Si el párrafo es de un encabezado o un pie.
    pub fn en_zona(&self, p: u32) -> bool {
        self.grupos.get(&p).is_some_and(|g| *g > self.doc.notas.len() as u32)
    }
    pub fn logico(&self, id: u32) -> String {
        self.parrafo(id).map(Parrafo::logico).unwrap_or_default()
    }
    fn fuentes(&self, id: u32) -> Vec<Fuente> {
        self.parrafo(id).map(|p| p.fuentes.clone()).unwrap_or_default()
    }
    pub fn largo(&self, id: u32) -> u32 {
        largo(&self.fuentes(id))
    }
    pub fn inicio(&self) -> Sitio {
        Sitio { p: self.ids[0], i: 0 }
    }
    pub fn final_(&self) -> Sitio {
        let p = self.ids[self.ids.len() - 1];
        Sitio { p, i: self.largo(p) }
    }
    /// Párrafo anterior o siguiente.
    pub fn vecino(&self, p: u32, d: i32) -> Option<u32> {
        let i = *self.orden.get(&p)? as i64 + d as i64;
        self.ids.get(usize::try_from(i).ok()?).copied().filter(|q| self.grupos.get(q) == self.grupos.get(&p))
    }
    pub fn existe(&self, s: Sitio) -> bool {
        self.orden.contains_key(&s.p) && s.i <= self.largo(s.p)
    }
    /// La selección en el orden del documento.
    pub fn ordenada(&self, s: Seleccion) -> Seleccion {
        let k = |x: Sitio| (self.orden.get(&x.p).copied().unwrap_or(0), x.i);
        if k(s.0) <= k(s.1) { s } else { (s.1, s.0) }
    }
    pub fn cambiado(&self) -> bool {
        self.hechos.last().map_or(self.base, |p| p.id) != self.guardado
    }
    pub fn marcar_guardado(&mut self) {
        self.cerrar_grupo();
        self.guardado = self.hechos.last().map_or(self.base, |p| p.id);
    }
    /// Número del estado actual: cambia con cada edición, también al teclear seguido.
    pub fn version(&self) -> u64 {
        self.hechos.last().map_or(self.base, |p| p.id)
    }
    /// Queda con cambios sin guardar aunque no se haya editado (un documento recuperado).
    pub fn sin_guardar(&mut self) {
        self.guardado = u64::MAX;
    }
    pub fn cerrar_grupo(&mut self) {
        if let Some(p) = self.hechos.last_mut() {
            p.abierto = false;
        }
    }
    pub fn puede(&self) -> (bool, bool) {
        (!self.hechos.is_empty(), !self.deshechos.is_empty())
    }

    // ---------- Cambios que se pueden deshacer ----------

    fn aplicar(&mut self, s: Sust) -> Option<Sust> {
        let comentario = self.parte_de_id(s.padre).is_some_and(|i| self.otras[i].nombre.contains("comments"));
        let p = self.elem_mut(s.padre)?;
        let n = s.nuevos.len();
        let nuevo = match &s.nuevos[..] {
            [Hijo::E(e)] if e.es("p") => Some(e.clone()),
            _ => None,
        };
        let mitades = match &s.nuevos[..] {
            [Hijo::E(a), Hijo::E(b)] if a.es("p") && b.es("p") => Some((a.clone(), b.clone())),
            _ => None,
        };
        let viejos: Vec<Hijo> = p.hijos.splice(s.i..s.i + s.n, s.nuevos).collect();
        match (&viejos[..], nuevo, mitades) {
            _ if comentario => self.pend.comentarios = true,
            ([Hijo::E(v)], Some(n), _) if v.id == n.id => self.pend.parrafos.push((v.clone(), n)),
            ([Hijo::E(v)], _, Some((a, b))) if v.id == a.id => self.pend.partidos.push((v.clone(), a, b)),
            _ => self.pend.todo = true,
        }
        Some(Sust { padre: s.padre, i: s.i, n, nuevos: viejos })
    }
    fn sust(&mut self, padre: u32, i: usize, n: usize, nuevos: Vec<Hijo>) {
        let Some(c) = self.aplicar(Sust { padre, i, n, nuevos }) else { return };
        let mas = if self.enlazados { self.soltar_controles(&c) } else { vec![] };
        self.curso.push(c);
        for (sdt, k, pr) in mas {
            let x = self.aplicar(Sust { padre: sdt, i: k, n: 1, nuevos: vec![Hijo::E(pr)] });
            self.curso.extend(x);
        }
    }
    /// Un control con otro texto deja de estar enlazado a su valor guardado aparte.
    fn soltar_controles(&mut self, c: &Sust) -> Vec<(u32, usize, Elem)> {
        let junto = |v: &[Hijo]| {
            let mut o = String::new();
            v.iter().for_each(|h| if let Hijo::E(e) = h { textos(e, &mut o) });
            o
        };
        let viejo = |id: u32| c.nuevos.iter().find_map(|h| if let Hijo::E(e) = h { e.buscar(id) } else { None });
        let Some(p) = self.elem_mut(c.padre) else { return vec![] };
        let ahora = &mut p.hijos[c.i..c.i + c.n];
        if junto(&c.nuevos) == junto(ahora) {
            return vec![];
        }
        for h in ahora {
            let Hijo::E(e) = h else { continue };
            e.recorrer_mut(&mut |x| {
                if x.es("sdt") && x.hijo("sdtPr").is_some_and(suelto) {
                    let t = |x: &Elem| {
                        let mut o = String::new();
                        textos(x, &mut o);
                        o
                    };
                    if viejo(x.id).is_none_or(|v| t(v) != t(x)) {
                        if let Some(pr) = x.hijo_mut("sdtPr") {
                            soltar(pr);
                        }
                    }
                }
            });
        }
        let raiz = self.raiz(c.padre);
        let Some(camino) = raiz.camino(c.padre) else { return vec![] };
        (0..=camino.len())
            .filter_map(|n| raiz.en(&camino[..n]).filter(|x| x.es("sdt")))
            .filter_map(|x| {
                let k = x.hijos.iter().position(|h| matches!(h, Hijo::E(p) if p.es("sdtPr") && suelto(p)))?;
                let Hijo::E(pr) = &x.hijos[k] else { return None };
                let mut pr = pr.clone();
                soltar(&mut pr);
                Some((x.id, k, pr))
            })
            .collect()
    }
    fn deshacer_curso(&mut self) {
        while let Some(s) = self.curso.pop() {
            self.aplicar(s);
        }
    }
    /// Ejecuta una operación entera: si falla, no queda nada a medias.
    fn paso(&mut self, sel: Seleccion, teclea: bool, f: impl FnOnce(&mut Self) -> R<Seleccion>) -> R<Seleccion> {
        if !self.existe(sel.0) || !self.existe(sel.1) {
            return Err("el cursor no está en un texto que se pueda editar".into());
        }
        let r = f(self).and_then(|d| self.releer().map(|_| d));
        match r {
            Ok(d) => {
                if self.curso.is_empty() {
                    return Ok(d);
                }
                let cambios = std::mem::take(&mut self.curso);
                self.deshechos.clear();
                // Las letras seguidas se deshacen juntas.
                if let Some(u) = self.hechos.last_mut().filter(|u| teclea && u.abierto && u.despues == sel && cambios.len() == 1 && u.cambios.len() == 1) {
                    if (u.cambios[0].padre, u.cambios[0].i, u.cambios[0].n) == (cambios[0].padre, cambios[0].i, cambios[0].n) {
                        u.despues = d;
                        u.id = self.sig;
                        self.sig += 1;
                        return Ok(d);
                    }
                }
                self.hechos.push(Paso { id: self.sig, cambios, antes: sel, despues: d, abierto: teclea });
                self.sig += 1;
                if self.hechos.len() > MAX_PASOS {
                    self.base = self.hechos.remove(0).id;
                }
                Ok(d)
            }
            Err(e) => {
                self.deshacer_curso();
                self.releer()?;
                Err(e)
            }
        }
    }
    pub fn deshacer(&mut self, rehacer: bool) -> Option<Seleccion> {
        let p = if rehacer { self.deshechos.pop() } else { self.hechos.pop() }?;
        let mut otros = vec![];
        for s in p.cambios.into_iter().rev() {
            otros.extend(self.aplicar(s));
        }
        let sel = if rehacer { p.despues } else { p.antes };
        let q = Paso { cambios: otros, abierto: false, ..p };
        if rehacer { self.hechos.push(q) } else { self.deshechos.push(q) }
        self.releer().ok()?;
        self.existe(sel.1).then_some(sel).or_else(|| Some((self.inicio(), self.inicio())))
    }
    /// Contenedor de un párrafo, su posición en él y una copia.
    fn donde(&self, p: u32) -> R<(u32, usize, Elem)> {
        let r = || -> Option<_> {
            let r = self.raiz(p);
            let c = r.camino(p)?;
            let (i, resto) = c.split_last()?;
            Some((r.en(resto)?.id, *i, r.en(&c)?.clone()))
        };
        r().ok_or_else(|| "no se encuentra el párrafo".into())
    }
    fn poner_parrafo(&mut self, padre: u32, i: usize, e: Elem) {
        self.tocados.insert(e.id);
        self.sust(padre, i, 1, vec![Hijo::E(e)]);
    }

    // ---------- Construir ----------

    fn e(&mut self, n: &str, a: &[(&str, &str)]) -> Elem {
        let mut e = self.arbol.nuevo(&format!("{}:{n}", self.pre));
        for (k, v) in a {
            e.poner_atr(&format!("{}:{k}", self.pre), v);
        }
        e
    }
    /// XML escrito con el prefijo `w`.
    fn xml(&mut self, s: &str) -> Elem {
        let s = if self.pre == "w" { s.to_string() } else { s.replace("<w:", &format!("<{}:", self.pre)).replace("</w:", &format!("</{}:", self.pre)).replace(" w:", &format!(" {}:", self.pre)) };
        self.arbol.de_texto(&s)
    }
    /// Texto, tabuladores y saltos como hijos de una tirada.
    fn contenido(&mut self, s: &str) -> Vec<Hijo> {
        let mut v = vec![];
        for t in s.split_inclusive(['\t', '\n', '\u{b}', '\u{c}']) {
            let x = t.trim_end_matches(['\t', '\n', '\u{b}', '\u{c}']);
            if !x.is_empty() {
                let mut e = self.e("t", &[]);
                poner_t(&mut e, x);
                v.push(Hijo::E(e));
            }
            match t.chars().last() {
                Some('\t') => v.push(Hijo::E(self.e("tab", &[]))),
                Some('\n') => v.push(Hijo::E(self.e("br", &[]))),
                Some('\u{c}') => v.push(Hijo::E(self.e("br", &[("type", "page")]))),
                Some('\u{b}') => v.push(Hijo::E(self.e("br", &[("type", "column")]))),
                _ => {}
            }
        }
        v
    }
    fn tirada(&mut self, s: &str, rpr: Option<&Elem>) -> Elem {
        let mut r = self.e("r", &[]);
        if let Some(x) = rpr {
            r.hijos.push(Hijo::E(self.arbol.copia(x)));
        }
        r.hijos.extend(self.contenido(s));
        r
    }
    /// Escribe en una posición de un párrafo suelto.
    fn insertar_en(&mut self, p: &mut Elem, f: &[Fuente], i: u32, s: &str) {
        self.insertar_como(p, f, i, s, None)
    }
    /// Con `como`, siempre en una tirada aparte con el formato de esa otra posición.
    fn insertar_como(&mut self, p: &mut Elem, f: &[Fuente], i: u32, s: &str, como: Option<u32>) {
        if s.is_empty() {
            return;
        }
        // Con el control de cambios, o junto a texto borrado, se escribe fuera de los cambios.
        if self.doc.registrar || tramos(f).any(|(a, x)| x.borrado && i >= a && i <= a + x.largo) {
            let rpr = como.map(|c| formato_en(p, f, c));
            return self.insertar_rev(p, f, i, s, self.doc.registrar, rpr);
        }
        abrir_en(p, f, i);
        let borde = borde(p, f, i);
        let texto = |x: &Fuente| x.texto && x.id != 0 && alternativa(p, x.id).is_none();
        let izq = tramos(f).find(|(a, x)| i > *a && i <= a + x.largo);
        let der = tramos(f).find(|(a, x)| *a == i && x.largo > 0);
        let en_borde = izq.is_some_and(|(a, x)| i == a + x.largo);
        // Al final de un enlace se escribe fuera de él.
        let sale = izq.is_some_and(|(_, x)| en_borde && x.id != 0 && en_enlace(p, x.id)) && !der.is_some_and(|(_, x)| x.id != 0 && en_enlace(p, x.id));
        let especial = como.is_some() || s.contains(['\t', '\n', '\u{b}', '\u{c}']);
        let destino = izq.filter(|(_, x)| texto(x) && !sale).or(der.filter(|(_, x)| texto(x) && (sale || izq.is_none_or(|y| y.1.id == 0)) && !(i == 0 && en_enlace(p, x.id))));
        // Tras un campo, siempre fuera; delante, en el texto anterior si lo hay.
        let tras = borde.as_ref().is_some_and(|b| matches!(b.1, Corte::Tras));
        let destino = if tras || borde.is_some() && destino.is_some_and(|d| izq.is_none_or(|y| y.1.id != d.1.id)) { None } else { destino };
        if let Some((a, x)) = destino.filter(|_| !especial) {
            if let Some(t) = p.buscar_mut(x.id) {
                let mut v = t.texto();
                v.insert_str((i - a) as usize, s);
                poner_t(t, &v);
            }
            return;
        }
        let rpr = if sale { None } else { formato_en(p, f, como.unwrap_or(i)) };
        let nueva = self.tirada(s, rpr.as_ref());
        if let Some((c, m)) = borde {
            if let Some((d, k)) = separar(&mut self.arbol, p, &c, m) {
                if let Some(x) = p.en_mut(&d) {
                    x.hijos.insert(k, Hijo::E(nueva));
                }
            }
            return;
        }
        if sale {
            // Justo detrás del enlace, que cuelga del párrafo.
            let k = izq.and_then(|(_, x)| p.camino(x.id)).map_or(p.hijos.len(), |c| c[0] + 1);
            p.hijos.insert(k, Hijo::E(nueva));
            return;
        }
        let mut f = f.to_vec();
        aislar(&mut self.arbol, p, &mut f, i);
        // Detrás de la tirada de la izquierda, o delante de la de la derecha.
        let izq = tramos(&f).filter(|(a, x)| x.id != 0 && a + x.largo == i).last().and_then(|(_, x)| camino(p, x.id));
        let der = tramos(&f).find(|(a, x)| x.id != 0 && *a == i).and_then(|(_, x)| camino(p, x.id));
        match (izq, der) {
            (Some(c), _) => meter_tras(p, &c[..c.len() - 1], nueva),
            (_, Some(c)) => {
                let k = if i == 0 { c[0] } else { c[c.len() - 2] };
                let d = if i == 0 { &c[..0] } else { &c[..c.len() - 2] };
                if let Some(x) = p.en_mut(d) {
                    x.hijos.insert(k, Hijo::E(nueva));
                }
            }
            _ => {
                let k = if i == 0 && !f.is_empty() { tras_ppr(p) } else { p.hijos.len() };
                p.hijos.insert(k, Hijo::E(nueva));
            }
        }
    }
    /// Cambia un trozo por otro texto, con el formato de su principio.
    fn sustituir_en(&mut self, p: &mut Elem, f: &[Fuente], a: u32, b: u32, s: &str) {
        if a == b {
            return self.insertar_en(p, f, a, s);
        }
        if self.doc.registrar {
            let rpr = formato_en(p, f, a + 1);
            let mut f = f.to_vec();
            let q = self.tachar_en(p, &mut f, a, b);
            return self.insertar_rev(p, &f, b - q, s, true, Some(rpr));
        }
        let x = tramos(f).find(|(i, x)| a >= *i && a < i + x.largo && x.texto && x.id != 0);
        // Cambiar un campo entero, o salirse de él, se escribe aparte.
        let aparte = x.is_some_and(|(_, x)| {
            alternativa(p, x.id).is_some()
                || campos(p).iter().find(|c| c.dentro.contains(&x.id)).is_some_and(|c| {
                    let v = || tramos(f).filter(|(_, y)| y.largo > 0 && c.dentro.contains(&y.id));
                    let (d, h) = (v().map(|y| y.0).min().unwrap_or(0), v().map(|y| y.0 + y.1.largo).max().unwrap_or(0));
                    b > h || a == d && b == h
                })
        });
        match x.filter(|_| !aparte && !s.contains(['\t', '\n', '\u{c}']) && !s.is_empty()) {
            Some((i, x)) => {
                let fin = i + x.largo;
                borrar_en(p, f, fin.max(a), b.max(fin));
                if let Some(t) = p.buscar_mut(x.id) {
                    let mut v = t.texto();
                    v.replace_range((a - i) as usize..(b.min(fin) - i) as usize, s);
                    poner_t(t, &v);
                }
            }
            None => {
                // Primero se escribe detrás y aparte: lo que se borra no se mueve.
                self.insertar_como(p, f, b, s, Some(a + 1));
                borrar_en(p, f, a, b);
            }
        }
    }
    /// Parte un párrafo suelto en dos.
    fn partir_en(&mut self, p: &mut Elem, f: &[Fuente], i: u32) -> Elem {
        abrir_en(p, f, i);
        let rpr = formato_en(p, f, i);
        let fin = i >= largo(f);
        let mut d = match borde(p, f, i).or_else(|| punto(p, f, i)).filter(|_| i > 0 && !fin) {
            Some((c, m)) => cortar(&mut self.arbol, p, &c, m),
            None => {
                let k = if i == 0 { tras_ppr(p) } else { p.hijos.len() };
                let der = p.hijos.split_off(k);
                let mut n = p.clone();
                n.id = self.arbol.nuevo_id();
                n.hijos = p.hijo("pPr").map(|x| Hijo::E(self.arbol.copia(x))).into_iter().collect();
                n.hijos.extend(der);
                n
            }
        };
        // La sección acaba en el segundo; los identificadores no se repiten.
        if let Some(pp) = p.hijo_mut("pPr") {
            pp.quitar("sectPr");
        }
        d.quitar_atr("paraId");
        d.quitar_atr("textId");
        if let Some(pp) = d.hijo_mut("pPr") {
            pp.quitar("pageBreakBefore");
        }
        if fin || i == 0 {
            let e = if fin { &mut d } else { &mut *p };
            if rpr.is_some() && e.hijo("pPr").is_none() {
                let pp = self.e("pPr", &[]);
                e.hijos.insert(0, Hijo::E(pp));
            }
            poner_marca(e, rpr);
        }
        d
    }
    /// Junta el segundo párrafo con el primero.
    fn unir_en(&mut self, a: &mut Elem, b: &mut Elem, a_vacio: bool, b_vacio: bool) {
        let pa = a.hijo("pPr").cloned();
        let pb = b.hijo("pPr").cloned();
        let seccion = pb.as_ref().and_then(|p| p.hijo("sectPr")).cloned();
        let mut pp = if a_vacio && !b_vacio { pb } else { pa };
        if let Some(p) = &mut pp {
            p.quitar("sectPr");
        }
        if let Some(s) = seccion {
            let p = pp.get_or_insert_with(|| self.e("pPr", &[]));
            insertar(p, s, ORDEN_P);
        }
        a.quitar("pPr");
        if let Some(p) = pp {
            a.hijos.insert(0, Hijo::E(p));
        }
        b.quitar("pPr");
        a.hijos.append(&mut b.hijos);
    }

    // ---------- Escribir y borrar ----------

    /// Párrafos que abarca la selección, en orden.
    fn abarca(&self, s: Seleccion) -> Vec<u32> {
        let (Some(a), Some(b)) = (self.orden.get(&s.0.p), self.orden.get(&s.1.p)) else { return vec![] };
        self.ids[*a..=*b].to_vec()
    }
    fn borrar_sel(&mut self, s: Seleccion) -> R<Sitio> {
        if self.doc.registrar {
            return self.borrar_rev(s);
        }
        let (a, b) = self.ordenada(s);
        if a == b {
            return Ok(a);
        }
        let (fa, fb) = (self.fuentes(a.p), self.fuentes(b.p));
        let (pa, ia, mut ea) = self.donde(a.p)?;
        if a.p == b.p {
            borrar_en(&mut ea, &fa, a.i, b.i);
            self.poner_parrafo(pa, ia, ea);
            return Ok(a);
        }
        let (pb, ib, mut eb) = self.donde(b.p)?;
        if pa == pb {
            borrar_en(&mut ea, &fa, a.i, largo(&fa));
            borrar_en(&mut eb, &fb, 0, b.i);
            let (va, vb) = (a.i == 0, b.i >= largo(&fb));
            self.unir_en(&mut ea, &mut eb, va, vb);
            self.tocados.insert(ea.id);
            self.sust(pa, ia, ib - ia + 1, vec![Hijo::E(ea)]);
            return Ok(a);
        }
        // Entre celdas o cuadros distintos solo se vacía el texto.
        for p in self.abarca((a, b)) {
            let f = self.fuentes(p);
            let (d, h) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { largo(&f) });
            if d < h {
                let (pp, i, mut e) = self.donde(p)?;
                borrar_en(&mut e, &f, d, h);
                self.poner_parrafo(pp, i, e);
            }
        }
        Ok(a)
    }
    pub fn borrar(&mut self, s: Seleccion) -> R<Seleccion> {
        self.paso(s, false, |e| e.borrar_sel(s).map(|x| (x, x)))
    }
    /// Borra un carácter o una palabra hacia atrás (-1) o hacia delante (1).
    pub fn borrar_junto(&mut self, s: Sitio, d: i32, palabra: bool) -> R<Seleccion> {
        let t = self.logico(s.p);
        let i = s.i as usize;
        if d < 0 && i == 0 || d > 0 && i >= t.len() {
            if d < 0 && self.parrafo(s.p).is_some_and(|p| p.prop.num.is_some()) {
                return self.parrafos_con((s, s), &FormatoP::Lista(None));
            }
            let Some(otro) = self.vecino(s.p, d) else { return Ok((s, s)) };
            let (a, b) = if d < 0 { (otro, s.p) } else { (s.p, otro) };
            let ((pa, ia, _), (pb, ib, _)) = (self.donde(a)?, self.donde(b)?);
            // Solo si están uno junto a otro: una tabla por medio los separa.
            let juntos = pa == pb && self.raiz(pa).buscar(pa).is_some_and(|x| x.hijos[ia + 1..ib].iter().all(|h| !matches!(h, Hijo::E(e) if matches!(e.local(), "tbl" | "sdt" | "p"))));
            if !juntos {
                return Ok((s, s));
            }
            let r = (Sitio { p: a, i: self.largo(a) }, Sitio { p: b, i: 0 });
            return self.paso((s, s), false, |e| e.borrar_sel(r).map(|x| (x, x)));
        }
        let n = saltar(&t, i, d, palabra) as u32;
        let otro = Sitio { p: s.p, i: n };
        let (a, b) = if d < 0 { (otro, s) } else { (s, otro) };
        if tramos(&self.fuentes(s.p)).any(|(x, f)| f.id == 0 && x < b.i && x + f.largo > a.i) {
            return Err("ese campo no se puede borrar aquí".into());
        }
        // Al registrar, lo borrado se queda y el cursor lo salta hacia delante.
        let antes = t.len() as u32;
        let r = self.paso((s, s), true, |e| e.borrar_sel((a, b)).map(|x| (x, x)))?;
        if self.doc.registrar && d > 0 && self.largo(s.p) == antes {
            return Ok((b, b));
        }
        Ok(r)
    }
    /// Escribe texto en lugar de lo seleccionado. `\n` es un salto de línea dentro del párrafo.
    pub fn escribir(&mut self, sel: Seleccion, s: &str, formato: &[FormatoC]) -> R<Seleccion> {
        if s.contains(['\u{c}', '\u{b}']) && !self.en_cuerpo(sel.1.p) {
            return Err("los saltos de página y de columna van en el texto del documento".into());
        }
        let teclea = sel.0 == sel.1 && formato.is_empty();
        self.paso(sel, teclea, |e| {
            let (a, b) = e.ordenada(sel);
            if a.p == b.p {
                let f = e.fuentes(a.p);
                let (pp, i, mut x) = e.donde(a.p)?;
                e.sustituir_en(&mut x, &f, a.i, b.i, s);
                e.poner_parrafo(pp, i, x);
            } else {
                e.borrar_sel(sel)?;
                e.releer()?;
                let f = e.fuentes(a.p);
                let (pp, i, mut x) = e.donde(a.p)?;
                e.insertar_en(&mut x, &f, a.i, s);
                e.poner_parrafo(pp, i, x);
            }
            let d = Sitio { p: a.p, i: a.i + s.len() as u32 };
            if !formato.is_empty() {
                e.releer()?;
                e.dar_formato((a, d), formato)?;
            }
            Ok((d, d))
        })
    }
    /// Pega texto: cada línea es un párrafo.
    pub fn pegar_texto(&mut self, sel: Seleccion, s: &str) -> R<Seleccion> {
        let s: String = s.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        if !s.contains('\n') {
            return self.escribir(sel, &s, &[]);
        }
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let f = e.fuentes(a.p);
            let (pp, i, mut x) = e.donde(a.p)?;
            let rpr = formato_en(&x, &f, a.i);
            let v: Vec<&str> = s.split('\n').collect();
            let mut fin = e.partir_en(&mut x, &f, a.i);
            let mut nuevos = vec![];
            if !v[0].is_empty() {
                let t = e.tirada(v[0], rpr.as_ref());
                x.hijos.push(Hijo::E(t));
            }
            for l in &v[1..v.len() - 1] {
                let mut n = e.e("p", &[]);
                if let Some(q) = x.hijo("pPr") {
                    let q = e.arbol.copia(q);
                    n.hijos.push(Hijo::E(q));
                }
                if !l.is_empty() {
                    let t = e.tirada(l, rpr.as_ref());
                    n.hijos.push(Hijo::E(t));
                }
                nuevos.push(Hijo::E(n));
            }
            let u = v[v.len() - 1];
            if !u.is_empty() {
                let t = e.tirada(u, rpr.as_ref());
                fin.hijos.insert(tras_ppr(&fin), Hijo::E(t));
            }
            let d = Sitio { p: fin.id, i: u.len() as u32 };
            e.tocados.insert(x.id);
            nuevos.insert(0, Hijo::E(x));
            nuevos.push(Hijo::E(fin));
            e.sust(pp, i, 1, nuevos);
            Ok((d, d))
        })
    }
    /// Intro: parte el párrafo, o sale de la lista si está vacío.
    pub fn partir(&mut self, sel: Seleccion) -> R<Seleccion> {
        if sel.0 == sel.1 && self.largo(sel.0.p) == 0 && self.parrafo(sel.0.p).is_some_and(|p| p.prop.num.is_some()) {
            return self.parrafos_con(sel, &FormatoP::Lista(None));
        }
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let f = e.fuentes(a.p);
            let estilo = e.parrafo(a.p).map(|p| p.prop.estilo.clone()).unwrap_or_default();
            let (pp, i, mut x) = e.donde(a.p)?;
            let mut d = e.partir_en(&mut x, &f, a.i);
            // Tras un título se sigue con texto normal.
            if a.i > 0 && a.i >= largo(&f) {
                if let Some(sig) = e.siguiente_estilo(&estilo) {
                    let secc = d.hijo("pPr").and_then(|p| p.hijo("sectPr")).cloned();
                    d.quitar("pPr");
                    let mut q = e.e("pPr", &[]);
                    let s = e.e("pStyle", &[("val", &sig)]);
                    q.hijos.push(Hijo::E(s));
                    q.hijos.extend(secc.map(Hijo::E));
                    d.hijos.insert(0, Hijo::E(q));
                }
            }
            let s = Sitio { p: d.id, i: 0 };
            if e.doc.registrar {
                e.marcar_parrafo(&mut x, "ins");
            }
            e.tocados.insert(x.id);
            e.sust(pp, i, 1, vec![Hijo::E(x), Hijo::E(d)]);
            Ok((s, s))
        })
    }
    /// Copia lo seleccionado con su formato, si está en un mismo sitio.
    pub fn copiar(&self, sel: Seleccion) -> Option<Recorte> {
        let mut r = self.copiar_tal_cual(sel)?;
        // Lo borrado no se copia, y lo insertado pasa a ser texto normal.
        for e in &mut r.0 {
            limpiar_cambios(e);
        }
        Some(r)
    }
    fn copiar_tal_cual(&self, sel: Seleccion) -> Option<Recorte> {
        let (a, b) = self.ordenada(sel);
        let ((pa, ia, mut ea), (pb, ib, mut eb)) = (self.donde(a.p).ok()?, self.donde(b.p).ok()?);
        let (fa, fb) = (self.fuentes(a.p), self.fuentes(b.p));
        if a.p == b.p {
            borrar_en(&mut ea, &fa, b.i, largo(&fa));
            borrar_en(&mut ea, &fa, 0, a.i);
            return Some(Recorte(vec![ea]));
        }
        if pa != pb {
            return None;
        }
        borrar_en(&mut ea, &fa, 0, a.i);
        borrar_en(&mut eb, &fb, b.i, largo(&fb));
        let medio = self.raiz(pa).buscar(pa)?.hijos[ia + 1..ib].iter().filter_map(|h| if let Hijo::E(e) = h { Some(e.clone()) } else { None });
        let mut v = vec![ea];
        v.extend(medio);
        v.push(eb);
        Some(Recorte(v))
    }
    pub fn pegar(&mut self, sel: Seleccion, r: &Recorte) -> R<Seleccion> {
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let f = e.fuentes(a.p);
            let (pp, i, mut x) = e.donde(a.p)?;
            let mut v: Vec<Elem> = r.0.iter().map(|y| e.arbol.copia(y)).collect();
            for y in &mut v {
                y.recorrer_mut(&mut |z| {
                    z.quitar("sectPr");
                    z.hijos.retain(|h| !matches!(h, Hijo::E(e) if matches!(e.local(), "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "commentReference")));
                    if z.es("p") {
                        z.quitar_atr("paraId");
                        z.quitar_atr("textId");
                    }
                });
            }
            let mut fin = e.partir_en(&mut x, &f, a.i);
            e.tocados.insert(x.id);
            let n = v.len();
            let mut ultimo = v.pop().ok_or("no hay nada que pegar")?;
            if n == 1 {
                // Dentro del mismo párrafo.
                ultimo.quitar("pPr");
                x.hijos.append(&mut ultimo.hijos);
                let marca = x.id;
                let vacio = a.i >= largo(&f);
                let mut uno = x;
                e.unir_en(&mut uno, &mut fin, false, vacio);
                e.sust(pp, i, 1, vec![Hijo::E(uno)]);
                e.releer()?;
                let t = e.largo(marca) - (largo(&f) - a.i);
                return Ok((Sitio { p: marca, i: t }, Sitio { p: marca, i: t }));
            }
            let mut primero = v.remove(0);
            let vacio = a.i == 0;
            e.unir_en(&mut x, &mut primero, vacio, false);
            let marca = ultimo.id;
            let queda = largo(&f) - a.i;
            e.unir_en(&mut ultimo, &mut fin, false, queda == 0);
            let mut nuevos = vec![Hijo::E(x)];
            nuevos.extend(v.into_iter().map(Hijo::E));
            nuevos.push(Hijo::E(ultimo));
            e.sust(pp, i, 1, nuevos);
            e.releer()?;
            let s = Sitio { p: marca, i: e.largo(marca) - queda };
            Ok((s, s))
        })
    }
    /// Cambia cada aparición de un texto. Con `solo`, la que empieza ahí.
    pub fn reemplazar(&mut self, de: &str, a: &str, solo: Option<Sitio>, sel: Seleccion) -> R<(usize, Seleccion)> {
        let mut n = 0;
        let s = self.paso(sel, false, |e| {
            let mut fin = sel;
            for p in solo.map_or_else(|| e.ids.clone(), |s| vec![s.p]) {
                let t = e.logico(p);
                let mut v = buscar_con(&t, de, e.busqueda);
                if let Some(s) = solo {
                    v.retain(|x| x.0 == s.i as usize);
                }
                if v.is_empty() {
                    continue;
                }
                let f = e.fuentes(p);
                let (pp, i, mut x) = e.donde(p)?;
                // De atrás adelante: las posiciones anteriores siguen valiendo.
                for (d, h) in v.iter().rev() {
                    if a.is_empty() && e.doc.registrar {
                        e.tachar_en(&mut x, &mut f.clone(), *d as u32, *h as u32);
                    } else if a.is_empty() {
                        borrar_en(&mut x, &f, *d as u32, *h as u32)
                    } else {
                        e.sustituir_en(&mut x, &f, *d as u32, *h as u32, a)
                    }
                    n += 1;
                }
                if let Some(s) = solo {
                    let q = Sitio { i: s.i + a.len() as u32, ..s };
                    fin = (q, q);
                }
                e.poner_parrafo(pp, i, x);
            }
            if solo.is_none() {
                fin = (e.inicio(), e.inicio());
            }
            Ok(fin)
        })?;
        Ok((n, s))
    }

    // ---------- Formato ----------

    fn rpr(&mut self, r: &mut Elem, orden: &[&str]) {
        if r.hijo("rPr").is_none() {
            let e = self.e("rPr", &[]);
            if orden.is_empty() { r.hijos.insert(0, Hijo::E(e)) } else { insertar(r, e, orden) }
        }
    }
    fn caracter(&mut self, r: &mut Elem, v: &[FormatoC]) {
        let si = |b: bool| if b { "1" } else { "0" };
        for x in v {
            let mut poner = |nombres: &[&str], a: &[(&str, &str)]| {
                for n in nombres {
                    r.quitar(n);
                    let e = self.e(n, a);
                    insertar(r, e, ORDEN_R);
                }
            };
            match x {
                FormatoC::Negrita(b) => poner(&["b", "bCs"], &[("val", si(*b))]),
                FormatoC::Cursiva(b) => poner(&["i", "iCs"], &[("val", si(*b))]),
                FormatoC::Subrayado(b) => poner(&["u"], &[("val", if *b { "single" } else { "none" })]),
                FormatoC::Tachado(b) => poner(&["strike"], &[("val", si(*b))]),
                FormatoC::Tam(t) => poner(&["sz", "szCs"], &[("val", &((t * 2.).round().clamp(2., 3276.) as i32).to_string())]),
                FormatoC::Fuente(f) => poner(&["rFonts"], &[("ascii", f), ("hAnsi", f), ("eastAsia", f), ("cs", f)]),
                FormatoC::Color(c) => poner(&["color"], &[("val", &c.map_or("auto".into(), |c| format!("{c:06X}")))]),
                FormatoC::Fondo(c) => {
                    r.quitar("highlight");
                    r.quitar("shd");
                    if let Some(c) = c {
                        let e = self.e("shd", &[("val", "clear"), ("color", "auto"), ("fill", &format!("{c:06X}"))]);
                        insertar(r, e, ORDEN_R);
                    }
                }
                FormatoC::Limpiar => r.hijos.retain(|h| matches!(h, Hijo::E(e) if matches!(e.local(), "lang" | "rtl" | "cs"))),
            }
        }
    }
    fn dar_formato(&mut self, s: Seleccion, v: &[FormatoC]) -> R<()> {
        let (a, b) = self.ordenada(s);
        for p in self.abarca((a, b)) {
            let mut f = self.fuentes(p);
            let n = largo(&f);
            let (d, h) = (if p == a.p { a.i } else { 0 }, if p == b.p { b.i } else { n });
            let (pp, i, mut e) = self.donde(p)?;
            aislar(&mut self.arbol, &mut e, &mut f, d);
            aislar(&mut self.arbol, &mut e, &mut f, h);
            let mut hechas = HashSet::new();
            for (ini, x) in tramos(&f) {
                if x.id == 0 || ini < d || ini + x.largo > h {
                    continue;
                }
                let Some(c) = camino(&e, x.id) else { continue };
                let Some(r) = e.en_mut(&c[..c.len() - 1]).filter(|r| hechas.insert(r.id)) else { continue };
                self.rpr(r, &[]);
                if let Some(k) = r.hijo_mut("rPr") {
                    self.caracter(k, v);
                }
            }
            // La marca de párrafo, si se coge entero.
            if d == 0 && h == n && (p != b.p || n == 0 || a.p != b.p) {
                if e.hijo("pPr").is_none() {
                    let q = self.e("pPr", &[]);
                    e.hijos.insert(0, Hijo::E(q));
                }
                if let Some(q) = e.hijo_mut("pPr") {
                    self.rpr(q, ORDEN_P);
                    if let Some(k) = q.hijo_mut("rPr") {
                        self.caracter(k, v);
                    }
                }
            }
            self.poner_parrafo(pp, i, e);
        }
        Ok(())
    }
    /// Sección en la que está un párrafo.
    /// Párrafo del cuerpo que decide la sección de otro: él mismo, la llamada de su nota
    /// o el primero de la sección de su encabezado o pie.
    pub(crate) fn del_cuerpo(&self, p: u32) -> u32 {
        if self.en_cuerpo(p) {
            return p;
        }
        if let Some(s) = self.referencia_de_nota(p) {
            return s.p;
        }
        for s in &self.doc.secciones {
            let mut esta = false;
            for z in s.cabeceras.iter().chain(&s.pies).flatten() {
                parrafos(z, &mut |x| esta |= x.id == p);
            }
            if esta {
                let mut id = None;
                parrafos(&s.bloques, &mut |x| {
                    if id.is_none() && x.id != 0 && self.en_cuerpo(x.id) {
                        id = Some(x.id)
                    }
                });
                if let Some(i) = id {
                    return i;
                }
            }
        }
        p
    }
    pub fn seccion_de(&self, p: u32) -> usize {
        let p = self.del_cuerpo(p);
        let Some(k) = self.arbol.raiz.camino(p).and_then(|c| Some((*c.first()?, *c.get(1)?))) else { return 0 };
        let Some(Hijo::E(b)) = self.arbol.raiz.hijos.get(k.0) else { return 0 };
        b.hijos[..k.1.min(b.hijos.len())].iter().filter(|h| matches!(h, Hijo::E(e) if e.hijo("pPr").is_some_and(|q| q.hijo("sectPr").is_some()))).count()
    }
    /// Cambia el papel o los márgenes de la sección del cursor.
    pub fn pagina(&mut self, sel: Seleccion, que: ooxml::papel::Pagina) -> R<Seleccion> {
        use ooxml::papel::{Pagina, MARGENES, PAPELES};
        self.en_seccion(sel, |e, s| {
            let (tam, mar) = (e.e("pgSz", &[("w", "11906"), ("h", "16838")]), e.e("pgMar", &[("top", "1440"), ("right", "1440"), ("bottom", "1440"), ("left", "1440"), ("header", "720"), ("footer", "720"), ("gutter", "0")]));
            for (k, tras) in [(tam, &["headerReference", "footerReference", "footnotePr", "endnotePr", "type"][..]), (mar, &["pgSz"])] {
                if s.hijo(k.local()).is_none() {
                    let i = s.hijos.iter().rposition(|h| matches!(h, Hijo::E(y) if tras.contains(&y.local()))).map_or(0, |i| i + 1);
                    s.hijos.insert(i, Hijo::E(k));
                }
            }
            match que {
                Pagina::Girada(g) => {
                    let t = s.hijo_mut("pgSz").ok_or("sección no válida")?;
                    girar(t, g);
                }
                Pagina::Papel(n) => {
                    let t = s.hijo_mut("pgSz").ok_or("sección no válida")?;
                    let g = apaisado(t);
                    let p = PAPELES[n as usize % PAPELES.len()];
                    t.quitar_atr("code");
                    t.poner_atr(&format!("{}:w", t.prefijo()), &p.1.to_string());
                    t.poner_atr(&format!("{}:h", t.prefijo()), &p.2.to_string());
                    girar(t, g);
                }
                Pagina::Margenes(n) => {
                    let t = s.hijo_mut("pgMar").ok_or("sección no válida")?;
                    let p = MARGENES[n as usize % MARGENES.len()];
                    for (k, v) in [("top", p.1), ("bottom", p.1), ("left", p.2), ("right", p.2)] {
                        t.poner_atr(&format!("{}:{k}", t.prefijo()), &v.to_string());
                    }
                }
                _ => return Err("eso es solo para hojas de cálculo".into()),
            }
            Ok(())
        })
    }
    /// Texto del encabezado o del pie en un párrafo, si lleva número de página y si tiene algo más que eso.
    pub fn zona(&self, p: u32, pie: bool) -> (String, bool, bool) {
        let Some(s) = self.doc.secciones.get(self.seccion_de(p)) else { return Default::default() };
        let Some(z) = &(if pie { &s.pies } else { &s.cabeceras })[0] else { return Default::default() };
        let (mut t, mut num, mut mas) = (String::new(), false, z.len() > 1);
        for b in z.iter() {
            let Bloque::Parrafo(p) = b else {
                mas = true;
                continue;
            };
            for x in &p.trozos {
                match &x.cont {
                    Cont::NumPagina => num = true,
                    Cont::Texto(s) => t.push_str(s),
                    Cont::Tab => t.push(' '),
                    _ => mas = true,
                }
            }
            t.push(' ');
        }
        (t.trim().to_string(), num, mas)
    }
    /// Pone un encabezado o un pie nuevos en la sección del cursor.
    pub fn poner_zona(&mut self, sel: Seleccion, pie: bool, texto: &str, numero: bool) -> R<Seleccion> {
        let (raiz, nombre, tipo) = if pie { ("ftr", "pie", "footer") } else { ("hdr", "encabezado", "header") };
        let dir = self.parte.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| !self.q.existe(&format!("{dir}/{nombre}{n}.xml"))).unwrap_or(1);
        let ancho = self.doc.secciones.get(self.seccion_de(sel.1.p)).map_or(451., |s| s.ancho - s.margen[1] - s.margen[3]);
        let texto = ooxml::arbol::escapar(&texto.chars().filter(|c| !c.is_control()).take(1000).collect::<String>());
        let campo = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
        let t = format!("<w:r><w:t xml:space=\"preserve\">{texto}</w:t></w:r>");
        let (prop, dentro) = match (texto.is_empty(), numero) {
            (false, true) => (format!("<w:tabs><w:tab w:val=\"right\" w:pos=\"{}\"/></w:tabs>", (ancho * 20.) as i32), format!("{t}<w:r><w:tab/></w:r>{campo}")),
            (false, false) => ("<w:jc w:val=\"center\"/>".into(), t),
            (true, true) => ("<w:jc w:val=\"center\"/>".into(), campo.into()),
            (true, false) => Default::default(),
        };
        let x = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:{raiz} xmlns:w=\"{W}\"><w:p><w:pPr>{prop}</w:pPr>{dentro}</w:p></w:{raiz}>");
        self.q.renovar();
        let parte = self.parte.clone();
        let mime = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{tipo}+xml");
        let rel = ooxml::partes::anadir_parte(&mut self.q, &parte, &format!("{dir}/{nombre}{n}.xml"), x.into_bytes(), tipo, &mime).map_err(err)?;
        self.cargar_parte(&format!("{dir}/{nombre}{n}.xml"));
        self.en_seccion(sel, |e, s| {
            let cual = format!("{tipo}Reference");
            s.hijos.retain(|h| !matches!(h, Hijo::E(x) if x.es(&cual) && matches!(x.atr("type").as_deref(), None | Some("default"))));
            let x = e.xml(&format!("<w:{cual} xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"default\" r:id=\"{rel}\"/>"));
            s.hijos.insert(0, Hijo::E(x));
            Ok(())
        })
    }
    /// Cambia las propiedades de la sección del cursor.
    fn en_seccion(&mut self, sel: Seleccion, f: impl FnOnce(&mut Self, &mut Elem) -> R<()>) -> R<Seleccion> {
        self.paso(sel, false, |e| {
            let c = e.arbol.raiz.camino(e.del_cuerpo(sel.1.p)).ok_or("no se encuentra el párrafo")?;
            let cuerpo = e.arbol.raiz.hijo("body").ok_or("el documento no tiene cuerpo")?;
            let (id, desde) = (cuerpo.id, c.get(1).copied().unwrap_or(0));
            // Manda la primera definición que haya desde ahí; la última es la del documento.
            let fin = |h: &Hijo| matches!(h, Hijo::E(x) if x.es("sectPr") || x.es("p") && x.hijo("pPr").is_some_and(|q| q.hijo("sectPr").is_some()));
            let (i, n, mut x) = match cuerpo.hijos.iter().enumerate().skip(desde).find(|h| fin(h.1)) {
                Some((i, Hijo::E(x))) => (i, 1, x.clone()),
                _ => (cuerpo.hijos.len(), 0, e.e("sectPr", &[])),
            };
            let s = if x.es("sectPr") { Some(&mut x) } else { x.hijo_mut("pPr").and_then(|q| q.hijo_mut("sectPr")) }.ok_or("sección no válida")?;
            f(e, s)?;
            e.sust(id, i, n, vec![Hijo::E(x)]);
            Ok(sel)
        })
    }
    pub fn formatear(&mut self, sel: Seleccion, v: &[FormatoC]) -> R<Seleccion> {
        self.paso(sel, false, |e| e.dar_formato(sel, v).map(|_| sel))
    }
    pub fn parrafos_con(&mut self, sel: Seleccion, f: &FormatoP) -> R<Seleccion> {
        let estilo = if let FormatoP::Estilo(k) = f { Some(self.estilo_id(k)?) } else { None };
        let v = self.abarca(self.ordenada(sel));
        let num = match f {
            FormatoP::Lista(Some(n)) => Some(self.lista(*n, v.first().copied())?),
            _ => None,
        };
        self.paso(sel, false, |e| {
            for p in v {
                let nivel = e.parrafo(p).and_then(|x| x.prop.num).map(|n| n.1 as i32);
                let del_estilo = e.parrafo(p).is_some_and(|x| x.prop.num.is_some());
                let (pp, i, mut x) = e.donde(p)?;
                if x.hijo("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.hijos.insert(0, Hijo::E(q));
                }
                let Some(q) = x.hijo_mut("pPr") else { continue };
                match f {
                    FormatoP::Alin(a) => {
                        q.quitar("jc");
                        let k = match a {
                            Alin::Izquierda => "left",
                            Alin::Centro => "center",
                            Alin::Derecha => "right",
                            Alin::Justificado => "both",
                        };
                        let k = e.e("jc", &[("val", k)]);
                        insertar(q, k, ORDEN_P);
                    }
                    FormatoP::Estilo(_) => {
                        // El estilo manda: fuera lo que lo tapaba.
                        for n in ["pStyle", "numPr", "spacing", "ind", "jc", "outlineLvl", "rPr"] {
                            q.quitar(n);
                        }
                        let k = e.e("pStyle", &[("val", estilo.as_deref().unwrap_or(""))]);
                        insertar(q, k, ORDEN_P);
                        for r in x.elems_mut().filter(|r| r.es("r")) {
                            if let Some(k) = r.hijo_mut("rPr") {
                                for n in ["rFonts", "sz", "szCs", "color", "b", "bCs"] {
                                    k.quitar(n);
                                }
                            }
                        }
                    }
                    FormatoP::Lista(_) => {
                        let tenia = q.quitar("numPr");
                        q.quitar("ind");
                        // Cero anula la lista que ponga el estilo.
                        if let Some(n) = num.or((!tenia && del_estilo).then_some(0)) {
                            let mut k = e.e("numPr", &[]);
                            let l = e.e("ilvl", &[("val", &nivel.unwrap_or(0).to_string())]);
                            let m = e.e("numId", &[("val", &n.to_string())]);
                            k.hijos = vec![Hijo::E(l), Hijo::E(m)];
                            insertar(q, k, ORDEN_P);
                        }
                    }
                    FormatoP::Nivel(d) => {
                        if let Some(n) = nivel {
                            let t = (n + d).clamp(0, 8).to_string();
                            if let Some(k) = q.hijo_mut("numPr") {
                                k.quitar("ilvl");
                                let l = e.e("ilvl", &[("val", &t)]);
                                k.hijos.insert(0, Hijo::E(l));
                            }
                            q.quitar("ind");
                        } else {
                            let s = e.doc_sangria(p) + *d as f32 * 35.4;
                            let mut k = q.hijo("ind").cloned().unwrap_or_else(|| e.e("ind", &[]));
                            q.quitar("ind");
                            k.quitar_atr("start");
                            k.poner_atr(&format!("{}:left", e.pre), &((s.max(0.) * 20.).round() as i32).to_string());
                            insertar(q, k, ORDEN_P);
                        }
                    }
                    FormatoP::Datos(d) => e.poner_datos(q, d),
                    FormatoP::Interlineado(m) => {
                        let mut k = q.hijo("spacing").cloned().unwrap_or_else(|| e.e("spacing", &[]));
                        q.quitar("spacing");
                        k.poner_atr(&format!("{}:line", e.pre), &((m * 240.).round() as i32).to_string());
                        k.poner_atr(&format!("{}:lineRule", e.pre), "auto");
                        insertar(q, k, ORDEN_P);
                    }
                }
                e.poner_parrafo(pp, i, x);
            }
            Ok(sel)
        })
    }
    fn doc_sangria(&self, p: u32) -> f32 {
        self.parrafo(p).map_or(0., |x| x.prop.izq)
    }

    // ---------- Estilos y listas ----------

    fn parte_de(&mut self, tipo: &str) -> Option<String> {
        self.q.relaciones(&self.parte).into_values().find(|r| r.tipo == tipo).map(|r| r.destino)
    }
    fn leer_parte(&mut self, tipo: &str, nueva: &str, vacia: &str) -> R<(String, Arbol)> {
        self.q.renovar();
        let parte = match self.parte_de(tipo) {
            Some(p) => p,
            None => {
                let dir = self.parte.rsplit_once('/').map_or("word", |d| d.0).to_string();
                let p = format!("{dir}/{nueva}.xml");
                let t = format!("application/vnd.openxmlformats-officedocument.wordprocessingml.{nueva}+xml");
                ooxml::partes::anadir_parte(&mut self.q, &self.parte.clone(), &p, vacia.as_bytes().to_vec(), tipo, &t).map_err(err)?;
                p
            }
        };
        let a = Arbol::leer(&self.q.parte(&parte).map_err(err)?).map_err(err)?;
        if a.raiz.prefijo().is_empty() {
            return Err("el documento usa una variante de formato que no se puede ampliar".into());
        }
        Ok((parte, a))
    }
    /// Estilos de párrafo que se ofrecen: clave y nombre.
    pub fn estilos(&mut self) -> Vec<(String, String)> {
        let n = self.parte_de("styles").and_then(|p| self.q.xml(&p).ok()).unwrap_or_default();
        self.q.renovar();
        let hay: Vec<_> = n
            .todos("style")
            .filter(|s| s.atr("type") == Some("paragraph"))
            .filter_map(|s| Some((s.atr("styleId")?.to_string(), s.hijo("name")?.atr("val")?.to_string(), s.atr("customStyle") == Some("1") && s.hijo("semiHidden").is_none())))
            .collect();
        let mut v: Vec<(String, String)> = ESTILOS
            .iter()
            .filter_map(|e| match hay.iter().find(|h| h.1.eq_ignore_ascii_case(e.0)) {
                Some(h) => Some((h.0.clone(), e.1.to_string())),
                None if e.2.is_empty() => None,
                None => Some((format!("+{}", e.0), e.1.to_string())),
            })
            .collect();
        v.extend(hay.into_iter().filter(|h| h.2).take(25).map(|h| (h.0, h.1)));
        v
    }
    /// Identificador del estilo, creándolo si el documento no lo tiene.
    fn estilo_id(&mut self, k: &str) -> R<String> {
        let Some(n) = k.strip_prefix('+') else { return Ok(k.to_string()) };
        let e = ESTILOS.iter().find(|e| e.0 == n).ok_or("no existe ese estilo")?;
        // En el árbol de estilos, para que se deshaga con el resto.
        let i = self.parte_estilos()?;
        let a = &self.otras[i].arbol;
        let base = a.raiz.elems().find(|s| s.es("style") && s.atr("type").as_deref() == Some("paragraph") && s.atr("default").is_some_and(|d| d == "1" || d == "true")).and_then(|s| s.atr("styleId"));
        let base = base.map_or(String::new(), |b| format!("<w:basedOn w:val=\"{0}\"/><w:next w:val=\"{0}\"/>", ooxml::arbol::escapar(&b)));
        let usado = |a: &Arbol, id: &str| a.raiz.elems().any(|s| s.atr("styleId").is_some_and(|x| x.eq_ignore_ascii_case(id)));
        let mut id = format!("Of{}", n.replace(' ', ""));
        while usado(a, &id) {
            id.push('x');
        }
        let nombre = if n.starts_with("heading") { n.to_string() } else { format!("{}{}", n[..1].to_uppercase(), &n[1..]) };
        let s = format!("<w:style xmlns:w=\"{W}\" w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{nombre}\"/>{base}<w:qFormat/><w:pPr>{}</w:pPr><w:rPr>{}</w:rPr></w:style>", e.2, e.3);
        self.meter_estilo(&s)?;
        Ok(id)
    }
    fn siguiente_estilo(&mut self, id: &str) -> Option<String> {
        let p = self.parte_de("styles")?;
        let n = self.q.xml(&p).ok()?;
        let s = n.todos("style").find(|s| s.atr("styleId") == Some(id))?;
        s.hijo("next")?.atr("val").filter(|x| *x != id).map(String::from)
    }
    /// Número de lista para unos párrafos: sigue la de encima o empieza una.
    fn lista(&mut self, numerada: bool, p: Option<u32>) -> R<i64> {
        let vacia = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"/>");
        let (parte, mut a) = self.leer_parte("numbering", "numbering", &vacia)?;
        let val = |e: &Elem, n: &str| e.hijo(n).and_then(|x| x.atr("val"));
        let buena = |x: &Elem| {
            x.es("abstractNum")
                && x.hijo("numStyleLink").is_none()
                && x.elems().find(|l| l.es("lvl") && l.atr("ilvl").as_deref() == Some("0")).is_some_and(|l| {
                    let f = val(l, "numFmt");
                    l.hijo("pStyle").is_none() && if numerada { f.as_deref() == Some("decimal") && val(l, "lvlText").as_deref() == Some("%1.") } else { f.as_deref() == Some("bullet") }
                })
        };
        let abs: HashSet<String> = a.raiz.elems().filter(|x| buena(x)).filter_map(|x| x.atr("abstractNumId")).collect();
        let nums: HashMap<String, String> = a.raiz.elems().filter(|x| x.es("num")).filter_map(|x| Some((x.atr("numId")?, val(x, "abstractNumId")?))).collect();
        // La del párrafo de encima, si es del mismo tipo.
        let encima = p.and_then(|p| self.vecino(p, -1)).and_then(|p| self.parrafo(p)).and_then(|p| p.prop.num).map(|n| n.0.to_string());
        if let Some(n) = encima.filter(|n| nums.get(n).is_some_and(|x| abs.contains(x))) {
            return n.parse().map_err(|_| "lista no válida".into());
        }
        if !numerada {
            if let Some((n, _)) = nums.iter().filter(|(_, x)| abs.contains(*x)).min() {
                return n.parse().map_err(|_| "lista no válida".into());
            }
        }
        let elegida = match abs.iter().min() {
            Some(x) => x.clone(),
            None => {
                let id = a.raiz.elems().filter_map(|x| x.atr("abstractNumId")?.parse::<i64>().ok()).max().unwrap_or(-1) + 1;
                let mut s = format!("<w:abstractNum xmlns:w=\"{W}\" w:abstractNumId=\"{id}\"><w:multiLevelType w:val=\"hybridMultilevel\"/>");
                for l in 0..9 {
                    let (f, t) = match (numerada, l % 3) {
                        (true, 0) => ("decimal", format!("%{}.", l + 1)),
                        (true, 1) => ("lowerLetter", format!("%{}.", l + 1)),
                        (true, _) => ("lowerRoman", format!("%{}.", l + 1)),
                        (false, 0) => ("bullet", "•".into()),
                        (false, 1) => ("bullet", "◦".into()),
                        (false, _) => ("bullet", "▪".into()),
                    };
                    s += &format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{f}\"/><w:lvlText w:val=\"{t}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", 720 * (l + 1));
                }
                let x = a.de_texto(&(s + "</w:abstractNum>"));
                insertar(&mut a.raiz, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
                id.to_string()
            }
        };
        let n = nums.keys().filter_map(|x| x.parse::<i64>().ok()).max().unwrap_or(0) + 1;
        let empieza = if numerada { "<w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride>" } else { "" };
        let x = a.de_texto(&format!("<w:num xmlns:w=\"{W}\" w:numId=\"{n}\"><w:abstractNumId w:val=\"{elegida}\"/>{empieza}</w:num>"));
        insertar(&mut a.raiz, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
        self.pend.todo = true;
        self.q.poner(&parte, a.escribir());
        Ok(n)
    }

    // ---------- Tablas e imágenes ----------

    pub fn insertar_tabla(&mut self, sel: Seleccion, filas: usize, cols: usize) -> R<Seleccion> {
        let cur = sel.1;
        self.paso(sel, false, |e| {
            let ancho = e.doc.secciones.first().map_or(451., |s| s.ancho - s.margen[1] - s.margen[3]).max(72.);
            let w = (ancho * 20. / cols as f32) as i32;
            let celda = format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr></w:p></w:tc>");
            let lados: String = ["top", "left", "bottom", "right", "insideH", "insideV"].iter().map(|l| format!("<w:{l} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"808080\"/>")).collect();
            let t = format!(
                "<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>{lados}</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>{}</w:tblGrid>{}</w:tbl>",
                format!("<w:gridCol w:w=\"{w}\"/>").repeat(cols),
                format!("<w:tr>{}</w:tr>", celda.repeat(cols)).repeat(filas)
            );
            let t = e.xml(&t);
            let mut primero = 0;
            t.recorrer(&mut |x| {
                if primero == 0 && x.es("p") {
                    primero = x.id
                }
            });
            let (pp, i, _) = e.donde(cur.p)?;
            let vacio = e.largo(cur.p) == 0;
            let sigue = e.raiz(pp).buscar(pp).is_some_and(|x| x.hijos[i + 1..].iter().find_map(|h| if let Hijo::E(y) = h { Some(y.es("p")) } else { None }).unwrap_or(false));
            let mut v = vec![Hijo::E(t)];
            if !vacio && !sigue {
                let p = e.e("p", &[]);
                v.push(Hijo::E(p));
            }
            e.sust(pp, if vacio { i } else { i + 1 }, 0, v);
            let s = Sitio { p: primero, i: 0 };
            Ok((s, s))
        })
    }
    /// Fila o columna de la tabla donde está el cursor: insertar detrás o quitar.
    pub fn tabla(&mut self, cur: Sitio, columna: bool, quita: bool) -> R<Seleccion> {
        self.paso((cur, cur), false, |e| {
            let fuera = "el cursor no está en una tabla";
            let r = e.raiz(cur.p);
            let c = r.camino(cur.p).ok_or(fuera)?;
            let sube = |n: &str, c: &[usize]| (0..c.len()).rev().find(|k| r.en(&c[..*k]).is_some_and(|x| x.es(n)));
            let kf = sube("tr", &c).ok_or(fuera)?;
            let kc = sube("tc", &c).ok_or(fuera)?;
            let kt = sube("tbl", &c[..kf]).ok_or(fuera)?;
            let (padre, it) = (r.en(&c[..kt - 1]).ok_or(fuera)?.id, c[kt - 1]);
            let mut t = r.en(&c[..kt]).ok_or(fuera)?.clone();
            let fila = r.en(&c[..kf]).ok_or(fuera)?.id;
            let celda = r.en(&c[..kc]).ok_or(fuera)?.id;
            let vacia = |e: &mut Editor, tc: &Elem| {
                let mut n = e.arbol.copia(tc);
                let pp = n.hijo("p").and_then(|p| p.hijo("pPr")).cloned();
                n.hijos.retain(|h| matches!(h, Hijo::E(x) if x.es("tcPr")));
                let mut p = e.e("p", &[]);
                p.hijos.extend(pp.map(Hijo::E));
                n.hijos.push(Hijo::E(p));
                n
            };
            // Las filas pueden ir dentro de un control de contenido: solo se tocan las directas.
            let i = t.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.id == fila)).ok_or("esta tabla tiene una estructura que no se puede cambiar aquí")?;
            let mut destino = None;
            let mut borrar = false;
            if columna {
                let simple = t.elems().filter(|x| x.es("tr")).all(|f| f.elems().filter(|x| x.es("tc")).all(|c| c.hijo("tcPr").is_none_or(|p| p.hijo("gridSpan").is_none())) && f.hijo("trPr").is_none_or(|p| p.hijo("gridBefore").is_none() && p.hijo("gridAfter").is_none()));
                let iguales: HashSet<usize> = t.elems().filter(|x| x.es("tr")).map(|f| f.elems().filter(|x| x.es("tc")).count()).collect();
                if !simple || iguales.len() != 1 || t.elems().any(|x| x.es("sdt")) {
                    return Err("la tabla tiene celdas combinadas: sus columnas no se cambian aquí".into());
                }
                let n = iguales.into_iter().next().unwrap_or(1);
                let k = t.hijos.iter().nth(i).and_then(|h| if let Hijo::E(f) = h { f.elems().filter(|x| x.es("tc")).position(|x| x.id == celda) } else { None }).unwrap_or(0);
                if quita && n == 1 {
                    borrar = true;
                } else {
                    for f in t.elems_mut().filter(|x| x.es("tr") || x.es("tblGrid")) {
                        let que = if f.es("tr") { "tc" } else { "gridCol" };
                        let mut v = f.hijos.iter().enumerate().filter(|(_, h)| matches!(h, Hijo::E(x) if x.es(que))).map(|x| x.0);
                        let Some(j) = v.nth(k) else { continue };
                        let es_fila = f.id == fila;
                        if quita {
                            f.hijos.remove(j);
                        } else if let Hijo::E(x) = f.hijos[j].clone() {
                            let x = if que == "tc" { vacia(e, &x) } else { e.arbol.copia(&x) };
                            if es_fila {
                                destino = x.hijo("p").map(|p| p.id);
                            }
                            f.hijos.insert(j + 1, Hijo::E(x));
                        }
                    }
                }
            } else if quita {
                if t.elems().filter(|x| x.es("tr")).count() == 1 {
                    borrar = true;
                } else {
                    let Hijo::E(vieja) = t.hijos.remove(i) else { return Err(fuera.into()) };
                    // Las uniones que empezaban aquí pasan a empezar en la siguiente.
                    let une = |c: &Elem| c.hijo("tcPr").and_then(|p| p.hijo("vMerge")).map(|m| m.atr("val").as_deref() == Some("restart"));
                    let empiezan: Vec<bool> = vieja.elems().filter(|x| x.es("tc")).map(|c| une(c) == Some(true)).collect();
                    let pre = e.pre.clone();
                    if let Some(f) = t.hijos[i..].iter_mut().find_map(|h| if let Hijo::E(x) = h { x.es("tr").then_some(x) } else { None }) {
                        for (c, si) in f.elems_mut().filter(|x| x.es("tc")).zip(empiezan) {
                            if si && une(c) == Some(false) {
                                if let Some(m) = c.hijo_mut("tcPr").and_then(|p| p.hijo_mut("vMerge")) {
                                    m.poner_atr(&format!("{pre}:val"), "restart");
                                }
                            }
                        }
                    }
                }
            } else if let Hijo::E(f) = t.hijos[i].clone() {
                let mut n = e.arbol.copia(&f);
                n.quitar_atr("paraId");
                n.quitar_atr("textId");
                let v: Vec<Elem> = n.elems().filter(|x| x.es("tc")).cloned().collect();
                n.hijos.retain(|h| matches!(h, Hijo::E(x) if x.es("trPr") || x.es("tblPrEx")));
                if let Some(p) = n.hijo_mut("trPr") {
                    p.quitar("tblHeader");
                }
                for c in &v {
                    let mut c = vacia(e, c);
                    if let Some(m) = c.hijo_mut("tcPr").and_then(|p| p.hijo_mut("vMerge")) {
                        m.quitar_atr("val");
                    }
                    destino = destino.or(c.hijo("p").map(|p| p.id));
                    n.hijos.push(Hijo::E(c));
                }
                t.hijos.insert(i + 1, Hijo::E(n));
            }
            if borrar {
                e.sust(padre, it, 1, vec![]);
            } else {
                e.sust(padre, it, 1, vec![Hijo::E(t)]);
            }
            e.cerca(cur, destino)
        })
    }
    /// Va a la celda siguiente o a la anterior. Tras la última se añade una fila.
    pub fn otra_celda(&mut self, cur: Sitio, d: i32) -> R<Seleccion> {
        let celda = |p: u32| {
            let r = self.raiz(p);
            let c = r.camino(p)?;
            let k = (0..c.len()).rev().find(|k| r.en(&c[..*k]).is_some_and(|x| x.es("tc")))?;
            Some(c[..k].to_vec())
        };
        let mia = celda(cur.p).ok_or("el cursor no está en una tabla")?;
        let tabla = &mia[..mia.len() - 2];
        let mut p = cur.p;
        while let Some(q) = self.vecino(p, d) {
            p = q;
            match celda(p) {
                Some(c) if c == mia => {}
                // De una tabla de dentro no se cuenta.
                Some(c) if c.starts_with(&mia) => {}
                Some(c) if c.starts_with(tabla) => {
                    let fin = Sitio { p, i: self.largo(p) };
                    return Ok((Sitio { p, i: 0 }, fin));
                }
                _ => break,
            }
        }
        if d > 0 { self.tabla(cur, false, false) } else { Ok((cur, cur)) }
    }
    pub fn quitar_tabla(&mut self, cur: Sitio) -> R<Seleccion> {
        self.paso((cur, cur), false, |e| {
            let fuera = "el cursor no está en una tabla";
            let r = e.raiz(cur.p);
            let c = r.camino(cur.p).ok_or(fuera)?;
            let k = (1..c.len()).rev().find(|k| r.en(&c[..*k]).is_some_and(|x| x.es("tbl"))).ok_or(fuera)?;
            let padre = r.en(&c[..k - 1]).ok_or(fuera)?.id;
            e.sust(padre, c[k - 1], 1, vec![]);
            e.cerca(cur, None)
        })
    }
    /// Sitio para el cursor cuando el suyo puede haber desaparecido.
    fn cerca(&mut self, cur: Sitio, mejor: Option<u32>) -> R<Seleccion> {
        let antes = self.orden.get(&cur.p).copied().unwrap_or(0);
        self.releer()?;
        if self.ids.is_empty() {
            return Err("el documento se quedaría sin texto".into());
        }
        let s = match mejor {
            Some(p) => Sitio { p, i: 0 },
            None if self.existe(cur) => cur,
            None => Sitio { p: self.ids[antes.min(self.ids.len() - 1)], i: 0 },
        };
        Ok((s, s))
    }
    pub fn en_tabla(&self, p: u32) -> bool {
        let r = self.raiz(p);
        r.camino(p).is_some_and(|c| (0..c.len()).any(|k| r.en(&c[..k]).is_some_and(|x| x.es("tbl"))))
    }
    /// Mete una imagen en la línea. Tamaño en píxeles.
    pub fn insertar_imagen(&mut self, sel: Seleccion, b: Vec<u8>, ext: &str, w: u32, h: u32) -> R<Seleccion> {
        let dir = self.parte.rsplit_once('/').map_or("word", |d| d.0).to_string();
        let n = (1..).find(|n| ["png", "jpg", "jpeg", "gif", "bmp"].iter().all(|e| !self.q.existe(&format!("{dir}/media/imagen{n}.{e}")))).unwrap_or(1);
        let tipo = if ext == "jpg" { "image/jpeg".into() } else { format!("image/{ext}") };
        self.q.renovar();
        let parte = self.parte.clone();
        let rel = ooxml::partes::anadir_parte(&mut self.q, &parte, &format!("{dir}/media/imagen{n}.{ext}"), b, "image", &tipo).map_err(err)?;
        // Nunca más ancha que el texto.
        let max = self.doc.secciones.first().map_or(451., |s| s.ancho - s.margen[1] - s.margen[3]).max(36.);
        let (aw, ah) = (w.max(1) as f32 * 0.75, h.max(1) as f32 * 0.75);
        let k = (max / aw).min(1.).min(600. / ah);
        let (cx, cy) = ((aw * k * 12700.) as i64, (ah * k * 12700.) as i64);
        const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
        self.paso(sel, false, |e| {
            let a = e.borrar_sel(sel)?;
            e.releer()?;
            let f = e.fuentes(a.p);
            let (pp, i, mut x) = e.donde(a.p)?;
            // Se escribe una marca y se cambia por la imagen.
            e.insertar_en(&mut x, &f, a.i, "\t");
            let mut tab = None;
            let viejos: HashSet<u32> = f.iter().map(|y| y.id).collect();
            x.recorrer(&mut |y| {
                if y.es("tab") && !viejos.contains(&y.id) && y.id != 0 && tab.is_none_or(|t| y.id > t) {
                    tab = Some(y.id)
                }
            });
            let d = e.xml(&format!(
                "<w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{}\" name=\"Imagen {n}\"/><a:graphic xmlns:a=\"{D}/main\"><a:graphicData uri=\"{D}/picture\"><pic:pic xmlns:pic=\"{D}/picture\"><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"Imagen {n}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:embed=\"{rel}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>",
                1000 + n
            ));
            let t = tab.and_then(|t| x.buscar_mut(t)).ok_or("no se puede poner la imagen aquí")?;
            *t = d;
            e.poner_parrafo(pp, i, x);
            let s = Sitio { p: a.p, i: a.i + 1 };
            Ok((s, s))
        })
    }

    // ---------- Guardar ----------

    /// El documento completo. Se vuelve a leer para comprobar que dice lo mismo.
    pub fn bytes(&mut self) -> R<Vec<u8>> {
        // La versión alternativa para programas antiguos de un cuadro cambiado ya no vale.
        let tocados = &self.tocados;
        self.arbol.raiz.recorrer_mut(&mut |x| {
            if x.es("AlternateContent") && tocados.iter().any(|t| x.buscar(*t).is_some()) {
                x.quitar("Fallback");
            }
        });
        self.q.renovar();
        self.q.poner(&self.parte, self.arbol.escribir());
        self.partes_leidas();
        self.guardar_registro();
        let b = self.q.escribir().map_err(err)?;
        let leido = (|| {
            let mut q = Paquete::de_bytes(b.clone())?;
            let parte = q.principal()?;
            let a = Arbol::leer(&q.parte(&parte)?)?;
            Documento::leer(&mut q, &parte, &a.raiz.a_nodo(), &mut Default::default())
        })()
        .map_err(err)?;
        let textos = |d: &Documento| {
            let mut v = vec![];
            todos_los_parrafos(d, &mut |p| v.push(p.logico()));
            v.extend(d.comentarios.iter().map(|c| format!("{}|{}|{:?}|{}", c.autor, c.texto, c.padre, c.resuelto)));
            v
        };
        if textos(&leido) != textos(&self.doc) {
            return Err("al comprobar el archivo no salía lo mismo; no se ha tocado el original".into());
        }
        Ok(b)
    }
}

/// Nombre real del usuario del sistema, para firmar los cambios y los comentarios.
pub fn autor_del_sistema() -> String {
    let usuario = std::env::var("USER").or_else(|_| std::env::var("LOGNAME")).unwrap_or_default();
    let real = std::fs::read_to_string("/etc/passwd").ok().and_then(|t| {
        let l = t.lines().find(|l| !usuario.is_empty() && l.split(':').next() == Some(usuario.as_str()))?;
        let g = l.split(':').nth(4)?.split(',').next()?.trim().to_string();
        (!g.is_empty()).then_some(g)
    });
    real.unwrap_or_else(|| "Usuario".into()).chars().filter(|c| !c.is_control()).take(80).collect()
}

/// Posición tras avanzar o retroceder un carácter o una palabra.
pub fn saltar(t: &str, i: usize, d: i32, palabra: bool) -> usize {
    let letra = |c: char| c.is_alphanumeric() || c == '_';
    // Los acentos sueltos y las uniones van con su letra.
    let pega = |c: char| matches!(c as u32, 0x300..=0x36F | 0x200D | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0x20D0..=0x20FF);
    if d < 0 {
        let mut fin = i;
        let mut dentro = false;
        for (k, c) in t[..i].char_indices().rev() {
            if palabra {
                if dentro && !letra(c) {
                    break;
                }
                dentro |= letra(c);
                fin = k;
            } else {
                fin = k;
                let une = t[..k].ends_with('\u{200d}');
                if !pega(c) && !une {
                    break;
                }
            }
        }
        return fin;
    }
    let mut fuera = false;
    let mut v = t[i..].char_indices();
    let mut une = false;
    let Some((_, c)) = v.next() else { return t.len() };
    fuera |= !letra(c);
    for (k, c) in v {
        if palabra {
            if fuera && letra(c) {
                return i + k;
            }
            fuera |= !letra(c);
        } else {
            if !pega(c) && !une {
                return i + k;
            }
            une = c == '\u{200d}';
        }
    }
    t.len()
}
/// Apariciones de un texto sin distinguir mayúsculas, sin solaparse.
pub fn buscar_en(t: &str, que: &str) -> Vec<(usize, usize)> {
    buscar_con(t, que, Busqueda::default())
}
/// Cómo se busca: distinguiendo mayúsculas, o solo palabras completas.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Busqueda {
    pub mayusculas: bool,
    pub palabra: bool,
}
/// Letra o cifra: lo que une una palabra.
pub fn de_palabra(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
pub fn buscar_con(t: &str, que: &str, o: Busqueda) -> Vec<(usize, usize)> {
    let baja = |c: char| -> Vec<char> { if o.mayusculas { vec![c] } else { c.to_lowercase().collect() } };
    let aguja: Vec<char> = que.chars().flat_map(baja).collect();
    if aguja.is_empty() {
        return vec![];
    }
    let v: Vec<(char, usize, usize)> = t
        .char_indices()
        .flat_map(|(i, c)| {
            let x = if c == '\u{a0}' { ' ' } else { c };
            baja(x).into_iter().map(move |m| (m, i, i + c.len_utf8()))
        })
        .collect();
    let (mut r, mut i) = (vec![], 0);
    let borde = |k: Option<&(char, usize, usize)>| k.is_none_or(|k| !de_palabra(k.0));
    while i + aguja.len() <= v.len() {
        let suelta = !o.palabra || (borde(i.checked_sub(1).and_then(|k| v.get(k))) && borde(v.get(i + aguja.len())));
        if suelta && aguja.iter().zip(&v[i..]).all(|(a, b)| *a == b.0) {
            r.push((v[i].1, v[i + aguja.len() - 1].2));
            i += aguja.len();
        } else {
            i += 1;
        }
    }
    r
}
