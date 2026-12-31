//! RustyOffice window without files: new document, open, and recent files.
//! Whatever is chosen opens in its component and the launcher closes.
use crate::support;
use crate::component::{Component, EDITORS};
use crate::ui::{Cursor, EventSender, Event, Mods, WindowCommand, Key};
use crate::recent::{self, Recent};
use crate::dispatch;
use crate::{inside, Rect, Theme};
use render::{Fonts, Canvas, Command, Painter};
use std::path::PathBuf;

mod news;

const PANEL: f32 = 248.;
const ROW_H: f32 = 52.;
const LIST_TOP: f32 = 58.;
const SIZE: f32 = 14.;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    New(Component),
    Templates,
    Open,
    Row(usize),
    Remove(usize),
    Pin(usize),
    /// The donate link at the bottom of the panel.
    Donate,
    Warning(support::Piece),
    /// About new versions.
    News(news::Press),
}

pub struct Launcher {
    fonts: Fonts,
    painter: Painter,
    dark: bool,
    /// The pinned ones first.
    list: Vec<Recent>,
    /// How many of them are pinned.
    pinned: usize,
    /// What was typed to look for one, and the places in `list` of those that have it: the rows.
    query: String,
    rows: Vec<usize>,
    /// Whether each one is still in place; empty while it is being checked.
    exists: Vec<bool>,
    areas: Vec<(Rect, Button)>,
    mouse: (f32, f32),
    selected: Option<usize>,
    /// Button of the panel the keyboard is on (Tab).
    focus: Option<Button>,
    /// Scroll offset of the list, in pixels.
    down: f32,
    /// Visible height of the list in the last draw.
    list_height: f32,
    note: Option<String>,
    dropping: bool,
    /// What is handed over as soon as the activation token arrives.
    pending: Vec<(Component, Vec<PathBuf>)>,
    /// Donate link; `None` hides it.
    donate: Option<&'static str>,
    /// The donate banner of this session, at the bottom.
    warning: bool,
    news: news::News,
    sender: EventSender,
}

