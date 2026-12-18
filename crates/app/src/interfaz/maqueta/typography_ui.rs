//! Drop caps, automatic hyphenation, line numbering and the thesaurus (Ctrl+F7) in RustyWriter.
use super::dialogo::{Dialogo, Para, Valor};
use super::*;
use documento::edicion::{DropCapSettings, FieldKind};
use documento::typography::{LineNumbers, LineRestart};

const RESTARTS: [&str; 3] = ["Cada página", "Cada sección", "Continua"];
/// Fields of Insert > Field, after the three that were there (page, pages, date).
pub(in crate::interfaz) const MORE_FIELDS: [(&str, FieldKind); 5] =
    [("Hora", FieldKind::Time), ("Autor", FieldKind::Author), ("Título", FieldKind::Title), ("Asunto", FieldKind::Subject), ("Nombre del archivo", FieldKind::FileName)];
/// Synonyms shown at most.
const MAX_SYNONYMS: usize = 40;

fn text(s: String) -> Valor {
    Valor::Texto(Campo::nuevo(&s))
}

impl App {
    /// Tools menu entries of a text document.
    pub(in crate::interfaz) fn typography_tools(&self, mark: &dyn Fn(bool, &str) -> String) -> Vec<barra::Opcion> {
        let Some(Vista::Word(v)) = self.vista() else { return vec![] };
        if v.laminas.is_some() {
            return vec![];
        }
        let on = v.documento().is_some_and(|d| d.hyphenation);
        let here = v.con_ed(|e| e.parrafo(e.inicio().p).is_some()).unwrap_or(false);
        let mut o = vec![
            raya(),
            barra::op(mark(false, "Sinónimos…"), "Ctrl+F7", Accion::Maq(Am::Thesaurus)),
            barra::op(mark(on, "Separación silábica automática"), "", Accion::Maq(Am::Hyphenation)),
        ];
        if here {
            let p = v.seleccion_actual().and_then(|s| v.con_ed(|e| e.parrafo(s.1.p).map(|p| (p.prop.no_hyphenation, p.prop.no_line_numbers))).flatten());
            let (no_h, no_l) = p.unwrap_or((false, false));
            if on {
                o.push(barra::op(mark(!no_h, "Separar sílabas en este párrafo"), "", Accion::Maq(Am::ParagraphHyphenation)));
            }
            let numbered = v.seccion().is_some_and(|s| s.line_numbers.is_some());
            o.push(barra::op(mark(numbered, "Numeración de líneas…"), "", Accion::Maq(Am::LineNumbering)));
            if numbered {
                o.push(barra::op(mark(!no_l, "Numerar las líneas de este párrafo"), "", Accion::Maq(Am::ParagraphLineNumbers)));
            }
        }
        o
    }

    pub(super) fn typography_order(&mut self, a: Am) {
        match a {
            Am::DropCap => self.drop_cap_dialog(),
            Am::Hyphenation => {
                let on = matches!(self.vista(), Some(Vista::Word(v)) if v.documento().is_some_and(|d| d.hyphenation));
                self.editar_en_fondo(|e, s| e.set_hyphenation(s, !on));
            }
            Am::ParagraphHyphenation => {
                let no = self.paragraph_flags().0;
                self.editar_word(|e, s| e.set_paragraph_hyphenation(s, no));
            }
            Am::ParagraphLineNumbers => {
                let no = self.paragraph_flags().1;
                self.editar_word(|e, s| e.set_paragraph_line_numbers(s, no));
            }
            Am::LineNumbering => self.line_numbering_dialog(),
            Am::Thesaurus => self.thesaurus_dialog(),
            Am::PictureWatermark => self.picture_watermark_dialog(),
            _ => {}
        }
    }
    fn paragraph_flags(&self) -> (bool, bool) {
        let Some(Vista::Word(v)) = self.vista() else { return (false, false) };
        let Some(s) = v.seleccion_actual() else { return (false, false) };
        v.con_ed(|e| e.parrafo(s.1.p).map(|p| (p.prop.no_hyphenation, p.prop.no_line_numbers))).flatten().unwrap_or((false, false))
    }

