//! What RustyWriter, RustyCalc and RustyImpress share: preferences, automatic recovery and templates.
//!
//! Their dialogs are modal and live here; the rest of the interface only has one-line hooks.
use super::*;
use crate::templates::{self, Kind};

/// Commands of the common dialogs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Op {
    /// Clicking inside the dialog, outside its buttons: nothing.
    Background,
    Close,
    // Preferences.
    Preferences,
    PrefsAccept,
    /// Another of its tabs.
    PrefsTab(u8),
    PrefAuto,
    PrefsCheck,
    PrefsCapitals,
    PrefsNumbers,
    PrefsAutocorrect,
    PrefsMini,
    /// Light, dark or the system one.
    PrefsTheme(u8),
    PrefsContrast,
    PrefsBackup,
    PrefsPrivate,
    /// Look for new versions once a week.
    PrefsUpdates,
    /// The format of the new ones of a kind (`NewOf::ALL`), and whether it is OpenDocument.
    MenuFormat(u8),
    PrefFormat(u8, bool),
    MenuScale,
    PrefScale(u16),
    /// The folder of the documents: any, or to choose one.
    MenuDocuments,
    PrefDocuments(bool),
    /// How the formulas of the sheets are written.
    PrefEnglish,
    PrefR1c1,
    PrefExtend,
    MenuNewSheets,
    PrefNewSheets(u8),
    /// Whose shortcuts: the list, and one of `keys::Set`.
    MenuKeys,
    PrefsKeys(u8),
    /// The ribbon, or the menus with `false`.
    PrefsRibbon(bool),
    /// The lists of the user that the fill handle continues.
    PrefsLists,
    MenuUnits,
    MenuEnter,
    PrefEnter(u8),
    PrefUnits(u8),
    MenuMinutes,
    Minutes(u8),
    LangMenu,
    Lang(u8),
    FontMenu,
    MenuSize,
    /// Locale of RustyCalc: 0 the default, then `Regional::ALL`.
    MenuRegional,
    Regional(u8),
    /// Interface language: 0 the system's, then `Lang::ALL`.
    MenuUiLang,
    UiLang(u8),
    // Templates.
    Templates,
    Group(u8),
    Builtin(u8),
    Own(u16),
    /// One of the user's: opens the file itself, or makes the new documents start with it.
    EditOwn(u16),
    StartOwn(u16),
    TemplatesFolder,
    /// What new documents start with, and one of that list: 0 is the blank one.
    MenuStart,
    Start(u16),
    SaveTemplate,
    TemplateAccept,
    // Recovery.
    Recover(u16),
    SaveIn(u16),
    Discard(u16),
    RecoverAll,
    DiscardAll,
    Later,
}

pub(super) enum Dialog {
    Preferences(Box<super::preferences::Pref>),
    Templates(super::gallery::Gallery),
    TemplateName { tab: u64, field: TextField },
    Recover(Vec<crate::recovery::Orphan>),
}

#[derive(Default)]
pub(super) struct Common {
    pub dialog: Option<Dialog>,
    pub recovery: super::recover::Recovery,
}

