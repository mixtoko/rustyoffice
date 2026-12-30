//! Slide Show menu and its dialogs: show settings (which slides, loop until Esc, timings) and
//! custom shows (named lists of slides, typed as "1, 3, 5-7").
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::*;
use crate::screens::{Preference, ScreenInfo};
use presentation::edit::{CustomShow, Pointer, ShowRange, ShowSettings, KIOSK_RESTART, MAX_PAUSE, MAX_RESTART};

const RANGE: u8 = 10;
const FROM: u8 = 11;
const LOOP: u8 = 12;
const TIMINGS: u8 = 13;
const CUSTOM: u8 = 14;
const REHEARSE: u8 = 15;
const PAUSE: u8 = 16;
const KIOSK: u8 = 17;
const RESTART: u8 = 18;
const BY_CLICK: u8 = 19;
const POINTER: u8 = 27;
const SCREEN: u8 = 28;
const CONSOLE: u8 = 29;
const WINDOW: u8 = 30;
const NARRATION: u8 = 31;

const LIST: u8 = 20;
const NAME: u8 = 21;
const SLIDES: u8 = 22;
const NEW: u8 = 23;
const SAVE: u8 = 24;
const REMOVE: u8 = 25;
const PRESENT: u8 = 26;
/// The two lists of a custom show: all the slides, and those it has in its order.
const EVERY: u8 = 32;
const CHOSEN: u8 = 33;
const PUT: u8 = 34;
const DROP: u8 = 35;
const UP: u8 = 36;
const DOWN: u8 = 37;

/// Slides as typed: numbers from 1 and ranges, separated by commas or spaces.
pub(super) fn parse_slides(s: &str, n: usize) -> Result<Vec<usize>, String> {
    let mut v = vec![];
    for part in s.split([',', ';', ' ']).map(str::trim).filter(|p| !p.is_empty()) {
        let num = |x: &str| x.trim().parse::<usize>().ok().filter(|k| *k >= 1 && *k <= n);
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (num(a), num(b)),
            None => (num(part), num(part)),
        };
        let (Some(a), Some(b)) = (a, b) else { return Err(trf!("«{}» no es una diapositiva entre 1 y {}", part, n)) };
        let step: Box<dyn Iterator<Item = usize>> = if a <= b { Box::new(a..=b) } else { Box::new((b..=a).rev()) };
        v.extend(step.map(|k| k - 1));
        if v.len() > 5000 {
            return Err("demasiadas diapositivas".into());
        }
    }
    if v.is_empty() {
        return Err("escribe qué diapositivas, por ejemplo 1, 3, 5-7".into());
    }
    Ok(v)
}
/// The opposite: "1, 3, 5-7".
pub(super) fn format_slides(v: &[usize]) -> String {
    let mut out: Vec<String> = vec![];
    let mut k = 0;
    while k < v.len() {
        let mut j = k;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        out.push(if j > k + 1 { format!("{}-{}", v[k] + 1, v[j] + 1) } else { (k..=j).map(|x| (v[x] + 1).to_string()).collect::<Vec<_>>().join(", ") });
        k = j + 1;
    }
    out.join(", ")
}

