//! Charts from ODF to DrawingML and back.
use super::*;
use ooxml::chart::{read as engine, Chart, Grouping, Kind as T, Pos};
use ooxml::theme::Theme;
use ooxml::Package;

const C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

/// A chart part, as Office writes it.
fn part(body: &str) -> Node {
    let x = format!("<c:chartSpace xmlns:c=\"{C}\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:chart>{body}</c:chart></c:chartSpace>");
    Node::read(x.as_bytes()).unwrap()
}
fn strings(tag: &str, f: &str, v: &[&str]) -> String {
    let p: String = v.iter().enumerate().map(|(i, t)| format!("<c:pt idx=\"{i}\"><c:v>{t}</c:v></c:pt>")).collect();
    format!("<c:{tag}><c:strRef><c:f>{f}</c:f><c:strCache><c:ptCount val=\"{}\"/>{p}</c:strCache></c:strRef></c:{tag}>", v.len())
}
fn numbers(tag: &str, f: &str, v: &[f64]) -> String {
    let p: String = v.iter().enumerate().filter(|v| !v.1.is_nan()).map(|(i, t)| format!("<c:pt idx=\"{i}\"><c:v>{t}</c:v></c:pt>")).collect();
    format!("<c:{tag}><c:numRef><c:f>{f}</c:f><c:numCache><c:ptCount val=\"{}\"/>{p}</c:numCache></c:numRef></c:{tag}>", v.len())
}
fn ser(i: usize, extra: &str) -> String {
    let c = ["B", "C", "D", "E"][i];
    let v = [[10., 20., f64::NAN, 32.], [7., 9., 8., 12.], [3.5, 11., 7., 20.], [1., 2., 3., 4.]][i];
    format!(
        "<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>{}<c:spPr><a:solidFill><a:srgbClr val=\"11223{i}\"/></a:solidFill></c:spPr>{extra}{}{}</c:ser>",
        strings("tx", &format!("'Datos 1'!${c}$1"), &[["Ventas", "Gastos", "Resto", "Otro"][i]]),
        strings("cat", "'Datos 1'!$A$2:$A$5", &["Ene", "Feb", "Mar &amp; co", "Abr"]),
        numbers("val", &format!("'Datos 1'!${c}$2:${c}$5"), &v)
    )
}
fn axes(extra: &str) -> String {
    format!("<c:catAx><c:axId val=\"1\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:title><c:tx><c:rich><a:p><a:r><a:t>Meses</a:t></a:r></a:p></c:rich></c:tx></c:title><c:crossAx val=\"2\"/></c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling><c:orientation val=\"minMax\"/><c:max val=\"40\"/><c:min val=\"-5\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines/><c:numFmt formatCode=\"0.00\" sourceLinked=\"0\"/><c:crossAx val=\"1\"/><c:majorUnit val=\"5\"/></c:valAx>{extra}")
}
const AX: &str = "<c:axId val=\"1\"/><c:axId val=\"2\"/>";

fn there(p: &Node, data: Data) -> Node {
    let o = from_ooxml(p, &Theme::default(), data, (400., 300.)).expect("a chart");
    Node::read(o.xml.as_bytes()).unwrap()
}
/// There and back.
fn round(p: &Node, data: Data) -> (Node, Chart) {
    let x = to_ooxml(&there(p, data), data).expect("a chart").xml;
    let n = Node::read(x.as_bytes()).unwrap();
    let g = engine(&n, &Theme::default());
    (n, g)
}
const SHEET: Data = Data::Sheets("Datos 1");

#[test]
fn columns_keep_everything() {
    let body = format!(
        "<c:title><c:tx><c:rich><a:p><a:r><a:t>Año &lt;1&gt;</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{}{}<c:gapWidth val=\"80\"/><c:overlap val=\"-10\"/>{AX}</c:barChart>{}</c:plotArea><c:legend><c:legendPos val=\"b\"/></c:legend>",
        ser(0, "<c:dLbls><c:dLblPos val=\"outEnd\"/><c:showVal val=\"1\"/></c:dLbls>"),
        ser(1, "<c:dPt><c:idx val=\"2\"/><c:spPr><a:solidFill><a:srgbClr val=\"ABCDEF\"/></a:solidFill></c:spPr></c:dPt>"),
        axes("")
    );
    let p = part(&body);
    let (n, g) = round(&p, SHEET);
    let original = engine(&p, &Theme::default());
    assert_eq!(g.title.as_deref(), Some("Año <1>"));
    assert_eq!((g.x.title.as_deref(), g.legend, g.y.min, g.y.max), (Some("Meses"), Some(Pos::Bottom), Some(-5.), Some(40.)));
    assert_eq!(g.y.format.as_deref(), Some("0.00"));
    assert!(g.warnings.is_empty(), "{:?}", g.warnings);
    for (a, b) in original.groups[0].series.iter().zip(&g.groups[0].series) {
        assert_eq!((&a.name, a.color, &a.categories, &a.values, &a.labels, &a.point_colors), (&b.name, b.color, &b.categories, &b.values, &ooxml::chart::Labels { font: Default::default(), ..b.labels.clone() }, &b.point_colors));
        // Always absolute, and only once the sheet.
        assert_eq!(a.refs, b.refs);
    }
    for (k, v) in [("gapWidth", "80"), ("overlap", "-10"), ("dLblPos", "outEnd"), ("majorUnit", "5")] {
        assert_eq!(n.find(k).and_then(|x| x.attr("val")), Some(v), "{k}");
    }
}

/// What ODF has no word for goes with it and comes back, if it is still what it may be.
#[test]
fn what_odf_does_not_say_of_axes_bubbles_and_errors() {
    let more = |p: Node| {
        let o = there(&p, SHEET);
        let x = to_ooxml(&o, SHEET).unwrap().xml;
        x
    };
    let axis = |more: &str, scaling: &str| format!("<c:catAx><c:axId val=\"1\"/><c:scaling/><c:crossAx val=\"2\"/>{more}</c:catAx><c:valAx><c:axId val=\"2\"/><c:scaling>{scaling}</c:scaling><c:crossAx val=\"1\"/></c:valAx>");
    let bars = |s: &str, a: String| part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{s}{AX}</c:barChart>{a}</c:plotArea>"));
    let said = "<c:auto val=\"0\"/><c:lblAlgn val=\"l\"/><c:lblOffset val=\"250\"/><c:tickLblSkip val=\"2\"/><c:tickMarkSkip val=\"3\"/><c:noMultiLvlLbl val=\"1\"/>";
    let x = more(bars(&ser(0, ""), axis(said, "<c:logBase val=\"2\"/>")));
    assert!(x.contains(said) && x.contains("<c:logBase val=\"2\"/>"), "{x}");
    // And what cannot be is what is usual.
    let x = more(bars(&ser(0, ""), axis("<c:lblAlgn val=\"x\"/><c:lblOffset val=\"1e2\"/><c:tickLblSkip val=\"0\"/>", "<c:logBase val=\"1\"/>")));
    assert!(x.contains("<c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/>") && x.contains("<c:logBase val=\"10\"/>"), "{x}");
    let errors = "<c:errBars><c:errBarType val=\"both\"/><c:errValType val=\"stdDev\"/><c:noEndCap val=\"1\"/><c:val val=\"1.5\"/></c:errBars>";
    let x = more(bars(&ser(0, errors), axis("", "")));
    assert!(x.contains("<c:noEndCap val=\"1\"/><c:val val=\"1.5\"/>"), "{x}");
    let size = "<c:bubbleScale val=\"55\"/><c:showNegBubbles val=\"1\"/><c:sizeRepresents val=\"w\"/>";
    let numbers = |k: &str, c: &str| format!("<c:{k}><c:numRef><c:f>H!${c}$2:${c}$3</c:f><c:numCache><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>2</c:v></c:pt></c:numCache></c:numRef></c:{k}>");
    let x = more(part(&format!("<c:plotArea><c:bubbleChart><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{}{}{}</c:ser>{size}{AX}</c:bubbleChart>{}</c:plotArea>", numbers("xVal", "A"), numbers("yVal", "B"), numbers("bubbleSize", "C"), axes(""))));
    assert!(x.contains(size), "{x}");
}
/// ODF tells the format of the percentages from that of the values.
#[test]
fn the_format_of_the_percentages() {
    let round = |shown: &str, code: &str| {
        let labels = format!("<c:dLbls><c:numFmt formatCode=\"{code}\" sourceLinked=\"0\"/>{shown}</c:dLbls>");
        let p = part(&format!("<c:plotArea><c:pieChart>{}</c:pieChart></c:plotArea>", ser(0, &labels)));
        let o = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
        let x = to_ooxml(&Node::read(o.as_bytes()).unwrap(), SHEET).unwrap().xml;
        (o.contains("style:percentage-data-style-name="), x.contains(&format!("<c:numFmt formatCode=\"{code}\" sourceLinked=\"0\"/>")), o)
    };
    let (value, percent) = ("<c:showVal val=\"1\"/>", "<c:showPercent val=\"1\"/>");
    for (shown, code, apart) in [(percent.to_string(), "0.0%", true), (value.to_string(), "0.00", false), (format!("{value}{percent}"), "0.0%", true), (format!("{value}{percent}"), "0.00", false)] {
        let (a, b, _) = round(&shown, code);
        assert_eq!((a, b), (apart, true), "{shown} {code}");
    }
    // As it was written before, and a format of values, which is not that of the percentages.
    let o = round(percent, "0.0%").2.replace("percentage-data-style-name", "data-style-name");
    assert!(to_ooxml(&Node::read(o.as_bytes()).unwrap(), SHEET).unwrap().xml.contains("formatCode=\"0.0%\""));
    let o = round(value, "0.00").2.replace("data-label-number=\"value\"", "data-label-number=\"percentage\"");
    assert!(!to_ooxml(&Node::read(o.as_bytes()).unwrap(), SHEET).unwrap().xml.contains("formatCode=\"0.00\""));
}
/// Other programs, as those that make a workbook with a script, write only where the values are.
#[test]
fn the_points_of_a_chart_without_its_values() {
    let own = "<c:dPt><c:idx val=\"1\"/><c:explosion val=\"30\"/></c:dPt><c:dLbls><c:dLbl><c:idx val=\"2\"/><c:showVal val=\"1\"/></c:dLbl><c:showVal val=\"0\"/></c:dLbls>";
    let p = part(&format!("<c:plotArea><c:pieChart><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{own}<c:val><c:numRef><c:f>H!$B$2:$B$5</c:f></c:numRef></c:val></c:ser></c:pieChart></c:plotArea>"));
    let x = to_ooxml(&there(&p, SHEET), SHEET).unwrap().xml;
    assert!(x.contains("<c:explosion val=\"30\"/>") && x.contains("<c:dLbl><c:idx val=\"2\"/>"), "{x}");
}

