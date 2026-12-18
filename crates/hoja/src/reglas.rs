//! Crear, cambiar y quitar reglas de formato condicional.
//! Las reglas que no se tocan se copian tal cual del XML; las nuevas se escriben aquí.
use crate::condicional::{self, Regla};
use crate::edicion::{err, Editor, R};
use crate::volcar::{alrededor, insertar, ORDEN};
use crate::{letras, Libro, Rango};
use ooxml::arbol::{escapar, Elem, Hijo};
use ooxml::tema::Color;
use ooxml::xml::Nodo;
use std::sync::Arc;

/// Lo que dice una regla, en la forma en que se edita.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Definicion {
    /// Tipo en el XML: `cellIs`, `expression`, `containsText`, `top10`, `colorScale`, `iconSet`…
    pub tipo: String,
    /// Operador de `cellIs`, o el periodo de `timePeriod`.
    pub operador: String,
    pub formulas: Vec<String>,
    pub texto: String,
    /// Cuántos, en las de superiores e inferiores.
    pub rango: f64,
    pub pct: bool,
    pub abajo: bool,
    /// En las de la media.
    pub encima: bool,
    pub igual: bool,
    /// Colores de la escala (dos o tres) o de la barra (uno).
    pub colores: Vec<Color>,
    /// Nombre del conjunto de iconos, como `3TrafficLights1`.
    pub iconos: String,
    pub invertir: bool,
    pub solo_icono: bool,
    pub parar: bool,
}

/// Formato de una regla: lo que va al `dxf`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Formato {
    pub relleno: Option<Color>,
    pub color: Option<Color>,
    pub negrita: bool,
    pub cursiva: bool,
    pub subrayado: bool,
    pub tachado: bool,
}

/// Una regla de la lista nueva.
#[derive(Clone, Debug)]
pub struct ReglaNueva {
    pub rangos: Vec<Rango>,
    pub de: De,
}
#[derive(Clone, Debug)]
pub enum De {
    /// La que había, por su número de orden en el archivo.
    Igual(u32),
    Nueva(Definicion, Option<Formato>),
}

/// Conjuntos de iconos que entiende Excel sin extensiones, con su número de iconos.
pub const ICONOS: [(&str, u8); 17] = [
    ("3Arrows", 3),
    ("3ArrowsGray", 3),
    ("3Flags", 3),
    ("3TrafficLights1", 3),
    ("3TrafficLights2", 3),
    ("3Signs", 3),
    ("3Symbols", 3),
    ("3Symbols2", 3),
    ("4Arrows", 4),
    ("4ArrowsGray", 4),
    ("4RedToBlack", 4),
    ("4Rating", 4),
    ("4TrafficLights", 4),
    ("5Arrows", 5),
    ("5ArrowsGray", 5),
    ("5Rating", 5),
    ("5Quarters", 5),
];
pub fn iconos_de(nombre: &str) -> u8 {
    ICONOS.iter().find(|x| x.0 == nombre).map_or(match nombre.as_bytes().first() {
        Some(b'4') => 4,
        Some(b'5') => 5,
        _ => 3,
    }, |x| x.1)
}

fn rgb(c: Color) -> String {
    format!("FF{:06X}", c & 0xFFFFFF)
}

