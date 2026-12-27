//! Commands every application of the suite has: zoom, full screen, more ways of saving, repeat,
//! forms, links to files, mail, search by format, QR codes and the command palette. The rest of
//! the interface only has short hooks to this module.
use super::*;

pub(super) mod aloud;
mod file_links;
pub(super) use file_links::{brief as file_link_brief, lines as file_link_lines, to_ask as file_to_ask};
mod cut_out;
mod diagram;
mod fontwork;
mod find_format;
pub(crate) use find_format::looks_of;
pub(super) mod lighter;
pub(super) mod buttons;
pub(super) mod image_map;
pub(super) mod chart_links;
pub(crate) use chart_links::ChartsRead;
mod linked_pictures;
pub(crate) use linked_pictures::LinkedRead;
mod mail;
mod page_image;
pub(super) mod panes;
pub(super) mod master;
mod qr;
mod filter;
mod points;
mod recolor;
mod signature_line;
pub(super) mod threads;
mod versions;
pub(super) mod usual;
pub(super) mod files;
pub(super) mod forms;
pub(super) mod full;
pub(super) mod palette;
pub(super) mod reading;
pub(super) mod recents;
pub(super) mod repeat;
pub(super) mod loose;
pub(super) mod zoom;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Cmd {
    /// The View menu where there is no other (spreadsheets).
    ViewMenu,
    Zoom(zoom::Op),
    FullScreen,
    File(files::Op),
    Recent(recents::Op),
    Repeat,
    Palette,
    Form(forms::Op),
    Mail,
    Master(master::Op),
    FindFormat,
    /// The look that replaced text gets.
    NewFormat,
    Qr,
    /// Shows the pictures that are in other files, once asked.
    LinkedPictures,
    /// The charts that are linked to a workbook.
    ChartLinks(chart_links::LinkOp),
    /// Pastes in a text what is chosen of what was copied, or asks as what.
    PasteSpecial(super::impress::paste_special::Special),
    Fontwork,
    /// A new diagram, or the chosen one.
    Diagram,
    /// One with the text of the chosen box.
    ToDiagram,
    /// The next shapes look like the chosen one.
    UsualShape,
    /// Asks who has to sign: in a new line, or in the chosen one.
    Signature(bool),
    /// Areas with a link of the chosen picture.
    ImageMap,
    /// The chosen picture without what is behind its object.
    CutOut,
    /// Some colours of the chosen picture turned into others.
    Recolor,
    /// An effect over the pixels of the chosen picture.
    Filter,
    /// An object with a document inside.
    Object(super::embedded::Op),
    /// Save what could not be put back in its document.
    ObjectLost,
    /// Two panes of the same document, or one again.
    Split,
    /// The bar between them.
    Divider,
    /// The menu with the buttons of the toolbar, and one of them.
    Buttons,
    Button(u8),
    /// The pages to be read, without bars.
    Reading(reading::ReadOp),
    /// The document read by the voice of the system.
    Aloud(aloud::AloudOp),
    /// Drawing by hand in a text or a sheet.
    Pencil(super::pencil::PencilCmd),
    /// One that is in no menu.
    Loose(loose::Loose),
}
/// What another thread leaves ready.
pub enum Message {
    /// The preview inside a recent file: picture, width and height.
    Preview(PathBuf, Option<(Vec<u8>, u32, u32)>),
    /// The recent files that are not in their place.
    Gone(Vec<PathBuf>),
    /// How opening the mail program went, for a tab, with the copy made for it.
    Mail(u64, PathBuf, Result<(), String>),
    /// A copy with lighter pictures, by the number it was asked with.
    Lighter(u64, Box<lighter::Outcome>),
    /// What came out of removing the background, for a tab and by the number it was asked with.
    CutOut(u64, u64, cut_out::Reply),
    /// A master document made from the text of a tab, and how many chapters it has.
    Master(u64, master::Made),
    /// The slides of a tab, read to be edited.
    Slides(super::impress::early_editor::Asked, Box<presentation::edit::Editor>),
}

#[derive(Default)]
pub(super) struct State {
    pub zoom: zoom::State,
    /// What the find bar looks for has to look like this.
    pub format: search::Format,
    /// What is replaced in a text ends up looking like this.
    pub new_format: search::Format,
    slide_looks: find_format::SlideLooks,
    /// Editing without bars, on the whole screen.
    pub full: bool,
    pub(super) panes: panes::State,
    pub(super) buttons: buttons::State,
    /// How the last document that was read was seen.
    reads_wide: bool,
    pub(super) aloud: aloud::State,
    pub files: files::State,
    recent: Option<recents::Panel>,
    pub repeat: repeat::State,
    palette: Option<std::rc::Rc<palette::Palette>>,
    /// Chosen in the palette and still to be done.
    pub(super) chosen: Option<Action>,
    pub(super) guide: super::guide::State,
    /// The file of a link, already accepted.
    file_to_open: Option<std::path::PathBuf>,
    /// The form field whose list is open.
    field: Option<document::edit::forms::FormField>,
    /// A lighter copy that waits for its file, and the number of the last one that was asked for.
    lighter: Option<lighter::Ready>,
    lighter_number: u64,
    cut_out_number: u64,
    /// Levels of headings a master document is cut at.
    master_levels: u8,
    /// The chapter of a master that is going to be opened.
    chapter: Option<std::path::PathBuf>,
    /// The picture of the dialog that is open, to drag over it.
    pub(super) board: Option<std::rc::Rc<std::cell::RefCell<image_map::Board>>>,
    /// A QR code, ready to be put.
    qr: Option<Vec<u8>>,
    /// What is pasted goes as a sheet inside of the document.
    pub(super) as_sheet: bool,
    /// The same, as a picture.
    pub(super) as_picture: bool,
    /// What is pasted asks as what, or is pasted as something.
    pub(super) special: Option<super::impress::paste_special::Special>,
    /// What an object has inside, while it is asked where to save it.
    pub(super) object: Option<embedded::Copy>,
    /// What was saved in objects and could not be put back in their documents.
    pub(super) lost: std::collections::VecDeque<embedded::Lost>,
    #[cfg(test)]
    pub(super) opened_outside: Option<std::path::PathBuf>,
}
impl State {
    /// Something here takes the keys.
    pub fn open(&self) -> bool {
        self.recent.is_some()
    }
}

