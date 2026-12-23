//! Accessibility check, in the panel on the right: what is wrong, by kinds, to go to each place and
//! put it right from there. It is made when asked for and after each fix, never while typing.
use super::dialog::{Dialog, Target, Value};
use super::tools::languages;
use super::*;
use crate::ui::file::Prompt;
use document::accessibility::{check, has_fix, Issue, Problem, MAX_ISSUES};
use document::edit::TextPos;

/// Kinds of problem, in the order they are shown.
const GROUPS: [&str; 8] = [
    "Falta el título del documento",
    "Falta el idioma del documento",
    "Imágenes y objetos sin texto alternativo",
    "Tablas sin fila de encabezado",
    "Tablas con celdas combinadas",
    "Saltos en los niveles de título",
    "Poco contraste",
    "Enlaces que solo muestran la dirección",
];
fn group(p: Problem) -> usize {
    match p {
        Problem::NoTitle => 0,
        Problem::NoLanguage => 1,
        Problem::NoAltText => 2,
        Problem::NoHeaderRow => 3,
        Problem::MergedCells => 4,
        Problem::HeadingJump { .. } => 5,
        Problem::LowContrast { .. } => 6,
        Problem::BareLink => 7,
    }
}
fn detail(i: &Issue, n: usize) -> String {
    match i.problem {
        Problem::NoAltText => trf!("Imagen u objeto {}", n),
        Problem::HeadingJump { before, level } => trf!("Del nivel {} al {}: {}", before, level, i.text),
        Problem::LowContrast { ratio, .. } => format!("{} ({}:1)", i.text, crate::regional::decimal(format!("{ratio:.1}"))),
        // One without anything written has no words to call it by.
        Problem::NoHeaderRow | Problem::MergedCells if i.text.trim().is_empty() => trf!("Tabla {}", n),
        _ => i.text.clone(),
    }
}

