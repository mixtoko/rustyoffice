//! A mail merge as e-mail drafts: one `.eml` file for each record, in a folder. The program sends
//! nothing: they are opened, looked over and sent from an e-mail program.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use document::edit::Editor;
use document::eml::{addresses, Attachment, Draft, Pattern};
use document::merge::Template;

/// What was asked in the dialog.
#[derive(Clone, Default)]
pub(super) struct Mail {
    /// Column with the addresses.
    to: usize,
    subject: String,
    how: How,
    /// The message, when the document goes attached, and the name of the attachment.
    text: String,
    name: String,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum How {
    #[default]
    Text,
    Pdf,
    Docx,
    Odt,
}
const HOWS: [(How, &str); 4] = [
    (How::Text, "En el texto del mensaje"),
    (How::Pdf, "Adjunto, en PDF"),
    (How::Docx, "Adjunto, en DOCX"),
    (How::Odt, "Adjunto, en ODT"),
];
/// Skipped records named in the note.
const NAMED: usize = 5;

/// How many were written, and the records without an address that can be written to.
pub(super) type Written = (usize, Vec<usize>, Vec<String>);

/// Writes the drafts. `advance` says how many are done, and answers whether to go on.
pub(super) fn write(m: &Mail, dir: &Path, p: &Template, d: &Data, rows: &[usize], stop: &AtomicBool, advance: &dyn Fn(usize) -> bool) -> Result<Written, String> {
    let mut fonts = Fonts::default();
    let (subject, text, name) = (Pattern::new(&m.subject, d)?, Pattern::new(&m.text, d)?, Pattern::new(&m.name, d)?);
    let (mut n, mut skipped, mut told) = (0, vec![], vec![]);
    for (i, row) in rows.iter().enumerate() {
        if !advance(i) {
            return Err("cancelado".into());
        }
        let Some(to) = addresses(d.cell(*row, m.to)) else {
            skipped.push(row + 1);
            continue;
        };
        // It is for somebody else.
        let (b, lost) = crate::ui::tools::properties::outgoing(p.generate_held(d, &[*row], &mut |_| true)?);
        if lost.iter().any(|w| w == crate::formats::STILL_THERE) {
            return Err(crate::formats::STILL_THERE.into());
        }
        told = lost;
        let subject = subject.with(d, *row);
        let bytes = if m.how == How::Text {
            let e = Editor::new(b)?;
            let (text, html) = (document::export::plain_text(&e.doc), document::export::html(&e.doc, ""));
            Draft { to: &to, subject: &subject, text: &text, html: Some(&html), attachment: None }.write()
        } else {
            let (ext, mime, bytes) = match m.how {
                How::Pdf => ("pdf", "application/pdf", pdf::create(&threads::pages(b, &mut fonts)?, &subject, stop).ok_or("cancelado")?),
                How::Odt => ("odt", "application/vnd.oasis.opendocument.text", odf::text::from_docx(&b)?.bytes),
                _ => ("docx", "application/vnd.openxmlformats-officedocument.wordprocessingml.document", document::edit::for_word(b)?.0),
            };
            let name = format!("{}.{ext}", name.with(d, *row));
            Draft { to: &to, subject: &subject, text: &text.with(d, *row), html: None, attachment: Some(Attachment { name, mime, bytes }) }.write()
        };
        // The number of the record comes first: no two have the same name.
        let first = to.split([',', '<', '>']).find(|s| s.contains('@') && !s.contains('"')).unwrap_or("").trim();
        let base = format!("{:04} {}", row + 1, first.chars().map(|c| if c.is_ascii_alphanumeric() || "@.-_+".contains(c) { c } else { '_' }).take(80).collect::<String>());
        let path = (1..1000).map(|k| dir.join(if k == 1 { format!("{base}.eml") } else { format!("{base} ({k}).eml") })).find(|p| !p.exists()).ok_or("la carpeta ya tiene demasiados borradores de lo mismo")?;
        ooxml::save_atomic(&path, &bytes).map_err(|e| trf!("no se ha guardado {}: {}", super::name(&path), e))?;
        n += 1;
    }
    advance(rows.len());
    Ok((n, skipped, told))
}
/// What the panel says at the end.
pub(super) fn note(dir: &Path, (n, skipped, told): &Written) -> String {
    let mut s = trf!("Borradores guardados en {}: {}. No se ha enviado nada", name(dir), n);
    if !skipped.is_empty() {
        let mut v = skipped.iter().take(NAMED).map(usize::to_string).collect::<Vec<_>>().join(", ");
        if skipped.len() > NAMED {
            v.push('…');
        }
        s = format!("{}. {s}", trf!("Sin dirección válida: {} (registros {})", skipped.len(), v));
    }
    if !told.is_empty() {
        s = format!("{s}. {}", trf!("Puede faltar algo: {}", crate::formats::joined(told)));
    }
    s
}

const TO: u8 = 1;
const SUBJECT: u8 = 2;
const HOW: u8 = 3;
const NAME: u8 = 4;
const TEXT: u8 = 5;
/// The list of fields next to a field to type in: its number and this.
const FIELD_FOR: u8 = 10;

struct MailDialog {
    names: Vec<String>,
    m: Mail,
}
impl Content for MailDialog {
    fn title(&self) -> String {
        crate::lang::tr("Borradores de correo").to_string()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Elegir carpeta…")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let label = |s: &str| Control::Column(130., vec![vec![Control::Label(s.into())]]);
        let fields = |id: u8| {
            let options = std::iter::once(crate::lang::tr("Poner un campo…").to_string()).chain(self.names.iter().cloned()).collect();
            Control::Dropdown { id: FIELD_FOR + id, width: 130., options, selected: 0 }
        };
        let mut v = vec![
            vec![Control::Muted(crate::lang::tr("RustyOffice no envía nada: guarda en una carpeta un borrador (.eml) para cada registro. Ábrelos con tu programa de correo, repásalos y envíalos desde él.").to_string())],
            vec![label("Dirección"), Control::Dropdown { id: TO, width: 240., options: self.names.clone(), selected: self.m.to }],
            vec![label("Asunto"), Control::TextField { id: SUBJECT, width: 240. }, fields(SUBJECT)],
            vec![label("El documento va"), Control::Dropdown { id: HOW, width: 240., options: HOWS.iter().map(|h| crate::lang::tr(h.1).to_string()).collect(), selected: HOWS.iter().position(|h| h.0 == self.m.how).unwrap_or(0) }],
        ];
        if self.m.how == How::Text {
            v.push(vec![Control::Muted(crate::lang::tr("Las imágenes, las cabeceras y los pies solo van si se adjunta.").to_string())]);
        } else {
            v.push(vec![label("Nombre del adjunto"), Control::TextField { id: NAME, width: 240. }, fields(NAME)]);
            v.push(vec![label("Mensaje"), Control::Lines { id: TEXT, width: 240., rows: 5 }, fields(TEXT)]);
        }
        v
    }
    fn touch(&mut self, _: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(TO, i) => self.m.to = (i as usize).min(self.names.len().saturating_sub(1)),
            Act::Choose(HOW, i) => self.m.how = HOWS.get(i as usize).map_or(How::Text, |h| h.0),
            Act::Choose(id, i) if id > FIELD_FOR => {
                let id = id - FIELD_FOR;
                if let (Some(n), Some(f)) = ((i as usize).checked_sub(1).and_then(|i| self.names.get(i)), d.fields.get_mut(&id)) {
                    f.insert(&document::merge::label(n));
                    d.focus = id;
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        (self.m.subject, self.m.name, self.m.text) = (d.text(SUBJECT).into(), d.text(NAME).into(), d.text(TEXT).into());
        let p = app.merge.as_mut().ok_or("Primero elige los datos")?;
        let data = p.data.clone().ok_or("Primero elige los datos")?;
        for s in [&self.m.subject, &self.m.name, &self.m.text] {
            Pattern::new(s, &data)?;
        }
        if self.m.subject.trim().is_empty() {
            return Err("Escribe el asunto".into());
        }
        if !p.selected.iter().any(|r| addresses(data.cell(*r as usize, self.m.to)).is_some()) {
            return Err("Ese campo no tiene direcciones de correo en los registros elegidos".into());
        }
        p.mail = Some(self.m.clone());
        // Now the folder.
        (app.sender)(Event::Merge(Message::Folder(p.tab)));
        Ok(())
    }
}
impl App {
    pub(super) fn open_mail_dialog(&mut self, title: &str) {
        let Some(p) = &self.merge else { return };
        let Some(d) = &p.data else { return };
        let names = d.fields.clone();
        let m = p.mail.clone().filter(|m| m.to < names.len()).unwrap_or_else(|| Mail {
            to: names.iter().position(|n| ["mail", "correo", "@"].iter().any(|x| n.to_lowercase().contains(x))).unwrap_or(0),
            name: title.to_string(),
            ..Mail::default()
        });
        let fields = vec![(SUBJECT, m.subject.clone()), (NAME, m.name.clone()), (TEXT, m.text.clone())];
        self.open_dialog(Box::new(MailDialog { names, m }), fields, SUBJECT);
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn drafts_in_a_folder() {
        let dir = testdir::shared_file("mail-merge-eml");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let data = dir.join("people.csv");
        std::fs::write(&data, "Name;E-mail\nAnn;ann@example.org\nBob;nobody\nEva;\"Eva Ñ <eva@example.org>\"\n").unwrap();
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        // It asks for nobody to be in it, and that goes for what is attached.
        let made = ooxml::properties::set_in_ooxml(b.app.tabs[0].bytes().unwrap(), &ooxml::properties::Properties { author: "Zutana Gil".into(), ..Default::default() }).unwrap();
        let mut q = ooxml::Package::from_bytes(made).unwrap();
        q.set("word/settings.xml", b"<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:removePersonalInformation/></w:settings>".to_vec());
        std::fs::write(dir.join("letter.docx"), q.write().unwrap()).unwrap();
        b.app.open(dir.join("letter.docx"));
        b.wait();
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        b.action(Action::MailMerge(Oc::Open));
        let id = b.app.tabs.last().unwrap().id;
        b.app.handle_event(Event::Merge(Message::Selected(id, What::Data, data)));
        b.wait();
        b.action(Action::MailMerge(Oc::Insert(0)));
        b.paint();
        for how in 0..4 {
            assert_eq!(b.action(Action::MailMerge(Oc::Generate(What::Mail))), None);
            b.paint();
            // It says that nothing is sent, and guesses the column.
            {
                let d = b.app.dialog.as_ref().unwrap();
                let rows = d.content().rows(d);
                assert!(rows.iter().flatten().any(|c| matches!(c, Control::Muted(s) if s.contains("no envía nada"))));
                assert!(rows.iter().flatten().any(|c| matches!(c, Control::Dropdown { id: TO, selected: 1, .. })));
            }
            b.app.make(Action::Dialog(Act::Choose(HOW, how)));
            if how == 0 {
                b.app.dialog.as_mut().unwrap().set(SUBJECT, "For ");
                b.app.make(Action::Dialog(Act::Choose(FIELD_FOR + SUBJECT, 1)));
                // A field that is not there is told.
                b.app.dialog.as_mut().unwrap().set(TEXT, "«Nope»");
                b.action(Action::Dialog(Act::Accept));
                assert!(b.app.dialog.as_ref().unwrap().note.is_some());
            }
            b.app.dialog.as_mut().unwrap().set(TEXT, "Hello «Name»");
            b.app.dialog.as_mut().unwrap().set(NAME, "Letter for «Name»");
            b.action(Action::Dialog(Act::Accept));
            assert!(b.app.dialog.is_none());
            let r = b.app.merge_event(Message::Folder(id));
            assert!(matches!(r, Some(WindowCommand::Merge(Request { what: What::Mail, .. }))));
            b.app.handle_event(Event::Merge(Message::Selected(id, What::Mail, dir.join("out"))));
            b.wait();
            let note = b.app.merge.as_ref().unwrap().note.clone().unwrap();
            assert!(note.contains("(registros 2)") && note.contains(": 2."), "{note}");
        }
        let mut v: Vec<String> = std::fs::read_dir(dir.join("out")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        assert_eq!(v.len(), 8);
        assert!(v.contains(&"0001 ann@example.org.eml".to_string()) && v.contains(&"0003 eva@example.org (4).eml".to_string()), "{v:?}");
        let read = |n: &str| std::fs::read_to_string(dir.join("out").join(n)).unwrap();
        let first = read("0001 ann@example.org.eml");
        assert!(first.starts_with("X-Unsent: 1\r\nTo: ann@example.org\r\nSubject: For Ann\r\n") && first.contains("multipart/alternative"), "{first}");
        let part = first.split("text/plain").nth(1).unwrap().split_once("\r\n\r\n").unwrap().1.split("--=").next().unwrap();
        assert_eq!(String::from_utf8(ooxml::key::from_base64(part).unwrap()).unwrap().trim(), "xAnn");
        for (n, ext, start) in [(2, "pdf", &b"%PDF"[..]), (3, "docx", b"PK"), (4, "odt", b"PK")] {
            let s = read(&format!("0001 ann@example.org ({n}).eml"));
            assert!(s.contains(&format!("filename=\"Letter for Ann.{ext}\"")), "{s}");
            let a = s.split("filename=").nth(1).unwrap().split_once("\r\n\r\n").unwrap().1.split("--=").next().unwrap();
            let a = ooxml::key::from_base64(a).unwrap();
            assert!(a.starts_with(start));
            if ext != "pdf" {
                assert_eq!(ooxml::properties::read(&mut ooxml::Package::from_bytes(a).unwrap()).author, "", "{ext}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
