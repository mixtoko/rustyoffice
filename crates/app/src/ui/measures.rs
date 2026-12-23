//! Lengths in the dialogs: shown in the unit chosen in Preferences and typed in it or with a
//! unit of their own («2 cm», «0,5"»). What is not touched keeps its exact value.
use crate::settings::{self, Units};
use std::borrow::Cow;
use std::cell::Cell;
use std::ops::RangeInclusive;

/// Points in a centimetre.
pub(super) const CM: f32 = 72. / 2.54;

thread_local! {
    static NOW: Cell<Option<Units>> = const { Cell::new(None) };
}
/// The unit in use.
pub(super) fn unit() -> Units {
    NOW.get().unwrap_or_else(|| {
        // Tests do not depend on the language of the system.
        let u = if cfg!(test) { Units::Cm } else { settings::units() };
        NOW.set(Some(u));
        u
    })
}
/// The settings changed: they are read again.
pub(super) fn forget() {
    NOW.set(None);
}
/// The unit as it goes in the name of a field.
pub(super) fn name() -> &'static str {
    match unit() {
        Units::Inches => "in",
        u => u.symbol(),
    }
}
/// The name of a field in the interface language: those that say `(cm…)` or `(mm…)` say the
/// unit in use.
pub(super) fn label(s: &str) -> Cow<'_, str> {
    let Some(k) = ["(cm", "(mm"].into_iter().find(|k| s.contains(k)) else { return Cow::Borrowed(s) };
    let t = crate::lang::tr(s);
    if &k[1..] == name() { Cow::Borrowed(t) } else { Cow::Owned(t.replacen(k, &format!("({}", name()), 1)) }
}
/// A length in points, in a unit and without it.
pub(super) fn show_in(points: f32, u: Units) -> String {
    let s = format!("{:.2}", points / u.points());
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { crate::regional::decimal(s.into()) }
}
pub(super) fn show(points: f32) -> String {
    show_in(points, unit())
}
/// A length as it is typed, with its unit or in `u`, in points.
pub(super) fn read_in(s: &str, u: Units) -> Option<f32> {
    let s = s.trim().to_lowercase();
    let known = [("cm", CM), ("mm", CM / 10.), ("pt", 1.), ("in", 72.), ("''", 72.), ("\"", 72.), ("″", 72.), ("”", 72.)];
    let (n, k) = known.iter().find_map(|(n, k)| s.strip_suffix(n).map(|r| (r, *k))).unwrap_or((s.as_str(), u.points()));
    super::dialog::number(n).map(|v| v as f32 * k).filter(|v| v.is_finite())
}
pub(super) fn read(s: &str) -> Option<f32> {
    read_in(s, unit())
}
/// The length typed in a field that showed `was`: the same one if it still says so.
pub(super) fn kept(s: &str, was: f32) -> Option<f32> {
    if s.trim() == show(was) { Some(was) } else { read(s) }
}
/// Why a length is not valid.
pub(super) fn out_of(s: &str, range: &RangeInclusive<f32>) -> String {
    trf!("«{}» no es un valor posible: va de {} a {}", s.trim(), show(*range.start()), format!("{} {}", show(*range.end()), unit().symbol()))
}
/// A length typed that must be in a range, in points.
pub(super) fn between(s: &str, range: RangeInclusive<f32>) -> Result<f32, String> {
    // What two decimals round away is still an end.
    let (a, b) = (*range.start(), *range.end());
    let near = 0.0051 * unit().points();
    read(s).filter(|v| (a - near..=b + near).contains(v)).map(|v| v.clamp(a, b)).ok_or_else(|| out_of(s, &range))
}

/// Until dropped, this thread measures so.
#[cfg(test)]
pub(super) fn pretend(u: Units) -> impl Drop {
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            forget();
        }
    }
    NOW.set(Some(u));
    Back
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_with_any_unit_and_shown_in_the_chosen_one() {
        for (u, name, shown) in [(Units::Cm, "cm", "2,54"), (Units::Mm, "mm", "25,4"), (Units::Inches, "in", "1"), (Units::Points, "pt", "72")] {
            let _unit = pretend(u);
            assert_eq!(show(72.), shown);
            for s in [shown, "2,54 cm", "2.54cm", "25,4 mm", "1\"", "1 in", "1″", "72 pt", " 72PT "] {
                assert!((read(s).unwrap() - 72.).abs() < 0.001, "{s} {name}");
            }
            assert_eq!((read(""), read("cm"), read("1 m"), read("x")), (None, None, None, None));
            assert_eq!(label("Ancho (cm)"), crate::lang::tr("Ancho (cm)").replace("(cm)", &format!("({name})")));
            assert!(label("Ancho (cm o %; vacío: automático)").contains(&format!("({name} ")));
            assert!(label("Separación (mm)").ends_with(&format!("({name})")));
            assert_eq!(label("Ancho"), "Ancho");
            // Not touched, the exact value and not the one shown.
            assert_eq!(kept(&show(36.123_4), 36.123_4), Some(36.123_4));
            assert!(between("0 cm", 0. ..=CM).is_ok() && between(&show(CM), 0. ..=CM).is_ok() && between("3 cm", 0. ..=CM).unwrap_err().contains(unit().symbol()));
        }
    }
}
