//! A style of a text document: its name, what it is based on, and all the format of the Character
//! and Paragraph dialogs.
use super::letters::{Character, FONT};
use super::paragraph::{Form, LEFT, PAGES, STOP};
use super::super::letters::{for_document, of_document};
use super::*;
use document::edit::{CharFormat, ParaChange, StyleInfo};

const TABS: u8 = 100;
pub(in super::super) const NAME: u8 = 101;
const BASED: u8 = 102;
const NEXT: u8 = 103;
/// The first page of the paragraph; before it are the general one and the two of the letters.
const PARA: usize = 3;

struct Style {
    id: String,
    /// Name, base and next style as they were.
    was: [String; 3],
    /// The name as it is shown, in the language of the interface.
    shown: String,
    based: usize,
    next: usize,
    /// The others of the same kind: their identifier and their name.
    others: Vec<(String, String)>,
    letters: Character,
    para: Option<Form>,
    page: usize,
}

impl App {
    pub(in super::super) fn open_style_form(&mut self, s: &StyleInfo, others: Vec<(String, String)>) {
        let (letters, mut fields) = Character::of(of_document(&s.letters), false);
        let para = (!s.character).then(|| Form::of(s.para.clone(), None, 0)).map(|(f, v)| {
            fields.extend(v);
            f
        });
        let shown = super::super::writer_layout::styles::shown(s);
        fields.push((NAME, shown.clone()));
        let place = |id: &str| others.iter().position(|o| o.0 == id).map_or(0, |i| i + 1);
        let f = Style {
            id: s.id.clone(),
            based: place(&s.data.based),
            next: place(&s.data.next),
            was: [s.data.name.clone(), s.data.based.clone(), s.data.next.clone()],
            shown,
            others,
            letters,
            para,
            page: 0,
        };
        self.open_dialog(Box::new(f), fields, NAME);
    }
}

impl Style {
    /// The style at a place of a list, after the first line that is none.
    fn at(&self, i: usize, was: usize) -> String {
        // One that is not in the list is not lost for having looked at it.
        let lost = !self.was[was].is_empty() && !self.others.iter().any(|o| o.0 == self.was[was]);
        match i.checked_sub(1).and_then(|i| self.others.get(i)) {
            Some(o) => o.0.clone(),
            None if lost => self.was[was].clone(),
            None => String::new(),
        }
    }
}

impl Content for Style {
    fn title(&self) -> String {
        trf!("Modificar el estilo «{}»", self.shown)
    }
    fn width(&self) -> f32 {
        640.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let mut options = vec!["General", "Letra", "Letra avanzada"];
        if self.para.is_some() {
            options.extend(&PAGES[..4]);
        }
        let mut v = vec![vec![Control::Tabs { id: TABS, options, selected: self.page }]];
        match (self.page, &self.para) {
            (0, _) => {
                let tag = |s: &str| Control::Column(130., vec![vec![Control::Label(s.into())]]);
                let list = |id: u8, none: &str, selected: usize| {
                    let options = std::iter::once(crate::lang::tr(none).to_string()).chain(self.others.iter().map(|o| o.1.clone())).collect();
                    Control::Dropdown { id, width: 300., options, selected }
                };
                v.push(vec![tag("Nombre"), Control::TextField { id: NAME, width: 300. }]);
                v.push(vec![tag("Basado en"), list(BASED, "(ninguno)", self.based)]);
                if self.para.is_some() {
                    v.push(vec![tag("Estilo siguiente"), list(NEXT, "(el mismo)", self.next)]);
                }
                v.push(vec![Control::Muted("Lo que se cambia aquí cambia en todo el texto que lleva el estilo.".into())]);
            }
            (1 | 2, _) => v.extend(self.letters.rows(d).into_iter().skip(1)),
            // Without its own tabs.
            (_, Some(p)) => v.extend(p.rows(d).into_iter().skip(1)),
            _ => {}
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(TABS, i) => {
                self.page = i as usize;
                self.letters.show(app, d, self.page == 2);
                if let Some(p) = &mut self.para {
                    p.page = self.page.saturating_sub(PARA);
                }
            }
            Act::Choose(BASED, i) => self.based = i as usize,
            Act::Choose(NEXT, i) => self.next = i as usize,
            _ if self.page < PARA => self.letters.touch(app, d, a),
            _ => {
                if let Some(p) = &mut self.para {
                    p.touch(app, d, a);
                }
            }
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let name = d.text(NAME).trim().to_string();
        if name.is_empty() {
            (self.page, d.focus) = (0, NAME);
            return Err("El estilo necesita un nombre".into());
        }
        // The visible name stays as it was if it was only translated here.
        let name = if name == self.shown { self.was[0].clone() } else { name };
        let letters = self.letters.changes(d).inspect_err(|_| {
            if self.page != 2 {
                (self.page, d.focus) = (1, FONT);
            }
        })?;
        let letters: Vec<CharFormat> = letters.iter().map(for_document).collect();
        let change = match &mut self.para {
            None => ParaChange::default(),
            Some(p) => {
                // A tab stop being typed counts only if that is the page on show.
                p.page = if self.page >= PARA { self.page - PARA } else { 0 };
                p.changes(d).inspect_err(|_| {
                    self.page = p.page + PARA;
                    d.focus = if p.page == 2 { STOP } else { LEFT };
                })?
            }
        };
        let (based, next) = (self.at(self.based, 1), self.at(self.next, 2));
        if [&name, &based, &next] == self.was.each_ref() && change.is_empty() && letters.is_empty() {
            return Ok(());
        }
        app.change_style(&self.id, [&name, &based, &next], &change, &letters)
    }
}