impl App {
    pub(super) fn shared_cmd(&mut self, c: Cmd) -> Option<WindowCommand> {
        match c {
            Cmd::ViewMenu => self.shared_view_menu(),
            Cmd::Zoom(o) => self.zoom_op(o),
            Cmd::ImageMap => self.open_image_map(),
            Cmd::CutOut => self.open_cut_out(),
            Cmd::Recolor => self.open_recolor(),
            Cmd::Filter => self.open_effects(),
            Cmd::FullScreen => return self.toggle_full(),
            Cmd::File(o) => return self.files_op(o),
            Cmd::Recent(o) => self.recent_op(o),
            Cmd::Repeat => return self.repeat_last(),
            Cmd::Palette => self.open_palette(),
            Cmd::Loose(l) => self.loose_cmd(l),
            Cmd::Form(o) => self.form_op(o),
            Cmd::Mail => self.send_by_mail(),
            Cmd::Master(o) => return self.master_document(o),
            Cmd::FindFormat => self.ask_find_format(),
            Cmd::NewFormat => self.ask_new_format(),
            Cmd::Qr => self.ask_qr(),
            Cmd::LinkedPictures => self.ask_linked_pictures(),
            Cmd::ChartLinks(o) => self.chart_links(o),
            Cmd::PasteSpecial(s) => return self.paste_in_text_as(s),
            Cmd::Fontwork => self.ask_fontwork(),
            Cmd::Diagram => self.open_diagram(),
            Cmd::ToDiagram => self.open_to_diagram(),
            Cmd::UsualShape => self.make_usual_shape(),
            Cmd::Signature(new) => self.ask_signature(new),
            Cmd::Object(o) => return self.embedded_op(o),
            Cmd::ObjectLost => return self.lost_object(),
            Cmd::Split => self.split_document(),
            Cmd::Divider => {}
            Cmd::Reading(o) => self.reading_op(o),
            Cmd::Aloud(o) => self.aloud_op(o),
            Cmd::Pencil(c) => self.pencil_cmd(c),
            Cmd::Buttons => self.buttons_menu_at(6., -1.),
            Cmd::Button(i) => self.toggle_button(i),
        }
        None
    }
    /// What the View menus of every application end with.
    pub(super) fn view_options(&self) -> Vec<bar::Choice> {
        vec![op("Zoom", "›", Action::Shared(Cmd::Zoom(zoom::Op::Menu))), op("Pantalla completa", "Ctrl+Mayús+J", Action::Shared(Cmd::FullScreen))]
    }
    /// The first entries of the Tools menu.
    pub(super) fn order_options(&self, mark: &dyn Fn(bool, &str) -> String) -> Vec<bar::Choice> {
        let mut v = vec![op(mark(false, "Buscar una orden…"), "Mayús+Esc", Action::Shared(Cmd::Palette))];
        if self.tabs.get(self.current).is_some_and(|p| !p.is_loading) {
            v.push(op(mark(false, "Repetir la última orden"), "Ctrl+Mayús+Y", Action::Shared(Cmd::Repeat)));
        }
        v
    }
    fn shared_view_menu(&mut self) {
        let own = self.areas.iter().find(|z| z.1 == Action::Shared(Cmd::ViewMenu)).map(|z| z.0);
        let (x, y) = own.map_or(self.menu_pos, |c| (c[0], c[1] + c[3] + 1.));
        let mut v = self.sheet_view_options();
        v.extend(self.view_options());
        self.open_menu(x, y, v);
    }
    pub(super) fn shared_event(&mut self, m: Message) {
        match m {
            Message::Gone(v) => self.recent_gone(v),
            Message::Preview(path, t) => self.preview_ready(path, t),
            Message::Mail(id, f, r) => self.mail_done(id, f, r),
            Message::Lighter(n, r) => self.lighter_done(n, r),
            Message::CutOut(tab, n, r) => self.give_dialog(tab, Box::new((n, r))),
            Message::Master(id, r) => self.master_done(id, r),
            Message::Slides(asked, e) => self.read_to_edit_done(asked, *e),
        }
    }
    /// Keys for our panels, which take them all.
    pub(super) fn shared_panel_key(&mut self, k: Key, m: Mods, _text: Option<&str>) -> Option<Option<WindowCommand>> {
        if self.shared.recent.is_some() {
            self.recent_key(k);
            return Some(None);
        }
        if self.palette_list_key(k) || self.guide_key(k, m) {
            return Some(None);
        }
        if self.palette_key(k, m) {
            self.open_palette();
            return Some(None);
        }
        None
    }
    pub(super) fn shared_wheel(&mut self, dy: f64) -> bool {
        if self.shared.recent.is_some() {
            self.recent_wheel(dy);
            return true;
        }
        self.palette_wheel(dy)
    }
    pub(super) fn paint_shared(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        self.paint_recent(o, aw, ah, t);
    }
    /// Before the window closes.
    pub(crate) fn shared_exit(&mut self) {
        self.shared.zoom.remember();
    }
}
