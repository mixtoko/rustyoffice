//! Paste special on a slide or page: a list with what the clipboard has that can go there, and
//! it is pasted as what is chosen.
use super::super::dialog::form::{Form, Item, Values};
use super::super::writer_clip::for_others;
use super::deck::MAGIC;
use super::*;
use crate::clip::{self, Source};
use presentation::edit::ClippedChart;

/// What the next paste does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) enum Special {
    /// Asks as what.
    Ask,
    As(Kind),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) enum Kind {
    /// A chart that goes on reading its workbook, when asked.
    Linked,
    /// The same with a copy of its data.
    Chart,
    Shapes,
    /// Slides with their design, or with the one here.
    Slides(bool),
    Table,
    /// The table as a sheet that can be opened.
    Sheet,
    Picture,
    Letters,
    Plain,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Linked => "Gráfico vinculado a su libro",
            Kind::Chart => "Gráfico con una copia de sus datos",
            Kind::Shapes => "Formas que se pueden cambiar",
            Kind::Slides(true) => "Diapositivas con su diseño",
            Kind::Slides(false) => "Diapositivas con el diseño de aquí",
            Kind::Table => "Tabla",
            Kind::Sheet => "Hoja de cálculo dentro de la diapositiva",
            Kind::Picture => "Imagen",
            Kind::Letters => "Texto con su formato",
            Kind::Plain => "Texto sin formato",
        }
    }
}
pub(in crate::ui) const LIST: u8 = 10;
pub(in crate::ui) const NOTHING: &str = "No hay nada copiado que se pueda pegar aquí";
pub(in crate::ui) const CHANGED: &str = "Lo copiado ha cambiado: elige otra vez cómo pegarlo";
pub(in crate::ui) const OTHER_WAY: &str = "No se ha podido pegar así: prueba con otra forma de la lista";

/// The list to choose from. `paste` is the order that pastes it as that.
pub(in crate::ui) fn kind_list(kinds: Vec<Kind>, paste: impl Fn(Kind) -> Action + 'static) -> Form {
    let names = kinds.iter().map(|k| crate::lang::tr(k.name()).to_string()).collect::<Vec<_>>();
    let rows = names.len().clamp(3, 8);
    let accept = move |app: &mut App, v: &Values| {
        let k = *kinds.get(v.choice(LIST)).ok_or("Elige algo de la lista")?;
        app.shared.chosen = Some(paste(k));
        Ok(())
    };
    let mut f = Form::new("Pegado especial", vec![Item::List(LIST, rows, names, 0)], Box::new(accept));
    (f.width, f.button) = (400., Some("Pegar"));
    f
}
/// A chart alone, and whether it can be linked. A workbook that was never saved is said when it is chosen.
pub(in crate::ui) fn linked_kinds(b: &[u8]) -> Vec<Kind> {
    match clip::guarded(|| ClippedChart::read(b)) {
        None => vec![],
        Some(_) if ClippedChart::link(b).is_some() || ClippedChart::lacks_file(b) => vec![Kind::Chart, Kind::Linked],
        Some(_) => vec![Kind::Chart],
    }
}
/// The workbook of a copied chart and its part, if it can be linked. Nothing is read of the workbook.
pub(in crate::ui) fn linked(b: &[u8]) -> Result<(String, Vec<u8>), &'static str> {
    if ClippedChart::lacks_file(b) {
        return Err("Guarda antes el libro del gráfico y vuelve a copiarlo: el vínculo lleva a su archivo");
    }
    let (target, xml) = ClippedChart::link(b).ok_or("el gráfico copiado no se entiende")?;
    // Another program could have put anything there.
    crate::file_link::check(&target, None).map_err(|e| e.message())?;
    Ok((target, xml))
}

