//! A chart from the rows of numbers that somebody gives.
use super::*;
use ooxml::chart::{data, preset, Chart};
use ooxml::theme::Theme;

/// Which of the kinds that are offered it is.
pub fn kind(a: &Json) -> usize {
    match a.get("kind").str().unwrap_or_default() {
        "bar" => preset::BARS,
        "line" => preset::LINES,
        "area" => preset::AREAS,
        "pie" => preset::PIE,
        "doughnut" => preset::RING,
        "scatter" => preset::SCATTER,
        "radar" => preset::RADAR,
        _ => preset::COLUMNS,
    }
}
/// What the title and the legend are, if somebody says one or there is nothing to tell apart.
pub fn dress(g: &mut Chart, title: Option<&str>) {
    g.title_ref = None;
    g.title = title.filter(|t| !t.trim().is_empty()).map(String::from);
    g.no_title = g.title.is_none();
    if !g.lists_points() && g.series().count() < 2 {
        g.legend = None;
    }
}
/// The chart, and the workbook with its data that goes inside the document.
pub fn made(a: &Json, theme: &Theme) -> Result<(Chart, Vec<u8>), String> {
    let kind = kind(a);
    let rows = grid(a, "data");
    let wide = rows.first().map_or(0, |r| r.len());
    if rows.iter().any(|r| r.len() != wide) {
        return Err(format!("All the rows of data must have the same length: the first one has {wide} cells."));
    }
    if matches!(kind, preset::PIE | preset::RING) && wide != 2 {
        return Err("This kind of chart has one series: each row of data has a category and a value.".into());
    }
    let xy = kind == preset::SCATTER;
    let mut t = data::Table::default();
    for (i, r) in rows.iter().enumerate() {
        let cell = |(k, x): (usize, &Json)| match x {
            Json::Null => Ok(data::Value::Blank),
            // The first row and the first column are names, also those that look like a number.
            Json::Str(s) if i == 0 || k == 0 && !xy => Ok(data::Value::Text(s.clone())),
            Json::Str(s) if s.is_empty() => Ok(data::Value::Blank),
            Json::Str(_) => Err(format!("The value at row {} and column {} of data must be a number.", i + 1, k + 1)),
            x if i == 0 || k == 0 && !xy => Ok(data::Value::Text(x.text())),
            x => Ok(x.num().map_or(data::Value::Blank, data::Value::Number)),
        };
        t.rows.push(r.iter().enumerate().map(cell).collect::<Result<_, _>>()?);
    }
    t.columns = (0..wide).map(|k| if k > 0 { data::Column::Values(k - 1) } else if xy { data::Column::Across(0) } else { data::Column::Categories }).collect();
    let mut g = preset::sample(kind, &["", "", ""], &["", "", "", ""], theme);
    data::apply(&mut g, &t, data::SHEET);
    dress(&mut g, a.get("title").str());
    let book = data::book(&t.rows).map_err(|e| e.to_string())?;
    Ok((g, book))
}
