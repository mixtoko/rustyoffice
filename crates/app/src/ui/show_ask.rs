//! A question over the show: whether to open the file a link leads to. The dialogs of the
//! window are behind the show, so it has its own.
use super::*;
use crate::file_link;

pub(in crate::ui) struct Question {
    file: PathBuf,
    target: String,
    base: Option<PathBuf>,
    /// Where «Open» and «Cancel» are, in logical pixels.
    buttons: [Rect; 2],
}
const WIDTH: f32 = 520.;

impl App {
    /// A link of the show to a file: asks, if it is one that can be opened.
    pub(super) fn ask_in_show(&mut self, target: &str) {
        let Some(t) = self.show.as_ref().and_then(|p| self.tabs.iter().find(|t| t.id == p.tab)) else { return };
        let base = (!t.path.as_os_str().is_empty()).then(|| std::path::absolute(&t.path).ok()).flatten().and_then(|p| p.parent().map(Path::to_path_buf));
        match crate::ui::shared::file_to_ask(target, base.as_deref()) {
            Ok(file) => {
                if let Some(p) = self.show.as_mut() {
                    p.extra.question = Some(Question { file, target: target.into(), base, buttons: [[0.; 4]; 2] });
                }
            }
            Err(e) => self.notify(e.message()),
        }
    }
    pub(super) fn paint_question(&mut self, o: &mut Vec<Command>) {
        let Some(p) = self.show.as_ref() else { return };
        let (Some(q), (tw, th), mouse) = (&p.extra.question, p.size, p.mouse) else { return };
        let (name, folder) = crate::ui::shared::file_link_lines(&q.file).unwrap_or_default();
        let named = (name.len().max(1) - 1) as f32 * 20.;
        let h = 128. + named + folder.len() as f32 * 20.;
        let w = WIDTH.min(tw - 20.);
        let (x, y) = (((tw - w) / 2.).round(), ((th - h) / 2.).round());
        o.push(Command::Overlay { x: 0., y: 0., w: tw, h: th, color: 0, alpha: 0.4 });
        o.push(Command::Rect { x, y, w, h, color: 0x2B2F35 });
        o.extend(render::frame(x, y, w, h, 1., 0x4A515A));
        self.label(o, "¿Abrir este archivo?", x + 20., y + 26., 18., 0xF0F2F5, false);
        for (k, l) in name.iter().enumerate() {
            self.raw_label(o, l, x + 20., y + 56. + k as f32 * 20., 15., 0xF0F2F5, false);
        }
        for (k, l) in folder.iter().enumerate() {
            self.raw_label(o, l, x + 20., y + 78. + named + k as f32 * 20., 14., 0x9BA4AF, false);
        }
        let by = y + h - 46.;
        let buttons = [[x + w - 240., by, 105., 32.], [x + w - 125., by, 105., 32.]];
        for (k, (b, s)) in buttons.iter().zip(["Abrir", "Cancelar"]).enumerate() {
            let over = inside(*b, mouse.0, mouse.1);
            o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: if k == 0 { crate::DARK.button } else { 0x3A4048 } });
            if over {
                o.extend(render::frame(b[0], b[1], b[2], b[3], 1., 0xF0F2F5));
            }
            self.label(o, s, b[0] + b[2] / 2., b[1] + 16., 15., 0xFFFFFF, true);
        }
        if let Some(q) = self.show.as_mut().and_then(|p| p.extra.question.as_mut()) {
            q.buttons = buttons;
        }
    }
    /// A click while the question is there: only its buttons do something.
    pub(super) fn question_click(&mut self, x: f32, y: f32) -> Option<WindowCommand> {
        let b = self.show.as_ref()?.extra.question.as_ref()?.buttons;
        match b.iter().position(|b| inside(*b, x, y)) {
            Some(k) => self.answer_question(k == 0),
            None => None,
        }
    }
    pub(super) fn answer_question(&mut self, yes: bool) -> Option<WindowCommand> {
        let q = self.show.as_mut()?.extra.question.take()?;
        // It could have been changed while the question was there.
        if !yes || file_link::check(&q.target, q.base.as_deref()).ok().as_ref() != Some(&q.file) {
            return None;
        }
        // One of ours opens in a tab: it would be behind the show.
        let o = if file_link::own(&q.file) { self.end_show() } else { None };
        self.open_file_of_link(q.file);
        o
    }
}
