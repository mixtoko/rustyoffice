//! Preferences > Lists to fill in: those of the user, that the fill handle of RustyCalc continues
//! and that sorting can follow, besides the days and months the program knows.
use super::super::dialog::{Content, Control, Dialog as Window};
use super::*;
use ::spreadsheet::fill;

const TEXT: u8 = 1;

struct FillLists {
    /// The preferences it was opened from, as they were left.
    back: Option<Box<Pref>>,
}
impl FillLists {
    fn go_back(&mut self, app: &mut App) {
        if let Some(p) = self.back.take() {
            app.common.dialog = Some(Dialog::Preferences(p));
            app.focus = Some(FieldId::Common);
        }
    }
}
impl Content for FillLists {
    fn title(&self) -> String {
        "Listas para rellenar".into()
    }
    fn width(&self) -> f32 {
        520.
    }
    fn rows(&self, _: &Window) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Label("Una lista en cada línea, con sus textos separados por comas:".into())],
            vec![Control::Lines { id: TEXT, width: 480., rows: 9 }],
            vec![Control::Muted("Al arrastrar una celda con uno de ellos se escriben los siguientes.".into())],
            vec![Control::Muted("Los días y los meses ya están. También sirven para ordenar.".into())],
        ]
    }
    fn accept(&mut self, app: &mut App, d: &mut Window) -> Result<(), String> {
        let typed = d.text(TEXT).to_string();
        let text = fill::clean(&typed);
        if let Some(l) = typed.lines().find(|l| !l.trim().is_empty() && fill::clean(l).is_empty()) {
            return Err(trf!("Una lista necesita al menos dos textos: {}", l.trim().chars().take(40).collect::<String>()));
        }
        if fill::over(&typed) {
            let (lists, texts, letters) = fill::MOST;
            return Err(trf!("Como mucho caben {0} listas, cada una con {1} textos de {2} letras", lists, texts, letters));
        }
        settings::change(|a| if text.is_empty() { a.remove(crate::regional::LISTS) } else { a.set_lines(crate::regional::LISTS, &text) })?;
        fill::set_own(&text);
        self.go_back(app);
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Window) {
        self.go_back(app);
    }
}

impl App {
    pub(super) fn open_fill_lists(&mut self) {
        let back = match self.common.dialog.take() {
            Some(Dialog::Preferences(p)) => Some(p),
            _ => None,
        };
        self.focus = None;
        let text = settings::reread().lines(crate::regional::LISTS).unwrap_or_default();
        self.open_free_dialog(Box::new(FillLists { back }), vec![(TEXT, text)], TEXT);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::dialog::Act;
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn a_list_is_written_and_fills() {
        let mut b = Bench::table();
        b.app.open_preferences();
        b.action(Action::Common(Op::PrefsTab(1)));
        b.paint();
        b.action(Action::Common(Op::PrefsContrast));
        b.action(Action::Common(Op::PrefsTab(4)));
        b.paint();
        b.action(Action::Common(Op::PrefsLists));
        b.paint();
        assert!(b.app.common.dialog.is_none());
        let write = |b: &mut Bench, s: &str| {
            b.app.dialog.as_mut().unwrap().set(TEXT, s);
            b.app.dialog_action(Act::Accept);
        };
        write(&mut b, "Yema,Clara\nsola");
        assert!(b.app.dialog.as_ref().unwrap().note.as_deref().is_some_and(|n| n.contains("sola")));
        // What does not fit is said, and not left out.
        let long = "a".repeat(256);
        for much in [format!("uno,dos,{long}"), "x,y\n".repeat(201), (0..1001).map(|k| format!("t{k},")).collect()] {
            write(&mut b, &much);
            assert!(b.app.dialog.as_ref().unwrap().note.as_deref().is_some_and(|n| n.contains("255")));
        }
        write(&mut b, "Yema; Clara ,Cáscara\n\n");
        // Back to the preferences, with what had been changed in them.
        assert!(b.app.dialog.is_none());
        assert!(matches!(&b.app.common.dialog, Some(Dialog::Preferences(p)) if p.contrast));
        assert_eq!(fill::find("cáscara", None).map(|x| x.1), Some(2));
        // Cancelled, nothing changes; emptied, they are gone.
        b.action(Action::Common(Op::PrefsLists));
        b.app.dialog.as_mut().unwrap().set(TEXT, "x,y");
        b.app.dialog_action(Act::Cancel);
        assert!(b.app.common.dialog.is_some() && fill::find("yema", None).is_some());
        b.action(Action::Common(Op::PrefsLists));
        write(&mut b, "");
        assert!(fill::find("yema", None).is_none());
    }
}