#[test]
fn kinds_and_stacking() {
    for (kind, grouping, t, s) in [
        ("<c:barChart><c:barDir val=\"bar\"/>", "stacked", T::Bars { horizontal: true }, Grouping::Yes),
        ("<c:barChart><c:barDir val=\"col\"/>", "percentStacked", T::Bars { horizontal: false }, Grouping::Pct),
        ("<c:lineChart>", "standard", T::Lines, Grouping::No),
        ("<c:areaChart>", "stacked", T::Area, Grouping::Yes),
    ] {
        let end = kind[1..].split('>').next().unwrap();
        let p = part(&format!("<c:autoTitleDeleted val=\"1\"/><c:plotArea>{kind}<c:grouping val=\"{grouping}\"/>{}{}{AX}</{end}>{}</c:plotArea>", ser(0, ""), ser(1, ""), axes("")));
        for data in [SHEET, Data::Own] {
            let (_, g) = round(&p, data);
            assert_eq!((g.groups.len(), g.groups[0].kind, g.groups[0].grouping, g.groups[0].series.len()), (1, t, s, 2));
            assert!(g.no_title && g.legend.is_none());
        }
    }
    for (kind, stub) in [("pieChart", false), ("doughnutChart", true)] {
        let p = part(&format!("<c:plotArea><c:{kind}><c:varyColors val=\"1\"/>{}<c:firstSliceAng val=\"30\"/><c:holeSize val=\"70\"/></c:{kind}></c:plotArea>", ser(1, "<c:explosion val=\"10\"/>")));
        let (n, g) = round(&p, SHEET);
        assert_eq!(g.groups[0].kind, T::Circular { stub });
        // The name of the only series was the title.
        assert_eq!(g.title.as_deref(), Some("Gastos"));
        assert_eq!(g.groups[0].series[0].point_colors.len(), 4);
        assert_eq!(n.find("firstSliceAng").and_then(|x| x.attr("val")), Some("30"));
        assert_eq!(n.find("holeSize").and_then(|x| x.attr("val")), stub.then_some("70"));
        assert_eq!(n.find("explosion").and_then(|x| x.attr("val")), Some("10"));
    }
    // LibreOffice's own ones may turn the other way: they are saved as they were.
    // The rings may go inwards too.
    let turns = |x: &str| -> Vec<String> {
        let reversed: Vec<&str> = x.split("<style:style ").filter(|s| s.contains("reverse-direction=\"true\"")).filter_map(|s| s.split('"').nth(1)).collect();
        let mut v = vec![];
        Node::read(x.as_bytes()).unwrap().walk(&mut |n| if n.is("axis") && n.attr("style-name").is_some_and(|s| reversed.contains(&s)) { v.extend(n.attr("dimension").map(String::from)) });
        v
    };
    for kind in ["pieChart", "doughnutChart", "radarChart"] {
        let p = part(&format!("<c:plotArea><c:{kind}>{}{}</c:{kind}></c:plotArea>", ser(0, ""), ser(1, "")));
        let o = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
        let swap = |x: &str| x.replace("reverse-direction=\"true\"", "reverse-direction=\"?\"").replace("reverse-direction=\"false\"", "reverse-direction=\"true\"").replace("reverse-direction=\"?\"", "reverse-direction=\"false\"");
        let mut all = vec![o.clone(), o.replace("reverse-direction=\"true\"", "reverse-direction=\"false\"")];
        if kind == "doughnutChart" {
            all.push(swap(&o));
        }
        for x in all {
            let part = to_ooxml(&Node::read(x.as_bytes()).unwrap(), SHEET).unwrap().xml;
            let back = from_ooxml(&Node::read(part.as_bytes()).unwrap(), &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
            assert_eq!(turns(&x), turns(&back), "{kind}");
        }
        assert_eq!(turns(&o), [if kind == "radarChart" { "x" } else { "y" }]);
    }
    for style in ["filled", "marker"] {
        let p = part(&format!("<c:plotArea><c:radarChart><c:radarStyle val=\"{style}\"/>{}{AX}</c:radarChart>{}</c:plotArea>", ser(0, ""), axes("")));
        let (n, _) = round(&p, SHEET);
        assert_eq!(n.find("radarStyle").and_then(|x| x.attr("val")), Some(style));
        // The net turns the other way in ODF: that is not a reversed axis.
        assert!(n.find("catAx").unwrap().find("orientation").unwrap().attr("val") == Some("minMax"));
    }
}

/// The marks that nobody chose are saved as they are seen: they were others, and smaller, when opened again.
#[test]
fn automatic_marks_are_those_that_are_seen() {
    let p = part(&format!("<c:plotArea><c:lineChart><c:grouping val=\"standard\"/>{}{}{}<c:marker val=\"1\"/>{AX}</c:lineChart>{}</c:plotArea>", ser(0, ""), ser(1, ""), ser(2, ""), axes("")));
    let (_, g) = round(&p, SHEET);
    // Where each corner is from the first one.
    let draw = |c: &Chart| -> Vec<Vec<(i32, i32)>> {
        let o = render::charts::draw(c, 0., 0., 400., 300., &mut render::Fonts::default());
        o.iter().filter_map(|c| if let render::Command::Polygon { points, .. } = c { Some(points.iter().map(|p| (((p.0 - points[0].0) * 4.).round() as i32, ((p.1 - points[0].1) * 4.).round() as i32)).collect()) } else { None }).collect()
    };
    let (was, is) = (draw(&engine(&p, &Theme::default())), draw(&g));
    assert!(was.len() > 5 && was == is, "{was:?}\n{is:?}");
}

/// Labels over a slice are seen in the colour that is read there unless they say theirs. That of the
/// whole chart was saved as if it were theirs, and grey over blue was what came back.
#[test]
fn labels_without_a_colour_still_have_none() {
    let grey = "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"900\"><a:solidFill><a:srgbClr val=\"595959\"/></a:solidFill></a:defRPr></a:pPr></a:p></c:txPr>";
    let on = "<c:showVal val=\"1\"/>";
    let of = |own: &str| {
        let s = ser(0, &format!("<c:dLbls><c:dLbl><c:idx val=\"1\"/>{own}<c:showVal val=\"1\"/><c:showCatName val=\"1\"/></c:dLbl>{own}{on}</c:dLbls>"));
        let mut p = part(&format!("<c:plotArea><c:doughnutChart>{s}</c:doughnutChart></c:plotArea>"));
        p.children.extend(Node::read(format!("<c:x xmlns:c=\"{C}\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{grey}</c:x>").as_bytes()).unwrap().children);
        let odf = there(&p, SHEET);
        let (_, g) = round(&p, SHEET);
        let s = &g.groups[0].series[0];
        let mut written = 0;
        odf.walk(&mut |n| written += n.attr("ro:unsaid").is_some_and(|u| u == "color") as usize);
        (s.labels.font.color, s.point_labels.first().and_then(|l| l.1.as_ref()).map(|l| l.font.color), g.font.color, written)
    };
    assert_eq!(of(""), (None, Some(None), Some(0x59_5959), 2));
    // Chosen, it stays even if it is the same.
    assert_eq!(of(grey), (Some(0x59_5959), Some(Some(0x59_5959)), Some(0x59_5959), 0));
}

#[test]
fn secondary_axis() {
    let second = "<c:valAx><c:axId val=\"4\"/><c:scaling><c:max val=\"99\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"r\"/><c:crossAx val=\"3\"/><c:crosses val=\"max\"/></c:valAx><c:catAx><c:axId val=\"3\"/><c:scaling/><c:delete val=\"1\"/><c:axPos val=\"b\"/><c:crossAx val=\"4\"/></c:catAx>";
    let p = part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{}{AX}</c:barChart><c:lineChart><c:grouping val=\"standard\"/>{}<c:axId val=\"3\"/><c:axId val=\"4\"/></c:lineChart>{}</c:plotArea>", ser(0, ""), ser(2, ""), axes(second)));
    let (n, g) = round(&p, SHEET);
    assert_eq!(g.groups.iter().map(|g| g.kind).collect::<Vec<_>>(), [T::Bars { horizontal: false }, T::Lines]);
    let area = n.path(&["chart", "plotArea"]).unwrap();
    let max: Vec<_> = area.all_items("valAx").map(|a| a.path(&["scaling", "max"]).and_then(|m| m.attr("val"))).collect();
    assert_eq!(max, [Some("40"), Some("99")]);
    let ids = |k: &str| area.child(k).unwrap().all_items("axId").filter_map(|a| a.attr("val")).collect::<Vec<_>>().join(" ");
    assert_ne!(ids("barChart"), ids("lineChart"));
}

