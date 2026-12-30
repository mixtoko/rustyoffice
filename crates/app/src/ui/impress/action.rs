//! Where a click leads in the show: a slide, a move of the show or a web page. Chosen for whole
//! objects here, and for texts in the hyperlink dialog.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::effect_options::Sound;
use super::*;
use crate::file_link::{seen, written};
use presentation::{ClickAction, JUMPS};

const KIND: u8 = 40;
const SLIDE: u8 = 41;
const CHOOSE: u8 = 42;
pub(in crate::ui) const ADDRESS: u8 = 2;
/// What is read under the pointer.
pub(in crate::ui) const TIP: u8 = 3;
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
    File,
    Slide,
    Jump(usize),
}
/// The rows of a dialog that say where a click leads.
pub(in crate::ui) struct Target {
    kinds: Vec<Kind>,
    kind: usize,
    slide: usize,
    slides: Vec<String>,
    /// Folder of the document: files are named from it when they can.
    folder: Option<PathBuf>,
    /// The file that was there.
    was: String,
}
impl Target {
    /// `nothing`: whether «no action» can be chosen. Returns the address to edit too.
    pub fn new(v: &mut SlidesView, now: Option<&ClickAction>, nothing: bool) -> (Target, String) {
        let mut kinds = if nothing { vec![Kind::Nothing] } else { vec![] };
        kinds.extend([Kind::Web, Kind::File, Kind::Slide]);
        kinds.extend((0..JUMPS.len()).map(Kind::Jump));
        let (kind, slide, address) = match now {
            Some(ClickAction::Web(u)) => (Kind::Web, 0, u.clone()),
            Some(ClickAction::File(u)) => (Kind::File, 0, seen(u)),
            Some(ClickAction::Slide(k)) => (Kind::Slide, *k, String::new()),
            Some(ClickAction::Jump(k)) => (Kind::Jump(*k), 0, String::new()),
            None => (if nothing { Kind::Nothing } else { Kind::Web }, 0, String::new()),
        };
        let n = v.num();
        let slides = (0..n).map(|i| if n <= TITLES { format!("{}. {}", i + 1, v.title(i)) } else { (i + 1).to_string() }).collect();
        (Target { kind: kinds.iter().position(|k| *k == kind).unwrap_or(0), kinds, slide, slides, folder: None, was: if let Some(ClickAction::File(u)) = now { u.clone() } else { String::new() } }, address)
    }
    /// With the folder of the document in this tab.
    pub fn beside(mut self, t: Option<&Tab>) -> Target {
        self.folder = t.filter(|t| !t.path.as_os_str().is_empty()).and_then(|t| std::path::absolute(&t.path).ok()).and_then(|p| p.parent().map(Path::to_path_buf));
        self
    }
    /// The file that was chosen, as the address.
    pub fn receive(&self, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        if let Ok(p) = x.downcast::<PathBuf>() {
            d.set(ADDRESS, &seen(&file_address(&p, self.folder.as_deref())));
        }
    }
    /// Asked for a link, and there is none: what is missing is its address.
    fn to_the_web(&mut self) {
        self.kind = self.kinds.iter().position(|k| *k == Kind::Web).unwrap_or(self.kind);
    }
    fn asks_for_an_address(&self) -> bool {
        matches!(self.kinds[self.kind], Kind::Web | Kind::File)
    }
    pub fn is_web(&self) -> bool {
        self.kinds[self.kind] == Kind::Web
    }
    pub fn rows(&self) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(90., vec![vec![Control::Label(s.to_string())]]);
        let name = |k: &Kind| match k {
            Kind::Nothing => "Nada",
            Kind::Web => "Página web o correo",
            Kind::File => "Un archivo",
            Kind::Slide => "Una diapositiva",
            Kind::Jump(j) => JUMPS[*j].1,
        };
        let mut v = vec![vec![tag("Lleva a"), Control::Dropdown { id: KIND, width: 350., options: self.kinds.iter().map(|k| crate::lang::tr(name(k)).to_string()).collect(), selected: self.kind }]];
        match self.kinds[self.kind] {
            Kind::Web => v.push(vec![tag("Dirección"), Control::TextField { id: ADDRESS, width: 350. }]),
            Kind::File => {
                v.push(vec![tag("Archivo"), Control::TextField { id: ADDRESS, width: 260. }, Control::Button { id: CHOOSE, text: "Elegir…".into() }]);
                v.push(vec![Control::Muted("Se pregunta siempre antes de abrirlo".into())]);
            }
            Kind::Slide => v.push(vec![Control::List { id: SLIDE, width: 440., rows: 8, options: self.slides.clone(), selected: self.slide }]),
            _ => {}
        }
        if self.kinds[self.kind] != Kind::Nothing {
            v.push(vec![Control::Label("Texto emergente".into()), Control::TextField { id: TIP, width: 300. }]);
        }
        v
    }
    pub fn touch(&mut self, app: &mut App, a: Act) {
        match a {
            Act::Button(CHOOSE) => {
                if let Some(v) = app.slides() {
                    v.extra.link_file = true;
                }
            }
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
            Kind::File => {
                let u = d.text(ADDRESS).trim();
                if u.is_empty() {
                    return Ok(None);
                }
                if !ooxml::is_file_link(u) {
                    return Err(crate::lang::tr("Eso no es un archivo").to_string());
                }
                Some(ClickAction::File(written(u, &self.was)))
            }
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

/// The address of a file: from the folder of the document if it is in it, or whole.
pub(in crate::ui) fn file_address(p: &Path, folder: Option<&Path>) -> String {
    let encode = |s: String| s.replace('%', "%25").replace(' ', "%20").replace('#', "%23").replace('?', "%3F");
    if let Some(r) = folder.and_then(|f| p.strip_prefix(f).ok()) {
        return encode(r.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
    }
    let s = encode(p.to_string_lossy().replace('\\', "/"));
    format!("file://{}{s}", if s.starts_with('/') { "" } else { "/" })
}

struct ClickDialog {
    ids: Vec<u32>,
    target: Target,
    sound: Sound,
    /// They did nothing before.
    new: bool,
}
impl App {
    pub(in crate::ui) fn open_click_action(&mut self) {
        self.open_click(false);
    }
    /// The same; with `link`, to put one, which begins with its address.
    pub(in crate::ui) fn open_click(&mut self, link: bool) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let ids = self.affected();
        let Some(v) = self.slides() else { return };
        let Some(first) = ids.first().copied() else { return self.notify("Elige antes un objeto") };
        let i = v.current;
        let now = v.editor.as_mut().and_then(|e| e.click_action(i, first));
        let tip = v.editor.as_mut().and_then(|e| e.click_tip(i, first)).unwrap_or_default();
        let sound = Sound::of(v.editor.as_mut().and_then(|e| e.click_sound(i, first)).map(|s| s.1));
        let (target, address) = Target::new(v, now.as_ref(), true);
        let mut target = target.beside(self.tabs.get(self.current));
        let new = now.is_none();
        if link && new {
            target.to_the_web();
        }
        let focus = if link && target.asks_for_an_address() { ADDRESS } else { KIND };
        self.open_dialog(Box::new(ClickDialog { ids, target, sound, new }), vec![(ADDRESS, address), (TIP, tip)], focus);
    }
}
impl Content for ClickDialog {
    fn title(&self) -> String {
        "Acción al hacer clic".into()
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = self.target.rows();
        v.push(self.sound.row());
        v.push(vec![Control::Muted("Se hace al pulsar el objeto mientras se presenta".into())]);
        v
    }
    fn touch(&mut self, app: &mut App, _: &mut Dialog, a: Act) {
        self.target.touch(app, a);
        self.sound.touch(app, a);
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        if x.is::<PathBuf>() { self.target.receive(d, x) } else { self.sound.receive(d, x) }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let c = self.target.value(d)?;
        // What was written is not lost without a word.
        if c.is_none() && self.new && self.target.asks_for_an_address() && !d.text(TIP).trim().is_empty() {
            d.focus = ADDRESS;
            return Err(crate::lang::tr("Falta la dirección del enlace").to_string());
        }
        let (ids, tip) = (self.ids.clone(), d.text(TIP).to_string());
        let sound = self.sound.change();
        app.with_slides(|v, _| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                e.set_click_action_and_tip(i, &ids, c.as_ref(), Some(&tip))?;
                sound.map_or(Ok(()), |s| e.set_click_sound(i, &ids, s))
            })
        }).ok_or_else(|| app.tabs.get(app.current).and_then(|p| p.note.clone()).unwrap_or_default())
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
        b.app.dialog_action(Act::Choose(KIND, 3));
        b.app.dialog_action(Act::Choose(SLIDE, 2));
        b.app.dialog.as_mut().unwrap().set(TIP, " To the third ");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        assert_eq!((e.click_action(0, a), e.click_tip(0, a).as_deref()), (Some(ClickAction::Slide(2)), Some("To the third")));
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
    /// The order for links, with an object chosen and not its text, asks for the address.
    #[test]
    fn a_link_of_an_object_begins_with_its_address() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().insert_shape(0, 0, [10., 10., 100., 100.]).unwrap();
        v.sel = vec![id];
        b.paint();
        let link = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().click_action(0, id);
        b.app.make(Action::Herr(crate::ui::tools::Hr::Link));
        b.paint();
        // Something written that is not an address, or without one, is told.
        for (address, tip) in [("not an address", ""), ("", "Read me")] {
            b.app.dialog.as_mut().unwrap().set(ADDRESS, address);
            b.app.dialog.as_mut().unwrap().set(TIP, tip);
            b.app.key(Key::Enter, Mods::default(), None);
            assert!(b.app.dialog.is_some() && link(&mut b).is_none(), "{address}");
        }
        b.app.dialog.as_mut().unwrap().set(TIP, "");
        assert_eq!(b.app.dialog.as_ref().unwrap().focus, ADDRESS);
        for c in "www.example.org".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.dialog.is_none());
        assert_eq!(link(&mut b), Some(ClickAction::Web("https://www.example.org".into())));
        // Without it, the link goes.
        b.app.make(Action::Herr(crate::ui::tools::Hr::Link));
        b.app.dialog.as_mut().unwrap().set(ADDRESS, "");
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.dialog.is_none() && link(&mut b).is_none());
        // The one of actions still begins with none.
        b.app.make(obj(OpO::ClickAction));
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.dialog.is_none() && link(&mut b).is_none());
    }
    #[test]
    fn a_click_that_only_sounds() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let e = v.editor.as_mut().unwrap();
        e.new_slide(Some(0), 5).unwrap();
        let (w, h) = e.sizes();
        let id = e.insert_shape(0, 0, [0., 0., w / 2., h]).unwrap();
        v.sel = vec![id];
        b.app.make(obj(OpO::ClickAction));
        let mut wav = b"RIFF\x64\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x40\0\0\0".to_vec();
        wav.extend([128; 64]);
        let tab = b.app.tabs[0].id;
        b.app.give_dialog(tab, Box::new(Ok::<_, String>((wav, "bell.wav".to_string()))));
        b.paint();
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        assert_eq!((e.click_action(0, id), e.click_sound(0, id).map(|s| s.1)), (None, Some("bell.wav".into())));
        b.app.make(Action::Present);
        b.paint();
        b.paint();
        let now = |b: &Bench| b.app.show.as_ref().map(|s| (s.i, s.sounds_asked())).unwrap();
        // It stays in the slide; beside it, the click goes on.
        b.app.show_click(200., 300.);
        assert_eq!(now(&b), (0, 1));
        assert!(b.app.show_spot(200., 300.).is_some() && b.app.show_spot(700., 300.).is_none());
        b.app.show_click(700., 300.);
        assert_eq!(now(&b), (1, 1));
        b.app.end_show();
    }
    #[test]
    fn files_are_chosen_and_asked_about() {
        let t = testdir::TempDir::new("slide-file-link");
        let mut e = presentation::edit::Editor::blank();
        let (w, h) = e.sizes();
        e.insert_shape(0, 0, [0., 0., w, h]).unwrap();
        std::fs::write(t.join("a.pptx"), e.bytes().unwrap()).unwrap();
        std::fs::write(t.join("b c.pdf"), b"%PDF").unwrap();
        let mut b = Bench::new();
        b.app.open(t.join("a.pptx"));
        b.wait();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().draw(0, &mut Fonts::default()).unwrap().1.last().unwrap().id;
        v.sel = vec![id];
        b.app.make(obj(OpO::ClickAction));
        b.paint();
        b.app.dialog_action(Act::Choose(KIND, 2));
        b.app.dialog_action(Act::Button(CHOOSE));
        let Some(WindowCommand::Files(tab, what @ FilesFor::Link)) = b.app.show_command() else { panic!("asks for a file") };
        b.app.slides_files(tab, what, vec![t.join("b c.pdf")]);
        assert_eq!(b.app.dialog.as_ref().unwrap().text(ADDRESS), "b c.pdf");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
        assert_eq!(b.app.slides().unwrap().editor.as_mut().unwrap().click_action(0, id), Some(ClickAction::File("b%20c.pdf".into())));
        // In the show it is asked about too, and saying no leaves everything as it was.
        for yes in [false, true] {
            b.app.make(Action::Present);
            b.paint();
            b.paint();
            assert_eq!(b.app.show_click(200., 300.), None);
            assert!(b.app.show.is_some() && b.app.shared.opened_outside.is_none());
            b.paint();
            b.key(if yes { Key::Enter } else { Key::Esc }, false);
            assert_eq!((b.app.show.is_some(), b.app.shared.opened_outside.is_some()), (true, yes));
            b.app.end_show();
        }
    }
    #[test]
    fn addresses_of_files() {
        let f = |p: &str| file_address(Path::new(p), Some(Path::new("/a/b")));
        assert_eq!((f("/a/b/c d/x#1.pdf").as_str(), f("/a/x.pdf").as_str()), ("c%20d/x%231.pdf", "file:///a/x.pdf"));
    }
}
