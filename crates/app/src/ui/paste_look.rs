//! What is pasted, with the look it had where it was copied, with that of the place it goes to, or as
//! text alone. It can be chosen before pasting, and after it in a small button beside what was pasted.
use super::*;
use crate::clip::{self, Source};
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Look {
    Source,
    Here,
    Text,
}
/// What was found in the clipboard, and so what can be chosen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Took {
    /// It names the colours, the letters or the styles of its document: those of this one, usually.
    Themed,
    /// A page in a document or in the text of a slide: its emphasis, its lists and what somebody chose for its letters, unless all of
    /// its look is asked for.
    Page,
    /// It says itself how it looks (a page of another program, cells).
    Fixed,
    /// Slides: they bring their design.
    Slides,
    /// Copied in this same document.
    Own,
}
impl Took {
    /// Whether they are as they were if nothing is asked.
    fn usual(self) -> Look {
        if matches!(self, Took::Fixed | Took::Slides) { Look::Source } else { Look::Here }
    }
    fn choices(self, text: bool) -> Vec<Look> {
        let mut v = match self {
            Took::Themed | Took::Page | Took::Slides => vec![Look::Source, Look::Here],
            Took::Fixed => vec![Look::Source],
            Took::Own => vec![Look::Here],
        };
        v.extend((text && self != Took::Slides).then_some(Look::Text));
        v
    }
}
/// Where it was pasted: undoing goes back there, but not always to what was selected.
struct Before {
    slide: usize,
    chosen: Vec<u32>,
    text: Option<impress::InText>,
}
/// The last thing pasted, while nothing else is done.
pub(super) struct Pasted {
    /// The document, its version and the sheet or the slide in view.
    at: (u64, u64, usize),
    choices: Vec<Look>,
    now: Look,
    /// Only an amount for each thing that was read, to know that it is still there.
    read: Vec<(String, u64)>,
    before: Option<Before>,
}
#[derive(Default)]
pub(super) struct Pasting {
    /// Asked for the paste that comes.
    pub how: Option<Look>,
    /// It is instead of what was pasted.
    pub again: Option<Look>,
    pub took: Option<Took>,
    pub last: Option<Pasted>,
}

/// A clipboard that remembers what was read from it.
struct Heard<'a> {
    from: &'a mut dyn Source,
    read: Vec<(String, u64)>,
    /// Read before pasting, so as not to ask for it twice.
    ready: Vec<(String, Option<Vec<u8>>)>,
}
fn amount(b: &[u8]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    b.hash(&mut h);
    h.finish()
}
/// How the text is called among what was read.
const TEXT: &str = "";
impl<'a> Heard<'a> {
    fn new(from: &'a mut dyn Source) -> Heard<'a> {
        Heard { from, read: vec![], ready: vec![] }
    }
    /// Whether it has what was read then.
    fn still_has(&mut self, read: &[(String, u64)]) -> bool {
        read.iter().all(|(mime, was)| {
            let b = if mime == TEXT { self.from.text().map(String::into_bytes) } else { self.from.read(mime) };
            let same = b.as_deref().map_or(0, amount) == *was;
            self.ready.push((mime.clone(), b));
            same
        })
    }
    fn take(&mut self, mime: &str) -> Option<Option<Vec<u8>>> {
        let k = self.ready.iter().position(|r| r.0 == mime)?;
        Some(self.ready.swap_remove(k).1)
    }
    fn note(&mut self, mime: &str, b: Option<&[u8]>) {
        if !self.read.iter().any(|r| r.0 == mime) {
            self.read.push((mime.to_string(), b.map_or(0, amount)));
        }
    }
}
impl Source for Heard<'_> {
    fn text(&mut self) -> Option<String> {
        let s = match self.take(TEXT) {
            Some(b) => b.and_then(|b| String::from_utf8(b).ok()),
            None => self.from.text(),
        };
        self.note(TEXT, s.as_deref().map(str::as_bytes));
        s
    }
    fn has(&mut self, mime: &str) -> bool {
        self.from.has(mime)
    }
    fn read(&mut self, mime: &str) -> Option<Vec<u8>> {
        let b = self.take(mime).unwrap_or_else(|| self.from.read(mime));
        self.note(mime, b.as_deref());
        b
    }
}

