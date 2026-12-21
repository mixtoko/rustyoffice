//! What depends on the component: what is opened here, the new document and the recent files.
use super::*;
use crate::component::Component;
use crate::{recent, dispatch};

#[derive(Default)]
pub struct Suite {
    pub component: Component,
    /// What the recent files menu shows, in order.
    recent: Vec<PathBuf>,
}

/// How many recent files fit in a component's menu.
const IN_MENU: usize = 12;

impl App {
    /// Takes care of anything other than opening a file here: the new document requested
    /// by another program and the files of another component.
    pub(super) fn redirect(&mut self, path: &Path) -> bool {
        if path.as_os_str() == dispatch::NEW_DOC {
            self.new_custom();
            return true;
        }
        if path.as_os_str() == dispatch::TEMPLATES {
            self.open_all_templates();
            return true;
        }
        let own = self.suite.component;
        if own == Component::Office {
            return false;
        }
        match Component::from_path(path) {
            Some(c) if c != own => {
                let v = vec![std::path::absolute(path).unwrap_or(path.to_path_buf())];
                // May take a while if the other window does not respond.
                std::thread::spawn(move || {
                    if let Err(e) = dispatch::forward(c, v) {
                        eprintln!("{}: {e}", own.id());
                    }
                });
                true
            }
            _ => false,
        }
    }
    /// Blank document of the component's type.
    pub(super) fn new_custom(&mut self) {
        match self.suite.component {
            Component::Writer => self.new_document(),
            Component::Calc => self.new_workbook(),
            Component::Impress => self.new_presentation(),
            Component::Draw => self.new_drawing(),
            // Of the same kind as the one on screen.
            Component::Office => match self.view() {
                Some(View::Sheet(_)) => self.new_workbook(),
                Some(View::Slides(_)) => self.new_presentation(),
                _ => self.new_document(),
            },
        }
    }
    /// The first thing in the file menu.
    pub(super) fn new_options(&self) -> Vec<bar::Choice> {
        match self.suite.component {
            Component::Office => vec![op("Nuevo libro", "", Action::New), op("Nuevo documento", "", Action::NewDocument), op("Nueva presentación", "", Action::Impress(super::impress::Op::NewPresentation)), op("Nuevo dibujo", "", Action::Impress(super::impress::Op::Drawing(super::impress::OpD::New))), op("Abrir…", "Ctrl+O", Action::Open)],
            c => vec![op(c.token().new, "Ctrl+Mayús+N", Action::NewCustom), op("Abrir…", "Ctrl+O", Action::Open), op("Recientes", "›", Action::RecentMenu(false))],
        }
    }
    /// Title, explanation and buttons of the empty window.
    pub(super) fn welcome(&self) -> (String, String, Vec<(&'static str, Action)>) {
        let c = self.suite.component;
        let what = match c {
            Component::Office => {
                let v = vec![("Abrir archivo", Action::Open), ("Nuevo libro", Action::New), ("Nuevo documento", Action::NewDocument), ("Nueva presentación", Action::Impress(super::impress::Op::NewPresentation))];
                return ("Abre un Word, un Excel o un PowerPoint".into(), "Pulsa Ctrl+O, arrastra aquí tus archivos o crea uno nuevo desde Archivo".into(), v);
            }
            Component::Writer => "un texto",
            Component::Calc => "una hoja de cálculo",
            Component::Impress => "una presentación",
            Component::Draw => "un dibujo",
        };
        let mut v = vec![("Abrir archivo", Action::Open)];
        if c.token().creates {
            v.push((c.token().new, Action::NewCustom));
        }
        v.push(("Recientes", Action::RecentMenu(true)));
        let detail = if c.token().creates { "Pulsa Ctrl+O, arrastra aquí tus archivos o crea uno nuevo con Ctrl+Mayús+N" } else { "Pulsa Ctrl+O o arrastra aquí tus archivos" };
        (trf!("Abre {}", crate::lang::tr(what)), detail.into(), v)
    }
    pub(super) fn suite_cmd(&mut self, a: Action) -> Option<WindowCommand> {
        match a {
            Action::NewCustom => self.new_custom(),
            Action::RecentMenu(button) => self.recent_menu(button),
            Action::Recent(i) => {
                if let Some(p) = self.suite.recent.get(i as usize).cloned() {
                    self.open(p);
                }
            }
            _ => {}
        }
        None
    }
    fn recent_menu(&mut self, button: bool) {
        let c = self.suite.component;
        // Only by extension: opening each file to look inside it would delay the menu.
        self.suite.recent = recent::read().into_iter().map(|r| r.path).filter(|p| Component::from_extension(p) == Some(c)).take(IN_MENU).collect();
        let mut v: Vec<bar::Choice> = self
            .suite
            .recent
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
                op(format!("{name}   {}", short(&recent::folder(p), 40)), "", Action::Recent(i as u8))
            })
            .collect();
        if v.is_empty() {
            v.push(op("No hay documentos recientes", "", Action::CloseMenu));
        }
        // From the button of the empty window, below it; from the menu, in its place.
        let (x, y) = match self.areas.iter().find(|z| button && z.1 == Action::RecentMenu(true)) {
            Some(z) => (z.0[0], z.0[1] + z.0[3] + 1.),
            None => self.menu_pos,
        };
        self.open_menu(x, y, v);
    }
}

