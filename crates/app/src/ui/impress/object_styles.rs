//! The styles of shapes with a name: which one those chosen have, a new one with the look of a shape, and
//! changing or removing it (`presentation::edit::ObjectStyle`).
use super::super::dialog::{docked, Act, Content, Control, Dialog};
use super::*;

const LIST: u8 = 10;
const UPDATE: u8 = 11;
const REMOVE: u8 = 12;
/// In the panel, where it opens its own dialog.
pub(super) const NEW: u8 = 13;
const NAME: u8 = 10;
/// Among those of the list: the shapes do not have the same.
const SEVERAL: usize = usize::MAX;

struct Styles {
    names: Vec<String>,
    /// Zero for none.
    now: usize,
    was: usize,
}
impl Styles {
    fn of(app: &mut App) -> Option<Styles> {
        let v = app.slides()?;
        let (i, ids) = (v.current, v.styled());
        let e = v.editor.as_mut()?;
        // As many as an order can say.
        let names: Vec<String> = e.object_styles().into_iter().take(1000).map(|s| s.name).collect();
        let mut of = ids.iter().map(|id| e.object_style_of(i, *id).and_then(|n| names.iter().position(|x| *x == n)).map_or(0, |k| k + 1));
        let first = of.next()?;
        let now = if of.all(|k| k == first) { first } else { SEVERAL };
        Some(Styles { names, now, was: now })
    }
    /// The one that is chosen.
    fn name(&self) -> Option<&String> {
        self.names.get(self.now.checked_sub(1)?)
    }
    fn list(&self, width: f32) -> Control {
        let options = std::iter::once(crate::lang::tr("Ninguno").to_string()).chain(self.names.iter().cloned()).collect();
        Control::Dropdown { id: LIST, width, options, selected: self.now }
    }
    fn buttons(&self) -> Vec<Control> {
        [(UPDATE, "Actualizar"), (REMOVE, "Eliminar")].into_iter().map(|(id, s)| if self.name().is_some() { Control::Button { id, text: s.into() } } else { Control::Idle(s.into()) }).collect()
    }
    fn save_as(&self) -> Control {
        Control::Button { id: NEW, text: "Guardar como estilo…".into() }
    }
    fn put(&mut self, app: &mut App) {
        if self.now == self.was || self.now == SEVERAL {
            return;
        }
        let name = self.name().cloned();
        app.with_slides(|v, _| {
            let (i, ids) = (v.current, v.styled());
            v.editor.as_mut().ok_or("no se puede editar")?.put_object_style(i, &ids, name.as_deref())
        });
        self.was = self.now;
    }
}
impl Content for Styles {
    fn title(&self) -> String {
        "Estilo de objeto".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Estilo".into()), self.list(260.)], self.buttons().into_iter().chain([self.save_as()]).collect(), vec![Control::Muted("Al actualizarlo toma el aspecto de la forma elegida, y cambian todas las que lo tienen.".into())]]
    }
    fn brief(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![self.list(docked::ROOM)], self.buttons(), vec![self.save_as()]]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Button(NEW) => d.over(Box::new(NewStyle), vec![(NAME, String::new())], NAME),
            Act::Choose(LIST, k) => self.now = k as usize,
            Act::Button(UPDATE) => {
                let Some(name) = self.name().cloned() else { return };
                app.save_object_style(&name);
                // Which others have it: accepting gives it to all.
                if let Some(s) = Styles::of(app) {
                    self.was = s.now;
                }
            }
            Act::Button(REMOVE) => {
                let Some(name) = self.name().cloned() else { return };
                app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.remove_object_style(&name));
                if let Some(s) = Styles::of(app) {
                    *self = s;
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        self.put(app);
        Ok(())
    }
    /// There is a new one, and the shapes have it.
    fn receive(&mut self, app: &mut App, _: &mut Dialog, _: Box<dyn std::any::Any>) {
        if let Some(s) = Styles::of(app) {
            *self = s;
        }
    }
}
/// The name of a new one.
struct NewStyle;
impl Content for NewStyle {
    fn title(&self) -> String {
        "Guardar como estilo".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: 260. }], vec![Control::Muted("Guarda el relleno, la línea, los efectos y la letra de la forma elegida.".into())]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let name = d.text(NAME).trim().to_string();
        if name.is_empty() {
            return Err("Escribe un nombre".into());
        }
        let there = app.slides().and_then(|v| v.editor.as_ref()).is_some_and(|e| e.object_styles().iter().any(|s| s.name == name));
        if there {
            return Err("Ya hay un estilo con ese nombre".into());
        }
        app.save_object_style(&name);
        d.returns = Some(Box::new(()));
        Ok(())
    }
}
impl SlidesView {
    /// Those chosen that can have a style.
    /// The shapes chosen, also those of the layout.
    pub(super) fn dressed(&self) -> Vec<u32> {
        let writing = self.text.as_ref().map(|t| t.shape);
        self.shapes().iter().filter(|f| (self.sel.contains(&f.id) || writing == Some(f.id)) && !f.framed).map(|f| f.id).collect()
    }
    fn styled(&self) -> Vec<u32> {
        let writing = self.text.as_ref().map(|t| t.shape);
        self.shapes().iter().filter(|f| (self.sel.contains(&f.id) || writing == Some(f.id)) && !f.framed && !f.group && f.placeholder.is_none()).map(|f| f.id).collect()
    }
}
impl App {
    pub(super) fn has_styled(&mut self) -> bool {
        self.slides().is_some_and(|v| !v.styled().is_empty())
    }
    /// The look of the first shape chosen, as a style of that name.
    fn save_object_style(&mut self, name: &str) {
        // Of the whole shape, not of the word where the cursor is.
        if let Some(v) = self.slides() {
            let id = v.styled().first().copied();
            v.leave_text();
            if let Some(id) = id.filter(|id| !v.sel.contains(id)) {
                v.sel = vec![id];
            }
        }
        let Some(look) = self.copy_look() else { return };
        self.with_slides(|v, _| {
            let id = *v.styled().first().ok_or("elige antes un objeto")?;
            v.editor.as_mut().ok_or("no se puede editar")?.set_object_style(name, v.current, id, &look)
        });
    }
    pub(super) fn open_object_styles(&mut self, new: bool) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        if !self.has_styled() {
            return self.notify("Elige antes un objeto");
        }
        if new {
            return self.open_dialog(Box::new(NewStyle), vec![(NAME, String::new())], NAME);
        }
        if let Some(s) = Styles::of(self) {
            self.open_dialog(Box::new(s), vec![], LIST);
        }
    }
}
