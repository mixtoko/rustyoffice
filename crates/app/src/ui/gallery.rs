//! File > New from template (a gallery of thumbnails) and File > Save as template.
use super::common::{Dialog, Op};
use super::*;
use crate::component::Component;
use crate::templates::{self, Sketch, Own, Kind, Start, BUILTIN};

const CARD: (f32, f32) = (150., 196.);
const FIGURE_SPACE: f32 = 16.;

pub(super) struct Gallery {
    pub group: Kind,
    /// Whether the other components' templates can be chosen too (only outside a component window).
    tabs: bool,
    own_templates: Vec<Own>,
    /// Scrolled, in pixels, and the most it can scroll.
    from: f32,
    max: f32,
    /// Card chosen with the keyboard; none while the arrows go along the tabs.
    chosen: Option<usize>,
    /// What each card opens, how many go in a row and the height there is, as last painted.
    cards: Vec<Op>,
    cols: usize,
    height: f32,
}
impl Gallery {
    pub fn shift(&mut self, dy: f32) {
        self.from = (self.from + dy).clamp(0., self.max.max(0.));
    }
    /// With the arrows: from the tabs down to the cards and among them.
    pub fn key(&mut self, k: Key) {
        let (n, cols) = (self.cards.len(), self.cols.max(1));
        if let (Some(i), false) = (self.chosen, n == 0) {
            let to = match k {
                Key::Left => i.checked_sub(1),
                Key::Right => (i + 1 < n).then_some(i + 1),
                Key::Up if i < cols => {
                    if self.tabs {
                        self.chosen = None;
                        self.from = 0.;
                    }
                    return;
                }
                Key::Up => Some(i - cols),
                // Not past the last row, though it is shorter.
                Key::Down => (i / cols < (n - 1) / cols).then_some((i + cols).min(n - 1)),
                Key::Home => Some(0),
                Key::End => Some(n - 1),
                _ => Some(i),
            };
            if let Some(to) = to {
                self.chosen = Some(to);
                // In sight, whole.
                let y = (to / cols) as f32 * (CARD.1 + FIGURE_SPACE);
                self.from = self.from.min(y).max(y + CARD.1 + FIGURE_SPACE - self.height);
            }
        }
        match k {
            Key::PageDown => self.shift(300.),
            Key::PageUp => self.shift(-300.),
            Key::Down if self.chosen.is_none() && n > 0 => self.chosen = Some(0),
            Key::Left | Key::Right if self.tabs && self.chosen.is_none() => {
                let i = Kind::ALL.iter().position(|t| *t == self.group).unwrap_or(0) as i32 + if k == Key::Right { 1 } else { -1 };
                self.group = Kind::ALL[i.rem_euclid(3) as usize];
                self.from = 0.;
            }
            _ => {}
        }
    }
    /// What Enter opens.
    pub fn accept(&self) -> Option<Op> {
        self.cards.get(self.chosen?).copied()
    }
}