impl Definicion {
    /// Lee la regla para poder editarla.
    pub(crate) fn leer(r: &Nodo, color: &dyn Fn(&Nodo) -> Option<Color>) -> Definicion {
        let si = |k: &str, d: bool| r.atr(k).map_or(d, |x| x == "1" || x == "true");
        let tipo = r.atr("type").unwrap_or("").to_string();
        let mut d = Definicion {
            operador: r.atr("operator").or(r.atr("timePeriod")).unwrap_or("").into(),
            formulas: r.todos("formula").map(|f| f.texto.trim().to_string()).collect(),
            texto: r.atr("text").unwrap_or("").into(),
            rango: r.num("rank").unwrap_or(10.),
            pct: si("percent", false),
            abajo: si("bottom", false),
            encima: si("aboveAverage", true),
            igual: si("equalAverage", false),
            parar: si("stopIfTrue", false),
            ..Default::default()
        };
        match tipo.as_str() {
            "colorScale" | "dataBar" => {
                if let Some(e) = r.hijo(&tipo) {
                    d.colores = e.todos("color").filter_map(color).collect();
                }
            }
            "iconSet" => {
                if let Some(e) = r.hijo("iconSet") {
                    d.iconos = e.atr("iconSet").unwrap_or("3TrafficLights1").into();
                    d.invertir = e.atr("reverse").is_some_and(|x| x == "1" || x == "true");
                    d.solo_icono = e.atr("showValue").is_some_and(|x| x == "0" || x == "false");
                }
            }
            _ => {}
        }
        d.tipo = tipo;
        d
    }
    /// Fórmula equivalente que Excel también escribe, con la celda de arriba a la izquierda.
    fn formula_propia(&self, (f, c): (u32, u32)) -> Option<String> {
        let a = format!("{}{}", letras(c), f + 1);
        let t = format!("\"{}\"", self.texto.replace('"', "\"\""));
        Some(match self.tipo.as_str() {
            "containsText" => format!("NOT(ISERROR(SEARCH({t},{a})))"),
            "notContainsText" => format!("ISERROR(SEARCH({t},{a}))"),
            "beginsWith" => format!("LEFT({a},LEN({t}))={t}"),
            "endsWith" => format!("RIGHT({a},LEN({t}))={t}"),
            "containsBlanks" => format!("LEN(TRIM({a}))=0"),
            "notContainsBlanks" => format!("LEN(TRIM({a}))>0"),
            "containsErrors" => format!("ISERROR({a})"),
            "notContainsErrors" => format!("NOT(ISERROR({a}))"),
            "timePeriod" => match self.operador.as_str() {
                "today" => format!("FLOOR({a},1)=TODAY()"),
                "yesterday" => format!("FLOOR({a},1)=TODAY()-1"),
                "tomorrow" => format!("FLOOR({a},1)=TODAY()+1"),
                "last7Days" => format!("AND(TODAY()-FLOOR({a},1)<=6,FLOOR({a},1)<=TODAY())"),
                "thisWeek" => format!("AND(TODAY()-ROUNDDOWN({a},0)<=WEEKDAY(TODAY())-1,ROUNDDOWN({a},0)-TODAY()<=7-WEEKDAY(TODAY()))"),
                "lastWeek" => format!("AND(TODAY()-ROUNDDOWN({a},0)>=(WEEKDAY(TODAY())),TODAY()-ROUNDDOWN({a},0)<(WEEKDAY(TODAY())+7))"),
                "nextWeek" => format!("AND(ROUNDDOWN({a},0)-TODAY()>(7-WEEKDAY(TODAY())),ROUNDDOWN({a},0)-TODAY()<(15-WEEKDAY(TODAY())))"),
                "thisMonth" => format!("AND(MONTH({a})=MONTH(TODAY()),YEAR({a})=YEAR(TODAY()))"),
                "lastMonth" => format!("AND(MONTH({a})=MONTH(EDATE(TODAY(),0-1)),YEAR({a})=YEAR(EDATE(TODAY(),0-1)))"),
                "nextMonth" => format!("AND(MONTH({a})=MONTH(EDATE(TODAY(),0+1)),YEAR({a})=YEAR(EDATE(TODAY(),0+1)))"),
                _ => return None,
            },
            _ => return None,
        })
    }
    /// La regla en XML, con su prioridad y su formato.
    pub fn xml(&self, pre: &str, dxf: Option<usize>, prioridad: usize, ancla: (u32, u32)) -> String {
        let mut a = format!(" type=\"{}\"", escapar(&self.tipo));
        let con_formato = !matches!(self.tipo.as_str(), "colorScale" | "dataBar" | "iconSet");
        if let (Some(d), true) = (dxf, con_formato) {
            a += &format!(" dxfId=\"{d}\"");
        }
        a += &format!(" priority=\"{prioridad}\"");
        if self.parar && con_formato {
            a += " stopIfTrue=\"1\"";
        }
        let mut dentro = String::new();
        let formula = |s: &str| format!("<{pre}formula>{}</{pre}formula>", escapar(s.trim_start_matches('=')));
        match self.tipo.as_str() {
            "cellIs" => {
                a += &format!(" operator=\"{}\"", escapar(&self.operador));
                let n = if matches!(self.operador.as_str(), "between" | "notBetween") { 2 } else { 1 };
                for f in self.formulas.iter().take(n) {
                    dentro += &formula(f);
                }
            }
            "expression" => dentro += &formula(self.formulas.first().map_or("FALSE", |s| s.as_str())),
            "containsText" | "notContainsText" | "beginsWith" | "endsWith" => {
                let op = match self.tipo.as_str() {
                    "containsText" => "containsText",
                    "notContainsText" => "notContains",
                    "beginsWith" => "beginsWith",
                    _ => "endsWith",
                };
                a += &format!(" operator=\"{op}\" text=\"{}\"", escapar(&self.texto));
            }
            "timePeriod" => a += &format!(" timePeriod=\"{}\"", escapar(&self.operador)),
            "top10" => {
                a += &format!(" rank=\"{}\"", self.rango.clamp(1., 1000.) as u32);
                if self.pct {
                    a += " percent=\"1\"";
                }
                if self.abajo {
                    a += " bottom=\"1\"";
                }
            }
            "aboveAverage" => {
                if !self.encima {
                    a += " aboveAverage=\"0\"";
                }
                if self.igual {
                    a += " equalAverage=\"1\"";
                }
            }
            "colorScale" => {
                let c = &self.colores;
                let cfvo = if c.len() >= 3 { "<@cfvo type=\"min\"/><@cfvo type=\"percentile\" val=\"50\"/><@cfvo type=\"max\"/>" } else { "<@cfvo type=\"min\"/><@cfvo type=\"max\"/>" };
                let colores: String = c.iter().take(3).map(|k| format!("<@color rgb=\"{}\"/>", rgb(*k))).collect();
                dentro += &format!("<@colorScale>{cfvo}{colores}</@colorScale>").replace('@', pre);
            }
            "dataBar" => {
                let k = self.colores.first().copied().unwrap_or(0x638EC6);
                dentro += &format!("<@dataBar><@cfvo type=\"min\"/><@cfvo type=\"max\"/><@color rgb=\"{}\"/></@dataBar>", rgb(k)).replace('@', pre);
            }
            "iconSet" => {
                let n = iconos_de(&self.iconos) as u32;
                let mut e = format!("<{pre}iconSet iconSet=\"{}\"", escapar(&self.iconos));
                if self.invertir {
                    e += " reverse=\"1\"";
                }
                if self.solo_icono {
                    e += " showValue=\"0\"";
                }
                e += ">";
                for i in 0..n {
                    e += &format!("<{pre}cfvo type=\"percent\" val=\"{}\"/>", i * 100 / n);
                }
                dentro += &format!("{e}</{pre}iconSet>");
            }
            _ => {}
        }
        if let Some(f) = self.formula_propia(ancla) {
            dentro += &formula(&f);
        }
        if dentro.is_empty() {
            format!("<{pre}cfRule{a}/>")
        } else {
            format!("<{pre}cfRule{a}>{dentro}</{pre}cfRule>")
        }
    }
}