#[test]
fn points_and_bubbles() {
    let xy = |i: usize, size: &str| {
        format!("<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>{}{}{}{size}</c:ser>", strings("tx", "'Datos 1'!$C$1", &["Y"]), numbers("xVal", "'Datos 1'!$B$2:$B$4", &[1.5, 2.5, 4.]), numbers("yVal", "'Datos 1'!$C$2:$C$4", &[7., 8., 9.]))
    };
    let two = "<c:valAx><c:axId val=\"1\"/><c:scaling><c:max val=\"6\"/></c:scaling><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:valAx><c:valAx><c:axId val=\"2\"/><c:scaling/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>";
    for data in [SHEET, Data::Own] {
        let p = part(&format!("<c:plotArea><c:scatterChart><c:scatterStyle val=\"lineMarker\"/>{}{}{AX}</c:scatterChart>{two}</c:plotArea>", xy(0, ""), xy(1, "")));
        let (n, g) = round(&p, data);
        for s in &g.groups[0].series {
            assert_eq!((&s.xs[..], &s.values[..]), (&[1.5, 2.5, 4.][..], &[Some(7.), Some(8.), Some(9.)][..]));
        }
        let first = n.path(&["chart", "plotArea", "valAx"]).unwrap();
        assert_eq!(first.path(&["scaling", "max"]).and_then(|m| m.attr("val")), Some("6"));
        let p = part(&format!("<c:plotArea><c:bubbleChart>{}{AX}</c:bubbleChart>{two}</c:plotArea>", xy(0, &numbers("bubbleSize", "'Datos 1'!$D$2:$D$4", &[10., 20., 30.]))));
        let (n, g) = round(&p, data);
        let s = &g.groups[0].series[0];
        assert_eq!((&s.xs[..], &s.values[..], s.name.as_str()), (&[1.5, 2.5, 4.][..], &[Some(7.), Some(8.), Some(9.)][..], "Y"));
        assert_eq!(ooxml::chart::numbers(n.find("bubbleSize").unwrap()), [Some(10.), Some(20.), Some(30.)]);
        // Sizes written in the chart and not in the sheet: the bubbles are still there.
        let literal = "<c:bubbleSize><c:numLit><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt><c:pt idx=\"1\"><c:v>1</c:v></c:pt><c:pt idx=\"2\"><c:v>1</c:v></c:pt></c:numLit></c:bubbleSize>";
        let p = part(&format!("<c:plotArea><c:bubbleChart>{}{AX}</c:bubbleChart>{two}</c:plotArea>", xy(0, literal)));
        let (n, g) = round(&p, data);
        assert_eq!(g.groups[0].series[0].values, [Some(7.), Some(8.), Some(9.)]);
        assert_eq!(ooxml::chart::numbers(n.find("bubbleSize").unwrap()), [Some(1.); 3], "as big as they were");
    }
}

/// The places of the points, or the sizes of the bubbles, whose column was deleted are still those that are seen.
#[test]
fn points_whose_cells_are_gone_stay() {
    let two = "<c:valAx><c:axId val=\"1\"/><c:scaling/><c:axPos val=\"b\"/><c:crossAx val=\"2\"/></c:valAx><c:valAx><c:axId val=\"2\"/><c:scaling/><c:axPos val=\"l\"/><c:crossAx val=\"1\"/></c:valAx>";
    for (xs, sizes) in [("#REF!", "'Datos 1'!$D$2:$D$4"), ("'Datos 1'!$B$2:$B$4", "'Datos 1'!#REF!")] {
        let one = format!("<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{}{}", numbers("xVal", xs, &[1., 3., 2.]), numbers("yVal", "'Datos 1'!$C$2:$C$4", &[7., 8., 9.]));
        let bubbles = format!("<c:plotArea><c:bubbleChart>{one}{}</c:ser>{AX}</c:bubbleChart>{two}</c:plotArea>", numbers("bubbleSize", sizes, &[10., 20., 30.]));
        let points = format!("<c:plotArea><c:scatterChart><c:scatterStyle val=\"lineMarker\"/>{one}</c:ser>{AX}</c:scatterChart>{two}</c:plotArea>");
        for (body, sizes) in [(bubbles, 3), (points, 0)] {
            let (n, g) = round(&part(&body), SHEET);
            let s = &g.groups[0].series[0];
            assert_eq!((&s.xs[..], &s.values[..]), (&[1., 3., 2.][..], &[Some(7.), Some(8.), Some(9.)][..]));
            assert_eq!(n.find("bubbleSize").map(ooxml::chart::numbers).unwrap_or_default(), [Some(10.), Some(20.), Some(30.)][..sizes]);
        }
    }
}

/// LibreOffice does not repeat in each series of bubbles the places that are those of the first.
#[test]
fn bubbles_share_their_places() {
    let one = |i: usize| format!("<c:ser><c:idx val=\"{i}\"/><c:order val=\"{i}\"/>{}{}{}</c:ser>", numbers("xVal", "'Datos 1'!$B$2:$B$4", &[1.5, 2.5, 4.]), numbers("yVal", "'Datos 1'!$C$2:$C$4", &[7., 8., 9.]), numbers("bubbleSize", "'Datos 1'!$D$2:$D$4", &[10., 20., 30.]));
    let p = part(&format!("<c:plotArea><c:bubbleChart>{}{}{AX}</c:bubbleChart>{}</c:plotArea>", one(0), one(1), axes("")));
    let mut x = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    // First without the horizontal ones, which go last, and then without any.
    for _ in 0..2 {
        let at = x.rfind("<chart:domain").unwrap();
        x.replace_range(at..at + x[at..].find("/>").unwrap() + 2, "");
        let g = engine(&Node::read(to_ooxml(&Node::read(x.as_bytes()).unwrap(), SHEET).unwrap().xml.as_bytes()).unwrap(), &Theme::default());
        let s = &g.groups[0].series;
        assert_eq!((s.len(), &s[1].xs[..], &s[1].values[..]), (2, &[1.5, 2.5, 4.][..], &[Some(7.), Some(8.), Some(9.)][..]));
    }
}

/// LibreOffice writes the colour of the line that a wall does not have, and only `draw:stroke` if it has one.
#[test]
fn a_wall_has_a_line_only_if_it_says_so() {
    let p = part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}{AX}</c:barChart>{}</c:plotArea>", ser(0, ""), axes("")));
    let x = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    let at = x.find("<chart:wall").unwrap();
    let end = at + x[at..].find("/>").unwrap() + 2;
    for (says, lined) in [("", false), (" draw:stroke=\"solid\"", true)] {
        let x = format!("{}<chart:wall chart:style-name=\"W\"/>{}", &x[..at], &x[end..]).replacen("</office:automatic-styles>", &format!("<style:style style:name=\"W\" style:family=\"chart\"><style:graphic-properties{says} svg:stroke-color=\"#b3b3b3\" draw:fill=\"none\"/></style:style></office:automatic-styles>"), 1);
        let o = to_ooxml(&Node::read(x.as_bytes()).unwrap(), SHEET).unwrap().xml;
        let look = &o[o.rfind("</c:valAx>").unwrap()..o.find("</c:plotArea>").unwrap()];
        assert_eq!((look.contains("B3B3B3"), look.contains("<a:ln><a:noFill/></a:ln>")), (lined, !lined), "{look}");
    }
}

#[test]
fn own_data_carries_a_workbook() {
    let p = part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}{}{AX}</c:barChart>{}</c:plotArea>", ser(0, ""), ser(1, ""), axes("")));
    let d = there(&p, Data::Own);
    assert_eq!(d.path(&["body", "chart", "chart"]).and_then(|c| c.attr("href")), Some("."));
    let r = to_ooxml(&d, Data::Own).unwrap();
    assert!(r.xml.contains("externalData"));
    let g = engine(&Node::read(r.xml.as_bytes()).unwrap(), &Theme::default());
    assert_eq!(g.groups[0].series[1].refs[2].as_deref(), Some("Sheet1!$C$2:$C$5"));
    // The references point to the same numbers in the workbook that goes inside.
    let mut q = Package::from_bytes(r.book.unwrap()).unwrap();
    let sheet = q.xml("xl/worksheets/sheet1.xml").unwrap();
    let cell = |r: &str| {
        let mut v = vec![];
        fn walk<'a>(n: &'a Node, v: &mut Vec<&'a Node>) {
            v.push(n);
            n.children.iter().for_each(|h| walk(h, v));
        }
        walk(&sheet, &mut v);
        v.into_iter().find(|n| n.is("c") && n.attr("r") == Some(r)).and_then(|c| c.child("v")).map(|v| v.text.clone())
    };
    assert_eq!((cell("C5").as_deref(), cell("B4")), (Some("12"), None));
}

/// A reference that is not a range (a name, another workbook) leaves the chart with its own data.
#[test]
fn unknown_references_keep_the_values() {
    let s = ser(0, "").replace("'Datos 1'!$B$2:$B$5", "[1]!Ventas");
    let p = part(&format!("<c:plotArea><c:lineChart>{s}{AX}</c:lineChart>{}</c:plotArea>", axes("")));
    let o = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap();
    assert!(o.ranges.is_empty() && o.xml.contains("xlink:href=\".\""));
    let g = engine(&Node::read(to_ooxml(&Node::read(o.xml.as_bytes()).unwrap(), SHEET).unwrap().xml.as_bytes()).unwrap(), &Theme::default());
    assert_eq!(g.groups[0].series[0].values, [Some(10.), Some(20.), None, Some(32.)]);
    assert_eq!(g.groups[0].series[0].categories, ["Ene", "Feb", "Mar & co", "Abr"]);
}

#[test]
fn trends_errors_and_formats() {
    let extra = "<c:trendline><c:trendlineType val=\"poly\"/><c:order val=\"3\"/><c:dispRSqr val=\"1\"/><c:dispEq val=\"0\"/></c:trendline><c:errBars><c:errBarType val=\"plus\"/><c:errValType val=\"percentage\"/><c:val val=\"7\"/></c:errBars>";
    let p = part(&format!("<c:plotArea><c:lineChart>{}{AX}</c:lineChart>{}</c:plotArea><c:dispBlanksAs val=\"zero\"/>", ser(0, extra), axes("")));
    let (n, _) = round(&p, SHEET);
    let v = |k: &str| n.find(k).and_then(|x| x.attr("val"));
    assert_eq!((v("trendlineType"), v("dispRSqr"), v("dispEq")), (Some("poly"), Some("1"), Some("0")));
    assert_eq!((v("errBarType"), v("errValType"), v("dispBlanksAs")), (Some("plus"), Some("percentage"), Some("zero")));
    assert_eq!(n.find("errBars").and_then(|e| e.child("val")).and_then(|x| x.attr("val")), Some("7"));
}

