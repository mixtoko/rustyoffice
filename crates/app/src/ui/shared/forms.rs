//! Forms in text documents: a click ticks a box, opens a list or a date, Tab goes from one field
//! to the next, and the Insert menu creates the basic ones.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use document::edit::forms::{FormField, FormKind, FormValue};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Op {
    /// The Insert menu for fields.
    Menu,
    New(New),
    /// One of the options of the field at the cursor.
    Pick(u16),
    /// The name and the options of the field at the cursor.
    Properties,
    Remove,
    Next(bool),
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum New {
    Text,
    Check,
    List,
    Combo,
    Date,
}

/// Days since 1970 of a date written as people write it here (`21/12/2026`) or as `2026-12-21`.
pub(in crate::ui) fn read_date(s: &str) -> Option<i64> {
    let v: Vec<i64> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [a, b, c] = v[..] else { return None };
    let month_first = picture().starts_with('M');
    let (y, m, d) = if a > 31 { (a, b, c) } else if month_first { (c, a, b) } else { (c, b, a) };
    let y = if y < 100 { y + 2000 } else { y };
    let days = document::fields::days(y, m, d)?;
    (1601..10_000).contains(&y).then_some(days)
}
/// The short date of the regional settings, as Word writes its pictures.
fn picture() -> String {
    ooxml::regional::current().short_date.replace('m', "M")
}
fn today() -> i64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |x| x.as_secs()) as i64;
    (s + ooxml::local_utc_offset(s)).div_euclid(86_400)
}
pub(in crate::ui) fn date_text(days: i64) -> String {
    document::fields::format_date(days * 86_400, &picture(), "es")
}

/// `lunes, 21 diciembre 2026`, with the names of the regional settings.
fn in_words(days: i64) -> String {
    let c = ooxml::regional::current();
    let part = |p: &str| document::fields::format_date(days * 86_400, p, "es");
    let month = part("M").parse::<usize>().unwrap_or(1);
    format!("{}, {} {} {}", c.days[(days + 4).rem_euclid(7) as usize], part("d"), c.month_name(month - 1, true), part("yyyy"))
}

