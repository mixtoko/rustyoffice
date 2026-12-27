//! What hands do without thinking in LibreOffice, Word and Excel, and has no other place: old
//! shortcuts, the selection that grows with the arrows (F8), and the parts of the status bar.
use super::writer::Extra;
use super::writer_layout::Am;
use super::*;
use ::spreadsheet::{Range, MAX_COLS, MAX_ROWS};

mod menus;
pub(super) use menus::of_a_field;

/// Something a key or a click of these does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Habit {
    /// F8: until it is pressed again, moving selects.
    Extend,
    /// Searches again for the last thing that was looked for, even if the box is closed.
    FindAgain,
    // Text documents.
    /// Insert: what is typed goes over what there is.
    Overtype,
    /// To where the last change was, and from there to the one before.
    LastChange,
    Fields,
    ExpandText,
    /// Edits the header, or the footer with `true`; there already, back to the text.
    PageEdge(bool),
    Page(bool),
    /// To the end of the sentence, or to its start with `true`.
    DeleteSentence(bool),
    CodeOfCharacter,
    /// One of [`CHARACTERS`].
    Character(u8),
    NextObject,
    ObjectSize,
    // Sheets.
    /// Up to the last column with something, selecting with `true`.
    LastColumn(bool),
    ShowCell,
    OneCell,
    /// The cells its formula reads, or those that read it with `false`.
    Precedents(bool),
    WholeArray,
    CopyAbove,
    InputLine,
    Styles,
    Sideways(bool),
    Group(bool),
    /// What the status bar computes: the menu, and one of [`SUMS`].
    SumsMenu,
    Sums(u8),
    SheetsMenu,
    // Slides.
    Front(bool),
    /// Up or down a level, in the outline.
    OutlineLevel(bool),
    // Of the menus of the right button.
    /// Ctrl and this letter, for whoever has the keyboard.
    FieldKey(char),
    PastesMenu,
    PasteOnly(u8),
    CellList,
    DuplicateSheet,
    /// From the mark of a note to its text, and back.
    Note,
}
pub(super) const fn habit(h: Habit) -> Action {
    Action::Habit(h)
}
/// Spaces and hyphens without a key.
const CHARACTERS: [&str; 4] = ["\u{202F}", "\u{200B}", "\u{A0}", "\u{2011}"];
/// Cells of other formulas that are selected, at most.
const MOST: usize = 500;

/// What the status bar can say of the selection, as its menu names it.
const SUMS: [&str; 6] = ["Promedio", "Recuento", "Recuento de números", "Mínimo", "Máximo", "Suma"];
/// Setting with those that are shown, as a number with a bit for each.
const SUMS_KEY: &str = "barra_calculos";
/// Average, count and sum.
pub(crate) const USUAL_SUMS: u8 = 0b10_0011;

#[derive(Default)]
pub(super) struct State {
    /// The tab where moving selects.
    extend: Option<u64>,
    /// In the texts, typing goes over what there is.
    pub overtype: bool,
    /// What was looked for when the box was closed.
    pub last_query: String,
    /// The values are pasted at once, without asking what to paste.
    pub values_now: bool,
    /// It is in the box again, and nobody has asked to go to it yet.
    pub offered: bool,
    /// The result in turn is the first one from the cursor, and nobody has gone to it yet.
    pub first_hit: bool,
    sums: Option<u8>,
    /// The status bar of a sheet: its top, where the tabs end and where the right side starts.
    pub footer: (f32, f32, f32),
}

/// The keys that do the same as another one everywhere: those of before Ctrl+C.
pub(super) fn same_key(k: Key, m: Mods) -> Option<(Key, Mods)> {
    let ctrl = Mods { ctrl: true, ..Default::default() };
    let c = match (k, m.ctrl, m.shift, m.alt) {
        (Key::Insert, true, false, false) => 'c',
        (Key::Insert, false, true, false) => 'v',
        (Key::Delete, false, true, false) => 'x',
        (Key::F4, true, false, false) => 'w',
        (Key::Backspace, false, false, true) => 'z',
        _ => return None,
    };
    Some((Key::Char(c), ctrl))
}
pub(super) fn moves(k: Key) -> bool {
    matches!(k, Key::Left | Key::Right | Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Home | Key::End)
}

