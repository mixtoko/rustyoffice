//! User fields and properties of the document, and text that depends on a condition.
use super::dialog::{Dialog, Listing, Target, Value};
use super::*;
use document::edit::{Named, Selection};
use ooxml::condition::{Condition, Op, Part};

/// Fields of the dialog of what has a name.
const LIST: usize = 0;
const NAME: usize = 1;
const VALUE: usize = 2;
const PLACE: usize = 3;
const ACTION: usize = 4;

const OPS: [(&str, Op); 6] = [("es igual a", Op::Equal), ("es distinto de", Op::Different), ("es mayor que", Op::Greater), ("es menor que", Op::Less), ("es mayor o igual que", Op::AtLeast), ("es menor o igual que", Op::AtMost)];

/// What has a name in the document: where it is, its name and its value.
pub(super) type Kept = (Named, String, String);

/// Fields that can go inside a text, each one by the name it is written with between «».
type Inside = Vec<(String, Part)>;

/// A text with its fields as they are written: «Name». One that is not in `known` is added, so that it stays as it is.
fn written(v: &[Part], known: &mut Inside) -> String {
    let mut o = String::new();
    for p in v {
        let base = match p {
            Part::Text(t) => {
                o.push_str(t);
                continue;
            }
            Part::Field { instr, .. } => ooxml::word_fields::words(instr).get(1).cloned().unwrap_or_default().replace(['«', '»'], ""),
            Part::If(_) => crate::lang::tr("Condición").to_string(),
        };
        let name = match known.iter().find(|k| k.1 == *p) {
            Some(k) => k.0.clone(),
            None => {
                let mut name = base.clone();
                let mut n = 1;
                while known.iter().any(|k| k.0 == name) {
                    n += 1;
                    name = format!("{base} {n}");
                }
                known.push((name.clone(), p.clone()));
                name
            }
        };
        o.push_str(&document::merge::label(&name));
    }
    o
}
/// What was written, with the fields between «» that there are; anything else is text.
fn parts(t: &str, known: &Inside) -> Vec<Part> {
    let (mut v, mut text, mut rest) = (vec![], String::new(), t);
    while let Some(i) = rest.find('«') {
        let from = i + '«'.len_utf8();
        let field = rest[from..].find('»').and_then(|n| Some((known.iter().find(|k| k.0.to_lowercase() == rest[from..from + n].trim().to_lowercase())?, from + n + '»'.len_utf8())));
        let end = field.as_ref().map_or(from, |f| f.1);
        if let Some((k, _)) = field {
            text.push_str(&rest[..i]);
            if !text.is_empty() {
                v.push(Part::Text(std::mem::take(&mut text)));
            }
            v.push(k.1.clone());
        } else {
            text.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    text.push_str(rest);
    if !text.is_empty() {
        v.push(Part::Text(text));
    }
    v
}

impl App {
    pub(super) fn named_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(c) = self.vw_layout().and_then(|v| v.editor_mut()).map(|e| e.custom_data()) else { return self.notify("Pon el cursor en el texto del documento") };
        let fields = c.variables.into_iter().map(|v| (Named::Field, v.name, v.value));
        let v: Vec<Kept> = fields.chain(c.properties.into_iter().map(|p| (Named::Property, p.name, p.value))).collect();
        let line = |(what, n, x): &Kept| {
            let what = crate::lang::tr(if *what == Named::Field { "Campo de usuario" } else { "Propiedad" });
            format!("{what}: {n} = {}", x.chars().take(60).collect::<String>().replace('\n', " "))
        };
        let list = std::iter::once((0, crate::lang::tr("Nuevo…").to_string())).chain((1..).zip(v.iter().map(line))).collect();
        let fields = vec![
            ("Buscar", Value::List(Listing::new(list))),
            ("Nombre", Value::Text(TextField::new(""))),
            ("Valor", Value::Text(TextField::new(""))),
            ("Se guarda como", Value::Choose(0, vec!["Campo de usuario".into(), "Propiedad del documento".into()])),
            ("Qué hacer", Value::Choose(0, vec!["Ponerlo en el texto".into(), "Solo cambiar su valor".into(), "Quitar".into()])),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Campos de usuario y propiedades", Target::Named(v, 0), fields, tab);
        d.focus = NAME;
        self.open_layout_dialog(d);
    }
    /// The one chosen in the list goes to the fields below.
    pub(super) fn refresh_named_dialog(&mut self) {
        let Some(d) = &mut self.writer_layout.dialog else { return };
        let k = d.listed(LIST).unwrap_or(0) as usize;
        let Target::Named(v, shown) = &mut d.para else { return };
        if *shown == k {
            return;
        }
        *shown = k;
        let (what, name, value) = k.checked_sub(1).and_then(|k| v.get(k)).cloned().unwrap_or((Named::Field, String::new(), String::new()));
        for (i, s) in [(NAME, name), (VALUE, value)] {
            d.fields[i].1 = Value::Text(TextField::new(&s));
        }
        if let Value::Choose(n, _) = &mut d.fields[PLACE].1 {
            *n = (what == Named::Property) as usize;
        }
    }
    pub(super) fn accept_named(&mut self, d: &Dialog) -> Result<(), String> {
        let name = d.text(NAME).trim().to_string();
        if name.is_empty() {
            return Err(crate::lang::tr("Escribe un nombre").into());
        }
        let what = if d.selected(PLACE) == 1 { Named::Property } else { Named::Field };
        let value = d.text(VALUE);
        let Target::Named(v, _) = &d.para else { return Ok(()) };
        let there = v.iter().find(|x| x.0 == what && x.1.to_lowercase() == name.to_lowercase());
        // Without touching it, a number or a date stays as it was written.
        let value = Some(value.as_str()).filter(|v| there.is_none_or(|x| x.2 != *v));
        match d.selected(ACTION) {
            0 => self.edit_word(|e, s| e.insert_named(s, what, &name, value)),
            1 if value.is_some() => self.edit_word(|e, s| e.set_named(s, what, &name, value)),
            1 => {}
            _ if there.is_none() => return Err(crate::lang::tr("No hay nada con ese nombre").into()),
            _ => self.edit_word(|e, s| e.set_named(s, what, &name, None)),
        }
        Ok(())
    }

    pub(super) fn condition_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let mut names = self.merge_names();
        let Some((had, own, vars)) = self.vw_layout().and_then(|v| {
            let s = v.current_selection()?;
            let e = v.editor_mut()?;
            let own: Vec<String> = e.merge_fields().into_iter().filter(|f| f.field.condition.is_none() && !f.field.next).map(|f| f.field.name).collect();
            Some((e.condition_at(s.1), own, e.custom_data().variables))
        }) else {
            return self.notify("Pon el cursor en el texto del documento");
        };
        for n in own {
            if !names.iter().any(|x| document::merge::key(x) == document::merge::key(&n)) {
                names.push(n);
            }
        }
        let field = |instr: String, text: String| vec![Part::Field { instr, text }];
        let mut operands: Vec<(String, Vec<Part>)> = names.into_iter().map(|n| (n.clone(), field(document::merge::instruction(&n), document::merge::label(&n)))).collect();
        operands.extend(vars.into_iter().map(|v| v.name).map(|n| (format!("{}: {n}", crate::lang::tr("Campo de usuario")), field(format!(" DOCVARIABLE \"{}\" ", n.replace('\\', "\\\\").replace('"', "\\\"")), String::new()))));
        let name = |v: &[Part]| -> Vec<String> {
            match v {
                [Part::Field { instr, .. }] => ooxml::word_fields::words(instr).into_iter().take(2).collect(),
                _ => vec![],
            }
        };
        let same = |a: &[Part], b: &[Part]| name(a).iter().map(|x| x.to_lowercase()).eq(name(b).iter().map(|x| x.to_lowercase()));
        let c = had.as_ref().map(|h| h.1.clone()).unwrap_or_default();
        let mut at = 0;
        if had.is_some() {
            if name(&c.left).is_empty() {
                return self.notify("Este texto lleva otros campos dentro: aquí no se puede cambiar");
            }
            at = operands.iter().position(|o| same(&o.1, &c.left)).unwrap_or_else(|| {
                operands.push((name(&c.left).pop().unwrap_or_default(), c.left.clone()));
                operands.len() - 1
            });
        }
        if operands.is_empty() {
            return self.notify("Elige antes los datos en «Combinar correspondencia…», o crea un campo de usuario");
        }
        let op = OPS.iter().position(|o| o.1 == c.op).unwrap_or(0);
        // Those it has already go first: they may say how they are written.
        let mut known: Inside = vec![];
        let [right, yes, no] = [&c.right, &c.yes, &c.no].map(|v| TextField::new(&written(v, &mut known)));
        for (n, v) in &operands {
            if let ([p], false) = (&v[..], known.iter().any(|k| k.0.to_lowercase() == n.to_lowercase())) {
                known.push((n.clone(), p.clone()));
            }
        }
        let fields = vec![
            ("Si el campo", Value::Choose(at, operands.iter().map(|o| o.0.clone()).collect())),
            ("Condición", Value::Choose(op, OPS.iter().map(|o| o.0.to_string()).collect())),
            ("Valor (nada: vacío)", Value::Text(right)),
            ("Texto si se cumple (con «Campo» dentro si hace falta)", Value::Text(yes)),
            ("Texto si no", Value::Text(no)),
        ];
        let tab = self.layout_tab();
        let mut d = Dialog::new("Texto según una condición", Target::Condition(had.map(|h| h.0), operands.into_iter().map(|o| o.1).collect(), known), fields, tab);
        d.focus = 2;
        self.open_layout_dialog(d);
    }
    pub(super) fn field_code_dialog(&mut self) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(f) = self.vw_layout().and_then(|v| v.editor()?.field_code(v.current_selection()?)) else {
            return self.notify("Pon el cursor en un campo: una fecha, un número de página, una referencia…");
        };
        if f.fixed {
            return self.notify(trf!("Este campo solo se puede ver: {}", f.code.chars().take(200).collect::<String>()));
        }
        let fields = vec![("Código", Value::Text(TextField::new(&f.code)))];
        let tab = self.layout_tab();
        self.open_layout_dialog(Dialog::new("Código del campo", Target::FieldCode(f), fields, tab));
    }
    pub(super) fn accept_field_code(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::FieldCode(f) = &d.para else { return Ok(()) };
        let code = d.text(0);
        if code.trim().is_empty() {
            return Err(crate::lang::tr("Escribe el código del campo").into());
        }
        if code.trim() != f.code {
            let mut done = false;
            self.edit_with_pages(|e, s, page| if std::mem::replace(&mut done, true) { Ok((s, ())) } else { Ok((e.set_field_code(s, f, &code, page)?, ())) });
        }
        Ok(())
    }
    pub(super) fn accept_condition(&mut self, d: &Dialog) -> Result<(), String> {
        let Target::Condition(place, operands, known) = &d.para else { return Ok(()) };
        let Some(left) = operands.get(d.selected(0)).cloned() else { return Ok(()) };
        let c = Condition { left, op: OPS[d.selected(1).min(5)].1, right: parts(d.text(2).trim(), known), yes: parts(&d.text(3), known), no: parts(&d.text(4), known) };
        if c.yes.is_empty() && c.no.is_empty() {
            return Err(crate::lang::tr("Escribe el texto que tiene que salir").into());
        }
        let place: Option<Selection> = *place;
        self.edit_word(|e, s| e.insert_condition(place.unwrap_or(s), &c));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tools_tests::{accept, bench, set, texts, vw};
    use super::*;

    #[test]
    fn a_user_field_is_made_changed_and_removed() {
        let mut b = bench("Ref. ");
        b.app.writer_layout_cmd(Am::Named);
        b.paint();
        b.app.writer_layout_cmd(Am::Accept);
        assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
        set(&mut b, NAME, "Expediente");
        set(&mut b, VALUE, "E-1");
        accept(&mut b);
        let kept = |b: &mut super::super::super::tests::Bench| vw(b).editor_mut().unwrap().custom_data().variables.into_iter().map(|v| (v.name, v.value)).collect::<Vec<_>>();
        assert_eq!(kept(&mut b), [("Expediente".to_string(), "E-1".to_string())]);
        // Chosen in the list, its value is there to be changed.
        b.app.writer_layout_cmd(Am::Named);
        b.app.writer_layout_cmd(Am::Row(LIST as u8, 1));
        assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().text(VALUE), "E-1");
        set(&mut b, VALUE, "E-2");
        b.app.writer_layout_cmd(Am::Change(ACTION as u8, 1));
        accept(&mut b);
        assert_eq!(kept(&mut b)[0].1, "E-2");
        b.app.make(Action::Undo);
        assert_eq!(kept(&mut b)[0].1, "E-1");
        b.app.writer_layout_cmd(Am::Named);
        b.app.writer_layout_cmd(Am::Row(LIST as u8, 1));
        b.app.writer_layout_cmd(Am::Change(ACTION as u8, -1));
        accept(&mut b);
        assert!(kept(&mut b).is_empty());
    }
    fn vw_sel(e: &document::edit::Editor) -> Selection {
        let p = e.start().p;
        (document::edit::TextPos { p, i: 0 }, document::edit::TextPos { p, i: u32::MAX })
    }
    /// The code of the field at the cursor is seen, changed and undone; without a field, it is said.
    #[test]
    fn the_code_of_a_field() {
        let mut b = bench("Hoy ");
        b.app.writer_layout_cmd(Am::FieldCode);
        assert!(b.app.writer_layout.dialog.is_none());
        b.app.edit_word(|e, s| e.insert_condition(s, &Condition { op: Op::Equal, left: vec![Part::Text("1".into())], right: vec![Part::Text("1".into())], yes: vec![Part::Text("sí".into())], no: vec![] }));
        b.app.key(Key::F9, Mods { shift: true, ..Default::default() }, None);
        b.paint();
        let had = b.app.writer_layout.dialog.as_ref().unwrap().text(0);
        assert!(had.starts_with("IF "), "{had}");
        set(&mut b, 0, "");
        b.app.writer_layout_cmd(Am::Accept);
        assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
        set(&mut b, 0, "DATE \\@ \"yyyy\"");
        accept(&mut b);
        let now = vw(&mut b).editor().and_then(|e| e.field_code(vw_sel(e))).unwrap();
        assert!(now.code.starts_with("DATE") && now.shows.len() == 4 && now.shows.starts_with('2'), "{now:?}");
        b.app.make(Action::Undo);
        assert_eq!(texts(&mut b), ["Hoy sí"]);
    }
    #[test]
    fn a_condition_is_written_and_changed() {
        let mut b = bench("");
        b.app.writer_layout_cmd(Am::Condition);
        assert!(b.app.writer_layout.dialog.is_none(), "nothing to compare");
        b.app.edit_word(|e, s| e.insert_merge_field(s, "Sexo"));
        b.app.writer_layout_cmd(Am::Condition);
        b.paint();
        set(&mut b, 2, "M");
        b.app.writer_layout_cmd(Am::Accept);
        assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
        set(&mut b, 3, " Estimado");
        set(&mut b, 4, " Estimada");
        accept(&mut b);
        assert_eq!(texts(&mut b), ["«Sexo» Estimado"]);
        b.app.writer_layout_cmd(Am::Condition);
        assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().text(4), " Estimada");
        set(&mut b, 3, " Don");
        accept(&mut b);
        assert_eq!(texts(&mut b), ["«Sexo» Don"]);
        b.app.make(Action::Undo);
        assert_eq!(texts(&mut b), ["«Sexo» Estimado"]);
        // With another field inside; one that there is not is only text.
        let on_it = |b: &mut super::super::super::tests::Bench| b.app.edit_word(|e, _| e.merge_fields().into_iter().find(|f| f.field.condition.is_some()).map(|f| { let p = document::edit::TextPos { p: f.p, i: f.b }; (p, p) }).ok_or("none".to_string()));
        b.app.edit_word(|e, _| e.insert_merge_field((e.start(), e.start()), "Nombre"));
        on_it(&mut b);
        b.app.writer_layout_cmd(Am::Condition);
        let place = b.app.writer_layout.dialog.as_ref().is_some_and(|d| matches!(d.para, Target::Condition(Some(_), ..)));
        set(&mut b, 3, " Don «nombre» «x»");
        set(&mut b, 4, " Doña «Nombre»");
        accept(&mut b);
        let c = |b: &mut super::super::super::tests::Bench| vw(b).editor_mut().unwrap().merge_fields().into_iter().filter_map(|f| f.field.condition).next().unwrap();
        let had = c(&mut b);
        let instr = |v: &[Part]| v.iter().filter(|p| matches!(p, Part::Field { .. })).count();
        assert_eq!((instr(&had.yes), instr(&had.no), had.yes.last()), (1, 1, Some(&Part::Text(" «x»".into()))), "{place} {had:?}");
        // Seen again as it was written, and accepted without touching it, the same.
        on_it(&mut b);
        b.app.writer_layout_cmd(Am::Condition);
        assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().text(4), " Doña «Nombre»");
        accept(&mut b);
        assert_eq!(c(&mut b), had);
    }
}