impl App {
    /// Opens the template gallery: for the window's component, or (in a window without one, like
    /// the launcher's) with a tab per component. `None` picks the obvious one.
    pub fn open_templates(&mut self, kind: Option<Kind>) {
        let own = match self.suite.component {
            Component::Writer => Some(Kind::Writer),
            Component::Calc => Some(Kind::Calc),
            Component::Impress => Some(Kind::Impress),
            // No drawing templates yet: every kind, each to its own window.
            Component::Office | Component::Draw => None,
        };
        let current = match self.view() {
            Some(View::Sheet(_)) => Kind::Calc,
            Some(View::Word(v)) if v.slides.is_some() => Kind::Impress,
            Some(View::Slides(_)) => Kind::Impress,
            _ => Kind::Writer,
        };
        let group = own.or(kind).unwrap_or(current);
        // The user's folder is only read now, never at startup.
        let own_templates = templates::user_templates();
        self.common.dialog = Some(Dialog::Templates(Gallery { group, tabs: own.is_none(), own_templates, from: 0., max: 0., chosen: own.map(|_| 0), cards: vec![], cols: 1, height: 0. }));
    }
    /// The gallery with every component's templates (asked for by the launcher). One of another
    /// component goes to its own window.
    pub(super) fn open_all_templates(&mut self) {
        self.open_templates(None);
        if let Some(Dialog::Templates(g)) = &mut self.common.dialog {
            g.tabs = true;
            g.chosen = None;
        }
    }
    /// Whether a template of this kind is created in another component's window.
    fn is_other_kind(&self, t: Kind) -> bool {
        let own = match self.suite.component {
            Component::Writer => Kind::Writer,
            Component::Calc => Kind::Calc,
            Component::Impress => Kind::Impress,
            Component::Office => return false,
            Component::Draw => return true,
        };
        t != own
    }
    pub(super) fn choose_template(&mut self, o: Op) -> Option<WindowCommand> {
        let Some(Dialog::Templates(g)) = &mut self.common.dialog else { return None };
        match o {
            Op::Group(i) => {
                g.group = Kind::ALL[i as usize % 3];
                g.from = 0.;
                g.chosen = None;
                return None;
            }
            Op::Builtin(i) => {
                let p = BUILTIN.get(i as usize)?;
                self.close_common();
                let b = templates::builtin(p.sketch, &crate::settings::current());
                if self.is_other_kind(p.kind) {
                    self.hand_over(Ok((b, p.kind.ext())), crate::lang::tr(p.name));
                    return None;
                }
                let title = self.free_title(crate::lang::tr(p.name));
                // The blank one RustyImpress starts with, still as it came, gives way.
                let blank = self.current;
                let gives_way = self.tabs.get(blank).is_some_and(|t| t.path.as_os_str().is_empty() && !t.is_modified() && matches!(t.view, View::Slides(_)) && t.title == trf!("Presentación {}", 1));
                match self.tab_from_bytes(title, p.kind.ext(), b) {
                    Err(e) => self.notify(trf!("No se ha creado el documento: {}", e)),
                    Ok(_) if gives_way && p.kind == Kind::Impress => self.close(blank),
                    Ok(_) => self.spell_as_template(),
                }
            }
            Op::Own(i) => {
                let own = g.own_templates.get(i as usize)?;
                let (r, kind, name) = (own.path.clone(), own.kind, own.name.clone());
                self.close_common();
                if !self.is_other_kind(kind) {
                    self.from_template(&r);
                } else if templates::is_template(&r) {
                    // Through `open`: it goes to the window of its component.
                    self.open(r);
                } else {
                    // A document that serves as a base is not to be written over.
                    self.hand_over(templates::read(&r), &name);
                }
            }
            _ => {}
        }
        None
    }
    /// Gives a new document to the window of another component, as a template file: it makes an untitled document of it.
    fn hand_over(&mut self, made: Result<(Vec<u8>, &'static str), String>, name: &str) {
        let r = made.and_then(|(b, ext)| {
            let (b, ext) = templates::to_template(b, ext)?;
            let r = libreoffice::new_dir().map_err(|e| e.to_string())?.join(format!("{name}.{ext}"));
            crate::settings::write_atomic(&r, &b).map_err(|e| e.to_string())?;
            Ok(r)
        });
        match r {
            Ok(r) => self.open(r),
            Err(e) => self.notify(trf!("No se ha creado el documento: {}", e)),
        }
    }
    fn own_template(&self, i: u16) -> Option<&Own> {
        let Some(Dialog::Templates(g)) = &self.common.dialog else { return None };
        g.own_templates.get(i as usize)
    }
    /// The right button on one of the user's.
    pub(super) fn own_template_menu(&mut self, i: u16, x: f32, y: f32) {
        let Some(own) = self.own_template(i) else { return };
        let (kind, now) = (own.kind, self.start_now(own.kind) == Some(Start::Own(own.path.clone())));
        let mut v = vec![op("Nuevo documento con ella", "", Action::Common(Op::Own(i)))];
        // The window of another component would make a new document of it.
        if !self.is_other_kind(kind) {
            v.push(op("Modificar la plantilla", "", Action::Common(Op::EditOwn(i))));
        }
        v.push(op(if now { "✓ Los nuevos empiezan con ella" } else { "Que los nuevos empiecen con ella" }, "", Action::Common(Op::StartOwn(i))));
        self.open_menu(x, y, v);
    }
    pub(super) fn edit_own_template(&mut self, i: u16) {
        let Some(path) = self.own_template(i).map(|p| p.path.clone()) else { return };
        self.close_common();
        self.open_itself(path);
    }
    /// The new documents of its kind start with it; if they did already, blank.
    pub(super) fn start_with_own(&mut self, i: u16) {
        let Some((kind, s)) = self.own_template(i).map(|p| (p.kind, Start::Own(p.path.clone()))) else { return };
        let s = (self.start_now(kind).as_ref() != Some(&s)).then_some(s);
        self.set_start_with(kind, s.as_ref());
    }
    pub(super) fn templates_folder(&mut self) -> Option<WindowCommand> {
        let d = templates::folder()?;
        if let Err(e) = std::fs::create_dir_all(&d) {
            self.notify(trf!("No se puede crear {}: {}", d.display(), e));
            return None;
        }
        Some(WindowCommand::OpenExternal(d.to_string_lossy().into_owned()))
    }

    // ---------- What new documents start with ----------

    /// A new document: with the chosen template or, without it or if it cannot be read, blank.
    pub(super) fn begin(&mut self, kind: Kind, title: String, blank: impl FnOnce(&mut App, String)) {
        let a = crate::settings::current();
        self.begin_with(&a, kind, title, blank);
    }
    fn begin_with(&mut self, a: &crate::settings::Settings, kind: Kind, title: String, blank: impl FnOnce(&mut App, String)) {
        let made = templates::start(a, kind).map(|s| {
            let (b, ext) = templates::start_bytes(&s, a)?;
            if Kind::from_ext(ext) != Some(kind) {
                return Err("es de otra aplicación".into());
            }
            self.tab_from_bytes(title.clone(), ext, b)
        });
        match made {
            Some(Ok(_)) => {
                if matches!(templates::start(a, kind), Some(Start::Builtin(_))) {
                    self.spell_as_template();
                }
            }
            None => blank(self, title),
            Some(Err(e)) => {
                blank(self, title);
                self.notify(trf!("Empieza en blanco: no se ha podido usar su plantilla ({})", crate::lang::message(&e)));
            }
        }
    }
    /// A workbook does not say its language: one just made from a built-in template is checked in
    /// the one it was written in.
    fn spell_as_template(&mut self) {
        if let Some(View::Sheet(v)) = self.tabs.get_mut(self.current).map(|t| &mut t.view) {
            v.spell.lang = Some(templates::language());
        }
    }
    /// The blank one, the built-in ones and the user's, for the kind in sight.
    fn starts(&self) -> Vec<(String, Option<Start>)> {
        let Some(Dialog::Templates(g)) = &self.common.dialog else { return vec![] };
        let mut v = vec![(crate::lang::tr("En blanco").to_string(), None)];
        v.extend(BUILTIN.iter().enumerate().filter(|(_, p)| p.kind == g.group).map(|(i, p)| (crate::lang::tr(p.name).to_string(), Some(Start::Builtin(i)))));
        v.extend(g.own_templates.iter().filter(|p| p.kind == g.group).map(|p| (p.name.clone(), Some(Start::Own(p.path.clone())))));
        v
    }
    fn start_now(&self, kind: Kind) -> Option<Start> {
        templates::start(&crate::settings::current(), kind)
    }
    pub(super) fn menu_start(&mut self) {
        let Some(c) = self.areas.iter().find(|z| z.1 == Action::Common(Op::MenuStart)).map(|z| z.0) else { return };
        let Some(Dialog::Templates(g)) = &self.common.dialog else { return };
        let now = self.start_now(g.group);
        let v = self.starts().into_iter().enumerate().map(|(i, (s, x))| op(format!("{}{s}", if x == now { "✓ " } else { "     " }), "", Action::Common(Op::Start(i as u16)))).collect();
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    pub(super) fn choose_start(&mut self, i: u16) {
        let Some((_, s)) = self.starts().into_iter().nth(i as usize) else { return };
        let Some(Dialog::Templates(g)) = &self.common.dialog else { return };
        let kind = g.group;
        self.set_start_with(kind, s.as_ref());
    }
    fn set_start_with(&mut self, kind: Kind, s: Option<&Start>) {
        let mut kept = Ok(());
        let saved = crate::settings::change(|a| kept = templates::set_start(a, kind, s));
        if let Err(e) = kept.and(saved) {
            self.notify(e);
        }
    }

    // ---------- Save as template ----------

    pub(super) fn ask_template_name(&mut self) {
        if self.password_refuses_template() {
            return;
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        if !matches!(p.view, View::Sheet(_) | View::Word(_) | View::Slides(_)) || p.is_loading {
            return;
        }
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
        let mut field = TextField::new(base);
        field.all();
        self.common.dialog = Some(Dialog::TemplateName { tab: p.id, field });
        self.focus = Some(FieldId::Common);
    }
    pub(super) fn save_template(&mut self) {
        let Some(Dialog::TemplateName { tab, field }) = self.common.dialog.take() else { return };
        self.focus = None;
        match self.write_template(tab, &field.text) {
            Ok((r, lost)) => {
                let said = trf!("Guardado como plantilla en {}", r.display());
                self.notify(if lost.is_empty() { said } else { format!("{said}. {}", trf!("Puede faltar algo: {}", crate::formats::joined(&lost))) });
            }
            Err(e) => self.notify(trf!("No se ha guardado la plantilla: {}", e)),
        }
    }
    fn write_template(&mut self, tab: u64, name: &str) -> Result<(PathBuf, Vec<String>), String> {
        let name: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '/' | '\\')).take(120).collect();
        let name = name.trim().trim_start_matches('.');
        if name.is_empty() {
            return Err("falta el nombre".into());
        }
        let i = self.tabs.iter().position(|p| p.id == tab).ok_or("el documento se ha cerrado")?;
        let (b, ext, lost) = self.template_of(i)?;
        let d = templates::folder().ok_or("no hay carpeta de plantillas")?;
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        // Never overwrites another template.
        let target = (1..1000).map(|n| if n == 1 { d.join(format!("{name}.{ext}")) } else { d.join(format!("{name} ({n}).{ext}")) }).find(|r| !r.exists()).ok_or("ya hay demasiadas con ese nombre")?;
        crate::settings::write_atomic(&target, &b).map_err(|e| e.to_string())?;
        Ok((target, lost))
    }
    /// The template that a tab makes, its extension and what is left in it that should not be.
    pub(super) fn template_of(&mut self, i: usize) -> Result<(Vec<u8>, &'static str, Vec<String>), String> {
        if i != self.current {
            self.choose(i);
        }
        let p = &self.tabs[i];
        if p.password.is_some() {
            return Err(crate::encrypted::NO_TEMPLATE.into());
        }
        let custom = p.path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let (b, ext) = match &p.view {
            View::Slides(_) => {
                self.load_slides()?;
                let p = &mut self.tabs[i];
                let View::Slides(v) = &mut p.view else { unreachable!() };
                (v.bytes()?, if matches!(custom.as_str(), "pptm" | "potm") { "pptm" } else { "pptx" })
            }
            // Presentations shown read-only: the template is the file as it is.
            View::Word(v) if v.slides.is_some() => {
                let ext = if matches!(custom.as_str(), "pptm" | "potm") { "pptm" } else { "pptx" };
                (std::fs::read(&p.path).map_err(ooxml::why_not_read)?, ext)
            }
            View::Word(_) => {
                self.load_word()?;
                (self.tabs[i].bytes()?, if matches!(custom.as_str(), "docm" | "dotm") { "docm" } else { "docx" })
            }
            View::Sheet(_) => {
                if !self.load_editing() {
                    return Err(self.tabs[i].note.clone().unwrap_or_else(|| "no se puede leer entero".into()));
                }
                (self.tabs[i].bytes()?, if matches!(custom.as_str(), "xlsm" | "xltm") { "xlsm" } else { "xlsx" })
            }
            _ => return Err("este documento no se puede guardar como plantilla".into()),
        };
        let (b, ext) = templates::to_template(crate::formats::for_others(b), ext)?;
        let (b, lost) = super::tools::properties::outgoing(b);
        Ok((b, ext, lost))
    }

    // ---------- Drawing ----------

    pub(super) fn paint_template_name(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Dialog::TemplateName { field, .. }) = &self.common.dialog else { return };
        let field = field.clone();
        let (w, h) = (480f32.min(aw - 8.), 196.);
        let (x, y) = self.dialog_frame(o, aw, ah, w, h, "Guardar como plantilla", t);
        self.label(o, "Nombre", x + 22., y + 69., SIZE, t.text, false);
        self.paint_common_field(o, &field, [x + 96., y + 56., w - 118., 26.], t);
        let place = templates::folder().map(|d| trf!("Se guarda en {}", d.display())).unwrap_or_default();
        self.clipped(o, &place, x + 22., y + 104., w - 44., 12.5, t.muted);
        let mut bx = x + w - 20.;
        for (s, a, primary) in [("Cancelar", Op::Close, false), ("Guardar", Op::TemplateAccept, true)] {
            bx -= self.width(s, SIZE, false) + 28.;
            self.dialog_button(o, s, bx, y + h - 46., primary, Action::Common(a), t);
            bx -= 8.;
        }
    }
    pub(super) fn paint_templates(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Dialog::Templates(g)) = &self.common.dialog else { return };
        let (group, tabs, from, chosen) = (g.group, g.tabs, g.from, g.chosen);
        // Built-in first, then the user's.
        let cards: Vec<(String, Option<Sketch>, Op)> = BUILTIN
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind == group)
            .map(|(i, p)| (p.name.to_string(), Some(p.sketch), Op::Builtin(i as u8)))
            .chain(g.own_templates.iter().enumerate().filter(|(_, p)| p.kind == group).take(u16::MAX as usize).map(|(i, p)| (crate::lang::own(&p.name), None, Op::Own(i as u16))))
            .collect();
        let exts: Vec<String> = g.own_templates.iter().filter(|p| p.kind == group).map(|p| p.path.extension().map(|e| e.to_string_lossy().to_ascii_uppercase()).unwrap_or_default()).collect();
        let (w, h) = ((aw - 40.).min(860.), (ah - 40.).min(600.));
        let (x, y) = self.dialog_frame(o, aw, ah, w, h, "Nuevo desde plantilla", t);
        let mut top = y + 50.;
        if tabs {
            let mut bx = x + 20.;
            // Closer together when they do not fit.
            let texts: f32 = Kind::ALL.iter().map(|k| self.width(k.name(), SIZE, false)).sum();
            let n = Kind::ALL.len() as f32;
            let pad = ((w - 40. - texts - (n - 1.) * 6.) / (2. * n)).clamp(3., 12.);
            for (i, tp) in Kind::ALL.iter().enumerate() {
                let s = tp.name();
                let bw = self.width(s, SIZE, false) + 2. * pad;
                let c = [bx, top, bw, 28.];
                let on = *tp == group;
                if on || inside(c, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if on { t.active_header } else { t.over } });
                }
                if on {
                    o.push(Command::Rect { x: c[0], y: c[1] + 26., w: c[2], h: 2., color: t.accent });
                }
                self.label(o, s, bx + pad, top + 14., SIZE, t.text, false);
                access::tab(c, on);
                self.areas.push((c, Action::Common(Op::Group(i as u8))));
                bx += bw + 6.;
            }
            top += 40.;
        }
        let area = [x + 12., top, w - 24., (y + h - 98. - top).max(10.)];
        let cols = (((area[2] + FIGURE_SPACE) / (CARD.0 + FIGURE_SPACE)).floor() as usize).max(1);
        let margin = (area[2] - cols as f32 * (CARD.0 + FIGURE_SPACE) + FIGURE_SPACE) / 2.;
        let rows = cards.len().div_ceil(cols) + if exts.is_empty() { 1 } else { 0 };
        let total = rows as f32 * (CARD.1 + FIGURE_SPACE);
        if let Some(Dialog::Templates(g)) = &mut self.common.dialog {
            g.max = total - area[3];
            g.from = g.from.min(g.max.max(0.));
            g.cards = cards.iter().map(|c| c.2).collect();
            (g.cols, g.height) = (cols, area[3]);
        }
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        for (k, (name, sketch, op)) in cards.iter().enumerate() {
            let (f, c) = (k / cols, k % cols);
            let cx = area[0] + margin + c as f32 * (CARD.0 + FIGURE_SPACE);
            let cy = area[1] + 6. + f as f32 * (CARD.1 + FIGURE_SPACE) - from;
            if cy + CARD.1 < area[1] || cy > area[1] + area[3] {
                continue;
            }
            let bbox = [cx, cy, CARD.0, CARD.1];
            let over = inside(bbox, self.mouse.0, self.mouse.1) && inside(area, self.mouse.0, self.mouse.1);
            if over {
                o.push(Command::Rect { x: cx - 4., y: cy - 4., w: CARD.0 + 8., h: CARD.1 + 8., color: t.over });
            }
            if chosen == Some(k) {
                let (x, y, w, h) = (cx - 4., cy - 4., CARD.0 + 8., CARD.1 + 8.);
                o.push(Command::Rect { x, y, w, h, color: t.active_header });
                for [x, y, w, h] in [[x, y, w, 2.], [x, y + h - 2., w, 2.], [x, y, 2., h], [x + w - 2., y, 2., h]] {
                    o.push(Command::Rect { x, y, w, h, color: t.accent });
                }
            }
            let thumbnail = [cx, cy, CARD.0, 156.];
            match sketch {
                Some(b) => draw_sketch(o, *b, thumbnail, &mut self.fonts),
                None => {
                    let e = match op {
                        Op::Own(_) => exts.get(k - cards.iter().filter(|x| x.1.is_some()).count()).cloned().unwrap_or_default(),
                        _ => String::new(),
                    };
                    custom(o, thumbnail, &e, &mut self.fonts);
                }
            }
            self.clipped(o, name, cx + 4., cy + 176., CARD.0 - 8., SIZE, t.text);
            // Only the visible part can be clicked.
            let y0 = bbox[1].max(area[1]);
            let y1 = (bbox[1] + bbox[3]).min(area[1] + area[3]);
            if y1 > y0 {
                access::row([bbox[0], y0, bbox[2], y1 - y0], chosen == Some(k));
                // One that is seen only in part does not show it.
                access::named([bbox[0], y0, bbox[2], y1 - y0], name);
                self.areas.push(([bbox[0], y0, bbox[2], y1 - y0], Action::Common(*op)));
            }
        }
        if exts.is_empty() {
            let yy = area[1] + 6. + cards.len().div_ceil(cols) as f32 * (CARD.1 + FIGURE_SPACE) - from;
            let hint = crate::lang::tr("Aquí saldrán también tus plantillas: guárdalas con Archivo > Guardar como plantilla");
            for (i, l) in self.lines(hint, area[2] - margin - 12., 13., 3).iter().enumerate() {
                self.raw_label(o, l, area[0] + margin, yy + 12. + i as f32 * 17., 13., t.muted, false);
            }
        }
        o.push(Command::EndClip);
        // What new ones start with.
        let now = match self.start_now(group) {
            None => crate::lang::tr("En blanco").to_string(),
            Some(Start::Builtin(i)) => crate::lang::tr(BUILTIN[i].name).to_string(),
            Some(Start::Own(p)) => p.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        };
        let lw = self.label(o, "Los nuevos empiezan con", x + 22., y + h - 71., SIZE, t.text, false);
        self.dropdown(o, &now, x + 34. + lw, y + h - 84., (w - lw - 56.).clamp(60., 300.), Action::Common(Op::MenuStart), t);
        let folder = templates::folder().map(|d| trf!("Tus plantillas: {}", d.display())).unwrap_or_default();
        let yb = y + h - 46.;
        let mut bx = x + w - 20.;
        for (s, a) in [("Cancelar", Op::Close), ("Abrir la carpeta", Op::TemplatesFolder)] {
            bx -= self.width(s, SIZE, false) + 28.;
            self.dialog_button(o, s, bx, yb, false, Action::Common(a), t);
            bx -= 8.;
        }
        self.clipped(o, &folder, x + 22., yb + 15., (bx - x - 30.).max(10.), 12.5, t.muted);
    }
}

