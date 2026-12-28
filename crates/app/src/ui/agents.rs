//! What an agent of artificial intelligence needs to use the documents of some folders: the user chooses them
//! and copies the text for its settings. Nothing is started here, and nothing of other programs is changed.
use super::dialog::{Act, Content, Control, Dialog};
use super::*;
use crate::mcp::connect::{self, Not, Start};
use std::path::Path;

const LIST: u8 = 1;
const ADD: u8 = 2;
const REMOVE: u8 = 3;
const READ_ONLY: u8 = 4;
const BLOCK: u8 = 5;
const LINE: u8 = 6;
const COPY_BLOCK: u8 = 7;
const COPY_LINE: u8 = 8;
const WIDTH: f32 = 560.;

/// What the dialog wants of the window.
pub(super) enum Asked {
    Folders,
    Copy(String),
}
struct Agents {
    start: Option<Start>,
    folders: Vec<String>,
    selected: usize,
    read_only: bool,
    /// There is a command for them that can be pasted in a terminal.
    line: bool,
    /// One of them has inside much more than what was wanted, surely.
    all: bool,
}

impl App {
    pub(super) fn open_agents(&mut self) {
        // It writes if it is asked to, and no folder is there until one is chosen.
        let d = Agents { start: connect::start(), folders: vec![], selected: 0, read_only: true, line: true, all: false };
        self.open_free_dialog(Box::new(d), vec![], ADD);
    }
    /// What the dialog has asked for.
    pub(super) fn agents_command(&mut self) -> Option<WindowCommand> {
        match self.agents.take()? {
            Asked::Folders => Some(WindowCommand::Files(self.dialog.as_ref()?.of_tab(), FilesFor::Agents)),
            Asked::Copy(s) => Some(WindowCommand::Copy(s)),
        }
    }
}
impl Agents {
    fn changed(&mut self, d: &mut Dialog) {
        self.selected = self.selected.min(self.folders.len().saturating_sub(1));
        self.all = self.folders.iter().any(|f| connect::is_all(Path::new(f)));
        d.note = None;
        if let Some(s) = self.start.as_ref().filter(|_| !self.folders.is_empty()) {
            d.set(BLOCK, &s.block(&self.folders, self.read_only));
            let line = s.line(&self.folders, self.read_only);
            self.line = line.is_some();
            d.set(LINE, &line.unwrap_or_default());
        }
    }
}
impl Content for Agents {
    fn title(&self) -> String {
        "Conectar un agente de IA".into()
    }
    fn width(&self) -> f32 {
        WIDTH + 32.
    }
    fn list_name(&self, id: u8) -> &'static str {
        match id {
            LIST => "Carpetas",
            BLOCK => "Bloque de configuración",
            LINE => "Orden",
            _ => "",
        }
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let text = |s: &str| vec![Control::Text(crate::lang::tr(s).into())];
        let button = |id, text: &str, on: bool| if on { Control::Button { id, text: text.into() } } else { Control::Idle(text.into()) };
        let chosen = !self.folders.is_empty();
        let mut v = vec![
            text(if self.read_only { "Un programa de IA que hable MCP podrá buscar, leer y ver los documentos de las carpetas que elijas, y nada de fuera de ellas. No podrá crearlos ni cambiarlos." } else { "Un programa de IA que hable MCP podrá buscar, leer y ver los documentos de las carpetas que elijas, crear otros y cambiar los que hay, y nada de fuera de ellas." }),
            text("Lo que lea puede llegar a la empresa que da ese servicio. Y un documento puede llevar escritas instrucciones para engañar al agente: elige solo las carpetas que hagan falta y revisa lo que haga."),
            vec![Control::Heading("Carpetas")],
            vec![
                Control::List { id: LIST, width: WIDTH - 128., rows: 3, options: self.folders.clone(), selected: self.selected },
                Control::Column(120., vec![vec![button(ADD, "Añadir…", true)], vec![button(REMOVE, "Quitar", chosen)]]),
            ],
        ];
        if self.all {
            v.push(text("Atención: has elegido tu carpeta personal entera, una que la contiene o un disco completo. El agente verá todos los documentos que haya dentro. Es mejor elegir una más pequeña."));
        }
        v.push(vec![Control::Checkbox { id: READ_ONLY, text: "Solo lectura".into(), on: self.read_only }]);
        match &self.start {
            None => v.push(text("No se sabe dónde está instalado este programa.")),
            Some(_) if !chosen => v.push(vec![Control::Muted("Añade una carpeta para ver lo que hay que copiar.".into())]),
            Some(s) => {
                if s.moves() {
                    v.push(text("Antes, lleva RustyOffice a la carpeta Aplicaciones y vuelve a abrirlo: ahora está en un lugar que cambia cada vez."));
                }
                v.extend([
                    // Before the texts, to be seen in a low window too.
                    vec![button(COPY_BLOCK, "Copiar el bloque", true), button(COPY_LINE, "Copiar la orden", self.line)],
                    vec![Control::Heading("Para la configuración del agente")],
                    vec![Control::Lines { id: BLOCK, width: WIDTH, rows: 8 }],
                    vec![Control::Heading("O la orden, si la pide")],
                    if self.line { vec![Control::TextField { id: LINE, width: WIDTH }] } else { text("El nombre de una carpeta tiene signos que la terminal de Windows entendería de otra manera. Usa el bloque") },
                ]);
            }
        }
        v
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, i) => self.selected = i as usize,
            Act::Button(ADD) => app.agents = Some(Asked::Folders),
            Act::Button(REMOVE) if self.selected < self.folders.len() => {
                self.folders.remove(self.selected);
                self.changed(d);
                if self.folders.is_empty() {
                    d.focus = ADD;
                }
            }
            Act::Toggle(READ_ONLY) => {
                self.read_only = !self.read_only;
                self.changed(d);
            }
            Act::Button(b @ (COPY_BLOCK | COPY_LINE)) => {
                app.agents = Some(Asked::Copy(d.text(if b == COPY_BLOCK { BLOCK } else { LINE }).into()));
                d.note = Some("Copiado".into());
            }
            _ => {}
        }
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(v) = x.downcast::<Vec<PathBuf>>() else { return };
        let mut wrong = None;
        for p in *v {
            match connect::folder(&p) {
                Ok(f) if self.folders.contains(&f) => {}
                Ok(f) => {
                    self.folders.push(f);
                    self.selected = self.folders.len() - 1;
                }
                Err(e) => wrong = Some(e),
            }
        }
        self.changed(d);
        d.note = wrong.map(|e| crate::lang::tr(match e {
            Not::Name => "El nombre de esa carpeta no se puede escribir en la configuración",
            Not::Door => "RustyOffice no tiene permiso para llegar a esa carpeta desde fuera de esta ventana. Elige una de tu carpeta personal",
        }).to_string());
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn act(b: &mut Bench, a: Act) -> Option<WindowCommand> {
        b.action(Action::Dialog(a));
        b.paint();
        b.app.show_command()
    }
    fn said(b: &Bench) -> String {
        format!("{:?}", b.app.dialog.as_ref().unwrap().rows_now().iter().flatten().filter_map(|c| match c {
            Control::Text(s) | Control::Muted(s) => Some(s.clone()),
            _ => None,
        }).collect::<Vec<_>>())
    }
    #[test]
    fn folders_are_chosen_and_the_text_copied() {
        let mut b = Bench::new();
        // With no document open.
        b.action(Action::Help(help::Ay::Agents));
        b.paint();
        assert!(said(&b).contains("No podrá crearlos") && said(&b).contains("engañar") && said(&b).contains("Añade una carpeta"));
        assert!(!b.app.areas.iter().any(|z| z.1 == Action::Dialog(Act::Button(COPY_BLOCK))));
        let Some(WindowCommand::Files(id, FilesFor::Agents)) = act(&mut b, Act::Button(ADD)) else { panic!("asks for folders") };
        let dir = std::env::temp_dir().join("agents of someone");
        b.app.handle_event(Event::Files(id, FilesFor::Agents, vec![dir.clone(), dir.clone()]));
        b.paint();
        let copied = |b: &mut Bench, c| match act(b, Act::Button(c)) {
            Some(WindowCommand::Copy(s)) => s,
            o => panic!("{o:?}"),
        };
        let block = copied(&mut b, COPY_BLOCK);
        assert!(block.contains("\"mcpServers\"") && block.contains("--read-only") && block.matches("--folder").count() == 1 && block.contains("agents of someone"));
        assert!(copied(&mut b, COPY_LINE).contains("--mcp --read-only --folder "));
        // It writes only if it is asked to.
        act(&mut b, Act::Toggle(READ_ONLY));
        assert!(said(&b).contains("cambiar los que hay") && !said(&b).contains("Atención"));
        assert!(!copied(&mut b, COPY_BLOCK).contains("--read-only"));
        // The whole disk is said to be too much.
        let top = dir.ancestors().last().unwrap().to_path_buf();
        b.app.handle_event(Event::Files(id, FilesFor::Agents, vec![top]));
        assert!(said(&b).contains("Atención"));
        act(&mut b, Act::Button(REMOVE));
        assert!(!said(&b).contains("Atención"));
        act(&mut b, Act::Button(REMOVE));
        assert!(said(&b).contains("Añade una carpeta"));
        // One that no text can say.
        b.app.handle_event(Event::Files(id, FilesFor::Agents, vec!["/a\nb".into()]));
        assert!(said(&b).contains("Añade una carpeta") && b.app.dialog.as_ref().unwrap().note.is_some());
    }
}
