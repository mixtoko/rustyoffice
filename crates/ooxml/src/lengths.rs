//! Lengths of WordprocessingML: a plain number counts in the unit of its attribute, and any of them may
//! also say its own (`ST_UniversalMeasure`), as the strict variant of the format does.

/// Points. `per_point` is how many of the units of the attribute make one: 20 for `ST_TwipsMeasure` and
/// 2 for `ST_HpsMeasure`.
pub fn points(s: &str, per_point: f32) -> Option<f32> {
    let s = s.trim();
    let cut = s.len() - s.bytes().rev().take_while(u8::is_ascii_alphabetic).count();
    let (n, unit) = s.split_at(cut);
    let one = match unit {
        "" => return n.parse::<f32>().ok().map(|v| v / per_point).filter(|v| v.is_finite()),
        "pt" => 1.,
        "in" => 72.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "pc" | "pi" => 12.,
        _ => return None,
    };
    n.trim().parse::<f32>().ok().map(|v| v * one).filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_length_says_its_unit_or_takes_that_of_its_attribute() {
        let p = |s| super::points(s, 20.).map(|v| (v * 100.).round() / 100.);
        for (s, v) in [("240", 12.), ("-36", -1.8), (" 11.5pt ", 11.5), ("1in", 72.), ("2.54cm", 72.), ("25.4mm", 72.), ("2pc", 24.), ("1.5pi", 18.), ("-0.5in", -36.)] {
            assert_eq!(p(s), Some(v), "{s}");
        }
        for s in ["", "pt", "12px", "inf", "nan", "1e99in", "€", "50%"] {
            assert_eq!(p(s), None, "{s}");
        }
    }
}