// ---------- Thumbnails ----------
// Drawn with a few strokes: they say what each template looks like without opening it.

const PAPER: u32 = 0xFFFFFF;
const BORDER: u32 = 0xC3C8CE;
const LINE: u32 = 0xC4CAD2;
const DARK: u32 = 0x1F3864;
const ACCENT: u32 = 0x2F5496;
const VERY_LIGHT: u32 = 0xDDEBF7;

fn rect(o: &mut Vec<Command>, x: f32, y: f32, w: f32, h: f32, color: u32) {
    o.push(Command::Rect { x, y, w, h, color });
}
/// Lines of text of a paragraph, the last one shorter.
fn paragraph(o: &mut Vec<Command>, x: f32, y: f32, w: f32, n: usize) -> f32 {
    for i in 0..n {
        let width = if i + 1 == n && n > 1 { w * 0.6 } else { w };
        rect(o, x, y + i as f32 * 5., width, 2., LINE);
    }
    y + n as f32 * 5. + 3.
}
fn grid(o: &mut Vec<Command>, x: f32, y: f32, w: f32, rows: usize, cols: &[f32], height: f32, header: u32) {
    rect(o, x, y, w, height, header);
    for f in 0..=rows {
        rect(o, x, y + f as f32 * height, w, 0.7, BORDER);
    }
    let mut cx = x;
    for c in cols {
        rect(o, cx, y, 0.7, rows as f32 * height, BORDER);
        cx += w * c;
    }
    rect(o, x + w - 0.7, y, 0.7, rows as f32 * height, BORDER);
}
fn letters(o: &mut Vec<Command>, f: &mut Fonts, s: &str, x: f32, y: f32, size: f32, color: u32) {
    let c = f.find("Carlito", true, false);
    let shape = f.shape_text(&c, s);
    o.push(Command::Text { x, y, size, color, shape, rotation: 0. });
}
/// A sheet of paper centred in `bbox`; `landscape` for landscape. Returns its box.
fn paper_sheet(o: &mut Vec<Command>, bbox: Rect, landscape: bool, background: u32) -> Rect {
    let (w, h) = if landscape { (bbox[2] - 6., (bbox[2] - 6.) * 0.62) } else { (bbox[3] * 0.72, bbox[3] - 4.) };
    let (x, y) = (bbox[0] + (bbox[2] - w) / 2., bbox[1] + (bbox[3] - h) / 2.);
    o.push(Command::Overlay { x: x + 2., y: y + 2., w, h, color: 0, alpha: 0.12 });
    rect(o, x, y, w, h, background);
    o.extend(render::frame(x, y, w, h, 1., BORDER));
    [x, y, w, h]
}
fn draw_sketch(o: &mut Vec<Command>, b: Sketch, bbox: Rect, f: &mut Fonts) {
    let landscape = matches!(b, Sketch::Expenses | Sketch::Timetable | Sketch::Slides(_));
    let [x, y, w, h] = paper_sheet(o, bbox, landscape, PAPER);
    let (m, an) = (w * 0.1, w * 0.8);
    match b {
        Sketch::Letter => {
            for i in 0..3 {
                rect(o, x + w - m - 38., y + 10. + i as f32 * 5., 38., 2., LINE);
            }
            for i in 0..4 {
                rect(o, x + m, y + 32. + i as f32 * 5., 44., 2., LINE);
            }
            rect(o, x + w - m - 32., y + 56., 32., 2., LINE);
            rect(o, x + m, y + 64., 50., 2.5, DARK);
            let mut yy = y + 74.;
            for n in [3, 4, 3] {
                yy = paragraph(o, x + m, yy, an, n);
            }
            rect(o, x + m, y + h - 14., 30., 2., LINE);
        }
        Sketch::Curriculum => {
            rect(o, x + m, y + 10., an * 0.7, 6., DARK);
            rect(o, x + m, y + 20., an * 0.5, 2.5, 0x7F8790);
            rect(o, x + m, y + 26., an, 1.5, LINE);
            let mut yy = y + 36.;
            for n in [2, 4, 2, 2] {
                rect(o, x + m, yy, 28., 3., DARK);
                rect(o, x + m, yy + 5., an, 0.8, ACCENT);
                yy += 9.;
                for i in 0..n {
                    rect(o, x + m, yy + i as f32 * 5. - 0.5, 2.5, 2.5, ACCENT);
                    rect(o, x + m + 5., yy + i as f32 * 5., an - 5. - (i % 2) as f32 * 14., 2., LINE);
                }
                yy += n as f32 * 5. + 6.;
            }
        }
        Sketch::Report => {
            rect(o, x + m, y + 12., an * 0.75, 6., DARK);
            rect(o, x + m, y + 22., an * 0.5, 2.5, 0x7F8790);
            let mut yy = y + 32.;
            for (k, n) in [2, 2].iter().enumerate() {
                rect(o, x + m, yy, 34., 3., ACCENT);
                yy = paragraph(o, x + m, yy + 6., an, *n);
                if k == 1 {
                    grid(o, x + m, yy, an, 4, &[0.33, 0.33], 5., VERY_LIGHT);
                    yy += 24.;
                }
            }
            rect(o, x + m, yy, 34., 3., ACCENT);
            yy = paragraph(o, x + m, yy + 6., an, 3);
            rect(o, x + m, yy, 34., 3., ACCENT);
            paragraph(o, x + m, yy + 6., an, 2);
        }
        Sketch::Fax => {
            letters(o, f, "FAX", x + m, y + 22., 15., DARK);
            rect(o, x + m, y + 26., an, 1.2, DARK);
            grid(o, x + m, y + 32., an, 6, &[0.3], 6., PAPER);
            rect(o, x + m, y + 72., an, 2., LINE);
            rect(o, x + m, y + 82., 30., 3., ACCENT);
            paragraph(o, x + m, y + 90., an, 5);
        }
        Sketch::Invoice | Sketch::Quote => {
            let t = crate::lang::tr(if b == Sketch::Invoice { "Factura" } else { "Presupuesto" }).to_uppercase();
            letters(o, f, &t, x + m, y + 15., 8., DARK);
            for i in 0..2 {
                rect(o, x + w - m - 26., y + 8. + i as f32 * 6., 26., 3.5, BORDER);
            }
            for i in 0..4 {
                rect(o, x + m, y + 24. + i as f32 * 4.5, 36., 1.8, LINE);
            }
            for i in 0..3 {
                rect(o, x + m, y + 46. + i as f32 * 4.5, 30., 1.8, LINE);
            }
            let cols: &[f32] = if b == Sketch::Invoice { &[0.5, 0.15, 0.17] } else { &[0.42, 0.14, 0.16, 0.12] };
            grid(o, x + m, y + 64., an, 12, cols, 4.8, DARK);
            for i in 0..4 {
                rect(o, x + m + an * 0.6, y + 126. + i as f32 * 4.5, an * 0.4, 3.5, if i == 3 { VERY_LIGHT } else { PAPER });
                o.extend(render::frame(x + m + an * 0.6, y + 126. + i as f32 * 4.5, an * 0.4, 3.5, 0.5, BORDER));
            }
        }
        Sketch::Expenses => {
            rect(o, x + 6., y + 6., w * 0.45, 4., DARK);
            let cols: Vec<f32> = std::iter::once(0.2).chain(std::iter::repeat_n(0.8 / 14., 13)).collect();
            grid(o, x + 6., y + 16., w - 12., 17, &cols, 3.8, DARK);
            rect(o, x + 6.7, y + 16. + 3.8, w - 13.4, 3.1, VERY_LIGHT);
            for k in 14..17 {
                rect(o, x + 6.7, y + 16. + k as f32 * 3.8 + 0.7, w - 13.4, 3.1, VERY_LIGHT);
            }
        }
        Sketch::Timetable => {
            rect(o, x + 6., y + 6., w * 0.4, 4., DARK);
            let cols: Vec<f32> = std::iter::once(0.1).chain(std::iter::repeat_n(0.9 / 7., 7)).collect();
            grid(o, x + 6., y + 16., w - 12., 14, &cols, 4.6, DARK);
            let step = (w - 12.) * 0.9 / 7.;
            for (d, f0, n, color) in [(0, 2, 2, 0xF4B6B6), (2, 2, 2, 0xF4B6B6), (1, 5, 3, 0xC6E0B4), (3, 5, 3, 0xC6E0B4), (4, 1, 2, 0xFFE699), (5, 8, 3, 0xBDD7EE)] {
                rect(o, x + 6. + (w - 12.) * 0.1 + d as f32 * step + 1., y + 16. + f0 as f32 * 4.6 + 1., step - 2., n as f32 * 4.6 - 2., color);
            }
        }
        Sketch::Slides(k) => {
            let d = &presentation::designs::DESIGNS[k as usize % presentation::designs::DESIGNS.len()];
            super::impress::designs::sketch(o, d, &d.cover, [x, y, w, h], f, crate::settings::DEFAULT_FONT);
        }
    }
}
/// The user's template: a sheet with its corner folded and its extension.
fn custom(o: &mut Vec<Command>, bbox: Rect, ext: &str, f: &mut Fonts) {
    let [x, y, w, h] = paper_sheet(o, bbox, false, PAPER);
    let d = 18.;
    o.push(Command::Polygon { points: vec![(x + w - d, y), (x + w, y + d), (x + w - d, y + d)], color: 0xE6E8EB });
    o.push(Command::Rect { x: x + w - d, y: y - 1., w: d + 1., h: 1., color: 0xF0F2F5 });
    for i in 0..6 {
        rect(o, x + w * 0.15, y + 30. + i as f32 * 7., w * if i % 3 == 2 { 0.45 } else { 0.7 }, 2., LINE);
    }
    let c = f.find("Carlito", true, false);
    let shape = f.shape_text(&c, ext);
    let width = shape.width * 13.;
    o.push(Command::Rect { x: x + (w - width) / 2. - 6., y: y + h - 34., w: width + 12., h: 18., color: ACCENT });
    o.push(Command::Text { x: x + (w - width) / 2., y: y + h - 20.5, size: 13., color: 0xFFFFFF, shape, rotation: 0. });
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    #[test]
    fn gallery_and_new_documents() {
        let mut b = Bench::new();
        b.app.open_templates(Some(Kind::Calc));
        b.paint();
        // Outside a component window, a tab for each one.
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Common(Op::Group(2))));
        let invoice = BUILTIN.iter().position(|p| p.sketch == Sketch::Invoice).unwrap() as u8;
        b.action(Action::Common(Op::Builtin(invoice)));
        assert!(b.app.common.dialog.is_none());
        let p = &b.app.tabs[0];
        assert_eq!(p.title, "Factura 1");
        assert!(p.path.as_os_str().is_empty(), "sin título: guardar pregunta dónde");
        assert!(matches!(p.view, View::Sheet(_)) && p.editor.is_some() && !p.is_modified());
        // RustyWriter, from the tab.
        b.app.open_templates(None);
        b.paint();
        b.action(Action::Common(Op::Group(0)));
        let letter_doc = BUILTIN.iter().position(|p| p.sketch == Sketch::Letter).unwrap() as u8;
        b.action(Action::Common(Op::Builtin(letter_doc)));
        assert_eq!(b.app.tabs[1].title, "Carta formal 1");
        assert!(matches!(b.app.tabs[1].view, View::Word(_)));
        // In a component window, only its own.
        b.app.suite.component = Component::Writer;
        b.app.open_templates(Some(Kind::Calc));
        b.paint();
        assert!(!b.app.areas.iter().any(|z| z.1 == Action::Common(Op::Group(1))));
        assert!(!b.app.areas.iter().any(|z| z.1 == Action::Common(Op::Builtin(invoice))));
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Common(Op::Builtin(letter_doc))));
        b.key(Key::Esc, false);
        assert!(b.app.common.dialog.is_none());
    }

    #[test]
    fn a_template_is_chosen_with_the_keyboard() {
        let mut b = Bench::new();
        b.app.open_all_templates();
        b.paint();
        // Along the tabs, down to the cards and among them.
        for k in [Key::Right, Key::Down, Key::Right, Key::Right, Key::Left] {
            b.key(k, false);
            b.paint();
        }
        b.key(Key::Enter, false);
        assert_eq!(b.app.tabs.len(), 1);
        assert!(matches!(b.app.tabs[0].view, View::Sheet(_)));
        // Up from the first row, the tabs again.
        b.app.open_all_templates();
        b.paint();
        for k in [Key::Down, Key::Up] {
            b.key(k, false);
        }
        b.key(Key::Enter, false);
        assert_eq!(b.app.tabs.len(), 1, "nothing chosen, nothing opened");
    }
    #[test]
    fn from_launcher_each_to_its_window() {
        let mut b = Bench::new();
        b.app.suite.component = Component::Writer;
        b.app.open(crate::dispatch::TEMPLATES.into());
        b.paint();
        assert!(b.app.areas.iter().any(|z| z.1 == Action::Common(Op::Group(1))), "con una pestaña por componente");
        // A RustyWriter one stays here.
        let letter_doc = BUILTIN.iter().position(|p| p.sketch == Sketch::Letter).unwrap() as u8;
        b.action(Action::Common(Op::Builtin(letter_doc)));
        assert_eq!(b.app.tabs.len(), 1);
        // A RustyCalc one goes to its window as a template file.
        b.app.open(crate::dispatch::TEMPLATES.into());
        b.paint();
        b.action(Action::Common(Op::Group(1)));
        let invoice = BUILTIN.iter().position(|p| p.sketch == Sketch::Invoice).unwrap() as u8;
        b.action(Action::Common(Op::Builtin(invoice)));
        assert_eq!(b.app.tabs.len(), 1);
        let elapsed = (0..200).find_map(|_| {
            let v = crate::dispatch::FORWARDED.lock().unwrap().iter().find(|(c, v)| *c == Component::Calc && v.iter().any(|r| r.ends_with("Factura.xltx"))).map(|x| x.1[0].clone());
            v.or_else(|| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                None
            })
        });
        let r = elapsed.expect("la factura va a RustyCalc");
        assert!(templates::is_template(&r) && r.is_file());
        std::fs::remove_dir_all(r.parent().unwrap()).ok();
    }

    #[test]
    fn presentations_from_template_and_their_copy() {
        let tmp = testdir::TempDir::new("gallery-recovery");
        let d = tmp.to_path_buf();
        let _ = std::fs::remove_dir_all(&d);
        let mut b = Bench::new();
        b.app.start_recovery_with(crate::recovery::Store::new(d.clone()));
        b.app.open_templates(Some(Kind::Impress));
        let dark = BUILTIN.iter().position(|p| p.sketch == Sketch::Slides(1)).unwrap() as u8;
        b.action(Action::Common(Op::Builtin(dark)));
        let p = &b.app.tabs[0];
        assert_eq!(p.title, "Presentación oscura 1");
        assert!(p.path.as_os_str().is_empty() && !p.is_modified());
        let View::Slides(v) = &p.view else { panic!("no es una presentación editable") };
        assert_eq!(v.num(), 1);
        // A new slide is a change: it gets its recovery copy.
        b.app.key(Key::Char('m'), Mods { ctrl: true, ..Default::default() }, None);
        assert!(b.app.tabs[0].is_modified());
        b.paint();
        b.app.common.recovery.activity = None;
        b.app.recovery_tick();
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(std::time::Duration::from_secs(5));
        let id = b.app.tabs[0].id;
        assert!(d.join(format!("{}-{id}.pptx", b.app.common.recovery.storage.as_ref().unwrap().borrow().key)).exists());
        // Saving asks where, as a .pptx.
        let o = b.app.save(After::Nothing);
        assert!(matches!(&o, Some(WindowCommand::SaveAs { name, .. }) if name == "Presentación oscura 1.pptx"), "{o:?}");
        b.app.finish_recovery(true);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn opening_a_template_creates_a_new_document() {
        let d = testdir::TempDir::new("gallery-template");
        std::fs::create_dir_all(&d).unwrap();
        let (pl, ext) = templates::to_template(templates::builtin(Sketch::Report, &Default::default()), "docx").unwrap();
        let r = d.join(format!("Mi informe.{ext}"));
        std::fs::write(&r, &pl).unwrap();
        let mut b = Bench::new();
        b.app.open(r.clone());
        let p = &b.app.tabs[0];
        assert_eq!(p.title, "Mi informe 1");
        assert!(p.path.as_os_str().is_empty());
        // Saving asks where: the template is never overwritten.
        let o = b.app.save(After::Nothing);
        assert!(matches!(&o, Some(WindowCommand::SaveAs { name, .. }) if name == "Mi informe 1.docx"), "{o:?}");
        assert_eq!(std::fs::read(&r).unwrap(), pl);
        // A broken template says so in its own tab.
        let broken = d.join("rota.xltx");
        std::fs::write(&broken, b"\x01\x02\x03").unwrap();
        b.app.open(broken);
        b.wait();
        assert!(matches!(b.app.tabs[1].view, View::Error(_)));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The right button on one of the user's: a new document of it, or itself to change it.
    #[test]
    fn a_template_of_the_user_is_changed_or_used() {
        let d = testdir::TempDir::new("gallery-own");
        let (pl, ext) = templates::to_template(templates::builtin(Sketch::Letter, &Default::default()), "docx").unwrap();
        let template = d.path().join(format!("Membrete.{ext}"));
        let base = d.path().join("Base.docx");
        std::fs::write(&template, &pl).unwrap();
        std::fs::write(&base, templates::builtin(Sketch::Letter, &Default::default())).unwrap();
        let mut b = Bench::new();
        let show = |b: &mut Bench| {
            b.app.open_templates(Some(Kind::Writer));
            let Some(Dialog::Templates(g)) = &mut b.app.common.dialog else { panic!() };
            g.own_templates = [("Membrete", &template), ("Base", &base)].map(|(n, p)| Own { path: p.clone(), name: n.into(), kind: Kind::Writer }).into();
            b.paint();
        };
        show(&mut b);
        b.app.own_template_menu(0, 300., 300.);
        let bar::List::Options(v) = &b.app.menu.as_ref().unwrap().what else { panic!() };
        assert_eq!(v.len(), 3);
        b.action(Action::Common(Op::EditOwn(0)));
        b.wait();
        assert!(b.app.common.dialog.is_none() && b.app.tabs[0].path == template);
        // A plain document of the folder serves as a base, and is not opened itself.
        show(&mut b);
        b.action(Action::Common(Op::Own(1)));
        let t = b.app.tabs.last().unwrap();
        assert!(t.path.as_os_str().is_empty() && t.title.starts_with("Base"), "{}", t.title);
    }

    #[test]
    fn new_documents_start_with_the_chosen_template() {
        let d = testdir::TempDir::new("gallery-start");
        std::fs::create_dir_all(&d).unwrap();
        let (pl, ext) = templates::to_template(templates::builtin(Sketch::Letter, &Default::default()), "docx").unwrap();
        let r = d.join(format!("Membrete.{ext}"));
        std::fs::write(&r, &pl).unwrap();
        let mut a = crate::settings::Settings::default();
        let blank = |b: &mut Bench, a: &crate::settings::Settings, k| b.app.begin_with(a, k, "Nuevo 1".into(), |app, t| app.add_tab(t, View::Loading));
        let is_blank = |b: &Bench| matches!(b.app.tabs.last().unwrap().view, View::Loading);
        let mut b = Bench::new();
        blank(&mut b, &a, Kind::Writer);
        assert!(is_blank(&b));
        // The user's own: untitled, not modified, and the file stays as it was.
        templates::set_start(&mut a, Kind::Writer, Some(&Start::Own(r.clone()))).unwrap();
        blank(&mut b, &a, Kind::Writer);
        let t = b.app.tabs.last().unwrap();
        assert!(matches!(t.view, View::Word(_)) && t.path.as_os_str().is_empty() && !t.is_modified() && t.title == "Nuevo 1");
        assert_eq!(std::fs::read(&r).unwrap(), pl);
        // Each kind has its own, and a built-in one goes too.
        blank(&mut b, &a, Kind::Calc);
        assert!(is_blank(&b));
        let invoice = BUILTIN.iter().position(|p| p.sketch == Sketch::Invoice).unwrap();
        templates::set_start(&mut a, Kind::Calc, Some(&Start::Builtin(invoice))).unwrap();
        blank(&mut b, &a, Kind::Calc);
        assert!(matches!(b.app.tabs.last().unwrap().view, View::Sheet(_)));
        // Broken, of another kind or gone, it says so and starts blank.
        let other = d.join("Otra.docx");
        std::fs::write(&other, b"no es un zip").unwrap();
        let sheet = d.join("Hoja.xlsx");
        std::fs::write(&sheet, templates::builtin(Sketch::Invoice, &Default::default())).unwrap();
        for bad in [other, sheet, d.join("no está.dotx"), d.to_path_buf()] {
            templates::set_start(&mut a, Kind::Writer, Some(&Start::Own(bad.clone()))).unwrap();
            blank(&mut b, &a, Kind::Writer);
            assert!(is_blank(&b) && b.app.tabs.last().unwrap().note.is_some(), "{bad:?}");
        }
        // What the settings would change on the way is not kept.
        let before = a.clone();
        assert!(templates::set_start(&mut a, Kind::Writer, Some(&Start::Own(d.join("a\nb.dotx")))).is_err() && a == before);
        templates::set_start(&mut a, Kind::Writer, None).unwrap();
        assert_eq!(templates::start(&a, Kind::Writer), None);
        std::fs::remove_dir_all(&d).ok();
    }
    #[test]
    fn what_new_ones_start_with_is_chosen_in_the_gallery() {
        let mut b = Bench::new();
        b.app.open_templates(Some(Kind::Calc));
        b.paint();
        for _ in 0..20 {
            b.key(Key::Tab, false);
            if b.app.ring_has(Action::Common(Op::MenuStart)) {
                break;
            }
        }
        b.key(Key::Char(' '), false);
        let m = b.app.menu.clone().expect("the list");
        let bar::List::Options(v) = &m.what else { panic!() };
        assert_eq!(v[0].text, format!("✓ {}", crate::lang::tr("En blanco")));
        assert!(v.len() >= 5);
        b.key(Key::Esc, false);
        assert!(b.app.menu.is_none() && b.app.common.dialog.is_some());
    }
}