impl App {
    /// Asks the window for the clipboard, to choose then.
    pub(super) fn ask_special(&mut self) -> Option<WindowCommand> {
        self.values_only = false;
        self.shared.special = Some(Special::Ask);
        Some(WindowCommand::Paste)
    }
    pub(in crate::ui) fn paste_special(&mut self, s: Special, c: &mut dyn Source) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let kinds = self.kinds_there(c);
        match s {
            Special::Ask if kinds.is_empty() => self.notify(NOTHING),
            Special::Ask => self.open_dialog(Box::new(kind_list(kinds, |k| super::deck::deck(DeckCmd::PasteAs(k)))), vec![], LIST),
            // Another program may have copied something else meanwhile.
            Special::As(k) if !kinds.contains(&k) => self.notify(CHANGED),
            Special::As(k) => self.paste_as(k, c),
        }
    }
    /// What the clipboard has that can go where it would be pasted.
    fn kinds_there(&mut self, c: &mut dyn Source) -> Vec<Kind> {
        let text = c.text().filter(|t| !t.trim().is_empty());
        let own = text.as_deref().is_some_and(|t| self.own_slide_text(t));
        let mut v = vec![];
        // The notes and the outline only take letters.
        let letters = self.in_outline() || self.slides().is_some_and(|v| v.notes_field.is_some());
        if !letters {
            if c.has(clip::SHAPES) {
                match c.read(clip::SHAPES).and_then(for_others) {
                    Some(b) if b.starts_with(MAGIC) => v.extend([Kind::Slides(true), Kind::Slides(false)]),
                    Some(b) => {
                        let charts = linked_kinds(&b);
                        v.extend(if charts.is_empty() { vec![Kind::Shapes] } else { charts });
                    }
                    None => {}
                }
            }
            if c.has(clip::HTML) && text.as_deref().is_some_and(|t| t.contains('\t')) {
                v.extend([Kind::Table, Kind::Sheet]);
            }
            if clip::IMAGES.iter().any(|m| c.has(m)) {
                v.push(Kind::Picture);
            }
        }
        if text.is_some() {
            if !letters && (own || c.has(clip::HTML)) {
                v.push(Kind::Letters);
            }
            v.push(Kind::Plain);
        }
        v
    }
    fn paste_as(&mut self, k: Kind, c: &mut dyn Source) {
        let text = c.text();
        let t = text.clone().unwrap_or_default();
        if !matches!(k, Kind::Letters | Kind::Plain) {
            if let Some(v) = self.slides() {
                v.leave_text();
            }
        }
        let done = match k {
            Kind::Linked => match c.read(clip::SHAPES).and_then(for_others).ok_or(NOTHING).and_then(|b| linked(&b).map(|_| b)) {
                Ok(b) => self.paste_linked_on_slide(&b),
                Err(e) => return self.notify(e),
            },
            Kind::Chart | Kind::Shapes | Kind::Slides(_) => {
                self.values_only = k == Kind::Slides(false);
                // Those copied here are not read again.
                let done = self.paste_shapes_from(text.as_deref(), c) || !t.is_empty() && self.slides().is_some_and(|v| v.copied_text().is_some_and(|o| clean(o) == clean(&t))) && {
                    self.paste_slides(&t, false);
                    true
                };
                self.values_only = false;
                done
            }
            Kind::Table => self.paste_table_on_slide(text.as_deref(), c),
            Kind::Sheet => {
                self.paste_as_sheet(c);
                true
            }
            Kind::Picture => c.image().map(|b| self.paste_image(b)).is_some(),
            Kind::Letters | Kind::Plain => {
                // The shapes copied here are known by their text, which is all that is wanted now.
                let shapes = self.slides().and_then(|v| v.clip.take());
                let plain = k == Kind::Plain;
                if plain || !(self.paste_prose(Some(&t), c) || self.paste_in_shape_with_look(Some(&t), c)) {
                    self.paste_slides(&t, plain);
                }
                if let Some(v) = self.slides().filter(|v| v.clip.is_none()) {
                    v.clip = shapes;
                }
                true
            }
        };
        if !done {
            self.notify(OTHER_WAY);
        }
    }
}
fn clean(s: &str) -> String {
    s.replace("\r\n", "\n").trim_end().to_string()
}

#[cfg(test)]
#[path = "paste_special_tests.rs"]
mod tests;