impl App {
    /// Whether moving selects, in the document in view.
    pub(super) fn extends(&self) -> bool {
        self.habits.extend.is_some() && self.habits.extend == self.tabs.get(self.current).map(|p| p.id)
    }
    /// The modifiers a click has with F8.
    pub(super) fn extended_click(&self, x: f32, y: f32, m: Mods) -> Mods {
        let on = self.extends() && !m.ctrl && !m.alt && inside(self.content, x, y) && self.area(x, y).is_none() && !self.is_editing() && !self.writes_in_shape();
        Mods { shift: m.shift || on, ..m }
    }
    /// The same for a key; what is not a move ends it. `Err` if the key was only for that.
    pub(super) fn extended_key(&mut self, k: Key, m: Mods) -> Result<Mods, ()> {
        if self.habits.extend.is_none() || self.focus.is_some() || self.is_editing() || self.writes_in_shape() || self.modal() || self.layout_dialog_open() {
            return Ok(m);
        }
        if moves(k) && !m.alt && self.extends() {
            return Ok(Mods { shift: true, ..m });
        }
        // F8 sees to itself; the page keys with Ctrl go to another sheet.
        if k != Key::F8 {
            self.habits.extend = None;
            if k == Key::Esc {
                return Err(());
            }
        }
        Ok(m)
    }
    /// A control over the cells has the keyboard, and the moves are its own.
    pub(super) fn control_held(&mut self, k: Key, m: Mods) -> bool {
        moves(k) && !m.ctrl && self.sheet_view().is_some_and(|v| v.held_control().is_some())
    }
    /// The shortcuts of these, before any other use of their keys.
    pub(super) fn habit_key(&mut self, k: Key, m: Mods) -> Option<Option<WindowCommand>> {
        if self.focus.is_some() || self.is_editing() || self.control_held(k, m) {
            return None;
        }
        // Nothing chosen: a text box is drawn.
        if k == Key::F2 && m == Mods::default() && self.slides().is_some_and(|v| v.on_slides() && v.sel.is_empty() && v.text.is_none() && v.notes_field.is_none()) {
            return Some(self.impress_op(impress::Op::Extra(impress::OpX::Place(impress::TEXT_BOX))));
        }
        let k = match k {
            // With Shift, as a Spanish keyboard sends them.
            Key::Char('*') if m.ctrl && m.shift && self.is_presentation() => Key::Char('+'),
            Key::Char('_') if m.ctrl && m.shift && self.is_presentation() => Key::Char('-'),
            k => k,
        };
        // Signs that need Shift in some keyboards.
        let sign = matches!(k, Key::Char(c) if c.is_ascii_punctuation()) && m.shift;
        let plain = Mods { shift: false, ..m };
        let a = self.key_document(k, m).or_else(|| self.key_document(k, plain).filter(|a| sign && matches!(a, Action::Habit(_))))?;
        match a {
            Action::Habit(Habit::NextObject | Habit::ObjectSize) if !self.is_word_layout() => None,
            // Writing in a shape, these are characters.
            Action::Habit(Habit::Front(front)) if self.slides().is_some_and(|v| v.text.is_some()) => {
                if front {
                    return Some(self.make(Action::Zoom(1)));
                }
                self.write_character(CHARACTERS[3]);
                Some(None)
            }
            // Nothing to bring to the front: it is the zoom, as with other keyboards.
            Action::Habit(Habit::Front(front)) if self.slides().is_none_or(|v| v.sel.is_empty()) => Some(self.make(Action::Zoom(if front { 1 } else { -1 }))),
            Action::Habit(_) => Some(self.make(a)),
            // These two have other uses with any modifiers.
            _ if matches!(k, Key::F5 | Key::F7) && m != Mods::default() => Some(self.make(a)),
            _ => None,
        }
    }
    pub(super) fn habit(&mut self, h: Habit) -> Option<WindowCommand> {
        // They are for the cells: the text of a shape is left first.
        if !matches!(h, Habit::FieldKey(_) | Habit::Overtype) && !self.leave_shape_text() {
            return None;
        }
        match h {
            Habit::Extend => {
                let id = self.tabs.get(self.current).map(|p| p.id);
                self.habits.extend = if self.extends() { None } else { id };
            }
            Habit::FindAgain => {
                if self.query.is_none() {
                    let s = self.habits.last_query.clone();
                    self.make(Action::Find);
                    if s.is_empty() || self.query.is_none() {
                        return None;
                    }
                    self.query = Some(TextField::new(&s));
                    // The keys go on in the document.
                    self.focus = None;
                    self.find_again();
                    self.habits.first_hit &= !self.was_on_hit();
                }
                self.go_to_hit(1);
            }
            Habit::Overtype => self.habits.overtype ^= true,
            Habit::LastChange => {
                if self.prepared_word().is_some_and(|v| !v.to_last_change()) {
                    self.notify("Aún no se ha cambiado nada en este documento");
                }
            }
            Habit::Fields => return self.order_now(Action::Writer(Extra::FieldsMenu)),
            Habit::Styles => return self.order_now(Action::StylesMenu),
            Habit::ExpandText => self.expand_autotext(),
            Habit::PageEdge(footer) => self.edit_page_edge(footer),
            Habit::Page(forward) => {
                self.in_word(|v, _| {
                    let now = v.cursor_page() - 1;
                    v.cursor_to_page(if forward { (now + 1).min(v.pages.len().saturating_sub(1)) } else { now.saturating_sub(1) });
                    Ok(())
                });
            }
            Habit::DeleteSentence(back) => {
                if let Some(s) = self.prepared_word().and_then(|v| v.rest_of_sentence(back)).filter(|s| s.0 != s.1) {
                    self.edit_word(|e, _| if back { e.delete(s) } else { e.delete_onwards(s) });
                }
            }
            Habit::CodeOfCharacter => self.swap_code(),
            Habit::Character(i) => self.write_character(CHARACTERS.get(i as usize)?),
            Habit::NextObject => {
                if self.object_selected() {
                    self.next_object(false);
                } else if let Some(o) = self.prepared_word().and_then(|v| v.first_object()) {
                    if let Some(v) = self.vw_layout() {
                        v.reveal_object(o);
                    }
                    self.leave_chosen(vec![o]);
                } else {
                    self.notify("El documento no tiene imágenes ni otros objetos");
                }
            }
            Habit::ObjectSize => {
                if self.object_selected() {
                    self.object_cmd(Am::Size);
                } else {
                    return self.make(Action::Shared(shared::Cmd::Repeat));
                }
            }
            Habit::LastColumn(extend) => {
                let v = self.sheet_view()?;
                let c = v.sheet()?.used.1.saturating_sub(1);
                let f = v.moving_cell().0;
                v.set_cursor(f, c, extend);
            }
            Habit::ShowCell => self.sheet_view()?.focus(),
            Habit::OneCell => {
                let (_, _, (f, c)) = self.active()?;
                self.sheet_view()?.choose(Range::single(f, c));
            }
            Habit::Precedents(back) => self.choose_related(back),
            Habit::WholeArray => {
                let (_, _, (f, c)) = self.active()?;
                let v = self.sheet_view()?;
                match v.sheet()?.array(f, c).map(|a| a.range) {
                    Some(r) => v.choose(r),
                    None => self.notify("Esta celda no es de una fórmula matricial"),
                }
            }
            Habit::CopyAbove => {
                let (_, _, (f, c)) = self.active()?;
                let v = self.sheet_view()?;
                let h = v.sheet()?;
                let s = arrays::edited(&v.workbook, &h, f.checked_sub(1)?, c);
                if !s.is_empty() {
                    self.start_cell(Some(&s));
                }
            }
            Habit::InputLine => {
                if self.start_cell(None) {
                    self.type_in_bar(true);
                }
            }
            Habit::Sideways(forward) => self.sheet_view()?.page_sideways(forward),
            Habit::Group(on) => {
                let (_, r, _) = self.active()?;
                let (columns, rows) = (r.f0 == 0 && r.f1 == MAX_ROWS - 1, r.c0 == 0 && r.c1 == MAX_COLS - 1);
                if columns != rows {
                    self.group(rows, on);
                    return None;
                }
                use data::DataAction as Da;
                let v = if on {
                    vec![op("Agrupar filas", "", Action::Data(Da::Group(true))), op("Agrupar columnas", "", Action::Data(Da::Group(false)))]
                } else {
                    vec![op("Desagrupar filas", "", Action::Data(Da::Ungroup(true))), op("Desagrupar columnas", "", Action::Data(Da::Ungroup(false)))]
                };
                let (x, y) = self.cell_corner();
                self.open_menu(x, y, v);
            }
            Habit::SumsMenu => {
                let on = self.sums();
                let v = SUMS.iter().enumerate().map(|(i, s)| op(format!("{}{}", if on & 1 << i != 0 { "✓ " } else { "     " }, crate::lang::tr(s)), "", habit(Habit::Sums(i as u8)))).collect();
                self.open_menu(self.mouse.0, self.mouse.1, v);
            }
            Habit::Sums(i) => {
                let v = self.sums() ^ 1 << i.min(5);
                self.habits.sums = Some(v);
                self.summary = None;
                if let Err(e) = crate::settings::change(|s| s.set(SUMS_KEY, v.to_string())) {
                    self.notify(e);
                }
            }
            Habit::SheetsMenu => {
                let v = self.sheet_view()?;
                let now = v.idx;
                let all = v.workbook.sheets.iter().enumerate().filter(|h| !h.1.hidden).map(|(i, h)| op(format!("{}{}", if i == now { "✓ " } else { "     " }, h.name), "", Action::Sheet(i))).collect();
                self.open_menu(self.mouse.0, self.mouse.1, all);
            }
            Habit::FieldKey(c) => return self.key(Key::Char(c), Mods { ctrl: true, ..Default::default() }, None),
            Habit::PastesMenu => self.pastes_menu(),
            Habit::PasteOnly(i) => self.paste_only(i),
            Habit::CellList => self.open_cell_list(),
            Habit::DuplicateSheet => self.duplicate_sheet(),
            Habit::Note => self.go_to_note(),
            Habit::OutlineLevel(up) => return self.key(Key::Tab, Mods { shift: up, ..Default::default() }, None),
            Habit::Front(front) => return self.impress_op(impress::Op::ToFront(front)),
        }
        None
    }
    /// The text in view with its editor, which some of these need.
    fn prepared_word(&mut self) -> Option<&mut WordView> {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        self.vw_layout()
    }
    fn write_character(&mut self, c: &str) {
        if self.is_word_layout() {
            self.in_word(|v, f| v.write(f, c));
        } else if self.slides().is_some_and(|v| v.text.is_some() || v.notes_field.is_some()) {
            self.paste_slides(c, true);
        }
    }
    fn swap_code(&mut self) {
        let Some(v) = self.prepared_word() else { return };
        let Some(s) = v.current_selection() else { return };
        let end = v.with_editor(|e| e.normalized(s).1).unwrap_or(s.1);
        let before = v.with_editor(|e| e.text_before(end)).unwrap_or_default();
        let Some((n, new)) = crate::word_view::habits::swap_code(&before) else { return };
        let from = document::edit::TextPos { i: end.i - n as u32, ..end };
        self.in_word(|v, f| {
            v.close_group();
            v.go_to_pos((from, end));
            v.write(f, &new)?;
            v.close_group();
            Ok(())
        });
    }
    /// Selects the cells a formula reads or those that read this one; if they are all in another
    /// sheet, it goes there.
    fn choose_related(&mut self, back: bool) {
        let Some((i, _, (f, c))) = self.active() else { return };
        let all: Vec<(usize, Range)> = if back {
            let Some(v) = self.sheet_view() else { return };
            v.workbook.precedents(i, f, c)
        } else {
            if !self.can_edit() {
                return;
            }
            match self.tabs.get_mut(self.current).map(|p| (&p.view, &mut p.editor)) {
                Some((View::Sheet(v), Some(e))) => e.dependents(&v.workbook, i, f, c).into_iter().map(|q| (q.0, Range::single(q.1, q.2))).collect(),
                _ => return,
            }
        };
        let Some(first) = all.iter().find(|x| x.0 == i).or(all.first()).map(|x| x.0) else {
            return self.notify(if back { "Esta celda no usa otras" } else { "Ninguna fórmula usa esta celda" });
        };
        if let Some(v) = self.sheet_view() {
            if first != i {
                v.go_to_sheet(first);
            }
            v.choose_all(all.into_iter().filter(|x| x.0 == first).map(|x| x.1).take(MOST).collect());
        }
    }
    /// Under the cell of the cursor.
    fn cell_corner(&mut self) -> (f32, f32) {
        let mouse = self.mouse;
        let Some((_, _, (f, c))) = self.active() else { return mouse };
        let Some(v) = self.sheet_view() else { return mouse };
        let b = v.seen(v.bbox(Range::single(f, c)));
        (b[0], b[1] + b[3])
    }

