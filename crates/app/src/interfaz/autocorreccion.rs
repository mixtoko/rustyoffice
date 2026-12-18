//! AutoCorrect while typing in RustyWriter, RustyCalc cells and RustyImpress text, its
//! settings (next to the spelling ones) and the «Opciones de autocorrección» dialog.
//! Nothing runs for ordinary letters: only a separator or a quote looks at the text.
use super::dialogo::{Act, Contenido, Control, Dialogo};
use super::*;
use ::ortografia::autocorreccion::{self as ac, Cambio, Donde, Opciones, Tabla};
use std::collections::{BTreeSet, HashMap};

/// Languages whose replacement table can be edited, with their names.
const LENGUAS: [(&str, &str); 8] = [("es", "Español"), ("en", "Inglés"), ("ca", "Catalán"), ("fr", "Francés"), ("de", "Alemán"), ("it", "Italiano"), ("pt", "Portugués"), ("gl", "Gallego")];
/// Shortest word that word completion collects, as in LibreOffice.
const MIN_COMPLETAR: usize = 8;

#[derive(Default)]
pub(super) struct Auto {
    pub reglas: Opciones,
    /// Replacement tables by language (`es`), read when first needed.
    tablas: HashMap<String, Arc<Tabla>>,
    /// Last correction in a text field (cell or notes): text before, cursor, text after.
    deshacer: Option<(String, usize, String)>,
    /// Long words of each tab, for word completion.
    palabras: HashMap<u64, BTreeSet<String>>,
    /// Completion on offer: tab and the rest of the word.
    pub sugerida: Option<(u64, String)>,
}

/// `$XDG_CONFIG_HOME/rustyoffice/autocorreccion-es.txt`. None in tests.
fn ruta_tabla(lengua: &str) -> Option<PathBuf> {
    if cfg!(test) || !lengua.chars().all(|c| c.is_ascii_lowercase()) || lengua.is_empty() || lengua.len() > 3 {
        return None;
    }
    ::ortografia::Personal::ruta_por_defecto().map(|p| p.with_file_name(format!("autocorreccion-{lengua}.txt")))
}
fn leer_tabla(lengua: &str) -> Tabla {
    let leida = ruta_tabla(lengua).filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() < 4 << 20)).and_then(|p| std::fs::read_to_string(p).ok());
    leida.map_or_else(|| Tabla::por_defecto(lengua), |s| Tabla::de_texto(&s))
}
/// Saves a whole table at once: the new file or the old one, never half.
fn guardar_tabla(lengua: &str, t: &Tabla) -> Result<(), String> {
    let Some(p) = ruta_tabla(lengua) else { return Ok(()) };
    let r = (|| {
        std::fs::create_dir_all(p.parent().ok_or("sin carpeta")?).map_err(|e| e.to_string())?;
        let tmp = p.with_extension(format!("txt.{}", std::process::id()));
        std::fs::write(&tmp, t.a_texto()).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
    })();
    r.map_err(|e| trf!("no se ha podido guardar la tabla de reemplazo: {}", e))
}

/// Applies a change to a text field; returns what undoes it.
fn en_campo(c: &mut Campo, x: &Cambio, base: usize) -> Option<(String, usize, String)> {
    let (a, b) = (base + x.desde, base + x.hasta);
    if c.texto.get(a..b).is_none() || c.cur != c.ancla {
        return None;
    }
    let (antes, cur) = (c.texto.clone(), c.cur);
    c.texto.replace_range(a..b, &x.texto);
    let n = (cur as i64 + x.texto.len() as i64 - (b - a) as i64).max(0) as usize;
    c.poner(n, false);
    Some((antes, cur, c.texto.clone()))
}
/// A separator or a quote was typed: the only keys that can correct anything.
fn dispara(escrito: &str) -> bool {
    escrito.chars().next_back().is_some_and(|c| ac::separador(c) || c == '"' || c == '\'')
}

