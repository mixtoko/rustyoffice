//! Header and footer dialog (Insert > Header and Footer…): date, slide number and footer text,
//! on the slide in view or on all, and not on title slides if asked. Another page has those of
//! the printed notes and handouts, which also have a header.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use presentation::edit::{date_shown, today_date, FooterDate, Footer};
use presentation::NotesPage;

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

const TABS: u8 = 1;
const NOTES_DATE: u8 = 30;
const NOTES_AUTO: u8 = 31;
const NOTES_FORMAT: u8 = 32;
const NOTES_FIXED: u8 = 33;
const NOTES_NUMBER: u8 = 34;
const NOTES_HEADER: u8 = 35;
const NOTES_FOOTER: u8 = 36;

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
    /// What the slides had, to leave them alone if only the notes change.
    was: Option<(Footer, bool)>,
    /// The page of the notes in view, if there are notes, and what they have.
    on_notes: bool,
    notes: Option<NotesPage>,
    notes_were: Option<presentation::Edges>,
    notes_auto: bool,
    notes_format: u8,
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
            } else {
                let f = e.footer_to_come();
                if f != Footer::default() {
                    (p, skip_title_slide) = (f, true);
                }
            }
        }
        let fixed_layout = match &p.date {
            Some(FooterDate::Fixed(s)) => s.clone(),
            _ => today_date(),
        };
        let notes = (!v.is_drawing()).then(|| v.notes_page());
        let notes_format = match notes.as_ref().and_then(|n| n.date.as_ref()) {
            Some(FooterDate::Auto(k)) => *k,
            _ => 1,
        };
        let (header, foot, notes_date) = notes.as_ref().map_or_else(Default::default, |n| (n.header.clone(), n.footer.clone(), if let Some(FooterDate::Fixed(s)) = &n.date { s.clone() } else { today_date() }));
        let notes_auto = !notes.as_ref().is_some_and(|n| matches!(n.date, Some(FooterDate::Fixed(_))));
        let mut d = FooterDialog { was: None, on_notes: false, notes_were: notes.as_ref().map(|n| n.edges()), notes, notes_auto, notes_format, date: p.date.is_some(), auto: !matches!(p.date, Some(FooterDate::Fixed(_))), format: if let Some(FooterDate::Auto(k)) = p.date { k } else { 1 }, number: p.number, footer: p.text.is_some(), skip_title_slide };
        let fields = vec![(FIXED, fixed_layout), (TEXT, names::shown(&p.text.clone().unwrap_or_default())), (NOTES_HEADER, header), (NOTES_FOOTER, foot), (NOTES_FIXED, notes_date)];
        d.was = Some((p, skip_title_slide));
        self.open_dialog(Box::new(d), fields, DATE);
    }
}

