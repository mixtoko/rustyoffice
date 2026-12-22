//! Fill handle helpers: the lists that continue (weekdays and months, in Spanish and English,
//! full and short, and the other languages of the program), which also serve as custom sort orders, and filling by copying.
use crate::edit::Editor;
use crate::eval::Value;
use crate::edit::MAX_CELLS;
use crate::{functions, Workbook, Range};

/// Lists that the fill handle continues and that sorting can follow.
pub const LISTS: &[&[&str]] = &[
    &["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
    &["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
    &["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    &["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
    &["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
    &["mon", "tue", "wed", "thu", "fri", "sat", "sun"],
    &["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"],
    &["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"],
    &["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
    &["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    &["montag", "dienstag", "mittwoch", "donnerstag", "freitag", "samstag", "sonntag"],
    &["mo", "di", "mi", "do", "fr", "sa", "so"],
    &["januar", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember"],
    &["lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato", "domenica"],
    &["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
    &["segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado", "domingo"],
    &["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
    &["dilluns", "dimarts", "dimecres", "dijous", "divendres", "dissabte", "diumenge"],
    &["gener", "febrer", "març", "abril", "maig", "juny", "juliol", "agost", "setembre", "octubre", "novembre", "desembre"],
    &["luns", "martes", "mércores", "xoves", "venres", "sábado", "domingo"],
    &["xaneiro", "febreiro", "marzo", "abril", "maio", "xuño", "xullo", "agosto", "setembro", "outubro", "novembro", "decembro"],
    &["astelehena", "asteartea", "asteazkena", "osteguna", "ostirala", "larunbata", "igandea"],
    &["urtarrila", "otsaila", "martxoa", "apirila", "maiatza", "ekaina", "uztaila", "abuztua", "iraila", "urria", "azaroa", "abendua"],
    &["maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag", "zondag"],
    &["januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus", "september", "oktober", "november", "december"],
    &["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"],
    &["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"],
];

/// Position of a text in a list, ignoring case; `only` restricts the search to that list.
pub fn find(text: &str, only: Option<usize>) -> Option<(usize, usize)> {
    let t = text.trim().to_lowercase();
    if t.is_empty() || t.len() > 16 {
        return None;
    }
    order().into_iter().filter(|i| only.is_none_or(|o| o == *i)).find_map(|i| LISTS[i].iter().position(|x| *x == t).map(|p| (i, p)))
}
/// The lists, those of the language in use first: "abril" goes on differently in each one.
fn order() -> Vec<usize> {
    use ooxml::regional::{Language::*, Regional};
    let c = ooxml::regional::current();
    let own = match c.language {
        _ if c.regional == Regional::GlEs => 19..21,
        _ if c.regional == Regional::EuEs => 21..23,
        _ if c.regional == Regional::NlNl => 23..25,
        _ if c.regional == Regional::PlPl => 25..27,
        Es => 0..4,
        En => 4..8,
        Fr => 8..10,
        De => 10..13,
        It => 13..15,
        Pt | PtBr => 15..17,
        Ca => 17..19,
    };
    own.clone().chain((0..LISTS.len()).filter(move |i| !own.contains(i))).collect()
}

/// Writes `word` with the capitalisation of `like`.
fn cased(word: &str, like: &str) -> String {
    let letters: Vec<char> = like.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        word.to_uppercase()
    } else if letters.first().is_some_and(|c| c.is_uppercase()) {
        let mut c = word.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    } else {
        word.to_string()
    }
}

/// A list series taken from the cells a fill starts from.
pub(crate) struct Series {
    list: usize,
    first: i64,
    step: i64,
    like: String,
}
impl Series {
    /// All the cells are texts of the same list at a constant distance (one text goes one by one).
    pub(crate) fn of(texts: &[Option<&str>]) -> Option<Series> {
        let first = texts.first().copied().flatten()?;
        // A short Spanish "mar" is martes or marzo: the list where all of them are decides.
        order().into_iter().find_map(|list| {
            let (_, p0) = find(first, Some(list))?;
            let mut pos = vec![p0 as i64];
            for t in &texts[1..] {
                pos.push(find((*t)?, Some(list))?.1 as i64);
            }
            let n = LISTS[list].len() as i64;
            let step = if pos.len() == 1 { 1 } else { (pos[1] - pos[0]).rem_euclid(n) };
            if pos.windows(2).any(|w| (w[1] - w[0]).rem_euclid(n) != step) {
                return None;
            }
            Some(Series { list, first: p0 as i64, step, like: first.to_string() })
        })
    }
    /// The text `d` cells away from the first.
    pub(crate) fn at(&self, d: i64) -> String {
        let l = LISTS[self.list];
        cased(l[(self.first + self.step * d).rem_euclid(l.len() as i64) as usize], &self.like)
    }
}

impl Editor {
    /// The fill handle dragged with Ctrl, as in Excel: what would be a series is copied (formulas
    /// with their relative references moved), and a single number counts up by one instead.
    pub fn fill_copy(&mut self, l: &mut Workbook, i: usize, from: Range, to: Range) -> Result<(), String> {
        let vertical = to.c0 == from.c0 && to.c1 == from.c1;
        if (to.f1 - to.f0 + 1) as u64 * (to.c1 - to.c0 + 1) as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let (a0, a1, b0, b1) = if vertical { (from.f0, from.f1, to.f0, to.f1) } else { (from.c0, from.c1, to.c0, to.c1) };
        let n = (a1 - a0 + 1) as i64;
        let mut v = vec![];
        for x in if vertical { from.c0..=from.c1 } else { from.f0..=from.f1 } {
            let pos = |k: u32| if vertical { (k, x) } else { (x, k) };
            for k in (b0..a0).chain(a1 + 1..=b1) {
                let d = k as i64 - a0 as i64;
                let s = pos(a0 + d.rem_euclid(n) as u32);
                let mut c = Self::content(l, i, s.0, s.1);
                let m = d - d.rem_euclid(n);
                if let (Value::Num(x), None, 1) = (&c.value, &c.formula, n) {
                    c = crate::edit::Content::from_value(Value::Num(x + d as f64));
                } else if let Some(t) = &c.formula {
                    c.formula = Some(if vertical { functions::shift(t, m, 0) } else { functions::shift(t, 0, m) });
                    c.value = Value::Empty;
                }
                let (f, q) = pos(k);
                if !l.sheets[i].filtered(f) {
                    v.push((f, q, Some(c), Some(l.sheets[i].style(s.0, s.1))));
                }
            }
        }
        self.change(l, i, v, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_continue_with_their_case() {
        let s = Series::of(&[Some("Lunes")]).unwrap();
        assert_eq!((s.at(1), s.at(6), s.at(7), s.at(-1)), ("Martes".into(), "Domingo".into(), "Lunes".into(), "Domingo".into()));
        let s = Series::of(&[Some("JAN"), Some("MAR")]).unwrap();
        assert_eq!((s.at(2), s.at(5)), ("MAY".into(), "NOV".into()));
        let s = Series::of(&[Some("mar"), Some("abr")]).unwrap();
        assert_eq!(s.at(2), "may");
        assert!(Series::of(&[Some("enero"), Some("marzo"), Some("abril")]).is_none());
        assert!(Series::of(&[Some("enero"), None]).is_none());
        assert!(Series::of(&[Some("Factura")]).is_none());
        assert_eq!(find("Miércoles", None), Some((0, 2)));
        // A text that is in two languages goes on in the one all of them are in.
        let s = Series::of(&[Some("Gener"), Some("Febrer")]).unwrap();
        assert_eq!((s.at(2), s.at(11)), ("Març".into(), "Desembre".into()));
        assert_eq!(Series::of(&[Some("Donnerstag")]).unwrap().at(1), "Freitag");
        assert_eq!(Series::of(&[Some("terça-feira")]).unwrap().at(5), "domingo");
    }
}

#[cfg(test)]
mod fill_tests {
    use crate::edit::Editor;
    use crate::{Workbook, Range};
    use ooxml::Package;

    #[test]
    fn fill_handle_series_and_copies() {
        let b = crate::blank::template("Hoja1").write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let r = |s: &str| Range::read(s).unwrap();
        let w = |s: &str, t: &str| (r(s).f0, r(s).c0, t.to_string());
        e.write(&mut l, 0, vec![w("A1", "5"), w("B1", "Lunes"), w("C1", "ene"), w("C2", "mar"), w("D1", "=A1*2"), w("E1", "Mon")]).unwrap();
        e.fill_in(&mut l, 0, r("A1"), r("A1:A3")).unwrap();
        e.fill_in(&mut l, 0, r("B1"), r("B1:B8")).unwrap();
        e.fill_in(&mut l, 0, r("C1:C2"), r("C1:C4")).unwrap();
        e.fill_in(&mut l, 0, r("E1"), r("E1:G1")).unwrap();
        let shown = |l: &Workbook, s: &str| l.visible(&l.sheets[0], r(s).f0, r(s).c0);
        assert_eq!([shown(&l, "A3"), shown(&l, "B2"), shown(&l, "B8"), shown(&l, "C4"), shown(&l, "G1")], ["5", "Martes", "Lunes", "jul", "Wed"]);
        // Ctrl: a single number counts, the rest is copied, formulas still relative.
        e.fill_copy(&mut l, 0, r("A1"), r("A1:A6")).unwrap();
        e.fill_copy(&mut l, 0, r("D1"), r("D1:D3")).unwrap();
        e.fill_copy(&mut l, 0, r("B1:B2"), r("B1:B5")).unwrap();
        assert_eq!([shown(&l, "A6"), shown(&l, "B5")], ["10", "Lunes"]);
        assert_eq!(l.sheets[0].formula(2, 3).as_deref(), Some("A3*2"));
    }
}
