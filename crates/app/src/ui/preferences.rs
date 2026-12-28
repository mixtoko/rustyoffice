//! Tools > Preferences: user name, recovery, theme, spell checker, units, the font of new
//! documents, the interface language and the locale of spreadsheets.
use super::common::{Dialog, Op};
use super::*;
use crate::settings;
use ::ooxml::regional::Regional;

/// Choices for the recovery interval, in minutes (0 = never).
const MINUTES: [u32; 8] = [0, 1, 2, 5, 10, 15, 30, 60];

#[path = "fill_lists.rs"]
mod fill_lists;

const R1C1: &str = "Referencias L1C1: filas y columnas con números (R1C1)";
/// How many tabs there are.
pub(super) const TABS: u8 = 5;
/// What each one is called: some of these words mean something else elsewhere.
fn tab_name(i: u8) -> &'static str {
    use crate::lang::trc;
    match i {
        0 => trc("preferencias", "General"),
        1 => trc("preferencias", "Aspecto"),
        2 => trc("preferencias", "Escritura"),
        3 => trc("preferencias", "Documentos nuevos"),
        _ => trc("preferencias", "Hojas de cálculo"),
    }
}
const TAB_H: f32 = 32.;
const ROW_H: f32 = 36.;
/// The labels and the check boxes, for the width.
const TAGS: [&str; 16] = ["Tu nombre", "Copia de recuperación", "Tema", "Interfaz", "Idioma del corrector", "Unidades", "Letra de los nuevos", "Formato de los nuevos", "Idioma de la interfaz", "Configuración regional", "Listas para rellenar", "Intro en una hoja", "Carpeta de documentos", "Tamaño de la interfaz", "Hojas de un libro nuevo", "Atajos de teclado"];
const MINI: &str = "Barra de formato al elegir texto con el ratón";
const UPDATES: &str = "Buscar versiones nuevas una vez por semana";
const CHECKS: [&str; 11] = [MINI, UPDATES, "Nombres de función en inglés", R1C1, "Quitar los datos personales al guardar", "Copia de seguridad (.bak) al guardar", "Guardar automáticamente los que ya tienen nombre", "Revisar la ortografía al escribir", CAPITALS, NUMBERS, "Autocorrección al escribir"];
/// What the box of the personal data promises, and what it does not.
const NOT_ALL: &str = "Autor y nombres de comentarios y cambios; no lo escrito en el texto ni las fotos";

impl Pref {
    /// The units while nobody chooses others: those of the regional settings, or of the language if they follow it.
    fn usual_units(&self) -> settings::Units {
        let own = || match self.ui_lang == self.ui_lang_before || std::env::var_os("RUSTYOFFICE_LANG").is_some() {
            true => crate::regional::default_value(),
            false => crate::regional::default_for(self.ui_lang.unwrap_or_else(crate::lang::system_default)),
        };
        settings::Units::of(self.regional.unwrap_or_else(own))
    }
    /// The language the shortcuts would be in.
    fn keys_lang(&self) -> crate::lang::Lang {
        self.ui_lang.unwrap_or_else(crate::lang::system_default)
    }
}
pub(super) struct Pref {
    pub name: TextField,
    minutes: u32,
    auto: bool,
    backup: bool,
    /// The files go without names nor the like.
    private: bool,
    /// Look for new versions, and what was answered before.
    updates: bool,
    updates_before: Option<bool>,
    /// New documents of each kind are OpenDocument.
    odf: [bool; 3],
    /// Of the interface, in percent.
    scale: u32,
    /// Where the file dialogs start.
    documents: Option<PathBuf>,
    new_sheets: u32,
    english: bool,
    r1c1: bool,
    /// A row typed below a list goes on with it.
    extend: bool,
    /// 0 light, 1 dark, 2 the desktop's.
    theme: u8,
    contrast: bool,
    /// Tabs with groups of buttons instead of the menus.
    ribbon: bool,
    keys: keys::Set,
    lang: String,
    /// Installed dictionaries, as `es-ES`.
    langs: Vec<String>,
    pub(super) units: settings::Units,
    enter: settings::EnterGoes,
    font: String,
    size: f32,
    check: bool,
    extra: ::spellcheck::Extra,
    autocorrect: bool,
    /// The bar by a text chosen with the mouse.
    mini: bool,
    /// `None`: what the interface language and the system give.
    regional: Option<Regional>,
    /// `None`: the system's.
    ui_lang: Option<crate::lang::Lang>,
    ui_lang_before: Option<crate::lang::Lang>,
    /// Which of `TABS` is seen.
    pub tab: u8,
    /// How far down it is, when it does not fit in the window.
    pub scroll: f32,
}
/// Text of the interface language choice: each language by its own name.
fn ui_lang_text(l: Option<crate::lang::Lang>) -> String {
    match l {
        Some(l) => l.native_name().to_string(),
        None => trf!("Del sistema: {}", crate::lang::system_default().native_name()),
    }
}
/// Text of the locale choice.
fn regional_text(r: Option<Regional>) -> String {
    match r {
        Some(r) => crate::lang::tr(crate::regional::name(r)).to_string(),
        None => trf!("Predeterminada: {}", crate::lang::tr(crate::regional::name(crate::regional::default_value()))),
    }
}

fn every_text(m: u32) -> String {
    match m {
        0 => crate::lang::tr("Nunca").into(),
        1 => crate::lang::tr("Cada minuto").into(),
        m => trf!("Cada {} minutos", m),
    }
}
fn size_text(t: f32) -> String {
    crate::regional::decimal(format!("{t}"))
}