    // ---------- Status bar ----------

    pub(super) fn sums(&mut self) -> u8 {
        *self.habits.sums.get_or_insert_with(|| crate::settings::current().value(SUMS_KEY).and_then(|v| v.parse().ok()).unwrap_or(USUAL_SUMS) & 0b11_1111)
    }
    /// The page and the words of the document, which take where they go to; `false` if there is no
    /// room for them as buttons.
    pub(super) fn paint_places(&mut self, o: &mut Vec<Command>, place: &str, count: Option<&str>, right: f32, y: f32, t: &Theme) -> bool {
        use super::writer_layout::tools::Tool;
        let word = self.is_word_layout();
        let to = match self.view() {
            Some(View::Word(_)) if word => Action::WriterLayout(Am::Tool(Tool::GoToPage)),
            Some(View::Slides(v)) if !v.in_master() => impress::deck::deck(impress::DeckCmd::GoTo),
            _ => return false,
        };
        let w = |a: &mut App, s: &str| a.raw_width(s, SIZE, false) + 20.;
        let needs = w(self, place) + count.map_or(0., |c| w(self, c));
        if 2. + needs > right {
            return false;
        }
        let mut x = 2.;
        x += self.button(o, place, x, y + 1., FOOTER_HEIGHT - 2., to, t);
        if let Some(c) = count {
            x += self.button(o, c, x, y + 1., FOOTER_HEIGHT - 2., Action::WriterLayout(Am::Tool(Tool::WordCount)), t);
        }
        if word {
            // The language of the text at the cursor: it is chosen from here.
            let lang = self.text_view().and_then(|v| {
                let p = v.cursor_pos()?;
                let e = v.editor()?;
                // Without its own, the one it is checked with; none if it is not checked.
                let checked = || e.paragraph(p.p).is_some_and(|x| x.chunks.iter().map(|c| c.prop.lang).chain(x.chunks.is_empty().then_some(x.end.lang)).all(|l| l != document::lang::NO_PROOFING));
                e.language_at(p).or_else(|| checked().then(|| v.misspellings.usual().to_string()))
            });
            if let Some(s) = lang.map(|l| spelling::lang_name(&l)) {
                if x + w(self, &s) < right {
                    self.button(o, &s, x, y + 1., FOOTER_HEIGHT - 2., Action::WriterLayout(Am::Tool(Tool::LanguageMenu)), t);
                }
            }
        }
        true
    }
    /// The signs that moving selects and that typing goes over what there is; a click ends each.
    /// Returns what they take.
    pub(super) fn paint_extend(&mut self, o: &mut Vec<Command>, right: f32, y: f32, t: &Theme) -> f32 {
        let mut all = 0.;
        for (on, s, h) in [(self.extends(), "Ampliar selección", Habit::Extend), (self.habits.overtype && self.is_word_layout(), "Sobrescribir", Habit::Overtype)] {
            if !on {
                continue;
            }
            let s = crate::lang::tr(s);
            let w = self.raw_width(s, SIZE, false) + 20.;
            let c = [right - all - w, y + 3., w, FOOTER_HEIGHT - 6.];
            o.push(Command::Rect { x: c[0], y: c[1], w, h: c[3], color: t.accent });
            self.raw_label(o, s, c[0] + 10., y + FOOTER_HEIGHT / 2., SIZE, 0xFFFFFF, false);
            self.areas.push((c, habit(h)));
            all += w + 6.;
        }
        all
    }
    /// The right button on the bars: what each part can show or choose. Whether there was something.
    pub(super) fn bar_context(&mut self, a: Option<Action>, x: f32, y: f32) -> bool {
        let sheet = matches!(self.view(), Some(View::Sheet(_)));
        let zoom = Action::Shared(shared::Cmd::Zoom(shared::zoom::Op::Menu));
        match a {
            Some(Action::Zoom(_) | Action::Fit) => {
                self.make(zoom);
            }
            Some(b) if b == zoom => {
                self.make(zoom);
            }
            Some(Action::ScrollSheetTabs(_) | Action::NewSheet) if sheet && y >= self.habits.footer.0 => {
                self.habit(Habit::SheetsMenu);
            }
            // The rest of the bar of a sheet: at the left, where the tabs are; at the right, the sums.
            None if sheet && y >= self.habits.footer.0 => {
                if x < self.habits.footer.2 {
                    self.open_menu(x, y, vec![op("Insertar hoja", "Mayús+F11", Action::NewSheet), op("Ir a la hoja…", "", habit(Habit::SheetsMenu))]);
                } else {
                    self.habit(Habit::SumsMenu);
                }
            }
            _ => return false,
        }
        true
    }
    /// A double click where there is no tab makes a sheet, as in LibreOffice.
    pub(super) fn double_click_bar(&mut self, x: f32, y: f32) -> bool {
        if !matches!(self.view(), Some(View::Sheet(_))) || y < self.habits.footer.0 || x < self.habits.footer.1 || x >= self.habits.footer.2 {
            return false;
        }
        self.make(Action::NewSheet);
        true
    }
}
