//! Named cell styles ("Good", "Heading 1"…): the `cellStyleXfs` and `cellStyles` lists of
//! `styles.xml`. A cell with a named style has an `xf` whose `xfId` points to that style; what
//! the cell changes on top of it stays when the style is modified.
use super::{Estilizar, Hojas, LadoBorde, ORDEN};
use crate::edicion::Editor;
use crate::estilos::{Estilos, Trazo};
use crate::{Libro, Rango};
use ooxml::arbol::{insertar, Elem, Hijo};
use ooxml::xml::Nodo;
use std::sync::Arc;

type R<T> = Result<T, String>;

/// A named style of the workbook.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedStyle {
    pub name: String,
    /// Position in `cellStyleXfs`.
    pub xf: u16,
    /// Excel's built-in id, which Excel shows in its own language.
    pub builtin: Option<u32>,
}

/// Styles offered even when the workbook does not have them yet, with Excel's built-in ids.
pub const PRESETS: &[(&str, u32)] = &[
    ("Normal", 0),
    ("Title", 15),
    ("Heading 1", 16),
    ("Heading 2", 17),
    ("Good", 26),
    ("Neutral", 28),
    ("Bad", 27),
    ("Warning Text", 11),
    ("Note", 10),
    ("Accent1", 29),
    ("Accent2", 33),
    ("Accent3", 37),
    ("Total", 25),
    ("Input", 20),
    ("Output", 21),
    ("Calculation", 22),
];

/// Position in `PRESETS` of a style name, also as LibreOffice calls some of them.
pub fn preset_index(name: &str) -> Option<usize> {
    let name = match name {
        "Default" => "Normal",
        "Accent 1" => "Accent1",
        "Accent 2" => "Accent2",
        "Accent 3" => "Accent3",
        n => n,
    };
    PRESETS.iter().position(|p| p.0.eq_ignore_ascii_case(name))
}

/// No workbook needs more; the rest are ignored.
const MAX_STYLES: usize = 2000;
const MAX_NAME: usize = 255;
const XF_CHILDREN: &[&str] = &["alignment", "protection", "extLst"];

/// The format of a preset, as changes to the default style.
fn preset_format(name: &str) -> Vec<Estilizar> {
    use Estilizar::*;
    let all = |t: Trazo, c: u32| [LadoBorde::Izq, LadoBorde::Der, LadoBorde::Arr, LadoBorde::Aba].map(|l| Borde(l, Some((t, c))));
    match name {
        "Title" => vec![Tam(18.), Negrita(true), Color(Some(0x44546A))],
        "Heading 1" => vec![Tam(15.), Negrita(true), Color(Some(0x44546A)), Borde(LadoBorde::Aba, Some((Trazo::Grueso, 0x4472C4)))],
        "Heading 2" => vec![Tam(13.), Negrita(true), Color(Some(0x44546A)), Borde(LadoBorde::Aba, Some((Trazo::Grueso, 0xA2B8E1)))],
        "Good" => vec![Relleno(Some(0xC6EFCE)), Color(Some(0x006100))],
        "Neutral" => vec![Relleno(Some(0xFFEB9C)), Color(Some(0x9C5700))],
        "Bad" => vec![Relleno(Some(0xFFC7CE)), Color(Some(0x9C0006))],
        "Warning Text" => vec![Color(Some(0xFF0000))],
        "Note" => [vec![Relleno(Some(0xFFFFCC))], all(Trazo::Fino, 0xB2B2B2).to_vec()].concat(),
        "Accent1" => vec![Relleno(Some(0x4472C4)), Color(Some(0xFFFFFF))],
        "Accent2" => vec![Relleno(Some(0xED7D31)), Color(Some(0xFFFFFF))],
        "Accent3" => vec![Relleno(Some(0xA5A5A5)), Color(Some(0xFFFFFF))],
        "Total" => vec![Negrita(true), Borde(LadoBorde::Arr, Some((Trazo::Fino, 0x4472C4))), Borde(LadoBorde::Aba, Some((Trazo::Doble, 0x4472C4)))],
        "Input" => [vec![Relleno(Some(0xFFCC99)), Color(Some(0x3F3F76))], all(Trazo::Fino, 0x7F7F7F).to_vec()].concat(),
        "Output" => [vec![Relleno(Some(0xF2F2F2)), Color(Some(0x3F3F3F)), Negrita(true)], all(Trazo::Fino, 0x3F3F3F).to_vec()].concat(),
        "Calculation" => [vec![Relleno(Some(0xF2F2F2)), Color(Some(0xFA7D00)), Negrita(true)], all(Trazo::Fino, 0x7F7F7F).to_vec()].concat(),
        _ => vec![],
    }
}