impl App {
    fn tabla_auto(&mut self, idioma: &str) -> Arc<Tabla> {
        let l = ac::lengua(idioma);
        self.orto.auto.tablas.entry(l.clone()).or_insert_with(|| Arc::new(leer_tabla(&l))).clone()
    }
    /// Spelling language of the tab (the one chosen, or the default).
    fn idioma_auto(&self) -> String {
        let elegido = match self.vista() {
            Some(Vista::Hoja(v)) => v.orto.idioma.clone(),
            Some(Vista::Laminas(v)) => v.erratas.idioma.clone(),
            Some(Vista::Word(v)) => v.erratas.idioma.clone(),
            _ => None,
        };
        elegido.unwrap_or_else(|| crate::vista_word::ortografia::idioma_defecto().to_string())
    }
    fn reglas_auto(&self, texto: bool) -> Option<Opciones> {
        if !self.orto.autocorreccion {
            return None;
        }
        let mut r = self.orto.auto.reglas.clone();
        if !texto {
            (r.negrita_subrayado, r.enlaces) = (false, false);
        }
        Some(r)
    }

    // ---------- RustyWriter ----------

    /// After typing in a text document. `intro`: the paragraph is about to end.
    pub(super) fn autocorregir_word(&mut self, escrito: &str, intro: bool) {
        if !intro && !dispara(escrito) {
            return;
        }
        let Some(r) = self.reglas_auto(true) else { return };
        let Some(a) = (match self.vista() {
            Some(Vista::Word(v)) => v.antes_del_cursor(),
            _ => None,
        }) else {
            return;
        };
        let tabla = self.tabla_auto(&a.idioma);
        let texto = if intro { format!("{}\n", a.texto) } else { a.texto.clone() };
        let Some(c) = ac::al_escribir(&texto, &r, &tabla, &a.idioma, Donde::Texto, a.inicio).filter(|c| c.hasta <= a.texto.len()) else { return };
        let f = &mut self.fuentes;
        if let Some(Vista::Word(v)) = self.pestanas.get_mut(self.actual).map(|p| &mut p.vista) {
            let _ = v.aplicar_autocorreccion(f, &a, &c);
        }
    }

    // ---------- Word completion (RustyWriter) ----------

    /// After a letter: offers the rest of a long word already in the document.
    pub(super) fn completar_word(&mut self, escrito: &str) {
        self.orto.auto.sugerida = None;
        if !self.orto.autocorreccion || !self.orto.auto.reglas.completar || !escrito.chars().all(char::is_alphabetic) {
            return;
        }
        let Some(p) = self.pestanas.get(self.actual) else { return };
        let id = p.id;
        let Vista::Word(v) = &p.vista else { return };
        let Some(a) = v.antes_del_cursor() else { return };
        if !self.orto.auto.palabras.contains_key(&id) {
            // Once per document, and only with completion on.
            let mut set = BTreeSet::new();
            for g in v.paginas_hechas() {
                ac::recoger(&g.texto(), MIN_COMPLETAR, &mut set);
            }
            self.orto.auto.palabras.insert(id, set);
        }
        let set = self.orto.auto.palabras.get_mut(&id).expect("recién puesto");
        let w: String = a.texto.chars().rev().take_while(|c| c.is_alphabetic()).collect::<Vec<_>>().into_iter().rev().collect();
        // What was just finished joins the list.
        if let Some(antes) = a.texto[..a.texto.len() - w.len()].split(|c: char| !c.is_alphabetic()).nth_back(1) {
            ac::recoger(antes, MIN_COMPLETAR, set);
        }
        self.orto.auto.sugerida = ac::completar(&w, set).map(|r| (id, r.to_string()));
    }
    /// Enter with a completion on offer takes it. Returns if it did.
    pub(super) fn aceptar_completado(&mut self) -> bool {
        let Some((id, r)) = self.orto.auto.sugerida.take() else { return false };
        if self.pestanas.get(self.actual).map(|p| p.id) != Some(id) {
            return false;
        }
        self.en_word(|v, f| v.escribir(f, &r));
        true
    }
    /// The completion in grey after the cursor.
    pub(super) fn pintar_completado(&mut self, o: &mut Vec<Orden>, t: &Tema) {
        let Some((id, r)) = self.orto.auto.sugerida.clone() else { return };
        let Some(p) = self.pestanas.get(self.actual).filter(|p| p.id == id) else { return };
        let Vista::Word(v) = &p.vista else { return };
        let Some((x, y, h, tam)) = v.punto_completado() else { return };
        let cara = self.fuentes.buscar("Carlito", false, true);
        let forma = self.fuentes.formar(&cara, &r);
        let w = forma.ancho * tam;
        o.push(Orden::Rect { x, y, w: w + 2., h, color: t.campo });
        o.push(Orden::Texto { x: x + 1., y: y + h * 0.78, tam, color: t.tenue, forma, giro: 0. });
    }