impl App {
    /// Our entries in the Tools menu.
    pub(super) fn common_options(&self) -> Vec<bar::Choice> {
        vec![op("Preferencias…", "", Action::Common(Op::Preferences))]
    }
    pub(super) fn common_op(&mut self, o: Op) -> Option<WindowCommand> {
        match o {
            Op::Background => {}
            Op::Close => {
                if matches!(self.common.dialog, Some(Dialog::Recover(_))) {
                    return self.common_op(Op::Later);
                }
                self.close_common();
            }
            Op::Preferences => self.open_preferences(),
            Op::PrefsAccept | Op::PrefsTab(_) | Op::PrefAuto | Op::PrefsCheck | Op::PrefsCapitals | Op::PrefsNumbers | Op::PrefsAutocorrect | Op::PrefsMini | Op::PrefsTheme(_) | Op::PrefsContrast | Op::PrefsRibbon(_) | Op::PrefsBackup | Op::PrefsPrivate | Op::PrefsUpdates | Op::PrefFormat(..) | Op::PrefScale(_) | Op::PrefNewSheets(_) | Op::PrefEnglish | Op::PrefR1c1 | Op::PrefExtend | Op::PrefDocuments(false) | Op::PrefsKeys(_) | Op::PrefsLists | Op::PrefUnits(_) | Op::PrefEnter(_) | Op::Minutes(_) | Op::Lang(_) | Op::Regional(_) | Op::UiLang(_) => self.change_preference(o),
            Op::MenuMinutes | Op::LangMenu | Op::FontMenu | Op::MenuSize | Op::MenuRegional | Op::MenuUiLang | Op::MenuUnits | Op::MenuKeys | Op::MenuEnter | Op::MenuFormat(_) | Op::MenuScale | Op::MenuDocuments | Op::MenuNewSheets => self.drop_down_preference(o),
            Op::PrefDocuments(true) => return Some(WindowCommand::Files(self.tabs.get(self.current).map_or(0, |p| p.id), FilesFor::Documents)),
            Op::Templates => self.open_templates(None),
            Op::Group(_) | Op::Builtin(_) | Op::Own(_) => return self.choose_template(o),
            Op::EditOwn(i) => self.edit_own_template(i),
            Op::StartOwn(i) => self.start_with_own(i),
            Op::MenuStart => self.menu_start(),
            Op::Start(i) => self.choose_start(i),
            Op::TemplatesFolder => return self.templates_folder(),
            Op::SaveTemplate => self.ask_template_name(),
            Op::TemplateAccept => self.save_template(),
            Op::Recover(_) | Op::SaveIn(_) | Op::Discard(_) | Op::RecoverAll | Op::DiscardAll | Op::Later => return self.answer_recovery(o),
        }
        None
    }
    pub(super) fn close_common(&mut self) {
        self.common.dialog = None;
        if self.focus == Some(FieldId::Common) {
            self.focus = None;
        }
    }
    pub(super) fn common_field(&mut self) -> Option<&mut TextField> {
        match &mut self.common.dialog {
            // Only where it is seen.
            Some(Dialog::Preferences(p)) => (p.tab == 0).then_some(&mut p.name),
            Some(Dialog::TemplateName { field, .. }) => Some(field),
            Some(_) => None,
            None => self.in_place.as_mut().map(|p| &mut p.field),
        }
    }
    /// Keys while a common dialog is open: it takes them all.
    pub(super) fn common_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<Option<WindowCommand>> {
        let d = self.common.dialog.as_ref()?;
        let accept = match d {
            Dialog::Preferences(_) => Some(Op::PrefsAccept),
            Dialog::TemplateName { .. } => Some(Op::TemplateAccept),
            Dialog::Recover(_) => Some(Op::RecoverAll),
            Dialog::Templates(g) => g.accept(),
        };
        let r = match k {
            Key::Esc => self.common_op(Op::Close),
            Key::PageUp | Key::PageDown | Key::Tab if m.ctrl && matches!(d, Dialog::Preferences(_)) => {
                self.turn_preferences(k == Key::PageUp || k == Key::Tab && m.shift);
                None
            }
            Key::Enter => accept.and_then(|o| self.common_op(o)),
            Key::Char('v') if m.ctrl => self.common_field().map(|_| WindowCommand::Paste),
            Key::Char('c' | 'x') if m.ctrl => {
                let Some(c) = self.common_field() else { return Some(None) };
                let s = c.selected().to_string();
                if k == Key::Char('x') {
                    c.put("");
                }
                (!s.is_empty()).then_some(WindowCommand::Copy(s))
            }
            _ => {
                if let Some(c) = self.common_field() {
                    c.key(k, m, text);
                } else if let Some(Dialog::Templates(g)) = &mut self.common.dialog {
                    g.key(k);
                }
                None
            }
        };
        Some(r)
    }
    /// Mouse wheel over a common dialog.
    pub(super) fn common_wheel(&mut self, dy: f64) -> bool {
        let dy = self.wheel.pixels(dy);
        match &mut self.common.dialog {
            Some(Dialog::Templates(g)) => {
                g.shift(dy);
                true
            }
            Some(Dialog::Preferences(p)) => {
                // Painting keeps it within what there is.
                p.scroll += dy;
                true
            }
            Some(_) => true,
            None => false,
        }
    }
    pub(super) fn paint_common(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        self.watch_recovery();
        self.watch_edited();
        if self.common.dialog.is_none() {
            return;
        }
        // Modal: what lies underneath cannot be clicked.
        o.push(Command::Overlay { x: 0., y: 0., w: aw, h: ah, color: 0, alpha: 0.12 });
        self.areas.push(([0., 0., aw, ah], Action::Common(Op::Background)));
        match &self.common.dialog {
            Some(Dialog::Preferences(_)) => self.paint_preferences(o, aw, ah, t),
            Some(Dialog::Templates(_)) => self.paint_templates(o, aw, ah, t),
            Some(Dialog::TemplateName { .. }) => self.paint_template_name(o, aw, ah, t),
            Some(Dialog::Recover(_)) => self.paint_recovery(o, aw, ah, t),
            None => {}
        }
    }
    /// A command from `--script` (`o:templates`, `o:preferences`, `o:save-template`).
    /// `None` if the name is not one of them.
    pub fn common_cmd(&mut self, s: &str) -> Option<Option<WindowCommand>> {
        let o = match s.trim() {
            "templates" | "plantillas" => Op::Templates,
            "preferences" | "preferencias" => Op::Preferences,
            "save-template" | "guardar-plantilla" => Op::SaveTemplate,
            "envelope" | "labels" | "cards" => {
                self.open_mailing(s.trim());
                return Some(None);
            }
            "dictionaries" => {
                self.open_dictionaries();
                return Some(None);
            }
            _ => return None,
        };
        Some(self.common_op(o))
    }

