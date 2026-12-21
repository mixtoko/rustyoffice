//! Reading DrawingML charts from the data stored in the file.
use crate::format::Format;
use crate::theme::{Color, Theme};
use crate::xml::Node;

const MAX_POINTS: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Bars { horizontal: bool },
    Lines,
    Area,
    Circular { stub: bool },
    Dispersion,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Grouping {
    No,
    Yes,
    Pct,
}
#[derive(Debug, Clone, Default)]
pub struct Series {
    pub name: String,
    pub color: Option<Color>,
    pub point_colors: Vec<(usize, Color)>,
    pub categories: Vec<String>,
    pub xs: Vec<f64>,
    pub values: Vec<Option<f64>>,
    pub labels: bool,
    pub line: bool,
    /// Cells the name, categories and values come from.
    pub refs: [Option<String>; 3],
}
#[derive(Debug, Clone)]
pub struct Group {
    pub kind: Kind,
    pub grouping: Grouping,
    pub series: Vec<Series>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pos {
    Right,
    Left,
    Top,
    Bottom,
}
#[derive(Debug, Clone, Default)]
pub struct Chart {
    pub title: Option<String>,
    /// The title was removed: the name of a single series is not used instead.
    pub no_title: bool,
    pub groups: Vec<Group>,
    pub legend: Option<Pos>,
    pub cat_title: Option<String>,
    pub val_title: Option<String>,
    pub val_format: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub colors: Vec<Color>,
    pub warnings: Vec<String>,
    /// Does not paint its white background.
    pub transparent: bool,
    /// Text colour, if one was chosen.
    pub text: Option<Color>,
    /// Text size, in points.
    pub size: Option<f32>,
}

pub fn dml_text(n: &Node) -> String {
    let mut paragraphs = Vec::new();
    n.walk(&mut |x| {
        if x.is("p") {
            let mut s = String::new();
            x.walk(&mut |t| {
                if t.is("t") {
                    s.push_str(&t.text);
                } else if t.is("br") {
                    s.push('\n');
                }
            });
            paragraphs.push(s);
        }
    });
    paragraphs.join("\n")
}

/// Literal name or the one cached for the cell it refers to.
fn name(t: &Node) -> String {
    match t.child("v") {
        Some(v) => v.text.to_string(),
        None => points(t).into_iter().flatten().collect::<Vec<_>>().join(" "),
    }
}

fn title(n: Option<&Node>) -> Option<String> {
    let t = n?.child("tx")?;
    let s = if t.child("rich").is_some() {
        dml_text(t)
    } else {
        name(t)
    };
    (!s.trim().is_empty()).then(|| s.trim().to_string())
}

/// Texts stored for a reference (or written as literals), by position.
pub fn points(n: &Node) -> Vec<Option<String>> {
    let Some(c) = ["strCache", "numCache", "strLit", "numLit", "multiLvlStrCache"].iter().find_map(|x| n.find(x))
    else {
        return vec![];
    };
    let total = c.child("ptCount").and_then(|p| p.num::<usize>("val")).unwrap_or(0).min(MAX_POINTS);
    let mut v = vec![None; total];
    let format = c.child("formatCode").map(|f| Format::parse(&f.text));
    let origin = c.child("lvl").unwrap_or(c);
    for p in origin.all_items("pt") {
        let Some(i) = p.num::<usize>("idx").filter(|i| *i < MAX_POINTS) else { continue };
        if i >= v.len() {
            v.resize(i + 1, None);
        }
        let t = p.child("v").map(|x| x.text.clone()).unwrap_or_default();
        v[i] = Some(match (&format, t.parse::<f64>()) {
            (Some(f), Ok(n)) => f.number(n, false).text,
            _ => t,
        });
    }
    v
}

/// Numbers stored for a reference (or written as literals), by position.
pub fn numbers(n: &Node) -> Vec<Option<f64>> {
    let Some(c) = n.find("numCache").or_else(|| n.find("numLit")) else { return vec![] };
    let total = c.child("ptCount").and_then(|p| p.num::<usize>("val")).unwrap_or(0).min(MAX_POINTS);
    let mut v = vec![None; total];
    for p in c.all_items("pt") {
        let Some(i) = p.num::<usize>("idx").filter(|i| *i < MAX_POINTS) else { continue };
        if i >= v.len() {
            v.resize(i + 1, None);
        }
        v[i] = p.child("v").and_then(|x| x.text.trim().parse::<f64>().ok()).filter(|x| x.is_finite());
    }
    v
}

fn color_of(sp: Option<&Node>, t: &Theme) -> Option<Color> {
    let sp = sp?;
    sp.child("solidFill")
        .and_then(|f| t.color_dml(f))
        .or_else(|| sp.path(&["gradFill", "gsLst", "gs"]).and_then(|f| t.color_dml(f)))
        .or_else(|| sp.path(&["ln", "solidFill"]).and_then(|f| t.color_dml(f)))
}

pub fn read(n: &Node, theme: &Theme) -> Chart {
    let mut g = Chart { colors: theme.colors[4..10].to_vec(), ..Default::default() };
    g.transparent = n.child("spPr").is_some_and(|s| s.child("noFill").is_some());
    if let Some(r) = n.child("txPr").and_then(|t| t.find("defRPr")) {
        g.text = r.child("solidFill").and_then(|f| theme.color_dml(f));
        g.size = r.num::<f32>("sz").filter(|s| s.is_finite()).map(|s| (s / 100.).clamp(4., 60.));
    }
    let Some(c) = n.child("chart") else {
        g.warnings.push("gráfico de un tipo no compatible".into());
        return g;
    };
    g.title = title(c.child("title"));
    g.no_title = c.child("title").is_none() && c.child("autoTitleDeleted").is_some_and(Node::active);
    g.legend = c.child("legend").map(|l| match l.child("legendPos").and_then(|p| p.attr("val")) {
        Some("l") => Pos::Left,
        Some("t") => Pos::Top,
        Some("b") => Pos::Bottom,
        _ => Pos::Right,
    });
    let Some(area) = c.child("plotArea") else { return g };
    let mut val_axes = 0;
    for h in &area.children {
        let val = |k: &str| h.child(k).and_then(|x| x.attr("val"));
        let mut kind = match &*h.name {
            "barChart" | "bar3DChart" => Kind::Bars { horizontal: val("barDir") == Some("bar") },
            "lineChart" | "line3DChart" | "radarChart" | "stockChart" => Kind::Lines,
            "areaChart" | "area3DChart" => Kind::Area,
            "pieChart" | "pie3DChart" | "ofPieChart" => Kind::Circular { stub: false },
            "doughnutChart" => Kind::Circular { stub: true },
            "scatterChart" | "bubbleChart" => Kind::Dispersion,
            "catAx" | "dateAx" => {
                g.cat_title = g.cat_title.take().or(title(h.child("title")));
                continue;
            }
            "valAx" => {
                val_axes += 1;
                let dispersion = g.groups.iter().any(|x| x.kind == Kind::Dispersion);
                if dispersion && val_axes == 1 {
                    g.cat_title = title(h.child("title"));
                } else if val_axes == 1 || dispersion && val_axes == 2 {
                    g.val_title = title(h.child("title"));
                    g.val_format = h.child("numFmt").and_then(|f| f.attr("formatCode")).map(Into::into);
                    let lim = |k| h.path(&["scaling", k]).and_then(|x| x.num::<f64>("val")).filter(|x| x.is_finite());
                    g.min = lim("min");
                    g.max = lim("max");
                } else {
                    g.warnings.push("eje secundario de gráfico no visible".into());
                }
                continue;
            }
            x if x.ends_with("Chart") => {
                g.warnings.push("gráfico de un tipo no compatible".into());
                continue;
            }
            _ => continue,
        };
        if h.name.contains("3D") {
            g.warnings.push("gráfico 3D mostrado en plano".into());
        }
        if matches!(&*h.name, "radarChart" | "stockChart" | "bubbleChart" | "ofPieChart") {
            g.warnings.push("gráfico mostrado con un tipo parecido".into());
        }
        let grouping = match val("grouping") {
            Some("stacked") => Grouping::Yes,
            Some("percentStacked") => Grouping::Pct,
            _ => Grouping::No,
        };
        let label_texts = |x: &Node| {
            x.child("dLbls").is_some_and(|d| {
                ["showVal", "showPercent"].iter().any(|k| d.child(k).is_some_and(|v| v.active()))
            })
        };
        let group_labels = label_texts(h);
        let mut series = vec![];
        for s in h.all_items("ser") {
            if s.child("trendline").is_some() {
                g.warnings.push("línea de tendencia no visible".into());
            }
            let sp = s.child("spPr");
            let is_line = matches!(kind, Kind::Lines | Kind::Dispersion);
            let color = if is_line {
                sp.and_then(|p| p.path(&["ln", "solidFill"]))
                    .and_then(|f| theme.color_dml(f))
                    .or_else(|| color_of(s.path(&["marker", "spPr"]), theme))
                    .or_else(|| color_of(sp, theme))
            } else {
                color_of(sp, theme)
            };
            let cat = s.child("cat").map(points).unwrap_or_default();
            series.push(Series {
                name: s.child("tx").map(name).unwrap_or_default(),
                color,
                point_colors: s
                    .all_items("dPt")
                    .filter_map(|d| Some((d.child("idx")?.num("val")?, color_of(d.child("spPr"), theme)?)))
                    .collect(),
                categories: cat.into_iter().map(Option::unwrap_or_default).collect(),
                xs: s
                    .child("xVal")
                    .map(numbers)
                    .unwrap_or_default()
                    .into_iter()
                    .enumerate()
                    .map(|(i, x)| x.unwrap_or(i as f64 + 1.))
                    .collect(),
                values: s.child("val").or(s.child("yVal")).map(numbers).unwrap_or_default(),
                labels: group_labels || label_texts(s),
                line: sp.and_then(|p| p.path(&["ln", "noFill"])).is_none(),
                refs: [&["tx", "tx"], &["cat", "xVal"], &["val", "yVal"]].map(|k| {
                    let e = s.child(k[0]).or(s.child(k[1]))?;
                    let r = e.child("strRef").or(e.child("numRef"))?;
                    r.child("f").map(|f| f.text.trim().to_string())
                }),
            });
        }
        if series.iter().all(|s| s.values.is_empty()) {
            g.warnings.push("gráfico sin datos guardados".into());
        }
        if let Kind::Circular { .. } = &mut kind {
            series.truncate(1);
        }
        g.groups.push(Group { kind, grouping, series });
    }
    g.warnings.sort();
    g.warnings.dedup();
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bars() {
        let x = r#"<c:chartSpace><c:chart><c:title><c:tx><c:rich><a:p><a:r><a:t>Gastos</a:t></a:r></a:p></c:rich></c:tx></c:title>
        <c:plotArea><c:barChart><c:barDir val="col"/><c:grouping val="stacked"/><c:ser><c:tx><c:strRef><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Luz</c:v></c:pt></c:strCache></c:strRef></c:tx>
        <c:spPr><a:solidFill><a:schemeClr val="accent2"/></a:solidFill></c:spPr>
        <c:cat><c:strRef><c:strCache><c:ptCount val="2"/><c:pt idx="0"><c:v>Ene</c:v></c:pt><c:pt idx="1"><c:v>Feb</c:v></c:pt></c:strCache></c:strRef></c:cat>
        <c:val><c:numRef><c:numCache><c:formatCode>0.0</c:formatCode><c:ptCount val="2"/><c:pt idx="1"><c:v>4.5</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser></c:barChart>
        <c:valAx><c:scaling><c:max val="10"/></c:scaling></c:valAx></c:plotArea><c:legend><c:legendPos val="b"/></c:legend></c:chart></c:chartSpace>"#;
        let g = read(&Node::read(x.as_bytes()).unwrap(), &Theme::default());
        assert_eq!(g.title.as_deref(), Some("Gastos"));
        assert_eq!((g.legend, g.max), (Some(Pos::Bottom), Some(10.)));
        let gr = &g.groups[0];
        assert_eq!((gr.kind, gr.grouping), (Kind::Bars { horizontal: false }, Grouping::Yes));
        let s = &gr.series[0];
        assert_eq!((s.name.as_str(), s.color), ("Luz", Some(0xED7D31)));
        assert_eq!((&s.categories[..], &s.values[..]), (&["Ene".to_string(), "Feb".into()][..], &[None, Some(4.5)][..]));
    }
}