#[derive(Default)]
pub(super) struct Panel {
    pub from: usize,
    issues: Vec<Issue>,
    /// The tab and the version of the text it was made for.
    tab: u64,
    version: u64,
    /// Something is being put right: check again when it is done.
    again: bool,
    here: Option<u32>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum CheckOp {
    Toggle,
    Again,
    GoTo(u32),
    Fix(u32),
    /// All those of a kind.
    FixAll(u8),
    /// The PDF that was waiting, as it is.
    Export,
    /// Not exporting it, to see what is wrong.
    Review,
}
const fn order(c: CheckOp) -> Action {
    Action::WriterLayout(Am::Check(c))
}
enum Line {
    Group(usize, usize),
    Issue(usize, usize),
}
impl Panel {
    fn lines(&self) -> Vec<Line> {
        let mut v = vec![];
        for g in 0..GROUPS.len() {
            let own: Vec<usize> = (0..self.issues.len()).filter(|i| group(self.issues[*i].problem) == g).collect();
            if own.is_empty() {
                continue;
            }
            v.push(Line::Group(g, own.len()));
            // The two of the whole document say it all in the title.
            if g > 1 {
                v.extend(own.into_iter().enumerate().map(|(n, i)| Line::Issue(i, n + 1)));
            }
        }
        v
    }
}

impl App {
    pub(in crate::ui) fn check_option(&self) -> bar::Choice {
        op(format!("{}{}", if self.writer_layout.check.is_some() { "✓ " } else { "" }, crate::lang::tr("Comprobar la accesibilidad")), "", order(CheckOp::Toggle))
    }
    /// What is wrong in the document of the tab that is seen.
    fn issues_now(&mut self) -> Vec<Issue> {
        let title = self.tabs.get(self.current).map(|p| crate::ui::tools::properties::from_tab(p).title).unwrap_or_default();
        self.vw_layout().and_then(|v| v.with_editor(|e| check(&e.doc, &title))).unwrap_or_default()
    }
    fn check_again(&mut self) {
        let tab = self.layout_tab();
        let issues = self.issues_now();
        let version = self.vw_layout().and_then(|v| v.with_editor(|e| e.version())).unwrap_or(0);
        if let Some(p) = &mut self.writer_layout.check {
            let from = if p.tab == tab { p.from } else { 0 };
            *p = Panel { from, issues, tab, version, again: false, here: None };
        }
    }
    /// Before a PDF for everybody: if something is wrong, says so and leaves it waiting. `true` if it asked.
    pub(in crate::ui) fn ask_before_export(&mut self) -> bool {
        if !self.is_word_layout() {
            return false;
        }
        let n = self.issues_now().len();
        if n == 0 {
            return false;
        }
        self.prompt = Some(Prompt {
            de: self.tabs.get(self.current).map(|p| p.id),
            text: if n == 1 { crate::lang::tr("Hay 1 aviso de accesibilidad").to_string() } else { trf!("Hay {} avisos de accesibilidad", n) },
            detail: "Quien lea el PDF con un lector de pantalla puede tener problemas.".into(),
            buttons: vec![("Ver los avisos", order(CheckOp::Review)), ("Exportar igualmente", order(CheckOp::Export)), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    pub(super) fn paint_accessibility(&mut self, o: &mut Vec<Command>, c: Rect, t: &Theme) {
        let open = self.writer_layout.dialog.is_some() || self.dialog.is_some();
        let tab = self.layout_tab();
        if self.writer_layout.check.as_ref().is_some_and(|p| p.tab != tab || p.again && !open) {
            self.check_again();
        }
        self.panel_header(o, c, "Accesibilidad", Am::Check(CheckOp::Toggle), t);
        let version = self.vw_layout().and_then(|v| v.with_editor(|e| e.version())).unwrap_or(0);
        let Some(p) = self.writer_layout.check.take() else { return };
        let mut y = c[1] + 32.;
        self.button(o, "Comprobar de nuevo", c[0] + 6., y, 26., order(CheckOp::Again), t);
        y += 28.;
        let s = match p.issues.len() {
            _ if p.version != version => crate::lang::tr("El documento ha cambiado desde entonces").to_string(),
            0 => crate::lang::tr("No se ha encontrado ningún problema").to_string(),
            1 => crate::lang::tr("1 aviso").to_string(),
            n if n >= MAX_ISSUES => trf!("Más de {} avisos", n),
            n => trf!("{} avisos", n),
        };
        self.raw_clipped(o, &s, c[0] + 16., y + 10., c[2] - 26., 12., t.muted);
        y += 24.;
        o.push(Command::Rect { x: c[0], y, w: c[2], h: 1. / self.e, color: t.line });
        let lines = p.lines();
        let fit = ((c[1] + c[3] - y) / ROW_H).floor().max(1.) as usize;
        let from = p.from.min(lines.len().saturating_sub(fit));
        for l in lines.iter().skip(from).take(fit) {
            let r = [c[0] + 2., y, c[2] - 4., ROW_H];
            let over = inside(r, self.mouse.0, self.mouse.1);
            let (text, action, fix) = match l {
                Line::Group(g, n) => {
                    let first = p.issues.iter().position(|i| group(i.problem) == *g).unwrap_or(0) as u32;
                    // Those of the whole document are put right from the title of their kind.
                    let fix = if *g < 2 { Some(order(CheckOp::Fix(first))) } else { p.issues.get(first as usize).filter(|i| has_fix(i.problem)).map(|_| order(CheckOp::FixAll(*g as u8))) };
                    let s = if *g < 2 { crate::lang::tr(GROUPS[*g]).to_string() } else { format!("{} ({n})", crate::lang::tr(GROUPS[*g])) };
                    (s, None, fix)
                }
                Line::Issue(i, n) => {
                    let x = &p.issues[*i];
                    (detail(x, *n), Some(order(CheckOp::GoTo(*i as u32))), (x.problem != Problem::MergedCells).then_some(order(CheckOp::Fix(*i as u32))))
                }
            };
            if matches!(l, Line::Issue(i, _) if p.here == Some(*i as u32)) {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.active_header });
            } else if over {
                o.push(Command::Rect { x: r[0], y: r[1], w: r[2], h: r[3], color: t.over });
            }
            let title = action.is_none();
            let label = "Arreglar";
            // The button is always there in the titles: what it does would not be guessed.
            let w = if fix.is_some() && (over || title) { self.width(label, 12., false) + 14. } else { 0. };
            let x = c[0] + if title { 10. } else { 22. };
            self.raw_clipped(o, &text, x, y + ROW_H / 2., c[0] + c[2] - 8. - w - x, if title { 12. } else { 13. }, if title { t.muted } else { t.text });
            if let Some(a) = action {
                self.areas.push((r, a));
            }
            if let Some(a) = fix.filter(|_| w > 0.) {
                let b = [c[0] + c[2] - 6. - w, y + 2., w, ROW_H - 4.];
                o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: if inside(b, self.mouse.0, self.mouse.1) { t.line } else { t.over } });
                self.label(o, label, b[0] + w / 2., b[1] + b[3] / 2., 12., t.text, true);
                self.areas.push((b, a));
            }
            y += ROW_H;
        }
        self.writer_layout.check = Some(Panel { from, ..p });
    }
    pub(super) fn check_cmd(&mut self, c: CheckOp) -> Option<WindowCommand> {
        if c == CheckOp::Export {
            return self.choose_pdf();
        }
        if c == CheckOp::Review {
            self.imp.pending = None;
            self.writer_layout.check = None;
        }
        if c == CheckOp::Toggle && self.writer_layout.check.take().is_some() {
            return None;
        }
        if self.writer_layout.check.is_none() {
            if let Err(e) = self.prepare_word() {
                self.notify(e);
                return None;
            }
            self.writer_layout.close_right_panel();
            self.writer_layout.check = Some(Panel::default());
            self.check_again();
            return None;
        }
        let id = self.layout_tab();
        let p = self.writer_layout.check.as_mut().filter(|p| p.tab == id)?;
        match c {
            CheckOp::Toggle | CheckOp::Export | CheckOp::Review => {}
            CheckOp::Again => self.check_again(),
            CheckOp::GoTo(i) => {
                let s = p.issues.get(i as usize)?.place?;
                p.here = Some(i);
                if let Some(v) = self.vw_layout().filter(|v| v.with_editor(|e| e.exists(s.0) && e.exists(s.1)) == Some(true)) {
                    v.go_to_pos(s);
                }
            }
            CheckOp::Fix(i) => {
                let x = p.issues.get(i as usize)?.clone();
                self.fix_issue(x);
            }
            CheckOp::FixAll(g) => {
                let v: Vec<Issue> = p.issues.iter().filter(|i| group(i.problem) == g as usize).cloned().collect();
                if self.edit_in_background(|e, s| e.fix_issues(s, &v)) {
                    self.check_again();
                }
            }
        }
        None
    }
    fn fix_issue(&mut self, i: Issue) {
        let tab = self.layout_tab();
        if has_fix(i.problem) {
            if self.edit_in_background(|e, s| e.fix_issues(s, &[i])) {
                self.check_again();
            }
            return;
        }
        match (i.problem, i.place) {
            (Problem::NoTitle, _) => self.open_properties(),
            (Problem::NoLanguage, _) => {
                let codes = languages(&::spellcheck::available());
                let mine = crate::lang::lang().code();
                let at = codes.iter().position(|c| c.split('-').next() == mine.split('-').next()).unwrap_or(0);
                let names = codes.iter().map(|c| crate::ui::spelling::lang_name(c)).collect();
                self.open_layout_dialog(Dialog::new("Idioma del documento", Target::DocumentLanguage(codes), vec![("Idioma", Value::Choose(at, names))], tab));
            }
            (Problem::NoAltText, Some(s)) => {
                let Some(id) = self.vw_layout().and_then(|v| v.with_editor(|e| e.object_at(TextPos { ..s.0 }))).flatten() else {
                    return self.notify(crate::lang::tr("Ese objeto ya no está"));
                };
                if let Some(v) = self.vw_layout() {
                    v.go_to_pos(s);
                }
                self.open_layout_dialog(Dialog::new("Texto alternativo", Target::AltText(id), vec![("Descripción", Value::Text(TextField::default()))], tab));
            }
            (Problem::BareLink, Some(s)) => {
                if let Some(v) = self.vw_layout() {
                    v.go_to_pos(s);
                }
                self.open_layout_dialog(Dialog::new("Texto del enlace", Target::LinkText(s), vec![("Texto", Value::Text(TextField::new(&i.text)))], tab));
            }
            _ => return,
        }
        if let Some(p) = &mut self.writer_layout.check {
            p.again = true;
        }
    }
    pub(super) fn accept_check(&mut self, d: &Dialog) -> Result<(), String> {
        match &d.para {
            Target::DocumentLanguage(codes) => {
                let code = codes.get(d.selected(0)).cloned().unwrap_or_default();
                self.edit_in_background(|e, s| e.set_document_language(s, &code));
            }
            Target::LinkText(place) => {
                let (t, place) = (d.text(0).to_string(), *place);
                if t.trim().is_empty() {
                    return Err("escribe el texto del enlace".into());
                }
                self.edit_word(|e, s| e.set_link_text(s, place, &t));
            }
            _ => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::changes_ui::ChangeOp;
    use super::super::tools_tests::{accept, bench, set, vw};
    use super::*;

    fn run(b: &mut crate::ui::tests::Bench, c: CheckOp) {
        b.app.writer_layout_cmd(Am::Check(c));
        b.paint();
    }
    fn found(b: &crate::ui::tests::Bench) -> Vec<usize> {
        b.app.writer_layout.check.iter().flat_map(|p| &p.issues).map(|i| group(i.problem)).collect()
    }

    #[test]
    fn found_and_put_right_from_the_panel() {
        let mut b = bench("Hola");
        b.app.edit_word(|e, s| {
            let s = e.format_value((e.start(), e.end_of(s.1.p)), &[document::edit::CharFormat::Color(Some(0xDDDDDD))])?;
            e.insert_table((s.1, s.1), 2, 2)
        });
        b.app.edit_word(|e, s| {
            let end = e.final_();
            e.set_link((end, end), "https://a.es/x", "https://a.es/x").map(|_| s)
        });
        assert_eq!(b.app.check_option().order, Some(order(CheckOp::Toggle)));
        run(&mut b, CheckOp::Toggle);
        // Every line says something, that of the empty table too.
        assert!(b.app.writer_layout.check.iter().flat_map(|p| &p.issues).filter(|i| group(i.problem) > 1).all(|i| !detail(i, 1).trim().is_empty()));
        assert_eq!(found(&b), [0, 6, 3, 7]);
        // The contrast, all at once; the link, with its dialog.
        run(&mut b, CheckOp::FixAll(6));
        assert_eq!(found(&b), [0, 3, 7]);
        run(&mut b, CheckOp::GoTo(1));
        run(&mut b, CheckOp::Fix(1));
        assert_eq!(found(&b), [0, 7]);
        run(&mut b, CheckOp::Fix(1));
        set(&mut b, 0, "la página");
        accept(&mut b);
        assert_eq!(found(&b), [0]);
        // The title waits with the properties until the document is saved.
        run(&mut b, CheckOp::Fix(0));
        assert!(b.app.dialog.is_some());
        b.app.key(Key::Char('T'), Mods::default(), Some("T"));
        b.paint();
        b.app.key(Key::Enter, Mods::default(), None);
        b.paint();
        assert!(found(&b).is_empty());
        // Typing does not check anything, it only says that it is old.
        let n = vw(&mut b).with_editor(|e| e.version());
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        b.paint();
        assert!(vw(&mut b).with_editor(|e| e.version()) > n);
        assert_eq!(b.app.writer_layout.check.as_ref().map(|p| Some(p.version)), Some(n));
        // One panel at a time.
        b.app.writer_layout_cmd(Am::Changes(ChangeOp::Toggle));
        assert!(b.app.writer_layout.check.is_none());
    }

    #[test]
    fn asks_before_a_pdf_for_everybody() {
        let mut b = bench("Hola");
        assert!(b.app.ask_before_export());
        let p = b.app.prompt.take().unwrap();
        assert_eq!(p.buttons.len(), 3);
        b.app.writer_layout_cmd(Am::Check(CheckOp::Review));
        assert_eq!(found(&b), [0]);
        b.app.open_properties();
        b.paint();
        b.app.key(Key::Char('T'), Mods::default(), Some("T"));
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(!b.app.ask_before_export());
    }
}
