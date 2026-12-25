//! Data > Forecast sheet: a new sheet with the data, what comes next with its limits, and a chart.
//! What is forecast are formulas, as in Excel: the data can be corrected afterwards.
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::labels::label;
use crate::{Range, Workbook};
use ooxml::chart::preset;

/// Each row still to come is a search over all the points.
const MAX_POINTS: usize = 5_000;
pub const MAX_AHEAD: usize = 500;

#[derive(Clone, Debug)]
pub struct Forecast {
    /// The first row has titles.
    pub titles: bool,
    /// Steps to come.
    pub ahead: usize,
    /// Of the limits: 0.95.
    pub confidence: f64,
    /// Steps of a season: 0 without seasons, `None` to find it out.
    pub season: Option<usize>,
}

impl Workbook {
    /// The season to offer for the dates of the first column of `r`.
    pub fn season_of(&self, sheet: usize, r: Range, titles: bool) -> Option<usize> {
        let h = self.sheets.get(sheet)?;
        // Numbers that are no dates have no weeks nor months.
        let top = r.f0 + titles as u32;
        if !self.styles.format(h.style(top, r.c0)).is_date() {
            return None;
        }
        let last = r.f1.min(h.used.0.max(1) - 1).min(top + MAX_POINTS as u32);
        let x: Vec<f64> = (top..=last).filter_map(|f| self.number_at(sheet, f, r.c0)).collect();
        crate::eval::usual_season(&x, self.f1904)
    }
}
impl Editor {
    /// `r`: when, in its first column, and how much, in the second one. Returns the new sheet.
    pub fn forecast_sheet(&mut self, l: &mut Workbook, sheet: usize, r: Range, o: &Forecast) -> R<usize> {
        let h = l.sheets.get(sheet).ok_or("No existe esa hoja")?.clone();
        if self.is_csv() {
            return Err("Un CSV solo tiene una hoja: guárdalo como Excel u ODS".into());
        }
        if r.c1 != r.c0 + 1 {
            return Err("Elige dos columnas: las fechas y los valores".into());
        }
        if !(1..=MAX_AHEAD).contains(&o.ahead) {
            return Err("Escribe cuántos periodos prever, de 1 a 500".into());
        }
        if !(o.confidence > 0. && o.confidence < 1.) {
            return Err("La confianza va de 1 a 99".into());
        }
        let last = r.f1.min(h.used.0.max(1) - 1);
        let top = r.f0 + o.titles as u32;
        if last.saturating_sub(top) as usize >= MAX_POINTS * 2 {
            return Err("Son demasiados datos para una previsión".into());
        }
        let mut points: Vec<(f64, f64)> = (top..=last).filter_map(|f| Some((l.number_at(sheet, f, r.c0)?, l.number_at(sheet, f, r.c1)?))).collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        if points.len() > MAX_POINTS {
            return Err("Son demasiados datos para una previsión".into());
        }
        if points.len() < 3 {
            return Err("Hacen falta al menos tres fechas con su valor".into());
        }
        if o.season.is_some_and(|k| k > 1 && points.len() < 2 * k) {
            return Err("Hacen falta datos de dos temporadas enteras".into());
        }
        let xs: Vec<f64> = points.iter().map(|p| p.0).collect();
        let next = crate::eval::steps_after(&xs, l.f1904, o.ahead).ok_or("Las fechas tienen que ir a pasos iguales, sin que falten muchas")?;
        let styles = [r.c0, r.c1].map(|c| Some(h.style(top, c)));
        let title = |c: u32, k: &'static str| {
            let t = if o.titles { l.visible(&h, r.f0, c) } else { String::new() };
            if t.trim().is_empty() { label(k).to_string() } else { t }
        };
        let text = |t: String| Some(Content::from_value(Value::Txt(t.as_str().into())));
        let number = |x: f64| Some(Content::from_value(Value::Num(x)));
        let names = [title(r.c0, "Fecha"), title(r.c1, "Valores"), label("Previsión").to_string(), label("Límite inferior").to_string(), label("Límite superior").to_string()];
        let mut v: Vec<_> = names.into_iter().enumerate().map(|(c, t)| (0, c as u32, text(t), None)).collect();
        for (f, p) in points.iter().enumerate() {
            v.extend([(f as u32 + 1, 0, number(p.0), styles[0]), (f as u32 + 1, 1, number(p.1), styles[1])]);
        }
        let n = points.len() as u32;
        // The lines of what is to come start where the data end.
        v.extend((2..5).map(|c| (n, c, Some(Content { formula: Some(format!("$B${}", n + 1)), ..Content::empty() }), styles[1])));
        let season = o.season.unwrap_or(1);
        for (k, x) in next.iter().enumerate() {
            let f = n + 1 + k as u32;
            let row = f + 1;
            let data = format!("$B$2:$B${0},$A$2:$A${0}", n + 1);
            let interval = format!("_xlfn.FORECAST.ETS.CONFINT(A{row},{data},{},{season},1)", o.confidence);
            let formulas = [format!("_xlfn.FORECAST.ETS(A{row},{data},{season},1)"), format!("C{row}-{interval}"), format!("C{row}+{interval}")];
            v.push((f, 0, number(*x), styles[0]));
            v.extend(formulas.into_iter().enumerate().map(|(c, t)| (f, c as u32 + 2, Some(Content { formula: Some(t), ..Content::empty() }), styles[1])));
        }
        let end = n + o.ahead as u32;
        self.whole(l, (sheet, r), |s, l| {
            let i = s.unrecorded(|s| s.report(l, sheet, label("Previsión"), v, &[110., 110., 110., 130., 130.]))?;
            if l.styles.format(h.style(top, r.c1)).is_general() {
                s.unrecorded(|s| s.style(l, i, Range { f0: n, c0: 2, f1: end, c1: 4 }, &|_, _| vec![crate::Restyle::Format("0.00".into())]))?;
            }
            let g = crate::edit_chart::chart_of_pivot(l, &l.sheets[i], Range { f0: 0, c0: 0, f1: end, c1: 4 }, &[], preset::LINES)?;
            s.unrecorded(|s| s.add_chart(l, i, Range { f0: 0, c0: 0, f1: end, c1: 4 }, &g))?;
            Ok(i)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    const USUAL: Forecast = Forecast { titles: true, ahead: 4, confidence: 0.95, season: None };
    fn months(n: u32) -> (Workbook, Editor) {
        let (mut l, mut e) = workbook(&["Mes;Ventas"]);
        let v = (0..n).flat_map(|k| [(k + 1, 0, format!("=FECHA(2025;{};15)", k + 1)), (k + 1, 1, format!("{}", 100 + k * 10 + [0, 30, 5][k as usize % 3] + k * k % 7))]).collect();
        e.write(&mut l, 0, v).unwrap();
        (l, e)
    }

    /// Months go on by months, the formulas have values, and it is saved and undone in one step.
    #[test]
    fn months_to_come() {
        let (mut l, mut e) = months(12);
        let r = Range::read("A1:B13").unwrap();
        let i = e.forecast_sheet(&mut l, 0, r, &USUAL).unwrap();
        let at = |l: &Workbook, f: u32, c: u32| l.number_at(i, f, c).unwrap();
        let day = |l: &Workbook, f: u32| ooxml::format::date(at(l, f, 0) as i64, l.f1904);
        assert_eq!([13, 14, 16].map(|f| (day(&l, f).0, day(&l, f).1, day(&l, f).2)), [(2026, 1, 15), (2026, 2, 15), (2026, 4, 15)]);
        assert_eq!((at(&l, 12, 1), at(&l, 12, 2)), (at(&l, 12, 4), at(&l, 12, 3)));
        for f in 13..17 {
            assert!(at(&l, f, 3) < at(&l, f, 2) && at(&l, f, 2) < at(&l, f, 4), "{f}");
        }
        assert!((at(&l, 13, 2) - 220.).abs() < 25., "{}", at(&l, 13, 2));
        assert_eq!(l.visible(&l.sheets[i], 0, 1), "Ventas");
        assert_eq!(l.sheets[i].objects.len(), 1);
        let crate::Content::Chart(g) = &l.sheets[i].objects[0].content else { panic!() };
        assert_eq!(g.series().count(), 4);
        let n = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!((n.sheets[i].objects.len(), n.number_at(i, 16, 2)), (1, l.number_at(i, 16, 2)));
        // With the name that Excel and LibreOffice look for in a file.
        assert!([2, 3].iter().all(|c| n.sheets[i].formula(16, *c).unwrap().contains("_xlfn.FORECAST.ETS")));
        assert_eq!(l.visible(&l.sheets[i], 13, 2).split(',').nth(1).map(str::len), Some(2));
        e.undo(&mut l, false).unwrap();
        assert_eq!((l.sheets.len(), l.season_of(0, r, true)), (1, None));
        // The data are corrected in the sheet, and it is worked out again.
        e.undo(&mut l, true).unwrap();
        let before = at(&l, 13, 2);
        e.write(&mut l, i, vec![(12, 1, "900".into())]).unwrap();
        assert!(at(&l, 13, 2) > before && at(&l, 12, 2) == 900.);
    }
    /// Two years of months have a season of twelve, and it is seen in what comes next.
    #[test]
    fn the_season_of_months() {
        let (mut l, mut e) = months(24);
        let r = Range::read("A1:B25").unwrap();
        assert_eq!(l.season_of(0, r, true), Some(12));
        let v = (0..24).map(|k| (k + 1, 1, format!("{}", if k % 12 == 6 { 300 } else { 100 + k % 3 }))).collect();
        e.write(&mut l, 0, v).unwrap();
        let i = e.forecast_sheet(&mut l, 0, r, &Forecast { ahead: 12, season: Some(12), ..USUAL }).unwrap();
        let high: Vec<bool> = (25..37).map(|f| l.number_at(i, f, 2).unwrap() > 200.).collect();
        assert_eq!(high.iter().position(|x| *x), Some(6));
        assert_eq!(high.iter().filter(|x| **x).count(), 1);
    }
    /// Years as numbers, and what cannot be forecast.
    #[test]
    fn numbers_and_faults() {
        let (mut l, mut e) = workbook(&["2020;5", "2021;7", "2022;8", "2023;11"]);
        let r = Range::read("A1:B4").unwrap();
        let bare = Forecast { titles: false, season: Some(0), ..USUAL };
        let i = e.forecast_sheet(&mut l, 0, r, &bare).unwrap();
        assert_eq!([5, 8].map(|f| l.number_at(i, f, 0)), [Some(2024.), Some(2027.)]);
        assert!(l.number_at(i, 8, 2).unwrap() > 13.);
        for bad in [Forecast { ahead: 0, ..bare.clone() }, Forecast { ahead: 501, ..bare.clone() }, Forecast { confidence: 1., ..bare.clone() }, Forecast { season: Some(3), ..bare.clone() }] {
            assert!(e.forecast_sheet(&mut l, 0, r, &bad).is_err());
        }
        assert!(e.forecast_sheet(&mut l, 0, Range::read("A1:C4").unwrap(), &bare).is_err());
        assert!(e.forecast_sheet(&mut l, 0, Range::read("F1:G4").unwrap(), &bare).is_err());
        e.write(&mut l, 0, vec![(3, 0, "2040".into())]).unwrap();
        assert!(e.forecast_sheet(&mut l, 0, r, &bare).is_err());
        assert_eq!(l.sheets.len(), 2);
    }
    /// The most points and the most steps there can be.
    #[test]
    fn the_largest_one() {
        let (mut l, mut e) = workbook(&[""]);
        let v = (0..5000).flat_map(|k| [(k, 0, format!("{}", k + 1)), (k, 1, format!("{}", k % 7 + k / 10))]).collect();
        e.write(&mut l, 0, v).unwrap();
        let t = testdir::CpuTimer::start();
        let i = e.forecast_sheet(&mut l, 0, Range::read("A1:B5000").unwrap(), &Forecast { titles: false, ahead: 500, season: Some(7), ..USUAL }).unwrap();
        eprintln!("{:?}", t.elapsed());
        assert!(t.elapsed().as_secs_f64() < 20., "{:?}", t.elapsed());
        assert!(l.number_at(i, 5500, 4).is_some());
    }
}
