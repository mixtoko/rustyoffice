//! The fields with a number: the up and down arrows change it by a step, and so does the wheel
//! over the one that has the keyboard.
use super::super::measures;
use super::*;
use crate::settings::Units;

/// Fields narrower than this are for numbers, if there is one in them.
const NARROW: f32 = 100.;
/// And those with a unit in their name, than this.
const WIDE: f32 = 200.;

/// What a number field was found to be when it was drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Measure {
    /// A length, in the unit in use.
    Length,
    /// Degrees go below zero.
    Angle,
    Plain,
}
/// What the name next to a field says it holds.
pub(super) fn named(label: &str) -> Option<Measure> {
    if ["(cm", "(mm", "(in)", "(in "].iter().any(|u| label.contains(u)) {
        Some(Measure::Length)
    } else if label.contains("(°") {
        Some(Measure::Angle)
    } else {
        ["(pt)", "(%)"].iter().any(|u| label.contains(u)).then_some(Measure::Plain)
    }
}

fn length_step(u: Units) -> f64 {
    match u {
        Units::Cm | Units::Inches => 0.1,
        _ => 1.,
    }
}
/// The number of the text `n` steps further, within the limits, written as it was. None if it is
/// not a number, or stays the same.
fn stepped(s: &str, m: Measure, n: i64, limits: Option<(f64, f64)>) -> Option<String> {
    let s = s.trim();
    let end = s.rfind(|c: char| c.is_ascii_digit())? + 1;
    let (head, tail) = s.split_at(end);
    let v = number(head)?;
    let places = head.rfind([',', '.']).map_or(0, |i| head.len() - i - 1);
    // What looks like thousands is better not touched.
    if places > 2 {
        return None;
    }
    let step = match tail.trim().to_lowercase().as_str() {
        "" if m == Measure::Length => length_step(measures::unit()),
        "" => if places > 0 { 0.1 } else { 1. },
        "cm" => length_step(Units::Cm),
        "in" | "\"" | "''" | "″" | "”" => length_step(Units::Inches),
        "mm" | "pt" | "%" | "°" | "px" => 1.,
        "s" => 0.1,
        _ => return None,
    };
    let (low, high) = limits.unwrap_or((if m == Measure::Angle || v < 0. { f64::MIN } else { 0. }, f64::MAX));
    // One that is already out stays free to come back.
    let to = (v + step * n as f64).clamp(low.min(v), high.max(v));
    if to == v {
        return None;
    }
    let places = places.max((step < 1.) as usize);
    let mut t = format!("{to:.places$}");
    if m == Measure::Length && places > 0 {
        t.truncate(t.trim_end_matches('0').trim_end_matches('.').len());
    }
    let t = if t.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') { t.trim_start_matches('-').to_string() } else { t };
    Some(format!("{}{tail}", crate::regional::decimal(t)))
}