impl Launcher {
    pub fn new(sender: EventSender, dark: bool) -> Launcher {
        Launcher::with_list(sender, dark, recent::read(), recent::pinned())
    }
    fn with_list(sender: EventSender, dark: bool, mut list: Vec<Recent>, pins: Vec<PathBuf>) -> Launcher {
        // They stay however many others have been opened since.
        let pinned = pins.len();
        let first: Vec<Recent> = pins.into_iter().map(|path| list.iter().position(|r| r.path == path).map(|i| list.remove(i)).unwrap_or(Recent { path, when_text: 0 })).collect();
        list.splice(0..0, first);
        // Checking whether they exist can take a while (network drives): in another thread.
        let paths: Vec<PathBuf> = list.iter().map(|r| r.path.clone()).collect();
        let em = sender.clone();
        std::thread::spawn(move || em(Event::Exist(paths.iter().map(|r| r.is_file()).collect())));
        Launcher {
            fonts: Fonts::default(),
            painter: Painter::default(),
            dark,
            rows: (0..list.len()).collect(),
            list,
            pinned,
            query: String::new(),
            exists: vec![],
            areas: vec![],
            mouse: (-1., -1.),
            selected: None,
            focus: None,
            down: 0.,
            list_height: 0.,
            note: None,
            dropping: false,
            pending: vec![],
            donate: support::link(support::DONATE_URL),
            warning: support::banner_at_start(),
            news: news::News::at_start(),
            sender,
        }
    }
    fn theme(&self) -> &'static Theme {
        crate::ui::theme_for(self.dark)
    }
    fn exists(&self, i: usize) -> bool {
        self.exists.get(i).copied().unwrap_or(true)
    }

    // ---------- Actions ----------

    /// Opens the files in their components.
    fn distribute(&mut self, v: Vec<PathBuf>) -> Option<WindowCommand> {
        self.deliver(dispatch::group(v, Component::Writer))
    }
    /// First a token is requested, so that the window receiving this comes to the front.
    fn deliver(&mut self, g: Vec<(Component, Vec<PathBuf>)>) -> Option<WindowCommand> {
        if g.is_empty() {
            return None;
        }
        self.pending = g;
        Some(WindowCommand::ActivationToken)
    }
    fn make(&mut self, b: Button) -> Option<WindowCommand> {
        self.note = None;
        match b {
            Button::New(c) if !c.token().creates => {
                self.note = Some(trf!("{} todavía no sabe crear documentos nuevos", c.name()));
                None
            }
            Button::New(c) => self.deliver(vec![(c, vec![dispatch::NEW_DOC.into()])]),
            Button::Open => Some(WindowCommand::Dialog),
            // The gallery has a tab per component: it opens in a RustyWriter window.
            Button::Templates => self.deliver(vec![(Component::Writer, vec![dispatch::TEMPLATES.into()])]),
            Button::Donate => self.donate.map(|u| WindowCommand::OpenExternal(u.into())),
            Button::News(p) => self.press_news(p),
            Button::Warning(p) => {
                self.warning = false;
                match p {
                    support::Piece::Donate => return self.donate.map(|u| WindowCommand::OpenExternal(u.into())),
                    support::Piece::DontShow => support::dont_show_again(),
                    support::Piece::Close => {}
                }
                None
            }
            Button::Row(i) => {
                self.selected = Some(i);
                let i = *self.rows.get(i)?;
                let r = self.list.get(i)?.path.clone();
                if !r.is_file() {
                    if let Some(e) = self.exists.get_mut(i) {
                        *e = false;
                    }
                    self.note = Some(crate::lang::tr("Ese archivo ya no está en su sitio: quítalo de la lista con ×").into());
                    return None;
                }
                self.distribute(vec![r])
            }
            Button::Remove(i) => {
                let i = *self.rows.get(i)?;
                let r = self.list.remove(i);
                if i < self.exists.len() {
                    self.exists.remove(i);
                }
                let pinned = i < self.pinned;
                self.pinned -= pinned as usize;
                self.look();
                std::thread::spawn(move || {
                    recent::remove(&r.path);
                    if pinned {
                        recent::pin(&r.path, false);
                    }
                });
                None
            }
            Button::Pin(i) => {
                let i = *self.rows.get(i)?;
                let on = i >= self.pinned;
                if on && self.pinned >= recent::MAX_PINNED {
                    return None;
                }
                // Last of the pinned ones, or first of the others.
                let to = if on { self.pinned } else { self.pinned - 1 };
                let r = self.list.remove(i);
                let path = r.path.clone();
                self.list.insert(to, r);
                if i < self.exists.len() {
                    let e = self.exists.remove(i);
                    self.exists.insert(to, e);
                }
                self.pinned = if on { self.pinned + 1 } else { self.pinned - 1 };
                self.look();
                self.selected = self.rows.iter().position(|k| *k == to);
                std::thread::spawn(move || recent::pin(&path, on));
                None
            }
        }
    }
    /// The rows: those with all the words that have been typed, in the name or in the folder.
    fn look(&mut self) {
        let words: Vec<String> = self.query.split_whitespace().map(crate::ui::fold).collect();
        self.rows = (0..self.list.len())
            .filter(|&i| {
                let r = &self.list[i];
                let s = crate::ui::fold(&format!("{} {}", r.path.file_name().unwrap_or_default().to_string_lossy(), recent::folder(&r.path)));
                words.iter().all(|w| s.contains(w.as_str()))
            })
            .collect();
        self.selected = self.selected.filter(|_| !self.rows.is_empty()).map(|e| e.min(self.rows.len() - 1));
        self.clamp_scroll();
    }
    /// Looks for something else.
    fn ask(&mut self, change: impl FnOnce(&mut String)) {
        change(&mut self.query);
        (self.note, self.focus, self.down) = (None, None, 0.);
        self.look();
        // Enter opens the first.
        self.selected = (!self.query.trim().is_empty() && !self.rows.is_empty()).then_some(0);
    }
    fn area(&self, x: f32, y: f32) -> Option<Button> {
        self.areas.iter().rev().find(|z| inside(z.0, x, y)).map(|z| z.1)
    }
    /// Scrolls the selected one into view.
    fn into_view(&mut self) {
        if let Some(i) = self.selected {
            let y = i as f32 * ROW_H;
            self.down = self.down.min(y).max(y + ROW_H - self.list_height);
            self.clamp_scroll();
        }
    }
    fn clamp_scroll(&mut self) {
        let max = (self.rows.len() as f32 * ROW_H - self.list_height).max(0.);
        self.down = self.down.clamp(0., max);
    }

    // ---------- Drawing ----------

    /// Interface string, in the interface language.
    #[allow(clippy::too_many_arguments)]
    fn label(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, size: f32, color: u32, bold: bool) -> f32 {
        self.raw_label(o, crate::lang::tr(s), x, y, size, color, bold)
    }
    /// File names, folders and dates: drawn as they are.
    #[allow(clippy::too_many_arguments)]
    fn raw_label(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, size: f32, color: u32, bold: bool) -> f32 {
        let c = self.fonts.find("Carlito", bold, false);
        let shape = self.fonts.shape_text(&c, s);
        let w = shape.width * size;
        crate::ui::access::text(s, x, y, w, size, self.areas.len());
        #[cfg(test)]
        crate::ui::sweep::text(s, x, y, w, size, self.areas.len());
        o.push(Command::Text { x, y: y + c.x_height * size * 0.62, size, color, shape, rotation: 0. });
        w
    }
    fn width(&mut self, s: &str, size: f32) -> f32 {
        let c = self.fonts.find("Carlito", false, false);
        self.fonts.width(&c, crate::lang::tr(s)) * size
    }
    /// Text no wider than `w`, cut with an ellipsis. Never translated: names and paths.
    #[allow(clippy::too_many_arguments)]
    fn clipped(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, w: f32, size: f32, color: u32, bold: bool) {
        let s: String = s.chars().take(300).map(|c| if c.is_control() { ' ' } else { c }).collect();
        let c = self.fonts.find("Carlito", bold, false);
        let f = self.fonts.shape_text(&c, &s);
        if f.width * size <= w {
            self.raw_label(o, &s, x, y, size, color, bold);
            return;
        }
        let mut b = f.byte_at(((w - size * 0.8) / size).max(0.)).min(s.len());
        while !s.is_char_boundary(b) {
            b -= 1;
        }
        let s = format!("{}…", s[..b].trim_end());
        self.raw_label(o, &s, x, y, size, color, bold);
    }

    /// A file name no wider than `w`: what does not fit is left out of the middle, since long names
    /// often differ only at their end.
    #[allow(clippy::too_many_arguments)]
    fn clipped_name(&mut self, o: &mut Vec<Command>, s: &str, x: f32, y: f32, w: f32, size: f32, color: u32) {
        let c = self.fonts.find("Carlito", false, false);
        let f = self.fonts.shape_text(&c, s);
        let room = w / size - 0.8;
        if f.width * size <= w || room < 4. || s.chars().count() > 300 || s.chars().any(char::is_control) {
            return self.clipped(o, s, x, y, w, size, color, false);
        }
        let (mut a, mut b) = (f.byte_at(room * 0.55).min(s.len()), f.byte_at(f.width - room * 0.45).min(s.len()));
        while !s.is_char_boundary(a) {
            a -= 1;
        }
        while !s.is_char_boundary(b) {
            b += 1;
        }
        let s = format!("{}…{}", s[..a].trim_end(), s[b.max(a)..].trim_start());
        self.clipped(o, &s, x, y, w, size, color, false);
    }

    fn panel(&mut self, o: &mut Vec<Command>, ah: f32, t: &Theme) {
        o.push(Command::Rect { x: 0., y: 0., w: PANEL, h: ah, color: t.bar });
        o.push(Command::Rect { x: PANEL - 1., y: 0., w: 1., h: ah, color: t.line });
        icon(o, Component::Office, 22., 18., 30.);
        self.label(o, Component::Office.name(), 62., 33., 22., t.text, true);
        let mut y = 74.;
        let buttons: Vec<(Button, &str, &str)> = EDITORS.iter().map(|c| (Button::New(*c), c.token().new, "")).chain([(Button::Templates, "Desde plantilla…", ""), (Button::Open, "Abrir…", "Ctrl+O")]).collect();
        for (b, s, shortcut) in buttons {
            if b == Button::Open {
                o.push(Command::Rect { x: 20., y: y + 6., w: PANEL - 40., h: 1., color: t.line });
                y += 13.;
            }
            let c = [12., y, PANEL - 24., 42.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            if self.focus == Some(b) {
                o.extend(render::frame(c[0], c[1], c[2], c[3], 2., t.accent));
            }
            match b {
                Button::New(k) => icon(o, k, 22., y + 9., 24.),
                Button::Templates => icon(o, Component::Office, 22., y + 9., 24.),
                _ => folder(o, 22., y + 9., 24., t.muted),
            }
            let disabled = matches!(b, Button::New(k) if !k.token().creates);
            self.label(o, s, 58., y + 21., 15., if disabled { t.muted } else { t.text }, false);
            if !shortcut.is_empty() {
                let shortcut = crate::lang::shortcut(shortcut);
                let w = self.width(&shortcut, 12.5);
                self.label(o, &shortcut, PANEL - 24. - w, y + 21., 12.5, t.muted, false);
            }
            self.areas.push((c, b));
            y += 44.;
        }
        self.footer(o, ah, t);
    }
    /// Version and, if there is one, the donate link: small, at the bottom, never in the way.
    fn footer(&mut self, o: &mut Vec<Command>, ah: f32, t: &Theme) {
        let y = ah - 22.;
        // Not over the buttons, in a low window.
        if self.areas.iter().any(|z| z.0[1] + z.0[3] > y - 11.) {
            return;
        }
        let v = trf!("Versión {}", support::VERSION);
        // It looks for a newer one.
        let c = [18., y - 11., self.width(&v, 12.5) + 8., 22.];
        let look = Button::News(news::Press::Look);
        let color = if inside(c, self.mouse.0, self.mouse.1) || self.focus == Some(look) { t.accent } else { t.muted };
        let w = self.label(o, &v, 22., y, 12.5, color, false);
        if color == t.accent {
            o.push(Command::Rect { x: 22., y: y + 7., w, h: 1., color });
        }
        self.areas.push((c, look));
        let Some(_) = self.donate else { return };
        let w = self.width(support::LABEL, 12.5);
        let x = PANEL - 22. - w;
        let c = [x - 4., y - 11., w + 8., 22.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        let color = if over { t.accent } else { t.muted };
        self.label(o, support::LABEL, x, y, 12.5, color, false);
        if over {
            o.push(Command::Rect { x, y: y + 7., w, h: 1., color });
        }
        self.areas.push((c, Button::Donate));
    }

    /// What is typed looks for a document: there is nowhere else to write here.
    fn search_box(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        let title = self.width("Recientes", 17.) * 1.1;
        let w = (aw - PANEL - 24. - title - 40.).min(230.);
        if w < 80. {
            return;
        }
        let (x, y) = (aw - 20. - w, 18.);
        o.push(Command::Rect { x, y, w, h: 28., color: t.field });
        o.extend(render::frame(x, y, w, 28., 1., if self.query.is_empty() { t.line } else { t.accent }));
        if self.query.is_empty() {
            self.label(o, "Escribe para buscar", x + 9., y + 14., 13., t.muted, false);
            return;
        }
        // The end of what is written, where the next letter goes.
        let face = self.fonts.find("Carlito", false, false);
        let mut s = self.query.as_str();
        while self.fonts.width(&face, s) * SIZE > w - 20. {
            let mut c = s.chars();
            c.next();
            s = c.as_str();
        }
        let s = s.to_string();
        let a = self.raw_label(o, &s, x + 9., y + 14., SIZE, t.text, false);
        o.push(Command::Rect { x: x + 10. + a, y: y + 6., w: 1.2, h: 16., color: t.text });
    }
    fn list(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let x0 = PANEL;
        let w = aw - x0;
        o.push(Command::Rect { x: x0, y: 0., w, h: ah, color: t.field });
        self.label(o, "Recientes", x0 + 24., 32., 17., t.text, true);
        let footer = if self.note.is_some() { 34. } else { 0. };
        self.list_height = (ah - LIST_TOP - footer).max(0.);
        self.clamp_scroll();
        if !self.list.is_empty() {
            self.search_box(o, aw, t);
        }
        if self.rows.is_empty() {
            let s = if self.list.is_empty() { "Aquí saldrán los documentos que abras" } else { "Ningún documento reciente se llama así" };
            // In several lines if it does not fit, in the narrowest window.
            let mut lines = vec![String::new()];
            for word in crate::lang::tr(s).split_whitespace() {
                let last = lines.last_mut().unwrap();
                let longer = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
                if !last.is_empty() && self.width(&longer, 15.) > w - 24. {
                    lines.push(word.to_string());
                } else {
                    *last = longer;
                }
            }
            let y = LIST_TOP + self.list_height / 2. - 10. - (lines.len() - 1) as f32 * 11.;
            for (i, line) in lines.iter().enumerate() {
                let a = self.width(line, 15.);
                self.label(o, line, x0 + (w - a) / 2., y + i as f32 * 22., 15., t.muted, false);
            }
            return;
        }
        o.push(Command::Clip { x: x0, y: LIST_TOP, w, h: self.list_height });
        let first_line = (self.down / ROW_H) as usize;
        let how_many = (self.list_height / ROW_H).ceil() as usize + 1;
        for i in first_line..(first_line + how_many).min(self.rows.len()) {
            let y = LIST_TOP + i as f32 * ROW_H - self.down;
            let c = [x0 + 8., y, w - 16., ROW_H - 2.];
            let over = inside(c, self.mouse.0, self.mouse.1) && self.mouse.1 >= LIST_TOP && self.mouse.1 < LIST_TOP + self.list_height;
            if self.selected == Some(i) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.active_header });
            } else if over {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            let k = self.rows[i];
            let r = self.list[k].clone();
            let (present, pinned) = (self.exists(k), k < self.pinned);
            let k = Component::from_extension(&r.path);
            match k {
                Some(k) => icon(o, k, x0 + 22., y + 12., 26.),
                None => folder(o, x0 + 22., y + 12., 26., t.muted),
            }
            if !present {
                // Dimmed: the icon sits behind a veil of the background colour.
                o.push(Command::Overlay { x: x0 + 20., y: y + 10., w: 30., h: 30., color: t.field, alpha: 0.6 });
            }
            let date = if r.when_text == 0 { String::new() } else { recent::local_date(r.when_text) };
            let face = self.fonts.find("Carlito", false, false);
            let wf = self.fonts.width(&face, &date) * 12.5;
            let edge = x0 + w - 20.;
            let right_side = edge - 28.;
            let name = r.path.file_name().map_or_else(|| r.path.display().to_string(), |n| n.to_string_lossy().into_owned());
            let stub = (right_side - wf - 16. - (x0 + 62.)).max(10.);
            self.clipped_name(o, &name, x0 + 62., y + 18., stub, 15., if present { t.text } else { t.muted });
            let place = if present { recent::folder(&r.path) } else { trf!("No está · {}", recent::folder(&r.path)) };
            self.clipped_name(o, &place, x0 + 62., y + 36., stub, 12.5, t.muted);
            if over || self.selected == Some(i) {
                // To remove it from the list.
                let q = [right_side - 24., y + (ROW_H - 2.) / 2. - 12., 24., 24.];
                if inside(q, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
                }
                cross(o, q[0] + 12., q[1] + 12., 4.5, t.text);
                self.areas.push((c, Button::Row(i)));
                self.areas.push((q, Button::Remove(i)));
            } else {
                self.raw_label(o, &date, right_side - wf, y + 26., 12.5, t.muted, false);
                self.areas.push((c, Button::Row(i)));
            }
            if pinned || over || self.selected == Some(i) {
                let q = [edge - 24., y + (ROW_H - 2.) / 2. - 12., 24., 24.];
                if inside(q, self.mouse.0, self.mouse.1) {
                    o.push(Command::Rect { x: q[0], y: q[1], w: q[2], h: q[3], color: t.line });
                }
                pin(o, q[0] + 12., q[1] + 11., if pinned { t.accent } else { t.muted });
                self.areas.push((q, Button::Pin(i)));
            }
        }
        o.push(Command::EndClip);
        // What sticks out of the list cannot be clicked.
        let end = LIST_TOP + self.list_height;
        self.areas.retain_mut(|(c, b)| {
            if matches!(b, Button::Row(_) | Button::Remove(_) | Button::Pin(_)) {
                let low = (c[1] + c[3]).min(end);
                c[1] = c[1].max(LIST_TOP);
                c[3] = low - c[1];
            }
            c[3] > 0.
        });
        let total = self.rows.len() as f32 * ROW_H;
        if total > self.list_height {
            let g = (self.list_height / total * self.list_height).max(24.);
            let p = self.down / (total - self.list_height) * (self.list_height - g);
            o.push(Command::Rect { x: aw - 7., y: LIST_TOP + p, w: 4., h: g, color: t.handle });
        }
    }
}