/// The named styles of a `styleSheet`.
pub(crate) fn read(n: &Nodo) -> Vec<NamedStyle> {
    let Some(l) = n.hijo("cellStyles") else { return vec![] };
    let mut v: Vec<NamedStyle> = vec![];
    for s in l.todos("cellStyle").take(MAX_STYLES) {
        let (Some(name), Some(xf)) = (s.atr("name"), s.num::<u16>("xfId")) else { continue };
        if name.is_empty() || v.iter().any(|x| x.name.eq_ignore_ascii_case(name)) {
            continue;
        }
        v.push(NamedStyle { name: name.chars().take(MAX_NAME).collect(), xf, builtin: s.num("builtinId") });
    }
    v
}

impl Estilos {
    /// The named style a cell style (`cellXfs` position) is based on.
    pub fn named_style(&self, cell: u16) -> Option<&NamedStyle> {
        let k = self.estilo(cell).named;
        self.cell_styles.iter().find(|s| s.xf == k)
    }
    /// Every style to offer: the workbook's, then the presets it does not have.
    pub fn style_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.cell_styles.iter().map(|s| s.name.clone()).collect();
        if !v.iter().any(|n| n.eq_ignore_ascii_case("Normal")) && !self.cell_styles.iter().any(|s| s.builtin == Some(0)) {
            v.insert(0, "Normal".into());
        }
        for (p, id) in PRESETS {
            let has = self.cell_styles.iter().any(|s| s.name.eq_ignore_ascii_case(p) || s.builtin == Some(*id));
            if !has && !v.iter().any(|n| n.eq_ignore_ascii_case(p)) {
                v.push(p.to_string());
            }
        }
        v
    }
}

fn nth_mut(l: &mut Elem, i: usize) -> Option<&mut Elem> {
    l.hijos.iter_mut().filter_map(|h| if let Hijo::E(e) = h { Some(e) } else { None }).nth(i)
}
fn text(e: Option<&Elem>) -> String {
    let mut s = String::new();
    if let Some(e) = e {
        e.escribir(&mut s);
    }
    s
}