/// The names of the three, in the menus and in the button.
pub(super) fn name(l: Look) -> &'static str {
    match l {
        Look::Source => "Conservar formato de origen",
        Look::Here => "Usar el formato del destino",
        Look::Text => "Solo texto",
    }
}
const SIZE: (f32, f32) = (36., 24.);

impl App {
    /// Pastes what is on the clipboard: the formats the place understands best, else the text.
    pub fn paste_from(&mut self, c: &mut dyn Source) {
        let mut c = Heard::new(c);
        let last = match self.pasting.again.take() {
            Some(how) => {
                let Some(last) = self.pasting.last.take().filter(|l| self.pasted_at() == Some(l.at)) else { return };
                if !c.still_has(&last.read) {
                    return self.notify("Lo copiado ya no está en el portapapeles");
                }
                self.make(Action::Undo);
                if let (Some(b), Some(v)) = (&last.before, self.slides()) {
                    if b.slide < v.num() {
                        v.current = b.slide;
                        (v.sel, v.text) = (b.chosen.clone(), b.text.clone());
                    }
                }
                self.pasting.how = Some(how);
                Some(last)
            }
            None => None,
        };
        self.pasting.last = None;
        self.pasting.took = None;
        self.values_only |= self.pasting.how == Some(Look::Text);
        let how = if self.values_only { Some(Look::Text) } else { self.pasting.how };
        // What is written in a field, a cell or a dialog is not of the document.
        let on_document = self.nothing_over() && self.focus.is_none() && self.common_field().is_none() && !self.is_editing() && self.sheet_name.is_none() && !(self.writes_in_shape() && matches!(self.view(), Some(View::Sheet(_))));
        let at = self.pasted_at();
        let (chosen, before) = match last {
            Some(l) => (Some(l.choices), l.before),
            None => (None, self.slides().filter(|v| v.notes_field.is_none()).map(|v| Before { slide: v.current, chosen: v.sel.clone(), text: v.text.clone() })),
        };
        self.paste_guarded(&mut c);
        self.pasting.how = None;
        self.values_only = false;
        let took = self.pasting.took.take();
        let choices = chosen.or_else(|| Some(took?.choices(c.read.iter().any(|r| r.0 == TEXT && r.1 != 0))));
        let now = self.pasted_at();
        let same = |a: (u64, u64, usize), b: (u64, u64, usize)| (a.0, a.1) == (b.0, b.1);
        if let (true, Some(choices), Some(was), Some(at)) = (on_document, choices.filter(|v| v.len() > 1), at, now) {
            if was.0 == at.0 && !same(was, at) && self.can_go_back() {
                let now = how.or(took.map(Took::usual)).filter(|h| choices.contains(h)).unwrap_or(choices[0]);
                self.pasting.last = Some(Pasted { at, choices, now, read: c.read, before });
            }
        }
    }
    /// The document, how many changes it has and what is in view.
    pub(super) fn pasted_at(&self) -> Option<(u64, u64, usize)> {
        let p = self.tabs.get(self.current)?;
        let (version, place) = match &p.view {
            View::Word(v) => (v.version().unwrap_or(0), 0),
            View::Sheet(v) => (p.editor.as_ref().map_or(0, |e| e.version()), v.idx),
            View::Slides(v) => {
                let mut h = std::hash::DefaultHasher::new();
                v.editor.as_ref().map(|e| e.versions()).hash(&mut h);
                (h.finish(), v.current)
            }
            _ => return None,
        };
        Some((p.id, version, place))
    }
    /// Something was done: a document read to be edited is not a change.
    fn can_go_back(&self) -> bool {
        let Some(p) = self.tabs.get(self.current) else { return false };
        match &p.view {
            View::Word(v) => v.with_editor(|e| e.can().0) == Some(true),
            View::Slides(v) => v.editor.as_ref().is_some_and(|e| e.can().0),
            _ => true,
        }
    }
    /// Copied shapes or charts, with the look that was asked for them.
    pub(super) fn looking(&mut self, b: Vec<u8>) -> Vec<u8> {
        self.pasting.took = Some(Took::Themed);
        if self.keeps_look() { clip::guarded(|| Some(presentation::edit::with_its_look(&b))).unwrap_or(b) } else { b }
    }
    pub(super) fn keeps_look(&self) -> bool {
        self.pasting.how == Some(Look::Source)
    }
    pub(super) fn takes_look_here(&self) -> bool {
        self.pasting.how == Some(Look::Here)
    }
    /// One of the button: instead of what was pasted.
    pub(super) fn paste_again(&mut self, l: Look) -> Option<WindowCommand> {
        if self.pasting.last.as_ref().is_none_or(|p| p.now == l) {
            return None;
        }
        self.pasting.again = Some(l);
        Some(WindowCommand::Paste)
    }
    pub(super) fn pasted_menu(&mut self) {
        let Some(c) = self.pasted_box() else { return };
        let Some(p) = &self.pasting.last else { return };
        let v: Vec<_> = p.choices.iter().map(|l| bar::op(format!("{}{}", if *l == p.now { "✓ " } else { bar::NO_MARK }, crate::lang::tr(name(*l))), "", Action::PastedAs(*l))).collect();
        self.open_menu(c[0], c[1] + c[3], v);
    }
    /// It goes away with whatever is done next.
    fn pasted_box(&mut self) -> Option<Rect> {
        let at = self.pasting.last.as_ref()?.at;
        if self.pasted_at() != Some(at) {
            return None;
        }
        let object = self.chosen_on_screen();
        let at = match self.view()? {
            View::Word(v) => match object {
                Some(b) => b,
                None => v.cursor().map(|(page, c)| v.to_screen(page, c))?,
            },
            View::Sheet(v) => match v.selected {
                Some(k) => v.object_box(k)?,
                None => v.bbox(v.selection()?.0),
            },
            View::Slides(v) => v.pasted_box()?,
            _ => return None,
        };
        self.options_box(at)
    }
    /// The place of a button of options at the corner of something.
    pub(super) fn options_box(&self, [ax, ay, aw, ah]: Rect) -> Option<Rect> {
        let [x, y, w, h] = self.content;
        // Out of sight, it is not in the way of anything.
        if ax > x + w || ay > y + h || ax + aw < x || ay + ah < y {
            return None;
        }
        Some([(ax + aw + 4.).clamp(x, (x + w - SIZE.0).max(x)), (ay + ah + 4.).clamp(y, (y + h - SIZE.1).max(y)), SIZE.0, SIZE.1])
    }
    pub(super) fn paint_pasted(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if self.pasting.last.as_ref().is_some_and(|p| self.pasted_at() != Some(p.at)) && self.pasting.again.is_none() {
            self.pasting.last = None;
        }
        if self.show.is_some() || self.is_reading() || self.focus.is_some() || self.is_editing() {
            return;
        }
        if let Some(c) = self.pasted_box() {
            self.paint_options(o, c, ribbon::icons::PASTE, Action::PastedMenu, bar::help(Action::PastedMenu), t);
        }
    }
    pub(super) fn paint_options(&mut self, o: &mut Vec<Command>, [x, y, w, h]: Rect, icon: ribbon::icons::Icon, a: Action, help: &'static str, t: &Theme) {
        let over = inside([x, y, w, h], self.mouse.0, self.mouse.1);
        o.push(Command::Rect { x, y, w, h, color: if over { t.over } else { t.bar } });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        let paint = ribbon::icons::Paint { main: t.text, accent: t.accent, pale: t.line, paper: t.bar, given: None };
        self.draw_icon(o, icon, (x + 13., y + h / 2.), 16., &paint);
        o.push(Command::Polygon { points: vec![(x + 25., y + h / 2. - 2.), (x + 32., y + h / 2. - 2.), (x + 28.5, y + h / 2. + 2.)], color: t.text });
        if over {
            self.help = Some((help, x, y + h));
            self.help_keys = "";
        }
        self.areas.push(([x, y, w, h], a));
    }
}

#[cfg(test)]
#[path = "paste_look_tests.rs"]
mod tests;