impl FooterDialog {
    fn footer(&self, d: &Dialog) -> Footer {
        let date = self.date.then(|| if self.auto { FooterDate::Auto(self.format) } else { FooterDate::Fixed(d.text(FIXED).to_string()) });
        let text = Some(names::typed(d.text(TEXT).trim())).filter(|s| self.footer && !s.is_empty());
        Footer { date, number: self.number, text }
    }
    /// The page of the notes as it is asked for.
    fn notes(&self, d: &Dialog) -> Option<NotesPage> {
        let x = self.notes.as_ref()?;
        let line = |id| d.text(id).trim().chars().take(1000).collect::<String>();
        let date = x.date.is_some().then(|| if self.notes_auto { FooterDate::Auto(self.notes_format) } else { FooterDate::Fixed(line(NOTES_FIXED)) });
        let y = NotesPage { header: line(NOTES_HEADER), footer: line(NOTES_FOOTER), date, ..x.clone() };
        // Changed here, it is also that of the handouts.
        let handout = x.handout.clone().filter(|_| self.notes_were.as_ref() == Some(&y.edges()));
        Some(NotesPage { handout, ..y })
    }
    fn notes_rows(&self, x: &NotesPage) -> Vec<Vec<Control>> {
        let checkbox = |id, s: &str, on| Control::Checkbox { id, text: s.into(), on };
        let tag = |s: &str| Control::Column(110., vec![vec![Control::Label(s.into())]]);
        let mut v = vec![vec![tag("Encabezado"), Control::TextField { id: NOTES_HEADER, width: 300. }], vec![tag("Pie de página"), Control::TextField { id: NOTES_FOOTER, width: 300. }], vec![checkbox(NOTES_DATE, "Fecha", x.date.is_some())]];
        if x.date.is_some() {
            v.push(vec![Control::Label("    ".into()), checkbox(NOTES_AUTO, "Se actualiza sola", self.notes_auto)]);
            v.push(vec![Control::Label("    ".into()), if self.notes_auto {
                Control::Dropdown { id: NOTES_FORMAT, width: 260., options: (1..=13).map(date_shown).collect(), selected: self.notes_format.max(1) as usize - 1 }
            } else {
                Control::TextField { id: NOTES_FIXED, width: 260. }
            }]);
        }
        v.push(vec![checkbox(NOTES_NUMBER, "Número de página", x.number)]);
        v.push(vec![Control::Muted("Se ven al imprimir las notas y los documentos para el público.".into())]);
        v
    }
    /// Puts it on the slide in view.
    fn set(&self, app: &mut App, d: &Dialog) -> Result<(), String> {
        let p = self.footer(d);
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_footer(&[v.current], &p, false)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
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
        let mut v = vec![];
        if let Some(x) = &self.notes {
            v.push(vec![Control::Tabs { id: TABS, options: vec!["Diapositivas", "Notas y documentos"], selected: self.on_notes as usize }]);
            if self.on_notes {
                v.extend(self.notes_rows(x));
                return v;
            }
        }
        v.push(vec![checkbox(DATE, "Fecha", self.date)]);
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
        Some(if self.on_notes { "Aceptar" } else { "Aplicar a todas" })
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        if let Some(x) = &mut self.notes {
            match a {
                Act::Toggle(NOTES_DATE) => x.date = if x.date.is_some() { None } else { Some(FooterDate::Auto(self.notes_format)) },
                Act::Toggle(NOTES_NUMBER) => x.number = !x.number,
                _ => {}
            }
        }
        match a {
            Act::Choose(TABS, k) => {
                self.on_notes = k == 1;
                d.focus = if self.on_notes { NOTES_HEADER } else { DATE };
            }
            Act::Toggle(NOTES_AUTO) => self.notes_auto = !self.notes_auto,
            Act::Choose(NOTES_FORMAT, k) => self.notes_format = (k as u8 + 1).min(13),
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
            Act::Button(THIS_ONE) => match self.set(app, d) {
                Ok(()) => d.close = true,
                Err(e) => d.note = Some(e),
            },
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        // On the page of the notes, the slides only if something was changed in theirs.
        let mine = (self.footer(d), self.skip_title_slide);
        let slides = (!self.on_notes || self.was.as_ref() != Some(&mine)).then_some(mine);
        let notes = self.notes(d);
        app.with_slides(|v, _| {
            let every: Vec<usize> = (0..v.num()).collect();
            v.editor.as_mut().ok_or("no se puede editar")?.all_or_nothing(|e| {
                if let Some((f, skip)) = &slides {
                    e.set_footer(&every, f, *skip)?;
                }
                notes.as_ref().map_or(Ok(()), |x| e.set_notes_page(x))
            })
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn asked_for_with_only_the_title_slide_it_is_there_when_opened_again() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.open_footer();
        b.app.dialog_action(Act::Toggle(NUMBER));
        b.app.dialog_action(Act::Toggle(TITLE_SLIDE));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        b.app.open_footer();
        // What it shows is what there is, or accepting would take it away.
        b.app.dialog_action(Act::Accept);
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        let one = e.new_slide(Some(0), 1).unwrap();
        assert!(!e.footer(0).number && e.footer(one).number);
    }
    #[test]
    fn the_notes_and_handouts_have_their_own() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.open_footer();
        b.app.dialog_action(Act::Choose(TABS, 1));
        b.paint();
        let d = b.app.dialog.as_mut().unwrap();
        d.set(NOTES_HEADER, "Course");
        d.set(NOTES_FOOTER, "Foot");
        b.app.dialog_action(Act::Toggle(NOTES_DATE));
        b.app.dialog_action(Act::Toggle(NOTES_AUTO));
        b.app.dialog_action(Act::Toggle(NOTES_NUMBER));
        b.paint();
        b.app.dialog.as_mut().unwrap().set(NOTES_FIXED, "May");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        let v = b.app.slides().unwrap();
        let x = v.notes_page();
        assert_eq!((x.header.as_str(), x.footer.as_str(), x.date, x.number), ("Course", "Foot", Some(FooterDate::Fixed("May".into())), true));
        // The slides stay as they were, and it is one step.
        assert_eq!(v.editor.as_mut().unwrap().footer(0), Footer::default());
        b.app.make(Action::Undo);
        let x = b.app.slides().unwrap().notes_page();
        assert!(x.header.is_empty() && x.date.is_none() && !x.number);
        // Both at once are one step too.
        b.app.open_footer();
        b.app.dialog_action(Act::Toggle(NUMBER));
        b.app.dialog_action(Act::Toggle(TITLE_SLIDE));
        b.app.dialog_action(Act::Choose(TABS, 1));
        b.app.dialog.as_mut().unwrap().set(NOTES_HEADER, "Course");
        b.app.dialog_action(Act::Accept);
        let v = b.app.slides().unwrap();
        assert!(v.notes_page().header == "Course");
        let number = v.editor.as_mut().unwrap().footer(0).number;
        b.app.make(Action::Undo);
        let v = b.app.slides().unwrap();
        assert!(v.notes_page().header.is_empty() && !v.editor.as_mut().unwrap().footer(0).number, "{number}");
    }
}