impl Hojas {
    /// `cellStyleXfs` and `cellStyles` with at least the default style.
    fn style_lists(&mut self) -> R<()> {
        let pre = self.pre();
        if self.arbol.raiz.hijo("cellStyleXfs").is_none_or(|l| l.elems().next().is_none()) {
            self.arbol.raiz.quitar("cellStyleXfs");
            let e = self.arbol.de_texto(&format!("<{pre}cellStyleXfs count=\"1\"><{pre}xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></{pre}cellStyleXfs>"));
            insertar(&mut self.arbol.raiz, e, ORDEN);
            self.cambiado = true;
        }
        if self.arbol.raiz.hijo("cellStyles").is_none_or(|l| l.elems().next().is_none()) {
            self.arbol.raiz.quitar("cellStyles");
            let e = self.arbol.de_texto(&format!("<{pre}cellStyles count=\"1\"><{pre}cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></{pre}cellStyles>"));
            insertar(&mut self.arbol.raiz, e, ORDEN);
            self.cambiado = true;
        }
        Ok(())
    }
    fn named(&self) -> Vec<NamedStyle> {
        let Some(l) = self.arbol.raiz.hijo("cellStyles") else { return vec![] };
        let mut v: Vec<NamedStyle> = vec![];
        for s in l.elems().filter(|e| e.es("cellStyle")).take(MAX_STYLES) {
            let (Some(name), Some(xf)) = (s.atr("name"), s.atr("xfId").and_then(|x| x.parse().ok())) else { continue };
            if name.is_empty() || v.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                continue;
            }
            v.push(NamedStyle { name: name.chars().take(MAX_NAME).collect(), xf, builtin: s.atr("builtinId").and_then(|x| x.parse().ok()) });
        }
        v
    }
    /// Adds at the end, even if an equal one exists.
    fn push(&mut self, list: &str, e: Elem) -> R<usize> {
        let l = self.arbol.raiz.hijo_mut(list).ok_or("estilos dañados")?;
        let n = l.elems().count();
        if n >= MAX_STYLES {
            return Err("El libro ya tiene demasiados estilos".into());
        }
        l.hijos.push(Hijo::E(e));
        l.poner_atr("count", &(n + 1).to_string());
        self.cambiado = true;
        Ok(n)
    }
    fn add_named(&mut self, name: &str, xf: Elem, builtin: Option<u32>) -> R<u16> {
        let k = self.push("cellStyleXfs", xf)?;
        let pre = self.pre();
        let mut s = self.arbol.nuevo(&format!("{pre}cellStyle"));
        s.poner_atr("name", name);
        s.poner_atr("xfId", &k.to_string());
        if let Some(b) = builtin {
            s.poner_atr("builtinId", &b.to_string());
        }
        self.push("cellStyles", s)?;
        Ok(k as u16)
    }
    /// A cell style as a style xf: without the link to its own named style.
    fn as_style_xf(&self, cell: u16) -> R<Elem> {
        let mut x = self.elem("cellXfs", cell as usize).or_else(|| self.elem("cellXfs", 0)).ok_or("estilos dañados")?;
        x.quitar_atr("xfId");
        Ok(x)
    }
    /// The `cellStyleXfs` position of a style; a preset is created the first time.
    pub(crate) fn find_style(&mut self, name: &str) -> R<u16> {
        self.style_lists()?;
        let v = self.named();
        let preset = PRESETS.iter().find(|p| p.0.eq_ignore_ascii_case(name));
        if let Some(s) = v.iter().find(|s| s.name.eq_ignore_ascii_case(name) || preset.is_some_and(|p| s.builtin == Some(p.1))) {
            return Ok(s.xf);
        }
        let Some((p, id)) = preset else { return Err(format!("No hay ningún estilo «{name}»")) };
        let mut xf = 0u16;
        for c in preset_format(p) {
            xf = self.derivar(xf, &c)?;
        }
        let x = self.as_style_xf(xf)?;
        self.add_named(p, x, Some(*id))
    }
    /// The cell style of the named style `k`, without anything of its own.
    pub(crate) fn named_xf(&mut self, k: u16) -> R<usize> {
        let mut x = self.elem("cellStyleXfs", k as usize).ok_or("estilos dañados")?;
        x.poner_atr("xfId", &k.to_string());
        self.meter("cellXfs", x)
    }
    fn new_style(&mut self, name: &str, from: u16) -> R<u16> {
        self.style_lists()?;
        let taken = self.named().iter().any(|s| s.name.eq_ignore_ascii_case(name)) || PRESETS.iter().any(|p| p.0.eq_ignore_ascii_case(name));
        if taken {
            return Err("Ya hay un estilo con ese nombre".into());
        }
        let x = self.as_style_xf(from)?;
        self.add_named(name, x, None)
    }
    /// The style `k` takes the format of the cell style `from`. Cells based on it change what
    /// they did not change themselves.
    fn update_style(&mut self, k: u16, from: u16) -> R<()> {
        self.style_lists()?;
        let new = self.as_style_xf(from)?;
        let old = self.elem("cellStyleXfs", k as usize).ok_or("estilos dañados")?;
        let l = self.arbol.raiz.hijo_mut("cellStyleXfs").ok_or("estilos dañados")?;
        *nth_mut(l, k as usize).ok_or("estilos dañados")? = new.clone();
        let l = self.arbol.raiz.hijo_mut("cellXfs").ok_or("estilos dañados")?;
        let id = |x: &Elem| x.atr("xfId").and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
        for x in l.elems_mut().filter(|x| id(x) == k) {
            for a in ["numFmtId", "fontId", "fillId", "borderId"] {
                let v = |e: &Elem| e.atr(a).unwrap_or_else(|| "0".into());
                if v(x) == v(&old) {
                    x.poner_atr(a, &v(&new));
                }
            }
            for c in ["alignment", "protection"] {
                if text(x.hijo(c)) == text(old.hijo(c)) {
                    x.quitar(c);
                    if let Some(n) = new.hijo(c) {
                        insertar(x, n.clone(), XF_CHILDREN);
                    }
                }
            }
        }
        self.cambiado = true;
        Ok(())
    }
    /// Removes a style of the workbook; its cells keep the format they show.
    fn delete_style(&mut self, name: &str) -> R<()> {
        let v = self.named();
        let s = v.iter().find(|s| s.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("No hay ningún estilo «{name}»"))?;
        if s.xf == 0 || s.builtin == Some(0) {
            return Err("El estilo predeterminado no se puede borrar".into());
        }
        let k = s.xf;
        let l = self.arbol.raiz.hijo_mut("cellStyles").ok_or("estilos dañados")?;
        l.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.atr("name").is_some_and(|n| n.eq_ignore_ascii_case(name))));
        let n = l.elems().count();
        l.poner_atr("count", &n.to_string());
        let l = self.arbol.raiz.hijo_mut("cellXfs").ok_or("estilos dañados")?;
        for x in l.elems_mut().filter(|x| x.atr("xfId").and_then(|v| v.parse::<u16>().ok()) == Some(k)) {
            x.poner_atr("xfId", "0");
        }
        self.cambiado = true;
        Ok(())
    }
}