fn unit_text(u: settings::Units) -> &'static str {
    match u {
        settings::Units::Cm => "Centímetros",
        settings::Units::Mm => "Milímetros",
        settings::Units::Inches => "Pulgadas",
        settings::Units::Points => "Puntos (pt)",
    }
}
fn enter_text(e: settings::EnterGoes) -> &'static str {
    match e {
        settings::EnterGoes::Down => "Baja una celda",
        settings::EnterGoes::Right => "Va a la derecha",
        settings::EnterGoes::Up => "Sube una celda",
        settings::EnterGoes::Left => "Va a la izquierda",
        settings::EnterGoes::Nowhere => "Se queda en la celda",
    }
}
/// What new documents of a kind are saved as.
fn format_text(kind: usize, odf: bool) -> &'static str {
    match (kind, odf) {
        (0, false) => "Word (DOCX)",
        (1, false) => "Excel (XLSX)",
        (_, false) => "PowerPoint (PPTX)",
        (0, true) => "OpenDocument (ODT)",
        (1, true) => "OpenDocument (ODS)",
        (_, true) => "OpenDocument (ODP)",
    }
}
/// Choices for the scale of the interface.
const SCALES: [u32; 9] = [75, 90, 100, 110, 125, 150, 175, 200, 250];
/// And for the sheets of a new workbook.
const SHEETS: [u32; 9] = [1, 2, 3, 4, 5, 6, 8, 10, 12];
fn documents_text(d: Option<&Path>) -> String {
    // `folder` is that of a file.
    d.map_or_else(|| crate::lang::tr("La última que se usó").into(), |d| crate::recent::folder(&d.join("x")))
}
const CAPITALS: &str = "Revisar también las palabras en MAYÚSCULAS";
const NUMBERS: &str = "Revisar también las palabras con números";
impl App {
    pub(super) fn open_preferences(&mut self) {
        // Another window of the suite may have changed them.
        let a = settings::reread();
        let (check, autocorrect) = self.spelling_active();
        let lang = a.lang();
        let mut langs: Vec<String> = ::spellcheck::available().into_iter().map(|c| c.replace('_', "-")).collect();
        if !langs.contains(&lang) {
            langs.insert(0, lang.clone());
        }
        let theme = match settings::theme() {
            Some(false) => 0,
            Some(true) => 1,
            None => 2,
        };
        let p = Pref {
            name: TextField::new(&a.name()),
            minutes: a.minutes(),
            auto: a.autosave(),
            backup: a.backup(),
            private: a.private(),
            updates: crate::updates::choice(&a) == Some(true),
            updates_before: crate::updates::choice(&a),
            odf: settings::NewOf::ALL.map(|k| a.opendocument(k)),
            scale: a.scale(),
            documents: a.documents(),
            new_sheets: a.new_sheets(),
            english: a.value(settings::ENGLISH) == Some("si"),
            r1c1: a.value(settings::REFERENCES) == Some("r1c1"),
            extend: settings::extends_lists(&a),
            theme,
            contrast: super::tools::contrast::height(),
            ribbon: ribbon::on(),
            keys: keys::Set::of(&a),
            lang,
            langs,
            units: a.units(),
            enter: settings::EnterGoes::of(&a),
            font: a.font(),
            size: a.size(),
            check,
            extra: self.spelling_extra(),
            autocorrect,
            mini: a.value(ribbon::mini_bar::KEY) != Some("no"),
            regional: crate::regional::saved(&a),
            ui_lang: crate::lang::from_settings(&a),
            ui_lang_before: crate::lang::from_settings(&a),
            tab: 0,
            scroll: 0.,
        };
        self.common.dialog = Some(Dialog::Preferences(Box::new(p)));
        self.focus = Some(FieldId::Common);
    }
    /// Another tab.
    pub(super) fn preferences_tab(&mut self, i: u8) {
        let Some(p) = self.pref() else { return };
        (p.tab, p.scroll) = (i % TABS, 0.);
    }
    pub(super) fn turn_preferences(&mut self, back: bool) {
        let n = TABS;
        if let Some(i) = self.pref().map(|p| p.tab) {
            let to = (i + if back { n - 1 } else { 1 }) % n;
            self.preferences_tab(to);
            self.ring_to(Action::Common(Op::PrefsTab(to)));
        }
    }
    fn pref(&mut self) -> Option<&mut Pref> {
        match &mut self.common.dialog {
            Some(Dialog::Preferences(p)) => Some(p),
            _ => None,
        }
    }
    pub(super) fn drop_down_preference(&mut self, o: Op) {
        let Some(c) = self.areas.iter().find(|z| z.1 == Action::Common(o)).map(|z| z.0) else { return };
        let Some(p) = self.pref() else { return };
        let mark = |on: bool, s: String| format!("{}{s}", if on { "✓ " } else { "     " });
        let v = match o {
            Op::MenuMinutes => MINUTES.iter().enumerate().map(|(i, m)| op(mark(*m == p.minutes, every_text(*m)), "", Action::Common(Op::Minutes(i as u8)))).collect(),
            Op::LangMenu => p.langs.iter().enumerate().take(200).map(|(i, c)| op(mark(*c == p.lang, spelling::lang_name(c)), "", Action::Common(Op::Lang(i as u8)))).collect(),
            Op::FontMenu | Op::MenuSize => {
                let (kind, text) = if o == Op::FontMenu { (picker::Kind::Font, p.font.clone()) } else { (picker::Kind::Size, size_text(p.size)) };
                return self.open_picker(kind, picker::Target::Preference, c, &text);
            }
            Op::MenuUnits => settings::Units::ALL.iter().enumerate().map(|(i, u)| op(mark(*u == p.units, crate::lang::tr(unit_text(*u)).to_string()), "", Action::Common(Op::PrefUnits(i as u8)))).collect(),
            Op::MenuKeys => {
                let l = p.keys_lang();
                keys::Set::offered(l).iter().map(|s| op(mark(s.name(l) == p.keys.name(l), s.name(l).into()), "", Action::Common(Op::PrefsKeys(*s as u8)))).collect()
            }
            Op::MenuEnter => settings::EnterGoes::ALL.iter().enumerate().map(|(i, e)| op(mark(*e == p.enter, crate::lang::tr(enter_text(*e)).to_string()), "", Action::Common(Op::PrefEnter(i as u8)))).collect(),
            Op::MenuFormat(k) => [false, true].map(|x| op(mark(p.odf.get(k as usize) == Some(&x), format_text(k as usize, x).into()), "", Action::Common(Op::PrefFormat(k, x)))).into(),
            Op::MenuScale => SCALES.iter().map(|s| op(mark(*s == p.scale, format!("{s} %")), "", Action::Common(Op::PrefScale(*s as u16)))).collect(),
            Op::MenuDocuments => vec![
                op(mark(p.documents.is_none(), documents_text(None)), "", Action::Common(Op::PrefDocuments(false))),
                op(mark(p.documents.is_some(), crate::lang::tr("Elegir una carpeta…").into()), "", Action::Common(Op::PrefDocuments(true))),
            ],
            Op::MenuNewSheets => SHEETS.iter().map(|n| op(mark(*n == p.new_sheets, n.to_string()), "", Action::Common(Op::PrefNewSheets(*n as u8)))).collect(),
            Op::MenuRegional => std::iter::once(None)
                .chain(Regional::ALL.map(Some))
                .enumerate()
                .map(|(i, r)| op(mark(r == p.regional, regional_text(r)), "", Action::Common(Op::Regional(i as u8))))
                .collect(),
            Op::MenuUiLang => std::iter::once(None)
                .chain(crate::lang::Lang::ALL.map(Some))
                .enumerate()
                .map(|(i, l)| op(mark(l == p.ui_lang, ui_lang_text(l)), "", Action::Common(Op::UiLang(i as u8))))
                .collect(),
            _ => return,
        };
        self.menu_pos = (c[0], c[1] + c[3] + 1.);
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    pub(super) fn change_preference(&mut self, o: Op) {
        if o == Op::PrefsAccept {
            return self.accept_preferences();
        }
        if o == Op::PrefsLists {
            return self.open_fill_lists();
        }
        if let Op::PrefsTab(i) = o {
            return self.preferences_tab(i);
        }
        let Some(p) = self.pref() else { return };
        match o {
            Op::PrefAuto => p.auto = !p.auto,
            Op::PrefsBackup => p.backup = !p.backup,
            Op::PrefsPrivate => p.private = !p.private,
            Op::PrefsUpdates => p.updates = !p.updates,
            Op::PrefFormat(k, on) => p.odf[k as usize % 3] = on,
            Op::PrefScale(s) => p.scale = s as u32,
            Op::PrefDocuments(_) => p.documents = None,
            Op::PrefEnglish => p.english = !p.english,
            Op::PrefR1c1 => p.r1c1 = !p.r1c1,
            Op::PrefExtend => p.extend = !p.extend,
            Op::PrefNewSheets(n) => p.new_sheets = n as u32,
            Op::PrefsCheck => p.check = !p.check,
            Op::PrefsCapitals => p.extra.capitals = !p.extra.capitals,
            Op::PrefsNumbers => p.extra.numbers = !p.extra.numbers,
            Op::PrefsAutocorrect => p.autocorrect = !p.autocorrect,
            Op::PrefsMini => p.mini = !p.mini,
            Op::PrefsTheme(t) => p.theme = t.min(2),
            Op::PrefsContrast => p.contrast = !p.contrast,
            Op::PrefsRibbon(on) => p.ribbon = on,
            Op::PrefsKeys(i) => p.keys = keys::Set::ALL[i as usize % 3],
            Op::PrefUnits(i) => p.units = settings::Units::ALL[i as usize % 4],
            Op::PrefEnter(i) => p.enter = settings::EnterGoes::ALL[i as usize % 5],
            Op::Minutes(i) => p.minutes = MINUTES.get(i as usize).copied().unwrap_or(p.minutes),
            Op::Lang(i) => p.lang = p.langs.get(i as usize).cloned().unwrap_or_default(),
            Op::Regional(i) => {
                let followed = p.units == p.usual_units();
                p.regional = (i as usize).checked_sub(1).and_then(|i| Regional::ALL.get(i).copied());
                if followed {
                    p.units = p.usual_units();
                }
            }
            Op::UiLang(i) => {
                // The regional settings that nobody chose are those of the language, and the units theirs.
                let followed = p.units == p.usual_units();
                p.ui_lang = (i as usize).checked_sub(1).and_then(|i| crate::lang::Lang::ALL.get(i).copied());
                if followed {
                    p.units = p.usual_units();
                }
            }
            _ => {}
        }
    }
    /// The folder chosen in the dialog of the system.
    pub(super) fn documents_chosen(&mut self, d: &Path) {
        let Some(p) = self.pref() else { return };
        // The settings are a line of text.
        if d.to_str().is_some_and(|s| s.chars().count() <= 500 && !s.chars().any(char::is_control) && s.trim() == s) {
            p.documents = Some(d.to_path_buf());
        } else {
            self.notify("Esa carpeta no se puede usar: tiene un nombre que no se puede guardar");
        }
    }
    pub(super) fn pick_preference(&mut self, font: Option<&str>, size: Option<f32>) {
        let Some(p) = self.pref() else { return };
        if let Some(f) = font {
            p.font = f.into();
        }
        // What the settings accept.
        p.size = size.map_or(p.size, |s| s.min(400.));
    }
    fn accept_preferences(&mut self) {
        let Some(Dialog::Preferences(p)) = self.common.dialog.take() else { return };
        self.focus = None;
        let name: String = p.name.text.trim().chars().filter(|c| !c.is_control()).take(120).collect();
        let system = settings::system_name();
        let old_lang = settings::lang();
        let r = settings::change(|a| {
            // The system name is the default: only a different one is stored.
            if name.is_empty() || name == system {
                a.remove("nombre");
            } else {
                a.set("nombre", &name);
            }
            a.set("recuperacion_minutos", p.minutes.to_string());
            a.set("guardar_automaticamente", if p.auto { "si" } else { "no" });
            // As from the factory is not written down.
            for (key, on, value) in [("copia_al_guardar", p.backup, "si"), (settings::PRIVATE, p.private, "si"), (settings::ENGLISH, p.english, "si"), (settings::REFERENCES, p.r1c1, "r1c1"), (settings::EXTEND, !p.extend, "no"), (ribbon::mini_bar::KEY, !p.mini, "no")] {
                if on {
                    a.set(key, value);
                } else {
                    a.remove(key);
                }
            }
            // Until it is answered it is not written, and the launcher asks.
            if p.updates != p.updates_before.unwrap_or(false) {
                a.set(crate::updates::KEY, if p.updates { "si" } else { "no" });
            }
            a.set_opendocument(p.odf);
            for (key, value) in [
                (settings::SCALE, (p.scale != 100).then(|| p.scale.to_string())),
                (settings::DOCUMENTS, p.documents.as_ref().map(|d| d.to_string_lossy().into_owned())),
                (settings::NEW_SHEETS, (p.new_sheets != 1).then(|| p.new_sheets.to_string())),
            ] {
                match value {
                    Some(v) => a.set(key, v),
                    None => a.remove(key),
                }
            }
            a.set("idioma", &p.lang);
            // Those of the regional settings are not written down, to go on following them.
            if p.units == p.usual_units() {
                a.remove("unidades");
            } else {
                a.set("unidades", p.units.key());
            }
            a.set("fuente", &p.font);
            a.set("tam", p.size.to_string());
            match p.regional {
                Some(r) => a.set(crate::regional::KEY, r.conventions().code),
                None => a.remove(crate::regional::KEY),
            }
            match p.ui_lang {
                Some(l) => a.set(crate::lang::KEY, l.code()),
                None => a.remove(crate::lang::KEY),
            }
            if p.enter == settings::EnterGoes::Down {
                a.remove(settings::EnterGoes::KEY);
            } else {
                a.set(settings::EnterGoes::KEY, p.enter.name());
            }
            if p.contrast {
                a.set(super::tools::contrast::KEY, "alto");
            } else {
                a.remove(super::tools::contrast::KEY);
            }
            ribbon::write(a, p.ribbon);
            p.keys.write(a);
        });
        let name = settings::user_name();
        for t in &mut self.tabs {
            if let View::Word(v) = &mut t.view {
                v.sign_as(&name);
            }
        }
        settings::set_ui_scale(p.scale);
        if p.r1c1 != ::spreadsheet::r1c1::on() && !cfg!(test) {
            // What is being typed is read as it was written.
            self.confirm_cell(0, 0);
        }
        crate::regional::formulas(&settings::current());
        impress::units::forget();
        measures::forget();
        self.key_set.set(Some(p.keys));
        self.enter_goes.set(Some(p.enter));
        self.calc.extends = Some(p.extend);
        super::tools::contrast::set(p.contrast);
        self.change_interface(p.ribbon);
        // The interface speaks the new language from the next frame (RUSTYOFFICE_LANG still wins).
        if p.ui_lang != p.ui_lang_before && std::env::var_os("RUSTYOFFICE_LANG").is_none() {
            crate::lang::set_global(p.ui_lang.unwrap_or_else(crate::lang::system_default));
        }
        // Spreadsheets are drawn with it from the next frame; files do not change.
        let now = match p.regional {
            Some(r) => r,
            None => crate::regional::default_value(),
        };
        if cfg!(test) {
            ::ooxml::regional::set_for_thread(Some(now));
        } else {
            ::ooxml::regional::set_global(now);
        }
        if let Err(e) = r {
            self.notify(e);
        }
        settings::set_theme(match p.theme {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        });
        match p.theme {
            0 | 1 => self.dark = p.theme == 1,
            _ => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    if let Some(o) = crate::system_theme() {
                        em(Event::Dark(o))
                    }
                });
            }
        }
        self.set_spelling(p.check, p.extra, p.autocorrect);
        if !cfg!(test) {
            ribbon::mini_bar::set(p.mini);
        }
        if old_lang != p.lang && !cfg!(test) {
            // Texts without a language of their own are checked again with the new one.
            ooxml::set_text_language(&crate::word_view::spelling::refresh_default_lang());
            for t in &mut self.tabs {
                match &mut t.view {
                    View::Word(v) => v.misspellings.forget(),
                    View::Sheet(v) => v.spell.forget(),
                    View::Slides(v) => v.misspellings.forget(),
                    _ => {}
                }
            }
        }
    }

    pub(super) fn paint_preferences(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Dialog::Preferences(p)) = &self.common.dialog else { return };
        let (name, minutes, auto, theme, lang, units, font, size, check, autoc, regional) =
            (p.name.clone(), p.minutes, p.auto, p.theme, p.lang.clone(), p.units, p.font.clone(), p.size, p.check, p.autocorrect, p.regional);
        let (contrast, ribbon, backup, private, updates, odf) = (p.contrast, p.ribbon, p.backup, p.private, p.updates, p.odf);
        let (ui_scale, documents, new_sheets) = (p.scale, documents_text(p.documents.as_deref()), p.new_sheets);
        let (english, r1c1, extend, mini) = (p.english, p.r1c1, p.extend, p.mini);
        let (ui_lang, enter, extra, tab) = (p.ui_lang, p.enter, p.extra, p.tab);
        let whose = p.keys.name(p.keys_lang());
        // The same size for all the tabs: the label column fits the longest one (German ones run long).
        let col = TAGS.iter().map(|s| self.width(s, SIZE, false)).fold(150f32, f32::max) + 12.;
        // And the right one the longest check box.
        let right = CHECKS.iter().map(|s| self.width(s, SIZE, false) + 68.).fold(412f32, f32::max);
        let right = right.max(self.width(NOT_ALL, 12., false) + 68.);
        // Without room for both, each label goes over its control.
        let narrow = right + col > aw - 8.;
        let above = if narrow { 22. } else { 0. };
        let col = if narrow { 0. } else { col };
        let w = (right + col).min(aw - 8.);
        // The tabs, in as many lines as they need.
        let (mut names, mut line, mut at) = (vec![], 0f32, 0f32);
        for (i, s) in (0..TABS).map(|i| (i, tab_name(i))) {
            let wide = self.width(s, SIZE, false) + 24.;
            if at > 0. && at + wide > w - 28. {
                (at, line) = (0., line + 1.);
            }
            names.push((i, s, at, line * TAB_H, wide));
            at += wide;
        }
        let top = 46. + (line + 1.) * TAB_H;
        // As tall as the one with the most rows.
        let h = top + 10. + 11.2 * ROW_H + above * 7. + 62.;
        let (x, y) = self.dialog_frame(o, aw, ah, w, h, "Preferencias", t);
        let bottom = y + top - 1.;
        o.push(Command::Rect { x, y: bottom, w, h: 1., color: t.line });
        for (i, s, dx, dy, wide) in names {
            let c = [x + 14. + dx, y + 46. + dy, wide, TAB_H];
            let on = i == tab;
            if !on && inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: wide, h: TAB_H - 1., color: t.over });
            }
            if on {
                o.push(Command::Rect { x: c[0] + 6., y: c[1] + TAB_H - 3., w: wide - 12., h: 3., color: t.accent });
            }
            self.label(o, s, c[0] + wide / 2., c[1] + TAB_H / 2. - 1., SIZE, if on { t.text } else { t.muted }, true);
            super::access::check(c, on, true);
            self.areas.push((c, Action::Common(Op::PrefsTab(i))));
        }
        let (xl, xc) = (x + 22., x + 22. + col);
        // In a low window the rows scroll, between the tabs and the buttons.
        let shown = h.min((ah - 8.).max(10.));
        let (view, most) = ([x, y + top, w, (shown - top - 56.).max(1.)], h - shown);
        let Some(Dialog::Preferences(p)) = &mut self.common.dialog else { return };
        p.scroll = p.scroll.clamp(0., most);
        let scroll = p.scroll;
        let from = self.areas.len();
        if most > 0. {
            o.push(Command::Clip { x: view[0], y: view[1], w: view[2], h: view[3] });
        }
        // Where the next row goes; one with a label, under it if there is no room at its side.
        let mut at = y + top + 10. - scroll;
        let mut row = |tall: f32, tag: Option<&str>, a: &mut App, o: &mut Vec<Command>| {
            if let Some(s) = tag {
                at += above;
                a.label(o, s, xl, at + 13. - above, SIZE, t.text, false);
            }
            let y = at;
            at += tall * ROW_H;
            y
        };
        match tab {
            // Who you are, the files and the country.
            0 => {
                let y = row(1.4, Some("Tu nombre"), self, o);
                self.paint_common_field(o, &name, [xc, y, w - col - 54., 26.], t);
                self.label(o, "Para comentarios y control de cambios", xc, y + 38., 12., t.muted, false);
                let y = row(1., Some("Copia de recuperación"), self, o);
                self.dropdown(o, &every_text(minutes), xc, y, 200., Action::Common(Op::MenuMinutes), t);
                for (s, on, a) in [("Guardar automáticamente los que ya tienen nombre", auto, Op::PrefAuto), ("Copia de seguridad (.bak) al guardar", backup, Op::PrefsBackup)] {
                    let y = row(0.8, None, self, o);
                    self.dialog_check(o, s, xc, y, on, Action::Common(a), t);
                }
                let y = row(1.6, None, self, o);
                self.dialog_check(o, "Quitar los datos personales al guardar", xc, y, private, Action::Common(Op::PrefsPrivate), t);
                self.label(o, NOT_ALL, xc + 24., y + 36., 12., t.muted, false);
                for (s, value, wide, a) in [
                    ("Carpeta de documentos", documents, 300., Op::MenuDocuments),
                    // Of menus and messages; and numbers, dates and function names in spreadsheets.
                    ("Idioma de la interfaz", ui_lang_text(ui_lang), 300., Op::MenuUiLang),
                    ("Configuración regional", regional_text(regional), 300., Op::MenuRegional),
                    ("Unidades", unit_text(units).into(), 190., Op::MenuUnits),
                ] {
                    let y = row(1., Some(s), self, o);
                    self.dropdown(o, &value, xc, y, wide, Action::Common(a), t);
                }
                let y = row(1., Some("Atajos de teclado"), self, o);
                self.dropdown(o, whose, xc, y, 190., Action::Common(Op::MenuKeys), t);
                let y = row(0.6, None, self, o);
                self.dialog_check(o, UPDATES, xc, y, updates, Action::Common(Op::PrefsUpdates), t);
            }
            // Look.
            1 => {
                let y = row(0.8, Some("Tema"), self, o);
                let mut xr = xc;
                for (i, s) in ["Claro", "Oscuro", "Del sistema"].iter().enumerate() {
                    xr += self.radio(o, s, xr, y, theme == i as u8, Action::Common(Op::PrefsTheme(i as u8)), t) + 8.;
                }
                let y = row(1., None, self, o);
                self.dialog_check(o, "Alto contraste", xc, y, contrast, Action::Common(Op::PrefsContrast), t);
                let y = row(1., Some("Interfaz"), self, o);
                let mut xr = xc;
                for (i, s) in ["Menús", "Cinta de opciones"].iter().enumerate() {
                    xr += self.radio(o, s, xr, y, ribbon == (i == 1), Action::Common(Op::PrefsRibbon(i == 1)), t) + 8.;
                }
                let y = row(1., Some("Tamaño de la interfaz"), self, o);
                self.dropdown(o, &format!("{ui_scale} %"), xc, y, 100., Action::Common(Op::MenuScale), t);
            }
            // Spelling and what is corrected while typing.
            2 => {
                let y = row(1., Some("Idioma del corrector"), self, o);
                self.dropdown(o, &spelling::lang_name(&lang), xc, y, 220., Action::Common(Op::LangMenu), t);
                for (s, on, a) in [("Revisar la ortografía al escribir", check, Op::PrefsCheck), (CAPITALS, extra.capitals, Op::PrefsCapitals), (NUMBERS, extra.numbers, Op::PrefsNumbers), ("Autocorrección al escribir", autoc, Op::PrefsAutocorrect), (MINI, mini, Op::PrefsMini)] {
                    let y = row(0.8, None, self, o);
                    self.dialog_check(o, s, xc, y, on, Action::Common(a), t);
                }
            }
            // New documents.
            3 => {
                let y = row(1., Some("Letra de los nuevos"), self, o);
                self.dropdown(o, &font, xc, y, 190., Action::Common(Op::FontMenu), t);
                self.dropdown(o, &size_text(size), xc + 198., y, 70., Action::Common(Op::MenuSize), t);
                for (k, x) in odf.into_iter().enumerate() {
                    let y = row(1., (k == 0).then_some("Formato de los nuevos"), self, o);
                    self.dropdown(o, format_text(k, x), xc, y, 220., Action::Common(Op::MenuFormat(k as u8)), t);
                }
                let y = row(1., Some("Hojas de un libro nuevo"), self, o);
                self.dropdown(o, &new_sheets.to_string(), xc, y, 100., Action::Common(Op::MenuNewSheets), t);
            }
            // Spreadsheets.
            _ => {
                let y = row(1., Some("Intro en una hoja"), self, o);
                self.dropdown(o, enter_text(enter), xc, y, 220., Action::Common(Op::MenuEnter), t);
                let y = row(1., Some("Listas para rellenar"), self, o);
                self.dialog_button(o, "Editar las listas…", xc, y - 1., false, Action::Common(Op::PrefsLists), t);
                for (s, on, a) in [("Continuar los formatos y las fórmulas de las listas", extend, Op::PrefExtend), ("Nombres de función en inglés", english, Op::PrefEnglish), (R1C1, r1c1, Op::PrefR1c1)] {
                    let y = row(0.8, None, self, o);
                    self.dialog_check(o, s, xc, y, on, Action::Common(a), t);
                }
            }
        }
        if most > 0. {
            o.push(Command::EndClip);
            self.keep_in_sight(from, view);
            let g = (view[3] * view[3] / (view[3] + most)).max(16.).min(view[3]);
            o.push(Command::Rect { x: x + w - 7., y: view[1] + (view[3] - g) * scroll / most, w: 4., h: g, color: t.muted });
        }
        let yb = y + shown - 46.;
        let mut bx = x + w - 20.;
        for (s, a, primary) in [("Cancelar", Op::Close, false), ("Aceptar", Op::PrefsAccept, true)] {
            bx -= self.width(s, SIZE, false) + 28.;
            self.dialog_button(o, s, bx, yb, primary, Action::Common(a), t);
            bx -= 8.;
        }
    }
    /// Check box with its label.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dialog_check(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, on: bool, a: Action, t: &Theme) {
        self.paint_check(o, [x + 1., y + 6., 14., 14.], on, t);
        let w = self.label(o, s, x + 24., y + 13., SIZE, t.text, false);
        self.areas.push(([x, y, w + 30., 26.], a));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    #[test]
    fn preferences_dialog() {
        let mut b = Bench::new();
        b.app.make(Action::Spell(spelling::Oo::Tools));
        let m = b.app.menu.clone().expect("menú Herramientas");
        let bar::List::Options(v) = &m.what else { panic!() };
        assert!(v.iter().any(|o| o.order == Some(Action::Common(Op::Preferences))));
        b.app.menu = None;
        b.app.make(Action::Common(Op::Preferences));
        b.paint();
        // Writing the name, choosing in a list and ticking boxes.
        b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
        for c in "Ana".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.action(Action::Common(Op::MenuMinutes));
        assert!(b.app.menu.is_some());
        b.action(Action::Common(Op::Minutes(3)));
        b.action(Action::Common(Op::PrefAuto));
        b.action(Action::Common(Op::PrefsTab(1)));
        b.paint();
        b.action(Action::Common(Op::PrefsTheme(1)));
        b.action(Action::Common(Op::PrefsTab(0)));
        b.paint();
        b.action(Action::Common(Op::MenuUnits));
        b.action(Action::Common(Op::PrefUnits(2)));
        let Some(Dialog::Preferences(p)) = &b.app.common.dialog else { panic!() };
        assert_eq!((p.name.text.as_str(), p.minutes, p.auto, p.theme, p.units), ("Ana", 5, true, 1, settings::Units::Inches));
        // Esc cancels without touching anything.
        b.key(Key::Esc, false);
        assert!(b.app.common.dialog.is_none() && !b.app.dark);
        b.app.make(Action::Common(Op::Preferences));
        b.paint();
        b.action(Action::Common(Op::PrefsTab(1)));
        b.paint();
        b.action(Action::Common(Op::PrefsTheme(1)));
        b.action(Action::Common(Op::PrefsAccept));
        assert!(b.app.common.dialog.is_none());
        assert!(b.app.dark, "el tema se aplica al aceptar");
        b.app.make(Action::Common(Op::Preferences));
        b.paint();
        b.app.make(Action::Common(Op::MenuKeys));
        b.paint();
        b.action(Action::Common(Op::PrefsKeys(keys::Set::Microsoft as u8)));
        b.action(Action::Common(Op::PrefsAccept));
        assert_eq!(b.app.key_set(), keys::Set::Microsoft);
        // Tests do not save the settings: it opens again without it.
        b.app.make(Action::Common(Op::Preferences));
        b.paint();
        b.action(Action::Common(Op::PrefsAccept));
        assert_eq!(b.app.key_set(), keys::Set::Usual);
        // High contrast: ticked, accepted, painted with it.
        b.app.make(Action::Common(Op::Preferences));
        b.paint();
        b.action(Action::Common(Op::PrefsTab(1)));
        b.paint();
        b.action(Action::Common(Op::PrefsContrast));
        b.action(Action::Common(Op::PrefsAccept));
        assert_eq!((b.app.theme().background, b.app.theme().text), (0x000000, 0xFFFFFF));
    }
    /// All that the dialog shows. A new option does not compile until it is here.
    fn shown(b: &Bench) -> Vec<(&'static str, String)> {
        let Some(Dialog::Preferences(p)) = &b.app.common.dialog else { panic!() };
        let Pref { name, minutes, auto, backup, private, updates, updates_before: _, odf, scale, documents, new_sheets, english, r1c1, extend, theme, contrast, ribbon, keys, lang, langs: _, units, enter, font, size, check, extra, autocorrect, mini, regional, ui_lang, ui_lang_before: _, tab: _, scroll: _ } = &**p;
        macro_rules! all { ($($k:ident)*) => { vec![("name", name.text.clone()), $((stringify!($k), format!("{:?}", $k))),*] } }
        all!(minutes auto backup private updates odf scale documents new_sheets english r1c1 extend theme contrast ribbon keys lang units enter font size check extra autocorrect mini regional ui_lang)
    }
    /// Another start of the program, with what there is in the disk, and the dialog open.
    fn started() -> Bench {
        let a = settings::reread();
        ribbon::in_test(ribbon::offer::at_start(&a).0 & 2 != 0);
        super::super::tools::contrast::set(a.value(super::super::tools::contrast::KEY) == Some("alto"));
        let mut b = Bench::new();
        b.app.make(Action::Common(Op::Preferences));
        b.paint();
        b
    }
    /// Each one by itself, and all of them.
    #[test]
    fn every_option_is_there_after_a_new_start() {
        let d = testdir::TempDir::new("preferences");
        std::fs::create_dir_all(&d).unwrap();
        let folder = d.join("documents");
        let every: Vec<(&str, Box<dyn Fn(&mut App)>)> = vec![
            ("name", Box::new(|a| a.pref().unwrap().name = TextField::new("Ana"))),
            ("documents", Box::new(move |a| a.documents_chosen(&folder))),
            ("font", Box::new(|a| a.pick_preference(Some("Liberation Serif"), None))),
            ("size", Box::new(|a| a.pick_preference(None, Some(12.5)))),
            ("minutes", Box::new(|a| a.change_preference(Op::Minutes(3)))),
            ("auto", Box::new(|a| a.change_preference(Op::PrefAuto))),
            ("backup", Box::new(|a| a.change_preference(Op::PrefsBackup))),
            ("private", Box::new(|a| a.change_preference(Op::PrefsPrivate))),
            ("updates", Box::new(|a| a.change_preference(Op::PrefsUpdates))),
            ("odf", Box::new(|a| a.change_preference(Op::PrefFormat(1, true)))),
            ("scale", Box::new(|a| a.change_preference(Op::PrefScale(125)))),
            ("new_sheets", Box::new(|a| a.change_preference(Op::PrefNewSheets(3)))),
            ("english", Box::new(|a| a.change_preference(Op::PrefEnglish))),
            ("r1c1", Box::new(|a| a.change_preference(Op::PrefR1c1))),
            ("extend", Box::new(|a| a.change_preference(Op::PrefExtend))),
            ("theme", Box::new(|a| a.change_preference(Op::PrefsTheme(1)))),
            ("contrast", Box::new(|a| a.change_preference(Op::PrefsContrast))),
            ("ribbon", Box::new(|a| a.change_preference(Op::PrefsRibbon(true)))),
            ("keys", Box::new(|a| a.change_preference(Op::PrefsKeys(keys::Set::Microsoft as u8)))),
            ("lang", Box::new(|a| {
                let p = a.pref().unwrap();
                p.langs = vec!["fr-FR".into()];
                a.change_preference(Op::Lang(0));
            })),
            ("units", Box::new(|a| a.change_preference(Op::PrefUnits(3)))),
            ("enter", Box::new(|a| a.change_preference(Op::PrefEnter(1)))),
            ("check", Box::new(|a| a.change_preference(Op::PrefsCheck))),
            ("extra", Box::new(|a| a.change_preference(Op::PrefsCapitals))),
            ("extra", Box::new(|a| a.change_preference(Op::PrefsNumbers))),
            ("autocorrect", Box::new(|a| a.change_preference(Op::PrefsAutocorrect))),
            ("mini", Box::new(|a| a.change_preference(Op::PrefsMini))),
            ("regional", Box::new(|a| a.change_preference(Op::Regional(3)))),
            ("ui_lang", Box::new(|a| a.change_preference(Op::UiLang(2)))),
        ];
        let all = every.len();
        for k in 0..=all {
            settings::HERE.set(Some(d.join(format!("{k}"))));
            let mut b = started();
            let first = shown(&b);
            let chosen: Vec<_> = every.iter().enumerate().filter(|(i, _)| k == all || *i == k).map(|x| x.1).collect();
            chosen.iter().for_each(|c| c.1(&mut b.app));
            let want = shown(&b);
            for c in &chosen {
                assert!(first.iter().zip(&want).any(|(a, b)| a.0 == c.0 && a != b), "{} did not change", c.0);
            }
            assert!(k < all || first.iter().zip(&want).all(|(a, b)| a != b), "one is not tried: {first:?}");
            b.app.change_preference(Op::PrefsAccept);
            assert_eq!(shown(&started()), want, "{:?}", chosen.iter().map(|c| c.0).collect::<Vec<_>>());
            // And back.
            let mut b = started();
            assert_eq!(shown(&b), want);
            b.app.change_preference(Op::PrefsAccept);
            assert_eq!(shown(&started()), want, "accepted without changing anything");
        }
        settings::HERE.set(None);
        crate::lang::set_global(crate::lang::Lang::Es);
        ::ooxml::regional::set_for_thread(None);
    }
    /// What can be chosen in the tab that is seen, but its name and the buttons.
    fn offered(b: &mut Bench) -> Vec<Op> {
        b.paint();
        // Not what is behind it.
        let v = b.app.areas.iter().filter(|a| a.0[3] < 60.).filter_map(|a| if let Action::Common(o) = a.1 { Some(o) } else { None });
        v.filter(|o| !matches!(o, Op::PrefsTab(_) | Op::PrefsAccept | Op::Close)).collect()
    }
    /// Every option is in one of the tabs, and none needs to be scrolled in a small window.
    #[test]
    fn the_tabs() {
        let mut b = Bench::new();
        b.app.make(Action::Common(Op::Preferences));
        let mut seen = vec![];
        let mut sizes = vec![];
        for k in 0..TABS {
            b.paint();
            b.action(Action::Common(Op::PrefsTab(k)));
            let v = offered(&mut b);
            let accept = b.app.areas.iter().find(|a| a.1 == Action::Common(Op::PrefsAccept)).unwrap().0;
            assert!(accept[1] + accept[3] <= 600., "{k}");
            assert_eq!(b.app.pref().unwrap().scroll, 0.);
            let low = b.app.areas.iter().filter(|a| matches!(a.1, Action::Common(o) if v.contains(&o))).map(|a| a.0[1] + a.0[3]).fold(0., f32::max);
            assert!(low <= accept[1], "{k}: {low} {}", accept[1]);
            sizes.push(accept);
            seen.extend(v);
        }
        assert!(sizes.windows(2).all(|w| w[0] == w[1]), "the buttons do not move: {sizes:?}");
        let all = vec![
            Op::MenuMinutes, Op::PrefAuto, Op::PrefsBackup, Op::PrefsPrivate, Op::MenuDocuments, Op::MenuUiLang, Op::MenuRegional, Op::MenuUnits, Op::MenuKeys, Op::PrefsUpdates,
            Op::PrefsTheme(0), Op::PrefsTheme(1), Op::PrefsTheme(2), Op::PrefsContrast, Op::PrefsRibbon(false), Op::PrefsRibbon(true), Op::MenuScale,
            Op::LangMenu, Op::PrefsCheck, Op::PrefsCapitals, Op::PrefsNumbers, Op::PrefsAutocorrect, Op::PrefsMini,
            Op::FontMenu, Op::MenuSize, Op::MenuFormat(0), Op::MenuFormat(1), Op::MenuFormat(2), Op::MenuNewSheets,
            Op::MenuEnter, Op::PrefsLists, Op::PrefEnglish, Op::PrefR1c1, Op::PrefExtend,
        ];
        for o in &all {
            assert_eq!(seen.iter().filter(|x| *x == o).count(), 1, "{o:?}");
        }
        assert!(seen.iter().all(|o| all.contains(o)), "{seen:?}");
        // With the keyboard: from one to the next, round.
        let ctrl = |shift| Mods { ctrl: true, shift, ..Default::default() };
        for (key, shift, to) in [(Key::Tab, false, 0), (Key::PageDown, false, 1), (Key::Tab, false, 2), (Key::PageUp, false, 1), (Key::Tab, true, 0), (Key::PageUp, false, 4)] {
            b.app.key(key, ctrl(shift), None);
            b.paint();
            assert_eq!(b.app.pref().unwrap().tab, to, "{key:?} {shift}");
        }
        // Tab goes through what is seen, and back to where it started.
        for tab in 0..5u8 {
            b.action(Action::Common(Op::PrefsTab(tab)));
            b.paint();
            let v = offered(&mut b);
            let (mut reached, mut own) = (std::collections::HashSet::new(), false);
            for _ in 0..40 {
                b.app.key(Key::Tab, Mods::default(), None);
                b.paint();
                reached.extend(b.app.ring_at());
                own |= b.app.ring_has(Action::Common(Op::PrefsTab(tab)));
                assert_eq!(b.app.pref().unwrap().tab, tab);
            }
            let missing: Vec<&Op> = v.iter().filter(|o| !matches!(o, Op::PrefsTheme(_) | Op::PrefsRibbon(_)) && !reached.contains(&format!("{:?}", Action::Common(**o)))).collect();
            assert!(missing.is_empty() && own, "{tab}: {missing:?} of {reached:?}");
        }
        // What is written goes to the name only where it is.
        let name = b.app.pref().unwrap().name.text.clone();
        b.app.key(Key::Char('z'), Mods::default(), Some("z"));
        assert_eq!(b.app.pref().unwrap().name.text, name);
    }
    #[test]
    fn new_documents_and_the_size_of_the_interface() {
        let mut b = Bench::new();
        b.app.make(Action::Common(Op::Preferences));
        b.paint();
        assert_eq!(b.app.pref().map(|p| (p.scale, p.new_sheets, p.odf, p.documents.clone())), Some((100, 1, [false; 3], None)));
        let choose = |b: &mut Bench, menu: Op, o: Op| {
            let tab = match menu {
                Op::MenuDocuments => 0,
                Op::MenuScale => 1,
                _ => 3,
            };
            b.action(Action::Common(Op::PrefsTab(tab)));
            b.paint();
            b.action(Action::Common(menu));
            assert!(b.app.menu.is_some(), "{menu:?}");
            b.action(Action::Common(o))
        };
        choose(&mut b, Op::MenuScale, Op::PrefScale(125));
        choose(&mut b, Op::MenuFormat(1), Op::PrefFormat(1, true));
        choose(&mut b, Op::MenuNewSheets, Op::PrefNewSheets(3));
        let asked = choose(&mut b, Op::MenuDocuments, Op::PrefDocuments(true));
        let Some(WindowCommand::Files(id, FilesFor::Documents)) = asked else { panic!("asks for a folder: {asked:?}") };
        let d = testdir::TempDir::new("documents");
        b.app.handle_event(Event::Files(id, FilesFor::Documents, vec![d.to_path_buf()]));
        assert_eq!(b.app.pref().map(|p| (p.scale, p.new_sheets, p.odf, p.documents.clone())), Some((125, 3, [false, true, false], Some(d.to_path_buf()))));
        choose(&mut b, Op::MenuDocuments, Op::PrefDocuments(false));
        assert_eq!(b.app.pref().unwrap().documents, None);
        b.action(Action::Common(Op::PrefsAccept));
        assert!(b.app.common.dialog.is_none());
    }
    #[test]
    fn a_new_workbook_with_several_sheets() {
        let mut a = settings::Settings::default();
        a.set(settings::NEW_SHEETS, "3");
        let mut q = crate::templates::blank_workbook(&a);
        let bytes = q.write().unwrap();
        assert_eq!(interop::strict::problems(&bytes), Vec::<String>::new());
        let l = Workbook::from_package(&mut ::ooxml::Package::from_bytes(bytes).unwrap(), &mut |_| {}).unwrap();
        let first = crate::lang::tr("Hoja1");
        let base = first.trim_end_matches('1');
        assert_eq!(l.sheets.iter().map(|h| h.name.to_string()).collect::<Vec<_>>(), [1, 2, 3].map(|n| format!("{base}{n}")));
    }
    #[test]
    fn where_enter_goes_in_a_sheet() {
        let mut b = Bench::new();
        b.app.new_workbook();
        for (i, typed, idle) in [(0, (6, 5), (4, 5)), (1, (5, 6), (5, 4)), (2, (4, 5), (6, 5)), (3, (5, 4), (5, 6)), (4, (5, 5), (5, 5))] {
            b.app.make(Action::Common(Op::Preferences));
            b.paint();
            b.action(Action::Common(Op::PrefsTab(4)));
            b.paint();
            b.action(Action::Common(Op::MenuEnter));
            b.action(Action::Common(Op::PrefEnter(i)));
            b.action(Action::Common(Op::PrefsAccept));
            let at = |b: &mut Bench| b.app.sheet_view().unwrap().selection().map(|s| (s.0.f0, s.0.c0));
            b.app.sheet_view().unwrap().go_to_cell(5, 5);
            b.app.key(Key::Char('7'), Mods::default(), Some("7"));
            b.key(Key::Enter, false);
            assert_eq!(at(&mut b), Some(typed), "{i}");
            b.app.sheet_view().unwrap().go_to_cell(5, 5);
            // Without typing, and with Shift: the other way.
            b.app.key(Key::Enter, Mods { shift: true, ..Default::default() }, None);
            assert_eq!(at(&mut b), Some(idle), "{i}");
        }
    }
}
