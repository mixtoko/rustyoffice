//! Help menu, About, the donate button of the menu bar and the donate banner.
use super::*;
use crate::support::{self, Piece};
use crate::component::Component;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Ay {
    Menu,
    /// What people want to do, step by step (F1).
    Guide,
    /// What an agent of artificial intelligence needs to use the documents.
    Agents,
    About,
    Donate,
    Code,
    /// Looks for new versions, leaves it, and what is done with the one there is.
    Updates,
    UpdatesStop,
    UpdatesWeb,
    UpdatesSkip,
    UpdatesInstall,
    UpdatesReopen,
    UpdatesSign,
    UpdatesLater,
    UpdatesAnswer(bool),
    Warning(Piece),
}

/// Help menu entries; the donate one only with a link.
fn options(donate: Option<&str>) -> Vec<bar::Choice> {
    let mut v = vec![bar::op("Atajos de teclado…", "", Action::Keys(keys::Do::Help)), bar::op("Buscar actualizaciones…", "", Action::Help(Ay::Updates)), bar::op("Acerca de RustyOffice…", "", Action::Help(Ay::About))];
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
    file::Prompt { de: None, text: format!("{} {}", c.name(), support::VERSION), detail: format!("{part}{} · {repo}", trf!("Software libre ({})", support::LICENSE)), buttons }
}

impl App {
    /// Height of the banner, 0 if there is none.
    pub(super) fn notice_height(&mut self, aw: f32) -> f32 {
        self.csv_band_height() + self.band().map_or(0., |b| support::height(&mut self.fonts, b, aw))
    }
    /// What there is to say or ask at the start, one thing at a time and never without a document.
    fn band(&self) -> Option<&'static support::Band> {
        if self.offer.is_some() {
            return (!self.tabs.is_empty()).then_some(&ribbon::offer::BAND);
        }
        (self.warning && self.donate.is_some()).then_some(&support::DONATIONS)
    }
    /// The banner, under the bars. The content, with its ruler, starts lower while it is there.
    pub(super) fn paint_notice(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let band = self.csv_band_height();
        let h = self.notice_height(aw) - band;
        self.paint_csv_band(o, self.bars_end, aw, t);
        if h == 0. {
            return;
        }
        let Some(b) = self.band() else { return };
        self.offer_seen();
        let z = support::paint(o, &mut self.fonts, b, 0., self.bars_end + band, aw, self.mouse, t);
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
            Ay::Guide => self.open_guide(),
            Ay::Agents => self.open_agents(),
            Ay::About => self.prompt = Some(about(self.suite.component, donate)),
            Ay::Donate => return donate.map(|u| WindowCommand::OpenExternal(u.into())),
            Ay::Code => return support::link(support::REPOSITORY).map(|u| WindowCommand::OpenExternal(u.into())),
            Ay::Updates => self.look_for_updates(),
            Ay::UpdatesStop => self.updates_stop(),
            Ay::UpdatesWeb => return self.updates_page(),
            Ay::UpdatesSkip => self.updates_skip(),
            Ay::UpdatesInstall => self.updates_install(),
            Ay::UpdatesSign => self.updates_sign_pressed(),
            Ay::UpdatesLater => crate::updates::later(),
            Ay::UpdatesAnswer(on) => self.updates_answer(on),
            Ay::UpdatesReopen => return self.updates_reopen(),
            Ay::Warning(p) if self.offer.is_some() => self.offer_answered(p),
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
        assert_eq!(menu(&b), ["Atajos de teclado…", "Buscar actualizaciones…", "Acerca de RustyOffice…", support::LABEL]);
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
        assert_eq!(menu(&b), ["Atajos de teclado…", "Buscar actualizaciones…", "Acerca de RustyOffice…"]);
        b.action(Action::Help(Ay::About));
        assert!(!b.app.prompt.as_ref().unwrap().buttons.iter().any(|x| x.1 == Action::Help(Ay::Donate)));
    }
    #[test]
    fn the_notice_is_above_the_ruler_and_in_the_language() {
        let mut b = Bench::new();
        b.open("a.docx", &crate::templates::blank_document(&crate::settings::current()).write().unwrap());
        b.paint();
        let bars = b.app.bars_end;
        let ruler = b.app.content[1] - bars;
        assert!(ruler > 5., "a text has a ruler: {ruler}");
        b.app.warning = true;
        b.paint();
        let h = b.app.content[1] - bars - ruler;
        let c = b.app.areas.iter().find(|z| z.1 == Action::Help(Ay::Warning(Piece::Close))).unwrap().0;
        assert!(c[1] >= bars && c[1] + c[3] <= bars + h, "{c:?} in {h} from {bars}");
        // In English its button is another width.
        let width = |b: &Bench| b.app.areas.iter().find(|z| z.1 == Action::Help(Ay::Warning(Piece::DontShow))).unwrap().0[2];
        let spanish = width(&b);
        crate::lang::set_global(crate::lang::Lang::En);
        b.paint();
        crate::lang::set_global(crate::lang::Lang::Es);
        assert_ne!(width(&b), spanish);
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