impl App {
    /// The field at the cursor of the text document in view.
    fn form_here(&self) -> Option<FormField> {
        let View::Word(v) = self.view()? else { return None };
        let e = v.editor()?;
        // A field that is selected ends where the next one can begin.
        e.form_at(e.normalized(v.current_selection()?).0)
    }
    fn cursor_at(&self, p: document::edit::TextPos) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.current_selection() == Some((p, p)))
    }
    fn forms_only(&self) -> bool {
        matches!(self.view(), Some(View::Word(v)) if v.editor().is_some_and(|e| e.forms_only()))
    }
    fn set_field(&mut self, f: &FormField, x: FormValue) {
        self.edit_word(|e, _| e.set_form(f, x));
    }
    /// After a click has put the cursor somewhere.
    pub(in crate::ui) fn form_click(&mut self, x: f32, y: f32) {
        let on = matches!(self.view(), Some(View::Word(v)) if v.over_text(x, y) && !v.has_selection() && v.document().is_some_and(|d| d.forms));
        if let Some(f) = self.form_here().filter(|_| on) {
            self.use_form(&f, (x, y));
        }
    }
    /// What a click, or the space bar, does on a field.
    fn use_form(&mut self, f: &FormField, at: (f32, f32)) {
        if f.locked {
            return;
        }
        match &f.kind {
            FormKind::Check(b) => self.set_field(f, FormValue::Check(!b)),
            FormKind::List { items, .. } if !items.is_empty() => {
                let v = items.iter().enumerate().map(|(i, s)| op(s.clone(), "", Action::Shared(Cmd::Form(Op::Pick(i as u16))))).collect();
                self.select_form(f);
                self.shared.field = Some(f.clone());
                self.open_menu(at.0, at.1 + 10., v);
            }
            FormKind::Date { .. } => {
                self.select_form(f);
                self.open_dialog(Box::new(AskDate(f.clone())), vec![(1, date_text(today()))], 1);
            }
            _ if f.hint => self.select_form(f),
            _ => {}
        }
    }
    fn select_form(&mut self, f: &FormField) {
        let s = (f.start, f.end);
        self.in_word(|v, _| {
            v.go_to_pos(s);
            Ok(())
        });
    }
    /// Keys that mean something else in a form. Whether it was one of them.
    pub(in crate::ui) fn form_key(&mut self, k: Key, m: Mods) -> bool {
        if m.ctrl || !matches!(k, Key::Tab | Key::Enter | Key::Down | Key::Char(' ')) {
            return false;
        }
        if !matches!(self.view(), Some(View::Word(v)) if v.document().is_some_and(|d| d.forms)) {
            return false;
        }
        let here = self.form_here();
        let only = self.forms_only();
        match k {
            Key::Tab if !m.alt && (only || here.is_some()) => {
                self.next_form(m.shift);
                true
            }
            Key::Enter if only && !m.shift => {
                match here.filter(|f| matches!(f.kind, FormKind::List { .. } | FormKind::Date { .. })) {
                    Some(f) => self.use_form(&f, self.form_place()),
                    None => self.next_form(false),
                }
                true
            }
            Key::Down if !m.alt => false,
            // After a field that is not typed in, a space is what follows it.
            Key::Char(' ') if !only && here.as_ref().is_some_and(|f| self.cursor_at(f.end)) => false,
            Key::Down | Key::Char(' ') => match here.filter(|f| !f.kind.typed() || k == Key::Down) {
                Some(f) => {
                    self.use_form(&f, self.form_place());
                    true
                }
                None => false,
            },
            _ => false,
        }
    }
    /// The first key of a form that has just been opened goes to its first field. Whether that was all.
    pub(in crate::ui) fn begin_form(&mut self, k: Key, m: Mods) -> bool {
        if !self.forms_only() {
            return false;
        }
        match self.form_here() {
            Some(f) => self.select_form(&f),
            None => self.next_form(false),
        }
        matches!(k, Key::Tab | Key::Enter) || self.form_key(k, m)
    }
    /// Under the cursor, for a menu opened with the keyboard.
    fn form_place(&self) -> (f32, f32) {
        match self.view() {
            Some(View::Word(v)) => v.cursor_screen().unwrap_or(self.mouse),
            _ => self.mouse,
        }
    }
    /// The cursor goes out of the field it is in, which gets its format.
    pub(in crate::ui) fn leave_form(&mut self) {
        let new = match self.view() {
            Some(View::Word(v)) => v.editor().zip(v.current_selection()).and_then(|(e, s)| e.form_with_format(e.normalized(s))),
            _ => None,
        };
        if let Some((f, t)) = new {
            self.set_field(&f, FormValue::Text(t));
        }
    }
    fn next_form(&mut self, back: bool) {
        if self.prepare_word().is_err() {
            return;
        }
        self.leave_form();
        let next = match self.view() {
            Some(View::Word(v)) => v.editor().and_then(|e| e.next_form(v.current_selection().unwrap_or((e.start(), e.start())), back)),
            _ => None,
        };
        match next {
            Some(f) => self.select_form(&f),
            None => self.notify("No hay campos que rellenar"),
        }
    }
    pub(super) fn form_op(&mut self, o: Op) {
        match o {
            Op::Menu => {
                let (x, y) = self.menu_pos;
                let new = |n| Action::Shared(Cmd::Form(Op::New(n)));
                let mut v = vec![op("Campo de texto", "", new(New::Text)), op("Casilla", "", new(New::Check)), op("Lista desplegable…", "", new(New::List)), op("Cuadro combinado…", "", new(New::Combo)), op("Fecha", "", new(New::Date))];
                v.extend([rule(), op("Campo siguiente", "", Action::Shared(Cmd::Form(Op::Next(false))))]);
                self.open_menu(x, y, v);
            }
            Op::New(n) => {
                let kind = match n {
                    New::Text => FormKind::Text,
                    New::Check => FormKind::Check(false),
                    New::Date => FormKind::Date { picture: picture(), language: ooxml::regional::current().code.into() },
                    New::List | New::Combo => return self.open_dialog(Box::new(List { field: None, free: n == New::Combo }), vec![(1, String::new()), (2, String::new())], 1),
                };
                self.edit_word(|e, s| e.insert_form(s, "", &kind));
            }
            Op::Pick(i) => {
                // The one the menu was opened for.
                if let Some(f) = self.shared.field.take() {
                    self.set_field(&f, FormValue::Item(i as usize));
                }
            }
            Op::Properties => {
                let Some(f) = self.form_here() else { return };
                let items = if let FormKind::List { items, .. } = &f.kind { items.join("\n") } else { String::new() };
                let fields = vec![(1, f.name.clone()), (2, items)];
                self.open_dialog(Box::new(List { free: false, field: Some(f) }), fields, 1);
            }
            Op::Remove => {
                if let Some(f) = self.form_here() {
                    self.edit_word(|e, _| e.remove_form(&f));
                }
            }
            Op::Next(back) => self.next_form(back),
        }
    }
    /// For the context menu of a text document.
    pub(in crate::ui) fn form_options(&self) -> Vec<bar::Choice> {
        let Some(f) = self.form_here().filter(|_| !self.forms_only()) else { return vec![] };
        let own = |o| Action::Shared(Cmd::Form(o));
        let mut v = vec![rule()];
        if !f.legacy {
            v.push(op("Propiedades del campo…", "", own(Op::Properties)));
        }
        v.push(op("Quitar el campo", "", own(Op::Remove)));
        v
    }
}

