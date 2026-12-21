//! Where a click leads in the show: a slide, a move of the show or a web page. Chosen for whole
//! objects here, and for texts in the hyperlink dialog.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use presentation::{ClickAction, JUMPS};

const KIND: u8 = 40;
const SLIDE: u8 = 41;
pub(in crate::ui) const ADDRESS: u8 = 2;
/// With more slides than these, their titles are not read to list them.
const TITLES: usize = 300;

/// What the user typed, as an address: `sample.org` is a web page, `ana@sample.org` a mail.
pub(in crate::ui) fn address(s: &str) -> String {
    let s = s.trim();
    let l = s.to_lowercase();
    if s.is_empty() || l.contains(':') || s.contains(char::is_whitespace) {
        return s.to_string();
    }
    if s.contains('@') {
        format!("mailto:{s}")
    } else if s.contains('.') {
        format!("https://{s}")
    } else {
        s.to_string()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Nothing,
    Web,
    Slide,
    Jump(usize),
}
/// The rows of a dialog that say where a click leads.
pub(in crate::ui) struct Target {
    kinds: Vec<Kind>,
    kind: usize,
    slide: usize,
    slides: Vec<String>,
}
impl Target {
    /// `nothing`: whether «no action» can be chosen. Returns the address to edit too.
    pub fn new(v: &mut SlidesView, now: Option<&ClickAction>, nothing: bool) -> (Target, String) {
        let mut kinds = if nothing { vec![Kind::Nothing] } else { vec![] };
        kinds.extend([Kind::Web, Kind::Slide]);
        kinds.extend((0..JUMPS.len()).map(Kind::Jump));
        let (kind, slide, address) = match now {
            Some(ClickAction::Web(u)) => (Kind::Web, 0, u.clone()),
            Some(ClickAction::Slide(k)) => (Kind::Slide, *k, String::new()),
            Some(ClickAction::Jump(k)) => (Kind::Jump(*k), 0, String::new()),
            None => (if nothing { Kind::Nothing } else { Kind::Web }, 0, String::new()),
        };
        let n = v.num();
        let slides = (0..n).map(|i| if n <= TITLES { format!("{}. {}", i + 1, v.title(i)) } else { (i + 1).to_string() }).collect();
        (Target { kind: kinds.iter().position(|k| *k == kind).unwrap_or(0), kinds, slide, slides }, address)
    }
    pub fn is_web(&self) -> bool {
        self.kinds[self.kind] == Kind::Web
    }
    pub fn rows(&self) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(90., vec![vec![Control::Label(s.to_string())]]);
        let name = |k: &Kind| match k {
            Kind::Nothing => "Nada",
            Kind::Web => "Página web o correo",
            Kind::Slide => "Una diapositiva",
            Kind::Jump(j) => JUMPS[*j].1,
        };
        let mut v = vec![vec![tag("Lleva a"), Control::Dropdown { id: KIND, width: 350., options: self.kinds.iter().map(|k| crate::lang::tr(name(k)).to_string()).collect(), selected: self.kind }]];
        match self.kinds[self.kind] {
            Kind::Web => v.push(vec![tag("Dirección"), Control::TextField { id: ADDRESS, width: 350. }]),
            Kind::Slide => v.push(vec![Control::List { id: SLIDE, width: 440., rows: 8, options: self.slides.clone(), selected: self.slide }]),
            _ => {}
        }
        v
    }
    pub fn touch(&mut self, a: Act) {
        match a {
            Act::Choose(KIND, k) => self.kind = (k as usize).min(self.kinds.len() - 1),
            Act::Choose(SLIDE, k) => self.slide = k as usize,
            _ => {}
        }
    }
    /// What was chosen; `None` with no action or an empty address.
    pub fn value(&self, d: &Dialog) -> Result<Option<ClickAction>, String> {
        Ok(match self.kinds[self.kind] {
            Kind::Nothing => None,
            Kind::Slide => Some(ClickAction::Slide(self.slide)),
            Kind::Jump(k) => Some(ClickAction::Jump(k)),
            Kind::Web => {
                let u = address(d.text(ADDRESS));
                if u.is_empty() {
                    return Ok(None);
                }
                if !ooxml::is_safe_link(&u) {
                    return Err(crate::lang::tr("Solo se admiten enlaces a páginas web y a correos").to_string());
                }
                Some(ClickAction::Web(u))
            }
        })
    }
}

struct ClickDialog {
    ids: Vec<u32>,
    target: Target,
}
impl App {
    pub(in crate::ui) fn open_click_action(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let ids = self.affected();
        let Some(v) = self.slides() else { return };
        let Some(first) = ids.first().copied() else { return self.notify("Elige antes un objeto") };
        let i = v.current;
        let now = v.editor.as_mut().and_then(|e| e.click_action(i, first));
        let (target, address) = Target::new(v, now.as_ref(), true);
        self.open_dialog(Box::new(ClickDialog { ids, target }), vec![(ADDRESS, address)], KIND);
    }
}
impl Content for ClickDialog {
    fn title(&self) -> String {
        "Acción al hacer clic".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = self.target.rows();
        v.push(vec![Control::Muted("Se hace al pulsar el objeto mientras se presenta".into())]);
        v
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        self.target.touch(a);
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let c = self.target.value(d)?;
        let ids = self.ids.clone();
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_click_action(v.current, &ids, c.as_ref())).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::super::objects::{obj, OpO};
    use super::*;
    use crate::ui::tests::Bench;

    #[test]
    fn click_goes_to_the_slide_in_the_show() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        for _ in 0..3 {
            e.new_slide(Some(0), 5).unwrap();
        }
        let (w, h) = e.sizes();
        // On the first slide: one half goes to the third slide; the last slide, back to the last seen.
        let a = e.insert_shape(0, 0, [0., 0., w / 2., h]).unwrap();
        let c = e.insert_shape(2, 0, [0., 0., w / 2., h]).unwrap();
        v.sel = vec![a];
        b.paint();
        b.app.make(obj(OpO::ClickAction));
        b.paint();
        b.app.dialog_action(Act::Choose(KIND, 2));
        b.app.dialog_action(Act::Choose(SLIDE, 2));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        assert_eq!(e.click_action(0, a), Some(ClickAction::Slide(2)));
        e.set_click_action(2, &[c], Some(&ClickAction::Jump(4))).unwrap();
        b.app.make(Action::Present);
        b.paint();
        b.paint();
        let place = |b: &Bench| b.app.show.as_ref().map(|s| s.order[s.i]);
        assert_eq!(place(&b), Some(0));
        b.app.show_click(200., 300.);
        assert_eq!(place(&b), Some(2));
        b.paint();
        // Back to the one seen before; and a click beside the shape goes on.
        b.app.show_click(200., 300.);
        assert_eq!(place(&b), Some(0));
        b.paint();
        b.app.show_click(700., 300.);
        assert_eq!(place(&b), Some(1));
        // A web page is opened by the system.
        b.app.end_show();
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        e.set_click_action(0, &[a], Some(&ClickAction::Web("https://example.org".into()))).unwrap();
        b.app.make(Action::Present);
        b.paint();
        b.paint();
        assert_eq!(b.app.show_click(200., 300.), Some(WindowCommand::OpenExternal("https://example.org".into())));
        assert_eq!(place(&b), Some(0));
    }
}
