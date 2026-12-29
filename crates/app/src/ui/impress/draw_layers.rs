//! RustyDraw layers dialog: show, print or lock each layer, add layers, and move the chosen
//! shapes to one. Shapes of a hidden layer are not drawn; those of a locked one cannot be chosen.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use presentation::edit::Layer;

const NEW: u8 = 10;
const ADD: u8 = 11;
const TO_DEFAULT: u8 = 12;
const ACTIVE: u8 = 13;
const WHICH: u8 = 14;
const NAME: u8 = 15;
const RENAME: u8 = 16;
const REMOVE: u8 = 17;
/// First id of the controls of each layer: four per layer.
const FIRST: u8 = 20;
/// Layers shown (ids must fit in a byte).
const MAX: usize = 50;

struct LayersDialog {
    layers: Vec<Layer>,
    /// What each layer was called when it was opened, if it was there.
    before: Vec<Option<String>>,
    /// Those taken away.
    removed: Vec<String>,
    /// The one new shapes go to.
    active: Option<usize>,
    /// The one the name field and its buttons are about.
    which: usize,
    /// Shapes chosen when it was opened.
    ids: Vec<u32>,
    /// The layer they are in, 0 for the default one, if all are in the same.
    here: Option<usize>,
    /// Whether they are to be moved to it, once accepted.
    moved: bool,
}

impl App {
    pub(super) fn open_layers_dialog(&mut self) {
        if let Err(e) = self.prepare_slides() {
            self.notify(e);
            return;
        }
        let ids: Vec<u32> = self.selected().iter().map(|x| x.0).collect();
        let Some((page, e)) = self.slides().and_then(|v| Some((v.current, v.editor.as_mut()?))) else { return };
        let layers = e.layers();
        // One that is not in the list is as the default one.
        let here = e.layer_of(page, &ids).map(|n| layers.iter().position(|l| Some(&l.name) == n.as_ref()).map_or(0, |k| k + 1));
        let active = e.active_layer.as_ref().and_then(|a| layers.iter().position(|l| l.name == *a));
        let before = layers.iter().map(|l| Some(l.name.clone())).collect();
        let name = layers.first().map(|l| l.name.clone()).unwrap_or_default();
        self.open_dialog(Box::new(LayersDialog { layers, before, removed: vec![], active, which: 0, ids, here, moved: false }), vec![(NEW, String::new()), (NAME, name)], NEW);
    }
    /// A drawing is printed with the layers for the paper, and only the editor knows them.
    pub(in crate::ui) fn load_drawing(&mut self) {
        if self.slides().is_some_and(|v| v.is_drawing()) {
            let _ = self.load_slides();
        }
    }
    /// The same before printing: also in the presentations of LibreOffice, whose shapes may be only for
    /// the printer or only for the screen.
    pub(in crate::ui) fn load_to_print(&mut self, paper: bool) {
        self.load_drawing();
        let odf = |p: &std::path::Path| p.extension().is_some_and(|e| ["odp", "otp", "fodp"].iter().any(|x| e.eq_ignore_ascii_case(x)));
        if paper && self.in_slides() && self.tabs.get(self.current).is_some_and(|p| odf(&p.path)) {
            let _ = self.load_slides();
        }
        // Where the slides are that others lead to, too.
        if self.slides().is_some_and(|v| v.editor.is_none() && v.read_cells.iter().any(|p| crate::ui::print::extras::leads_to_slides(p))) {
            let _ = self.load_slides();
        }
    }
}

