//! What a shape looks like, for the ones that are drawn after it.
use super::*;
use ooxml::theme::next::Kind;

pub(in crate::ui) const NAME: &str = "Usar como forma predeterminada";
pub(in crate::ui) const ORDER: Action = Action::Shared(Cmd::UsualShape);

pub(in crate::ui) fn entry() -> bar::Choice {
    op(NAME, "", ORDER)
}
impl App {
    pub(super) fn make_usual_shape(&mut self) {
        const NONE: &str = "Elige antes una forma pulsando en ella";
        let mut done = None;
        match self.view() {
            Some(View::Word(_)) => {
                let Some(id) = self.chosen_drawing() else { return self.notify(NONE) };
                self.edit_word(|e, s| {
                    let (s, kind) = e.make_usual(s, id)?;
                    done = Some(kind);
                    Ok(s)
                });
            }
            Some(View::Sheet(v)) => {
                let Some(k) = v.selected else { return self.notify(NONE) };
                done = self.edit(|e, v| e.make_usual(&mut v.workbook, v.idx, k));
            }
            Some(View::Slides(v)) => {
                let Some(id) = v.sel.first().copied() else { return self.notify(NONE) };
                done = self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.make_usual(v.current, id));
            }
            _ => {}
        }
        if let Some(kind) = done {
            self.notify(match kind {
                Kind::Shape => "Las próximas formas de este documento serán como esta",
                Kind::Line => "Las próximas líneas de este documento serán como esta",
                Kind::Text => "Los próximos cuadros de texto de este documento serán como este",
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn in_a_slide() {
        use crate::ui::impress::Op;
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        b.app.make(Action::Impress(Op::Shape(0)));
        b.app.make(Action::Color(true, Some(0xAB12CD)));
        b.app.make(ORDER);
        assert!(b.app.tabs[b.app.current].note.as_ref().is_some_and(|n| !n.is_empty()));
        b.app.make(Action::Impress(Op::Shape(2)));
        assert_eq!(b.part("ppt/slides/slide1.xml").matches("AB12CD").count(), 2);
    }
    #[test]
    fn in_a_sheet() {
        use crate::ui::{data::DataAction, data_tools::Tool};
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.paint();
        b.app.edit(|e, v| {
            let s = ::spreadsheet::shapes::Shape { fill: Some(0xAB12CD), ..::spreadsheet::shapes::Shape::new("rect") };
            e.insert_shape(&mut v.workbook, 0, [10., 10., 60., 60.], &s)
        });
        // Changing the sheet leaves nothing chosen.
        b.app.sheet_view().unwrap().selected = Some(0);
        b.app.make(ORDER);
        b.app.make(Action::Data(DataAction::Tool(Tool::Shape(3))));
        b.key(Key::Enter, false);
        let (x, theme) = (b.part("xl/drawings/drawing1.xml"), b.part("xl/theme/theme1.xml"));
        assert_eq!(x.matches("AB12CD").count(), 2, "{x} {theme}");
    }
    #[test]
    fn in_a_text() {
        use document::edit::{NewShape, ShapeKind};
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        let shape = |fill, x| NewShape { kind: ShapeKind::Rectangle, fill, shape_outline: None, text: String::new(), width: 80., height: 40., x: Some(x), y: 30. };
        b.app.edit_word(|e, s| e.insert_shape(s, &shape(Some(0xAB12CD), 30.)));
        b.paint();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let all: Vec<_> = v.pages[0].objects.iter().filter_map(|o| v.editor()?.object_at(document::edit::TextPos { p: o.source.p, i: o.source.begin })).filter_map(|id| v.find_object(id, 0)).collect();
        b.app.leave_chosen(all);
        b.app.make(ORDER);
        b.app.edit_word(|e, s| e.insert_shape(s, &shape(None, 200.)));
        let x = b.part("word/document.xml");
        assert!(x.matches("AB12CD").count() >= 2, "{x}");
    }
    #[test]
    fn with_nothing_chosen_it_only_says_so() {
        for new in [Action::New, Action::NewDocument] {
            let mut b = Bench::new();
            b.app.make(new);
            b.app.make(ORDER);
            assert!(!b.app.tabs[b.app.current].is_modified());
        }
    }
}
