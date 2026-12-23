//! Header and footer dialog (Insert > Header and Footer…): date, slide number and footer text,
//! on the slide in view or on all, and not on title slides if asked.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use presentation::edit::{date_shown, today_date, FooterDate, Footer};

const DATE: u8 = 10;
const AUTO: u8 = 11;
const FIXED: u8 = 12;
const NUMBER: u8 = 13;
pub(super) const PIE: u8 = 14;
const TEXT: u8 = 15;
const TITLE_SLIDE: u8 = 16;
pub(super) const THIS_ONE: u8 = 17;
const FORMAT: u8 = 18;
/// The first button that puts a field in the text.
pub(super) const INSERT: u8 = 20;

/// Slides read to learn how the others are.
const LOOKED_AT: usize = 40;

struct FooterDialog {
    date: bool,
    auto: bool,
    /// Of `date_shown`.
    format: u8,
    number: bool,
    footer: bool,
    skip_title_slide: bool,
}

impl App {
    pub(super) fn open_footer(&mut self) {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        if let Some(p) = self.tabs.get_mut(self.current) {
            names::tell(p);
        }
        let Some(v) = self.slides() else { return };
        let (i, last) = (v.current, v.num().min(LOOKED_AT));
        let Some(e) = v.editor.as_mut() else { return };
        let mut p = e.footer(i);
        let mut skip_title_slide = !e.is_title_slide(i);
        // The title slide usually has none, because the others were asked to have it: those say
        // what there is, or accepting would take it away from all of them.
        let others = (0..last).filter(|k| *k != i);
        if skip_title_slide {
            skip_title_slide = !others.clone().any(|k| e.is_title_slide(k) && e.footer(k) != Footer::default());
        } else if p == Footer::default() {
            if let Some(f) = others.map(|k| e.footer(k)).find(|f| *f != Footer::default()) {
                (p, skip_title_slide) = (f, true);
            }
        }
        let fixed_layout = match &p.date {
            Some(FooterDate::Fixed(s)) => s.clone(),
            _ => today_date(),
        };
        let d = FooterDialog { date: p.date.is_some(), auto: !matches!(p.date, Some(FooterDate::Fixed(_))), format: if let Some(FooterDate::Auto(k)) = p.date { k } else { 1 }, number: p.number, footer: p.text.is_some(), skip_title_slide };
        self.open_dialog(Box::new(d), vec![(FIXED, fixed_layout), (TEXT, names::shown(&p.text.unwrap_or_default()))], DATE);
    }
}

impl FooterDialog {
    fn footer(&self, d: &Dialog) -> Footer {
        let date = self.date.then(|| if self.auto { FooterDate::Auto(self.format) } else { FooterDate::Fixed(d.text(FIXED).to_string()) });
        let text = Some(names::typed(d.text(TEXT).trim())).filter(|s| self.footer && !s.is_empty());
        Footer { date, number: self.number, text }
    }
    /// Puts it on the slide in view or on every slide.
    fn set(&self, app: &mut App, d: &Dialog, every: bool) -> Result<(), String> {
        let p = self.footer(d);
        let skip_title_slide = self.skip_title_slide;
        app.with_slides(|v, _| {
            let list: Vec<usize> = if every { (0..v.num()).collect() } else { vec![v.current] };
            v.editor.as_mut().ok_or("no se puede editar")?.set_footer(&list, &p, skip_title_slide && every)
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

impl Content for FooterDialog {
    fn title(&self) -> String {
        "Encabezado y pie de página".into()
    }
    fn width(&self) -> f32 {
        470.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let checkbox = |id, s: &str, on| Control::Checkbox { id, text: s.into(), on };
        let mut v = vec![vec![checkbox(DATE, "Fecha", self.date)]];
        if self.date {
            v.push(vec![Control::Label("    ".into()), checkbox(AUTO, "Se actualiza sola", self.auto)]);
            v.push(vec![Control::Label("    ".into()), if self.auto {
                Control::Dropdown { id: FORMAT, width: 260., options: (1..=13).map(date_shown).collect(), selected: self.format.max(1) as usize - 1 }
            } else {
                Control::TextField { id: FIXED, width: 260. }
            }]);
        }
        v.push(vec![checkbox(NUMBER, "Número de diapositiva", self.number)]);
        v.push(vec![checkbox(PIE, "Pie de página", self.footer)]);
        if self.footer {
            v.push(vec![Control::Label("    ".into()), Control::TextField { id: TEXT, width: 360. }]);
            let mut fields = vec![Control::Label("    ".into())];
            fields.extend(names::NAMES.iter().enumerate().map(|(k, n)| Control::Button { id: INSERT + k as u8, text: crate::lang::tr(n).into() }));
            v.push(fields);
        }
        v.push(vec![checkbox(TITLE_SLIDE, "No mostrar en la diapositiva de título", self.skip_title_slide)]);
        v.push(vec![Control::Button { id: THIS_ONE, text: "Aplicar solo a esta".into() }]);
        v
    }
    fn button(&self) -> Option<&'static str> {
        Some("Aplicar a todas")
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(DATE) => self.date = !self.date,
            Act::Toggle(AUTO) => self.auto = !self.auto,
            Act::Choose(FORMAT, k) => self.format = (k as u8 + 1).min(13),
            Act::Toggle(NUMBER) => self.number = !self.number,
            Act::Toggle(PIE) => {
                self.footer = !self.footer;
                d.focus = if self.footer { TEXT } else { PIE };
            }
            Act::Toggle(TITLE_SLIDE) => self.skip_title_slide = !self.skip_title_slide,
            Act::Button(b) if b >= INSERT => {
                if let Some(n) = names::NAMES.get((b - INSERT) as usize) {
                    d.fields.entry(TEXT).or_default().insert(&names::token(n));
                    d.focus = TEXT;
                }
            }
            Act::Button(THIS_ONE) => match self.set(app, d, false) {
                Ok(()) => d.close = true,
                Err(e) => d.note = Some(e),
            },
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.set(app, d, true)
    }
}