impl Editor {
    /// After changing the style table: the workbook sees the new styles.
    fn refresh_styles(&mut self, l: &mut Libro) -> R<()> {
        let t = self.tabla_estilos()?;
        if t.cambiado {
            t.cambiado = false;
            let (p, b) = (t.parte.clone(), t.arbol.escribir());
            l.estilos = Arc::new(Estilos::leer(&t.arbol.raiz.a_nodo(), l.estilos.tema.clone()));
            self.paquete.poner(&p, b);
        }
        Ok(())
    }
    /// Gives the range the named style (a preset is added to the workbook the first time).
    pub fn apply_cell_style(&mut self, l: &mut Libro, i: usize, r: Rango, name: &str) -> R<()> {
        crate::proteccion::permitido(&l.hojas[i], crate::proteccion::Permiso::FormatoCeldas)?;
        let k = self.tabla_estilos()?.find_style(name)?;
        self.refresh_styles(l)?;
        self.estilo(l, i, r, &|_, _| vec![Estilizar::NamedStyle(k)])
    }
    /// A new named style with the format of the first cell of the range, which is applied to it.
    pub fn new_cell_style(&mut self, l: &mut Libro, i: usize, r: Rango, name: &str) -> R<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err("Escribe un nombre para el estilo".into());
        }
        crate::proteccion::permitido(&l.hojas[i], crate::proteccion::Permiso::FormatoCeldas)?;
        let from = l.hojas[i].estilo(r.f0, r.c0);
        let k = self.tabla_estilos()?.new_style(name, from)?;
        self.refresh_styles(l)?;
        self.estilo(l, i, r, &|_, _| vec![Estilizar::NamedStyle(k)])
    }
    /// The named style of the first cell of the range takes that cell's format. Returns its name.
    pub fn update_cell_style(&mut self, l: &mut Libro, i: usize, r: Rango) -> R<String> {
        let from = l.hojas[i].estilo(r.f0, r.c0);
        let s = l.estilos.named_style(from).cloned().ok_or("La celda no tiene un estilo con nombre")?;
        self.entero(l, (i, r), |e, l| {
            e.tabla_estilos()?.update_style(s.xf, from)?;
            e.refresh_styles(l)
        })?;
        Ok(s.name)
    }
    /// Removes a named style; its cells keep their format.
    pub fn delete_cell_style(&mut self, l: &mut Libro, i: usize, name: &str) -> R<()> {
        let r = Rango { f0: 0, c0: 0, f1: 0, c1: 0 };
        self.entero(l, (i, r), |e, l| {
            e.tabla_estilos()?.delete_style(name)?;
            e.refresh_styles(l)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Paquete;

    fn open(b: &[u8]) -> (Libro, Editor) {
        let l = Libro::de_paquete(&mut Paquete::de_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
        (l, Editor::nuevo(b.to_vec(), false).unwrap())
    }
    fn style_at(l: &Libro, f: u32, c: u32) -> Option<String> {
        l.estilos.named_style(l.hojas[0].estilo(f, c)).map(|s| s.name.clone())
    }

    #[test]
    fn presets_are_applied_saved_and_read_back() {
        let b = crate::nuevo::plantilla("Hoja1").escribir().unwrap();
        let (mut l, mut e) = open(&b);
        assert!(l.estilos.style_names().contains(&"Good".to_string()));
        let r = Rango::leer("B2:C3").unwrap();
        e.apply_cell_style(&mut l, 0, r, "Good").unwrap();
        let s = l.estilos.estilo(l.hojas[0].estilo(1, 1));
        assert_eq!(s.relleno, Some(0xC6EFCE));
        assert_eq!(style_at(&l, 2, 2).as_deref(), Some("Good"));
        // Bold on top keeps the style.
        e.estilo(&mut l, 0, Rango::leer("B2").unwrap(), &|_, _| vec![Estilizar::Negrita(true)]).unwrap();
        assert_eq!(style_at(&l, 1, 1).as_deref(), Some("Good"));
        let (g, _) = open(&e.bytes(&l).unwrap());
        assert_eq!(style_at(&g, 1, 1).as_deref(), Some("Good"));
        assert_eq!(g.estilos.cell_styles.iter().filter(|s| s.name == "Good").count(), 1);
        assert_eq!(g.estilos.estilo(g.hojas[0].estilo(2, 2)).relleno, Some(0xC6EFCE));
        // Applying it again does not add it twice.
        e.apply_cell_style(&mut l, 0, Rango::leer("D4").unwrap(), "good").unwrap();
        assert_eq!(l.estilos.cell_styles.iter().filter(|s| s.name == "Good").count(), 1);
    }

    #[test]
    fn new_update_and_delete() {
        let b = crate::nuevo::plantilla("Hoja1").escribir().unwrap();
        let (mut l, mut e) = open(&b);
        let a1 = Rango::leer("A1").unwrap();
        e.estilo(&mut l, 0, a1, &|_, _| vec![Estilizar::Relleno(Some(0x112233))]).unwrap();
        e.new_cell_style(&mut l, 0, a1, "Mine").unwrap();
        assert!(e.new_cell_style(&mut l, 0, a1, "mine").is_err());
        assert!(e.new_cell_style(&mut l, 0, a1, "Good").is_err());
        e.apply_cell_style(&mut l, 0, Rango::leer("C3:C4").unwrap(), "Mine").unwrap();
        // C4 changes its own color, which modifying the style must keep.
        e.estilo(&mut l, 0, Rango::leer("C4").unwrap(), &|_, _| vec![Estilizar::Relleno(Some(0x00FF00))]).unwrap();
        e.estilo(&mut l, 0, a1, &|_, _| vec![Estilizar::Relleno(Some(0x445566)), Estilizar::Negrita(true)]).unwrap();
        assert_eq!(e.update_cell_style(&mut l, 0, a1).unwrap(), "Mine");
        let st = |l: &Libro, f, c| l.estilos.estilo(l.hojas[0].estilo(f, c)).clone();
        let font = |l: &Libro, f, c| l.estilos.fuente(l.estilos.estilo(l.hojas[0].estilo(f, c))).negrita;
        assert_eq!((st(&l, 2, 2).relleno, font(&l, 2, 2)), (Some(0x445566), true));
        assert_eq!((st(&l, 3, 2).relleno, font(&l, 3, 2)), (Some(0x00FF00), true));
        // Undo puts the style back as it was.
        e.deshacer(&mut l, false);
        assert_eq!(st(&l, 2, 2).relleno, Some(0x112233));
        e.deshacer(&mut l, true);
        let (g, _) = open(&e.bytes(&l).unwrap());
        assert_eq!(st(&g, 2, 2).relleno, Some(0x445566));
        assert_eq!(style_at(&g, 2, 2).as_deref(), Some("Mine"));
        e.delete_cell_style(&mut l, 0, "Mine").unwrap();
        assert_eq!(style_at(&l, 2, 2).as_deref(), Some("Normal"));
        assert_eq!(st(&l, 2, 2).relleno, Some(0x445566));
        assert!(e.delete_cell_style(&mut l, 0, "Normal").is_err());
    }
}
