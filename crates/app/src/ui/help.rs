//! Help menu, About, the «Donar» button of the top bar and the donate banner.
use super::*;
use crate::support::{self, Piece};
use crate::component::Component;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Ay {
    Menu,
    About,
    Donate,
    Code,
    Warning(Piece),
}

/// Help menu entries; the donate one only with a link.
fn options(donate: Option<&str>) -> Vec<bar::Choice> {
    let mut v = vec![bar::op("Atajos de teclado…", "", Action::Keys(keys::Do::Help)), bar::op("Acerca de RustyOffice…", "", Action::Help(Ay::About))];
    if donate.is_some() {
        v.push(bar::op(support::LABEL, "", Action::Help(Ay::Donate)));
    }
    v
}
/// The About dialog: name, version, license, repository and, with a link, donate.
fn about(c: Component, donate: Option<&str>) -> file::Prompt {
    let repo = support::REPOSITORY.trim_start_matches("https://");
    let part = if c == Component::Office { String::new() } else { trf!("Parte de {} · ", Component::Office.name()) };
    let mut buttons = vec![("Cerrar", Action::Cancelled), ("Código fuente", Action::Help(Ay::Code))];
    if donate.is_some() {
        buttons.push((support::LABEL, Action::Help(Ay::Donate)));
    }
    file::Prompt { de: None, text: format!("{} {}", c.name(), support::VERSION), detail: format!("{part}Software libre ({}) · {repo}", support::LICENSE), buttons }
}