/// The cells of its own table have no format: the axis says the one it had from them.
#[test]
fn an_axis_keeps_the_format_of_data_that_travels_with_the_chart() {
    let linked = axes("").replace("sourceLinked=\"0\"", "sourceLinked=\"1\"");
    let p = part(&format!("<c:plotArea><c:lineChart>{}{AX}</c:lineChart>{linked}</c:plotArea>", ser(0, "")));
    for (data, follows) in [(Data::Own, "0"), (SHEET, "1")] {
        let (n, _) = round(&p, data);
        let f = n.find("valAx").and_then(|a| a.child("numFmt")).unwrap();
        assert_eq!((f.attr("formatCode"), f.attr("sourceLinked")), (Some("0.00"), Some(follows)));
    }
}

#[test]
fn addresses_of_objects() {
    let v = ["Object 1/content.xml", "a%20b/content.xml"];
    let exists = |p: &str| v.contains(&p);
    assert_eq!(content_path("./Object 1", exists).as_deref(), Some("Object 1/content.xml"));
    assert_eq!(content_path("Object%201/", exists).as_deref(), Some("Object 1/content.xml"));
    assert_eq!(content_path("./a%20b", exists).as_deref(), Some("a%20b/content.xml"));
    for bad in ["", "../x", "/etc", "http://a/b", "./none"] {
        assert_eq!(content_path(bad, exists), None);
    }
}

/// Huge repetitions and numbers do not take memory nor panic.
#[test]
fn hostile_sizes() {
    let x = r#"<office:document-content xmlns:office="o" xmlns:chart="c" xmlns:table="t" xmlns:text="x" xmlns:style="s"><office:automatic-styles><style:style style:name="a"><style:chart-properties chart:data-label-number="value" chart:pie-offset="4000000000"/><style:graphic-properties/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class="chart:circle"><chart:plot-area><chart:axis chart:dimension="x"><chart:categories table:cell-range-address="local-table.A1:local-table.AMJ1048576"/></chart:axis><chart:series chart:values-cell-range-address="local-table.$B$2:.$ZZ$1048576 local-table.B5:.A1"><chart:data-point chart:style-name="a" chart:repeated="18446744073709551615"/><chart:data-point chart:style-name="a" chart:repeated="18446744073709551615"/></chart:series></chart:plot-area><table:table table:name="local-table"><table:table-row table:number-rows-repeated="4294967295"><table:table-cell table:number-columns-repeated="4294967295" office:value="NaN"/><table:table-cell table:number-columns-repeated="900" office:value="1e308"/></table:table-row></table:table></chart:chart></office:chart></office:body></office:document-content>"#;
    let n = Node::read(x.as_bytes()).unwrap();
    for data in [SHEET, Data::Own] {
        let r = to_ooxml(&n, data).unwrap();
        assert!(r.xml.len() < 40 << 20);
        let p = Node::read(r.xml.as_bytes()).unwrap();
        from_ooxml(&p, &Theme::default(), data, (1e300, f64::NAN)).unwrap();
    }
}

/// `content.xml` of an object with its own data, and what must be read from it once converted.
pub(crate) fn sample_object() -> String {
    from_ooxml(&part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}{}{AX}</c:barChart>{}</c:plotArea>", ser(0, ""), ser(1, ""), axes(""))), &Theme::default(), Data::Own, (283., 170.)).unwrap().xml
}
pub(crate) fn check_sample(g: &Chart) {
    let s = &g.groups[0].series;
    assert_eq!((g.groups[0].kind, s.len(), s[1].name.as_str(), s[1].color), (T::Bars { horizontal: false }, 2, "Gastos", Some(0x112231)));
    assert_eq!((&s[0].values[..], s[0].categories[2].as_str()), (&[Some(10.), Some(20.), None, Some(32.)][..], "Mar & co"));
}

/// Whether a line begins on the axis or half a category after it.
#[test]
fn lines_begin_where_they_did() {
    for (between, origin) in [("between", "0.5"), ("midCat", "0")] {
        let axes = axes("").replace("<c:crossAx val=\"1\"/>", &format!("<c:crossAx val=\"1\"/><c:crossBetween val=\"{between}\"/>"));
        let p = part(&format!("<c:plotArea><c:lineChart><c:grouping val=\"standard\"/>{}{AX}</c:lineChart>{axes}</c:plotArea>", ser(0, "")));
        let o = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
        assert!(o.contains(&format!("loext:major-origin=\"{origin}\"")), "{o}");
        assert_eq!(round(&p, SHEET).0.find("crossBetween").and_then(|x| x.attr("val")), Some(between));
        // LibreOffice begins on the axis if it does not say.
        let bare = o.replace(&format!(" loext:major-origin=\"{origin}\""), "");
        assert!(to_ooxml(&Node::read(bare.as_bytes()).unwrap(), SHEET).unwrap().xml.contains("<c:crossBetween val=\"midCat\"/>"));
    }
}

/// An axis without a line keeps its labels, which LibreOffice hides with the axis.
#[test]
fn an_axis_without_a_line_keeps_its_labels() {
    let axes = axes("").replace("<c:crossAx val=\"2\"/>", "<c:spPr><a:ln><a:noFill/></a:ln></c:spPr><c:crossAx val=\"2\"/>");
    let p = part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{}{AX}</c:barChart>{axes}</c:plotArea>", ser(0, "")));
    let o = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    assert!(!o.contains("chart:visible=\"false\"") && o.contains("draw:stroke=\"none\""), "{o}");
    let n = round(&p, SHEET).0;
    let x = n.find("catAx").unwrap();
    assert!(x.path(&["spPr", "ln", "noFill"]).is_some());
    assert_eq!((x.child("delete").and_then(|d| d.attr("val")), x.child("tickLblPos").and_then(|d| d.attr("val"))), (Some("0"), Some("nextTo")));
}

/// The format of the text of a title, which LibreOffice writes in a piece of it.
#[test]
fn the_font_of_a_title_survives() {
    let p = part(&format!("<c:title><c:tx><c:rich><a:p><a:r><a:t>Sales</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>{}{AX}</c:barChart>{}</c:plotArea>", ser(0, ""), axes("")));
    let o = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    let o = o.replace(" ro:font-size=\"auto\"", "").replace("<text:p>Sales</text:p>", "<text:p><text:span text:style-name=\"T1\">Sales</text:span></text:p>").replacen("</office:automatic-styles>", "<style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-family=\"Carlito\" fo:font-weight=\"bold\" fo:color=\"#404040\"/></style:style></office:automatic-styles>", 1);
    let n = Node::read(to_ooxml(&Node::read(o.as_bytes()).unwrap(), SHEET).unwrap().xml.as_bytes()).unwrap();
    let r = n.find("title").and_then(|t| t.find("r")).and_then(|r| r.child("rPr")).unwrap();
    assert_eq!((r.attr("b"), r.find("latin").and_then(|l| l.attr("typeface")), r.find("srgbClr").and_then(|c| c.attr("val"))), (Some("1"), Some("Carlito"), Some("404040")), "{o}");
    assert!(r.attr("sz").is_some());
}

/// Each text keeps its letters both ways; a title that does not say it is bold, as Office draws it.
#[test]
fn letters_go_both_ways() {
    use ooxml::chart::Font;
    let part = |g: &ooxml::chart::Chart| Node::read(ooxml::chart::write::write(g, None).as_bytes()).unwrap();
    let theme = Theme::default();
    let mut g = ooxml::chart::preset::sample(ooxml::chart::preset::COLUMNS, &["A", "B", "C"], &["1", "2", "3", "4"], &theme);
    let font = |i: u32| Font { name: Some(format!("F{i} & Co")), size: Some(10.5 + i as f32), bold: Some(i % 2 == 0), italic: Some(true), color: Some(i) };
    g.title = Some("T".into());
    (g.legend, g.x.title, g.y.title) = (Some(Pos::Bottom), Some("X".into()), Some("Y".into()));
    (g.title_font, g.legend_font, g.x.title_font, g.x.font, g.y.font) = (font(1), font(2), font(3), font(4), font(5));
    for s in g.series_mut() {
        s.labels.value = true;
        s.labels.font = font(6);
    }
    let there_and_back = |g: &ooxml::chart::Chart| {
        let o = from_ooxml(&part(g), &theme, Data::Own, (400., 300.)).unwrap();
        engine(&Node::read(to_ooxml(&Node::read(o.xml.as_bytes()).unwrap(), Data::Own).unwrap().xml.as_bytes()).unwrap(), &theme)
    };
    let h = there_and_back(&g);
    let all = |g: &ooxml::chart::Chart| [&g.title_font, &g.legend_font, &g.x.title_font, &g.x.font, &g.y.font, &g.series().next().unwrap().labels.font].map(Font::clone);
    assert_eq!(all(&h), all(&g));
    assert_eq!((h.y.title_font.bold, h.y.title_font.size), (Some(true), None));
    // What the whole chart says is for all, and more in the title.
    g.font = Font { size: Some(20.), bold: Some(false), ..Default::default() };
    g.title_font = Font::default();
    let h = there_and_back(&g);
    assert_eq!((h.title_font.size, h.title_font.bold, h.y.title_font.size, h.legend_font.size), (Some(24.), Some(false), Some(20.), Some(12.5)));
    // A title of ODF that does not say it is not bold.
    let o = from_ooxml(&part(&g), &theme, Data::Own, (400., 300.)).unwrap().xml.replace(" fo:font-weight=\"normal\"", "");
    let n = to_ooxml(&Node::read(o.as_bytes()).unwrap(), Data::Own).unwrap().xml;
    assert_eq!(engine(&Node::read(n.as_bytes()).unwrap(), &theme).title_font.bold, Some(false));
}

/// The `styles.xml` of an object, with something that a chart part does not have.
pub(crate) const SAMPLE_STYLES: &str = "<office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\"><office:styles><draw:marker draw:name=\"A &amp; B\"/></office:styles></office:document-styles>";

