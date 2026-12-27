//! The quick access bar, at the left of the tabs of the documents: with the ribbon always, and
//! with the menus once somebody puts something in it. At its end, a button with those that do not
//! fit and the usual ones.
use super::*;
use ribbon::icons::Paint;
use ribbon::Can;

/// The one from the factory.
pub const FACTORY: [Action; 3] = [Action::Save, Action::Undo, Action::Redo];
const FACTORY_ICONS: [Icon; 3] = [ribbon::icons::SAVE, ribbon::icons::UNDO, ribbon::icons::REDO];
const STEP: f32 = 30.;
const LINE_STEP: f32 = 9.;
const MORE: f32 = 18.;
/// The part of the window that it can take, in hundredths: the rest is for the documents.
const MOST_WIDE: f32 = 45.;
/// In its list, to be put with a click.
const USUAL: [Action; 12] = [
    Action::NewCustom,
    Action::Open,
    Action::Save,
    Action::SaveAs,
    Action::Shared(shared::Cmd::Mail),
    Action::ExportPdf,
    Action::Print,
    Action::Spell(spelling::Oo::Check),
    Action::Undo,
    Action::Redo,
    Action::Find,
    Action::Shared(shared::Cmd::Palette),
];

impl App {
    /// What it has, by its place in the catalog; `None` is a separator.
    fn quick_now(&self) -> Option<Arc<Mine>> {
        let k = self.menus_kind();
        mine().filter(|m| m.all.of.get(k as usize).is_some_and(|b| b.quick.is_some()))
    }
    fn quick_there(&self) -> bool {
        has_bars(self.menus_kind()) && (self.has_ribbon() || self.quick_now().is_some())
    }
    /// How many of its things fit, and how wide it is with them.
    fn quick_fit(&self, m: &Option<Arc<Mine>>, aw: f32) -> (usize, f32) {
        let Some(m) = m else { return (FACTORY.len(), FACTORY.len() as f32 * STEP) };
        let v = m.quick(self.menus_kind());
        let (mut n, mut w) = (0, 0.);
        for x in v {
            let next = w + if x.is_some() { STEP } else { LINE_STEP };
            if next > aw * MOST_WIDE / 100. - MORE - 8. {
                break;
            }
            (n, w) = (n + 1, next);
        }
        (n, w)
    }
    /// What it takes from the tabs of the documents, at their left.
    pub(in crate::ui) fn quick_width(&self, aw: f32) -> f32 {
        if !self.quick_there() {
            return 0.;
        }
        self.quick_fit(&self.quick_now(), aw).1 + MORE + 8.
    }
    /// How each order is: on or off, and whether it can be done. A menu is asked only when
    /// something else than writing happened since.
    fn ask_quick(&mut self, m: &Mine, k: Kind) {
        let in_format = m.bar(k).filter(|_| !self.has_ribbon()).unwrap_or_default().iter().filter_map(|p| if let format::Piece::Added(i) = p { Some(i) } else { None });
        let rows: Vec<(Action, menus::Found)> = m.quick(k).iter().flatten().chain(in_format).filter_map(|i| {
            let x = &catalog(k)[*i];
            x.row.filter(|r| !matches!(r.row, menus::Row::Always(..) | menus::Row::Sub(..))).map(|r| (x.order, r))
        }).collect();
        if rows.is_empty() {
            return;
        }
        let now = self.asked();
        if !self.may_ask() || !self.my_bars.stale && self.my_bars.asked == Some(now) {
            return;
        }
        self.my_bars.states = self.ask_rows(k, &rows);
        (self.my_bars.stale, self.my_bars.asked) = (false, Some(now));
    }
    pub(in crate::ui) fn paint_quick(&mut self, o: &mut Vec<Command>, aw: f32, t: &Theme) {
        self.my_bars.places.clear();
        self.my_bars.added.clear();
        self.my_bars.wide = aw;
        if let Some(m) = mine().filter(|_| has_bars(self.menus_kind())) {
            self.ask_quick(&m, self.menus_kind());
        }
        if !self.quick_there() {
            return;
        }
        let (k, m) = (self.menus_kind(), self.quick_now());
        let (fit, _) = self.quick_fit(&m, aw);
        let mut now = self.appearance();
        let mut x = 5.;
        match &m {
            None => {
                let can = now.as_ref().map_or((false, false), |e| e.can);
                for (i, (a, icon)) in FACTORY.into_iter().zip(FACTORY_ICONS).enumerate() {
                    let name = access::tooltip(a);
                    let name = if name.is_empty() { menus::named("Guardar") } else { crate::lang::tr(name) };
                    self.quick_button(o, x, i, a, icon, name, (None, [true, can.0, can.1][i]), None, t);
                    x += STEP;
                }
            }
            Some(m) => {
                for (n, i) in m.quick(k).iter().enumerate().take(fit) {
                    let Some(i) = i else {
                        o.push(Command::Rect { x: x + 3., y: 9., w: 1. / self.e, h: TAB_HEIGHT - 18., color: t.line });
                        x += LINE_STEP;
                        continue;
                    };
                    let q = &catalog(k)[*i];
                    let known = self.my_bars.states.iter().find(|s| s.0 == q.order).map(|s| s.1);
                    let can = self.order_state(q.order, q.row, known, &mut now);
                    self.quick_button(o, x, n, q.order, q.icon, q.title(), can, now.as_ref(), t);
                    x += STEP;
                }
            }
        }
        let c = [x, 4., MORE - 2., TAB_HEIGHT - 8.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        if over {
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            self.help = Some(("Personalizar la barra de acceso rápido", c[0], c[1] + c[3]));
        }
        let (mx, my) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        for (p, q) in [((mx - 3., my - 1.5), (mx, my + 1.5)), ((mx, my + 1.5), (mx + 3., my - 1.5))] {
            o.push(Command::Line { x0: p.0, y0: p.1, x1: q.0, y1: q.1, thickness: 1.3, color: t.muted, dash: render::Dash::Solid });
        }
        self.areas.push((c, bars(Op::Menu)));
        self.my_bars.places.push((c, bars(Op::Menu), crate::lang::tr("Personalizar la barra de acceso rápido"), None));
    }
    #[allow(clippy::too_many_arguments)]
    fn quick_button(&mut self, o: &mut Vec<Command>, x: f32, place: usize, a: Action, icon: Icon, name: &'static str, (on, can): Can, now: Option<&bar::Appearance>, t: &Theme) {
        let c = [x, 4., STEP - 2., TAB_HEIGHT - 8.];
        let a = self.plain_button(o, c, a, icon, name, (on, can), now, t);
        self.my_bars.places.push((c, a, name, Some(place)));
    }
    /// A button with only its icon. What it does now is told: nothing, if it cannot be done.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn plain_button(&mut self, o: &mut Vec<Command>, c: Rect, a: Action, icon: Icon, name: &'static str, (on, can): Can, now: Option<&bar::Appearance>, t: &Theme) -> Action {
        let over = inside(c, self.mouse.0, self.mouse.1);
        if on == Some(true) || over && can {
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if on == Some(true) { t.active_header } else { t.over } });
        }
        let color = if can { t.text } else { bar::half(t.line, t.muted) };
        let given = ribbon::given_color(a, now, color);
        self.draw_order(o, a, icon, name, (c[0] + c[2] / 2., c[1] + c[3] / 2.), 16., &Paint { main: color, accent: if can { t.accent } else { color }, pale: t.muted, paper: t.field, given });
        if over {
            self.help = Some((name, c[0], c[1] + c[3]));
            self.help_keys = self.keys_of(a);
        }
        access::pressed(c, on == Some(true));
        let here = if can { self.order_here(a) } else { Action::MenuOff };
        self.areas.push((c, here));
        here
    }
    /// The icon of an order, or the letters that stand for it.
    pub(in crate::ui) fn draw_order(&mut self, o: &mut Vec<Command>, a: Action, icon: Icon, name: &str, (x, y): (f32, f32), size: f32, p: &Paint) {
        if !icon.is_empty() {
            return self.draw_icon(o, icon, (x, y), size, p);
        }
        let k = size / 16.;
        if matches!(a, Action::Bold | Action::Italic | Action::Underline | Action::Format(3 | 5) | Action::Decimals(_)) {
            self.raw_label(o, ribbon::sign(a), x, y, 14. * k, p.main, true);
            return;
        }
        let s = orders::letters_of(name);
        o.extend(render::frame(x - 8. * k, y - 8. * k, size, size, 1. * k, p.pale));
        let most = 14. * k;
        let w = self.raw_width(&s, 1., false);
        self.raw_label(o, &s, x, y, (11. * k).min(most / w.max(0.1)), p.main, true);
    }
    /// The menu of the button that is pressed opens under it, and not under another one of the same
    /// order: they are looked for from the first.
    pub(in crate::ui) fn quick_pressed(&mut self, a: Option<Action>) {
        let (Some(a), None) = (a, &self.menu) else { return };
        if self.my_bars.places.is_empty() && mine().is_none() {
            return;
        }
        let (x, y) = self.mouse;
        let at = self.areas.iter().rposition(|z| z.1 == a && inside(z.0, x, y));
        if let Some((i, at)) = self.areas.iter().position(|z| z.1 == a).zip(at).filter(|(i, at)| i < at) {
            self.areas.swap(i, at);
        }
    }
    /// The name of an order put in the format bar.
    pub(in crate::ui) fn added_name(&self, a: Action, r: Rect) -> Option<&'static str> {
        self.my_bars.added.iter().find(|p| p.0 == r && p.1 == a).map(|p| p.2)
    }
    /// The name and the number of the button there, for the keyboard and a screen reader.
    pub(in crate::ui) fn quick_name(&self, a: Action, r: Rect) -> Option<(&'static str, usize)> {
        let i = self.my_bars.places.iter().position(|p| p.0 == r && p.1 == a)?;
        Some((self.my_bars.places[i].2, i))
    }

    // ---------- Its menus ----------

    /// Its list: what does not fit, and the usual ones with a mark if they are there.
    pub(super) fn quick_menu(&mut self) {
        let (k, m) = (self.menus_kind(), self.quick_now());
        let aw = self.my_bars.wide;
        let mut v: Vec<Choice> = vec![];
        let mut now = self.appearance();
        if let Some(m) = &m {
            let from = self.quick_fit(&m.clone().into(), aw).0;
            for i in &m.quick(k)[from..] {
                match i {
                    Some(i) => {
                        let q = &catalog(k)[*i];
                        let (on, can) = self.order_state(q.order, q.row, self.my_bars.states.iter().find(|s| s.0 == q.order).map(|s| s.1), &mut now);
                        let mark = if on == Some(true) { "✓ " } else { bar::NO_MARK };
                        let sub = if menus::opens_menu(q.order) { "›" } else { "" };
                        v.push(op(format!("{mark}{}", q.title()), sub, self.order_here(q.order)).only_if(can));
                    }
                    None if v.last().is_some_and(|c| c.order.is_some()) => v.push(rule()),
                    None => {}
                }
            }
            if v.last().is_some_and(|c| c.order.is_some()) {
                v.push(rule());
            }
        }
        let has = |i: usize| match &m {
            Some(m) => m.quick(k).contains(&Some(i)),
            None => FACTORY.contains(&catalog(k)[i].order),
        };
        for i in USUAL.iter().filter_map(|a| by_order(k, *a)) {
            let mark = if has(i) { "✓ " } else { bar::NO_MARK };
            v.push(op(format!("{mark}{}", catalog(k)[i].title().trim_end_matches('…')), "", bars(if has(i) { Op::Remove(i as u16) } else { Op::Add(i as u16) })));
        }
        v.extend([rule(), op("Más órdenes…", "", bars(Op::Open(Which::Quick))), op("Como de fábrica", "", bars(Op::Factory)).only_if(m.is_some())]);
        let (x, y) = self.areas.iter().find(|z| z.1 == bars(Op::Menu)).map_or(self.menu_pos, |z| (z.0[0], z.0[1] + z.0[3] + 1.));
        self.open_menu(x, y, v);
    }
    /// What to do with an order of the catalog: put it in the quick access bar, or take it out.
    pub(in crate::ui) fn quick_entry(&self, i: usize) -> Choice {
        let there = match self.quick_now() {
            Some(m) => m.quick(self.menus_kind()).contains(&Some(i)),
            None => self.has_ribbon() && FACTORY.contains(&catalog(self.menus_kind())[i].order),
        };
        if there {
            op("Quitar de la barra de acceso rápido", "", bars(Op::Remove(i as u16)))
        } else {
            op("Añadir a la barra de acceso rápido", "", bars(Op::Add(i as u16)))
        }
    }
    fn keys_entry(&self, k: Kind, i: usize) -> Choice {
        op("Atajo de teclado…", "", bars(Op::Keys(i as u16))).only_if(self.has_keys_of(k, catalog(k)[i].order))
    }
    /// The same for an order of the format bar; `None` if it cannot go there.
    pub(in crate::ui) fn quick_entry_of(&self, a: Action) -> Option<Choice> {
        by_order(self.menus_kind(), a).map(|i| self.quick_entry(i))
    }
    /// The right button on an order: of a menu, of the quick access bar or of the ribbon.
    pub(in crate::ui) fn bars_context(&mut self, x: f32, y: f32) -> bool {
        let k = self.menus_kind();
        if self.covered() || self.is_full() || !has_bars(k) {
            return false;
        }
        let mut v = vec![];
        if self.menu.is_some() {
            let Some(i) = self.menu_order_at(x, y).and_then(|a| by_order(k, a)) else { return false };
            v.extend([self.quick_entry(i), self.keys_entry(k, i)]);
        } else if let Some(p) = self.my_bars.places.iter().find(|p| inside(p.0, x, y)) {
            // By its place: it may be off now, and so without its order.
            let i = p.3.and_then(|n| match self.quick_now() {
                Some(m) => m.quick(k).get(n).copied().flatten(),
                None => FACTORY.get(n).and_then(|a| by_order(k, *a)),
            });
            v.extend(i.into_iter().flat_map(|i| [self.quick_entry(i), self.keys_entry(k, i)]));
        } else if let Some(a) = self.ribbon_order_at(x, y) {
            if let Some(Action::Style(i)) = a.filter(|_| k == Kind::Writer) {
                v.extend(App::shown_style_options(i as u16));
            }
            v.extend(a.and_then(|a| by_order(k, a)).into_iter().flat_map(|i| [self.quick_entry(i), self.keys_entry(k, i)]));
        } else {
            return false;
        }
        // Those that open a menu have no shortcut.
        v.retain(|c| !c.off);
        if !v.is_empty() {
            v.push(rule());
        }
        let which = if self.menu.is_none() && y >= TAB_HEIGHT { Which::Ribbon } else { Which::Quick };
        v.push(op("Personalizar las barras…", "", bars(Op::Open(which))));
        if self.has_ribbon() && self.menu.is_none() && y >= TAB_HEIGHT {
            v.push(self.fold_entry());
        }
        self.menu = None;
        self.open_menu(x, y, v);
        true
    }
    /// The order of the entry of an open menu there, also if it cannot be given now.
    fn menu_order_at(&self, x: f32, y: f32) -> Option<Action> {
        let at = self.areas.iter().rposition(|z| inside(z.0, x, y))?;
        let level = self.menu_levels.iter().rposition(|l| l.0 <= at)?;
        // The box of a menu inside another is an area of its own.
        let (first, frame) = self.menu_levels[level];
        let n = at.checked_sub(first + (self.areas.get(first) == Some(&(frame, Action::MenuOff))) as usize)?;
        let mut m = self.menu.as_ref()?;
        // Those that are covered have no level: counted from the last one.
        for _ in level + 1..self.menu_levels.len() {
            m = m.up.as_deref()?;
        }
        let bar::List::Options(v) = &m.what else { return None };
        let order = v.iter().filter_map(|c| c.order).nth(n)?;
        [order, Action::MenuOff].contains(&self.areas[at].1).then_some(order)
    }
}