impl SlidesView {
    /// The layer being drawn on, for the status bar, when it is not the default one.
    pub(in crate::ui) fn layer_status(&self) -> String {
        self.editor.as_ref().and_then(|e| e.active_layer.as_deref()).map_or(String::new(), |l| format!("     {}", trf!("Capa: {}", l.chars().take(40).collect::<String>())))
    }
}
impl LayersDialog {
    fn add(&mut self, d: &mut Dialog) -> Result<(), String> {
        if self.layers.len() >= MAX {
            return Err("No caben más capas".into());
        }
        let name = valid(d.text(NEW), self.layers.iter())?;
        self.layers.push(Layer { name, visible: true, printable: true, locked: false, says: Default::default() });
        self.before.push(None);
        d.set(NEW, "");
        if self.layers.len() == 1 {
            d.set(NAME, &self.layers[0].name);
        }
        Ok(())
    }
    fn rename(&mut self, d: &mut Dialog) -> Result<(), String> {
        let w = self.which;
        let name = valid(d.text(NAME), self.layers.iter().enumerate().filter(|l| l.0 != w).map(|l| l.1))?;
        if let Some(l) = self.layers.get_mut(w) {
            l.name = name;
        }
        Ok(())
    }
    /// Puts the layer list in the drawing if it changed, and the shapes in theirs, in one undo step.
    fn apply(&self, app: &mut App) -> Result<(), String> {
        let layers = self.layers.clone();
        let mut moves: Vec<(String, Option<String>)> = self.removed.iter().map(|n| (n.clone(), None)).collect();
        moves.extend(self.before.iter().zip(&layers).filter_map(|(b, l)| b.clone().filter(|b| *b != l.name).map(|b| (b, Some(l.name.clone())))));
        let active = self.active.and_then(|k| layers.get(k)).map(|l| l.name.clone());
        let to = self.here.filter(|_| self.moved).map(|h| h.checked_sub(1).and_then(|k| layers.get(k)).cloned());
        let ids = self.ids.clone();
        app.with_slides(|v, _| {
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            e.group(|e| {
                if e.layers() != layers {
                    e.change_layers(layers, &moves)?;
                }
                match &to {
                    Some(l) => e.poner_capa(i, &ids, l.as_ref().map(|l| l.name.as_str())),
                    None => Ok(()),
                }
            })?;
            e.active_layer = active;
            // A shape moved to a hidden or locked layer can no longer be chosen.
            if to.flatten().is_some_and(|l| !l.visible || l.locked) {
                v.sel.clear();
            }
            Ok(())
        })
        .ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

/// A name for a layer that no other has, or why not.
fn valid<'a>(s: &str, mut others: impl Iterator<Item = &'a Layer>) -> Result<String, String> {
    let n: String = s.chars().filter(|c| !c.is_control()).take(80).collect();
    let n = n.trim();
    if n.is_empty() {
        Err("Escribe antes el nombre de la capa".into())
    } else if others.any(|l| l.name == n) || odf::slides::extras::STANDARD_LAYERS.contains(&n) {
        Err("Ya hay una capa con ese nombre".into())
    } else {
        Ok(n.to_string())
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
        let to = |k: usize, id: u8| if self.here == Some(k) { Control::Idle("Está aquí".into()) } else { Control::Button { id, text: "Mover aquí".into() } };
        let short = |l: &Layer| crate::lang::own(&l.name.chars().take(40).collect::<String>());
        let mut v = vec![];
        let mut row = vec![name(crate::lang::tr("Capa por defecto").to_string()), Control::Label("Siempre visible".into())];
        if move_to {
            row.insert(1, to(0, TO_DEFAULT));
        }
        v.push(row);
        for (k, l) in self.layers.iter().take(MAX).enumerate() {
            let id = FIRST + 4 * k as u8;
            let mut row = vec![
                name(short(l)),
                Control::Checkbox { id, text: "Visible".into(), on: l.visible },
                Control::Checkbox { id: id + 1, text: "Se imprime".into(), on: l.printable },
                Control::Checkbox { id: id + 2, text: "Bloqueada".into(), on: l.locked },
            ];
            if move_to {
                row.push(to(k + 1, id + 3));
            }
            v.push(row);
        }
        v.push(vec![Control::Label("Capa nueva".into()), Control::TextField { id: NEW, width: 220. }, Control::Button { id: ADD, text: "Añadir".into() }]);
        if !self.layers.is_empty() {
            let names: Vec<String> = self.layers.iter().take(MAX).map(short).collect();
            let mut to = vec![crate::lang::tr("Capa por defecto").to_string()];
            to.extend(names.iter().cloned());
            v.push(vec![Control::Label("Las formas nuevas van a".into()), Control::Dropdown { id: ACTIVE, width: 220., options: to, selected: self.active.map_or(0, |a| a + 1) }]);
            v.push(vec![Control::Dropdown { id: WHICH, width: 170., options: names, selected: self.which }, Control::TextField { id: NAME, width: 170. }, Control::Button { id: RENAME, text: "Cambiar nombre".into() }, Control::Button { id: REMOVE, text: "Eliminar".into() }]);
            v.push(vec![Control::Muted("Las formas de una capa eliminada pasan a la capa por defecto".into())]);
        }
        if !self.layers.is_empty() {
            v.push(vec![Control::Muted("Una capa oculta no se imprime ni sale en el PDF".into())]);
        }
        if !move_to {
            v.push(vec![Control::Muted("Para mover formas a una capa, elígelas antes de abrir esto".into())]);
        }
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let r = match a {
            Act::Button(ADD) => {
                // Ready for the next one, or to put this one right.
                d.focus = NEW;
                self.add(d)
            }
            Act::Choose(ACTIVE, k) => {
                self.active = (k as usize).checked_sub(1).filter(|k| *k < self.layers.len());
                Ok(())
            }
            Act::Choose(WHICH, k) => {
                self.which = k as usize;
                d.set(NAME, self.layers.get(self.which).map_or("", |l| &l.name));
                Ok(())
            }
            Act::Button(RENAME) => self.rename(d),
            Act::Button(REMOVE) if self.which < self.layers.len() => {
                let w = self.which;
                self.layers.remove(w);
                self.here = self.here.map(|h| if h == w + 1 { 0 } else { h - (h > w + 1) as usize });
                self.removed.extend(self.before.remove(w));
                self.active = self.active.filter(|a| *a != w).map(|a| a - (a > w) as usize);
                self.which = 0;
                d.set(NAME, self.layers.first().map_or("", |l| &l.name));
                Ok(())
            }
            Act::Button(TO_DEFAULT) => {
                (self.here, self.moved) = (Some(0), true);
                Ok(())
            }
            Act::Toggle(id) | Act::Button(id) if id >= FIRST => {
                let (k, c) = (((id - FIRST) / 4) as usize, (id - FIRST) % 4);
                let Some(l) = self.layers.get_mut(k) else { return };
                match (a, c) {
                    (Act::Toggle(_), 0) => l.visible = !l.visible,
                    (Act::Toggle(_), 1) => l.printable = !l.printable,
                    (Act::Toggle(_), 2) => l.locked = !l.locked,
                    (Act::Button(_), 3) => (self.here, self.moved) = (Some(k + 1), true),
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
    /// The name of a layer is written, and after it that of the next one.
    fn enter(&self, d: &Dialog) -> Option<u8> {
        (d.focus == NEW && !d.text(NEW).trim().is_empty()).then_some(ADD)
    }
    /// What is written and was not added, or given to its layer, is not lost.
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if self.layers.get(self.which).is_some_and(|l| l.name != d.text(NAME) && !d.text(NAME).trim().is_empty()) {
            self.rename(d)?;
        }
        if !d.text(NEW).trim().is_empty() {
            self.add(d)?;
        }
        self.apply(app)
    }
}