fn kept(object: &str, styles: &str, data: Data) -> String {
    let mut p = to_ooxml(&Node::read(object.as_bytes()).unwrap(), data).unwrap().xml;
    let was = whole::Original::at(object.as_bytes(), "O/content.xml", &mut |n, most| {
        assert_eq!(n, "O/styles.xml");
        Some(styles.bytes().take(most).collect())
    });
    if let Some(w) = was {
        whole::keep(&mut p, &w, data);
    }
    p
}
fn given(part: &str, data: Data) -> Object {
    let n = Node::read(part.as_bytes()).unwrap();
    whole::give_back(&n, data, from_ooxml(&n, &Theme::default(), data, (100., 100.)).unwrap())
}
/// What only LibreOffice has of a chart is there again if nobody changed it.
#[test]
fn a_chart_that_nobody_changed_is_as_it_was() {
    let own = sample_object();
    let object = own.replacen("<chart:plot-area ", "<chart:plot-area chart:distance=\"4.2cm\" ", 1);
    assert_ne!(own, object);
    for styles in [SAMPLE_STYLES, ""] {
        let p = kept(&object, styles, Data::Own);
        let o = given(&p, Data::Own);
        assert_eq!((o.xml.as_str(), o.styles.as_str()), (object.as_str(), styles));
        check_sample(&engine(&Node::read(p.as_bytes()).unwrap(), &Theme::default()));
        // With another value it is no longer that one.
        let p = p.replacen("<c:v>20</c:v>", "<c:v>21</c:v>", 1);
        let o = given(&p, Data::Own);
        assert!(!o.xml.contains("4.2cm") && o.xml.contains("office:value=\"21\"") && o.styles.is_empty(), "{}", o.xml);
    }
}
/// With its values in the cells of a sheet, the ones of now are written, and the old ones are nowhere.
#[test]
fn the_values_of_the_cells_are_those_of_now() {
    let object = from_ooxml(&part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}{AX}</c:barChart>{}</c:plotArea>", ser(0, ""), axes(""))), &Theme::default(), SHEET, (283., 170.)).unwrap().xml;
    let object = object.replacen("<chart:plot-area ", "<chart:plot-area chart:distance=\"4.2cm\" ", 1);
    let p = kept(&object, "", Data::Sheets(""));
    assert!(p.contains("4.2cm") && !p.contains("office:value="), "{p}");
    let q = p.replacen("<c:v>20</c:v>", "<c:v>21</c:v>", 1);
    let o = given(&q, SHEET);
    assert!(o.xml.contains("4.2cm") && o.xml.contains("office:value=\"21\"") && !o.xml.contains("office:value=\"20\"") && !o.ranges.is_empty(), "{}", o.xml);
    // Other cells, another chart.
    let o = given(&q.replace("$B$5", "$B$6"), SHEET);
    assert!(!o.xml.contains("4.2cm"), "{}", o.xml);
}
/// Nothing that runs, is outside or is broken goes through.
#[test]
fn nothing_else_is_kept_of_a_chart() {
    let object = sample_object();
    let with = |x: &str| object.replacen("<chart:plot-area ", &format!("{x}<chart:plot-area "), 1);
    for x in ["<office:event-listeners/>", "<scripts xmlns=\"o\"/>", "<draw:image/>", "<draw:a xlink:href=\"http://a.b\"/>", "<draw:a xlink:href='x'/>", "<office:scripts/>"] {
        assert!(!kept(&with(x), "", Data::Own).contains("ro:original"), "{x}");
        assert!(!kept(&object, x, Data::Own).contains("ro:original"), "{x}");
    }
    assert!(!kept(&with(&" ".repeat(300 << 10)), "", Data::Own).contains("ro:original"));
    assert!(!kept(&object, &" ".repeat(300 << 10), Data::Own).contains("ro:original"));
    // One that is broken would be written broken.
    for (a, b) in [("xmlns:chart=", "xmlns:fo=\"\" xmlns:chart="), ("<chart:plot-area ", "<chart:plot-area a=\"\" a=\"\" "), ("<chart:plot-area ", "<chart:plot-area xx:a=\"\" ")] {
        assert!(object.contains(a) && !kept(&object.replacen(a, b, 1), "", Data::Own).contains("ro:original"), "{a}");
    }
    let p = kept(&object, SAMPLE_STYLES, Data::Own);
    for (a, b) in [("&lt;office:document-styles", "&lt;office:x"), ("&lt;chart:plot-area", "&lt;draw:image/&gt;&lt;chart:plot-area"), ("stamp=\"", "stamp=\"0")] {
        assert!(p.contains(a), "{a}");
        assert!(given(&p.replacen(a, b, 1), Data::Own).styles.is_empty(), "{a}");
    }
}
/// Without room for more points, those that are in the cells of a sheet are read from there, and a
/// chart with data of its own is not read: half of one is worse.
#[test]
fn what_limits_the_charts_is_what_they_take() {
    let body = format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}{}{AX}</c:barChart>{}</c:plotArea>", ser(0, ""), ser(1, ""), axes(""));
    let (cells, own) = (there(&part(&body), SHEET), there(&part(&body), Data::Own));
    let read = |p: &Part| engine(&Node::read(p.xml.as_bytes()).unwrap(), &Theme::default());
    let whole = read(&to_ooxml(&cells, SHEET).unwrap());
    let mut all = Budget { room: 10_000, ..Default::default() };
    let mut without = 0;
    for _ in 0..50 {
        let g = read(&all.to_ooxml(&cells, SHEET).unwrap());
        for (a, b) in whole.series().zip(g.series()) {
            assert_eq!((&a.refs, &a.name, a.color), (&b.refs, &b.name, b.color));
        }
        without += g.series().all(|s| s.values.is_empty()) as usize;
        assert!(!all.missed());
    }
    assert!((40..50).contains(&without), "{without}");
    assert!(all.to_ooxml(&own, Data::Own).is_none() && all.missed() && !all.missed());
    // One that does not fit halfway.
    let mut little = Budget { room: 300, ..Default::default() };
    assert!(little.to_ooxml(&own, Data::Own).is_none() && little.missed());
    // More cells than those that are read to draw it: there is nowhere to take them from.
    let long = from_ooxml(&part(&body.replace("$5", "$30000")), &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    let long = Node::read(long.as_bytes()).unwrap();
    assert!(Budget::default().to_ooxml(&long, SHEET).is_some() && all.to_ooxml(&long, SHEET).is_none() && all.missed());
    // Nor is it endless without its points.
    let mut last = Budget { room: 0, without: 5_000, ..Default::default() };
    assert!((0..50).filter(|_| last.to_ooxml(&cells, SHEET).is_some()).count() < 5);
}
/// A chart whose cells did not fit goes back as it was too.
#[test]
fn without_its_points_it_is_the_same_chart() {
    let object = from_ooxml(&part(&format!("<c:plotArea><c:scatterChart>{}{AX}</c:scatterChart>{}</c:plotArea>", ser(0, "").replace("cat>", "xVal>").replace("val>", "yVal>"), axes(""))), &Theme::default(), SHEET, (283., 170.)).unwrap().xml;
    let object = object.replacen("<chart:plot-area ", "<chart:plot-area chart:distance=\"4.2cm\" ", 1);
    let mut p = read::within(&Node::read(object.as_bytes()).unwrap(), Data::Sheets(""), &mut 0).unwrap().xml;
    assert!(!p.contains("<c:v>20</c:v>") && p.contains("<c:v>Ventas</c:v>"), "{p}");
    whole::keep(&mut p, &whole::Original { content: object, styles: String::new() }, Data::Sheets(""));
    assert!(given(&p, SHEET).xml.contains("4.2cm"));
    let full = p.replacen("<c:formatCode>General</c:formatCode><c:ptCount val=\"0\"/>", "<c:formatCode>General</c:formatCode><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>20</c:v></c:pt>", 9);
    assert_ne!(full, p);
    let o = given(&full, SHEET).xml;
    assert!(o.contains("4.2cm") && o.contains("office:value=\"20\""), "{o}");
}

/// Many frames with the same object, whose styles are huge, neither take long nor lose their charts.
#[test]
fn huge_styles_do_not_use_up_what_is_read() {
    let object = sample_object();
    let mut q = Package::new(&[("O/content.xml", &object), ("O/styles.xml", &" ".repeat(8 << 20))]);
    let mut budget = Budget::default();
    let mut q = Package::from_bytes(q.write().unwrap()).unwrap();
    for i in 0..500 {
        let (n, was) = budget.object(&mut q, "./O").unwrap_or_else(|| panic!("{i}"));
        assert!(is_chart(&n) && was.is_none());
    }
}

/// What nobody says in a chart of LibreOffice is as it is there, and one of Office goes on without saying it.
#[test]
fn what_is_not_said_is_as_in_libreoffice() {
    let body = format!("<c:title><c:tx><c:rich><a:p><a:r><a:t>T</a:t></a:r></a:p></c:rich></c:tx></c:title><c:plotArea><c:lineChart>{}{AX}</c:lineChart>{}</c:plotArea>", ser(0, ""), axes(""));
    let p = part(&body);
    let (_, g) = round(&p, SHEET);
    assert_eq!((g.font.color, g.font.name.as_deref()), (None, None));
    let there = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    assert!(there.contains(" ro:unsaid=\"color font\""), "{there}");
    // The first point is half a category away, unless nothing says so.
    assert!(!g.from_the_axis());
    let theirs = there.replace(" ro:unsaid=\"color font\"", "").replace(" loext:major-origin=\"0.5\"", "").replace(" fo:font-size=\"18pt\"", "").replace(" ro:font-size=\"auto\"", "");
    let read = |x: &str| engine(&Node::read(to_ooxml(&Node::read(x.as_bytes()).unwrap(), SHEET).unwrap().xml.as_bytes()).unwrap(), &Theme::default());
    let g = read(&theirs);
    assert_eq!((g.font.color, g.font.name.as_deref(), g.title_font.size), (Some(0), Some("Liberation Sans"), Some(13.)));
    assert!(g.from_the_axis());
    // What it does say, stays.
    let g = read(&theirs.replacen("<style:text-properties", "<style:text-properties fo:color=\"#ff0000\" fo:font-family=\"Carlito\"", 1));
    assert_eq!((g.font.color, g.font.name.as_deref()), (Some(0xFF0000), Some("Carlito")));
}
/// LibreOffice does not join the values of a stock chart.
#[test]
fn stock_charts_have_no_lines() {
    let series = |s: &str| format!("<chart:series chart:values-cell-range-address=\"A.$B$1:A.$B$2\"{s}/>").repeat(3);
    let doc = |s: &str| format!("<office:document-content xmlns:office=\"o\" xmlns:chart=\"c\" xmlns:style=\"s\" xmlns:draw=\"d\"><office:automatic-styles><style:style style:name=\"l\" style:family=\"chart\"><style:graphic-properties draw:stroke=\"solid\"/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class=\"chart:stock\"><chart:plot-area><chart:axis chart:dimension=\"x\"/><chart:axis chart:dimension=\"y\"/>{}</chart:plot-area></chart:chart></office:chart></office:body></office:document-content>", series(s));
    let lines = |s: &str| to_ooxml(&Node::read(doc(s).as_bytes()).unwrap(), SHEET).unwrap().xml.matches("<c:spPr><a:ln><a:noFill/></a:ln></c:spPr>").count();
    assert_eq!((lines(""), lines(" chart:style-name=\"l\"")), (3, 0));
}