    // ---------- Text fields: RustyCalc cells and RustyImpress notes ----------

    /// After typing in the cell being edited.
    /// `escrito` is `\n` when Enter or Tab is about to confirm the cell.
    pub(super) fn autocorregir_celda(&mut self, escrito: &str) {
        if !dispara(escrito) {
            return;
        }
        let fin = escrito == "\n";
        let Some(r) = self.reglas_auto(false) else { return };
        let idioma = self.idioma_auto();
        let tabla = self.tabla_auto(&idioma);
        let Some(c) = self.pestanas.get_mut(self.actual).and_then(|p| p.celda.as_mut()) else { return };
        let todo = c.campo.texto.trim_start();
        if todo.starts_with(|x: char| x.is_ascii_digit() || "=+-@".contains(x)) {
            return;
        }
        let base = c.campo.texto[..c.campo.cur].rfind('\n').map_or(0, |i| i + 1);
        let n = c.campo.cur - base;
        let linea = format!("{}{}", &c.campo.texto[base..c.campo.cur], if fin { "\n" } else { "" });
        if let Some(x) = ac::al_escribir(&linea, &r, &tabla, &idioma, Donde::Celda, true).filter(|x| x.hasta <= n) {
            self.orto.auto.deshacer = en_campo(&mut c.campo, &x, base);
        }
    }
    /// After typing in the speaker notes.
    pub(super) fn autocorregir_notas(&mut self, escrito: &str) {
        if !dispara(escrito) {
            return;
        }
        let Some(r) = self.reglas_auto(false) else { return };
        let idioma = self.idioma_auto();
        let tabla = self.tabla_auto(&idioma);
        let Some(c) = self.laminas().and_then(|v| v.notas_campo.as_mut()) else { return };
        let base = c.texto[..c.cur].rfind('\n').map_or(0, |i| i + 1);
        let linea = &c.texto[base..c.cur];
        if let Some(x) = ac::al_escribir(linea, &r, &tabla, &idioma, Donde::Texto, true) {
            self.orto.auto.deshacer = en_campo(c, &x, base);
        }
    }
    /// Ctrl+Z right after a correction in a text field takes it back. Returns if it did.
    pub(super) fn deshacer_auto_campo(&mut self) -> bool {
        let Some((antes, cur, despues)) = self.orto.auto.deshacer.take() else { return false };
        let editando = self.editando();
        let c = match self.pestanas.get_mut(self.actual) {
            Some(p) if editando => p.celda.as_mut().map(|c| &mut c.campo),
            Some(p) => match &mut p.vista {
                Vista::Laminas(v) => v.notas_campo.as_mut(),
                _ => None,
            },
            None => None,
        };
        match c {
            Some(c) if c.texto == despues => {
                c.texto = antes;
                c.poner(cur, false);
                true
            }
            _ => false,
        }
    }

    // ---------- RustyImpress ----------

