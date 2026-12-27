//! The comments with answers of a sheet or a slide: who says what, and a field to answer or to change it.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::*;
use ::spreadsheet::threads::Talk;

pub(in super::super) const TEXT: u8 = 1;
const LIST: u8 = 2;
pub(in super::super) const REPLY: u8 = 3;
pub(in super::super) const DONE: u8 = 4;
const DELETE: u8 = 5;
/// Letters of each one that the list has.
const SHORT: usize = 160;

/// Where a conversation is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum Place {
    Cell(usize, (u32, u32)),
    /// The slide, and the one that starts it among its comments.
    Slide(usize, usize),
}
/// What somebody said there.
#[derive(Clone, PartialEq)]
struct Said {
    who: String,
    /// By the clock of the place.
    when: String,
    text: String,
}
#[derive(Clone, PartialEq, Default)]
struct Talked {
    said: Vec<Said>,
    done: bool,
    /// Whether it can be resolved.
    ends: bool,
}
/// `2026-12-21T10:30:00` as a day and an hour.
pub(in super::super) fn when(d: &str) -> String {
    let hour = d.split_once('T').and_then(|h| h.1.get(..5)).unwrap_or("");
    format!("{} {hour}", super::super::writer::short_date(d)).trim().to_string()
}
/// Who and when, on top of what was said.
fn header(who: &str, when: &str) -> String {
    [who, when].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}
/// The conversation of a cell, as it is read next to it.
pub(crate) fn told(t: &::spreadsheet::threads::Thread) -> String {
    let mut o: Vec<String> = t.said.iter().enumerate().map(|(k, r)| {
        let text: String = r.text.chars().take(4_000).collect();
        format!("{}{}\n{text}", if k == 0 { "" } else { "↳ " }, header(&r.author, &when(&ooxml::when::to_local(&r.date))))
    }).collect();
    if t.done {
        o.push(crate::lang::tr("Resuelto").to_string());
    }
    o.join("\n\n")
}

impl Place {
    fn read(self, app: &mut App) -> Option<Talked> {
        match self {
            Place::Cell(sheet, cell) => {
                let t = app.sheet_view()?.workbook.sheets.get(sheet)?.threads.get(&cell)?.clone();
                let said = t.said.iter().map(|r| Said { who: r.author.clone(), when: when(&ooxml::when::to_local(&r.date)), text: r.text.clone() }).collect();
                Some(Talked { said, done: t.done, ends: true })
            }
            Place::Slide(i, k) => {
                let list = app.slides()?.comments_of(i);
                let first = list.get(k)?;
                let of = |c: &presentation::edit::Comment| Said { who: c.author.clone(), when: if c.newer { when(&ooxml::when::to_local(&c.date)) } else { when(&c.date) }, text: c.text.clone() };
                Some(Talked { ends: first.newer, said: std::iter::once(of(first)).chain(list[k + 1..].iter().take_while(|c| c.reply).map(of)).collect(), done: first.done })
            }
        }
    }
    fn act(self, app: &mut App, what: Talk) -> Result<(), String> {
        let author = crate::settings::user_name();
        match self {
            Place::Cell(sheet, cell) => app.edit(|e, v| e.talk(&mut v.workbook, sheet, cell, &author, what)),
            Place::Slide(i, k) => app.with_slides(|v, _| {
                let e = v.editor.as_mut().ok_or("no se puede editar")?;
                match what {
                    Talk::New(t) => e.add_comment(i, &author, &t, (0., 0.)).map(drop),
                    Talk::Reply(t) => e.reply_comment(i, k, &author, &t).map(drop),
                    Talk::Edit(n, t) => e.edit_comment(i, k + n, &t),
                    Talk::Delete(n) => e.delete_comment(i, k + n),
                    Talk::Done(on) => e.resolve_comment(i, k, on),
                }
            }),
        }
        .ok_or_else(|| dialog::note(app))
    }
    fn title(self, new: bool) -> String {
        match self {
            Place::Cell(_, c) if new => trf!("Comentario de {}", ::spreadsheet::r1c1::cells(::spreadsheet::Range::single(c.0, c.1))),
            Place::Slide(..) if new => crate::lang::tr("Comentario").to_string(),
            _ => crate::lang::tr("Responder al comentario").to_string(),
        }
    }
}

impl App {
    /// The conversation there, or a field to start it.
    pub(in super::super) fn open_talk(&mut self, at: Place) {
        match at.read(self) {
            Some(_) => self.open_talk_on(at, 0),
            None => self.open_dialog(Box::new(Write { at, talk: None }), vec![], TEXT),
        }
    }
    /// The conversation there, with one of the things that were said chosen.
    pub(in super::super) fn open_talk_on(&mut self, at: Place, k: usize) {
        let Some(talk) = at.read(self) else { return };
        let k = k.min(talk.said.len().saturating_sub(1));
        let text = talk.said.get(k).map_or(String::new(), |s| s.text.clone());
        self.open_dialog(Box::new(Conversation { at, talk, k }), vec![], TEXT);
        // To go on writing: chosen, what there was would go with the first letter.
        if let Some(d) = &mut self.dialog {
            d.set(TEXT, &text);
        }
    }
    pub(in super::super) fn open_reply(&mut self, at: Place) {
        let Some(talk) = at.read(self) else { return };
        self.open_dialog(Box::new(Write { at, talk: Some(talk) }), vec![], TEXT);
    }
    pub(in super::super) fn resolve_talk(&mut self, at: Place) {
        let Some(talk) = at.read(self) else { return };
        // If it cannot be, it is said in the bar.
        let _ = at.act(self, Talk::Done(!talk.done));
    }
}