/// Levels, labels by hand and from cells, units, the table, and what joins the points.
#[test]
fn the_less_common_things_go_and_come() {
    use ooxml::chart::{write::write, Bit, DataTable, Group, Labels, Series, Step, Trend, TrendKind, Units};
    let label = |text: Vec<Bit>| Labels { text, value: true, ..Default::default() };
    let own = |i: usize| Series {
        name: format!("S{i}"),
        categories: ["ene", "feb", "mar"].map(String::from).to_vec(),
        levels: vec![vec!["T1 & co".into(), String::new(), "T2".into()]],
        values: vec![Some(1.), Some(2.), Some(3.)],
        line: true,
        refs: [Some("'Datos 1'!$C$1".into()), Some("'Datos 1'!$A$2:$B$4".into()), Some("'Datos 1'!$C$2:$C$4".into())],
        ..Default::default()
    };
    let mut a = own(0);
    a.point_labels = vec![(1, Some(label(vec![Bit::Text("Pico <de>\nventas: ".into()), Bit::Value])))];
    a.trends = vec![Trend { name: Some("Media".into()), color: Some(0x112233), ..Trend::new(TrendKind::Mean) }];
    let mut b = own(1);
    b.labels = Labels { cells: true, ..Default::default() };
    (b.label_ref, b.label_cells) = (Some("'Datos 1'!$D$2:$D$4".into()), vec!["n1".into(), "n2".into(), "n3".into()]);
    let mut g = Chart { groups: vec![Group { kind: T::Lines, series: vec![a, b], drops: true, spans: true, candles: true, step: Step::CenterX, ..Default::default() }], ..Default::default() };
    g.table = Some(DataTable { vertical: false, ..Default::default() });
    g.y.units = Some(Units { by: 1e3, shown: true, text: None });
    let p = Node::read(write(&g, None).as_bytes()).unwrap();
    for data in [SHEET, Data::Own] {
        let (_, r) = round(&p, data);
        let (q, was) = (&r.groups[0], &g.groups[0]);
        assert_eq!((q.drops, q.spans, q.candles, q.step), (true, true, true, Step::CenterX));
        assert_eq!(r.table.as_ref().map(|t| (t.horizontal, t.vertical, t.outline, t.keys)), Some((true, false, true, true)));
        assert_eq!(r.y.units, g.y.units);
        for (x, y) in q.series.iter().zip(&was.series) {
            assert_eq!((&x.categories, &x.levels, &x.trends), (&y.categories, &y.levels, &y.trends));
        }
        let l = q.series[0].point_labels.iter().find(|p| p.0 == 1).and_then(|p| p.1.clone()).unwrap();
        assert_eq!((l.text, l.value), (vec![Bit::Text("Pico <de>\nventas: ".into()), Bit::Value], true));
        assert_eq!((q.series[1].labels.cells, &q.series[1].label_cells, &q.series[1].label_ref), (true, &was.series[1].label_cells, &was.series[1].label_ref));
        assert!(q.series[1].point_labels.is_empty(), "{:?} {:?}", q.series[1].labels, q.series[1].point_labels);
    }
    // Units that ODF has no name for.
    g.y.units = Some(Units { by: 250., shown: false, text: None });
    let p = Node::read(write(&g, None).as_bytes()).unwrap();
    assert_eq!(round(&p, SHEET).1.y.units, g.y.units);
}