impl Dialog {
    /// A field was drawn after the name `self.named`.
    pub(super) fn number_drawn(&mut self, id: u8, width: f32) {
        let m = if self.what.length(id) {
            Some(Measure::Length)
        } else if self.what.limits(id).is_some() || width < NARROW {
            Some(self.named.unwrap_or(Measure::Plain))
        } else {
            self.named.filter(|_| width < WIDE)
        };
        if let Some(m) = m {
            self.numbers.insert(id, m);
        }
        self.last_field = Some(id);
    }
    /// A name was drawn. That of a unit is of the field before it.
    pub(super) fn name_drawn(&mut self, s: &str) {
        if let Some(id) = self.last_field.take().filter(|_| s == measures::unit().symbol()) {
            self.numbers.insert(id, Measure::Length);
        }
        self.named = named(s);
    }
    /// What the number field `id` would say `n` steps further, when it says `now`.
    pub fn number_after(&self, id: u8, now: &str, n: i64) -> Option<String> {
        stepped(now, *self.numbers.get(&id)?, n, self.what.limits(id))
    }
    /// The number in the field with the keyboard, `n` steps further. Whether there was one.
    pub(super) fn step_number(&mut self, n: i64) -> bool {
        let id = self.focus;
        if !self.numbers.contains_key(&id) || self.dialog_text_focus().is_none() {
            return false;
        }
        if let Some(s) = self.number_after(id, self.text(id), n) {
            let c = self.fields.entry(id).or_default();
            *c = TextField::new(&s);
            c.all();
        }
        true
    }
    /// The number field with the keyboard, if the mouse is over it.
    pub fn number_under(&self, mouse: (f32, f32)) -> Option<u8> {
        let id = self.focus;
        let there = self.numbers.contains_key(&id) && self.bboxes.get(&id).is_some_and(|c| inside(*c, mouse.0, mouse.1));
        (there && number(self.text(id).trim_end_matches(|c: char| !c.is_ascii_digit())).is_some()).then_some(id)
    }
}
/// Which way an arrow changes a number.
pub(in crate::ui) fn way(k: Key, m: Mods) -> Option<i64> {
    match k {
        _ if m.ctrl || m.alt || m.shift => None,
        Key::Up => Some(1),
        Key::Down => Some(-1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn numbers_by_steps() {
        let to = |s: &str, m, n| stepped(s, m, n, None);
        let is = |s: &str| Some(crate::regional::decimal(s.into()));
        use Measure::*;
        assert_eq!([to("2,54", Length, 1), to("2.9", Length, 1), to("0,05", Length, -1), to("0", Length, -1)], [is("2.64"), is("3"), is("0"), None]);
        assert_eq!([to("2 mm", Length, 1), to("1,5\"", Length, -1), to("90°", Plain, 1)], [is("3 mm"), is("1.4\""), is("91°")]);
        assert_eq!([to("12", Plain, 3), to("1,15", Plain, 1), to("1,9", Plain, 1), to(" 100 % ", Plain, -1)], [is("15"), is("1.25"), is("2.0"), is("99 %")]);
        // Below zero, only what was already there and degrees.
        assert_eq!([to("1", Plain, -3), to("-3", Plain, -1), to("-1", Plain, 1), to("0", Angle, -1)], [is("0"), is("-4"), is("0"), is("-1")]);
        // No numbers.
        for s in ["", "A1", "1:3", "1-3", "a", "1.234", "-", "5 kg", "1e999", "9 días"] {
            assert_eq!(to(s, Plain, 1), None, "{s}");
        }
        assert_eq!([stepped("90", Plain, 1, Some((-90., 90.))), stepped("89", Plain, 5, Some((-90., 90.))), stepped("120", Plain, 1, Some((-90., 90.)))], [None, is("90"), None]);
        assert_eq!([named("Ancho (cm)"), named("Giro (°)"), named("Escala (%)"), named("Nombre")], [Some(Length), Some(Angle), Some(Plain), None]);
        let _unit = measures::pretend(Units::Mm);
        assert_eq!(to("25,4", Length, 1), is("26.4"));
    }
    #[test]
    fn arrows_and_wheel_in_a_dialog() {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.make(Action::Dialog(Act::Open(Open::SheetPaper)));
        b.paint();
        let id = {
            let d = b.app.dialog.as_mut().unwrap();
            let id = d.order.iter().find(|x| x.1 == Kind::TextField && d.numbers.get(&x.0) == Some(&Measure::Length)).unwrap().0;
            d.focus = id;
            id
        };
        let text = |b: &Bench| b.app.dialog.as_ref().unwrap().text(id).to_string();
        let cm = |b: &Bench| number(&text(b)).unwrap();
        let first = cm(&b);
        b.app.key(Key::Up, Mods::default(), None);
        b.app.key(Key::Up, Mods::default(), None);
        b.app.key(Key::Down, Mods::default(), None);
        assert!((cm(&b) - first - 0.1).abs() < 0.006, "{first} {}", text(&b));
        b.paint();
        // The wheel, only over it.
        let c = b.app.dialog.as_ref().unwrap().bboxes[&id];
        b.app.move_to(c[0] + 5., c[1] + 5.);
        b.app.wheel(0., -60., Mods::default());
        assert!((cm(&b) - first - 0.2).abs() < 0.006);
        b.app.move_to(c[0] + 5., c[1] - 10.);
        b.app.wheel(0., -60., Mods::default());
        assert!((cm(&b) - first - 0.2).abs() < 0.006);
        // Nor when the dialog was moving and the field came under a mouse that is still.
        b.paint();
        let c = b.app.dialog.as_ref().unwrap().bboxes[&id];
        b.app.mouse = (c[0] + 5., c[1] + 5.);
        b.app.wheel.moved_at = Some(b.app.mouse);
        b.app.wheel(0., -60., Mods::default());
        assert!((cm(&b) - first - 0.2).abs() < 0.006);
        // Without the keyboard it is not touched either.
        b.app.dialog.as_mut().unwrap().focus = CANCEL;
        b.app.move_to(c[0] + 6., c[1] + 6.);
        b.app.wheel(0., -60., Mods::default());
        assert!((cm(&b) - first - 0.2).abs() < 0.006);
    }
}