    /// After typing in a shape's text.
    pub(super) fn autocorregir_laminas(&mut self, escrito: &str) {
        if !dispara(escrito) {
            return;
        }
        let Some(mut r) = self.reglas_auto(true) else { return };
        // Slides have no hyperlinks to write yet.
        r.enlaces = false;
        let idioma = self.idioma_auto();
        let tabla = self.tabla_auto(&idioma);
        let Some(v) = self.laminas() else { return };
        let Some(t) = v.texto.clone().filter(|t| t.cur == t.ancla) else { return };
        let i = v.actual;
        let Some(e) = v.editor.as_mut() else { return };
        let par = e.logico(i, t.cuerpo, t.cur.p);
        let Some(antes) = par.get(..t.cur.i) else { return };
        let Some(x) = ac::al_escribir(antes, &r, &tabla, &idioma, Donde::Texto, true) else { return };
        use presentacion::edicion::{FormatoT, PosT};
        let formato = match x.estilo {
            Some(ac::Estilo::Negrita) => vec![FormatoT::Negrita(true)],
            Some(ac::Estilo::Subrayado) => vec![FormatoT::Subrayado(true)],
            None => vec![],
        };
        let d = x.texto.len() as i64 - (x.hasta - x.desde) as i64;
        let (a, b) = (PosT { p: t.cur.p, i: x.desde }, PosT { p: t.cur.p, i: x.hasta });
        self.en_texto(|e, i, t| {
            // Its own undo step, apart from the typing around it.
            e.cerrar_grupo();
            let (cuerpo, _) = e.escribir(i, t.forma, t.cuerpo, a, b, &x.texto, &formato)?;
            e.cerrar_grupo();
            Ok((cuerpo, PosT { p: t.cur.p, i: (t.cur.i as i64 + d).max(0) as usize }))
        });
    }

    // ---------- Options dialog ----------

    pub(super) fn abrir_opciones_auto(&mut self) {
        let mut d = DialogoAuto { reglas: self.orto.auto.reglas.clone(), activa: self.orto.autocorreccion, pagina: 0, lengua: 0, tablas: HashMap::new(), elegida: 0, cambiadas: Default::default() };
        let l = ac::lengua(&self.idioma_auto());
        d.lengua = LENGUAS.iter().position(|x| x.0 == l).unwrap_or(0);
        d.cargar(self);
        self.abrir_dialogo(Box::new(d), vec![(CAMPO_DE, String::new()), (CAMPO_A, String::new())], PESTANAS);
    }
}

const PESTANAS: u8 = 1;
const ACTIVA: u8 = 2;
const CASILLAS: u8 = 10;
const LENGUA: u8 = 30;
const CAMPO_DE: u8 = 31;
const CAMPO_A: u8 = 32;
const PONER: u8 = 33;
const QUITAR: u8 = 34;
const LISTA: u8 = 35;
const RESTAURAR: u8 = 36;

