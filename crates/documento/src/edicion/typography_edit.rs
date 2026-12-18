//! Drop caps, automatic hyphenation, line numbering and live fields, written as Word writes them.
use super::*;
use crate::typography::{LineNumbers, LineRestart};

/// What the drop cap dialog sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropCapSettings {
    /// Lines it spans, 2 to 10.
    pub lines: u8,
    /// Letters of the paragraph that go big.
    pub letters: u8,
    /// Gap to the text, in points.
    pub distance: f32,
}

/// Fields offered by Insert > Field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FieldKind {
    Date,
    Time,
    Page,
    Pages,
    Author,
    Title,
    Subject,
    FileName,
}

/// What comes before `autoHyphenation` in `w:settings`.
const BEFORE_HYPHENATION: &[&str] = &[
    "writeProtection", "view", "zoom", "removePersonalInformation", "removeDateAndTime", "doNotDisplayPageBoundaries", "displayBackgroundShape", "printPostScriptOverText",
    "printFractionalCharacterWidth", "printFormsData", "embedTrueTypeFonts", "embedSystemFonts", "saveSubsetFonts", "saveFormsData", "mirrorMargins", "alignBordersAndEdges",
    "bordersDoNotSurroundHeader", "bordersDoNotSurroundFooter", "gutterAtTop", "hideSpellingErrors", "hideGrammaticalErrors", "activeWritingStyle", "proofState", "formsDesign",
    "attachedTemplate", "linkStyles", "stylePaneFormatFilter", "stylePaneSortMethod", "documentType", "mailMerge", "revisionView", "trackRevisions", "doNotTrackMoves",
    "doNotTrackFormatting", "documentProtection", "autoFormatOverride", "styleLockTheme", "styleLockQFSet", "defaultTabStop",
];
/// Order of the children of `w:sectPr`.
const SECTPR: &[&str] = &[
    "headerReference", "footerReference", "footnotePr", "endnotePr", "type", "pgSz", "pgMar", "paperSrc", "pgBorders", "lnNumType", "pgNumType", "cols", "formProt", "vAlign", "noEndnote", "titlePg",
    "textDirection", "bidi", "rtlGutter", "docGrid", "printerSettings", "sectPrChange",
];

fn twips(v: f32) -> String {
    ((v * 20.).round() as i64).to_string()
}

impl Editor {
    /// The frame paragraph of the drop cap of paragraph `p` (`p` itself if it is one).
    pub fn drop_cap_frame(&self, p: u32) -> Option<u32> {
        if self.parrafo(p)?.prop.drop_cap.is_some() {
            return Some(p);
        }
        let prev = self.vecino(p, -1)?;
        self.parrafo(prev)?.prop.drop_cap?;
        let (a, i, _) = self.donde(prev).ok()?;
        let (b, k, _) = self.donde(p).ok()?;
        (a == b && i + 1 == k).then_some(prev)
    }
    /// The drop cap of the paragraph at `p`, as the dialog shows it.
    pub fn drop_cap_at(&self, p: u32) -> Option<DropCapSettings> {
        let f = self.drop_cap_frame(p)?;
        let x = self.parrafo(f)?;
        let d = x.prop.drop_cap?;
        Some(DropCapSettings { lines: d.lines, letters: x.texto().chars().count().clamp(1, 255) as u8, distance: d.distance })
    }

