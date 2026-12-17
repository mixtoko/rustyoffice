//! Lectura de gráficos DrawingML a partir de los datos guardados en el archivo.
use crate::formato::Formato;
use crate::tema::{Color, Tema};
use crate::xml::Nodo;

const MAX_PUNTOS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tipo {
    Barras { horizontal: bool },
    Lineas,
    Area,
    Circular { hueco: bool },
    Dispersion,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Apilado {
    No,
    Si,
    Pct,
}
#[derive(Debug, Clone, Default)]
pub struct Serie {
    pub nombre: String,
    pub color: Option<Color>,
    pub colores_punto: Vec<(usize, Color)>,
    pub categorias: Vec<String>,
    pub xs: Vec<f64>,
    pub valores: Vec<Option<f64>>,
    pub etiquetas: bool,
    pub linea: bool,
    /// Celdas de donde salen el nombre, las categorías y los valores.
    pub refs: [Option<String>; 3],
}
#[derive(Debug, Clone)]
pub struct Grupo {
    pub tipo: Tipo,
    pub apilado: Apilado,
    pub series: Vec<Serie>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pos {
    Derecha,
    Izquierda,
    Arriba,
    Abajo,
}
#[derive(Debug, Clone, Default)]
pub struct Grafico {
    pub titulo: Option<String>,
    pub grupos: Vec<Grupo>,
    pub leyenda: Option<Pos>,
    pub titulo_cat: Option<String>,
    pub titulo_val: Option<String>,
    pub formato_val: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub colores: Vec<Color>,
    pub avisos: Vec<String>,
    /// No pinta su fondo blanco.
    pub transparente: bool,
    /// Color de las letras, si se ha elegido.
    pub texto: Option<Color>,
    /// Cuerpo de las letras, en puntos.
    pub tam: Option<f32>,
}

pub fn texto_dml(n: &Nodo) -> String {
    let mut parrafos = Vec::new();
    n.recorrer(&mut |x| {
        if x.es("p") {
            let mut s = String::new();
            x.recorrer(&mut |t| {
                if t.es("t") {
                    s.push_str(&t.texto);
                } else if t.es("br") {
                    s.push('\n');
                }
            });
            parrafos.push(s);
        }
    });
    parrafos.join("\n")
}

/// Nombre literal o el guardado de la celda a la que se refiere.
fn nombre(t: &Nodo) -> String {
    match t.hijo("v") {
        Some(v) => v.texto.to_string(),
        None => puntos(t).into_iter().flatten().collect::<Vec<_>>().join(" "),
    }
}

fn titulo(n: Option<&Nodo>) -> Option<String> {
    let t = n?.hijo("tx")?;
    let s = if t.hijo("rich").is_some() {
        texto_dml(t)
    } else {
        nombre(t)
    };
    (!s.trim().is_empty()).then(|| s.trim().to_string())
}

fn puntos(n: &Nodo) -> Vec<Option<String>> {
    let Some(c) = ["strCache", "numCache", "strLit", "numLit", "multiLvlStrCache"].iter().find_map(|x| n.buscar(x))
    else {
        return vec![];
    };
    let total = c.hijo("ptCount").and_then(|p| p.num::<usize>("val")).unwrap_or(0).min(MAX_PUNTOS);
    let mut v = vec![None; total];
    let formato = c.hijo("formatCode").map(|f| Formato::analizar(&f.texto));
    let origen = c.hijo("lvl").unwrap_or(c);
    for p in origen.todos("pt") {
        let Some(i) = p.num::<usize>("idx").filter(|i| *i < MAX_PUNTOS) else { continue };
        if i >= v.len() {
            v.resize(i + 1, None);
        }
        let t = p.hijo("v").map(|x| x.texto.clone()).unwrap_or_default();
        v[i] = Some(match (&formato, t.parse::<f64>()) {
            (Some(f), Ok(n)) => f.numero(n, false).texto,
            _ => t,
        });
    }
    v
}

fn numeros(n: &Nodo) -> Vec<Option<f64>> {
    let Some(c) = n.buscar("numCache").or_else(|| n.buscar("numLit")) else { return vec![] };
    let total = c.hijo("ptCount").and_then(|p| p.num::<usize>("val")).unwrap_or(0).min(MAX_PUNTOS);
    let mut v = vec![None; total];
    for p in c.todos("pt") {
        let Some(i) = p.num::<usize>("idx").filter(|i| *i < MAX_PUNTOS) else { continue };
        if i >= v.len() {
            v.resize(i + 1, None);
        }
        v[i] = p.hijo("v").and_then(|x| x.texto.trim().parse::<f64>().ok()).filter(|x| x.is_finite());
    }
    v
}

fn color_de(sp: Option<&Nodo>, t: &Tema) -> Option<Color> {
    let sp = sp?;
    sp.hijo("solidFill")
        .and_then(|f| t.color_dml(f))
        .or_else(|| sp.ruta(&["gradFill", "gsLst", "gs"]).and_then(|f| t.color_dml(f)))
        .or_else(|| sp.ruta(&["ln", "solidFill"]).and_then(|f| t.color_dml(f)))
}

pub fn leer(n: &Nodo, tema: &Tema) -> Grafico {
    let mut g = Grafico { colores: tema.colores[4..10].to_vec(), ..Default::default() };
    g.transparente = n.hijo("spPr").is_some_and(|s| s.hijo("noFill").is_some());
    if let Some(r) = n.hijo("txPr").and_then(|t| t.buscar("defRPr")) {
        g.texto = r.hijo("solidFill").and_then(|f| tema.color_dml(f));
        g.tam = r.num::<f32>("sz").filter(|s| s.is_finite()).map(|s| (s / 100.).clamp(4., 60.));
    }
    let Some(c) = n.hijo("chart") else {
        g.avisos.push("gráfico de un tipo no compatible".into());
        return g;
    };
    g.titulo = titulo(c.hijo("title"));
    g.leyenda = c.hijo("legend").map(|l| match l.hijo("legendPos").and_then(|p| p.atr("val")) {
        Some("l") => Pos::Izquierda,
        Some("t") => Pos::Arriba,
        Some("b") => Pos::Abajo,
        _ => Pos::Derecha,
    });
    let Some(area) = c.hijo("plotArea") else { return g };
    let mut ejes_val = 0;
    for h in &area.hijos {
        let val = |k: &str| h.hijo(k).and_then(|x| x.atr("val"));
        let mut tipo = match &*h.nombre {
            "barChart" | "bar3DChart" => Tipo::Barras { horizontal: val("barDir") == Some("bar") },
            "lineChart" | "line3DChart" | "radarChart" | "stockChart" => Tipo::Lineas,
            "areaChart" | "area3DChart" => Tipo::Area,
            "pieChart" | "pie3DChart" | "ofPieChart" => Tipo::Circular { hueco: false },
            "doughnutChart" => Tipo::Circular { hueco: true },
            "scatterChart" | "bubbleChart" => Tipo::Dispersion,
            "catAx" | "dateAx" => {
                g.titulo_cat = g.titulo_cat.take().or(titulo(h.hijo("title")));
                continue;
            }
            "valAx" => {
                ejes_val += 1;
                let dispersion = g.grupos.iter().any(|x| x.tipo == Tipo::Dispersion);
                if dispersion && ejes_val == 1 {
                    g.titulo_cat = titulo(h.hijo("title"));
                } else if ejes_val == 1 || dispersion && ejes_val == 2 {
                    g.titulo_val = titulo(h.hijo("title"));
                    g.formato_val = h.hijo("numFmt").and_then(|f| f.atr("formatCode")).map(Into::into);
                    let lim = |k| h.ruta(&["scaling", k]).and_then(|x| x.num::<f64>("val")).filter(|x| x.is_finite());
                    g.min = lim("min");
                    g.max = lim("max");
                } else {
                    g.avisos.push("eje secundario de gráfico no visible".into());
                }
                continue;
            }
            x if x.ends_with("Chart") => {
                g.avisos.push("gráfico de un tipo no compatible".into());
                continue;
            }
            _ => continue,
        };
        if h.nombre.contains("3D") {
            g.avisos.push("gráfico 3D mostrado en plano".into());
        }
        if matches!(&*h.nombre, "radarChart" | "stockChart" | "bubbleChart" | "ofPieChart") {
            g.avisos.push("gráfico mostrado con un tipo parecido".into());
        }
        let apilado = match val("grouping") {
            Some("stacked") => Apilado::Si,
            Some("percentStacked") => Apilado::Pct,
            _ => Apilado::No,
        };
        let etiq = |x: &Nodo| {
            x.hijo("dLbls").is_some_and(|d| {
                ["showVal", "showPercent"].iter().any(|k| d.hijo(k).is_some_and(|v| v.activo()))
            })
        };
        let etiq_grupo = etiq(h);
        let mut series = vec![];
        for s in h.todos("ser") {
            if s.hijo("trendline").is_some() {
                g.avisos.push("línea de tendencia no visible".into());
            }
            let sp = s.hijo("spPr");
            let es_linea = matches!(tipo, Tipo::Lineas | Tipo::Dispersion);
            let color = if es_linea {
                sp.and_then(|p| p.ruta(&["ln", "solidFill"]))
                    .and_then(|f| tema.color_dml(f))
                    .or_else(|| color_de(s.ruta(&["marker", "spPr"]), tema))
            } else {
                color_de(sp, tema)
            };
            let cat = s.hijo("cat").map(puntos).unwrap_or_default();
            series.push(Serie {
                nombre: s.hijo("tx").map(nombre).unwrap_or_default(),
                color,
                colores_punto: s
                    .todos("dPt")
                    .filter_map(|d| Some((d.hijo("idx")?.num("val")?, color_de(d.hijo("spPr"), tema)?)))
                    .collect(),
                categorias: cat.into_iter().map(Option::unwrap_or_default).collect(),
                xs: s
                    .hijo("xVal")
                    .map(numeros)
                    .unwrap_or_default()
                    .into_iter()
                    .enumerate()
                    .map(|(i, x)| x.unwrap_or(i as f64 + 1.))
                    .collect(),
                valores: s.hijo("val").or(s.hijo("yVal")).map(numeros).unwrap_or_default(),
                etiquetas: etiq_grupo || etiq(s),
                linea: sp.and_then(|p| p.ruta(&["ln", "noFill"])).is_none(),
                refs: [&["tx", "tx"], &["cat", "xVal"], &["val", "yVal"]].map(|k| {
                    let e = s.hijo(k[0]).or(s.hijo(k[1]))?;
                    let r = e.hijo("strRef").or(e.hijo("numRef"))?;
                    r.hijo("f").map(|f| f.texto.trim().to_string())
                }),
            });
        }
        if series.iter().all(|s| s.valores.is_empty()) {
            g.avisos.push("gráfico sin datos guardados".into());
        }
        if let Tipo::Circular { .. } = &mut tipo {
            series.truncate(1);
        }
        g.grupos.push(Grupo { tipo, apilado, series });
    }
    g.avisos.sort();
    g.avisos.dedup();
    g
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn barras() {
        let x = r#"<c:chartSpace><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Gastos</a:t></a:r></a:p></c:rich></c:tx></c:title>
        <c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="stacked"/><c:ser><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Luz</c:v></c:pt></c:strCache></c:strRef></c:tx>
        <c:spPr><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></c:spPr>
        <c:cat><c:strRef><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Ene</c:v></c:pt><c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>
        <c:val><c:numRef><c:numCache><c:formatCode>0.0</c:formatCode><c:ptCount val="2"/><c:pt idx="1"><c:v>4.5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart>
        <c:valAx><c:scaling><c:max val="10"/></c:scaling></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/></c:legend></c:chart></c:chartSpace>"#;
        let g = leer(&Nodo::leer(x.as_bytes()).unwrap(), &Tema::default());
        assert_eq!(g.titulo.as_deref(), Some("Gastos"));
        assert_eq!((g.leyenda, g.max), (Some(Pos::Abajo), Some(10.)));
        let gr = &g.grupos[0];
        assert_eq!((gr.tipo, gr.apilado), (Tipo::Barras { horizontal: false }, Apilado::Si));
        let s = &gr.series[0];
        assert_eq!((s.nombre.as_str(), s.color), ("Luz", Some(0xED7D31)));
        assert_eq!((&s.categorias[..], &s.valores[..]), (&["Ene".to_string(), "Feb".into()][..], &[None, Some(4.5)][..]));
    }
}