/// Identificador de la regla gemela en la extensión de Excel 2010, si la tiene.
fn gemela(e: &Elem) -> Option<String> {
    let mut id = None;
    e.recorrer(&mut |x| {
        if x.es("id") && id.is_none() {
            id = Some(x.texto().trim().to_string());
        }
    });
    id.filter(|s| !s.is_empty())
}

fn sqref(v: &[Rango]) -> String {
    v.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ")
}

impl Editor {
    /// Cambia la lista entera de reglas de una hoja; se deshace en un paso.
    pub fn condicional(&mut self, l: &mut Libro, i: usize, nuevas: Vec<ReglaNueva>) -> R<()> {
        if i >= l.hojas.len() {
            return Err("No existe esa hoja".into());
        }
        if l.hojas[i].protegida {
            return Err("La hoja está protegida".into());
        }
        if nuevas.len() > 10_000 || nuevas.iter().any(|r| r.rangos.is_empty() || r.rangos.len() > 1000) {
            return Err("Rango no válido".into());
        }
        let foco = (i, nuevas.first().and_then(|r| r.rangos.first().copied()).unwrap_or(Rango::una(0, 0)));
        self.entero(l, foco, |s, l| {
            s.volcar(l)?;
            // Primero los formatos, que cambian styles.xml.
            let mut dxf = vec![None; nuevas.len()];
            for (k, r) in nuevas.iter().enumerate() {
                if let De::Nueva(_, Some(f)) = &r.de {
                    dxf[k] = Some(s.dxf(l, f)?);
                }
            }
            let parte = s.partes[i].clone();
            let x = crate::trozos::texto(&s.paquete.parte(&parte).map_err(err)?).map_err(err)?;
            let (n, nodos) = alrededor(
                &x,
                |a, pre| {
                    let mut viejas: Vec<(Elem, Elem, Vec<Rango>)> = vec![];
                    for b in a.raiz.elems().filter(|e| e.es("conditionalFormatting")) {
                        let rangos = Rango::lista(&b.atr("sqref").unwrap_or_default());
                        for r in b.elems().filter(|e| e.es("cfRule")) {
                            viejas.push((r.clone(), b.sin_hijos(), rangos.clone()));
                        }
                    }
                    a.raiz.quitar("conditionalFormatting");
                    let mut usadas = vec![false; viejas.len()];
                    let mut bloques: Vec<(Vec<Rango>, Option<Elem>, Vec<Elem>)> = vec![];
                    let mut cambian: Vec<(String, String)> = vec![];
                    for (k, r) in nuevas.iter().enumerate() {
                        let ancla = (r.rangos.iter().map(|g| g.f0).min().unwrap_or(0), r.rangos.iter().map(|g| g.c0).min().unwrap_or(0));
                        let (mut e, attrs) = match &r.de {
                            De::Igual(o) => {
                                let Some(v) = viejas.get(*o as usize) else { continue };
                                usadas[*o as usize] = true;
                                if v.2 != r.rangos {
                                    if let Some(g) = gemela(&v.0) {
                                        cambian.push((g, sqref(&r.rangos)));
                                    }
                                }
                                (a.copia(&v.0), (v.2 == r.rangos).then(|| v.1.clone()))
                            }
                            De::Nueva(d, _) => (a.de_texto(&d.xml(pre, dxf[k], k + 1, ancla)), None),
                        };
                        e.poner_atr("priority", &(k + 1).to_string());
                        match bloques.last_mut() {
                            Some(b) if b.0 == r.rangos => b.2.push(e),
                            _ => bloques.push((r.rangos.clone(), attrs, vec![e])),
                        }
                    }
                    let mut nodos = vec![];
                    for (rangos, attrs, reglas) in bloques {
                        // El bloque de antes, si es el mismo rango, con lo que tuviera.
                        let mut b = match attrs {
                            Some(t) => a.copia(&t),
                            None => {
                                let mut b = a.nuevo(&format!("{pre}conditionalFormatting"));
                                b.poner_atr("sqref", &sqref(&rangos));
                                b
                            }
                        };
                        b.hijos = reglas.into_iter().map(Hijo::E).collect();
                        nodos.push(b.a_nodo());
                        insertar(&mut a.raiz, b, ORDEN);
                    }
                    // Las gemelas de las que se van sobran; las de las que cambian de sitio, se mueven.
                    let fuera: Vec<String> = viejas.iter().zip(&usadas).filter(|x| !*x.1).filter_map(|x| gemela(&x.0.0)).collect();
                    if !fuera.is_empty() || !cambian.is_empty() {
                        if let Some(ext) = a.raiz.hijo_mut("extLst") {
                            gemelas(ext, &fuera, &cambian);
                        }
                    }
                    Ok(nodos)
                },
                |f, _| Ok(f.to_string()),
            )
            .map_err(err)?;
            s.paquete.poner(&parte, n.into_bytes());
            let est = l.estilos.clone();
            let mut orden = 0;
            let mut v: Vec<Regla> = vec![];
            for b in &nodos {
                v.extend(condicional::leer(b, &|c| est.color(c), &mut vec![], &mut orden));
            }
            condicional::ordenar(&mut v);
            Arc::make_mut(&mut l.hojas[i]).condicional = v;
            Ok(())
        })
    }
    /// Formato de una regla en la lista `dxfs`. Devuelve su número.
    fn dxf(&mut self, l: &mut Libro, f: &Formato) -> R<usize> {
        let t = self.tabla_estilos()?;
        let n = t.dxf(f)?;
        if t.cambiado {
            t.cambiado = false;
            let (p, b) = (t.parte.clone(), t.arbol.escribir());
            l.estilos = Arc::new(crate::estilos::Estilos::leer(&t.arbol.raiz.a_nodo(), l.estilos.tema.clone()));
            self.paquete.poner(&p, b);
        }
        Ok(n)
    }
}

