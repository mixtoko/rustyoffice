//! RustyDraw layers dialog: show, print or lock each layer, add layers, and move the chosen
//! shapes to one. Shapes of a hidden layer are not drawn; those of a locked one cannot be chosen.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use presentation::edit::Layer;

const NEW: u8 = 10;
const ADD: u8 = 11;
const TO_DEFAULT: u8 = 12;
/// First id of the controls of each layer: four per layer.
const FIRST: u8 = 20;
/// Layers shown (ids must fit in a byte).
const MAX: usize = 50;

struct LayersDialog {
    layers: Vec<Layer>,
    /// Shapes chosen when it was opened.
    ids: Vec<u32>,
}

impl App {
    pub(super) fn open_layers_dialog(&mut self) {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        let ids: Vec<u32> = self.selected().iter().map(|x| x.0).collect();
        let Some(e) = self.slides().and_then(|v| v.editor.as_mut()) else { return };
        let layers = e.layers();
        self.open_dialog(Box::new(LayersDialog { layers, ids }), vec![(NEW, String::new())], NEW);
    }
}

impl LayersDialog {
    /// Puts the layer list in the drawing (one undo step) if it changed.
    fn apply(&self, app: &mut App) -> Result<(), String> {
        let layers = self.layers.clone();
        app.with_slides(|v, _| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            if e.layers() != layers {
                e.poner_capas(layers)?;
            }
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
    fn move_to(&self, app: &mut App, layer: Option<String>) -> Result<(), String> {
        if self.ids.is_empty() {
            return Err("Elige antes las formas que quieres mover".into());
        }
        self.apply(app)?;
        let ids = self.ids.clone();
        app.with_slides(|v, _| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.poner_capa(i, &ids, layer.as_deref())?;
            // A shape moved to a hidden or locked layer can no longer be chosen.
            v.sel.clear();
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

impl Content for LayersDialog {
    fn title(&self) -> String {
        "Capas".into()
    }
    fn width(&self) -> f32 {
        620.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let move_to = !self.ids.is_empty();
        let name = |s: String| Control::Column(170., vec![vec![Control::Label(s)]]);
        let mut v = vec![];
        let mut row = vec![name(crate::lang::tr("Capa por defecto").to_string()), Control::Muted("Siempre visible".into())];
        if move_to {
            row.insert(1, Control::Button { id: TO_DEFAULT, text: "Mover aquí".into() });
        }
        v.push(row);
        for (k, l) in self.layers.iter().take(MAX).enumerate() {
            let id = FIRST + 4 * k as u8;
            let mut row = vec![
                name(l.name.chars().take(40).collect()),
                Control::Checkbox { id, text: "Visible".into(), on: l.visible },
                Control::Checkbox { id: id + 1, text: "Se imprime".into(), on: l.printable },
                Control::Checkbox { id: id + 2, text: "Bloqueada".into(), on: l.locked },
            ];
            if move_to {
                row.push(Control::Button { id: id + 3, text: "Mover aquí".into() });
            }
            v.push(row);
        }
        v.push(vec![Control::Label("Capa nueva".into()), Control::TextField { id: NEW, width: 220. }, Control::Button { id: ADD, text: "Añadir".into() }]);
        if !move_to {
            v.push(vec![Control::Muted("Para mover formas a una capa, elígelas antes de abrir esto".into())]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let r = match a {
            Act::Button(ADD) => {
                let n: String = d.text(NEW).chars().filter(|c| !c.is_control()).take(80).collect();
                let n = n.trim();
                if n.is_empty() {
                    Err("Escribe antes el nombre de la capa".into())
                } else if self.layers.iter().any(|l| l.name == n) || odf::slides::extras::STANDARD_LAYERS.contains(&n) {
                    Err("Ya hay una capa con ese nombre".into())
                } else if self.layers.len() >= MAX {
                    Err("No caben más capas".into())
                } else {
                    self.layers.push(Layer { name: n.to_string(), visible: true, printable: true, locked: false });
                    d.set(NEW, "");
                    Ok(())
                }
            }
            Act::Button(TO_DEFAULT) => self.move_to(app, None).map(|_| d.close = true),
            Act::Toggle(id) | Act::Button(id) if id >= FIRST => {
                let (k, c) = (((id - FIRST) / 4) as usize, (id - FIRST) % 4);
                let Some(l) = self.layers.get_mut(k) else { return };
                match (a, c) {
                    (Act::Toggle(_), 0) => l.visible = !l.visible,
                    (Act::Toggle(_), 1) => l.printable = !l.printable,
                    (Act::Toggle(_), 2) => l.locked = !l.locked,
                    (Act::Button(_), 3) => {
                        let name = l.name.clone();
                        return match self.move_to(app, Some(name)) {
                            Ok(()) => d.close = true,
                            Err(e) => d.note = Some(e),
                        };
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = r {
            d.note = Some(e);
        }
    }
    fn accept(&mut self, app: &mut App, _d: &mut Dialog) -> Result<(), String> {
        self.apply(app)
    }
}