    // ---------- Dialog parts ----------

    /// Dialog frame; returns its corner.
    pub(super) fn dialog_frame(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, w: f32, h: f32, title: &str, t: &Theme) -> (f32, f32) {
        let (w, h) = (w.min(aw - 8.).max(10.), h.min(ah - 8.).max(10.));
        let (x, y) = (((aw - w) / 2.).max(4.), ((ah - h) / 2.).max(4.));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w, h, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w, h, color: t.bar });
        o.extend(render::frame(x, y, w, h, 1., t.line));
        self.label(o, title, x + 20., y + 24., 16., t.text, false);
        (x, y)
    }
    /// Button with a border; the main one is filled. Returns its width.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dialog_button(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, primary: bool, a: Action, t: &Theme) -> f32 {
        let w = self.width(s, SIZE, false) + 28.;
        let c = [x, y, w, 30.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        o.push(Command::Rect { x, y, w, h: 30., color: if primary { t.button } else if over { t.over } else { t.field } });
        o.extend(render::frame(x, y, w, 30., 1., if over { t.text } else if primary { t.button } else { t.line }));
        self.label(o, s, x + w / 2., y + 15., SIZE, if primary { 0xFFFFFF } else { t.text }, true);
        self.areas.push((c, a));
        w
    }
    /// Button that drops down a list: «valor ▾».
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dropdown(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, w: f32, a: Action, t: &Theme) {
        let c = [x, y, w, 26.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        o.push(Command::Rect { x, y, w, h: 26., color: if over { t.over } else { t.field } });
        o.extend(render::frame(x, y, w, 26., 1., t.handle));
        self.clipped(o, s, x + 8., y + 13., w - 30., SIZE, t.text);
        super::dialog::arrow(o, x + w - 12., y + 13., t.muted);
        super::access::combo(c);
        self.areas.push((c, a));
    }
    /// Radio option with its text. Returns the width it takes.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn radio(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, on: bool, a: Action, t: &Theme) -> f32 {
        let w = self.width(s, SIZE, false) + 30.;
        let (cx, cy) = (x + 8., y + 13.);
        let circle = |r: f32| (0..24).map(|i| (i as f32 / 24. * std::f32::consts::TAU).sin_cos()).map(|(s, c)| (cx + c * r, cy + s * r)).collect::<Vec<_>>();
        o.push(Command::Polygon { points: circle(7.), color: if on { t.accent } else { t.muted } });
        o.push(Command::Polygon { points: circle(5.8), color: t.field });
        if on {
            o.push(Command::Polygon { points: circle(3.5), color: t.accent });
        }
        self.label(o, s, x + 22., y + 13., SIZE, t.text, false);
        super::access::check([x, y + 6., 16., 14.], on, true);
        self.areas.push(([x, y, w, 26.], a));
        w
    }
    /// Single-line text field of a dialog.
    pub(super) fn paint_common_field(&mut self, o: &mut Vec<Command>, c: &TextField, bbox: Rect, t: &Theme) {
        o.push(Command::Rect { x: bbox[0], y: bbox[1], w: bbox[2], h: bbox[3], color: t.field });
        o.extend(render::frame(bbox[0], bbox[1], bbox[2], bbox[3], 1., self.field_edge(t)));
        let face = self.fonts.find("Carlito", false, false);
        let e = self.paint_field(o, c, [bbox[0] + 6., bbox[1] + 1., bbox[2] - 12., bbox[3] - 2.], &face, SIZE, t.text, t);
        self.drawn_fields.push((FieldId::Common, e));
        self.areas.push((bbox, Action::TextField(FieldId::Common)));
    }

    // ---------- New documents from bytes ----------

    /// New tab with the document held in `b` (a docx, an xlsx or a csv). Returns its number.
    pub(super) fn tab_from_bytes(&mut self, title: String, ext: &str, b: Vec<u8>) -> Result<u64, String> {
        let ext = ext.to_ascii_lowercase();
        // A drawing's recovery copy: its PPTX, tagged `odg`.
        let drawing = ext == "odg";
        let kind = if ext == "csv" { Some(Kind::Calc) } else if drawing { Some(Kind::Impress) } else { Kind::from_ext(&ext) };
        let fonts = &mut self.fonts;
        // An odd file must not bring the application down.
        crate::embedded::shown_copy(self.program.next_number(), &b);
        let r = catch_unwind(AssertUnwindSafe(|| -> Result<(View, Option<::spreadsheet::edit::Editor>), String> {
            match kind {
                Some(Kind::Writer) => {
                    let e = document::edit::Editor::new(b).map_err(|e| trf!("no se puede editar: {}", e))?;
                    let mut v = WordView::fresh(vec![]);
                    v.set_editor(e, fonts);
                    v.to_start();
                    Ok((View::Word(Box::new(v)), None))
                }
                Some(Kind::Calc) if ext == "csv" => {
                    let mut l = ::spreadsheet::csv::read(::spreadsheet::csv::decode(b.clone()), title.clone());
                    let mut e = ::spreadsheet::edit::Editor::new(b, true).map_err(|e| e.to_string())?;
                    e.to_excel(&mut l)?;
                    Ok((View::Sheet(Box::new(SheetView::fresh(l))), Some(e)))
                }
                Some(Kind::Calc) => {
                    let mut q = ooxml::Package::from_bytes(b.clone()).map_err(|e| e.to_string())?;
                    let l = Workbook::from_package(&mut q, &mut |_| {}).map_err(|e| e.to_string())?;
                    if l.sheets.iter().any(|h| h.truncated) {
                        return Err("no se ha podido leer entero".into());
                    }
                    let e = ::spreadsheet::edit::Editor::new(b, false).map_err(|e| e.to_string())?;
                    Ok((View::Sheet(Box::new(SheetView::fresh(l))), Some(e)))
                }
                Some(Kind::Impress) => {
                    let e = presentation::edit::Editor::new(b).map_err(|e| trf!("no se puede editar: {}", e))?;
                    let mut v = super::impress::SlidesView::fresh(e);
                    if drawing {
                        v.set_drawing(Some(Box::default()));
                    }
                    Ok((View::Slides(Box::new(v)), None))
                }
                None => Err("este tipo de documento no se puede crear aquí".into()),
            }
        }))
        .unwrap_or_else(|_| Err("tiene algo que RustyOffice no sabe leer".into()))?;
        let id = self.program.next_number();
        self.add_tab(title, r.0);
        if let Some(p) = self.tabs.last_mut() {
            p.editor = r.1;
        }
        Ok(id)
    }
    /// Free title for a new document: «Factura 1», «Factura 2»…
    pub(super) fn free_title(&self, base: &str) -> String {
        let n = (1..).find(|n| !self.tabs.iter().any(|p| p.title.starts_with(&format!("{base} {n}")))).unwrap_or(1);
        format!("{base} {n}")
    }
    /// Opens a template (or a document used as a base) as a new untitled document.
    pub(super) fn from_template(&mut self, path: &Path) {
        let base = path.file_stem().map_or(crate::lang::tr("Sin título").into(), |s| s.to_string_lossy().into_owned());
        let title = self.free_title(&base);
        let r = templates::read(path).and_then(|(b, ext)| self.tab_from_bytes(title.clone(), ext, b));
        if r.is_err() {
            // As any other file, that says why or what is left of it.
            self.open_itself(path.to_path_buf());
        }
    }
}
