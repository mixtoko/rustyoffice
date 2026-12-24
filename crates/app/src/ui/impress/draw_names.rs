//! Name, title and description of a shape: what a reader hears, and what tells it apart in lists.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::draw_cmds::DrawCmd;
use super::*;

const NAME: u8 = 10;
const TITLE: u8 = 11;
const TEXT: u8 = 12;
const DECORATIVE: u8 = 13;

/// The shape, and whether there is nothing to tell of it.
struct NamesDialog(u32, bool);

impl App {
    pub(super) fn open_names_dialog(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let id = self.affected().first().copied();
        let l = self.slides().and_then(|v| {
            let i = v.current;
            let e = v.editor.as_mut()?;
            Some((id?, e.labels(i, id?)?, e.decorative(i, id?)))
        });
        let Some((id, [name, title, text], decorative)) = l else { return self.notify("Elige antes una forma") };
        self.open_dialog(Box::new(NamesDialog(id, decorative)), vec![(NAME, name), (TITLE, title), (TEXT, text)], NAME);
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
            vec![Control::Checkbox { id: DECORATIVE, text: "Es solo un adorno: el lector de pantalla se lo salta".into(), on: self.1 }],
            vec![Control::Muted("La descripción es lo que oye quien usa un lector de pantalla".into())],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if a == Act::Toggle(DECORATIVE) {
            self.1 = !self.1;
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (id, decorative, l) = (self.0, self.1, [NAME, TITLE, TEXT].map(|k| d.text(k).to_string()));
        let set = app.with_slides(|v, _| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                e.set_labels(i, id, &l)?;
                e.set_decorative(i, id, decorative)
            })
        });
        set.ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}
/// The entry of the right-click menu that opens the dialog.
pub(in crate::ui) fn entry() -> bar::Choice {
    op("Nombre y descripción…", "", Action::Impress(Op::Drawing(OpD::Tool(DrawCmd::NamesDialog))))
}