impl App {
    /// Space the Help buttons take at the right end of the top bar.
    pub(super) fn help_reserve(&mut self) -> f32 {
        let d = if self.donate.is_some() { self.width(support::LABEL, SIZE, false) + 22. } else { 0. };
        d + self.width("Ayuda ▾", SIZE, false) + 26.
    }
    /// «Donar» and «Ayuda ▾», from `end` to the right edge, if the left side leaves room.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn help_buttons(&mut self, o: &mut Vec<Command>, end: f32, left: f32, y: f32, h: f32, t: &Theme) {
        if end < left {
            return;
        }
        let mut x = end;
        if self.donate.is_some() {
            x += self.button(o, support::LABEL, x, y, h, Action::Help(Ay::Donate), t) + 2.;
        }
        self.button(o, "Ayuda ▾", x, y, h, Action::Help(Ay::Menu), t);
    }
    /// Height of the banner, 0 if there is none.
    pub(super) fn notice_height(&mut self, aw: f32) -> f32 {
        if self.warning && self.donate.is_some() { support::height(&mut self.fonts, aw) } else { 0. }
    }
    /// The banner, just above the content, which starts lower while it is there.
    pub(super) fn paint_notice(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let h = self.notice_height(aw);
        if h == 0. {
            return;
        }
        let z = support::paint(o, &mut self.fonts, 0., self.content[1] - h, aw, self.mouse, t);
        self.areas.extend(z.into_iter().map(|(c, p)| (c, Action::Help(Ay::Warning(p)))));
    }
    pub(super) fn help_cmd(&mut self, a: Ay) -> Option<WindowCommand> {
        let donate = self.donate;
        match a {
            Ay::Menu => {
                let c = self.areas.iter().find(|z| z.1 == Action::Help(Ay::Menu)).map(|z| z.0).unwrap_or([self.menu_pos.0, self.menu_pos.1, 0., 0.]);
                self.menu_pos = (c[0], c[1] + c[3] + 1.);
                self.open_menu(self.menu_pos.0, self.menu_pos.1, options(donate));
            }
            Ay::About => self.prompt = Some(about(self.suite.component, donate)),
            Ay::Donate => return donate.map(|u| WindowCommand::OpenExternal(u.into())),
            Ay::Code => return support::link(support::REPOSITORY).map(|u| WindowCommand::OpenExternal(u.into())),
            Ay::Warning(p) => {
                // Any answer hides it for this session.
                self.warning = false;
                match p {
                    Piece::Donate => return donate.map(|u| WindowCommand::OpenExternal(u.into())),
                    Piece::DontShow => support::dont_show_again(),
                    Piece::Close => {}
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests::Bench;

    fn any(b: &Bench, a: Action) -> bool {
        b.app.areas.iter().any(|z| z.1 == a)
    }
    fn menu(b: &Bench) -> Vec<String> {
        let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("sin menú") };
        v.iter().map(|o| o.text.clone()).collect()
    }

    #[test]
    fn donate_in_bar_help_and_about() {
        let mut b = Bench::new();
        b.open("a.csv", b"1,2\n");
        b.paint();
        assert!(any(&b, Action::Help(Ay::Donate)));
        assert_eq!(b.action(Action::Help(Ay::Donate)), Some(WindowCommand::OpenExternal(support::DONATE_URL.into())));
        b.action(Action::Help(Ay::Menu));
        assert_eq!(menu(&b), ["Atajos de teclado…", "Acerca de RustyOffice…", support::LABEL]);
        b.action(Action::Help(Ay::About));
        let p = b.app.prompt.as_ref().expect("About");
        assert!(p.text.ends_with(support::VERSION) && p.detail.contains("MPL-2.0") && p.detail.contains("github.com/mixtoko/rustyoffice"));
        assert_eq!(b.action(Action::Help(Ay::Code)), Some(WindowCommand::OpenExternal(support::REPOSITORY.into())));
        assert!(b.app.prompt.is_none());
        b.action(Action::Help(Ay::Menu));
        b.action(Action::Help(Ay::About));
        assert_eq!(b.action(Action::Help(Ay::Donate)), Some(WindowCommand::OpenExternal(support::DONATE_URL.into())));
        assert!(b.app.prompt.is_none());
        // Enter closes it; nothing opens.
        b.action(Action::Help(Ay::Menu));
        b.action(Action::Help(Ay::About));
        assert_eq!(b.key(Key::Enter, false), None);
        assert!(b.app.prompt.is_none());
    }
    #[test]
    fn no_link_no_donations() {
        let mut b = Bench::new();
        b.app.donate = support::link("");
        b.app.warning = true;
        b.open("a.csv", b"1,2\n");
        b.paint();
        assert!(!any(&b, Action::Help(Ay::Donate)));
        assert!(!b.app.areas.iter().any(|z| matches!(z.1, Action::Help(Ay::Warning(_)))));
        b.action(Action::Help(Ay::Menu));
        assert_eq!(menu(&b), ["Atajos de teclado…", "Acerca de RustyOffice…"]);
        b.action(Action::Help(Ay::About));
        assert!(!b.app.prompt.as_ref().unwrap().buttons.iter().any(|x| x.1 == Action::Help(Ay::Donate)));
    }
    #[test]
    fn notice_pushes_content_and_closes() {
        let mut b = Bench::new();
        assert!(!b.app.warning, "tests and --pdf start without it");
        b.open("a.csv", b"1,2\n");
        b.paint();
        let top = b.app.content[1];
        b.app.warning = true;
        b.paint();
        let h = b.app.content[1] - top;
        assert!(h > 30., "{h}");
        let c = b.app.areas.iter().find(|z| z.1 == Action::Help(Ay::Warning(Piece::Close))).unwrap().0;
        assert!(c[1] >= top && c[1] + c[3] <= top + h);
        assert_eq!(b.action(Action::Help(Ay::Warning(Piece::Close))), None);
        assert!(!b.app.warning);
        assert_eq!(b.app.content[1], top);
        // «No volver a mostrar» hides it too (the file is not written in tests).
        b.app.warning = true;
        b.action(Action::Help(Ay::Warning(Piece::DontShow)));
        assert!(!b.app.warning);
        b.app.warning = true;
        assert_eq!(b.action(Action::Help(Ay::Warning(Piece::Donate))), Some(WindowCommand::OpenExternal(support::DONATE_URL.into())));
        assert!(!b.app.warning);
    }
}