/// A new comment, or an answer to the one in `talk`.
struct Write {
    at: Place,
    talk: Option<Talked>,
}
impl Content for Write {
    fn title(&self) -> String {
        self.at.title(self.talk.is_none())
    }
    fn width(&self) -> f32 {
        440.
    }
    fn button(&self) -> Option<&'static str> {
        Some(if self.talk.is_some() { "Responder" } else { "Aceptar" })
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        // The last of what was said, which is what is answered.
        if let Some(s) = self.talk.as_ref().and_then(|t| t.said.last()) {
            v.push(vec![Control::Muted(header(&s.who, &s.when))]);
            let mut t: String = s.text.chars().take(SHORT * 2).collect();
            if t.len() < s.text.len() {
                t.push('…');
            }
            v.push(vec![Control::Text(t)]);
        }
        v.push(vec![Control::Lines { id: TEXT, width: 400., rows: 6 }]);
        v.push(vec![Control::Muted("Intro empieza otra línea y Ctrl+Intro acepta.".into())]);
        v
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let t = d.text(TEXT).trim_end().to_string();
        if t.trim().is_empty() {
            return Ok(());
        }
        self.at.act(app, if self.talk.is_some() { Talk::Reply(t) } else { Talk::New(t) })?;
        // If the conversation is open below.
        d.returns = Some(Box::new(()));
        Ok(())
    }
}
/// All that was said, with the chosen one to be changed.
struct Conversation {
    at: Place,
    talk: Talked,
    k: usize,
}
impl Conversation {
    /// What was changed in the text of the chosen one. Without text it stays as it was: there is a button to
    /// delete it.
    fn save(&mut self, app: &mut App, d: &Dialog) -> Result<(), String> {
        let t = d.text(TEXT).trim_end().to_string();
        if t.trim().is_empty() || self.talk.said.get(self.k).is_none_or(|s| s.text.trim_end() == t) {
            return Ok(());
        }
        self.at.act(app, Talk::Edit(self.k, t))?;
        self.again(app);
        Ok(())
    }
    fn again(&mut self, app: &mut App) {
        self.talk = self.at.read(app).unwrap_or_default();
        self.k = self.k.min(self.talk.said.len().saturating_sub(1));
    }
    fn show(&self, d: &mut Dialog) {
        d.set(TEXT, self.talk.said.get(self.k).map_or("", |s| &s.text));
    }
}
impl Content for Conversation {
    fn title(&self) -> String {
        self.at.title(true)
    }
    fn width(&self) -> f32 {
        520.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = self.talk.said.iter().enumerate().map(|(k, s)| {
            let t: String = s.text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(SHORT).collect();
            format!("{}{}: {t}", if k == 0 { "" } else { "↳ " }, header(&s.who, &s.when))
        }).collect();
        let button = |id, s: &str| Control::Button { id, text: s.into() };
        let mut v = vec![];
        if self.talk.done {
            v.push(vec![Control::Muted("Resuelto".into())]);
        }
        v.extend([
            vec![Control::List { id: LIST, width: 480., rows: self.talk.said.len().clamp(2, 7), options, selected: self.k }],
            vec![Control::Lines { id: TEXT, width: 480., rows: 5 }],
            std::iter::once(button(REPLY, "Responder…")).chain(self.talk.ends.then(|| button(DONE, if self.talk.done { "Reabrir" } else { "Resolver" }))).chain([button(DELETE, "Eliminar")]).collect(),
            vec![Control::Muted("Intro empieza otra línea y Ctrl+Intro acepta.".into())],
        ]);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let r = match a {
            Act::Choose(LIST, k) if k as usize != self.k => self.save(app, d).map(|()| {
                self.k = (k as usize).min(self.talk.said.len().saturating_sub(1));
                self.show(d);
            }),
            Act::Button(REPLY) => self.save(app, d).map(|()| {
                app.open_reply(self.at);
                d.next = app.dialog.take().map(Box::new);
            }),
            Act::Button(DONE) => self.save(app, d).and_then(|()| self.at.act(app, Talk::Done(!self.talk.done))).map(|()| self.again(app)),
            Act::Button(DELETE) => self.at.act(app, Talk::Delete(self.k)).map(|()| {
                d.close = self.k == 0;
                self.again(app);
                self.show(d);
            }),
            _ => Ok(()),
        };
        d.note = r.err();
    }
    /// An answer was written.
    fn receive(&mut self, app: &mut App, d: &mut Dialog, _: Box<dyn std::any::Any>) {
        self.again(app);
        self.k = self.talk.said.len().saturating_sub(1);
        self.show(d);
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.save(app, d)
    }
}

#[cfg(test)]
#[path = "threads_tests.rs"]
mod tests;