impl App {
    fn show_settings_now(&mut self) -> Option<(ShowSettings, usize)> {
        if let Err(e) = self.load_slides() {
            self.notify(e);
            return None;
        }
        let v = self.slides()?;
        let n = v.num();
        Some((v.editor.as_mut()?.show_settings(), n))
    }
    pub(super) fn menu_show(&mut self) {
        let custom = self.show_settings_now().map(|s| s.0.custom).unwrap_or_default();
        let mut v = vec![op("Desde el principio", "F5", Action::Present), op("Desde la diapositiva actual", "Mayús+F5", Action::PresentHere), op("En una ventana", "", Action::Impress(Op::Extra(OpX::InWindow)))];
        for (k, c) in custom.iter().enumerate().take(20) {
            v.push(op(trf!("Presentar «{}»", c.name), "", Action::Impress(Op::Extra(OpX::PresentCustom(k as u8)))));
        }
        v.extend([
            rule(),
            op("Ensayar los tiempos", "", Action::Impress(Op::Extra(OpX::Rehearse))),
            op("Grabar desde el principio", "", Action::Impress(Op::Extra(OpX::Record(false)))),
            op("Grabar desde la diapositiva actual", "", Action::Impress(Op::Extra(OpX::Record(true)))),
            op("Borrar la grabación de esta diapositiva", "", Action::Impress(Op::Extra(OpX::ClearRecorded(false)))),
            op("Borrar la grabación de todas las diapositivas", "", Action::Impress(Op::Extra(OpX::ClearRecorded(true)))),
            op("Configuración de la presentación…", "", Action::Impress(Op::Extra(OpX::ShowSettings))),
            op("Presentaciones personalizadas…", "", Action::Impress(Op::Extra(OpX::CustomShows))),
        ]);
        self.menu_op(Op::Extra(OpX::MenuShow), v);
    }
    /// Presents custom show `k` from the menu.
    pub(super) fn present_custom(&mut self, k: usize) -> Option<WindowCommand> {
        let slides = self.show_settings_now()?.0.custom.get(k)?.slides.clone();
        let o = self.present(false)?;
        let p = self.show.as_mut()?;
        // Hidden slides stay hidden.
        let v: Vec<usize> = slides.into_iter().filter(|k| p.order.contains(k)).collect();
        if !v.is_empty() {
            (p.order, p.i) = (v, 0);
        }
        Some(o)
    }
    pub(super) fn open_show_settings(&mut self) {
        let locked = self.tabs.get(self.current).is_some_and(|p| p.modify.locked);
        // The screen is of this computer: it is chosen even if the presentation cannot change.
        if locked || self.load_slides().is_err() && self.slides().is_some_and(|v| v.read_only.is_some()) {
            crate::screens::ask();
            let d = SettingsDialog { s: ShowSettings::default(), n: 0, screens: Preference::current(), fixed: true };
            return self.open_dialog(Box::new(d), vec![], SCREEN);
        }
        let Some((s, n)) = self.show_settings_now() else { return };
        let from = match s.range {
            ShowRange::From(k) => k + 1,
            _ => 1,
        };
        crate::screens::ask();
        let (pause, restart) = (s.pause, s.kiosk.unwrap_or(KIOSK_RESTART).div_ceil(1000));
        self.open_dialog(Box::new(SettingsDialog { s, n, screens: Preference::current(), fixed: false }), vec![(FROM, from.to_string()), (PAUSE, pause.to_string()), (RESTART, restart.to_string())], RANGE);
    }
    pub(super) fn open_custom_shows(&mut self) {
        let Some((s, n)) = self.show_settings_now() else { return };
        let fields = s.custom.first().map(|c| vec![(NAME, c.name.clone()), (SLIDES, format_slides(&c.slides))]).unwrap_or_default();
        let d = self.custom_dialog(s, n);
        self.open_dialog(Box::new(d), fields, LIST);
    }
    fn custom_dialog(&mut self, s: ShowSettings, n: usize) -> CustomDialog {
        let e = self.slides().and_then(|v| v.editor.as_mut());
        let titles = e.map(|e| (0..n).map(|i| e.title(i)).collect::<Vec<_>>()).unwrap_or_default();
        let names = (0..n).map(|i| match titles.get(i).filter(|t| !t.is_empty()) {
            Some(t) => format!("{}. {}", i + 1, t),
            None => trf!("Diapositiva {}", i + 1),
        }).collect();
        CustomDialog { s, n, sel: 0, names, every: 0, at: 0 }
    }
    fn save_show_settings(&mut self, s: &ShowSettings) -> Result<(), String> {
        self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_show_settings(s)).ok_or_else(|| self.tabs.get(self.current).and_then(|p| p.note.clone()).unwrap_or_default())
    }
}

