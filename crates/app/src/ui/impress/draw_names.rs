//! Name, title and description of a shape: what a reader hears, and what tells it apart in lists.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::draw_cmds::DrawCmd;
use super::*;

const NAME: u8 = 10;
const TITLE: u8 = 11;
const TEXT: u8 = 12;

struct NamesDialog(u32);

impl App {
    pub(super) fn open_names_dialog(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let id = self.affected().first().copied();
        let l = self.slides().and_then(|v| {
            let i = v.current;
            Some((id?, v.editor.as_mut()?.labels(i, id?)?))
        });
        let Some((id, [name, title, text])) = l else { return self.notify("Elige antes una forma") };
        self.open_dialog(Box::new(NamesDialog(id)), vec![(NAME, name), (TITLE, title), (TEXT, text)], NAME);
    }
}

impl Content for NamesDialog {
    fn title(&self) -> String {
        "Nombre y descripción".into()
    }
    fn width(&self) -> f32 {
        480.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(110., vec![vec![Control::Label(s.into())]]);
        vec![
            vec![tag("Nombre"), Control::TextField { id: NAME, width: 320. }],
            vec![tag("Título"), Control::TextField { id: TITLE, width: 320. }],
            vec![tag("Descripción"), Control::Lines { id: TEXT, width: 320., rows: 4 }],
            vec![Control::Muted("La descripción es lo que oye quien usa un lector de pantalla".into())],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, _: Act) {}
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (id, l) = (self.0, [NAME, TITLE, TEXT].map(|k| d.text(k).to_string()));
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_labels(v.current, id, &l)).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}
/// The entry of the right-click menu that opens the dialog.
pub(in crate::ui) fn entry() -> bar::Choice {
    op("Nombre y descripción…", "", Action::Impress(Op::Drawing(OpD::Tool(DrawCmd::NamesDialog))))
}