struct DialogoAuto {
    reglas: Opciones,
    activa: bool,
    pagina: usize,
    lengua: usize,
    /// Tables being edited, by language.
    tablas: HashMap<&'static str, Tabla>,
    elegida: usize,
    cambiadas: std::collections::HashSet<&'static str>,
}
impl DialogoAuto {
    fn clave(&self) -> &'static str {
        LENGUAS[self.lengua.min(LENGUAS.len() - 1)].0
    }
    fn cargar(&mut self, app: &mut App) {
        let k = self.clave();
        if !self.tablas.contains_key(k) {
            let t = (*app.tabla_auto(k)).clone();
            self.tablas.insert(k, t);
        }
    }
    fn tabla(&self) -> Option<&Tabla> {
        self.tablas.get(self.clave())
    }
}
impl Contenido for DialogoAuto {
    fn titulo(&self) -> String {
        "Opciones de autocorrección".into()
    }
    fn ancho(&self) -> f32 {
        520.
    }
    fn filas(&self, _: &Dialogo) -> Vec<Vec<Control>> {
        let mut f = vec![vec![Control::Pestanas { id: PESTANAS, opciones: vec!["Opciones", "Reemplazar"], elegida: self.pagina }]];
        if self.pagina == 0 {
            f.push(vec![Control::Casilla { id: ACTIVA, texto: "Autocorrección al escribir".into(), si: self.activa }]);
            for (i, (k, texto)) in ac::CLAVES.iter().enumerate() {
                f.push(vec![Control::Casilla { id: CASILLAS + i as u8, texto: format!("     {}", crate::idioma::tr(texto)), si: self.reglas.valor(k) }]);
            }
            f.push(vec![Control::Tenue("Las direcciones y el completado son solo de RustyWriter; la negrita y el subrayado, de RustyWriter y RustyImpress.".into())]);
            return f;
        }
        let nombres = LENGUAS.iter().map(|x| x.1.to_string()).collect();
        f.push(vec![Control::Rotulo("Idioma".into()), Control::Desplegable { id: LENGUA, ancho: 160., opciones: nombres, elegida: self.lengua }]);
        f.push(vec![Control::Rotulo("Reemplazar".into()), Control::Campo { id: CAMPO_DE, ancho: 120. }, Control::Rotulo("por".into()), Control::Campo { id: CAMPO_A, ancho: 180. }]);
        let lista: Vec<String> = self.tabla().map(|t| t.lista().into_iter().map(|(a, b)| format!("{a}   →   {b}")).collect()).unwrap_or_default();
        let n = lista.len();
        f.push(vec![Control::Lista { id: LISTA, ancho: 480., filas: 9, opciones: lista, elegida: self.elegida.min(n.saturating_sub(1)) }]);
        f.push(vec![Control::Boton { id: PONER, texto: "Añadir o cambiar".into() }, Control::Boton { id: QUITAR, texto: "Eliminar".into() }, Control::Boton { id: RESTAURAR, texto: "Restaurar la tabla".into() }]);
        f
    }
    fn tocar(&mut self, app: &mut App, d: &mut Dialogo, a: Act) {
        match a {
            Act::Elegir(PESTANAS, i) => self.pagina = i as usize % 2,
            Act::Marcar(ACTIVA) => self.activa = !self.activa,
            Act::Marcar(i) if (CASILLAS..CASILLAS + ac::CLAVES.len() as u8).contains(&i) => {
                if let Some(b) = self.reglas.campo(ac::CLAVES[(i - CASILLAS) as usize].0) {
                    *b = !*b;
                }
            }
            Act::Elegir(LENGUA, i) => {
                self.lengua = i as usize % LENGUAS.len();
                self.elegida = 0;
                self.cargar(app);
            }
            Act::Elegir(LISTA, i) => {
                self.elegida = i as usize;
                if let Some((a, b)) = self.tabla().and_then(|t| t.lista().get(i as usize).map(|(a, b)| (a.to_string(), b.to_string()))) {
                    d.poner(CAMPO_DE, &a);
                    d.poner(CAMPO_A, &b);
                }
            }
            Act::Boton(PONER) => {
                let (de, a) = (d.texto(CAMPO_DE).to_string(), d.texto(CAMPO_A).to_string());
                let k = self.clave();
                if let Some(t) = self.tablas.get_mut(k) {
                    match t.poner(&de, &a) {
                        Ok(()) => {
                            self.cambiadas.insert(k);
                            self.elegida = t.lista().iter().position(|x| x.0 == de.trim()).unwrap_or(0);
                        }
                        Err(e) => d.nota = Some(e),
                    }
                }
            }
            Act::Boton(QUITAR) => {
                let k = self.clave();
                let de = d.texto(CAMPO_DE).trim().to_string();
                if let Some(t) = self.tablas.get_mut(k) {
                    if t.quitar(&de) {
                        self.cambiadas.insert(k);
                        d.poner(CAMPO_DE, "");
                        d.poner(CAMPO_A, "");
                    }
                }
            }
            Act::Boton(RESTAURAR) => {
                let k = self.clave();
                self.tablas.insert(k, Tabla::por_defecto(k));
                self.cambiadas.insert(k);
            }
            _ => {}
        }
    }
    fn aceptar(&mut self, app: &mut App, _: &mut Dialogo) -> Result<(), String> {
        for k in self.cambiadas.iter() {
            if let Some(t) = self.tablas.get(k) {
                guardar_tabla(k, t)?;
                app.orto.auto.tablas.insert(k.to_string(), Arc::new(t.clone()));
            }
        }
        app.orto.auto.reglas = self.reglas.clone();
        app.orto.autocorreccion = self.activa;
        app.orto.auto.sugerida = None;
        app.guardar_ajustes_orto();
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::Banco;
    use super::*;

    fn con_auto(b: &mut Banco) {
        b.app.orto.autocorreccion = true;
    }
    fn texto_word(b: &mut Banco) -> String {
        b.app.hacer(Accion::Todo);
        let s = match b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) {
            Some(Vista::Word(v)) => v.copiar(),
            _ => String::new(),
        };
        if let Some(Vista::Word(v)) = b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) {
            v.al_final();
        }
        s
    }
    fn teclea(b: &mut Banco, s: &str) {
        for c in s.chars() {
            let k = if c == '\n' { Tecla::Intro } else { Tecla::Letra(c.to_lowercase().next().unwrap_or(c)) };
            b.app.tecla(k, Mods::default(), Some(&c.to_string()));
        }
        b.pintar();
    }

    #[test]
    fn word_todas_las_reglas_y_deshacer() {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        con_auto(&mut b);
        teclea(&mut b, "hola qeu tal. dijo \"si\" -> (c) uno - dos\nfin ");
        assert_eq!(texto_word(&mut b), "Hola que tal. Dijo “si” → © uno – dos\nFin ");
        // Ctrl+Z right after a correction undoes only the correction.
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        con_auto(&mut b);
        teclea(&mut b, "x qeu ");
        assert_eq!(texto_word(&mut b), "X que ");
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(texto_word(&mut b), "X qeu ");
        // Off: nothing changes.
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        teclea(&mut b, "hola qeu \"x\" ");
        assert_eq!(texto_word(&mut b), "hola qeu \"x\" ");
    }

    #[test]
    fn word_negrita_y_enlaces() {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        con_auto(&mut b);
        teclea(&mut b, "Es *muy* bueno, ve a www.ejemplo.com hoy ");
        assert_eq!(texto_word(&mut b), "Es muy bueno, ve a www.ejemplo.com hoy ");
        let Some(Vista::Word(v)) = b.app.pestanas.get_mut(b.app.actual).map(|p| &mut p.vista) else { panic!() };
        let xml = String::from_utf8_lossy(&v.bytes_documento()).to_string();
        assert!(xml.contains("<w:b/>") || xml.contains("<w:b "), "{xml}");
        assert!(xml.contains("w:hyperlink"), "{xml}");
    }

    #[test]
    fn celda_corrige_y_respeta_formulas() {
        let mut b = Banco::nuevo();
        b.accion(Accion::Nuevo);
        con_auto(&mut b);
        b.app.empezar_celda(Some("h"));
        teclea(&mut b, "ola qeu (c) ");
        let texto = |b: &Banco| b.app.pestanas[b.app.actual].celda.as_ref().unwrap().campo.texto.clone();
        assert_eq!(texto(&b), "Hola que © ");
        // Ctrl+Z takes back just the last correction.
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(texto(&b), "Hola que (c) ");
        b.tecla(Tecla::Esc, false);
        // Enter corrects the last word before confirming the cell.
        b.app.empezar_celda(Some("b"));
        teclea(&mut b, "ien qeu");
        b.tecla(Tecla::Intro, false);
        let v = b.app.vista_hoja().unwrap();
        let h = v.hoja().unwrap();
        assert_eq!(v.libro.crudo(&h, h.celda(0, 0).unwrap()), "Bien que");
        b.app.empezar_celda(Some("="));
        teclea(&mut b, "si(a1=\"qeu\";1;2) ");
        assert_eq!(texto(&b), "=si(a1=\"qeu\";1;2) ");
        b.tecla(Tecla::Esc, false);
        b.app.empezar_celda(Some("1"));
        teclea(&mut b, "/2 ");
        assert_eq!(texto(&b), "1/2 ");
    }

    #[test]
    fn laminas_texto_y_notas() {
        let mut b = Banco::nuevo();
        b.app.nueva_presentacion();
        b.app.preparar_laminas().unwrap();
        b.pintar();
        con_auto(&mut b);
        let v = b.app.laminas().unwrap();
        let f = v.formas()[0].clone();
        let c = v.a_pantalla(Some(&f), (f.caja[0] + f.caja[2] / 2., f.caja[1] + f.caja[3] / 2.));
        b.clic(c.0, c.1);
        teclea(&mut b, "hola qeu *tal* ");
        let texto = |b: &mut Banco| {
            let v = b.app.laminas().unwrap();
            let cuerpo = v.forma(f.id).and_then(|f| f.texto.as_ref()).map(|t| t.cuerpo).unwrap();
            v.editor.as_mut().unwrap().logico(0, cuerpo, 0)
        };
        assert_eq!(texto(&mut b), "Hola que tal ");
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(texto(&mut b), "Hola que *tal* ");
        b.tecla(Tecla::Esc, false);
        // Speaker notes: a text field with its own undo of the last correction.
        let n = b.app.laminas().unwrap().sitio.notas;
        b.clic(n[0] + 30., n[1] + 20.);
        teclea(&mut b, "dijo qeu ");
        let notas = |b: &mut Banco| b.app.laminas().unwrap().notas_campo.as_ref().map(|c| c.texto.clone());
        assert_eq!(notas(&mut b).as_deref(), Some("Dijo que "));
        b.tecla(Tecla::Letra('z'), true);
        assert_eq!(notas(&mut b).as_deref(), Some("Dijo qeu "));
    }

    #[test]
    fn opciones_y_tabla_desde_el_dialogo() {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        b.app.abrir_opciones_auto();
        b.pintar();
        // Turn AutoCorrect on and capitals off.
        b.app.tocar_dialogo(Act::Marcar(ACTIVA));
        b.app.tocar_dialogo(Act::Marcar(CASILLAS));
        b.app.tocar_dialogo(Act::Elegir(PESTANAS, 1));
        b.pintar();
        if let Some(d) = &mut b.app.dialogo {
            d.poner(CAMPO_DE, "xq");
            d.poner(CAMPO_A, "porque");
        }
        b.app.tocar_dialogo(Act::Boton(PONER));
        b.app.tocar_dialogo(Act::Aceptar);
        assert!(b.app.dialogo.is_none());
        assert!(b.app.orto.autocorreccion && !b.app.orto.auto.reglas.mayuscula_frase);
        teclea(&mut b, "hola xq si ");
        assert_eq!(texto_word(&mut b), "hola porque si ");
    }

    #[test]
    fn completar_palabras_en_word() {
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        con_auto(&mut b);
        b.app.orto.auto.reglas.completar = true;
        b.app.orto.auto.reglas.mayuscula_frase = false;
        teclea(&mut b, "extraordinario y extr");
        assert_eq!(b.app.orto.auto.sugerida.as_ref().map(|s| s.1.as_str()), Some("aordinario"));
        teclea(&mut b, "\n");
        assert_eq!(texto_word(&mut b), "extraordinario y extraordinario");
        // Off by default: no offer.
        let mut b = Banco::nuevo();
        b.app.hacer(Accion::NuevoWord);
        con_auto(&mut b);
        teclea(&mut b, "extraordinario y extr");
        assert!(b.app.orto.auto.sugerida.is_none());
    }
}