struct SettingsDialog {
    s: ShowSettings,
    n: usize,
    /// Of this computer, not of the presentation.
    screens: Preference,
    /// The presentation is read-only: only what is of this computer.
    fixed: bool,
}
impl SettingsDialog {
    fn save_screens(&self) -> Result<(), String> {
        if self.screens != Preference::current() {
            crate::settings::change(|s| self.screens.write(s))?;
        }
        Ok(())
    }
    /// The screens to choose from: those there are, and the chosen one if it is not connected.
    fn screens(&self) -> (Vec<ScreenInfo>, Option<&str>) {
        let v = crate::screens::known();
        let gone = self.screens.screen.as_deref().filter(|n| v.iter().all(|s| s.name != *n));
        (v, gone)
    }
    fn range_index(&self) -> usize {
        match self.s.range {
            ShowRange::All => 0,
            ShowRange::From(_) => 1,
            ShowRange::Custom(c) => 2 + c,
        }
    }
}
impl Content for SettingsDialog {
    fn title(&self) -> String {
        "Configuración de la presentación".into()
    }
    fn width(&self) -> f32 {
        520.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut options = vec!["Todas las diapositivas".to_string(), "Desde la diapositiva".to_string()];
        options.extend(self.s.custom.iter().map(|c| trf!("Personalizada: {}", c.name)));
        let mut row = vec![Control::Label("Diapositivas".into()), Control::Dropdown { id: RANGE, width: 260., options, selected: self.range_index() }];
        if matches!(self.s.range, ShowRange::From(_)) {
            row.push(Control::TextField { id: FROM, width: 60. });
        }
        let (known, gone) = self.screens();
        let mut screens = vec![crate::lang::tr("Automática").to_string()];
        screens.extend(known.iter().map(ScreenInfo::label));
        screens.extend(gone.map(|n| trf!("{} (no conectada)", n)));
        let selected = match &self.screens.screen {
            None => 0,
            Some(n) => 1 + known.iter().position(|s| s.name == *n).unwrap_or(known.len()),
        };
        let screens = vec![Control::Label("Pantalla de la presentación".into()), Control::Dropdown { id: SCREEN, width: 260., options: screens, selected }];
        let console = vec![Control::Checkbox { id: CONSOLE, text: "Consola del presentador en la otra pantalla".into(), on: self.screens.console }];
        if self.fixed {
            return vec![vec![Control::Muted("La presentación es de solo lectura: aquí se elige lo que es de este equipo.".into())], screens, console];
        }
        let mut looping = vec![Control::Checkbox { id: LOOP, text: "Repetir hasta pulsar Esc".into(), on: self.s.looping }];
        if self.s.looping {
            looping.extend([Control::Label("Pausa entre repeticiones (s)".into()), Control::TextField { id: PAUSE, width: 60. }]);
        }
        let mut kiosk = vec![Control::Checkbox { id: KIOSK, text: "Modo quiosco".into(), on: self.s.kiosk.is_some() }];
        if self.s.kiosk.is_some() {
            kiosk.extend([Control::Label("Vuelve al principio sin uso (s)".into()), Control::TextField { id: RESTART, width: 60. }]);
        }
        // A kiosk takes the whole screen.
        let window = if self.s.kiosk.is_some() { vec![] } else { vec![Control::Checkbox { id: WINDOW, text: "En una ventana, sin ocupar toda la pantalla".into(), on: self.s.window }] };
        vec![
            row,
            looping,
            kiosk,
            window,
            vec![Control::Muted("En modo quiosco no se cambia de diapositiva con clics ni teclas: solo con los tiempos y los enlaces. Esc termina.".into())],
            vec![Control::Checkbox { id: TIMINGS, text: "Pasar las diapositivas con sus tiempos".into(), on: self.s.use_timings }],
            vec![Control::Checkbox { id: NARRATION, text: "Con la narración grabada".into(), on: self.s.narration }],
            vec![Control::Checkbox { id: BY_CLICK, text: "Pasar de diapositiva también con un clic".into(), on: self.s.by_click }],
            vec![
                Control::Label("Puntero del ratón".into()),
                Control::Dropdown { id: POINTER, width: 260., options: ["Se ve al moverlo", "Se ve siempre", "No se ve"].map(|s| crate::lang::tr(s).to_string()).into(), selected: self.s.pointer as usize },
            ],
            screens,
            console,
            vec![Control::Button { id: CUSTOM, text: "Presentaciones personalizadas…".into() }, Control::Button { id: REHEARSE, text: "Ensayar los tiempos".into() }],
        ]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(RANGE, 0) => self.s.range = ShowRange::All,
            Act::Choose(RANGE, 1) => {
                self.s.range = ShowRange::From(0);
                d.focus = FROM;
            }
            Act::Choose(RANGE, k) if (k as usize) < self.s.custom.len() + 2 => self.s.range = ShowRange::Custom(k as usize - 2),
            Act::Toggle(LOOP) => {
                self.s.looping = !self.s.looping;
                // A kiosk always begins again.
                self.s.kiosk = self.s.kiosk.filter(|_| self.s.looping);
            }
            Act::Toggle(KIOSK) => {
                self.s.kiosk = if self.s.kiosk.is_some() { None } else { Some(KIOSK_RESTART) };
                self.s.looping |= self.s.kiosk.is_some();
            }
            Act::Toggle(WINDOW) => self.s.window = !self.s.window,
            Act::Toggle(TIMINGS) => self.s.use_timings = !self.s.use_timings,
            Act::Toggle(NARRATION) => self.s.narration = !self.s.narration,
            Act::Toggle(BY_CLICK) => self.s.by_click = !self.s.by_click,
            Act::Choose(POINTER, k) => self.s.pointer = Pointer::ALL[k as usize % 3],
            Act::Choose(SCREEN, 0) => self.screens.screen = None,
            // Past the last one is the one that is not connected: it stays chosen.
            Act::Choose(SCREEN, k) => {
                if let Some(s) = self.screens().0.get(k as usize - 1) {
                    self.screens.screen = Some(s.name.clone());
                }
            }
            Act::Toggle(CONSOLE) => self.screens.console = !self.screens.console,
            Act::Button(CUSTOM) => {
                let fields = self.s.custom.first().map(|c| vec![(NAME, c.name.clone()), (SLIDES, format_slides(&c.slides))]).unwrap_or_default();
                d.over(Box::new(app.custom_dialog(self.s.clone(), self.n)), fields, LIST);
            }
            Act::Button(REHEARSE) => {
                if let Err(e) = self.accept(app, d) {
                    d.note = Some(e);
                    return;
                }
                d.close = true;
                app.start_rehearsal_later();
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if self.fixed {
            return self.save_screens();
        }
        if let ShowRange::From(_) = self.s.range {
            let k = number(d.text(FROM)).filter(|x| *x >= 1. && *x <= self.n as f64).ok_or_else(|| trf!("escribe un número de diapositiva entre 1 y {}", self.n))?;
            self.s.range = ShowRange::From(whole(k)? as usize - 1);
        }
        if self.s.looping {
            let t = d.text(PAUSE).trim();
            let k = if t.is_empty() { Some(0.) } else { number(t) };
            self.s.pause = whole(k.filter(|x| (0. ..=MAX_PAUSE as f64).contains(x)).ok_or_else(|| trf!("escribe una pausa entre 0 y {} segundos", MAX_PAUSE))?)? as u32;
        }
        if let Some(ms) = &mut self.s.kiosk {
            let most = MAX_RESTART / 1000;
            let k = number(d.text(RESTART)).filter(|x| (1. ..=most as f64).contains(x)).ok_or_else(|| trf!("escribe un tiempo entre 1 y {} segundos", most))?;
            // Untouched, it stays as exact as it was.
            if k as u32 != ms.div_ceil(1000) {
                *ms = (k * 1000.) as u32;
            }
        }
        app.save_show_settings(&self.s)?;
        self.save_screens()
    }
    fn receive(&mut self, _app: &mut App, _d: &mut Dialog, x: Box<dyn std::any::Any>) {
        // The custom shows were edited on top: keep them, and the choice if it is still there.
        if let Ok(c) = x.downcast::<Vec<CustomShow>>() {
            self.s.custom = *c;
            if let ShowRange::Custom(k) = self.s.range {
                if k >= self.s.custom.len() {
                    self.s.range = ShowRange::All;
                }
            }
        }
    }
}

struct CustomDialog {
    s: ShowSettings,
    n: usize,
    sel: usize,
    /// Number and title of each slide.
    names: Vec<String>,
    /// Chosen in the list of all the slides, and in that of the show.
    every: usize,
    at: usize,
}
impl CustomDialog {
    /// Those of the show being written: what is typed is the list.
    fn slides(&self, d: &Dialog) -> Vec<usize> {
        parse_slides(d.text(SLIDES), self.n).unwrap_or_default()
    }
    /// Puts a slide in the show, takes it out or moves it.
    fn arrange(&mut self, d: &mut Dialog, id: u8) -> Result<(), String> {
        let empty = d.text(SLIDES).trim().is_empty();
        let mut v = if empty { vec![] } else { parse_slides(d.text(SLIDES), self.n)? };
        self.at = self.at.min(v.len().saturating_sub(1));
        match id {
            PUT => {
                self.at = if v.is_empty() { 0 } else { self.at + 1 };
                v.insert(self.at, self.every);
                // The next one, to add several in a row.
                self.every = (self.every + 1).min(self.n.saturating_sub(1));
            }
            DROP if !v.is_empty() => {
                v.remove(self.at);
                self.at = self.at.min(v.len().saturating_sub(1));
            }
            UP if self.at > 0 => {
                v.swap(self.at, self.at - 1);
                self.at -= 1;
            }
            DOWN if self.at + 1 < v.len() => {
                v.swap(self.at, self.at + 1);
                self.at += 1;
            }
            _ => return Ok(()),
        }
        d.set(SLIDES, &format_slides(&v));
        Ok(())
    }
    fn fields(&self, d: &mut Dialog) {
        let (n, v) = self.s.custom.get(self.sel).map_or((String::new(), String::new()), |c| (c.name.clone(), format_slides(&c.slides)));
        d.set(NAME, &n);
        d.set(SLIDES, &v);
    }
    /// What is typed, as a custom show.
    fn typed(&self, d: &Dialog) -> Result<CustomShow, String> {
        let name = d.text(NAME).trim().to_string();
        if name.is_empty() {
            return Err("escribe un nombre".into());
        }
        Ok(CustomShow { name, slides: parse_slides(d.text(SLIDES), self.n)? })
    }
    fn save(&mut self, app: &mut App, d: &mut Dialog) {
        match app.save_show_settings(&self.s) {
            Ok(()) => {
                d.returns = Some(Box::new(self.s.custom.clone()));
                d.kept();
            }
            Err(e) => d.note = Some(e),
        }
    }
}
impl Content for CustomDialog {
    fn title(&self) -> String {
        "Presentaciones personalizadas".into()
    }
    fn width(&self) -> f32 {
        640.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        if self.s.custom.is_empty() {
            v.push(vec![Control::Muted("Todavía no hay ninguna. Escribe un nombre, elige sus diapositivas y pulsa «Nueva».".into())]);
        } else {
            let options = self.s.custom.iter().map(|c| format!("{}  ({})", c.name, format_slides(&c.slides))).collect();
            v.push(vec![Control::List { id: LIST, width: 608., rows: 4, options, selected: self.sel.min(self.s.custom.len() - 1) }]);
        }
        v.push(vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: 300. }]);
        v.push(vec![Control::Label("Diapositivas".into()), Control::TextField { id: SLIDES, width: 300. }]);
        let mine = self.slides(d);
        let button = |id: u8, s: &str, on: bool| vec![if on { Control::Button { id, text: s.into() } } else { Control::Idle(s.into()) }];
        let list = |id: u8, options: Vec<String>, selected: usize| vec![Control::List { id, width: 236., rows: 7, selected: selected.min(options.len().saturating_sub(1)), options }];
        v.push(vec![
            Control::Column(244., vec![vec![Control::Label("Todas las diapositivas".into())], list(EVERY, self.names.clone(), self.every)]),
            Control::Column(120., vec![vec![Control::Label(String::new())], button(PUT, "Añadir", self.n > 0), button(DROP, "Sacar", !mine.is_empty()), button(UP, "Subir", mine.len() > 1), button(DOWN, "Bajar", mine.len() > 1)]),
            Control::Column(244., vec![vec![Control::Label("En esta presentación".into())], list(CHOSEN, mine.iter().filter_map(|k| self.names.get(*k).cloned()).collect(), self.at)]),
        ]);
        v.push(vec![Control::Muted(trf!("Números del 1 al {}, por ejemplo 1, 3, 5-7", self.n))]);
        let mut b = vec![Control::Button { id: NEW, text: "Nueva".into() }];
        if !self.s.custom.is_empty() {
            b.extend([Control::Button { id: SAVE, text: "Guardar cambios".into() }, Control::Button { id: REMOVE, text: "Quitar".into() }, Control::Button { id: PRESENT, text: "Presentar".into() }]);
        }
        v.push(b);
        v
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn enter(&self, d: &Dialog) -> Option<u8> {
        if !matches!(d.focus, NAME | SLIDES) || !d.typed_in(&[NAME, SLIDES]) || d.text(NAME).trim().is_empty() {
            return None;
        }
        let same = self.s.custom.get(self.sel).is_some_and(|c| c.name == d.text(NAME).trim());
        Some(if same { SAVE } else { NEW })
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, k) if (k as usize) < self.s.custom.len() => {
                self.sel = k as usize;
                self.at = 0;
                self.fields(d);
                d.kept();
            }
            Act::Choose(EVERY, k) => self.every = (k as usize).min(self.n.saturating_sub(1)),
            Act::Choose(CHOSEN, k) => self.at = k as usize,
            Act::Button(id @ (PUT | DROP | UP | DOWN)) => {
                if let Err(e) = self.arrange(d, id) {
                    d.note = Some(e);
                }
            }
            Act::Button(NEW) => match self.typed(d) {
                Ok(c) => {
                    self.s.custom.push(c);
                    self.sel = self.s.custom.len() - 1;
                    self.save(app, d);
                }
                Err(e) => d.note = Some(e),
            },
            Act::Button(SAVE) if self.sel < self.s.custom.len() => match self.typed(d) {
                Ok(c) => {
                    self.s.custom[self.sel] = c;
                    self.save(app, d);
                }
                Err(e) => d.note = Some(e),
            },
            Act::Button(REMOVE) if self.sel < self.s.custom.len() => {
                self.s.custom.remove(self.sel);
                // The show presented by default moves with the list.
                self.s.range = match self.s.range {
                    ShowRange::Custom(k) if k == self.sel => ShowRange::All,
                    ShowRange::Custom(k) if k > self.sel => ShowRange::Custom(k - 1),
                    r => r,
                };
                self.sel = self.sel.min(self.s.custom.len().saturating_sub(1));
                self.save(app, d);
                self.fields(d);
            }
            Act::Button(PRESENT) => {
                let Some(c) = self.s.custom.get(self.sel) else { return };
                d.close = true;
                app.start_custom_show(Some(c.slides.clone()));
            }
            _ => {}
        }
    }
    fn accept(&mut self, _app: &mut App, _d: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
