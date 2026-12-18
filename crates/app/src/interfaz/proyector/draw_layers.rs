//! RustyDraw layers dialog: show, print or lock each layer, add layers, and move the chosen
//! shapes to one. Shapes of a hidden layer are not drawn; those of a locked one cannot be chosen.
use super::super::dialogo::{Act, Contenido, Control, Dialogo};
use super::*;
use presentacion::edicion::Layer;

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
        if let Err(e) = self.preparar_laminas() {
            self.anotar(e);
            return;
        }
        let ids: Vec<u32> = self.elegidas().iter().map(|x| x.0).collect();
        let Some(e) = self.laminas().and_then(|v| v.editor.as_mut()) else { return };
        let layers = e.capas();
        self.abrir_dialogo(Box::new(LayersDialog { layers, ids }), vec![(NEW, String::new())], NEW);
    }
}

impl LayersDialog {
    /// Puts the layer list in the drawing (one undo step) if it changed.
    fn apply(&self, app: &mut App) -> Result<(), String> {
        let layers = self.layers.clone();
        app.en_laminas(|v, _| {
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            if e.capas() != layers {
                e.poner_capas(layers)?;
            }
            Ok(())
        })
        .ok_or_else(|| app.pestanas.get(app.actual).and_then(|p| p.nota.clone()).unwrap_or_default())
    }
    fn move_to(&self, app: &mut App, layer: Option<String>) -> Result<(), String> {
        if self.ids.is_empty() {
            return Err("Elige antes las formas que quieres mover".into());
        }
        self.apply(app)?;
        let ids = self.ids.clone();
        app.en_laminas(|v, _| {
            let i = v.actual;
            v.editor.as_mut().ok_or("no se puede editar")?.poner_capa(i, &ids, layer.as_deref())?;
            // A shape moved to a hidden or locked layer can no longer be chosen.
            v.sel.clear();
            Ok(())
        })
        .ok_or_else(|| app.pestanas.get(app.actual).and_then(|p| p.nota.clone()).unwrap_or_default())
    }
}

impl Contenido for LayersDialog {
    fn titulo(&self) -> String {
        "Capas".into()
    }
    fn ancho(&self) -> f32 {
        620.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mover = !self.ids.is_empty();
        let name = |s: String| Control::Columna(170., vec![vec![Control::Rotulo(s)]]);
        let mut v = vec![];
        let mut fila = vec![name(crate::idioma::tr("Capa por defecto").to_string()), Control::Tenue("Siempre visible".into())];
        if mover {
            fila.insert(1, Control::Boton { id: TO_DEFAULT, texto: "Mover aquí".into() });
        }
        v.push(fila);
        for (k, l) in self.layers.iter().take(MAX).enumerate() {
            let id = FIRST + 4 * k as u8;
            let mut fila = vec![
                name(l.name.chars().take(40).collect()),
                Control::Casilla { id, texto: "Visible".into(), si: l.visible },
                Control::Casilla { id: id + 1, texto: "Se imprime".into(), si: l.printable },
                Control::Casilla { id: id + 2, texto: "Bloqueada".into(), si: l.locked },
            ];
            if mover {
                fila.push(Control::Boton { id: id + 3, texto: "Mover aquí".into() });
            }
            v.push(fila);
        }
        v.push(vec![Control::Rotulo("Capa nueva".into()), Control::Campo { id: NEW, ancho: 220. }, Control::Boton { id: ADD, texto: "Añadir".into() }]);
        if !mover {
            v.push(vec![Control::Tenue("Para mover formas a una capa, elígelas antes de abrir esto".into())]);
        }
        v
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        let r = match a {
            Act::Boton(ADD) => {
                let n: String = d.texto(NEW).chars().filter(|c| !c.is_control()).take(80).collect();
                let n = n.trim();
                if n.is_empty() {
                    Err("Escribe antes el nombre de la capa".into())
                } else if self.layers.iter().any(|l| l.name == n) || odf::laminas::extras::STANDARD_LAYERS.contains(&n) {
                    Err("Ya hay una capa con ese nombre".into())
                } else if self.layers.len() >= MAX {
                    Err("No caben más capas".into())
                } else {
                    self.layers.push(Layer { name: n.to_string(), visible: true, printable: true, locked: false });
                    d.poner(NEW, "");
                    Ok(())
                }
            }
            Act::Boton(TO_DEFAULT) => self.move_to(app, None).map(|_| d.cerrar = true),
            Act::Marcar(id) | Act::Boton(id) if id >= FIRST => {
                let (k, c) = (((id - FIRST) / 4) as usize, (id - FIRST) % 4);
                let Some(l) = self.layers.get_mut(k) else { return };
                match (a, c) {
                    (Act::Marcar(_), 0) => l.visible = !l.visible,
                    (Act::Marcar(_), 1) => l.printable = !l.printable,
                    (Act::Marcar(_), 2) => l.locked = !l.locked,
                    (Act::Boton(_), 3) => {
                        let name = l.name.clone();
                        return match self.move_to(app, Some(name)) {
                            Ok(()) => d.cerrar = true,
                            Err(e) => d.nota = Some(e),
                        };
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = r {
            d.nota = Some(e);
        }
    }
    fn aceptar(&mut self, app: &mut App, _d: &mut Dialogo) -> Result<(), String> {
        self.apply(app)
    }
}