    /// Puts a drop cap on the paragraph at the cursor, changes it, or (`None`) takes it away.
    pub fn set_drop_cap(&mut self, sel: Seleccion, d: Option<DropCapSettings>) -> R<Seleccion> {
        let p = sel.1.p;
        if !self.en_cuerpo(p) || self.en_tabla(p) {
            return Err("la letra capital va en un párrafo del texto, fuera de tablas".into());
        }
        if self.doc.registrar {
            return Err("desactiva el control de cambios para poner o quitar la letra capital".into());
        }
        let frame = self.drop_cap_frame(p);
        if frame.is_none() && d.is_none() {
            return Ok(sel);
        }
        // The paragraph the letter belongs to.
        let target = match frame {
            Some(f) if f == p => self.vecino(p, 1).ok_or("la letra capital no tiene párrafo")?,
            _ => p,
        };
        self.paso(sel, false, |e| {
            let mut cursor = sel.1;
            let (padre, mut k, mut x) = e.donde(target)?;
            // Out with the old frame: its letters go back to the start of the paragraph.
            if let Some(f) = frame {
                let (_, _, fx) = e.donde(f)?;
                let ff = e.fuentes(target);
                let rpr = formato_en(&x, &ff, 0);
                let mut runs: Vec<Hijo> = vec![];
                for h in fx.hijos.iter() {
                    let Hijo::E(r) = h else { continue };
                    if r.es("pPr") {
                        continue;
                    }
                    let mut r = r.clone();
                    if r.es("r") {
                        r.quitar("rPr");
                        if let Some(q) = &rpr {
                            r.hijos.insert(0, Hijo::E(e.arbol.copia(q)));
                        }
                    }
                    runs.push(Hijo::E(r));
                }
                let n = e.largo(f);
                let at = tras_ppr(&x);
                x.hijos.splice(at..at, runs);
                if cursor.p == target {
                    cursor.i += n;
                } else if cursor.p == f {
                    cursor = Sitio { p: target, i: cursor.i.min(n) };
                }
                k -= 1;
                e.tocados.insert(x.id);
                e.sust(padre, k, 2, vec![Hijo::E(x.clone())]);
                e.releer()?;
            }
            let Some(d) = d else { return Ok((cursor, cursor)) };
            // The first letters of the paragraph go into a new frame paragraph before it.
            let logico = e.logico(target);
            let mut b = 0;
            for (n, (i, c)) in logico.char_indices().enumerate() {
                if n >= d.letters.max(1) as usize || c.is_control() || c == ' ' && n > 0 {
                    break;
                }
                b = i + c.len_utf8();
            }
            if b == 0 {
                return Err("el párrafo no empieza por texto".into());
            }
            let letras = logico[..b].to_string();
            let f = e.fuentes(target);
            let (padre, k, mut x) = e.donde(target)?;
            let mut rpr = formato_en(&x, &f, 0).unwrap_or_else(|| e.e("rPr", &[]));
            let body = e.parrafo(target).and_then(|p| p.trozos.first().map(|t| t.prop.tam)).unwrap_or(11.);
            let lines = d.lines.clamp(2, 10);
            // Like Word: a size that spans the lines, on a frame with exact line height.
            let line = body * 1.17;
            let size = ((lines - 1) as f32 * line / 0.7 + body).clamp(4., 800.);
            rpr.quitar("sz");
            rpr.quitar("szCs");
            rpr.quitar("position");
            let hp = ((size * 2.).round() as i64).to_string();
            for n in ["sz", "szCs"] {
                let s = e.e(n, &[("val", &hp)]);
                insertar(&mut rpr, s, ORDEN_R);
            }
            let run = e.tirada(&letras, Some(&rpr));
            let pstyle = x.hijo("pPr").and_then(|q| q.hijo("pStyle")).cloned();
            let mut frame = e.xml(&format!(
                "<w:p><w:pPr><w:keepNext/><w:framePr w:dropCap=\"drop\" w:lines=\"{lines}\" w:hSpace=\"{}\" w:wrap=\"around\" w:vAnchor=\"text\" w:hAnchor=\"text\"/><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"{}\" w:lineRule=\"exact\"/><w:textAlignment w:val=\"baseline\"/></w:pPr></w:p>",
                twips(d.distance.clamp(0., 200.)),
                twips(lines as f32 * line)
            ));
            if let (Some(s), Some(q)) = (pstyle, frame.hijo_mut("pPr")) {
                q.hijos.insert(0, Hijo::E(s));
            }
            frame.hijos.push(Hijo::E(run));
            borrar_en(&mut x, &f, 0, b as u32);
            if cursor.p == target {
                cursor.i = cursor.i.saturating_sub(b as u32);
            }
            e.tocados.insert(x.id);
            e.sust(padre, k, 1, vec![Hijo::E(frame), Hijo::E(x)]);
            Ok((cursor, cursor))
        })
    }

    /// Automatic hyphenation of the whole document (`w:autoHyphenation`).
    pub fn set_hyphenation(&mut self, sel: Seleccion, on: bool) -> R<Seleccion> {
        let i = self.settings_part()?;
        self.paso(sel, false, |e| {
            let r = &e.otras[i].arbol.raiz;
            let id = r.id;
            if let Some(k) = r.hijos.iter().position(|h| matches!(h, Hijo::E(x) if x.es("autoHyphenation"))) {
                e.sust(id, k, 1, vec![]);
            }
            if on {
                let r = &e.otras[i].arbol.raiz;
                let k = r.hijos.iter().rposition(|h| matches!(h, Hijo::E(x) if BEFORE_HYPHENATION.contains(&x.local()))).map_or(0, |k| k + 1);
                let x = e.e("autoHyphenation", &[]);
                e.sust(id, k, 0, vec![Hijo::E(x)]);
            }
            Ok(sel)
        })
    }

    /// Whether the chosen paragraphs may be hyphenated (`w:suppressAutoHyphens`).
    pub fn set_paragraph_hyphenation(&mut self, sel: Seleccion, on: bool) -> R<Seleccion> {
        let v = self.abarca(self.ordenada(sel));
        if v.is_empty() {
            return Err("pon el cursor en un párrafo".into());
        }
        self.paso(sel, false, |e| {
            for p in v {
                let (pp, i, mut x) = e.donde(p)?;
                if x.hijo("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.hijos.insert(0, Hijo::E(q));
                }
                let s = (!on).then(|| e.e("suppressAutoHyphens", &[]));
                // A style that forbids it needs an explicit "no" to allow it.
                let estilo = e.parrafo(p).map(|q| q.prop.no_hyphenation).unwrap_or(false);
                let s = s.or_else(|| estilo.then(|| e.e("suppressAutoHyphens", &[("val", "0")])));
                let Some(q) = x.hijo_mut("pPr") else { continue };
                q.quitar("suppressAutoHyphens");
                if let Some(s) = s {
                    insertar(q, s, ORDEN_P);
                }
                e.poner_parrafo(pp, i, x);
            }
            Ok(sel)
        })
    }