/// Name and options of a list, new or already there.
struct List {
    field: Option<FormField>,
    free: bool,
}
impl List {
    fn has_items(&self) -> bool {
        self.field.as_ref().is_none_or(|f| matches!(f.kind, FormKind::List { .. }))
    }
}
impl Content for List {
    fn title(&self) -> String {
        if self.field.is_some() { "Propiedades del campo" } else { "Lista desplegable" }.into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![vec![Control::Column(90., vec![vec![Control::Label("Nombre".into())]]), Control::TextField { id: 1, width: 296. }]];
        if self.has_items() {
            v.push(vec![Control::Label("Opciones, una en cada línea".into())]);
            v.push(vec![Control::Lines { id: 2, width: 386., rows: 8 }]);
        }
        v
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let items: Vec<String> = d.text(2).lines().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if self.has_items() && items.is_empty() {
            return Err("Escribe al menos una opción".into());
        }
        let name = d.text(1).to_string();
        match &self.field {
            Some(f) => app.edit_word(|e, _| e.change_form(f, &name, self.has_items().then_some(&items[..]))),
            None => {
                let kind = FormKind::List { items, free: self.free };
                app.edit_word(|e, s| e.insert_form(s, &name, &kind));
            }
        }
        Ok(())
    }
}

struct AskDate(FormField);
impl Content for AskDate {
    fn title(&self) -> String {
        "Fecha".into()
    }
    fn width(&self) -> f32 {
        380.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let day = read_date(d.text(1)).map_or(String::new(), in_words);
        vec![
            vec![Control::TextField { id: 1, width: 130. }, Control::Button { id: 2, text: "‹".into() }, Control::Button { id: 3, text: "›".into() }, Control::Button { id: 4, text: "Hoy".into() }],
            vec![Control::Muted(day)],
        ]
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        let now = read_date(d.text(1)).unwrap_or(today());
        let n = match a {
            Act::Button(2) => now - 1,
            Act::Button(3) => now + 1,
            Act::Button(4) => today(),
            _ => return,
        };
        d.set(1, &date_text(n));
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let n = read_date(d.text(1)).ok_or("Eso no es una fecha")?;
        app.set_field(&self.0, FormValue::Date(n));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn write(b: &mut Bench, s: &str) {
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    }
    fn text(b: &Bench) -> String {
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let e = v.editor().unwrap();
        e.logical(e.start().p)
    }
    fn new(b: &mut Bench, n: New) {
        b.app.make(Action::Shared(Cmd::Form(Op::New(n))));
        b.paint();
    }
    #[test]
    fn dates_as_written() {
        let _ = ooxml::regional::current();
        assert_eq!(read_date("2026-12-21"), Some(20_808));
        assert_eq!(read_date(&date_text(20_808)), Some(20_808));
        assert_eq!(in_words(20_808).split(' ').nth(1), Some("21"));
        assert!(read_date("31/2/2026").is_none() && read_date("hola").is_none() && read_date("1/2").is_none());
    }
    #[test]
    fn create_and_fill_in() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "N: ");
        new(&mut b, New::Text);
        // The new one is chosen: what is typed takes its place.
        write(&mut b, "Ana");
        b.key(Key::End, false);
        b.key(Key::End, false);
        assert_eq!(text(&b), "N: Ana ");
        b.key(Key::Right, false);
        write(&mut b, " ");
        new(&mut b, New::Check);
        assert_eq!(text(&b), "N: Ana  ☐");
        // Once it is chosen the space bar ticks it, and Tab goes round.
        b.key(Key::Tab, false);
        b.key(Key::Tab, false);
        b.key(Key::Char(' '), false);
        assert_eq!(text(&b), "N: Ana  ☒");
        b.key(Key::Tab, false);
        write(&mut b, "Eva");
        assert_eq!(text(&b), "N: Eva  ☒");
        // A click on it, where it is on the page.
        b.key(Key::Tab, false);
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let (x, y) = v.cursor_screen().unwrap();
        b.click(x - 4., y);
        assert_eq!(text(&b), "N: Eva  ☐");
        // Right after it, a space is the start of its label.
        b.key(Key::End, false);
        write(&mut b, " Sí");
        assert_eq!(text(&b), "N: Eva  ☐ Sí");
    }
    /// A form that has just been opened: the first Tab goes to its first field.
    #[test]
    fn the_first_key_of_a_protected_form() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        write(&mut b, "N: ");
        new(&mut b, New::Text);
        b.app.edit_word(|e, s| e.protect(s, ooxml::protection::Allows::Forms, ""));
        let bytes = b.app.tabs[0].bytes().unwrap();
        let dir = testdir::TempDir::new("protected-form");
        std::fs::create_dir_all(&*dir).unwrap();
        let f = dir.join("f.docx");
        std::fs::write(&f, bytes).unwrap();
        let mut b = Bench::new();
        b.app.open(f);
        b.wait();
        b.key(Key::Tab, false);
        write(&mut b, "Ana");
        assert!(text(&b).starts_with("N: Ana"), "{}", text(&b));
    }
    #[test]
    fn lists_and_dates() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        new(&mut b, New::List);
        b.key(Key::Tab, false);
        write(&mut b, "Uno");
        b.key(Key::Enter, false);
        write(&mut b, "Dos");
        b.key(Key::Enter, true);
        assert!(b.app.dialog.is_none());
        b.app.key(Key::Down, Mods { alt: true, ..Default::default() }, None);
        b.paint();
        b.action(Action::Shared(Cmd::Form(Op::Pick(1))));
        assert_eq!(text(&b), "Dos ");
        b.key(Key::End, false);
        new(&mut b, New::Date);
        b.app.key(Key::Down, Mods { alt: true, ..Default::default() }, None);
        b.key(Key::Enter, false);
        assert_eq!(text(&b), format!("Dos {} ", date_text(today())));
    }
    #[test]
    fn a_list_right_before_another() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.paint();
        let kind = |v: [&str; 2]| FormKind::List { items: v.map(String::from).to_vec(), free: false };
        // The second goes first, and then the other one before it.
        for k in [kind(["c", "d"]), kind(["a", "b"])] {
            b.app.edit_word(|e, _| {
                let s = e.start();
                e.insert_form((s, s), "", &k)
            });
        }
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let e = v.editor().unwrap();
        let first = e.form_at(e.start()).unwrap();
        assert!(e.form_at(first.end).is_some_and(|f| f.id != first.id), "they are together: {:?}", text(&b));
        b.app.select_form(&first);
        b.app.key(Key::Down, Mods { alt: true, ..Default::default() }, None);
        b.paint();
        b.action(Action::Shared(Cmd::Form(Op::Pick(1))));
        assert!(text(&b).starts_with('b') && !text(&b).contains('d'), "{}", text(&b));
    }
    /// Going out of an old field that asks for a number, with the keyboard or with the mouse.
    #[test]
    fn leaving_a_field_gives_it_its_format() {
        let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
        let field = "<w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"n\"/><w:enabled/><w:textInput><w:type w:val=\"number\"/><w:format w:val=\"0.00\"/></w:textInput></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMTEXT </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";
        let mut q = document::blank::template();
        q.set("word/document.xml", format!("<w:document {ns}><w:body><w:p>{field}<w:r><w:t xml:space=\"preserve\"> </w:t></w:r>{field}<w:r><w:t xml:space=\"preserve\"> fin</w:t></w:r></w:p><w:sectPr/></w:body></w:document>").into_bytes());
        q.set("word/settings.xml", format!("<w:settings {ns}><w:documentProtection w:edit=\"forms\" w:enforcement=\"1\"/></w:settings>").into_bytes());
        let r = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
        q.set("word/_rels/document.xml.rels", r.replace("</Relationships>", "<Relationship Id=\"rId9\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/></Relationships>").into_bytes());
        let d = testdir::shared_file("form-formats");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let file = d.join("f.docx");
        std::fs::write(&file, q.write().unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.open(file);
        b.wait();
        b.paint();
        let decimal = ooxml::regional::current().decimal;
        let seen = |s: &str| s.replace(',', &decimal.to_string());
        // From one to the other, writing over what each had.
        let first = |b: &Bench| text(b).split(' ').next().unwrap().to_string();
        b.app.prepare_word().unwrap();
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let f = v.editor().and_then(|e| e.form_at(e.start())).unwrap();
        b.app.select_form(&f);
        write(&mut b, "7");
        assert_eq!(first(&b), "7", "not while it is being written");
        b.key(Key::Tab, false);
        assert_eq!(first(&b), seen("7,00"));
        write(&mut b, "25");
        assert_eq!(text(&b), seen("7,00 25 fin"));
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let (x, y) = v.cursor_screen().unwrap();
        b.click(x + 60., y + 60.);
        assert_eq!(text(&b), seen("7,00 25,00 fin"));
        let _ = std::fs::remove_dir_all(d);
    }
}