    fn drop_cap_dialog(&mut self) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let Some(Vista::Word(v)) = self.vista() else { return };
        let Some(s) = v.seleccion_actual() else { return };
        let now = v.con_ed(|e| e.drop_cap_at(s.1.p)).flatten();
        let d = now.unwrap_or(DropCapSettings { lines: 3, letters: 1, distance: 0. });
        let campos = vec![
            ("Letra capital", Valor::Si(true)),
            ("Líneas", text(d.lines.to_string())),
            ("Letras", text(d.letters.to_string())),
            ("Distancia al texto (cm)", text(cm(d.distance))),
        ];
        let pestana = self.pestana_maq();
        self.abrir_dlg_maq(Dialogo::nuevo("Letra capital", Para::DropCap, campos, pestana));
    }

    fn line_numbering_dialog(&mut self) {
        let Some(s) = self.current_section() else { return };
        let l = s.line_numbers.unwrap_or(LineNumbers { count_by: 1, ..Default::default() });
        let restart = match l.restart {
            LineRestart::Page => 0,
            LineRestart::Section => 1,
            LineRestart::Continuous => 2,
        };
        let campos = vec![
            ("Numerar las líneas", Valor::Si(true)),
            ("Mostrar cada (líneas)", text(l.count_by.to_string())),
            ("Empezar en", text(l.start.to_string())),
            ("Distancia al texto (cm, 0: automática)", text(cm(l.distance))),
            ("Volver a empezar", Valor::Elige(restart, RESTARTS.iter().map(|s| s.to_string()).collect())),
        ];
        let pestana = self.pestana_maq();
        self.abrir_dlg_maq(Dialogo::nuevo("Numeración de líneas", Para::LineNumbering, campos, pestana));
    }

    fn current_section(&mut self) -> Option<documento::Seccion> {
        if let Err(e) = self.preparar_word() {
            self.anotar(e);
            return None;
        }
        match self.vista() {
            Some(Vista::Word(v)) => v.seccion().map(|s| documento::Seccion { bloques: vec![], ..s.clone() }),
            _ => None,
        }
    }

    fn picture_watermark_dialog(&mut self) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let Some(Vista::Word(v)) = self.vista() else { return };
        let now = v.con_ed(|e| e.picture_watermark()).flatten();
        let campos = vec![
            ("Archivo de la imagen", text(String::new())),
            ("Desvaída", Valor::Si(now.unwrap_or(true))),
            ("Quitar la marca de agua", Valor::Si(false)),
        ];
        let pestana = self.pestana_maq();
        self.abrir_dlg_maq(Dialogo::nuevo("Marca de agua con imagen", Para::PictureWatermark, campos, pestana));
    }

    fn thesaurus_dialog(&mut self) {
        if let Err(e) = self.preparar_word() {
            return self.anotar(e);
        }
        let Some(Vista::Word(v)) = self.vista() else { return };
        let Some(s) = v.seleccion_actual() else { return };
        let found = v.con_ed(|e| {
            let lang = e.parrafo(s.1.p).and_then(|p| p.trozos.iter().find(|t| t.prop.idioma != 0)).map(|t| t.prop.idioma).and_then(documento::idioma::nombre);
            e.word_at(s.1).map(|w| (w, lang.map(|l| l.to_string())))
        });
        let Some(Some(((sel, word), lang))) = found else {
            return self.anotar("Pon el cursor en una palabra");
        };
        let lang = lang.unwrap_or_else(|| ::ortografia::hyphen::default_language().to_string());
        let mut list = ::ortografia::thesaurus::synonyms(&lang, &word, MAX_SYNONYMS);
        if list.is_empty() {
            list = ::ortografia::thesaurus::synonyms(&lang, &word.to_lowercase(), MAX_SYNONYMS);
        }
        if list.is_empty() {
            let msg = if ::ortografia::thesaurus::for_language(&lang).is_none() { trf!("No hay diccionario de sinónimos para {}", lang) } else { trf!("No hay sinónimos de «{}»", word) };
            return self.anotar(msg);
        }
        // The synonym is written with the word's capital letter.
        let capital = word.chars().next().is_some_and(char::is_uppercase);
        let list: Vec<String> = list
            .into_iter()
            .map(|w| {
                if !capital {
                    return w;
                }
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
            })
            .collect();
        let campos = vec![("Palabra", text(word)), ("Sinónimos", Valor::Elige(0, list.clone()))];
        let pestana = self.pestana_maq();
        let mut d = Dialogo::nuevo("Sinónimos", Para::Thesaurus(sel, list), campos, pestana);
        d.foco = 1;
        self.abrir_dlg_maq(d);
    }

    pub(super) fn accept_typography(&mut self, d: &Dialogo) -> Result<(), String> {
        let num = |i: usize, what: &str| numero(&d.texto(i)).ok_or(trf!("{}: escribe un número", crate::idioma::tr(what)));
        match &d.para {
            Para::DropCap => {
                let s = if d.si(0) {
                    let lines = num(1, "Líneas")?;
                    let letters = num(2, "Letras")?;
                    if !(2. ..=10.).contains(&lines) {
                        return Err("La letra capital ocupa de 2 a 10 líneas".into());
                    }
                    if !(1. ..=20.).contains(&letters) {
                        return Err("La letra capital tiene de 1 a 20 letras".into());
                    }
                    let distance = (num(3, "Distancia")? * CM).clamp(0., 200.);
                    Some(DropCapSettings { lines: lines as u8, letters: letters as u8, distance })
                } else {
                    None
                };
                self.editar_word(|e, sel| e.set_drop_cap(sel, s));
            }
            Para::LineNumbering => {
                let l = if d.si(0) {
                    let count_by = num(1, "Mostrar cada")?;
                    let start = num(2, "Empezar en")?;
                    if !(1. ..=100.).contains(&count_by) || !(1. ..=100_000.).contains(&start) {
                        return Err("Escribe un número de 1 a 100 y un comienzo de 1 a 100000".into());
                    }
                    let restart = [LineRestart::Page, LineRestart::Section, LineRestart::Continuous][d.elegido(4).min(2)];
                    Some(LineNumbers { count_by: count_by as u32, start: start as u32, distance: (num(3, "Distancia")? * CM).clamp(0., 200.), restart })
                } else {
                    None
                };
                if !self.editar_en_fondo(|e, s| e.set_line_numbers(s, l)) {
                    let note = self.pestanas.get(self.actual).and_then(|p| p.nota.clone());
                    return Err(note.unwrap_or_else(|| "No se pudo cambiar la numeración".into()));
                }
            }
            Para::PictureWatermark => {
                let pic = if d.si(2) {
                    None
                } else {
                    let path = d.texto(0);
                    let path = path.trim();
                    if path.is_empty() {
                        return Err("Escribe dónde está la imagen".into());
                    }
                    let m = std::fs::metadata(path).map_err(|e| e.to_string())?;
                    if m.len() > 50 << 20 {
                        return Err("La imagen es demasiado grande".into());
                    }
                    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                    let (width, height, ext) = dibujo::medir_imagen(&bytes).ok_or("Ese archivo no es una imagen PNG, JPEG, GIF o BMP")?;
                    Some(documento::edicion::PictureWatermark { bytes, ext, width, height, washout: d.si(1) })
                };
                if !self.editar_en_fondo(|e, s| e.set_picture_watermark(s, pic)) {
                    let note = self.pestanas.get(self.actual).and_then(|p| p.nota.clone());
                    return Err(note.unwrap_or_else(|| "No se pudo poner la marca de agua".into()));
                }
            }
            Para::Thesaurus(sel, list) => {
                let Some(w) = list.get(d.elegido(1)).cloned() else { return Ok(()) };
                let sel = *sel;
                self.editar_word(|e, _| e.escribir(sel, &w, &[]));
            }
            _ => {}
        }
        Ok(())
    }

    /// Insert > Field: the fields after page, pages and date.
    pub(in crate::interfaz) fn insert_more_field(&mut self, k: FieldKind) {
        let (page, pages) = match self.vista() {
            Some(Vista::Word(v)) => (v.pagina_del_cursor(), v.paginas.len()),
            _ => (1, 1),
        };
        self.editar_word(|e, s| e.insert_field(s, k, page, pages));
    }
}