/// A chart with a long name in every label of the points, 50 times each.
#[test]
fn a_long_name_in_all_the_labels_is_short() {
    let fields = "<a:fld id=\"{0}\" type=\"SERIESNAME\"><a:t>x</a:t></a:fld>".repeat(50);
    let labels: String = (0..2_000).map(|i| format!("<c:dLbl><c:idx val=\"{i}\"/><c:tx><c:rich><a:p>{fields}</a:p></c:rich></c:tx><c:showSerName val=\"1\"/></c:dLbl>")).collect();
    let values = numbers("val", "'Datos 1'!$B$2:$B$2001", &vec![1.; 2_000]);
    let body = format!("<c:plotArea><c:lineChart><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{}<c:dLbls>{labels}</c:dLbls>{values}</c:ser>{AX}</c:lineChart>{}</c:plotArea>", strings("tx", "'Datos 1'!$B$1", &["ñ".repeat(20_000).as_str()]), axes(""));
    let o = from_ooxml(&part(&body), &Theme::default(), SHEET, (400., 300.)).unwrap();
    assert!(o.xml.len() < 16 << 20, "{}", o.xml.len());
    // The fields are still there, also those that had no more room.
    assert_eq!(o.xml.matches("ro:field=").count(), 100_000);
    assert!(o.xml.contains(&format!(">{}<", "ñ".repeat(200))));
}
/// The points of the levels count like the others.
#[test]
fn levels_have_the_limit_of_the_points() {
    let doc = |rows: usize, series: usize| {
        let item = "<text:list-item><text:p>g</text:p></text:list-item>".repeat(6);
        let range = |c: &str| format!("local-table.${c}$1:.${c}${rows}");
        let s = format!("<chart:series chart:values-cell-range-address=\"{}\"/>", range("B")).repeat(series);
        let x = format!("<office:document-content xmlns:office=\"o\" xmlns:chart=\"c\" xmlns:table=\"t\" xmlns:text=\"x\"><office:body><office:chart><chart:chart chart:class=\"chart:bar\"><chart:plot-area><chart:axis chart:dimension=\"x\"><chart:categories table:cell-range-address=\"{}\"/></chart:axis><chart:axis chart:dimension=\"y\"/>{s}</chart:plot-area><table:table table:name=\"local-table\"><table:table-rows><table:table-row table:number-rows-repeated=\"{rows}\"><table:table-cell office:value-type=\"string\"><text:p>g</text:p><text:list>{item}</text:list></table:table-cell><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>", range("A"));
        to_ooxml(&Node::read(x.as_bytes()).unwrap(), Data::Own).unwrap().xml
    };
    let x = doc(20_000, 100);
    assert!(x.matches("<c:pt ").count() <= 400_000, "{}", x.matches("<c:pt ").count());
    let x = doc(3, 2);
    assert_eq!((x.matches("<c:lvl>").count(), x.matches("<c:v>g</c:v>").count()), (12, 36), "{x}");
}
/// The groups of many categories, mostly without a name, take no longer for each one.
#[test]
fn groups_without_a_name_are_not_looked_for_again() {
    let n = 32_000;
    let first: String = (0..n).map(|i| format!("<c:pt idx=\"{i}\"><c:v>a</c:v></c:pt>")).collect();
    let empty = format!("<c:lvl><c:pt idx=\"1\"><c:v>z</c:v></c:pt><c:pt idx=\"{}\"><c:v>z</c:v></c:pt></c:lvl>", n - 1).repeat(5);
    let body = format!("<c:plotArea><c:barChart><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:cat><c:multiLvlStrRef><c:f>'Datos 1'!$A$2:$F$32001</c:f><c:multiLvlStrCache><c:ptCount val=\"{n}\"/><c:lvl>{first}</c:lvl>{empty}</c:multiLvlStrCache></c:multiLvlStrRef></c:cat>{}</c:ser>{AX}</c:barChart>{}</c:plotArea>", numbers("val", "'Datos 1'!$G$2:$G$32001", &vec![1.; n]), axes(""));
    let p = part(&body);
    let t = testdir::CpuTimer::start();
    let x = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    assert!(t.elapsed().as_millis() < 500, "{:?}", t.elapsed());
    // The group goes on with those that come after it.
    assert_eq!(x.matches("<text:p>z z z z z a</text:p>").count(), n - 1);
}
/// A label by hand that says nothing, or that is of several points, does not hide the usual ones.
#[test]
fn labels_that_were_not_written_are_the_usual_ones() {
    let doc = |point: &str| {
        let x = format!("<office:document-content xmlns:office=\"o\" xmlns:chart=\"c\" xmlns:style=\"s\" xmlns:text=\"x\" xmlns:table=\"t\"><office:automatic-styles><style:style style:name=\"l\" style:family=\"chart\"><style:chart-properties chart:data-label-number=\"value\"/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class=\"chart:bar\"><chart:plot-area><chart:axis chart:dimension=\"x\"/><chart:axis chart:dimension=\"y\"/><chart:series chart:values-cell-range-address=\"A.$B$1:A.$B$4\">{point}</chart:series></chart:plot-area></chart:chart></office:chart></office:body></office:document-content>");
        let x = to_ooxml(&Node::read(x.as_bytes()).unwrap(), SHEET).unwrap().xml;
        engine(&Node::read(x.as_bytes()).unwrap(), &Theme::default()).groups[0].series[0].point_labels.iter().map(|p| (p.0, p.1.as_ref().is_some_and(|l| l.value), p.1.as_ref().is_some_and(|l| !l.text.is_empty()))).collect::<Vec<_>>()
    };
    assert_eq!(doc("<chart:data-point chart:style-name=\"l\"><chart:data-label/></chart:data-point>"), [(0, true, false)]);
    let hand = "<chart:data-label><text:p>Pico</text:p></chart:data-label>";
    assert_eq!(doc(&format!("<chart:data-point chart:style-name=\"l\" chart:repeated=\"3\">{hand}</chart:data-point>")), [(0, true, true), (1, true, false), (2, true, false)]);
}
/// A row that says to be repeated is not that many points in each of a hundred series.
#[test]
fn repeated_rows_are_not_a_big_chart() {
    let points = |rows: &str, n: usize, series: usize| {
        let s = format!("<chart:series chart:values-cell-range-address=\"local-table.$B$1:.$B${n}\"/>").repeat(series);
        let x = format!("<office:document-content xmlns:office=\"o\" xmlns:chart=\"c\" xmlns:table=\"t\" xmlns:text=\"x\"><office:body><office:chart><chart:chart chart:class=\"chart:bar\"><chart:plot-area><chart:axis chart:dimension=\"x\"><chart:categories table:cell-range-address=\"local-table.$A$1:.$A${n}\"/></chart:axis><chart:axis chart:dimension=\"y\"/>{s}</chart:plot-area><table:table table:name=\"local-table\"><table:table-rows>{rows}</table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>");
        to_ooxml(&Node::read(x.as_bytes()).unwrap(), Data::Own).unwrap().xml.matches("<c:pt ").count()
    };
    let row = |times: usize| format!("<table:table-row table:number-rows-repeated=\"{times}\"><table:table-cell office:value-type=\"string\"><text:p>g</text:p></table:table-cell><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row>");
    assert!(points(&row(600), 600, 107) <= MAX_REPEATED + 100);
    // One series has all of them, and so do many if the file has the cells.
    assert_eq!(points(&row(30_000), 30_000, 1), 60_000);
    assert_eq!(points(&row(1).repeat(6_000), 6_000, 10), 120_000);
}
/// A repeated row with a long text is not copied for each one.
#[test]
fn a_long_text_in_a_repeated_row_is_there_once() {
    let long = "g".repeat(100_000);
    let x = format!("<office:document-content xmlns:office=\"o\" xmlns:chart=\"c\" xmlns:table=\"t\" xmlns:text=\"x\"><office:body><office:chart><chart:chart chart:class=\"chart:bar\"><chart:plot-area><chart:axis chart:dimension=\"x\"><chart:categories table:cell-range-address=\"local-table.$A$1:.$A$32000\"/></chart:axis><chart:axis chart:dimension=\"y\"/><chart:series chart:values-cell-range-address=\"local-table.$B$1:.$B$32000\"/></chart:plot-area><table:table table:name=\"local-table\"><table:table-rows><table:table-row table:number-rows-repeated=\"32000\"><table:table-cell office:value-type=\"string\"><text:p>{long}</text:p></table:table-cell><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>");
    let n = Node::read(x.as_bytes()).unwrap();
    let t = testdir::CpuTimer::start();
    let p = to_ooxml(&n, Data::Own).unwrap();
    assert!(p.xml.len() < 20 << 20 && p.book.is_none());
    assert!(t.elapsed().as_millis() < 1_500, "{:?}", t.elapsed());
}
/// A document of a few KB may show the same chart in hundreds of frames: it is converted once.
#[test]
fn many_frames_with_one_chart_in_a_document() {
    use ooxml::Package;
    let frame = "<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"5cm\"><draw:object xlink:href=\"./Object 1\"/></draw:frame>".repeat(300);
    // Half a megabyte of data in each of them.
    let series = "<chart:series chart:values-cell-range-address=\"local-table.$B$1:.$B$600\"/>".repeat(10);
    let object = format!("<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:chart=\"urn:oasis:names:tc:opendocument:xmlns:chart:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\"><office:body><office:chart><chart:chart chart:class=\"chart:bar\"><chart:plot-area><chart:axis chart:dimension=\"x\"><chart:categories table:cell-range-address=\"local-table.$A$1:.$A$600\"/></chart:axis><chart:axis chart:dimension=\"y\"/>{series}</chart:plot-area><table:table table:name=\"local-table\"><table:table-rows><table:table-row table:number-rows-repeated=\"600\"><table:table-cell office:value-type=\"string\"><text:p>g</text:p></table:table-cell><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>");
    type To = fn(&[u8]) -> crate::ConvResult;
    let files: [(&str, String, To, To); 2] = [
        ("text", format!("<office:text><text:p>{frame}</text:p></office:text>"), |b| crate::text::to_docx(b), |b| crate::text::from_docx(b)),
        ("presentation", format!("<office:presentation><draw:page draw:name=\"a\">{frame}</draw:page></office:presentation>"), |b| crate::slides::to_pptx(b), |b| crate::slides::from_pptx(b)),
    ];
    for (kind, body, there, back) in files {
        let mut q = Package::from_bytes(crate::sheets::tests::ods("", "", "", "")).unwrap();
        let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let (i, j) = (c.find("<office:body>").unwrap(), c.find("</office:document-content>").unwrap());
        q.set("content.xml", format!("{}<office:body>{body}</office:body>{}", &c[..i], &c[j..]).into_bytes());
        q.set("mimetype", format!("application/vnd.oasis.opendocument.{kind}").into_bytes());
        q.set("Object 1/content.xml", object.clone().into_bytes());
        let t = testdir::CpuTimer::start();
        let x = there(&q.write().unwrap()).unwrap().bytes;
        let o = back(&x).unwrap().bytes;
        assert!(t.elapsed().as_secs() < 12, "{kind}: {:?}", t.elapsed());
        let count = |b: &[u8], what: &str| Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| n.contains(what)).count();
        // All that fit in what a file may give.
        assert!((100..=300).contains(&count(&x, "charts/chart")) && count(&o, "chart ") > 50, "{kind}: {} {}", count(&x, "charts/chart"), count(&o, "chart "));
    }
}
#[test]
fn axes_of_dates() {
    let days = numbers("cat", "'Datos 1'!$A$2:$A$4", &[45_658., 45_660., 45_700.]).replace("<c:numCache>", "<c:numCache><c:formatCode>dd/mm/yyyy</c:formatCode>");
    let s = format!("<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{days}{}</c:ser>", numbers("val", "'Datos 1'!$B$2:$B$4", &[1., 2., 3.]));
    let of = |how: &str| {
        let x = axes("").replace("catAx", "dateAx").replace("<c:crossAx val=\"2\"/>", &format!("<c:crossAx val=\"2\"/>{how}"));
        let x = if how.contains("auto val=\"0\"") && !how.contains("Unit") { x.replace("dateAx", "catAx") } else { x };
        part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{s}{AX}</c:barChart>{x}</c:plotArea>"))
    };
    let p = of("<c:auto val=\"1\"/><c:baseTimeUnit val=\"days\"/><c:majorUnit val=\"2\"/><c:majorTimeUnit val=\"months\"/>");
    for data in [SHEET, Data::Own] {
        let (_, g) = round(&p, data);
        let was = engine(&p, &Theme::default());
        assert_eq!(g.series().next().unwrap().dates, was.series().next().unwrap().dates);
        assert_eq!((&g.x.time, g.x.step), (&was.x.time, was.x.step));
    }
    let x = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    assert!(x.contains("axis-type=\"date\"") && x.contains("chart:base-time-unit=\"days\" chart:major-interval-value=\"2\" chart:major-interval-unit=\"months\""), "{x}");
    // Dates that are only texts stay so.
    let (_, g) = round(&of("<c:auto val=\"0\"/>"), SHEET);
    assert!(g.dates().is_none());
}
#[test]
fn pies_with_another_one_and_in_3d() {
    let of = |tag: &str, a: &str, b: &str, view: &str| part(&format!("{view}<c:plotArea><c:{tag}>{a}<c:varyColors val=\"1\"/>{}{b}</c:{tag}></c:plotArea>", ser(0, "")));
    let usual = "<c:gapWidth val=\"100\"/><c:splitType val=\"pos\"/><c:splitPos val=\"2\"/><c:secondPieSize val=\"75\"/><c:serLines/>";
    let p = of("ofPieChart", "<c:ofPieType val=\"bar\"/>", usual, "");
    let x = from_ooxml(&p, &Theme::default(), SHEET, (400., 300.)).unwrap().xml;
    assert!(x.contains(" loext:sub-bar=\"true\" loext:split-position=\"2\"") && !x.contains("ro:split"), "{x}");
    for b in [usual, "<c:gapWidth val=\"60\"/><c:splitType val=\"percent\"/><c:splitPos val=\"20\"/><c:secondPieSize val=\"40\"/>"] {
        for kind in ["pie", "bar"] {
            let p = of("ofPieChart", &format!("<c:ofPieType val=\"{kind}\"/>"), b, "");
            let (was, g) = (engine(&p, &Theme::default()), round(&p, SHEET).1);
            assert_eq!((&g.groups[0].split, g.groups[0].gap), (&was.groups[0].split, was.groups[0].gap));
        }
    }
    let p = of("pie3DChart", "", "", "<c:view3D><c:rotX val=\"40\"/><c:rotY val=\"90\"/></c:view3D>");
    let (_, g) = round(&p, SHEET);
    assert_eq!((g.groups[0].tilt, g.groups[0].angle), (Some(40.), 90.));
}
/// Every kind with volume comes back as it was: from where it is seen, its rows and its bodies.
#[test]
fn with_volume_there_and_back() {
    use ooxml::chart::{Body, Solid};
    let base = |tag: &str, a: &str, b: &str, view: &str| part(&format!("<c:view3D>{view}</c:view3D><c:floor><c:spPr><a:solidFill><a:srgbClr val=\"AABBCC\"/></a:solidFill></c:spPr></c:floor><c:plotArea><c:{tag}>{a}{}{}{b}{AX}</c:{tag}>{}</c:plotArea>", ser(0, ""), ser(1, ""), axes("")));
    let views = [
        "<c:rotX val=\"15\"/><c:rotY val=\"20\"/><c:rAngAx val=\"1\"/>",
        "<c:rotX val=\"-35\"/><c:hPercent val=\"70\"/><c:rotY val=\"200\"/><c:depthPercent val=\"250\"/><c:rAngAx val=\"0\"/><c:perspective val=\"66\"/>",
        "<c:rotX val=\"90\"/><c:rotY val=\"340\"/><c:rAngAx val=\"0\"/><c:perspective val=\"0\"/>",
        "<c:rotX val=\"60\"/><c:rotY val=\"0\"/><c:rAngAx val=\"1\"/><c:perspective val=\"120\"/>",
    ];
    for (k, view) in views.iter().enumerate() {
        for (tag, before, after) in [
            ("bar3DChart", "<c:barDir val=\"col\"/><c:grouping val=\"clustered\"/>".to_string(), format!("<c:gapWidth val=\"70\"/><c:gapDepth val=\"33\"/><c:shape val=\"{}\"/>", Body::ALL[k + 1].1)),
            ("bar3DChart", "<c:barDir val=\"bar\"/><c:grouping val=\"standard\"/>".into(), format!("<c:gapWidth val=\"70\"/><c:shape val=\"{}\"/>", Body::ALL[5 - k].1)),
            ("line3DChart", "<c:grouping val=\"standard\"/>".into(), String::new()),
            ("area3DChart", "<c:grouping val=\"percentStacked\"/>".into(), String::new()),
        ] {
            let p = base(tag, &before, &after, view);
            let was = engine(&p, &Theme::default());
            let (_, g) = round(&p, SHEET);
            let (a, b) = (&was.groups[0], &g.groups[0]);
            assert_eq!((a.kind, a.grouping, a.tilt, a.angle), (b.kind, b.grouping, b.tilt, b.angle), "{tag} {view}");
            // The walls that nobody spoke of say now that there is nothing on them.
            let said = |s: &Option<Solid>| s.clone().map(|s| Solid { wall: Default::default(), floor: Default::default(), ..s });
            assert_eq!(a.solid.as_ref().unwrap().floor.fill, b.solid.as_ref().unwrap().floor.fill);
            assert_eq!(said(&a.solid), said(&b.solid), "{tag} {view}");
            assert_eq!(a.series[1].color, b.series[1].color);
            assert!(g.warnings.is_empty(), "{:?}", g.warnings);
        }
    }
}
/// As LibreOffice writes them, that has its camera turned.
#[test]
fn the_camera_of_libreoffice() {
    let of = |matrix: &str, style: &str, far: &str, projection: &str| {
        let doc = format!("<office:document-content xmlns:office=\"o\" xmlns:chart=\"c\" xmlns:style=\"s\" xmlns:draw=\"d\" xmlns:dr3d=\"r\" xmlns:table=\"t\"><office:automatic-styles><style:style style:name=\"p\" style:family=\"chart\"><style:chart-properties chart:three-dimensional=\"true\" {style}/></style:style></office:automatic-styles><office:body><office:chart><chart:chart chart:class=\"chart:bar\"><chart:plot-area chart:style-name=\"p\" dr3d:transform=\"matrix ({matrix} 0cm 0cm 0cm)\" dr3d:vrp=\"({far})\" dr3d:vpn=\"(0.416199821709347 0.173649045905254 0.892537795986984)\" dr3d:vup=\"(-0.0733876362771618 0.984807599917971 -0.157379306090273)\" dr3d:projection=\"{projection}\"><chart:axis chart:dimension=\"x\"/><chart:axis chart:dimension=\"y\"/><chart:series chart:values-cell-range-address=\"local-table.$B$2:.$B$3\"/></chart:plot-area></chart:chart></office:chart></office:body></office:document-content>");
        let x = to_ooxml(&Node::read(doc.as_bytes()).unwrap(), Data::Own).expect("a chart").xml;
        let g = engine(&Node::read(x.as_bytes()).unwrap(), &Theme::default());
        let q = g.groups[0].clone();
        let s = q.solid.unwrap();
        (q.tilt.unwrap(), q.angle, s.square, s.deep, s.perspective)
    };
    let near = "22754.0383863584 13253.3437095935 31734.872606677";
    let square = "0.993998507596972 0.0593914715688805 -0.09186740444725 -0.0498903881867185 0.993484339362921 0.102468612790452 0.0973545893195091 -0.0972703477196616 0.990485014219259";
    assert_eq!(of(square, "chart:right-angled-axes=\"true\"", near, "parallel"), (15., 20., true, false, 30));
    let turned = "0.995644463434488 -0.0298087192376046 -0.0883376629171475 0.0368334272162334 0.996194774930682 0.0789890437992121 0.0856469559981927 -0.0818987830081807 0.992953769452547";
    assert_eq!(of(turned, "chart:deep=\"true\"", near, "perspective"), (15., 20., false, true, 30));
    let behind = "-0.278340900576558 -0.262001995589476 0.924056977341421 0.144544353514959 0.939692922321572 0.309974420889348 -0.9495437182843 0.219845777866841 -0.223684065192294";
    assert_eq!(of(behind, "chart:deep=\"true\"", "12684.722548717 7388.35827488833 17691.2795565958", "perspective"), (30., 130., false, true, 60));
    // Nonsense is the usual view.
    assert_eq!(of("NaN 1 2 3 4 5 6 7 8", "", "0 0 0", "perspective"), (15., 20., false, false, 30));
    assert_eq!(of("0 0 0 0 0 0 0 0 0", "", "1e999 0 0", "parallel"), (0., 0., false, false, 0));
}
/// ODF has one axis for all the categories; Office two, and both are of dates.
#[test]
fn both_axes_of_dates() {
    let first = axes("").replace("catAx", "dateAx").replace("<c:crossAx val=\"2\"/>", "<c:crossAx val=\"2\"/><c:auto val=\"1\"/><c:baseTimeUnit val=\"months\"/>");
    let second = "<c:dateAx><c:axId val=\"3\"/><c:scaling/><c:delete val=\"1\"/><c:axPos val=\"b\"/><c:crossAx val=\"4\"/></c:dateAx><c:valAx><c:axId val=\"4\"/><c:scaling/><c:delete val=\"0\"/><c:axPos val=\"r\"/><c:crossAx val=\"3\"/><c:crosses val=\"max\"/></c:valAx>";
    let p = part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{}{AX}</c:barChart><c:lineChart>{}<c:axId val=\"3\"/><c:axId val=\"4\"/></c:lineChart>{first}{second}</c:plotArea>", ser(0, ""), ser(1, "")));
    let (n, _) = round(&p, SHEET);
    let area = n.find("plotArea").unwrap();
    let v: Vec<&Node> = area.children.iter().filter(|a| a.is("dateAx") || a.is("catAx")).collect();
    assert!(v.len() == 2 && v.iter().all(|a| a.is("dateAx") && a.child("baseTimeUnit").and_then(|u| u.attr("val")) == Some("months")), "{v:?}");
}
/// One longer than what is read is said, and goes on being the object that it was.
#[test]
fn a_chart_that_is_not_read_is_said_in_texts_and_slides() {
    let long = sample_object().replacen("<chart:plot-area ", &format!("<!--{}--><chart:plot-area ", " ".repeat(17 << 20)), 1);
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
    let frame = "<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"6cm\" text:anchor-type=\"as-char\"><draw:object xlink:href=\"./Object 1\"/></draw:frame>";
    let file = |kind: &str, body: &str| {
        let content = format!("<office:document-content {ns}><office:body>{body}</office:body></office:document-content>");
        Package::new(&[("mimetype", &format!("application/vnd.oasis.opendocument.{kind}")), ("content.xml", &content), ("Object 1/content.xml", &long)]).write().unwrap()
    };
    let same = |b: &[u8]| {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let names: Vec<String> = q.names().filter(|n| n.ends_with("/content.xml")).map(String::from).collect();
        assert!(names.iter().any(|n| q.part(n).unwrap()[..] == *long.as_bytes()), "{names:?}");
    };
    let c = crate::text::to_docx(&file("text", &format!("<office:text><text:p>{frame}</text:p></office:text>"))).unwrap();
    assert!(c.warnings.iter().any(|w| w == TOO_MANY), "{:?}", c.warnings);
    assert_eq!(c.warnings.len(), 1);
    same(&crate::text::from_docx(&c.bytes).unwrap().bytes);
    let c = crate::slides::to_pptx(&file("presentation", &format!("<office:presentation><draw:page>{frame}</draw:page></office:presentation>"))).unwrap();
    assert!(c.warnings.iter().any(|w| w == TOO_MANY), "{:?}", c.warnings);
    same(&crate::slides::from_pptx(&c.bytes).unwrap().bytes);
}