/// Shortens it to `n` letters by cutting from the start, which says the least.
fn short(s: &str, n: usize) -> String {
    let k = s.chars().count();
    if k <= n {
        return s.to_string();
    }
    format!("…{}", s.chars().skip(k - n + 1).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn bench(c: Component) -> Bench {
        let mut b = Bench::new();
        b.app.suite.component = c;
        b
    }
    #[test]
    fn new_by_component() {
        let mut b = bench(Component::Writer);
        b.app.open(dispatch::NEW_DOC.into());
        assert!(matches!(b.app.view(), Some(View::Word(_))));
        let mut b = bench(Component::Calc);
        b.app.key(Key::Char('n'), Mods { ctrl: true, shift: true, alt: false }, None);
        assert!(matches!(b.app.view(), Some(View::Sheet(_))));
        assert_eq!(b.app.title(), "Libro 1 — RustyCalc");
        // Ctrl+N is still bold.
        b.key(Key::Char('n'), true);
        assert_eq!(b.app.tabs.len(), 1);
        // Presentations too, from the editable blank template.
        let mut b = bench(Component::Impress);
        b.app.open(dispatch::NEW_DOC.into());
        assert!(matches!(b.app.view(), Some(View::Slides(_))));
        assert_eq!(b.app.title(), "Presentación 1 — RustyImpress");
    }
    #[test]
    fn foreign_goes_to_its_component() {
        let mut b = bench(Component::Writer);
        b.app.open("/no/existe/cuentas-ajenas.xlsx".into());
        b.app.open("/no/existe/carta.odt".into());
        assert_eq!(b.app.tabs.len(), 1, "el .odt es de los textos");
        b.wait();
        assert_eq!(b.app.title(), "carta.odt — RustyWriter");
        // The hand-off runs in another thread.
        // By name: on Windows the path gets a drive.
        let elapsed = || dispatch::FORWARDED.lock().unwrap().iter().any(|(c, v)| *c == Component::Calc && v.len() == 1 && v[0].ends_with("cuentas-ajenas.xlsx"));
        let t = std::time::Instant::now();
        while !elapsed() && t.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(elapsed());
        // Without a component (screenshots, PDF) everything is opened here.
        let mut b = bench(Component::Office);
        b.app.open("/no/existe/cuentas.xlsx".into());
        assert_eq!(b.app.tabs.len(), 1);
    }
    #[test]
    fn file_menu_and_empty_window() {
        let b = bench(Component::Calc);
        let v = b.app.new_options();
        assert_eq!(v[0].text, "Nueva hoja");
        assert_eq!(v[0].shortcut, "Ctrl+Mayús+N");
        assert!(v.iter().any(|o| o.order == Some(Action::RecentMenu(false))));
        let (t, _, buttons) = b.app.welcome();
        assert_eq!(t, "Abre una hoja de cálculo");
        assert_eq!(buttons.len(), 3);
        let (_, _, buttons) = bench(Component::Impress).app.welcome();
        assert!(buttons.iter().any(|b| b.1 == Action::NewCustom));
        assert_eq!(bench(Component::Impress).app.title(), "RustyImpress");
    }
    #[test]
    fn clips() {
        assert_eq!(short("abc", 5), "abc");
        assert_eq!(short("~/una/carpeta/larga", 8), "…a/larga");
    }
}
