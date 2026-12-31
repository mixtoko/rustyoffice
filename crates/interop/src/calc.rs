//! Workbooks: everything RustyCalc can put in one.
use crate::{Sample, PNG, SVG};
use spreadsheet::edit::Editor;
use spreadsheet::*;

type R = Result<(), String>;
type Feature = (&'static str, &'static [(&'static str, usize)], &'static [&'static str], fn(&mut Editor, &mut Workbook, usize) -> R);

fn r(s: &str) -> Range {
    Range::read(s).expect("a range")
}
/// Writes cells given by their name.
fn put(e: &mut Editor, l: &mut Workbook, i: usize, v: &[(&str, &str)]) -> R {
    e.write(l, i, v.iter().map(|(a, t)| (r(a).f0, r(a).c0, t.to_string())).collect())
}
const ZONES: &[(&str, &str)] = &[("A1", "Zona"), ("B1", "Uno & <1>"), ("C1", "Dos"), ("D1", "Tres"), ("A2", "x"), ("B2", "1"), ("C2", "4"), ("D2", "2"), ("A3", "y"), ("B3", "3"), ("C3", "5"), ("D3", "4"), ("A4", "z"), ("B4", "2"), ("C4", "6"), ("D4", "5")];
const SALES: &[(&str, &str)] = &[
    ("A1", "Zona"), ("B1", "Fruta"), ("C1", "Uds"), ("A2", "Norte"), ("B2", "Uva"), ("C2", "10"), ("A3", "Sur"), ("B3", "Pera"), ("C3", "20"), ("A4", "Norte"), ("B4", "Pera"), ("C4", "30"), ("A5", "Este"), ("B5", "Uva"), ("C5", "5"),
];

const FEATURES: &[Feature] = &[
    ("cells", &[("table:formula=", 4), ("of:=1/0", 1), ("office:value-type=\"percentage\"", 1), ("office:value-type=\"date\"", 1)], &["Texto & <más>", "Norte"], |e, l, i| {
        put(e, l, i, SALES)?;
        put(e, l, i, &[("E1", "Texto & <más> \"x\"\u{1}"), ("E2", "=SUM(C2:C5)"), ("E3", "=IF(C2>5;\"sí & no\";\"<no>\")"), ("E4", "=1/0"), ("E5", "TRUE"), ("E6", "12%"), ("E7", "3/4/2026"), ("E8", "12,50 €"), ("E9", "10:30"), ("E10", "=VLOOKUP(\"Sur\";A2:C5;3;FALSE)"), ("E11", "'007"), ("E12", "dos\nlíneas")])
    }),
    ("formats", &[("fo:background-color=\"#ffee00\"", 1), ("fo:font-weight=\"bold\"", 1), ("style:rotation-angle", 1), ("fo:wrap-option=\"wrap\"", 1), ("table:number-columns-spanned=\"2\"", 1), ("style:diagonal-", 1)], &["Formato"], |e, l, i| {
        use spreadsheet::styles::{HAlign, Stroke, VAlign};
        put(e, l, i, &[("A1", "Formato"), ("A2", "1234.5"), ("A3", "0.25"), ("A4", "46000"), ("A5", "-7"), ("C1", "Combinada"), ("A6", "girado")])?;
        let side = Some((Stroke::Double, 0xAA0000));
        let mut looks = vec![
            ("A1", vec![Restyle::Bold(true), Restyle::Italic(true), Restyle::Underline(true), Restyle::Strike(true), Restyle::Size(16.), Restyle::Font("Liberation Serif".into()), Restyle::Color(Some(0x0000CC)), Restyle::Fill(Some(0xFFEE00))]),
            ("A2", vec![Restyle::Format("#,##0.00 \"kg & más\"".into()), Restyle::HAlign(HAlign::Center), Restyle::VAlign(VAlign::Center)]),
            ("A3", vec![Restyle::Format("0.0%".into()), Restyle::Indent(2)]),
            ("A4", vec![Restyle::Format("dddd, d \"de\" mmmm \"de\" yyyy".into()), Restyle::Shrink(true)]),
            ("A5", vec![Restyle::Format("[Red]-#,##0;[Blue]0;\"<x>\"@".into())]),
            ("A6", vec![Restyle::Rotation(45), Restyle::Locked(false), Restyle::HideFormula(true)]),
        ];
        for s in [BorderSide::Left, BorderSide::Right, BorderSide::Up, BorderSide::Down, BorderSide::DiagDown] {
            looks.push(("C3", vec![Restyle::Border(s, side)]));
        }
        looks.push(("C1", vec![Restyle::Fit(true)]));
        for (a, v) in looks {
            e.style(l, i, r(a), &|_, _| v.clone())?;
        }
        e.merge(l, i, r("C1:D1"))?;
        e.width(l, i, 0, 0, 150.)?;
        e.height(l, i, 0, 0, 40.)?;
        e.show_rows(l, i, true, &[(8, 9)], false)?;
        e.show_rows(l, i, false, &[(6, 6)], false)?;
        e.freeze(l, i, 1, 1)
    }),
    ("cell-styles", &[], &["Bien"], |e, l, i| {
        put(e, l, i, &[("A1", "Bien"), ("A2", "Mío")])?;
        e.apply_cell_style(l, i, r("A1"), "Good")?;
        e.new_cell_style(l, i, r("A2"), &format!("Mi <estilo> & {i}"))
    }),
    ("rich-text", &[("<text:span", 1)], &["H", "O y más"], |e, l, i| {
        put(e, l, i, &[("A1", "H2O y más")])?;
        let mut x = rich::Rich::new("H2O y más", e.cell_letters(l, i, 0, 0)?);
        x.format(1, 2, &[Restyle::Position(-1)]);
        x.format(4, 5, &[Restyle::Bold(true), Restyle::Color(Some(0xFF0000))]);
        e.write_rich(l, i, vec![(0, 0, rich::Typed::Rich(x))])
    }),
    ("notes-links", &[("<office:annotation ", 1), ("xlink:href=\"https://example.org/?a=1&amp;b=2\"", 1)], &["Una nota", "la web"], |e, l, i| {
        put(e, l, i, &[("A1", "Con nota")])?;
        e.set_comment(l, i, (0, 0), Some("Una nota\ncon <dos> & líneas".into()))?;
        e.set_comment(l, i, (3, 0), Some("Una nota a la vista".into()))?;
        e.show_comment(l, i, (3, 0), true)?;
        e.link(l, i, (1, 0), Some("https://example.org/?a=1&b=2".into()), Some("la web".into()))?;
        e.link(l, i, (2, 0), Some("#Hoja1!A1".into()), Some("la hoja".into()))
    }),
    ("validation", &[("<table:content-validation ", 3), ("Uno de la lista", 1)], &["Elige"], |e, l, i| {
        use spreadsheet::validation::{Class, Validation};
        put(e, l, i, &[("A1", "Elige")])?;
        let v = |class, op: &str, f1: &str, f2: &str| Validation { class, operator: op.into(), f1: f1.into(), f2: f2.into(), dropdown: true, blank: true, input: Some(("Elige".into(), "Uno de la lista".into())), error: Some(("Ojo".into(), "Eso <no> & punto".into())), ..Default::default() };
        e.validate(l, i, r("A2:A5"), Some(v(Class::List, "", "\"uno,dos & tres\"", "")))?;
        e.validate(l, i, r("B2:B5"), Some(v(Class::Whole, "between", "1", "10")))?;
        e.validate(l, i, r("C2:C5"), Some(v(Class::Own, "", "LEN(C2)<5", "")))?;
        e.validate(l, i, r("D2:D5"), Some(v(Class::Date, "greaterThan", "46000", "")))
    }),
    ("conditional", &[("<calcext:conditional-format ", 5), ("<calcext:data-bar", 1), ("<calcext:color-scale", 1), ("<calcext:icon-set", 1)], &["Uds"], |e, l, i| {
        use spreadsheet::rules::{Definition, Format, NewRule, RuleSource};
        put(e, l, i, SALES)?;
        let look = Some(Format { fill: Some(0xFFC7CE), color: Some(0x9C0006), bold: true, ..Default::default() });
        let d = |kind: &str, op: &str, f: &[&str]| Definition { kind: kind.into(), operator: op.into(), formulas: f.iter().map(|s| s.to_string()).collect(), ..Default::default() };
        let v = [
            (d("cellIs", "between", &["5", "15"]), look.clone(), "C2:C5"),
            (d("expression", "", &["AND($C2>10,$A2<>\"<x>\")"]), look.clone(), "A2:A5"),
            (Definition { text: "Pe & <r>".into(), ..d("containsText", "containsText", &["NOT(ISERROR(SEARCH(\"Pe & <r>\",B2)))"]) }, look.clone(), "B2:B5"),
            (Definition { range: 2., ..d("top10", "", &[]) }, look.clone(), "D2:D5"),
            (d("duplicateValues", "", &[]), look, "E2:E5"),
            (Definition { colors: vec![0xFF0000, 0xFFFF00, 0x00FF00], ..d("colorScale", "", &[]) }, None, "F2:F5"),
            (Definition { colors: vec![0x638EC6], ..d("dataBar", "", &[]) }, None, "G2:G5"),
            (Definition { icons: "3TrafficLights1".into(), ..d("iconSet", "", &[]) }, None, "H2:H5"),
        ];
        e.conditional(l, i, v.into_iter().map(|(d, f, a)| NewRule { ranges: vec![r(a)], source: RuleSource::New(d, f) }).collect())
    }),
    ("filter", &[("<table:database-range ", 1), ("table:display-filter-buttons=\"true\"", 1), ("table:visibility=\"filter\"", 1)], &["Norte"], |e, l, i| {
        put(e, l, i, SALES)?;
        e.filter_values(l, i, Some(r("A1:C5")))?;
        e.filter_column(l, i, 0, Some(vec!["Norte".into(), "Este".into()]))?;
        use spreadsheet::filter::{Comparison, Condition, Criterion};
        e.filter_by(l, i, 2, Some(Criterion::Conditions { y: true, list: vec![Condition { op: Comparison::Greater, value: "5".into() }] }), None)
    }),
    ("table", &[("<table:database-range ", 1)], &["Zona"], |e, l, i| {
        put(e, l, i, SALES)?;
        e.create_table(l, i, r("A1:C5"), true, None)?;
        put(e, l, i, &[("E2", "=SUM(C2:C5)")])
    }),
    ("table-total", &[("<table:database-range ", 1)], &["Zona"], |e, l, i| {
        use spreadsheet::tables::Total;
        put(e, l, i, SALES)?;
        e.create_table(l, i, r("A1:C5"), true, None)?;
        let x = TableSettings::of(&l.sheets[i].tables[0]);
        e.set_table(l, i, 0, &TableSettings { totals: true, ..x })?;
        e.set_total(l, i, 0, 0, Total::Label("Total & <todo>".into()))?;
        let n = l.sheets[i].tables[0].name.clone();
        put(e, l, i, &[("E2", &format!("=SUM({n}[Uds])")), ("E3", &format!("=ROWS({n})"))])
    }),
    ("pivot", &[("<table:data-pilot-table ", 1)], &["Norte"], |e, l, i| {
        use spreadsheet::pivot::{Data, Definition, Function};
        put(e, l, i, SALES)?;
        let d = Definition { rows: vec![0], columns: vec![1], values: vec![Data::new(2, Function::Sum)], ..Definition::fresh(i, r("A1:C5")) };
        e.create_pivot(l, &d, Target::Cell(i, 0, 5)).map(drop)
    }),
    ("pivot-compact", &[("<table:data-pilot-table ", 1), (" loext:layout-mode=\"compact-layout\"", 2)], &["Norte"], |e, l, i| {
        use spreadsheet::pivot::{Data, Definition, Form, Function, Shape};
        put(e, l, i, SALES)?;
        let mut d = Definition { rows: vec![0, 1], values: vec![Data::new(2, Function::Sum)], form: Form { shape: Shape::Compact, blank: true, ..Form::default() }, ..Definition::fresh(i, r("A1:C5")) };
        d.style.paint = Some(("Style".into(), 0x336699));
        e.create_pivot(l, &d, Target::Cell(i, 0, 5)).map(drop)
    }),
    ("pivot-chart-slicers", &[("<table:data-pilot-table ", 1), ("<chart:chart ", 1)], &["Norte"], |e, l, i| {
        use spreadsheet::pivot::{Data, Definition, Function};
        put(e, l, i, SALES)?;
        let d = Definition { rows: vec![0], values: vec![Data::new(2, Function::Sum)], ..Definition::fresh(i, r("A1:C5")) };
        e.create_pivot(l, &d, Target::Cell(i, 0, 5))?;
        e.insert_pivot_chart(l, i, 0, 0)?;
        e.insert_slicers(l, &Of::Pivot { sheet: i, pivot: 0, fields: vec![0] }).map(drop)
    }),
    ("slicers", &[("<table:database-range ", 1)], &["Norte"], |e, l, i| {
        put(e, l, i, SALES)?;
        e.create_table(l, i, r("A1:C5"), true, None)?;
        let (_, v) = e.insert_slicers(l, &Of::Table { sheet: i, table: 0, columns: vec![0, 1] })?;
        e.choose_slicer(l, i, v[0], 1, false)
    }),
    ("charts", &[("<chart:chart ", 11)], &["Zona"], |e, l, i| {
        put(e, l, i, ZONES)?;
        for k in (0..ooxml::chart::preset::COUNT).filter(|k| *k != ooxml::chart::preset::SURFACE) {
            e.insert_chart(l, i, r("A1:D4"), k)?;
        }
        Ok(())
    }),
    ("surface", &[("<chart:chart ", 1)], &["Zona"], |e, l, i| {
        put(e, l, i, ZONES)?;
        e.insert_chart(l, i, r("A1:D4"), ooxml::chart::preset::SURFACE).map(drop)
    }),
    ("chart-looks", &[("<chart:chart ", 1), ("Título &amp; &lt;más&gt;", 1)], &["Zona"], |e, l, i| {
        put(e, l, i, SALES)?;
        let k = e.insert_chart(l, i, r("B1:C5"), 0)?;
        let Content::Chart(g) = &l.sheets[i].objects[k].content else { return Err("not a chart".into()) };
        let mut g = (**g).clone();
        // As the dialog does: what is typed no longer follows a cell.
        (g.title, g.title_ref) = (Some("Título & <más>".into()), None);
        for s in g.series_mut() {
            s.trends.push(ooxml::chart::Trend::new(ooxml::chart::TrendKind::Linear));
        }
        e.set_chart(l, i, k, &g)
    }),
    ("pictures", &[("<draw:image", 2)], &["Foto"], |e, l, i| {
        put(e, l, i, &[("A1", "Foto")])?;
        e.insert_image(l, i, (2, 1), PNG.to_vec(), "png", (80, 60))?;
        e.insert_picture(l, i, (8, 1), PNG.to_vec(), Some(SVG.to_vec()), "png", (80, 40)).map(drop)
    }),
    ("shapes", &[("Dentro", 6), ("<draw:custom-shape ", 6), ("<draw:line |<draw:connector |<draw:custom-shape ", 8)], &["Dentro"], |e, l, i| {
        put(e, l, i, &[("A1", "Formas")])?;
        for (k, p) in ["rect", "ellipse", "diamond", "rightArrow", "wedgeRoundRectCallout", "star5", "line", "straightConnector1"].into_iter().enumerate() {
            let mut s = shapes::Shape::new(p);
            if !s.line {
                s.text = "Dentro & <x>\ny otra".into();
            }
            s.rotation = 15. * k as f32;
            s.flip = (k % 2 == 1, false);
            s.heads.1 = s.line;
            e.insert_shape(l, i, [200., 140. * k as f64, 120., 70.], &s)?;
        }
        Ok(())
    }),
    ("sparklines", &[("<calcext:sparkline ", 3)], &["Mini"], |e, l, i| {
        use spreadsheet::sparklines::{Class, Group};
        put(e, l, i, &[("A1", "1"), ("B1", "-2"), ("C1", "3"), ("A2", "4"), ("B2", "5"), ("C2", "2"), ("A4", "Mini")])?;
        e.insert_sparklines(l, i, r("E1:E2"), (i, r("A1:C2")), &Group { class: Class::Column, negative: Some(0xFF0000), min: Some(-4.), ..Default::default() })?;
        e.insert_sparklines(l, i, r("F1"), (i, r("A1:C1")), &Group::default())
    }),
    ("arrays", &[("table:number-matrix-rows-spanned", 1)], &["Matriz"], |e, l, i| {
        put(e, l, i, &[("A1", "1"), ("A2", "2"), ("A3", "3"), ("A5", "Matriz")])?;
        e.write_array(l, i, r("C1:C3"), "=A1:A3*2")?;
        // One that spills, as in Excel.
        put(e, l, i, &[("E1", "=SORT(A1:A3;1;-1)")])
    }),
    ("data-table", &[("MULTIPLE.OPERATIONS", 1)], &["Prueba"], |e, l, i| {
        put(e, l, i, &[("A1", "2"), ("A2", "5"), ("A4", "Prueba"), ("D1", "=A1*10+A2"), ("C2", "1"), ("C3", "2")])?;
        e.insert_data_table(l, i, r("C1:D3"), None, Some((0, 0)))
    }),
    ("scenarios", &[("<table:scenario ", 2)], &["Escenario"], |e, l, i| {
        put(e, l, i, &[("A1", "Escenario"), ("B2", "2"), ("B3", "3")])?;
        e.save_scenario(l, i, "Bajo & <uno>", "el «peor»", &[r("B2:B3")])?;
        put(e, l, i, &[("B2", "7")])?;
        e.save_scenario(l, i, "Alto", "", &[r("B2:B3")])
    }),
    ("custom-views", &[("table:visibility=\"filter\"", 2)], &["Norte", "Uva"], |e, l, i| {
        use spreadsheet::{filter::Criterion, views::Look};
        put(e, l, i, SALES)?;
        let looks: Vec<Look> = l.sheets.iter().map(|_| Look { zoom: 1.2, paged: true, origin: (0, 0), panes: Default::default(), selected: r("B2:C3") }).collect();
        e.save_view(l, "Todo & <más>", true, i, &looks)?;
        e.filter_by(l, i, 0, Some(Criterion::Values(["norte".to_string()].into())), Some(r("A1:C5")))?;
        e.show_rows(l, i, true, &[(7, 9)], false)?;
        e.show_rows(l, i, false, &[(4, 5)], false)?;
        e.freeze(l, i, 1, 0)?;
        e.save_view(l, "Norte", true, i, &looks)
    }),
    ("names", &[("<table:named-range ", 1), ("<table:named-expression ", 1)], &["Nombres"], |e, l, i| {
        put(e, l, i, &[("A1", "Nombres"), ("A2", "4")])?;
        let n = l.sheets[i].name.clone();
        e.define_name(l, None, &format!("Total_{i}"), None, &format!("='{n}'!$A$2:$A$3"))?;
        e.define_name(l, None, "IVA", Some(i), "=21%")?;
        put(e, l, i, &[("B2", &format!("=SUM(Total_{i})*IVA"))])
    }),
    ("outline", &[("<table:table-row-group", 2), ("table:formula=", 2)], &["Norte"], |e, l, i| {
        put(e, l, i, &[("A1", "Zona"), ("B1", "Uds"), ("A2", "Norte"), ("B2", "1"), ("A3", "Norte"), ("B3", "2"), ("A4", "Sur"), ("B4", "3")])?;
        e.subtotals(l, i, &outline::Subtotals { range: r("A1:B4"), by: 0, function: 9, columns: vec![1], sort: false, breaks: false, more: vec![] })?;
        e.group(l, i, false, 3, 4, true)?;
        e.detail(l, i, false, 5, false)
    }),
    ("page", &[("Cabecera", 1), ("<table:table-header-rows", 1), ("table:print-ranges=", 1), ("landscape", 1), ("fo:break-before=\"page\"", 1)], &["Página"], |e, l, i| {
        use spreadsheet::pages::{PageLook, PageSize};
        let p = |a: &str, b: &str| (a.to_string(), b.to_string());
        for f in 0..30 {
            e.write(l, i, vec![(f, 0, format!("Página {f}"))])?;
        }
        e.headers_and_footers(l, i, p("&LCabecera && <1>&C&A&R&D", "&CPágina &P de &N"), Some(p("&CPar", "")), Some(p("", "&R&F")))?;
        e.set_pages(l, i, PageSize { fit: None, scale: 0.8, rows: Some((0, 0)), cols: Some((0, 0)) }, PageLook { gridlines: true, headings: true, centered: (true, false), across: true, first_page: Some(3), comments: true, notes_in_place: false, without: [true, false, false, false] })?;
        e.page(l, i, ooxml::paper::Page::Rotated(true))?;
        e.set_print_area(l, i, Some(r("A1:C30")))?;
        e.page_break(l, i, true, 10, true)
    }),
    ("protection", &[("table:protected=\"true\"", 1)], &["Cerrado"], |e, l, i| {
        put(e, l, i, &[("A1", "Cerrado")])?;
        e.protect_sheet(l, i, "clave", Default::default())
    }),
    ("tabs", &[("tab-color", 1), ("table:display=\"false\"", 1)], &["Pestañas"], |e, l, i| {
        put(e, l, i, &[("A1", "Pestañas")])?;
        e.tab_color(l, i, Some(0xCC0000))?;
        let k = e.add_sheet(l, i)?;
        e.rename(l, k, &format!("L'hoja & <{k}>"))?;
        put(e, l, k, &[("A1", "escondida")])?;
        put(e, l, i, &[("A2", &format!("='L''hoja & <{k}>'!A1"))])?;
        e.hide_sheet(l, k, true)
    }),
    ("merged", &[("table:number-rows-spanned=\"3\"", 1), ("table:number-columns-spanned=\"3\"", 1), ("table:visibility=\"collapse\"", 2)], &["Grupo", "Centrado"], |e, l, i| {
        // Groups down and across, a long text in one of them, and a row and a column that are hidden.
        use spreadsheet::styles::{HAlign, VAlign};
        put(e, l, i, &[("A1", "Grupo"), ("B1", "uno"), ("B2", "dos"), ("B3", "tres"), ("A5", "Centrado & largo que no cabe en una sola columna"), ("D1", "tapada"), ("E1", "vista"), ("A8", "oculta"), ("A9", "última")])?;
        e.merge(l, i, r("A1:A3"))?;
        e.merge(l, i, r("A5:C6"))?;
        e.style(l, i, r("A1:C6"), &|_, _| vec![Restyle::HAlign(HAlign::Center), Restyle::VAlign(VAlign::Center), Restyle::Fit(true)])?;
        e.show_rows(l, i, true, &[(7, 7)], false)?;
        e.show_rows(l, i, false, &[(3, 3)], false)
    }),
    ("budget", &[("office:value-type=\"currency\"|office:value-type=\"float\"", 1)], &["Presupuesto", "Importe"], |e, l, i| {
        // A sheet as people make them: a merged title, headers with fill, borders, money, dates,
        // percentages and totals, printed in one page of width.
        use spreadsheet::styles::{HAlign, Stroke, VAlign};
        e.width(l, i, 0, 5, 80.)?;
        e.width(l, i, 1, 1, 160.)?;
        put(e, l, i, &[("A1", "Presupuesto de la reforma"), ("A2", "Fecha"), ("B2", "Concepto"), ("C2", "Uds"), ("D2", "Precio"), ("E2", "Importe"), ("F2", "Parte")])?;
        for f in 0..30u32 {
            let n = f + 3;
            e.write(l, i, vec![(f + 2, 0, format!("{}/4/2026", f % 28 + 1)), (f + 2, 1, format!("Partida {}", f + 1)), (f + 2, 2, (f % 7 + 1).to_string()), (f + 2, 3, format!("{},25", f * 13 + 4)), (f + 2, 4, format!("=C{n}*D{n}")), (f + 2, 5, format!("=E{n}/E$33"))])?;
        }
        put(e, l, i, &[("A33", "Total"), ("C33", "=SUM(C3:C32)"), ("E33", "=SUM(E3:E32)"), ("F33", "=SUM(F3:F32)"), ("B35", "Una explicación larga que ocupa varias líneas dentro de su celda, porque lleva el ajuste de texto puesto."), ("A36", "=IF(E33>1000;\"Hay que pedir permiso\";\"Vale\")"), ("A37", "=TODAY()-TODAY()"), ("B37", "=TEXT(DATE(2026;4;3);\"dd/mm/yyyy\")"), ("C37", "=COUNTIF(C3:C32;\">3\")"), ("D37", "=AVERAGE(D3:D32)")])?;
        let line = Some((Stroke::Thin, 0x808080));
        for (a, v) in [
            ("A1", vec![Restyle::Bold(true), Restyle::Size(16.), Restyle::HAlign(HAlign::Center)]),
            ("A2:F2", vec![Restyle::Bold(true), Restyle::Color(Some(0xFFFFFF)), Restyle::Fill(Some(0x1F4E79)), Restyle::HAlign(HAlign::Center)]),
            ("A2:F33", [BorderSide::Left, BorderSide::Right, BorderSide::Up, BorderSide::Down].map(|s| Restyle::Border(s, line)).to_vec()),
            ("A3:A32", vec![Restyle::Format("dd/mm/yyyy".into())]),
            ("D3:E33", vec![Restyle::Format("#,##0.00 \"€\"".into())]),
            ("F3:F33", vec![Restyle::Format("0.0%".into())]),
            ("A33:F33", vec![Restyle::Bold(true), Restyle::Fill(Some(0xDDEBF7))]),
            ("B35", vec![Restyle::Fit(true), Restyle::VAlign(VAlign::Top)]),
        ] {
            e.style(l, i, r(a), &|_, _| v.clone())?;
        }
        e.merge(l, i, r("A1:F1"))?;
        e.fit_to_pages(l, i, Some((1, 0)), 1.)
    }),
    ("number-formats", &[], &["Código"], |e, l, i| {
        put(e, l, i, &[("A1", "Código"), ("B1", "Positivo"), ("C1", "Negativo"), ("D1", "Cero")])?;
        for (k, f) in ["0", "0.00", "#,##0", "#,##0.00", "0%", "0.00%", "0.00E+00", "# ?/?", "#,##0.00 \"€\"", "#,##0 \"€\";[Red]-#,##0 \"€\"", "_-* #,##0.00 \"€\"_-;-* #,##0.00 \"€\"_-;_-* \"-\"?? \"€\"_-;_-@_-", "$#,##0.00", "d/m/yy", "dd/mm/yyyy", "d-mmm-yy", "mmmm yyyy", "ddd d mmm", "h:mm", "h:mm:ss", "[h]:mm", "h:mm AM/PM", "dd/mm/yyyy hh:mm", "000000", "0.0,\" mil\"", "+0;-0;\"nada\"", "@"].iter().enumerate() {
            let f0 = k as u32 + 1;
            // Dates have no negative ones.
            let date = f.contains(['d', 'h', 'y']);
            e.write(l, i, vec![(f0, 0, format!("'{f}")), (f0, 1, "1234.567".replace('.', ",")), (f0, 2, if date { "45000,75".into() } else { "-1234,567".into() }), (f0, 3, "0".into())])?;
            e.style(l, i, spreadsheet::Range { f0, c0: 1, f1: f0, c1: 3 }, &|_, _| vec![Restyle::Format(f.to_string())])?;
        }
        e.width(l, i, 0, 0, 240.)?;
        e.width(l, i, 1, 3, 110.)
    }),
    ("diagrams", &[("<draw:connector ", 6), ("<draw:g ", 9)], &["Dirección", "Ventas & más"], |e, l, i| {
        use ooxml::diagram::{from_lines, Diagram, Kind};
        for (k, kind) in Kind::ALL.into_iter().enumerate() {
            let d = Diagram { kind, items: from_lines(crate::LIST) };
            e.put_diagram(l, i, None, &d, &d.lay_out((390., 210.), 16., &mut crate::width), [20., [20., 320., 620., 1100., 1400., 2200., 2500., 3250., 3550.][k], 520., 280.])?;
        }
        Ok(())
    }),
];

fn made(all: &[Feature]) -> Result<Vec<u8>, String> {
    let q = spreadsheet::blank::template("Hoja1");
    let mut l = Workbook::from_package(&mut { spreadsheet::blank::template("Hoja1") }, &mut |_| {}).map_err(|e| e.to_string())?;
    let mut e = Editor::from_package(q).map_err(|e| e.to_string())?;
    for (k, (name, _, _, f)) in all.iter().enumerate() {
        let last = l.sheets.len() - 1;
        let i = if k == 0 { 0 } else { e.add_sheet(&mut l, last)? };
        f(&mut e, &mut l, i).map_err(|x| format!("{name}: {x}"))?;
    }
    e.bytes(&l)
}

/// One workbook per feature, and one with all of them, each in its sheet.
pub fn samples() -> Vec<Sample> {
    crate::gather(FEATURES.iter().map(|f| (f.0, f.1, f.2)).collect(), &|k| match k {
        Some(k) => made(&FEATURES[k..=k]),
        None => made(FEATURES),
    })
}