/// The names whose column was deleted are still those that are seen: they came back as numbers.
#[test]
fn names_whose_cells_are_gone_stay() {
    for f in ["'Datos 1'!#REF!", "#REF!"] {
        let one = format!("<c:ser><c:idx val=\"0\"/><c:order val=\"0\"/>{}{}</c:ser>", strings("cat", f, &["Grape", "Pear", "Fig"]), numbers("val", "'Datos 1'!$C$2:$C$4", &[7., 8., 9.]));
        let p = part(&format!("<c:plotArea><c:barChart><c:barDir val=\"col\"/>{one}{AX}</c:barChart>{}</c:plotArea>", axes("")));
        let (_, g) = round(&p, SHEET);
        let s = &g.groups[0].series[0];
        assert_eq!((&s.categories[..], &s.values[..]), (&["Grape".to_string(), "Pear".into(), "Fig".into()][..], &[Some(7.), Some(8.), Some(9.)][..]));
    }
}

/// Letters whose size nobody says are smaller in a small chart: written with ten points, they did not fit.
#[test]
fn letters_without_a_size_go_with_the_chart() {
    let body = format!("<c:plotArea><c:lineChart>{}{AX}</c:lineChart>{}</c:plotArea><c:legend><c:legendPos val=\"b\"/></c:legend>", ser(0, ""), axes(""));
    let (_, g) = round(&part(&body), SHEET);
    assert_eq!((g.font.size, g.legend_font.size), (None, None));
}