/// Quita las reglas gemelas de las borradas y mueve las de las que cambian de rango.
fn gemelas(ext: &mut Elem, fuera: &[String], cambian: &[(String, String)]) {
    for e in ext.elems_mut() {
        for lista in e.elems_mut().filter(|x| x.es("conditionalFormattings")) {
            for cf in lista.elems_mut() {
                let ids: Vec<String> = cf.elems().filter(|r| r.es("cfRule")).filter_map(|r| r.atr("id")).collect();
                cf.hijos.retain(|h| !matches!(h, Hijo::E(r) if r.es("cfRule") && r.atr("id").is_some_and(|i| fuera.contains(&i))));
                if let [solo] = &ids[..] {
                    if let Some((_, s)) = cambian.iter().find(|c| &c.0 == solo) {
                        if let Some(q) = cf.hijo_mut("sqref") {
                            q.poner_texto(s);
                        }
                    }
                }
            }
            lista.hijos.retain(|h| !matches!(h, Hijo::E(cf) if cf.es("conditionalFormatting") && cf.hijo("cfRule").is_none()));
        }
        e.hijos.retain(|h| !matches!(h, Hijo::E(l) if l.es("conditionalFormattings") && l.elems().next().is_none()));
    }
    ext.hijos.retain(|h| !matches!(h, Hijo::E(e) if e.es("ext") && e.elems().next().is_none()));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::edicion::Editor;

    fn libro(cf: &str) -> (Editor, Libro) {
        let mut q = crate::nuevo::plantilla("Hoja1");
        let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let filas: String = (1..=6).map(|f| format!("<row r=\"{f}\"><c r=\"A{f}\"><v>{}</v></c></row>", f * 10)).collect();
        let s = s.replace("<sheetData/>", &format!("<sheetData>{filas}</sheetData>{cf}"));
        q.poner("xl/worksheets/sheet1.xml", s.into_bytes());
        let l = Libro::de_paquete(&mut q, &mut |_| {}).unwrap();
        (Editor::de_paquete(q).unwrap(), l)
    }
    fn releer(e: &mut Editor, l: &Libro) -> Libro {
        let b = e.bytes(l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        Libro::de_paquete(&mut q, &mut |_| {}).unwrap()
    }
    fn relleno(l: &Libro, f: u32) -> Option<Color> {
        condicional::efecto(l, &l.hojas[0], f, 0).and_then(|e| e.dif.relleno)
    }

    #[test]
    fn crear_cambiar_y_quitar() {
        let ext = "<extLst><ext uri=\"{78C0D931-6437-407d-A8EE-F0AAD7539E65}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:conditionalFormattings><x14:conditionalFormatting xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\"><x14:cfRule type=\"dataBar\" id=\"{AAA}\"><x14:dataBar/></x14:cfRule><xm:sqref>A1:A6</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>";
        let cf = format!("<conditionalFormatting sqref=\"A1:A6\"><cfRule type=\"dataBar\" priority=\"1\"><dataBar><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF638EC6\"/></dataBar><extLst><ext uri=\"{{B025F937-C7B1-47D3-B67F-A62EFF666E3E}}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:id>{{AAA}}</x14:id></ext></extLst></cfRule></conditionalFormatting>{ext}");
        let (mut e, mut l) = libro(&cf);
        assert_eq!(l.hojas[0].condicional.len(), 1);
        // Se añade una regla de valor con formato propio, delante de la barra.
        let d = Definicion { tipo: "cellIs".into(), operador: "greaterThan".into(), formulas: vec!["30".into()], ..Default::default() };
        let f = Formato { relleno: Some(0xFFC7CE), color: Some(0x9C0006), ..Default::default() };
        let v = vec![ReglaNueva { rangos: vec![Rango::leer("A1:A6").unwrap()], de: De::Nueva(d.clone(), Some(f)) }, ReglaNueva { rangos: vec![Rango::leer("A1:A6").unwrap()], de: De::Igual(0) }];
        e.condicional(&mut l, 0, v).unwrap();
        assert_eq!(l.hojas[0].condicional.len(), 2);
        assert_eq!(relleno(&l, 3), Some(0xFFC7CE));
        assert_eq!(relleno(&l, 1), None);
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].condicional.len(), 2);
        assert_eq!(relleno(&r, 5), Some(0xFFC7CE));
        let leida = &r.hojas[0].condicional[0].def;
        assert_eq!((&leida.tipo, &leida.operador, &leida.formulas), (&d.tipo, &d.operador, &d.formulas));
        // Quitar la barra quita también su gemela de la extensión.
        let o = l.hojas[0].condicional[0].orden;
        e.condicional(&mut l, 0, vec![ReglaNueva { rangos: vec![Rango::leer("A3:A5").unwrap()], de: De::Igual(o) }]).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Paquete::de_bytes(b).unwrap();
        let s = String::from_utf8(q.parte("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(!s.contains("{AAA}") && !s.contains("x14:conditionalFormattings"), "{s}");
        assert!(s.contains("sqref=\"A3:A5\""));
        let r = releer(&mut e, &l);
        assert_eq!(relleno(&r, 3), Some(0xFFC7CE));
        assert_eq!(relleno(&r, 5), None);
        // Y se deshace.
        e.deshacer(&mut l, false).unwrap();
        e.deshacer(&mut l, false).unwrap();
        assert_eq!(l.hojas[0].condicional.len(), 1);
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].condicional.len(), 1);
    }

    #[test]
    fn todas_las_clases_se_escriben_y_se_leen() {
        let (mut e, mut l) = libro("");
        let def = |tipo: &str| Definicion { tipo: tipo.into(), ..Default::default() };
        let v = vec![
            Definicion { operador: "between".into(), formulas: vec!["1".into(), "20".into()], ..def("cellIs") },
            Definicion { formulas: vec!["MOD(A1,20)=0".into()], ..def("expression") },
            Definicion { texto: "4".into(), ..def("containsText") },
            Definicion { operador: "today".into(), ..def("timePeriod") },
            def("duplicateValues"),
            Definicion { rango: 2., abajo: true, ..def("top10") },
            Definicion { encima: true, ..def("aboveAverage") },
            Definicion { colores: vec![0xF8696B, 0xFFEB84, 0x63BE7B], ..def("colorScale") },
            Definicion { colores: vec![0x638EC6], ..def("dataBar") },
            Definicion { iconos: "3Arrows".into(), ..def("iconSet") },
        ];
        let n = v.len();
        let r: Vec<ReglaNueva> = v.into_iter().map(|d| ReglaNueva { rangos: vec![Rango::leer("A1:A6").unwrap()], de: De::Nueva(d, Some(Formato { negrita: true, ..Default::default() })) }).collect();
        e.condicional(&mut l, 0, r).unwrap();
        let r = releer(&mut e, &l);
        assert_eq!(r.hojas[0].condicional.len(), n);
        assert!(r.hojas[0].avisos.is_empty(), "{:?}", r.hojas[0].avisos);
        // 10 está entre 1 y 20.
        let ef = condicional::efecto(&r, &r.hojas[0], 0, 0).unwrap();
        assert_eq!(ef.dif.negrita, Some(true));
        assert!(ef.barra.is_some());
        // El más alto lleva la flecha de arriba.
        assert_eq!(condicional::efecto(&r, &r.hojas[0], 5, 0).unwrap().icono.map(|i| i.1), Some(2));
        assert_eq!(condicional::efecto(&r, &r.hojas[0], 0, 0).unwrap().icono.map(|i| i.1), Some(0));
    }
}