    /// Line numbers in the section of the cursor; `None` takes them away.
    pub fn set_line_numbers(&mut self, sel: Seleccion, l: Option<LineNumbers>) -> R<Seleccion> {
        self.en_seccion(sel, |e, s| {
            s.quitar("lnNumType");
            let Some(l) = l else { return Ok(()) };
            let restart = match l.restart {
                LineRestart::Page => "newPage",
                LineRestart::Section => "newSection",
                LineRestart::Continuous => "continuous",
            };
            let count = l.count_by.clamp(1, 100).to_string();
            let start = l.start.clamp(1, 100_000).saturating_sub(1).to_string();
            let mut x = e.e("lnNumType", &[("countBy", &count), ("restart", restart)]);
            if l.start > 1 {
                let p = e.pre.clone();
                x.poner_atr(&format!("{p}:start"), &start);
            }
            if l.distance > 0. {
                let p = e.pre.clone();
                x.poner_atr(&format!("{p}:distance"), &twips(l.distance.min(200.)));
            }
            insertar(s, x, SECTPR);
            Ok(())
        })
    }

    /// Whether the paragraphs chosen get line numbers (`w:suppressLineNumbers`).
    pub fn set_paragraph_line_numbers(&mut self, sel: Seleccion, on: bool) -> R<Seleccion> {
        let v = self.abarca(self.ordenada(sel));
        self.paso(sel, false, |e| {
            for p in v {
                let (pp, i, mut x) = e.donde(p)?;
                if x.hijo("pPr").is_none() {
                    let q = e.e("pPr", &[]);
                    x.hijos.insert(0, Hijo::E(q));
                }
                let s = (!on).then(|| e.e("suppressLineNumbers", &[]));
                let Some(q) = x.hijo_mut("pPr") else { continue };
                q.quitar("suppressLineNumbers");
                if let Some(s) = s {
                    insertar(q, s, ORDEN_P);
                }
                e.poner_parrafo(pp, i, x);
            }
            Ok(sel)
        })
    }

    /// A field at the cursor, with its value of now as the saved result.
    pub fn insert_field(&mut self, sel: Seleccion, k: FieldKind, page: usize, pages: usize) -> R<Seleccion> {
        let lang = crate::idioma::nombre(self.parrafo(sel.1.p).and_then(|p| p.trozos.first()).map_or(0, |t| t.prop.idioma)).map(|s| s.to_string()).unwrap_or_else(|| "es-ES".into());
        let instr = match k {
            FieldKind::Page => return self.insertar_campo(sel, CampoNuevo::Pagina, page, pages),
            FieldKind::Pages => return self.insertar_campo(sel, CampoNuevo::Paginas, page, pages),
            FieldKind::Date => "DATE \\@ \"dd/MM/yyyy\"",
            FieldKind::Time => "TIME \\@ \"H:mm\"",
            FieldKind::Author => "AUTHOR",
            FieldKind::Title => "TITLE",
            FieldKind::Subject => "SUBJECT",
            FieldKind::FileName => "FILENAME",
        };
        let kind = crate::fields::parse(instr).ok_or("campo desconocido")?;
        let field = crate::fields::Field { kind, cached: String::new(), case: None };
        let res = field.value(&self.doc.field_data, &lang);
        let res = if res.is_empty() { " ".to_string() } else { res };
        self.meter_campo(sel, &format!(" {instr} "), &res)
    }

    /// The word at a place, with where it starts and ends, for the thesaurus.
    pub fn word_at(&self, s: Sitio) -> Option<(Seleccion, String)> {
        let t = self.logico(s.p);
        let i = (s.i as usize).min(t.len());
        let es = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-');
        let a = t[..i].char_indices().rev().take_while(|(_, c)| es(*c)).last().map_or(i, |x| x.0);
        let b = t[i..].char_indices().find(|(_, c)| !es(*c)).map_or(t.len(), |x| i + x.0);
        let w = t[a..b].trim_matches(['\'', '’', '-']).to_string();
        if w.is_empty() || !w.chars().any(char::is_alphabetic) {
            return None;
        }
        let a = a + t[a..b].find(w.as_str()).unwrap_or(0);
        Some(((Sitio { p: s.p, i: a as u32 }, Sitio { p: s.p, i: (a + w.len()) as u32 }), w))
    }

    fn settings_part(&mut self) -> R<usize> {
        let vacia = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"{W}\"/>");
        let p = match self.parte_de("settings") {
            Some(p) => p,
            None => self.leer_parte("settings", "settings", &vacia)?.0,
        };
        let i = self.cargar_parte(&p).ok_or("no se pueden leer los ajustes")?;
        if self.otras[i].arbol.raiz.prefijo() != self.pre {
            return Err("el documento usa una variante de formato que no se puede ampliar".into());
        }
        Ok(i)
    }
}