/// Component icon, like the ones in `install/`: `s` is the side.
fn icon(o: &mut Vec<Command>, c: Component, x: f32, y: f32, s: f32) {
    let k = s / 128.;
    let r = |o: &mut Vec<Command>, a: f32, b: f32, w: f32, h: f32, color: u32| o.push(Command::Polygon { points: rounded(x + a * k, y + b * k, w * k, h * k, 9. * k), color });
    let rule = |o: &mut Vec<Command>, a: f32, b: f32, w: f32, h: f32, color: u32| o.push(Command::Rect { x: x + a * k, y: y + b * k, w: w * k, h: h * k, color });
    let token = c.token();
    match c {
        Component::Writer => {
            r(o, 22., 8., 84., 112., token.color);
            for (i, l) in [52., 52., 52., 32.].iter().enumerate() {
                rule(o, 38., 34. + i as f32 * 18., *l, 8., 0xFFFFFF);
            }
        }
        Component::Calc => {
            r(o, 10., 14., 108., 100., token.color);
            for b in [41., 66., 91.] {
                rule(o, 10., b, 108., 6., 0xFFFFFF);
            }
            for a in [43., 79.] {
                rule(o, a, 14., 6., 100., 0xFFFFFF);
            }
        }
        Component::Impress => {
            r(o, 8., 20., 112., 76., token.color);
            o.push(Command::Polygon { points: vec![(x + 52. * k, y + 40. * k), (x + 52. * k, y + 76. * k), (x + 82. * k, y + 58. * k)], color: 0xFFFFFF });
            rule(o, 60., 96., 8., 16., token.color);
            r(o, 40., 110., 48., 8., token.color);
        }
        Component::Draw => {
            r(o, 10., 10., 108., 108., token.color);
            o.push(Command::Polygon { points: rounded(x + 26. * k, y + 26. * k, 44. * k, 44. * k, 22. * k), color: 0xFFFFFF });
            o.push(Command::Polygon { points: vec![(x + 82. * k, y + 50. * k), (x + 106. * k, y + 94. * k), (x + 58. * k, y + 94. * k)], color: 0xFFFFFF });
            rule(o, 24., 92., 40., 8., 0xFFFFFF);
        }
        Component::Office => {
            r(o, 48., 4., 70., 88., Component::Impress.token().color);
            r(o, 32., 16., 72., 92., Component::Calc.token().color);
            r(o, 14., 28., 72., 94., Component::Writer.token().color);
            for (i, l) in [44., 44., 44., 28.].iter().enumerate() {
                rule(o, 28., 49. + i as f32 * 14., *l, 6., 0xFFFFFF);
            }
        }
    }
    // Only on the big one: on the small ones in the list it would be noise.
    if s >= 30. {
        gear(o, x, y, k);
    }
}
/// The rusty gear of the icons, in the corner; `k` is the scale relative to 128.
fn gear(o: &mut Vec<Command>, x: f32, y: f32, k: f32) {
    let (cx, cy) = (x + 106. * k, y + 106. * k);
    let circle = |r: f32| rounded(cx - r * k, cy - r * k, 2. * r * k, 2. * r * k, r * k);
    o.push(Command::Polygon { points: circle(21.), color: 0xFFFFFF });
    // Eight teeth: each one, two points outside and two inside.
    let points = (0..32)
        .map(|i| {
            let a = (i as f32 * 11.25 + 5.6).to_radians();
            let r = if (i / 2) % 2 == 0 { 19. } else { 12. };
            (cx + r * k * a.cos(), cy + r * k * a.sin())
        })
        .collect();
    o.push(Command::Polygon { points, color: 0xB7410E });
    o.push(Command::Polygon { points: circle(4.5), color: 0xFFFFFF });
}
/// Simple folder for «Abrir» and for whatever belongs to no component.
fn folder(o: &mut Vec<Command>, x: f32, y: f32, s: f32, color: u32) {
    let k = s / 24.;
    o.push(Command::Polygon { points: vec![(x + 2. * k, y + 5. * k), (x + 9. * k, y + 5. * k), (x + 11. * k, y + 7. * k), (x + 22. * k, y + 7. * k), (x + 22. * k, y + 20. * k), (x + 2. * k, y + 20. * k)], color });
}
/// The pin of the lists of documents, around its middle.
pub(crate) fn pin(o: &mut Vec<Command>, x: f32, y: f32, color: u32) {
    o.push(Command::Polygon { points: vec![(x - 4., y - 7.), (x + 4., y - 7.), (x + 3., y), (x + 6., y + 2.5), (x - 6., y + 2.5), (x - 3., y)], color });
    o.push(Command::Rect { x: x - 0.7, y: y + 2.5, w: 1.4, h: 6.5, color });
}
fn cross(o: &mut Vec<Command>, x: f32, y: f32, r: f32, color: u32) {
    for s in [1., -1.] {
        o.push(Command::Line { x0: x - r, y0: y - r * s, x1: x + r, y1: y + r * s, thickness: 1.4, color, dash: render::Dash::Solid });
    }
}
/// Rounded rectangle as a polygon.
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<(f32, f32)> {
    let r = r.min(w / 2.).min(h / 2.);
    let mut v = Vec::with_capacity(24);
    for (cx, cy, a0) in [(x + w - r, y + r, -90f32), (x + w - r, y + h - r, 0.), (x + r, y + h - r, 90.), (x + r, y + r, 180.)] {
        for i in 0..=5 {
            let a = (a0 + i as f32 * 18.).to_radians();
            v.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    v
}

impl crate::window::Screen for Launcher {
    fn id(&self) -> &'static str {
        Component::Office.id()
    }
    fn size(&self) -> ((f64, f64), (f64, f64)) {
        ((760., 480.), (560., 440.))
    }
    fn paint(&mut self, px: &mut [u32], w: usize, h: usize, e: f32) {
        let t = self.theme();
        let (aw, ah) = (w as f32 / e, h as f32 / e);
        self.areas.clear();
        crate::ui::access::begin(aw, ah, e);
        let mut o = vec![];
        // The banner takes the bottom: the rest is laid out as in a shorter window.
        let end = ah;
        let news = self.news_height(aw, ah);
        let warning = if news == 0. && self.warning && self.donate.is_some() { support::height(&mut self.fonts, &support::DONATIONS, aw) } else { 0. };
        let ah = ah - warning - news;
        self.panel(&mut o, ah, t);
        self.list(&mut o, aw, ah, t);
        if warning > 0. {
            let z = support::paint(&mut o, &mut self.fonts, &support::DONATIONS, 0., ah, aw, self.mouse, t);
            self.areas.extend(z.into_iter().map(|(c, p)| (c, Button::Warning(p))));
        }
        if news > 0. {
            self.paint_news(&mut o, ah, aw, end, t);
        }
        if let Some(n) = self.note.clone() {
            o.push(Command::Rect { x: PANEL, y: ah - 34., w: aw - PANEL, h: 34., color: t.warning });
            self.clipped(&mut o, &crate::lang::sentence(&n), PANEL + 20., ah - 17., aw - PANEL - 40., SIZE, t.text, false);
        }
        if self.dropping {
            o.push(Command::Overlay { x: 0., y: 0., w: aw, h: ah, color: t.accent, alpha: 0.25 });
            o.extend(render::frame(0., 0., aw, ah, 3., t.accent));
            let s = "Suelta para abrir";
            let a = self.width(s, 20.);
            self.label(&mut o, s, (aw - a) / 2., ah / 2., 20., t.text, false);
        }
        let mut l = Canvas::new(px, w, h);
        l.rect(0., 0., w as f32, h as f32, t.background);
        #[cfg(test)]
        crate::ui::sweep::painted(&o);
        self.painter.paint(&mut l, &o, e, 0., 0.);
    }
    fn partial(&self) -> bool {
        false
    }
    fn title(&self) -> String {
        Component::Office.name().into()
    }
    fn length(&self) -> Option<bool> {
        Some(true)
    }
    fn handle_event(&mut self, e: Event) -> Option<WindowCommand> {
        match e {
            Event::Open(v) | Event::Dropped(v, _) => {
                self.dropping = false;
                return self.distribute(v);
            }
            Event::Exist(v) if v.len() == self.list.len() => {
                self.exists = v;
                self.look_for_versions();
            }
            Event::Versions(a) => self.versions_event(*a),
            Event::Updating(s) => self.updating_event(s),
            Event::Dark(o) => self.dark = o,
            Event::Dragging(b) => self.dropping = b,
            _ => {}
        }
        None
    }
    fn check(&mut self) {}
    fn access_tree(&mut self) -> accesskit::TreeUpdate {
        let names: Vec<(Rect, String)> = self
            .areas
            .iter()
            .map(|(c, b)| (*c, match b {
                Button::Remove(_) => crate::lang::tr("Quitar de la lista").to_string(),
                Button::Pin(i) if self.rows.get(*i).is_some_and(|k| *k < self.pinned) => crate::lang::tr("Quitar de los fijados").to_string(),
                Button::Pin(_) => crate::lang::tr("Fijar en la lista").to_string(),
                // Of the last one in view its name may be cut.
                Button::Row(i) => self.rows.get(*i).and_then(|k| self.list.get(*k)).and_then(|r| r.path.file_name()).map_or(String::new(), |n| n.to_string_lossy().into_owned()),
                Button::Templates => crate::lang::tr("Plantillas").to_string(),
                Button::News(news::Press::Look) => trf!("Versión {}: buscar actualizaciones", support::VERSION),
                Button::Warning(support::Piece::Close) | Button::News(news::Press::Answer(support::Piece::Close)) => crate::lang::tr("Cerrar").to_string(),
                _ => String::new(),
            }))
            .collect();
        let on = self.focus.or(self.selected.map(Button::Row));
        let focus = on.and_then(|b| self.areas.iter().position(|z| z.1 == b));
        crate::ui::access::simple_tree(&self.title(), &names, focus)
    }
    fn access_action(&mut self, r: accesskit::ActionRequest) -> Option<WindowCommand> {
        let (x, y) = crate::ui::access::simple_target(&r)?;
        self.press(x, y, Mods::default(), 1)
    }
    fn move_to(&mut self, x: f32, y: f32) -> (bool, Cursor) {
        let before = self.area(self.mouse.0, self.mouse.1);
        let was_inside = self.mouse.0 >= PANEL;
        self.mouse = (x, y);
        let now = self.area(x, y);
        let cursor = if now.is_some() { Cursor::Hand } else { Cursor::Arrow };
        // When changing row the × appears or goes away, even when staying in the same zone.
        (before != now || was_inside != (x >= PANEL), cursor)
    }
    fn press(&mut self, x: f32, y: f32, _: Mods, _: u32) -> Option<WindowCommand> {
        self.mouse = (x, y);
        let b = self.area(x, y)?;
        self.make(b)
    }
    fn release(&mut self, _: f32, _: f32) -> Option<WindowCommand> {
        None
    }
    fn press_middle(&mut self, _: f32, _: f32) {}
    fn right_click(&mut self, _: f32, _: f32) {}
    fn wheel(&mut self, _: f64, dy: f64, _: Mods) {
        self.down += dy as f32;
        self.clamp_scroll();
    }
    fn key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let n = self.rows.len();
        let page = ((self.list_height / ROW_H) as usize).max(1);
        let move_to = |e: Option<usize>, d: isize| -> Option<usize> {
            (n > 0).then(|| e.map_or(if d > 0 { 0 } else { n - 1 }, |e| (e as isize + d).clamp(0, n as isize - 1) as usize))
        };
        match k {
            // Through the buttons of the panel and then the list, and around.
            Key::Tab => {
                let ring: Vec<Option<Button>> = self.areas.iter().map(|z| z.1).filter(|b| matches!(b, Button::New(_) | Button::Templates | Button::Open | Button::Donate | Button::News(_))).map(Some).chain((n > 0).then_some(None)).collect();
                let now = if self.focus.is_none() && self.selected.is_none() { None } else { ring.iter().position(|b| *b == self.focus) };
                let k = ring.len();
                if k == 0 {
                    return None;
                }
                let next = match now {
                    Some(i) => (i + if m.shift { k - 1 } else { 1 }) % k,
                    None if m.shift => k - 1,
                    None => 0,
                };
                self.focus = ring[next];
                self.selected = if self.focus.is_none() { Some(0) } else { None };
                if self.focus.is_none() {
                    self.into_view();
                }
                return None;
            }
            Key::Enter | Key::Char(' ') if self.focus.is_some() => return self.focus.and_then(|b| self.make(b)),
            Key::Down | Key::Up | Key::PageDown | Key::PageUp | Key::Home | Key::End => self.focus = None,
            _ => {}
        }
        match k {
            Key::Char('o') if m.ctrl => return Some(WindowCommand::Dialog),
            Key::Char('q' | 'w') if m.ctrl => return Some(WindowCommand::Quit),
            Key::Char('v') if m.ctrl && !self.list.is_empty() => return Some(WindowCommand::Paste),
            Key::Esc | Key::Backspace if !self.query.is_empty() => {
                let all = k == Key::Esc || m.ctrl;
                self.ask(|s| s.truncate(s.char_indices().last().filter(|_| !all).map_or(0, |c| c.0)));
                return None;
            }
            Key::Esc => return Some(WindowCommand::Quit),
            Key::Down => self.selected = move_to(self.selected, 1),
            Key::Up => self.selected = move_to(self.selected, -1),
            Key::PageDown => self.selected = move_to(self.selected, page as isize),
            Key::PageUp => self.selected = move_to(self.selected, -(page as isize)),
            Key::Home => self.selected = move_to(Some(0), 0),
            Key::End => self.selected = move_to(Some(n.saturating_sub(1)), 0),
            Key::Enter => {
                let i = self.selected.or((n > 0).then_some(0))?;
                return self.make(Button::Row(i));
            }
            Key::Delete => {
                let i = self.selected?;
                return self.make(Button::Remove(i));
            }
            // With AltGr some letters come with Ctrl and Alt.
            _ if m.ctrl == m.alt && !self.list.is_empty() => {
                if let Some(s) = text.filter(|s| !s.is_empty() && !s.chars().any(char::is_control)) {
                    self.paste(s);
                }
                return None;
            }
            _ => return None,
        }
        self.into_view();
        None
    }
    fn paste(&mut self, s: &str) {
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        if !self.list.is_empty() {
            self.ask(|q| {
                q.push_str(&s);
                *q = q.chars().take(100).collect();
            });
        }
    }
    fn decimal_comma(&self) -> bool {
        false
    }
    fn is_dark(&self) -> bool {
        self.dark
    }
    fn quit(&mut self) -> Option<WindowCommand> {
        Some(WindowCommand::Quit)
    }
    fn flush(&mut self) {}
    /// Hands over what is pending. If all goes well, the launcher is no longer needed.
    fn with_token(&mut self) -> Option<WindowCommand> {
        let g = std::mem::take(&mut self.pending);
        if g.is_empty() {
            return None;
        }
        let mut failure = None;
        for (c, v) in g {
            if let Err(e) = dispatch::forward(c, v) {
                failure = Some(e);
            }
        }
        match failure {
            None if self.news.busy() => None,
            None => Some(WindowCommand::Quit),
            Some(e) => {
                self.note = Some(e);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::Screen;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::{Arc, Mutex};

    fn launcher(list: Vec<Recent>) -> (Launcher, Receiver<Event>) {
        let (tx, rx) = channel();
        let tx = Mutex::new(tx);
        (Launcher::with_list(Arc::new(move |e| drop(tx.lock().unwrap().send(e))), false, list, vec![]), rx)
    }
    fn paint(l: &mut Launcher) {
        let mut px = vec![0; 760 * 480];
        l.paint(&mut px, 760, 480, 1.);
    }
    fn center(l: &Launcher, b: Button) -> (f32, f32) {
        let c = l.areas.iter().find(|z| z.1 == b).unwrap_or_else(|| panic!("{b:?} no está")).0;
        (c[0] + c[2] / 2., c[1] + c[3] / 2.)
    }
    fn list(n: usize) -> Vec<Recent> {
        let d = std::env::temp_dir();
        let exts = ["docx", "xlsx", "pptx", "odt", "txt"];
        (0..n).map(|i| Recent { path: d.join(format!("oficina-lanzador-no-existe-{i}.{}", exts[i % 5])), when_text: 1_800_000_000 - i as u64 * 50_000 }).collect()
    }

    /// Everything that can be pressed is told to a screen reader, in the language of the program.
    #[test]
    fn all_is_named() {
        use crate::lang::{is_known, set_global, tr, Lang};
        set_global(Lang::Pl);
        crate::a11y::set_on(true);
        let mut bad = vec![];
        for (n, news) in [(0, 0), (12, 0), (3, 1), (3, 2), (3, 3), (3, 4), (3, 5), (3, 6), (3, 7), (3, 8)] {
            let (mut l, _rx) = launcher(list(n));
            l.news = news::News::sample(news);
            l.warning = n == 3;
            if n > 0 {
                l.selected = Some(1);
            }
            paint(&mut l);
            let t = l.access_tree();
            let told: Vec<_> = t.nodes.iter().filter(|(_, n)| n.supports_action(accesskit::Action::Click)).collect();
            for (r, b) in &l.areas {
                let (x, y) = ((r[0] + r[2] / 2.) as f64, (r[1] + r[3] / 2.) as f64);
                let Some((_, node)) = told.iter().find(|(_, n)| n.bounds().is_some_and(|b| b.x0 == r[0] as f64 && b.y0 == r[1] as f64 && b.x1 == (r[0] + r[2]) as f64)) else {
                    bad.push(format!("{n} {news} {b:?}: not told"));
                    continue;
                };
                let name = node.label().unwrap_or_default();
                if name.trim().is_empty() || is_known(name) && tr(name) != name || !(0. ..=760.).contains(&x) || !(0. ..=480.).contains(&y) {
                    bad.push(format!("{n} {news} {b:?}: {name:?} at {r:?}"));
                }
            }
            if n > 0 && t.nodes.iter().find(|x| x.0 == t.focus).is_none_or(|x| x.1.role() != accesskit::Role::Button) {
                bad.push(format!("{n} {news}: the one chosen does not have the focus"));
            }
        }
        crate::a11y::set_on(false);
        set_global(Lang::Es);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    #[test]
    fn long_names_keep_their_end() {
        let (mut l, _rx) = launcher(vec![]);
        let mut o = vec![];
        let mut cut = |s: &str| {
            l.clipped_name(&mut o, s, 0., 0., 260., 15., 0);
            let Some(Command::Text { shape, .. }) = o.pop() else { panic!() };
            (shape.text.to_string(), shape.width * 15. <= 260.)
        };
        let base = "Report of the works of the second quarter for the board";
        let ((a, fits), (b, _)) = (cut(&format!("{base} v1.docx")), cut(&format!("{base} v2.docx")));
        assert!(fits && a.starts_with("Report of") && a.contains('…') && a.ends_with("v1.docx") && b.ends_with("v2.docx"), "{a} {b}");
        assert_eq!(cut("short.docx").0, "short.docx");
        cut(&"é漢".repeat(60));
        cut(&"שלום עולם ".repeat(12));
    }
    /// Nothing cut, over something else or out of the window, in any language, at its smallest too.
    #[test]
    fn everything_whole() {
        use crate::lang::{set_global, Lang};
        let mut bad = vec![];
        for (n, banner, dark, news) in [(0, false, false, 0), (3, true, true, 0), (30, true, false, 0), (3, true, false, 1), (3, false, true, 2), (0, false, false, 3), (0, false, true, 4), (3, false, false, 5), (3, false, true, 6), (3, false, false, 7), (3, false, true, 8)] {
            let (mut l, _rx) = launcher(list(n));
            l.news = news::News::sample(news);
            (l.warning, l.dark) = (banner, dark);
            for (w, h) in [(760, 480), (560, 440), (1500, 1000)] {
                for lang in Lang::ALL {
                    set_global(lang);
                    // Its details are in the language.
                    l.news = news::News::sample(news);
                    let f = crate::ui::sweep::look_at(w as f32, h as f32, || {
                        l.paint(&mut vec![0; w * h], w, h, 1.);
                        (l.areas.clone(), l.theme().line)
                    });
                    bad.extend(f.into_iter().map(|(k, d)| format!("{k} [{n} {news} {lang:?} {w}x{h}] {d}")));
                }
            }
        }
        set_global(Lang::Es);
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
    #[test]
    fn new_and_open() {
        let (mut l, _rx) = launcher(vec![]);
        paint(&mut l);
        let (x, y) = center(&l, Button::New(Component::Calc));
        assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::ActivationToken));
        assert_eq!(l.with_token(), Some(WindowCommand::Quit));
        assert!(dispatch::FORWARDED.lock().unwrap().contains(&(Component::Calc, vec![PathBuf::from(dispatch::NEW_DOC)])));
        let (x, y) = center(&l, Button::New(Component::Impress));
        assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::ActivationToken));
        assert_eq!(l.with_token(), Some(WindowCommand::Quit));
        assert!(dispatch::FORWARDED.lock().unwrap().contains(&(Component::Impress, vec![PathBuf::from(dispatch::NEW_DOC)])));
        let (x, y) = center(&l, Button::Templates);
        assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::ActivationToken));
        assert_eq!(l.with_token(), Some(WindowCommand::Quit));
        assert!(dispatch::FORWARDED.lock().unwrap().contains(&(Component::Writer, vec![PathBuf::from(dispatch::TEMPLATES)])));
        let (x, y) = center(&l, Button::Open);
        assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::Dialog));
        assert_eq!(l.key(Key::Char('o'), Mods { ctrl: true, ..Default::default() }, None), Some(WindowCommand::Dialog));
        // What was chosen in the dialog, or dropped, is dispatched.
        let v = vec![PathBuf::from("/lanzador/a.ods"), "/lanzador/b.pptx".into()];
        assert_eq!(l.handle_event(Event::Open(v)), Some(WindowCommand::ActivationToken));
        assert_eq!(l.with_token(), Some(WindowCommand::Quit));
        assert_eq!(l.with_token(), None, "ya no queda nada");
        let p = dispatch::FORWARDED.lock().unwrap();
        assert!(p.contains(&(Component::Calc, vec![PathBuf::from("/lanzador/a.ods")])));
        assert!(p.contains(&(Component::Impress, vec![PathBuf::from("/lanzador/b.pptx")])));
        drop(p);
        assert_eq!(l.key(Key::Esc, Mods::default(), None), Some(WindowCommand::Quit));
    }
    #[test]
    fn recent_dimmed_and_remove() {
        let (mut l, rx) = launcher(list(3));
        let Ok(e) = rx.recv_timeout(std::time::Duration::from_secs(20)) else { panic!("no llegó la comprobación") };
        l.handle_event(e);
        assert_eq!(l.exists, vec![false; 3]);
        paint(&mut l);
        // It does not exist: warns and does not close.
        let (x, y) = center(&l, Button::Row(1));
        l.move_to(x, y);
        paint(&mut l);
        assert_eq!(l.press(x, y, Mods::default(), 1), None);
        assert!(l.note.is_some());
        // The × appears on hover.
        paint(&mut l);
        let (x, y) = center(&l, Button::Remove(1));
        l.press(x, y, Mods::default(), 1);
        assert_eq!(l.list.len(), 2);
        assert!(l.list[1].path.to_string_lossy().ends_with("-2.pptx"));
        // With the keyboard.
        l.key(Key::Down, Mods::default(), None);
        assert_eq!(l.selected, Some(1));
        l.key(Key::Delete, Mods::default(), None);
        assert_eq!(l.list.len(), 1);
        assert_eq!(l.selected, Some(0));
    }
    #[test]
    fn typing_looks_for_a_document() {
        let (mut l, _rx) = launcher(vec![]);
        l.key(Key::Char('a'), Mods::default(), Some("a"));
        assert!(l.query.is_empty(), "there is nothing to look for");
        let of = |s: &str| Recent { path: std::env::temp_dir().join(s), when_text: 1 };
        let (mut l, _rx) = launcher(vec![of("Presupuesto.xlsx"), of("Informe única.docx"), of("Informe anual.docx")]);
        let write = |l: &mut Launcher, s: &str| s.chars().for_each(|c| assert_eq!(l.key(Key::Char(c), Mods::default(), Some(&c.to_string())), None));
        write(&mut l, "inf UNI");
        assert_eq!((l.rows.as_slice(), l.selected), ([1].as_slice(), Some(0)));
        paint(&mut l);
        // What is removed is the one that is seen.
        l.key(Key::Delete, Mods::default(), None);
        assert!(l.list.len() == 2 && l.rows.is_empty() && l.selected.is_none());
        paint(&mut l);
        assert_eq!(l.key(Key::Enter, Mods::default(), None), None);
        l.key(Key::Backspace, Mods::default(), None);
        assert_eq!(l.query, "inf UN");
        // Esc leaves the search first, and then the window.
        assert_eq!(l.key(Key::Esc, Mods::default(), None), None);
        assert_eq!((l.rows.len(), l.selected), (2, None));
        assert_eq!(l.key(Key::Char('v'), Mods { ctrl: true, ..Default::default() }, None), Some(WindowCommand::Paste));
        l.paste("anu\n");
        assert_eq!((l.query.as_str(), l.rows.len()), ("anu", 1));
        assert_eq!(l.key(Key::Esc, Mods::default(), None), None);
        assert_eq!(l.key(Key::Esc, Mods::default(), None), Some(WindowCommand::Quit));
    }
    #[test]
    fn pinned_ones_go_first() {
        let all = list(4);
        let gone = std::env::temp_dir().join("opened-long-ago.docx");
        let (tx, _rx) = channel();
        let tx = Mutex::new(tx);
        let mut l = Launcher::with_list(Arc::new(move |e| drop(tx.lock().unwrap().send(e))), false, all.clone(), vec![all[2].path.clone(), gone.clone()]);
        let names = |l: &Launcher| l.list.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
        let of = |v: &[usize]| v.iter().map(|i| all[*i].path.clone()).collect::<Vec<_>>();
        assert_eq!(names(&l), [of(&[2]), vec![gone.clone()], of(&[0, 1, 3])].concat());
        paint(&mut l);
        // Their pin is always there; that of the others, under the mouse.
        assert_eq!(l.areas.iter().filter(|z| matches!(z.1, Button::Pin(_))).count(), 2);
        let (x, y) = center(&l, Button::Row(4));
        l.move_to(x, y);
        paint(&mut l);
        let (x, y) = center(&l, Button::Pin(4));
        assert_eq!(l.press(x, y, Mods::default(), 1), None);
        assert_eq!((names(&l), l.pinned, l.selected), ([of(&[2]), vec![gone], of(&[3, 0, 1])].concat(), 3, Some(2)));
        l.make(Button::Pin(0));
        l.make(Button::Remove(0));
        assert_eq!((names(&l), l.pinned), (of(&[3, 2, 0, 1]), 1));
    }
    #[test]
    fn opens_existing_in_its_component() {
        let tmp = testdir::TempDir::new("launcher");
        let p = tmp.join("book.ods");
        std::fs::write(&p, b"x").unwrap();
        let (mut l, _rx) = launcher(vec![Recent { path: p.clone(), when_text: 1 }]);
        assert_eq!(l.key(Key::Enter, Mods::default(), None), Some(WindowCommand::ActivationToken));
        assert_eq!(l.with_token(), Some(WindowCommand::Quit));
        assert!(dispatch::FORWARDED.lock().unwrap().contains(&(Component::Calc, vec![p.clone()])));
        std::fs::remove_file(p).unwrap();
    }
    #[test]
    fn the_panel_with_the_keyboard() {
        let (mut l, _rx) = launcher(list(2));
        paint(&mut l);
        let press = |l: &mut Launcher, k: Key, shift: bool| {
            let o = l.key(k, Mods { shift, ..Mods::default() }, None);
            paint(l);
            o
        };
        for _ in 0..3 {
            press(&mut l, Key::Tab, false);
        }
        assert_eq!(l.focus, Some(Button::New(Component::Impress)));
        assert_eq!(press(&mut l, Key::Enter, false), Some(WindowCommand::ActivationToken));
        assert_eq!(l.pending[0].0, Component::Impress);
        press(&mut l, Key::Down, false);
        assert_eq!((l.focus, l.selected), (None, Some(0)), "the arrows are for the list");
        press(&mut l, Key::Tab, false);
        assert_eq!((l.focus, l.selected), (Some(Button::New(Component::Writer)), None));
        press(&mut l, Key::Tab, true);
        assert_eq!((l.focus, l.selected), (None, Some(0)));
    }
    #[test]
    fn support_link_only_with_address() {
        let (mut l, _rx) = launcher(vec![]);
        paint(&mut l);
        let (x, y) = center(&l, Button::Donate);
        assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::OpenExternal(support::DONATE_URL.into())));
        assert!(l.note.is_none() && l.pending.is_empty(), "nothing else happens");
        // Emptied constant: no link, and its place does nothing.
        l.donate = support::link("");
        paint(&mut l);
        assert!(!l.areas.iter().any(|z| z.1 == Button::Donate));
        assert_eq!(l.press(x, y, Mods::default(), 1), None);
    }
    #[test]
    fn donation_banner() {
        let (mut l, _rx) = launcher(vec![]);
        // Off unless the desktop start asks for it.
        assert!(!l.warning);
        paint(&mut l);
        assert!(!l.areas.iter().any(|z| matches!(z.1, Button::Warning(_))));
        l.warning = true;
        paint(&mut l);
        // The banner pushes the panel up: the donate link stays above it.
        let banner = l.areas.iter().find(|z| z.1 == Button::Warning(support::Piece::Close)).unwrap().0;
        let link = l.areas.iter().find(|z| z.1 == Button::Donate).unwrap().0;
        assert!(link[1] + link[3] <= banner[1]);
        let (x, y) = center(&l, Button::Warning(support::Piece::Donate));
        assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::OpenExternal(support::DONATE_URL.into())));
        assert!(!l.warning, "donating hides it for the session");
        l.warning = true;
        paint(&mut l);
        let (x, y) = center(&l, Button::Warning(support::Piece::Close));
        assert_eq!(l.press(x, y, Mods::default(), 1), None);
        assert!(!l.warning);
        paint(&mut l);
        assert!(!l.areas.iter().any(|z| matches!(z.1, Button::Warning(_))));
        // Without a link, no banner even if asked for.
        l.warning = true;
        l.donate = support::link("");
        paint(&mut l);
        assert!(!l.areas.iter().any(|z| matches!(z.1, Button::Warning(_)) || z.1 == Button::Donate));
    }
    #[test]
    fn whether_to_look_for_versions() {
        let (mut l, rx) = launcher(vec![]);
        let answer = |p| Button::News(news::Press::Answer(p));
        paint(&mut l);
        assert!(!l.areas.iter().any(|z| z.1 == answer(support::Piece::Donate)));
        for p in [support::Piece::Donate, support::Piece::DontShow, support::Piece::Close] {
            (l.news, l.warning) = (news::News::sample(1), true);
            paint(&mut l);
            assert!(!l.areas.iter().any(|z| matches!(z.1, Button::Warning(_))), "one thing at a time");
            let (x, y) = center(&l, answer(p));
            assert_eq!(l.press(x, y, Mods::default(), 1), None);
            assert!(!l.news.ask && l.note.is_none());
        }
        // By hand, and here there is no network.
        paint(&mut l);
        let (x, y) = center(&l, Button::News(news::Press::Look));
        assert_eq!(l.press(x, y, Mods::default(), 1), None);
        assert!(l.note.is_some());
        while l.note.is_some() {
            let e = rx.recv_timeout(std::time::Duration::from_secs(60)).unwrap_or_else(|_| panic!("no answer"));
            l.handle_event(e);
        }
    }
    #[test]
    fn a_newer_version() {
        let (mut l, rx) = launcher(vec![]);
        for urgent in [false, true] {
            l.handle_event(Event::Versions(Box::new(Ok(crate::updates::example(urgent)))));
            paint(&mut l);
            let (x, y) = center(&l, Button::News(news::Press::Web));
            assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::OpenExternal("https://github.com/mixtoko/rustyoffice/releases/tag/v9.0.0".into())));
            assert!(l.news.found.is_some(), "it stays, to skip it or to look again");
            let (x, y) = center(&l, Button::News(if urgent { news::Press::Skip } else { news::Press::Later }));
            assert_eq!(l.press(x, y, Mods::default(), 1), None);
            assert!(l.news.found.is_none());
        }
        // One that can be put from here. Nothing is downloaded in the tests, which is as leaving it.
        use crate::updates::install::Step;
        let some = crate::updates::release::Found { size: Some(3 << 20), ..crate::updates::example(false).unwrap() };
        l.handle_event(Event::Versions(Box::new(Ok(Some(some)))));
        paint(&mut l);
        let (x, y) = center(&l, Button::News(news::Press::Install));
        assert_eq!(l.press(x, y, Mods::default(), 1), None);
        paint(&mut l);
        center(&l, Button::News(news::Press::Stop));
        let e = rx.iter().find(|e| matches!(e, Event::Updating(_))).unwrap();
        l.handle_event(e);
        paint(&mut l);
        center(&l, Button::News(news::Press::Web));
        l.handle_event(Event::Updating(Step::Failed(crate::outside::SHUT.into())));
        paint(&mut l);
        center(&l, Button::News(news::Press::Install));
        // Opening something meanwhile does not end it.
        l.handle_event(Event::Updating(Step::Getting(1, 2)));
        l.pending = vec![(Component::Calc, vec!["/a.xlsx".into()])];
        assert_eq!(l.with_token(), None);
        l.handle_event(Event::Updating(Step::Done("/x/rustyoffice".into())));
        paint(&mut l);
        let (x, y) = center(&l, Button::News(news::Press::Reopen));
        assert_eq!(l.press(x, y, Mods::default(), 1), Some(WindowCommand::Leave));
        l.handle_event(Event::Updating(Step::Failed("x".into())));
        paint(&mut l);
        center(&l, Button::News(news::Press::Web));
        let (x, y) = center(&l, Button::News(news::Press::Later));
        assert_eq!(l.press(x, y, Mods::default(), 1), None);
        assert!(l.news.found.is_none());
        // Nobody asked: what fails is not said.
        l.handle_event(Event::Versions(Box::new(Err("x".into()))));
        assert!(l.note.is_none());
    }
    #[test]
    fn long_list_scrolls() {
        let (mut l, _rx) = launcher(list(40));
        paint(&mut l);
        // Only the visible rows are drawn.
        let rows = l.areas.iter().filter(|z| matches!(z.1, Button::Row(_))).count();
        assert!(rows > 4 && rows < 12, "{rows}");
        l.key(Key::End, Mods::default(), None);
        paint(&mut l);
        assert!(l.areas.iter().any(|z| z.1 == Button::Row(39)));
        l.wheel(0., -1e6, Mods::default());
        paint(&mut l);
        assert!(l.areas.iter().any(|z| z.1 == Button::Row(0)));
    }

    #[test]
    fn screen_readers_see_the_buttons_and_the_list() {
        let (mut l, _rx) = launcher(list(3));
        crate::a11y::set_on(true);
        l.selected = Some(1);
        paint(&mut l);
        let t = accesskit_consumer::Tree::new(l.access_tree(), true);
        let s = t.state();
        let names: Vec<String> = s.root().children().filter(|n| n.role() == accesskit::Role::Button).filter_map(|n| n.label()).collect();
        assert!(names.iter().any(|n| n.contains("Abrir")), "{names:?}");
        let f = s.focus().expect("the chosen row");
        assert!(f.label().unwrap_or_default().contains("oficina-lanzador-no-existe-1"), "{:?}", f.label());
        // Pressing it through the reader opens it like a click.
        let (node, _) = s.locate_node(f.id()).unwrap();
        let r = accesskit::ActionRequest { action: accesskit::Action::Click, target_tree: accesskit::TreeId::ROOT, target_node: node, data: None };
        assert!(l.access_action(r).is_some() || l.note.is_some());
        crate::a11y::set_on(false);
    }
}
